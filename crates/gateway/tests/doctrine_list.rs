// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The vocabulary's shipped doctrines (S4's plan, section 8.4, `doc2`):
//! `get_vocabulary` lists the library's doctrines in words, the same for
//! every seat, each file it left out counted by its reason, and its count
//! holds the fullest vocabulary well inside the answer's cap.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

mod support;

use std::path::{Path, PathBuf};

use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::host::Host;
use pharmakos_gateway::probation::Preset;
use pharmakos_gateway::surface::Surface;
use pharmakos_plan_core::library::{MAX_LISTED_DOCTRINES, MAX_LISTED_ROTES, MAX_ROTE_FILE_BYTES};
use pharmakos_proto::doctrine::{
    MAX_LABEL_CHARS, MAX_NOTE_CHARS, MAX_STEWARD_CARDS, MAX_TITLE_CHARS,
};
use pharmakos_proto::json::Json;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::world::WorldConfig;

use support::{
    FIRST_LULL_MS, SEED, array_of, call, library_folder, result, rules, seat_token, text_of,
};

/// A fresh scratch library for one test, holding only its doctrines.
fn scratch(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("doctrine-list-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("doctrines")).expect("a scratch library");
    folder
}

/// A two-seat match in its opening Lull over the shipped library `library`,
/// its human seat seat 0.
fn hosted(library: &Path) -> Surface {
    let seats = [SeatId::new(0), SeatId::new(1)];
    let mut surface = Surface::new(
        "m-doctrine-list",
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
        Some(library.to_path_buf()),
    )
    .expect("a match");
    surface.attach(host).expect("attached");
    surface
        .set_phase_remaining_ms(pharmakos_sim::math::quantity::Ms::new(FIRST_LULL_MS))
        .expect("a countdown");
    surface.open_lull().expect("the opening Lull");
    surface
}

/// Seat `seat`'s vocabulary.
fn vocabulary(surface: &mut Surface, seat: u8) -> Json {
    let token = seat_token(surface, seat);
    result(
        &call(surface, &token, "get_vocabulary", "{}"),
        "get_vocabulary",
    )
}

/// The refused files as (reason, count) pairs.
fn refused(words: &Json) -> Vec<(String, String)> {
    array_of(words, "doctrines_refused")
        .iter()
        .map(|entry| {
            (
                text_of(entry, "reason"),
                pharmakos_proto::json::write(entry.get("count").expect("a count"))
                    .trim_end()
                    .to_owned(),
            )
        })
        .collect()
}

/// A doctrine file of one card, `id` its name.
fn small(id: &str) -> String {
    format!(
        "{{\"schema_version\": {{\"major\": 1}}, \"id\": \"{id}\", \"title\": \"{id}\", \
         \"cards\": [{{\"when\": {{\"always\": {{}}}}, \"play\": {{\"raise_spire\": {{}}}}}}]}}\n"
    )
}

/// The shipped library's doctrines are listed to every seat alike, each in
/// its words, and nothing is left out.
#[test]
fn the_shipped_doctrines_are_listed_in_words_to_every_seat() {
    let mut surface = hosted(&library_folder());
    let words = vocabulary(&mut surface, 0);
    let doctrines = array_of(&words, "doctrines");
    let easy = doctrines
        .iter()
        .find(|doctrine| text_of(doctrine, "id") == "easy")
        .expect("Easy is listed");
    assert_eq!(text_of(easy, "title"), "Easy");
    assert!(!text_of(easy, "note").is_empty());
    let cards: Vec<String> = array_of(easy, "cards")
        .iter()
        .map(|card| match card {
            Json::String(sentence) => sentence.clone(),
            other => panic!("a sentence, not {other:?}"),
        })
        .collect();
    assert_eq!(
        cards.len(),
        17,
        "eleven cards and the pool's six: {cards:#?}"
    );
    // M6's `tamp3` (decisions-log item 344): Easy clears doubt on its way.
    assert_eq!(
        cards.get(16).map(String::as_str),
        Some(
            "11, \"clear doubt\": scan each Stake of yours in doubt that the route passes, \
             which clears it, while a Stake of yours is in doubt."
        )
    );
    // M5's `study3` (decisions-log item 330): the House after Easy's own
    // fire hits its own, and the scans, each said in words.
    assert_eq!(
        cards.get(14).map(String::as_str),
        Some(
            "9, \"prove after own fire\": raise a Proving House on the judgement line at your quietest vouched Stake, the one enemies you see threaten least, while the times your own fire hit your own last Push are at least 1."
        )
    );
    assert_eq!(
        cards.get(15).map(String::as_str),
        Some(
            "10, \"countersign\": scan every Stake of yours where a bench stands: the commander's countersign."
        )
    );
    assert_eq!(
        cards.first().map(String::as_str),
        Some("1, \"the Spire\": queue the Resonance Spire at the core.")
    );
    // M7's `sense3-scouts`: Easy sends its scouts by a card of its own.
    assert_eq!(
        cards.get(1).map(String::as_str),
        Some(
            "2, \"send scouts\": place a Survey post beside the core, the one worth most for its time."
        )
    );
    assert_eq!(
        cards.get(6).map(String::as_str),
        Some(
            "3.4, \"cover vents\": place a Build beacon on a vent no beacon of yours covers, a Generator first."
        ),
        "a pool's card is named as the wizard's why names it"
    );
    assert!(refused(&words).is_empty(), "{:?}", refused(&words));
    let other = vocabulary(&mut surface, 1);
    assert_eq!(
        other.get("doctrines"),
        words.get("doctrines"),
        "the same for every seat"
    );
}

/// A file that is no doctrine, and every file past the count, are left out,
/// each counted by its reason; the files before the count are listed in
/// file-name order.
#[test]
fn a_file_left_out_is_counted_by_its_reason() {
    let library = scratch("left-out");
    let folder = library.join("doctrines");
    for index in 0..=MAX_LISTED_DOCTRINES {
        let id = format!("d{index:03}");
        std::fs::write(folder.join(format!("{id}.jsonc")), small(&id)).unwrap();
    }
    std::fs::write(folder.join("a_bad.jsonc"), "{ \"id\": ").unwrap();
    std::fs::write(folder.join("b_named.jsonc"), small("other")).unwrap();
    let mut surface = hosted(&library);
    let words = vocabulary(&mut surface, 0);
    let ids: Vec<String> = array_of(&words, "doctrines")
        .iter()
        .map(|doctrine| text_of(doctrine, "id"))
        .collect();
    assert_eq!(ids.len(), MAX_LISTED_DOCTRINES);
    assert_eq!(ids.first().map(String::as_str), Some("d000"));
    assert_eq!(
        refused(&words),
        [
            (String::from("over_the_count"), String::from("1")),
            (String::from("not_a_doctrine"), String::from("1")),
            (String::from("doctrine_named_otherwise"), String::from("1")),
        ]
    );
}

/// The fullest listing the count allows, every doctrine at its widest, beside
/// the rotes' fullest listing in the human seat's own library
/// (`tests/player_library.rs`), answers whole, within three quarters of the
/// answer's cap. A checked label, title or note holds no character the quoting
/// rule escapes, so the most bytes a character of one can send is a four-byte
/// character's four; the widest reading in words is a headroom of at least the
/// least `int32`.
#[test]
fn the_fullest_doctrine_listing_answers_whole() {
    let library = scratch("fullest");
    let folder = library.join("doctrines");
    let wide = |chars: usize| "\u{1f702}".repeat(chars);
    let label = wide(MAX_LABEL_CHARS);
    let when = "\"when\": {\"kw_headroom\": {\"kw\": {\"op\": \"GE\", \"value\": -2147483648}}}";
    let rote = |letter: &str| letter.repeat(pharmakos_proto::library::MAX_ID_BYTES);
    let sentry = format!(
        "{{\"label\": \"{label}\", {when}, \"play\": {{\"raise_sentry\": {{\"site\": {{\"kind\": \
         \"CORE\"}}, \"rotes\": [{{\"grade\": \"UNKEYED\", \"rote\": \"{}\"}}, {{\"grade\": \
         \"VOUCHED\", \"rote\": \"{}\"}}, {{\"grade\": \"COMMISSIONED\", \"rote\": \"{}\"}}]}}}}}}",
        rote("a"),
        rote("b"),
        rote("c")
    );
    let lone = format!(
        "{{\"label\": \"{label}\", {when}, \"play\": {{\"cover_vent\": {{\"choose\": \
         {{\"kind\": \"BEST_WORTH_FOR_TIME\"}}}}}}}}"
    );
    let mut cards = vec![sentry];
    cards.extend(vec![lone; MAX_STEWARD_CARDS - 1]);
    for index in 0..MAX_LISTED_DOCTRINES {
        let id = format!("w{index:03}");
        let text = format!(
            "{{\"schema_version\": {{\"major\": 1}}, \"id\": \"{id}\", \"title\": \"{}\", \
             \"note\": \"{}\", \"cards\": [{}]}}\n",
            wide(MAX_TITLE_CHARS),
            wide(MAX_NOTE_CHARS),
            cards.join(", ")
        );
        std::fs::write(folder.join(format!("{id}.jsonc")), text).unwrap();
    }
    // The rotes' fullest listing, as `tests/player_library.rs` writes it: a
    // label of backslashes, doubled at every escaping on the way out.
    let player = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("doctrine-list-fullest-player");
    let _ = std::fs::remove_dir_all(&player);
    std::fs::create_dir_all(player.join("rotes")).expect("a player's library");
    let rote_file = |id: &str, label: &str| {
        format!(
            "{{\"id\": \"{id}\", \"machine\": \"sentry\", \"cards\": [{{\"label\": \"{label}\", \
             \"when\": {{\"motion_in_arc\": {{}}}}, \"act\": {{\"fire\": {{}}}}}}]}}\n"
        )
    };
    for index in 0..MAX_LISTED_ROTES {
        let id = format!("w{index:03}");
        let room = MAX_ROTE_FILE_BYTES
            .checked_sub(rote_file(&id, "").len())
            .expect("an empty label fits");
        // Each backslash of the label is written escaped, two bytes in the file.
        let file = rote_file(&id, &"\\\\".repeat(room.checked_div(2).expect("two")));
        assert!(file.len() <= MAX_ROTE_FILE_BYTES);
        std::fs::write(player.join("rotes").join(format!("{id}.jsonc")), file).unwrap();
    }
    let mut surface = hosted(&library);
    surface.keep_player_library(player);
    let token = seat_token(&mut surface, 0);
    let answer = call(&mut surface, &token, "get_vocabulary", "{}");
    let words = result(&answer, "get_vocabulary");
    assert_eq!(
        array_of(&words, "doctrines").len(),
        MAX_LISTED_DOCTRINES,
        "{:?}",
        refused(&words)
    );
    assert_eq!(
        array_of(&words, "rotes").len(),
        MAX_LISTED_ROTES,
        "the human seat is told its own rotes"
    );
    let bytes = pharmakos_proto::json::write(&answer).len();
    let cap = pharmakos_proto::transport::MAX_ANSWER_BYTES;
    assert!(
        bytes.saturating_mul(4) <= cap.saturating_mul(3),
        "the fullest vocabulary is {bytes} bytes, past three quarters of {cap}"
    );
}
