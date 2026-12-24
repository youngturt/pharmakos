// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What M7's sensing will cost ([`pharmakos_bench::sensing`] says what each
//! figure is, and `docs/design/sensing.md` what each one sets).
//!
//! `the_sensing_figures` is a check run by hand, never a step and never an
//! alarm, in a release build on an idle machine:
//!
//! ```sh
//! cargo test --release --locked -p pharmakos-bench --test sensing -- --ignored --nocapture \
//!     --exact the_sensing_figures
//! ```

use pharmakos_bench::p3::{P3_SEEDS, detour_figures, detour_line, patch_figures, patch_line};
use pharmakos_bench::{sensing, workspace_root};

/// The gate's segment.
const SEGMENT_MS: i32 = 480_000;

/// How many clusters the patched walks are wrong in.
const PATCHES: [usize; 4] = [1, 2, 4, 8];

#[test]
#[ignore = "sizing figures for M7, run by hand (--release --ignored --exact)"]
fn the_sensing_figures() {
    let root = workspace_root();
    let os = std::env::consts::OS;
    println!();
    let report = sensing::measure(&root, P3_SEEDS[0], SEGMENT_MS).expect("the segment");
    for line in sensing::report_lines(&report, os) {
        println!("{line}");
    }
    for on_border in [false, true] {
        let figures = patch_figures(&root, P3_SEEDS[0], &PATCHES, on_border, 400);
        for figure in figures.expect("the patches") {
            println!("{}", patch_line(&figure));
        }
    }
    for reach in [0, 1, 2] {
        let figure = detour_figures(&root, P3_SEEDS[0], reach, 400).expect("the detours");
        println!("{}", detour_line(&figure));
    }
}

/// Every figure is of something: lines asked, ground told of, rows held, a
/// graph patched and put back as it was.
#[test]
fn a_short_sensing_run_measures_every_figure() {
    let root = workspace_root();
    let report = sensing::measure(&root, P3_SEEDS[0], 10_000).expect("the segment");
    assert_eq!(report.ticks, 200);
    for asked in [report.sightings.asked, report.guns.asked] {
        assert!(asked.lines > 0 && asked.columns > 0, "{asked:?}");
        assert!(asked.whole_columns >= asked.columns, "{asked:?}");
    }
    let minute = report.ground.first().expect("the last tick's ground");
    for swept in [minute.still, minute.units] {
        assert!(
            swept.sensors > 0 && swept.lines > swept.sensors,
            "{swept:?}"
        );
    }
    let news = report.news;
    assert!(news.clusters >= news.most_clusters && news.most_clusters > 0);
    assert!(news.wrong_at_end > 0, "a seat is wrong somewhere");
    let kept = report.kept;
    assert!(kept.finds > 0 && kept.finding.max_ns > 0 && kept.look.max_ns > 0);
    assert!(kept.most_waiting > 0 && kept.longest_wait <= kept.worst_wait);
    assert_eq!(
        kept.worst_wait, 216,
        "144 clusters, three seats, two a tick"
    );
    let held = report.holders;
    assert!(held.one_stake > 0 && held.seat_stakes >= held.one_stake);
    assert!(held.seat_units >= held.one_unit && held.seat_contacts >= held.one_stake);
    assert!(report.moved.columns > 0 && report.moved.clusters > 0);
    assert_eq!(sensing::report_lines(&report, "here").len(), 8);

    for on_border in [false, true] {
        let figures = patch_figures(&root, P3_SEEDS[0], &[1, 4], on_border, 2);
        assert_eq!(figures.expect("the patches").len(), 2);
    }
    let detour = detour_figures(&root, P3_SEEDS[0], 1, 2).expect("the detours");
    assert!(detour.columns <= 96 * 96 && detour.block.samples == 2);
}
