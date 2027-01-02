// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a set may say and how far it carries: the rules table's `radio` block, typed at
//! load (`docs/design/m8-plan-voices.md`, section 3, `voice2a`).

use core::num::NonZeroU32;

use pharmakos_proto::gp;

use crate::air::Loudness;
use crate::ears::ROUND_TICKS;
use crate::rules::RulesError;
use crate::voice::{BeatTicks, PageLength};

/// The `radio` block (`rules.proto`'s `Radio`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RadioRows {
    /// `murmur_reach_voxels`, as a loudness.
    pub murmur: Loudness,
    /// `shout_reach_voxels`, as the loudest a set speaks.
    pub shout: Loudness,
    /// `beat_ms`, in ticks: at least a round of hearing, so every listener has its turn
    /// while a voice lasts.
    pub beat: BeatTicks,
    /// `page_beats`: which lengths a page may have, by [`PageLength::ALL`].
    pages: [bool; PageLength::ALL.len()],
    /// `items_a_call`.
    pub items: NonZeroU32,
    /// `unit_voice_room`.
    pub unit_room: NonZeroU32,
    /// `group_voice_room`.
    pub group_room: NonZeroU32,
    /// `seat_voice_room`.
    pub seat_room: NonZeroU32,
    /// `call_log_room`.
    pub log_room: NonZeroU32,
}

/// The most things a call can say: one of each kind.
pub const KINDS: u32 = 5;

impl RadioRows {
    /// Whether a page may have this length.
    #[must_use]
    pub fn has_page(&self, length: PageLength) -> bool {
        PageLength::ALL
            .iter()
            .zip(self.pages)
            .any(|(known, allowed)| *known == length && allowed)
    }

    /// Read the block.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] for a table with no `radio` block, and
    /// [`RulesError::OutOfRange`] naming the row that no set could use.
    pub fn read(message: &gp::v1::RulesTable) -> Result<RadioRows, RulesError> {
        let radio = message
            .radio
            .as_ref()
            .ok_or(RulesError::MissingBlock("radio"))?;
        let refused = |field: &str, value: String| RulesError::OutOfRange {
            field: format!("radio.{field}"),
            value,
        };
        let room = |field: &str, value: u32| {
            NonZeroU32::new(value).ok_or_else(|| {
                refused(
                    field,
                    "0; a room of nought holds nothing, so nothing would be known".to_owned(),
                )
            })
        };
        let reach = |field: &str, value: u32| {
            u16::try_from(value)
                .ok()
                .filter(|voxels| *voxels > 0)
                .ok_or_else(|| {
                    refused(
                        field,
                        format!("{value}; a set is heard from 1 to {} voxels off", u16::MAX),
                    )
                })
        };
        let murmur = reach("murmur_reach_voxels", radio.murmur_reach_voxels)?;
        let shout = reach("shout_reach_voxels", radio.shout_reach_voxels)?;
        if shout < murmur {
            return Err(refused(
                "shout_reach_voxels",
                format!("{shout}; a shout is at least a murmur's {murmur}"),
            ));
        }
        let beat = u32::try_from(crate::study::whole_ticks("radio.beat_ms", radio.beat_ms)?)
            .ok()
            .filter(|ticks| *ticks >= ROUND_TICKS)
            .and_then(NonZeroU32::new)
            .ok_or_else(|| {
                refused(
                    "beat_ms",
                    format!(
                        "{}; not every machine listens in less than {ROUND_TICKS} ticks",
                        radio.beat_ms
                    ),
                )
            })?;
        let ascending = radio
            .page_beats
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a < b));
        let known = radio
            .page_beats
            .iter()
            .all(|beats| PageLength::of_beats(*beats).is_some());
        if radio.page_beats.is_empty() || !ascending || !known {
            return Err(refused(
                "page_beats",
                format!(
                    "{:?}; a page has 16, 32 or 64 beats, each listed once and ascending",
                    radio.page_beats
                ),
            ));
        }
        let pages = PageLength::ALL.map(|length| {
            radio
                .page_beats
                .iter()
                .any(|beats| PageLength::of_beats(*beats) == Some(length))
        });
        let items = NonZeroU32::new(radio.items_a_call)
            .filter(|items| items.get() <= KINDS)
            .ok_or_else(|| {
                refused(
                    "items_a_call",
                    format!(
                        "{}; a call says from 1 to {KINDS} things, one of each kind",
                        radio.items_a_call
                    ),
                )
            })?;
        Ok(RadioRows {
            murmur: Loudness::reaching(murmur),
            shout: Loudness::reaching(shout),
            beat: BeatTicks::of(beat),
            pages,
            items,
            unit_room: room("unit_voice_room", radio.unit_voice_room)?,
            group_room: room("group_voice_room", radio.group_voice_room)?,
            seat_room: room("seat_voice_room", radio.seat_voice_room)?,
            log_room: room("call_log_room", radio.call_log_room)?,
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

    /// The committed rows are the figures the measurements and the tests of the pure
    /// functions use.
    #[test]
    fn the_committed_rows_are_the_figures_measured() {
        let rows = RadioRows::read(&committed()).unwrap_or_else(|error| panic!("{error}"));
        let n = |value: u32| NonZeroU32::new(value).unwrap_or_else(|| panic!("{value}"));
        assert_eq!(
            rows,
            RadioRows {
                murmur: crate::voice::MURMUR,
                shout: crate::voice::SHOUT,
                beat: BeatTicks::MEASURED,
                pages: [true; 3],
                items: n(5),
                unit_room: n(16),
                group_room: n(64),
                seat_room: n(128),
                log_room: n(128),
            }
        );
        assert!(PageLength::ALL.iter().all(|length| rows.has_page(*length)));
    }

    /// A row no set could use is refused, naming it; so is a table without the block.
    #[test]
    fn the_rules_door_refuses_a_row_no_set_could_use() {
        type Damage = fn(&mut gp::v1::rules_table::Radio);
        let damages: [(Damage, &str); 17] = [
            (|r| r.murmur_reach_voxels = 0, "murmur_reach_voxels"),
            (|r| r.murmur_reach_voxels = 65_536, "murmur_reach_voxels"),
            (|r| r.shout_reach_voxels = 0, "shout_reach_voxels"),
            (|r| r.shout_reach_voxels = 47, "shout_reach_voxels"),
            (|r| r.beat_ms = 0, "beat_ms"),
            (|r| r.beat_ms = 450, "beat_ms"),
            (|r| r.beat_ms = 15_010, "beat_ms"),
            (|r| r.page_beats.clear(), "page_beats"),
            (|r| r.page_beats = vec![16, 24], "page_beats"),
            (|r| r.page_beats = vec![32, 16], "page_beats"),
            (|r| r.page_beats = vec![16, 16], "page_beats"),
            (|r| r.items_a_call = 0, "items_a_call"),
            (|r| r.items_a_call = 6, "items_a_call"),
            (|r| r.unit_voice_room = 0, "unit_voice_room"),
            (|r| r.group_voice_room = 0, "group_voice_room"),
            (|r| r.seat_voice_room = 0, "seat_voice_room"),
            (|r| r.call_log_room = 0, "call_log_room"),
        ];
        for (damage, named) in damages {
            let mut message = committed();
            damage(message.radio.get_or_insert_with(Default::default));
            match RadioRows::read(&message) {
                Err(RulesError::OutOfRange { field, .. }) => {
                    assert_eq!(field, format!("radio.{named}"));
                }
                other => panic!("{named}: {other:?}"),
            }
        }
        let mut message = committed();
        message.radio = None;
        assert_eq!(
            RadioRows::read(&message),
            Err(RulesError::MissingBlock("radio"))
        );
        let mut message = committed();
        message
            .radio
            .get_or_insert_with(Default::default)
            .page_beats = vec![32];
        let rows = RadioRows::read(&message).unwrap_or_else(|error| panic!("{error}"));
        assert!(rows.has_page(PageLength::ThirtyTwo) && !rows.has_page(PageLength::Sixteen));
    }
}
