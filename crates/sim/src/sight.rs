// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Sight: the one sensor interface (S2's plan, E10), and which of a seat's
//! sensors tell it what they see (M7's `sense2-told`).
//!
//! # One sensor interface, two outputs
//!
//! Every source of sight is a [`Sensor`]: a beacon's sphere
//! (`beacon.sphere_radius_voxels`), a unit's vision radius from its kind's
//! rules row (`units.<kind>.vision_radius_voxels`, the commander's
//! `commander.vision_radius_voxels`), and a finished structure's from its row
//! (`structures.<kind>.vision_radius_voxels`); Defend's pickets join as
//! more sensors, and radar would be one more (item 138 (4) (c)).
//! The interface has two outputs: the **live view** the fog filter reads
//! ([`World::sight`], an owned [`Sight`] a host asks many times), and the
//! **knowledge store's sightings and reach** ([`crate::survey`], which walks
//! the same sensors through [`World::sensor_at`]).
//!
//! # Line of sight
//!
//! A sensor sees what stands inside its radius when no column between them
//! stands above the line from its eye to the thing's top (M7, decisions-log
//! items 351 and 353; `docs/design/sensing.md`, section 2): ground and walls
//! hide, and the sky never does. Its eye stands its kind's
//! `eye_height_voxels` above where it stands ([`Sensor::eye`]); what it looks
//! at is a [`Target`], a place and how high what stands there is (its kind's
//! `top_height_voxels`, or [`rows::Height::PLACE`] for a bare place). The
//! walk over the columns is [`line::clear`], over the world's own column tops
//! ([`Columns`]); it allocates nothing.
//!
//! # One question, asked in one place
//!
//! "Does this seat see this thing now" is [`World::seen_by`], and "does this
//! sensor" is [`World::sensor_sees`]: every weapon, mandate, sighting, feed
//! line and mark asks one of the two, and no reader walks the sensors to
//! answer it for itself. What a **seat is shown** is a narrower question,
//! asked in one place too: the told rule, below. Three places outside the
//! tick ask the same line of sight:
//!
//! * [`Sight::sees`], the owned copy a host holds, which carries the column
//!   tops it was built over ([`crate::pathing::surface::Tops`]);
//! * the frozen snapshot's threat sum (`crate::interpreter::cond`'s
//!   `row_threat`), which asks the hosted world's [`Sight`];
//! * the gateway's recompute key (`surface/watch.rs`'s `sight_key`), which
//!   changes when a sensor that tells the seat does.
//!
//! # The told rule: what a seat is shown
//!
//! A machine sees for itself, and its seat learns what it saw when the word
//! arrives (`docs/design/sensing.md`, sections 3 and 7; decisions-log items
//! 337 and 351): a seat is shown only what it has been told. So a sensor
//! **tells its seat** what it sees, as it sees it, in two cases, and no other
//! ([`World::told_sensor_at`]):
//!
//! * its looks go to the seat's own picture
//!   ([`crate::picture::Holder::Seat`]): a Stake in the group that speaks for
//!   the seat, a gun or a building homed to one, a unit standing at one;
//! * it is the seat's own commander, wherever it stands: a Push draws the
//!   commander and what it sees live (decisions-log item 360 (4)), and at the
//!   Push's close the seat's picture takes in what its commander saw
//!   ([`World::commanders_tell_their_seats`]).
//!
//! A scout in the field, and a Stake that no cable joins to the seat's group,
//! tell nothing until they report or the cable is whole. The four reads of the
//! rule are [`World::told_by`] and [`World::told_ground_shown_from`], and
//! [`Sight::told_sees`] and [`Sight::told_ground_shown_from`] on the owned
//! copy. The gateway shows a seat nothing by any other: [`World::seen_by`] and
//! [`Sight::sees`], every sensor of the seat's, are for the sim's own
//! mandates and for tests, and nothing a seat is told comes from them.
//!
//! # One definition of "inside a sphere"
//!
//! The arithmetic is the interpreter's own [`crate::interpreter::cond`]
//! `within`: integer squared distance in Q32.32 against the squared radius, no
//! square root (AGENTS.md section 4.2). [`Spheres`] answers it for the
//! spheres alone, as [`Sight`] does for every sensor, so neither restates it.
//!
//! # Why a value as well as a query
//!
//! A host answers "may this seat see that voxel" thousands of times a call,
//! from code that holds the surface mutably while it does -- so it cannot hold
//! a borrow of the world. [`World::spheres`] is the owned snapshot of what the
//! rule reads (each living beacon's owner and centre, and the radius), and
//! [`World::in_own_sphere`] is that snapshot asked once. Both reach the same
//! [`Spheres::contains`], which is the only place the rule is written.
//!
//! # What it does not model
//!
//! Nothing here is hashed state: a sensor is read off the hashed tables, and the
//! sightings a tick records from them are hashed where they are kept
//! ([`crate::tables::SightingTable`]). [`Spheres`] does **not** include a unit's
//! or a structure's own vision, which [`Sight`] does.

pub mod line;
pub mod peaks;
pub mod rows;

use crate::ids::Row;
use crate::knowledge::{AssetId, AssetKind};
use crate::math::fixed::Fx;
use crate::math::quantity::Hp;
use crate::pathing::surface::{Surface, Tops};
use crate::picture::Holder;
use crate::programs::within;
use crate::rules::RulesTable;
use crate::tables::{BeaconId, SeatId, StructureId, StructureKind, UnitId, UnitKind};
use crate::world::World;
use line::End;
use rows::Height;

/// What a sensor is: the source its radius comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SensorKind {
    /// A living beacon's sphere, dormant or not, `beacon.sphere_radius_voxels`.
    Sphere,
    /// A living unit's own vision, its kind's `vision_radius_voxels`.
    Unit(UnitKind),
    /// A finished structure's own vision, its kind's `vision_radius_voxels`.
    Structure(StructureKind),
}

/// One source of sight (S2's plan, E10): whose it is, where it stands, how far
/// it sees, how high its eye stands, and what it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sensor {
    /// The seat that sees through it.
    pub seat: SeatId,
    /// Where it stands.
    pub centre: [Fx; 3],
    /// How far it sees, in Q16.16 voxels.
    pub radius: Fx,
    /// How high its eye stands above where it stands, its kind's
    /// `eye_height_voxels` (M7's `sense1a`; a Stake's sphere looks from its
    /// key-core, at `structures.beacon`'s).
    pub eye: Height,
    /// What it is.
    pub kind: SensorKind,
}

/// What a line of sight is drawn to: a place, and how high what stands there
/// is above it (M7's `sense1a`; `docs/design/sensing.md`, section 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    /// Where it stands.
    pub at: [Fx; 3],
    /// How high it stands to be seen: its kind's `top_height_voxels`, or
    /// [`Height::PLACE`] for a bare place.
    pub top: Height,
}

impl Target {
    /// A bare place: a voxel's top face ([`Height::PLACE`]).
    #[must_use]
    pub const fn place(at: [Fx; 3]) -> Target {
        Target {
            at,
            top: Height::PLACE,
        }
    }

    /// A unit of `kind` standing at `at`.
    #[must_use]
    pub const fn unit(rules: &RulesTable, kind: UnitKind, at: [Fx; 3]) -> Target {
        Target {
            at,
            top: rules.unit(kind).heights.top,
        }
    }

    /// A structure of `kind` standing at `at` ([`structure_top`]).
    #[must_use]
    pub const fn structure(rules: &RulesTable, kind: StructureKind, at: [Fx; 3]) -> Target {
        Target {
            at,
            top: structure_top(rules, kind),
        }
    }

    /// A Stake, by its key-core at `at`.
    #[must_use]
    pub const fn beacon(rules: &RulesTable, at: [Fx; 3]) -> Target {
        Target {
            at,
            top: rules.beacon_row().heights.top,
        }
    }

    /// The place a seat remembers a thing at, by what the sighting kept of it
    /// (its [`AssetKind`] and, for a structure, its blueprint). A unit's place
    /// is drawn to at the lowest top any unit kind has, whatever kind the
    /// sighting says it was: a sensor that would see the shortest unit there
    /// sees the place empty of any. An asset of no kind this build names, or
    /// a structure of no blueprint it names, is no target at all (`None`):
    /// nobody sees what the memory cannot say the height of.
    #[must_use]
    pub fn of_sighting(rules: &RulesTable, kind: u8, blueprint: u8, at: [Fx; 3]) -> Option<Target> {
        Some(match AssetKind::from_id(kind)? {
            AssetKind::Commander => Target::unit(rules, UnitKind::Commander, at),
            AssetKind::Unit => Target {
                at,
                top: UnitKind::ALL
                    .into_iter()
                    .filter(|kind| *kind != UnitKind::Commander)
                    .map(|kind| rules.unit(kind).heights.top)
                    .min()?,
            },
            AssetKind::Beacon => Target::beacon(rules, at),
            AssetKind::Structure => {
                Target::structure(rules, StructureKind::from_id(blueprint)?, at)
            }
            // A wreck lies where it fell, and a sighting of an unknown thing
            // keeps only its place: each is drawn to at that place.
            AssetKind::Unknown | AssetKind::Wreck => Target::place(at),
        })
    }
}

/// What a seat's commander sees now, as one question: the world as it stands
/// or the owned copy a host holds ([`Sight::commander_sees`]). What a reader
/// outside the tick that asks for a seat takes, so that it can be handed the
/// world it already borrows rather than a copy of it. It is asked outside a
/// decision (the frozen snapshot's ranking, in a Lull), so it carries no
/// meter; a decision asks the same of the world with its meter, so a Lull's
/// ranking is the Push's (M7's `sense1b`: a playbook's conditions read what
/// the commander sees; `sensing.md`, section 4, question 2; item 351).
pub trait Seer {
    /// Whether `seat`'s commander's eyes see `target`: the sensors whose
    /// looks go where its own do ([`World::commander_picture`]).
    fn seat_sees(&self, seat: SeatId, target: Target) -> bool;
}

impl Seer for World {
    fn seat_sees(&self, seat: SeatId, target: Target) -> bool {
        self.holder_sees(self.commander_picture(seat), target)
    }
}

impl Seer for Sight {
    fn seat_sees(&self, seat: SeatId, target: Target) -> bool {
        Sight::commander_sees(self, seat, target)
    }
}

/// How high a structure of `kind` stands to be seen: its row's
/// `top_height_voxels`. A wall or a cable has no row: it is ground, so a line
/// is drawn to its voxel's top face, [`Height::PLACE`], the rule a voxel of
/// ground is seen by.
#[must_use]
pub const fn structure_top(rules: &RulesTable, kind: StructureKind) -> Height {
    match rules.structure(kind) {
        Some(row) => row.heights.top,
        None => Height::PLACE,
    }
}

/// The ground a line of sight is walked over: each column's top surface
/// ([`End`]'s scale), `i32::MIN` off the map. The world's own
/// ([`Surface`]) and the owned copy a host holds ([`Tops`]) are the two.
pub trait Columns {
    /// The top surface of the column at `(x, y)`.
    fn surface_at(&self, x: i32, y: i32) -> i32;
}

impl Columns for Surface {
    fn surface_at(&self, x: i32, y: i32) -> i32 {
        Surface::surface_at(self, x, y)
    }
}

impl Columns for Tops {
    fn surface_at(&self, x: i32, y: i32) -> i32 {
        Tops::surface_at(self, x, y)
    }
}

/// A column's open face (M7's `sense1a`): what of the column at `(x, y)` a
/// sensor can see of the ground, from the lowest top surface among it and the
/// four columns beside it on the map to the higher of its own and that lowest
/// one. A sensor sees a column's ground by a line to the face's `top`
/// ([`Sensor::sees_ground`]); a changed column is drawn from the face's
/// `floor` up. So a wall shows its foot, a crater is seen into at its rim's
/// height and drawn from its own floor, and what lies under the face, a
/// tunnel under ground nobody opened, stays unseen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Face {
    /// The lowest voxel shown: the solid voxel the lowest surface stands on.
    pub floor: i32,
    /// The height a line to the column's ground is drawn to, on
    /// [`line::End`]'s scale.
    pub top: i32,
}

/// The open face of the column at `(x, y)` ([`Face`]), or `None` off the map.
#[must_use]
pub fn open_face<C: Columns + ?Sized>(columns: &C, x: i32, y: i32) -> Option<Face> {
    let own = columns.surface_at(x, y);
    if own == i32::MIN {
        return None;
    }
    let beside = [
        x.checked_sub(1).map(|x| (x, y)),
        x.checked_add(1).map(|x| (x, y)),
        y.checked_sub(1).map(|y| (x, y)),
        y.checked_add(1).map(|y| (x, y)),
    ];
    let lowest_beside = beside
        .into_iter()
        .flatten()
        .map(|(x, y)| columns.surface_at(x, y))
        // A column off the map stands nowhere and opens nothing.
        .filter(|surface| *surface != i32::MIN)
        .min()
        // E7: a column with no neighbour on the map (a map one column wide) is its own face
        .unwrap_or(own);
    Some(Face {
        floor: own.min(lowest_beside).checked_sub(1)?,
        top: own.max(lowest_beside),
    })
}

/// The told rule (the module docs): whether `sensor`, whose looks go to
/// `holder`, tells `seat` what it sees as it sees it.
pub(crate) fn tells(sensor: &Sensor, holder: Option<Holder>, seat: SeatId) -> bool {
    sensor.seat == seat
        && (speaks_for(holder, seat) || sensor.kind == SensorKind::Unit(UnitKind::Commander))
}

/// Whether what `holder` is told, `seat` is told: `holder` is the seat's own
/// picture, held by the group that speaks for it. The one test of what is in
/// touch: of the told rule ([`tells`]), and of the last reports
/// (`crates/sim/src/world/reports.rs`).
pub(crate) fn speaks_for(holder: Option<Holder>, seat: SeatId) -> bool {
    holder == Some(Holder::Seat(seat))
}

/// One end of a line at `at`, `over` voxels above where it stands: the column
/// it floors onto, and its height on the surface scale. `None` past an
/// `i16`, which no table the sim loads reaches (`rules.rs`'s
/// `height_room_of`) and which is seen by nobody, as a point off every map is.
pub(crate) fn end(at: [Fx; 3], over: Height) -> Option<End> {
    let [x, y, z] = at;
    Some(End {
        x: i16::try_from(x.floor_voxels()).ok()?,
        y: i16::try_from(y.floor_voxels()).ok()?,
        height: i16::try_from(z.floor_voxels().checked_add(i32::from(over.voxels()))?).ok()?,
    })
}

/// How a sensor takes things in: by sight, or by a Sensor Spire's pulse, which
/// asks its radius alone and no line (`sensing.md`, section 6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gaze {
    /// Inside the radius and with a clear line ([`Sensor::sees`]).
    Sight,
    /// Inside the radius, whatever stands between.
    Pulse,
}

impl Gaze {
    /// Whether `sensor` takes in `target` over the ground `columns` are.
    pub(crate) fn takes_in<C: Columns + ?Sized>(
        self,
        sensor: &Sensor,
        columns: &C,
        target: Target,
    ) -> bool {
        match self {
            Gaze::Sight => sensor.sees(columns, target),
            Gaze::Pulse => within(target.at, sensor.centre, sensor.radius),
        }
    }

    /// Whether `sensor` takes in the ground of the column at `(x, y)`.
    pub(crate) fn takes_in_ground<C: Columns + ?Sized>(
        self,
        sensor: &Sensor,
        columns: &C,
        x: i32,
        y: i32,
    ) -> bool {
        match self {
            Gaze::Sight => sensor.sees_ground(columns, x, y),
            Gaze::Pulse => ground_place(columns, x, y)
                .is_some_and(|(at, _)| within(at, sensor.centre, sensor.radius)),
        }
    }
}

/// The top of the open face of the column at `(x, y)` ([`open_face`]): as a
/// place, and as the end of a line to it. `None` off the map and past a voxel
/// length, which no map reaches.
fn ground_place<C: Columns + ?Sized>(columns: &C, x: i32, y: i32) -> Option<([Fx; 3], End)> {
    let face = open_face(columns, x, y)?;
    let end = End {
        x: i16::try_from(x).ok()?,
        y: i16::try_from(y).ok()?,
        height: i16::try_from(face.top).ok()?,
    };
    Some(([end.x, end.y, end.height].map(Fx::from_voxels), end))
}

impl Sensor {
    /// Whether this sensor sees `target`: inside its radius, asked first, and
    /// with no column between its eye and the target's top standing above
    /// the line ([`line::clear`]; `sensing.md`, section 2).
    #[must_use]
    pub fn sees<C: Columns + ?Sized>(&self, columns: &C, target: Target) -> bool {
        self.sees_metered(columns, target, &())
    }

    /// [`Sensor::sees`], reporting to `meter` ([`crate::seams::Meter`]) each
    /// column its line asks the ground about, one row read a column. What it
    /// answers is [`Sensor::sees`]'s.
    pub fn sees_metered<C: Columns + ?Sized, M: crate::seams::Meter + ?Sized>(
        &self,
        columns: &C,
        target: Target,
        meter: &M,
    ) -> bool {
        if !within(target.at, self.centre, self.radius) {
            return false;
        }
        let (Some(from), Some(to)) = (end(self.centre, self.eye), end(target.at, target.top))
        else {
            return false;
        };
        // A line asks at most `|dx| + |dy|` columns, each once, so the count
        // stays far inside a `usize`.
        let asked = core::cell::Cell::new(0_usize);
        let clear = line::clear(
            |x, y| {
                asked.set(asked.get().saturating_add(1));
                columns.surface_at(x, y)
            },
            from,
            to,
        );
        meter.rows(asked.get());
        clear
    }

    /// Whether this sensor sees the ground of the column at `(x, y)`: the top
    /// of its open face ([`open_face`]), inside the radius and in line of
    /// sight. What a viewer is shown of a column that changed is asked this
    /// way, a column at a time.
    #[must_use]
    pub fn sees_ground<C: Columns + ?Sized>(&self, columns: &C, x: i32, y: i32) -> bool {
        let Some((at, to)) = ground_place(columns, x, y) else {
            return false;
        };
        if !within(at, self.centre, self.radius) {
            return false;
        }
        let Some(from) = end(self.centre, self.eye) else {
            return false;
        };
        line::clear(|x, y| columns.surface_at(x, y), from, to)
    }
}

/// The live view's output of the sensor interface: every seat's sensors and
/// the ground's column tops, owned, for a host that asks many times while the
/// world moves on ([`World::sight`]).
///
/// Rebuild it after anything that can move, place or lose a sensor, or change
/// the ground: a stale one draws last tick's sight.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Sight {
    sensors: Vec<Sensor>,
    /// Whose picture each sensor's looks go to, in the walk's order (M7's
    /// `sense1b`); `None` for a sensor of no seat.
    holders: Vec<Option<Holder>>,
    /// Each seat's commander's eyes, by seat id
    /// ([`World::commander_picture`]).
    eyes: Vec<Holder>,
    tops: Tops,
}

impl Sight {
    /// True when `target` is seen by one of `seat`'s sensors, as
    /// [`World::seen_by`] answers it. What the seat is *shown* is
    /// [`Sight::told_sees`]'s question.
    #[must_use]
    pub fn sees(&self, seat: SeatId, target: Target) -> bool {
        self.sensors
            .iter()
            .filter(|sensor| sensor.seat == seat)
            .any(|sensor| sensor.sees(&self.tops, target))
    }

    /// True when `target` is seen by `seat`'s commander's eyes, as
    /// [`Seer::seat_sees`] answers it of the world: the sensors whose looks
    /// go where the commander's do.
    #[must_use]
    pub fn commander_sees(&self, seat: SeatId, target: Target) -> bool {
        let Some(eyes) = self.eyes.get(usize::from(seat.raw())).copied() else {
            return false;
        };
        self.sensors
            .iter()
            .zip(&self.holders)
            .filter(|(_, holder)| **holder == Some(eyes))
            .any(|(sensor, _)| sensor.sees(&self.tops, target))
    }

    /// True when something of `top` height standing on `voxel` is seen by one
    /// of `seat`'s sensors. A coordinate outside the fixed-point range is off
    /// every map and is seen by nobody.
    #[must_use]
    pub fn sees_at(&self, seat: SeatId, voxel: [i32; 3], top: Height) -> bool {
        point_of(voxel).is_some_and(|at| self.sees(seat, Target { at, top }))
    }

    /// The lowest voxel of the column at `(x, y)` that `seat`'s sensors open,
    /// when one of them sees the column's ground ([`Sensor::sees_ground`]),
    /// as [`World::ground_shown_from`] answers it: the column's open face
    /// ([`open_face`]). `None` when no sensor of the seat sees its ground.
    #[must_use]
    pub fn ground_shown_from(&self, seat: SeatId, x: i32, y: i32) -> Option<i32> {
        self.sensors
            .iter()
            .filter(|sensor| sensor.seat == seat)
            .any(|sensor| sensor.sees_ground(&self.tops, x, y))
            .then(|| open_face(&self.tops, x, y))
            .flatten()
            .map(|face| face.floor)
    }

    /// Every sensor that tells `seat` what it sees as it sees it (the told
    /// rule, the module docs), as [`World::told_sensor_at`] walks them.
    fn told_sensors(&self, seat: SeatId) -> impl Iterator<Item = &Sensor> {
        self.sensors
            .iter()
            .zip(&self.holders)
            .filter(move |(sensor, holder)| tells(sensor, **holder, seat))
            .map(|(sensor, _)| sensor)
    }

    /// True when `target` is seen by a sensor that tells `seat` what it sees,
    /// as [`World::told_by`] answers it: what the seat may be shown of the
    /// world as it stands (`sensing.md`, section 7).
    #[must_use]
    pub fn told_sees(&self, seat: SeatId, target: Target) -> bool {
        self.told_sensors(seat)
            .any(|sensor| sensor.sees(&self.tops, target))
    }

    /// The lowest voxel of the column at `(x, y)` that `seat` is shown, when a
    /// sensor that tells it what it sees sees the column's ground, as
    /// [`World::told_ground_shown_from`] answers it.
    #[must_use]
    pub fn told_ground_shown_from(&self, seat: SeatId, x: i32, y: i32) -> Option<i32> {
        self.told_sensors(seat)
            .any(|sensor| sensor.sees_ground(&self.tops, x, y))
            .then(|| open_face(&self.tops, x, y))
            .flatten()
            .map(|face| face.floor)
    }

    /// Every sensor, in the order [`World::sensor_at`] walks them.
    #[must_use]
    pub fn sensors(&self) -> &[Sensor] {
        &self.sensors
    }
}

/// Every living beacon's sphere, as an owned value a host can hold while the
/// world moves on.
///
/// Built by [`World::spheres`]. Rebuild it after anything that can place, lose
/// or move a beacon: a stale one draws last tick's spheres.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Spheres {
    /// One entry per living beacon: the seat that owns it, its centre and its
    /// sphere's radius in whole voxels, grown by a finished Resonance Spire
    /// ([`crate::spire::radius_voxels`]; S3's plan, E3).
    centres: Vec<(u8, [Fx; 3], i16)>,
}

impl Spheres {
    /// True when `voxel` lies inside the sphere of one of `seat`'s own living
    /// beacons.
    ///
    /// The voxel is measured from its own lowest corner -- the point a
    /// position floors onto -- so "the voxel a beacon stands in" and "the
    /// voxel a sphere reaches" are measured from the same place. A coordinate
    /// outside the fixed-point range is off every map this project makes and
    /// is seen by nobody.
    #[must_use]
    pub fn contains(&self, seat: SeatId, voxel: [i32; 3]) -> bool {
        let Some(point) = point_of(voxel) else {
            return false;
        };
        self.centres
            .iter()
            .filter(|(owner, _, _)| *owner == seat.raw())
            .any(|(_, centre, radius)| within(point, *centre, Fx::from_voxels(*radius)))
    }

    /// How many living beacons the snapshot holds, every seat's together.
    #[must_use]
    pub fn len(&self) -> usize {
        self.centres.len()
    }

    /// True when no beacon is alive.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.centres.is_empty()
    }

    /// Each living beacon's sphere radius, in whole voxels, in beacon row
    /// order: the base, or a Spire's larger sphere (S3's plan, E3).
    pub fn radii_voxels(&self) -> impl Iterator<Item = i32> + '_ {
        self.centres.iter().map(|(_, _, radius)| i32::from(*radius))
    }
}

/// One whole voxel as the fixed-point point a squared distance is taken to.
#[must_use]
pub fn point_of(voxel: [i32; 3]) -> Option<[Fx; 3]> {
    let [x, y, z] = voxel;
    Some([
        Fx::from_voxels(i16::try_from(x).ok()?),
        Fx::from_voxels(i16::try_from(y).ok()?),
        Fx::from_voxels(i16::try_from(z).ok()?),
    ])
}

impl World {
    /// The asset's own eyes (M7's `sense1a`; `sensing.md`, section 4): its
    /// sensor as [`World::sensor_at`] walks it, or `None` when it has none (it
    /// is dead or freed, it is dark, or it is no seat's). What a gun, a
    /// raider and a challenge look through, rather than its seat's whole
    /// picture. An id its table no longer holds, freed or of an older
    /// generation, has no eyes.
    #[must_use]
    pub fn sensor_of(&self, asset: AssetId) -> Option<Sensor> {
        match asset.tag() {
            AssetId::TAG_UNIT => {
                let row = self.units().row_of(UnitId::new(asset.index())).ok()?;
                self.unit_sensor(row.index())
            }
            AssetId::TAG_STRUCTURE => {
                let row = self
                    .structures()
                    .row_of(StructureId::new(asset.index()))
                    .ok()?;
                self.structure_sensor(row.index())
            }
            AssetId::TAG_BEACON => {
                let row = self.beacons().row_of(BeaconId::new(asset.index())).ok()?;
                self.beacon_sensor(row.index(), &())
            }
            _ => None,
        }
    }

    /// Whether the unit in `row` sees `target` through its own eyes
    /// ([`World::sensor_of`]'s rule for a unit). It allocates nothing.
    pub(crate) fn stake_row_sees(&self, row: usize, target: Target) -> bool {
        self.beacon_sensor(row, &())
            .is_some_and(|sensor| self.sensor_sees(&sensor, target))
    }

    /// Whether the unit in `row` sees `target` with its own eyes.
    pub(crate) fn unit_row_sees(&self, row: usize, target: Target) -> bool {
        self.unit_sensor(row)
            .is_some_and(|sensor| self.sensor_sees(&sensor, target))
    }

    /// Whether the unit in `row` sees the ground of the column at `(x, y)`
    /// through its own eyes ([`Sensor::sees_ground`]).
    pub(crate) fn unit_row_sees_ground(&self, row: usize, x: i32, y: i32) -> bool {
        self.unit_sensor(row)
            .is_some_and(|sensor| sensor.sees_ground(self.land().heights, x, y))
    }

    /// Whether `party` sees `target` (M7's `sense1a`; `sensing.md`, section 4):
    /// one of its living units whose sensor is on, an Attack beacon's force, one
    /// that goes on without its Stake, or a Defend beacon's guards and pickets.
    /// What a party that has gone out follows and gives up by. It allocates
    /// nothing.
    #[must_use]
    pub fn party_sees(&self, party: crate::attack::Party, target: Target) -> bool {
        let surface = self.land().heights;
        (0..crate::math::index::row(self.units().len()))
            .filter(|row| self.is_of_party(*row, party))
            .filter_map(|row| self.unit_sensor(row))
            .any(|sensor| sensor.sees(surface, target))
    }

    /// The sensor at position `at` of the walk over every sensor, and the
    /// position after it, or `None` once the walk is done (S2's plan, E10).
    ///
    /// The walk is a total order: every living beacon by row, then every
    /// living unit by row, then every finished structure a seat owns by row.
    /// Positions that hold no sensor are skipped, so a caller walks with
    /// `while let Some((sensor, next)) = world.sensor_at(at)` and allocates
    /// nothing.
    #[must_use]
    pub fn sensor_at(&self, at: usize) -> Option<(Sensor, usize)> {
        self.sensor_at_metered(at, &())
    }

    /// [`World::sensor_at`], reporting each position it reads to `meter`
    /// ([`crate::seams::Meter`]): one row a position, sensor or not, and none
    /// for the end of the walk. What it answers is [`World::sensor_at`]'s.
    pub(crate) fn sensor_at_metered<M: crate::seams::Meter + ?Sized>(
        &self,
        at: usize,
        meter: &M,
    ) -> Option<(Sensor, usize)> {
        let beacons = crate::math::index::row(self.beacons().len());
        let units = crate::math::index::row(self.units().len());
        let structures = crate::math::index::row(self.structures().len());
        let mut at = at;
        loop {
            let sensor = if at < beacons {
                self.beacon_sensor(at, meter)
            } else if at < beacons.saturating_add(units) {
                self.unit_sensor(at.saturating_sub(beacons))
            } else if at < beacons.saturating_add(units).saturating_add(structures) {
                self.structure_sensor(at.saturating_sub(beacons.saturating_add(units)))
            } else {
                return None;
            };
            meter.rows(1);
            at = at.saturating_add(1);
            if let Some(sensor) = sensor {
                return Some((sensor, at));
            }
        }
    }

    /// The beacon in `row` as a sensor: its sphere, while it is alive,
    /// dormant or not. A dormant beacon keeps its seal and its sphere powered
    /// off the key-core (item 10), so its sphere still sees, as
    /// [`World::spheres`] has it (decisions-log item 146).
    ///
    /// Its radius's Spire test reports the rows it reads to `meter`
    /// ([`crate::spire::metered::radius_at_row`]; decisions-log item 175,
    /// dunit part 2): a walk a decision's threat scan asks passes the
    /// decision's tally, any other `()`.
    fn beacon_sensor<M: crate::seams::Meter + ?Sized>(
        &self,
        row: usize,
        meter: &M,
    ) -> Option<Sensor> {
        self.beacons().id_of(Row::of_index(row)?)?;
        if !self.beacons().hit_points().get(row)?.is_alive() {
            return None;
        }
        let seat = SeatId::new(self.beacons().seats().get(row).copied()?);
        Some(Sensor {
            seat: seat.is_some().then_some(seat)?,
            centre: self.beacons().positions().get(row).copied()?,
            // The sphere as a sensor grows with a finished Spire (decision 6:
            // "the sphere's place in the sensor seam's sphere output").
            radius: Fx::from_voxels(crate::spire::metered::radius_at_row(
                self.rules(),
                self.beacons(),
                self.structures(),
                row,
                meter,
            )),
            eye: self.rules().beacon_row().heights.eye,
            kind: SensorKind::Sphere,
        })
    }

    /// The unit in `row` as a sensor: its kind's vision radius, while it is
    /// alive and its home beacon is not dormant. A dormant beacon's units are
    /// powered down and see nothing (decisions-log item 146); the commander is
    /// homed to no grid's dormancy and keeps its own sight.
    pub(crate) fn unit_sensor(&self, row: usize) -> Option<Sensor> {
        let units = self.units();
        if !units.hit_points().get(row)?.is_alive() {
            return None;
        }
        let seat = SeatId::new(units.seats().get(row).copied()?);
        let kind = UnitKind::from_id(units.kinds().get(row).copied()?)?;
        if kind != UnitKind::Commander && self.home_is_dark(*units.homes().get(row)?) {
            return None;
        }
        Some(Sensor {
            seat: seat.is_some().then_some(seat)?,
            centre: units.positions().get(row).copied()?,
            radius: Fx::from_voxels(self.rules().unit(kind).vision_radius_voxels),
            eye: self.rules().unit(kind).heights.eye,
            kind: SensorKind::Unit(kind),
        })
    }

    /// The structure in `row` as a sensor: its kind's vision radius, while a
    /// seat owns it, it stands and it is finished. A ruin is nobody's, and a
    /// structure going up has no capability until it is finished (spec
    /// section 7).
    ///
    /// A structure homed to a dormant beacon is powered down and sees nothing
    /// (decisions-log item 146).
    fn structure_sensor(&self, row: usize) -> Option<Sensor> {
        let structures = self.structures();
        if !structures.hit_points().get(row)?.is_alive()
            || *structures.building().get(row)?
            || self.home_is_dark(*structures.homes().get(row)?)
        {
            return None;
        }
        let seat = SeatId::new(structures.seats().get(row).copied()?);
        let kind = StructureKind::from_id(structures.kinds().get(row).copied()?)?;
        let rules = self.rules().structure(kind)?;
        Some(Sensor {
            seat: seat.is_some().then_some(seat)?,
            centre: structures.positions().get(row).copied()?,
            radius: Fx::from_voxels(rules.vision_radius_voxels),
            eye: rules.heights.eye,
            kind: SensorKind::Structure(kind),
        })
    }

    /// Whether `home` is a beacon this world still holds and it is dormant: the
    /// one thing that powers a unit's or a structure's sight down. No home, or
    /// a home since freed, is no grid and no dormancy.
    fn home_is_dark(&self, home: BeaconId) -> bool {
        self.beacons()
            .row_of(home)
            .ok()
            .and_then(|row| self.beacons().dormant().get(row.index()).copied())
            == Some(true)
    }

    /// The lowest voxel of the column at `(x, y)` that `seat`'s sensors open:
    /// its open face ([`open_face`]) when one of them, whichever it is, sees
    /// the column's ground ([`Sensor::sees_ground`]), else `None`. What the
    /// seat is *shown* is [`World::told_ground_shown_from`]'s.
    #[must_use]
    pub fn ground_shown_from(&self, seat: SeatId, x: i32, y: i32) -> Option<i32> {
        let surface = self.land().heights;
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.sensor_at(at) {
            at = next;
            if sensor.seat == seat && sensor.sees_ground(surface, x, y) {
                return open_face(surface, x, y).map(|face| face.floor);
            }
        }
        None
    }

    /// The next sensor that tells `seat` what it sees as it sees it (the told
    /// rule, the module docs), from position `at` of [`World::sensor_at`]'s
    /// walk, and the position after it; `None` once the walk is done. Read
    /// from the pictures as the last tick's end left them, and allocates
    /// nothing.
    #[must_use]
    pub fn told_sensor_at(&self, seat: SeatId, at: usize) -> Option<(Sensor, usize)> {
        let mut at = at;
        while let Some((sensor, next)) = self.sensor_at(at) {
            at = next;
            // E7: cannot miss: the walk gives the position after the sensor, which is past 0
            if tells(&sensor, self.holder_at_walk(next.saturating_sub(1)), seat) {
                return Some((sensor, next));
            }
        }
        None
    }

    /// Whether `target` is seen by a sensor that tells `seat` what it sees as
    /// it sees it ([`World::told_sensor_at`]): what the seat may be shown of
    /// the world as it stands (`sensing.md`, section 7). [`World::seen_by`]
    /// asks every sensor of the seat's, and is not what its player is shown.
    /// Allocates nothing.
    #[must_use]
    pub fn told_by(&self, seat: SeatId, target: Target) -> bool {
        let surface = self.land().heights;
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.told_sensor_at(seat, at) {
            at = next;
            if sensor.sees(surface, target) {
                return true;
            }
        }
        false
    }

    /// The lowest voxel of the column at `(x, y)` that `seat` is shown: its
    /// open face ([`open_face`]) when a sensor that tells the seat what it
    /// sees ([`World::told_sensor_at`]) sees the column's ground, else `None`.
    #[must_use]
    pub fn told_ground_shown_from(&self, seat: SeatId, x: i32, y: i32) -> Option<i32> {
        let surface = self.land().heights;
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.told_sensor_at(seat, at) {
            at = next;
            if sensor.sees_ground(surface, x, y) {
                return open_face(surface, x, y).map(|face| face.floor);
            }
        }
        None
    }

    /// Whether `sensor` sees `target` over the world's ground as it stands
    /// ([`Sensor::sees`]): the one question for a sensor.
    #[must_use]
    pub fn sensor_sees(&self, sensor: &Sensor, target: Target) -> bool {
        sensor.sees(self.land().heights, target)
    }

    /// Whether `sensor` takes in `target` over the world's ground as it stands,
    /// by `gaze` ([`Gaze`]).
    pub(crate) fn takes_in(&self, gaze: Gaze, sensor: &Sensor, target: Target) -> bool {
        gaze.takes_in(sensor, self.land().heights, target)
    }

    /// What a line of sight is drawn to for the asset at `row` of its table,
    /// as it stands now: a unit or a structure of its kind, or a Stake. `None`
    /// for a row the table does not hold.
    #[must_use]
    pub fn unit_target(&self, row: usize) -> Option<Target> {
        let kind = UnitKind::from_id(self.units().kinds().get(row).copied()?)?;
        let at = self.units().positions().get(row).copied()?;
        Some(Target::unit(self.rules(), kind, at))
    }

    /// As [`World::unit_target`], for the structure at `row`.
    #[must_use]
    pub fn structure_target(&self, row: usize) -> Option<Target> {
        let kind = StructureKind::from_id(self.structures().kinds().get(row).copied()?)?;
        let at = self.structures().positions().get(row).copied()?;
        Some(Target::structure(self.rules(), kind, at))
    }

    /// As [`World::unit_target`], for the Stake at `row`, by its key-core.
    #[must_use]
    pub fn beacon_target(&self, row: usize) -> Option<Target> {
        let at = self.beacons().positions().get(row).copied()?;
        Some(Target::beacon(self.rules(), at))
    }

    /// The asset `asset` names ([`AssetId`]) as it stands now, by its table's
    /// own row: `None` for an id no table holds.
    #[must_use]
    pub fn asset_target(&self, asset: u32) -> Option<Target> {
        let id = AssetId::new(asset);
        match id.tag() {
            AssetId::TAG_UNIT => {
                self.unit_target(self.units().row_of(UnitId::new(id.index())).ok()?.index())
            }
            AssetId::TAG_STRUCTURE => self.structure_target(
                self.structures()
                    .row_of(StructureId::new(id.index()))
                    .ok()?
                    .index(),
            ),
            AssetId::TAG_BEACON => self.beacon_target(
                self.beacons()
                    .row_of(BeaconId::new(id.index()))
                    .ok()?
                    .index(),
            ),
            _ => None,
        }
    }

    /// The place the sighting in `slot` of the seat's memory keeps
    /// ([`Target::of_sighting`]).
    #[must_use]
    pub fn sighting_target(&self, slot: usize) -> Option<Target> {
        let table = self.sightings();
        Target::of_sighting(
            self.rules(),
            table.kinds().get(slot).copied()?,
            table.blueprints().get(slot).copied()?,
            table.places().get(slot).copied()?,
        )
    }

    /// Whether `target` is seen this tick by some sensor of `seat`'s, told to
    /// the seat or not ([`World::sensor_at`], [`World::sensor_sees`]; what the
    /// seat is shown is [`World::told_by`]'s question). A
    /// dormant beacon's dark units and structures are no sensors, and a core's
    /// sphere still is (decisions-log item 146).
    ///
    /// It walks every sensor for each candidate target, so its cost is
    /// targets times sensors per tick; G3'-real's tick-time gate measures it.
    ///
    /// What the seat's whole picture gates (the owner's answer of 2026-10-20,
    /// narrowed by M7's `sense1a`, decisions-log item 354, and by
    /// `sense1b2-marks`, from which a mortar shells the place a mark names): a
    /// breach's aim, the threats a Defend beacon answers and the
    /// beacons an Attack retargets to. A gun or a raider chooses by its own
    /// eyes ([`World::sensor_of`]) and a force follows by its own
    /// ([`World::party_sees`]). Range is still the weapon's own
    /// squared-distance test. The friendly-fire tests read the friends the gun
    /// knows of (`sensing.md`, section 4.1) and never the seat's whole picture,
    /// and a shell already in flight lands whatever is seen. Walked sensor by
    /// sensor, so nothing allocates inside the tick.
    #[must_use]
    pub fn seen_by(&self, seat: SeatId, target: Target) -> bool {
        self.seen_by_metered(seat, target, &())
    }

    /// [`World::seen_by`], reporting the sensor positions its walk reads to
    /// `meter` ([`crate::seams::Meter`]), up to the sensor that sees the point
    /// or the end. What it answers is [`World::seen_by`]'s.
    pub(crate) fn seen_by_metered<M: crate::seams::Meter + ?Sized>(
        &self,
        seat: SeatId,
        target: Target,
        meter: &M,
    ) -> bool {
        let surface = self.land().heights;
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.sensor_at_metered(at, meter) {
            at = next;
            if sensor.seat == seat && sensor.sees_metered(surface, target, meter) {
                return true;
            }
        }
        false
    }

    /// The unit in `row` as a **Survey scout**'s sensor, with the Survey
    /// beacon it is homed to (S2's `surv`): a living scout whose sensor is on
    /// ([`World::sensor_at`]'s rule for a unit) and whose home is a living
    /// beacon carrying the Survey writ, or that is still out by such a writ
    /// ([`crate::survey::is_survey_scout`]), with whose it is. A Defend beacon's pickets are scouts
    /// too, and are not this: they warn, they do not survey.
    ///
    /// The Survey half of this module: [`crate::survey`] marks the explored
    /// cells and files its reports through this sensor, and only through it.
    pub(crate) fn survey_scout_sensor(&self, row: usize) -> Option<(Sensor, crate::attack::Party)> {
        let sensor = self.unit_sensor(row)?;
        if sensor.kind != SensorKind::Unit(UnitKind::Scout) {
            return None;
        }
        let party = self.party_of(row)?;
        crate::survey::is_survey_scout(self, row).then_some((sensor, party))
    }

    /// The live view's output of the sensor interface: every sensor, owned
    /// ([`Sight`]). Allocates; a host's question, never asked inside a tick.
    #[must_use]
    pub fn sight(&self) -> Sight {
        let mut sensors = Vec::new();
        let mut holders = Vec::new();
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.sensor_at(at) {
            sensors.push(sensor);
            holders.push(self.holder_at_walk(next.saturating_sub(1)));
            at = next;
        }
        let eyes = (0..self.seats().len())
            .filter_map(|seat| u8::try_from(seat).ok())
            .map(|seat| self.commander_picture(SeatId::new(seat)))
            .collect();
        Sight {
            sensors,
            holders,
            eyes,
            tops: self.land().heights.tops(),
        }
    }

    /// Every living beacon's sphere, owned, for a host that asks many times.
    ///
    /// Rows are read in table order, which is beacon id order, and a beacon at
    /// zero hit points is not a sphere (T14: a dead beacon's structures are
    /// ruins and it powers nothing).
    #[must_use]
    pub fn spheres(&self) -> Spheres {
        let beacons = self.beacons();
        let mut centres: Vec<(u8, [Fx; 3], i16)> = Vec::with_capacity(beacons.ids().len());
        for row in 0..beacons.ids().len() {
            let alive = beacons
                .hit_points()
                .get(row)
                .copied()
                .is_some_and(Hp::is_alive);
            if !alive {
                continue;
            }
            let (Some(seat), Some(centre)) = (
                beacons.seats().get(row).copied(),
                beacons.positions().get(row).copied(),
            ) else {
                continue;
            };
            let radius = crate::spire::radius_at_row(self.rules(), beacons, self.structures(), row);
            centres.push((seat, centre, radius));
        }
        Spheres { centres }
    }

    /// True when `voxel` lies inside the sphere of one of `seat`'s own living
    /// beacons: spec section 6's "spheres give passive vision", the one sight
    /// rule the live view draws with (decisions-log items 107 (6), 108 (1) and
    /// 110 (5)).
    ///
    /// Reuses the interpreter's `within`, so a sphere here and a sphere in a
    /// playbook's `Build` placement check are one rule. Moves no hashed state.
    #[must_use]
    pub fn in_own_sphere(&self, seat: SeatId, voxel: [i32; 3]) -> bool {
        self.spheres().contains(seat, voxel)
    }
}

#[cfg(test)]
mod tests {
    use super::{Columns, Gaze, Height, Sensor, SensorKind, Spheres, Target};
    use crate::math::fixed::Fx;
    use crate::tables::{SeatId, StructureKind};
    use core::cell::Cell;

    fn at(x: i16, y: i16, z: i16) -> [Fx; 3] {
        [Fx::from_voxels(x), Fx::from_voxels(y), Fx::from_voxels(z)]
    }

    /// The boundary, written out: a radius of 3 reaches (3, 0, 0) and not
    /// (4, 0, 0), and it reaches (2, 2, 1) -- 4 + 4 + 1 = 9 -- but not
    /// (2, 2, 2) -- 12.
    #[test]
    fn the_boundary_voxel_is_inside_and_the_next_is_not() {
        let spheres = Spheres {
            centres: vec![(1, at(10, 10, 10), 3)],
        };
        let seat = SeatId::new(1);
        assert!(spheres.contains(seat, [13, 10, 10]));
        assert!(!spheres.contains(seat, [14, 10, 10]));
        assert!(spheres.contains(seat, [12, 12, 11]));
        assert!(!spheres.contains(seat, [12, 12, 12]));
        assert!(spheres.contains(seat, [7, 10, 10]), "and on the far side");
        assert!(!spheres.contains(seat, [6, 10, 10]));
    }

    #[test]
    fn a_sphere_is_its_owners_and_nobody_elses() {
        let spheres = Spheres {
            centres: vec![(1, at(10, 10, 10), 3)],
        };
        assert!(spheres.contains(SeatId::new(1), [10, 10, 10]));
        assert!(!spheres.contains(SeatId::new(0), [10, 10, 10]));
        assert!(
            !spheres.contains(SeatId::new(1), [40_000, 10, 10]),
            "off the fixed-point range is seen by nobody"
        );
        assert_eq!(spheres.len(), 1);
        assert!(!spheres.is_empty());
        assert!(Spheres::default().is_empty());
    }

    /// Flat ground that counts how often it is asked.
    struct Counted(Cell<u32>);

    impl Columns for Counted {
        fn surface_at(&self, _x: i32, _y: i32) -> i32 {
            self.0.set(self.0.get().strict_add(1));
            10
        }
    }

    /// What a pulse costs, counted (M7's `sense1d-pulse`): a thing reads no
    /// ground, so however full the rooms are its looks are one distance each,
    /// and a column reads itself and the four beside it. So a pulse of 48 looks
    /// over its columns in at most 47 045 heights, however far a line would have
    /// run. Two smaller passes ask the same question of a column: each cell
    /// never seen, of which the square holds at most 49 middles, and each column
    /// already on a group's list.
    #[test]
    fn a_pulse_reads_no_line() {
        let ground = Counted(Cell::new(0));
        let spire = Sensor {
            seat: SeatId::new(0),
            centre: at(100, 100, 10),
            radius: Fx::from_voxels(48),
            eye: Height::PLACE,
            kind: SensorKind::Structure(StructureKind::SensorSpire),
        };
        let mut things = 0_u32;
        let mut columns = 0_u32;
        for x in 52..=148_i16 {
            for y in 52..=148_i16 {
                let target = Target {
                    at: at(x, y, 10),
                    top: Height::PLACE,
                };
                things =
                    things.strict_add(u32::from(Gaze::Pulse.takes_in(&spire, &ground, target)));
            }
        }
        assert_eq!(ground.0.get(), 0, "a thing in reach reads no ground");
        for x in 52..=148 {
            for y in 52..=148 {
                let taken = Gaze::Pulse.takes_in_ground(&spire, &ground, x, y);
                columns = columns.strict_add(u32::from(taken));
            }
        }
        assert_eq!(things, columns, "the same circle of things and of ground");
        assert_eq!(ground.0.get(), 97 * 97 * 5);
    }
}
