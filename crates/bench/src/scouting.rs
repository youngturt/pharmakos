// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What it costs a match that its scouts go to look where guns were heard (M8's
//! `ears2`; `docs/design/sensing.md`, section 3.6).
//!
//! Three seats with their Survey scouts, every cell explored and every column known, so
//! that a scout has nothing to do but look; every seat's ears full of tight patches; and
//! the guns each seat knows of spread over the map between them. What is timed is the
//! programs phase of each decision tick, where every seat's scouts are decided, the
//! fastest of [`RUNS`] over copies of one world.
//!
//! **These are sizing figures**, as [`crate::air`]'s are: they certify nothing, no gate
//! and no alarm reads them, and they are run by hand (`tests/air.rs`).

use std::path::Path;
use std::time::Instant;

use pharmakos_sim::air::{Patch, Square};
use pharmakos_sim::ears::HeardRow;
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::survey::cell_of;
use pharmakos_sim::tables::{BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitKind};
use pharmakos_sim::world::{PHASE_ORDER, Phase, World, WorldConfig};

use crate::error::Error;
use crate::p3::Draws;
use crate::quick::committed_rules;
use crate::stats::micros;

/// How often each decision tick's phase is run again.
const RUNS: usize = 4;

/// Which of the decision ticks, the dearest first, is told beside the dearest: a tick
/// or two are dear whatever was heard, as every scout chooses at once.
const AFTER: usize = 9;

/// The seats of a match.
const SEATS: [SeatId; 3] = [SeatId::new(0), SeatId::new(1), SeatId::new(2)];

/// The Survey Stakes of a seat, beside its core.
const POSTS: usize = 2;

const NOISE_DRAWS: u64 = 0x4149_5203;

/// One arrangement and what its decision ticks cost.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Scouting {
    /// The scouts fielded.
    pub scouts: usize,
    /// The guns a seat knows of: every Stake and Sentry of the others.
    pub guns: usize,
    /// Whether anything was heard.
    pub heard: bool,
    /// The decision ticks timed.
    pub decisions: usize,
    /// The scouts that set out for somewhere, one count for each time.
    pub legs: usize,
    /// The dearest decision tick's programs phase, in nanoseconds.
    pub dearest_ns: u128,
    /// The tenth dearest's.
    pub tenth_ns: u128,
    /// The mean one's.
    pub mean_ns: u128,
}

/// The programs phase of `decisions` decision ticks of a match on `seed` with up to
/// `scouts` a seat and `sentries` over the map, and each seat's ears full where `heard`.
///
/// # Errors
///
/// When the match cannot be built, saved or stepped, or fewer than ten decision ticks
/// are asked for.
pub fn decisions(
    root: &Path,
    seed: u64,
    (scouts, sentries): (usize, usize),
    heard: bool,
    decisions: usize,
) -> Result<Scouting, Error> {
    let (mut runner, fielded, guns) = arranged(root, seed, (scouts, sentries), heard)?;
    let world = runner.world_mut();
    let mut enc = pharmakos_sim::encoding::Enc::with_capacity(1 << 20);
    let (mut legs, mut costs) = (0, Vec::<u128>::new());
    let stepping =
        |error: pharmakos_sim::world::TickError| refused("stepping a match of scouts", &error);
    while costs.len() < decisions {
        world.begin_tick().map_err(stepping)?;
        for phase in PHASE_ORDER {
            if phase == Phase::Hash {
                continue;
            }
            if phase == Phase::Programs && world.is_decision_tick() {
                let mut best = u128::MAX;
                for _ in 0..RUNS {
                    let mut copy = world.clone();
                    let started = Instant::now();
                    let ran = copy.run_phase(phase);
                    best = best.min(started.elapsed().as_nanos());
                    ran.map_err(stepping)?;
                }
                costs.push(best);
                let before = world.units().destinations().to_vec();
                world.run_phase(phase).map_err(stepping)?;
                let after = world.units().destinations().iter().zip(before);
                legs += after.filter(|(now, before)| **now != *before).count();
            } else {
                world.run_phase(phase).map_err(stepping)?;
            }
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
    let from_the_top = |n: usize| {
        let cost = costs.iter().rev().nth(n).copied();
        cost.ok_or_else(|| Error::Empty(format!("no {n} decisions dearer than one timed")))
    };
    Ok(Scouting {
        scouts: fielded,
        guns,
        heard,
        decisions: costs.len(),
        legs,
        dearest_ns: from_the_top(0)?,
        tenth_ns: from_the_top(AFTER)?,
        mean_ns,
    })
}

/// A refusal of the sim's, met while `during`.
fn refused(during: &'static str, error: &impl std::fmt::Display) -> Error {
    Error::Sim {
        during,
        reason: error.to_string(),
    }
}

fn a_world(root: &Path, seed: u64) -> Result<World, Error> {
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

/// The match of [`decisions`] in its Push, how many scouts it fields and how many guns
/// seat 0 knows of.
fn arranged(
    root: &Path,
    seed: u64,
    (scouts, sentries): (usize, usize),
    heard: bool,
) -> Result<(Runner, usize, usize), Error> {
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
    let raised = guard_the_map(&mut world, &cores, &stakes, sentries)?;
    let guns = SEATS.len() * (POSTS + 1) - (POSTS + 1)
        + raised.iter().filter(|seat| **seat != SEATS[0]).count();
    let fielded = field_and_explore(&mut world, &posts, scouts);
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
    if heard {
        let mut save = Snapshot::capture(runner.world())
            .map_err(|error| refused("saving a match of scouts", &error))?;
        fill_the_ears(&mut save, runner.world(), (seed, &stakes))?;
        let world = a_world(root, seed)?;
        runner =
            Runner::new(world).map_err(|error| refused("opening a match of scouts", &error))?;
        runner
            .restore(&save)
            .map_err(|error| refused("restoring a match of scouts", &error))?;
        runner.clear_events();
    }
    Ok((runner, fielded, guns))
}

/// Field up to `scouts` a seat at its `posts` by turns, and have every seat know all the
/// ground and have explored it. How many were fielded.
fn field_and_explore(
    world: &mut World,
    posts: &[(SeatId, BeaconId, [i32; 2])],
    scouts: usize,
) -> usize {
    let [width, depth, _] = world.surface().size();
    let mut fielded = 0;
    for turn in 0..scouts {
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
        for cell in &cells {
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
/// six squares side by side, away from every Stake; the freshest of them at sixteen
/// different times.
fn fill_the_ears(
    save: &mut Snapshot,
    world: &World,
    (seed, stakes): (u64, &[[i32; 2]]),
) -> Result<(), Error> {
    let room = world.rules().sensing().seat_ear_room.get();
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
            let of_it = squares.iter().skip(first).take(many + 1);
            let patch = of_it.fold(Patch::EMPTY, |all, one| all.joined(Patch::only(*one)));
            let source = patch.squares().next();
            let source = source.ok_or_else(|| Error::Layout("an empty patch".to_owned()))?;
            let last = save.tick.checked_sub(noise % 16);
            let last = last.ok_or(Error::Overflow("the tick a noise was heard"))?;
            rows.push(row_of(room * raw + noise, source, patch, last));
        }
        save.ears.seats.push((raw, raw, rows));
    }
    Ok(())
}

fn row_of(noise: u32, source: Square, patch: Patch, last: u32) -> HeardRow {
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
        true,
        [0; 4],
        false,
    )
}

/// One arrangement in words.
#[must_use]
pub fn scouting_line(of: &Scouting) -> String {
    format!(
        "{} scouts, {} guns known, {}: the programs phase takes {} on the dearest of {} \
         decision ticks, {} on the tenth and {} on the mean one, {} legs begun",
        of.scouts,
        of.guns,
        if of.heard {
            "ears full"
        } else {
            "nothing heard"
        },
        micros(of.dearest_ns),
        of.decisions,
        micros(of.tenth_ns),
        micros(of.mean_ns),
        of.legs,
    )
}
