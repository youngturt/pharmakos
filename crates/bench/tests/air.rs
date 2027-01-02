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
//! `the_scouts_figures` ([`pharmakos_bench::scouting`]) and `the_guards_figures`
//! ([`pharmakos_bench::guards`]) are run the same way.

use pharmakos_bench::air::{
    self, Fought, Listened, MASTS, SHOTS, STAKES, UNITS, coverage_line, listened_line, whole_line,
};
use pharmakos_bench::guards::{self, guarding_line};
use pharmakos_bench::p3::P3_SEEDS;
use pharmakos_bench::quick::committed_rules;
use pharmakos_bench::scouting::{self, Ground, scouting_line};
use pharmakos_bench::voices::{
    self, Burst, Crowd, Cuts, Dealt, Dishes, Field, Lines, Load, Placed, Played, Wall, Way, When,
    blockwise_line, cost_line, played_line,
};
use pharmakos_bench::workspace_root;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::voice::{LINE_WORK, LISTENER_WORK, PAIR_WORK, ROW_WORK, TICK_WORK};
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
                for voices in [false, true] {
                    let load = scouting::Load {
                        scouts,
                        sentries,
                        ground,
                        voices,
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
}

/// The most nodes the scouts' looking may pop on one decision tick beside one walk: a turn
/// begins no walk once it did its 500, and prices each whole.
const POPS_BESIDE_A_WALK: u64 = 500;

/// The most with that walk: none of these maps' takes 20,000.
const POPS_AT_THE_MOST: u64 = 20_000;

/// The most rows it may read of `load`, with its scouts at each of three Stakes: a seat
/// that keeps voices too has as many more to read as its room for them is long.
fn rows_at_the_most(load: scouting::Load) -> u64 {
    let of_guns = if load.scouts > 9 { 8_000 } else { 3_000 };
    if load.voices { 2 * of_guns } else { of_guns }
}

/// `run`, of `load`, is under all of them.
fn is_bounded(run: &scouting::Scouting, load: scouting::Load) {
    assert!(run.beside <= POPS_BESIDE_A_WALK, "{run:?}");
    assert!(run.pops <= POPS_AT_THE_MOST, "{run:?}");
    assert!(run.rows <= rows_at_the_most(load), "{run:?}");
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
            for voices in [false, true] {
                let load = scouting::Load {
                    scouts,
                    sentries: 28,
                    ground,
                    voices,
                };
                let run = scouting::decisions(&root, P3_SEEDS[0], load, (12, 1));
                is_bounded(&run.expect("the match"), load);
            }
        }
    }
}

#[test]
fn a_short_scouting_run_measures_scouts_that_look() {
    let root = workspace_root();
    for ground in [Ground::Explored, Ground::Moving, Ground::Spent] {
        let load = scouting::Load {
            scouts: 9,
            sentries: 28,
            ground,
            voices: false,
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

/// 27 Defend Stakes that look, with three guards each.
const SOME_GUARDS: guards::Load = guards::Load {
    stakes: 9,
    guards: 27,
    sentries: 28,
    ground: guards::Ground::Open,
};

/// As many Stakes, and as many guards, as a seat may have.
const MOST_GUARDS: guards::Load = guards::Load {
    stakes: 13,
    guards: 100,
    ..SOME_GUARDS
};

/// [`guards::Ground::Shut`], with `load`'s Stakes and guards.
fn shut(load: guards::Load) -> guards::Load {
    guards::Load {
        ground: guards::Ground::Shut,
        ..load
    }
}

/// What it costs that guards go to look: 27 Stakes with few guns known and with many, and
/// as many Stakes and guards as the limits allow; and each where every ask finds no way;
/// on each seed. Run by hand as `the_air_figures` is.
#[test]
#[ignore = "sizing figures for M8, run by hand (--release --ignored --exact)"]
fn the_guards_figures() {
    let root = workspace_root();
    println!();
    println!(
        "sizing figures that certify nothing, on {}",
        std::env::consts::OS
    );
    let few = guards::Load {
        sentries: 0,
        ..SOME_GUARDS
    };
    for seed in P3_SEEDS {
        for load in [
            few,
            SOME_GUARDS,
            MOST_GUARDS,
            shut(SOME_GUARDS),
            shut(MOST_GUARDS),
        ] {
            let of = guards::decisions(&root, seed, load, (100, 3)).expect("the match");
            println!("{seed:#018x}, {}", guarding_line(&of));
            is_of_guards_that_look(&of, load);
        }
    }
}

/// More search steps than any question takes on these grounds, the three seeds' own and
/// those cut into strips by walls. A walk is priced only where there is a way among the
/// clusters a guard may go to, and then whole.
const STEPS_AT_THE_MOST: u64 = 100_000;

/// `run`, of `load`, is as heavy as its name says, and its searches are bounded.
fn is_of_guards_that_look(run: &guards::Guarding, load: guards::Load) {
    assert_eq!(run.stakes, 3 * load.stakes, "{run:?}");
    // A seat's own drones may take a place or two of the hundred.
    let guards = 3 * load.guards;
    assert!(
        (guards - guards.div_euclid(20)..=guards).contains(&run.guards),
        "{run:?}"
    );
    assert!(run.asked > 0 && run.steps > 0, "{run:?}");
    // Each way is looked for near the Stake first, and only then priced. Twice is a
    // tripwire and no bound: with the far borders closed, the near search can open
    // clusters that the open one never comes to.
    assert!(run.steps <= 2 * run.most_steps, "{run:?}");
    assert!(run.most_steps <= STEPS_AT_THE_MOST, "{run:?}");
    if load.ground == guards::Ground::Shut {
        assert_eq!((run.out, run.sent, run.home), (0, 0, 0), "{run:?}");
        assert_eq!(run.refused, run.asked, "{run:?}");
    } else {
        assert!(run.out >= 27, "{run:?}");
        assert!(run.sent > 10 && run.home > 10, "{run:?}");
        assert!(run.lost <= run.guards.div_euclid(20), "{run:?}");
    }
}

/// Guards go out and come home in the match that is measured, and in the one with no way
/// every ask is refused.
#[test]
fn a_short_guarding_run_measures_guards_that_look() {
    let root = workspace_root();
    for load in [SOME_GUARDS, shut(MOST_GUARDS)] {
        let run = guards::decisions(&root, P3_SEEDS[0], load, (12, 1));
        let run = &run.expect("the match");
        is_of_guards_that_look(run, load);
        assert_eq!(run.decisions, 12, "{run:?}");
        assert!(run.whole_ns.iter().all(|ns| *ns > 0), "{run:?}");
        assert!(guarding_line(run).contains("Stakes, "));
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

const DISHES: [Dishes; 3] = [Dishes::None, Dishes::Masts, Dishes::Everyone];

/// The bound, everybody anywhere, and the bound with all of the plan's cuts, by each way
/// and with each set of dishes.
fn voice_loads() -> Vec<Load> {
    let mut loads = Vec::new();
    for dishes in DISHES {
        for way in [Way::OneByOne, Way::Together] {
            let load = |placed, lines, cuts| Load {
                placed,
                lines,
                dishes,
                cuts,
                way,
            };
            let cut = Cuts {
                by_square: true,
                one_ear: true,
                fewer_murmurs: true,
            };
            loads.extend([
                load(Placed::Far(0), Lines::InFull, Cuts::default()),
                load(Placed::Far(0), Lines::InFull, cut),
                load(Placed::Spread, Lines::OnTheGround, Cuts::default()),
            ]);
        }
    }
    loads
}

/// The bursts: heavy places for the speakers, by the ground and who is dished. Three have
/// a wall one column thick beside their lines. None is a worst case, and none need be
/// (`pharmakos_bench::voices`' `burst`).
fn heavy_bursts() -> Vec<Burst> {
    let wall = |from, to| {
        Field::Walled(Wall {
            ends: [from, to],
            high: 6,
        })
    };
    let across = wall((223, 0), (223, 272));
    let along = wall((88, 223), (383, 223));
    let west = wall((0, 256), (245, 256));
    let burst = |seed, field, at, dishes, dealt| Burst {
        seed,
        field,
        at,
        dishes,
        dealt,
        crowd: Crowd::Apart,
        when: When::Once,
    };
    let [first, third, second] = P3_SEEDS;
    let (ground, all, rank) = (Field::Generated, Dishes::Everyone, Dealt::ByRank);
    vec![
        burst(first, across, (219, 40), all, rank),
        burst(second, along, (330, 219), all, rank),
        burst(third, west, (25, 260), all, rank),
        burst(first, across, (219, 40), all, Dealt::MastsTogether),
        burst(first, across, (219, 40), all, Dealt::DearestTogether),
        burst(second, along, (330, 219), all, Dealt::DearestTogether),
        burst(third, west, (25, 260), all, Dealt::DearestTogether),
        burst(3, ground, (111, 21), all, rank),
        burst(4, ground, (63, 336), all, rank),
        burst(3, ground, (111, 21), all, Dealt::DearestTogether),
        burst(4, ground, (63, 336), all, Dealt::DearestTogether),
        burst(first, ground, (216, 72), Dishes::Masts, rank),
        burst(first, ground, (216, 72), Dishes::None, rank),
        burst(second, ground, (318, 201), all, rank),
        burst(first, Field::Level, (354, 27), all, rank),
    ]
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
        let field = Field::Generated;
        for cost in voices::costs(&root, seed, field, &voice_loads()).expect("the voices") {
            println!("{seed:#018x}, {}", cost_line(&cost));
        }
        println!(
            "{}",
            blockwise_line(&voices::blockwise(&root, seed).expect("the blocks"))
        );
        let covered = air::coverage(&root, seed).expect("P7");
        println!("{}", coverage_line(&covered));
    }
}

/// What a heavy burst costs its dearest tick, held to its budget, and how long the last to
/// be asked waits: run by hand, as `the_air_figures` is, by its own name.
#[test]
#[ignore = "sizing figures for M8, run by hand (--release --ignored --exact)"]
fn the_burst_figures() {
    let loads = heavy_bursts();
    println!();
    for load in &loads {
        for (crowd, when) in [
            (Crowd::Apart, When::Once),
            (Crowd::TheSame, When::Once),
            (Crowd::TheSame, When::AcrossTheBeat),
        ] {
            let load = Burst {
                crowd,
                when,
                ..*load
            };
            let played = voices::bursts(&workspace_root(), &[load], 9).expect("the burst");
            for of in &played {
                println!("{}", played_line(&load, of));
            }
        }
    }
}

/// On walled ground that asks more than a tick may spend, no seat passes its share by
/// more than one line and the rooms of one listener, and everybody is asked in the end:
/// after one burst, and after two that meet where the beat turns.
#[test]
fn a_burst_too_heavy_for_a_tick_waits_and_drains() {
    let loads = heavy_bursts();
    let load = loads.first().expect("a burst");
    let twice = Burst {
        crowd: Crowd::TheSame,
        when: When::AcrossTheBeat,
        ..*load
    };
    let played = voices::bursts(&workspace_root(), &[*load, twice], 1).expect("the bursts");
    let [once, across] = played.as_slice() else {
        panic!("two played: {played:?}");
    };
    for (of, bursts) in [(once, 1), (across, 2)] {
        holds_its_budget(of, bursts);
    }
    assert!(across.board > once.board, "{across:?}");
    assert!(played_line(load, once).contains("against 2000"));
}

fn holds_its_budget(of: &Played, bursts: usize) {
    assert!(!of.parts_ns.contains(&0), "{of:?}");
    assert!(of.most > TICK_WORK, "the budget is spent: {of:?}");
    // A room of 128 and a list of 482 are the largest.
    let rooms = 128 + 482;
    assert!(
        of.past <= of.line + LINE_WORK + PAIR_WORK + 6 * ROW_WORK + LISTENER_WORK + rooms,
        "{of:?}"
    );
    // 118 calls a seat of 474, and 104 murmurs a seat of the 162 that stay.
    let asked = bursts * 3 * (118 * 474 + 104 * 162);
    assert_eq!(of.asked, asked, "{of:?}");
    let [longest, stays] = of.longest;
    assert!(longest > 9 && stays <= longest && longest < 300, "{of:?}");
    let spoken = bursts * 118;
    assert!(of.quiet > spoken && of.quiet < spoken + 182, "{of:?}");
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
        way: Way::OneByOne,
    };
    let together = |load| Load {
        way: Way::Together,
        ..load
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
        together(load(far, Lines::InFull, Dishes::Masts)),
        together(load(far, Lines::OnTheGround, Dishes::Masts)),
        together(load(Placed::Spread, Lines::OnTheGround, Dishes::Masts)),
        together(load(
            Placed::Joint(200, 40),
            Lines::OnTheGround,
            Dishes::Masts,
        )),
    ];
    let costs = voices::costs(&workspace_root(), P3_SEEDS[0], Field::Generated, &loads)
        .expect("the voices");
    let [
        round,
        masts,
        everyone,
        ground,
        spread,
        cut,
        masts_too,
        ground_too,
        spread_too,
        joint,
    ] = costs.as_slice()
    else {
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
    // The other way hears the same, and over whole blocks reads far less, but where no
    // block may be stepped over.
    for (one, other) in [
        (masts, masts_too),
        (ground, ground_too),
        (spread, spread_too),
    ] {
        let told = |cost: &voices::Cost| (cost.asked.pairs, cost.asked.rows, cost.asked.made_way);
        assert_eq!(told(one), told(other), "{one:?} {other:?}");
    }
    assert!(masts_too.asked.columns > masts.asked.columns);
    assert!(
        ground_too.asked.columns * 2 < ground.asked.columns,
        "{ground_too:?}"
    );
    assert!(
        spread_too.asked.columns * 2 < spread.asked.columns,
        "{spread_too:?}"
    );
    // Placed to ask the most, they ask more than a corner has them ask.
    assert!(joint.asked.columns > ground_too.asked.columns, "{joint:?}");
    // What no line and no row costs is the least of it.
    assert!(joint.no_rows_ns <= joint.lines_given_ns, "{joint:?}");
    // Cut, fewer are paired; and nothing that was heard goes unheard but the murmurs.
    assert!(cut.asked.pairs < spread.asked.pairs, "{cut:?}");
}

/// The real passes, in matches as full as a match gets.
#[cfg(test)]
mod real {
    use std::time::Instant;

    use pharmakos_bench::p3::P3_SEEDS;
    use pharmakos_bench::workspace_root;
    use pharmakos_sim::holdfast::Press;
    use pharmakos_sim::knowledge::AssetId;
    use pharmakos_sim::math::quantity::Damage;
    use pharmakos_sim::rules::RulesTable;
    use pharmakos_sim::runner::{MatchSettings, Runner};
    use pharmakos_sim::say::{ForWhom, SayEntry, SayList, Says, What, When as SayWhen};
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitId, UnitKind};
    use pharmakos_sim::voice::PageLength;
    use pharmakos_sim::world::{DamageOrder, DamageTarget, PHASE_ORDER, World, WorldConfig};

    /// Three seats' crowds in the middle of the map, every Stake on the air and out of touch and
    /// every unit in the field with a page. Everybody is hit on one tick and has it to say, or
    /// is told to say nothing.
    struct RealCrowd {
        runner: Runner,
        units: Vec<(UnitId, SeatId, [i32; 2])>,
        guns: Vec<AssetId>,
    }

    /// Units a seat, which with those it starts with is a third of a match's 300.
    const REAL_UNITS: i32 = 96;
    /// Stakes a seat, which with its core is a third of 40.
    const REAL_STAKES: i32 = 12;
    /// Ticks played: the burst, and what waits after it.
    const REAL_TICKS: usize = 280;
    /// Ticks between one time the crowds are put back in their places and the next: each time
    /// every one of them plans its walk home anew, which costs far more than any voice.
    const HELD_FOR: usize = 20;
    /// What each phase of a tick took, in their order.
    type Phases = [u128; PHASE_ORDER.len()];

    fn real_match() -> Runner {
        let root = workspace_root();
        let rules = RulesTable::load(&root.join("rules/rules.v1.json")).expect("the rules");
        let mut message = rules.message().clone();
        let power = message.power.as_mut().expect("a power block");
        power.core_surplus_kw = 2_000;
        power.map_ceiling_kw = 20_000;
        let world = World::new(&WorldConfig {
            match_seed: P3_SEEDS[0],
            seats: 3,
            rules: RulesTable::from_message(&message).expect("a table"),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![480_000],
                round_limit: 1,
                first_round: None,
            },
        })
        .expect("a world");
        Runner::new(world).expect("a match")
    }

    /// `apart` is how far from one another the units stand: near, they hear each other clearly,
    /// and take each other's beats for used; far, they all speak.
    fn real_crowd(says: bool, apart: i32) -> RealCrowd {
        let mut runner = real_match();
        assert!(runner.begin_push().expect("the Push begins"));
        let world = runner.world_mut();
        let mut list = SayList::SILENT;
        if says {
            for what in What::ALL {
                let entry = SayEntry {
                    what,
                    for_whom: ForWhom::Murmur,
                    when: SayWhen::AtOnce,
                };
                list.add(entry).expect("one of each");
            }
        }
        let (mut units, mut guns) = (Vec::new(), Vec::new());
        for raw in 0..3_u8 {
            let seat = SeatId::new(raw);
            let core = world.beacons().row_of_ordinal(seat, 0).expect("a core");
            let core = BeaconId::new(*world.beacons().ids().get(core).expect("its row"));
            guns.push(AssetId::of_beacon(core).expect("an id"));
            let mut posts = Vec::new();
            for n in 0..REAL_STAKES {
                let at = world.standing_point([120 + 12 * n, 130 + 50 * i32::from(raw), 0]);
                let post = world
                    .place_beacon_directly(seat, at, MandateKind::Survey, PRIORITY_NORMAL)
                    .expect("a Stake");
                for press in [Press::Vouch, Press::Commission] {
                    assert!(world.press_directly(post, press));
                }
                world
                    .put_on_the_air(post, PageLength::SixtyFour)
                    .expect("keyed");
                let lists = Says {
                    stake: list,
                    units: list,
                };
                world.set_say_directly(post, lists).expect("its lists");
                posts.push((post, at));
            }
            for n in 0..REAL_UNITS {
                let (post, at) = *posts
                    .get(usize::try_from(n.rem_euclid(REAL_STAKES)).expect("a row"))
                    .expect("a Stake");
                let unit = world.field_unit(seat, post, UnitKind::Raider, at);
                let place = [
                    192 + apart * (n.rem_euclid(12) - 6) + i32::from(raw),
                    192 + apart * (n.div_euclid(12) - 4) + i32::from(raw),
                ];
                units.push((unit.expect("a unit"), seat, place));
            }
        }
        // Each takes its page at its Stake.
        for _ in 0..12 {
            runner.step().expect("a tick").expect("the Push runs");
            runner.clear_events();
        }
        RealCrowd {
            runner,
            units,
            guns,
        }
    }

    impl RealCrowd {
        /// Raiders, since scouts held in the field choose a cell to scan on every decision, which
        /// costs more than all of this and is timed by itself (`the_scouts_figures`).
        ///
        /// Each tick's time, the burst being made on its first, and the calls made.
        fn played(&mut self) -> (Vec<Phases>, usize) {
            let mut times = Vec::new();
            for tick in 0..REAL_TICKS + 20 {
                let world = self.runner.world_mut();
                for (unit, seat, [x, y]) in &self.units {
                    if tick % HELD_FOR == 0 {
                        let at = world.standing_point([*x, *y, 0]);
                        world.place_unit_directly(*unit, at);
                    }
                    if tick == 20 {
                        let by = (seat.raw() + 1).rem_euclid(3);
                        let order = DamageOrder {
                            target: DamageTarget::Unit(*unit),
                            amount: Damage::new(1).expect("a positive amount"),
                            by: SeatId::new(by),
                            source: self.guns.get(usize::from(by)).copied(),
                        };
                        world.request_damage(order).expect("filed");
                    }
                }
                let mut took: Phases = [0; PHASE_ORDER.len()];
                let mut slots = took.iter_mut();
                let mut open = self
                    .runner
                    .phased_tick()
                    .expect("a tick")
                    .expect("the Push runs");
                loop {
                    let begun = Instant::now();
                    let ran = open.run_next_phase().expect("a phase");
                    if ran.is_none() {
                        break;
                    }
                    *slots.next().expect("a phase of the order") = begun.elapsed().as_nanos();
                }
                let begun = Instant::now();
                open.finish().expect("the tick ends");
                *slots.next().expect("the hash") = begun.elapsed().as_nanos();
                self.runner.clear_events();
                if tick >= 20 {
                    times.push(took);
                }
            }
            let calls = (0..3).map(|seat| {
                let counts = self.runner.world().voices().counts_of(seat).iter();
                counts
                    .map(|row| usize::try_from(row.calls).expect("a count"))
                    .sum::<usize>()
            });
            (times, calls.sum())
        }
    }

    /// What the real passes cost at a match's limits: a tick with voices less the same tick of
    /// the same match told to say nothing, the hash in both, each tick the fastest of its
    /// runs, and beside it the silent match less itself. Run by hand, as `the_air_figures` is, by its own name.
    #[test]
    #[ignore = "sizing figures for M8, run by hand (--release --ignored --exact)"]
    fn the_real_voice_figures() {
        for apart in [3, 9, 26] {
            let begun = [false, false, true].map(|says| {
                let begun = real_crowd(says, apart);
                let save = begun.runner.capture().expect("a save");
                (begun, save)
            });
            let mut held = [(); 3].map(|()| vec![[u128::MAX; PHASE_ORDER.len()]; REAL_TICKS]);
            let mut calls = [0; 3];
            // The three matches take turns, so that what the machine does besides falls on
            // all of them alike.
            for _ in 0..9 {
                for ((begun, save), (best, calls)) in
                    begun.iter().zip(held.iter_mut().zip(&mut calls))
                {
                    let mut runner = real_match();
                    runner.restore(save).expect("it loads");
                    let mut crowd = RealCrowd {
                        runner,
                        units: begun.units.clone(),
                        guns: begun.guns.clone(),
                    };
                    let (times, made) = crowd.played();
                    *calls = made;
                    for (held, time) in best.iter_mut().zip(times) {
                        for (held, time) in held.iter_mut().zip(time) {
                            *held = time.min(*held);
                        }
                    }
                }
            }
            let ([silent, again, said], [none, none_again, calls]) = (held, calls);
            assert_eq!((none, none_again), (0, 0));
            assert!(calls > 50, "{calls} calls");
            // The silent match against itself: what the clock alone makes of no difference.
            let clock = silent.iter().zip(&again).map(|(one, other)| {
                let one: u128 = one.iter().sum();
                other.iter().sum::<u128>().saturating_sub(one)
            });
            let clock = clock.max().expect("a tick").div_euclid(1_000);
            println!("{apart} apart, silent against silent: {clock} us at the dearest tick");
            let more: Vec<u128> = said
                .iter()
                .zip(&silent)
                .map(|(with, without)| {
                    let with: u128 = with.iter().sum();
                    with.saturating_sub(without.iter().sum())
                })
                .collect();
            let ticks = u128::try_from(more.len()).expect("a count");
            println!(
                "{apart} apart, {calls} calls: {} us more in the mean",
                more.iter()
                    .sum::<u128>()
                    .div_euclid(ticks)
                    .div_euclid(1_000)
            );
            let mut dearest: Vec<(u128, usize)> = more.iter().copied().zip(0..).collect();
            dearest.sort_unstable_by(|a, b| b.cmp(a));
            for (ns, tick) in dearest.into_iter().take(5) {
                let (with, without) = (said.get(tick), silent.get(tick));
                let (with, without) = (with.expect("a tick"), without.expect("a tick"));
                let phases: Vec<String> = PHASE_ORDER
                    .iter()
                    .zip(with.iter().zip(without))
                    .filter(|(_, (with, without))| with.abs_diff(**without) > 50_000)
                    .map(|(phase, (with, without))| {
                        let [with, without] = [with, without].map(|ns| ns.div_euclid(1_000));
                        format!("{phase:?} {with} for {without}")
                    })
                    .collect();
                println!(
                    "  tick {tick}: {} us more ({})",
                    ns.div_euclid(1_000),
                    phases.join(", ")
                );
            }
        }
    }
}
