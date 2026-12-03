// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Holdfast's slice 3 (S4's plan, step 4; `docs/design/holdfast.md`, section
//! 8 and its speaking rules; decisions-log item 266): a buried cable laid by
//! build drones from a `cable` Build target, told whole once, cut and told
//! once, laid again only under `rebuild_destroyed`; the commission and the
//! strike; the joins, and Commissioned in force only while a whole cable
//! joins two Stakes on the roll; and the network worked out again after a
//! restore.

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
use pharmakos_sim::interpreter::{Plan, PlanError, StepFailed, StepFailure};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Money;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::site::{BuildSettings, Terraform};
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitKind};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::{RulesTable, World, WorldConfig};
use std::path::PathBuf;

/// The build-site tests' seed (`tests/build_site.rs`).
const SEED: u64 = 0x00C0_FFEE_0000_0001;

const SEAT: SeatId = SeatId::new(0);

/// A treasury no test here runs short of.
const RICH: i64 = 1_000_000;

/// How far east of the core the far Stake is driven, in columns.
const SPAN: i32 = 6;

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world(first_round: Option<FirstRound>) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![180_000],
            round_limit: 3,
            first_round,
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

fn column_of(world: &World, beacon: BeaconId) -> [i32; 2] {
    let row = world.beacons().row_of(beacon).expect("live").index();
    let [x, y, _] = world.beacons().positions()[row];
    [x.floor_voxels(), y.floor_voxels()]
}

fn point(at: [i32; 3]) -> [Fx; 3] {
    at.map(|axis| Fx::from_voxels(i16::try_from(axis).expect("a coordinate")))
}

fn top(world: &World, [x, y]: [i32; 2]) -> i32 {
    world.voxels().top_solid_z(x, y).expect("ground")
}

/// A rich seat 0 whose core builds, with a build drone beside it and a
/// second Stake, `b_01`, driven `SPAN` columns east of the core; `rebuild`
/// is the core's `rebuild_destroyed`.
fn fixture(first_round: Option<FirstRound>, rebuild: bool) -> (World, BeaconId, BeaconId) {
    let mut world = world(first_round);
    world.set_treasury(SEAT, Money::new(RICH));
    let near = core(&world);
    world.set_build_settings_directly(
        near,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: rebuild,
            terraform: Terraform::None,
        },
    );
    let [x, y] = column_of(&world, near);
    let stand = point([x + 1, y + 1, top(&world, [x + 1, y + 1]) + 1]);
    world
        .field_unit(SEAT, near, UnitKind::BuildDrone, stand)
        .expect("room for a drone");
    let far_column = [x + SPAN, y];
    let far = world
        .place_beacon_directly(
            SEAT,
            point([far_column[0], far_column[1], top(&world, far_column) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a Stake");
    (world, near, far)
}

fn playbook(route: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"cable\",\"author_kind\":\"HUMAN\"}},",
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
        r#"{{"label":"cable","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":[{rows}]}},"timeout_ms":120000,"on_fail":{{"action":"SKIP"}}}}"#
    )
}

/// The row that names the cable from `b_00` to `b_01`.
const LAY: &str = r#"{"add_build_target":{"target":{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_00"}},"cable_to":{"beacon_id":"b_01"}}}}"#;

/// A settings row that rewrites `b_00`'s whole Build list as the one cable
/// from `b_00` to `b_01`.
const REWRITE: &str = r#"{"set_mandate_settings":{"build":{"targets":[{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_00"}},"cable_to":{"beacon_id":"b_01"}}]}}}"#;

fn push(world: World, route: &str) -> Runner {
    let plan = Plan::compile(&playbook(route), &rules()).expect("compiles");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    runner
}

/// Step up to `ticks` ticks, keeping every event, until `until` holds.
fn run_until(runner: &mut Runner, ticks: u32, until: impl Fn(&World) -> bool) -> Vec<Event> {
    let mut seen = Vec::new();
    for _ in 0..ticks {
        if until(runner.world()) || runner.step().unwrap().is_none() {
            break;
        }
        seen.extend_from_slice(runner.events());
        runner.clear_events();
    }
    seen
}

fn of_kind(events: &[Event], kind: EventKind) -> Vec<Event> {
    events
        .iter()
        .filter(|event| event.kind == kind)
        .copied()
        .collect()
}

fn whole(world: &World) -> bool {
    !world.cables().rows().is_empty() && world.is_cable_whole(0)
}

/// The cable voxel under column `column`.
fn cable_voxel(world: &World, column: [i32; 2]) -> [i32; 3] {
    let cable = Material::cable(SEAT).expect("seat 0 lays cable");
    let [x, y] = column;
    (0..=top(world, column))
        .rev()
        .map(|z| [x, y, z])
        .find(|at| world.voxels().get(*at) == Some(cable))
        .unwrap_or_else(|| panic!("no cable under ({x}, {y})"))
}

#[test]
fn a_cable_is_laid_at_its_depth_along_its_run_and_told_whole_once() {
    let (world, near, far) = fixture(None, false);
    let mut runner = push(world, &visit(LAY));
    let events = run_until(&mut runner, 4_000, whole);
    let world = runner.world();
    assert!(whole(world), "the cable is laid: {events:?}");
    let told = of_kind(&events, EventKind::CableWhole);
    assert_eq!(told.len(), 1, "told once");
    assert_eq!(told[0].seat, Some(SEAT));
    assert_eq!(told[0].subject, AssetId::of_beacon(near).ok());
    assert_eq!(
        told[0].value,
        i64::from(AssetId::of_beacon(far).expect("a beacon").raw())
    );
    let [x, y] = column_of(world, near);
    let depth = world.rules().cable().depth_voxels;
    for dx in 1..SPAN {
        let at = cable_voxel(world, [x + dx, y]);
        assert!(
            at[2] <= top(world, [x + dx, y]) - depth,
            "the cable lies {depth} below the ground at column {dx}"
        );
    }
    assert_eq!(world.cables().rows().len(), 1);
    assert!(world.cables().rows()[0].ever_whole);
    assert!(
        !world.is_joined(near),
        "a cable to a Stake not on the roll carries nothing"
    );
    assert_eq!(world.grade_in_force(near), Some(Grade::Unkeyed));
}

#[test]
fn two_commissioned_stakes_joined_by_whole_cable_are_commissioned_and_a_cut_sets_them_apart() {
    let (mut world, near, far) = fixture(None, false);
    for stake in [near, far] {
        assert!(world.press_directly(stake, Press::Vouch));
        assert!(world.press_directly(stake, Press::Commission));
    }
    let mut runner = push(world, &visit(LAY));
    let _ = run_until(&mut runner, 4_000, whole);
    // The joins are worked out at the tick's end that found the cable whole.
    let _ = run_until(&mut runner, 1, |_| false);
    assert_eq!(
        runner.world().grade_in_force(near),
        Some(Grade::Commissioned)
    );
    assert_eq!(
        runner.world().grade_in_force(far),
        Some(Grade::Commissioned)
    );
    assert_eq!(
        runner.world().pressed_grade(near),
        Some(Grade::Commissioned)
    );

    // A cut in the middle of the run, by an edit nobody's.
    let [x, y] = column_of(runner.world(), near);
    let middle = [x + 3, y];
    let at = cable_voxel(runner.world(), middle);
    runner
        .world_mut()
        .request_voxel_edit(VoxelEdit::Set {
            at,
            material: Material::AIR,
            by: None,
        })
        .expect("filed");
    let events = run_until(&mut runner, 400, |_| false);
    let cuts = of_kind(&events, EventKind::CableCut);
    assert_eq!(cuts.len(), 1, "a cut is told once: {events:?}");
    assert_eq!(cuts[0].subject, AssetId::of_beacon(near).ok());
    let world = runner.world();
    assert_eq!(
        world.grade_in_force(near),
        Some(Grade::Vouched),
        "set apart, it works as Vouched"
    );
    assert_eq!(world.grade_in_force(far), Some(Grade::Vouched));
    assert_eq!(
        world.pressed_grade(near),
        Some(Grade::Commissioned),
        "the record keeps the commission"
    );
    assert!(
        of_kind(&events, EventKind::CableWhole).is_empty(),
        "without rebuild_destroyed nothing lays the cut length again"
    );
}

#[test]
fn a_cut_length_is_laid_again_under_rebuild_destroyed() {
    let (mut world, near, far) = fixture(None, true);
    for stake in [near, far] {
        assert!(world.press_directly(stake, Press::Vouch));
        assert!(world.press_directly(stake, Press::Commission));
    }
    let mut runner = push(world, &visit(LAY));
    let _ = run_until(&mut runner, 4_000, whole);
    let [x, y] = column_of(runner.world(), near);
    let at = cable_voxel(runner.world(), [x + 2, y]);
    runner
        .world_mut()
        .request_voxel_edit(VoxelEdit::Set {
            at,
            material: Material::AIR,
            by: None,
        })
        .expect("filed");
    let mut events = run_until(&mut runner, 2, |_| false);
    events.extend(run_until(&mut runner, 2_000, |world| {
        world.grade_in_force(near) == Some(Grade::Commissioned) && whole(world)
    }));
    assert_eq!(of_kind(&events, EventKind::CableCut).len(), 1);
    assert_eq!(
        of_kind(&events, EventKind::CableWhole).len(),
        1,
        "re-laid and told: {events:?}"
    );
}

#[test]
fn a_commission_needs_a_hand_vouch_and_a_strike_takes_it_off() {
    // Cold start: the core holds no vouch, so the commission fails.
    let (world, _, _) = fixture(None, false);
    let mut runner = push(world, &visit(r#"{"press":{"kind":"COMMISSION"}}"#));
    let events = run_until(&mut runner, 3_000, |_| false);
    let failed: Vec<StepFailure> = of_kind(&events, EventKind::StepFailed)
        .iter()
        .filter(|event| event.seat == Some(SEAT))
        .map(|event| StepFailed::decode(event.value).expect("decodes").reason)
        .collect();
    assert!(
        failed.contains(&StepFailure::NotVouchedByHand),
        "{failed:?}"
    );
    assert!(of_kind(&events, EventKind::StakeCommissioned).is_empty());

    // Home vouched: the core carries a hand vouch, so it is put on the roll
    // and taken off again, each told once; pressed twice, nothing more.
    let (world, near, _) = fixture(Some(FirstRound::HomeVouched), false);
    let rows = [
        r#"{"press":{"kind":"COMMISSION"}}"#,
        r#"{"press":{"kind":"COMMISSION"}}"#,
        r#"{"press":{"kind":"STRIKE"}}"#,
        r#"{"press":{"kind":"STRIKE"}}"#,
    ]
    .join(",");
    let mut runner = push(world, &visit(&rows));
    let events = run_until(&mut runner, 3_000, |_| false);
    assert_eq!(of_kind(&events, EventKind::StakeCommissioned).len(), 1);
    assert_eq!(of_kind(&events, EventKind::StakeStruck).len(), 1);
    assert_eq!(runner.world().pressed_grade(near), Some(Grade::Vouched));
}

#[test]
fn a_restored_world_works_the_network_out_again() {
    let (mut world, near, far) = fixture(None, false);
    for stake in [near, far] {
        assert!(world.press_directly(stake, Press::Vouch));
        assert!(world.press_directly(stake, Press::Commission));
    }
    let mut runner = push(world, &visit(LAY));
    let _ = run_until(&mut runner, 4_000, whole);
    let _ = run_until(&mut runner, 1, |_| false);
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut resumed = Runner::new(fixture(None, false).0).unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&saved).expect("the save restores");
    assert_eq!(resumed.world().cables(), runner.world().cables());
    assert_eq!(
        resumed.world().grade_in_force(near),
        Some(Grade::Commissioned),
        "the joins are worked out again from the restored voxels"
    );
    for tick in 0..40 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a, b, "tick {tick} after the restore");
    }
}

#[test]
fn a_cable_target_names_two_different_stakes_of_ones_own() {
    let refused = |row: &str| Plan::compile(&playbook(&visit(row)), &rules()).expect_err("refused");
    let same = r#"{"add_build_target":{"target":{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_01"}},"cable_to":{"beacon_id":"b_01"}}}}"#;
    assert!(matches!(refused(same), PlanError::CableEnds(_)));
    let foreign = r#"{"add_build_target":{"target":{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_00"}},"cable_to":{"beacon_id":"e_01"}}}}"#;
    assert!(matches!(refused(foreign), PlanError::CableEnds(_)));
    let voxel = r#"{"add_build_target":{"target":{"blueprint_id":"cable","anchor":{"voxel":{"x":1,"y":1,"z":1}},"cable_to":{"beacon_id":"b_01"}}}}"#;
    assert!(matches!(refused(voxel), PlanError::CableEnds(_)));
    let off = r#"{"add_build_target":{"target":{"blueprint_id":"autocannon","anchor":{"voxel":{"x":1,"y":1,"z":1}},"cable_to":{"beacon_id":"b_01"}}}}"#;
    assert!(matches!(refused(off), PlanError::CableToOffACable { .. }));
}

/// A diagonal run written from its higher id end is laid along the same
/// columns wholeness reads, and becomes whole (the run is the named cable's,
/// from its lower id end, whichever end a target writes first).
#[test]
fn a_diagonal_cable_written_from_its_far_end_becomes_whole() {
    let mut world = world(None);
    world.set_treasury(SEAT, Money::new(RICH));
    let near = core(&world);
    world.set_build_settings_directly(
        near,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: false,
            terraform: Terraform::None,
        },
    );
    let [x, y] = column_of(&world, near);
    let stand = point([x + 1, y + 1, top(&world, [x + 1, y + 1]) + 1]);
    world
        .field_unit(SEAT, near, UnitKind::BuildDrone, stand)
        .expect("room for a drone");
    let far_column = [x + 5, y + 3];
    world
        .place_beacon_directly(
            SEAT,
            point([far_column[0], far_column[1], top(&world, far_column) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a Stake");
    let reversed = r#"{"add_build_target":{"target":{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_01"}},"cable_to":{"beacon_id":"b_00"}}}}"#;
    let mut runner = push(world, &visit(reversed));
    let events = run_until(&mut runner, 4_000, whole);
    assert!(whole(runner.world()), "laid whole: {events:?}");
    assert_eq!(of_kind(&events, EventKind::CableWhole).len(), 1);
}

/// A cable whose run leaves the Build Stake's holding (S4's slice 3): the
/// drones lay what lies inside and the target waits `outside_sphere`, told
/// once at its first gap, and told no second time while it still waits, nor
/// when a later visit writes the same cable again (decisions-log item 246:
/// the same target written again keeps its wait).
#[test]
fn a_run_that_leaves_the_holding_waits_outside_the_sphere_at_its_first_gap() {
    let mut world = world(None);
    world.set_treasury(SEAT, Money::new(RICH));
    let near = core(&world);
    world.set_build_settings_directly(
        near,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: false,
            terraform: Terraform::None,
        },
    );
    let [x, y] = column_of(&world, near);
    let stand = point([x + 1, y + 1, top(&world, [x + 1, y + 1]) + 1]);
    world
        .field_unit(SEAT, near, UnitKind::BuildDrone, stand)
        .expect("room for a drone");
    let radius = i32::from(rules().sphere_radius_voxels());
    let far_column = [x + radius + 4, y];
    world
        .place_beacon_directly(
            SEAT,
            point([far_column[0], far_column[1], top(&world, far_column) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a Stake");
    // The cable written, then the Build list rewritten whole with the same
    // cable by a second visit once the first wait has been told.
    let route = format!(
        r#"{},{{"label":"wait","hold":{{"ms":{HOLD_MS}}}}},{}"#,
        visit(LAY),
        visit(REWRITE)
    );
    let mut runner = push(world, &route);
    let events = run_until(&mut runner, 6_000, |_| false);
    let waits = of_kind(&events, EventKind::BuildTargetBlocked);
    assert_eq!(waits.len(), 1, "told once: {waits:?}");
    let outside = i64::from(pharmakos_sim::mandate::TargetBlocked::OutsideSphere.id());
    let cable = i64::from(pharmakos_sim::tables::StructureKind::Cable.id());
    assert_eq!(waits[0].value, outside | (cable << 8));
    assert_eq!(waits[0].seat, Some(SEAT));
    let visits = of_kind(&events, EventKind::VisitEnded);
    assert_eq!(visits.len(), 2, "both visits ran: {visits:?}");
    assert!(
        visits[1].tick > waits[0].tick,
        "the second visit came after the wait was told: {visits:?} {waits:?}"
    );
    let world = runner.world();
    assert!(
        world.targets().blocked().iter().any(|reason| *reason != 0),
        "and the target still waits"
    );
    assert!(!whole(world), "the run is never whole");
    // The drones laid every column up to the first gap, and the wait, whose
    // reason is the sphere's, is told there.
    let gap = (1..radius + 4)
        .find(|dx| !pharmakos_sim::cable::column_holds(world.voxels(), SEAT, [x + dx, y]))
        .expect("a gap");
    assert_eq!(
        waits[0].at.map(|at| at.x),
        Some(Fx::from_voxels(i16::try_from(x + gap).expect("on the map"))),
        "told at the first gap"
    );
}

/// How long the route above holds between its two visits: long enough for
/// the drones to lay everything inside the holding.
const HOLD_MS: u32 = 120_000;

/// A cable target is priced by the cable voxel, not the wall voxel (decisions-log
/// item 270): the Build mandate's choice of the highest-order affordable target
/// reads `World::structure_cost`, which a cable, with no structure row as a wall
/// has none, once answered at a wall voxel's price. Held on a table where the two
/// differ.
#[test]
fn a_cable_target_is_priced_at_a_cable_voxel() {
    let mut message = rules().message().clone();
    let structures = message.structures.as_mut().expect("the structures block");
    structures.wall_cost_per_voxel = 1;
    structures.cable_cost_per_voxel = 3;
    let world = World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: RulesTable::from_message(&message).expect("the varied table loads"),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![180_000],
            round_limit: 3,
            first_round: None,
        },
    })
    .expect("the rules table describes a map");
    let cable = pharmakos_sim::tables::StructureKind::Cable;
    assert_eq!(world.structure_cost(cable), Money::new(3));
    assert_eq!(
        world.structure_cost(pharmakos_sim::tables::StructureKind::Wall),
        Money::new(1)
    );
}
