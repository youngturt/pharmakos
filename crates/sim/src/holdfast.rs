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
//! A gun at a Vouched Stake whose rote holds a card that reads a challenge
//! challenges each contact its motion sensor reads, and holds the challenge
//! while the contact stays in its sensor's cover (a Sentry's arc, every other
//! gun's whole reach) and its reach, moving or not
//! ([`HoldfastTable::challenges`]; `holdfast.md`, section 4; every gun from
//! M3, decisions-log item 299). Every unit of the gun's own seat answers;
//! another seat's never does. A challenge is
//! read only once it has run `structures.sentry_challenge_ms`, so a fast
//! mover may cross the arc before it is read, and only from an earlier beat,
//! so the order machines act in changes nothing.
//!
//! # Surety
//!
//! A Stake vouched by hand may be **underwritten** (M4; `holdfast.md`,
//! section 7): the press puts [`Pressed::UNDERWRITTEN`] on its record, and
//! the Stake is a **guarantor** while it stands. Every entered Stake of its
//! seat inside its holding that holds no hand vouch of its own is then a
//! **ward**, with Vouched in force. Who is a ward is worked out at each
//! tick's end, after the network, and never stored ([`Wards`]): a ward falls
//! on the tick after its last guarantor falls or its holding shrinks away
//! from it. A ward is never admitted to the network ([`may_join`]).
//!
//! # The skipped card
//!
//! A card that needs a grade above the one in force at its machine's Stake is
//! skipped, and the machine reads on down its list (`holdfast.md`, section 3,
//! rule 3). A skipped card that would otherwise have acted is told once, when
//! the skipping begins ([`HoldfastTable::skips`]).

use crate::knowledge::AssetId;
use crate::reserved::Reserved;
use crate::tables::{BeaconId, UnitId};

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

    /// A guarantor's pledge (M4, surety): an underwrite press, at a Stake
    /// vouched by hand (`holdfast.md`, section 7). No press takes it off.
    pub const UNDERWRITTEN: u8 = 4;

    /// Every bit this build defines.
    pub const KNOWN: u8 = Pressed::VOUCHED | Pressed::COMMISSIONED | Pressed::UNDERWRITTEN;

    /// Whether `record` holds only bits this build defines, and no
    /// commission or underwrite without the hand vouch each rests on: a
    /// record no press could have written is refused wherever one is read
    /// back.
    #[must_use]
    pub const fn is_known(record: u8) -> bool {
        record & !Pressed::KNOWN == 0
            && (record & (Pressed::COMMISSIONED | Pressed::UNDERWRITTEN) == 0
                || record & Pressed::VOUCHED != 0)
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
/// Vouched (the speaking rules). `warded` is whether a guarantor's holding
/// covers the Stake, worked out once a tick ([`Wards`]): a Stake with no
/// hand vouch that is a ward has Vouched in force (surety, section 7).
#[must_use]
pub const fn grade_in_force(record: u8, joined: bool, warded: bool) -> Grade {
    match grade_of_record(record) {
        Grade::Commissioned if !joined => Grade::Vouched,
        Grade::Unkeyed if warded => Grade::Vouched,
        grade => grade,
    }
}

/// Whether a Stake whose pressed record is `record` may join the seat's
/// network: on the roll, and vouched by hand. Surety never admits a Stake
/// to the network (`holdfast.md`, section 7, the price): a ward's Vouched
/// in force does not count.
#[must_use]
pub const fn may_join(record: u8) -> bool {
    record & Pressed::COMMISSIONED != 0 && record & Pressed::VOUCHED != 0
}

/// Whether an underwrite may be pressed at a Stake whose pressed record is
/// `record`: only at one vouched by hand (`holdfast.md`, section 7: one step
/// only, so a ward, which holds no hand vouch, cannot be underwritten). The
/// run-time twin of the Ledger's refusal.
#[must_use]
pub const fn may_underwrite(record: u8) -> bool {
    record & Pressed::VOUCHED != 0
}

/// Whether a Stake whose pressed record is `record` is a guarantor while it
/// stands: underwritten, on a hand vouch.
#[must_use]
pub const fn is_guarantor(record: u8) -> bool {
    record & Pressed::UNDERWRITTEN != 0 && record & Pressed::VOUCHED != 0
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
    /// The underwrite: a guarantor's pledge (M4, surety).
    Underwrite,
    /// The scan: the commander looks into its own Stake (M5;
    /// `docs/design/study.md`, section 3.8). It writes no bit of the
    /// record: at an online Stake not yet countersigned this Push it is the
    /// commander's countersign ([`crate::study`]), and anywhere else it
    /// commits and changes nothing.
    Scan,
}

impl Press {
    /// Every kind, in ascending id order.
    pub const ALL: [Press; 5] = [
        Press::Vouch,
        Press::Commission,
        Press::Strike,
        Press::Underwrite,
        Press::Scan,
    ];

    /// The `gp.v1.PressRow.Kind` wire value.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Press::Vouch => 1,
            Press::Commission => 2,
            Press::Strike => 3,
            Press::Underwrite => 4,
            Press::Scan => 5,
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

    /// The bit of the pressed record the press writes: sets for a vouch, a
    /// commission and an underwrite, clears for a strike; none for a scan,
    /// which leaves the record as it is.
    #[must_use]
    pub const fn bit(self) -> u8 {
        match self {
            Press::Vouch => Pressed::VOUCHED,
            Press::Commission | Press::Strike => Pressed::COMMISSIONED,
            Press::Underwrite => Pressed::UNDERWRITTEN,
            Press::Scan => 0,
        }
    }

    /// `record` with the press applied.
    #[must_use]
    pub const fn applied(self, record: u8) -> u8 {
        match self {
            Press::Vouch | Press::Commission | Press::Underwrite => record | self.bit(),
            Press::Strike => record & !self.bit(),
            Press::Scan => record,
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

/// One row whose ward-ness a pass changed ([`Wards::changes`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WardChange {
    /// The row is a ward now: `by` is the lowest-id guarantor that covers it.
    Covered {
        /// The beacon row.
        row: usize,
        /// The guarantor that covers it, lowest id first.
        by: BeaconId,
    },
    /// The row was a ward and no guarantor covers it now: `was` covered it.
    Dropped {
        /// The beacon row.
        row: usize,
        /// The guarantor that covered it at the last pass.
        was: BeaconId,
    },
}

/// Who is a ward, as the last tick's end worked it out (M4, surety;
/// `holdfast.md`, section 7): for each beacon row, the lowest-id guarantor
/// whose holding covers it, or `None`. Derived from the pressed records, the
/// Ledger's entry, the beacons' places and the holdings, so never hashed or
/// saved: a restore works it out again, as it does the network
/// ([`crate::cable::Network`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Wards {
    /// Each beacon row's cover.
    cover: Reserved<Option<BeaconId>>,
    /// Each beacon row's cover as the last pass left it, held from the start
    /// of a pass ([`Wards::begin`]) to its [`Wards::changes`] read, and empty
    /// between passes, so it is never state.
    before: Reserved<Option<BeaconId>>,
}

impl Wards {
    /// Room for `beacon_rows` beacon rows, as the world's one statement of its
    /// tables' rooms gives it.
    pub fn reserve(&mut self, beacon_rows: u32) {
        let rows = crate::math::index::row(beacon_rows);
        self.cover.reserve_total(rows);
        self.before.reserve_total(rows);
    }

    /// Whether the beacon at row `index` was a ward at the last tick's end.
    #[must_use]
    pub fn is_warded(&self, index: usize) -> bool {
        self.cover(index).is_some()
    }

    /// The lowest-id guarantor that covered the beacon at row `index` at the
    /// last tick's end, or `None` for one no guarantor covered.
    #[must_use]
    pub fn cover(&self, index: usize) -> Option<BeaconId> {
        self.cover.get(index).copied().flatten()
    }

    /// Start a pass over `rows` beacon rows: the last pass's covers are kept
    /// for [`Wards::changes`], and every row starts uncovered.
    pub(crate) fn begin(&mut self, rows: usize) {
        self.before.clear();
        self.before.extend_from_slice(&self.cover);
        self.cover.clear();
        self.cover.resize(rows, None);
    }

    /// Say `guarantor` covers row `index`: the lower id is kept.
    pub(crate) fn cover_with(&mut self, index: usize, guarantor: BeaconId) {
        if let Some(slot) = self.cover.get_mut(index)
            && slot.is_none_or(|held| guarantor < held)
        {
            *slot = Some(guarantor);
        }
    }

    /// Each row whose ward-ness this pass changed, in row order. A row that
    /// stays a ward under another guarantor is no change.
    pub(crate) fn changes(&self) -> impl Iterator<Item = WardChange> + '_ {
        self.cover.iter().enumerate().filter_map(|(row, now)| {
            let was = self.before.get(row).copied().flatten();
            match (was, *now) {
                (None, Some(by)) => Some(WardChange::Covered { row, by }),
                (Some(was), None) => Some(WardChange::Dropped { row, was }),
                _ => None,
            }
        })
    }

    /// End a pass: the last pass's covers are dropped.
    pub(crate) fn forget_before(&mut self) {
        self.before.clear();
    }
}

/// The most contacts one machine challenges at once. A technical bound: the
/// table is reserved once, so a challenge made inside a tick allocates
/// nothing. A machine holds the nearest contacts it reads, nearest first and
/// then by unit id: a nearer contact takes the slot of the farthest held, and
/// one farther than every held is not challenged on that beat, so it is
/// neither answered nor unanswered, and the drop is counted, once a beat it
/// waits ([`HoldfastDrop::ChallengeRoom`]): a machine's sealed question can be
/// put to so many at once, and it puts it to what is nearest.
///
/// PLACEHOLDER: the most contacts a machine challenges at once, 8 — owner, at S4's stage demo.
pub const MAX_CHALLENGES: usize = 8;

/// One challenge a machine holds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ChallengeRow {
    /// The machine, by its raw asset id ([`AssetId::raw`]): a structure's
    /// or a core's.
    pub machine: u32,
    /// The contact, by its raw unit id.
    pub unit: u32,
    /// The tick the challenge was put.
    pub since: u32,
}

/// One machine's told skip: the place, from 1, of the card whose skipping was
/// last told, so the same skip is told once when it begins.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SkipRow {
    /// The machine, by its raw asset id ([`AssetId::raw`]): a structure's
    /// or a core's.
    pub machine: u32,
    /// The card's place, from 1.
    pub place: u8,
}

/// Why holdfast work was dropped, never silently: counted per reason, never
/// hashed or saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HoldfastDrop {
    /// A machine already held [`MAX_CHALLENGES`] challenges.
    ChallengeRoom,
    /// The table's room for skip rows was full. Its room is one row for
    /// every structure the world can stand, so no run reaches it; a counted
    /// reason, never a silent one, in case that bound ever moves.
    SkipRoom,
    /// A surety pass could not read a row it needed: a guarantor's or a
    /// ward's seat, id, record, place or holding, or a guarantor's id as an
    /// asset. The pass reads only rows of the table and covers only with a
    /// standing beacon's id, so no run reaches it; counted, never silent.
    WardUnread,
}

impl HoldfastDrop {
    /// Every reason, in id order.
    pub const ALL: [HoldfastDrop; 3] = [
        HoldfastDrop::ChallengeRoom,
        HoldfastDrop::SkipRoom,
        HoldfastDrop::WardUnread,
    ];

    /// The reason's slot in [`HoldfastTable::drops`].
    #[must_use]
    pub const fn slot(self) -> usize {
        match self {
            HoldfastDrop::ChallengeRoom => 0,
            HoldfastDrop::SkipRoom => 1,
            HoldfastDrop::WardUnread => 2,
        }
    }

    /// The reason's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            HoldfastDrop::ChallengeRoom => "challenge_room",
            HoldfastDrop::SkipRoom => "skip_room",
            HoldfastDrop::WardUnread => "ward_unread",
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
    /// A machine holds more than [`MAX_CHALLENGES`] challenges, a skip names
    /// place 0, or the rows do not fit the room.
    Room,
    /// A challenge or a skip names an asset that is no machine: neither a
    /// structure nor a beacon (a core).
    NotAMachine,
}

/// The holdfast state the world keeps beside the beacons' pressed records:
/// each seat's entered mark, every challenge a machine holds and every skip a
/// machine has told. Hashed (a block after the Build targets' waits that writes
/// each part only while it holds something) and saved.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HoldfastTable {
    entered: Reserved<u32>,
    challenges: Reserved<ChallengeRow>,
    challenge_room: usize,
    skips: Reserved<SkipRow>,
    skip_room: usize,
    drops: [u64; 3],
}

impl HoldfastTable {
    /// The table's tag in the state hash, after the Build targets' waits' 11.
    pub const HASH_TAG: u8 = 13;

    /// An empty table for `seats` seats, with room for every challenge and
    /// skip the `machines` machines a world can stand may hold.
    #[must_use]
    pub fn with_room(seats: usize, machines: usize) -> HoldfastTable {
        let challenge_room = machines.saturating_mul(MAX_CHALLENGES);
        let mut table = HoldfastTable {
            entered: Reserved::with_capacity(seats),
            challenges: Reserved::with_capacity(challenge_room),
            challenge_room,
            skips: Reserved::with_capacity(machines),
            skip_room: machines,
            drops: [0; 3],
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

    /// Every challenge held, ascending by machine then contact.
    #[must_use]
    pub fn challenges(&self) -> &[ChallengeRow] {
        &self.challenges
    }

    /// The challenges `machine` holds.
    pub fn challenges_of(&self, machine: AssetId) -> impl Iterator<Item = ChallengeRow> + '_ {
        let raw = machine.raw();
        let from = self.challenges.partition_point(|row| row.machine < raw);
        self.challenges
            .iter()
            .skip(from)
            .take_while(move |row| row.machine == raw)
            .copied()
    }

    /// Whether `machine` holds a challenge on `unit`.
    #[must_use]
    pub fn is_challenging(&self, machine: AssetId, unit: UnitId) -> bool {
        let key = (machine.raw(), unit.raw());
        self.challenges
            // item 62: the key is the whole (machine, contact) pair, which no two rows share, so the search finds one row or none.
            .binary_search_by(|row| (row.machine, row.unit).cmp(&key))
            .is_ok()
    }

    /// Put a challenge from `machine` to `unit` at `tick`, whose nearness is
    /// `key`, its squared distance then its unit id; `key_of` gives a held
    /// contact's. When the machine already holds [`MAX_CHALLENGES`], `unit`
    /// takes the place of the farthest held when it is nearer, and is
    /// otherwise dropped, counted; so whatever order contacts arrive in, a
    /// machine holds the nearest. A held contact `key_of` cannot place is the
    /// farthest. `false` when `unit` was not admitted.
    pub(crate) fn challenge_nearest(
        &mut self,
        (machine, unit, tick): (AssetId, UnitId, u32),
        key: (crate::math::fixed::Sq, u32),
        key_of: impl Fn(u32) -> Option<(crate::math::fixed::Sq, u32)>,
    ) -> bool {
        let raw = machine.raw();
        let held = self.challenges_of(machine).count();
        if held >= MAX_CHALLENGES {
            // The farthest held: an unplaceable contact first, then the
            // largest key.
            let farthest = self
                .challenges_of(machine)
                // item 62: the key ends in the unit id, which no two of one machine's rows share, so the farthest is one row.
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
                .retain(|row| !(row.machine == raw && row.unit == far_unit));
        }
        self.challenge(machine, unit, tick)
    }

    /// Put a challenge from `machine` to `unit` at `tick`; `false`, counted,
    /// when the machine already holds [`MAX_CHALLENGES`] or the table is full.
    pub(crate) fn challenge(&mut self, machine: AssetId, unit: UnitId, tick: u32) -> bool {
        let key = (machine.raw(), unit.raw());
        let Err(at) = self
            .challenges
            // item 62: the key is the whole (machine, contact) pair, which no two rows share, so the search finds one row or none.
            .binary_search_by(|row| (row.machine, row.unit).cmp(&key))
        else {
            return true;
        };
        let held = self.challenges_of(machine).count();
        if held >= MAX_CHALLENGES || self.challenges.len() >= self.challenge_room {
            self.count(HoldfastDrop::ChallengeRoom);
            return false;
        }
        self.challenges.insert(
            at,
            ChallengeRow {
                machine: key.0,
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

    /// Every told skip, ascending by machine.
    #[must_use]
    pub fn skips(&self) -> &[SkipRow] {
        &self.skips
    }

    /// The place of the card whose skip `machine` last told, if one is told.
    #[must_use]
    pub fn told_skip(&self, machine: AssetId) -> Option<u8> {
        let raw = machine.raw();
        self.skips
            // item 62: the key is the machine, which no two skip rows share, so the search finds one row or none.
            .binary_search_by(|row| row.machine.cmp(&raw))
            .ok()
            .and_then(|at| self.skips.get(at))
            .map(|row| row.place)
    }

    /// Record that `machine` told the skip of the card at `place`, or, with
    /// `None`, that it skips nothing that would act. `false`, counted, when
    /// the table has no room for a new row.
    pub(crate) fn set_told_skip(&mut self, machine: AssetId, place: Option<u8>) -> bool {
        let raw = machine.raw();
        match (
            // item 62: the key is the machine, which no two skip rows share, so the search finds one row or none.
            self.skips.binary_search_by(|row| row.machine.cmp(&raw)),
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
                self.skips.insert(
                    at,
                    SkipRow {
                        machine: raw,
                        place,
                    },
                );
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

    /// Drop the challenges and the told skip of every machine `gone` names.
    pub(crate) fn forget_machines(&mut self, mut gone: impl FnMut(u32) -> bool) {
        self.challenges.retain(|row| !gone(row.machine));
        self.skips.retain(|row| !gone(row.machine));
    }

    /// How many drops of each reason, by [`HoldfastDrop::slot`]: never hashed
    /// or saved.
    #[must_use]
    pub const fn drops(&self) -> [u64; 3] {
        self.drops
    }

    pub(crate) fn count(&mut self, reason: HoldfastDrop) {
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
            if (before.machine, before.unit) >= (after.machine, after.unit) {
                return Err(HoldfastRowError::Order);
            }
        }
        let mut machine: Option<u32> = None;
        for row in challenges {
            run = if machine == Some(row.machine) {
                run.saturating_add(1)
            } else {
                1
            };
            if run > MAX_CHALLENGES {
                return Err(HoldfastRowError::Room);
            }
            machine = Some(row.machine);
        }
        for pair in skips.windows(2) {
            let [before, after] = pair else {
                continue;
            };
            if before.machine >= after.machine {
                return Err(HoldfastRowError::Order);
            }
        }
        if skips.iter().any(|row| row.place == 0) {
            return Err(HoldfastRowError::Room);
        }
        let is_a_machine = |raw: u32| {
            matches!(
                AssetId::new(raw).tag(),
                AssetId::TAG_STRUCTURE | AssetId::TAG_BEACON
            )
        };
        if !challenges.iter().all(|row| is_a_machine(row.machine))
            || !skips.iter().all(|row| is_a_machine(row.machine))
        {
            return Err(HoldfastRowError::NotAMachine);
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
        assert_eq!(grade_in_force(0, false, false), Grade::Unkeyed);
        assert_eq!(
            grade_in_force(Pressed::VOUCHED, false, false),
            Grade::Vouched
        );
        assert!(Grade::Vouched > Grade::Unkeyed);
        assert!(Pressed::is_known(Pressed::VOUCHED));
        assert!(!Pressed::is_known(8), "a bit this build does not define");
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
        assert_eq!(grade_in_force(record, true, false), Grade::Commissioned);
        assert_eq!(
            grade_in_force(record, false, false),
            Grade::Vouched,
            "set apart, it works as Vouched"
        );
        assert_eq!(
            grade_in_force(Pressed::VOUCHED, true, false),
            Grade::Vouched
        );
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
            assert_eq!(
                pharmakos_proto::gp::v1::press_row::Kind::try_from(i32::from(press.id()))
                    .map(|kind| kind.as_str_name()),
                Ok(match press {
                    Press::Vouch => "VOUCH",
                    Press::Commission => "COMMISSION",
                    Press::Strike => "STRIKE",
                    Press::Underwrite => "UNDERWRITE",
                    Press::Scan => "SCAN",
                }),
                "the sim's press and the wire's kind share an id"
            );
        }
        assert_eq!(Press::of_wire(0), None);
    }

    #[test]
    fn a_ward_has_vouched_in_force_and_nothing_more() {
        assert_eq!(grade_in_force(0, false, true), Grade::Vouched);
        assert_eq!(
            grade_in_force(0, true, true),
            Grade::Vouched,
            "a ward is never joined into Commissioned"
        );
        assert_eq!(
            grade_in_force(Pressed::VOUCHED | Pressed::COMMISSIONED, true, true),
            Grade::Commissioned,
            "a Stake vouched by hand keeps its own grade"
        );
        assert!(!may_join(0), "surety never admits a Stake to the network");
        assert!(!may_commission(0));
    }

    #[test]
    fn an_underwrite_rests_on_a_hand_vouch_and_holds() {
        assert!(may_underwrite(Pressed::VOUCHED));
        assert!(
            !may_underwrite(0),
            "one step only: a ward has no hand vouch"
        );
        let record = Press::Underwrite.applied(Pressed::VOUCHED);
        assert!(Pressed::is_known(record));
        assert!(is_guarantor(record));
        assert!(Press::Underwrite.holds(record));
        assert_eq!(grade_of_record(record), Grade::Vouched);
        assert!(
            !Pressed::is_known(Pressed::UNDERWRITTEN),
            "an underwrite with no hand vouch under it is no record a press writes"
        );
        assert!(!is_guarantor(Pressed::UNDERWRITTEN));
        assert_eq!(
            Press::Strike.applied(Press::Commission.applied(record)),
            record,
            "a strike takes the commission off and leaves the pledge"
        );
    }

    #[test]
    fn a_pass_keeps_the_lowest_guarantor_and_names_each_change_once() {
        let (three, five, nine) = (BeaconId::new(3), BeaconId::new(5), BeaconId::new(9));
        let mut wards = Wards::default();
        wards.reserve(4);
        wards.begin(4);
        wards.cover_with(1, nine);
        wards.cover_with(1, three);
        wards.cover_with(1, nine);
        wards.cover_with(2, five);
        assert_eq!(wards.cover(1), Some(three));
        assert!(!wards.is_warded(0));
        assert_eq!(
            wards.changes().collect::<Vec<_>>(),
            [
                WardChange::Covered { row: 1, by: three },
                WardChange::Covered { row: 2, by: five }
            ]
        );
        wards.forget_before();
        wards.begin(4);
        wards.cover_with(1, nine);
        assert_eq!(
            wards.changes().collect::<Vec<_>>(),
            [WardChange::Dropped { row: 2, was: five }],
            "a ward still covered by another guarantor is no change"
        );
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

    /// A structure's asset id, as a machine is keyed.
    fn structure(id: u32) -> AssetId {
        AssetId::of_structure(crate::tables::StructureId::new(id))
            .unwrap_or_else(|_| AssetId::new(0))
    }

    #[test]
    fn a_machine_holds_at_most_its_room_of_challenges_and_the_drop_is_counted() {
        let mut table = HoldfastTable::with_room(2, 2);
        let machine = structure(5);
        for unit in 0..u32::try_from(MAX_CHALLENGES).unwrap_or(0) {
            assert!(table.challenge(machine, UnitId::new(unit.saturating_add(1)), 3));
        }
        assert!(!table.challenge(machine, UnitId::new(99), 3));
        assert_eq!(
            table.drops().get(HoldfastDrop::ChallengeRoom.slot()),
            Some(&1)
        );
        assert!(table.challenge(machine, UnitId::new(1), 9), "already held");
        assert_eq!(table.challenges_of(machine).count(), MAX_CHALLENGES);
        assert!(table.challenges_of(machine).all(|row| row.since == 3));
        table.forget_machines(|raw| raw == structure(5).raw());
        assert!(table.challenges().is_empty());
    }

    #[test]
    fn a_told_skip_is_set_changed_and_cleared() {
        let mut table = HoldfastTable::with_room(1, 1);
        let machine = structure(7);
        assert_eq!(table.told_skip(machine), None);
        assert!(table.set_told_skip(machine, Some(2)));
        assert_eq!(table.told_skip(machine), Some(2));
        assert!(table.set_told_skip(machine, Some(1)));
        assert_eq!(table.told_skip(machine), Some(1));
        assert!(!table.set_told_skip(structure(8), Some(1)), "no room");
        assert!(table.set_told_skip(machine, None));
        assert!(table.skips().is_empty());
    }

    #[test]
    fn a_restore_refuses_rows_out_of_order_or_past_the_room() {
        let mut table = HoldfastTable::with_room(2, 1);
        let row = |machine: u32, unit| ChallengeRow {
            machine: structure(machine).raw(),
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
                    machine: structure(1).raw(),
                    place: 0
                }]
            ),
            Err(HoldfastRowError::Room)
        );
        assert_eq!(
            table.restore(
                &[1, 1],
                &[ChallengeRow {
                    machine: 1,
                    unit: 1,
                    since: 0
                }],
                &[]
            ),
            Err(HoldfastRowError::NotAMachine),
            "a unit's id is no machine's"
        );
        assert_eq!(table.restore(&[1, 2], &[row(1, 1), row(1, 2)], &[]), Ok(()));
        assert_eq!(table.entered(), &[1, 2]);
    }
}
