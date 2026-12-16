// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's tampering warnings (M6's `tamp2`; `docs/design/study.md`,
//! section 4), for both sides of the act:
//!
//! * `W0719`, the toucher's: the place a `tamper` row keeps the commander
//!   lies where an enemy gun the seat has seen may fire;
//! * `W0512`, the defender's: one of the seat's own Stakes is in doubt and no
//!   row of the playbook scans it;
//! * `W0513`, the defender's: every gun of one of the seat's own Stakes holds
//!   its fire, and no gun of the seat's that fires covers its key-core
//!   ([`stood_down`], which the arc pass calls with the guns it has read);
//! * and one note, `I0009`: how long the strip of a whole Stake is priced at,
//!   and whether by the grade the seat's snapshot shows or by the longest of
//!   the three.
//!
//! They warn and never predict (AGENTS.md section 3, rule 2): they read the
//! file and the frozen snapshot's facts, and no unit's walk or fire.
//!
//! # What is read of an enemy's gun
//!
//! Only what the seat has seen ([`crate::scope::KnownGun`]): what it is,
//! where, and the way a Sentry in live vision faces. Never its rote, which is
//! its own seat's sealed secret (AGENTS.md section 7), so a gun that holds its
//! fire is warned on as any other and the warning says so. The snapshot the
//! verifier is handed holds the whole world; this pass reads an enemy's gun
//! from [`Scope::known_guns`] alone.
//!
//! A Sentry the seat only remembers is read over its whole reach, every way
//! round, since no seat's memory holds which way it faced; the warning says
//! the facing is not known.
//!
//! # Where the commander stands
//!
//! The work keeps the commander within `commander.interface_range_voxels` of
//! its target: the machine's column, or the key-core's. The Ledger holds no
//! pathfinder, so it takes the straight leg the arc warnings take, from the
//! place of the step before, or the commander's in the snapshot for the
//! first, and reads the first column of it that is within that range
//! ([`arc::stand`]). Where that start is not known (the step before names no
//! place the file can place) and in a rule's response, which may start
//! anywhere, it reads every column within that range ([`arc::covers_round`]).
//! A real walk may end elsewhere round the target, so the warning says "may".
//!
//! A commander at work stands still, and many rotes fire only on what moves,
//! so the warning says that the walk in is a risk too.
//!
//! # A scan anywhere quiets the doubt
//!
//! A scan written anywhere in the playbook at the Stake's own name, or at a
//! visit whose beacon the file does not name, which may reach it, quiets
//! `W0512`, as a vouch written anywhere quiets `W0510`; so does a row that
//! recycles the Stake. Its Fix adds the scan to the first visit the route
//! already makes there, and it has none where the route makes none: a new
//! visit is a walk the player must weigh.

use std::collections::{BTreeMap, BTreeSet};

use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
use pharmakos_proto::gp::v1::{
    InterfaceStep, Playbook, Voxel, interface_row, press_row, tamper_row,
};
use pharmakos_proto::json::Json;
use pharmakos_sim::holdfast::Grade;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::QuarterTurns;

use crate::arc::{self, Column, Gun, LeftGun};
use crate::interface::{Rates, WideMs};
use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag, patch_add};
use crate::scope::{KnownBeacon, KnownGun, Ownership, Scope};
use crate::strings;
use crate::walk::{self, Visit};

/// Run the warnings the file and the seat's view decide (the module doc).
/// `units` is the playbook's size, which the caller has counted: past the
/// budget (`E0110`) nothing is read.
pub(crate) fn run(
    playbook: &Playbook,
    scope: &Scope,
    rates: &Rates,
    reach: u32,
    limits: &Limits,
    units: u32,
    out: &mut Builder,
) {
    if units > limits.size_budget_units() {
        return;
    }
    let visits = Visits::of(playbook, scope);
    let legs: BTreeMap<usize, arc::Leg> = if visits.works.is_empty() {
        BTreeMap::new()
    } else {
        arc::legs(playbook, scope, limits).into_iter().collect()
    };
    for work in &visits.works {
        let time = work.time(scope, rates);
        if work.stake {
            out.emit(
                Diag::new("I0009", pointer::child(&work.row_at, "act"))
                    .arg_text("id", &work.beacon)
                    .arg("found", time.most.raw())
                    .arg("why", strings::strip_priced_by(time.priced)),
            );
        }
        let target = (work.target.x, work.target.y);
        if !arc::on_the_map(target, limits) {
            continue;
        }
        let stand = match work.step.and_then(|step| legs.get(&step)) {
            Some(leg) => Stand::At(arc::stand(*leg, reach)),
            None => Stand::Round(target, reach),
        };
        let mut guns = scope
            .known_guns()
            .iter()
            .filter(|gun| may_fire_on(gun, stand, limits));
        if let Some(first) = guns.next() {
            // The visit's handshake is time spent standing there too.
            let stay = WideMs::of(rates.visit_handshake()).plus(time.most);
            let mut diag = Diag::new("W0719", work.row_at.clone())
                .arg("time", strings::work_time(stay.raw(), time.priced))
                .arg("guns", strings::enemy_guns(first, guns.count()))
                .map_ref(first.at);
            // The gun may be the very machine the row strips.
            if first.at != work.target {
                diag = diag.map_ref(work.target);
            }
            out.emit(diag);
        }
    }
    doubts(&visits, scope, out);
}

/// Where the work may keep the commander (the module doc).
#[derive(Clone, Copy)]
enum Stand {
    /// On this column.
    At(Column),
    /// Somewhere within this many voxels of this column.
    Round(Column, u32),
}

/// Whether an enemy gun the seat has seen may fire on `stand`, its shell's
/// blast counted: a Sentry whose facing is not known is read every way round
/// (the module doc).
fn may_fire_on(known: &KnownGun, stand: Stand, limits: &Limits) -> bool {
    let Some(gun) = Gun::of_machine(known.machine) else {
        // Every machine a rote may name is a gun.
        return false;
    };
    let shape = gun.shape(limits);
    let at = (known.at.x, known.at.y);
    let (shape, turns) = match known.facing {
        Some(facing) => (shape, facing),
        None => (shape.all_round(), QuarterTurns::NONE),
    };
    match stand {
        Stand::At(column) => shape.covers(at, turns.raw(), column),
        Stand::Round(round, reach) => {
            arc::covers_round(shape, (at, turns.raw()), (round, reach), limits)
        }
    }
}

/// `W0512`: each own Stake in doubt that no row of the playbook scans.
fn doubts(visits: &Visits, scope: &Scope, out: &mut Builder) {
    if visits.scans_unnamed {
        return;
    }
    for own in scope.own_beacons() {
        let id = own.beacon_id.as_str();
        let facts = scope.holdfast(id);
        if facts.doubt == crate::scope::Doubt::Clear
            || visits.scans.contains(id)
            || visits.recycled.contains(id)
        {
            continue;
        }
        let visit = visits.route.iter().find(|visit| visit.beacon == id);
        // The file says nothing of a Stake it never visits, so the fact is
        // the file's as a whole.
        let at = match visit {
            Some(visit) => pointer::child(&pointer::child(&visit.at, "beacon"), "beacon_id"),
            None => pointer::ROOT.to_owned(),
        };
        let mut diag = Diag::new("W0512", at).arg_text("id", id).arg_word(
            "marks",
            if facts.grade() == Grade::Commissioned {
                strings::DOUBT_MARKS
            } else {
                ""
            },
        );
        if let Some(visit) = visit {
            // proto3 JSON leaves an empty list out, so a visit with no row is
            // given the whole list.
            let rows = pointer::child(&visit.at, "rows");
            let (at, row) = if visit.empty {
                (rows, Json::Array(vec![scan_row()]))
            } else {
                (pointer::at(&rows, 0), scan_row())
            };
            diag = diag.fix(
                strings::FIX_SCAN_HERE,
                patch_add(&at, &row),
                Applicability::MaybeIncorrect,
            );
        }
        out.emit(diag.map_ref(own.at));
    }
}

/// `W0513`: each own Stake with a gun whose every gun the route leaves
/// holding its fire, and whose key-core no gun that fires covers, so an enemy
/// commander could work there unchallenged (`study.md`, section 4). The
/// core's own gun is no structure and holds its fire on its basic rote, so a
/// core with no other gun is not stood down, and is not warned on; and a gun
/// at a Stake the route recycles goes with it, so it covers nothing. `quiet`
/// names, by a Stake's snapshot id and a gun, the row that installs the rote
/// that gun is left holding its fire on, where this playbook does.
pub(crate) fn stood_down(
    playbook: &Playbook,
    scope: &Scope,
    snapshot: &Snapshot,
    guns: &[LeftGun],
    quiet: &BTreeMap<(u32, Gun), String>,
    out: &mut Builder,
) {
    let recycled = Visits::of(playbook, scope).recycled;
    let stands = |own: &&KnownBeacon| !recycled.contains(&own.beacon_id);
    let placed = |own: &KnownBeacon| {
        crate::recycle::own_beacon_id(snapshot, scope.seat().raw(), (own.at.x, own.at.y))
    };
    let gone: BTreeSet<u32> = scope
        .own_beacons()
        .filter(|own| !stands(own))
        .filter_map(placed)
        .collect();
    let covering: Vec<&LeftGun> = guns
        .iter()
        .filter(|gun| gun.fires && gun.home.is_none_or(|home| !gone.contains(&home)))
        .collect();
    for own in scope.own_beacons().filter(stands) {
        let column = (own.at.x, own.at.y);
        let Some(id) = placed(own) else {
            continue;
        };
        let homed: Vec<&LeftGun> = guns
            .iter()
            .filter(|gun| gun.gun != Gun::Core && gun.home == Some(id))
            .collect();
        if homed.is_empty()
            || homed.iter().any(|gun| gun.fires)
            || covering.iter().any(|gun| gun.covers(column))
        {
            continue;
        }
        // Rotes already installed are no row's of the file, so the fact is
        // the file's as a whole.
        let at = match homed.iter().find_map(|gun| quiet.get(&(id, gun.gun))) {
            Some(row) => row.clone(),
            None => pointer::ROOT.to_owned(),
        };
        out.emit(
            Diag::new("W0513", at)
                .arg_text("id", &own.beacon_id)
                .map_ref(own.at),
        );
    }
}

/// The interface row a Fix adds: a scan.
pub(crate) fn scan_row() -> Json {
    Json::Object(vec![(
        String::from("press"),
        Json::Object(vec![(
            String::from("kind"),
            Json::String(String::from("SCAN")),
        )]),
    )])
}

/// One `tamper` row the seat's view can place.
struct Work {
    /// The JSON Pointer of the row's `tamper`.
    row_at: String,
    /// Its step of the route, from 0, or `None` in a rule's response.
    step: Option<usize>,
    /// The enemy Stake's handle.
    beacon: String,
    /// Whether it strips the whole Stake.
    stake: bool,
    /// What the commander works at: the machine, or the key-core.
    target: Voxel,
}

/// How long one piece of work takes.
struct Time {
    /// What it takes as it is priced, or the most it may.
    most: WideMs,
    priced: Priced,
}

/// What a piece of work's time was read from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Priced {
    /// One machine's strip, which has one time.
    Machine,
    /// A whole Stake's, at the grade the view shows it at now: the grade in
    /// force when the work starts sets it.
    Shown(Grade),
    /// A whole Stake's the view does not show: the longest of the three.
    Unseen,
}

impl Work {
    fn time(&self, scope: &Scope, rates: &Rates) -> Time {
        if !self.stake {
            return Time {
                most: WideMs::of(rates.strip_machine()),
                priced: Priced::Machine,
            };
        }
        match scope.enemy_grade(&self.beacon) {
            Some(grade) => Time {
                most: WideMs::of(rates.strip_stake(grade)),
                priced: Priced::Shown(grade),
            },
            None => Time {
                most: WideMs::of(rates.strip_stake_most()),
                priced: Priced::Unseen,
            },
        }
    }
}

/// One visit of the route to a Stake the file names.
struct RouteVisit {
    /// The JSON Pointer of the step's `interface`.
    at: String,
    beacon: String,
    /// It holds no row.
    empty: bool,
}

/// What the passes above read of the playbook's visits.
#[derive(Default)]
struct Visits {
    works: Vec<Work>,
    route: Vec<RouteVisit>,
    /// Each Stake a scan anywhere names.
    scans: BTreeSet<String>,
    /// A scan stands at a visit whose beacon the file does not name.
    scans_unnamed: bool,
    /// Each Stake a row of the route recycles.
    recycled: BTreeSet<String>,
}

impl Visits {
    fn of(playbook: &Playbook, scope: &Scope) -> Visits {
        let mut walked = Walked {
            scope,
            found: Visits::default(),
        };
        walk::walk(playbook, &mut walked);
        walked.found
    }
}

struct Walked<'a> {
    scope: &'a Scope,
    found: Visits,
}

impl Walked<'_> {
    /// The `tamper` row at `at`, where the view can place its target: a
    /// machine's own voxel, or the key-core of a Stake the view holds as an
    /// enemy's. A row out of its place is `E0528` to `E0530`'s.
    fn tamper(
        &self,
        at: &str,
        beacon: Option<&str>,
        row: &pharmakos_proto::gp::v1::TamperRow,
    ) -> Option<Work> {
        let beacon = beacon?;
        let known = self.scope.beacon(beacon)?;
        if known.side == Ownership::Own {
            return None;
        }
        let (stake, target) = match tamper_row::Act::try_from(row.act) {
            Ok(tamper_row::Act::StripStake) => (true, known.at),
            Ok(tamper_row::Act::StripMachine) => (false, row.machine?),
            Ok(tamper_row::Act::Unspecified) | Err(_) => return None,
        };
        Some(Work {
            row_at: at.to_owned(),
            step: arc::step_in_route(at),
            beacon: beacon.to_owned(),
            stake,
            target,
        })
    }
}

impl Visit for Walked<'_> {
    fn interface(&mut self, at: &str, interface: &InterfaceStep) {
        let beacon = match interface
            .beacon
            .as_ref()
            .and_then(|beacon| beacon.r#ref.as_ref())
        {
            Some(pharmakos_proto::gp::v1::beacon_ref::Ref::BeaconId(id)) => Some(id.as_str()),
            Some(_) | None => None,
        };
        let in_route = arc::step_in_route(at).is_some();
        if in_route && let Some(beacon) = beacon {
            self.found.route.push(RouteVisit {
                at: at.to_owned(),
                beacon: beacon.to_owned(),
                empty: interface.rows.is_empty(),
            });
        }
        for (index, row) in interface.rows.iter().enumerate() {
            match row.row.as_ref() {
                Some(interface_row::Row::Press(press))
                    if press.kind == i32::from(press_row::Kind::Scan) =>
                {
                    match beacon {
                        Some(beacon) => {
                            self.found.scans.insert(beacon.to_owned());
                        }
                        None => self.found.scans_unnamed = true,
                    }
                }
                Some(interface_row::Row::Recycle(_)) if in_route => {
                    if let Some(beacon) = beacon {
                        self.found.recycled.insert(beacon.to_owned());
                    }
                }
                Some(interface_row::Row::Tamper(tamper)) => {
                    let row_at =
                        pointer::child(&pointer::at(&pointer::child(at, "rows"), index), "tamper");
                    if let Some(work) = self.tamper(&row_at, beacon, tamper) {
                        self.found.works.push(work);
                    }
                }
                Some(_) | None => {}
            }
        }
    }
}
