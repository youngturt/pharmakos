// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Sensor Spire's own rows, typed at load (spec section 8;
//! `docs/design/sensing.md`, section 6; M7's `sense1d-contract`).
//!
//! It is a capability structure as the Resonance Spire is ([`crate::spire`]):
//! queued on site by a seat that holds its licence, raised by its beacon's
//! fabricator, recycled and ruined like any building. It differs in two
//! things: no count limits it, and it does not grow its beacon's sphere.
//!
//! # The pulse
//!
//! While it stands, finished, at a lit Stake, a Sensor Spire **pulses by
//! itself** ([`pulse`]; M7's `sense1d-pulse`): once a period, counted from the
//! tick it was finished. A pulse asks the radius alone, no line, so it hears
//! over ridges and walls. Every enemy unit, Stake and structure in it is a look,
//! and the ground in it is told, all to the Spire's own Stake's group with that
//! Stake's word ([`crate::picture::Word`]), so a cut-off Spire tells its seat
//! nothing until its group is joined or visited. A pulse that comes due while
//! the Stake is dark is missed, and the next keeps its time. Each Spire keeps
//! its own time, so a second at one Stake looks between the first one's
//! pulses.
//!
//! Anybody with the Spire in sight sees that it pulsed, and nothing else
//! ([`crate::events::EventKind::SensorSpirePulsed`]).
//!
//! When each was finished is the one thing kept ([`PulseTable`]): hashed, and in
//! every snapshot from version 36.

use core::num::NonZeroU32;

use pharmakos_proto::gp;

use crate::encoding::Enc;
use crate::events::{Emission, EventKind};
use crate::knowledge::{AssetId, Position};
use crate::math::fixed::Fx;
use crate::reserved::Reserved;
use crate::rules::RulesError;
use crate::sight::{Gaze, Sensor};
use crate::tables::{SeatId, StructureId, StructureKind, StructureTable};
use crate::world::World;

/// `structures.sensor_spire_build_ms` and the pulse's two rows, typed at load.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SensorSpireRows {
    /// `sensor_spire_build_ms`, in ticks: how long it takes to go up while its
    /// beacon's fabricator works on it.
    pub build_ticks: NonZeroU32,
    /// `sensor_spire_pulse_radius_voxels`: how far a pulse reaches, at least 1.
    pub pulse_radius_voxels: i16,
    /// `sensor_spire_pulse_period_ms`, in ticks: how long between two pulses.
    pub pulse_period_ticks: NonZeroU32,
}

impl SensorSpireRows {
    /// Read the three rows.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] for a table with no `structures` block, and
    /// [`RulesError::OutOfRange`] naming a time that is nought, past a tick
    /// counter or no whole number of ticks, or a radius that is nought or past
    /// a voxel length.
    pub fn read(message: &gp::v1::RulesTable) -> Result<SensorSpireRows, RulesError> {
        let structures = message
            .structures
            .as_ref()
            .ok_or(RulesError::MissingBlock("structures"))?;
        let ticks = |field: &str, ms: u32| {
            u32::try_from(crate::study::whole_ticks(field, ms)?)
                .ok()
                .and_then(NonZeroU32::new)
                .ok_or_else(|| RulesError::OutOfRange {
                    field: field.to_owned(),
                    value: format!("{ms}; it must be a positive time"),
                })
        };
        let radius = structures.sensor_spire_pulse_radius_voxels;
        Ok(SensorSpireRows {
            build_ticks: ticks(
                "structures.sensor_spire_build_ms",
                structures.sensor_spire_build_ms,
            )?,
            pulse_radius_voxels: i16::try_from(radius)
                .ok()
                .filter(|voxels| *voxels >= 1)
                .ok_or_else(|| RulesError::OutOfRange {
                    field: "structures.sensor_spire_pulse_radius_voxels".to_owned(),
                    value: format!(
                        "{radius}; a pulse reaches at least 1 voxel and at most {}, a voxel length",
                        i16::MAX
                    ),
                })?,
            pulse_period_ticks: ticks(
                "structures.sensor_spire_pulse_period_ms",
                structures.sensor_spire_pulse_period_ms,
            )?,
        })
    }
}

/// One standing Sensor Spire's time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PulseRow {
    /// The structure, as [`StructureId::raw`].
    pub structure: u32,
    /// The tick it was finished, which its pulses are counted from.
    pub finished: u32,
}

impl PulseRow {
    /// Whether a pulse falls on `now`, every `period` ticks from the tick it was
    /// finished, that tick not being one.
    #[must_use]
    pub const fn is_due(self, now: u32, period: NonZeroU32) -> bool {
        match now.checked_sub(self.finished) {
            Some(age) => age != 0 && age.is_multiple_of(period.get()),
            None => false,
        }
    }
}

/// Why [`PulseTable::restore`] refused a set of rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PulsesRefused {
    /// The rows are not strictly ascending by structure.
    Ragged,
    /// More rows than the table's room.
    OverRoom,
}

/// When each standing Sensor Spire was finished, ascending by structure id. Its
/// room is a row for every row of the structure table.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PulseTable {
    rows: Reserved<PulseRow>,
}

impl PulseTable {
    /// The table's tag in the state hash, after the struck contacts' ticks' 53
    /// and 54 ([`crate::picture::Pictures::SEAT_STRUCK_TOLD_HASH_TAG`]).
    pub const HASH_TAG: u8 = 55;

    /// An empty table with room for `room` rows.
    #[must_use]
    pub fn with_room(room: u32) -> PulseTable {
        PulseTable {
            rows: Reserved::with_capacity(crate::math::index::row(room)),
        }
    }

    /// The table's room, reserved whatever it holds now.
    pub fn reserve_rows(&mut self, room: u32) {
        self.rows.reserve_total(crate::math::index::row(room));
    }

    /// Every row, ascending by structure id.
    #[must_use]
    pub fn rows(&self) -> &[PulseRow] {
        &self.rows
    }

    /// Bring the rows up to date with `structures` on tick `now`: one for each
    /// Sensor Spire that stands ([`stands`]), a new one's begun now.
    fn keep(&mut self, structures: &StructureTable, now: u32) {
        self.rows.retain(|row| {
            structures
                .row_of(StructureId::new(row.structure))
                .is_ok_and(|at| stands(structures, at.index()))
        });
        for (at, id) in structures.ids().iter().enumerate() {
            if stands(structures, at)
                // item 62: a structure has one row, so the key is unique.
                && let Err(place) = self.rows.binary_search_by_key(id, |row| row.structure)
            {
                self.rows.insert(
                    place,
                    PulseRow {
                        structure: *id,
                        finished: now,
                    },
                );
            }
        }
    }

    /// The hash block (item 136's block rule): nothing while no Sensor Spire
    /// stands, and otherwise the tag, the count and every row.
    pub fn encode(&self, enc: &mut Enc) {
        if self.rows.is_empty() {
            return;
        }
        enc.u8(Self::HASH_TAG);
        // E7: cannot miss: a count of rows of a table whose room is a `u32`
        enc.len(u32::try_from(self.rows.len()).unwrap_or(u32::MAX));
        for row in &self.rows {
            enc.u32(row.structure);
            enc.u32(row.finished);
        }
    }

    /// Replace every row from a snapshot's, at most `room` of them.
    ///
    /// # Errors
    ///
    /// [`PulsesRefused`], and the table is as it was.
    pub fn restore(&mut self, rows: Vec<PulseRow>, room: u32) -> Result<(), PulsesRefused> {
        if rows
            .iter()
            .zip(rows.iter().skip(1))
            .any(|(row, next)| row.structure >= next.structure)
        {
            return Err(PulsesRefused::Ragged);
        }
        if rows.len() > crate::math::index::row(room) {
            return Err(PulsesRefused::OverRoom);
        }
        self.rows = rows.into();
        self.reserve_rows(room);
        Ok(())
    }
}

/// Whether structure row `at` holds a Sensor Spire that stands, finished, and is
/// a seat's: one that keeps its time.
#[must_use]
pub(crate) fn stands(structures: &StructureTable, at: usize) -> bool {
    structures.kinds().get(at) == Some(&StructureKind::SensorSpire.id())
        && structures.building().get(at) == Some(&false)
        && structures
            .hit_points()
            .get(at)
            .is_some_and(|hp| hp.is_alive())
        && structures
            .seats()
            .get(at)
            .is_some_and(|seat| SeatId::new(*seat).is_some())
}

/// Bring every Sensor Spire's time up to date, as each tick ends: one finished
/// this tick begins its time, and one that no longer stands loses it.
pub(crate) fn keep_pulses(world: &mut World) {
    let now = world.tick().raw();
    let mut pulses = core::mem::take(world.pulses_mut());
    pulses.keep(world.structures(), now);
    *world.pulses_mut() = pulses;
}

/// Every Sensor Spire whose tick this is pulses, in ascending structure id (see
/// the module docs). Allocates nothing.
pub(crate) fn pulse(world: &mut World) {
    let tick = world.tick();
    let rows = world.rules().sensor_spire();
    for at in 0..world.pulses().rows().len() {
        let Some(row) = world.pulses().rows().get(at).copied() else {
            return;
        };
        if row.is_due(tick.raw(), rows.pulse_period_ticks) {
            pulse_from(world, StructureId::new(row.structure));
        }
    }
}

/// `spire` pulses, if it has eyes on this tick: it stands, finished, at a lit
/// Stake ([`World::sensor_of`]).
fn pulse_from(world: &mut World, spire: StructureId) {
    let (Ok(asset), Ok(row)) = (
        AssetId::of_structure(spire),
        world.structures().row_of(spire),
    ) else {
        return;
    };
    let (Some(eyes), Some(holder)) = (
        world.sensor_of(asset),
        world.holder_of_structure_row(row.index()),
    ) else {
        return;
    };
    let reach = world.rules().sensor_spire().pulse_radius_voxels;
    let sensor = Sensor {
        radius: Fx::from_voxels(reach),
        ..eyes
    };
    let trust = world.word_of_structure_row(row.index());
    crate::survey::look_by_pulse(world, &sensor, holder, trust);
    world.take_in_the_ground(&sensor, holder, Gaze::Pulse);
    let tick = world.tick();
    world.emit(
        tick,
        Emission::of(EventKind::SensorSpirePulsed)
            .seat(sensor.seat)
            .subject(asset)
            .at(Position::from_array(sensor.centre))
            .value(i64::from(reach)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn committed() -> gp::v1::RulesTable {
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        crate::rules::RulesTable::load(&path)
            .unwrap_or_else(|error| panic!("the committed table: {error}"))
            .message()
            .clone()
    }

    /// Every period from the tick it was finished, and never on that tick nor
    /// for a tick before it.
    #[test]
    fn a_pulse_falls_each_period_after_the_spire_was_finished() {
        let row = PulseRow {
            structure: 4,
            finished: 100,
        };
        let period = NonZeroU32::new(30).unwrap_or_else(|| panic!("a period"));
        let due: Vec<u32> = (0..200).filter(|now| row.is_due(*now, period)).collect();
        assert_eq!(due, [130, 160, 190]);
        assert!(!row.is_due(0, period));
    }

    /// The committed rows: a minute to go up, a pulse of twice the base sphere
    /// and a minute between two.
    #[test]
    fn the_committed_rows_load_as_the_plan_states_them() {
        let table = crate::rules::RulesTable::from_message(&committed())
            .unwrap_or_else(|error| panic!("{error:?}"));
        let minute = NonZeroU32::new(1_200).unwrap_or_else(|| panic!("a minute"));
        assert_eq!(
            table.sensor_spire(),
            SensorSpireRows {
                build_ticks: minute,
                pulse_radius_voxels: 48,
                pulse_period_ticks: minute,
            }
        );
    }

    /// The whole table is refused for a time that is nought or off the tick
    /// and for a radius that is nought or past a voxel length, each naming its
    /// row, as is a table with no Sensor Spire at all.
    #[test]
    fn the_rules_door_refuses_a_time_off_the_tick_and_a_radius_of_nought() {
        type Damage = fn(&mut gp::v1::rules_table::Structures);
        let damages: [(Damage, &str); 6] = [
            (
                |s| s.sensor_spire_build_ms = 0,
                "structures.sensor_spire_build_ms",
            ),
            (
                |s| s.sensor_spire_build_ms = 60_001,
                "structures.sensor_spire_build_ms",
            ),
            (
                |s| s.sensor_spire_pulse_radius_voxels = 0,
                "structures.sensor_spire_pulse_radius_voxels",
            ),
            (
                |s| s.sensor_spire_pulse_radius_voxels = 32_768,
                "structures.sensor_spire_pulse_radius_voxels",
            ),
            (
                |s| s.sensor_spire_pulse_period_ms = 0,
                "structures.sensor_spire_pulse_period_ms",
            ),
            (
                |s| s.sensor_spire_pulse_period_ms = 49,
                "structures.sensor_spire_pulse_period_ms",
            ),
        ];
        for (damage, named) in damages {
            let mut message = committed();
            damage(message.structures.get_or_insert_with(Default::default));
            match crate::rules::RulesTable::from_message(&message) {
                Err(RulesError::OutOfRange { field, .. }) => assert_eq!(field, named),
                other => panic!("{named}: {other:?}"),
            }
        }
        let mut message = committed();
        message
            .structures
            .get_or_insert_with(Default::default)
            .sensor_spire = None;
        assert_eq!(
            crate::rules::RulesTable::from_message(&message),
            Err(RulesError::Power(
                crate::power::PowerRulesError::MissingRow(crate::power::PowerRow::SensorSpire)
            ))
        );
    }
}
