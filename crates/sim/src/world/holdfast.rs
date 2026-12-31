// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The world's side of holdfast (S4's slice 2; [`crate::holdfast`];
//! `docs/design/holdfast.md`): the press, the settlement's entry, the match
//! setting's vouch on a founding Stake, the surety pass (M4) and the
//! challenge pass.

use super::World;
use crate::events::{Emission, EventKind};
use crate::holdfast::{Grade, HoldfastDrop, Press, VouchedBy, WardChange};
use crate::ids::Row;
use crate::interpreter::StepFailure;
use crate::knowledge::{AssetId, Position};
use crate::math::fixed::{Fx, Sq};
use crate::tables::{BeaconId, QuarterTurns, SeatId, StructureId, StructureKind, UnitId};

/// A gun that challenges on this beat (every gun from M3; decisions-log item
/// 299): a structure gun standing, finished and of a seat, whose Stake is
/// live, or a seat's core, whose gun runs off the bore; in either case Vouched
/// in force at the beacon whose rote it runs, and that rote holding a card
/// that reads a challenge.
#[derive(Clone, Copy, Debug)]
pub(super) struct Challenger {
    /// The gun: a structure's asset id, or the core's beacon's.
    pub(super) id: AssetId,
    /// Which machine it is.
    pub(super) machine: crate::rote::Machine,
    pub(super) seat: u8,
    pub(super) at: [Fx; 3],
    pub(super) reach: Fx,
    /// The way a Sentry's arc faces; `None` for a gun that senses its whole
    /// reach.
    pub(super) facing: Option<QuarterTurns>,
    /// Its own eyes ([`World::sensor_of`]; M7's `sense1a`): what it holds a
    /// challenge through, never its seat's whole picture. `None` sees
    /// nothing.
    pub(super) eyes: Option<crate::sight::Sensor>,
}

impl World {
    /// The holdfast table: each seat's entered mark, every challenge and
    /// every told skip ([`crate::holdfast::HoldfastTable`]).
    #[must_use]
    pub const fn holdfast(&self) -> &crate::holdfast::HoldfastTable {
        &self.holdfast
    }

    /// The grade in force at `beacon`, or `None` for a beacon with no live
    /// row: its pressed record, read with whether the seat's network joined
    /// it at the last tick's end ([`crate::cable::Network`]).
    #[must_use]
    pub fn grade_in_force(&self, beacon: BeaconId) -> Option<Grade> {
        let row = self.beacons.row_of(beacon).ok()?;
        let record = *self.beacons.pressed().get(row.index())?;
        Some(crate::holdfast::grade_in_force(
            record,
            self.network.is_joined(row.index()),
            self.wards.is_warded(row.index()),
        ))
    }

    /// Whether `beacon` was a ward at the last tick's end (M4, surety;
    /// [`crate::holdfast::Wards`]): `false` for a beacon with no live row.
    #[must_use]
    pub fn is_warded(&self, beacon: BeaconId) -> bool {
        self.beacons
            .row_of(beacon)
            .is_ok_and(|row| self.wards.is_warded(row.index()))
    }

    /// Whether `beacon` is a guarantor: it stands, of a seat, and its record
    /// holds an underwrite on a hand vouch ([`crate::holdfast::is_guarantor`]).
    #[must_use]
    pub fn is_guarantor(&self, beacon: BeaconId) -> bool {
        self.beacons
            .row_of(beacon)
            .is_ok_and(|row| self.guarantor_at(row.index()))
    }

    /// The guarantors whose holdings cover `beacon`, lowest id first (the
    /// one `ward_covered` names first), when the beacon is a ward at the last
    /// tick's end; empty
    /// otherwise. The pass's own test ([`World::covers`]), read again from
    /// the world as it stands, which is the world the last tick's end left
    /// whenever a seat is told it.
    #[must_use]
    pub fn guarantors_of(&self, beacon: BeaconId) -> Vec<BeaconId> {
        let Ok(row) = self.beacons.row_of(beacon) else {
            return Vec::new();
        };
        let ward = row.index();
        if !self.wards.is_warded(ward) {
            return Vec::new();
        }
        let mut found = Vec::new();
        for guarantor in 0..self.beacons.ids().len() {
            if self.covers(guarantor, ward)
                && let Some(id) = self.beacons.ids().get(guarantor)
            {
                found.push(BeaconId::new(*id));
            }
        }
        found.sort_unstable();
        found
    }

    /// Whether the beacon at row `index` is a guarantor: it stands, of a
    /// seat, and its record holds an underwrite on a hand vouch.
    fn guarantor_at(&self, index: usize) -> bool {
        self.beacons.stands(index)
            && self
                .beacons
                .seats()
                .get(index)
                .is_some_and(|seat| SeatId::new(*seat).is_some())
            && self
                .beacons
                .pressed()
                .get(index)
                .is_some_and(|record| crate::holdfast::is_guarantor(*record))
    }

    /// Whether the beacon at row `index` may be a ward of a guarantor of
    /// `seat`: it stands, of that seat, the Ledger has entered it, and its
    /// record holds no hand vouch (`holdfast.md`, section 7).
    fn may_be_ward(&self, index: usize, seat: u8) -> bool {
        if !self.beacons.stands(index) || self.beacons.seats().get(index) != Some(&seat) {
            return false;
        }
        let unvouched = self
            .beacons
            .pressed()
            .get(index)
            .is_some_and(|record| *record & crate::holdfast::Pressed::VOUCHED == 0);
        let entered = match (
            self.beacons.ordinals().get(index),
            self.seat_row(SeatId::new(seat)),
        ) {
            (Some(ordinal), Some(seat_index)) => {
                self.holdfast.entered_of(seat_index).is_some_and(|entered| {
                    crate::holdfast::may_vouch(self.match_state.first_round(), *ordinal, entered)
                })
            }
            _ => false,
        };
        unvouched && entered
    }

    /// Whether the guarantor at row `guarantor` covers the beacon at row
    /// `ward`: both of one seat, the first a guarantor, the second one that
    /// may be a ward, and the second standing inside the first's holding (its
    /// sphere, grown by a Resonance Spire as the ground it holds is).
    fn covers(&self, guarantor: usize, ward: usize) -> bool {
        if guarantor == ward || !self.guarantor_at(guarantor) {
            return false;
        }
        let (Some(seat), Some(id), Some(at)) = (
            self.beacons.seats().get(guarantor).copied(),
            self.beacons.ids().get(guarantor).copied(),
            self.beacons.positions().get(ward).copied(),
        ) else {
            return false;
        };
        self.may_be_ward(ward, seat)
            && crate::mandate::Sphere::of(self, BeaconId::new(id))
                .is_some_and(|sphere| sphere.holds_point(at))
    }

    /// The tick's surety pass, after the cable pass (M4; `holdfast.md`,
    /// section 7): who is a ward is worked out again from the pressed
    /// records, the Ledger's entry, the beacons' places and the guarantors'
    /// holdings, and each change is told when `tell` ([`World::tell_wards`]).
    /// It holds until the next tick's end, so a guarantor lost in one tick's
    /// fighting drops its wards from the next.
    pub(super) fn surety_pass(&mut self, tell: bool) {
        let rows = self.beacons.ids().len();
        let mut wards = core::mem::take(&mut self.wards);
        wards.begin(rows);
        for guarantor in 0..rows {
            if !self.guarantor_at(guarantor) {
                continue;
            }
            let (Some(seat), Some(id)) = (
                self.beacons.seats().get(guarantor).copied(),
                self.beacons.ids().get(guarantor).copied(),
            ) else {
                self.holdfast.count(HoldfastDrop::WardUnread);
                continue;
            };
            let Some(sphere) = crate::mandate::Sphere::of(self, BeaconId::new(id)) else {
                self.holdfast.count(HoldfastDrop::WardUnread);
                continue;
            };
            for ward in 0..rows {
                if ward != guarantor
                    && self.may_be_ward(ward, seat)
                    && self
                        .beacons
                        .positions()
                        .get(ward)
                        .is_some_and(|at| sphere.holds_point(*at))
                {
                    wards.cover_with(ward, BeaconId::new(id));
                }
            }
        }
        if tell {
            self.tell_wards(&wards);
        }
        wards.forget_before();
        self.wards = wards;
    }

    /// Tell each Stake whose ward-ness this pass changed: `ward_covered` for
    /// one a guarantor now covers, and `ward_dropped` for one none covers now
    /// while it stands with no hand vouch. A ward that fell is told by
    /// `beacon_destroyed`, and one vouched by hand by `stake_vouched`.
    fn tell_wards(&mut self, wards: &crate::holdfast::Wards) {
        for change in wards.changes() {
            let (row, kind, guarantor) = match change {
                WardChange::Covered { row, by } => (row, EventKind::WardCovered, by),
                WardChange::Dropped { row, was } => (row, EventKind::WardDropped, was),
            };
            let (Some(seat), Some(record), Some(beacon), Some(place)) = (
                self.beacons
                    .seats()
                    .get(row)
                    .map(|seat| SeatId::new(*seat))
                    .filter(|seat| seat.is_some()),
                self.beacons.pressed().get(row).copied(),
                self.beacons.ids().get(row).copied(),
                self.beacons.positions().get(row).copied(),
            ) else {
                self.holdfast.count(HoldfastDrop::WardUnread);
                continue;
            };
            if !self.beacons.stands(row) || record & crate::holdfast::Pressed::VOUCHED != 0 {
                continue;
            }
            let (Ok(guarantor), Ok(ward)) = (
                AssetId::of_beacon(guarantor),
                AssetId::of_beacon(BeaconId::new(beacon)),
            ) else {
                self.holdfast.count(HoldfastDrop::WardUnread);
                continue;
            };
            let emission = Emission::of(kind)
                .seat(seat)
                .subject(ward)
                .at(Position::from_array(place))
                .value(i64::from(guarantor.raw()));
            self.emit(self.tick, emission);
        }
    }

    /// Whether the seat's network joins `beacon` to another Stake on the
    /// roll, as the last tick's end worked it out: `false` for a beacon with
    /// no live row.
    #[must_use]
    pub fn is_joined(&self, beacon: BeaconId) -> bool {
        self.beacons
            .row_of(beacon)
            .is_ok_and(|row| self.network.is_joined(row.index()))
    }

    /// The grade the pressed record at `beacon` holds on its own, or `None`
    /// for a beacon with no live row.
    #[must_use]
    pub fn pressed_grade(&self, beacon: BeaconId) -> Option<Grade> {
        let row = self.beacons.row_of(beacon).ok()?;
        let record = *self.beacons.pressed().get(row.index())?;
        Some(crate::holdfast::grade_of_record(record))
    }

    /// Whether the Ledger has entered `beacon`, so a vouch may be pressed
    /// there ([`crate::holdfast::may_vouch`]), or `None` for a beacon with no
    /// live row or of no seat of the match.
    #[must_use]
    pub fn is_entered(&self, beacon: BeaconId) -> Option<bool> {
        let row = self.beacons.row_of(beacon).ok()?;
        let seat = SeatId::new(*self.beacons.seats().get(row.index())?);
        let ordinal = *self.beacons.ordinals().get(row.index())?;
        let seat_index = self.seat_row(seat)?;
        Some(crate::holdfast::may_vouch(
            self.match_state.first_round(),
            ordinal,
            self.holdfast.entered_of(seat_index)?,
        ))
    }

    /// Apply `press` to `beacon`'s pressed record directly, telling no line
    /// and checking nothing: `false` for a beacon with no live row, or a
    /// record the press would leave unreadable (a commission with no vouch).
    ///
    /// Fixture API: a playbook presses through a `press` row
    /// ([`World::commit_press`]), which checks the Ledger's entry and tells
    /// the rise.
    pub fn press_directly(&mut self, beacon: BeaconId, press: Press) -> bool {
        let Ok(row) = self.beacons.row_of(beacon) else {
            return false;
        };
        match self.beacons.pressed_mut().get_mut(row.index()) {
            Some(slot) if crate::holdfast::Pressed::is_known(press.applied(*slot)) => {
                *slot = press.applied(*slot);
                self.hold_the_key_to_the_roll(row.index());
                true
            }
            _ => false,
        }
    }

    /// The match setting's vouch (`holdfast.md`, section 10): under Home
    /// vouched and Warm start every seat's founding Stake, its ordinal 0,
    /// starts with a hand vouch on its record. Run once, when the world is
    /// built; told by no line, since no press made it.
    pub(super) fn vouch_founding_stakes(&mut self) {
        if !self.match_state.first_round().vouches_the_founding_stake() {
            return;
        }
        let rows = self.beacons.len();
        let mut index = 0_usize;
        while index < crate::math::index::row(rows) {
            let founding = self.beacons.ordinals().get(index) == Some(&0)
                && self
                    .beacons
                    .seats()
                    .get(index)
                    .is_some_and(|seat| SeatId::new(*seat).is_some())
                && self.beacons.frees().get(index) == Some(&false);
            if founding && let Some(slot) = self.beacons.pressed_mut().get_mut(index) {
                *slot |= Press::Vouch.bit();
            }
            index = index.saturating_add(1);
        }
    }

    /// Commit a `press` row at `beacon` (S4's slice 2; `gp.v1.PressRow`):
    /// put the press on the beacon's pressed record. Safe to repeat: a press
    /// the record already holds commits and changes nothing, and tells no
    /// line.
    ///
    /// # Errors
    ///
    /// [`StepFailure::NotEntered`] for a vouch at a beacon the Ledger has not
    /// entered ([`crate::holdfast::may_vouch`]),
    /// [`StepFailure::NotVouchedByHand`] for a commission or an underwrite at
    /// a beacon whose record holds no hand vouch
    /// ([`crate::holdfast::may_commission`],
    /// [`crate::holdfast::may_underwrite`]), a ward among them, and
    /// [`StepFailure::BeaconGone`] for a beacon with no live row; each
    /// presses nothing.
    pub(crate) fn commit_press(
        &mut self,
        seat: SeatId,
        beacon: BeaconId,
        press: Press,
        meter: &dyn crate::seams::Meter,
    ) -> Result<(), StepFailure> {
        meter.rows(1);
        let row = self
            .beacons
            .row_of(beacon)
            .map_err(|_| StepFailure::BeaconGone)?;
        let index = row.index();
        // A seat presses only its own Stake's key-core. The visit's own rule
        // already walks the commander to its own beacons alone; this holds
        // the press to it whoever calls, and another seat's beacon is gone
        // as far as this seat's orders go.
        if self.beacons.seats().get(index) != Some(&seat.raw()) {
            return Err(StepFailure::BeaconGone);
        }
        // A scan writes nothing to the record: it mends what it finds, ends a
        // doubt, and where it finds nothing is the countersign (`study.md`
        // section 3.8; [`World::scan`]).
        if press == Press::Scan {
            self.scan(beacon, meter);
            return Ok(());
        }
        // A press the record already holds commits and changes nothing,
        // entered or not: a founding Stake the match setting vouched may be
        // vouched again before the Ledger has entered it.
        let record = *self
            .beacons
            .pressed()
            .get(index)
            .ok_or(StepFailure::BeaconGone)?;
        if press.holds(record) {
            return Ok(());
        }
        match press {
            Press::Vouch => {
                if self.is_entered(beacon) != Some(true) {
                    return Err(StepFailure::NotEntered);
                }
            }
            Press::Commission => {
                if !crate::holdfast::may_commission(record) {
                    return Err(StepFailure::NotVouchedByHand);
                }
            }
            Press::Underwrite => {
                if !crate::holdfast::may_underwrite(record) {
                    return Err(StepFailure::NotVouchedByHand);
                }
            }
            Press::Strike | Press::Scan => {}
        }
        let at = *self
            .beacons
            .positions()
            .get(index)
            .ok_or(StepFailure::BeaconGone)?;
        let slot = self
            .beacons
            .pressed_mut()
            .get_mut(index)
            .ok_or(StepFailure::BeaconGone)?;
        *slot = press.applied(*slot);
        self.hold_the_key_to_the_roll(index);
        let (kind, value) = match press {
            Press::Vouch => (EventKind::StakeVouched, i64::from(VouchedBy::Press.id())),
            Press::Commission => (EventKind::StakeCommissioned, 0),
            Press::Strike => (EventKind::StakeStruck, 0),
            Press::Underwrite => (EventKind::StakeUnderwritten, 0),
            // Filed above and never written here.
            Press::Scan => return Ok(()),
        };
        let mut emission = Emission::of(kind)
            .seat(seat)
            .at(Position::from_array(at))
            .value(value);
        if let Ok(asset) = AssetId::of_beacon(beacon) {
            emission = emission.subject(asset);
        }
        self.emit(self.tick, emission);
        Ok(())
    }

    /// The Ledger's entry at the settlement, after the licence check
    /// (`holdfast.md`, sections 5, 6 and 15): every Stake of every seat still
    /// in the match that stands at the settlement is entered, lit or dark,
    /// attacked or not, and each that no hand has vouched yet is told once by
    /// a `stake_entered` line, in the beacon table's order: the line tells
    /// the seat it may vouch there now, which a Stake the match setting
    /// vouched has no use for. Under Warm start every Stake was entered when it was
    /// driven, and nothing is done here.
    pub(super) fn enter_stakes(&mut self) {
        if self.match_state.first_round().enters_at_once() {
            return;
        }
        let tick = self.tick;
        let seats = crate::math::index::row(self.seats.len());
        let mut seat_index = 0_usize;
        while seat_index < seats {
            let raw = self.seats.seats().get(seat_index).copied();
            let placed = self.seats.placed().get(seat_index).copied();
            let entered = self.holdfast.entered_of(seat_index);
            if self.is_in_match(seat_index)
                && let (Some(raw), Some(placed), Some(entered)) = (raw, placed, entered)
                && placed > entered
            {
                let rows = crate::math::index::row(self.beacons.len());
                let mut index = 0_usize;
                while index < rows {
                    let ours =
                        self.beacons.seats().get(index) == Some(&raw) && self.beacons.stands(index);
                    let ordinal = self.beacons.ordinals().get(index).copied();
                    let vouched = self
                        .beacons
                        .pressed()
                        .get(index)
                        .is_some_and(|record| record & Press::Vouch.bit() != 0);
                    if ours
                        && !vouched
                        && let Some(ordinal) = ordinal
                        && ordinal >= entered
                        && ordinal < placed
                        && let (Some(id), Some(at)) = (
                            self.beacons.ids().get(index).copied(),
                            self.beacons.positions().get(index).copied(),
                        )
                    {
                        let mut emission = Emission::of(EventKind::StakeEntered)
                            .seat(SeatId::new(raw))
                            .at(Position::from_array(at));
                        if let Ok(asset) = AssetId::of_beacon(BeaconId::new(id)) {
                            emission = emission.subject(asset);
                        }
                        self.emit(tick, emission);
                    }
                    index = index.saturating_add(1);
                }
                self.holdfast.set_entered(seat_index, placed);
            }
            seat_index = seat_index.saturating_add(1);
        }
    }

    /// The gun `machine` names, when it challenges on this beat
    /// ([`Challenger`]): a structure gun or a seat's core, by its asset id.
    pub(super) fn challenger(&self, machine: AssetId) -> Option<Challenger> {
        let row = machine.row().ok()?;
        let index = row.index();
        let (home, rote_machine, runs, seat, at, reach, facing) = match machine.tag() {
            AssetId::TAG_STRUCTURE => {
                if *self.structures.ids().get(index)? != machine.index() {
                    return None;
                }
                let kind = StructureKind::from_id(*self.structures.kinds().get(index)?)?;
                let rote_machine = crate::rote::Machine::of_kind(kind)?;
                if *self.structures.building().get(index)?
                    || !self.structures.hit_points().get(index)?.is_alive()
                {
                    return None;
                }
                let home = *self.structures.homes().get(index)?;
                if !crate::power::beacon_is_live(self, home) {
                    return None;
                }
                let facing = if rote_machine.has_arc() {
                    Some(QuarterTurns::new(u32::from(
                        *self.structures.rotations().get(index)?,
                    ))?)
                } else {
                    None
                };
                (
                    home,
                    rote_machine,
                    self.structure_runs(index),
                    *self.structures.seats().get(index)?,
                    *self.structures.positions().get(index)?,
                    self.rules.structure(kind)?.weapon?.range(),
                    facing,
                )
            }
            AssetId::TAG_BEACON => {
                let beacon = BeaconId::new(machine.index());
                let seat = *self.beacons.seats().get(index)?;
                // A core's gun runs off the bore: it is never shed, so it
                // reads no live check (spec section 5).
                if *self.beacons.ids().get(index)? != machine.index()
                    || crate::power::core_of(self, SeatId::new(seat)) != Some(beacon)
                    || !self.beacons.hit_points().get(index)?.is_alive()
                {
                    return None;
                }
                (
                    beacon,
                    crate::rote::Machine::Core,
                    self.core_runs(index),
                    seat,
                    *self.beacons.positions().get(index)?,
                    self.rules.core_weapon().range(),
                    None,
                )
            }
            _ => return None,
        };
        if !SeatId::new(seat).is_some() || self.grade_in_force(home)? < Grade::Vouched {
            return None;
        }
        let challenges = (0..crate::rote::MAX_ROTE_CARDS)
            .map_while(|place| self.rotes.card(home, rote_machine, runs, place))
            .any(|card| card.when.challenges());
        if !challenges {
            return None;
        }
        Some(Challenger {
            id: machine,
            machine: rote_machine,
            seat,
            at,
            reach,
            facing,
            eyes: self.sensor_of(machine),
        })
    }

    /// Whether the unit at `row` is a contact `challenger` may hold a
    /// challenge on: alive and of a seat, inside its sensor's cover and its
    /// reach, and seen by its own eyes (radius and line of sight,
    /// [`crate::sight`]; M7's `sense1a`).
    pub(super) fn holds_contact(&self, challenger: &Challenger, row: Row) -> bool {
        let index = row.index();
        let (Some(seat), Some(hp), Some(at)) = (
            self.units.seats().get(index),
            self.units.hit_points().get(index),
            self.units.positions().get(index),
        ) else {
            return false;
        };
        hp.is_alive()
            && SeatId::new(*seat).is_some()
            && challenger
                .facing
                .is_none_or(|facing| crate::rote::in_quarter(facing, challenger.at, *at))
            && Sq::between(challenger.at, *at) <= Sq::of_radius(challenger.reach)
            && self.unit_target(index).is_some_and(|target| {
                challenger
                    .eyes
                    .is_some_and(|eyes| self.sensor_sees(&eyes, target))
            })
    }

    /// Whether the unit at `row` is the challenger's own seat's Keybearer
    /// while `structures.sentry_fires_on_own_keybearer` is false: no contact
    /// to any card (the birthright), so it takes no challenge slot.
    fn is_spared_keybearer(&self, challenger: &Challenger, row: Row) -> bool {
        !self.rules.sentry_fires_on_own_keybearer()
            && self.units.seats().get(row.index()) == Some(&challenger.seat)
            && self.units.kinds().get(row.index()) == Some(&crate::tables::UnitKind::Commander.id())
    }

    /// Whether the unit at `row` is of the challenger's own seat and carries
    /// the kin tag (M5's `study1k`): a friend the machine knows at once,
    /// with no challenge wait (`study.md` section 3.1). A challenger runs
    /// only where Vouched is in force ([`World::challenger`]), which is the
    /// grade the tag asks for, so it is put no challenge, takes no slot, and
    /// reads as answered ([`World::read_card`]'s `answered` arm).
    fn is_known_kin(&self, challenger: &Challenger, row: Row) -> bool {
        self.units.seats().get(row.index()) == Some(&challenger.seat)
            && self.units.kin_tags().get(row.index()) == Some(&true)
    }

    /// Whether a held challenge still stands on this beat: its machine still
    /// challenges and its contact is still one it may hold, and is not a
    /// tagged unit of its seat, which it knows without one.
    fn challenge_stands(&self, row: &crate::holdfast::ChallengeRow) -> bool {
        let Some(challenger) = self.challenger(AssetId::new(row.machine)) else {
            return false;
        };
        let Ok(unit) = self.units.row_of(UnitId::new(row.unit)) else {
            return false;
        };
        self.holds_contact(&challenger, unit) && !self.is_known_kin(&challenger, unit)
    }

    /// The challenge pass, once a tick in a Push, before any gun fires
    /// (`holdfast.md`, section 4): drop every challenge that no longer stands,
    /// then let each challenging gun, the structure table's in its order and
    /// then the cores in the beacon table's, challenge each contact its
    /// motion sensor reads on this beat. A
    /// challenge put now is read no sooner than the rules table's
    /// `structures.sentry_challenge_ms` later, so it is read only from an
    /// earlier beat.
    ///
    /// A challenge that still stands, after the puts, on the tick it has run
    /// that time is told by `challenge_read` ([`World::tell_read`];
    /// decisions-log item 264), once, since only one tick is that tick.
    pub(super) fn challenge_pass(&mut self) {
        let tick = self.tick.raw();
        let mut table = core::mem::take(&mut self.holdfast);
        table.keep_challenges(|row| self.challenge_stands(row));
        let mut rows = core::mem::take(&mut self.fire_rows);
        let structures = crate::math::index::row(self.structures.len());
        let beacons = crate::math::index::row(self.beacons.len());
        let structure_ids = (0..structures).filter_map(|index| {
            let id = StructureId::new(*self.structures.ids().get(index)?);
            AssetId::of_structure(id).ok()
        });
        let core_ids = (0..beacons).filter_map(|index| {
            let id = BeaconId::new(*self.beacons.ids().get(index)?);
            AssetId::of_beacon(id).ok()
        });
        for machine in structure_ids.chain(core_ids) {
            if let Some(challenger) = self.challenger(machine) {
                self.units_within(challenger.at, challenger.reach, &mut rows);
                for row in &rows {
                    if self.holds_contact(&challenger, *row)
                        && self.moved_this_beat(*row)
                        && !self.is_spared_keybearer(&challenger, *row)
                        && !self.is_known_kin(&challenger, *row)
                        && let Some(unit) = self.units.id_of(*row)
                        && let Some(at) = self.units.positions().get(row.index())
                    {
                        let key = (Sq::between(challenger.at, *at), unit.raw());
                        let key_of = |raw: u32| {
                            let held = self.units.row_of(UnitId::new(raw)).ok()?;
                            let at = self.units.positions().get(held.index())?;
                            Some((Sq::between(challenger.at, *at), raw))
                        };
                        table.challenge_nearest((challenger.id, unit, tick), key, key_of);
                    }
                }
            }
        }
        rows.clear();
        self.fire_rows = rows;
        // Told after the puts, so a challenge a nearer contact took the slot
        // of on this tick is not told read: no card will read it. A challenge
        // put now has `since` this tick and the wait is at least a tick, so
        // none of them is told.
        let wait = self.rules.sentry_challenge_ticks().get();
        for row in table.challenges() {
            if row.since.saturating_add(wait) == tick {
                self.tell_read(row);
            }
        }
        self.holdfast = table;
    }

    /// Tell that the challenge `row` has run its time (`challenge_read`):
    /// whether its contact answered, which is whether the contact is of the
    /// machine's own seat, as a card reads it. A row whose machine no longer
    /// challenges or whose contact the tables no longer hold tells nothing:
    /// [`World::challenge_stands`] kept it only because both stand, so
    /// neither is reached, and a line is never told without its machine.
    fn tell_read(&mut self, row: &crate::holdfast::ChallengeRow) {
        let (Some(challenger), Ok(unit)) = (
            self.challenger(AssetId::new(row.machine)),
            self.units.row_of(UnitId::new(row.unit)),
        ) else {
            return;
        };
        let (Some(contact_seat), Some(kind)) = (
            self.units.seats().get(unit.index()).copied(),
            self.unit_kind_at(unit.index()),
        ) else {
            return;
        };
        let value = crate::events::ChallengeRead {
            answered: contact_seat == challenger.seat,
            contact: crate::events::ContactKind::Unit(kind),
            contact_seat: SeatId::new(contact_seat),
            machine: challenger.machine,
        }
        .value();
        let emission = Emission::of(EventKind::ChallengeRead)
            .seat(SeatId::new(challenger.seat))
            .subject(challenger.id)
            .at(Position::from_array(challenger.at))
            .value(value);
        self.emit(self.tick, emission);
    }

    /// Forget the challenges and told skips of every machine that no longer
    /// stands (a structure gun, or a core's beacon), so the table holds rows
    /// only for live machines and a reused row never inherits one.
    pub(super) fn forget_fallen_machines(&mut self) {
        let mut table = core::mem::take(&mut self.holdfast);
        table.forget_machines(|raw| {
            let machine = AssetId::new(raw);
            let hp = match machine.tag() {
                AssetId::TAG_STRUCTURE => self
                    .structures
                    .row_of(StructureId::new(machine.index()))
                    .ok()
                    .and_then(|row| self.structures.hit_points().get(row.index())),
                AssetId::TAG_BEACON => self
                    .beacons
                    .row_of(BeaconId::new(machine.index()))
                    .ok()
                    .and_then(|row| self.beacons.hit_points().get(row.index())),
                _ => None,
            };
            hp.is_none_or(|hp| !hp.is_alive())
        });
        self.holdfast = table;
    }
}
