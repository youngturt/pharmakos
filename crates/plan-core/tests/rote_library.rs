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
                "motion_in_reach" => Reading::MotionInReach,
                "unanswered_in_arc" => Reading::UnansweredInArc,
                "unanswered_in_reach" => Reading::UnansweredInReach,
                "answered" => Reading::Answered,
                "marked_in_range" => Reading::MarkedInRange,
                "stranger_in_holding" => Reading::StrangerInHolding,
                "unconfirmed_in_range" => Reading::UnconfirmedInRange,
                "structure_in_sight" => Reading::StructureInSight,
                other => panic!("a reading this test does not know: {other}"),
            },
            act: match only_key(card.get("act")) {
                "fire" => Act::Fire(shot(card.get("act").and_then(|act| act.get("fire")))),
                "hold_fire" => Act::HoldFire,
                "mark" => Act::Mark,
                other => panic!("an act this test does not know: {other}"),
            },
        })
        .collect()
}

/// A `fire` act's shot, as the sim's: its check and its chooser by their
/// wire names, each the raw one where the act names none.
fn shot(fire: Option<&Json>) -> pharmakos_sim::rote::Shot {
    use pharmakos_sim::rote::{Check, Chooser, Shot};
    let named = |key: &str| match fire.and_then(|fire| fire.get(key)) {
        None => None,
        Some(Json::String(name)) => Some(name.clone()),
        Some(other) => panic!("a fire's {key} is a name, not {other:?}"),
    };
    let check = match named("check") {
        None => Check::None,
        Some(name) => *Check::ALL
            .iter()
            .find(|check| check.wire_name() == Some(name.as_str()))
            .unwrap_or_else(|| panic!("a check this test does not know: {name}")),
    };
    let choose = match named("choose") {
        None => Chooser::Nearest,
        Some(name) => *Chooser::ALL
            .iter()
            .find(|chooser| chooser.wire_name() == Some(name.as_str()))
            .unwrap_or_else(|| panic!("a chooser this test does not know: {name}")),
    };
    Shot { check, choose }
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

/// Every machine's basic rote and stand-down rote are what the sim runs:
/// `<machine>.basic` the cards a machine runs where nothing was installed
/// (`Machine::basic`), and `<machine>.stand_down` the cards that stand it
/// down (`Machine::stand_down`), each named for its machine (M3's `gun3`;
/// decisions-log item 306). And every machine ships the same five rotes: its
/// basic one, its kin-mark one, its marking one, its stand-down one and its
/// armed one (M5's `study3`, decisions-log item 330), each a rote whose every
/// card its machine's sensor reads, the armed one standing the machine down
/// until a stranger is in its holding; the core ships one more, `core.raw`
/// (decisions-log item 310), and the library three starters for the
/// judgement line's other algs: `sentry.clear`, `sentry.choice` and
/// `mortar.clear`.
#[test]
fn every_machines_basic_and_stand_down_rotes_are_the_sims() {
    let rotes = rotes();
    let find = |stem: &str| {
        rotes
            .iter()
            .find(|(listed, _)| listed == stem)
            .map_or_else(|| panic!("the library ships {stem}"), |(_, rote)| rote)
    };
    for machine in pharmakos_sim::rote::MACHINES {
        let name = machine.wire_name();
        for (kind, expected) in [
            ("basic", machine.basic()),
            ("stand_down", machine.stand_down()),
        ] {
            let rote = find(&format!("{name}.{kind}"));
            assert_eq!(
                rote.get("machine"),
                Some(&Json::String(name.to_owned())),
                "{name}.{kind} is {name}'s"
            );
            assert_eq!(
                cards(rote),
                expected.to_vec(),
                "the file a player opens is what the sim runs: {name}.{kind}"
            );
        }
        for kind in ["kin", "mark", "armed"] {
            let rote = find(&format!("{name}.{kind}"));
            assert_eq!(rote.get("machine"), Some(&Json::String(name.to_owned())));
            for card in cards(rote) {
                assert!(
                    machine.reads(card.when),
                    "{name}.{kind} reads only what its machine's sensor reads: {card:?}"
                );
            }
        }
    }
    // The core's raw rote (decisions-log item 310): the core's basic rote
    // holds its fire (item 303), so the library ships the raw card the
    // autocannon's basic rote runs, for the core's gun, which a seat that
    // never vouches its core arms it with.
    let raw = find("core.raw");
    assert_eq!(raw.get("machine"), Some(&Json::String("core".to_owned())));
    assert_eq!(
        cards(raw),
        cards(find("autocannon.basic")),
        "core.raw is the raw card a gun's basic rote runs"
    );
    assert_ne!(cards(raw), cards(find("core.basic")));
    // Each starter reads only what its machine's sensor reads.
    for (stem, machine) in [
        ("sentry.clear", "sentry"),
        ("sentry.choice", "sentry"),
        ("mortar.clear", "mortar"),
    ] {
        let rote = find(stem);
        assert_eq!(rote.get("machine"), Some(&Json::String(machine.to_owned())));
        let sensor = pharmakos_sim::rote::MACHINES
            .iter()
            .find(|listed| listed.wire_name() == machine)
            .expect("a machine of the sim's");
        for card in cards(rote) {
            assert!(sensor.reads(card.when), "{stem}: {card:?}");
        }
    }
    let ids: Vec<&str> = rotes.iter().map(|(stem, _)| stem.as_str()).collect();
    assert_eq!(
        ids.len(),
        5 * pharmakos_sim::rote::MACHINES.len() + 1 + 3,
        "five rotes a machine, the core's raw rote, the three starters and no other: {ids:?}"
    );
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

/// The library's rotes in file-name order: every machine's basic, kin-mark,
/// marking, stand-down and armed rotes, the core's raw rote, and the
/// judgement line's three starters (decisions-log items 255 to 330).
const SHIPPED: [&str; 24] = [
    "autocannon.armed",
    "autocannon.basic",
    "autocannon.kin",
    "autocannon.mark",
    "autocannon.stand_down",
    "core.armed",
    "core.basic",
    "core.kin",
    "core.mark",
    "core.raw",
    "core.stand_down",
    "mortar.armed",
    "mortar.basic",
    "mortar.clear",
    "mortar.kin",
    "mortar.mark",
    "mortar.stand_down",
    "sentry.armed",
    "sentry.basic",
    "sentry.choice",
    "sentry.clear",
    "sentry.kin",
    "sentry.mark",
    "sentry.stand_down",
];

/// The library's rotes as `get_vocabulary` offers them (decisions-log item
/// 255): each file's rote in name order, with the prose's words and the whole
/// install row; a file that is not a rote, or names another, is refused and
/// counted, never listed; and a library with no rote folder holds none.
#[test]
fn the_rote_listing_offers_each_rote_with_its_install_row_and_refuses_the_rest() {
    use pharmakos_plan_core::library::{Refusal, rotes};
    let (found, refused) = rotes(&root().join("library")).expect("the committed library reads");
    assert!(refused.is_empty(), "{refused:?}");
    let ids: Vec<&str> = found.iter().map(|rote| rote.id.as_str()).collect();
    assert_eq!(ids, SHIPPED);
    let sentry = |id: &str| {
        found
            .iter()
            .find(|rote| rote.id == id)
            .unwrap_or_else(|| panic!("the library lists {id}"))
    };
    let basic = sentry("sentry.basic");
    assert!(
        basic
            .title
            .starts_with("install the rote sentry.basic for the machine sentry: card 1"),
        "{}",
        basic.title
    );
    let row = json::read(&basic.row_json).expect("the row is JSON");
    let rote: Rote = json::decode_json(
        row.get("install_rote")
            .and_then(|install| install.get("rote"))
            .expect("the row installs a rote"),
    )
    .expect("a gp.v1.Rote");
    assert_eq!(rote.id, "sentry.basic");
    // S4's slice 2's kin-mark rote (decisions-log item 261): its two cards,
    // an unanswered mover fired on and a challenge's answer that holds fire.
    let kin = sentry("sentry.kin");
    let row = json::read(&kin.row_json).expect("the row is JSON");
    let rote: Rote = json::decode_json(
        row.get("install_rote")
            .and_then(|install| install.get("rote"))
            .expect("the row installs a rote"),
    )
    .expect("a gp.v1.Rote");
    assert_eq!((rote.id.as_str(), rote.cards.len()), ("sentry.kin", 2));
    assert!(
        kin.title
            .contains("a contact it challenged has answered, hold fire")
            && kin.title.contains("has not answered its challenge, fire"),
        "{}",
        kin.title
    );

    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rote-listing");
    let rotes_at = folder.join("rotes");
    std::fs::create_dir_all(&rotes_at).expect("a scratch library");
    for (name, text) in [
        (
            "a.jsonc",
            r#"{"id": "a", "machine": "sentry", "cards": []}"#,
        ),
        (
            "b.jsonc",
            r#"{"id": "not_b", "machine": "sentry", "cards": []}"#,
        ),
        ("c.jsonc", "not json at all"),
        ("d.jsonc", r#"{"id": "d", "unknown_field": 1}"#),
        // No machine: its install row would name none.
        ("e.jsonc", r#"{"id": "e", "cards": []}"#),
    ] {
        std::fs::write(rotes_at.join(name), text).expect("a scratch rote");
    }
    let (found, refused) = rotes(&folder).expect("the scratch library reads");
    let ids: Vec<&str> = found.iter().map(|rote| rote.id.as_str()).collect();
    assert_eq!(ids, ["a"]);
    assert_eq!(
        refused,
        [
            (String::from("b"), Refusal::RoteNamedOtherwise),
            (String::from("c"), Refusal::NotARote),
            (String::from("d"), Refusal::NotARote),
            (String::from("e"), Refusal::NotARote),
        ]
    );
    let empty = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rote-listing-none");
    std::fs::create_dir_all(&empty).expect("a library with no rotes");
    assert_eq!(rotes(&empty).expect("reads"), (Vec::new(), Vec::new()));
}
