// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which Stakes are on the air, what each set knows of its page, and how old each
//! machine's word of home is (`docs/design/sensing.md`, section 3.7;
//! `docs/design/m8-plan-voices.md`, sections 2 and 3, `voice1`).
//!
//! Four things:
//!
//! * **The key** of a Stake: how many times it was pressed, and the length of its page
//!   while the Stake is on the air.
//! * **The word** each Stake has of each Stake's page, its own among them: which press
//!   it knows of, and which beats of that page it knows are used.
//! * **The set** of a Stake or a unit: the two calls it made last, and a unit's own
//!   copy of its Stake's page.
//! * **The last touch** of a Stake or a unit: the tick it was last in touch with home.
//!
//! Word belongs to the Stake that learnt it. Stakes joined by cable share theirs, so
//! what home knows of a page is what the Stakes that speak for the seat know, and where
//! others come to speak for it, home knows what they do and no more.
//!
//! What a set holds is what it was told, never what is true. A unit in the field keeps
//! the page it left with, whatever became of the Stake since.
//!
//! The passes that write these are `World`'s (`crates/sim/src/world/on_the_air.rs`).
//!
//! # A match that never presses a key
//!
//! Its hash holds nothing of this ([`OnTheAir::encode`]). Last touch is kept all the
//! same from the first tick, for the first press finds it and must find it true, so a
//! **save carries it always**, and a world resumed before the first press goes on as the
//! one that was never saved. **Until that press no chain and no golden can catch a wrong
//! last touch**: it is history, which the hash does not hold, and two worlds may differ in
//! it and hash alike. What holds it is a test that compares this table itself, tick by
//! tick, in a match played through and in one resumed
//! (`a_resumed_match_keeps_the_same_last_touches_before_any_key`). From the press on, all of it is hashed on every tick,
//! even when no Stake is on the air any more.

use crate::air::Square;
use std::collections::BTreeMap;

use crate::encoding::Enc;
use crate::math::quantity::Tick;
use crate::reserved::Reserved;
use crate::tables::{BeaconId, BeaconTable, UnitId, UnitTable};
use crate::voice::{Beat, BeatTicks, PageBeat, PageLength};

/// Some of a page's beats, a bit each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Beats(u64);

impl Beats {
    /// None of them.
    pub const NONE: Beats = Beats(0);

    /// Its word, the page's first beat lowest.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Every beat of a page.
    const fn all(page: PageLength) -> Beats {
        // A page has 16 beats at the least, and a word's bits at the most.
        Beats(u64::MAX.wrapping_shr(u64::BITS.wrapping_sub(byte(page.beats()))))
    }

    /// The beats `word` names, or `None` where it names one past the end of `page`.
    const fn of(word: u64, page: PageLength) -> Option<Beats> {
        if word & !Beats::all(page).0 == 0 {
            Some(Beats(word))
        } else {
            None
        }
    }

    /// Whether `beat` is one of them.
    #[must_use]
    pub const fn holds(self, beat: PageBeat) -> bool {
        self.0 & bit(beat) != 0
    }

    const fn with(self, beat: PageBeat) -> Beats {
        Beats(self.0 | bit(beat))
    }

    pub(crate) const fn joined(self, other: Beats) -> Beats {
        Beats(self.0 | other.0)
    }
}

const fn bit(beat: PageBeat) -> u64 {
    // A page's beat is under 64.
    1_u64.wrapping_shl(byte(beat.raw()))
}

/// `value` as a shift's count.
const fn byte(value: u8) -> u32 {
    u32::from_le_bytes([value, 0, 0, 0])
}

/// The page of a Stake that is on the air.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Page {
    /// How many beats it has.
    pub length: PageLength,
    /// The beats the Stake itself knows are used.
    pub used: Beats,
}

/// A Stake's key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    /// How many times it was pressed. It outlives the page, so that no page from an
    /// earlier press is ever taken for a later one's.
    pub presses: u32,
    /// How long the page of the latest press is, while the Stake is on the air.
    pub length: Option<PageLength>,
}

impl Key {
    const NEVER: Key = Key {
        presses: 0,
        length: None,
    };
}

/// What somebody knows of a Stake's page: a unit's own copy of it, or a Stake's word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PageCopy {
    /// The Stake whose page it is. A unit homed anew while it is out of touch still
    /// carries the page of the Stake it left.
    pub stake: BeaconId,
    /// Which press of that Stake's it is from, the first being 1.
    pub press: u32,
    /// How many beats it has.
    pub length: PageLength,
    /// The beats known to be used.
    pub used: Beats,
}

impl PageCopy {
    /// Both, where they are of one page.
    const fn joined(self, other: PageCopy) -> PageCopy {
        PageCopy {
            used: self.used.joined(other.used),
            ..self
        }
    }

    /// It with `beat` used as well.
    pub(crate) const fn with(self, beat: crate::voice::PageBeat) -> PageCopy {
        PageCopy {
            used: self.used.with(beat),
            ..self
        }
    }

    fn is_of(self, other: PageCopy) -> bool {
        (self.stake, self.press) == (other.stake, other.press)
    }

    /// What is known of one beacon row's pages once `other` is told as well: a Stake
    /// raised later in that row or a later press takes the place of an earlier one, and
    /// of one page both are kept.
    fn learning(self, other: PageCopy) -> PageCopy {
        // Of one row, a later Stake's id is the greater.
        let order = |copy: PageCopy| (copy.stake.raw(), copy.press);
        match order(other).cmp(&order(self)) {
            core::cmp::Ordering::Less => self,
            core::cmp::Ordering::Equal => self.joined(other),
            core::cmp::Ordering::Greater => other,
        }
    }
}

/// One call a set made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spoken {
    /// The tick, and so the beat ([`Beat::at`]).
    pub tick: Tick,
    /// The square the set stood in.
    pub square: Square,
}

/// The last two calls of a set. No two are on one beat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Calls {
    /// The latest.
    pub last: Spoken,
    /// The one before it.
    pub before: Option<Spoken>,
}

impl Calls {
    /// Whether one of them was made on `tick` in `square`.
    pub(crate) fn holds(&self, tick: u32, square: Square) -> bool {
        let made = |spoken: Spoken| (spoken.tick.raw(), spoken.square) == (tick, square);
        made(self.last) || self.before.is_some_and(made)
    }
}

/// Which beacon rows a Stake has word of, a bit each.
type Known = u128;

/// `row`'s bit. No match has more beacon rows than bits
/// (`every_beacon_row_has_a_bit`), and one past them has none.
fn bit_of(row: usize) -> Known {
    // E7: cannot miss: a beacon row, and under 128
    let row = u32::try_from(row).unwrap_or(u32::MAX);
    // E7: cannot miss: as above
    1_u128.checked_shl(row).unwrap_or(0)
}

/// The rows `known` names, ascending.
fn rows_in(mut known: Known) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        let row = known.trailing_zeros();
        // The lowest bit goes; none is left of none.
        known &= known.wrapping_sub(1);
        (row < Known::BITS).then(|| crate::math::index::row(row))
    })
}

/// The beacon row `stake` was raised in, whoever holds it now.
fn row_of(stake: BeaconId) -> Option<usize> {
    crate::ids::unpack(stake.raw())
        .ok()
        .map(|(row, _)| row.index())
}

/// Who holds a set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    /// A Stake on the air.
    Stake(BeaconId),
    /// A unit, the Keybearer among them.
    Unit(UnitId),
}

/// Why a Stake was not put on the air.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyRefused {
    /// No such Stake stands.
    NoStake,
    /// It holds no commission: a ward holds none either.
    NotCommissioned,
    /// It has had as many presses as are counted.
    PressesSpent,
}

impl core::fmt::Display for KeyRefused {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            KeyRefused::NoStake => "no such Stake stands",
            KeyRefused::NotCommissioned => "the Stake holds no commission",
            KeyRefused::PressesSpent => "the Stake has had every press that is counted",
        })
    }
}

impl std::error::Error for KeyRefused {}

/// Why a set may not speak on the running beat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mute {
    /// No unit alive and no Stake that stands holds it.
    NoSet,
    /// It has no page: its Stake was off the air when it last heard.
    OffTheAir,
    /// Every beat of its page is used, as far as it knows.
    PageSpent,
    /// The running beat is used, as far as it knows, or it spoke on it.
    BeatUsed,
}

impl core::fmt::Display for Mute {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Mute::NoSet => "nobody holds that set",
            Mute::OffTheAir => "the set has no page",
            Mute::PageSpent => "every beat of the set's page is used",
            Mute::BeatUsed => "the running beat is used",
        })
    }
}

impl std::error::Error for Mute {}

/// Every key, every set and every last touch, a row for each the match may ever hold.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OnTheAir {
    /// Whether any key was ever pressed.
    begun: bool,
    keys: Reserved<Key>,
    /// The word of each Stake, a row for each other: that of the Stake in row `r` on
    /// the page of the Stake in row `p` is at `r` rows and `p`.
    words: Reserved<Option<PageCopy>>,
    /// Which of its words each Stake holds, so nothing walks the ones it does not.
    /// Derived from them, and neither hashed nor saved.
    known: Reserved<Known>,
    stake_calls: Reserved<Option<Calls>>,
    copies: Reserved<Option<PageCopy>>,
    unit_calls: Reserved<Option<Calls>>,
    stake_touch: Reserved<Tick>,
    unit_touch: Reserved<Tick>,
}

impl OnTheAir {
    /// The hash tag of the keys.
    pub const KEY_HASH_TAG: u8 = 84;
    /// The hash tag of the sets.
    pub const SET_HASH_TAG: u8 = 85;
    /// The hash tag of the last touches.
    pub const TOUCH_HASH_TAG: u8 = 86;

    /// A row for each of `beacons` Stakes and `units` units, no key ever pressed.
    #[must_use]
    pub fn new(beacons: u32, units: u32) -> OnTheAir {
        let mut table = OnTheAir {
            begun: false,
            keys: Reserved::default(),
            words: Reserved::default(),
            known: Reserved::default(),
            stake_calls: Reserved::default(),
            copies: Reserved::default(),
            unit_calls: Reserved::default(),
            stake_touch: Reserved::default(),
            unit_touch: Reserved::default(),
        };
        table.reserve(beacons, units);
        table
    }

    /// The rows [`OnTheAir::new`] gives. They are filled at once, so no tick adds one.
    pub(crate) fn reserve(&mut self, beacons: u32, units: u32) {
        let (beacons, units) = (
            crate::math::index::row(beacons),
            crate::math::index::row(units),
        );
        self.keys.reserve_total(beacons);
        self.keys.resize(beacons, Key::NEVER);
        let words = beacons.saturating_mul(beacons);
        self.words.reserve_total(words);
        self.words.resize(words, None);
        self.known.reserve_total(beacons);
        self.known.resize(beacons, 0);
        self.stake_calls.reserve_total(beacons);
        self.stake_calls.resize(beacons, None);
        self.stake_touch.reserve_total(beacons);
        self.stake_touch.resize(beacons, Tick::ZERO);
        self.copies.reserve_total(units);
        self.copies.resize(units, None);
        self.unit_calls.reserve_total(units);
        self.unit_calls.resize(units, None);
        self.unit_touch.reserve_total(units);
        self.unit_touch.resize(units, Tick::ZERO);
    }

    /// Whether any key was ever pressed in the match, by any seat. From then on the
    /// passes look at every seat's pages and all of this is hashed, for the rest of the
    /// match: one seat's press starts the work for all. A seat with no page holds no word
    /// and no copy, so what is done for it is one look at each of its Stakes and units.
    #[must_use]
    pub const fn has_begun(&self) -> bool {
        self.begun
    }

    /// The key of the Stake in `row`, or `None` past the table.
    #[must_use]
    pub fn key(&self, row: usize) -> Option<Key> {
        self.keys.get(row).copied()
    }

    /// The page of the Stake in `row`, while it is on the air, as that Stake knows it.
    #[must_use]
    pub fn page(&self, row: usize) -> Option<Page> {
        // Its own word is of its latest press: nobody knows of a later one.
        Some(Page {
            length: self.key(row)?.length?,
            used: self.slot(row, row)?.used,
        })
    }

    /// Whether the page of `press` at `stake` can be `length` long: a press its key had,
    /// while it is there, and no other length than anybody here knows it by.
    pub(crate) fn could_be(
        &self,
        (stake, press, length): (BeaconId, u32, PageLength),
        beacons: &BeaconTable,
    ) -> bool {
        let is_to_come = beacons.row_of(stake).is_ok_and(|row| {
            let key = self.key(row.index());
            key.is_none_or(|key| press > key.presses)
        });
        let copies = self.words.iter().chain(self.copies.iter()).flatten();
        let agrees =
            |copy: &PageCopy| (copy.stake, copy.press) != (stake, press) || copy.length == length;
        !is_to_come && copies.into_iter().all(agrees)
    }

    /// What the Stake in `reader` knows of `stake`'s page: the latest press it was told
    /// of, which may not be the latest there was. `None` where it knows of none.
    ///
    /// How a reader takes a call goes by this and by nothing else (`sensing.md`,
    /// section 3.7): a beat is used only where this word is of the call's own press and
    /// holds it.
    #[must_use]
    pub fn word(&self, reader: usize, stake: BeaconId) -> Option<PageCopy> {
        self.slot(reader, row_of(stake)?)
            .filter(|word| word.stake == stake)
    }

    fn slot(&self, holder: usize, of: usize) -> Option<PageCopy> {
        self.words.get(self.place(holder, of)?).copied()?
    }

    /// Where the word of `holder` on the page of row `of` is kept.
    fn place(&self, holder: usize, of: usize) -> Option<usize> {
        let rows = self.keys.len();
        (holder < rows && of < rows)
            .then(|| holder.checked_mul(rows)?.checked_add(of))
            .flatten()
    }

    /// The Stake in `holder` is told `copy`.
    pub(crate) fn learn(&mut self, holder: usize, copy: PageCopy) {
        let Some(of) = row_of(copy.stake) else {
            return;
        };
        let Some(slot) = self.place(holder, of).and_then(|at| self.words.get_mut(at)) else {
            return;
        };
        *slot = Some(slot.map_or(copy, |word| word.learning(copy)));
        if let Some(known) = self.known.get_mut(holder) {
            *known |= bit_of(of);
        }
    }

    /// The Stake in `to` is told all that the one in `from` knows of pages. How many
    /// words that was.
    pub(crate) fn learn_from(&mut self, to: usize, from: usize) -> u32 {
        let mut told = 0_u32;
        let known = self.known.get(from).copied();
        for of in known.into_iter().flat_map(rows_in) {
            if let Some(word) = self.slot(from, of) {
                self.learn(to, word);
                told = told.saturating_add(1);
            }
        }
        told
    }

    /// The copy the unit in `row` holds.
    #[must_use]
    pub fn copy(&self, row: usize) -> Option<PageCopy> {
        self.copies.get(row).copied()?
    }

    /// The last calls of the Stake in `row`.
    #[must_use]
    pub fn calls_of_stake(&self, row: usize) -> Option<Calls> {
        self.stake_calls.get(row).copied()?
    }

    /// The last calls of the unit in `row`.
    #[must_use]
    pub fn calls_of_unit(&self, row: usize) -> Option<Calls> {
        self.unit_calls.get(row).copied()?
    }

    /// When the Stake in `row` was last in touch with home, as far as it was told:
    /// tick 0 for one that never was, and `None` past the table.
    #[must_use]
    pub fn touch_of_stake(&self, row: usize) -> Option<Tick> {
        self.stake_touch.get(row).copied()
    }

    /// [`OnTheAir::touch_of_stake`] of the unit in `row`.
    #[must_use]
    pub fn touch_of_unit(&self, row: usize) -> Option<Tick> {
        self.unit_touch.get(row).copied()
    }

    /// The page of the Stake in `row` as a unit is handed it.
    pub(crate) fn copy_for(&self, row: usize) -> Option<PageCopy> {
        self.page(row)?;
        self.slot(row, row)
    }

    /// The unit in `row` hears which beats of its page the Stake in `reader` knows are
    /// used, where both know of one press.
    pub(crate) fn unit_learns(&mut self, row: usize, reader: usize) {
        if let Some(copy) = self.copy(row)
            && let Some(word) = self.word(reader, copy.stake)
            && word.is_of(copy)
        {
            self.set_copy(row, Some(copy.joined(word)));
        }
    }

    pub(crate) fn set_copy(&mut self, row: usize, copy: Option<PageCopy>) {
        if let Some(slot) = self.copies.get_mut(row) {
            *slot = copy;
        }
    }

    /// A fresh page for `stake`, which stands in `row`. Nothing on it is used. What
    /// others know of the page before it they go on knowing until they are told.
    pub(crate) fn press(
        &mut self,
        row: usize,
        stake: BeaconId,
        length: PageLength,
    ) -> Result<(), KeyRefused> {
        let key = self.keys.get_mut(row).ok_or(KeyRefused::NoStake)?;
        let press = key.presses.checked_add(1).ok_or(KeyRefused::PressesSpent)?;
        *key = Key {
            presses: press,
            length: Some(length),
        };
        self.learn(
            row,
            PageCopy {
                stake,
                press,
                length,
                used: Beats::NONE,
            },
        );
        self.begun = true;
        Ok(())
    }

    /// The Stake in `row` goes off the air. How often it was pressed stays, so a page
    /// still in the field is known for an old one.
    pub(crate) fn silence(&mut self, row: usize) {
        if let Some(key) = self.keys.get_mut(row) {
            key.length = None;
        }
    }

    /// The Stake in `row` fell: it is off the air, and what it knew and said is gone.
    /// Whom it told keeps it.
    pub(crate) fn stake_fell(&mut self, row: usize) {
        self.silence(row);
        if let Some(calls) = self.stake_calls.get_mut(row) {
            *calls = None;
        }
        let known = self.known.get_mut(row).map(core::mem::take);
        for of in known.into_iter().flat_map(rows_in) {
            if let Some(word) = self.place(row, of).and_then(|at| self.words.get_mut(at)) {
                *word = None;
            }
        }
    }

    /// Beacon row `row` is free, and the next Stake to take it starts from nothing.
    pub(crate) fn forget_stake(&mut self, row: usize) {
        self.stake_fell(row);
        if let Some(key) = self.keys.get_mut(row) {
            *key = Key::NEVER;
        }
        if let Some(touch) = self.stake_touch.get_mut(row) {
            *touch = Tick::ZERO;
        }
    }

    /// Unit row `row` is free, and the next unit to take it starts from nothing.
    pub(crate) fn forget_unit(&mut self, row: usize) {
        self.set_copy(row, None);
        if let Some(calls) = self.unit_calls.get_mut(row) {
            *calls = None;
        }
        if let Some(touch) = self.unit_touch.get_mut(row) {
            *touch = Tick::ZERO;
        }
    }

    /// The Stake in `row` has word of home as of `tick`, if that is later than its own.
    pub(crate) fn tell_stake(&mut self, row: usize, tick: Tick) {
        if let Some(touch) = self.stake_touch.get_mut(row) {
            *touch = (*touch).max(tick);
        }
    }

    /// [`OnTheAir::tell_stake`] of the unit in `row`.
    pub(crate) fn tell_unit(&mut self, row: usize, tick: Tick) {
        if let Some(touch) = self.unit_touch.get_mut(row) {
            *touch = (*touch).max(tick);
        }
    }

    /// Why the Stake in `row` may not speak on `tick`, or `None` where it may.
    pub(crate) fn stake_is_mute(&self, row: usize, tick: Tick, beat: BeatTicks) -> Option<Mute> {
        let Some(page) = self.page(row) else {
            return Some(Mute::OffTheAir);
        };
        mute(
            (page.length, page.used),
            self.calls_of_stake(row),
            (tick, beat),
        )
    }

    /// [`OnTheAir::stake_is_mute`] of the unit in `row`, by its copy of a page.
    pub(crate) fn unit_is_mute(&self, row: usize, tick: Tick, beat: BeatTicks) -> Option<Mute> {
        let Some(copy) = self.copy(row) else {
            return Some(Mute::OffTheAir);
        };
        mute(
            (copy.length, copy.used),
            self.calls_of_unit(row),
            (tick, beat),
        )
    }

    /// The Stake in `row` speaks on `tick` from `square`, on its own page.
    pub(crate) fn stake_speaks(
        &mut self,
        row: usize,
        now: Spoken,
        beat: BeatTicks,
    ) -> Result<(), Mute> {
        let page = self.page(row).ok_or(Mute::OffTheAir)?;
        let own = self.place(row, row).and_then(|at| self.words.get_mut(at));
        let own = own.and_then(Option::as_mut).ok_or(Mute::OffTheAir)?;
        let calls = self.stake_calls.get_mut(row).ok_or(Mute::NoSet)?;
        speak((page.length, &mut own.used), calls, (now, beat))
    }

    /// The unit in `row` speaks on `tick` from `square`, on its copy of a page.
    pub(crate) fn unit_speaks(
        &mut self,
        row: usize,
        now: Spoken,
        beat: BeatTicks,
    ) -> Result<(), Mute> {
        let copy = self.copies.get_mut(row).ok_or(Mute::NoSet)?.as_mut();
        let calls = self.unit_calls.get_mut(row).ok_or(Mute::NoSet)?;
        let copy = copy.ok_or(Mute::OffTheAir)?;
        speak((copy.length, &mut copy.used), calls, (now, beat))
    }

    /// Put the three blocks on the state hash: nothing at all while no key was ever
    /// pressed (item 136's block rule; the module docs say why last touch may wait).
    pub fn encode(&self, enc: &mut Enc) {
        if !self.begun {
            return;
        }
        enc.u8(Self::KEY_HASH_TAG);
        for key in &*self.keys {
            enc.u32(key.presses);
            enc.u8(key.length.map_or(0, PageLength::beats));
        }
        // How many words are held, and then those and no other, by holder and by row.
        let held = self.known.iter().map(|known| known.count_ones());
        enc.u32(held.fold(0, u32::saturating_add));
        for (holder, known) in (0_u32..).zip(self.known.iter()) {
            for word in
                rows_in(*known).filter_map(|of| self.slot(crate::math::index::row(holder), of))
            {
                enc.u32(holder);
                encode_copy(enc, word);
            }
        }
        enc.u8(Self::SET_HASH_TAG);
        for copy in &*self.copies {
            enc.bool(copy.is_some());
            if let Some(copy) = copy {
                encode_copy(enc, *copy);
            }
        }
        for calls in self.stake_calls.iter().chain(self.unit_calls.iter()) {
            let (last, before) = (calls.map(|it| it.last), calls.and_then(|it| it.before));
            for spoken in [last, before] {
                enc.bool(spoken.is_some());
                if let Some(spoken) = spoken {
                    enc.u32(spoken.tick.raw());
                    enc.u8(spoken.square.raw());
                }
            }
        }
        enc.u8(Self::TOUCH_HASH_TAG);
        for touch in self.stake_touch.iter().chain(self.unit_touch.iter()) {
            enc.u32(touch.raw());
        }
    }
}

fn encode_copy(enc: &mut Enc, copy: PageCopy) {
    enc.u32(copy.stake.raw());
    enc.u32(copy.press);
    enc.u8(copy.length.beats());
    enc.u64(copy.used.raw());
}

/// Why a set with this page and these calls behind it may not speak on `tick`.
fn mute(
    (length, used): (PageLength, Beats),
    calls: Option<Calls>,
    (tick, beat): (Tick, BeatTicks),
) -> Option<Mute> {
    let running = Beat::at(tick, beat);
    if used == Beats::all(length) {
        return Some(Mute::PageSpent);
    }
    // A set keyed anew has a fresh page, and may have spoken on this beat already.
    let spoke = calls.is_some_and(|calls| Beat::at(calls.last.tick, beat) >= running);
    (spoke || used.holds(running.on(length))).then_some(Mute::BeatUsed)
}

/// A set with this page and these calls behind it speaks: the running beat is used from
/// here on.
fn speak(
    (length, used): (PageLength, &mut Beats),
    calls: &mut Option<Calls>,
    (now, beat): (Spoken, BeatTicks),
) -> Result<(), Mute> {
    if let Some(why) = mute((length, *used), *calls, (now.tick, beat)) {
        return Err(why);
    }
    *used = used.with(Beat::at(now.tick, beat).on(length));
    *calls = Some(Calls {
        last: now,
        before: calls.map(|calls| calls.last),
    });
    Ok(())
}

/// A key as a save carries it: the beacon row, its presses, and while it is on the air
/// how many beats its page has.
pub type KeyRow = (u32, u32, Option<u8>);

/// A set's calls as a save carries them: its row, the latest call's tick and square, and
/// the one before.
pub type CallsRow = (u32, (u32, u8), Option<(u32, u8)>);

/// What is known of a page as a save carries it: the row of the unit or the Stake that
/// knows it, the Stake whose page it is, the press, the page's beats and those used.
pub type CopyRow = (u32, u32, u32, u8, u64);

/// [`OnTheAir`] as a save carries it. A row that holds nothing is left out, and the rest
/// ascend.
#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct OnTheAirFile {
    /// Whether any key was ever pressed.
    pub begun: bool,
    /// The key of each Stake that was ever keyed.
    pub keys: Vec<KeyRow>,
    /// The word each Stake holds of pages, by its row and then by the row of the Stake
    /// whose page it is.
    pub words: Vec<CopyRow>,
    /// The calls of each Stake that spoke.
    pub stake_calls: Vec<CallsRow>,
    /// Each unit's copy of a page.
    pub copies: Vec<CopyRow>,
    /// The calls of each unit that spoke.
    pub unit_calls: Vec<CallsRow>,
    /// Each Stake's last touch, by row, where it is not tick 0.
    pub stake_touch: Vec<(u32, u32)>,
    /// Each unit's last touch, by row, where it is not tick 0.
    pub unit_touch: Vec<(u32, u32)>,
}

/// A column of an [`OnTheAirFile`] that no run writes, by its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OnTheAirRefused(pub &'static str);

/// What a restore holds an [`OnTheAirFile`] against.
#[derive(Clone, Copy, Debug)]
pub struct AirHolders<'a> {
    /// The restored Stakes.
    pub beacons: &'a BeaconTable,
    /// The restored units.
    pub units: &'a UnitTable,
    /// The tick the save was made on.
    pub tick: Tick,
    /// How long a beat is.
    pub beat: BeatTicks,
}

/// The rows of `column` that `write` makes something of, each with its number.
fn rows_of<T: Copy, R>(column: &[T], write: impl Fn(u32, T) -> Option<R>) -> Vec<R> {
    (0..)
        .zip(column)
        .filter_map(|(row, value)| write(row, *value))
        .collect()
}

fn copy_row(row: u32, copy: PageCopy) -> CopyRow {
    let (stake, length) = (copy.stake.raw(), copy.length.beats());
    (row, stake, copy.press, length, copy.used.raw())
}

fn calls_row(row: u32, calls: Option<Calls>) -> Option<CallsRow> {
    let said = |spoken: Spoken| (spoken.tick.raw(), spoken.square.raw());
    calls.map(|calls| (row, said(calls.last), calls.before.map(said)))
}

fn touch_row(row: u32, touch: Tick) -> Option<(u32, u32)> {
    (touch != Tick::ZERO).then_some((row, touch.raw()))
}

impl OnTheAirFile {
    /// `table` as a save carries it.
    #[must_use]
    pub fn of(table: &OnTheAir) -> OnTheAirFile {
        OnTheAirFile {
            begun: table.begun,
            keys: rows_of(&table.keys, |row, key| {
                let length = key.length.map(PageLength::beats);
                (key != Key::NEVER).then_some((row, key.presses, length))
            }),
            words: (0_u32..)
                .zip(table.known.iter())
                .flat_map(|(holder, known)| {
                    rows_in(*known)
                        .filter_map(move |of| table.slot(crate::math::index::row(holder), of))
                        .map(move |word| copy_row(holder, word))
                })
                .collect(),
            stake_calls: rows_of(&table.stake_calls, calls_row),
            copies: rows_of(&table.copies, |row, copy| {
                copy.map(|copy| copy_row(row, copy))
            }),
            unit_calls: rows_of(&table.unit_calls, calls_row),
            stake_touch: rows_of(&table.stake_touch, touch_row),
            unit_touch: rows_of(&table.unit_touch, touch_row),
        }
    }

    /// The table of `rooms`, a match's most Stakes and most units, that holds this.
    ///
    /// # Errors
    ///
    /// [`OnTheAirRefused`] for what no run writes: rows out of order, twice, past their
    /// table or of a row that is free; a page of a length no page has, or a beat past
    /// it; a key on the air at a Stake that does not stand or holds no commission; a
    /// Stake that was keyed and does not know its own page; a copy or a word from a press
    /// its Stake has not had, or of a Stake never raised or another seat's; one page of
    /// two lengths; a word held by a Stake that does not stand; a Stake's call where it
    /// does not stand or was never keyed; a call in the future, or two out of order or on
    /// one beat; a last touch in the future; and any key, word, copy or call in a match
    /// said to have pressed none.
    ///
    /// A copy or a word whose Stake is gone is right, and so is a last touch older than the
    /// Stake: a Keybearer who raised it out of touch gave it that.
    pub fn restore(
        &self,
        rooms: (u32, u32),
        holders: AirHolders<'_>,
    ) -> Result<OnTheAir, OnTheAirRefused> {
        let mut table = OnTheAir::new(rooms.0, rooms.1);
        table.begun = self.begun;
        let silent = self.keys.is_empty()
            && self.words.is_empty()
            && self.stake_calls.is_empty()
            && self.copies.is_empty()
            && self.unit_calls.is_empty();
        if !self.begun && !silent {
            return Err(OnTheAirRefused("air_begun"));
        }
        let (stakes, units) = (holders.beacons.frees(), holders.units.frees());
        self.restore_keys(&mut table, holders.beacons)?;
        let mut pages = Pages::new();
        self.restore_words(&mut table, holders.beacons, &mut pages)?;
        self.restore_copies(&mut table, holders, &mut pages)?;
        let spoke = |row: &CallsRow| {
            let row = crate::math::index::row(row.0);
            let keyed = table.key(row).is_some_and(|key| key.presses != 0);
            holders.beacons.stands(row) && keyed
        };
        if !self.stake_calls.iter().all(spoke) {
            return Err(OnTheAirRefused("air_stake_calls"));
        }
        let now = holders.tick;
        for (file, free, column, what) in [
            (
                &self.stake_calls,
                stakes,
                &mut table.stake_calls,
                "air_stake_calls",
            ),
            (
                &self.unit_calls,
                units,
                &mut table.unit_calls,
                "air_unit_calls",
            ),
        ] {
            let mut held = Held::of(free, what);
            for (row, last, before) in file {
                let calls =
                    calls_of(*last, *before, (now, holders.beat)).ok_or(OnTheAirRefused(what))?;
                *held.slot(column, *row)? = Some(calls);
            }
        }
        for (file, free, column, what) in [
            (
                &self.stake_touch,
                stakes,
                &mut table.stake_touch,
                "air_stake_touch",
            ),
            (
                &self.unit_touch,
                units,
                &mut table.unit_touch,
                "air_unit_touch",
            ),
        ] {
            let mut held = Held::of(free, what);
            for (row, tick) in file {
                let touch = Tick::new(*tick);
                if touch == Tick::ZERO || touch > now {
                    return Err(OnTheAirRefused(what));
                }
                *held.slot(column, *row)? = touch;
            }
        }
        Ok(table)
    }

    fn restore_keys(
        &self,
        table: &mut OnTheAir,
        beacons: &BeaconTable,
    ) -> Result<(), OnTheAirRefused> {
        const WHAT: &str = "air_keys";
        let mut held = Held::of(beacons.frees(), WHAT);
        for (row, presses, beats) in &self.keys {
            let length = match *beats {
                None => None,
                Some(beats) => {
                    let at = crate::math::index::row(*row);
                    let record = beacons.pressed().get(at);
                    let may = record.is_some_and(|record| crate::holdfast::may_join(*record));
                    let length = PageLength::of_beats(u32::from(beats))
                        .filter(|_| may && beacons.stands(at));
                    Some(length.ok_or(OnTheAirRefused(WHAT))?)
                }
            };
            if *presses == 0 {
                return Err(OnTheAirRefused(WHAT));
            }
            *held.slot(&mut table.keys, *row)? = Key {
                presses: *presses,
                length,
            };
        }
        Ok(())
    }

    /// Run once the keys are restored, which each word is held against.
    fn restore_words(
        &self,
        table: &mut OnTheAir,
        beacons: &BeaconTable,
        pages: &mut Pages,
    ) -> Result<(), OnTheAirRefused> {
        const WHAT: OnTheAirRefused = OnTheAirRefused("air_words");
        let mut last = None;
        for file in &self.words {
            let holder = crate::math::index::row(file.0);
            let seat = beacons.seats().get(holder).copied();
            let copy = copy_of(*file, seat, (table, beacons), pages).ok_or(WHAT)?;
            let place = (holder, row_of(copy.stake));
            if !beacons.stands(holder) || last.is_some_and(|last| place <= last) {
                return Err(WHAT);
            }
            last = Some(place);
            table.learn(holder, copy);
        }
        // A press tells its Stake of the page, and nothing but its fall takes that away.
        let knows_its_own = |(row, presses, beats): &KeyRow| {
            let row = crate::math::index::row(*row);
            let own = beacons.ids().get(row).map(|id| BeaconId::new(*id));
            let own = own.and_then(|id| table.word(row, id));
            let agrees = |own: PageCopy| {
                own.press == *presses && beats.is_none_or(|beats| own.length.beats() == beats)
            };
            !beacons.stands(row) || own.is_some_and(agrees)
        };
        if self.keys.iter().all(knows_its_own) {
            Ok(())
        } else {
            Err(WHAT)
        }
    }

    /// Run once the keys are restored, which each copy is held against.
    fn restore_copies(
        &self,
        table: &mut OnTheAir,
        holders: AirHolders<'_>,
        pages: &mut Pages,
    ) -> Result<(), OnTheAirRefused> {
        const WHAT: &str = "air_copies";
        let AirHolders { beacons, units, .. } = holders;
        let mut held = Held::of(units.frees(), WHAT);
        for file in &self.copies {
            let seat = units.seats().get(crate::math::index::row(file.0)).copied();
            let copy = copy_of(*file, seat, (table, beacons), pages);
            let copy = copy.ok_or(OnTheAirRefused(WHAT))?;
            *held.slot(&mut table.copies, file.0)? = Some(copy);
        }
        Ok(())
    }
}

/// The beats of each page a save speaks of, by its Stake and its press.
type Pages = BTreeMap<(u32, u32), u8>;

/// What somebody of `seat` knows of a page, or `None` where no run could have told it.
fn copy_of(
    (_, stake, press, beats, used): CopyRow,
    seat: Option<u8>,
    (table, beacons): (&OnTheAir, &BeaconTable),
    pages: &mut Pages,
) -> Option<PageCopy> {
    // A page has one length, whoever knows of it.
    if *pages.entry((stake, press)).or_insert(beats) != beats {
        return None;
    }
    let stake = BeaconId::new(stake);
    let length = PageLength::of_beats(u32::from(beats))?;
    let used = Beats::of(used, length)?;
    let agrees = match beacons.row_of(stake) {
        Ok(at) => {
            let of = beacons.seats().get(at.index()).copied();
            let key = table.key(at.index())?;
            seat.is_some() && seat == of && press <= key.presses
        }
        Err(_) => crate::snapshot::given(beacons.ids(), stake.raw()),
    };
    (press != 0 && agrees).then_some(PageCopy {
        stake,
        press,
        length,
        used,
    })
}

/// A set's calls, or `None` where one is after `now` or the two are not on two beats,
/// the later one last.
fn calls_of(
    last: (u32, u8),
    before: Option<(u32, u8)>,
    (now, beat): (Tick, BeatTicks),
) -> Option<Calls> {
    let said = |(tick, square): (u32, u8)| Spoken {
        tick: Tick::new(tick),
        square: Square::from_raw(square),
    };
    let (last, before) = (said(last), before.map(said));
    let in_order =
        before.is_none_or(|before| Beat::at(before.tick, beat) < Beat::at(last.tick, beat));
    (last.tick <= now && in_order).then_some(Calls { last, before })
}

/// The rows of one column of a save, taken in ascending order and only where somebody
/// holds them.
struct Held<'a> {
    free: &'a [bool],
    next: u32,
    what: &'static str,
}

impl<'a> Held<'a> {
    const fn of(free: &'a [bool], what: &'static str) -> Held<'a> {
        Held {
            free,
            next: 0,
            what,
        }
    }

    fn slot<'t, T>(&mut self, column: &'t mut [T], row: u32) -> Result<&'t mut T, OnTheAirRefused> {
        let refused = OnTheAirRefused(self.what);
        let index = crate::math::index::row(row);
        if row < self.next || self.free.get(index) != Some(&false) {
            return Err(refused);
        }
        self.next = row.saturating_add(1);
        column.get_mut(index).ok_or(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`Known`] has a bit for every row the beacon table may hold, at every count of
    /// seats a match may have.
    #[test]
    fn every_beacon_row_has_a_bit() {
        for seats in 1..=64 {
            let rows = crate::world::beacon_limit_of(seats);
            assert!(rows <= Known::BITS, "{seats} seats have {rows} rows");
        }
        assert_eq!(rows_in(0b1_0110).collect::<Vec<_>>(), [1, 2, 4]);
        assert_eq!(rows_in(bit_of(127)).collect::<Vec<_>>(), [127]);
        assert_eq!(rows_in(0).count(), 0);
    }

    /// A Stake that has had every press that is counted is refused one more, and keeps
    /// the page it has.
    #[test]
    fn the_last_press_is_the_last() {
        let stake = BeaconId::new(0);
        let mut table = OnTheAir::new(1, 1);
        if let Some(key) = table.keys.get_mut(0) {
            key.presses = u32::MAX - 1;
        }
        assert_eq!(table.press(0, stake, PageLength::Sixteen), Ok(()));
        let before = table.clone();
        assert_eq!(
            table.press(0, stake, PageLength::ThirtyTwo),
            Err(KeyRefused::PressesSpent)
        );
        assert_eq!(table, before);
        assert_eq!(
            table.page(0).map(|page| page.length),
            Some(PageLength::Sixteen)
        );
    }
}
