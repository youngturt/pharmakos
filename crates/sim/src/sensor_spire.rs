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
//! Only the build time is read in play yet. The pulse's radius and period wait
//! for `sense1d-pulse`, and are checked here so that a table that load passes
//! needs no second reading then.

use core::num::NonZeroU32;

use pharmakos_proto::gp;

use crate::rules::RulesError;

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
