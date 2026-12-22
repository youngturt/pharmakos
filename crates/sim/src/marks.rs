// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Marks (S4's slice 3; `docs/design/holdfast.md`, sections 4, 6, 12 and 18):
//! what a machine at a Commissioned Stake posts about a contact, for every
//! Stake the seat's network joins to it.
//!
//! A mark is data, never an order. It names a contact (a unit, or from M7 a
//! structure or a Stake), a **place**, the machine and the Stake that marked
//! it and the beats it was first posted and last marked on. A seat holds one
//! mark of a contact for each Stake that marks it, so two networks of one seat
//! marking one contact each hold their own, and no machine's marking moves
//! another Stake's mark. It is read only from a later beat than its first
//! posting, so the order machines act in changes nothing; and it reaches a gun
//! while the network joins that gun's Stake to the Stake that posted it,
//! worked out at the last tick's end ([`crate::cable::Network::component`]).
//!
//! **The place is what the marking machine sees** (M7; `sensing.md`, section
//! 4.1). It moves with the contact while that machine's own eyes see it
//! ([`MarkTable::follow`]). Once they do not, it stays where the contact was
//! last seen: a mark never follows a contact its machine has lost, and never
//! says that the contact has fallen. A mortar shells the place; any other gun
//! fires only on a contact its own eyes see.
//!
//! **A mark lapses** ([`MarkTable::lapse`]) once its contact has gone unmarked
//! for the rules table's `structures.mark_ms`, once its Stake is gone, or, for
//! a structure or a Stake, as soon as the machine that marked it sees its
//! place empty (item 351 (6)). Every mark today came by buried cable: a mark
//! will carry the medium that brought it once radio exists (section 4).
//!
//! Hashed state and carried by the snapshot: a mark decides what a gun fires
//! on.

use crate::encoding::Enc;
use crate::events::ContactKind;
use crate::knowledge::AssetId;
use crate::math::fixed::Fx;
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

/// What a machine marks: the contact as its own eyes see it on this beat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Contact {
    /// The contact: a unit, a structure or a Stake.
    pub asset: AssetId,
    /// The contact's seat, never the marking one's.
    pub seat: SeatId,
    /// What the contact is.
    pub kind: ContactKind,
    /// Where it stands.
    pub at: [Fx; 3],
}

/// Who marks: the machine, and the Stake it is homed to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Marker {
    /// The machine: a structure gun, or a core's gun by its beacon.
    pub machine: AssetId,
    /// Its Stake, which posts the mark.
    pub stake: BeaconId,
}

/// One mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MarkRow {
    /// The seat whose network holds it.
    pub seat: u8,
    /// The contact, by its [`AssetId::raw`]. Its [`MarkRow::kind`] is of this
    /// id's own table.
    pub contact: u32,
    /// The contact's seat, kept because a contact out of sight may have
    /// fallen, and its table's row been freed, without the mark saying so.
    pub contact_seat: u8,
    /// What the contact is, kept for the same reason. How high it stands to
    /// be seen follows from it ([`ContactKind::target`]).
    pub kind: ContactKind,
    /// The Stake whose machine marked it.
    pub poster: BeaconId,
    /// The machine that marked it last, by its [`AssetId::raw`]: the one whose
    /// eyes move the place.
    pub marker: u32,
    /// The place: where the contact stood when the marking machine last saw
    /// it.
    pub at: [Fx; 3],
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

    /// `seat`'s machine `marker` marks `contact` on beat `tick`. A mark the
    /// Stake already holds is only marked again, now by this machine and at
    /// the place it sees: its first beat, from which it is read, never moves.
    /// `doubted` says whether a Stake is in doubt, for a seat at its room
    /// ([`MARKS_PER_SEAT`]).
    pub fn post(
        &mut self,
        seat: SeatId,
        contact: Contact,
        marker: Marker,
        tick: u32,
        doubted: impl Fn(BeaconId) -> bool,
    ) -> Posted {
        let poster = marker.stake;
        let asset = contact.asset.raw();
        if let Some(row) = self
            .rows
            .iter_mut()
            .find(|row| row.seat == seat.raw() && row.contact == asset && row.poster == poster)
        {
            row.marker = marker.machine.raw();
            row.at = contact.at;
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
                    .position(|row| row.contact == asset && doubtful(row))
                    .or_else(|| self.rows.iter().position(doubtful))
            };
            let Some(displaced) = displaced else {
                return Posted::Full;
            };
            self.rows.remove(displaced);
        }
        self.rows.push(MarkRow {
            seat: seat.raw(),
            contact: asset,
            contact_seat: contact.seat.raw(),
            kind: contact.kind,
            poster,
            marker: marker.machine.raw(),
            at: contact.at,
            posted: tick,
            seen: tick,
        });
        Posted::New
    }

    /// Move every mark's place to where `sees` says the machine that marked it
    /// sees its contact now. A mark it answers `None` for stays where its
    /// contact was last seen.
    pub fn follow(&mut self, sees: impl Fn(&MarkRow) -> Option<[Fx; 3]>) {
        for row in &mut *self.rows {
            if let Some(at) = sees(row) {
                row.at = at;
            }
        }
    }

    /// Drop every mark that has lapsed by beat `tick` (its contact unmarked
    /// for `lasts` beats), whose place `emptied` says its machine sees empty,
    /// or whose Stake `stands` no longer finds as its seat's, keeping the
    /// others' order. Nothing here asks whether the contact still lives.
    pub fn lapse(
        &mut self,
        tick: u32,
        lasts: u32,
        emptied: impl Fn(&MarkRow) -> bool,
        stands: impl Fn(u8, BeaconId) -> bool,
    ) {
        self.rows.retain(|row| {
            // A beat past `u32` is past every match, so the mark stands.
            let fresh = row.seen.checked_add(lasts).is_none_or(|end| end > tick);
            fresh && stands(row.seat, row.poster) && !emptied(row)
        });
    }

    /// Forget every mark: marks are the Push's own, as challenges are.
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// Write the hash block: nothing while no mark is held, otherwise the
    /// tag, the count and each mark's seat, contact with its seat and kind,
    /// poster, marking machine, place and two beats, in order. Whether the
    /// kind is a unit's, a structure's or a Stake's is the contact id's own
    /// tag.
    pub fn encode(&self, enc: &mut Enc) {
        if self.rows.is_empty() {
            return;
        }
        enc.u8(MarkTable::HASH_TAG);
        // E7: rule: the table's room, sixteen a seat, is far below `u32::MAX` rows
        enc.len(u32::try_from(self.rows.len()).unwrap_or(u32::MAX));
        for row in &*self.rows {
            enc.u8(row.seat);
            enc.u32(row.contact);
            enc.u8(row.contact_seat);
            enc.u8(row.kind.id());
            enc.u32(row.poster.raw());
            enc.u32(row.marker);
            for axis in row.at {
                enc.i32(axis.raw());
            }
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
    use crate::tables::{UnitId, UnitKind};

    /// A unit of seat 1's, `x` voxels east.
    fn contact(unit: u32, x: i16) -> Contact {
        let Ok(asset) = AssetId::of_unit(UnitId::new(unit)) else {
            panic!("a unit id");
        };
        Contact {
            asset,
            seat: SeatId::new(1),
            kind: ContactKind::Unit(UnitKind::Raider),
            at: [Fx::from_voxels(x), Fx::ZERO, Fx::ZERO],
        }
    }

    /// The core's gun of the Stake `stake`, as the machine that marks.
    fn marker(stake: BeaconId) -> Marker {
        let Ok(machine) = AssetId::of_beacon(stake) else {
            panic!("a beacon id");
        };
        Marker { machine, stake }
    }

    /// The core's gun of `stake` marks `unit`, standing at no distance, for
    /// `seat`.
    fn put(
        table: &mut MarkTable,
        seat: SeatId,
        unit: u32,
        stake: BeaconId,
        tick: u32,
        doubted: impl Fn(BeaconId) -> bool,
    ) -> Posted {
        table.post(seat, contact(unit, 0), marker(stake), tick, doubted)
    }

    fn post(table: &mut MarkTable, unit: u32, stake: u32, tick: u32) -> Posted {
        put(
            table,
            SeatId::new(0),
            unit,
            BeaconId::new(stake),
            tick,
            |_| false,
        )
    }

    #[test]
    fn a_stake_marks_a_contact_once_and_refreshes_it() {
        let mut table = MarkTable::with_room(2);
        let seat = SeatId::new(0);
        let a = BeaconId::new(1);
        let b = BeaconId::new(2);
        assert_eq!(put(&mut table, seat, 7, b, 10, |_| false), Posted::New);
        assert_eq!(put(&mut table, seat, 7, b, 12, |_| false), Posted::Again);
        assert_eq!(
            put(&mut table, seat, 7, a, 12, |_| false),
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
        assert_eq!(
            put(&mut table, SeatId::new(1), 7, a, 12, |_| false),
            Posted::New
        );
    }

    #[test]
    fn a_full_seat_posts_nothing_and_counts_it() {
        let mut table = MarkTable::with_room(2);
        let seat = SeatId::new(0);
        for unit in 0..MARKS_PER_SEAT {
            assert_eq!(
                put(&mut table, seat, unit, BeaconId::new(1), 1, |_| false),
                Posted::New
            );
        }
        assert_eq!(
            put(
                &mut table,
                seat,
                MARKS_PER_SEAT,
                BeaconId::new(1),
                1,
                |_| false
            ),
            Posted::Full
        );
        assert_eq!(table.refused(), 1);
        assert_eq!(
            put(&mut table, SeatId::new(1), 0, BeaconId::new(1), 1, |_| {
                false
            }),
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
        assert_eq!(
            put(&mut table, SeatId::new(1), 9, wary, 1, doubted),
            Posted::New
        );
        assert_eq!(put(&mut table, seat, 0, trusted, 1, doubted), Posted::New);
        for unit in 1..MARKS_PER_SEAT {
            assert_eq!(put(&mut table, seat, unit, wary, 1, doubted), Posted::New);
        }
        assert_eq!(put(&mut table, seat, 99, wary, 2, doubted), Posted::Full);
        assert_eq!(table.refused(), 1);
        assert_eq!(put(&mut table, seat, 5, trusted, 2, doubted), Posted::New);
        assert_eq!(put(&mut table, seat, 98, trusted, 2, doubted), Posted::New);
        assert_eq!(table.refused(), 3, "each mark displaced is counted");
        let held: Vec<(u32, BeaconId)> = table
            .rows()
            .iter()
            .filter(|row| row.seat == seat.raw())
            .map(|row| (row.contact, row.poster))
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
    fn a_mark_is_read_a_beat_after_it_is_posted_and_lapses_unseen() {
        let mut table = MarkTable::with_room(2);
        assert_eq!(post(&mut table, 7, 1, 10), Posted::New);
        assert_eq!(post(&mut table, 7, 1, 12), Posted::Again);
        assert_eq!(table.rows().first().map(|row| row.posted), Some(10));
        table.lapse(111, 100, |_| false, |_, _| true);
        assert!(!table.is_empty());
        table.lapse(112, 100, |_| false, |_, _| true);
        assert!(table.is_empty());
    }

    #[test]
    fn a_mark_moves_to_where_its_machine_sees_the_contact_and_no_further() {
        let mut table = MarkTable::with_room(2);
        assert_eq!(post(&mut table, 7, 1, 10), Posted::New);
        assert_eq!(post(&mut table, 8, 1, 10), Posted::New);
        let seen = contact(7, 5).at;
        table.follow(|row| (row.contact == 7).then_some(seen));
        let places: Vec<[Fx; 3]> = table.rows().iter().map(|row| row.at).collect();
        assert_eq!(places, [seen, contact(8, 0).at]);
        assert_eq!(table.rows().first().map(|row| row.seen), Some(10));
        // Marked again by another machine of its Stake, the mark is that
        // machine's, at the place it sees.
        let Ok(gun) = AssetId::of_structure(crate::tables::StructureId::new(3)) else {
            panic!("a structure id");
        };
        let second = Marker {
            machine: gun,
            ..marker(BeaconId::new(1))
        };
        assert_eq!(
            table.post(SeatId::new(0), contact(7, 9), second, 12, |_| false),
            Posted::Again
        );
        let row = table.rows().first();
        assert_eq!(
            row.map(|row| (row.marker, row.at, row.posted, row.seen)),
            Some((gun.raw(), contact(7, 9).at, 10, 12))
        );
    }

    #[test]
    fn a_mark_lapses_at_once_where_its_place_is_seen_empty_or_its_stake_is_gone() {
        let mut table = MarkTable::with_room(2);
        for (unit, stake) in [(7, 1), (8, 1), (9, 2)] {
            assert_eq!(post(&mut table, unit, stake, 10), Posted::New);
        }
        table.lapse(11, 100, |row| row.contact == 7, |_, stake| stake.raw() == 1);
        let left: Vec<u32> = table.rows().iter().map(|row| row.contact).collect();
        assert_eq!(left, [8]);
    }

    #[test]
    fn the_hash_block_reads_every_column_and_an_empty_table_writes_nothing() {
        let bytes = |rows: &[MarkRow]| {
            let mut table = MarkTable::with_room(2);
            table.restore(rows);
            let mut enc = Enc::default();
            table.encode(&mut enc);
            enc.body().to_vec()
        };
        assert!(bytes(&[]).is_empty());
        let mut table = MarkTable::with_room(2);
        assert_eq!(post(&mut table, 7, 1, 10), Posted::New);
        let Some(row) = table.rows().first().copied() else {
            panic!("a row");
        };
        let held = bytes(&[row]);
        let moved = [
            MarkRow { seat: 1, ..row },
            MarkRow { contact: 8, ..row },
            MarkRow {
                contact_seat: 2,
                ..row
            },
            MarkRow {
                kind: ContactKind::Unit(UnitKind::Scout),
                ..row
            },
            MarkRow {
                poster: BeaconId::new(2),
                ..row
            },
            MarkRow {
                marker: row.marker + 1,
                ..row
            },
            MarkRow {
                at: contact(7, 1).at,
                ..row
            },
            MarkRow { posted: 11, ..row },
            MarkRow { seen: 11, ..row },
        ];
        for other in moved {
            assert_ne!(bytes(&[other]), held, "{other:?}");
        }
    }
}
