// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Work its drones cannot get to: a Build target whose remaining work falls
//! only to drones that can neither stand beside it nor walk to a place beside
//! it waits, and says so (decisions-log item 246: nothing waits silently).
//!
//! A build drone passes over a column it cannot reach, so that one such
//! column never holds up the rest of its class's work. Before
//! `TargetBlocked::OutOfReach`, a wall, a cable, a structure's levelling or a
//! structure going up whose only remaining work lay out of its drones' reach
//! never finished and never said why. Most tests here pen the beacon's
//! build drones inside a ring of stone four voxels high, so no place beside
//! the work can be walked to; then takes the ring away, and the wait clears
//! and the work is done.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_proto::json;
use pharmakos_sim::events::EventKind;
use pharmakos_sim::ids::Row;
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
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::{Event, RulesTable, World, WorldConfig};
use std::path::PathBuf;

/// The build-site tests' seed (`tests/build_site.rs`).
const SEED: u64 = 0x00A1_B2C3_D4E5_F607;

const SEAT: SeatId = SeatId::new(0);

/// Enough `$` that nothing here waits for money.
const RICH: i64 = 100_000;

/// How far the pen's ring lies from the drone's column, in columns: the
/// ring's inner and outer square, so the drone has a three by three floor.
const RING: [i32; 2] = [2, 3];

/// How high the ring stands over the ground, in voxels: past any climb.
const RING_HEIGHT: i32 = 4;

/// Ticks for a wait to be read and told: several decision ticks.
const SETTLE: u32 = 200;

/// Ticks for the freed drone to do the work.
const WORK: u32 = 4_800;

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
        seats: 3,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![600_000],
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
    let row = world
        .beacons()
        .row_of(core(world))
        .expect("a live beacon")
        .index();
    let [x, y, _] = world.beacons().positions()[row];
    [x.floor_voxels(), y.floor_voxels()]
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

/// Whether a walker on column `from` can walk to column `to`.
fn joined(world: &World, from: [i32; 2], to: [i32; 2]) -> bool {
    let surface = world.surface();
    match (
        surface.node_of(from[0], from[1]),
        surface.node_of(to[0], to[1]),
    ) {
        (Some(a), Some(b)) => world.clusters().connected(surface, a, b),
        _ => false,
    }
}

/// The pen's centre: the first of a few spots west of the core whose seven by
/// seven square holds ground, no feature and no building, and is level
/// enough that the drone walks its floor.
fn pen_centre(world: &World) -> [i32; 2] {
    let [cx, cy] = core_column(world);
    let spots = [
        [-8, 0],
        [-8, -4],
        [-8, 4],
        [-9, -8],
        [-9, 8],
        [0, -9],
        [0, 9],
    ];
    spots
        .iter()
        .map(|[dx, dy]| [cx + dx, cy + dy])
        .find(|[px, py]| {
            let mut tops = Vec::new();
            for y in py - RING[1]..=py + RING[1] {
                for x in px - RING[1]..=px + RING[1] {
                    let Some(z) = world.voxels().top_solid_z(x, y) else {
                        return false;
                    };
                    if world.features().at_column(x, y).is_some()
                        || world.ground().building_on(x, y)
                    {
                        return false;
                    }
                    tops.push(z);
                }
            }
            let low = tops.iter().min().copied().unwrap_or(0);
            let high = tops.iter().max().copied().unwrap_or(0);
            high - low <= 1
        })
        .expect("a spot for the pen")
}

/// The ring's voxels around `centre`: stone `RING_HEIGHT` high over the
/// ground of each column of the ring.
fn ring(world: &World, [px, py]: [i32; 2]) -> Vec<[i32; 3]> {
    let mut voxels = Vec::new();
    for y in py - RING[1]..=py + RING[1] {
        for x in px - RING[1]..=px + RING[1] {
            if (x - px).abs().max((y - py).abs()) < RING[0] {
                continue;
            }
            let ground = top(world, [x, y]);
            for z in ground + 1..=ground + RING_HEIGHT {
                voxels.push([x, y, z]);
            }
        }
    }
    voxels
}

/// File `material` into every voxel of `voxels`.
fn set_all(world: &mut World, voxels: &[[i32; 3]], material: Material) {
    for at in voxels {
        world
            .request_voxel_edit(VoxelEdit::Set {
                at: *at,
                material,
                by: None,
            })
            .expect("the edit is filed");
    }
}

/// A rich seat 0 whose core works under `terraform`, with every build drone
/// of the core standing at `pen`'s centre.
fn fixture(terraform: Terraform) -> (World, [i32; 2]) {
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
    let pen = pen_centre(&world);
    let at = point([pen[0], pen[1], top(&world, pen) + 1]);
    world
        .field_unit(SEAT, beacon, UnitKind::BuildDrone, at)
        .expect("room for a drone");
    // Every build drone of the core, the match's own and the one fielded,
    // stands in the pen.
    let drones: Vec<usize> = (0..world.units().kinds().len())
        .filter(|row| {
            world.units().kinds()[*row] == UnitKind::BuildDrone.id()
                && world.units().homes()[*row] == beacon
                && world.units().hit_points()[*row].is_alive()
        })
        .collect();
    assert!(!drones.is_empty(), "the core has a build drone");
    for row in drones {
        let unit = world
            .units()
            .id_of(Row::of_index(row).expect("a row"))
            .expect("a live unit");
        assert!(world.place_unit_directly(unit, at), "the drone is penned");
    }
    (world, pen)
}

fn playbook(route: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"out of reach\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{route}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        route = route
    );
    json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
}

/// A playbook that leaves the core's Build list as the test wrote it.
fn idle() -> String {
    String::from(
        r#"{"label":"idle","interface":{"beacon":{"beacon_id":"b_00"},"rows":[{"set_priority":"NORMAL"}]},"timeout_ms":120000,"on_fail":{"action":"SKIP"}}"#,
    )
}

/// Begin the Push with the drone penned: the ring is filed before the first
/// tick, so it stands before the drone takes a step.
fn push_penned(world: World, pen: [i32; 2]) -> (Runner, Vec<[i32; 3]>) {
    let walls = ring(&world, pen);
    let plan = Plan::compile(&playbook(&idle()), &rules()).expect("compiles");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    set_all(runner.world_mut(), &walls, Material::STONE);
    (runner, walls)
}

/// Step `ticks` ticks, keeping every event.
fn run(runner: &mut Runner, ticks: u32) -> Vec<Event> {
    let mut seen = Vec::new();
    for _ in 0..ticks {
        if runner.step().unwrap().is_none() {
            break;
        }
        seen.extend_from_slice(runner.events());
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

/// The one target row's stored wait.
fn stored(world: &World) -> Vec<u8> {
    world.targets().blocked().to_vec()
}

/// The pen holds: the drones' floor joins none of the columns beside `work`.
fn assert_penned(world: &World, pen: [i32; 2], work: [i32; 2]) {
    for dy in -1..=1 {
        for dx in -1..=1 {
            let beside = [work[0] + dx, work[1] + dy];
            assert!(
                !joined(world, pen, beside),
                "the pen at {pen:?} is open to {beside:?}"
            );
        }
    }
}

/// A wall whose every column lies out of its drones' reach waits
/// `out_of_reach`, told once at the voxel it would fill first; with the pen
/// gone the wait clears and the wall goes up.
#[test]
fn a_wall_out_of_its_drones_reach_waits_and_goes_up_once_reached() {
    let (mut world, pen) = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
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
    let (mut runner, walls) = push_penned(world, pen);
    let events = run(&mut runner, SETTLE);
    assert_penned(runner.world(), pen, column);
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutOfReach, StructureKind::Wall.id())],
        "told once: {events:?}"
    );
    let told = events
        .iter()
        .find(|event| event.kind == EventKind::BuildTargetBlocked)
        .and_then(|event| event.at)
        .map(|at| at.to_array().map(Fx::floor_voxels));
    assert_eq!(
        told.map(|[tx, ty, _]| [tx, ty]),
        Some([x - 1, y]),
        "told at the first column the wall would fill"
    );
    assert_eq!(stored(runner.world()), [TargetBlocked::OutOfReach.id()]);
    for wx in x - 1..=x + 1 {
        assert!(
            runner.world().voxels().top_solid_z(wx, y) < Some(high + 2),
            "nothing of the wall stands on column {wx}"
        );
    }
    // A wall's wait is saved and restored with the rest of the table, and
    // hashes the same.
    let snapshot = Snapshot::capture(runner.world()).expect("a world between ticks");
    assert_eq!(snapshot.target_blocked, [TargetBlocked::OutOfReach.id()]);
    let mut restored = self::world();
    snapshot.restore_into(&mut restored).expect("restores");
    assert_eq!(restored.state_hash(), runner.world().state_hash());
    assert_eq!(
        restored.targets().blocked(),
        [TargetBlocked::OutOfReach.id()]
    );
    // The pen taken away: the drone walks out, the wait clears untold and
    // the wall goes up.
    set_all(runner.world_mut(), &walls, Material::AIR);
    let events = run(&mut runner, WORK);
    assert!(waits(&events).is_empty(), "{:?}", waits(&events));
    assert_eq!(stored(runner.world()), [0]);
    for wx in x - 1..=x + 1 {
        assert_eq!(
            runner.world().voxels().top_solid_z(wx, y),
            Some(high + 2),
            "the wall stands on column {wx}"
        );
    }
}

/// A structure whose levelling lies out of its drones' reach waits
/// `out_of_reach`, unbought and told at the voxel to dig; reached, it is
/// levelled and bought.
#[test]
fn a_levelling_out_of_its_drones_reach_waits_and_is_bought_once_reached() {
    let (mut world, pen) = fixture(Terraform::Dig);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let beacon = core(&world);
    world
        .add_target(beacon, StructureKind::Sentry.id(), point([x, y, ground]))
        .expect("room");
    let (mut runner, walls) = push_penned(world, pen);
    let events = run(&mut runner, SETTLE);
    assert_penned(runner.world(), pen, column);
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutOfReach, StructureKind::Sentry.id())],
        "told once: {events:?}"
    );
    let told = events
        .iter()
        .find(|event| event.kind == EventKind::BuildTargetBlocked)
        .and_then(|event| event.at)
        .map(|at| at.to_array().map(Fx::floor_voxels));
    assert_eq!(told, Some([x, y, ground]), "told at the voxel to dig");
    assert_eq!(stored(runner.world()), [TargetBlocked::OutOfReach.id()]);
    assert_eq!(
        runner.world().voxels().top_solid_z(x, y),
        Some(ground),
        "nothing was dug"
    );
    assert!(
        !events
            .iter()
            .any(|event| event.kind == EventKind::StructureQueued),
        "nothing was bought"
    );
    set_all(runner.world_mut(), &walls, Material::AIR);
    let events = run(&mut runner, WORK);
    assert!(waits(&events).is_empty(), "{:?}", waits(&events));
    assert_eq!(stored(runner.world()), [0]);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::StructureQueued)
            .count(),
        1,
        "levelled, then bought"
    );
}

/// A structure bought where no drone of its beacon can get to it waits
/// `out_of_reach` while it goes up, told where it stands; reached, it is
/// raised whole.
#[test]
fn a_structure_going_up_out_of_its_drones_reach_waits_and_is_raised_once_reached() {
    let (mut world, pen) = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let beacon = core(&world);
    world
        .add_target(
            beacon,
            StructureKind::Sentry.id(),
            point([x, y, ground + 1]),
        )
        .expect("room");
    let (mut runner, walls) = push_penned(world, pen);
    let events = run(&mut runner, SETTLE);
    assert_penned(runner.world(), pen, column);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::StructureQueued)
            .count(),
        1,
        "bought: no levelling is due under NONE"
    );
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutOfReach, StructureKind::Sentry.id())],
        "told once: {events:?}"
    );
    let told = events
        .iter()
        .find(|event| event.kind == EventKind::BuildTargetBlocked)
        .and_then(|event| event.at)
        .map(|at| at.to_array().map(Fx::floor_voxels));
    assert_eq!(told, Some([x, y, ground + 1]), "told where it stands");
    assert_eq!(stored(runner.world()), [TargetBlocked::OutOfReach.id()]);
    set_all(runner.world_mut(), &walls, Material::AIR);
    let events = run(&mut runner, WORK);
    assert!(waits(&events).is_empty(), "{:?}", waits(&events));
    assert_eq!(stored(runner.world()), [0]);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::StructureCompleted)
            .count(),
        1,
        "raised whole"
    );
}

/// A cable whose every unlaid column lies out of its drones' reach waits
/// `out_of_reach`, told at the first voxel it would lay; reached, it is laid
/// whole.
#[test]
fn a_cable_out_of_its_drones_reach_waits_and_is_laid_once_reached() {
    let (mut world, pen) = fixture(Terraform::None);
    let near = core(&world);
    let [x, y] = core_column(&world);
    let far_column = open_column(&world, [6, 0]);
    world
        .place_beacon_directly(
            SEAT,
            point([far_column[0], far_column[1], top(&world, far_column) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a Stake");
    world
        .add_cable_target_directly(near, [0, 1])
        .expect("a cable between the seat's two Stakes");
    let (mut runner, walls) = push_penned(world, pen);
    let events = run(&mut runner, SETTLE);
    for dx in 1..6 {
        assert_penned(runner.world(), pen, [x + dx, y]);
    }
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutOfReach, StructureKind::Cable.id())],
        "told once: {events:?}"
    );
    let told = events
        .iter()
        .find(|event| event.kind == EventKind::BuildTargetBlocked)
        .and_then(|event| event.at)
        .map(|at| at.to_array().map(Fx::floor_voxels));
    assert_eq!(
        told.map(|[tx, ty, _]| [tx, ty]),
        Some([x + 1, y]),
        "told at the run's first column"
    );
    assert_eq!(stored(runner.world()), [TargetBlocked::OutOfReach.id()]);
    assert!(
        !runner.world().is_cable_whole(0),
        "nothing of the run is laid"
    );
    set_all(runner.world_mut(), &walls, Material::AIR);
    let events = run(&mut runner, WORK);
    assert!(waits(&events).is_empty(), "{:?}", waits(&events));
    assert_eq!(stored(runner.world()), [0]);
    assert!(runner.world().is_cable_whole(0), "laid whole");
}

/// Where another seat's cable lies at the run's depth in the first column,
/// the drones would cross it one voxel deeper; a wait there is still told at
/// the plain depth voxel, so the wait's point never shows where the other
/// seat's cable lies (as `cable_gap` tells every cable wait).
#[test]
fn a_cable_out_of_reach_beside_another_seats_cable_is_told_at_the_depth_voxel() {
    let (mut world, pen) = fixture(Terraform::None);
    let near = core(&world);
    let [x, y] = core_column(&world);
    let far_column = open_column(&world, [6, 0]);
    world
        .place_beacon_directly(
            SEAT,
            point([far_column[0], far_column[1], top(&world, far_column) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a Stake");
    world
        .add_cable_target_directly(near, [0, 1])
        .expect("a cable between the seat's two Stakes");
    let crossing = [x + 1, y];
    let depth = world.rules().cable().depth_voxels;
    let z = top(&world, crossing) - depth;
    let (mut runner, _) = push_penned(world, pen);
    runner
        .world_mut()
        .request_voxel_edit(VoxelEdit::Set {
            at: [crossing[0], crossing[1], z],
            material: Material::cable(SeatId::new(1)).expect("seat 1 lays cable"),
            by: None,
        })
        .expect("filed");
    let events = run(&mut runner, SETTLE);
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutOfReach, StructureKind::Cable.id())],
        "told once: {events:?}"
    );
    let told = events
        .iter()
        .find(|event| event.kind == EventKind::BuildTargetBlocked)
        .and_then(|event| event.at)
        .map(|at| at.to_array().map(Fx::floor_voxels));
    assert_eq!(
        told,
        Some([crossing[0], crossing[1], z]),
        "told at the depth voxel, not the crossing's"
    );
}

/// The rows of the core's live build drones, in the unit table's order.
fn drone_rows(world: &World) -> Vec<usize> {
    let beacon = core(world);
    (0..world.units().kinds().len())
        .filter(|row| {
            world.units().kinds()[*row] == UnitKind::BuildDrone.id()
                && world.units().homes()[*row] == beacon
                && world.units().hit_points()[*row].is_alive()
        })
        .collect()
}

/// The class `site::class_of` gives the column `(x, y)` among `count` drones.
fn class(x: i32, y: i32, count: usize) -> usize {
    let count = i64::try_from(count).expect("a count");
    usize::try_from((i64::from(x) + i64::from(y) * 31).rem_euclid(count)).expect("a class")
}

/// Two classes of drone, one penned and one free: the wall waits for nothing
/// while the free drone has its own columns to fill, and once only the
/// penned class's columns are left it waits `out_of_reach`, told once at the
/// first of them. The free drone never takes another class's column, so this
/// is the stall the wait exists to tell.
#[test]
fn a_wall_half_out_of_reach_waits_once_only_the_unreached_columns_are_left() {
    let (mut world, pen) = fixture(Terraform::None);
    let beacon = core(&world);
    let [cx, cy] = core_column(&world);
    let free_at = point([cx + 1, cy + 1, top(&world, [cx + 1, cy + 1]) + 1]);
    world
        .field_unit(SEAT, beacon, UnitKind::BuildDrone, free_at)
        .expect("room for a second drone");
    let drones = drone_rows(&world);
    let count = drones.len();
    assert!(count >= 2, "a penned class and a free one");
    // The free drone is the last fielded, so the last rank.
    let free_class = count - 1;
    let column = open_column(&world, [5, 3]);
    let [x, y] = column;
    let width = i32::try_from(count).expect("a width") + 1;
    let tops: Vec<i32> = (x..x + width).map(|wx| top(&world, [wx, y])).collect();
    let low = *tops.iter().min().expect("columns");
    let high = *tops.iter().max().expect("columns");
    let coordinate = |axis: i32| i16::try_from(axis).expect("a coordinate");
    let wall = WallBox {
        columns: ColumnBox::new(
            [coordinate(x), coordinate(y)],
            [coordinate(x + width - 1), coordinate(y)],
        )
        .expect("a box"),
        floor: coordinate(low),
        top: coordinate(high + 2),
    };
    world
        .add_wall_target(beacon, point([x, y, high + 1]), wall)
        .expect("room");
    let (mut runner, _) = push_penned(world, pen);
    let free_filled = |world: &World| {
        (x..x + width)
            .filter(|wx| class(*wx, y, count) == free_class)
            .all(|wx| world.voxels().top_solid_z(wx, y) == Some(high + 2))
    };
    // Step a tick at a time: when the wait is told, the free drone's columns
    // are already filled.
    let mut events = Vec::new();
    for _ in 0..WORK {
        let step = run(&mut runner, 1);
        if !waits(&step).is_empty() {
            assert!(
                free_filled(runner.world()),
                "told only once the free drone's work was done"
            );
        }
        events.extend(step);
    }
    let world = runner.world();
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutOfReach, StructureKind::Wall.id())],
        "told once: {:?}",
        waits(&events)
    );
    for wx in x..x + width {
        let filled = world.voxels().top_solid_z(wx, y) == Some(high + 2);
        assert_eq!(
            filled,
            class(wx, y, count) == free_class,
            "column {wx}: the free drone's class is filled, the penned classes are not"
        );
    }
    let told = events
        .iter()
        .find(|event| event.kind == EventKind::BuildTargetBlocked)
        .expect("told");
    let [tx, ty, _] = told.at.expect("a point").to_array().map(Fx::floor_voxels);
    assert_eq!(ty, y);
    assert_ne!(
        class(tx, ty, count),
        free_class,
        "told at a column of a penned class"
    );
}

/// A structure going up that no drone can get to holds up nothing after it:
/// the drones pass it over and raise the next one, and it waits
/// `out_of_reach`. Before drones passed it over, every drone took it, stood
/// parked for good, and the structure after it was never raised.
#[test]
fn a_structure_out_of_reach_holds_up_no_structure_after_it() {
    let mut world = world();
    world.set_treasury(SEAT, Money::new(RICH));
    let beacon = core(&world);
    world.set_build_settings_directly(
        beacon,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: false,
            terraform: Terraform::None,
        },
    );
    let walled = open_column(&world, [8, 4]);
    let open = open_column(&world, [-5, -3]);
    for [x, y] in [walled, open] {
        world
            .add_target(
                beacon,
                StructureKind::Sentry.id(),
                point([x, y, top(&world, [x, y]) + 1]),
            )
            .expect("room");
    }
    // The ring stands around the first structure's column, so no place
    // beside it can be walked to; the drones stand outside it.
    let walls = ring(&world, walled);
    for row in drone_rows(&world) {
        let [ux, uy, _] = world.units().positions()[row].map(Fx::floor_voxels);
        assert!(
            (ux - walled[0]).abs().max((uy - walled[1]).abs()) > RING[1],
            "a drone starts inside the ring"
        );
    }
    let plan = Plan::compile(&playbook(&idle()), &rules()).expect("compiles");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    set_all(runner.world_mut(), &walls, Material::STONE);
    let events = run(&mut runner, WORK);
    let completed: Vec<[i32; 2]> = events
        .iter()
        .filter(|event| event.kind == EventKind::StructureCompleted)
        .filter_map(|event| event.at)
        .map(|at| {
            let [ax, ay, _] = at.to_array().map(Fx::floor_voxels);
            [ax, ay]
        })
        .collect();
    assert_eq!(completed, vec![open], "the second structure is raised");
    assert_eq!(
        waits(&events),
        vec![(TargetBlocked::OutOfReach, StructureKind::Sentry.id())],
        "the first waits, told once"
    );
    assert_eq!(
        runner.world().targets().blocked(),
        [TargetBlocked::OutOfReach.id(), 0]
    );
}

/// One wall row of a Build list for `set_mandate_settings`: the columns
/// `x..=x + 2` of row `y`, from `low` to `top`, anchored at `z` on its first
/// column.
fn wall_list_row([x, y]: [i32; 2], low: i32, top: i32, z: i32) -> String {
    let hx = x + 2;
    format!(
        r#"{{"blueprint_id":"wall","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}},"wall_box":{{"min":{{"x":{x},"y":{y},"z":{low}}},"max":{{"x":{hx},"y":{y},"z":{top}}}}}}}"#,
    )
}

/// A visit to `b_00` rewriting its whole Build list as `targets`.
fn rewrite(targets: &str) -> String {
    format!(
        r#"{{"label":"rewrite","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":[{{"set_mandate_settings":{{"build":{{"targets":[{targets}]}}}}}}]}},"timeout_ms":120000,"on_fail":{{"action":"SKIP"}}}}"#
    )
}

/// A hold of `ms` between visits.
fn hold(ms: u32) -> String {
    format!(r#"{{"label":"wait","hold":{{"ms":{ms}}}}}"#)
}

/// A wall waiting `out_of_reach` and written again the same is not told
/// again (decisions-log item 246 (3)); written again with another box at the
/// same anchor, it is a new wall target, and its wait is told afresh.
#[test]
fn a_wall_written_again_keeps_its_wait_and_one_with_a_new_box_is_told_again() {
    let (world, pen) = fixture(Terraform::None);
    let column = open_column(&world, [5, 3]);
    let tops: Vec<i32> = (column[0]..=column[0] + 2)
        .map(|wx| top(&world, [wx, column[1]]))
        .collect();
    let low = *tops.iter().min().expect("columns");
    let high = *tops.iter().max().expect("columns");
    // The same anchor for both boxes: the list carries a wall by its anchor.
    let first = wall_list_row(column, low, high + 2, high + 1);
    let taller = wall_list_row(column, low, high + 3, high + 1);
    let route = [
        rewrite(&first),
        hold(10_000),
        rewrite(&first),
        hold(10_000),
        rewrite(&taller),
        hold(10_000),
    ]
    .join(",");
    let walls = ring(&world, pen);
    let plan = Plan::compile(&playbook(&route), &rules()).expect("compiles");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    set_all(runner.world_mut(), &walls, Material::STONE);
    let events = run(&mut runner, 2_400);
    let visits: Vec<_> = events
        .iter()
        .filter(|event| event.kind == EventKind::VisitEnded)
        .map(|event| event.tick)
        .collect();
    assert_eq!(visits.len(), 3, "all three visits ran: {events:?}");
    let told: Vec<_> = events
        .iter()
        .filter(|event| event.kind == EventKind::BuildTargetBlocked)
        .map(|event| event.tick)
        .collect();
    assert_eq!(
        waits(&events),
        vec![
            (TargetBlocked::OutOfReach, StructureKind::Wall.id()),
            (TargetBlocked::OutOfReach, StructureKind::Wall.id()),
        ],
        "told for the first wall and for the new box, not for the same wall again"
    );
    assert!(
        told[0] < visits[1],
        "the first wait is told before the same wall is written again"
    );
    assert!(
        told[1] > visits[2],
        "the second is told after the new box is written"
    );
}
