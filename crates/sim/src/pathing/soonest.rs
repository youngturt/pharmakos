// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which of many places one walker reaches soonest (M7's `sense1c-reads`;
//! `docs/design/targeting.md`, "Nearest").
//!
//! **One search from the walker**, whatever the number of places: from its own
//! column over the transitions of the graph, outward by the price the router
//! chooses a way by, so each place is met by the way the router would take to
//! it. Each way is ranked by what its steps cost without the fog price, as
//! [`ServedWalk::clear`] is, a surcharge included where the walker pays one.
//!
//! The walk a unit is served is that way with its corners cut
//! ([`crate::pathing::route`], "Smoothing can only remove cost"), so what a way
//! ranks at lies within [`slack`] of what its walk costs. Where another place
//! ranks within that of the first, the walks themselves are priced and decide;
//! where none does, none is priced. So the answer is the
//! place whose served walk costs least, ties to the lowest key.
//!
//! Nothing here allocates: the places are the scratch's own list, which has
//! room for more than any table or grid the world ranks.

use crate::pathing::estimate::{ServedWalk, WalkError, walk_cost_charged};
use crate::pathing::graph::Graph;
use crate::pathing::route::{Surcharge, abstract_begin, insert_endpoint};
use crate::pathing::search::{Bound, Scratch, sweep_served};
use crate::pathing::surface::Node;

/// One place a walker may go.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Place {
    /// The cluster its column lies in.
    cluster: u16,
    /// What decides between two at one cost, the lowest first: unique in a list.
    key: u64,
    /// The caller's own name for it.
    tag: u32,
    /// The column it is walked to at.
    node: Node,
    /// The price of the best way found, or [`UNFOUND`].
    price: i32,
    /// What that way ranks at.
    rank: i32,
    /// Whether no better way is left to find.
    settled: bool,
}

/// The price of a place no way was found to yet.
const UNFOUND: i32 = i32::MAX;

/// The most a way's rank lies from its served walk's cost, over or under: a
/// corner cut saves less than an eighth of a way, and `crossing`, the cost of
/// one cluster's edge, for the bend to the first transition and from the last.
/// `a_way_ranks_within_its_slack_of_the_walk` below holds it.
const fn slack(rank: i32, crossing: i32) -> i32 {
    // A rank is a sum of positive steps.
    (rank >> 3).saturating_add(crossing)
}

/// The places a walker chooses among ([`Scratch::places`]).
impl Scratch {
    /// Forget every place.
    pub(crate) fn clear_places(&mut self) {
        self.places.clear();
    }

    /// Keep the places `holds` says yes to, by tag.
    pub(crate) fn keep_places(&mut self, mut holds: impl FnMut(u32) -> bool) {
        self.places.retain(|place| holds(place.tag));
    }

    /// Whether a place named `tag` is on the list.
    pub(crate) fn holds_place(&self, tag: u32) -> bool {
        self.places.iter().any(|place| place.tag == tag)
    }

    /// Add the place named `tag`, walked to at the column `node`, where a way
    /// joins it to `start`; whether one does. `key` decides ties.
    pub(crate) fn add_place(
        &mut self,
        graph: &Graph<'_>,
        start: Node,
        node: Node,
        (key, tag): (u64, u32),
    ) -> bool {
        let joined = graph.surface.walkable(node) && graph.connected(start, node);
        if joined {
            self.places.push(Place {
                cluster: graph.clusters.cluster_of(node),
                key,
                tag,
                node,
                price: UNFOUND,
                rank: UNFOUND,
                settled: false,
            });
        }
        joined
    }
}

/// The place on `scratch`'s list that a walker at `start` reaches soonest over
/// `graph`, paying `surcharge`, by its tag; it is taken off the list, so asked
/// again the answer is the next. `None` once none is left that it reaches.
pub(crate) fn take_soonest(
    graph: &Graph<'_>,
    surcharge: Surcharge<'_>,
    scratch: &mut Scratch,
    start: Node,
) -> Option<u32> {
    loop {
        let index = match scratch.places.len() {
            0 => return None,
            1 => 0,
            _ => {
                find_ways(graph, surcharge, scratch, start);
                match closest(graph, surcharge, scratch, start) {
                    Ok(index) => index?,
                    // Its walk is not served, so it is no place to go.
                    Err(index) => {
                        scratch.places.swap_remove(index);
                        continue;
                    }
                }
            }
        };
        return Some(scratch.places.swap_remove(index).tag);
    }
}

/// Of the places the search settled, the index of the one whose served walk
/// costs least, ties to the lowest key.
///
/// # Errors
///
/// The index of a place whose walk is not served.
fn closest(
    graph: &Graph<'_>,
    surcharge: Surcharge<'_>,
    scratch: &mut Scratch,
    start: Node,
) -> Result<Option<usize>, usize> {
    let crossing = crossing(graph);
    scratch.visits.add(scratch.places.len());
    let settled = |place: &&Place| place.settled;
    // item 62: a key is unique in a list, here and below.
    let Some(first) = scratch
        .places
        .iter()
        .filter(settled)
        .map(|place| (place.rank, place.key))
        .min()
    else {
        return Ok(None);
    };
    // The least a place's walk may cost, by the way found and by the line.
    let least = |place: &Place| {
        let line = graph.surface.heuristic(start, place.node);
        line.max(place.rank.saturating_sub(slack(place.rank, crossing)))
    };
    let index_of = |scratch: &Scratch, key: u64| scratch.places.iter().position(|p| p.key == key);
    let (_, first_key) = first;
    scratch.visits.add(scratch.places.len());
    let rivalled = scratch
        .places
        .iter()
        .filter(settled)
        .any(|place| place.key != first_key && (least(place), place.key) < first);
    if !rivalled {
        return Ok(index_of(scratch, first_key));
    }
    let walk = |scratch: &mut Scratch, index: usize, node: Node| match walk_cost_charged(
        graph,
        scratch,
        (start, node),
        surcharge,
    ) {
        Ok(ServedWalk { clear, .. }) => Ok(clear),
        Err(WalkError::NoPath(_)) => Err(index),
        Err(WalkError::Stalled { .. }) => {
            scratch.stalled.bump();
            Err(index)
        }
    };
    let mut best: Option<(i64, u64)> = None;
    let mut priced: Option<(i32, u64)> = None;
    loop {
        // The next by rank, so that the likeliest is priced first.
        scratch.visits.add(scratch.places.len());
        let next = scratch
            .places
            .iter()
            .enumerate()
            .filter(|(_, place)| place.settled)
            .filter(|(_, place)| priced.is_none_or(|priced| (place.rank, place.key) > priced))
            .filter(|(_, place)| best.is_none_or(|b| (i64::from(least(place)), place.key) < b))
            // item 62: as above.
            .min_by_key(|(_, place)| (place.rank, place.key))
            .map(|(index, place)| (index, *place));
        let Some((index, place)) = next else {
            return Ok(best.and_then(|(_, key)| index_of(scratch, key)));
        };
        priced = Some((place.rank, place.key));
        let cost = walk(scratch, index, place.node)?;
        if best.is_none_or(|best| (cost, place.key) < best) {
            best = Some((cost, place.key));
        }
    }
}

/// What walking one cluster's edge costs.
fn crossing(graph: &Graph<'_>) -> i32 {
    let cardinal = graph.surface.costs().cheapest().get();
    graph.clusters.size().saturating_mul(cardinal)
}

/// Search outward from `start` until every place that may be the soonest has the
/// way the router would take to it.
fn find_ways(graph: &Graph<'_>, surcharge: Surcharge<'_>, scratch: &mut Scratch, start: Node) {
    let mut search = Search {
        graph: *graph,
        surcharge,
        crossing: crossing(graph),
        due: UNFOUND,
        best: UNFOUND,
    };
    for place in &mut scratch.places {
        place.price = UNFOUND;
        place.rank = UNFOUND;
        place.settled = false;
    }
    // item 62: a key is unique in a list.
    scratch
        .places
        .sort_unstable_by_key(|place| (place.cluster, place.key));
    scratch.visits.add(scratch.places.len());

    let clusters = graph.clusters;
    let mut edges = core::mem::take(&mut scratch.start_edges);
    insert_endpoint(graph.surface, clusters, scratch, start, None, &mut edges);
    let home = clusters.cluster_of(start);
    let beside = scratch.places.partition_point(|place| place.cluster < home);
    if scratch
        .places
        .get(beside)
        .is_some_and(|place| place.cluster == home)
    {
        let inside = Bound::Cluster(clusters.of_node(), home);
        sweep_served(graph.surface, inside, scratch, start, true);
        search.offer_from(scratch, home, (0, 0), start);
    }
    abstract_begin(scratch);
    for (target, cost) in &edges {
        scratch.visits.bump();
        search.relax(scratch, (0, 0), start, (*target, *cost));
    }
    scratch.start_edges = edges;

    while let Some(item) = scratch.pop_open_abstract() {
        if item.f >= search.due {
            search.settle(scratch, item.f);
        }
        if search.is_done(item.f) {
            return;
        }
        scratch.abstract_close(item.n);
        scratch.abstract_expansions.bump();
        search.expand(scratch, item.n, item.f);
    }
    search.settle(scratch, UNFOUND - 1);
}

/// One search under way.
struct Search<'a> {
    graph: Graph<'a>,
    surcharge: Surcharge<'a>,
    crossing: i32,
    /// The least price of a place found and not settled.
    due: i32,
    /// The least rank of a place settled.
    best: i32,
}

impl Search<'_> {
    /// The price and the rank of an edge between two columns that costs `cost`.
    fn price(&self, (from, to): (Node, Node), cost: i32) -> (i32, i32) {
        let surface = self.graph.surface;
        let (priced, _) = self.graph.price.step(from, to, cost);
        if self.surcharge.holds(surface, from) || self.surcharge.holds(surface, to) {
            (self.surcharge.charge(priced), self.surcharge.charge(cost))
        } else {
            (priced, cost)
        }
    }

    /// Whether no place still to be settled, each at `price` or more, can be
    /// the soonest.
    fn is_done(&self, price: i32) -> bool {
        let rank = self.graph.price.least(price);
        self.best != UNFOUND && rank.saturating_sub(slack(rank, self.crossing)) > self.best
    }

    /// Settle every place found at `price` or less.
    fn settle(&mut self, scratch: &mut Scratch, price: i32) {
        scratch.visits.add(scratch.places.len());
        self.due = UNFOUND;
        for place in &mut scratch.places {
            if place.settled {
                continue;
            }
            if place.price <= price {
                place.settled = true;
                self.best = self.best.min(place.rank);
            } else {
                self.due = self.due.min(place.price);
            }
        }
    }

    /// Offer the place at `index` a way of `price` and `rank`.
    fn offer(&mut self, scratch: &mut Scratch, index: usize, (price, rank): (i32, i32)) {
        if let Some(place) = scratch.places.get_mut(index)
            && (price, rank) < (place.price, place.rank)
        {
            place.price = price;
            place.rank = rank;
            self.due = self.due.min(price);
        }
    }

    /// Offer every place in `cluster` the way through the column `from`, reached
    /// at `here`, from which `scratch` holds a sweep of the cluster.
    fn offer_from(&mut self, scratch: &mut Scratch, cluster: u16, here: (i32, i32), from: Node) {
        let mut index = scratch
            .places
            .partition_point(|place| place.cluster < cluster);
        while let Some(place) = scratch.places.get(index).copied()
            && place.cluster == cluster
        {
            scratch.visits.bump();
            if let Some(cost) = scratch.cost_of(place.node) {
                let edge = self.price((from, place.node), cost);
                self.offer(scratch, index, plus(here, edge));
            }
            index = index.saturating_add(1);
        }
    }

    /// Reach the transition `target` over an edge from `from` that costs `cost`.
    fn relax(
        &self,
        scratch: &mut Scratch,
        here: (i32, i32),
        from: Node,
        (target, cost): (u32, i32),
    ) {
        let Some(cell) = self.graph.clusters.abstract_cell(target) else {
            return;
        };
        let (price, rank) = plus(here, self.price((from, cell), cost));
        scratch.queue_ranked(target, price, rank);
    }

    /// Take the way to the transition `node`, at `price`, on: to the places in
    /// its cluster and over its edges.
    fn expand(&mut self, scratch: &mut Scratch, node: u32, price: i32) {
        let clusters = self.graph.clusters;
        let Some(cell) = clusters.abstract_cell(node) else {
            return;
        };
        let here = (price, scratch.abstract_rank(node));
        let (cluster, slot) = clusters.split_abstract(node);
        let tag = clusters.cluster_of(cell);
        self.reach_places(scratch, (tag, slot), here, cell);
        let (to, costs) = clusters.intra_edges(cluster, slot);
        let first = cluster.saturating_mul(clusters.max_trans());
        for (slot, cost) in to.iter().zip(costs) {
            scratch.visits.bump();
            // E7: cannot miss: the numbering spans a `u32` (`Clusters::abstract_capacity`)
            if let Ok(target) = u32::try_from(first.saturating_add(usize::from(*slot))) {
                self.relax(scratch, here, cell, (target, *cost));
            }
        }
        let (to, costs) = clusters.inter_edges(cluster, slot);
        for (target, cost) in to.iter().zip(costs) {
            scratch.visits.bump();
            self.relax(scratch, here, cell, (*target, *cost));
        }
    }

    /// Offer the places in the cluster `tag` the way through its transition
    /// `slot`, at the column `cell`.
    fn reach_places(
        &mut self,
        scratch: &mut Scratch,
        (tag, slot): (u16, usize),
        here: (i32, i32),
        cell: Node,
    ) {
        let graph = self.graph;
        let mut index = scratch.places.partition_point(|place| place.cluster < tag);
        while let Some(place) = scratch.places.get(index).copied()
            && place.cluster == tag
        {
            scratch.visits.bump();
            let Some(field) = graph.clusters.field(graph.surface, place.node) else {
                // A cluster that keeps no fields is swept from the transition.
                let inside = Bound::Cluster(graph.clusters.of_node(), tag);
                sweep_served(graph.surface, inside, scratch, cell, true);
                self.offer_from(scratch, tag, here, cell);
                return;
            };
            if let Some(cost) = field.cost(slot) {
                let edge = self.price((cell, place.node), cost);
                self.offer(scratch, index, plus(here, edge));
            }
            index = index.saturating_add(1);
        }
    }
}

/// One way's price and rank, and an edge's.
fn plus((price, rank): (i32, i32), (more, by): (i32, i32)) -> (i32, i32) {
    // E7: rule: as the router's own search adds them, a cost past `i32::MAX` is
    // the dearest way there is; the loader refuses a map whose dearest path passes it
    (price.saturating_add(more), rank.saturating_add(by))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::MatchSettings;
    use crate::tables::SeatId;
    use crate::{RulesTable, World, WorldConfig};
    use std::path::Path;

    /// Seat 0, whose graph every case asks.
    const SEAT: SeatId = SeatId::new(0);

    /// A three-seat world on `seed`, its map seen by seat 0 where `mapped`.
    fn world_on(seed: u64, mapped: bool) -> World {
        let rules = RulesTable::load(Path::new("../../rules/rules.v1.json"))
            .unwrap_or_else(|error| panic!("the rules: {error}"));
        let mut world = World::new(&WorldConfig {
            match_seed: seed,
            seats: 3,
            match_settings: MatchSettings {
                segment_lengths_ms: rules.segment_lengths_ms().to_vec(),
                round_limit: 4,
                first_round: None,
            },
            rules,
        })
        .unwrap_or_else(|error| panic!("a world: {error:?}"));
        if mapped {
            world.know_ground_directly(SEAT);
        }
        world
    }

    /// Ask `rounds` choices of one walker among a few and many places, from
    /// `world`'s own dice, and hand each to `check` with what its places' walks
    /// cost.
    fn asked(
        world: &World,
        rounds: usize,
        mut check: impl FnMut(&Graph<'_>, &mut Scratch, Node, &[(Node, i64)]),
    ) {
        let Some((graph, mut scratch)) = world.graph(SEAT).zip(world.new_scratch()) else {
            panic!("seat 0's graph and a scratch for it");
        };
        let mut dice: u64 = 0x9E37_79B9;
        let mut column = |from: Option<Node>| loop {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            let Ok(node) = Node::try_from(dice % u64::from(graph.surface.node_count())) else {
                continue;
            };
            let joined = from.is_none_or(|from| graph.connected(from, node));
            if graph.surface.walkable(node) && joined {
                return node;
            }
        };
        for count in [3, 12, 40].into_iter().cycle().take(rounds) {
            let start = column(None);
            let places: Vec<(Node, i64)> = (0..count)
                .map(|_| {
                    let node = column(Some(start));
                    let ends = (start, node);
                    let walk = walk_cost_charged(&graph, &mut scratch, ends, Surcharge::NONE);
                    let walk = walk.unwrap_or_else(|error| panic!("{ends:?}: {error:?}"));
                    (node, walk.clear)
                })
                .collect();
            check(&graph, &mut scratch, start, &places);
        }
    }

    /// Put `places` on `scratch`'s list, each named and keyed by its index.
    fn list(graph: &Graph<'_>, scratch: &mut Scratch, start: Node, places: &[(Node, i64)]) {
        scratch.clear_places();
        for (tag, (node, _)) in (0_u32..).zip(places) {
            assert!(scratch.add_place(graph, start, *node, (u64::from(tag), tag)));
        }
    }

    /// What the served walk to the place named `tag` costs.
    fn walk_of(places: &[(Node, i64)], tag: u32) -> i64 {
        let Some((_, cost)) = places.get(crate::math::index::row(tag)) else {
            panic!("no place {tag}");
        };
        *cost
    }

    /// The one search's answer is the place whose served walk costs least, on
    /// ground the seat has seen and on ground it has not.
    #[test]
    fn the_soonest_place_is_the_one_whose_walk_costs_least() {
        for (seed, mapped) in [(0xca5c_aded, true), (20, true), (99, false)] {
            asked(
                &world_on(seed, mapped),
                60,
                |graph, scratch, start, places| {
                    list(graph, scratch, start, places);
                    let found = take_soonest(graph, Surcharge::NONE, scratch, start);
                    let least = (0_u32..)
                        .zip(places)
                        // item 62: a tag is unique in a list.
                        .min_by_key(|(tag, (_, cost))| (*cost, *tag));
                    assert_eq!(found, least.map(|(tag, _)| tag), "from {start}: {places:?}");
                },
            );
        }
    }

    /// What a way ranks at lies within [`slack`] of what its served walk costs,
    /// above it or below.
    #[test]
    fn a_way_ranks_within_its_slack_of_the_walk() {
        for (seed, mapped) in [(0xca5c_aded, true), (20, true), (99, false)] {
            let mut settled = 0;
            asked(
                &world_on(seed, mapped),
                60,
                |graph, scratch, start, places| {
                    list(graph, scratch, start, places);
                    find_ways(graph, Surcharge::NONE, scratch, start);
                    let slack = |rank| i64::from(slack(rank, crossing(graph)));
                    for place in scratch.places.iter().filter(|place| place.settled) {
                        let walk = walk_of(places, place.tag);
                        let apart = i64::from(place.rank) - walk;
                        assert!(
                            apart.abs() <= slack(place.rank),
                            "{} for {walk}",
                            place.rank
                        );
                        settled += 1;
                    }
                },
            );
            assert!(settled > 100, "{settled} ways");
        }
    }

    /// Asked again, the list answers the next place, each once, and then none.
    #[test]
    fn a_list_is_taken_soonest_first() {
        asked(&world_on(20, true), 6, |graph, scratch, start, places| {
            list(graph, scratch, start, places);
            let mut costs = Vec::new();
            while let Some(tag) = take_soonest(graph, Surcharge::NONE, scratch, start) {
                costs.push((walk_of(places, tag), tag));
            }
            assert_eq!(costs.len(), places.len());
            assert!(costs.is_sorted(), "{costs:?}");
        });
    }
}
