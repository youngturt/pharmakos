// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! News coming home (M7's `sense4-news`; `docs/design/fog-brief.md`, parts 6 to 8): the feed's
//! rows that were brought to one of the seat's Stakes, as one homecoming a Stake and a telling,
//! however many rows it brought. The vista draws a ring from the Stake, the ear plays a knock
//! there, and the director takes the camera there and then to what the news is of.
//!
//! **It decides nothing about the game** (AGENTS.md section 3 rule 4, which names it). A row came
//! home because the gateway sent the Stake it was told at (`gp.api.v1.Event.told_at`); rows are of
//! one homecoming where the gateway sent the same Stake and the same time of telling, to the
//! millisecond. No time is weighed against another, and what the news says is not read.
//!
//! A homecoming is told once in a Push, and only from a Push watched without skipping
//! ([`crate::narrator::Watching`]): one missed is remembered and never shown later.

use crate::director::news_rank;
use crate::once::Once;
use crate::rig::EventRow;

/// News brought to one of the seat's Stakes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Homecoming {
    /// The voxel of the Stake it was told at, in the sim's axes, as sent.
    pub stake: [i32; 3],
    /// The place its weightiest row is of ([`news_rank`]; at equal weight the first), as sent, or
    /// `None` where none of its rows was told a place.
    pub place: Option<[i32; 3]>,
    /// The rank of its weightiest row, placed or not ([`news_rank`]), or `None` where the
    /// director's rules list none of its rows' kinds.
    pub rank: Option<u8>,
}

/// Which homecoming a row is of: the Stake and the time of telling, as sent.
type Key = ([i32; 3], u64);

/// The homecomings told in this Push.
#[derive(Clone, Debug, Default)]
pub struct Homecomings {
    told: Once<Key>,
}

impl Homecomings {
    /// The feed's rows came: the homecomings in them not told before in this Push, in the feed's
    /// order, or none unless `watching`. Either way each is told from now on.
    pub fn rows(&mut self, rows: &[EventRow], watching: bool) -> Vec<Homecoming> {
        // Each with the rank of the row its place is from.
        let mut found: Vec<(Key, Option<u8>, Homecoming)> = Vec::new();
        for row in rows {
            let Some(stake) = row.told_at else {
                continue;
            };
            let key = (stake, row.at_ms);
            let rank = news_rank(&row.kind);
            let placed = row.at.and(rank);
            match found.iter_mut().find(|(told, _, _)| *told == key) {
                Some((_, best, home)) => {
                    home.rank = home.rank.max(rank);
                    if row.at.is_some() && (placed > *best || home.place.is_none()) {
                        *best = placed;
                        home.place = row.at;
                    }
                }
                None => found.push((
                    key,
                    placed,
                    Homecoming {
                        stake,
                        place: row.at,
                        rank,
                    },
                )),
            }
        }
        found
            .into_iter()
            .filter_map(|(key, _, home)| (self.told.take(key) && watching).then_some(home))
            .collect()
    }

    /// A Push began: its homecomings are told once each.
    pub fn push_began(&mut self) {
        self.told.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{Homecoming, Homecomings};
    use crate::pacer::clock_text;
    use crate::rig::{EventRow, Speaker};

    const STAKE: [i32; 3] = [10, 20, 5];

    fn brought(kind: &str, at: Option<[i32; 3]>, stake: Option<[i32; 3]>, at_ms: u64) -> EventRow {
        EventRow {
            caption: None,
            clock: clock_text(at_ms),
            at_ms,
            kind: kind.to_owned(),
            text: String::new(),
            speaker: Speaker::Event,
            at,
            late: true,
            told_at: stake,
        }
    }

    #[test]
    fn many_rows_told_at_once_at_one_stake_are_one_homecoming() {
        let mut homecomings = Homecomings::default();
        let other = [90, 20, 5];
        let rows = [
            brought("enemy_beacon_found", Some([1, 1, 1]), Some(STAKE), 60_000),
            brought("loss_reported", Some([2, 2, 2]), Some(STAKE), 60_000),
            brought("attack_ended", None, Some(STAKE), 60_000),
            brought("loss_reported", Some([3, 3, 3]), Some(STAKE), 60_000),
            brought("sighting_refreshed", None, Some(other), 60_000),
            brought("killing_shot", Some([4, 4, 4]), None, 60_000),
        ];
        assert_eq!(
            homecomings.rows(&rows, true),
            vec![
                Homecoming {
                    stake: STAKE,
                    place: Some([2, 2, 2]),
                    rank: Some(8),
                },
                Homecoming {
                    stake: other,
                    place: None,
                    rank: Some(4),
                },
            ],
            "the weightiest place, the first of two alike, and none for a row brought to no Stake"
        );
    }

    #[test]
    fn a_place_of_any_kind_is_taken_over_no_place() {
        let mut homecomings = Homecomings::default();
        let rows = [
            brought("killing_shot", None, Some(STAKE), 60_000),
            brought("a_kind_of_no_rank", Some([7, 7, 7]), Some(STAKE), 60_000),
        ];
        assert_eq!(
            homecomings.rows(&rows, true),
            vec![Homecoming {
                stake: STAKE,
                place: Some([7, 7, 7]),
                rank: Some(9),
            }],
            "and the weight is of all it brought"
        );
    }

    /// The clock spells whole seconds; two tellings within one are still two homecomings.
    #[test]
    fn two_tellings_in_one_second_are_two_homecomings() {
        let mut homecomings = Homecomings::default();
        let first = brought("loss_reported", Some([1, 1, 1]), Some(STAKE), 61_000);
        let second = brought("loss_reported", Some([2, 2, 2]), Some(STAKE), 61_950);
        assert_eq!(first.clock, second.clock);
        let places = |homes: Vec<Homecoming>| -> Vec<_> {
            homes.into_iter().filter_map(|home| home.place).collect()
        };
        assert_eq!(
            places(homecomings.rows(&[first.clone(), second.clone()], true)),
            [[1, 1, 1], [2, 2, 2]]
        );
        // And when the second comes in a later read of the feed.
        homecomings.push_began();
        assert_eq!(
            places(homecomings.rows(std::slice::from_ref(&first), true)),
            [[1, 1, 1]]
        );
        assert_eq!(
            places(homecomings.rows(&[first, second], true)),
            [[2, 2, 2]]
        );
    }

    #[test]
    fn a_homecoming_is_told_once_in_a_push_and_never_after_it_was_missed() {
        let mut homecomings = Homecomings::default();
        let first = brought("loss_reported", Some([2, 2, 2]), Some(STAKE), 60_000);
        let later = brought("loss_reported", Some([2, 2, 2]), Some(STAKE), 67_000);
        assert_eq!(
            homecomings.rows(std::slice::from_ref(&first), true).len(),
            1
        );
        let again = [first.clone(), later.clone()];
        assert_eq!(
            homecomings.rows(&again, false).len(),
            0,
            "not while skipping"
        );
        assert_eq!(homecomings.rows(&again, true).len(), 0, "nor afterwards");
        homecomings.push_began();
        assert_eq!(homecomings.rows(&again, true).len(), 2, "a new Push");
    }
}
