// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rote library, `library/rotes/` (S4's slice 1; decisions-log item 242).
//!
//! Every file in it is one `gp.v1.Rote`, written as JSONC, whose `id` is its
//! file's name; and `sentry.basic` is the rote the sim runs where nothing was
//! installed (`pharmakos_sim::rote::SENTRY_BASIC`) and the rote the committed
//! scenario installs, so the file a player opens is the behaviour the game
//! has. The template listing reads the library's top level and never this
//! folder.

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::disallowed_methods,
    reason = "a test: a panic is its failure report, and its one read_dir listing is sorted \
              before use (clippy.toml's own sanction)"
)]

use std::path::{Path, PathBuf};

use pharmakos_plan_core::jsonc::Document;
use pharmakos_proto::gp::v1::{Playbook, Rote};
use pharmakos_proto::json::{self, Json};
use pharmakos_sim::rote::{Act, Card, Reading, SENTRY_BASIC};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crates/plan-core sits two levels below the workspace root")
        .to_path_buf()
}

/// A JSONC file as the JSON it holds.
fn read(path: &Path) -> Json {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    Document::parse(&text)
        .unwrap_or_else(|error| panic!("{} is not JSONC: {error:?}", path.display()))
        .to_json()
}

/// Every rote file of the library, by its file stem, in name order.
fn rotes() -> Vec<(String, Json)> {
    let folder = root().join("library").join("rotes");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&folder)
        .expect("the rote library")
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| {
            assert_eq!(
                path.extension().and_then(|extension| extension.to_str()),
                Some("jsonc"),
                "{} is not a rote file",
                path.display()
            );
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .expect("a file name")
                .to_owned();
            (stem, read(path))
        })
        .collect()
}

/// The one key of an object that holds one member.
fn only_key(value: Option<&Json>) -> &str {
    match value {
        Some(Json::Object(members)) => match members.as_slice() {
            [(key, _)] => key.as_str(),
            other => panic!("one member, not {}", other.len()),
        },
        other => panic!("an object with one member, not {other:?}"),
    }
}

/// The cards a rote's JSON holds, as the sim's.
fn cards(rote: &Json) -> Vec<Card> {
    let Some(Json::Array(listed)) = rote.get("cards") else {
        panic!("a rote holds cards");
    };
    listed
        .iter()
        .map(|card| Card {
            when: match only_key(card.get("when")) {
                "motion_in_arc" => Reading::MotionInArc,
                other => panic!("a reading this test does not know: {other}"),
            },
            act: match only_key(card.get("act")) {
                "fire" => Act::Fire,
                other => panic!("an act this test does not know: {other}"),
            },
        })
        .collect()
}

#[test]
fn every_rote_file_is_a_rote_named_by_its_file() {
    let rotes = rotes();
    assert!(!rotes.is_empty(), "the library ships a rote");
    for (stem, value) in rotes {
        let rote: Rote = json::decode(&json::write(&value))
            .unwrap_or_else(|error| panic!("{stem} is not a gp.v1.Rote: {error:?}"));
        assert_eq!(rote.id, stem, "a rote's id is its file's name");
        assert!(!rote.cards.is_empty(), "{stem} holds a card");
        assert!(
            rote.cards.len() <= pharmakos_sim::rote::MAX_ROTE_CARDS,
            "{stem} holds no more cards than a rote may"
        );
    }
}

#[test]
fn sentry_basic_is_the_rote_the_sim_runs_and_the_scenario_installs() {
    let rotes = rotes();
    let (_, basic) = rotes
        .iter()
        .find(|(stem, _)| stem == "sentry.basic")
        .expect("the Sentry's basic rote");
    assert_eq!(
        basic.get("machine"),
        Some(&Json::String(String::from("sentry")))
    );
    assert_eq!(
        cards(basic),
        SENTRY_BASIC.to_vec(),
        "the file a player opens is what an uninstalled Sentry runs"
    );

    // The committed scenario installs the same rote, member for member.
    let scenario = root()
        .join("scenarios")
        .join("s4")
        .join("a-sentry-at-the-core.playbook.jsonc");
    let playbook: Playbook =
        json::decode(&json::write(&read(&scenario))).expect("the scenario's playbook");
    let installed: Vec<Rote> = playbook
        .declarative
        .iter()
        .flat_map(|body| &body.route)
        .filter_map(|step| match step.kind.as_ref() {
            Some(pharmakos_proto::gp::v1::step::Kind::Interface(visit)) => Some(visit),
            _ => None,
        })
        .flat_map(|visit| &visit.rows)
        .filter_map(|row| match row.row.as_ref() {
            Some(pharmakos_proto::gp::v1::interface_row::Row::InstallRote(install)) => {
                install.rote.clone()
            }
            _ => None,
        })
        .collect();
    let library: Rote = json::decode(&json::write(basic)).expect("a rote");
    assert_eq!(installed, vec![library]);
}

#[test]
fn the_template_listing_never_reads_the_rote_folder() {
    let listed =
        pharmakos_plan_core::library::listing(&root().join("library")).expect("the library lists");
    assert!(
        listed
            .summaries
            .iter()
            .all(|summary| summary.template_id != "sentry.basic"),
        "a rote is no template"
    );
    assert!(
        listed.refused.is_empty(),
        "and the folder is not a file the listing refuses: {:?}",
        listed.refused
    );
}
