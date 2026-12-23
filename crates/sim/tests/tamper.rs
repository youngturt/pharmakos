// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tampering by hand (M6's `tamp0`; `docs/design/study.md`, section 3.5;
//! `gp.v1.TamperRow`): a commander walks to another seat's machine or its
//! Stake's key-core, pays the handshake, works for the act's own time and
//! strips it; a stripped gun runs its kind's basic rote until its own seat's
//! commander installs one for its kind there again or scans the Stake; and the
//! work breaks, with nothing applied, when the commander is hit, leaves reach
//! or withdraws, the target falls, or the Push ends. What is stripped is hashed state, carried
//! by the snapshot, and a restore refuses a strip no run could have made.
//!
//! And what the Stake's own seat makes of it (M6's `tamp1`; sections 3.4 and
//! 3.8): a hand it sees at work, or a strip its House's log finds, puts the
//! Stake in doubt, and only its own commander's scan ends that, taking longer
//! for each gun it has to mend.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_proto::json;
use pharmakos_sim::events::{Event, EventKind, HandReport, NewsLine};
use pharmakos_sim::holdfast::{FirstRound, Grade, Press};
use pharmakos_sim::interpreter::{Plan, PlanError, StepFailed, StepFailure, VisitState};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Hp};
use pharmakos_sim::news::{HAND_MARKED, NewsKind};
use pharmakos_sim::power::dark_load;
use pharmakos_sim::rote::{Machine, REACH_BASIC};
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::study::{Line, StakeBook, StakeRow};
use pharmakos_sim::tables::{
    BeaconId, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::tamper::{Broken, BrokenBy, Mark, ScanFound, Stripped};
use pharmakos_sim::voxels::{Material, VoxelEdit};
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
/// Stripping a Commissioned Stake, 40 000 ms, in ticks.
const COMMISSIONED: u32 = 800;
/// The segment every fixture runs.
const SEGMENT_MS: i32 = 120_000;

const SENTRY: Machine = Machine::Structure(StructureKind::Sentry);
const CANNON: Machine = Machine::Structure(StructureKind::Autocannon);

/// A route that stands still.
const STAND: &str = r#"{"label":"stand","hold":{"ms":60000},"on_fail":{"action":"SKIP"}}"#;

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world_of(segment_ms: i32) -> World {
    world_with(2, segment_ms)
}

fn world_with(seats: u32, segment_ms: i32) -> World {
    world_by(rules(), seats, segment_ms)
}

fn world_by(rules: RulesTable, seats: u32, segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats,
        rules,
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
    fixture_of(2, segment_ms)
}

fn fixture_of(seats: u32, segment_ms: i32) -> Fixture {
    fixture_by(world_with(seats, segment_ms))
}

fn fixture_by(mut world: World) -> Fixture {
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

/// The work broke: one line saying so and what broke it, the step failed
/// `tamper_broken`, and nothing is stripped.
fn assert_broken(runner: &Runner, feed: &[Event], stake: BeaconId, by: BrokenBy) {
    assert_eq!(failures(feed), vec![StepFailure::TamperBroken]);
    assert_told_broken(runner, feed, stake, by);
}

fn assert_told_broken(runner: &Runner, feed: &[Event], stake: BeaconId, by: BrokenBy) {
    let broken = of_kind(feed, EventKind::TamperBroken);
    assert_eq!(broken.len(), 1, "told once");
    assert_eq!(broken[0].seat, Some(SEAT));
    assert_eq!(broken[0].subject, AssetId::of_beacon(stake).ok());
    let said = Broken::of_value(broken[0].value).expect("a value this build wrote");
    assert!(said.left > 0, "some of the work was left");
    assert_eq!(said.by, Some(by));
    assert_eq!(runner.world().hand_at_work(SEAT), None, "no hand is left");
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

/// Put `stake`, vouched already, on the roll and join it by cable to a second
/// Stake on the roll, so that it is Commissioned in force.
fn join_to_a_second_stake(world: &mut World, stake: BeaconId) {
    let beside = ground(world, beacon_at(world, stake), 0, -14);
    let other = world
        .place_beacon_directly(ENEMY, beside, MandateKind::None, PRIORITY_NORMAL)
        .expect("a second beacon for seat 1");
    assert!(world.press_directly(other, Press::Vouch));
    for beacon in [stake, other] {
        assert!(world.press_directly(beacon, Press::Commission));
    }
    assert!(world.lay_cable_directly(ENEMY, stake, other));
}

#[test]
fn stripping_a_stake_strips_every_gun_homed_to_it_by_its_grade_when_the_work_starts() {
    for (grade, takes) in [
        (Grade::Unkeyed, UNKEYED),
        (Grade::Vouched, VOUCHED),
        (Grade::Commissioned, COMMISSIONED),
    ] {
        let mut fixture = fixture();
        let here = field(&fixture.world);
        let beside = ground(&fixture.world, here, 2, 0);
        stand(&mut fixture.world, beside);
        if grade != Grade::Unkeyed {
            assert!(fixture.world.press_directly(fixture.stake, Press::Vouch));
        }
        if grade == Grade::Commissioned {
            join_to_a_second_stake(&mut fixture.world, fixture.stake);
        }
        let (stake, sentry, cannon) = (fixture.stake, fixture.sentry, fixture.cannon);
        let mut runner = push(fixture.world, plan(&strip_stake(), Some(stake)));
        let mut feed = Vec::new();
        until_working(&mut runner, &mut feed);
        assert_eq!(runner.world().grade_in_force(stake), Some(grade));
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
            Some(grade.max(Grade::Vouched)),
            "a strip takes no grade"
        );
    }
}

/// The grid reads the rote a gun runs: a stood-down Sentry draws its idle draw
/// and a stripped one, whose basic rote fires, its whole draw.
#[test]
fn a_stripped_gun_draws_for_the_rote_it_runs() {
    let mut fixture = fixture();
    let row = rules()
        .message()
        .structures
        .and_then(|block| block.sentry)
        .expect("the Sentry's row");
    let armed = i32::try_from(row.draw_kw - row.idle_draw_kw.expect("an idle draw"))
        .expect("a draw in range");
    assert!(armed > 0);
    let load = |world: &World| dark_load(world, ENEMY).expect("the grid's read").draw.raw();
    fixture.world.set_dormant(fixture.stake, true);
    let before = load(&fixture.world);
    assert!(fixture.world.strip_directly(fixture.stake));
    assert_eq!(load(&fixture.world), before + armed);
}

/// A core's gun fires by the rote its seat installed there; stripped, it runs
/// its basic rote, which stands down.
#[test]
fn a_stripped_cores_gun_is_silent() {
    for strip in [false, true] {
        let mut world = world_of(SEGMENT_MS);
        let keep = core(&world, ENEMY);
        world
            .install_rote(keep, Machine::Core, &REACH_BASIC)
            .expect("installs");
        if strip {
            assert!(world.strip_directly(keep));
        }
        let at = beacon_at(&world, keep);
        let away = ground(&world, at, 0, 60);
        let home = world
            .place_beacon_directly(SEAT, away, MandateKind::None, PRIORITY_NORMAL)
            .expect("a beacon for seat 0");
        let from = ground(&world, at, -8, 9);
        let scout = world
            .field_unit(SEAT, home, UnitKind::Scout, from)
            .expect("a scout");
        let row = world.units().row_of(scout).expect("a scout's row");
        let to = ground(&world, at, 8, 9);
        let mut runner = push(world, plan(STAND, None));
        runner.world_mut().send_unit_directly(row.raw(), to);
        let mut feed = Vec::new();
        play(&mut runner, 60, &mut feed);
        let fired = of_kind(&feed, EventKind::FiredOnCard);
        assert_eq!(fired.is_empty(), strip, "stripped: {strip}");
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
    assert_broken(&runner, &feed, stake, BrokenBy::Hit);
    play(&mut runner, 300, &mut feed);
    assert!(nothing_stripped(runner.world()), "nothing lands later");
}

/// A hit its own drones heal before the next decision is a hit all the same.
#[test]
fn a_hit_healed_at_once_still_breaks_the_work() {
    let fixture = fixture();
    let stake = fixture.stake;
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    let before = commander_hp(runner.world());
    let commander = runner.world().commander_of(SEAT).expect("a commander");
    let enemy = runner.world().commander_of(ENEMY).expect("an enemy");
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Unit(commander),
            amount: Damage::new(8).expect("an amount"),
            source: AssetId::of_unit(enemy).ok(),
            by: ENEMY,
        })
        .expect("the damage queue has room");
    play(&mut runner, 1, &mut feed);
    assert!(commander_hp(runner.world()) < before);
    assert_eq!(stage(&runner), VisitState::Tampering, "between decisions");
    assert!(
        runner
            .world_mut()
            .set_unit_hp_directly(commander, Hp::new(before))
    );
    assert_eq!(commander_hp(runner.world()), before);
    play(&mut runner, 5, &mut feed);
    assert_broken(&runner, &feed, stake, BrokenBy::Hit);
}

/// Damage lands before the interpreter decides, so a hit on the tick the work
/// would end breaks it.
#[test]
fn a_hit_on_the_last_tick_breaks_the_work() {
    let fixture = fixture();
    let stake = fixture.stake;
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    let due = runner
        .world()
        .interpreter()
        .state(0)
        .expect("seat 0")
        .visit_due;
    let left = due - runner.world().tick().raw();
    play(&mut runner, left - 1, &mut feed);
    hit_the_commander(&mut runner, 1);
    play(&mut runner, 1, &mut feed);
    assert_eq!(runner.world().tick().raw(), due);
    assert_eq!(failures(&feed), vec![StepFailure::TamperBroken]);
    assert!(of_kind(&feed, EventKind::TamperDone).is_empty());
    assert!(nothing_stripped(runner.world()));
}

/// A rule that fires during a walk and works at a machine in reach stops the
/// walk: the commander stays for all of it.
#[test]
fn a_rule_that_starts_in_reach_stops_the_walk_under_way() {
    let fixture = fixture();
    let (stake, sentry) = (fixture.stake, fixture.sentry);
    let far = column(ground(&fixture.world, fixture.sentry_at, 40, 0));
    let route = format!(
        r#"{{"label":"leave","move":{{"to":{{"voxel":{{"x":{},"y":{},"z":1}}}}}},"on_fail":{{"action":"SKIP"}}}}"#,
        far[0], far[1]
    );
    let rule = format!(
        concat!(
            r#"{{"id":"now","when":{{"segment_elapsed":{{"ms":{{"op":"GE","value":250}}}}}},"#,
            r#""body":[{}],"resume":"END_ROUTE","cooldown_ms":60000,"max_fires":1}}"#
        ),
        fixture.strip_the_sentry()
    );
    let mut plan =
        Plan::compile(&playbook(&route, &rule), &rules()).unwrap_or_else(|error| panic!("{error}"));
    plan.pin_foreign(|_| Some(stake));
    let mut runner = push(fixture.world, plan);
    let mut feed = Vec::new();
    play(&mut runner, 300, &mut feed);
    assert!(failures(&feed).is_empty(), "{:?}", failures(&feed));
    assert!(stripped(runner.world(), sentry));
}

/// A seat whose last Stake falls is eliminated with its commander at work: the
/// work breaks on that tick, not when the Push ends.
#[test]
fn an_eliminated_seats_work_breaks_when_it_is_eliminated() {
    let fixture = fixture_of(3, SEGMENT_MS);
    let stake = fixture.stake;
    let route = fixture.strip_the_sentry();
    let keep = core(&fixture.world, SEAT);
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    feed.clear();
    hurt(&mut runner, DamageTarget::Beacon(keep), 1_000_000, ENEMY);
    play(&mut runner, 3, &mut feed);
    assert_eq!(of_kind(&feed, EventKind::SeatEliminated).len(), 1);
    assert_told_broken(&runner, &feed, stake, BrokenBy::Stopped);
    assert_eq!(stage(&runner), VisitState::NotStarted);
}

/// A hit the handshake withstood, then work that its seat's elimination ends
/// before the next decision: its orders stopped it, not the hit (a review's
/// finding).
#[test]
fn a_hit_in_the_handshake_is_no_cause_of_work_that_elimination_ends() {
    let fixture = fixture_of(3, SEGMENT_MS);
    let stake = fixture.stake;
    let route = fixture.strip_the_sentry();
    let keep = core(&fixture.world, SEAT);
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    for _ in 0..400 {
        if stage(&runner) == VisitState::Tampering {
            break;
        }
        if stage(&runner) == VisitState::TamperHandshake {
            hit_the_commander(&mut runner, 1);
        }
        play(&mut runner, 1, &mut feed);
    }
    assert_eq!(stage(&runner), VisitState::Tampering, "the work started");
    hurt(&mut runner, DamageTarget::Beacon(keep), 1_000_000, ENEMY);
    play(&mut runner, 2, &mut feed);
    assert_eq!(of_kind(&feed, EventKind::SeatEliminated).len(), 1);
    assert_told_broken(&runner, &feed, stake, BrokenBy::Stopped);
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
    assert_broken(&runner, &feed, stake, BrokenBy::OutOfReach);
}

/// What a client draws of a hand at work (`tamp4a`): the handshake, then the
/// work from its first tick, counting down to the strip; and nothing before
/// the commander is there or after it is done.
#[test]
fn a_hand_at_work_is_read_with_what_is_left_of_it() {
    let fixture = fixture();
    let (stake, sentry_at) = (fixture.stake, fixture.sentry_at);
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    assert_eq!(runner.world().hand_at_work(SEAT), None);
    let mut feed = Vec::new();
    let mut seen: Vec<(bool, u32)> = Vec::new();
    for _ in 0..400 {
        play(&mut runner, 1, &mut feed);
        let Some(hand) = runner.world().hand_at_work(SEAT) else {
            continue;
        };
        assert_eq!(hand.beacon, stake);
        assert_eq!(column(hand.at), column(sentry_at));
        assert_eq!(hand.strips, Stripped::Machine(StructureKind::Sentry));
        assert_eq!(runner.world().hand_at_work(ENEMY), None);
        seen.push((hand.working, hand.left));
    }
    let [done] = of_kind(&feed, EventKind::TamperDone)[..] else {
        panic!("told once");
    };
    let count = |working| seen.iter().filter(|(held, _)| *held == working).count();
    assert_eq!(count(false), usize::try_from(HANDSHAKE).expect("ticks"));
    assert_eq!(count(true), usize::try_from(MACHINE).expect("ticks"));
    for pair in seen.windows(2) {
        let [(before, left), (after, next)] = pair else {
            panic!("a pair");
        };
        assert!(
            (before == after && next + 1 == *left) || (!before && *after && *next == MACHINE),
            "{pair:?}"
        );
    }
    assert_eq!(seen.last(), Some(&(true, 1)), "done at {:?}", done.tick);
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
        assert_broken(&runner, &feed, stake, BrokenBy::TargetGone);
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
        assert_told_broken(&runner, &feed, stake, BrokenBy::Hit);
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
    assert_told_broken(&runner, &feed, stake, BrokenBy::Stopped);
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

/// Seat 0 has seen the Stake and its commander now stands out of sight of it,
/// with `STRIP_STAKE` sealed after `before` was done to the world.
fn seen_then_left(before: impl Fn(&mut Runner, BeaconId)) -> (Runner, BeaconId) {
    let mut fixture = fixture();
    let here = field(&fixture.world);
    let near = ground(&fixture.world, here, 6, 0);
    stand(&mut fixture.world, near);
    let stake = fixture.stake;
    let mut runner = push(fixture.world, plan(STAND, None));
    play(&mut runner, 10, &mut Vec::new());
    let away = ground(runner.world(), here, 18, 0);
    stand(runner.world_mut(), away);
    play(&mut runner, 5, &mut Vec::new());
    before(&mut runner, stake);
    let sealed = plan(&strip_stake(), Some(stake));
    assert!(runner.world_mut().seal_playbook(SEAT, sealed));
    runner.clear_events();
    (runner, stake)
}

fn fells_the_stake(runner: &mut Runner, stake: BeaconId) {
    hurt(runner, DamageTarget::Beacon(stake), 1_000_000, SEAT);
    play(runner, 5, &mut Vec::new());
    assert!(
        runner.world().beacons().row_of(stake).is_err(),
        "its row is freed"
    );
}

/// A Stake that fell out of its enemy's sight is walked to and found gone,
/// whether it fell before the plan was sealed or after: the step says nothing
/// from afar that it would not say of one still standing.
#[test]
fn a_stake_that_fell_is_walked_to_and_found_gone() {
    for before_the_seal in [true, false] {
        let (mut runner, stake) = seen_then_left(|runner, stake| {
            if before_the_seal {
                fells_the_stake(runner, stake);
            }
        });
        let here = field(runner.world());
        if !before_the_seal {
            hurt(&mut runner, DamageTarget::Beacon(stake), 1_000_000, SEAT);
        }
        let mut feed = Vec::new();
        play(&mut runner, 20, &mut feed);
        assert!(runner.world().beacons().row_of(stake).is_err());
        assert!(
            failures(&feed).is_empty(),
            "said from afar: {:?}",
            failures(&feed)
        );
        assert_eq!(goes_to(&feed), column(here));
        play(&mut runner, 600, &mut feed);
        assert_eq!(failures(&feed), vec![StepFailure::BeaconGone]);
    }
}

/// Reach is a straight line: a commander whose route passes the machine on the
/// far side of a wall, in reach, and runs on round the wall's end stays where it
/// came in reach.
#[test]
fn a_route_round_a_wall_stops_where_it_comes_in_reach() {
    let mut fixture = fixture();
    let (stake, sentry, sentry_at) = (fixture.stake, fixture.sentry, fixture.sentry_at);
    let start = ground(&fixture.world, sentry_at, 3, -12);
    stand(&mut fixture.world, start);
    let wall: Vec<[i32; 3]> = (-25..10)
        .flat_map(|dy| {
            let [x, y, z] = ground(&fixture.world, sentry_at, 2, dy).map(Fx::floor_voxels);
            (0..3).map(move |up| [x, y, z + up])
        })
        .collect();
    let route = format!(
        r#"{{"label":"wait","hold":{{"ms":2000}},"on_fail":{{"action":"SKIP"}}}},{}"#,
        fixture.strip_the_sentry()
    );
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    for at in wall {
        runner
            .world_mut()
            .request_voxel_edit(VoxelEdit::Set {
                at,
                material: Material::STONE,
                by: None,
            })
            .expect("filed");
    }
    let mut feed = Vec::new();
    play(&mut runner, 800, &mut feed);
    assert!(failures(&feed).is_empty(), "{:?}", failures(&feed));
    assert!(stripped(runner.world(), sentry));
}

/// An unfogged match names a Stake its seat never sighted: it is walked to
/// where it stands.
#[test]
fn a_standing_stake_its_seat_never_sighted_is_walked_to() {
    let mut fixture = fixture();
    let here = field(&fixture.world);
    let away = ground(&fixture.world, here, 40, 0);
    stand(&mut fixture.world, away);
    let sealed = plan(&strip_stake(), Some(fixture.stake));
    let mut runner = push(fixture.world, sealed);
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    assert!(failures(&feed).is_empty(), "{:?}", failures(&feed));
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

// --- Doubt and the scan (M6's `tamp1`). ---------------------------------------

/// A scan of a Stake with nothing stripped, 3 000 ms, in ticks.
const SCAN: u32 = 60;
/// What each stripped gun adds to a scan, 2 000 ms, in ticks.
const PER_GUN: u32 = 40;

fn in_doubt(world: &World, stake: BeaconId) -> bool {
    let row = world.beacons().row_of(stake).expect("a beacon");
    world.beacons().in_doubt()[row.index()]
}

fn marks(feed: &[Event]) -> Vec<Mark> {
    of_kind(feed, EventKind::MarkedAgainst)
        .iter()
        .map(|event| Mark::of_value(event.value).expect("a mark"))
        .collect()
}

fn scans(feed: &[Event]) -> Vec<ScanFound> {
    of_kind(feed, EventKind::StakeScanned)
        .iter()
        .map(|event| ScanFound::of_value(event.value).expect("a scan"))
        .collect()
}

/// A judgement House at the fixture's Stake, six columns south of it, and the
/// Stake vouched by its own commander's hand, so it studies.
fn with_a_house(world: &mut World, stake: BeaconId) -> StructureId {
    world.press_directly(stake, Press::Vouch);
    let at = ground(world, beacon_at(world, stake), 0, -6);
    world
        .raise_house(ENEMY, stake, at, Line::Judgement)
        .expect("a House")
}

/// The proof on the fixture's bench: kept, then loose.
fn proof(world: &World, stake: BeaconId) -> (u64, u64) {
    world
        .study()
        .bench(ENEMY.raw(), stake.raw(), Line::Judgement)
        .map_or((0, 0), |bench| (bench.kept, bench.loose))
}

fn stake_row(world: &World, stake: BeaconId) -> StakeRow {
    *world
        .study()
        .stake(ENEMY.raw(), stake.raw())
        .expect("the Stake keeps a row")
}

/// The fixture's world in a Push nobody sealed an order for.
fn quiet(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner.clear_events();
    assert!(runner.begin_push().unwrap());
    runner
}

#[test]
fn a_hand_seen_at_work_puts_the_stake_in_doubt_once() {
    let fixture = fixture();
    let (stake, sentry_at) = (fixture.stake, fixture.sentry_at);
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    while stage(&runner) != VisitState::Tampering {
        assert!(!in_doubt(runner.world(), stake), "no mark before the work");
        assert!(marks(&feed).is_empty());
        play(&mut runner, 1, &mut feed);
    }
    let seen = Mark::HandSeen {
        by: SEAT,
        machine: Some(StructureKind::Sentry),
    };
    assert!(in_doubt(runner.world(), stake), "on the work's first tick");
    play(&mut runner, MACHINE + 20, &mut feed);
    assert_eq!(marks(&feed), vec![seen], "one mark, not one a tick");
    let told = of_kind(&feed, EventKind::MarkedAgainst)[0];
    assert_eq!(told.seat, Some(ENEMY), "the Stake's own seat is told");
    assert_eq!(told.subject, AssetId::of_beacon(stake).ok());
    let at = told.at.expect("a place").to_array();
    assert_eq!(column(at), column(sentry_at), "where the hand works");
    assert_eq!(of_kind(&feed, EventKind::TamperDone).len(), 1);
}

#[test]
fn a_hand_at_the_key_core_is_named_so_and_broken_work_is_still_a_mark() {
    let mut fixture = fixture();
    let beside = ground(
        &fixture.world,
        beacon_at(&fixture.world, fixture.stake),
        2,
        0,
    );
    stand(&mut fixture.world, beside);
    let mut runner = push(fixture.world, plan(&strip_stake(), Some(fixture.stake)));
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    hit_the_commander(&mut runner, 1);
    play(&mut runner, 10, &mut feed);
    assert_broken(&runner, &feed, fixture.stake, BrokenBy::Hit);
    let seen = Mark::HandSeen {
        by: SEAT,
        machine: None,
    };
    assert_eq!(marks(&feed), vec![seen]);
    assert!(in_doubt(runner.world(), fixture.stake));
}

#[test]
fn a_commander_that_only_stands_by_is_no_mark() {
    let fixture = fixture();
    let mut runner = push(fixture.world, plan(STAND, None));
    let mut feed = Vec::new();
    play(&mut runner, 200, &mut feed);
    assert!(marks(&feed).is_empty());
    assert!(!in_doubt(runner.world(), fixture.stake));
}

/// Seat 1's Stake in the field and a Sentry of its that sees one voxel, far
/// outside every other sensor of its seat's, with seat 0's commander beside it
/// at the start of a Push, ordered to strip it.
struct Blind {
    runner: Runner,
    stake: BeaconId,
    gun: StructureId,
    /// Where the Sentry stands.
    at: [Fx; 3],
}

fn a_gun_out_of_sight() -> Blind {
    let mut message = rules().message().clone();
    let structures = message.structures.as_mut().expect("the structures block");
    let sentry = structures.sentry.as_mut().expect("the Sentry's rows");
    sentry.vision_radius_voxels = 1;
    let rules = RulesTable::from_message(&message).unwrap_or_else(|error| panic!("{error}"));
    let mut world = world_by(rules, 2, SEGMENT_MS);
    let here = field(&world);
    let stake = world
        .place_beacon_directly(ENEMY, here, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon for seat 1");
    let out = i32::from(world.rules().sphere_radius_voxels()) + 10;
    // Clear of the line from the Stake to its seat's core, where a cable runs.
    let at = ground(&world, here, out, 0);
    let gun = world
        .raise_structure(ENEMY, stake, StructureKind::Sentry, at)
        .expect("a Sentry");
    world
        .install_rote(stake, SENTRY, SENTRY.stand_down())
        .expect("the stand-down rote installs");
    let beside = ground(&world, at, 3, 0);
    stand(&mut world, beside);
    Blind {
        runner: push(world, plan(&strip_at(column(at)), Some(stake))),
        stake,
        gun,
        at,
    }
}

/// A hand nobody sees is no mark: the strip is done, and told to nobody but the
/// commander's own seat.
#[test]
fn a_hand_no_sensor_of_the_seats_sees_is_no_mark() {
    let Blind {
        mut runner,
        stake,
        gun,
        ..
    } = a_gun_out_of_sight();
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    play(&mut runner, MACHINE + 20, &mut feed);
    assert!(stripped(runner.world(), gun), "{:?}", failures(&feed));
    assert!(marks(&feed).is_empty());
    assert!(!in_doubt(runner.world(), stake));
}

/// Play `ticks` ticks with `unit` put back at `at` before each.
fn hold(runner: &mut Runner, (unit, at): (UnitId, [Fx; 3]), ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        assert!(runner.world_mut().place_unit_directly(unit, at), "put");
        play(runner, 1, feed);
    }
}

/// The hand [`Blind`]'s commander is, seen by a scout of seat 1's alone, which
/// is still in the field.
fn seen_by_a_scout(blind: &mut Blind, feed: &mut Vec<Event>) -> UnitId {
    let (runner, stake) = (&mut blind.runner, blind.stake);
    let out = ground(runner.world(), blind.at, 0, 6);
    let scout = runner
        .world_mut()
        .field_unit(ENEMY, stake, UnitKind::Scout, out)
        .expect("a scout");
    while stage(runner) != VisitState::Tampering {
        hold(runner, (scout, out), 1, feed);
    }
    hold(runner, (scout, out), MACHINE + 20, feed);
    let news = runner.world().unit_news(scout);
    assert_eq!(news.len(), 1, "it saw the hand: {news:?}");
    assert_eq!(
        (news[0].kind, news[0].actor),
        (NewsKind::HandSeen, SEAT.raw())
    );
    scout
}

/// Decided (`sensing.md`, section 6): a hand seen by a scout in the field alone
/// puts its Stake in doubt when the scout is home and tells it, and not before;
/// the mark says how long it was carried.
#[test]
fn a_hand_only_a_scout_saw_marks_the_stake_when_the_scout_is_home() {
    let mut blind = a_gun_out_of_sight();
    let mut feed = Vec::new();
    let scout = seen_by_a_scout(&mut blind, &mut feed);
    let Blind {
        mut runner,
        stake,
        at,
        ..
    } = blind;
    assert!(marks(&feed).is_empty(), "not while the scout is out");
    assert!(!in_doubt(runner.world(), stake));
    let seen = runner.world().unit_news(scout)[0].seen;
    let home = beacon_at(runner.world(), stake);
    hold(&mut runner, (scout, home), 12, &mut feed);
    assert!(in_doubt(runner.world(), stake));
    let hand = Mark::HandSeen {
        by: SEAT,
        machine: Some(StructureKind::Sentry),
    };
    assert_eq!(marks(&feed), vec![hand]);
    let told = of_kind(&feed, EventKind::MarkedAgainst)[0];
    assert_eq!(
        told.at.map(|at| column(at.to_array())),
        Some(column(at)),
        "where the hand worked"
    );
    assert_eq!(told.told_at, Some(stake));
    assert_eq!(
        Mark::carried_ms(told.value),
        Some((told.tick.raw() - seen) * 50),
        "how long it was carried"
    );
    assert!(
        of_kind(&feed, EventKind::HandReported).is_empty(),
        "the mark says it"
    );
}

/// Decided (`sensing.md`, section 6): word of a hand from before the Stake's
/// last scan makes no mark: the scan mended what it left. The seat is told of
/// the hand all the same once the word reaches it.
#[test]
fn a_hand_from_before_the_last_scan_makes_no_mark() {
    let mut blind = a_gun_out_of_sight();
    let mut feed = Vec::new();
    let scout = seen_by_a_scout(&mut blind, &mut feed);
    let Blind {
        mut runner, stake, ..
    } = blind;
    runner.world_mut().scan_directly(stake);
    let home = beacon_at(runner.world(), stake);
    hold(&mut runner, (scout, home), 12, &mut feed);
    assert!(marks(&feed).is_empty());
    assert!(!in_doubt(runner.world(), stake));
    let known = runner.world().beacon_news(stake);
    assert_eq!(known.len(), 1, "its group knows of the hand");
    let core = core(runner.world(), ENEMY);
    assert!(runner.world_mut().lay_cable_directly(ENEMY, core, stake));
    play(&mut runner, 200, &mut feed);
    let told = of_kind(&feed, EventKind::HandReported);
    assert_eq!(told.len(), 1, "told by the join: {told:?}");
    assert_eq!(told[0].subject, AssetId::of_beacon(stake).ok());
    let line = NewsLine::of_value(told[0].value).expect("a line's value");
    assert_eq!(
        HandReport::of_detail(line.detail),
        Some(HandReport {
            by: SEAT,
            machine: Some(StructureKind::Sentry)
        })
    );
    assert!(marks(&feed).is_empty(), "and marks nothing still");
    assert!(!in_doubt(runner.world(), stake));
}

/// Join the fixture's `stake` to its seat's core by way of a second Stake, clear
/// of the autocannon, which stands on the straight run.
fn join_to_the_core(world: &mut World, stake: BeaconId) {
    let aside = ground(world, beacon_at(world, stake), -12, 0);
    let by = world
        .place_beacon_directly(ENEMY, aside, MandateKind::None, PRIORITY_NORMAL)
        .expect("a second beacon for seat 1");
    let home = core(world, ENEMY);
    for [near, far] in [[stake, by], [home, by]] {
        assert!(world.lay_cable_directly(ENEMY, near, far));
    }
}

/// Decided (`sensing.md`, section 6): a Stake is marked once while it is in
/// doubt, and its seat is told all the same of a hand its sensors see there
/// when something else put it in doubt.
#[test]
fn a_hand_seen_at_a_stake_in_doubt_already_is_told_and_marks_nothing() {
    for doubted in [false, true] {
        let mut fixture = fixture();
        let stake = fixture.stake;
        if doubted {
            assert!(fixture.world.doubt_directly(stake));
        }
        let route = fixture.strip_the_sentry();
        let mut runner = push(fixture.world, plan(&route, Some(stake)));
        let mut feed = Vec::new();
        until_working(&mut runner, &mut feed);
        play(&mut runner, MACHINE + 20, &mut feed);
        assert_eq!(marks(&feed).len(), usize::from(!doubted));
        let known = runner.world().beacon_news(stake);
        assert_eq!(known.len(), 1, "its group knows of the hand");
        assert_eq!(
            known[0].detail & HAND_MARKED != 0,
            !doubted,
            "marked for it, or not"
        );
        join_to_the_core(runner.world_mut(), stake);
        play(&mut runner, 20, &mut feed);
        let told = of_kind(&feed, EventKind::HandReported);
        assert_eq!(told.len(), usize::from(doubted), "{told:?}");
        assert_eq!(marks(&feed).len(), usize::from(!doubted));
    }
}

/// The same of a Stake in touch, whose sensors tell its seat: one line for the
/// hand, as it is seen.
#[test]
fn a_hand_seen_at_a_doubted_stake_in_touch_is_told_at_once_and_once() {
    let mut fixture = fixture();
    let stake = fixture.stake;
    join_to_the_core(&mut fixture.world, stake);
    assert!(fixture.world.doubt_directly(stake));
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    assert_eq!(of_kind(&feed, EventKind::HandReported).len(), 1, "at once");
    play(&mut runner, MACHINE + 20, &mut feed);
    let told = of_kind(&feed, EventKind::HandReported);
    assert_eq!(told.len(), 1, "once: {told:?}");
    let line = NewsLine::of_value(told[0].value).expect("a line's value");
    assert_eq!(line.carried_ms, 0, "nobody carried it");
    assert!(marks(&feed).is_empty());
}

#[test]
fn a_strip_nobody_saw_is_found_by_the_house_alone_and_once() {
    let mut blind = fixture();
    assert!(blind.world.strip_directly(blind.stake));
    let mut runner = quiet(blind.world);
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    assert!(marks(&feed).is_empty(), "no House keeps a log there");
    assert!(!in_doubt(runner.world(), blind.stake));

    let mut fixture = fixture();
    with_a_house(&mut fixture.world, fixture.stake);
    let mut runner = quiet(fixture.world);
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    assert!(marks(&feed).is_empty(), "every gun runs its install");
    assert!(runner.world_mut().strip_directly(fixture.stake));
    play(&mut runner, 10, &mut feed);
    let found = Mark::LogAnomaly {
        machine: Some(StructureKind::Sentry),
    };
    assert_eq!(marks(&feed), vec![found], "the first gun in row order");
    assert!(in_doubt(runner.world(), fixture.stake));
}

/// The House records nothing while its Stake is dark, and finds the strip the
/// tick it is lit again.
#[test]
fn a_dark_house_finds_the_strip_when_it_is_lit_again() {
    let mut message = rules().message().clone();
    let power = message.power.as_mut().expect("the power block");
    power.core_surplus_kw = 40;
    power.map_ceiling_kw = 250;
    let structures = message.structures.as_mut().expect("the structures block");
    let post = structures.survey_post.as_mut().expect("the post's rows");
    post.draw_kw = 60;
    let rules = RulesTable::from_message(&message).unwrap_or_else(|error| panic!("{error}"));
    let mut fixture = fixture_by(world_by(rules, 2, SEGMENT_MS));
    let stake = fixture.stake;
    with_a_house(&mut fixture.world, stake);
    let dark = |runner: &Runner| {
        let beacons = runner.world().beacons();
        beacons.dormant()[beacons.row_of(stake).expect("a beacon").index()]
    };
    let at = ground(&fixture.world, beacon_at(&fixture.world, stake), -12, 0);
    let mut runner = quiet(fixture.world);
    let mut feed = Vec::new();
    play(&mut runner, 5, &mut feed);
    assert!(!dark(&runner));
    let heavy = runner
        .world_mut()
        .raise_structure(ENEMY, stake, StructureKind::SurveyPost, at)
        .expect("a post");
    play(&mut runner, 5, &mut feed);
    assert!(dark(&runner), "the post's load darkens its Stake");
    assert!(runner.world_mut().strip_directly(stake));
    play(&mut runner, 20, &mut feed);
    assert!(marks(&feed).is_empty(), "a dark House records nothing");
    assert!(!in_doubt(runner.world(), stake));
    hurt(&mut runner, DamageTarget::Structure(heavy), 100_000, ENEMY);
    play(&mut runner, 5, &mut feed);
    assert!(!dark(&runner), "the load is gone");
    assert_eq!(marks(&feed).len(), 1);
    assert!(in_doubt(runner.world(), stake));
}

/// A core's own gun is found and mended as a Stake's guns are, and named as the
/// core's.
#[test]
fn a_cores_own_gun_is_found_and_mended() {
    let mut world = world_of(SEGMENT_MS);
    let keep = core(&world, ENEMY);
    world
        .install_rote(keep, Machine::Core, &REACH_BASIC)
        .expect("installs");
    with_a_house(&mut world, keep);
    assert!(world.strip_directly(keep));
    let mut runner = quiet(world);
    let mut feed = Vec::new();
    play(&mut runner, 5, &mut feed);
    assert_eq!(marks(&feed), vec![Mark::LogAnomaly { machine: None }]);
    runner.world_mut().scan_directly(keep);
    play(&mut runner, 5, &mut feed);
    assert!(nothing_stripped(runner.world()));
    assert!(!in_doubt(runner.world(), keep));
    assert_eq!(
        scans(&feed),
        vec![ScanFound {
            core: true,
            doubt: true,
            ..ScanFound::default()
        }]
    );
}

/// A gun that falls under the hand at it leaves no hand to see: until the work
/// breaks at the commander's next decision, nothing is said of the key-core,
/// where it never was.
#[test]
fn a_hand_at_a_gun_that_has_fallen_is_no_mark() {
    let fixture = fixture();
    let (stake, sentry) = (fixture.stake, fixture.sentry);
    let route = fixture.strip_the_sentry();
    let mut runner = push(fixture.world, plan(&route, Some(stake)));
    let mut feed = Vec::new();
    until_working(&mut runner, &mut feed);
    assert_eq!(marks(&feed).len(), 1);
    hurt(&mut runner, DamageTarget::Structure(sentry), 100_000, ENEMY);
    runner.world_mut().scan_directly(stake);
    play(&mut runner, 1, &mut feed);
    assert_eq!(stage(&runner), VisitState::Tampering, "not broken yet");
    play(&mut runner, 10, &mut feed);
    assert_told_broken(&runner, &feed, stake, BrokenBy::TargetGone);
    assert_eq!(marks(&feed).len(), 1, "and no second mark");
    assert!(!in_doubt(runner.world(), stake));
}

/// An install by hand mends a gun and ends no doubt: the scan still finds it,
/// and restarts the run for the doubt alone.
#[test]
fn an_install_mends_and_leaves_the_doubt_to_a_scan() {
    let mut fixture = fixture();
    let stake = fixture.stake;
    with_a_house(&mut fixture.world, stake);
    let mut runner = quiet(fixture.world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert!(runner.world_mut().strip_directly(stake));
    play(&mut runner, 5, &mut feed);
    for machine in [SENTRY, CANNON] {
        runner
            .world_mut()
            .install_rote(stake, machine, machine.stand_down())
            .expect("the stand-down rote installs");
    }
    play(&mut runner, 5, &mut feed);
    assert!(nothing_stripped(runner.world()));
    assert!(in_doubt(runner.world(), stake));
    runner.world_mut().scan_directly(stake);
    play(&mut runner, 1, &mut feed);
    let found = ScanFound {
        doubt: true,
        ..ScanFound::default()
    };
    assert_eq!(scans(&feed), vec![found]);
    assert_eq!(stake_row(runner.world(), stake).run, 1);
}

/// The owner's scan and an enemy's strip that end in one decision, the owner
/// deciding first: the scan ends the doubt, and the strip that lands after it
/// marks the Stake again, so no gun is left stripped at a Stake told clean.
#[test]
fn a_strip_that_lands_after_the_scan_in_one_decision_is_marked_again() {
    let met = |wait_ms: u32| {
        let mut world = world_of(SEGMENT_MS);
        let here = field(&world);
        // Seat 0's Stake, which decides before seat 1's commander.
        let stake = world
            .place_beacon_directly(SEAT, here, MandateKind::None, PRIORITY_NORMAL)
            .expect("a beacon for seat 0");
        let at = ground(&world, here, 12, 0);
        let sentry = world
            .raise_structure(SEAT, stake, StructureKind::Sentry, at)
            .expect("a Sentry");
        world
            .install_rote(stake, SENTRY, SENTRY.stand_down())
            .expect("the stand-down rote installs");
        let beside = ground(&world, here, 0, -2);
        stand(&mut world, beside);
        let hand = world.commander_of(ENEMY).expect("seat 1's commander");
        let at_the_gun = ground(&world, at, 2, 0);
        assert!(world.place_unit_directly(hand, at_the_gun));
        let scan = format!(
            r#"{{"label":"wait","hold":{{"ms":{wait_ms}}},"on_fail":{{"action":"SKIP"}}}},{{"label":"look","interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{{"press":{{"kind":"SCAN"}}}}]}},"timeout_ms":60000,"on_fail":{{"action":"SKIP"}}}}"#
        );
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        for (seat, orders) in [
            (SEAT, plan(&scan, None)),
            (ENEMY, plan(&strip_at(column(at)), Some(stake))),
        ] {
            runner
                .seal_playbook(seat, orders)
                .expect("a Lull takes a seal");
        }
        runner.clear_events();
        assert!(runner.begin_push().unwrap());
        for _ in 0..400 {
            let mut feed = Vec::new();
            play(&mut runner, 1, &mut feed);
            let scanned = !scans(&feed).is_empty();
            let done = !of_kind(&feed, EventKind::TamperDone).is_empty();
            if scanned && done {
                assert!(scans(&feed)[0].doubt, "the hand was seen at its work");
                assert_eq!(marks(&feed).len(), 1, "marked again");
                assert!(stripped(runner.world(), sentry));
                assert!(in_doubt(runner.world(), stake));
                return true;
            }
            if scanned || done {
                return false;
            }
        }
        panic!("neither ended");
    };
    assert!(
        (1..40).any(|step| met(step * 250)),
        "some wait ends both in one decision"
    );
}

#[test]
fn a_strip_that_changed_nothing_a_gun_runs_is_no_anomaly() {
    // The Sentry's install is its basic rote and the autocannon has none.
    let mut world = world_of(SEGMENT_MS);
    let here = field(&world);
    let stake = world
        .place_beacon_directly(ENEMY, here, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon for seat 1");
    for (kind, dx) in [
        (StructureKind::Sentry, 12),
        (StructureKind::Autocannon, -12),
    ] {
        let at = ground(&world, here, dx, 0);
        world
            .raise_structure(ENEMY, stake, kind, at)
            .expect("a gun");
    }
    world
        .install_rote(stake, SENTRY, SENTRY.basic())
        .expect("the basic rote installs");
    with_a_house(&mut world, stake);
    assert!(world.strip_directly(stake));
    let mut runner = quiet(world);
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    assert!(marks(&feed).is_empty());
    assert!(!in_doubt(runner.world(), stake));
}

#[test]
fn doubt_stops_the_study_and_voids_only_the_loose_proof() {
    let mut fixture = fixture();
    let stake = fixture.stake;
    with_a_house(&mut fixture.world, stake);
    let mut runner = quiet(fixture.world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    runner.world_mut().scan_directly(stake);
    play(&mut runner, 20, &mut feed);
    let (kept, loose) = proof(runner.world(), stake);
    assert!(kept > 0, "the countersign's");
    assert!(loose > 0, "the log's since");
    let run = stake_row(runner.world(), stake).run;
    assert!(runner.world_mut().strip_directly(stake));
    play(&mut runner, 50, &mut feed);
    assert_eq!(proof(runner.world(), stake), (kept, 0));
    let row = stake_row(runner.world(), stake);
    assert_eq!(row.run, run, "the run waits");
    assert!(row.has(StakeRow::BOOK_MARKED));
    let told = runner.world().stake_study(stake).expect("a bench");
    assert_eq!(told.book, StakeBook::Marked);
    assert!(!told.standing.online());
    // The grade is not touched: doubt is no sentence on the Stake's trust.
    assert_eq!(runner.world().grade_in_force(stake), Some(Grade::Vouched));
}

#[test]
fn a_scan_mends_what_it_finds_ends_the_doubt_and_restarts_the_run() {
    let mut fixture = fixture();
    let (stake, sentry, cannon) = (fixture.stake, fixture.sentry, fixture.cannon);
    with_a_house(&mut fixture.world, stake);
    let mut runner = quiet(fixture.world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert!(runner.world_mut().strip_directly(stake));
    play(&mut runner, 5, &mut feed);
    let kept = proof(runner.world(), stake).0;
    runner.world_mut().scan_directly(stake);
    play(&mut runner, 1, &mut feed);
    let world = runner.world();
    assert!(nothing_stripped(world) && !in_doubt(world, stake));
    for (gun, machine) in [(sentry, SENTRY), (cannon, CANNON)] {
        assert!(!stripped(world, gun));
        assert_eq!(
            world.rotes().installed(stake, machine).count(),
            machine.stand_down().len(),
            "what the Stake installed stands"
        );
    }
    assert_eq!(
        scans(&feed),
        vec![ScanFound {
            sentries: 1,
            autocannons: 1,
            doubt: true,
            ..ScanFound::default()
        }]
    );
    let told = of_kind(&feed, EventKind::StakeScanned)[0];
    assert_eq!(told.seat, Some(ENEMY));
    assert_eq!(told.subject, AssetId::of_beacon(stake).ok());
    assert!(
        of_kind(&feed, EventKind::StakeCountersigned).is_empty(),
        "a scan that found something is no countersign"
    );
    assert_eq!(stake_row(world, stake).run, 1, "online again, from nought");
    assert_eq!(proof(world, stake), (kept, 1));
    play(&mut runner, 5, &mut feed);
    assert_eq!(marks(&feed).len(), 1, "and no mark is made again");
}

#[test]
fn a_scan_that_finds_nothing_says_so_and_leaves_the_run() {
    let mut fixture = fixture();
    let stake = fixture.stake;
    with_a_house(&mut fixture.world, stake);
    let mut runner = quiet(fixture.world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    runner.world_mut().scan_directly(stake);
    play(&mut runner, 1, &mut feed);
    assert_eq!(scans(&feed), vec![ScanFound::default()]);
    assert_eq!(of_kind(&feed, EventKind::StakeCountersigned).len(), 1);
    assert_eq!(stake_row(runner.world(), stake).run, 21);
}

/// A Push in which a Stake was in doubt pays it no clean book, though a scan
/// ended the doubt and it studied before and after; and doubt outlasts a
/// settlement, marking the next Push's book too.
#[test]
fn a_doubt_costs_the_pushs_clean_book_and_outlasts_the_settlement() {
    let played = |doubt: bool, scan: bool| {
        let mut fixture = fixture_in(30_000);
        let stake = fixture.stake;
        with_a_house(&mut fixture.world, stake);
        let mut runner = quiet(fixture.world);
        let mut feed = Vec::new();
        play(&mut runner, 20, &mut feed);
        if doubt {
            assert!(runner.world_mut().strip_directly(stake));
        }
        play(&mut runner, 20, &mut feed);
        if scan {
            runner.world_mut().scan_directly(stake);
        }
        for _ in 0..=600 {
            let report = runner.step().unwrap_or_else(|error| panic!("{error}"));
            feed.extend_from_slice(runner.events());
            runner.clear_events();
            if report.is_none() {
                return (runner, stake, feed);
            }
        }
        panic!("the segment never ended");
    };
    let books = |feed: &[Event]| of_kind(feed, EventKind::BookClean).len();
    assert_eq!(books(&played(false, false).2), 1);
    let (runner, stake, feed) = played(true, true);
    assert_eq!(books(&feed), 0);
    assert!(!in_doubt(runner.world(), stake));
    let (mut runner, stake, feed) = played(true, false);
    assert_eq!(books(&feed), 0);
    assert!(in_doubt(runner.world(), stake));
    assert!(!stake_row(runner.world(), stake).has(StakeRow::BOOK_MARKED));
    assert_eq!(runner.end_recap(), Ok(true), "the recap ends");
    assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    assert!(stake_row(runner.world(), stake).has(StakeRow::BOOK_MARKED));
    assert!(marks(&feed).is_empty(), "the same doubt, told once");
}

/// The scan a commander makes in a visit takes the base, and as much again for
/// each gun it finds stripped, read as the row starts: a gun stripped while the
/// commander stands there is mended at no more time, and a match saved and
/// restored in the middle of it ends on the same tick.
#[test]
fn a_scans_length_is_read_at_its_first_tick_from_what_it_will_mend() {
    let committed_after = |guns: usize, late: Option<u32>, save: Option<u32>| {
        let Fixture {
            mut world,
            stake,
            cannon,
            ..
        } = fixture();
        let commander = world.commander_of(ENEMY).expect("seat 1's commander");
        let beside = ground(&world, beacon_at(&world, stake), 2, 0);
        assert!(world.place_unit_directly(commander, beside));
        // Seat 0's stands far off: it is no part of this.
        let away = beacon_at(&world, core(&world, SEAT));
        let away = ground(&world, away, 3, 0);
        stand(&mut world, away);
        if guns > 0 {
            assert!(world.strip_directly(stake));
        }
        if guns == 1 {
            // The autocannon's own install mends it, and leaves the Sentry.
            world
                .install_rote(stake, CANNON, CANNON.stand_down())
                .expect("the stand-down rote installs");
            assert!(!stripped(&world, cannon));
        }
        // The Stake is the second seat 1 ever placed.
        let route = r#"{"label":"look","interface":{"beacon":{"beacon_id":"b_01"},"rows":[{"press":{"kind":"SCAN"}}]},"timeout_ms":60000,"on_fail":{"action":"SKIP"}}"#;
        let plan = Plan::compile(&playbook(route, ""), &rules()).expect("compiles");
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        runner
            .seal_playbook(ENEMY, plan.clone())
            .expect("a Lull takes a seal");
        runner.clear_events();
        assert!(runner.begin_push().unwrap());
        let mut feed = Vec::new();
        for tick in 0..400_u32 {
            if late == Some(tick) {
                assert!(runner.world_mut().strip_directly(stake));
            }
            if save == Some(tick) {
                let file = saved(runner.world());
                runner =
                    Runner::new(world_of(SEGMENT_MS)).unwrap_or_else(|error| panic!("{error}"));
                assert!(runner.world_mut().seal_playbook(ENEMY, plan.clone()));
                runner.restore(&file).expect("the save restores");
            }
            play(&mut runner, 1, &mut feed);
            if let Some(found) = scans(&feed).first() {
                let mended = if late.is_some() { 2 } else { guns };
                assert_eq!(usize::try_from(found.stripped()).unwrap(), mended);
                assert!(nothing_stripped(runner.world()));
                return tick;
            }
        }
        panic!("no scan: {:?}", failures(&feed));
    };
    let quiet = committed_after(0, None, None);
    assert!(quiet >= HANDSHAKE + SCAN);
    assert_eq!(committed_after(1, None, None), quiet + PER_GUN);
    let both = quiet + 2 * PER_GUN;
    assert_eq!(committed_after(2, None, None), both);
    // Ten ticks before the end is in the middle of the scan.
    assert_eq!(committed_after(0, Some(quiet - 10), None), quiet);
    assert_eq!(committed_after(2, None, Some(both - 10)), both);
}

#[test]
fn a_world_saved_in_doubt_restores_to_the_same_chain_and_an_impossible_doubt_is_refused() {
    let mut fixture = fixture();
    let stake = fixture.stake;
    with_a_house(&mut fixture.world, stake);
    let still = plan(STAND, None);
    let mut runner = push(fixture.world, still.clone());
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert!(runner.world_mut().strip_directly(stake));
    play(&mut runner, 5, &mut feed);
    let snapshot = saved(runner.world());
    let mut restored = resume(&snapshot, &still);
    assert!(in_doubt(restored.world(), stake));
    let mut other = Vec::new();
    play(&mut runner, 40, &mut feed);
    play(&mut restored, 40, &mut other);
    assert_eq!(
        runner.world().state_hash(),
        restored.world().state_hash(),
        "the same chain"
    );

    let refused = |spoil: &dyn Fn(&mut Snapshot)| {
        let mut file = snapshot.clone();
        spoil(&mut file);
        Runner::new(world_of(SEGMENT_MS))
            .unwrap_or_else(|error| panic!("{error}"))
            .restore(&file)
            .expect_err("an impossible doubt is refused")
    };
    let row = runner.world().beacons().row_of(stake).expect("a row");
    let row = row.index();
    let name = SnapshotError::OutOfRange("beacon_in_doubt");
    assert!(matches!(
        refused(&|file| file.beacon_in_doubt[row] = 2),
        SnapshotError::Ragged("beacon_in_doubt")
    ));
    // Loose proof on a bench the doubt voided.
    assert_eq!(refused(&|file| file.study_bench[0].4 = 1), name);
    assert!(matches!(
        refused(&|file| file.beacon_in_doubt.push(0)),
        SnapshotError::Ragged(_)
    ));
}

/// A Stake's doubt goes with its fall, the strip of a core's own gun with it,
/// and a beacon raised where one fell starts clean; a restore refuses doubt on
/// a core that has fallen, whose row stays, and on a row nobody uses.
#[test]
fn a_fall_takes_the_doubt_with_it() {
    let mut fixture = fixture();
    let stake = fixture.stake;
    let keep = core(&fixture.world, ENEMY);
    fixture
        .world
        .install_rote(keep, Machine::Core, &REACH_BASIC)
        .expect("installs");
    for beacon in [stake, keep] {
        with_a_house(&mut fixture.world, beacon);
    }
    let still = plan(STAND, None);
    let mut runner = push(fixture.world, still.clone());
    let mut feed = Vec::new();
    play(&mut runner, 5, &mut feed);
    for beacon in [stake, keep] {
        assert!(runner.world_mut().strip_directly(beacon));
    }
    play(&mut runner, 5, &mut feed);
    let row = |beacon| runner.world().beacons().row_of(beacon).expect("a row");
    let (stake_row, core_row) = (row(stake).index(), row(keep).index());
    assert!(in_doubt(runner.world(), stake) && in_doubt(runner.world(), keep));
    // The core first, so its seat plays on from the other Stake.
    hurt(&mut runner, DamageTarget::Beacon(keep), 100_000, ENEMY);
    play(&mut runner, 5, &mut feed);
    let refused = |file: &Snapshot| {
        Runner::new(world_of(SEGMENT_MS))
            .unwrap_or_else(|error| panic!("{error}"))
            .restore(file)
            .expect_err("an impossible doubt is refused")
    };
    let beacons = runner.world().beacons();
    assert!(!beacons.in_doubt()[core_row] && !beacons.stripped()[core_row]);
    assert!(in_doubt(runner.world(), stake), "the other's stands");
    let mut file = saved(runner.world());
    let _ = resume(&file, &still);
    assert_eq!(file.beacon_free[core_row], 0, "a core keeps its row");
    file.beacon_in_doubt[core_row] = 1;
    let name = SnapshotError::OutOfRange("beacon_in_doubt");
    assert_eq!(refused(&file), name);

    let second = ground(runner.world(), beacon_at(runner.world(), stake), 40, 0);
    let spare = runner
        .world_mut()
        .place_beacon_directly(ENEMY, second, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon to play on with");
    hurt(&mut runner, DamageTarget::Beacon(stake), 100_000, ENEMY);
    play(&mut runner, 5, &mut feed);
    assert!(!runner.world().beacons().in_doubt().contains(&true));
    let mut file = saved(runner.world());
    assert_ne!(file.beacon_free[stake_row], 0, "the row is free");
    file.beacon_in_doubt[stake_row] = 1;
    assert_eq!(refused(&file), name);
    assert!(!in_doubt(runner.world(), spare));
    let here = field(runner.world());
    let next = runner
        .world_mut()
        .place_beacon_directly(ENEMY, here, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon on the freed row");
    let row_again = runner.world().beacons().row_of(next).expect("a row");
    assert_eq!(row_again.index(), stake_row);
    assert!(!in_doubt(runner.world(), next));
}

/// Doubt is hashed state, and a world whose doubt a scan has ended hashes it no
/// more.
#[test]
fn doubt_is_hashed() {
    let mut fixture = fixture();
    let stake = fixture.stake;
    with_a_house(&mut fixture.world, stake);
    let clean = saved(&fixture.world);
    let hash = |file: &Snapshot| {
        let mut runner =
            Runner::new(world_of(SEGMENT_MS)).unwrap_or_else(|error| panic!("{error}"));
        runner.restore(file).expect("the save restores");
        runner.world().state_hash()
    };
    let before = hash(&clean);
    assert_eq!(before, fixture.world.state_hash());
    let row = fixture.world.beacons().row_of(stake).expect("a row");
    let row = row.index();
    let mut doubted = clean.clone();
    doubted.beacon_in_doubt[row] = 1;
    let doubt = hash(&doubted);
    assert_ne!(doubt, before);
    let mut other = clean;
    other.beacon_in_doubt[0] = 1;
    assert_ne!(hash(&other), doubt, "and which Stake it is");
}
