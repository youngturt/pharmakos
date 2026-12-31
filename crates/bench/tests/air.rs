// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What M8's ears will cost ([`pharmakos_bench::air`] says what each figure
//! is).
//!
//! `the_air_figures` is a check run by hand, never a step and never an alarm,
//! in a release build on an idle machine:
//!
//! ```sh
//! cargo test --release --locked -p pharmakos-bench --test air -- --ignored --nocapture \
//!     --exact the_air_figures
//! ```
//!
//! `the_scouts_figures` ([`pharmakos_bench::scouting`]) is run the same way.

use pharmakos_bench::air::{
    self, Fought, Listened, MASTS, SHOTS, STAKES, UNITS, coverage_line, listened_line, whole_line,
};
use pharmakos_bench::p3::P3_SEEDS;
use pharmakos_bench::quick::committed_rules;
use pharmakos_bench::scouting::{self, Ground, Load, scouting_line};
use pharmakos_bench::workspace_root;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::world::{World, WorldConfig};

/// The gate's segment.
const SEGMENT_MS: i32 = 480_000;

#[test]
#[ignore = "sizing figures for M8, run by hand (--release --ignored --exact)"]
fn the_air_figures() {
    let root = workspace_root();
    println!();
    println!(
        "sizing figures that certify nothing, on {}",
        std::env::consts::OS
    );
    for seed in P3_SEEDS {
        for load in air::ceiling(&root, seed).expect("the ceiling") {
            println!("{seed:#018x}, {}", listened_line(&load));
        }
    }
    for seed in P3_SEEDS {
        for fought in [Fought::InTheField, Fought::AtStakes] {
            let whole = air::whole_ticks(&root, seed, fought).expect("the match");
            println!("{seed:#018x}, {}", whole_line(&whole));
        }
    }
    let shots = air::ungathered(&root, P3_SEEDS[0]).expect("the shots");
    println!("{}", listened_line(&shots));
    for seed in P3_SEEDS {
        println!(
            "{}",
            coverage_line(&air::coverage(&root, seed).expect("P7"))
        );
    }
    let (load, lines) = air::gate_load(&root, P3_SEEDS[0], SEGMENT_MS).expect("the segment");
    println!("{}; {lines} lines over the segment", listened_line(&load));
}

/// What it costs that scouts go to look: the gate's 27 with few guns known and with
/// many, and as many as the limits allow; each with all ground explored, with guns that
/// move and ground to scan, and with nothing left to go to, on each seed. Run by hand as
/// `the_air_figures` is.
#[test]
#[ignore = "sizing figures for M8, run by hand (--release --ignored --exact)"]
fn the_scouts_figures() {
    let root = workspace_root();
    println!();
    println!(
        "sizing figures that certify nothing, on {}",
        std::env::consts::OS
    );
    for seed in P3_SEEDS {
        for (scouts, sentries) in [(9, 0), (9, 28), (200, 0), (200, 28)] {
            for ground in [Ground::Explored, Ground::Moving, Ground::Spent] {
                let load = Load {
                    scouts,
                    sentries,
                    ground,
                };
                // Hundreds that all explore take most of a second a tick to time.
                let ticks = if scouts > 9 && ground == Ground::Moving {
                    60
                } else {
                    150
                };
                let of = scouting::decisions(&root, seed, load, (ticks, 3)).expect("the match");
                println!("{seed:#018x}, {}", scouting_line(&of));
                is_bounded(&of, load);
            }
        }
    }
}

/// The most nodes the scouts' looking may pop on one decision tick beside one walk: a turn
/// begins no walk once it did its 500, and prices each whole.
const POPS_BESIDE_A_WALK: u64 = 500;

/// The most with that walk: none of these maps' takes 20,000.
const POPS_AT_THE_MOST: u64 = 20_000;

/// The most rows it may read, with `scouts` at each of three Stakes.
fn rows_at_the_most(scouts: usize) -> u64 {
    if scouts > 9 { 8_000 } else { 3_000 }
}

/// `run`, of `load`, is under all of them.
fn is_bounded(run: &scouting::Scouting, load: Load) {
    assert!(run.beside <= POPS_BESIDE_A_WALK, "{run:?}");
    assert!(run.pops <= POPS_AT_THE_MOST, "{run:?}");
    assert!(run.rows <= rows_at_the_most(load.scouts), "{run:?}");
    assert_eq!(run.pops == 0, load.ground == Ground::Spent, "{run:?}");
}

/// The work of looking on one whole decision tick stays under what is stated, whatever
/// there is to do: the pops of one scout's turn however many scouts there are, and rows
/// by the scouts and by what a seat keeps, never by the one times the other.
#[test]
fn a_decision_ticks_looking_is_bounded_work() {
    let root = workspace_root();
    for scouts in [9, 200] {
        for ground in [Ground::Explored, Ground::Moving, Ground::Spent] {
            let load = Load {
                scouts,
                sentries: 28,
                ground,
            };
            let run = &scouting::decisions(&root, P3_SEEDS[0], load, (12, 1)).expect("the match");
            is_bounded(run, load);
        }
    }
}

#[test]
fn a_short_scouting_run_measures_scouts_that_look() {
    let root = workspace_root();
    for ground in [Ground::Explored, Ground::Moving, Ground::Spent] {
        let load = Load {
            scouts: 9,
            sentries: 28,
            ground,
        };
        let run = &scouting::decisions(&root, P3_SEEDS[0], load, (12, 2)).expect("the match");
        assert_eq!((run.scouts, run.decisions), (27, 12), "{run:?}");
        assert!(run.guns >= 20 && run.dearest_ns >= run.tenth_ns, "{run:?}");
        assert!(run.mean_ns > 0 && run.dearest_ns >= run.mean_ns, "{run:?}");
        assert!(run.rows > 0 && run.programs_ns > 0, "{run:?}");
        assert!(run.all_pops >= run.pops, "{run:?}");
        assert!(ground == Ground::Spent || run.legs > 0, "{run:?}");
        assert!(scouting_line(run).starts_with("27 scouts"));
    }
}

/// Every figure is of something, and the ceiling is as heavy as its name says.
#[test]
fn a_short_air_run_measures_every_figure() {
    let root = workspace_root();
    let seed = P3_SEEDS[0];
    let sound = |load: &Listened| {
        let counts = load.counts;
        assert!(
            counts.lines > 0 && counts.columns > counts.lines,
            "{load:?}"
        );
        assert!(counts.rows > 0 && counts.tight <= counts.rows, "{load:?}");
        assert!(
            load.together_ns > 0 && !load.dearest_ns.contains(&0),
            "{load:?}"
        );
        assert!(listened_line(load).starts_with(&load.what));
    };
    let [ground, open] = air::ceiling(&root, seed).expect("the ceiling");
    for load in [&ground, &open] {
        sound(load);
        assert_eq!((load.ears, load.sounds), (STAKES + UNITS, 256));
        assert_eq!(load.counts.pairs, 354 * 256);
    }
    // A fifth of the map is in a gun's reach of every ear, and so asks a line.
    assert!(ground.counts.lines > 16_000, "{ground:?}");
    assert_eq!(ground.counts.lines, open.counts.lines);
    assert!(open.counts.columns > ground.counts.columns, "{open:?}");
    let shots = air::ungathered(&root, seed).expect("the shots");
    assert!(shots.counts.lines > 2 * ground.counts.lines, "{shots:?}");

    let field = air::whole_ticks(&root, seed, Fought::InTheField).expect("the match");
    assert!(field.units > 250 && field.squares > 80, "{field:?}");
    assert!(field.shots > 500 && field.made_way > 1_000, "{field:?}");
    let posts = air::whole_ticks(&root, seed, Fought::AtStakes).expect("the match");
    assert!(posts.units > 250 && posts.stakes == STAKES, "{posts:?}");
    assert!(posts.shots > 200 && posts.squares > 30, "{posts:?}");
    for whole in [field, posts] {
        assert!(whole.dearest_ns > 0 && whole.hash_ns > 0, "{whole:?}");
        assert!(whole_line(&whole).contains("made way"));
    }

    // The ceiling is an ordinary match's own.
    let limits = [2, 3].map(|seats| {
        let world = World::new(&WorldConfig {
            match_seed: seed,
            seats,
            rules: committed_rules(&root).expect("the rules"),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![SEGMENT_MS],
                round_limit: 1,
                first_round: None,
            },
        })
        .expect("a world");
        let units = usize::try_from(world.unit_limit()).expect("small");
        (units, world.shot_room())
    });
    assert_eq!(limits.into_iter().max(), Some((UNITS, SHOTS)));

    let covered = air::coverage(&root, seed).expect("P7");
    assert_eq!(covered.pairs, u64::try_from(MASTS * STAKES).expect("small"));
    assert!(
        covered.covered > 0 && covered.covered < covered.pairs,
        "{covered:?}"
    );
    assert!(
        covered.one_lines > 0 && covered.one_lines <= 42,
        "{covered:?}"
    );
    assert!(coverage_line(&covered).starts_with("P7 on"));

    let (gate, lines) = air::gate_load(&root, seed, 60_000).expect("the segment");
    sound(&gate);
    assert!(lines >= gate.counts.lines);
}
