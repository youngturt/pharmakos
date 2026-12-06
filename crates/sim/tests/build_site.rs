// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Build sites: one building per column, and every wait reported
//! (decisions-log item 246).
//!
//! A Build target on a column a building stands on -- a live structure, a
//! ruin included, or a live beacon of any seat -- is not bought, costs
//! nothing, and waits; each reason a target waits for is told once, by
//! `build_target_blocked`, when the wait begins, and a target written at
//! commit on an anchor the seat already claims with another target is told
//! (`column_claimed`) and not written.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report."
)]

use pharmakos_proto::gp;
use pharmakos_proto::json;
use pharmakos_sim::events::EventKind;
use pharmakos_sim::features::FeatureKind;
use pharmakos_sim::interpreter::Plan;
use pharmakos_sim::mandate::TargetBlocked;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Money;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::site::{BuildSettings, Terraform, WallBox};
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{
    BeaconId, ColumnBox, PRIORITY_NORMAL, SeatId, StructureKind, UnitKind,
};
use pharmakos_sim::{Event, RulesTable, World, WorldConfig};
use std::path::PathBuf;

/// The seed `tests/site.rs` plays on.
const SEED: u64 = 0x00A1_B2C3_D4E5_F607;

const SEATS: u32 = 3;

const SEAT: SeatId = SeatId::new(0);

const OTHER: SeatId = SeatId::new(1);

/// Enough `$` that nothing here waits for money.
const RICH: i64 = 100_000;

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world() -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: SEATS,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![180_000],
            round_limit: 1,
            first_round: None,
        },
    })
    .expect("the rules table describes a map")
}

fn core(world: &World) -> BeaconId {
    let row = world
        .beacons()
        .row_of_ordinal(SEAT, 0)
        .expect("the seat has a core");
    BeaconId::new(u32::try_from(row).expect("a beacon row"))
}

fn core_column(world: &World) -> [i32; 2] {
    column_of_beacon(world, core(world))
}

fn column_of_beacon(world: &World, beacon: BeaconId) -> [i32; 2] {
    let row = world
        .beacons()
        .row_of(beacon)
        .expect("a live beacon")
        .index();
    let [x, y, _] = world
        .beacons()
        .positions()
        .get(row)
        .copied()
        .expect("a position");
    [x.floor_voxels(), y.floor_voxels()]
}

/// `seat`'s core.
fn core_of(world: &World, seat: SeatId) -> BeaconId {
    let row = world
        .beacons()
        .row_of_ordinal(seat, 0)
        .expect("the seat has a core");
    BeaconId::new(u32::try_from(row).expect("a beacon row"))
}

fn point(at: [i32; 3]) -> [Fx; 3] {
    at.map(|axis| Fx::from_voxels(i16::try_from(axis).expect("a coordinate")))
}

fn top(world: &World, [x, y]: [i32; 2]) -> i32 {
    world.voxels().top_solid_z(x, y).expect("ground")
}

/// A column `offset` from seat 0's core holding no feature.
fn open_column(world: &World, [dx, dy]: [i32; 2]) -> [i32; 2] {
    let [cx, cy] = core_column(world);
    let (x, y) = (cx + dx, cy + dy);
    assert!(
        world.features().at_column(x, y).is_none(),
        "the column ({x}, {y}) holds a feature; pick another offset"
    );
    [x, y]
}

/// A rich seat 0 whose core works under `terraform`, with a build drone
/// beside it.
fn fixture(terraform: Terraform) -> World {
    let mut world = world();
    world.set_treasury(SEAT, Money::new(RICH));
    let beacon = core(&world);
    world.set_build_settings_directly(
        beacon,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: false,
            terraform,
        },
    );
    let [x, y] = core_column(&world);
    let at = point([x + 1, y + 1, top(&world, [x + 1, y + 1]) + 1]);
    world
        .field_unit(SEAT, beacon, UnitKind::BuildDrone, at)
        .expect("room for a drone");
    world
}

fn playbook(route: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"build sites\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{route}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        route = route
    );
    json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
}

/// A visit to `b_00` writing `rows`.
fn visit(rows: &str) -> String {
    format!(
        r#"{{"label":"site","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":[{rows}]}},"timeout_ms":120000}}"#
    )
}

fn idle() -> String {
    visit(r#"{"set_priority":"NORMAL"}"#)
}

fn push(world: World, route: &str) -> Runner {
    let plan = Plan::compile(&playbook(route), &rules()).expect("compiles");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    runner
}

/// Step `ticks` ticks, collecting every event of `kinds`.
fn run(runner: &mut Runner, ticks: u32, kinds: &[EventKind]) -> Vec<Event> {
    let mut seen = Vec::new();
    for _ in 0..ticks {
        if runner.step().unwrap().is_none() {
            break;
        }
        seen.extend(
            runner
                .events()
                .iter()
                .filter(|event| kinds.contains(&event.kind))
                .copied(),
        );
        runner.clear_events();
    }
    seen
}

/// The `build_target_blocked` events among `events`, as (reason, blueprint).
fn waits(events: &[Event]) -> Vec<(TargetBlocked, u8)> {
    events
        .iter()
        .filter(|event| event.kind == EventKind::BuildTargetBlocked)
        .map(|event| {
            let reason = TargetBlocked::from_id(u8::try_from(event.value & 0xff).unwrap())
                .expect("a reason the vocabulary names");
            (reason, u8::try_from((event.value >> 8) & 0xff).unwrap())
        })
        .collect()
}

/// The `structure_queued` events among `events` on the column `[x, y]`.
fn queued_on(events: &[Event], [x, y]: [i32; 2]) -> usize {
    events
        .iter()
        .filter(|event| event.kind == EventKind::StructureQueued)
        .filter(|event| {
            event.at.is_some_and(|at| {
                let [px, py, _] = at.to_array();
                [px.floor_voxels(), py.floor_voxels()] == [x, y]
            })
        })
        .count()
}

const TOLD: [EventKind; 3] = [
    EventKind::BuildTargetBlocked,
    EventKind::StructureQueued,
    EventKind::StructureRecycled,
];

/// A `FILL` target two voxels above the ground on the seat's own core's
/// column: before item 246 its levelling fill was offered, paid for and
/// refused by the beacon's footing every tick, draining the site fund for
/// ever. Now it waits, told once over many decision ticks: no fill is paid
/// for, no footing refuses anything, and nothing is bought.
#[test]
fn a_fill_target_on_the_seats_own_beacon_waits_and_is_told_once() {
    let mut world = fixture(Terraform::Fill);
    let column = core_column(&world);
    let [x, y] = column;
    let beacon = core(&world);
    world
        .add_target(
            beacon,
            StructureKind::Autocannon.id(),
            point([x, y, top(&world, column) + 3]),
        )
        .expect("room for a target");
    let mut runner = push(world, &idle());
    let events = run(&mut runner, 600, &TOLD);
    assert_eq!(
        waits(&events),
        vec![(
            TargetBlocked::OwnBuildingOnColumn,
            StructureKind::Autocannon.id()
        )],
        "told once: {events:?}"
    );
    assert_eq!(queued_on(&events, column), 0, "never bought");
    let world = runner.world();
    assert_eq!(world.footing_refusals().sets, 0, "no fill was refused");
    let row = world.beacons().row_of(beacon).unwrap();
    assert_eq!(
        world
            .beacons()
            .sites()
            .get(row.index())
            .expect("the core's site")
            .build_fund,
        Money::ZERO,
        "no levelling was paid for"
    );
    assert_eq!(
        world.targets().blocked(),
        [TargetBlocked::OwnBuildingOnColumn.id()],
        "the wait is held in the table"
    );
}

/// `DIG` on the core's column: before item 246 the target was bought and its
/// structure placed inside the beacon's column. Now it waits.
#[test]
fn a_dig_target_on_a_beacons_column_is_not_bought() {
    let mut world = fixture(Terraform::Dig);
    let column = core_column(&world);
    let [x, y] = column;
    world
        .add_target(
            core(&world),
            StructureKind::Mortar.id(),
            point([x, y, top(&world, column) - 1]),
        )
        .expect("room for a target");
    let mut runner = push(world, &idle());
    let events = run(&mut runner, 600, &TOLD);
    assert_eq!(queued_on(&events, column), 0, "never bought: {events:?}");
    assert_eq!(
        waits(&events),
        vec![(
            TargetBlocked::OwnBuildingOnColumn,
            StructureKind::Mortar.id()
        )]
    );
}

/// Another seat's beacon on the column: the wait says only that something
/// stands there. Once that beacon is recycled the column clears, the wait
/// ends quietly, and the target is bought.
#[test]
fn another_seats_beacon_holds_the_column_until_it_goes() {
    let mut world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let standing = [x, y, top(&world, column) + 1];
    let theirs = world
        .place_beacon_directly(OTHER, point(standing), MandateKind::Build, 1)
        .expect("room for a beacon");
    world
        .add_target(
            core(&world),
            StructureKind::Autocannon.id(),
            point(standing),
        )
        .expect("room for a target");
    let mut runner = push(world, &idle());
    let events = run(&mut runner, 200, &TOLD);
    assert_eq!(
        waits(&events),
        vec![(
            TargetBlocked::OtherBuildingOnColumn,
            StructureKind::Autocannon.id()
        )],
        "{events:?}"
    );
    assert_eq!(queued_on(&events, column), 0);
    assert!(runner.world_mut().recycle_beacon(OTHER, theirs));
    let events = run(&mut runner, 200, &TOLD);
    assert_eq!(
        queued_on(&events, column),
        1,
        "bought once it clears: {events:?}"
    );
    assert!(waits(&events).is_empty(), "a wait that clears says nothing");
    assert_eq!(runner.world().targets().blocked(), [0]);
}

/// Under `FILL`, a target on another seat's beacon's column inside the sphere
/// waits as well, and no fill goes into that column while it does.
#[test]
fn a_fill_target_on_another_seats_beacon_fills_nothing() {
    let mut world = fixture(Terraform::Fill);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    world
        .place_beacon_directly(OTHER, point([x, y, ground + 1]), MandateKind::Build, 1)
        .expect("room for a beacon");
    world
        .add_target(
            core(&world),
            StructureKind::Autocannon.id(),
            point([x, y, ground + 3]),
        )
        .expect("room for a target");
    let mut runner = push(world, &idle());
    let events = run(&mut runner, 600, &TOLD);
    assert_eq!(
        waits(&events),
        vec![(
            TargetBlocked::OtherBuildingOnColumn,
            StructureKind::Autocannon.id()
        )],
        "{events:?}"
    );
    assert_eq!(queued_on(&events, column), 0);
    let world = runner.world();
    assert_eq!(top(world, column), ground, "no fill went in");
    assert_eq!(world.footing_refusals().sets, 0);
}

/// A target far outside the sphere, on another seat's core's column, reads
/// `outside_sphere`, never `other_building_on_column`: the sphere is judged
/// first, so a wait tells a seat nothing of a column it does not work.
#[test]
fn a_far_target_on_another_seats_beacon_reads_outside_the_sphere() {
    let mut world = fixture(Terraform::None);
    let theirs = core_of(&world, OTHER);
    let column = column_of_beacon(&world, theirs);
    let [x, y] = column;
    world
        .add_target(
            core(&world),
            StructureKind::Autocannon.id(),
            point([x, y, top(&world, column) + 1]),
        )
        .expect("room for a target");
    let mut runner = push(world, &idle());
    let events = run(&mut runner, 200, &TOLD);
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutsideSphere, StructureKind::Autocannon.id())],
        "{events:?}"
    );
}

/// The seat's share of the structure table full: the target waits as
/// `no_structure_room`, and is told.
#[test]
fn a_full_structure_share_is_told_as_a_wait() {
    let mut world = fixture(Terraform::None);
    let beacon = core(&world);
    let [cx, cy] = core_column(&world);
    let mut raised: u32 = 0;
    'rows: for dy in 0..8 {
        for dx in 0..24 {
            if raised == 40 {
                break 'rows;
            }
            let [x, y] = [cx - 12 + dx, cy - 12 - dy];
            if world.features().at_column(x, y).is_some() || world.ground().building_on(x, y) {
                continue;
            }
            world
                .raise_structure(
                    SEAT,
                    beacon,
                    StructureKind::Sentry,
                    point([x, y, top(&world, [x, y]) + 1]),
                )
                .expect("room in the table");
            raised += 1;
        }
    }
    assert_eq!(raised, 40, "a seat's share raised");
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    world
        .add_target(
            beacon,
            StructureKind::Autocannon.id(),
            point([x, y, top(&world, column) + 1]),
        )
        .expect("room for a target");
    let mut runner = push(world, &idle());
    let events = run(&mut runner, 200, &TOLD);
    assert_eq!(
        waits(&events),
        vec![(
            TargetBlocked::NoStructureRoom,
            StructureKind::Autocannon.id()
        )],
        "{events:?}"
    );
    assert_eq!(queued_on(&events, column), 0);
}

/// The same settings list written again carries each target's wait, so a
/// waiting target written again is not told again.
#[test]
fn the_same_list_written_again_is_not_told_again() {
    let world = fixture(Terraform::Fill);
    let column = core_column(&world);
    let [x, y] = column;
    let z = top(&world, column) + 1;
    let list = format!(
        r#"{{"set_mandate_settings":{{"build":{{"targets":[{{"blueprint_id":"autocannon","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}}}}],"terraform":"FILL"}}}}}}"#
    );
    let route = format!("{},{}", visit(&list), visit(&list));
    let mut runner = push(world, &route);
    let events = run(
        &mut runner,
        1_200,
        &[EventKind::BuildTargetBlocked, EventKind::VisitEnded],
    );
    let visits = events
        .iter()
        .filter(|event| event.kind == EventKind::VisitEnded)
        .count();
    assert_eq!(visits, 2, "both lists were written: {events:?}");
    assert_eq!(
        waits(&events),
        vec![(
            TargetBlocked::OwnBuildingOnColumn,
            StructureKind::Autocannon.id()
        )],
        "told once: {events:?}"
    );
}

/// Two targets of the seat's on one column at different heights: the first
/// is bought, and the second, which before item 246 was passed over in
/// silence for ever, is told as waiting on the seat's own structure.
#[test]
fn a_structure_on_the_column_is_told_as_a_wait() {
    let mut world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let beacon = core(&world);
    world
        .add_target(
            beacon,
            StructureKind::Autocannon.id(),
            point([x, y, ground + 1]),
        )
        .expect("room");
    world
        .add_target(
            beacon,
            StructureKind::Mortar.id(),
            point([x, y, ground + 2]),
        )
        .expect("room");
    let mut runner = push(world, &idle());
    let events = run(&mut runner, 200, &TOLD);
    assert_eq!(queued_on(&events, column), 1, "{events:?}");
    assert_eq!(
        waits(&events),
        vec![(
            TargetBlocked::OwnBuildingOnColumn,
            StructureKind::Mortar.id()
        )]
    );
}

/// At commit: the same target written again writes nothing and says
/// nothing; another target on the claimed anchor writes nothing and is
/// told, `column_claimed`.
#[test]
fn a_second_target_on_a_claimed_anchor_is_told_and_the_same_one_is_quiet() {
    let world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let z = top(&world, column) + 1;
    let row = |blueprint: &str| {
        format!(
            r#"{{"add_build_target":{{"target":{{"blueprint_id":"{blueprint}","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}}}}}}}}"#
        )
    };
    let rows = [row("autocannon"), row("autocannon"), row("mortar")].join(",");
    let mut runner = push(world, &visit(&rows));
    let events = run(&mut runner, 1_200, &TOLD);
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::ColumnClaimed, StructureKind::Mortar.id())],
        "{events:?}"
    );
    let targets = runner.world().targets();
    assert_eq!(targets.row_count(), 1, "only the first target is written");
    assert_eq!(targets.blueprints(), [StructureKind::Autocannon.id()]);
    assert_eq!(queued_on(&events, column), 1, "and it is bought");
}

/// A settings edit that rewrites a bought target's anchor with another
/// blueprint: before item 246 the old structure's link was carried, so the
/// Autocannon stood for the Mortar target and the Mortar was never built.
/// Now the link is carried only by the same blueprint: the Autocannon,
/// dropped, is recycled, and the Mortar is bought on the cleared column.
#[test]
fn a_carried_link_needs_the_same_blueprint() {
    let mut world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let z = top(&world, column) + 1;
    world
        .add_target(
            core(&world),
            StructureKind::Autocannon.id(),
            point([x, y, z]),
        )
        .expect("room");
    let rows = format!(
        r#"{{"set_mandate_settings":{{"build":{{"targets":[{{"blueprint_id":"mortar","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}}}}]}}}}}}"#
    );
    let mut runner = push(world, &visit(&rows));
    let events = run(&mut runner, 1_600, &TOLD);
    let recycled = events
        .iter()
        .filter(|event| event.kind == EventKind::StructureRecycled)
        .count();
    assert_eq!(recycled, 1, "the Autocannon is recycled: {events:?}");
    let mortars = events
        .iter()
        .filter(|event| {
            event.kind == EventKind::StructureQueued
                && event.value == i64::from(StructureKind::Mortar.id())
        })
        .count();
    assert_eq!(mortars, 1, "and the Mortar is bought: {events:?}");
}

/// A wait survives a save: the restored world hashes as the saved one and
/// holds the same waits, and the wait is hashed: the same world restored
/// with no wait hashes otherwise.
#[test]
fn a_wait_is_hashed_saved_and_restored() {
    let mut world = fixture(Terraform::Fill);
    let column = core_column(&world);
    let [x, y] = column;
    world
        .add_target(
            core(&world),
            StructureKind::Autocannon.id(),
            point([x, y, top(&world, column) + 1]),
        )
        .expect("room");
    let mut runner = push(world, &idle());
    run(&mut runner, 20, &[]);
    let world = runner.world();
    assert_eq!(
        world.targets().blocked(),
        [TargetBlocked::OwnBuildingOnColumn.id()]
    );
    let snapshot = Snapshot::capture(world).expect("a world between ticks");
    assert_eq!(snapshot.target_blocked, world.targets().blocked());
    let mut restored = self::world();
    snapshot.restore_into(&mut restored).expect("restores");
    assert_eq!(restored.state_hash(), world.state_hash());
    assert_eq!(restored.targets().blocked(), world.targets().blocked());
    let mut resumed = push(fixture(Terraform::Fill), &idle());
    resumed
        .restore(&runner.capture().expect("a runner between ticks"))
        .expect("resumes");
    let events = run(&mut resumed, 200, &TOLD);
    assert!(
        waits(&events).is_empty(),
        "a resumed wait is not told again: {events:?}"
    );
    let mut quiet = snapshot.clone();
    quiet.target_blocked = vec![0];
    let mut unblocked = self::world();
    quiet.restore_into(&mut unblocked).expect("restores");
    assert_ne!(
        unblocked.state_hash(),
        world.state_hash(),
        "the wait is hashed"
    );
}

/// A snapshot holding a reason no decision tick stores (`column_claimed`), an
/// id no reason holds, or a wall row's wait for anything but `out_of_reach`,
/// is refused; a stored reason on a point target, and `out_of_reach` on a
/// wall, restore.
#[test]
fn a_snapshot_with_an_impossible_wait_is_refused() {
    let mut world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    world
        .add_target(
            core(&world),
            StructureKind::Autocannon.id(),
            point([x, y, top(&world, column) + 1]),
        )
        .expect("room");
    let mut snapshot = Snapshot::capture(&world).expect("a world between ticks");
    snapshot.target_blocked = vec![TargetBlocked::ColumnClaimed.id()];
    assert!(snapshot.restore_into(&mut self::world()).is_err());
    snapshot.target_blocked = vec![99];
    assert!(snapshot.restore_into(&mut self::world()).is_err());
    snapshot.target_blocked = vec![TargetBlocked::OutsideSphere.id()];
    assert!(snapshot.restore_into(&mut self::world()).is_ok());
    let mut walled = fixture(Terraform::None);
    let [wx, wy] = open_column(&walled, [-6, 4]);
    let floor = top(&walled, [wx, wy]) + 1;
    let wall = WallBox {
        columns: ColumnBox::new(
            [i16::try_from(wx).unwrap(), i16::try_from(wy).unwrap()],
            [i16::try_from(wx + 2).unwrap(), i16::try_from(wy).unwrap()],
        )
        .expect("a box"),
        floor: i16::try_from(floor - 1).unwrap(),
        top: i16::try_from(floor + 1).unwrap(),
    };
    walled
        .add_wall_target(core(&walled), point([wx, wy, floor]), wall)
        .expect("room for a wall");
    let mut snapshot = Snapshot::capture(&walled).expect("a world between ticks");
    snapshot.target_blocked = vec![TargetBlocked::OutsideSphere.id()];
    assert!(
        snapshot.restore_into(&mut self::world()).is_err(),
        "a wall row waits for out_of_reach alone"
    );
    snapshot.target_blocked = vec![TargetBlocked::OutOfReach.id()];
    assert!(
        snapshot.restore_into(&mut self::world()).is_ok(),
        "a wall row may wait out_of_reach"
    );
}

/// An `on` target never takes a beacon's column: a vent whose anchor column
/// holds another seat's beacon answers another of its footprint columns.
#[test]
fn an_on_column_passes_over_a_beacons_column() {
    let mut world = world();
    let (index, anchor) = world
        .features()
        .features()
        .iter()
        .enumerate()
        .find(|(_, feature)| feature.kind == FeatureKind::Vent && feature.footprint.len() > 1)
        .map(|(index, feature)| (index, feature.anchor))
        .expect("a vent of more than one column");
    assert_eq!(world.ground().on_column(index, SEAT, None), Some(anchor));
    let standing = [anchor[0], anchor[1], top(&world, anchor) + 1];
    world
        .place_beacon_directly(OTHER, point(standing), MandateKind::Mine, 1)
        .expect("room for a beacon");
    let column = world.ground().on_column(index, SEAT, None);
    assert!(
        column.is_some_and(|column| column != anchor),
        "another footprint column: {column:?}"
    );
}

// ----------------------------------------------------------------------------
// A Build target stands on the ground (decisions-log item 247).
// ----------------------------------------------------------------------------

/// One `add_build_target` row of `blueprint` anchored at `at`.
fn target_row(blueprint: &str, [x, y, z]: [i32; 3]) -> String {
    format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"{blueprint}","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}}}}}}}}"#
    )
}

/// The voxel each structure of `kind` stands in.
fn standing_of(world: &World, kind: StructureKind) -> Vec<[i32; 3]> {
    let structures = world.structures();
    structures
        .kinds()
        .iter()
        .zip(structures.positions())
        .filter(|(of, _)| **of == kind.id())
        .map(|(_, at)| at.map(Fx::floor_voxels))
        .collect()
}

const RAISED: [EventKind; 3] = [
    EventKind::BuildTargetBlocked,
    EventKind::StructureQueued,
    EventKind::StructureCompleted,
];

/// Under NONE an anchor written six voxels in the air is bought standing on
/// the ground, and raised whole: before item 247 the structure was placed in
/// the air at one hit point, beyond a drone's reach, and stood there for
/// ever.
#[test]
fn an_anchor_in_the_air_stands_on_the_ground_and_is_raised() {
    let world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let mut runner = push(world, &visit(&target_row("sentry", [x, y, ground + 7])));
    let events = run(&mut runner, 2_400, &RAISED);
    assert!(waits(&events).is_empty(), "{events:?}");
    assert_eq!(queued_on(&events, column), 1, "{events:?}");
    let completed = events
        .iter()
        .filter(|event| event.kind == EventKind::StructureCompleted)
        .count();
    assert_eq!(completed, 1, "a drone reaches it and raises it: {events:?}");
    assert_eq!(
        standing_of(runner.world(), StructureKind::Sentry),
        vec![[x, y, ground + 1]]
    );
    let queued = events
        .iter()
        .find(|event| event.kind == EventKind::StructureQueued)
        .and_then(|event| event.at)
        .map(|at| at.to_array().map(Fx::floor_voxels));
    assert_eq!(
        queued,
        Some([x, y, ground + 1]),
        "`structure_queued` names where it stands"
    );
}

/// Under NONE an anchor written four voxels into the rock is bought on the
/// ground over it, not inside the rock its footing would then hold for good.
#[test]
fn an_anchor_in_the_rock_stands_on_the_ground_over_it() {
    let world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let mut runner = push(world, &visit(&target_row("autocannon", [x, y, ground - 3])));
    let events = run(&mut runner, 2_400, &RAISED);
    assert_eq!(queued_on(&events, column), 1, "{events:?}");
    assert_eq!(
        standing_of(runner.world(), StructureKind::Autocannon),
        vec![[x, y, ground + 1]]
    );
}

/// The written height is the level terraform works toward: FILL raises the
/// ground to the level and the structure stands on it there; a level under
/// the ground is no fill's, and a FILL-only beacon builds on the ground as
/// it lies; a DIG-only beacon given a level over the ground does the same,
/// and given one under the ground digs down to it; BOTH works either way.
#[test]
fn the_written_height_is_the_level_terraform_works_toward() {
    for (terraform, offset, stands) in [
        (Terraform::Fill, 3, 3),
        (Terraform::Fill, -2, 1),
        (Terraform::Dig, 3, 1),
        (Terraform::Dig, -2, -2),
        (Terraform::Both, 3, 3),
        (Terraform::Both, -2, -2),
    ] {
        let world = fixture(terraform);
        let column = open_column(&world, [5, 3]);
        let [x, y] = column;
        let ground = top(&world, column);
        let mut runner = push(
            world,
            &visit(&target_row("autocannon", [x, y, ground + offset])),
        );
        let events = run(&mut runner, 3_000, &RAISED);
        assert_eq!(
            queued_on(&events, column),
            1,
            "{terraform:?} at {offset:+}: {events:?}"
        );
        assert_eq!(
            standing_of(runner.world(), StructureKind::Autocannon),
            vec![[x, y, ground + stands]],
            "{terraform:?} at {offset:+}"
        );
    }
}

/// A FILL level far over ground that lies inside the sphere is judged where
/// the levelling would end: outside the sphere, so it waits before any fill
/// is paid for, rather than being filled toward a level it could never be
/// built at.
#[test]
fn a_fill_level_outside_the_sphere_waits_before_any_fill() {
    let world = fixture(Terraform::Fill);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let before = world.voxels().top_solid_z(x, y);
    let mut runner = push(
        world,
        &visit(&target_row("autocannon", [x, y, ground + 30])),
    );
    let events = run(&mut runner, 1_200, &RAISED);
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutsideSphere, StructureKind::Autocannon.id())],
        "{events:?}"
    );
    assert_eq!(queued_on(&events, column), 0);
    assert_eq!(
        runner.world().voxels().top_solid_z(x, y),
        before,
        "no fill went in"
    );
}

/// A wall voxel on top of a target's column is no ground: the target waits,
/// told as `walled`, and nothing is levelled or bought there.
#[test]
fn a_wall_on_the_column_is_told_and_never_built_on() {
    let world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let mut runner = push(world, &idle());
    let wall = pharmakos_sim::voxels::Material::wall(OTHER, false).expect("a wall");
    runner
        .world_mut()
        .request_voxel_edit(pharmakos_sim::voxels::VoxelEdit::Set {
            at: [x, y, ground + 1],
            material: wall,
            by: Some(OTHER),
        })
        .expect("files");
    let _ = run(&mut runner, 2, &RAISED);
    let beacon = core(runner.world());
    runner
        .world_mut()
        .add_target(
            beacon,
            StructureKind::Autocannon.id(),
            point([x, y, ground + 1]),
        )
        .expect("room");
    let events = run(&mut runner, 1_200, &RAISED);
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::Walled, StructureKind::Autocannon.id())],
        "{events:?}"
    );
    assert_eq!(queued_on(&events, column), 0);
}

/// A seat holds one point target per column: a second at another height on
/// the column is not written and is told `column_claimed`, and a removal
/// written at a third height finds the first.
#[test]
fn a_point_target_is_one_per_column_and_removed_by_its_column() {
    let world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let rows = [
        target_row("autocannon", [x, y, ground + 1]),
        target_row("autocannon", [x, y, ground + 4]),
    ]
    .join(",");
    let mut runner = push(world, &visit(&rows));
    let events = run(&mut runner, 300, &RAISED);
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::ColumnClaimed, StructureKind::Autocannon.id())],
        "{events:?}"
    );
    assert_eq!(runner.world().targets().row_count(), 1);

    let world = fixture(Terraform::None);
    let removal = format!(
        r#"{},{{"remove_build_target":{{"anchor":{{"voxel":{{"x":{x},"y":{y},"z":{}}}}}}}}}"#,
        target_row("autocannon", [x, y, ground + 1]),
        ground + 9
    );
    let mut runner = push(world, &visit(&removal));
    // The target is bought on the first decision tick; the removal commits
    // after its own row's time, and recycles what was bought.
    let events = run(&mut runner, 1_200, &TOLD);
    assert_eq!(runner.world().targets().row_count(), 0, "{events:?}");
    let recycled = events
        .iter()
        .filter(|event| event.kind == EventKind::StructureRecycled)
        .count();
    assert_eq!(recycled, 1, "{events:?}");
}

/// The seat's own point target inside its own wall's box: the wall passes
/// over the target's column, so the structure stands in the wall line
/// whichever would be built first (decisions-log item 247).
#[test]
fn a_wall_passes_over_its_own_seats_point_target() {
    let mut world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let beacon = core(&world);
    let tops: Vec<i32> = (x - 1..=x + 1).map(|wx| top(&world, [wx, y])).collect();
    let low = *tops.iter().min().expect("columns");
    let high = *tops.iter().max().expect("columns");
    let coordinate = |axis: i32| i16::try_from(axis).expect("a coordinate");
    let wall = WallBox {
        columns: ColumnBox::new(
            [coordinate(x - 1), coordinate(y)],
            [coordinate(x + 1), coordinate(y)],
        )
        .expect("a box"),
        floor: coordinate(low),
        top: coordinate(high + 2),
    };
    world
        .add_wall_target(beacon, point([x - 1, y, high + 1]), wall)
        .expect("room");
    world
        .add_target(
            beacon,
            StructureKind::Autocannon.id(),
            point([x, y, ground + 1]),
        )
        .expect("room");
    // Held each tick at too little for the Autocannon and enough for the
    // wall's voxels, so the wall goes up first and the target's column is
    // not filled under it.
    let mut runner = push(world, &idle());
    let mut events = Vec::new();
    for _ in 0..2_400 {
        runner.world_mut().set_treasury(SEAT, Money::new(HELD_BACK));
        events.extend(run(&mut runner, 1, &RAISED));
    }
    assert_eq!(queued_on(&events, column), 0, "held back: {events:?}");
    let world = runner.world();
    for side in [x - 1, x + 1] {
        assert_eq!(
            world.voxels().top_solid_z(side, y),
            Some(high + 2),
            "the wall stands on column {side}"
        );
    }
    assert_eq!(
        world.voxels().top_solid_z(x, y),
        Some(ground),
        "the wall passed over the target's column"
    );
    assert_eq!(
        wall_done(world),
        Some(false),
        "and is not whole with that column open"
    );
    runner.world_mut().set_treasury(SEAT, Money::new(RICH));
    let events = run(&mut runner, 2_400, &RAISED);
    assert!(waits(&events).is_empty(), "{events:?}");
    assert_eq!(queued_on(&events, column), 1, "{events:?}");
    assert_eq!(
        standing_of(runner.world(), StructureKind::Autocannon),
        vec![[x, y, ground + 1]]
    );
    assert_eq!(
        wall_done(runner.world()),
        Some(true),
        "whole once the structure stands in the wall line"
    );
}

/// What a seat holds while the wall goes up and its Autocannon waits: under
/// the Autocannon's 60 and over the wall's voxels at 1 each.
const HELD_BACK: i64 = 30;

/// The filled-whole flag of the one wall target.
fn wall_done(world: &World) -> Option<bool> {
    let targets = world.targets();
    targets
        .blueprints()
        .iter()
        .zip(targets.walls_done())
        .find(|(blueprint, _)| **blueprint == StructureKind::Wall.id())
        .map(|(_, done)| *done)
}

/// A structure bought on the ground under an anchor written far over it is
/// raised: the Build mandate counts it as work, and fabricates a drone for
/// it, by where it stands. Before the review of item 247 the work was
/// judged at the written anchor, outside the sphere, so a beacon with no
/// drone of its own fabricated none and the structure stood at one hit
/// point.
#[test]
fn a_structure_bought_under_a_far_anchor_is_work_for_a_drone() {
    let mut world = world();
    world.set_treasury(SEAT, Money::new(RICH));
    let [cx, cy] = core_column(&world);
    let site = [cx + 8, cy];
    let beacon = world
        .place_beacon_directly(
            SEAT,
            point([site[0], site[1], top(&world, site) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a beacon");
    world.set_build_settings_directly(
        beacon,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: false,
            terraform: Terraform::None,
        },
    );
    let [x, y] = [site[0] + 3, site[1] + 2];
    let column = [x, y];
    assert!(world.features().at_column(x, y).is_none(), "an open column");
    let ground = top(&world, column);
    world
        .add_target(
            beacon,
            StructureKind::Autocannon.id(),
            point([x, y, ground + 30]),
        )
        .expect("room");
    let mut runner = push(world, &idle());
    let mut kinds = RAISED.to_vec();
    kinds.push(EventKind::UnitFabricated);
    let events = run(&mut runner, 4_000, &kinds);
    assert!(waits(&events).is_empty(), "{events:?}");
    assert_eq!(queued_on(&events, column), 1, "{events:?}");
    assert!(
        events
            .iter()
            .any(|event| event.kind == EventKind::UnitFabricated),
        "a drone is fabricated for it: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| event.kind == EventKind::StructureCompleted),
        "and raises it: {events:?}"
    );
    assert_eq!(
        standing_of(runner.world(), StructureKind::Autocannon),
        vec![[x, y, ground + 1]]
    );
}

/// A wall and a point target of one list anchored at one voxel, the list
/// written twice: the second writing carries the bought Autocannon to its
/// own target and not to the wall's, which shares its anchor, so nothing is
/// bought twice and nothing recycled.
#[test]
fn a_wall_and_a_point_target_on_one_anchor_keep_their_own_links() {
    let world = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let tops: Vec<i32> = (x - 1..=x + 1).map(|wx| top(&world, [wx, y])).collect();
    let low = *tops.iter().min().expect("columns");
    let high = *tops.iter().max().expect("columns");
    let z = ground + 1;
    let list = format!(
        r#"{{"set_mandate_settings":{{"build":{{"targets":[{{"blueprint_id":"wall","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}},"wall_box":{{"min":{{"x":{},"y":{y},"z":{low}}},"max":{{"x":{},"y":{y},"z":{}}}}}}},{{"blueprint_id":"autocannon","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}}}}]}}}}}}"#,
        x - 1,
        x + 1,
        high + 2
    );
    let route = format!("{},{}", visit(&list), visit(&list));
    let mut runner = push(world, &route);
    let mut kinds = TOLD.to_vec();
    kinds.push(EventKind::VisitEnded);
    let events = run(&mut runner, 2_400, &kinds);
    let ended: Vec<_> = events
        .iter()
        .filter(|event| event.kind == EventKind::VisitEnded)
        .map(|event| event.tick)
        .collect();
    assert_eq!(ended.len(), 2, "both lists were written: {events:?}");
    let bought: Vec<_> = events
        .iter()
        .filter(|event| {
            event.kind == EventKind::StructureQueued
                && event.value == i64::from(StructureKind::Autocannon.id())
        })
        .map(|event| event.tick)
        .collect();
    assert_eq!(bought.len(), 1, "bought once: {events:?}");
    assert!(
        bought.first() < ended.last(),
        "and before the list is written again: {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| event.kind == EventKind::StructureRecycled),
        "nothing recycled: {events:?}"
    );
    let targets = runner.world().targets();
    let link = targets
        .blueprints()
        .iter()
        .zip(targets.built())
        .map(|(blueprint, built)| (*blueprint, built.is_some()))
        .collect::<Vec<_>>();
    assert_eq!(
        link,
        vec![
            (StructureKind::Wall.id(), false),
            (StructureKind::Autocannon.id(), true)
        ],
        "the link is the Autocannon's own"
    );
}
