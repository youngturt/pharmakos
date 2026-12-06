// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Build's S2 work: the base kit's walls, terraform, repair and salvage
//! (S2's plan, task `site`; spec sections 4, 6, 7, 8 and 9; decisions-log
//! items 128 (d) and 144 (5); the plan's decisions 10, 15, 26, 38, 40, 42 and
//! 43).
//!
//! # What a Build beacon does in S2
//!
//! * **The base kit.** `autocannon` and `mortar` are structures a Build target
//!   names and the Quartermaster buys whole, as the Generator is. A `wall` is
//!   a box of voxels: every column of its box is filled from the ground's top
//!   up to the box's top, one voxel at a time, so no wall voxel has air under
//!   it (decision 39), each voxel at `structures.wall_cost_per_voxel` and each
//!   edit carrying the building seat ([`crate::voxels::VoxelEdit`]). Where it
//!   stands is checked against the ground when its row commits
//!   ([`check_wall`]): the verifier sees no terrain, so the ground-dependent
//!   halves of the box's checks are the sim's (decisions-log item 146 (4)).
//! * **Terraform** (item 144 (5)). Before a structure target is bought its
//!   drone levels the target's footprint, its anchor column, to the anchor's
//!   height: `FILL` raises it, `DIG` lowers it, `BOTH` both. The Quartermaster buys
//!   it only once it is level, since from the tick its construction begins its
//!   footing ignores every edit ([`crate::footing`]; the owner's ruling of
//!   2026-10-20). `FILL` and `BOTH`
//!   also refill craters and trenches inside the beacon's sphere back to the
//!   generated surface ([`crate::terrain`]). A refill fills air only, so a
//!   cracked voxel, which is solid, stays cracked (decision 10). Every voxel
//!   costs the wall's price, and goes through the voxel queue like every other
//!   write (AGENTS.md section 4.8).
//! * **Repair** (decisions 38, 42 and 43). A repair drone repairs an own
//!   structure inside its beacon's sphere once it is below the beacon's
//!   `repair_threshold_pct` (0: never), every own unit there and the commander
//!   below full, and restores a cracked own wall voxel to whole; then it
//!   salvages any seat's wrecks and ruins inside the sphere for `$`.
//! * **Rebuild destroyed** (item 128 (d)): a destroyed ordinary target is
//!   bought again when `rebuild_destroyed` is set; a capability structure
//!   never is (spec section 8).
//!
//! # How work is paid for: the Quartermaster, in advance
//!
//! Spec section 7 puts repair second on the Quartermaster's ladder, and
//! decision 43 files it "as a spend request under the Repair band, the drone
//! waiting while it is unfilled". A request is filled on a decision tick, one
//! per beacon, while repair and voxel work happen tick by tick. So a beacon
//! buys its drones' work **in advance**: when the work its drones stand at
//! would outrun what is already paid for before the next decision tick, its
//! Build mandate asks for the price of five seconds of that work ([`TOP_UP_TICKS`]), in the Repair
//! band for repair and in the Build band for voxel work, and the Quartermaster
//! moves it from the treasury onto the beacon ([`BeaconSite`]'s two funds).
//! The drones draw on it as each step or voxel is done, and a drone whose step
//! the fund cannot cover waits. Nothing is spent outside the Quartermaster,
//! and nothing is paid that the ladder did not approve.
//!
//! What is paid stays the seat's: it counts in held value
//! ([`World::held_value`]) as paid work, "paid means yours" (item 23), and it
//! goes with the beacon when the beacon dies, as a structure going up does. A
//! mandate switch and a recycle give it back to the treasury whole
//! ([`World::return_site_funds`]), since the drones it paid for no longer do
//! that work. Every writ asks for its repair drones' top-ups, since a drone
//! keeps its job when it is re-homed; only Build fabricates them.
//!
//! **The price of repair** is decision 43's, as the verification review
//! corrected it: the cost to full at `h` hit points is `ceil((max - h) * cost
//! / max)`, and a step from `h` to `h'` charges the cost to full before it
//! less the cost to full after it ([`repair_charge`]), so one repair's charges
//! telescope and a repair from one hit point to full costs at most the build.
//! The commander has no build cost and is repaired free.
//!
//! # Which drone does which voxel
//!
//! A voxel job is one drone's: two drones on one voxel would pay for it twice.
//! The jobs are a pure function of the world, recomputed every tick, so a
//! drone keeps no job of its own. Each voxel job belongs to one **class**, its
//! column's, and a drone works only the jobs of its class: the drone's rank
//! among its beacon's drones of its kind, by row, modulo their count
//! ([`class_of`]). A wall's columns are spread over the drones that way, and a
//! column's voxels all belong to one drone, which fills it from the bottom. A
//! structure being raised is every drone's.
//!
//! # Nothing here allocates, and nothing reads a clock
//!
//! Timed work is a tick written into the unit's `busy_until`, as a mining
//! drone's is ([`crate::programs`]), and every search walks the tables in
//! place.

use crate::events::{Emission, EventKind};
use crate::ids::Row;
use crate::knowledge::{AssetId, Position};
use crate::math::fixed::{Fx, Sq};
use crate::math::quantity::{Hp, Money, Ms, TICK_HZ};
use crate::rules::RulesError;
use crate::tables::{
    BeaconId, ColumnBox, NO_WALL, NO_WORK, SeatId, StructureId, StructureKind, TargetKind, UnitId,
    UnitKind,
};
use crate::voxels::{Material, VoxelEdit};
use crate::world::World;
use pharmakos_proto::gp;

/// The rows the site's work reads, typed at load (S2's plan, decision 17's
/// proposals in `rules/rules.v1.json`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SiteRows {
    /// `combat.repair_hp_per_second` over the tick rate: the hit points one
    /// working repair drone restores a tick. Refused at load unless a positive
    /// multiple of the tick rate, as `structures.build_hp_per_second` is, so
    /// repair needs no accumulator and no rounding rule.
    pub repair_hp_per_tick: Hp,
    /// `combat.terraform_ms_per_voxel` in ticks, rounded up and at least one:
    /// how long a drone spends levelling, refilling, filling a wall voxel or
    /// restoring a cracked one.
    pub ticks_per_voxel: u32,
    /// `materials.wall_min_height_voxels`: the lowest a wall may stand over
    /// the ground in any column. Refused at load when zero.
    pub wall_min_height_voxels: i16,
}

impl SiteRows {
    /// Read the rows, refusing what the tick could not use.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] for an absent `combat` or `materials`
    /// block, and [`RulesError::OutOfRange`] for a repair rate that is not a
    /// positive multiple of the tick rate, a voxel time that is not positive,
    /// and a wall height of zero or past a voxel length.
    pub fn read(message: &gp::v1::RulesTable) -> Result<SiteRows, RulesError> {
        let combat = message
            .combat
            .as_ref()
            .ok_or(RulesError::MissingBlock("combat"))?;
        let materials = message
            .materials
            .as_ref()
            .ok_or(RulesError::MissingBlock("materials"))?;
        let refused = |field: &str, value: String| RulesError::OutOfRange {
            field: field.to_owned(),
            value,
        };
        let per_second = combat.repair_hp_per_second;
        if per_second == 0 || per_second.checked_rem(TICK_HZ) != Some(0) {
            return Err(refused(
                "combat.repair_hp_per_second",
                format!(
                    "{per_second}; repair must be whole hit points a tick at the tick rate, and \
                     a drone that restores nothing never finishes a repair"
                ),
            ));
        }
        let repair_hp_per_tick = per_second
            .checked_div(TICK_HZ)
            .and_then(|per_tick| i32::try_from(per_tick).ok())
            .map(Hp::new)
            .ok_or_else(|| {
                refused(
                    "combat.repair_hp_per_second",
                    format!("{per_second}; past a hit-point count"),
                )
            })?;
        if combat.terraform_ms_per_voxel <= 0 {
            return Err(refused(
                "combat.terraform_ms_per_voxel",
                format!(
                    "{}; a voxel that takes no time is a wall raised in a tick",
                    combat.terraform_ms_per_voxel
                ),
            ));
        }
        let ticks_per_voxel = Ms::new(combat.terraform_ms_per_voxel)
            .to_ticks_ceil()
            .max(1);
        let height = materials.wall_min_height_voxels;
        let wall_min_height_voxels = i16::try_from(height)
            .ok()
            .filter(|voxels| *voxels > 0)
            .ok_or_else(|| {
                refused(
                    "materials.wall_min_height_voxels",
                    format!(
                        "{height}; a wall stands at least one voxel, and a height is a voxel length"
                    ),
                )
            })?;
        Ok(SiteRows {
            repair_hp_per_tick,
            ticks_per_voxel,
            wall_min_height_voxels,
        })
    }
}

/// `BuildSettings.terraform` as a beacon holds it (item 144 (5)). An omitted
/// one reads as [`Terraform::None`], one of the playbook's named defaults.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub enum Terraform {
    /// Ground is left as it is.
    #[default]
    None,
    /// A footprint is raised to its anchor's height, and craters inside the
    /// sphere are refilled.
    Fill,
    /// A footprint is lowered to its anchor's height.
    Dig,
    /// Both.
    Both,
}

impl Terraform {
    /// Every value, in id order.
    pub const ALL: [Terraform; 4] = [
        Terraform::None,
        Terraform::Fill,
        Terraform::Dig,
        Terraform::Both,
    ];

    /// The wire id, `BuildSettings.Terraform`'s own number. Additive only.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Terraform::None => 1,
            Terraform::Fill => 2,
            Terraform::Dig => 3,
            Terraform::Both => 4,
        }
    }

    /// The value an id names, or `None` for one this build does not define
    /// (`TERRAFORM_UNSPECIFIED`, 0, is no value a beacon holds).
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Terraform> {
        match id {
            1 => Some(Terraform::None),
            2 => Some(Terraform::Fill),
            3 => Some(Terraform::Dig),
            4 => Some(Terraform::Both),
            _ => None,
        }
    }

    /// Whether it raises ground.
    #[must_use]
    pub const fn fills(self) -> bool {
        matches!(self, Terraform::Fill | Terraform::Both)
    }

    /// Whether it lowers ground.
    #[must_use]
    pub const fn digs(self) -> bool {
        matches!(self, Terraform::Dig | Terraform::Both)
    }
}

/// A Build beacon's S2 settings: `repair_threshold_pct`, `rebuild_destroyed`
/// and `terraform` (`playbook.proto`'s `BuildSettings` 2 to 4). The defaults
/// are a beacon's at placement and after a mandate switch: never repair a
/// structure, never rebuild, leave the ground.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BuildSettings {
    /// 0 to 100; 0 never repairs a structure (decision 38).
    pub repair_threshold_pct: u8,
    /// Rebuild a destroyed ordinary target.
    pub rebuild_destroyed: bool,
    /// What the beacon may do to the ground.
    pub terraform: Terraform,
}

impl BuildSettings {
    /// The defaults.
    pub const DEFAULT: BuildSettings = BuildSettings {
        repair_threshold_pct: 0,
        rebuild_destroyed: false,
        terraform: Terraform::None,
    };
}

/// The Build settings a settings row writes, each only when the row names it:
/// the threshold and the rebuild flag when they are written, a written 0 or
/// `false` included, because they carry presence (S3's plan, task `con5b`), and
/// `terraform`, a proto3 enum, when it is not `TERRAFORM_UNSPECIFIED`; as
/// [`crate::mining::MineEdit`] is for Mine.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BuildEdit {
    /// `repair_threshold_pct`, when the row names it.
    pub repair_threshold_pct: Option<u8>,
    /// `rebuild_destroyed`, when the row names it.
    pub rebuild_destroyed: Option<bool>,
    /// `terraform`, when the row names it.
    pub terraform: Option<Terraform>,
}

impl BuildEdit {
    /// Whether the edit writes anything.
    #[must_use]
    pub const fn writes(self) -> bool {
        self.repair_threshold_pct.is_some()
            || self.rebuild_destroyed.is_some()
            || self.terraform.is_some()
    }

    /// `settings` with this edit written over it.
    #[must_use]
    pub fn over(self, settings: BuildSettings) -> BuildSettings {
        BuildSettings {
            repair_threshold_pct: self
                .repair_threshold_pct
                .unwrap_or(settings.repair_threshold_pct),
            rebuild_destroyed: self.rebuild_destroyed.unwrap_or(settings.rebuild_destroyed),
            terraform: self.terraform.unwrap_or(settings.terraform),
        }
    }
}

/// One beacon's Build settings and the work the Quartermaster has paid its
/// drones for and they have not yet done. **Hashed, snapshotted and in the
/// goldens** ([`World::encode`]'s site block).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BeaconSite {
    /// The beacon's Build settings.
    pub settings: BuildSettings,
    /// Paid repair work, in `$`: the Repair band's fills, drawn on by the
    /// beacon's repair drones as they repair.
    pub repair_fund: Money,
    /// Paid voxel work, in `$`: the Build band's fills for walls, levelling and
    /// refills, drawn on by the beacon's build drones voxel by voxel.
    pub build_fund: Money,
}

impl BeaconSite {
    /// A beacon's at placement: default settings and nothing paid.
    pub const DEFAULT: BeaconSite = BeaconSite {
        settings: BuildSettings::DEFAULT,
        repair_fund: Money::ZERO,
        build_fund: Money::ZERO,
    };

    /// Whether the row holds what a placed beacon holds, so the hash's site
    /// block may leave it out ([`World::encode`]).
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == BeaconSite::DEFAULT
    }

    /// What is paid and not yet done, both funds together.
    #[must_use]
    pub const fn paid(&self) -> Money {
        Money::new(self.repair_fund.raw().saturating_add(self.build_fund.raw()))
    }
}

/// A `wall` target's box as the playbook wrote it: its columns, the floor it
/// says reaches the ground (`min.z`) and its top (`max.z`), inclusive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WallBox {
    /// The box's columns.
    pub columns: ColumnBox,
    /// `min.z`: at or below the ground's top in every column.
    pub floor: i16,
    /// `max.z`: the highest voxel the wall fills.
    pub top: i16,
}

/// Why a wall's box cannot stand where it was written (decisions-log item 146
/// (4)): the halves of the verifier's box checks that need the ground.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WallRefused {
    /// `min.z` lies above the ground's top in some column: the box does not
    /// reach the ground, so the wall it fills would hang in the air.
    OffTheGround,
    /// In some column the box's top stands less than
    /// `materials.wall_min_height_voxels` over the ground.
    TooLow,
    /// A voxel the wall would fill lies outside the sphere of the beacon whose
    /// mandate holds it, building's only range (decisions-log item 12).
    OutsideSphere,
}

/// Check a wall's box against the ground and the beacon's sphere, as its row
/// commits.
///
/// Every column of the box: its ground's top `g` (the column's top solid
/// voxel now) must be at or above `min.z`, the box's top must stand at least
/// `materials.wall_min_height_voxels` over it (`max.z - g`), and the lowest
/// and highest voxel the wall fills there (`g + 1` and `max.z`) must both lie
/// inside the beacon's sphere, which, being convex, then holds the voxels
/// between. A column off the map, or one with no ground, is off the ground.
///
/// Reports each column it checks to `meter` ([`crate::seams::Meter`]): a
/// decision committing the row passes its tally, any other caller `()`.
///
/// # Errors
///
/// The first [`WallRefused`] a column meets, in `(y, x)` order.
pub fn check_wall<M: crate::seams::Meter + ?Sized>(
    world: &World,
    beacon: BeaconId,
    wall: WallBox,
    meter: &M,
) -> Result<(), WallRefused> {
    let rows = world.rules().site();
    // The sphere's Spire test, charged once (dunit part 2).
    let sphere = crate::mandate::Sphere::counted(world, beacon, meter);
    let [lx, ly] = wall.columns.min_column();
    let [hx, hy] = wall.columns.max_column();
    let top = i32::from(wall.top);
    for y in i32::from(ly)..=i32::from(hy) {
        for x in i32::from(lx)..=i32::from(hx) {
            meter.rows(1);
            let ground =
                ground_under_walls_metered(world, x, y, meter).ok_or(WallRefused::OffTheGround)?;
            if ground < i32::from(wall.floor) {
                return Err(WallRefused::OffTheGround);
            }
            if top.saturating_sub(ground) < i32::from(rows.wall_min_height_voxels) {
                return Err(WallRefused::TooLow);
            }
            let low = voxel_point([x, y, ground.saturating_add(1)]);
            let high = voxel_point([x, y, top]);
            let inside = |point: Option<[Fx; 3]>| {
                point.is_some_and(|at| sphere.is_some_and(|sphere| sphere.holds_point(at)))
            };
            if !inside(low) || !inside(high) {
                return Err(WallRefused::OutsideSphere);
            }
        }
    }
    Ok(())
}

/// The cost to full of an asset at `hp` of `max` whose build cost is `cost`:
/// `ceil((max - hp) * cost / max)`, zero at or above full, for a free asset,
/// or for one with no hit points to have (decision 43, as built).
#[must_use]
pub fn cost_to_full(cost: Money, hp: i32, max: i32) -> Money {
    if max <= 0 || hp >= max || cost.raw() <= 0 {
        return Money::ZERO;
    }
    let missing = i64::from(max).saturating_sub(i64::from(hp.max(0)));
    let scaled = missing.saturating_mul(cost.raw());
    let whole = i64::from(max);
    // A ceiling division of a non-negative numerator by a positive divisor.
    let ceiling = scaled
        .checked_add(whole.saturating_sub(1))
        .and_then(|sum| sum.checked_div(whole));
    // E7: cannot miss: `max` is positive, and the numerator is a product of a hit-point count and a price
    Money::new(ceiling.unwrap_or(cost.raw()))
}

/// What a repair from `from` to `to` hit points charges: the cost to full
/// before it less the cost to full after it, so a repair's steps telescope to
/// `ceil(restored * cost / max)` and a repair from one hit point to full costs
/// no more than the build (decision 43, as the verification review corrected
/// it).
#[must_use]
pub fn repair_charge(cost: Money, from: i32, to: i32, max: i32) -> Money {
    let before = cost_to_full(cost, from, max);
    let after = cost_to_full(cost, to, max);
    Money::new(before.raw().saturating_sub(after.raw()).max(0))
}

/// What a voxel job does to its voxel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VoxelWork {
    /// Level a structure target's footprint: fill below its anchor.
    LevelFill,
    /// Level a structure target's footprint: dig at or above its anchor.
    LevelDig,
    /// Fill a wall's box.
    Wall,
    /// Lay a cable voxel (S4's slice 3): dig the trench, lay it, cover it.
    Cable,
    /// Refill a crater or a trench back to the generated surface.
    Refill,
    /// Restore a cracked own wall voxel to whole (a repair drone's).
    Restore,
}

/// One voxel of work: where, what it becomes, and why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VoxelJob {
    /// The voxel, in whole voxels.
    pub at: [i32; 3],
    /// What it becomes.
    pub material: Material,
    /// Why.
    pub work: VoxelWork,
}

/// What a build drone does next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BuildJob {
    /// Raise a paid structure that is still going up, standing at `at`.
    Raise {
        /// The structure.
        structure: StructureId,
        /// Where it stands.
        at: [Fx; 3],
    },
    /// One voxel of its class.
    Voxel(VoxelJob),
}

/// What a repair drone repairs: a unit, a structure or a beacon, by row
/// (the owner's ruling of 2026-10-20: every own structure is repairable,
/// beacons included).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Patient {
    /// A unit (the commander included).
    Unit(Row),
    /// A structure.
    Structure(Row),
    /// A beacon, the core included.
    Beacon(Row),
}

/// What a repair drone does next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepairJob {
    /// Repair a unit or a structure standing at `at`.
    Heal {
        /// Who.
        patient: Patient,
        /// Where it stands.
        at: [Fx; 3],
    },
    /// Restore a cracked own wall voxel.
    Restore(VoxelJob),
    /// Lift a wreck.
    Wreck(Row),
    /// Lift a ruin.
    Ruin(Row),
}

/// The point at the bottom corner of a voxel, as a structure or a unit stands
/// on one, or `None` off a coordinate.
#[must_use]
pub fn voxel_point(at: [i32; 3]) -> Option<[Fx; 3]> {
    let [x, y, z] = at;
    Some([
        Fx::from_voxels(i16::try_from(x).ok()?),
        Fx::from_voxels(i16::try_from(y).ok()?),
        Fx::from_voxels(i16::try_from(z).ok()?),
    ])
}

/// The column `(x, y)`'s top solid voxel now, read off the pathing surface
/// (one array read; it is refreshed in the phase that changes the bytes), or
/// `None` off the map or for a column of air.
fn ground_top(world: &World, x: i32, y: i32) -> Option<i32> {
    let node = world.surface().node_of(x, y)?;
    let top = world.surface().top(node);
    (top >= 0).then_some(top)
}

/// The column `(x, y)`'s ground under any wall standing on it: its top solid
/// voxel that is no wall's, found by stepping down through wall voxels from the
/// top, so a wall already filled reads the ground it was filled on and a row
/// that names it again checks the same box against the same ground.
///
/// Public for one reader outside the sim: the gateway's `compose_wall_box`
/// (S3's `fixq`), a planning read over the frozen world in a Lull that sizes
/// a wall's box against the ground [`check_wall`] judges it by, so the two
/// cannot disagree. It reads voxels and the pathing surface and steps
/// nothing.
#[must_use]
pub fn ground_under_walls(world: &World, x: i32, y: i32) -> Option<i32> {
    ground_under_walls_metered(world, x, y, &())
}

/// Why a column has no voxel a structure can stand in ([`stand_voxel`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoStand {
    /// The column is off the map, holds no ground, or its ground is the map's
    /// top voxel, so no voxel stands over it.
    NoGround,
    /// The column's top solid voxel is a wall's, so a structure would stand on
    /// the wall, or in the gap under a wall that hangs over air.
    Walled,
}

/// The voxel a structure stands in on the column `(x, y)` now: the one over
/// the column's top solid voxel, as the ground lies (decisions-log item 247:
/// a structure always stands on the ground as it lies at the tick it is
/// bought, and from that tick its footing holds the column).
///
/// The one reader of where a structure stands: the purchase, the Build
/// mandate's `walled` and `no_ground` waits, and [`point_anchor`], so what is
/// bought, what waits and what the gateway composes stand on one ground. The
/// sphere is judged at [`ground_point`] and [`destination`], and levelling
/// works the footprint through its own reads of the ground. It reads the
/// pathing surface and one voxel, and steps nothing.
///
/// # Errors
///
/// [`NoStand::Walled`] when the top solid voxel is a wall's;
/// [`NoStand::NoGround`] when there is no ground or no voxel over it.
pub fn stand_voxel(world: &World, x: i32, y: i32) -> Result<[i32; 3], NoStand> {
    let top = ground_top(world, x, y).ok_or(NoStand::NoGround)?;
    if world
        .voxels()
        .get([x, y, top])
        .is_some_and(|material| material.wall_of().is_some())
    {
        return Err(NoStand::Walled);
    }
    let at = [x, y, top.checked_add(1).ok_or(NoStand::NoGround)?];
    match world.voxels().get(at) {
        Some(material) if material.is_air() => Ok(at),
        // The surface's top is the column's top solid voxel, so the voxel
        // over it is air or off the map.
        Some(_) | None => Err(NoStand::NoGround),
    }
}

/// The voxel over the column `(x, y)`'s ground under any wall
/// ([`ground_under_walls`]): where a structure's site is measured when a
/// wall stands on the column, so whether a column lies in a sphere does not
/// move with a wall. `None` when the column has no ground, or no voxel over
/// it.
pub(crate) fn ground_point(world: &World, x: i32, y: i32) -> Option<[i32; 3]> {
    let ground = ground_under_walls(world, x, y)?;
    let at = [x, y, ground.checked_add(1)?];
    world.voxels().get(at).is_some().then_some(at)
}

/// The voxel the structure of the Build target at `row` of `beacon` will
/// stand in once its footprint is levelled, from `stand`, the voxel it would
/// stand in now: the target's written level when the beacon's terraform
/// moves the ground toward it (FILL up to a level over `stand`, DIG down to
/// one under it, BOTH either way; decisions-log item 144 (5)), and `stand`
/// otherwise. A Generator and a wall are never levelled
/// ([`levelling_due`]), so theirs is `stand`. Levelling can stop short (a
/// voxel it may not dig or fill), and then the structure stands where it
/// stopped; this is the furthest it goes.
pub(crate) fn destination(
    world: &World,
    beacon: BeaconId,
    row: usize,
    stand: [i32; 3],
) -> [i32; 3] {
    let [x, y, z] = stand;
    let targets = world.targets();
    let level = targets
        .anchors()
        .get(row)
        .map(|[_, _, height]| height.floor_voxels());
    let levelled = targets.blueprints().get(row).is_some_and(|blueprint| {
        *blueprint != StructureKind::Generator.id()
            && !StructureKind::id_is_by_the_voxel(*blueprint)
    });
    let terraform = settings_of(world, beacon).map(|site| site.settings.terraform);
    match (level, terraform) {
        (Some(level), Some(terraform))
            if levelled
                && ((terraform.fills() && level > z) || (terraform.digs() && level < z)) =>
        {
            [x, y, level]
        }
        _ => stand,
    }
}

/// Why [`point_anchor`] answers no anchor on a column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoPointAnchor {
    /// The column is off the map, holds no ground, or its ground is the map's
    /// top voxel, so no voxel stands over it.
    NoGround,
    /// The voxel on the column's ground lies outside the sphere of the beacon
    /// whose mandate would hold the target, building's only range.
    OutsideSphere,
    /// A building of the beacon's own seat -- a live beacon, or a live
    /// structure -- stands on the column, so a target there would wait
    /// (one building per column, decisions-log item 246). Another seat's
    /// building is not told: what stands there is the Push's to find (item
    /// 243 (5)).
    OwnBuilding,
    /// The column's top solid voxel is a wall's ([`NoStand::Walled`]): a
    /// structure there would stand on the wall, or under one that hangs over
    /// air.
    Walled,
}

/// The voxel a structure of one column stands in on the column `(x, y)` for a
/// Build target of `beacon`: [`stand_voxel`], the voxel over the column's top
/// solid voxel, inside the beacon's sphere as the Build mandate judges every
/// target before it is paid for ([`crate::mandate::inside_sphere`]), on a
/// column no building of the seat's own stands on.
///
/// The sphere is judged first and at the voxel over the ground under any
/// wall ([`ground_point`]), so the answer about the sphere does not move with
/// a wall; and the wall is told only of a column inside the sphere.
///
/// Public for one reader outside the sim: the gateway's
/// `compose_build_target` (S4's slice 1; decisions-log item 243), a planning
/// read over the frozen world in a Lull, so the anchor it answers is judged
/// by the checks the mandate applies. It reads voxels, the pathing surface
/// and the beacon and structure tables, and steps nothing.
///
/// # Errors
///
/// The first [`NoPointAnchor`] that holds, in the order of its variants.
pub fn point_anchor(
    world: &World,
    (beacon, seat): (BeaconId, SeatId),
    x: i32,
    y: i32,
) -> Result<[i32; 3], NoPointAnchor> {
    let ground = ground_point(world, x, y).ok_or(NoPointAnchor::NoGround)?;
    let point = voxel_point(ground).ok_or(NoPointAnchor::NoGround)?;
    if !crate::mandate::inside_sphere(world, beacon, point) {
        return Err(NoPointAnchor::OutsideSphere);
    }
    if own_building_on(world, seat, x, y) {
        return Err(NoPointAnchor::OwnBuilding);
    }
    stand_voxel(world, x, y).map_err(|no| match no {
        NoStand::NoGround => NoPointAnchor::NoGround,
        NoStand::Walled => NoPointAnchor::Walled,
    })
}

/// Whether a point Build target of `seat`'s still to be bought -- any
/// blueprint but a wall, on any of its beacons, whose structure is unpaid or
/// destroyed and to be rebuilt ([`crate::mandate::needs_buying`]) -- is
/// anchored on the column `(x, y)`: a column the seat's own wall passes
/// over, so the structure stands in the wall line whichever is built first
/// (decisions-log item 247). A bought one is a building, which every wall
/// passes over already.
fn own_point_target_on(world: &World, seat: SeatId, x: i32, y: i32) -> bool {
    let targets = world.targets();
    targets
        .beacons()
        .iter()
        .zip(targets.kinds())
        .zip(targets.blueprints().iter().zip(targets.anchors()))
        .zip(targets.built())
        .enumerate()
        .any(|(row, (((beacon, kind), (blueprint, anchor)), built))| {
            *kind == TargetKind::Build.id()
                && !StructureKind::id_is_by_the_voxel(*blueprint)
                && crate::targeting::column_of(*anchor) == [x, y]
                && seat_of(world, *beacon) == Some(seat)
                && crate::mandate::needs_buying(world, *beacon, row, *built)
        })
}

/// Whether a building of `seat`'s own stands on the column `(x, y)`: one of
/// its live beacons, or one of its live structures
/// ([`crate::targeting::Ground::own_building_on`]).
pub(crate) fn own_building_on(world: &World, seat: SeatId, x: i32, y: i32) -> bool {
    world.ground().own_building_on(seat, x, y)
}

/// One of a seat's own live structures, as [`own_structure_on_column`]
/// answers it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OwnStructure {
    /// The beacon it is homed to: the one a `recycle_structure` row visits.
    pub home: BeaconId,
    /// What it is.
    pub kind: StructureKind,
    /// The voxel it stands in, on its column's ground.
    pub at: [i32; 3],
}

/// The live structure of `seat`'s that stands, or is going up, on the column
/// `(x, y)`, whichever beacon it is homed to: one building stands on a
/// column (decisions-log items 246 and 247), so at most one does. A ruin is
/// nobody's and is not answered, nor is another seat's structure.
///
/// Public for two readers outside the sim: the gateway's
/// `compose_recycle_structure` (decisions-log item 251) and
/// `compose_turn_sentry` (item 256), planning reads over the frozen world in a
/// Lull, which answer the visit a `recycle_structure` row, or an
/// `install_rote` row's turn, needs from a click on the structure. It reads the
/// structure table and steps nothing.
#[must_use]
pub fn own_structure_on_column(
    world: &World,
    seat: SeatId,
    x: i32,
    y: i32,
) -> Option<OwnStructure> {
    let structures = world.structures();
    let row = structures
        .seats()
        .iter()
        .zip(structures.hit_points().iter().zip(structures.positions()))
        .position(|(owner, (hp, at))| {
            *owner == seat.raw() && hp.is_alive() && crate::targeting::column_of(*at) == [x, y]
        })?;
    let kind = StructureKind::from_id(*structures.kinds().get(row)?)?;
    let home = *structures.homes().get(row)?;
    let at = structures.positions().get(row)?.map(Fx::floor_voxels);
    Some(OwnStructure { home, kind, at })
}

/// [`ground_under_walls`], one unit to `meter` a voxel of the column's fall
/// it reads ([`crate::seams::Meter`]; dunit part 2): what [`check_wall`]
/// charges a decision committing a wall row.
pub(crate) fn ground_under_walls_metered<M: crate::seams::Meter + ?Sized>(
    world: &World,
    x: i32,
    y: i32,
    meter: &M,
) -> Option<i32> {
    let mut z = ground_top(world, x, y)?;
    loop {
        meter.rows(1);
        let fallen = world
            .voxels()
            .get([x, y, z])
            .is_some_and(|material| material.wall_of().is_some() || material.is_air());
        if !fallen {
            return Some(z);
        }
        z = z.checked_sub(1).filter(|below| *below >= 0)?;
    }
}

/// The lowest air voxel of the column `(x, y)` from `ground + 1` up to `top`,
/// or `None` when every voxel there is solid (the wall's column stands whole).
fn lowest_air(world: &World, x: i32, y: i32, ground: i32, top: i32) -> Option<i32> {
    let mut z = ground.checked_add(1)?;
    while z <= top {
        if world.voxels().get([x, y, z]).is_some_and(Material::is_air) {
            return Some(z);
        }
        z = z.checked_add(1)?;
    }
    None
}

/// A drone's class among its beacon's drones of its kind: its rank by row and
/// how many there are. `None` for a unit that is no live drone of `kind`
/// homed to `home`.
fn rank_of(world: &World, unit: usize, kind: UnitKind, home: BeaconId) -> Option<(u32, u32)> {
    let units = world.units();
    let mut rank: u32 = 0;
    let mut count: u32 = 0;
    let mut found = false;
    let rows = units
        .kinds()
        .iter()
        .zip(units.homes())
        .zip(units.hit_points())
        .enumerate();
    for (row, ((of, homed), hp)) in rows {
        if *of != kind.id() || *homed != home || !hp.is_alive() {
            continue;
        }
        if row == unit {
            found = true;
            rank = count;
        }
        count = count.saturating_add(1);
    }
    found.then_some((rank, count))
}

/// The class a column belongs to among `count` drones: a spread of the
/// columns, so neighbouring columns of a wall go to different drones.
#[must_use]
pub fn class_of(x: i32, y: i32, count: u32) -> u32 {
    let key = i64::from(x).saturating_add(i64::from(y).saturating_mul(31));
    let count = i64::from(count.max(1));
    // E7: cannot miss: `rem_euclid` of a positive modulus lies in `0..count`, which a `u32` holds
    u32::try_from(key.rem_euclid(count)).unwrap_or(0)
}

/// Set every live unit standing inside solid ground back on its column's
/// surface: what a refill or a levelling fill does to a walker of the filling
/// seat that stood, or stepped, where the fill went in. Run at the start of the
/// Programs phase, so a unit the last tick's fill closed over stands on the new
/// ground before anything reads where it is. The pathing surface is refreshed
/// in the phase that changed the bytes, so its standing height is the new top.
/// Nothing else in this build fills a voxel a unit can stand in.
pub(crate) fn reseat_buried(world: &mut World) {
    let mut row: usize = 0;
    while row < world.units().positions().len() {
        let alive = world
            .units()
            .hit_points()
            .get(row)
            .is_some_and(|hp| hp.is_alive());
        let at = world.units().positions().get(row).copied();
        row = row.saturating_add(1);
        let Some(point) = at.filter(|_| alive) else {
            continue;
        };
        let voxel = point.map(Fx::floor_voxels);
        if !world.voxels().get(voxel).is_some_and(Material::is_solid) {
            continue;
        }
        let [x, y, _] = voxel;
        let Some(standing) = world
            .surface()
            .node_of(x, y)
            .map(|node| world.surface().standing_z(node))
            .and_then(|z| i16::try_from(z).ok())
        else {
            continue;
        };
        if let Some(slot) = world
            .units_mut()
            .positions_mut()
            .get_mut(row.saturating_sub(1))
        {
            let [_, _, pz] = slot;
            *pz = Fx::from_voxels(standing);
        }
    }
}

/// Whether a live unit stands in the voxel `at`.
fn occupied(world: &World, at: [i32; 3]) -> bool {
    let units = world.units();
    units
        .positions()
        .iter()
        .zip(units.hit_points())
        .any(|(point, hp)| hp.is_alive() && point.map(Fx::floor_voxels) == at)
}

/// Whether a fill may go into the voxel `at`: it is air, no structure or
/// beacon stands on its column, and no footing holds it (a footing ignores
/// every edit, so a fill there would be paid for and refused). A walker of the
/// filling seat standing in it is set on the new ground ([`reseat_buried`]);
/// another seat's is waited for ([`work_voxel`]).
fn fillable(world: &World, at: [i32; 3]) -> bool {
    let [x, y, _] = at;
    world.voxels().get(at).is_some_and(Material::is_air)
        && !world.ground().building_on(x, y)
        && !world.footings().column(x, y)
}

/// Whether a footprint's levelling may fill the voxel `at`: it is air, no
/// building stands on its column, and no footing holds the voxel itself
/// ([`crate::footing::Footings::contains`], the test the voxel phase refuses
/// an edit by). A wall's fill asks more of a footing ([`fillable`]: none on
/// the column at any height); a footprint's need not, since the core's bore
/// holds its column only up to the generated surface, and a fill over a
/// fallen core's bore goes in.
fn level_fillable(world: &World, at: [i32; 3]) -> bool {
    let [x, y, _] = at;
    world.voxels().get(at).is_some_and(Material::is_air)
        && !world.ground().building_on(x, y)
        && !world.footings().contains(at)
}

/// Whether the voxel `at` may be dug by a footprint's levelling: terrain, not
/// bedrock, not the core's bore and no footing's (a footing ignores every
/// edit, so a dig there would be paid for and refused).
fn diggable(world: &World, seat: Option<SeatId>, at: [i32; 3]) -> bool {
    let [x, y, _] = at;
    // Another seat's buried cable is ground a dig takes, and so cuts
    // (`holdfast.md`, section 8: "the ground is removed down to its depth:
    // ... or digging"); a seat's own is left alone (S4's slice 3).
    let foreign_cable = |material: Material| {
        material
            .cable_of()
            .is_some_and(|owner| seat.is_none_or(|digger| digger != owner))
    };
    world.voxels().get(at).is_some_and(|material| {
        (material.terrain().is_some() && !material.is_bedrock()) || foreign_cable(material)
    }) && !world.bore().contains(at)
        && !world.footings().column(x, y)
}

/// Whether a cable may be laid at `at` (S4's slice 3): terrain a dig may
/// take, or the air a cut left in a trench, never bedrock, the core's bore or
/// a footing.
fn layable(world: &World, at: [i32; 3]) -> bool {
    let [x, y, _] = at;
    world.voxels().get(at).is_some_and(|material| {
        material.is_air() || (material.terrain().is_some() && !material.is_bedrock())
    }) && !world.bore().contains(at)
        && !world.footings().column(x, y)
}

/// The voxel `seat`'s cable is laid in at column `(x, y)`:
/// `materials.cable_depth_voxels` below the ground's top as it lies now, or,
/// where that voxel holds another seat's cable, the voxel one deeper, else
/// the one shallower that is still under the top, the first a cable may be
/// laid in ([`layable`]) that `in_play` also takes (the caller's test of the
/// beacon's sphere and protected areas, so a crossing is never chosen that
/// the drones would then pass over). Two runs cross in that column and both
/// stay whole, since wholeness reads a column at any depth
/// ([`crate::cable::column_holds`]); nothing is done to the other seat's
/// cable (the owner's "Cross under it", decisions-log items 272 (5) (a) and
/// 273). Where neither is free the depth voxel is the answer, which holds the
/// other seat's cable and is not layable, so the column waits as before.
/// `None` for a column with no ground, or a depth voxel off the map.
pub(crate) fn cable_voxel_at(
    world: &World,
    seat: SeatId,
    [x, y]: [i32; 2],
    in_play: impl Fn([i32; 3]) -> bool,
) -> Option<[i32; 3]> {
    let top = world.voxels().top_solid_z(x, y)?;
    let z = top.checked_sub(world.rules().cable().depth_voxels)?;
    let at = [x, y, z];
    let foreign = world
        .voxels()
        .get(at)?
        .cable_of()
        .is_some_and(|owner| owner != seat);
    if !foreign {
        return Some(at);
    }
    let free = |beside: &[i32; 3]| layable(world, *beside) && in_play(*beside);
    let deeper = z.checked_sub(1).map(|below| [x, y, below]).filter(free);
    let shallower = z
        .checked_add(1)
        .filter(|above| *above < top)
        .map(|above| [x, y, above])
        .filter(free);
    Some(deeper.or(shallower).unwrap_or(at))
}

/// Whether `at` lies in `beacon`'s play for a cable: inside its sphere and
/// outside its protected areas, the tests [`cable_voxel`] passes a column
/// over by beside [`layable`].
fn in_cable_play(
    world: &World,
    beacon: BeaconId,
    sphere: &crate::mandate::Sphere,
    at: [i32; 3],
) -> bool {
    voxel_point(at).is_some_and(|point| {
        !crate::mandate::protected(world, beacon, point) && sphere.holds_point(point)
    })
}

/// The settings of `beacon`, or the defaults for a row the table no longer
/// holds, which does no work.
fn settings_of(world: &World, beacon: BeaconId) -> Option<BeaconSite> {
    let row = world.beacons().row_of(beacon).ok()?;
    world.beacons().sites().get(row.index()).copied()
}

/// The seat that owns `beacon`, while it is a live beacon of a seat.
fn seat_of(world: &World, beacon: BeaconId) -> Option<SeatId> {
    let row = world.beacons().row_of(beacon).ok()?;
    let alive = world
        .beacons()
        .hit_points()
        .get(row.index())
        .is_some_and(|hp| hp.is_alive());
    let seat = SeatId::new(*world.beacons().seats().get(row.index())?);
    (alive && seat.is_some()).then_some(seat)
}

/// The levelling voxel a structure target at `anchor` needs next under
/// `terraform`, or `None` when its footprint is level (or cannot be levelled
/// further: a voxel that cannot be dug stays).
fn levelling(
    world: &World,
    seat: Option<SeatId>,
    terraform: Terraform,
    anchor: [Fx; 3],
) -> Option<VoxelJob> {
    let [x, y] = crate::targeting::column_of(anchor);
    let height = anchor.get(2)?.floor_voxels();
    let top = ground_top(world, x, y)?;
    // A fill is offered only where it may go in ([`level_fillable`]), as a
    // dig is only where it may come out ([`diggable`]): a footing ignores
    // every edit, so an offered fill it refused would be paid for again every
    // tick (decisions-log item 246; no paid edit is refused).
    if terraform.fills() && top < height.saturating_sub(1) {
        let at = [x, y, top.saturating_add(1)];
        if level_fillable(world, at) {
            return Some(VoxelJob {
                at,
                material: Material::DIRT,
                work: VoxelWork::LevelFill,
            });
        }
    }
    if terraform.digs() && top >= height {
        let at = [x, y, top];
        if diggable(world, seat, at) {
            return Some(VoxelJob {
                at,
                material: Material::AIR,
                work: VoxelWork::LevelDig,
            });
        }
    }
    None
}

/// The next voxel of a wall target's box in the class `class` of `count`, or
/// any class when `count` is zero: the lowest air voxel of each column between
/// the ground under the wall and the box's top, columns in `(y, x)` order. The
/// column is judged whole, so an inner voxel a blast took out is found under a
/// wall voxel still standing above it (the caller gates a wall filled whole
/// once behind `rebuild_destroyed`). A column whose lowest air voxel cannot be
/// filled is passed over: a voxel filled above it would stand on air.
fn wall_voxel(
    world: &World,
    beacon: BeaconId,
    seat: SeatId,
    columns: ColumnBox,
    top: i16,
    class: Option<Drone>,
) -> Option<VoxelJob> {
    let material = Material::wall(seat, false)?;
    let sphere = crate::mandate::Sphere::of(world, beacon)?;
    let [lx, ly] = columns.min_column();
    let [hx, hy] = columns.max_column();
    for y in i32::from(ly)..=i32::from(hy) {
        for x in i32::from(lx)..=i32::from(hx) {
            if class.is_some_and(|drone| class_of(x, y, drone.count) != drone.rank) {
                continue;
            }
            let Some(ground) = ground_under_walls(world, x, y) else {
                continue;
            };
            let Some(z) = lowest_air(world, x, y, ground, i32::from(top)) else {
                continue;
            };
            let at = [x, y, z];
            let Some(point) = voxel_point(at) else {
                continue;
            };
            if crate::mandate::protected(world, beacon, point)
                || !sphere.holds_point(point)
                || !fillable(world, at)
                || occupied(world, at)
                || own_point_target_on(world, seat, x, y)
            {
                continue;
            }
            if class.is_some_and(|drone| !drone.reaches(world, x, y)) {
                continue;
            }
            return Some(VoxelJob {
                at,
                material,
                work: VoxelWork::Wall,
            });
        }
    }
    None
}

/// The next voxel of the cable target at `row` of `beacon`, a beacon of
/// `seat`, in the class `class` (any class when `None`), or `None` when none
/// is due (S4's slice 3; `holdfast.md`, section 8): the first column of the
/// run from the target's near end that holds none of the seat's cable, its
/// voxel `materials.cable_depth_voxels` below the ground's top as it lies
/// now, or beside it where another seat's cable lies there
/// ([`cable_voxel_at`]). A column is passed over where that voxel lies outside the beacon's
/// sphere or a protected area, or is not terrain a dig may take or the air
/// a cut left ([`layable`]), or the drone cannot reach it. Once the cable
/// has been whole, a cut length is laid again only under
/// `rebuild_destroyed`, as a wall's.
fn cable_voxel(
    world: &World,
    beacon: BeaconId,
    seat: SeatId,
    row: usize,
    settings: BuildSettings,
    class: Option<Drone>,
) -> Option<VoxelJob> {
    let ends = world.targets().cable_ends().get(row).copied()?;
    let named = world
        .cables()
        .find(seat, crate::cable::ends_of(ends[0], ends[1]))?;
    let cable = world.cables().rows().get(named).copied()?;
    if cable.ever_whole && !settings.rebuild_destroyed {
        return None;
    }
    let material = Material::cable(seat)?;
    let sphere = crate::mandate::Sphere::of(world, beacon)?;
    // The run is the named cable's, from its lower id end, whichever end the
    // target wrote first: a diagonal run is not the same columns walked the
    // other way, and wholeness reads this one.
    let near = world.beacon_column(cable.ends[0])?;
    let far = world.beacon_column(cable.ends[1])?;
    for [x, y] in crate::cable::laid_columns(near, far) {
        if class.is_some_and(|drone| class_of(x, y, drone.count) != drone.rank) {
            continue;
        }
        if crate::cable::column_holds(world.voxels(), seat, [x, y]) {
            continue;
        }
        let Some(at) = cable_voxel_at(world, seat, [x, y], |beside| {
            in_cable_play(world, beacon, &sphere, beside)
        }) else {
            continue;
        };
        let Some(point) = voxel_point(at) else {
            continue;
        };
        if crate::mandate::protected(world, beacon, point)
            || !sphere.holds_point(point)
            || !layable(world, at)
        {
            continue;
        }
        if class.is_some_and(|drone| !drone.reaches(world, x, y)) {
            continue;
        }
        return Some(VoxelJob {
            at,
            material,
            work: VoxelWork::Cable,
        });
    }
    None
}

/// A Build target's wait at its site: its reason, and where it is told, where
/// that is a point ([`cable_blocked`], [`wall_blocked`],
/// [`levelling_blocked`], [`raise_blocked`]).
pub(crate) type SiteWait = (crate::mandate::TargetBlocked, Option<[Fx; 3]>);

/// Why the cable target at `row` of `beacon` waits (S4's slice 3; decisions-log
/// item 246: nothing waits silently), and where: `Ok(None)` while one of its
/// drones has a voxel to lay ([`cable_voxel`]), while its cable is whole, and
/// once it was whole and the writ does not rebuild. While voxels are left to
/// lay and no drone of the beacon takes any of them, because each falls to a
/// drone that cannot get to it ([`Drone::reaches`]), it waits
/// [`crate::mandate::TargetBlocked::OutOfReach`] at the first of them
/// ([`out_of_reach`]). Otherwise every column left to lay was refused, and the
/// reason told is the run's first gap's, from the near end ([`cable_gap`]).
///
/// # Errors
///
/// [`crate::ids::StaleRef::TargetBeacon`] for a row, a beacon, a named cable
/// or an end Stake the tables no longer hold, which the caller counts.
pub(crate) fn cable_blocked(
    world: &World,
    beacon: BeaconId,
    row: usize,
) -> Result<Option<SiteWait>, crate::ids::StaleRef> {
    let stale = crate::ids::StaleRef::TargetBeacon;
    let seat = seat_of(world, beacon).ok_or(stale)?;
    let site = settings_of(world, beacon).ok_or(stale)?;
    if let Some(first) = cable_voxel(world, beacon, seat, row, site.settings, None) {
        // Told at the plain depth voxel, never at a crossing's, as every
        // cable wait is ([`cable_gap`]): a wait's point never shows where
        // another seat's cable lies.
        let [x, y, _] = first.at;
        let told = world
            .voxels()
            .top_solid_z(x, y)
            .and_then(|top| top.checked_sub(world.rules().cable().depth_voxels))
            .and_then(|z| voxel_point([x, y, z]));
        return Ok(out_of_reach(world, beacon, (first.at, told), |drone| {
            cable_voxel(world, beacon, seat, row, site.settings, Some(drone)).is_some()
        }));
    }
    let ends = world
        .targets()
        .cable_ends()
        .get(row)
        .copied()
        .ok_or(stale)?;
    let named = world
        .cables()
        .find(seat, crate::cable::ends_of(ends[0], ends[1]))
        .ok_or(stale)?;
    let cable = world.cables().rows().get(named).copied().ok_or(stale)?;
    if cable.ever_whole && !site.settings.rebuild_destroyed {
        return Ok(None);
    }
    let near = world.beacon_column(cable.ends[0]).ok_or(stale)?;
    let far = world.beacon_column(cable.ends[1]).ok_or(stale)?;
    let Some(gap) = crate::cable::first_gap(world.voxels(), seat, near, far) else {
        return Ok(None);
    };
    let sphere = crate::mandate::Sphere::of(world, beacon).ok_or(stale)?;
    Ok(Some(cable_gap(world, (beacon, seat), &sphere, gap)))
}

/// Why [`cable_voxel`] refused the unlaid column `gap`, and the voxel the
/// cable would lie in there, judged in [`cable_voxel`]'s own order with each
/// refusal its own word:
///
/// - nowhere to lay: no ground at all, or the cable's depth below the map's
///   floor ([`crate::mandate::TargetBlocked::NoGround`], told at the column's
///   floor);
/// - one of the beacon's protected areas (`Protected`);
/// - outside its sphere (`OutsideSphere`, told at the column's floor), so a
///   seat is told of a building, or the height of anything, only on a column
///   inside its own holding;
/// - a footing, or a core's bore: the seat's own (`OwnBuildingOnColumn`) or
///   another seat's, never said whose (`OtherBuildingOnColumn`);
/// - a wall's voxel at the cable's depth (`Walled`);
/// - anything else no cable is laid in: bedrock, or another seat's cable
///   with no voxel beside it in play to cross by ([`cable_voxel_at`]), which
///   is told as no ground so the wait never names another seat's run
///   (`NoGround`).
///
/// Every reason is told at the depth voxel, `materials.cable_depth_voxels`
/// under the top, and never at a crossing's voxel.
fn cable_gap(
    world: &World,
    (beacon, seat): (BeaconId, SeatId),
    sphere: &crate::mandate::Sphere,
    gap: [i32; 2],
) -> SiteWait {
    use crate::mandate::TargetBlocked;
    let [x, y] = gap;
    let Some(top) = world.voxels().top_solid_z(x, y) else {
        return (TargetBlocked::NoGround, voxel_point([x, y, 0]));
    };
    // Every reason is told at the plain depth voxel, never at a crossing's,
    // so a wait's point never shows where another seat's cable lies (point
    // 65): a column with a crossing in play is no gap ([`cable_voxel`]).
    let at = top
        .checked_sub(world.rules().cable().depth_voxels)
        .map(|z| [x, y, z])
        .filter(|at| world.voxels().get(*at).is_some());
    // A wait told of a column outside the holding is told at its floor, so
    // it tells nothing of what stands there.
    let floor = voxel_point([x, y, 0]);
    let Some((at, point)) = at.and_then(|at| Some((at, voxel_point(at)?))) else {
        return (TargetBlocked::NoGround, floor);
    };
    if crate::mandate::protected(world, beacon, point) {
        return (TargetBlocked::Protected, Some(point));
    }
    if !sphere.holds_point(point) {
        return (TargetBlocked::OutsideSphere, floor);
    }
    let bore = world
        .bore()
        .columns()
        .iter()
        .find(|column| column.x == x && column.y == y && at[2] >= 0 && at[2] <= column.top);
    if world.footings().column(x, y) || bore.is_some() {
        let own = bore.map_or_else(
            || own_building_on(world, seat, x, y),
            |column| column.seat == seat,
        );
        let reason = if own {
            TargetBlocked::OwnBuildingOnColumn
        } else {
            TargetBlocked::OtherBuildingOnColumn
        };
        return (reason, Some(point));
    }
    let walled = world
        .voxels()
        .get(at)
        .is_some_and(|material| material.wall_of().is_some());
    let reason = if walled {
        TargetBlocked::Walled
    } else {
        TargetBlocked::NoGround
    };
    (reason, Some(point))
}

/// The next refill voxel inside `beacon`'s sphere in the class `class` (any
/// class when `None`): a column below the generated surface gets its lowest
/// air voxel filled, columns in `(y, x)` order over the sphere's square.
///
/// A refill leaves alone what is not a crater or a trench of open ground: a
/// column under one of the beacon's protected areas ("ground the mandate will
/// not dig, fill or build on"), a feature's footprint (a vent or a seam, where
/// filling would bury what a Generator stands on or a Mine beacon digs), and
/// a column a structure or a beacon stands on.
fn refill_voxel(world: &World, beacon: BeaconId, class: Option<Drone>) -> Option<VoxelJob> {
    let row = world.beacons().row_of(beacon).ok()?;
    let centre = world.beacons().positions().get(row.index()).copied()?;
    let [cx, cy] = crate::targeting::column_of(centre);
    // The square the beacon's sphere fits in, grown by a finished Spire
    // (decision 6), and the sphere itself, each read once.
    let radius = i32::from(world.sphere_radius_voxels_of(beacon));
    let sphere = crate::mandate::Sphere::of(world, beacon)?;
    for dy in radius.saturating_neg()..=radius {
        for dx in radius.saturating_neg()..=radius {
            let x = cx.saturating_add(dx);
            let y = cy.saturating_add(dy);
            let Some(made) = world.generated_surface().top(x, y) else {
                continue;
            };
            let Some(now) = ground_top(world, x, y) else {
                continue;
            };
            if now >= made {
                continue;
            }
            if class.is_some_and(|drone| class_of(x, y, drone.count) != drone.rank) {
                continue;
            }
            let at = [x, y, now.saturating_add(1)];
            let Some(point) = voxel_point(at) else {
                continue;
            };
            if !sphere.holds_point(point)
                || crate::mandate::protected(world, beacon, point)
                || world.features().at_column(x, y).is_some()
                || !fillable(world, at)
            {
                continue;
            }
            if class.is_some_and(|drone| !drone.reaches(world, x, y)) {
                continue;
            }
            return Some(VoxelJob {
                at,
                material: Material::DIRT,
                work: VoxelWork::Refill,
            });
        }
    }
    None
}

/// The build drone in `unit`'s next job, or `None` when it has none.
///
/// Its beacon's Build targets in table order, as the skeleton's drones raised
/// them: a protected target is passed over; a wall target's box gives the
/// drone the next voxel of its class; a structure target not yet bought is
/// levelled first, under the beacon's `terraform`, by the drone of its column's
/// class (a Generator is never levelled: it stands on its vent as the vent
/// lies), and the Build mandate buys it only once it is level; a structure
/// going up is raised by any drone that can get to it or beside it. Work out
/// of the drone's reach is passed over, so it never holds up the work after
/// it. Then, under `FILL` or `BOTH`, the refill.
#[must_use]
pub fn build_job(world: &World, unit: usize) -> Option<BuildJob> {
    let home = world.units().homes().get(unit).copied()?;
    let seat = seat_of(world, home)?;
    let site = settings_of(world, home)?;
    let class = rank_of(world, unit, UnitKind::BuildDrone, home)?;
    let here = world.units().positions().get(unit).copied()?;
    let drone = Drone {
        rank: class.0,
        count: class.1,
        here,
    };
    let terraform = site.settings.terraform;
    let targets = world.targets();
    let rows = targets
        .beacons()
        .iter()
        .zip(targets.kinds())
        .zip(targets.anchors().iter().zip(targets.built()))
        .zip(targets.areas().iter().zip(targets.wall_tops()))
        .enumerate();
    for (row, (((owner, kind), (anchor, built)), (columns, top))) in rows {
        if *owner != home || *kind != TargetKind::Build.id() {
            continue;
        }
        // A cable is laid column by column along its run, each voxel judged
        // where it lies, so its anchor (its near Stake's place) is no site
        // a protected area keeps (S4's slice 3).
        if targets
            .cable_ends()
            .get(row)
            .is_some_and(|ends| *ends != crate::tables::NO_CABLE)
        {
            if let Some(job) = cable_voxel(world, home, seat, row, site.settings, Some(drone)) {
                return Some(BuildJob::Voxel(job));
            }
            continue;
        }
        if crate::mandate::protected(world, home, *anchor) {
            continue;
        }
        if *top != NO_WALL {
            if wall_rebuild_barred(world, row, site.settings) {
                continue;
            }
            if let Some(job) = wall_voxel(world, home, seat, *columns, *top, Some(drone)) {
                return Some(BuildJob::Voxel(job));
            }
            continue;
        }
        // A target not yet bought is levelled first, under the beacon's
        // terraform, by the drone of its column's class: its construction
        // begins only on level ground, and from then on its footing ignores
        // every edit ([`crate::footing`]; the owner's ruling of 2026-10-20).
        if crate::mandate::needs_buying(world, home, row, *built) {
            if !crate::mandate::buildable(world, home, row) {
                continue;
            }
            if let Some(job) = levelling_due(world, row, terraform) {
                let [x, y, _] = job.at;
                if class_of(x, y, class.1) == class.0 && drone.reaches(world, x, y) {
                    return Some(BuildJob::Voxel(job));
                }
            }
            continue;
        }
        let Some(index) = crate::mandate::built_row(world, *built) else {
            continue;
        };
        let structures = world.structures();
        let going_up = structures.building().get(index).copied() == Some(true)
            && structures
                .hit_points()
                .get(index)
                .is_some_and(|hp| hp.is_alive());
        // Decision 6: a structure a fallen Spire's sphere left outside stands,
        // and no drone raises it until a Spire is rebuilt. Judged where the
        // structure stands, which is the ground it was bought on and not the
        // anchor the author wrote (decisions-log item 247).
        let at = structures.positions().get(index).copied()?;
        if !going_up || !crate::mandate::inside_sphere(world, home, at) {
            continue;
        }
        // A structure the drone cannot get to, nor to a place beside it, is
        // passed over, as a voxel out of its reach is: a drone that took it
        // would stand parked for good and leave the work after it undone
        // ([`raise_blocked`] tells the wait).
        if !drone.reaches_site(world, at) {
            continue;
        }
        return Some(BuildJob::Raise {
            structure: *built,
            at,
        });
    }
    if terraform.fills() {
        return refill_voxel(world, home, Some(drone)).map(BuildJob::Voxel);
    }
    None
}

/// How much voxel work `beacon` has for build drones, as fabrication counts
/// it (item 22): each wall target with a voxel left to fill, each cable target
/// with a voxel left to lay (S4's slice 3), and the refill as
/// one item when there is any. A structure's levelling is counted with its
/// structure, which the mandate already counts while it goes up.
#[must_use]
pub fn voxel_work(world: &World, beacon: BeaconId) -> u32 {
    let (Some(seat), Some(site)) = (seat_of(world, beacon), settings_of(world, beacon)) else {
        return 0;
    };
    let targets = world.targets();
    let rows = targets
        .beacons()
        .iter()
        .zip(targets.kinds())
        .zip(targets.anchors())
        .zip(targets.areas().iter().zip(targets.wall_tops()))
        .enumerate();
    let mut work: u32 = 0;
    for (row, (((owner, kind), anchor), (columns, top))) in rows {
        if *owner == beacon
            && *kind == TargetKind::Build.id()
            && *top != NO_WALL
            && !wall_rebuild_barred(world, row, site.settings)
            && !crate::mandate::protected(world, beacon, *anchor)
            && wall_voxel(world, beacon, seat, *columns, *top, None).is_some()
        {
            work = work.saturating_add(1);
        }
        // Each cable target with a voxel left to lay (S4's slice 3).
        if *owner == beacon
            && *kind == TargetKind::Build.id()
            && targets
                .cable_ends()
                .get(row)
                .is_some_and(|ends| *ends != crate::tables::NO_CABLE)
            && cable_voxel(world, beacon, seat, row, site.settings, None).is_some()
        {
            work = work.saturating_add(1);
        }
    }
    if site.settings.terraform.fills() && refill_voxel(world, beacon, None).is_some() {
        work = work.saturating_add(1);
    }
    work
}

/// The repair drone in `unit`'s next job, or `None` when it has none.
///
/// First the nearest patient inside its beacon's sphere, ties to the lowest
/// row, units before structures: an own structure below the beacon's
/// `repair_threshold_pct` that is not still going up (0 never repairs one;
/// decision 38), and every own unit below full, the commander included and
/// the drone itself not (spec section 4). Then a cracked own wall voxel of its
/// class inside the sphere (decision 42). Then the nearer of the wreck and the
/// ruin nearest the beacon, any seat's (spec section 7).
#[must_use]
pub fn repair_job(world: &World, unit: usize) -> Option<RepairJob> {
    let home = world.units().homes().get(unit).copied()?;
    let seat = seat_of(world, home)?;
    let site = settings_of(world, home)?;
    let here = world.units().positions().get(unit).copied()?;
    let healing = world.units().busy_until().get(unit).copied() == Some(HEALING);
    if let Some((patient, at)) = nearest_patient(
        world,
        home,
        seat,
        site.settings,
        (here, healing),
        Some(unit),
    ) {
        return Some(RepairJob::Heal { patient, at });
    }
    let class = rank_of(world, unit, UnitKind::RepairDrone, home)?;
    let drone = Drone {
        rank: class.0,
        count: class.1,
        here,
    };
    if let Some(job) = cracked_wall(
        world,
        home,
        seat,
        site.settings.repair_threshold_pct,
        Some(drone),
    ) {
        return Some(RepairJob::Restore(job));
    }
    salvage_job(world, home)
}

/// The patient nearest `here` inside `beacon`'s sphere, or `None`.
fn nearest_patient(
    world: &World,
    beacon: BeaconId,
    seat: SeatId,
    settings: BuildSettings,
    (here, healing): ([Fx; 3], bool),
    skip: Option<usize>,
) -> Option<(Patient, [Fx; 3])> {
    let sphere = crate::mandate::Sphere::of(world, beacon)?;
    let mut best: Option<(Sq, u8, usize, Patient, [Fx; 3])> = None;
    let mut consider = |tag: u8, row: usize, patient: Patient, at: [Fx; 3]| {
        let key = (Sq::between(here, at), tag, row);
        if best.is_none_or(|(d, t, r, _, _)| key < (d, t, r)) {
            best = Some((key.0, tag, row, patient, at));
        }
    };
    let units = world.units();
    let rows = units
        .seats()
        .iter()
        .zip(units.kinds())
        .zip(units.hit_points().iter().zip(units.positions()))
        .enumerate();
    for (row, ((owner, kind), (hp, at))) in rows {
        if *owner != seat.raw() || !hp.is_alive() || skip == Some(row) {
            continue;
        }
        let Some(kind) = UnitKind::from_id(*kind) else {
            continue;
        };
        if hp.raw() >= world.unit_max_hp(kind).raw() || !sphere.holds_point(*at) {
            continue;
        }
        if let Some(index) = Row::of_index(row) {
            consider(0, row, Patient::Unit(index), *at);
        }
    }
    if settings.repair_threshold_pct > 0 {
        let structures = world.structures();
        let rows = structures
            .seats()
            .iter()
            .zip(structures.kinds())
            .zip(structures.hit_points().iter().zip(structures.positions()))
            .zip(structures.building())
            .enumerate();
        for (row, (((owner, kind), (hp, at)), building)) in rows {
            if *owner != seat.raw() || !hp.is_alive() || *building {
                continue;
            }
            let Some(max) =
                StructureKind::from_id(*kind).and_then(|kind| world.structure_max_hp(kind))
            else {
                continue;
            };
            // A repair once begun runs to full: a structure stays a patient of
            // the drone that is repairing it ([`HEALING`]) until it is whole,
            // though it rose past the threshold on the way (decision 38's
            // "once it falls below"). A drone merely standing beside a
            // structure above the threshold begins nothing.
            let begun = healing && hp.raw() < max.raw() && at_work(world, here, *at);
            if !(below_threshold(hp.raw(), max.raw(), settings.repair_threshold_pct) || begun)
                || !sphere.holds_point(*at)
            {
                continue;
            }
            if let Some(index) = Row::of_index(row) {
                consider(1, row, Patient::Structure(index), *at);
            }
        }
        let beacons = world.beacons();
        let rows = beacons
            .seats()
            .iter()
            .zip(beacons.ids())
            .zip(beacons.hit_points().iter().zip(beacons.positions()))
            .enumerate();
        for (row, ((owner, id), (hp, at))) in rows {
            if *owner != seat.raw() || !hp.is_alive() {
                continue;
            }
            let max = world.beacon_max_hp(BeaconId::new(*id));
            let begun = healing && hp.raw() < max.raw() && at_work(world, here, *at);
            if !(below_threshold(hp.raw(), max.raw(), settings.repair_threshold_pct) || begun)
                || !sphere.holds_point(*at)
            {
                continue;
            }
            if let Some(index) = Row::of_index(row) {
                consider(2, row, Patient::Beacon(index), *at);
            }
        }
    }
    best.map(|(_, _, _, patient, at)| (patient, at))
}

/// Whether `hp` of `max` is below `pct` percent of it: `hp * 100 < pct * max`.
#[must_use]
pub fn below_threshold(hp: i32, max: i32, pct: u8) -> bool {
    i64::from(hp).saturating_mul(100) < i64::from(pct).saturating_mul(i64::from(max))
}

/// The next cracked own wall voxel inside `beacon`'s sphere in the class
/// `class` (any class when `None`), or `None`.
///
/// Read over every column of the sphere's square, `(y, x)` order, from the
/// ground's top down through the wall standing there: any wall of the seat's,
/// whatever target built it or whether one still names it (the owner's ruling
/// of 2026-10-20). A wall voxel is its seat's while it lies inside one of
/// the seat's live spheres (E14, decision 42), which this beacon's is; one
/// outside every live sphere is neutral, and nobody's to repair. A wall
/// inside a sphere of the seat's whose beacon has no repair drone waits for a
/// drone homed there: only a Build beacon fabricates one, and a drone
/// re-homed to another writ keeps its job.
fn cracked_wall(
    world: &World,
    beacon: BeaconId,
    seat: SeatId,
    threshold: u8,
    class: Option<Drone>,
) -> Option<VoxelJob> {
    // A wall voxel has two levels, whole and cracked, so a cracked one is
    // below any threshold a beacon can name above zero, and a threshold of 0
    // never repairs it, as it never repairs a structure (the owner's ruling of
    // 2026-10-20: walls follow the same two settings as every structure).
    if threshold == 0 {
        return None;
    }
    let whole = Material::wall(seat, false)?;
    let row = world.beacons().row_of(beacon).ok()?;
    let [cx, cy] = world
        .beacons()
        .positions()
        .get(row.index())
        .copied()
        .map(crate::targeting::column_of)?;
    // The square the beacon's sphere fits in, grown by a finished Spire
    // (decision 6), and the sphere itself, each read once.
    let radius = i32::from(world.sphere_radius_voxels_of(beacon));
    let sphere = crate::mandate::Sphere::of(world, beacon)?;
    for dy in radius.saturating_neg()..=radius {
        for dx in radius.saturating_neg()..=radius {
            let (x, y) = (cx.saturating_add(dx), cy.saturating_add(dy));
            if class.is_some_and(|drone| class_of(x, y, drone.count) != drone.rank) {
                continue;
            }
            let Some(mut z) = ground_top(world, x, y) else {
                continue;
            };
            // A wall stands on the ground's top: read down through its voxels,
            // and past any air a blast left between them, to the first solid
            // voxel that is no wall. The column is judged whole.
            loop {
                let material = world.voxels().get([x, y, z]);
                let Some((builder, cracked)) = material.and_then(Material::wall_of) else {
                    if !material.is_some_and(Material::is_air) {
                        break;
                    }
                    let Some(below) = z.checked_sub(1).filter(|below| *below >= 0) else {
                        break;
                    };
                    z = below;
                    continue;
                };
                let at = [x, y, z];
                let inside = voxel_point(at).is_some_and(|point| sphere.holds_point(point));
                if builder == seat
                    && cracked
                    && inside
                    && class.is_none_or(|drone| drone.reaches(world, x, y))
                {
                    return Some(VoxelJob {
                        at,
                        material: whole,
                        work: VoxelWork::Restore,
                    });
                }
                let Some(below) = z.checked_sub(1).filter(|below| *below >= 0) else {
                    break;
                };
                z = below;
            }
        }
    }
    None
}

/// The nearer of the wreck and the ruin nearest `beacon`'s anchor inside its
/// sphere with salvage left, ties to the wreck; `None` when there is neither.
fn salvage_job(world: &World, beacon: BeaconId) -> Option<RepairJob> {
    let row = world.beacons().row_of(beacon).ok()?;
    let centre = world.beacons().positions().get(row.index()).copied()?;
    let wreck = world.wreck_in_sphere(beacon).and_then(|at| {
        let place = world.wrecks().positions().get(at.index()).copied()?;
        Some((Sq::between(centre, place), RepairJob::Wreck(at)))
    });
    let ruin = ruin_in_sphere(world, beacon).and_then(|at| {
        let place = world.structures().positions().get(at.index()).copied()?;
        Some((Sq::between(centre, place), RepairJob::Ruin(at)))
    });
    match (wreck, ruin) {
        (Some((dw, w)), Some((dr, r))) => Some(if dr < dw { r } else { w }),
        (Some((_, w)), None) => Some(w),
        (None, Some((_, r))) => Some(r),
        (None, None) => None,
    }
}

/// The ruin nearest `beacon`'s anchor inside its sphere, ties to the lowest
/// row, or `None`. A ruin is a structure row nobody owns that is not free
/// (S2's plan, E1), salvageable by any seat's reclaim drones (spec section
/// 5).
#[must_use]
pub fn ruin_in_sphere(world: &World, beacon: BeaconId) -> Option<Row> {
    let sphere = crate::mandate::Sphere::of(world, beacon)?;
    let row = world.beacons().row_of(beacon).ok()?;
    let centre = world.beacons().positions().get(row.index()).copied()?;
    let structures = world.structures();
    let mut best: Option<(Sq, usize)> = None;
    let rows = structures
        .seats()
        .iter()
        .zip(structures.frees())
        .zip(structures.positions().iter().zip(structures.ruined_at()))
        .enumerate();
    for (index, ((owner, free), (at, ruined))) in rows {
        if *free
            || SeatId::new(*owner).is_some()
            || *ruined == crate::tables::NOT_RUINED
            || !sphere.holds_point(*at)
        {
            continue;
        }
        let key = (Sq::between(centre, *at), index);
        if best.is_none_or(|held| key < held) {
            best = Some(key);
        }
    }
    best.and_then(|(_, index)| Row::of_index(index))
}

/// How much repair work `beacon` has in hand, as fabrication counts it (item
/// 22; spec section 9: repair drones are "fabricated by Build beacons on work
/// in hand"): each patient, a cracked wall as one item, and each wreck and
/// ruin inside the sphere.
#[must_use]
pub fn repair_work(world: &World, beacon: BeaconId) -> u32 {
    let (Some(seat), Some(site)) = (seat_of(world, beacon), settings_of(world, beacon)) else {
        return 0;
    };
    let Some(sphere) = crate::mandate::Sphere::of(world, beacon) else {
        return 0;
    };
    let mut work: u32 = 0;
    let units = world.units();
    let rows = units
        .seats()
        .iter()
        .zip(units.kinds())
        .zip(units.hit_points().iter().zip(units.positions()));
    for ((owner, kind), (hp, at)) in rows {
        let wounded =
            UnitKind::from_id(*kind).is_some_and(|kind| hp.raw() < world.unit_max_hp(kind).raw());
        if *owner == seat.raw() && hp.is_alive() && wounded && sphere.holds_point(*at) {
            work = work.saturating_add(1);
        }
    }
    if site.settings.repair_threshold_pct > 0 {
        let structures = world.structures();
        let rows = structures
            .seats()
            .iter()
            .zip(structures.kinds())
            .zip(structures.hit_points().iter().zip(structures.positions()))
            .zip(structures.building());
        for (((owner, kind), (hp, at)), building) in rows {
            let damaged = StructureKind::from_id(*kind)
                .and_then(|kind| world.structure_max_hp(kind))
                .is_some_and(|max| {
                    below_threshold(hp.raw(), max.raw(), site.settings.repair_threshold_pct)
                });
            if *owner == seat.raw()
                && hp.is_alive()
                && !*building
                && damaged
                && sphere.holds_point(*at)
            {
                work = work.saturating_add(1);
            }
        }
        let beacons = world.beacons();
        let rows = beacons
            .seats()
            .iter()
            .zip(beacons.ids())
            .zip(beacons.hit_points().iter().zip(beacons.positions()));
        for ((owner, id), (hp, at)) in rows {
            let max = world.beacon_max_hp(BeaconId::new(*id));
            if *owner == seat.raw()
                && hp.is_alive()
                && below_threshold(hp.raw(), max.raw(), site.settings.repair_threshold_pct)
                && sphere.holds_point(*at)
            {
                work = work.saturating_add(1);
            }
        }
    }
    if cracked_wall(
        world,
        beacon,
        seat,
        site.settings.repair_threshold_pct,
        None,
    )
    .is_some()
    {
        work = work.saturating_add(1);
    }
    work.saturating_add(salvage_work(world, beacon))
}

/// The wrecks and ruins with salvage left inside `beacon`'s sphere, any seat's:
/// repair work as fabrication counts it ([`repair_work`]).
fn salvage_work(world: &World, beacon: BeaconId) -> u32 {
    let mut work: u32 = 0;
    let centre = world
        .beacons()
        .row_of(beacon)
        .ok()
        .and_then(|row| world.beacons().positions().get(row.index()).copied());
    if let Some(centre) = centre {
        let limit = Sq::of_radius(world.sphere_radius_of(beacon));
        let wrecks = world.wrecks();
        for ((free, value), at) in wrecks
            .frees()
            .iter()
            .zip(wrecks.salvages())
            .zip(wrecks.positions())
        {
            if !*free && value.raw() > 0 && Sq::between(centre, *at) <= limit {
                work = work.saturating_add(1);
            }
        }
        let structures = world.structures();
        let rows = structures
            .seats()
            .iter()
            .zip(structures.frees())
            .zip(structures.positions().iter().zip(structures.ruined_at()));
        for ((owner, free), (at, ruined)) in rows {
            if !*free
                && !SeatId::new(*owner).is_some()
                && *ruined != crate::tables::NOT_RUINED
                && Sq::between(centre, *at) <= limit
            {
                work = work.saturating_add(1);
            }
        }
    }
    work
}

/// One window of work's price: what the drones of `kind` homed to `beacon`
/// that stand at a paid job would draw over the next decision interval and
/// over the next second.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Need {
    interval: i64,
    second: i64,
}

/// What a fund of `held` must be topped up by for `need`: `None` while it
/// covers the coming interval, otherwise the price of [`TOP_UP_TICKS`] of the work
/// less what it holds.
fn top_up(held: Money, need: Need) -> Option<Money> {
    if need.interval <= 0 || held.raw() >= need.interval {
        return None;
    }
    let amount = need.second.max(need.interval).saturating_sub(held.raw());
    (amount > 0).then_some(Money::new(amount))
}

/// How many voxels one drone finishes in `ticks`, at least one.
fn voxels_in(world: &World, ticks: u32) -> i64 {
    let per = world.rules().site().ticks_per_voxel.max(1);
    let whole = ticks.saturating_add(per.saturating_sub(1)).checked_div(per);
    // E7: cannot miss: `per` is at least one
    i64::from(whole.unwrap_or(1).max(1))
}

/// The Repair band's top-up `beacon` asks for, or `None` (decision 43).
#[must_use]
pub fn repair_shortfall(world: &World, beacon: BeaconId) -> Option<Money> {
    let site = settings_of(world, beacon)?;
    let interval = world.decision_ticks();
    let per_tick = world.rules().site().repair_hp_per_tick.raw();
    let price = world.rules().wall_cost_per_voxel().raw();
    let mut need = Need::default();
    for unit in drones_of(world, beacon, UnitKind::RepairDrone) {
        let Some(here) = world.units().positions().get(unit).copied() else {
            continue;
        };
        match repair_job(world, unit) {
            Some(RepairJob::Heal { patient, at }) if at_work(world, here, at) => {
                let Some((hp, max, cost)) = patient_state(world, patient) else {
                    continue;
                };
                let charge = |ticks: u32| {
                    let steps = i64::from(ticks).saturating_mul(i64::from(per_tick));
                    let to = i64::from(hp).saturating_add(steps).min(i64::from(max));
                    // E7: cannot miss: `to` lies between `hp` and `max`, both `i32`
                    let to = i32::try_from(to).unwrap_or(max);
                    repair_charge(cost, hp, to, max).raw()
                };
                need.interval = need.interval.saturating_add(charge(interval));
                need.second = need.second.saturating_add(charge(TOP_UP_TICKS));
            }
            Some(RepairJob::Restore(job)) if at_voxel(world, here, job.at) => {
                need.interval = need
                    .interval
                    .saturating_add(price.saturating_mul(voxels_in(world, interval)));
                need.second = need
                    .second
                    .saturating_add(price.saturating_mul(voxels_in(world, TOP_UP_TICKS)));
            }
            _ => {}
        }
    }
    top_up(site.repair_fund, need)
}

/// The Build band's voxel top-up `beacon` asks for, or `None`.
#[must_use]
pub fn build_shortfall(world: &World, beacon: BeaconId) -> Option<Money> {
    let site = settings_of(world, beacon)?;
    let interval = world.decision_ticks();
    let price = world.rules().wall_cost_per_voxel().raw();
    let mut need = Need::default();
    for unit in drones_of(world, beacon, UnitKind::BuildDrone) {
        let Some(here) = world.units().positions().get(unit).copied() else {
            continue;
        };
        if let Some(BuildJob::Voxel(job)) = build_job(world, unit)
            && at_voxel(world, here, job.at)
        {
            need.interval = need
                .interval
                .saturating_add(price.saturating_mul(voxels_in(world, interval)));
            need.second = need
                .second
                .saturating_add(price.saturating_mul(voxels_in(world, TOP_UP_TICKS)));
        }
    }
    top_up(site.build_fund, need)
}

/// The rows of the live drones of `kind` homed to `beacon` whose home is lit,
/// in row order.
fn drones_of(world: &World, beacon: BeaconId, kind: UnitKind) -> impl Iterator<Item = usize> + '_ {
    let lit = crate::power::beacon_is_live(world, beacon);
    let units = world.units();
    units
        .kinds()
        .iter()
        .zip(units.homes())
        .zip(units.hit_points())
        .enumerate()
        .filter(move |(_, ((of, home), hp))| {
            lit && **of == kind.id() && **home == beacon && hp.is_alive()
        })
        .map(|(row, _)| row)
}

/// A patient's hit points, its maximum and its build cost (the commander's is
/// nothing), or `None` for a row that is no longer a live patient.
fn patient_state(world: &World, patient: Patient) -> Option<(i32, i32, Money)> {
    match patient {
        Patient::Unit(row) => {
            let units = world.units();
            let kind = UnitKind::from_id(*units.kinds().get(row.index())?)?;
            let hp = units.hit_points().get(row.index())?.raw();
            let cost = if kind == UnitKind::Commander {
                Money::ZERO
            } else {
                world.unit_cost(kind)
            };
            (hp > 0).then_some((hp, world.unit_max_hp(kind).raw(), cost))
        }
        Patient::Structure(row) => {
            let structures = world.structures();
            let kind = StructureKind::from_id(*structures.kinds().get(row.index())?)?;
            let hp = structures.hit_points().get(row.index())?.raw();
            let max = world.structure_max_hp(kind)?.raw();
            (hp > 0).then_some((hp, max, world.structure_cost(kind)))
        }
        Patient::Beacon(row) => {
            let beacons = world.beacons();
            let id = BeaconId::new(*beacons.ids().get(row.index())?);
            let hp = beacons.hit_points().get(row.index())?.raw();
            let max = world.beacon_max_hp(id).raw();
            (hp > 0).then_some((hp, max, world.beacon_cost()))
        }
    }
}

/// The eight columns around one, in the order a drone looks for a stand.
const AROUND: [[i32; 2]; 8] = [
    [1, 0],
    [0, 1],
    [-1, 0],
    [0, -1],
    [1, 1],
    [-1, 1],
    [-1, -1],
    [1, -1],
];

/// Whether a walker on `here`'s column can walk to the column `(x, y)`: both
/// are walkable and the abstract graph joins them (the same two array reads
/// that refuse a route, item 60).
fn reachable(world: &World, here: [Fx; 3], x: i32, y: i32) -> bool {
    let [hx, hy] = crate::targeting::column_of(here);
    match (
        world.surface().node_of(hx, hy),
        world.surface().node_of(x, y),
    ) {
        (Some(from), Some(to)) => world.clusters().connected(world.surface(), from, to),
        _ => false,
    }
}

/// Whether `here` stands beside the column `(x, y)`: within the arrival
/// radius of it across the ground, whatever the height (on it included). A
/// drone works a column from beside it, so a footprint raised above its
/// neighbours, a wall's next voxel and a crater's floor are all in reach of a
/// drone standing on the ground next to them.
fn beside(world: &World, here: [Fx; 3], x: i32, y: i32) -> bool {
    let [hx, hy] = crate::targeting::column_of(here);
    let reach = i64::from(world.rules().arrive_radius_voxels());
    let dx = i64::from(hx.saturating_sub(x));
    let dy = i64::from(hy.saturating_sub(y));
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)) <= reach.saturating_mul(reach)
}

/// A place to stand beside the column `(x, y)` that a walker at `here` can
/// reach: the first of its eight neighbours, in [`AROUND`]'s order, that is
/// walkable and joined to `here`'s column. `None` when none is.
fn stand_beside(world: &World, here: [Fx; 3], x: i32, y: i32) -> Option<[Fx; 3]> {
    AROUND.iter().find_map(|[dx, dy]| {
        let (sx, sy) = (x.saturating_add(*dx), y.saturating_add(*dy));
        reachable(world, here, sx, sy).then(|| world.standing_point([sx, sy, 0]))
    })
}

/// Whether a drone at `here` is at work on something standing at `there`: as
/// the skeleton's drones were, within the arrival radius of it; or, when its
/// column cannot be walked to (a footprint levelled above its neighbours, a
/// wreck in a crater), beside it.
fn at_work(world: &World, here: [Fx; 3], there: [Fx; 3]) -> bool {
    if crate::programs::within(here, there, world.arrive_radius()) {
        return true;
    }
    let [x, y] = crate::targeting::column_of(there);
    !reachable(world, here, x, y) && beside(world, here, x, y)
}

/// Walk a drone at `here` toward work standing at `there`: to it while its
/// column can be walked to, as the skeleton's drones did, and otherwise to a
/// stand beside it. A drone that can reach neither waits where it is.
fn go_to_work(world: &mut World, unit: u32, here: [Fx; 3], there: [Fx; 3]) {
    let [x, y] = crate::targeting::column_of(there);
    if reachable(world, here, x, y) {
        world.send_unit(unit, there);
    } else if let Some(stand) = stand_beside(world, here, x, y) {
        world.send_unit(unit, stand);
    } else {
        world.park_unit(unit);
    }
}

/// Whether a drone at `here` is at work on the voxel `at`: beside its column,
/// or on it, a fill setting it on the new ground ([`reseat_buried`]).
fn at_voxel(world: &World, here: [Fx; 3], at: [i32; 3]) -> bool {
    let [x, y, _] = at;
    beside(world, here, x, y)
}

/// Whether two voxels lie in one column.
const fn same_column([ax, ay, _]: [i32; 3], [bx, by, _]: [i32; 3]) -> bool {
    ax == bx && ay == by
}

/// Walk a drone at `here` to a stand beside the voxel `at`'s column.
fn go_to_voxel(world: &mut World, unit: u32, here: [Fx; 3], at: [i32; 3]) {
    let [x, y, _] = at;
    match stand_beside(world, here, x, y) {
        Some(stand) => world.send_unit(unit, stand),
        None => world.park_unit(unit),
    }
}

/// Which fund a voxel job draws on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fund {
    Repair,
    Build,
}

impl World {
    /// Write `beacon`'s Build settings over what it holds (a committed
    /// settings row), or back to the defaults (a mandate switch).
    pub(crate) fn set_build_settings(&mut self, row: usize, settings: BuildSettings) {
        if let Some(slot) = self.beacons.sites_mut().get_mut(row) {
            slot.settings = settings;
        }
    }

    /// The Quartermaster's fill of a site fund: `amount` moves onto `beacon`'s
    /// repair or build fund. `false` for a beacon the table no longer holds,
    /// so nothing is charged.
    pub(crate) fn pay_site_fund(&mut self, beacon: BeaconId, repair: bool, amount: Money) -> bool {
        let Ok(row) = self.beacons.row_of(beacon) else {
            return false;
        };
        let Some(slot) = self.beacons.sites_mut().get_mut(row.index()) else {
            return false;
        };
        let fund = if repair {
            &mut slot.repair_fund
        } else {
            &mut slot.build_fund
        };
        let Some(sum) = fund.checked_add(amount) else {
            return false;
        };
        *fund = sum;
        true
    }

    /// Draw `amount` from `beacon`'s fund: `false`, drawing nothing, when the
    /// fund does not cover it.
    fn draw_fund(&mut self, beacon: BeaconId, fund: Fund, amount: Money) -> bool {
        let Ok(row) = self.beacons.row_of(beacon) else {
            return false;
        };
        let Some(slot) = self.beacons.sites_mut().get_mut(row.index()) else {
            return false;
        };
        let held = match fund {
            Fund::Repair => &mut slot.repair_fund,
            Fund::Build => &mut slot.build_fund,
        };
        match held.checked_sub(amount) {
            Some(left) if left.raw() >= 0 => {
                *held = left;
                true
            }
            _ => false,
        }
    }

    /// Recycle `structure`, a structure of `seat`'s standing for a Build target
    /// a settings edit dropped (S2-10, decision 26): refund
    /// `economy.recycle_refund_percent` of its remaining value, as recycling
    /// a beacon does, and take it out of the world. Its hit points go to zero
    /// and the ordinary settlement runs, so whatever damage anybody had done
    /// to it is credited through the damage split ([`crate::credit`]) exactly
    /// as a beacon's recycle is; it leaves no wreck, because it was not
    /// destroyed. `false` for a structure that is not `seat`'s or not alive,
    /// and for a live one of no value, a kind with no hit-point maximum,
    /// which a legal world never holds: that one is counted
    /// ([`SiteDrops::recycle_unvalued`]).
    pub(crate) fn recycle_structure(&mut self, seat: SeatId, structure: StructureId) -> bool {
        let Ok(row) = self.structures.row_of(structure) else {
            return false;
        };
        let index = row.index();
        let (Some(owner), Some(hp)) = (
            self.structures.seats().get(index).copied(),
            self.structures.hit_points().get(index).copied(),
        ) else {
            return false;
        };
        if owner != seat.raw() || !hp.is_alive() {
            return false;
        }
        let valued = self
            .structures
            .kinds()
            .get(index)
            .copied()
            .and_then(StructureKind::from_id)
            .and_then(|kind| Some((kind, self.structure_max_hp(kind)?)));
        let Some((kind, max)) = valued else {
            self.site_drops.recycle_unvalued = self.site_drops.recycle_unvalued.saturating_add(1);
            return false;
        };
        let remaining = crate::economy::value_of(self.structure_cost(kind), hp.raw(), max.raw());
        let refund = crate::economy::percent_of(remaining, self.rules.recycle_refund_percent());
        if let Some(slot) = self.structures.hit_points_mut().get_mut(index) {
            *slot = Hp::ZERO;
        }
        self.credit_treasury(seat, refund);
        let at = self.structures.positions().get(index).copied();
        let mut emission = Emission::of(EventKind::StructureRecycled)
            .seat(seat)
            .subject_of(AssetId::of_structure(structure))
            .value(refund.raw());
        if let Some(point) = at {
            emission = emission.at(Position::from_array(point));
        }
        let tick = self.tick;
        self.emit(tick, emission);
        true
    }

    /// Commit a `recycle_structure` row at `beacon` (decisions-log item 249):
    /// recycle the live structure of `seat`'s homed to `beacon` that stands on
    /// `column` ([`World::recycle_structure`]: its remaining value's recycle
    /// percent back, the damage split booked, no wreck), and take its Build
    /// target with it: the beacon's target linked to it, and the beacon's
    /// point target on the column, which a seat holds one of
    /// ([`World::build_row_at`]; decisions-log item 247) and which would
    /// otherwise buy it again at full price, as `rebuild_destroyed` would buy
    /// back the linked one. A replacement is written after the row. One
    /// building stands on a column, so at most one structure is found.
    ///
    /// One unit to `meter` a structure row read, up to the one found, and one
    /// a target row the removal reads.
    ///
    /// # Errors
    ///
    /// [`StepFailure::NoStructureThere`] when no such structure stands there;
    /// nothing is recycled or removed.
    pub(crate) fn recycle_structure_at(
        &mut self,
        seat: SeatId,
        beacon: BeaconId,
        column: [i32; 2],
        meter: &dyn crate::seams::Meter,
    ) -> Result<(), crate::interpreter::StepFailure> {
        let structure = self
            .own_structure_on(seat, beacon, column, None, meter)
            .and_then(|row| self.structures.ids().get(row).copied())
            .map(StructureId::new)
            .ok_or(crate::interpreter::StepFailure::NoStructureThere)?;
        if !self.recycle_structure(seat, structure) {
            return Err(crate::interpreter::StepFailure::NoStructureThere);
        }
        // One unit a target row read: every row the table held.
        meter.rows(crate::math::index::row(self.targets.len()));
        let mut row: usize = 0;
        while row < crate::math::index::row(self.targets.len()) {
            let point_on_column = self
                .targets
                .blueprints()
                .get(row)
                .is_some_and(|blueprint| !StructureKind::id_is_by_the_voxel(*blueprint))
                && self
                    .targets
                    .anchors()
                    .get(row)
                    .is_some_and(|anchor| crate::targeting::column_of(*anchor) == column);
            if self.targets.beacons().get(row).copied() == Some(beacon)
                && self.targets.kinds().get(row).copied() == Some(TargetKind::Build.id())
                && (self.targets.built().get(row).copied() == Some(structure) || point_on_column)
            {
                self.targets.remove(row);
            } else {
                row = row.saturating_add(1);
            }
        }
        Ok(())
    }

    /// The row of the live structure of `seat`'s homed to `beacon` that
    /// stands, or is going up, on `column`, of `kind` when one is given: one
    /// building stands on a column (decisions-log items 246 and 247), so at
    /// most one is, but a structure of another kind on the column is passed
    /// over rather than answered, so a turn never mistakes it for the Sentry
    /// it names. What a `recycle_structure` row (any kind) and an install
    /// row's turn (a Sentry) find (decisions-log items 249 and 250). One unit
    /// to `meter` a structure row read, up to the one found.
    pub(crate) fn own_structure_on(
        &self,
        seat: SeatId,
        beacon: BeaconId,
        column: [i32; 2],
        kind: Option<StructureKind>,
        meter: &dyn crate::seams::Meter,
    ) -> Option<usize> {
        let structures = &self.structures;
        let mut read: usize = 0;
        let found = structures
            .seats()
            .iter()
            .zip(structures.homes())
            .zip(structures.hit_points().iter().zip(structures.positions()))
            .zip(structures.kinds())
            .inspect(|_| read = read.saturating_add(1))
            .position(|(((owner, home), (hp, at)), held)| {
                *owner == seat.raw()
                    && *home == beacon
                    && hp.is_alive()
                    && kind.is_none_or(|kind| *held == kind.id())
                    && crate::targeting::column_of(*at) == column
            });
        meter.rows(read);
        found
    }

    /// Recycle every live structure of `seat`'s homed to `beacon`, each as
    /// [`World::recycle_structure`] recycles one: the beacon is being recycled,
    /// and its structures go with it, refunded, rather than left as ruins any
    /// seat's drones may salvage (decisions-log item 249, the owner's answer
    /// of 2026-11-29). Walked by row, so nothing allocates inside a tick: a
    /// recycle writes hit points and frees no row. A structure of no value is
    /// left and counted ([`SiteDrops::recycle_unvalued`]). One unit to
    /// `meter` a structure row read.
    pub(crate) fn recycle_structures_of(
        &mut self,
        seat: SeatId,
        beacon: BeaconId,
        meter: &dyn crate::seams::Meter,
    ) {
        let count = crate::math::index::row(self.structures.len());
        meter.rows(count);
        for index in 0..count {
            let (Some(id), Some(owner), Some(home), Some(hp)) = (
                self.structures.ids().get(index).copied(),
                self.structures.seats().get(index).copied(),
                self.structures.homes().get(index).copied(),
                self.structures.hit_points().get(index).copied(),
            ) else {
                continue;
            };
            if owner == seat.raw() && home == beacon && hp.is_alive() {
                let _ = self.recycle_structure(seat, StructureId::new(id));
            }
        }
    }

    /// Lift the ruin in `row`: its salvage, `economy.salvage_percent` of its
    /// kind's build cost, and its row freed, as the ash's burial frees one.
    /// `None` for a row that holds no ruin.
    fn lift_ruin(&mut self, row: Row) -> Option<Money> {
        let index = row.index();
        let owner = *self.structures.seats().get(index)?;
        let free = *self.structures.frees().get(index)?;
        let ruined = *self.structures.ruined_at().get(index)?;
        if free || SeatId::new(owner).is_some() || ruined == crate::tables::NOT_RUINED {
            return None;
        }
        let kind = StructureKind::from_id(*self.structures.kinds().get(index)?)?;
        let value = crate::economy::percent_of(
            self.structure_cost(kind),
            self.rules.combat().salvage_percent,
        );
        if self.structures.release(row) {
            self.refs.retired();
        }
        Some(value)
    }
}

/// Run one tick of a build drone (spec section 6's Build row): its job, or
/// idle at home. Called by [`crate::programs::BuildProgram`].
pub(crate) fn run_build_drone(world: &mut World, unit: u32) {
    let row = crate::math::index::row(unit);
    let Some(here) = world.units().positions().get(row).copied() else {
        return;
    };
    let Some(home) = world.units().homes().get(row).copied() else {
        return;
    };
    match build_job(world, row) {
        None => {
            clear_busy(world, row);
            crate::programs::idle_at_home(world, unit);
        }
        Some(BuildJob::Raise { structure, at }) => {
            clear_busy(world, row);
            raise(world, unit, here, structure, at);
        }
        Some(BuildJob::Voxel(job)) => {
            let seat = seat_of(world, home);
            work_voxel(world, unit, here, home, seat, job, Fund::Build);
        }
    }
}

/// Raise a structure going up: walk to it, then add a tick's hit points
/// (`structures.build_hp_per_second`), finishing it at full. The skeleton's
/// build program, unchanged.
fn raise(world: &mut World, unit: u32, here: [Fx; 3], structure: StructureId, site: [Fx; 3]) {
    if !at_work(world, here, site) {
        go_to_work(world, unit, here, site);
        return;
    }
    let Ok(at) = world.structures().row_of(structure) else {
        return;
    };
    let at = at.index();
    let (Some(hp), Some(kind)) = (
        world.structures().hit_points().get(at).copied(),
        world.structures().kinds().get(at).copied(),
    ) else {
        return;
    };
    // `structures.build_hp_per_second` divides the tick rate exactly -- a
    // table whose row does not is refused at load -- so there is no
    // accumulator and no rounding rule (`RulesTable::build_hp_per_tick`). A
    // wall has no structure row, and no row is one.
    let Some(full) = StructureKind::from_id(kind).and_then(|kind| world.structure_max_hp(kind))
    else {
        return;
    };
    let per_tick = world.rules().build_hp_per_tick();
    let grown = hp.raw().saturating_add(per_tick.raw()).min(full.raw());
    if let Some(slot) = world.structures_mut().hit_points_mut().get_mut(at) {
        *slot = Hp::new(grown);
    }
    if grown >= full.raw() {
        world.finish_structure(structure);
    }
}

/// Clear a drone's timed work: it is not standing at a voxel.
fn clear_busy(world: &mut World, row: usize) {
    if let Some(slot) = world.units_mut().busy_until_mut().get_mut(row)
        && *slot != NO_WORK
    {
        *slot = NO_WORK;
    }
}

/// Work one voxel: walk to it, spend `site.ticks_per_voxel` beside it, then,
/// when the fund covers the voxel's price, file the edit and draw the price.
/// A drone whose voxel the fund cannot cover waits beside it. The time spent is
/// the drone's and not the voxel's, since a drone keeps no job of its own: one
/// whose job moved to another voxel within its reach while it worked (its rank
/// shifted, the voxel was taken) finishes the voxel it has now, and one whose
/// new job is out of reach walks to it and starts again.
fn work_voxel(
    world: &mut World,
    unit: u32,
    here: [Fx; 3],
    home: BeaconId,
    seat: Option<SeatId>,
    job: VoxelJob,
    fund: Fund,
) {
    let row = crate::math::index::row(unit);
    let Some(point) = voxel_point(job.at) else {
        return;
    };
    if !at_voxel(world, here, job.at) {
        clear_busy(world, row);
        go_to_voxel(world, unit, here, job.at);
        return;
    }
    let tick = world.tick().raw();
    let held = world.units().busy_until().get(row).copied();
    // E7: rule: a row the table does not hold is doing no timed work
    let busy = held.unwrap_or(NO_WORK);
    if busy == NO_WORK {
        world.park_unit(unit);
        // A cable voxel takes the cable's own time (S4's slice 3).
        let ticks = if job.work == VoxelWork::Cable {
            world.rules().cable().ticks_per_voxel.get()
        } else {
            world.rules().site().ticks_per_voxel
        };
        let due = tick.saturating_add(ticks);
        if let Some(slot) = world.units_mut().busy_until_mut().get_mut(row) {
            *slot = due;
        }
        return;
    }
    if tick < busy {
        return;
    }
    // A fill never goes in under another seat's walker: it would lift a raider
    // standing in a breach onto the wall that closes it. The drone waits for
    // the voxel to clear; its own seat's walkers are set on the new ground ([`reseat_buried`]).
    if job.material.is_solid() && foreigner_in(world, job.at, seat) {
        return;
    }
    // Two beacons of one seat whose spheres overlap may set their drones on
    // one voxel in one tick: the second finds the first's edit queued, pays
    // nothing and goes on to its next job. A cable is one voxel a column, and
    // two holders may pick two voxels of one column where another seat's
    // cable lies at depth ([`cable_voxel_at`] reads each holder's own play),
    // so for a cable the second finds the seat's cable queued anywhere in the
    // column.
    let queued = world.edits.iter().any(|edit| match edit {
        VoxelEdit::Set { at, material, .. } => {
            *at == job.at
                || (job.work == VoxelWork::Cable
                    && *material == job.material
                    && same_column(*at, job.at))
        }
        _ => false,
    });
    if queued {
        world.site_drops.already_queued = world.site_drops.already_queued.saturating_add(1);
        clear_busy(world, row);
        return;
    }
    let price = if job.work == VoxelWork::Cable {
        world.rules().cable().cost_per_voxel
    } else {
        world.rules().wall_cost_per_voxel()
    };
    if !world.draw_fund(home, fund, price) {
        // Waiting on the Quartermaster: the voxel is done the tick its price
        // is paid (decision 43's "the drone waiting while it is unfilled").
        return;
    }
    let filed = world.file_voxel_edit(VoxelEdit::Set {
        at: job.at,
        material: job.material,
        by: seat,
    });
    // The queue's sizing makes a full queue unreachable in a legal world (S2's
    // plan, E5); the voxel's price goes back to the fund and the drone tries
    // again next tick, as a mining drone's dig does, each drop counted.
    if filed.is_err() {
        world.site_drops.queue_refused = world.site_drops.queue_refused.saturating_add(1);
        if !world.pay_site_fund(home, fund == Fund::Repair, price) {
            world.site_drops.refund_lost = world.site_drops.refund_lost.saturating_add(1);
        }
        return;
    }
    clear_busy(world, row);
    if job.work == VoxelWork::Cable {
        tell_cable_laid(world, home, seat, point, tick, busy);
    }
    if job.work == VoxelWork::Refill
        && world
            .generated_surface()
            .top(job.at[0], job.at[1])
            .is_some_and(|made| made == job.at[2])
    {
        let tick = world.tick();
        let mut emission = Emission::of(EventKind::GroundRefilled).at(Position::from_array(point));
        if let Some(seat) = seat {
            emission = emission.seat(seat);
        }
        world.emit(tick, emission);
    }
}

/// Tell a cable voxel laid (decisions-log item 274): the drone's seat, its
/// home, the voxel, and the ticks it waited at the voxel past its work's end
/// (`busy`) to `tick`, the tick it filed the edit. A drone that waited
/// nothing files on the tick its work ends. The work's own time is the
/// rules table's, so the line does not repeat it. A line it cannot tell (a
/// drone of no seat, a tick before its work's end) is not told, and counted
/// ([`SiteDrops::cable_laid_untold`]); a legal world holds neither, since a
/// cable job is always a seat's and a drone files no sooner than its work
/// ends.
fn tell_cable_laid(
    world: &mut World,
    home: BeaconId,
    seat: Option<SeatId>,
    point: [Fx; 3],
    tick: u32,
    busy: u32,
) {
    let (Some(seat), Some(waited)) = (seat, tick.checked_sub(busy)) else {
        world.site_drops.cable_laid_untold = world.site_drops.cable_laid_untold.saturating_add(1);
        return;
    };
    let mut emission = Emission::of(EventKind::CableLaid)
        .at(Position::from_array(point))
        .seat(seat)
        .value(i64::from(waited));
    if let Ok(asset) = AssetId::of_beacon(home) {
        emission = emission.subject(asset);
    }
    let now = world.tick();
    world.emit(now, emission);
}

/// Run one tick of a repair drone (spec section 9): deliver what it carries,
/// then its job, or idle at home. Called by [`crate::programs::RepairProgram`].
pub(crate) fn run_repair_drone(world: &mut World, unit: u32) {
    let row = crate::math::index::row(unit);
    let (Some(here), Some(home), Some(carried)) = (
        world.units().positions().get(row).copied(),
        world.units().homes().get(row).copied(),
        world.units().carrying().get(row).copied(),
    ) else {
        return;
    };
    if carried.raw() > 0 {
        clear_busy(world, row);
        crate::programs::deliver(world, unit, EventKind::SalvageDelivered);
        return;
    }
    match repair_job(world, row) {
        None => {
            clear_busy(world, row);
            crate::programs::idle_at_home(world, unit);
        }
        Some(RepairJob::Heal { patient, at }) => {
            heal(world, unit, here, home, patient, at);
        }
        Some(RepairJob::Restore(job)) => {
            if world.units().busy_until().get(row).copied() == Some(HEALING) {
                clear_busy(world, row);
            }
            let seat = seat_of(world, home);
            work_voxel(world, unit, here, home, seat, job, Fund::Repair);
        }
        Some(RepairJob::Wreck(at)) => {
            clear_busy(world, row);
            let Some(site) = world.wrecks().positions().get(at.index()).copied() else {
                return;
            };
            if !at_work(world, here, site) {
                go_to_work(world, unit, here, site);
                return;
            }
            let Some(value) = world.wrecks().salvages().get(at.index()).copied() else {
                return;
            };
            if let Some(slot) = world.wrecks_mut().salvages_mut().get_mut(at.index()) {
                *slot = Money::ZERO;
            }
            if let Some(slot) = world.units_mut().carrying_mut().get_mut(row) {
                *slot = value;
            }
        }
        Some(RepairJob::Ruin(at)) => {
            clear_busy(world, row);
            let Some(site) = world.structures().positions().get(at.index()).copied() else {
                return;
            };
            if !at_work(world, here, site) {
                go_to_work(world, unit, here, site);
                return;
            }
            if let Some(value) = world.lift_ruin(at)
                && let Some(slot) = world.units_mut().carrying_mut().get_mut(row)
            {
                *slot = value;
            }
        }
    }
}

/// Repair a patient by a tick's hit points, drawing the step's price
/// ([`repair_charge`]) from the beacon's repair fund; a step the fund cannot
/// cover waits. Reaching full announces `asset_repaired`.
fn heal(
    world: &mut World,
    unit: u32,
    here: [Fx; 3],
    home: BeaconId,
    patient: Patient,
    at: [Fx; 3],
) {
    let drone = crate::math::index::row(unit);
    if !at_work(world, here, at) {
        clear_busy(world, drone);
        go_to_work(world, unit, here, at);
        return;
    }
    let Some((hp, max, cost)) = patient_state(world, patient) else {
        clear_busy(world, drone);
        return;
    };
    world.park_unit(unit);
    // The mark that lets a structure's repair run on to full ([`HEALING`]):
    // set while the drone works a structure short of full, cleared otherwise.
    let mark = matches!(patient, Patient::Structure(_) | Patient::Beacon(_))
        && hp.saturating_add(per_tick_of(world)) < max;
    if let Some(slot) = world.units_mut().busy_until_mut().get_mut(drone) {
        *slot = if mark { HEALING } else { NO_WORK };
    }
    let per_tick = world.rules().site().repair_hp_per_tick.raw();
    let to = hp.saturating_add(per_tick).min(max);
    let charge = repair_charge(cost, hp, to, max);
    if !world.draw_fund(home, Fund::Repair, charge) {
        return;
    }
    let (slot, subject, seat) = match patient {
        Patient::Unit(row) => {
            let id = world
                .units()
                .ids()
                .get(row.index())
                .copied()
                .map(UnitId::new);
            let seat = world.units().seats().get(row.index()).copied();
            (
                world.units_mut().hit_points_mut().get_mut(row.index()),
                id.map(AssetId::of_unit),
                seat,
            )
        }
        Patient::Structure(row) => {
            let id = world
                .structures()
                .ids()
                .get(row.index())
                .copied()
                .map(StructureId::new);
            let seat = world.structures().seats().get(row.index()).copied();
            (
                world.structures_mut().hit_points_mut().get_mut(row.index()),
                id.map(AssetId::of_structure),
                seat,
            )
        }
        Patient::Beacon(row) => {
            let id = world
                .beacons()
                .ids()
                .get(row.index())
                .copied()
                .map(BeaconId::new);
            let seat = world.beacons().seats().get(row.index()).copied();
            (
                world.beacons_mut().hit_points_mut().get_mut(row.index()),
                id.map(AssetId::of_beacon),
                seat,
            )
        }
    };
    if let Some(slot) = slot {
        *slot = Hp::new(to);
    }
    if to >= max {
        let tick = world.tick();
        let mut emission = Emission::of(EventKind::AssetRepaired)
            .at(Position::from_array(at))
            .value(i64::from(max));
        if let Some(seat) = seat {
            emission = emission.seat(SeatId::new(seat));
        }
        if let Some(subject) = subject {
            emission = emission.subject_of(subject);
        }
        world.emit(tick, emission);
    }
}

impl From<WallRefused> for crate::interpreter::state::StepFailure {
    fn from(refused: WallRefused) -> Self {
        match refused {
            WallRefused::OffTheGround => crate::interpreter::state::StepFailure::WallOffTheGround,
            WallRefused::TooLow => crate::interpreter::state::StepFailure::WallTooLow,
            WallRefused::OutsideSphere => crate::interpreter::state::StepFailure::WallOutsideSphere,
        }
    }
}

/// The site block's tag in the state hash ([`World::encode`]): unlike the
/// shell block's ([`crate::tables::ShellTable::HASH_TAG`]), so the two
/// optional blocks at the end of the encoding never read alike.
pub const SITE_HASH_TAG: u8 = 2;

/// A repair drone's `busy_until` while it is repairing a structure that has
/// not reached full: the mark that lets the repair run on past the threshold
/// (decision 38's "once it falls below"). Hashed and carried as the column is;
/// no tick reaches it, since a match is far shorter than `u32::MAX - 1` ticks,
/// and it is cleared the moment the drone does anything else.
pub const HEALING: u32 = NO_WORK - 1;

/// The hit points one working repair drone restores a tick.
fn per_tick_of(world: &World) -> i32 {
    world.rules().site().repair_hp_per_tick.raw()
}

/// Whether a live unit of a seat other than `seat` stands in the voxel `at`.
fn foreigner_in(world: &World, at: [i32; 3], seat: Option<SeatId>) -> bool {
    let [x, y, z] = at;
    let units = world.units();
    units
        .positions()
        .iter()
        .zip(units.hit_points())
        .zip(units.seats())
        .any(|((point, hp), owner)| {
            let [px, py, pz] = *point;
            hp.is_alive()
                && Some(SeatId::new(*owner)) != seat
                && px.floor_voxels() == x
                && py.floor_voxels() == y
                && pz.floor_voxels() == z
        })
}

/// How much work a top-up pays for: five seconds of it, at the drones' rates.
///
/// PLACEHOLDER: a site top-up's horizon, five seconds of drone work — owner, at S3's demo (item 152 (1) 2), kept by `tune3` with no balance re-run under item 213's answer 22.
/// A beacon files one request a decision tick, so a short horizon would
/// spend most of its requests on top-ups and leave its fabricator and its
/// targets waiting; a long one moves more `$` onto the beacon ahead of the
/// work. Five seconds keeps a top-up to about one request in twenty.
const TOP_UP_TICKS: u32 = 5 * TICK_HZ;

impl World {
    /// Give the work `row`'s beacon was paid for in advance and has not done
    /// back to its seat's treasury, whole: what a mandate switch and a recycle
    /// do with it (S2's `site`). It is the seat's `$` still -- it counts in
    /// held value as paid work -- and the drones it was paid for no longer do
    /// that work. A beacon destroyed loses it, as a structure going up is lost.
    pub(crate) fn return_site_funds(&mut self, row: usize) {
        let Some(site) = self.beacons.sites().get(row).copied() else {
            return;
        };
        let Some(seat) = self.beacons.seats().get(row).copied().map(SeatId::new) else {
            return;
        };
        let paid = site.paid();
        if paid.raw() <= 0 {
            return;
        }
        if let Some(slot) = self.beacons.sites_mut().get_mut(row) {
            slot.repair_fund = Money::ZERO;
            slot.build_fund = Money::ZERO;
        }
        self.credit_treasury(seat, paid);
    }
}

/// A drone looking for voxel work: its class among its beacon's drones of its
/// kind ([`class_of`]) and where it stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Drone {
    rank: u32,
    count: u32,
    here: [Fx; 3],
}

impl Drone {
    /// Whether the drone can work the column `(x, y)`: it stands beside it, or
    /// it can walk to a stand beside it. A column no stand of which it can
    /// reach is passed over rather than held, so one unreachable column never
    /// stalls the rest of its class's work.
    fn reaches(self, world: &World, x: i32, y: i32) -> bool {
        beside(world, self.here, x, y) || stand_beside(world, self.here, x, y).is_some()
    }

    /// Whether the drone can raise a structure standing at `site`
    /// ([`raise`]): it is at work there already, or it can walk to the
    /// structure's column, or to a stand beside it ([`go_to_work`]).
    fn reaches_site(self, world: &World, site: [Fx; 3]) -> bool {
        let [x, y] = crate::targeting::column_of(site);
        at_work(world, self.here, site)
            || reachable(world, self.here, x, y)
            || stand_beside(world, self.here, x, y).is_some()
    }
}

/// The live build drones of `beacon`'s rows in the unit table, in its order:
/// where each stands.
fn build_drone_places(world: &World, beacon: BeaconId) -> impl Iterator<Item = [Fx; 3]> + '_ {
    let units = world.units();
    let kind = UnitKind::BuildDrone.id();
    units
        .kinds()
        .iter()
        .zip(units.homes())
        .zip(units.hit_points().iter().zip(units.positions()))
        .filter(move |((of, homed), (hp, _))| **of == kind && **homed == beacon && hp.is_alive())
        .map(|(_, (_, here))| *here)
}

/// How many live build drones `beacon` has, as [`rank_of`] counts them.
fn build_drone_count(world: &World, beacon: BeaconId) -> u32 {
    build_drone_places(world, beacon).fold(0_u32, |count, _| count.saturating_add(1))
}

/// The live build drones of `beacon`, `count` of them
/// ([`build_drone_count`]), in the unit table's order, each with its class
/// among them and where it stands: the drones [`build_job`] gives work to,
/// ranked as [`rank_of`] ranks them. One read of the unit table; allocates
/// nothing.
fn build_drones(world: &World, beacon: BeaconId, count: u32) -> impl Iterator<Item = Drone> + '_ {
    build_drone_places(world, beacon).scan(0_u32, move |rank, here| {
        let drone = Drone {
            rank: *rank,
            count,
            here,
        };
        *rank = rank.saturating_add(1);
        Some(drone)
    })
}

/// The `out_of_reach` wait of a Build target that has work left, `first`
/// being the first voxel of it as the work is judged with no class and no
/// reach: told at `told` when no build drone of `beacon` takes any of the
/// work, each drone asked by `takes`, which runs that drone's own search, by
/// its class and its reach ([`Drone::reaches`]). `None` while some drone
/// takes work, and while the beacon has no build drone: its fabricator
/// answers the work (decisions-log item 22), and no drone's reach can be
/// judged.
///
/// The drone `first`'s column falls to is asked first, whether it reaches
/// that column, which answers in the usual case at the cost of two reads of
/// the unit table and one reach; only a target that does wait is searched
/// drone by drone.
fn out_of_reach(
    world: &World,
    beacon: BeaconId,
    (first, told): ([i32; 3], Option<[Fx; 3]>),
    takes: impl Fn(Drone) -> bool,
) -> Option<SiteWait> {
    let [x, y, _] = first;
    let count = build_drone_count(world, beacon);
    if count == 0 {
        return None;
    }
    let class = class_of(x, y, count);
    let owner_reaches = build_drones(world, beacon, count)
        .find(|drone| drone.rank == class)
        .is_some_and(|drone| drone.reaches(world, x, y));
    if owner_reaches || build_drones(world, beacon, count).any(takes) {
        return None;
    }
    Some((crate::mandate::TargetBlocked::OutOfReach, told))
}

/// Why the wall target at `row` of `beacon` waits, and where (decisions-log
/// item 246: nothing waits silently): [`crate::mandate::TargetBlocked::OutOfReach`]
/// while its box has a voxel left to fill ([`wall_voxel`] with no class) and
/// no build drone of the beacon takes any, each column falling to a drone
/// that cannot get to it ([`out_of_reach`]), told at the first such voxel.
/// `Ok(None)` otherwise: while a drone has a voxel to fill, once the box
/// holds nothing more to fill, and while [`build_job`] passes the target
/// over (its anchor protected, or filled whole once under a beacon that does
/// not rebuild).
///
/// # Errors
///
/// [`crate::ids::StaleRef::TargetBeacon`] for a row or a beacon the tables no
/// longer hold, which the caller counts.
pub(crate) fn wall_blocked(
    world: &World,
    beacon: BeaconId,
    row: usize,
) -> Result<Option<SiteWait>, crate::ids::StaleRef> {
    let stale = crate::ids::StaleRef::TargetBeacon;
    let seat = seat_of(world, beacon).ok_or(stale)?;
    let site = settings_of(world, beacon).ok_or(stale)?;
    let targets = world.targets();
    let (Some(anchor), Some(columns), Some(top)) = (
        targets.anchors().get(row).copied(),
        targets.areas().get(row).copied(),
        targets.wall_tops().get(row).copied(),
    ) else {
        return Err(stale);
    };
    if top == NO_WALL
        || crate::mandate::protected(world, beacon, anchor)
        || wall_rebuild_barred(world, row, site.settings)
    {
        return Ok(None);
    }
    let Some(first) = wall_voxel(world, beacon, seat, columns, top, None) else {
        return Ok(None);
    };
    Ok(out_of_reach(
        world,
        beacon,
        (first.at, voxel_point(first.at)),
        |drone| wall_voxel(world, beacon, seat, columns, top, Some(drone)).is_some(),
    ))
}

/// Why the unbought structure target at `row` of `beacon`, which nothing else
/// holds waiting ([`crate::mandate::blocked_by`]), waits on its levelling:
/// [`crate::mandate::TargetBlocked::OutOfReach`] while a voxel of it is due
/// under the beacon's terraform ([`levelling_due`]) and the drone its column
/// falls to cannot get to it ([`out_of_reach`]), told at that voxel. The
/// Build mandate buys the target only once it is level, so until then it is
/// neither levelled nor bought. `None` otherwise, and while the beacon has no
/// build drone.
pub(crate) fn levelling_blocked(world: &World, beacon: BeaconId, row: usize) -> Option<SiteWait> {
    let terraform = settings_of(world, beacon)?.settings.terraform;
    let job = levelling_due(world, row, terraform)?;
    let [x, y, _] = job.at;
    out_of_reach(world, beacon, (job.at, voxel_point(job.at)), |drone| {
        class_of(x, y, drone.count) == drone.rank && drone.reaches(world, x, y)
    })
}

/// Why the bought structure target at `row` of `beacon`, linked to
/// `built`, waits while it goes up: [`crate::mandate::TargetBlocked::OutOfReach`]
/// while no build drone of the beacon can get to it or beside it
/// ([`Drone::reaches_site`]), told where it stands. Any of the beacon's
/// drones raises a structure ([`build_job`]), so the wait holds only while
/// none can. `None` while it is not going up, while [`build_job`] passes it
/// over (its anchor protected, or standing outside the beacon's sphere), and
/// while the beacon has no build drone.
pub(crate) fn raise_blocked(
    world: &World,
    beacon: BeaconId,
    row: usize,
    built: StructureId,
) -> Option<SiteWait> {
    let anchor = world.targets().anchors().get(row).copied()?;
    if crate::mandate::protected(world, beacon, anchor) {
        return None;
    }
    let index = world.structures().row_of(built).ok()?.index();
    let structures = world.structures();
    let going_up = structures.building().get(index).copied() == Some(true)
        && structures
            .hit_points()
            .get(index)
            .is_some_and(|hp| hp.is_alive());
    let at = structures.positions().get(index).copied()?;
    if !going_up || !crate::mandate::inside_sphere(world, beacon, at) {
        return None;
    }
    let count = build_drone_count(world, beacon);
    if count == 0 || build_drones(world, beacon, count).any(|drone| drone.reaches_site(world, at)) {
        return None;
    }
    Some((crate::mandate::TargetBlocked::OutOfReach, Some(at)))
}

/// Why a drone's finished voxel was not filed, or a structure was not
/// recycled, each counted (the no-silent-drop rule). Diagnostic; never
/// hashed, as [`crate::world::DamageDrops`] is not.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SiteDrops {
    /// The voxel queue refused the edit (full, which its sizing makes
    /// unreachable in a legal world, S2's plan, E5); its price went back to
    /// the fund and the drone tries again next tick.
    pub queue_refused: u64,
    /// The price could not go back to the fund either (a beacon the table no
    /// longer holds, or a fund past a `$` count): the `$` is gone, and counted.
    pub refund_lost: u64,
    /// Another drone's edit for the same voxel was already queued this tick
    /// (two beacons of one seat whose spheres overlap): nothing was charged.
    pub already_queued: u64,
    /// A live structure a recycle reached had no kind or no hit-point maximum
    /// to value it by, which a legal world never holds: it was left standing
    /// and nothing was refunded (decisions-log item 249).
    pub recycle_unvalued: u64,
    /// A cable voxel laid whose `cable_laid` line could not be told: its
    /// drone was no seat's, or filed before its work's end, which a legal
    /// world never holds (decisions-log item 274).
    pub cable_laid_untold: u64,
}

impl World {
    /// What S2's `site` dropped, by reason. Diagnostic; never hashed.
    #[must_use]
    pub const fn site_drops(&self) -> SiteDrops {
        self.site_drops
    }
}

impl World {
    /// The edits a footing refused, by kind ([`crate::footing`]; the owner's
    /// ruling of 2026-10-20). Diagnostic; never hashed.
    #[must_use]
    pub const fn footing_refusals(&self) -> crate::footing::FootingRefusals {
        self.footing_refusals
    }

    /// Whether a `set` edit on the column `(x, y)` is queued this tick: a dig,
    /// a fill or a wall voxel already paid for or credited at its filing. A
    /// purchase and a beacon placement wait a tick for such a column, so the
    /// footing they begin cannot refuse an edit that was paid for (the
    /// owner's footing ruling of 2026-10-20; no paid edit is ever refused).
    #[must_use]
    pub(crate) fn set_queued_on(&self, x: i32, y: i32) -> bool {
        self.set_queued_on_metered([x, y], &())
    }

    /// [`World::set_queued_on`], one unit to `meter` a queued edit it reads,
    /// up to the one on the column ([`crate::seams::Meter`]; decisions-log
    /// item 175): a placement a decision makes passes the decision's tally.
    #[must_use]
    pub(crate) fn set_queued_on_metered<M: crate::seams::Meter + ?Sized>(
        &self,
        [x, y]: [i32; 2],
        meter: &M,
    ) -> bool {
        let mut read: usize = 0;
        let queued = self.edits.iter().any(|edit| {
            read += 1;
            matches!(edit, VoxelEdit::Set { at: [ex, ey, _], .. } if *ex == x && *ey == y)
        });
        meter.rows(read);
        queued
    }

    /// The footings as the world stands now ([`crate::footing::Footings`]).
    #[must_use]
    pub fn footings(&self) -> crate::footing::Footings<'_> {
        crate::footing::Footings::of(&self.bore, &self.structures, &self.beacons)
    }
}

/// The levelling voxel the Build target at `row` still needs before it is
/// bought, under `terraform`, or `None` when its footprint is level or it is
/// levelled by nothing: a wall (its box is filled to the ground) and a
/// Generator (it stands on its vent as the vent lies).
pub(crate) fn levelling_due(world: &World, row: usize, terraform: Terraform) -> Option<VoxelJob> {
    if terraform == Terraform::None {
        return None;
    }
    let targets = world.targets();
    let blueprint = targets.blueprints().get(row).copied()?;
    if blueprint == StructureKind::Generator.id() || StructureKind::id_is_by_the_voxel(blueprint) {
        return None;
    }
    let anchor = targets.anchors().get(row).copied()?;
    let seat = targets
        .beacons()
        .get(row)
        .and_then(|beacon| seat_of(world, *beacon));
    levelling(world, seat, terraform, anchor)
}

impl World {
    /// Mark every wall target whose box now stands filled whole, once: every
    /// column of it solid from the ground under it up to the box's top, or one no wall can fill (a
    /// structure or a beacon stands on it, or the beacon protects it). From
    /// then on a voxel blown out of it is a destroyed part of the wall, which
    /// a build drone fills again only under the beacon's `rebuild_destroyed`
    /// (the owner's ruling of 2026-10-20), as any destroyed structure is.
    /// Run on a decision tick, before the Quartermaster gathers.
    pub(crate) fn mark_walls_done(&mut self) {
        let mut row: usize = 0;
        while row < self.targets.row_count() {
            let slot = row;
            row = row.saturating_add(1);
            let (Some(top), Some(done), Some(columns), Some(beacon)) = (
                self.targets.wall_tops().get(slot).copied(),
                self.targets.walls_done().get(slot).copied(),
                self.targets.areas().get(slot).copied(),
                self.targets.beacons().get(slot).copied(),
            ) else {
                continue;
            };
            if top == NO_WALL || done {
                continue;
            }
            let [lx, ly] = columns.min_column();
            let [hx, hy] = columns.max_column();
            let mut whole = true;
            'columns: for y in i32::from(ly)..=i32::from(hy) {
                for x in i32::from(lx)..=i32::from(hx) {
                    // Whole means every voxel from the ground under the wall
                    // up to the box's top is solid, not only the top one.
                    let filled = ground_under_walls(self, x, y).is_some_and(|ground| {
                        lowest_air(self, x, y, ground, i32::from(top)).is_none()
                    });
                    if filled {
                        continue;
                    }
                    // A column a building stands on is never filled. A column
                    // the wall passes over for the seat's own point target
                    // still to be bought is not one: it is unfilled until the
                    // structure stands there, so a wall is never counted whole
                    // with a gap that a later removal of the target would
                    // leave open for good (decisions-log item 247).
                    let unfillable = self.ground().building_on(x, y)
                        || voxel_point([x, y, 0])
                            .is_some_and(|point| crate::mandate::protected(self, beacon, point));
                    if !unfillable {
                        whole = false;
                        break 'columns;
                    }
                }
            }
            if whole {
                self.targets.mark_wall_done(slot);
            }
        }
    }
}

/// Whether the wall target at `row` is filled whole once and its beacon does
/// not rebuild what is destroyed: then a voxel blown out of it stays out (the
/// owner's ruling of 2026-10-20: walls follow the same two settings as every
/// other structure).
fn wall_rebuild_barred(world: &World, row: usize, settings: BuildSettings) -> bool {
    !settings.rebuild_destroyed && world.targets().walls_done().get(row).copied() == Some(true)
}

impl World {
    /// Link the Build target of `beacon` just written in `row`, at `at`, to a structure
    /// of the beacon's that stands there half built: the structure a mandate
    /// switch paused (the switch clears the old writ's targets, spec section
    /// 5), which resumes now that the beacon is Build again and a Build row
    /// names its target again (the owner's ruling of 2026-10-20). Nothing is
    /// bought for it a second time; its build drones raise it from where it
    /// stood. Only a structure of the row's own blueprint is adopted: another
    /// kind on the same anchor is left paused. Answers the structure linked,
    /// so a settings edit keeps it rather than recycling it.
    pub(crate) fn adopt_paused(
        &mut self,
        beacon: BeaconId,
        written: (usize, [Fx; 3]),
        blueprint: u8,
    ) -> Option<StructureId> {
        self.adopt_paused_metered(beacon, written, blueprint, &())
    }

    /// [`World::adopt_paused`], reporting the rows its search and its link
    /// read to `meter` (dunit part 2): a commit a decision makes passes its
    /// seat's tally.
    pub(crate) fn adopt_paused_metered(
        &mut self,
        beacon: BeaconId,
        (row, at): (usize, [Fx; 3]),
        blueprint: u8,
        meter: &dyn crate::seams::Meter,
    ) -> Option<StructureId> {
        let id = self.paused_at(beacon, at, blueprint, meter)?;
        self.set_built_at(row, id);
        // The newest sealed order is the facing (decisions-log item 239
        // (12) (h)): a paused Sentry a turn re-faced while no target held it
        // (item 250) takes the facing of the target that adopts it, so the
        // two never disagree.
        self.face_as_its_target(self.seat_of_beacon(beacon), row, id);
        Some(id)
    }

    /// The half-built structure [`World::adopt_paused`] links, found without
    /// linking it: one unit to `meter` a structure row it reads, up to that
    /// structure, and one a target row whose link it compares
    /// ([`crate::seams::Meter`]; decisions-log item 175). A commit a decision
    /// makes passes the decision's tally, and then links what it found.
    pub(crate) fn paused_at<M: crate::seams::Meter + ?Sized>(
        &self,
        beacon: BeaconId,
        at: [Fx; 3],
        blueprint: u8,
        meter: &M,
    ) -> Option<StructureId> {
        let column = crate::targeting::column_of(at);
        let linked = |world: &World, id: StructureId| {
            let built = world.targets().built();
            let at = built.iter().position(|held| *held == id);
            meter.rows(at.map_or(built.len(), |at| at + 1));
            at.is_some()
        };
        let rows = self
            .structures
            .ids()
            .iter()
            .zip(self.structures.homes())
            .zip(
                self.structures
                    .building()
                    .iter()
                    .zip(self.structures.hit_points()),
            )
            .zip(self.structures.positions())
            .zip(self.structures.kinds());
        let mut found = None;
        let mut read: usize = 0;
        for ((((id, home), (building, hp)), place), kind) in rows {
            read += 1;
            if *home == beacon
                && *kind == blueprint
                && *building
                && hp.is_alive()
                && crate::targeting::column_of(*place) == column
            {
                found = Some(StructureId::new(*id));
                break;
            }
        }
        meter.rows(read);
        found.filter(|id| !linked(self, *id))
    }
}

#[cfg(test)]
mod tests {
    use super::{BuildSettings, Terraform};
    use crate::encoding::Enc;
    use crate::math::fixed::Fx;
    use crate::math::quantity::Money;
    use crate::rules::RulesTable;
    use crate::runner::MatchSettings;
    use crate::tables::{SeatId, StructureKind, UnitKind};
    use crate::voxels::VoxelEdit;
    use crate::world::{Phase, World, WorldConfig};

    fn world() -> World {
        let rules = RulesTable::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("rules")
                .join("rules.v1.json"),
        )
        .unwrap_or_else(|error| panic!("the committed rules table loads: {error}"));
        World::new(&WorldConfig {
            match_seed: crate::DETERMINISM_MATCH_SEED,
            seats: 2,
            rules,
            match_settings: MatchSettings::default(),
        })
        .unwrap_or_else(|error| panic!("the committed table describes a world: {error}"))
    }

    /// Decisions-log item 251: `own_structure_on_column` answers the seat's
    /// own live structure with its home, its kind and the voxel it stands in;
    /// another seat's is not answered, nor a neighbouring column, nor a ruin,
    /// which is nobody's, so a click on a ruin tells its former owner nothing.
    #[test]
    fn own_structure_on_column_answers_only_a_live_structure_of_the_seats() {
        let mut world = world();
        let (mine, theirs) = (SeatId::new(0), SeatId::new(1));
        let core =
            crate::power::core_of(&world, mine).unwrap_or_else(|| panic!("seat 0 has a core"));
        let row = world
            .beacons()
            .row_of(core)
            .unwrap_or_else(|_| panic!("the core has a row"))
            .index();
        let [x, y] = crate::targeting::column_of(
            world
                .beacons()
                .positions()
                .get(row)
                .copied()
                .unwrap_or_else(|| panic!("the core has a position")),
        );
        let at = world.standing_point([x + 6, y + 3, 0]);
        assert!(
            world
                .raise_structure(mine, core, StructureKind::Sentry, at)
                .is_some()
        );
        let [sx, sy] = crate::targeting::column_of(at);
        let found = super::own_structure_on_column(&world, mine, sx, sy)
            .unwrap_or_else(|| panic!("the Sentry is answered"));
        assert_eq!(
            (found.home, found.kind, found.at),
            (core, StructureKind::Sentry, at.map(Fx::floor_voxels))
        );
        assert!(
            super::own_structure_on_column(&world, theirs, sx, sy).is_none(),
            "another seat's"
        );
        assert!(
            super::own_structure_on_column(&world, mine, sx + 1, sy).is_none(),
            "a neighbouring column"
        );
        world.ruin_structures(Some(core), None);
        assert!(
            world.structures().ids().len() == 1,
            "the ruin still holds its row"
        );
        assert!(
            super::own_structure_on_column(&world, mine, sx, sy).is_none(),
            "a ruin"
        );
    }

    /// One cable voxel a column a tick (decisions-log item 287 (6)'s pricing
    /// rests on it): where another seat's cable lies at depth, two of a seat's
    /// Build Stakes laying one run may pick two different voxels of one column
    /// (`cable_voxel_at` reads each holder's own play), and the second drone
    /// that tick finds the first's cable queued in the column, pays nothing
    /// and files nothing.
    #[test]
    fn a_second_cable_voxel_in_one_column_in_one_tick_is_neither_paid_nor_filed() {
        let mut world = world();
        let seat = SeatId::new(0);
        let core =
            crate::power::core_of(&world, seat).unwrap_or_else(|| panic!("seat 0 has a core"));
        let row = world
            .beacons()
            .row_of(core)
            .unwrap_or_else(|_| panic!("the core has a row"))
            .index();
        let [x, y] = crate::targeting::column_of(
            world
                .beacons()
                .positions()
                .get(row)
                .copied()
                .unwrap_or_else(|| panic!("the core has a position")),
        );
        let column = [x + 3, y];
        let top = world
            .voxels()
            .top_solid_z(column[0], column[1])
            .unwrap_or_else(|| panic!("ground"));
        let depth = top - world.rules().cable().depth_voxels;
        let cable =
            crate::voxels::Material::cable(seat).unwrap_or_else(|| panic!("seat 0 lays cable"));
        let fund = Money::new(1_000);
        if let Some(site) = world.beacons.sites_mut().get_mut(row) {
            site.build_fund = fund;
        }
        // The first holder's drone laid the deeper voxel this tick.
        world
            .file_voxel_edit(VoxelEdit::Set {
                at: [column[0], column[1], depth - 1],
                material: cable,
                by: Some(seat),
            })
            .unwrap_or_else(|_| panic!("filed"));
        let here = world.standing_point([column[0], column[1] + 1, 0]);
        let unit = world
            .field_unit(seat, core, UnitKind::BuildDrone, here)
            .unwrap_or_else(|| panic!("room for a drone"));
        let unit_row = world
            .units()
            .row_of(unit)
            .unwrap_or_else(|_| panic!("the drone has a row"))
            .index();
        let tick = world.tick().raw();
        if let Some(slot) = world.units_mut().busy_until_mut().get_mut(unit_row) {
            *slot = tick;
        }
        // The second holder's drone, at the run's own depth in that column.
        super::work_voxel(
            &mut world,
            u32::try_from(unit_row).unwrap_or_else(|_| panic!("a row")),
            here,
            core,
            Some(seat),
            super::VoxelJob {
                at: [column[0], column[1], depth],
                material: cable,
                work: super::VoxelWork::Cable,
            },
            super::Fund::Build,
        );
        assert_eq!(
            world.edits.len(),
            1,
            "no second cable voxel is filed in the column"
        );
        assert_eq!(
            world.beacons().sites().get(row).map(|site| site.build_fund),
            Some(fund),
            "and none is paid for"
        );
        assert_eq!(world.site_drops.already_queued, 1, "the drop is counted");
    }

    /// A fallen core's bore holds its column only up to the generated
    /// surface, so a footprint's levelling offers the fill over it, the edit
    /// the voxel phase takes (decisions-log item 246); a wall's fill, which
    /// asks for no footing on the column at any height, does not.
    #[test]
    fn levelling_fills_over_a_fallen_cores_bore() {
        let mut world = world();
        let seat = SeatId::new(0);
        let core =
            crate::power::core_of(&world, seat).unwrap_or_else(|| panic!("seat 0 has a core"));
        let row = world
            .beacons()
            .row_of(core)
            .unwrap_or_else(|_| panic!("the core has a row"));
        let [x, y, _] = world
            .beacons()
            .positions()
            .get(row.index())
            .copied()
            .unwrap_or_else(|| panic!("the core stands somewhere"))
            .map(Fx::floor_voxels);
        let ground = world
            .voxels()
            .top_solid_z(x, y)
            .unwrap_or_else(|| panic!("ground"));
        assert!(world.recycle_beacon(seat, core));
        assert!(!world.ground().building_on(x, y), "the core is down");
        let over = [x, y, ground.saturating_add(1)];
        let anchor = [x, y, ground.saturating_add(3)]
            .map(|axis| Fx::from_voxels(i16::try_from(axis).unwrap_or_else(|_| panic!("axis"))));
        let job = super::levelling(&world, None, Terraform::Fill, anchor)
            .unwrap_or_else(|| panic!("a fill is offered over the bore"));
        assert_eq!(job.at, over);
        assert!(!world.footings().contains(over), "the voxel phase takes it");
        assert!(!super::fillable(&world, over), "a wall's fill does not");
    }

    /// Every levelling edit carries the seat of the beacon whose drone made
    /// it, as every other edit does, so a dig that detaches a region is
    /// credited as any other edit is (decision 37).
    #[test]
    fn a_levelling_edit_carries_its_seat() {
        let mut world = world();
        let seat = SeatId::new(0);
        let core =
            crate::power::core_of(&world, seat).unwrap_or_else(|| panic!("seat 0 has a core"));
        world.set_treasury(seat, Money::new(100_000));
        world.set_build_settings_directly(
            core,
            BuildSettings {
                repair_threshold_pct: 0,
                rebuild_destroyed: false,
                terraform: Terraform::Both,
            },
        );
        let row = world
            .beacons()
            .row_of(core)
            .unwrap_or_else(|_| panic!("the core has a row"));
        let [cx, cy, _] = world
            .beacons()
            .positions()
            .get(row.index())
            .copied()
            .unwrap_or_else(|| panic!("the core stands somewhere"))
            .map(Fx::floor_voxels);
        let (x, y) = (cx.saturating_add(5), cy.saturating_add(3));
        let ground = world
            .voxels()
            .top_solid_z(x, y)
            .unwrap_or_else(|| panic!("ground"));
        let anchor = [x, y, ground.saturating_add(3)]
            .map(|axis| Fx::from_voxels(i16::try_from(axis).unwrap_or_else(|_| panic!("axis"))));
        assert!(
            world
                .add_target(core, StructureKind::Autocannon.id(), anchor)
                .is_ok()
        );
        let stand = world.standing_point([cx.saturating_add(1), cy.saturating_add(1), 0]);
        assert!(
            world
                .field_unit(seat, core, UnitKind::BuildDrone, stand)
                .is_some()
        );
        let mut runner = crate::runner::Runner::new(world)
            .unwrap_or_else(|error| panic!("a world from `World::new`: {error}"));
        assert_eq!(runner.begin_push(), Ok(true));
        let mut found: Vec<Option<SeatId>> = Vec::new();
        for _ in 0..2_000 {
            let world = runner.world_mut();
            assert!(world.begin_tick().is_ok());
            assert!(world.run_phase(Phase::Broadphase).is_ok());
            assert!(world.run_phase(Phase::Programs).is_ok());
            found.extend(world.edits.iter().map(VoxelEdit::by));
            let mut next = world.next_phase();
            while let Some(phase) = next {
                if phase == Phase::Hash {
                    break;
                }
                assert!(world.run_phase(phase).is_ok());
                next = world.next_phase();
            }
            let mut enc = Enc::with_capacity(64 * 1024);
            assert!(world.end_tick(&mut enc).is_ok());
            if found.len() >= 2 {
                break;
            }
        }
        assert_eq!(
            found,
            vec![Some(seat), Some(seat)],
            "both levelling voxels are seat 0's"
        );
    }

    /// A settings edit that writes a half-built structure's fixed-voxel row
    /// again by a feature carries nothing by anchor or by feature, so the
    /// new row adopts the structure; the old row, dropped, must not then
    /// recycle what the new one just linked (the second reviews of #133, D3).
    #[test]
    fn an_adopted_structure_is_kept_when_its_old_row_is_dropped() {
        let mut world = world();
        let seat = SeatId::new(0);
        let core =
            crate::power::core_of(&world, seat).unwrap_or_else(|| panic!("seat 0 has a core"));
        world.set_treasury(seat, Money::new(100_000));
        let row = world
            .beacons()
            .row_of(core)
            .unwrap_or_else(|_| panic!("the core has a row"));
        let [cx, cy, _] = world
            .beacons()
            .positions()
            .get(row.index())
            .copied()
            .unwrap_or_else(|| panic!("the core stands somewhere"))
            .map(Fx::floor_voxels);
        let anchor = world.standing_point([cx.saturating_add(5), cy.saturating_add(3), 0]);
        assert!(
            world
                .add_target(core, StructureKind::Autocannon.id(), anchor)
                .is_ok()
        );
        let target = (0..world.targets().row_count())
            .find(|row| world.targets().anchors().get(*row) == Some(&anchor))
            .unwrap_or_else(|| panic!("the row"));
        let target = u32::try_from(target).unwrap_or_else(|_| panic!("a row"));
        assert!(world.queue_target(seat, core, target), "bought, going up");
        let built = world
            .targets()
            .built()
            .iter()
            .copied()
            .find(|id| id.is_some())
            .unwrap_or_else(|| panic!("its structure"));
        let entry = crate::world::BuildEntry {
            blueprint: StructureKind::Autocannon.id(),
            anchor,
            feature: 0,
            desc: crate::targeting::DESCRIPTION_NAME,
            build: crate::tables::BuildOrder::NONE,
            wall: None,
            cable: None,
        };
        assert!(
            world
                .replace_build_targets(core, core::iter::once(entry), &())
                .is_ok()
        );
        assert!(
            world.targets().built().contains(&built),
            "the new row links it"
        );
        let alive = world
            .structures()
            .row_of(built)
            .ok()
            .and_then(|row| world.structures().hit_points().get(row.index()).copied())
            .is_some_and(crate::math::quantity::Hp::is_alive);
        assert!(alive, "and it was not recycled");
    }

    /// Dunit part 2: a placement's queued-edit test and a commit's search for
    /// a paused structure charge one unit a row they read, counted here.
    #[test]
    fn the_write_path_scans_charge_what_they_read() {
        let mut world = world();
        let tally = |run: &dyn Fn(&crate::seams::UnitTally)| {
            let tally = crate::seams::UnitTally::new();
            run(&tally);
            tally
                .read()
                .unwrap_or_else(|error| panic!("a measured count: {error}"))
        };
        for x in [10, 11, 12] {
            assert!(
                world
                    .request_voxel_edit(VoxelEdit::Set {
                        at: [x, 10, 3],
                        material: crate::voxels::Material::STONE,
                        by: None,
                    })
                    .is_ok()
            );
        }
        let queued = world.edits.len();
        assert!(queued >= 3, "the three edits are queued");
        assert_eq!(
            tally(&|meter| assert!(world.set_queued_on_metered([11, 10], meter))),
            u64::try_from(queued - 1).unwrap_or(0),
            "the edits up to the second's column"
        );
        assert_eq!(
            tally(&|meter| assert!(!world.set_queued_on_metered([40, 40], meter))),
            u64::try_from(queued).unwrap_or(0),
            "every edit"
        );
        // No paused structure: every structure row is read.
        let beacon =
            crate::tables::BeaconId::new(world.beacons().ids().first().copied().unwrap_or(0));
        let at = world
            .beacons()
            .positions()
            .first()
            .copied()
            .unwrap_or([Fx::ZERO; 3]);
        // A finished structure stands away from the beacon, so the search
        // reads a row that is not paused: a zero term is not tested.
        let [x, y] = crate::targeting::column_of(at);
        let far = world.standing_point([x + 30, y, 0]);
        assert!(
            world
                .raise_structure(
                    crate::tables::SeatId::new(0),
                    beacon,
                    StructureKind::Generator,
                    far
                )
                .is_some()
        );
        assert_eq!(world.structures().ids().len(), 1);
        assert_eq!(
            tally(&|meter| {
                assert!(
                    world
                        .paused_at(beacon, at, StructureKind::Autocannon.id(), meter)
                        .is_none()
                );
            }),
            u64::try_from(world.structures().ids().len()).unwrap_or(0)
        );
    }
}
