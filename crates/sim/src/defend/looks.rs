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
//!   the Stake has no quarry and no commander to escort, it has sent none that is not
//!   back in touch, and another unhurt one stays inside its sphere.
//! * **How far.** As `pursue` says ([`reach_of`]): inside the engagement radius, inside
//!   the sphere, or `defend.look_past_sphere_voxels` past it. Every column of the way
//!   there and home lies within that, and none, as it leaves, under a gun the Stake's
//!   group knows of.
//! * **Once.** The noise is done with for that Stake as the guard is sent, and as a way
//!   or a place there is refused ([`crate::ears::Done`]), so no two guards take turns at
//!   one.
//! * **Home.** The guard turns back once it has seen the square's middle, and at once
//!   where it is hurt or the way on is not one it may walk by what it knows now
//!   ([`may_go_on`]). In touch it is called back by its Stake's quarry and by a commander
//!   to escort. Out of touch it has heard of neither, and turns only for a quarry it sees
//!   itself.
//! * **Out.** Its Stake takes it to be out until it is back in touch ([`is_back`]),
//!   whatever it did out there, and by the Stake that sent it: one that has another home
//!   since holds nobody up there.
//!
//! It fires as any guard does: at what it sees inside the engagement zone.
//!
//! # What it costs
//!
//! One Stake of the match asks on a decision tick ([`send_one`]), beside the scouts' one
//! question ([`World::deal_walks`]): the seat is told by the tick alone, so no seat
//! learns from its wait what another does. A Stake with a noise to look at and a guard to
//! send has the turn, whatever comes of it, and is done with every noise it refused in
//! it: one on its own raid's way, or with every square under a gun its group knows of.
//! So no noise is weighed twice.
//!
//! A question is one walk there and one home. Before each, a search of the abstract graph
//! among the clusters no farther off than the guard may go tells whether there is a way
//! at all, so a square behind a cliff costs those clusters and not the map. The walk
//! itself is then the router's own, over the whole graph, as the guard will walk it: it
//! looks no farther than ways as cheap as the one found.
//!
//! The guns a picture remembers are gathered once a tick ([`LookScratch`]), however many
//! guards and Stakes ask by it. Of the armed enemies seen at that moment, only one whose
//! gun reaches the way is asked a line of sight for, and a guard out of touch looks with
//! its own eyes alone ([`World::holder_sees_metered`]).

use super::{DefendRow, Post, damaged, escorted, for_each_known_threat_where, orders_of, post_of};
use crate::air::{Patch, Square};
use crate::attack::Party;
use crate::ears::{Heard, Leg};
use crate::math::fixed::{Fx, Sq};
use crate::pathing::Speed;
use crate::pathing::estimate::is_joined_within;
use crate::pathing::ways::{Closed, close_all_past, words_of};
use crate::picture::Holder;
use crate::reserved::Reserved;
use crate::survey::sounds::{self, Gun};
use crate::tables::{BeaconId, NO_QUARRY, Pursue, SeatId, UnitKind};
use crate::targeting::column_of;
use crate::world::World;

/// How far from its Stake a guard goes to look, by its Stake's `pursue`.
fn reach_of(world: &World, row: &DefendRow, post: &Post) -> Fx {
    match row.settings.pursue_reading() {
        Pursue::Never | Pursue::Unset => post.engage,
        Pursue::SphereEdge => post.sphere,
        Pursue::WhileInReach => post
            .sphere
            // E7: cannot miss: the rules table checked at load that the largest sphere and
            // this are a voxel length
            .saturating_add(Fx::from_voxels(world.rules().look_past_sphere_voxels())),
    }
}

/// Where a guard of `seat` stands in the middle of `square`, by the ground it was told of.
fn middle_of(world: &World, seat: SeatId, square: Square) -> [Fx; 3] {
    let (x, y) = world.rules().squares().middle(square);
    world.told_point(seat, [x, y])
}

/// What the guards out to look and the Stake whose turn it is are asked with. Scratch,
/// empty between ticks: never hashed or saved.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct LookScratch {
    /// The unit rows of the guards still to be asked whether they go on.
    out: Reserved<usize>,
    /// Whose guns `guns` are.
    armed: Option<Holder>,
    /// The guns that holder remembers.
    guns: Reserved<Gun>,
    /// The borders of the clusters farther off than a guard may go.
    past: Reserved<u64>,
    /// How often guns were gathered since the world was made.
    #[cfg(test)]
    gathered: u32,
}

impl LookScratch {
    /// The scratch of a world of `units` unit rows and `borders` borders, whose holders
    /// each know of `guns` guns at the most.
    pub(crate) fn with_room(units: usize, guns: usize, borders: u32) -> LookScratch {
        LookScratch {
            out: Reserved::with_capacity(units),
            guns: Reserved::with_capacity(guns),
            past: Reserved::with_capacity(words_of(borders)),
            ..LookScratch::default()
        }
    }

    pub(crate) fn clear(&mut self) {
        self.out.clear();
        self.armed = None;
        self.guns.clear();
        self.past.clear();
    }

    /// The guns `eyes` remembers, gathered where the last asked for were another's.
    fn guns_of(&mut self, world: &World, eyes: Holder) -> &[Gun] {
        if self.armed != Some(eyes) {
            self.armed = Some(eyes);
            self.guns.clear();
            sounds::remembered_guns(world, eyes, &mut self.guns);
            #[cfg(test)]
            {
                self.gathered = self.gathered.saturating_add(1);
            }
        }
        &self.guns
    }

    /// The guns `asker` goes by: those its group remembers, and the armed enemies it sees
    /// now that reach any place its guard may go.
    fn arm(&mut self, world: &World, asker: &Asker) {
        self.guns_of(world, asker.eyes);
        let (centre, reach) = (asker.post.centre, asker.reach);
        let near = |at, range: Fx| {
            // E7: cannot miss: two lengths of the map
            Sq::between(at, centre) <= Sq::of_radius(reach.saturating_add(range))
        };
        let guns = &mut self.guns;
        for_each_known_threat_where(world, asker.eyes, near, |known| {
            guns.push((known.at, Sq::of_radius(known.weapon.range())));
        });
        // No longer what its group remembers alone.
        self.armed = None;
    }
}

/// The first thing after the quarries are chosen, on a decision tick: each guard out to
/// look goes on or turns back, and one Stake may send one.
pub(super) fn update(world: &mut World) {
    if !world.is_decision_tick() {
        return;
    }
    let mut scratch = world.take_look_scratch();
    let going = world.guards_out().filter(|(_, leg)| !leg.is_over);
    scratch.out.extend(going.map(|(row, _)| row));
    let asker = whose_turn(world);
    // Those that know what one of them does are asked together, and those that know what
    // the Stake whose turn it is does last, so its guns are gathered once for all.
    let last = asker.map(|asker| asker.eyes);
    let next = |world: &World, scratch: &LookScratch| {
        let others = |row: &&usize| world.holder_of_unit_row(**row) != last;
        let next = scratch.out.iter().find(others);
        next.or(scratch.out.first()).copied()
    };
    while let Some(row) = next(world, &scratch) {
        let eyes = world.holder_of_unit_row(row);
        let mut at: usize = 0;
        while let Some(row) = scratch.out.get(at).copied() {
            if world.holder_of_unit_row(row) != eyes {
                at = at.saturating_add(1);
                continue;
            }
            scratch.out.remove(at);
            if !may_go_on(world, &mut scratch, row) {
                turn_back(world, row);
            }
        }
    }
    if let Some(asker) = asker {
        send_one(world, &mut scratch, &asker);
    }
    world.put_look_scratch(scratch);
}

/// Whether the guard in `row`, out on `leg`, is back in touch: it stands at a Stake of the
/// group of the one that sent it, or, where that one is not its home any more, at any.
fn is_back(world: &World, row: usize, leg: &Leg) -> bool {
    let is_homed = world.units().homes().get(row) == Some(&leg.sender);
    world.touched_by(row).is_some_and(|picture| {
        !is_homed
            || world
                .picture_of_beacon(leg.sender)
                .is_none_or(|of| of == picture)
    })
}

/// Whether the unit in `row` is a guard out to look, there or on its way home, that is out
/// of touch.
pub(super) fn is_out_of_touch(world: &World, row: usize) -> bool {
    world
        .leg_of(row)
        .is_some_and(|leg| !is_back(world, row, &leg))
}

/// The guard in `row` looks no longer, where it was out to: it is out until it is back in
/// touch.
pub(crate) fn turn_back(world: &mut World, row: usize) {
    if let Some(leg) = world.leg_of(row) {
        let left = Leg {
            is_over: true,
            ..leg
        };
        let is_back = is_back(world, row, &leg);
        world.set_leg(row, (!is_back).then_some(left));
    }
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

/// Whether the guard in `row`, out to look, goes on: by its orders, unhurt, in time to be
/// home before the Lull, and by a way that is there and that it may walk by the guns it
/// knows now and as far as its orders let it; and, in touch, with no quarry and no
/// commander to escort.
fn may_go_on(world: &World, scratch: &mut LookScratch, row: usize) -> bool {
    let party = world.party_of(row);
    let Some((orders, post)) = party.and_then(|party| orders_of(world, party)) else {
        return false;
    };
    let (Some(leg), Some(here), Some(eyes), Ok(unit)) = (
        world.leg_of(row),
        world.units().positions().get(row).copied(),
        world.holder_of_unit_row(row),
        u32::try_from(row),
    ) else {
        return false;
    };
    let is_called = || orders.quarry != NO_QUARRY || escorted(world, &orders, &post).is_some();
    let to = middle_of(world, post.seat, leg.square);
    if !goes_to_look(world, row)
        || (!is_out_of_touch(world, row) && is_called())
        || damaged(world, unit)
        || !joins(world, post.seat, here, to)
        || is_late(world, row, (here, to))
    {
        return false;
    }
    let limit = Sq::of_radius(reach_of(world, &orders, &post));
    let guns = scratch.guns_of(world, eyes);
    let router = world.router();
    let cursor = crate::math::index::row(router.route_cursor(unit));
    // E7: rule: a route walked to its end has none of it left
    let left = router.route(unit).get(cursor..).unwrap_or(&[]);
    let way = || {
        let rest = left.iter().map(|node| {
            let (x, y) = world.surface().coord_of(*node);
            world.told_point(post.seat, [x, y])
        });
        rest.chain([to])
    };
    let mut around = (column_of(to), column_of(to));
    for at in way() {
        if is_shut(&post, limit, guns, at) {
            return false;
        }
        let ([lx, ly], [hx, hy], [x, y]) = (around.0, around.1, column_of(at));
        around = ([lx.min(x), ly.min(y)], [hx.max(x), hy.max(y)]);
    }
    // Of the armed enemies it may see now, only one that reaches a place on the way is
    // worth a line of sight, and one farther off than its range from the box round the
    // way reaches none.
    let reaches = |at: [Fx; 3], range: Fx| {
        let gun = [(at, Sq::of_radius(range))];
        sounds::may_reach(at, Sq::of_radius(range), around)
            && way().any(|place| crate::survey::threatened(&gun, place))
    };
    let mut is_under_one = false;
    for_each_known_threat_where(world, eyes, reaches, |_| is_under_one = true);
    !is_under_one
}

/// Whether a guard of `post` may not stand at `at`: past `limit` from its Stake, or under
/// a gun of `guns`.
fn is_shut(post: &Post, limit: Sq, guns: &[Gun], at: [Fx; 3]) -> bool {
    Sq::between(at, post.centre) > limit || crate::survey::threatened(guns, at)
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

/// A Stake with a noise to look at and a guard to send.
#[derive(Clone, Copy, Debug)]
struct Asker {
    stake: BeaconId,
    post: Post,
    /// How far from its Stake its guard may go, and the square of that.
    reach: Fx,
    limit: Sq,
    /// The picture it goes by.
    eyes: Holder,
    /// The guard's unit row, and where it stands.
    guard: (usize, [Fx; 3]),
}

/// The Stake that asks on this decision tick. The seats have their turns by the tick
/// alone, and at its turn a seat's Stakes that look have theirs likewise: the first of
/// them, from that one on, with somewhere to send somebody.
fn whose_turn(world: &World) -> Option<Asker> {
    let seats = world.seats().len();
    let decision = world.tick().raw().checked_div(world.decision_ticks())?;
    // E7: rule: a world with no seats has no turns
    let (seat, round) = (decision.checked_rem(seats)?, decision.checked_div(seats)?);
    let looks = |row: &&DefendRow| {
        row.settings.looks
            && post_of(world, row).is_some_and(|post| u32::from(post.seat.raw()) == seat)
    };
    let of_those = || world.defend().rows().iter().filter(looks);
    let stakes = of_those().count();
    let first = crate::math::index::row(round).checked_rem(stakes)?;
    let from_it = of_those().skip(first).chain(of_those().take(first));
    from_it.into_iter().find_map(|row| asker_of(world, row))
}

/// The Stake of `row` as one that asks, where it has a noise to look at and a guard to
/// send. Most ticks it has none, which is told before anything is weighed.
fn asker_of(world: &World, row: &DefendRow) -> Option<Asker> {
    let post = post_of(world, row)?;
    let stake = row.beacon;
    if row.quarry != NO_QUARRY || escorted(world, row, &post).is_some() {
        return None;
    }
    let eyes = world.picture_of_beacon(stake)?;
    let reach = reach_of(world, row, &post);
    let limit = Sq::of_radius(reach);
    let mut heard = world.heard_by(eyes).iter();
    if !heard.any(|heard| !squares_to_see(world, (stake, &post, limit), heard).is_empty()) {
        return None;
    }
    Some(Asker {
        stake,
        post,
        reach,
        limit,
        eyes,
        guard: guard_to_send(world, stake, &post)?,
    })
}

/// The squares of `heard` that a guard of `post` might be sent to: those nobody has looked
/// at whose middle lies within `limit`, where its patch is tight and the Stake is not done
/// with its noise.
fn squares_to_see(
    world: &World,
    (stake, post, limit): (BeaconId, &Post, Sq),
    heard: &Heard,
) -> Patch {
    if heard.patch.count() > world.rules().sensing().ear_tight_squares.get()
        || world.is_done_with(stake, heard.noise)
    {
        return Patch::EMPTY;
    }
    let squares = heard.unlooked().squares();
    squares.fold(Patch::EMPTY, |near, square| {
        let at = middle_of(world, post.seat, square);
        if Sq::between(at, post.centre) <= limit {
            near.joined(Patch::only(square))
        } else {
            near
        }
    })
}

/// `asker` sends a guard to look, or finds that it cannot. Either way it is done with every
/// noise it weighed and refused, and with the one it chose.
fn send_one(world: &mut World, scratch: &mut LookScratch, asker: &Asker) {
    scratch.arm(world, asker);
    let Some(leg) = noise_to_see(world, scratch, asker) else {
        return;
    };
    // Done with either way: a noise it was refused is not priced again.
    world.done_with(asker.stake, leg.noise);
    if is_there_and_back(world, scratch, asker, leg.square) {
        world.set_leg(asker.guard.0, Some(leg));
    }
}

/// What `asker` would send its guard to: of the noises its group knows a place for, that it
/// is not done with and that has a square a guard may stand in, the one heard last, and the
/// nearest such square of it. It is done with the noises that have none, and with those on
/// the way of its group's own raid.
fn noise_to_see(world: &mut World, scratch: &LookScratch, asker: &Asker) -> Option<Leg> {
    let ways = sounds::raid_ways(world, asker.eyes);
    let mut best = None;
    let mut at: usize = 0;
    while let Some(heard) = world.heard_by(asker.eyes).get(at).copied() {
        at = at.saturating_add(1);
        let to_see = squares_to_see(world, (asker.stake, &asker.post, asker.limit), &heard);
        if to_see.is_empty() {
            continue;
        }
        let guns = &scratch.guns;
        let square = to_see
            .squares()
            .filter(|_| heard.patch.crossed(ways).is_empty())
            .map(|square| (square, middle_of(world, asker.post.seat, square)))
            .filter(|(_, at)| !crate::survey::threatened(guns, *at))
            // item 62: ends in the square's own number
            .min_by_key(|(square, at)| (Sq::between(*at, asker.guard.1), square.raw()))
            .map(|(square, _)| square);
        let Some(square) = square else {
            world.done_with(asker.stake, heard.noise);
            continue;
        };
        // item 62: ends in the noise's number, which a picture holds once
        let rank = (core::cmp::Reverse(heard.last), heard.patch, heard.noise);
        if best.is_none_or(|(held, _)| rank < held) {
            best = Some((rank, square));
        }
    }
    best.map(|((_, _, noise), square)| Leg {
        noise,
        square,
        sender: asker.stake,
        is_over: false,
    })
}

/// The guard that would go from `stake`, its unit row and where it stands: the one of the
/// lowest id that is at its Stake, unhurt and not on its way to be mended. `None` where
/// one the Stake sent is out, or where none would stay.
fn guard_to_send(world: &World, stake: BeaconId, post: &Post) -> Option<(usize, [Fx; 3])> {
    if world.has_a_guard_out(stake) {
        return None;
    }
    let units = world.units();
    let (mut sent, mut at_home) = (None, 0_u32);
    for (row, home) in units.homes().iter().enumerate() {
        if *home != stake || world.leg_of(row).is_some() {
            continue;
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

/// Whether the guard walks to `square` and home by a way it may walk, in time for the Lull.
fn is_there_and_back(
    world: &mut World,
    scratch: &mut LookScratch,
    asker: &Asker,
    square: Square,
) -> bool {
    let (row, here) = asker.guard;
    let (seat, limit) = (asker.post.seat, asker.limit);
    let to = middle_of(world, seat, square);
    let Some(home) = world.home_place(row) else {
        return false;
    };
    if !joins(world, seat, here, to) || is_late(world, row, (here, to)) {
        return false;
    }
    let speed = Speed {
        link_ticks: world.link_ticks(),
        ..Speed::of_kind(world.rules(), UnitKind::Raider)
    };
    let (guns, past) = (&scratch.guns, &mut scratch.past);
    let shut = |at| is_shut(&asker.post, limit, guns, at);
    let mut ticks = |ends| {
        if !is_joined_near(world, past, (seat, asker.post.centre, limit), ends) {
            return None;
        }
        let (walk, _) = sounds::served_walk(world, seat, ends, &shut, &());
        sounds::ticks_of_walk(walk?.0, speed).map(i64::from)
    };
    let there = ticks((here, to));
    let trip = there.and_then(|there| Some(there.saturating_add(ticks((to, home))?)));
    trip.is_some_and(|trip| leaves_time(world, trip))
}

/// Whether there is a way between two places among the clusters that lie within `limit` of
/// `centre`, on the map, by the ground `seat` was told of. Every way that stays within it
/// is among them.
fn is_joined_near(
    world: &mut World,
    past: &mut Reserved<u64>,
    (seat, centre, limit): (SeatId, [Fx; 3], Sq),
    (from, to): ([Fx; 3], [Fx; 3]),
) -> bool {
    let centre = column_of(centre);
    world.with_scratch(|world, scratch| {
        let nodes = [from, to].map(|at| {
            let [x, y] = column_of(at);
            world.surface().node_of(x, y)
        });
        let (Some(graph), [Some(from), Some(to)]) = (world.graph(seat), nodes) else {
            return false;
        };
        close_all_past(graph.clusters, past, |low, high| {
            let off = [0, 1].map(|side: usize| {
                // E7: cannot miss: a column has two sides, and `side` is one of them
                let of = |at: [i32; 2]| at.get(side).copied().map_or(0, i64::from);
                // A column to spare, for where on its own the Stake stands.
                let at = of(centre);
                let off = (of(low) - at).max(at - of(high)) - 1;
                off.max(0)
            });
            let [dx, dy] = off;
            // Columns of the map: two squares of an `i16`, inside an `i64`.
            dx * dx + dy * dy > limit.raw() >> 32
        });
        is_joined_within(&graph, scratch, (from, to), Closed::of(past))
    })
}

/// The guard in `unit` goes on to where it was sent to look: `false` where it was not.
pub(super) fn walk_on(world: &mut World, unit: u32, seat: SeatId) -> bool {
    let row = crate::math::index::row(unit);
    let Some(leg) = world.leg_of(row).filter(|leg| !leg.is_over) else {
        return false;
    };
    if damaged(world, unit) {
        turn_back(world, row);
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
        let Some(leg) = world.leg_of(row).filter(|leg| !leg.is_over) else {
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
        turn_back(world, row);
    }
}

#[cfg(test)]
mod tests {
    //! What a guard's way is held to, by guns put where a test wants them, and how often
    //! and how far anything is searched. The rest is in `tests/guard_ears.rs`.

    use super::{
        Asker, Holder, LookScratch, asker_of, is_joined_near, is_there_and_back, middle_of,
        whose_turn,
    };
    use crate::air::{Patch, Square, Strength};
    use crate::ears::{Heard, Leg, SoundKind};
    use crate::math::fixed::{Fx, Sq};
    use crate::seams::MandateKind;
    use crate::tables::{
        BeaconId, DefendSettings, NO_QUARRY, PRIORITY_NORMAL, Pursue, SeatId, UnitKind,
    };
    use crate::targeting::column_of;
    use crate::{MatchSettings, RulesTable, Runner, World, WorldConfig};

    const OURS: SeatId = SeatId::new(0);
    const NOISE: u32 = 7;

    /// A Defend Stake midway between the cores whose guards go to look, with `guards` of
    /// them, in a Push: the match, the Stake and the guards' rows.
    fn a_post(guards: usize) -> (Runner, BeaconId, Vec<usize>) {
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        let mut world = World::new(&WorldConfig {
            match_seed: 0x00F1_2E00_C0DE_0001,
            seats: 2,
            rules: RulesTable::load(&path).unwrap_or_else(|error| panic!("{error}")),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![600_000],
                round_limit: 1,
                first_round: None,
            },
        })
        .unwrap_or_else(|error| panic!("a world: {error}"));
        let cores = [OURS, SeatId::new(1)].map(|seat| {
            let core = crate::power::core_of(&world, seat);
            let at = core.and_then(|core| crate::defend::live_beacon_at(&world, core));
            column_of(at.unwrap_or_else(|| panic!("a core")))
        });
        let [[ax, ay], [bx, by]] = cores;
        let at = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        let (post, rows) = a_stake(&mut world, at, guards);
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true));
        play(&mut runner, 10);
        (runner, post, rows)
    }

    fn a_stake(world: &mut World, [x, y]: [i32; 2], guards: usize) -> (BeaconId, Vec<usize>) {
        let at = world.standing_point([x, y, 0]);
        let post = world
            .place_beacon_directly(OURS, at, MandateKind::Defend, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        let settings = DefendSettings {
            engagement_pct: 100,
            pursue: Pursue::WhileInReach,
            pickets: 0,
            escort: false,
            looks: true,
        };
        assert!(world.set_defend(post, settings, &[]));
        let rows = (0..guards).map(|_| {
            let guard = world.field_unit(OURS, post, UnitKind::Raider, at);
            let guard = guard.unwrap_or_else(|| panic!("a guard"));
            let row = world.units().row_of(guard);
            row.unwrap_or_else(|_| panic!("a row")).index()
        });
        (post, rows.collect())
    }

    fn play(runner: &mut Runner, ticks: u32) {
        for _ in 0..ticks {
            let stepped = runner.step().unwrap_or_else(|error| panic!("{error}"));
            assert!(stepped.is_some(), "still in the Push");
        }
    }

    fn hear(world: &mut World, holder: Holder, (noise, square): (u32, Square)) {
        let now = world.tick().raw();
        let heard = Heard {
            noise,
            source: square,
            made_by: SoundKind::Gunfire,
            sounds_like: SoundKind::Gunfire,
            strength: Strength::Clear,
            patch: Patch::only(square),
            first: now,
            last: now,
            told: now,
            announced: false,
            looked: Patch::EMPTY,
            handed: false,
        };
        world.hear_directly(holder, heard);
    }

    fn voxels(count: i16) -> Sq {
        Sq::of_radius(Fx::from_voxels(count))
    }

    /// A square some way past the sphere of the Stake at `centre` that a guard may walk
    /// to and home from, with nothing in its way.
    fn a_square(world: &mut World, asker: &Asker) -> Square {
        let mut scratch = armed(asker, &[]);
        Square::all()
            .find(|square| {
                let off = Sq::between(middle_of(world, OURS, *square), asker.post.centre);
                off > voxels(34)
                    && off < voxels(44)
                    && is_there_and_back(world, &mut scratch, asker, *square)
            })
            .unwrap_or_else(|| panic!("a square"))
    }

    /// The Stake `post` as one that asks.
    fn asker(world: &mut World, post: BeaconId) -> Asker {
        let eyes = world.picture_of_beacon(post);
        let eyes = eyes.unwrap_or_else(|| panic!("a picture"));
        let row = world.defend().row_of(post).copied();
        let row = row.unwrap_or_else(|| panic!("a Defend Stake"));
        let square = Square::all().find(|square| {
            let off = middle_of(world, OURS, *square);
            row_centre(world, post).is_some_and(|at| Sq::between(off, at) < voxels(30))
        });
        let square = square.unwrap_or_else(|| panic!("a square"));
        hear(world, eyes, (NOISE + 1, square));
        asker_of(world, &row).unwrap_or_else(|| panic!("it asks"))
    }

    fn row_centre(world: &World, post: BeaconId) -> Option<[Fx; 3]> {
        crate::defend::live_beacon_at(world, post)
    }

    /// What is known where `asker` knows of `guns` and nothing else.
    fn armed(asker: &Asker, guns: &[super::Gun]) -> LookScratch {
        let mut scratch = LookScratch::with_room(8, 8, 1_024);
        scratch.armed = Some(asker.eyes);
        scratch.guns.extend_from_slice(guns);
        scratch
    }

    /// The place `along` hundredths of the way from `from` to `to`, and `off` columns to
    /// one side.
    fn beside(world: &World, (from, to): ([Fx; 3], [Fx; 3]), along: i32, off: i32) -> [Fx; 3] {
        let ([ax, ay], [bx, by]) = (column_of(from), column_of(to));
        let (dx, dy) = (bx - ax, by - ay);
        let long = dx.abs().max(dy.abs());
        let part = |whole: i32, of: i32| whole.saturating_mul(of).div_euclid(100);
        let side = |whole: i32| whole.saturating_mul(off).div_euclid(long);
        let (x, y) = (
            ax + part(dx, along) - side(dy),
            ay + part(dy, along) + side(dx),
        );
        world.standing_point([x, y, 0])
    }

    #[test]
    fn the_way_home_is_held_to_what_the_way_there_is() {
        let (runner, post, _) = a_post(2);
        let mut world = runner.world().clone();
        let mut asks = asker(&mut world, post);
        let square = a_square(&mut world, &asks);
        let to = middle_of(&world, OURS, square);
        let home = asks.post.centre;
        // It stands off to one side of its Stake, so it goes one way and comes home
        // another.
        asks.guard.1 = beside(&world, (home, to), 0, 18);
        let goes = |world: &mut World, asker: &Asker, guns: &[super::Gun]| {
            is_there_and_back(world, &mut armed(asker, guns), asker, square)
        };
        assert!(goes(&mut world, &asks, &[]));
        let there = beside(&world, (asks.guard.1, to), 30, 0);
        let back = beside(&world, (home, to), 15, 0);
        let nowhere = beside(&world, (home, to), 15, -20);
        assert!(!goes(&mut world, &asks, &[(there, voxels(4))]), "there");
        assert!(!goes(&mut world, &asks, &[(back, voxels(4))]), "home");
        assert!(goes(&mut world, &asks, &[(nowhere, voxels(4))]), "neither");
        // As far as it may go, the same: from a Stake that lay beside the way there, home
        // is too far.
        let from = [asks.guard.1, to].map(column_of);
        let [[ax, ay], [bx, by]] = from;
        let between = world.standing_point([i32::midpoint(ax, bx), i32::midpoint(ay, by), 0]);
        asks.post.centre = beside(&world, (between, to), 0, 8);
        let reach = |at| Sq::between(at, asks.post.centre);
        let farthest = reach(asks.guard.1).max(reach(to));
        assert!(reach(home) > farthest, "home is the farthest of the three");
        asks.limit = voxels(100);
        assert!(goes(&mut world, &asks, &[]), "with no limit to speak of");
        let far = (1..100).find(|limit| voxels(*limit) >= reach(home));
        // The way bends by a few columns.
        asks.limit = voxels(far.unwrap_or_else(|| panic!("a limit")) + 4);
        assert!(goes(&mut world, &asks, &[]), "as far as home");
        let less = (1..100)
            .map(voxels)
            .take_while(|limit| *limit < reach(home));
        asks.limit = less.last().unwrap_or_else(|| panic!("a limit"));
        assert!(asks.limit >= farthest, "the way there is inside it");
        assert!(!goes(&mut world, &asks, &[]), "home is not");
    }

    /// A gun it learns of over the rest of its way turns it back, wherever that is; one
    /// over what it has walked does not.
    #[test]
    fn the_rest_of_the_way_is_checked() {
        let (mut runner, post, rows) = a_post(2);
        let row = rows.first().copied().unwrap_or(0);
        let world = runner.world_mut();
        let asks = asker(world, post);
        let square = a_square(world, &asks);
        let to = middle_of(world, OURS, square);
        hear(world, asks.eyes, (NOISE, square));
        world.set_leg(
            row,
            Some(Leg {
                noise: NOISE,
                square,
                sender: post,
                is_over: false,
            }),
        );
        // Far enough for its route to be served, and some of it walked.
        while Sq::between(
            runner
                .world()
                .units()
                .positions()
                .get(row)
                .copied()
                .unwrap_or(to),
            asks.post.centre,
        ) < voxels(8)
        {
            play(&mut runner, 1);
            assert!(runner.world().leg_of(row).is_some(), "on its way");
        }
        let world = runner.world();
        let eyes = world.holder_of_unit_row(row);
        let asks = Asker {
            eyes: eyes.unwrap_or(asks.eyes),
            ..asks
        };
        let unit = u32::try_from(row).unwrap_or(0);
        let router = world.router();
        let walked = crate::math::index::row(router.route_cursor(unit));
        let way = router.route(unit);
        let goes = |at: usize| {
            let node = way.get(at).unwrap_or_else(|| panic!("a column of its way"));
            let (x, y) = world.surface().coord_of(*node);
            let gun = (world.standing_point([x, y, 0]), voxels(2));
            super::may_go_on(world, &mut armed(&asks, &[gun]), row)
        };
        assert!(super::may_go_on(world, &mut armed(&asks, &[]), row));
        assert!(!goes(usize::midpoint(walked, way.len())), "on the way");
        assert!(!goes(way.len() - 1), "at its end");
        assert!(goes(0), "behind it");
        // An armed enemy that it sees and nobody remembers yet counts as well, where its
        // gun reaches the way.
        let meets_one = |at: usize| {
            let node = way.get(at).unwrap_or_else(|| panic!("a column of its way"));
            let (x, y) = world.surface().coord_of(*node);
            let mut world = world.clone();
            let at = world.standing_point([x, y, 0]);
            an_enemy(&mut world, at);
            super::may_go_on(&world, &mut armed(&asks, &[]), row)
        };
        assert!(!meets_one(walked + 4), "an enemy on the way");
    }

    /// An enemy raider fielded at `at` this moment, so nobody has recorded it.
    fn an_enemy(world: &mut World, at: [Fx; 3]) {
        let theirs = SeatId::new(1);
        let core = crate::power::core_of(world, theirs);
        let core = core.unwrap_or_else(|| panic!("a core"));
        assert!(
            world
                .field_unit(theirs, core, UnitKind::Raider, at)
                .is_some()
        );
    }

    /// The guns a question goes by are those its group remembers and the armed enemies it
    /// sees, as far off as one could reach a place the guard may go.
    #[test]
    fn an_armed_enemy_in_sight_counts_at_the_asking() {
        let (runner, post, _) = a_post(2);
        let mut world = runner.world().clone();
        let asks = asker(&mut world, post);
        let square = a_square(&mut world, &asks);
        let to = middle_of(&world, OURS, square);
        let goes = |world: &mut World| {
            let mut scratch = armed(&asks, &[]);
            scratch.arm(world, &asks);
            is_there_and_back(world, &mut scratch, &asks, square)
        };
        assert!(goes(&mut world), "nobody about");
        // Farther from the Stake than the enemy's own gun reaches, and in sight of it.
        let weapon = world.rules().unit(UnitKind::Raider).weapon;
        let range = weapon.map_or(Fx::ZERO, crate::arms::WeaponRow::range);
        let along = |part| beside(&world, (asks.post.centre, to), part, 0);
        let is_seen = |at: &[Fx; 3]| {
            let raider = crate::sight::Target::unit(world.rules(), UnitKind::Raider, *at);
            Sq::between(*at, asks.post.centre) > Sq::of_radius(range)
                && world.holder_sees(asks.eyes, raider)
        };
        let at = (10..100).map(along).find(is_seen);
        let at = at.unwrap_or_else(|| panic!("a place in sight"));
        an_enemy(&mut world, at);
        assert!(!goes(&mut world), "one on the way");
    }

    #[test]
    fn a_dark_stake_sends_nobody() {
        let (runner, post, rows) = a_post(2);
        let mut world = runner.world().clone();
        let asks = asker(&mut world, post);
        assert_eq!(asks.stake, post);
        assert!(rows.iter().all(|row| super::goes_to_look(&world, *row)));
        world.set_dormant(post, true);
        // Nor does one that is out go on.
        assert!(!rows.iter().any(|row| super::goes_to_look(&world, *row)));
        let row = world.defend().row_of(post).copied();
        assert!(row.is_some_and(|row| row.quarry == NO_QUARRY && asker_of(&world, &row).is_none()));
    }

    /// However many guards and Stakes go by one picture, its guns are gathered once a
    /// tick.
    #[test]
    fn the_guns_of_a_picture_are_gathered_once() {
        let (mut runner, post, mut rows) = a_post(3);
        let world = runner.world_mut();
        let at = row_centre(world, post).map(column_of);
        let [x, y] = at.unwrap_or_else(|| panic!("a Stake"));
        let (other, theirs) = a_stake(world, [x, y + 6], 2);
        rows.extend(theirs.iter().take(1));
        assert!(world.lay_cable_directly(OURS, post, other), "laid");
        // A third in the group still has one to send.
        let (third, _) = a_stake(world, [x + 6, y], 2);
        assert!(world.lay_cable_directly(OURS, post, third), "laid");
        play(&mut runner, 10);
        let world = runner.world_mut();
        assert_eq!(
            world.picture_of_beacon(post),
            world.picture_of_beacon(third)
        );
        let asks = asker(world, third);
        let square = a_square(world, &asks);
        hear(world, asks.eyes, (NOISE, square));
        for (row, sender) in rows.iter().zip([post, post, post, other]) {
            let leg = Leg {
                noise: NOISE,
                square,
                sender,
                is_over: false,
            };
            world.set_leg(*row, Some(leg));
        }
        let gathered = |world: &mut World| {
            let scratch = world.take_look_scratch();
            let gathered = scratch.gathered;
            world.put_look_scratch(scratch);
            gathered
        };
        let mut before = gathered(runner.world_mut());
        let mut asked = false;
        for _ in 0..20 {
            asked |= runner.world().is_done_with(third, NOISE);
            play(&mut runner, 1);
            let world = runner.world_mut();
            // Whoever is out of touch by now goes by a picture of its own.
            let out = world
                .guards_out()
                .map(|(row, _)| world.holder_of_unit_row(row));
            let alone = out
                .filter(|eyes| matches!(eyes, Some(Holder::Unit(_))))
                .count();
            let now = gathered(world);
            let most = u32::try_from(alone).unwrap_or(0).saturating_add(1);
            assert!(now <= before.saturating_add(most), "{now} after {before}");
            before = now;
        }
        assert!(asked, "the third had its turn meanwhile");
        assert!(before > 0);
    }

    /// Whether there is a way is told from the clusters a guard may go to and no others.
    #[test]
    fn a_search_stays_as_near_as_a_guard_does() {
        let (runner, post, _) = a_post(2);
        let mut world = runner.world().clone();
        let centre = row_centre(&world, post).unwrap_or_else(|| panic!("a Stake"));
        let core = crate::power::core_of(&world, OURS);
        let core = core.and_then(|core| row_centre(&world, core));
        let core = core.unwrap_or_else(|| panic!("a core"));
        let mut words = crate::reserved::Reserved::with_capacity(64);
        let mut asked = |limit: Sq| {
            let before = world.with_scratch(|_, scratch| crate::targeting::popped(scratch));
            let answer = is_joined_near(
                &mut world,
                &mut words,
                (OURS, centre, limit),
                (centre, core),
            );
            let work =
                world.with_scratch(|_, scratch| crate::targeting::popped_since(before, scratch));
            (answer, work.unwrap_or(u64::MAX))
        };
        let (is_joined, whole) = asked(voxels(1_000));
        assert!(is_joined, "the two are joined on the map");
        // Its core is farther off than any guard goes.
        let (is_joined, near) = asked(voxels(48));
        assert!(!is_joined);
        let (_, nearer) = asked(voxels(8));
        assert!(nearer < near, "{nearer} and {near}");
        assert!(near < 4_000, "{near} of a search that finds one in {whole}");
        assert!(whose_turn(&world).is_none(), "nothing is heard");
    }
}
