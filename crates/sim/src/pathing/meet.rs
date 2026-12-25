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

use crate::pathing::surface::{NEIGHBOURS, Node, Surface};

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

/// How `a` and `b` stand to each other over `surface`'s heights.
pub(crate) fn meeting(surface: &Surface, a: Node, b: Node) -> Meeting {
    if !surface.walkable(a) || !surface.walkable(b) {
        return Meeting::Apart;
    }
    if a == b {
        return Meeting::Joined;
    }
    let ((ax, ay), (bx, by)) = (surface.coord_of(a), surface.coord_of(b));
    let low = |a: i32, b: i32| {
        a.saturating_add(b)
            .div_euclid(2)
            .saturating_sub(SIDE.div_euclid(2))
    };
    let square = [low(ax, bx), low(ay, by)];
    let (mut ours, mut theirs) = (Search::new(b), Search::new(a));
    if !ours.reach(surface, square, a) || !theirs.reach(surface, square, b) {
        // Too far from each other for one square.
        return Meeting::Out(a, b);
    }
    let (mut left, mut right) = (None, None);
    loop {
        if left.is_none() {
            match ours.step(surface, square, &theirs) {
                Step::On => {}
                Step::Past(column) => left = Some(column),
                Step::Met => return Meeting::Joined,
                Step::Ended => return Meeting::Apart,
            }
        }
        if right.is_none() {
            match theirs.step(surface, square, &ours) {
                Step::On => {}
                Step::Past(column) => right = Some(column),
                Step::Met => return Meeting::Joined,
                Step::Ended => return Meeting::Apart,
            }
        }
        if let (Some(left), Some(right)) = (left, right) {
            return Meeting::Out(left, right);
        }
    }
}

/// What a search did with the column it took.
enum Step {
    /// It goes on.
    On,
    /// It left the square, to this column.
    Past(Node),
    /// It reached a column the other search has been to.
    Met,
    /// It had none left to take.
    Ended,
}

/// The search from one of the two columns, towards the other.
struct Search {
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
    fn new(towards: Node) -> Search {
        Search {
            towards,
            waiting: [0; CELLS],
            count: 0,
            reached: [0; WORDS],
        }
    }

    /// Put `node` with the columns that wait, unless it was reached before.
    /// `false` where it is not in the square.
    fn reach(&mut self, surface: &Surface, square: [i32; 2], node: Node) -> bool {
        let Some(cell) = cell_of(surface, square, node) else {
            return false;
        };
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
        true
    }

    fn has_reached(&self, cell: u16) -> bool {
        let (word, bit) = place(cell);
        self.reached.get(word).is_some_and(|held| held & bit != 0)
    }

    /// Take the column reached last, and reach the columns beside it, the
    /// nearest to the other side last.
    fn step(&mut self, surface: &Surface, square: [i32; 2], other: &Search) -> Step {
        let last = self.count.checked_sub(1);
        let Some((last, cell)) = last.zip(last.and_then(|last| self.waiting.get(last).copied()))
        else {
            return Step::Ended;
        };
        self.count = last;
        let Some(node) = node_of(surface, square, cell) else {
            return Step::On;
        };
        let mut beside = [(i32::MIN, node); NEIGHBOURS.len()];
        for (k, slot) in beside.iter_mut().enumerate() {
            if let Some((next, _)) = surface.neighbour(node, k) {
                let Some(cell) = cell_of(surface, square, next) else {
                    return Step::Past(next);
                };
                if other.has_reached(cell) {
                    return Step::Met;
                }
                *slot = (surface.heuristic(next, self.towards), next);
            }
        }
        // item 62: the key ends in the column, so two that tie are one.
        beside.sort_unstable_by_key(|(far, next)| (core::cmp::Reverse(*far), *next));
        for (far, next) in beside {
            if far != i32::MIN {
                self.reach(surface, square, next);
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
    use super::{Meeting, meeting};
    use crate::pathing::graph_for;

    /// Columns pulled up and pushed down all over a map, a search of any two of
    /// them answers as the graph of the same ground does.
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
        for _ in 0..20_000 {
            let [x, y] = [below(384), below(384)];
            let [dx, dy] = [below(61) - 30, below(61) - 30];
            let ends = surface.node_of(x, y).zip(surface.node_of(x + dx, y + dy));
            let Some((a, b)) = ends else { continue };
            let joined = clusters.connected(&surface, a, b);
            let met = meeting(&surface, a, b);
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
        assert!(
            counts.iter().take(2).all(|count| *count > 500),
            "{counts:?}"
        );
    }
}
