// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `W0503` (decisions-log item 249): a `recycle_structure` row whose column
//! holds no structure the row can recycle, as far as the seat's snapshot and
//! the playbook itself say.
//!
//! The row recycles the live structure of the seat's homed to the visited
//! beacon on its column, and fails `no_structure_there` when none stands
//! there as it commits. The Ledger does not predict: it reads the snapshot,
//! which shows the seat's own structures and Build targets as they stand now,
//! and the file, whose rows may raise one by the time the row runs. So it
//! warns only when all three hold:
//!
//! * the snapshot shows no such structure on the column;
//! * the snapshot holds no Build target of the visited beacon's waiting on
//!   the column (one waiting for `$`, or one `rebuild_destroyed` buys again),
//!   which may raise one during the Push;
//! * no row of the file that may run before it writes one there: a point
//!   Build target on the column written in an **earlier** step of the route
//!   (a target written in the same visit is not bought, let alone raised, by
//!   the time the next row commits); a target `on` a feature, or a queued
//!   structure, at the visited beacon, whose column the Push picks, in an
//!   earlier step (a queue in the same visit, on an earlier row, puts its
//!   frame up at once); or any of these in a rule's response, or the recycle
//!   row in one, since a rule fires when it fires.
//!
//! A warning, never a refusal: a structure may stand there by then for a
//! reason neither shows. A voxel off the map is `E0402`'s and is not read.
//!
//! The visited beacon is matched when the step names one of the seat's own
//! beacons by its handle and the snapshot holds it: the snapshot's structure
//! and target must then be that beacon's, and the file's rows must be written
//! at it. A beacon chosen by a selector is known only when the step starts,
//! so for it, as for a beacon the snapshot does not hold, any of the seat's
//! will do.

use pharmakos_proto::gp::v1::{
    BuildTarget, InterfaceStep, Playbook, Voxel, beacon_ref, interface_row,
};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{NOT_RUINED, StructureKind, TargetKind};

use crate::arc;
use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag};
use crate::scope::{Ownership, Scope};
use crate::walk::{self, Holder, Visit};

/// A column of the map, `(x, y)`.
type Column = (i32, i32);

/// Where a row stands in the file: its route step and its row in the step's
/// visit, or `None` for a rule's response, which fires when it fires.
type Place = Option<(usize, usize)>;

/// Run the check over `playbook`.
pub(crate) fn run(
    playbook: &Playbook,
    scope: &Scope,
    snapshot: &Result<Snapshot, SnapshotError>,
    limits: &Limits,
    out: &mut Builder,
) {
    let mut found = Found {
        scope,
        limits,
        raises: Vec::new(),
        rows: Vec::new(),
    };
    walk::walk(playbook, &mut found);
    if found.rows.is_empty() {
        return;
    }
    let Ok(snapshot) = snapshot else {
        // A snapshot that does not decode shows nothing this pass can read
        // (`W0707` says so at the estimate stage), so nothing is warned.
        return;
    };
    let seat = scope.seat().raw();
    for row in &found.rows {
        if found.raises.iter().any(|raise| raise.may_raise(row)) {
            continue;
        }
        let home = match row
            .beacon
            .and_then(|column| own_beacon_id(snapshot, seat, column))
        {
            Some(id) => Whose::Beacon(id),
            None => Whose::AnyOfTheSeats,
        };
        if !stands(snapshot, seat, row.column, home) && !waits(snapshot, seat, row.column, home) {
            out.emit(
                Diag::new("W0503", row.at.clone())
                    .arg("x", row.column.0)
                    .arg("y", row.column.1)
                    .map_ref(row.voxel),
            );
        }
    }
}

/// One `recycle_structure` row the walk met, on the map.
struct Row {
    /// The JSON Pointer of its `structure`.
    at: String,
    voxel: Voxel,
    column: Column,
    /// The column of the visited beacon, when the step names one of the
    /// seat's own by its handle.
    beacon: Option<Column>,
    place: Place,
}

/// A row of the file that may raise a structure the recycle finds.
struct Raise {
    /// The column it raises on, or `None` when the Push picks it (a target
    /// `on` a feature, a queued structure).
    column: Option<Column>,
    /// The column of the beacon that holds it, when the file names it.
    beacon: Option<Column>,
    place: Place,
    /// A queue's frame stands from its row; a target's structure is bought
    /// and raised later.
    at_once: bool,
}

impl Raise {
    /// Whether it may stand on `row`'s column, at `row`'s beacon, by the time
    /// `row` commits.
    fn may_raise(&self, row: &Row) -> bool {
        let here = self.column.is_none_or(|column| column == row.column);
        let same_beacon = match (self.beacon, row.beacon) {
            (Some(held), Some(visited)) => held == visited,
            _ => true,
        };
        let before = match (self.place, row.place) {
            (Some((raised, at)), Some((recycled, from))) => {
                raised < recycled || (self.at_once && raised == recycled && at < from)
            }
            _ => true,
        };
        here && same_beacon && before
    }
}

struct Found<'a> {
    scope: &'a Scope,
    limits: &'a Limits,
    raises: Vec<Raise>,
    rows: Vec<Row>,
}

impl Found<'_> {
    /// The column of the seat's own beacon `interface` names by its handle.
    fn visited(&self, interface: &InterfaceStep) -> Option<Column> {
        match interface
            .beacon
            .as_ref()
            .and_then(|beacon| beacon.r#ref.as_ref())
        {
            Some(beacon_ref::Ref::BeaconId(id)) => self
                .scope
                .beacon(id)
                .filter(|known| known.side == Ownership::Own)
                .map(|known| (known.at.x, known.at.y)),
            _ => None,
        }
    }
}

impl Visit for Found<'_> {
    fn interface(&mut self, at: &str, interface: &InterfaceStep) {
        let beacon = self.visited(interface);
        let step = arc::step_in_route(at);
        let rows_at = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let place = step.map(|step| (step, index));
            match row.row.as_ref() {
                Some(interface_row::Row::RecycleStructure(recycle)) => {
                    let Some(voxel) = recycle.structure else {
                        continue;
                    };
                    if !arc::in_the_map(&voxel, self.limits) {
                        continue;
                    }
                    self.rows.push(Row {
                        at: pointer::child(
                            &pointer::child(&pointer::at(&rows_at, index), "recycle_structure"),
                            "structure",
                        ),
                        voxel,
                        column: (voxel.x, voxel.y),
                        beacon,
                        place,
                    });
                }
                Some(interface_row::Row::QueueStructure(_)) => self.raises.push(Raise {
                    column: None,
                    beacon,
                    place,
                    at_once: true,
                }),
                _ => {}
            }
        }
    }

    fn held_target(&mut self, at: &str, target: &BuildTarget, holder: Holder<'_>) {
        // A wall is ground and raises no structure.
        if target.blueprint_id == "wall" || target.wall_box.is_some() {
            return;
        }
        let beacon = match holder {
            Holder::Site(site) => Some((site.x, site.y)),
            Holder::Visited(reference) => arc::beacon(Some(reference), self.scope),
            Holder::Unnamed => None,
        };
        let column = match arc::anchor(target.anchor.as_ref(), self.scope, self.limits) {
            // A voxel on the map, or `on` a feature named by its id.
            Some((column, _)) => Some(column),
            // A pick or a description: the Push picks the column. A target
            // with no anchor is `E0101`'s, and an off-map one `E0402`'s.
            None if arc::picked(target.anchor.as_ref()) => None,
            None => return,
        };
        self.raises.push(Raise {
            column,
            beacon,
            // A target's row is its step's: it is bought after the visit.
            place: arc::step_in_route(at).map(|step| (step, usize::MAX)),
            at_once: false,
        });
    }
}

/// Whose structures and targets a recycle row is judged against.
#[derive(Clone, Copy)]
enum Whose {
    /// The visited beacon, which the snapshot holds as one of the seat's
    /// own live beacons: only what is homed to it.
    Beacon(u32),
    /// A beacon the snapshot does not hold as one of the seat's own (a
    /// selector's, or one this playbook places): it is judged as a
    /// selector's is, and anything of the seat's will do.
    AnyOfTheSeats,
}

/// The id of the seat's own live beacon standing on `column` in the
/// snapshot, when one does.
pub(crate) fn own_beacon_id(snapshot: &Snapshot, seat: u8, (x, y): Column) -> Option<u32> {
    (0..snapshot.beacon_id.len()).find_map(|row| {
        let start = row.checked_mul(3)?;
        let (bx, by) = (
            snapshot.beacon_pos.get(start).copied()?,
            snapshot.beacon_pos.get(start.checked_add(1)?).copied()?,
        );
        let live = snapshot.beacon_free.get(row).copied() == Some(0)
            && snapshot.beacon_hp.get(row).is_some_and(|hp| *hp > 0);
        (live
            && snapshot.beacon_seat.get(row).copied() == Some(seat)
            && Fx::from_raw(bx).floor_voxels() == x
            && Fx::from_raw(by).floor_voxels() == y)
            .then(|| snapshot.beacon_id.get(row).copied())
            .flatten()
    })
}

/// Whether the snapshot's beacon `id` is a live one of `seat`'s.
pub(crate) fn seats_beacon(snapshot: &Snapshot, seat: u8, id: u32) -> bool {
    snapshot
        .beacon_id
        .iter()
        .position(|held| *held == id)
        .is_some_and(|row| {
            snapshot.beacon_seat.get(row).copied() == Some(seat)
                && snapshot.beacon_free.get(row).copied() == Some(0)
                && snapshot.beacon_hp.get(row).is_some_and(|hp| *hp > 0)
        })
}

/// Whether the snapshot shows a live structure of `seat`'s on `column`,
/// homed to the beacon `home` names when it names one, standing or going
/// up, never a ruin.
fn stands(snapshot: &Snapshot, seat: u8, (x, y): Column, home: Whose) -> bool {
    (0..snapshot.structure_kind.len()).any(|row| {
        let Some(start) = row.checked_mul(3) else {
            return false;
        };
        let (Some(sx), Some(sy)) = (
            snapshot.structure_pos.get(start).copied(),
            start
                .checked_add(1)
                .and_then(|at| snapshot.structure_pos.get(at).copied()),
        ) else {
            return false;
        };
        snapshot.structure_seat.get(row).copied() == Some(seat)
            && snapshot.structure_free.get(row).copied() == Some(0)
            && snapshot.structure_ruined_at.get(row).copied() == Some(NOT_RUINED)
            && snapshot.structure_hp.get(row).is_some_and(|hp| *hp > 0)
            && match home {
                Whose::Beacon(home) => snapshot.structure_home.get(row).copied() == Some(home),
                Whose::AnyOfTheSeats => true,
            }
            && Fx::from_raw(sx).floor_voxels() == x
            && Fx::from_raw(sy).floor_voxels() == y
    })
}

/// Whether the snapshot holds a Build target of a structure anchored on
/// `column`, which may raise one during the Push: the beacon's `home`
/// names, or any live beacon's of `seat`'s.
fn waits(snapshot: &Snapshot, seat: u8, (x, y): Column, home: Whose) -> bool {
    let build = TargetKind::Build.id();
    let wall = StructureKind::Wall.id();
    (0..snapshot.target_kind.len()).any(|row| {
        let Some(start) = row.checked_mul(3) else {
            return false;
        };
        let (Some(tx), Some(ty), Some(beacon)) = (
            snapshot.target_at.get(start).copied(),
            start
                .checked_add(1)
                .and_then(|at| snapshot.target_at.get(at).copied()),
            snapshot.target_beacon.get(row).copied(),
        ) else {
            return false;
        };
        snapshot.target_kind.get(row).copied() == Some(build)
            && snapshot.target_blueprint.get(row).copied() != Some(wall)
            && match home {
                Whose::Beacon(home) => beacon == home,
                Whose::AnyOfTheSeats => seats_beacon(snapshot, seat, beacon),
            }
            && Fx::from_raw(tx).floor_voxels() == x
            && Fx::from_raw(ty).floor_voxels() == y
    })
}
