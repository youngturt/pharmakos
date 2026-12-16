// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The world's side of tampering (M6; [`crate::tamper`];
//! `docs/design/study.md`, sections 3.4, 3.5 and 3.8): what a commander finds
//! on arrival, the strip, the mend an install makes, the marks against a
//! Stake, the scan, and the hash blocks.

use super::World;
use crate::events::{Emission, EventKind};
use crate::interpreter::{StepFailure, VisitState};
use crate::knowledge::{AssetId, Position};
use crate::math::fixed::Fx;
use crate::rote::{Machine, Runs};
use crate::sight::RadiusOnly;
use crate::tables::{BeaconId, SeatId, StructureKind};
use crate::tamper::{Act, Found, HandAtWork, Mark, ScanFound, Stripped};

/// The stripped block's tag in the state hash, after the kin tag's 18.
const STRIPPED_HASH_TAG: u8 = 19;

/// The doubt block's tag in the state hash, after the stripped block's.
const DOUBT_HASH_TAG: u8 = 20;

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
        self.machine_on(beacon, [i32::from(x), i32::from(y)], meter)
            .map(|(row, kind)| Found::Machine { row, kind })
            .ok_or(StepFailure::NoSuchMachine)
    }

    /// The finished machine homed to `beacon` that stands on `column`: its row
    /// and its kind. One unit to `meter` a structure row read.
    fn machine_on(
        &self,
        beacon: BeaconId,
        column: [i32; 2],
        meter: &dyn crate::seams::Meter,
    ) -> Option<(usize, StructureKind)> {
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
                self.finished_machine(row, beacon).map(|kind| (row, kind))
            });
        meter.rows(read);
        found
    }

    /// What a commander working at `at` strips once it is done: the Stake
    /// `beacon` where `at` is its key-core's column, and otherwise the finished
    /// machine homed to it there. `None` where that target is gone.
    pub(crate) fn worked_at(&self, beacon: BeaconId, at: [Fx; 3]) -> Option<Stripped> {
        let row = self.beacons.row_of(beacon).ok()?.index();
        if !self.beacons.stands(row) {
            return None;
        }
        let column = crate::targeting::column_of(at);
        if column == crate::targeting::column_of(*self.beacons.positions().get(row)?) {
            return Some(Stripped::Stake);
        }
        self.machine_on(beacon, column, &())
            .map(|(_, kind)| Stripped::Machine(kind))
    }

    /// The tampering `seat`'s commander has under way, its handshake among it:
    /// where, at what, and how long is left. `None` while it does none, and
    /// where its target is already gone, so that its work breaks at its next
    /// decision. Read-only, and read by no phase: what a client draws.
    #[must_use]
    pub fn hand_at_work(&self, seat: SeatId) -> Option<HandAtWork> {
        let (state, _) = self
            .interpreter
            .states()
            .iter()
            .zip(self.seats.seats())
            .find(|(_, held)| **held == seat.raw())?;
        let working = match state.stage {
            VisitState::Tampering => true,
            VisitState::TamperHandshake => false,
            VisitState::NotStarted
            | VisitState::Running
            | VisitState::Handshake
            | VisitState::Committing
            | VisitState::Deploying => return None,
        };
        let beacon = BeaconId::new(state.visit_beacon);
        let at = crate::interpreter::exec::pinned_point(state.pinned_at)?;
        Some(HandAtWork {
            beacon,
            at,
            strips: self.worked_at(beacon, at)?,
            working,
            left: state.visit_due.saturating_sub(self.tick.raw()),
        })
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

    /// Put `beacon` in doubt, as a mark against it does, its benches' loose
    /// proof and the Push's clean book with it, and tell nobody: `false` when
    /// it is no live Stake of a seat's.
    ///
    /// Fixture API: a Stake falls in doubt by a mark against it, a hand seen
    /// at work or its Proving House's log.
    pub fn doubt_directly(&mut self, beacon: BeaconId) -> bool {
        let Ok(row) = self.beacons.row_of(beacon) else {
            return false;
        };
        if self.standing_stake(row.index()).is_none() {
            return false;
        }
        let owner = self.seat_of_beacon(beacon);
        self.put_in_doubt(owner, beacon, row.index());
        true
    }

    /// What a mark against the Stake `beacon` of `owner`'s changes: it is in
    /// doubt, its benches' loose proof is void, and the Push's book is marked,
    /// since the owner's scan may end the doubt before this tick's study pass
    /// reads it.
    fn put_in_doubt(&mut self, owner: SeatId, beacon: BeaconId, row: usize) {
        if let Some(slot) = self.beacons.in_doubt_mut().get_mut(row) {
            *slot = true;
        }
        self.study.void_loose(beacon.raw());
        self.study.mark_book(owner.raw(), beacon.raw());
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
    /// row read, and a beacon row where a core's own gun is among them.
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
        if owner.and_then(|owner| crate::power::core_of_metered(self, SeatId::new(owner), meter))
            == Some(beacon)
            && let Some(slot) = self.beacons.stripped_mut().get_mut(row.index())
        {
            *slot = stripped;
        }
    }

    /// What a scan of the Stake `beacon` would find as the world stands now:
    /// its stripped machines by kind, a core's own gun among them, and its
    /// doubt. One unit to `meter` a structure row read.
    pub(crate) fn scan_finds(
        &self,
        beacon: BeaconId,
        meter: &dyn crate::seams::Meter,
    ) -> ScanFound {
        let mut found = ScanFound::default();
        let Ok(stake) = self.beacons.row_of(beacon) else {
            return found;
        };
        let rows = crate::math::index::row(self.structures.len());
        meter.rows(rows);
        for (row, stripped) in self.structures.stripped().iter().enumerate() {
            if !*stripped {
                continue;
            }
            let count = match self.finished_machine(row, beacon) {
                Some(StructureKind::Sentry) => &mut found.sentries,
                Some(StructureKind::Autocannon) => &mut found.autocannons,
                Some(StructureKind::Mortar) => &mut found.mortars,
                _ => continue,
            };
            // E7: rule: the structure table holds far fewer rows than a u16 counts
            *count = count.saturating_add(1);
        }
        found.core = self.beacons.stripped().get(stake.index()) == Some(&true);
        found.doubt = self.beacons.in_doubt().get(stake.index()) == Some(&true);
        found
    }

    /// How many ticks a scan of the Stake `beacon` takes, as the world stands
    /// at its first tick (`study.md`, section 3.8): the base, and as much
    /// again for each stripped machine as the rules say.
    pub(crate) fn scan_length(&self, beacon: BeaconId, meter: &dyn crate::seams::Meter) -> u32 {
        self.rules
            .study()
            .scan_length(self.scan_finds(beacon, meter).stripped())
    }

    /// The commander's scan of its seat's own Stake `beacon`, done
    /// (`study.md`, section 3.8): every stripped machine there runs its
    /// Stake's install again, a doubt ends, and the seat is told what was
    /// found. A scan that found something, or ended a doubt, restarts the
    /// Stake's run; one that did neither is filed for this tick's study pass
    /// as the countersign and leaves the run as it was.
    pub(crate) fn scan(&mut self, beacon: BeaconId, meter: &dyn crate::seams::Meter) {
        let Ok(row) = self.beacons.row_of(beacon) else {
            return;
        };
        let Some(seat) = self.beacons.seats().get(row.index()).copied() else {
            return;
        };
        let found = self.scan_finds(beacon, meter);
        if found.stripped() > 0 {
            self.set_stripped(beacon, None, false, meter);
        }
        if let Some(slot) = self.beacons.in_doubt_mut().get_mut(row.index()) {
            *slot = false;
        }
        if found.is_clean() {
            self.study.file_countersign(beacon.raw());
        } else {
            self.study.restart_run(seat, beacon.raw());
        }
        self.emit_at_stake(EventKind::StakeScanned, seat, beacon.raw(), found.encode());
    }

    /// The tick's marks against Stakes (`study.md`, sections 3.4 and 3.9),
    /// first in the study pass, in ascending beacon row: an enemy commander
    /// the Stake's seat sees at work there, else a machine its House's log
    /// finds running other than its install. Only a Stake not in doubt is
    /// marked. A mark puts it in doubt and voids its benches' loose proof;
    /// and a Stake in doubt this tick has its book marked for the Push.
    pub(super) fn mark_stakes(&mut self) {
        let anyone_at_work = self
            .interpreter
            .states()
            .iter()
            .any(|state| state.stage == VisitState::Tampering);
        let anything_stripped =
            self.structures.stripped().contains(&true) || self.beacons.stripped().contains(&true);
        if anyone_at_work || anything_stripped {
            for row in 0..crate::math::index::row(self.beacons.len()) {
                if self.beacons.in_doubt().get(row) != Some(&false) {
                    continue;
                }
                let Some((owner, beacon)) = self.standing_stake(row) else {
                    continue;
                };
                let hand = if anyone_at_work {
                    self.hand_seen(owner, beacon)
                } else {
                    None
                };
                let Some((mark, at)) = hand.or_else(|| self.log_anomaly(owner, beacon, row)) else {
                    continue;
                };
                self.mark(owner, beacon, row, mark, at);
            }
        }
        if !self.beacons.in_doubt().contains(&true) {
            return;
        }
        for row in 0..crate::math::index::row(self.beacons.len()) {
            if self.beacons.in_doubt().get(row) == Some(&true)
                && let Some((owner, beacon)) = self.standing_stake(row)
            {
                self.study.mark_book(owner.raw(), beacon.raw());
            }
        }
    }

    /// The Stake in beacon row `row` and its seat, while it stands and its
    /// seat is in the match.
    fn standing_stake(&self, row: usize) -> Option<(SeatId, BeaconId)> {
        let seat = *self.beacons.seats().get(row)?;
        (self.beacons.stands(row) && self.seat_is_in_match(seat)).then_some((
            SeatId::new(seat),
            BeaconId::new(*self.beacons.ids().get(row)?),
        ))
    }

    /// The first enemy commander, in seat order, at work on a tampering act
    /// at `beacon` where a sensor of `owner`'s sees it, with the place it
    /// works at.
    fn hand_seen(&self, owner: SeatId, beacon: BeaconId) -> Option<(Mark, [Fx; 3])> {
        self.interpreter
            .states()
            .iter()
            .zip(self.seats.seats())
            .find_map(|(state, seat)| {
                if state.stage != VisitState::Tampering || state.visit_beacon != beacon.raw() {
                    return None;
                }
                let at = crate::interpreter::exec::pinned_point(state.pinned_at)?;
                self.hand_at(owner, SeatId::new(*seat), beacon, at, &())
            })
    }

    /// The mark `by`'s commander makes working at `at`, a machine of the Stake
    /// `beacon` or its key-core, where a sensor of `owner`'s sees it. `None`
    /// too where the machine it worked at is gone: that work breaks at its
    /// commander's next decision, and a hand at nothing is no mark.
    fn hand_at(
        &self,
        owner: SeatId,
        by: SeatId,
        beacon: BeaconId,
        at: [Fx; 3],
        meter: &dyn crate::seams::Meter,
    ) -> Option<(Mark, [Fx; 3])> {
        if by == owner {
            return None;
        }
        let commander = self.units.row_of(self.commander_of(by)?).ok()?.index();
        if !self.units.hit_points().get(commander)?.is_alive() {
            return None;
        }
        let stands_at = *self.units.positions().get(commander)?;
        if !self.sees_place(owner, stands_at, meter) {
            return None;
        }
        let column = crate::targeting::column_of(at);
        let stake = self.beacons.row_of(beacon).ok()?.index();
        let key_core = crate::targeting::column_of(*self.beacons.positions().get(stake)?);
        let machine = if column == key_core {
            None
        } else {
            let (_, kind) = self.machine_on(beacon, column, meter)?;
            Some(kind)
        };
        Some((Mark::HandSeen { by, machine }, at))
    }

    /// Mark the Stake `beacon` for the work `by`'s commander finishes there
    /// this decision, at `at`, where it is not in doubt already and its seat
    /// sees the hand. [`World::mark_stakes`] reads work still going, so a
    /// Stake whose own commander's scan ended the doubt earlier in this same
    /// decision would be left clean with a gun just stripped; a scan later in
    /// the decision finds the strip and mends it. `meter` is the decision's:
    /// one unit a sensor and a structure row read.
    pub(crate) fn mark_finished_work(
        &mut self,
        by: SeatId,
        beacon: BeaconId,
        at: [Fx; 3],
        meter: &dyn crate::seams::Meter,
    ) {
        let Ok(row) = self.beacons.row_of(beacon) else {
            return;
        };
        let row = row.index();
        if self.beacons.in_doubt().get(row) != Some(&false) {
            return;
        }
        if let Some((owner, _)) = self.standing_stake(row)
            && let Some((mark, at)) = self.hand_at(owner, by, beacon, at, meter)
        {
            self.mark(owner, beacon, row, mark, at);
        }
    }

    /// What tampering left on the beacon row `row` goes as its Stake falls:
    /// the doubt, and the strip of a core's own gun. A core keeps its row for
    /// the rest of the match, so neither may outlast it there.
    pub(super) fn forget_tampering(&mut self, row: usize) {
        if let Some(slot) = self.beacons.in_doubt_mut().get_mut(row) {
            *slot = false;
        }
        if let Some(slot) = self.beacons.stripped_mut().get_mut(row) {
            *slot = false;
        }
    }

    /// Whether a sensor of `seat`'s sees `place` now, as its sightings are
    /// taken ([`crate::survey::record_sightings`]). One unit to `meter` a
    /// sensor's position read.
    fn sees_place(&self, seat: SeatId, place: [Fx; 3], meter: &dyn crate::seams::Meter) -> bool {
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.sensor_at_metered(at, meter) {
            at = next;
            if sensor.seat == seat && sensor.sees(&RadiusOnly, place) {
                return true;
            }
        }
        false
    }

    /// The first machine of the Stake's, in row order and a core's own gun
    /// last, that is stripped while the Stake holds an install for its kind
    /// that is not its basic rote, where a finished, lit House of the Stake's
    /// keeps the log.
    fn log_anomaly(&self, owner: SeatId, beacon: BeaconId, row: usize) -> Option<(Mark, [Fx; 3])> {
        if !self.keeps_a_log(owner, beacon) {
            return None;
        }
        let differs = |machine: Machine| {
            let mut installed = self.rotes.installed(beacon, machine).peekable();
            installed.peek().is_some() && !installed.eq(machine.basic().iter().copied())
        };
        for (at, stripped) in self.structures.stripped().iter().enumerate() {
            if *stripped
                && let Some(kind) = self.finished_machine(at, beacon)
                && differs(Machine::Structure(kind))
            {
                let place = *self.structures.positions().get(at)?;
                let machine = Some(kind);
                return Some((Mark::LogAnomaly { machine }, place));
            }
        }
        (self.beacons.stripped().get(row) == Some(&true) && differs(Machine::Core)).then_some((
            Mark::LogAnomaly { machine: None },
            *self.beacons.positions().get(row)?,
        ))
    }

    /// Put the Stake `beacon` of `owner`'s in doubt for `mark`, made at `at`
    /// ([`World::put_in_doubt`]), and tell its seat.
    fn mark(&mut self, owner: SeatId, beacon: BeaconId, row: usize, mark: Mark, at: [Fx; 3]) {
        self.put_in_doubt(owner, beacon, row);
        let mut emission = Emission::of(EventKind::MarkedAgainst)
            .seat(owner)
            .at(Position::from_array(at))
            .value(mark.encode());
        if let Ok(asset) = AssetId::of_beacon(beacon) {
            emission = emission.subject(asset);
        }
        self.emit(self.tick, emission);
    }

    /// The doubt block (M6's `tamp1`): **nothing while no Stake is in doubt**,
    /// so a match nobody tampers in keeps its chain; otherwise its tag, how
    /// many beacon rows are in doubt, and each such row (decisions-log item
    /// 136's block rule).
    pub(super) fn encode_doubt(&self, enc: &mut crate::encoding::Enc) {
        let in_doubt = self.beacons.in_doubt();
        let count = in_doubt.iter().filter(|on| **on).count();
        if count == 0 {
            return;
        }
        enc.u8(DOUBT_HASH_TAG);
        enc.len(super::table_len(count));
        for (row, on) in (0_u32..).zip(in_doubt) {
            if *on {
                enc.u32(row);
            }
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
    use crate::study::StakeRow;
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

    /// Finished work a seat sees marks its Stake there and then, charges the
    /// decision for every sensor and row it read, and costs the Push its clean
    /// book though a scan ends the doubt before the study pass.
    #[test]
    fn finished_work_is_marked_counted_and_costs_the_book() {
        let (mut world, beacon, row, gun, _) = stake();
        let at = world.standing_point([i32::from(gun[0]), i32::from(gun[1]), 0]);
        let hand = world
            .commander_of(MINE)
            .unwrap_or_else(|| panic!("a commander"));
        assert!(world.place_unit_directly(hand, at));
        let units = crate::seams::UnitTally::new();
        world.mark_finished_work(MINE, beacon, at, &units);
        let stake = world
            .beacons
            .row_of(beacon)
            .unwrap_or_else(|error| panic!("{error:?}"))
            .index();
        assert_eq!(world.beacons.in_doubt().get(stake), Some(&true));
        let structures = u64::try_from(row).unwrap_or_else(|_| panic!("a row")) + 1;
        let read = units.read().unwrap_or_else(|_| panic!("a count"));
        assert!(
            read > structures,
            "{read}: the rows up to the gun, and the sensors before them"
        );
        world.scan(beacon, &());
        assert_eq!(world.beacons.in_doubt().get(stake), Some(&false));
        assert!(
            world
                .study
                .stake(THEIRS.raw(), beacon.raw())
                .is_some_and(|stake| stake.has(StakeRow::BOOK_MARKED))
        );
        // A Stake in doubt already is read no further.
        world.mark_finished_work(MINE, beacon, at, &());
        let again = crate::seams::UnitTally::new();
        world.mark_finished_work(MINE, beacon, at, &again);
        assert_eq!(again.read().unwrap_or_else(|_| panic!("a count")), 0);
    }
}
