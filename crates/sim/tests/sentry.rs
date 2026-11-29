// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Sentry (S4's slice 1; `docs/design/holdfast.md`, section 12;
//! decisions-log items 237 and 239): a gun that fires only when a card of its
//! rote says so, at what moves in the quarter it faces, whoever's it is.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::rote::{RoteRefusal, SENTRY_BASIC};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, QuarterTurns, SeatId, StructureId, StructureKind, UnitId,
    UnitKind,
};
use pharmakos_sim::world::{World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0001;
const HOLD_FIRE: u8 = 1;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn edited(edit: impl FnOnce(&mut pharmakos_proto::gp::v1::RulesTable)) -> RulesTable {
    let mut message = rules().message().clone();
    edit(&mut message);
    RulesTable::from_message(&message).unwrap_or_else(|error| panic!("the edited table: {error}"))
}

fn world_of(rules: RulesTable) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules,
        match_settings: MatchSettings {
            segment_lengths_ms: vec![600_000],
            round_limit: 3,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn seat(raw: u8) -> SeatId {
    SeatId::new(raw)
}

fn core(world: &World, of: SeatId) -> BeaconId {
    world
        .beacons()
        .ids()
        .iter()
        .zip(world.beacons().seats())
        .filter(|(_, owner)| **owner == of.raw())
        .map(|(id, _)| *id)
        .min()
        .map_or_else(|| panic!("seat {} has a core", of.raw()), BeaconId::new)
}

fn column(point: [Fx; 3]) -> [i32; 2] {
    [point[0].floor_voxels(), point[1].floor_voxels()]
}

fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    let [x, y] = column(from);
    world.standing_point([x + dx, y + dy, 0])
}

/// The midpoint of the two cores: far from both, out of either core's reach.
fn field(world: &World) -> [Fx; 3] {
    let at = |of: SeatId| {
        let row = world.beacons().row_of(core(world, of)).expect("a core");
        world.beacons().positions()[row.index()]
    };
    let [ax, ay] = column(at(seat(0)));
    let [bx, by] = column(at(seat(1)));
    world.standing_point([i32::midpoint(ax, bx), i32::midpoint(ay, by), 0])
}

/// A beacon of `of` at `at` that holds its fire: a Sentry homed to it fires
/// all the same, because a machine that runs a rote has no rules of
/// engagement.
fn beacon(world: &mut World, of: SeatId, at: [Fx; 3]) -> BeaconId {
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

fn unit(world: &mut World, of: SeatId, home: BeaconId, kind: UnitKind, at: [Fx; 3]) -> UnitId {
    world
        .field_unit(of, home, kind, at)
        .unwrap_or_else(|| panic!("a {kind:?} for seat {}", of.raw()))
}

fn unit_hp(world: &World, id: UnitId) -> i32 {
    match world.units().row_of(id) {
        Ok(row) => world.units().hit_points()[row.index()].raw(),
        Err(_) => 0,
    }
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

/// A world with seat 0's Sentry in the field, facing north, homed to a
/// beacon six columns west of it: the world, where the Sentry stands, its
/// home and its id.
fn with_a_sentry(rules: RulesTable) -> (World, [Fx; 3], BeaconId, StructureId) {
    let mut world = world_of(rules);
    let here = field(&world);
    let spot = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), spot);
    let sentry = world
        .raise_structure(seat(0), home, StructureKind::Sentry, here)
        .expect("a Sentry");
    (world, here, home, sentry)
}

/// Send `unit` walking from where it stands to `to`.
fn walk(world: &mut World, unit: UnitId, to: [Fx; 3]) {
    world.send_unit_directly(unit.raw(), to);
}

/// The seat of the unit a `fired_on_card` event names: its value's third
/// byte.
fn target_seat(event: &Event) -> i64 {
    (event.value >> 16) & 0xFF
}

fn full(world: &World, kind: UnitKind) -> i32 {
    world.unit_max_hp(kind).raw()
}

#[test]
fn a_sentry_shoots_what_moves_in_its_arc_and_never_what_stands_still() {
    let (mut world, here, _, _) = with_a_sentry(rules());
    // Seat 1's raiders, both inside the arc and the range: one stands at its
    // home, one walks across the arc.
    let still_at = ground(&world, here, 3, 8);
    let still_home = beacon(&mut world, seat(1), still_at);
    let still = unit(&mut world, seat(1), still_home, UnitKind::Raider, still_at);
    let walker_at = ground(&world, here, -4, 9);
    let walker = unit(&mut world, seat(1), still_home, UnitKind::Raider, walker_at);
    let across = ground(&world, here, 4, 12);
    walk(&mut world, walker, across);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 60, &mut feed);
    let world = runner.world();
    assert!(
        unit_hp(world, walker) < full(world, UnitKind::Raider),
        "the raider that walked through the arc was shot"
    );
    assert_eq!(
        unit_hp(world, still),
        full(world, UnitKind::Raider),
        "the raider that stood still was never seen: the sensor reads motion only"
    );
    let opened: Vec<&Event> = feed
        .iter()
        .filter(|event| event.kind == EventKind::FiredOnCard)
        .collect();
    // It opens once on each target it fires on: the raider first, and then
    // whatever else of seat 1's walks through (its beacon's own drones do).
    let raiders: Vec<&&Event> = opened
        .iter()
        .filter(|event| (event.value >> 8) & 0xFF == i64::from(UnitKind::Raider.id()))
        .collect();
    assert_eq!(raiders.len(), 1, "it opened on the walking raider, once");
    let value = raiders[0].value;
    assert_eq!(value & 0xFF, 1, "card 1");
    assert_eq!((value >> 16) & 0xFF, 1, "the target's seat");
    assert_eq!(raiders[0].seat, Some(seat(0)), "the Sentry's seat");
    assert!(
        opened.iter().all(|event| target_seat(event) == 1),
        "nothing of its own seat's moved in the arc"
    );
    assert_eq!(world.event_bus().dropped(), 0);
}

#[test]
fn a_sentry_sees_only_the_quarter_it_faces() {
    let (mut world, here, _, sentry) = with_a_sentry(rules());
    // Turned to face east: a raider walking north of it is behind its side.
    assert!(world.turn_structure(sentry, QuarterTurns::new(1).expect("east")));
    let far = ground(&world, here, 0, 40);
    let home = beacon(&mut world, seat(1), far);
    let north_at = ground(&world, here, -1, 6);
    let north = unit(&mut world, seat(1), home, UnitKind::Raider, north_at);
    let north_to = ground(&world, here, 1, 12);
    walk(&mut world, north, north_to);
    let east_at = ground(&world, here, 6, -2);
    let east = unit(&mut world, seat(1), home, UnitKind::Raider, east_at);
    let east_to = ground(&world, here, 12, 2);
    walk(&mut world, east, east_to);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 60, &mut feed);
    let world = runner.world();
    assert_eq!(
        unit_hp(world, north),
        full(world, UnitKind::Raider),
        "outside the quarter it faces"
    );
    assert!(
        unit_hp(world, east) < full(world, UnitKind::Raider),
        "inside the quarter it faces"
    );
}

#[test]
fn a_raw_sentry_shoots_its_own_seats_drone_and_spares_its_own_keybearer() {
    let (mut world, here, home, _) = with_a_sentry(rules());
    let drone_at = ground(&world, here, -3, 7);
    let drone = unit(&mut world, seat(0), home, UnitKind::Scout, drone_at);
    let drone_to = ground(&world, here, 3, 10);
    walk(&mut world, drone, drone_to);
    let keybearer = world.commander_of(seat(0)).expect("seat 0's Keybearer");
    let key_at = ground(&world, here, -2, 5);
    assert!(world.place_unit_directly(keybearer, key_at));
    let key_to = ground(&world, here, 2, 11);
    walk(&mut world, keybearer, key_to);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 60, &mut feed);
    let world = runner.world();
    assert!(
        unit_hp(world, drone) < full(world, UnitKind::Scout),
        "a raw sensor cannot tell friend from foe: the seat's own scout was shot"
    );
    assert_eq!(
        unit_hp(world, keybearer),
        full(world, UnitKind::Commander),
        "its own seat's Keybearer is no contact: the birthright"
    );
    let own = feed
        .iter()
        .filter(|event| event.kind == EventKind::FiredOnCard)
        .all(|event| target_seat(event) == 0);
    assert!(own, "every shot it opened was on its own seat's unit");
}

#[test]
fn another_seats_keybearer_is_a_contact_like_any_unit() {
    let (mut world, here, _, _) = with_a_sentry(rules());
    let keybearer = world.commander_of(seat(1)).expect("seat 1's Keybearer");
    let key_at = ground(&world, here, -2, 5);
    assert!(world.place_unit_directly(keybearer, key_at));
    let key_to = ground(&world, here, 2, 11);
    walk(&mut world, keybearer, key_to);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 40, &mut feed);
    let world = runner.world();
    assert!(unit_hp(world, keybearer) < full(world, UnitKind::Commander));
}

#[test]
fn point_seventys_other_answer_is_the_row_written_true() {
    let rules = edited(|table| {
        table
            .structures
            .as_mut()
            .expect("the structures block")
            .sentry_fires_on_own_keybearer = true;
    });
    let (mut world, here, _, _) = with_a_sentry(rules);
    let keybearer = world.commander_of(seat(0)).expect("seat 0's Keybearer");
    let key_at = ground(&world, here, -2, 5);
    assert!(world.place_unit_directly(keybearer, key_at));
    let key_to = ground(&world, here, 2, 11);
    walk(&mut world, keybearer, key_to);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 40, &mut feed);
    let world = runner.world();
    assert!(
        unit_hp(world, keybearer) < full(world, UnitKind::Commander),
        "with the row true a Sentry fires on its own seat's Keybearer"
    );
}

#[test]
fn a_sentry_rules_table_without_its_gun_is_refused() {
    let mut message = rules().message().clone();
    if let Some(sentry) = message
        .structures
        .as_mut()
        .and_then(|block| block.sentry.as_mut())
    {
        sentry.weapon = None;
    }
    assert!(RulesTable::from_message(&message).is_err());
    let mut message = rules().message().clone();
    message.structures.as_mut().expect("the block").sentry = None;
    assert!(RulesTable::from_message(&message).is_err());
}

#[test]
fn an_installed_rote_is_hashed_and_survives_save_and_restore() {
    let (mut world, _, home, _) = with_a_sentry(rules());
    let before = world.state_hash();
    world
        .install_rote(home, StructureKind::Sentry, &SENTRY_BASIC)
        .expect("room");
    let after = world.state_hash();
    assert_ne!(before, after, "an installed rote is state");
    assert_eq!(
        world.install_rote(home, StructureKind::Sentry, &[]),
        Err(RoteRefusal::CardCount)
    );
    assert_eq!(world.state_hash(), after, "a refused install wrote nothing");
    let bytes = Snapshot::capture(&world)
        .expect("a world between ticks")
        .to_bytes()
        .expect("the save encodes");
    let read = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut restored = world_of(rules());
    read.restore_into(&mut restored).expect("the save restores");
    assert_eq!(restored.state_hash(), after);
    assert_eq!(restored.rotes().rows(), world.rotes().rows());
}

#[test]
fn a_world_saved_mid_fight_and_restored_fires_as_the_one_that_never_stopped() {
    // The motion sensor's memory of where each unit stood is scratch, filled
    // when a tick opens from positions the hash covers: a restored world has
    // none until its first tick, and must agree all the same.
    let (mut world, here, _, _) = with_a_sentry(rules());
    let far = ground(&world, here, 0, 40);
    let home = beacon(&mut world, seat(1), far);
    let walker_at = ground(&world, here, -5, 9);
    let walker = unit(&mut world, seat(1), home, UnitKind::Raider, walker_at);
    let across = ground(&world, here, 5, 12);
    walk(&mut world, walker, across);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 17, &mut feed);
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut resumed = Runner::new(world_of(rules())).unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&saved).expect("the save restores");
    for tick in 0..40 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a.is_some(), b.is_some());
        assert_eq!(
            runner.world().state_hash(),
            resumed.world().state_hash(),
            "tick {tick} after the restore"
        );
    }
}
