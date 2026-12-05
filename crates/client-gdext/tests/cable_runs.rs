// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! **The client walks a cable's run as the sim does** (the watch pass's W5c, decisions-log item
//! 284). `view::run_columns` is the client's copy of `pharmakos_sim::cable::Run`, which the
//! client never links (`CLIENT_WALL`); the sim's own test emits the committed vectors
//! (`crates/sim/tests/vectors/cable_runs.txt`) and this test walks every pair of them, so a cut
//! the gateway names is always on the ribbon the client draws.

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

use pharmakos_client_gdext::view::run_columns;

/// One number of the vectors.
fn number(text: &str) -> i32 {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is no number: {error}"))
}

#[test]
fn every_committed_run_is_walked_as_the_sim_walks_it() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sim/tests/vectors/cable_runs.txt");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut walked = 0;
    for line in text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
    {
        let (ends, columns) = line.split_once(':').expect("a pair, then its run");
        let ends: Vec<i32> = ends.split_whitespace().map(number).collect();
        let [x0, y0, x1, y1] = ends[..] else {
            panic!("`{line}` names no two ends");
        };
        let expected: Vec<[i32; 2]> = columns
            .split_whitespace()
            .map(|column| {
                let (x, y) = column.split_once(',').expect("x,y");
                [number(x), number(y)]
            })
            .collect();
        let run = run_columns([x0, y0], [x1, y1]).expect("a run between two columns");
        assert_eq!(run, expected, "the run from ({x0}, {y0}) to ({x1}, {y1})");
        walked += 1;
    }
    assert!(walked >= 18, "the vectors hold {walked} runs");
}
