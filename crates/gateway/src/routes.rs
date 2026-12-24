// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The adapter between `plan-core`'s [`TravelEstimator`] seam and the sim's
//! travel estimator.
//!
//! Decisions-log item 100 (1) puts this file here and says why:
//!
//! > item 61's frozen signature is amended to what
//! > `crates/sim/src/pathing/estimate.rs` exports -- the first parameter is
//! > the sim's `&Surface` rather than the world, item 90's `Speed` is a seventh
//! > parameter, and `Estimate` carries an additive `fogged` field;
//! > plan-core's `TravelEstimator::estimate(start, goal)` stays the seam, and
//! > the adapter that owns a surface, a cluster decomposition, a scratch and a
//! > speed and implements it lives in the gateway, T13's, **because plan-core
//! > has no world**.
//!
//! # The asking seat's graph
//!
//! [`RouteAdapter`] borrows the graph the asking seat is answered from
//! ([`World::graph`] for [`Purpose::Estimate`]): its columns as the seat was
//! told of them, their decomposition, and the fog price over the columns it has
//! never seen. It searches in the match's one planning scratch
//! ([`PlanningScratch`]). The sim keeps that graph for each seat beside the one
//! every unit walks ([`pharmakos_sim::pathing::graph`]), so nothing here builds
//! one.
//!
//! * **One measure.** `estimate_route`, `get_map_summary`'s `travel_ms` and
//!   `resolve_refs`' candidates all price the walk the router would serve over
//!   that one graph ([`pharmakos_sim::pathing::estimate`],
//!   [`crate::targeting`]), so a chip, a binding and a route agree by
//!   construction: `crates/gateway/tests/targeting.rs`'s
//!   `every_lull_reads_and_plays_on_as_its_save_does` holds them equal at every
//!   Lull of a three-round match, live and resumed. The Push walks the true
//!   ground, so a walk agrees with them where the seat knows the ground as it
//!   stands.
//! * **The graph is already settled.** The sim mends each graph in the tick
//!   that changes the ground under it, and nothing steps the world in a Lull.
//! * **No stepping.** The adapter holds a surface, a decomposition and a mask
//!   by shared reference and no `World`: a surface answers "is this step legal
//!   and what does it cost", the clusters "is there a route at all", and
//!   neither can step anything (AGENTS.md section 3 rule 2, "no dry runs").
//!
//! Item 61 rules out a cache of estimates, routes or per-unit paths, and there
//! is none. plan-core asks two questions of each leg, its estimate and whether
//! it is a bound, and one search answers both, so the adapter keeps the answer
//! to the last leg it was asked, for the call that made it.
//!
//! # One scratch, the hosted match's
//!
//! A [`Scratch`] is the searches' working memory: dense arrays, one entry per
//! column, megabytes on the shipped map, which every search overwrites by an
//! epoch stamp, so that an answer never depends on what the scratch held
//! before (that is what lets the sim keep one for a whole match, and what a
//! restored match's hash chain proves at every resume). Every planning read
//! used to make its own and drop it, which cost a few megabytes of zeroes per
//! call: several times P3's 1 ms bar for `estimate_route` on its own (S3's
//! `p3est`, on `cert3`'s measurement). [`PlanningScratch`] is made once, at
//! the match's first planning read, kept by the [`crate::host::Host`], and
//! lent to each read in turn: the route estimate here, and
//! [`crate::targeting`]'s rankings, sites and previews. It holds no answer and
//! is no part of the match: never hashed, never saved, and a resumed match
//! makes its own. Every loan asks the sim whether the scratch fits the graph
//! it is lent for ([`Scratch::serves`]) and refuses one that does not: a
//! search over a scratch sized for another graph answers nothing true.
//!
//! # Fog
//!
//! The mask comes with the seat's graph, one entry a column, `true` where the
//! seat has never seen it ([`pharmakos_sim::ground::GroundTables::unseen`]). A
//! leg with a step on such a column is an upper bound: `is_fogged` says so,
//! plan-core renders it "at most", and the editor draws it dashed.
//!
//! # A fault is raised, not read as "no route"
//!
//! plan-core's [`TravelEstimator`] answers `Option`: `None` is the
//! connectivity oracle's "no route", a normal answer. A fault in the query
//! itself -- no scratch for the map, a scratch that does not fit the graph,
//! the scratch already borrowed, a walk the
//! sim could not price ([`pharmakos_sim::pathing::estimate::EstimateError`]),
//! a negative tick count -- is not "no route", and the trait has no way to say
//! so; changing it is plan-core's (carried). So the adapter keeps the first
//! fault it meets ([`RouteAdapter::take_fault`]) and its caller raises it as a
//! typed error after the call, rather than drawing an unreachable leg over a
//! bug.

use pharmakos_proto::said;
use std::cell::{Cell, RefCell, RefMut};

use pharmakos_plan_core::travel::{Estimate, TravelEstimator};
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_sim::pathing::{Graph, Node, Purpose, Scratch, Speed, estimate};
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::world::World;

use crate::error::Error;

/// The hosted match's one search scratch for planning reads (the module
/// docs, "One scratch").
///
/// A `RefCell` because every reader holds the host by shared reference and a
/// search needs `&mut Scratch`; an `Option` because the scratch is made at the
/// first read that searches, so that opening a match cannot fail on it and a
/// match nobody plans in never pays for it. Single-threaded, and lent for one
/// search at a time: a read that finds it already lent is a fault, raised
/// typed, never a second scratch made on the quiet.
///
/// It counts the scratches it has made ([`PlanningScratch::made`]): none
/// before the first read that borrows it and one for the rest of the match,
/// which is the whole of the lane's claim and what its tests hold it to.
///
/// `Debug` by hand: [`Scratch`] is a dense arena and printing it would be
/// megabytes of nothing (`missing_debug_implementations` is denied
/// workspace-wide, so the impl has to exist).
pub struct PlanningScratch {
    scratch: RefCell<Option<Scratch>>,
    /// How many scratches [`PlanningScratch::lend`] has made.
    made: Cell<u32>,
}

impl std::fmt::Debug for PlanningScratch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PlanningScratch")
            .field("made", &self.made.get())
            .finish_non_exhaustive()
    }
}

impl Default for PlanningScratch {
    fn default() -> PlanningScratch {
        PlanningScratch::new()
    }
}

impl PlanningScratch {
    /// No scratch yet: the first [`PlanningScratch::lend`] makes it.
    #[must_use]
    pub const fn new() -> PlanningScratch {
        PlanningScratch {
            scratch: RefCell::new(None),
            made: Cell::new(0),
        }
    }

    /// The scratch, for one search over `graph`, made now if this is the
    /// match's first.
    ///
    /// Every caller hands it a graph of the hosted world's. A match's graphs
    /// are all of one shape, which does not change while it is hosted (a voxel
    /// edit moves no column and no cluster's edge, and a resume restores into
    /// the map its config line generated), so the scratch made for the first
    /// read fits every later one. That is checked and not
    /// assumed: every loan asks [`Scratch::serves`], because a search over a
    /// scratch sized for another graph ends with a non-answer the caller
    /// could not tell from "no route".
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the scratch is already lent (a
    /// read that searches inside another read's search); when the map and
    /// cluster edge do not size one, which the world's own construction would
    /// already have refused; and when the scratch the match holds does not
    /// fit the graph it is asked for.
    pub fn lend(&self, graph: &Graph<'_>) -> Result<RefMut<'_, Scratch>, Error> {
        let mut held = self.scratch.try_borrow_mut().map_err(|_| {
            Error::internal(said!(
                "a planning read found the match's search scratch already in use"
            ))
        })?;
        if held.is_none() {
            let made = self.made.get().checked_add(1).ok_or_else(|| {
                Error::internal(said!(
                    "the count of search scratches a match has made passed what it counts"
                ))
            })?;
            *held = Scratch::for_map(graph.surface, graph.clusters.size());
            if held.is_some() {
                self.made.set(made);
            }
        }
        let scratch = RefMut::filter_map(held, Option::as_mut).map_err(|_| {
            Error::internal(said!(
                "this map and cluster edge do not size a search scratch"
            ))
        })?;
        if !graph.is_served_by(&scratch) {
            return Err(Error::internal(said!(
                "the match's search scratch does not fit the graph a planning read searches"
            )));
        }
        Ok(scratch)
    }

    /// How many scratches this has made: none until a read borrows it, and
    /// one from then on. A read borrows before it searches, and a read that
    /// resolves a seal borrows before it knows whether any step reads the
    /// map, so the scratch can be made by a read that then searches nothing.
    /// More than one would be a scratch made per read again, which is the
    /// cost the lane removed.
    #[must_use]
    pub const fn made(&self) -> u32 {
        self.made.get()
    }

    /// How many walks the scratch has priced since it was made, or `None`
    /// while no read has needed it: the sim's own tally
    /// ([`Scratch::walks`]), for a test that holds a read to pricing none.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the scratch is lent, or its
    /// tally passed what it counts.
    pub fn walks(&self) -> Result<Option<u64>, Error> {
        let held = self.scratch.try_borrow().map_err(|_| {
            Error::internal(said!(
                "the match's search scratch is in use and its tally cannot be read"
            ))
        })?;
        held.as_ref()
            .map(|scratch| {
                scratch.walks().map_err(|_| {
                    Error::internal(said!(
                        "the search scratch's walk tally passed what it counts"
                    ))
                })
            })
            .transpose()
    }

    /// The search work done in the scratch since it was made, or `None`
    /// while no read has needed it: the sim's own counts of what its
    /// searches popped and visited ([`Scratch::expansions`],
    /// [`Scratch::abstract_expansions`], [`Scratch::visits`]), summed.
    /// Nothing resets them, so the sum only grows, and every read that
    /// searches moves it: a ranking, a clear estimate and a fogged one
    /// alike, where [`PlanningScratch::walks`] counts a ranker's walks alone.
    /// For a test that holds every read to the one scratch.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the scratch is lent, or a count
    /// or their sum passed what it counts.
    pub fn work(&self) -> Result<Option<u64>, Error> {
        let held = self.scratch.try_borrow().map_err(|_| {
            Error::internal(said!(
                "the match's search scratch is in use and its work cannot be read"
            ))
        })?;
        let past = || Error::internal(said!("the search scratch's work passed what it counts"));
        held.as_ref()
            .map(|scratch| {
                let pops = scratch.expansions().map_err(|_| past())?;
                let abstract_pops = scratch.abstract_expansions().map_err(|_| past())?;
                let visits = scratch.visits().map_err(|_| past())?;
                pops.checked_add(abstract_pops)
                    .and_then(|sum| sum.checked_add(visits))
                    .ok_or_else(past)
            })
            .transpose()
    }
}

/// The graph `seat` is answered from: its own ground's, never the one its
/// units walk.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a seat the match has not got: a token
/// names a seat of its match.
pub(crate) fn graph_told(world: &World, seat: SeatId) -> Result<Graph<'_>, Error> {
    world
        .graph(seat, Purpose::Estimate)
        .ok_or_else(|| Error::internal("a planning read asks for a seat the match has not got"))
}

/// A leg, and what the sim answered of it.
type Asked = (Voxel, Voxel, Option<pharmakos_sim::pathing::Estimate>);

/// The sim's travel estimator over the graph one seat is answered from,
/// searching in the match's planning scratch, at the commander's speed.
///
/// `Debug` by hand: a held fault is an [`Error`] in a `Cell`, which derives
/// none.
pub struct RouteAdapter<'a> {
    graph: Graph<'a>,
    /// The match's one planning scratch, borrowed for each query
    /// ([`RouteAdapter::query`]) and never held across one.
    scratch: &'a PlanningScratch,
    speed: Speed,
    /// The last leg asked (the module docs, "The asking seat's graph").
    last: Cell<Option<Asked>>,
    /// The first fault a query met since the last [`RouteAdapter::take_fault`]
    /// (the module docs, "A fault is raised").
    fault: Cell<Option<Error>>,
}

impl std::fmt::Debug for RouteAdapter<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RouteAdapter")
            .field("nodes", &self.columns())
            .field("cluster_voxels", &self.cluster_voxels())
            .field("speed", &self.speed)
            .field("scratch", self.scratch)
            .finish_non_exhaustive()
    }
}

impl<'a> RouteAdapter<'a> {
    /// The estimator over the graph `seat` is answered from in `world`,
    /// searching in `scratch`, at the commander's speed.
    ///
    /// `speed` is the walker the editor renders a route at, which is the
    /// commander until a playbook names another (item 57). The adapter keeps
    /// the graph and none of the rest of the world.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a seat the match has not got.
    pub fn over(
        world: &'a World,
        seat: SeatId,
        scratch: &'a PlanningScratch,
    ) -> Result<RouteAdapter<'a>, Error> {
        Ok(RouteAdapter {
            graph: graph_told(world, seat)?,
            scratch,
            speed: Speed::commander_of(world),
            last: Cell::new(None),
            fault: Cell::new(None),
        })
    }

    /// How many columns the graph has.
    #[must_use]
    pub fn columns(&self) -> u32 {
        self.graph.surface.node_count()
    }

    /// The cluster edge the graph was decomposed at, in voxels.
    #[must_use]
    pub const fn cluster_voxels(&self) -> i32 {
        self.graph.clusters.size()
    }

    /// The node a voxel's column is, or `None` when the voxel is off the map.
    fn node_of(&self, at: Voxel) -> Option<Node> {
        self.graph.surface.node_of(at.x, at.y)
    }

    /// The first fault a query has met since this was last asked, taken, so
    /// that the caller of a [`TravelEstimator`] call raises it.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`]: the fault, as the query met it.
    pub fn take_fault(&self) -> Result<(), Error> {
        match self.fault.take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Keep `error` as this adapter's fault, unless one is held already: the
    /// first is the one that explains the rest.
    fn fault(&self, error: Error) {
        let first = match self.fault.take() {
            Some(held) => held,
            None => error,
        };
        self.fault.set(Some(first));
    }

    /// One query, straight through to item 61's function. A voxel off the map
    /// has no route, which is an answer; no scratch for the map, a scratch
    /// that does not fit the graph, a scratch already borrowed and a walk the
    /// sim could not price are faults
    /// ([`RouteAdapter::take_fault`]).
    fn query(&self, from: Voxel, to: Voxel) -> Option<pharmakos_sim::pathing::Estimate> {
        if let Some((start, goal, found)) = self.last.get()
            && (start, goal) == (from, to)
        {
            return found;
        }
        match self.search(from, to) {
            Ok(found) => {
                self.last.set(Some((from, to, found)));
                found
            }
            Err(error) => {
                self.fault(error);
                None
            }
        }
    }

    /// [`RouteAdapter::query`]'s search, or the fault it met.
    fn search(
        &self,
        from: Voxel,
        to: Voxel,
    ) -> Result<Option<pharmakos_sim::pathing::Estimate>, Error> {
        let (Some(start), Some(goal)) = (self.node_of(from), self.node_of(to)) else {
            return Ok(None);
        };
        let mut scratch = self.scratch.lend(&self.graph)?;
        estimate(
            self.graph.surface,
            self.graph.clusters,
            &mut scratch,
            start,
            goal,
            self.graph.price.fog(),
            self.speed,
        )
        .map_err(|error| {
            Error::internal(said!(
                "the sim priced no walk for a route's leg: {}",
                crate::error::engine(&error)
            ))
        })
    }
}

impl TravelEstimator for RouteAdapter<'_> {
    fn estimate(&self, start: Voxel, goal: Voxel) -> Option<Estimate> {
        let found = self.query(start, goal)?;
        // The sim counts ticks as `i32` and plan-core as `u32`; the estimator
        // never returns a negative one, and a conversion is a decision
        // (AGENTS.md section 4.3), so a negative is a fault the caller raises
        // rather than a number nobody meant or a route that is not there.
        let Ok(ticks) = u32::try_from(found.ticks) else {
            self.fault(Error::internal(said!(
                "the estimator priced a leg at {} ticks, below zero",
                found.ticks
            )));
            return None;
        };
        Some(Estimate {
            cost: found.cost,
            ticks,
            legs: found.legs,
        })
    }

    fn is_fogged(&self, start: Voxel, goal: Voxel) -> bool {
        self.query(start, goal).is_some_and(|found| found.fogged)
    }
}

#[cfg(test)]
mod tests {
    use super::{PlanningScratch, RouteAdapter, graph_told};
    use pharmakos_plan_core::travel::TravelEstimator;
    use pharmakos_proto::gp::v1::Voxel;
    use pharmakos_sim::rules::RulesTable;
    use pharmakos_sim::tables::SeatId;
    use pharmakos_sim::world::{World, WorldConfig};

    const SEAT: SeatId = SeatId::new(0);

    fn rules() -> RulesTable {
        RulesTable::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("rules")
                .join("rules.v1.json"),
        )
        .expect("the shipped rules table")
    }

    fn world() -> World {
        World::new(&WorldConfig {
            match_seed: 0x0000_0000_ca5c_aded,
            seats: 2,
            rules: rules(),
            match_settings: pharmakos_sim::runner::MatchSettings::default(),
        })
        .expect("a generated world")
    }

    #[test]
    fn a_route_is_estimated_and_is_a_bound_over_ground_never_seen() {
        let world = world();
        let scratch = PlanningScratch::new();
        let adapter = RouteAdapter::over(&world, SEAT, &scratch).expect("seat 0 plays");
        assert!(adapter.columns() > 0);
        assert_eq!(adapter.cluster_voxels(), world.rules().hpa_cluster_voxels());

        // The commander and its own core beacon: two places the generator put
        // on the same map for the same seat, so a route between them is a
        // route the match itself depends on.
        let seat = SEAT;
        let commander = world.commander_of(seat).expect("seat 0 has a commander");
        let row = world
            .units()
            .ids()
            .iter()
            .position(|id| *id == commander.raw())
            .expect("the commander is in the unit table");
        let start = world
            .units()
            .positions()
            .get(row)
            .copied()
            .map(crate::view::voxel_of)
            .expect("the commander is on the map");
        let beacon = world
            .beacons()
            .seats()
            .iter()
            .position(|held| *held == seat.raw())
            .expect("the seat has a core beacon");
        let goal = world
            .beacons()
            .positions()
            .get(beacon)
            .copied()
            .map(crate::view::voxel_of)
            .expect("the beacon is on the map");

        let found = adapter.estimate(start, goal);
        assert!(
            found.is_some(),
            "a commander can walk to its own core: {start:?} -> {goal:?}"
        );
        assert!(!adapter.is_fogged(start, goal), "the core sees it all");
        let far = places()
            .into_iter()
            .find(|far| adapter.estimate(start, *far).is_some())
            .expect("a way off the core's ground");
        assert!(adapter.is_fogged(start, far), "over ground no sensor sees");
        assert!(adapter.take_fault().is_ok(), "no query faulted");
    }

    #[test]
    fn a_voxel_off_the_map_has_no_route_rather_than_a_panic() {
        let world = world();
        let scratch = PlanningScratch::new();
        let adapter = RouteAdapter::over(&world, SEAT, &scratch).expect("seat 0 plays");
        let off = Voxel { x: -1, y: -1, z: 0 };
        let on = Voxel { x: 0, y: 0, z: 0 };
        assert_eq!(adapter.estimate(off, on), None);
        assert_eq!(adapter.estimate(on, off), None);
        assert!(!adapter.is_fogged(off, on));
        assert!(adapter.take_fault().is_ok(), "off the map is an answer");
    }

    /// Columns spread over the whole map, corner to corner.
    fn places() -> Vec<Voxel> {
        let mut out = Vec::new();
        for x in (8..384).step_by(92) {
            for y in (8..384).step_by(92) {
                out.push(Voxel { x, y, z: 0 });
            }
        }
        out
    }

    /// S3's `p3est`: the match's planning scratch is working memory and no
    /// cache. Each leg's answer from a scratch that has served every other
    /// leg, in either order, is the answer a scratch made for that leg alone
    /// gives.
    #[test]
    fn an_answer_does_not_depend_on_what_the_scratch_held() {
        let world = world();
        let places = places();
        let legs: Vec<(Voxel, Voxel)> = places
            .iter()
            .zip(places.iter().rev())
            .map(|(from, to)| (*from, *to))
            .collect();
        assert!(legs.len() >= 16, "a spread of legs: {}", legs.len());
        let alone: Vec<_> = legs
            .iter()
            .map(|(from, to)| {
                let scratch = PlanningScratch::new();
                let adapter = RouteAdapter::over(&world, SEAT, &scratch).expect("seat 0 plays");
                let found = adapter.estimate(*from, *to);
                assert!(adapter.take_fault().is_ok(), "no query faulted");
                found
            })
            .collect();
        assert!(
            alone.iter().filter(|found| found.is_some()).count() >= 8,
            "most of the spread is walkable, or this compares nothing: {alone:?}"
        );
        let shared = PlanningScratch::new();
        let adapter = RouteAdapter::over(&world, SEAT, &shared).expect("seat 0 plays");
        let forward: Vec<_> = legs
            .iter()
            .map(|(from, to)| adapter.estimate(*from, *to))
            .collect();
        let mut backward: Vec<_> = legs
            .iter()
            .rev()
            .map(|(from, to)| adapter.estimate(*from, *to))
            .collect();
        backward.reverse();
        assert!(adapter.take_fault().is_ok(), "no query faulted");
        assert_eq!(forward, alone, "after every earlier leg");
        assert_eq!(backward, alone, "after every leg, in the other order");
    }

    /// The scratch is made by the first read that searches, and lent for one
    /// search at a time: a read that finds it lent is a fault raised typed,
    /// never a second scratch and never "no route".
    #[test]
    fn the_scratch_is_made_once_and_lent_one_search_at_a_time() {
        use crate::error::Code;
        let world = world();
        let told = graph_told(&world, SEAT).expect("seat 0 plays");
        let scratch = PlanningScratch::new();
        assert_eq!(
            scratch.walks().expect("not lent"),
            None,
            "no read has searched, so there is no scratch"
        );
        assert_eq!(scratch.made(), 0, "and none has been made");
        let lent = scratch.lend(&told).expect("the first loan");
        assert_eq!(scratch.made(), 1, "the first loan makes the scratch");
        assert_eq!(
            scratch.lend(&told).err().map(|error| error.code()),
            Some(Code::Internal),
            "a second loan while the first is out"
        );
        assert_eq!(
            scratch.walks().err().map(|error| error.code()),
            Some(Code::Internal),
            "its tally is not read while it is lent"
        );
        // A route query while the scratch is lent elsewhere is a fault the
        // caller raises, not an unreachable leg.
        let adapter = RouteAdapter::over(&world, SEAT, &scratch).expect("seat 0 plays");
        let [from, to] = [
            Voxel { x: 8, y: 8, z: 0 },
            Voxel {
                x: 100,
                y: 100,
                z: 0,
            },
        ];
        assert_eq!(adapter.estimate(from, to), None);
        assert_eq!(
            adapter.take_fault().err().map(|error| error.code()),
            Some(Code::Internal)
        );
        drop(lent);
        assert_eq!(
            scratch.walks().expect("returned"),
            Some(0),
            "made, and it has priced no walk"
        );
        assert!(scratch.lend(&told).is_ok(), "lent again");
        assert!(
            adapter.estimate(from, to).is_some(),
            "and the query answers"
        );
        assert!(adapter.take_fault().is_ok());
        assert_eq!(
            scratch.made(),
            1,
            "every loan after the first is the same scratch"
        );
    }

    /// A scratch that does not fit the graph it is lent for is refused typed
    /// on that loan and every later one, and nothing is searched in it. The
    /// match's scratch is made for a graph of its own, so the misfit here is
    /// made by lending it for a decomposition at half the cluster edge,
    /// which numbers twice the abstract slots the scratch has (the sim's
    /// searches end over such a scratch, S3's `walk3`, but what they answer
    /// is no answer).
    #[test]
    fn a_scratch_that_does_not_fit_the_graph_is_refused_on_every_loan() {
        use crate::error::Code;
        use pharmakos_sim::pathing::{Clusters, Graph, Scratch};
        let world = world();
        let told = graph_told(&world, SEAT).expect("seat 0 plays");
        let half = told
            .clusters
            .size()
            .checked_div(2)
            .expect("two divides a cluster edge");
        let mut own = Scratch::for_map(told.surface, half).expect("a scratch for the finer graph");
        let other = Clusters::new(
            told.surface,
            told.clusters.shape().with_size(half),
            &mut own,
        )
        .expect("the finer graph");
        let scratch = PlanningScratch::new();
        drop(scratch.lend(&told).expect("made for the world's graph"));
        for attempt in 1..=2 {
            assert_eq!(
                scratch
                    .lend(&Graph::clear(told.surface, &other))
                    .err()
                    .map(|error| error.code()),
                Some(Code::Internal),
                "attempt {attempt}: lent for a graph it was not made for"
            );
        }
        assert_eq!(scratch.made(), 1, "a refused loan makes no second scratch");
        assert_eq!(
            scratch.walks().expect("returned"),
            Some(0),
            "and searches nothing"
        );
        assert!(
            scratch.lend(&told).is_ok(),
            "and the graph it was made for is still served"
        );
    }
}
