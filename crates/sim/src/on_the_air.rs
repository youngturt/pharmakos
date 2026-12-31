// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which Stakes are on the air, what each set knows of its page, and how old each
//! machine's word of home is (`docs/design/sensing.md`, section 3.7;
//! `docs/design/m8-plan-voices.md`, sections 2 and 3, `voice1`).
//!
//! Three things, each a row a Stake or a unit:
//!
//! * **The key** of a Stake: how many times it was pressed, and the page of the
//!   latest press while the Stake is on the air.
//! * **The set** of a Stake or a unit: the two calls it made last, and a unit's own
//!   copy of its Stake's page.
//! * **The last touch** of a Stake or a unit: the tick it was last in touch with home.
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
//! one that was never saved. Until that press nothing reads it, and it follows from what
//! the hash does hold on each tick. From the press on, all of it is hashed on every tick,
//! even when no Stake is on the air any more.

use crate::air::Square;
use crate::encoding::Enc;
use crate::math::quantity::Tick;
use crate::reserved::Reserved;
use crate::tables::{BeaconId, BeaconTable, UnitId, UnitTable};
use crate::voice::{Beat, PageBeat, PageLength};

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
    /// The beats the Stake knows are used.
    pub used: Beats,
    /// The beats home has heard, or been told of by a unit or a Stake in touch with it.
    /// Home's own word: the Stake, out of touch, does not know it.
    pub heard: Beats,
}

/// A Stake's key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    /// How many times it was pressed. It outlives the page, so that no page from an
    /// earlier press is ever taken for a later one's.
    pub presses: u32,
    /// The page of the latest press, while the Stake is on the air.
    pub page: Option<Page>,
}

impl Key {
    const NEVER: Key = Key {
        presses: 0,
        page: None,
    };
}

/// A unit's own copy of a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PageCopy {
    /// The Stake whose page it is. A unit homed anew while it is out of touch still
    /// carries the page of the Stake it left.
    pub stake: BeaconId,
    /// Which press of that Stake's it is from, the first being 1.
    pub press: u32,
    /// How many beats it has.
    pub length: PageLength,
    /// The beats the unit knows are used.
    pub used: Beats,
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
    /// Nobody alive holds it.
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

    /// Whether any key was ever pressed in the match.
    #[must_use]
    pub const fn has_begun(&self) -> bool {
        self.begun
    }

    /// The key of the Stake in `row`, or `None` past the table.
    #[must_use]
    pub fn key(&self, row: usize) -> Option<Key> {
        self.keys.get(row).copied()
    }

    /// The page of the Stake in `row`, while it is on the air.
    #[must_use]
    pub fn page(&self, row: usize) -> Option<Page> {
        self.key(row)?.page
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

    /// The page of the Stake in `row`, whose id is `stake`, as a unit is handed it.
    pub(crate) fn copy_for(&self, row: usize, stake: BeaconId) -> Option<PageCopy> {
        let Key { presses, page } = self.key(row)?;
        page.map(|page| PageCopy {
            stake,
            press: presses,
            length: page.length,
            used: page.used,
        })
    }

    /// The live page of the Stake in `row`, where `copy` is of that page and of no
    /// earlier press's.
    pub(crate) fn same_page(&mut self, row: usize, copy: PageCopy) -> Option<&mut Page> {
        let key = self.keys.get_mut(row)?;
        key.page.as_mut().filter(|_| key.presses == copy.press)
    }

    pub(crate) fn page_mut(&mut self, row: usize) -> Option<&mut Page> {
        self.keys.get_mut(row)?.page.as_mut()
    }

    pub(crate) fn set_copy(&mut self, row: usize, copy: Option<PageCopy>) {
        if let Some(slot) = self.copies.get_mut(row) {
            *slot = copy;
        }
    }

    /// A fresh page for the Stake in `row`: nothing on it is used or heard.
    pub(crate) fn press(&mut self, row: usize, length: PageLength) -> Result<(), KeyRefused> {
        let key = self.keys.get_mut(row).ok_or(KeyRefused::NoStake)?;
        let presses = key.presses.checked_add(1);
        key.presses = presses.ok_or(KeyRefused::PressesSpent)?;
        key.page = Some(Page {
            length,
            used: Beats::NONE,
            heard: Beats::NONE,
        });
        self.begun = true;
        Ok(())
    }

    /// The Stake in `row` goes off the air. How often it was pressed stays, so a page
    /// still in the field is known for an old one.
    pub(crate) fn silence(&mut self, row: usize) {
        if let Some(key) = self.keys.get_mut(row) {
            key.page = None;
        }
    }

    /// The Stake in `row` fell: it is off the air, and nobody asks what it said.
    pub(crate) fn stake_fell(&mut self, row: usize) {
        self.silence(row);
        if let Some(calls) = self.stake_calls.get_mut(row) {
            *calls = None;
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

    /// The Stake in `row` speaks on `tick` from `square`, on its own page.
    pub(crate) fn stake_speaks(&mut self, row: usize, now: Spoken) -> Result<(), Mute> {
        let page = self.keys.get_mut(row).ok_or(Mute::NoSet)?.page.as_mut();
        let calls = self.stake_calls.get_mut(row).ok_or(Mute::NoSet)?;
        let page = page.ok_or(Mute::OffTheAir)?;
        speak((page.length, &mut page.used), calls, now)
    }

    /// The unit in `row` speaks on `tick` from `square`, on its copy of a page.
    pub(crate) fn unit_speaks(&mut self, row: usize, now: Spoken) -> Result<(), Mute> {
        let copy = self.copies.get_mut(row).ok_or(Mute::NoSet)?.as_mut();
        let calls = self.unit_calls.get_mut(row).ok_or(Mute::NoSet)?;
        let copy = copy.ok_or(Mute::OffTheAir)?;
        speak((copy.length, &mut copy.used), calls, now)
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
            enc.bool(key.page.is_some());
            if let Some(page) = key.page {
                enc.u8(page.length.beats());
                enc.u64(page.used.raw());
                enc.u64(page.heard.raw());
            }
        }
        enc.u8(Self::SET_HASH_TAG);
        for copy in &*self.copies {
            enc.bool(copy.is_some());
            if let Some(copy) = copy {
                enc.u32(copy.stake.raw());
                enc.u32(copy.press);
                enc.u8(copy.length.beats());
                enc.u64(copy.used.raw());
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

/// A set with this page and these calls behind it speaks: the running beat is used from
/// here on.
fn speak(
    (length, used): (PageLength, &mut Beats),
    calls: &mut Option<Calls>,
    now: Spoken,
) -> Result<(), Mute> {
    let running = Beat::at(now.tick);
    let on_page = running.on(length);
    if *used == Beats::all(length) {
        return Err(Mute::PageSpent);
    }
    // A set keyed anew has a fresh page, and may have spoken on this beat already.
    let spoke = calls.is_some_and(|calls| Beat::at(calls.last.tick) >= running);
    if spoke || used.holds(on_page) {
        return Err(Mute::BeatUsed);
    }
    *used = used.with(on_page);
    *calls = Some(Calls {
        last: now,
        before: calls.map(|calls| calls.last),
    });
    Ok(())
}

/// A key as a save carries it: the beacon row, its presses, and while it is on the air
/// its page's beats, those used and those heard.
pub type KeyRow = (u32, u32, Option<(u8, u64, u64)>);

/// A set's calls as a save carries them: its row, the latest call's tick and square, and
/// the one before.
pub type CallsRow = (u32, (u32, u8), Option<(u32, u8)>);

/// A unit's copy of a page as a save carries it: the unit row, the Stake, the press, the
/// page's beats and those used.
pub type CopyRow = (u32, u32, u32, u8, u64);

/// [`OnTheAir`] as a save carries it. A row that holds nothing is left out, and the rest
/// ascend.
#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct OnTheAirFile {
    /// Whether any key was ever pressed.
    pub begun: bool,
    /// The key of each Stake that was ever keyed.
    pub keys: Vec<KeyRow>,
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
}

/// The rows of `column` that `write` makes something of, each with its number.
fn rows_of<T: Copy, R>(column: &[T], write: impl Fn(u32, T) -> Option<R>) -> Vec<R> {
    (0..)
        .zip(column)
        .filter_map(|(row, value)| write(row, *value))
        .collect()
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
                let page = key
                    .page
                    .map(|page| (page.length.beats(), page.used.raw(), page.heard.raw()));
                (key != Key::NEVER).then_some((row, key.presses, page))
            }),
            stake_calls: rows_of(&table.stake_calls, calls_row),
            copies: rows_of(&table.copies, |row, copy| {
                copy.map(|copy| {
                    let (stake, length) = (copy.stake.raw(), copy.length.beats());
                    (row, stake, copy.press, length, copy.used.raw())
                })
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
    /// it; a key on the air at a Stake with no commission; a copy from a press its Stake
    /// has not had, or of another length than that press's page, or of a Stake never
    /// raised or another seat's; a call in the future, or two out of order or on one
    /// beat; a last touch in the future; and any key, copy or call in a match said to
    /// have pressed none.
    ///
    /// A copy whose Stake is gone is right, and so is a last touch older than the
    /// Stake: a Keybearer who raised it out of touch gave it that.
    pub fn restore(
        &self,
        rooms: (u32, u32),
        holders: AirHolders<'_>,
    ) -> Result<OnTheAir, OnTheAirRefused> {
        let mut table = OnTheAir::new(rooms.0, rooms.1);
        table.begun = self.begun;
        let silent = self.keys.is_empty()
            && self.stake_calls.is_empty()
            && self.copies.is_empty()
            && self.unit_calls.is_empty();
        if !self.begun && !silent {
            return Err(OnTheAirRefused("air_begun"));
        }
        let (stakes, units) = (holders.beacons.frees(), holders.units.frees());
        self.restore_keys(&mut table, holders.beacons)?;
        self.restore_copies(&mut table, holders)?;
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
                let calls = calls_of(*last, *before, now).ok_or(OnTheAirRefused(what))?;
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
        for (row, presses, page) in &self.keys {
            let page = match *page {
                None => None,
                Some((beats, used, heard)) => {
                    let record = beacons.pressed().get(crate::math::index::row(*row));
                    if !record.is_some_and(|record| crate::holdfast::may_join(*record)) {
                        return Err(OnTheAirRefused(WHAT));
                    }
                    let page = length_of(beats).and_then(|length| {
                        Some(Page {
                            length,
                            used: Beats::of(used, length)?,
                            heard: Beats::of(heard, length)?,
                        })
                    });
                    Some(page.ok_or(OnTheAirRefused(WHAT))?)
                }
            };
            if *presses == 0 {
                return Err(OnTheAirRefused(WHAT));
            }
            *held.slot(&mut table.keys, *row)? = Key {
                presses: *presses,
                page,
            };
        }
        Ok(())
    }

    /// Run once the keys are restored, which each copy is held against.
    fn restore_copies(
        &self,
        table: &mut OnTheAir,
        holders: AirHolders<'_>,
    ) -> Result<(), OnTheAirRefused> {
        const WHAT: &str = "air_copies";
        let AirHolders { beacons, units, .. } = holders;
        let mut held = Held::of(units.frees(), WHAT);
        for (row, stake, press, beats, used) in &self.copies {
            let stake = BeaconId::new(*stake);
            let copy = length_of(*beats).and_then(|length| {
                Some(PageCopy {
                    stake,
                    press: *press,
                    length,
                    used: Beats::of(*used, length)?,
                })
            });
            let agrees = match beacons.row_of(stake) {
                Ok(at) => {
                    let seat = units.seats().get(crate::math::index::row(*row));
                    let key = table.key(at.index());
                    seat == beacons.seats().get(at.index())
                        && key.is_some_and(|key| {
                            let another =
                                |page: Page| key.presses == *press && page.length.beats() != *beats;
                            *press <= key.presses && !key.page.is_some_and(another)
                        })
                }
                Err(_) => crate::snapshot::given(beacons.ids(), stake.raw()),
            };
            let copy = copy
                .filter(|_| *press != 0 && agrees)
                .ok_or(OnTheAirRefused(WHAT))?;
            *held.slot(&mut table.copies, *row)? = Some(copy);
        }
        Ok(())
    }
}

/// The page length of `beats`.
fn length_of(beats: u8) -> Option<PageLength> {
    [
        PageLength::Sixteen,
        PageLength::ThirtyTwo,
        PageLength::SixtyFour,
    ]
    .into_iter()
    .find(|length| length.beats() == beats)
}

/// A set's calls, or `None` where one is after `now` or the two are not on two beats,
/// the later one last.
fn calls_of(last: (u32, u8), before: Option<(u32, u8)>, now: Tick) -> Option<Calls> {
    let said = |(tick, square): (u32, u8)| Spoken {
        tick: Tick::new(tick),
        square: Square::from_raw(square),
    };
    let (last, before) = (said(last), before.map(said));
    let in_order = before.is_none_or(|before| Beat::at(before.tick) < Beat::at(last.tick));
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
