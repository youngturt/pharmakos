// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's arc warnings (S4's slice 1; `docs/design/holdfast.md`,
//! section 13: "The Ledger warns when an arc may cover the seat's own Stakes,
//! seams or route, with a Fix that turns the Sentry").
//!
//! A basic Sentry fires on whatever moves in the quarter it faces, its own
//! seat's units included, so a Sentry whose arc lies over the ground the
//! seat's own units walk is a hazard its player should see before the seal.
//! Four warnings, one of each at most a Sentry:
//!
//! * `W0710`: one of the seat's own beacons stands in the arc;
//! * `W0711`: the haul between one of the seat's Mine beacons and a seam
//!   inside its sphere crosses the arc, which is where its mining drones walk;
//! * `W0712`: the commander's route crosses the arc. Only under a rules table
//!   whose `structures.sentry_fires_on_own_keybearer` is true: under the
//!   shipped one a Sentry never fires on its own seat's Keybearer
//!   (decisions-log item 229, point 70), and the walk is no hazard;
//! * `W0713`: a Build site this playbook writes, or the way to it from the
//!   beacon that holds it, lies in the arc, which is where its build drones
//!   walk and work.
//!
//! # Which Sentries
//!
//! One Sentry a column, facing the way it will after this playbook's rows:
//!
//! * **those that stand**, the seat's own, read from the frozen snapshot the
//!   verifier is handed (a Sentry going up among them, a ruin not);
//! * **those this playbook raises**: a `sentry` Build target anchored at a
//!   voxel, or `on` a feature named by its id. A described anchor is the
//!   sim's to place and is not read, and a beacon anchor is refused for a
//!   Build target (`E0011`);
//! * **a turn**, an install row's, re-faces the Sentry on the tower it names
//!   when one stands there or an earlier row of this playbook raises one;
//!   otherwise the row fails in the Push (`no_such_machine`) and there is no
//!   Sentry to warn about.
//!
//! The rows are read in the order the file writes them and the last one that
//! writes a column's facing is the one warned, on its own row, because that
//! is the facing the Sentry is left with. A Sentry no row of this playbook
//! touches is warned at the root, with no Fix: turning it takes a visit.
//!
//! # They say "may"
//!
//! The warnings are rough by design (`holdfast.md`, sections 17 and 19):
//!
//! * **The arc is the sim's own quarter** ([`pharmakos_sim::rote::in_quarter`],
//!   the function the Sentry's fire reads) out to the gun's range from the
//!   rules table, both over whole columns: height is not read, and neither
//!   is where inside its column a unit stands, so the edge of an arc is right
//!   to within a column.
//! * **Every walk is a straight leg** between two places the file and the
//!   snapshot name: a Mine beacon and its seam, a beacon and its Build site,
//!   one route step's place and the next's. The Ledger holds no pathfinder
//!   and never predicts what will cross an arc (AGENTS.md section 3, rule 2),
//!   so a real walk may cross an arc these legs miss, and miss one they
//!   cross.
//! * **Not every unit is read.** Guards that walk with the Keybearer, and
//!   drones re-homing or fleeing, walk ground no playbook names.
//!
//! # The Fix
//!
//! A warning on a row offers to turn the Sentry to the first other facing,
//! clockwise from the one written, whose arc holds none of the four, when
//! there is one. It is `MAYBE_INCORRECT`: the other facing leaves another
//! quarter unwatched, which is the player's to weigh.
//!
//! # Cost
//!
//! A playbook past the size budget (`E0110`) is not read: a Build target
//! costs a size unit and so does a route step, so inside the budget the
//! Sentries read are those that stand and at most the budget's worth more,
//! and the legs at most the budget's. A place off the map is `E0402`'s and is
//! not read, and a leg is walked only where it runs beside the Sentry, at
//! most the arc's width in columns.

use std::collections::BTreeMap;

use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_proto::gp::v1::{
    BeaconRef, BuildTarget, InterfaceStep, Location, Playbook, Voxel, beacon_ref, feature_ref,
    interface_row, location, step,
};
use pharmakos_proto::json::grammar::Said;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{NOT_RUINED, QuarterTurns, StructureKind};

use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag, number, patch_add};
use crate::scope::{FeatureKind, Scope};
use crate::strings;
use crate::walk::{self, Holder, Visit};

/// A column of the map, `(x, y)`.
type Column = (i32, i32);

/// Run the pass (the module doc).
pub(crate) fn run(
    playbook: &Playbook,
    scope: &Scope,
    snapshot: &Result<Snapshot, SnapshotError>,
    limits: &Limits,
    out: &mut Builder,
) {
    if crate::size::size_units(playbook) > limits.size_budget_units() {
        return;
    }
    let mut written = Written {
        scope,
        limits,
        rows: Vec::new(),
        sites: Vec::new(),
    };
    walk::walk(playbook, &mut written);
    written.rows.sort_by(|a, b| a.order.cmp(&b.order));

    let mut sentries = standing(snapshot, scope, limits);
    for row in written.rows {
        match row.kind {
            RowKind::Target => {
                sentries.insert(row.column, row.sentry);
            }
            // A turn re-faces a Sentry that is there to turn.
            RowKind::Turn => {
                if let Some(held) = sentries.get_mut(&row.column) {
                    *held = row.sentry;
                }
            }
        }
    }
    if sentries.is_empty() {
        return;
    }

    let ground = Ground {
        hauls: hauls(scope, limits),
        sites: written.sites,
        legs: if limits.sentry_fires_on_own_keybearer() {
            legs(playbook, scope, limits)
        } else {
            Vec::new()
        },
    };
    let range = i64::from(limits.sentry_range_voxels());
    for (column, sentry) in &sentries {
        Hazards::of(*column, range, scope, &ground).report(*column, sentry, out);
    }
}

/// One Sentry, as it will face.
struct Sentry {
    /// Its voxel, where the file or the snapshot says one, for the map.
    at: Option<Voxel>,
    /// The way it faces, 0 to 3: quarter turns clockwise from north.
    facing: u8,
    /// What says so.
    source: Source,
}

/// What a Sentry's facing was read from.
enum Source {
    /// The snapshot: it stands, and no row of this playbook touches it.
    Standing,
    /// A Build target's `rotation_quarter_turns`, at this JSON Pointer.
    Target(String),
    /// An install row's turn's `rotation_quarter_turns`, at this JSON Pointer.
    Turn(String),
}

/// The seat's own Sentries in the snapshot, by column: standing or going up,
/// never a ruin. A snapshot that does not decode holds none this pass can
/// read (`W0707` says so, at the estimate stage).
fn standing(
    snapshot: &Result<Snapshot, SnapshotError>,
    scope: &Scope,
    limits: &Limits,
) -> BTreeMap<Column, Sentry> {
    let mut found = BTreeMap::new();
    let Ok(snapshot) = snapshot else {
        return found;
    };
    let seat = scope.seat().raw();
    let sentry = StructureKind::Sentry.id();
    for (row, kind) in snapshot.structure_kind.iter().enumerate() {
        let free = snapshot.structure_free.get(row).copied();
        let owner = snapshot.structure_seat.get(row).copied();
        let ruined_at = snapshot.structure_ruined_at.get(row).copied();
        if *kind != sentry
            || owner != Some(seat)
            || free != Some(0)
            || ruined_at != Some(NOT_RUINED)
        {
            continue;
        }
        let Some(start) = row.checked_mul(3) else {
            continue;
        };
        let (Some(x), Some(y), Some(z), Some(facing)) = (
            snapshot.structure_pos.get(start),
            snapshot.structure_pos.get(start.wrapping_add(1)),
            snapshot.structure_pos.get(start.wrapping_add(2)),
            snapshot.structure_rotation.get(row).copied(),
        ) else {
            continue;
        };
        let at = Voxel {
            x: Fx::from_raw(*x).floor_voxels(),
            y: Fx::from_raw(*y).floor_voxels(),
            z: Fx::from_raw(*z).floor_voxels(),
        };
        if facing > 3 || !on_the_map((at.x, at.y), limits) {
            continue;
        }
        found.insert(
            (at.x, at.y),
            Sentry {
                at: Some(at),
                facing,
                source: Source::Standing,
            },
        );
    }
    found
}

/// One row of the playbook that writes a Sentry's facing.
struct Row {
    /// Where it stands in the file, for the order the rows are read in.
    order: Vec<Token>,
    column: Column,
    kind: RowKind,
    sentry: Sentry,
}

/// What a row does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowKind {
    /// A Build target: it raises the Sentry, or turns the one that stands.
    Target,
    /// An install row's turn.
    Turn,
}

/// One token of a JSON Pointer, ordered so that list indexes compare as
/// numbers: the tenth row comes after the second.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Token {
    Index(u64),
    Name(String),
}

/// A JSON Pointer as the order its place has in the file: inside a list, the
/// rows' own order, which is the order a visit applies them in; down the
/// route, the steps'.
fn order_of(at: &str) -> Vec<Token> {
    at.split('/')
        .skip(1)
        .map(|token| match token.parse::<u64>() {
            Ok(index) => Token::Index(index),
            Err(_) => Token::Name(token.to_owned()),
        })
        .collect()
}

/// A Build site the playbook writes: its column, and the column of the beacon
/// that holds it, when the file names one.
struct Site {
    column: Column,
    holder: Option<Column>,
}

/// The walk that finds the rows and the sites.
struct Written<'a> {
    scope: &'a Scope,
    limits: &'a Limits,
    rows: Vec<Row>,
    sites: Vec<Site>,
}

impl Visit for Written<'_> {
    fn held_target(&mut self, at: &str, target: &BuildTarget, holder: Holder<'_>) {
        let Some((column, voxel)) = anchor(target.anchor.as_ref(), self.scope, self.limits) else {
            return;
        };
        let holder = match holder {
            Holder::Site(site) => Some((site.x, site.y)),
            Holder::Visited(reference) => beacon(Some(reference), self.scope),
            Holder::Unnamed => None,
        }
        .filter(|held| on_the_map(*held, self.limits));
        self.sites.push(Site { column, holder });
        if StructureKind::from_blueprint_id(&target.blueprint_id) != Some(StructureKind::Sentry) {
            return;
        }
        // A rotation past three is `E0505`'s, and no facing to read.
        let Ok(facing @ 0..=3) = u8::try_from(target.rotation_quarter_turns) else {
            return;
        };
        let rotation_at = pointer::child(at, "rotation_quarter_turns");
        self.rows.push(Row {
            order: order_of(at),
            column,
            kind: RowKind::Target,
            sentry: Sentry {
                at: voxel,
                facing,
                source: Source::Target(rotation_at),
            },
        });
    }

    fn interface(&mut self, at: &str, interface: &InterfaceStep) {
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::InstallRote(install)) = row.row.as_ref() else {
                continue;
            };
            let Some(turn) = install.turn.as_ref() else {
                continue;
            };
            let Some(tower) = turn.tower else {
                continue;
            };
            let Ok(facing @ 0..=3) = u8::try_from(turn.rotation_quarter_turns) else {
                continue;
            };
            if !in_the_map(&tower, self.limits) {
                continue;
            }
            let turn_at = pointer::child(
                &pointer::child(&pointer::at(&rows_base, index), "install_rote"),
                "turn",
            );
            self.rows.push(Row {
                order: order_of(&turn_at),
                column: (tower.x, tower.y),
                kind: RowKind::Turn,
                sentry: Sentry {
                    at: Some(tower),
                    facing,
                    source: Source::Turn(pointer::child(&turn_at, "rotation_quarter_turns")),
                },
            });
        }
    }
}

/// Whether a column is on the map.
fn on_the_map((x, y): Column, limits: &Limits) -> bool {
    let [size_x, size_y, _] = limits.map_size();
    x >= 0 && x < size_x && y >= 0 && y < size_y
}

/// Whether a voxel is on the map, height included: what `E0402` asks.
fn in_the_map(voxel: &Voxel, limits: &Limits) -> bool {
    let [_, _, size_z] = limits.map_size();
    on_the_map((voxel.x, voxel.y), limits) && voxel.z >= 0 && voxel.z < size_z
}

/// Where a Build target is anchored, when the file and the snapshot name the
/// column: a voxel on the map, with the voxel, or `on` a feature named by its
/// id, whose height the snapshot does not hold. A description is the sim's to
/// resolve, and a beacon anchor is refused for a Build target.
fn anchor(
    at: Option<&Location>,
    scope: &Scope,
    limits: &Limits,
) -> Option<(Column, Option<Voxel>)> {
    match at?.place.as_ref()? {
        location::Place::Voxel(voxel) => {
            in_the_map(voxel, limits).then_some(((voxel.x, voxel.y), Some(*voxel)))
        }
        location::Place::On(reference) => match reference.r#ref.as_ref()? {
            feature_ref::Ref::FeatureId(id) => {
                let feature = scope.feature(id)?;
                let column = (feature.x, feature.y);
                on_the_map(column, limits).then_some((column, None))
            }
            // A pick, or the feature a covering deploy covers: the sim's to
            // resolve.
            feature_ref::Ref::Vent(_)
            | feature_ref::Ref::Seam(_)
            | feature_ref::Ref::Covered(_) => None,
        },
        location::Place::BeaconAnchor(_)
        | location::Place::Safest(_)
        | location::Place::Covering(_)
        | location::Place::Toward(_) => None,
    }
}

/// Where a route step walks to, when the file and the snapshot name it: a
/// voxel, or a beacon by its id.
fn place(at: Option<&Location>, scope: &Scope) -> Option<Column> {
    match at?.place.as_ref()? {
        location::Place::Voxel(voxel) => Some((voxel.x, voxel.y)),
        location::Place::BeaconAnchor(reference) => beacon(Some(reference), scope),
        location::Place::Safest(_)
        | location::Place::On(_)
        | location::Place::Covering(_)
        | location::Place::Toward(_) => None,
    }
}

/// Where a beacon is, when it is named by an id the snapshot knows.
fn beacon(reference: Option<&BeaconRef>, scope: &Scope) -> Option<Column> {
    match reference?.r#ref.as_ref()? {
        beacon_ref::Ref::BeaconId(id) => scope.beacon(id).map(|known| (known.at.x, known.at.y)),
        beacon_ref::Ref::Safest(_)
        | beacon_ref::Ref::Nearest(_)
        | beacon_ref::Ref::Weakest(_)
        | beacon_ref::Ref::MostThreatened(_) => None,
    }
}

/// One straight walk between two columns on the map.
#[derive(Clone, Copy)]
struct Leg {
    from: Column,
    to: Column,
}

/// The haul between one of the seat's Mine beacons and a live seam inside its
/// sphere: the beacon's id, the seam's column and the walk between them.
struct Haul<'a> {
    beacon: &'a str,
    seam: Column,
    leg: Leg,
}

/// Every haul the snapshot shows: each own Mine beacon against each live seam
/// whose column is inside its sphere, the radius the view holds for it or the
/// rules table's base (the sim sends a miner to a seam its beacon covers).
fn hauls<'a>(scope: &'a Scope, limits: &Limits) -> Vec<Haul<'a>> {
    let mut hauls = Vec::new();
    for own in scope.own_beacons() {
        let home = (own.at.x, own.at.y);
        if own.mandate != MandateKind::Mine || !on_the_map(home, limits) {
            continue;
        }
        let radius = match scope.sphere_radius(&own.beacon_id) {
            Some(radius) => i64::from(radius.get()),
            None => i64::from(limits.beacon_sphere_radius_voxels()),
        };
        for feature in scope.features() {
            let seam = (feature.x, feature.y);
            if feature.kind != FeatureKind::Seam || !feature.live || !on_the_map(seam, limits) {
                continue;
            }
            // Both columns are on the map: the differences and their squares
            // are far inside an `i64`.
            let dx = i64::from(seam.0).wrapping_sub(i64::from(home.0));
            let dy = i64::from(seam.1).wrapping_sub(i64::from(home.1));
            if dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) <= radius.wrapping_mul(radius)
            {
                hauls.push(Haul {
                    beacon: own.beacon_id.as_str(),
                    seam,
                    leg: Leg {
                        from: home,
                        to: seam,
                    },
                });
            }
        }
    }
    hauls
}

/// The route as straight legs between the places its steps name, from the
/// commander's place in the snapshot, as the estimate stage reads the same
/// steps: each with the step it walks to, from 0. A step that names no place
/// walks no leg and leaves the next one without a start.
fn legs(playbook: &Playbook, scope: &Scope, limits: &Limits) -> Vec<(usize, Leg)> {
    let Some(body) = playbook.declarative.as_ref() else {
        return Vec::new();
    };
    let mut legs = Vec::new();
    let mut here = scope.commander().map(|at| (at.x, at.y));
    for (index, entry) in body.route.iter().enumerate() {
        let target = match entry.kind.as_ref() {
            Some(step::Kind::Move(walk_to)) => place(walk_to.to.as_ref(), scope),
            Some(step::Kind::PlaceBeacon(deploy)) => place(deploy.at.as_ref(), scope),
            Some(step::Kind::Interface(visit)) => beacon(visit.beacon.as_ref(), scope),
            // None of these moves the commander.
            Some(step::Kind::Hold(_) | step::Kind::WaitUntil(_) | step::Kind::Broadcast(_))
            | None => continue,
        };
        if let (Some(from), Some(to)) = (here, target)
            && on_the_map(from, limits)
            && on_the_map(to, limits)
        {
            legs.push((index, Leg { from, to }));
        }
        here = target;
    }
    legs
}

/// The four facings as bits, north the lowest.
type Facings = u8;

/// The facings of a Sentry on `at` whose arc holds the column `to`: the
/// quarters the sim's own test puts it in (a column on a diagonal is in two),
/// when it is inside the gun's range; none for the Sentry's own column.
fn facings_that_cover(at: Column, range: i64, to: Column) -> Facings {
    let (Ok(from_x), Ok(from_y), Ok(to_x), Ok(to_y)) = (
        i16::try_from(at.0),
        i16::try_from(at.1),
        i16::try_from(to.0),
        i16::try_from(to.1),
    ) else {
        // A column the sim's fixed point does not hold is on no map.
        return 0;
    };
    // Four `i16`s: the differences, their squares and the sum are far inside
    // an `i64`.
    let dx = i64::from(to_x).wrapping_sub(i64::from(from_x));
    let dy = i64::from(to_y).wrapping_sub(i64::from(from_y));
    if dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) > range.wrapping_mul(range) {
        return 0;
    }
    let from = [Fx::from_voxels(from_x), Fx::from_voxels(from_y), Fx::ZERO];
    let to = [Fx::from_voxels(to_x), Fx::from_voxels(to_y), Fx::ZERO];
    let mut facings: Facings = 0;
    for turns in 0..4_u8 {
        if let Some(facing) = QuarterTurns::new(u32::from(turns))
            && pharmakos_sim::rote::in_quarter(facing, from, to)
        {
            facings |= 1 << turns;
        }
    }
    facings
}

/// The facings whose arc the straight leg crosses.
///
/// The leg is the columns of its line, one a step along its longer side with
/// the other side rounded to the nearest column, both ends among them. Only
/// the steps that run beside the Sentry are walked: those whose place along
/// the longer side is within the gun's range of the Sentry's, at most the
/// arc's width, whatever the leg's length.
fn facings_a_leg_crosses(at: Column, range: i64, leg: Leg) -> Facings {
    // Columns on the map: every sum and product here is far inside an `i64`.
    let dx = i64::from(leg.to.0).wrapping_sub(i64::from(leg.from.0));
    let dy = i64::from(leg.to.1).wrapping_sub(i64::from(leg.from.1));
    let along_x = dx.abs() >= dy.abs();
    // The leg along its longer side (`long`) and across it (`short`), and the
    // Sentry in the same terms.
    let (long, short, from_long, from_short, at_long) = if along_x {
        (
            dx,
            dy,
            i64::from(leg.from.0),
            i64::from(leg.from.1),
            i64::from(at.0),
        )
    } else {
        (
            dy,
            dx,
            i64::from(leg.from.1),
            i64::from(leg.from.0),
            i64::from(at.1),
        )
    };
    let (steps, across) = (long.abs(), short.abs());
    // The steps whose place along the longer side is within the range of the
    // Sentry's: `long.signum() * (place - from)` is the step's number.
    let centre = long.signum().wrapping_mul(at_long.wrapping_sub(from_long));
    let first = centre.wrapping_sub(range).max(0);
    let last = centre.wrapping_add(range).min(steps);
    let mut facings: Facings = 0;
    let mut step = first;
    while step <= last {
        // Across the longer side: `step * across / steps`, to the nearest.
        let offset = match steps {
            0 => 0,
            steps => {
                let doubled = step
                    .wrapping_mul(across)
                    .wrapping_mul(2)
                    .wrapping_add(steps);
                match doubled.checked_div(steps.wrapping_mul(2)) {
                    Some(offset) => offset,
                    None => return facings,
                }
            }
        };
        let place_long = from_long.wrapping_add(long.signum().wrapping_mul(step));
        let place_short = from_short.wrapping_add(short.signum().wrapping_mul(offset));
        let (x, y) = if along_x {
            (place_long, place_short)
        } else {
            (place_short, place_long)
        };
        if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) {
            facings |= facings_that_cover(at, range, (x, y));
        }
        step = step.wrapping_add(1);
    }
    facings
}

/// The ground the seat's own units walk, as this pass reads it.
struct Ground<'a> {
    hauls: Vec<Haul<'a>>,
    sites: Vec<Site>,
    /// The route's legs, each with the step it walks to; empty unless a
    /// Sentry fires on its own seat's Keybearer.
    legs: Vec<(usize, Leg)>,
}

/// What lies in each of one Sentry's four arcs, each list in the order the
/// snapshot and the file hold it.
struct Hazards<'a> {
    /// Own beacons, by id.
    beacons: Vec<(&'a str, Facings)>,
    /// Hauls: the Mine beacon and the seam.
    hauls: Vec<(&'a str, Column, Facings)>,
    /// Build sites, by column.
    sites: Vec<(Column, Facings)>,
    /// Route legs, by the step each walks to.
    legs: Vec<(usize, Facings)>,
}

impl<'a> Hazards<'a> {
    /// Everything within range of a Sentry on `at`, by facing.
    fn of(at: Column, range: i64, scope: &'a Scope, ground: &Ground<'a>) -> Hazards<'a> {
        let mut hazards = Hazards {
            beacons: Vec::new(),
            hauls: Vec::new(),
            sites: Vec::new(),
            legs: Vec::new(),
        };
        for own in scope.own_beacons() {
            let facings = facings_that_cover(at, range, (own.at.x, own.at.y));
            if facings != 0 {
                hazards.beacons.push((own.beacon_id.as_str(), facings));
            }
        }
        for haul in &ground.hauls {
            let facings = facings_a_leg_crosses(at, range, haul.leg);
            if facings != 0 {
                hazards.hauls.push((haul.beacon, haul.seam, facings));
            }
        }
        for site in &ground.sites {
            // The Sentry's own site is no hazard to it: nothing is ahead of
            // where it stands.
            if site.column == at {
                continue;
            }
            let facings = match site.holder {
                Some(holder) => facings_a_leg_crosses(
                    at,
                    range,
                    Leg {
                        from: holder,
                        to: site.column,
                    },
                ),
                None => facings_that_cover(at, range, site.column),
            };
            if facings != 0 {
                hazards.sites.push((site.column, facings));
            }
        }
        for (step, leg) in &ground.legs {
            let facings = facings_a_leg_crosses(at, range, *leg);
            if facings != 0 {
                hazards.legs.push((*step, facings));
            }
        }
        hazards
    }

    /// The facings that hold any hazard at all.
    fn held(&self) -> Facings {
        let beacons = self.beacons.iter().map(|(_, facings)| *facings);
        let hauls = self.hauls.iter().map(|(_, _, facings)| *facings);
        let sites = self.sites.iter().map(|(_, facings)| *facings);
        let legs = self.legs.iter().map(|(_, facings)| *facings);
        beacons
            .chain(hauls)
            .chain(sites)
            .chain(legs)
            .fold(0, |held, facings| held | facings)
    }

    /// The first facing clockwise from `facing` whose arc holds no hazard,
    /// or `None` when every other one holds some.
    fn clear_facing(&self, facing: u8) -> Option<u8> {
        let held = self.held();
        (1..4_u8)
            .map(|turns| facing.wrapping_add(turns) % 4)
            .find(|other| held & (1 << other) == 0)
    }

    /// Emit the warnings for the Sentry on `column` as it will face, each
    /// with the Fix when a row writes its facing and there is a clear facing
    /// to turn it to.
    fn report(&self, column: Column, sentry: &Sentry, out: &mut Builder) {
        let bit: Facings = 1 << sentry.facing;
        let (path, subject) = match &sentry.source {
            Source::Standing => (
                pointer::ROOT.to_owned(),
                strings::arc_standing(column, sentry.at, sentry.facing),
            ),
            Source::Target(at) => (at.clone(), strings::arc_raised(sentry.facing)),
            Source::Turn(at) => (at.clone(), strings::arc_turned(sentry.facing)),
        };
        let fix = match sentry.source {
            Source::Standing => None,
            Source::Target(_) | Source::Turn(_) => self.clear_facing(sentry.facing),
        };
        let warn = |code: &'static str, what: Said, out: &mut Builder| {
            let mut diag = Diag::new(code, path.clone())
                .arg("sentry", &subject)
                .arg("what", what);
            if let Some(at) = sentry.at {
                diag = diag.map_ref(at);
            }
            if let Some(other) = fix {
                // `add`: proto3 JSON leaves a rotation of 0 out, so the
                // member may not be in the file, and `add` on a member that
                // is there replaces its value (RFC 6902, section 4.1).
                diag = diag.fix(
                    strings::fix_face(other),
                    patch_add(&path, &number(other)),
                    Applicability::MaybeIncorrect,
                );
            }
            out.emit(diag);
        };

        let mut beacons = self
            .beacons
            .iter()
            .filter(|(_, facings)| facings & bit != 0)
            .map(|(id, _)| *id);
        if let Some(first) = beacons.next() {
            warn("W0710", strings::arc_beacons(first, beacons.count()), out);
        }
        let mut hauls = self
            .hauls
            .iter()
            .filter(|(_, _, facings)| facings & bit != 0)
            .map(|(beacon, seam, _)| (*beacon, *seam));
        if let Some((beacon, seam)) = hauls.next() {
            warn(
                "W0711",
                strings::arc_hauls(beacon, seam, hauls.count()),
                out,
            );
        }
        let mut legs = self
            .legs
            .iter()
            .filter(|(_, facings)| facings & bit != 0)
            .map(|(step, _)| *step);
        if let Some(step) = legs.next() {
            // Steps are numbered from 1 in every message.
            let what = strings::arc_legs(step.wrapping_add(1), legs.count());
            warn("W0712", what, out);
        }
        let mut sites = self
            .sites
            .iter()
            .filter(|(_, facings)| facings & bit != 0)
            .map(|(site, _)| *site);
        if let Some(site) = sites.next() {
            warn("W0713", strings::arc_sites(site, sites.count()), out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, Leg, Token, facings_a_leg_crosses, facings_that_cover, order_of};

    const HERE: Column = (100, 100);

    /// The four arcs of a Sentry: north is +y, east +x, a diagonal is in two,
    /// the Sentry's own column is in none, and the gun's range bounds each.
    #[test]
    fn a_column_is_in_the_arcs_the_sims_quarter_puts_it_in() {
        let covers = |x, y| facings_that_cover(HERE, 16, (x, y));
        assert_eq!(covers(100, 110), 0b0001, "north");
        assert_eq!(covers(110, 100), 0b0010, "east");
        assert_eq!(covers(100, 90), 0b0100, "south");
        assert_eq!(covers(90, 100), 0b1000, "west");
        assert_eq!(
            covers(105, 105),
            0b0011,
            "the north-east diagonal is in two"
        );
        assert_eq!(covers(100, 100), 0, "its own column is in none");
        assert_eq!(covers(100, 116), 0b0001, "at the range");
        assert_eq!(covers(100, 117), 0, "past the range");
        assert_eq!(covers(112, 112), 0, "the diagonal past the range");
    }

    /// Columns no map holds are in no arc, and their arithmetic is never
    /// done: the far corners of an `i32` do not wrap into range.
    #[test]
    fn a_column_no_map_holds_is_in_no_arc() {
        for far in [i32::MAX, i32::MIN, 40_000, -40_000] {
            assert_eq!(facings_that_cover(HERE, 16, (far, far)), 0, "{far}");
            assert_eq!(facings_that_cover((far, far), 16, HERE), 0, "{far}");
            assert_eq!(facings_that_cover((far, far), 16, (far, far)), 0, "{far}");
        }
    }

    /// A straight leg crosses the arcs its columns lie in, whichever way it
    /// is walked and however long it is; one far away, or past the range,
    /// crosses none.
    #[test]
    fn a_leg_crosses_the_arcs_its_columns_lie_in() {
        let crosses = |from: Column, to: Column| facings_a_leg_crosses(HERE, 16, Leg { from, to });
        assert_eq!(crosses((108, 98), (108, 102)), 0b0010, "past its east side");
        assert_eq!(crosses((108, 102), (108, 98)), 0b0010, "and back");
        assert_eq!(
            crosses((90, 100), (110, 100)),
            0b1010,
            "through it, west to east"
        );
        assert_eq!(crosses((100, 80), (100, 120)), 0b0101, "south to north");
        assert_eq!(
            crosses((84, 116), (116, 84)),
            0b1111,
            "a diagonal through it"
        );
        assert_eq!(crosses((0, 0), (50, 50)), 0, "far away");
        assert_eq!(
            crosses((0, 130), (383, 130)),
            0,
            "past its range, the map's width"
        );
        assert_eq!(
            crosses((0, 108), (383, 108)),
            0b1011,
            "across its north side"
        );
        assert_eq!(crosses((383, 108), (0, 108)), 0b1011, "and the other way");
        assert_eq!(
            crosses((110, 100), (110, 100)),
            0b0010,
            "a leg of no length"
        );
        assert_eq!(
            crosses((100, 100), (100, 100)),
            0,
            "one that stays on its column"
        );
        // A steep leg in each direction, ending inside the east arc.
        assert_eq!(crosses((106, 60), (108, 101)), 0b0110, "steep, upward");
        assert_eq!(crosses((108, 101), (106, 60)), 0b0110, "steep, downward");
    }

    /// Rows are read in the file's order, a list's tenth row after its
    /// second.
    #[test]
    fn a_pointers_order_is_its_place_in_the_file() {
        let second = order_of("/declarative/route/0/interface/rows/2/install_rote/turn");
        let tenth = order_of("/declarative/route/0/interface/rows/10/install_rote/turn");
        let next_step = order_of("/declarative/route/1/interface/rows/0/add_build_target/target");
        assert!(second < tenth && tenth < next_step);
        assert_eq!(
            order_of("/a/3"),
            vec![Token::Name(String::from("a")), Token::Index(3)]
        );
    }
}
