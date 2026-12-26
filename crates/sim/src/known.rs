// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a seat, or its commander in the field, knows of the features and the
//! buildings a playbook's descriptions read (M7's `sense1c-reads`;
//! `docs/design/targeting.md`, "What a read knows").
//!
//! [`Known`] is that knowledge laid flat for one read: which vents and seams it
//! holds to be open, and the columns it knows a building stands on that is not
//! its seat's own. The seat's own buildings are read from the tables and the
//! heights from the seat's ground ([`crate::targeting::Land`]), so a resolver
//! handed a [`Known`] answers nothing from what stands unseen.
//!
//! [`Heard`] is the part of it a match keeps: **which features each seat's
//! commander holds to be open**, one bit a feature. In a Push the commander
//! goes by what it last heard, not by what its seat has been told since: the
//! bits are its seat's as the Push opens and while it stands by a Stake that
//! speaks for the seat, a cut-off group's while it stands by one of those, and
//! what it sees itself at any time. Hashed, and in every snapshot.

use crate::encoding::Enc;
use crate::features::MAX_FEATURES;
use crate::reserved::Reserved;
use crate::tables::SeatId;

/// A set of features, one bit each by its index in the feature table.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Openness(u32);

/// One bit a feature: the feature table holds no more than a set has bits.
const _: () = assert!(MAX_FEATURES == 32);

impl Openness {
    /// The set of the bits of `raw`, the bit of the feature at index `i` being
    /// `1 << i`.
    #[must_use]
    pub const fn from_raw(raw: u32) -> Openness {
        Openness(raw)
    }

    /// The set as its bits.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// The bit of the feature at `index`, none past the most a table holds.
    fn bit(index: usize) -> u32 {
        u32::try_from(index)
            .ok()
            .and_then(|index| 1_u32.checked_shl(index))
            // E7: rule: a feature past the table's most is open to nobody
            .unwrap_or(0)
    }

    /// Whether the feature at `index` is held to be open.
    #[must_use]
    pub fn holds(self, index: usize) -> bool {
        self.0 & Openness::bit(index) != 0
    }

    /// Hold the feature at `index` to be open, or not.
    pub fn set(&mut self, index: usize, open: bool) {
        if open {
            self.0 |= Openness::bit(index);
        } else {
            self.0 &= !Openness::bit(index);
        }
    }

    /// Whether every feature it names is one of a table of `features`.
    #[must_use]
    pub fn fits(self, features: usize) -> bool {
        u32::try_from(features)
            .ok()
            .and_then(|count| self.0.checked_shr(count))
            .is_none_or(|past| past == 0)
    }
}

/// The features each seat's commander holds to be open ([`crate::known`]), a
/// row a seat of the match.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Heard {
    open: Reserved<u32>,
}

/// Why a snapshot's column of [`Heard`] is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeardRefused {
    /// It holds another number of rows than the match has seats.
    Rows {
        /// The rows it holds.
        rows: usize,
        /// The seats of the match.
        seats: usize,
    },
    /// A row names a feature the map has not got.
    NoSuchFeature {
        /// The seat whose row it is.
        seat: u8,
    },
}

impl Heard {
    /// The block's tag in the state hash, after the raids' second block's 48.
    pub const HASH_TAG: u8 = 49;

    /// Nothing heard, for a match of `seats` seats.
    #[must_use]
    pub fn new(seats: u32) -> Heard {
        let seats = crate::math::index::row(seats);
        let mut open = Reserved::with_capacity(seats);
        open.resize(seats, 0);
        Heard { open }
    }

    /// What `seat`'s commander holds to be open; nothing for a seat the match
    /// has not got.
    #[must_use]
    pub fn of(&self, seat: SeatId) -> Openness {
        // E7: rule: a seat with no row has heard of no feature
        Openness(self.open.get(usize::from(seat.raw())).copied().unwrap_or(0))
    }

    /// `seat`'s commander holds `open` to be open.
    pub(crate) fn hear(&mut self, seat: SeatId, open: Openness) {
        if let Some(row) = self.open.get_mut(usize::from(seat.raw())) {
            *row = open.raw();
        }
    }

    /// The rows, by seat, as a snapshot carries them.
    #[must_use]
    pub fn rows(&self) -> &[u32] {
        &self.open
    }

    /// Room for every seat's row, which a restored world's lacks.
    pub(crate) fn reserve_rows(&mut self, seats: usize) {
        self.open.reserve_total(seats);
    }

    /// Hash the rows under [`Heard::HASH_TAG`], by seat; nothing while no
    /// commander holds a feature to be open, as before the first Push.
    pub fn encode(&self, enc: &mut Enc) {
        if self.open.iter().all(|open| *open == 0) {
            return;
        }
        enc.u8(Heard::HASH_TAG);
        for open in &self.open {
            enc.u32(*open);
        }
    }

    /// Take a snapshot's `rows`, for a map of `features`.
    ///
    /// # Errors
    ///
    /// [`HeardRefused`], changing nothing.
    pub fn restore(&mut self, rows: &[u32], features: usize) -> Result<(), HeardRefused> {
        let seats = self.open.len();
        if rows.len() != seats {
            return Err(HeardRefused::Rows {
                rows: rows.len(),
                seats,
            });
        }
        for (seat, open) in (0_u8..).zip(rows) {
            if !Openness(*open).fits(features) {
                return Err(HeardRefused::NoSuchFeature { seat });
            }
        }
        self.open.clear();
        self.open.extend_from_slice(rows);
        Ok(())
    }
}

/// A building a holder knows of that is not its seat's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Building {
    /// The column it stands on.
    pub column: [i32; 2],
    /// Whether it is a Generator, which takes a vent.
    pub generator: bool,
}

/// What a seat, or its commander, knows ([`crate::known`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Known {
    /// Whose knowledge it is: that seat's own buildings are the tables' own.
    pub(crate) seat: SeatId,
    pub(crate) buildings: Reserved<Building>,
    pub(crate) open: Openness,
}

impl Known {
    /// Nothing known, with room for `buildings`.
    pub(crate) fn with_room(buildings: usize) -> Known {
        Known {
            seat: SeatId::NEUTRAL,
            buildings: Reserved::with_capacity(buildings),
            open: Openness::default(),
        }
    }

    /// Room for `buildings`, which a restored world's lacks.
    pub(crate) fn reserve_rows(&mut self, buildings: usize) {
        self.buildings.reserve_total(buildings);
    }

    /// The seat whose knowledge it is, or its commander's.
    #[must_use]
    pub const fn seat(&self) -> SeatId {
        self.seat
    }

    /// Whether the feature at `index` is held to be open.
    #[must_use]
    pub fn is_open(&self, index: usize) -> bool {
        self.open.holds(index)
    }

    /// The buildings known of that are not the seat's own.
    #[must_use]
    pub fn buildings(&self) -> &[Building] {
        &self.buildings
    }
}

#[cfg(test)]
mod tests {
    use super::{Heard, HeardRefused, Openness};
    use crate::tables::SeatId;

    #[test]
    fn a_bit_is_its_features_alone() {
        let mut open = Openness::default();
        for index in [0, 5, 31] {
            open.set(index, true);
            assert!(open.holds(index));
        }
        open.set(5, false);
        assert!(open.holds(0) && !open.holds(5) && open.holds(31));
        open.set(32, true);
        assert!(!open.holds(32), "no table holds a thirty-third feature");
        assert!(open.fits(32) && !open.fits(31));
        assert!(Openness::from_raw(0b111).fits(3) && !Openness::from_raw(0b1000).fits(3));
    }

    #[test]
    fn a_restore_refuses_rows_that_name_no_feature_or_no_seat() {
        let mut heard = Heard::new(2);
        heard.hear(SeatId::new(1), Openness::from_raw(0b10));
        let kept = heard.clone();
        assert_eq!(
            heard.restore(&[1], 4),
            Err(HeardRefused::Rows { rows: 1, seats: 2 })
        );
        assert_eq!(
            heard.restore(&[0, 0b1_0000], 4),
            Err(HeardRefused::NoSuchFeature { seat: 1 })
        );
        assert_eq!(heard, kept, "a refused restore changes nothing");
        assert_eq!(heard.restore(&[0b1000, 0], 4), Ok(()));
        assert!(heard.of(SeatId::new(0)).holds(3));
        assert_eq!(heard.of(SeatId::new(9)), Openness::default());
    }
}
