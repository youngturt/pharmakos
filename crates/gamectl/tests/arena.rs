// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `gamectl arena`, played (decisions-log item 233).
//!
//! * the result's shape is pinned by a golden, the committed three-way
//!   match-up over two seeds, six matches
//!   (`tests/golden/scenarios/arena-result/expected.result.json`), which this
//!   file produces for the `golden` step;
//! * every match-up under `scenarios/arena/` is read as one and holds its
//!   event assertions on its own seed, so a match-up cannot rot unplayed: the
//!   `scenario` step validates them and plays none;
//! * a nightly arm is a match-up of two, and the text form and `--out`;
//! * the run's refusals, each with a test: a `sealed` seat, `--operator` with
//!   no built-in contestant, a seed file that is refused, and a playbook
//!   `submit_plan` refuses.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

use std::path::{Path, PathBuf};

use pharmakos_gamectl::cli::Operator;
use pharmakos_gamectl::exit::Exit;
use pharmakos_gamectl::scenario::arena::{self, Contestant};
use pharmakos_gamectl::scenario::seeds::Listed;
use pharmakos_gamectl::scenario::{self, Home};

/// Every match-up under `scenarios/arena/`. Written out, as the nightly's
/// arms are; `the_match_ups_are_the_whole_set` checks the directory against
/// it.
const MATCH_UPS: &[&str] = &[
    NEVER_COMMISSION,
    NEVER_VOUCH,
    THREE_WAY,
    FIRST_WATCH,
    BASTION,
    RAIDER,
    SAPPER,
    NETWORK,
    NEVER_PROVE,
    PROVE_EARLY,
    PROVE_EARLY_HOME_VOUCHED,
    PROVE_EARLY_WARM_START,
    RAIDER_VS_PROVE_EARLY,
    PROVE_CLEAR,
    PROVE_CHOICE,
];

/// Easy against each rung of the shipped ladder (S4's `ladder1`,
/// decisions-log item 296).
const FIRST_WATCH: &str = "scenarios/arena/first-watch.scenario.jsonc";
const BASTION: &str = "scenarios/arena/bastion.scenario.jsonc";
const RAIDER: &str = "scenarios/arena/raider.scenario.jsonc";
const SAPPER: &str = "scenarios/arena/sapper.scenario.jsonc";
const NETWORK: &str = "scenarios/arena/network.scenario.jsonc";

/// The three kinds of contestant: Easy, the placeholder playbook and the safe
/// playbook, two one-minute rounds. The result golden's match-up.
const THREE_WAY: &str = "scenarios/arena/three-way.scenario.jsonc";

/// Easy against its never-vouch arm (decisions-log item 264).
const NEVER_VOUCH: &str = "scenarios/arena/never-vouch.scenario.jsonc";

/// Easy against its never-commission arm (decisions-log item 271).
const NEVER_COMMISSION: &str = "scenarios/arena/never-commission.scenario.jsonc";

/// M5's arms (decisions-log item 332): Easy against its never-prove arm, and
/// the prove-early arm against it under each first-round setting.
const NEVER_PROVE: &str = "scenarios/arena/never-prove.scenario.jsonc";
const PROVE_EARLY: &str = "scenarios/arena/prove-early.scenario.jsonc";
const PROVE_EARLY_HOME_VOUCHED: &str = "scenarios/arena/prove-early-home-vouched.scenario.jsonc";
const PROVE_EARLY_WARM_START: &str = "scenarios/arena/prove-early-warm-start.scenario.jsonc";
const RAIDER_VS_PROVE_EARLY: &str = "scenarios/arena/raider-vs-prove-early.scenario.jsonc";
const PROVE_CLEAR: &str = "scenarios/arena/prove-clear.scenario.jsonc";
const PROVE_CHOICE: &str = "scenarios/arena/prove-choice.scenario.jsonc";

/// A nightly arm, which seats two contestants: Easy and the placeholder
/// playbook.
const ARM: &str = "scenarios/nightly/fixture/result-golden.scenario.jsonc";

/// The two seeds the golden is played over.
const SEEDS: &str = "scenarios/nightly/fixture/two.seeds.txt";

/// The result golden.
const RESULT_GOLDEN: &str = "tests/golden/scenarios/arena-result/expected.result.json";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap_or_else(|| panic!("crates/gamectl sits two levels below the workspace root"))
        .to_path_buf()
}

fn gamectl(args: &[&str]) -> pharmakos_gamectl::Outcome {
    pharmakos_gamectl::run(args.iter().map(|arg| (*arg).to_owned()), &root())
}

/// A scratch directory under the target directory, emptied.
fn scratch(name: &str) -> PathBuf {
    let dir = pharmakos_gamectl::target_dir()
        .expect("an integration test runs from a cargo target directory")
        .join("scratch")
        .join("arena")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)
        .unwrap_or_else(|error| panic!("creating {}: {error}", dir.display()));
    dir
}

/// One key's value on every match's line of a JSON result, in order.
fn each<'a>(result: &'a str, key: &str, next: &str) -> Vec<&'a str> {
    let opens = format!("\"{key}\": ");
    let closes = format!(", \"{next}\"");
    result
        .lines()
        .filter_map(|line| line.split_once(opens.as_str()))
        .map(|(_, rest)| {
            rest.split_once(closes.as_str())
                .unwrap_or_else(|| panic!("`{next}` follows `{key}`"))
                .0
        })
        .collect()
}

/// The result's shape, pinned: three contestants over two seeds, each seed
/// under each of the three rotations. This test is the golden's producer.
#[test]
fn three_contestants_over_two_seeds_write_the_committed_result() {
    let outcome = gamectl(&[
        "arena",
        THREE_WAY,
        "--operator",
        "easy",
        "--seeds",
        SEEDS,
        "--format",
        "json",
    ]);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.err);
    let actual = pharmakos_gamectl::actual_for(RESULT_GOLDEN).expect("a target directory");
    std::fs::create_dir_all(actual.parent().expect("a parent")).expect("the golden's directory");
    std::fs::write(&actual, outcome.out.as_bytes()).expect("the fresh result");
    // A golden that is not there is a red test naming it, never an empty text
    // compared with the fresh one.
    let committed = std::fs::read_to_string(root().join(RESULT_GOLDEN))
        .unwrap_or_else(|error| panic!("reading {RESULT_GOLDEN}: {error}"));
    assert_eq!(
        committed.replace("\r\n", "\n"),
        outcome.out,
        "the arena result moved; the fresh one is at {}. tests/golden/scenarios/README.md says \
         what a move means",
        actual.display()
    );
    // Six matches: each seed under rotations 0, 1 and 2, in that order, each
    // contestant on each seat once a seed.
    assert_eq!(
        each(&outcome.out, "rotation", "contestant_by_seat"),
        ["0", "1", "2", "0", "1", "2"]
    );
    assert_eq!(
        each(&outcome.out, "contestant_by_seat", "winners"),
        [
            "[0, 1, 2]",
            "[2, 0, 1]",
            "[1, 2, 0]",
            "[0, 1, 2]",
            "[2, 0, 1]",
            "[1, 2, 0]"
        ]
    );
    // The operator is said on the contestant that plays it, a playbook's
    // fingerprint on the playbook, and the safe playbook carries neither.
    for wanted in [
        "{\"contestant\": 0, \"kind\": \"builtin\", \"operator\": \"easy\"}",
        "{\"contestant\": 1, \"kind\": \"playbook\", \"playbook\": \
         \"scenarios/nightly/placeholder.playbook.jsonc\", \"plan_fingerprint\": \"",
        "{\"contestant\": 2, \"kind\": \"safe\"}",
    ] {
        assert!(
            outcome.out.contains(wanted),
            "no `{wanted}` in:\n{}",
            outcome.out
        );
    }
}

/// Every `*.scenario.jsonc` under `scenarios/arena/`, sorted.
#[allow(
    clippy::disallowed_methods,
    reason = "clippy.toml's own reason string sanctions read_dir when the listing is collected and sorted before use, which is what happens below"
)]
fn match_up_files() -> Vec<String> {
    let base = root().join("scenarios").join("arena");
    let mut stack = vec![base];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("scenarios/arena is readable") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.to_string_lossy().ends_with(scenario::SUFFIX) {
                let relative = path.strip_prefix(root()).expect("under the root");
                found.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

/// Every match-up is listed here, is read as a match-up, seats contestants,
/// and holds its event assertions on its own seed through `scenario run`.
#[test]
fn the_match_ups_are_the_whole_set_and_each_plays_its_own_seed() {
    let mut listed: Vec<String> = MATCH_UPS.iter().map(|file| (*file).to_owned()).collect();
    listed.sort();
    assert_eq!(
        match_up_files(),
        listed,
        "a match-up under scenarios/arena/ is missing from MATCH_UPS, so nothing on a pull \
         request checks it plays"
    );
    for file in MATCH_UPS {
        let loaded = scenario::load(&root(), Path::new(file)).expect("a valid match-up");
        assert_eq!(loaded.home, Home::MatchUp, "{file} is read as a match-up");
        arena::contestants_of(&loaded)
            .unwrap_or_else(|failure| panic!("{file}: {}", failure.message));
        let outcome = gamectl(&["scenario", "run", file]);
        assert_eq!(
            outcome.code,
            Exit::Ok,
            "{file}: {}{}",
            outcome.out,
            outcome.err
        );
    }
}

/// A scratch repository root holding the rules table, the placeholder
/// playbook, the seed file and one match-up, so the reader's match-up rules
/// are met by a file that really lives under `scenarios/arena/` and the
/// repository's own folder is never written.
fn scratch_root(name: &str, match_up: &str) -> PathBuf {
    let dir = scratch(name);
    for file in [
        "rules/rules.v1.json",
        "scenarios/nightly/placeholder.playbook.jsonc",
        SEEDS,
    ] {
        let to = dir.join(file);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("a directory");
        std::fs::copy(root().join(file), &to).expect("a copy");
    }
    let to = dir.join(DOCTORED);
    std::fs::create_dir_all(to.parent().expect("a parent")).expect("a directory");
    std::fs::write(&to, match_up).expect("the match-up");
    dir
}

/// The match-up a scratch root holds.
const DOCTORED: &str = "scenarios/arena/doctored.scenario.jsonc";

/// A match-up is held to its rules where it lives: no hash chain, and seats
/// that are contestants.
#[test]
fn a_match_up_with_a_chain_or_a_sealed_seat_is_refused() {
    let text = std::fs::read_to_string(root().join(THREE_WAY)).expect("the match-up");
    // The committed text, moved: the scratch root reads it as a match-up.
    let dir = scratch_root("moved", &text);
    let loaded = scenario::load(&dir, Path::new(DOCTORED)).expect("the match-up, moved");
    assert_eq!(loaded.home, Home::MatchUp);
    for (name, from, to, wanted) in [
        (
            "chain",
            "\"assertions\": [",
            "\"assertions\": [\n    { \"assert\": \"hash_chain_equals\", \"golden\": \
             \"tests/golden/scenarios/arena-result/expected.hashes.txt\" },",
            "an arena match-up carries no hash chain",
        ),
        (
            "sealed",
            "{ \"seat\": 2, \"kind\": \"safe\" }",
            "{ \"seat\": 2, \"kind\": \"sealed\", \"sealed\": \"scenarios/arena/doctored/seat-2\" }",
            "an arena match-up seats two or three contestants",
        ),
        (
            "alone",
            ",\n    { \"seat\": 1, \"kind\": \"playbook\", \"playbook\": \
             \"scenarios/nightly/placeholder.playbook.jsonc\" },\n    { \"seat\": 2, \"kind\": \
             \"safe\" }",
            "",
            "an arena match-up seats two or three contestants",
        ),
    ] {
        assert!(text.contains(from), "the match-up holds `{from}`");
        let dir = scratch_root(name, &text.replacen(from, to, 1));
        let outcome = pharmakos_gamectl::run(
            ["arena", DOCTORED, "--seeds", SEEDS]
                .iter()
                .map(|arg| (*arg).to_owned()),
            &dir,
        );
        assert_eq!(outcome.code, Exit::Input, "{name}: {}", outcome.err);
        assert!(outcome.err.contains(wanted), "{name}: {}", outcome.err);
    }
}

/// A nightly arm seats two contestants, so the arena plays it; the text form
/// says the counts in a person's words, and `--out` writes the result to a
/// file that ends its last line.
#[test]
fn an_arm_is_a_match_up_of_two_and_out_writes_the_text() {
    let dir = scratch("out");
    let out = dir.join("result.txt");
    let outcome = gamectl(&[
        "arena",
        ARM,
        "--seeds",
        SEEDS,
        "--out",
        &out.to_string_lossy(),
    ]);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.err);
    assert!(
        outcome.out.contains("4 match(es) played") && outcome.out.contains("result.txt"),
        "{}",
        outcome.out
    );
    let written = std::fs::read_to_string(&out).expect("the result file");
    for wanted in [
        "contestant 0: the built-in operator (easy)",
        "contestant 1: the playbook scenarios/nightly/placeholder.playbook.jsonc (plan fingerprint ",
        "rotation 1, the seats holding contestants 1/0",
        "of 4 match(es), win_rate_percent",
    ] {
        assert!(written.contains(wanted), "no `{wanted}` in:\n{written}");
    }
    assert!(written.ends_with('\n'), "the file ends its last line");
}

/// The counts hold together over a played run: the winners as contestants
/// are the match's own winners seated, and every match is a win, a share or a
/// loss for every contestant.
#[test]
fn a_played_run_counts_every_match_for_every_contestant() {
    let loaded = scenario::load(&root(), Path::new(THREE_WAY)).expect("the match-up");
    let contestants = arena::contestants_of(&loaded).expect("contestants");
    let seeds = [Listed {
        seed: 0x0102_0304_0506_0708,
        line: 1,
    }];
    let result = arena::play_seeds(
        &root(),
        &loaded,
        &contestants,
        &seeds,
        Operator::Easy,
        "one seed",
    )
    .unwrap_or_else(|failure| panic!("three contestants: {}", failure.message));
    assert_eq!(result.matches.len(), 3);
    for played in &result.matches {
        assert_eq!(played.launches.len(), 3, "a list of launches a seat");
        assert_eq!(played.hunts_unlaunched.len(), 3);
        assert_eq!(
            played.ending.audit.len(),
            3,
            "the audit decides between three"
        );
        let mut from_seats: Vec<usize> = played
            .ending
            .winners
            .iter()
            .map(|seat| {
                *played
                    .contestant_by_seat
                    .get(usize::from(*seat))
                    .expect("a winner is a seat of the match")
            })
            .collect();
        from_seats.sort_unstable();
        assert_eq!(played.winning_contestants, from_seats);
    }
    assert_eq!(result.standings.len(), 3);
    for standing in &result.standings {
        assert_eq!(standing.matches, 3);
        assert_eq!(
            standing.wins + standing.shared + standing.losses,
            3,
            "every match is a win, a share or a loss"
        );
        assert_eq!(
            standing.wins_by_seat.iter().sum::<usize>(),
            standing.wins,
            "{standing:?}"
        );
    }
    // Only the playbook contestant seals a file of its own.
    let sealed: Vec<bool> = result.fingerprints.iter().map(Option::is_some).collect();
    assert_eq!(sealed, [false, true, false]);
}

/// A playbook `submit_plan` refuses fails the run with exit 3, in the arena's
/// words, naming where the contestants sat: never the harness door.
#[test]
fn a_refused_playbook_fails_the_run_and_names_the_seating() {
    let dir = scratch("refused");
    let broken = dir.join("broken.playbook.jsonc");
    std::fs::write(&broken, "{ \"format\": \"nothing\" }\n").expect("the broken playbook");
    let loaded = scenario::load(&root(), Path::new(ARM)).expect("the arm");
    let contestants = [
        Contestant::Builtin(None),
        Contestant::Playbook(broken.to_string_lossy().into_owned()),
    ];
    let seeds = [Listed {
        seed: 0x0102_0304_0506_0708,
        line: 4,
    }];
    let failure = arena::play_seeds(
        &root(),
        &loaded,
        &contestants,
        &seeds,
        Operator::Easy,
        "the seeds",
    )
    .expect_err("the door refuses it");
    assert_eq!(failure.code, Exit::Failed, "{}", failure.message);
    for wanted in [
        "line 4 of the seeds",
        "rotation 0, the seats holding contestants 0/1",
        "seat 1's playbook",
        "in round 1",
        "this contestant is broken",
    ] {
        assert!(
            failure.message.contains(wanted),
            "no `{wanted}` in: {}",
            failure.message
        );
    }
}

#[test]
fn a_sealed_seat_is_no_contestant() {
    let outcome = gamectl(&[
        "arena",
        "scenarios/s4/sealed-replay.scenario.jsonc",
        "--seeds",
        SEEDS,
    ]);
    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    assert!(outcome.err.contains("`sealed`"), "{}", outcome.err);
}

#[test]
fn operator_with_no_builtin_contestant_is_refused() {
    // A playbook seat and a `safe` seat.
    let outcome = gamectl(&[
        "arena",
        "scenarios/skeleton/deploy-and-visit.scenario.jsonc",
        "--operator",
        "easy",
        "--seeds",
        SEEDS,
    ]);
    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    assert!(
        outcome.err.contains("gamectl arena: `--operator`"),
        "{}",
        outcome.err
    );
}

#[test]
fn a_refused_seed_file_is_an_input_error() {
    let dir = scratch("seeds");
    let seeds = dir.join("bad.seeds.txt");
    std::fs::write(&seeds, "0x0102030405060708\nnot a seed\n").expect("the seed file");
    let outcome = gamectl(&["arena", ARM, "--seeds", &seeds.to_string_lossy()]);
    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    assert!(outcome.err.contains("line 2"), "{}", outcome.err);
    let missing = gamectl(&[
        "arena",
        ARM,
        "--seeds",
        &dir.join("none.txt").to_string_lossy(),
    ]);
    assert_eq!(missing.code, Exit::Input, "{}", missing.err);
}

/// The play harness's arm `name`, as its match-up's seat names it: the
/// doctrine file under `scenarios/doctrines/`, read and checked.
fn arm_doctrine(name: &str) -> scenario::SeatDoctrine {
    let path = format!("scenarios/doctrines/{name}.jsonc");
    let read = pharmakos_plan_core::library::doctrine_file(&root().join(&path))
        .expect("the arm's doctrine reads and is checked");
    scenario::SeatDoctrine {
        path,
        steward: pharmakos_operator::doctrine::Steward::checked(read.checked),
        canonical: read.canonical,
    }
}

/// A doctrine file's cards, canonical.
fn doctrine_cards(path: &str) -> Vec<pharmakos_proto::json::Json> {
    let read = pharmakos_plan_core::library::doctrine_file(&root().join(path))
        .unwrap_or_else(|refused| panic!("{path}: {refused:?}"));
    match read.canonical.get("cards") {
        Some(pharmakos_proto::json::Json::Array(cards)) => cards.clone(),
        other => panic!("{path}: cards, not {other:?}"),
    }
}

/// Each arm is Easy's own doctrine less one card, by its label, so an arm's
/// result measures that one card: the never-vouch arm lacks "trust the
/// core", the never-commission arm "the network" and the never-prove arm
/// "prove after own fire", every other card as Easy's, in Easy's order.
#[test]
fn each_arm_is_easys_doctrine_less_one_card() {
    let cards = doctrine_cards;
    let easy = cards("library/doctrines/easy.jsonc");
    for (arm, left_out) in [
        ("scenarios/doctrines/never_vouch.jsonc", "trust the core"),
        ("scenarios/doctrines/never_commission.jsonc", "the network"),
        (
            "scenarios/doctrines/never_prove.jsonc",
            "prove after own fire",
        ),
    ] {
        let less: Vec<_> = easy
            .iter()
            .filter(|card| {
                card.get("label") != Some(&pharmakos_proto::json::Json::String(left_out.to_owned()))
            })
            .cloned()
            .collect();
        assert_eq!(less.len() + 1, easy.len(), "Easy has one card {left_out:?}");
        assert_eq!(cards(arm), less, "{arm}");
    }
}

/// The prove-early arm is Easy's own doctrine with one card changed: its
/// Proving House card reads `always` where Easy's waits for its own fire, and
/// is labelled so (decisions-log item 332). Every other card is Easy's, in
/// Easy's order.
#[test]
fn the_prove_early_arm_is_easys_doctrine_with_its_house_card_played_at_once() {
    use pharmakos_proto::json::Json;
    let label = |card: &Json| card.get("label").cloned();
    let easy = doctrine_cards("library/doctrines/easy.jsonc");
    let early = doctrine_cards("scenarios/doctrines/prove_early.jsonc");
    assert_eq!(early.len(), easy.len());
    let mut changed = 0;
    for (theirs, ours) in easy.iter().zip(&early) {
        if label(theirs) == Some(Json::String(String::from("prove after own fire"))) {
            changed += 1;
            assert_eq!(
                label(ours),
                Some(Json::String(String::from("prove from the start")))
            );
            assert_eq!(
                ours.get("when"),
                Some(&Json::Object(vec![(
                    String::from("always"),
                    Json::Object(Vec::new())
                )]))
            );
            assert_eq!(ours.get("play"), theirs.get("play"), "the same House");
        } else {
            assert_eq!(ours, theirs);
        }
    }
    assert_eq!(changed, 1, "Easy has one House card");
}

/// Removes every `{grade, rote}` entry naming one of `added` from `json`,
/// each of which must stand last in its list, and returns the rotes removed
/// in document order.
fn strip_added(json: &mut pharmakos_proto::json::Json, added: &[&str]) -> Vec<String> {
    use pharmakos_proto::json::Json;
    let names = |entry: &Json| match entry.get("rote") {
        Some(Json::String(rote)) if added.contains(&rote.as_str()) => Some(rote.clone()),
        _ => None,
    };
    let mut removed = Vec::new();
    match json {
        Json::Array(items) => {
            let found: Vec<usize> = items
                .iter()
                .enumerate()
                .filter_map(|(at, item)| names(item).map(|_| at))
                .collect();
            if let Some(first) = found.first() {
                assert_eq!(
                    found,
                    (*first..items.len()).collect::<Vec<usize>>(),
                    "an added starter stands last on its list"
                );
                removed.extend(items.drain(*first..).filter_map(|item| names(&item)));
            }
            for item in items.iter_mut() {
                removed.extend(strip_added(item, added));
            }
        }
        Json::Object(members) => {
            for (_, value) in members.iter_mut() {
                removed.extend(strip_added(value, added));
            }
        }
        _ => {}
    }
    removed
}

/// The two alg arms are the prove-early arm with starter rotes added last on
/// their gun lists, so each runs once the Ledger grants its alg and nothing
/// else changes (decisions-log item 332): `prove_clear` adds `sentry.clear`
/// to its Sentry and `mortar.clear` to its mortar, `prove_choice` adds
/// `sentry.choice` to its Sentry. Take the added entries out and every card
/// is `prove_early`'s, whole.
#[test]
fn each_alg_arm_is_the_prove_early_arm_with_starters_added() {
    use pharmakos_proto::json::Json;
    let early = doctrine_cards("scenarios/doctrines/prove_early.jsonc");
    for (arm, added) in [
        (
            "scenarios/doctrines/prove_clear.jsonc",
            &["sentry.clear", "mortar.clear"][..],
        ),
        (
            "scenarios/doctrines/prove_choice.jsonc",
            &["sentry.choice"][..],
        ),
    ] {
        let mut cards = Json::Array(doctrine_cards(arm));
        let removed = strip_added(&mut cards, added);
        assert_eq!(removed, added, "{arm}: each starter added once");
        assert_eq!(
            cards,
            Json::Array(early.clone()),
            "{arm}: else prove_early's"
        );
    }
}

/// The prove-early arm raises a House, is granted an alg and counts its
/// study in the arena's result, and the never-prove arm across the table is
/// granted none (decisions-log item 332): one seed, each arm on each seat.
#[test]
fn the_arenas_result_counts_each_seats_study() {
    let loaded = scenario::load(&root(), Path::new(PROVE_EARLY)).expect("a valid match-up");
    let contestants = arena::contestants_of(&loaded).expect("two contestants");
    let seeds = [Listed {
        seed: 0x0102_0304_0506_0708,
        line: 1,
    }];
    let result = arena::play_seeds(
        &root(),
        &loaded,
        &contestants,
        &seeds,
        Operator::Easy,
        "one seed",
    )
    .expect("the match-up plays");
    assert_eq!(result.matches.len(), 2, "each arm on each seat");
    for played in &result.matches {
        assert!(played.study.complete, "no event dropped");
        for (seat, contestant) in played.contestant_by_seat.iter().enumerate() {
            let study = played
                .study
                .seats
                .get(seat)
                .unwrap_or_else(|| panic!("seat {seat}'s study"));
            if *contestant == 0 {
                assert!(study.houses > 0, "the prove-early arm raised a House");
                assert!(
                    study.first_alg_round().is_some(),
                    "the prove-early arm was granted an alg: {study:?}"
                );
            } else {
                assert_eq!(study.houses, 0, "the never-prove arm raised no House");
                assert_eq!(study.first_alg_round(), None, "and was granted no alg");
            }
        }
    }
    let json = arena::render_json(&result).expect("the result as JSON");
    assert!(json.contains("\"first_alg_round\": null"), "{json}");
}

/// The whole of M6's loop in a played match (decisions-log item 344): Sapper's
/// commander strips a Sentry in its one round, Easy's sensors see the hand,
/// and Easy's own commander scans the Stake on its way and ends the doubt. Easy
/// strips nothing.
///
/// Two seeds, one with the Sapper at each seat. Until M7's `sense1b`
/// (decisions-log item 357) one seed served for both: since then the Sapper
/// strips only a gun its seat has been told of, which a scout must carry home
/// first, and on the committed hundred seeds it strips in 32 of the 200
/// matches (28 until M7's `sense1c-walk`), in both of one seed's only once. Where
/// it strips, the rest of the loop plays every time. So each seed is pinned with the rotation it strips in,
/// and the other rotation of the same seed, where it is told of no gun, strips
/// nothing. When a change moves the chains and these two stop stripping,
/// find two again the way these were found: play the match-up over
/// `scenarios/arena/hundred.seeds.txt` (`gamectl arena
/// scenarios/arena/sapper.scenario.jsonc --seeds
/// scenarios/arena/hundred.seeds.txt`) and take, from the result's
/// `tampering` rows, a seed on which the Sapper strips with it at seat 0 and
/// one with it at seat 1.
#[test]
fn a_sapper_strips_a_sentry_and_easy_scans_the_stake_it_left_in_doubt() {
    let loaded = scenario::load(&root(), Path::new(SAPPER)).expect("a valid match-up");
    let contestants = arena::contestants_of(&loaded).expect("two contestants");
    // (seed, the rotation the Sapper strips in): rotation 0 seats it at seat
    // 1, rotation 1 at seat 0.
    let pinned: [(u64, usize); 2] = [(0xce3f_b78e_83d8_b8e4, 0), (0x6bf9_98d4_c092_d0ea, 1)];
    let seeds = pinned.map(|(seed, _)| Listed { seed, line: 1 });
    let result = arena::play_seeds(
        &root(),
        &loaded,
        &contestants,
        &seeds,
        Operator::Easy,
        "two seeds",
    )
    .expect("the match-up plays");
    assert_eq!(
        result.matches.len(),
        4,
        "each contestant on each seat, twice"
    );
    for played in &result.matches {
        assert!(played.tampering.complete, "no event dropped");
        assert_eq!(played.tampering.seats.len(), 2, "every seat is listed");
        let strips = pinned.contains(&(played.seed, played.rotation));
        for (seat, contestant) in played.contestant_by_seat.iter().enumerate() {
            let counted = played
                .tampering
                .seats
                .get(seat)
                .unwrap_or_else(|| panic!("seat {seat}'s tampering"));
            if *contestant == 0 {
                assert_eq!(counted.machines_stripped, 0, "Easy never tampers");
                assert_eq!(counted.first_strip_round, None);
                let loop_count = u64::from(strips);
                assert_eq!(
                    counted.hands_seen, loop_count,
                    "it saw the hand: {counted:?}"
                );
                assert_eq!(
                    counted.doubts_cleared, loop_count,
                    "and cleared it: {counted:?}"
                );
                assert_eq!(
                    counted.scans_mended, loop_count,
                    "and mended it: {counted:?}"
                );
            } else if strips {
                assert_eq!(counted.machines_stripped, 1, "one a match: {counted:?}");
                assert_eq!(counted.first_strip_round, Some(5), "in its own round");
                assert_eq!(counted.stakes_stripped, 0);
            } else {
                assert_eq!(counted.machines_stripped, 0, "told of no gun: {counted:?}");
            }
        }
    }
    let json = arena::render_json(&result).expect("the result as JSON");
    assert!(json.contains("\"first_strip_round\": 5"), "{json}");
    assert!(json.contains("\"first_strip_round\": null"), "{json}");
    let text = arena::render_text(&result);
    for line in [
        "seat 0 0 machine(s) 0 Stake(s) 0 broken, seat 1 1 machine(s) 0 Stake(s) 0 broken",
        "seat 0 1 machine(s) 0 Stake(s) 0 broken, seat 1 0 machine(s) 0 Stake(s) 0 broken",
    ] {
        assert!(text.contains(line), "{text}");
    }
}

/// A match-up's `first_round` key reaches the match: the setting's id is
/// hashed with the match, so each setting's chain is its own, and a file
/// that names `cold_start` plays the match one that names none plays
/// (decisions-log item 332; `holdfast.md`, section 13). What each setting
/// does in play is the sim's to hold (`crates/sim/tests/holdfast.rs`,
/// `home_vouched_starts_every_founding_stake_vouched_and_warm_start_enters_at_once`).
#[test]
fn a_match_ups_first_round_setting_is_the_matchs() {
    let cold = scenario::load(&root(), Path::new(PROVE_EARLY)).expect("a valid match-up");
    let warm =
        scenario::load(&root(), Path::new(PROVE_EARLY_WARM_START)).expect("a valid match-up");
    let home =
        scenario::load(&root(), Path::new(PROVE_EARLY_HOME_VOUCHED)).expect("a valid match-up");
    assert_eq!(cold.first_round, None, "the rules table's own");
    assert_eq!(
        warm.first_round,
        Some(pharmakos_sim::holdfast::FirstRound::WarmStart)
    );
    assert_eq!(
        home.first_round,
        Some(pharmakos_sim::holdfast::FirstRound::HomeVouched)
    );
    let chain = |loaded: &scenario::Scenario| {
        scenario::run::play(&root(), loaded)
            .expect("the match-up plays")
            .chain
    };
    assert_ne!(
        chain(&cold),
        chain(&home),
        "the setting's id is hashed with the match, so the two chains part"
    );
    assert_ne!(
        chain(&home),
        chain(&warm),
        "the setting's id is hashed with the match, so the two chains part"
    );
    // Absent is the rules table's own, Cold start, named or not.
    let mut named = cold.clone();
    named.first_round = Some(pharmakos_sim::holdfast::FirstRound::ColdStart);
    assert_eq!(
        chain(&cold),
        chain(&named),
        "absent is the table's Cold start"
    );
}

/// The never-vouch arm presses no vouch, and Easy across the table does
/// (decisions-log item 264): played on the file's own seed, its three rounds.
#[test]
fn the_never_vouch_arm_presses_no_vouch_and_easy_does() {
    let loaded = scenario::load(&root(), Path::new(NEVER_VOUCH)).expect("a valid match-up");
    assert_eq!(
        arena::contestants_of(&loaded).expect("two contestants"),
        vec![
            Contestant::Builtin(None),
            Contestant::Builtin(Some(arm_doctrine("never_vouch"))),
        ]
    );
    let played = scenario::run::play(&root(), &loaded).expect("the match-up plays");
    let vouched = |seat: u8| {
        played
            .events
            .iter()
            .filter(|fired| fired.kind == "stake_vouched" && fired.seat == Some(seat))
            .count()
    };
    assert!(vouched(0) > 0, "Easy vouches for its core");
    assert_eq!(vouched(1), 0, "the arm presses no vouch");
}

/// Easy puts its core and a Stake beside it on the roll and joins them by
/// cable, and the never-commission arm across the table, which vouches as
/// Easy does, commissions nothing (decisions-log item 271): played on the
/// file's own seed, its three rounds. It laid no cable at all until M7's
/// `sense1b`; now every Easy seat, the arm too, cables the Stakes beside its
/// core so that what they learn reaches the seat
/// ([`pharmakos_operator::JoinRound`]), which is not the network card's
/// commission and is not counted here.
#[test]
fn the_never_commission_arm_commissions_nothing_and_easy_joins_a_stake() {
    let loaded = scenario::load(&root(), Path::new(NEVER_COMMISSION)).expect("a valid match-up");
    assert_eq!(
        arena::contestants_of(&loaded).expect("two contestants"),
        vec![
            Contestant::Builtin(None),
            Contestant::Builtin(Some(arm_doctrine("never_commission"))),
        ]
    );
    let played = scenario::run::play(&root(), &loaded).expect("the match-up plays");
    let fired = |kind: &str, seat: u8| {
        played
            .events
            .iter()
            .filter(|fired| fired.kind == kind && fired.seat == Some(seat))
            .count()
    };
    assert!(fired("stake_vouched", 1) > 0, "the arm still vouches");
    assert!(
        fired("stake_commissioned", 0) >= 2,
        "Easy puts its core and its partner on the roll"
    );
    assert!(fired("cable_whole", 0) > 0, "Easy's cable is laid whole");
    assert_eq!(
        fired("stake_commissioned", 1),
        0,
        "the arm commissions nothing"
    );
}

/// A seat that plays a doctrine is named by it in both of the arena's
/// writings (S4's plan, section 8.4): the JSON names the file and the
/// doctrine as it was read (`pharmakos.arena-result.v4`), the text names the
/// file, and the seat that plays Easy's own names neither.
#[test]
fn a_doctrine_seat_is_named_by_its_file_and_as_it_was_read() {
    let loaded = scenario::load(&root(), Path::new(NEVER_VOUCH)).expect("a valid match-up");
    let contestants = arena::contestants_of(&loaded).expect("two contestants");
    let seeds = [Listed {
        seed: 0x0102_0304_0506_0708,
        line: 1,
    }];
    let result = arena::play_seeds(
        &root(),
        &loaded,
        &contestants,
        &seeds,
        Operator::Easy,
        "one seed",
    )
    .expect("the match-up plays");

    let json = arena::render_json(&result).expect("the result as JSON");
    let read = pharmakos_proto::json::read(&json).expect("the result reads");
    assert_eq!(
        read.get("format"),
        Some(&pharmakos_proto::json::Json::String(String::from(
            "pharmakos.arena-result.v4"
        )))
    );
    let listed = match read.get("contestants") {
        Some(pharmakos_proto::json::Json::Array(listed)) => listed,
        other => panic!("a list of contestants, not {other:?}"),
    };
    let doctrine = |index: usize| listed.get(index).and_then(|entry| entry.get("doctrine"));
    assert_eq!(doctrine(0), None, "Easy's own doctrine is not named");
    let arm = arm_doctrine("never_vouch");
    let named = doctrine(1).expect("the arm's doctrine is named");
    assert_eq!(
        named.get("path"),
        Some(&pharmakos_proto::json::Json::String(arm.path.clone()))
    );
    assert_eq!(named.get("read"), Some(&arm.canonical));

    let text = arena::render_text(&result);
    assert!(
        text.contains(&format!(
            "contestant 1: the built-in operator (easy), doctrine {}",
            arm.path
        )),
        "{text}"
    );
    assert!(
        text.contains("contestant 0: the built-in operator (easy)\n"),
        "{text}"
    );
}
