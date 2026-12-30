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
//! ([`crate::pathing::route`], "Smoothing can only remove cost") and priced by
//! the step, so its cost is not the rank. Where another place's walk may cost
//! less than the first's, the walks themselves are priced and decide; where none
//! may, none is priced. So the answer is the place whose served walk costs
//! least, ties to the lowest key. Two bounds say which walks may:
//!
//! * a walk costs at least the straight line, whatever lies between, and at
//!   least the shortest way over the columns. The line is asked first; where
//!   [`WALKS_WORTH_A_SEARCH`] more walks may still cost less than the best of a
//!   few, something long lies between, and one search over the columns
//!   ([`crate::pathing::reach`]) says the shortest way to every place left
//!   ([`shortest_ways`]). No rank bounds a walk from below: a corner cut may save a climb, and under a surcharge
//!   the search charges a whole edge where the walk pays by the step;
//! * the walk of a way that fits one route costs at most the way's price at the
//!   fog price again ([`most_of`]). It may cost more than the way's price: an
//!   edge whose ends are seen may be walked round by seen ground.
//!
//! [`take_soonest`] asks one question of a list, and its search stops at the
//! answer. [`settle_ways`] finds the way to every place, for a caller that asks
//! many questions of one list with [`settled_soonest`]: one search however many
//! it asks, and each walk priced at most once.
//!
//! Nothing here allocates: the places are the scratch's own list, which has
//! room for more than any table or grid the world ranks.

use crate::pathing::MAX_ROUTE_NODES;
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
    /// The least any walk to it may cost, where a search over the columns said
    /// so, or nothing.
    floor: i64,
    /// What the served walk to it costs, once priced.
    walk: Option<i64>,
}

/// The price of a place no way was found to yet.
const UNFOUND: i32 = i32::MAX;

/// The most that the walk served along a way at `price` may cost, or [`UNFOUND`]
/// where the way may be longer than one route: the router chains the rest from
/// where the first stops, by a way of its own.
fn most_of(graph: &Graph<'_>, price: i32) -> i32 {
    let most = graph.price.most(price);
    // A step costs at least the cheapest one, so a dearer walk may have more
    // columns than a route holds.
    let whole = i32::try_from(MAX_ROUTE_NODES)
        // E7: cannot miss: the constant fits
        .unwrap_or(0)
        .saturating_mul(graph.surface.costs().cheapest().get());
    if most < whole { most } else { UNFOUND }
}

/// The places a walker chooses among ([`Scratch::places`]): one list is asked of
/// one start over one graph, and is cleared for the next.
impl Scratch {
    /// Forget every place.
    pub(crate) fn clear_places(&mut self) {
        self.places.clear();
    }

    /// How many places are on the list.
    pub(crate) fn place_count(&self) -> usize {
        self.places.len()
    }

    /// The names of the places on the list.
    pub(crate) fn place_tags(&self) -> impl Iterator<Item = u32> + '_ {
        self.places.iter().map(|place| place.tag)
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
                floor: 0,
                walk: None,
            });
        }
        joined
    }
}

impl Scratch {
    /// How many places the list holds.
    pub(crate) fn places_listed(&self) -> usize {
        self.places.len()
    }
}

/// The place on `scratch`'s list that a walker at `start` reaches soonest over
/// `graph`, paying no surcharge, by its tag; it is taken off the list, so asked
/// again the answer is the next. `None` once none is left that it reaches.
///
/// The last place left is the answer unsearched: a place is listed only where a
/// way joins it to `start` ([`Scratch::add_place`]), and the router serves a
/// walk between any two columns a way joins.
pub(crate) fn take_soonest(graph: &Graph<'_>, scratch: &mut Scratch, start: Node) -> Option<u32> {
    let surcharge = Surcharge::NONE;
    loop {
        let index = match scratch.places.len() {
            0 => return None,
            1 => 0,
            _ => {
                find_ways(graph, surcharge, scratch, start, Until::Soonest);
                match closest(graph, surcharge, scratch, start, |_| true) {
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

/// Find the way a walker at `start`, paying `surcharge`, takes to every place
/// on `scratch`'s list, for [`settled_soonest`] to choose among.
pub(crate) fn settle_ways(
    graph: &Graph<'_>,
    surcharge: Surcharge<'_>,
    scratch: &mut Scratch,
    start: Node,
) {
    find_ways(graph, surcharge, scratch, start, Until::Every);
}

/// Of the places on `scratch`'s list that `admits` says yes to, by tag, the one
/// the walker reaches soonest, by its tag, once [`settle_ways`] has found the
/// ways to them over the same `graph`, `surcharge` and `start`. The list stands,
/// for the next question; a walk priced for this one is not priced again.
pub(crate) fn settled_soonest(
    graph: &Graph<'_>,
    surcharge: Surcharge<'_>,
    scratch: &mut Scratch,
    start: Node,
    admits: impl Fn(u32) -> bool,
) -> Option<u32> {
    loop {
        match closest(graph, surcharge, scratch, start, &admits) {
            Ok(index) => return scratch.places.get(index?).map(|place| place.tag),
            // Its walk is not served, so it is no place to go for any question.
            Err(index) => {
                scratch.places.swap_remove(index);
            }
        }
    }
}

/// Of the places the search settled that `admits` says yes to, the index of the
/// one whose served walk costs least, ties to the lowest key.
///
/// # Errors
///
/// The index of a place whose walk is not served.
fn closest(
    graph: &Graph<'_>,
    surcharge: Surcharge<'_>,
    scratch: &mut Scratch,
    start: Node,
    admits: impl Fn(u32) -> bool,
) -> Result<Option<usize>, usize> {
    scratch.visits.add(scratch.places.len());
    let asked = |place: &&Place| place.settled && admits(place.tag);
    // item 62: a key is unique in a list, here and below.
    let Some(first) = scratch
        .places
        .iter()
        .filter(asked)
        .map(|place| (place.rank, place.key, place.price))
        .min()
    else {
        return Ok(None);
    };
    // The least a place's walk may cost.
    let least =
        |place: &Place| i64::from(graph.surface.heuristic(start, place.node)).max(place.floor);
    let index_of = |scratch: &Scratch, key: u64| scratch.places.iter().position(|p| p.key == key);
    let (_, first_key, first_price) = first;
    scratch.visits.add(scratch.places.len());
    // The most the first's walk may cost.
    let most = i64::from(most_of(graph, first_price));
    let rivalled = scratch.places.iter().filter(asked).any(|place| {
        place.key != first_key
            && (!surcharge.is_none() || (least(place), place.key) < (most, first_key))
    });
    if !rivalled {
        return Ok(index_of(scratch, first_key));
    }
    let mut best: Option<(i64, u64)> = None;
    let mut priced: Option<(i32, u64)> = None;
    let mut walks: usize = 0;
    loop {
        // The next by rank, so that the likeliest is priced first.
        scratch.visits.add(scratch.places.len());
        let next = scratch
            .places
            .iter()
            .enumerate()
            .filter(|(_, place)| asked(place))
            .filter(|(_, place)| priced.is_none_or(|priced| (place.rank, place.key) > priced))
            .filter(|(_, place)| best.is_none_or(|b| (least(place), place.key) < b))
            // item 62: as above.
            .min_by_key(|(_, place)| (place.rank, place.key))
            .map(|(index, place)| (index, *place));
        let Some((index, place)) = next else {
            return Ok(best.and_then(|(_, key)| index_of(scratch, key)));
        };
        if walks == WALKS_BY_THE_LINE
            && let Some((most, key)) = best
        {
            // Once a question: the place is weighed again by what this says.
            walks = walks.saturating_add(1);
            scratch.visits.add(scratch.places.len());
            let left = scratch
                .places
                .iter()
                .filter(asked)
                .filter(|place| place.walk.is_none() && (least(place), place.key) < (most, key))
                .count();
            if left >= WALKS_WORTH_A_SEARCH {
                shortest_ways(graph, scratch, start, most);
                continue;
            }
        }
        priced = Some((place.rank, place.key));
        let cost = if let Some(cost) = place.walk {
            cost
        } else {
            walks = walks.saturating_add(1);
            walk_to(graph, surcharge, scratch, (start, index)).ok_or(index)?
        };
        if best.is_none_or(|best| (cost, place.key) < best) {
            best = Some((cost, place.key));
        }
    }
}

/// How many walks a question prices by the straight line before it asks whether
/// the rest are worth a search over the columns.
///
/// PLACEHOLDER: 8 walks before the rest are counted — main session, at hardening, with the tick's budgets.
const WALKS_BY_THE_LINE: usize = 8;

/// How many walks still to price are worth one search over the columns, which
/// behind a wall across most of the map costs as much as 45 to 75 of them.
///
/// PLACEHOLDER: 48 walks to a search over the columns — main session, at hardening, with the tick's budgets.
const WALKS_WORTH_A_SEARCH: usize = 48;

/// Say of every place the least a walk to it from `start` may cost: what the
/// shortest way over the columns does, by the step and with nothing charged, or
/// past `most` that it is dearer than that.
fn shortest_ways(graph: &Graph<'_>, scratch: &mut Scratch, start: Node, most: i64) {
    let surface = graph.surface;
    let searched = scratch.reach.begin(start).and_then(|()| {
        while let Some((_, cost)) = scratch.reach.next(surface, &mut scratch.expansions)? {
            if cost > most {
                break;
            }
        }
        Ok(())
    });
    scratch.count_reach();
    if searched.is_err() {
        // No bound was learnt, so the line's stands.
        scratch.reach_faults.bump();
        return;
    }
    scratch.visits.add(scratch.places.len());
    for place in &mut scratch.places {
        let least = scratch.reach.cost_at(place.node);
        // A place not settled lies past `most`.
        let least = least.unwrap_or_else(|| most.saturating_add(1));
        place.floor = place.floor.max(least);
    }
}

/// What the served walk from `start` to the place at `index` costs, kept on the
/// place; `None` where the router serves none.
fn walk_to(
    graph: &Graph<'_>,
    surcharge: Surcharge<'_>,
    scratch: &mut Scratch,
    (start, index): (Node, usize),
) -> Option<i64> {
    let node = scratch.places.get(index)?.node;
    match walk_cost_charged(graph, scratch, (start, node), surcharge) {
        Ok(ServedWalk { clear, .. }) => {
            scratch.places.get_mut(index)?.walk = Some(clear);
            Some(clear)
        }
        Err(WalkError::NoPath(_)) => None,
        Err(WalkError::Stalled { .. }) => {
            scratch.stalled.bump();
            None
        }
    }
}

/// How far a search goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Until {
    /// Until no place left can be the soonest: for a walker that pays no
    /// surcharge.
    Soonest,
    /// Until every place has its way.
    Every,
}

/// Search outward from `start`, as far as `until`, for the way the router would
/// take to each place.
fn find_ways(
    graph: &Graph<'_>,
    surcharge: Surcharge<'_>,
    scratch: &mut Scratch,
    start: Node,
    until: Until,
) {
    let mut search = Search {
        graph: *graph,
        surcharge,
        start,
        until,
        left: scratch.places.len(),
        due: UNFOUND,
        best: UNFOUND,
        nearest: 0,
    };
    for place in &mut scratch.places {
        place.price = UNFOUND;
        place.rank = UNFOUND;
        place.settled = false;
        place.walk = None;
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
        if search.is_done() {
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
    start: Node,
    until: Until,
    /// The places not settled.
    left: usize,
    /// The least price of a place found and not settled.
    due: i32,
    /// The least that the walk to a place settled is sure to cost no more than.
    best: i32,
    /// The least that a walk to a place not settled may cost.
    nearest: i32,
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

    /// Whether the search has gone as far as it was asked: no place is left to
    /// be settled, or none of those left can be the soonest.
    fn is_done(&self) -> bool {
        if self.left == 0 || self.until == Until::Every {
            return self.left == 0;
        }
        // At one cost the lowest key decides, so a place that may tie is waited for.
        self.nearest > self.best
    }

    /// Settle every place found at `price` or less.
    fn settle(&mut self, scratch: &mut Scratch, price: i32) {
        scratch.visits.add(scratch.places.len());
        self.due = UNFOUND;
        self.nearest = UNFOUND;
        for place in &mut scratch.places {
            if place.settled {
                continue;
            }
            if place.price <= price {
                place.settled = true;
                self.left = self.left.saturating_sub(1);
                self.best = self.best.min(most_of(&self.graph, place.price));
            } else {
                self.due = self.due.min(place.price);
                let line = self.graph.surface.heuristic(self.start, place.node);
                self.nearest = self.nearest.min(line);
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
    use crate::math::fixed::{Fx, Sq};
    use crate::pathing::estimate::{Fog, FogPrice};
    use crate::pathing::route::{Zone, ZoneMask};
    use crate::pathing::surface::Surface;
    use crate::runner::MatchSettings;
    use crate::tables::{ColumnBox, SeatId};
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
    /// cost under `surcharge`.
    fn asked(
        world: &World,
        rounds: usize,
        surcharge: Surcharge<'_>,
        check: impl FnMut(&Graph<'_>, &mut Scratch, Node, &[(Node, i64)]),
    ) {
        let Some((graph, mut scratch)) = world.graph(SEAT).zip(world.new_scratch()) else {
            panic!("seat 0's graph and a scratch for it");
        };
        asked_over(&graph, &mut scratch, rounds, surcharge, check);
    }

    /// [`asked`], over `graph`.
    fn asked_over(
        graph: &Graph<'_>,
        scratch: &mut Scratch,
        rounds: usize,
        surcharge: Surcharge<'_>,
        mut check: impl FnMut(&Graph<'_>, &mut Scratch, Node, &[(Node, i64)]),
    ) {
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
                    let walk = walk_cost_charged(graph, scratch, ends, surcharge);
                    let walk = walk.unwrap_or_else(|error| panic!("{ends:?}: {error:?}"));
                    (node, walk.clear)
                })
                .collect();
            check(graph, scratch, start, &places);
        }
    }

    /// What a seat has not seen of a map its scouts crossed: every column but
    /// those within eight of a few straight walks.
    fn scouted(surface: &Surface) -> Vec<bool> {
        let [width, height, _] = surface.size();
        let mut unseen: Vec<bool> = (0..surface.node_count()).map(|_| true).collect();
        for (at, step) in [
            ([20, 40], [3, 1]),
            ([360, 30], [-2, 3]),
            ([190, 370], [1, -3]),
            ([30, 300], [3, -1]),
            ([200, 190], [0, 3]),
        ] {
            for pace in 0..110 {
                let [x, y] = [at[0] + step[0] * pace, at[1] + step[1] * pace];
                for (dx, dy) in (-8..=8).flat_map(|dx| (-8..=8).map(move |dy| (dx, dy))) {
                    let [x, y] = [x + dx, y + dy];
                    if (0..width).contains(&x)
                        && (0..height).contains(&y)
                        && let Some(node) = surface.node_of(x, y)
                        && let Some(column) = unseen.get_mut(crate::math::index::row(node))
                    {
                        *column = false;
                    }
                }
            }
        }
        unseen
    }

    /// Over ground a seat has seen in strips the answer is still the place whose
    /// served walk costs least, and each walk lies within its bounds.
    #[test]
    fn a_scouted_patchwork_moves_no_answer() {
        for seed in [20, 99, 1234] {
            let world = world_on(seed, true);
            let Some((told, mut scratch)) = world.graph(SEAT).zip(world.new_scratch()) else {
                panic!("seat 0's graph and a scratch for it");
            };
            let unseen = scouted(told.surface);
            let graph = Graph {
                price: FogPrice::of_rules(Fog::Unknown(&unseen), world.rules()),
                ..told
            };
            let zones = threats([(70, 128), (180, 90), (128, 190)]);
            for surcharge in [Surcharge::NONE, Surcharge::new(&zones, 4)] {
                asked_over(
                    &graph,
                    &mut scratch,
                    45,
                    surcharge,
                    |graph, scratch, start, places| {
                        list(graph, scratch, start, places);
                        settle_ways(graph, surcharge, scratch, start);
                        for place in &scratch.places {
                            let walk = walk_of(places, place.tag);
                            let least = graph.surface.heuristic(start, place.node);
                            assert!(i64::from(least) <= walk, "{least} for {walk}");
                            let most = most_of(graph, place.price);
                            let bounded = !surcharge.is_none() || walk <= i64::from(most);
                            assert!(bounded, "{most} for {walk}");
                        }
                        let found = settled_soonest(graph, surcharge, scratch, start, |_| true);
                        assert_eq!(found, least_of(places, |_| true), "from {start}");
                        if surcharge.is_none() {
                            list(graph, scratch, start, places);
                            assert_eq!(take_soonest(graph, scratch, start), found);
                        }
                    },
                );
            }
        }
    }

    /// Clusters of one map strung on one winding way, each walled but for a gap to
    /// the next, the first [`HALF`] of them unseen but for the gaps and a way
    /// round beside each.
    fn winding(surface: &mut Surface, size: i32) -> (Vec<[i32; 2]>, Vec<bool>) {
        let [width, height, _] = surface.size();
        let [across, down] = [width, height].map(|side| side.div_euclid(size));
        let middle = size.div_euclid(2);
        let string: Vec<[i32; 2]> = (0..down)
            .flat_map(|y| {
                (0..across).map(move |x| [if y % 2 == 0 { x } else { across - 1 - x }, y])
            })
            .collect();
        let mut unseen = Vec::new();
        for node in 0..surface.node_count() {
            let (x, y) = surface.coord_of(node);
            let [cluster, inside] =
                [i32::div_euclid, i32::rem_euclid].map(|part| [part(x, size), part(y, size)]);
            let at = string.iter().position(|one| *one == cluster).unwrap_or(0);
            let beside = |other: Option<&[i32; 2]>| {
                other.is_some_and(|[nx, ny]| {
                    let [dx, dy] = [nx - cluster[0], ny - cluster[1]];
                    let edge = |d: i32| match d {
                        0 => middle,
                        1 => size - 1,
                        _ => 0,
                    };
                    inside == [edge(dx), edge(dy)]
                })
            };
            let gap = beside(string.get(at + 1)) || at > 0 && beside(string.get(at - 1));
            let rim = inside.iter().any(|on| *on == 0 || *on == size - 1);
            surface.set_top(node, if rim && !gap { 30 } else { 20 });
            let round = inside[1] == middle - 7
                || (middle - 7..=middle).contains(&inside[1])
                    && [0, 1, size - 2, size - 1].contains(&inside[0]);
            unseen.push(at < HALF && !(gap || round));
        }
        (string, unseen)
    }

    /// How many of [`winding`]'s clusters are half seen.
    const HALF: usize = 20;

    /// The way to one place runs through cluster after cluster whose gaps are seen
    /// and whose middles are not, so its walk goes round in each and costs far more
    /// than the way ranks at: the other place is the soonest, though its way ranks
    /// after.
    #[test]
    fn walks_round_unseen_ground_add_up_and_are_priced() {
        let world = world_on(20, true);
        let Some((told, mut scratch)) = world.graph(SEAT).zip(world.new_scratch()) else {
            panic!("seat 0's graph and a scratch for it");
        };
        let (mut surface, mut clusters) = (told.surface.clone(), told.clusters.clone());
        let size = clusters.size();
        let (string, unseen) = winding(&mut surface, size);
        clusters.rebuild_all_served(&surface, &mut scratch);
        let graph = Graph {
            surface: &surface,
            clusters: &clusters,
            price: FogPrice::of_rules(Fog::Unknown(&unseen), world.rules()),
        };
        let middle = size.div_euclid(2);
        let node = |at: usize, [dx, dy]: [i32; 2]| {
            let node = string
                .get(at)
                .and_then(|[x, y]| surface.node_of(x * size + dx, y * size + dy));
            node.unwrap_or_else(|| panic!("cluster {at} is on the map"))
        };
        let start = node(HALF, [middle, middle]);
        let mut turned = 0;
        for near in 0..HALF {
            for far in HALF + 1..string.len() {
                let ends = [node(near, [1, middle - 7]), node(far, [middle, middle])];
                let places = ends.map(|end| {
                    let walk =
                        walk_cost_charged(&graph, &mut scratch, (start, end), Surcharge::NONE);
                    (end, walk.unwrap_or_else(|error| panic!("{error:?}")).clear)
                });
                list(&graph, &mut scratch, start, &places);
                settle_ways(&graph, Surcharge::NONE, &mut scratch, start);
                let first = scratch
                    .places
                    .iter()
                    // item 62: a key is unique in a list.
                    .min_by_key(|place| (place.rank, place.key));
                let least = least_of(&places, |_| true);
                turned += i32::from(first.map(|place| place.tag) != least);
                let found = settled_soonest(&graph, Surcharge::NONE, &mut scratch, start, |_| true);
                assert_eq!(found, least, "{near} and {far}: {places:?}");
                list(&graph, &mut scratch, start, &places);
                assert_eq!(take_soonest(&graph, &mut scratch, start), least);
            }
        }
        assert!(
            turned > 0,
            "a walk costs more than one its way ranks before"
        );
    }

    /// Between every two clusters of one row lies a sill lowest in its middle, and
    /// the way over it is found by its high ends: the walk cuts the climb, so it
    /// costs far less than its way ranks at, and is the soonest all the same.
    #[test]
    fn a_corner_that_saves_a_climb_moves_no_answer() {
        let world = world_on(20, true);
        let Some((told, mut scratch)) = world.graph(SEAT).zip(world.new_scratch()) else {
            panic!("seat 0's graph and a scratch for it");
        };
        let (mut surface, mut clusters) = (told.surface.clone(), told.clusters.clone());
        let size = clusters.size();
        let middle = size.div_euclid(2);
        for node in 0..surface.node_count() {
            let (x, y) = surface.coord_of(node);
            let [across, down] = [x, y].map(|at| at.rem_euclid(size));
            let (near, off) = (across.min(size - 1 - across), (down - middle).abs());
            let top = match y.div_euclid(size) {
                3 if near <= 6 && off <= 6 => 20 + i16::try_from(off).unwrap_or(0),
                3 if off == 0 => 20,
                4 if off < middle => 20,
                // The one way between the two rows.
                3 | 4 if x == middle && (down >= middle || y >= 4 * size) => 20,
                _ => 40,
            };
            surface.set_top(node, top);
        }
        clusters.rebuild_all_served(&surface, &mut scratch);
        let graph = Graph {
            surface: &surface,
            clusters: &clusters,
            price: told.price,
        };
        let node = |x, row: i32| {
            let node = surface.node_of(x, row * size + middle);
            node.unwrap_or_else(|| panic!("({x}, {row}) is on the map"))
        };
        let far = threats([(300, 350), (330, 350), (350, 350)]);
        let start = node(middle, 3);
        let mut turned = 0;
        for surcharge in [Surcharge::NONE, Surcharge::new(&far, 4)] {
            for sill in (200..380).step_by(8) {
                for level in (200..380).step_by(5) {
                    let places = [node(sill, 3), node(level, 4)].map(|end| {
                        let walk = walk_cost_charged(&graph, &mut scratch, (start, end), surcharge);
                        (end, walk.unwrap_or_else(|error| panic!("{error:?}")).clear)
                    });
                    let least = least_of(&places, |_| true);
                    list(&graph, &mut scratch, start, &places);
                    settle_ways(&graph, surcharge, &mut scratch, start);
                    let first = scratch
                        .places
                        .iter()
                        // item 62: a key is unique in a list.
                        .min_by_key(|place| (place.rank, place.key));
                    turned += i32::from(first.map(|place| place.tag) != least);
                    let found = settled_soonest(&graph, surcharge, &mut scratch, start, |_| true);
                    assert_eq!(found, least, "{sill} and {level}: {places:?}");
                    if surcharge.is_none() {
                        list(&graph, &mut scratch, start, &places);
                        assert_eq!(take_soonest(&graph, &mut scratch, start), least);
                    }
                }
            }
        }
        assert!(turned > 0, "a walk costs less than one its way ranks after");
    }

    /// Two places at one cost, the one of the lower key across a border whose way
    /// bends to a transition and so is found after the other's: the lower key is
    /// the answer, so the search waits for a place that may tie.
    #[test]
    fn a_tie_goes_to_the_lowest_key_though_its_way_is_found_last() {
        let world = world_on(20, true);
        let Some((told, mut scratch)) = world.graph(SEAT).zip(world.new_scratch()) else {
            panic!("seat 0's graph and a scratch for it");
        };
        let (mut surface, mut clusters) = (told.surface.clone(), told.clusters.clone());
        let size = clusters.size();
        for node in 0..surface.node_count() {
            surface.set_top(node, 20);
        }
        clusters.rebuild_all_served(&surface, &mut scratch);
        let graph = Graph::clear(&surface, &clusters);
        let node = |x, y| {
            let node = surface.node_of(x, y);
            node.unwrap_or_else(|| panic!("({x}, {y}) is on the map"))
        };
        for row in 0..size {
            let start = node(4 * size - 6, 4 * size + row);
            let ends = [
                node(4 * size + 4, 4 * size + row),
                node(4 * size - 16, 4 * size + row),
            ];
            let places = ends.map(|end| {
                let walk = walk_cost_charged(&graph, &mut scratch, (start, end), Surcharge::NONE);
                (end, walk.unwrap_or_else(|error| panic!("{error:?}")).clear)
            });
            list(&graph, &mut scratch, start, &places);
            assert_eq!(
                take_soonest(&graph, &mut scratch, start),
                least_of(&places, |_| true),
                "row {row}: {places:?}"
            );
        }
    }

    /// Behind a long wall every place is near by the line and far by the walk: the
    /// answer is still the soonest, for a list asked once and taken in order, and
    /// a search over the columns spares most of the walks.
    #[test]
    fn a_long_list_behind_a_wall_is_not_walked_one_by_one() {
        let world = world_on(20, true);
        let Some((told, mut scratch)) = world.graph(SEAT).zip(world.new_scratch()) else {
            panic!("seat 0's graph and a scratch for it");
        };
        let (mut surface, mut clusters) = (told.surface.clone(), told.clusters.clone());
        for node in 0..surface.node_count() {
            let (x, y) = surface.coord_of(node);
            if y == 200 && (x - 190).abs() < 100 {
                let top = i16::try_from(surface.top(node) + 9);
                surface.set_top(node, top.unwrap_or(i16::MAX));
            }
        }
        clusters.rebuild_all_served(&surface, &mut scratch);
        let graph = Graph {
            surface: &surface,
            clusters: &clusters,
            price: told.price,
        };
        let near = |x, y| {
            let mut columns = (0..12).filter_map(|up| surface.node_of(x, y - up));
            columns.find(|node| surface.walkable(*node))
        };
        let start = near(190, 196).unwrap_or_else(|| panic!("ground by the wall"));
        let zones = threats([(110, 230), (290, 215), (190, 260)]);
        for surcharge in [Surcharge::NONE, Surcharge::new(&zones, 4)] {
            let places: Vec<(Node, i64)> = (0..7)
                .flat_map(|down| (0..10).map(move |across| (across, down)))
                .filter_map(|(across, down)| near(154 + across * 8, 213 + down * 8))
                .filter(|end| graph.connected(start, *end))
                .map(|end| {
                    let walk = walk_cost_charged(&graph, &mut scratch, (start, end), surcharge);
                    (end, walk.unwrap_or_else(|error| panic!("{error:?}")).clear)
                })
                .collect();
            assert!(places.len() > 60, "{}", places.len());
            list(&graph, &mut scratch, start, &places);
            settle_ways(&graph, surcharge, &mut scratch, start);
            scratch.reset_counters();
            for part in 1..=5 {
                let admits = |tag: u32| tag.is_multiple_of(part);
                let found = settled_soonest(&graph, surcharge, &mut scratch, start, admits);
                assert_eq!(found, least_of(&places, admits), "{part}: {places:?}");
                for place in &scratch.places {
                    assert!(place.floor <= walk_of(&places, place.tag), "{place:?}");
                }
                if part == 1 {
                    let walks = scratch.walks();
                    assert!(matches!(walks, Ok(8..=24)), "{walks:?} walks");
                }
            }
            assert_eq!(scratch.reach_faults(), Ok(0));
            // A short list is not worth the search, and none is made.
            let short: Vec<(Node, i64)> = places.iter().take(30).copied().collect();
            list(&graph, &mut scratch, start, &short);
            settle_ways(&graph, surcharge, &mut scratch, start);
            let found = settled_soonest(&graph, surcharge, &mut scratch, start, |_| true);
            assert_eq!(found, least_of(&short, |_| true));
            assert!(scratch.places.iter().all(|place| place.floor == 0));
            if surcharge.is_none() {
                list(&graph, &mut scratch, start, &places);
                let mut costs = Vec::new();
                while let Some(tag) = take_soonest(&graph, &mut scratch, start) {
                    costs.push((walk_of(&places, tag), tag));
                }
                assert_eq!(costs.len(), places.len());
                assert!(costs.is_sorted(), "{costs:?}");
            }
        }
    }

    /// The zones' columns laid out are the columns the zones hold.
    #[test]
    fn a_zone_mask_holds_what_its_zones_hold() {
        let world = world_on(20, true);
        let Some(graph) = world.graph(SEAT) else {
            panic!("seat 0's graph");
        };
        let mut mask = ZoneMask::new(graph.surface.node_count());
        let mut zones = threats([(2, 3), (380, 200), (128, 190)]).to_vec();
        // Between columns, over the map's edge, and off it.
        let half = Fx::from_raw(Fx::ONE.raw() >> 1);
        for (x, y) in [(200, 40), (-1, 300), (-90, 60)] {
            for (more, wide) in [
                (Fx::from_raw(0), half),
                (half, half),
                (Fx::from_raw(58_982), half),
            ] {
                let [x, y] = [x, y].map(|at| Fx::from_voxels(at).saturating_add(more));
                zones.push(Zone::Disc {
                    centre: [x, y, Fx::from_raw(0)],
                    limit: Sq::of_radius(Fx::from_voxels(2).saturating_add(wide)),
                });
            }
        }
        zones.extend(ColumnBox::new([300, 5], [340, 9]).map(Zone::Box));
        // Laid out twice, so nothing of the first is left.
        for zones in [threats([(60, 60), (90, 200), (250, 300)]).to_vec(), zones] {
            let plain = Surcharge::new(&zones, 4);
            assert!(mask.lay(graph.surface, &zones) > 0);
            let laid = plain.laid_out(&mask);
            for node in 0..graph.surface.node_count() {
                let held = plain.holds(graph.surface, node);
                assert_eq!(laid.holds(graph.surface, node), held, "{node}");
            }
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
                Surcharge::NONE,
                |graph, scratch, start, places| {
                    list(graph, scratch, start, places);
                    let found = take_soonest(graph, scratch, start);
                    let least = (0_u32..)
                        .zip(places)
                        // item 62: a tag is unique in a list.
                        .min_by_key(|(tag, (_, cost))| (*cost, *tag));
                    assert_eq!(found, least.map(|(tag, _)| tag), "from {start}: {places:?}");
                },
            );
        }
    }

    /// A served walk costs no more than its way's price at the fog price.
    #[test]
    fn a_walk_costs_no_more_than_its_ways_price_allows() {
        for (seed, mapped) in [(0xca5c_aded, true), (20, true), (99, false)] {
            let mut settled = 0;
            asked(
                &world_on(seed, mapped),
                60,
                Surcharge::NONE,
                |graph, scratch, start, places| {
                    list(graph, scratch, start, places);
                    find_ways(graph, Surcharge::NONE, scratch, start, Until::Every);
                    for place in scratch.places.iter().filter(|place| place.settled) {
                        let walk = walk_of(places, place.tag);
                        let most = most_of(graph, place.price);
                        assert!(walk <= i64::from(most), "{most} for {walk}");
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
        let world = world_on(20, true);
        asked(
            &world,
            6,
            Surcharge::NONE,
            |graph, scratch, start, places| {
                list(graph, scratch, start, places);
                let mut costs = Vec::new();
                while let Some(tag) = take_soonest(graph, scratch, start) {
                    costs.push((walk_of(places, tag), tag));
                }
                assert_eq!(costs.len(), places.len());
                assert!(costs.is_sorted(), "{costs:?}");
            },
        );
    }

    /// Discs of 24 columns round `centres`: what a commander that keeps clear of
    /// known threats pays to cross.
    fn threats(centres: [(i16, i16); 3]) -> [Zone; 3] {
        centres.map(|(x, y)| Zone::Disc {
            centre: [Fx::from_voxels(x), Fx::from_voxels(y), Fx::from_raw(0)],
            limit: Sq::of_radius(Fx::from_voxels(24)),
        })
    }

    /// The tag of the place whose walk costs least of those `admits` says yes to.
    fn least_of(places: &[(Node, i64)], admits: impl Fn(u32) -> bool) -> Option<u32> {
        (0_u32..)
            .zip(places)
            .filter(|(tag, _)| admits(*tag))
            // item 62: a tag is unique in a list.
            .min_by_key(|(tag, (_, cost))| (*cost, *tag))
            .map(|(tag, _)| tag)
    }

    /// A list settled once answers every question of it as if it were asked
    /// alone, whether the walker pays to cross a threat or not, and no walk is
    /// priced twice.
    #[test]
    fn a_settled_list_answers_each_question_by_the_walk() {
        let zones = threats([(70, 128), (180, 90), (128, 190)]);
        for (seed, mapped) in [(0xca5c_aded, true), (20, true), (99, false), (1234, true)] {
            let world = world_on(seed, mapped);
            for surcharge in [Surcharge::NONE, Surcharge::new(&zones, 4)] {
                asked(&world, 45, surcharge, |graph, scratch, start, places| {
                    list(graph, scratch, start, places);
                    scratch.reset_counters();
                    settle_ways(graph, surcharge, scratch, start);
                    for part in 1..=5 {
                        let admits = |tag: u32| tag.is_multiple_of(part);
                        let found = settled_soonest(graph, surcharge, scratch, start, admits);
                        assert_eq!(found, least_of(places, admits), "from {start}: {places:?}");
                    }
                    let priced = scratch.walks().map(usize::try_from);
                    assert!(
                        matches!(priced, Ok(Ok(walks)) if walks <= places.len()),
                        "{priced:?} walks for {} places",
                        places.len()
                    );
                });
            }
        }
    }

    /// Between two places one of whose ways skirts a threat, the walker that pays
    /// to cross one goes to the shorter walk, though the search charged its way
    /// for a whole edge.
    #[test]
    fn a_way_charged_for_a_whole_edge_is_not_dropped_for_it() {
        let world = world_on(20, true);
        let Some((graph, mut scratch)) = world.graph(SEAT).zip(world.new_scratch()) else {
            panic!("seat 0's graph and a scratch for it");
        };
        let node = |x, y| {
            let node = graph.surface.node_of(x, y);
            node.unwrap_or_else(|| panic!("({x}, {y}) is on the map"))
        };
        let zones = threats([(70, 128), (180, 90), (128, 190)]);
        let surcharge = Surcharge::new(&zones, 4);
        let start = node(171, 109);
        let ends = [node(163, 155), node(193, 118)];
        let places = ends.map(|end| {
            let walk = walk_cost_charged(&graph, &mut scratch, (start, end), surcharge);
            (end, walk.unwrap_or_else(|error| panic!("{error:?}")).clear)
        });
        assert!(walk_of(&places, 1) < walk_of(&places, 0), "{places:?}");
        list(&graph, &mut scratch, start, &places);
        settle_ways(&graph, surcharge, &mut scratch, start);
        let ranks = |tag: u32| {
            let place = scratch.places.iter().find(|place| place.tag == tag);
            place.map(|place| place.rank)
        };
        assert!(ranks(1) > ranks(0), "the way to the second ranks over");
        let found = settled_soonest(&graph, surcharge, &mut scratch, start, |_| true);
        assert_eq!(found, Some(1));
    }
}
