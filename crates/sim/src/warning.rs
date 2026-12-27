// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What word a seat had of the unit that took a Stake or a licensed building
//! of its (M7's `sense1d-pulse`; `docs/design/sensing.md`, section 6): how the
//! Sensor Spire's licence is earned.
//!
//! A Stake or a licensed building falls **unwarned** when the shot that killed
//! it was an enemy unit's and neither its seat nor its own group had been told
//! of that unit within `verifier.reach_memory_ms`. The one word that does not
//! count is the fallen thing's own: what it saw of its attacker itself. Its
//! group's picture says when the group was last told and not by whom, so this
//! table keeps, for each Stake and licensed building, each enemy unit in its
//! own sight or lately out of it, with the last word anything else gave.
//!
//! The table is brought up to date once a decision interval, before that
//! tick's looks are written ([`crate::world::World`]'s sightings), so a word
//! read from a picture there was told before the unit came into the thing's
//! own sight:
//!
//! - a unit that comes into sight takes the word the pictures hold then;
//! - while it stays in sight nothing is a warning, whoever tells it;
//! - once it is out of sight, a word told since is a warning again, and an older
//!   one is taken for the thing's own look.
//!
//! A row goes once its unit has been out of sight for the whole memory, or
//! when either of the two is gone. Which seats have lost something unwarned is
//! kept until the settlement awards the licence ([`crate::licence`]).
//!
//! Both are hashed and saved whole.

use crate::encoding::Enc;
use crate::reserved::Reserved;
use crate::tables::SeatId;

/// What one Stake or licensed building knows of one enemy unit's coming.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WarningRow {
    /// The Stake or the structure, as [`crate::knowledge::AssetId::raw`].
    pub watcher: u32,
    /// The enemy unit, as [`crate::knowledge::AssetId::raw`].
    pub unit: u32,
    /// The tick its group or its seat was last told of the unit by anything but
    /// its own sight, as of the last time the unit came into that sight. `None`
    /// for a unit nothing told of.
    pub told: Option<u32>,
    /// The tick the unit was found out of its sight, `None` while it is in
    /// sight.
    pub out: Option<u32>,
}

impl WarningRow {
    /// The last word of the unit that is not the watcher's own look, where the
    /// pictures were last told of it on `pictured`.
    #[must_use]
    pub fn word(&self, pictured: Option<u32>) -> Option<u32> {
        match self.out {
            Some(out) if pictured >= Some(out) => pictured,
            _ => self.told,
        }
    }
}

/// Why [`WarningTable::restore`] refused what a snapshot holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WarningRefused {
    /// The rows are not strictly ascending by watcher and unit, or the seats
    /// not strictly ascending.
    Ragged,
    /// More rows than the table's room.
    OverRoom {
        /// How many there are.
        rows: u32,
        /// The room.
        room: u32,
    },
    /// A seat the match has not got.
    Unseated {
        /// The seat.
        seat: u8,
    },
}

/// Every [`WarningRow`], ascending by watcher and unit, and the seats that lost
/// something unwarned since the last settlement (see the module docs).
///
/// **Its room** is a row for every unit the match may hold beside every Stake
/// and every structure it may stand at once, so none is ever refused.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct WarningTable {
    /// How many seats the match has: seat ids below this.
    seats: u32,
    /// How many rows it holds at most.
    room: u32,
    rows: Reserved<WarningRow>,
    /// The rows as the pass under way rebuilds them; empty between passes.
    next: Reserved<WarningRow>,
    /// The seats that lost something unwarned, ascending.
    unwarned: Reserved<u8>,
}

impl WarningTable {
    /// The rows' tag in the state hash, after what each Stake last told of its
    /// study's 50 ([`crate::tables::BeaconTable::STUDIED_HASH_TAG`]).
    pub const HASH_TAG: u8 = 51;
    /// The unwarned seats' tag.
    pub const UNWARNED_HASH_TAG: u8 = 52;

    /// An empty table for `seats` seats, with room for `room` rows.
    #[must_use]
    pub fn with_room(seats: u32, room: u32) -> WarningTable {
        let mut table = WarningTable {
            seats,
            room,
            ..WarningTable::default()
        };
        table.reserve_rows();
        table
    }

    /// The table's whole room, reserved whatever it holds now: what the
    /// world's one statement of its tables' rooms calls at construction and at
    /// a restore.
    pub fn reserve_rows(&mut self) {
        let room = crate::math::index::row(self.room);
        self.rows.reserve_total(room);
        self.next.reserve_total(room);
        self.unwarned
            .reserve_total(crate::math::index::row(self.seats));
    }

    /// Every row, ascending by watcher and unit.
    #[must_use]
    pub fn rows(&self) -> &[WarningRow] {
        &self.rows
    }

    /// The seats that lost something unwarned since the last settlement,
    /// ascending.
    #[must_use]
    pub fn unwarned(&self) -> &[u8] {
        &self.unwarned
    }

    /// Whether `seat` lost something unwarned since the last settlement.
    #[must_use]
    pub fn is_unwarned(&self, seat: SeatId) -> bool {
        self.unwarned.binary_search(&seat.raw()).is_ok()
    }

    /// The row of `unit` at `watcher`.
    #[must_use]
    pub fn of(&self, watcher: u32, unit: u32) -> Option<WarningRow> {
        // item 62: a pair has one row, so the key is unique.
        let at = self
            .rows
            .binary_search_by_key(&(watcher, unit), |row| (row.watcher, row.unit))
            .ok()?;
        self.rows.get(at).copied()
    }

    /// `seat` lost something unwarned.
    pub(crate) fn note_unwarned(&mut self, seat: SeatId) {
        if u32::from(seat.raw()) < self.seats
            && let Err(at) = self.unwarned.binary_search(&seat.raw())
        {
            self.unwarned.insert(at, seat.raw());
        }
    }

    /// Whether `seat` lost something unwarned, which is forgotten.
    pub(crate) fn take_unwarned(&mut self, seat: SeatId) -> bool {
        match self.unwarned.binary_search(&seat.raw()) {
            Ok(at) => {
                self.unwarned.remove(at);
                true
            }
            Err(_) => false,
        }
    }

    /// Where the rows of `watcher` begin.
    fn begin_of(&self, watcher: u32) -> usize {
        self.rows.partition_point(|row| row.watcher < watcher)
    }

    /// The units of `watcher`'s rows that the pass, on tick `now`, has not found
    /// in its sight: each keeps its row while it stands and `fresh` answers `true` for
    /// the tick it was found out of sight. Called once a watcher, after its
    /// every [`WarningTable::see`], whose rows began at `begun`.
    pub(crate) fn keep_out_of_sight(
        &mut self,
        (watcher, begun): (u32, usize),
        now: u32,
        stands: impl Fn(u32) -> bool,
        fresh: impl Fn(u32) -> bool,
    ) {
        if let Some(seen) = self.next.get_mut(begun..) {
            // item 62: a watcher sees a unit once, so the key is unique.
            seen.sort_unstable_by_key(|row| row.unit);
        }
        let seen = self.next.len();
        let mut at = self.begin_of(watcher);
        while let Some(row) = self
            .rows
            .get(at)
            .copied()
            .filter(|row| row.watcher == watcher)
        {
            at = at.saturating_add(1);
            let still = self
                .next
                .get(begun..seen)
                .is_some_and(|rows| rows.binary_search_by_key(&row.unit, |row| row.unit).is_ok());
            // E7: rule: a unit in sight until now is found out of it now
            let out = row.out.unwrap_or(now);
            if !still && stands(row.unit) && fresh(out) {
                self.next.push(WarningRow {
                    out: Some(out),
                    ..row
                });
            }
        }
    }

    /// Where the pass's next row goes: where its next watcher's begin.
    pub(crate) fn next_row(&self) -> usize {
        self.next.len()
    }

    /// `watcher` has `unit` in its own sight, and `pictured` answers when the
    /// pictures it reads were last told of the unit, asked only where the unit
    /// has just come into sight.
    pub(crate) fn see(&mut self, watcher: u32, unit: u32, pictured: impl FnOnce() -> Option<u32>) {
        let told = match self.of(watcher, unit) {
            Some(row) if row.out.is_none() => row.told,
            Some(row) => row.word(pictured()),
            None => pictured(),
        };
        self.next.push(WarningRow {
            watcher,
            unit,
            told,
            out: None,
        });
    }

    /// The pass is over: its rows are the table's.
    pub(crate) fn finish(&mut self) {
        // item 62: a pair is written once a pass, so the key is unique.
        self.next
            .sort_unstable_by_key(|row| (row.watcher, row.unit));
        core::mem::swap(&mut self.rows, &mut self.next);
        self.next.clear();
    }

    /// The hash blocks (item 136's block rule), each nothing while its list is
    /// empty: the rows, and the unwarned seats.
    pub fn encode(&self, enc: &mut Enc) {
        if !self.rows.is_empty() {
            enc.u8(Self::HASH_TAG);
            // E7: cannot miss: a count of rows of a table whose room is a `u32`
            enc.len(u32::try_from(self.rows.len()).unwrap_or(u32::MAX));
            for row in &self.rows {
                enc.u32(row.watcher);
                enc.u32(row.unit);
                for tick in [row.told, row.out] {
                    enc.bool(tick.is_some());
                    if let Some(tick) = tick {
                        enc.u32(tick);
                    }
                }
            }
        }
        if !self.unwarned.is_empty() {
            enc.u8(Self::UNWARNED_HASH_TAG);
            // E7: cannot miss: a count of seats, which are fewer than a `u32` holds
            enc.len(u32::try_from(self.unwarned.len()).unwrap_or(u32::MAX));
            for seat in &self.unwarned {
                enc.u8(*seat);
            }
        }
    }

    /// Replace the table from a snapshot's rows and seats, keeping its room.
    ///
    /// # Errors
    ///
    /// [`WarningRefused`], and the table is as it was.
    pub fn restore(
        &mut self,
        rows: Vec<WarningRow>,
        unwarned: Vec<u8>,
    ) -> Result<(), WarningRefused> {
        let ordered = rows
            .iter()
            .zip(rows.iter().skip(1))
            .all(|(row, next)| (row.watcher, row.unit) < (next.watcher, next.unit));
        let seated = unwarned
            .iter()
            .zip(unwarned.iter().skip(1))
            .all(|(seat, next)| seat < next);
        if !ordered || !seated {
            return Err(WarningRefused::Ragged);
        }
        if let Some(seat) = unwarned.iter().find(|seat| u32::from(**seat) >= self.seats) {
            return Err(WarningRefused::Unseated { seat: *seat });
        }
        // E7: rule: a count past a `u32` is past the room, which is one
        let held = u32::try_from(rows.len()).unwrap_or(u32::MAX);
        if held > self.room {
            return Err(WarningRefused::OverRoom {
                rows: held,
                room: self.room,
            });
        }
        self.rows = rows.into();
        self.next.clear();
        self.unwarned = unwarned.into();
        self.reserve_rows();
        Ok(())
    }
}
