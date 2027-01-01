// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What it costs a match that guards go to look where guns were heard (M8's `ears4`;
//! `docs/design/sensing.md`, section 3.6), as [`crate::scouting`] asks of the scouts.
//!
//! Three seats, each with Defend Stakes that look at gunfire about its core and cabled to
//! it, guards at every Stake, every column known, every enemy gun that stands known, and
//! its ears full. What was heard is written into a save, as the scouts' is; no gun is
//! fired to fill them, and every Stake holds its fire; the few guards that fall are counted.
//! In one load ([`Ground::Open`]) a guard of every Stake is on its way as the match is
//! taken up, and others go as the Stakes' turns come. In the other ([`Ground::Shut`])
//! stone walls cut the map into strips, a gap at one end of each with guns over it, and
//! guns were heard only across a wall: every ask looks for a way near its Stake, and is
//! refused.
//!
//! Two figures, each beside the same with the setting off, each the fastest of some runs
//! over copies of one world:
//!
//! * **the programs phase** of a decision tick, run from one state with the setting on
//!   and with it off: what looking adds, by itself, to the work it is part of;
//! * **the whole decision tick**, of the match with the setting on and of the same match
//!   played beside it with the setting off: what a player's machine is asked for.
//!
//! The counted work is the same on every machine: what the match's search scratch says
//! its searches popped and visited, as the sim charges them, with the setting on less
//! with it off. One Stake of the match asks on a decision tick, so that is one question's.
//!
//! **These are sizing figures**: they certify nothing, no gate and no alarm reads them,
//! and they are run by hand (`tests/air.rs`).

use std::path::Path;
use std::time::Instant;

use pharmakos_sim::air::{Patch, Square};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::math::quantity::Ms;
use pharmakos_sim::pathing::Graph;
use pharmakos_sim::pathing::estimate::walk_cost_over;
use pharmakos_sim::pathing::search::{Scratch, Unanswered};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{
    BeaconId, Common, DefendSettings, PRIORITY_NORMAL, Pursue, SeatId, StructureKind, UnitId,
    UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{FileRefused, PHASE_ORDER, Phase, World};

use crate::error::Error;
use crate::p3::Draws;
use crate::scouting::{SEATS, a_world, refused, row_of};
use crate::stats::micros;

const NOISE_DRAWS: u64 = 0x4149_5204;

/// The side of a square of the map, in columns.
const SIDE: i32 = 24;

/// How far from its Stake a guard goes: its sphere, and as far again past it.
const LIMIT: i32 = 48;

/// How far a known Stake's gun and a known Sentry's reach.
const STAKE_REACH: i32 = 24;
const SENTRY_REACH: i32 = 16;

/// How high the walls of [`Ground::Shut`] stand, and how wide the gap in each is.
const WALL: i32 = 4;
const GAP: i32 = 8;

/// How many ticks the match goes on for once its decisions are timed: a raider walks
/// about a voxel a second, so a trip takes most of a minute.
const PLAYED_ON: usize = 1_400;

/// What a match is laid out with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Load {
    /// The Defend Stakes of a seat, beside its core.
    pub stakes: usize,
    /// The guards of a seat, at the most.
    pub guards: usize,
    /// The Sentries over open ground, at the most.
    pub sentries: usize,
    /// What the ground is like.
    pub ground: Ground,
}

/// The ground of a [`Load`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ground {
    /// The seed's own.
    Open,
    /// Walled, so that no guard that asks finds a way.
    Shut,
}

/// One arrangement and what its decision ticks cost.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Guarding {
    /// The Defend Stakes that look, and their guards.
    pub stakes: usize,
    /// The guards fielded.
    pub guards: usize,
    /// The enemy guns that stand and that a seat knows of, of the seat that knows the most.
    pub guns: usize,
    /// [`Load::ground`].
    pub ground: Ground,
    /// The decision ticks timed.
    pub decisions: usize,
    /// The most guards out at once.
    pub out: usize,
    /// The guards sent by a Stake that asked, in the match and as it was played on after
    /// it with nothing timed.
    pub sent: usize,
    /// Those that turned back and stood at their Stakes again, likewise.
    pub home: usize,
    /// Those that fell, likewise.
    pub lost: usize,
    /// The questions that searched for a way on the decision ticks timed, and those of them that
    /// sent nobody.
    pub asked: usize,
    /// See [`Guarding::asked`].
    pub refused: usize,
    /// What looking adds to the programs phase of the decision tick it adds the most to,
    /// to the tenth and to the mean one, in nanoseconds; less than nothing where the
    /// phase was quicker with it.
    pub added_ns: [i128; 3],
    /// The dearest whole decision tick with the setting on, and with it off.
    pub whole_ns: [u128; 2],
    /// The mean one likewise.
    pub mean_ns: [u128; 2],
    /// The most search steps one question took.
    pub steps: u64,
    /// All the questions' together.
    pub all_steps: u64,
    /// The most it could take to price the way there and the way home whole, from any
    /// Stake to any square within its guards' limit. A question looks for each way near
    /// its Stake first, so it may take about twice that: a figure to trip on, and no bound,
    /// for with the far borders closed the near search can open clusters that the open one
    /// never comes to.
    pub most_steps: u64,
    /// The time those took, the fastest of the runs.
    pub most_steps_ns: u128,
    /// The sensor places read to say once which armed enemies a guard out sees, and the
    /// time of that reading alone ([`threat_walk`]).
    pub places: u64,
    /// See [`Guarding::places`].
    pub places_ns: u128,
}

/// The match laid out, in its Push.
struct Arranged {
    on: Runner,
    off: Runner,
    /// Each Defend Stake that looks, and where it stands.
    stakes: Vec<(SeatId, BeaconId, [i32; 2])>,
    /// Each guard and the place of its Stake in `stakes`.
    guards: Vec<(UnitId, usize)>,
    guns: usize,
}

fn layout(what: &str) -> Error {
    Error::Layout(what.to_owned())
}

fn is_within([ax, ay]: [i32; 2], [bx, by]: [i32; 2], reach: i32) -> bool {
    (ax - bx).pow(2) + (ay - by).pow(2) <= reach * reach
}

/// The setting, on or off.
fn orders(looks: bool) -> DefendSettings {
    DefendSettings {
        engagement_pct: 100,
        pursue: Pursue::WhileInReach,
        pickets: 0,
        escort: false,
        looks,
    }
}

/// The work `scratch`'s searches did so far, as the sim charges it, in steps.
fn steps_of(scratch: &Scratch) -> Result<u64, Error> {
    let lost = |_| Error::Overflow("the search steps");
    let parts = [
        scratch.expansions().map_err(lost)?,
        scratch.abstract_expansions().map_err(lost)?,
        scratch.visits().map_err(lost)?,
    ];
    let sum = parts.into_iter().try_fold(0_u64, u64::checked_add);
    sum.ok_or(Error::Overflow("the search steps"))
}

/// The programs phase from `world` as it finds it: its time and its search steps.
fn programs(world: &World, stakes: &[Stake], looks: bool) -> Result<(u128, u64), Error> {
    let mut copy = world.clone();
    if !looks {
        for (_, stake, _) in stakes {
            if !copy.set_defend(*stake, orders(false), &[]) {
                return Err(layout("a Defend Stake that is gone"));
            }
        }
    }
    let before = steps_of(copy.scratch_mut())?;
    let started = Instant::now();
    copy.run_phase(Phase::Programs)
        .map_err(|error| refused("running the programs of a match of guards", &error))?;
    let ns = started.elapsed().as_nanos();
    let steps = steps_of(copy.scratch_mut())?.checked_sub(before);
    Ok((ns, steps.ok_or(Error::Overflow("the search steps"))?))
}

type Stake = (SeatId, BeaconId, [i32; 2]);

/// An enemy's gun, or a Stake a seat takes for one: whose it is, where, and its reach.
type Aimed = (SeatId, [i32; 2], i32);

/// The time a whole tick of `world` takes, on a copy.
fn whole_tick(world: &World, enc: &mut Enc) -> Result<u128, Error> {
    let mut copy = world.clone();
    let started = Instant::now();
    copy.step(enc)
        .map_err(|error| refused("stepping a match of guards", &error))?;
    Ok(started.elapsed().as_nanos())
}

/// Whether the next tick is a decision tick ([`World::is_decision_tick`] says it of the
/// tick that is open).
fn decides_next(world: &World) -> Result<bool, Error> {
    let every = Ms::new(world.rules().decision_tick_ms()).to_ticks_ceil();
    let started = world.match_state().segment_started();
    let over = world.tick().since(started).checked_rem(every);
    Ok(over.ok_or(Error::Overflow("the decision tick"))? == 0)
}

/// The signed difference of two times.
fn less(one: u128, other: u128) -> Result<i128, Error> {
    let signed = |ns| i128::try_from(ns).map_err(|_| Error::Overflow("a time"));
    Ok(signed(one)? - signed(other)?)
}

/// The sensor places read, and the time that takes, to say once which armed enemies of
/// `seat` a holder of its sees, where for each armed enemy every sensor of the match is
/// walked to find the holder's. The sim did so for each guard out on each decision tick,
/// until a unit's own list was asked of its own sensor alone and only the enemies whose
/// guns reach the way were asked after: this is about what that saves for one guard.
/// Done here through [`World::sensor_at`], without asking whose
/// each sensor is or what it sees, so both are of a holder that sees none of them.
fn threat_walk(world: &World, seat: SeatId) -> (u64, u128) {
    let rules = world.rules();
    let units = world.units();
    let raiders = units.seats().iter().zip(units.kinds());
    let armed = raiders
        .filter(|(_, kind)| {
            UnitKind::from_id(**kind).is_some_and(|kind| rules.unit(kind).weapon.is_some())
        })
        .map(|(of, _)| *of);
    // Asked as the match is taken up, when every Sentry and core stands.
    let armed = armed
        .chain(world.structures().seats().iter().copied())
        .chain(SEATS.map(SeatId::raw));
    let armed = armed.filter(|of| *of != seat.raw()).count();
    let mut places = 0;
    let started = Instant::now();
    for _ in 0..armed {
        let mut at = 0;
        while let Some((sensor, next)) = std::hint::black_box(world).sensor_at(at) {
            std::hint::black_box(sensor);
            at = next;
            places += 1;
        }
    }
    (places, started.elapsed().as_nanos())
}

/// What each guard of a match is about, as it is played.
#[derive(Default)]
struct Trips {
    /// Those that turned back and are not home yet.
    back: Vec<usize>,
    /// Those that fell.
    lost: Vec<usize>,
    sent: usize,
    home: usize,
    out: usize,
}

impl Trips {
    /// `was` out before the tick, and who is after it.
    fn follow(&mut self, world: &World, of: &Arranged, was: &[bool]) -> Result<Vec<bool>, Error> {
        let mut now = Vec::with_capacity(of.guards.len());
        for (n, ((guard, stake), was)) in of.guards.iter().zip(was).enumerate() {
            let is = world.guard_leg(*guard).is_some();
            now.push(is);
            if is && !was {
                self.sent += 1;
                self.back.retain(|back| *back != n);
            }
            if *was && !is {
                self.back.push(n);
            }
            let Ok(row) = world.units().row_of(*guard) else {
                if !self.lost.contains(&n) {
                    self.lost.push(n);
                    self.back.retain(|back| *back != n);
                }
                continue;
            };
            let row = row.index();
            let at = world.units().positions().get(row);
            let [x, y, _] = *at.ok_or_else(|| layout("a guard nowhere"))?;
            let (_, _, stake) = of
                .stakes
                .get(*stake)
                .ok_or_else(|| layout("a guard of no Stake"))?;
            if self.back.contains(&n) && is_within([x.floor_voxels(), y.floor_voxels()], *stake, 4)
            {
                self.home += 1;
                self.back.retain(|back| *back != n);
            }
        }
        self.out = self.out.max(now.iter().filter(|out| **out).count());
        Ok(now)
    }
}

/// The time of the next whole tick with the setting on and with it off, each the fastest of
/// `runs`.
fn whole_ticks(of: &Arranged, runs: usize, enc: &mut Enc) -> Result<[u128; 2], Error> {
    let mut best = [u128::MAX; 2];
    for _ in 0..runs {
        for (best, runner) in best.iter_mut().zip([&of.on, &of.off]) {
            *best = (*best).min(whole_tick(runner.world(), enc)?);
        }
    }
    Ok(best)
}

/// What looking adds to the programs phase from `world` as it finds it: to the fastest of
/// `runs` times, and to the search steps.
fn looking_adds(world: &World, stakes: &[Stake], runs: usize) -> Result<(i128, u64), Error> {
    let mut best = [u128::MAX; 2];
    let mut work = [None; 2];
    for _ in 0..runs {
        for ((best, work), looks) in best.iter_mut().zip(&mut work).zip([true, false]) {
            let (ns, steps) = programs(world, stakes, looks)?;
            *best = (*best).min(ns);
            if work.replace(steps).is_some_and(|before| before != steps) {
                let what = "the programs again did other work".to_owned();
                return Err(Error::Drift(what));
            }
        }
    }
    let ([on, off], [Some(with), Some(without)]) = (best, work) else {
        return Err(Error::Empty("no run was asked for".to_owned()));
    };
    let steps = with.checked_sub(without);
    Ok((
        less(on, off)?,
        steps.ok_or(Error::Overflow("the search steps"))?,
    ))
}

/// The match goes on untimed: those that are out come home, or it was no trip that was
/// timed.
fn play_on(of: &Arranged, trips: &mut Trips, was: Vec<bool>, enc: &mut Enc) -> Result<(), Error> {
    let mut played = of.on.world().clone();
    let mut was = was;
    for _ in 0..PLAYED_ON {
        played
            .step(enc)
            .map_err(|error| refused("stepping a match of guards", &error))?;
        played.clear_events();
        was = trips.follow(&played, of, &was)?;
    }
    Ok(())
}

/// What looking costs `decisions` decision ticks of a match on `seed` laid out as `load`
/// says, each time the fastest of `runs`.
///
/// # Errors
///
/// When the match cannot be built, saved or stepped, its search steps
/// differ from one run to the next, or fewer than ten decision ticks are asked for.
pub fn decisions(
    root: &Path,
    seed: u64,
    load: Load,
    (decisions, runs): (usize, usize),
) -> Result<Guarding, Error> {
    let mut of = arranged(root, seed, load)?;
    let (most_steps, most_steps_ns) = the_most_steps(of.on.world(), &of.stakes, runs)?;
    let stepping =
        |error: pharmakos_sim::world::TickError| refused("stepping a match of guards", &error);
    let mut enc = Enc::with_capacity(1 << 20);
    let mut was: Vec<bool> = Vec::new();
    for (guard, _) in &of.guards {
        was.push(of.on.world().guard_leg(*guard).is_some());
    }
    let mut trips = Trips {
        out: was.iter().filter(|out| **out).count(),
        ..Trips::default()
    };
    let mut added: Vec<i128> = Vec::new();
    let mut whole: [Vec<u128>; 2] = [Vec::new(), Vec::new()];
    let (mut steps, mut all_steps, mut asked, mut answered) = (0, 0, 0, 0);
    let walks = (0..runs).map(|_| threat_walk(of.on.world(), SEATS[0]));
    let least = walks.min_by_key(|(_, ns)| *ns);
    let none = || Error::Empty("no run was asked for".to_owned());
    let (places, places_ns) = least.ok_or_else(none)?;
    while added.len() < decisions {
        let is_timed = decides_next(of.on.world())?;
        if is_timed {
            let best = whole_ticks(&of, runs, &mut enc)?;
            for (all, best) in whole.iter_mut().zip(best) {
                all.push(best);
            }
        }
        let world = of.off.world_mut();
        world.step(&mut enc).map_err(stepping)?;
        world.clear_events();
        let world = of.on.world_mut();
        world.begin_tick().map_err(stepping)?;
        if world.is_decision_tick() != is_timed {
            return Err(layout("a decision tick that comes at another time"));
        }
        let mut question = 0;
        for phase in PHASE_ORDER {
            if phase == Phase::Programs && is_timed {
                let (more, its) = looking_adds(world, &of.stakes, runs)?;
                added.push(more);
                question = its;
            }
            if phase != Phase::Hash {
                world.run_phase(phase).map_err(stepping)?;
            }
        }
        world.end_tick(&mut enc).map_err(stepping)?;
        world.clear_events();
        steps = steps.max(question);
        all_steps += question;
        let sent = trips.sent;
        was = trips.follow(of.on.world(), &of, &was)?;
        if question > 0 {
            asked += 1;
            answered += usize::from(trips.sent > sent);
        }
    }
    play_on(&of, &mut trips, was, &mut enc)?;
    let count = i128::try_from(added.len()).map_err(|_| Error::Overflow("the decisions"))?;
    let mean = added.iter().sum::<i128>().checked_div(count);
    let mean = mean.ok_or_else(|| Error::Empty("no decision was timed".to_owned()))?;
    added.sort_unstable();
    let nth = |n: usize| {
        let cost = added.iter().rev().nth(n).copied();
        cost.ok_or_else(|| Error::Empty(format!("no {n} decisions dearer than one timed")))
    };
    let none = || Error::Empty("no whole tick was timed".to_owned());
    let [on, off] = &whole;
    let dearest = |all: &[u128]| all.iter().max().copied().ok_or_else(none);
    let middling = |all: &[u128]| crate::stats::mean(all).ok_or_else(none);
    Ok(Guarding {
        stakes: of.stakes.len(),
        guards: of.guards.len(),
        guns: of.guns,
        ground: load.ground,
        decisions: added.len(),
        out: trips.out,
        sent: trips.sent,
        home: trips.home,
        lost: trips.lost.len(),
        asked,
        refused: asked - answered,
        added_ns: [nth(0)?, nth(9)?, mean],
        whole_ns: [dearest(on)?, dearest(off)?],
        mean_ns: [middling(on)?, middling(off)?],
        steps,
        all_steps,
        most_steps,
        most_steps_ns,
        places,
        places_ns,
    })
}

/// The most search steps the way from a Stake to a square its guards may go to, and the
/// way home again, take together on `world`'s ground, and the fastest of `runs` times they
/// took.
fn the_most_steps(world: &World, stakes: &[Stake], runs: usize) -> Result<(u64, u128), Error> {
    let grid = world.rules().squares();
    let mut scratch = world
        .new_scratch()
        .ok_or_else(|| layout("a map with no scratch"))?;
    let mut there_and_back = |graph: &Graph<'_>, ends: (u32, u32)| {
        let before = steps_of(&scratch)?;
        let started = Instant::now();
        for pair in [ends, (ends.1, ends.0)] {
            // One with no way costs what it took to say so, as it does in the match.
            let walk = walk_cost_over(graph, &mut scratch, pair);
            if let Err(Unanswered::Misfit) = walk {
                return Err(layout("a scratch that does not serve the map"));
            }
        }
        let ns = started.elapsed().as_nanos();
        let took = steps_of(&scratch)?.checked_sub(before);
        Ok((took.ok_or(Error::Overflow("the search steps"))?, ns))
    };
    let [width, depth, _] = world.surface().size();
    let mut most = None;
    for (seat, _, at) in stakes {
        let graph = world.graph(*seat);
        let graph = graph.ok_or_else(|| layout("a seat with no graph"))?;
        let home = graph.surface.node_of(at[0], at[1]);
        let home = home.ok_or_else(|| layout("a Stake off the map"))?;
        for square in Square::all() {
            let (x, y) = grid.middle(square);
            let is_on_the_map = (0..width).contains(&x) && (0..depth).contains(&y);
            if !is_on_the_map || !is_within(*at, [x, y], LIMIT) || !graph.joins(*at, [x, y]) {
                continue;
            }
            let there = graph.surface.node_of(x, y);
            let there = there.ok_or_else(|| layout("a square off the map"))?;
            let (took, _) = there_and_back(&graph, (home, there))?;
            if most.is_none_or(|(most, _, _)| took > most) {
                most = Some((took, *seat, (home, there)));
            }
        }
    }
    let (most, seat, ends) = most.ok_or_else(|| layout("nowhere to go"))?;
    let graph = world.graph(seat);
    let graph = graph.ok_or_else(|| layout("a seat with no graph"))?;
    let mut least = u128::MAX;
    for _ in 0..runs {
        least = least.min(there_and_back(&graph, ends)?.1);
    }
    Ok((most, least))
}

/// Where each seat's Stakes stand: `each` a seat, in the middles of every second strip of
/// the map, each seat's by turns the free one nearest its core.
fn spots(world: &World, cores: &[[i32; 2]], each: usize) -> Result<Vec<(usize, [i32; 2])>, Error> {
    let [width, depth, _] = world.surface().size();
    let is_stood_on = |[x, y]: [i32; 2]| {
        let node = world.surface().node_of(x, y);
        node.is_some_and(|node| world.surface().walkable(node))
    };
    let middle = |n: i32| n * 2 * SIDE + SIDE + SIDE.div_euclid(2);
    let mut free: Vec<[i32; 2]> = (0..depth.div_euclid(2 * SIDE))
        .flat_map(|j| (0..width.div_euclid(2 * SIDE)).map(move |i| [i, j]))
        .map(|spot| spot.map(middle))
        .filter(|at| is_stood_on(*at) && !cores.iter().any(|core| is_within(*at, *core, 12)))
        .collect();
    let mut taken = Vec::new();
    for _ in 0..each {
        for (seat, core) in cores.iter().enumerate() {
            let far = |[x, y]: &[i32; 2]| (x - core[0]).pow(2) + (y - core[1]).pow(2);
            let nearest = (0..free.len()).min_by_key(|n| free.get(*n).map(far));
            let nearest = nearest.ok_or_else(|| layout("no room for the Stakes"))?;
            taken.push((seat, free.swap_remove(nearest)));
        }
    }
    Ok(taken)
}

/// Where the Sentries stand: over open ground as many as `load` says, spread, and out of
/// every Stake's sphere; by walls, two at every gap, so that each seat has an enemy's
/// over it.
fn sentries(world: &World, stood: &[[i32; 2]], load: Load) -> Vec<[i32; 2]> {
    let [width, depth, _] = world.surface().size();
    if load.ground == Ground::Shut {
        return (1..width.div_euclid(SIDE))
            .flat_map(|n| {
                let y = if n % 2 == 0 { 3 } else { depth - 4 };
                [[n * SIDE - 2, y], [n * SIDE + 2, y]]
            })
            .collect();
    }
    let open: Vec<[i32; 2]> = (12..depth)
        .step_by(24)
        .flat_map(|y| (12..width).step_by(24).map(move |x| [x, y]))
        .filter(|at| !stood.iter().any(|stake| is_within(*at, *stake, 32)))
        .collect();
    if load.sentries == 0 {
        return Vec::new();
    }
    // Where there is less ground than Sentries, one on each piece of it.
    let stride = open.len().div_euclid(load.sentries).max(1);
    let spread = open.into_iter().step_by(stride);
    spread.take(load.sentries).collect()
}

/// The column the wall that ends strip `n` has in row `y`: round a core that stands in
/// its way.
fn wall_at(n: i32, y: i32, cores: &[[i32; 2]]) -> i32 {
    let x = n * SIDE;
    let core = cores
        .iter()
        .find(|[cx, cy]| (cx - x).abs() <= 3 && (cy - y).abs() <= 4);
    match core {
        Some([cx, _]) => cx + 4,
        None => x,
    }
}

/// Stone walls between the strips, a gap at one end of each by turns.
fn raise_the_walls(runner: &mut Runner, cores: &[[i32; 2]]) -> Result<(), Error> {
    let [width, depth, _] = runner.world().surface().size();
    let mut edits = Vec::new();
    for n in 1..width.div_euclid(SIDE) {
        let gap = if n % 2 == 0 {
            0..GAP
        } else {
            depth - GAP..depth
        };
        for y in (0..depth).filter(|y| !gap.contains(y)) {
            // From where it stood in the row before, so that it has no hole at a turn.
            let [before, here] = [y - 1, y].map(|y| wall_at(n, y, cores));
            for x in before.min(here)..=before.max(here) {
                let top = runner.world().surface().surface_at(x, y);
                edits.extend((top..top + WALL).map(|z| VoxelEdit::Set {
                    at: [x, y, z],
                    material: Material::STONE,
                    by: None,
                }));
            }
        }
    }
    let mut edits = edits.into_iter().peekable();
    while let Some(edit) = edits.peek().copied() {
        match runner.world_mut().request_voxel_edit(edit) {
            Ok(()) => {
                edits.next();
            }
            Err(FileRefused::QueueFull { .. }) => play(runner, 1)?,
            Err(error) => return Err(refused("walling a match of guards", &error)),
        }
    }
    play(runner, 2)
}

fn play(runner: &mut Runner, ticks: usize) -> Result<(), Error> {
    for _ in 0..ticks {
        runner
            .step()
            .map_err(|error| refused("stepping a match of guards", &error))?;
        runner.clear_events();
    }
    Ok(())
}

/// The seats' cores, and where each stands.
type Cores<'a> = (&'a [(SeatId, BeaconId)], &'a [[i32; 2]]);

/// The Sentries `load` says, raised; and every gun of the match.
fn raise_the_guns(
    world: &mut World,
    stakes: &[Stake],
    (cores, places): Cores<'_>,
    load: Load,
) -> Result<Vec<Aimed>, Error> {
    let stood: Vec<[i32; 2]> = stakes
        .iter()
        .map(|(_, _, at)| *at)
        .chain(places.iter().copied())
        .collect();
    let mut guns: Vec<Aimed> = stakes
        .iter()
        .map(|(seat, _, at)| (*seat, *at, STAKE_REACH))
        .collect();
    guns.extend(
        SEATS
            .into_iter()
            .zip(places.iter().copied())
            .map(|(seat, at)| (seat, at, STAKE_REACH)),
    );
    for ([x, y], (seat, core)) in sentries(world, &stood, load)
        .into_iter()
        .zip(cores.iter().cycle())
    {
        let at = world.standing_point([x, y, 0]);
        world
            .raise_structure(*seat, *core, StructureKind::Sentry, at)
            .ok_or_else(|| layout("no room for a Sentry"))?;
        guns.push((*seat, [x, y], SENTRY_REACH));
    }
    Ok(guns)
}

/// Every Stake cabled to its seat's core, in the Push that is open.
fn lay_the_cables(
    runner: &mut Runner,
    stakes: &[Stake],
    (cores, places): Cores<'_>,
) -> Result<(), Error> {
    let ends = cores
        .iter()
        .zip(places)
        .map(|((seat, core), at)| (*seat, *core, *at));
    let mut joined: Vec<Stake> = ends.collect();
    for (seat, stake, at) in stakes {
        // Each to the nearest that is joined already, a tick apart: a tick has room for so
        // many voxels.
        let far = |(_, _, [x, y]): &&Stake| (x - at[0]).pow(2) + (y - at[1]).pow(2);
        let its = joined.iter().filter(|(of, _, _)| of == seat);
        let nearest = its.min_by_key(far).map(|(_, stake, _)| *stake);
        let nearest = nearest.ok_or_else(|| layout("a seat with no core"))?;
        if !runner
            .world_mut()
            .lay_cable_directly(*seat, nearest, *stake)
        {
            return Err(layout("a cable that cannot be laid"));
        }
        play(runner, 1)?;
        joined.push((*seat, *stake, *at));
    }
    Ok(())
}

fn arranged(root: &Path, seed: u64, load: Load) -> Result<Arranged, Error> {
    let mut world = a_world(root, seed)?;
    let hold = Common {
        roe: 1,
        retreat_hp_pct: 0,
    };
    let (mut cores, mut places) = (Vec::new(), Vec::new());
    for seat in SEATS {
        let row = world.beacons().row_of_ordinal(seat, 0);
        let row = row.ok_or_else(|| layout("a seat with no core"))?;
        let core = world.beacons().ids().get(row).copied();
        let core = core.map(BeaconId::new).ok_or_else(|| layout("a core"))?;
        let at = world.beacons().positions().get(row).copied();
        let [x, y, _] = at.ok_or_else(|| layout("a core's place"))?;
        world.set_common(core, hold);
        cores.push((seat, core));
        places.push([x.floor_voxels(), y.floor_voxels()]);
    }
    let mut stakes: Vec<Stake> = Vec::new();
    for (seat, [x, y]) in spots(&world, &places, load.stakes)? {
        let (seat, _) = *cores.get(seat).ok_or_else(|| layout("a seat"))?;
        let at = world.standing_point([x, y, 0]);
        let stake = world
            .place_beacon_directly(seat, at, MandateKind::Defend, PRIORITY_NORMAL)
            .ok_or_else(|| layout("a Stake that cannot stand"))?;
        world.set_common(stake, hold);
        if !world.set_defend(stake, orders(true), &[]) {
            return Err(layout("a Stake that does not defend"));
        }
        let past = world.rules().look_past_sphere_voxels();
        if i32::from(world.sphere_radius_voxels_of(stake)) + i32::from(past) != LIMIT {
            return Err(layout(
                "guards that go as far as the rules no longer let them",
            ));
        }
        stakes.push((seat, stake, [x, y]));
    }
    let guns = raise_the_guns(&mut world, &stakes, (&cores, &places), load)?;
    let mut runner =
        Runner::new(world).map_err(|error| refused("opening a match of guards", &error))?;
    runner
        .begin_push()
        .map_err(|error| refused("opening the Push of a match of guards", &error))?;
    lay_the_cables(&mut runner, &stakes, (&cores, &places))?;
    if load.ground == Ground::Shut {
        raise_the_walls(&mut runner, &places)?;
    }
    let guards = field(runner.world_mut(), &stakes, load);
    // The cables join, and every guard stands at its Stake.
    play(&mut runner, 20)?;
    for seat in SEATS {
        runner.world_mut().know_ground_directly(seat);
        runner.world_mut().know_buildings_directly(seat);
    }
    let mut save = Snapshot::capture(runner.world())
        .map_err(|error| refused("saving a match of guards", &error))?;
    fill_the_ears(
        &mut save,
        runner.world(),
        seed,
        (&stakes, &guns),
        load.ground,
    )?;
    if load.ground == Ground::Open {
        send_one_of_each(&mut save, runner.world(), (&stakes, &guards), &guns)?;
    }
    let on = taken_up(root, seed, &save)?;
    save.defend_looks.fill(0);
    save.ears.legs.clear();
    let off = taken_up(root, seed, &save)?;
    let known = SEATS.map(|seat| guns.iter().filter(|(of, _, _)| *of != seat).count());
    Ok(Arranged {
        on,
        off,
        stakes,
        guards,
        guns: known.into_iter().fold(0, usize::max),
    })
}

fn taken_up(root: &Path, seed: u64, save: &Snapshot) -> Result<Runner, Error> {
    let world = a_world(root, seed)?;
    let mut runner =
        Runner::new(world).map_err(|error| refused("opening a match of guards", &error))?;
    runner
        .restore(save)
        .map_err(|error| refused("restoring a match of guards", &error))?;
    runner.clear_events();
    Ok(runner)
}

/// Up to `load.guards` a seat, as it has room for, at its Stakes by turns.
fn field(world: &mut World, stakes: &[Stake], load: Load) -> Vec<(UnitId, usize)> {
    let mut guards = Vec::new();
    for seat in SEATS {
        let its = stakes
            .iter()
            .enumerate()
            .filter(|(_, (of, _, _))| *of == seat);
        for (n, (_, stake, [x, y])) in its.cycle().take(load.guards) {
            let at = world.standing_point([x + 1, *y, 0]);
            let guard = world.field_unit(seat, *stake, UnitKind::Raider, at);
            // What a seat's own machines leave room for.
            guards.extend(guard.map(|guard| (guard, n)));
        }
    }
    guards
}

/// Every seat has heard as many noises as it has room for, each from one to six squares
/// side by side that a guard of one of its Stakes may go to and does not see from there,
/// under no gun it knows of; by walls each from one square, across a wall from every
/// Stake.
fn fill_the_ears(
    save: &mut Snapshot,
    world: &World,
    seed: u64,
    (stakes, guns): (&[Stake], &[Aimed]),
    ground: Ground,
) -> Result<(), Error> {
    let room = world.rules().sensing().seat_ear_room.get();
    let grid = world.rules().squares();
    let mut draws = Draws::new(seed, NOISE_DRAWS);
    save.ears.next = room.checked_mul(3).ok_or(Error::Overflow("the noises"))?;
    save.ears.seats.clear();
    save.ears.units.clear();
    for seat in SEATS {
        let raw = u32::from(seat.raw());
        let squares: Vec<Square> = Square::all()
            .filter(|square| {
                let (x, y) = grid.middle(*square);
                let its = |reach| {
                    let mut its = stakes.iter().filter(|(of, _, _)| *of == seat);
                    its.any(|(_, _, at)| is_within([x, y], *at, reach))
                };
                let is_across = x.div_euclid(SIDE) % 2 == 0;
                its(LIMIT)
                    && !its(16)
                    && (ground == Ground::Open || is_across)
                    && !guns
                        .iter()
                        .any(|(of, at, reach)| *of != seat && is_within([x, y], *at, *reach))
            })
            .collect();
        let count = i32::try_from(squares.len()).map_err(|_| Error::Overflow("the squares"))?;
        let mut rows = Vec::new();
        for noise in 0..room {
            let place = |n: i32| usize::try_from(n).map_err(|_| Error::Overflow("a square"));
            let first = place(draws.below(count)?)?;
            let more = place(draws.below(6)?)?;
            let more = if ground == Ground::Open { more } else { 0 };
            let of_it = squares.iter().cycle().skip(first).take(more + 1);
            let patch = of_it.fold(Patch::EMPTY, |all, one| all.joined(Patch::only(*one)));
            let source = patch.squares().next();
            let source = source.ok_or_else(|| layout("an empty patch"))?;
            let last = save.tick.checked_sub(noise % 16);
            let last = last.ok_or(Error::Overflow("the tick a noise was heard"))?;
            rows.push(row_of(room * raw + noise, source, patch, last));
        }
        save.ears.seats.push((raw, raw, rows));
    }
    Ok(())
}

/// The first guard of every Stake that heard of a square its guards may go to is on its
/// way there: to the last such noise, and the nearest of its squares.
fn send_one_of_each(
    save: &mut Snapshot,
    world: &World,
    (stakes, guards): (&[Stake], &[(UnitId, usize)]),
    guns: &[Aimed],
) -> Result<(), Error> {
    let grid = world.rules().squares();
    let mut legs = Vec::new();
    for (n, (seat, stake, at)) in stakes.iter().enumerate() {
        let guard = guards.iter().find(|(_, of)| *of == n);
        let (guard, _) = guard.ok_or_else(|| layout("a Stake with no guard"))?;
        let heard = save
            .ears
            .seats
            .iter()
            .find(|(of, _, _)| *of == u32::from(seat.raw()));
        let (_, _, rows) = heard.ok_or_else(|| layout("a seat that heard nothing"))?;
        let near = |square: &Square| {
            let (x, y) = grid.middle(*square);
            is_within([x, y], *at, LIMIT)
                && !is_within([x, y], *at, 16)
                && !guns
                    .iter()
                    .any(|(of, gun, reach)| of != seat && is_within([x, y], *gun, *reach))
        };
        let to = rows.iter().rev().find_map(|row| {
            let source = Square::all().find(|square| square.raw() == row.1)?;
            near(&source).then_some((row.0, u16::from(source.raw())))
        });
        let row = world.units().row_of(*guard);
        let row = row.map_err(|_| layout("a guard that is gone"))?.raw();
        legs.extend(to.map(|(noise, square)| (row, noise, square, stake.raw(), false)));
    }
    legs.sort_unstable();
    save.ears.legs = legs;
    Ok(())
}

/// `ns` in words, with its sign.
fn signed(ns: i128) -> String {
    let sign = if ns < 0 { "-" } else { "" };
    format!("{sign}{}", micros(ns.unsigned_abs()))
}

/// One arrangement in words.
#[must_use]
pub fn guarding_line(of: &Guarding) -> String {
    let [dearest, tenth, mean] = of.added_ns.map(signed);
    let [on, off] = of.whole_ns.map(micros);
    let [mean_on, mean_off] = of.mean_ns.map(micros);
    format!(
        "{} Stakes, {} guards, {} guns known, {}: looking adds {dearest} to the programs of one of \
         {} decision ticks, {tenth} to the tenth and {mean} to the mean one; the dearest whole \
         tick {on} against {off} without, the mean {mean_on} against {mean_off}; {} out at the \
         most, {} sent, {} home, {} fell, {} asked, {} refused; {} search steps in one question at the \
         most, {} in all, and {} ({}) to price any walk that could be asked for; {} \
         sensor places ({}) read to say once what armed enemies one guard sees",
        of.stakes,
        of.guards,
        of.guns,
        match of.ground {
            Ground::Open => "open ground",
            Ground::Shut => "walls and no way",
        },
        of.decisions,
        of.out,
        of.sent,
        of.home,
        of.lost,
        of.asked,
        of.refused,
        of.steps,
        of.all_steps,
        of.most_steps,
        micros(of.most_steps_ns),
        of.places,
        micros(of.places_ns),
    )
}
