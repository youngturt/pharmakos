// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Defend mandate and the threat estimate (spec section 6's Defend row,
//! section 4's bodyguard; S2's plan, task `dfnd`, decisions 6, 12, 13 and 21,
//! decisions-log item 148).
//!
//! # The threat estimate (decision 12)
//!
//! An enemy asset's **threat** is its weapon's damage per second, from its
//! row ([`crate::arms::Threat`]), zero when it is unarmed. A seat reads only
//! the threats it **sees** this tick, through the sensor seam
//! ([`World::seen_by`]; item 148's seat-sight rule): a "known threat" is an
//! armed enemy unit, finished structure or core that one of the seat's
//! sensors reaches now. Everything below is built from that one reading:
//!
//! * `most_threatened` is the own beacon with the largest summed threat inside
//!   its sphere, ties to the lowest id ([`sphere_threat`]);
//! * `safest` subtracts that sum from its hit-point rank, after decision 6's
//!   repair term ([`crate::interpreter`]'s selector catalogue);
//! * a Mine beacon's `SAFEST` seam is the nearest with no known threat whose
//!   weapon reaches it, and `flee_on_threat` walks a mine drone home while a
//!   known threat is inside its beacon's sphere ([`threat_in_sphere`]);
//! * a Defend beacon's guards go after the highest threat inside its
//!   engagement radius, ties nearest then lowest id.
//!
//! *Downside, as ruled:* a model built from weapon rows only, blind to an
//! unarmed threat.
//!
//! # Defend (spec section 6's Defend row; decision 13)
//!
//! A Defend beacon holds its sphere. Its fabricator fields **raiders as
//! guards** while armed threats seen inside the sphere outrun the guards it
//! has (item 22's backlog rule, in the `defend_under_attack` band), and
//! **scouts as pickets** up to `picket_scouts`, as Survey fields its scouts
//! and as the verifier's projection spends them (decisions-log item 146 (3)
//! (h)). Auto-fortify and unit mix stay reserved for S3 (decision 13).
//!
//! Every tick, before the programs run, each Defend beacon's row is brought
//! up to date ([`update`]): its **quarry**, the one enemy unit all its guards
//! go after, and its **picket leg**, where on the ring its pickets stand.
//!
//! * **The quarry.** Kept while the beacon's `pursue` lets the guards follow
//!   it -- `NEVER`, while it is inside the engagement radius (or near a
//!   protected asset); `SPHERE_EDGE`, while it is inside the sphere;
//!   `WHILE_IN_REACH`, while the guards keep sight of it: inside the
//!   sphere by the Stake's own picture, past it by their own eyes (M7's
//!   `sense1a`) -- and otherwise chosen again, from what its seat sees:
//!   first among the threats near the commander, when the protect list holds
//!   `my_commander` and the commander is inside the sphere (spec section 4:
//!   "guards escort the commander and intercept threats near it while it is
//!   inside this beacon's sphere"); then near each protected beacon inside the
//!   sphere, in list order; then inside the engagement radius. "Near" is
//!   within the engagement radius of that asset. Within a tier the highest
//!   threat wins, ties nearest that tier's centre, then lowest id (decision
//!   12). Only enemy units are quarries (decision 21: "a raider guarding under
//!   Defend engages enemy units inside the engagement radius").
//! * **The rules of engagement.** `HOLD_FIRE` chooses no quarry. An explicit
//!   `RETURN_FIRE` chooses only an asset that damaged one of the seat's own
//!   within the window, so its guards start no fight (item 148 (2)); an unset
//!   `roe` on a Defend beacon reads as `FREE_FIRE` (the owner's answer of
//!   2026-10-20; [`crate::world::Roe::of_setting`]).
//! * **A guard** walks to the quarry until it is in its weapon's range and
//!   holds there, where the combat phase fires at it; with no quarry it
//!   escorts the commander while the commander is inside the sphere, and
//!   otherwise idles at its beacon. A guard below full hit points with no
//!   quarry walks to the nearest friendly repair drone (spec: "damaged units
//!   fall back to the nearest friendly repair drone"), the one it walks to
//!   soonest ([`repair_drone_for`]), as does a damaged picket.
//! * **A guard out to look.** With `look_at_gunfire` on, one guard goes to see where
//!   guns were heard and comes home ([`looks`]): after its quarry and its own repair,
//!   and before the commander's escort.
//! * **The picket.** Its scouts patrol a ring `defend.picket_radius_voxels`
//!   outside the sphere's edge, [`PICKET_LEGS`] points around the beacon, the
//!   pickets spaced evenly on it; once every picket stands at its point the
//!   leg moves on by one. A picket sees through its own unit vision, which is
//!   one more sensor of the seat (E10), so it warns of what comes before it
//!   reaches the sphere.
//!
//! Nothing here allocates on a tick without a Defend beacon, and the Defend
//! table is walked in ascending beacon id, the units in ascending row, so
//! every choice is a total order (AGENTS.md section 4.6).

pub(crate) mod looks;

use crate::arms::{Threat, WeaponRow};
use crate::attack::Party;
use crate::ids::Row;
use crate::kept::Kept;
use crate::knowledge::AssetId;
use crate::math::fixed::{Fx, Sq};
use crate::picture::Holder;
use crate::seams::MandateKind;
use crate::sight::Target;
use crate::tables::{
    BeaconId, DefendRow, NO_QUARRY, Pursue, SeatId, StructureKind, UnitId, UnitKind,
};
use crate::world::Roe;
use crate::world::World;

/// How many points the picket's ring has: the eight compass points around the
/// beacon. A leg is one of them.
pub const PICKET_LEGS: u8 = 8;

/// One known enemy asset: where it stands, its threat and its weapon.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Known {
    /// Where it stands.
    pub(crate) at: [Fx; 3],
    /// Its threat: zero only for a weapon row slower than a thousandth of a
    /// hit point a second, which still counts as armed.
    pub(crate) threat: Threat,
    /// Its weapon.
    pub(crate) weapon: WeaponRow,
}

/// Call `each` with every armed enemy asset the sensors of `eyes` see this
/// tick (M7's `sense1b`: a Stake's group's, or a unit's own list's holder):
/// units in ascending row, then finished structures, then cores. A pure
/// read, reporting every row it reads to `meter` ([`crate::seams::Meter`]):
/// each unit, structure and beacon row of its own walk, the sensor positions
/// each [`World::holder_sees`] it asks reads ([`World::holder_sees_metered`]),
/// and the beacon rows each [`crate::power::core_of`] it asks reads.
pub(crate) fn for_each_known_threat_metered<M, F>(world: &World, eyes: Holder, meter: &M, each: F)
where
    M: crate::seams::Meter + ?Sized,
    F: FnMut(Known),
{
    walk_known_threats(world, eyes, |_, _| true, meter, each);
}

/// [`for_each_known_threat_metered`] held to the sphere centred on `centre`, of radius
/// `radius`: an asset outside it is passed over before its line of sight is
/// asked, which is what keeps a sphere's question as cheap as its sphere
/// (M7's `sense1a`). What it hands `each` is what
/// [`for_each_known_threat_metered`] hands inside the sphere.
fn for_each_known_threat_near<F: FnMut(Known)>(
    world: &World,
    eyes: Holder,
    centre: [Fx; 3],
    radius: Fx,
    each: F,
) {
    walk_known_threats(world, eyes, is_near(centre, radius), &(), each);
}

/// [`for_each_known_threat_metered`] held to the assets `near` says yes to, by where each
/// stands and how far its gun reaches: the others are passed over before their line of
/// sight is asked.
fn for_each_known_threat_where<N, F>(world: &World, eyes: Holder, near: N, each: F)
where
    N: Fn([Fx; 3], Fx) -> bool,
    F: FnMut(Known),
{
    walk_known_threats(world, eyes, near, &(), each);
}

/// The walk behind [`for_each_known_threat_metered`],
/// [`for_each_known_threat_near`] and [`sphere_threat`]: an asset that `near` says no
/// to, by its place and its gun's range, is passed over before its line of sight is
/// asked, and a beacon before its seat's core is looked for.
fn walk_known_threats<M, N, F>(world: &World, eyes: Holder, near: N, meter: &M, mut each: F)
where
    M: crate::seams::Meter + ?Sized,
    N: Fn([Fx; 3], Fx) -> bool,
    F: FnMut(Known),
{
    let Some(seat) = world.seat_of_holder(eyes) else {
        return;
    };
    let units = world.units();
    let rows = units
        .seats()
        .iter()
        .zip(units.kinds())
        .zip(units.hit_points())
        .zip(units.positions());
    for (((owner, kind), hp), at) in rows {
        meter.rows(1);
        if !hp.is_alive() || !enemy(seat, *owner) {
            continue;
        }
        let Some(kind) = UnitKind::from_id(*kind) else {
            continue;
        };
        let Some(weapon) = world.rules().unit(kind).weapon else {
            continue;
        };
        let target = Target::unit(world.rules(), kind, *at);
        if near(*at, weapon.range()) {
            report(world, eyes, target, weapon, meter, &mut each);
        }
    }
    let structures = world.structures();
    let rows = structures
        .seats()
        .iter()
        .zip(structures.kinds())
        .zip(structures.hit_points())
        .zip(structures.building())
        .zip(structures.positions());
    for ((((owner, kind), hp), building), at) in rows {
        meter.rows(1);
        if !hp.is_alive() || *building || !enemy(seat, *owner) {
            continue;
        }
        let Some(kind) = StructureKind::from_id(*kind) else {
            continue;
        };
        let Some(weapon) = world.rules().structure(kind).and_then(|row| row.weapon) else {
            continue;
        };
        let target = Target::structure(world.rules(), kind, *at);
        if near(*at, weapon.range()) {
            report(world, eyes, target, weapon, meter, &mut each);
        }
    }
    let beacons = world.beacons();
    let rows = beacons
        .seats()
        .iter()
        .zip(beacons.hit_points())
        .zip(beacons.positions())
        .zip(Row::all());
    for (((owner, hp), at), row) in rows {
        meter.rows(1);
        let weapon = world.rules().core_weapon();
        if !hp.is_alive() || !enemy(seat, *owner) || !near(*at, weapon.range()) {
            continue;
        }
        let Some(id) = beacons.id_of(row) else {
            continue;
        };
        if crate::power::core_of_metered(world, SeatId::new(*owner), meter) != Some(id) {
            continue;
        }
        report(
            world,
            eyes,
            Target::beacon(world.rules(), *at),
            weapon,
            meter,
            &mut each,
        );
    }
}

/// Whether `owner` is a seat other than `seat`: an enemy of it.
pub(crate) fn enemy(seat: SeatId, owner: u8) -> bool {
    SeatId::new(owner).is_some() && owner != seat.raw()
}

/// Whether an asset stands within `radius` of `centre`, its edge inside, however far its
/// gun reaches.
fn is_near(centre: [Fx; 3], radius: Fx) -> impl Fn([Fx; 3], Fx) -> bool {
    let limit = Sq::of_radius(radius);
    move |at, _| Sq::between(at, centre) <= limit
}

/// Hand one armed enemy asset to `each` when the sensors of `eyes` see it.
fn report<M: crate::seams::Meter + ?Sized, F: FnMut(Known)>(
    world: &World,
    eyes: Holder,
    target: Target,
    weapon: WeaponRow,
    meter: &M,
    each: &mut F,
) {
    if world.holder_sees_metered(eyes, target, meter) {
        each(Known {
            at: target.at,
            threat: Threat::of(Some(weapon)),
            weapon,
        });
    }
}

/// The summed threat, in thousandths of a hit point per second, of the armed
/// enemy assets `seat` sees inside the sphere centred on `centre`, of radius
/// `radius` (the beacon's own, [`World::sphere_radius_of`]) (decision
/// 12's `most_threatened` and `safest` term). Saturates by rule: a sum past
/// `u64` is no sum a map can hold.
///
/// Reports the rows its scan reads to `meter` ([`walk_known_threats`]). A
/// ranking asks this of every beacon a seat has, so what stands outside the
/// sphere is passed over first.
#[must_use]
pub(crate) fn sphere_threat<M: crate::seams::Meter + ?Sized>(
    world: &World,
    eyes: Holder,
    centre: [Fx; 3],
    radius: Fx,
    meter: &M,
) -> u64 {
    let mut sum: u64 = 0;
    walk_known_threats(world, eyes, is_near(centre, radius), meter, |known| {
        sum = sum.saturating_add(known.threat.milli_hp_per_second());
    });
    sum
}

/// How many armed enemy assets `seat` sees inside the sphere centred on
/// `centre`, of radius `radius`: a Defend beacon's work in hand for its guards (decision 13).
#[must_use]
pub(crate) fn threats_in_sphere(world: &World, eyes: Holder, centre: [Fx; 3], radius: Fx) -> u32 {
    let mut count: u32 = 0;
    for_each_known_threat_near(world, eyes, centre, radius, |_| {
        count = count.saturating_add(1);
    });
    count
}

/// Whether `seat` knows of a threat inside the sphere centred on `centre`
/// (decision 12's `flee_on_threat`).
#[must_use]
pub(crate) fn threat_in_sphere(world: &World, eyes: Holder, centre: [Fx; 3], radius: Fx) -> bool {
    threats_in_sphere(world, eyes, centre, radius) > 0
}

/// Whether `seat` has a live repair drone inside the sphere centred on
/// `centre` (decision 6's rescue term). Reports each unit row it reads to
/// `meter` ([`crate::seams::Meter`]), up to the first drone that answers.
#[must_use]
pub(crate) fn repairs_in_sphere<M: crate::seams::Meter + ?Sized>(
    world: &World,
    seat: SeatId,
    centre: [Fx; 3],
    radius: Fx,
    meter: &M,
) -> bool {
    let limit = Sq::of_radius(radius);
    let units = world.units();
    units
        .kinds()
        .iter()
        .zip(units.seats())
        .zip(units.hit_points())
        .zip(units.positions())
        .any(|(((kind, owner), hp), at)| {
            meter.rows(1);
            *kind == UnitKind::RepairDrone.id()
                && *owner == seat.raw()
                && hp.is_alive()
                && Sq::between(*at, centre) <= limit
        })
}

/// A Defend beacon as [`update`] and the programs read it, or a record of its orders
/// that guards and pickets are still out by ([`crate::kept`]).
#[derive(Clone, Copy, Debug)]
struct Post {
    /// Whose guards and pickets.
    party: Party,
    seat: SeatId,
    centre: [Fx; 3],
    /// The sphere's radius.
    sphere: Fx,
    /// The engagement radius.
    engage: Fx,
    roe: Roe,
}

/// The engagement radius: `pct` percent of the sphere radius `sphere`,
/// rounded down to a raw Q16.16 step, the whole sphere at 100.
#[allow(
    clippy::integer_division,
    reason = "a percentage of a radius rounds down by rule, and the divisor is the constant 100"
)]
fn engagement(sphere: Fx, pct: u8) -> Fx {
    let raw = i64::from(sphere.raw()).saturating_mul(i64::from(pct.min(100))) / 100;
    // E7: cannot miss: at most 100 percent of an `Fx` is an `Fx`
    i32::try_from(raw).map_or(sphere, Fx::from_raw)
}

/// The Defend beacon `row` describes, or `None` when it is no live beacon of a
/// seat in the match.
fn post_of(world: &World, row: &DefendRow) -> Option<Post> {
    let beacons = world.beacons();
    let at = beacons.row_of(row.beacon).ok()?.index();
    if !beacons.hit_points().get(at)?.is_alive() {
        return None;
    }
    let seat = SeatId::new(beacons.seats().get(at).copied()?);
    if !seat.is_some() {
        return None;
    }
    let centre = beacons.positions().get(at).copied()?;
    let roe = Roe::of_setting(beacons.commons().get(at)?.roe, MandateKind::Defend)?;
    let sphere = world.sphere_radius_of(row.beacon);
    Some(Post {
        party: Party::Stake(row.beacon),
        seat,
        centre,
        sphere,
        engage: engagement(sphere, row.settings.engagement_reading()),
        roe,
    })
}

/// The record `kept` as its guards and pickets read it: the row its Stake held as it
/// changed, and the post, which is where they take their Stake to stand. `None` for a
/// record of another writ.
fn post_of_a_record(kept: &Kept) -> Option<(DefendRow, Post)> {
    if kept.mandate != MandateKind::Defend {
        return None;
    }
    let row = DefendRow {
        beacon: kept.sender,
        settings: kept.guard,
        quarry: kept.quarry,
        leg: kept.leg,
    };
    let post = Post {
        party: Party::Kept(kept.key),
        seat: kept.seat,
        centre: kept.place,
        sphere: kept.sphere,
        engage: engagement(kept.sphere, kept.guard.engagement_reading()),
        roe: Roe::of_setting(kept.common.roe, MandateKind::Defend)?,
    };
    Some((row, post))
}

/// The orders the guards and pickets of `party` go by; `None` for a party of none.
fn orders_of(world: &World, party: Party) -> Option<(DefendRow, Post)> {
    match party {
        Party::Stake(home) => {
            let row = *world.defend().row_of(home)?;
            let post = post_of(world, &row)?;
            Some((row, post))
        }
        Party::Kept(key) => post_of_a_record(world.kept().record(key)?),
        Party::Force(_) => None,
    }
}

/// Bring every Defend beacon's quarry and picket leg up to date, and then those of
/// each record of a Defend writ: the first thing the programs phase does, so every
/// guard and picket of a beacon reads one answer this tick.
pub(crate) fn update(world: &mut World) {
    let of_defend = |kept: &Kept| kept.mandate == MandateKind::Defend;
    if world.defend().rows().is_empty() && !world.kept().records().iter().any(of_defend) {
        return;
    }
    // The attacker set `RETURN_FIRE` answers from, read once per tick into
    // the combat phase's own scratch, which nothing holds between phases, so
    // nothing allocates (item 148 (2)).
    let mut attackers = world.take_attacker_scratch();
    world.gather_attackers_now(&mut attackers);
    let mut index: usize = 0;
    while let Some(row) = world.defend().rows().get(index).copied() {
        index = index.saturating_add(1);
        let Some(post) = post_of(world, &row) else {
            continue;
        };
        let quarry = choose_quarry(world, &row, &post, &attackers);
        let leg = next_leg(world, &row, &post);
        if let Some(slot) = world.defend_mut().row_mut(row.beacon) {
            slot.quarry = quarry;
            slot.leg = leg;
        }
    }
    let mut index: usize = 0;
    while let Some(kept) = world.kept().records().get(index).copied() {
        index = index.saturating_add(1);
        let Some((row, post)) = post_of_a_record(&kept) else {
            continue;
        };
        let quarry = choose_quarry(world, &row, &post, &attackers);
        let leg = next_leg(world, &row, &post);
        if let Some(slot) = world.kept_mut().record_mut(kept.key) {
            slot.quarry = quarry;
            slot.leg = leg;
        }
    }
    attackers.clear();
    world.put_attacker_scratch(attackers);
    looks::update(world);
}

/// The quarry of Defend beacon `home`'s guards, while they have one: what a
/// guard leaving its Stake is handed first (M7's `sense1b`;
/// `docs/design/sensing.md`, section 3.2). `None` for no Defend beacon, or
/// one with no quarry. Every guard of a beacon goes after its one quarry.
#[must_use]
pub fn quarry_asset(world: &World, home: BeaconId) -> Option<u32> {
    world
        .defend()
        .row_of(home)
        .map(|row| row.quarry)
        .filter(|quarry| *quarry != crate::tables::NO_QUARRY)
}

/// A candidate quarry: an enemy unit, its threat and its squared distance
/// from the tier's centre.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    asset: AssetId,
    threat: Threat,
    d2: Sq,
}

impl Candidate {
    /// Whether `self` beats `held` (decision 12): the higher threat, then the
    /// nearer, then the lower id.
    fn beats(&self, held: &Candidate) -> bool {
        (core::cmp::Reverse(self.threat), self.d2, self.asset.raw())
            < (core::cmp::Reverse(held.threat), held.d2, held.asset.raw())
    }
}

/// The enemy units of `seat`'s inside the sphere centred on `centre`, of
/// radius `radius`, that `sees` sees, with where each stands and its threat,
/// in ascending row: a quarry's candidates, chosen by what the guards keep
/// sight of ([`guards_see`]), so a quarry is never chosen that they could not
/// follow. Unarmed units are candidates too, at no threat, so they rank after
/// every armed one. A unit outside the sphere is passed over before its line
/// of sight is asked.
fn for_each_seen_enemy_unit<F: FnMut(AssetId, [Fx; 3], Threat)>(
    world: &World,
    seat: SeatId,
    (centre, radius): ([Fx; 3], Fx),
    sees: impl Fn(Target) -> bool,
    mut each: F,
) {
    let limit = Sq::of_radius(radius);
    let units = world.units();
    let rows = units
        .seats()
        .iter()
        .zip(units.kinds())
        .zip(units.hit_points())
        .zip(units.positions())
        .zip(Row::all());
    for ((((owner, kind), hp), at), row) in rows {
        let Some(kind) = UnitKind::from_id(*kind) else {
            continue;
        };
        if !hp.is_alive()
            || !enemy(seat, *owner)
            || Sq::between(*at, centre) > limit
            || !sees(Target::unit(world.rules(), kind, *at))
        {
            continue;
        }
        let Some(asset) = units.id_of(row).and_then(|id| AssetId::of_unit(id).ok()) else {
            continue;
        };
        each(asset, *at, Threat::of(world.rules().unit(kind).weapon));
    }
}

/// Where an enemy unit stands that `sees` sees, or `None` when it is dead,
/// gone, no enemy of `seat`'s or unseen: a guard's own eyes when it fires, the
/// party's when the guards keep and follow it (M7's `sense1a`; `sensing.md`,
/// section 4).
fn quarry_at(
    world: &World,
    seat: SeatId,
    quarry: u32,
    sees: impl Fn(Target) -> bool,
) -> Option<[Fx; 3]> {
    if quarry == NO_QUARRY {
        return None;
    }
    let asset = AssetId::new(quarry);
    if asset.tag() != AssetId::TAG_UNIT {
        return None;
    }
    let row = world.units().row_of(UnitId::new(asset.index())).ok()?;
    let index = row.index();
    let owner = world.units().seats().get(index).copied()?;
    let alive = world.units().hit_points().get(index)?.is_alive();
    let target = world.unit_target(index)?;
    (alive && enemy(seat, owner) && sees(target)).then_some(target.at)
}

/// Whether the guards of `post` keep sight of `target`
/// (M7's `sense1a` and `sense1b`; `sensing.md`, section 4): inside its
/// sphere, by what its group's sensors see now; past it, once they are out,
/// only by what one of its guards or pickets itself sees
/// ([`World::party_sees`]). Guards on a record are out of touch with that group, and
/// see for themselves everywhere.
fn guards_see(world: &World, post: &Post, target: Target) -> bool {
    match post.party {
        Party::Stake(home) if Sq::between(target.at, post.centre) <= Sq::of_radius(post.sphere) => {
            world
                .picture_of_beacon(home)
                .is_some_and(|eyes| world.holder_sees(eyes, target))
        }
        party => world.party_sees(party, target),
    }
}

/// Where the commander the guards of `post` escort stands, while it is inside the
/// sphere, and, for guards on a record, one of them sees it.
fn escorted(world: &World, row: &DefendRow, post: &Post) -> Option<[Fx; 3]> {
    if !row.settings.escort {
        return None;
    }
    commander_at(world, post.seat)
        .filter(|at| Sq::between(*at, post.centre) <= Sq::of_radius(post.sphere))
        .filter(|at| {
            matches!(post.party, Party::Stake(_))
                || world.party_sees(
                    post.party,
                    Target::unit(world.rules(), UnitKind::Commander, *at),
                )
        })
}

/// The Stakes the guards of `post` protect, in list order.
fn protected_by(world: &World, post: &Post) -> impl Iterator<Item = BeaconId> {
    let (stake, key) = match post.party {
        Party::Stake(home) => (Some(home), None),
        Party::Kept(key) => (None, Some(key)),
        Party::Force(_) => (None, None),
    };
    let held = stake.map(|home| world.defend().protected_by(home));
    let left = key.map(|key| world.kept().protected_by(key));
    held.into_iter().flatten().chain(left.into_iter().flatten())
}

/// The centres guards intercept threats near, in tier order (see the module
/// docs): the commander's while it is escorted and inside the sphere, then
/// each protected beacon's inside the sphere, then the beacon's own.
fn for_each_tier<F: FnMut([Fx; 3]) -> bool>(
    world: &World,
    row: &DefendRow,
    post: &Post,
    mut each: F,
) {
    let inside = |at: [Fx; 3]| Sq::between(at, post.centre) <= Sq::of_radius(post.sphere);
    if let Some(at) = escorted(world, row, post)
        && each(at)
    {
        return;
    }
    for protected in protected_by(world, post) {
        let Some(at) = live_beacon_at(world, protected) else {
            continue;
        };
        if inside(at) && each(at) {
            return;
        }
    }
    each(post.centre);
}

/// Where a live beacon stands.
pub(crate) fn live_beacon_at(world: &World, beacon: BeaconId) -> Option<[Fx; 3]> {
    let at = world.beacons().row_of(beacon).ok()?.index();
    world
        .beacons()
        .hit_points()
        .get(at)?
        .is_alive()
        .then(|| world.beacons().positions().get(at).copied())?
}

/// Where `seat`'s living commander stands.
fn commander_at(world: &World, seat: SeatId) -> Option<[Fx; 3]> {
    let id = world.commander_of(seat)?;
    let at = world.units().row_of(id).ok()?.index();
    world
        .units()
        .hit_points()
        .get(at)?
        .is_alive()
        .then(|| world.units().positions().get(at).copied())?
}

/// The beacon's quarry this tick (see the module docs).
///
/// **Armed before unarmed** (decision 12: an unarmed asset's threat is zero):
/// the tiers are searched for an armed enemy first, and only when no tier
/// holds one for an unarmed one, so an unarmed scout by the commander never
/// pulls the guards off a raider in the sphere. Under `NEVER` every
/// candidate, and a kept quarry, lies inside the beacon's own engagement
/// radius, so a guard never leaves it (`DefendSettings.Pursue`'s NEVER), and
/// the commander's and the protected beacons' tiers only order what lies
/// there. `attackers` is the sorted `(seat, attacker)` set `RETURN_FIRE`
/// answers from.
fn choose_quarry(world: &World, row: &DefendRow, post: &Post, attackers: &[(u8, u32)]) -> u32 {
    if post.roe == Roe::Hold {
        return NO_QUARRY;
    }
    let allowed = |asset: AssetId| {
        post.roe != Roe::Return
            || attackers
                .binary_search(&(post.seat.raw(), asset.raw()))
                .is_ok()
    };
    let pursue = row.settings.pursue_reading();
    let near = |centre: [Fx; 3], at: [Fx; 3]| Sq::between(centre, at) <= Sq::of_radius(post.engage);
    let held_in =
        |at: [Fx; 3]| !matches!(pursue, Pursue::Never | Pursue::Unset) || near(post.centre, at);
    // Keep the quarry while pursue lets the guards follow it. Kept, followed
    // and chosen by what the guards keep sight of ([`guards_see`]): a quarry
    // they lose is dropped, and is chosen again below only where they see it.
    if let Some(at) = quarry_at(world, post.seat, row.quarry, |target| {
        guards_see(world, post, target)
    }) && allowed(AssetId::new(row.quarry))
    {
        let keep = match pursue {
            Pursue::WhileInReach => true,
            Pursue::SphereEdge => Sq::between(at, post.centre) <= Sq::of_radius(post.sphere),
            Pursue::Never | Pursue::Unset => near(post.centre, at),
        };
        if keep {
            return row.quarry;
        }
    }
    for armed in [true, false] {
        let mut chosen = NO_QUARRY;
        for_each_tier(world, row, post, |centre| {
            let mut best: Option<Candidate> = None;
            for_each_seen_enemy_unit(
                world,
                post.seat,
                (centre, post.engage),
                |target| guards_see(world, post, target),
                |asset, at, threat| {
                    let is_armed = threat > Threat::NONE;
                    if is_armed != armed || !near(centre, at) || !held_in(at) || !allowed(asset) {
                        return;
                    }
                    let found = Candidate {
                        asset,
                        threat,
                        d2: Sq::between(centre, at),
                    };
                    if best.is_none_or(|held| found.beats(&held)) {
                        best = Some(found);
                    }
                },
            );
            match best {
                Some(found) => {
                    chosen = found.asset.raw();
                    true
                }
                None => false,
            }
        });
        if chosen != NO_QUARRY {
            return chosen;
        }
    }
    NO_QUARRY
}

/// The engagement zone of the guards of `party`: its centre and its engagement
/// radius, or `None` for a party with no Defend orders. A guard's fallback fire
/// is held to it (decision 21: guards engage "enemy units inside the
/// engagement radius").
#[must_use]
pub(crate) fn engagement_zone(world: &World, party: Party) -> Option<([Fx; 3], Fx)> {
    let (_, post) = orders_of(world, party)?;
    Some((post.centre, post.engage))
}

/// The pickets of `party`, in ascending row.
fn pickets_of(world: &World, party: Party) -> impl Iterator<Item = u32> + '_ {
    (0_u32..)
        .zip(world.units().kinds())
        .filter(|(_, kind)| **kind == UnitKind::Scout.id())
        .filter(move |(row, _)| world.is_of_party(crate::math::index::row(*row), party))
        .map(|(row, _)| row)
}

/// The ring point picket `k` of `n` walks to on leg `leg`, or `None` when the
/// point is off the map.
fn picket_point(world: &World, post: &Post, leg: u8, k: usize, n: usize) -> Option<[Fx; 3]> {
    let legs = usize::from(PICKET_LEGS);
    let spread = k.checked_mul(legs)?.checked_div(n)?;
    let point = usize::from(leg).checked_add(spread)?.checked_rem(legs)?;
    // The picket ring stands just outside the sphere's edge, so it moves out
    // with a Spire's larger sphere (decision 6); the rules table checked at load
    // that the largest sphere plus the picket radius is a voxel length.
    let ring = post
        .sphere
        .floor_voxels()
        .checked_add(i32::from(world.rules().picket_radius_voxels()))?;
    // 181/256 is 1/sqrt(2) to three places: the diagonal points of the ring,
    // in integers (AGENTS.md section 4.2).
    let diagonal = ring.checked_mul(181)?.checked_div(256)?;
    let (dx, dy) = match point {
        0 => (ring, 0),
        1 => (diagonal, diagonal),
        2 => (0, ring),
        3 => (diagonal.checked_neg()?, diagonal),
        4 => (ring.checked_neg()?, 0),
        5 => (diagonal.checked_neg()?, diagonal.checked_neg()?),
        6 => (0, ring.checked_neg()?),
        _ => (diagonal, diagonal.checked_neg()?),
    };
    let [x, y, _] = post.centre;
    let column_x = x.floor_voxels().checked_add(dx)?;
    let column_y = y.floor_voxels().checked_add(dy)?;
    world.land().standing(column_x, column_y)
}

/// The beacon's picket leg after this tick: one on once every picket stands
/// at its point (a picket whose point is off the map counts as standing
/// there, so the patrol walks past it), unchanged otherwise.
fn next_leg(world: &World, row: &DefendRow, post: &Post) -> u8 {
    let n = pickets_of(world, post.party).count();
    if n == 0 {
        return row.leg;
    }
    let arrived = pickets_of(world, post.party).enumerate().all(|(k, unit)| {
        let here = world
            .units()
            .positions()
            .get(crate::math::index::row(unit))
            .copied();
        match (picket_point(world, post, row.leg, k, n), here) {
            (Some(point), Some(here)) => {
                crate::programs::within(here, point, world.arrive_radius())
            }
            _ => true,
        }
    });
    if arrived {
        row.leg
            .saturating_add(1)
            .checked_rem(PICKET_LEGS)
            // E7: cannot miss: `PICKET_LEGS` is not zero, so a next leg wraps to 0
            .unwrap_or(0)
    } else {
        row.leg
    }
}

/// The Defend orders `unit` goes by, its home's or a record's, or `None` when its home
/// is no live Defend beacon, and for a raider still out on a raid
/// ([`crate::attack::force`]).
fn post_of_unit(world: &World, unit: u32) -> Option<(DefendRow, Post)> {
    orders_of(world, world.party_of(crate::math::index::row(unit))?)
}

/// Walk `unit` towards `to`, re-sending it only when its destination is not
/// already there, so a guard following a moving quarry does not ask for a new
/// route every tick it stays close to the old one.
pub(crate) fn steer(world: &mut World, unit: u32, to: [Fx; 3]) {
    let row = crate::math::index::row(unit);
    let held = world.units().destinations().get(row).copied();
    let radius = world.arrive_radius();
    if held.is_some_and(|held| crate::programs::within(held, to, radius)) {
        return;
    }
    world.send_unit(unit, to);
}

/// Whether `unit` is below its kind's full hit points.
fn damaged(world: &World, unit: u32) -> bool {
    let row = crate::math::index::row(unit);
    let (Some(kind), Some(hp)) = (
        world
            .units()
            .kinds()
            .get(row)
            .copied()
            .and_then(UnitKind::from_id),
        world.units().hit_points().get(row).copied(),
    ) else {
        return false;
    };
    hp < world.rules().unit(kind).hp
}

/// `seat`'s live repair drones that stand at a Stake of the group `picture`, each its
/// row and where it stands, by row: the ones that group knows of.
fn repair_drones(
    world: &World,
    seat: SeatId,
    picture: Holder,
) -> impl Iterator<Item = (u32, [Fx; 3])> + '_ {
    let units = world.units();
    (0_u32..)
        .zip(units.kinds())
        .zip(units.seats())
        .zip(units.hit_points())
        .zip(units.positions())
        .filter(move |((((_, kind), owner), hp), _)| {
            **kind == UnitKind::RepairDrone.id() && **owner == seat.raw() && hp.is_alive()
        })
        .map(|((((row, _), _), _), at)| (row, *at))
        .filter(move |(row, _)| world.touched_by(crate::math::index::row(*row)) == Some(picture))
}

/// Where the repair drone stands that a damaged unit at `here`, walking to `to`,
/// falls back to: of the ones the group `picture` knows of, the one it walks to soonest
/// ([`World::soonest_from`]), ties to the lowest row. It is chosen on a decision
/// tick; between two the unit keeps to the one it is walking to, while that
/// stands within the arrive radius of `to`.
fn repair_drone_for(
    world: &mut World,
    (seat, picture): (SeatId, Holder),
    (here, to): ([Fx; 3], [Fx; 3]),
) -> Option<[Fx; 3]> {
    if !world.is_decision_tick() {
        let radius = world.arrive_radius();
        let bound = repair_drones(world, seat, picture)
            .map(|(_, at)| at)
            .find(|at| crate::programs::within(*at, to, radius));
        if bound.is_some() {
            return bound;
        }
    }
    let row = world.soonest_from(seat, here, |world, add| {
        for (row, at) in repair_drones(world, seat, picture) {
            add(crate::targeting::column_of(at), row);
        }
    })?;
    world
        .units()
        .positions()
        .get(crate::math::index::row(row))
        .copied()
}

/// Fall back to a friendly repair drone: `true` when the unit is damaged and it knows
/// of a way to one, which is then the unit's whole tick. In touch it goes to one of its
/// group's ([`repair_drone_for`]). In the field, and where its group has none, it goes
/// to the Stake where it last heard of one ([`World::known_refuge`]), and gives that up
/// once it is there and finds none.
fn fall_back(world: &mut World, unit: u32, seat: SeatId) -> bool {
    if !damaged(world, unit) {
        return false;
    }
    let row = crate::math::index::row(unit);
    let units = world.units();
    let (Some(here), Some(to)) = (
        units.positions().get(row).copied(),
        units.destinations().get(row).copied(),
    ) else {
        return false;
    };
    let told = world
        .touched_by(row)
        .and_then(|picture| repair_drone_for(world, (seat, picture), (here, to)));
    // In touch it asks again on a decision tick, as it does for a drone, and goes by
    // the answer between two.
    let asks = world.is_decision_tick() || world.touched_by(row).is_none();
    let refuge = |world: &mut World| {
        let known = if asks {
            world.known_refuge(row, seat, here)
        } else {
            let id = world.units().ids().get(row).copied()?;
            world.kept().refuge_of(id)
        };
        known.map(|refuge| refuge.place)
    };
    let Some(drone) = told.or_else(|| refuge(world)) else {
        return false;
    };
    if crate::programs::within(here, drone, world.arrive_radius()) {
        world.park_unit(unit);
    } else {
        steer(world, unit, drone);
    }
    true
}

/// A raider's tick under a Defend beacon: `false` when its home is no Defend
/// beacon, so its program does what a raider does elsewhere.
pub(crate) fn run_guard(world: &mut World, unit: u32) -> bool {
    let Some((row, post)) = post_of_unit(world, unit) else {
        return false;
    };
    let index = crate::math::index::row(unit);
    let Some(here) = world.units().positions().get(index).copied() else {
        return true;
    };
    // One out to look that is out of touch has heard of nothing but what it sees.
    let sees_alone = looks::is_out_of_touch(world, index);
    if let Some(at) = quarry_at(world, post.seat, row.quarry, |target| {
        if sees_alone {
            world.unit_row_sees(index, target)
        } else {
            guards_see(world, &post, target)
        }
    }) {
        let reach = world
            .units()
            .kinds()
            .get(index)
            .copied()
            .and_then(UnitKind::from_id)
            .and_then(|kind| world.rules().unit(kind).weapon)
            .map(WeaponRow::range);
        match reach {
            Some(range) if crate::programs::within(here, at, range) => world.park_unit(unit),
            _ => steer(world, unit, at),
        }
        looks::turn_back(world, index);
        return true;
    }
    if fall_back(world, unit, post.seat) {
        looks::turn_back(world, index);
        return true;
    }
    if looks::walk_on(world, unit, post.seat) {
        return true;
    }
    let commander = escorted(world, &row, &post).filter(|at| {
        let commander = Target::unit(world.rules(), UnitKind::Commander, *at);
        !sees_alone || world.unit_row_sees(index, commander)
    });
    match commander {
        Some(at) if crate::programs::within(here, at, world.arrive_radius()) => {
            world.park_unit(unit);
        }
        Some(at) => steer(world, unit, at),
        None => crate::programs::idle_at_home(world, unit),
    }
    true
}

/// A scout's tick under a Defend beacon, as a picket: `false` when its home is
/// no Defend beacon, so its program surveys as a scout does elsewhere.
pub(crate) fn run_picket(world: &mut World, unit: u32) -> bool {
    let Some((row, post)) = post_of_unit(world, unit) else {
        return false;
    };
    if fall_back(world, unit, post.seat) {
        return true;
    }
    let n = pickets_of(world, post.party).count();
    let k = pickets_of(world, post.party).position(|picket| picket == unit);
    let point = k.and_then(|k| picket_point(world, &post, row.leg, k, n));
    let Some(point) = point else {
        crate::programs::idle_at_home(world, unit);
        return true;
    };
    let here = world
        .units()
        .positions()
        .get(crate::math::index::row(unit))
        .copied();
    if here.is_some_and(|here| crate::programs::within(here, point, world.arrive_radius())) {
        world.park_unit(unit);
    } else {
        steer(world, unit, point);
    }
    true
}

/// The quarry a guard of `party` fires at, when that has Defend orders and
/// the quarry is in `range` of `from` and seen: the combat phase's first
/// choice for a guard (decision 21).
#[must_use]
pub(crate) fn quarry_in_range(
    world: &World,
    party: Party,
    eyes: &crate::sight::Sensor,
    range: Fx,
) -> Option<(UnitId, [Fx; 3])> {
    let (row, _) = orders_of(world, party)?;
    let at = quarry_at(world, eyes.seat, row.quarry, |target| {
        world.sensor_sees(eyes, target)
    })?;
    crate::programs::within(eyes.centre, at, range)
        .then(|| (UnitId::new(AssetId::new(row.quarry).index()), at))
}

/// One entry of a Defend beacon's protect list as the compile reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protect {
    /// `my_commander`: the guards escort the seat's commander while it is
    /// inside the sphere.
    Commander,
    /// One of the seat's own beacons, by name or selector, resolved once when
    /// the row commits and held from then on, as a step pins its selector.
    Beacon(crate::interpreter::BeaconSpec),
}

/// The Defend settings a committed settings row writes, each only when the
/// row names it: a proto3 scalar at its default is silent, a `picket_scouts`
/// written as 0 stands the picket down, and a protect list replaces the one
/// the beacon has only when it holds an entry (as Build's lists do).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DefendEdit {
    /// `engagement_radius_pct`, 1 to 100.
    pub engagement_pct: Option<u8>,
    /// `pursue`.
    pub pursue: Option<Pursue>,
    /// `picket_scouts`.
    pub pickets: Option<u8>,
    /// The protect list, in order.
    pub protect: Option<Vec<Protect>>,
    /// `look_at_gunfire`.
    pub looks: Option<bool>,
}
