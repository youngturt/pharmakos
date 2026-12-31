// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The worst place a match can put everybody at once: one placing that every part of the
//! tick shares ([`super::Placed::Joint`]).
//!
//! # Why it is near the worst
//!
//! What a tick asks grows with the lines a listener's voices need, and with how long
//! each is walked. So the speakers of a round stand together: a listener can then be at
//! the edge of all their reaches at once, which one among scattered speakers cannot.
//! Given where they stand, each listener's cost is its own, whoever else listens, so
//! every kind of listener takes the columns that cost the most of all it may stand on,
//! counted on the very ground by the very walk. Every Mast stands within one Stake's
//! sphere of the best place for one, and the speakers of murmurs where those Masts have
//! the most to ask. A unit that looks for cover stands where the most of those its seat
//! knows of have to be asked. What is left to search is one place, the speakers', and [`worst`]
//! tries it all over the map.
//!
//! It still flatters nobody: machines stand on neighbouring columns, closer than
//! footprints let them, and every listener of a tick writes to a holder of its own.

use std::cell::Cell;
use std::path::Path;

use pharmakos_sim::air::{Aerial, Gain, Loudness, Shape};
use pharmakos_sim::pathing::surface::Surface;
use pharmakos_sim::sight::line::End;
use pharmakos_sim::voice::{MURMUR, SHOUT};

use super::{
    CALLS, Dishes, Field, Load, MASTS, Placed, SPHERE, STAKES, Scene, Stands, Way, ahead, apart,
    counted, heard_over, surface_on, turned,
};
use crate::air::{GUN_EYE, UNIT_EYE, UNITS, standing};
use crate::error::Error;

/// How far apart the speakers' places [`worst`] tries are.
const STRIDE: usize = 24;

/// How many of those the search walks on from.
const KEPT: usize = 3;

/// How far from the place given the speakers of a round may have to stand.
const NEAR: i32 = 48;

/// What a row is worth in columns read, where one is written: a voice too far to hear
/// asks nothing and writes nothing.
const ROW: u64 = 10;

/// One kind of listener.
#[derive(Clone, Copy)]
struct Kind {
    eye: i32,
    mast: bool,
    dished: bool,
}

/// A place and what it costs.
type Scored = (u64, End);

struct Search<'a> {
    surface: &'a Surface,
    way: Way,
}

impl Search<'_> {
    /// Every column a machine may stand on that is a multiple of `stride` both ways,
    /// and within `near` of a place where one is given.
    fn columns(&self, stride: i32, near: Option<(End, i32)>) -> Vec<(i32, i32)> {
        let [size_x, size_y, _] = self.surface.size();
        let mut columns = Vec::new();
        for y in (0..size_y).filter(|y| y.rem_euclid(stride) == 0) {
            for x in (0..size_x).filter(|x| x.rem_euclid(stride) == 0) {
                let close = near.is_none_or(|(at, reach)| {
                    let (dx, dy) = (x - i32::from(at.x), y - i32::from(at.y));
                    dx * dx + dy * dy <= reach * reach
                });
                let stands = self.surface.node_of(x, y);
                if close && stands.is_some_and(|node| self.surface.walkable(node)) {
                    columns.push((x, y));
                }
            }
        }
        columns
    }

    /// The `count` columns nearest to `(x, y)`.
    fn round(&self, (x, y): (i32, i32), count: usize, eye: i32) -> Result<Vec<End>, Error> {
        // Any place but the thick of a wall has as many within this.
        let at = standing(self.surface, x, y, eye)?;
        let mut columns = self.columns(1, Some((at, NEAR)));
        columns.sort_unstable_by_key(|(to_x, to_y)| {
            ((to_x - x).pow(2) + (to_y - y).pow(2), *to_y, *to_x)
        });
        columns.truncate(count);
        enough(columns.len(), count)?;
        columns
            .into_iter()
            .map(|(x, y)| standing(self.surface, x, y, eye))
            .collect()
    }

    /// What one voice costs one listener.
    fn cost(&self, loudness: Loudness, from: (End, Aerial), to: (End, Aerial)) -> u64 {
        let read = Cell::new(0_u64);
        let clear = |from: End, to: End| counted(self.surface, self.way, &read, from, to);
        let heard = heard_over(loudness, from, to, &clear).is_some();
        read.get() + if heard { ROW } else { 0 }
    }

    /// Each of `columns` as a place for a listener of `kind`, the dearest first. A dish
    /// is turned on the first speaker, and a speaker's, where `answered`, on the
    /// listener.
    fn dearest(
        &self,
        columns: &[(i32, i32)],
        kind: Kind,
        speakers: &[(End, Aerial)],
        answered: bool,
    ) -> Result<Vec<Scored>, Error> {
        let first = speakers.first().ok_or(NOBODY)?.0;
        let mut scored = Vec::new();
        for (x, y) in columns {
            let at = standing(self.surface, *x, *y, kind.eye)?;
            let shape = if kind.dished {
                turned(at, first)?
            } else {
                Shape::Round
            };
            let aerial = if kind.mast {
                Aerial::Mast(shape)
            } else {
                Aerial::Plain(shape)
            };
            let mut cost = 0;
            for (from, set) in speakers {
                let set = if answered {
                    Aerial::Plain(turned(*from, at)?)
                } else {
                    *set
                };
                cost += self.cost(SHOUT, (*from, set), (at, aerial));
            }
            scored.push((cost, at));
        }
        scored.sort_unstable_by_key(|(cost, at)| (std::cmp::Reverse(*cost), at.y, at.x));
        Ok(scored)
    }
}

const NOBODY: Error = Error::Overflow("nobody to hear");

fn enough(found: usize, count: usize) -> Result<(), Error> {
    if found < count {
        return Err(Error::Layout("too few columns to stand on".to_owned()));
    }
    Ok(())
}

/// A few of the speakers, spread over all of them.
fn some(of: &[End], every: usize) -> Vec<(End, Aerial)> {
    of.iter()
        .step_by(every)
        .map(|at| (*at, Aerial::SET))
        .collect()
}

/// The three kinds that listen under `load`: units, Stakes and Masts.
fn kinds(load: Load, mast_eye: i32) -> [Kind; 3] {
    [
        Kind {
            eye: UNIT_EYE,
            mast: false,
            dished: false,
        },
        Kind {
            eye: GUN_EYE,
            mast: false,
            dished: load.dishes == Dishes::Everyone,
        },
        Kind {
            eye: mast_eye,
            mast: true,
            dished: load.dishes != Dishes::None,
        },
    ]
}

fn caller_eye(load: Load) -> i32 {
    match load.dishes {
        Dishes::Everyone => GUN_EYE,
        Dishes::None | Dishes::Masts => UNIT_EYE,
    }
}

/// The first `count` of `scored`, as places.
fn taken(scored: Vec<Scored>, count: usize) -> Result<Vec<End>, Error> {
    enough(scored.len(), count)?;
    Ok(scored.into_iter().take(count).map(|(_, at)| at).collect())
}

/// Everybody placed, the speakers round `centre`.
pub(super) fn stands(
    surface: &Surface,
    centre: (i32, i32),
    load: Load,
    mast_eye: i32,
) -> Result<Stands, Error> {
    let search = Search {
        surface,
        way: load.way,
    };
    let answered = load.dishes == Dishes::Everyone;
    let [unit, stake, mast] = kinds(load, mast_eye);
    let callers = search.round(centre, CALLS, caller_eye(load))?;
    let mut speakers = some(&callers, 7);
    let all = search.columns(2, None);
    // The best place of a Mast is that whose sphere holds the dearest 120: the dearest
    // few places are each tried as one.
    let places = search.dearest(&search.columns(4, None), mast, &speakers, answered)?;
    let mut best: Option<(u64, Vec<End>)> = None;
    for (_, at) in places.iter().take(8) {
        let near = search.columns(1, Some((*at, SPHERE)));
        let round = search.dearest(&near, mast, &speakers, answered)?;
        if round.len() >= MASTS {
            let whole = round.iter().take(MASTS).map(|(cost, _)| cost).sum();
            if best.as_ref().is_none_or(|(most, _)| whole > *most) {
                best = Some((whole, taken(round, MASTS)?));
            }
        }
    }
    let (_, masts) = best.ok_or_else(|| Error::Layout("nowhere for the Masts".to_owned()))?;
    if answered {
        // A calling Stake's dish is on the Masts from here on.
        let mast = *masts.first().ok_or(NOBODY)?;
        for (at, aerial) in &mut speakers {
            *aerial = Aerial::Plain(turned(*at, mast)?);
        }
    }
    let units = taken(search.dearest(&all, unit, &speakers, false)?, UNITS)?;
    let stakes = taken(search.dearest(&all, stake, &speakers, false)?, STAKES)?;
    let murmurers = murmurers(&search, load, &masts)?;
    let known: Vec<End> = stakes.iter().chain(&masts).copied().collect();
    Ok(Stands {
        places: vec![cover(&search, &known)?; super::SEATS],
        known,
        murmur_stakes: stakes.clone(),
        murmur_masts: masts.clone(),
        callers,
        murmurers,
        units,
        stakes,
        masts,
    })
}

/// Where a unit that looks for cover has the most to ask of those `known`, all of them
/// taken as facing it: anywhere at all, since it need not be one who speaks.
///
/// Its asking ends at the first who hears, so a place costs the lines of all who do not,
/// and of the dearest who does.
fn cover(search: &Search<'_>, known: &[End]) -> Result<End, Error> {
    let score = |(x, y): (i32, i32)| -> Result<Option<Scored>, Error> {
        let from = standing(search.surface, x, y, UNIT_EYE)?;
        let (mut hidden, mut heard) = (0, 0);
        for (n, at) in known.iter().enumerate() {
            if (at.x, at.y) == (from.x, from.y) {
                // Somebody stands here.
                return Ok(None);
            }
            let shape = turned(*at, from)?;
            let aerial = if n < STAKES {
                Aerial::Plain(shape)
            } else {
                Aerial::Mast(shape)
            };
            let read = Cell::new(0_u64);
            let clear = |from: End, to: End| counted(search.surface, search.way, &read, from, to);
            if heard_over(SHOUT, (from, Aerial::SET), (*at, aerial), &clear).is_some() {
                heard = read.get().max(heard);
            } else {
                hidden += read.get();
            }
        }
        Ok(Some((hidden + heard, from)))
    };
    let dearest = |columns: Vec<(i32, i32)>| -> Result<Vec<Scored>, Error> {
        let mut scored = Vec::new();
        for column in columns {
            scored.extend(score(column)?);
        }
        scored.sort_unstable_by_key(|(cost, at)| (std::cmp::Reverse(*cost), at.y, at.x));
        Ok(scored)
    };
    let mut best = Vec::new();
    for (_, at) in dearest(search.columns(8, None))?.iter().take(4) {
        best.extend(dearest(search.columns(1, Some((*at, 6))))?.first().copied());
    }
    let (_, at) = best.iter().max_by_key(|(cost, _)| *cost).ok_or(NOBODY)?;
    Ok(*at)
}

/// Those who murmur: together, where `masts` have the most to ask of them.
fn murmurers(search: &Search<'_>, load: Load, masts: &[End]) -> Result<Vec<End>, Error> {
    let first = *masts.first().ok_or(NOBODY)?;
    // As far as a murmur is heard at all.
    let reach = MURMUR.reach_squared(Gain::SET, ahead(true, load.dishes != Dishes::None));
    let mut best: Option<(u64, (i32, i32))> = None;
    for (x, y) in search.columns(4, None) {
        let from = standing(search.surface, x, y, UNIT_EYE)?;
        let far = u64::try_from(apart(from, first)).map_err(|_| Error::Overflow("a distance"))?;
        if far <= reach {
            let mut whole = 0;
            for mast in masts.iter().step_by(11) {
                let shape = if load.dishes == Dishes::None {
                    Shape::Round
                } else {
                    turned(*mast, from)?
                };
                whole += search.cost(MURMUR, (from, Aerial::SET), (*mast, Aerial::Mast(shape)));
            }
            if best.is_none_or(|(most, _)| whole > most) {
                best = Some((whole, (x, y)));
            }
        }
    }
    let (_, at) = best.ok_or_else(|| Error::Layout("nowhere to murmur".to_owned()))?;
    search.round(at, CALLS, UNIT_EYE)
}

/// The dearest tick of a round with the speakers round `centre`, in columns and blocks
/// read and [`ROW`] for each row.
fn work(root: &Path, seed: u64, surface: &Surface, load: Load) -> Result<u64, Error> {
    let scene = Scene::build(root, seed, load, surface)?;
    let read = Cell::new(0_u64);
    let clear = |from: End, to: End| counted(surface, load.way, &read, from, to);
    let mut work = super::Work::default();
    let mut tables = scene.tables.clone();
    let mut most = 0;
    for (listeners, murmur_ears) in scene.turns.iter().zip(&scene.murmur_turns) {
        read.set(0);
        std::hint::black_box(super::say(&scene, false, &clear)?);
        let mut rows = 0;
        for each in [
            (listeners.as_slice(), scene.calls.as_slice()),
            (murmur_ears.as_slice(), scene.murmurs.as_slice()),
        ] {
            let writes = super::Writes::Never;
            let [_, wrote, _] =
                super::hear(&scene, each, false, writes, &clear, &mut tables, &mut work)?;
            rows += wrote;
        }
        std::hint::black_box(super::seek_cover(&scene, scene.stops, &clear));
        let rows = u64::try_from(rows).map_err(|_| Error::Overflow("the rows"))?;
        most = most.max(read.get() + rows * ROW);
    }
    Ok(most)
}

/// The place of the speakers found to cost the most under `load`, whose own place is not
/// read.
///
/// Everybody is placed in full and counted for a place of the speakers every [`STRIDE`]
/// columns, and from the dearest [`KEPT`] of them the search walks to a dearer
/// neighbour while there is one, by shorter and shorter steps.
///
/// # Errors
///
/// When the map cannot be generated, or nobody can stand on it.
pub fn worst(root: &Path, seed: u64, field: Field, load: Load) -> Result<Found, Error> {
    let surface = &surface_on(root, seed, field)?;
    let [size_x, size_y, _] = surface.size();
    let full = |(x, y): (i32, i32)| {
        let placed = Placed::Joint(x, y);
        work(root, seed, surface, Load { placed, ..load })
    };
    let mut first = Vec::new();
    // The far edges with them.
    let along = |size: i32| (0..size).step_by(STRIDE).chain([size - 1]);
    for y in along(size_y) {
        for x in along(size_x) {
            first.push((full((x, y))?, (x, y)));
        }
    }
    first.sort_unstable_by_key(|(work, at)| (std::cmp::Reverse(*work), *at));
    let mut walked = Vec::new();
    for (mut most, mut at) in first.iter().take(KEPT).copied() {
        for step in [12, 6, 3] {
            loop {
                let mut dearer = None;
                for (dx, dy) in ROUND {
                    let to = (at.0 + dx * step, at.1 + dy * step);
                    if (0..size_x).contains(&to.0) && (0..size_y).contains(&to.1) {
                        let whole = full(to)?;
                        if whole > most {
                            most = whole;
                            dearer = Some(to);
                        }
                    }
                }
                let Some(to) = dearer else { break };
                at = to;
            }
        }
        walked.push((most, at));
    }
    let (most, at) = *walked.iter().max().ok_or(NOBODY)?;
    let middle = first.get(first.len() >> 1).ok_or(NOBODY)?.0;
    Ok(Found {
        at,
        work: most,
        walked: walked.into_iter().map(|(work, _)| work).collect(),
        middle,
    })
}

/// The eight ways to a neighbour.
const ROUND: [(i32, i32); 8] = [
    (-1, 0),
    (1, 0),
    (0, -1),
    (0, 1),
    (-1, -1),
    (1, 1),
    (-1, 1),
    (1, -1),
];

/// What [`worst`] found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// The speakers' place.
    pub at: (i32, i32),
    /// What its dearest tick counts.
    pub work: u64,
    /// What each place the search walked to counts.
    pub walked: Vec<u64>,
    /// What the middle one of all the places first looked at counts.
    pub middle: u64,
}
