// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's arc warnings (S4's slice 1; `docs/design/holdfast.md`,
//! section 13: "The Ledger warns when an arc may cover the seat's own Stakes,
//! seams or route, with a Fix that turns the Sentry").
//!
//! A basic Sentry fires on whatever moves in the quarter it faces, its own
//! seat's units included, so a Sentry whose arc lies over the places the
//! seat's own units work is a hazard its player should see before the seal.
//! Three warnings, each on the facing the playbook writes:
//!
//! * `W0710`: one of the seat's own beacons stands in the arc;
//! * `W0711`: a seam one of the seat's beacons covers lies in the arc;
//! * `W0712`: the commander's route crosses the arc. Only under a rules table
//!   whose `structures.sentry_fires_on_own_keybearer` is true: under the
//!   shipped one a Sentry never fires on its own seat's Keybearer
//!   (decisions-log item 229, point 70), and the walk is no hazard.
//!
//! # They say "may"
//!
//! The warnings are rough by design (`holdfast.md`, sections 17 and 19):
//!
//! * **The arc is the sim's own quarter** ([`pharmakos_sim::rote::in_quarter`],
//!   the function the Sentry's fire reads) out to the gun's range from the
//!   rules table, both over columns: height is not read, so a place above or
//!   below the gun's reach still counts.
//! * **The places are the ones the file and the snapshot name.** A Sentry is
//!   read where a `sentry` Build target anchors it at a voxel or at a beacon
//!   named by id, or where an install row's turn names its tower; a described
//!   anchor is the sim's to place and is not read. A Sentry that already
//!   stands and that this playbook does not name is not in the snapshot.
//! * **The route is straight legs** between the places its steps name, from
//!   the commander's place in the snapshot. The Ledger holds no pathfinder
//!   and never predicts what will cross an arc (AGENTS.md section 3, rule 2),
//!   so a real walk may cross an arc these legs miss, and miss one they cross.
//!
//! # The Fix
//!
//! Each warning offers to turn the Sentry to the first other facing, clockwise
//! from the one written, whose arc holds none of the three, when there is
//! one. It is `MAYBE_INCORRECT`: the other facing leaves another quarter
//! unwatched, which is the player's to weigh.
//!
//! # Cost
//!
//! A Sentry is checked against each own beacon and each seam once, and
//! against each leg only where the leg's box meets the arc's, a column at a
//! time. A place off the map is `E0402`'s and is not read here, so a leg is
//! never longer than the map is wide.

use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
use pharmakos_proto::gp::v1::{
    BeaconRef, BuildTarget, InterfaceStep, Location, Playbook, Voxel, beacon_ref, interface_row,
    location, step,
};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::tables::{QuarterTurns, StructureKind};

use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag, number, patch_add};
use crate::scope::{FeatureKind, Scope};
use crate::strings;
use crate::walk::{self, Visit};

/// Run the pass: every Sentry the playbook places or turns, against the
/// seat's own beacons, the seams it covers and, where the rules let a Sentry
/// fire on its own Keybearer, the route.
pub(crate) fn run(playbook: &Playbook, scope: &Scope, limits: &Limits, out: &mut Builder) {
    let mut found = Sentries {
        scope,
        limits,
        found: Vec::new(),
    };
    walk::walk(playbook, &mut found);
    if found.found.is_empty() {
        return;
    }
    let legs = if limits.sentry_fires_on_own_keybearer() {
        legs(playbook, scope, limits)
    } else {
        Vec::new()
    };
    let range = i64::from(limits.sentry_range_voxels());
    for sentry in &found.found {
        let hazards = Hazards::of(sentry.at, range, scope, &legs);
        let fix = hazards.clear_facing(sentry.facing);
        hazards.report(sentry, fix, out);
    }
}

/// One Sentry the playbook places or turns.
struct Sentry {
    /// The column it stands on.
    at: Voxel,
    /// The way it faces, 0 to 3: quarter turns clockwise from north.
    facing: u8,
    /// The JSON Pointer of the `rotation_quarter_turns` that says so.
    rotation_at: String,
}

/// The walk that finds them.
struct Sentries<'a> {
    scope: &'a Scope,
    limits: &'a Limits,
    found: Vec<Sentry>,
}

impl Sentries<'_> {
    /// Keep a Sentry at `at` facing `rotation`, unless the rotation is past
    /// three (`E0505`'s) or the place is off the map (`E0402`'s): neither is
    /// a Sentry this pass can read.
    fn keep(&mut self, at: Voxel, rotation: u32, rotation_at: String) {
        let Ok(facing) = u8::try_from(rotation) else {
            return;
        };
        if facing > 3 || !on_the_map(&at, self.limits) {
            return;
        }
        self.found.push(Sentry {
            at,
            facing,
            rotation_at,
        });
    }
}

impl Visit for Sentries<'_> {
    fn build_target(&mut self, at: &str, target: &BuildTarget) {
        if StructureKind::from_blueprint_id(&target.blueprint_id) != Some(StructureKind::Sentry) {
            return;
        }
        let Some(anchor) = place(target.anchor.as_ref(), self.scope) else {
            return;
        };
        self.keep(
            anchor,
            target.rotation_quarter_turns,
            pointer::child(at, "rotation_quarter_turns"),
        );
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
            let turn_at = pointer::child(
                &pointer::child(&pointer::at(&rows_base, index), "install_rote"),
                "turn",
            );
            self.keep(
                tower,
                turn.rotation_quarter_turns,
                pointer::child(&turn_at, "rotation_quarter_turns"),
            );
        }
    }
}

/// Whether a voxel's column is on the map.
fn on_the_map(voxel: &Voxel, limits: &Limits) -> bool {
    let [size_x, size_y, _] = limits.map_size();
    voxel.x >= 0 && voxel.x < size_x && voxel.y >= 0 && voxel.y < size_y
}

/// Where a location is, when the file and the snapshot name it: a voxel, or a
/// beacon by its id. A description is the sim's to resolve.
fn place(at: Option<&Location>, scope: &Scope) -> Option<Voxel> {
    match at?.place.as_ref()? {
        location::Place::Voxel(voxel) => Some(*voxel),
        location::Place::BeaconAnchor(reference) => beacon(Some(reference), scope),
        location::Place::Safest(_)
        | location::Place::On(_)
        | location::Place::Covering(_)
        | location::Place::Toward(_) => None,
    }
}

/// Where a beacon is, when it is named by an id the snapshot knows.
fn beacon(reference: Option<&BeaconRef>, scope: &Scope) -> Option<Voxel> {
    match reference?.r#ref.as_ref()? {
        beacon_ref::Ref::BeaconId(id) => scope.beacon(id).map(|known| known.at),
        beacon_ref::Ref::Safest(_)
        | beacon_ref::Ref::Nearest(_)
        | beacon_ref::Ref::Weakest(_)
        | beacon_ref::Ref::MostThreatened(_) => None,
    }
}

/// One straight leg of the route: the step it walks to, from 0, and its two
/// ends, both on the map.
struct Leg {
    step: usize,
    from: Voxel,
    to: Voxel,
}

/// The route as straight legs between the places its steps name, from the
/// commander's place in the snapshot, as the estimate stage reads the same
/// steps: a step that names no place walks no leg and leaves the next one
/// without a start.
fn legs(playbook: &Playbook, scope: &Scope, limits: &Limits) -> Vec<Leg> {
    let Some(body) = playbook.declarative.as_ref() else {
        return Vec::new();
    };
    let mut legs = Vec::new();
    let mut here = scope.commander();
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
            && on_the_map(&from, limits)
            && on_the_map(&to, limits)
        {
            legs.push(Leg {
                step: index,
                from,
                to,
            });
        }
        here = target;
    }
    legs
}

/// The four facings as bits, north the lowest.
type Facings = u8;

/// Every facing.
const EVERY_FACING: Facings = 0b1111;

/// The facings of a Sentry at `at` whose arc holds the column `(x, y)`: the
/// quarters the sim's own test puts it in (a column on a diagonal is in two),
/// when it is inside the gun's range; none for the Sentry's own column.
fn facings_that_cover(at: &Voxel, range: i64, x: i32, y: i32) -> Facings {
    let dx = i64::from(x).wrapping_sub(i64::from(at.x));
    let dy = i64::from(y).wrapping_sub(i64::from(at.y));
    // Columns on the map: the squares and their sum are far inside an `i64`.
    let squared = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
    if squared > range.wrapping_mul(range) {
        return 0;
    }
    let (Ok(from_x), Ok(from_y), Ok(to_x), Ok(to_y)) = (
        i16::try_from(at.x),
        i16::try_from(at.y),
        i16::try_from(x),
        i16::try_from(y),
    ) else {
        // A column the sim's fixed point does not hold is on no map.
        return 0;
    };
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

/// The facings whose arc the straight leg crosses: every column the leg
/// steps on, one a step along its longer side, the other side carried by an
/// integer error term (Bresenham's line), so no division and no fraction.
fn facings_a_leg_crosses(at: &Voxel, range: i64, leg: &Leg) -> Facings {
    // The leg's box against the arc's: a leg that never comes within the
    // range of the Sentry's column on both axes crosses nothing.
    let near = |low: i32, high: i32, centre: i32| {
        let (low, high) = if low <= high {
            (low, high)
        } else {
            (high, low)
        };
        i64::from(high) >= i64::from(centre).wrapping_sub(range)
            && i64::from(low) <= i64::from(centre).wrapping_add(range)
    };
    if !near(leg.from.x, leg.to.x, at.x) || !near(leg.from.y, leg.to.y, at.y) {
        return 0;
    }
    let dx = i64::from(leg.to.x).wrapping_sub(i64::from(leg.from.x));
    let dy = i64::from(leg.to.y).wrapping_sub(i64::from(leg.from.y));
    let (step_x, step_y) = (dx.signum(), dy.signum());
    let (long, short) = (dx.abs().max(dy.abs()), dx.abs().min(dy.abs()));
    let along_x = dx.abs() >= dy.abs();
    let (mut x, mut y) = (i64::from(leg.from.x), i64::from(leg.from.y));
    let mut error = long.wrapping_shr(1);
    let mut facings: Facings = 0;
    let mut walked: i64 = 0;
    loop {
        if let (Ok(column_x), Ok(column_y)) = (i32::try_from(x), i32::try_from(y)) {
            facings |= facings_that_cover(at, range, column_x, column_y);
        }
        if walked >= long || facings == EVERY_FACING {
            return facings;
        }
        walked = walked.wrapping_add(1);
        error = error.wrapping_sub(short);
        let side = error < 0;
        if side {
            error = error.wrapping_add(long);
        }
        if along_x {
            x = x.wrapping_add(step_x);
            if side {
                y = y.wrapping_add(step_y);
            }
        } else {
            y = y.wrapping_add(step_y);
            if side {
                x = x.wrapping_add(step_x);
            }
        }
    }
}

/// What lies in each of a Sentry's four arcs.
struct Hazards<'a> {
    /// Each own beacon in range, with the facings that cover it, in the
    /// snapshot's order (ascending id).
    beacons: Vec<(&'a str, Facings)>,
    /// Each covered seam in range: its column, the beacon that covers it and
    /// the facings that cover it, in the snapshot's order.
    seams: Vec<((i32, i32), &'a str, Facings)>,
    /// Each leg that crosses an arc: the step it walks to and the facings it
    /// crosses, in route order.
    legs: Vec<(usize, Facings)>,
}

impl<'a> Hazards<'a> {
    /// Everything in range of a Sentry at `at`, by facing.
    fn of(at: Voxel, range: i64, scope: &'a Scope, legs: &[Leg]) -> Hazards<'a> {
        let mut hazards = Hazards {
            beacons: Vec::new(),
            seams: Vec::new(),
            legs: Vec::new(),
        };
        for own in scope.own_beacons() {
            let facings = facings_that_cover(&at, range, own.at.x, own.at.y);
            if facings != 0 {
                hazards.beacons.push((own.beacon_id.as_str(), facings));
            }
        }
        for feature in scope.features() {
            if feature.kind != FeatureKind::Seam || !feature.live {
                continue;
            }
            // A seam no beacon of the seat's covers is nobody's working
            // ground yet.
            let Some(covered_by) = feature.covered_by.as_deref() else {
                continue;
            };
            let facings = facings_that_cover(&at, range, feature.x, feature.y);
            if facings != 0 {
                hazards
                    .seams
                    .push(((feature.x, feature.y), covered_by, facings));
            }
        }
        for leg in legs {
            let facings = facings_a_leg_crosses(&at, range, leg);
            if facings != 0 {
                hazards.legs.push((leg.step, facings));
            }
        }
        hazards
    }

    /// The facings that hold any hazard at all.
    fn held(&self) -> Facings {
        let beacons = self.beacons.iter().map(|(_, facings)| *facings);
        let seams = self.seams.iter().map(|(_, _, facings)| *facings);
        let legs = self.legs.iter().map(|(_, facings)| *facings);
        beacons
            .chain(seams)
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

    /// Emit the warnings for `sentry` as it faces, each with the Fix when
    /// there is a clear facing to turn it to.
    fn report(&self, sentry: &Sentry, fix: Option<u8>, out: &mut Builder) {
        let bit: Facings = 1 << sentry.facing;
        let fixed = |diag: Diag| match fix {
            // `add`: proto3 JSON leaves a rotation of 0 out, so the member
            // may not be in the file, and `add` on a member that is there
            // replaces its value (RFC 6902, section 4.1).
            Some(other) => diag.fix(
                strings::fix_face(other),
                patch_add(&sentry.rotation_at, &number(other)),
                Applicability::MaybeIncorrect,
            ),
            None => diag,
        };
        let facing = strings::facing_word(sentry.facing);

        let mut beacons = self
            .beacons
            .iter()
            .filter(|(_, facings)| facings & bit != 0)
            .map(|(id, _)| *id);
        if let Some(first) = beacons.next() {
            out.emit(fixed(
                Diag::new("W0710", sentry.rotation_at.clone())
                    .arg_word("facing", facing)
                    .arg("what", strings::arc_beacons(first, beacons.count()))
                    .map_ref(sentry.at),
            ));
        }

        let mut seams = self
            .seams
            .iter()
            .filter(|(_, _, facings)| facings & bit != 0)
            .map(|(column, covered_by, _)| (*column, *covered_by));
        if let Some(((x, y), covered_by)) = seams.next() {
            out.emit(fixed(
                Diag::new("W0711", sentry.rotation_at.clone())
                    .arg_word("facing", facing)
                    .arg("what", strings::arc_seams(x, y, covered_by, seams.count()))
                    .map_ref(sentry.at),
            ));
        }

        let mut legs = self
            .legs
            .iter()
            .filter(|(_, facings)| facings & bit != 0)
            .map(|(step, _)| *step);
        if let Some(step) = legs.next() {
            out.emit(fixed(
                Diag::new("W0712", sentry.rotation_at.clone())
                    .arg_word("facing", facing)
                    // Steps are numbered from 1 in every message.
                    .arg(
                        "what",
                        strings::arc_legs(step.wrapping_add(1), legs.count()),
                    )
                    .map_ref(sentry.at),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EVERY_FACING, Leg, facings_a_leg_crosses, facings_that_cover};
    use pharmakos_proto::gp::v1::Voxel;

    const fn at(x: i32, y: i32) -> Voxel {
        Voxel { x, y, z: 0 }
    }

    /// The four arcs of a Sentry: north is +y, east +x, a diagonal is in two,
    /// the Sentry's own column is in none, and the gun's range bounds each.
    #[test]
    fn a_column_is_in_the_arcs_the_sims_quarter_puts_it_in() {
        let here = at(100, 100);
        let covers = |x, y| facings_that_cover(&here, 16, x, y);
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

    /// A straight leg crosses the arcs its columns lie in: a walk past the
    /// Sentry's east side crosses the east arc and both diagonals' neighbours;
    /// one far away crosses none; one through the Sentry's own column crosses
    /// the two arcs it enters and leaves by.
    #[test]
    fn a_leg_crosses_the_arcs_its_columns_lie_in() {
        let here = at(100, 100);
        let crosses =
            |from: Voxel, to: Voxel| facings_a_leg_crosses(&here, 16, &Leg { step: 0, from, to });
        assert_eq!(crosses(at(108, 98), at(108, 102)), 0b0010, "past its east");
        assert_eq!(crosses(at(108, 102), at(108, 98)), 0b0010, "and back");
        assert_eq!(crosses(at(90, 100), at(110, 100)), 0b1010, "through it");
        assert_eq!(crosses(at(100, 80), at(100, 120)), 0b0101, "south to north");
        assert_eq!(crosses(at(0, 0), at(50, 50)), 0, "far away");
        assert_eq!(crosses(at(0, 130), at(200, 130)), 0, "past its range");
        assert_eq!(
            crosses(at(84, 116), at(116, 84)),
            0b1111,
            "a diagonal through it touches every arc"
        );
        assert_eq!(
            crosses(at(110, 100), at(110, 100)),
            0b0010,
            "a leg of no length"
        );
        assert_eq!(EVERY_FACING, 0b1111);
    }
}
