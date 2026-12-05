// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! **The director camera's feed kinds are the sim's** (the watch pass's W2, decisions-log item
//! 281). `RULES.events` names the feed kinds worth a look by their spelling, the one place the
//! client branches on a feed kind's name; a misspelt or retired name would never match and
//! would leave a kind unwatched without a word. The sim's event vocabulary is additive only
//! and a shipped name never changes (AGENTS.md section 5), so every name the rules list must
//! be one of `EventKind`'s, read here from the sim's source as text, as `tests/report_cap.rs`
//! reads the verifier's: the client never links the sim (`CLIENT_WALL`).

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
        .map(|(kind, _)| *kind)
        .filter(|kind| !names.iter().any(|name| name == kind))
        .collect();
    assert!(
        unknown.is_empty(),
        "the director watches feed kinds the sim does not have: {unknown:?}"
    );
}

#[test]
fn the_director_lists_each_kind_once() {
    let mut kinds: Vec<&str> = RULES.events.iter().map(|(kind, _)| *kind).collect();
    let listed = kinds.len();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds.len(), listed, "a kind is listed twice");
}
