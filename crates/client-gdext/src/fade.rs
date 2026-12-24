// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How far each fade of the ground has come: a changed chunk's cross-fade (M7's `sense4-news`;
//! `docs/design/fog-brief.md`, part 6) and a cell of the veil's (`crate::veil`, `sense4-ground`).
//! Easing on the walled side, over the wall time the client draws by, of what the gateway has
//! already sent. What is drawn is `engine`'s and `veil`'s.

use std::collections::BTreeMap;

/// How long a changed chunk takes to fade from its old mesh to its new one, and a cell of the veil
/// to clear or to close again, in seconds.
///
/// PLACEHOLDER: a changed chunk's and a veiled cell's fade time — owner, at S4's stage demo.
pub const CROSS_FADE: f32 = 1.0;

/// The chunks fading, each with how much of its new mesh is drawn, 0 to 1; or the veil's cells,
/// each with how far it is on its way.
#[derive(Clone, Debug, Default)]
pub struct Fades {
    running: BTreeMap<usize, f32>,
}

impl Fades {
    /// Whether `chunk` is fading: one that changes again meanwhile goes on with the fade it has.
    #[must_use]
    pub fn running(&self, chunk: usize) -> bool {
        self.running.contains_key(&chunk)
    }

    /// Begins `chunk`'s fade, from the start again where it has one.
    pub fn begin(&mut self, chunk: usize) {
        self.running.insert(chunk, 0.0);
    }

    /// Moves every fade on by `delta` seconds, and returns each chunk with its share, in order;
    /// one at 1 is over and forgotten. An infinite `delta` ends them all.
    pub fn advance(&mut self, delta: f32) -> Vec<(usize, f32)> {
        let step = delta / CROSS_FADE;
        for share in self.running.values_mut() {
            *share = (*share + step).min(1.0);
        }
        let now = self
            .running
            .iter()
            .map(|(chunk, share)| (*chunk, *share))
            .collect();
        self.running.retain(|_, share| *share < 1.0);
        now
    }

    /// How many chunks are fading.
    #[must_use]
    pub fn count(&self) -> usize {
        self.running.len()
    }

    /// Forgets every fade.
    pub fn clear(&mut self) {
        self.running.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{CROSS_FADE, Fades};

    #[test]
    fn a_fade_runs_from_nothing_to_whole_once() {
        let mut fades = Fades::default();
        assert!(fades.advance(CROSS_FADE).is_empty());
        fades.begin(7);
        assert!(fades.running(7) && !fades.running(8));
        assert_eq!(fades.advance(CROSS_FADE * 0.25), vec![(7, 0.25)]);
        fades.begin(3);
        assert_eq!(fades.advance(CROSS_FADE * 0.5), vec![(3, 0.5), (7, 0.75)]);
        assert_eq!(fades.advance(CROSS_FADE * 0.5), vec![(3, 1.0), (7, 1.0)]);
        assert_eq!(fades.count(), 0);
        assert!(!fades.running(7), "over: the next change fades again");
    }

    #[test]
    fn a_still_picture_ends_every_fade_at_once() {
        let mut fades = Fades::default();
        fades.begin(1);
        fades.begin(2);
        assert_eq!(fades.advance(f32::INFINITY), vec![(1, 1.0), (2, 1.0)]);
        assert_eq!(fades.count(), 0);
    }
}
