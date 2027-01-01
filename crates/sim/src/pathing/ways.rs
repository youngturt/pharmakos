// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a unit holds of its way that its route does not say (M7's
//! `sense1c-walk`; `docs/design/sensing.md`, section 5): the borders it takes
//! for closed, since when it is shut in, and whether it has learnt anything
//! since it last asked; and whose turn it is to look for a way round.
//!
//! All four are state: hashed ([`Ways::encode`]) and saved
//! ([`Ways::parts`]), each in a room the world states once, a row a unit. What
//! the unit learnt of the ground itself is [`crate::ground`]'s.

use crate::encoding::Enc;
use crate::pathing::clusters::Clusters;
use crate::reserved::Reserved;

/// The tick of a unit that is not shut in.
const NEVER: u32 = u32::MAX;

/// The bits of a word of closed borders.
const WORD: u32 = u64::BITS;

/// The borders one unit takes for closed, numbered as
/// [`Clusters::border_between`] numbers them.
///
/// [`Clusters::border_between`]: crate::pathing::clusters::Clusters::border_between
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Closed<'a> {
    words: &'a [u64],
}

impl Closed<'_> {
    /// None.
    pub const NONE: Closed<'static> = Closed { words: &[] };

    /// The borders whose bits `words` sets, as [`close_all_past`] fills it.
    pub(crate) const fn of(words: &[u64]) -> Closed<'_> {
        Closed { words }
    }

    /// Whether the border numbered `border` is one.
    #[must_use]
    pub fn holds(self, border: u32) -> bool {
        let (word, bit) = split(border);
        self.words.get(word).is_some_and(|word| word & bit != 0)
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_none(self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }
}

/// Where the bit of `border` lies: its word, and itself.
fn split(border: u32) -> (usize, u64) {
    (
        crate::math::index::row(border.div_euclid(WORD)),
        1 << border.rem_euclid(WORD),
    )
}

/// How the units came to their ways, since the world was made or restored.
/// Diagnostic: never hashed or saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WaysCounts {
    /// Steps the ground refused.
    pub refused: u64,
    /// Searches for a way round that ran.
    pub looks: u64,
    /// Those that found one.
    pub found: u64,
    /// Borders taken for closed.
    pub closed: u64,
    /// Steps refused to a unit with no room for what they taught it.
    pub no_room: u64,
    /// Times a unit came to be shut in.
    pub shut_in: u64,
    /// The most ticks a unit stood waiting for its search.
    pub longest_wait: u32,
}

/// What a snapshot carries of [`Ways`]: a row for each thing that is not as a
/// unit with nothing in its way has it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct WaysParts {
    /// Each closed border, as a unit row and a border, ascending.
    pub closed: Vec<(u32, u32)>,
    /// Each unit shut in and the tick it came to be, ascending.
    pub shut: Vec<(u32, u32)>,
    /// Each unit that has learnt something since it last asked, ascending.
    pub news: Vec<u32>,
    /// For each seat, the unit row its next search is looked for from.
    pub next: Vec<u32>,
}

/// Every unit's ways (see the module docs).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ways {
    /// How many borders the map has.
    borders: u32,
    /// The closed borders, a bit a border, unit by unit.
    closed: Reserved<u64>,
    /// The tick each unit came to be shut in, or [`NEVER`].
    shut: Reserved<u32>,
    /// Whether each unit has learnt of ground that stands otherwise than it
    /// knew since it last asked for a way.
    news: Reserved<bool>,
    /// For each seat, the unit row its next search is looked for from.
    next: Reserved<u32>,
    /// The units shut in for the first time on this tick, each at most twice:
    /// once for want of a way round and once for want of a route.
    shut_now: Reserved<u32>,
    /// The tick each unit began to wait for its search, for
    /// [`WaysCounts::longest_wait`].
    since: Reserved<u32>,
    counts: WaysCounts,
}

impl Ways {
    /// The closed borders' tag in the hash, after the grounds' 43
    /// ([`crate::ground::GroundTables::GROUP_HASH_TAG`]).
    pub const CLOSED_HASH_TAG: u8 = 44;
    /// The shut-in units' tag.
    pub const SHUT_HASH_TAG: u8 = 45;
    /// The tag of the units with news.
    pub const NEWS_HASH_TAG: u8 = 46;
    /// The seats' places' tag.
    pub const NEXT_HASH_TAG: u8 = 47;

    /// The ways of `units` unit rows and `seats` seats on a map of `borders`
    /// borders, with nothing in anybody's way.
    #[must_use]
    pub fn new(borders: u32, units: u32, seats: u32) -> Ways {
        let units = crate::math::index::row(units);
        let seats = crate::math::index::row(seats);
        let words = units.saturating_mul(words_of(borders));
        let mut ways = Ways {
            borders,
            closed: Reserved::with_capacity(words),
            shut: Reserved::with_capacity(units),
            news: Reserved::with_capacity(units),
            next: Reserved::with_capacity(seats),
            shut_now: Reserved::with_capacity(units.saturating_mul(2)),
            since: Reserved::with_capacity(units),
            counts: WaysCounts::default(),
        };
        ways.closed.resize(words, 0);
        ways.shut.resize(units, NEVER);
        ways.news.resize(units, false);
        ways.next.resize(seats, 0);
        ways.since.resize(units, 0);
        ways
    }

    /// How many borders the map has.
    #[must_use]
    pub const fn borders(&self) -> u32 {
        self.borders
    }

    /// The borders unit row `unit` takes for closed.
    #[must_use]
    pub fn closed(&self, unit: u32) -> Closed<'_> {
        // E7: rule: a unit off the table takes no border for closed
        let words = self.closed.get(self.span(unit)).unwrap_or(&[]);
        Closed { words }
    }

    /// The words of unit row `unit`.
    fn span(&self, unit: u32) -> core::ops::Range<usize> {
        let words = words_of(self.borders);
        let low = crate::math::index::row(unit).saturating_mul(words);
        low..low.saturating_add(words)
    }

    /// Unit row `unit` takes `border` for closed.
    pub(crate) fn close(&mut self, unit: u32, border: u32) {
        let (word, bit) = split(border);
        let span = self.span(unit);
        if border < self.borders
            && let Some(held) = self.closed.get_mut(span).and_then(|own| own.get_mut(word))
        {
            *held |= bit;
            self.counts.closed = self.counts.closed.saturating_add(1);
        }
    }

    /// Unit row `unit` takes no border for closed any more.
    pub(crate) fn open(&mut self, unit: u32) {
        let span = self.span(unit);
        if let Some(own) = self.closed.get_mut(span) {
            own.fill(0);
        }
    }

    /// Whether unit row `unit` has learnt anything since it last asked.
    #[must_use]
    pub fn has_news(&self, unit: u32) -> bool {
        self.news.get(crate::math::index::row(unit)) == Some(&true)
    }

    /// Unit row `unit` has learnt something, or with `false` has asked.
    pub(crate) fn set_news(&mut self, unit: u32, news: bool) {
        if let Some(slot) = self.news.get_mut(crate::math::index::row(unit)) {
            *slot = news;
        }
    }

    /// The tick unit row `unit` was last found shut in on, until it is let out.
    #[must_use]
    pub fn shut_since(&self, unit: u32) -> Option<u32> {
        let since = self.shut.get(crate::math::index::row(unit)).copied()?;
        (since != NEVER).then_some(since)
    }

    /// Unit row `unit` is shut in on tick `now`: said once, until it is let out.
    pub(crate) fn shut_in(&mut self, unit: u32, now: u32) {
        let Some(slot) = self.shut.get_mut(crate::math::index::row(unit)) else {
            return;
        };
        if *slot == NEVER {
            self.shut_now.push(unit);
        }
        *slot = now;
        self.counts.shut_in = self.counts.shut_in.saturating_add(1);
    }

    /// Unit row `unit` is shut in no longer.
    pub(crate) fn let_out(&mut self, unit: u32) {
        if let Some(slot) = self.shut.get_mut(crate::math::index::row(unit)) {
            *slot = NEVER;
        }
    }

    /// The units shut in for the first time on this tick.
    #[must_use]
    pub fn shut_now(&self) -> &[u32] {
        &self.shut_now
    }

    /// Empty what one tick says to itself.
    pub(crate) fn begin_tick(&mut self) {
        self.shut_now.clear();
    }

    /// Unit row `unit` is somebody else's, or nobody's.
    pub(crate) fn reset(&mut self, unit: u32) {
        self.open(unit);
        self.set_news(unit, false);
        self.let_out(unit);
    }

    /// The unit row the next search of the seat in seat row `seat` is looked for
    /// from.
    #[must_use]
    pub fn next(&self, seat: usize) -> u32 {
        // E7: rule: a seat the match has not got starts at the first row
        self.next.get(seat).copied().unwrap_or(0)
    }

    /// The seat in seat row `seat` looks from `unit` on next.
    pub(crate) fn set_next(&mut self, seat: usize, unit: u32) {
        if let Some(slot) = self.next.get_mut(seat) {
            *slot = unit;
        }
    }

    /// What was counted.
    #[must_use]
    pub const fn counts(&self) -> WaysCounts {
        self.counts
    }

    /// A step was refused to unit row `unit` on tick `now`; `room` whether it had
    /// room for what that taught it.
    pub(crate) fn count_refused(&mut self, unit: u32, now: u32, room: bool) {
        self.counts.refused = self.counts.refused.saturating_add(1);
        if !room {
            self.counts.no_room = self.counts.no_room.saturating_add(1);
        }
        self.begin_waiting(unit, now);
    }

    /// Unit row `unit` waits for its search from tick `now` on.
    pub(crate) fn begin_waiting(&mut self, unit: u32, now: u32) {
        if let Some(slot) = self.since.get_mut(crate::math::index::row(unit)) {
            *slot = now;
        }
    }

    /// A search ran for unit row `unit` on tick `now`, and found a way or did
    /// not.
    pub(crate) fn count_look(&mut self, unit: u32, now: u32, found: bool) {
        self.counts.looks = self.counts.looks.saturating_add(1);
        if found {
            self.counts.found = self.counts.found.saturating_add(1);
        }
        let since = self.since.get(crate::math::index::row(unit));
        let waited = since.map_or(0, |since| now.saturating_sub(*since));
        self.counts.longest_wait = self.counts.longest_wait.max(waited);
    }

    /// Every closed border, unit by unit, ascending.
    fn closed_rows(&self) -> impl Iterator<Item = (u32, u32)> {
        let words = words_of(self.borders).max(1);
        (0_u32..)
            .zip(self.closed.chunks(words))
            .filter(|(_, own)| own.iter().any(|word| *word != 0))
            .flat_map(|(unit, own)| {
                let closed = Closed { words: own };
                (0..self.borders)
                    .filter(move |border| closed.holds(*border))
                    .map(move |border| (unit, border))
            })
    }

    /// Every unit shut in and the tick it came to be, ascending.
    fn shut_rows(&self) -> impl Iterator<Item = (u32, u32)> {
        (0_u32..)
            .zip(self.shut.iter().copied())
            .filter(|(_, since)| *since != NEVER)
    }

    /// Every unit with news, ascending.
    fn news_rows(&self) -> impl Iterator<Item = u32> {
        (0_u32..)
            .zip(self.news.iter())
            .filter(|(_, news)| **news)
            .map(|(unit, _)| unit)
    }

    /// Append the ways to the canonical encoding, each part only where it holds
    /// something, so a match in which nobody met what it did not expect hashes
    /// as it did without them.
    pub fn encode(&self, enc: &mut Enc) {
        block(enc, Self::CLOSED_HASH_TAG, || self.closed_rows(), pair);
        block(enc, Self::SHUT_HASH_TAG, || self.shut_rows(), pair);
        block(enc, Self::NEWS_HASH_TAG, || self.news_rows(), Enc::u32);
        if self.next.iter().any(|unit| *unit != 0) {
            enc.u8(Self::NEXT_HASH_TAG);
            for unit in &self.next {
                enc.u32(*unit);
            }
        }
    }

    /// Everything a snapshot carries.
    #[must_use]
    pub fn parts(&self) -> WaysParts {
        WaysParts {
            closed: self.closed_rows().collect(),
            shut: self.shut_rows().collect(),
            news: self.news_rows().collect(),
            next: self.next.to_vec(),
        }
    }

    /// Lay `parts` over ways that hold nothing, in a world of `units` unit rows
    /// on tick `now`. `false`, and nothing laid, where no run writes them: a row
    /// out of order or twice, a unit past the table, a border the map has not
    /// got, a tick still to come, or a place for another number of seats.
    #[must_use]
    pub fn restore(&mut self, parts: &WaysParts, units: u32, now: u32) -> bool {
        let ascending = parts.closed.is_sorted_by(|a, b| a < b)
            && parts.shut.is_sorted_by(|(a, _), (b, _)| a < b)
            && parts.news.is_sorted_by(|a, b| a < b);
        let inside = parts
            .closed
            .iter()
            .all(|(unit, border)| *unit < units && *border < self.borders)
            && parts
                .shut
                .iter()
                .all(|(unit, since)| *unit < units && *since <= now && *since != NEVER)
            && parts.news.iter().all(|unit| *unit < units);
        let seats =
            parts.next.len() == self.next.len() && parts.next.iter().all(|unit| *unit <= units);
        let fits = crate::math::index::row(units) <= self.shut.len();
        if !(ascending && inside && seats && fits) {
            return false;
        }
        for (unit, border) in &parts.closed {
            self.close(*unit, *border);
        }
        for (unit, since) in &parts.shut {
            if let Some(slot) = self.shut.get_mut(crate::math::index::row(*unit)) {
                *slot = *since;
            }
        }
        for unit in &parts.news {
            self.set_news(*unit, true);
        }
        for (slot, unit) in self.next.iter_mut().zip(&parts.next) {
            *slot = *unit;
        }
        self.since.fill(now);
        self.counts = WaysCounts::default();
        true
    }
}

/// Write `rows` as a block of the canonical encoding: `tag`, how many, and
/// each; nothing where there is none.
fn block<T, I: Iterator<Item = T>>(
    enc: &mut Enc,
    tag: u8,
    rows: impl Fn() -> I,
    write: impl Fn(&mut Enc, T),
) {
    let count = rows().fold(0_u32, |count, _| count.saturating_add(1));
    if count > 0 {
        enc.u8(tag);
        enc.len(count);
        for row in rows() {
            write(enc, row);
        }
    }
}

/// Two numbers of a row.
fn pair(enc: &mut Enc, (unit, value): (u32, u32)) {
    enc.u32(unit);
    enc.u32(value);
}

/// Set in `words` every border of a cluster that `is_past` says yes to, by its lowest and
/// its highest column, and no other: a search on them stays among the rest.
pub(crate) fn close_all_past(
    clusters: &Clusters,
    words: &mut Reserved<u64>,
    is_past: impl Fn([i32; 2], [i32; 2]) -> bool,
) {
    words.clear();
    words.resize(words_of(clusters.border_count()), 0);
    let last = clusters.size().saturating_sub(1);
    for cluster in 0..clusters.cluster_count() {
        let (cx, cy) = clusters.cluster_coord(cluster);
        let low = [cx, cy].map(|side| side.saturating_mul(clusters.size()));
        if !is_past(low, low.map(|side| side.saturating_add(last))) {
            continue;
        }
        let beside = [(cx - 1, cy), (cx + 1, cy), (cx, cy - 1), (cx, cy + 1)];
        for other in beside
            .into_iter()
            .filter_map(|(x, y)| clusters.cluster_index(x, y))
        {
            let (Ok(a), Ok(b)) = (u16::try_from(cluster), u16::try_from(other)) else {
                continue;
            };
            for border in clusters.borders_between(a, b).into_iter().flatten() {
                let (word, bit) = split(border);
                if let Some(word) = words.get_mut(word) {
                    *word |= bit;
                }
            }
        }
    }
}

/// The words a unit's bits take on a map of `borders` borders.
pub(crate) fn words_of(borders: u32) -> usize {
    crate::math::index::row(borders.div_ceil(WORD))
}

#[cfg(test)]
mod tests {
    use super::{NEVER, Ways, WaysParts};
    use crate::encoding::Enc;

    const BORDERS: u32 = 264;

    fn bytes(ways: &Ways) -> Vec<u8> {
        let mut enc = Enc::with_capacity(64);
        ways.encode(&mut enc);
        enc.body().to_vec()
    }

    fn told() -> WaysParts {
        WaysParts {
            closed: vec![(1, 0), (1, 263), (3, 64)],
            shut: vec![(1, 40), (3, 0)],
            news: vec![0, 3],
            next: vec![2, 4],
        }
    }

    /// Ways laid from their parts are the ones they came from, by their bytes in
    /// the hash and by their parts; and each part is in the hash.
    #[test]
    fn the_ways_go_round_and_each_part_is_hashed() {
        let empty = Ways::new(BORDERS, 4, 2);
        assert!(bytes(&empty).is_empty(), "nothing met, nothing hashed");
        let mut ways = empty.clone();
        assert!(ways.restore(&told(), 4, 40));
        assert_eq!(ways.parts(), told());
        assert!(ways.closed(1).holds(263) && !ways.closed(1).holds(262));
        assert!(ways.closed(0).is_none());
        let whole = bytes(&ways);
        ways.open(1);
        ways.open(3);
        let mut parts = told();
        parts.closed.clear();
        assert_eq!(ways.parts(), parts);
        assert_ne!(bytes(&ways), whole);
        ways.let_out(1);
        ways.let_out(3);
        ways.set_news(0, false);
        ways.set_news(3, false);
        ways.set_next(0, 0);
        ways.set_next(1, 0);
        assert!(bytes(&ways).is_empty());
    }

    /// Parts no run writes are refused, and nothing of them laid.
    #[test]
    fn parts_no_run_writes_are_refused() {
        type Bend = fn(&mut WaysParts);
        let bends: [(&str, Bend); 9] = [
            ("a border past the map", |p| p.closed.push((3, BORDERS))),
            ("a border twice", |p| p.closed.push((3, 64))),
            ("borders out of order", |p| p.closed.reverse()),
            ("a closed border of no unit", |p| p.closed.push((4, 0))),
            ("a unit shut in twice", |p| p.shut.push((3, 9))),
            ("a tick to come", |p| p.shut = vec![(1, 41)]),
            ("the tick of none", |p| p.shut = vec![(1, NEVER)]),
            ("news of no unit", |p| p.news.push(4)),
            ("a place for a seat too many", |p| p.next.push(0)),
        ];
        for (what, bend) in bends {
            let mut parts = told();
            bend(&mut parts);
            let mut ways = Ways::new(BORDERS, 4, 2);
            assert!(!ways.restore(&parts, 4, 40), "{what}");
            assert_eq!(ways, Ways::new(BORDERS, 4, 2), "{what}");
        }
    }

    /// A unit shut in is told of once, until something lets it out.
    #[test]
    fn a_unit_shut_in_is_told_of_once() {
        let mut ways = Ways::new(BORDERS, 2, 1);
        ways.shut_in(1, 5);
        ways.shut_in(1, 9);
        assert_eq!((ways.shut_now(), ways.shut_since(1)), (&[1][..], Some(9)));
        ways.begin_tick();
        ways.shut_in(1, 12);
        assert!(ways.shut_now().is_empty());
        ways.let_out(1);
        ways.shut_in(1, 13);
        assert_eq!(ways.shut_now(), [1]);
    }
}
