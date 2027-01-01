// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The travel estimate (decisions log item 61, amended by item 90 and by lane
//! `p3fix`: a query is priced at the walk the router serves).
//!
//! # The contract, and what it forbids
//!
//! Spec section 11's allowed-estimates row reads *"Pathfinder travel estimates
//! over known terrain; fogged voxels use last-known state or ×1.5 cost"*, and
//! its forbidden column rules out stepping or forking the sim. AGENTS.md §3
//! rule 2 says the same in dependency terms. So [`estimate`] does these things
//! and nothing else:
//!
//! 1. ask the connectivity oracle whether a route can exist at all;
//! 2. price the **walk the router serves** over the graph it is handed
//!    ([`walk_cost`], the function every "nearest" ranks by), each step over
//!    ground the asking seat never saw at the fog price (below, "Fog");
//! 3. divide by the walker's speed, rounding **up**.
//!
//! It never walks a route, never steps or forks the sim and never touches the
//! stepping API: computing a route is a pure function of the graph, the same
//! one the router calls, and nothing it computes is kept.
//!
//! # The served walk
//!
//! The abstract cost is the cost of the **unsmoothed** refinement exactly. On a
//! route that crosses a cluster border, the border's transition node can lie
//! several cells off the straight line, and the smoother cuts that detour for
//! the walker while the abstract cost still charges it: the p90 error was 822
//! per mille on routes of 4 to 8 cells, with the abstract cost up to six times
//! the walk (lane `p3fix`'s step 0, on 1 080 walks over three seeds). Lane
//! `p3fix` first priced only near pairs (two clusters that touch) at the route
//! the router serves; its gateway step prices **every** query so, near
//! or far, because the abstract answer and the served walk are two measures,
//! and a chip's `travel_ms`, `resolve_refs`' binding, `estimate_route`'s
//! answer and the Push's walk must be one. An estimate's cost **is**
//! [`walk_cost`]'s: the same function the sim's
//! [`crate::targeting::Ranker`] ranks by, over the same graph, under no
//! surcharge. `legs` stays the abstract edge count, the first query's.
//!
//! A walk whose route does not fit [`crate::pathing::MAX_ROUTE_NODES`] is
//! priced as the walker walks it: the partial route, then the router's next
//! ask from its end, chained until the goal ([`walk_cost`]'s "The chain
//! ends"). A route the router could not refine (`NoPath::Unrefinable` or
//! `NoPath::Unpriced`) answers `None`, as no route: the walker would be sealed
//! in too. A chain the router broke ([`WalkError::Stalled`]) is
//! [`EstimateError::Stalled`], never "no route" and never an abstract figure
//! standing in.
//!
//! The cost of pricing the walk: a far query now refines and smooths its route
//! as the router does, where it used to stop at the abstract search, whose
//! endpoint sweeps were nearly all of a median far query (about 2 050 pops,
//! item 58 and `tests/pathing_bench.rs`). It runs outside the tick
//! (`estimate_route` in a Lull), so no budget caps it; the gateway step's PR
//! states its counted work and its time.
//!
//! # The error contract
//!
//! Within ±15 % at p90 of walked time on static terrain (G2 measured 2.6 %),
//! and **never optimistic** — the editor's rounding depends on that, so it is
//! part of the contract rather than an implementation detail (item 61). The
//! promise, with its conditions (the owner approved the contract on
//! 2026-11-21): on static terrain, for a walk under no surcharge, counted
//! **from the tick that serves the route** (the owner's reading of item 57:
//! the first ask's wait in the repath queue is not in the promise), with every
//! later re-ask's wait priced, a walker is never later than `ticks`. Four
//! things make it hold here rather than by luck:
//!
//! * a query's cost **is** the served walk's cost, by construction;
//! * `ticks` rounds up ([`ticks_for_cost`]), and the walker's own accumulator
//!   arrives on `ceil(cost * 20 / cost_per_second)` exactly (item 90), so the
//!   two computations of "when does it get there" agree at the tick, for a
//!   walk the router serves in one route;
//! * a walk served in more than one route is priced with the allowance per
//!   extra route, [`Speed::link_ticks`] ([`link_ticks`]): one tick of
//!   rounding, as the walker banks nothing from one route into the next, and
//!   the repath queue's longest wait in the world, which has a bound however
//!   loaded the queue is;
//! * the fog price only ever adds to a step's cost.
//!
//! It is a promise about the ground of the graph priced, the one the seat knows
//! and its units walk by ([`crate::pathing::graph`]; `docs/design/sensing.md`,
//! section 5): where the ground stands otherwise, a unit that meets it looks for
//! a way round and can be later than its seat was quoted.
//!
//! **A chained walk is priced at its re-asks' bound.** A walker at the end of
//! a partial route banks nothing into the next one and waits for the repath
//! queue to serve its next ask (`crate::pathing::router`). The wait has a
//! bound by the queue's own rule and the world's unit ceiling, not by
//! modelling the match ([`link_ticks`]), so [`walk_ticks`] adds it per extra
//! route and the promise holds by construction, slightly pessimistic on a
//! long walk (20 ticks a re-ask at the committed cap, against a walk of at
//! least 20 460 ticks). `tests/pathing.rs`'s
//! `a_chained_walk_arrives_no_later_than_promised` walks real commanders
//! through serpentines of two to five routes.
//!
//! `tests/pathing.rs`'s `the_estimate_is_never_optimistic_at_any_percentile`
//! asserts the **signed** error, not `|error|`: an estimate that came in under
//! the walk is the failure mode, and an absolute-error percentile would hide
//! it. Its P3 tests walk real commanders, map-wide and on short draws.
//!
//! What the estimate does not price: the route surcharge the router applies to
//! a unit under an Attack beacon's avoid areas or on an `AVOID_KNOWN_THREATS`
//! step ([`crate::pathing::route::Surcharge`]). The promise is for a walk
//! under no surcharge, which every ranked choice is (`targeting`'s "Two
//! measures"); a surcharged walk can be later than its estimate.
//!
//! # Fog
//!
//! A step with either end on a column the asking seat has never seen costs
//! ×3/2, truncated ([`FogPrice::step`]): `locomotion.fog_cost_numerator` over
//! `fog_cost_denominator`, section 11's per-cell rule. Such an estimate is an
//! upper bound and says so ([`Estimate::fogged`]), so that a reader is told "at
//! most" and never an ETA (item 61).
//!
//! **The mask is the seat's, and so is the ground under it** (decisions-log
//! item 168 (10)): what the seat has not seen is read as it last knew it, the
//! generated map's until it is told otherwise. So the walk itself is priced
//! under a mask as it is without one, and tells the seat nothing it was not
//! told. The price steers the walk, the estimate's and the unit's alike, round
//! unseen ground where that is cheaper, and slows nobody: a unit pays each step
//! its own cost ([`ServedWalk::clear`]).
//!
//! The fogged estimate is never below what its own walk costs without a mask, and
//! never more than ×3/2 of that, item 61's cap
//! (`fog_never_makes_a_route_look_cheaper`).
//!
//! # No cache
//!
//! P3-a passed with 18 % of headroom, and a cache is hashed state that has to
//! invalidate identically on three platforms. There is none, and adding one is
//! item 61's decision to reopen.
//!
//! # How a caller outside the sim reaches this without naming a stepping API
//!
//! The three things a query needs — the [`Surface`], the [`Clusters`] and a
//! [`Scratch`] — are the graph and a work buffer, and none of them can step
//! anything: [`Surface`] answers "is this step legal and what does it cost",
//! [`Clusters`] answers "is there a route at all", and the scratch holds arrays.
//! The gateway hosts the match, so it lends its own through
//! [`World::graph`](crate::world::World::graph), which gives the asking seat's,
//! with a scratch of its own beside it (AGENTS.md §3 rule 2).
//! A caller that has only a [`Snapshot`](crate::snapshot::Snapshot) can build
//! its own pair from the store the restore rebuilds — but it should not want to:
//! the decomposition is seconds of work, and the whole point of borrowing the
//! host's is that the answer is about the match that is actually running.

use crate::math::quantity::TICK_HZ;
use crate::pathing::MAX_ROUTE_NODES;
use crate::pathing::clusters::Clusters;
use crate::pathing::graph::Graph;
use crate::pathing::route::{
    AbstractResult, NoPath, RouteOutcome, Surcharge, Terms, abstract_search_with,
    route_and_abstract,
};
use crate::pathing::search::{Scratch, Tally, Unanswered};
use crate::pathing::surface::{Node, Surface};
use crate::pathing::ways::Closed;

/// What the query knows about the terrain it is pricing.
///
/// The mask is one entry per column, `true` where the asking seat has never
/// seen it: the seat's own, kept beside what it was told of the ground
/// ([`crate::ground::GroundTables::unseen`]).
#[derive(Clone, Copy, Debug)]
pub enum Fog<'a> {
    /// Everything on the route is known: every edge costs what it costs.
    Clear,
    /// One entry per column, `true` where the seat has not seen it.
    Unknown(&'a [bool]),
}

impl Fog<'_> {
    /// Whether the seat has never seen this column.
    #[must_use]
    pub fn is_unknown(self, node: Node) -> bool {
        match self {
            Fog::Clear => false,
            Fog::Unknown(mask) => usize::try_from(node)
                .ok()
                .and_then(|index| mask.get(index).copied())
                // E7: rule: a column the fog mask does not cover is not unknown
                .unwrap_or(false),
        }
    }
}

/// What a step costs a seat: its own cost, or the fog price where either end is
/// a column the seat has never seen (the module docs' "Fog").
#[derive(Clone, Copy, Debug)]
pub struct FogPrice<'a> {
    fog: Fog<'a>,
    numerator: i32,
    denominator: i32,
}

impl<'a> FogPrice<'a> {
    /// Every step at its own cost.
    pub const CLEAR: FogPrice<'static> = FogPrice {
        fog: Fog::Clear,
        numerator: 1,
        denominator: 1,
    };

    /// `fog`, at the multiplier `rules` state.
    #[must_use]
    pub const fn of_rules(fog: Fog<'a>, rules: &crate::rules::RulesTable) -> FogPrice<'a> {
        FogPrice {
            fog,
            numerator: rules.fog_cost_numerator(),
            denominator: rules.fog_cost_denominator(),
        }
    }

    /// `fog`, at the multiplier `speed` carries.
    #[must_use]
    pub const fn of_speed(fog: Fog<'a>, speed: Speed) -> FogPrice<'a> {
        FogPrice {
            fog,
            numerator: speed.fog_numerator,
            denominator: speed.fog_denominator,
        }
    }

    /// What the seat has never seen.
    #[must_use]
    pub const fn fog(self) -> Fog<'a> {
        self.fog
    }

    /// The price of a step, or of an abstract edge, from `from` to `to` that
    /// costs `cost`, and whether it is the fog price.
    #[must_use]
    pub fn step(self, from: Node, to: Node, cost: i32) -> (i32, bool) {
        if self.fog.is_unknown(from) || self.fog.is_unknown(to) {
            (fog_price(cost, self.numerator, self.denominator), true)
        } else {
            (cost, false)
        }
    }

    /// The most the walk served along a way at `price` costs without it: an edge
    /// is priced by its two ends and walked by the step, so where its ends are
    /// seen and what lies between is not, the walk may go round by seen ground as
    /// long as that is no dearer than the edge at the fog price.
    pub(crate) fn most(self, price: i32) -> i32 {
        fog_price(price, self.numerator, self.denominator)
    }

    /// The price of walking `route`, whether any step of it is at the fog
    /// price, or `None` when a step on it is illegal. Each step priced is
    /// counted in `visits`, as [`crate::pathing::search::route_cost`] counts.
    fn walk(self, surface: &Surface, route: &[Node], visits: &mut Tally) -> Option<(i32, bool)> {
        let mut total: i32 = 0;
        let mut fogged = false;
        for pair in route.windows(2) {
            visits.bump();
            let from = pair.first().copied()?;
            let to = pair.get(1).copied()?;
            let (cost, unseen) = self.step(from, to, surface.step_cost_between(from, to)?);
            total = total.checked_add(cost)?;
            fogged |= unseen;
        }
        Some((total, fogged))
    }
}

/// A travel estimate: item 61's three numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Estimate {
    /// The walk's summed cost, in cost units.
    pub cost: i32,
    /// `ceil(cost * 20 / cost_per_second)` — the tick the walker arrives on.
    pub ticks: i32,
    /// Abstract edges crossed. What the editor draws the polyline from.
    pub legs: u32,
    /// Whether any step of the walk was priced through fog.
    ///
    /// Not one of item 61's three numbers and not part of the estimate: it is
    /// how the caller knows to draw the leg dashed and label it a bound rather
    /// than an ETA (item 57). A caller that ignores it renders a bound as a
    /// promise, which is the one rendering item 61 forbids.
    pub fogged: bool,
}

/// Cost units to ticks, rounding **up** (items 59 and 90).
///
/// A walker adds `cost_per_second` to an integer accumulator each tick and
/// spends one cost unit per [`TICK_HZ`] accumulated, so it finishes a route of
/// cost `c` on tick `ceil(c * 20 / cost_per_second)` exactly. Rounding up is
/// what keeps the estimate one-sided: a unit has not arrived until the tick on
/// which it arrives.
///
/// A speed of zero cannot walk, and the answer is `None` rather than a
/// division by zero.
#[must_use]
#[allow(
    clippy::integer_division,
    reason = "the rounding is the point of the function: the numerator carries the +(cps - 1) that makes the division a ceiling, and the doc comment above is its justification"
)]
pub fn ticks_for_cost(cost: i32, cost_per_second: i32) -> Option<i32> {
    if cost_per_second <= 0 {
        return None;
    }
    if cost <= 0 {
        return Some(0);
    }
    let scaled = i64::from(cost).saturating_mul(i64::from(TICK_HZ));
    let rounded = scaled.saturating_add(i64::from(cost_per_second).saturating_sub(1));
    i32::try_from(rounded / i64::from(cost_per_second)).ok()
}

/// Price one step under fog: integer `cost * numerator / denominator`.
///
/// Item 61 spells the rule as integer `cost * 3 / 2` and bounds the result at
/// **+50 % over the clear estimate**. Integer division in Rust truncates, so
/// that is the arithmetic written here and no rounding term is added: a ceiling
/// would price a one-unit edge at two, which is +100 % and outside the cap the
/// same sentence sets. The fogged total is therefore at most `3/2` of the clear
/// total exactly, which is what `fog_never_makes_a_route_look_cheaper`
/// asserts.
#[must_use]
#[allow(
    clippy::integer_division,
    reason = "item 61 spells the fog multiplier as integer cost * 3 / 2, so the truncation is the rule rather than an accident of the type"
)]
pub fn fog_price(cost: i32, numerator: i32, denominator: i32) -> i32 {
    if denominator <= 0 || numerator <= 0 {
        return cost;
    }
    let scaled = i64::from(cost).saturating_mul(i64::from(numerator));
    // E7: rule: item 61's fog price saturates at the most a cost holds
    i32::try_from(scaled / i64::from(denominator)).unwrap_or(i32::MAX)
}

/// **The estimate query.** `None` means no route exists, and it is a normal,
/// cheap answer: the connectivity oracle decides it before any search runs (a
/// crater seals you in as well as a moat does).
///
/// Item 61 spells the parameters `(world, clusters, scratch, start, goal, fog)`
/// and the result `Estimate { cost, ticks, legs }`. Three things differ, all of
/// them stated in T7's PR body rather than left to be discovered at the call
/// site:
///
/// 1. **A seventh parameter**, [`Speed`]. Item 90 made the walker's speed a
///    per-kind rules row in cost units per second, and `ticks` is the one
///    number of the three that depends on it.
/// 2. **The first parameter is [`Surface`], not `World`.** The estimator needs
///    the columns and the step rule and nothing else, and taking the surface is
///    what makes it structurally unable to reach the stepping API that
///    AGENTS.md §3 rule 2 forbids it. A caller holding a `World` reaches it
///    through `World::surface()`.
/// 3. **[`Estimate`] carries a fourth field**, `fogged`, which is additive and
///    is not one of item 61's three numbers — it is how the caller knows to
///    render the leg as a bound rather than an ETA.
///
/// Everything else item 61 fixes is unchanged: no route from the oracle before
/// any search, `legs` as the abstract-edge count, fog at ×3/2 as integer
/// `cost * 3 / 2`, and no cache. Two sentences of item 61 are amended, with the
/// owner's approval of 2026-11-21: a query is priced at the walk the router
/// serves, plus the allowance per extra route, rather than by the abstract
/// search (the module docs' "The served walk" and "A chained walk is priced at
/// its re-asks' bound"); and "never optimistic" counts from the tick that
/// serves the route (the module docs' "The error contract"). And the fog price
/// is on a step of that walk, not on an abstract edge (the module docs' "Fog";
/// item 168 (10)).
///
/// `fog_numerator` and `fog_denominator` come from the rules table, so the
/// multiplier is data rather than a constant here (AGENTS.md §12).
///
/// # Errors
///
/// [`EstimateError`] when the served walk cannot be priced: a scratch that
/// does not serve this graph, a chain the router broke, or a cost past the
/// estimate's `i32`. `Ok(None)` is no route, the normal answer.
pub fn estimate(
    world: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    start: Node,
    goal: Node,
    fog: Fog<'_>,
    speed: Speed,
) -> Result<Option<Estimate>, EstimateError> {
    // The precondition, checked first, as every public search checks it
    // (`Misfit`): a query refused here has searched nothing and counted
    // nothing.
    if !scratch.serves(world, clusters) {
        return Err(EstimateError::Misfit);
    }
    // A column off the graph has no route at all, as the router says
    // (`NoPath::Unplaced`): no estimate, clear or fogged.
    if clusters.touch(start, goal).is_err() {
        return Ok(None);
    }
    scratch.served_estimates.bump();
    let price = FogPrice::of_speed(fog, speed);
    let walked = match served_walk(
        world,
        clusters,
        scratch,
        (start, goal),
        (Surcharge::NONE, price),
        &mut |_| (),
    ) {
        Ok(walked) => walked,
        // Any `NoPath` is no route: the walker would be sealed in as well.
        Err(WalkError::NoPath(_)) => return Ok(None),
        Err(WalkError::Stalled { partials }) => {
            return Err(EstimateError::Stalled { partials });
        }
    };
    let cost =
        i32::try_from(walked.cost).map_err(|_| EstimateError::PastCost { cost: walked.cost })?;
    // A walker with no speed walks nowhere: no estimate.
    let Some(ticks) = ticks_of(walked.walk(), speed)? else {
        return Ok(None);
    };
    Ok(Some(Estimate {
        cost,
        ticks,
        legs: walked.legs,
        fogged: walked.fogged,
    }))
}

/// A served walk, as [`walk_cost`] prices it: its summed step costs, and how
/// many partial routes it chained before the one that reached the goal.
/// "Nearest" ranks by `clear`; [`walk_ticks`] turns `cost` into the tick the
/// walker arrives on, at the latest.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ServedWalk {
    /// The walk's summed step costs.
    pub cost: i64,
    /// The partial routes before the last: each a re-ask the walker makes
    /// where one stops.
    pub partials: u32,
    /// The walk's cost with every step at its own cost: what "nearest" ranks
    /// by, so that an order told to a seat is the order a walk is chosen in.
    /// [`ServedWalk::cost`] where the graph has no fog price.
    pub clear: i64,
    /// Whether any step of it is at the fog price ([`FogPrice`]), which makes
    /// its cost an upper bound.
    pub fogged: bool,
}

/// The tick a walker arrives on, at the latest, walking `walk` at `speed`:
/// the walk's cost rounded up to the tick once ([`ticks_for_cost`]), and
/// [`Speed::link_ticks`] for each partial route, the most a re-ask can cost it
/// under any load ([`link_ticks`]). **Never
/// optimistic** (decisions-log items 57 and 61): a walk served in one route
/// arrives on exactly this tick; a chained walk on this tick at the latest,
/// and earlier by its rounding and the queue's wait as they fall. The one
/// conversion `estimate_route`, `get_map_summary`'s `travel_ms` and
/// `resolve_refs`' candidates all read.
///
/// `Ok(None)` for a walker with no speed, which walks nowhere.
///
/// # Errors
///
/// [`EstimateError::PastCost`] for a cost past an `i32`, and
/// [`EstimateError::PastTicks`] for a tick count past one: the walk's
/// argument says neither occurs, and each is said rather than truncated.
/// Never another [`EstimateError`]: the conversion searches nothing, and
/// [`ticks_of`] is the same conversion under the error that says so.
pub fn walk_ticks(walk: ServedWalk, speed: Speed) -> Result<Option<i32>, EstimateError> {
    ticks_of(walk, speed).map_err(EstimateError::from)
}

/// [`walk_ticks`] under its own error: the two ways a served walk has no
/// signed 32-bit tick count, and no other.
///
/// # Errors
///
/// [`PastTicks::Cost`] for a cost past an `i32`, and [`PastTicks::Ticks`]
/// for a tick count past one.
pub fn ticks_of(walk: ServedWalk, speed: Speed) -> Result<Option<i32>, PastTicks> {
    let cost = i32::try_from(walk.cost).map_err(|_| PastTicks::Cost { cost: walk.cost })?;
    let Some(ticks) = ticks_for_cost(cost, speed.cost_per_second) else {
        return Ok(None);
    };
    // A `u32` count times an `i32`, plus an `i32`: inside an `i64`.
    let total = i64::from(ticks) + i64::from(walk.partials) * i64::from(speed.link_ticks);
    i32::try_from(total)
        .map(Some)
        .map_err(|_| PastTicks::Ticks { ticks: total })
}

/// Why a served walk has no tick count ([`ticks_of`]): each is the sim
/// disagreeing with its own argument about a walk's size, said rather than
/// truncated ([`EstimateError::PastCost`], [`EstimateError::PastTicks`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PastTicks {
    /// The walk's summed cost passes a signed 32-bit cost.
    Cost {
        /// The walk's summed cost.
        cost: i64,
    },
    /// The walk's ticks, its re-asks' bound included, pass a signed 32-bit
    /// tick count.
    Ticks {
        /// The ticks.
        ticks: i64,
    },
}

impl From<PastTicks> for EstimateError {
    fn from(past: PastTicks) -> EstimateError {
        match past {
            PastTicks::Cost { cost } => EstimateError::PastCost { cost },
            PastTicks::Ticks { ticks } => EstimateError::PastTicks { ticks },
        }
    }
}

/// Why [`estimate`] priced no walk for a query that has a route.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EstimateError {
    /// The scratch handed in does not serve this surface and decomposition
    /// ([`Scratch::serves`]): it was sized for another map or another cluster
    /// edge. Refused before any search, because a search in it would answer
    /// from slots it does not have.
    Misfit,
    /// [`WalkError::Stalled`]: a partial route's next query did not fall, so
    /// the chain that prices the walk could not be trusted to end.
    Stalled {
        /// The partial routes chained before the query that did not fall.
        partials: u32,
    },
    /// The walk's summed cost passes the estimate's `i32`. A chained walk
    /// costs no more than its first query's abstract cost, an `i32` (each
    /// partial route costs at most the refinement prefix it smooths, and the
    /// next query at most the refinement's remainder), so this is the sim
    /// disagreeing with its own argument, said rather than truncated.
    PastCost {
        /// The walk's summed cost.
        cost: i64,
    },
    /// The walk's ticks, its re-asks' bound included, pass a signed 32-bit
    /// tick count: past any match by orders of magnitude, said rather than
    /// truncated.
    PastTicks {
        /// The ticks.
        ticks: i64,
    },
}

impl core::fmt::Display for EstimateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            EstimateError::Misfit => f.write_str(
                "the search scratch was sized for another map or cluster edge than this graph's",
            ),
            EstimateError::Stalled { partials } => write!(
                f,
                "a walk's partial route did not bring its next query closer, after {partials} \
                 partial routes"
            ),
            EstimateError::PastCost { cost } => write!(
                f,
                "a walk costs {cost}, past the estimate's signed 32-bit cost"
            ),
            EstimateError::PastTicks { ticks } => write!(
                f,
                "a walk takes up to {ticks} ticks, past the estimate's signed 32-bit tick count"
            ),
        }
    }
}

impl std::error::Error for EstimateError {}

/// **The cost of the walk the router serves** from `start` to `goal`, near or
/// far, under no surcharge (no ranked choice is walked under one: `targeting`'s
/// "Two measures"): [`route_and_abstract`], the router's own function, written
/// into the scratch's own buffer, and when the route stops short at
/// [`MAX_ROUTE_NODES`] the rest asked for from its end, as the walker asks
/// when it gets there. It is what every "nearest" a unit walks to ranks by
/// (lane `p3fix`): the walk itself, with no estimate standing in for it. The
/// answer is the walk's step costs ([`crate::pathing::search::route_cost`])
/// and how many partial routes it chained ([`ServedWalk`]), which
/// [`walk_ticks`] turns into the tick the walker arrives on at the latest. It
/// steps nothing, and is a pure function of the graph.
///
/// # The chain ends
///
/// A partial route is the first [`MAX_ROUTE_NODES`] columns of the
/// refinement of the abstract graph's best path, and the abstract cost is
/// that refinement's cost exactly (the module docs). From the partial route's
/// last column the rest of that refinement is still a path the abstract
/// search can price: to the next transition node inside the column's own
/// cluster, which the endpoint sweep finds at no more than the refinement's
/// cost, then the same abstract edges. So the next query's abstract cost is
/// at most the last one less the [`PARTIAL_PROGRESS`] steps just walked,
/// each costing at least a cardinal step (the rules hold a diagonal no
/// cheaper). The chain carries that falling cost and holds every query to the
/// fall, so it holds at most the first query's abstract cost divided by
/// `PARTIAL_PROGRESS × cardinal` partial routes: the loop cannot run past it.
/// When that first cost is at most the map's `max_path_cost` (the dearest
/// step times the map's columns, the most any simple walk costs, which an
/// optimal refinement is), the count is at most [`max_partials`] (259 on the
/// shipped map); the chain test asserts the first cost's bound on its chains.
/// A query that does not fall is [`WalkError::Stalled`], never a missing
/// route. `tests/pathing.rs`'s `a_partial_route_chain_spends_its_abstract_cost`
/// holds real chains to the fall, and this module's tests reach `Stalled`
/// with a router that does not progress. At a fog price a query is held to a
/// fall of one: no such count bounds that chain, and its cost does.
///
/// # Errors
///
/// [`Unanswered::Misfit`], before any search and with nothing counted, for a
/// scratch that does not serve this surface and decomposition
/// ([`Scratch::serves`]); otherwise [`WalkError::NoPath`], the router's
/// reason, when it serves no route from where the walk stands, and
/// [`WalkError::Stalled`] when a partial route's next query does not fall as
/// the argument above says it must.
pub fn walk_cost(
    world: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    pair: (Node, Node),
) -> Result<ServedWalk, Unanswered<WalkError>> {
    walk_cost_over(&Graph::clear(world, clusters), scratch, pair)
}

/// [`walk_cost`] over `graph`, at its fog price: the walk a unit of the seat
/// whose graph it is would be served.
///
/// # Errors
///
/// As [`walk_cost`].
pub fn walk_cost_over(
    graph: &Graph<'_>,
    scratch: &mut Scratch,
    pair: (Node, Node),
) -> Result<ServedWalk, Unanswered<WalkError>> {
    if !scratch.serves(graph.surface, graph.clusters) {
        return Err(Unanswered::Misfit);
    }
    walk_cost_in(graph, scratch, pair).map_err(Unanswered::Ran)
}

/// [`walk_cost`] over `graph`, at its fog price, in a scratch already held to
/// [`Scratch::serves`]: behind that door or a resolver's, or the world's own
/// inside a tick, which holds it to the graph as it opens
/// (`World::begin_tick`).
///
/// # Errors
///
/// [`WalkError`], as [`walk_cost`] answers it.
pub(crate) fn walk_cost_in(
    graph: &Graph<'_>,
    scratch: &mut Scratch,
    pair: (Node, Node),
) -> Result<ServedWalk, WalkError> {
    walk_cost_charged(graph, scratch, pair, Surcharge::NONE)
}

/// [`walk_cost_in`] for a walker that pays `surcharge`: the walk it is served,
/// each step into a zone at the multiplier in [`ServedWalk::clear`].
///
/// # Errors
///
/// [`WalkError`], as [`walk_cost`] answers it.
pub(crate) fn walk_cost_charged(
    graph: &Graph<'_>,
    scratch: &mut Scratch,
    pair: (Node, Node),
    surcharge: Surcharge<'_>,
) -> Result<ServedWalk, WalkError> {
    scratch.walks.bump();
    served_walk(
        graph.surface,
        graph.clusters,
        scratch,
        pair,
        (surcharge, graph.price),
        &mut |_| (),
    )
    .map(Walked::walk)
}

/// Whether there is a way between two columns over none of the borders `closed`, by the
/// abstract graph alone: a search that never leaves the ground those borders shut in, in
/// a scratch its caller has already held to [`Scratch::serves`].
pub(crate) fn is_joined_within(
    graph: &Graph<'_>,
    scratch: &mut Scratch,
    pair: (Node, Node),
    closed: Closed<'_>,
) -> bool {
    let terms = Terms::new(Surcharge::NONE, graph.price, closed);
    abstract_search_with(graph.surface, graph.clusters, scratch, pair, terms).is_some()
}

/// [`walk_cost_in`], and whether `meets` says yes to any column of the walk, its two
/// ends among them.
///
/// # Errors
///
/// [`WalkError`], as [`walk_cost`] answers it.
pub(crate) fn walk_that_meets(
    graph: &Graph<'_>,
    scratch: &mut Scratch,
    pair: (Node, Node),
    mut meets: impl FnMut(Node) -> bool,
) -> Result<(ServedWalk, bool), WalkError> {
    scratch.walks.bump();
    let mut met = false;
    let walked = served_walk(
        graph.surface,
        graph.clusters,
        scratch,
        pair,
        (Surcharge::NONE, graph.price),
        &mut |route| met = met || route.iter().any(|node| meets(*node)),
    )?;
    Ok((walked.walk(), met))
}

/// A served walk: its cost, and the abstract edges its first query crossed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Walked {
    /// The walk's summed step costs.
    pub(crate) cost: i64,
    /// The abstract edges of the first query's route: what the editor draws
    /// a leg's polyline from ([`Estimate::legs`]).
    pub(crate) legs: u32,
    /// The partial routes chained before the last.
    pub(crate) partials: u32,
    /// [`ServedWalk::clear`].
    pub(crate) clear: i64,
    /// [`ServedWalk::fogged`].
    pub(crate) fogged: bool,
}

impl Walked {
    /// The walk as [`walk_cost`] answers it.
    pub(crate) const fn walk(self) -> ServedWalk {
        ServedWalk {
            cost: self.cost,
            partials: self.partials,
            clear: self.clear,
            fogged: self.fogged,
        }
    }
}

/// [`walk_cost`] and [`estimate`]'s one walk: [`walk_chain`] over the router's
/// own function, in the scratch's own buffer, under no surcharge, on ground
/// priced at `price`, each step of what it serves at that price too, and each route of
/// it shown to `each`. In a scratch its caller has already held to
/// [`Scratch::serves`].
fn served_walk(
    world: &Surface,
    clusters: &Clusters,
    scratch: &mut Scratch,
    pair: (Node, Node),
    (surcharge, price): (Surcharge<'_>, FogPrice<'_>),
    each: &mut dyn FnMut(&[Node]),
) -> Result<Walked, WalkError> {
    let mut served = core::mem::take(&mut scratch.served);
    let terms = Terms::new(surcharge, price, Closed::NONE);
    let fall = least_fall(price, world.costs().cheapest());
    // What the fog adds: at most half an `i32` cost a route, over the few
    // routes a chain holds ([`max_partials`]), inside an `i64`.
    let mut over: i64 = 0;
    // What the zones add, the same way.
    let mut charged: i64 = 0;
    let mut fogged = false;
    let walked = walk_chain(pair, fall, &mut served, |pair, out| {
        let answer = route_and_abstract(world, clusters, scratch, pair, terms, out)?;
        each(out);
        if matches!(price.fog(), Fog::Unknown(_)) {
            let (cost, unseen) = price
                .walk(world, out, &mut scratch.visits)
                .ok_or(NoPath::Unpriced)?;
            let (_, clear) = answer;
            over += i64::from(cost) - i64::from(clear.cost);
            fogged |= unseen;
        }
        if !surcharge.is_none() {
            for pair in out.windows(2) {
                scratch.visits.bump();
                if let [from, to] = *pair
                    && let Some(cost) = world.step_cost_between(from, to)
                {
                    charged += i64::from(surcharge.step(world, to, cost)) - i64::from(cost);
                }
            }
        }
        Ok(answer)
    });
    scratch.served = served;
    walked.map(|walked| Walked {
        cost: walked.cost + over,
        clear: walked.clear + charged,
        fogged,
        ..walked
    })
}

/// Why [`walk_cost`] priced no walk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WalkError {
    /// The router serves no route from where the walk stands: its reason,
    /// always one about the ground.
    NoPath(NoPath),
    /// A partial route's next query did not fall as it must (`walk_cost`'s "The
    /// chain ends"): a router that broke the argument the chain's end rests on. `partials` is how many partial
    /// routes the walk had chained.
    Stalled {
        /// The partial routes chained before the query that did not fall.
        partials: u32,
    },
}

impl From<NoPath> for WalkError {
    fn from(reason: NoPath) -> WalkError {
        WalkError::NoPath(reason)
    }
}

/// The new columns a partial route adds to a walk: all of its
/// [`MAX_ROUTE_NODES`] but the one it starts on.
pub const PARTIAL_PROGRESS: u32 = MAX_ROUTE_NODES - 1;
const _: () = assert!(PARTIAL_PROGRESS > 0, "a partial route makes progress");

/// The most partial routes one walk chains on `surface` ([`walk_cost`]'s "The
/// chain ends"): its largest path cost, spent at least [`PARTIAL_PROGRESS`]
/// cardinal steps a partial route.
#[must_use]
pub fn max_partials(surface: &Surface) -> u64 {
    let costs = surface.costs();
    let fall = u64::from(PARTIAL_PROGRESS) * u64::from(costs.cheapest().get().unsigned_abs());
    let most = u64::from(surface.node_count()) * u64::from(costs.max_step().unsigned_abs());
    // `fall` is a positive count of cost units: `PARTIAL_PROGRESS` is
    // positive (asserted above) and the cheapest step is never zero by type.
    most.div_euclid(fall)
}

/// The least the abstract cost of a walk's next query lies under its last one's,
/// one partial route on ([`walk_cost`]'s "The chain ends"): what the route's
/// steps cost at the least; or, with ground at the fog price on it, one. An
/// abstract edge is priced whole by its two ends, so what is left of one from the
/// column a route stops on may be at the fog price where the whole was not, and
/// takes back part of the fall.
fn least_fall(price: FogPrice<'_>, cheapest: core::num::NonZeroI32) -> i64 {
    match price.fog() {
        // At most `PARTIAL_PROGRESS` (a `u32`) times an `i32`: inside an `i64`.
        Fog::Clear => i64::from(PARTIAL_PROGRESS) * i64::from(cheapest.get()),
        Fog::Unknown(_) => 1,
    }
}

/// The fall check guards this loop's end: pricing chains every partial route
/// to the goal in one call, so it must know the chain ends. The walker runs
/// no such loop: the router serves it one partial route, it walks it and asks
/// again, bounded by play itself, so it carries no falling cost and no
/// per-unit state guards it. A `Stalled` chain is therefore the pricing's
/// outcome alone, counted where the ranker meets it (`Scratch::stalled`) and
/// held at zero by `tests/nearest.rs`'s oracle.
///
/// [`walk_cost`]'s chain over `route` (the router, or a test's double), with
/// the served buffer the caller took out of the scratch. The loop carries the
/// last query's abstract cost and refuses a query that does not fall below it
/// by `fall` ([`least_fall`]), so it cannot run past that cost's fall.
pub(crate) fn walk_chain<R>(
    (start, goal): (Node, Node),
    fall: i64,
    served: &mut Vec<Node>,
    mut route: R,
) -> Result<Walked, WalkError>
where
    R: FnMut((Node, Node), &mut Vec<Node>) -> Result<(AbstractResult, RouteOutcome), NoPath>,
{
    let (first, mut outcome) = route((start, goal), served)?;
    let legs = first.legs;
    let mut left = i64::from(first.cost);
    let mut total = i64::from(outcome.cost);
    let mut partials: u32 = 0;
    while let Some(end) = outcome.rest {
        let (next, then) = route((end, goal), served)?;
        let now = i64::from(next.cost);
        // The cost carried falls by at least `fall`, itself at least one, a
        // turn and starts at no more than `i32::MAX`, so this loop turns at most
        // that often, a `u32` count; the walk's summed cost, that many routes of
        // at most `i32::MAX` each, fits an `i64`.
        if now < 0 || now > left.saturating_sub(fall) {
            return Err(WalkError::Stalled { partials });
        }
        partials += 1;
        left = now;
        total += i64::from(then.cost);
        outcome = then;
    }
    Ok(Walked {
        cost: total,
        legs,
        partials,
        clear: total,
        fogged: false,
    })
}

#[cfg(test)]
mod walk_tests {
    use super::{AbstractResult, PARTIAL_PROGRESS, RouteOutcome, WalkError, walk_chain};
    use crate::pathing::route::NoPath;

    /// The fall of steps of ten units, the committed table's.
    fn ten() -> i64 {
        10 * i64::from(PARTIAL_PROGRESS)
    }

    fn answer(abstract_cost: i32, cost: i32, rest: Option<u32>) -> (AbstractResult, RouteOutcome) {
        (
            AbstractResult {
                cost: abstract_cost,
                legs: 1,
                fogged: false,
            },
            RouteOutcome {
                cost,
                legs: 1,
                rest,
            },
        )
    }

    /// A router double that serves partial routes whose next query never
    /// falls: the chain refuses it as stalled, after the partials it had, and
    /// never as a missing route.
    #[test]
    fn a_router_that_does_not_progress_is_stalled_not_unreachable() {
        let mut served = Vec::new();
        let mut asked = 0_u32;
        let answer_of = walk_chain((0, 9), ten(), &mut served, |_, _| {
            asked += 1;
            Ok(answer(50_000, 10_230, Some(5)))
        });
        assert_eq!(answer_of, Err(WalkError::Stalled { partials: 0 }));
        assert_eq!(asked, 2, "the first query, then the one that did not fall");
        // One that falls once, then stops falling.
        let mut costs = [60_000, 49_000, 48_999].into_iter();
        let falls_once = walk_chain((0, 9), ten(), &mut served, |_, _| {
            Ok(answer(costs.next().unwrap_or(0), 10_230, Some(5)))
        });
        assert_eq!(falls_once, Err(WalkError::Stalled { partials: 1 }));
    }

    /// The fall the chain holds a query to is `PARTIAL_PROGRESS` steps of the
    /// cheapest step's cost, not `PARTIAL_PROGRESS` units: a query that falls
    /// by more than the steps but less than their cost is stalled.
    #[test]
    fn the_fall_is_counted_in_cardinal_steps() {
        let mut served = Vec::new();
        let mut costs = [60_000, 60_000 - 5_000].into_iter();
        let short = walk_chain((0, 9), ten(), &mut served, |_, _| {
            Ok(answer(costs.next().unwrap_or(0), 10_230, Some(5)))
        });
        assert_eq!(short, Err(WalkError::Stalled { partials: 0 }));
    }

    /// A router double whose partial routes fall as the argument says: the
    /// chain sums every route and ends at the whole one.
    #[test]
    fn a_chain_that_falls_sums_its_routes() {
        let mut served = Vec::new();
        let mut turns = [
            (30_000, 10_230, Some(5)),
            (19_770, 10_230, Some(6)),
            (9_540, 9_540, None),
        ]
        .into_iter();
        let walked = walk_chain((0, 9), ten(), &mut served, |_, _| {
            let (a, c, rest) = turns.next().unwrap_or((0, 0, None));
            Ok(answer(a, c, rest))
        });
        assert_eq!(
            walked,
            Ok(super::Walked {
                cost: 30_000,
                legs: 1,
                partials: 2,
                clear: 30_000,
                fogged: false,
            }),
            "the three routes' costs, the first query's abstract edges and the two partials"
        );
        let none = walk_chain((0, 9), ten(), &mut served, |_, _| Err(NoPath::Unreachable));
        assert_eq!(none, Err(WalkError::NoPath(NoPath::Unreachable)));
    }
}

/// The walker's speed and the fog multiplier, which are the two rules-table
/// facts a query needs beyond the graph itself.
///
/// One struct rather than three parameters because all three come from the same
/// table and a caller that gets one of them from somewhere else has already
/// made the mistake AGENTS.md §12 is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Speed {
    /// `locomotion.<kind>_cost_per_second` (item 90).
    pub cost_per_second: i32,
    /// `locomotion.fog_cost_numerator` (item 61: 3).
    pub fog_numerator: i32,
    /// `locomotion.fog_cost_denominator` (item 61: 2).
    pub fog_denominator: i32,
    /// The most ticks a re-ask at the end of a partial route can cost the
    /// walker ([`link_ticks`]), which [`walk_ticks`] adds per partial route:
    /// the hosted world's own bound from [`Speed::commander_of`], or, for a
    /// caller that holds only a rules table, the bound every world keeps
    /// ([`ROOM_ROWS`]).
    pub link_ticks: u32,
}

/// The most rows any world's router holds: [`crate::ids::ROOM_LIMIT`], which
/// a world's unit ceiling never passes (`World::new` refuses it), as the
/// non-zero count [`link_ticks`] takes. The bound for a caller that holds a
/// rules table and no world.
pub const ROOM_ROWS: core::num::NonZeroU32 =
    match core::num::NonZeroU32::new(crate::ids::ROOM_LIMIT) {
        Some(rows) => rows,
        // Evaluated at compile time: `ROOM_LIMIT` is a positive constant, so a
        // build in which it is not fails here rather than at run time.
        None => panic!("ROOM_LIMIT names at least one row"),
    };

/// The most ticks a walker at the end of a partial route can lose before it
/// walks the next one, in a world whose router holds at most `rows` rows and
/// is served `cap` repaths a tick. Two parts:
///
/// * **One tick of rounding.** The walker banks nothing from one route into
///   the next (`crate::pathing::router`), so each route's walk rounds up to its
///   own tick: a chain of routes takes at most one tick a route more than its
///   summed cost rounded once.
/// * **The queue's wait.** The walker asks again in the Movement phase and is
///   served by the same tick's Pathing phase or a later one. The queue is
///   served round-robin from a cursor that only moves forward, up to `cap` a
///   tick: a tick that serves fewer than the cap has scanned every row, the
///   walker's included, and one that serves the cap has moved the cursor at
///   least the cap's rows towards it; the rows between the cursor and the
///   walker, rows appended during the wait included, are at most `rows - 1`.
///   So the walker is served within `(rows - 1) / cap` ticks after the one it
///   asked in, **however loaded the queue is**.
///
/// A world's router holds a row per unit and never more than the world's unit
/// ceiling (`World::unit_limit`: placement refuses past it, and a restore
/// keeps it and refuses a file that holds more), so the world's bound is
/// `link_ticks(unit_limit, cap)` (`World::link_ticks`), stable across a save
/// and resume. On the committed rules a world's ceiling is 308 rows at two
/// seats and 312 at three: 20 ticks a re-ask at the cap of 16.
///
/// Exact by type: `rows` is at least one, so `rows - 1` holds; the quotient is
/// at most `rows - 1`, below `u32::MAX`, so `+ 1` holds; `cap` is non-zero.
#[must_use]
pub const fn link_ticks(rows: core::num::NonZeroU32, cap: core::num::NonZeroU32) -> u32 {
    (rows.get() - 1).div_euclid(cap.get()) + 1
}

impl Speed {
    /// The three rows for one unit kind.
    ///
    /// Every kind has one: the rules loader refuses a table missing a row.
    #[must_use]
    pub const fn of_kind(rules: &crate::rules::RulesTable, kind: crate::tables::UnitKind) -> Speed {
        Speed {
            cost_per_second: rules.cost_per_second(kind),
            fog_numerator: rules.fog_cost_numerator(),
            fog_denominator: rules.fog_cost_denominator(),
            link_ticks: link_ticks(ROOM_ROWS, rules.repath_cap()),
        }
    }

    /// The commander's speed in `world`, with the world's own re-ask bound
    /// ([`World::link_ticks`](crate::world::World::link_ticks)): what every
    /// reader of a hosted match prices a walk at (the gateway's
    /// `estimate_route`, `get_map_summary` and `resolve_refs`).
    #[must_use]
    pub fn commander_of(world: &crate::world::World) -> Speed {
        Speed {
            link_ticks: world.link_ticks(),
            ..Speed::commander(world.rules())
        }
    }

    /// The commander's speed, which is what the editor renders a route at until
    /// the playbook names another walker (item 57).
    #[must_use]
    pub fn commander(rules: &crate::rules::RulesTable) -> Speed {
        Speed {
            cost_per_second: rules.commander_cost_per_second(),
            fog_numerator: rules.fog_cost_numerator(),
            fog_denominator: rules.fog_cost_denominator(),
            link_ticks: link_ticks(ROOM_ROWS, rules.repath_cap()),
        }
    }
}
