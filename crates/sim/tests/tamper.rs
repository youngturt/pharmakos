// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tampering by hand (M6's `tamp0`; `docs/design/study.md`, section 3.5;
//! `gp.v1.TamperRow`): a commander walks to another seat's machine or its
//! Stake's key-core, pays the handshake, works for the act's own time and
//! strips it; a stripped gun runs its kind's basic rote until its own seat's
//! commander installs one for its kind there again; and the work breaks, with
//! nothing applied, when the commander is hit, leaves reach or withdraws, the
//! target falls, or the Push ends. What is stripped is hashed state, carried
//! by the snapshot, and a restore refuses a strip no run could have made.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_proto::json;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::holdfast::{FirstRound, Grade, Press};
use pharmakos_sim::interpreter::{Plan, PlanError, StepFailed, StepFailure, VisitState};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::rote::Machine;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    BeaconId, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitKind,
};
use pharmakos_sim::tamper::Stripped;
use pharmakos_sim::world::{DamageOrder, DamageTarget};
use pharmakos_sim::{RulesTable, World, WorldConfig};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0001;
const SEAT: SeatId = SeatId::new(0);
const ENEMY: SeatId = SeatId::new(1);
/// The visit handshake, 1 500 ms, in ticks.
const HANDSHAKE: u32 = 30;
/// Stripping one machine, 8 000 ms, in ticks.
const MACHINE: u32 = 160;
/// Stripping an Unkeyed Stake, 20 000 ms, in ticks.
const UNKEYED: u32 = 400;
/// Stripping a Vouched Stake, 30 000 ms, in ticks.
const VOUCHED: u32 = 600;
/// The segment every fixture runs.
const SEGMENT_MS: i32 = 120_000;

const SENTRY: Machine = Machine::Structure(StructureKind::Sentry);
const CANNON: Machine = Machine::Structure(StructureKind::Autocannon);

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world_of(segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round: Some(FirstRound::WarmStart),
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

fn column(point: [Fx; 3]) -> [i32; 2] {
    [point[0].floor_voxels(), point[1].floor_voxels()]
}

fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    let [x, y] = column(from);
    world.standing_point([x + dx, y + dy, 0])
}

fn beacon_at(world: &World, beacon: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(beacon).expect("a beacon");
    world.beacons().positions()[row.index()]
}

/// The midpoint of the two cores: far from both.
fn field(world: &World) -> [Fx; 3] {
    let [ax, ay] = column(beacon_at(world, core(world, SEAT)));
    let [bx, by] = column(beacon_at(world, core(world, ENEMY)));
    world.standing_point([i32::midpoint(ax, bx), i32::midpoint(ay, by), 0])
}

/// Seat 1's Stake in the field with a Sentry twelve columns east of it and an
/// autocannon twelve north, each stood down by an installed rote so that
/// neither fires on anything, and seat 0's commander two columns from the
/// Sentry: in reach of it and not of the key-core.
struct Fixture {
    world: World,
    stake: BeaconId,
    sentry: StructureId,
    cannon: StructureId,
    sentry_at: [Fx; 3],
}

fn fixture() -> Fixture {
    fixture_in(SEGMENT_MS)
}

fn fixture_in(segment_ms: i32) -> Fixture {
    let mut world = world_of(segment_ms);
    let here = field(&world);
    let stake = world
        .place_beacon_directly(ENEMY, here, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon for seat 1");
    let sentry_at = ground(&world, here, 12, 0);
    let cannon_at = ground(&world, here, 0, 12);
    let sentry = world
        .raise_structure(ENEMY, stake, StructureKind::Sentry, sentry_at)
        .expect("a Sentry");
    let cannon = world
        .raise_structure(ENEMY, stake, StructureKind::Autocannon, cannon_at)
        .expect("an autocannon");
    for machine in [SENTRY, CANNON] {
        world
            .install_rote(stake, machine, machine.stand_down())
            .expect("the stand-down rote installs");
    }
    let beside = ground(&world, sentry_at, 2, 0);
    stand(&mut world, beside);
    Fixture {
        world,
        stake,
        sentry,
        cannon,
        sentry_at,
    }
}

impl Fixture {
    /// The route step that strips the Sentry.
    fn strip_the_sentry(&self) -> String {
        strip_at(column(self.sentry_at))
    }
}

/// Stand seat 0's commander at `at`.
fn stand(world: &mut World, at: [Fx; 3]) {
    let commander = world.commander_of(SEAT).expect("seat 0's commander");
    assert!(world.place_unit_directly(commander, at));
}

fn commander_hp(world: &World) -> i32 {
    let commander = world.commander_of(SEAT).expect("seat 0's commander");
    let row = world.units().row_of(commander).expect("a live commander");
    world.units().hit_points()[row.index()].raw()
}

fn step(rows: &str) -> String {
    format!(
        r#"{{"label":"touch","interface":{{"beacon":{{"beacon_id":"e_01"}},"rows":[{rows}]}},"timeout_ms":60000,"on_fail":{{"action":"SKIP"}}}}"#
    )
}

fn strip_at([x, y]: [i32; 2]) -> String {
    step(&format!(
        r#"{{"tamper":{{"act":"STRIP_MACHINE","machine":{{"x":{x},"y":{y},"z":1}}}}}}"#
    ))
}

fn strip_stake() -> String {
    step(r#"{"tamper":{"act":"STRIP_STAKE"}}"#)
}

fn playbook(route: &str, handlers: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"touch\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{route}],\"handlers\":[{handlers}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        route = route,
        handlers = handlers
    );
    json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
}

/// `route` compiled and its `e_01` pinned to `stake`, as the host's seal does.
fn plan(route: &str, stake: Option<BeaconId>) -> Plan {
    let mut plan = Plan::compile(&playbook(route, ""), &rules()).expect("compiles");
    plan.pin_foreign(|handle| if handle == 1 { stake } else { None });
    plan
}

fn push(world: World, plan: Plan) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    runner.clear_events();
    assert!(runner.begin_push().unwrap());
    runner
}

fn play(runner: &mut Runner, ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        let report = runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"));
        assert!(report.is_some(), "still in the Push");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
}

fn of_kind(feed: &[Event], kind: EventKind) -> Vec<Event> {
    feed.iter()
        .filter(|event| event.kind == kind)
        .copied()
        .collect()
}

fn failures(feed: &[Event]) -> Vec<StepFailure> {
    of_kind(feed, EventKind::StepFailed)
        .iter()
        .map(|event| StepFailed::decode(event.value).expect("a failure").reason)
        .collect()
}

fn stripped(world: &World, id: StructureId) -> bool {
    let row = world.structures().row_of(id).expect("a structure");
    world.structures().stripped()[row.index()]
}

fn nothing_stripped(world: &World) -> bool {
    !world.structures().stripped().contains(&true) && !world.beacons().stripped().contains(&true)
}

fn stage(runner: &Runner) -> VisitState {
    runner.world().interpreter().state(0).expect("seat 0").stage
}

fn hurt(runner: &mut Runner, target: DamageTarget, amount: i32, by: SeatId) {
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target,
            amount: Damage::new(i64::from(amount)).expect("an amount"),
            source: None,
            by,
        })
        .expect("the damage queue has room");
}

fn hit_the_commander(runner: &mut Runner, amount: i32) {
    let commander = runner
        .world()
        .commander_of(SEAT)
        .expect("seat 0's commander");
    hurt(runner, DamageTarget::Unit(commander), amount, ENEMY);
}

/// Play until the work has started, and one decision into it.
fn until_working(runner: &mut Runner, feed: &mut Vec<Event>) {
    for _ in 0..400 {
        if stage(runner) == VisitState::Tampering {
            play(runner, 5, feed);
            assert_eq!(stage(runner), VisitState::Tampering, "still working");
            return;
        }
        play(runner, 1, feed);
    }
    panic!("the work never started: {:?}", failures(feed));
}

/// The work broke: one line saying so, the step failed `tamper_broken`, and
/// nothing is stripped.
fn assert_broken(runner: &Runner, feed: &[Event], stake: BeaconId) {
    assert_eq!(failures(feed), vec![StepFailure::TamperBroken]);
    assert_told_broken(runner, feed, stake);
}

fn assert_told_broken(runner: &Runner, feed: &[Event], stake: BeaconId) {
    let broken = of_kind(feed, EventKind::TamperBroken);
    assert_eq!(broken.len(), 1, "told once");
    assert_eq!(broken[0].seat, Some(SEAT));
    assert_eq!(broken[0].subject, AssetId::of_beacon(stake).ok());
    assert!(broken[0].value > 0, "some of the work was left");
    assert!(of_kind(feed, EventKind::TamperDone).is_empty());
    assert!(nothing_stripped(runner.world()));
}

// --- The work, done. ---------------------------------------------------------

#[test]
fn stripping_one_machine_takes_the_handshake_and_its_own_time_and_strips_it_alone() {
    let fixture = fixture();
    let (stake, sentry, cannon) = (fixture.stake, fixture.sentry, fixture.cannon);
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    play(&mut runner, 400, &mut feed);
    assert!(failures(&feed).is_empty(), "{:?}", failures(&feed));
    let [done] = of_kind(&feed, EventKind::TamperDone)[..] else {
        panic!("told once");
    };
    assert_eq!(done.seat, Some(SEAT));
    assert_eq!(done.subject, AssetId::of_structure(sentry).ok());
    assert_eq!(
        Stripped::of_value(done.value),
        Some(Stripped::Machine(StructureKind::Sentry))
    );
    let started = of_kind(&feed, EventKind::StepStarted)[0].tick;
    assert_eq!(done.tick.since(started), HANDSHAKE + MACHINE);
    assert_eq!(of_kind(&feed, EventKind::StepCompleted).len(), 1);
    assert!(of_kind(&feed, EventKind::TamperBroken).is_empty());
    assert!(
        of_kind(&feed, EventKind::VisitStarted).is_empty()
            && of_kind(&feed, EventKind::RowCommitted).is_empty(),
        "no visit to a beacon of the seat's own"
    );
    assert!(stripped(runner.world(), sentry));
    assert!(!stripped(runner.world(), cannon));
    // The Stake's own rote is where it was: only the machine ignores it.
    assert_eq!(
        runner.world().rotes().installed(stake, SENTRY).count(),
        SENTRY.stand_down().len()
    );
}

#[test]
fn a_stripped_gun_runs_its_basic_rote_and_an_install_by_hand_mends_it() {
    let mut fixture = fixture();
    let far = ground(&fixture.world, fixture.sentry_at, 40, -30);
    let home = fixture
        .world
        .place_beacon_directly(SEAT, far, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon for seat 0");
    let route = fixture.strip_the_sentry();
    let (stake, sentry, sentry_at) = (fixture.stake, fixture.sentry, fixture.sentry_at);
    let mut runner = push(fixture.world, plan(&route, Some(stake)));

    // A scout of seat 0's walks across the arc: the stood-down Sentry lets it
    // by, and the stripped one fires on the motion.
    let walk = |runner: &mut Runner| -> usize {
        let from = ground(runner.world(), sentry_at, -8, 9);
        let to = ground(runner.world(), sentry_at, 8, 9);
        let scout = runner
            .world_mut()
            .field_unit(SEAT, home, UnitKind::Scout, from)
            .expect("a scout");
        let row = runner.world().units().row_of(scout).expect("a scout's row");
        runner.world_mut().send_unit_directly(row.raw(), to);
        let mut seen = Vec::new();
        play(runner, 60, &mut seen);
        of_kind(&seen, EventKind::FiredOnCard).len()
    };
    assert_eq!(walk(&mut runner), 0, "stood down by its installed rote");
    let mut feed = Vec::new();
    play(&mut runner, HANDSHAKE + MACHINE, &mut feed);
    assert!(stripped(runner.world(), sentry), "{:?}", failures(&feed));
    assert!(walk(&mut runner) > 0, "the basic rote fires on motion");

    let world = runner.world_mut();
    world
        .install_rote(stake, CANNON, CANNON.stand_down())
        .expect("installs");
    assert!(
        stripped(world, sentry),
        "another kind's rote mends nothing here"
    );
    world
        .install_rote(stake, SENTRY, SENTRY.stand_down())
        .expect("installs");
    assert!(!stripped(world, sentry));
    assert_eq!(walk(&mut runner), 0, "it runs the installed rote again");
}

/// Seat 0's own commander mends by its own `install_rote` row; a row that
/// turns the Sentry and installs nothing does not.
#[test]
fn a_committed_install_mends_and_a_turn_alone_does_not() {
    for (row, mends) in [
        (
            r#"{"install_rote":{"rote":{"id":"sentry.again","machine":"sentry","cards":[{"when":{"motion_in_arc":{}},"act":{"fire":{}}}]}}}"#,
            true,
        ),
        (
            r#"{"install_rote":{"turn":{"tower":{"x":@X,"y":@Y,"z":1},"rotation_quarter_turns":1}}}"#,
            false,
        ),
    ] {
        let mut world = world_of(SEGMENT_MS);
        let keep = core(&world, SEAT);
        let at = beacon_at(&world, keep);
        let gun_at = ground(&world, at, 8, 0);
        let sentry = world
            .raise_structure(SEAT, keep, StructureKind::Sentry, gun_at)
            .expect("a Sentry");
        assert!(world.strip_directly(keep));
        assert!(stripped(&world, sentry));
        let beside = ground(&world, at, 2, 0);
        stand(&mut world, beside);
        let [x, y] = column(gun_at);
        let row = row
            .replace("@X", &x.to_string())
            .replace("@Y", &y.to_string());
        let route = step(&row).replace("e_01", "b_00");
        let mut runner = push(world, plan(&route, None));
        let mut feed = Vec::new();
        play(&mut runner, 300, &mut feed);
        assert_eq!(
            of_kind(&feed, EventKind::RowCommitted).len(),
            1,
            "{:?}",
            failures(&feed)
        );
        assert_eq!(stripped(runner.world(), sentry), !mends, "{row}");
    }
}

#[test]
fn stripping_a_stake_strips_every_gun_homed_to_it_by_its_grade_when_the_work_starts() {
    for (vouched, takes) in [(false, UNKEYED), (true, VOUCHED)] {
        let mut fixture = fixture();
        let here = field(&fixture.world);
        let beside = ground(&fixture.world, here, 2, 0);
        stand(&mut fixture.world, beside);
        if vouched {
            assert!(fixture.world.press_directly(fixture.stake, Press::Vouch));
        }
        let (stake, sentry, cannon) = (fixture.stake, fixture.sentry, fixture.cannon);
        let mut runner = push(fixture.world, plan(&strip_stake(), Some(stake)));
        let mut feed = Vec::new();
        until_working(&mut runner, &mut feed);
        // A vouch that lands after the work started moves nothing.
        assert!(runner.world_mut().press_directly(stake, Press::Vouch));
        play(&mut runner, takes + 20, &mut feed);
        assert!(failures(&feed).is_empty(), "{:?}", failures(&feed));
        let [done] = of_kind(&feed, EventKind::TamperDone)[..] else {
            panic!("told once");
        };
        assert_eq!(done.subject, AssetId::of_beacon(stake).ok());
        assert_eq!(Stripped::of_value(done.value), Some(Stripped::Stake));
        let started = of_kind(&feed, EventKind::StepStarted)[0].tick;
        assert_eq!(done.tick.since(started), HANDSHAKE + takes);
        let world = runner.world();
        assert!(stripped(world, sentry) && stripped(world, cannon));
        assert!(
            !world.beacons().stripped().contains(&true),
            "a Stake that is no core has no gun of its own"
        );
        assert_eq!(
            world.grade_in_force(stake),
            Some(Grade::Vouched),
            "a strip takes no grade"
        );
    }
}

#[test]
fn stripping_a_core_strips_the_cores_own_gun() {
    let mut fixture = fixture();
    let keep = core(&fixture.world, ENEMY);
    let at = beacon_at(&fixture.world, keep);
    let beside = ground(&fixture.world, at, 2, 0);
    stand(&mut fixture.world, beside);
    let sentry = fixture.sentry;
    let mut runner = push(fixture.world, plan(&strip_stake(), Some(keep)));
    let mut feed = Vec::new();
    // Warm start vouched every founding Stake.
    play(&mut runner, HANDSHAKE + VOUCHED + 10, &mut feed);
    assert_eq!(
        of_kind(&feed, EventKind::TamperDone).len(),
        1,
        "{:?}",
        failures(&feed)
    );
    let world = runner.world();
    let row = world.beacons().row_of(keep).expect("the core").index();
    for (at, on) in world.beacons().stripped().iter().enumerate() {
        assert_eq!(*on, at == row, "the core's gun and no other beacon's");
    }
    assert!(!stripped(world, sentry), "another Stake's gun is untouched");
    runner
        .world_mut()
        .install_rote(keep, Machine::Core, Machine::Core.stand_down())
        .expect("installs");
    assert!(nothing_stripped(runner.world()), "the install mends it");
}

#[test]
fn the_commander_walks_to_the_machine_and_not_to_the_stake() {
    let mut fixture = fixture();
    let away = ground(&fixture.world, fixture.sentry_at, 14, 0);
    stand(&mut fixture.world, away);
    let route = fixture.strip_the_sentry();
    let (stake, sentry, sentry_at) = (fixture.stake, fixture.sentry, fixture.sentry_at);
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    play(&mut runner, 900, &mut feed);
    assert!(stripped(runner.world(), sentry), "{:?}", failures(&feed));
    assert_eq!(goes_to(&feed), column(sentry_at));
}

/// The column the first step of `feed` says it goes to.
fn goes_to(feed: &[Event]) -> [i32; 2] {
    let at = of_kind(feed, EventKind::StepStarted)[0]
        .at
        .expect("the step says where it goes");
    column([at.x, at.y, at.z])
}

// --- The work, broken. -------------------------------------------------------

#[test]
fn a_hit_on_the_commander_breaks_the_work_and_one_in_the_handshake_does_not() {
    let fixture = fixture();
    let stake = fixture.stake;
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    assert_eq!(stage(&runner), VisitState::TamperHandshake);
    hit_the_commander(&mut runner, 1);
    until_working(&mut runner, &mut feed);
    assert!(failures(&feed).is_empty(), "the handshake holds");
    hit_the_commander(&mut runner, 1);
    play(&mut runner, 10, &mut feed);
    assert_broken(&runner, &feed, stake);
    play(&mut runner, 300, &mut feed);
    assert!(nothing_stripped(runner.world()), "nothing lands later");
}

#[test]
fn a_commander_out_of_reach_breaks_the_work() {
    let fixture = fixture();
    let stake = fixture.stake;
    let route = fixture.strip_the_sentry();
    let away = ground(&fixture.world, fixture.sentry_at, 9, 0);
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    stand(runner.world_mut(), away);
    play(&mut runner, 10, &mut feed);
    assert_broken(&runner, &feed, stake);
}

#[test]
fn the_machine_or_its_stake_falling_breaks_the_work() {
    for stake_falls in [false, true] {
        let fixture = fixture();
        let (stake, sentry) = (fixture.stake, fixture.sentry);
        let route = fixture.strip_the_sentry();
        let mut runner = push(fixture.world, plan(&route, Some(stake)));
        let mut feed = Vec::new();
        until_working(&mut runner, &mut feed);
        let target = if stake_falls {
            DamageTarget::Beacon(stake)
        } else {
            DamageTarget::Structure(sentry)
        };
        hurt(&mut runner, target, 1_000_000, SEAT);
        play(&mut runner, 10, &mut feed);
        assert_broken(&runner, &feed, stake);
    }
}

#[test]
fn the_reflex_and_the_commanders_death_break_the_work() {
    for dies in [false, true] {
        let fixture = fixture();
        let stake = fixture.stake;
        let route = fixture.strip_the_sentry();
        let mut runner = push(fixture.world, plan(&route, Some(stake)));
        let mut feed = Vec::new();
        until_working(&mut runner, &mut feed);
        let hp = commander_hp(runner.world());
        let tenth = hp.checked_div(10).expect("ten is not zero");
        hit_the_commander(&mut runner, if dies { hp } else { hp - tenth });
        if dies {
            // The defeat ends the match, so the tick is played on its own.
            for _ in 0..2 {
                let _ = runner.step().expect("the tick runs");
                feed.extend_from_slice(runner.events());
                runner.clear_events();
            }
            assert_eq!(failures(&feed), vec![StepFailure::CommanderDead]);
        } else {
            play(&mut runner, 6, &mut feed);
            assert_eq!(of_kind(&feed, EventKind::ReflexFired).len(), 1);
            assert!(failures(&feed).is_empty(), "the reflex restarts the step");
            assert!(
                of_kind(&feed, EventKind::VisitEnded).is_empty(),
                "the work was no visit"
            );
        }
        assert_told_broken(&runner, &feed, stake);
    }
}

#[test]
fn the_push_ending_breaks_the_work() {
    let fixture = fixture_in(6_000);
    let stake = fixture.stake;
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    while runner.step().expect("the tick runs").is_some() {
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
    assert_eq!(of_kind(&feed, EventKind::SegmentEnded).len(), 1);
    assert_told_broken(&runner, &feed, stake);
    assert_eq!(stage(&runner), VisitState::NotStarted);
}

#[test]
fn no_rule_fires_while_the_commander_works() {
    let fixture = fixture();
    let (stake, sentry) = (fixture.stake, fixture.sentry);
    let rule = concat!(
        r#"{"id":"late","when":{"segment_elapsed":{"ms":{"op":"GE","value":3000}}},"#,
        r#""body":[{"label":"stand","hold":{"ms":1000},"on_fail":{"action":"SKIP"}}],"#,
        r#""resume":"END_ROUTE","cooldown_ms":60000,"max_fires":1}"#
    );
    let mut plan = Plan::compile(&playbook(&fixture.strip_the_sentry(), rule), &rules())
        .unwrap_or_else(|error| panic!("{error}"));
    plan.pin_foreign(|_| Some(stake));
    let mut runner = push(fixture.world, plan);
    let mut feed = Vec::new();
    play(&mut runner, 300, &mut feed);
    let done = of_kind(&feed, EventKind::TamperDone);
    let fired = of_kind(&feed, EventKind::RuleFired);
    assert_eq!((done.len(), fired.len()), (1, 1));
    assert!(fired[0].tick > done[0].tick, "the rule waits for the work");
    assert!(stripped(runner.world(), sentry));
}

// --- The target is read on arrival. ------------------------------------------

#[test]
fn a_machine_that_is_not_there_is_learnt_on_arrival_and_never_before() {
    let mut fixture = fixture();
    let empty = ground(&fixture.world, fixture.sentry_at, 4, 0);
    let away = ground(&fixture.world, empty, 18, 0);
    stand(&mut fixture.world, away);
    let route = strip_at(column(empty));
    let mut runner = push(fixture.world, plan(&route, Some(fixture.stake)));
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert!(failures(&feed).is_empty(), "nothing is said from afar");
    play(&mut runner, 600, &mut feed);
    assert_eq!(failures(&feed), vec![StepFailure::NoSuchMachine]);
    let failed = of_kind(&feed, EventKind::StepFailed)[0].tick;
    let started = of_kind(&feed, EventKind::StepStarted)[0].tick;
    assert!(failed.since(started) > 40, "it walked there first");
    assert!(of_kind(&feed, EventKind::TamperBroken).is_empty());
    assert!(nothing_stripped(runner.world()));
}

#[test]
fn a_stake_that_fell_is_walked_to_and_found_gone() {
    let mut fixture = fixture();
    let here = field(&fixture.world);
    let away = ground(&fixture.world, here, 18, 0);
    stand(&mut fixture.world, away);
    let stake = fixture.stake;
    let mut runner = push(fixture.world, plan(&strip_stake(), Some(stake)));
    hurt(&mut runner, DamageTarget::Beacon(stake), 1_000_000, SEAT);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert!(
        runner.world().beacons().row_of(stake).is_err(),
        "its row is freed before the commander arrives"
    );
    assert!(failures(&feed).is_empty(), "nothing is said from afar");
    play(&mut runner, 600, &mut feed);
    assert_eq!(failures(&feed), vec![StepFailure::BeaconGone]);
    assert_eq!(goes_to(&feed), column(here));
}

#[test]
fn a_handle_the_seal_pinned_to_nothing_fails_no_target() {
    let fixture = fixture();
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, None));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    assert_eq!(failures(&feed), vec![StepFailure::NoTarget]);
}

// --- The compile. ------------------------------------------------------------

fn refusal(rows: &str, beacon: &str) -> PlanError {
    let route = step(rows).replace("e_01", beacon);
    Plan::compile(&playbook(&route, ""), &rules()).expect_err("refused")
}

#[test]
fn a_tamper_row_is_alone_at_an_enemy_stake_and_whole() {
    const STAKE: &str = r#"{"tamper":{"act":"STRIP_STAKE"}}"#;
    const VOUCH: &str = r#"{"press":{"kind":"VOUCH"}}"#;
    for rows in [
        format!("{STAKE},{STAKE}"),
        format!("{VOUCH},{STAKE}"),
        format!("{STAKE},{VOUCH}"),
    ] {
        assert_eq!(refusal(&rows, "e_01"), PlanError::TamperNotAlone, "{rows}");
    }
    assert_eq!(refusal(STAKE, "b_00"), PlanError::TamperNotEnemy);
    assert_eq!(
        refusal(r#"{"tamper":{}}"#, "e_01"),
        PlanError::UnsetEnum("tamper.act")
    );
    assert_eq!(
        refusal(r#"{"tamper":{"act":"STRIP_MACHINE"}}"#, "e_01"),
        PlanError::MissingBlock("tamper.machine")
    );
    let both = r#"{"tamper":{"act":"STRIP_STAKE","machine":{"x":1,"y":1,"z":1}}}"#;
    assert_eq!(refusal(both, "e_01"), PlanError::TamperMachineUnread);
    let off = r#"{"tamper":{"act":"STRIP_MACHINE","machine":{"x":-1,"y":1,"z":1}}}"#;
    assert!(matches!(
        refusal(off, "e_01"),
        PlanError::VoxelOutOfMap { axis: "x", .. }
    ));
}

// --- Hashed, saved, restored. ------------------------------------------------

#[test]
fn a_ruin_holds_no_strip() {
    let mut fixture = fixture();
    assert!(fixture.world.strip_directly(fixture.stake));
    let (stake, sentry) = (fixture.stake, fixture.sentry);
    let route = r#"{"label":"stand","hold":{"ms":60000},"on_fail":{"action":"SKIP"}}"#;
    let mut runner = push(fixture.world, plan(route, None));
    hurt(&mut runner, DamageTarget::Beacon(stake), 1_000_000, SEAT);
    play(&mut runner, 5, &mut Vec::new());
    let world = runner.world();
    let row = world.structures().row_of(sentry).expect("a ruin").index();
    assert_eq!(world.structures().seats()[row], SeatId::NEUTRAL.raw());
    assert!(nothing_stripped(world));
    let mut resumed = Runner::new(world_of(SEGMENT_MS)).expect("a runner");
    resumed.restore(&saved(world)).expect("the save restores");
}

fn saved(world: &World) -> Snapshot {
    let bytes = Snapshot::capture(world)
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    Snapshot::from_bytes(&bytes).expect("the save decodes")
}

/// A world with `plan` sealed, restored from `snapshot`: a plan is an input,
/// so whoever restores seals it again.
fn resume(snapshot: &Snapshot, plan: &Plan) -> Runner {
    let mut runner = Runner::new(world_of(SEGMENT_MS)).unwrap_or_else(|error| panic!("{error}"));
    assert!(runner.world_mut().seal_playbook(SEAT, plan.clone()));
    runner.restore(snapshot).expect("the save restores");
    runner
}

#[test]
fn a_world_saved_mid_work_and_after_a_strip_restores_to_the_same_chain() {
    let fixture = fixture();
    let (stake, sentry) = (fixture.stake, fixture.sentry);
    let sealed = plan(&fixture.strip_the_sentry(), Some(stake));
    let mut runner = push(fixture.world, sealed.clone());
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    let mut resumed = resume(&saved(runner.world()), &sealed);
    assert_eq!(resumed.world().state_hash(), runner.world().state_hash());
    for tick in 0..MACHINE + 20 {
        let one = runner.step().unwrap().map(|report| report.hash);
        let two = resumed.step().unwrap().map(|report| report.hash);
        assert_eq!(one, two, "tick {tick} after the restore");
        assert_eq!(runner.events(), resumed.events(), "tick {tick}");
        runner.clear_events();
        resumed.clear_events();
    }
    assert!(stripped(resumed.world(), sentry), "the work finishes");
    let again = resume(&saved(runner.world()), &sealed);
    assert!(stripped(again.world(), sentry), "the strip is saved");
    assert_eq!(again.world().state_hash(), runner.world().state_hash());
}

#[test]
fn a_strip_is_hashed_and_a_mend_takes_it_back() {
    let mut fixture = fixture();
    let keep = core(&fixture.world, ENEMY);
    let stake = fixture.stake;
    let world = &mut fixture.world;
    // The core's own basic rote, installed, so that the mend below leaves the
    // rote table as it found it.
    let mend = |world: &mut World| {
        for (beacon, machine) in [(stake, SENTRY), (stake, CANNON), (keep, Machine::Core)] {
            world
                .install_rote(beacon, machine, machine.stand_down())
                .expect("installs");
        }
    };
    mend(world);
    let before = world.state_hash();
    assert!(world.strip_directly(stake));
    let one = world.state_hash();
    assert!(world.strip_directly(keep));
    let two = world.state_hash();
    assert!(before != one && one != two && before != two);
    mend(world);
    assert!(nothing_stripped(world));
    assert_eq!(world.state_hash(), before);
}

#[test]
fn a_save_with_a_strip_no_run_could_have_made_is_refused() {
    let fixture = fixture();
    let world = fixture.world;
    let snapshot = saved(&world);
    let gun = world.structures().row_of(fixture.sentry).expect("a row");
    let gun = gun.index();
    let outer = world.beacons().row_of(fixture.stake).expect("a row");
    let outer = outer.index();
    let keep = world.beacons().row_of(core(&world, ENEMY)).expect("a row");
    let keep = keep.index();
    let restored = |change: &dyn Fn(&mut Snapshot)| {
        let mut changed = snapshot.clone();
        change(&mut changed);
        let mut runner =
            Runner::new(world_of(SEGMENT_MS)).unwrap_or_else(|error| panic!("{error}"));
        runner.restore(&changed)
    };
    assert!(restored(&|s| s.structure_stripped[gun] = 1).is_ok());
    assert!(restored(&|s| s.beacon_stripped[keep] = 1).is_ok());

    let refused = |change: &dyn Fn(&mut Snapshot), column: &'static str| {
        let answer = restored(change);
        assert!(
            matches!(answer, Err(SnapshotError::OutOfRange(named)) if named == column),
            "{answer:?}"
        );
    };
    refused(
        &|s| {
            s.structure_stripped[gun] = 1;
            s.structure_building[gun] = 1;
        },
        "structure_stripped",
    );
    refused(
        &|s| {
            s.structure_stripped[gun] = 1;
            s.structure_kind[gun] = StructureKind::Generator.id();
        },
        "structure_stripped",
    );
    // A ruin runs no rote.
    refused(
        &|s| {
            s.structure_stripped[gun] = 1;
            s.structure_seat[gun] = SeatId::NEUTRAL.raw();
        },
        "structure_stripped",
    );
    // Only a core has a gun of its own.
    refused(&|s| s.beacon_stripped[outer] = 1, "beacon_stripped");
    assert!(restored(&|s| s.structure_stripped[gun] = 2).is_err());
    assert!(restored(&|s| s.beacon_stripped[keep] = 2).is_err());
    assert!(restored(&|s| s.structure_stripped.clear()).is_err());
    assert!(restored(&|s| s.beacon_stripped.clear()).is_err());
}
