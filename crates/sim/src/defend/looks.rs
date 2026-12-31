// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A guard goes to look where guns were heard (M8's `ears4`;
//! `docs/design/sensing.md`, section 3.6).
//!
//! A Defend Stake whose `look_at_gunfire` is on sends one guard, once for each noise, to
//! the middle of the nearest square of a tight patch and home again. It is off unless
//! written.
//!
//! * **Who.** The living guard of the lowest id that stands at its Stake unhurt, while
//!   the Stake has no quarry and no commander to escort, none of its guards is out to
//!   look, and another unhurt one stays inside its sphere.
//! * **How far.** As `pursue` says ([`limit_of`]): inside the engagement radius, inside
//!   the sphere, or `defend.look_past_sphere_voxels` past it. Every column of the way
//!   there and home lies within that, and none under a gun the Stake's group knows of.
//! * **Once.** The noise is done with for that Stake as the guard is sent, and as the
//!   way there is refused ([`crate::ears::Done`]), so no two guards take turns at one.
//! * **Home.** The guard turns back once it has seen the square's middle, and at once
//!   where it is hurt, its Stake has a quarry, or the way on is not one it may walk by
//!   what it knows now ([`may_go_on`]).
//!
//! It fires as any guard does: at what it sees inside the engagement zone.
//!
//! # What it costs
//!
//! One Stake of the match asks on a decision tick ([`send_one`]), beside the scouts' one
//! question ([`World::deal_walks`]): the seat is told by the tick alone, so no seat
//! learns from its wait what another does. A question is one walk there and one home, and
//! the noise it was for is never asked after again by that Stake.

use super::{
    DefendRow, Post, damaged, escorted, for_each_known_threat_metered, orders_of, post_of,
};
use crate::air::{Patch, Square};
use crate::attack::Party;
use crate::ears::Leg;
use crate::math::fixed::{Fx, Sq};
use crate::pathing::Speed;
use crate::picture::Holder;
use crate::survey::sounds::{self, Gun};
use crate::tables::{BeaconId, NO_QUARRY, Pursue, SeatId, UnitKind};
use crate::targeting::column_of;
use crate::world::World;

/// How far from its Stake a guard goes to look, by its Stake's `pursue`.
fn limit_of(world: &World, row: &DefendRow, post: &Post) -> Sq {
    let radius = match row.settings.pursue_reading() {
        Pursue::Never | Pursue::Unset => post.engage,
        Pursue::SphereEdge => post.sphere,
        Pursue::WhileInReach => post
            .sphere
            // E7: cannot miss: the rules table checked at load that the largest sphere and
            // this are a voxel length
            .saturating_add(Fx::from_voxels(world.rules().look_past_sphere_voxels())),
    };
    Sq::of_radius(radius)
}

/// Where a guard of `seat` stands in the middle of `square`, by the ground it was told of.
fn middle_of(world: &World, seat: SeatId, square: Square) -> [Fx; 3] {
    let (x, y) = world.rules().squares().middle(square);
    world.told_point(seat, [x, y])
}

/// The first thing after the quarries are chosen, on a decision tick: each guard out to
/// look goes on or turns back, and one Stake may send one.
pub(super) fn update(world: &mut World) {
    if !world.is_decision_tick() {
        return;
    }
    for row in 0..crate::math::index::row(world.units().len()) {
        if let Some(leg) = world.leg_of(row)
            && !may_go_on(world, row, leg)
        {
            world.set_leg(row, None);
        }
    }
    send_one(world);
}

/// Whether the unit in `row` is a guard whose orders let it be out to look: its Stake's,
/// or the ones it left with where the Stake's have changed since ([`crate::kept`]).
pub(crate) fn goes_to_look(world: &World, row: usize) -> bool {
    let units = world.units();
    units.kinds().get(row) == Some(&UnitKind::Raider.id())
        && units.hit_points().get(row).is_some_and(|hp| hp.is_alive())
        && units.retreats().get(row).is_some_and(|to| !to.is_some())
        && units
            .homes()
            .get(row)
            .is_some_and(|home| crate::power::beacon_is_live(world, *home))
        && world
            .party_of(row)
            .and_then(|party| orders_of(world, party))
            .is_some_and(|(orders, _)| orders.settings.looks)
}

/// Whether the guard in `row`, out on `leg`, goes on: by its orders, unhurt, with no
/// quarry, in time to be home before the Lull, and by a way that is there and that it may
/// walk by the guns it knows now and as far as its orders let it.
fn may_go_on(world: &mut World, row: usize, leg: Leg) -> bool {
    let party = world.party_of(row);
    let Some((orders, post)) = party.and_then(|party| orders_of(world, party)) else {
        return false;
    };
    let (Some(here), Some(eyes), Ok(unit)) = (
        world.units().positions().get(row).copied(),
        world.holder_of_unit_row(row),
        u32::try_from(row),
    ) else {
        return false;
    };
    let to = middle_of(world, post.seat, leg.square);
    if !goes_to_look(world, row)
        || orders.quarry != NO_QUARRY
        || damaged(world, unit)
        || !joins(world, post.seat, here, to)
        || is_late(world, row, (here, to))
    {
        return false;
    }
    let limit = limit_of(world, &orders, &post);
    with_the_guns(world, eyes, |world, guns| {
        let router = world.router();
        let cursor = crate::math::index::row(router.route_cursor(unit));
        // E7: rule: a route walked to its end has none of it left
        let left = router.route(unit).get(cursor..).unwrap_or(&[]);
        let mut way = left.iter().map(|node| {
            let (x, y) = world.surface().coord_of(*node);
            world.told_point(post.seat, [x, y])
        });
        !is_shut(&post, limit, guns, to) && !way.any(|at| is_shut(&post, limit, guns, at))
    })
}

/// Whether a guard of `post` may not stand at `at`: past `limit` from its Stake, or under
/// a gun of `guns`.
fn is_shut(post: &Post, limit: Sq, guns: &[Gun], at: [Fx; 3]) -> bool {
    Sq::between(at, post.centre) > limit || crate::survey::threatened(guns, at)
}

/// Ask `ask` with the guns `eyes` remembers, and the armed enemies it sees now.
fn with_the_guns<T>(
    world: &mut World,
    eyes: Holder,
    ask: impl FnOnce(&mut World, &[Gun]) -> T,
) -> T {
    let mut guns = world.take_gun_scratch();
    sounds::remembered_guns(world, eyes, &mut guns);
    for_each_known_threat_metered(world, eyes, &(), |known| {
        guns.push((known.at, Sq::of_radius(known.weapon.range())));
    });
    let answer = ask(world, &guns);
    world.put_gun_scratch(guns);
    answer
}

fn joins(world: &World, seat: SeatId, from: [Fx; 3], to: [Fx; 3]) -> bool {
    world
        .graph(seat)
        .is_some_and(|graph| graph.joins(column_of(from), column_of(to)))
}

/// Whether the guard in `row` could not go and be home before the Lull, however straight
/// it went.
fn is_late(world: &World, row: usize, (here, to): ([Fx; 3], [Fx; 3])) -> bool {
    let ticks = |from, to| crate::survey::bound_ticks_of(world, UnitKind::Raider, from, to);
    let back = world.home_place(row).map_or(0, |home| ticks(to, home));
    !leaves_time(world, ticks(here, to).saturating_add(back))
}

/// Whether a trip of `ticks` is over before the Lull, with the slack a scout's takes.
fn leaves_time(world: &World, ticks: i64) -> bool {
    ticks.saturating_add(sounds::slack(world)) < i64::from(crate::survey::ticks_left(world))
}

/// Who would go to look, and where: what [`send_one`] prices.
#[derive(Clone, Copy, Debug)]
struct Question {
    stake: BeaconId,
    post: Post,
    limit: Sq,
    /// The guard's unit row, and where it stands.
    guard: (usize, [Fx; 3]),
    leg: Leg,
}

/// One Stake of the match sends a guard to look, or finds that it cannot. The seats have
/// their turns by the tick alone, and at its turn a seat's Stakes that look have theirs
/// likewise: the first of them, from that one on, with somewhere to send somebody asks.
fn send_one(world: &mut World) {
    let seats = world.seats().len();
    let turn = world
        .tick()
        .raw()
        .checked_div(world.decision_ticks())
        .and_then(|decision| Some((decision.checked_rem(seats)?, decision.checked_div(seats)?)));
    // E7: rule: a world with no seats has no turns
    let Some((seat, round)) = turn else {
        return;
    };
    let looks = |world: &World, row: &DefendRow| {
        row.settings.looks
            && post_of(world, row).is_some_and(|post| u32::from(post.seat.raw()) == seat)
    };
    let rows = world.defend().rows().len();
    let stakes = (0..rows)
        .filter(|at| {
            world
                .defend()
                .rows()
                .get(*at)
                .is_some_and(|row| looks(world, row))
        })
        .count();
    let round = crate::math::index::row(round);
    let Some(first) = round.checked_rem(stakes) else {
        return;
    };
    for place in 0..stakes {
        let nth = first.saturating_add(place).checked_rem(stakes);
        let of_those = world.defend().rows().iter().filter(|row| looks(world, row));
        let row = nth.and_then(|nth| of_those.copied().nth(nth));
        if let Some(asked) = row.and_then(|row| question_of(world, row)) {
            // Done with either way: a noise it was refused is not priced again.
            world.done_with(asked.stake, asked.leg.noise);
            if is_there_and_back(world, &asked) {
                world.set_leg(asked.guard.0, Some(asked.leg));
            }
            return;
        }
    }
}

/// Whom the Stake of `row` would send to look, and to what: of the noises its group knows
/// a place for, that it is not done with and that has a square a guard may stand in, the
/// one heard last.
fn question_of(world: &mut World, row: DefendRow) -> Option<Question> {
    let post = post_of(world, &row)?;
    let stake = row.beacon;
    if row.quarry != NO_QUARRY
        || !crate::power::beacon_is_live(world, stake)
        || escorted(world, &row, &post).is_some()
    {
        return None;
    }
    let eyes = world.picture_of_beacon(stake)?;
    let limit = limit_of(world, &row, &post);
    let tight = world.rules().sensing().ear_tight_squares.get();
    let near = |world: &World, open: Patch| {
        open.squares().fold(Patch::EMPTY, |near, square| {
            let at = middle_of(world, post.seat, square);
            if Sq::between(at, post.centre) <= limit {
                near.joined(Patch::only(square))
            } else {
                near
            }
        })
    };
    let is_new = |world: &World, heard: &crate::ears::Heard| {
        heard.patch.count() <= tight && !world.is_done_with(stake, heard.noise)
    };
    // Most ticks there is nothing: that is told before anything else is read.
    let any = world
        .heard_by(eyes)
        .iter()
        .any(|heard| is_new(world, heard) && !near(world, heard.unlooked()).is_empty());
    if !any {
        return None;
    }
    let guard = guard_to_send(world, stake, &post)?;
    let ways = sounds::raid_ways(world, eyes);
    let leg = with_the_guns(world, eyes, |world, guns| {
        let heard = world.heard_by(eyes).iter();
        heard
            .filter(|heard| is_new(world, heard) && heard.patch.crossed(ways).is_empty())
            .filter_map(|heard| {
                let open = near(world, heard.unlooked()).squares();
                let square = open
                    .map(|square| (square, middle_of(world, post.seat, square)))
                    .filter(|(_, at)| !crate::survey::threatened(guns, *at))
                    // item 62: ends in the square's own number
                    .min_by_key(|(square, at)| (Sq::between(*at, guard.1), square.raw()))
                    .map(|(square, _)| square)?;
                Some((heard, square))
            })
            // item 62: ends in the noise's number, which a picture holds once
            .min_by_key(|(heard, _)| (core::cmp::Reverse(heard.last), heard.patch, heard.noise))
            .map(|(heard, square)| Leg {
                noise: heard.noise,
                square,
            })
    })?;
    Some(Question {
        stake,
        post,
        limit,
        guard,
        leg,
    })
}

/// The guard that would go from `stake`, its unit row and where it stands: the one of the
/// lowest id that is at its Stake, unhurt and not on its way to be mended. `None` where
/// another of the Stake's is out, or where none would stay.
fn guard_to_send(world: &World, stake: BeaconId, post: &Post) -> Option<(usize, [Fx; 3])> {
    let units = world.units();
    let (mut sent, mut at_home) = (None, 0_u32);
    for (row, home) in units.homes().iter().enumerate() {
        if *home != stake {
            continue;
        }
        if world.leg_of(row).is_some() {
            return None;
        }
        let is_whole = u32::try_from(row).is_ok_and(|unit| !damaged(world, unit));
        let stands = units.positions().get(row).copied().filter(|at| {
            is_whole
                && goes_to_look(world, row)
                && world.is_of_party(row, Party::Stake(stake))
                && world.stake_stood_at(row) == Some(stake)
                && Sq::between(*at, post.centre) <= Sq::of_radius(post.sphere)
        });
        let (Some(at), Some(id)) = (stands, units.ids().get(row).copied()) else {
            continue;
        };
        at_home = at_home.saturating_add(1);
        if sent.is_none_or(|(held, _, _)| id < held) {
            sent = Some((id, row, at));
        }
    }
    sent.filter(|_| at_home > 1).map(|(_, row, at)| (row, at))
}

/// Whether the guard walks there and home by a way it may walk, in time for the Lull.
fn is_there_and_back(world: &mut World, asked: &Question) -> bool {
    let (row, here) = asked.guard;
    let to = middle_of(world, asked.post.seat, asked.leg.square);
    let Some(home) = world.home_place(row) else {
        return false;
    };
    if !joins(world, asked.post.seat, here, to) || is_late(world, row, (here, to)) {
        return false;
    }
    let Some(eyes) = world.picture_of_beacon(asked.stake) else {
        return false;
    };
    let seat = asked.post.seat;
    let speed = Speed {
        link_ticks: world.link_ticks(),
        ..Speed::of_kind(world.rules(), UnitKind::Raider)
    };
    let trip = with_the_guns(world, eyes, |world, guns| {
        let shut = |at| is_shut(&asked.post, asked.limit, guns, at);
        let mut ticks = |ends| {
            let (walk, _) = sounds::served_walk(world, seat, ends, &shut, &());
            sounds::ticks_of_walk(walk?.0, speed).map(i64::from)
        };
        Some(ticks((here, to))?.saturating_add(ticks((to, home))?))
    });
    trip.is_some_and(|trip| leaves_time(world, trip))
}

/// The guard in `unit` goes on to where it was sent to look: `false` where it was not.
pub(super) fn walk_on(world: &mut World, unit: u32, seat: SeatId) -> bool {
    let row = crate::math::index::row(unit);
    let Some(leg) = world.leg_of(row) else {
        return false;
    };
    if damaged(world, unit) {
        world.set_leg(row, None);
        return false;
    }
    let to = middle_of(world, seat, leg.square);
    super::steer(world, unit, to);
    true
}

/// Each guard out to look that stands in the middle of its square, or sees it, has looked
/// at it and goes home. What it sees it sees of the true ground, with its own eyes.
pub(crate) fn look_about(world: &mut World) {
    for row in 0..crate::math::index::row(world.units().len()) {
        let Some(leg) = world.leg_of(row) else {
            continue;
        };
        let Some(sensor) = world.unit_sensor(row) else {
            continue;
        };
        let seen = sounds::seen_of(world, &sensor, Patch::only(leg.square));
        if seen.is_empty() {
            continue;
        }
        if let Some(holder) = world.holder_of_unit_row(row) {
            world.looked_at(holder, seen);
        }
        world.set_leg(row, None);
    }
}
