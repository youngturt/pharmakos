// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What it costs a match that its scouts go to look where guns were heard (M8's
//! `ears2`; `docs/design/sensing.md`, section 3.6).
//!
//! Three seats with their Survey scouts, every column known, every seat's ears full, and
//! the guns each seat knows of spread over the map between them. In one load
//! ([`Ground::Explored`]) every cell is explored and every patch heard is tight, so that a
//! scout has nothing to do but look; in the next ([`Ground::Moving`]) the ground about the
//! Stakes is not explored, and enemy raiders walk to and fro in sight of them, so that
//! what a scout knows changes all the time; in the last ([`Ground::Spent`]) all ground is
//! explored and nothing heard is left to go to: half of it was looked at and the rest came
//! from too many squares.
//!
//! What is timed is all that looking adds to a decision tick, by itself
//! ([`Meter::looking`]): choosing where to look as the scouts are decided, their looking
//! about them, what they let go at the tick's end, and the hash of all of it. It is
//! never the difference of two runs: a scout out to look no longer searches for a cell to
//! scan, and that would hide what looking costs. Each is the fastest of some runs over
//! copies of one world. Beside it stands the counted work, which is the same on every
//! machine.
//!
//! **These are sizing figures**, as [`crate::air`]'s are: they certify nothing, no gate
//! and no alarm reads them, and they are run by hand (`tests/air.rs`).

use std::cell::Cell;
use std::path::Path;
use std::time::Instant;

use pharmakos_sim::air::{Patch, Square};
use pharmakos_sim::ears::{HeardRow, SoundKind};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::{MandateKind, Meter, Unmeasured};
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::survey::cell_of;
use pharmakos_sim::tables::{
    AreaKind, BeaconId, ColumnBox, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::world::{PHASE_ORDER, Phase, World, WorldConfig};

use crate::error::Error;
use crate::p3::Draws;
use crate::quick::committed_rules;
use crate::stats::micros;

/// Which of the decision ticks, the dearest first, is told beside the dearest.
const AFTER: usize = 9;

/// The seats of a match.
pub(crate) const SEATS: [SeatId; 3] = [SeatId::new(0), SeatId::new(1), SeatId::new(2)];

/// The Survey Stakes of a seat, beside its core.
const POSTS: usize = 2;

const NOISE_DRAWS: u64 = 0x4149_5203;

/// What a match is laid out with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Load {
    /// The scouts of a seat, at the most.
    pub scouts: usize,
    /// The Sentries over the map, at the most.
    pub sentries: usize,
    /// What there is to do.
    pub ground: Ground,
    /// Whether each seat's room for voices is full too.
    pub voices: bool,
}

/// What there is to do for the scouts of a [`Load`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ground {
    /// Places to look at, and nothing else.
    Explored,
    /// Those, cells never explored about the Stakes, and guns that move.
    Moving,
    /// Nothing to go to: what was heard was looked at, or came from too many squares.
    Spent,
}

/// The enemy raiders in sight of each Stake of a load that is not settled.
const PROWLERS: usize = 2;

/// One arrangement and what its decision ticks cost.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Scouting {
    /// The scouts fielded.
    pub scouts: usize,
    /// The guns a seat knows of: every Stake and Sentry of the others.
    pub guns: usize,
    /// [`Load::ground`].
    pub ground: Ground,
    /// [`Load::voices`].
    pub voices: bool,
    /// The decision ticks timed.
    pub decisions: usize,
    /// The scouts that set out for somewhere, one count for each time.
    pub legs: usize,
    /// What looking adds to the decision tick it adds the most to, in nanoseconds.
    pub dearest_ns: u128,
    /// The tenth most.
    pub tenth_ns: u128,
    /// What it adds to the mean one.
    pub mean_ns: u128,
    /// The most the hash of it adds to a tick, in nanoseconds; in the figures above.
    pub hash_ns: u128,
    /// The most nodes that looking pops on a decision tick.
    pub pops: u64,
    /// The most it pops on one beside the longest walk it prices there.
    pub beside: u64,
    /// The most rows it reads on one.
    pub rows: u64,
    /// All it pops, over all of them.
    pub all_pops: u64,
    /// The dearest decision tick's whole programs phase, in nanoseconds.
    pub programs_ns: u128,
}

/// What the scouts' looking takes, by itself.
#[derive(Debug, Default)]
struct Looking {
    since: Cell<Option<Instant>>,
    ns: Cell<u128>,
    pops: Cell<u64>,
    longest: Cell<u64>,
    rows: Cell<u64>,
    lost: Cell<bool>,
}

impl Looking {
    fn add(&self, to: &Cell<u64>, more: Option<u64>) {
        if self.since.get().is_none() {
            return;
        }
        match more.and_then(|more| to.get().checked_add(more)) {
            Some(sum) => to.set(sum),
            None => self.lost.set(true),
        }
    }
}

impl Meter for Looking {
    fn rows(&self, rows: usize) {
        self.add(&self.rows, u64::try_from(rows).ok());
    }

    fn measured(&self, units: Result<u64, Unmeasured>) {
        // Each walk is measured by itself.
        if let (Some(_), Ok(walk)) = (self.since.get(), units) {
            self.longest.set(self.longest.get().max(walk));
        }
        self.add(&self.pops, units.ok());
    }

    fn looking(&self, on: bool) {
        let now = Instant::now();
        if let Some(since) = self.since.take() {
            self.ns.set(self.ns.get() + (now - since).as_nanos());
        }
        self.since.set(on.then_some(now));
    }
}

/// The counted work of looking on one decision tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Work {
    pops: u64,
    /// The pops but those of the longest walk.
    beside: u64,
    rows: u64,
}

/// What looking takes of one decision tick, from `world` as its programs phase finds it:
/// its time, that of its hash alone, and its work.
fn looking(world: &World, enc: &mut Enc) -> Result<(u128, u128, Work), Error> {
    let mut copy = world.clone();
    let meter = Looking::default();
    copy.decide_scouts_again(&meter);
    meter.looking(true);
    copy.look_about_again(&meter);
    meter.looking(false);
    if meter.lost.get() {
        return Err(Error::Overflow("the work of looking"));
    }
    enc.clear();
    let started = Instant::now();
    copy.ears().encode_the_looking(enc);
    let hash = started.elapsed().as_nanos();
    let pops = meter.pops.get();
    let beside = pops.checked_sub(meter.longest.get());
    let work = Work {
        pops,
        beside: beside.ok_or(Error::Overflow("the work of looking"))?,
        rows: meter.rows.get(),
    };
    Ok((meter.ns.get() + hash, hash, work))
}

/// What looking adds to `decisions` decision ticks of a match on `seed` laid out as `load`
/// says, with each seat's ears full; each the fastest of `runs`.
///
/// # Errors
///
/// When the match cannot be built, saved or stepped, its work differs from one run to the
/// next, or fewer than ten decision ticks are asked for.
pub fn decisions(
    root: &Path,
    seed: u64,
    load: Load,
    (decisions, runs): (usize, usize),
) -> Result<Scouting, Error> {
    let Arranged {
        mut runner,
        scouts,
        guns,
        prowlers,
    } = arranged(root, seed, load)?;
    let world = runner.world_mut();
    let [mut enc, mut scrap] = [0; 2].map(|_| Enc::with_capacity(1 << 20));
    let mut costs: Vec<u128> = Vec::new();
    let (mut legs, mut hash_ns, mut programs_ns) = (0, 0, 0);
    let (mut most, mut all_pops) = (Work::default(), 0);
    let stepping =
        |error: pharmakos_sim::world::TickError| refused("stepping a match of scouts", &error);
    while costs.len() < decisions {
        prowl(world, &prowlers)?;
        world.begin_tick().map_err(stepping)?;
        for phase in PHASE_ORDER {
            if phase == Phase::Hash {
                continue;
            }
            if phase != Phase::Programs || !world.is_decision_tick() {
                world.run_phase(phase).map_err(stepping)?;
                continue;
            }
            let (mut best, mut least_hash, work) = looking(world, &mut scrap)?;
            for _ in 1..runs {
                let (ns, hash, again) = looking(world, &mut scrap)?;
                if again != work {
                    return Err(Error::Drift("looking again did other work".to_owned()));
                }
                (best, least_hash) = (best.min(ns), least_hash.min(hash));
            }
            hash_ns = hash_ns.max(least_hash);
            costs.push(best);
            most = Work {
                pops: most.pops.max(work.pops),
                beside: most.beside.max(work.beside),
                rows: most.rows.max(work.rows),
            };
            all_pops += work.pops;
            let before = world.units().destinations().to_vec();
            let started = Instant::now();
            world.run_phase(phase).map_err(stepping)?;
            programs_ns = programs_ns.max(started.elapsed().as_nanos());
            let after = world.units().destinations().iter().zip(before);
            legs += after.filter(|(now, before)| **now != *before).count();
        }
        world.end_tick(&mut enc).map_err(stepping)?;
        world.clear_events();
    }
    let count = u128::try_from(costs.len()).map_err(|_| Error::Overflow("the decisions"))?;
    let mean_ns = costs
        .iter()
        .sum::<u128>()
        .checked_div(count)
        .ok_or(Error::Empty("no decision was timed".to_owned()))?;
    costs.sort_unstable();
    let short = |n: usize| Error::Empty(format!("no {n} decisions dearer than one timed"));
    let cost = |n: usize| costs.iter().rev().nth(n).copied().ok_or_else(|| short(n));
    Ok(Scouting {
        scouts,
        guns,
        ground: load.ground,
        voices: load.voices,
        decisions: costs.len(),
        legs,
        dearest_ns: cost(0)?,
        tenth_ns: cost(AFTER)?,
        mean_ns,
        hash_ns,
        pops: most.pops,
        beside: most.beside,
        rows: most.rows,
        all_pops,
        programs_ns,
    })
}

/// An enemy raider in sight of a Stake, and the three columns it stands on by turns.
type Prowler = (UnitId, [[i32; 2]; 3]);

/// Each of `prowlers` takes a step every five ticks.
fn prowl(world: &mut World, prowlers: &[Prowler]) -> Result<(), Error> {
    let turn = world.tick().raw().div_euclid(5).rem_euclid(3);
    let turn = usize::try_from(turn).map_err(|_| Error::Overflow("a turn"))?;
    for (unit, steps) in prowlers {
        let step = steps.get(turn).copied();
        let [x, y] = step.ok_or(Error::Overflow("a turn"))?;
        let at = world.standing_point([x, y, 0]);
        if !world.place_unit_directly(*unit, at) {
            return Err(Error::Layout("a raider that is gone".to_owned()));
        }
    }
    Ok(())
}

/// A refusal of the sim's, met while `during`.
pub(crate) fn refused(during: &'static str, error: &impl std::fmt::Display) -> Error {
    Error::Sim {
        during,
        reason: error.to_string(),
    }
}

pub(crate) fn a_world(root: &Path, seed: u64) -> Result<World, Error> {
    let mut rules = committed_rules(root)?.message().clone();
    // Cores that power their seat's whole share of units.
    let power = rules
        .power
        .as_mut()
        .ok_or_else(|| Error::Rules("no power block".to_owned()))?;
    power.core_surplus_kw = 1_000;
    power.map_ceiling_kw = 10_000;
    World::new(&WorldConfig {
        match_seed: seed,
        seats: 3,
        rules: RulesTable::from_message(&rules).map_err(|error| Error::Rules(error.to_string()))?,
        match_settings: MatchSettings {
            segment_lengths_ms: vec![480_000],
            round_limit: 1,
            first_round: None,
        },
    })
    .map_err(|error| refused("building a match of scouts", &error))
}

/// The match of [`decisions`] in its Push.
struct Arranged {
    runner: Runner,
    /// How many scouts it fields.
    scouts: usize,
    /// How many guns that stand seat 0 knows of.
    guns: usize,
    prowlers: Vec<Prowler>,
}

fn arranged(root: &Path, seed: u64, load: Load) -> Result<Arranged, Error> {
    let mut world = a_world(root, seed)?;
    let [width, depth, _] = world.surface().size();
    let layout = |what: &str| Error::Layout(what.to_owned());
    let hold = Common {
        roe: 1,
        retreat_hp_pct: 0,
    };
    let mut stakes: Vec<[i32; 2]> = Vec::new();
    let mut posts: Vec<(SeatId, BeaconId, [i32; 2])> = Vec::new();
    let mut cores: Vec<BeaconId> = Vec::new();
    for seat in SEATS {
        let row = world.beacons().row_of_ordinal(seat, 0);
        let row = row.ok_or_else(|| layout("a seat with no core"))?;
        let core = world.beacons().ids().get(row).copied();
        let core = core.map(BeaconId::new).ok_or_else(|| layout("a core"))?;
        let at = world.beacons().positions().get(row).copied();
        let [x, y, _] = at.ok_or_else(|| layout("a core's place"))?;
        let (x, y) = (x.floor_voxels(), y.floor_voxels());
        world.set_common(core, hold);
        cores.push(core);
        stakes.push([x, y]);
        let toward = [(width - 2 * x).signum(), (depth - 2 * y).signum()];
        let [right, down] = toward.map(|side| if side == 0 { 1 } else { side });
        let mut placed = 0;
        for off in 12..40 {
            for [dx, dy] in [[off, 0], [0, off]] {
                let at = [x + dx * right, y + dy * down];
                let clear = stakes.iter().all(|[sx, sy]| {
                    [sx, sy] == [&x, &y] || (sx - at[0]).abs() + (sy - at[1]).abs() > 16
                });
                if placed == POSTS || !clear {
                    continue;
                }
                let place = world.standing_point([at[0], at[1], 0]);
                let post =
                    world.place_beacon_directly(seat, place, MandateKind::Survey, PRIORITY_NORMAL);
                let Some(post) = post else {
                    continue;
                };
                world.set_common(post, hold);
                world.set_scouts(post, 0);
                if !world.lay_cable_directly(seat, core, post) {
                    return Err(layout("a cable that cannot be laid"));
                }
                stakes.push(at);
                posts.push((seat, post, at));
                placed += 1;
            }
        }
        if placed != POSTS {
            return Err(layout("no room for the Stakes beside a core"));
        }
    }
    let raised = guard_the_map(&mut world, &cores, &stakes, load.sentries)?;
    let guns = SEATS.len() * (POSTS + 1) - (POSTS + 1)
        + raised.iter().filter(|seat| **seat != SEATS[0]).count();
    let prowlers = if load.ground == Ground::Moving {
        unsettle(&mut world, &cores, &posts)?
    } else {
        Vec::new()
    };
    let scouts = field_and_explore(&mut world, &posts, load);
    let mut runner =
        Runner::new(world).map_err(|error| refused("opening a match of scouts", &error))?;
    runner
        .begin_push()
        .map_err(|error| refused("opening the Push of a match of scouts", &error))?;
    // The cables join, and every seat's scouts stand at its Stakes.
    for _ in 0..20 {
        runner
            .step()
            .map_err(|error| refused("stepping a match of scouts", &error))?;
        runner.clear_events();
    }
    for seat in SEATS {
        runner.world_mut().know_buildings_directly(seat);
    }
    let mut save = Snapshot::capture(runner.world())
        .map_err(|error| refused("saving a match of scouts", &error))?;
    fill_the_ears(&mut save, runner.world(), (seed, &stakes), load)?;
    let world = a_world(root, seed)?;
    runner = Runner::new(world).map_err(|error| refused("opening a match of scouts", &error))?;
    runner
        .restore(&save)
        .map_err(|error| refused("restoring a match of scouts", &error))?;
    runner.clear_events();
    Ok(Arranged {
        runner,
        scouts,
        guns,
        prowlers,
    })
}

/// Have each of `posts` scan the ground about it, and stand [`PROWLERS`] raiders of the
/// next seat in sight of it, on the way to the middle of the map.
fn unsettle(
    world: &mut World,
    cores: &[BeaconId],
    posts: &[(SeatId, BeaconId, [i32; 2])],
) -> Result<Vec<Prowler>, Error> {
    let [width, depth, _] = world.surface().size();
    let layout = |what: &str| Error::Layout(what.to_owned());
    let mut prowlers = Vec::new();
    for (seat, post, [x, y]) in posts {
        // The part of the ground about the post that is on the map.
        let side = |at: i32, long: i32| {
            i16::try_from(at.clamp(0, long - 1)).map_err(|_| Error::Overflow("a column"))
        };
        let low = [side(x - 90, width)?, side(y - 90, depth)?];
        let high = [side(x + 90, width)?, side(y + 90, depth)?];
        let area = ColumnBox::new(low, high);
        let area = area.ok_or_else(|| layout("ground to scan off the map"))?;
        let by = world.standing_point([*x, *y, 0]);
        world
            .add_area(*post, AreaKind::Probe, by, area)
            .map_err(|_| layout("no room for ground to scan"))?;
        let theirs = SEATS
            .into_iter()
            .zip(cores)
            .cycle()
            .skip_while(|(of, _)| of != seat)
            .nth(1);
        let (of, core) = theirs.ok_or_else(|| layout("no other seat"))?;
        let toward = [(width - 2 * x).signum(), (depth - 2 * y).signum()];
        for n in 0..PROWLERS {
            let off = if n == 0 { [18, 5] } else { [5, 18] };
            let step = |k: i32| [x + off[0] * toward[0] + k, y + off[1] * toward[1]];
            let steps = [0, 1, 2].map(step);
            let at = world.standing_point([steps[0][0], steps[0][1], 0]);
            let unit = world.field_unit(of, *core, UnitKind::Raider, at);
            prowlers.push((unit.ok_or_else(|| layout("no room for a raider"))?, steps));
        }
    }
    Ok(prowlers)
}

/// Field up to `load.scouts` a seat at its `posts` by turns, and have every seat know all
/// the ground and, but where guns move, have explored it. How many were fielded.
fn field_and_explore(
    world: &mut World,
    posts: &[(SeatId, BeaconId, [i32; 2])],
    load: Load,
) -> usize {
    let [width, depth, _] = world.surface().size();
    let mut fielded = 0;
    for turn in 0..load.scouts {
        for (seat, post, [x, y]) in posts
            .iter()
            .enumerate()
            .filter(|(n, _)| n % POSTS == turn % POSTS)
            .map(|(_, post)| *post)
        {
            let at = world.standing_point([x + 1, y, 0]);
            let unit = world.field_unit(seat, post, UnitKind::Scout, at);
            fielded += usize::from(unit.is_some());
        }
    }
    let cells: std::collections::BTreeSet<u32> = (0..width)
        .step_by(8)
        .flat_map(|x| (0..depth).step_by(8).map(move |y| [x, y]))
        .filter_map(cell_of)
        .collect();
    for seat in SEATS {
        world.know_ground_directly(seat);
        for cell in cells.iter().filter(|_| load.ground != Ground::Moving) {
            world.mark_explored_directly(seat, *cell);
        }
    }
    fielded
}

/// Raise up to `sentries` over the map, by turns among the seats and out of reach of
/// every Stake; and say whose they are.
fn guard_the_map(
    world: &mut World,
    cores: &[BeaconId],
    stakes: &[[i32; 2]],
    sentries: usize,
) -> Result<Vec<SeatId>, Error> {
    if sentries == 0 {
        return Ok(Vec::new());
    }
    let [width, depth, _] = world.surface().size();
    let mut owners = SEATS.into_iter().zip(cores.iter().copied()).cycle();
    let mut raised = Vec::new();
    // Every few of a fine grid, so that they lie all over it.
    let spots: Vec<[i32; 2]> = (16..depth - 16)
        .step_by(44)
        .flat_map(|y| (16..width - 16).step_by(44).map(move |x| [x, y]))
        .filter(|[x, y]| {
            stakes
                .iter()
                .all(|[sx, sy]| (sx - x).pow(2) + (sy - y).pow(2) > 34 * 34)
        })
        .collect();
    let stride = spots.len().checked_div(sentries).filter(|n| *n > 0);
    let stride = stride.ok_or_else(|| Error::Layout("fewer places than Sentries".to_owned()))?;
    for [x, y] in spots.into_iter().step_by(stride) {
        if raised.len() == sentries {
            break;
        }
        let Some((seat, core)) = owners.next() else {
            break;
        };
        let at = world.standing_point([x, y, 0]);
        if world
            .raise_structure(seat, core, StructureKind::Sentry, at)
            .is_some()
        {
            raised.push(seat);
        }
    }
    Ok(raised)
}

/// Every seat has heard as many noises as it has room for, each from a patch of one to
/// six squares side by side ([`Ground::Spent`] apart), away from every Stake; the freshest of them at sixteen
/// different times.
fn fill_the_ears(
    save: &mut Snapshot,
    world: &World,
    (seed, stakes): (u64, &[[i32; 2]]),
    load: Load,
) -> Result<(), Error> {
    let ground = load.ground;
    let guns = world.rules().sensing().seat_ear_room.get();
    let voices = if load.voices {
        world.rules().radio().seat_room.get()
    } else {
        0
    };
    let room = guns.checked_add(voices);
    let room = room.ok_or(Error::Overflow("the noises"))?;
    let grid = world.rules().squares();
    let mut draws = Draws::new(seed, NOISE_DRAWS);
    let far = |square: Square| {
        let (x, y) = grid.middle(square);
        stakes
            .iter()
            .all(|[sx, sy]| (sx - x).pow(2) + (sy - y).pow(2) > 60 * 60)
    };
    let squares: Vec<Square> = Square::all().filter(|square| far(*square)).collect();
    let count = i32::try_from(squares.len()).map_err(|_| Error::Overflow("the squares"))?;
    let given = room.checked_mul(3);
    save.ears.next = given.ok_or(Error::Overflow("the noises"))?;
    save.ears.seats.clear();
    save.ears.units.clear();
    for seat in SEATS {
        let raw = u32::from(seat.raw());
        let mut rows: Vec<HeardRow> = Vec::new();
        for noise in 0..room {
            let first =
                usize::try_from(draws.below(count)?).map_err(|_| Error::Overflow("a square"))?;
            let many = usize::try_from(draws.below(6)?).map_err(|_| Error::Overflow("a patch"))?;
            let spent = ground == Ground::Spent;
            // More squares than are a place, for every second one of a load that is spent.
            let more = if spent && noise % 2 == 1 { 12 } else { 0 };
            let of_it = squares.iter().cycle().skip(first).take(many + 1 + more);
            let patch = of_it.fold(Patch::EMPTY, |all, one| all.joined(Patch::only(*one)));
            let source = patch.squares().next();
            let source = source.ok_or_else(|| Error::Layout("an empty patch".to_owned()))?;
            let last = save.tick.checked_sub(noise % 16);
            let last = last.ok_or(Error::Overflow("the tick a noise was heard"))?;
            let mut row = row_of(room * raw + noise, source, patch, last);
            if spent && noise % 2 == 0 {
                // LOOKED: all of it.
                row.10 = row.4;
            }
            if noise >= guns {
                (row.2, row.3) = (SoundKind::Scout.id(), SoundKind::Voice.id());
            }
            rows.push(row);
        }
        save.ears.seats.push((raw, raw, rows));
    }
    Ok(())
}

pub(crate) fn row_of(noise: u32, source: Square, patch: Patch, last: u32) -> HeardRow {
    // Its seat was told of a patch that is a place, once.
    let is_told = patch.count() <= 6;
    // LOOKED: the last two columns.
    let words = patch.words();
    (
        noise,
        source.raw(),
        1,
        1,
        words,
        1,
        last,
        last,
        last,
        is_told,
        [0; 4],
        false,
    )
}

/// One arrangement in words.
#[must_use]
pub fn scouting_line(of: &Scouting) -> String {
    format!(
        "{} scouts, {} guns known, {}{}: looking adds {} to one of {} decision ticks, {} to the \
         tenth and {} to the mean one, {} at the most of it the hash; {} pops, {} beside \
         the longest walk, and {} rows at the most, {} pops in all; the whole programs phase takes {} at the most, {} legs begun",
        of.scouts,
        of.guns,
        match of.ground {
            Ground::Explored => "all ground explored",
            Ground::Moving => "and more that move",
            Ground::Spent => "nothing left to go to",
        },
        if of.voices { ", voices too" } else { "" },
        micros(of.dearest_ns),
        of.decisions,
        micros(of.tenth_ns),
        micros(of.mean_ns),
        micros(of.hash_ns),
        of.pops,
        of.beside,
        of.rows,
        of.all_pops,
        micros(of.programs_ns),
        of.legs,
    )
}
