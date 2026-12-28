// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! **The feed kinds the client names are the sim's** (the watch pass's W2 and W3,
//! decisions-log items 281 and 282). The director's `RULES.events` names the feed kinds worth a
//! look, the ear's `EVENT_SOUNDS` the kinds heard, and `pulse::PULSED` the one the vista draws a
//! pulse on, by their spelling, the places the client branches on a feed kind's name; a misspelt
//! or retired name would never match and would leave a kind unwatched or unheard without a word.
//! The sim's event vocabulary is additive only and a shipped name never changes (AGENTS.md
//! section 5), so every name the rules list must be one of `EventKind`'s, read here from the
//! sim's source as text, as `tests/report_cap.rs` reads the verifier's: the client never links
//! the sim (`CLIENT_WALL`).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that \
              configuration only recognises #[test] functions and #[cfg(test)] modules — \
              not an integration test's helper functions. A panic is this file's failure \
              report (clippy.toml's own wording)."
)]

use std::fs;
use std::path::PathBuf;

use pharmakos_client_gdext::director::RULES;
use pharmakos_client_gdext::pulse::PULSED;
use pharmakos_client_gdext::sound::EVENT_SOUNDS;

/// The sim's event names, as `EventKind::name` spells them: every `=> "name",` line of
/// `crates/sim/src/events.rs`.
fn sim_event_names() -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sim/src/events.rs");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines()
        .filter_map(|line| {
            let (_, after) = line.split_once("=> \"")?;
            let (name, rest) = after.split_once('"')?;
            (rest.trim() == ",").then(|| name.to_owned())
        })
        .collect()
}

#[test]
fn every_kind_the_director_watches_is_a_sim_event_kind() {
    let names = sim_event_names();
    assert!(
        names.iter().any(|name| name == "killing_shot") && names.len() > 40,
        "the scan found the sim's event names: {names:?}"
    );
    let unknown: Vec<&str> = RULES
        .events
        .iter()
        .chain(RULES.news)
        .map(|(kind, _)| *kind)
        .filter(|kind| !names.iter().any(|name| name == kind))
        .collect();
    assert!(
        unknown.is_empty(),
        "the director watches feed kinds the sim does not have: {unknown:?}"
    );
}

#[test]
fn every_kind_the_ear_hears_is_a_sim_event_kind_listed_once() {
    let names = sim_event_names();
    let unknown: Vec<&str> = EVENT_SOUNDS
        .iter()
        .map(|(kind, _)| *kind)
        .filter(|kind| !names.iter().any(|name| name == kind))
        .collect();
    assert!(
        unknown.is_empty(),
        "the ear hears feed kinds the sim does not have: {unknown:?}"
    );
    let mut kinds: Vec<&str> = EVENT_SOUNDS.iter().map(|(kind, _)| *kind).collect();
    let listed = kinds.len();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds.len(), listed, "a kind is heard twice");
}

#[test]
fn a_pulse_is_drawn_on_a_sim_event_kind() {
    assert!(sim_event_names().iter().any(|name| name == PULSED));
}

#[test]
fn the_director_lists_each_kind_once() {
    let mut kinds: Vec<&str> = RULES
        .events
        .iter()
        .chain(RULES.news)
        .map(|(kind, _)| *kind)
        .collect();
    let listed = kinds.len();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds.len(), listed, "a kind is listed twice");
}

/// Every kind the gateway writes a caption for (`crates/gateway/src/caption.rs`'s
/// `Caption::of`, its `EventKind::...` arms) has a rank among the director's priorities, by
/// which the narrator picks the caption on screen (the watch pass's W4): a caption of a kind
/// with no rank would never be shown.
#[test]
fn every_kind_the_gateway_captions_has_a_rank() {
    let read = |relative: &str| {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative);
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    };
    // `EventKind::UnitDestroyed => "unit_destroyed",` in the sim: variant to name.
    let sim = read("../sim/src/events.rs");
    let names: Vec<(String, String)> = sim
        .lines()
        .filter_map(|line| {
            let (variant, after) = line
                .trim()
                .strip_prefix("EventKind::")?
                .split_once(" => \"")?;
            let (name, rest) = after.split_once('"')?;
            (rest.trim() == ",").then(|| (variant.to_owned(), name.to_owned()))
        })
        .collect();
    let caption = read("../gateway/src/caption.rs");
    let body = caption
        .split_once("pub fn of(")
        .and_then(|(_, after)| after.split_once("\n    }\n"))
        .map(|(body, _)| body)
        .expect("`Caption::of` in caption.rs");
    let captioned: Vec<&str> = body
        .lines()
        .filter_map(|line| {
            let variant = line
                .trim()
                .strip_prefix("EventKind::")?
                .split_once(" =>")?
                .0;
            names
                .iter()
                .find(|(listed, _)| listed == variant)
                .map(|(_, name)| name.as_str())
        })
        .collect();
    assert!(
        captioned.contains(&"unit_destroyed") && captioned.len() >= 10,
        "the scan found the captioned kinds: {captioned:?}"
    );
    let unranked: Vec<&&str> = captioned
        .iter()
        .filter(|kind| pharmakos_client_gdext::director::rank_of(kind).is_none())
        .collect();
    assert!(
        unranked.is_empty(),
        "captioned kinds with no rank: {unranked:?}"
    );
}
