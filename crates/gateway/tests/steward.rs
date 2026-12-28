// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A seat's own Steward (M4's `stew0`): `get_steward` reads it to its own
//! seat alone, `patch_doctrine` changes it one JSON Patch at a time and keeps
//! only a doctrine the check takes under the same name, its undo gives the
//! doctrine back, `save_doctrine` writes a copy to the player's own library,
//! and the advisor drafts by the doctrine as the player left it.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

mod support;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pharmakos_gateway::advice::Advice;
use pharmakos_gateway::doctrine::SeatDoctrine;
use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::host::{Host, safe_playbook};
use pharmakos_gateway::probation::Preset;
use pharmakos_gateway::rpc::{self, Request};
use pharmakos_gateway::serve::{Advisor, BuiltInSeat, InProcessSeats, Operators};
use pharmakos_gateway::surface::Surface;
use pharmakos_gateway::token::Subject;
use pharmakos_proto::json::Json;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::world::WorldConfig;

use support::{
    FIRST_LULL_MS, SEED, admin_token, array_of, call, code, library_folder, quote, result, rules,
    seat_token, text_of,
};

/// A fresh folder for a player's library.
fn library(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("steward-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

/// A two-seat match in its opening Lull whose human seat is seat 0, keeping
/// the player's library at `player` when there is one.
fn hosted(player: Option<PathBuf>) -> Surface {
    let seats = [SeatId::new(0), SeatId::new(1)];
    let mut surface = Surface::new("m-steward", SEED, rules(), FogPolicy::fogged(), &seats)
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

/// The shipped doctrine `id`, for seat `seat`.
fn shipped(seat: u8, id: &str) -> SeatDoctrine {
    SeatDoctrine::from_library(&library_folder(), seat, id).expect("a shipped doctrine")
}

/// A match whose seat 0 is advised by its own Steward on First Watch.
fn stewarded(player: Option<PathBuf>) -> Surface {
    let mut surface = hosted(player);
    surface.seat_steward(shipped(0, "first.watch"));
    surface
}

fn get(surface: &mut Surface, seat: u8) -> Json {
    let token = seat_token(surface, seat);
    call(surface, &token, "get_steward", "{}")
}

/// A patch against `fingerprint`.
fn patch_against(surface: &mut Surface, seat: u8, json_patch: &str, fingerprint: &str) -> Json {
    let token = seat_token(surface, seat);
    call(
        surface,
        &token,
        "patch_doctrine",
        &format!(
            r#"{{"json_patch":{},"fingerprint":{}}}"#,
            quote(json_patch),
            quote(fingerprint)
        ),
    )
}

/// A patch against the Steward's fingerprint now, or a made-up one for a
/// seat that has none.
fn patch(surface: &mut Surface, seat: u8, json_patch: &str) -> Json {
    let read = get(surface, seat);
    let fingerprint = match read.get("result") {
        Some(_) => text_of(&steward(&read, "get_steward"), "fingerprint"),
        None => String::from("0000000000000000"),
    };
    patch_against(surface, seat, json_patch, &fingerprint)
}

/// A patch seat 0's Steward must keep: the Steward it leaves.
fn patched(surface: &mut Surface, seat: u8, json_patch: &str) -> Json {
    steward(&patch(surface, seat, json_patch), "patch_doctrine")
}

fn save(surface: &mut Surface, seat: u8, id: &str, title: &str) -> Json {
    let token = seat_token(surface, seat);
    call(
        surface,
        &token,
        "save_doctrine",
        &format!(
            r#"{{"doctrine_id":{},"title":{}}}"#,
            quote(id),
            quote(title)
        ),
    )
}

/// The Steward an answer carries.
fn steward(answer: &Json, method: &str) -> Json {
    result(answer, method)
        .get("steward")
        .cloned()
        .expect("a steward")
}

fn fingerprint(surface: &Surface) -> u64 {
    surface
        .steward_of(SeatId::new(0))
        .expect("seat 0's Steward")
        .fingerprint
}

fn flag(value: &Json, key: &str) -> bool {
    match value.get(key) {
        Some(Json::Bool(flag)) => *flag,
        other => panic!("`{key}` is a bool, and it is {other:?}"),
    }
}

fn number(value: &Json, key: &str) -> u64 {
    match value.get(key) {
        Some(Json::Number(text)) => text.parse().expect("a number"),
        other => panic!("`{key}` is a number, and it is {other:?}"),
    }
}

#[test]
fn a_steward_is_read_by_its_own_seat_alone() {
    let mut surface = stewarded(None);
    let read = steward(&get(&mut surface, 0), "get_steward");
    assert_eq!(text_of(&read, "doctrine_id"), "first.watch");
    assert_eq!(text_of(&read, "title"), "First Watch");
    let prose = array_of(&read, "prose");
    let cards = array_of(&read, "cards");
    assert_eq!(prose.len(), cards.len(), "one row a line");
    for (line, card) in cards.iter().enumerate() {
        assert_eq!(
            number(card, "line"),
            u64::try_from(line).expect("a line"),
            "{card:?}"
        );
        assert!(!flag(card, "off"), "First Watch switches nothing off");
        let off_chip = card.get("off_chip").expect("a switch");
        assert_eq!(
            text_of(off_chip, "pointer"),
            format!("{}/off", text_of(card, "pointer"))
        );
        let member = card.get("member").expect("a member");
        assert_eq!(text_of(member, "pointer"), text_of(card, "pointer"));
    }
    let places: Vec<String> = cards.iter().map(|card| text_of(card, "place")).collect();
    assert_eq!(
        places,
        [
            "1", "2", "3", "3.1", "3.2", "3.3", "3.4", "3.5", "4", "5", "6", "7"
        ],
        "every card in list order, a pool's members under it"
    );
    assert_eq!(
        text_of(&read, "doctrine_jsonc"),
        shipped(0, "first.watch").canonical,
        "the canonical text before any patch"
    );

    assert_eq!(code(&get(&mut surface, 1)), "NOT_FOUND", "seat 1 has none");
    assert_eq!(
        code(&patch(
            &mut surface,
            1,
            r#"[{"op":"add","path":"/cards/0/off","value":true}]"#
        )),
        "NOT_FOUND"
    );
}

#[test]
fn switching_a_card_off_is_kept_said_and_undone() {
    let mut surface = stewarded(None);
    let before = fingerprint(&surface);
    let text_before = text_of(
        &steward(&get(&mut surface, 0), "get_steward"),
        "doctrine_jsonc",
    );

    let answer = patch(
        &mut surface,
        0,
        r#"[{"op":"add","path":"/cards/0/off","value":true}]"#,
    );
    let changed = steward(&answer, "patch_doctrine");
    let inverse = text_of(&result(&answer, "patch_doctrine"), "inverse_json_patch");
    let cards = array_of(&changed, "cards");
    let first = cards
        .iter()
        .find(|card| text_of(card, "place") == "1")
        .expect("card 1");
    assert!(flag(first, "off"));
    let line = usize::try_from(number(first, "line")).expect("a line");
    let said = array_of(&changed, "prose")
        .get(line)
        .map(|sentence| match sentence {
            Json::String(text) => text.clone(),
            other => panic!("a sentence, and it is {other:?}"),
        })
        .expect("its sentence");
    assert!(said.contains("Switched off."), "{said}");
    assert_ne!(fingerprint(&surface), before, "the Steward plays otherwise");
    assert_eq!(
        steward(&get(&mut surface, 0), "get_steward"),
        changed,
        "read back as patched"
    );

    let undone = patch(&mut surface, 0, &inverse);
    assert_eq!(
        text_of(&steward(&undone, "patch_doctrine"), "doctrine_jsonc"),
        text_before
    );
    assert_eq!(fingerprint(&surface), before, "the undo gives it back");
}

#[test]
fn a_patch_the_check_refuses_changes_nothing() {
    let mut surface = stewarded(None);
    let before = result(&get(&mut surface, 0), "get_steward");
    let every_card_off = r#"[
        {"op":"add","path":"/cards/0/off","value":true},
        {"op":"add","path":"/cards/1/off","value":true},
        {"op":"add","path":"/cards/2/off","value":true},
        {"op":"add","path":"/cards/3/off","value":true},
        {"op":"add","path":"/cards/4/off","value":true},
        {"op":"add","path":"/cards/5/off","value":true},
        {"op":"add","path":"/cards/6/off","value":true}
    ]"#;
    for (why, refused) in [
        ("not a patch", "not a patch"),
        ("a path it lacks", r#"[{"op":"remove","path":"/cards/40"}]"#),
        (
            "renamed",
            r#"[{"op":"replace","path":"/id","value":"mine"}]"#,
        ),
        ("nothing plays", every_card_off),
        (
            "a chooser in a pool",
            r#"[{"op":"add","path":"/cards/2/pool/cards/1/play/cover_seam/choose","value":{"kind":"NEAREST"}}]"#,
        ),
        (
            "a play this build lacks",
            r#"[{"op":"replace","path":"/cards/0/play","value":{"fly":{}}}]"#,
        ),
    ] {
        assert_eq!(
            code(&patch(&mut surface, 0, refused)),
            "INVALID_ARGUMENT",
            "{why}"
        );
        assert_eq!(
            result(&get(&mut surface, 0), "get_steward"),
            before,
            "{why} changes nothing"
        );
    }
}

#[test]
fn a_chooser_chip_changes_what_a_lone_card_chooses() {
    let mut surface = stewarded(None);
    let added = steward(
        &patch(
            &mut surface,
            0,
            r#"[{"op":"add","path":"/cards/-","value":{"label":"seams","when":{"always":{}},"play":{"cover_seam":{"choose":{"kind":"NEAREST"}}}}}]"#,
        ),
        "patch_doctrine",
    );
    let eighth = array_of(&added, "cards")
        .into_iter()
        .find(|card| text_of(card, "place") == "8")
        .expect("card 8");
    let chips = array_of(&eighth, "chips");
    let [chip] = chips.as_slice() else {
        panic!("one chooser chip, and there are {chips:?}");
    };
    assert_eq!(
        text_of(chip, "pointer"),
        "/cards/7/play/cover_seam/choose/kind"
    );
    assert_eq!(text_of(chip, "value_json"), "\"NEAREST\"");
    let line = usize::try_from(number(&eighth, "line")).expect("a line");
    let sentence = match array_of(&added, "prose").get(line) {
        Some(Json::String(text)) => text.clone(),
        other => panic!("a sentence, and it is {other:?}"),
    };
    let (start, end) = (
        usize::try_from(number(chip, "start")).expect("a start"),
        usize::try_from(number(chip, "end")).expect("an end"),
    );
    let words: String = sentence.chars().skip(start).take(end - start).collect();
    assert!(!words.is_empty(), "the chip spans its words in {sentence}");

    let rechosen = steward(
        &patch(
            &mut surface,
            0,
            r#"[{"op":"replace","path":"/cards/7/play/cover_seam/choose/kind","value":"RICHEST"}]"#,
        ),
        "patch_doctrine",
    );
    let eighth = array_of(&rechosen, "cards")
        .into_iter()
        .find(|card| text_of(card, "place") == "8")
        .expect("card 8");
    assert_eq!(
        text_of(
            array_of(&eighth, "chips").first().expect("a chip"),
            "value_json"
        ),
        "\"RICHEST\""
    );
}

#[test]
fn a_steward_saved_by_the_human_seat_is_listed_as_its_own() {
    let folder = library("saved");
    let mut surface = stewarded(Some(folder.clone()));
    patched(
        &mut surface,
        0,
        r#"[{"op":"add","path":"/cards/0/off","value":true}]"#,
    );
    let saved = result(
        &save(&mut surface, 0, "my.watch", "My Watch"),
        "save_doctrine",
    );
    assert_eq!(text_of(&saved, "doctrine_id"), "my.watch");
    let summary = saved.get("doctrine").expect("its summary");
    assert_eq!(text_of(summary, "id"), "my.watch");
    assert_eq!(text_of(summary, "title"), "My Watch");
    assert!(flag(summary, "own"));
    let written = folder.join("doctrines").join("my.watch.jsonc");
    let read = pharmakos_plan_core::library::doctrine_file(&written).expect("a doctrine file");
    assert!(read.checked.is_off(pharmakos_proto::doctrine::Place {
        card: 1,
        member: None
    }));

    let token = seat_token(&mut surface, 0);
    let words = result(
        &call(&mut surface, &token, "get_vocabulary", "{}"),
        "get_vocabulary",
    );
    let own: Vec<String> = array_of(&words, "doctrines")
        .iter()
        .filter(|summary| matches!(summary.get("own"), Some(Json::Bool(true))))
        .map(|summary| text_of(summary, "id"))
        .collect();
    assert_eq!(own, ["my.watch"]);
    let token = seat_token(&mut surface, 1);
    let theirs = result(
        &call(&mut surface, &token, "get_vocabulary", "{}"),
        "get_vocabulary",
    );
    assert!(
        array_of(&theirs, "doctrines")
            .iter()
            .all(|summary| summary.get("own").is_none()),
        "another seat is never told the player's own doctrines"
    );
}

/// The Sensor Spire's card, which no shipped doctrine holds (M7's
/// `sense3-spire`), is a player's to add: the patch that adds it is taken and
/// said in words, a second is refused and changes nothing, and the doctrine
/// saved with it is listed and read back with the card.
#[test]
fn a_player_adds_the_sensor_spires_card_and_saves_it() {
    use pharmakos_proto::doctrine::{Entry, Play, SpireKind};
    let folder = library("sensor");
    let mut surface = stewarded(Some(folder.clone()));
    let add = r#"[{"op":"add","path":"/cards/-","value":
        {"label":"eyes","when":{"always":{}},"play":{"raise_sensor_spire":{}}}}]"#;
    let changed = patched(&mut surface, 0, add);
    let words = "\"eyes\": queue the Sensor Spire at the core.";
    let says = |cards: &[Json]| {
        cards
            .iter()
            .filter(|card| matches!(card, Json::String(said) if said.ends_with(words)))
            .count()
    };
    assert_eq!(says(&array_of(&changed, "prose")), 1, "{changed:?}");
    assert_eq!(code(&patch(&mut surface, 0, add)), "INVALID_ARGUMENT");
    assert_eq!(steward(&get(&mut surface, 0), "get_steward"), changed);

    let saved = result(
        &save(&mut surface, 0, "my.eyes", "My Eyes"),
        "save_doctrine",
    );
    let summary = saved.get("doctrine").expect("its summary");
    assert_eq!(says(&array_of(summary, "cards")), 1, "{summary:?}");
    let written = folder.join("doctrines").join("my.eyes.jsonc");
    let read = pharmakos_plan_core::library::doctrine_file(&written).expect("a doctrine file");
    assert!(read.checked.cards().iter().any(
        |entry| matches!(entry, Entry::Play(card) if card.play == Play::Spire(SpireKind::Sensor))
    ));
    let token = seat_token(&mut surface, 0);
    let listed = result(
        &call(&mut surface, &token, "get_vocabulary", "{}"),
        "get_vocabulary",
    );
    let holding: Vec<String> = array_of(&listed, "doctrines")
        .iter()
        .filter(|doctrine| says(&array_of(doctrine, "cards")) == 1)
        .map(|doctrine| text_of(doctrine, "id"))
        .collect();
    assert_eq!(holding, ["my.eyes"], "and no shipped doctrine holds it");
}

#[test]
fn every_save_refusal_is_typed_and_writes_nothing() {
    let folder = library("refusals");
    let mut surface = stewarded(Some(folder.clone()));
    assert_eq!(
        code(&save(&mut surface, 1, "theirs", "Theirs")),
        "FORBIDDEN_SCOPE"
    );
    for id in [
        "",
        "My.Watch",
        ".hidden",
        "ends.",
        "con",
        "a/b",
        &"x".repeat(49),
    ] {
        assert_eq!(
            code(&save(&mut surface, 0, id, "A Title")),
            "INVALID_ARGUMENT",
            "{id:?}"
        );
    }
    for shipped_name in ["easy", "first.watch", "raider"] {
        assert_eq!(
            code(&save(&mut surface, 0, shipped_name, "Mine")),
            "INVALID_ARGUMENT",
            "{shipped_name}"
        );
    }
    assert_eq!(
        code(&save(&mut surface, 0, "mine", "")),
        "INVALID_ARGUMENT",
        "no title"
    );
    assert!(!folder.join("doctrines").exists(), "nothing was written");

    let saved = result(&save(&mut surface, 0, "mine", "Mine"), "save_doctrine");
    assert_eq!(text_of(&saved, "doctrine_id"), "mine");
    assert_eq!(
        code(&save(&mut surface, 0, "mine", "Mine again")),
        "INVALID_ARGUMENT",
        "taken"
    );

    let mut elsewhere = stewarded(None);
    assert_eq!(
        code(&save(&mut elsewhere, 0, "mine", "Mine")),
        "INVALID_ARGUMENT",
        "no player's library"
    );
    let mut unadvised = hosted(Some(library("unadvised")));
    assert_eq!(
        code(&save(&mut unadvised, 0, "mine", "Mine")),
        "NOT_FOUND",
        "no Steward to save"
    );
}

/// An advisor that records each doctrine it is handed, and takes it or not.
struct Following {
    takes: bool,
    handed: Arc<Mutex<Vec<String>>>,
}

impl Advisor for Following {
    fn advise(&mut self, seat: u8, _call: &mut dyn FnMut(&Request) -> Json) -> Advice {
        let _ = seat;
        Advice {
            safe_playbook_jsonc: safe_playbook().expect("the fallback"),
            ..Advice::default()
        }
    }

    fn advise_by(&mut self, doctrine: &pharmakos_proto::doctrine::Checked) -> bool {
        self.handed
            .lock()
            .expect("the record")
            .push(doctrine.id().to_owned());
        self.takes
    }
}

struct Advising {
    takes: bool,
    handed: Arc<Mutex<Vec<String>>>,
}

impl Operators for Advising {
    fn built_in(&mut self, _seat: u8) -> Option<Box<dyn BuiltInSeat>> {
        None
    }

    fn advisor(&mut self, _seat: u8) -> Option<Box<dyn Advisor>> {
        None
    }

    fn advisor_playing(
        &mut self,
        _seat: u8,
        _doctrine: &pharmakos_proto::doctrine::Checked,
    ) -> Option<Box<dyn Advisor>> {
        Some(Box::new(Following {
            takes: self.takes,
            handed: Arc::clone(&self.handed),
        }))
    }
}

/// What seat 0's private store holds of its advice.
fn advice_of(surface: &Surface) -> Option<pharmakos_gateway::surface::Advised> {
    surface
        .seat_state(Subject::Seat(SeatId::new(0)), SeatId::new(0))
        .expect("its own")
        .advice()
        .cloned()
}

/// Seat 0 advised by its own Steward on First Watch, as the host seats it.
fn advised(takes: bool) -> (Surface, InProcessSeats, Arc<Mutex<Vec<String>>>) {
    let mut surface = hosted(None);
    let handed = Arc::new(Mutex::new(Vec::new()));
    let seats = InProcessSeats::open_playing(
        &mut surface,
        &[SeatId::new(0), SeatId::new(1)],
        Some(0),
        &mut Advising {
            takes,
            handed: Arc::clone(&handed),
        },
        &[shipped(0, "first.watch")],
    )
    .expect("seats");
    (surface, seats, handed)
}

#[test]
fn the_host_seats_the_steward_and_the_advisor_follows_the_players_edit() {
    let (mut surface, mut seats, handed) = advised(true);
    assert_eq!(
        text_of(
            &steward(&get(&mut surface, 0), "get_steward"),
            "doctrine_id"
        ),
        "first.watch",
        "the host seated the Steward the match opened with"
    );
    patched(
        &mut surface,
        0,
        r#"[{"op":"add","path":"/cards/0/off","value":true}]"#,
    );
    seats.plan(&mut surface);
    assert_eq!(
        *handed.lock().expect("the record"),
        ["first.watch"],
        "handed the edited doctrine once, before the Lull's advice"
    );
    assert!(advice_of(&surface).is_some(), "and it advised");
}

#[test]
fn an_advisor_that_cannot_follow_the_edit_files_no_advice_and_says_why() {
    let (mut surface, mut seats, handed) = advised(false);
    patched(
        &mut surface,
        0,
        r#"[{"op":"add","path":"/cards/0/off","value":true}]"#,
    );
    seats.plan(&mut surface);
    assert_eq!(*handed.lock().expect("the record"), ["first.watch"]);
    assert!(
        advice_of(&surface).is_none(),
        "no advice by a doctrine the player has left"
    );
    let log = surface.audit().render();
    assert!(log.contains("advise by doctrine"), "{log}");
}

#[test]
fn an_unedited_steward_is_never_handed_again() {
    let (mut surface, mut seats, handed) = advised(true);
    seats.plan(&mut surface);
    assert!(handed.lock().expect("the record").is_empty());
}

#[test]
fn a_player_doctrine_under_a_shipped_name_is_refused_and_counted() {
    let folder = library("shipped-name");
    std::fs::create_dir_all(folder.join("doctrines")).expect("a player's doctrine folder");
    let easy = std::fs::read_to_string(library_folder().join("doctrines").join("easy.jsonc"))
        .expect("Easy's doctrine");
    std::fs::write(folder.join("doctrines").join("easy.jsonc"), easy).expect("written");
    let mut surface = hosted(Some(folder));
    let token = seat_token(&mut surface, 0);
    let words = result(
        &call(&mut surface, &token, "get_vocabulary", "{}"),
        "get_vocabulary",
    );
    assert!(
        array_of(&words, "doctrines")
            .iter()
            .all(|summary| summary.get("own").is_none()),
        "a file under a shipped name never stands for the shipped doctrine"
    );
    let refused: Vec<(String, String)> = array_of(&words, "doctrines_refused")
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
    assert_eq!(
        refused,
        [(String::from("doctrine_id_taken"), String::from("1"))]
    );
}

/// A patch made against another version of the Steward than it holds now is
/// refused and changes nothing: a patch sent twice lands once, and an undo
/// never lands on a doctrine it was not made for.
#[test]
fn a_patch_against_a_stale_fingerprint_changes_nothing() {
    let mut surface = stewarded(None);
    let first = steward(&get(&mut surface, 0), "get_steward");
    let at_first = text_of(&first, "fingerprint");
    assert_eq!(
        at_first,
        pharmakos_sim::hex(fingerprint(&surface)),
        "the fingerprint the save and `match.json` write"
    );
    let add = r#"[{"op":"add","path":"/cards/-","value":{"label":"seams","when":{"always":{}},"play":{"cover_seam":{"choose":{"kind":"NEAREST"}}}}}]"#;
    let answer = patch_against(&mut surface, 0, add, &at_first);
    let once = steward(&answer, "patch_doctrine");
    let undo = text_of(&result(&answer, "patch_doctrine"), "inverse_json_patch");
    assert_ne!(text_of(&once, "fingerprint"), at_first);

    assert_eq!(
        code(&patch_against(&mut surface, 0, add, &at_first)),
        "STALE_SNAPSHOT",
        "sent again"
    );
    assert_eq!(steward(&get(&mut surface, 0), "get_steward"), once);

    let switched = patched(
        &mut surface,
        0,
        r#"[{"op":"add","path":"/cards/0/off","value":true}]"#,
    );
    assert_eq!(
        code(&patch_against(
            &mut surface,
            0,
            &undo,
            &text_of(&once, "fingerprint")
        )),
        "STALE_SNAPSHOT",
        "an undo made before the switch"
    );
    assert_eq!(steward(&get(&mut surface, 0), "get_steward"), switched);
    assert_eq!(
        code(&patch_against(&mut surface, 0, "[]", "")),
        "STALE_SNAPSHOT",
        "no fingerprint is no version"
    );
}

/// The three are `plan`-scoped: the planning door closes them outside a Lull,
/// as it closes every planning method, and a token with no `plan` scope is
/// refused them.
#[test]
fn the_stewards_methods_are_closed_in_a_push() {
    let folder = library("closed");
    let mut surface = stewarded(Some(folder.clone()));
    let fingerprint = text_of(
        &steward(&get(&mut surface, 0), "get_steward"),
        "fingerprint",
    );
    let token = seat_token(&mut surface, 0);
    let admin = admin_token(&mut surface);
    let _ = result(&call(&mut surface, &admin, "end_lull", "{}"), "end_lull");
    for (method, params) in [
        ("get_steward", String::from("{}")),
        (
            "patch_doctrine",
            format!(
                r#"{{"json_patch":{},"fingerprint":{}}}"#,
                quote(r#"[{"op":"add","path":"/cards/0/off","value":true}]"#),
                quote(&fingerprint)
            ),
        ),
        (
            "save_doctrine",
            String::from(r#"{"doctrine_id":"mine","title":"Mine"}"#),
        ),
    ] {
        let response = call(&mut surface, &token, method, &params);
        assert_eq!(code(&response), "PHASE_CLOSED", "{method}: {response:?}");
        let response = call(&mut surface, &admin, method, &params);
        assert_eq!(code(&response), "FORBIDDEN_SCOPE", "{method}: {response:?}");
    }
    assert_eq!(
        pharmakos_sim::hex(
            surface
                .steward_of(SeatId::new(0))
                .expect("seat 0's Steward")
                .fingerprint
        ),
        fingerprint,
        "nothing changed"
    );
    assert!(!folder.join("doctrines").exists(), "nothing was written");
}

/// **The client's fixture is the gateway's answer** (M4's `stew1`, decisions-log item 318):
/// `get_steward`'s answer for a seat advised by First Watch, with a lone card that chooses and a
/// card switched off, rendered as the wire sends it, is
/// the golden `tests/golden/gateway/get_steward/`, and `godot/fixtures/own_steward.json`, which
/// the client's tests and its check draw, is a byte-for-byte copy of it
/// (`crates/client-gdext/tests/godot_project.rs` holds the two identical).
#[test]
fn the_stewards_answer_is_the_clients_fixture() {
    let mut surface = stewarded(None);
    // A lone card with a chooser, and a card switched off, so the client draws each kind of
    // chip the gateway sends.
    patched(
        &mut surface,
        0,
        r#"[{"op":"add","path":"/cards/-","value":{"label":"seams","when":{"always":{}},"play":{"cover_seam":{"choose":{"kind":"NEAREST"}}}}}]"#,
    );
    patched(
        &mut surface,
        0,
        r#"[{"op":"add","path":"/cards/4/off","value":true}]"#,
    );
    let response = get(&mut surface, 0);
    let rendered = rpc::render(&response);
    assert!(!rendered.contains('\r') && rendered.ends_with('\n'));
    let case = "get_steward";
    let file = "response.json";
    let fresh = support::target_dir()
        .join("golden")
        .join("gateway")
        .join(case);
    std::fs::create_dir_all(&fresh).expect("the fresh output's folder");
    std::fs::write(fresh.join(format!("actual.{file}")), &rendered).expect("the fresh output");
    let committed = support::workspace_root()
        .join("tests")
        .join("golden")
        .join("gateway")
        .join(case)
        .join(format!("expected.{file}"));
    let Ok(expected) = std::fs::read_to_string(&committed) else {
        panic!(
            "no committed golden at {}. Run `cargo xtask golden --bless` once the fresh output \
             is right.",
            committed.display()
        );
    };
    assert_eq!(
        expected,
        rendered,
        "the golden at {} moved; the client's fixture godot/fixtures/own_steward.json is a \
         byte-for-byte copy of it, so the pull request that moves it copies it there too",
        committed.display()
    );
}
