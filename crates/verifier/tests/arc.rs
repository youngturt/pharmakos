// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's arc warnings (`W0710` to `W0712`; `crates/verifier/src/arc.rs`):
//! what raises each, what a Fix turns the Sentry to, and what raises none.
//! The committed cases pin the reports byte for byte
//! (`w0710_a_sentrys_arc_over_a_beacon`, `w0711_a_sentrys_arc_over_a_seam`);
//! this file holds the readings a case cannot, the rules row written true
//! among them.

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
use pharmakos_sim::math::quantity::{Kw, Money};
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::snapshot::{SNAPSHOT_VERSION, Snapshot};
use pharmakos_sim::tables::SeatId;
use pharmakos_verifier::{FeatureKind, Input, KnownBeacon, KnownFeature, Ownership, Scope, verify};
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

fn snapshot() -> Vec<u8> {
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

/// A seat with its core at (80, 11), a Mine beacon at (100, 20) covering a
/// seam at (104, 24), an uncovered seam at (110, 20), and its commander
/// beside the core at (82, 13).
fn scope() -> Scope {
    let seam = |id: &str, at: (i32, i32), covered_by: Option<&str>| KnownFeature {
        feature_id: id.to_owned(),
        kind: FeatureKind::Seam,
        grade: Richness::Standard,
        x: at.0,
        y: at.1,
        live: true,
        covered_by: covered_by.map(str::to_owned),
    };
    Scope::new(
        SeatId::new(0),
        SeatEconomy {
            treasury: Money::new(200),
            supply: Kw::new(10),
            draw: Kw::new(4),
        },
    )
    .with_beacon(own("b_01", MandateKind::Build, (80, 11, 55), true))
    .with_beacon(own("b_02", MandateKind::Mine, (100, 20, 58), false))
    .with_feature(seam("seam_104_24", (104, 24), Some("b_02")))
    .with_feature(seam("seam_110_20", (110, 20), None))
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

/// One visit to `beacon` that writes a Sentry at `(x, y)` facing `turns`.
fn sentry_at(beacon: &str, x: i32, y: i32, turns: u32) -> String {
    format!(
        r#"{{"label":"raise","interface":{{"beacon":{{"beacon_id":"{beacon}"}},"rows":[{{"add_build_target":{{"target":{{"blueprint_id":"sentry","anchor":{{"voxel":{{"x":{x},"y":{y},"z":56}}}},"rotation_quarter_turns":{turns}}}}}}}]}}}}"#
    )
}

fn report(text: &str, rules: &RulesTable, depth: Depth) -> VerifyReport {
    let scope = scope();
    let snapshot = snapshot();
    let input = Input::new(text.as_bytes(), &snapshot, &scope, rules).expect("the input");
    verify(&input, depth)
}

/// One arc warning: its code, its message and its Fix's title and patch.
type Arc = (String, String, Option<(String, String)>);

/// The one warning `found` holds.
fn only(found: &[Arc]) -> &Arc {
    assert_eq!(found.len(), 1, "{found:?}");
    found.first().expect("counted")
}

/// Each arc warning of a report.
fn arcs(report: &VerifyReport) -> Vec<Arc> {
    report
        .diagnostics
        .iter()
        .filter(|found| matches!(found.code.as_str(), "W0710" | "W0711" | "W0712"))
        .map(|found| {
            let fix = found
                .suggestions
                .first()
                .map(|fix| (fix.title.clone(), fix.json_patch.clone()));
            (found.code.clone(), found.message.clone(), fix)
        })
        .collect()
}

/// A Sentry east of the core facing west has the core in its arc: `W0710`,
/// naming the beacon, with a Fix to the first facing clockwise that holds
/// nothing. Facing north, which holds nothing, it raises none.
#[test]
fn a_sentry_facing_its_own_beacon_is_warned_and_its_fix_turns_it_clear() {
    let rules = rules();
    let found = arcs(&report(
        &playbook(&sentry_at("b_01", 88, 11, 3)),
        &rules,
        Depth::Full,
    ));
    let (code, message, fix) = only(&found);
    assert_eq!(code, "W0710");
    assert!(
        message.starts_with("this Sentry faces west, and your beacon b_01 may stand in its arc"),
        "{message}"
    );
    let pointer =
        "/declarative/route/0/interface/rows/0/add_build_target/target/rotation_quarter_turns";
    assert_eq!(
        fix.as_ref()
            .map(|(title, patch)| (title.as_str(), patch.as_str())),
        Some((
            "Turn the Sentry to face north",
            format!(r#"[{{"op":"add","path":"{pointer}","value":0}}]"#).as_str()
        )),
        "west holds the core and east the Mine beacon; north, the first clockwise, holds nothing"
    );

    let clear = arcs(&report(
        &playbook(&sentry_at("b_01", 88, 11, 0)),
        &rules,
        Depth::Full,
    ));
    assert!(clear.is_empty(), "{clear:?}");
}

/// A covered seam in the arc is `W0711`; a seam no beacon of the seat's
/// covers is nobody's working ground and raises nothing.
#[test]
fn a_covered_seam_in_the_arc_is_warned_and_an_uncovered_one_is_not() {
    let rules = rules();
    // Between the Mine beacon and its seam, facing east at the seam.
    let found = arcs(&report(
        &playbook(&sentry_at("b_02", 102, 24, 1)),
        &rules,
        Depth::Full,
    ));
    let (code, message, _) = only(&found);
    assert_eq!(code, "W0711");
    assert!(
        message.contains("the Scrap seam (104, 24), which b_02 covers, may lie in its arc"),
        "{message}"
    );
    // East of the Mine beacon, facing east at the uncovered seam alone.
    let none = arcs(&report(
        &playbook(&sentry_at("b_02", 106, 20, 1)),
        &rules,
        Depth::Full,
    ));
    assert!(none.is_empty(), "{none:?}");
}

/// Every warning names the first hazard and counts the rest, and where every
/// other facing holds something there is no Fix.
#[test]
fn a_sentry_ringed_by_its_own_holdings_is_warned_with_no_fix() {
    let rules = rules();
    // On the line between the core and the Mine beacon, with a third beacon
    // north and a fourth south: every arc holds one.
    let scope = scope()
        .with_beacon(own("b_03", MandateKind::Build, (90, 26, 55), false))
        .with_beacon(own("b_04", MandateKind::Build, (90, 6, 55), false));
    let text = playbook(&sentry_at("b_01", 90, 16, 3));
    let snapshot = snapshot();
    let input = Input::new(text.as_bytes(), &snapshot, &scope, &rules).expect("the input");
    let found = arcs(&verify(&input, Depth::Full));
    let (code, _, fix) = only(&found);
    assert_eq!(code, "W0710");
    assert_eq!(*fix, None, "no facing is clear, so no Fix is offered");
}

/// The route is a hazard only under a table whose Sentries fire on their own
/// seat's Keybearer: under the shipped one the same playbook raises no
/// `W0712`, and with the row written true the walk from the commander's place
/// to the Mine beacon, which passes in front of the Sentry, raises it, on
/// the step the leg walks to.
#[test]
fn a_route_through_an_arc_is_warned_only_where_a_sentry_fires_on_its_keybearer() {
    // The commander stands at (82, 13) and walks to the Mine beacon at
    // (100, 20). A Sentry at (92, 22) facing south watches the ground the
    // leg crosses, and neither beacon nor the seam is in that arc.
    let text = playbook(&sentry_at("b_02", 92, 22, 2));
    let shipped = arcs(&report(&text, &rules(), Depth::Full));
    assert!(shipped.is_empty(), "{shipped:?}");
    let fires = arcs(&report(
        &text,
        &rules_that_fire_on_the_keybearer(),
        Depth::Full,
    ));
    let (code, message, fix) = only(&fires);
    assert_eq!(code, "W0712");
    assert!(
        message.contains("your commander's walk to step 1 may cross its arc"),
        "{message}"
    );
    assert_eq!(
        fix.as_ref().map(|(title, _)| title.as_str()),
        Some("Turn the Sentry to face north"),
        "west holds the core; north, the first clockwise that holds nothing"
    );
}

/// The arc warnings are the FULL depth's: a QUICK report carries none.
#[test]
fn the_arc_warnings_are_fulls() {
    let found = arcs(&report(
        &playbook(&sentry_at("b_01", 88, 11, 3)),
        &rules(),
        Depth::Quick,
    ));
    assert!(found.is_empty(), "{found:?}");
}

/// A place off the map is `E0402`'s and is not read as a Sentry: no arc
/// warning, however far the coordinates run, and no long walk along a leg.
#[test]
fn a_sentry_off_the_map_is_not_read() {
    let found = arcs(&report(
        &playbook(&sentry_at("b_01", 2_000_000_000, -2_000_000_000, 3)),
        &rules_that_fire_on_the_keybearer(),
        Depth::Full,
    ));
    assert!(found.is_empty(), "{found:?}");
}
