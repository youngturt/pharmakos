// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whether two columns near each other are joined, over heights laid on a
//! seat's surface but not joined into its graph (M7's `sense1c-walk`).
//!
//! A drone of a group its seat does not hear from asks this of every place it
//! may stand on, over the ground it knows ([`crate::world`] lays it). Joining
//! the whole graph again for each such drone costs some 0.4 ms, so the two
//! columns are searched from instead, a column of each side in turn, each
//! towards the other. The searches meet, or the smaller side runs out, which is
//! soon where a wall or a pit shuts it in. A search that leaves the square of
//! [`SIDE`] columns about the two stops at its edge.
//!
//! What the searches found is kept while the ground stays laid ([`Joins`]), so
//! ground that is shut in is gone over once, however many places beyond it are
//! asked of.

use crate::math::index;
use crate::pathing::surface::{NEIGHBOURS, Node, Surface};
use crate::reserved::Reserved;
use core::sync::atomic::{AtomicU32, Ordering};

/// How wide the square about the two columns is, in columns: nearly three
/// clusters, as the look round's ([`crate::pathing::look`]), and no wider than
/// what a search keeps of it, which stands on the stack, allows.
const SIDE: i32 = 90;

/// The columns of the square.
const CELLS: usize = 90 * 90;

/// The words of one bit a column.
const WORDS: usize = CELLS.div_ceil(64);

/// How two columns stand to each other in the square about them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Meeting {
    /// A way joins them.
    Joined,
    /// None does: one of them is shut in.
    Apart,
    /// Each has a way out of the square, to these columns.
    Out(Node, Node),
}

/// No column.
const NONE: u32 = u32::MAX;

/// In [`Joins::past`]: the part has no way out of it.
const SHUT: u32 = u32::MAX - 1;

/// A word written through a shared borrow: a question is asked of a world that
/// is only read.
#[derive(Debug)]
struct Word(AtomicU32);

impl Word {
    const fn new(value: u32) -> Word {
        Word(AtomicU32::new(value))
    }

    fn get(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }

    fn set(&self, value: u32) {
        self.0.store(value, Ordering::Relaxed);
    }
}

impl Clone for Word {
    fn clone(&self) -> Word {
        Word::new(self.get())
    }
}

impl PartialEq for Word {
    fn eq(&self, other: &Word) -> bool {
        self.get() == other.get()
    }
}

impl Eq for Word {}

/// What the searches over one laid ground have found: parts of it, each a set of
/// columns joined to each other, and how far each was searched. Derived from the
/// ground laid, and empty when none is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Joins {
    /// By column, one nearer the column that names its part, that one itself,
    /// or [`NONE`] where no search has been.
    up: Reserved<Word>,
    /// By the column that names a part: a column past a square's edge that it
    /// has a way to, [`SHUT`], or [`NONE`] where neither is known.
    past: Reserved<Word>,
    /// The columns searches have been to, the first `count` of them.
    been: Reserved<Word>,
    count: Word,
}

impl Default for Joins {
    /// With room for a map of no columns.
    fn default() -> Joins {
        Joins::new(0)
    }
}

impl Joins {
    /// Room for every one of a map's `columns`.
    pub(crate) fn new(columns: u32) -> Joins {
        let room = index::row(columns);
        Joins {
            up: vec![Word::new(NONE); room].into(),
            past: vec![Word::new(NONE); room].into(),
            been: vec![Word::new(NONE); room].into(),
            count: Word::new(0),
        }
    }

    /// Forget all of it: the ground is laid otherwise.
    pub(crate) fn clear(&mut self) {
        for been in self.been.iter().take(index::row(self.count.get())) {
            let column = index::row(been.get());
            for words in [&self.up, &self.past] {
                if let Some(word) = words.get(column) {
                    word.set(NONE);
                }
            }
            been.set(NONE);
        }
        self.count.set(0);
    }

    /// The column that names the part `node` is in, or `None` where no search
    /// has been.
    fn part_of(&self, node: Node) -> Option<Node> {
        let up = |node: Node| self.up.get(index::row(node)).map(Word::get);
        let mut at = node;
        loop {
            let next = up(at).filter(|next| *next != NONE)?;
            if next == at {
                return Some(at);
            }
            // The next question's way there is half as long.
            let beyond = up(next)?;
            if let Some(word) = self.up.get(index::row(at)) {
                word.set(beyond);
            }
            at = next;
        }
    }

    /// Put `node`, where no search has been, in the part `part` names; its own
    /// where that is `node`.
    fn put(&self, node: Node, part: Node) {
        if let Some(word) = self.up.get(index::row(node)) {
            word.set(part);
        }
        let count = self.count.get();
        if let Some(slot) = self.been.get(index::row(count)) {
            slot.set(node);
            self.count.set(count.saturating_add(1));
        }
    }

    /// The part of `node`, begun if no search has been there.
    fn begin(&self, node: Node) -> Node {
        self.part_of(node).unwrap_or_else(|| {
            self.put(node, node);
            node
        })
    }

    /// How far the part `part` names was searched.
    fn past(&self, part: Node) -> u32 {
        // E7: rule: a column off the map names no part, so nothing is known of it
        self.past.get(index::row(part)).map_or(NONE, Word::get)
    }

    fn set_past(&self, part: Node, to: u32) {
        if let Some(word) = self.past.get(index::row(part)) {
            word.set(to);
        }
    }

    /// The parts `one` and `other` name are one, which `one` names.
    fn unite(&self, one: Node, other: Node) {
        if let Some(word) = self.up.get(index::row(other)) {
            word.set(one);
        }
        if self.past(one) == NONE {
            self.set_past(one, self.past(other));
        }
    }
}

/// How `a` and `b` stand to each other over `surface`'s heights, and the
/// columns searched to find out. `joins` holds what earlier questions over the
/// same heights found, has room for the map, and learns what this one does.
pub(crate) fn meeting(surface: &Surface, joins: &Joins, a: Node, b: Node) -> (Meeting, usize) {
    if !surface.walkable(a) || !surface.walkable(b) {
        return (Meeting::Apart, 0);
    }
    let (ours, theirs) = (joins.begin(a), joins.begin(b));
    if ours == theirs {
        return (Meeting::Joined, 0);
    }
    if joins.past(ours) == SHUT || joins.past(theirs) == SHUT {
        return (Meeting::Apart, 0);
    }
    let ((ax, ay), (bx, by)) = (surface.coord_of(a), surface.coord_of(b));
    let low = |a: i32, b: i32| {
        a.saturating_add(b)
            .div_euclid(2)
            .saturating_sub(SIDE.div_euclid(2))
    };
    let square = [low(ax, bx), low(ay, by)];
    let (Some(from_a), Some(from_b)) = (cell_of(surface, square, a), cell_of(surface, square, b))
    else {
        // Too far from each other for one square.
        return (Meeting::Out(a, b), 0);
    };
    let known = |part: Node| Some(joins.past(part)).filter(|past| *past != NONE);
    let (mut left, mut right) = (known(ours), known(theirs));
    let (mut ours, mut theirs) = (Search::new(a, b, from_a), Search::new(b, a, from_b));
    let mut searched: usize = 0;
    loop {
        for (search, out) in [(&mut ours, &mut left), (&mut theirs, &mut right)] {
            if out.is_some() {
                continue;
            }
            searched = searched.saturating_add(1);
            match search.step(surface, joins, square) {
                Step::On => {}
                Step::Past(column) => *out = Some(column),
                Step::Met => return (Meeting::Joined, searched),
                Step::Ended => return (Meeting::Apart, searched),
            }
        }
        if let (Some(left), Some(right)) = (left, right) {
            return (Meeting::Out(left, right), searched);
        }
    }
}

/// What a search did with the column it took.
enum Step {
    /// It goes on.
    On,
    /// It left the square, to this column.
    Past(Node),
    /// It reached the part the other column is in.
    Met,
    /// It had none left to take.
    Ended,
}

/// The search from one of the two columns, towards the other.
struct Search {
    from: Node,
    /// Where the other one stands.
    towards: Node,
    /// The columns reached and not taken yet, by their number in the square.
    /// Each is put in once, so there is room for every one.
    waiting: [u16; CELLS],
    count: usize,
    /// The columns reached, a bit each.
    reached: [u64; WORDS],
}

impl Search {
    /// The search from the column `from`, `cell` of the square.
    fn new(from: Node, towards: Node, cell: u16) -> Search {
        let mut search = Search {
            from,
            towards,
            waiting: [0; CELLS],
            count: 0,
            reached: [0; WORDS],
        };
        search.reach(cell);
        search
    }

    /// Put `cell` with the columns that wait, unless it was reached before.
    fn reach(&mut self, cell: u16) {
        let (word, bit) = place(cell);
        if let Some(held) = self.reached.get_mut(word)
            && *held & bit == 0
        {
            *held |= bit;
            if let Some(slot) = self.waiting.get_mut(self.count) {
                *slot = cell;
                self.count = self.count.saturating_add(1);
            }
        }
    }

    /// Take the column reached last, and reach the columns beside it, the
    /// nearest to the other side last. Each is in this side's part from then on,
    /// with the part it was in, and that part's way out is this one's.
    fn step(&mut self, surface: &Surface, joins: &Joins, square: [i32; 2]) -> Step {
        let ours = joins.begin(self.from);
        let last = self.count.checked_sub(1);
        let Some((last, cell)) = last.zip(last.and_then(|last| self.waiting.get(last).copied()))
        else {
            joins.set_past(ours, SHUT);
            return Step::Ended;
        };
        self.count = last;
        let Some(node) = node_of(surface, square, cell) else {
            return Step::On;
        };
        let theirs = joins.begin(self.towards);
        let mut beside = [(i32::MIN, 0); NEIGHBOURS.len()];
        for (k, slot) in beside.iter_mut().enumerate() {
            let Some((next, _)) = surface.neighbour(node, k) else {
                continue;
            };
            let Some(cell) = cell_of(surface, square, next) else {
                joins.set_past(ours, next);
                return Step::Past(next);
            };
            match joins.part_of(next) {
                None => joins.put(next, ours),
                Some(part) if part == ours => {}
                Some(part) => {
                    joins.unite(ours, part);
                    if part == theirs {
                        return Step::Met;
                    }
                    let known = joins.past(ours);
                    if known != NONE {
                        return Step::Past(known);
                    }
                }
            }
            *slot = (surface.heuristic(next, self.towards), cell);
        }
        // item 62: the key ends in the column, so two that tie are one.
        beside.sort_unstable_by_key(|(far, cell)| (core::cmp::Reverse(*far), *cell));
        for (far, cell) in beside {
            if far != i32::MIN {
                self.reach(cell);
            }
        }
        Step::On
    }
}

/// The number of `node` in the square whose lowest corner is at `square`.
fn cell_of(surface: &Surface, square: [i32; 2], node: Node) -> Option<u16> {
    let (x, y) = surface.coord_of(node);
    let [x0, y0] = square;
    let inside = |v: i32| (0..SIDE).contains(&v).then_some(v);
    let (x, y) = (inside(x.saturating_sub(x0))?, inside(y.saturating_sub(y0))?);
    u16::try_from(y.saturating_mul(SIDE).saturating_add(x)).ok()
}

/// The column with the number `cell` in the square.
fn node_of(surface: &Surface, square: [i32; 2], cell: u16) -> Option<Node> {
    let [x0, y0] = square;
    let cell = i32::from(cell);
    surface.node_of(
        x0.saturating_add(cell.rem_euclid(SIDE)),
        y0.saturating_add(cell.div_euclid(SIDE)),
    )
}

/// The word that holds a column's bit, and the bit.
fn place(cell: u16) -> (usize, u64) {
    (usize::from(cell >> 6), 1 << (cell & 63))
}

#[cfg(test)]
mod tests {
    use super::{Joins, Meeting, meeting};
    use crate::pathing::graph_for;

    /// Columns pulled up and pushed down all over a map, a search of any two of
    /// them answers as the graph of the same ground does, the first that is asked
    /// and with all the earlier ones' findings kept.
    #[test]
    fn two_columns_meet_where_the_graph_joins_them() {
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        let rules = crate::rules::RulesTable::load(&path)
            .unwrap_or_else(|error| panic!("it loads: {error:?}"));
        let world = crate::world::World::new(&crate::world::WorldConfig {
            match_seed: crate::DETERMINISM_MATCH_SEED,
            seats: 2,
            rules,
            match_settings: crate::runner::MatchSettings::default(),
        })
        .unwrap_or_else(|error| panic!("a world: {error:?}"));
        let mut surface = world.surface().clone();
        let graph = world.graph(crate::tables::SeatId::new(0));
        let shape = graph.map(|graph| graph.clusters.shape());
        let shape = shape.unwrap_or_else(|| panic!("a seat's graph"));
        let mut draw = 0x5E77_1E03_u64;
        let mut below = |limit: i32| {
            draw ^= draw << 13;
            draw ^= draw >> 7;
            draw ^= draw << 17;
            let of = u64::try_from(limit).unwrap_or(1);
            i32::try_from(draw.rem_euclid(of)).unwrap_or(0)
        };
        for _ in 0..40_000 {
            let node = surface.node_of(below(384), below(384));
            let Some(node) = node else { continue };
            let top = surface.top(node).saturating_add(below(7) - 3);
            surface.set_top(node, i16::try_from(top).unwrap_or(-1));
        }
        let (clusters, _) = graph_for(&surface, shape).unwrap_or_else(|| panic!("a graph"));
        let mut counts = [0; 3];
        let columns = surface.node_count();
        let (mut fresh, kept) = (Joins::new(columns), Joins::new(columns));
        let mut work = [0; 2];
        for n in 0..20_000 {
            let [x, y] = [below(384), below(384)];
            // Near each other, and near two edges of the square.
            let far = if n % 2 == 0 { 30 } else { 88 };
            let [dx, dy] = [far, far].map(|far| below(2 * far + 1) - far);
            let ends = surface.node_of(x, y).zip(surface.node_of(x + dx, y + dy));
            let Some((a, b)) = ends else { continue };
            let joined = clusters.connected(&surface, a, b);
            fresh.clear();
            for (joins, work) in [&fresh, &kept].into_iter().zip(&mut work) {
                let (met, searched) = meeting(&surface, joins, a, b);
                *work += searched;
                let (at, said) = match met {
                    Meeting::Joined => (0, true),
                    Meeting::Apart => (1, false),
                    Meeting::Out(a, b) => (2, clusters.connected(&surface, a, b)),
                };
                if let Some(count) = counts.get_mut(at) {
                    *count += 1;
                }
                assert_eq!(said, joined, "{met:?} from {x}, {y} by {dx}, {dy}");
            }
        }
        println!("{counts:?} answers, {work:?} columns searched");
        fresh.clear();
        assert_eq!(fresh, Joins::new(columns), "nothing is left of a question");
        assert!(counts.iter().all(|count| *count > 500), "{counts:?}");
    }
}
