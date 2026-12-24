// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's sensing warnings (M7's `sense2a`; `docs/design/sensing.md`,
//! sections 2 and 4.1): what the seat's own guns may not see, and whom they
//! may not know of.
//!
//! * `W0722`: one of the seat's mortars is left with a card that fires on a
//!   marked place, which it need not see, and a raid of the seat's gathers or
//!   strikes inside its reach and its blast. A gun knows of a friend it does
//!   not see only by kin on the network, the seat's commander apart
//!   (decisions-log item 368 (3)), so until the seat holds that licence the
//!   mortar's shells may land on its own raid.
//! * `W0723`: a wall whose top stands at or above the eye of one of the
//!   seat's guns, within that gun's sight, so what is behind the wall may be
//!   hidden from it.
//!
//! The third of the lane's warnings, `W0721`, is about an Attack target and is
//! the semantics stage's, beside the freshness checks it stands in for.
//!
//! # What is read
//!
//! The file, the frozen snapshot's own rows of the seat and the seat's own
//! sightings; never an enemy's row. Where a standing order names an enemy
//! beacon, its place is the seat's own look of it, never where the snapshot
//! says it stands. The guns are the ones the arc pass has read
//! ([`crate::arc`]): every gun of the seat's that stands and that no row of
//! the route recycles, and every one a Build target of the file raises, one
//! raised in place of a recycled gun among them. A column is read for one gun,
//! the first the file raises there.
//!
//! They warn and never predict (AGENTS.md section 3, rule 2): no line of sight
//! is walked, no ground is read, and neither says a shell will fall or a unit
//! will be missed. The words say "may".
//!
//! # A mortar's friends
//!
//! The rote read is the one the route leaves the mortar with: the last one a
//! row of the route installs at its Stake, else the one it runs now, at the
//! highest grade its Stake may hold, and one that a rule's response or a row
//! at a Stake the file does not name may install. A stripped mortar no row
//! mends runs its basic rote, which holds no card for marks. A mortar raised
//! at a Stake this file places, or at one the file does not name, runs a rote
//! the Ledger does not know, so nothing is said of it; and a rote whose cards
//! the build cannot read shows no such card.
//!
//! A raid's places are its target, where the file or the seat's own look names
//! one, and its staging point: those this file writes, and those of the Attack
//! orders that stand, since a raid may go before the commander reaches its
//! Stake. A target the sim chooses at launch names no place. One warning a
//! mortar, naming the first place and how many more there are.
//!
//! # A blinded gun
//!
//! A line of sight is hidden where a column between its two ends stands above
//! it, and the columns at its ends hide nothing (`sensing.md`, section 2). A
//! gun's eye stands `eye_height_voxels` above the ground it stands on, so a
//! wall that rises to that height or past it hides whatever lies lower behind
//! it. The lowest wall the game builds, on the gun's own ground, stands below
//! every gun's eye, and is not warned on.
//!
//! The pairs read are each wall this file writes with every gun, standing or
//! raised by it, and each gun it raises with the walls the seat's Build orders
//! already hold. Two that both stand are no order of this round's. A wall is
//! read at the top its `wall_box` writes, whatever ground lies under it; and a
//! gun raised `on` a feature at the height the seat believes the feature
//! stands at ([`Scope::feature_height`]), which the world's may differ from. A
//! feature the snapshot holds no height for is not read.
//!
//! A wall is within a gun's sight when its nearest column, the gun's own
//! apart, is within the radius the gun looks to: its kind's
//! `vision_radius_voxels`, and for a core's gun its reach. One warning a wall
//! and one a raised gun, each naming the first other end and how many more
//! there are.
//!
//! The Fix lowers a wall the file writes until its top stands below the lowest
//! eye it was warned for, so it clears every gun of that warning. It is
//! offered only where the lowered box is still one the Ledger takes: tall
//! enough (`E0512`), and holding its own anchor (`E0417`). A gun raised behind
//! a wall that is already ordered has none: where to put it instead is the
//! player's.
//!
//! # Cost
//!
//! Inside the size budget the walls, the raised guns and the raids' places the
//! file writes are each at most the budget's, and the rest are rows of the
//! seat's own; each warning reads one list for each row of another, and
//! nothing deeper.

use std::collections::BTreeSet;

use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
use pharmakos_proto::gp::v1::{
    BuildTarget, Licence, MandateSettings, Playbook, Voxel, attack_target, beacon_ref, location,
    mandate_settings,
};
use pharmakos_sim::attack::Aim;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{BeaconId, NO_WALL, StructureKind};

use crate::arc::{Column, Gun, in_the_map};
use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag, number, patch_add};
use crate::scope::{Ownership, Scope};
use crate::strings;
use crate::walk::{self, Carrier, Holder, Visit};

/// One of the seat's guns as the arc pass read it: one that stands and is not
/// recycled by the route, or one the file raises.
pub(crate) struct ReadGun {
    pub(crate) gun: Gun,
    pub(crate) column: Column,
    /// Where it stands, with its ground's height: `None` for one raised `on`
    /// a feature the snapshot holds no height for.
    pub(crate) at: Option<Voxel>,
    /// The JSON Pointer of the Build target that raises it, or `None` for one
    /// that stands.
    pub(crate) raised: Option<String>,
    /// Whether the route may leave it a card that fires on a marked place.
    pub(crate) fires_on_marks: bool,
}

/// Run the pass (the module doc) over the guns the arc pass has read, by
/// column.
pub(crate) fn run(
    playbook: &Playbook,
    scope: &Scope,
    snapshot: &Result<Snapshot, SnapshotError>,
    limits: &Limits,
    guns: &[ReadGun],
    out: &mut Builder,
) {
    if guns.is_empty() {
        return;
    }
    let mut orders = Orders {
        scope,
        limits,
        walls: Vec::new(),
        raids: Raids::default(),
    };
    walk::walk(playbook, &mut orders);
    let Orders {
        walls, mut raids, ..
    } = orders;
    // A snapshot that does not decode holds no order this pass can read
    // (`W0707` says so, at the estimate stage).
    let ordered = match snapshot {
        Ok(snapshot) => {
            standing_raids(snapshot, scope, limits, &mut raids);
            standing_walls(snapshot, scope)
        }
        Err(_) => Vec::new(),
    };
    mortars_friends(scope, limits, guns, &raids.places, out);
    for wall in &walls {
        wall.blinds(guns, limits, out);
    }
    for gun in guns {
        blinded_by_orders(gun, &ordered, limits, out);
    }
}

/// A place one of the seat's raids goes to or gathers at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RaidPlace {
    /// Its target.
    Target(Voxel),
    /// Its staging point.
    Staging(Voxel),
}

impl RaidPlace {
    const fn at(self) -> Voxel {
        match self {
            RaidPlace::Target(at) | RaidPlace::Staging(at) => at,
        }
    }
}

/// The places of the seat's raids, each column once, in the order read.
#[derive(Default)]
struct Raids {
    places: Vec<RaidPlace>,
    columns: BTreeSet<Column>,
}

impl Raids {
    /// Add a place, unless it is off the map (`E0402`'s) or its column is
    /// already held.
    fn add(&mut self, place: RaidPlace, limits: &Limits) {
        let at = place.at();
        if in_the_map(&at, limits) && self.columns.insert((at.x, at.y)) {
            self.places.push(place);
        }
    }
}

/// `W0722`, one a mortar.
fn mortars_friends(
    scope: &Scope,
    limits: &Limits,
    guns: &[ReadGun],
    places: &[RaidPlace],
    out: &mut Builder,
) {
    if scope.holds(Licence::KinNetwork) {
        return;
    }
    let shape = Gun::Mortar.shape(limits);
    for mortar in guns
        .iter()
        .filter(|gun| gun.gun == Gun::Mortar && gun.fires_on_marks)
    {
        let mut inside = places.iter().filter(|place| {
            let at = place.at();
            // A mortar has no arc, so it faces no way.
            shape.covers(mortar.column, 0, (at.x, at.y))
        });
        let Some(first) = inside.next() else {
            continue;
        };
        // A gun that stands has no row in the file, so its warning is the
        // whole file's.
        let at = match &mortar.raised {
            Some(target) => target.clone(),
            None => pointer::ROOT.to_owned(),
        };
        let mut diag = Diag::new("W0722", at)
            .arg("mortar", named(mortar))
            .arg("places", strings::raid_places(*first, inside.count()));
        if let Some(at) = mortar.at {
            diag = diag.map_ref(at);
        }
        out.emit(diag.map_ref(first.at()));
    }
}

/// A gun, as a warning on its own row names it.
fn named(gun: &ReadGun) -> pharmakos_proto::json::grammar::Said {
    match gun.raised {
        Some(_) => strings::gun_this_target_raises(gun.gun),
        None => strings::gun_that_stands(gun.gun, gun.column, gun.at),
    }
}

/// A gun's eye, on the scale of its ground's own height: the height a wall's
/// top must stay below. Every height here is one of the map's or of the rules
/// table's, so the sum is far inside an `i64`.
fn eye(gun: Gun, at: Voxel, limits: &Limits) -> i64 {
    i64::from(at.z).saturating_add(i64::from(gun.eye(limits)))
}

/// A wall whose highest voxel is `highest`, as the height of its top: the
/// ground a gun stands on is given as the voxel above it, and so is this.
fn top(highest: i32) -> i64 {
    i64::from(highest).saturating_add(1)
}

/// The columns a wall takes, both corners in.
#[derive(Clone, Copy)]
struct Footprint {
    min: Column,
    max: Column,
}

impl Footprint {
    /// Whether any column of it but the gun's own is within the gun's sight.
    fn in_sight(self, gun: Gun, from: Column, limits: &Limits) -> bool {
        let off = |at: i32, low: i32, high: i32| {
            let (at, low, high) = (i64::from(at), i64::from(low), i64::from(high));
            low.saturating_sub(at).max(at.saturating_sub(high)).max(0)
        };
        let (dx, dy) = (
            off(from.0, self.min.0, self.max.0),
            off(from.1, self.min.1, self.max.1),
        );
        // The gun's own column is an end of every line it looks along, and an
        // end hides nothing: a wall over it is read from the column beside.
        let nearest = match (dx, dy) {
            (0, 0) if self.min == self.max => return false,
            (0, 0) => 1,
            _ => dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)),
        };
        let sight = i64::from(gun.sight(limits));
        nearest <= sight.saturating_mul(sight)
    }
}

/// A wall the file writes.
struct Wall {
    /// The JSON Pointer of its `wall_box`.
    at: String,
    low: Voxel,
    high: Voxel,
    /// Where its target is anchored, when that is a voxel.
    anchor: Option<Voxel>,
}

impl Wall {
    /// `W0723` on this wall, for the guns it may blind.
    fn blinds(&self, guns: &[ReadGun], limits: &Limits, out: &mut Builder) {
        let footprint = Footprint {
            min: (self.low.x, self.low.y),
            max: (self.high.x, self.high.y),
        };
        let mut first: Option<(&ReadGun, Voxel)> = None;
        let mut more: usize = 0;
        let mut lowest = i64::MAX;
        for gun in guns {
            let Some(at) = gun.at else {
                continue;
            };
            let eye = eye(gun.gun, at, limits);
            if top(self.high.z) < eye || !footprint.in_sight(gun.gun, gun.column, limits) {
                continue;
            }
            lowest = lowest.min(eye);
            if first.is_none() {
                first = Some((gun, at));
            } else {
                more = more.saturating_add(1);
            }
        }
        let Some((gun, at)) = first else {
            return;
        };
        let whose = match gun.raised {
            Some(_) => strings::gun_this_playbook_raises(gun.gun, at),
            None => strings::gun_that_stands(gun.gun, gun.column, gun.at),
        };
        let mut diag = Diag::new("W0723", self.at.clone())
            .arg("wall", strings::wall_this_target_builds(self.high.z))
            .arg("gun", whose)
            .arg("more", strings::more_guns(more))
            .map_ref(self.high)
            .map_ref(at);
        if let Some(height) = self.lowered(lowest, limits) {
            diag = diag.fix(
                "Lower the wall below the gun's eye",
                patch_add(
                    &pointer::child(&pointer::child(&self.at, "max"), "z"),
                    &number(height),
                ),
                Applicability::MaybeIncorrect,
            );
        }
        out.emit(diag);
    }

    /// The highest voxel this wall may keep to stand below `eye`, where the
    /// box is then still one the Ledger takes: as tall as `E0512` asks, and
    /// holding its anchor (`E0417`).
    fn lowered(&self, eye: i64, limits: &Limits) -> Option<i32> {
        // One voxel for the top's own height, and one to stand below.
        let height = i32::try_from(eye.checked_sub(2)?).ok()?;
        let least = self.low.z.checked_add(limits.wall_min_height_voxels())?;
        let anchored = self.anchor.is_some_and(|anchor| anchor.z <= height);
        (height >= least && anchored).then_some(height)
    }
}

/// A wall the seat's Build orders hold in the frozen snapshot.
struct Ordered {
    footprint: Footprint,
    /// Its highest voxel.
    highest: i32,
}

/// `W0723` on a gun the file raises, for the walls already ordered.
fn blinded_by_orders(gun: &ReadGun, walls: &[Ordered], limits: &Limits, out: &mut Builder) {
    let (Some(path), Some(at)) = (gun.raised.as_ref(), gun.at) else {
        return;
    };
    let eye = eye(gun.gun, at, limits);
    let mut blinding = walls.iter().filter(|wall| {
        top(wall.highest) >= eye && wall.footprint.in_sight(gun.gun, gun.column, limits)
    });
    let Some(first) = blinding.next() else {
        return;
    };
    let corner = Voxel {
        x: first.footprint.min.0,
        y: first.footprint.min.1,
        z: first.highest,
    };
    out.emit(
        Diag::new("W0723", path.clone())
            .arg("wall", strings::wall_already_ordered(corner))
            .arg("gun", strings::gun_this_target_raises(gun.gun))
            .arg("more", strings::more_walls(blinding.count()))
            .map_ref(corner)
            .map_ref(at),
    );
}

/// The walls the seat's own standing Stakes hold as Build targets.
fn standing_walls(snapshot: &Snapshot, scope: &Scope) -> Vec<Ordered> {
    let seat = scope.seat().raw();
    snapshot
        .target_wall_top
        .iter()
        .enumerate()
        .filter(|(_, top)| **top != NO_WALL)
        .filter_map(|(row, top)| {
            let stake = snapshot.target_beacon.get(row).copied()?;
            if !crate::recycle::seats_beacon(snapshot, seat, stake) {
                return None;
            }
            let start = row.checked_mul(4)?;
            let edge = |offset: usize| {
                snapshot
                    .target_area
                    .get(start.checked_add(offset)?)
                    .copied()
                    .map(i32::from)
            };
            Some(Ordered {
                footprint: Footprint {
                    min: (edge(0)?, edge(1)?),
                    max: (edge(2)?, edge(3)?),
                },
                highest: i32::from(*top),
            })
        })
        .collect()
}

/// The places of the Attack orders that stand at the seat's own Stakes, after
/// the ones the file writes.
fn standing_raids(snapshot: &Snapshot, scope: &Scope, limits: &Limits, raids: &mut Raids) {
    let seat = scope.seat().raw();
    let attack = &snapshot.attack;
    for (row, stake) in attack.beacon.iter().enumerate() {
        if !crate::recycle::seats_beacon(snapshot, seat, *stake) {
            continue;
        }
        let target = match attack.aim.get(row) {
            Some(&AIM_BEACON) => attack
                .aim_value
                .get(row)
                .and_then(|beacon| look_of(snapshot, seat, *beacon)),
            Some(&AIM_VOXEL) => voxel_row(&attack.aim_voxel, row),
            // No target, or one the sim chooses at launch, names no place.
            Some(_) | None => None,
        };
        if let Some(at) = target {
            raids.add(RaidPlace::Target(at), limits);
        }
        let gathers = attack
            .flags
            .get(row)
            .is_some_and(|flags| flags & HAS_STAGING != 0);
        if gathers && let Some(at) = voxel_row(&attack.staging, row) {
            raids.add(RaidPlace::Staging(at), limits);
        }
    }
}

/// The tag of a target named by its beacon, as the snapshot's `attack.aim`
/// holds it.
const AIM_BEACON: u8 = Aim::Beacon(BeaconId::NONE).tag();
/// The same for a voxel.
const AIM_VOXEL: u8 = Aim::Voxel([0; 3]).tag();
/// The bit of the snapshot's `attack.flags` that says a row holds a staging
/// point ([`pharmakos_sim::attack::AttackColumns::flags`]);
/// `tests/sensing.rs` holds it to the columns the sim writes.
const HAS_STAGING: u8 = 1;

/// Row `row` of a column holding three whole-voxel axes a row.
fn voxel_row(column: &[i32], row: usize) -> Option<Voxel> {
    let start = row.checked_mul(3)?;
    let axis = |offset: usize| column.get(start.checked_add(offset)?).copied();
    Some(Voxel {
        x: axis(0)?,
        y: axis(1)?,
        z: axis(2)?,
    })
}

/// Where the seat itself last saw the beacon `beacon`, from its own sightings:
/// never where the snapshot's beacon table has it.
fn look_of(snapshot: &Snapshot, seat: u8, beacon: u32) -> Option<Voxel> {
    let asset = AssetId::of_beacon(BeaconId::new(beacon)).ok()?.raw();
    let row = snapshot
        .sighting_seat
        .iter()
        .zip(&snapshot.sighting_asset)
        .position(|(holder, seen)| *holder == seat && *seen == asset)?;
    let at = voxel_row(&snapshot.sighting_at, row)?;
    let whole = |raw: i32| Fx::from_raw(raw).floor_voxels();
    Some(Voxel {
        x: whole(at.x),
        y: whole(at.y),
        z: whole(at.z),
    })
}

/// The walk that finds the walls and the raids' places the file writes.
struct Orders<'a> {
    scope: &'a Scope,
    limits: &'a Limits,
    walls: Vec<Wall>,
    raids: Raids,
}

impl Visit for Orders<'_> {
    fn held_target(&mut self, at: &str, target: &BuildTarget, _holder: Holder<'_>) {
        if StructureKind::from_blueprint_id(&target.blueprint_id) != Some(StructureKind::Wall) {
            return;
        }
        let Some((low, high)) = target
            .wall_box
            .as_ref()
            .and_then(|wall_box| wall_box.min.zip(wall_box.max))
        else {
            return;
        };
        // An inside-out box is `E0406`'s, and one off the map `E0402`'s.
        if low.x > high.x
            || low.y > high.y
            || low.z > high.z
            || !in_the_map(&low, self.limits)
            || !in_the_map(&high, self.limits)
        {
            return;
        }
        let anchor = match target.anchor.as_ref().and_then(|at| at.place.as_ref()) {
            Some(location::Place::Voxel(voxel)) => Some(*voxel),
            _ => None,
        };
        self.walls.push(Wall {
            at: pointer::child(at, "wall_box"),
            low,
            high,
            anchor,
        });
    }

    fn mandate(
        &mut self,
        _at: &str,
        settings: &MandateSettings,
        _carrier: Carrier,
        _holder: Holder<'_>,
    ) {
        let Some(mandate_settings::Mandate::Attack(attack)) = settings.mandate.as_ref() else {
            return;
        };
        let target = match attack.target.as_ref().and_then(|aim| aim.target.as_ref()) {
            Some(attack_target::Target::Beacon(reference)) => match reference.r#ref.as_ref() {
                Some(beacon_ref::Ref::BeaconId(id)) => self
                    .scope
                    .beacon(id)
                    .filter(|known| known.side != Ownership::Own)
                    .map(|known| known.at),
                _ => None,
            },
            Some(attack_target::Target::Voxel(voxel)) => Some(*voxel),
            // Chosen at launch: it names no place.
            Some(attack_target::Target::EnemyCommander(_)) | None => None,
        };
        if let Some(at) = target {
            self.raids.add(RaidPlace::Target(at), self.limits);
        }
        if let Some(at) = attack.staging {
            self.raids.add(RaidPlace::Staging(at), self.limits);
        }
    }
}
