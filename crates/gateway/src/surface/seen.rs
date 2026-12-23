// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a seat has seen of its enemies' guns and Stakes' grades, for its
//! verifier scope (M6's `tamp2`; `docs/design/study.md`, section 4) and, the
//! guns, for its briefing (`tamp3`), as the Stakes but a core are too
//! (`known2`, decisions-log item 350); the guns and the Stakes
//! themselves, for `compose_tamper` (`tamp4a`); and which of its looks the view
//! tells it as remembered, a unit's among them (M7's `sense2-seen`;
//! [`out_of_sight`]).
//!
//! The Ledger warns a commander that works in an enemy gun's fire, and prices
//! the strip of a whole Stake by its grade. Both are facts of another seat's,
//! so each is told only as the seat itself learned it, through the match's
//! fog filter or the sim's own sighting table:
//!
//! * **in live vision**, what every viewer that sees the thing is told on the
//!   view feed (`ViewEntity`): a gun's kind and place, a Sentry's facing, a
//!   core's gun, and a Stake's grade in force; and to the seat, whether its
//!   picture's look of it is unconfirmed, unless the seat's commander sees it
//!   too ([`HeldLook::live`]);
//! * **remembered**, what the sighting table holds: a structure's kind, its
//!   place, when it was seen, when the seat was told, where that is later, and
//!   whether the look is unconfirmed. A Sentry's facing is not held, so none is
//!   told; nor is a Stake's grade. A core remembered has its gun, since which
//!   beacon is a seat's core never changes and is public from the first tick
//!   (the ruling the `max_hp` note in [`crate::surface::knowledge`]'s beacon
//!   summary records).
//!
//! A remembered gun whose place is in sight now is not told from memory: the
//! live look has said what stands there, and it may be nothing. Nor is one
//! whose column the seat has since seen something else on, a gun or not, nor
//! one of a seat that has left the match, whose structures fell with it and
//! whose leaving every seat is told. Any other whose place is out of sight is
//! told whatever has become of it since, because the structure table is never
//! read for it: a gun the seat's own force took down is told again whenever
//! its place is out of the seat's sight, since the sighting table keeps the
//! last sight of a thing alive, records no ruin, and forgets one only when a
//! Survey scout of the seat's re-checks its place, an Attack force of the
//! seat's comes to its Stake and finds it gone (M7's `reach1`,
//! decisions-log item 356 (2a)), or the seat needs the room for a newer
//! sighting (decisions-log item 343 (8)). A remembered Stake follows the
//! same rule ([`Surface::remembered_stakes`]), and so, too, a Stake the seat
//! saw had gone is told again once its place is out of sight, unless a raid
//! found it gone: the table records no absence (decisions-log item 349 (3)).
//!
//! **Never** the rote a gun runs, whether it is stripped, whether it is still
//! going up, or its Stake's doubt: those are its own seat's (AGENTS.md
//! section 7).

use std::collections::BTreeMap;

use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::json::Json;
use pharmakos_proto::said;
use pharmakos_sim::holdfast::Grade;
use pharmakos_sim::knowledge::{AssetId, AssetKind};
use pharmakos_sim::rote::Machine;
use pharmakos_sim::sight::rows::Height;
use pharmakos_sim::tables::{
    BeaconId, BeaconName, NOT_RUINED, QuarterTurns, SeatId, StructureId, StructureKind,
    parse_beacon_name,
};
use pharmakos_sim::world::World;
use pharmakos_verifier::KnownGun;

use crate::error::Error;
use crate::fog::{Audience, FogFilter, Viewer, Vision};
use crate::host::LiveVision;
use crate::surface::Surface;
use crate::surface::knowledge::{
    HeldLook, Remembered, beacon_of, core_beacon_of, push_step, sightings_of,
};
use crate::view;

/// An enemy Stake a seat has seen: whose, where, the seat's `e_NN` handle
/// for it with that handle's number, whether it is its owner's core, how long
/// ago the seat last saw it and was told, and whether the seat sees it now
/// (`in_sight`), which an age of 0 alone does not say.
pub(crate) struct KnownStake {
    pub(crate) owner: SeatId,
    pub(crate) at: Voxel,
    pub(crate) handle: String,
    number: u32,
    core: bool,
    told: HeldLook,
    in_sight: bool,
}

/// An enemy gun a seat has seen, as the verifier's scope holds it, with how
/// the seat holds the look it is told by, and whether it sees it now.
struct MarkedGun {
    gun: KnownGun,
    told: HeldLook,
    in_sight: bool,
}

/// The Stake of `stakes` nearest to `gun` by the straight line, of those its
/// owner is known to hold, the lowest handle first where two are as near:
/// which Stake a gun answers to is its own seat's to know (`study.md`,
/// section 3.5), so this is a guess. The operator measures and breaks a tie the
/// same way (`crates/operator/src/tamper.rs`), over the Stakes `list_beacons`
/// tells it, which are the same Stakes: both read memory through
/// [`Surface::remembered_stakes`].
pub(crate) fn nearest_stake<'a>(
    stakes: &'a [KnownStake],
    gun: &KnownGun,
) -> Option<&'a KnownStake> {
    // Two `i32`s are less than 2^32 apart, so a square is below 2^64 and three
    // of them never reach a `u128`'s end: nothing here saturates.
    let apart = |a: i32, b: i32| u128::from(a.abs_diff(b)).saturating_pow(2);
    stakes
        .iter()
        .filter(|stake| stake.owner == gun.owner)
        .min_by_key(|stake| {
            let square = apart(stake.at.x, gun.at.x)
                .saturating_add(apart(stake.at.y, gun.at.y))
                .saturating_add(apart(stake.at.z, gun.at.z));
            (square, stake.number)
        })
}

/// One known gun as the briefing tells it, `in_sight` where the seat sees it
/// now.
fn told_gun(marked: &MarkedGun) -> Result<Json, Error> {
    let MarkedGun {
        gun,
        told,
        in_sight,
    } = marked;
    let number = |value: i32| Json::Number(value.to_string());
    let mut entries = vec![
        (
            String::from("owner"),
            Json::String(crate::token::Subject::Seat(gun.owner).render()),
        ),
        (
            String::from("machine"),
            Json::String(gun.machine.wire_name().to_owned()),
        ),
        (
            String::from("at"),
            Json::Object(vec![
                (String::from("x"), number(gun.at.x)),
                (String::from("y"), number(gun.at.y)),
                (String::from("z"), number(gun.at.z)),
            ]),
        ),
    ];
    told.push_seen(&mut entries)?;
    // Written only where true, as the beacon list's `in_doubt` is.
    if *in_sight {
        entries.push((String::from("in_sight"), Json::Bool(true)));
    }
    told.push_told(&mut entries)?;
    push_step(told.seen_ms, &mut entries);
    Ok(Json::Object(entries))
}

/// One known Stake as the briefing tells it.
fn told_stake(stake: KnownStake) -> Result<Json, Error> {
    let number = |value: i32| Json::Number(value.to_string());
    let mut entries = vec![
        (
            String::from("owner"),
            Json::String(crate::token::Subject::Seat(stake.owner).render()),
        ),
        (String::from("name"), Json::String(stake.handle)),
        (
            String::from("at"),
            Json::Object(vec![
                (String::from("x"), number(stake.at.x)),
                (String::from("y"), number(stake.at.y)),
                (String::from("z"), number(stake.at.z)),
            ]),
        ),
    ];
    stake.told.push_seen(&mut entries)?;
    // Written only where true, as the beacon list's `in_doubt` is.
    if stake.in_sight {
        entries.push((String::from("in_sight"), Json::Bool(true)));
    }
    stake.told.push_told(&mut entries)?;
    push_step(stake.told.seen_ms, &mut entries);
    Ok(Json::Object(entries))
}

impl Surface {
    /// Every enemy gun `seat` has seen (the module doc), live ones at an age
    /// of 0 first, then the remembered, one a column at most. `vision` is the
    /// hosted world's own.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when a sim table lacks a column or
    /// holds a kind this build does not name, and as
    /// [`crate::surface::knowledge::sightings_of`].
    pub(crate) fn known_guns(
        &self,
        seat: SeatId,
        vision: &LiveVision,
    ) -> Result<Vec<KnownGun>, Error> {
        Ok(self
            .known_guns_marked(seat, vision)?
            .into_iter()
            .map(|marked| marked.gun)
            .collect())
    }

    /// [`Surface::known_guns`], each with whether the seat sees it now: an
    /// age of 0 does not say so, since a gun last seen on the tick a Lull
    /// began has that age out of sight too.
    ///
    /// # Errors
    ///
    /// As [`Surface::known_guns`].
    fn known_guns_marked(
        &self,
        seat: SeatId,
        vision: &LiveVision,
    ) -> Result<Vec<MarkedGun>, Error> {
        let world = self.host()?.world();
        let filter = FogFilter::new(self.fog_policy(), vision);
        let sees = |owner: SeatId, at: Voxel, top: Height| {
            filter.visible(
                Viewer::Seat(seat),
                &Audience::World {
                    owner: Some(owner),
                    at,
                    top,
                },
            )
        };
        let mut guns: Vec<MarkedGun> = guns_in_sight(world, seat, &sees)?
            .into_iter()
            .chain(core_guns_in_sight(world, seat, &sees)?)
            .map(|(asset, gun)| {
                Ok(MarkedGun {
                    gun,
                    told: HeldLook::live(self, seat, asset)?,
                    in_sight: true,
                })
            })
            .collect::<Result<_, Error>>()?;
        for (seen, machine) in last_seen(world, sightings_of(world, seat)?)?.into_values() {
            let Some(machine) = machine else {
                continue;
            };
            if seen.owner == seat
                || !is_in_match(world, seen.owner)
                || sees(seen.owner, seen.at, machine_top(world, machine))
            {
                continue;
            }
            guns.push(MarkedGun {
                gun: KnownGun {
                    owner: seen.owner,
                    machine,
                    at: seen.at,
                    facing: None,
                    age_ms: seen.age_ms,
                },
                told: seen.held(),
                in_sight: false,
            });
        }
        Ok(guns)
    }

    /// [`Surface::known_guns`] as the briefing tells them (`known_guns`, M6's
    /// `tamp3`): the freshest first, then by owner, place and machine, with no
    /// facing, which the view feed tells of a Sentry in sight.
    ///
    /// # Errors
    ///
    /// As [`Surface::known_guns`], and [`crate::error::Code::Internal`] for
    /// an age past the wire's `int32`.
    pub(crate) fn told_guns(&self, seat: SeatId) -> Result<Vec<Json>, Error> {
        let vision = LiveVision::of(self.host()?.world());
        let mut guns = self.known_guns_marked(seat, &vision)?;
        guns.sort_unstable_by_key(|MarkedGun { gun, .. }| {
            (
                gun.age_ms,
                gun.owner.raw(),
                (gun.at.x, gun.at.y, gun.at.z),
                gun.machine,
            )
        });
        guns.iter().map(told_gun).collect()
    }

    /// Every enemy Stake `seat` has seen (the module doc): those in its live
    /// vision, then those it remembers, less one whose place is in sight now,
    /// where the live look has said what stands, one whose column it has since
    /// seen something else on, so a fallen Stake never stands in for the one
    /// raised where it was, and one of a seat that has left the match.
    /// `vision` is the hosted world's own.
    ///
    /// # Errors
    ///
    /// As [`Surface::enemy_grades`], and as
    /// [`crate::surface::knowledge::sightings_of`].
    pub(crate) fn known_stakes(
        &self,
        seat: SeatId,
        vision: &LiveVision,
    ) -> Result<Vec<KnownStake>, Error> {
        let world = self.host()?.world();
        let beacons = world.beacons();
        // Each: the beacon, its owner, its place, how the seat holds the look
        // and whether it sees it now.
        let mut found: Vec<(u32, SeatId, Voxel, HeldLook, bool)> = Vec::new();
        for row in 0..beacons.ids().len() {
            if let Some(id) = self.enemy_beacon_in_sight(seat, vision, row)? {
                let owner = SeatId::new(at_row(beacons.seats(), row, "beacon seat")?);
                let at = view::voxel_of(at_row(beacons.positions(), row, "beacon position")?);
                let asset = AssetId::of_beacon(BeaconId::new(id)).map_err(|_| {
                    Error::internal(said!("beacon {}, in sight, has no asset id", id))
                })?;
                found.push((id, owner, at, HeldLook::live(self, seat, asset)?, true));
            }
        }
        for (id, at, owner, told) in self.remembered_stakes(seat, vision)? {
            if found.iter().all(|(held, ..)| *held != id) {
                found.push((id, owner, at, told, false));
            }
        }
        found
            .into_iter()
            .map(|(id, owner, at, told, in_sight)| {
                let unnamed = || {
                    Error::internal(said!(
                        "seat {} knows beacon {} and holds no handle for it",
                        seat.raw(),
                        id
                    ))
                };
                let handle = self
                    .views
                    .foreign_beacon_handle(Viewer::Seat(seat), id)
                    .ok_or_else(unnamed)?;
                let Some(BeaconName::Foreign(number)) = parse_beacon_name(&handle) else {
                    return Err(unnamed());
                };
                Ok(KnownStake {
                    owner,
                    at,
                    handle,
                    number,
                    core: core_beacon_of(world, owner) == Some(id),
                    told,
                    in_sight,
                })
            })
            .collect()
    }

    /// [`Surface::known_stakes`] as the briefing tells them (`known_stakes`,
    /// `known2`; decisions-log item 350): every one but a core, whose gun
    /// [`Surface::told_guns`] tells at its place, the freshest first, then by
    /// owner, place and handle.
    ///
    /// # Errors
    ///
    /// As [`Surface::known_stakes`], and [`crate::error::Code::Internal`] for
    /// an age past the wire's `int32`.
    pub(crate) fn told_stakes(&self, seat: SeatId) -> Result<Vec<Json>, Error> {
        let vision = LiveVision::of(self.host()?.world());
        let mut stakes = self.known_stakes(seat, &vision)?;
        stakes.retain(|stake| !stake.core);
        stakes.sort_unstable_by_key(|stake| {
            (
                stake.told.seen_ms,
                stake.owner.raw(),
                (stake.at.x, stake.at.y, stake.at.z),
                stake.number,
            )
        });
        stakes.into_iter().map(told_stake).collect()
    }

    /// The enemy Stakes `seat` remembers and is still told of, each as its
    /// beacon id, the place it was last seen, its owner and how the seat holds
    /// the look ([`HeldLook`]), by column. A remembered Stake follows the module
    /// doc's rule for a remembered gun: not one whose place is in sight now,
    /// where the live look has said what stands (a Stake still standing there
    /// is told live, and one gone is told nowhere), not one whose column the
    /// seat has since seen something else on, so a fallen Stake never stands
    /// in for the one raised where it was, and not one of a seat that has left
    /// the match. `list_beacons`, `get_beacon` and `compose_tamper` all read
    /// this one list, so the operator, which reads the first, never names a
    /// Stake its seat sees is gone (decisions-log item 349).
    ///
    /// # Errors
    ///
    /// As [`crate::surface::knowledge::sightings_of`] and [`out_of_sight`].
    pub(crate) fn remembered_stakes<V: Vision>(
        &self,
        seat: SeatId,
        vision: &V,
    ) -> Result<Vec<(u32, Voxel, SeatId, HeldLook)>, Error> {
        let world = self.host()?.world();
        let filter = FogFilter::new(self.fog_policy(), vision);
        let mut stakes = Vec::new();
        for seen in out_of_sight(world, &filter, seat, sightings_of(world, seat)?)? {
            if seen.kind == AssetKind::Beacon {
                stakes.push((beacon_of(&seen)?, seen.at, seen.owner, seen.held()));
            }
        }
        Ok(stakes)
    }

    /// The grade in force at each enemy Stake in `seat`'s live vision, by the
    /// Stake's handle, which every viewer that sees it is told. `vision` is
    /// the hosted world's own.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when a beacon in sight has no grade,
    /// or no handle, which [`Surface::name_sightings`] gives it before any
    /// verification.
    pub(crate) fn enemy_grades(
        &self,
        seat: SeatId,
        vision: &LiveVision,
    ) -> Result<Vec<(String, Grade)>, Error> {
        let world = self.host()?.world();
        let mut grades = Vec::new();
        for row in 0..world.beacons().ids().len() {
            let Some(id) = self.enemy_beacon_in_sight(seat, vision, row)? else {
                continue;
            };
            let handle = self
                .views
                .foreign_beacon_handle(Viewer::Seat(seat), id)
                .ok_or_else(|| {
                    Error::internal(said!(
                        "seat {} sees beacon {} and holds no handle for it",
                        seat.raw(),
                        id
                    ))
                })?;
            let grade = world.grade_in_force(BeaconId::new(id)).ok_or_else(|| {
                Error::internal(said!("beacon {}, in sight, has no grade in force", id))
            })?;
            grades.push((handle, grade));
        }
        Ok(grades)
    }
}

/// A thing seen on a column, and the gun it is, where it is one.
type Seen = (Remembered, Option<Machine>);

/// The last thing seen on each column, of `sightings`: the freshest, a gun or a
/// Stake or neither, and the gun it is; a gun before anything else seen as
/// freshly. What moves or lies about stands on no column and is left out.
///
/// # Errors
///
/// As [`beacon_of`].
fn last_seen(
    world: &World,
    sightings: Vec<Remembered>,
) -> Result<BTreeMap<(i32, i32), Seen>, Error> {
    let mut last: BTreeMap<(i32, i32), Seen> = BTreeMap::new();
    for remembered in sightings {
        let machine = match remembered.kind {
            AssetKind::Structure => remembered.blueprint.and_then(Machine::of_kind),
            AssetKind::Beacon => (core_beacon_of(world, remembered.owner)
                == Some(beacon_of(&remembered)?))
            .then_some(Machine::Core),
            AssetKind::Commander | AssetKind::Unit | AssetKind::Wreck | AssetKind::Unknown => {
                continue;
            }
        };
        let key = |(seen, machine): &Seen| (seen.age_ms, machine.is_none(), seen.asset);
        let column = (remembered.at.x, remembered.at.y);
        let found = (remembered, machine);
        match last.get(&column) {
            Some(held) if key(held) <= key(&found) => {}
            Some(_) | None => {
                last.insert(column, found);
            }
        }
    }
    Ok(last)
}

/// Of `looks`, those the view tells `seat` it remembers (M7's `sense2-seen`;
/// `GetViewResponse.remembered`): every other seat's unit and commander, and
/// every Stake and structure by the module doc's rule for a remembered gun, less
/// what a seat that has left the match held. Whether a unit is in sight is the
/// caller's to say, since the unit itself, and not its place, is what a view
/// lists.
///
/// # Errors
///
/// As [`beacon_of`], and [`crate::error::Code::Internal`] for a look of a
/// structure that does not hold what it was.
pub(crate) fn out_of_sight<V: Vision>(
    world: &World,
    filter: &FogFilter<'_, V>,
    seat: SeatId,
    looks: Vec<Remembered>,
) -> Result<Vec<Remembered>, Error> {
    let others = |look: &Remembered| look.owner != seat && is_in_match(world, look.owner);
    let mut contacts: Vec<Remembered> = looks
        .iter()
        .filter(|look| matches!(look.kind, AssetKind::Commander | AssetKind::Unit) && others(look))
        .copied()
        .collect();
    for (look, _) in last_seen(world, looks)?.into_values() {
        let top = match (look.kind, look.blueprint) {
            (AssetKind::Structure, Some(kind)) => {
                pharmakos_sim::sight::structure_top(world.rules(), kind)
            }
            (AssetKind::Structure, None) => {
                return Err(Error::internal(
                    "a seat remembers a structure and not what it was",
                ));
            }
            _ => world.rules().beacon_row().heights.top,
        };
        let in_sight = filter.visible(
            Viewer::Seat(seat),
            &Audience::World {
                owner: Some(look.owner),
                at: look.at,
                top,
            },
        );
        if others(&look) && !in_sight {
            contacts.push(look);
        }
    }
    Ok(contacts)
}

/// Whether `owner` is still in the match: one the seat table does not hold
/// is not.
fn is_in_match(world: &World, owner: SeatId) -> bool {
    let seats = world.seats();
    seats
        .seats()
        .iter()
        .position(|held| *held == owner.raw())
        .is_some_and(|index| seats.is_alive(index))
}

/// One column of a sim table at `row`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a column shorter than its table.
fn at_row<T: Copy>(column: &[T], row: usize, name: &'static str) -> Result<T, Error> {
    column
        .get(row)
        .copied()
        .ok_or_else(|| Error::internal(said!("a sim table has no {} in row {}", name, row)))
}

/// How high a gun of `machine` stands to be seen: its structure kind's
/// `top_height_voxels`, or a core's Stake's.
fn machine_top(world: &World, machine: Machine) -> Height {
    let rules = world.rules();
    match machine {
        Machine::Structure(kind) => pharmakos_sim::sight::structure_top(rules, kind),
        Machine::Core => rules.beacon_row().heights.top,
    }
}

/// Other seats' guns in `seat`'s live vision that are structures: standing or
/// going up, never a ruin, each with a Sentry's facing.
///
/// # Errors
///
/// As [`Surface::known_guns`].
fn guns_in_sight(
    world: &World,
    seat: SeatId,
    sees: &impl Fn(SeatId, Voxel, Height) -> bool,
) -> Result<Vec<(AssetId, KnownGun)>, Error> {
    let structures = world.structures();
    let mut guns = Vec::new();
    for row in 0..structures.ids().len() {
        let owner = SeatId::new(at_row(structures.seats(), row, "structure seat")?);
        // A ruin is nobody's, as a freed row is.
        if at_row(structures.frees(), row, "structure free flag")?
            || !at_row(structures.hit_points(), row, "structure hit points")?.is_alive()
            || at_row(structures.ruined_at(), row, "structure ruined-at tick")? != NOT_RUINED
            || !owner.is_some()
            || owner == seat
        {
            continue;
        }
        let raw = at_row(structures.kinds(), row, "structure kind")?;
        let kind = StructureKind::from_id(raw).ok_or_else(|| {
            Error::internal(said!(
                "a structure row holds kind {}, which this build does not name",
                raw
            ))
        })?;
        let Some(machine) = Machine::of_kind(kind) else {
            continue;
        };
        let at = view::voxel_of(at_row(structures.positions(), row, "structure position")?);
        if !sees(owner, at, machine_top(world, machine)) {
            continue;
        }
        let facing = if kind == StructureKind::Sentry {
            let turns = at_row(structures.rotations(), row, "structure rotation")?;
            Some(QuarterTurns::new(u32::from(turns)).ok_or_else(|| {
                Error::internal(said!(
                    "a Sentry holds a rotation of {}, past the sim's three",
                    turns
                ))
            })?)
        } else {
            None
        };
        let id = at_row(structures.ids(), row, "structure id")?;
        let asset = AssetId::of_structure(StructureId::new(id))
            .map_err(|_| Error::internal(said!("structure {}, in sight, has no asset id", id)))?;
        let gun = KnownGun {
            owner,
            machine,
            at,
            facing,
            age_ms: 0,
        };
        guns.push((asset, gun));
    }
    Ok(guns)
}

/// Other seats' cores in `seat`'s live vision, each a gun: every viewer that
/// sees a core is told the reach of its gun.
///
/// # Errors
///
/// As [`Surface::known_guns`].
fn core_guns_in_sight(
    world: &World,
    seat: SeatId,
    sees: &impl Fn(SeatId, Voxel, Height) -> bool,
) -> Result<Vec<(AssetId, KnownGun)>, Error> {
    let beacons = world.beacons();
    let mut guns = Vec::new();
    for row in 0..beacons.ids().len() {
        let owner = SeatId::new(at_row(beacons.seats(), row, "beacon seat")?);
        if at_row(beacons.frees(), row, "beacon free flag")?
            || !at_row(beacons.hit_points(), row, "beacon hit points")?.is_alive()
            || !owner.is_some()
            || owner == seat
            || core_beacon_of(world, owner) != Some(at_row(beacons.ids(), row, "beacon id")?)
        {
            continue;
        }
        let at = view::voxel_of(at_row(beacons.positions(), row, "beacon position")?);
        if sees(owner, at, machine_top(world, Machine::Core)) {
            let id = at_row(beacons.ids(), row, "beacon id")?;
            let asset = AssetId::of_beacon(BeaconId::new(id))
                .map_err(|_| Error::internal(said!("beacon {}, in sight, has no asset id", id)))?;
            let gun = KnownGun {
                owner,
                machine: Machine::Core,
                at,
                facing: None,
                age_ms: 0,
            };
            guns.push((asset, gun));
        }
    }
    Ok(guns)
}

#[cfg(test)]
mod tests {
    use super::{HeldLook, KnownStake, nearest_stake};
    use pharmakos_proto::gp::v1::Voxel;
    use pharmakos_sim::rote::Machine;
    use pharmakos_sim::tables::SeatId;

    /// The nearest Stake of the gun's own seat by the straight line, height
    /// counted, whatever nearer Stake another seat holds; the lowest handle
    /// where two are as near; and none where its seat has none known.
    #[test]
    fn a_guns_stake_is_the_nearest_its_own_seat_is_known_to_hold() {
        let [theirs, third, neither] = [1, 2, 3].map(SeatId::new);
        let stake = |number: u32, owner, [x, y, z]: [i32; 3]| KnownStake {
            owner,
            at: Voxel { x, y, z },
            handle: format!("e_{number:02}"),
            number,
            core: false,
            told: HeldLook::NOW,
            in_sight: false,
        };
        let stakes = [
            stake(5, theirs, [10, 0, 0]),
            stake(4, theirs, [-10, 0, 0]),
            stake(3, theirs, [0, 0, 11]),
            stake(2, third, [1, 0, 0]),
            stake(1, theirs, [i32::MAX, i32::MIN, 0]),
        ];
        let of = |owner, stakes| {
            let gun = pharmakos_verifier::KnownGun {
                owner,
                machine: Machine::Core,
                at: Voxel { x: 0, y: 0, z: 0 },
                facing: None,
                age_ms: 0,
            };
            nearest_stake(stakes, &gun).map(|stake| stake.handle.clone())
        };
        assert_eq!(of(theirs, &stakes[..]).as_deref(), Some("e_04"), "a tie");
        assert_eq!(of(theirs, &stakes[2..]).as_deref(), Some("e_03"), "height");
        assert_eq!(of(theirs, &stakes[3..]).as_deref(), Some("e_01"), "far off");
        assert_eq!(of(third, &stakes[..]).as_deref(), Some("e_02"));
        assert_eq!(of(neither, &stakes[..]), None);
    }
}
