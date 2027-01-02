// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whose ground a question of a way is asked of (M7's `sense1c-graph`;
//! `docs/design/sensing.md`, section 5).
//!
//! The world holds a graph for each seat over the ground that seat knows
//! ([`SeatGraph`]), and none of the ground as it stands: of that it holds the
//! heights alone. A caller names the seat it asks for, and [`Graphs::of`] is the
//! one place that chooses: that seat's own, at the fog price over what the seat
//! has never seen. A unit walks by its seat's, and a seat is told of ways by it,
//! so an estimate and the walk are of one ground, and neither tells the seat
//! what it was not told.
//!
//! The fog price steers a route and slows nobody: a step costs its walker what
//! it costs over the true heights, which every step is held to
//! ([`crate::pathing::router::Router::advance`]).
//!
//! A caller with no seat has no graph to ask: it reads
//! [`crate::targeting::Land`], which has none.
//!
//! # Derived
//!
//! A seat's graph is a pure function of the heights its ground holds, so it is
//! neither hashed nor saved: a restore builds each again, and
//! `tests/pathing.rs` holds the built one equal to the one it replaces. The
//! seats' are copies of one when the world is made, since each seat's ground is
//! the generated map's then, and each is mended a cluster at a time as the
//! seat's turn takes it (`World::take_ground_turns`).

use crate::ground::GroundTables;
use crate::pathing::clusters::Clusters;
use crate::pathing::estimate::{Fog, FogPrice};
use crate::pathing::repair::{Repairer, rejoin, repair_served};
use crate::pathing::search::Scratch;
use crate::pathing::surface::{Node, Surface};
use crate::rules::RulesTable;
use crate::tables::SeatId;

/// The ground one answer is read from: its columns, their decomposition, and
/// what a step of it costs the seat that asks.
#[derive(Clone, Copy, Debug)]
pub struct Graph<'a> {
    /// The columns, as this graph has them.
    pub surface: &'a Surface,
    /// The decomposition of them.
    pub clusters: &'a Clusters,
    /// The price of a step over ground the seat has never seen.
    pub price: FogPrice<'a>,
}

impl<'a> Graph<'a> {
    /// `surface` and its decomposition, every step at its own cost.
    #[must_use]
    pub const fn clear(surface: &'a Surface, clusters: &'a Clusters) -> Graph<'a> {
        Graph {
            surface,
            clusters,
            price: FogPrice::CLEAR,
        }
    }

    /// Whether a way joins the columns `a` and `b` ([`Clusters::connected`]).
    #[must_use]
    pub fn connected(&self, a: Node, b: Node) -> bool {
        self.clusters.connected(self.surface, a, b)
    }

    /// Whether a way joins the columns at `a` and `b`, neither off the map.
    #[must_use]
    pub fn joins(&self, a: [i32; 2], b: [i32; 2]) -> bool {
        let node = |[x, y]: [i32; 2]| self.surface.node_of(x, y);
        node(a)
            .zip(node(b))
            .is_some_and(|(a, b)| self.connected(a, b))
    }

    /// Whether `scratch` has the room a search over this graph needs
    /// ([`Scratch::serves`]).
    #[must_use]
    pub fn is_served_by(&self, scratch: &Scratch) -> bool {
        scratch.serves(self.surface, self.clusters)
    }
}

/// The graph of one seat's ground, and its repair's working sets.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeatGraph {
    surface: Surface,
    clusters: Clusters,
    repairer: Repairer,
}

impl SeatGraph {
    /// The graph of a seat that knows the ground as `surface` has it, with its
    /// built decomposition.
    #[must_use]
    pub fn new(surface: Surface, clusters: Clusters) -> SeatGraph {
        SeatGraph {
            repairer: Repairer::new(clusters.cluster_count()),
            surface,
            clusters,
        }
    }

    /// The ground as its seat knows it.
    #[must_use]
    pub const fn surface(&self) -> &Surface {
        &self.surface
    }

    /// Whether `scratch` serves a search over it ([`Scratch::serves`]).
    pub(crate) fn is_served_by(&self, scratch: &Scratch) -> bool {
        scratch.serves(&self.surface, &self.clusters)
    }

    /// Take the heights `seat`'s ground now holds in `cluster`, and mark it for
    /// [`SeatGraph::mend`] where any differs from the graph's.
    pub(crate) fn take(&mut self, grounds: &GroundTables, seat: SeatId, cluster: u32) {
        let mut changed = false;
        for column in grounds.grid().columns_of(cluster) {
            let top = grounds.ground(seat, column).top;
            changed |= self.surface.set_top(column, top);
        }
        // E7: cannot miss: a decomposition names its clusters with `u16` tags (`Clusters::new` refuses more), and the grid numbers them alike
        if changed && let Ok(tag) = u16::try_from(cluster) {
            self.repairer.mark(tag);
        }
    }

    /// Hold `column` at the height `top` while one unit looks for its way or
    /// chooses its work over what it has learnt, or at the seat's own again once it has. The
    /// decomposition stays the seat's. `true` where that is another height.
    pub(crate) fn lay(&mut self, column: Node, top: i16) -> bool {
        self.surface.set_top(column, top)
    }

    /// [`SeatGraph::lay`], marking the column's cluster for
    /// [`SeatGraph::rejoin`] where that is another height.
    pub(crate) fn lay_and_mark(&mut self, column: Node, top: i16) {
        if self.surface.set_top(column, top) {
            self.repairer.mark(self.clusters.cluster_of(column));
        }
    }

    /// Make [`Clusters::connected`] answer for the heights
    /// [`SeatGraph::lay_and_mark`] laid. A route cannot be asked for until the
    /// seat's own are laid again and this is run again.
    pub(crate) fn rejoin(&mut self) {
        rejoin(&self.surface, &mut self.clusters, &mut self.repairer);
    }

    /// Mend the clusters [`SeatGraph::take`] marked, in a scratch that serves the
    /// graph.
    pub(crate) fn mend(&mut self, scratch: &mut Scratch) {
        if self.repairer.is_dirty() {
            repair_served(
                &self.surface,
                &mut self.clusters,
                scratch,
                &mut self.repairer,
            );
        }
    }

    /// Build the graph again, whole, from `seat`'s ground: what a restore does
    /// for the first seat. `surface` is the map's, for the columns' costs.
    pub(crate) fn rebuild(
        &mut self,
        surface: &Surface,
        (grounds, seat): (&GroundTables, SeatId),
        scratch: &mut Scratch,
    ) {
        self.surface.clone_from(surface);
        for cluster in 0..grounds.grid().clusters() {
            self.take(grounds, seat, cluster);
        }
        self.clusters.rebuild_all_served(&self.surface, scratch);
        self.repairer = Repairer::new(self.clusters.cluster_count());
    }

    /// Build the graph again from `seat`'s ground and `beside`, another seat's
    /// built graph: a copy of it, mended where the two grounds differ.
    pub(crate) fn rebuild_beside(
        &mut self,
        beside: &SeatGraph,
        (grounds, seat): (&GroundTables, SeatId),
        scratch: &mut Scratch,
    ) {
        self.clone_from(beside);
        for cluster in 0..grounds.grid().clusters() {
            self.take(grounds, seat, cluster);
        }
        self.mend(scratch);
    }

    /// Whether no cluster waits to be mended: true between ticks.
    pub(crate) fn is_settled(&self) -> bool {
        !self.repairer.is_dirty()
    }
}

/// Every seat's graph, lent together, and the one place that chooses among them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Graphs<'a> {
    /// Each seat's graph ([`crate::World`] holds one at the least).
    pub(crate) seats: &'a [SeatGraph],
    /// What each seat has never seen.
    pub(crate) grounds: &'a GroundTables,
    /// The fog price.
    pub(crate) rules: &'a RulesTable,
}

impl<'a> Graphs<'a> {
    /// The graph `seat` is answered from; `None` for a seat the match has not
    /// got.
    pub(crate) fn of(self, seat: SeatId) -> Option<Graph<'a>> {
        let own = self.seats.get(usize::from(seat.raw()))?;
        Some(Graph {
            surface: &own.surface,
            clusters: &own.clusters,
            price: FogPrice::of_rules(Fog::Unknown(self.grounds.unseen(seat)?), self.rules),
        })
    }
}
