// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A scout goes to look where guns were heard (M8's `ears2`;
//! `docs/design/sensing.md`, section 3.6).
//!
//! A Survey scout reads what it knows was heard ([`World::heard_by`]): its Stake's
//! group's hearings while it stands at one, and its own once it is out.
//!
//! * **A tight patch is a place to go** ([`next_look`]): one of at most
//!   `sensing.ear_tight_squares` squares, the freshest first and then the soonest
//!   walk. It is taken before a scan and after a sighting that needs a second look.
//! * **A broad patch sends nobody.** It says which of the cells due a scan are scanned
//!   first ([`loud_ground`]).
//!
//! # What keeps a scout from going back and forth
//!
//! A scout on its way goes on. A square is done with once a scout has seen its middle
//! ([`look_about`]), whatever fires there after, until there is a new noise, which is
//! once a minute at most. A scout that finds a gun over its way there, or no way, is
//! done with the whole patch ([`give_up`]), as with a cell it cannot scan
//! ([`super::looked_from_afar`]).
//!
//! # What keeps it no worse a scout
//!
//! With nothing heard, nothing here answers anything. One scout goes to a patch for
//! the whole group, and one of a Stake's while that Stake has ground never explored.
//! None goes to guns heard while it was being hit itself, by a way that passes a gun it
//! knows of, where it could not be home before the Lull, or where the group's own raid
//! fights or is on its way to ([`raid_ways`]).

use super::{
    Known, Pick, REPRICE_DECISIONS, armed_reach, bound_ticks, each_cell, goes_out, threatened,
    ticks_left,
};
use crate::air::{Patch, Square};
use crate::attack::Party;
use crate::ears::{Heard, ROUND_TICKS};
use crate::math::fixed::{Fx, Sq};
use crate::pathing::Speed;
use crate::pathing::estimate::{ServedWalk, WalkError, ticks_of, walk_that_meets};
use crate::pathing::soonest::take_soonest;
use crate::picture::Holder;
use crate::sight::Sensor;
use crate::tables::{NEVER_ATTACKED, SeatId, UnitKind};
use crate::targeting::column_of;
use crate::world::World;

/// How many squares one scout asks the way to in one decision, the soonest first. The
/// first is nearly always the answer: only a gun over the way, or too little time, asks
/// for the next. Technical, and no row: past it the scout scans, and asks again on its
/// next decision.
const WAYS_ASKED: u32 = 4;

/// One scout as a decision finds it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Scout {
    pub(super) seat: SeatId,
    pub(super) party: Party,
    /// Its unit row.
    pub(super) row: usize,
    /// Where it stands.
    pub(super) here: [Fx; 3],
    /// Where it was sent.
    pub(super) to: [Fx; 3],
}

/// A gun, and how far it reaches.
type Gun = ([Fx; 3], Sq);

/// What the way to a square is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    /// It is walked in this many ticks, at the latest, and passes no gun known of.
    Clear(i64),
    /// It passes a gun known of.
    UnderAGun,
    /// The scout knows of none.
    Shut,
}

/// The middle column of `square`, where a machine on it stands.
fn middle_of(world: &World, square: Square) -> [Fx; 3] {
    let (x, y) = world.rules().squares().middle(square);
    world.standing_point([x, y, 0])
}

/// The Survey scout in unit row `row` has looked at each square it stands in the middle
/// of, or whose middle its `sensor` sees.
pub(super) fn look_about(world: &mut World, sensor: &Sensor, row: usize) {
    let Some(holder) = world.holder_of_unit_row(row) else {
        return;
    };
    let open = world
        .heard_by(holder)
        .iter()
        .fold(Patch::EMPTY, |open, heard| open.joined(heard.unlooked()));
    let reach = world.arrive_radius();
    let [_, _, z] = sensor.centre;
    let seen = open.squares().filter(|square| {
        let [x, y, _] = middle_of(world, *square);
        crate::programs::within(sensor.centre, [x, y, z], reach)
            || sensor.sees_ground(world.land().heights, x.floor_voxels(), y.floor_voxels())
    });
    let seen = seen.fold(Patch::EMPTY, |seen, square| {
        seen.joined(Patch::only(square))
    });
    if !seen.is_empty() {
        world.looked_at(holder, seen);
    }
}

/// The scout in unit row `row` found that it cannot go on to where `noise` came from:
/// it has looked at that patch as far as it can.
pub(super) fn give_up(world: &mut World, row: usize, noise: u32) {
    if let Some(holder) = world.holder_of_unit_row(row)
        && let Some(patch) = world.heard_of(holder, noise).map(|heard| heard.patch)
    {
        world.looked_at(holder, patch);
    }
}

/// Whether `carried`, which a scout knows, says of a square that it was looked at where
/// the group whose picture is `picture` does not know it. Of another group's hearings,
/// only what the scout would be handed as it leaves.
pub(super) fn carries_looks(world: &World, carried: Holder, picture: Holder) -> bool {
    let rows = world.heard_by(carried);
    let room = crate::math::index::row(world.rules().sensing().unit_ear_room.get());
    rows.iter()
        .filter(|heard| !heard.looked.is_empty())
        .any(|heard| {
            let news = match world.heard_of(picture, heard.noise) {
                Some(known) => !heard.looked.crossed(known.unlooked()).is_empty(),
                None => true,
            };
            news && rows
                .iter()
                .filter(|other| other.rank() > heard.rank())
                .count()
                < room
        })
}

/// Where `scout` goes to look, and the noise it goes for: on to the square it is on its
/// way to for `claim`, the noise it went for; then to the rest of that patch; then to
/// the freshest tight patch open to it. `None` where there is none.
pub(super) fn next_look<M: crate::seams::Meter + ?Sized>(
    world: &mut World,
    scout: Scout,
    claim: Option<u32>,
    threats: &[Gun],
    meter: &M,
) -> Option<(u32, [Fx; 3])> {
    if !goes_out(world, scout.row) {
        return None;
    }
    let holder = world.holder_of_unit_row(scout.row)?;
    if world.heard_by(holder).is_empty() {
        return None;
    }
    let picture = world.picture_of_party(scout.party)?;
    let mut guns = world.take_gun_scratch();
    world.for_each_look(holder, |look| {
        if let Some(reach) = armed_reach(world, &look) {
            guns.push((look.at, reach));
        }
    });
    let mut closed = world.take_closed_scratch();
    let (taken, another) = what_mates_do(world, scout, holder, picture, &mut closed, meter);
    let asked = Asked {
        scout,
        holder,
        ways: raid_ways(world, picture),
        threats,
        guns: &guns,
        closed: &closed,
        taken,
        another,
    };
    let answer = asked.go_on(world, claim, meter);
    world.put_closed_scratch(closed);
    world.put_gun_scratch(guns);
    answer
}

/// What the other Survey scouts of the group whose picture is `picture` leave `scout`,
/// which reads what `holder` heard: into `closed`, for each of those rows in their
/// order, the squares another looked at and is still to tell of, or all of them where
/// another is out to that noise; and the squares of every patch another is out to, and
/// whether one that is out is of the scout's own Stake.
fn what_mates_do<M: crate::seams::Meter + ?Sized>(
    world: &World,
    scout: Scout,
    holder: Holder,
    picture: Holder,
    closed: &mut Vec<Patch>,
    meter: &M,
) -> (Patch, bool) {
    let own = world.heard_by(holder);
    closed.extend(own.iter().map(|_| Patch::EMPTY));
    let (mut taken, mut another) = (Patch::EMPTY, false);
    let units = world.units();
    let scouts = units
        .kinds()
        .iter()
        .zip(units.seats())
        .enumerate()
        .filter(|(row, (kind, of))| {
            *row != scout.row
                && **kind == UnitKind::Scout.id()
                && **of == scout.seat.raw()
                && super::is_survey_scout(world, *row)
        })
        .map(|(row, _)| row);
    for mate in scouts {
        meter.rows(1);
        let of_the_group = world
            .party_of(mate)
            .and_then(|party| world.picture_of_party(party))
            == Some(picture);
        let Some(theirs) = world.holder_of_unit_row(mate).filter(|_| of_the_group) else {
            continue;
        };
        let claim = world.sound_claimed(mate);
        another = another || (claim.is_some() && world.is_of_party(mate, scout.party));
        for heard in world.heard_by(theirs) {
            let is_out_to_it = claim == Some(heard.noise);
            if is_out_to_it {
                taken = taken.joined(heard.patch);
            }
            let row = own.binary_search_by_key(&heard.noise, |row| row.noise).ok();
            if let Some((row, heard_here)) = row.and_then(|row| Some((row, own.get(row)?)))
                && let Some(closed) = closed.get_mut(row)
            {
                let shut = if is_out_to_it {
                    heard_here.patch
                } else {
                    heard.looked
                };
                *closed = closed.joined(shut);
            }
        }
    }
    (taken, another)
}

/// A scout asking where to look, and what it knows.
struct Asked<'a> {
    scout: Scout,
    /// Whose hearings it reads.
    holder: Holder,
    /// [`raid_ways`].
    ways: Patch,
    /// The armed enemies seen now.
    threats: &'a [Gun],
    /// The armed ones it remembers.
    guns: &'a [Gun],
    /// What the others of its group leave it ([`what_mates_do`]).
    closed: &'a [Patch],
    taken: Patch,
    another: bool,
}

impl Asked<'_> {
    /// [`next_look`], the guns gathered.
    fn go_on<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        claim: Option<u32>,
        meter: &M,
    ) -> Option<(u32, [Fx; 3])> {
        let kept = claim.and_then(|noise| world.heard_of(self.holder, noise).copied());
        if let Some(heard) = kept.filter(|heard| self.may_go(world, heard)) {
            let to = self.scout.to;
            let on_its_way = heard
                .unlooked()
                .squares()
                .any(|square| middle_of(world, square) == to);
            if on_its_way {
                match self.way(world, to, meter) {
                    Way::Clear(_) if !self.is_late(world, to) => return Some((heard.noise, to)),
                    Way::UnderAGun => give_up(world, self.scout.row, heard.noise),
                    Way::Clear(_) | Way::Shut => {}
                }
            }
        }
        let mut asks = WAYS_ASKED;
        let kept = kept.map(|heard| heard.noise);
        if let Some(noise) = kept
            && let Some(next) = self.soonest(world, |heard| heard.noise == noise, &mut asks, meter)
        {
            return Some(next);
        }
        if self.open(world).next().is_none() || self.is_kept_back(world, meter) {
            return None;
        }
        let mut before: Option<u32> = None;
        while asks > 0 {
            // The freshest of those not asked for yet.
            let last = self
                .open(world)
                .map(|(heard, _)| heard.last)
                .filter(|last| before.is_none_or(|before| *last < before))
                .max()?;
            before = Some(last);
            let next = self.soonest(world, |heard| heard.last == last, &mut asks, meter);
            if next.is_some() {
                return next;
            }
        }
        None
    }

    /// Whether the scout may go to look for `heard`: the patch is tight and off its own
    /// group's raids, and the scout was not being hit while it was heard.
    fn may_go(&self, world: &World, heard: &Heard) -> bool {
        heard.patch.count() <= world.rules().sensing().ear_tight_squares.get()
            && heard.patch.crossed(self.ways).is_empty()
            && !self.was_hit_during(world, heard)
    }

    /// The hearings the scout may go to look for, with the squares of each left to look
    /// at: not looked at as far as the scout knows, and not closed to it by the others
    /// of its group ([`what_mates_do`]). None with no square left.
    fn open<'w>(&'w self, world: &'w World) -> impl Iterator<Item = (&'w Heard, Patch)> + 'w {
        let rows = world.heard_by(self.holder).iter().zip(self.closed);
        rows.map(|(heard, closed)| (heard, heard.unlooked().less(*closed).less(self.taken)))
            .filter(|(heard, open)| !open.is_empty() && self.may_go(world, heard))
    }

    /// Whether the scout was last hit while `heard` was, or within a round of it.
    fn was_hit_during(&self, world: &World, heard: &Heard) -> bool {
        let hit = world.units().arms().get(self.scout.row);
        hit.map(|arms| arms.attacked_at)
            .filter(|at| *at != NEVER_ATTACKED)
            .is_some_and(|at| {
                at.saturating_add(ROUND_TICKS) >= heard.first
                    && at <= heard.last.saturating_add(ROUND_TICKS)
            })
    }

    /// Whether the Stake's ground keeps the scout from a new patch: there is ground
    /// never explored, that the scout could scan, and another of the Stake's scouts is
    /// out to a patch already.
    fn is_kept_back<M: crate::seams::Meter + ?Sized>(&self, world: &World, meter: &M) -> bool {
        meter.rows(1);
        if !self.another {
            return false;
        }
        let party = self.scout.party;
        let known = Known {
            seat: self.scout.seat,
            scout: Some(self.scout.row),
        };
        let mut left = false;
        each_cell(
            world,
            known,
            party,
            self.scout.here,
            Pick::Unexplored,
            &mut |_, point| left = left || !threatened(self.threats, point),
        );
        left
    }

    /// Of the open squares of the hearings `wanted` that the scout may go to, the middle
    /// of the one it walks to soonest by a clear way and could be home from before the
    /// Lull, with the noise it goes for. Each way asked for is one off `asks`.
    fn soonest<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        wanted: impl Fn(&Heard) -> bool,
        asks: &mut u32,
        meter: &M,
    ) -> Option<(u32, [Fx; 3])> {
        let Scout { seat, here, .. } = self.scout;
        let [x, y] = column_of(here);
        let start = world.surface().node_of(x, y)?;
        // The squares left to ask the way to.
        let mut left = Patch::EMPTY;
        for (heard, open) in self.open(world) {
            meter.rows(1);
            if wanted(heard) {
                left = left.joined(open);
            }
        }
        while *asks > 0 && !left.is_empty() {
            let next = world.with_scratch(|world, scratch| {
                let graph = world.graph(seat)?;
                let before = crate::targeting::popped(scratch);
                scratch.clear_places();
                for square in left.squares() {
                    let at = middle_of(world, square);
                    let [x, y] = column_of(at);
                    if !self.is_under_a_gun(at)
                        && let Some(node) = graph.surface.node_of(x, y)
                    {
                        let number = square.raw();
                        // item 62: the key is the square's own number
                        let named = (u64::from(number), u32::from(number));
                        scratch.add_place(&graph, start, node, named);
                    }
                }
                let next = take_soonest(&graph, scratch, start);
                meter.measured(crate::targeting::popped_since(before, scratch));
                u8::try_from(next?).ok().map(Square::from_raw)
            })?;
            *asks = asks.saturating_sub(1);
            left = left.without(next);
            let to = middle_of(world, next);
            let Way::Clear(out) = self.way(world, to, meter) else {
                continue;
            };
            if !self.is_back_in_time(world, to, out, meter) {
                continue;
            }
            // The hearing it is of: where two read the same, whichever.
            let noise = self
                .open(world)
                .filter(|(heard, open)| wanted(heard) && open.holds(next))
                .map(|(heard, _)| (heard.patch, heard.noise))
                .min()
                .map(|(_, noise)| noise)?;
            return Some((noise, to));
        }
        None
    }

    fn is_under_a_gun(&self, at: [Fx; 3]) -> bool {
        threatened(self.threats, at) || threatened(self.guns, at)
    }

    /// The way the scout would be served to `to`.
    fn way<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        to: [Fx; 3],
        meter: &M,
    ) -> Way {
        self.walk(world, (self.scout.here, to), meter, |at| {
            self.is_under_a_gun(at)
        })
    }

    /// The walk served between two places, and whether `meets` says yes to any column
    /// of it.
    fn walk<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        (from, to): ([Fx; 3], [Fx; 3]),
        meter: &M,
        meets: impl Fn([Fx; 3]) -> bool,
    ) -> Way {
        let speed = Speed {
            link_ticks: world.link_ticks(),
            ..Speed::of_kind(world.rules(), UnitKind::Scout)
        };
        let seat = self.scout.seat;
        world.with_scratch(|world, scratch| {
            let nodes = [from, to].map(|at| {
                let [x, y] = column_of(at);
                world.surface().node_of(x, y)
            });
            let (Some(graph), [Some(from), Some(to)]) = (world.graph(seat), nodes) else {
                return Way::Shut;
            };
            let before = crate::targeting::popped(scratch);
            let walked = walk_that_meets(&graph, scratch, (from, to), |node| {
                let (x, y) = graph.surface.coord_of(node);
                meets(world.standing_point([x, y, 0]))
            });
            meter.measured(crate::targeting::popped_since(before, scratch));
            match walked {
                Ok((_, true)) => Way::UnderAGun,
                Ok((walk, false)) => {
                    let clear = ServedWalk {
                        cost: walk.clear,
                        ..walk
                    };
                    match ticks_of(clear, speed) {
                        Ok(Some(ticks)) => Way::Clear(i64::from(ticks)),
                        // No speed walks nowhere, and a walk past a tick count is past
                        // any Push.
                        Ok(None) | Err(_) => Way::Shut,
                    }
                }
                Err(WalkError::NoPath(_)) => Way::Shut,
                Err(WalkError::Stalled { .. }) => {
                    scratch.stalled.bump();
                    Way::Shut
                }
            }
        })
    }

    /// Whether the scout, at `to` after `out` ticks, could walk home from there before
    /// the Lull, with the slack a list's walk takes ([`super::list_leaves_time`]).
    fn is_back_in_time<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        to: [Fx; 3],
        out: i64,
        meter: &M,
    ) -> bool {
        let back = match world.home_place(self.scout.row) {
            None => 0,
            Some(home) => match self.walk(world, (to, home), meter, |_| false) {
                Way::Clear(back) => back,
                Way::UnderAGun | Way::Shut => return false,
            },
        };
        out.saturating_add(back).saturating_add(slack(world)) < i64::from(ticks_left(world))
    }

    /// Whether the scout on its way to `to` could no longer be home from it before the
    /// Lull, however straight it went.
    fn is_late(&self, world: &World, to: [Fx; 3]) -> bool {
        let out = bound_ticks(world, self.scout.here, to);
        let back = world
            .home_place(self.scout.row)
            .map_or(0, |home| bound_ticks(world, to, home));
        out.saturating_add(back).saturating_add(slack(world)) >= i64::from(ticks_left(world))
    }
}

/// The slack of a trip there and back.
fn slack(world: &World) -> i64 {
    2 * i64::from(world.decision_ticks()) * i64::from(REPRICE_DECISIONS)
        + 2 * i64::from(world.link_ticks())
}

/// The squares that hold, or lie beside, the way of a raid the group whose picture is
/// `picture` has out ([`crate::attack::raids_of`]): what fires there is most likely the
/// raid. Those whose middle is within one square's side of the straight line from where
/// the raid gathers to what it goes after, its two ends among it.
fn raid_ways(world: &World, picture: Holder) -> Patch {
    let grid = world.rules().squares();
    let mut ways = Patch::EMPTY;
    for (from, to) in crate::attack::raids_of(world, picture) {
        let ends = (column_of(from), column_of(to));
        for square in Square::all() {
            let (x, y) = grid.middle(square);
            if is_beside([x, y], ends, grid.side()) {
                ways = ways.joined(Patch::only(square));
            }
        }
    }
    ways
}

/// Whether `at` is within `reach` columns of the straight line between two columns.
fn is_beside(at: [i32; 2], (from, to): ([i32; 2], [i32; 2]), reach: i32) -> bool {
    // Columns of the map, inside `i16`: every product here is inside an `i64`.
    let less = |a: [i32; 2], b: [i32; 2]| {
        let [ax, ay] = a.map(i64::from);
        let [bx, by] = b.map(i64::from);
        [ax - bx, ay - by]
    };
    let dot = |[ax, ay]: [i64; 2], [bx, by]: [i64; 2]| ax * bx + ay * by;
    let (line, off) = (less(to, from), less(at, from));
    let (long, along) = (dot(line, line), dot(off, line));
    let near = i64::from(reach) * i64::from(reach);
    if along <= 0 {
        return dot(off, off) <= near;
    }
    if along >= long {
        let past = less(at, to);
        return dot(past, past) <= near;
    }
    let ([lx, ly], [ox, oy]) = (line, off);
    let across = lx * oy - ly * ox;
    // The square of a cross product of two such differences passes an `i64` on no map.
    across.saturating_mul(across) <= near.saturating_mul(long)
}

/// The squares where guns were heard over more ground than a scout is sent to, that
/// `scout` knows of nobody having looked at and that are off its group's raids; `None`
/// where there are none.
pub(super) fn loud_ground<M: crate::seams::Meter + ?Sized>(
    world: &World,
    scout: Scout,
    meter: &M,
) -> Option<Patch> {
    if !goes_out(world, scout.row) {
        return None;
    }
    let holder = world.holder_of_unit_row(scout.row)?;
    let tight = world.rules().sensing().ear_tight_squares.get();
    let mut loud = Patch::EMPTY;
    for heard in world.heard_by(holder) {
        meter.rows(1);
        if heard.patch.count() > tight {
            loud = loud.joined(heard.unlooked());
        }
    }
    if loud.is_empty() {
        return None;
    }
    let picture = world.picture_of_party(scout.party)?;
    Some(loud.less(raid_ways(world, picture))).filter(|loud| !loud.is_empty())
}
