// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `gamectl match tally` (decisions-log item 234): a match played through
//! the external seat, replayed from its folder and counted.
//!
//! The claims held here: the replay's chain is the match's own or nothing is
//! counted; the tally reads the folder and changes nothing in it; a match
//! that is still being played is tallied as far as it has got, and goes on
//! afterwards.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that \
              configuration only recognises #[test] functions and #[cfg(test)] modules -- not \
              an integration test's helper functions. A panic is this file's failure report."
)]

use pharmakos_gamectl::exit::Exit;
use pharmakos_gamectl::external::{LOCK_FILE, MATCH_ID};
use pharmakos_gamectl::tally::TALLY_FORMAT;
use pharmakos_proto::json::{self, Json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The workspace root: this crate is `<root>/crates/gamectl`.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crates/gamectl sits two levels below the workspace root")
        .to_path_buf()
}

/// A folder of this test's own that does not exist yet, for one match.
fn fresh_dir(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let parent = Path::new(env!("CARGO_TARGET_TMPDIR")).join("gamectl-tally");
    std::fs::create_dir_all(&parent).expect("the scratch folder");
    let dir = parent.join(format!("{name}-{}-{serial}", std::process::id()));
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("a dead run's folder {} stays: {error}", dir.display()),
    }
    dir
}

/// Run one command line in process, from the workspace root, on the stack
/// `gamectl`'s `main` runs every command on
/// (`pharmakos_plan_core::stack::player_text_thread`): a match command hosts a
/// whole match, which the test thread's own size was never measured against.
fn gamectl(args: &[&str]) -> pharmakos_gamectl::Outcome {
    let root = root();
    let mut all: Vec<String> = vec![String::from("--root"), root.display().to_string()];
    all.extend(args.iter().map(|arg| (*arg).to_owned()));
    pharmakos_plan_core::stack::player_text_thread("gamectl test")
        .spawn(move || pharmakos_gamectl::run(all, &root))
        .expect("the command's thread starts")
        .join()
        .unwrap_or_else(|_| panic!("the command panicked"))
}

/// Start a two-seat match of `rounds` rounds in a fresh folder and play
/// `played` of them, the outside seat (seat 0) saying ready with nothing
/// submitted each time.
fn played_match(name: &str, rounds: &str, played: usize) -> PathBuf {
    played_match_of(name, rounds, played, &[])
}

/// [`played_match`], with more of `match new`'s flags.
fn played_match_of(name: &str, rounds: &str, played: usize, more: &[&str]) -> PathBuf {
    let dir = fresh_dir(name);
    let at = dir.display().to_string();
    let mut args = vec![
        "match", "new", "--dir", &at, "--seed", "0x234", "--rounds", rounds,
    ];
    args.extend(more);
    let started = gamectl(&args);
    assert_eq!(started.code, Exit::Ok, "{}", started.err);
    for _ in 0..played {
        let ready = gamectl(&["match", "call", "set_ready", "--dir", &at]);
        assert_eq!(ready.code, Exit::Ok, "{}", ready.err);
    }
    dir
}

fn tally_of(dir: &Path) -> pharmakos_gamectl::Outcome {
    gamectl(&["match", "tally", "--dir", &dir.display().to_string()])
}

fn member<'a>(json: &'a Json, key: &str) -> &'a Json {
    json.get(key)
        .unwrap_or_else(|| panic!("no `{key}` in {json:?}"))
}

fn number(json: &Json, key: &str) -> String {
    match member(json, key) {
        Json::Number(text) => text.clone(),
        other => panic!("`{key}` is {other:?}"),
    }
}

/// How often the tally counts `event` for `seat` in `round`.
fn count(tally: &Json, round: &str, seat: Option<&str>, event: &str) -> Option<String> {
    let Json::Array(lines) = member(tally, "counts") else {
        panic!("`counts` is not a list");
    };
    lines
        .iter()
        .find(|line| {
            number(line, "round") == round
                && match (member(line, "seat"), seat) {
                    (Json::Null, None) => true,
                    (Json::Number(found), Some(wanted)) => found == wanted,
                    _ => false,
                }
                && *member(line, "event") == Json::String(event.to_owned())
        })
        .map(|line| number(line, "count"))
}

/// Every file under `dir`, by its path from `dir`, with its bytes.
#[allow(
    clippy::disallowed_methods,
    reason = "clippy.toml's own reason string sanctions read_dir when the listing is collected and sorted before use, which is what happens below"
)]
fn files_of(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let relative = path
                    .strip_prefix(dir)
                    .expect("under the folder")
                    .display()
                    .to_string();
                found.push((relative, std::fs::read(&path).expect("a file")));
            }
        }
    }
    found.sort();
    found
}

/// A match played to its end is replayed whole: the tally says how it ended,
/// counts each seat's events by round, and leaves the folder as it found it.
#[test]
fn an_ended_match_is_tallied_and_its_folder_is_left_alone() {
    let dir = played_match("ended", "2", 2);
    let before = files_of(&dir);
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.err);
    assert!(outcome.err.is_empty(), "{}", outcome.err);
    assert_eq!(
        files_of(&dir),
        before,
        "the tally changed the match's folder"
    );

    let tally = json::read(&outcome.out).expect("one JSON object");
    assert_eq!(
        *member(&tally, "format"),
        Json::String(TALLY_FORMAT.to_owned())
    );
    assert_eq!(
        *member(&tally, "seed"),
        Json::String(String::from("0x0000000000000234"))
    );
    assert_eq!(number(&tally, "seats"), "2");
    assert_eq!(number(&tally, "outside_seat"), "0");
    let Json::Array(played) = member(&tally, "seats_played") else {
        panic!("`seats_played` is not a list");
    };
    let by: Vec<(String, Json)> = played
        .iter()
        .map(|line| (number(line, "seat"), member(line, "by").clone()))
        .collect();
    assert_eq!(
        by,
        [
            (String::from("0"), Json::String(String::from("outside"))),
            (String::from("1"), Json::String(String::from("built_in"))),
        ]
    );
    assert_eq!(number(&tally, "round_limit"), "2");
    assert_eq!(number(&tally, "rounds_replayed"), "2");
    assert_eq!(*member(&tally, "ended"), Json::Bool(true));
    let ending = member(&tally, "ending");
    assert_eq!(
        *member(ending, "end_reason"),
        Json::String(String::from("round_limit"))
    );
    assert_eq!(number(ending, "rounds"), "2");
    assert_eq!(number(&tally, "events_dropped"), "0");
    assert_eq!(
        *member(&tally, "eliminated"),
        Json::Array(Vec::new()),
        "two standing seats played to the round limit"
    );

    // Each seat sealed once a round, and each round's Push opened once for
    // nobody in particular.
    for round in ["1", "2"] {
        for seat in ["0", "1"] {
            assert_eq!(
                count(&tally, round, Some(seat), "plan_sealed").as_deref(),
                Some("1"),
                "round {round}, seat {seat}"
            );
        }
        assert_eq!(
            count(&tally, round, None, "push_started").as_deref(),
            Some("1"),
            "round {round}"
        );
    }
    assert_eq!(count(&tally, "3", None, "push_started"), None);

    shots_hold_together(&tally);
}

/// S4's slice 3's measures (decisions-log item 274) read from a real match's
/// lines: Easy, seat 1, builds its network on this seed, and each count of
/// the `network` member agrees with the event counts the same tally prints.
#[test]
fn slice_threes_network_counts_agree_with_the_matchs_own_lines() {
    let dir = fresh_dir("network");
    let at = dir.display().to_string();
    let started = gamectl(&[
        "match",
        "new",
        "--dir",
        &at,
        "--seed",
        "0x00000000ca5caded",
        "--rounds",
        "3",
    ]);
    assert_eq!(started.code, Exit::Ok, "{}", started.err);
    for _ in 0..3 {
        let ready = gamectl(&["match", "call", "set_ready", "--dir", &at]);
        assert_eq!(ready.code, Exit::Ok, "{}", ready.err);
    }
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.err);
    let tally = json::read(&outcome.out).expect("one JSON object");
    let network = member(&tally, "network");
    assert_eq!(*member(network, "complete"), Json::Bool(true));
    let Json::Array(seats) = member(network, "seats") else {
        panic!("`seats` is not a list");
    };
    let told = |seat: &str, event: &str| -> u64 {
        ["1", "2", "3"]
            .iter()
            .filter_map(|round| count(&tally, round, Some(seat), event))
            .map(|times| times.parse::<u64>().expect("a count"))
            .sum()
    };
    let field = |line: &Json, key: &str| -> u64 { number(line, key).parse().expect("a count") };
    for line in seats {
        let seat = number(line, "seat");
        assert_eq!(
            field(line, "voxels_laid"),
            told(&seat, "cable_laid"),
            "seat {seat}"
        );
        assert_eq!(field(line, "cuts"), told(&seat, "cable_cut"), "seat {seat}");
        assert_eq!(
            field(line, "set_apart"),
            told(&seat, "stake_set_apart"),
            "seat {seat}"
        );
        assert!(field(line, "commissioned") <= told(&seat, "stake_commissioned"));
        assert!(field(line, "commissioned") <= field(line, "stakes"));
        assert!(field(line, "never_joined") <= field(line, "commissioned"));
        assert!(
            field(line, "relaid") + field(line, "still_cut") <= field(line, "cuts"),
            "seat {seat}"
        );
    }
    // Easy builds its network: it commissions its core and a Stake, lays
    // cable between them, and the network joins both.
    let easy = seats
        .iter()
        .find(|line| number(line, "seat") == "1")
        .expect("seat 1 is listed");
    assert!(field(easy, "voxels_laid") > 0, "{easy:?}");
    assert!(field(easy, "drone_ms") > 0, "{easy:?}");
    assert!(field(easy, "commissioned") >= 2, "{easy:?}");
    assert!(told("1", "stake_joined") >= 2, "{easy:?}");
    assert_eq!(field(easy, "never_joined"), 0, "{easy:?}");

    study_holds_together(&tally, &["1", "2", "3"]);
}

/// A seat that raises a Proving House is counted as studying (decisions-log
/// item 332): the outside seat seals `a-house-at-the-core`'s two playbooks,
/// which raise a House at its core, vouch it and scan it, and the tally
/// counts the House, the clean book, the countersign and the algs the
/// Ledger grants at round 2's settlement, with the proof entered on the
/// judgement line; the built-in seat studies nothing.
#[test]
fn a_seat_that_raises_a_house_is_counted_studying() {
    let dir = fresh_dir("house");
    let at = dir.display().to_string();
    let started = gamectl(&[
        "match",
        "new",
        "--dir",
        &at,
        "--seed",
        "0x00000000ca5caded",
        "--rounds",
        "2",
    ]);
    assert_eq!(started.code, Exit::Ok, "{}", started.err);
    for round in ["1", "2"] {
        let playbook = root()
            .join("scenarios/s4/a-house-at-the-core/seat-0")
            .join(format!("{round}.jsonc"));
        let sealed = gamectl(&[
            "match",
            "submit",
            &playbook.display().to_string(),
            "--dir",
            &at,
        ]);
        assert_eq!(sealed.code, Exit::Ok, "{}", sealed.err);
        let ready = gamectl(&["match", "call", "set_ready", "--dir", &at]);
        assert_eq!(ready.code, Exit::Ok, "{}", ready.err);
    }
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.err);
    let tally = json::read(&outcome.out).expect("one JSON object");
    let study = member(&tally, "study");
    let Json::Array(seats) = member(study, "seats") else {
        panic!("`seats` is not a list");
    };
    let field = |line: &Json, key: &str| -> u64 { number(line, key).parse().expect("a count") };
    let [outside, easy] = seats.as_slice() else {
        panic!("two seats: {seats:?}");
    };
    assert_eq!(field(outside, "houses"), 1, "{outside:?}");
    assert_eq!(field(outside, "books_clean"), 1, "{outside:?}");
    assert_eq!(field(outside, "countersigns"), 1, "{outside:?}");
    assert_eq!(number(outside, "first_alg_round"), "2", "{outside:?}");
    let Json::Array(algs) = member(outside, "algs") else {
        panic!("`algs` is not a list");
    };
    assert!(!algs.is_empty(), "{outside:?}");
    let Json::Array(lines) = member(outside, "lines") else {
        panic!("`lines` is not a list");
    };
    let judgement = lines
        .iter()
        .find(|line| *member(line, "line") == Json::String(String::from("judgement")))
        .expect("the judgement line is listed");
    assert!(field(judgement, "proof_entered") > 0, "{judgement:?}");
    assert_eq!(
        usize::try_from(field(judgement, "steps_granted")).ok(),
        Some(algs.len()),
        "every alg granted here is a judgement step"
    );
    assert_eq!(field(easy, "houses"), 0, "Easy raises no House");
    study_holds_together(&tally, &["1", "2"]);
}

/// M5's measures (decisions-log item 332) agree with the feed's own counts
/// in the same tally: every seat listed, in order, and each line count the
/// `study` member makes is the count of its kind on that seat's feed. A grant
/// of the Resonance Spire is no alg, so the algs are at most the
/// `licence_awarded` lines.
fn study_holds_together(tally: &Json, rounds: &[&str]) {
    let study = member(tally, "study");
    assert_eq!(*member(study, "complete"), Json::Bool(true));
    let Json::Array(seats) = member(study, "seats") else {
        panic!("`seats` is not a list");
    };
    let listed: Vec<String> = seats.iter().map(|line| number(line, "seat")).collect();
    let all: Vec<String> = (0..listed.len()).map(|seat| seat.to_string()).collect();
    assert_eq!(listed, all, "every seat, in order");
    for line in seats {
        let seat = number(line, "seat");
        let told = |event: &str| -> u64 {
            rounds
                .iter()
                .filter_map(|round| count(tally, round, Some(&seat), event))
                .map(|times| times.parse::<u64>().expect("a count"))
                .sum()
        };
        let field = |key: &str| -> u64 { number(line, key).parse().expect("a count") };
        for (key, event) in [
            ("books_clean", "book_clean"),
            ("countersigns", "stake_countersigned"),
            ("benches_lost", "bench_lost"),
            ("challenges_passed", "challenge_passed"),
        ] {
            assert_eq!(field(key), told(event), "seat {seat}: {key}");
        }
        assert_eq!(
            field("own_fire_shots") + field("own_fire_blasts"),
            told("own_fire"),
            "seat {seat}"
        );
        assert!(field("challenges_kept") <= field("challenges_passed"));
        let Json::Array(algs) = member(line, "algs") else {
            panic!("`algs` is not a list");
        };
        let granted = u64::try_from(algs.len()).expect("a count");
        assert!(granted <= told("licence_awarded"), "seat {seat}");
        assert_eq!(
            *member(line, "first_alg_round") == Json::Null,
            algs.is_empty(),
            "seat {seat}: a first round exactly when an alg was granted"
        );
    }
}

/// S4's slice 1's measures (decisions-log item 258) in a two-seat tally of
/// two rounds: every per-seat list names both seats, a seat's own-fire losses
/// are among its killing shots on the feed, and its commander deaths to its
/// own fire are the commander lines of those losses.
fn shots_hold_together(tally: &Json) {
    let shots = member(tally, "shots");
    for list in [
        "sentries_built",
        "own_commander_deaths",
        "first_sentry",
        "bystander_credit",
    ] {
        let Json::Array(lines) = member(shots, list) else {
            panic!("`{list}` is not a list");
        };
        let seats: Vec<String> = lines.iter().map(|line| number(line, "seat")).collect();
        assert_eq!(seats, ["0", "1"], "`{list}` lists every seat, in order");
    }
    let Json::Array(own) = member(shots, "own_fire") else {
        panic!("`own_fire` is not a list");
    };
    for seat in ["0", "1"] {
        let lost = |cause: Option<&str>| -> u64 {
            own.iter()
                .filter(|line| number(line, "seat") == seat)
                .filter(|line| {
                    cause.is_none_or(|cause| {
                        *member(line, "cause") == Json::String(cause.to_owned())
                    })
                })
                .map(|line| number(line, "count").parse::<u64>().expect("a count"))
                .sum()
        };
        let told: u64 = ["1", "2"]
            .iter()
            .filter_map(|round| count(tally, round, Some(seat), "killing_shot"))
            .map(|times| times.parse::<u64>().expect("a count"))
            .sum();
        assert!(
            lost(None) <= told,
            "seat {seat}: own-fire losses are killing shots"
        );
        let Json::Array(deaths) = member(shots, "own_commander_deaths") else {
            panic!("`own_commander_deaths` is not a list");
        };
        let died = deaths
            .iter()
            .find(|line| number(line, "seat") == seat)
            .map(|line| number(line, "count").parse::<u64>().expect("a count"));
        assert_eq!(died, Some(lost(Some("commander"))), "seat {seat}");
    }
}

/// A match still being played is tallied as far as it has got, says it has
/// not ended, and goes on afterwards; the whole match's tally then begins
/// with the same lines.
#[test]
fn a_match_in_progress_is_tallied_so_far_and_goes_on() {
    let dir = played_match("so-far", "2", 1);
    let at = dir.display().to_string();
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.err);
    let first = json::read(&outcome.out).expect("one JSON object");
    assert_eq!(number(&first, "rounds_replayed"), "1");
    assert_eq!(*member(&first, "ended"), Json::Bool(false));
    assert_eq!(*member(&first, "ending"), Json::Null);
    assert_eq!(count(&first, "2", None, "push_started"), None);

    let ready = gamectl(&["match", "call", "set_ready", "--dir", &at]);
    assert_eq!(ready.code, Exit::Ok, "{}", ready.err);
    let whole = json::read(&tally_of(&dir).out).expect("one JSON object");
    assert_eq!(*member(&whole, "ended"), Json::Bool(true));
    let (Json::Array(first), Json::Array(whole)) =
        (member(&first, "counts"), member(&whole, "counts"))
    else {
        panic!("`counts` is not a list");
    };
    // Round 1's Push is the same Push. What the recap and the next Lull's
    // opening leave on the feed is read in round 2, which the first tally
    // never opened, so its lines are a subset and not a prefix.
    for line in first {
        assert!(whole.contains(line), "{line:?} is not in the whole tally");
    }
}

/// No round played, nothing to count.
#[test]
fn a_match_with_no_round_played_is_refused() {
    let dir = played_match("unplayed", "2", 0);
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    assert!(outcome.out.is_empty(), "{}", outcome.out);
    assert!(outcome.err.contains("no round's chain"), "{}", outcome.err);
}

/// A replay that is not the match counts nothing: a chain file that differs
/// by one digit fails the command, naming the line.
#[test]
fn a_replay_that_differs_from_the_folders_chain_counts_nothing() {
    let dir = played_match("differs", "1", 1);
    let chain = dir
        .join("matches")
        .join(MATCH_ID)
        .join("replay")
        .join("1.hashes.txt");
    let text = std::fs::read_to_string(&chain).expect("round 1's chain");
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let third = lines.get_mut(2).expect("a third line");
    let last = third.pop().expect("a digit");
    third.push(if last == '0' { '1' } else { '0' });
    std::fs::write(&chain, format!("{}\n", lines.join("\n"))).expect("the doctored chain");

    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Failed, "{}", outcome.err);
    assert!(outcome.out.is_empty(), "{}", outcome.out);
    assert!(
        outcome.err.contains("round 1's chain differs") && outcome.err.contains("at line 3 of"),
        "{}",
        outcome.err
    );
    assert!(
        !dir.join(LOCK_FILE).exists(),
        "a failed tally left the folder held"
    );
}

/// A sealed file changed since the match is another match: the door refuses
/// it or the chain differs, and either way nothing is counted.
#[test]
fn a_sealed_file_changed_since_the_match_counts_nothing() {
    let dir = played_match("resealed", "1", 1);
    let seats = dir.join("matches").join(MATCH_ID).join("seats");
    let other = std::fs::read(seats.join("1").join("sealed").join("1.jsonc")).expect("seat 1's");
    let own = seats.join("0").join("sealed").join("1.jsonc");
    assert_ne!(
        std::fs::read(&own).expect("seat 0's"),
        other,
        "the two seats sealed different files"
    );
    std::fs::write(&own, other).expect("the swapped file");

    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Failed, "{}", outcome.err);
    assert!(outcome.out.is_empty(), "{}", outcome.out);
    assert!(
        outcome.err.contains("was refused by `submit_plan`")
            || outcome.err.contains("round 1's chain differs"),
        "{}",
        outcome.err
    );
}

/// Other rules are said as other rules, before anything is replayed: a
/// header that records another rules hash fails the command.
#[test]
fn a_match_played_under_other_rules_is_refused_as_that() {
    let dir = played_match("rules", "1", 1);
    let header = dir.join("matches").join(MATCH_ID).join("match.json");
    let text = std::fs::read_to_string(&header).expect("the header");
    let tally = json::read(&tally_of(&dir).out).expect("one JSON object");
    let Json::String(hash) = member(&tally, "rules_hash") else {
        panic!("`rules_hash` is not text");
    };
    assert!(text.contains(hash.as_str()), "the header records {hash}");
    std::fs::write(&header, text.replace(hash.as_str(), "0000000000000000")).expect("the header");

    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Failed, "{}", outcome.err);
    assert!(outcome.out.is_empty(), "{}", outcome.out);
    assert!(outcome.err.contains("under other rules"), "{}", outcome.err);
}

/// Nothing is counted across a missing round: a folder that holds round 2's
/// chain and not round 1's is refused, naming both.
#[test]
fn a_folder_with_a_round_missing_is_refused() {
    let dir = played_match("gap", "2", 2);
    let replay = dir.join("matches").join(MATCH_ID).join("replay");
    std::fs::remove_file(replay.join("1.hashes.txt")).expect("round 1's chain removed");
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    assert!(outcome.out.is_empty(), "{}", outcome.out);
    assert!(
        outcome.err.contains("round 2's chain and not round 1's"),
        "{}",
        outcome.err
    );
}

/// The folder is found from the working directory and its files are read by
/// a runner that reads against `--root`: a relative `--dir` under a root
/// that is not the working directory is the same folder to both. The binary
/// is run for this one, because the working directory is the process's.
#[test]
fn a_relative_folder_is_read_against_the_working_directory() {
    let dir = played_match("relative", "1", 1);
    let parent = dir.parent().expect("a parent");
    let name = dir.file_name().expect("a name");
    let ran = std::process::Command::new(env!("CARGO_BIN_EXE_gamectl"))
        .current_dir(parent)
        .arg("--root")
        .arg(root())
        .args(["match", "tally", "--dir"])
        .arg(name)
        .output()
        .expect("gamectl ran");
    let out = String::from_utf8(ran.stdout).expect("UTF-8");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let tally = json::read(&out).expect("one JSON object");
    assert_eq!(number(&tally, "rounds_replayed"), "1");
}

/// Three seats, the outside seat not seat 0: every seat's sealed files are
/// replayed, and the tally names the outside seat.
#[test]
fn three_seats_with_the_outside_seat_in_the_middle_are_tallied() {
    let dir = played_match_of("three", "1", 1, &["--seats", "3", "--seat", "1"]);
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.err);
    let tally = json::read(&outcome.out).expect("one JSON object");
    assert_eq!(number(&tally, "seats"), "3");
    assert_eq!(number(&tally, "outside_seat"), "1");
    for seat in ["0", "1", "2"] {
        assert_eq!(
            count(&tally, "1", Some(seat), "plan_sealed").as_deref(),
            Some("1"),
            "seat {seat}"
        );
    }
    let Json::Array(audit) = member(member(&tally, "ending"), "audit") else {
        panic!("`audit` is not a list");
    };
    assert_eq!(audit.len(), 3, "the audit has a line for every seat");
}

/// The tally reads under the folder's lock: a folder a command holds is
/// refused, as it is for every other command.
#[test]
fn a_held_folder_is_refused() {
    let dir = played_match("held", "1", 1);
    std::fs::write(dir.join(LOCK_FILE), "").expect("a lock");
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    assert!(outcome.err.contains(LOCK_FILE), "{}", outcome.err);
}

/// A folder that holds no match is refused, and an operand is a usage error.
#[test]
fn no_match_and_an_operand_are_refused() {
    let dir = fresh_dir("nothing");
    std::fs::create_dir_all(&dir).expect("an empty folder");
    let outcome = tally_of(&dir);
    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    assert!(
        !dir.join(LOCK_FILE).exists(),
        "a refused tally left the folder held"
    );

    let outcome = gamectl(&[
        "match",
        "tally",
        "extra",
        "--dir",
        &dir.display().to_string(),
    ]);
    assert_eq!(outcome.code, Exit::Usage, "{}", outcome.err);
}
