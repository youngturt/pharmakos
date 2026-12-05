// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! **The sim's cable runs, as committed vectors** (the watch pass's W5c, decisions-log item
//! 284). The client draws a cable as a ribbon over the columns of its run, which it walks itself
//! from the two Stakes' columns (`crates/client-gdext/src/view.rs`' `ViewModel::ground_line`),
//! since it never links the sim (`CLIENT_WALL`). Two implementations of one walk are held equal
//! by vectors the reference emits (CLAUDE.md, "Two implementations of one spec"): this test is
//! the reference's, and fails when `pharmakos_sim::cable::Run` walks any committed pair
//! otherwise; the client's test walks the same file.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that \
              configuration only recognises #[test] functions and #[cfg(test)] modules — \
              not an integration test's helper functions. A panic is this file's failure \
              report (clippy.toml's own wording)."
)]

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use pharmakos_sim::cable::Run;

/// The pairs the vectors cover: each octant, steep and shallow, both directions, a tie, a
/// straight run on each axis, one column, and a long slant.
const PAIRS: &[([i32; 2], [i32; 2])] = &[
    ([0, 0], [0, 0]),
    ([0, 0], [5, 0]),
    ([5, 0], [0, 0]),
    ([0, 0], [0, 5]),
    ([0, 5], [0, 0]),
    ([0, 0], [3, 3]),
    ([3, 3], [0, 0]),
    ([0, 0], [-3, 3]),
    ([0, 0], [3, -3]),
    ([0, 0], [-3, -3]),
    ([0, 0], [7, 2]),
    ([7, 2], [0, 0]),
    ([0, 0], [2, 7]),
    ([0, 0], [-7, 2]),
    ([0, 0], [2, -7]),
    ([10, 20], [31, 13]),
    ([100, 100], [87, 140]),
    ([188, 28], [205, 51]),
];

/// The committed vectors' file.
fn vectors() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/cable_runs.txt")
}

/// The vectors as the sim walks them: a header, then one line per pair, `x0 y0 x1 y1:` and the
/// run's columns as `x,y`, space-separated.
fn walked() -> String {
    // REUSE-IgnoreStart: the vectors file's own header, written into it, not this file's.
    let mut text = String::from(
        "# SPDX-FileCopyrightText: 2026 Pharmakos contributors\n\
         # SPDX-License-Identifier: GPL-3.0-or-later\n\
         # The sim's cable runs (pharmakos_sim::cable::Run), held equal to the client's walk:\n\
         # x0 y0 x1 y1: each column of the run from (x0, y0) to (x1, y1), as x,y.\n",
    );
    // REUSE-IgnoreEnd
    for ([x0, y0], [x1, y1]) in PAIRS {
        write!(text, "{x0} {y0} {x1} {y1}:").expect("a string takes it");
        for [x, y] in Run::new([*x0, *y0], [*x1, *y1]) {
            write!(text, " {x},{y}").expect("a string takes it");
        }
        text.push('\n');
    }
    text
}

#[test]
fn the_committed_cable_runs_are_the_sims_walk() {
    let walked = walked();
    let committed = fs::read_to_string(vectors()).unwrap_or_default();
    assert_eq!(
        committed.replace("\r\n", "\n"),
        walked,
        "the sim's cable runs differ from tests/vectors/cable_runs.txt; if the walk changed on \
         purpose, the file is the text above, and the client's walk changes with it"
    );
}

#[test]
fn every_step_of_a_run_touches_the_last_by_a_face() {
    for (from, to) in PAIRS {
        let run: Vec<[i32; 2]> = Run::new(*from, *to).collect();
        assert_eq!(run.first(), Some(from));
        assert_eq!(run.last(), Some(to));
        for (a, b) in run.iter().zip(run.iter().skip(1)) {
            let step = (a[0] - b[0]).abs() + (a[1] - b[1]).abs();
            assert_eq!(step, 1, "{a:?} to {b:?} in {from:?} to {to:?}");
        }
    }
}
