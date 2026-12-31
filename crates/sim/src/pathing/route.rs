// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The abstract search, the per-leg refinement and the smoother.
//!
//! # Temporary endpoints, and their clean-up
//!
//! A query inserts its two endpoints as abstract nodes numbered
//! `capacity` and `capacity + 1`, held in the [`Scratch`] rather than in the
//! [`Clusters`]. "Cleaning up the temporary nodes" is therefore the *absence*
//! of a mutation: the abstract graph is never touched by a query, so two
//! queries cannot interfere and the graph a repair produced is the graph every
//! later query sees.
//!
//! Insertion reads the endpoint's cost to *every* transition node of its own
//! cluster from the cluster's transition fields, one entry a slot
//! ([`Clusters::field`]; S3's `walk3`), and sweeps the cluster from the
//! endpoint only where the cluster keeps none. When both endpoints share a
//! cluster it finds the direct cost between them as well, by one search
//! inside the cluster — which matters, because without that edge a short
//! query inside one cluster would be forced out through an entrance and back,
//! and the estimate would be wildly pessimistic exactly where the editor shows
//! short routes.
//!
//! # One abstract level
//!
//! The search reaches the graph only through the per-cluster intra rows and the
//! border edges; it asks the decomposition nothing about geometry. A second
//! level would be a second [`Clusters`] over a coarser grid and a two-stage
//! search, with nothing here changing shape — and item 58 bounded what it could
//! save at 9 %, because the endpoint sweeps it cannot touch were 91 % of a
//! median query in the spike, and were nearly all of it on the sim's own map
//! until S3's `walk3` replaced them with the lookup above.
//! `tests/pathing_bench.rs` reports the split, so a sweep that returns is read
//! as a number rather than an opinion.
//!
//! # Smoothing can only remove cost
//!
//! A shortcut is accepted only when a greedy octile walk between the two nodes
//! is legal at **every** step and costs no more than the sub-path it replaces.
//! So the smoother can neither introduce an illegal step nor make a route
//! worse; the only thing it can do is fail to find a shortcut. That is what
//! makes the abstract cost never less than the walk's. An estimate prices the
//! smoothed route itself, the walk the router serves (`route_and_abstract`,
//! through `pathing::estimate::walk_cost`).

use crate::pathing::MAX_ROUTE_NODES;
use crate::pathing::clusters::Clusters;
use crate::pathing::estimate::{Fog, FogPrice, Speed};
use crate::pathing::search::{
    Bound, Misfit, Scratch, Tally, Unanswered, astar_served, sweep_served,
};
use crate::pathing::surface::{Node, Surface};
use crate::pathing::ways::Closed;

/// One stretch of ground a route pays a surcharge to cross (S2's `atk`): a
/// known threat's weapon range, or an Attack beacon's avoid area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    /// The columns within `limit` of `centre` on the map's plane: a threat's
    /// reach (decision 12's `AVOID_KNOWN_THREATS`).
    Disc {
        /// The threat's column, `z` zero.
        centre: [crate::math::fixed::Fx; 3],
        /// Its weapon's range, squared.
        limit: crate::math::fixed::Sq,
    },
    /// The columns of a box: an avoid area.
    Box(crate::tables::ColumnBox),
}

impl Zone {
    /// The columns of `surface` outside which it holds none: the lowest and the
    /// highest of each axis, the highest below the lowest where it holds none.
    fn bounds(self, surface: &Surface) -> [[i32; 2]; 2] {
        let [width, height, _] = surface.size();
        let [low, high] = match self {
            Zone::Disc { centre, limit } => {
                let [x, y, _] = centre.map(crate::math::fixed::Fx::floor_voxels);
                // The root of a Q32.32 square is Q16.16; one column more covers
                // what both floors dropped.
                // E7: cannot miss: a limit is a square, and the root of an i64's
                // whole part fits an i32
                let root = limit.raw().checked_isqrt().unwrap_or(0) >> 16;
                // E7: cannot miss: as above
                let reach = i32::try_from(root).unwrap_or(i32::MAX).saturating_add(1);
                [
                    [x.saturating_sub(reach), y.saturating_sub(reach)],
                    [x.saturating_add(reach), y.saturating_add(reach)],
                ]
            }
            Zone::Box(area) => {
                [area.min_column(), area.max_column()].map(|corner| corner.map(i32::from))
            }
        };
        let [low_x, low_y] = low;
        let [high_x, high_y] = high;
        [
            [low_x.max(0), low_y.max(0)],
            [
                high_x.min(width.saturating_sub(1)),
                high_y.min(height.saturating_sub(1)),
            ],
        ]
    }

    /// Whether the column `node` stands on lies inside the zone.
    #[must_use]
    pub fn holds(self, surface: &Surface, node: Node) -> bool {
        let (x, y) = surface.coord_of(node);
        match self {
            Zone::Disc { centre, limit } => {
                let (Ok(x), Ok(y)) = (i16::try_from(x), i16::try_from(y)) else {
                    return false;
                };
                let at = [
                    crate::math::fixed::Fx::from_voxels(x),
                    crate::math::fixed::Fx::from_voxels(y),
                    crate::math::fixed::Fx::from_raw(0),
                ];
                crate::math::fixed::Sq::between(at, centre) <= limit
            }
            Zone::Box(area) => area.contains(x, y),
        }
    }
}

/// The route surcharge one walker pays (S2's `atk`; register S2-03): every
/// step onto a column inside one of `zones` costs `multiplier` times its
/// ordinary cost, so the route goes round them when a way round is cheaper.
/// [`Surcharge::NONE`] charges nothing, and a route under it is exactly the
/// route [`route`] has always walked.
#[derive(Clone, Copy, Debug)]
pub struct Surcharge<'a> {
    zones: &'a [Zone],
    multiplier: i32,
    /// The columns the zones hold, where a walker that prices many walks under
    /// one surcharge has had them laid out ([`ZoneMask`]).
    mask: Option<&'a ZoneMask>,
}

/// The columns a list of zones holds, a bit each: one look a column, whatever
/// the number of zones.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct ZoneMask {
    words: Vec<u64>,
}

impl ZoneMask {
    /// Room for a graph of `nodes` columns.
    pub(crate) fn new(nodes: u32) -> ZoneMask {
        let words = crate::math::index::row(nodes.div_ceil(u64::BITS));
        ZoneMask {
            words: vec![0; words],
        }
    }

    /// Lay out the columns of `surface` that `zones` hold, and how many columns
    /// it looked at.
    pub(crate) fn lay(&mut self, surface: &Surface, zones: &[Zone]) -> usize {
        self.words.fill(0);
        let mut looked: usize = 0;
        for zone in zones {
            let [[low_x, low_y], [high_x, high_y]] = zone.bounds(surface);
            for y in low_y..=high_y {
                for x in low_x..=high_x {
                    looked = looked.saturating_add(1);
                    if let Some(node) = surface.node_of(x, y)
                        && zone.holds(surface, node)
                        && let Some(word) = self.words.get_mut(ZoneMask::word(node))
                    {
                        *word |= ZoneMask::bit(node);
                    }
                }
            }
        }
        looked
    }

    /// Whether a zone holds the column `node`.
    fn holds(&self, node: Node) -> bool {
        self.words
            .get(ZoneMask::word(node))
            .is_some_and(|word| word & ZoneMask::bit(node) != 0)
    }

    fn word(node: Node) -> usize {
        crate::math::index::row(node >> u64::BITS.trailing_zeros())
    }

    const fn bit(node: Node) -> u64 {
        1 << (node % u64::BITS)
    }
}

impl<'a> Surcharge<'a> {
    /// No surcharge.
    pub const NONE: Surcharge<'static> = Surcharge {
        zones: &[],
        multiplier: 1,
        mask: None,
    };

    /// A surcharge of `multiplier` inside `zones`.
    #[must_use]
    pub const fn new(zones: &'a [Zone], multiplier: i32) -> Surcharge<'a> {
        Surcharge {
            zones,
            multiplier,
            mask: None,
        }
    }

    /// This, its zones' columns read off `mask`, which was laid out for them.
    pub(crate) const fn laid_out(self, mask: &'a ZoneMask) -> Surcharge<'a> {
        Surcharge {
            mask: Some(mask),
            ..self
        }
    }

    /// Whether it charges nothing.
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.zones.is_empty() || self.multiplier <= 1
    }

    /// Whether the column `node` stands on is surcharged.
    #[must_use]
    pub fn holds(self, surface: &Surface, node: Node) -> bool {
        !self.is_none()
            && match self.mask {
                Some(mask) => mask.holds(node),
                None => self.zones.iter().any(|zone| zone.holds(surface, node)),
            }
    }

    /// What a step onto `to` costs that would cost `cost` ordinarily.
    #[must_use]
    pub fn step(self, surface: &Surface, to: Node, cost: i32) -> i32 {
        if self.holds(surface, to) {
            self.charge(cost)
        } else {
            cost
        }
    }

    /// `cost`, surcharged.
    pub(crate) const fn charge(self, cost: i32) -> i32 {
        // E7: rule: a surcharged step past `i32::MAX` is no step a route takes;
        // the search compares it as the dearest
        cost.saturating_mul(self.multiplier)
    }
}

/// The terms one walker's way is searched on: what a step costs it, and the
/// borders it may not cross.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Terms<'a> {
    /// What it pays to cross a zone.
    surcharge: Surcharge<'a>,
    /// What its seat pays for ground it has never seen.
    price: FogPrice<'a>,
    /// The borders it takes for closed, where it takes any.
    closed: Option<Closed<'a>>,
}

impl<'a> Terms<'a> {
    /// Every step at its own cost, and every border open.
    pub(crate) const PLAIN: Terms<'static> = Terms {
        surcharge: Surcharge::NONE,
        price: FogPrice::CLEAR,
        closed: None,
    };

    /// The terms of a walker that pays `surcharge` and `price` and crosses none
    /// of `closed`.
    pub(crate) fn new(
        surcharge: Surcharge<'a>,
        price: FogPrice<'a>,
        closed: Closed<'a>,
    ) -> Terms<'a> {
        Terms {
            surcharge,
            price,
            closed: (!closed.is_none()).then_some(closed),
        }
    }

    /// [`Terms::PLAIN`] but for `surcharge`.
    pub(crate) const fn charged(surcharge: Surcharge<'a>) -> Terms<'a> {
        Terms {
            surcharge,
            price: FogPrice::CLEAR,
            closed: None,
        }
    }

    /// What the step from `from` to `to` costs that would cost `cost`
    /// ordinarily.
    pub(crate) fn step(self, surface: &Surface, from: Node, to: Node, cost: i32) -> i32 {
        let (priced, _) = self.price.step(from, to, cost);
        self.surcharge.step(surface, to, priced)
    }

    /// The terms to search inside `cluster` on: these, less the fog price
    /// where its seat has seen no column of the cluster. Every step there is at
    /// the fog price, so the cheapest way is the one that is cheapest without
    /// it, and a search that leaves it out goes straight there: the way ahead is
    /// guessed at a step's own cost, and at the fog price the search spreads.
    fn inside(self, surface: &Surface, clusters: &Clusters, cluster: u16) -> Terms<'a> {
        let size = clusters.size();
        let (cx, cy) = clusters.cluster_coord(usize::from(cluster));
        let (x0, y0) = (cx.saturating_mul(size), cy.saturating_mul(size));
        let fog = self.price.fog();
        let unseen = (y0..y0.saturating_add(size)).all(|y| {
            (x0..x0.saturating_add(size)).all(|x| {
                surface
                    .node_of(x, y)
                    .is_none_or(|column| fog.is_unknown(column))
            })
        });
        Terms {
            price: if unseen { FogPrice::CLEAR } else { self.price },
            ..self
        }
    }

    /// Whether a step from `from` to `to` crosses a closed border.
    pub(crate) fn bars(self, clusters: &Clusters, from: Node, to: Node) -> bool {
        self.closed.is_some_and(|closed| {
            clusters
                .borders_between(clusters.cluster_of(from), clusters.cluster_of(to))
                .into_iter()
                .flatten()
                .any(|border| closed.holds(border))
        })
    }
}

/// What an abstract search found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AbstractResult {
    /// The summed abstract cost, in cost units.
    pub cost: i32,
    /// Abstract edges crossed.
    pub legs: u32,
    /// Whether any edge was priced through fog.
    pub fogged: bool,
}

/// What a refined route came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RouteOutcome {
    /// The cost of the route actually written out, after smoothing.
    pub cost: i32,
    /// Abstract edges the route was assembled from.
    pub legs: u32,
    /// Where the route stops short of the goal because it reached
    /// [`MAX_ROUTE_NODES`], the column the walker asks for the rest from when
    /// it gets there; `None` when it reaches the goal. A short route ends on a
    /// column by construction, so no caller reads an empty buffer for it.
    pub rest: Option<Node>,
}

impl RouteOutcome {
    /// Whether the route stops short of the goal ([`RouteOutcome::rest`]).
    #[must_use]
    pub const fn partial(&self) -> bool {
        self.rest.is_some()
    }
}

/// Search the abstract graph from `start` to `goal`.
///
/// An abstract edge with either end on a column `fog` hides is at the fog price
/// ([`FogPrice`]), so the search goes round unseen ground where that is
/// cheaper. No walk and no estimate asks for that yet: both search with
/// [`Fog::Clear`].
///
/// # Errors
///
/// [`Misfit`] for a scratch that does not serve this surface and
/// decomposition ([`Scratch::serves`]), before any search. `Ok(None)` is no
/// route.
pub fn abstract_search(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    start: Node,
    goal: Node,
    fog: Fog<'_>,
    speed: Speed,
) -> Result<Option<AbstractResult>, Misfit> {
    if !scratch.serves(surface, clusters) {
        return Err(Misfit);
    }
    Ok(abstract_search_with(
        surface,
        clusters,
        scratch,
        (start, goal),
        Terms {
            price: FogPrice::of_speed(fog, speed),
            ..Terms::PLAIN
        },
    ))
}

/// [`abstract_search`] on `terms`: an abstract edge either end of which is
/// surcharged costs the multiplier times its price (S2's `atk`), and an edge
/// over a closed border is none. In a scratch its caller has already held to
/// [`Scratch::serves`].
pub(crate) fn abstract_search_with(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    (start, goal): (Node, Node),
    terms: Terms<'_>,
) -> Option<AbstractResult> {
    scratch.abstract_path.clear();
    if !surface.walkable(start) || !surface.walkable(goal) {
        return None;
    }
    if start == goal {
        scratch.abstract_path.push(0);
        return Some(AbstractResult {
            cost: 0,
            legs: 0,
            fogged: false,
        });
    }
    // The cheap no-path answer, before any search: two array reads (item 60).
    if !clusters.connected(surface, start, goal) {
        return None;
    }

    let capacity = clusters.abstract_capacity();
    let temp_start = capacity;
    let temp_goal = capacity.saturating_add(1);

    let mut start_edges = core::mem::take(&mut scratch.start_edges);
    let mut goal_edges = core::mem::take(&mut scratch.goal_edges);
    // The direct cost between two endpoints of one cluster is found once,
    // with the start's insertion: the goal's asks for none.
    let direct = insert_endpoint(
        surface,
        clusters,
        scratch,
        start,
        Some(goal),
        &mut start_edges,
    );
    insert_endpoint(surface, clusters, scratch, goal, None, &mut goal_edges);
    if let Some(cost) = direct {
        start_edges.push((temp_goal, cost));
    }
    // The key IS the abstract node id, unique within one endpoint's cluster, so
    // the order is total (item 62).
    start_edges.sort_unstable();
    goal_edges.sort_unstable();
    scratch.start_edges = start_edges;
    scratch.goal_edges = goal_edges;

    let query = Query {
        temp_start,
        temp_goal,
        start,
        goal,
        terms,
    };

    abstract_begin(scratch);
    let h0 = surface.heuristic(start, goal);
    if !scratch.queue_abstract(temp_start, 0, temp_start, h0) {
        return None;
    }

    let mut found = false;
    while let Some(item) = scratch.pop_open_abstract() {
        scratch.abstract_close(item.n);
        scratch.abstract_expansions.bump();
        if item.n == temp_goal {
            found = true;
            break;
        }
        expand(surface, clusters, scratch, &query, item.n);
    }

    if !found {
        return None;
    }
    Some(reconstruct(clusters, scratch, &query, capacity))
}

/// What a query carries through the expansion: its two temporary endpoints, the
/// two columns they stand on, and the terms it searches on.
#[derive(Clone, Copy, Debug)]
struct Query<'a> {
    temp_start: u32,
    temp_goal: u32,
    start: Node,
    goal: Node,
    terms: Terms<'a>,
}

impl Query<'_> {
    /// The column an abstract node stands on, temporary endpoints included.
    fn cell_of(self, clusters: &Clusters, node: u32) -> Node {
        if node == self.temp_start {
            self.start
        } else if node == self.temp_goal {
            self.goal
        } else {
            // E7: cannot miss: every node a query reaches is a temporary endpoint (above) or the
            // target of an edge, and the decomposition writes an edge only to a slot its cluster
            // holds: an intra target is a `to_slot` below the cluster's transition count
            // (`Clusters::rebuild_intra`), an inter target is `Clusters::abstract_of` of an existing
            // transition cell (`Clusters::rebuild_inter`), and the start's and goal's own edges are
            // read off `trans_cells` (`insert_endpoint`). A repair rebuilds the same way, and
            // `tests/pathing.rs`'s repair tests hold it equal to a from-scratch build.
            clusters.abstract_cell(node).unwrap_or(self.start)
        }
    }
}

/// Relax every edge out of one abstract node.
///
/// Three kinds, and no fourth: the temporary start's own insertion edges; a
/// base node's intra row and border edges; and, for a node the goal's
/// insertion reached, the edge to the temporary goal.
fn expand(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    query: &Query<'_>,
    node: u32,
) {
    let here = abstract_cost(scratch, node);
    let from_cell = query.cell_of(clusters, node);

    if node == query.temp_start {
        let mut index = 0;
        while index < scratch.start_edges.len() {
            let Some((target, cost)) = scratch.start_edges.get(index).copied() else {
                break;
            };
            index = index.saturating_add(1);
            scratch.visits.bump();
            let edge = Edge {
                from: node,
                target,
                here,
                cost,
                from_cell,
            };
            relax_edge(surface, clusters, scratch, query, edge);
        }
        return;
    }

    let (cluster, slot) = clusters.split_abstract(node);
    let stride = clusters.max_trans();
    let (intra_to, intra_cost) = clusters.intra_edges(cluster, slot);
    let mut index = 0;
    while index < intra_to.len() {
        let (Some(target_slot), Some(cost)) =
            (intra_to.get(index).copied(), intra_cost.get(index).copied())
        else {
            break;
        };
        index = index.saturating_add(1);
        scratch.visits.bump();
        let Ok(target) = u32::try_from(
            cluster
                .saturating_mul(stride)
                .saturating_add(usize::from(target_slot)),
        ) else {
            continue;
        };
        let edge = Edge {
            from: node,
            target,
            here,
            cost,
            from_cell,
        };
        relax_edge(surface, clusters, scratch, query, edge);
    }

    let (inter_to, inter_cost) = clusters.inter_edges(cluster, slot);
    let mut index = 0;
    while index < inter_to.len() {
        let (Some(target), Some(cost)) =
            (inter_to.get(index).copied(), inter_cost.get(index).copied())
        else {
            break;
        };
        index = index.saturating_add(1);
        scratch.visits.bump();
        if query
            .terms
            .bars(clusters, from_cell, query.cell_of(clusters, target))
        {
            continue;
        }
        let edge = Edge {
            from: node,
            target,
            here,
            cost,
            from_cell,
        };
        relax_edge(surface, clusters, scratch, query, edge);
    }

    // The key IS the abstract node id, unique in the goal's own edge list, so
    // the order is total (item 62).
    if let Ok(at) = scratch
        .goal_edges
        .binary_search_by_key(&node, |(edge, _)| *edge)
        && let Some((_, cost)) = scratch.goal_edges.get(at).copied()
    {
        let edge = Edge {
            from: node,
            target: query.temp_goal,
            here,
            cost,
            from_cell,
        };
        relax_edge(surface, clusters, scratch, query, edge);
    }
}

/// One edge, as the expansion sees it.
#[derive(Clone, Copy, Debug)]
struct Edge {
    from: u32,
    target: u32,
    here: i32,
    cost: i32,
    from_cell: Node,
}

/// Price one edge and offer it to the open set.
fn relax_edge(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    query: &Query<'_>,
    edge: Edge,
) {
    let to_cell = query.cell_of(clusters, edge.target);
    let Terms {
        surcharge, price, ..
    } = query.terms;
    let (fogged, _) = price.step(edge.from_cell, to_cell, edge.cost);
    let priced = if surcharge.holds(surface, edge.from_cell) || surcharge.holds(surface, to_cell) {
        surcharge.charge(fogged)
    } else {
        fogged
    };
    abstract_relax(
        surface,
        scratch,
        edge.target,
        edge.here.saturating_add(priced),
        edge.from,
        query.goal,
        to_cell,
    );
}

/// Walk the predecessor array back to the temporary start and read off the
/// three numbers item 61 asks for.
fn reconstruct(
    clusters: &Clusters,
    scratch: &mut Scratch,
    query: &Query<'_>,
    capacity: u32,
) -> AbstractResult {
    let cost = abstract_cost(scratch, query.temp_goal);
    let mut path = core::mem::take(&mut scratch.abstract_path);
    path.clear();
    let mut current = query.temp_goal;
    let mut guard: u32 = 0;
    loop {
        path.push(current);
        // E7: cannot miss: the guard never ends the walk. A node's predecessor
        // is written when it is relaxed from a node being expanded, so it is
        // a closed node, and a closed node is never relaxed again
        // (`abstract_relax`), so its own predecessor is fixed from then on and
        // was closed before it. The walk back from the temporary goal
        // therefore visits closed nodes in strictly earlier closing order and
        // reaches the temporary start, whose predecessor is itself, in at most
        // `capacity + 1` steps (`capacity` graph nodes and two temporary
        // ones): the guard passes `capacity` at the earliest on the step that
        // reaches the temporary start anyway.
        if current == query.temp_start || guard > capacity {
            break;
        }
        current = abstract_came(scratch, current);
        guard = guard.saturating_add(1);
    }
    // One a node the walk back read, and one a node the fog scan below reads.
    scratch.visits.add(path.len());
    scratch.visits.add(path.len());
    path.reverse();
    // E7: cannot miss: an abstract path holds at most the graph's nodes, a `u32` count
    let legs = u32::try_from(path.len().saturating_sub(1)).unwrap_or(0);
    let mut fogged = false;
    for node in &path {
        let cell = query.cell_of(clusters, *node);
        if query.terms.price.fog().is_unknown(cell) {
            fogged = true;
        }
    }
    scratch.abstract_path = path;
    AbstractResult { cost, legs, fogged }
}

/// Why [`route`] found no route: a typed `no_path`, each reason counted by the
/// router rather than a silent stop (S2's plan, E27).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum NoPath {
    /// The walker's column or its goal's is not a node of the search graph:
    /// off the map, or no ground to stand on.
    Unplaced,
    /// The abstract search, bounded by the graph, reached every node it could
    /// and never the goal: the walker is sealed in (item 60).
    Unreachable,
    /// An abstract leg found no walk inside its cluster.
    Unrefinable,
    /// The smoothed walk could not be priced.
    Unpriced,
}

impl NoPath {
    /// Every reason.
    pub const ALL: [NoPath; 4] = [
        NoPath::Unplaced,
        NoPath::Unreachable,
        NoPath::Unrefinable,
        NoPath::Unpriced,
    ];

    /// The reason's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            NoPath::Unplaced => "unplaced",
            NoPath::Unreachable => "unreachable",
            NoPath::Unrefinable => "unrefinable",
            NoPath::Unpriced => "unpriced",
        }
    }
}

/// A full route: abstract search, per-leg refinement, then smoothing.
///
/// Writes the column sequence into `out`, which the caller owns and which never
/// grows past [`MAX_ROUTE_NODES`].
///
/// # Errors
///
/// [`Unanswered::Misfit`], before any search, for a scratch that does not
/// serve this surface and decomposition ([`Scratch::serves`]); otherwise a
/// typed [`NoPath`], which the router counts under its reason (S2's plan,
/// E27), and which is always a statement about the ground.
pub fn route(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    start: Node,
    goal: Node,
    out: &mut Vec<Node>,
) -> Result<RouteOutcome, Unanswered<NoPath>> {
    route_with(
        surface,
        clusters,
        scratch,
        (start, goal),
        Surcharge::NONE,
        out,
    )
}

/// [`route`] under a route surcharge (S2's `atk`; register S2-03): the
/// abstract search, each leg's refinement and the smoother all price a step
/// onto a surcharged column at the multiplier, so the walk goes round the
/// zones where a way round is cheaper. Under [`Surcharge::NONE`] it is
/// [`route`].
///
/// # Errors
///
/// As [`route`].
pub fn route_with(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    (start, goal): (Node, Node),
    surcharge: Surcharge<'_>,
    out: &mut Vec<Node>,
) -> Result<RouteOutcome, Unanswered<NoPath>> {
    if !scratch.serves(surface, clusters) {
        return Err(Unanswered::Misfit);
    }
    route_served(
        surface,
        clusters,
        scratch,
        (start, goal),
        Terms::charged(surcharge),
        out,
    )
    .map_err(Unanswered::Ran)
}

/// [`route_with`] on `terms`, in a scratch its caller has already held to
/// [`Scratch::serves`]: the router's, behind [`Router::serve`]'s door or in
/// the world's own scratch, where the only way to no route is the ground's.
///
/// [`Router::serve`]: crate::pathing::router::Router::serve
///
/// # Errors
///
/// A typed [`NoPath`].
pub(crate) fn route_served(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    (start, goal): (Node, Node),
    terms: Terms<'_>,
    out: &mut Vec<Node>,
) -> Result<RouteOutcome, NoPath> {
    route_and_abstract(surface, clusters, scratch, (start, goal), terms, out)
        .map(|(_, outcome)| outcome)
}

/// [`route_served`], and the abstract search's answer the route was refined
/// from: the one function both the router ([`route_served`]) and an estimate
/// ([`crate::pathing::estimate::walk_cost`]) run, so that what the estimate
/// prices is what the router serves by construction rather than by agreement.
/// In a scratch its caller has already held to [`Scratch::serves`].
///
/// # Errors
///
/// A typed [`NoPath`].
#[allow(
    clippy::too_many_lines,
    reason = "route's body on its terms: the abstract search, the leg refinement and the smoother in the order they run"
)]
pub(crate) fn route_and_abstract(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    (start, goal): (Node, Node),
    terms: Terms<'_>,
    out: &mut Vec<Node>,
) -> Result<(AbstractResult, RouteOutcome), NoPath> {
    out.clear();
    let result = abstract_search_with(surface, clusters, scratch, (start, goal), terms)
        .ok_or(NoPath::Unreachable)?;
    if result.legs == 0 {
        out.push(start);
        return Ok((
            result,
            RouteOutcome {
                cost: 0,
                legs: 0,
                rest: None,
            },
        ));
    }

    let capacity = clusters.abstract_capacity();
    let temp_start = capacity;
    let temp_goal = capacity.saturating_add(1);
    let limit = crate::math::index::row(MAX_ROUTE_NODES);

    let path = core::mem::take(&mut scratch.abstract_path);
    let mut raw = core::mem::take(&mut scratch.raw);
    let mut leg = core::mem::take(&mut scratch.leg);
    raw.clear();
    let mut partial = false;
    let mut ok = true;
    if let Some(first) = path.first().copied() {
        raw.push(abstract_to_cell(
            clusters, first, temp_start, temp_goal, start, goal,
        ));
    }
    for pair in path.windows(2) {
        scratch.visits.bump();
        let (Some(from), Some(to)) = (pair.first().copied(), pair.get(1).copied()) else {
            ok = false;
            break;
        };
        let a = abstract_to_cell(clusters, from, temp_start, temp_goal, start, goal);
        let b = abstract_to_cell(clusters, to, temp_start, temp_goal, start, goal);
        let ca = clusters.cluster_of(a);
        let cb = clusters.cluster_of(b);
        if ca == cb {
            if astar_served(
                surface,
                Bound::Cluster(clusters.of_node(), ca),
                scratch,
                (a, b),
                terms.inside(surface, clusters, ca),
                &mut leg,
            )
            .is_none()
            {
                ok = false;
                break;
            }
            for node in leg.iter().skip(1) {
                scratch.visits.bump();
                if raw.len() >= limit {
                    partial = true;
                    break;
                }
                raw.push(*node);
            }
        } else {
            // An inter-cluster abstract edge is exactly one grid step.
            if surface.step_cost_between(a, b).is_none() {
                ok = false;
                break;
            }
            if raw.len() >= limit {
                partial = true;
            } else {
                raw.push(b);
            }
        }
        if partial {
            break;
        }
    }
    scratch.abstract_path = path;
    scratch.leg = leg;
    if !ok {
        scratch.raw = raw;
        return Err(NoPath::Unrefinable);
    }

    let mut line = core::mem::take(&mut scratch.line);
    let mut prefix = core::mem::take(&mut scratch.prefix);
    smooth_costed(
        surface,
        clusters,
        &raw,
        out,
        (&mut line, &mut prefix),
        terms,
        &mut scratch.visits,
    );
    scratch.raw = raw;
    scratch.line = line;
    scratch.prefix = prefix;
    let cost = crate::pathing::search::route_cost(surface, out, &mut scratch.visits)
        .ok_or(NoPath::Unpriced)?;
    // A route that prices has a column: an empty smoothed walk is no walk.
    let end = out.last().copied().ok_or(NoPath::Unpriced)?;
    Ok((
        result,
        RouteOutcome {
            cost,
            legs: result.legs,
            rest: partial.then_some(end),
        },
    ))
}

/// Insert one endpoint: its edges to its own cluster's transition nodes, each
/// at the cost of the walk inside the cluster. Returns the direct cost to
/// `direct_to`, the query's other endpoint, when one is asked for and the two
/// share a cluster. A query asks for it once, with its start's insertion, and
/// inserts its goal with `None`: the walk costs the same from either end.
///
/// The costs are read from the cluster's transition fields
/// ([`Clusters::field`]), one entry a slot, and the direct cost is one A\*
/// inside the cluster. A cluster that keeps no fields is swept from the
/// endpoint instead, as every cluster was before S3's `walk3`; the two give
/// the same edges at the same costs, because a field is such a sweep's own
/// costs, kept, and a walk costs the same from either end
/// ([`crate::pathing::clusters`], "Transition fields").
pub(crate) fn insert_endpoint(
    surface: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    cell: Node,
    direct_to: Option<Node>,
    out: &mut Vec<(u32, i32)>,
) -> Option<i32> {
    out.clear();
    let tag = clusters.cluster_of(cell);
    let cluster = usize::from(tag);
    let stride = clusters.max_trans();
    let slots = clusters.trans_cells(cluster).len();
    let shared = direct_to.filter(|other| clusters.cluster_of(*other) == tag);
    let Some(field) = clusters.field(surface, cell) else {
        sweep_served(
            surface,
            Bound::Cluster(clusters.of_node(), tag),
            scratch,
            cell,
            true,
        );
        let cells = clusters.trans_cells(cluster);
        // One a slot read, as below.
        scratch.visits.add(cells.len());
        let mut slot = 0;
        while slot < cells.len() {
            if let Some(target_cell) = cells.get(slot).copied()
                && let Some(cost) = scratch.cost_of(target_cell)
                && let Ok(target) =
                    u32::try_from(cluster.saturating_mul(stride).saturating_add(slot))
            {
                out.push((target, cost));
            }
            slot = slot.saturating_add(1);
        }
        return shared.and_then(|other| scratch.cost_of(other));
    };
    // One a slot read: the whole of an insertion's counted work where the
    // endpoints share no cluster, since a lookup pops nothing.
    scratch.visits.add(slots);
    let mut slot = 0;
    while slot < slots {
        if let Some(cost) = field.cost(slot)
            && let Ok(target) = u32::try_from(cluster.saturating_mul(stride).saturating_add(slot))
        {
            out.push((target, cost));
        }
        slot = slot.saturating_add(1);
    }
    let other = shared?;
    // The walk inside the cluster between the two endpoints: the cost a
    // sweep from `cell` reads at `other`, found by the directed search.
    let mut leg = core::mem::take(&mut scratch.leg);
    let direct = astar_served(
        surface,
        Bound::Cluster(clusters.of_node(), tag),
        scratch,
        (cell, other),
        Terms::PLAIN,
        &mut leg,
    );
    leg.clear();
    scratch.leg = leg;
    direct
}

/// The column an abstract node stands on, temporary endpoints included.
fn abstract_to_cell(
    clusters: &Clusters,
    node: u32,
    temp_start: u32,
    temp_goal: u32,
    start: Node,
    goal: Node,
) -> Node {
    if node == temp_start {
        start
    } else if node == temp_goal {
        goal
    } else {
        // E7: cannot miss: `node` is on the abstract path a search just reconstructed, so it is
        // a node that search reached, and `Query::cell_of` says why each of those has a cell.
        clusters.abstract_cell(node).unwrap_or(start)
    }
}

pub(crate) fn abstract_begin(scratch: &mut Scratch) {
    if scratch.abstract_epoch == u32::MAX {
        scratch.abstract_stamp.fill(0);
        scratch.abstract_closed.fill(0);
        scratch.visits.add(scratch.abstract_stamp.len());
        scratch.visits.add(scratch.abstract_closed.len());
        scratch.abstract_epoch = 0;
    }
    scratch.abstract_epoch = scratch.abstract_epoch.saturating_add(1);
    scratch.abstract_heap.clear();
}

fn abstract_seen(scratch: &Scratch, node: u32) -> bool {
    usize::try_from(node)
        .ok()
        .and_then(|index| scratch.abstract_stamp.get(index).copied())
        .is_some_and(|stamp| stamp == scratch.abstract_epoch)
}

fn abstract_cost(scratch: &Scratch, node: u32) -> i32 {
    usize::try_from(node)
        .ok()
        .and_then(|index| scratch.abstract_g.get(index).copied())
        // E7: rule: an abstract node the query never reached costs nothing yet
        .unwrap_or(0)
}

fn abstract_came(scratch: &Scratch, node: u32) -> u32 {
    usize::try_from(node)
        .ok()
        .and_then(|index| scratch.abstract_came.get(index).copied())
        // E7: rule: a node the query never reached is its own predecessor, which ends the walk back
        .unwrap_or(node)
}

fn abstract_relax(
    surface: &Surface,
    scratch: &mut Scratch,
    target: u32,
    cost: i32,
    from: u32,
    goal: Node,
    target_cell: Node,
) {
    if scratch.abstract_is_closed(target) {
        return;
    }
    if abstract_seen(scratch, target) && abstract_cost(scratch, target) <= cost {
        return;
    }
    // Recorded and queued, both or neither (`Scratch::queue_abstract`).
    scratch.queue_abstract(target, cost, from, surface.heuristic(target_cell, goal));
}

/// The greedy octile walk from `from` to `to`: diagonal while both axes need
/// covering, then straight. Validated step by step, so it can only ever return
/// a legal walk, and one that crosses no closed border. Each column it stands
/// on is counted in `visits`.
fn straight_walk(
    surface: &Surface,
    clusters: &Clusters,
    (from, to): (Node, Node),
    out: &mut Vec<Node>,
    terms: Terms<'_>,
    visits: &mut Tally,
) -> Option<i32> {
    out.clear();
    out.push(from);
    let (tx, ty) = surface.coord_of(to);
    let mut current = from;
    let mut total: i32 = 0;
    let mut guard: u32 = 0;
    loop {
        visits.bump();
        let (x, y) = surface.coord_of(current);
        if x == tx && y == ty {
            return Some(total);
        }
        if guard > MAX_ROUTE_NODES {
            return None;
        }
        guard = guard.saturating_add(1);
        let next = surface.node_of(
            x.saturating_add(tx.saturating_sub(x).signum()),
            y.saturating_add(ty.saturating_sub(y).signum()),
        )?;
        if terms.bars(clusters, current, next) {
            return None;
        }
        let cost = surface.step_cost_between(current, next)?;
        total = total.checked_add(terms.step(surface, current, next, cost))?;
        out.push(next);
        current = next;
    }
}

/// Smooth `path` into `out`: legal by construction, and never more expensive
/// than the input.
///
/// An input that is not itself a legal walk is **refused** rather than
/// smoothed — `out` is left empty — because the alternative is pricing an
/// illegal step and summing it into the prefix array, which with overflow
/// checks on in every profile is a panic inside a tick.
///
/// A shortcut and the sub-path it replaces are both priced on `terms`, so
/// smoothing never cuts back into a zone, or into ground never seen, that the
/// refinement went round. Every visit of its loops is counted in `visits`
/// ([`Scratch::visits`]).
fn smooth_costed(
    surface: &Surface,
    clusters: &Clusters,
    path: &[Node],
    out: &mut Vec<Node>,
    (line, prefix): (&mut Vec<Node>, &mut Vec<i32>),
    terms: Terms<'_>,
    visits: &mut Tally,
) {
    let lookahead = clusters.shape().smooth_lookahead;
    out.clear();
    let Some(first) = path.first().copied() else {
        return;
    };
    prefix.clear();
    prefix.push(0);
    let mut total: i32 = 0;
    for pair in path.windows(2) {
        visits.bump();
        let (Some(from), Some(to)) = (pair.first().copied(), pair.get(1).copied()) else {
            out.clear();
            return;
        };
        let Some(step) = surface.step_cost_between(from, to) else {
            out.clear();
            return;
        };
        total = total.saturating_add(terms.step(surface, from, to, step));
        prefix.push(total);
    }
    out.push(first);
    let mut index = 0_usize;
    while index.saturating_add(1) < path.len() {
        visits.bump();
        let limit = index
            .saturating_add(lookahead)
            .min(path.len().saturating_sub(1));
        let mut chosen = index.saturating_add(1);
        let mut ahead = limit;
        while ahead > index.saturating_add(1) {
            visits.bump();
            let (Some(from), Some(to)) = (path.get(index).copied(), path.get(ahead).copied())
            else {
                break;
            };
            let budget = prefix
                .get(ahead)
                .copied()
                // E7: cannot miss: `ahead` and `index` are inside the prefix array the walk built
                .unwrap_or(0)
                // E7: cannot miss: as above
                .saturating_sub(prefix.get(index).copied().unwrap_or(0));
            if let Some(cost) = straight_walk(surface, clusters, (from, to), line, terms, visits)
                && cost <= budget
            {
                for node in line.iter().skip(1) {
                    visits.bump();
                    out.push(*node);
                }
                chosen = ahead;
                break;
            }
            ahead = ahead.saturating_sub(1);
        }
        if chosen == index.saturating_add(1)
            && let Some(node) = path.get(index.saturating_add(1)).copied()
        {
            out.push(node);
        }
        index = chosen;
    }
}
