// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lines S4's slice 3's measures are counted from (decisions-log item
//! 274; `s4-plan.md`, section 7): a voxel of cable laid, a cut told with what
//! cut it, and a Stake on the roll joined to its seat's network and set apart
//! from it (`holdfast.md`, section 3, rule 5: every rise and fall is a named
//! event).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_proto::json;
use pharmakos_sim::events::{CableCutValue, CutCause, Event, EventKind};
use pharmakos_sim::holdfast::{Grade, Press};
use pharmakos_sim::interpreter::Plan;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Money;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::site::{BuildSettings, Terraform};
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitKind};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget};
use pharmakos_sim::{RulesTable, World, WorldConfig};
use std::path::PathBuf;

/// The build-site tests' seed (`tests/build_site.rs`).
const SEED: u64 = 0x00C0_FFEE_0000_0001;

const SEAT: SeatId = SeatId::new(0);
const ENEMY: SeatId = SeatId::new(1);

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
/// second Stake, `b_01`, driven `SPAN` columns east of the core, both on
/// the roll; `rebuild` is the core's `rebuild_destroyed`.
fn fixture(rebuild: bool) -> (World, BeaconId, BeaconId) {
    let mut world = World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![180_000],
            round_limit: 3,
            first_round: None,
        },
    })
    .expect("the rules table describes a map");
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
    for stake in [near, far] {
        assert!(world.press_directly(stake, Press::Vouch));
        assert!(world.press_directly(stake, Press::Commission));
    }
    (world, near, far)
}

/// A Push whose one step visits `b_00` and names the cable to `b_01`.
fn push(world: World) -> Runner {
    let text = concat!(
        "{\"schema_version\":{\"major\":1},",
        "\"meta\":{\"title\":\"cable\",\"author_kind\":\"HUMAN\"},",
        "\"declarative\":{\"route\":[{\"label\":\"cable\",\"interface\":{\"beacon\":{\"beacon_id\":\"b_00\"},",
        "\"rows\":[{\"add_build_target\":{\"target\":{\"blueprint_id\":\"cable\",",
        "\"anchor\":{\"beacon_anchor\":{\"beacon_id\":\"b_00\"}},\"cable_to\":{\"beacon_id\":\"b_01\"}}}}]},",
        "\"timeout_ms\":120000,\"on_fail\":{\"action\":\"SKIP\"}}]},",
        "\"fallback\":{\"hold\":{\"at\":{\"safest\":{}}}},",
        "\"kind\":\"PLAYBOOK\"}"
    );
    let playbook: gp::v1::Playbook = json::decode(text).expect("the case decodes");
    let plan = Plan::compile(&playbook, &rules()).expect("compiles");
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

/// A Push that has laid the cable whole and worked its joins out.
fn joined(rebuild: bool) -> (Runner, BeaconId, BeaconId, Vec<Event>) {
    let (world, near, far) = fixture(rebuild);
    let mut runner = push(world);
    let mut events = run_until(&mut runner, 4_000, whole);
    events.extend(run_until(&mut runner, 1, |_| false));
    assert_eq!(
        runner.world().grade_in_force(near),
        Some(Grade::Commissioned)
    );
    (runner, near, far, events)
}

/// Cut the cable with `edit` and return the tick's lines and a few after.
fn cut_with(runner: &mut Runner, edit: VoxelEdit) -> Vec<Event> {
    runner.world_mut().request_voxel_edit(edit).expect("filed");
    run_until(runner, 4, |_| false)
}

fn cause_of(events: &[Event]) -> Option<CutCause> {
    let cuts = of_kind(events, EventKind::CableCut);
    assert_eq!(cuts.len(), 1, "one cut: {events:?}");
    CableCutValue::of_value(cuts[0].value)
        .expect("a cut's value reads")
        .cause
}

#[test]
fn every_voxel_laid_is_told_with_the_time_its_drone_waited_there() {
    let (_, near, _, events) = joined(false);
    let laid = of_kind(&events, EventKind::CableLaid);
    let columns = usize::try_from(SPAN - 1).expect("a span");
    assert_eq!(laid.len(), columns, "one line a voxel: {laid:?}");
    for line in &laid {
        assert_eq!(line.seat, Some(SEAT));
        assert_eq!(line.subject, AssetId::of_beacon(near).ok());
        assert_eq!(
            line.value, 0,
            "a rich seat's drone waits for nothing past its work: {line:?}"
        );
    }
}

#[test]
fn two_stakes_joined_are_told_once_each_and_set_apart_by_a_cut_and_joined_again() {
    let (mut runner, near, far, events) = joined(true);
    let told = of_kind(&events, EventKind::StakeJoined);
    let stakes = [near, far].map(|stake| AssetId::of_beacon(stake).ok());
    assert_eq!(
        told.iter().map(|line| line.subject).collect::<Vec<_>>(),
        stakes,
        "each Stake joined once, in the beacon table's order"
    );
    assert!(told.iter().all(|line| line.seat == Some(SEAT)));
    assert!(of_kind(&events, EventKind::StakeSetApart).is_empty());

    let [x, y] = column_of(runner.world(), near);
    let at = cable_voxel(runner.world(), [x + 2, y]);
    let mut events = cut_with(
        &mut runner,
        VoxelEdit::Set {
            at,
            material: Material::AIR,
            by: None,
        },
    );
    assert_eq!(cause_of(&events), Some(CutCause::NoSeat));
    let apart = of_kind(&events, EventKind::StakeSetApart);
    assert_eq!(
        apart.iter().map(|line| line.subject).collect::<Vec<_>>(),
        stakes,
        "both set apart by the cut: {events:?}"
    );
    let cut_at = events
        .iter()
        .position(|line| line.kind == EventKind::CableCut)
        .expect("cut");
    let apart_at = events
        .iter()
        .position(|line| line.kind == EventKind::StakeSetApart)
        .expect("apart");
    assert!(cut_at < apart_at, "the cut is told before what it caused");

    events.extend(run_until(&mut runner, 2_000, |world| {
        world.grade_in_force(near) == Some(Grade::Commissioned)
    }));
    events.extend(run_until(&mut runner, 1, |_| false));
    assert_eq!(
        of_kind(&events, EventKind::StakeJoined).len(),
        2,
        "joined again"
    );
    assert_eq!(
        of_kind(&events, EventKind::CableLaid).len(),
        1,
        "one voxel re-laid"
    );
}

#[test]
fn a_stake_struck_from_the_roll_is_not_told_set_apart_and_its_partner_is() {
    let (world, near, far) = fixture(false);
    let mut runner = push(world);
    let _ = run_until(&mut runner, 4_000, whole);
    let _ = run_until(&mut runner, 1, |_| false);
    assert!(runner.world_mut().press_directly(far, Press::Strike));
    let events = run_until(&mut runner, 2, |_| false);
    let apart = of_kind(&events, EventKind::StakeSetApart);
    assert_eq!(
        apart.iter().map(|line| line.subject).collect::<Vec<_>>(),
        [AssetId::of_beacon(near).ok()],
        "{events:?}"
    );
}

#[test]
fn a_cut_says_what_cut_it() {
    // Own dig in the run's middle column.
    let (mut runner, near, _, _) = joined(false);
    let [x, y] = column_of(runner.world(), near);
    let at = cable_voxel(runner.world(), [x + 3, y]);
    let events = cut_with(
        &mut runner,
        VoxelEdit::Set {
            at,
            material: Material::AIR,
            by: Some(SEAT),
        },
    );
    assert_eq!(cause_of(&events), Some(CutCause::OwnDig));

    // Another seat's dig on the run.
    let (mut runner, near, _, _) = joined(false);
    let at = cable_voxel(runner.world(), [x + 3, y]);
    let events = cut_with(
        &mut runner,
        VoxelEdit::Set {
            at,
            material: Material::AIR,
            by: Some(ENEMY),
        },
    );
    assert_eq!(cause_of(&events), Some(CutCause::EnemyAimed));
    let _ = near;

    // Another seat's charge set one column off the run, its cut reaching it.
    let (mut runner, _, _, _) = joined(false);
    let at = cable_voxel(runner.world(), [x + 3, y]);
    let events = cut_with(
        &mut runner,
        VoxelEdit::Cut {
            centre: [x + 3, y + 1, at[2] - 1],
            radius: 1,
            by: Some(ENEMY),
        },
    );
    assert_eq!(cause_of(&events), Some(CutCause::EnemyStray));

    // The same charge on the run.
    let (mut runner, _, _, _) = joined(false);
    let events = cut_with(
        &mut runner,
        VoxelEdit::Cut {
            centre: [x + 3, y, at[2] - 1],
            radius: 1,
            by: Some(ENEMY),
        },
    );
    assert_eq!(cause_of(&events), Some(CutCause::EnemyAimed));

    // The seat's own charge.
    let (mut runner, _, _, _) = joined(false);
    let events = cut_with(
        &mut runner,
        VoxelEdit::Cut {
            centre: [x + 3, y + 1, at[2] - 1],
            radius: 1,
            by: Some(SEAT),
        },
    );
    assert_eq!(cause_of(&events), Some(CutCause::OwnBlast));

    // Another seat's shell on the run.
    let (mut runner, _, _, _) = joined(false);
    let events = cut_with(
        &mut runner,
        VoxelEdit::Crater {
            centre: at,
            radius: 1,
            by: Some(ENEMY),
        },
    );
    assert_eq!(cause_of(&events), Some(CutCause::EnemyAimed));

    // The seat's own dig in the ground above its cable, on the tick another
    // seat's shell beside the run takes the cable: the dig took none of it.
    let (mut runner, _, _, _) = joined(false);
    let above = [x + 3, y, top(runner.world(), [x + 3, y])];
    runner
        .world_mut()
        .request_voxel_edit(VoxelEdit::Set {
            at: above,
            material: Material::AIR,
            by: Some(SEAT),
        })
        .expect("filed");
    let events = cut_with(
        &mut runner,
        VoxelEdit::Crater {
            centre: [x + 3, y + 2, at[2]],
            radius: 2,
            by: Some(ENEMY),
        },
    );
    assert_eq!(cause_of(&events), Some(CutCause::EnemyStray));
}

#[test]
fn a_restored_world_tells_no_join_the_save_had_already_told() {
    let (runner, ..) = joined(false);
    let mut runner = runner;
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut resumed = Runner::new(fixture(false).0).unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&saved).expect("the save restores");
    for tick in 0..40 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a, b, "tick {tick} after the restore");
        assert_eq!(
            runner.events(),
            resumed.events(),
            "the same lines at tick {tick}"
        );
        runner.clear_events();
        resumed.clear_events();
    }
}

#[test]
fn a_cut_value_reads_back_and_a_line_from_before_causes_reads_as_untold() {
    let far = AssetId::new(0x0123_4567);
    for cause in CutCause::ALL {
        let value = CableCutValue {
            far,
            cause: Some(cause),
        };
        assert_eq!(CableCutValue::of_value(value.value()), Some(value));
        assert_eq!(CutCause::from_id(cause.id()), Some(cause));
    }
    let before = i64::from(far.raw());
    assert_eq!(
        CableCutValue::of_value(before),
        Some(CableCutValue { far, cause: None })
    );
    assert_eq!(CableCutValue::of_value(before | (99 << 32)), None);
    assert_eq!(CableCutValue::of_value(1 << 45), None);
}

/// Fell `stake` outright by another seat's hand, so kill credit is owed on
/// it and its row is held after it falls.
fn fell(runner: &mut Runner, stake: BeaconId) {
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(stake),
            amount: pharmakos_sim::math::quantity::Damage::new(1_000_000).expect("an amount"),
            source: None,
            by: ENEMY,
        })
        .expect("the damage queue has room");
}

/// A unit of the other seat, fielded beside its own core, for a mark.
fn enemy_unit(world: &mut World) -> u32 {
    let row = world
        .beacons()
        .row_of_ordinal(ENEMY, 0)
        .expect("the other seat has a core");
    let home = BeaconId::new(u32::try_from(row).expect("a beacon row"));
    let [x, y] = column_of(world, home);
    let stand = point([x + 1, y + 1, top(world, [x + 1, y + 1]) + 1]);
    world
        .field_unit(ENEMY, home, UnitKind::BuildDrone, stand)
        .expect("room for a drone")
        .raw()
}

/// Decisions-log item 275: a Stake that falls leaves its network on the tick
/// it falls, though its row is held while kill credit is owed on it (and a
/// seat's founding Stake's for good). On that tick its partner is set apart
/// and works as Vouched, once; the fallen Stake is told by its own line and
/// not as set apart; the cable between them is forgotten, and the marks it
/// posted lapse. A save taken after the fall plays on as the unbroken run.
#[test]
fn a_fallen_stake_leaves_its_network_on_the_tick_it_falls() {
    for (fallen_is_core, label) in [(true, "the founding Stake"), (false, "a driven Stake")] {
        let (mut runner, near, far, _) = joined(false);
        let (fallen, partner) = if fallen_is_core {
            (near, far)
        } else {
            (far, near)
        };
        let contact = enemy_unit(runner.world_mut());
        assert!(runner.world_mut().post_mark_directly(SEAT, contact, fallen));
        fell(&mut runner, fallen);
        let events = run_until(&mut runner, 40, |_| false);
        let destroyed = of_kind(&events, EventKind::BeaconDestroyed);
        assert_eq!(
            destroyed
                .iter()
                .map(|line| line.subject)
                .collect::<Vec<_>>(),
            [AssetId::of_beacon(fallen).ok()],
            "{label}: {events:?}"
        );
        let apart = of_kind(&events, EventKind::StakeSetApart);
        assert_eq!(
            apart.iter().map(|line| line.subject).collect::<Vec<_>>(),
            [AssetId::of_beacon(partner).ok()],
            "{label}: only the standing partner is set apart, once: {events:?}"
        );
        assert_eq!(
            apart[0].tick, destroyed[0].tick,
            "{label}: set apart on the tick of the fall"
        );
        assert_eq!(
            runner.world().grade_in_force(partner),
            Some(Grade::Vouched),
            "{label}: the partner works as Vouched"
        );
        // A founding Stake's row is held for good: the case where a held
        // row once kept a fallen Stake in its network.
        if fallen_is_core {
            assert!(
                runner.world().beacons().row_of(fallen).is_ok(),
                "{label}: the fallen Stake's row is still held"
            );
        }
        assert!(
            runner.world().cables().rows().is_empty(),
            "{label}: the cable to a fallen Stake is forgotten"
        );
        assert!(
            runner
                .world()
                .marks()
                .rows()
                .iter()
                .all(|mark| mark.poster != fallen),
            "{label}: a fallen Stake's marks lapse"
        );

        // A save taken after the fall plays on as the unbroken run.
        let bytes = Snapshot::capture(runner.world())
            .expect("between ticks")
            .to_bytes()
            .expect("the save encodes");
        let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
        let mut resumed = Runner::new(fixture(false).0).unwrap_or_else(|error| panic!("{error}"));
        resumed.restore(&saved).expect("the save restores");
        for tick in 0..40 {
            let a = runner.step().expect("the tick runs");
            let b = resumed.step().expect("the tick runs");
            assert_eq!(a, b, "{label}: tick {tick} after the restore");
            assert_eq!(runner.events(), resumed.events(), "{label}: tick {tick}");
            runner.clear_events();
            resumed.clear_events();
        }
    }
}
