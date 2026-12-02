// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The `install_rote` row through the playbook's own door (S4's slice 1;
//! decisions-log items 237 and 239): a Build row names a Sentry, a build
//! drone raises it, and a later visit installs the beacon's rote and turns the
//! Sentry. `tests/sentry.rs` covers what a standing Sentry then does.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_proto::json;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::interpreter::{Plan, StepFailed, StepFailure};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Money};
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::site::{BuildSettings, Terraform};
use pharmakos_sim::tables::{BeaconId, SeatId, StructureId, StructureKind, UnitKind};
use pharmakos_sim::world::{DamageOrder, DamageTarget};
use pharmakos_sim::{RulesTable, World, WorldConfig};
use std::path::PathBuf;

/// The seed `tests/site.rs` plays on.
const SEED: u64 = 0x00A1_B2C3_D4E5_F607;

const SEAT: SeatId = SeatId::new(0);

/// Enough `$` that nothing here waits for money.
const RICH: i64 = 100_000;

/// A Push long enough to raise a Sentry and visit the core.
const SEGMENT_MS: i32 = 120_000;

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn core(world: &World) -> BeaconId {
    let row = world
        .beacons()
        .row_of_ordinal(SEAT, 0)
        .expect("seat 0 has a core");
    BeaconId::new(u32::try_from(row).expect("a beacon row"))
}

fn core_voxel(world: &World) -> [i32; 3] {
    let row = usize::try_from(core(world).raw()).expect("a row");
    let [x, y, z] = world
        .beacons()
        .positions()
        .get(row)
        .copied()
        .expect("the core stands somewhere");
    [x.floor_voxels(), y.floor_voxels(), z.floor_voxels()]
}

fn point(at: [i32; 3]) -> [Fx; 3] {
    at.map(|axis| Fx::from_voxels(i16::try_from(axis).expect("a coordinate")))
}

fn top(world: &World, x: i32, y: i32) -> i32 {
    world.voxels().top_solid_z(x, y).expect("ground")
}

/// A rich seat 0 over `rounds` rounds, its core rebuilding what falls, with a
/// build drone beside the core: the world, and the voxel a Sentry is to stand
/// in.
fn fixture(rounds: u32) -> (World, [i32; 3]) {
    let mut world = World::new(&WorldConfig {
        match_seed: SEED,
        seats: 3,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![SEGMENT_MS],
            round_limit: rounds,
            first_round: None,
        },
    })
    .expect("the rules table describes a map");
    world.set_treasury(SEAT, Money::new(RICH));
    let beacon = core(&world);
    world.set_build_settings_directly(
        beacon,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: true,
            terraform: Terraform::None,
        },
    );
    let [cx, cy, _] = core_voxel(&world);
    let near = point([cx + 1, cy + 1, top(&world, cx + 1, cy + 1) + 1]);
    world
        .field_unit(SEAT, beacon, UnitKind::BuildDrone, near)
        .expect("room for a drone");
    let (x, y) = (cx + 5, cy + 3);
    assert!(
        world.features().at_column(x, y).is_none(),
        "the column ({x}, {y}) holds a feature; pick another"
    );
    let anchor = [x, y, top(&world, x, y) + 1];
    (world, anchor)
}

fn playbook(route: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"install\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{route}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        route = route
    );
    json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
}

/// A visit to `b_00` with one row.
fn visit(row: &str) -> String {
    format!(
        r#"{{"label":"install","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":[{row}]}},"timeout_ms":120000,"on_fail":{{"action":"SKIP"}}}}"#
    )
}

fn voxel([x, y, z]: [i32; 3]) -> String {
    format!(r#"{{"x":{x},"y":{y},"z":{z}}}"#)
}

/// A visit adding a Sentry target at `anchor`, facing north.
fn build_row(anchor: [i32; 3]) -> String {
    visit(&format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"sentry","anchor":{{"voxel":{}}}}}}}}}"#,
        voxel(anchor)
    ))
}

/// The basic rote, as a playbook writes it.
const BASIC: &str = r#""rote":{"id":"sentry.basic","machine":"sentry","cards":[{"label":"anything that moves","when":{"motion_in_arc":{}},"act":{"fire":{}}}]}"#;

/// A visit installing the basic rote and turning the Sentry at `tower` to
/// `quarter_turns`.
fn install_row(tower: [i32; 3], quarter_turns: u32) -> String {
    visit(&format!(
        r#"{{"install_rote":{{{BASIC},"turn":{{"tower":{},"rotation_quarter_turns":{quarter_turns}}}}}}}"#,
        voxel(tower)
    ))
}

fn seal(runner: &mut Runner, route: &str) {
    let plan = Plan::compile(&playbook(route), &rules()).expect("compiles");
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
}

fn push(world: World, route: &str) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    seal(&mut runner, route);
    runner
}

/// Step up to `ticks` ticks, keeping seat 0's events.
fn run(runner: &mut Runner, ticks: u32) -> Vec<Event> {
    let mut seen = Vec::new();
    for _ in 0..ticks {
        if runner.step().unwrap().is_none() {
            break;
        }
        seen.extend(
            runner
                .events()
                .iter()
                .filter(|event| event.seat == Some(SEAT))
                .copied(),
        );
        runner.clear_events();
    }
    seen
}

/// Play the Push out, close the recap and seal `route` for the next one.
fn next_round(runner: &mut Runner, route: &str) {
    while runner.step().unwrap().is_some() {
        runner.clear_events();
    }
    assert!(runner.end_recap().unwrap(), "the recap closes");
    seal(runner, route);
}

fn of_kind(events: &[Event], kind: EventKind) -> Vec<Event> {
    events
        .iter()
        .filter(|event| event.kind == kind)
        .copied()
        .collect()
}

fn failures(events: &[Event]) -> Vec<StepFailure> {
    of_kind(events, EventKind::StepFailed)
        .iter()
        .map(|event| StepFailed::decode(event.value).expect("decodes").reason)
        .collect()
}

/// Seat 0's standing, finished Sentries: each one's id and facing.
fn sentries(world: &World) -> Vec<(StructureId, u8)> {
    let structures = world.structures();
    (0..structures.ids().len())
        .filter(|row| {
            !structures.frees()[*row]
                && structures.kinds()[*row] == StructureKind::Sentry.id()
                && structures.hit_points()[*row].is_alive()
                && !structures.building()[*row]
        })
        .map(|row| {
            (
                StructureId::new(structures.ids()[row]),
                structures.rotations()[row],
            )
        })
        .collect()
}

/// The facing each of the world's Sentry Build targets holds.
fn sentry_targets(world: &World) -> Vec<u8> {
    let targets = world.targets();
    targets
        .blueprints()
        .iter()
        .zip(targets.rotations())
        .filter(|(blueprint, _)| **blueprint == StructureKind::Sentry.id())
        .map(|(_, rotation)| *rotation)
        .collect()
}

/// A world whose first round raised a Sentry at the anchor through a Build
/// row, standing in the second round's Lull... with `route` sealed and the
/// second Push begun.
fn with_a_built_sentry(rounds: u32, route: impl FnOnce([i32; 3]) -> String) -> (Runner, [i32; 3]) {
    let (world, anchor) = fixture(rounds);
    let mut runner = push(world, &build_row(anchor));
    let first = run(&mut runner, 2_400);
    assert!(
        failures(&first).is_empty(),
        "round 1 fails nothing: {first:?}"
    );
    assert_eq!(
        sentries(runner.world()).len(),
        1,
        "round 1 raises the Sentry its Build row names"
    );
    assert_eq!(sentries(runner.world())[0].1, 0, "facing north, as built");
    next_round(&mut runner, &route(anchor));
    (runner, anchor)
}

#[test]
fn a_playbook_installs_a_rote_and_turns_the_sentry_a_build_row_raised() {
    let (mut runner, _) = with_a_built_sentry(2, |anchor| install_row(anchor, 1));
    assert!(
        runner.world().rotes().is_empty(),
        "no rote before the visit"
    );
    let seen = run(&mut runner, 600);
    assert!(failures(&seen).is_empty(), "the row commits: {seen:?}");
    let installed = of_kind(&seen, EventKind::RoteInstalled);
    assert_eq!(installed.len(), 1);
    assert_eq!(
        installed[0].value,
        1 | (i64::from(StructureKind::Sentry.id()) << 8),
        "one card, for the Sentry"
    );
    let turned = of_kind(&seen, EventKind::SentryTurned);
    assert_eq!(turned.len(), 1);
    assert_eq!(turned[0].value, 1, "to the east");
    let world = runner.world();
    assert_eq!(world.rotes().rows().len(), 1, "the rote is the beacon's");
    assert_eq!(sentries(world)[0].1, 1, "the Sentry faces east");
    assert_eq!(
        sentry_targets(world),
        vec![1],
        "and so does the Build target that raised it"
    );
}

/// An install turn names its Sentry by the column it stands on: a turn whose
/// tower is written at another height on that column turns it all the same,
/// since a seat holds one point target per column (decisions-log item 247).
#[test]
fn a_turn_finds_its_sentry_by_the_column_whatever_height_it_names() {
    let (mut runner, _) = with_a_built_sentry(2, |[x, y, z]| install_row([x, y, z + 5], 1));
    let seen = run(&mut runner, 600);
    assert!(failures(&seen).is_empty(), "the row commits: {seen:?}");
    let turned = of_kind(&seen, EventKind::SentryTurned);
    assert_eq!(turned.len(), 1, "{seen:?}");
    assert_eq!(sentries(runner.world())[0].1, 1, "the Sentry faces east");
    assert_eq!(sentry_targets(runner.world()), vec![1]);
}

#[test]
fn a_turn_alone_is_a_row_and_the_last_turn_is_the_facing() {
    // One visit, two rows: the rote with a turn to the east, then a turn
    // alone to the south.
    let (mut runner, _) = with_a_built_sentry(2, |anchor| {
        visit(&format!(
            r#"{{"install_rote":{{{BASIC},"turn":{{"tower":{tower},"rotation_quarter_turns":1}}}}}},{{"install_rote":{{"turn":{{"tower":{tower},"rotation_quarter_turns":2}}}}}}"#,
            tower = voxel(anchor)
        ))
    });
    let seen = run(&mut runner, 600);
    assert!(failures(&seen).is_empty(), "both rows commit: {seen:?}");
    assert_eq!(of_kind(&seen, EventKind::RoteInstalled).len(), 1);
    let turned: Vec<i64> = of_kind(&seen, EventKind::SentryTurned)
        .iter()
        .map(|event| event.value)
        .collect();
    assert_eq!(turned, vec![1, 2]);
    let world = runner.world();
    assert_eq!(sentries(world)[0].1, 2);
    assert_eq!(sentry_targets(world), vec![2]);
    assert_eq!(world.rotes().rows().len(), 1);
}

#[test]
fn a_build_row_that_names_another_facing_turns_the_standing_sentry() {
    // The Build settings row lists the same Sentry again, facing south: the
    // Sentry stays (it is not recycled or rebuilt) and is turned, so the
    // machine and the order that raises it never disagree.
    let (mut runner, _) = with_a_built_sentry(2, |anchor| {
        visit(&format!(
            r#"{{"set_mandate_settings":{{"build":{{"targets":[{{"blueprint_id":"sentry","anchor":{{"voxel":{}}},"rotation_quarter_turns":2}}],"rebuild_destroyed":true,"terraform":"NONE"}}}}}}"#,
            voxel(anchor)
        ))
    });
    let (before, _) = sentries(runner.world())[0];
    let seen = run(&mut runner, 600);
    assert!(failures(&seen).is_empty(), "the row commits: {seen:?}");
    let turned = of_kind(&seen, EventKind::SentryTurned);
    assert_eq!(turned.len(), 1);
    assert_eq!(turned[0].value, 2);
    let world = runner.world();
    assert_eq!(
        sentries(world),
        vec![(before, 2)],
        "the same Sentry, turned"
    );
    assert_eq!(sentry_targets(world), vec![2]);
}

#[test]
fn a_turn_that_names_no_sentry_fails_the_row_whole() {
    // The tower named is the voxel beside the Sentry: no machine stands there.
    let (mut runner, _) = with_a_built_sentry(2, |[x, y, z]| install_row([x + 1, y, z], 1));
    let before = sentries(runner.world());
    let seen = run(&mut runner, 600);
    assert_eq!(failures(&seen), vec![StepFailure::NoSuchMachine]);
    assert!(of_kind(&seen, EventKind::RoteInstalled).is_empty());
    assert!(of_kind(&seen, EventKind::SentryTurned).is_empty());
    let world = runner.world();
    assert!(
        world.rotes().is_empty(),
        "the row's rote is not installed either: it commits whole or not at all"
    );
    assert_eq!(sentries(world), before, "and nothing is turned");
}

#[test]
fn a_sentry_rebuilt_after_it_falls_faces_the_way_it_was_turned() {
    let (mut runner, _) = with_a_built_sentry(2, |anchor| install_row(anchor, 3));
    let seen = run(&mut runner, 400);
    assert_eq!(of_kind(&seen, EventKind::SentryTurned).len(), 1);
    let (first, facing) = sentries(runner.world())[0];
    assert_eq!(facing, 3, "turned to the west");
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Structure(first),
            amount: Damage::new(1_000_000).expect("a damage"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .expect("files");
    run(&mut runner, 2);
    assert!(sentries(runner.world()).is_empty(), "the Sentry falls");
    run(&mut runner, 1_900);
    let rebuilt = sentries(runner.world());
    assert_eq!(rebuilt.len(), 1, "rebuild_destroyed raises it again");
    assert_ne!(rebuilt[0].0, first, "a new structure");
    assert_eq!(
        rebuilt[0].1, 3,
        "facing west: the turn rewrote the target that raises it"
    );
    assert_eq!(
        runner.world().rotes().rows().len(),
        1,
        "the rote is the beacon's and outlives the machine"
    );
}

/// A Sentry no Build target holds (one a mandate switch left standing, here
/// raised outside the beacon's list) is found by its column and its home
/// beacon and turned all the same; there is no target to turn with it
/// (decisions-log item 250, amending item 239 (6)).
#[test]
fn a_turn_finds_a_sentry_no_target_holds() {
    let (mut world, anchor) = fixture(1);
    let beacon = core(&world);
    world
        .raise_structure(SEAT, beacon, StructureKind::Sentry, point(anchor))
        .expect("room in the table");
    assert!(sentry_targets(&world).is_empty(), "no target holds it");
    let mut runner = push(world, &install_row(anchor, 1));
    let seen = run(&mut runner, 600);
    assert!(failures(&seen).is_empty(), "the row commits: {seen:?}");
    assert_eq!(of_kind(&seen, EventKind::SentryTurned).len(), 1, "{seen:?}");
    assert_eq!(sentries(runner.world())[0].1, 1, "the Sentry faces east");
    assert!(
        sentry_targets(runner.world()).is_empty(),
        "and the turn wrote no target"
    );
}

/// A Sentry of another seat's on the column is not the visited beacon's to
/// turn: the row fails `no_such_machine` and it keeps its facing.
#[test]
fn a_turn_leaves_another_seats_sentry_on_the_column() {
    let (mut world, anchor) = fixture(1);
    let other_seat = SeatId::new(1);
    let other = BeaconId::new(
        u32::try_from(
            world
                .beacons()
                .row_of_ordinal(other_seat, 0)
                .expect("seat 1 has a core"),
        )
        .expect("a beacon row"),
    );
    world
        .raise_structure(other_seat, other, StructureKind::Sentry, point(anchor))
        .expect("room in the table");
    let mut runner = push(world, &install_row(anchor, 1));
    let seen = run(&mut runner, 600);
    assert_eq!(
        failures(&seen),
        vec![StepFailure::NoSuchMachine],
        "{seen:?}"
    );
    assert!(of_kind(&seen, EventKind::SentryTurned).is_empty());
    assert_eq!(sentries(runner.world())[0].1, 0, "it still faces north");
}

/// A Sentry of the seat's own homed to another of its beacons is not the
/// visited beacon's to turn either (decisions-log item 250): the turn finds
/// a Sentry by its column and its home beacon, so a visit to the core fails
/// `no_such_machine` and the Sentry keeps its facing.
#[test]
fn a_turn_leaves_a_sentry_homed_to_another_of_the_seats_beacons() {
    let (mut world, anchor) = fixture(1);
    let [cx, cy, _] = core_voxel(&world);
    let (x, y) = (cx - 6, cy - 6);
    let other = world
        .place_beacon_directly(
            SEAT,
            point([x, y, top(&world, x, y) + 1]),
            MandateKind::Build,
            1,
        )
        .expect("room for a second beacon");
    assert_ne!(other, core(&world));
    world
        .raise_structure(SEAT, other, StructureKind::Sentry, point(anchor))
        .expect("room in the table");
    let mut runner = push(world, &install_row(anchor, 1));
    let seen = run(&mut runner, 600);
    assert_eq!(
        failures(&seen),
        vec![StepFailure::NoSuchMachine],
        "{seen:?}"
    );
    assert!(of_kind(&seen, EventKind::SentryTurned).is_empty());
    assert_eq!(sentries(runner.world())[0].1, 0, "it still faces north");
}

/// The case item 250 is for, through the playbook's own rows: a Build row
/// raises a Sentry, a switch to Defend clears the core's Build targets and
/// leaves it standing, and a later visit's turn still finds it, by its column
/// and its home beacon, and turns it.
#[test]
fn a_turn_finds_a_sentry_a_mandate_switch_left_standing() {
    let (mut runner, _) = with_a_built_sentry(2, |anchor| {
        format!(
            "{},{}",
            visit(r#"{"set_mandate":{"defend":{}}}"#),
            install_row(anchor, 1)
        )
    });
    let seen = run(&mut runner, 900);
    assert!(failures(&seen).is_empty(), "both visits commit: {seen:?}");
    assert!(
        sentry_targets(runner.world()).is_empty(),
        "the switch cleared the Sentry's Build target"
    );
    assert_eq!(of_kind(&seen, EventKind::SentryTurned).len(), 1, "{seen:?}");
    assert_eq!(sentries(runner.world()).len(), 1, "it still stands");
    assert_eq!(sentries(runner.world())[0].1, 1, "facing east");
}
