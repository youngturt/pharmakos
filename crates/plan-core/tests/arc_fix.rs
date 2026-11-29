// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The arc warnings' Fix applies (S4's slice 1; the verifier's `W0710` to
//! `W0712`, `crates/verifier/src/arc.rs`).
//!
//! `fixes_apply.rs` applies every Fix the committed cases raise against an
//! empty snapshot, which holds no beacon for an arc to cover, so it never
//! meets these. Here the snapshot holds the seat's beacons: each arc warning's
//! Fix is applied with plan-core's own `patch_text`, to a file that writes the
//! rotation under its `.proto` name, under its camelCase JSON name, not at
//! all (proto3 JSON leaves a rotation of 0 out, which is why the Fix is an
//! `add`), and in an install row's turn, and the patched file raises no arc
//! warning.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test: a panic is its failure report"
)]

use std::path::{Path, PathBuf};

use pharmakos_plan_core::patch::patch_text;
use pharmakos_plan_core::verify::verify_jsonc;
use pharmakos_proto::gp::api::v1::verify_plan::Depth;
use pharmakos_proto::gp::api::v1::{Diagnostic, VerifyReport};
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_sim::knowledge::SeatEconomy;
use pharmakos_sim::math::quantity::{Kw, Money};
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::tables::SeatId;
use pharmakos_verifier::{KnownBeacon, Ownership, Scope};

fn rules() -> RulesTable {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crates/plan-core sits two levels below the workspace root")
        .to_path_buf();
    RulesTable::load(&root.join("rules").join("rules.v1.json")).expect("the committed rules table")
}

/// A seat with its core at (80, 11) and a Mine beacon at (100, 20), money
/// and power to spare.
fn scope() -> Scope {
    let own = |id: &str, mandate: MandateKind, at: (i32, i32, i32), is_core: bool| KnownBeacon {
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
    };
    // Money and power to spare, so the Sentry's price and draw refuse nothing.
    let economy = SeatEconomy {
        treasury: Money::new(200),
        supply: Kw::new(10),
        draw: Kw::new(4),
    };
    Scope::new(SeatId::new(0), economy)
        .with_beacon(own("b_01", MandateKind::Build, (80, 11, 55), true))
        .with_beacon(own("b_02", MandateKind::Mine, (100, 20, 58), false))
}

fn check(text: &str) -> VerifyReport {
    verify_jsonc(text, &[], &scope(), &rules(), Depth::Full).expect("the rules table is complete")
}

fn arcs(report: &VerifyReport) -> Vec<&Diagnostic> {
    report
        .diagnostics
        .iter()
        .filter(|found| matches!(found.code.as_str(), "W0710" | "W0711" | "W0712" | "W0713"))
        .collect()
}

/// A playbook with one visit to `b_01` whose rows are `rows`, a JSON list's
/// inside.
fn visit(rows: &str) -> String {
    format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"case","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{{"label":"raise","interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{rows}]}}}}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
    )
}

/// A playbook with one visit to `b_01` that writes a Sentry whose target is
/// `target`, a JSON object's inside.
fn playbook(target: &str) -> String {
    visit(&format!(
        r#"{{"add_build_target":{{"target":{{{target}}}}}}}"#
    ))
}

#[test]
fn an_arc_warnings_fix_applies_however_the_rotation_is_written() {
    // West of it is the core; east, the Mine beacon; north and south, nothing.
    let at = r#""blueprint_id":"sentry","anchor":{"voxel":{"x":88,"y":11,"z":55}}"#;
    // North of this one is the Mine beacon, and it faces north by leaving
    // the rotation out.
    let unwritten = r#""blueprint_id":"sentry","anchor":{"voxel":{"x":100,"y":10,"z":58}}"#;
    for (how, text, turned_to) in [
        (
            "under its .proto name",
            playbook(&format!(r#"{at},"rotation_quarter_turns":3"#)),
            "north",
        ),
        (
            "under its JSON name",
            playbook(&format!(r#"{at},"rotationQuarterTurns":3"#)),
            "north",
        ),
        ("left out", playbook(unwritten), "east"),
        (
            // Raised in one visit and turned in the next: a turn in the same
            // visit finds no Sentry yet and is not read.
            "by an install row's turn",
            format!(
                r#"{{"schema_version":{{"major":1}},"meta":{{"title":"case","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{{"label":"raise","interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{{"add_build_target":{{"target":{{{at}}}}}}}]}}}},{{"label":"turn","interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{{"install_rote":{{"turn":{{"tower":{{"x":88,"y":11,"z":55}},"rotation_quarter_turns":3}}}}}}]}}}}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
            ),
            "north",
        ),
    ] {
        let report = check(&text);
        let found = arcs(&report);
        assert_eq!(found.len(), 1, "{how}: {found:?}");
        let warning = found.first().expect("counted");
        assert_eq!(warning.code, "W0710", "{how}");
        let fix = warning.suggestions.first().expect("a Fix");
        assert_eq!(
            fix.title,
            format!("Turn the Sentry to face {turned_to}"),
            "{how}"
        );
        let (patched, _inverse) = patch_text(&text, &fix.json_patch)
            .unwrap_or_else(|error| panic!("{how}: the Fix is refused: {error}"));
        let again = check(&patched);
        assert!(
            arcs(&again).is_empty(),
            "{how}: still warned after the Fix: {:?}\n{patched}",
            arcs(&again)
        );
        let refusals = |report: &VerifyReport| -> Vec<String> {
            report
                .diagnostics
                .iter()
                .filter(|found| found.code.starts_with('E'))
                .map(|found| found.code.clone())
                .collect()
        };
        assert_eq!(
            refusals(&again),
            refusals(&report),
            "{how}: the Fix adds no refusal to the file"
        );
        assert!(
            refusals(&report).is_empty(),
            "{how}: {:?}",
            report.diagnostics
        );
    }
}
