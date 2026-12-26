// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! S2's `fire`: weapons, shells, materials, wrecks and the kill-credit split
//! (S2's plan, task `fire`; its Acceptance list, test by test, under the names
//! the plan gives them).
//!
//! Every armed structure and unit here is put in the world through a fixture
//! seam ([`World::raise_structure`], [`World::field_unit`],
//! [`World::order_shell`], [`World::request_damage`]): Build's placement of
//! the base kit is `site`'s, and raiders are fielded by Defend and Attack
//! (`dfnd`, `atk`), so no playbook reaches these arrangements yet. The two
//! staged integration tests at the end stand in for the committed scenarios of
//! the same names, which `atk`, the first lane whose playbooks reach them,
//! adds.
//!
//! Each test asserts the **rule** wherever the rule is what was decided: the
//! numbers are rules-table proposals (decision 17), the owner's at S2's demo,
//! so the tests read them from the table rather than pinning them.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use core::num::NonZeroU8;

use pharmakos_proto::gp::v1::Licence;
use pharmakos_sim::arms::Threat;
use pharmakos_sim::attack::{Aim, AttackSettings, Phase};
use pharmakos_sim::events::{Event, EventKind, KillingShot};
use pharmakos_sim::holdfast::{FirstRound, Grade, Press};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Hp};
use pharmakos_sim::rote::{Act, Card, Check, Chooser, Machine, REACH_BASIC, Reading, Shot};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::study::Line;
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{BlastLevels, Material, VoxelEdit};
use pharmakos_sim::world::{CombatDrop, DamageOrder, DamageTarget, World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0001;

/// `MandateSettings.Roe`'s wire values.
const HOLD_FIRE: u8 = 1;
const RETURN_FIRE: u8 = 2;
const FREE_FIRE: u8 = 3;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

/// The committed table, edited.
fn edited(edit: impl FnOnce(&mut pharmakos_proto::gp::v1::RulesTable)) -> RulesTable {
    let mut message = rules().message().clone();
    edit(&mut message);
    RulesTable::from_message(&message).unwrap_or_else(|error| panic!("the edited table: {error}"))
}

/// The committed table edited, or the refusal.
fn try_edited(
    edit: impl FnOnce(&mut pharmakos_proto::gp::v1::RulesTable),
) -> Result<RulesTable, pharmakos_sim::RulesError> {
    let mut message = rules().message().clone();
    edit(&mut message);
    RulesTable::from_message(&message)
}

fn world_of(rules: RulesTable, seats: u32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats,
        rules,
        match_settings: MatchSettings {
            segment_lengths_ms: vec![600_000],
            round_limit: 3,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn world(seats: u32) -> World {
    world_of(rules(), seats)
}

fn seat(raw: u8) -> SeatId {
    SeatId::new(raw)
}

/// A seat's core: its lowest beacon id.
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

fn beacon_at(world: &World, beacon: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(beacon).expect("a live beacon");
    world.beacons().positions()[row.index()]
}

fn column(point: [Fx; 3]) -> [i32; 2] {
    [point[0].floor_voxels(), point[1].floor_voxels()]
}

/// The standing point `dx`, `dy` columns from `from`.
fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    let [x, y] = column(from);
    world.standing_point([x + dx, y + dy, 0])
}

/// A place far from every core: the midpoint of the two first seats' cores,
/// where nothing of either seat stands and neither core's autocannon reaches.
fn field(world: &World) -> [Fx; 3] {
    let a = beacon_at(world, core(world, seat(0)));
    let b = beacon_at(world, core(world, seat(1)));
    let [ax, ay] = column(a);
    let [bx, by] = column(b);
    world.standing_point([i32::midpoint(ax, bx), i32::midpoint(ay, by), 0])
}

/// Place a beacon of `of` at `at`, its Common settings given.
fn beacon(world: &mut World, of: SeatId, at: [Fx; 3], roe: u8) -> BeaconId {
    let id = world
        .place_beacon_directly(of, at, MandateKind::Build, PRIORITY_NORMAL)
        .unwrap_or_else(|| panic!("a beacon for seat {}", of.raw()));
    world.set_common(
        id,
        Common {
            roe,
            retreat_hp_pct: 0,
        },
    );
    id
}

fn raise(
    world: &mut World,
    of: SeatId,
    home: BeaconId,
    kind: StructureKind,
    at: [Fx; 3],
) -> StructureId {
    world
        .raise_structure(of, home, kind, at)
        .unwrap_or_else(|| panic!("a {kind:?} for seat {}", of.raw()))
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

fn structure_hp(world: &World, id: StructureId) -> i32 {
    match world.structures().row_of(id) {
        Ok(row) => world.structures().hit_points()[row.index()].raw(),
        Err(_) => 0,
    }
}

fn hit(target: DamageTarget, amount: i64, by: SeatId, source: Option<AssetId>) -> DamageOrder {
    DamageOrder {
        target,
        amount: Damage::new(amount).expect("a positive amount"),
        by,
        source,
    }
}

/// A runner in its first Push.
fn pushing(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    runner
}

/// Step `ticks` ticks, keeping every event.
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

/// How many ticks a held unit walks before it is put back ([`hold`]).
const HOLD_TICKS: u32 = 5;

/// Hold `unit` about `at`, as a host's fixture: put back at `at` every
/// [`HOLD_TICKS`] ticks, it walks on toward its home between, so a raw gun
/// reads it moving (decisions-log item 290 (3)) while it stays where the test
/// wants it. A unit away from its home walks home by itself; one at its home
/// is parked, and stands still.
fn hold(world: &mut World, unit: UnitId, at: [Fx; 3], tick: u32) {
    if tick.is_multiple_of(HOLD_TICKS) {
        assert!(world.place_unit_directly(unit, at), "the unit lives");
    }
}

/// Arm `seat`'s core: its gun starts a match stood down (decisions-log item
/// 303), and a raw rote installed at its beacon fires on motion.
fn arm_the_core(world: &mut World, of: SeatId) {
    let core = core(world, of);
    world
        .install_rote(core, Machine::Core, &REACH_BASIC)
        .expect("the rote table has room");
}

fn count(feed: &[Event], kind: EventKind) -> usize {
    feed.iter().filter(|event| event.kind == kind).count()
}

fn no_drop(world: &World) {
    assert_eq!(world.event_bus().dropped(), 0, "no event was dropped");
    assert_eq!(
        world.combat_counts().dropped_total(),
        0,
        "combat filed everything it chose"
    );
}

// ---------------------------------------------------------------------------
// Direct fire and the rules of engagement
// ---------------------------------------------------------------------------

/// A raw autocannon fires on what moves inside its reach (decisions-log item
/// 290 (3)): of two raiders walking home across its front, the one inside its
/// range dies, and the one beyond it is never touched.
#[test]
fn an_autocannon_kills_a_raider_in_range_and_not_out_of_it() {
    let mut world = world(2);
    let here = field(&world);
    let range = rules()
        .structure(StructureKind::Autocannon)
        .and_then(|row| row.weapon)
        .expect("the autocannon is armed")
        .range_voxels;
    let range = i32::from(range);
    let spot_1 = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), spot_1, FREE_FIRE);
    quiet(&mut world, home);
    let gun = raise(&mut world, seat(0), home, StructureKind::Autocannon, here);
    // Seat 1's two raiders walk home across the gun's front: one inside the
    // range, one beyond it, both out of the raider's own short reach.
    let near_home_at = ground(&world, here, range >> 1, 10);
    let far_home_at = ground(&world, here, range + 8, 10);
    let near_home = beacon(&mut world, seat(1), near_home_at, HOLD_FIRE);
    let far_home = beacon(&mut world, seat(1), far_home_at, HOLD_FIRE);
    let near_at = ground(&world, here, range >> 1, -6);
    let far_at = ground(&world, here, range + 8, -6);
    let near = unit(&mut world, seat(1), near_home, UnitKind::Raider, near_at);
    let far = unit(&mut world, seat(1), far_home, UnitKind::Raider, far_at);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 400, &mut feed);
    let world = runner.world();
    assert_eq!(unit_hp(world, near), 0, "the raider in range died");
    assert_eq!(
        unit_hp(world, far),
        world.unit_max_hp(UnitKind::Raider).raw(),
        "the raider out of range was never touched"
    );
    assert!(structure_hp(world, gun) > 0);
    assert!(count(&feed, EventKind::UnitDestroyed) >= 1);
    assert!(
        count(&feed, EventKind::FiredOnCard) >= 1,
        "it opened fire on its card"
    );
    no_drop(world);
}

/// Return fire is a unit's (decisions-log item 299 (6): a gun runs a rote and
/// reads no rules of engagement). A raider of seat 0 on `RETURN_FIRE` holds
/// its fire at an enemy raider beside it until that raider hurts it, then
/// answers it, and says so once.
#[test]
fn return_fire_waits_for_damage() {
    let (world, guard, raider, raider_id) = a_guard_and_a_raider(600_000);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 100, &mut feed);
    let full = runner.world().unit_max_hp(UnitKind::Raider).raw();
    assert_eq!(unit_hp(runner.world(), raider), full, "no damage, no fire");
    assert_eq!(count(&feed, EventKind::ReturnedFire), 0);
    // The raider hits the guard (a host's order, carrying the raider as its
    // source): the guard answers it, and says so.
    raider_hits(&mut runner, guard, raider_id);
    play(&mut runner, 2, &mut feed);
    let arms = {
        let world = runner.world();
        let row = world.units().row_of(guard).expect("the guard lives");
        world.units().arms()[row.index()]
    };
    assert_eq!(
        arms.attacker,
        raider_id.raw(),
        "the attacker memory names the raider"
    );
    play(&mut runner, 40, &mut feed);
    assert!(unit_hp(runner.world(), raider) < full, "and is answered");
    assert_eq!(
        count(&feed, EventKind::ReturnedFire),
        1,
        "once, not once per shot"
    );
    no_drop(runner.world());
}

/// A world of `segment_ms` segments with a raider of seat 0's (its home's
/// `roe` unset, so `RETURN_FIRE`) and a raider of seat 1's on `HOLD_FIRE`
/// inside its reach, each parked at its own home: the guard, the raider and
/// the raider's id.
fn a_guard_and_a_raider(segment_ms: i32) -> (World, UnitId, UnitId, AssetId) {
    let mut world = World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"));
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, 0);
    quiet(&mut world, home);
    let guard = unit(&mut world, seat(0), home, UnitKind::Raider, here);
    let raider_at = ground(&world, here, 3, 0);
    let raider_home = beacon(&mut world, seat(1), raider_at, HOLD_FIRE);
    quiet(&mut world, raider_home);
    let raider = unit(
        &mut world,
        seat(1),
        raider_home,
        UnitKind::Raider,
        raider_at,
    );
    let raider_id = AssetId::of_unit(raider).expect("an id");
    (world, guard, raider, raider_id)
}

/// The raider hits the guard, as a host's order carrying the raider as its
/// source.
fn raider_hits(runner: &mut Runner, guard: UnitId, raider_id: AssetId) {
    assert!(
        runner
            .world_mut()
            .request_damage(hit(DamageTarget::Unit(guard), 1, seat(1), Some(raider_id)))
            .is_ok()
    );
}

/// Play the Push to its end. Each `returned_fire` names the raider by its
/// id and by its place on the tick it was announced; the count of them.
fn returned_in_the_push(runner: &mut Runner, raider: UnitId, raider_id: AssetId) -> usize {
    let mut returned = 0_usize;
    while runner
        .step()
        .unwrap_or_else(|error| panic!("the tick runs: {error}"))
        .is_some()
    {
        let world = runner.world();
        let row = world.units().row_of(raider).expect("the raider lives");
        let place =
            pharmakos_sim::knowledge::Position::from_array(world.units().positions()[row.index()]);
        for event in runner.events() {
            if event.kind == EventKind::ReturnedFire {
                assert_eq!(event.value, i64::from(raider_id.raw()), "the target's id");
                assert_eq!(event.at, Some(place), "the target's place");
                returned += 1;
            }
        }
        runner.clear_events();
    }
    assert_eq!(
        runner
            .events()
            .iter()
            .filter(|event| event.kind == EventKind::ReturnedFire)
            .count(),
        0,
        "none as the segment closes"
    );
    runner.clear_events();
    returned
}

/// Whether every armed asset has forgotten what it last fired on.
fn nothing_engaged(world: &World) -> bool {
    world
        .units()
        .arms()
        .iter()
        .chain(world.structures().arms())
        .chain(world.beacons().arms())
        .all(|arms| arms.engaged == pharmakos_sim::tables::NO_ATTACKER)
}

/// Decisions-log item 253 (the owner's "Yes, at each Push"): return fire is
/// announced once per engagement, and a Push opens every engagement anew. In
/// a one-second segment the guard answers the raider that hit it, and says so
/// once; the raider hits it again as the next Push opens, the guard answers
/// the same raider, and says so again, once. Each names the raider by its id
/// and its place.
#[test]
fn return_fire_is_announced_again_at_each_push() {
    let (world, guard, raider, raider_id) = a_guard_and_a_raider(1_000);
    let mut runner = pushing(world);
    let mut announced = Vec::new();
    for push in 1..=2 {
        raider_hits(&mut runner, guard, raider_id);
        announced.push(returned_in_the_push(&mut runner, raider, raider_id));
        if push == 1 {
            assert_eq!(runner.end_recap(), Ok(true), "the recap closes");
            assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
            assert!(
                nothing_engaged(runner.world()),
                "a Push opens every engagement anew"
            );
        }
    }
    assert_eq!(announced, vec![1, 1], "once in each Push");
    no_drop(runner.world());
}

/// Item 253's reset is the same on a match restored in the Lull: a snapshot
/// taken there, after a Push that ended mid-engagement, restored into a fresh
/// world, opens the next Push with nothing engaged, and plays it tick for
/// tick as the match that never stopped, its announcement included.
#[test]
fn a_restored_lull_opens_the_next_push_as_the_match_that_never_stopped() {
    let (world, guard, raider, raider_id) = a_guard_and_a_raider(1_000);
    let mut straight = pushing(world);
    raider_hits(&mut straight, guard, raider_id);
    assert_eq!(returned_in_the_push(&mut straight, raider, raider_id), 1);
    assert_eq!(straight.end_recap(), Ok(true), "the recap closes");
    assert!(
        !nothing_engaged(straight.world()),
        "the Lull remembers the engagement"
    );
    let saved = Snapshot::capture(straight.world()).expect("a world between ticks");
    let (fresh, _, _, _) = a_guard_and_a_raider(1_000);
    let mut restored = Runner::new(fresh).unwrap_or_else(|error| panic!("{error}"));
    restored.restore(&saved).expect("restores");
    assert_eq!(restored.world().state_hash(), straight.world().state_hash());
    for runner in [&mut straight, &mut restored] {
        assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
        assert!(
            nothing_engaged(runner.world()),
            "a Push opens every engagement anew"
        );
        raider_hits(runner, guard, raider_id);
        runner.clear_events();
    }
    // An event's sequence number is the bus's own count, which a snapshot
    // does not carry; everything else about it is compared.
    let told = |runner: &Runner| -> Vec<_> {
        runner
            .events()
            .iter()
            .map(|event| {
                (
                    event.tick,
                    event.kind,
                    event.seat,
                    event.subject,
                    event.at,
                    event.value,
                )
            })
            .collect()
    };
    let mut announced = 0_usize;
    loop {
        let a = straight.step().unwrap_or_else(|error| panic!("{error}"));
        let b = restored.step().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            a.as_ref().map(|report| report.hash),
            b.as_ref().map(|report| report.hash),
            "tick for tick"
        );
        assert_eq!(told(&straight), told(&restored), "the same events");
        announced += straight
            .events()
            .iter()
            .filter(|event| event.kind == EventKind::ReturnedFire)
            .count();
        straight.clear_events();
        restored.clear_events();
        if a.is_none() {
            break;
        }
    }
    assert_eq!(announced, 1, "the engagement is announced again, once");
}

/// A shell's damage remembers its firer, and a unit on `RETURN_FIRE` answers
/// the gun that shelled it.
#[test]
fn return_fire_answers_a_shell_by_its_firer() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, RETURN_FIRE);
    quiet(&mut world, home);
    let guard = unit(&mut world, seat(0), home, UnitKind::Raider, here);
    // Seat 1's mortar stands in the guard's short reach; nothing moves, so
    // its raw rote never fires, and the fixture shells the guard.
    let mortar_at = ground(&world, here, 2, 2);
    let mortar_home_at = ground(&world, here, 22, 0);
    let mortar_home = beacon(&mut world, seat(1), mortar_home_at, HOLD_FIRE);
    quiet(&mut world, mortar_home);
    let mortar = raise(
        &mut world,
        seat(1),
        mortar_home,
        StructureKind::Mortar,
        mortar_at,
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 100, &mut feed);
    let full = runner
        .world()
        .structure_max_hp(StructureKind::Mortar)
        .expect("a mortar row")
        .raw();
    assert_eq!(structure_hp(runner.world(), mortar), full);
    // The shell lands beside the guard, its blast holding the guard and not
    // the mortar.
    let aim = ground(runner.world(), here, -2, -1);
    assert!(runner.world_mut().order_shell(mortar, aim).is_ok());
    play(&mut runner, 200, &mut feed);
    assert_eq!(count(&feed, EventKind::ShellLanded), 1);
    let world = runner.world();
    let row = world.units().row_of(guard).expect("the guard lives");
    assert_eq!(
        world.units().arms()[row.index()].attacker,
        AssetId::of_structure(mortar).expect("an id").raw(),
        "a shell's damage remembers its firer"
    );
    assert!(
        structure_hp(world, mortar) < full,
        "and the firer is answered"
    );
    no_drop(world);
}

/// `HOLD_FIRE` is a unit's rule of engagement (spec section 6's Common row):
/// a raider homed to a `HOLD_FIRE` beacon never fires, not even back, while
/// an enemy raider on `FREE_FIRE` stands beside it and shoots it. No machine
/// reads a rule of engagement (decisions-log item 299), so the rule is a
/// unit's, and a unit is what is tested.
#[test]
fn hold_fire_never_fires() {
    let mut world = world(2);
    let here = field(&world);
    // Its home stands out of the enemy raider's reach, so the raider's
    // first choice, a site, is none, and it shoots the unit.
    let home_at = ground(&world, here, 0, -12);
    let home = beacon(&mut world, seat(0), home_at, HOLD_FIRE);
    let held = unit(&mut world, seat(0), home, UnitKind::Raider, here);
    let raider_at = ground(&world, here, 2, 0);
    let raider_home = beacon(&mut world, seat(1), raider_at, FREE_FIRE);
    let raider = unit(
        &mut world,
        seat(1),
        raider_home,
        UnitKind::Raider,
        raider_at,
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let full = runner.world().unit_max_hp(UnitKind::Raider).raw();
    for tick in 0..200 {
        // Held where it stands as it walks home, inside the raider's reach,
        // until it is hit, and for as long again: time to fire back.
        hold(runner.world_mut(), held, here, tick);
        play(&mut runner, 1, &mut feed);
        if unit_hp(runner.world(), held) < full {
            play(&mut runner, 20, &mut feed);
            break;
        }
    }
    let world = runner.world();
    assert_eq!(
        unit_hp(world, raider),
        world.unit_max_hp(UnitKind::Raider).raw(),
        "HOLD_FIRE never fires, not even back"
    );
    assert!(
        unit_hp(world, held) < world.unit_max_hp(UnitKind::Raider).raw(),
        "while it is shot at"
    );
    let row = world.units().row_of(held).expect("the raider stands");
    assert_eq!(
        world.units().arms()[row.index()].attacker,
        AssetId::of_unit(raider).expect("an id").raw(),
        "the combat phase's own shot carries its firer as its source"
    );
    no_drop(world);
}

/// A machine reads no rule of engagement (decisions-log item 299): a raw
/// autocannon homed to a `HOLD_FIRE` beacon fires on a moving raider, as its
/// rote's card says.
#[test]
fn a_gun_on_a_hold_fire_beacon_fires_by_its_cards() {
    let mut world = world(2);
    let here = field(&world);
    let home_at = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), home_at, HOLD_FIRE);
    quiet(&mut world, home);
    let _gun = raise(&mut world, seat(0), home, StructureKind::Autocannon, here);
    let enemy_home_at = ground(&world, here, 40, 0);
    let enemy_home = beacon(&mut world, seat(1), enemy_home_at, HOLD_FIRE);
    quiet(&mut world, enemy_home);
    let raider_at = ground(&world, here, 10, 0);
    let raider = unit(&mut world, seat(1), enemy_home, UnitKind::Raider, raider_at);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let full = runner.world().unit_max_hp(UnitKind::Raider).raw();
    for tick in 0..200 {
        // It walks home and is put back, so it moves on every beat, until
        // it is hit.
        hold(runner.world_mut(), raider, raider_at, tick);
        play(&mut runner, 1, &mut feed);
        if unit_hp(runner.world(), raider) < full {
            break;
        }
    }
    let world = runner.world();
    assert!(
        unit_hp(world, raider) < world.unit_max_hp(UnitKind::Raider).raw(),
        "the autocannon fired on the moving raider"
    );
    assert!(count(&feed, EventKind::FiredOnCard) >= 1, "by its card");
    no_drop(world);
}

/// Every armed asset chooses before any shot lands: two raiders of two seats,
/// walking side by side inside each other's reach, one shot from death and
/// ready on the same tick, kill each other on that tick.
#[test]
fn fire_is_simultaneous() {
    let mut world = world(2);
    let here = field(&world);
    // Their homes lie side by side far off, so each walks home beside the
    // other, and neither home is in a raider's reach.
    let home_at = ground(&world, here, -2, 30);
    let home = beacon(&mut world, seat(0), home_at, FREE_FIRE);
    quiet(&mut world, home);
    let other_home_at = ground(&world, here, 4, 30);
    let other_home = beacon(&mut world, seat(1), other_home_at, FREE_FIRE);
    quiet(&mut world, other_home);
    let theirs_at = ground(&world, here, 2, 0);
    let ours = unit(&mut world, seat(0), home, UnitKind::Raider, here);
    let theirs = unit(&mut world, seat(1), other_home, UnitKind::Raider, theirs_at);
    let cooldown = rules()
        .unit(UnitKind::Raider)
        .weapon
        .expect("the raider is armed")
        .cooldown_ticks();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    // Each is one shot from death.
    for raider in [ours, theirs] {
        let hp = unit_hp(runner.world(), raider);
        assert!(
            runner
                .world_mut()
                .request_damage(hit(
                    DamageTarget::Unit(raider),
                    i64::from(hp - 1),
                    SeatId::NEUTRAL,
                    None
                ))
                .is_ok()
        );
    }
    play(&mut runner, cooldown.saturating_add(2), &mut feed);
    let world = runner.world();
    assert_eq!(unit_hp(world, ours), 0, "seat 0's raider died");
    assert_eq!(unit_hp(world, theirs), 0, "and so did seat 1's");
    let deaths: Vec<_> = feed
        .iter()
        .filter(|event| event.kind == EventKind::UnitDestroyed)
        .map(|event| event.tick)
        .collect();
    assert_eq!(deaths.len(), 2, "two deaths");
    assert_eq!(
        deaths[0], deaths[1],
        "on the same tick: no seat's shot lands before another's choice"
    );
    no_drop(world);
}

/// The same rule for a machine that runs a rote (decisions-log item 302
/// (2)): a raw autocannon reading a walking raider, and the raider shooting
/// it, each one shot from death and ready on the same tick, kill each other
/// on that tick.
#[test]
fn a_gun_on_its_cards_and_a_raider_fire_on_the_same_tick() {
    let mut world = world(2);
    let here = field(&world);
    let spot = ground(&world, here, -8, 0);
    let home = beacon(&mut world, seat(0), spot, FREE_FIRE);
    quiet(&mut world, home);
    // The raider's home lies far off, so it walks away past the gun from
    // inside its own reach: a mover on every beat the gun reads.
    let raider_home_at = ground(&world, here, 2, 40);
    let raider_home = beacon(&mut world, seat(1), raider_home_at, FREE_FIRE);
    quiet(&mut world, raider_home);
    let raider_at = ground(&world, here, 2, 0);
    let raider = unit(
        &mut world,
        seat(1),
        raider_home,
        UnitKind::Raider,
        raider_at,
    );
    let raider_cooldown = rules()
        .unit(UnitKind::Raider)
        .weapon
        .expect("the raider is armed")
        .cooldown_ticks();
    let gun_cooldown = rules()
        .structure(StructureKind::Autocannon)
        .and_then(|row| row.weapon)
        .expect("armed")
        .cooldown_ticks();
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    // The autocannon goes up so that its first ready tick is the raider's.
    let wait = raider_cooldown.saturating_sub(gun_cooldown);
    play(&mut runner, wait, &mut feed);
    let gun = raise(
        runner.world_mut(),
        seat(0),
        home,
        StructureKind::Autocannon,
        here,
    );
    // Each is one shot from death.
    let gun_hp = structure_hp(runner.world(), gun);
    let raider_hp = unit_hp(runner.world(), raider);
    for order in [
        hit(
            DamageTarget::Structure(gun),
            i64::from(gun_hp - 1),
            SeatId::NEUTRAL,
            None,
        ),
        hit(
            DamageTarget::Unit(raider),
            i64::from(raider_hp - 1),
            SeatId::NEUTRAL,
            None,
        ),
    ] {
        assert!(runner.world_mut().request_damage(order).is_ok());
    }
    play(&mut runner, gun_cooldown.saturating_add(2), &mut feed);
    let world = runner.world();
    assert_eq!(unit_hp(world, raider), 0, "the raider died");
    assert_eq!(structure_hp(world, gun), 0, "and so did the autocannon");
    assert_eq!(count(&feed, EventKind::FiredOnCard), 1, "on its card");
    let died = |kind: EventKind| {
        feed.iter()
            .find(|event| event.kind == kind)
            .map(|event| event.tick)
    };
    assert_eq!(
        died(EventKind::UnitDestroyed),
        died(EventKind::StructureDestroyed),
        "on the same tick: no seat's shot lands before another's choice"
    );
    no_drop(world);
}

// ---------------------------------------------------------------------------
// Kill credit, the tally and wrecks
// ---------------------------------------------------------------------------

#[test]
fn a_volley_shares_its_kill_credit() {
    let mut world = world(3);
    let here = field(&world);
    let home = beacon(&mut world, seat(2), here, HOLD_FIRE);
    let raider = unit(&mut world, seat(2), home, UnitKind::Raider, here);
    let hp = i64::from(unit_hp(&world, raider));
    // Two seats fire on one tick, the first filed overkilling on its own.
    assert!(
        world
            .request_damage(hit(DamageTarget::Unit(raider), hp, seat(0), None))
            .is_ok()
    );
    assert!(
        world
            .request_damage(hit(DamageTarget::Unit(raider), hp, seat(1), None))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let shares: Vec<(Option<SeatId>, i64)> = feed
        .iter()
        .filter(|event| event.kind == EventKind::KillCredited)
        .map(|event| (event.seat, event.value))
        .collect();
    let cost = runner.world().unit_cost(UnitKind::Raider).raw();
    let half = cost >> 1;
    let rest = cost - half;
    assert_eq!(
        shares,
        vec![(Some(seat(0)), rest), (Some(seat(1)), half)],
        "split in proportion to the orders, ties to the lowest seat, never all to the first filed"
    );
    for (who, share) in [(seat(0), rest), (seat(1), half)] {
        let tally = runner.world().tally(who).expect("a seat");
        assert_eq!(tally.kills, 1);
        assert_eq!(tally.shared_kills, 1, "a split kill is a shared kill");
        assert_eq!(tally.destroyed.raw(), share);
    }
    assert_eq!(runner.world().tally(seat(2)).expect("a seat").losses, 1);
}

#[test]
fn destroyed_value_is_the_settled_share_of_build_cost() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(1), here, HOLD_FIRE);
    let spot_7 = ground(&world, here, 2, 0);
    let mortar = raise(&mut world, seat(1), home, StructureKind::Mortar, spot_7);
    let hp = i64::from(structure_hp(&world, mortar));
    let cost = world.structure_cost(StructureKind::Mortar).raw();
    // Seat 0 deals three quarters, seat 1's own quarter credits nobody.
    let quarter = hp >> 2;
    assert!(
        world
            .request_damage(hit(DamageTarget::Structure(mortar), quarter, seat(1), None))
            .is_ok()
    );
    assert!(
        world
            .request_damage(hit(
                DamageTarget::Structure(mortar),
                hp - quarter,
                seat(0),
                None
            ))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let world = runner.world();
    let destroyed = pharmakos_sim::audit::destroyed_value(world, seat(0));
    assert_eq!(
        destroyed.raw(),
        cost,
        "the only enemy dealer settles the whole cost"
    );
    assert_eq!(
        pharmakos_sim::audit::line_of(world, seat(0)).destroyed,
        destroyed,
        "the audit's term reads the tally"
    );
    assert_eq!(
        pharmakos_sim::audit::destroyed_value(world, seat(1)).raw(),
        0
    );
    assert_eq!(world.tally(seat(0)).expect("a seat").shared_kills, 0);
}

#[test]
fn a_death_leaves_a_wreck_worth_the_salvage_percent() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(1), here, HOLD_FIRE);
    quiet(&mut world, home);
    let raider = unit(&mut world, seat(1), home, UnitKind::Raider, here);
    assert!(
        world
            .request_damage(hit(DamageTarget::Unit(raider), 1_000, seat(0), None))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    let world = runner.world();
    let percent = rules().combat().salvage_percent;
    let expected = pharmakos_sim::economy::percent_of(world.unit_cost(UnitKind::Raider), percent);
    let wrecks: Vec<i64> = world
        .wrecks()
        .salvages()
        .iter()
        .zip(world.wrecks().frees())
        .filter(|(_, free)| !**free)
        .map(|(value, _)| value.raw())
        .collect();
    assert_eq!(
        wrecks,
        vec![expected.raw()],
        "one wreck, at the salvage percent of the build cost"
    );
    assert_eq!(count(&feed, EventKind::WreckLeft), 1);
    assert_eq!(count(&feed, EventKind::UnitDestroyed), 1);
    assert_eq!(world.tally(seat(1)).expect("a seat").losses, 1);
    assert_eq!(world.tally(seat(0)).expect("a seat").kills, 1);
}

#[test]
fn a_full_wreck_table_buries_the_oldest_wreck() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(1), here, HOLD_FIRE);
    quiet(&mut world, home);
    let limit = world.wreck_limit();
    assert!(limit > 0);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    // Kill raiders one a tick until the table has turned over once.
    let mut killed: u32 = 0;
    while killed <= limit {
        let Some(raider) = runner
            .world_mut()
            .field_unit(seat(1), home, UnitKind::Raider, here)
        else {
            play(&mut runner, 1, &mut feed);
            continue;
        };
        assert!(
            runner
                .world_mut()
                .request_damage(hit(DamageTarget::Unit(raider), 1_000, seat(0), None))
                .is_ok()
        );
        play(&mut runner, 1, &mut feed);
        killed = killed.saturating_add(1);
    }
    assert!(
        count(&feed, EventKind::WreckBuried) >= 1,
        "the ash buried the oldest"
    );
    assert!(
        runner
            .world()
            .wrecks()
            .frees()
            .iter()
            .filter(|free| !**free)
            .count()
            <= usize::try_from(limit).unwrap()
    );
    assert_eq!(
        runner
            .world()
            .combat_counts()
            .dropped(CombatDrop::NoWreckRoom),
        0
    );
}

#[test]
fn kill_credit_settles_at_a_realistic_death_rate() {
    // G3' section 9.12: a hundred raiders of seat 1 die over a few ticks to two
    // seats' fire, and every death's credit settles in the tick it died.
    let mut world = world(3);
    let here = field(&world);
    let home = beacon(&mut world, seat(1), here, HOLD_FIRE);
    let mut raiders: Vec<UnitId> = Vec::new();
    while let Some(raider) = world.field_unit(seat(1), home, UnitKind::Raider, here) {
        raiders.push(raider);
        if raiders.len() == 90 {
            break;
        }
    }
    assert!(raiders.len() >= 50, "a realistic crowd: {}", raiders.len());
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    for chunk in raiders.chunks(30) {
        for raider in chunk {
            for (by, amount) in [(seat(0), 70), (seat(2), 70)] {
                assert!(
                    runner
                        .world_mut()
                        .request_damage(hit(DamageTarget::Unit(*raider), amount, by, None))
                        .is_ok()
                );
            }
        }
        play(&mut runner, 1, &mut feed);
    }
    let dead = u32::try_from(raiders.len()).expect("a count");
    let world = runner.world();
    assert_eq!(world.tally(seat(1)).expect("a seat").losses, dead);
    for by in [seat(0), seat(2)] {
        let tally = world.tally(by).expect("a seat");
        assert_eq!(tally.kills, dead);
        assert_eq!(tally.shared_kills, dead);
    }
    let cost = world.unit_cost(UnitKind::Raider).raw();
    let total = world.tally(seat(0)).expect("a seat").destroyed.raw()
        + world.tally(seat(2)).expect("a seat").destroyed.raw();
    assert_eq!(
        total,
        cost * i64::from(dead),
        "every death's cost settled in full"
    );
    assert!(
        world.credit().is_empty(),
        "nothing is owed once every death settled"
    );
    no_drop(world);
}

#[test]
fn a_damage_order_carries_its_source() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, HOLD_FIRE);
    let victim = unit(&mut world, seat(0), home, UnitKind::Raider, here);
    let spot_8 = ground(&world, here, 30, 0);
    let enemy_home = beacon(&mut world, seat(1), spot_8, HOLD_FIRE);
    let spot_9 = ground(&world, here, 30, 0);
    let shooter = unit(&mut world, seat(1), enemy_home, UnitKind::Raider, spot_9);
    let source = AssetId::of_unit(shooter).expect("an id");
    assert!(
        world
            .request_damage(hit(DamageTarget::Unit(victim), 5, seat(1), Some(source)))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let world = runner.world();
    let row = world.units().row_of(victim).expect("alive");
    let arms = world.units().arms()[row.index()];
    assert_eq!(arms.attacker, source.raw());
    assert_eq!(arms.attacked_at, world.tick().raw());
    // An own or seat-less order remembers nobody.
    let enemy_row = world.units().row_of(shooter).expect("alive");
    assert_eq!(
        world.units().arms()[enemy_row.index()].attacker,
        pharmakos_sim::tables::NO_ATTACKER
    );
}

#[test]
fn a_hurt_unit_retreats_and_says_so() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, HOLD_FIRE);
    world.set_common(
        home,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 50,
        },
    );
    let spot_10 = ground(&world, here, 6, 0);
    let raider = unit(&mut world, seat(0), home, UnitKind::Raider, spot_10);
    let hp = i64::from(unit_hp(&world, raider));
    assert!(
        world
            .request_damage(hit(
                DamageTarget::Unit(raider),
                (hp * 2).checked_div(3).unwrap(),
                seat(1),
                None
            ))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    assert_eq!(count(&feed, EventKind::RetreatAnnounced), 1);
    let row = runner.world().units().row_of(raider).expect("alive");
    assert_eq!(
        runner.world().units().retreats()[row.index()],
        home,
        "home: no repair drone stands"
    );
    play(&mut runner, 20, &mut feed);
    assert_eq!(
        count(&feed, EventKind::RetreatAnnounced),
        1,
        "announced once"
    );
}

/// A retreat ends on the next tick once its home's threshold is set to 0, a
/// written `retreat_hp_pct` of 0 (decisions-log item 177 (3); the settings
/// row writes this column through `World::set_beacon_common`, which
/// `tests/common_settings.rs` holds). It ends by the existing exit rule: a
/// retreating unit stops once it is back at or above its home's
/// `retreat_hp_pct` (`programs.rs`, `retreating`), and every unit is at or
/// above 0. It never starts again, because a threshold of 0 never retreats
/// (`combat.rs`), so the retreat was announced once, when it began.
#[test]
fn a_retreat_ends_when_its_homes_threshold_is_set_to_zero() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, HOLD_FIRE);
    world.set_common(
        home,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 50,
        },
    );
    let spot = ground(&world, here, 6, 0);
    let raider = unit(&mut world, seat(0), home, UnitKind::Raider, spot);
    let hp = i64::from(unit_hp(&world, raider));
    assert!(
        world
            .request_damage(hit(
                DamageTarget::Unit(raider),
                (hp * 2).checked_div(3).unwrap(),
                seat(1),
                None
            ))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let row = runner.world().units().row_of(raider).expect("alive");
    assert_eq!(
        runner.world().units().retreats()[row.index()],
        home,
        "retreating"
    );
    runner.world_mut().set_common(
        home,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 0,
        },
    );
    play(&mut runner, 1, &mut feed);
    let row = runner.world().units().row_of(raider).expect("alive");
    assert_eq!(
        runner.world().units().retreats()[row.index()],
        BeaconId::NONE,
        "the retreat ends on the next tick"
    );
    play(&mut runner, 40, &mut feed);
    let row = runner.world().units().row_of(raider).expect("alive");
    assert_eq!(
        runner.world().units().retreats()[row.index()],
        BeaconId::NONE,
        "and never starts again"
    );
    assert_eq!(
        count(&feed, EventKind::RetreatAnnounced),
        1,
        "announced once, when it began"
    );
}

// ---------------------------------------------------------------------------
// Shells and splash
// ---------------------------------------------------------------------------

#[test]
fn a_shell_misses_a_unit_that_moved() {
    let mut world = world(2);
    let here = field(&world);
    let spot_11 = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), spot_11, HOLD_FIRE);
    let mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, here);
    // Seat 1's raider stands 20 voxels out and walks home, further out still.
    let raider_at = ground(&world, here, 20, 0);
    let spot_12 = ground(&world, here, 70, 0);
    let raider_home = beacon(&mut world, seat(1), spot_12, HOLD_FIRE);
    let raider = unit(
        &mut world,
        seat(1),
        raider_home,
        UnitKind::Raider,
        raider_at,
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let cooldown = rules()
        .structure(StructureKind::Mortar)
        .and_then(|row| row.weapon)
        .expect("armed")
        .cooldown_ticks();
    play(&mut runner, cooldown, &mut feed);
    let aim = {
        let world = runner.world();
        let row = world.units().row_of(raider).expect("alive");
        world.units().positions()[row.index()]
    };
    assert!(runner.world_mut().order_shell(mortar, aim).is_ok());
    play(&mut runner, 200, &mut feed);
    assert_eq!(count(&feed, EventKind::ShellLanded), 1);
    assert_eq!(
        unit_hp(runner.world(), raider),
        runner.world().unit_max_hp(UnitKind::Raider).raw(),
        "the shell landed where the raider stood, and it had walked on"
    );
}

#[test]
fn splash_hurts_the_firers_own_unit() {
    let mut world = world(2);
    let here = field(&world);
    let spot_13 = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), spot_13, HOLD_FIRE);
    let mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, here);
    let own_at = ground(&world, here, 20, 0);
    let own_home = beacon(&mut world, seat(0), own_at, HOLD_FIRE);
    quiet(&mut world, own_home);
    let own = unit(&mut world, seat(0), own_home, UnitKind::Raider, own_at);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 100, &mut feed);
    assert!(runner.world_mut().order_shell(mortar, own_at).is_ok());
    play(&mut runner, 200, &mut feed);
    assert!(
        unit_hp(runner.world(), own) < runner.world().unit_max_hp(UnitKind::Raider).raw(),
        "friendly fire: the shell hurts what stands under it, whoever's"
    );
    // A blast that hits the seat's own is told to the seat (M3's
    // `blast_hit_own`), once for the shell.
    let told: Vec<_> = feed
        .iter()
        .filter(|event| event.kind == EventKind::BlastHitOwn)
        .map(|event| event.seat)
        .collect();
    assert_eq!(told, vec![Some(seat(0))], "told once, to the firer's seat");
}

/// The first blast rule (decisions-log item 301 (1)): a mortar fires no shell
/// whose blast would hold its own seat's Keybearer while the birthright
/// stands. The nearer raider moves with the Keybearer beside it, so it is
/// passed over, and the card reads on to the next nearest.
#[test]
fn a_mortar_passes_over_a_contact_whose_blast_would_hold_its_keybearer() {
    // The mortar sees out to its range, so what it may fire on is the blast
    // rules' to say and not its sight's.
    let table = edited(|message| {
        let mortar = message
            .structures
            .as_mut()
            .and_then(|block| block.mortar.as_mut())
            .expect("a mortar row");
        mortar.vision_radius_voxels = mortar
            .weapon
            .as_ref()
            .expect("the mortar is armed")
            .range_voxels;
    });
    let mut world = world_of(table, 2);
    let here = field(&world);
    let home_at = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), home_at, HOLD_FIRE);
    quiet(&mut world, home);
    let _mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, here);
    let keybearer = world.commander_of(seat(0)).expect("seat 0's Keybearer");
    let enemy_home_at = ground(&world, here, 48, 0);
    let enemy_home = beacon(&mut world, seat(1), enemy_home_at, HOLD_FIRE);
    quiet(&mut world, enemy_home);
    let near_at = ground(&world, here, 20, 0);
    let lone_at = ground(&world, here, 32, -8);
    let near = unit(&mut world, seat(1), enemy_home, UnitKind::Raider, near_at);
    let lone = unit(&mut world, seat(1), enemy_home, UnitKind::Raider, lone_at);
    let key_at = ground(&world, here, 20, 1);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    for tick in 0..200 {
        // Both raiders are held about where they started as they walk home;
        // the Keybearer is held beside the nearer one.
        hold(runner.world_mut(), near, near_at, tick);
        hold(runner.world_mut(), lone, lone_at, tick);
        hold(runner.world_mut(), keybearer, key_at, tick);
        play(&mut runner, 1, &mut feed);
        if !runner.world().shells().is_empty() {
            break;
        }
    }
    let world = runner.world();
    let aims = world.shells().aims();
    assert_eq!(aims.len(), 1, "the mortar fired");
    let [aim_x, aim_y] = column(aims[0]).map(i64::from);
    let distance = |at: [Fx; 3]| {
        let [x, y] = column(at).map(i64::from);
        (x - aim_x).pow(2) + (y - aim_y).pow(2)
    };
    assert!(
        distance(lone_at) < distance(near_at),
        "the lone raider, not the nearer one beside the Keybearer"
    );
    let full = world.unit_max_hp(UnitKind::Commander).raw();
    assert_eq!(
        unit_hp(world, keybearer),
        full,
        "the Keybearer is untouched"
    );
}

/// A mortar standing where it sees its whole range, seat 1's raider held
/// walking at `raider` and seat 0's Keybearer held walking at `keybearer`
/// (offsets from the mortar), under `table`: whether it fired a shell in 200
/// ticks, and where its first one was aimed.
fn mortar_beside_its_keybearer(
    table: RulesTable,
    raider: (i32, i32),
    keybearer: (i32, i32),
) -> Option<[Fx; 3]> {
    let mut world = world_of(table, 2);
    let here = field(&world);
    let home_at = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), home_at, HOLD_FIRE);
    quiet(&mut world, home);
    let _mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, here);
    let key = world.commander_of(seat(0)).expect("seat 0's Keybearer");
    let enemy_home_at = ground(&world, here, 48, 0);
    let enemy_home = beacon(&mut world, seat(1), enemy_home_at, HOLD_FIRE);
    quiet(&mut world, enemy_home);
    let raider_at = ground(&world, here, raider.0, raider.1);
    let walker = unit(&mut world, seat(1), enemy_home, UnitKind::Raider, raider_at);
    let key_at = ground(&world, here, keybearer.0, keybearer.1);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    for tick in 0..200 {
        hold(runner.world_mut(), walker, raider_at, tick);
        hold(runner.world_mut(), key, key_at, tick);
        play(&mut runner, 1, &mut feed);
        if let Some(aim) = runner.world().shells().aims().first() {
            assert_eq!(
                unit_hp(runner.world(), key),
                runner.world().unit_max_hp(UnitKind::Commander).raw(),
                "no shell has landed on the Keybearer"
            );
            return Some(*aim);
        }
    }
    None
}

/// The rule holds where the shell lands (decisions-log items 301 (2) and
/// 304, the owner's ruling of 2026-12-06): a shell to a raider 30 voxels off
/// flies 75 ticks, in which the Keybearer can walk about 5.6 voxels (and the
/// step it may be about to take), so with the 3-voxel splash a Keybearer 6
/// voxels from the raider, outside the blast when the mortar would fire,
/// holds the shell. One 14 voxels off does not.
#[test]
fn a_mortar_holds_a_shell_its_keybearer_could_walk_into_before_it_lands() {
    let sighted = || {
        edited(|message| {
            let mortar = message
                .structures
                .as_mut()
                .and_then(|block| block.mortar.as_mut())
                .expect("a mortar row");
            mortar.vision_radius_voxels = mortar
                .weapon
                .as_ref()
                .expect("the mortar is armed")
                .range_voxels;
        })
    };
    assert_eq!(
        mortar_beside_its_keybearer(sighted(), (30, 0), (30, 6)),
        None,
        "the Keybearer could reach the blast in the shell's flight"
    );
    assert!(
        mortar_beside_its_keybearer(sighted(), (30, 0), (30, 14)).is_some(),
        "farther than it can walk in the flight, the mortar fires"
    );
}

/// With `structures.sentry_fires_on_own_keybearer` written true, the
/// birthright is off for every gun, its blast included: the mortar fires on
/// a raider at the Keybearer's side.
#[test]
fn with_the_row_true_a_blast_may_hold_the_keybearer() {
    let table = edited(|message| {
        let block = message.structures.as_mut().expect("the structures block");
        block.sentry_fires_on_own_keybearer = true;
        let mortar = block.mortar.as_mut().expect("a mortar row");
        mortar.vision_radius_voxels = mortar
            .weapon
            .as_ref()
            .expect("the mortar is armed")
            .range_voxels;
    });
    let world = world(2);
    let here = field(&world);
    let aim = mortar_beside_its_keybearer(table, (20, 0), (20, 1)).expect("the mortar fires");
    assert_eq!(
        column(aim),
        column(ground(&world, here, 20, 0)),
        "at the raider beside the Keybearer"
    );
}

/// The second blast rule (decisions-log item 301 (1)): a mortar fires no
/// shell whose blast would hold the gun itself. A raider moves inside its own
/// splash, and it never fires.
#[test]
fn a_mortar_never_fires_a_shell_whose_blast_holds_itself() {
    let mut world = world(2);
    let here = field(&world);
    let home_at = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), home_at, HOLD_FIRE);
    quiet(&mut world, home);
    let mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, here);
    let enemy_home_at = ground(&world, here, 30, 0);
    let enemy_home = beacon(&mut world, seat(1), enemy_home_at, HOLD_FIRE);
    quiet(&mut world, enemy_home);
    let raider_at = ground(&world, here, 1, 0);
    let raider = unit(&mut world, seat(1), enemy_home, UnitKind::Raider, raider_at);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    for tick in 0..200 {
        hold(runner.world_mut(), raider, raider_at, tick);
        play(&mut runner, 1, &mut feed);
        assert!(
            runner.world().shells().is_empty(),
            "no shell whose blast holds the mortar"
        );
    }
    let full = runner
        .world()
        .structure_max_hp(StructureKind::Mortar)
        .expect("a mortar row")
        .raw();
    assert_eq!(structure_hp(runner.world(), mortar), full);
    assert_eq!(count(&feed, EventKind::FiredOnCard), 0);
    // The control: the same mortar fires on a raider beyond its own blast,
    // so it was the rule that held it and not its sight or its card.
    // Inside its own sight of 12 (M7's `sense1a`: a mortar fires on its own
    // eyes but for a mark).
    let far_at = ground(runner.world(), here, 9, 0);
    let far = unit(
        runner.world_mut(),
        seat(1),
        enemy_home,
        UnitKind::Raider,
        far_at,
    );
    let mut fired = false;
    for tick in 0..200 {
        hold(runner.world_mut(), raider, raider_at, tick);
        hold(runner.world_mut(), far, far_at, tick);
        play(&mut runner, 1, &mut feed);
        if !runner.world().shells().is_empty() {
            fired = true;
            break;
        }
    }
    assert!(fired, "a raider beyond its own blast is fired on");
}

#[test]
fn the_shell_table_survives_save_and_restore() {
    let mut world = world(2);
    let here = field(&world);
    let spot_15 = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), spot_15, HOLD_FIRE);
    let mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, here);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 100, &mut feed);
    let spot_16 = ground(runner.world(), here, 30, 0);
    assert!(runner.world_mut().order_shell(mortar, spot_16).is_ok());
    play(&mut runner, 3, &mut feed);
    assert_eq!(runner.world().shells().len(), 1, "in flight");
    let saved = Snapshot::capture(runner.world()).expect("a world between ticks");
    let bytes = saved.to_bytes().expect("encodes");
    let mut restored = world_of(rules(), 2);
    Snapshot::from_bytes(&bytes)
        .expect("decodes")
        .restore_into(&mut restored)
        .expect("restores");
    assert_eq!(restored.shells(), runner.world().shells());
    assert_eq!(restored.state_hash(), runner.world().state_hash());
    let mut enc = pharmakos_sim::Enc::with_capacity(64 * 1024);
    for _ in 0..200 {
        let a = runner.step().expect("runs").map(|report| report.hash);
        let b = restored.step(&mut enc).expect("runs");
        assert_eq!(
            a,
            Some(b),
            "the resumed run lands the shell as the unbroken one does"
        );
    }
}

#[test]
fn the_shell_table_cannot_fill() {
    // The room is derived from firings (E13): at most ceil(F / C) + 1 shells a
    // row can have in flight, every structure row a mortar.
    let rules = rules();
    let mortar = rules
        .structure(StructureKind::Mortar)
        .and_then(|row| row.weapon)
        .expect("armed");
    let flight = mortar.longest_flight_ticks().expect("a shell");
    let per_row = flight.div_ceil(mortar.cooldown_ticks()) + 1;
    let world = world_of(rules, 2);
    assert_eq!(
        world.shells().room(),
        per_row * (240),
        "every structure row's worst case, and only the mortar is indirect"
    );
    // A full table refuses with a typed error, never a silent drop.
    let mut table = pharmakos_sim::tables::ShellTable::with_room(1);
    let aim = [Fx::ZERO; 3];
    let weapon = pharmakos_sim::tables::Armament::Structure(StructureKind::Mortar);
    assert!(table.push(aim, 5, (aim, 0), seat(0), 0, weapon).is_ok());
    assert_eq!(
        table.push(aim, 5, (aim, 0), seat(0), 0, weapon),
        Err(pharmakos_sim::tables::ShellsFull { room: 1 })
    );
}

#[test]
fn the_attacker_memory_survives_save_and_restore() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, HOLD_FIRE);
    world.set_common(
        home,
        Common {
            roe: RETURN_FIRE,
            retreat_hp_pct: 90,
        },
    );
    let spot = ground(&world, here, 6, 0);
    let victim = unit(&mut world, seat(0), home, UnitKind::Raider, spot);
    let source = AssetId::of_beacon(core(&world, seat(1))).expect("an id");
    assert!(
        world
            .request_damage(hit(DamageTarget::Unit(victim), 30, seat(1), Some(source)))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert!(
        runner.world().units().retreats().contains(&home),
        "a retreat to save"
    );
    assert!(
        runner
            .world()
            .beacons()
            .commons()
            .iter()
            .any(|common| common.retreat_hp_pct == 90),
        "and a Common setting"
    );
    let saved = Snapshot::capture(runner.world()).expect("a world between ticks");
    let mut restored = world_of(rules(), 2);
    saved.restore_into(&mut restored).expect("restores");
    assert_eq!(restored.units().arms(), runner.world().units().arms());
    assert_eq!(
        restored.units().retreats(),
        runner.world().units().retreats()
    );
    assert_eq!(
        restored.beacons().commons(),
        runner.world().beacons().commons()
    );
    assert_eq!(restored.seats().tallies(), runner.world().seats().tallies());
    assert_eq!(restored.seats().attacks(), runner.world().seats().attacks());
    assert_eq!(restored.state_hash(), runner.world().state_hash());
}

#[test]
fn a_raider_raids_on_free_fire_and_not_on_return_fire() {
    // The owner's answer of 2026-10-20: RETURN_FIRE is literal, so a raider
    // on it (or on an unset `roe`, which reads as RETURN_FIRE off an Attack
    // beacon) starts no fight and raids nothing; on FREE_FIRE it raids.
    for (roe, raids) in [(0, false), (RETURN_FIRE, false), (FREE_FIRE, true)] {
        let mut world = world(2);
        let here = field(&world);
        let spot = ground(&world, here, -8, 0);
        let home = beacon(&mut world, seat(0), spot, HOLD_FIRE);
        let target = raise(&mut world, seat(0), home, StructureKind::Generator, here);
        let raider_at = ground(&world, here, 2, 0);
        let raider_home = beacon(&mut world, seat(1), raider_at, roe);
        let _raider = unit(
            &mut world,
            seat(1),
            raider_home,
            UnitKind::Raider,
            raider_at,
        );
        let full = structure_hp(&world, target);
        let mut runner = pushing(world);
        let mut feed = Vec::new();
        play(&mut runner, 100, &mut feed);
        assert_eq!(
            structure_hp(runner.world(), target) < full,
            raids,
            "roe {roe}: raids {raids}"
        );
    }
}

#[test]
fn a_target_in_range_but_out_of_the_guns_own_sight_is_never_fired_at() {
    // M7's `sense1a` (`sensing.md`, section 4, ruled): a direct-fire gun
    // chooses only what its own eyes see. The autocannon's own vision is put
    // short of its range (the committed table gives it its range, decision
    // 17), and its home's sphere is far away, so a raider inside its range
    // goes unseen; a scout of the seat that walks up to it lets the seat see
    // it, and the gun still holds, until the raider stands inside its sight.
    let table = edited(|message| {
        message
            .structures
            .as_mut()
            .and_then(|block| block.autocannon.as_mut())
            .expect("an autocannon row")
            .vision_radius_voxels = 8;
    });
    let row = table.structure(StructureKind::Autocannon).expect("a row");
    let range = i32::from(row.weapon.expect("armed").range_voxels);
    let vision = i32::from(row.vision_radius_voxels);
    let sphere = i32::from(rules().sphere_radius_voxels());
    let gap = range - 2;
    assert!(
        gap > vision,
        "the test needs a target inside range and outside the gun's own sight"
    );
    let mut world = world_of(table, 2);
    let here = field(&world);
    let home_spot = ground(&world, here, -(sphere + 4), 0);
    let home = beacon(&mut world, seat(0), home_spot, FREE_FIRE);
    quiet(&mut world, home);
    let _gun = raise(&mut world, seat(0), home, StructureKind::Autocannon, here);
    let raider_at = ground(&world, here, gap, 0);
    let far = ground(&world, here, gap + sphere + 30, 0);
    let raider_home = beacon(&mut world, seat(1), far, HOLD_FIRE);
    let raider = unit(
        &mut world,
        seat(1),
        raider_home,
        UnitKind::Raider,
        raider_at,
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    // The raider walks home, away; hold it about where it stands, so a raw
    // gun reads it moving (decisions-log item 290 (3)).
    let full = runner.world().unit_max_hp(UnitKind::Raider).raw();
    for tick in 0..60 {
        hold(runner.world_mut(), raider, raider_at, tick);
        play(&mut runner, 1, &mut feed);
    }
    assert_eq!(
        unit_hp(runner.world(), raider),
        full,
        "in range but unseen: no shot"
    );
    // The scout stands at a home of its own, so it stays to watch.
    let scout_spot = ground(runner.world(), here, gap - 2, 4);
    let scout_home = beacon(runner.world_mut(), seat(0), scout_spot, HOLD_FIRE);
    quiet(runner.world_mut(), scout_home);
    let _scout = runner
        .world_mut()
        .field_unit(seat(0), scout_home, UnitKind::Scout, scout_spot)
        .expect("a scout");
    for tick in 0..60 {
        hold(runner.world_mut(), raider, raider_at, tick);
        play(&mut runner, 1, &mut feed);
    }
    assert_eq!(
        unit_hp(runner.world(), raider),
        full,
        "seen by the scout, not by the gun: still no shot"
    );
    let near = ground(runner.world(), here, vision - 2, 0);
    for tick in 0..60 {
        if unit_hp(runner.world(), raider) < full {
            break;
        }
        hold(runner.world_mut(), raider, near, tick);
        play(&mut runner, 1, &mut feed);
    }
    assert!(
        unit_hp(runner.world(), raider) < full,
        "inside the gun's own sight: fired at"
    );
}

#[test]
fn return_fire_answers_the_killer_of_an_asset() {
    // Decision 4: "damaged one of the seat's own assets", a dead one among
    // them. The victim dies outright; a guard of the seat's on return fire
    // still answers its killer (a gun reads no rules of engagement,
    // decisions-log item 299 (6)).
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, RETURN_FIRE);
    quiet(&mut world, home);
    let _guard = unit(&mut world, seat(0), home, UnitKind::Raider, here);
    let victim_at = ground(&world, here, 1, 3);
    let victim = unit(&mut world, seat(0), home, UnitKind::BuildDrone, victim_at);
    let raider_at = ground(&world, here, 3, 0);
    let raider_home = beacon(&mut world, seat(1), raider_at, HOLD_FIRE);
    quiet(&mut world, raider_home);
    let raider = unit(
        &mut world,
        seat(1),
        raider_home,
        UnitKind::Raider,
        raider_at,
    );
    let source = AssetId::of_unit(raider).expect("an id");
    assert!(
        world
            .request_damage(hit(
                DamageTarget::Unit(victim),
                10_000,
                seat(1),
                Some(source)
            ))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 30, &mut feed);
    assert_eq!(
        unit_hp(runner.world(), victim),
        0,
        "the victim died at once"
    );
    assert!(
        unit_hp(runner.world(), raider) < runner.world().unit_max_hp(UnitKind::Raider).raw(),
        "and its killer was answered"
    );
}

#[test]
fn a_ruin_and_a_disbanded_unit_credit_nobody() {
    // Item 17: an asset already a ruin, or disbanded on elimination, credits
    // nobody, whoever had damaged it.
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(1), here, HOLD_FIRE);
    let spot = ground(&world, here, 2, 0);
    let structure = raise(&mut world, seat(1), home, StructureKind::Generator, spot);
    let drone_spot = ground(&world, here, 4, 0);
    let drone = unit(&mut world, seat(1), home, UnitKind::BuildDrone, drone_spot);
    for target in [
        DamageTarget::Structure(structure),
        DamageTarget::Unit(drone),
    ] {
        assert!(world.request_damage(hit(target, 10, seat(0), None)).is_ok());
    }
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    // Seat 1's forward beacon dies: the structure is ruined.
    assert!(
        runner
            .world_mut()
            .request_damage(hit(DamageTarget::Beacon(home), 100_000, seat(0), None))
            .is_ok()
    );
    play(&mut runner, 1, &mut feed);
    assert_eq!(
        runner.world().tally(seat(1)).expect("a seat").losses,
        2,
        "the beacon and its ruin"
    );
    // The ruin is destroyed; then seat 1's core falls and it is eliminated.
    let core1 = core(runner.world(), seat(1));
    for order in [
        hit(DamageTarget::Structure(structure), 100_000, seat(0), None),
        hit(DamageTarget::Beacon(core1), 100_000, seat(0), None),
    ] {
        assert!(runner.world_mut().request_damage(order).is_ok());
        let report = runner.step().expect("runs");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
        if report.is_none() {
            break;
        }
    }
    let structure_id = AssetId::of_structure(structure).expect("an id");
    let drone_id = AssetId::of_unit(drone).expect("an id");
    for event in &feed {
        if event.kind == EventKind::KillCredited {
            assert_ne!(event.subject, Some(structure_id), "a ruin credits nobody");
            assert_ne!(
                event.subject,
                Some(drone_id),
                "a disbanded unit credits nobody"
            );
        }
    }
    assert_eq!(
        runner.world().tally(seat(0)).expect("a seat").kills,
        2,
        "the two beacons only"
    );
}

#[test]
fn a_retreat_home_with_nothing_to_repair_ends_on_arrival() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, HOLD_FIRE);
    world.set_common(
        home,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 50,
        },
    );
    let spot = ground(&world, here, 8, 0);
    let raider = unit(&mut world, seat(0), home, UnitKind::Raider, spot);
    assert!(
        world
            .request_damage(hit(DamageTarget::Unit(raider), 100, seat(1), None))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 400, &mut feed);
    assert_eq!(count(&feed, EventKind::RetreatAnnounced), 1);
    let row = runner.world().units().row_of(raider).expect("alive");
    assert!(
        !runner.world().units().retreats()[row.index()].is_some(),
        "home, nothing repairs there: the retreat was the walk"
    );
}

#[test]
fn the_shell_table_holds_its_worst_case() {
    // E13: every structure row a mortar, each firing near its full range on
    // every cooldown, and the table never refuses a shell. The mortars draw
    // nothing here, working or stood down (a stood-down gun draws no more
    // than a working one), so two hundred of them do not brown the core out.
    let quiet = edited(|message| {
        if let Some(mortar) = message.structures.as_mut().and_then(|s| s.mortar.as_mut()) {
            mortar.draw_kw = 0;
            mortar.idle_draw_kw = Some(0);
        }
    });
    let mut world = world_of(quiet, 2);
    let here = beacon_at(&world, core(&world, seat(0)));
    let home = core(&world, seat(0));
    let mut mortars = Vec::new();
    while let Some(mortar) = world.raise_structure(seat(0), home, StructureKind::Mortar, here) {
        mortars.push(mortar);
    }
    assert!(mortars.len() >= 200, "{} mortars", mortars.len());
    let range = rules()
        .structure(StructureKind::Mortar)
        .and_then(|row| row.weapon)
        .expect("armed")
        .range_voxels;
    let aim = ground(&world, here, i32::from(range) - 6, 0);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let mut most = 0;
    for _ in 0..400 {
        for mortar in &mortars {
            let _ = runner.world_mut().order_shell(*mortar, aim);
        }
        most = most.max(runner.world().shells().len());
        play(&mut runner, 1, &mut feed);
        feed.clear();
    }
    assert!(
        most > mortars.len(),
        "shells from several firings were in flight at once: {most}"
    );
    assert!(most <= usize::try_from(runner.world().shells().room()).unwrap());
    assert_eq!(
        runner
            .world()
            .combat_counts()
            .dropped(CombatDrop::ShellsFull),
        0
    );
}

/// Seat `of`'s draw as the last power phase summed it.
fn draw(world: &World, of: SeatId) -> i32 {
    let row = world.seat_row(of).expect("seated");
    world.seats().draws()[row].raw()
}

/// A finished gun whose rote holds no card that fires draws its kind's idle
/// row in place of its draw (decisions-log item 302 (9)): a mortar stood
/// down draws `idle_draw_kw`, and armed again it draws `draw_kw`.
#[test]
fn a_stood_down_gun_draws_its_idle_row() {
    let mut world = world(2);
    let here = field(&world);
    let home_at = ground(&world, here, -6, 0);
    let home = beacon(&mut world, seat(0), home_at, HOLD_FIRE);
    quiet(&mut world, home);
    let _mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, here);
    let message = rules().message().clone();
    let row = message
        .structures
        .as_ref()
        .and_then(|block| block.mortar.as_ref())
        .expect("a mortar row");
    let working = i32::try_from(row.draw_kw).expect("a kW");
    let idle = i32::try_from(row.idle_draw_kw.expect("an idle row")).expect("a kW");
    assert!(
        idle < working,
        "the committed rows stand a gun down to less"
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    let raw = draw(runner.world(), seat(0));
    runner
        .world_mut()
        .install_rote(
            home,
            Machine::Structure(StructureKind::Mortar),
            &pharmakos_sim::rote::REACH_STAND_DOWN,
        )
        .expect("the rote table has room");
    play(&mut runner, 2, &mut feed);
    let stood_down = draw(runner.world(), seat(0));
    assert_eq!(
        raw - stood_down,
        working - idle,
        "stood down, it draws idle"
    );
    runner
        .world_mut()
        .install_rote(
            home,
            Machine::Structure(StructureKind::Mortar),
            &REACH_BASIC,
        )
        .expect("the rote table has room");
    play(&mut runner, 2, &mut feed);
    assert_eq!(draw(runner.world(), seat(0)), raw, "armed again, it draws");
}

/// The loader refuses an idle row where no gun stands down to it (decisions-
/// log item 302 (9)): above the kind's draw, on the autocannon (which runs
/// off the bore and draws nothing), on a kind with no gun, and missing on a
/// gun that draws from the grid.
#[test]
fn an_idle_row_is_refused_where_no_gun_stands_down_to_it() {
    let above = try_edited(|message| {
        let mortar = message
            .structures
            .as_mut()
            .and_then(|block| block.mortar.as_mut())
            .expect("a mortar row");
        mortar.idle_draw_kw = Some(mortar.draw_kw + 1);
    });
    assert!(
        matches!(
            above,
            Err(pharmakos_sim::RulesError::Power(
                pharmakos_sim::power::PowerRulesError::IdleAboveDraw { .. }
            ))
        ),
        "above its draw: {above:?}"
    );
    let off_the_bore = try_edited(|message| {
        message
            .structures
            .as_mut()
            .and_then(|block| block.autocannon.as_mut())
            .expect("an autocannon row")
            .idle_draw_kw = Some(0);
    });
    assert!(
        matches!(
            off_the_bore,
            Err(pharmakos_sim::RulesError::Unread {
                field: "idle_draw_kw",
                ..
            })
        ),
        "on the autocannon: {off_the_bore:?}"
    );
    let gunless = try_edited(|message| {
        message
            .structures
            .as_mut()
            .and_then(|block| block.generator.as_mut())
            .expect("a generator row")
            .idle_draw_kw = Some(0);
    });
    assert!(
        matches!(
            gunless,
            Err(pharmakos_sim::RulesError::Unread {
                field: "idle_draw_kw",
                ..
            })
        ),
        "on a kind with no gun: {gunless:?}"
    );
    let missing = try_edited(|message| {
        message
            .structures
            .as_mut()
            .and_then(|block| block.sentry.as_mut())
            .expect("a Sentry row")
            .idle_draw_kw = None;
    });
    assert!(missing.is_err(), "missing on the Sentry");
}

// ---------------------------------------------------------------------------
// Materials, bedrock and the bore
// ---------------------------------------------------------------------------

/// Blast the voxel `at` once, between ticks, and run the voxel phase.
fn blast_once(world: &mut World, at: [i32; 3], radius: i32) {
    assert!(
        world
            .request_voxel_edit(VoxelEdit::Crater {
                centre: at,
                radius,
                by: None,
            })
            .is_ok()
    );
    let mut enc = pharmakos_sim::Enc::with_capacity(64 * 1024);
    assert!(world.step(&mut enc).is_ok());
}

/// The top solid voxel of the column under `point`.
fn top(world: &World, point: [Fx; 3]) -> [i32; 3] {
    let [x, y] = column(point);
    [x, y, world.voxels().top_solid_z(x, y).expect("a floor")]
}

#[test]
fn a_wall_voxel_breaks_on_its_last_level() {
    let mut world = world(2);
    let here = field(&world);
    let at = {
        let [x, y, z] = top(&world, here);
        [x, y, z + 1]
    };
    let wall = Material::wall(seat(0), false).expect("a wall id");
    assert!(
        world
            .request_voxel_edit(VoxelEdit::Set {
                at,
                material: wall,
                by: None
            })
            .is_ok()
    );
    let mut enc = pharmakos_sim::Enc::with_capacity(64 * 1024);
    assert!(world.step(&mut enc).is_ok());
    assert_eq!(world.voxels().get(at), Some(wall));
    blast_once(&mut world, at, 0);
    assert_eq!(
        world.voxels().get(at),
        Material::wall(seat(0), true),
        "it cracks first"
    );
    blast_once(&mut world, at, 0);
    assert_eq!(
        world.voxels().get(at),
        Some(Material::AIR),
        "and breaks on its second blast"
    );
}

#[test]
fn stone_takes_two_blasts() {
    let mut world = world(2);
    let here = field(&world);
    let [x, y, z] = top(&world, here);
    let at = [x, y, z - 4];
    assert_eq!(
        world.voxels().get(at),
        Some(Material::STONE),
        "below the dirt skin"
    );
    blast_once(&mut world, at, 0);
    assert_eq!(world.voxels().get(at), Some(Material::STONE_CRACKED_ONCE));
    blast_once(&mut world, at, 0);
    assert_eq!(world.voxels().get(at), Some(Material::AIR));
}

#[test]
fn dirt_goes_in_one_blast() {
    let mut world = world(2);
    let here = field(&world);
    let at = top(&world, here);
    assert_eq!(world.voxels().get(at), Some(Material::DIRT));
    blast_once(&mut world, at, 0);
    assert_eq!(world.voxels().get(at), Some(Material::AIR));
}

#[test]
fn a_cracked_seam_mines_and_a_cracked_vent_feeds_as_itself() {
    let rules = edited(|message| {
        let levels = message
            .materials
            .as_mut()
            .and_then(|materials| materials.blast_levels.as_mut())
            .expect("a blast-levels block");
        levels.ore = 2;
        levels.vent = 2;
    });
    let mut world = world_of(rules, 2);
    let features: Vec<_> = world.features().features().to_vec();
    let seam = features
        .iter()
        .find(|feature| feature.kind == pharmakos_sim::features::FeatureKind::Seam)
        .expect("a seam");
    let column = seam.anchor_column().expect("an anchor column");
    let ore_at = [column.x, column.y, column.top];
    let grade = world
        .voxels()
        .get(ore_at)
        .and_then(Material::ore_richness)
        .expect("ore");
    let yield_whole = world.ore_yield_at(ore_at).expect("a yield");
    blast_once(&mut world, ore_at, 0);
    let cracked = world.voxels().get(ore_at).expect("on the map");
    assert_ne!(cracked, grade.ore(), "it cracked");
    assert_eq!(cracked.ore_richness(), Some(grade), "and keeps its grade");
    assert_eq!(
        world.ore_yield_at(ore_at),
        Some(yield_whole),
        "and mines as itself"
    );

    let index = features
        .iter()
        .position(|feature| feature.kind == pharmakos_sim::features::FeatureKind::Vent)
        .expect("a vent");
    let vent = features.get(index).expect("the vent");
    for column in &vent.footprint {
        blast_once(&mut world, [column.x, column.y, column.top], 0);
    }
    assert!(world.feature_is_live(index), "a cracked vent still feeds");
    let anchor = vent.anchor_column().expect("an anchor");
    assert_eq!(
        world
            .voxels()
            .get([anchor.x, anchor.y, anchor.top])
            .and_then(Material::vent_richness),
        Some(vent.grade)
    );
}

#[test]
fn a_crater_that_takes_a_vent_kills_its_feature() {
    let mut world = world(2);
    let features: Vec<_> = world.features().features().to_vec();
    let index = features
        .iter()
        .position(|feature| feature.kind == pharmakos_sim::features::FeatureKind::Vent)
        .expect("a vent");
    assert!(world.feature_is_live(index));
    let vent = features.get(index).expect("the vent");
    let anchor = vent.anchor_column().expect("an anchor");
    blast_once(&mut world, [anchor.x, anchor.y, anchor.top], 3);
    assert!(
        !world.feature_is_live(index),
        "its last exposed voxels are gone"
    );
}

#[test]
fn a_blast_level_outside_the_catalogue_is_refused_at_load() {
    for level in [0, u32::from(BlastLevels::MAX) + 1] {
        let refused = try_edited(|message| {
            let levels = message
                .materials
                .as_mut()
                .and_then(|materials| materials.blast_levels.as_mut())
                .expect("a blast-levels block");
            levels.stone = level;
        });
        assert!(
            matches!(&refused, Err(pharmakos_sim::RulesError::OutOfRange { field, .. }) if field == "materials.blast_levels.stone"),
            "{level}: {refused:?}"
        );
    }
}

#[test]
fn the_combat_rows_a_tick_could_not_use_are_refused_at_load() {
    let refused = |edit: fn(&mut pharmakos_proto::gp::v1::RulesTable), field: &str| {
        let answer = try_edited(edit);
        assert!(
            matches!(&answer, Err(pharmakos_sim::RulesError::OutOfRange { field: f, .. }) if f == field),
            "{field}: {answer:?}"
        );
    };
    refused(
        |m| {
            if let Some(w) = m
                .structures
                .as_mut()
                .and_then(|s| s.autocannon.as_mut())
                .and_then(|a| a.weapon.as_mut())
            {
                w.cooldown_ms = 0;
            }
        },
        "structures.autocannon.cooldown_ms",
    );
    refused(
        |m| {
            if let Some(w) = m
                .structures
                .as_mut()
                .and_then(|s| s.autocannon.as_mut())
                .and_then(|a| a.weapon.as_mut())
            {
                w.range_voxels = 0;
            }
        },
        "structures.autocannon.range_voxels",
    );
    refused(
        |m| {
            if let Some(p) = m
                .structures
                .as_mut()
                .and_then(|s| s.mortar.as_mut())
                .and_then(|a| a.weapon.as_mut())
                .and_then(|w| w.projectile.as_mut())
            {
                p.speed_voxels_per_second = 0;
            }
        },
        "structures.mortar.projectile.speed_voxels_per_second",
    );
    refused(
        |m| {
            if let Some(materials) = m.materials.as_mut() {
                materials.bedrock_layers_voxels = 0;
            }
        },
        "materials.bedrock_layers_voxels",
    );
    refused(
        |m| {
            if let Some(w) = m.beacon.as_mut().and_then(|b| b.core_weapon.as_mut()) {
                w.damage_hp = 0;
            }
        },
        "beacon.core_weapon.damage_hp",
    );
    refused(
        |m| {
            if let Some(combat) = m.combat.as_mut() {
                combat.under_attack_window_ms = 0;
            }
        },
        "combat.under_attack_window_ms",
    );
    refused(
        |m| {
            if let Some(economy) = m.economy.as_mut() {
                economy.salvage_percent = 101;
            }
        },
        "economy.salvage_percent",
    );
}

#[test]
fn generation_writes_bedrock_in_the_bottom_layers() {
    let world = world(3);
    let layers = i32::from(rules().bedrock_layers_voxels());
    let [width, depth, _] = world.voxels().size();
    let mut y: i32 = 0;
    while y < i32::try_from(depth).expect("a size") {
        let mut x: i32 = 0;
        while x < i32::try_from(width).expect("a size") {
            for z in 0..layers {
                assert_eq!(
                    world.voxels().get([x, y, z]),
                    Some(Material::BEDROCK),
                    "column ({x}, {y}) at z = {z}"
                );
            }
            assert_ne!(world.voxels().get([x, y, layers]), Some(Material::BEDROCK));
            x += 7;
        }
        y += 7;
    }
}

#[test]
fn bedrock_and_the_bore_survive_any_blast() {
    let mut world = world(2);
    let column = *world.bore().columns().first().expect("a bore");
    let before: Vec<Option<Material>> = (0..=column.top)
        .map(|z| world.voxels().get([column.x, column.y, z]))
        .collect();
    for z in [0, column.top >> 1, column.top] {
        for _ in 0..3 {
            blast_once(&mut world, [column.x, column.y, z], 4);
        }
    }
    let after: Vec<Option<Material>> = (0..=column.top)
        .map(|z| world.voxels().get([column.x, column.y, z]))
        .collect();
    assert_eq!(before, after, "the bore keeps its generated material");
    for dx in -3..=3 {
        assert_eq!(
            world.voxels().get([column.x + dx, column.y, 0]),
            Some(Material::BEDROCK),
            "bedrock never cracks"
        );
    }
}

#[test]
fn a_wall_turns_neutral_when_its_last_sphere_dies() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, HOLD_FIRE);
    let at = {
        let [x, y, z] = top(&world, ground(&world, here, 3, 0));
        [x, y, z + 1]
    };
    assert!(
        world
            .request_voxel_edit(VoxelEdit::Set {
                at,
                material: Material::wall(seat(0), false).expect("a wall id"),
                by: None,
            })
            .is_ok()
    );
    assert!(
        world
            .request_damage(hit(DamageTarget::Beacon(home), 1, seat(1), None))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    assert_eq!(
        runner.world().wall_owner(at),
        Some(seat(0)),
        "inside its seat's live sphere"
    );
    assert!(
        runner
            .world_mut()
            .request_damage(hit(DamageTarget::Beacon(home), 100_000, seat(1), None))
            .is_ok()
    );
    play(&mut runner, 1, &mut feed);
    assert_eq!(
        runner.world().wall_owner(at),
        None,
        "neutral once the sphere died"
    );
    assert_eq!(
        runner.world().voxels().get(at),
        Material::wall(seat(0), false),
        "and no voxel was rewritten"
    );
}

// ---------------------------------------------------------------------------
// The threat value and the combat stream
// ---------------------------------------------------------------------------

#[test]
fn the_threat_value_is_the_weapons_damage_per_second() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(0), here, HOLD_FIRE);
    let gun = raise(&mut world, seat(0), home, StructureKind::Autocannon, here);
    let drone = unit(&mut world, seat(0), home, UnitKind::BuildDrone, here);
    let row = rules()
        .structure(StructureKind::Autocannon)
        .and_then(|row| row.weapon)
        .expect("armed");
    let expected = (u64::from(row.damage.raw().unsigned_abs()) * 1_000_000)
        .checked_div(u64::from(row.cooldown_ms.raw().unsigned_abs()))
        .unwrap();
    assert_eq!(
        world
            .threat_of(AssetId::of_structure(gun).expect("an id"))
            .milli_hp_per_second(),
        expected
    );
    assert_eq!(
        world.threat_of(AssetId::of_unit(drone).expect("an id")),
        Threat::NONE
    );
    let core_threat = world.threat_of(AssetId::of_beacon(core(&world, seat(0))).expect("an id"));
    assert!(core_threat > Threat::NONE, "the core is armed");
    assert_eq!(
        world.threat_of(AssetId::of_beacon(home).expect("an id")),
        Threat::NONE
    );
}

#[test]
fn the_combat_stream_is_drawn_from_nowhere_else() {
    // AGENTS.md section 4.7 and S2's plan, E12: `Stream::Combat` is combat's,
    // drawn in `src/world/combat.rs` and declared in `src/math/random.rs`.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![root];
    let mut found: Vec<String> = Vec::new();
    while let Some(dir) = stack.pop() {
        #[allow(
            clippy::disallowed_methods,
            reason = "the listing is collected and sorted before it is read, as clippy.toml's reason string asks"
        )]
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
            .expect("the source tree")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.to_string_lossy().replace('\\', "/");
            if name.ends_with("world/combat.rs") || name.ends_with("math/random.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a source file");
            for (number, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or_default();
                if code.contains("Stream::Combat") {
                    found.push(format!("{name}:{}", number + 1));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "Stream::Combat drawn outside combat: {found:?}"
    );
}

// ---------------------------------------------------------------------------
// The two staged integration tests, in place of scenarios
// ---------------------------------------------------------------------------

/// Run `build` twice and once through a save and restore at tick `at`, and
/// return the first run's hashes at the named ticks, asserting all three runs
/// agree on every one of them.
/// One staged run's start: the runner in its Push, and what to do before
/// each tick.
type Staged = (Runner, Box<dyn Fn(&mut Runner)>);

fn three_ways(
    build: impl Fn() -> Staged,
    ticks: u32,
    named: &[u32],
    save_at: u32,
) -> Vec<(u32, u64)> {
    let run = |restore: bool| -> (Vec<(u32, u64)>, Vec<Event>) {
        let (mut runner, act) = build();
        let mut hashes = Vec::new();
        let mut feed = Vec::new();
        for tick in 1..=ticks {
            act(&mut runner);
            let report = runner.step().expect("runs").expect("in the Push");
            feed.extend_from_slice(runner.events());
            runner.clear_events();
            if named.contains(&tick) {
                hashes.push((tick, report.hash));
            }
            if restore && tick == save_at {
                let saved = Snapshot::capture(runner.world()).expect("a world between ticks");
                let mut fresh = world_of(rules(), 2);
                saved.restore_into(&mut fresh).expect("restores");
                assert_eq!(fresh.state_hash(), runner.world().state_hash());
                *runner.world_mut() = fresh;
            }
        }
        no_drop(runner.world());
        (hashes, feed)
    };
    let (first, feed) = run(false);
    let (second, again) = run(false);
    let (resumed, _) = run(true);
    assert_eq!(
        first, second,
        "the same seed and layout give the same chain"
    );
    assert_eq!(feed, again, "and the same events");
    assert_eq!(first, resumed, "and a save and restore changes nothing");
    first
}

#[test]
fn a_mortar_breaks_a_wall() {
    // A mortar, directed at a wall through the fixture seam, shells it to a
    // gap: the wall voxels crack, then break; the crater in the stone below
    // cracks before it opens.
    let ticks = 1_200;
    let build = || -> Staged {
        let mut world = world(2);
        let here = field(&world);
        let spot_17 = ground(&world, here, -6, 0);
        let home = beacon(&mut world, seat(0), spot_17, HOLD_FIRE);
        let mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, here);
        let wall_column = ground(&world, here, 20, 0);
        let [x, y, z] = top(&world, wall_column);
        for dz in 1..=2 {
            assert!(
                world
                    .request_voxel_edit(VoxelEdit::Set {
                        at: [x, y, z + dz],
                        material: Material::wall(seat(1), false).expect("a wall id"),
                        by: Some(seat(1)),
                    })
                    .is_ok()
            );
        }
        let runner = pushing(world);
        // Each shell is aimed at the column's surface as it now stands, so
        // the shelling digs on: the wall, the dirt, then the stone.
        let act: Box<dyn Fn(&mut Runner)> = Box::new(move |runner: &mut Runner| {
            let Some(top) = runner.world().voxels().top_solid_z(x, y) else {
                return;
            };
            let aim = [
                Fx::from_voxels(i16::try_from(x).expect("an x")),
                Fx::from_voxels(i16::try_from(y).expect("a y")),
                Fx::from_voxels(i16::try_from(top + 1).expect("a z")),
            ];
            let _ = runner.world_mut().order_shell(mortar, aim);
        });
        (runner, act)
    };
    let hashes = three_ways(build, ticks, &[1, 100, 300, 600, 1_200], 250);
    assert_eq!(hashes.len(), 5);
    // And the wall is gone.
    let (mut runner, act) = build();
    let mut feed = Vec::new();
    let here = field(runner.world());
    let [x, y, z] = top(runner.world(), ground(runner.world(), here, 20, 0));
    let cracked = Material::wall(seat(1), true);
    let mut saw_cracked = false;
    let mut saw_stone_cracked = false;
    for _ in 0..ticks {
        act(&mut runner);
        play(&mut runner, 1, &mut feed);
        let voxels = runner.world().voxels();
        saw_cracked |= (1..=2).any(|dz| voxels.get([x, y, z + dz]) == cracked);
        saw_stone_cracked |=
            (z - 4..=z).any(|zz| voxels.get([x, y, zz]) == Some(Material::STONE_CRACKED_ONCE));
    }
    assert!(saw_cracked, "a wall voxel cracks before it breaks");
    assert!(
        saw_stone_cracked,
        "the stone under it cracks before it opens"
    );
    let world = runner.world();
    assert!(count(&feed, EventKind::ShellLanded) >= 2);
    for dz in 1..=2 {
        assert_eq!(
            world.voxels().get([x, y, z + dz]),
            Some(Material::AIR),
            "a gap at {dz}"
        );
    }
}

#[test]
fn a_raid_on_a_mortar() {
    // Raiders dive across a mortar inside the core's reach; the autocannon
    // beside it and the core, armed with its raw rote (its gun starts
    // stood down, decisions-log item 303), kill them as they move, and each
    // leaves a wreck.
    let ticks = 400;
    let build = || -> Staged {
        let mut world = world(2);
        let core_at = beacon_at(&world, core(&world, seat(0)));
        world.set_common(
            core(&world, seat(0)),
            Common {
                roe: FREE_FIRE,
                retreat_hp_pct: 0,
            },
        );
        let home = core(&world, seat(0));
        let mortar_at = ground(&world, core_at, 10, 0);
        let _mortar = raise(&mut world, seat(0), home, StructureKind::Mortar, mortar_at);
        let spot_18 = ground(&world, core_at, 6, 0);
        let _gun = raise(
            &mut world,
            seat(0),
            home,
            StructureKind::Autocannon,
            spot_18,
        );
        arm_the_core(&mut world, seat(0));
        // The raiders' home lies beyond the core, so they walk home across
        // the defences.
        let raid_at = ground(&world, core_at, 24, 0);
        let through = ground(&world, core_at, -24, 0);
        let raid_home = beacon(&mut world, seat(1), through, FREE_FIRE);
        quiet(&mut world, raid_home);
        for _ in 0..3 {
            let _ = unit(&mut world, seat(1), raid_home, UnitKind::Raider, raid_at);
        }
        let runner = pushing(world);
        let act: Box<dyn Fn(&mut Runner)> = Box::new(|_: &mut Runner| {});
        (runner, act)
    };
    let hashes = three_ways(build, ticks, &[1, 50, 200, 400], 120);
    assert_eq!(hashes.len(), 4);
    let (mut runner, _) = build();
    let mut feed = Vec::new();
    play(&mut runner, ticks, &mut feed);
    // Seat 0's raw guns fire on whatever moves, its own drones among them
    // (decisions-log item 290 (3)), so only seat 1's losses are counted.
    let raiders_lost = feed
        .iter()
        .filter(|event| event.kind == EventKind::UnitDestroyed && event.seat == Some(seat(1)))
        .count();
    assert_eq!(raiders_lost, 3, "every raider died");
    assert!(count(&feed, EventKind::WreckLeft) >= 3, "and left a wreck");
    let world = runner.world();
    assert_eq!(world.tally(seat(1)).expect("a seat").losses, 3);
    assert!(world.tally(seat(0)).expect("a seat").kills >= 3);
    assert!(world.combat_counts().shots() > 0);
    let _ = Hp::ZERO;
}

/// Every shot a tick fires is in the tick's shot list, once, with its asset's
/// seat, and the list holds that tick's shots alone (decisions-log item 289):
/// derived output a host reads after each tick, emptied as the next opens.
#[test]
fn every_shot_of_a_tick_is_listed_and_the_list_empties_at_the_next() {
    let mut world = world(2);
    let core_at = beacon_at(&world, core(&world, seat(0)));
    world.set_common(
        core(&world, seat(0)),
        Common {
            roe: FREE_FIRE,
            retreat_hp_pct: 0,
        },
    );
    let home = core(&world, seat(0));
    let spot = ground(&world, core_at, 6, 0);
    let _gun = raise(&mut world, seat(0), home, StructureKind::Autocannon, spot);
    let raid_at = ground(&world, core_at, 12, 0);
    let raid_home = beacon(&mut world, seat(1), raid_at, FREE_FIRE);
    quiet(&mut world, raid_home);
    for _ in 0..3 {
        let _ = unit(&mut world, seat(1), raid_home, UnitKind::Raider, raid_at);
    }
    let mut runner = pushing(world);
    let mut listed = 0_usize;
    for _ in 0..400 {
        let before = runner.world().combat_counts().shots();
        runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"))
            .expect("still in the Push");
        runner.clear_events();
        let world = runner.world();
        let fired = world.combat_counts().shots() - before;
        assert_eq!(
            u64::try_from(world.shots().len()).expect("a count"),
            fired,
            "the list holds this tick's shots, each once"
        );
        let mut assets = Vec::new();
        for shot in world.shots() {
            assert!(
                shot.seat == seat(0) || shot.seat == seat(1),
                "a shot names its asset's seat: {shot:?}"
            );
            assert!(
                !assets.contains(&shot.asset),
                "one shot a firer a tick: {shot:?}"
            );
            assets.push(shot.asset);
            assert!(world.shot_slot(shot.asset).is_some(), "an armed row's slot");
        }
        listed += world.shots().len();
    }
    assert!(listed > 0, "the fight fired");
    assert_eq!(
        runner
            .world()
            .combat_counts()
            .dropped(CombatDrop::ShotUntold),
        0,
        "no shot went untold"
    );
}

#[test]
fn the_core_autocannon_fires_while_its_core_is_dormant() {
    // Item 146 (3) (k): the core's autocannon runs off the deep bore, so
    // dormancy, which powers down what the grid feeds, neither blinds nor
    // silences it (spec section 5).
    // Its gun starts stood down (decisions-log item 303), so the test arms
    // it, and a raw rote fires on motion: the raider walks home through its
    // reach.
    let mut world = world(2);
    arm_the_core(&mut world, seat(0));
    let core0 = core(&world, seat(0));
    let core_at = beacon_at(&world, core0);
    let raider_at = ground(&world, core_at, 10, -6);
    let raider_home_spot = ground(&world, core_at, 30, 0);
    let raider_home = beacon(&mut world, seat(1), raider_home_spot, HOLD_FIRE);
    quiet(&mut world, raider_home);
    let raider = unit(
        &mut world,
        seat(1),
        raider_home,
        UnitKind::Raider,
        raider_at,
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let full = runner.world().unit_max_hp(UnitKind::Raider).raw();
    let mut hit_while_dark = false;
    for _ in 0..40 {
        runner.world_mut().set_dormant(core0, true);
        let before = unit_hp(runner.world(), raider);
        let dark = {
            let world = runner.world();
            let row = world.beacons().row_of(core0).expect("the core");
            world.beacons().dormant()[row.index()]
        };
        play(&mut runner, 1, &mut feed);
        if dark && unit_hp(runner.world(), raider) < before {
            hit_while_dark = true;
        }
    }
    assert!(unit_hp(runner.world(), raider) < full, "the core fired");
    assert!(hit_while_dark, "and fired on a tick it began dark");
}

/// A beacon that fabricates nothing: a Survey writ with no scouts. S2's
/// `site` lets a Build beacon field repair drones for the work in hand -- a
/// wounded unit, a wreck -- which would heal a test's casualty or lift its
/// wreck before the test reads it. A writ written clears the beacon's
/// settings, as a visit's does, so its Common settings (its rules of
/// engagement) are written back.
fn quiet(world: &mut World, beacon: BeaconId) {
    let row = world.beacons().row_of(beacon).expect("the beacon stands");
    let common = world.beacons().commons()[row.index()];
    world.set_writ(beacon, MandateKind::Survey);
    world.set_common(beacon, common);
}

/// The `killing_shot` lines of `feed`, each with its seat, firer and value
/// read (decisions-log item 258).
fn killing_shots(feed: &[Event]) -> Vec<(Option<SeatId>, Option<AssetId>, KillingShot)> {
    feed.iter()
        .filter(|event| event.kind == EventKind::KillingShot)
        .map(|event| {
            (
                event.seat,
                event.subject,
                KillingShot::of_value(event.value).expect("a value the sim wrote reads back"),
            )
        })
        .collect()
}

fn kind_byte(id: u8) -> Option<NonZeroU8> {
    NonZeroU8::new(id)
}

/// Item 258: the killing shot is the order of the largest amount an asset
/// dealt on the tick its victim died, ties to the lowest seat and then the
/// earliest filed; an order no asset dealt is never the shot, however large;
/// and the line is the firer's seat's, naming the victim, both kinds, and
/// neither pursuit nor attack where there was none.
#[test]
fn the_killing_shot_is_the_largest_order_an_asset_dealt() {
    let mut world = world(3);
    let here = field(&world);
    let homes: Vec<BeaconId> = (0..3_u8)
        .map(|raw| {
            let at = ground(&world, here, 20 * i32::from(raw) - 20, 30);
            beacon(&mut world, seat(raw), at, HOLD_FIRE)
        })
        .collect();
    let firer = |world: &mut World, raw: u8| {
        let at = ground(world, here, 20 * i32::from(raw) - 20, 26);
        let id = unit(
            world,
            seat(raw),
            homes[usize::from(raw)],
            UnitKind::Raider,
            at,
        );
        AssetId::of_unit(id).expect("an id")
    };
    let first = firer(&mut world, 0);
    let second = firer(&mut world, 1);
    let own = firer(&mut world, 2);
    let victim = unit(&mut world, seat(2), homes[2], UnitKind::Raider, here);
    let hp = i64::from(unit_hp(&world, victim));
    for order in [
        // Nobody's asset: the largest, and never the shot.
        hit(DamageTarget::Unit(victim), hp * 4, seat(1), None),
        // Filed first, the higher seat's tie loses to the lower seat's.
        hit(DamageTarget::Unit(victim), hp, seat(1), Some(second)),
        hit(DamageTarget::Unit(victim), hp, seat(0), Some(first)),
        // The victim's own seat's, smaller.
        hit(DamageTarget::Unit(victim), 1, seat(2), Some(own)),
    ] {
        assert!(world.request_damage(order).is_ok());
    }
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    assert_eq!(unit_hp(runner.world(), victim), 0, "it died");
    assert_eq!(
        killing_shots(&feed),
        vec![(
            Some(seat(0)),
            Some(first),
            KillingShot {
                victim: AssetId::of_unit(victim).expect("an id"),
                victim_seat: seat(2),
                victim_kind: kind_byte(UnitKind::Raider.id()),
                firer_kind: kind_byte(UnitKind::Raider.id()),
                victim_pursuing: false,
                victim_attacking: false,
            }
        )],
        "one line, the lower seat's tied order's"
    );
}

/// Item 258: a death to damage no asset dealt has no killing shot, though it
/// is credited; and a shot on the firer's own seat's commander is told, the
/// victim's seat the firer's.
#[test]
fn a_death_no_asset_dealt_tells_no_shot_and_a_seats_own_shot_is_told() {
    let mut world = world(2);
    let here = field(&world);
    let home = beacon(&mut world, seat(1), here, HOLD_FIRE);
    let victim = unit(&mut world, seat(1), home, UnitKind::Raider, here);
    let hp = i64::from(unit_hp(&world, victim));
    assert!(
        world
            .request_damage(hit(DamageTarget::Unit(victim), hp, seat(0), None))
            .is_ok()
    );
    let commander = world.commander_of(seat(0)).expect("seat 0's commander");
    let own_at = ground(&world, here, 0, 20);
    let own_home = beacon(&mut world, seat(0), own_at, HOLD_FIRE);
    let gun_at = ground(&world, here, 0, 22);
    let gun = unit(&mut world, seat(0), own_home, UnitKind::Raider, gun_at);
    let gun = AssetId::of_unit(gun).expect("an id");
    let commander_hp = i64::from(world.unit_max_hp(UnitKind::Commander).raw());
    assert!(
        world
            .request_damage(hit(
                DamageTarget::Unit(commander),
                commander_hp,
                seat(0),
                Some(gun)
            ))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    assert_eq!(
        count(&feed, EventKind::KillCredited),
        1,
        "the raider is credited"
    );
    let shots = killing_shots(&feed);
    assert_eq!(
        shots.len(),
        1,
        "only the commander's death had a shot: {shots:?}"
    );
    let (whose, firer, shot) = shots[0];
    assert_eq!((whose, firer), (Some(seat(0)), Some(gun)));
    assert_eq!(shot.victim, AssetId::of_unit(commander).expect("an id"));
    assert_eq!(shot.victim_seat, seat(0), "its own seat's");
    assert_eq!(shot.victim_kind, kind_byte(UnitKind::Commander.id()));
}

/// Item 258: a unit out with its Attack beacon's launched force is pursuing,
/// and its seat is attacking the seat its force goes after, not any other.
#[test]
fn a_raider_out_on_a_launched_attack_is_pursuing_and_attacking_only_its_target() {
    let mut world = world(3);
    let here = field(&world);
    // In the Attack beacon's sight, so its force knows where it stands.
    let target_at = ground(&world, here, -16, 0);
    let target = beacon(&mut world, seat(0), target_at, HOLD_FIRE);
    let post = world
        .place_beacon_directly(seat(1), here, MandateKind::Attack, PRIORITY_NORMAL)
        .expect("an Attack beacon");
    assert!(world.set_attack(
        post,
        AttackSettings {
            aim: Aim::Beacon(target),
            // Once the beacon has had its look.
            launch_ms: Some(500),
            waves: 1,
            ..AttackSettings::default()
        },
        &[],
    ));
    let raider = unit(&mut world, seat(1), post, UnitKind::Raider, here);
    // A gun of each other seat's, out of the way, and a drone of seat 1's at
    // a home of its own.
    let gun = |world: &mut World, raw: u8, dy: i32| {
        let home_at = ground(world, here, 30, dy);
        let home = beacon(world, seat(raw), home_at, HOLD_FIRE);
        let at = ground(world, here, 30, dy + 2);
        let id = unit(world, seat(raw), home, UnitKind::Raider, at);
        AssetId::of_unit(id).expect("an id")
    };
    let from_zero = gun(&mut world, 0, 30);
    let from_two = gun(&mut world, 2, -30);
    let idle_home_at = ground(&world, here, -30, 0);
    let idle_home = beacon(&mut world, seat(1), idle_home_at, HOLD_FIRE);
    let idle_at = ground(&world, here, -30, 2);
    let idle = unit(
        &mut world,
        seat(1),
        idle_home,
        UnitKind::BuildDrone,
        idle_at,
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert_eq!(
        runner.world().attack().row_of(post).map(|row| row.phase),
        Some(Phase::Launched),
        "the force launched"
    );
    let raider_hp = i64::from(unit_hp(runner.world(), raider));
    let idle_hp = i64::from(unit_hp(runner.world(), idle));
    for order in [
        hit(
            DamageTarget::Unit(raider),
            raider_hp,
            seat(0),
            Some(from_zero),
        ),
        hit(DamageTarget::Unit(idle), idle_hp, seat(2), Some(from_two)),
    ] {
        assert!(runner.world_mut().request_damage(order).is_ok());
    }
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let shots = killing_shots(&feed);
    let of = |victim: UnitId| {
        let victim = AssetId::of_unit(victim).expect("an id");
        shots
            .iter()
            .find(|(_, _, shot)| shot.victim == victim)
            .map(|(_, _, shot)| (shot.victim_pursuing, shot.victim_attacking))
    };
    assert_eq!(of(raider), Some((true, true)), "out on the raid, on seat 0");
    assert_eq!(
        of(idle),
        Some((false, false)),
        "a drone at home, and seat 1 is not attacking seat 2"
    );
}

/// Item 258: a killing shot's value reads back as written, and a value with a
/// bit no field uses is refused.
#[test]
fn a_killing_shots_value_reads_back_and_refuses_bits_it_does_not_use() {
    let shot = KillingShot {
        victim: AssetId::of_structure(StructureId::new(7)).expect("an id"),
        victim_seat: seat(2),
        victim_kind: kind_byte(StructureKind::Sentry.id()),
        firer_kind: None,
        victim_pursuing: true,
        victim_attacking: true,
    };
    assert_eq!(KillingShot::of_value(shot.value()), Some(shot));
    let on_a_beacon = KillingShot {
        victim: AssetId::of_beacon(BeaconId::new(3)).expect("an id"),
        victim_kind: None,
        firer_kind: kind_byte(UnitKind::Raider.id()),
        victim_pursuing: false,
        victim_attacking: false,
        ..shot
    };
    assert_eq!(
        KillingShot::of_value(on_a_beacon.value()),
        Some(on_a_beacon)
    );
    assert!(shot.value() >= 0);
    for bit in 58..64 {
        assert_eq!(
            KillingShot::of_value(shot.value() | (1_i64 << bit)),
            None,
            "bit {bit}"
        );
    }
}

/// Item 258: amount comes before seat, and among one seat's equal orders the
/// earliest filed is the shot.
#[test]
fn a_larger_order_beats_a_lower_seat_and_the_earliest_filed_breaks_a_tie() {
    let mut world = world(3);
    let here = field(&world);
    let homes: Vec<BeaconId> = (0..3_u8)
        .map(|raw| {
            let at = ground(&world, here, 20 * i32::from(raw) - 20, 30);
            beacon(&mut world, seat(raw), at, HOLD_FIRE)
        })
        .collect();
    let gun = |world: &mut World, raw: u8, dx: i32| {
        let at = ground(world, here, 20 * i32::from(raw) - 20 + dx, 26);
        let id = unit(
            world,
            seat(raw),
            homes[usize::from(raw)],
            UnitKind::Raider,
            at,
        );
        AssetId::of_unit(id).expect("an id")
    };
    let low = gun(&mut world, 0, 0);
    let high = gun(&mut world, 1, 0);
    let first = gun(&mut world, 0, 2);
    let second = gun(&mut world, 0, 4);
    let larger = unit(&mut world, seat(2), homes[2], UnitKind::Raider, here);
    let at = ground(&world, here, 4, 0);
    let tied = unit(&mut world, seat(2), homes[2], UnitKind::Raider, at);
    let hp = i64::from(unit_hp(&world, larger));
    for order in [
        hit(DamageTarget::Unit(larger), hp, seat(0), Some(low)),
        hit(DamageTarget::Unit(larger), hp + 1, seat(1), Some(high)),
        hit(DamageTarget::Unit(tied), hp, seat(0), Some(first)),
        hit(DamageTarget::Unit(tied), hp, seat(0), Some(second)),
    ] {
        assert!(world.request_damage(order).is_ok());
    }
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let firer_of = |victim: UnitId| {
        let victim = AssetId::of_unit(victim).expect("an id");
        killing_shots(&feed)
            .into_iter()
            .find(|(_, _, shot)| shot.victim == victim)
            .map(|(seat, firer, _)| (seat, firer))
    };
    assert_eq!(
        firer_of(larger),
        Some((Some(seat(1)), Some(high))),
        "amount first"
    );
    assert_eq!(
        firer_of(tied),
        Some((Some(seat(0)), Some(first))),
        "then filing"
    );
}

/// Item 258: a structure killed by a Sentry names both by their structure
/// kinds; a beacon has no kind; and a firer whose row is gone is told with
/// no kind.
#[test]
fn a_structure_a_beacon_and_a_gone_firer_are_told_by_their_kinds() {
    let mut world = world(2);
    let here = field(&world);
    let own_home_at = ground(&world, here, 0, -20);
    let own_home = beacon(&mut world, seat(0), own_home_at, HOLD_FIRE);
    let sentry_at = ground(&world, here, 0, -16);
    let sentry = world
        .raise_structure(seat(0), own_home, StructureKind::Sentry, sentry_at)
        .expect("a Sentry");
    let sentry = AssetId::of_structure(sentry).expect("an id");
    let gone_at = ground(&world, here, 4, -18);
    let gone = unit(&mut world, seat(0), own_home, UnitKind::Raider, gone_at);
    let their_home = beacon(&mut world, seat(1), here, HOLD_FIRE);
    let their_spare_at = ground(&world, here, 10, 0);
    let their_spare = beacon(&mut world, seat(1), their_spare_at, HOLD_FIRE);
    let gun_at = ground(&world, here, 0, 4);
    let gun = world
        .raise_structure(seat(1), their_home, StructureKind::Autocannon, gun_at)
        .expect("an Autocannon");
    // The raider dies first, on its own: its row is then gone.
    let raider_hp = i64::from(unit_hp(&world, gone));
    assert!(
        world
            .request_damage(hit(DamageTarget::Unit(gone), raider_hp, seat(1), None))
            .is_ok()
    );
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert_eq!(unit_hp(runner.world(), gone), 0);
    let gone = AssetId::of_unit(gone).expect("an id");
    let big = 1_000_000;
    for order in [
        hit(DamageTarget::Structure(gun), big, seat(0), Some(sentry)),
        hit(DamageTarget::Beacon(their_spare), big, seat(0), Some(gone)),
    ] {
        assert!(runner.world_mut().request_damage(order).is_ok());
    }
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let shots = killing_shots(&feed);
    let on_gun = shots
        .iter()
        .find(|(_, firer, _)| *firer == Some(sentry))
        .expect("the Sentry's shot");
    assert_eq!(on_gun.2.victim, AssetId::of_structure(gun).expect("an id"));
    assert_eq!(
        on_gun.2.victim_kind,
        kind_byte(StructureKind::Autocannon.id())
    );
    assert_eq!(on_gun.2.firer_kind, kind_byte(StructureKind::Sentry.id()));
    let on_beacon = shots
        .iter()
        .find(|(_, firer, _)| *firer == Some(gone))
        .expect("the gone raider's shot");
    assert_eq!(
        on_beacon.2.victim,
        AssetId::of_beacon(their_spare).expect("an id")
    );
    assert_eq!(on_beacon.2.victim_kind, None, "a beacon has no kind");
    assert_eq!(on_beacon.2.firer_kind, None, "the firer's row had gone");
}

/// Item 258: a Defend beacon's guard is pursuing while its guards have a
/// quarry, and its picket's scout is not.
#[test]
fn a_defend_guard_with_a_quarry_is_pursuing_and_its_picket_is_not() {
    let mut world = world(2);
    let here = field(&world);
    let post = world
        .place_beacon_directly(seat(1), here, MandateKind::Defend, PRIORITY_NORMAL)
        .expect("a Defend beacon");
    world.set_common(
        post,
        Common {
            roe: FREE_FIRE,
            retreat_hp_pct: 0,
        },
    );
    let guard = unit(&mut world, seat(1), post, UnitKind::Raider, here);
    let picket_at = ground(&world, here, 2, 0);
    let picket = unit(&mut world, seat(1), post, UnitKind::Scout, picket_at);
    let threat_home_at = ground(&world, here, 0, 40);
    let threat_home = beacon(&mut world, seat(0), threat_home_at, HOLD_FIRE);
    let threat_at = ground(&world, here, 0, 3);
    let threat = unit(
        &mut world,
        seat(0),
        threat_home,
        UnitKind::Raider,
        threat_at,
    );
    let threat = AssetId::of_unit(threat).expect("an id");
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let mut quarry = false;
    for _ in 0..40 {
        play(&mut runner, 1, &mut feed);
        quarry = runner
            .world()
            .defend()
            .row_of(post)
            .is_some_and(|row| row.quarry != pharmakos_sim::tables::NO_QUARRY);
        if quarry {
            break;
        }
    }
    assert!(quarry, "the guards took the raider as their quarry");
    for victim in [guard, picket] {
        let hp = i64::from(unit_hp(runner.world(), victim));
        assert!(
            runner
                .world_mut()
                .request_damage(hit(DamageTarget::Unit(victim), hp, seat(0), Some(threat)))
                .is_ok()
        );
    }
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let pursuing = |victim: UnitId| {
        let victim = AssetId::of_unit(victim).expect("an id");
        killing_shots(&feed)
            .into_iter()
            .find(|(_, _, shot)| shot.victim == victim)
            .map(|(_, _, shot)| shot.victim_pursuing)
    };
    assert_eq!(pursuing(guard), Some(true), "a guard with a quarry");
    assert_eq!(pursuing(picket), Some(false), "a picket keeps its post");
}

/// Item 258: a launched raid aimed at a voxel inside a seat's sphere is an
/// attack on that seat.
#[test]
fn a_raid_on_a_voxel_inside_a_seats_sphere_attacks_that_seat() {
    let mut world = world(3);
    let here = field(&world);
    let target = core(&world, seat(0));
    let aim = beacon_at(&world, target);
    let [x, y] = column(aim);
    let voxel = [
        i16::try_from(x).expect("a column"),
        i16::try_from(y).expect("a column"),
        i16::try_from(aim[2].floor_voxels()).expect("a height"),
    ];
    let post = world
        .place_beacon_directly(seat(1), here, MandateKind::Attack, PRIORITY_NORMAL)
        .expect("an Attack beacon");
    assert!(world.set_attack(
        post,
        AttackSettings {
            aim: Aim::Voxel(voxel),
            force_size: Some(1),
            waves: 1,
            ..AttackSettings::default()
        },
        &[],
    ));
    let raider = unit(&mut world, seat(1), post, UnitKind::Raider, here);
    let gun = |world: &mut World, raw: u8, dy: i32| {
        let home_at = ground(world, here, 30, dy);
        let home = beacon(world, seat(raw), home_at, HOLD_FIRE);
        let at = ground(world, here, 30, dy + 2);
        let id = unit(world, seat(raw), home, UnitKind::Raider, at);
        AssetId::of_unit(id).expect("an id")
    };
    let from_zero = gun(&mut world, 0, 30);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 20, &mut feed);
    assert_eq!(
        runner.world().attack().row_of(post).map(|row| row.phase),
        Some(Phase::Launched),
        "the force launched"
    );
    let hp = i64::from(unit_hp(runner.world(), raider));
    assert!(
        runner
            .world_mut()
            .request_damage(hit(
                DamageTarget::Unit(raider),
                hp,
                seat(0),
                Some(from_zero)
            ))
            .is_ok()
    );
    let mut feed = Vec::new();
    play(&mut runner, 1, &mut feed);
    let shots = killing_shots(&feed);
    assert_eq!(shots.len(), 1, "{shots:?}");
    assert!(shots[0].2.victim_attacking, "a raid into seat 0's sphere");
    assert!(shots[0].2.victim_pursuing);
}

// --- Kin on the network (M7's `sense1b2-marks`; `sensing.md`, section 4.1). ---

/// How a mortar's shell on a mark is set up beside a raider of its own.
#[derive(Clone, Copy)]
struct OnAMark {
    /// The mortar's one card's shot.
    shot: Shot,
    /// Whether the seat holds kin on the network.
    kin: bool,
    /// Whether its raider was made with the seat's kin tag.
    tagged: bool,
    /// Whether the Stake that sees the raider is cabled into the mortar's
    /// network.
    cabled: bool,
}

/// A mortar whose Stake has marked two contacts neither sees any more, `near`
/// with a raider of the mortar's own seat standing beside it and `far` with
/// none, and a Stake of the seat's that sees the raider.
struct Beside {
    runner: Runner,
    near: [Fx; 3],
    far: [Fx; 3],
    own: UnitId,
}

/// Build [`Beside`] and play until the first shell is fired, or 40 ticks.
fn on_a_mark_beside_its_own(set: OnAMark) -> Beside {
    let mut world = world(2);
    let here = field(&world);
    let stake = |world: &mut World, dx: i32, dy: i32| {
        let at = ground(world, here, dx, dy);
        let id = beacon(world, seat(0), at, HOLD_FIRE);
        quiet(world, id);
        assert!(world.press_directly(id, Press::Vouch));
        assert!(world.press_directly(id, Press::Commission));
        id
    };
    // The mortar's Stake is on the network through its partner, whatever the
    // Stake that watches is cabled to.
    let home = stake(&mut world, -6, 0);
    let partner = stake(&mut world, -12, -6);
    let watcher = stake(&mut world, 30, 6);
    assert!(world.lay_cable_directly(seat(0), home, partner));
    raise(&mut world, seat(0), home, StructureKind::Mortar, here);
    if set.cabled {
        assert!(world.lay_cable_directly(seat(0), partner, watcher));
    }
    let card = Card {
        when: Reading::MarkedInRange,
        act: Act::Fire(set.shot),
    };
    world
        .install_rote(home, Machine::Structure(StructureKind::Mortar), &[card])
        .expect("the rote installs");
    for licence in [Licence::ClearBlast, Licence::TargetChoice] {
        assert!(world.award_licence_directly(seat(0), licence, 0));
    }
    if set.kin {
        assert!(world.award_licence_directly(seat(0), Licence::KinNetwork, 0));
    }
    let theirs_at = ground(&world, here, 34, 40);
    let theirs = beacon(&mut world, seat(1), theirs_at, HOLD_FIRE);
    quiet(&mut world, theirs);
    let (near, far) = (ground(&world, here, 30, 0), ground(&world, here, 30, -16));
    let contacts = [near, far].map(|at| unit(&mut world, seat(1), theirs, UnitKind::Raider, at));
    let own_at = ground(&world, here, 30, 1);
    let own = if set.tagged {
        world.field_kin_unit(seat(0), watcher, UnitKind::Raider, own_at)
    } else {
        world.field_unit(seat(0), watcher, UnitKind::Raider, own_at)
    }
    .expect("a raider of the mortar's own seat");
    let mut runner = pushing(world);
    // The mortar is raised with its cooldown still to run.
    let ready = runner.world().rules().structure(StructureKind::Mortar);
    let ready = ready.and_then(|row| row.weapon).expect("a weapon");
    let held = [(contacts[0], near), (contacts[1], far), (own, own_at)];
    for tick in 0..ready.cooldown_ticks() + 40 {
        for (unit, at) in held {
            assert!(runner.world_mut().place_unit_directly(unit, at));
        }
        if tick == ready.cooldown_ticks() {
            for contact in contacts {
                let contact = AssetId::of_unit(contact).expect("an asset").raw();
                assert!(
                    runner
                        .world_mut()
                        .post_mark_directly(seat(0), contact, home)
                );
            }
        }
        play(&mut runner, 1, &mut Vec::new());
        if !runner.world().shells().is_empty() {
            break;
        }
    }
    // What stands: the Stake that watches sees the raider, and neither the
    // mortar nor its Stake does.
    let world = runner.world();
    let target = world.unit_target(world.units().row_of(own).expect("it").index());
    let target = target.expect("a target");
    let sees = |asset: AssetId| {
        let eyes = world.sensor_of(asset).expect("its eyes");
        world.sensor_sees(&eyes, target)
    };
    assert_eq!(
        world.grade_in_force(watcher) == Some(Grade::Commissioned),
        set.cabled,
        "joined, or not"
    );
    assert!(sees(AssetId::of_beacon(watcher).expect("an asset")));
    assert!(!sees(AssetId::of_beacon(home).expect("an asset")));
    let mortar = world.structures().ids()[0];
    assert!(!sees(
        AssetId::of_structure(StructureId::new(mortar)).expect("an asset")
    ));
    Beside {
        runner,
        near,
        far,
        own,
    }
}

/// A clear blast at the nearest.
const CLEAR_BLAST: Shot = Shot {
    check: Check::ClearBlast,
    choose: Chooser::Nearest,
};

/// Once its seat holds kin on the network, a mortar's clear blast spares a
/// tagged raider it cannot see and any Stake its own is cabled to does, and
/// takes the next contact; an untagged one, or one only a Stake off its
/// network sees, it does not know of.
#[test]
fn clear_blast_spares_a_tagged_friend_a_network_stake_sees() {
    for (tagged, cabled) in [(true, true), (false, true), (true, false)] {
        let beside = on_a_mark_beside_its_own(OnAMark {
            shot: CLEAR_BLAST,
            kin: true,
            tagged,
            cabled,
        });
        let spared = tagged && cabled;
        let aim = if spared { beside.far } else { beside.near };
        assert_eq!(
            beside.runner.world().shells().aims(),
            [aim],
            "tagged: {tagged}; cabled: {cabled}"
        );
    }
}

/// Until its seat holds kin on the network, a mortar firing on a mark knows
/// nothing of a raider of its own it does not see, tagged or not, whatever its
/// check, and its shell hurts it (`sensing.md`, section 4.1).
#[test]
fn without_kin_on_the_network_a_mortar_on_a_mark_may_hit_its_own_raider() {
    let Beside {
        mut runner,
        near,
        own,
        ..
    } = on_a_mark_beside_its_own(OnAMark {
        shot: CLEAR_BLAST,
        kin: false,
        tagged: true,
        cabled: true,
    });
    assert_eq!(runner.world().shells().aims(), [near]);
    let own_row = runner.world().units().row_of(own).expect("it").index();
    let own_at = runner.world().units().positions()[own_row];
    let mut feed = Vec::new();
    while !runner.world().shells().is_empty() {
        assert!(runner.world_mut().place_unit_directly(own, own_at));
        play(&mut runner, 1, &mut feed);
    }
    play(&mut runner, 2, &mut feed);
    assert!(
        unit_hp(runner.world(), own) < runner.world().unit_max_hp(UnitKind::Raider).raw(),
        "its own shell hurt it"
    );
    assert_eq!(count(&feed, EventKind::BlastHitOwn), 1, "and it is told");
}

/// The chooser that takes the contact furthest from its own reads the same
/// friends: with none it knows of, the nearest; with a tagged raider the
/// network tells it of, the one that raider does not stand beside.
#[test]
fn furthest_from_its_own_reads_the_friends_the_network_tells_of() {
    for kin in [false, true] {
        let beside = on_a_mark_beside_its_own(OnAMark {
            shot: Shot {
                check: Check::None,
                choose: Chooser::FurthestFromOwn,
            },
            kin,
            tagged: true,
            cabled: true,
        });
        let aim = if kin { beside.far } else { beside.near };
        assert_eq!(beside.runner.world().shells().aims(), [aim], "kin: {kin}");
    }
}

/// The kin line's second step grants kin on the network, at the settlement
/// whose entered proof reaches it, after the kin tag at the first.
#[test]
fn the_kin_lines_second_step_grants_kin_on_the_network() {
    for (second, granted) in [(200, true), (1_000_000, false)] {
        let table = edited(|message| {
            let study = message.study.as_mut().expect("the study block");
            study.kin_thresholds = vec![100, second];
        });
        let mut world = World::new(&WorldConfig {
            match_seed: SEED,
            seats: 2,
            rules: table,
            match_settings: MatchSettings {
                segment_lengths_ms: vec![120_000],
                round_limit: 3,
                first_round: Some(FirstRound::WarmStart),
            },
        })
        .unwrap_or_else(|error| panic!("generating the world: {error}"));
        let home = core(&world, seat(0));
        let at = ground(&world, beacon_at(&world, home), 5, 0);
        world
            .raise_house(seat(0), home, at, Line::Kin)
            .expect("a House on the kin line");
        let mut runner = pushing(world);
        while runner.step().expect("the tick runs").is_some() {}
        let held = runner.world().licences();
        assert!(held.holds(seat(0), Licence::KinTag));
        assert_eq!(held.holds(seat(0), Licence::KinNetwork), granted);
    }
}

/// The kin line has two steps in this build, so a table with any other count
/// of thresholds is refused at load by name.
#[test]
fn a_kin_line_without_its_two_thresholds_is_refused_at_load() {
    for (kin, loads) in [
        (vec![7_200, 14_400], true),
        (vec![7_200], false),
        (vec![7_200, 14_400, 21_600], false),
    ] {
        let read = try_edited(|message| {
            let study = message.study.as_mut().expect("the study block");
            study.kin_thresholds.clone_from(&kin);
        });
        match read {
            Ok(_) => assert!(loads, "{kin:?} loaded"),
            Err(pharmakos_sim::RulesError::OutOfRange { field, .. }) => {
                assert!(!loads, "{kin:?} is refused");
                assert_eq!(field, "study.kin_thresholds");
            }
            Err(other) => panic!("{kin:?}: {other:?}"),
        }
    }
}
