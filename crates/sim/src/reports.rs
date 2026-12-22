// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! When each of a seat's units left, and its last report (M7's `sense1b2`;
//! `docs/design/sensing.md`, sections 3.2 and 7).
//!
//! A unit is **in touch** while it stands at a Stake of a group that speaks
//! for its seat: its looks go straight to the seat's picture, which is the
//! told rule's one test (`sight::speaks_for`). From the tick after
//! the last such one it is **out**, and what its seat may be shown of it is
//! its last report: where it stood when it left, or where it stood as the
//! Push opened, whichever is later, since the Lull before a Push tells a seat
//! all its own (item 351 (4)).
//!
//! The world keeps the table by itself: a pass at each tick's end
//! (`World::keep_reports`) writes every unit in touch, whose last report is
//! this tick, and leaves every other's as it was, so a unit out needs nothing
//! of the tick it left kept anywhere else. A seat's commander has no row: its
//! seat sees it wherever it stands (item 360 (4)).
//!
//! **A unit that falls out of touch keeps its row**, marked lost, until the
//! next Push opens, since its seat has not heard: a unit that dies tells
//! nothing (item 337 (2)). One that falls in touch is told, and its row goes.
//!
//! **A Stake that falls out of touch** is the same (item 362 (8)). A standing
//! Stake's last report is a column of the beacon table
//! ([`crate::tables::BeaconTable::reported_at`]), whose row goes once the
//! Stake's fall has settled, so the fallen one's is kept here
//! ([`FallenStakes`]) until the next Push opens. Whether its seat has heard is
//! the gateway's to say: the world keeps what it would be told until then.
//!
//! Both are hashed and saved whole.

use crate::encoding::Enc;
use crate::math::fixed::Fx;
use crate::reserved::Reserved;
use crate::tables::{BeaconId, UnitId};

/// One unit's last report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LastReport {
    /// The unit, as [`UnitId::raw`].
    pub unit: u32,
    /// Its seat.
    pub seat: u8,
    /// Its [`crate::tables::UnitKind::id`], kept because a lost unit's row in
    /// the unit table is freed and reused.
    pub kind: u8,
    /// The tick it left: the last tick it stood at a Stake of a group that
    /// speaks for its seat. This tick for a unit in touch; for a unit that
    /// never was, the tick it was first counted, made or fielded.
    pub left: u32,
    /// The tick of its last report: the tick it left, or the first tick of
    /// this Push if that is later.
    pub reported: u32,
    /// Where it stood on that tick.
    pub at: [Fx; 3],
    /// Whether it has fallen since, out of touch, which its seat has not
    /// heard. What a seat is shown never says so.
    pub lost: bool,
}

/// Why a lost unit's last report was not kept ([`LastReports::lose`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoseRefused {
    /// The seat holds as many lost units' rows as its room allows.
    NoRoom {
        /// The room.
        room: u32,
    },
}

/// Why [`LastReports::restore`] refused a set of rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LastReportsRefused {
    /// The rows are not strictly ascending by unit.
    Ragged,
    /// A row is of a seat the table keeps no room for.
    Unseated {
        /// The seat.
        seat: u8,
    },
    /// More living units' rows than the table's room of them.
    OverRoom {
        /// How many there are.
        rows: u32,
        /// The room.
        room: u32,
    },
    /// A seat holds more lost units' rows than its room of them.
    OverLostRoom {
        /// The seat.
        seat: u8,
        /// How many it holds.
        rows: u32,
        /// Its room.
        room: u32,
    },
}

/// Every unit's last report, in ascending unit id (see the module docs).
///
/// **Its room** is a row for every unit the match may hold at once, and for
/// each seat as many lost ones as its share of the unit table, since a seat
/// that loses a unit may field another before the Push ends. A seat past its
/// room of lost units keeps the ones it has, and the newest is refused
/// ([`LoseRefused::NoRoom`]) and counted by the world, so one seat's losses
/// never take another's rows.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LastReports {
    /// How many seats the table keeps room for: seat ids below this.
    seats: u32,
    /// How many living units' rows it holds at most, every seat's together.
    living: u32,
    /// How many lost units' rows each seat holds at most.
    lost: u32,
    rows: Reserved<LastReport>,
}

impl LastReports {
    /// The table's tag in the state hash, after the unconfirmed looks' 25 to
    /// 27 ([`crate::picture::Blocks::UNIT_WORD_HASH_TAG`]).
    pub const HASH_TAG: u8 = 28;

    /// An empty table for `seats` seats, with room for `living` living units
    /// in all and `lost` lost ones a seat.
    #[must_use]
    pub fn with_room(seats: u32, living: u32, lost: u32) -> LastReports {
        let mut table = LastReports {
            seats,
            living,
            lost,
            rows: Reserved::default(),
        };
        table.reserve_rows();
        table
    }

    /// The table's whole room, reserved whatever it holds now: what the
    /// world's one statement of its tables' rooms calls at construction and
    /// at a restore.
    pub fn reserve_rows(&mut self) {
        let room = self
            .living
            .saturating_add(self.seats.saturating_mul(self.lost));
        self.rows.reserve_total(crate::math::index::row(room));
    }

    /// Every row, in ascending unit id.
    #[must_use]
    pub fn rows(&self) -> &[LastReport] {
        &self.rows
    }

    /// `unit`'s last report; `None` for a unit the table holds no row for, a
    /// seat's commander among them.
    #[must_use]
    pub fn of(&self, unit: UnitId) -> Option<&LastReport> {
        let at = self.seek(unit.raw()).ok()?;
        self.rows.get(at)
    }

    /// How many lost units' rows each seat holds at most.
    #[must_use]
    pub const fn lost_room(&self) -> u32 {
        self.lost
    }

    /// Where `unit`'s row is, or where it would be inserted.
    fn seek(&self, unit: u32) -> Result<usize, usize> {
        self.rows.binary_search_by_key(&unit, |row| row.unit)
    }

    /// How many of `rows` answer `held`.
    fn count(rows: &[LastReport], held: impl Fn(&LastReport) -> bool) -> u32 {
        let held = rows.iter().filter(|row| held(row)).count();
        // E7: cannot miss: a count of rows of a table whose room is a `u32`
        u32::try_from(held).unwrap_or(u32::MAX)
    }

    /// Unit `report.unit` reported: its row is written, or added.
    pub(crate) fn write(&mut self, report: LastReport) {
        match self.seek(report.unit) {
            Ok(at) => {
                if let Some(row) = self.rows.get_mut(at) {
                    *row = report;
                }
            }
            Err(at) => self.rows.insert(at, report),
        }
    }

    /// Unit `unit` fell out of touch: its row is kept, marked lost.
    ///
    /// # Errors
    ///
    /// [`LoseRefused::NoRoom`] when its seat's room of lost units is full, and
    /// the row goes.
    pub(crate) fn lose(&mut self, unit: u32) -> Result<(), LoseRefused> {
        let Ok(at) = self.seek(unit) else {
            return Ok(());
        };
        let Some(row) = self.rows.get(at).copied() else {
            return Ok(());
        };
        let held = Self::count(&self.rows, |held| held.lost && held.seat == row.seat);
        if held >= self.lost {
            self.rows.remove(at);
            return Err(LoseRefused::NoRoom { room: self.lost });
        }
        if let Some(row) = self.rows.get_mut(at) {
            row.lost = true;
        }
        Ok(())
    }

    /// Keep only the rows `keep` answers `true` for.
    pub(crate) fn retain(&mut self, keep: impl FnMut(&LastReport) -> bool) {
        self.rows.retain(keep);
    }

    /// The hash block (item 136's block rule): nothing while the table is
    /// empty, and otherwise the tag, the count and every row.
    pub fn encode(&self, enc: &mut Enc) {
        if self.rows.is_empty() {
            return;
        }
        enc.u8(Self::HASH_TAG);
        // E7: cannot miss: a count of rows of a table whose room is a `u32`
        enc.len(u32::try_from(self.rows.len()).unwrap_or(u32::MAX));
        for row in &self.rows {
            enc.u32(row.unit);
            enc.u8(row.seat);
            enc.u8(row.kind);
            enc.u32(row.left);
            enc.u32(row.reported);
            for axis in row.at {
                enc.i32(axis.raw());
            }
            enc.bool(row.lost);
        }
    }

    /// Replace every row from a snapshot's, keeping the table's room.
    ///
    /// # Errors
    ///
    /// [`LastReportsRefused`], and the table is as it was.
    pub fn restore(&mut self, rows: Vec<LastReport>) -> Result<(), LastReportsRefused> {
        if rows
            .iter()
            .zip(rows.iter().skip(1))
            .any(|(row, next)| row.unit >= next.unit)
        {
            return Err(LastReportsRefused::Ragged);
        }
        if let Some(row) = rows.iter().find(|row| u32::from(row.seat) >= self.seats) {
            return Err(LastReportsRefused::Unseated { seat: row.seat });
        }
        let living = Self::count(&rows, |row| !row.lost);
        if living > self.living {
            return Err(LastReportsRefused::OverRoom {
                rows: living,
                room: self.living,
            });
        }
        for seat in (0..=u8::MAX).take(crate::math::index::row(self.seats)) {
            let held = Self::count(&rows, |row| row.lost && row.seat == seat);
            if held > self.lost {
                return Err(LastReportsRefused::OverLostRoom {
                    seat,
                    rows: held,
                    room: self.lost,
                });
            }
        }
        self.rows = rows.into();
        self.reserve_rows();
        Ok(())
    }
}

/// The last report of one Stake that fell out of touch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FallenStake {
    /// The Stake, as [`crate::tables::BeaconId::raw`].
    pub beacon: u32,
    /// Its seat.
    pub seat: u8,
    /// The tick of its last report, before the one it fell on.
    pub reported: u32,
    /// Where it stood, from its raising to its fall.
    pub at: [Fx; 3],
}

/// A seat holds as many fallen Stakes' last reports as its room allows, and
/// the newest was not kept ([`FallenStakes::keep`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FallenRefused {
    /// The room.
    pub room: u32,
}

/// Why [`FallenStakes::restore`] refused a set of rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FallenStakesRefused {
    /// The rows are not strictly ascending by Stake.
    Ragged,
    /// A row is of a seat the table keeps no room for.
    Unseated {
        /// The seat.
        seat: u8,
    },
    /// A seat holds more rows than its room.
    OverRoom {
        /// The seat.
        seat: u8,
        /// How many it holds.
        rows: u32,
        /// Its room.
        room: u32,
    },
}

/// The last report of every Stake that fell out of touch since the Push
/// opened, in ascending id (see the module docs).
///
/// **Its room** is, for each seat, as many as its share of the beacon table: a
/// seat may raise and lose more than that in one Push, and one past its room
/// keeps the reports it has, the newest refused ([`FallenRefused`]) and counted
/// by the world, so one seat's losses never take another's rows. A Stake whose
/// report was refused has none, as one that falls in touch.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FallenStakes {
    /// How many seats the table keeps room for: seat ids below this.
    seats: u32,
    /// How many rows each seat holds at most.
    per_seat: u32,
    rows: Reserved<FallenStake>,
}

impl FallenStakes {
    /// The table's tag in the state hash, after the marks' and the picture's
    /// 29 to 32.
    pub const HASH_TAG: u8 = 33;

    /// An empty table for `seats` seats, with room for `per_seat` rows a seat.
    #[must_use]
    pub fn with_room(seats: u32, per_seat: u32) -> FallenStakes {
        let mut table = FallenStakes {
            seats,
            per_seat,
            rows: Reserved::default(),
        };
        table.reserve_rows();
        table
    }

    /// The table's whole room, reserved whatever it holds now: what the
    /// world's one statement of its tables' rooms calls at construction and
    /// at a restore.
    pub fn reserve_rows(&mut self) {
        self.rows.reserve_total(crate::math::index::row(
            self.seats.saturating_mul(self.per_seat),
        ));
    }

    /// Every row, in ascending id.
    #[must_use]
    pub fn rows(&self) -> &[FallenStake] {
        &self.rows
    }

    /// How many rows each seat holds at most.
    #[must_use]
    pub const fn per_seat(&self) -> u32 {
        self.per_seat
    }

    /// The last report of `beacon`, which fell out of touch; `None` for one
    /// that stands, one that fell in touch, and one whose report was refused.
    #[must_use]
    pub fn of(&self, beacon: BeaconId) -> Option<&FallenStake> {
        let at = self
            .rows
            .binary_search_by_key(&beacon.raw(), |row| row.beacon)
            .ok()?;
        self.rows.get(at)
    }

    /// How many of `rows` are `seat`'s.
    fn count(rows: &[FallenStake], seat: u8) -> u32 {
        let held = rows.iter().filter(|row| row.seat == seat).count();
        // E7: cannot miss: a count of rows of a table whose room is a `u32`
        u32::try_from(held).unwrap_or(u32::MAX)
    }

    /// Keep `fallen`'s last report. An id is issued once, so a Stake falls
    /// once, and a row already kept stays as it was.
    ///
    /// # Errors
    ///
    /// [`FallenRefused`] when its seat's room is full, and nothing is kept.
    pub(crate) fn keep(&mut self, fallen: FallenStake) -> Result<(), FallenRefused> {
        let Err(at) = self
            .rows
            .binary_search_by_key(&fallen.beacon, |row| row.beacon)
        else {
            return Ok(());
        };
        if Self::count(&self.rows, fallen.seat) >= self.per_seat {
            return Err(FallenRefused {
                room: self.per_seat,
            });
        }
        self.rows.insert(at, fallen);
        Ok(())
    }

    /// Keep only the rows `keep` answers `true` for.
    pub(crate) fn retain(&mut self, keep: impl FnMut(&FallenStake) -> bool) {
        self.rows.retain(keep);
    }

    /// The hash block (item 136's block rule): nothing while the table is
    /// empty, and otherwise the tag, the count and every row.
    pub fn encode(&self, enc: &mut Enc) {
        if self.rows.is_empty() {
            return;
        }
        enc.u8(Self::HASH_TAG);
        // E7: cannot miss: a count of rows of a table whose room is a `u32`
        enc.len(u32::try_from(self.rows.len()).unwrap_or(u32::MAX));
        for row in &self.rows {
            enc.u32(row.beacon);
            enc.u8(row.seat);
            enc.u32(row.reported);
            for axis in row.at {
                enc.i32(axis.raw());
            }
        }
    }

    /// Replace every row from a snapshot's, keeping the table's room.
    ///
    /// # Errors
    ///
    /// [`FallenStakesRefused`], and the table is as it was.
    pub fn restore(&mut self, rows: Vec<FallenStake>) -> Result<(), FallenStakesRefused> {
        if rows
            .iter()
            .zip(rows.iter().skip(1))
            .any(|(row, next)| row.beacon >= next.beacon)
        {
            return Err(FallenStakesRefused::Ragged);
        }
        if let Some(row) = rows.iter().find(|row| u32::from(row.seat) >= self.seats) {
            return Err(FallenStakesRefused::Unseated { seat: row.seat });
        }
        for seat in (0..=u8::MAX).take(crate::math::index::row(self.seats)) {
            let held = Self::count(&rows, seat);
            if held > self.per_seat {
                return Err(FallenStakesRefused::OverRoom {
                    seat,
                    rows: held,
                    room: self.per_seat,
                });
            }
        }
        self.rows = rows.into();
        self.reserve_rows();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(unit: u32, seat: u8) -> LastReport {
        LastReport {
            unit,
            seat,
            kind: 2,
            left: 5,
            reported: 9,
            at: [Fx::ZERO; 3],
            lost: false,
        }
    }

    fn fallen(beacon: u32, seat: u8) -> FallenStake {
        FallenStake {
            beacon,
            seat,
            reported: 9,
            at: [Fx::ZERO; 3],
        }
    }

    #[test]
    fn a_seats_fallen_stakes_past_its_room_are_refused_and_take_nobody_elses() {
        let mut table = FallenStakes::with_room(2, 2);
        for beacon in [7, 2] {
            assert_eq!(table.keep(fallen(beacon, 0)), Ok(()));
        }
        assert_eq!(table.keep(fallen(7, 0)), Ok(()), "kept already");
        assert_eq!(table.keep(fallen(5, 0)), Err(FallenRefused { room: 2 }));
        assert_eq!(table.of(BeaconId::new(5)), None, "the refused row goes");
        assert_eq!(table.keep(fallen(3, 1)), Ok(()), "the other seat's room");
        let ids: Vec<u32> = table.rows().iter().map(|row| row.beacon).collect();
        assert_eq!(ids, [2, 3, 7]);
        assert_eq!(table.of(BeaconId::new(3)), Some(&fallen(3, 1)));
    }

    #[test]
    fn a_restore_refuses_fallen_stakes_no_table_holds() {
        let mut table = FallenStakes::with_room(2, 2);
        assert_eq!(table.keep(fallen(1, 1)), Ok(()));
        let held = table.clone();
        assert_eq!(
            table.restore(vec![fallen(4, 0), fallen(4, 0)]),
            Err(FallenStakesRefused::Ragged)
        );
        assert_eq!(
            table.restore(vec![fallen(4, 2)]),
            Err(FallenStakesRefused::Unseated { seat: 2 })
        );
        assert_eq!(
            table.restore((1..=3).map(|beacon| fallen(beacon, 1)).collect()),
            Err(FallenStakesRefused::OverRoom {
                seat: 1,
                rows: 3,
                room: 2
            })
        );
        assert_eq!(table, held, "a refused restore changes nothing");
        assert_eq!(table.restore(vec![fallen(4, 0), fallen(6, 1)]), Ok(()));
        assert_eq!(table.rows().len(), 2);
    }

    #[test]
    fn rows_stay_in_unit_order_and_a_unit_has_one() {
        let mut table = LastReports::with_room(2, 8, 4);
        for unit in [7, 2, 5, 2] {
            table.write(report(unit, 0));
        }
        let units: Vec<u32> = table.rows().iter().map(|row| row.unit).collect();
        assert_eq!(units, [2, 5, 7]);
    }

    #[test]
    fn a_seats_losses_past_its_room_are_refused_and_take_nobody_elses() {
        let mut table = LastReports::with_room(2, 4, 2);
        for unit in 0..2 {
            table.write(report(unit, 0));
            assert_eq!(table.lose(unit), Ok(()));
        }
        table.write(report(8, 0));
        table.write(report(9, 1));
        assert_eq!(table.lose(8), Err(LoseRefused::NoRoom { room: 2 }));
        assert_eq!(table.of(UnitId::new(8)), None, "the refused row goes");
        assert_eq!(table.lose(9), Ok(()), "the other seat has its own room");
        assert_eq!(table.rows().len(), 3);
    }

    #[test]
    fn a_restore_refuses_rows_no_table_holds() {
        let mut table = LastReports::with_room(2, 4, 2);
        table.write(report(1, 1));
        let held = table.clone();
        assert_eq!(
            table.restore(vec![report(4, 0), report(4, 0)]),
            Err(LastReportsRefused::Ragged)
        );
        assert_eq!(
            table.restore(vec![report(4, 2)]),
            Err(LastReportsRefused::Unseated { seat: 2 })
        );
        assert_eq!(
            table.restore((1..=5).map(|unit| report(unit, 0)).collect()),
            Err(LastReportsRefused::OverRoom { rows: 5, room: 4 })
        );
        assert_eq!(
            table.restore(
                (1..=3)
                    .map(|unit| LastReport {
                        lost: true,
                        ..report(unit, 1)
                    })
                    .collect()
            ),
            Err(LastReportsRefused::OverLostRoom {
                seat: 1,
                rows: 3,
                room: 2
            })
        );
        assert_eq!(table, held, "a refused restore changes nothing");
        assert_eq!(
            table.restore(vec![report(4, 0), report(6, 1)]),
            Ok(()),
            "and one a run could write is taken"
        );
    }
}
