// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Holdfast: how firmly a seat holds a place (`docs/design/holdfast.md`;
//! S4's plan, step 3, slice 2; decisions-log item 259).
//!
//! # The pressed record and the grade in force
//!
//! A Stake's **pressed record** is what hands have pressed there
//! ([`crate::tables::BeaconTable::pressed`], the bits of [`Pressed`]). It is
//! never lost while the Stake stands. Its **grade in force** is what that
//! record, and its neighbours' records, support right now
//! ([`grade_in_force`]). It is never stored: slice 2 builds no link, so the
//! grade in force is the record's own grade, and slice 3's cables join the
//! same function.
//!
//! # Entry
//!
//! The Ledger **enters** a seat's Stakes at each settlement, after the licence
//! check ([`HoldfastTable::entered`]): one number a seat, because Stakes are
//! numbered as they are driven (a beacon's ordinal), so every Stake whose
//! ordinal is below the mark is entered. Only an entered Stake may be vouched
//! ([`may_vouch`]). Under the Warm start match setting every Stake is entered
//! the moment it is driven.
//!
//! # The challenge
//!
//! A Sentry at a Vouched Stake whose rote holds a card that reads a challenge
//! challenges each contact its motion sensor reads, and holds the challenge
//! while the contact stays in its arc and reach, moving or not
//! ([`HoldfastTable::challenges`]; `holdfast.md`, section 4). Every unit of
//! the Sentry's own seat answers; another seat's never does. A challenge is
//! read only once it has run `structures.sentry_challenge_ms`, so a fast
//! mover may cross the arc before it is read, and only from an earlier beat,
//! so the order machines act in changes nothing.
//!
//! # The skipped card
//!
//! A card that needs a grade above the one in force at its machine's Stake is
//! skipped, and the machine reads on down its list (`holdfast.md`, section 3,
//! rule 3). A skipped card that would otherwise have acted is told once, when
//! the skipping begins ([`HoldfastTable::skips`]).

use crate::reserved::Reserved;
use crate::tables::{StructureId, UnitId};

/// A grade of holdfast (`holdfast.md`, section 6). Ordered: a higher grade
/// unlocks every word a lower one does. Additive only: an id is never reused
/// or renumbered.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Grade {
    /// Raw words only: motion in the arc, range. Every Stake's grade from
    /// the moment it is driven.
    Unkeyed,
    /// Challenge: a hand vouch on an entered Stake.
    Vouched,
    /// Mark (S4's slice 3): a Stake on the seat's roll, joined by whole cable
    /// to another such Stake ([`grade_in_force`]).
    Commissioned,
}

impl Grade {
    /// The id events and the view feed carry, from 1.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Grade::Unkeyed => 1,
            Grade::Vouched => 2,
            Grade::Commissioned => 3,
        }
    }

    /// The grade an id names, or `None` for one this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Grade> {
        match id {
            1 => Some(Grade::Unkeyed),
            2 => Some(Grade::Vouched),
            3 => Some(Grade::Commissioned),
            _ => None,
        }
    }
}

/// The bits of a pressed record. Additive only: a bit is never reused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pressed;

impl Pressed {
    /// Vouched by hand: a vouch press, or the match setting's vouch on a
    /// founding Stake (`holdfast.md`, section 10).
    pub const VOUCHED: u8 = 1;

    /// On the seat's roll (S4's slice 3): a commission press, at a Stake
    /// vouched by hand (`holdfast.md`, section 8, the speaking rules). A
    /// strike takes it off.
    pub const COMMISSIONED: u8 = 2;

    /// Every bit this build defines.
    pub const KNOWN: u8 = Pressed::VOUCHED | Pressed::COMMISSIONED;

    /// Whether `record` holds only bits this build defines, and no
    /// commission without the hand vouch it rests on: a record no press
    /// could have written is refused wherever one is read back.
    #[must_use]
    pub const fn is_known(record: u8) -> bool {
        record & !Pressed::KNOWN == 0
            && (record & Pressed::COMMISSIONED == 0 || record & Pressed::VOUCHED != 0)
    }
}

/// The grade a Stake's pressed record supports on its own: Commissioned on
/// the roll, Vouched with a hand vouch on it, otherwise Unkeyed.
#[must_use]
pub const fn grade_of_record(record: u8) -> Grade {
    if record & Pressed::COMMISSIONED != 0 && record & Pressed::VOUCHED != 0 {
        Grade::Commissioned
    } else if record & Pressed::VOUCHED != 0 {
        Grade::Vouched
    } else {
        Grade::Unkeyed
    }
}

/// The grade in force at a Stake whose pressed record is `record`: the one
/// function the sim and the Ledger's inspection share (`holdfast.md`,
/// section 15). `joined` is whether the seat's network joins the Stake to
/// another, worked out once a tick from the whole cables
/// ([`crate::cable::Network`]): Commissioned is in force only at a Stake on
/// the roll that is joined; one that is not is set apart and works as
/// Vouched (the speaking rules).
#[must_use]
pub const fn grade_in_force(record: u8, joined: bool) -> Grade {
    match grade_of_record(record) {
        Grade::Commissioned if !joined => Grade::Vouched,
        grade => grade,
    }
}

/// Whether a Stake whose pressed record is `record` may join the seat's
/// network: on the roll, and Vouched in force there (slice 3 builds no
/// surety, so Vouched in force is the hand vouch on the record).
#[must_use]
pub const fn may_join(record: u8) -> bool {
    record & Pressed::COMMISSIONED != 0 && record & Pressed::VOUCHED != 0
}

/// Whether a commission may be pressed at a Stake whose pressed record is
/// `record`: only at one vouched by hand (`holdfast.md`, section 8: inherited
/// trust never admits). The run-time twin of the Ledger's refusal.
#[must_use]
pub const fn may_commission(record: u8) -> bool {
    record & Pressed::VOUCHED != 0
}

/// How the first round treats trust: the match setting (`holdfast.md`,
/// section 10; decisions-log item 229, point 58). Additive only.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum FirstRound {
    /// Every Stake starts Unkeyed; a Stake is entered at a settlement.
    ColdStart,
    /// The founding Stake starts with a hand vouch; other Stakes as Cold
    /// start.
    HomeVouched,
    /// The founding Stake starts with a hand vouch, and every Stake is
    /// entered the moment it is driven.
    WarmStart,
}

impl FirstRound {
    /// The id the state hash and the snapshot write, which is the
    /// `gp.v1.RulesTable.Match.FirstRound` wire value.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            FirstRound::ColdStart => 1,
            FirstRound::HomeVouched => 2,
            FirstRound::WarmStart => 3,
        }
    }

    /// The setting an id names, or `None` for zero or one this build does not
    /// define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<FirstRound> {
        match id {
            1 => Some(FirstRound::ColdStart),
            2 => Some(FirstRound::HomeVouched),
            3 => Some(FirstRound::WarmStart),
            _ => None,
        }
    }

    /// The setting a wire value names, or `None` for the unspecified zero and
    /// any value this build does not define.
    #[must_use]
    pub fn of_wire(value: i32) -> Option<FirstRound> {
        u8::try_from(value).ok().and_then(FirstRound::from_id)
    }

    /// Whether the setting starts the founding Stake with a hand vouch on
    /// its record.
    #[must_use]
    pub const fn vouches_the_founding_stake(self) -> bool {
        matches!(self, FirstRound::HomeVouched | FirstRound::WarmStart)
    }

    /// Whether every Stake is entered the moment it is driven.
    #[must_use]
    pub const fn enters_at_once(self) -> bool {
        matches!(self, FirstRound::WarmStart)
    }

    /// The setting's name, as the config line and `match.json` spell it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            FirstRound::ColdStart => "cold_start",
            FirstRound::HomeVouched => "home_vouched",
            FirstRound::WarmStart => "warm_start",
        }
    }

    /// The setting a name spells, or `None`.
    #[must_use]
    pub fn of_name(name: &str) -> Option<FirstRound> {
        [
            FirstRound::ColdStart,
            FirstRound::HomeVouched,
            FirstRound::WarmStart,
        ]
        .into_iter()
        .find(|setting| setting.name() == name)
    }
}

/// Whether a vouch may be pressed at a Stake whose ordinal is `ordinal`, of a
/// seat the Ledger has entered up to `entered` (every ordinal below it), under
/// `first_round`: the run-time twin of the Ledger's refusal (`holdfast.md`,
/// section 13).
#[must_use]
pub const fn may_vouch(first_round: FirstRound, ordinal: u32, entered: u32) -> bool {
    first_round.enters_at_once() || ordinal < entered
}

/// A kind of press (`gp.v1.PressRow.Kind`). Additive only.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Press {
    /// The hand vouch.
    Vouch,
    /// The commission: onto the seat's roll (S4's slice 3).
    Commission,
    /// The strike: off the seat's roll (S4's slice 3).
    Strike,
}

impl Press {
    /// Every kind, in ascending id order.
    pub const ALL: [Press; 3] = [Press::Vouch, Press::Commission, Press::Strike];

    /// The `gp.v1.PressRow.Kind` wire value.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Press::Vouch => 1,
            Press::Commission => 2,
            Press::Strike => 3,
        }
    }

    /// The kind a wire value names, or `None` for the unspecified zero and
    /// any value this build does not define.
    #[must_use]
    pub fn of_wire(value: i32) -> Option<Press> {
        Press::ALL
            .into_iter()
            .find(|press| i32::from(press.id()) == value)
    }

    /// The bit of the pressed record the press writes: sets for a vouch and a
    /// commission, clears for a strike.
    #[must_use]
    pub const fn bit(self) -> u8 {
        match self {
            Press::Vouch => Pressed::VOUCHED,
            Press::Commission | Press::Strike => Pressed::COMMISSIONED,
        }
    }

    /// `record` with the press applied.
    #[must_use]
    pub const fn applied(self, record: u8) -> u8 {
        match self {
            Press::Vouch | Press::Commission => record | self.bit(),
            Press::Strike => record & !self.bit(),
        }
    }

    /// Whether `record` already holds what the press would write, so the
    /// press commits and changes nothing.
    #[must_use]
    pub const fn holds(self, record: u8) -> bool {
        self.applied(record) == record
    }
}

/// How a vouch came onto a Stake's record: the `stake_vouched` event's value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VouchedBy {
    /// A Keybearer's press on site.
    Press,
    /// The match setting, on a founding Stake.
    Setting,
}

impl VouchedBy {
    /// The id the event's value carries.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            VouchedBy::Press => 1,
            VouchedBy::Setting => 2,
        }
    }
}

/// The most contacts one Sentry challenges at once. A technical bound: the
/// table is reserved once, so a challenge made inside a tick allocates
/// nothing. A Sentry holds the nearest contacts it reads, nearest first and
/// then by unit id: a nearer contact takes the slot of the farthest held, and
/// one farther than every held is not challenged on that beat, so it is
/// neither answered nor unanswered, and the drop is counted, once a beat it
/// waits ([`HoldfastDrop::ChallengeRoom`]): a Sentry's sealed question can be
/// put to so many at once, and it puts it to what is nearest.
///
/// PLACEHOLDER: the most contacts a Sentry challenges at once, 8 — owner, at the three towers' close.
pub const MAX_CHALLENGES: usize = 8;

/// One challenge a Sentry holds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ChallengeRow {
    /// The Sentry, by its raw structure id.
    pub sentry: u32,
    /// The contact, by its raw unit id.
    pub unit: u32,
    /// The tick the challenge was put.
    pub since: u32,
}

/// One Sentry's told skip: the place, from 1, of the card whose skipping was
/// last told, so the same skip is told once when it begins.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SkipRow {
    /// The Sentry, by its raw structure id.
    pub sentry: u32,
    /// The card's place, from 1.
    pub place: u8,
}

/// Why holdfast work was dropped, never silently: counted per reason, never
/// hashed or saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HoldfastDrop {
    /// A Sentry already held [`MAX_CHALLENGES`] challenges.
    ChallengeRoom,
    /// The table's room for skip rows was full. Its room is one row for
    /// every structure the world can stand, so no run reaches it; a counted
    /// reason, never a silent one, in case that bound ever moves.
    SkipRoom,
}

impl HoldfastDrop {
    /// Every reason, in id order.
    pub const ALL: [HoldfastDrop; 2] = [HoldfastDrop::ChallengeRoom, HoldfastDrop::SkipRoom];

    /// The reason's slot in [`HoldfastTable::drops`].
    #[must_use]
    pub const fn slot(self) -> usize {
        match self {
            HoldfastDrop::ChallengeRoom => 0,
            HoldfastDrop::SkipRoom => 1,
        }
    }

    /// The reason's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            HoldfastDrop::ChallengeRoom => "challenge_room",
            HoldfastDrop::SkipRoom => "skip_room",
        }
    }
}

/// Why a restored holdfast table was refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HoldfastRowError {
    /// The entered marks are not one a seat.
    Seats,
    /// The challenge or skip rows are not strictly ascending.
    Order,
    /// A Sentry holds more than [`MAX_CHALLENGES`] challenges, a skip names
    /// place 0, or the rows do not fit the room.
    Room,
}

/// The holdfast state the world keeps beside the beacons' pressed records:
/// each seat's entered mark, every challenge a Sentry holds and every skip a
/// Sentry has told. Hashed (a block after the Build targets' waits that writes
/// each part only while it holds something) and saved.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HoldfastTable {
    entered: Reserved<u32>,
    challenges: Reserved<ChallengeRow>,
    challenge_room: usize,
    skips: Reserved<SkipRow>,
    skip_room: usize,
    drops: [u64; 2],
}

impl HoldfastTable {
    /// The table's tag in the state hash, after the Build targets' waits' 11.
    pub const HASH_TAG: u8 = 13;

    /// An empty table for `seats` seats, with room for every challenge and
    /// skip the `sentries` Sentries a world can stand may hold.
    #[must_use]
    pub fn with_room(seats: usize, sentries: usize) -> HoldfastTable {
        let challenge_room = sentries.saturating_mul(MAX_CHALLENGES);
        let mut table = HoldfastTable {
            entered: Reserved::with_capacity(seats),
            challenges: Reserved::with_capacity(challenge_room),
            challenge_room,
            skips: Reserved::with_capacity(sentries),
            skip_room: sentries,
            drops: [0; 2],
        };
        table.entered.extend(core::iter::repeat_n(0, seats));
        table
    }

    /// Each seat's entered mark, in seat order: every Stake of the seat's
    /// whose ordinal is below it is entered.
    #[must_use]
    pub fn entered(&self) -> &[u32] {
        &self.entered
    }

    /// The entered mark of the seat at `seat_index`, or `None` for a seat the
    /// table does not hold.
    #[must_use]
    pub fn entered_of(&self, seat_index: usize) -> Option<u32> {
        self.entered.get(seat_index).copied()
    }

    /// Set a seat's entered mark: the settlement's entry.
    pub(crate) fn set_entered(&mut self, seat_index: usize, mark: u32) {
        if let Some(slot) = self.entered.get_mut(seat_index) {
            *slot = mark;
        }
    }

    /// Every challenge held, ascending by Sentry then contact.
    #[must_use]
    pub fn challenges(&self) -> &[ChallengeRow] {
        &self.challenges
    }

    /// The challenges `sentry` holds.
    pub fn challenges_of(&self, sentry: StructureId) -> impl Iterator<Item = ChallengeRow> + '_ {
        let raw = sentry.raw();
        let from = self.challenges.partition_point(|row| row.sentry < raw);
        self.challenges
            .iter()
            .skip(from)
            .take_while(move |row| row.sentry == raw)
            .copied()
    }

    /// Whether `sentry` holds a challenge on `unit`.
    #[must_use]
    pub fn is_challenging(&self, sentry: StructureId, unit: UnitId) -> bool {
        let key = (sentry.raw(), unit.raw());
        self.challenges
            // item 62: the key is the whole (Sentry, contact) pair, which no two rows share, so the search finds one row or none.
            .binary_search_by(|row| (row.sentry, row.unit).cmp(&key))
            .is_ok()
    }

    /// Put a challenge from `sentry` to `unit` at `tick`, whose nearness is
    /// `key`, its squared distance then its unit id; `key_of` gives a held
    /// contact's. When the Sentry already holds [`MAX_CHALLENGES`], `unit`
    /// takes the place of the farthest held when it is nearer, and is
    /// otherwise dropped, counted; so whatever order contacts arrive in, a
    /// Sentry holds the nearest. A held contact `key_of` cannot place is the
    /// farthest. `false` when `unit` was not admitted.
    pub(crate) fn challenge_nearest(
        &mut self,
        (sentry, unit, tick): (StructureId, UnitId, u32),
        key: (crate::math::fixed::Sq, u32),
        key_of: impl Fn(u32) -> Option<(crate::math::fixed::Sq, u32)>,
    ) -> bool {
        let raw = sentry.raw();
        let held = self.challenges_of(sentry).count();
        if held >= MAX_CHALLENGES {
            // The farthest held: an unplaceable contact first, then the
            // largest key.
            let farthest = self
                .challenges_of(sentry)
                // item 62: the key ends in the unit id, which no two of one Sentry's rows share, so the farthest is one row.
                .max_by_key(|row| match key_of(row.unit) {
                    None => (true, (crate::math::fixed::Sq::default(), row.unit)),
                    Some(key) => (false, key),
                })
                .map(|row| (row.unit, key_of(row.unit)));
            let Some((far_unit, far_key)) = farthest else {
                self.count(HoldfastDrop::ChallengeRoom);
                return false;
            };
            if far_key.is_some_and(|far| far <= key) {
                self.count(HoldfastDrop::ChallengeRoom);
                return false;
            }
            self.challenges
                .retain(|row| !(row.sentry == raw && row.unit == far_unit));
        }
        self.challenge(sentry, unit, tick)
    }

    /// Put a challenge from `sentry` to `unit` at `tick`; `false`, counted,
    /// when the Sentry already holds [`MAX_CHALLENGES`] or the table is full.
    pub(crate) fn challenge(&mut self, sentry: StructureId, unit: UnitId, tick: u32) -> bool {
        let key = (sentry.raw(), unit.raw());
        let Err(at) = self
            .challenges
            // item 62: the key is the whole (Sentry, contact) pair, which no two rows share, so the search finds one row or none.
            .binary_search_by(|row| (row.sentry, row.unit).cmp(&key))
        else {
            return true;
        };
        let held = self.challenges_of(sentry).count();
        if held >= MAX_CHALLENGES || self.challenges.len() >= self.challenge_room {
            self.count(HoldfastDrop::ChallengeRoom);
            return false;
        }
        self.challenges.insert(
            at,
            ChallengeRow {
                sentry: key.0,
                unit: key.1,
                since: tick,
            },
        );
        true
    }

    /// Drop every challenge `keep` refuses.
    pub(crate) fn keep_challenges(&mut self, mut keep: impl FnMut(&ChallengeRow) -> bool) {
        self.challenges.retain(|row| keep(row));
    }

    /// Every told skip, ascending by Sentry.
    #[must_use]
    pub fn skips(&self) -> &[SkipRow] {
        &self.skips
    }

    /// The place of the card whose skip `sentry` last told, if one is told.
    #[must_use]
    pub fn told_skip(&self, sentry: StructureId) -> Option<u8> {
        let raw = sentry.raw();
        self.skips
            // item 62: the key is the Sentry, which no two skip rows share, so the search finds one row or none.
            .binary_search_by(|row| row.sentry.cmp(&raw))
            .ok()
            .and_then(|at| self.skips.get(at))
            .map(|row| row.place)
    }

    /// Record that `sentry` told the skip of the card at `place`, or, with
    /// `None`, that it skips nothing that would act. `false`, counted, when
    /// the table has no room for a new row.
    pub(crate) fn set_told_skip(&mut self, sentry: StructureId, place: Option<u8>) -> bool {
        let raw = sentry.raw();
        match (
            // item 62: the key is the Sentry, which no two skip rows share, so the search finds one row or none.
            self.skips.binary_search_by(|row| row.sentry.cmp(&raw)),
            place,
        ) {
            (Ok(at), Some(place)) => {
                if let Some(row) = self.skips.get_mut(at) {
                    row.place = place;
                }
                true
            }
            (Ok(at), None) => {
                self.skips.remove(at);
                true
            }
            (Err(_), None) => true,
            (Err(at), Some(place)) => {
                if self.skips.len() >= self.skip_room {
                    self.count(HoldfastDrop::SkipRoom);
                    return false;
                }
                self.skips.insert(at, SkipRow { sentry: raw, place });
                true
            }
        }
    }

    /// Begin a Push: no challenge and no told skip carries over from the one
    /// before ([`crate::world::World::open_push`]).
    pub(crate) fn open_push(&mut self) {
        self.challenges.clear();
        self.skips.clear();
    }

    /// Drop the challenges and the told skip of every Sentry `gone` names.
    pub(crate) fn forget_sentries(&mut self, mut gone: impl FnMut(u32) -> bool) {
        self.challenges.retain(|row| !gone(row.sentry));
        self.skips.retain(|row| !gone(row.sentry));
    }

    /// How many drops of each reason, by [`HoldfastDrop::slot`]: never hashed
    /// or saved.
    #[must_use]
    pub const fn drops(&self) -> [u64; 2] {
        self.drops
    }

    fn count(&mut self, reason: HoldfastDrop) {
        if let Some(slot) = self.drops.get_mut(reason.slot()) {
            *slot = slot.saturating_add(1);
        }
    }

    /// Whether the table holds nothing the hash writes: no seat entered, no
    /// challenge and no skip.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entered.iter().all(|mark| *mark == 0)
            && self.challenges.is_empty()
            && self.skips.is_empty()
    }

    /// Replace the table from a restored snapshot.
    ///
    /// # Errors
    ///
    /// [`HoldfastRowError`], changing nothing.
    pub fn restore(
        &mut self,
        entered: &[u32],
        challenges: &[ChallengeRow],
        skips: &[SkipRow],
    ) -> Result<(), HoldfastRowError> {
        if entered.len() != self.entered.len() {
            return Err(HoldfastRowError::Seats);
        }
        if challenges.len() > self.challenge_room || skips.len() > self.skip_room {
            return Err(HoldfastRowError::Room);
        }
        let mut run = 0_usize;
        for pair in challenges.windows(2) {
            let [before, after] = pair else {
                continue;
            };
            if (before.sentry, before.unit) >= (after.sentry, after.unit) {
                return Err(HoldfastRowError::Order);
            }
        }
        let mut sentry: Option<u32> = None;
        for row in challenges {
            run = if sentry == Some(row.sentry) {
                run.saturating_add(1)
            } else {
                1
            };
            if run > MAX_CHALLENGES {
                return Err(HoldfastRowError::Room);
            }
            sentry = Some(row.sentry);
        }
        for pair in skips.windows(2) {
            let [before, after] = pair else {
                continue;
            };
            if before.sentry >= after.sentry {
                return Err(HoldfastRowError::Order);
            }
        }
        if skips.iter().any(|row| row.place == 0) {
            return Err(HoldfastRowError::Room);
        }
        self.entered.clear();
        self.entered.extend_from_slice(entered);
        self.challenges.clear();
        self.challenges.extend_from_slice(challenges);
        self.skips.clear();
        self.skips.extend_from_slice(skips);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_with_a_vouch_is_vouched_and_one_without_is_unkeyed() {
        assert_eq!(grade_in_force(0, false), Grade::Unkeyed);
        assert_eq!(grade_in_force(Pressed::VOUCHED, false), Grade::Vouched);
        assert!(Grade::Vouched > Grade::Unkeyed);
        assert!(Pressed::is_known(Pressed::VOUCHED));
        assert!(!Pressed::is_known(4), "a bit this build does not define");
        assert!(
            !Pressed::is_known(Pressed::COMMISSIONED),
            "a commission with no hand vouch under it is no record a press writes"
        );
    }

    #[test]
    fn a_commission_is_in_force_only_while_the_network_joins_the_stake() {
        let record = Pressed::VOUCHED | Pressed::COMMISSIONED;
        assert!(Pressed::is_known(record));
        assert_eq!(grade_of_record(record), Grade::Commissioned);
        assert_eq!(grade_in_force(record, true), Grade::Commissioned);
        assert_eq!(
            grade_in_force(record, false),
            Grade::Vouched,
            "set apart, it works as Vouched"
        );
        assert_eq!(grade_in_force(Pressed::VOUCHED, true), Grade::Vouched);
        assert!(may_join(record));
        assert!(!may_join(Pressed::VOUCHED));
        assert!(may_commission(Pressed::VOUCHED));
        assert!(!may_commission(0), "inherited trust never admits");
    }

    #[test]
    fn a_strike_takes_the_commission_off_and_keeps_the_vouch() {
        let record = Press::Commission.applied(Pressed::VOUCHED);
        assert_eq!(record, Pressed::VOUCHED | Pressed::COMMISSIONED);
        assert!(Press::Commission.holds(record));
        assert_eq!(Press::Strike.applied(record), Pressed::VOUCHED);
        assert!(
            Press::Strike.holds(Pressed::VOUCHED),
            "a strike off the roll changes nothing"
        );
        for press in Press::ALL {
            assert_eq!(Press::of_wire(i32::from(press.id())), Some(press));
        }
        assert_eq!(Press::of_wire(0), None);
    }

    #[test]
    fn only_an_entered_stake_may_be_vouched_but_warm_start_enters_at_once() {
        assert!(!may_vouch(FirstRound::ColdStart, 1, 1));
        assert!(may_vouch(FirstRound::ColdStart, 0, 1));
        assert!(!may_vouch(FirstRound::HomeVouched, 3, 2));
        assert!(may_vouch(FirstRound::WarmStart, 3, 0));
    }

    #[test]
    fn the_settings_names_and_ids_read_back() {
        for setting in [
            FirstRound::ColdStart,
            FirstRound::HomeVouched,
            FirstRound::WarmStart,
        ] {
            assert_eq!(FirstRound::from_id(setting.id()), Some(setting));
            assert_eq!(FirstRound::of_name(setting.name()), Some(setting));
        }
        assert_eq!(FirstRound::from_id(0), None);
        assert_eq!(FirstRound::of_name("hot_start"), None);
        assert!(!FirstRound::ColdStart.vouches_the_founding_stake());
        assert!(FirstRound::HomeVouched.vouches_the_founding_stake());
        assert!(!FirstRound::HomeVouched.enters_at_once());
    }

    #[test]
    fn a_sentry_holds_at_most_its_room_of_challenges_and_the_drop_is_counted() {
        let mut table = HoldfastTable::with_room(2, 2);
        let sentry = StructureId::new(5);
        for unit in 0..u32::try_from(MAX_CHALLENGES).unwrap_or(0) {
            assert!(table.challenge(sentry, UnitId::new(unit.saturating_add(1)), 3));
        }
        assert!(!table.challenge(sentry, UnitId::new(99), 3));
        assert_eq!(
            table.drops().get(HoldfastDrop::ChallengeRoom.slot()),
            Some(&1)
        );
        assert!(table.challenge(sentry, UnitId::new(1), 9), "already held");
        assert_eq!(table.challenges_of(sentry).count(), MAX_CHALLENGES);
        assert!(table.challenges_of(sentry).all(|row| row.since == 3));
        table.forget_sentries(|raw| raw == 5);
        assert!(table.challenges().is_empty());
    }

    #[test]
    fn a_told_skip_is_set_changed_and_cleared() {
        let mut table = HoldfastTable::with_room(1, 1);
        let sentry = StructureId::new(7);
        assert_eq!(table.told_skip(sentry), None);
        assert!(table.set_told_skip(sentry, Some(2)));
        assert_eq!(table.told_skip(sentry), Some(2));
        assert!(table.set_told_skip(sentry, Some(1)));
        assert_eq!(table.told_skip(sentry), Some(1));
        assert!(
            !table.set_told_skip(StructureId::new(8), Some(1)),
            "no room"
        );
        assert!(table.set_told_skip(sentry, None));
        assert!(table.skips().is_empty());
    }

    #[test]
    fn a_restore_refuses_rows_out_of_order_or_past_the_room() {
        let mut table = HoldfastTable::with_room(2, 1);
        let row = |sentry, unit| ChallengeRow {
            sentry,
            unit,
            since: 0,
        };
        assert_eq!(table.restore(&[0], &[], &[]), Err(HoldfastRowError::Seats));
        assert_eq!(
            table.restore(&[1, 1], &[row(1, 2), row(1, 1)], &[]),
            Err(HoldfastRowError::Order)
        );
        assert_eq!(
            table.restore(
                &[1, 1],
                &[],
                &[SkipRow {
                    sentry: 1,
                    place: 0
                }]
            ),
            Err(HoldfastRowError::Room)
        );
        assert_eq!(table.restore(&[1, 2], &[row(1, 1), row(1, 2)], &[]), Ok(()));
        assert_eq!(table.entered(), &[1, 2]);
    }
}
