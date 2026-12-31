// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What M8's ears will cost, measured before anything is built on the one sum
//! (`docs/design/m8-plan-ears.md`, lane `ears0`).
//!
//! * **The gate's load** ([`gate_load`]). G3′-real's heaviest segment: its real
//!   shots gathered, a round of [`ROUND_TICKS`] at a time, into the squares they came
//!   from, and heard by every Stake and unit standing as the round closes. The
//!   round that asks for the most lines is the one timed.
//! * **The ceiling** ([`ceiling`]). As many ears as the limits allow, placed by
//!   hand on the middle of the map, where a gun's whole reach is on it, with a
//!   gun firing in every one of the 256 squares; and the same with every line walked to its end and none
//!   of the walk's short answers open to it, which is dearer than any map.
//! * **Without gathering** ([`ungathered`]). One sound for each shot, as many as
//!   can be fired on one tick.
//! * **The whole of it** ([`whole_ticks`], M8's `ears1`). The real ticks of a match at its
//!   limits: everything the combat phase does to hear them, and the hashing of what was
//!   heard. Once with every unit firing, spread over the map, and once with 42 Stakes
//!   standing and most units at them, where each looks for another that listens for it.
//! * **P7** ([`coverage`]). 200 Masts and 42 Stakes on each of
//!   [`crate::p3::P3_SEEDS`]' ground, and the bit for each pair that says whether
//!   the Mast hears the Stake's shout clearly: every pair, and one Mast raised. Step B
//!   keeps no such bit, and asks for one Stake as its key is pressed: that too.
//!
//! # The dearest tick
//!
//! A tick's p99 is set by its worst ticks, so the figure the lane stops on is the
//! dearest single one. The ears of a holder take turns by their row, as many
//! on each tick of the round, and its last tick also closes it: it reads
//! what each holder's crossed patches came to. A unit is a holder of its own,
//! and a seat's Stakes are one between them.
//!
//! **These are sizing figures.** They certify nothing, no gate and no alarm
//! reads them, and they are run by hand (`tests/air.rs`).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use pharmakos_sim::air::{
    Aerial, Floor, Grid, Loudness, Patch, Rose, Shape, Sound, Square, Strength,
};
use pharmakos_sim::pathing::surface::Surface;
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::sight::SensorKind;
use pharmakos_sim::sight::line::End;
use pharmakos_sim::tables::{BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitKind};
use pharmakos_sim::voice::SHOUT;
use pharmakos_sim::world::{PHASE_ORDER, Phase, World, WorldConfig};

use crate::error::Error;
use crate::g3::layout::Quarters;
use crate::g3::segment::{GateLoad, open_gate};
use crate::g3::stream::CRATERS_PER_SECOND;
use crate::hosted;
use crate::p3::{Draws, Graph};
use crate::quick::committed_rules;
use crate::stats::micros;
use crate::voices::{Way, counted};

/// How far a gun is heard faintly, in voxels: clear to 48 and plain to 24.
// PLACEHOLDER: a gun's loudness, 96 voxels to its faint ring — owner, at S4's stage demo
pub(crate) const GUN_REACH: u16 = 96;

/// The ticks a round of listening takes: a quarter of a second went over the
/// lane's bar at the ceiling, so it is half of one.
pub const ROUND_TICKS: usize = 10;

/// The rounds each load is timed at: the plan's first, and [`ROUND_TICKS`].
pub const ROUNDS: [usize; 2] = [5, ROUND_TICKS];

/// The most Stakes that may stand at once in a match of two or three seats: a
/// core for each, and the shares of `pharmakos_sim::world`'s
/// `BEACON_TABLE_ROOM`.
pub const STAKES: usize = 42;
/// The most units, in a match of three: `UNIT_TABLE_ROOM`, and what each seat
/// has beside its share of it. `tests/air.rs` holds this and [`SHOTS`] to
/// ordinary matches' own limits.
pub const UNITS: usize = 312;

/// The most shots one tick fires ([`World::shot_room`]).
pub const SHOTS: usize = 594;

/// The Masts one key press asks about: the most that stand at once.
pub const PRESSED: usize = 120;

/// The Masts P7 asks about.
pub const MASTS: usize = 200;

/// The ceiling's two seats, and P7's.
const SEATS: usize = 2;

/// A gun's eye over the ground it stands on, a Stake's among them.
pub(crate) const GUN_EYE: i32 = 3;

/// A unit's.
pub(crate) const UNIT_EYE: i32 = 1;

/// How many times each tick is timed, the fastest kept.
const RUNS: usize = 5;

/// The salts of this module's draws.
const CEILING_DRAWS: u64 = 0x4149_5201;
const MAST_DRAWS: u64 = 0x4149_5202;

/// One listener.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ear {
    pub(crate) at: End,
    /// Whose heard rows it fills.
    pub(crate) holder: usize,
}

/// One sound: a square's guns, or one gun.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Fire {
    pub(crate) from: End,
    square: Square,
}

/// What a set of ears was asked, and what they heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counts {
    /// Ears times sounds.
    pub pairs: u64,
    /// Lines asked of the ground.
    pub lines: u64,
    /// The columns read along them.
    pub columns: u64,
    /// Pairs in which the sound was heard, by strength, faint first.
    pub heard: [u64; 3],
    /// The squares those patches held between them, by strength.
    pub squares: [u64; 3],
    /// The rows of the holders once crossed: one a holder and sounding square.
    pub rows: u64,
    /// Of them, those crossed to at most two squares.
    pub tight: u64,
}

/// One load, counted and timed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listened {
    /// What it is of.
    pub what: String,
    /// The ears.
    pub ears: usize,
    /// The sounds.
    pub sounds: usize,
    /// The counts.
    pub counts: Counts,
    /// Every ear on one tick, in nanoseconds, fastest of [`RUNS`].
    pub together_ns: u128,
    /// The dearest tick of each of [`ROUNDS`], each fastest of [`RUNS`].
    pub dearest_ns: [u128; 2],
}

/// The heard rows of every holder in one round, a patch a square and which
/// squares are filled.
pub(crate) struct Rows {
    patches: Vec<Patch>,
    filled: Vec<Patch>,
}

const SQUARES: usize = 256;

impl Rows {
    pub(crate) fn new(holders: usize) -> Result<Rows, Error> {
        let rows = holders
            .checked_mul(SQUARES)
            .ok_or(Error::Overflow("the heard rows"))?;
        Ok(Rows {
            patches: vec![Patch::EMPTY; rows],
            filled: vec![Patch::EMPTY; holders],
        })
    }

    fn clear(&mut self) {
        self.filled.fill(Patch::EMPTY);
    }

    /// Cross `patch` into `holder`'s row for `square`.
    pub(crate) fn cross(&mut self, holder: usize, square: Square, patch: Patch) {
        let at = holder * SQUARES + usize::from(square.raw());
        if let (Some(filled), Some(row)) = (self.filled.get_mut(holder), self.patches.get_mut(at)) {
            *row = if filled.holds(square) {
                row.crossed(patch)
            } else {
                patch
            };
            *filled = filled.joined(Patch::only(square));
        }
    }

    /// Close the round: how many rows the holders have, and how many of them
    /// hold at most two squares. An empty row is a fault of the sum.
    fn close(&self) -> Result<(u64, u64), Error> {
        let (mut rows, mut tight) = (0, 0);
        for (filled, patches) in self.filled.iter().zip(self.patches.chunks(SQUARES)) {
            for (word, patches) in filled.words().into_iter().zip(patches.chunks(64)) {
                let mut left = word;
                while left != 0 {
                    let at = usize::try_from(left.trailing_zeros())
                        .map_err(|_| Error::Overflow("a square"))?;
                    left &= left - 1;
                    let held = patches.get(at).ok_or(Error::Overflow("a square"))?.count();
                    if held == 0 {
                        return Err(Error::Drift(
                            "two hearings of one sound crossed to nothing".to_owned(),
                        ));
                    }
                    rows += 1;
                    tight += u64::from(held <= 2);
                }
            }
        }
        Ok((rows, tight))
    }
}

/// Listen with `ears` for every one of `fires`, handing each hearing to `each`.
pub(crate) fn listen(
    ground: &impl Fn(i32, i32) -> i32,
    grid: Grid,
    ears: impl Iterator<Item = Ear>,
    fires: &[Fire],
    mut each: impl FnMut(Ear, Square, Option<(Strength, Patch)>, &Sound),
) -> Result<(), Error> {
    let gun = Loudness::reaching(GUN_REACH);
    let one = Aerial::SET.gain(0, 0);
    let reach = gun.reach_squared(one, one);
    for ear in ears {
        let rose = Rose::of(grid, ear.at.x, ear.at.y, Some(reach))
            .ok_or_else(|| Error::Layout("an ear off the map".to_owned()))?;
        for fire in fires {
            let sound = Sound::new(
                gun,
                (fire.from, Aerial::SET),
                (ear.at, Aerial::SET),
                Floor::QUIET,
            );
            let heard = sound
                .heard(ground)
                .map(|strength| (strength, rose.patch(fire.square, strength)));
            each(ear, fire.square, heard, &sound);
        }
    }
    Ok(())
}

/// The nanoseconds of `work`, fastest of [`RUNS`].
fn fastest(mut work: impl FnMut() -> Result<(), Error>) -> Result<u128, Error> {
    let mut best = u128::MAX;
    for _ in 0..RUNS {
        let started = Instant::now();
        work()?;
        best = best.min(started.elapsed().as_nanos());
    }
    Ok(best)
}

/// Count a load, over `ground`.
fn count(
    ground: &impl Fn(i32, i32) -> i32,
    grid: Grid,
    ears: &[Ear],
    fires: &[Fire],
    rows: &mut Rows,
) -> Result<Counts, Error> {
    let read = Cell::new(0_u64);
    let counted = |x: i32, y: i32| {
        read.set(read.get() + 1);
        ground(x, y)
    };
    let mut counts = Counts::default();
    rows.clear();
    listen(
        &counted,
        grid,
        ears.iter().copied(),
        fires,
        |ear, square, heard, sound| {
            counts.pairs += 1;
            counts.lines += u64::from(sound.asks_for_a_line());
            if let Some((strength, patch)) = heard {
                let at = match strength {
                    Strength::Faint => 0,
                    Strength::Clear => 1,
                    Strength::Plain => 2,
                };
                if let (Some(times), Some(squares)) =
                    (counts.heard.get_mut(at), counts.squares.get_mut(at))
                {
                    *times += 1;
                    *squares += u64::from(patch.count());
                }
                rows.cross(ear.holder, square, patch);
            }
        },
    )?;
    counts.columns = read.get();
    (counts.rows, counts.tight) = rows.close()?;
    Ok(counts)
}

/// The dearest tick of a round of `ticks`, a holder's ears taking turns by
/// their place among its own.
fn dearest(
    ground: &impl Fn(i32, i32) -> i32,
    grid: Grid,
    ears: &[Ear],
    fires: &[Fire],
    rows: &mut Rows,
    ticks: usize,
) -> Result<u128, Error> {
    let mut placed: BTreeMap<usize, usize> = BTreeMap::new();
    let mut turns: Vec<Vec<Ear>> = vec![Vec::new(); ticks];
    for ear in ears {
        let place = placed.entry(ear.holder).or_insert(ear.holder);
        if let Some(turn) = turns.get_mut(place.rem_euclid(ticks)) {
            turn.push(*ear);
        }
        *place += 1;
    }
    let mut dearest: u128 = 0;
    rows.clear();
    for (tick, turn) in turns.iter().enumerate() {
        let ns = fastest(|| {
            listen(
                ground,
                grid,
                turn.iter().copied(),
                fires,
                |ear, square, heard, _| {
                    if let Some((_, patch)) = heard {
                        rows.cross(ear.holder, square, patch);
                    }
                },
            )?;
            if tick + 1 == ticks {
                std::hint::black_box(rows.close()?);
            }
            Ok(())
        })?;
        dearest = dearest.max(ns);
    }
    Ok(dearest)
}

/// Count and time a load, over `ground`.
fn measure(
    what: String,
    ground: &impl Fn(i32, i32) -> i32,
    grid: Grid,
    ears: &[Ear],
    fires: &[Fire],
) -> Result<Listened, Error> {
    let holders = ears.iter().map(|ear| ear.holder + 1).max();
    let Some(holders) = holders.filter(|_| !fires.is_empty()) else {
        return Err(Error::Empty(format!(
            "{what}: nobody to hear, or nothing heard"
        )));
    };
    let mut rows = Rows::new(holders)?;
    let counts = count(ground, grid, ears, fires, &mut rows)?;
    let together_ns = fastest(|| {
        rows.clear();
        listen(
            ground,
            grid,
            ears.iter().copied(),
            fires,
            |ear, square, heard, _| {
                if let Some((_, patch)) = heard {
                    rows.cross(ear.holder, square, patch);
                }
            },
        )?;
        std::hint::black_box(rows.close()?);
        Ok(())
    })?;
    let [first, second] = ROUNDS;
    let dearest_ns = [
        dearest(ground, grid, ears, fires, &mut rows, first)?,
        dearest(ground, grid, ears, fires, &mut rows, second)?,
    ];
    Ok(Listened {
        what,
        ears: ears.len(),
        sounds: fires.len(),
        counts,
        together_ns,
        dearest_ns,
    })
}

/// A line's end on the column `(x, y)`, `eye` voxels over the ground there.
pub(crate) fn standing(surface: &Surface, x: i32, y: i32, eye: i32) -> Result<End, Error> {
    let whole = |value: i32| i16::try_from(value).map_err(|_| Error::Overflow("a line's end"));
    let node = surface
        .node_of(x, y)
        .ok_or_else(|| Error::Layout(format!("({x}, {y}) is off the map")))?;
    Ok(End {
        x: whole(x)?,
        y: whole(y)?,
        height: whole(surface.standing_z(node) + eye)?,
    })
}

pub(crate) fn grid_of(surface: &Surface) -> Result<Grid, Error> {
    let [size_x, size_y, _] = surface.size();
    Grid::of(size_x, size_y).map_err(|error| Error::Layout(error.to_string()))
}

/// What `square`'s guns sound like: from its middle column.
pub(crate) fn fire_in(surface: &Surface, grid: Grid, square: Square) -> Result<Fire, Error> {
    let (x, y) = grid.middle(square);
    Ok(Fire {
        from: standing(surface, x, y, GUN_EYE)?,
        square,
    })
}

/// Every Stake and unit of `world`, a seat's Stakes one holder.
fn ears_of(world: &World) -> Result<Vec<Ear>, Error> {
    let mut ears = Vec::new();
    let mut units =
        usize::try_from(crate::g3::layout::GATE_SEATS).map_err(|_| Error::Overflow("the seats"))?;
    for sensor in world.sight().sensors() {
        let holder = match sensor.kind {
            SensorKind::Sphere => usize::from(sensor.seat.raw()),
            SensorKind::Unit(_) => {
                units += 1;
                units - 1
            }
            SensorKind::Structure(_) => continue,
        };
        let [x, y, z] = sensor
            .centre
            .map(pharmakos_sim::math::fixed::Fx::floor_voxels);
        let whole =
            |value: i32| i16::try_from(value).map_err(|_| Error::Overflow("an ear's place"));
        ears.push(Ear {
            at: End {
                x: whole(x)?,
                y: whole(y)?,
                height: whole(z + i32::from(sensor.eye.voxels()))?,
            },
            holder,
        });
    }
    Ok(ears)
}

/// The gate's segment of `segment_ms` on `seed`: the round that asks for the
/// most lines, and the lines of every round together.
///
/// # Errors
///
/// When the gate's match cannot be opened or stepped, or no gun fired in it.
pub fn gate_load(root: &Path, seed: u64, segment_ms: i32) -> Result<(Listened, u64), Error> {
    let gate = open_gate(
        root,
        seed,
        segment_ms,
        CRATERS_PER_SECOND,
        Quarters::FULL,
        GateLoad::RAIDS_SENTRIES_ALGS,
    )?;
    let mut surface = gate.surface;
    let mut stream = gate.stream;
    let mut played: u64 = 0;
    let mut firing: BTreeSet<Square> = BTreeSet::new();
    let mut shots: u64 = 0;
    let mut all: u64 = 0;
    let mut most: Option<(u64, Listened)> = None;
    loop {
        {
            let host = surface
                .host_mut()
                .map_err(|error| Error::gateway("filing the crater stream", &error))?;
            stream.file(host, played)?;
        }
        let report = surface
            .step()
            .map_err(|error| Error::gateway("stepping a tick", &error))?;
        let Some(report) = report else { break };
        played += 1;
        let world = hosted::world(&surface)?;
        let ground = world.surface();
        let grid = grid_of(ground)?;
        for shot in world.shots() {
            let [x, y, _] = shot.at.map(pharmakos_sim::math::fixed::Fx::floor_voxels);
            let [x, y] = [i16::try_from(x), i16::try_from(y)];
            let off = |_| Error::Overflow("a shot's place");
            let square = grid
                .square_at(x.map_err(off)?, y.map_err(off)?)
                .ok_or_else(|| Error::Layout("a shot off the map".to_owned()))?;
            firing.insert(square);
            shots += 1;
        }
        if usize::try_from(played).is_ok_and(|tick| tick.is_multiple_of(ROUND_TICKS)) {
            let fires = firing
                .iter()
                .map(|square| fire_in(ground, grid, *square))
                .collect::<Result<Vec<Fire>, Error>>()?;
            let ears = ears_of(world)?;
            if !fires.is_empty() && !ears.is_empty() {
                let stands = |x: i32, y: i32| ground.surface_at(x, y);
                let mut lines = 0;
                listen(
                    &stands,
                    grid,
                    ears.iter().copied(),
                    &fires,
                    |_, _, _, sound| {
                        lines += u64::from(sound.asks_for_a_line());
                    },
                )?;
                all += lines;
                if most.as_ref().is_none_or(|(before, _)| lines > *before) {
                    let what = format!(
                        "the gate's load, the round closing on tick {played}, {shots} shots in it"
                    );
                    most = Some((lines, measure(what, &stands, grid, &ears, &fires)?));
                }
            }
            firing.clear();
            shots = 0;
        }
        if report.segment_ended {
            break;
        }
    }
    let (_, listened) =
        most.ok_or_else(|| Error::Empty("no gun fired in the segment".to_owned()))?;
    Ok((listened, all))
}

/// The ticks [`whole_ticks`] plays: eight rounds, inside a pair's life.
const WHOLE_TICKS: usize = 80;

/// How often each tick is heard again: more than [`RUNS`], for a tick is over so soon
/// that one interruption covers five.
const WHOLE_RUNS: usize = 25;

/// Where the units of [`whole_ticks`] stand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fought {
    /// All in pairs over the map, firing, with a core a seat standing.
    InTheField,
    /// A third so, and the rest at [`STAKES`] Stakes that are cabled to nothing.
    AtStakes,
}

/// What hearing costs the ticks of a match ([`whole_ticks`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Whole {
    /// Where the units stood.
    pub fought: Fought,
    /// The units fielded.
    pub units: usize,
    /// The Stakes standing.
    pub stakes: usize,
    /// The shots fired over the ticks.
    pub shots: usize,
    /// The most squares on the noise board as a tick closed.
    pub squares: usize,
    /// The hearings that made way for want of room.
    pub made_way: u64,
    /// The dearest tick's hearing, each tick the fastest of [`WHOLE_RUNS`], in
    /// nanoseconds.
    pub dearest_ns: u128,
    /// Every tick's, together.
    pub all_ns: u128,
    /// The dearest tick's hashing of what was heard, likewise.
    pub hash_ns: u128,
}

/// A match with every seat's whole share of units, as `fought` has them, on `seed`:
/// everything the combat phase does to hear the tick's shots, timed again from the
/// tables as they stood before it ([`World::hear_again`]), and what the tick's hash
/// spends on them. The reports and hand-offs are in neither.
///
/// # Errors
///
/// When the match cannot be built or stepped, or hearing again ends otherwise.
pub fn whole_ticks(root: &Path, seed: u64, fought: Fought) -> Result<Whole, Error> {
    let (mut runner, units, stakes) = a_map_of_guns(root, seed, fought)?;
    let world = runner.world_mut();
    let mut whole = Whole {
        fought,
        units,
        stakes,
        shots: 0,
        squares: 0,
        made_way: 0,
        dearest_ns: 0,
        all_ns: 0,
        hash_ns: 0,
    };
    let stepping =
        |error: pharmakos_sim::world::TickError| refused("stepping a map of guns", &error);
    let mut enc = pharmakos_sim::encoding::Enc::with_capacity(1 << 20);
    for _ in 0..WHOLE_TICKS {
        world.begin_tick().map_err(stepping)?;
        for phase in PHASE_ORDER {
            if phase == Phase::Combat {
                let before = world.ears().clone();
                world.run_phase(phase).map_err(stepping)?;
                let after = world.ears().clone();
                let mut best = u128::MAX;
                for _ in 0..WHOLE_RUNS {
                    let before = before.clone();
                    let started = Instant::now();
                    let heard = world.hear_again(before);
                    best = best.min(started.elapsed().as_nanos());
                    heard.map_err(stepping)?;
                    if *world.ears() != after {
                        return Err(Error::Drift("hearing again heard otherwise".to_owned()));
                    }
                }
                whole.dearest_ns = whole.dearest_ns.max(best);
                whole.all_ns += best;
            } else if phase != Phase::Hash {
                world.run_phase(phase).map_err(stepping)?;
            }
        }
        whole.shots += world.shots().len();
        world.end_tick(&mut enc).map_err(stepping)?;
        world.clear_events();
        whole.squares = whole.squares.max(world.ears().board().len());
        whole.hash_ns = whole.hash_ns.max(fastest(|| {
            enc.clear();
            world.ears().encode(&mut enc);
            Ok(())
        })?);
    }
    whole.made_way = world.ears_dropped();
    Ok(whole)
}

/// A refusal of the sim's, met while `during`.
fn refused(during: &'static str, error: &impl std::fmt::Display) -> Error {
    Error::Sim {
        during,
        reason: error.to_string(),
    }
}

/// The match of [`whole_ticks`], in its Push, with how many units it fields and how
/// many Stakes stand.
fn a_map_of_guns(root: &Path, seed: u64, fought: Fought) -> Result<(Runner, usize, usize), Error> {
    let mut rules = committed_rules(root)?.message().clone();
    // Cores that power their seat's whole share of units.
    let power = rules
        .power
        .as_mut()
        .ok_or_else(|| Error::Rules("no power block".to_owned()))?;
    power.core_surplus_kw = 1_000;
    power.map_ceiling_kw = 10_000;
    let mut world = World::new(&WorldConfig {
        match_seed: seed,
        seats: 3,
        rules: RulesTable::from_message(&rules).map_err(|error| Error::Rules(error.to_string()))?,
        match_settings: MatchSettings {
            segment_lengths_ms: vec![480_000],
            round_limit: 1,
            first_round: None,
        },
    })
    .map_err(|error| refused("building a map of guns", &error))?;
    let at_will = Common {
        roe: 3,
        retreat_hp_pct: 0,
    };
    let mut homes = Vec::new();
    for seat in [0, 1, 2].map(SeatId::new) {
        let core = world
            .beacons()
            .row_of_ordinal(seat, 0)
            .and_then(|row| world.beacons().ids().get(row).copied())
            .map(BeaconId::new)
            .ok_or_else(|| Error::Layout("a seat with no core".to_owned()))?;
        world.set_common(core, at_will);
        homes.push((seat, core));
    }
    let mut posts = Vec::new();
    if fought == Fought::AtStakes {
        let spots = (36..384)
            .step_by(52)
            .flat_map(|y| (36..384).step_by(52).map(move |x| (x, y)));
        for ((x, y), (seat, _)) in spots.zip(homes.iter().cycle()).take(STAKES - homes.len()) {
            let at = world.standing_point([x, y, 0]);
            let post = world
                .place_beacon_directly(*seat, at, MandateKind::Survey, PRIORITY_NORMAL)
                .ok_or_else(|| Error::Layout("a Stake that cannot stand".to_owned()))?;
            world.set_common(post, at_will);
            posts.push((*seat, post, [x, y]));
        }
    }
    let mut runner =
        Runner::new(world).map_err(|error| refused("opening a map of guns", &error))?;
    runner
        .begin_push()
        .map_err(|error| refused("opening the Push of a map of guns", &error))?;
    // Two of the three seats to a knot, by turns, and as many knots as that makes.
    let knots = (12..384)
        .step_by(24)
        .flat_map(|y| (12..384).step_by(24).map(move |x| (x, y)));
    let pairs = homes.iter().zip(homes.iter().cycle().skip(1)).cycle();
    let mut units = 0;
    let knotted = match fought {
        Fought::InTheField => usize::MAX,
        Fought::AtStakes => 50,
    };
    for ((x, y), (one, other)) in knots.zip(pairs).take(knotted) {
        for ((seat, home), beside) in [one, other].into_iter().zip(0_i32..) {
            let at = runner.world().standing_point([x + beside, y, 0]);
            let unit = runner
                .world_mut()
                .field_unit(*seat, *home, UnitKind::Raider, at);
            units += usize::from(unit.is_some());
        }
    }
    // Six round each Stake, where they stand at it.
    let round = [[2, 0], [0, 2], [-2, 0], [0, -2], [2, 2], [-2, -2]];
    for (seat, post, [x, y]) in &posts {
        for [right, down] in round {
            let at = runner.world().standing_point([x + right, y + down, 0]);
            let unit = runner
                .world_mut()
                .field_unit(*seat, *post, UnitKind::Raider, at);
            units += usize::from(unit.is_some());
        }
    }
    Ok((runner, units, homes.len() + posts.len()))
}

/// The ears of the ceiling: [`STAKES`] and [`UNITS`] on the middle half of the
/// map each way, so that a gun's whole reach round each is on it.
pub(crate) fn most_ears(surface: &Surface, seed: u64) -> Result<Vec<Ear>, Error> {
    let [size_x, size_y, _] = surface.size();
    let mut draws = Draws::new(seed, CEILING_DRAWS);
    let mut middle = |size: i32| Ok::<i32, Error>((size >> 2) + draws.below(size >> 1)?);
    (0..STAKES + UNITS)
        .map(|n| {
            let (eye, holder) = if n < STAKES {
                (GUN_EYE, n.rem_euclid(SEATS))
            } else {
                (UNIT_EYE, SEATS + n - STAKES)
            };
            let (x, y) = (middle(size_x)?, middle(size_y)?);
            Ok(Ear {
                at: standing(surface, x, y, eye)?,
                holder,
            })
        })
        .collect()
}

/// The most ears there may be, and a gun firing in every square: on `seed`'s
/// ground, and with every line walked to its end and its height worked out over
/// every column, which no ground makes of every line.
///
/// # Errors
///
/// When the map cannot be generated or cut into squares.
pub fn ceiling(root: &Path, seed: u64) -> Result<[Listened; 2], Error> {
    let graph = graph(root, seed)?;
    let surface = graph.surface();
    let grid = grid_of(surface)?;
    let ears = most_ears(surface, seed)?;
    let fires = Square::all()
        .map(|square| fire_in(surface, grid, square))
        .collect::<Result<Vec<Fire>, Error>>()?;
    let stands = |x: i32, y: i32| surface.surface_at(x, y);
    // From a sound at 0 to an ear so high that the line clears a height of 1
    // over the first column it enters: ground between its two ends, so the walk
    // may take neither of its short answers.
    let raised: Vec<Ear> = ears
        .iter()
        .map(|ear| Ear {
            at: End {
                height: 30_000,
                ..ear.at
            },
            ..*ear
        })
        .collect();
    let sunk: Vec<Fire> = fires
        .iter()
        .map(|fire| Fire {
            from: End {
                height: 0,
                ..fire.from
            },
            ..*fire
        })
        .collect();
    let open = |x: i32, y: i32| {
        std::hint::black_box(stands(x, y));
        1
    };
    Ok([
        measure(
            "the ceiling, on the ground".to_owned(),
            &stands,
            grid,
            &ears,
            &fires,
        )?,
        measure(
            "the ceiling, every line in full".to_owned(),
            &open,
            grid,
            &raised,
            &sunk,
        )?,
    ])
}

/// The most ears there may be, and one sound for each of the most shots a tick
/// fires: why shots are gathered.
///
/// # Errors
///
/// As [`ceiling`].
pub fn ungathered(root: &Path, seed: u64) -> Result<Listened, Error> {
    let graph = graph(root, seed)?;
    let surface = graph.surface();
    let grid = grid_of(surface)?;
    let ears = most_ears(surface, seed)?;
    let squares: Vec<Square> = Square::all().collect();
    let fires = squares
        .iter()
        .cycle()
        .take(SHOTS)
        .map(|square| fire_in(surface, grid, *square))
        .collect::<Result<Vec<Fire>, Error>>()?;
    let stands = |x: i32, y: i32| surface.surface_at(x, y);
    measure("without gathering".to_owned(), &stands, grid, &ears, &fires)
}

pub(crate) fn graph(root: &Path, seed: u64) -> Result<Graph, Error> {
    let rules = crate::quick::committed_rules(root)?;
    let seats = u32::try_from(SEATS).map_err(|_| Error::Overflow("the seats"))?;
    Graph::generate(seed, seats, &rules)
}

/// How high a Radio Mast hears from, over the ground it stands on: its rules row's.
pub(crate) fn mast_eye(root: &Path) -> Result<i32, Error> {
    committed_rules(root)?
        .structure(StructureKind::RadioMast)
        .map(|row| i32::from(row.heights.eye.voxels()))
        .ok_or_else(|| Error::Rules("no Radio Mast's row".to_owned()))
}

/// P7 on one map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Coverage {
    /// The map seed.
    pub seed: u64,
    /// Masts times Stakes.
    pub pairs: u64,
    /// Pairs in which the Mast hears the Stake's shout clearly.
    pub covered: u64,
    /// Lines asked.
    pub lines: u64,
    /// Columns and blocks read along them.
    pub columns: u64,
    /// Every pair, in nanoseconds, fastest of [`RUNS`].
    pub whole_ns: u128,
    /// The lines the dearest one Mast asks when it is raised.
    pub one_lines: u64,
    /// The dearest one Mast raised. One lost clears its own word, and asks no
    /// line at all.
    pub one_ns: u128,
    /// The lines the dearest one key press asks: one Stake against [`PRESSED`]
    /// Masts, none left out though one has answered.
    pub press_lines: u64,
    /// That key press.
    pub press_ns: u128,
}

/// The Stakes `mast` covers, a bit each, asking a line only where it decides.
fn covers(
    clear: &impl Fn(End, End) -> bool,
    mast: End,
    stakes: &[End],
    mut asked: impl FnMut(),
) -> u64 {
    let ear = Aerial::Mast(Shape::Round);
    let clearly = Some(Strength::Clear);
    let mut covered = 0;
    for (n, stake) in stakes.iter().enumerate() {
        let sound = Sound::new(SHOUT, (*stake, Aerial::SET), (mast, ear), Floor::QUIET);
        let hears = if sound.strength(false) < clearly {
            false
        } else if sound.strength(true) >= clearly {
            true
        } else {
            asked();
            // Heard clearly over open ground, and not behind some.
            clear(*stake, mast)
        };
        covered |= u64::from(hears) << n;
    }
    covered
}

/// P7's figures on `seed`'s ground.
///
/// # Errors
///
/// When the map cannot be generated, or nothing on it covers anything.
pub fn coverage(root: &Path, seed: u64) -> Result<Coverage, Error> {
    let graph = graph(root, seed)?;
    let surface = graph.surface();
    let mut draws = Draws::new(seed, MAST_DRAWS);
    let (points, _) = graph.points(&mut draws, MASTS + STAKES)?;
    let mast_eye = mast_eye(root)?;
    let ends = points
        .into_iter()
        .enumerate()
        .map(|(n, node)| {
            let (x, y) = surface.coord_of(node);
            let eye = if n < MASTS { mast_eye } else { GUN_EYE };
            standing(surface, x, y, eye)
        })
        .collect::<Result<Vec<End>, Error>>()?;
    let (masts, stakes) = ends
        .split_at_checked(MASTS)
        .ok_or_else(|| Error::Empty("fewer points than Masts".to_owned()))?;
    let read = Cell::new(0_u64);
    let counted = |from: End, to: End| counted(surface, Way::Together, &read, from, to);
    let stands = |from: End, to: End| surface.clear(from, to);
    let (mut lines, mut covered) = (0_u64, 0_u64);
    let mut dearest: Option<(u64, End)> = None;
    for mast in masts {
        let mut own = 0;
        covered += u64::from(covers(&counted, *mast, stakes, || own += 1).count_ones());
        lines += own;
        if dearest.is_none_or(|(most, _)| own > most) {
            dearest = Some((own, *mast));
        }
    }
    let Some((one_lines, one)) = dearest.filter(|_| covered > 0) else {
        return Err(Error::Empty("no Mast covers a Stake".to_owned()));
    };
    let whole_ns = fastest(|| {
        for mast in masts {
            std::hint::black_box(covers(&stands, *mast, stakes, || {}));
        }
        Ok(())
    })?;
    let one_ns = fastest(|| {
        std::hint::black_box(covers(&stands, one, stakes, || {}));
        Ok(())
    })?;
    let mut pressed: Option<(u64, End)> = None;
    for stake in stakes {
        let mut own = 0;
        for mast in masts.iter().take(PRESSED) {
            covers(&stands, *mast, std::slice::from_ref(stake), || own += 1);
        }
        if pressed.is_none_or(|(most, _)| own > most) {
            pressed = Some((own, *stake));
        }
    }
    let (press_lines, stake) = pressed.ok_or_else(|| Error::Empty("no Stake to key".to_owned()))?;
    let press_ns = fastest(|| {
        for mast in masts.iter().take(PRESSED) {
            std::hint::black_box(covers(&stands, *mast, &[stake], || {}));
        }
        Ok(())
    })?;
    let pairs = u64::try_from(MASTS * STAKES).map_err(|_| Error::Overflow("the pairs"))?;
    Ok(Coverage {
        seed,
        pairs,
        covered,
        lines,
        columns: read.get(),
        whole_ns,
        one_lines,
        one_ns,
        press_lines,
        press_ns,
    })
}

/// What hearing cost, in a line.
#[must_use]
pub fn whole_line(of: &Whole) -> String {
    format!(
        "{:?}, {} units and {} Stakes, {} shots over {WHOLE_TICKS} ticks, at most {} squares \
         firing, {} hearings made way: hearing takes {} of the dearest tick and {} of all of \
         them, and its hash {}",
        of.fought,
        of.units,
        of.stakes,
        of.shots,
        of.squares,
        of.made_way,
        micros(of.dearest_ns),
        micros(of.all_ns),
        micros(of.hash_ns),
    )
}

/// One load in words.
#[must_use]
pub fn listened_line(load: &Listened) -> String {
    let Counts {
        pairs,
        lines,
        columns,
        heard,
        squares,
        rows,
        tight,
    } = load.counts;
    let ([short, long], [short_ns, long_ns]) = (ROUNDS, load.dearest_ns.map(micros));
    let mean = |n: usize| {
        let (squares, heard) = (squares.get(n).copied(), heard.get(n).copied());
        let tenths = squares
            .zip(heard)
            .and_then(|(squares, heard)| (squares * 10).checked_div(heard));
        match tenths {
            Some(tenths) => format!("{}.{}", tenths.div_euclid(10), tenths.rem_euclid(10)),
            None => "none".to_owned(),
        }
    };
    format!(
        "{}: {} ears, {} sounds, {pairs} pairs, {lines} lines of {columns} columns; heard {heard:?} \
         faint, clear and plain, patches of {}, {} and {} squares on average; {rows} rows once \
         crossed, {tight} of at most two squares; all on one tick {}, the dearest tick of a round of {short} {short_ns}, of {long} {long_ns}",
        load.what,
        load.ears,
        load.sounds,
        mean(0),
        mean(1),
        mean(2),
        micros(load.together_ns),
    )
}

/// One map's P7 in words.
#[must_use]
pub fn coverage_line(of: &Coverage) -> String {
    format!(
        "P7 on {:#018x}: {MASTS} Masts and {STAKES} Stakes, {} pairs, {} covered, {} lines of {} \
         columns: whole {}; the dearest one raised, {} lines, {}; one key press against {PRESSED} Masts, {} lines, {}",
        of.seed,
        of.pairs,
        of.covered,
        of.lines,
        of.columns,
        micros(of.whole_ns),
        of.one_lines,
        micros(of.one_ns),
        of.press_lines,
        micros(of.press_ns),
    )
}
