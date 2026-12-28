// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A Sensor Spire's pulse (M7's `sense4-spire`; `docs/design/sensing.md`, section 6): the voxel of
//! each `sensor_spire_pulsed` line the feed sent, from which the vista draws a column of light and
//! a ring.
//!
//! **It decides nothing about the game** (AGENTS.md section 3 rule 4, which names it). The line
//! goes to whoever sees the Spire, and says that it pulsed, where and when; nothing here works out
//! when one pulses, how far it reaches or what it found.
//!
//! A pulse is shown once in a Push, and only in a Push watched without skipping
//! ([`crate::narrator::Watching`]), as it happens: a line told later than it was seen, or read
//! while skipping, is never shown.

use crate::once::Once;
use crate::rig::{EventRow, Speaker};

/// The feed kind of a Sensor Spire's pulse, as the sim spells it.
pub const PULSED: &str = "sensor_spire_pulsed";

/// The pulses shown in this Push.
#[derive(Clone, Debug, Default)]
pub struct Pulses {
    shown: Once<([i32; 3], u64)>,
}

impl Pulses {
    /// The feed's rows came: the voxel of each pulse among them not taken before in this Push, in
    /// the feed's order, or none unless `watching`. Either way each is taken from now on.
    pub fn rows(&mut self, rows: &[EventRow], watching: bool) -> Vec<[i32; 3]> {
        rows.iter()
            .filter(|row| row.kind == PULSED && row.speaker == Speaker::Event && !row.late)
            .filter_map(|row| Some((row.at?, row.at_ms)))
            .filter(|key| self.shown.take(*key) && watching)
            .map(|(at, _)| at)
            .collect()
    }

    /// A Push began: its pulses are shown once each.
    pub fn push_began(&mut self) {
        self.shown.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{PULSED, Pulses};
    use crate::pacer::clock_text;
    use crate::rig::{EventRow, Speaker};

    const SPIRE: [i32; 3] = [30, 182, 30];

    fn row(kind: &str, at: Option<[i32; 3]>, at_ms: u64) -> EventRow {
        EventRow {
            caption: None,
            clock: clock_text(at_ms),
            at_ms,
            kind: kind.to_owned(),
            text: String::new(),
            speaker: Speaker::Event,
            at,
            late: false,
            told_at: None,
        }
    }

    #[test]
    fn only_a_pulse_told_as_it_happens_at_a_place_is_shown() {
        let mut late = row(PULSED, Some(SPIRE), 61_000);
        late.late = true;
        let mut memo = row(PULSED, Some(SPIRE), 62_000);
        memo.speaker = Speaker::Ledger;
        let rows = [
            row("structure_completed", Some(SPIRE), 60_000),
            row(PULSED, None, 60_000),
            late,
            memo,
        ];
        assert!(Pulses::default().rows(&rows, true).is_empty());
    }

    #[test]
    fn a_pulse_is_shown_once_in_a_push_and_never_after_it_was_missed() {
        let mut pulses = Pulses::default();
        let other = [90, 20, 5];
        let first = [
            row(PULSED, Some(SPIRE), 60_000),
            row(PULSED, Some(other), 60_000),
        ];
        assert_eq!(pulses.rows(&first, true), [SPIRE, other]);
        assert!(pulses.rows(&first, true).is_empty(), "the feed read again");
        let second = [row(PULSED, Some(SPIRE), 120_000)];
        assert!(pulses.rows(&second, false).is_empty(), "while skipping");
        assert!(pulses.rows(&second, true).is_empty(), "nor afterwards");
        pulses.push_began();
        assert_eq!(pulses.rows(&second, true), [SPIRE], "a new Push");
    }
}
