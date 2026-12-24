// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's arc warnings (`W0710` to `W0713`; `crates/verifier/src/arc.rs`):
//! what raises each, what a Fix turns the Sentry to, and what raises none.
//! The committed cases pin three reports byte for byte
//! (`w0710_a_sentrys_arc_over_a_beacon`, `w0711_a_sentrys_arc_over_a_haul`,
//! `w0713_a_sentrys_arc_over_a_build_site`); this file holds the readings a
//! case cannot: the rules row written true, a Sentry that stands in the
//! snapshot, and the rows' order.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report."
)]

use pharmakos_proto::gp::api::v1::VerifyReport;
use pharmakos_proto::gp::api::v1::verify_plan::Depth;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_proto::gp::v1::by_richness::Richness;
use pharmakos_sim::knowledge::SeatEconomy;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Kw, Money};
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::snapshot::{SNAPSHOT_VERSION, Snapshot};
use pharmakos_sim::tables::{BeaconId, SeatId, StructureKind};
use pharmakos_sim::world::{World, WorldConfig};
use pharmakos_verifier::{
    Doubt, FeatureKind, Input, KnownBeacon, KnownFeature, Ownership, Roll, Scope, StakeHoldfast,
    verify,
};
use std::path::PathBuf;

fn rules() -> RulesTable {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("rules")
        .join("rules.v1.json");
    RulesTable::load(&path).expect("the shipped rules table")
}

/// The shipped table with `structures.sentry_fires_on_own_keybearer` true.
fn rules_that_fire_on_the_keybearer() -> RulesTable {
    let mut message = rules().message().clone();
    message
        .structures
        .as_mut()
        .expect("the structures block")
        .sentry_fires_on_own_keybearer = true;
    RulesTable::from_message(&message).expect("the edited table")
}

/// A snapshot with no structure in it.
fn empty_snapshot() -> Vec<u8> {
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        ..Snapshot::default()
    }
    .to_bytes()
    .expect("the snapshot encodes")
}

fn own(id: &str, mandate: MandateKind, at: (i32, i32, i32), is_core: bool) -> KnownBeacon {
    KnownBeacon {
        beacon_id: id.to_owned(),
        owner: SeatId::new(0),
        side: Ownership::Own,
        mandate,
        tags: Vec::new(),
        at: Voxel {
            x: at.0,
            y: at.1,
            z: at.2,
        },
        is_core,
    }
}

fn seam(id: &str, at: (i32, i32)) -> KnownFeature {
    KnownFeature {
        feature_id: id.to_owned(),
        kind: FeatureKind::Seam,
        grade: Richness::Standard,
        x: at.0,
        y: at.1,
        live: true,
        covered_by: None,
    }
}

/// A seat with nothing but money and power.
fn bare() -> Scope {
    Scope::new(
        SeatId::new(0),
        SeatEconomy {
            treasury: Money::new(200),
            supply: Kw::new(10),
            draw: Kw::new(4),
        },
    )
}

/// A seat with its core at (80, 11), a Mine beacon at (100, 20) with a seam
/// at (104, 24) inside its sphere, a seam at (200, 60) inside nobody's, and
/// its commander beside the core at (82, 13).
fn scope() -> Scope {
    bare()
        .with_beacon(own("b_01", MandateKind::Build, (80, 11, 55), true))
        .with_beacon(own("b_02", MandateKind::Mine, (100, 20, 58), false))
        .with_feature(seam("seam_104_24", (104, 24)))
        .with_feature(seam("seam_200_60", (200, 60)))
        .with_commander(Voxel {
            x: 82,
            y: 13,
            z: 55,
        })
}

/// A playbook whose route is `route`, a JSON list's inside.
fn playbook(route: &str) -> String {
    format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"case","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{route}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
    )
}

/// One visit to the core, `b_01`, whose rows are `rows`, a JSON list's inside.
fn visit(rows: &str) -> String {
    visit_as("visit", rows)
}

/// [`visit`] under another label, for a route that visits twice.
fn visit_as(label: &str, rows: &str) -> String {
    format!(
        r#"{{"label":"{label}","interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{rows}]}}}}"#
    )
}

/// A row that writes a `blueprint` target at `(x, y, 55)` facing `turns`.
fn target(blueprint: &str, x: i32, y: i32, turns: u32) -> String {
    format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"{blueprint}","anchor":{{"voxel":{{"x":{x},"y":{y},"z":55}}}},"rotation_quarter_turns":{turns}}}}}}}"#
    )
}

/// A row that turns the tower at `(x, y, 55)` to face `turns`.
fn turn(x: i32, y: i32, turns: u32) -> String {
    format!(
        r#"{{"install_rote":{{"turn":{{"tower":{{"x":{x},"y":{y},"z":55}},"rotation_quarter_turns":{turns}}}}}}}"#
    )
}

/// A step that walks to the beacon `id`.
fn walk_to(id: &str) -> String {
    format!(r#"{{"label":"walk","move":{{"to":{{"beacon_anchor":{{"beacon_id":"{id}"}}}}}}}}"#)
}

fn check(text: &str, scope: &Scope, snapshot: &[u8], rules: &RulesTable) -> VerifyReport {
    let input = Input::new(text.as_bytes(), snapshot, scope, rules).expect("the input");
    verify(&input, Depth::Full)
}

/// One arc warning: its code, its pointer, its message and its Fix's title
/// and patch.
struct Arc {
    code: String,
    path: String,
    message: String,
    fix: Option<(String, String)>,
}

/// Each arc warning of a report.
fn arcs(report: &VerifyReport) -> Vec<Arc> {
    report
        .diagnostics
        .iter()
        .filter(|found| matches!(found.code.as_str(), "W0710" | "W0711" | "W0712" | "W0713"))
        .map(|found| Arc {
            code: found.code.clone(),
            path: found.path.clone(),
            message: found.message.clone(),
            fix: found
                .suggestions
                .first()
                .map(|fix| (fix.title.clone(), fix.json_patch.clone())),
        })
        .collect()
}

/// The codes and messages of `found`, for a failure's report.
fn said(found: &[Arc]) -> Vec<(&str, &str, &str)> {
    found
        .iter()
        .map(|arc| (arc.code.as_str(), arc.path.as_str(), arc.message.as_str()))
        .collect()
}

/// The one warning `found` holds.
fn only(found: &[Arc]) -> &Arc {
    assert_eq!(found.len(), 1, "{:?}", said(found));
    found.first().expect("counted")
}

/// The arc warnings of a playbook over the usual seat, the shipped rules and
/// a snapshot with no structure.
fn warned(text: &str) -> Vec<Arc> {
    arcs(&check(text, &scope(), &empty_snapshot(), &rules()))
}

const TARGET_ROTATION: &str =
    "/declarative/route/0/interface/rows/0/add_build_target/target/rotation_quarter_turns";

/// A Sentry east of the core facing west has the core in its arc: `W0710` on
/// the target's rotation, naming the beacon, with a Fix to the first facing
/// clockwise that holds nothing. Facing north, which holds nothing, it raises
/// none.
#[test]
fn a_sentry_facing_its_own_beacon_is_warned_and_its_fix_turns_it_clear() {
    let found = warned(&playbook(&visit(&target("sentry", 88, 11, 3))));
    let arc = only(&found);
    assert_eq!(
        (arc.code.as_str(), arc.path.as_str()),
        ("W0710", TARGET_ROTATION)
    );
    assert_eq!(
        arc.message,
        "the Sentry this target raises will face west, and your beacon b_01 may stand in its \
         arc; a Sentry fires on whatever moves in the quarter in front of it, your own units \
         included, unless its rote spares them."
    );
    assert_eq!(
        arc.fix,
        Some((
            String::from("Turn the Sentry to face north"),
            format!(r#"[{{"op":"add","path":"{TARGET_ROTATION}","value":0}}]"#)
        )),
        "west holds the core, east the Mine beacon and its haul; north, the first clockwise, \
         holds nothing"
    );
    let clear = warned(&playbook(&visit(&target("sentry", 88, 11, 0))));
    assert!(clear.is_empty(), "{:?}", said(&clear));
}

/// Two of the seat's beacons in one arc are one warning that names the first
/// by id and counts the other.
#[test]
fn several_beacons_in_one_arc_are_one_warning_that_counts_them() {
    let scope = scope().with_beacon(own("b_03", MandateKind::Build, (96, 14, 55), false));
    let text = playbook(&visit(&target("sentry", 88, 11, 1)));
    let found = arcs(&check(&text, &scope, &empty_snapshot(), &rules()));
    let beacons: Vec<&Arc> = found.iter().filter(|arc| arc.code == "W0710").collect();
    assert_eq!(beacons.len(), 1, "{:?}", said(&found));
    assert!(
        beacons.iter().all(|arc| arc
            .message
            .contains("and your beacon b_02 and one more of your beacons may stand in its arc")),
        "{:?}",
        said(&found)
    );
}

/// The haul between a Mine beacon and a seam inside its sphere is where its
/// drones walk: a Sentry whose arc the haul crosses is `W0711`, though
/// neither the beacon nor any other holding is in that arc. With no Mine
/// beacon there is no haul, and the same Sentry raises nothing.
#[test]
fn a_haul_across_the_arc_is_warned_and_a_seam_nobody_mines_is_not() {
    let text = playbook(&visit(&target("sentry", 98, 24, 1)));
    let found = warned(&text);
    let arc = only(&found);
    assert_eq!(arc.code, "W0711");
    assert!(
        arc.message.starts_with(
            "the Sentry this target raises will face east, and the haul between b_02 and the \
             Scrap seam (104, 24) may cross its arc;"
        ),
        "{}",
        arc.message
    );
    assert_eq!(
        arc.fix.as_ref().map(|(title, _)| title.as_str()),
        Some("Turn the Sentry to face west"),
        "south holds the Mine beacon; west, the next clockwise, holds nothing"
    );

    let nobody_mines = bare()
        .with_beacon(own("b_01", MandateKind::Build, (80, 11, 55), true))
        .with_beacon(own("b_02", MandateKind::Build, (100, 20, 58), false))
        .with_feature(seam("seam_104_24", (104, 24)));
    let none = arcs(&check(&text, &nobody_mines, &empty_snapshot(), &rules()));
    assert!(none.is_empty(), "{:?}", said(&none));
}

/// A Build site this playbook writes is where its build drones work, and the
/// way to it from the beacon that holds it is where they walk: `W0713`, on
/// the Sentry's row, naming the site.
#[test]
fn a_build_site_in_the_arc_is_warned() {
    // A generator north of the Sentry; the core, which holds both, is west.
    let text = playbook(&visit(&format!(
        "{},{}",
        target("generator", 84, 15, 0),
        target("sentry", 86, 7, 0)
    )));
    let found = warned(&text);
    let arc = only(&found);
    assert_eq!(arc.code, "W0713");
    assert_eq!(
        arc.path,
        "/declarative/route/0/interface/rows/1/add_build_target/target/rotation_quarter_turns"
    );
    assert!(
        arc.message.starts_with(
            "the Sentry this target raises will face north, and the Build site at (84, 15), or \
             the way to it, may lie in its arc;"
        ),
        "{}",
        arc.message
    );
    assert_eq!(
        arc.fix.as_ref().map(|(title, _)| title.as_str()),
        Some("Turn the Sentry to face east")
    );
}

/// The kin rote of `machine` as the Fix writes it.
fn kin_rote(machine: &str) -> String {
    let stranger = if machine == "sentry" {
        "unanswered_in_arc"
    } else {
        "unanswered_in_reach"
    };
    format!(
        r#"{{"id":"{machine}.kin","machine":"{machine}","cards":[{{"label":"a stranger moves","when":{{"{stranger}":{{}}}},"act":{{"fire":{{}}}}}},{{"label":"a friend answers","when":{{"answered":{{}}}},"act":{{"hold_fire":{{}}}}}}]}}"#
    )
}

/// The kin rote of `machine` as an install row: the Fix's own row.
fn kin_row(machine: &str) -> String {
    format!(r#"{{"install_rote":{{"rote":{}}}}}"#, kin_rote(machine))
}

/// Every gun's kin rote in the library is the rote the Ledger's Fix writes
/// for that gun (decisions-log items 305 (4) and 306 (2)), card for card:
/// the Fix writes the rote into its row, so a player who takes the Fix and
/// one who installs the library's rote install the same cards.
#[test]
fn every_library_kin_rote_is_the_rote_the_fix_writes() {
    use pharmakos_proto::gp::v1::Rote;
    let library = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../library/rotes");
    for machine in ["sentry", "autocannon", "mortar", "core"] {
        let name = format!("{machine}.kin.jsonc");
        let text = std::fs::read_to_string(library.join(&name)).expect("the library's rote");
        let json = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let shipped: Rote = pharmakos_proto::json::decode(&json).expect("a rote");
        let fixed: Rote = pharmakos_proto::json::decode(&kin_rote(machine)).expect("a rote");
        assert_eq!(shipped, fixed, "{name}");
    }
}

/// A world with no gun beside seat 0's core, the scope that names the core
/// `b_01`, and the core's voxel.
fn a_core_alone() -> (Vec<u8>, Scope, Voxel) {
    let (snapshot, core, _, _) = a_world_with(None, false);
    let scope = bare().with_beacon(own(
        "b_01",
        MandateKind::Build,
        (core.x, core.y, core.z),
        true,
    ));
    (snapshot, scope, core)
}

/// Every diagnostic of `codes` in a report, as [`Arc`]s.
fn of_codes(report: &VerifyReport, codes: &[&str]) -> Vec<Arc> {
    report
        .diagnostics
        .iter()
        .filter(|found| codes.contains(&found.code.as_str()))
        .map(|found| Arc {
            code: found.code.clone(),
            path: found.path.clone(),
            message: found.message.clone(),
            fix: found
                .suggestions
                .first()
                .map(|fix| (fix.title.clone(), fix.json_patch.clone())),
        })
        .collect()
}

/// An autocannon fires every way round, so the core six columns from it is
/// in its reach: `W0710` on the target, and the Fix installs the kin rote
/// first in the visit. With that row the autocannon spares the seat's own,
/// and nothing is warned.
#[test]
fn a_raised_autocannon_is_warned_on_its_reach_and_offered_its_kin_rote() {
    let (snapshot, scope, core) = a_core_alone();
    let rules = rules();
    let gun = target("autocannon", core.x.saturating_add(6), core.y, 0);
    let report = check(&playbook(&visit(&gun)), &scope, &snapshot, &rules);
    let found = arcs(&report);
    let arc = only(&found);
    assert_eq!(arc.code, "W0710");
    assert_eq!(
        arc.path,
        "/declarative/route/0/interface/rows/0/add_build_target/target"
    );
    assert!(
        arc.message.starts_with(
            "the autocannon this target raises, and your beacon b_01 may stand in its reach; \
             an autocannon fires on whatever moves within its reach, your own units included,"
        ),
        "{}",
        arc.message
    );
    assert_eq!(
        arc.fix.clone(),
        Some((
            "Install `autocannon.kin` first in this visit: the autocannon challenges first and \
             spares your units"
                .to_owned(),
            format!(
                r#"[{{"op":"add","path":"/declarative/route/0/interface/rows/0","value":{}}}]"#,
                kin_row("autocannon")
            )
        ))
    );

    let spared = check(
        &playbook(&visit(&format!("{},{gun}", kin_row("autocannon")))),
        &scope,
        &snapshot,
        &rules,
    );
    let left = of_codes(
        &spared,
        &["W0710", "W0711", "W0712", "W0713", "W0715", "I0008"],
    );
    assert!(left.is_empty(), "{:?}", said(&left));
}

/// The seat's core `b_01` entered by the Ledger, so a vouch row there is
/// one the holdfast pass takes.
fn entered(scope: Scope) -> Scope {
    scope
        .with_holdfast(
            "b_01",
            StakeHoldfast {
                vouched: false,
                entered: true,
                roll: Roll::Off,
                warded: false,
                doubt: Doubt::Clear,
            },
        )
        .expect("the core is in the scope")
}

/// The vouch press, as a row.
const VOUCH: &str = r#"{"press":{"kind":"VOUCH"}}"#;

/// A mortar's shell bursts: unspared it is warned on its reach and its
/// shell's blast. Spared by its kin rote, whose firing card waits for a
/// vouch, it holds its fire at an unkeyed Stake and nothing is said; once a
/// vouch row lets that card fire it is noted (`I0008`), a step lower, since a
/// shell aimed at a stranger may still burst over the seat's own.
#[test]
fn a_mortar_that_spares_its_own_is_noted_for_its_blast() {
    let (snapshot, scope, core) = a_core_alone();
    let scope = entered(scope);
    let rules = rules();
    let gun = target("mortar", core.x.saturating_add(6), core.y, 0);
    let raw = check(&playbook(&visit(&gun)), &scope, &snapshot, &rules);
    let found = arcs(&raw);
    let arc = only(&found);
    assert!(
        arc.message.starts_with(
            "the mortar this target raises, and your beacon b_01 may stand in its reach or its \
             shell's blast; a mortar fires on whatever moves within its reach,"
        ),
        "{}",
        arc.message
    );
    assert!(of_codes(&raw, &["I0008"]).is_empty());

    let unkeyed = check(
        &playbook(&visit(&format!("{},{gun}", kin_row("mortar")))),
        &scope,
        &snapshot,
        &rules,
    );
    let quiet = of_codes(
        &unkeyed,
        &["W0710", "W0711", "W0712", "W0713", "W0715", "I0008"],
    );
    assert!(quiet.is_empty(), "{:?}", said(&quiet));

    let spared = check(
        &playbook(&visit(&format!("{VOUCH},{},{gun}", kin_row("mortar")))),
        &scope,
        &snapshot,
        &rules,
    );
    assert!(arcs(&spared).is_empty(), "{:?}", said(&arcs(&spared)));
    let notes = of_codes(&spared, &["I0008"]);
    let note = only(&notes);
    assert_eq!(
        note.path,
        "/declarative/route/0/interface/rows/2/add_build_target/target"
    );
    assert!(
        note.message.starts_with(
            "the mortar this target raises runs a rote that spares your units, but your beacon \
             b_01 may lie in its reach or its shell's blast;"
        ),
        "{}",
        note.message
    );
    assert_eq!(note.fix, None);
}

/// An autocannon that stands is read from the snapshot as a Sentry is: at the
/// root, on its reach, with the Fix that recycles it.
#[test]
fn a_standing_autocannon_is_read_and_offered_its_recycle() {
    let (snapshot, core, _, gun) = a_world_with(Some(StructureKind::Autocannon), false);
    let scope = bare().with_beacon(own(
        "b_01",
        MandateKind::Build,
        (core.x, core.y, core.z),
        true,
    ));
    let idle = playbook(r#"{"label":"wait","hold":{"ms":1000}}"#);
    let found = arcs(&check(&idle, &scope, &snapshot, &rules()));
    let arc = only(&found);
    assert_eq!((arc.code.as_str(), arc.path.as_str()), ("W0710", ""));
    assert!(
        arc.message.starts_with(&format!(
            "your autocannon at ({}, {}, {}), and your beacon b_01 may stand in its reach;",
            gun.x, gun.y, gun.z
        )),
        "{}",
        arc.message
    );
    assert_eq!(
        arc.fix.as_ref().map(|(title, _)| title.as_str()),
        Some("Recycle the autocannon: visit its beacon first and take it down")
    );
}

/// The core's gun stands down until a row installs a rote that fires there
/// (decisions-log item 303): then its own beacon is in its reach, warned at
/// the root with no Fix, since a core is no structure to recycle.
#[test]
fn a_cores_gun_is_warned_only_once_a_row_installs_a_rote_that_fires() {
    let (snapshot, scope, _) = a_core_alone();
    let rules = rules();
    let idle = playbook(r#"{"label":"wait","hold":{"ms":1000}}"#);
    let quiet = arcs(&check(&idle, &scope, &snapshot, &rules));
    assert!(quiet.is_empty(), "{:?}", said(&quiet));

    let fire = r#"{"install_rote":{"rote":{"id":"core.fire","machine":"core","cards":[{"label":"anything moves","when":{"motion_in_reach":{}},"act":{"fire":{}}}]}}}"#;
    let found = arcs(&check(&playbook(&visit(fire)), &scope, &snapshot, &rules));
    let arc = only(&found);
    assert_eq!((arc.code.as_str(), arc.path.as_str()), ("W0710", ""));
    assert!(
        arc.message.starts_with("your core's gun at ("),
        "{}",
        arc.message
    );
    assert!(
        arc.message.contains(
            "and your beacon b_01 may stand in its reach; a core's gun fires on whatever moves \
             within its reach,"
        ),
        "{}",
        arc.message
    );
    assert_eq!(arc.fix, None);
}

/// Where every other facing holds something the warning carries no Fix.
#[test]
fn a_sentry_ringed_by_its_own_holdings_is_warned_with_no_fix() {
    // The core west, the Mine beacon east, a third beacon north and a fourth
    // south: every arc holds one.
    let scope = scope()
        .with_beacon(own("b_03", MandateKind::Build, (90, 26, 55), false))
        .with_beacon(own("b_04", MandateKind::Build, (90, 6, 55), false));
    let text = playbook(&visit(&target("sentry", 90, 16, 3)));
    let found = arcs(&check(&text, &scope, &empty_snapshot(), &rules()));
    let arc = only(&found);
    assert_eq!(arc.code, "W0710");
    assert_eq!(arc.fix, None, "no facing is clear, so no Fix is offered");
}

/// Every facing a row may leave a Sentry with is warned on that row, and no
/// row silences another's: the Ledger does not know what will stand when a
/// row runs. A turn is read on a Sentry raised in an earlier step, and not on
/// one raised in the same visit, which is not yet there to turn; a second
/// `add_build_target` on a claimed anchor is skipped, as the sim skips it.
#[test]
fn each_row_is_warned_on_the_facing_it_may_leave() {
    let west = target("sentry", 88, 11, 3);
    let north = target("sentry", 88, 11, 0);
    let target_row = TARGET_ROTATION;
    let later_turn =
        "/declarative/route/1/interface/rows/0/install_rote/turn/rotation_quarter_turns";
    let paths =
        |found: &[Arc]| -> Vec<String> { found.iter().map(|arc| arc.path.clone()).collect() };

    // Raised facing the core, and turned clear in a later step: it stands
    // facing the core until that visit, so the target is still warned.
    let turned_clear_later = warned(&playbook(&format!(
        "{},{}",
        visit(&west),
        visit_as("again", &turn(88, 11, 0))
    )));
    assert_eq!(
        paths(&turned_clear_later),
        vec![target_row],
        "{:?}",
        said(&turned_clear_later)
    );

    // Raised clear, and turned to face the core in a later step: the turn is
    // warned, in its own words.
    let turned_west_later = warned(&playbook(&format!(
        "{},{}",
        visit(&north),
        visit_as("again", &turn(88, 11, 3))
    )));
    let arc = only(&turned_west_later);
    assert_eq!(arc.path, later_turn);
    assert!(
        arc.message
            .starts_with("the Sentry this row turns will face west, and your beacon b_01"),
        "{}",
        arc.message
    );
    assert_eq!(
        arc.fix,
        Some((
            String::from("Turn the Sentry to face north"),
            format!(r#"[{{"op":"add","path":"{later_turn}","value":0}}]"#)
        ))
    );

    // A turn in the same visit as the target finds no Sentry yet: it is not
    // read, whichever way it would turn it.
    let same_visit_clear = warned(&playbook(&visit(&format!("{west},{}", turn(88, 11, 0)))));
    assert_eq!(
        paths(&same_visit_clear),
        vec![target_row],
        "{:?}",
        said(&same_visit_clear)
    );
    let same_visit_west = warned(&playbook(&visit(&format!("{north},{}", turn(88, 11, 3)))));
    assert!(same_visit_west.is_empty(), "{:?}", said(&same_visit_west));

    // A turn before the step that raises its Sentry, and a turn on a tower
    // where nothing stands and nothing is raised, turn nothing.
    let too_soon = warned(&playbook(&format!(
        "{},{}",
        visit(&turn(88, 11, 3)),
        visit_as("again", &north)
    )));
    assert!(too_soon.is_empty(), "{:?}", said(&too_soon));
    let no_tower = warned(&playbook(&visit(&turn(88, 11, 3))));
    assert!(no_tower.is_empty(), "{:?}", said(&no_tower));

    // Two added targets on one anchor: the first claims it, the second is
    // skipped.
    let claimed = warned(&playbook(&visit(&format!("{west},{north}"))));
    assert_eq!(paths(&claimed), vec![target_row], "{:?}", said(&claimed));
    let claimed_clear = warned(&playbook(&visit(&format!("{north},{west}"))));
    assert!(claimed_clear.is_empty(), "{:?}", said(&claimed_clear));
}

/// A Build settings row's target is read as an `add_build_target` row's is.
#[test]
fn a_build_settings_rows_sentry_is_read() {
    let row = r#"{"set_mandate_settings":{"build":{"targets":[{"blueprint_id":"sentry","anchor":{"voxel":{"x":88,"y":11,"z":55}},"rotation_quarter_turns":3}],"rebuild_destroyed":true,"terraform":"NONE"}}}"#;
    let found = warned(&playbook(&visit(row)));
    let arc = only(&found);
    assert_eq!(arc.code, "W0710");
    assert_eq!(
        arc.path,
        "/declarative/route/0/interface/rows/0/set_mandate_settings/build/targets/0/rotation_quarter_turns"
    );
}

/// The route is a hazard only under a table whose Sentries fire on their own
/// seat's Keybearer. Under the shipped one the playbook raises nothing; with
/// the row written true the walk from the core to the Mine beacon, which
/// passes in front of the Sentry, is `W0712` on the step the leg walks to,
/// and a second leg back the same way is counted.
#[test]
fn a_route_through_an_arc_is_warned_only_where_a_sentry_fires_on_its_keybearer() {
    // A Sentry at (92, 22) facing south watches the ground between the core
    // at (80, 11) and the Mine beacon at (100, 20); no holding is in that arc.
    let sentry = visit(&target("sentry", 92, 22, 2));
    let there = playbook(&format!("{sentry},{}", walk_to("b_02")));
    let shipped = warned(&there);
    assert!(shipped.is_empty(), "{:?}", said(&shipped));

    let fires = rules_that_fire_on_the_keybearer();
    let found = arcs(&check(&there, &scope(), &empty_snapshot(), &fires));
    let arc = only(&found);
    assert_eq!(arc.code, "W0712");
    assert!(
        arc.message.starts_with(
            "the Sentry this target raises will face south, and your Keybearer's walk to step 2 \
             may cross its arc;"
        ),
        "{}",
        arc.message
    );
    assert_eq!(
        arc.fix.as_ref().map(|(title, _)| title.as_str()),
        Some("Turn the Sentry to face north"),
        "west holds the core; north, the next clockwise, holds nothing"
    );

    let and_back = playbook(&format!("{sentry},{},{}", walk_to("b_02"), walk_to("b_01")));
    let found = arcs(&check(&and_back, &scope(), &empty_snapshot(), &fires));
    assert!(
        only(&found).message.contains(
            "your Keybearer's walk to step 2, and one more leg of the route, may cross its arc"
        ),
        "{:?}",
        said(&found)
    );
}

/// The arc warnings are the FULL depth's: a QUICK report carries none.
#[test]
fn the_arc_warnings_are_fulls() {
    let text = playbook(&visit(&target("sentry", 88, 11, 3)));
    let scope = scope();
    let snapshot = empty_snapshot();
    let rules = rules();
    let input = Input::new(text.as_bytes(), &snapshot, &scope, &rules).expect("the input");
    let found = arcs(&verify(&input, Depth::Quick));
    assert!(found.is_empty(), "{:?}", said(&found));
}

/// A place off the map is `E0402`'s and is not read. A Sentry four columns
/// past the map's east edge, facing a beacon just inside it, raises nothing,
/// where the same Sentry on the edge is warned; and a leg to a place far off
/// the map is not walked, though it would pass in front of a Sentry.
#[test]
fn a_place_off_the_map_is_not_read() {
    let edge = scope().with_beacon(own("b_05", MandateKind::Build, (380, 11, 55), false));
    let facing_it = |x: i32| {
        let text = playbook(&visit(&target("sentry", x, 11, 3)));
        arcs(&check(&text, &edge, &empty_snapshot(), &rules()))
    };
    assert_eq!(
        only(&facing_it(383)).code,
        "W0710",
        "on the map's last column"
    );
    let off = facing_it(388);
    assert!(off.is_empty(), "{:?}", said(&off));

    let fires = rules_that_fire_on_the_keybearer();
    let far = playbook(&format!(
        r#"{},{{"label":"walk","move":{{"to":{{"voxel":{{"x":2000000000,"y":16,"z":55}}}}}}}}"#,
        visit(&target("sentry", 92, 22, 2))
    ));
    let found = arcs(&check(&far, &scope(), &empty_snapshot(), &fires));
    assert!(found.is_empty(), "{:?}", said(&found));
}

/// A playbook past the size budget is not read for arcs: `E0110` refuses it,
/// and the work this pass does is bounded by the budget.
#[test]
fn a_playbook_past_the_size_budget_is_not_read() {
    let rows: Vec<String> = (0..200)
        .map(|index| target("sentry", 88, 11_i32.saturating_add(index), 3))
        .collect();
    let report = check(
        &playbook(&visit(&rows.join(","))),
        &scope(),
        &empty_snapshot(),
        &rules(),
    );
    assert!(
        report.diagnostics.iter().any(|found| found.code == "E0110"),
        "the fixture is past the budget"
    );
    let found = arcs(&report);
    assert!(found.is_empty(), "{:?}", said(&found));
}

/// A world with seat 0's Sentry eight columns south of its core, facing north
/// as built, as snapshot bytes; with the core's voxel and the Sentry's.
fn a_world_with_a_standing_sentry() -> (Vec<u8>, Voxel, Voxel) {
    let (snapshot, core, _, sentry) = a_world_with_a_second_beacon(false);
    (snapshot, core, sentry)
}

/// [`a_world_with_a_standing_sentry`], and, when `second` is set, a second
/// Build beacon of seat 0's own 20 voxels east of the core, the Sentry still
/// homed to the core: the snapshot, the core, the second beacon and the
/// Sentry.
fn a_world_with_a_second_beacon(second: bool) -> (Vec<u8>, Voxel, Voxel, Voxel) {
    a_world_with(Some(StructureKind::Sentry), second)
}

/// [`a_world_with_a_second_beacon`] with a gun of `gun`'s kind, or none,
/// eight columns south of the core: the snapshot, the core, the second
/// beacon and the gun's voxel (where it stands, or would).
fn a_world_with(gun: Option<StructureKind>, second: bool) -> (Vec<u8>, Voxel, Voxel, Voxel) {
    let config = WorldConfig {
        match_seed: 0x00F1_2E00_C0DE_0001,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![60_000],
            round_limit: 3,
            first_round: None,
        },
    };
    let mut world = World::new(&config).expect("the world generates");
    let row = (0..world.beacons().ids().len())
        .find(|row| world.beacons().seats().get(*row) == Some(&0))
        .expect("seat 0's core");
    let core = BeaconId::new(world.beacons().ids().get(row).copied().expect("its id"));
    let [x, y, z] = world
        .beacons()
        .positions()
        .get(row)
        .copied()
        .expect("its place")
        .map(Fx::floor_voxels);
    let stand = world.standing_point([x, y.saturating_sub(8), 0]);
    if let Some(gun) = gun {
        world
            .raise_structure(SeatId::new(0), core, gun, stand)
            .expect("room for the gun");
    }
    let place = world.standing_point([x.saturating_add(20), y, 0]);
    if second {
        world
            .place_beacon_directly(
                SeatId::new(0),
                place,
                pharmakos_sim::seams::MandateKind::Build,
                1,
            )
            .expect("room for a second beacon");
    }
    let [px, py, pz] = place.map(Fx::floor_voxels);
    let [sx, sy, sz] = stand.map(Fx::floor_voxels);
    let bytes = Snapshot::capture(&world)
        .expect("a world between ticks")
        .to_bytes()
        .expect("it encodes");
    (
        bytes,
        Voxel { x, y, z },
        Voxel {
            x: px,
            y: py,
            z: pz,
        },
        Voxel {
            x: sx,
            y: sy,
            z: sz,
        },
    )
}

/// A Sentry that stands, which no row of the route re-faces, is read from the
/// snapshot and warned at the root, with no Fix: turning it takes a visit.
/// A turn naming its voxel, or a Build settings row's target on its anchor,
/// re-faces it: the root warning goes and the row is warned on the facing it
/// writes. An added target on its anchor is skipped by the sim and a turn at
/// another height names no Sentry: neither is read, and the root warning
/// stays.
#[test]
fn a_sentry_that_stands_is_read_from_the_snapshot() {
    let (snapshot, core, sentry) = a_world_with_a_standing_sentry();
    let scope = bare().with_beacon(own(
        "b_01",
        MandateKind::Build,
        (core.x, core.y, core.z),
        true,
    ));
    let rules = rules();
    let with_rows = |rows: &str| arcs(&check(&playbook(&visit(rows)), &scope, &snapshot, &rules));
    let idle = playbook(r#"{"label":"wait","hold":{"ms":1000}}"#);
    let found = arcs(&check(&idle, &scope, &snapshot, &rules));
    let arc = only(&found);
    assert_eq!((arc.code.as_str(), arc.path.as_str()), ("W0710", ""));
    assert!(
        arc.message.starts_with(&format!(
            "your Sentry at ({}, {}, {}), which an install row's turn at a visit to its beacon re-faces, \
             faces north, and your beacon b_01 may stand in its arc;",
            sentry.x, sentry.y, sentry.z
        )),
        "{}",
        arc.message
    );
    assert!(arc.fix.is_some(), "the recycle Fix: see the test below");

    // A turn naming its voxel.
    let turn_to = |z: i32, turns: u32| {
        format!(
            r#"{{"install_rote":{{"turn":{{"tower":{{"x":{},"y":{},"z":{z}}},"rotation_quarter_turns":{turns}}}}}}}"#,
            sentry.x, sentry.y
        )
    };
    let clear = with_rows(&turn_to(sentry.z, 2));
    assert!(
        clear.is_empty(),
        "turned south, away from the core: {:?}",
        said(&clear)
    );
    let still = with_rows(&turn_to(sentry.z, 0));
    let arc = only(&still);
    assert_eq!(
        arc.path,
        "/declarative/route/0/interface/rows/0/install_rote/turn/rotation_quarter_turns"
    );
    assert!(
        arc.message
            .starts_with("the Sentry this row turns will face north"),
        "{}",
        arc.message
    );
    assert!(arc.fix.is_some(), "a row is there to fix");

    // A Build settings row whose target is on its anchor turns it.
    let settings = |turns: u32| {
        format!(
            r#"{{"set_mandate_settings":{{"build":{{"targets":[{{"blueprint_id":"sentry","anchor":{{"voxel":{{"x":{},"y":{},"z":{}}}}},"rotation_quarter_turns":{turns}}}],"rebuild_destroyed":true,"terraform":"NONE"}}}}}}"#,
            sentry.x, sentry.y, sentry.z
        )
    };
    let reset_clear = with_rows(&settings(2));
    assert!(reset_clear.is_empty(), "{:?}", said(&reset_clear));

    let reset_north = with_rows(&settings(0));
    let arc = only(&reset_north);
    assert!(
        arc.path
            .ends_with("/set_mandate_settings/build/targets/0/rotation_quarter_turns"),
        "{}",
        arc.path
    );
    assert!(
        arc.message
            .starts_with("the Sentry this target turns will face north"),
        "{}",
        arc.message
    );

    // An added target on its column is not written by the sim: nothing is
    // said of the row, and the Sentry is still warned as it stands.
    let added = format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"sentry","anchor":{{"voxel":{{"x":{},"y":{},"z":{}}}}},"rotation_quarter_turns":2}}}}}}"#,
        sentry.x, sentry.y, sentry.z
    );
    let skipped = with_rows(&added);
    assert_eq!(only(&skipped).path, "", "{:?}", said(&skipped));

    // The same bytes read for another seat hold no Sentry of its own.
    let theirs = Scope::new(
        SeatId::new(1),
        SeatEconomy {
            treasury: Money::new(200),
            supply: Kw::new(10),
            draw: Kw::new(4),
        },
    )
    .with_beacon(KnownBeacon {
        owner: SeatId::new(1),
        ..own("b_01", MandateKind::Build, (core.x, core.y, core.z), true)
    });
    let found = arcs(&check(&idle, &theirs, &snapshot, &rules));
    assert!(found.is_empty(), "{:?}", said(&found));
}

/// A Sentry that stands has no row to turn, so its warning's Fix recycles it:
/// a visit to its beacon, first in the route (decisions-log item 249). A
/// `recycle_structure` row of the route on its column, at any height, takes
/// it down, and its warning goes.
#[test]
fn a_standing_sentry_is_offered_its_recycle_and_a_recycle_silences_it() {
    let (snapshot, core, sentry) = a_world_with_a_standing_sentry();
    let scope = bare().with_beacon(own(
        "b_01",
        MandateKind::Build,
        (core.x, core.y, core.z),
        true,
    ));
    let rules = rules();
    let with_rows = |rows: &str| arcs(&check(&playbook(&visit(rows)), &scope, &snapshot, &rules));
    let idle = playbook(r#"{"label":"wait","hold":{"ms":1000}}"#);
    let found = arcs(&check(&idle, &scope, &snapshot, &rules));
    let arc = only(&found);
    let (title, patch) = arc.fix.clone().expect("the recycle Fix");
    assert_eq!(
        title,
        "Recycle the Sentry: visit its beacon first and take it down"
    );
    assert_eq!(
        patch,
        format!(
            r#"[{{"op":"add","path":"/declarative/route/0","value":{{"label":"recycle the Sentry","interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{{"recycle_structure":{{"structure":{{"x":{},"y":{},"z":{}}}}}}}]}}}}}}]"#,
            sentry.x, sentry.y, sentry.z
        )
    );
    // A recycle of it in the route, named at any height, takes it down.
    let recycled = with_rows(&format!(
        r#"{{"recycle_structure":{{"structure":{{"x":{},"y":{},"z":{}}}}}}}"#,
        sentry.x,
        sentry.y,
        sentry.z.saturating_add(4)
    ));
    assert!(recycled.is_empty(), "recycled: {:?}", said(&recycled));
}

/// A standing Sentry is found by its column, at any height a row writes, as
/// the sim finds its target (decisions-log item 247): a turn at another
/// height turns it, and a settings row's target at another height carries
/// it and turns it.
#[test]
fn a_standing_sentry_is_found_by_its_column() {
    let (snapshot, core, sentry) = a_world_with_a_standing_sentry();
    let scope = bare().with_beacon(own(
        "b_01",
        MandateKind::Build,
        (core.x, core.y, core.z),
        true,
    ));
    let rules = rules();
    let with_rows = |rows: &str| arcs(&check(&playbook(&visit(rows)), &scope, &snapshot, &rules));
    let turned = with_rows(&format!(
        r#"{{"install_rote":{{"turn":{{"tower":{{"x":{},"y":{},"z":{}}},"rotation_quarter_turns":2}}}}}}"#,
        sentry.x,
        sentry.y,
        sentry.z.saturating_add(4)
    ));
    assert!(
        turned.is_empty(),
        "turned south, away from the core: {:?}",
        said(&turned)
    );
    let carried = with_rows(&format!(
        r#"{{"set_mandate_settings":{{"build":{{"targets":[{{"blueprint_id":"sentry","anchor":{{"voxel":{{"x":{},"y":{},"z":{}}}}},"rotation_quarter_turns":0}}],"rebuild_destroyed":true,"terraform":"NONE"}}}}}}"#,
        sentry.x,
        sentry.y,
        sentry.z.saturating_add(6)
    ));
    let arc = only(&carried);
    assert!(
        arc.message
            .starts_with("the Sentry this target turns will face north"),
        "{}",
        arc.message
    );
}

/// The world of [`a_world_with_a_second_beacon`] with both of seat 0's
/// beacons in its scope: `b_01` the core, the Sentry's home, and `b_02` the
/// second beacon.
fn two_beacons() -> (Vec<u8>, Scope, Voxel) {
    let (snapshot, core, second, sentry) = a_world_with_a_second_beacon(true);
    let scope = bare()
        .with_beacon(own(
            "b_01",
            MandateKind::Build,
            (core.x, core.y, core.z),
            true,
        ))
        .with_beacon(own(
            "b_02",
            MandateKind::Build,
            (second.x, second.y, second.z),
            false,
        ));
    (snapshot, scope, sentry)
}

/// A visit to `beacon` whose rows are `rows`.
fn visit_at(beacon: &str, rows: &str) -> String {
    format!(r#"{{"label":"visit","interface":{{"beacon":{beacon},"rows":[{rows}]}}}}"#)
}

/// A turn of the tower at `sentry` to face `turns`.
fn turn_of(sentry: Voxel, turns: u32) -> String {
    format!(
        r#"{{"install_rote":{{"turn":{{"tower":{{"x":{},"y":{},"z":{}}},"rotation_quarter_turns":{turns}}}}}}}"#,
        sentry.x, sentry.y, sentry.z
    )
}

/// Whether the standing Sentry's own warning, at the file's root, is among
/// `found`.
fn root_warned(found: &[Arc]) -> bool {
    found
        .iter()
        .any(|arc| arc.code == "W0710" && arc.path.is_empty())
}

/// A turn finds its Sentry by its column and by the beacon it is homed to, as
/// the sim's turn does (decisions-log item 250). At a visit to its home, the
/// core, it re-faces the Sentry and the root warning goes; at a visit to the
/// seat's second beacon it turns nothing, so the root warning stays and the
/// turn is not read; and a visit the file leaves to the Push (a selector)
/// may be at its home, so it is read.
#[test]
fn a_turn_reaches_a_standing_sentry_only_at_its_own_beacon() {
    let (snapshot, scope, sentry) = two_beacons();
    let rules = rules();
    let found = |beacon: &str| {
        arcs(&check(
            &playbook(&visit_at(beacon, &turn_of(sentry, 2))),
            &scope,
            &snapshot,
            &rules,
        ))
    };
    let home = found(r#"{"beacon_id":"b_01"}"#);
    assert!(!root_warned(&home), "{:?}", said(&home));
    let elsewhere = found(r#"{"beacon_id":"b_02"}"#);
    let arc = only(&elsewhere);
    assert_eq!(
        (arc.code.as_str(), arc.path.as_str()),
        ("W0710", ""),
        "the root warning stays and the turn is not read: {:?}",
        said(&elsewhere)
    );
    let chosen = found(r#"{"safest":{}}"#);
    assert!(!root_warned(&chosen), "{:?}", said(&chosen));
}

/// A beacon the scope names but the snapshot does not place is no beacon a
/// Sentry that stands now is homed to: a turn there turns nothing in the
/// Push, so it silences nothing.
#[test]
fn a_turn_at_a_beacon_the_snapshot_does_not_place_leaves_the_sentry_warned() {
    let (snapshot, scope, sentry) = two_beacons();
    let scope = scope.with_beacon(own(
        "b_03",
        MandateKind::Build,
        (sentry.x.saturating_sub(30), sentry.y, sentry.z),
        false,
    ));
    let found = arcs(&check(
        &playbook(&visit_at(r#"{"beacon_id":"b_03"}"#, &turn_of(sentry, 2))),
        &scope,
        &snapshot,
        &rules(),
    ));
    let arc = only(&found);
    assert_eq!((arc.code.as_str(), arc.path.as_str()), ("W0710", ""));
}

/// A rule's response that turns the Sentry at the wrong beacon adds no
/// facing to warn on: the sim fails it, so it is not read.
#[test]
fn a_turn_at_another_beacon_in_a_rule_adds_no_facing() {
    let (snapshot, scope, sentry) = two_beacons();
    let body = visit_at(r#"{"beacon_id":"b_02"}"#, &turn_of(sentry, 0));
    let text = format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"case","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{{"label":"wait","hold":{{"ms":1000}}}}],"handlers":[{{"id":"face","when":{{"enemy_units_near":{{"near":{{"beacon_anchor":{{"beacon_id":"b_01"}}}},"radius_voxels":30,"count":{{"op":"GE","value":1}}}}}},"body":[{body}],"resume":"CONTINUE","max_fires":1}}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
    );
    let found = arcs(&check(&text, &scope, &snapshot, &rules()));
    assert!(
        found.iter().all(|arc| arc.path.is_empty()),
        "only the root warning: {:?}",
        said(&found)
    );
    assert!(root_warned(&found), "{:?}", said(&found));
}

/// A Build settings row at another beacon whose list writes a Sentry on the
/// standing Sentry's column does not re-face it: the sim turns only a
/// structure the edited list itself keeps standing, and this one is homed to
/// the core, so the root warning stays.
#[test]
fn a_settings_row_at_another_beacon_leaves_the_sentry_warned() {
    let (snapshot, scope, sentry) = two_beacons();
    let row = format!(
        r#"{{"set_mandate_settings":{{"build":{{"targets":[{{"blueprint_id":"sentry","anchor":{{"voxel":{{"x":{},"y":{},"z":{}}}}},"rotation_quarter_turns":2}}],"rebuild_destroyed":true,"terraform":"NONE"}}}}}}"#,
        sentry.x, sentry.y, sentry.z
    );
    let rules = rules();
    let found = |beacon: &str| {
        arcs(&check(
            &playbook(&visit_at(beacon, &row)),
            &scope,
            &snapshot,
            &rules,
        ))
    };
    let elsewhere = found(r#"{"beacon_id":"b_02"}"#);
    let arc = only(&elsewhere);
    assert_eq!(
        (arc.code.as_str(), arc.path.as_str()),
        ("W0710", ""),
        "{:?}",
        said(&elsewhere)
    );
    let home = found(r#"{"beacon_id":"b_01"}"#);
    assert!(!root_warned(&home), "{:?}", said(&home));
}

/// A Sentry this playbook raises at one beacon is not turned by a later
/// visit to another: the sim fails that turn, so its facing is not read.
#[test]
fn a_turn_of_a_raised_sentry_at_another_beacon_is_not_read() {
    let (snapshot, scope, sentry) = two_beacons();
    let (x, y) = (sentry.x.saturating_add(4), sentry.y);
    let raise = visit_at(r#"{"beacon_id":"b_01"}"#, &target("sentry", x, y, 2));
    let turned = |beacon: &str| {
        let text = playbook(&format!(
            "{raise},{}",
            visit_at(beacon, &turn(x, y, 0)).replace(r#""label":"visit""#, r#""label":"turn""#)
        ));
        arcs(&check(&text, &scope, &snapshot, &rules()))
    };
    let on_turn = |found: &[Arc]| {
        found
            .iter()
            .any(|arc| arc.path.starts_with("/declarative/route/1/"))
    };
    let elsewhere = turned(r#"{"beacon_id":"b_02"}"#);
    assert!(!on_turn(&elsewhere), "{:?}", said(&elsewhere));
    let home = turned(r#"{"beacon_id":"b_01"}"#);
    assert!(
        on_turn(&home),
        "the turn at its own beacon is read: {:?}",
        said(&home)
    );
}

/// A core mines when its starting mining drone is homed to it, whatever its
/// mandate (the sim's `mining::mines`; item 127 (6)), so its haul is read as a
/// Mine beacon's is: a Sentry whose arc a core's haul crosses is warned
/// (`W0711`). The same playbook over a snapshot with no drone homed to the
/// core raises nothing, as a Build beacon that does not mine (item 245).
#[test]
fn a_core_its_mining_drone_is_homed_to_is_read_as_mining() {
    let config = WorldConfig {
        match_seed: 0x00F1_2E00_C0DE_0001,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![60_000],
            round_limit: 3,
            first_round: None,
        },
    };
    let world = World::new(&config).expect("the world generates");
    let row = (0..world.beacons().ids().len())
        .find(|row| world.beacons().seats().get(*row) == Some(&0))
        .expect("seat 0's core");
    let [x, y, z] = world
        .beacons()
        .positions()
        .get(row)
        .copied()
        .expect("its place")
        .map(Fx::floor_voxels);
    let snapshot = Snapshot::capture(&world)
        .expect("a world between ticks")
        .to_bytes()
        .expect("it encodes");
    let seam_at = (x.saturating_add(8), y.saturating_add(8));
    let scope = bare()
        .with_beacon(own("b_00", MandateKind::Build, (x, y, z), true))
        .with_feature(seam("seam_core", seam_at));
    // Facing east from six columns west of the seam: the seam and the end of
    // the core's haul to it are in the arc, the core is not.
    let text = playbook(&visit(&target(
        "sentry",
        seam_at.0.saturating_sub(6),
        seam_at.1,
        1,
    )));
    let rules = rules();
    let found = arcs(&check(&text, &scope, &snapshot, &rules));
    assert!(
        found
            .iter()
            .any(|arc| arc.code == "W0711" && arc.message.contains("between b_00 and")),
        "the core's haul is read: {:?}",
        said(&found)
    );
    let none = arcs(&check(&text, &scope, &empty_snapshot(), &rules));
    assert!(
        none.iter().all(|arc| arc.code != "W0711"),
        "no drone is homed to the core: {:?}",
        said(&none)
    );
}

/// `W0503` (decisions-log item 249) reads the snapshot: a
/// `recycle_structure` row on the column of a structure of the beacon's that
/// stands there says nothing, and one on a column the snapshot shows empty
/// and no row builds on is warned.
#[test]
fn a_recycle_reads_the_snapshots_structures() {
    let (snapshot, core, sentry) = a_world_with_a_standing_sentry();
    let scope = bare().with_beacon(own(
        "b_01",
        MandateKind::Build,
        (core.x, core.y, core.z),
        true,
    ));
    let rules = rules();
    let codes = |x: i32, y: i32| {
        let row = format!(
            r#"{{"recycle_structure":{{"structure":{{"x":{x},"y":{y},"z":{}}}}}}}"#,
            sentry.z.saturating_add(3)
        );
        check(&playbook(&visit(&row)), &scope, &snapshot, &rules)
            .diagnostics
            .iter()
            .map(|found| found.code.clone())
            .collect::<Vec<_>>()
    };
    let standing = codes(sentry.x, sentry.y);
    assert!(!standing.iter().any(|code| code == "W0503"), "{standing:?}");
    let empty = codes(sentry.x.saturating_add(3), sentry.y.saturating_add(3));
    assert!(empty.iter().any(|code| code == "W0503"), "{empty:?}");
}

/// A shot that takes a marked contact first needs Commissioned (M5): at a
/// Stake this playbook only vouches the card never acts, so the mortar spares
/// the seat's own; a commission row there wakes it, and the arc is warned.
#[test]
fn a_commission_row_wakes_a_marked_first_shot_and_is_warned() {
    let (snapshot, scope, core) = a_core_alone();
    let scope = entered(scope);
    let rules = rules();
    let rote = r#"{"install_rote":{"rote":{"id":"mortar.marked","machine":"mortar","cards":[{"label":"marked first","when":{"motion_in_reach":{}},"act":{"fire":{"choose":"MARKED_FIRST"}}}]}}}"#;
    let gun = target("mortar", core.x.saturating_add(6), core.y, 0);
    let vouched = check(
        &playbook(&visit(&format!("{VOUCH},{rote},{gun}"))),
        &scope,
        &snapshot,
        &rules,
    );
    assert!(arcs(&vouched).is_empty(), "{:?}", said(&arcs(&vouched)));
    let commissioned = check(
        &playbook(&visit(&format!(
            r#"{VOUCH},{{"press":{{"kind":"COMMISSION"}}}},{rote},{gun}"#
        ))),
        &scope,
        &snapshot,
        &rules,
    );
    assert!(
        !arcs(&commissioned).is_empty(),
        "{:?}",
        commissioned
            .diagnostics
            .iter()
            .map(|d| (d.code.clone(), d.path.clone()))
            .collect::<Vec<_>>()
    );
}

/// A mortar whose rote holds no card that fires stands down: it spares the
/// seat's own and fires at nothing, so its shell bursts over nobody and no
/// note is said, vouched or not.
#[test]
fn a_mortar_that_stands_down_is_not_noted() {
    let (snapshot, scope, core) = a_core_alone();
    let scope = entered(scope);
    let quiet = r#"{"install_rote":{"rote":{"id":"mortar.quiet","machine":"mortar","cards":[{"label":"hold","when":{"answered":{}},"act":{"hold_fire":{}}}]}}}"#;
    let gun = target("mortar", core.x.saturating_add(6), core.y, 0);
    let report = check(
        &playbook(&visit(&format!("{VOUCH},{quiet},{gun}"))),
        &scope,
        &snapshot,
        &rules(),
    );
    let said_here = of_codes(
        &report,
        &["W0710", "W0711", "W0712", "W0713", "W0715", "I0008"],
    );
    assert!(said_here.is_empty(), "{:?}", said(&said_here));
}

/// The basic Sentry rote, which fires on whatever moves in its arc.
const SENTRY_BASIC: &str = r#"{"id":"sentry.basic","machine":"sentry","cards":[{"label":"anything that moves","when":{"motion_in_arc":{}},"act":{"fire":{}}}]}"#;

/// A turn whose own row installs the rote that fires on the seat's own
/// units, with every facing holding a beacon of the seat's so that no turn
/// clears it: a kin row added first in the visit would be followed by that
/// rote, which changes nothing, so the Fix puts the kin rote in that row's
/// place.
#[test]
fn a_turn_whose_own_row_installs_a_rote_that_fires_on_its_own_is_offered_the_kin_rote_in_place() {
    let (snapshot, scope, sentry) = two_beacons();
    // The core stands north of the Sentry; three more beacons ring it.
    let ring = |id: &str, dx: i32, dy: i32| {
        own(
            id,
            MandateKind::Build,
            (
                sentry.x.saturating_add(dx),
                sentry.y.saturating_add(dy),
                sentry.z,
            ),
            false,
        )
    };
    let scope = scope
        .with_beacon(ring("b_03", 10, 0))
        .with_beacon(ring("b_04", -10, 0))
        .with_beacon(ring("b_05", 0, -10));
    let rules = rules();
    let row = |turns: u32| {
        format!(
            r#"{{"install_rote":{{"rote":{SENTRY_BASIC},"turn":{{"tower":{{"x":{},"y":{},"z":{}}},"rotation_quarter_turns":{turns}}}}}}}"#,
            sentry.x, sentry.y, sentry.z
        )
    };
    let turned = "/declarative/route/0/interface/rows/0/install_rote/turn/rotation_quarter_turns";
    let warned: Vec<Arc> = (0..4)
        .flat_map(|turns| {
            arcs(&check(
                &playbook(&visit_at(r#"{"beacon_id":"b_01"}"#, &row(turns))),
                &scope,
                &snapshot,
                &rules,
            ))
        })
        .filter(|arc| arc.path == turned)
        .collect();
    let arc = warned.first().expect("some facing of the turn is warned");
    let (title, patch) = arc.fix.clone().expect("the in-place Fix");
    assert_eq!(
        title,
        "Install `sentry.kin` in this row in place of its rote: the Sentry challenges first and \
         spares your units"
    );
    assert!(
        patch.starts_with(
            r#"[{"op":"add","path":"/declarative/route/0/interface/rows/0/install_rote/rote","value":{"id":"sentry.kin","#
        ),
        "{patch}"
    );
}

/// A gun raised at a visit the file leaves to the Push (a selector) has a
/// home the Push binds: the kin rote's Fix would land at a Stake the Ledger
/// cannot name, so the warning carries none.
#[test]
fn a_gun_raised_at_a_chosen_beacon_is_warned_with_no_kin_fix() {
    let (snapshot, scope, core) = a_core_alone();
    let gun = target("autocannon", core.x.saturating_add(6), core.y, 0);
    let found = arcs(&check(
        &playbook(&visit_at(r#"{"safest":{}}"#, &gun)),
        &scope,
        &snapshot,
        &rules(),
    ));
    for arc in &found {
        assert_eq!(arc.fix, None, "{:?}", said(&found));
    }
}

/// A recycle row on the core's own column takes nothing down: the core is
/// no structure. An armed core's gun stays warned beside it.
#[test]
fn a_recycle_on_the_cores_column_leaves_an_armed_core_warned() {
    let (snapshot, scope, core) = a_core_alone();
    let fire = r#"{"install_rote":{"rote":{"id":"core.fire","machine":"core","cards":[{"label":"anything moves","when":{"motion_in_reach":{}},"act":{"fire":{}}}]}}}"#;
    let recycle = format!(
        r#"{{"recycle_structure":{{"structure":{{"x":{},"y":{},"z":{}}}}}}}"#,
        core.x, core.y, core.z
    );
    let found = arcs(&check(
        &playbook(&visit(&format!("{fire},{recycle}"))),
        &scope,
        &snapshot,
        &rules(),
    ));
    let arc = only(&found);
    assert_eq!((arc.code.as_str(), arc.path.as_str()), ("W0710", ""));
    assert!(
        arc.message.starts_with("your core's gun at ("),
        "{}",
        arc.message
    );
}

// ---------------------------------------------------------------------------
// One list of guns: a gun raised in place of a recycled one
// ---------------------------------------------------------------------------

/// The five codes this pass raises on a gun.
const ARC_CODES: [&str; 5] = ["W0710", "W0711", "W0712", "W0713", "W0715"];

/// [`scope`]'s two beacons as a frozen snapshot, `b_01` its row 1 and `b_02`
/// its row 2, with one gun of `kind` standing at the column `at`, facing
/// north, homed to the beacon `home`.
fn standing_at(kind: StructureKind, at: (i16, i16), home: u32) -> Vec<u8> {
    let raw = |voxels: i16| Fx::from_voxels(voxels).raw();
    let place = |x: i16, y: i16, z: i16| [raw(x), raw(y), raw(z)];
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        beacon_id: vec![1, 2],
        beacon_seat: vec![0, 0],
        beacon_hp: vec![100, 100],
        beacon_free: vec![0, 0],
        beacon_ordinal: vec![0, 1],
        beacon_pressed: vec![0, 0],
        beacon_pos: [place(80, 11, 55), place(100, 20, 58)].concat(),
        structure_kind: vec![kind.id()],
        structure_seat: vec![0],
        structure_free: vec![0],
        structure_hp: vec![100],
        structure_home: vec![home],
        structure_rotation: vec![0],
        structure_ruined_at: vec![pharmakos_sim::tables::NOT_RUINED],
        structure_pos: place(at.0, at.1, 55).to_vec(),
        structure_stripped: vec![0],
        ..Snapshot::default()
    }
    .to_bytes()
    .expect("the snapshot encodes")
}

/// A row that recycles the structure on the column `(x, y)`.
fn recycle(x: i32, y: i32) -> String {
    format!(r#"{{"recycle_structure":{{"structure":{{"x":{x},"y":{y},"z":55}}}}}}"#)
}

/// A Sentry raised in place of a gun the route recycles is read as any raised
/// gun is, for each warning this pass raises: in the recycle's own visit or a
/// later one, on the facing its own target writes. A target written before
/// the recycle waits on a claimed column and goes with the old gun, and the
/// recycle alone leaves nothing to warn of.
#[test]
fn a_gun_raised_in_place_of_a_recycled_one_is_read_by_every_arc_warning() {
    let cable = r#"{"add_build_target":{"target":{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_01"}},"cable_to":{"beacon_id":"b_02"}}}}"#;
    let to_the_mine = walk_to("b_02");
    let generator = target("generator", 84, 15, 0);
    let (shipped, fires) = (rules(), rules_that_fire_on_the_keybearer());
    // The code; the Sentry's column, the facing that is warned on and one that
    // is not; and what else the file writes: a row, a step and the rules.
    for (code, (x, y), turns, clear, row, step, rules) in [
        ("W0710", (88_i16, 11_i16), 3, 0, None, None, &shipped),
        ("W0711", (98, 24), 1, 3, None, None, &shipped),
        ("W0712", (92, 22), 2, 0, None, Some(&to_the_mine), &fires),
        (
            "W0713",
            (86, 7),
            0,
            1,
            Some(generator.as_str()),
            None,
            &shipped,
        ),
        ("W0715", (92, 22), 2, 0, Some(cable), None, &shipped),
    ] {
        let stood = standing_at(StructureKind::Autocannon, (x, y), 1);
        let (x, y) = (i32::from(x), i32::from(y));
        let gone = recycle(x, y);
        let raised = |turns: u32| target("sentry", x, y, turns);
        let found = |visits: &[Vec<&str>]| {
            let mut steps: Vec<String> = visits
                .iter()
                .enumerate()
                .map(|(index, rows)| visit_as(&format!("visit_{index}"), &rows.join(",")))
                .collect();
            steps.extend(step.cloned());
            let report = check(&playbook(&steps.join(",")), &scope(), &stood, rules);
            of_codes(&report, &ARC_CODES)
        };
        let new = raised(turns);
        let rows = |rows: &[&'static str]| rows.to_vec();
        let mut one: Vec<&str> = rows(&[]);
        one.extend(row);
        one.extend([gone.as_str(), new.as_str()]);
        let at = one.len() - 1;
        let in_one = found(&[one]);
        let arc = only(&in_one);
        assert_eq!(arc.code, code);
        assert_eq!(
            arc.path,
            format!(
                "/declarative/route/0/interface/rows/{at}/add_build_target/target/rotation_quarter_turns"
            ),
            "{code}"
        );
        assert!(
            arc.message.starts_with("the Sentry this target raises"),
            "{code}: {}",
            arc.message
        );

        let mut first: Vec<&str> = row.into_iter().collect();
        first.push(gone.as_str());
        let later = found(&[first.clone(), vec![new.as_str()]]);
        assert_eq!(only(&later).code, code, "in a later visit");

        let turned_clear = raised(clear);
        let mut clear_of_it = first.clone();
        clear_of_it.push(turned_clear.as_str());
        let alone = found(&[first.clone()]);
        assert!(alone.is_empty(), "{code}, gone: {:?}", said(&alone));
        let faces_away = found(&[clear_of_it]);
        assert!(
            !faces_away.iter().any(|arc| arc.code == code),
            "{code}, facing away: {:?}",
            said(&faces_away)
        );
        let mut before: Vec<&str> = row.into_iter().collect();
        before.extend([new.as_str(), gone.as_str()]);
        let before = found(&[before]);
        assert!(before.is_empty(), "{code}, before: {:?}", said(&before));
    }
}

/// A turn before the recycle turns the old Sentry, which goes: neither it nor
/// a Sentry a rule's response may raise there later is read on that facing.
#[test]
fn a_turn_of_a_recycled_sentry_is_not_read() {
    let stood = standing_at(StructureKind::Sentry, (88, 11), 1);
    let steps = format!(
        "{},{}",
        visit_as("turn", &turn(88, 11, 3)),
        visit_as("take_down", &recycle(88, 11))
    );
    let found = |text: &str| of_codes(&check(text, &scope(), &stood, &rules()), &ARC_CODES);
    let turned = found(&playbook(&visit_as("turn", &turn(88, 11, 3))));
    assert_eq!(only(&turned).code, "W0710", "the core, west of it");
    let gone = found(&playbook(&steps));
    assert!(gone.is_empty(), "{:?}", said(&gone));

    let ruled = |turns: u32| {
        let response = visit_as("raise", &target("sentry", 88, 11, turns));
        let rule = format!(
            r#""declarative":{{"handlers":[{{"id":"again","when":{{"cmdr_hp_pct":{{"cmp":"LE","pct":40}}}},"body":[{response}],"resume":"CONTINUE","cooldown_ms":30000,"max_fires":1}}],"#
        );
        found(&playbook(&steps).replacen(r#""declarative":{"#, &rule, 1))
    };
    let north = ruled(0);
    assert!(north.is_empty(), "{:?}", said(&north));
    assert!(
        only(&ruled(3)).path.starts_with("/declarative/handlers/0/"),
        "the new Sentry's own facing is read"
    );
}

/// A Stake the route recycles takes its guns and its Build list with it, and
/// frees their columns: a gun it raised or had is not warned on, and one
/// another Stake raises there after it is.
#[test]
fn a_recycled_stakes_guns_go_with_it() {
    let stood = standing_at(StructureKind::Autocannon, (88, 11), 2);
    let found = |steps: &[String]| {
        let report = check(&playbook(&steps.join(",")), &scope(), &stood, &rules());
        of_codes(&report, &["W0710"])
    };
    let at_mine = |rows: &str| visit_at(r#"{"beacon_id":"b_02"}"#, rows);
    let wait = String::from(r#"{"label":"wait","hold":{"ms":1000}}"#);
    assert_eq!(only(&found(&[wait])).path, "", "the standing autocannon");
    let gone = at_mine(r#"{"recycle":{}}"#);
    let after = found(std::slice::from_ref(&gone));
    assert!(after.is_empty(), "{:?}", said(&after));
    let listed = at_mine(&format!(
        r#"{},{{"recycle":{{}}}}"#,
        target("autocannon", 104, 18, 0)
    ));
    let listed = found(&[listed]);
    assert!(listed.is_empty(), "{:?}", said(&listed));
    let again = found(&[gone, visit_as("raise", &target("sentry", 88, 11, 3))]);
    assert_eq!(
        only(&again).path,
        "/declarative/route/1/interface/rows/0/add_build_target/target/rotation_quarter_turns"
    );
}

/// The JSON Pointer of the facing the `row`th row of the route's step `step`
/// writes in an added target.
fn added(step: usize, row: usize) -> String {
    format!(
        "/declarative/route/{step}/interface/rows/{row}/add_build_target/target/rotation_quarter_turns"
    )
}

/// The path of each `W0710` of a file the Ledger would seal.
fn beacons_in_reach(steps: &[String], scope: &Scope, snapshot: &[u8]) -> Vec<String> {
    let report = check(&playbook(&steps.join(",")), scope, snapshot, &rules());
    assert!(report.qualifies, "{:?}", report.diagnostics);
    of_codes(&report, &["W0710"])
        .into_iter()
        .map(|arc| arc.path)
        .collect()
}

/// A Stake placed on the column of one the route has recycled is a new one:
/// its own Build list is read, and by no rote the old Stake's rows installed.
#[test]
fn a_stake_placed_on_a_recycled_stakes_column_is_a_new_one() {
    let gone = visit_at(r#"{"beacon_id":"b_02"}"#, r#"{"recycle":{}}"#);
    let place = |x: i32, turns: u32| {
        format!(
            r#"{{"label":"place","place_beacon":{{"at":{{"voxel":{{"x":{x},"y":20,"z":58}}}},"initial":{{"mandate":{{"build":{{"targets":[{{"blueprint_id":"sentry","anchor":{{"voxel":{{"x":94,"y":14,"z":55}}}},"rotation_quarter_turns":{turns}}}]}}}}}}}}}}"#
        )
    };
    let stood = standing_at(StructureKind::Autocannon, (120, 40), 1);
    for x in [100, 101] {
        let found = beacons_in_reach(&[gone.clone(), place(x, 3)], &scope(), &stood);
        assert_eq!(
            found,
            [
                "/declarative/route/1/place_beacon/initial/mandate/build/targets/0/rotation_quarter_turns"
            ],
            "placed at x {x}"
        );
    }
}

/// A row that takes down a gun the file raised leaves neither its warning nor
/// its claim on the column: on a column a gun stood on or an empty one, the
/// gun raised last is the one read. In the visit that raises it nothing
/// stands to recycle, so the gun is left.
#[test]
fn a_raised_gun_the_route_recycles_is_not_read() {
    let gone = recycle(88, 11);
    let west = target("sentry", 88, 11, 3);
    let north = target("sentry", 88, 11, 0);
    for (stood, first) in [
        (
            standing_at(StructureKind::Autocannon, (88, 11), 1),
            format!("{gone},"),
        ),
        (empty_snapshot(), String::new()),
    ] {
        let last = usize::from(!first.is_empty());
        let found = |first_turn: &str, second: &str| {
            let steps = [
                visit_as("raise", &format!("{first}{first_turn}")),
                visit_as("again", second),
            ];
            beacons_in_reach(&steps, &scope(), &stood)
        };
        assert_eq!(found(&west, &turn(200, 60, 0)), [added(0, last)]);
        assert!(found(&west, &gone).is_empty());
        assert_eq!(found(&north, &format!("{gone},{west}")), [added(1, 1)]);
        assert!(found(&west, &format!("{gone},{north}")).is_empty());

        let at_once = [visit_as("raise", &format!("{first}{west},{gone}"))];
        assert_eq!(
            beacons_in_reach(&at_once, &scope(), &stood),
            [added(0, last)]
        );
    }
}

/// [`standing_at`], its gun standing for a Build target of its Stake's.
fn linked(kind: StructureKind, at: (i16, i16), home: u32) -> Vec<u8> {
    let mut snapshot =
        Snapshot::from_bytes(&standing_at(kind, at, home)).expect("the snapshot decodes");
    snapshot.structure_id = vec![7];
    snapshot.target_beacon = vec![home];
    snapshot.target_kind = vec![pharmakos_sim::tables::TargetKind::Build.id()];
    snapshot.target_built = vec![7];
    snapshot.target_feature = vec![pharmakos_sim::targeting::NO_FEATURE];
    snapshot.to_bytes().expect("the snapshot encodes")
}

/// A `set_mandate` or `set_mandate_settings` row whose Build list is
/// `targets`, each a blueprint, its anchor and its facing.
fn build_list(row: &str, targets: &[(&str, &str, u32)]) -> String {
    let targets: Vec<String> = targets
        .iter()
        .map(|(blueprint, anchor, turns)| {
            format!(
                r#"{{"blueprint_id":"{blueprint}","anchor":{anchor},"rotation_quarter_turns":{turns}}}"#
            )
        })
        .collect();
    format!(
        r#"{{"{row}":{{"build":{{"targets":[{}]}}}}}}"#,
        targets.join(",")
    )
}

const ON_IT: &str = r#"{"voxel":{"x":88,"y":11,"z":55}}"#;
const ELSEWHERE: &str = r#"{"voxel":{"x":84,"y":15,"z":55}}"#;

/// The sim recycles what a dropped Build target stands for, so a settings row
/// whose list drops a gun's target, or writes another kind on its column, and
/// a `remove_build_target` row each take the gun down: the old gun is not
/// warned on, and the one raised in its place is.
#[test]
fn a_gun_whose_target_the_route_drops_is_recycled() {
    let stood = linked(StructureKind::Mortar, (88, 11), 1);
    let edit = |targets: &[(&str, &str, u32)]| build_list("set_mandate_settings", targets);
    let remove = format!(r#"{{"remove_build_target":{{"anchor":{ON_IT}}}}}"#);
    let found = |rows: &str| beacons_in_reach(&[visit(rows)], &scope(), &stood);
    let listed = |index: usize| {
        format!(
            "/declarative/route/0/interface/rows/0/set_mandate_settings/build/targets/{index}/rotation_quarter_turns"
        )
    };

    let generator = ("generator", ELSEWHERE, 0);
    assert!(found(&edit(&[generator])).is_empty(), "dropped");
    assert_eq!(
        found(&edit(&[generator, ("sentry", ON_IT, 3)])),
        [listed(1)],
        "another kind on its column"
    );
    assert!(found(&edit(&[("sentry", ON_IT, 0)])).is_empty());
    assert!(found(&remove).is_empty(), "removed");
    assert_eq!(
        found(&format!("{remove},{}", target("sentry", 88, 11, 3))),
        [added(0, 1)]
    );
    // A gun the file raises goes the same way, in its own visit too.
    let raised = target("sentry", 90, 11, 3);
    let removed = r#"{"remove_build_target":{"anchor":{"voxel":{"x":90,"y":11,"z":55}}}}"#;
    assert!(found(&format!("{remove},{raised},{removed}")).is_empty());
    assert!(found(&format!("{raised},{}", edit(&[generator]))).is_empty());
}

/// Where the sim is not sure to recycle the gun, it is warned on as it stands:
/// its target is written again, or may be by a target the Push places; the row
/// is at another Stake, or its list at one the file does not name; the gun
/// stands for no target, as after a change of mandate; the removal names a
/// feature its target is not bound to; or the row is in a rule's response.
#[test]
fn a_gun_whose_target_may_stay_is_still_warned() {
    let stood = linked(StructureKind::Mortar, (88, 11), 1);
    let edit = |targets: &[(&str, &str, u32)]| build_list("set_mandate_settings", targets);
    let generator = ("generator", ELSEWHERE, 0);
    let dropped = edit(&[generator]);
    let core = r#"{"beacon_id":"b_01"}"#;
    let scope = scope().with_feature(KnownFeature {
        feature_id: "vent_88_11".to_owned(),
        kind: FeatureKind::Vent,
        grade: Richness::Standard,
        x: 88,
        y: 11,
        live: true,
        covered_by: None,
    });
    let on_the_vent = r#"{"remove_build_target":{"anchor":{"on":{"feature_id":"vent_88_11"}}}}"#;
    for (why, beacon, rows) in [
        ("kept", core, edit(&[generator, ("mortar", ON_IT, 0)])),
        (
            "a target the Push places",
            core,
            edit(&[
                generator,
                ("mortar", r#"{"on":{"vent":{"rank":"NEAREST"}}}"#, 0),
            ]),
        ),
        ("another Stake", r#"{"beacon_id":"b_02"}"#, dropped.clone()),
        (
            "a Stake the Push picks",
            r#"{"safest":{}}"#,
            dropped.clone(),
        ),
        (
            "a change of mandate",
            core,
            build_list("set_mandate", &[generator]),
        ),
        (
            "an edit after it",
            core,
            format!("{},{dropped}", build_list("set_mandate", &[generator])),
        ),
        ("bound to no feature", core, on_the_vent.to_owned()),
    ] {
        let found = beacons_in_reach(&[visit_at(beacon, &rows)], &scope, &stood);
        assert_eq!(found, [""], "{why}");
    }
    let mut bound = Snapshot::from_bytes(&stood).expect("the snapshot decodes");
    bound.target_feature = vec![0];
    let bound = bound.to_bytes().expect("the snapshot encodes");
    assert!(beacons_in_reach(&[visit(on_the_vent)], &scope, &bound).is_empty());

    let unlinked = standing_at(StructureKind::Mortar, (88, 11), 1);
    let found = beacons_in_reach(&[visit(&dropped)], &scope, &unlinked);
    assert_eq!(found, [""], "it stands for no target");

    let rule = format!(
        r#""declarative":{{"handlers":[{{"id":"again","when":{{"cmdr_hp_pct":{{"cmp":"LE","pct":40}}}},"body":[{}],"resume":"CONTINUE","cooldown_ms":30000,"max_fires":1}}],"#,
        visit(&dropped)
    );
    let text = playbook(&walk_to("b_01")).replacen(r#""declarative":{"#, &rule, 1);
    let ruled = of_codes(&check(&text, &scope, &stood, &rules()), &["W0710"]);
    assert_eq!(only(&ruled).path, "", "a rule may not fire");
}

/// A warning on a gun raised `on` a feature shows its place on the map, at the
/// height the seat believes the feature stands at, where one is known.
#[test]
fn a_gun_raised_on_a_feature_is_shown_at_its_believed_height() {
    let vent = scope().with_feature(KnownFeature {
        feature_id: "vent_88_11".to_owned(),
        kind: FeatureKind::Vent,
        grade: Richness::Standard,
        x: 88,
        y: 11,
        live: true,
        covered_by: None,
    });
    let raised = playbook(&visit(
        r#"{"add_build_target":{"target":{"blueprint_id":"sentry","anchor":{"on":{"feature_id":"vent_88_11"}},"rotation_quarter_turns":3}}}"#,
    ));
    let shown = |scope: &Scope| {
        let report = check(&raised, scope, &empty_snapshot(), &rules());
        let mut found = report
            .diagnostics
            .into_iter()
            .filter(|found| found.code == "W0710");
        let warning = found.next().expect("the core is in its arc");
        assert!(found.next().is_none());
        warning.map_refs
    };
    assert!(shown(&vent).is_empty(), "no height is known");
    let at = vent
        .with_feature_height("vent_88_11", 47)
        .expect("the vent is in the view");
    assert_eq!(
        shown(&at),
        [Voxel {
            x: 88,
            y: 11,
            z: 47
        }]
    );
}
