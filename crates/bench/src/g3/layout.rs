// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The gate's layout (S2's plan, section 5, E30 and decision 2): 40 beacons
//! as a world total (three cores and 37 laid out) and 100 laid-out units a
//! seat, at three seats, placed once through `Host::seed_layout` in the lobby.
//!
//! The layout is a pure function of the generated world, which is a pure
//! function of the seed and the rules, so the report's seed and `rules_hash`
//! reproduce it; [`digest`] fingerprints it with the sim's own digest so two
//! reports can say they ran the same one.
//!
//! # Where everything goes, per seat
//!
//! | Mandate | Beacons | Units each | Where |
//! |---|---|---|---|
//! | Attack | 2 | 18 raiders | inside each enemy core's autocannon range, [`ATTACK_FROM_ENEMY_CORE`] voxels from it on the line between the two cores |
//! | Defend | 2 | 11 raiders | toward each enemy, [`DEFEND_FROM_CORE`] voxels from the own core, so an enemy Attack beacon stands 3 voxels from it |
//! | Mine | 3 | 6 mining drones | on the three seams nearest the own core, a column apart per seat so two seats never share one |
//! | Build | 3 (4 at seat 0) | 3 build drones and 2 repair drones (the fourth none) | the cardinal points [`BUILD_RING`] voxels from the core |
//! | Survey | 2 | 5 and 4 scouts | two diagonals [`SURVEY_RING`] voxels from the core |
//!
//! The proportions and distances are the harness's own inputs, not rules:
//! they set where the load stands, and the report prints them beside every
//! figure. `g3r` kept `g3h`'s on the finished sim, which the owner can veto.
//!
//! Seat 0 takes the 13th beacon because 37 does not divide by three; the
//! world's share rule (13 a seat at three seats) allows it. The units are
//! 36 + 22 + 18 + 15 + 9 = 100 a seat.
//!
//! **What the mandates make of it is the sim's.** On the finished S2 sim
//! (`dfnd`, `atk`), each Defend beacon's guards go after the enemy Attack
//! raiders standing three voxels from it (an unset `roe` reads `FREE_FIRE`,
//! item 148 (2)), and each core's gun fires at the units moving inside its
//! reach: from M3 a core's gun fires by its rote and starts stood down
//! (decisions-log items 302 and 303), so every load installs at each core the
//! basic rote that fires on motion in its reach ([`armed_cores`]), as a visit
//! to the core would. `runner::LayoutBeacon` carries no mandate settings, and
//! S2's load placed none, so there an Attack beacon has no target and its
//! raiders gather at it and never launch, and a Build beacon has no blueprint.
//! From S3 the layout's settings rows (`runner::LayoutSettings`, beside the
//! beacons, through `Host::seed_layout_with_settings`; S3's plan, E13) carry an
//! Attack beacon's: [`raid_settings`] aims each Attack beacon at the enemy core
//! it stands before, launching once its whole force stands gathered, so the
//! load with raids ([`super::segment::GateLoad`]) launches them. S2's load,
//! which G3′ was certified on, places no row and is unchanged.
//!
//! [`layout_at`] lays out the same beacons with a share of the units, for the
//! power sweep ([`super::sweep`]).
//!
//! # The Sentries standing (S4's plan, step 2)
//!
//! S4's slice 1 asks G3′-real's alarm to hold "with Sentries standing".
//! [`sentry_machines`] raises, beside the layout, [`SENTRIES_PER_SEAT`]
//! finished Sentries round each seat's core, homed to it, and installs at
//! every core a rote of [`crate::rote`]'s most cards, each the basic card, so
//! every Sentry reads the longest rote a playbook can install. They stand on
//! a ring [`SENTRY_RING`] voxels out (a square ring, every column of it taken
//! in a fixed stride, skipping a column with no ground or with a building),
//! inside the Build beacons' ring, each facing away from the core, as Easy
//! raises its own (decisions-log item 245). A raw Sentry fires on anything
//! that moves in its arc, the seat's own drones included, so what they hit is
//! the sim's; the report counts their fire. The count, the ring and the rote
//! are the harness's inputs, as the rest of the layout's are, and the owner
//! can veto them; the bench variant powers their draw
//! ([`super::variant::SeatLoad::standing_sentries`]).

use pharmakos_sim::attack::{Aim, AttackSettings};
use pharmakos_sim::features::FeatureKind;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::rote::{Card, MAX_ROTE_CARDS, SENTRY_BASIC};
use pharmakos_sim::runner::{
    Layout, LayoutBeacon, LayoutHome, LayoutLicence, LayoutMachines, LayoutMandateSettings,
    LayoutRote, LayoutSettings, LayoutStructure,
};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::tables::{BeaconId, QuarterTurns, SeatId, StructureKind, UnitKind};
use pharmakos_sim::world::World;

use crate::error::Error;

/// The seats the gate is measured at (decision 2).
pub const GATE_SEATS: u32 = 3;

/// Units laid out per seat (decision 2: 300 as a world total, item 63).
pub const UNITS_PER_SEAT: u32 = 100;

/// Beacons laid out as a world total: the gate's 40 less the three cores.
pub const LAID_OUT_BEACONS: u32 = 37;

/// The most beacons one seat is laid out with: seat 0's 13.
pub const MOST_BEACONS_PER_SEAT: u32 = 13;

/// How far from an enemy core an Attack beacon stands, in voxels: inside the
/// core's 24-voxel autocannon range and outside a raider's 4.
pub const ATTACK_FROM_ENEMY_CORE: i64 = 14;

/// How far from its own core a Defend beacon stands, toward an enemy.
pub const DEFEND_FROM_CORE: i64 = 11;

/// The Build beacons' distance from the core, on the cardinal points.
pub const BUILD_RING: i32 = 8;

/// The Survey beacons' distance from the core along each axis, on two
/// diagonals.
pub const SURVEY_RING: i32 = 11;

/// The Sentries each seat stands round its core in the load with Sentries
/// (S4's plan, step 2): 24 of a seat's 40 structure rows at three seats,
/// leaving it room to build.
pub const SENTRIES_PER_SEAT: u32 = 24;

/// The Sentries' ring round the core, in voxels: a square ring this far out
/// on either axis, inside the Build beacons' [`BUILD_RING`].
pub const SENTRY_RING: i32 = 5;

/// The stride the Sentries take round their ring: coprime with the ring's
/// 40 columns, so the walk visits every column once and the first
/// [`SENTRIES_PER_SEAT`] it keeps are spread round the core.
const SENTRY_STRIDE: usize = 3;

/// One seat's core column, as the generator placed it.
fn cores(world: &World) -> Result<Vec<[i32; 2]>, Error> {
    let beacons = world.beacons();
    let mut cores: Vec<Option<[i32; 2]>> =
        vec![None; usize::try_from(GATE_SEATS).map_err(|_| Error::Overflow("the seat count"))?];
    for (seat, at) in beacons.seats().iter().zip(beacons.positions()) {
        let slot = cores.get_mut(usize::from(*seat)).ok_or_else(|| {
            Error::Layout(format!(
                "a generated beacon belongs to seat {seat}, past the gate's seats"
            ))
        })?;
        if slot.is_some() {
            return Err(Error::Layout(format!(
                "seat {seat} holds two beacons before the layout; the gate lays out a world whose \
                 only beacons are the cores"
            )));
        }
        *slot = Some([at[0].floor_voxels(), at[1].floor_voxels()]);
    }
    cores
        .into_iter()
        .enumerate()
        .map(|(seat, core)| {
            core.ok_or_else(|| Error::Layout(format!("seat {seat} has no core on this map")))
        })
        .collect()
}

/// `from` moved `by` voxels toward `to`, by integer arithmetic.
fn toward(from: [i32; 2], to: [i32; 2], by: i64) -> Result<[i32; 2], Error> {
    let dx = i64::from(to[0]) - i64::from(from[0]);
    let dy = i64::from(to[1]) - i64::from(from[1]);
    let length = (dx * dx + dy * dy).isqrt();
    if length <= by {
        return Err(Error::Layout(format!(
            "two cores {length} voxels apart leave no room for a beacon {by} voxels out"
        )));
    }
    let step = |origin: i32, delta: i64| -> Result<i32, Error> {
        let moved = i64::from(origin) + (delta * by).div_euclid(length);
        i32::try_from(moved).map_err(|_| Error::Overflow("a laid-out column"))
    };
    Ok([step(from[0], dx)?, step(from[1], dy)?])
}

/// `core` offset by `[dx, dy]`.
fn offset(core: [i32; 2], dx: i32, dy: i32) -> Result<[i32; 2], Error> {
    Ok([
        core[0]
            .checked_add(dx)
            .ok_or(Error::Overflow("a laid-out column"))?,
        core[1]
            .checked_add(dy)
            .ok_or(Error::Overflow("a laid-out column"))?,
    ])
}

fn beacon(
    seat: u8,
    column: [i32; 2],
    mandate: MandateKind,
    units: Vec<(UnitKind, u32)>,
) -> LayoutBeacon {
    LayoutBeacon {
        seat: SeatId::new(seat),
        column,
        mandate,
        units,
    }
}

/// The three seams nearest `core`, nearest first, ties by anchor.
fn nearest_seams(world: &World, core: [i32; 2]) -> Result<Vec<[i32; 2]>, Error> {
    let mut seams: Vec<(i64, [i32; 2])> = world
        .features()
        .features()
        .iter()
        .filter(|feature| feature.kind == FeatureKind::Seam)
        .map(|feature| {
            let dx = i64::from(feature.anchor[0]) - i64::from(core[0]);
            let dy = i64::from(feature.anchor[1]) - i64::from(core[1]);
            (dx * dx + dy * dy, feature.anchor)
        })
        .collect();
    seams.sort_unstable();
    let nearest: Vec<[i32; 2]> = seams
        .into_iter()
        .take(3)
        .map(|(_, anchor)| anchor)
        .collect();
    if nearest.len() < 3 {
        return Err(Error::Layout(format!(
            "the map holds {} seams, and the gate lays three Mine beacons a seat on seams",
            nearest.len()
        )));
    }
    Ok(nearest)
}

/// A share of the gate's units, in quarters: what the power sweep lays out
/// to measure a unit's cost (S2's plan, section 5 item 3; item 65's
/// arithmetic). Every beacon is laid out at every share; only its units scale,
/// each group's count times the quarters over four, to the nearest unit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Quarters(u8);

impl Quarters {
    /// The gate's own load: every unit the module's table names.
    pub const FULL: Quarters = Quarters(4);

    /// `quarters` of the gate's units, or `None` past four.
    #[must_use]
    pub const fn new(quarters: u8) -> Option<Quarters> {
        if quarters <= 4 {
            Some(Quarters(quarters))
        } else {
            None
        }
    }

    /// The quarters, 0 to 4.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    /// `count` at this share, to the nearest unit, a half rounded up, so each
    /// group keeps its share of the mix as closely as whole units allow.
    fn of(self, count: u32) -> Result<u32, Error> {
        count
            .checked_mul(u32::from(self.0))
            .and_then(|scaled| scaled.checked_add(2))
            .map(|scaled| scaled.div_euclid(4))
            .ok_or(Error::Overflow("a scaled unit count"))
    }
}

/// One seat's unit groups, as the module's table lays them out: Attack's
/// two, Defend's two, Mine's three, Build's three crews (the fourth Build
/// beacon has none) and Survey's two.
const SEAT_GROUPS: [(UnitKind, u32); 15] = [
    (UnitKind::Raider, 18),
    (UnitKind::Raider, 18),
    (UnitKind::Raider, 11),
    (UnitKind::Raider, 11),
    (UnitKind::MiningDrone, 6),
    (UnitKind::MiningDrone, 6),
    (UnitKind::MiningDrone, 6),
    (UnitKind::BuildDrone, 3),
    (UnitKind::RepairDrone, 2),
    (UnitKind::BuildDrone, 3),
    (UnitKind::RepairDrone, 2),
    (UnitKind::BuildDrone, 3),
    (UnitKind::RepairDrone, 2),
    (UnitKind::Scout, 5),
    (UnitKind::Scout, 4),
];

/// The units one seat is laid out with at `share`: 100 at [`Quarters::FULL`].
///
/// # Errors
///
/// [`Error::Overflow`], which the table's counts cannot reach.
pub fn units_per_seat(share: Quarters) -> Result<u32, Error> {
    SEAT_GROUPS.iter().try_fold(0_u32, |sum, (_, count)| {
        sum.checked_add(share.of(*count)?)
            .ok_or(Error::Overflow("a seat's laid-out units"))
    })
}

/// The gate's layout on `world`, a freshly generated three-seat map.
///
/// # Errors
///
/// [`Error::Layout`] for a map the layout does not fit: not three cores, too
/// few seams, or cores too close together.
pub fn gate_layout(world: &World) -> Result<Layout, Error> {
    layout_at(world, Quarters::FULL)
}

/// The gate's layout with `share` of its units (the power sweep's).
///
/// # Errors
///
/// As [`gate_layout`].
pub fn layout_at(world: &World, share: Quarters) -> Result<Layout, Error> {
    let scaled = |groups: Vec<(UnitKind, u32)>| -> Result<Vec<(UnitKind, u32)>, Error> {
        let mut kept = Vec::with_capacity(groups.len());
        for (kind, count) in groups {
            let count = share.of(count)?;
            if count > 0 {
                kept.push((kind, count));
            }
        }
        Ok(kept)
    };
    let cores = cores(world)?;
    let mut beacons: Vec<LayoutBeacon> = Vec::new();
    for (index, core) in cores.iter().enumerate() {
        let seat = u8::try_from(index).map_err(|_| Error::Overflow("a seat id"))?;
        let enemies = [1_usize, 2].map(|step| (index + step) % cores.len());
        for enemy in enemies {
            let theirs = *cores.get(enemy).ok_or(Error::Overflow("an enemy index"))?;
            beacons.push(beacon(
                seat,
                toward(theirs, *core, ATTACK_FROM_ENEMY_CORE)?,
                MandateKind::Attack,
                scaled(vec![(UnitKind::Raider, 18)])?,
            ));
            beacons.push(beacon(
                seat,
                toward(*core, theirs, DEFEND_FROM_CORE)?,
                MandateKind::Defend,
                scaled(vec![(UnitKind::Raider, 11)])?,
            ));
        }
        let shift = i32::from(seat);
        for seam in nearest_seams(world, *core)? {
            beacons.push(beacon(
                seat,
                offset(seam, shift, 0)?,
                MandateKind::Mine,
                scaled(vec![(UnitKind::MiningDrone, 6)])?,
            ));
        }
        let ring = [
            (BUILD_RING, 0),
            (0, BUILD_RING),
            (-BUILD_RING, 0),
            (0, -BUILD_RING),
        ];
        let builds = if seat == 0 { 4 } else { 3 };
        for (slot, (dx, dy)) in ring.into_iter().take(builds).enumerate() {
            let units = if slot < 3 {
                scaled(vec![(UnitKind::BuildDrone, 3), (UnitKind::RepairDrone, 2)])?
            } else {
                Vec::new()
            };
            beacons.push(beacon(
                seat,
                offset(*core, dx, dy)?,
                MandateKind::Build,
                units,
            ));
        }
        for (dx, dy, scouts) in [
            (SURVEY_RING, SURVEY_RING, 5),
            (-SURVEY_RING, -SURVEY_RING, 4),
        ] {
            beacons.push(beacon(
                seat,
                offset(*core, dx, dy)?,
                MandateKind::Survey,
                scaled(vec![(UnitKind::Scout, scouts)])?,
            ));
        }
    }
    let layout = Layout { beacons };
    check(&layout, units_per_seat(share)?)?;
    Ok(layout)
}

/// The layout holds what the module documents: 37 beacons, and `units` a seat
/// (100 at the full share).
fn check(layout: &Layout, expected: u32) -> Result<(), Error> {
    let placed =
        u32::try_from(layout.beacons.len()).map_err(|_| Error::Overflow("the beacon count"))?;
    if placed != LAID_OUT_BEACONS {
        return Err(Error::Drift(format!(
            "the gate's layout holds {placed} beacons, not the documented {LAID_OUT_BEACONS}"
        )));
    }
    for seat in 0..GATE_SEATS {
        let units: u32 = layout
            .beacons
            .iter()
            .filter(|beacon| u32::from(beacon.seat.raw()) == seat)
            .flat_map(|beacon| beacon.units.iter().map(|(_, count)| *count))
            .sum();
        if units != expected {
            return Err(Error::Drift(format!(
                "seat {seat} is laid out with {units} units, not the documented {expected}"
            )));
        }
    }
    Ok(())
}

/// Each seat's core, as the generator placed it: its id and its column.
fn core_ids(world: &World) -> Result<Vec<(u8, BeaconId, [i32; 2])>, Error> {
    let beacons = world.beacons();
    let mut found: Vec<(u8, BeaconId, [i32; 2])> = Vec::new();
    for ((seat, id), at) in beacons
        .seats()
        .iter()
        .zip(beacons.ids())
        .zip(beacons.positions())
    {
        if found.iter().any(|(held, _, _)| held == seat) {
            continue;
        }
        found.push((
            *seat,
            BeaconId::new(*id),
            [at[0].floor_voxels(), at[1].floor_voxels()],
        ));
    }
    if found.len() != usize::try_from(GATE_SEATS).map_err(|_| Error::Overflow("the seats"))? {
        return Err(Error::Layout(format!(
            "the map holds {} seats' cores, not the gate's {GATE_SEATS}",
            found.len()
        )));
    }
    Ok(found)
}

/// The raids of the load with raids (S3's plan, E13): a settings row for every
/// Attack beacon of `layout`, aimed at the enemy core it stands before (the
/// nearest enemy core: [`layout_at`] stands it [`ATTACK_FROM_ENEMY_CORE`]
/// voxels from that core and the other enemy's is far off), launching once
/// its whole laid-out force stands gathered at it, one wave a segment. Read
/// on `world`, the freshly generated map `layout` was laid out on, before the
/// layout is placed, when the cores are the only beacons.
///
/// # Errors
///
/// [`Error::Layout`] for a map whose cores are not the gate's three, or an
/// Attack beacon with no raider or no enemy core.
pub fn raid_settings(world: &World, layout: &Layout) -> Result<Vec<LayoutSettings>, Error> {
    let cores = core_ids(world)?;
    let mut rows: Vec<LayoutSettings> = Vec::new();
    for (index, beacon) in layout.beacons.iter().enumerate() {
        if beacon.mandate != MandateKind::Attack {
            continue;
        }
        let distance = |at: [i32; 2]| {
            let dx = i64::from(at[0]) - i64::from(beacon.column[0]);
            let dy = i64::from(at[1]) - i64::from(beacon.column[1]);
            dx * dx + dy * dy
        };
        let target = cores
            .iter()
            .filter(|(seat, _, _)| *seat != beacon.seat.raw())
            .min_by_key(|(seat, _, at)| (distance(*at), *seat))
            .map(|(_, id, _)| *id)
            .ok_or_else(|| {
                Error::Layout(format!("Attack beacon {index} has no enemy core to aim at"))
            })?;
        let raiders: u32 = beacon
            .units
            .iter()
            .filter(|(kind, _)| *kind == UnitKind::Raider)
            .map(|(_, count)| *count)
            .sum();
        if raiders == 0 {
            return Err(Error::Layout(format!(
                "Attack beacon {index} is laid out with no raider to launch"
            )));
        }
        rows.push(LayoutSettings {
            beacon: index,
            settings: LayoutMandateSettings::Attack(AttackSettings {
                aim: Aim::Beacon(target),
                force_size: Some(raiders),
                waves: 1,
                ..AttackSettings::default()
            }),
        });
    }
    Ok(rows)
}

/// The columns of the square ring `SENTRY_RING` voxels round the origin, as
/// offsets, walked once round from north, clockwise.
fn ring() -> Vec<[i32; 2]> {
    let r = SENTRY_RING;
    let mut columns: Vec<[i32; 2]> = Vec::new();
    for dx in -r..r {
        columns.push([dx, r]);
    }
    for dy in (-r + 1..=r).rev() {
        columns.push([r, dy]);
    }
    for dx in (-r + 1..=r).rev() {
        columns.push([dx, -r]);
    }
    for dy in -r..r {
        columns.push([-r, dy]);
    }
    columns
}

/// The way a Sentry at `[dx, dy]` from its core faces: away from it, along
/// the axis it is further out on (north is +y, east +x).
fn facing_away(offset: [i32; 2]) -> Result<QuarterTurns, Error> {
    let [dx, dy] = offset;
    let quarters = if dy.abs() >= dx.abs() {
        if dy > 0 { 0 } else { 2 }
    } else if dx > 0 {
        1
    } else {
        3
    };
    QuarterTurns::new(quarters).ok_or(Error::Overflow("a facing"))
}

/// The load's standing Sentries and their rotes (see the module docs), read on
/// `world`, the freshly generated map `layout` was laid out on, before the
/// layout is placed.
///
/// # Errors
///
/// [`Error::Layout`] for a map whose cores are not the gate's three, or a
/// core whose ring holds too few columns with ground and no building.
pub fn sentry_machines(world: &World, layout: &Layout) -> Result<LayoutMachines, Error> {
    let wanted = usize::try_from(SENTRIES_PER_SEAT).map_err(|_| Error::Overflow("the Sentries"))?;
    let ring = ring();
    let card: Card = *SENTRY_BASIC
        .first()
        .ok_or_else(|| Error::Layout("the Sentry's basic rote holds no card".to_owned()))?;
    let mut machines = LayoutMachines::default();
    for (seat, _, core) in core_ids(world)? {
        let seat = SeatId::new(seat);
        let mut kept: usize = 0;
        for step in 0..ring.len() {
            if kept == wanted {
                break;
            }
            let at = ring
                .get(
                    step.checked_mul(SENTRY_STRIDE)
                        .ok_or(Error::Overflow("a stride"))?
                        % ring.len(),
                )
                .copied()
                .ok_or(Error::Overflow("a ring index"))?;
            let column = offset(core, at[0], at[1])?;
            let standing = world.ground().standing(column[0], column[1]).is_some();
            let taken = layout.beacons.iter().any(|beacon| beacon.column == column)
                || building_on(world, column);
            if !standing || taken {
                continue;
            }
            machines.structures.push(LayoutStructure {
                home: LayoutHome::Core(seat),
                kind: StructureKind::Sentry,
                column,
                facing: facing_away(at)?,
            });
            kept = kept.checked_add(1).ok_or(Error::Overflow("the Sentries"))?;
        }
        if kept < wanted {
            return Err(Error::Layout(format!(
                "seat {}'s ring of Sentries holds {kept} columns with ground and no building, not \
                 the load's {wanted}",
                seat.raw()
            )));
        }
        machines.rotes.push(LayoutRote {
            at: LayoutHome::Core(seat),
            machine: pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            cards: vec![card; MAX_ROTE_CARDS],
        });
    }
    Ok(machines)
}

/// Every core's gun armed (decisions-log items 302 and 303): the basic rote
/// that fires on motion in its reach, installed at each seat's core, as a
/// visit to the core would install it. Every load carries it, so the core's
/// gun fires at the load's units as the core's autocannon did before M3.
///
/// # Errors
///
/// [`Error::Layout`] for a map whose cores are not the gate's three.
pub fn armed_cores(world: &World) -> Result<Vec<LayoutRote>, Error> {
    Ok(core_ids(world)?
        .into_iter()
        .map(|(seat, _, _)| LayoutRote {
            at: LayoutHome::Core(SeatId::new(seat)),
            machine: pharmakos_sim::rote::Machine::Core,
            cards: pharmakos_sim::rote::REACH_BASIC.to_vec(),
        })
        .collect())
}

/// The cards every gun runs under a load on algs (decisions-log item 334),
/// [`MAX_ROTE_CARDS`] of them: by turns `stranger_in_holding` (the arming
/// alg's reading) and the unanswered reading of the gun's sensor (its arc's
/// for a Sentry, its reach's for the core's gun), each firing a shot held to
/// a clear line and taking the stranger furthest from the seat's own (the
/// clear-line and target-choice algs). Every card names an alg and reads the
/// costliest words a direct-fire gun has, so a gun whose first card passes
/// every contact over reads on down its list.
#[must_use]
pub fn alg_cards(arc: bool) -> Vec<Card> {
    use pharmakos_sim::rote::{Act, Check, Chooser, Reading, Shot};
    let unanswered = if arc {
        Reading::UnansweredInArc
    } else {
        Reading::UnansweredInReach
    };
    let shot = Act::Fire(Shot {
        check: Check::ClearLine,
        choose: Chooser::FurthestFromOwn,
    });
    [Reading::StrangerInHolding, unanswered]
        .into_iter()
        .cycle()
        .take(MAX_ROTE_CARDS)
        .map(|when| Card { when, act: shot })
        .collect()
}

/// `machines` with every Sentry rote's cards [`alg_cards`] for an arc.
#[must_use]
pub fn on_algs(mut machines: LayoutMachines) -> LayoutMachines {
    for rote in &mut machines.rotes {
        rote.cards = alg_cards(true);
    }
    machines
}

/// [`armed_cores`] on algs: every core's gun runs [`alg_cards`] for a reach.
///
/// # Errors
///
/// As [`armed_cores`].
pub fn cores_on_algs(world: &World) -> Result<Vec<LayoutRote>, Error> {
    let mut rotes = armed_cores(world)?;
    for rote in &mut rotes {
        rote.cards = alg_cards(false);
    }
    Ok(rotes)
}

/// Every alg this build grants, held by every seat from the start: each
/// licence the Ledger awards but the Resonance Spire's, which is no alg.
///
/// # Errors
///
/// [`Error::Layout`] for a map whose cores are not the gate's three.
pub fn every_alg(world: &World) -> Result<Vec<LayoutLicence>, Error> {
    use pharmakos_proto::gp::v1::Licence;
    let seats = core_ids(world)?;
    Ok(seats
        .into_iter()
        .flat_map(|(seat, _, _)| {
            pharmakos_sim::licence::AWARDED
                .into_iter()
                .filter(|licence| *licence != Licence::ResonanceSpire)
                .map(move |licence| LayoutLicence {
                    seat: SeatId::new(seat),
                    licence,
                })
        })
        .collect())
}

/// The machines' fingerprint with the sim's own digest, as [`digest`] is the
/// layout's: each structure's home, kind, column and facing, then each rote's
/// home, kind and cards, so two reports can say they stood the same Sentries.
///
/// # Errors
///
/// [`Error::Overflow`] for a layout index past `u64`, which no layout reaches.
pub fn machines_digest(machines: &LayoutMachines) -> Result<u64, Error> {
    let home = |bytes: &mut Vec<u8>, home: LayoutHome| -> Result<(), Error> {
        match home {
            LayoutHome::Laid(index) => {
                bytes.push(0);
                let index = u64::try_from(index).map_err(|_| Error::Overflow("a layout index"))?;
                bytes.extend_from_slice(&index.to_le_bytes());
            }
            LayoutHome::Core(seat) => {
                bytes.push(1);
                bytes.push(seat.raw());
            }
        }
        Ok(())
    };
    let mut bytes: Vec<u8> = Vec::new();
    for structure in &machines.structures {
        home(&mut bytes, structure.home)?;
        bytes.push(structure.kind.id());
        bytes.extend_from_slice(&structure.column[0].to_le_bytes());
        bytes.extend_from_slice(&structure.column[1].to_le_bytes());
        bytes.push(structure.facing.raw());
    }
    for rote in &machines.rotes {
        home(&mut bytes, rote.at)?;
        bytes.push(rote.machine.id());
        for card in &rote.cards {
            bytes.push(card.when.id());
            bytes.push(card.act.id());
        }
    }
    // The licences after the rotes, so a list with none keeps the digest
    // every report before M5's close printed.
    for grant in &machines.licences {
        bytes.push(grant.seat.raw());
        bytes.extend_from_slice(&i32::from(grant.licence).to_le_bytes());
    }
    Ok(pharmakos_sim::digest(&bytes))
}

/// Whether a live beacon or structure of anyone's stands on `column` of the
/// generated world.
fn building_on(world: &World, column: [i32; 2]) -> bool {
    let on = |at: &[Fx; 3]| [at[0].floor_voxels(), at[1].floor_voxels()] == column;
    let beacons = world.beacons();
    let structures = world.structures();
    beacons
        .positions()
        .iter()
        .zip(beacons.hit_points())
        .any(|(at, hp)| hp.is_alive() && on(at))
        || structures
            .positions()
            .iter()
            .zip(structures.hit_points())
            .any(|(at, hp)| hp.is_alive() && on(at))
}

/// How many beacons of each mandate the layout holds, in the order the report
/// prints them.
#[must_use]
pub fn proportions(layout: &Layout) -> Vec<(&'static str, usize)> {
    [
        (MandateKind::Build, "Build"),
        (MandateKind::Defend, "Defend"),
        (MandateKind::Attack, "Attack"),
        (MandateKind::Mine, "Mine"),
        (MandateKind::Survey, "Survey"),
    ]
    .into_iter()
    .map(|(kind, name)| {
        (
            name,
            layout
                .beacons
                .iter()
                .filter(|beacon| beacon.mandate == kind)
                .count(),
        )
    })
    .collect()
}

/// A fingerprint of the layout: the sim's own digest over each beacon's seat,
/// column, mandate and units, in order.
#[must_use]
pub fn digest(layout: &Layout) -> u64 {
    let mut bytes: Vec<u8> = Vec::new();
    for beacon in &layout.beacons {
        bytes.push(beacon.seat.raw());
        bytes.extend_from_slice(&beacon.column[0].to_le_bytes());
        bytes.extend_from_slice(&beacon.column[1].to_le_bytes());
        bytes.push(beacon.mandate.id());
        for (kind, count) in &beacon.units {
            bytes.push(kind.id());
            bytes.extend_from_slice(&count.to_le_bytes());
        }
        bytes.push(0xff);
    }
    pharmakos_sim::digest(&bytes)
}

/// A column as the sim's Q16.16 position, for a caller that compares one with
/// a unit's.
///
/// # Errors
///
/// [`Error::Overflow`] for a column past the map's coordinate range.
pub fn column_fx(column: [i32; 2]) -> Result<[Fx; 2], Error> {
    let fx = |v: i32| {
        i16::try_from(v)
            .map(Fx::from_voxels)
            .map_err(|_| Error::Overflow("a column"))
    };
    Ok([fx(column[0])?, fx(column[1])?])
}
