// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Marks (S4's slice 3; `docs/design/holdfast.md`, sections 4, 6, 12 and 18):
//! what a machine at a Commissioned Stake posts about a contact, for every
//! Stake the seat's network joins to it.
//!
//! A mark is data, never an order. It names a contact (a unit, by its id),
//! the Stake that posted it and the beats it was first posted and last seen
//! on. A seat holds one mark of a contact for each Stake that marks it, so
//! two networks of one seat marking one contact each hold their own, and no
//! machine's marking moves another Stake's mark. It is read only from a later beat than its first posting, so the order
//! machines act in changes nothing; it reaches a Sentry while the network
//! joins that Sentry's Stake to the Stake that posted it, worked out at the
//! last tick's end ([`crate::cable::Network::component`]); and it lapses once
//! its contact has gone unmarked for the rules table's `structures.mark_ms`,
//! or once the contact is gone. Every mark today came by buried cable: a mark
//! will carry the medium that brought it once radio exists (section 4).
//!
//! Hashed state and carried by the snapshot: a mark decides what a Sentry
//! fires on.

use crate::encoding::Enc;
use crate::reserved::Reserved;
use crate::tables::{BeaconId, SeatId};

/// The most marks one seat holds at once: a technical bound, so the table is
/// reserved once and a mark posted inside a tick allocates nothing. At its
/// room, a Stake not in doubt that marks a contact takes the place of the
/// seat's oldest mark of it by a Stake in doubt, or else of the seat's oldest
/// mark of any contact by one, so a doubtful word never keeps a trusted one
/// out (M6; decisions-log item 342); any other new mark is refused until one
/// lapses. Each mark refused or displaced is counted
/// ([`MarkTable::refused`]), never hashed.
///
/// PLACEHOLDER: marks a seat holds at once, 16 — owner, at S4's stage demo.
pub const MARKS_PER_SEAT: u32 = 16;

/// One mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MarkRow {
    /// The seat whose network holds it.
    pub seat: u8,
    /// The contact, by its unit id's raw value.
    pub unit: u32,
    /// The Stake whose machine marked it.
    pub poster: BeaconId,
    /// The beat it was first posted on: it is read from the next beat on.
    pub posted: u32,
    /// The beat it was last marked on: it lapses `mark_ms` after.
    pub seen: u32,
}

/// What [`MarkTable::post`] did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Posted {
    /// A new mark: told by `mark_posted`.
    New,
    /// The Stake already held a mark of the contact: it was marked again.
    Again,
    /// The seat holds its room of marks: nothing was posted, and the refusal
    /// was counted.
    Full,
}

/// Every mark, in the order first posted. Hashed state.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MarkTable {
    rows: Reserved<MarkRow>,
    /// Marks refused or displaced for room, counted and never hashed or saved.
    refused: u64,
}

impl MarkTable {
    /// The hash block's tag, after the targets' cable ends' 15.
    pub const HASH_TAG: u8 = 16;

    /// A table with room for `seats` seats' marks, never growing.
    #[must_use]
    pub fn with_room(seats: u32) -> MarkTable {
        MarkTable {
            rows: Reserved::with_capacity(crate::math::index::row(room_of(seats))),
            refused: 0,
        }
    }

    /// Room for `seats` seats' marks in all, as the world's one statement
    /// of its tables' rooms gives it at construction and at every restore.
    pub fn reserve_for(&mut self, seats: u32) {
        self.rows
            .reserve_total(crate::math::index::row(room_of(seats)));
    }

    /// Every mark, in the order first posted.
    #[must_use]
    pub fn rows(&self) -> &[MarkRow] {
        &self.rows
    }

    /// Whether no mark is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How many marks were refused or displaced for room since the world was
    /// built or restored. Never hashed.
    #[must_use]
    pub const fn refused(&self) -> u64 {
        self.refused
    }

    /// `seat`'s machine at `poster` marks the unit `unit` on beat `tick`.
    /// A mark the Stake already holds is only marked again: its first beat,
    /// from which it is read, never moves. `doubted` says whether a Stake is
    /// in doubt, for a seat at its room ([`MARKS_PER_SEAT`]).
    pub fn post(
        &mut self,
        seat: SeatId,
        unit: u32,
        poster: BeaconId,
        tick: u32,
        doubted: impl Fn(BeaconId) -> bool,
    ) -> Posted {
        if let Some(row) = self
            .rows
            .iter_mut()
            .find(|row| row.seat == seat.raw() && row.unit == unit && row.poster == poster)
        {
            row.seen = tick;
            return Posted::Again;
        }
        let held = self
            .rows
            .iter()
            .filter(|row| row.seat == seat.raw())
            .count();
        if u32::try_from(held)
            .ok()
            .is_none_or(|held| held >= MARKS_PER_SEAT)
        {
            self.refused = self.refused.saturating_add(1);
            // The rows stand in the order first posted, so the first found is
            // the oldest.
            let doubtful = |row: &MarkRow| row.seat == seat.raw() && doubted(row.poster);
            let displaced = if doubted(poster) {
                None
            } else {
                self.rows
                    .iter()
                    .position(|row| row.unit == unit && doubtful(row))
                    .or_else(|| self.rows.iter().position(doubtful))
            };
            let Some(displaced) = displaced else {
                return Posted::Full;
            };
            self.rows.remove(displaced);
        }
        self.rows.push(MarkRow {
            seat: seat.raw(),
            unit,
            poster,
            posted: tick,
            seen: tick,
        });
        Posted::New
    }

    /// Drop every mark that has lapsed by beat `tick` (its contact unmarked
    /// for `lasts` beats), whose contact `alive` no longer finds, or whose
    /// Stake `stands` no longer finds as its seat's, keeping the others'
    /// order.
    pub fn lapse(
        &mut self,
        tick: u32,
        lasts: u32,
        alive: impl Fn(u32) -> bool,
        stands: impl Fn(u8, BeaconId) -> bool,
    ) {
        self.rows.retain(|row| {
            // A beat past `u32` is past every match, so the mark stands.
            let fresh = row.seen.checked_add(lasts).is_none_or(|end| end > tick);
            fresh && alive(row.unit) && stands(row.seat, row.poster)
        });
    }

    /// Forget every mark: marks are the Push's own, as challenges are.
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// Write the hash block: nothing while no mark is held, otherwise the
    /// tag, the count and each mark's seat, unit, poster and two beats, in
    /// order.
    pub fn encode(&self, enc: &mut Enc) {
        if self.rows.is_empty() {
            return;
        }
        enc.u8(MarkTable::HASH_TAG);
        // E7: rule: the table's room, sixteen a seat, is far below `u32::MAX` rows
        enc.len(u32::try_from(self.rows.len()).unwrap_or(u32::MAX));
        for row in &*self.rows {
            enc.u8(row.seat);
            enc.u32(row.unit);
            enc.u32(row.poster.raw());
            enc.u32(row.posted);
            enc.u32(row.seen);
        }
    }

    /// Replace the rows with `rows`, as a restore reads them, keeping the
    /// table's room.
    pub fn restore(&mut self, rows: &[MarkRow]) {
        self.rows.clear();
        self.rows.extend_from_slice(rows);
        self.refused = 0;
    }
}

/// The table's room for `seats` seats.
const fn room_of(seats: u32) -> u32 {
    seats.saturating_mul(MARKS_PER_SEAT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stake_marks_a_contact_once_and_refreshes_it() {
        let mut table = MarkTable::with_room(2);
        let seat = SeatId::new(0);
        let a = BeaconId::new(1);
        let b = BeaconId::new(2);
        assert_eq!(table.post(seat, 7, b, 10, |_| false), Posted::New);
        assert_eq!(table.post(seat, 7, b, 12, |_| false), Posted::Again);
        assert_eq!(
            table.post(seat, 7, a, 12, |_| false),
            Posted::New,
            "another Stake's mark of the same contact is its own"
        );
        assert_eq!(table.rows().len(), 2);
        assert_eq!(
            table
                .rows()
                .first()
                .map(|row| (row.posted, row.seen, row.poster)),
            Some((10, 12, b))
        );
        assert_eq!(table.post(SeatId::new(1), 7, a, 12, |_| false), Posted::New);
    }

    #[test]
    fn a_full_seat_posts_nothing_and_counts_it() {
        let mut table = MarkTable::with_room(2);
        let seat = SeatId::new(0);
        for unit in 0..MARKS_PER_SEAT {
            assert_eq!(
                table.post(seat, unit, BeaconId::new(1), 1, |_| false),
                Posted::New
            );
        }
        assert_eq!(
            table.post(seat, MARKS_PER_SEAT, BeaconId::new(1), 1, |_| false),
            Posted::Full
        );
        assert_eq!(table.refused(), 1);
        assert_eq!(
            table.post(SeatId::new(1), 0, BeaconId::new(1), 1, |_| false),
            Posted::New,
            "one seat's room never fills another's"
        );
    }

    /// At a seat's room, a Stake not in doubt takes the place of the oldest
    /// mark by one in doubt; a Stake in doubt takes nobody's, and neither
    /// takes another seat's.
    #[test]
    fn a_doubtful_mark_gives_its_room_to_a_trusted_one() {
        let seat = SeatId::new(0);
        let (trusted, wary) = (BeaconId::new(1), BeaconId::new(2));
        let doubted = |stake| stake == wary;
        let mut table = MarkTable::with_room(2);
        assert_eq!(table.post(SeatId::new(1), 9, wary, 1, doubted), Posted::New);
        assert_eq!(table.post(seat, 0, trusted, 1, doubted), Posted::New);
        for unit in 1..MARKS_PER_SEAT {
            assert_eq!(table.post(seat, unit, wary, 1, doubted), Posted::New);
        }
        assert_eq!(table.post(seat, 99, wary, 2, doubted), Posted::Full);
        assert_eq!(table.refused(), 1);
        assert_eq!(table.post(seat, 5, trusted, 2, doubted), Posted::New);
        assert_eq!(table.post(seat, 98, trusted, 2, doubted), Posted::New);
        assert_eq!(table.refused(), 3, "each mark displaced is counted");
        let held: Vec<(u32, BeaconId)> = table
            .rows()
            .iter()
            .filter(|row| row.seat == seat.raw())
            .map(|row| (row.unit, row.poster))
            .collect();
        assert_eq!(held.len(), usize::try_from(MARKS_PER_SEAT).unwrap_or(0));
        assert_eq!(held.first(), Some(&(0, trusted)));
        assert!(
            !held.contains(&(5, wary)),
            "the doubtful mark of the same contact goes first"
        );
        assert_eq!(
            held.get(1),
            Some(&(2, wary)),
            "then the oldest, which was unit 1's"
        );
        assert!(held.ends_with(&[(5, trusted), (98, trusted)]), "{held:?}");
        assert!(
            table.rows().iter().any(|row| row.seat == 1),
            "the other seat's mark stands"
        );
    }

    #[test]
    fn a_mark_lapses_after_its_time_or_with_its_contact() {
        let mut table = MarkTable::with_room(1);
        let seat = SeatId::new(0);
        table.post(seat, 1, BeaconId::new(1), 10, |_| false);
        table.post(seat, 2, BeaconId::new(1), 10, |_| false);
        table.lapse(14, 5, |_| true, |_, _| true);
        assert_eq!(table.rows().len(), 2, "still within its time");
        table.lapse(14, 5, |unit| unit != 2, |_, _| true);
        assert_eq!(table.rows().len(), 1, "its contact gone");
        table.lapse(14, 5, |_| true, |_, _| false);
        assert!(table.rows().is_empty(), "its Stake gone");
        table.post(seat, 1, BeaconId::new(1), 10, |_| false);
        table.lapse(15, 5, |_| true, |_, _| true);
        assert!(table.rows().is_empty(), "unmarked for its whole time");
    }
}
