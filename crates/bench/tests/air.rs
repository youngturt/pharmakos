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

use pharmakos_bench::air::{
    self, Fought, Listened, MASTS, SHOTS, STAKES, UNITS, coverage_line, listened_line, whole_line,
};
use pharmakos_bench::p3::P3_SEEDS;
use pharmakos_bench::quick::committed_rules;
use pharmakos_bench::voices::{self, Cuts, Dishes, Lines, Load, Placed, cost_line};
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
    // One Stake against 120 Masts, on lines the same rule asks.
    assert!(
        covered.press_ns > 0 && (1..=120).contains(&covered.press_lines),
        "{covered:?}"
    );
    assert!(coverage_line(&covered).starts_with("P7 on"));

    let (gate, lines) = air::gate_load(&root, seed, 60_000).expect("the segment");
    sound(&gate);
    assert!(lines >= gate.counts.lines);
}

/// Every load of the voices' ceiling, uncut and with each of the plan's cuts.
fn voice_loads() -> Vec<Load> {
    let uncut = Cuts::default();
    let cuts = [
        uncut,
        Cuts {
            by_square: true,
            ..uncut
        },
        Cuts {
            by_square: true,
            one_ear: true,
            ..uncut
        },
        Cuts {
            by_square: true,
            one_ear: true,
            fewer_murmurs: true,
        },
    ];
    let mut loads = Vec::new();
    for dishes in [Dishes::None, Dishes::Masts, Dishes::Everyone] {
        for cuts in cuts {
            for (placed, lines) in [
                (Placed::Far(0), Lines::InFull),
                (Placed::Spread, Lines::OnTheGround),
            ] {
                loads.push(Load {
                    placed,
                    lines,
                    dishes,
                    cuts,
                });
            }
        }
        // The ground's own worst corner is found by asking all four.
        for corner in 0..4 {
            loads.push(Load {
                placed: Placed::Far(corner),
                lines: Lines::OnTheGround,
                dishes,
                cuts: uncut,
            });
        }
    }
    loads
}

/// What a tick of voices will cost: run by hand, as `the_air_figures` is, by its own
/// name.
#[test]
#[ignore = "sizing figures for M8, run by hand (--release --ignored --exact)"]
fn the_voice_figures() {
    let root = workspace_root();
    println!();
    println!(
        "sizing figures that certify nothing, on {}",
        std::env::consts::OS
    );
    for seed in P3_SEEDS {
        for cost in voices::costs(&root, seed, &voice_loads()).expect("the voices") {
            println!("{seed:#018x}, {}", cost_line(&cost));
        }
        let covered = air::coverage(&root, seed).expect("P7");
        println!("{}", coverage_line(&covered));
    }
}

/// The load is as heavy as its name says: every seat's call and murmur on every tick,
/// every listener there may be, each hearing every one, and a row made way for each.
#[test]
fn a_short_voice_run_measures_every_part() {
    let load = |placed, lines, dishes| Load {
        placed,
        lines,
        dishes,
        cuts: Cuts::default(),
    };
    let far = Placed::Far(0);
    let loads = [
        load(far, Lines::InFull, Dishes::None),
        load(far, Lines::InFull, Dishes::Masts),
        load(far, Lines::InFull, Dishes::Everyone),
        load(far, Lines::OnTheGround, Dishes::Masts),
        load(Placed::Spread, Lines::OnTheGround, Dishes::Masts),
        Load {
            cuts: Cuts {
                by_square: true,
                one_ear: true,
                fewer_murmurs: true,
            },
            ..load(Placed::Spread, Lines::OnTheGround, Dishes::Masts)
        },
    ];
    let costs = voices::costs(&workspace_root(), P3_SEEDS[0], &loads).expect("the voices");
    let [round, masts, everyone, ground, spread, cut] = costs.as_slice() else {
        panic!("one cost a load: {costs:?}");
    };
    // 354 sets and 120 Masts hear the calls, and the Stakes and Masts the murmurs.
    let pairs = (354 + 120 + 42 + 120) * 30;
    for cost in &costs {
        assert!(cost.in_the_table_ns() < cost.whole_ns(), "{cost:?}");
        assert!(cost.mean_ns <= cost.in_the_table_ns(), "{cost:?}");
        assert!(cost.guns_ns > 0 && cost_line(cost).contains("against 2000"));
    }
    for cost in [round, masts, everyone, ground, spread] {
        assert_eq!((cost.asked.pairs, cost.listeners), (pairs, 49), "{cost:?}");
        assert!(!cost.parts_ns.contains(&0), "{cost:?}");
    }
    for cost in [round, masts, everyone] {
        // Nobody is out of reach, and nobody shares a row with another.
        assert_eq!(cost.asked.rows, pairs, "{cost:?}");
        assert_eq!(cost.asked.made_way, pairs, "{cost:?}");
    }
    // A plain set 192 off along the diagonal is 270 columns away, and a Mast's dish
    // hears across the whole map, which is 766.
    assert!(round.asked.columns > 354 * 30 * 250, "{round:?}");
    assert!(masts.asked.columns > round.asked.columns, "{masts:?}");
    assert!(everyone.asked.columns > masts.asked.columns, "{everyone:?}");
    assert!(ground.asked.columns < masts.asked.columns, "{ground:?}");
    assert!(
        round.asked.cover_columns > 3 * 162 * 500,
        "every line of a place nobody hears: {round:?}"
    );
    // Cut, fewer are paired; and nothing that was heard goes unheard but the murmurs.
    assert!(cut.asked.pairs < spread.asked.pairs, "{cut:?}");
}
