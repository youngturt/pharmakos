// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What M8's voices will cost a tick, measured before a set can speak
//! (`docs/design/m8-plan-voices.md`, section 2.1, lane `voice0`).
//!
//! One tick's work is played over and timed in its parts ([`Part`]), each of the ten
//! turns of a round, the fastest of [`RUNS`] kept for each, and the dearest turn is the
//! figure. Every seat makes a call on every tick, so a round holds [`CALLS`], and gives
//! a tag's murmur on every tick too. Before it, untimed, the same tick's ears hear the
//! ceiling of guns ([`crate::air::ceiling`]), so a voice finds the processor's caches as
//! a real tick would leave them; the guns' own time is printed beside.
//!
//! # What is real and what is a mock
//!
//! The sum, the lines, the roses, the loudness of a call, the order of the sets and
//! the looks a report brings are the sim's own code. The tables of voices do not exist
//! yet: [`Rooms`] is laid out, written and hashed as `pharmakos_sim::ears`'
//! `HeardBlocks` is, whose methods no crate outside can call, and a row is a little
//! larger than that table's.
//!
//! # The two placings
//!
//! * [`Placed::Far`]: every speaker in one corner of the map, and every listener as far
//!   from it as it still hears them, where a line crosses the most columns. No two
//!   machines that stay put share a holder on a tick, so nobody's row is only crossed.
//! * [`Placed::Spread`]: all of them anywhere on the map, and each Mast by its Stake.
//!
//! Either is asked on the ground there is, where a hill ends a line early, and
//! [`Lines::InFull`], where none ends before its listener and none is short of working
//! out the line's height over every column. A match holds the parts' worst cases one at
//! a time at most, so [`Placed::Far`] in full is over anything a match can ask.
//!
//! **These are sizing figures.** They certify nothing, no gate and no alarm reads them,
//! and they are run by hand (`tests/air.rs`).

use std::cell::Cell;
use std::path::Path;
use std::time::Instant;

use pharmakos_sim::air::{
    Aerial, Aim, Floor, Gain, Grid, Loudness, Patch, Rose, Shape, Sound, Square, Strength,
};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::pathing::surface::Surface;
use pharmakos_sim::picture::{Blocks, Look, Word};
use pharmakos_sim::sight::line::End;
use pharmakos_sim::voice::{Call, MURMUR, SHOUT, Waiting};

use crate::air::{
    Ear, Fire, GUN_EYE, PRESSED, ROUND_TICKS, Rows, STAKES, UNIT_EYE, UNITS, fire_in, graph,
    grid_of, listen, mast_eye, most_ears, standing,
};
use crate::error::Error;
use crate::p3::Draws;
use crate::stats::micros;

/// The seats of the ceiling, each of which makes one call and gives one murmur a tick.
const SEATS: usize = 3;

/// The Masts: every standing structure is one.
pub const MASTS: usize = PRESSED;

/// The calls a listener hears in one turn, and the murmurs: one a seat on each tick of
/// a round.
pub const CALLS: usize = SEATS * ROUND_TICKS;

/// The enemy Masts a seat knows of, for the air page.
const ENEMY_MASTS: usize = MASTS - MASTS.div_euclid(SEATS);

/// The items of one report.
const ITEMS: usize = 5;

/// How far apart two Masts by one Stake may stand from it: its sphere.
const SPHERE: i32 = 24;

/// How often each turn is timed, the fastest kept.
const RUNS: usize = 25;

/// The salt of this module's draws.
const VOICE_DRAWS: u64 = 0x564f_4943;

/// Every aim. Which way each points is asked of it, never read from its name.
const AIMS: [Aim; 8] = [
    Aim::East,
    Aim::SouthEast,
    Aim::South,
    Aim::SouthWest,
    Aim::West,
    Aim::NorthWest,
    Aim::North,
    Aim::NorthEast,
];

/// One part of a tick's work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// Each seat's next set is found, its call made for its nearest Mast, and the enemy
    /// Masts that hear it counted for the air page.
    Saying,
    /// The turn's listeners hear the round's calls, and write a row for each.
    Calls,
    /// The turn's Masts, and Stakes with a Sensor Spire, hear the round's murmurs, and
    /// write theirs.
    Murmurs,
    /// Each seat tries one place to speak from unheard.
    Cover,
    /// Every row there is room for is written to the hash.
    Hash,
    /// The turn's listeners take in the reports of their own side. **Not in the plan's
    /// table.**
    Reports,
    /// Each seat is told of every voice that is newly placed. **Not in the plan's
    /// table.**
    Announcing,
}

/// The parts, in order.
pub const PARTS: [Part; 7] = [
    Part::Saying,
    Part::Calls,
    Part::Murmurs,
    Part::Cover,
    Part::Hash,
    Part::Reports,
    Part::Announcing,
];

/// How many of [`PARTS`] the plan's table lists, those first.
const IN_THE_TABLE: usize = 5;

/// Where everybody stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Placed {
    /// The speakers in one corner of the map, 0 to 3, and each listener as far off as it
    /// hears them.
    Far(u8),
    /// Anywhere.
    Spread,
}

/// How far each line is walked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lines {
    /// As far as the ground lets it.
    OnTheGround,
    /// To its end, always.
    InFull,
}

/// Who wears a dish.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dishes {
    /// Nobody.
    None,
    /// Every Mast, turned on the speakers.
    Masts,
    /// Every Mast and every Stake, those that call among them, turned on each other. The
    /// plan's table does not ask this of a caller or of a Stake that listens, and
    /// `voice3` lets a player do it.
    Everyone,
}

/// The cuts of the plan's section 2.1, each on or off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cuts {
    /// Each call keeps the squares it can be heard from at all.
    pub by_square: bool,
    /// One ear for a holder's Masts in one square with one aerial.
    pub one_ear: bool,
    /// A tag murmurs every other beat. The murmurs are said one a seat a tick, so a
    /// round in a run of them holds as many as before, and what this can do at best is
    /// spare a tick all of them: that is what is timed.
    pub fewer_murmurs: bool,
}

/// One load.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Load {
    /// Where they stand.
    pub placed: Placed,
    /// How far lines run.
    pub lines: Lines,
    /// The aerials.
    pub dishes: Dishes,
    /// The cuts.
    pub cuts: Cuts,
}

/// What a round of one load asked, all ten turns together.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Asked {
    /// Listeners times calls and murmurs, as many as were paired.
    pub pairs: u64,
    /// The columns read along every line of theirs.
    pub columns: u64,
    /// Rows written, new or crossed.
    pub rows: u64,
    /// Of them, those another row made way for.
    pub made_way: u64,
    /// The columns read for a turn's three places to speak from, none left out.
    pub cover_columns: u64,
}

/// What one load cost.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cost {
    /// The load.
    pub load: Load,
    /// The most listeners on one tick.
    pub listeners: usize,
    /// What a round asked.
    pub asked: Asked,
    /// The dearest turn's parts, in the order of [`PARTS`], in nanoseconds.
    pub parts_ns: [u128; 7],
    /// The mean over the ten turns of the parts the plan's table lists.
    pub mean_ns: u128,
    /// The guns' ceiling on that same tick.
    pub guns_ns: u128,
}

impl Cost {
    /// The dearest tick of what the plan's table lists, its hash included: what the
    /// plan's bar is held to.
    #[must_use]
    pub fn in_the_table_ns(&self) -> u128 {
        self.parts_ns.iter().take(IN_THE_TABLE).sum()
    }

    /// That tick with the parts the table leaves out.
    #[must_use]
    pub fn whole_ns(&self) -> u128 {
        self.parts_ns.iter().sum()
    }
}

/// Which of the three tables a holder writes to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Table {
    Unit,
    Group,
    Seat,
}

/// One holder's block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Holder {
    table: Table,
    block: usize,
}

/// One machine that listens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Listener {
    at: End,
    aerial: Aerial,
    square: Square,
    holder: Holder,
}

/// One voice on the board.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Voice {
    from: End,
    aerial: Aerial,
    loudness: Loudness,
    square: Square,
    /// The hidden number. Each is lower than every row's a room began with, so that
    /// writing it moves the whole room.
    number: u32,
    tick: u32,
    /// The squares it can be heard from at all: by a plain set, and by any aerial.
    reach: [Patch; 2],
}

/// A row of what was heard, as `pharmakos_sim::ears::Heard` with the fields `ears2` and
/// step B add.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Row {
    number: u32,
    source: Square,
    made_by: u8,
    sounds_like: u8,
    patch: Patch,
    looked: Patch,
    strength: Strength,
    first: u32,
    last: u32,
    told: u32,
    handed: bool,
    announced: bool,
    by_radio: bool,
}

type Rank = (u32, Patch, Strength, u32, u32, u32);

impl Row {
    fn rank(&self) -> Rank {
        (
            self.last,
            self.patch,
            self.strength,
            self.first,
            self.told,
            self.number,
        )
    }

    /// One of a room's rows before the tick, the `n`th of its room.
    fn old(n: u32) -> Row {
        let [low, ..] = n.to_le_bytes();
        let square = Square::from_raw(low);
        Row {
            number: OLD + n,
            source: square,
            made_by: 2,
            sounds_like: 2,
            patch: Patch::only(square),
            looked: Patch::EMPTY,
            strength: Strength::Faint,
            // The oldest is the first, so all but it move when it makes way.
            first: n,
            last: n,
            told: n,
            handed: false,
            announced: true,
            by_radio: false,
        }
    }
}

/// The lowest number of a row a room began with.
const OLD: u32 = 1_000;

/// The tick the timed one is.
const NOW: u32 = 9_000;

/// Blocks of rows, `room` each, sorted by number: written as `HeardBlocks` is, step for
/// step.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Rooms {
    room: usize,
    len: Vec<usize>,
    rows: Vec<Row>,
}

impl Rooms {
    /// Every room full.
    fn full(blocks: usize, room: u32) -> Result<Rooms, Error> {
        let whole = usize::try_from(room).map_err(|_| Error::Overflow("a room"))?;
        Ok(Rooms {
            room: whole,
            len: vec![whole; blocks],
            rows: (0..blocks).flat_map(|_| (0..room).map(Row::old)).collect(),
        })
    }

    fn rows(&self, block: usize) -> Result<&[Row], Error> {
        let len = *self.len.get(block).ok_or(NO_BLOCK)?;
        let start = block * self.room;
        self.rows.get(start..start + len).ok_or(NO_BLOCK)
    }

    fn rows_mut(&mut self, block: usize) -> Result<&mut [Row], Error> {
        let len = *self.len.get(block).ok_or(NO_BLOCK)?;
        let start = block * self.room;
        self.rows.get_mut(start..start + len).ok_or(NO_BLOCK)
    }

    /// Write `row`: into the row of its number where there is one, and otherwise beside
    /// the rest, the lowest by rank of a full block making way. Answers whether one did.
    fn write(&mut self, block: usize, row: Row) -> Result<bool, Error> {
        let rows = self.rows(block)?;
        let full = rows.len() >= self.room;
        if let Ok(at) = rows.binary_search_by_key(&row.number, |held| held.number) {
            let held = self.rows_mut(block)?.get_mut(at).ok_or(NO_BLOCK)?;
            held.patch = held.patch.crossed(row.patch);
            held.strength = held.strength.max(row.strength);
            held.first = held.first.min(row.first);
            held.last = held.last.max(row.last);
            held.told = held.told.min(row.told);
            return Ok(false);
        }
        if full {
            let lowest = rows
                .iter()
                .enumerate()
                .min_by_key(|(_, held)| held.rank())
                .map(|(at, held)| (at, held.rank()));
            match lowest {
                Some((at, rank)) if rank < row.rank() => {
                    let tail = self.rows_mut(block)?.get_mut(at..).ok_or(NO_BLOCK)?;
                    tail.rotate_left(1);
                    *self.len.get_mut(block).ok_or(NO_BLOCK)? -= 1;
                }
                _ => return Ok(true),
            }
        }
        let at = self
            .rows(block)?
            .partition_point(|held| held.number < row.number);
        *self.len.get_mut(block).ok_or(NO_BLOCK)? += 1;
        let tail = self.rows_mut(block)?.get_mut(at..).ok_or(NO_BLOCK)?;
        tail.rotate_right(1);
        *tail.first_mut().ok_or(NO_BLOCK)? = row;
        Ok(full)
    }

    /// Every row, as the hash writes one.
    fn encode(&self, enc: &mut Enc) -> Result<(), Error> {
        let count = |rows: usize| u32::try_from(rows).map_err(|_| Error::Overflow("the rows"));
        enc.len(count(self.len.len())?);
        for block in 0..self.len.len() {
            let rows = self.rows(block)?;
            enc.u32(count(block)?);
            enc.len(count(rows.len())?);
            for row in rows {
                enc.u32(row.number);
                enc.u8(row.source.raw());
                enc.u8(row.made_by);
                enc.u8(row.sounds_like);
                for word in row.patch.words().into_iter().chain(row.looked.words()) {
                    enc.u64(word);
                }
                enc.u8(row.strength.id());
                enc.u32(row.first);
                enc.u32(row.last);
                enc.u32(row.told);
                enc.bool(row.handed);
                enc.bool(row.announced);
                enc.bool(row.by_radio);
            }
        }
        Ok(())
    }

    /// Put `tight` new rows of one square each in `block`, so its seat is told of each.
    fn tighten(&mut self, block: usize, tight: usize) -> Result<(), Error> {
        for (row, square) in self
            .rows_mut(block)?
            .iter_mut()
            .rev()
            .take(tight)
            .zip(Square::all())
        {
            row.patch = Patch::only(square);
            row.announced = false;
        }
        Ok(())
    }
}

const NO_BLOCK: Error = Error::Overflow("a block of what was heard");

/// The three tables.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Tables {
    units: Rooms,
    groups: Rooms,
    seats: Rooms,
}

impl Tables {
    fn of(&mut self, table: Table) -> &mut Rooms {
        match table {
            Table::Unit => &mut self.units,
            Table::Group => &mut self.groups,
            Table::Seat => &mut self.seats,
        }
    }
}

/// The looks of the three kinds of holder, every list full.
#[derive(Clone, Debug)]
struct Looks {
    units: Blocks,
    groups: Blocks,
    seats: Blocks,
}

/// A look at asset `asset`, seen on `seen`.
fn look(asset: u32, seen: u32) -> Look {
    Look {
        asset,
        owner: 1,
        kind: 0,
        blueprint: 0,
        at: [Fx::from_voxels(9); 3],
        seen,
        told: seen,
        word: Word::Unconfirmed { trusted: None },
    }
}

/// Everything a turn reads that no turn changes.
struct Scene {
    grid: Grid,
    /// How many columns a square is wide.
    side: i32,
    turns: Vec<Vec<Listener>>,
    murmur_turns: Vec<Vec<Listener>>,
    calls: Vec<Voice>,
    murmurs: Vec<Voice>,
    /// Each seat's sets with news.
    waiting: Vec<Vec<Waiting>>,
    masts: Vec<(End, Aerial)>,
    /// The places tried for cover, one a seat, and those known to listen.
    places: Vec<End>,
    known: Vec<(End, Aerial)>,
    /// The square and tick of each set's last call, and whose it is.
    last_calls: Vec<(Holder, Square, u32)>,
    /// One tick's guns, and the ears that hear them, by turns.
    fires: Vec<Fire>,
    gun_turns: Vec<Vec<Ear>>,
    tables: Tables,
    tight: Rooms,
    looks: Looks,
}

/// The aim of a dish at `at` that favours `to` most.
fn turned(at: End, to: End) -> Result<Shape, Error> {
    let [along, across] =
        [(at.x, to.x), (at.y, to.y)].map(|(from, to)| i32::from(to) - i32::from(from));
    AIMS.map(Shape::Dish)
        .into_iter()
        .find(|shape| Aerial::Plain(*shape).gain(along, across) > Gain::SET)
        .ok_or_else(|| Error::Layout("a dish that faces nothing".to_owned()))
}

/// The squares of the map a voice of `loudness` from `from` can be heard from by an
/// aerial of gain `to` at its best: every square with a column in reach of it.
fn reach_of(grid: Grid, side: i32, from: End, most: u64) -> Result<Patch, Error> {
    let mut reach = Patch::EMPTY;
    for square in Square::all() {
        let (x, y) = grid.middle(square);
        // No column of a square is farther than half its side from its middle.
        let near = |middle: i32, at: i16| {
            let past = i64::from((middle - i32::from(at)).abs()) - i64::from(side >> 1);
            if past > 0 { past * past } else { 0 }
        };
        let apart = u64::try_from(near(x, from.x) + near(y, from.y))
            .map_err(|_| Error::Overflow("a squared distance"))?;
        if apart <= most {
            reach = reach.joined(Patch::only(square));
        }
    }
    Ok(reach)
}

/// The columns `count` listeners stand on, seen from a corner: each within `most`
/// squared of it, those whose line there crosses the most columns.
fn far_columns(size: [i32; 3], most: u64, count: usize) -> Result<Vec<(i32, i32)>, Error> {
    let [size_x, size_y, _] = size;
    let mut columns = Vec::new();
    for y in 0..size_y {
        for x in 0..size_x {
            let apart = u64::try_from(x * x + y * y).map_err(|_| Error::Overflow("a distance"))?;
            if apart <= most {
                columns.push((x, y));
            }
        }
    }
    columns.sort_unstable_by_key(|(x, y)| (-(x + y), *x));
    columns.truncate(count);
    if columns.len() < count {
        return Err(Error::Layout("too few columns in reach".to_owned()));
    }
    Ok(columns)
}

/// Where the machines of one load stand, by kind.
struct Stands {
    callers: Vec<End>,
    murmurers: Vec<End>,
    units: Vec<End>,
    stakes: Vec<End>,
    masts: Vec<End>,
    /// The Stakes and Masts that hear murmurs.
    murmur_stakes: Vec<End>,
    murmur_masts: Vec<End>,
    places: Vec<End>,
    known: Vec<End>,
}

const fn count_of(kind: Table) -> usize {
    match kind {
        Table::Unit => UNITS,
        Table::Group => STAKES,
        Table::Seat => SEATS,
    }
}

fn places_of(surface: &Surface, seed: u64, load: Load, mast_eye: i32) -> Result<Stands, Error> {
    let size = surface.size();
    let [size_x, size_y, _] = size;
    let corner = match load.placed {
        Placed::Spread => return spread(surface, seed, mast_eye),
        Placed::Far(corner) => corner,
    };
    // Laid out from the corner (0, 0), and turned over to the one asked for.
    let stand = |(x, y): (i32, i32), eye: i32| {
        let x = if corner & 1 == 0 { x } else { size_x - 1 - x };
        let y = if corner & 2 == 0 { y } else { size_y - 1 - y };
        standing(surface, x, y, eye)
    };
    let all = |columns: Vec<(i32, i32)>, eye: i32| {
        columns
            .into_iter()
            .map(|column| stand(column, eye))
            .collect::<Result<Vec<End>, Error>>()
    };
    let (caller_eye, caller) = match load.dishes {
        Dishes::Everyone => (GUN_EYE, ahead(false, true)),
        Dishes::None | Dishes::Masts => (UNIT_EYE, Gain::SET),
    };
    let mast = ahead(true, load.dishes != Dishes::None);
    let stake = ahead(false, load.dishes == Dishes::Everyone);
    let set = Gain::SET;
    let shouted =
        |to: Gain, count: usize| far_columns(size, SHOUT.reach_squared(caller, to), count);
    let murmured = |to: Gain| far_columns(size, MURMUR.reach_squared(set, to), MASTS);
    let block: Vec<(i32, i32)> = (0..5).flat_map(|y| (0..6).map(move |x| (x, y))).collect();
    // Cover is asked of a plain set, and an aerial nobody has seen is taken for a dish
    // that faces it, whatever this load's Masts wear.
    let known_stakes = far_columns(size, SHOUT.reach_squared(set, ahead(false, true)), STAKES)?;
    let known_masts = far_columns(size, SHOUT.reach_squared(set, ahead(true, true)), MASTS)?;
    let mut known = all(known_stakes, GUN_EYE)?;
    known.extend(all(known_masts, mast_eye)?);
    Ok(Stands {
        callers: all(block.clone(), caller_eye)?,
        murmurers: all(block.clone(), UNIT_EYE)?,
        units: all(shouted(set, UNITS)?, UNIT_EYE)?,
        stakes: all(shouted(stake, STAKES)?, GUN_EYE)?,
        masts: all(shouted(mast, MASTS)?, mast_eye)?,
        murmur_stakes: all(murmured(stake)?, GUN_EYE)?,
        murmur_masts: all(murmured(mast)?, mast_eye)?,
        places: all(block.into_iter().take(SEATS).collect(), UNIT_EYE)?,
        known,
    })
}

/// The gain ahead of an aerial, which its own column always is.
fn ahead(mast: bool, dish: bool) -> Gain {
    let shape = if dish {
        Shape::Dish(Aim::East)
    } else {
        Shape::Round
    };
    let aerial = if mast {
        Aerial::Mast(shape)
    } else {
        Aerial::Plain(shape)
    };
    aerial.gain(0, 0)
}

/// Everybody anywhere, and each Mast within its Stake's sphere.
fn spread(surface: &Surface, seed: u64, mast_eye: i32) -> Result<Stands, Error> {
    let [size_x, size_y, _] = surface.size();
    let mut draws = Draws::new(seed, VOICE_DRAWS);
    let mut anywhere = |count: usize, eye: i32| {
        (0..count)
            .map(|_| standing(surface, draws.below(size_x)?, draws.below(size_y)?, eye))
            .collect::<Result<Vec<End>, Error>>()
    };
    let callers = anywhere(CALLS, UNIT_EYE)?;
    let murmurers = anywhere(CALLS, UNIT_EYE)?;
    let units = anywhere(UNITS, UNIT_EYE)?;
    let stakes = anywhere(STAKES, GUN_EYE)?;
    let places = anywhere(SEATS, UNIT_EYE)?;
    let mut masts = Vec::new();
    for stake in stakes.iter().cycle().take(MASTS) {
        // Within half a sphere each way, drawn again where that is off the map.
        let mut beside = |at: i16, size: i32| loop {
            let place = i32::from(at) - (SPHERE >> 1) + draws.below(SPHERE + 1)?;
            if (0..size).contains(&place) {
                break Ok::<i32, Error>(place);
            }
        };
        let (x, y) = (beside(stake.x, size_x)?, beside(stake.y, size_y)?);
        masts.push(standing(surface, x, y, mast_eye)?);
    }
    Ok(Stands {
        callers,
        murmurers,
        units,
        murmur_stakes: stakes.clone(),
        murmur_masts: masts.clone(),
        known: stakes.iter().chain(&masts).copied().collect(),
        stakes,
        masts,
        places,
    })
}

/// Which holder the `n`th Stake, or a Mast of it, writes to where groups are apart: a
/// seat's for the first of each seat, and otherwise its own group's.
const fn holder_of_stake(stake: usize) -> Holder {
    Holder {
        table: if stake < SEATS {
            Table::Seat
        } else {
            Table::Group
        },
        block: stake,
    }
}

/// One machine of a load: its row, where it stands, its aerial, and for a Stake or a
/// Mast the Stake it is or belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Machine {
    row: usize,
    at: End,
    aerial: Aerial,
    stake: Option<usize>,
}

/// The one of `of` nearest `at`: what a dish there faces.
fn nearest(at: End, of: &[End]) -> Result<End, Error> {
    of.iter()
        .copied()
        .min_by_key(|to| (apart(at, *to), to.x, to.y))
        .ok_or_else(|| Error::Layout("nobody to face".to_owned()))
}

/// The square `at` is in.
fn square_of(grid: Grid, at: End) -> Result<Square, Error> {
    grid.square_at(at.x, at.y)
        .ok_or_else(|| Error::Layout("a machine off the map".to_owned()))
}

/// Every Stake and Mast that stands, each dish turned on the nearest of `to`.
fn settled(load: Load, stakes: &[End], masts: &[End], to: &[End]) -> Result<Vec<Machine>, Error> {
    let shape = |at: End, dished: bool| {
        Ok::<Shape, Error>(if dished {
            turned(at, nearest(at, to)?)?
        } else {
            Shape::Round
        })
    };
    let mut all = Vec::new();
    for (row, at) in stakes.iter().enumerate().take(STAKES) {
        all.push(Machine {
            row,
            at: *at,
            aerial: Aerial::Plain(shape(*at, load.dishes == Dishes::Everyone)?),
            stake: Some(row),
        });
    }
    for (row, at) in masts.iter().enumerate().take(MASTS) {
        all.push(Machine {
            row,
            at: *at,
            aerial: Aerial::Mast(shape(*at, load.dishes != Dishes::None)?),
            stake: Some(row.rem_euclid(STAKES)),
        });
    }
    Ok(all)
}

/// The machines whose turn each tick of a round is, by their rows in their own table,
/// as `World::listen` deals them.
fn dealt(grid: Grid, load: Load, machines: &[Machine]) -> Result<Vec<Vec<Listener>>, Error> {
    let mut turns: Vec<Vec<Listener>> = vec![Vec::new(); ROUND_TICKS];
    for machine in machines {
        let turn = turns
            .get_mut(machine.row.rem_euclid(ROUND_TICKS))
            .ok_or(Error::Overflow("a turn"))?;
        let holder = match (machine.stake, load.placed) {
            (None, _) => Holder {
                table: Table::Unit,
                block: machine.row,
            },
            (Some(stake), Placed::Spread) => holder_of_stake(stake),
            // Each has a holder nobody else on its tick has: those that stay put are
            // dealt before any unit.
            (Some(_), Placed::Far(_)) => holder_of_stake(turn.len()),
        };
        let listener = Listener {
            at: machine.at,
            aerial: machine.aerial,
            square: square_of(grid, machine.at)?,
            holder,
        };
        let doubled = load.cuts.one_ear
            && matches!(machine.aerial, Aerial::Mast(_))
            && turn.iter().any(|other| {
                (other.holder, other.square, other.aerial)
                    == (listener.holder, listener.square, listener.aerial)
            });
        if !doubled {
            turn.push(listener);
        }
    }
    Ok(turns)
}

/// The voices of `speakers`, each a plain set or a dish turned on the nearest of
/// `facing`, numbered from `first`.
fn voices_of(
    (grid, side): (Grid, i32),
    speakers: &[End],
    facing: Option<&[End]>,
    loudness: Loudness,
    first: u32,
) -> Result<Vec<Voice>, Error> {
    (first..)
        .zip(speakers)
        .map(|(number, from)| {
            let aerial = Aerial::Plain(match facing {
                Some(to) => turned(*from, nearest(*from, to)?)?,
                None => Shape::Round,
            });
            let out = aerial.gain(0, 0);
            let mut reach = [Patch::EMPTY; 2];
            for (reach, to) in reach.iter_mut().zip([Gain::SET, ahead(true, true)]) {
                *reach = reach_of(grid, side, *from, loudness.reach_squared(out, to))?;
            }
            Ok(Voice {
                from: *from,
                aerial,
                loudness,
                square: square_of(grid, *from)?,
                number,
                tick: NOW - 100 + number,
                reach,
            })
        })
        .collect()
}

impl Scene {
    fn build(root: &Path, seed: u64, load: Load, surface: &Surface) -> Result<Scene, Error> {
        let grid = grid_of(surface)?;
        let [size_x, _, _] = surface.size();
        let side = size_x >> 4;
        let mut stands = places_of(surface, seed, load, mast_eye(root)?)?;
        if load.lines == Lines::InFull {
            stands.stretch();
        }
        let mut machines = settled(load, &stands.stakes, &stands.masts, &stands.callers)?;
        let masts = machines
            .iter()
            .filter(|machine| matches!(machine.aerial, Aerial::Mast(_)))
            .map(|machine| (machine.at, machine.aerial))
            .collect();
        machines.extend(stands.units.iter().enumerate().map(|(row, at)| Machine {
            row,
            at: *at,
            aerial: Aerial::SET,
            stake: None,
        }));
        let murmur_ears = settled(
            load,
            &stands.murmur_stakes,
            &stands.murmur_masts,
            &stands.murmurers,
        )?;
        let facing = (load.dishes == Dishes::Everyone).then_some(stands.masts.as_slice());
        let cut = (grid, side);
        let murmurs = if load.cuts.fewer_murmurs {
            Vec::new()
        } else {
            voices_of(cut, &stands.murmurers, None, MURMUR, 40)?
        };
        let mut waiting: Vec<Vec<Waiting>> = vec![Vec::new(); SEATS];
        let mut last_calls = Vec::new();
        for (n, at) in stands.units.iter().chain(&stands.stakes).enumerate() {
            let square = square_of(grid, *at)?;
            let seat = n.rem_euclid(SEATS);
            waiting
                .get_mut(seat)
                .ok_or(Error::Overflow("a seat"))?
                .push(Waiting {
                    held_over: n.rem_euclid(2) == 0,
                    square,
                    place: [at.x, at.y, at.height].map(Fx::from_voxels),
                });
            // Every set is in touch with its seat, and none of them made a call of the
            // round, so no row is left out.
            last_calls.push((holder_of_stake(seat), square, 1));
        }
        let known = stands
            .known
            .iter()
            .enumerate()
            .map(|(n, at)| {
                let shape = turned(*at, nearest(*at, &stands.places)?)?;
                Ok(if n < STAKES {
                    (*at, Aerial::Plain(shape))
                } else {
                    (*at, Aerial::Mast(shape))
                })
            })
            .collect::<Result<Vec<(End, Aerial)>, Error>>()?;
        let mut gun_turns: Vec<Vec<Ear>> = vec![Vec::new(); ROUND_TICKS];
        for (n, ear) in most_ears(surface, seed)?.into_iter().enumerate() {
            gun_turns
                .get_mut(n.rem_euclid(ROUND_TICKS))
                .ok_or(Error::Overflow("a turn"))?
                .push(ear);
        }
        let (tables, tight, looks) = full_tables(root)?;
        Ok(Scene {
            grid,
            side,
            turns: dealt(grid, load, &machines)?,
            murmur_turns: dealt(grid, load, &murmur_ears)?,
            calls: voices_of(cut, &stands.callers, facing, SHOUT, 0)?,
            murmurs,
            waiting,
            masts,
            places: stands.places,
            known,
            last_calls,
            fires: Square::all()
                .map(|square| fire_in(surface, grid, square))
                .collect::<Result<Vec<Fire>, Error>>()?,
            gun_turns,
            tables,
            tight,
            looks,
        })
    }
}

/// Every room there is, full.
fn full_tables(root: &Path) -> Result<(Tables, Rooms, Looks), Error> {
    let rules = crate::quick::committed_rules(root)?;
    let sensing = rules.sensing();
    let tables = Tables {
        units: Rooms::full(count_of(Table::Unit), sensing.unit_ear_room.get())?,
        groups: Rooms::full(count_of(Table::Group), sensing.group_ear_room.get())?,
        seats: Rooms::full(count_of(Table::Seat), sensing.seat_ear_room.get())?,
    };
    let mut tight = tables.seats.clone();
    for seat in 0..SEATS {
        tight.tighten(seat, 2 * CALLS)?;
    }
    // A seat's list holds every asset there may be. The real one is another table
    // (`SightingTable`), found in and made way in alike.
    let whole = u32::try_from(UNITS + 128 + STAKES).map_err(|_| Error::Overflow("a list"))?;
    // As many as a group of one Stake may hold: groups that hear apart are no bigger.
    let of_a_group = sensing.group_room_per_stake.get();
    let filled = |kind: Table, room: u32| {
        let blocks = u32::try_from(count_of(kind)).map_err(|_| Error::Overflow("the holders"))?;
        let mut lists = Blocks::new(blocks, room);
        for (block, key) in (0..count_of(kind)).zip(0..blocks) {
            lists.claim(block, key);
            for asset in 0..room {
                lists.write(block, look(OLD + asset, asset), room);
            }
        }
        Ok::<Blocks, Error>(lists)
    };
    let looks = Looks {
        units: filled(Table::Unit, sensing.unit_room.get())?,
        groups: filled(Table::Group, of_a_group)?,
        seats: filled(Table::Seat, whole)?,
    };
    Ok((tables, tight, looks))
}

impl Stands {
    /// Everyone who speaks at height 0, and everyone who listens so high that the line
    /// clears a height of 1 over the first column it enters: with the ground at 1 and
    /// between the two ends, no line may take either of the walk's short answers.
    fn stretch(&mut self) {
        for speakers in [&mut self.callers, &mut self.murmurers, &mut self.places] {
            for at in speakers {
                at.height = 0;
            }
        }
        for listeners in [
            &mut self.units,
            &mut self.stakes,
            &mut self.masts,
            &mut self.murmur_stakes,
            &mut self.murmur_masts,
            &mut self.known,
        ] {
            for at in listeners {
                at.height = 30_000;
            }
        }
    }
}

/// How far apart two ends are on the map, squared.
fn apart(a: End, b: End) -> i64 {
    let side = |a: i16, b: i16| (i64::from(a) - i64::from(b)).pow(2);
    side(a.x, b.x) + side(a.y, b.y)
}

/// A turn's listeners hear `voices` and write a row for each they hear, their own sets'
/// left out. Answers the pairs taken, the rows written and those that made way.
fn hear(
    scene: &Scene,
    listeners: &[Listener],
    voices: &[Voice],
    by_square: bool,
    ground: &impl Fn(i32, i32) -> i32,
    tables: &mut Tables,
    own: &mut Vec<(Square, u32)>,
) -> Result<[u64; 3], Error> {
    let (mut pairs, mut rows, mut made_way) = (0, 0, 0);
    for listener in listeners {
        own.clear();
        own.extend(
            scene
                .last_calls
                .iter()
                .filter(|(holder, _, _)| *holder == listener.holder)
                .map(|(_, square, tick)| (*square, *tick)),
        );
        let mut rose: Option<Rose> = None;
        for voice in voices {
            if by_square {
                let [set, any] = &voice.reach;
                let reach = if listener.aerial == Aerial::SET {
                    set
                } else {
                    any
                };
                if !reach.holds(listener.square) {
                    continue;
                }
            }
            pairs += 1;
            let sound = Sound::new(
                voice.loudness,
                (voice.from, voice.aerial),
                (listener.at, listener.aerial),
                Floor::QUIET,
            );
            let heard = sound.heard(ground);
            let told = heard.filter(|_| !own.contains(&(voice.square, voice.tick)));
            if let Some(strength) = told {
                if rose.is_none() {
                    rose = Rose::of(scene.grid, listener.at.x, listener.at.y, None);
                }
                let Some(rose) = &rose else {
                    return Err(Error::Layout("an ear off the map".to_owned()));
                };
                let row = Row {
                    number: voice.number,
                    source: voice.square,
                    made_by: 3,
                    sounds_like: 3,
                    patch: rose.patch(voice.square, strength),
                    looked: Patch::EMPTY,
                    strength,
                    first: voice.tick,
                    last: voice.tick,
                    told: NOW,
                    handed: false,
                    announced: false,
                    by_radio: false,
                };
                let Holder { table, block } = listener.holder;
                made_way += u64::from(tables.of(table).write(block, row)?);
                rows += 1;
            }
        }
    }
    Ok([pairs, rows, made_way])
}

/// Each seat's next set is found and calls its nearest Mast, and the enemy Masts it
/// reaches are counted.
fn say(scene: &Scene, by_square: bool, ground: &impl Fn(i32, i32) -> i32) -> Result<u32, Error> {
    let nobody = || Error::Layout("a seat with nobody to speak".to_owned());
    let mut reached = 0;
    let each = scene.waiting.iter().zip(&scene.calls).enumerate();
    for (seat, (waiting, voice)) in each {
        let start = Square::from_raw(200);
        let next = waiting.iter().min_by_key(|set| set.turn(start));
        std::hint::black_box(next.ok_or_else(nobody)?);
        let mine = |n: usize| n.rem_euclid(SEATS) == seat;
        let home = scene
            .masts
            .iter()
            .enumerate()
            .filter(|(n, _)| mine(*n))
            .min_by_key(|(n, mast)| (apart(voice.from, mast.0), *n))
            .map(|(_, mast)| *mast)
            .ok_or_else(nobody)?;
        let call = Call::home((voice.from, voice.aerial), home, ground);
        std::hint::black_box(call);
        if by_square {
            for to in [Gain::SET, ahead(true, true)] {
                let most = voice.loudness.reach_squared(voice.aerial.gain(0, 0), to);
                std::hint::black_box(reach_of(scene.grid, scene.side, voice.from, most)?);
            }
        }
        let enemies = scene.masts.iter().enumerate().filter(|(n, _)| !mine(*n));
        for (_, mast) in enemies.take(ENEMY_MASTS) {
            let sound = Sound::new(
                voice.loudness,
                (voice.from, voice.aerial),
                *mast,
                Floor::QUIET,
            );
            reached += u32::from(sound.heard(ground).is_some());
        }
    }
    Ok(reached)
}

/// Each seat asks one place whether anyone it knows of would hear a shout from it. The
/// real search stops at the first who does; this asks them all, which is what a place
/// costs that nobody hears, each line ended by ground at its listener.
fn seek_cover(scene: &Scene, ground: &impl Fn(i32, i32) -> i32) -> u32 {
    let mut heard = 0;
    for place in &scene.places {
        if let Some((mast, aerial)) = scene.known.last() {
            std::hint::black_box(Call::home((*place, Aerial::SET), (*mast, *aerial), ground));
        }
        for listener in &scene.known {
            let sound = Sound::new(SHOUT, (*place, Aerial::SET), *listener, Floor::QUIET);
            // Heard whatever stands between, or not at all, asks no line.
            let hidden = sound.strength(true).is_none() && sound.heard(ground).is_none();
            heard += u32::from(!hidden);
        }
    }
    heard
}

/// Every listener of the turn takes in the round's calls of its own seat, a report of
/// [`ITEMS`] each, every one of them of an asset it had no look at.
fn take_reports(listeners: &[Listener], looks: &mut Looks) {
    for listener in listeners {
        let lists = match listener.holder.table {
            Table::Unit => &mut looks.units,
            Table::Group => &mut looks.groups,
            Table::Seat => &mut looks.seats,
        };
        let room = lists.room();
        for (asset, _) in (0..).zip(0..ROUND_TICKS * ITEMS) {
            lists.write(listener.holder.block, look(asset, NOW + asset), room);
        }
    }
}

/// Say each new tight row of every seat once, in the order of the patches' bytes, as
/// `World::announce_the_heard` does.
fn announce(tight: &mut Rooms) -> Result<u32, Error> {
    let mut said = 0;
    for seat in 0..SEATS {
        loop {
            let next = tight
                .rows(seat)?
                .iter()
                .filter(|row| !row.announced && row.patch.count() <= 6)
                .map(|row| row.patch)
                .min();
            let Some(patch) = next else { break };
            for row in tight.rows_mut(seat)? {
                if row.patch == patch {
                    row.announced = true;
                }
            }
            std::hint::black_box(patch.middle());
            said += 1;
        }
    }
    Ok(said)
}

/// The nanoseconds since `last`, which becomes now.
fn lap(last: &mut Instant) -> u128 {
    let now = Instant::now();
    let took = now.duration_since(*last).as_nanos();
    *last = now;
    took
}

/// Time every turn of `scene`, over `ground`.
fn time(
    scene: &Scene,
    load: Load,
    ground: &impl Fn(i32, i32) -> i32,
    guns_ground: &impl Fn(i32, i32) -> i32,
) -> Result<Cost, Error> {
    let by_square = load.cuts.by_square;
    let mut heard_guns = Rows::new(STAKES + UNITS)?;
    let mut own = Vec::with_capacity(scene.last_calls.len());
    let mut enc = Enc::with_capacity(1 << 21);
    let mut dearest: Option<([u128; 7], u128)> = None;
    let mut all_ns = 0;
    let turns = scene.turns.iter().zip(&scene.murmur_turns);
    for ((listeners, murmur_ears), guns) in turns.clone().zip(&scene.gun_turns) {
        let mut best: Option<([u128; 7], u128)> = None;
        for _ in 0..RUNS {
            let (mut tables, mut tight) = (scene.tables.clone(), scene.tight.clone());
            let mut looks = scene.looks.clone();
            enc.clear();
            let mut last = Instant::now();
            listen(
                guns_ground,
                scene.grid,
                guns.iter().copied(),
                &scene.fires,
                |ear, square, heard, _| {
                    if let Some((_, patch)) = heard {
                        heard_guns.cross(ear.holder, square, patch);
                    }
                },
            )?;
            let guns_ns = lap(&mut last);
            std::hint::black_box(say(scene, by_square, ground)?);
            let saying = lap(&mut last);
            hear(
                scene,
                listeners,
                &scene.calls,
                by_square,
                ground,
                &mut tables,
                &mut own,
            )?;
            let calls = lap(&mut last);
            hear(
                scene,
                murmur_ears,
                &scene.murmurs,
                by_square,
                ground,
                &mut tables,
                &mut own,
            )?;
            let murmurs = lap(&mut last);
            std::hint::black_box(seek_cover(scene, ground));
            let cover = lap(&mut last);
            tables.units.encode(&mut enc)?;
            tables.groups.encode(&mut enc)?;
            tables.seats.encode(&mut enc)?;
            std::hint::black_box(enc.finish());
            let hash = lap(&mut last);
            take_reports(listeners, &mut looks);
            let reports = lap(&mut last);
            std::hint::black_box(announce(&mut tight)?);
            let announcing = lap(&mut last);
            std::hint::black_box((&tables, &looks));
            let parts = [saying, calls, murmurs, cover, hash, reports, announcing];
            let whole = |parts: &[u128; 7]| parts.iter().sum::<u128>();
            if best.is_none_or(|(before, _)| whole(&parts) < whole(&before)) {
                best = Some((parts, guns_ns));
            }
        }
        let (parts, guns_ns) = best.ok_or_else(|| Error::Empty("no run".to_owned()))?;
        let table_ns = |parts: &[u128; 7]| parts.iter().take(IN_THE_TABLE).sum::<u128>();
        all_ns += table_ns(&parts);
        if dearest.is_none_or(|(before, _)| table_ns(&parts) > table_ns(&before)) {
            dearest = Some((parts, guns_ns));
        }
    }
    let (parts_ns, guns_ns) = dearest.ok_or_else(|| Error::Empty("no turn".to_owned()))?;
    let ticks = u128::try_from(ROUND_TICKS).map_err(|_| Error::Overflow("a round"))?;
    Ok(Cost {
        load,
        listeners: scene
            .turns
            .iter()
            .map(Vec::len)
            .max()
            .ok_or_else(|| Error::Empty("no turn".to_owned()))?,
        asked: ask(scene, load, ground)?,
        parts_ns,
        mean_ns: all_ns.div_euclid(ticks),
        guns_ns,
    })
}

/// Count what a round of `scene` asks, each turn from full rooms.
fn ask(scene: &Scene, load: Load, ground: &impl Fn(i32, i32) -> i32) -> Result<Asked, Error> {
    let read = Cell::new(0_u64);
    let counted = |x: i32, y: i32| {
        read.set(read.get() + 1);
        ground(x, y)
    };
    let mut asked = Asked::default();
    let mut own = Vec::new();
    for (listeners, murmur_ears) in scene.turns.iter().zip(&scene.murmur_turns) {
        let mut tables = scene.tables.clone();
        for (ears, voices) in [(listeners, &scene.calls), (murmur_ears, &scene.murmurs)] {
            let by_square = load.cuts.by_square;
            let [pairs, rows, made_way] = hear(
                scene,
                ears,
                voices,
                by_square,
                &counted,
                &mut tables,
                &mut own,
            )?;
            asked.pairs += pairs;
            asked.rows += rows;
            asked.made_way += made_way;
        }
    }
    asked.columns = read.replace(0);
    std::hint::black_box(seek_cover(scene, &counted));
    asked.cover_columns = read.get();
    Ok(asked)
}

/// What each of `loads` costs on `seed`'s ground.
///
/// # Errors
///
/// When the map cannot be generated, or a load cannot stand on it.
pub fn costs(root: &Path, seed: u64, loads: &[Load]) -> Result<Vec<Cost>, Error> {
    let graph = graph(root, seed)?;
    let surface = graph.surface();
    let stands = |x: i32, y: i32| surface.surface_at(x, y);
    // As the guns' ceiling has it: the ground is read, and answers 1.
    let open = |x: i32, y: i32| {
        std::hint::black_box(stands(x, y));
        1
    };
    loads
        .iter()
        .map(|load| {
            let scene = Scene::build(root, seed, *load, surface)?;
            match load.lines {
                Lines::OnTheGround => time(&scene, *load, &stands, &stands),
                Lines::InFull => time(&scene, *load, &open, &stands),
            }
        })
        .collect()
}

/// One load's cost in a line.
#[must_use]
pub fn cost_line(cost: &Cost) -> String {
    let Load {
        placed,
        lines,
        dishes,
        cuts,
    } = cost.load;
    let mut cut = String::new();
    for (on, name) in [
        (cuts.by_square, "by square"),
        (cuts.one_ear, "one ear"),
        (cuts.fewer_murmurs, "no murmurs"),
    ] {
        if on {
            cut.push_str(", ");
            cut.push_str(name);
        }
    }
    let parts: Vec<String> = PARTS
        .iter()
        .zip(cost.parts_ns)
        .map(|(part, ns)| format!("{part:?} {}", micros(ns)))
        .collect();
    let Asked {
        pairs,
        columns,
        rows,
        made_way,
        cover_columns,
    } = cost.asked;
    format!(
        "{placed:?}, {lines:?}, dishes {dishes:?}{cut}: the dearest tick {} against 2000, {} with \
         what the plan's table leaves out ({}); the round's mean {}; the guns beside it {}; at most \
         {} listeners a tick; a round: {pairs} pairs, {columns} columns, {rows} rows, {made_way} \
         made way; {cover_columns} columns a tick for cover",
        micros(cost.in_the_table_ns()),
        micros(cost.whole_ns()),
        parts.join(", "),
        micros(cost.mean_ns),
        micros(cost.guns_ns),
        cost.listeners,
    )
}
