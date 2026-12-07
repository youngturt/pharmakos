// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's arc warnings (S4's slice 1; `docs/design/holdfast.md`,
//! section 13: "The Ledger warns when an arc may cover the seat's own Stakes,
//! seams or route, with a Fix that turns the Sentry").
//!
//! A basic Sentry fires on whatever moves in the quarter it faces, its own
//! seat's units included, so a Sentry whose arc lies over the ground the
//! seat's own units walk is a hazard its player should see before the seal.
//! Four warnings, one of each at most for a facing a Sentry may be left with:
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
//! # Which facings
//!
//! The Ledger does not know what the Push will have built by the time a row
//! runs, so it does not work out the one facing a Sentry ends with. It warns
//! on **every facing a Sentry may be left with**, each on the row that writes
//! it, and lets a row silence another's warning only where the sim is sure to
//! apply it:
//!
//! * **A Sentry that stands**, the seat's own, read from the frozen snapshot
//!   the verifier is handed (one going up among them, a ruin not), is warned
//!   on the facing it has, at the file's root and with no Fix: turning it
//!   takes a visit. That warning is silenced by a row of the route that
//!   re-faces it: an install row's turn on its column, at the beacon it is
//!   homed to (decisions-log item 250), or a Build settings
//!   row whose target is anchored at its voxel (the sim keeps the Sentry and
//!   turns it, decisions-log item 239 (6)). The row is then warned on the
//!   facing it writes. A row of a rule's response re-faces it only if the
//!   rule fires, so it is warned on its own facing and silences nothing.
//!   A `recycle_structure` row of the route on its column, at the beacon it
//!   is homed to, silences it too: the route takes it down (decisions-log
//!   item 249). Each of these rows reaches the Sentry only at a visit to its
//!   home beacon, or one the file leaves to the Push (a selector); a row at
//!   another beacon, one the snapshot places or not, acts on nothing of it
//!   and is not read (decisions-log item 250).
//! * **An `add_build_target` on an anchor a Sentry stands on** is skipped by
//!   the sim (the anchor is claimed) and turns nothing: it is not read. Nor
//!   is any target on a stood column at another height, which the sim never
//!   builds while the Sentry stands there.
//! * **A Sentry this playbook raises**, a `sentry` Build target anchored at a
//!   voxel or `on` a feature named by its id, is warned on the facing the
//!   target writes: it stands that way from the moment it is raised. The
//!   first `add_build_target` on an anchor claims it and a later one is
//!   skipped, as the sim skips it. A described anchor is the sim's to place
//!   and is not read, and a beacon anchor is refused for a Build target
//!   (`E0011`).
//! * **A turn of a Sentry this playbook raises** is warned on its own facing
//!   too, when the row that raises it is in an earlier step of the route (or
//!   either row is in a rule's response): in the same visit the Sentry is not
//!   yet there to turn, and the row fails in the Push (`no_such_machine`); a
//!   turn at a beacon the file names other than the one whose list raises
//!   it is not read either. A turn that names a tower where nothing stands
//!   and nothing is raised is not read.
//!
//! # A Sentry that spares its own seat's units
//!
//! From S4's slice 2 a Sentry may run a rote that challenges, which spares
//! the seat's own units: they answer (`holdfast.md`, sections 4 and 12). A
//! Sentry is read here only when it may fire on them: when a rote its Stake
//! may run, at a grade it may hold, has a card it may act on that fires on
//! what moves in the arc or on a contact that answered. The rotes a Stake may
//! run are the one the frozen snapshot holds there (its basic rote when none
//! is installed) and every rote a row of this playbook installs there; the
//! grade is the snapshot's in force there, or Vouched where a vouch row of
//! this playbook may raise it, which may wake a card (decisions-log item
//! 280). A row at a Stake the file does not name is read at every Stake. A
//! rote whose cards the build cannot read, or that holds none, is read as one
//! that may fire. A rote for another kind of machine is not read. A Sentry
//! whose Stake spares its units on every rote it may run is not warned on, on
//! any facing.
//!
//! Where a Stake's rote now may fire on them and every rote a row installs
//! there spares them, the first row of the route that installs one there by
//! its name splits the Push in two. A facing a row writes at or after it (a
//! turn or a reset at that row or a later one, or a Sentry raised in that
//! step or a later one, which stands only once that visit has ended) runs a
//! sparing rote and is not warned on. A facing that may come first, the one
//! the snapshot shows or one a rule's response writes, is warned on, and the
//! warning says which rote the Sentry may run until that row: the window
//! before it is a real risk.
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
//!   snapshot name: a Mine beacon and a seam, a beacon and its Build site,
//!   one route step's place and the next's. The Ledger holds no pathfinder
//!   and never predicts what will cross an arc (AGENTS.md section 3, rule 2),
//!   so a real walk may cross an arc these legs miss, and miss one they
//!   cross.
//! * **A haul is every live seam whose anchor is within a Mine beacon's
//!   sphere on both axes.** The sim sends a beacon's miners to one seam and
//!   judges its whole patch, which the snapshot's fact table does not hold,
//!   so a haul may be named that no drone walks. Only the Mine beacons the
//!   snapshot shows are read, not one this playbook places.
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
//! A warning on a Sentry that stands has no row to turn, so it offers to
//! recycle it: a visit to the beacon it is homed to, first in the route,
//! whose `recycle_structure` row names its voxel (decisions-log item 249),
//! when the seat's view names that beacon. It is `MAYBE_INCORRECT` too: the
//! visit costs the walk and the row's time, and the quarter goes unwatched.
//!
//! # Cost
//!
//! A playbook past the size budget (`E0110`) is not read: a Build target
//! costs a size unit and so does a route step, so inside the budget the
//! targets read are at most the budget's and the legs at most the budget's.
//! A turn-only install row costs a unit, as every row does since
//! decisions-log item 254, so the turns read are at most the budget's too;
//! one that names no Sentry costs a lookup and nothing more. A place off the map
//! is `E0402`'s and is not read, and a leg is walked only where it runs
//! beside the Sentry, at most the arc's width in columns.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_proto::gp::v1::{
    BeaconRef, BuildTarget, InterfaceStep, Location, Playbook, Voxel, beacon_ref, feature_ref,
    interface_row, location, step,
};
use pharmakos_proto::json::Json;
use pharmakos_proto::json::grammar::Said;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{NOT_RUINED, QuarterTurns, StructureKind, UnitKind};

use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag, number, patch_add};
use crate::scope::{FeatureKind, Scope};
use crate::strings;
use crate::walk::{self, Holder, Visit};

/// A column of the map, `(x, y)`.
type Column = (i32, i32);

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
    let mut written = Written {
        scope,
        limits,
        targets: Vec::new(),
        turns: Vec::new(),
        sites: Vec::new(),
        recycles: Vec::new(),
        installs: Vec::new(),
        vouches: Vec::new(),
    };
    walk::walk(playbook, &mut written);
    let rotes = match snapshot {
        Ok(snapshot) => written.stake_rotes(snapshot),
        Err(_) => StakeRotes {
            spared: BTreeSet::new(),
            until: BTreeMap::new(),
        },
    };
    let spared = &rotes.spared;
    let mut standing = standing(snapshot, scope, limits);
    let mut facings = written.facings(&mut standing, snapshot.as_ref().ok());
    if let Ok(snapshot) = snapshot {
        written.recycled(&mut standing, snapshot);
    }
    // S4's slice 2: a Sentry whose Stake spares the seat's own units is no
    // hazard to them, on any facing (the module doc).
    facings.retain(|facing| !facing.home.is_some_and(|home| spared.contains(&home)));
    standing.retain(|_, stood| !spared.contains(&stood.home));
    // A facing a row writes once its Stake's sparing rote is installed runs
    // that rote, and every rote installed there after it spares them too.
    facings.retain(|facing| {
        !facing
            .home
            .and_then(|home| rotes.until.get(&home))
            .and_then(|until| until.place)
            .is_some_and(|place| facing.written_from(place))
    });
    let route = playbook
        .declarative
        .as_ref()
        .map(|declarative| declarative.route.len());
    for (column, stood) in &standing {
        if !stood.silenced {
            facings.push(Facing {
                column: *column,
                at: Some(stood.at),
                turns: stood.facing,
                home: Some(stood.home),
                source: Source::Standing(
                    route.and_then(|steps| recycle_fix(stood, steps, scope, snapshot)),
                ),
            });
        }
    }
    if facings.is_empty() {
        return;
    }

    let ground = Ground {
        hauls: hauls(scope, &mining_homes(snapshot, scope), limits),
        sites: written.sites,
        cables: crate::network::runs(playbook, scope, limits, snapshot)
            .into_iter()
            .map(|(from, to, near, far)| {
                let leg = Leg {
                    from: (near[0], near[1]),
                    to: (far[0], far[1]),
                };
                (from, to, leg)
            })
            .collect(),
        legs: if limits.sentry_fires_on_own_keybearer() {
            legs(playbook, scope, limits)
        } else {
            Vec::new()
        },
    };
    let range = i64::from(limits.sentry_range_voxels());
    // What a column's four arcs hold is the same for every facing written on
    // it: worked out once a column.
    let mut hazards: BTreeMap<Column, Hazards<'_>> = BTreeMap::new();
    for facing in &facings {
        hazards
            .entry(facing.column)
            .or_insert_with(|| Hazards::of(facing.column, range, scope, &ground))
            .report(facing, &rotes, out);
    }
}

/// One facing a Sentry may be left with.
struct Facing {
    column: Column,
    /// The Sentry's voxel, where the file or the snapshot says one, for the
    /// map.
    at: Option<Voxel>,
    /// 0 to 3: quarter turns clockwise from north.
    turns: u8,
    /// The snapshot id of the Stake the Sentry is homed to, where the
    /// snapshot and the file say which.
    home: Option<u32>,
    /// What says so.
    source: Source,
}

impl Facing {
    /// Whether the Sentry takes this facing only once the row at `place` has
    /// run: a turn or a Build settings row's reset at that row or after it,
    /// or a Sentry a Build target raises in that step or after it, since a
    /// raised Sentry stands only once the visit that writes its target has
    /// ended. A facing the snapshot shows, or one a rule's response writes,
    /// may come first.
    fn written_from(&self, place: Place) -> bool {
        match &self.source {
            Source::Standing(_) => false,
            Source::Raised(at) => row_in_route(at).is_some_and(|(step, _)| step >= place.0),
            Source::Reset(at) | Source::Turned(at) => {
                row_in_route(at).is_some_and(|written| written >= place)
            }
        }
    }
}

/// What a facing was read from.
enum Source {
    /// The snapshot: the Sentry stands, and no row of the route re-faces or
    /// recycles it. With the Fix that recycles it, when the view names its
    /// beacon: the patch's path and the step it adds.
    Standing(Option<(String, Json)>),
    /// A Build target that raises the Sentry: its `rotation_quarter_turns`,
    /// at this JSON Pointer.
    Raised(String),
    /// A Build settings row's target on a Sentry that stands, which the sim
    /// turns: its `rotation_quarter_turns`, at this JSON Pointer.
    Reset(String),
    /// An install row's turn: its `rotation_quarter_turns`, at this JSON
    /// Pointer.
    Turned(String),
}

/// A Sentry the snapshot shows standing.
struct Standing {
    at: Voxel,
    facing: u8,
    /// The snapshot id of the beacon it is homed to.
    home: u32,
    /// A row of the route re-faces or recycles it, so the facing it has is
    /// not one it is left with.
    silenced: bool,
}

/// The seat's own Sentries in the snapshot, by column: standing or going up,
/// never a ruin. A snapshot that does not decode holds none this pass can
/// read (`W0707` says so, at the estimate stage), and a row whose columns do
/// not all hold it is not a Sentry this pass can place.
fn standing(
    snapshot: &Result<Snapshot, SnapshotError>,
    scope: &Scope,
    limits: &Limits,
) -> BTreeMap<Column, Standing> {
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
        let (Some(x), Some(y), Some(z), Some(facing), Some(home)) = (
            snapshot.structure_pos.get(start),
            snapshot.structure_pos.get(start.wrapping_add(1)),
            snapshot.structure_pos.get(start.wrapping_add(2)),
            snapshot.structure_rotation.get(row).copied(),
            snapshot.structure_home.get(row).copied(),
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
            Standing {
                at,
                facing,
                home,
                silenced: false,
            },
        );
    }
    found
}

/// The step of the route a JSON Pointer lies in, from 0, or `None` for a
/// place outside the route (a rule's response).
pub(crate) fn step_in_route(at: &str) -> Option<usize> {
    let rest = at.strip_prefix("/declarative/route/")?;
    let digits = match rest.split_once('/') {
        Some((digits, _)) => digits,
        None => rest,
    };
    digits.parse().ok()
}

/// The place in the route of the row a JSON Pointer lies in (its step and
/// its index among the visit's rows), or `None` for a place outside a
/// route step's rows.
fn row_in_route(at: &str) -> Option<Place> {
    let rest = at.strip_prefix("/declarative/route/")?;
    let (step, rest) = rest.split_once('/')?;
    let rest = rest.strip_prefix("interface/rows/")?;
    let row = match rest.split_once('/') {
        Some((row, _)) => row,
        None => rest,
    };
    Some((step.parse().ok()?, row.parse().ok()?))
}

/// A `sentry` Build target the playbook writes.
struct Target {
    /// The JSON Pointer of its `rotation_quarter_turns`.
    rotation_at: String,
    column: Column,
    /// Its voxel, when it is anchored at one.
    voxel: Option<Voxel>,
    facing: u8,
    /// An `add_build_target` row's, which the sim skips on a claimed anchor;
    /// otherwise a Build settings row's, which rewrites the list.
    added: bool,
    /// The route step it is written in, or `None` in a rule's response.
    step: Option<usize>,
    /// The column of the beacon whose list holds it, when the file names one.
    holder: Option<Column>,
}

/// An install row's turn.
struct Turn {
    /// The JSON Pointer of its `rotation_quarter_turns`.
    rotation_at: String,
    tower: Voxel,
    facing: u8,
    step: Option<usize>,
    /// The column of the beacon its visit names by its handle, when it does.
    beacon: Option<Column>,
}

/// A `recycle_structure` row of the route, on the map.
struct Recycled {
    column: Column,
    /// The column of the beacon its visit names by its handle, when it does.
    beacon: Option<Column>,
}

/// A Build site the playbook writes: its column, and the column of the beacon
/// that holds it, when the file names one.
struct Site {
    column: Column,
    holder: Option<Column>,
}

/// The walk that finds the targets, the turns, the sites and the recycles.
struct Written<'a> {
    scope: &'a Scope,
    limits: &'a Limits,
    targets: Vec<Target>,
    turns: Vec<Turn>,
    sites: Vec<Site>,
    recycles: Vec<Recycled>,
    /// Each Sentry rote a row of this playbook installs.
    installs: Vec<Install>,
    /// The column of each Stake a vouch row of this playbook presses at,
    /// `None` for one whose beacon the file does not name.
    vouches: Vec<Option<Column>>,
}

/// A Sentry rote an install row installs.
struct Install {
    /// The column of the Stake its visit names by its handle, `None` for one
    /// the file does not name.
    beacon: Option<Column>,
    /// Its cards as the sim reads them, or `None` when one cannot be read or
    /// there are none: such a rote is read as one that may fire.
    cards: Option<Vec<pharmakos_sim::rote::Card>>,
    /// Its name, as the file spells it.
    id: String,
    /// Its step of the route and its row in that step's visit, `None` in a
    /// rule's response.
    place: Option<Place>,
}

/// A row's step of the route and its index among that visit's rows, each
/// from 0: the order in which the route runs its rows.
type Place = (usize, usize);

/// The first row that installs a rote sparing the seat's own units at a
/// Stake whose rote now may fire on them.
struct Until {
    /// The rote's name, as the file spells it.
    id: String,
    /// The row's place in the route, `None` in a rule's response.
    place: Option<Place>,
    /// Whether the Stake runs its basic rote until then.
    basic: bool,
}

/// The Stakes whose Sentries spare the seat's own units, and, for a Stake
/// whose rote now may fire on them where every rote a row installs there
/// spares them, the first such row.
struct StakeRotes {
    spared: BTreeSet<u32>,
    until: BTreeMap<u32, Until>,
}

impl StakeRotes {
    /// The warnings' `until` for a facing's Stake: empty where nothing is
    /// said of a later rote.
    fn words(&self, home: Option<u32>) -> Said {
        match home.and_then(|home| self.until.get(&home)) {
            // Steps are numbered from 1 in every message.
            Some(until) => strings::arc_until(
                &until.id,
                until.place.map(|(step, _)| step.wrapping_add(1)),
                until.basic,
            ),
            None => strings::arc_no_until(),
        }
    }
}

impl Written<'_> {
    /// The seat's own Stakes whose Sentries spare its own units, and what
    /// the warnings on the others say of their rotes (the module doc).
    fn stake_rotes(&self, snapshot: &Snapshot) -> StakeRotes {
        use pharmakos_sim::holdfast::Grade;
        let seat = self.scope.seat().raw();
        let id_of = |column: Column| crate::recycle::own_beacon_id(snapshot, seat, column);
        let mut rotes = StakeRotes {
            spared: BTreeSet::new(),
            until: BTreeMap::new(),
        };
        for (row, id) in snapshot.beacon_id.iter().enumerate() {
            if snapshot.beacon_seat.get(row).copied() != Some(seat)
                || snapshot.beacon_free.get(row).copied() != Some(0)
            {
                continue;
            }
            let Some(record) = snapshot.beacon_pressed.get(row).copied() else {
                continue;
            };
            // The join is the view's fact for the Stake (S4's slice 3),
            // which the frozen snapshot does not hold: a derived table.
            let Some(ordinal) = snapshot.beacon_ordinal.get(row).copied() else {
                continue;
            };
            let joined = self
                .scope
                .holdfast(&pharmakos_sim::tables::own_beacon_name(ordinal))
                .joined();
            let here =
                |beacon: Option<Column>| beacon.is_none_or(|column| id_of(column) == Some(*id));
            let mut grade = pharmakos_sim::holdfast::grade_in_force(record, joined);
            // A vouch is the one row that may raise a Stake to a grade that
            // wakes a card firing on the seat's own units; Commissioned wakes
            // only marks (`no_card_that_may_fire_on_its_own_needs_more_than_vouched`).
            // Surety, which raises a guarantor's wards, must be read here
            // when it is built (`holdfast.md`, section 7).
            if self.vouches.iter().any(|vouch| here(*vouch)) {
                grade = grade.max(Grade::Vouched);
            }
            let installs: Vec<&Install> = self
                .installs
                .iter()
                .filter(|install| here(install.beacon))
                .collect();
            let now = installed_cards(snapshot, *id);
            let now_spares = now.as_ref().is_some_and(|cards| {
                spares(
                    if cards.is_empty() {
                        pharmakos_sim::rote::basic(StructureKind::Sentry)
                    } else {
                        cards
                    },
                    grade,
                )
            });
            let installs_spare = installs.iter().all(|install| {
                install
                    .cards
                    .as_ref()
                    .is_some_and(|cards| spares(cards, grade))
            });
            if now_spares && installs_spare {
                rotes.spared.insert(*id);
                continue;
            }
            // The first row that installs a rote at this Stake by its name:
            // the earliest step of the route, then a rule's response.
            let until = (!now_spares && installs_spare)
                .then(|| {
                    installs
                        .iter()
                        .filter(|install| install.beacon.is_some())
                        .min_by_key(|install| (install.place.is_none(), install.place))
                })
                .flatten()
                .map(|install| Until {
                    id: install.id.clone(),
                    place: install.place,
                    basic: now.as_ref().is_some_and(Vec::is_empty),
                });
            if let Some(until) = until {
                rotes.until.insert(*id, until);
            }
        }
        rotes
    }

    /// Whether a row at the beacon `beacon` names (its column, when the file
    /// names it by its handle) reaches a standing Sentry homed to `home`: the
    /// sim's turn, recycle and settings edit act only on a structure homed
    /// to the visited beacon (decisions-log items 249 and 250). A handle the
    /// snapshot places is that beacon, and reaches the Sentry only if it is
    /// its home; a handle the snapshot does not place is no beacon a Sentry
    /// that stands now is homed to, and reaches nothing. A selector, or a
    /// row whose beacon the file does not name, is the Push's to bind and
    /// may be at its home, so it reaches it.
    fn reaches(&self, snapshot: &Snapshot, beacon: Option<Column>, home: u32) -> bool {
        beacon.is_none_or(|beacon| {
            crate::recycle::own_beacon_id(snapshot, self.scope.seat().raw(), beacon) == Some(home)
        })
    }

    /// Mark each standing Sentry a `recycle_structure` row of the route takes
    /// down: one on its column at a beacon that reaches it
    /// ([`Written::reaches`]). A row of a rule's response recycles it only if
    /// the rule fires, and was not collected.
    fn recycled(&self, standing: &mut BTreeMap<Column, Standing>, snapshot: &Snapshot) {
        for recycle in &self.recycles {
            let Some(stood) = standing.get_mut(&recycle.column) else {
                continue;
            };
            if self.reaches(snapshot, recycle.beacon, stood.home) {
                stood.silenced = true;
            }
        }
    }

    /// Every facing the playbook's rows may leave a Sentry with (the module
    /// doc's "Which facings"), marking each standing Sentry a row of the
    /// route re-faces.
    fn facings(
        &self,
        standing: &mut BTreeMap<Column, Standing>,
        snapshot: Option<&Snapshot>,
    ) -> Vec<Facing> {
        let mut facings = Vec::new();
        // The Sentries this playbook raises, by column, and the step that
        // raises each. A seat holds one point target per column, at any
        // height, and its structure stands on the column's ground, so a
        // Sentry is matched by its column and never by the height a row
        // writes (decisions-log item 247).
        // Each is kept with the column of the beacon whose list raises it.
        let mut raised: BTreeMap<Column, (Option<usize>, Option<Column>)> = BTreeMap::new();
        for target in &self.targets {
            // On a standing Sentry's column, at any height: an added target
            // is not written by the sim, and a settings row's carries the
            // Sentry to it and turns it, when the list is its home beacon's.
            // Another beacon's list holds a target the Sentry's building on
            // the column keeps waiting, which turns nothing: it is not read.
            let source = if let Some(stood) = standing.get_mut(&target.column) {
                if target.added
                    || snapshot
                        .is_some_and(|snapshot| !self.reaches(snapshot, target.holder, stood.home))
                {
                    continue;
                }
                if target.step.is_some() {
                    stood.silenced = true;
                }
                Source::Reset(target.rotation_at.clone())
            } else {
                match raised.entry(target.column) {
                    // The column is claimed by an earlier row of this file:
                    // an added target is not written.
                    Entry::Occupied(_) => {
                        if target.added {
                            continue;
                        }
                    }
                    Entry::Vacant(free) => {
                        free.insert((target.step, target.holder));
                    }
                }
                Source::Raised(target.rotation_at.clone())
            };
            let home = match (&source, snapshot) {
                (Source::Reset(_), _) => standing.get(&target.column).map(|stood| stood.home),
                (_, Some(snapshot)) => target.holder.and_then(|holder| {
                    crate::recycle::own_beacon_id(snapshot, self.scope.seat().raw(), holder)
                }),
                (_, None) => None,
            };
            facings.push(Facing {
                column: target.column,
                at: target.voxel,
                turns: target.facing,
                home,
                source,
            });
        }
        // A turn finds its Sentry by its column, whatever height it names,
        // and by the beacon it is homed to, as the sim's turn does
        // (decisions-log items 247 and 250): a turn at a beacon that does not
        // reach a standing Sentry ([`Written::reaches`]) turns nothing there
        // and fails `no_such_machine`, so it is not read; nor is a turn of a
        // Sentry this playbook raises at a beacon the file names other than
        // the one whose list raises it.
        for turn in &self.turns {
            let column = (turn.tower.x, turn.tower.y);
            let (read, at) = match standing.get_mut(&column) {
                Some(stood)
                    if snapshot.is_some_and(|snapshot| {
                        !self.reaches(snapshot, turn.beacon, stood.home)
                    }) =>
                {
                    continue;
                }
                Some(stood) => {
                    if turn.step.is_some() {
                        stood.silenced = true;
                    }
                    (true, stood.at)
                }
                None => match raised.get(&column) {
                    // Raised in an earlier step of the route, or one of the
                    // two rows is in a rule's response.
                    Some((raised_in, holder)) => {
                        let later = match (raised_in, turn.step) {
                            (Some(raised_in), Some(turned_in)) => turned_in > *raised_in,
                            _ => true,
                        };
                        let elsewhere = matches!(
                            (holder, turn.beacon),
                            (Some(holder), Some(visited)) if *holder != visited
                        );
                        (later && !elsewhere, turn.tower)
                    }
                    None => (false, turn.tower),
                },
            };
            if read {
                let home = match (standing.get(&column), snapshot) {
                    (Some(stood), _) => Some(stood.home),
                    (None, Some(snapshot)) => turn.beacon.and_then(|beacon| {
                        crate::recycle::own_beacon_id(snapshot, self.scope.seat().raw(), beacon)
                    }),
                    (None, None) => None,
                };
                facings.push(Facing {
                    column,
                    at: Some(at),
                    turns: turn.facing,
                    home,
                    source: Source::Turned(turn.rotation_at.clone()),
                });
            }
        }
        facings
    }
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
        self.targets.push(Target {
            rotation_at: pointer::child(at, "rotation_quarter_turns"),
            column,
            voxel,
            facing,
            added: at.ends_with("/add_build_target/target"),
            step: step_in_route(at),
            holder,
        });
    }

    fn interface(&mut self, at: &str, interface: &InterfaceStep) {
        let beacon = beacon(interface.beacon.as_ref(), self.scope);
        if step_in_route(at).is_some() {
            for row in &interface.rows {
                if let Some(interface_row::Row::RecycleStructure(recycle)) = row.row.as_ref()
                    && let Some(voxel) = recycle.structure
                    && in_the_map(&voxel, self.limits)
                {
                    self.recycles.push(Recycled {
                        column: (voxel.x, voxel.y),
                        beacon,
                    });
                }
            }
        }
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::InstallRote(install)) = row.row.as_ref() else {
                continue;
            };
            // A rote for another kind of machine is not a Sentry's: the sim
            // and the structure stage refuse it, and it changes nothing a
            // Sentry runs.
            let Some(rote) = install.rote.as_ref().filter(|rote| {
                StructureKind::from_blueprint_id(&rote.machine) == Some(StructureKind::Sentry)
            }) else {
                continue;
            };
            let cards: Option<Vec<pharmakos_sim::rote::Card>> =
                rote.cards.iter().map(crate::semantics::sim_card).collect();
            self.installs.push(Install {
                beacon,
                cards: cards.filter(|cards| !cards.is_empty()),
                id: rote.id.clone(),
                place: row_in_route(&pointer::at(&pointer::child(at, "rows"), index)),
            });
        }
        for row in &interface.rows {
            if let Some(interface_row::Row::Press(press)) = row.row.as_ref()
                && press.kind == i32::from(pharmakos_proto::gp::v1::press_row::Kind::Vouch)
            {
                self.vouches.push(beacon);
            }
        }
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
                &pointer::child(
                    &pointer::at(&pointer::child(at, "rows"), index),
                    "install_rote",
                ),
                "turn",
            );
            self.turns.push(Turn {
                rotation_at: pointer::child(&turn_at, "rotation_quarter_turns"),
                tower,
                facing,
                step: step_in_route(at),
                beacon,
            });
        }
    }
}

/// The cards of the rote the snapshot holds installed at the Stake `home`
/// for its Sentries: empty where none is, so the Stake runs its basic rote,
/// and `None` where one is a card the build cannot read, which is no card it
/// can show spares anything.
fn installed_cards(snapshot: &Snapshot, home: u32) -> Option<Vec<pharmakos_sim::rote::Card>> {
    use pharmakos_sim::rote::{Act, Card, Reading};
    let sentry = StructureKind::Sentry.id();
    // Columns of unequal length are a snapshot no restore takes: a card
    // the zip below would drop may be one that fires.
    let rows = snapshot.rote_beacon.len();
    if [
        snapshot.rote_kind.len(),
        snapshot.rote_reading.len(),
        snapshot.rote_act.len(),
    ]
    .iter()
    .any(|len| *len != rows)
    {
        return None;
    }
    snapshot
        .rote_beacon
        .iter()
        .zip(&snapshot.rote_kind)
        .zip(snapshot.rote_reading.iter().zip(&snapshot.rote_act))
        .filter(|((beacon, kind), _)| **beacon == home && **kind == sentry)
        .map(|(_, (reading, act))| {
            Some(Card {
                when: Reading::from_id(*reading)?,
                act: Act::from_id(*act)?,
            })
        })
        .collect()
}

/// Whether `cards`, at `grade`, hold no card the machine may act on that
/// fires on what moves in the arc or on a contact that answered: the two
/// readings that can name the seat's own units.
fn spares(cards: &[pharmakos_sim::rote::Card], grade: pharmakos_sim::holdfast::Grade) -> bool {
    !cards
        .iter()
        .any(|card| card.needs() <= grade && may_fire_on_its_own(*card))
}

/// Whether a card, acted on, may fire on one of the seat's own units: a
/// card that fires, on a reading that can find one (the sim's
/// `nearest_mover` and `nearest_challenged`; a contact moving unanswered is
/// never the seat's own, and a seat marks none of its own). Written out
/// whole, so a reading or an act the sim adds is decided here before it
/// builds.
fn may_fire_on_its_own(card: pharmakos_sim::rote::Card) -> bool {
    use pharmakos_sim::rote::{Act, Reading};
    let fires = match card.act {
        Act::Fire => true,
        Act::HoldFire | Act::Mark => false,
    };
    let finds_its_own = match card.when {
        Reading::MotionInArc | Reading::MotionInReach | Reading::Answered => true,
        Reading::UnansweredInArc | Reading::UnansweredInReach | Reading::MarkedInRange => false,
    };
    fires && finds_its_own
}

/// Whether a column is on the map.
fn on_the_map((x, y): Column, limits: &Limits) -> bool {
    let [size_x, size_y, _] = limits.map_size();
    x >= 0 && x < size_x && y >= 0 && y < size_y
}

/// Whether a voxel is on the map, height included: what `E0402` asks.
pub(crate) fn in_the_map(voxel: &Voxel, limits: &Limits) -> bool {
    let [_, _, size_z] = limits.map_size();
    on_the_map((voxel.x, voxel.y), limits) && voxel.z >= 0 && voxel.z < size_z
}

/// Whether a Build target is anchored `on` a feature the sim picks: a vent
/// or seam pick, or the feature a covering deploy covers.
pub(crate) fn picked(at: Option<&Location>) -> bool {
    match at.and_then(|at| at.place.as_ref()) {
        Some(location::Place::On(reference)) => matches!(
            reference.r#ref,
            Some(
                feature_ref::Ref::Vent(_)
                    | feature_ref::Ref::Seam(_)
                    | feature_ref::Ref::Covered(_)
            )
        ),
        _ => false,
    }
}

/// The Fix on a standing Sentry's warnings: a visit to the beacon it is homed
/// to, first in a route of `steps` steps, that recycles it. `None` when the
/// seat's view names no beacon of its own where the snapshot's stands.
fn recycle_fix(
    stood: &Standing,
    steps: usize,
    scope: &Scope,
    snapshot: &Result<Snapshot, SnapshotError>,
) -> Option<(String, Json)> {
    let snapshot = snapshot.as_ref().ok()?;
    let row = snapshot.beacon_id.iter().position(|id| *id == stood.home)?;
    let start = row.checked_mul(3)?;
    let column = (
        Fx::from_raw(*snapshot.beacon_pos.get(start)?).floor_voxels(),
        Fx::from_raw(*snapshot.beacon_pos.get(start.checked_add(1)?)?).floor_voxels(),
    );
    let handle = scope
        .own_beacons()
        .find(|known| (known.at.x, known.at.y) == column)?
        .beacon_id
        .clone();
    let voxel = Json::Object(vec![
        ("x".to_owned(), number(stood.at.x)),
        ("y".to_owned(), number(stood.at.y)),
        ("z".to_owned(), number(stood.at.z)),
    ]);
    let step = Json::Object(vec![
        (
            "label".to_owned(),
            Json::String(strings::RECYCLE_SENTRY_LABEL.to_owned()),
        ),
        (
            "interface".to_owned(),
            Json::Object(vec![
                (
                    "beacon".to_owned(),
                    Json::Object(vec![("beacon_id".to_owned(), Json::String(handle))]),
                ),
                (
                    "rows".to_owned(),
                    Json::Array(vec![Json::Object(vec![(
                        "recycle_structure".to_owned(),
                        Json::Object(vec![("structure".to_owned(), voxel)]),
                    )])]),
                ),
            ]),
        ),
    ]);
    // proto3 JSON leaves an empty route out, so a route with no step is
    // added whole.
    Some(if steps == 0 {
        ("/declarative/route".to_owned(), Json::Array(vec![step]))
    } else {
        ("/declarative/route/0".to_owned(), step)
    })
}

/// Where a Build target is anchored, when the file and the snapshot name the
/// column: a voxel on the map, with the voxel, or `on` a feature named by its
/// id, whose height the snapshot does not hold. A description is the sim's to
/// resolve, and a beacon anchor is refused for a Build target.
pub(crate) fn anchor(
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
pub(crate) fn beacon(reference: Option<&BeaconRef>, scope: &Scope) -> Option<Column> {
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

/// The haul between one of the seat's mining beacons and a live seam inside
/// its sphere: the beacon's id, the seam's column and the walk between them.
struct Haul<'a> {
    beacon: &'a str,
    seam: Column,
    leg: Leg,
}

/// The columns of the seat's own beacons a living mining drone of its own is
/// homed to, in the snapshot. The sim mines at a beacon whose writ is Mine
/// **or** that such a drone is homed to (`pharmakos_sim`'s `mining::mines`:
/// the starting drone homed to a Build core keeps earning, item 127 (6)), so
/// a core's haul is a haul like any Mine beacon's. A snapshot that does not
/// decode names none (`W0707` says so).
fn mining_homes(snapshot: &Result<Snapshot, SnapshotError>, scope: &Scope) -> BTreeSet<Column> {
    let mut homes = BTreeSet::new();
    let Ok(snapshot) = snapshot else {
        return homes;
    };
    let seat = scope.seat().raw();
    let drone = UnitKind::MiningDrone.id();
    let mut beacons: BTreeSet<u32> = BTreeSet::new();
    for (row, kind) in snapshot.unit_kind.iter().enumerate() {
        let alive = snapshot.unit_hp.get(row).is_some_and(|hp| *hp > 0);
        if *kind == drone
            && alive
            && snapshot.unit_seat.get(row).copied() == Some(seat)
            && snapshot.unit_free.get(row).copied() == Some(0)
            && let Some(home) = snapshot.unit_home.get(row)
        {
            beacons.insert(*home);
        }
    }
    for (row, id) in snapshot.beacon_id.iter().enumerate() {
        if !beacons.contains(id) || snapshot.beacon_seat.get(row).copied() != Some(seat) {
            continue;
        }
        let Some(start) = row.checked_mul(3) else {
            continue;
        };
        let next = start.checked_add(1);
        if let (Some(x), Some(y)) = (
            snapshot.beacon_pos.get(start),
            next.and_then(|at| snapshot.beacon_pos.get(at)),
        ) {
            homes.insert((
                Fx::from_raw(*x).floor_voxels(),
                Fx::from_raw(*y).floor_voxels(),
            ));
        }
    }
    homes
}

/// Every haul the snapshot may show: each own mining beacon (its mandate is
/// Mine, or one of `miners`' columns) against each live seam whose anchor is within its sphere's radius on both axes, the radius
/// the view holds for the beacon or the rules table's base. The sim tests a
/// seam's whole patch against that square and then its columns' distance,
/// and the fact table holds the anchor alone, so the square is the reading
/// that leaves no seam out for its anchor's place inside it.
fn hauls<'a>(scope: &'a Scope, miners: &BTreeSet<Column>, limits: &Limits) -> Vec<Haul<'a>> {
    let mut hauls = Vec::new();
    for own in scope.own_beacons() {
        let home = (own.at.x, own.at.y);
        let mining = own.mandate == MandateKind::Mine || miners.contains(&home);
        if !mining || !on_the_map(home, limits) {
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
            // Both columns are on the map: the differences are far inside
            // an `i64`.
            let dx = i64::from(seam.0).wrapping_sub(i64::from(home.0));
            let dy = i64::from(seam.1).wrapping_sub(i64::from(home.1));
            if dx.abs() <= radius && dy.abs() <= radius {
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
    // The leg's box against the arc's: a leg that never comes within the
    // range of the Sentry's column on both axes crosses nothing.
    let near = |from: i32, to: i32, centre: i32| {
        let (low, high) = if from <= to { (from, to) } else { (to, from) };
        i64::from(high) >= i64::from(centre).wrapping_sub(range)
            && i64::from(low) <= i64::from(centre).wrapping_add(range)
    };
    if !near(leg.from.0, leg.to.0, at.0) || !near(leg.from.1, leg.to.1, at.1) {
        return 0;
    }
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
    /// Cable runs the seat's Build drones may lay (S4's slice 3): each
    /// cable's two Stakes and the straight line between their columns.
    cables: Vec<(String, String, Leg)>,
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
    /// Build sites, by column, and whether the way to each from the beacon
    /// that holds it was read.
    sites: Vec<(Column, bool, Facings)>,
    /// Route legs, by the step each walks to.
    legs: Vec<(usize, Facings)>,
    /// Cable runs, by their two Stakes.
    cables: Vec<(String, String, Facings)>,
}

impl<'a> Hazards<'a> {
    /// Everything within range of a Sentry on `at`, by facing.
    fn of(at: Column, range: i64, scope: &'a Scope, ground: &Ground<'a>) -> Hazards<'a> {
        let mut hazards = Hazards {
            beacons: Vec::new(),
            hauls: Vec::new(),
            sites: Vec::new(),
            legs: Vec::new(),
            cables: Vec::new(),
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
                hazards
                    .sites
                    .push((site.column, site.holder.is_some(), facings));
            }
        }
        for (step, leg) in &ground.legs {
            let facings = facings_a_leg_crosses(at, range, *leg);
            if facings != 0 {
                hazards.legs.push((*step, facings));
            }
        }
        for (from, to, leg) in &ground.cables {
            let facings = facings_a_leg_crosses(at, range, *leg);
            if facings != 0 {
                hazards.cables.push((from.clone(), to.clone(), facings));
            }
        }
        hazards
    }

    /// The facings that hold any hazard at all.
    fn held(&self) -> Facings {
        let beacons = self.beacons.iter().map(|(_, facings)| *facings);
        let hauls = self.hauls.iter().map(|(_, _, facings)| *facings);
        let sites = self.sites.iter().map(|(_, _, facings)| *facings);
        let legs = self.legs.iter().map(|(_, facings)| *facings);
        let cables = self.cables.iter().map(|(_, _, facings)| *facings);
        beacons
            .chain(hauls)
            .chain(sites)
            .chain(legs)
            .chain(cables)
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

    /// Emit the warnings for one facing, each with the Fix when a row writes
    /// the facing and there is a clear one to turn it to.
    fn report(&self, facing: &Facing, rotes: &StakeRotes, out: &mut Builder) {
        let bit: Facings = 1 << facing.turns;
        let until = rotes.words(facing.home);
        let (path, subject, fix) = match &facing.source {
            Source::Standing(_) => (
                pointer::ROOT.to_owned(),
                strings::arc_standing(facing.column, facing.at, facing.turns),
                None,
            ),
            Source::Raised(at) => (
                at.clone(),
                strings::arc_raised(facing.turns),
                self.clear_facing(facing.turns),
            ),
            Source::Reset(at) => (
                at.clone(),
                strings::arc_reset(facing.turns),
                self.clear_facing(facing.turns),
            ),
            Source::Turned(at) => (
                at.clone(),
                strings::arc_turned(facing.turns),
                self.clear_facing(facing.turns),
            ),
        };
        let warn = |code: &'static str, what: Said, out: &mut Builder| {
            let mut diag = Diag::new(code, path.clone())
                .arg("sentry", &subject)
                .arg("until", &until)
                .arg("what", what);
            if let Some(at) = facing.at {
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
            if let Source::Standing(Some((at, step))) = &facing.source {
                diag = diag.fix(
                    strings::FIX_RECYCLE_SENTRY,
                    patch_add(at, step),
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
            .filter(|(_, _, facings)| facings & bit != 0)
            .map(|(site, way, _)| (*site, *way));
        if let Some((site, way)) = sites.next() {
            warn("W0713", strings::arc_sites(site, way, sites.count()), out);
        }
        let mut cables = self
            .cables
            .iter()
            .filter(|(_, _, facings)| facings & bit != 0);
        if let Some((from, to, _)) = cables.next() {
            warn("W0715", strings::arc_cables(from, to, cables.count()), out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Column, Leg, facings_a_leg_crosses, facings_that_cover, may_fire_on_its_own, row_in_route,
        spares, step_in_route,
    };
    use pharmakos_sim::holdfast::Grade;
    use pharmakos_sim::rote::{Act, Card, Reading};

    const HERE: Column = (100, 100);

    /// Every card the sim can read, by its ids.
    fn every_card() -> Vec<Card> {
        (0..=u8::MAX)
            .filter_map(Reading::from_id)
            .flat_map(|when| {
                (0..=u8::MAX)
                    .filter_map(Act::from_id)
                    .map(move |act| Card { when, act })
            })
            .collect()
    }

    /// A vouch is read as raising a Stake to Vouched and no higher, since
    /// no grade above it wakes a card that may fire on the seat's own units.
    /// A card the sim adds that does fails here first.
    #[test]
    fn no_card_that_may_fire_on_its_own_needs_more_than_vouched() {
        let cards = every_card();
        assert!(cards.len() >= 12, "every reading with every act");
        for card in cards {
            if may_fire_on_its_own(card) {
                assert!(card.needs() <= Grade::Vouched, "{card:?}");
            }
        }
    }

    /// The kin-mark and marking rotes, as `library/rotes` writes their
    /// cards, spare the seat's own units at every grade; the basic rote
    /// spares them at none.
    #[test]
    fn the_kin_and_mark_rotes_spare_their_own_at_every_grade_and_the_basic_at_none() {
        let card = |when, act| Card { when, act };
        let kin = [
            card(Reading::UnansweredInArc, Act::Fire),
            card(Reading::Answered, Act::HoldFire),
        ];
        let mark = [
            card(Reading::UnansweredInArc, Act::Mark),
            card(Reading::UnansweredInArc, Act::Fire),
            card(Reading::MarkedInRange, Act::Fire),
            card(Reading::Answered, Act::HoldFire),
        ];
        for grade in [Grade::Unkeyed, Grade::Vouched, Grade::Commissioned] {
            assert!(spares(&kin, grade), "{grade:?}");
            assert!(spares(&mark, grade), "{grade:?}");
            assert!(
                !spares(&pharmakos_sim::rote::SENTRY_BASIC, grade),
                "{grade:?}"
            );
        }
    }

    /// A row's place is its step and its index among the visit's rows; a
    /// rule's response has none.
    #[test]
    fn a_rows_place_is_its_step_and_its_index() {
        assert_eq!(
            row_in_route("/declarative/route/3/interface/rows/2/install_rote/turn"),
            Some((3, 2))
        );
        assert_eq!(
            row_in_route("/declarative/route/0/interface/rows/11"),
            Some((0, 11))
        );
        assert_eq!(row_in_route("/declarative/route/1/interface"), None);
        assert_eq!(
            row_in_route("/declarative/handlers/0/response/interface/rows/0"),
            None
        );
    }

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

    /// A pointer's route step, and none for a place outside the route.
    #[test]
    fn a_pointer_names_its_step_in_route() {
        assert_eq!(
            step_in_route("/declarative/route/12/interface/rows/2/install_rote/turn"),
            Some(12)
        );
        assert_eq!(step_in_route("/declarative/route/3"), Some(3));
        assert_eq!(
            step_in_route("/declarative/handlers/0/do/0/interface"),
            None
        );
        assert_eq!(step_in_route("/declarative/route/x/interface"), None);
    }
}
