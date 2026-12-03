// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's network checks (S4's slice 3; `docs/design/holdfast.md`,
//! sections 8 and 13): what a playbook leaves of the seat's network, read
//! from the seat's view of its own Stakes, the frozen snapshot's own cables,
//! Build targets and structures, and the rows the playbook writes.
//!
//! * `W0716`: a Stake on the roll, or one a row commissions, that no whole
//!   cable and no cable a Build target lays joins to another Stake on the
//!   roll: it may be set apart, and works as Vouched (a network needs two);
//! * `W0717`: a Stake whose place on the network rests on one cable, so one
//!   cut sets it apart;
//! * `W0718`: a cable to be laid whose run passes under one of the seat's
//!   own buildings, whose footing no edit reaches, so it is never whole
//!   while that building stands.
//!
//! The arc pass reads the same cable runs for `W0715` ([`runs`]), and the
//! semantics stage's `E0520` judges a run's columns as `W0718` does
//! ([`certain`]).
//!
//! # What is certain, and what "may"
//!
//! The Ledger does not step the sim: a cable whole at the frozen tick may be
//! cut in the Push, and one the drones lay may never be finished. So a cable
//! counts as joining when it is whole in the snapshot, or a Build target (the
//! snapshot's or this playbook's) names it; and a Stake counts as on the roll
//! when the view puts it there and no row strikes it, or a row commissions
//! it. Order is not read: a strike and a commission of one Stake leave it on
//! the roll. A commission or a strike at a beacon the file does not name (a
//! selector) may change the roll anywhere, and a snapshot that does not
//! decode holds no cable at all, so `W0716` and `W0717` are then not given.
//!
//! `W0718` says "never", so it is given only where the building stands on the
//! run whichever way it is walked (below). Only the seat's own Stakes,
//! cables and buildings are read: nothing here tells of another seat's.
//!
//! # A run's columns
//!
//! A run is walked from its lower id end (`pharmakos_sim::cable::ends_of`),
//! and a diagonal walked the other way is other columns. The view names
//! Stakes by their handles, which do not sort as their ids do (a freed row is
//! reused), so the ids come from the snapshot; for a Stake the snapshot does
//! not place, the run is walked both ways, and a column is named only when
//! both walks meet one.

use std::collections::{BTreeMap, BTreeSet};

use pharmakos_proto::gp::v1::{
    BeaconRef, BuildTarget, InterfaceStep, Playbook, beacon_ref, interface_row, location, press_row,
};
use pharmakos_proto::json::grammar::{Said, quoted};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{NOT_RUINED, StructureKind, own_beacon_name};

use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag};
use crate::scope::{Ownership, Roll, Scope};
use crate::semantics::{Holding, holding};
use crate::walk::{self, Holder, Visit};

/// A column of the map.
pub(crate) type Column = [i32; 2];

/// A cable the network may carry, by its two Stakes' handles in ascending
/// order.
struct Cable {
    ends: [String; 2],
    /// Whole at the frozen tick.
    whole: bool,
    /// The holding of each Build target that names it, the snapshot's and
    /// this playbook's; `None` for one whose holder the view does not place.
    /// Empty when no target names it.
    holders: Vec<Option<Holding>>,
    /// The first place this playbook writes it: its `cable_to`.
    written: Option<String>,
}

impl Cable {
    /// Whether a Build target names it, so drones may lay it.
    fn targeted(&self) -> bool {
        !self.holders.is_empty()
    }
}

/// A cable target this playbook writes.
struct WrittenCable {
    /// Its two ends' handles, as the file names them.
    near: String,
    far: String,
    /// Its `cable_to`'s pointer.
    at: String,
    /// The holding of the beacon that holds it, when the view places it.
    holding: Option<Holding>,
}

/// What the playbook writes that this pass reads.
struct Written<'s> {
    scope: &'s Scope,
    limits: &'s Limits,
    /// Each commission at a Stake named by its handle, with its row's
    /// pointer.
    commissions: Vec<(String, String)>,
    /// The Stakes a strike row names.
    strikes: BTreeSet<String>,
    /// A commission or a strike at a beacon the file does not name.
    unnamed: bool,
    /// Each cable target, in file order.
    cables: Vec<WrittenCable>,
}

impl<'s> Written<'s> {
    /// What `playbook` writes, each holding read against `scope`.
    fn of(playbook: &Playbook, scope: &'s Scope, limits: &'s Limits) -> Written<'s> {
        let mut written = Written {
            scope,
            limits,
            commissions: Vec::new(),
            strikes: BTreeSet::new(),
            unnamed: false,
            cables: Vec::new(),
        };
        walk::walk(playbook, &mut written);
        written
    }
}

impl Visit for Written<'_> {
    fn interface(&mut self, at: &str, interface: &InterfaceStep) {
        let id = handle(interface.beacon.as_ref());
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::Press(press)) = row.row.as_ref() else {
                continue;
            };
            let commission = press.kind == i32::from(press_row::Kind::Commission);
            let strike = press.kind == i32::from(press_row::Kind::Strike);
            match id {
                None if commission || strike => self.unnamed = true,
                Some(id) if commission => self.commissions.push((
                    id.to_owned(),
                    pointer::child(&pointer::at(&rows_base, index), "press"),
                )),
                Some(id) if strike => {
                    self.strikes.insert(id.to_owned());
                }
                _ => {}
            }
        }
    }

    fn held_target(&mut self, at: &str, target: &BuildTarget, holder: Holder<'_>) {
        if let Some((near, far)) = cable_handles(target) {
            self.cables.push(WrittenCable {
                near: near.to_owned(),
                far: far.to_owned(),
                at: pointer::child(at, "cable_to"),
                holding: holding(self.scope, self.limits, holder),
            });
        }
    }
}

/// A cable target's two ends, as the handles the file names them by, when it
/// names both by handle; any other shape is the structure stage's (`E0519`).
pub(crate) fn cable_handles(target: &BuildTarget) -> Option<(&str, &str)> {
    if StructureKind::from_blueprint_id(&target.blueprint_id) != Some(StructureKind::Cable) {
        return None;
    }
    let near = match target
        .anchor
        .as_ref()
        .and_then(|anchor| anchor.place.as_ref())
    {
        Some(location::Place::BeaconAnchor(anchor)) => handle(Some(anchor))?,
        _ => return None,
    };
    Some((near, handle(target.cable_to.as_ref())?))
}

/// The handle a beacon reference names, when it names one.
fn handle(end: Option<&BeaconRef>) -> Option<&str> {
    match end.and_then(|end| end.r#ref.as_ref()) {
        Some(beacon_ref::Ref::BeaconId(id)) => Some(id.as_str()),
        _ => None,
    }
}

/// The two handles in ascending order.
fn sorted(one: &str, other: &str) -> [String; 2] {
    if one <= other {
        [one.to_owned(), other.to_owned()]
    } else {
        [other.to_owned(), one.to_owned()]
    }
}

/// What this pass reads of the frozen snapshot: the seat's own live Stakes'
/// raw ids by handle, its cables, its cable targets and its live
/// structures' columns.
#[derive(Default)]
struct Frozen {
    /// Whether the snapshot decoded. When it did not, every table below is
    /// empty and says nothing of the seat's network.
    readable: bool,
    ids: BTreeMap<String, u32>,
    /// Each own cable between two live own Stakes: its ends and whether it
    /// was whole when last reported.
    cables: Vec<([String; 2], bool)>,
    /// Each own cable target's ends, and the holding of the Stake that holds
    /// it when the view places that Stake.
    targets: Vec<([String; 2], Option<Holding>)>,
    /// The columns the seat's own live structures stand on.
    structures: BTreeSet<Column>,
}

impl Frozen {
    fn of(snapshot: &Result<Snapshot, SnapshotError>, scope: &Scope, limits: &Limits) -> Frozen {
        let seat = scope.seat().raw();
        let mut frozen = Frozen::default();
        let Ok(snapshot) = snapshot else {
            return frozen;
        };
        frozen.readable = true;
        let mut names: BTreeMap<u32, String> = BTreeMap::new();
        let mut own: BTreeSet<u32> = BTreeSet::new();
        for (row, id) in snapshot.beacon_id.iter().enumerate() {
            if snapshot.beacon_seat.get(row).copied() != Some(seat) {
                continue;
            }
            own.insert(*id);
            let live = snapshot.beacon_free.get(row).copied() == Some(0)
                && snapshot.beacon_hp.get(row).is_some_and(|hp| *hp > 0);
            if let (true, Some(ordinal)) = (live, snapshot.beacon_ordinal.get(row).copied()) {
                let name = own_beacon_name(ordinal);
                names.insert(*id, name.clone());
                frozen.ids.insert(name, *id);
            }
        }
        for (row, owner) in snapshot.cable_seat.iter().enumerate() {
            let (Some(near), Some(far), Some(bits)) = (
                snapshot.cable_near.get(row).and_then(|id| names.get(id)),
                snapshot.cable_far.get(row).and_then(|id| names.get(id)),
                snapshot.cable_bits.get(row).copied(),
            ) else {
                continue;
            };
            if *owner == seat {
                frozen.cables.push((sorted(near, far), bits & 1 != 0));
            }
        }
        for (row, holder) in snapshot.target_beacon.iter().enumerate() {
            let (Some(near), Some(far)) = (
                snapshot
                    .target_cable_near
                    .get(row)
                    .and_then(|id| names.get(id)),
                snapshot
                    .target_cable_far
                    .get(row)
                    .and_then(|id| names.get(id)),
            ) else {
                continue;
            };
            if own.contains(holder) && near != far {
                let held = names
                    .get(holder)
                    .and_then(|name| scope.beacon(name))
                    .filter(|known| known.side == Ownership::Own)
                    .map(|known| Holding::of(scope, limits, known));
                frozen.targets.push((sorted(near, far), held));
            }
        }
        for (row, owner) in snapshot.structure_seat.iter().enumerate() {
            let live = snapshot.structure_free.get(row).copied() == Some(0)
                && snapshot.structure_hp.get(row).is_some_and(|hp| *hp > 0)
                && snapshot.structure_ruined_at.get(row).copied() == Some(NOT_RUINED);
            if *owner == seat
                && live
                && let Some(column) = column_at(&snapshot.structure_pos, row)
            {
                frozen.structures.insert(column);
            }
        }
        frozen
    }

    /// The ways the run between two Stakes is walked: from its lower id
    /// end, when the snapshot places both, and otherwise both ways (the
    /// module doc).
    fn ways(&self, (near, near_at): (&str, Column), (far, far_at): (&str, Column)) -> Vec<Way> {
        match (self.ids.get(near), self.ids.get(far)) {
            (Some(one), Some(other)) if one <= other => vec![(near_at, far_at)],
            (Some(_), Some(_)) => vec![(far_at, near_at)],
            _ => vec![(near_at, far_at), (far_at, near_at)],
        }
    }
}

/// A way to walk a run: from one Stake's column to the other's.
pub(crate) type Way = (Column, Column);

/// The column of the run that `hits` holds for, when every way of walking
/// the run meets one: the first such column of the first way that every
/// other way meets too, or, where the ways share none, the first way's first.
pub(crate) fn certain(ways: &[Way], hits: impl Fn(Column) -> bool) -> Option<Column> {
    let found: Vec<Vec<Column>> = ways
        .iter()
        .map(|&(from, to)| {
            pharmakos_sim::cable::laid_columns(from, to)
                .filter(|column| hits(*column))
                .collect()
        })
        .collect();
    if found.iter().any(Vec::is_empty) {
        return None;
    }
    let (first, others) = found.split_first()?;
    first
        .iter()
        .find(|column| others.iter().all(|other| other.contains(column)))
        .or_else(|| first.first())
        .copied()
}

/// The column of row `row` of a table's positions, three raw `Fx` a row.
fn column_at(positions: &[i32], row: usize) -> Option<Column> {
    let start = row.checked_mul(3)?;
    let x = positions.get(start)?;
    let y = positions.get(start.checked_add(1)?)?;
    Some([
        Fx::from_raw(*x).floor_voxels(),
        Fx::from_raw(*y).floor_voxels(),
    ])
}

/// The seat's own Stakes in its view, by handle: each one's column and
/// whether the view puts it on the roll.
fn own_stakes(scope: &Scope) -> BTreeMap<String, (Column, bool)> {
    scope
        .own_beacons()
        .map(|known| {
            let on_roll = scope.holdfast(&known.beacon_id).roll != Roll::Off;
            (known.beacon_id.clone(), ([known.at.x, known.at.y], on_roll))
        })
        .collect()
}

/// Every cable the seat's network may carry between two of its own Stakes
/// in the view: the snapshot's own cables, and each cable a Build target
/// (the snapshot's or this playbook's) names, once each, in ascending order
/// of their ends.
fn cables(
    stakes: &BTreeMap<String, (Column, bool)>,
    frozen: &Frozen,
    written: &Written<'_>,
) -> Vec<Cable> {
    let mut found: BTreeMap<[String; 2], Cable> = BTreeMap::new();
    let known = |ends: &[String; 2]| {
        ends[0] != ends[1] && stakes.contains_key(&ends[0]) && stakes.contains_key(&ends[1])
    };
    for (ends, whole) in &frozen.cables {
        if known(ends) {
            entry(&mut found, ends).whole = *whole;
        }
    }
    for (ends, held) in &frozen.targets {
        if known(ends) {
            entry(&mut found, ends).holders.push(*held);
        }
    }
    for target in &written.cables {
        let ends = sorted(&target.near, &target.far);
        if !known(&ends) {
            continue;
        }
        let cable = entry(&mut found, &ends);
        cable.holders.push(target.holding);
        if cable.written.is_none() {
            cable.written = Some(target.at.clone());
        }
    }
    found.into_values().collect()
}

/// The cable with these ends, added unread when it is not yet found.
fn entry<'a>(found: &'a mut BTreeMap<[String; 2], Cable>, ends: &[String; 2]) -> &'a mut Cable {
    found.entry(ends.clone()).or_insert_with(|| Cable {
        ends: ends.clone(),
        whole: false,
        holders: Vec::new(),
        written: None,
    })
}

/// The cable runs the seat's Build drones may lay, each by its two Stakes'
/// handles and columns: every cable a Build target names that is not whole
/// at the frozen tick. Read by the arc pass (`W0715`), which judges the
/// straight line between the two columns.
pub(crate) fn runs(
    playbook: &Playbook,
    scope: &Scope,
    limits: &Limits,
    snapshot: &Result<Snapshot, SnapshotError>,
) -> Vec<(String, String, Column, Column)> {
    let stakes = own_stakes(scope);
    let frozen = Frozen::of(snapshot, scope, limits);
    let written = Written::of(playbook, scope, limits);
    cables(&stakes, &frozen, &written)
        .into_iter()
        .filter(|cable| cable.targeted() && !cable.whole)
        .filter_map(|cable| {
            let [near, far] = cable.ends;
            let (near_at, _) = stakes.get(&near)?;
            let (far_at, _) = stakes.get(&far)?;
            let (near_at, far_at) = (*near_at, *far_at);
            Some((near, far, near_at, far_at))
        })
        .collect()
}

/// Run the pass (the module doc). `units` is the playbook's size, which the
/// caller has counted.
pub(crate) fn run(
    playbook: &Playbook,
    scope: &Scope,
    snapshot: &Result<Snapshot, SnapshotError>,
    limits: &Limits,
    units: u32,
    out: &mut Builder,
) {
    if units > limits.size_budget_units() {
        return;
    }
    let stakes = own_stakes(scope);
    let frozen = Frozen::of(snapshot, scope, limits);
    let written = Written::of(playbook, scope, limits);
    let cables = cables(&stakes, &frozen, &written);
    footings(&stakes, &frozen, &cables, out);
    if !frozen.readable || written.unnamed {
        return;
    }
    let commissioned: BTreeSet<&str> = written
        .commissions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let roll: BTreeSet<&str> = stakes
        .iter()
        .filter(|(name, (_, on_roll))| {
            commissioned.contains(name.as_str())
                || (*on_roll && !written.strikes.contains(name.as_str()))
        })
        .map(|(name, _)| name.as_str())
        .collect();
    let edges: Vec<&Cable> = cables
        .iter()
        .filter(|cable| {
            (cable.whole || cable.targeted())
                && roll.contains(cable.ends[0].as_str())
                && roll.contains(cable.ends[1].as_str())
        })
        .collect();
    // How many edges meet a Stake, counted rather than summed.
    let degree = |name: &str| {
        edges
            .iter()
            .filter(|cable| cable.ends.iter().any(|end| end == name))
            .count()
    };
    let commission_at = |name: &str| {
        written
            .commissions
            .iter()
            .find(|(stake, _)| stake == name)
            .map(|(_, at)| at.clone())
    };
    for name in &roll {
        if degree(name) == 0 {
            out.emit(Diag::new("W0716", pointing(commission_at(name))).arg_text("id", name));
        }
    }
    for cable in &edges {
        let [near, far] = &cable.ends;
        let rests = |name: &str| degree(name) == 1;
        let (resting, after) = match (rests(near), rests(far)) {
            (true, true) => (
                pharmakos_proto::said!("`{}` and `{}` rest", quoted(near), quoted(far)),
                "sets both apart, and they work",
            ),
            (true, false) => (
                pharmakos_proto::said!("`{}` rests", quoted(near)),
                "sets it apart, and it works",
            ),
            (false, true) => (
                pharmakos_proto::said!("`{}` rests", quoted(far)),
                "sets it apart, and it works",
            ),
            (false, false) => continue,
        };
        let at = cable
            .written
            .clone()
            .or_else(|| commission_at(near))
            .or_else(|| commission_at(far));
        out.emit(
            Diag::new("W0717", pointing(at))
                .arg("resting", resting)
                .arg_word("after", after)
                .arg_text("from", near)
                .arg_text("to", far),
        );
    }
}

/// Where a warning points: at the row of the file it names, or, for a fact
/// the view or the frozen snapshot holds and no row writes, at the file's
/// root, as the arc pass's warning of a standing Sentry does.
fn pointing(row: Option<String>) -> String {
    row.unwrap_or_else(|| pointer::ROOT.to_owned())
}

/// Every column of the runs of the seat's cables other than the one between
/// `ends`, each walked as [`Frozen::ways`] walks it: a column there may
/// already hold the seat's cable, which the sim counts as laid for any run
/// through it, so a building over it does not keep a run from being whole.
fn other_runs(
    stakes: &BTreeMap<String, (Column, bool)>,
    frozen: &Frozen,
    cables: &[Cable],
    ends: &[String; 2],
) -> BTreeSet<Column> {
    cables
        .iter()
        .filter(|cable| cable.ends != *ends)
        .filter_map(|cable| {
            let [near, far] = &cable.ends;
            let (near_at, _) = stakes.get(near)?;
            let (far_at, _) = stakes.get(far)?;
            Some(frozen.ways((near, *near_at), (far, *far_at)))
        })
        .flatten()
        .flat_map(|(from, to)| pharmakos_sim::cable::laid_columns(from, to))
        .collect()
}

/// `W0718`: a cable to be laid whose run passes under one of the seat's own
/// buildings, the first from the run's start, given where the building
/// stands on the run whichever way it is walked and no other run of the
/// seat's crosses that column. Its own two Stakes' columns are its footings
/// by design and are not in the run.
fn footings(
    stakes: &BTreeMap<String, (Column, bool)>,
    frozen: &Frozen,
    cables: &[Cable],
    out: &mut Builder,
) {
    let mut buildings: BTreeMap<Column, Option<&str>> = BTreeMap::new();
    for (name, (column, _)) in stakes {
        buildings.insert(*column, Some(name.as_str()));
    }
    for column in &frozen.structures {
        buildings.entry(*column).or_insert(None);
    }
    for cable in cables {
        if cable.whole || !cable.targeted() {
            continue;
        }
        let [near, far] = &cable.ends;
        let (Some((near_at, _)), Some((far_at, _))) = (stakes.get(near), stakes.get(far)) else {
            continue;
        };
        let ways = frozen.ways((near, *near_at), (far, *far_at));
        let laid_elsewhere = other_runs(stakes, frozen, cables, &cable.ends);
        let Some(column) = certain(&ways, |column| {
            buildings.contains_key(&column) && !laid_elsewhere.contains(&column)
        }) else {
            continue;
        };
        let Some(building) = buildings.get(&column).copied() else {
            continue;
        };
        let what = match building {
            Some(name) => pharmakos_proto::said!("your Stake `{}`", quoted(name)),
            None => Said::from("one of your structures"),
        };
        out.emit(
            Diag::new("W0718", pointing(cable.written.clone()))
                .arg_text("from", near)
                .arg_text("to", far)
                .arg("what", what)
                .arg("x", column[0])
                .arg("y", column[1]),
        );
    }
}
