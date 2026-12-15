// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The world's side of tampering (M6's `tamp0`; [`crate::tamper`];
//! `docs/design/study.md`, section 3.5): what a commander finds on arrival,
//! the strip, the mend an install makes, and the hash block.

use super::World;
use crate::interpreter::StepFailure;
use crate::rote::{Machine, Runs};
use crate::tables::{BeaconId, SeatId, StructureKind};
use crate::tamper::{Act, Found};

/// The stripped block's tag in the state hash, after the kin tag's 18.
const STRIPPED_HASH_TAG: u8 = 19;

impl World {
    /// Which rote the gun in the structure row `row` runs: the installed one,
    /// or its kind's basic one while it is stripped.
    pub(crate) fn structure_runs(&self, row: usize) -> Runs {
        Runs::of(self.structures.stripped().get(row) == Some(&true))
    }

    /// Which rote the core's own gun of the beacon row `row` runs.
    pub(crate) fn core_runs(&self, row: usize) -> Runs {
        Runs::of(self.beacons.stripped().get(row) == Some(&true))
    }

    /// The machine in the structure row `row`, when it is a finished,
    /// standing one homed to `beacon`: what a strip reaches and an install
    /// mends.
    fn finished_machine(&self, row: usize, beacon: BeaconId) -> Option<StructureKind> {
        let structures = &self.structures;
        if structures.homes().get(row) != Some(&beacon)
            || structures.building().get(row) != Some(&false)
            || !structures.hit_points().get(row)?.is_alive()
        {
            return None;
        }
        let kind = StructureKind::from_id(*structures.kinds().get(row)?)?;
        Machine::of_kind(kind).map(|_| kind)
    }

    /// What `act` finds at the Stake `beacon`, for a commander of `seat` that
    /// has reached its target. One unit to `meter` a structure row read.
    ///
    /// # Errors
    ///
    /// [`StepFailure::BeaconGone`] when no other seat's Stake stands there any
    /// more, and [`StepFailure::NoSuchMachine`] when no finished machine of
    /// the Stake's stands on the named column.
    pub(crate) fn tamper_target(
        &self,
        seat: SeatId,
        beacon: BeaconId,
        act: Act,
        meter: &dyn crate::seams::Meter,
    ) -> Result<Found, StepFailure> {
        let row = self
            .beacons
            .row_of(beacon)
            .map_err(|_| StepFailure::BeaconGone)?
            .index();
        let stands = self
            .beacons
            .hit_points()
            .get(row)
            .is_some_and(|hp| hp.is_alive());
        let owner = self.beacons.seats().get(row).copied().map(SeatId::new);
        if !stands || owner.is_none_or(|owner| owner == seat || !owner.is_some()) {
            return Err(StepFailure::BeaconGone);
        }
        let Act::StripMachine { at: [x, y, _] } = act else {
            return Ok(Found::Stake);
        };
        let column = [i32::from(x), i32::from(y)];
        let mut read: usize = 0;
        let found = self
            .structures
            .positions()
            .iter()
            .enumerate()
            .find_map(|(row, at)| {
                read = read.saturating_add(1);
                if crate::targeting::column_of(*at) != column {
                    return None;
                }
                self.finished_machine(row, beacon)
                    .map(|kind| Found::Machine { row, kind })
            });
        meter.rows(read);
        found.ok_or(StepFailure::NoSuchMachine)
    }

    /// Strip what [`World::tamper_target`] found at `beacon`. Stripping a
    /// machine that is stripped already, or one whose Stake installed
    /// nothing for it, changes nothing it does.
    pub(crate) fn strip(
        &mut self,
        beacon: BeaconId,
        found: Found,
        meter: &dyn crate::seams::Meter,
    ) {
        match found {
            Found::Machine { row, .. } => {
                if let Some(slot) = self.structures.stripped_mut().get_mut(row) {
                    *slot = true;
                }
            }
            Found::Stake => self.set_stripped(beacon, None, true, meter),
        }
    }

    /// Strip the Stake `beacon` directly, as a commander's finished work
    /// does, telling no line: `false` for a beacon with no live row.
    ///
    /// Fixture API: a playbook strips through a `tamper` row, whose commander
    /// walks there and works for it.
    pub fn strip_directly(&mut self, beacon: BeaconId) -> bool {
        if self.beacons.row_of(beacon).is_err() {
            return false;
        }
        self.strip(beacon, Found::Stake, &());
        true
    }

    /// Mend every machine of `machine`'s kind homed to `beacon`: its own
    /// seat's commander has just installed a rote for it there by hand.
    pub(crate) fn mend(
        &mut self,
        beacon: BeaconId,
        machine: Machine,
        meter: &dyn crate::seams::Meter,
    ) {
        self.set_stripped(beacon, Some(machine), false, meter);
    }

    /// Write the stripped flag of every finished machine homed to `beacon`,
    /// of `only` one kind when it names one. One unit to `meter` a structure
    /// row read.
    fn set_stripped(
        &mut self,
        beacon: BeaconId,
        only: Option<Machine>,
        stripped: bool,
        meter: &dyn crate::seams::Meter,
    ) {
        let rows = crate::math::index::row(self.structures.len());
        meter.rows(rows);
        for row in 0..rows {
            let Some(kind) = self.finished_machine(row, beacon) else {
                continue;
            };
            if only.is_none_or(|only| only == Machine::Structure(kind))
                && let Some(slot) = self.structures.stripped_mut().get_mut(row)
            {
                *slot = stripped;
            }
        }
        if only.is_some_and(|only| only != Machine::Core) {
            return;
        }
        let Ok(row) = self.beacons.row_of(beacon) else {
            return;
        };
        let owner = self.beacons.seats().get(row.index()).copied();
        if owner.and_then(|owner| crate::power::core_of(self, SeatId::new(owner))) == Some(beacon)
            && let Some(slot) = self.beacons.stripped_mut().get_mut(row.index())
        {
            *slot = stripped;
        }
    }

    /// The stripped block (M6's `tamp0`): **nothing while nothing is
    /// stripped**, so a match nobody tampers in keeps its chain; otherwise
    /// its tag, then how many structure rows are stripped and each such row,
    /// then how many beacon rows' own guns are and each such row, in the
    /// tables' order (decisions-log item 136's block rule).
    pub(super) fn encode_stripped(&self, enc: &mut crate::encoding::Enc) {
        let tables = [self.structures.stripped(), self.beacons.stripped()];
        if tables.iter().all(|flags| !flags.contains(&true)) {
            return;
        }
        enc.u8(STRIPPED_HASH_TAG);
        for flags in tables {
            let count = flags.iter().filter(|on| **on).count();
            enc.len(super::table_len(count));
            for (row, on) in (0_u32..).zip(flags) {
                if *on {
                    enc.u32(row);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::interpreter::StepFailure;
    use crate::rules::RulesTable;
    use crate::runner::MatchSettings;
    use crate::seams::MandateKind;
    use crate::tables::{BeaconId, PRIORITY_NORMAL, SeatId, StructureKind};
    use crate::tamper::{Act, Found};
    use crate::world::{World, WorldConfig};

    const MINE: SeatId = SeatId::new(0);
    const THEIRS: SeatId = SeatId::new(1);

    /// A two-seat world with seat 1's Stake halfway between the cores, a
    /// mortar six columns east of it and a Generator six north, both homed to
    /// it: the Stake, the mortar's row and a voxel of each building's column.
    fn stake() -> (World, BeaconId, usize, [i16; 3], [i16; 3]) {
        let rules = RulesTable::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("rules")
                .join("rules.v1.json"),
        )
        .unwrap_or_else(|error| panic!("the committed rules table loads: {error}"));
        let mut world = World::new(&WorldConfig {
            match_seed: crate::DETERMINISM_MATCH_SEED,
            seats: 2,
            rules,
            match_settings: MatchSettings::default(),
        })
        .unwrap_or_else(|error| panic!("the committed table describes a world: {error}"));
        let column = |index: usize| {
            let at = world.beacons.positions().get(index).copied();
            at.map_or([0, 0], crate::targeting::column_of)
        };
        let ([ax, ay], [bx, by]) = (column(0), column(1));
        let (x, y) = (i32::midpoint(ax, bx), i32::midpoint(ay, by));
        let here = world.standing_point([x, y, 0]);
        let beacon = world
            .place_beacon_directly(THEIRS, here, MandateKind::None, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a beacon for seat 1"));
        let mut raise = |kind, x: i32, y: i32| {
            let at = world.standing_point([x, y, 0]);
            world
                .raise_structure(THEIRS, beacon, kind, at)
                .unwrap_or_else(|| panic!("a {kind:?}"))
        };
        let mortar = raise(StructureKind::Mortar, x + 6, y);
        let _ = raise(StructureKind::Generator, x, y + 6);
        let row = world
            .structures
            .row_of(mortar)
            .unwrap_or_else(|error| panic!("{error:?}"))
            .index();
        let voxel = |x: i32, y: i32| {
            let axis = |value: i32| i16::try_from(value).unwrap_or_else(|_| panic!("a voxel"));
            [axis(x), axis(y), 1]
        };
        (world, beacon, row, voxel(x + 6, y), voxel(x, y + 6))
    }

    /// A gun still going up is no machine yet: nothing strips it, alone or
    /// with its Stake, and a Stake's strip reaches its guns alone.
    #[test]
    fn a_frame_is_not_stripped_and_a_generator_is_no_gun() {
        let (mut world, beacon, row, gun, power) = stake();
        let act = Act::StripMachine { at: gun };
        assert_eq!(
            world.tamper_target(MINE, beacon, act, &()),
            Ok(Found::Machine {
                row,
                kind: StructureKind::Mortar
            })
        );
        assert_eq!(
            world.tamper_target(MINE, beacon, Act::StripMachine { at: power }, &()),
            Err(StepFailure::NoSuchMachine)
        );
        if let Some(slot) = world.structures.building_mut().get_mut(row) {
            *slot = true;
        }
        assert_eq!(
            world.tamper_target(MINE, beacon, act, &()),
            Err(StepFailure::NoSuchMachine)
        );
        assert!(world.strip_directly(beacon));
        assert!(!world.structures.stripped().contains(&true));
        if let Some(slot) = world.structures.building_mut().get_mut(row) {
            *slot = false;
        }
        assert!(world.strip_directly(beacon));
        for (at, on) in world.structures.stripped().iter().enumerate() {
            assert_eq!(*on, at == row, "the gun, and never the Generator");
        }
    }

    /// A seat's own Stake is no Stake to tamper with, and a machine is looked
    /// for at the named Stake alone.
    #[test]
    fn only_another_seats_stake_is_tampered_with() {
        let (world, beacon, _, gun, _) = stake();
        let machine = Act::StripMachine { at: gun };
        for act in [Act::StripStake, machine] {
            assert_eq!(
                world.tamper_target(THEIRS, beacon, act, &()),
                Err(StepFailure::BeaconGone)
            );
        }
        assert_eq!(
            world.tamper_target(MINE, beacon, Act::StripStake, &()),
            Ok(Found::Stake)
        );
        let keep = crate::power::core_of(&world, THEIRS).unwrap_or_else(|| panic!("a core"));
        assert_eq!(
            world.tamper_target(MINE, keep, machine, &()),
            Err(StepFailure::NoSuchMachine),
            "homed to the other Stake"
        );
    }
}
