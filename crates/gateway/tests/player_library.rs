// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The player's own library (S4's slice 2, decisions-log item 263): a rote
//! saved from the caller's text is written once under the name given, listed
//! by `get_vocabulary` to the seat played at this machine and to no other, and
//! every refusal is typed and writes nothing. The listing's two caps hold the
//! vocabulary's worst answer well inside the answer's cap.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

mod support;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pharmakos_gateway::advice::Advice;
use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::host::{Host, safe_playbook};
use pharmakos_gateway::probation::Preset;
use pharmakos_gateway::rpc::Request;
use pharmakos_gateway::serve::{Advisor, BuiltInSeat, InProcessSeats, Operators};
use pharmakos_gateway::surface::Surface;
use pharmakos_plan_core::library::{MAX_LISTED_ROTES, MAX_ROTE_FILE_BYTES};
use pharmakos_proto::json::Json;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::world::WorldConfig;

use support::{
    FIRST_LULL_MS, SEED, array_of, call, code, library_folder, quote, request, result, rules,
    seat_token, text_of,
};

/// The shipped library's rotes, in its order (file-name order): every
/// machine's basic, kin-mark, marking and stand-down rotes (M3's `gun3`,
/// decisions-log item 306), the core's raw rote (item 310), and from M5's
/// `study3` (item 330) every machine's armed rote and the judgement line's
/// three starters, `mortar.clear`, `sentry.choice` and `sentry.clear`.
const SHIPPED_ROTES: [&str; 24] = [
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

/// The shipped library's rotes, then `more`.
fn shipped_then(more: &[&str]) -> Vec<String> {
    SHIPPED_ROTES
        .iter()
        .chain(more)
        .map(|name| (*name).to_owned())
        .collect()
}

/// Where the rote sits in [`TEXT`].
const POINTER: &str = "/declarative/route/0/interface/rows/0/install_rote/rote";

/// A text whose one visit installs a two-card rote.
const TEXT: &str = r#"// a visit that installs a rote
{"declarative": {"route": [{"interface": {"beacon": {"beacon_id": "b_00"}, "rows": [
  {"install_rote": {"rote": {"id": "sentry.kin", "machine": "sentry", "cards": [
    {"label": "a friend", "when": {"answered": {}}, "act": {"hold_fire": {}}},
    {"label": "anything else", "when": {"unanswered_in_arc": {}}, "act": {"fire": {}}}
  ]}}}
]}}]}}"#;

/// A fresh folder for one test's player's library.
fn library(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("player-library-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

/// A two-seat match in its opening Lull whose human seat is seat 0, keeping
/// the player's library at `player` when there is one.
fn hosted(player: Option<PathBuf>) -> Surface {
    let seats = [SeatId::new(0), SeatId::new(1)];
    let mut surface = Surface::new(
        "m-player-library",
        SEED,
        rules(),
        FogPolicy::fogged(),
        &seats,
    )
    .expect("a match id")
    .with_preset(Preset::Custom, Some(SeatId::new(0)));
    let host = Host::open(
        &WorldConfig {
            match_seed: SEED,
            seats: 2,
            rules: rules(),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![1_000],
                round_limit: 3,
                first_round: None,
            },
        },
        Some(library_folder()),
    )
    .expect("a match");
    surface.attach(host).expect("attached");
    surface
        .set_phase_remaining_ms(pharmakos_sim::math::quantity::Ms::new(FIRST_LULL_MS))
        .expect("a countdown");
    surface.open_lull().expect("the opening Lull");
    if let Some(folder) = player {
        surface.keep_player_library(folder);
    }
    surface
}

fn save(surface: &mut Surface, seat: u8, text: &str, pointer: &str, id: &str) -> Json {
    let token = seat_token(surface, seat);
    call(
        surface,
        &token,
        "save_rote",
        &format!(
            r#"{{"playbook_jsonc":{},"pointer":{},"rote_id":{}}}"#,
            quote(text),
            quote(pointer),
            quote(id)
        ),
    )
}

fn rote_names(surface: &mut Surface, seat: u8) -> (Vec<String>, Vec<(String, String)>) {
    let token = seat_token(surface, seat);
    let words = result(
        &call(surface, &token, "get_vocabulary", "{}"),
        "get_vocabulary",
    );
    let names = array_of(&words, "rotes")
        .iter()
        .map(|entry| text_of(entry, "name"))
        .collect();
    let refused = array_of(&words, "rotes_refused")
        .iter()
        .map(|entry| {
            (
                text_of(entry, "reason"),
                entry
                    .get("count")
                    .map(|count| pharmakos_proto::json::write(count).trim_end().to_owned())
                    .unwrap_or_default(),
            )
        })
        .collect();
    (names, refused)
}

fn rote_file_of(id: &str, label: &str) -> String {
    format!(
        "{{\"id\": {}, \"machine\": \"sentry\", \"cards\": [{{\"label\": {}, \"when\": \
         {{\"motion_in_arc\": {{}}}}, \"act\": {{\"fire\": {{}}}}}}]}}\n",
        quote(id),
        quote(label)
    )
}

#[test]
fn a_rote_saved_by_the_human_seat_is_listed_to_it_and_to_no_other_seat() {
    let folder = library("saved");
    let mut surface = hosted(Some(folder.clone()));
    let saved = result(&save(&mut surface, 0, TEXT, POINTER, "my.kin"), "save_rote");
    assert_eq!(text_of(&saved, "rote_id"), "my.kin");
    assert!(text_of(&saved, "title").contains("a friend"), "{saved:?}");

    let file = std::fs::read_to_string(folder.join("rotes").join("my.kin.jsonc")).expect("written");
    assert!(file.contains("\"id\": \"my.kin\""), "{file}");
    assert!(file.contains("hold_fire"), "{file}");

    let (mine, _) = rote_names(&mut surface, 0);
    assert_eq!(
        mine,
        shipped_then(&["my.kin"]),
        "shipped first, then the player's"
    );
    let (theirs, _) = rote_names(&mut surface, 1);
    assert_eq!(theirs, shipped_then(&[]), "never another seat's");
}

#[test]
fn every_refusal_is_typed_and_writes_nothing() {
    let folder = library("refusals");
    let mut surface = hosted(Some(folder.clone()));
    let refused = |surface: &mut Surface, seat: u8, text: &str, pointer: &str, id: &str| {
        code(&save(surface, seat, text, pointer, id))
    };
    assert_eq!(
        refused(&mut surface, 1, TEXT, POINTER, "theirs"),
        "FORBIDDEN_SCOPE"
    );
    for id in [
        "",
        "My.Kin",
        ".hidden",
        "ends.",
        "con",
        "a/b",
        "a\\b",
        &"x".repeat(49),
    ] {
        assert_eq!(
            refused(&mut surface, 0, TEXT, POINTER, id),
            "INVALID_ARGUMENT",
            "{id:?}"
        );
    }
    assert_eq!(
        refused(&mut surface, 0, TEXT, POINTER, "sentry.kin"),
        "INVALID_ARGUMENT"
    );
    assert_eq!(
        refused(&mut surface, 0, TEXT, "/declarative", "mine"),
        "INVALID_ARGUMENT"
    );
    assert_eq!(
        refused(&mut surface, 0, TEXT, "/nothing/here", "mine"),
        "INVALID_ARGUMENT"
    );
    assert_eq!(
        refused(&mut surface, 0, "not jsonc", POINTER, "mine"),
        "INVALID_ARGUMENT"
    );
    let long = TEXT.replace("a friend", &"f".repeat(MAX_ROTE_FILE_BYTES));
    assert_eq!(
        refused(&mut surface, 0, &long, POINTER, "mine"),
        "INVALID_ARGUMENT"
    );
    assert!(!folder.join("rotes").exists(), "nothing was written");

    let saved = result(&save(&mut surface, 0, TEXT, POINTER, "mine"), "save_rote");
    assert_eq!(text_of(&saved, "rote_id"), "mine");
    assert_eq!(
        refused(&mut surface, 0, TEXT, POINTER, "mine"),
        "INVALID_ARGUMENT",
        "taken"
    );

    let mut elsewhere = hosted(None);
    assert_eq!(
        refused(&mut elsewhere, 0, TEXT, POINTER, "mine"),
        "INVALID_ARGUMENT"
    );
    let (names, _) = rote_names(&mut elsewhere, 0);
    assert_eq!(names, shipped_then(&[]), "no player's library here");
}

#[test]
fn a_player_file_under_a_shipped_name_and_files_past_the_count_are_refused_said() {
    let folder = library("count");
    let rotes = folder.join("rotes");
    std::fs::create_dir_all(&rotes).expect("a folder");
    std::fs::write(
        rotes.join("sentry.kin.jsonc"),
        rote_file_of("sentry.kin", "mine"),
    )
    .unwrap();
    std::fs::write(rotes.join("big.jsonc"), " ".repeat(MAX_ROTE_FILE_BYTES + 1)).unwrap();
    // The shipped rotes, so this many more fills the listing, and two past it.
    let room = MAX_LISTED_ROTES - SHIPPED_ROTES.len();
    for index in 0..room + 2 {
        let id = format!("r{index:03}");
        std::fs::write(rotes.join(format!("{id}.jsonc")), rote_file_of(&id, "x")).unwrap();
    }
    let mut surface = hosted(Some(folder));
    let (names, refused) = rote_names(&mut surface, 0);
    assert_eq!(names.len(), MAX_LISTED_ROTES);
    assert_eq!(
        refused,
        [
            (String::from("too_large"), String::from("1")),
            (String::from("rote_id_taken"), String::from("1")),
            (String::from("over_the_count"), String::from("2")),
        ]
    );
    assert_eq!(
        code(&save(&mut surface, 0, TEXT, POINTER, "one.more")),
        "INVALID_ARGUMENT",
        "the library is full"
    );
}

/// The listing's two caps bound `get_vocabulary`'s answer: every rote listed
/// at the most bytes a file may hold, its label made of the character that
/// costs the most to send for each byte of the file, and the answer is still
/// within three quarters of the answer's cap, as AGENTS.md section 7 holds
/// every answer to.
#[test]
fn the_fullest_listing_answers_whole() {
    let folder = library("worst");
    let rotes = folder.join("rotes");
    std::fs::create_dir_all(&rotes).expect("a folder");
    for index in 0..MAX_LISTED_ROTES {
        let id = format!("w{index:03}");
        // A backslash is two bytes in the file and doubles again at every
        // escaping on the way out (the skeleton is JSON inside a JSON
        // string): the most bytes sent for a byte of file. A control
        // character is six bytes in the file and about seven sent. The label
        // is as many as the file holds.
        let room = MAX_ROTE_FILE_BYTES
            .checked_sub(rote_file_of(&id, "").len())
            .expect("an empty label fits");
        let label = "\\".repeat(room.checked_div(2).expect("two"));
        assert!(
            rote_file_of(&id, &format!("{label}\\")).len() > MAX_ROTE_FILE_BYTES,
            "one more would not fit"
        );
        let file = rote_file_of(&id, &label);
        assert!(file.len() <= MAX_ROTE_FILE_BYTES);
        std::fs::write(rotes.join(format!("{id}.jsonc")), file).unwrap();
    }
    let mut surface = hosted(Some(folder));
    let token = seat_token(&mut surface, 0);
    let answer = call(&mut surface, &token, "get_vocabulary", "{}");
    let (names, refused) = rote_names(&mut surface, 0);
    assert_eq!(names.len(), MAX_LISTED_ROTES);
    assert_eq!(refused.len(), 1, "two over the count: {refused:?}");
    let bytes = pharmakos_proto::json::write(&answer).len();
    let cap = pharmakos_proto::transport::MAX_ANSWER_BYTES;
    assert!(
        bytes.saturating_mul(4) <= cap.saturating_mul(3),
        "the fullest vocabulary is {bytes} bytes, past three quarters of {cap}"
    );
}

/// An advisor reading as the seat it advises: the host minted its token for
/// itself.
struct ReadingAdvisor(Arc<Mutex<Vec<String>>>);

impl Advisor for ReadingAdvisor {
    fn advise(&mut self, _seat: u8, call: &mut dyn FnMut(&Request) -> Json) -> Advice {
        let words = call(&request("get_vocabulary", "{}"));
        let saved = call(&request(
            "save_rote",
            &format!(
                r#"{{"playbook_jsonc":{},"pointer":{},"rote_id":"advised"}}"#,
                quote(TEXT),
                quote(POINTER)
            ),
        ));
        if let Ok(mut told) = self.0.lock() {
            let words = result(&words, "get_vocabulary");
            told.extend(
                array_of(&words, "rotes")
                    .iter()
                    .map(|entry| text_of(entry, "name")),
            );
            told.push(format!("save_rote: {}", code(&saved)));
        }
        Advice {
            safe_playbook_jsonc: safe_playbook().expect("the fallback"),
            suggestions: Vec::new(),
            start_here: None,
            drafting: pharmakos_gateway::advice::Drafting::Nothing,
        }
    }
}

/// The human seat advised, and no seat played by the host.
struct AdvisesTheHuman(Option<ReadingAdvisor>);

impl Operators for AdvisesTheHuman {
    fn built_in(&mut self, _seat: u8) -> Option<Box<dyn BuiltInSeat>> {
        None
    }

    fn advisor(&mut self, seat: u8) -> Option<Box<dyn Advisor>> {
        if seat != 0 {
            return None;
        }
        let advisor: Box<dyn Advisor> = Box::new(self.0.take()?);
        Some(advisor)
    }
}

/// An advisor calls as the human seat, through a token the host minted for
/// itself: it is shown the shipped rotes alone and saves nothing, though the
/// human's own client is shown the player's (decisions-log item 263 (4)).
#[test]
fn the_advisor_sees_the_shipped_rotes_alone_and_saves_nothing() {
    let folder = library("advised");
    let mut surface = hosted(Some(folder.clone()));
    let saved = result(&save(&mut surface, 0, TEXT, POINTER, "my.kin"), "save_rote");
    assert_eq!(text_of(&saved, "rote_id"), "my.kin");
    let told = Arc::new(Mutex::new(Vec::new()));
    let mut operators = AdvisesTheHuman(Some(ReadingAdvisor(Arc::clone(&told))));
    let mut seats = InProcessSeats::open(
        &mut surface,
        &[SeatId::new(0), SeatId::new(1)],
        Some(0),
        &mut operators,
    )
    .expect("in-process seats");
    seats.plan(&mut surface);
    let told = told.lock().expect("told").clone();
    assert_eq!(
        told,
        shipped_then(&["save_rote: FORBIDDEN_SCOPE"]),
        "the shipped rotes alone"
    );
    assert!(!folder.join("rotes").join("advised.jsonc").exists());
    let (mine, _) = rote_names(&mut surface, 0);
    assert_eq!(mine, shipped_then(&["my.kin"]), "the client's own");
}

/// A rote whose card names an alg the seat does not hold is listed locked:
/// the alg lock, a reason that names the alg, and no skeleton to insert,
/// since the Ledger would refuse the row (`E0526`; M5's `study2`). A rote
/// that names no alg is listed open.
#[test]
fn a_player_rote_that_needs_an_alg_is_listed_locked() {
    let folder = library("alg");
    let mut surface = hosted(Some(folder));
    let needs = TEXT.replacen(
        r#""act": {"fire": {}}"#,
        r#""act": {"fire": {"check": "CLEAR_BLAST"}}"#,
        1,
    );
    assert_ne!(needs, TEXT);
    for (text, id) in [(needs.as_str(), "my.blast"), (TEXT, "my.kin")] {
        let saved = result(&save(&mut surface, 0, text, POINTER, id), "save_rote");
        assert_eq!(text_of(&saved, "rote_id"), id);
    }
    let token = seat_token(&mut surface, 0);
    let words = result(
        &call(&mut surface, &token, "get_vocabulary", "{}"),
        "get_vocabulary",
    );
    let rotes = array_of(&words, "rotes");
    let entry = |name: &str| {
        rotes
            .iter()
            .find(|entry| text_of(entry, "name") == name)
            .unwrap_or_else(|| panic!("{name} is listed"))
            .clone()
    };
    let blast = entry("my.blast");
    assert_eq!(text_of(&blast, "lock"), "alg", "{blast:?}");
    assert!(
        text_of(&blast, "locked").contains("Clear blast"),
        "{blast:?}"
    );
    assert_eq!(text_of(&blast, "skeleton_json"), "", "{blast:?}");
    let open = entry("my.kin");
    assert_eq!(open.get("locked"), None, "{open:?}");
    assert_eq!(open.get("lock"), None, "{open:?}");
    assert_ne!(text_of(&open, "skeleton_json"), "");
}
