// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! **The narrator**: one caption at a time over the vista (the watch pass's W4,
//! decisions-log item 286).
//!
//! A caption is the gateway's line, written for this seat (`gp.api.v1.Event.caption`), and
//! the narrator draws it as sent: it chooses only which one is on screen, and when. It ranks
//! a caption by its row's kind with the director's own priorities
//! ([`crate::director::rank_of`]), so the camera and the caption weigh an event alike; at
//! equal rank the camera goes to the latest place and the narrator tells the earliest
//! first, so events are read in the order they happened. It holds the one on screen for
//! [`RULES`]' `hold_us`, unless one of a higher rank comes; lets a caption wait no longer
//! than `fresh_us`; and keeps at most `max_waiting`. It never says the same thing twice
//! running: a caption whose words are on screen, already waiting, or were shown within
//! `repeat_us` is dropped as a repeat (the owner's "no repetitive messaging", decisions-log
//! item 287). A caption it does not show is counted by why ([`Unshown`]), never dropped
//! unsaid.
//!
//! News brought home carries the homecoming's caption on one of its rows, whatever that row's kind
//! (M7's `sense4-news`), so the narrator ranks it as the camera does, below everything happening
//! now.
//!
//! It shows captions only from a Push watched without skipping ([`Watching`]), as the ear
//! hears, since a caption is for watching the Push. The feed's rows for a Push's last ticks
//! are read after the match has moved on to its recap or its end, so a Push left while it
//! was watched keeps being watched until the next Lull or Push: its last kill and the
//! match's end are shown, and stay on screen into the recap for their hold.

use crate::director::{RULES as DIRECTOR, rank_of};
use crate::pacer::waited_at_least;
use crate::rig::{EventRow, Phase};

/// The narrator's rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules {
    /// How long a caption stays on screen before the next may take its place, unless the
    /// next ranks higher.
    pub hold_us: u64,
    /// How long a caption may wait to be shown before it is old news.
    pub fresh_us: u64,
    /// The most captions that wait; past it the weakest, then the oldest, is dropped.
    pub max_waiting: usize,
    /// How long after a caption went up the same words are a repeat.
    pub repeat_us: u64,
}

/// The narrator's rules.
///
/// PLACEHOLDER: the caption's hold, freshness, waiting room and repeat window — OWNER, at the watch pass's demo.
pub const RULES: Rules = Rules {
    hold_us: 3_500_000,
    fresh_us: 6_000_000,
    max_waiting: 16,
    repeat_us: 30_000_000,
};

/// Why a caption was not shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unshown {
    /// It came while no Push was watched: in a Lull, while a Push was skipping, or in the
    /// recap of a Push that was skipped.
    NotWatching,
    /// Its row's kind has no rank among the director's priorities.
    Unranked,
    /// It waited past `fresh_us`.
    Stale,
    /// The waiting room was full, and it was the weakest, then the oldest.
    Crowded,
    /// It was waiting when the watching stopped: a skip, or a new Lull or Push began.
    Cleared,
    /// Its words were on screen, already waiting, or shown within `repeat_us`.
    Repeated,
}

impl Unshown {
    /// Every reason, in the order [`Narrator::unshown`] counts them.
    pub const ALL: [Unshown; 6] = [
        Unshown::NotWatching,
        Unshown::Unranked,
        Unshown::Stale,
        Unshown::Crowded,
        Unshown::Cleared,
        Unshown::Repeated,
    ];

    /// The reason's name, for the bridge's report.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Unshown::NotWatching => "not_watching",
            Unshown::Unranked => "unranked",
            Unshown::Stale => "stale",
            Unshown::Crowded => "crowded",
            Unshown::Cleared => "cleared",
            Unshown::Repeated => "repeated",
        }
    }

    /// Its place in [`Unshown::ALL`].
    const fn index(self) -> usize {
        match self {
            Unshown::NotWatching => 0,
            Unshown::Unranked => 1,
            Unshown::Stale => 2,
            Unshown::Crowded => 3,
            Unshown::Cleared => 4,
            Unshown::Repeated => 5,
        }
    }
}

/// Whether the feed's rows are a watched Push's: a Push playing and not skipping, or the
/// recap or end of one that was left while it was watched, whose last ticks' rows the seat
/// reads after the phase has moved on. The ear and the narrator both ask it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Watching {
    /// The Push just left was watched without skipping, and no Lull or Push has begun since.
    tail: bool,
}

impl Watching {
    /// The phase changed to `to`; `was_watching` is whether a Push was playing and not
    /// skipping just before.
    pub fn changed(&mut self, to: Phase, was_watching: bool) {
        self.tail = matches!(to, Phase::Recap | Phase::Ended) && (was_watching || self.tail);
    }

    /// Whether rows read now are watched, `playing` being whether a Push is playing and not
    /// skipping.
    #[must_use]
    pub const fn now(self, playing: bool) -> bool {
        playing || self.tail
    }
}

/// A caption and when it came.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Held {
    /// The gateway's words.
    words: String,
    /// Its rank.
    rank: u8,
    /// When it came, or for the one on screen when it went up.
    since_us: u64,
}

/// One caption at a time.
#[derive(Clone, Debug)]
pub struct Narrator {
    rules: Rules,
    shown: Option<Held>,
    waiting: Vec<Held>,
    /// The captions that went up within `repeat_us`, each with when it went up; the one on
    /// screen among them.
    recent: Vec<Held>,
    unshown: [usize; 6],
}

impl Default for Narrator {
    fn default() -> Self {
        Narrator::new(RULES)
    }
}

impl Narrator {
    /// A narrator with nothing on screen.
    #[must_use]
    pub const fn new(rules: Rules) -> Narrator {
        Narrator {
            rules,
            shown: None,
            waiting: Vec::new(),
            recent: Vec::new(),
            unshown: [0; 6],
        }
    }

    /// The feed's rows came at `now_us`; `watching` is whether they are a watched Push's
    /// ([`Watching::now`]). Each row with a caption waits to be shown, ranked by its kind,
    /// unless it would say again what is on screen, waiting, or was shown within
    /// `repeat_us`.
    pub fn rows(&mut self, now_us: u64, rows: &[EventRow], watching: bool) {
        let repeat = self.rules.repeat_us;
        self.recent
            .retain(|held| !waited_at_least(now_us, held.since_us, repeat));
        for row in rows {
            let Some(words) = row.caption.as_ref() else {
                continue;
            };
            if !watching {
                self.count(Unshown::NotWatching);
                continue;
            }
            let rank = match row.told_at {
                Some(_) => Some(DIRECTOR.homecoming),
                None => rank_of(&row.kind),
            };
            let Some(rank) = rank else {
                self.count(Unshown::Unranked);
                continue;
            };
            if self
                .recent
                .iter()
                .chain(&self.waiting)
                .any(|held| held.words == *words)
            {
                self.count(Unshown::Repeated);
                continue;
            }
            self.waiting.push(Held {
                words: words.clone(),
                rank,
                since_us: now_us,
            });
        }
        while self.waiting.len() > self.rules.max_waiting {
            let Some(order) = self
                .waiting
                .iter()
                .enumerate()
                .min_by_key(|(order, held)| (held.rank, *order))
                .map(|(order, _)| order)
            else {
                break;
            };
            self.waiting.remove(order);
            self.count(Unshown::Crowded);
        }
    }

    /// The caption on screen as of `now_us`, or `None` for none; `watching` as for
    /// [`Narrator::rows`]. Once the watching stops, the screen clears and what waited is
    /// counted ([`Narrator::clear`]). The one on screen stays for `hold_us` unless a waiting
    /// one ranks higher; then the best waiting one (highest rank, then the earliest) goes
    /// up, and with nothing waiting the screen clears.
    pub fn caption(&mut self, now_us: u64, watching: bool) -> Option<&str> {
        if !watching {
            self.clear();
            return None;
        }
        let fresh = self.rules.fresh_us;
        let before = self.waiting.len();
        self.waiting
            .retain(|held| !waited_at_least(now_us, held.since_us, fresh));
        for _ in self.waiting.len()..before {
            self.count(Unshown::Stale);
        }
        let best = self
            .waiting
            .iter()
            .enumerate()
            .max_by_key(|(order, held)| (held.rank, core::cmp::Reverse(*order)))
            .map(|(order, held)| (order, held.rank));
        let held_long_enough = self
            .shown
            .as_ref()
            .is_none_or(|shown| waited_at_least(now_us, shown.since_us, self.rules.hold_us));
        let outranked = match (&self.shown, best) {
            (Some(shown), Some((_, rank))) => rank > shown.rank,
            _ => false,
        };
        if held_long_enough || outranked {
            self.shown = match best {
                Some((order, _)) => {
                    let mut next = self.waiting.remove(order);
                    next.since_us = now_us;
                    self.recent.push(next.clone());
                    Some(next)
                }
                None => None,
            };
        }
        self.shown.as_ref().map(|shown| shown.words.as_str())
    }

    /// The watching stopped (a skip, a new Lull or Push, a new match): nothing stays on
    /// screen, and each caption still waiting is counted as [`Unshown::Cleared`]. What was
    /// shown is still remembered for `repeat_us`, so a line is not said again just after.
    pub fn clear(&mut self) {
        self.shown = None;
        for _ in 0..self.waiting.len() {
            self.count(Unshown::Cleared);
        }
        self.waiting.clear();
    }

    /// How many captions went unshown, by reason, in [`Unshown::ALL`]'s order.
    #[must_use]
    pub const fn unshown(&self) -> [usize; 6] {
        self.unshown
    }

    /// Count one caption unshown for `why`.
    fn count(&mut self, why: Unshown) {
        if let Some(count) = self.unshown.get_mut(why.index()) {
            *count = count.saturating_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Narrator, Rules, Unshown, Watching};
    use crate::rig::{EventRow, Phase, Speaker};

    const RULES: Rules = Rules {
        hold_us: 1_000,
        fresh_us: 5_000,
        max_waiting: 2,
        repeat_us: 20_000,
    };

    fn row(kind: &str, caption: Option<&str>) -> EventRow {
        EventRow {
            clock: String::from("0:01"),
            at_ms: 1_000,
            kind: kind.to_owned(),
            text: String::from("the line"),
            speaker: Speaker::Event,
            at: None,
            caption: caption.map(str::to_owned),
            late: false,
            told_at: None,
        }
    }

    /// A homecoming's caption is shown whatever the kind of the row that carries it, and gives way
    /// at once to one of what is happening now.
    #[test]
    fn a_homecomings_caption_is_shown_below_every_live_one() {
        let mut narrator = Narrator::new(RULES);
        let mut home = row("loss_reported", Some("News came home to b_01."));
        home.late = true;
        home.told_at = Some([1, 2, 3]);
        narrator.rows(0, &[home], true);
        assert_eq!(narrator.caption(0, true), Some("News came home to b_01."));
        narrator.rows(1, &[row("unit_fabricated", Some("A raider is up."))], true);
        assert_eq!(narrator.caption(1, true), Some("A raider is up."));
    }

    /// One caption at a time: held for its time, outranked at once by a higher one, the
    /// next waiting one after it, and the screen clear once nothing waits.
    #[test]
    fn one_caption_is_held_and_a_higher_one_takes_its_place() {
        let mut narrator = Narrator::new(RULES);
        narrator.rows(
            0,
            &[
                row("structure_completed", Some("Your Sentry is up.")),
                row("unit_fabricated", None),
            ],
            true,
        );
        assert_eq!(narrator.caption(0, true), Some("Your Sentry is up."));
        narrator.rows(10, &[row("beacon_placed", Some("A beacon."))], true);
        assert_eq!(
            narrator.caption(500, true),
            Some("Your Sentry is up."),
            "held"
        );
        narrator.rows(
            600,
            &[row("commander_died", Some("Easy's commander has fallen."))],
            true,
        );
        assert_eq!(
            narrator.caption(600, true),
            Some("Easy's commander has fallen."),
            "a higher rank takes the screen at once"
        );
        assert_eq!(
            narrator.caption(1_600, true),
            Some("A beacon."),
            "then the one that waited"
        );
        assert_eq!(
            narrator.caption(2_600, true),
            None,
            "and nothing once none waits"
        );
    }

    /// A caption outside a watched Push, of a kind with no rank, past its freshness, past
    /// the waiting room or waiting when the watching stops is counted by why, never shown.
    #[test]
    fn an_unshown_caption_is_counted_by_why() {
        let mut narrator = Narrator::new(RULES);
        narrator.rows(0, &[row("unit_destroyed", Some("Down."))], false);
        narrator.rows(0, &[row("push_started", Some("Odd."))], true);
        narrator.rows(
            0,
            &[
                row("unit_destroyed", Some("One.")),
                row("unit_fabricated", Some("Weak.")),
                row("unit_destroyed", Some("Two.")),
            ],
            true,
        );
        assert_eq!(narrator.caption(10_000, true), None, "all of them old news");
        narrator.rows(
            10_000,
            &[
                row("unit_destroyed", Some("Three.")),
                row("unit_destroyed", Some("Four.")),
            ],
            true,
        );
        assert_eq!(narrator.caption(10_000, true), Some("Three."));
        assert_eq!(
            narrator.caption(10_100, false),
            None,
            "a skip clears the screen"
        );
        let [not_watching, unranked, stale, crowded, cleared, repeated] = narrator.unshown();
        assert_eq!(
            (not_watching, unranked, stale, crowded, cleared, repeated),
            (1, 1, 2, 1, 1, 0),
            "{:?}",
            Unshown::ALL
        );
    }

    /// The same words are not said twice running: not while they are on screen, not while
    /// they wait, and not within `repeat_us` of going up, a skip between included; past the
    /// window they may be said again, and other words are never held back by them.
    #[test]
    fn the_same_words_are_not_said_twice_running() {
        let mut narrator = Narrator::new(RULES);
        let down = || row("unit_destroyed", Some("Your Sentry downed Easy's Raider."));
        narrator.rows(0, &[down(), down()], true);
        assert_eq!(
            narrator.caption(0, true),
            Some("Your Sentry downed Easy's Raider.")
        );
        narrator.rows(100, &[down()], true);
        narrator.rows(
            200,
            &[row(
                "structure_destroyed",
                Some("Easy's Generator is destroyed."),
            )],
            true,
        );
        assert_eq!(
            narrator.caption(1_200, true),
            Some("Easy's Generator is destroyed."),
            "other words still come"
        );
        assert_eq!(
            narrator.caption(2_300, true),
            None,
            "the repeats never wait"
        );
        narrator.clear();
        narrator.rows(5_000, &[down()], true);
        assert_eq!(
            narrator.caption(5_000, true),
            None,
            "nor are they said again just after a skip"
        );
        narrator.rows(20_000, &[down()], true);
        assert_eq!(
            narrator.caption(20_000, true),
            Some("Your Sentry downed Easy's Raider."),
            "past the window the words may come again"
        );
        let [.., repeated] = narrator.unshown();
        assert_eq!(repeated, 3, "{:?}", narrator.unshown());
    }

    /// The rows of a Push's last ticks are read after the phase moved on: a Push left while
    /// it was watched is still watched in its recap or at the match's end, and its last
    /// caption is shown; one left while skipping is not; a new Lull or Push ends the tail.
    #[test]
    fn a_watched_pushs_last_rows_are_watched_after_it_ends() {
        let mut watching = Watching::default();
        watching.changed(Phase::Push, false);
        assert!(watching.now(true) && !watching.now(false));
        watching.changed(Phase::Ended, true);
        assert!(watching.now(false), "the match ended in a watched Push");
        let mut narrator = Narrator::new(RULES);
        narrator.rows(
            0,
            &[row("match_ended", Some("The match is over. You won."))],
            watching.now(false),
        );
        assert_eq!(
            narrator.caption(0, watching.now(false)),
            Some("The match is over. You won.")
        );
        watching.changed(Phase::Lull, false);
        assert!(!watching.now(false), "a new Lull ends the tail");
        watching.changed(Phase::Push, false);
        watching.changed(Phase::Recap, false);
        assert!(!watching.now(false), "a skipped Push has no watched tail");
        watching.changed(Phase::Push, false);
        watching.changed(Phase::Recap, true);
        watching.changed(Phase::Ended, false);
        assert!(
            watching.now(false),
            "a recap that gives way to the end keeps the tail"
        );
    }
}
