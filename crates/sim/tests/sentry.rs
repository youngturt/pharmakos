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
    BeaconId, Common, PRIORITY_HIGH, PRIORITY_NORMAL, QuarterTurns, SeatId, StructureId,
    StructureKind, UnitId, UnitKind,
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
            first_round: None,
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
    // It opens each time it turns to a target: the raider first, then
    // whatever else of seat 1's walks through nearer (its beacon's own drones
    // do), and the raider again when it is the nearest mover once more.
    let raiders: Vec<&&Event> = opened
        .iter()
        .filter(|event| (event.value >> 8) & 0xFF == i64::from(UnitKind::Raider.id()))
        .collect();
    assert!(!raiders.is_empty(), "it opened on the walking raider");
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

/// Every gun's birthright (decisions-log item 300 (1)): a raw autocannon,
/// and a core's gun armed with the raw rote, open fire on their own seat's
/// walking units, as a raw Sentry does, and never on their own seat's
/// walking Keybearer.
#[test]
fn every_raw_gun_fires_on_its_own_seats_walkers_and_spares_its_own_keybearer() {
    for at_the_core in [false, true] {
        let mut world = world_of(rules());
        let (here, home) = if at_the_core {
            let core = core(&world, seat(0));
            world
                .install_rote(
                    core,
                    pharmakos_sim::rote::Machine::Core,
                    &pharmakos_sim::rote::REACH_BASIC,
                )
                .expect("the rote table has room");
            let row = world.beacons().row_of(core).expect("the core stands");
            (world.beacons().positions()[row.index()], core)
        } else {
            let here = field(&world);
            let spot = ground(&world, here, -6, 0);
            let home = beacon(&mut world, seat(0), spot);
            world
                .raise_structure(seat(0), home, StructureKind::Autocannon, here)
                .expect("an autocannon");
            (here, home)
        };
        let gun = if at_the_core {
            "the core's gun"
        } else {
            "the autocannon"
        };
        let scout_at = ground(&world, here, -3, 4);
        let scout = unit(&mut world, seat(0), home, UnitKind::Scout, scout_at);
        let scout_to = ground(&world, here, 3, 6);
        walk(&mut world, scout, scout_to);
        let keybearer = world.commander_of(seat(0)).expect("seat 0's Keybearer");
        let key_at = ground(&world, here, 2, -3);
        assert!(world.place_unit_directly(keybearer, key_at));
        let key_to = ground(&world, here, -2, -6);
        walk(&mut world, keybearer, key_to);
        let mut runner = pushing(world);
        let mut feed = Vec::new();
        play(&mut runner, 60, &mut feed);
        let world = runner.world();
        // It opens fire on its own seat's walking units: the scout, or the
        // seat's starting drones at work beside the core. Never on the
        // Keybearer.
        let opened: Vec<&Event> = feed
            .iter()
            .filter(|event| event.kind == EventKind::FiredOnCard)
            .collect();
        assert!(!opened.is_empty(), "{gun} opened fire");
        for event in opened {
            assert_eq!(target_seat(event), 0, "{gun} fired on its own seat");
            assert_ne!(
                (event.value >> 8) & 0xFF,
                i64::from(UnitKind::Commander.id()),
                "{gun} never opened on the Keybearer"
            );
        }
        let _ = scout;
        assert_eq!(
            unit_hp(world, keybearer),
            full(world, UnitKind::Commander),
            "{gun} spared its own seat's walking Keybearer"
        );
    }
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
        .install_rote(
            home,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            &SENTRY_BASIC,
        )
        .expect("room");
    let after = world.state_hash();
    assert_ne!(before, after, "an installed rote is state");
    assert_eq!(
        world.install_rote(
            home,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            &[]
        ),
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
    let at_save = unit_hp(runner.world(), walker);
    assert!(
        at_save < full(runner.world(), UnitKind::Raider) && at_save > 0,
        "the fight is on when the world is saved: {at_save}"
    );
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
    assert!(
        unit_hp(resumed.world(), walker) < at_save,
        "the restored Sentry went on firing at the walker"
    );
}

#[test]
fn a_walker_is_a_contact_on_every_beat_of_its_walk() {
    // A walker's place changes a node at a time, on the beats its steps
    // land. It is moving on the beats between, and the gun fires every time
    // it is ready: 40 ticks at a shot every 5 is 8 shots, less the first
    // beats before the route is walked.
    let (mut world, here, _, _) = with_a_sentry(rules());
    let keybearer = world.commander_of(seat(1)).expect("seat 1's Keybearer");
    let key_at = ground(&world, here, -7, 8);
    assert!(world.place_unit_directly(keybearer, key_at));
    let key_to = ground(&world, here, 7, 8);
    walk(&mut world, keybearer, key_to);
    let shot = i32::try_from(rules().message().structures.as_ref().map_or(0, |block| {
        block
            .sentry
            .as_ref()
            .and_then(|sentry| sentry.weapon.as_ref())
            .map_or(0, |weapon| weapon.damage_hp)
    }))
    .expect("a damage");
    assert!(shot > 0);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 40, &mut feed);
    let world = runner.world();
    let lost = full(world, UnitKind::Commander) - unit_hp(world, keybearer);
    assert!(
        lost >= 6 * shot,
        "{lost} hit points in 40 ticks is fewer than six shots of {shot}"
    );
}

#[test]
fn a_sentry_never_fires_on_a_structure() {
    let (mut world, here, _, _) = with_a_sentry(rules());
    let far = ground(&world, here, 0, 40);
    let home = beacon(&mut world, seat(1), far);
    let post_at = ground(&world, here, 0, 6);
    let post = world
        .raise_structure(seat(1), home, StructureKind::SurveyPost, post_at)
        .expect("seat 1's post");
    let walker_at = ground(&world, here, -5, 9);
    let walker = unit(&mut world, seat(1), home, UnitKind::Raider, walker_at);
    let across = ground(&world, here, 5, 12);
    walk(&mut world, walker, across);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 60, &mut feed);
    let world = runner.world();
    assert!(unit_hp(world, walker) < full(world, UnitKind::Raider));
    let row = world.structures().row_of(post).expect("the post stands");
    assert_eq!(
        world.structures().hit_points()[row.index()].raw(),
        world
            .structure_max_hp(StructureKind::SurveyPost)
            .expect("a post's row")
            .raw(),
        "the nearer thing in the arc is a structure, and a Sentry's contacts are units"
    );
}

#[test]
fn a_sentrys_gun_fires_direct_or_the_table_is_refused() {
    let mut message = rules().message().clone();
    let block = message.structures.as_mut().expect("the block");
    let shell = block
        .mortar
        .as_ref()
        .and_then(|mortar| mortar.weapon.as_ref())
        .and_then(|weapon| weapon.projectile)
        .expect("the mortar's shell");
    block
        .sentry
        .as_mut()
        .and_then(|sentry| sentry.weapon.as_mut())
        .expect("the Sentry's gun")
        .projectile = Some(shell);
    let refused = RulesTable::from_message(&message).expect_err("a Sentry with a shell");
    assert!(
        refused
            .to_string()
            .contains("structures.sentry.weapon.projectile"),
        "{refused}"
    );
}

#[test]
fn a_stake_that_falls_takes_its_rotes_with_it() {
    let (mut world, _, home, _) = with_a_sentry(rules());
    world
        .install_rote(
            home,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            &SENTRY_BASIC,
        )
        .expect("room");
    world
        .request_damage(pharmakos_sim::world::DamageOrder {
            target: pharmakos_sim::world::DamageTarget::Beacon(home),
            amount: pharmakos_sim::math::quantity::Damage::new(1_000_000).expect("a damage"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .expect("files");
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 3, &mut feed);
    assert!(
        runner.world().rotes().is_empty(),
        "the Stake fell, and its rote is no longer state"
    );
}

/// How many times a feed says a Sentry opened fire.
fn openings(feed: &[Event]) -> usize {
    feed.iter()
        .filter(|event| event.kind == EventKind::FiredOnCard)
        .count()
}

#[test]
fn a_sentry_that_rested_opens_again_on_the_same_unit() {
    // Seat 1's Keybearer walks one column inside the arc and stops (a unit
    // crosses a column in some twenty ticks). While
    // it walks the gun opens once and keeps firing; when it stands still it
    // is not seen, the gun rests on its ready beats, and nothing more is
    // announced. Sent back the way it came, the same unit is opened on again:
    // `fired_on_card` is the gun opening fire, not the gun meeting a target
    // it has never fired on.
    let (mut world, here, _, _) = with_a_sentry(rules());
    let keybearer = world.commander_of(seat(1)).expect("seat 1's Keybearer");
    let from = ground(&world, here, -1, 9);
    assert!(world.place_unit_directly(keybearer, from));
    let to = ground(&world, here, 0, 9);
    walk(&mut world, keybearer, to);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 50, &mut feed);
    assert_eq!(openings(&feed), 1, "one walk, one opening");
    let stood = unit_hp(runner.world(), keybearer);
    assert!(stood < full(runner.world(), UnitKind::Commander) && stood > 0);
    play(&mut runner, 20, &mut feed);
    assert_eq!(
        unit_hp(runner.world(), keybearer),
        stood,
        "it stands still in the arc and is not seen"
    );
    assert_eq!(openings(&feed), 1, "and a resting gun announces nothing");

    // The world as it stands, with the Keybearer sent back.
    let saved = Snapshot::capture(runner.world()).expect("between ticks");
    let mut sent = world_of(rules());
    saved.restore_into(&mut sent).expect("the world restores");
    walk(&mut sent, keybearer, from);
    let again = Snapshot::capture(&sent).expect("between ticks");
    let mut resumed = Runner::new(world_of(rules())).unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&again).expect("the save restores");
    let mut after = Vec::new();
    play(&mut resumed, 50, &mut after);
    assert!(
        unit_hp(resumed.world(), keybearer) < stood,
        "it walks again and is fired on again"
    );
    assert_eq!(
        openings(&after),
        1,
        "the gun rested, so its next shot at the same unit opens fire again"
    );
}

#[test]
fn a_sentry_opens_again_in_the_next_push_on_the_unit_it_was_firing_on() {
    // A raider is still walking the arc when round 1's Push closes, and walks
    // on in round 2's. The gun never rested between its last shot of one Push
    // and its first of the next, and round 2 still opens with a
    // `fired_on_card` of its own: a recap tells the fire of its own round.
    let mut world = World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![1_000],
            round_limit: 3,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"));
    let here = field(&world);
    let spot = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), spot);
    world
        .raise_structure(seat(0), home, StructureKind::Sentry, here)
        .expect("a Sentry");
    let far = ground(&world, here, 0, 40);
    let theirs = beacon(&mut world, seat(1), far);
    let from = ground(&world, here, -8, 9);
    let walker = unit(&mut world, seat(1), theirs, UnitKind::Raider, from);
    let to = ground(&world, here, 8, 12);
    walk(&mut world, walker, to);

    let mut runner = pushing(world);
    let mut first = Vec::new();
    loop {
        let report = runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"))
            .expect("still in the Push");
        first.extend_from_slice(runner.events());
        runner.clear_events();
        if report.segment_ended {
            break;
        }
    }
    assert_eq!(openings(&first), 1, "round 1: it opens on the walker, once");
    let before = unit_hp(runner.world(), walker);
    assert!(before > 0, "the walker lives into round 2");
    assert_eq!(runner.end_recap(), Ok(true), "the recap closes");
    assert_eq!(runner.begin_push(), Ok(true), "round 2's Push begins");
    runner.clear_events();
    let mut second = Vec::new();
    play(&mut runner, 15, &mut second);
    assert!(
        unit_hp(runner.world(), walker) < before,
        "the gun goes on firing at the same walker in round 2"
    );
    assert_eq!(
        openings(&second),
        1,
        "and round 2 says so, once: it opens on its first target of the Push"
    );
}

#[test]
fn a_sentry_whose_stake_went_dark_opens_again_when_it_is_lit() {
    // Seat 1's Keybearer walks four columns through the arc, some eighty
    // ticks. The gun opens on it. Then seat 0's grid runs a deficit and the
    // brownout sheds the Sentry's Stake: the gun, ready and unable to fire,
    // deals nothing. The load falls away, the Stake is lit, and the gun fires
    // on the same unit, still walking, and says so: it opened fire again.
    let (mut world, here, home, _) = with_a_sentry(rules());
    let keybearer = world.commander_of(seat(1)).expect("seat 1's Keybearer");
    let from = ground(&world, here, -2, 9);
    assert!(world.place_unit_directly(keybearer, from));
    let to = ground(&world, here, 2, 9);
    walk(&mut world, keybearer, to);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 15, &mut feed);
    assert_eq!(openings(&feed), 1, "it opens on the walker");

    // Four beacons of high priority by the core, a Mortar on each: the
    // brownout sheds the lowest priority first, and the Sentry's Stake is of
    // normal priority.
    let core_row = runner
        .world()
        .beacons()
        .row_of(core(runner.world(), seat(0)))
        .expect("seat 0's core");
    let core_at = runner.world().beacons().positions()[core_row.index()];
    let mut mortars = Vec::new();
    for step in 0..4 {
        let at = ground(runner.world(), core_at, 6 + 5 * step, 14);
        let beacon = runner
            .world_mut()
            .place_beacon_directly(seat(0), at, MandateKind::None, PRIORITY_HIGH)
            .expect("room for a beacon");
        let spot = ground(runner.world(), core_at, 6 + 5 * step, 17);
        mortars.push(
            runner
                .world_mut()
                .raise_structure(seat(0), beacon, StructureKind::Mortar, spot)
                .expect("room for a Mortar"),
        );
    }
    let mut quiet = Vec::new();
    play(&mut runner, 2, &mut quiet);
    let home_row = runner.world().beacons().row_of(home).expect("the Stake");
    assert!(
        runner.world().beacons().dormant()[home_row.index()],
        "the fixture sheds the Sentry's Stake"
    );
    let dark = unit_hp(runner.world(), keybearer);
    quiet.clear();
    play(&mut runner, 20, &mut quiet);
    assert_eq!(
        unit_hp(runner.world(), keybearer),
        dark,
        "a dark Stake's Sentry deals nothing"
    );
    assert_eq!(openings(&quiet), 0);

    // The Mortars fall, the deficit with them, and the Stake is lit again.
    for mortar in mortars {
        runner
            .world_mut()
            .request_damage(pharmakos_sim::world::DamageOrder {
                target: pharmakos_sim::world::DamageTarget::Structure(mortar),
                amount: pharmakos_sim::math::quantity::Damage::new(1_000_000).expect("a damage"),
                by: SeatId::NEUTRAL,
                source: None,
            })
            .expect("files");
    }
    let mut after = Vec::new();
    play(&mut runner, 20, &mut after);
    assert!(
        unit_hp(runner.world(), keybearer) < dark,
        "lit again, it fires on the walker again"
    );
    assert_eq!(
        openings(&after),
        1,
        "and the first of those shots is announced: the gun opened fire again"
    );
}
