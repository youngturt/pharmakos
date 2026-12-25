// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `World::seen_by` at the gate's load (item 148 (4)): what every weapon's
//! choice of target pays to ask "does my seat see that".
//!
//! The probe times the sim's own [`World::seen_by`] between ticks on the hosted
//! world, read only, and counts the sensors each call visits in a pass of its
//! own, untimed. Its cost is targets times sensors per armed asset per tick,
//! so the probe reports two sweeps:
//!
//! * **in range**: every armed asset (each live unit or structure whose kind
//!   carries a weapon, and each seat's core, whose gun fires) asks `seen_by`
//!   of every live enemy its rule walks (a gun that runs a rote, a structure's
//!   or a core's, reads units alone, since every card reads a unit:
//!   decisions-log item 302 (2); a unit's weapon reads units, structures and
//!   beacons) inside its weapon's range: the
//!   most a choice of target asks, since the sim stops at the first table that
//!   answers and skips a gun on cooldown or holding fire;
//! * **every target**: the same assets ask it of every such enemy on the map, the bound the docs' "targets times sensors" names,
//!   and what a tick would pay if every enemy stood in range.
//!
//! The combat phase's own time, which includes the real calls, is the
//! segment's per-phase figure; the probe is what isolates the term.

use pharmakos_sim::sight::Target;
use std::time::Instant;

use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::tables::{SeatId, StructureKind, UnitKind};
use pharmakos_sim::world::World;

use crate::error::Error;

/// One sweep's counts and time.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sweep {
    /// `seen_by` calls made.
    pub calls: u64,
    /// Sensors visited over those calls.
    pub visits: u64,
    /// Wall-clock time of the sweep, in nanoseconds, best of the probe's runs.
    pub ns: u128,
}

/// What one probe found.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SightProbe {
    /// Armed assets that asked.
    pub armed: u64,
    /// Sensors in the world.
    pub sensors: u64,
    /// The in-range sweep.
    pub in_range: Sweep,
    /// The every-target sweep.
    pub every_target: Sweep,
}

/// How many times each sweep is timed, the fastest kept.
const RUNS: usize = 3;

/// How many sensors [`World::seen_by`] visits to answer for `seat` and
/// `point`: every one up to the first that sees it, or all of them.
fn visited(world: &World, seat: SeatId, point: [Fx; 3]) -> u64 {
    let point = Target::place(point);
    let mut at: usize = 0;
    let mut visits: u64 = 0;
    while let Some((sensor, next)) = world.sensor_at(at) {
        at = next;
        visits += 1;
        if sensor.seat == seat && world.sensor_sees(&sensor, point) {
            break;
        }
    }
    visits
}

/// An asset that can be asked about or can ask: its seat and position, and its
/// weapon's range in voxels when it has one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Asset {
    pub(crate) seat: u8,
    /// Its table (a unit 0, a structure 1, a beacon 2) and its id there.
    pub(crate) name: (u8, u32),
    pub(crate) at: [Fx; 3],
    pub(crate) range: Option<i16>,
    /// A structure or a beacon: what the sim's `for_each_enemy_site` walks.
    site: bool,
    /// The gun's rule asks about enemy units only: every gun that runs a rote,
    /// a structure's or a core's, since every card reads a unit (decisions-log
    /// item 302 (2)). A unit's weapon reaches units and sites both.
    units_only: bool,
}

impl Asset {
    /// Whether `gun`'s rule could ask about `self`: an enemy, of a table the
    /// rule walks.
    pub(crate) fn askable_by(&self, gun: &Asset) -> bool {
        self.seat != gun.seat && !(gun.units_only && self.site)
    }
}

/// Every live unit, structure and beacon, with each armed one's range.
pub(crate) fn assets(world: &World) -> Vec<Asset> {
    let rules = world.rules();
    let units = world.units();
    let mut found: Vec<Asset> = Vec::new();
    for ((((id, seat), kind), at), hp) in units
        .ids()
        .iter()
        .zip(units.seats())
        .zip(units.kinds())
        .zip(units.positions())
        .zip(units.hit_points())
    {
        if !hp.is_alive() {
            continue;
        }
        let range = UnitKind::from_id(*kind)
            .and_then(|kind| rules.unit(kind).weapon)
            .map(|weapon| weapon.range_voxels);
        found.push(Asset {
            seat: *seat,
            name: (0, *id),
            at: *at,
            range,
            site: false,
            units_only: false,
        });
    }
    // A structure fires and is fired at while it is live and a seat's, as the
    // sim's `gun_of` and `for_each_enemy_site` read it.
    let structures = world.structures();
    for (((((id, seat), kind), at), hp), free) in structures
        .ids()
        .iter()
        .zip(structures.seats())
        .zip(structures.kinds())
        .zip(structures.positions())
        .zip(structures.hit_points())
        .zip(structures.frees())
    {
        if *free || !hp.is_alive() || !SeatId::new(*seat).is_some() {
            continue;
        }
        let range = StructureKind::from_id(*kind)
            .and_then(|kind| rules.structure(kind))
            .and_then(|row| row.weapon)
            .map(|weapon| weapon.range_voxels);
        found.push(Asset {
            seat: *seat,
            name: (1, *id),
            at: *at,
            range,
            site: true,
            units_only: range.is_some(),
        });
    }
    let beacons = world.beacons();
    let core_range = rules.core_weapon().range_voxels;
    let mut cored: Vec<u8> = Vec::new();
    // A seat's core is its lowest-id beacon row (`crates/sim/src/power.rs`'s
    // `core_of`); rows are walked in id order, so the first of each seat's.
    let mut rows: Vec<(u32, u8, [Fx; 3], bool)> = beacons
        .ids()
        .iter()
        .zip(beacons.seats())
        .zip(beacons.positions())
        .zip(beacons.hit_points())
        .map(|(((id, seat), at), hp)| (*id, *seat, *at, hp.is_alive()))
        .collect();
    rows.sort_unstable_by_key(|(id, ..)| *id);
    for (id, seat, at, alive) in rows {
        let is_core = !cored.contains(&seat);
        if is_core {
            cored.push(seat);
        }
        if !alive {
            continue;
        }
        found.push(Asset {
            seat,
            name: (2, id),
            at,
            range: is_core.then_some(core_range),
            site: true,
            units_only: is_core,
        });
    }
    found
}

/// One timed pass: every armed asset asks about every enemy asset `within`
/// admits.
fn pass(world: &World, assets: &[Asset], within: &impl Fn(&Asset, &Asset) -> bool) -> u128 {
    let started = Instant::now();
    for gun in assets.iter().filter(|asset| asset.range.is_some()) {
        for target in assets.iter().filter(|asset| asset.askable_by(gun)) {
            if !within(gun, target) {
                continue;
            }
            std::hint::black_box(world.seen_by(SeatId::new(gun.seat), Target::place(target.at)));
        }
    }
    started.elapsed().as_nanos()
}

/// One sweep: its calls and the sensors they visit, counted once, and
/// [`RUNS`] timed passes, the fastest kept.
fn sweep(world: &World, assets: &[Asset], within: impl Fn(&Asset, &Asset) -> bool) -> Sweep {
    let (mut calls, mut visits) = (0, 0);
    for gun in assets.iter().filter(|asset| asset.range.is_some()) {
        for target in assets.iter().filter(|asset| asset.askable_by(gun)) {
            if within(gun, target) {
                calls += 1;
                visits += visited(world, SeatId::new(gun.seat), target.at);
            }
        }
    }
    let mut ns = pass(world, assets, &within);
    for _ in 1..RUNS {
        ns = ns.min(pass(world, assets, &within));
    }
    Sweep { calls, visits, ns }
}

/// Probe `seen_by` on `world` as it stands between two ticks.
///
/// # Errors
///
/// [`Error::Empty`] when nothing in the world is armed, which would make both
/// sweeps a measurement of nothing.
pub fn probe(world: &World) -> Result<SightProbe, Error> {
    let assets = assets(world);
    let armed = assets.iter().filter(|asset| asset.range.is_some()).count();
    if armed == 0 {
        return Err(Error::Empty(
            "no armed asset stands in the world".to_owned(),
        ));
    }
    let mut sensors: u64 = 0;
    let mut at: usize = 0;
    while let Some((_, next)) = world.sensor_at(at) {
        at = next;
        sensors += 1;
    }
    let in_range = sweep(world, &assets, |gun, target| {
        gun.range.is_some_and(|range| {
            Sq::between(gun.at, target.at) <= Sq::of_radius(Fx::from_voxels(range))
        })
    });
    let every_target = sweep(world, &assets, |_, _| true);
    Ok(SightProbe {
        armed: u64::try_from(armed).map_err(|_| Error::Overflow("the armed count"))?,
        sensors,
        in_range,
        every_target,
    })
}
