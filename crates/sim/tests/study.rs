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
use pharmakos_sim::holdfast::FirstRound;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::study::Line;
use pharmakos_sim::tables::{BeaconId, SeatId, StructureId};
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
