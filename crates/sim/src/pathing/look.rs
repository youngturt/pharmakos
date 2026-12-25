// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The look round: how a unit that met what it did not expect finds its way on
//! (M7's `sense1c-walk`; `docs/design/sensing.md`, section 5).
//!
//! It searches the cluster it stands in and the eight round it, column by
//! column, over its seat's ground with what it has learnt laid on it
//! ([`crate::world`] lays it). Where it has a route it looks for a way to the
//! farthest place of it there ([`way_round`]); where its seat knows of none it
//! looks for a way to any column from which its seat's graph reaches the goal
//! ([`way_out`]). Both price a step as a route does ([`Terms`]) and cross no
//! border the unit takes for closed.

use crate::pathing::clusters::Clusters;
use crate::pathing::graph::Graph;
use crate::pathing::route::Terms;
use crate::pathing::search::{Scratch, search_square};
use crate::pathing::surface::Node;

/// A cluster and those round it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Square {
    /// Their numbers. A side the map does not have repeats the middle one.
    pub(crate) clusters: [u16; 9],
}

impl Square {
    /// The square about the column `node`.
    pub(crate) fn about(clusters: &Clusters, node: Node) -> Square {
        let middle = clusters.cluster_of(node);
        let (cx, cy) = clusters.cluster_coord(usize::from(middle));
        let at = |dx: i32, dy: i32| {
            let beside = clusters.cluster_index(cx.saturating_add(dx), cy.saturating_add(dy));
            beside
                .and_then(|index| u16::try_from(index).ok())
                // E7: rule: past the map's edge there is no cluster, and the middle one is there already
                .unwrap_or(middle)
        };
        Square {
            clusters: [
                middle,
                at(-1, -1),
                at(0, -1),
                at(1, -1),
                at(-1, 0),
                at(1, 0),
                at(-1, 1),
                at(0, 1),
                at(1, 1),
            ],
        }
    }

    /// Whether the cluster numbered `cluster` is one of them.
    pub(crate) fn holds(&self, cluster: u16) -> bool {
        self.clusters.contains(&cluster)
    }

    /// Each of them once.
    pub(crate) fn each(&self) -> impl Iterator<Item = u16> + '_ {
        let middle = self.clusters.first().copied();
        self.clusters
            .iter()
            .copied()
            .enumerate()
            .filter(move |(at, cluster)| *at == 0 || Some(*cluster) != middle)
            .map(|(_, cluster)| cluster)
    }
}

/// The way from where the unit stands, at `cursor` of `route`, to the farthest
/// place of the route in `square`: written into `out`, from the one to the
/// other, and the place's position in the route. `None` where there is none, or
/// none a route has the room for.
pub(crate) fn way_round(
    graph: Graph<'_>,
    scratch: &mut Scratch,
    square: &Square,
    terms: Terms<'_>,
    (route, cursor): (&[Node], usize),
    out: &mut Vec<Node>,
) -> Option<usize> {
    let start = route.get(cursor).copied()?;
    let rejoin = route
        .iter()
        .rposition(|node| square.holds(graph.clusters.cluster_of(*node)))
        .filter(|at| *at > cursor)?;
    let goal = route.get(rejoin).copied()?;
    if !graph.surface.walkable(goal) {
        return None;
    }
    let found = search_square(
        graph,
        scratch,
        square,
        terms,
        start,
        |node| graph.surface.heuristic(node, goal),
        |node| node == goal,
        out,
    )?;
    (found == goal && fits(out)).then_some(rejoin)
}

/// The cheapest way from `start` to `goal`, or to a column from which the
/// seat's graph reaches it: written into `out`. `false` where `square` holds
/// none.
///
/// `known` is the height the seat knows a column at, which is what its graph was
/// made of: a column the unit has learnt stands otherwise says nothing of where
/// the graph's way on from it goes.
pub(crate) fn way_out(
    graph: Graph<'_>,
    scratch: &mut Scratch,
    square: &Square,
    terms: Terms<'_>,
    (start, goal): (Node, Node),
    known: impl Fn(Node) -> i16,
    out: &mut Vec<Node>,
) -> bool {
    let reaches = graph.clusters.component_label(goal);
    let on = |node: Node| {
        node == goal
            || (reaches != u32::MAX
                && graph.clusters.component_label(node) == reaches
                && graph.surface.top(node) == i32::from(known(node)))
    };
    search_square(graph, scratch, square, terms, start, |_| 0, on, out).is_some() && fits(out)
}

/// Whether a route has the room for `way`: a longer one would leave the unit
/// where nothing says it is any nearer.
fn fits(way: &[Node]) -> bool {
    way.len() <= crate::math::index::row(crate::pathing::MAX_ROUTE_NODES)
}
