// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's arc warnings (S4's slice 1; `docs/design/holdfast.md`,
//! section 13: "The Ledger warns when an arc may cover the seat's own Stakes,
//! seams or route, with a Fix that turns the Sentry").
//!
//! A basic Sentry fires on whatever moves in the quarter it faces, its own
//! seat's units included, so a Sentry whose arc lies over the ground the
//! seat's own units walk is a hazard its player should see before the seal.
//! From M3 every gun runs a rote (decisions-log item 302), and the pass reads
//! each of them (M3's `gun2`; see "Every gun" below). Five warnings, one of
//! each at most for a facing a gun may be left with:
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
//!   walk and work;
//! * `W0715`: a cable run the seat's Build drones may lay crosses the arc
//!   (S4's slice 3).
//!
//! And one note, `I0008`, for a gun whose shell bursts (below).
//!
//! # Every gun
//!
//! The Sentry reads the quarter in front of it out to its gun's range. A gun
//! with no arc reads all the way round (`MotionInReach`), so its danger is a
//! circle: the autocannon's range, the core's gun's
//! (`beacon.core_weapon.range_voxels`) and the mortar's, each widened by its
//! shell's blast (`projectile.splash_radius_voxels`) where its weapon's row
//! gives it a shell, since a shell aimed at the edge of its reach bursts past
//! it. The sim bursts the shell of any weapon whose row has a projectile, so
//! the blast is read from the row and not from the kind: under the shipped
//! rules only the mortar's gun has one, and the sim refuses one on the
//! Sentry's. A gun with no arc has one facing,
//! 0, which no row turns: a turn or a Build settings row's target on its
//! column re-faces nothing and is not read, and it is warned on as it stands.
//! Its own column is inside its reach (the core's own beacon is in its
//! gun's); its own Build site is not, since that is the gun.
//!
//! The guns read are the seat's own Sentries, autocannons and mortars in the
//! snapshot and every one a Build target of this playbook raises, and the
//! core's gun at each of the seat's cores the snapshot places. The core's
//! basic rote holds its fire (decisions-log item 303), so a core's gun is
//! warned on only where a rote that may fire on the seat's own is installed
//! there, by the snapshot or a row.
//!
//! # One list of guns
//!
//! The gun warnings read one list, the seat's guns as the file leaves them:
//! each that stands and that the route does not recycle, and each a Build
//! target raises, one raised in place of a recycled gun among them. The
//! warnings here, `W0513` ([`crate::tampering`]) and the sensing warnings
//! ([`crate::sensing`]) all read it, so none knows of a gun another misses.
//!
//! The rows of the route that take a gun down are the sim's:
//!
//! * a `recycle_structure` row on its column;
//! * the `recycle` of its Stake, which takes its structures and its Build list
//!   along;
//! * a `remove_build_target` row that names the target it stands for;
//! * a Build settings row at its Stake's own name whose list drops that target
//!   or writes another kind on its column. A list with a target of the gun's
//!   kind that the Push places may keep it, so it is not sure to.
//!
//! The last two act on the target a gun stands for: a gun with none, as a
//! `set_mandate` row leaves each of its Stake's, stands through them.
//!
//! A gun the file raises is taken down the same way, by a later row: a
//! `recycle_structure` row only in a later step, since in the same visit
//! nothing stands there yet. The row that takes a gun down frees its column: a
//! target written before it raises nothing, and one that may be written after
//! it, that row's own list among them, raises a gun there. Such a gun is read
//! as any raised gun is: by its own kind and facing, and by the rotes of the
//! Stake whose list holds it. A Stake the file places is a new one, on a
//! recycled Stake's column too, and runs no rote the snapshot shows.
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
//!   A row of the route that takes it down ("One list of guns") takes it off
//!   the list, on every facing (decisions-log item 249). Each of these rows
//!   reaches the Sentry only at a visit to its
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
//! # A gun that spares its own seat's units
//!
//! From S4's slice 2 a gun may run a rote that challenges, which spares
//! the seat's own units: they answer (`holdfast.md`, sections 4 and 12). A
//! gun is read here only when it may fire on them: when a rote its Stake may
//! run for its kind of machine, at a grade it may hold, has a card it may act
//! on that fires on what moves or on a contact that answered. The rotes a
//! Stake may run for a machine are the one the frozen snapshot holds there
//! (its basic rote when none is installed) and every rote for that machine a
//! row of this playbook installs there; the
//! grade is the snapshot's in force there, or Vouched where a vouch row of
//! this playbook may raise it, which may wake a card (decisions-log item
//! 280). A row at a Stake the file does not name is read at every Stake. A
//! rote whose cards the build cannot read, or that holds none, is read as one
//! that may fire. A rote for another kind of machine is not read for this
//! one. A gun whose Stake spares its units on every rote it may run for its
//! machine is not warned on, on any facing.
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
//! # A gun that is stripped
//!
//! From M6 an enemy commander may strip a gun (`docs/design/study.md`,
//! section 3.5): it then runs its kind's basic rote, whatever its Stake
//! installed, until a scan of the Stake or a new install for its kind mends
//! it. The snapshot says which of the seat's own guns are stripped, so such a
//! gun is read on its basic rote until the first row of the route that mends
//! it, and from then on what it may run once mended: the rotes the rows
//! install there, and, where a scan may mend it before one of them replaces
//! it, the rote installed there now. It spares the seat's own units only where
//! both do. Where the basic rote alone is the hazard, the warning says so and
//! names the row that mends it; where the mended gun may fire on them too, the
//! warning is worded as any other gun's, since mending ends nothing. A facing
//! written at or after the row that mends it is read on its Stake's rotes as
//! any other is. Where the Stake's rotes spare the seat's own units and no row
//! mends it, the Fix on a gun that stands is a scan, first in the route, in
//! place of the recycle.
//!
//! # A shell that bursts
//!
//! A gun with a shell spared that way never aims at the seat's own units,
//! but its shell bursts where it lands, and a stranger beside them may draw
//! it onto them (decisions-log item 301 (4)). Such a gun is noted, a step
//! below the warnings, with `I0008`, but only where a rote it may run holds a
//! card that fires and that its machine may act on at the grade read: a gun
//! stood down, or whose firing cards all wait for a grade its Stake may not
//! hold, lands no shell. The note names the first of the seat's beacons, its
//! own structures (the gun's own column apart), hauls, Build sites and cable
//! runs within its reach and its blast, and, under a rules table whose
//! `structures.sentry_fires_on_own_keybearer` is true, the Keybearer's legs:
//! the sim's rule that lands no shell whose blast its own seat's Keybearer
//! could walk into holds only while that row is false (decisions-log items
//! 302 (4) and 304). One note a facing at most, and no Fix, since no rote can
//! aim a shell away from what stands beside its target. A structure is read
//! here and not by the warnings: a card aims only at what moves, and a blast
//! hits what stands.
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
//! A warning carries one Fix at most (`MAX_FIXES`), each `MAYBE_INCORRECT`.
//!
//! A warning on a row that writes a Sentry's facing offers to turn it to the
//! first other facing, clockwise from the one written, whose arc holds none
//! of the hazards, when there is one: the other facing leaves another
//! quarter unwatched, which is the player's to weigh.
//!
//! Where no facing is clear, or the gun has no arc, a warning on a row in a
//! route step's visit offers the gun's kin rote (`<machine>.kin`, as
//! `library/rotes/sentry.kin.jsonc` writes the Sentry's), when the visit
//! names, by its handle, the Stake the snapshot homes the gun to: it
//! challenges first and fires only on what does not answer, so the seat's own
//! are spared; its cards wait for a vouch, and until one the gun holds its
//! fire. It is installed first in that visit when every rote a row installs
//! for that gun at that Stake already spares them; where the one row that
//! does not is the warned row itself (a turn that installs a rote that fires),
//! the Fix puts the kin rote in that row's place. Anywhere else a row would
//! install a rote that fires after the kin rote, and the Fix would change
//! nothing, so none is offered.
//!
//! A warning on a gun that stands has no row to turn, so it offers to
//! recycle it: a visit to the beacon it is homed to, first in the route,
//! whose `recycle_structure` row names its voxel (decisions-log item 249),
//! when the seat's view names that beacon. The visit costs the walk and the
//! row's time, and the ground goes unwatched. A core's gun is no structure
//! and is offered none.
//!
//! # The sensing warnings
//!
//! The guns this pass reads are handed on to [`crate::sensing`] (M7's
//! `sense2a`), with whether the route may leave each a card that fires on a
//! marked place.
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
//! beside the Sentry, at most the arc's width in columns. Each gun reads the
//! rows that may take one down once, so at most the budget's for each.

use std::collections::{BTreeMap, BTreeSet};

use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_proto::gp::v1::{
    BeaconRef, BuildTarget, InterfaceStep, Location, MandateSettings, Playbook, Voxel, beacon_ref,
    feature_ref, interface_row, location, mandate_settings, step,
};
use pharmakos_proto::json::Json;
use pharmakos_proto::json::grammar::Said;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::rote::Machine;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{NOT_RUINED, QuarterTurns, StructureKind, TargetKind, UnitKind};
use pharmakos_sim::targeting::NO_FEATURE;

use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag, number, patch_add};
use crate::scope::{FeatureKind, Scope};
use crate::strings;
use crate::walk::{self, Holder, Visit};

/// A column of the map, `(x, y)`.
pub(crate) type Column = (i32, i32);

/// A gun the Ledger reads, by the machine that runs its rote (M3's `gun2`):
/// the Sentry, the autocannon, the mortar and the core's gun.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Gun {
    Sentry,
    Autocannon,
    Mortar,
    Core,
}

/// Every gun, in the order the pass reads a Stake's rotes.
const GUNS: [Gun; 4] = [Gun::Sentry, Gun::Autocannon, Gun::Mortar, Gun::Core];

impl Gun {
    /// The gun a structure kind is, or `None` for a kind that is no gun.
    /// Written out whole, so a kind the sim adds is decided here.
    const fn of_kind(kind: StructureKind) -> Option<Gun> {
        match kind {
            StructureKind::Sentry => Some(Gun::Sentry),
            StructureKind::Autocannon => Some(Gun::Autocannon),
            StructureKind::Mortar => Some(Gun::Mortar),
            StructureKind::Generator
            | StructureKind::SurveyPost
            | StructureKind::ResonanceSpire
            | StructureKind::Wall
            | StructureKind::Cable
            | StructureKind::ProvingHouse
            | StructureKind::SensorSpire
            | StructureKind::RadioMast => None,
        }
    }

    /// The gun a rote's machine is.
    pub(crate) const fn of_machine(machine: Machine) -> Option<Gun> {
        match machine {
            Machine::Core => Some(Gun::Core),
            Machine::Structure(kind) => Gun::of_kind(kind),
        }
    }

    /// The machine that runs the gun's rote.
    const fn machine(self) -> Machine {
        match self {
            Gun::Sentry => Machine::Structure(StructureKind::Sentry),
            Gun::Autocannon => Machine::Structure(StructureKind::Autocannon),
            Gun::Mortar => Machine::Structure(StructureKind::Mortar),
            Gun::Core => Machine::Core,
        }
    }

    /// How far round where the gun's shell lands its blast reaches, from its
    /// weapon's row, or `None` for a gun that fires no shell (the module
    /// doc's "Every gun").
    const fn blast(self, limits: &Limits) -> Option<i32> {
        match self {
            // The sim's loader refuses a shell on the Sentry's gun: it fires
            // direct.
            Gun::Sentry => None,
            Gun::Autocannon => limits.autocannon_blast_voxels(),
            Gun::Mortar => limits.mortar_blast_voxels(),
            Gun::Core => limits.core_blast_voxels(),
        }
    }

    /// Where the gun may aim: its arc or its reach, its shell's blast apart.
    fn range(self, limits: &Limits) -> Shape {
        match self {
            Gun::Sentry => Shape::Arc(i64::from(limits.sentry_range_voxels())),
            Gun::Autocannon => Shape::Reach(i64::from(limits.autocannon_range_voxels())),
            Gun::Mortar => Shape::Reach(i64::from(limits.mortar_range_voxels())),
            Gun::Core => Shape::Reach(i64::from(limits.core_range_voxels())),
        }
    }

    /// Where the gun may fire, as this pass reads it (the module doc's
    /// "Every gun").
    pub(crate) fn shape(self, limits: &Limits) -> Shape {
        match (self.range(limits), self.blast(limits)) {
            // Two `i32`s: the sum is far inside an `i64`.
            (Shape::Reach(range), Some(blast)) => {
                Shape::Reach(range.wrapping_add(i64::from(blast)))
            }
            (shape, _) => shape,
        }
    }

    /// How high the gun's eye stands above its ground, in voxels (M7's
    /// `sense2a`): a core's gun looks from the key-core.
    pub(crate) const fn eye(self, limits: &Limits) -> i32 {
        match self {
            Gun::Sentry => limits.sentry_eye_voxels(),
            Gun::Autocannon => limits.autocannon_eye_voxels(),
            Gun::Mortar => limits.mortar_eye_voxels(),
            Gun::Core => limits.stake_eye_voxels(),
        }
    }

    /// How far the gun sees, in voxels: a core's gun looks as far as it
    /// reaches (`docs/design/sensing.md`, section 2).
    pub(crate) const fn sight(self, limits: &Limits) -> i32 {
        match self {
            Gun::Sentry => limits.sentry_vision_voxels(),
            Gun::Autocannon => limits.autocannon_vision_voxels(),
            Gun::Mortar => limits.mortar_vision_voxels(),
            Gun::Core => limits.core_range_voxels(),
        }
    }

    /// Whether the gun's shell bursts round where it lands, so that a rote
    /// that never aims at the seat's own may still hit them (`I0008`).
    pub(crate) const fn splashes(self, limits: &Limits) -> bool {
        self.blast(limits).is_some()
    }
}

/// Where a gun may fire: the quarter in front of it out to a range, or every
/// way round it out to a radius.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Shape {
    Arc(i64),
    Reach(i64),
}

impl Shape {
    /// How far from the gun's column it reaches.
    const fn radius(self) -> i64 {
        match self {
            Shape::Arc(radius) | Shape::Reach(radius) => radius,
        }
    }

    /// Every way round, out to the same distance: how a gun whose facing is
    /// not known is read.
    pub(crate) const fn all_round(self) -> Shape {
        Shape::Reach(self.radius())
    }

    /// Whether a gun of this shape on `at`, facing `turns` (0 for a gun with
    /// no arc), may fire on the column `to`.
    pub(crate) fn covers(self, at: Column, turns: u8, to: Column) -> bool {
        facings_that_cover(at, self, to) & (1 << turns) != 0
    }
}

/// A gun of the seat's as the route leaves it (M6's `tamp2`).
pub(crate) struct LeftGun {
    /// The snapshot id of the Stake it is homed to, where the snapshot and
    /// the file say which.
    pub(crate) home: Option<u32>,
    pub(crate) gun: Gun,
    /// Whether it may fire at all, on the rote it may be left with.
    pub(crate) fires: bool,
    column: Column,
    range: Shape,
    turns: u8,
}

impl LeftGun {
    /// Whether it may fire on the column `to`, its shell's blast apart.
    pub(crate) fn covers(&self, to: Column) -> bool {
        self.range.covers(self.column, self.turns, to)
    }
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
    let mut written = Written {
        scope,
        limits,
        targets: Vec::new(),
        turns: Vec::new(),
        sites: Vec::new(),
        changes: Vec::new(),
        stakes_recycled: Vec::new(),
        installs: Vec::new(),
        vouches: Vec::new(),
        commissions: Vec::new(),
        underwrites: Vec::new(),
        scans: Vec::new(),
    };
    walk::walk(playbook, &mut written);
    let rotes = match snapshot {
        Ok(snapshot) => written.stake_rotes(snapshot),
        Err(_) => StakeRotes::default(),
    };
    let mut standing = standing(snapshot, scope, limits);
    let mut facings = written.guns(&mut standing, snapshot.as_ref().ok());
    let route = playbook
        .declarative
        .as_ref()
        .map(|declarative| declarative.route.len());
    for (column, stood) in &standing {
        if !stood.refaced && stood.recycled.is_none() {
            facings.push(Facing {
                column: *column,
                gun: stood.gun,
                at: Some(stood.at),
                turns: stood.facing,
                home: Some(stood.home),
                visit: None,
                stripped: stood.stripped,
                source: Source::Standing(route.and_then(|steps| {
                    standing_fix(stood, steps, scope, snapshot, rotes.mending(stood))
                })),
            });
        }
    }
    if let Ok(snapshot) = snapshot {
        stood_down(scope, snapshot, limits, &facings, &rotes, out);
    }
    let guns = read_guns(&facings, &standing, &rotes);
    crate::sensing::run(playbook, scope, snapshot, limits, &guns, out);
    // S4's slice 2: a gun whose Stake spares the seat's own units is no
    // hazard to them, on any facing; and a facing a row writes once its
    // Stake's sparing rote is installed runs that rote, and every rote
    // installed there after it spares them too (the module doc). Such a gun's
    // cards never aim at the seat's own, but a shell that bursts may still
    // hit them (`I0008`), where a rote it may run fires at all.
    let (spared, facings): (Vec<Facing>, Vec<Facing>) =
        facings.into_iter().partition(|facing| rotes.spares(facing));
    let splashed: Vec<Facing> = spared
        .into_iter()
        .filter(|facing| facing.gun.splashes(limits) && rotes.may_fire(facing))
        .collect();
    if facings.is_empty() && splashed.is_empty() {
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
        structures: if splashed.is_empty() {
            Vec::new()
        } else {
            own_structures(snapshot, scope, limits)
        },
    };
    // What a gun on a column may fire on is the same for every facing
    // written for it there: worked out once a column and a shape.
    let mut hazards: BTreeMap<(Column, Shape), Hazards<'_>> = BTreeMap::new();
    for facing in &facings {
        let shape = facing.gun.shape(limits);
        hazards
            .entry((facing.column, shape))
            .or_insert_with(|| Hazards::of(facing.column, shape, scope, &ground))
            .report(facing, &rotes, limits, out);
    }
    for facing in &splashed {
        let shape = facing.gun.shape(limits);
        hazards
            .entry((facing.column, shape))
            .or_insert_with(|| Hazards::of(facing.column, shape, scope, &ground))
            .splash(facing, limits, out);
    }
}

/// M6's `tamp2`: a Stake whose every gun the route leaves holding its fire,
/// where no gun that fires covers its key-core, from the facings this pass
/// has read ([`crate::tampering::stood_down`]).
fn stood_down(
    scope: &Scope,
    snapshot: &Snapshot,
    limits: &Limits,
    facings: &[Facing],
    rotes: &StakeRotes,
    out: &mut Builder,
) {
    let left: Vec<LeftGun> = facings
        .iter()
        .map(|facing| LeftGun {
            home: facing.home,
            gun: facing.gun,
            fires: rotes.left_firing(facing),
            column: facing.column,
            range: facing.gun.range(limits),
            turns: facing.turns,
        })
        .collect();
    crate::tampering::stood_down(scope, snapshot, &left, &rotes.quiet, out);
}

/// The guns the facings are of, once each and by column, for the sensing
/// warnings ([`crate::sensing`]; M7's `sense2a`): one that stands, where the
/// snapshot has it, and one the file raises, where its target says.
fn read_guns(
    facings: &[Facing],
    standing: &BTreeMap<Column, Standing>,
    rotes: &StakeRotes,
) -> Vec<crate::sensing::ReadGun> {
    let mut guns: BTreeMap<Column, crate::sensing::ReadGun> = BTreeMap::new();
    for facing in facings {
        let stood = standing
            .get(&facing.column)
            .filter(|stood| stood.recycled.is_none());
        let (at, raised) = match (&facing.source, stood) {
            (Source::Raised(at), _) => (
                facing.at,
                Some(match at.strip_suffix("/rotation_quarter_turns") {
                    Some(target) => target.to_owned(),
                    None => at.clone(),
                }),
            ),
            (_, Some(stood)) => (Some(stood.at), None),
            // A turn of a gun the file raises, whose own target is read
            // before any turn.
            (_, None) => continue,
        };
        guns.entry(facing.column)
            .or_insert_with(|| crate::sensing::ReadGun {
                gun: facing.gun,
                column: facing.column,
                at,
                raised,
                fires_on_marks: rotes.left_on_marks(facing),
            });
    }
    guns.into_values().collect()
}

/// One facing a gun may be left with. A gun with no arc has one, 0: it fires
/// every way round.
struct Facing {
    column: Column,
    gun: Gun,
    /// The gun's voxel, where the file or the snapshot says one, for the
    /// map.
    at: Option<Voxel>,
    /// 0 to 3: quarter turns clockwise from north.
    turns: u8,
    /// The snapshot id of the Stake the gun is homed to, where the snapshot
    /// and the file say which.
    home: Option<u32>,
    /// The snapshot id of the Stake the visit of the row that writes this
    /// facing names by its handle, where the snapshot places it: `None` for a
    /// facing the snapshot shows, a row of a selector's visit or one at a
    /// Stake the snapshot does not place. The kin rote's Fix lands at that
    /// visit, so it is offered only where this is the gun's home.
    visit: Option<u32>,
    /// The gun stands and is stripped in the snapshot (M6).
    stripped: bool,
    /// What says so.
    source: Source,
}

impl Facing {
    /// Whether the gun takes this facing only once the row at `place` has
    /// run: a turn or a Build settings row's reset at that row or after it,
    /// or a gun a Build target raises in that step or after it, since a
    /// raised gun stands only once the visit that writes its target has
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
    /// The snapshot: the gun stands, and no row of the route re-faces or
    /// recycles it. With the Fix that takes the hazard away, when the view
    /// names its beacon ([`standing_fix`]).
    Standing(Option<StandingFix>),
    /// A Build target that raises the gun: a Sentry's
    /// `rotation_quarter_turns`, or the target of a gun with no arc, at this
    /// JSON Pointer.
    Raised(String),
    /// A Build settings row's target on a Sentry that stands, which the sim
    /// turns: its `rotation_quarter_turns`, at this JSON Pointer.
    Reset(String),
    /// An install row's turn: its `rotation_quarter_turns`, at this JSON
    /// Pointer.
    Turned(String),
}

/// The Fix on a standing gun's warnings: its title, the patch's path and the
/// step the patch adds there.
struct StandingFix {
    title: &'static str,
    at: String,
    step: Json,
}

/// A gun the snapshot shows standing: a Sentry, an autocannon or a mortar,
/// or a core.
struct Standing {
    gun: Gun,
    at: Voxel,
    /// 0 to 3 for a Sentry; 0 for a gun with no arc.
    facing: u8,
    /// The snapshot id of the beacon it is homed to.
    home: u32,
    /// It is stripped (M6): it runs its kind's basic rote, whatever its
    /// Stake installed, until a scan or a new install mends it.
    stripped: bool,
    /// A row of the route re-faces it, so the facing it has is not one it is
    /// left with.
    refaced: bool,
    /// The Build target it stands for, `None` where it stands for none.
    link: Option<Link>,
    /// The first row of the route that takes it down, on its own or with its
    /// Stake.
    recycled: Option<Down>,
}

/// The seat's own guns in the snapshot, by column: each Sentry, autocannon
/// and mortar standing or going up, never a ruin, and each core of the seat
/// the view names. A snapshot that does not decode holds none this pass can
/// read (`W0707` says so, at the estimate stage), and a row whose columns do
/// not all hold it is not a gun this pass can place.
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
    for core in scope.own_beacons().filter(|own| own.is_core) {
        let column = (core.at.x, core.at.y);
        if let Some(home) = crate::recycle::own_beacon_id(snapshot, seat, column)
            && on_the_map(column, limits)
        {
            found.insert(
                column,
                Standing {
                    gun: Gun::Core,
                    at: core.at,
                    facing: 0,
                    home,
                    stripped: snapshot
                        .beacon_id
                        .iter()
                        .position(|id| *id == home)
                        .and_then(|row| snapshot.beacon_stripped.get(row))
                        .is_some_and(|flag| *flag != 0),
                    refaced: false,
                    link: None,
                    recycled: None,
                },
            );
        }
    }
    let links = links(snapshot);
    for (row, kind) in snapshot.structure_kind.iter().enumerate() {
        let free = snapshot.structure_free.get(row).copied();
        let owner = snapshot.structure_seat.get(row).copied();
        let ruined_at = snapshot.structure_ruined_at.get(row).copied();
        let Some(gun) = StructureKind::from_id(*kind).and_then(Gun::of_kind) else {
            continue;
        };
        if owner != Some(seat) || free != Some(0) || ruined_at != Some(NOT_RUINED) {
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
        // A gun with no arc fires every way round, whatever way it faces.
        let facing = if gun == Gun::Sentry { facing } else { 0 };
        found.insert(
            (at.x, at.y),
            Standing {
                gun,
                at,
                facing,
                home,
                stripped: snapshot
                    .structure_stripped
                    .get(row)
                    .is_some_and(|flag| *flag != 0),
                refaced: false,
                link: snapshot
                    .structure_id
                    .get(row)
                    .and_then(|id| links.get(&(home, *id)))
                    .copied(),
                recycled: None,
            },
        );
    }
    found
}

/// The structures that stand for a Build target of their own Stake's in the
/// snapshot, by the Stake's id and the structure's.
fn links(snapshot: &Snapshot) -> BTreeMap<(u32, u32), Link> {
    snapshot
        .target_beacon
        .iter()
        .zip(&snapshot.target_kind)
        .zip(snapshot.target_built.iter().zip(&snapshot.target_feature))
        .filter(|((_, kind), _)| **kind == TargetKind::Build.id())
        .map(|((beacon, _), (built, feature))| {
            let link = if *feature == NO_FEATURE {
                Link::Voxel
            } else {
                Link::Feature
            };
            ((*beacon, *built), link)
        })
        .collect()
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

/// Whether what the JSON Pointer `at` writes may be written after the row at
/// `place` has run: a later row of its visit, a later step, or a rule's
/// response, which fires when it fires.
fn may_follow(at: &str, place: Place) -> bool {
    match (row_in_route(at), step_in_route(at)) {
        (Some(written), _) => written > place,
        (None, Some(step)) => step > place.0,
        (None, None) => true,
    }
}

/// A gun's Build target the playbook writes.
struct Target {
    gun: Gun,
    /// Where its warnings sit: a Sentry's `rotation_quarter_turns`, which
    /// the Fix turns, or the target itself for a gun with no arc.
    path: String,
    column: Column,
    /// Its voxel: the one it is anchored at, or a feature's, where the seat
    /// believes the ground stands.
    voxel: Option<Voxel>,
    /// 0 to 3 for a Sentry; 0 for a gun with no arc.
    facing: u8,
    /// An `add_build_target` row's, which the sim skips on a claimed anchor;
    /// otherwise a Build settings row's, which rewrites the list.
    added: bool,
    /// The route step it is written in, or `None` in a rule's response.
    step: Option<usize>,
    /// The Stake whose list holds it.
    holder: Home,
    /// How it names its place.
    link: Link,
}

/// The Stake whose list holds a target the file writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Home {
    /// The Stake a visit names by its handle, on this column.
    Named(Column),
    /// A Stake this playbook places, which no row of it can name: never one
    /// the snapshot holds, though it may stand on the column of one the route
    /// has recycled.
    New,
    /// One the file does not name.
    Unnamed,
}

impl Home {
    /// Whether a row at the beacon on `row`'s column acts on what this Stake
    /// holds, as [`Written::reaches`] reads it for a gun that stands: a row
    /// whose beacon the file does not name may.
    fn reached_by(self, row: Option<Column>) -> bool {
        row.is_none_or(|row| self == Home::Named(row))
    }
}

/// How the Build target a gun stands for names its place, which is what a
/// `remove_build_target` row finds it by: one at a voxel finds the target on
/// its column, and one `on` a feature only a target bound to that feature.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Link {
    Voxel,
    Feature,
}

/// A row of the route that takes a gun down.
#[derive(Clone, Copy)]
struct Down {
    place: Place,
    /// It is a list, which writes its own targets once it has dropped the old
    /// ones.
    lists: bool,
}

impl Down {
    /// Whether what the JSON Pointer `at` writes may find the gun gone.
    fn before(self, at: &str) -> bool {
        may_follow(at, self.place) || (self.lists && row_in_route(at) == Some(self.place))
    }
}

/// A gun this playbook raises on a column.
struct Claim {
    /// The route step it is raised in, or `None` in a rule's response.
    step: Option<usize>,
    holder: Home,
    gun: Gun,
    /// The first row of the route that takes it down.
    down: Option<Down>,
}

/// The guns this playbook raises, by column, the last the route leaves each
/// with. A seat holds one point target per column, at any height, and its
/// structure stands on the column's ground, so a gun is matched by its column
/// and never by the height a row writes (decisions-log item 247).
type Raised = BTreeMap<Column, Claim>;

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

/// A row of the route that may take a gun down, apart from a Stake's recycle.
struct Change {
    /// The column of the beacon its visit names by its handle, when it does.
    beacon: Option<Column>,
    place: Place,
    what: What,
}

/// What a [`Change`] does.
enum What {
    /// A `recycle_structure` row on this column.
    Recycle(Column),
    /// A `remove_build_target` row, by how it names its target, on this
    /// column.
    Remove(Column, Link),
    /// A Build settings row that writes a list, which recycles what the old
    /// list's dropped targets stand for.
    Edit(Listed),
    /// A `set_mandate` row, which clears the old list and recycles nothing.
    Switch(Listed),
}

/// The point targets a settings row's Build list writes.
#[derive(Default)]
struct Listed {
    /// Each whose column the file says, by its column and its kind's id.
    at: BTreeMap<(Column, u8), Link>,
    /// The kinds, by id, of those the Push places.
    picked: BTreeSet<u8>,
}

impl Listed {
    fn of(settings: &MandateSettings, scope: &Scope, limits: &Limits) -> Listed {
        let mut listed = Listed::default();
        let Some(mandate_settings::Mandate::Build(build)) = settings.mandate.as_ref() else {
            return listed;
        };
        for target in &build.targets {
            let Some(kind) = StructureKind::from_blueprint_id(&target.blueprint_id) else {
                continue;
            };
            match named(target.anchor.as_ref(), scope, limits) {
                Some((column, link)) => {
                    listed.at.entry((column, kind.id())).or_insert(link);
                }
                None => {
                    listed.picked.insert(kind.id());
                }
            }
        }
        listed
    }
}

/// A gun as the rows that may take it down find it ([`Written::taken_down`]).
struct Stood<'a> {
    column: Column,
    gun: Gun,
    /// The target it stands for.
    link: Option<Link>,
    /// The JSON Pointer of the target that raises it, `None` for a gun that
    /// stands now.
    raised: Option<&'a str>,
}

/// A Build site the playbook writes: its column, and the column of the beacon
/// that holds it, when the file names one.
struct Site {
    column: Column,
    holder: Option<Column>,
}

/// The walk that finds the targets, the turns, the sites and the rows that
/// take a gun down.
struct Written<'a> {
    scope: &'a Scope,
    limits: &'a Limits,
    targets: Vec<Target>,
    turns: Vec<Turn>,
    sites: Vec<Site>,
    /// The rows that may take a gun down, in the route's order.
    changes: Vec<Change>,
    /// The column of each Stake a `recycle` row of the route takes down at
    /// its own name, and the row's place.
    stakes_recycled: Vec<(Column, Place)>,
    /// Each gun's rote a row of this playbook installs.
    installs: Vec<Install>,
    /// The column of each Stake a vouch row of this playbook presses at,
    /// `None` for one whose beacon the file does not name.
    vouches: Vec<Option<Column>>,
    /// The column of each Stake a commission row of this playbook presses
    /// at, as [`Arc::vouches`] holds a vouch's.
    commissions: Vec<Option<Column>>,
    /// The column of each Stake an underwrite row of this playbook names by
    /// its handle: one at a selector names no guarantor, as the Ledger's
    /// surety check reads it (`W0510`).
    underwrites: Vec<Column>,
    /// Each scan a row of this playbook presses (M6): the column of its
    /// Stake, `None` for one the file does not name, and its row's place,
    /// `None` in a rule's response.
    scans: Vec<(Option<Column>, Option<Place>)>,
}

/// A gun's rote an install row installs.
struct Install {
    /// The gun whose machines run it.
    gun: Gun,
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
    /// The JSON Pointer of its row's `rote`.
    rote_at: String,
}

impl Install {
    /// Whether the rote may fire at all at `grade`: one whose cards cannot be
    /// read is read as one that may.
    fn fires(&self, grade: pharmakos_sim::holdfast::Grade) -> bool {
        self.cards
            .as_ref()
            .is_none_or(|cards| fires(self.gun.machine(), cards, grade))
    }

    /// Whether it is a row of the route at a Stake the file names.
    const fn sure(&self) -> bool {
        self.beacon.is_some() && self.place.is_some()
    }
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

/// Whether a gun at a Stake may fire at all, at the grade read: on its rote
/// now (its basic rote where none is installed), and on a rote a row of this
/// playbook installs there for it. A rote whose cards the build cannot read
/// is read as one that may.
#[derive(Clone, Copy)]
struct Firing {
    now: bool,
    installs: bool,
    /// On the rote its Stake may be left with once the route has run: the
    /// last one a row of the route installs at the Stake's own name, or the
    /// one it runs now where none does; or one a rule's response, or a row at
    /// a Stake the file does not name, may install (M6's `tamp2`).
    left: bool,
}

/// What some rotes do at a Stake's grade: whether they all spare the seat's
/// own units, and whether any may fire at all.
#[derive(Clone, Copy)]
struct Reads {
    spares: bool,
    fires: bool,
}

/// What a stripped gun runs (M6; `docs/design/study.md`, section 3.5): its
/// basic rote, and what it may run once mended; and the first row of the route
/// that mends it: a scan of its Stake, or a rote installed there for its kind,
/// at the Stake's name.
#[derive(Clone, Copy)]
struct Raw {
    basic: Reads,
    after: Reads,
    mend: Option<Place>,
}

impl Raw {
    /// Whether it spares the seat's own units, stripped and mended alike.
    const fn spares(self) -> bool {
        self.basic.spares && self.after.spares
    }

    /// Whether it may fire at all, stripped or mended.
    const fn fires(self) -> bool {
        self.basic.fires || self.after.fires
    }
}

/// The Stakes, each with a gun, whose guns of that kind spare the seat's own
/// units, and, for a Stake and a gun whose rote now may fire on them where
/// every rote a row installs there for that gun spares them, the first such
/// row; for every Stake and gun, whether it may fire at all, and the rotes a
/// row installs there that may fire on the seat's own, by the JSON Pointer of
/// the row's `rote`.
#[derive(Default)]
struct StakeRotes {
    spared: BTreeSet<(u32, Gun)>,
    until: BTreeMap<(u32, Gun), Until>,
    firing: BTreeMap<(u32, Gun), Firing>,
    /// The Stakes and guns a rote they may be left with, read as
    /// [`Firing::left`] reads them, holds a card that fires on a marked place
    /// for (M7's `sense2a`). A rote whose cards the build cannot read shows
    /// none.
    on_marks: BTreeSet<(u32, Gun)>,
    unspared: BTreeMap<(u32, Gun), Vec<String>>,
    raw: BTreeMap<(u32, Gun), Raw>,
    /// The last rote a row of the route installs at each Stake for each gun,
    /// where it never fires there, by the JSON Pointer of the row's `rote`.
    quiet: BTreeMap<(u32, Gun), String>,
}

impl StakeRotes {
    /// What a facing's gun runs while it is stripped, where it is and no row
    /// that mends it comes first.
    fn raw(&self, facing: &Facing) -> Option<Raw> {
        if !facing.stripped {
            return None;
        }
        let raw = self.raw.get(&(facing.home?, facing.gun))?;
        match raw.mend {
            Some(place) if facing.written_from(place) => None,
            Some(_) | None => Some(*raw),
        }
    }

    /// What would mend a standing gun, for the Fix on its warnings.
    fn mending(&self, stood: &Standing) -> Mending {
        let key = (stood.home, stood.gun);
        match self.raw.get(&key).filter(|_| stood.stripped) {
            Some(raw) if raw.mend.is_some() && raw.after.spares => Mending::Planned,
            Some(raw) if raw.mend.is_none() && self.spared.contains(&key) => Mending::WouldSpare,
            Some(_) | None => Mending::NotStripped,
        }
    }

    /// Whether a facing's gun may fire at all once the route has run (M6's
    /// `tamp2`, the stood-down Stakes). A gun at no Stake this pass read is
    /// read as one that may.
    fn left_firing(&self, facing: &Facing) -> bool {
        if let Some(raw) = self.raw(facing).filter(|raw| raw.mend.is_none()) {
            return raw.fires();
        }
        facing
            .home
            .and_then(|home| self.firing.get(&(home, facing.gun)))
            .is_none_or(|firing| firing.left)
    }

    /// Whether a facing's gun may be left with a card that fires on a marked
    /// place (M7's `sense2a`): never one stripped that no row mends, whose
    /// basic rote holds none, nor a gun at no Stake this pass read, whose
    /// rote is not known.
    fn left_on_marks(&self, facing: &Facing) -> bool {
        if self.raw(facing).is_some_and(|raw| raw.mend.is_none()) {
            return fires_on_marks(
                facing.gun.machine(),
                facing.gun.machine().basic(),
                pharmakos_sim::holdfast::Grade::Commissioned,
            );
        }
        facing
            .home
            .is_some_and(|home| self.on_marks.contains(&(home, facing.gun)))
    }

    /// Whether a facing runs only rotes that spare the seat's own units: its
    /// Stake's every rote does, or the facing is written once the row that
    /// installs the first sparing rote there has run (the module doc).
    fn spares(&self, facing: &Facing) -> bool {
        if let Some(raw) = self.raw(facing) {
            return raw.spares();
        }
        facing.home.is_some_and(|home| {
            let key = (home, facing.gun);
            self.spared.contains(&key)
                || self
                    .until
                    .get(&key)
                    .and_then(|until| until.place)
                    .is_some_and(|place| facing.written_from(place))
        })
    }

    /// Whether a facing [`StakeRotes::spares`] reads as sparing may still
    /// fire at all: on its Stake's rote now or a rote a row installs, or,
    /// for a facing written once the first sparing rote is installed, on a
    /// rote a row installs. A facing with no Stake, or a Stake this pass did
    /// not read, is read as one that may: the note is the safer reading.
    fn may_fire(&self, facing: &Facing) -> bool {
        if let Some(raw) = self.raw(facing) {
            return raw.fires();
        }
        let Some(home) = facing.home else {
            return true;
        };
        let key = (home, facing.gun);
        let Some(firing) = self.firing.get(&key) else {
            return true;
        };
        if self.spared.contains(&key) {
            firing.now || firing.installs
        } else {
            firing.installs
        }
    }

    /// The warnings' `until` for a facing's Stake and gun: empty where
    /// nothing is said of a later rote.
    fn words(&self, facing: &Facing) -> Said {
        // Only where mending it ends the hazard is the strip what is said.
        if let Some(raw) = self.raw(facing) {
            let ends = match raw.mend {
                Some(_) => raw.after.spares,
                None => facing
                    .home
                    .is_some_and(|home| self.spared.contains(&(home, facing.gun))),
            };
            if ends {
                // Steps are numbered from 1 in every message.
                return strings::arc_stripped(raw.mend.map(|(step, _)| step.wrapping_add(1)));
            }
        }
        match facing
            .home
            .and_then(|home| self.until.get(&(home, facing.gun)))
        {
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

/// How a standing gun's Fix reads its mending ([`StakeRotes::mending`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mending {
    /// It is not stripped, or mending it would leave it a rote that may fire
    /// on the seat's own all the same.
    NotStripped,
    /// It is stripped, and a row of the route mends it, after which it spares
    /// the seat's own units.
    Planned,
    /// It is stripped, no row mends it, and mended it would spare the seat's
    /// own units.
    WouldSpare,
}

impl Written<'_> {
    /// The first row of the route that mends the guns of kind `gun` at the
    /// Stake `id`, at the Stake's own name: a scan of it, or a rote installed
    /// there for that kind.
    fn mend(&self, installs: &[&Install], here: impl Fn(Column) -> bool) -> Option<Place> {
        let installed = installs
            .iter()
            .filter(|install| install.beacon.is_some())
            .filter_map(|install| install.place);
        let scanned = self
            .scans
            .iter()
            .filter(|(beacon, _)| beacon.is_some_and(&here))
            .filter_map(|(_, place)| *place);
        installed.chain(scanned).min()
    }

    /// What a stripped gun of a kind at the Stake `id` may run once it is
    /// mended (the module doc's "A gun that is stripped"): a rote a row
    /// installs, and the one installed there now (`now`) where a scan may mend
    /// it before a row of the route at the Stake's own name replaces that
    /// rote.
    fn once_mended(
        &self,
        snapshot: &Snapshot,
        id: u32,
        installs: &[&Install],
        now: Reads,
        installed: Reads,
    ) -> Reads {
        let replaced = installs
            .iter()
            .filter(|install| install.sure())
            .filter_map(|install| install.place)
            .min();
        let scanned = self.scans.iter().any(|(beacon, place)| {
            self.reaches(snapshot, *beacon, id)
                && match (place, replaced) {
                    (Some(scan), Some(replaced)) => *scan < replaced,
                    (Some(_), None) | (None, _) => true,
                }
        });
        Reads {
            spares: installed.spares && (!scanned || now.spares),
            fires: installed.fires || (scanned && now.fires),
        }
    }

    /// Whether an underwrite of this playbook may cover the Stake `stake`, as
    /// the Ledger's surety check reads one (`W0510`): at a Stake the file
    /// names, vouched by hand now or by a row where the Ledger has entered it,
    /// whose holding takes this one's place, entered too.
    fn may_be_warded(&self, stake: &str) -> bool {
        let enters = |id: &str| self.scope.holdfast(id).entered || self.scope.enters_at_once();
        let Some(known) = self.scope.beacon(stake).filter(|_| enters(stake)) else {
            return false;
        };
        self.scope.own_beacons().any(|guarantor| {
            let column = (guarantor.at.x, guarantor.at.y);
            let id = guarantor.beacon_id.as_str();
            id != stake
                && self.underwrites.contains(&column)
                && (self.scope.holdfast(id).vouched
                    || (enters(id)
                        && self
                            .vouches
                            .iter()
                            .any(|vouch| vouch.is_none_or(|at| at == column))))
                && crate::semantics::holding_takes(self.scope, self.limits, guarantor, known)
        })
    }

    /// The seat's own Stakes whose guns of each kind spare its own units,
    /// and what the warnings on the others say of their rotes (the module
    /// doc).
    fn stake_rotes(&self, snapshot: &Snapshot) -> StakeRotes {
        let seat = self.scope.seat().raw();
        let mut rotes = StakeRotes::default();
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
            let name = pharmakos_sim::tables::own_beacon_name(ordinal);
            let facts = self.scope.holdfast(&name);
            let grade = self.grade_read(snapshot, *id, record, facts);
            // What it is left with counts the surety this playbook plans,
            // which may wake a card that fires; the warnings on the seat's own
            // units leave that to the surety check ([`Written::grade_read`]).
            let left = if self.may_be_warded(&name) {
                grade.max(pharmakos_sim::holdfast::grade_in_force(
                    record,
                    facts.joined(),
                    true,
                ))
            } else {
                grade
            };
            for gun in GUNS {
                self.gun_rotes(snapshot, *id, gun, [grade, left], &mut rotes);
            }
        }
        rotes
    }

    /// The highest grade the Stake `id` may hold this Push, read from its
    /// pressed record, the view's facts for it and this playbook's presses.
    fn grade_read(
        &self,
        snapshot: &Snapshot,
        id: u32,
        record: u8,
        facts: crate::scope::StakeHoldfast,
    ) -> pharmakos_sim::holdfast::Grade {
        use pharmakos_sim::holdfast::Grade;
        let here = |beacon: Option<Column>| self.reaches(snapshot, beacon, id);
        let mut grade =
            pharmakos_sim::holdfast::grade_in_force(record, facts.joined(), facts.warded);
        // A vouch, and a commission at a Stake vouched by hand, are the
        // rows that may raise a Stake to a grade that
        // wakes a card firing on the seat's own units: Commissioned wakes
        // a marks card and a shot that takes a marked contact first (M5).
        // A ward at the frozen tick is read through its facts above; an
        // underwrite this playbook plans is read by the Ledger's surety
        // check (`sur2`; `holdfast.md`, section 7).
        let vouching = self.vouches.iter().any(|vouch| here(*vouch));
        if vouching {
            grade = grade.max(Grade::Vouched);
        }
        let by_hand = vouching || record & pharmakos_sim::holdfast::Pressed::VOUCHED != 0;
        // Whether the commission will find the Stake joined is the
        // network's at run time; a warning reads the higher grade.
        if by_hand && self.commissions.iter().any(|commission| here(*commission)) {
            grade = grade.max(Grade::Commissioned);
        }
        grade
    }

    /// What the guns of kind `gun` at the Stake `id` run now and may run once
    /// a row of this playbook has installed a rote there, at `grade`, and what
    /// the route leaves them, at `left`.
    fn gun_rotes(
        &self,
        snapshot: &Snapshot,
        id: u32,
        gun: Gun,
        [grade, left]: [pharmakos_sim::holdfast::Grade; 2],
        rotes: &mut StakeRotes,
    ) {
        let here = |beacon: Option<Column>| self.reaches(snapshot, beacon, id);
        let machine = gun.machine();
        let installs: Vec<&Install> = self
            .installs
            .iter()
            .filter(|install| install.gun == gun && here(install.beacon))
            .collect();
        let now = installed_cards(snapshot, id, gun);
        let running = now.as_ref().map(|cards| {
            if cards.is_empty() {
                machine.basic()
            } else {
                cards.as_slice()
            }
        });
        let now_spares = running.is_some_and(|cards| spares(machine, cards, grade));
        let unspared: Vec<String> = installs
            .iter()
            .filter(|install| {
                !install
                    .cards
                    .as_ref()
                    .is_some_and(|cards| spares(machine, cards, grade))
            })
            .map(|install| install.rote_at.clone())
            .collect();
        let installs_spare = unspared.is_empty();
        let now_fires = running.is_none_or(|cards| fires(machine, cards, grade));
        let installs_fire = installs.iter().any(|install| install.fires(grade));
        // The last row of the route at the Stake's own name is what it is left
        // with, and a row the Push may run elsewhere or later may replace it.
        let last = installs
            .iter()
            .filter(|install| install.sure())
            .max_by_key(|install| install.place);
        let left_by_name = match last {
            Some(last) => last.fires(left),
            None => running.is_none_or(|cards| fires(machine, cards, left)),
        };
        if may_be_left_on_marks(machine, running, last, &installs, left) {
            rotes.on_marks.insert((id, gun));
        }
        rotes.firing.insert(
            (id, gun),
            Firing {
                now: now_fires,
                installs: installs_fire,
                left: left_by_name
                    || installs
                        .iter()
                        .any(|install| !install.sure() && install.fires(left)),
            },
        );
        let reads = |spares, fires| Reads { spares, fires };
        rotes.raw.insert(
            (id, gun),
            Raw {
                basic: reads(
                    spares(machine, machine.basic(), grade),
                    fires(machine, machine.basic(), grade),
                ),
                after: self.once_mended(
                    snapshot,
                    id,
                    &installs,
                    reads(now_spares, now_fires),
                    reads(installs_spare, installs_fire),
                ),
                mend: self.mend(&installs, |column| here(Some(column))),
            },
        );
        if let Some(quiet) = last.filter(|last| !last.fires(left)) {
            rotes.quiet.insert((id, gun), quiet.rote_at.clone());
        }
        rotes.unspared.insert((id, gun), unspared);
        if now_spares && installs_spare {
            rotes.spared.insert((id, gun));
            return;
        }
        // The first row that installs a rote for this gun at this
        // Stake by its name: the earliest step of the route, then a
        // rule's response.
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
            rotes.until.insert((id, gun), until);
        }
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

    /// The snapshot id of the seat's own Stake on `beacon`, the column of a
    /// beacon a visit names by its handle, where the snapshot places one.
    fn placed(&self, snapshot: Option<&Snapshot>, beacon: Option<Column>) -> Option<u32> {
        let snapshot = snapshot?;
        crate::recycle::own_beacon_id(snapshot, self.scope.seat().raw(), beacon?)
    }

    /// Each of the seat's own Stakes the route recycles at its own name, by
    /// its snapshot id, with the place of the first row that does. The sim
    /// recycles a Stake's structures with it, and its Build list goes too.
    fn gone_stakes(&self, snapshot: &Snapshot) -> BTreeMap<u32, Place> {
        let mut gone = BTreeMap::new();
        // The rows are walked in the route's order, so the first is kept.
        for (column, place) in &self.stakes_recycled {
            if let Some(id) = self.placed(Some(snapshot), Some(*column)) {
                gone.entry(id).or_insert(*place);
            }
        }
        gone
    }

    /// Read the rows of `interface`, a visit of the route's step `step` to the
    /// beacon on `beacon`, that may take a gun down.
    fn take_downs(&mut self, step: usize, beacon: Option<Column>, interface: &InterfaceStep) {
        for (index, row) in interface.rows.iter().enumerate() {
            let place = (step, index);
            let what = match row.row.as_ref() {
                Some(interface_row::Row::RecycleStructure(recycle)) => recycle
                    .structure
                    .filter(|voxel| in_the_map(voxel, self.limits))
                    .map(|voxel| What::Recycle((voxel.x, voxel.y))),
                Some(interface_row::Row::RemoveBuildTarget(remove))
                    if remove.cable_to.is_none() =>
                {
                    named(remove.anchor.as_ref(), self.scope, self.limits)
                        .map(|(column, by)| What::Remove(column, by))
                }
                // A list is written only where the row names a target.
                Some(interface_row::Row::SetMandateSettings(settings)) => writes_a_list(settings)
                    .then(|| What::Edit(Listed::of(settings, self.scope, self.limits))),
                Some(interface_row::Row::SetMandate(settings)) => {
                    Some(What::Switch(Listed::of(settings, self.scope, self.limits)))
                }
                Some(interface_row::Row::Recycle(_)) => {
                    if let Some(beacon) = beacon {
                        self.stakes_recycled.push((beacon, place));
                    }
                    None
                }
                Some(_) | None => None,
            };
            if let Some(what) = what {
                self.changes.push(Change {
                    beacon,
                    place,
                    what,
                });
            }
        }
    }

    /// Mark each standing gun the route takes down (the module doc's "One
    /// list of guns"): one homed to a Stake of `gone`, or one a row takes down
    /// first. A row of a rule's response does only if the rule fires, and was
    /// not collected. The sim recycles a structure, and a core's gun is none:
    /// a row on the core's column takes nothing down there.
    fn recycled(
        &self,
        standing: &mut BTreeMap<Column, Standing>,
        snapshot: &Snapshot,
        gone: &BTreeMap<u32, Place>,
    ) {
        for (column, stood) in standing {
            let with_its_stake = gone.get(&stood.home).map(|place| Down {
                place: *place,
                lists: false,
            });
            let alone = if stood.gun == Gun::Core {
                None
            } else {
                let gun = Stood {
                    column: *column,
                    gun: stood.gun,
                    link: stood.link,
                    raised: None,
                };
                self.taken_down(&gun, |beacon| self.reaches(snapshot, beacon, stood.home))
            };
            stood.recycled = with_its_stake
                .into_iter()
                .chain(alone)
                .min_by_key(|down| down.place);
        }
    }

    /// The first row of the route that takes `gun` down, its Stake's recycle
    /// apart, where `reaches` says whether a visit's beacon reaches it. The
    /// rows are read in order, since a `set_mandate` row leaves the gun
    /// standing for no target, and a list that names it again gives it one.
    fn taken_down(
        &self,
        gun: &Stood<'_>,
        reaches: impl Fn(Option<Column>) -> bool,
    ) -> Option<Down> {
        let Machine::Structure(kind) = gun.gun.machine() else {
            return None;
        };
        let kind = kind.id();
        let mut link = gun.link;
        for change in &self.changes {
            let (follows, stands) = match gun.raised {
                None => (true, true),
                Some(at) => match (row_in_route(at), step_in_route(at)) {
                    (Some(row), _) => (change.place > row, change.place.0 > row.0),
                    (None, Some(step)) => (change.place.0 > step, change.place.0 > step),
                    // A rule may fire after the row, so the gun may be left.
                    (None, None) => return None,
                },
            };
            if !follows || !reaches(change.beacon) {
                continue;
            }
            let down = |lists| {
                Some(Down {
                    place: change.place,
                    lists,
                })
            };
            match &change.what {
                What::Recycle(column) => {
                    if stands && *column == gun.column {
                        return down(false);
                    }
                }
                What::Remove(column, by) => {
                    if *column == gun.column
                        && link.is_some_and(|link| *by == Link::Voxel || link == Link::Feature)
                    {
                        return down(false);
                    }
                }
                // A list at a beacon the file does not name may be another's.
                What::Edit(_) | What::Switch(_) if change.beacon.is_none() => {}
                What::Edit(listed) => match listed.at.get(&(gun.column, kind)) {
                    Some(kept) => link = Some(*kept),
                    None if link.is_some() && !listed.picked.contains(&kind) => return down(true),
                    None => {}
                },
                What::Switch(listed) => {
                    link = listed.at.get(&(gun.column, kind)).copied();
                    // Its target goes before anything is raised for it.
                    if link.is_none() && !stands {
                        return down(true);
                    }
                }
            }
        }
        None
    }

    /// The seat's guns as the file leaves them (the module doc's "One list of
    /// guns"), by every facing its rows may leave each with ("Which facings").
    /// What the route recycles and re-faces is marked in `standing`; a gun
    /// that stands and is neither is the caller's to add, with its Fix.
    fn guns(
        &self,
        standing: &mut BTreeMap<Column, Standing>,
        snapshot: Option<&Snapshot>,
    ) -> Vec<Facing> {
        let gone = match snapshot {
            Some(snapshot) => {
                let gone = self.gone_stakes(snapshot);
                self.recycled(standing, snapshot, &gone);
                gone
            }
            None => BTreeMap::new(),
        };
        let mut facings = Vec::new();
        let mut raised = Raised::new();
        for target in &self.targets {
            let holder = match target.holder {
                Home::Named(column) => self.placed(snapshot, Some(column)),
                Home::New | Home::Unnamed => None,
            };
            // A list that goes with its Stake raises nothing, and claims no
            // column from another Stake's.
            if holder.is_some_and(|holder| gone.contains_key(&holder)) {
                continue;
            }
            let stood = standing.get_mut(&target.column);
            // The gun that stands here goes: a target written before that goes
            // with it.
            if stood
                .as_ref()
                .and_then(|stood| stood.recycled)
                .is_some_and(|down| !down.before(&target.path))
            {
                continue;
            }
            // On a standing Sentry's column, at any height: an added target
            // is not written by the sim, and a settings row's carries the
            // Sentry to it and turns it, when the list is its home beacon's.
            // Another beacon's list holds a target the Sentry's building on
            // the column keeps waiting, which turns nothing: it is not read.
            // On any other gun's column, or a target for another kind on a
            // Sentry's, nothing is turned: it is not read, and the gun that
            // stands there is warned on as it stands.
            let (source, home, stripped) =
                if let Some(stood) = stood.filter(|stood| stood.recycled.is_none()) {
                    if target.added
                        || target.gun != Gun::Sentry
                        || stood.gun != Gun::Sentry
                        || !self.held_at(snapshot, target.holder, stood.home)
                    {
                        continue;
                    }
                    if target.step.is_some() {
                        stood.refaced = true;
                    }
                    let source = Source::Reset(target.path.clone());
                    (source, Some(stood.home), stood.stripped)
                } else {
                    let gun = Stood {
                        column: target.column,
                        gun: target.gun,
                        link: Some(target.link),
                        raised: Some(&target.path),
                    };
                    let down = self.taken_down(&gun, |beacon| target.holder.reached_by(beacon));
                    // An earlier row of this file claims the column until a
                    // row takes its gun down: an added target is not written.
                    let free = raised.get(&target.column).is_none_or(|claim| {
                        claim.down.is_some_and(|down| down.before(&target.path))
                    });
                    if free {
                        raised.insert(
                            target.column,
                            Claim {
                                step: target.step,
                                holder: target.holder,
                                gun: target.gun,
                                down,
                            },
                        );
                    } else if target.added {
                        continue;
                    }
                    if down.is_some() {
                        continue;
                    }
                    (Source::Raised(target.path.clone()), holder, false)
                };
            facings.push(Facing {
                column: target.column,
                gun: target.gun,
                at: target.voxel,
                turns: target.facing,
                home,
                visit: holder,
                stripped,
                source,
            });
        }
        self.turned(standing, snapshot, &gone, &raised, &mut facings);
        facings
    }

    /// Whether a list of the Stake `holder` may be the one the standing gun
    /// homed to `home` is written in.
    fn held_at(&self, snapshot: Option<&Snapshot>, holder: Home, home: u32) -> bool {
        match holder {
            Home::Named(column) => {
                snapshot.is_none_or(|snapshot| self.reaches(snapshot, Some(column), home))
            }
            Home::New => false,
            Home::Unnamed => true,
        }
    }

    /// Every facing the playbook's turns may leave a Sentry with, onto
    /// `facings`. A turn finds its Sentry by its column, whatever height it
    /// names, and by the beacon it is homed to, as the sim's turn does
    /// (decisions-log items 247 and 250): a turn at a beacon that does not
    /// reach a standing Sentry ([`Written::reaches`]) turns nothing there and
    /// fails `no_such_machine`, so it is not read; nor is a turn of a Sentry
    /// this playbook raises at a beacon the file names other than the one
    /// whose list raises it. A turn of a gun with no arc turns nothing it
    /// fires on, and is not read.
    fn turned(
        &self,
        standing: &mut BTreeMap<Column, Standing>,
        snapshot: Option<&Snapshot>,
        gone: &BTreeMap<u32, Place>,
        raised: &Raised,
        facings: &mut Vec<Facing>,
    ) {
        for turn in &self.turns {
            let column = (turn.tower.x, turn.tower.y);
            let recycled = standing.get(&column).and_then(|stood| stood.recycled);
            // It turns the gun the route then recycles.
            if recycled.is_some_and(|down| !down.before(&turn.rotation_at)) {
                continue;
            }
            let stood = standing
                .get_mut(&column)
                .filter(|stood| stood.recycled.is_none());
            let (read, at) = match stood {
                Some(stood)
                    if stood.gun != Gun::Sentry
                        || snapshot.is_some_and(|snapshot| {
                            !self.reaches(snapshot, turn.beacon, stood.home)
                        }) =>
                {
                    continue;
                }
                Some(stood) => {
                    if turn.step.is_some() {
                        stood.refaced = true;
                    }
                    (true, stood.at)
                }
                None => match raised.get(&column) {
                    // Raised in an earlier step of the route, or one of the
                    // two rows is in a rule's response.
                    Some(claim) if claim.gun == Gun::Sentry && claim.down.is_none() => {
                        let later = match (claim.step, turn.step) {
                            (Some(raised_in), Some(turned_in)) => turned_in > raised_in,
                            _ => true,
                        };
                        let here =
                            claim.holder == Home::Unnamed || claim.holder.reached_by(turn.beacon);
                        (later && here, turn.tower)
                    }
                    Some(_) | None => (false, turn.tower),
                },
            };
            if read {
                let visit = self.placed(snapshot, turn.beacon);
                let stood = standing
                    .get(&column)
                    .filter(|stood| stood.recycled.is_none());
                let home = match stood {
                    Some(stood) => Some(stood.home),
                    None => visit,
                };
                // Its gun goes with its Stake.
                if home.is_some_and(|home| gone.contains_key(&home)) {
                    continue;
                }
                facings.push(Facing {
                    column,
                    gun: Gun::Sentry,
                    at: Some(at),
                    turns: turn.facing,
                    home,
                    visit,
                    stripped: stood.is_some_and(|stood| stood.stripped),
                    source: Source::Turned(turn.rotation_at.clone()),
                });
            }
        }
    }
}

impl Visit for Written<'_> {
    fn held_target(&mut self, at: &str, target: &BuildTarget, holder: Holder<'_>) {
        let Some((column, voxel)) = anchor(target.anchor.as_ref(), self.scope, self.limits) else {
            return;
        };
        let from = match holder {
            Holder::Site(site) => Some((site.x, site.y)),
            Holder::Visited(reference) => beacon(Some(reference), self.scope),
            Holder::Unnamed => None,
        }
        .filter(|held| on_the_map(*held, self.limits));
        self.sites.push(Site {
            column,
            holder: from,
        });
        let holder = match (holder, from) {
            (Holder::Site(_), _) => Home::New,
            (Holder::Visited(_), Some(column)) => Home::Named(column),
            (Holder::Visited(_) | Holder::Unnamed, _) => Home::Unnamed,
        };
        let Some(gun) =
            StructureKind::from_blueprint_id(&target.blueprint_id).and_then(Gun::of_kind)
        else {
            return;
        };
        let (facing, path) = if gun == Gun::Sentry {
            // A rotation past three is `E0505`'s, and no facing to read.
            let Ok(facing @ 0..=3) = u8::try_from(target.rotation_quarter_turns) else {
                return;
            };
            (facing, pointer::child(at, "rotation_quarter_turns"))
        } else {
            // A gun with no arc fires every way round, whatever way it faces.
            (0, at.to_owned())
        };
        self.targets.push(Target {
            gun,
            path,
            column,
            voxel,
            facing,
            added: at.ends_with("/add_build_target/target"),
            step: step_in_route(at),
            holder,
            link: link(target.anchor.as_ref()),
        });
    }

    fn interface(&mut self, at: &str, interface: &InterfaceStep) {
        let beacon = beacon(interface.beacon.as_ref(), self.scope);
        if let Some(step) = step_in_route(at) {
            self.take_downs(step, beacon, interface);
        }
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::InstallRote(install)) = row.row.as_ref() else {
                continue;
            };
            // A rote for a machine the build does not name is no gun's: the
            // structure stage refuses it, and it changes nothing a gun runs.
            let Some((rote, gun)) = install.rote.as_ref().and_then(|rote| {
                Machine::from_wire(&rote.machine)
                    .and_then(Gun::of_machine)
                    .map(|gun| (rote, gun))
            }) else {
                continue;
            };
            let cards: Option<Vec<pharmakos_sim::rote::Card>> =
                rote.cards.iter().map(crate::semantics::sim_card).collect();
            let row_at = pointer::at(&pointer::child(at, "rows"), index);
            self.installs.push(Install {
                gun,
                beacon,
                cards: cards.filter(|cards| !cards.is_empty()),
                id: rote.id.clone(),
                place: row_in_route(&row_at),
                rote_at: pointer::child(&pointer::child(&row_at, "install_rote"), "rote"),
            });
        }
        for (index, row) in interface.rows.iter().enumerate() {
            use pharmakos_proto::gp::v1::press_row::Kind;
            let Some(interface_row::Row::Press(press)) = row.row.as_ref() else {
                continue;
            };
            match Kind::try_from(press.kind) {
                Ok(Kind::Vouch) => self.vouches.push(beacon),
                Ok(Kind::Commission) => self.commissions.push(beacon),
                Ok(Kind::Scan) => {
                    let row_at = pointer::at(&pointer::child(at, "rows"), index);
                    self.scans.push((beacon, row_in_route(&row_at)));
                }
                Ok(Kind::Underwrite) => self.underwrites.extend(beacon),
                // A kind that moves no rote and wakes no card, and a kind
                // the enum check refuses.
                Ok(Kind::Strike | Kind::Key | Kind::Unspecified) | Err(_) => {}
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
/// for its guns of one kind: empty where none is, so they run their basic
/// rote, and `None` where one is a card the build cannot read, which is no
/// card it can show spares anything.
fn installed_cards(
    snapshot: &Snapshot,
    home: u32,
    gun: Gun,
) -> Option<Vec<pharmakos_sim::rote::Card>> {
    use pharmakos_sim::rote::{Act, Card, Reading};
    let machine = gun.machine().id();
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
        .filter(|((beacon, kind), _)| **beacon == home && **kind == machine)
        .map(|(_, (reading, act))| {
            Some(Card {
                when: Reading::from_id(*reading)?,
                act: Act::from_id(*act)?,
            })
        })
        .collect()
}

/// Every grade of holdfast, rising.
const GRADES: [pharmakos_sim::holdfast::Grade; 3] = [
    pharmakos_sim::holdfast::Grade::Unkeyed,
    pharmakos_sim::holdfast::Grade::Vouched,
    pharmakos_sim::holdfast::Grade::Commissioned,
];

/// The grades of holdfast in force, rising, at which `rote` spares the
/// seat's own units: at which it holds no card its machine may act on that
/// may fire on one of them, by the one definition the arc warnings read
/// ([`may_fire_on_its_own`]; `gp.api.v1.VocabularyEntry.spares`,
/// decisions-log items 280 and 299 (12)). It says what the cards aim at, not
/// where a shell lands (`I0008` is that). Empty for a rote that holds no card
/// or a card the build cannot read: such a rote is read as one that may
/// fire, as the warnings read it. Empty too for a rote whose machine is no
/// gun, which the Ledger refuses (`E0516`) and which fires on nothing: the
/// list says "fires at every grade" only of a gun's rote, and every machine
/// a rote may name is a gun.
#[must_use]
pub fn rote_spares(rote: &pharmakos_proto::gp::v1::Rote) -> Vec<pharmakos_sim::holdfast::Grade> {
    let Some(machine) =
        Machine::from_wire(&rote.machine).filter(|machine| Gun::of_machine(*machine).is_some())
    else {
        return Vec::new();
    };
    let cards: Option<Vec<pharmakos_sim::rote::Card>> =
        rote.cards.iter().map(crate::semantics::sim_card).collect();
    match cards {
        Some(cards) if !cards.is_empty() => GRADES
            .into_iter()
            .filter(|grade| spares(machine, &cards, *grade))
            .collect(),
        Some(_) | None => Vec::new(),
    }
}

/// Whether `cards`, at `grade`, hold no card the machine may act on that
/// fires on what moves in the arc or on a contact that answered: the two
/// readings that can name the seat's own units. Whether the machine may act
/// on a card is the sim's one lock ([`pharmakos_sim::rote::lock`]: the
/// level, the grade and the alg), which the sim, this pass and the
/// vocabulary all read. Its alg arm is read as held: a card naming an alg
/// its seat does not hold is refused at the seal on its own (`E0526`), and
/// a rote in the library may name any alg (`study.md` section 3.1).
fn spares(
    machine: Machine,
    cards: &[pharmakos_sim::rote::Card],
    grade: pharmakos_sim::holdfast::Grade,
) -> bool {
    !cards.iter().any(|&card| {
        pharmakos_sim::rote::lock(machine, card, grade, pharmakos_sim::rote::Algs::ALL).is_ok()
            && may_fire_on_its_own(card)
    })
}

/// Whether `cards`, at `grade`, hold a card the machine may act on that
/// fires, on anything: a gun whose rote holds none lands no shell. The alg
/// arm is read as held, as [`spares`] reads it.
fn fires(
    machine: Machine,
    cards: &[pharmakos_sim::rote::Card],
    grade: pharmakos_sim::holdfast::Grade,
) -> bool {
    cards.iter().any(|&card| {
        pharmakos_sim::rote::lock(machine, card, grade, pharmakos_sim::rote::Algs::ALL).is_ok()
            && card.act.fires()
    })
}

/// Whether a rote a Stake's guns may be left with fires on a marked place, at
/// `grade`: the last one a row installs there by name, else the one they run
/// now, or one a row the Push may run elsewhere or later installs.
fn may_be_left_on_marks(
    machine: Machine,
    running: Option<&[pharmakos_sim::rote::Card]>,
    last: Option<&&Install>,
    installs: &[&Install],
    grade: pharmakos_sim::holdfast::Grade,
) -> bool {
    let shells = |install: &Install| {
        install
            .cards
            .as_deref()
            .is_some_and(|cards| fires_on_marks(machine, cards, grade))
    };
    let by_name = match last {
        Some(last) => shells(last),
        None => running.is_some_and(|cards| fires_on_marks(machine, cards, grade)),
    };
    by_name
        || installs
            .iter()
            .any(|install| !install.sure() && shells(install))
}

/// Whether `cards`, at `grade`, hold a card the machine may act on that fires
/// on a marked place (M7's `sense2a`). The alg arm is read as held, as
/// [`spares`] reads it.
fn fires_on_marks(
    machine: Machine,
    cards: &[pharmakos_sim::rote::Card],
    grade: pharmakos_sim::holdfast::Grade,
) -> bool {
    cards.iter().any(|&card| {
        card.when == pharmakos_sim::rote::Reading::MarkedInRange
            && card.act.fires()
            && pharmakos_sim::rote::lock(machine, card, grade, pharmakos_sim::rote::Algs::ALL)
                .is_ok()
    })
}

/// Whether a card, acted on, may fire on one of the seat's own units: a
/// card that fires with no check, on a reading that can find one (the sim's
/// `nearest_mover` and `nearest_challenged`; a contact moving unanswered, or
/// a stranger in the holding, is never the seat's own, and a seat marks none
/// of its own). A checked shot never takes one of the seat's own: clear line
/// refuses a contact of its own seat, and clear blast one inside its own
/// blast (M5). Written out whole, so a reading or an act the sim adds is
/// decided here before it builds.
fn may_fire_on_its_own(card: pharmakos_sim::rote::Card) -> bool {
    use pharmakos_sim::rote::{Act, Check, Reading};
    let fires = match card.act {
        Act::Fire(shot) => match shot.check {
            Check::None => true,
            Check::ClearLine | Check::ClearBlast => false,
        },
        Act::HoldFire | Act::Mark => false,
    };
    let finds_its_own = match card.when {
        Reading::MotionInArc | Reading::MotionInReach | Reading::Answered => true,
        Reading::UnansweredInArc
        | Reading::UnansweredInReach
        | Reading::MarkedInRange
        | Reading::StrangerInHolding
        | Reading::UnconfirmedInRange
        | Reading::StructureInSight => false,
    };
    fires && finds_its_own
}

/// Whether a column is on the map.
pub(crate) fn on_the_map((x, y): Column, limits: &Limits) -> bool {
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

/// The Fix on a standing gun's warnings: a visit to the beacon it is homed
/// to, first in a route of `steps` steps. A gun that is stripped, and that
/// mended would spare the seat's own units, is mended there by a scan; any
/// other is recycled. `None` for a core's gun that is not mended, which is no
/// structure to recycle; for a stripped gun the route mends already, which
/// the Fix would only take down; and when the seat's view names no beacon of
/// its own where the snapshot's stands.
fn standing_fix(
    stood: &Standing,
    steps: usize,
    scope: &Scope,
    snapshot: &Result<Snapshot, SnapshotError>,
    mending: Mending,
) -> Option<StandingFix> {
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
    let (title, label, row) = match mending {
        Mending::Planned => return None,
        Mending::WouldSpare => (
            strings::FIX_SCAN_FIRST,
            strings::SCAN_LABEL,
            crate::tampering::scan_row(),
        ),
        Mending::NotStripped => {
            let voxel = Json::Object(vec![
                ("x".to_owned(), number(stood.at.x)),
                ("y".to_owned(), number(stood.at.y)),
                ("z".to_owned(), number(stood.at.z)),
            ]);
            (
                strings::fix_recycle(stood.gun)?,
                strings::recycle_label(stood.gun)?,
                Json::Object(vec![(
                    "recycle_structure".to_owned(),
                    Json::Object(vec![("structure".to_owned(), voxel)]),
                )]),
            )
        }
    };
    let step = Json::Object(vec![
        ("label".to_owned(), Json::String(label.to_owned())),
        (
            "interface".to_owned(),
            Json::Object(vec![
                (
                    "beacon".to_owned(),
                    Json::Object(vec![("beacon_id".to_owned(), Json::String(handle))]),
                ),
                ("rows".to_owned(), Json::Array(vec![row])),
            ]),
        ),
    ]);
    // proto3 JSON leaves an empty route out, so a route with no step is
    // added whole.
    let (at, step) = if steps == 0 {
        ("/declarative/route".to_owned(), Json::Array(vec![step]))
    } else {
        ("/declarative/route/0".to_owned(), step)
    };
    Some(StandingFix { title, at, step })
}

/// Where a Build target is anchored, when the file and the snapshot name the
/// column: a voxel on the map, with the voxel, or `on` a feature named by its
/// id, at the height the seat believes it stands at, where the view holds one
/// ([`Scope::feature_height`]). A description is the sim's to resolve, and a
/// beacon anchor is refused for a Build target.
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
                let voxel = scope.feature_height(id).map(|z| Voxel {
                    x: feature.x,
                    y: feature.y,
                    z,
                });
                on_the_map(column, limits).then_some((column, voxel))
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

/// The column a point target is anchored on, or a removal names, and how, as
/// [`anchor`] reads it.
fn named(at: Option<&Location>, scope: &Scope, limits: &Limits) -> Option<(Column, Link)> {
    anchor(at, scope, limits).map(|(column, _)| (column, link(at)))
}

/// How an anchor names its place: `on` a feature, or by its voxel.
fn link(at: Option<&Location>) -> Link {
    match at.and_then(|at| at.place.as_ref()) {
        Some(location::Place::On(_)) => Link::Feature,
        _ => Link::Voxel,
    }
}

/// Whether a settings row writes a Build list: one with no target leaves the
/// Stake's list as it is.
fn writes_a_list(settings: &MandateSettings) -> bool {
    matches!(
        settings.mandate.as_ref(),
        Some(mandate_settings::Mandate::Build(build)) if !build.targets.is_empty()
    )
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
pub(crate) struct Leg {
    pub(crate) from: Column,
    pub(crate) to: Column,
}

/// A leg's columns: those of its line, one a step along its longer side with
/// the other side rounded to the nearest column, both ends among them.
struct Line {
    from: Column,
    along_x: bool,
    /// The signed way along the longer side and across it.
    long: i64,
    short: i64,
}

impl Line {
    /// A leg whose ends are on the map, so every sum and product here is far
    /// inside an `i64`.
    fn of(leg: Leg) -> Line {
        let dx = i64::from(leg.to.0).wrapping_sub(i64::from(leg.from.0));
        let dy = i64::from(leg.to.1).wrapping_sub(i64::from(leg.from.1));
        let along_x = dx.abs() >= dy.abs();
        let (long, short) = if along_x { (dx, dy) } else { (dy, dx) };
        Line {
            from: leg.from,
            along_x,
            long,
            short,
        }
    }

    /// The last step's number: the first is 0.
    const fn last(&self) -> i64 {
        self.long.abs()
    }

    /// The column of one step, from 0 to [`Line::last`].
    fn column(&self, step: i64) -> Option<Column> {
        let (steps, across) = (self.long.abs(), self.short.abs());
        // Across the longer side: `step * across / steps`, to the nearest.
        let offset = if steps == 0 {
            0
        } else {
            step.wrapping_mul(across)
                .wrapping_mul(2)
                .wrapping_add(steps)
                .checked_div(steps.wrapping_mul(2))?
        };
        let (from_long, from_short) = if self.along_x {
            (self.from.0, self.from.1)
        } else {
            (self.from.1, self.from.0)
        };
        let long = i64::from(from_long).wrapping_add(self.long.signum().wrapping_mul(step));
        let short = i64::from(from_short).wrapping_add(self.short.signum().wrapping_mul(offset));
        let (x, y) = if self.along_x {
            (long, short)
        } else {
            (short, long)
        };
        Some((i32::try_from(x).ok()?, i32::try_from(y).ok()?))
    }
}

/// Where a commander that walks a leg straight stands once it is within
/// `reach` voxels of the leg's end: the first such column of the leg, or its
/// end. Only the steps that may be that near are walked, at most the reach
/// and one.
pub(crate) fn stand(leg: Leg, reach: u32) -> Column {
    let line = Line::of(leg);
    let within = Shape::Reach(i64::from(reach));
    let mut step = line.last().wrapping_sub(i64::from(reach)).max(0);
    while step < line.last() {
        if let Some(column) = line.column(step)
            && within.covers(leg.to, 0, column)
        {
            return column;
        }
        step = step.wrapping_add(1);
    }
    leg.to
}

/// Whether a gun of `shape` on `at`, facing `turns`, may fire on some column
/// of the map within `reach` voxels of `round`: every place a commander that
/// works there may stand, where the file names no way it comes from.
pub(crate) fn covers_round(
    shape: Shape,
    (at, turns): (Column, u8),
    (round, reach): (Column, u32),
    limits: &Limits,
) -> bool {
    // A gun further off than its radius and the reach together covers none of
    // them, so only the columns round a gun that near are tried.
    let apart = Shape::Reach(shape.radius().saturating_add(i64::from(reach)));
    if !apart.covers(at, 0, round) {
        return false;
    }
    let within = Shape::Reach(i64::from(reach));
    let Ok(reach) = i32::try_from(reach) else {
        // No map is that wide, so the reach takes in every column of one.
        return true;
    };
    let side = |centre: i32| centre.saturating_sub(reach)..=centre.saturating_add(reach);
    side(round.0).any(|x| {
        side(round.1).any(|y| {
            let stand = (x, y);
            on_the_map(stand, limits)
                && within.covers(round, 0, stand)
                && shape.covers(at, turns, stand)
        })
    })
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
pub(crate) fn legs(playbook: &Playbook, scope: &Scope, limits: &Limits) -> Vec<(usize, Leg)> {
    let Some(body) = playbook.declarative.as_ref() else {
        return Vec::new();
    };
    let mut legs = Vec::new();
    let mut here = scope.commander().map(|at| (at.x, at.y));
    for (index, entry) in body.route.iter().enumerate() {
        let target = match entry.kind.as_ref() {
            Some(step::Kind::Move(walk_to)) => place(walk_to.to.as_ref(), scope),
            Some(step::Kind::PlaceBeacon(deploy)) => place(deploy.at.as_ref(), scope),
            Some(step::Kind::Interface(visit)) => match walk::stripped_machine(visit) {
                Some(machine) => Some((machine.x, machine.y)),
                None => beacon(visit.beacon.as_ref(), scope),
            },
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

/// The four facings as bits, north the lowest. A gun with no arc has one
/// facing, 0, so what it may fire on is the lowest bit.
type Facings = u8;

/// The facings of a gun on `at` that may fire on the column `to`. For a
/// Sentry, the quarters the sim's own test puts it in (a column on a diagonal
/// is in two), when it is inside the gun's range, and none for the Sentry's
/// own column; for a gun with no arc, its one facing when the column is
/// inside its reach, its own column included.
fn facings_that_cover(at: Column, shape: Shape, to: Column) -> Facings {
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
    let range = shape.radius();
    if dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) > range.wrapping_mul(range) {
        return 0;
    }
    if let Shape::Reach(_) = shape {
        return 0b0001;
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

/// The facings of a gun on `at` that may fire on some column of the straight
/// leg.
///
/// The leg is the columns of its line ([`Line`]). Only the steps that run
/// beside the gun are walked: those whose place along the longer side is
/// within the gun's range of the gun's, at most twice the range and one,
/// whatever the leg's length.
fn facings_a_leg_crosses(at: Column, shape: Shape, leg: Leg) -> Facings {
    let range = shape.radius();
    // The leg's box against the gun's: a leg that never comes within the
    // range of the gun's column on both axes crosses nothing.
    let near = |from: i32, to: i32, centre: i32| {
        let (low, high) = if from <= to { (from, to) } else { (to, from) };
        i64::from(high) >= i64::from(centre).wrapping_sub(range)
            && i64::from(low) <= i64::from(centre).wrapping_add(range)
    };
    if !near(leg.from.0, leg.to.0, at.0) || !near(leg.from.1, leg.to.1, at.1) {
        return 0;
    }
    let line = Line::of(leg);
    let (from_long, at_long) = if line.along_x {
        (i64::from(leg.from.0), i64::from(at.0))
    } else {
        (i64::from(leg.from.1), i64::from(at.1))
    };
    // The steps whose place along the longer side is within the range of the
    // gun's: `long.signum() * (place - from)` is the step's number. Columns
    // on the map: every sum and product here is far inside an `i64`.
    let centre = line
        .long
        .signum()
        .wrapping_mul(at_long.wrapping_sub(from_long));
    let first = centre.wrapping_sub(range).max(0);
    let last = centre.wrapping_add(range).min(line.last());
    let mut facings: Facings = 0;
    let mut step = first;
    while step <= last {
        if let Some(column) = line.column(step) {
            facings |= facings_that_cover(at, shape, column);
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
    /// gun fires on its own seat's Keybearer.
    legs: Vec<(usize, Leg)>,
    /// The seat's own structures the snapshot shows, by column: read only
    /// for a shell's blast (`I0008`), since a card aims only at what moves.
    /// Empty when no gun's blast is read.
    structures: Vec<Column>,
}

/// What lies where one gun may fire, by facing (four for a Sentry, one for a
/// gun with no arc), each list in the order the snapshot and the file hold
/// it.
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
    /// The seat's own structures, by column, the gun's own apart: a blast's
    /// alone, never in [`Hazards::held`].
    structures: Vec<(Column, Facings)>,
}

impl<'a> Hazards<'a> {
    /// Everything a gun of `shape` on `at` may fire on, by facing.
    fn of(at: Column, shape: Shape, scope: &'a Scope, ground: &Ground<'a>) -> Hazards<'a> {
        let mut hazards = Hazards {
            beacons: Vec::new(),
            hauls: Vec::new(),
            sites: Vec::new(),
            legs: Vec::new(),
            cables: Vec::new(),
            structures: Vec::new(),
        };
        for column in &ground.structures {
            // The gun's own column is the gun.
            if *column == at {
                continue;
            }
            let facings = facings_that_cover(at, shape, *column);
            if facings != 0 {
                hazards.structures.push((*column, facings));
            }
        }
        for own in scope.own_beacons() {
            let facings = facings_that_cover(at, shape, (own.at.x, own.at.y));
            if facings != 0 {
                hazards.beacons.push((own.beacon_id.as_str(), facings));
            }
        }
        for haul in &ground.hauls {
            let facings = facings_a_leg_crosses(at, shape, haul.leg);
            if facings != 0 {
                hazards.hauls.push((haul.beacon, haul.seam, facings));
            }
        }
        for site in &ground.sites {
            // The gun's own site is no hazard to it: it is the gun.
            if site.column == at {
                continue;
            }
            let facings = match site.holder {
                Some(holder) => facings_a_leg_crosses(
                    at,
                    shape,
                    Leg {
                        from: holder,
                        to: site.column,
                    },
                ),
                None => facings_that_cover(at, shape, site.column),
            };
            if facings != 0 {
                hazards
                    .sites
                    .push((site.column, site.holder.is_some(), facings));
            }
        }
        for (step, leg) in &ground.legs {
            let facings = facings_a_leg_crosses(at, shape, *leg);
            if facings != 0 {
                hazards.legs.push((*step, facings));
            }
        }
        for (from, to, leg) in &ground.cables {
            let facings = facings_a_leg_crosses(at, shape, *leg);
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

    /// The one Fix a facing's warnings offer (the module doc's "The Fix"): a
    /// Sentry a row writes turned to the first clear facing, when there is
    /// one; otherwise a gun a row writes given a kin rote at the visit that
    /// writes it, where that changes what it runs; a gun that stands,
    /// recycled.
    fn fix(&self, facing: &Facing, rotes: &StakeRotes) -> Option<(&'static str, String)> {
        match &facing.source {
            Source::Standing(fix) => {
                let fix = fix.as_ref()?;
                Some((fix.title, patch_add(&fix.at, &fix.step)))
            }
            Source::Raised(at) | Source::Reset(at) | Source::Turned(at) => {
                let turned = if facing.gun == Gun::Sentry {
                    // `add`: proto3 JSON leaves a rotation of 0 out, so the
                    // member may not be in the file, and `add` on a member
                    // that is there replaces its value (RFC 6902, section
                    // 4.1).
                    self.clear_facing(facing.turns)
                        .map(|other| (strings::fix_face(other), patch_add(at, &number(other))))
                } else {
                    None
                };
                turned.or_else(|| kin_fix(facing, at, rotes))
            }
        }
    }

    /// Emit the warnings for one facing, each with the facing's one Fix,
    /// where there is one.
    fn report(&self, facing: &Facing, rotes: &StakeRotes, limits: &Limits, out: &mut Builder) {
        let bit: Facings = 1 << facing.turns;
        let until = rotes.words(facing);
        let (path, subject) = subject(facing);
        let fix = self.fix(facing, rotes);
        let warn = |code: &'static str, what: Said, out: &mut Builder| {
            let mut diag = Diag::new(code, path.clone())
                .arg("gun", &subject)
                .arg("until", &until)
                .arg("what", what)
                .arg_word(
                    "area",
                    strings::gun_area(facing.gun, facing.gun.splashes(limits)),
                )
                .arg_word("kind", strings::gun_kind(facing.gun))
                .arg_word("aims", strings::gun_aims(facing.gun));
            if let Some(at) = facing.at {
                diag = diag.map_ref(at);
            }
            if let Some((title, patch)) = &fix {
                diag = diag.fix(*title, patch.clone(), Applicability::MaybeIncorrect);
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

    /// `I0008` for a gun whose shell bursts and whose rote spares the seat's
    /// own units but may fire (decisions-log item 301 (4)): its cards never
    /// aim at them, but a shell aimed at a stranger beside them may burst over
    /// them. One note at most a facing, naming the first of the seat's
    /// beacons, its own structures, hauls, Build sites, cable runs and, where
    /// the ground holds them, the Keybearer's legs, within its reach and its
    /// blast (the module doc's "A shell that bursts").
    fn splash(&self, facing: &Facing, limits: &Limits, out: &mut Builder) {
        let bit: Facings = 1 << facing.turns;
        let more = |count: usize| count.saturating_sub(1);
        let beacons: Vec<&str> = self
            .beacons
            .iter()
            .filter(|(_, facings)| facings & bit != 0)
            .map(|(id, _)| *id)
            .collect();
        let hauls: Vec<(&str, Column)> = self
            .hauls
            .iter()
            .filter(|(_, _, facings)| facings & bit != 0)
            .map(|(beacon, seam, _)| (*beacon, *seam))
            .collect();
        let sites: Vec<(Column, bool)> = self
            .sites
            .iter()
            .filter(|(_, _, facings)| facings & bit != 0)
            .map(|(site, way, _)| (*site, *way))
            .collect();
        let cables: Vec<(&str, &str)> = self
            .cables
            .iter()
            .filter(|(_, _, facings)| facings & bit != 0)
            .map(|(from, to, _)| (from.as_str(), to.as_str()))
            .collect();
        let structures: Vec<Column> = self
            .structures
            .iter()
            .filter(|(_, facings)| facings & bit != 0)
            .map(|(column, _)| *column)
            .collect();
        let legs: Vec<usize> = self
            .legs
            .iter()
            .filter(|(_, facings)| facings & bit != 0)
            .map(|(step, _)| *step)
            .collect();
        let what = if let Some(first) = beacons.first() {
            strings::arc_beacons(first, more(beacons.len()))
        } else if let Some(first) = structures.first() {
            strings::arc_structures(*first, more(structures.len()))
        } else if let Some((beacon, seam)) = hauls.first() {
            strings::arc_hauls(beacon, *seam, more(hauls.len()))
        } else if let Some((site, way)) = sites.first() {
            strings::arc_sites(*site, *way, more(sites.len()))
        } else if let Some((from, to)) = cables.first() {
            strings::arc_cables(from, to, more(cables.len()))
        } else if let Some(step) = legs.first() {
            // Steps are numbered from 1 in every message.
            strings::arc_legs(step.wrapping_add(1), more(legs.len()))
        } else {
            return;
        };
        let (path, subject) = subject(facing);
        let mut diag = Diag::new("I0008", path)
            .arg("gun", subject)
            .arg("what", what)
            .arg_word(
                "area",
                strings::gun_area(facing.gun, facing.gun.splashes(limits)),
            );
        if let Some(at) = facing.at {
            diag = diag.map_ref(at);
        }
        out.emit(diag);
    }
}

/// Where a facing's diagnostics sit, and the gun they are about, in words.
fn subject(facing: &Facing) -> (String, Said) {
    match &facing.source {
        Source::Standing(_) => (
            pointer::ROOT.to_owned(),
            strings::arc_standing(facing.gun, facing.column, facing.at, facing.turns),
        ),
        Source::Raised(at) => (at.clone(), strings::arc_raised(facing.gun, facing.turns)),
        Source::Reset(at) => (at.clone(), strings::arc_reset(facing.turns)),
        Source::Turned(at) => (at.clone(), strings::arc_turned(facing.turns)),
    }
}

/// The act of a kin rote's first card, on what moves where the gun senses
/// and has not answered its challenge, which is never the seat's own.
const KIN_FIRE: &str = "fire";
/// The act of a kin rote's second card.
const KIN_HOLD_FIRE: &str = "hold_fire";

/// The Fix that gives a gun a row writes a kin rote, which challenges first
/// and fires only on what does not answer, so the seat's own units are
/// spared (`library/rotes/sentry.kin.jsonc`): an install row, first in the
/// visit of the route that writes the gun's facing, where every rote a row
/// installs there for that gun already spares them; or, where the one row
/// that installs a rote that may fire on them is the warned row itself, the
/// kin rote in that row's `rote`. `None` for a row outside a route step's
/// visit, a visit that does not name the gun's home Stake by a handle the
/// snapshot places (the Stake the rote would land at is the Push's to bind,
/// or another), and a Stake where another row would install a rote that
/// fires after the kin rote, so that the Fix changes nothing.
fn kin_fix(facing: &Facing, at: &str, rotes: &StakeRotes) -> Option<(&'static str, String)> {
    use pharmakos_sim::rote::Reading;
    let home = facing.home?;
    if facing.visit != Some(home) {
        return None;
    }
    let (step, _) = row_in_route(at)?;
    let (path, whole_row) = match rotes.unspared.get(&(home, facing.gun))?.as_slice() {
        [] => (
            pointer::at(
                &pointer::join(
                    "/declarative/route",
                    &[&step.to_string(), "interface", "rows"],
                ),
                0,
            ),
            true,
        ),
        [only] if Some(only.as_str()) == own_rote(at).as_deref() => (only.clone(), false),
        _ => return None,
    };
    let machine = facing.gun.machine();
    let stranger = if machine.has_arc() {
        Reading::UnansweredInArc
    } else {
        Reading::UnansweredInReach
    };
    let card = |label: &str, when: &str, act: &str| {
        Json::Object(vec![
            ("label".to_owned(), Json::String(label.to_owned())),
            (
                "when".to_owned(),
                Json::Object(vec![(when.to_owned(), Json::Object(Vec::new()))]),
            ),
            (
                "act".to_owned(),
                Json::Object(vec![(act.to_owned(), Json::Object(Vec::new()))]),
            ),
        ])
    };
    let rote = Json::Object(vec![
        (
            "id".to_owned(),
            Json::String(format!("{}.kin", machine.wire_name())),
        ),
        (
            "machine".to_owned(),
            Json::String(machine.wire_name().to_owned()),
        ),
        (
            "cards".to_owned(),
            Json::Array(vec![
                card(strings::KIN_STRANGER_LABEL, stranger.wire_name(), KIN_FIRE),
                card(
                    strings::KIN_FRIEND_LABEL,
                    Reading::Answered.wire_name(),
                    KIN_HOLD_FIRE,
                ),
            ]),
        ),
    ]);
    if !whole_row {
        // `add` on a member that is there replaces its value (RFC 6902,
        // section 4.1).
        return Some((
            strings::fix_kin_in_row(facing.gun)?,
            patch_add(&path, &rote),
        ));
    }
    let row = Json::Object(vec![(
        "install_rote".to_owned(),
        Json::Object(vec![("rote".to_owned(), rote)]),
    )]);
    Some((strings::fix_kin(facing.gun)?, patch_add(&path, &row)))
}

/// The JSON Pointer of the `rote` beside a turn written at `at` (an install
/// row's `turn`), or `None` for a facing no install row writes.
fn own_rote(at: &str) -> Option<String> {
    let row = at.strip_suffix("/turn/rotation_quarter_turns")?;
    row.ends_with("/install_rote")
        .then(|| pointer::child(row, "rote"))
}

/// The seat's own structures the snapshot shows standing or going up, by
/// column, on the map: what a shell's blast may hit (`I0008`). A snapshot
/// that does not decode shows none.
fn own_structures(
    snapshot: &Result<Snapshot, SnapshotError>,
    scope: &Scope,
    limits: &Limits,
) -> Vec<Column> {
    let Ok(snapshot) = snapshot else {
        return Vec::new();
    };
    let seat = scope.seat().raw();
    let mut found = Vec::new();
    for row in 0..snapshot.structure_kind.len() {
        if snapshot.structure_seat.get(row).copied() != Some(seat)
            || snapshot.structure_free.get(row).copied() != Some(0)
            || snapshot.structure_ruined_at.get(row).copied() != Some(NOT_RUINED)
        {
            continue;
        }
        let Some(start) = row.checked_mul(3) else {
            continue;
        };
        let (Some(x), Some(y)) = (
            snapshot.structure_pos.get(start),
            snapshot.structure_pos.get(start.wrapping_add(1)),
        ) else {
            continue;
        };
        let column = (
            Fx::from_raw(*x).floor_voxels(),
            Fx::from_raw(*y).floor_voxels(),
        );
        if on_the_map(column, limits) {
            found.push(column);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{
        Column, Gun, Leg, Shape, facings_a_leg_crosses, facings_that_cover, may_fire_on_its_own,
        row_in_route, spares, step_in_route,
    };

    /// The Sentry, as the machine whose cards the unit tests read.
    const SENTRY: pharmakos_sim::rote::Machine =
        pharmakos_sim::rote::Machine::Structure(pharmakos_sim::tables::StructureKind::Sentry);
    use pharmakos_sim::holdfast::Grade;
    use pharmakos_sim::rote::{Act, Card, Reading};

    const HERE: Column = (100, 100);

    /// A Sentry's arc at the shipped range.
    const ARC: Shape = Shape::Arc(16);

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

    /// The arc pass reads a vouch as raising a Stake to Vouched and a
    /// commission to Commissioned, and no row raises one higher, so no card
    /// that may fire on the seat's own units may need a grade above
    /// Commissioned. A card the sim adds that does fails here first; the one
    /// that needs Commissioned today is a shot that takes a marked contact
    /// first (M5).
    #[test]
    fn no_card_that_may_fire_on_its_own_needs_a_grade_no_row_reaches() {
        let cards = every_card();
        assert!(cards.len() >= 12, "every reading with every act");
        let mut commissioned = 0;
        for card in cards {
            if may_fire_on_its_own(card) {
                assert!(card.needs() <= Grade::Commissioned, "{card:?}");
                if card.needs() == Grade::Commissioned {
                    commissioned += 1;
                }
            }
        }
        assert!(commissioned > 0, "the marked-first shot is read");
    }

    /// The kin-mark and marking rotes, as `library/rotes` writes their
    /// cards, spare the seat's own units at every grade; the basic rote
    /// spares them at none.
    #[test]
    fn the_kin_and_mark_rotes_spare_their_own_at_every_grade_and_the_basic_at_none() {
        let card = |when, act| Card { when, act };
        let kin = [
            card(
                Reading::UnansweredInArc,
                Act::Fire(pharmakos_sim::rote::Shot::RAW),
            ),
            card(Reading::Answered, Act::HoldFire),
        ];
        let mark = [
            card(Reading::UnansweredInArc, Act::Mark),
            card(
                Reading::UnansweredInArc,
                Act::Fire(pharmakos_sim::rote::Shot::RAW),
            ),
            card(
                Reading::MarkedInRange,
                Act::Fire(pharmakos_sim::rote::Shot::RAW),
            ),
            card(Reading::Answered, Act::HoldFire),
        ];
        for grade in [Grade::Unkeyed, Grade::Vouched, Grade::Commissioned] {
            assert!(spares(SENTRY, &kin, grade), "{grade:?}");
            assert!(spares(SENTRY, &mark, grade), "{grade:?}");
            assert!(
                !spares(SENTRY, &pharmakos_sim::rote::SENTRY_BASIC, grade),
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
        let covers = |x, y| facings_that_cover(HERE, ARC, (x, y));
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
            assert_eq!(facings_that_cover(HERE, ARC, (far, far)), 0, "{far}");
            assert_eq!(facings_that_cover((far, far), ARC, HERE), 0, "{far}");
            assert_eq!(facings_that_cover((far, far), ARC, (far, far)), 0, "{far}");
        }
    }

    /// A straight leg crosses the arcs its columns lie in, whichever way it
    /// is walked and however long it is; one far away, or past the range,
    /// crosses none.
    #[test]
    fn a_leg_crosses_the_arcs_its_columns_lie_in() {
        let crosses = |from: Column, to: Column| facings_a_leg_crosses(HERE, ARC, Leg { from, to });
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

    /// `GRADES` is every grade, rising: a grade the sim adds fails the match
    /// below before it builds.
    #[test]
    fn the_grades_are_every_grade_rising() {
        let rank = |grade: Grade| match grade {
            Grade::Unkeyed => 0_usize,
            Grade::Vouched => 1,
            Grade::Commissioned => 2,
        };
        for (place, grade) in super::GRADES.into_iter().enumerate() {
            assert_eq!(rank(grade), place, "{grade:?}");
        }
    }

    /// A library rote's spares: the kin rote spares at every grade, the
    /// basic at none, a rote that fires on an answer only below Vouched,
    /// where its card is skipped, and a rote for no gun or with no card at
    /// none.
    #[test]
    fn a_rotes_spares_are_the_grades_its_cards_spare_at() {
        let spares_of = |machine: &str, cards: &str| {
            let text = format!(r#"{{"id":"r","machine":"{machine}","cards":[{cards}]}}"#);
            let rote: pharmakos_proto::gp::v1::Rote =
                pharmakos_proto::json::decode(&text).expect("the rote decodes");
            super::rote_spares(&rote)
        };
        let card = |when: &str, act: &str| {
            format!(r#"{{"label":"c","when":{{"{when}":{{}}}},"act":{{"{act}":{{}}}}}}"#)
        };
        let kin = format!(
            "{},{}",
            card("unanswered_in_reach", "fire"),
            card("answered", "hold_fire")
        );
        let every = vec![Grade::Unkeyed, Grade::Vouched, Grade::Commissioned];
        assert_eq!(spares_of("mortar", &kin), every, "the kin rote");
        assert_eq!(
            spares_of("autocannon", &card("motion_in_reach", "fire")),
            Vec::<Grade>::new(),
            "the basic rote"
        );
        assert_eq!(
            spares_of("core", &card("motion_in_reach", "hold_fire")),
            every,
            "the core's stand-down"
        );
        assert_eq!(
            spares_of("sentry", &card("answered", "fire")),
            vec![Grade::Unkeyed],
            "a card that fires on an answer, skipped below Vouched"
        );
        assert_eq!(spares_of("generator", &kin), Vec::<Grade>::new(), "no gun");
        assert_eq!(spares_of("sentry", ""), Vec::<Grade>::new(), "no card");
    }

    /// A gun with no arc fires every way round: a column within its reach is
    /// in its one facing, its own column included, and one past it in none.
    #[test]
    fn a_reach_holds_every_column_within_it() {
        let reach = Shape::Reach(20);
        for to in [
            (100, 120),
            (120, 100),
            (100, 80),
            (80, 100),
            (114, 114),
            HERE,
        ] {
            assert_eq!(facings_that_cover(HERE, reach, to), 0b0001, "{to:?}");
        }
        assert_eq!(facings_that_cover(HERE, reach, (100, 121)), 0, "past it");
        assert_eq!(
            facings_that_cover(HERE, reach, (115, 115)),
            0,
            "the diagonal past it"
        );
        for far in [i32::MAX, i32::MIN, 40_000, -40_000] {
            assert_eq!(facings_that_cover(HERE, reach, (far, far)), 0, "{far}");
        }
        let crosses =
            |from: Column, to: Column| facings_a_leg_crosses(HERE, reach, Leg { from, to });
        assert_eq!(crosses((0, 110), (383, 110)), 0b0001, "across its reach");
        assert_eq!(crosses((0, 121), (383, 121)), 0, "past it");
        assert_eq!(crosses((100, 0), (100, 383)), 0b0001, "through its column");
    }

    /// Each gun's danger: a Sentry's quarter out to its range, a reach for
    /// the autocannon and the core's gun, and the mortar's reach widened by
    /// its shell's blast; under the committed rules only the mortar's shell
    /// bursts, each read from its weapon's row.
    #[test]
    fn each_gun_has_its_shape() {
        let rules = pharmakos_sim::rules::RulesTable::load(std::path::Path::new(
            "../../rules/rules.v1.json",
        ))
        .expect("the committed rules table");
        let limits = crate::limits::Limits::from_rules(&rules).expect("the committed limits");
        assert_eq!(
            Gun::Sentry.shape(&limits),
            Shape::Arc(i64::from(limits.sentry_range_voxels()))
        );
        assert_eq!(
            Gun::Autocannon.shape(&limits),
            Shape::Reach(i64::from(limits.autocannon_range_voxels()))
        );
        assert_eq!(
            Gun::Mortar.shape(&limits),
            Shape::Reach(
                i64::from(limits.mortar_range_voxels())
                    + i64::from(limits.mortar_blast_voxels().expect("the mortar's shell"))
            )
        );
        assert_eq!(
            Gun::Core.shape(&limits),
            Shape::Reach(i64::from(limits.core_range_voxels()))
        );
        assert_eq!(
            super::GUNS.map(|gun| gun.splashes(&limits)),
            [false, false, true, false],
            "under the committed rules the mortar's shell alone bursts"
        );
        for gun in super::GUNS {
            assert_eq!(Gun::of_machine(gun.machine()), Some(gun), "{gun:?}");
        }
    }
}
