// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Research (M5's `study0`; `docs/design/study.md`, sections 3.2, 3.3 and
//! 3.9; decisions-log item 324): a finished Proving House opens a bench at
//! its Stake, an online Stake's bench gathers proof each tick, the
//! commander's scan countersigns it, the Ledger enters the proof and grants
//! the steps it meets at the settlement, a bench whose last House falls is
//! lost, and a save restores all of it to the same chain.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp::v1::Licence;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::holdfast::{FirstRound, Press};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::rote::{Act, Card, Reading};
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::study::{Line, StakeBook, StakeRow, StakeStanding, StakeStudy, StudyDrop};
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::world::{DamageOrder, DamageTarget};
use pharmakos_sim::{RulesTable, World, WorldConfig};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0005;
const SEAT: SeatId = SeatId::new(0);
const ENEMY: SeatId = SeatId::new(1);
/// A segment of 60 s, at 50 ms a tick.
const SEGMENT_TICKS: u64 = 1_200;

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

/// The committed table with the judgement line's steps cheap enough for one
/// segment to pay them all.
fn cheap_judgement() -> RulesTable {
    let mut message = rules().message().clone();
    message
        .study
        .as_mut()
        .expect("the study block")
        .judgement_thresholds = vec![100, 200, 300, 400];
    RulesTable::from_message(&message).unwrap_or_else(|error| panic!("the edited table: {error}"))
}

fn world_with(rules: RulesTable, first_round: FirstRound) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules,
        match_settings: MatchSettings {
            segment_lengths_ms: vec![60_000],
            round_limit: 3,
            first_round: Some(first_round),
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn core(world: &World, of: SeatId) -> BeaconId {
    let row = world
        .beacons()
        .row_of_ordinal(of, 0)
        .unwrap_or_else(|| panic!("seat {} has a core", of.raw()));
    BeaconId::new(u32::try_from(row).expect("a beacon row"))
}

fn beside(world: &World, beacon: BeaconId, dx: i32) -> [Fx; 3] {
    let row = world.beacons().row_of(beacon).expect("a beacon");
    let at = world.beacons().positions()[row.index()];
    world.standing_point([at[0].floor_voxels() + dx, at[1].floor_voxels(), 0])
}

/// Under Warm start, so the founding Stake is vouched by hand: a judgement
/// House beside seat 0's core.
fn housed(rules: RulesTable) -> (World, BeaconId, StructureId) {
    let mut world = world_with(rules, FirstRound::WarmStart);
    let home = core(&world, SEAT);
    let at = beside(&world, home, 5);
    let house = world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    (world, home, house)
}

fn pushing(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    runner
}

fn play(runner: &mut Runner, ticks: u64, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        let report = runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"));
        assert!(report.is_some(), "still in the Push");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
}

/// Play to the segment's end, through the settlement.
fn to_the_recap(runner: &mut Runner, feed: &mut Vec<Event>) {
    for _ in 0..=SEGMENT_TICKS {
        let report = runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"));
        feed.extend_from_slice(runner.events());
        runner.clear_events();
        if report.is_none() {
            return;
        }
    }
    panic!("the segment never ended");
}

fn of_kind(events: &[Event], kind: EventKind) -> Vec<Event> {
    events
        .iter()
        .filter(|event| event.kind == kind)
        .copied()
        .collect()
}

fn bench(world: &World, home: BeaconId) -> (u64, u64) {
    world
        .study()
        .bench(SEAT.raw(), home.raw(), Line::Judgement)
        .map_or((0, 0), |bench| (bench.kept, bench.loose))
}

#[test]
fn a_house_at_a_lit_vouched_stake_gathers_loose_proof_each_tick() {
    let (world, home, _) = housed(rules());
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    // Alone on its network, so unwitnessed: the log's first pace, loose.
    assert_eq!(bench(runner.world(), home), (0, 20));
    let stake = runner
        .world()
        .study()
        .stake(SEAT.raw(), home.raw())
        .expect("the Stake keeps a run");
    assert_eq!(stake.run, 20);
}

#[test]
fn no_house_means_no_study_and_no_study_block() {
    let world = world_with(rules(), FirstRound::WarmStart);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert!(runner.world().study().is_empty());
}

#[test]
fn a_stake_no_hand_has_vouched_gathers_nothing() {
    let mut world = world_with(rules(), FirstRound::ColdStart);
    let home = core(&world, SEAT);
    let at = beside(&world, home, 5);
    world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert_eq!(bench(runner.world(), home), (0, 0), "an offline Stake");
}

#[test]
fn a_scan_countersigns_once_a_push() {
    let (world, home, _) = housed(rules());
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    runner.world_mut().scan_directly(home);
    play(&mut runner, 1, &mut feed);
    // The tick's pace lands loose first, then the countersign sweeps it.
    let countersign = rules().study().countersign_proof();
    assert_eq!(bench(runner.world(), home), (11 + countersign, 0));
    let told = of_kind(&feed, EventKind::StakeCountersigned);
    assert_eq!(told.len(), 1);
    assert_eq!(u64::try_from(told[0].value).unwrap(), 11 + countersign);
    runner.world_mut().scan_directly(home);
    play(&mut runner, 1, &mut feed);
    assert_eq!(of_kind(&feed, EventKind::StakeCountersigned).len(), 1);
    assert_eq!(bench(runner.world(), home), (11 + countersign, 1));
}

#[test]
fn the_ledger_enters_the_proof_and_grants_every_step_it_meets() {
    let (world, home, _) = housed(cheap_judgement());
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    to_the_recap(&mut runner, &mut feed);
    assert_eq!(of_kind(&feed, EventKind::BookClean).len(), 1);
    let entered = of_kind(&feed, EventKind::ProofEntered);
    assert_eq!(entered.len(), 1);
    assert_eq!(entered[0].value & 0xFF, i64::from(Line::Judgement.id()));
    assert_eq!((entered[0].value >> 8) & 0xFF, 4, "all four steps");
    let awarded: Vec<i64> = of_kind(&feed, EventKind::LicenceAwarded)
        .iter()
        .filter(|event| event.seat == Some(SEAT))
        .map(|event| event.value)
        .collect();
    for licence in [
        Licence::Arming,
        Licence::ClearLine,
        Licence::ClearBlast,
        Licence::TargetChoice,
    ] {
        let id = pharmakos_sim::licence::id_of(licence).expect("a licence's id");
        assert!(awarded.contains(&i64::from(id)), "{licence:?}");
    }
    let line = runner
        .world()
        .study()
        .line(SEAT.raw(), Line::Judgement)
        .expect("the line");
    assert!(line.is_complete());
    assert_eq!(bench(runner.world(), home), (0, 0), "the bench gave it up");
}

#[test]
fn a_bench_whose_last_house_falls_banks_its_kept_and_loses_its_loose() {
    let (world, home, house) = housed(rules());
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    runner.world_mut().scan_directly(home);
    play(&mut runner, 5, &mut feed);
    let (kept, loose) = bench(runner.world(), home);
    assert!(kept > 0 && loose > 0);
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Structure(house),
            amount: Damage::new(1_000_000).expect("an amount"),
            source: None,
            by: ENEMY,
        })
        .expect("the damage queue has room");
    play(&mut runner, 2, &mut feed);
    let lost = of_kind(&feed, EventKind::BenchLost);
    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].value & 0xFF, i64::from(Line::Judgement.id()));
    assert!(lost[0].value >> 8 >= i64::try_from(loose).unwrap());
    assert!(
        runner
            .world()
            .study()
            .bench(SEAT.raw(), home.raw(), Line::Judgement)
            .is_none()
    );
    let line = runner
        .world()
        .study()
        .line(SEAT.raw(), Line::Judgement)
        .expect("the line banks it");
    assert_eq!(line.banked, kept);
}

#[test]
fn a_world_saved_mid_study_restores_it_and_the_same_chain() {
    let (world, home, _) = housed(rules());
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 15, &mut feed);
    runner.world_mut().scan_directly(home);
    play(&mut runner, 3, &mut feed);
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut resumed = Runner::new(world_with(rules(), FirstRound::ColdStart))
        .unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&saved).expect("the save restores");
    assert_eq!(
        runner.world().study().benches(),
        resumed.world().study().benches()
    );
    assert_eq!(runner.world().state_hash(), resumed.world().state_hash());
    for tick in 0..40 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a, b, "tick {tick} after the restore");
        assert_eq!(runner.events(), resumed.events(), "tick {tick}");
        runner.clear_events();
        resumed.clear_events();
    }
}

// ---------------------------------------------------------------------------
// The review's tests (PR #370): every rule of `study.md` section 3.9 that the
// first tests left unstated, each failing if its rule were wrong.
// ---------------------------------------------------------------------------

/// The committed table, edited by `edit`.
fn rules_with(edit: impl FnOnce(&mut pharmakos_proto::gp::v1::RulesTable)) -> RulesTable {
    let mut message = rules().message().clone();
    edit(&mut message);
    RulesTable::from_message(&message).unwrap_or_else(|error| panic!("the edited table: {error}"))
}

/// Both lines cheap enough for one segment to pay every step.
fn every_step_cheap(message: &mut pharmakos_proto::gp::v1::RulesTable) {
    let study = message.study.as_mut().expect("the study block");
    study.judgement_thresholds = vec![100, 200, 300, 400];
    study.kin_thresholds = vec![100, 200];
}

/// Every study drop count is still zero: no room filled and no counter
/// overflowed in a legal world (`StudyDrop`'s promise).
fn assert_no_drops(world: &World) {
    for reason in StudyDrop::ALL {
        assert_eq!(world.study().dropped(reason), 0, "{reason:?}");
    }
}

/// A House on each line at seat 0's core, under Warm start.
fn housed_both(rules: RulesTable) -> (World, BeaconId) {
    let mut world = world_with(rules, FirstRound::WarmStart);
    let home = core(&world, SEAT);
    let a = beside(&world, home, 5);
    let b = beside(&world, home, -5);
    world
        .raise_house(SEAT, home, a, Line::Judgement)
        .expect("a judgement House");
    world
        .raise_house(SEAT, home, b, Line::Kin)
        .expect("a kin House");
    (world, home)
}

const STUDIED: [Licence; 6] = [
    Licence::Arming,
    Licence::ClearLine,
    Licence::ClearBlast,
    Licence::TargetChoice,
    Licence::KinTag,
    Licence::KinNetwork,
];

fn saved(runner: &Runner) -> Snapshot {
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    Snapshot::from_bytes(&bytes).expect("the save decodes")
}

/// The review's first finding: the licence table's room counted the Spire
/// alone, so a save holding the algs was refused on resume.
#[test]
fn a_save_after_the_ledger_grants_every_step_of_both_lines_restores() {
    let (mut world, _) = housed_both(rules_with(every_step_cheap));
    world.award_licence_directly(ENEMY, Licence::ResonanceSpire, 1);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    to_the_recap(&mut runner, &mut feed);
    for licence in STUDIED {
        assert!(
            runner.world().licences().holds(SEAT, licence),
            "{licence:?}"
        );
    }
    assert_eq!(runner.world().licences().rows().len(), 7);
    assert_no_drops(runner.world());

    let file = saved(&runner);
    let mut resumed = Runner::new(world_with(
        rules_with(every_step_cheap),
        FirstRound::ColdStart,
    ))
    .unwrap_or_else(|error| panic!("{error}"));
    resumed
        .restore(&file)
        .expect("a save holding every alg restores");
    assert_eq!(
        runner.world().licences().rows(),
        resumed.world().licences().rows()
    );
    assert_eq!(runner.world().study(), resumed.world().study());
    assert_eq!(runner.world().state_hash(), resumed.world().state_hash());
}

/// A save whose study rows disagree with the rest of it is refused, each by
/// what it breaks; the good file restores.
#[test]
fn a_save_whose_study_disagrees_with_itself_is_refused() {
    let (world, _) = housed_both(rules_with(every_step_cheap));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    to_the_recap(&mut runner, &mut feed);
    let good = saved(&runner);
    let fresh = || world_with(rules_with(every_step_cheap), FirstRound::ColdStart);
    good.restore_into(&mut fresh())
        .expect("the good file restores");

    let refused = |bad: Snapshot| match bad.restore_into(&mut fresh()) {
        Err(SnapshotError::OutOfRange(field)) => field,
        other => panic!("refused by its own check: {other:?}"),
    };

    // A line's step below the licences its seat holds.
    let mut bad = good.clone();
    bad.study_line[0].2 = 0;
    assert_eq!(refused(bad), "study_step", "a step behind the licences");

    // A licence of the line with no step to show for it.
    let mut bad = good.clone();
    bad.study_line.clear();
    assert_eq!(refused(bad), "study_step", "licences with no line");

    // A finished line that still holds proof.
    let mut bad = good.clone();
    bad.study_line[0].4 = 7;
    assert_eq!(refused(bad), "study_line", "proof on a finished line");

    // A run longer than the match.
    let mut bad = good.clone();
    bad.study_stake[0].2 = u64::from(bad.tick) + 1;
    assert_eq!(refused(bad), "study_run", "a run past the file's tick");

    // A shell in flight that the shell table does not hold.
    let mut bad = good.clone();
    bad.study_pending
        .push((bad.tick + 10, 1, bad.tick, 2, home_id(&good)));
    assert_eq!(refused(bad), "study_pending", "a shell nobody fired");

    // A shell in flight fired after the file's tick.
    let mut bad = good.clone();
    bad.study_pending
        .push((bad.tick + 10, 1, bad.tick + 1, 2, home_id(&good)));
    assert_eq!(refused(bad), "study_pending", "a shell from the future");

    // A Stake row at a live beacon of another seat.
    let mut bad = good.clone();
    bad.study_stake[0].0 = ENEMY.raw();
    bad.study_stake.sort_unstable_by_key(|row| (row.0, row.1));
    assert_eq!(refused(bad), "study_beacon", "another seat's beacon");
}

fn home_id(file: &Snapshot) -> u32 {
    file.study_stake[0].1
}

#[test]
fn the_log_steps_up_its_pace_as_the_run_grows() {
    let edit = |message: &mut pharmakos_proto::gp::v1::RulesTable| {
        let study = message.study.as_mut().expect("the study block");
        study.ramp_after_ms = vec![0, 500];
        study.ramp_pace = vec![1, 3];
    };
    let table = rules_with(edit);
    let (world, home, _) = housed(rules_with(edit));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 15, &mut feed);
    // The run grows before the pace is read: ten ticks at 1, then 3.
    let expected: u64 = (1..=15).map(|run| table.study().pace(run)).sum();
    assert_eq!(expected, 9 + 6 * 3);
    assert_eq!(bench(runner.world(), home), (0, expected));
}

/// A Stake's run counts only while it is online; a spell offline (here, its
/// seat holding no finished House) pauses it and never resets it.
#[test]
fn a_spell_offline_pauses_the_run_and_never_resets_it() {
    let (world, home, house) = housed(rules());
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Structure(house),
            amount: Damage::new(1_000_000).expect("an amount"),
            source: None,
            by: ENEMY,
        })
        .expect("the damage queue has room");
    play(&mut runner, 10, &mut feed);
    let run = |runner: &Runner| {
        runner
            .world()
            .study()
            .stake(SEAT.raw(), home.raw())
            .expect("the standing Stake keeps its run")
            .run
    };
    assert_eq!(run(&runner), 10, "the run waits while no House stands");
    let at = beside(runner.world(), home, -5);
    runner
        .world_mut()
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("another House");
    play(&mut runner, 5, &mut feed);
    assert_eq!(run(&runner), 15, "it runs on from where it stood");
    assert_eq!(
        bench(runner.world(), home),
        (0, 5),
        "a new bench, at the run's pace"
    );
}

#[test]
fn a_stake_its_network_witnesses_gathers_kept_proof_at_the_witness_pace() {
    let edit = |message: &mut pharmakos_proto::gp::v1::RulesTable| {
        message
            .study
            .as_mut()
            .expect("the study block")
            .witness_after_ms = 100;
    };
    let table = rules_with(edit);
    // Two Stakes of seat 0's away from its core, under Cold start, each
    // vouched and commissioned by hand: the roll the cable joins.
    let mut world = world_with(rules_with(edit), FirstRound::ColdStart);
    let core = core(&world, SEAT);
    let here = beside(&world, core, 10);
    let home = kin_beacon(&mut world, SEAT, here);
    let there = ground(&world, here, 16, 0);
    let far = kin_beacon(&mut world, SEAT, there);
    let at = ground(&world, here, 0, 4);
    world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    // The roll: each Stake commissioned, so the cables join them, to each other
    // and to the core, which keeps the seat told of them.
    for stake in [core, home, far] {
        assert!(world.press_directly(stake, Press::Vouch));
        assert!(world.press_directly(stake, Press::Commission));
    }
    assert!(world.lay_cable_directly(SEAT, core, home));
    assert!(world.lay_cable_directly(SEAT, home, far));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    // Until the cable joins them and the far Stake has run its witness
    // time, the home bench gathers loose proof only.
    let mut witnessed_at = None;
    for _ in 0..200 {
        let before = bench(runner.world(), home);
        play(&mut runner, 1, &mut feed);
        let after = bench(runner.world(), home);
        if after.0 > before.0 {
            let run = runner
                .world()
                .study()
                .stake(SEAT.raw(), home.raw())
                .expect("a run")
                .run;
            assert_eq!(
                after.0 - before.0,
                table.study().pace(run) + table.study().witness_pace(),
                "a witnessed tick is kept at the log's pace and the witness's"
            );
            assert_eq!(after.1, before.1, "nothing of it is loose");
            assert!(
                runner
                    .world()
                    .stake_study(home)
                    .is_some_and(|study| study.standing == StakeStanding::Witnessed),
                "the panel's read and the pass agree: witnessed"
            );
            witnessed_at = Some(runner.world().tick().raw());
            break;
        }
        assert!(
            runner
                .world()
                .stake_study(home)
                .is_some_and(|study| study.standing != StakeStanding::Witnessed),
            "the panel's read and the pass agree: not yet witnessed"
        );
    }
    assert_eq!(
        runner.world().stake_study(far),
        None,
        "a Stake with no bench is told nothing, though its run is kept"
    );
    let witnessed_at = witnessed_at.unwrap_or_else(|| {
        panic!(
            "the network witnesses the Stake: home {:?}, far {:?}, far run {:?}",
            runner.world().grade_in_force(home),
            runner.world().grade_in_force(far),
            runner.world().study().stake(SEAT.raw(), far.raw()),
        )
    });
    let far_run = runner
        .world()
        .study()
        .stake(SEAT.raw(), far.raw())
        .expect("the far Stake keeps a run: its seat holds a House")
        .run;
    assert!(
        far_run >= table.study().witness_after_ticks(),
        "witnessed only once the far Stake has run its time (tick {witnessed_at})"
    );
    assert_no_drops(runner.world());
}

#[test]
fn a_scan_at_a_stake_with_no_open_bench_signs_nothing() {
    let mut world = world_with(rules(), FirstRound::WarmStart);
    let home = core(&world, SEAT);
    let at = beside(&world, home, 5);
    world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    let far = world
        .place_beacon_directly(
            SEAT,
            beside(&world, home, -8),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a Stake");
    assert!(world.press_directly(far, Press::Vouch));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 3, &mut feed);
    runner.world_mut().scan_directly(far);
    play(&mut runner, 1, &mut feed);
    assert!(
        of_kind(&feed, EventKind::StakeCountersigned).is_empty(),
        "no bench, no countersign"
    );
    let flags = runner
        .world()
        .study()
        .stake(SEAT.raw(), far.raw())
        .map_or(0, |stake| stake.flags);
    assert_eq!(flags & StakeRow::COUNTERSIGNED, 0, "left free for later");
}

#[test]
fn the_settlement_carries_what_a_step_did_not_spend_and_the_next_adds_to_it() {
    let edit = |message: &mut pharmakos_proto::gp::v1::RulesTable| {
        message
            .study
            .as_mut()
            .expect("the study block")
            .judgement_thresholds = vec![1_000, 1_000_000, 2_000_000, 3_000_000];
    };
    let (world, _, _) = housed(rules_with(edit));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    to_the_recap(&mut runner, &mut feed);
    let entered = |feed: &[Event]| -> Vec<u64> {
        of_kind(feed, EventKind::ProofEntered)
            .iter()
            .map(|event| u64::try_from(event.value >> 16).expect("an amount"))
            .collect()
    };
    let first = entered(&feed);
    assert_eq!(first.len(), 1);
    let clean = of_kind(&feed, EventKind::BookClean);
    assert_eq!(clean.len(), 1);
    assert_eq!(
        u64::try_from(clean[0].value).unwrap(),
        rules().study().clean_book_proof(),
        "the clean book's amount is told"
    );
    let line = *runner
        .world()
        .study()
        .line(SEAT.raw(), Line::Judgement)
        .expect("the line");
    assert_eq!(line.step, 1, "one step met");
    assert_eq!(line.entered, first[0] - 1_000, "the rest is carried");

    feed.clear();
    assert_eq!(runner.end_recap(), Ok(true), "the recap ends");
    assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
    to_the_recap(&mut runner, &mut feed);
    let second = entered(&feed);
    assert_eq!(second.len(), 1);
    let line = *runner
        .world()
        .study()
        .line(SEAT.raw(), Line::Judgement)
        .expect("the line");
    assert_eq!(line.step, 1, "the next step is far off");
    assert_eq!(line.entered, first[0] - 1_000 + second[0]);
    assert_no_drops(runner.world());
}

#[test]
fn an_eliminated_seat_loses_its_research_on_the_tick_it_falls() {
    let mut world = world_with(rules(), FirstRound::WarmStart);
    let theirs = core(&world, ENEMY);
    let at = beside(&world, theirs, 5);
    world
        .raise_house(ENEMY, theirs, at, Line::Judgement)
        .expect("a House");
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 5, &mut feed);
    runner.world_mut().scan_directly(theirs);
    play(&mut runner, 1, &mut feed);
    assert!(
        runner
            .world()
            .study()
            .stake(ENEMY.raw(), theirs.raw())
            .is_some()
    );
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(theirs),
            amount: Damage::new(1_000_000).expect("an amount"),
            source: None,
            by: SeatId::NEUTRAL,
        })
        .expect("the damage queue has room");
    let _ = runner.step().expect("the tick runs");
    feed.extend_from_slice(runner.events());
    assert!(
        feed.iter()
            .any(|event| event.kind == EventKind::SeatEliminated)
    );
    let study = runner.world().study();
    assert!(study.stakes().iter().all(|row| row.seat != ENEMY.raw()));
    assert!(study.benches().iter().all(|row| row.seat != ENEMY.raw()));
    assert!(study.lines().iter().all(|row| row.seat != ENEMY.raw()));
    assert!(
        of_kind(&feed, EventKind::BenchLost).is_empty(),
        "voided with the seat, not lost and banked"
    );
}

// --- Challenges passed: `sentry.kin` firing on an unanswered raider. -------

const HOLD_FIRE: u8 = 1;

fn column(point: [Fx; 3]) -> [i32; 2] {
    [point[0].floor_voxels(), point[1].floor_voxels()]
}

fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    let [x, y] = column(from);
    world.standing_point([x + dx, y + dy, 0])
}

fn kin_beacon(world: &mut World, of: SeatId, at: [Fx; 3]) -> BeaconId {
    let id = world
        .place_beacon_directly(of, at, MandateKind::Build, PRIORITY_NORMAL)
        .unwrap_or_else(|| panic!("a beacon for seat {}", of.raw()));
    world.set_common(
        id,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 0,
        },
    );
    id
}

const KIN: [Card; 2] = [
    Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    },
    Card {
        when: Reading::Answered,
        act: Act::HoldFire,
    },
];

/// Seat 0's Sentry running `sentry.kin` beside its core, the core's own gun
/// held, a judgement House at the core, and seat 1's raider walking across
/// the Sentry's arc: the world, the core and the raider.
fn challenged() -> (World, BeaconId, UnitId, StructureId) {
    let mut world = world_with(rules(), FirstRound::WarmStart);
    let home = core(&world, SEAT);
    world.set_common(
        home,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 0,
        },
    );
    let at = beside(&world, home, -5);
    world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    let here = beside(&world, home, 6);
    let sentry = world
        .raise_structure(SEAT, home, StructureKind::Sentry, here)
        .expect("a Sentry");
    world
        .install_rote(
            home,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            &KIN,
        )
        .expect("the kin rote installs");
    let far = ground(&world, here, 0, 40);
    let theirs = kin_beacon(&mut world, ENEMY, far);
    let start = ground(&world, here, -4, 9);
    let raider = world
        .field_unit(ENEMY, theirs, UnitKind::Raider, start)
        .expect("a raider");
    let to = ground(&world, here, 4, 12);
    world.send_unit_directly(raider.raw(), to);
    (world, home, raider, sentry)
}

#[test]
fn a_challenge_passed_credits_once_a_machine_and_stranger_a_push() {
    let (world, home, raider, sentry) = challenged();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 120, &mut feed);
    assert!(
        !of_kind(&feed, EventKind::FiredOnCard).is_empty(),
        "the Sentry opens fire on the unanswered raider"
    );
    let passed = of_kind(&feed, EventKind::ChallengePassed);
    assert_eq!(passed.len(), 1, "one credit a machine and stranger a Push");
    assert_eq!(passed[0].seat, Some(SEAT));
    assert_eq!(
        passed[0].subject,
        AssetId::of_structure(sentry).ok(),
        "the machine that passed it"
    );
    assert_eq!(passed[0].value & 0xFFFF_FFFF, i64::from(raider.raw()));
    assert_eq!(passed[0].value >> 32, 0, "alone on its network: loose");
    let (kept, loose) = bench(runner.world(), home);
    assert_eq!(kept, 0);
    assert!(loose >= rules().study().challenge_proof() + 120 - 1);
    assert_eq!(runner.world().study().credits().len(), 1);

    // The credit table is saved and restored with the rest.
    let file = saved(&runner);
    let mut resumed = Runner::new(world_with(rules(), FirstRound::ColdStart))
        .unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&file).expect("the save restores");
    assert_eq!(runner.world().study(), resumed.world().study());
    for tick in 0..20 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a, b, "tick {tick} after the restore");
        runner.clear_events();
        resumed.clear_events();
    }

    // The settlement empties the table for the next Push.
    to_the_recap(&mut runner, &mut feed);
    assert!(runner.world().study().credits().is_empty());
    assert_no_drops(runner.world());
}

// --- A shell's challenge: passed only when its blast holds none of its own.

const MORTAR_FIRES: [Card; 1] = [Card {
    when: Reading::UnansweredInReach,
    act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
}];

/// Seat 0's mortar running a card that fires on the unanswered, homed to a
/// vouched field Stake with a judgement House, and seat 1's raider moving
/// in its reach; with `escort`, a scout of seat 0's is put at the
/// raider's side each tick, inside any blast on it. The Push's lines.
fn mortar_on_a_raider(escort: bool) -> (Vec<Event>, World) {
    mortar_on_a_raider_with(escort, &mut |_| {})
}

/// [`mortar_on_a_raider`], calling `each_tick` on the runner before each tick.
fn mortar_on_a_raider_with(
    escort: bool,
    each_tick: &mut dyn FnMut(&mut Runner),
) -> (Vec<Event>, World) {
    let mut world = world_with(rules(), FirstRound::ColdStart);
    let core = core(&world, SEAT);
    let here = beside(&world, core, 12);
    let spot = ground(&world, here, -6, -6);
    let home = kin_beacon(&mut world, SEAT, spot);
    world
        .raise_structure(SEAT, home, StructureKind::Mortar, here)
        .expect("a mortar");
    world
        .install_rote(
            home,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Mortar),
            &MORTAR_FIRES,
        )
        .expect("the rote installs");
    assert!(world.press_directly(home, Press::Vouch));
    let at = ground(&world, spot, 0, -4);
    world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    let far = ground(&world, here, 0, 40);
    let theirs = kin_beacon(&mut world, ENEMY, far);
    // Inside the mortar's own sight of 12 (M7's `sense1a`: it fires on its
    // own eyes but for a mark).
    let start = ground(&world, here, -4, 8);
    let raider = world
        .field_unit(ENEMY, theirs, UnitKind::Raider, start)
        .expect("a raider");
    // Kept moving there, a step and back every few ticks, since its own
    // walk home leaves that sight before a challenge has run.
    let steps = [start, ground(&world, here, -3, 8)];
    let scout = escort.then(|| {
        world
            .field_unit(SEAT, home, UnitKind::Scout, start)
            .expect("a scout")
    });
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    for tick in 0..200_u32 {
        each_tick(&mut runner);
        if tick % 4 == 0 {
            let _ = runner
                .world_mut()
                .place_unit_directly(raider, steps[usize::from(tick % 8 == 0)]);
        }
        if let Some(scout) = scout {
            let world = runner.world_mut();
            if let Ok(row) = world.units().row_of(raider) {
                let at = world.units().positions()[row.index()];
                let _ = world.place_unit_directly(scout, at);
            }
        }
        play(&mut runner, 1, &mut feed);
    }
    let world = runner.world().clone();
    (feed, world)
}

#[test]
fn a_shell_passes_its_challenge_only_when_its_blast_spares_its_own() {
    let (feed, world) = mortar_on_a_raider(false);
    assert!(
        !of_kind(&feed, EventKind::FiredOnCard).is_empty(),
        "the mortar opens fire"
    );
    assert!(
        of_kind(&feed, EventKind::BlastHitOwn).is_empty(),
        "nothing of its own near the raider"
    );
    assert_eq!(
        of_kind(&feed, EventKind::ChallengePassed).len(),
        1,
        "a shell that lands clear passes the challenge, once a Push"
    );
    assert_no_drops(&world);

    let (feed, world) = mortar_on_a_raider(true);
    assert!(
        !of_kind(&feed, EventKind::BlastHitOwn).is_empty(),
        "the escort is caught in the blast"
    );
    assert!(
        of_kind(&feed, EventKind::ChallengePassed).is_empty(),
        "a blast that holds its own passes nothing"
    );
    assert_no_drops(&world);
}

/// The review of the fix pass: a save taken while a shell fired on a
/// challenge is in flight restores its row whole, and the restored match
/// plays on to the same chain.
#[test]
fn a_save_with_a_shell_in_flight_restores_and_plays_on_alike() {
    let mut checked = false;
    mortar_on_a_raider_with(false, &mut |runner| {
        if checked || runner.world().study().pending().is_empty() {
            return;
        }
        checked = true;
        let file = saved(runner);
        assert!(!file.study_pending.is_empty(), "the save holds the shell");
        let mut restored = Runner::new(world_with(rules(), FirstRound::ColdStart))
            .unwrap_or_else(|error| panic!("{error}"));
        restored.restore(&file).expect("the save restores");
        assert_eq!(
            restored.world().study().pending(),
            runner.world().study().pending(),
            "every field of the shell's row"
        );
        let mut original =
            Runner::new(runner.world().clone()).unwrap_or_else(|error| panic!("{error}"));
        original.restore(&file).expect("the save restores");
        for _ in 0..80 {
            original.step().unwrap().expect("the Push runs on");
            restored.step().unwrap().expect("the Push runs on");
            assert_eq!(
                original.world().state_hash(),
                restored.world().state_hash(),
                "the restored match plays on alike"
            );
        }
    });
    assert!(checked, "a shell was in flight on a challenge");
}

// --- A reline, on site. -----------------------------------------------------

#[test]
fn a_reline_closes_the_old_lines_bench_and_opens_the_new() {
    let (world, home, house) = housed(rules());
    let row = world.structures().row_of(house).expect("the House").index();
    let [x, y, z] = world.structures().positions()[row].map(Fx::floor_voxels);
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"reline\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{{\"label\":\"reline\",\"interface\":{{",
            "\"beacon\":{{\"beacon_id\":\"b_00\"}},",
            "\"rows\":[{{\"install_rote\":{{\"reline\":{{",
            "\"house\":{{\"x\":{x},\"y\":{y},\"z\":{z}}},\"line\":\"KIN\"}}}}}}]}},",
            "\"timeout_ms\":60000,\"on_fail\":{{\"action\":\"SKIP\"}}}}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        x = x,
        y = y,
        z = z
    );
    let playbook: pharmakos_proto::gp::v1::Playbook =
        pharmakos_proto::json::decode(&text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let plan = pharmakos_sim::interpreter::Plan::compile(&playbook, &rules())
        .unwrap_or_else(|error| panic!("the reline compiles: {error:?}"));
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert_eq!(runner.begin_push(), Ok(true));
    let mut feed = Vec::new();
    for _ in 0..1_000 {
        play(&mut runner, 1, &mut feed);
        if !of_kind(&feed, EventKind::BenchLost).is_empty() {
            break;
        }
    }
    let lost = of_kind(&feed, EventKind::BenchLost);
    assert_eq!(lost.len(), 1, "the judgement bench goes");
    assert_eq!(lost[0].value & 0xFF, i64::from(Line::Judgement.id()));
    play(&mut runner, 1, &mut feed);
    let study = runner.world().study();
    assert_eq!(study.house_line(house.raw()), Some(Line::Kin));
    assert!(
        study
            .bench(SEAT.raw(), home.raw(), Line::Judgement)
            .is_none()
    );
    assert!(study.bench(SEAT.raw(), home.raw(), Line::Kin).is_some());
    assert!(
        study
            .line(SEAT.raw(), Line::Judgement)
            .is_some_and(|line| line.banked == 0),
        "unwitnessed and unsigned, the bench held only loose proof"
    );
}

/// The panel's read of a Stake (M5's `study4`, `World::stake_study`):
/// nothing where there is no bench; the run, online, the Push's flags as the
/// study pass sets them, and the flags cleared at the settlement; and
/// nothing of a Stake that is not the seat's or has no bench.
#[test]
fn the_panels_read_of_a_stake_follows_the_study_pass() {
    let world = world_with(rules(), FirstRound::WarmStart);
    let home = core(&world, SEAT);
    assert_eq!(world.stake_study(home), None, "no House, no bench");
    let (world, home, _) = housed(rules());
    let enemy = core(&world, ENEMY);
    assert_eq!(
        world.stake_study(enemy),
        None,
        "the enemy's core has no bench"
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let first = runner.world().stake_study(home).expect("a bench");
    assert_eq!(first.run, Some(1));
    assert_eq!(
        first.standing,
        StakeStanding::Online,
        "alone on its network"
    );
    assert_eq!(first.book, StakeBook::Due);
    assert!(!first.countersigned);
    play(&mut runner, 9, &mut feed);
    runner.world_mut().scan_directly(home);
    play(&mut runner, 1, &mut feed);
    let signed = runner.world().stake_study(home).expect("a bench");
    assert_eq!(signed.run, Some(11));
    assert!(
        signed.countersigned,
        "the scan's countersign, as the pass set it"
    );
    to_the_recap(&mut runner, &mut feed);
    let settled = runner.world().stake_study(home).expect("a bench");
    assert!(
        settled.book == StakeBook::NotYet && !settled.countersigned,
        "the settlement clears the Push's flags"
    );
    assert!(
        settled.run > signed.run,
        "the run is not reset at the settlement"
    );
}

/// A Stake no hand has vouched, with a finished House: told, and told it
/// studies offline, with no run and no book due (M5's `study4`).
#[test]
fn the_panel_tells_an_offline_stake_with_a_house() {
    let mut world = world_with(rules(), FirstRound::ColdStart);
    let home = core(&world, SEAT);
    let at = beside(&world, home, 5);
    world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 3, &mut feed);
    assert_eq!(
        runner.world().stake_study(home),
        Some(StakeStudy {
            run: None,
            standing: StakeStanding::Offline,
            book: StakeBook::NotYet,
            countersigned: false,
        })
    );
}

/// A Stake whose only bench is on a line its seat has completed is owed no
/// clean book, so the panel never says one is due: the Ledger pays a clean
/// book only to a bench on an open line (M5's `study4`).
#[test]
fn a_bench_on_a_completed_line_is_owed_no_clean_book() {
    let mut world = world_with(rules_with(every_step_cheap), FirstRound::WarmStart);
    let home = core(&world, SEAT);
    let at = beside(&world, home, 5);
    world
        .raise_house(SEAT, home, at, Line::Kin)
        .expect("a House");
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    assert_eq!(
        runner.world().stake_study(home).map(|study| study.book),
        Some(StakeBook::Due),
        "an open line's bench"
    );
    to_the_recap(&mut runner, &mut feed);
    assert!(
        runner
            .world()
            .study()
            .line(SEAT.raw(), Line::Kin)
            .is_some_and(pharmakos_sim::study::LineRow::is_complete),
        "the one kin step granted"
    );
    assert_eq!(runner.end_recap(), Ok(true), "the next Lull");
    assert_eq!(runner.begin_push(), Ok(true), "the next Push");
    feed.clear();
    play(&mut runner, 5, &mut feed);
    let study = runner.world().stake_study(home).expect("the bench stands");
    assert_eq!(study.standing, StakeStanding::Online);
    assert_eq!(study.book, StakeBook::NotYet, "no clean book is owed");
    to_the_recap(&mut runner, &mut feed);
    assert!(
        of_kind(&feed, EventKind::BookClean).is_empty(),
        "and the Ledger pays none"
    );
}

/// A Stake out of touch studies on, and its seat is told its run and its
/// standing as they were at its last report (M7's `sense1c-reads`).
#[test]
fn a_stake_out_of_touch_is_told_as_it_last_reported() {
    let mut world = world_with(rules(), FirstRound::ColdStart);
    let core = core(&world, SEAT);
    // Past the core's sphere, so only the cable keeps it in touch.
    let from = beside(&world, core, 0);
    let here = ground(&world, from, 0, 34);
    let home = kin_beacon(&mut world, SEAT, here);
    let at = ground(&world, here, 0, 4);
    world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    for stake in [core, home] {
        assert!(world.press_directly(stake, Press::Vouch));
        assert!(world.press_directly(stake, Press::Commission));
    }
    assert!(world.lay_cable_directly(SEAT, core, home));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    let ran = |world: &World| {
        let row = world.study().stake(SEAT.raw(), home.raw());
        row.expect("it keeps a run").run
    };
    assert_eq!(
        runner.world().run_told(home),
        Some(ran(runner.world())),
        "in touch"
    );
    // Its cable is dug through half way.
    let [cx, cy] = column(beside(runner.world(), core, 0));
    let world = runner.world_mut();
    let cut = (0..256)
        .map(|z| [cx, cy + 17, z])
        .find(|voxel| {
            let there = world.voxels().get(*voxel);
            there.and_then(pharmakos_sim::voxels::Material::cable_of) == Some(SEAT)
        })
        .expect("a cable voxel half way");
    world
        .request_voxel_edit(pharmakos_sim::voxels::VoxelEdit::Set {
            at: cut,
            material: pharmakos_sim::voxels::Material::DIRT,
            by: None,
        })
        .expect("the dig is filed");
    play(&mut runner, 3, &mut feed);
    let told = runner.world().run_told(home).expect("a run was told");
    let standing = |world: &World| world.stake_study(home).expect("it studies").standing;
    let stood = standing(runner.world());
    play(&mut runner, 20, &mut feed);
    let world = runner.world();
    assert!(ran(world) >= told + 20, "it studies on");
    assert_eq!(world.run_told(home), Some(told));
    assert_eq!(standing(world), stood);
}
