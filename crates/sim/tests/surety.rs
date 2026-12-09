// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Surety (M4; S4's plan, section 8.6, `sur0`; `docs/design/holdfast.md`,
//! section 7; decisions-log item 314): the underwrite press, a ward's Vouched
//! worked out live at each tick's end, its fall when its guarantor falls, and
//! a restore that works the wards out again.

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
use pharmakos_sim::interpreter::{Plan, StepFailed, StepFailure};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{BeaconId, PRIORITY_HIGH, PRIORITY_NORMAL, SeatId, StructureKind};
use pharmakos_sim::world::{DamageOrder, DamageTarget};
use pharmakos_sim::{RulesTable, World, WorldConfig};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0001;
const SEAT: SeatId = SeatId::new(0);
const ENEMY: SeatId = SeatId::new(1);

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world_with(first_round: FirstRound) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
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

fn column(point: [Fx; 3]) -> [i32; 2] {
    [point[0].floor_voxels(), point[1].floor_voxels()]
}

fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    let [x, y] = column(from);
    world.standing_point([x + dx, y + dy, 0])
}

/// The midpoint of the two cores: far from both, so no core's holding
/// reaches it.
fn field(world: &World) -> [Fx; 3] {
    let at = |of: SeatId| {
        let row = world.beacons().row_of(core(world, of)).expect("a core");
        world.beacons().positions()[row.index()]
    };
    let [ax, ay] = column(at(SEAT));
    let [bx, by] = column(at(ENEMY));
    world.standing_point([i32::midpoint(ax, bx), i32::midpoint(ay, by), 0])
}

fn beacon(world: &mut World, at: [Fx; 3]) -> BeaconId {
    world
        .place_beacon_directly(SEAT, at, MandateKind::Build, PRIORITY_NORMAL)
        .expect("a beacon for seat 0")
}

/// Under Warm start, in the field: a guarantor vouched by hand and
/// underwritten, a Stake six columns from it, inside its holding, and one
/// well outside it. Every Stake is entered the moment it is driven.
fn guarantor_and_two() -> (World, BeaconId, BeaconId, BeaconId) {
    let mut world = world_with(FirstRound::WarmStart);
    let here = field(&world);
    let guarantor = beacon(&mut world, here);
    let radius = i32::from(world.sphere_radius_voxels_of(guarantor));
    let inside = ground(&world, here, 6, 0);
    let ward = beacon(&mut world, inside);
    let outside = ground(&world, here, 0, radius + 12);
    let far = beacon(&mut world, outside);
    assert!(world.press_directly(guarantor, Press::Vouch));
    assert!(world.press_directly(guarantor, Press::Underwrite));
    (world, guarantor, ward, far)
}

fn pushing(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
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

fn of_kind(events: &[Event], kind: EventKind) -> Vec<Event> {
    events
        .iter()
        .filter(|event| event.kind == kind)
        .copied()
        .collect()
}

fn asset(beacon: BeaconId) -> AssetId {
    AssetId::of_beacon(beacon).expect("a beacon's asset id")
}

#[test]
fn a_stake_inside_a_guarantors_holding_is_a_ward_from_the_ticks_end() {
    let (world, guarantor, ward, far) = guarantor_and_two();
    assert_eq!(
        world.grade_in_force(ward),
        Some(Grade::Unkeyed),
        "a ward is worked out at a tick's end, not when the pledge is made"
    );
    assert!(world.is_guarantor(guarantor));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let world = runner.world();
    assert_eq!(world.grade_in_force(ward), Some(Grade::Vouched));
    assert!(world.is_warded(ward));
    assert_eq!(world.guarantors_of(ward), vec![guarantor]);
    assert_eq!(
        world.pressed_grade(ward),
        Some(Grade::Unkeyed),
        "nothing is pressed at a ward: its Vouched is worked out, never stored"
    );
    assert_eq!(world.grade_in_force(far), Some(Grade::Unkeyed));
    assert!(world.guarantors_of(far).is_empty());
    assert_eq!(
        world.grade_in_force(guarantor),
        Some(Grade::Vouched),
        "the guarantor is no ward of itself"
    );
    let covered = of_kind(&feed, EventKind::WardCovered);
    assert_eq!(covered.len(), 1, "told once: {covered:?}");
    assert_eq!(covered[0].seat, Some(SEAT));
    assert_eq!(covered[0].subject, Some(asset(ward)));
    assert_eq!(covered[0].value, i64::from(asset(guarantor).raw()));

    let mut later = Vec::new();
    play(&mut runner, 5, &mut later);
    assert!(
        of_kind(&later, EventKind::WardCovered).is_empty(),
        "a ward still covered is told nothing more"
    );
}

#[test]
fn a_ward_falls_on_the_tick_after_its_guarantor_falls() {
    let (world, guarantor, ward, _) = guarantor_and_two();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert_eq!(runner.world().grade_in_force(ward), Some(Grade::Vouched));
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(guarantor),
            amount: Damage::new(1_000_000).expect("an amount"),
            source: None,
            by: ENEMY,
        })
        .expect("the damage queue has room");
    let mut after = Vec::new();
    play(&mut runner, 2, &mut after);
    assert_eq!(runner.world().grade_in_force(ward), Some(Grade::Unkeyed));
    assert!(runner.world().guarantors_of(ward).is_empty());
    let dropped = of_kind(&after, EventKind::WardDropped);
    assert_eq!(dropped.len(), 1, "told once: {after:?}");
    assert_eq!(dropped[0].subject, Some(asset(ward)));
    assert_eq!(
        dropped[0].value,
        i64::from(asset(guarantor).raw()),
        "the line names the guarantor that covered it"
    );
}

#[test]
fn under_two_guarantors_a_ward_stands_while_either_does() {
    let (mut world, first, ward, _) = guarantor_and_two();
    let at = world.beacons().positions()[world.beacons().row_of(ward).unwrap().index()];
    let spot = ground(&world, at, 6, 0);
    let second = beacon(&mut world, spot);
    assert!(world.press_directly(second, Press::Vouch));
    assert!(world.press_directly(second, Press::Underwrite));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    assert_eq!(runner.world().guarantors_of(ward), vec![first, second]);
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(first),
            amount: Damage::new(1_000_000).expect("an amount"),
            source: None,
            by: ENEMY,
        })
        .expect("the damage queue has room");
    let mut after = Vec::new();
    play(&mut runner, 2, &mut after);
    assert_eq!(runner.world().grade_in_force(ward), Some(Grade::Vouched));
    assert_eq!(runner.world().guarantors_of(ward), vec![second]);
    assert!(
        of_kind(&after, EventKind::WardDropped).is_empty(),
        "a ward still covered by another guarantor drops nothing"
    );
}

#[test]
fn a_ward_left_outside_when_the_guarantors_spire_is_lost_falls() {
    let mut world = world_with(FirstRound::WarmStart);
    let here = field(&world);
    let guarantor = beacon(&mut world, here);
    let base = i32::from(world.sphere_radius_voxels_of(guarantor));
    let spire = world
        .raise_structure(
            SEAT,
            guarantor,
            StructureKind::ResonanceSpire,
            ground(&world, here, -4, 0),
        )
        .expect("room for a Spire");
    let grown = i32::from(world.sphere_radius_voxels_of(guarantor));
    assert!(
        grown > base,
        "the Spire grows the holding: {base} to {grown}"
    );
    // Midway between the two edges: outside the bare holding, inside the grown one.
    let midway = base + (grown - base).checked_div(2).expect("two is not zero");
    let spot = ground(&world, here, midway, 0);
    let ward = beacon(&mut world, spot);
    assert!(world.press_directly(guarantor, Press::Vouch));
    assert!(world.press_directly(guarantor, Press::Underwrite));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    assert_eq!(
        runner.world().grade_in_force(ward),
        Some(Grade::Vouched),
        "inside the grown holding"
    );
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Structure(spire),
            amount: Damage::new(1_000_000).expect("an amount"),
            source: None,
            by: ENEMY,
        })
        .expect("the damage queue has room");
    let mut after = Vec::new();
    play(&mut runner, 3, &mut after);
    assert_eq!(runner.world().grade_in_force(ward), Some(Grade::Unkeyed));
    assert_eq!(
        of_kind(&after, EventKind::WardDropped).len(),
        1,
        "told once: {after:?}"
    );
    assert!(
        runner.world().is_guarantor(guarantor),
        "the guarantor stands"
    );
}

#[test]
fn a_stake_the_ledger_has_not_entered_is_no_ward() {
    let mut world = world_with(FirstRound::ColdStart);
    let here = field(&world);
    let guarantor = beacon(&mut world, here);
    let spot = ground(&world, here, 6, 0);
    let ward = beacon(&mut world, spot);
    assert!(world.press_directly(guarantor, Press::Vouch));
    assert!(world.press_directly(guarantor, Press::Underwrite));
    assert_eq!(world.is_entered(ward), Some(false));
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert_eq!(runner.world().grade_in_force(ward), Some(Grade::Unkeyed));
    assert!(of_kind(&feed, EventKind::WardCovered).is_empty());
}

#[test]
fn a_ward_is_one_step_from_a_hand_and_never_joins_the_network() {
    let (world, _, ward, _) = guarantor_and_two();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let world = runner.world_mut();
    assert!(world.is_warded(ward));
    assert!(
        !world.press_directly(ward, Press::Underwrite),
        "a ward holds no hand vouch, so it cannot be underwritten"
    );
    assert!(
        !world.press_directly(ward, Press::Commission),
        "a ward holds no hand vouch, so it cannot be commissioned"
    );
    assert!(!world.is_joined(ward));
}

fn playbook(route: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"underwrite\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{route}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        route = route
    );
    json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
}

/// A visit to the core, `b_00`, pressing an underwrite twice.
const UNDERWRITE_VISIT: &str = r#"{"label":"pledge","interface":{"beacon":{"beacon_id":"b_00"},"rows":[{"press":{"kind":"UNDERWRITE"}},{"press":{"kind":"UNDERWRITE"}}]},"timeout_ms":120000,"on_fail":{"action":"SKIP"}}"#;

/// Seal the underwrite visit for seat 0 and play the Push out.
fn underwrite_the_core(world: World) -> (Runner, Vec<Event>) {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    let plan = Plan::compile(&playbook(UNDERWRITE_VISIT), &rules()).expect("compiles");
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    let mut seen = Vec::new();
    while runner.step().unwrap().is_some() {
        seen.extend_from_slice(runner.events());
        runner.clear_events();
    }
    seen.extend_from_slice(runner.events());
    runner.clear_events();
    (runner, seen)
}

fn failures(events: &[Event]) -> Vec<StepFailure> {
    of_kind(events, EventKind::StepFailed)
        .iter()
        .filter(|event| event.seat == Some(SEAT))
        .map(|event| StepFailed::decode(event.value).expect("decodes").reason)
        .collect()
}

#[test]
fn an_underwrite_row_pledges_a_stake_vouched_by_hand_once() {
    let world = world_with(FirstRound::WarmStart);
    let home = core(&world, SEAT);
    let (runner, feed) = underwrite_the_core(world);
    assert!(failures(&feed).is_empty(), "both rows commit: {feed:?}");
    let pledged = of_kind(&feed, EventKind::StakeUnderwritten);
    assert_eq!(
        pledged.len(),
        1,
        "the second press presses nothing: {pledged:?}"
    );
    assert_eq!(pledged[0].seat, Some(SEAT));
    assert_eq!(pledged[0].subject, Some(asset(home)));
    assert!(runner.world().is_guarantor(home));
}

#[test]
fn an_underwrite_at_a_stake_no_hand_has_vouched_fails_and_presses_nothing() {
    let world = world_with(FirstRound::ColdStart);
    let home = core(&world, SEAT);
    let (runner, feed) = underwrite_the_core(world);
    assert_eq!(
        failures(&feed),
        vec![StepFailure::NotVouchedByHand],
        "the visit's first row fails and the step is skipped: {feed:?}"
    );
    assert!(of_kind(&feed, EventKind::StakeUnderwritten).is_empty());
    assert!(!runner.world().is_guarantor(home));
}

#[test]
fn a_world_saved_with_a_ward_restores_it_and_the_same_chain() {
    let (world, guarantor, ward, _) = guarantor_and_two();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 3, &mut feed);
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut resumed =
        Runner::new(world_with(FirstRound::ColdStart)).unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&saved).expect("the save restores");
    assert!(resumed.world().is_guarantor(guarantor));
    assert_eq!(
        resumed.world().grade_in_force(ward),
        Some(Grade::Vouched),
        "the restore works the wards out again"
    );
    assert_eq!(resumed.world().guarantors_of(ward), vec![guarantor]);
    for tick in 0..20 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a, b, "tick {tick} after the restore");
        assert_eq!(
            runner.events(),
            resumed.events(),
            "tick {tick}: the restore tells no ward again"
        );
        runner.clear_events();
        resumed.clear_events();
    }
}

/// Destroy `beacon` at the next tick.
fn destroy(world: &mut World, beacon: BeaconId) {
    world
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(beacon),
            amount: Damage::new(1_000_000).expect("an amount"),
            source: None,
            by: ENEMY,
        })
        .expect("the damage queue has room");
}

#[test]
fn a_ward_drops_at_the_end_of_the_tick_its_guarantor_falls_in() {
    let (world, guarantor, ward, _) = guarantor_and_two();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    destroy(runner.world_mut(), guarantor);
    let mut first = Vec::new();
    play(&mut runner, 1, &mut first);
    assert!(
        !runner.world().is_guarantor(guarantor),
        "the damage lands in the tick"
    );
    assert_eq!(
        runner.world().grade_in_force(ward),
        Some(Grade::Unkeyed),
        "the same tick's end drops the ward, so the next tick reads it Unkeyed"
    );
    assert_eq!(of_kind(&first, EventKind::WardDropped).len(), 1);
}

#[test]
fn a_ward_that_falls_is_told_destroyed_and_never_dropped() {
    let (world, _, ward, _) = guarantor_and_two();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    destroy(runner.world_mut(), ward);
    let mut after = Vec::new();
    play(&mut runner, 2, &mut after);
    let destroyed = of_kind(&after, EventKind::BeaconDestroyed);
    assert!(
        destroyed
            .iter()
            .any(|event| event.subject == Some(asset(ward))),
        "the ward's fall is told as a fall: {after:?}"
    );
    assert!(
        of_kind(&after, EventKind::WardDropped).is_empty(),
        "a ward that fell is told by `beacon_destroyed` alone: {after:?}"
    );
}

#[test]
fn a_guarantor_that_is_dark_still_covers() {
    let (world, guarantor, ward, _) = guarantor_and_two();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    // A Mortar at the guarantor, so shedding it relieves the grid; then four
    // beacons of high priority by the core, a Mortar on each, as
    // `tests/sentry.rs` darkens a Stake: the grid runs a deficit and the
    // brownout sheds the normal-priority guarantor first.
    let guarantor_at = runner.world().beacons().positions()[runner
        .world()
        .beacons()
        .row_of(guarantor)
        .expect("the guarantor")
        .index()];
    let spot = ground(runner.world(), guarantor_at, -3, -3);
    runner
        .world_mut()
        .raise_structure(SEAT, guarantor, StructureKind::Mortar, spot)
        .expect("room for a Mortar");
    let home = core(runner.world(), SEAT);
    let core_at = runner.world().beacons().positions()[runner
        .world()
        .beacons()
        .row_of(home)
        .expect("seat 0's core")
        .index()];
    for step in 0..4 {
        let at = ground(runner.world(), core_at, 6 + 5 * step, 14);
        let post = runner
            .world_mut()
            .place_beacon_directly(SEAT, at, MandateKind::None, PRIORITY_HIGH)
            .expect("room for a beacon");
        let spot = ground(runner.world(), core_at, 6 + 5 * step, 17);
        runner
            .world_mut()
            .raise_structure(SEAT, post, StructureKind::Mortar, spot)
            .expect("room for a Mortar");
    }
    let mut after = Vec::new();
    play(&mut runner, 2, &mut after);
    let row = runner
        .world()
        .beacons()
        .row_of(guarantor)
        .expect("it stands");
    assert_eq!(
        runner.world().beacons().dormant().get(row.index()),
        Some(&true),
        "the brownout sheds the guarantor"
    );
    assert!(runner.world().is_guarantor(guarantor));
    assert_eq!(
        runner.world().grade_in_force(ward),
        Some(Grade::Vouched),
        "`holdfast.md` section 7 says a standing guarantor covers, dark or not"
    );
    assert!(of_kind(&after, EventKind::WardDropped).is_empty());
}

#[test]
fn another_seats_stake_inside_the_holding_is_no_ward() {
    let (mut world, guarantor, _, _) = guarantor_and_two();
    let at = world.beacons().positions()[world.beacons().row_of(guarantor).unwrap().index()];
    let spot = ground(&world, at, -6, 0);
    let theirs = world
        .place_beacon_directly(ENEMY, spot, MandateKind::Build, PRIORITY_NORMAL)
        .expect("a beacon for seat 1");
    assert_eq!(world.is_entered(theirs), Some(true), "Warm start enters it");
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert!(!runner.world().is_warded(theirs));
    assert_eq!(runner.world().grade_in_force(theirs), Some(Grade::Unkeyed));
    assert!(
        of_kind(&feed, EventKind::WardCovered)
            .iter()
            .all(|event| event.seat == Some(SEAT)),
        "{feed:?}"
    );
}

/// Under Warm start: the core underwritten, and a Stake of seat 0 six
/// columns from it, inside its holding, joined to it by a whole cable.
fn a_ward_beside_the_core() -> (World, BeaconId, BeaconId) {
    let mut world = world_with(FirstRound::WarmStart);
    let home = core(&world, SEAT);
    let at = world.beacons().positions()[world.beacons().row_of(home).unwrap().index()];
    let spot = ground(&world, at, 6, 0);
    let ward = beacon(&mut world, spot);
    assert!(world.press_directly(home, Press::Underwrite));
    assert!(world.lay_cable_directly(SEAT, home, ward));
    (world, home, ward)
}

/// Visits to the ward, `b_01`: an underwrite, then a commission, then a
/// vouch, each its own step.
const WARD_VISITS: &str = concat!(
    r#"{"label":"pledge","interface":{"beacon":{"beacon_id":"b_01"},"rows":[{"press":{"kind":"UNDERWRITE"}}]},"timeout_ms":120000,"on_fail":{"action":"SKIP"}},"#,
    r#"{"label":"roll","interface":{"beacon":{"beacon_id":"b_01"},"rows":[{"press":{"kind":"COMMISSION"}}]},"timeout_ms":60000,"on_fail":{"action":"SKIP"}},"#,
    r#"{"label":"vouch","interface":{"beacon":{"beacon_id":"b_01"},"rows":[{"press":{"kind":"VOUCH"}}]},"timeout_ms":60000,"on_fail":{"action":"SKIP"}}"#
);

#[test]
fn a_ward_is_neither_underwritten_nor_commissioned_and_a_hand_vouch_ends_it_quietly() {
    let (world, _, ward) = a_ward_beside_the_core();
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    let plan = Plan::compile(&playbook(WARD_VISITS), &rules()).expect("compiles");
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    let mut feed = Vec::new();
    let mut was_warded = false;
    while runner.step().unwrap().is_some() {
        feed.extend_from_slice(runner.events());
        runner.clear_events();
        let world = runner.world();
        if world.is_warded(ward) {
            assert!(
                !world.is_joined(ward),
                "a ward is never joined, whole cable or not"
            );
            was_warded = true;
        }
    }
    feed.extend_from_slice(runner.events());
    runner.clear_events();
    assert!(was_warded, "the Stake was a ward during the Push");
    assert_eq!(
        failures(&feed),
        vec![StepFailure::NotVouchedByHand, StepFailure::NotVouchedByHand],
        "the underwrite and the commission at the ward each fail: {feed:?}"
    );
    assert!(of_kind(&feed, EventKind::StakeUnderwritten).is_empty());
    assert!(of_kind(&feed, EventKind::StakeCommissioned).is_empty());
    let vouched = of_kind(&feed, EventKind::StakeVouched);
    assert_eq!(vouched.len(), 1, "{feed:?}");
    assert_eq!(vouched[0].subject, Some(asset(ward)));
    assert!(
        of_kind(&feed, EventKind::WardDropped).is_empty(),
        "a ward vouched by hand is told by `stake_vouched` alone: {feed:?}"
    );
    let world = runner.world();
    assert!(!world.is_warded(ward), "a hand vouch ends the ward");
    assert_eq!(world.grade_in_force(ward), Some(Grade::Vouched));
    assert_eq!(world.pressed_grade(ward), Some(Grade::Vouched));
}

#[test]
fn a_restored_world_drops_its_wards_as_the_one_it_was_saved_from() {
    let (world, guarantor, ward, _) = guarantor_and_two();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 3, &mut feed);
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut resumed =
        Runner::new(world_with(FirstRound::ColdStart)).unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&saved).expect("the save restores");
    destroy(runner.world_mut(), guarantor);
    destroy(resumed.world_mut(), guarantor);
    let mut told = 0;
    for tick in 0..4 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a, b, "tick {tick} after the restore");
        assert_eq!(runner.events(), resumed.events(), "tick {tick}");
        told += of_kind(runner.events(), EventKind::WardDropped)
            .iter()
            .filter(|event| event.subject == Some(asset(ward)))
            .count();
        runner.clear_events();
        resumed.clear_events();
    }
    assert_eq!(told, 1, "both worlds drop the ward once, at the same tick");
    assert_eq!(resumed.world().grade_in_force(ward), Some(Grade::Unkeyed));
}
