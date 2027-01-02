// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's licences (spec section 8; S3's plan, E2 and decision 6; S3's
//! `lic`).
//!
//! "Capabilities are Ledger licences, earned by meeting its conditions; the
//! conditions are checked at the settlement and announced in the recap." S3
//! built the general mechanism with one entry, the Resonance Spire
//! (decisions-log item 153 (3)); a later one is a new value of
//! `gp.v1.Licence` and a new trigger beside [`settle`]'s, as the Sensor Spire's
//! is (M7).
//!
//! # The table
//!
//! A sparse table of `(seat, licence, round_awarded)` rows, ascending by seat
//! then licence ([`LicenceTable`]). A licence is permanent once awarded (spec
//! section 8), so a row is only ever added at a settlement and removed when its
//! seat is eliminated ("An eliminated seat's licences are voided"). The row
//! stores the licence's `gp.v1.Licence` wire value, the one enum the sim, the
//! verifier and the gateway's wire share, so no layer spells a licence as a
//! string.
//!
//! **Hashed state** (AGENTS.md section 4.8): a block after the Attack block
//! that writes nothing while the table holds no row (item 136's block rule),
//! so a chain whose seats earn nothing does not move for the table; carried in
//! the snapshot from version 15 ([`crate::snapshot::SNAPSHOT_VERSION`]).
//!
//! # The Resonance Spire's trigger
//!
//! Decision 6's reading of "Running Generators on 2 vents at a settlement":
//! the licence is earned when, at the settlement, `licences.resonance_vents`
//! of the seat's finished, powered Generators stand on as many **different**
//! vents. "Finished and powered" is exactly what the power phase counts as a
//! tap ([`crate::power::tapped_vents`]), so a Generator still going up, one
//! homed to a dark beacon and a second Generator on a vent already tapped each
//! count for nothing here, as they supply nothing there.
//!
//! # The Sensor Spire's trigger
//!
//! The licence is earned by losing a Stake or a licensed building to an enemy
//! unit that no word of came in time ([`crate::warning`]; M7's
//! `sense1d-pulse`). The loss is noted as it happens, and the settlement awards
//! the licence for it once, however many there were, and names the loss.
//!
//! # The Radio Mast's trigger
//!
//! The licence is earned when, at the settlement, `licences.radio_mast_beacons` of
//! the seat's Stakes stand, its core among them (spec section 8; M8's `voice2a`).
//! A dark Stake stands. The building it lets a seat queue is M8's `mast0`.
//!
//! # The check
//!
//! The check runs once per settlement, after the Ledger's income, in seat
//! order ([`crate::world::World`]'s segment close), for every seat still in
//! the match, and awards each licence a seat does not yet hold.

use crate::knowledge::AssetId;
use crate::reserved::Reserved;
use pharmakos_proto::gp::v1::Licence;

use crate::tables::SeatId;

/// Every licence a seat can hold in this build, in ascending wire value: the
/// Resonance Spire's (S3, decisions-log item 153 (3)), awarded by [`settle`];
/// every step of the study lines (M5's `study0`, decisions-log item 324),
/// granted by the study's pass at the same settlement; and the Sensor Spire's
/// (M7) and the Radio Mast's (M8), both awarded by [`settle`]. The table's room is one row per seat per entry,
/// so a licence a seat can hold and this list leaves out would fill the table
/// past its room and refuse the save that holds it.
pub const AWARDED: [Licence; 9] = [
    Licence::ResonanceSpire,
    Licence::Arming,
    Licence::ClearLine,
    Licence::ClearBlast,
    Licence::TargetChoice,
    Licence::KinTag,
    Licence::KinNetwork,
    Licence::SensorSpire,
    Licence::RadioMast,
];

/// The wire value of `licence` as the table stores it, or `None` for the
/// unspecified zero and any value past a byte.
#[must_use]
pub fn id_of(licence: Licence) -> Option<u8> {
    if licence == Licence::Unspecified {
        return None;
    }
    u8::try_from(i32::from(licence)).ok()
}

/// The licence a stored value names, or `None` for zero or a value this build
/// does not define.
#[must_use]
pub fn licence_of(id: u8) -> Option<Licence> {
    Licence::try_from(i32::from(id))
        .ok()
        .filter(|licence| *licence != Licence::Unspecified)
}

/// One row of the [`LicenceTable`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LicenceRow {
    /// The seat holding it.
    pub seat: u8,
    /// The licence's `gp.v1.Licence` wire value, never zero.
    pub licence: u8,
    /// The round whose settlement awarded it, from 1.
    pub round: u32,
}

/// Why a restored licence table was refused ([`LicenceTable::restore`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LicenceRowError {
    /// The rows are not strictly ascending by seat then licence: a seat holds
    /// a licence twice, or the order is not the one every writer keeps.
    Order,
    /// A row names a licence this build does not define, or the zero.
    UnknownLicence,
    /// A row names round zero: a licence is awarded at a round's settlement.
    RoundZero,
    /// The rows would not fit the room the world reserved for them.
    Room,
}

/// Every seat's licences, ascending by seat then licence (S3's plan, E2).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LicenceTable {
    rows: Reserved<LicenceRow>,
}

impl LicenceTable {
    /// The table's tag in the state hash, after the Attack block's 5 (E2,
    /// item 136's block rule).
    pub const HASH_TAG: u8 = 6;

    /// An empty table with room for every licence of `seats` seats, so an
    /// award at a settlement allocates nothing inside the tick
    /// (`tests/allocations.rs`).
    #[must_use]
    pub fn with_room(seats: u32) -> LicenceTable {
        LicenceTable {
            rows: Reserved::with_capacity(room_for(seats)),
        }
    }

    /// The rows, ascending by seat then licence.
    #[must_use]
    pub fn rows(&self) -> &[LicenceRow] {
        &self.rows
    }

    /// Whether no seat holds a licence.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Whether `seat` holds `licence`.
    #[must_use]
    pub fn holds(&self, seat: SeatId, licence: Licence) -> bool {
        id_of(licence).is_some_and(|id| self.position(seat.raw(), id).is_ok())
    }

    /// Every licence `seat` holds, ascending.
    pub fn held_by(&self, seat: SeatId) -> impl Iterator<Item = Licence> + '_ {
        self.rows
            .iter()
            .filter(move |row| row.seat == seat.raw())
            .filter_map(|row| licence_of(row.licence))
    }

    /// Award `licence` to `seat` at `round`: `true` when the row is new,
    /// `false` when the seat already held it (a licence is permanent and is
    /// never re-awarded) or `licence` is the unspecified zero.
    pub fn award(&mut self, seat: SeatId, licence: Licence, round: u32) -> bool {
        let Some(id) = id_of(licence) else {
            return false;
        };
        match self.position(seat.raw(), id) {
            Ok(_) => false,
            Err(at) => {
                self.rows.insert(
                    at,
                    LicenceRow {
                        seat: seat.raw(),
                        licence: id,
                        round,
                    },
                );
                true
            }
        }
    }

    /// Void every licence `seat` holds (spec section 8: "An eliminated seat's
    /// licences are voided"), writing each voided licence's wire value into
    /// `out` in ascending order. `out` is the caller's, cleared first, so the
    /// tick allocates nothing.
    pub fn void_seat(&mut self, seat: SeatId, out: &mut Vec<u8>) {
        out.clear();
        for row in &self.rows {
            if row.seat == seat.raw() {
                out.push(row.licence);
            }
        }
        self.rows.retain(|row| row.seat != seat.raw());
    }

    /// Make room for every licence of `seats` seats.
    pub fn reserve_for(&mut self, seats: u32) {
        let room = room_for(seats);
        self.rows.reserve(room.saturating_sub(self.rows.len()));
    }

    /// Replace the table from a restored snapshot, checked before anything is
    /// written: strictly ascending by seat then licence, every licence one
    /// this build defines, every round from 1, and no more rows than `seats`
    /// seats can hold. The caller checks each seat byte against its own seat
    /// table.
    ///
    /// # Errors
    ///
    /// [`LicenceRowError`] naming the first check that fails; the table is
    /// left as it was.
    pub fn restore(&mut self, rows: Vec<LicenceRow>, seats: u32) -> Result<(), LicenceRowError> {
        if rows.iter().any(|row| licence_of(row.licence).is_none()) {
            return Err(LicenceRowError::UnknownLicence);
        }
        if rows.iter().any(|row| row.round == 0) {
            return Err(LicenceRowError::RoundZero);
        }
        if !rows
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if (a.seat, a.licence) < (b.seat, b.licence)))
        {
            return Err(LicenceRowError::Order);
        }
        if rows.len() > room_for(seats) {
            return Err(LicenceRowError::Room);
        }
        let mut rows = rows;
        rows.reserve(room_for(seats).saturating_sub(rows.len()));
        self.rows = rows.into();
        Ok(())
    }

    fn position(&self, seat: u8, licence: u8) -> Result<usize, usize> {
        // item 62: the key is `(seat, licence)`, which a seat holds once, so it
        // is unique and the order total.
        self.rows
            .binary_search_by(|row| (row.seat, row.licence).cmp(&(seat, licence)))
    }
}

/// The Ledger's licence check at a settlement (S3's plan, E2): for every seat
/// still in the match, in seat order, award the Resonance Spire's licence,
/// the Sensor Spire's and then the Radio Mast's, each if its trigger holds and the
/// seat does not yet hold it, with one `licence_awarded` event per award (`seat` the seat, `value`
/// the licence's wire value, `subject` the loss that earned the Sensor Spire's).
///
/// Called inside the tick that opens the recap, after the Ledger's income
/// ([`crate::world::World`]'s settlement), so the award is in that tick's
/// hash and in the frozen snapshot the next Lull plans against, exactly as the
/// income is.
pub(crate) fn settle(world: &mut crate::world::World) {
    let vents = world.rules().resonance_vents();
    let stakes = world.rules().radio_mast_beacons();
    let seats = crate::math::index::row(world.seats().len());
    let mut index: usize = 0;
    while index < seats {
        if world.is_in_match(index)
            && let Some(raw) = world.seats().seats().get(index).copied()
        {
            let seat = SeatId::new(raw);
            if crate::power::tapped_vents(world, seat) >= vents.get() {
                award_and_tell(world, seat, Licence::ResonanceSpire, None);
            }
            if let Some(lost) = world.warnings_mut().take_unwarned(seat) {
                award_and_tell(world, seat, Licence::SensorSpire, Some(lost));
            }
            if standing_stakes(world, seat) >= crate::math::index::row(stakes.get()) {
                award_and_tell(world, seat, Licence::RadioMast, None);
            }
        }
        index = index.saturating_add(1);
    }
}

/// How many of `seat`'s Stakes stand.
fn standing_stakes(world: &crate::world::World, seat: SeatId) -> usize {
    let beacons = world.beacons();
    let owners = beacons.seats().iter().enumerate();
    owners
        .filter(|(row, owner)| **owner == seat.raw() && beacons.stands(*row))
        .count()
}

/// Award `licence` to `seat` at this round's settlement and tell it, naming the
/// loss that earned it where one did, unless the seat holds it.
fn award_and_tell(
    world: &mut crate::world::World,
    seat: SeatId,
    licence: Licence,
    lost: Option<AssetId>,
) {
    let tick = world.tick();
    let round = world.match_state().round();
    if world.licences_mut().award(seat, licence, round)
        && let Some(id) = id_of(licence)
    {
        let line = crate::events::Emission::of(crate::events::EventKind::LicenceAwarded)
            .seat(seat)
            .value(i64::from(id));
        world.emit(
            tick,
            match lost {
                Some(lost) => line.subject(lost),
                None => line,
            },
        );
    }
}

/// The most rows `seats` seats can hold: one per seat per licence this build
/// awards.
fn room_for(seats: u32) -> usize {
    crate::math::index::row(seats).saturating_mul(AWARDED.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_award_is_permanent_and_never_repeated() {
        let mut table = LicenceTable::with_room(3);
        assert!(table.is_empty());
        assert!(table.award(SeatId::new(1), Licence::ResonanceSpire, 2));
        assert!(!table.award(SeatId::new(1), Licence::ResonanceSpire, 3));
        assert!(!table.award(SeatId::new(0), Licence::Unspecified, 3));
        assert!(table.award(SeatId::new(0), Licence::ResonanceSpire, 3));
        assert_eq!(
            table.rows(),
            &[
                LicenceRow {
                    seat: 0,
                    licence: 1,
                    round: 3
                },
                LicenceRow {
                    seat: 1,
                    licence: 1,
                    round: 2
                },
            ],
            "ascending by seat, the first award's round kept"
        );
        assert!(table.holds(SeatId::new(1), Licence::ResonanceSpire));
        assert!(!table.holds(SeatId::new(2), Licence::ResonanceSpire));
    }

    #[test]
    fn voiding_a_seat_removes_only_its_rows() {
        let mut table = LicenceTable::with_room(3);
        table.award(SeatId::new(0), Licence::ResonanceSpire, 2);
        table.award(SeatId::new(2), Licence::ResonanceSpire, 2);
        let mut voided = Vec::with_capacity(1);
        table.void_seat(SeatId::new(2), &mut voided);
        assert_eq!(voided, vec![1]);
        assert!(!table.holds(SeatId::new(2), Licence::ResonanceSpire));
        assert!(table.holds(SeatId::new(0), Licence::ResonanceSpire));
        table.void_seat(SeatId::new(1), &mut voided);
        assert!(voided.is_empty(), "a seat with no licence voids nothing");
    }

    #[test]
    fn a_restore_refuses_rows_no_writer_makes() {
        let row = |seat, licence, round| LicenceRow {
            seat,
            licence,
            round,
        };
        let mut table = LicenceTable::default();
        assert_eq!(
            table.restore(vec![row(1, 1, 2), row(0, 1, 2)], 2),
            Err(LicenceRowError::Order)
        );
        assert_eq!(
            table.restore(vec![row(0, 1, 2), row(0, 1, 3)], 2),
            Err(LicenceRowError::Order),
            "a seat holds a licence once"
        );
        assert_eq!(
            table.restore(vec![row(0, 0, 2)], 2),
            Err(LicenceRowError::UnknownLicence)
        );
        assert_eq!(
            table.restore(vec![row(0, 200, 2)], 2),
            Err(LicenceRowError::UnknownLicence)
        );
        assert_eq!(
            table.restore(vec![row(0, 1, 0)], 2),
            Err(LicenceRowError::RoundZero)
        );
        // One seat's room is every licence the Ledger awards; a row past it
        // (here another seat's, one more than a single seat can hold) is
        // refused.
        let over: Vec<LicenceRow> = AWARDED
            .iter()
            .map(|licence| {
                let id = u8::try_from(i32::from(*licence))
                    .unwrap_or_else(|error| panic!("a licence id: {error}"));
                row(0, id, 1)
            })
            .chain(std::iter::once(row(1, 1, 1)))
            .collect();
        assert_eq!(table.restore(over, 1), Err(LicenceRowError::Room));
        assert!(table.is_empty(), "a refused restore writes nothing");
        assert_eq!(table.restore(vec![row(0, 1, 1), row(1, 1, 4)], 2), Ok(()));
        assert_eq!(table.rows().len(), 2);
    }

    /// Two of seat 0's Generators raised finished on the two vents nearest
    /// its core, homed to the core, in a fresh two-seat world on the golden
    /// seed: the world, the core and the two structures.
    fn two_taps() -> (
        crate::world::World,
        crate::tables::BeaconId,
        [crate::tables::StructureId; 2],
    ) {
        use crate::features::FeatureKind;
        use crate::math::fixed::{Fx, Sq};
        let path =
            crate::default_rules_path().unwrap_or_else(|| panic!("the committed rules table"));
        let rules = crate::rules::RulesTable::load(&path)
            .unwrap_or_else(|error| panic!("it loads: {error:?}"));
        let mut world = crate::world::World::new(&crate::world::WorldConfig {
            match_seed: 0x0000_0000_ca5c_aded,
            seats: 2,
            rules,
            match_settings: crate::runner::MatchSettings {
                segment_lengths_ms: vec![10_000],
                round_limit: 1,
                first_round: None,
            },
        })
        .unwrap_or_else(|error| panic!("a world: {error:?}"));
        let seat = SeatId::new(0);
        let row = world
            .beacons()
            .seats()
            .iter()
            .position(|owner| *owner == 0)
            .unwrap_or_else(|| panic!("seat 0's core"));
        let core = crate::tables::BeaconId::new(
            *world
                .beacons()
                .ids()
                .get(row)
                .unwrap_or_else(|| panic!("an id")),
        );
        let centre = *world
            .beacons()
            .positions()
            .get(row)
            .unwrap_or_else(|| panic!("a place"));
        let mut vents: Vec<(Sq, usize, [Fx; 3])> = Vec::new();
        for index in 0..world.features().len() {
            let Some(feature) = world.features().get(index) else {
                continue;
            };
            if feature.kind != FeatureKind::Vent {
                continue;
            }
            let stand = feature.footprint.iter().find_map(|column| {
                let z = world.voxels().top_solid_z(column.x, column.y)?;
                world
                    .voxels()
                    .get([column.x, column.y, z])
                    .and_then(crate::voxels::Material::vent_richness)?;
                Some([
                    Fx::from_voxels(i16::try_from(column.x).ok()?),
                    Fx::from_voxels(i16::try_from(column.y).ok()?),
                    Fx::from_voxels(i16::try_from(z.checked_add(1)?).ok()?),
                ])
            });
            if let Some(stand) = stand {
                vents.push((Sq::between(centre, stand), index, stand));
            }
        }
        // item 62: the key ends in the feature index, unique.
        vents.sort_unstable_by_key(|(distance, index, _)| (*distance, *index));
        let mut raised = Vec::new();
        for (_, _, at) in vents.into_iter().take(2) {
            raised.push(
                world
                    .raise_structure(seat, core, crate::tables::StructureKind::Generator, at)
                    .unwrap_or_else(|| panic!("room for a Generator")),
            );
        }
        let ids: [crate::tables::StructureId; 2] =
            raised.try_into().unwrap_or_else(|_| panic!("two vents"));
        (world, core, ids)
    }

    /// Decision 6's "finished, powered": a Generator still going up, and one
    /// homed to a dark beacon, tap nothing, exactly as they supply nothing.
    #[test]
    fn a_generator_going_up_or_dark_taps_no_vent() {
        let seat = SeatId::new(0);
        let (world, _, _) = two_taps();
        assert_eq!(crate::power::tapped_vents(&world, seat), 2);

        let (mut world, _, [_, second]) = two_taps();
        let row = world
            .structures()
            .row_of(second)
            .unwrap_or_else(|error| panic!("a row: {error:?}"))
            .index();
        if let Some(slot) = world.structures_mut().building_mut().get_mut(row) {
            *slot = true;
        }
        assert_eq!(
            crate::power::tapped_vents(&world, seat),
            1,
            "a Generator going up taps nothing"
        );

        let (mut world, core, _) = two_taps();
        world.set_dormant(core, true);
        assert_eq!(
            crate::power::tapped_vents(&world, seat),
            0,
            "Generators homed to a dark beacon tap nothing"
        );
    }

    #[test]
    fn every_awarded_licence_has_a_byte() {
        for licence in AWARDED {
            assert_eq!(id_of(licence).and_then(licence_of), Some(licence));
        }
        assert!(
            AWARDED
                .windows(2)
                .all(|pair| matches!(pair, [a, b] if id_of(*a) < id_of(*b))),
            "ascending wire value"
        );
        assert_eq!(id_of(Licence::Unspecified), None);
    }

    /// The table has room for every licence the schema names: a new value
    /// left out of the list would fill a full seat's room short.
    #[test]
    fn the_room_counts_every_licence_the_schema_names() {
        let named: Vec<Licence> = (1..=i32::from(u8::MAX))
            .filter_map(|value| Licence::try_from(value).ok())
            .collect();
        assert_eq!(named, AWARDED);
    }

    /// Two vents earn the Resonance Spire's licence and never the Sensor
    /// Spire's, which a loss nothing told of earns, once, and which is the
    /// losing seat's alone.
    #[test]
    fn a_settlement_awards_the_sensor_spire_for_an_unwarned_loss_alone() {
        let (mut world, _, _) = two_taps();
        let (seat, other) = (SeatId::new(0), SeatId::new(1));
        settle(&mut world);
        assert!(world.licences().holds(seat, Licence::ResonanceSpire));
        assert_eq!(world.licences().rows().len(), 1);
        let lost = AssetId::new(1);
        world.warnings_mut().note_unwarned(other, lost, false);
        settle(&mut world);
        assert!(!world.licences().holds(seat, Licence::SensorSpire));
        assert!(world.licences().holds(other, Licence::SensorSpire));
        assert!(world.warnings().unwarned().is_empty());
        assert_eq!(world.licences().rows().len(), 2);
    }
}
