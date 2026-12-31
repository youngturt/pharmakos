// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! S2's `dfnd`: the Defend mandate, the threat estimate and the bodyguard (S2's
//! plan, task `dfnd`; its Acceptance list, under the names it gives them).
//!
//! The arrangements are put in the world through fixture seams
//! ([`World::place_beacon_directly`], [`World::set_defend`],
//! [`World::field_unit`]), so each test isolates one rule; the committed
//! scenario `scenarios/s2/guards-escort-the-commander` plays the same rules
//! from a sealed playbook. Numbers are read from the rules table, never pinned.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::interpreter::{
    BeaconSpec, Filter, Plan, beacon_under_attack, resolve_beacon_in, resolve_beacon_now,
};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{
    BeaconId, Common, DefendSettings, NO_QUARRY, PRIORITY_NORMAL, Pursue, SeatId, UnitId, UnitKind,
};
use pharmakos_sim::world::{DamageOrder, DamageTarget, Roe, World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0001;

/// `MandateSettings.Roe`'s wire values.
const HOLD_FIRE: u8 = 1;
const RETURN_FIRE: u8 = 2;

/// `spec` resolved for `of` over the frozen `snapshot`, its walks priced over
/// `world`'s ground as the seat knows it.
fn resolve_frozen(
    snapshot: &Snapshot,
    (world, sight): (&World, &dyn pharmakos_sim::sight::Seer),
    of: SeatId,
    spec: BeaconSpec,
) -> Option<BeaconId> {
    let graph = world.graph(of).expect("the seat's graph");
    let mut scratch = world.new_scratch().expect("a scratch");
    resolve_beacon_in(
        snapshot,
        world.rules(),
        sight,
        of,
        spec,
        None,
        (&graph, &mut scratch),
    )
    .expect("a scratch of the graph's size")
}

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn world() -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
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
        .map(BeaconId::new)
        .expect("a core")
}

fn beacon_at(world: &World, beacon: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(beacon).expect("a live beacon");
    world.beacons().positions()[row.index()]
}

fn column(point: [Fx; 3]) -> [i32; 2] {
    [point[0].floor_voxels(), point[1].floor_voxels()]
}

fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    let [x, y] = column(from);
    world.standing_point([x + dx, y + dy, 0])
}

/// The midpoint of the two cores: far from both, where neither core's
/// autocannon reaches.
fn field(world: &World) -> [Fx; 3] {
    let [ax, ay] = column(beacon_at(world, core(world, seat(0))));
    let [bx, by] = column(beacon_at(world, core(world, seat(1))));
    world.standing_point([i32::midpoint(ax, bx), i32::midpoint(ay, by), 0])
}

fn sphere() -> i32 {
    i32::from(rules().sphere_radius_voxels())
}

fn beacon(world: &mut World, of: SeatId, at: [Fx; 3], mandate: MandateKind, roe: u8) -> BeaconId {
    let id = world
        .place_beacon_directly(of, at, mandate, PRIORITY_NORMAL)
        .expect("a beacon");
    world.set_common(
        id,
        Common {
            roe,
            retreat_hp_pct: 0,
        },
    );
    id
}

fn defend(world: &mut World, of: SeatId, at: [Fx; 3], settings: DefendSettings) -> BeaconId {
    let id = beacon(world, of, at, MandateKind::Defend, 0);
    assert!(world.set_defend(id, settings, &[]), "a Defend row");
    id
}

fn unit(world: &mut World, of: SeatId, home: BeaconId, kind: UnitKind, at: [Fx; 3]) -> UnitId {
    world.field_unit(of, home, kind, at).expect("a unit")
}

fn unit_row(world: &World, id: UnitId) -> u32 {
    world.units().row_of(id).expect("a live unit").raw()
}

fn unit_at(world: &World, id: UnitId) -> [Fx; 3] {
    world.units().positions()[world.units().row_of(id).expect("a live unit").index()]
}

fn distance2(a: [Fx; 3], b: [Fx; 3]) -> i64 {
    Sq::between(a, b).raw()
}

fn within(a: [Fx; 3], b: [Fx; 3], voxels: i16) -> bool {
    Sq::between(a, b) <= Sq::of_radius(Fx::from_voxels(voxels))
}

fn pushing(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    runner
}

fn play(runner: &mut Runner, ticks: u32) {
    for _ in 0..ticks {
        runner
            .step()
            .expect("the tick runs")
            .expect("still in the Push");
        runner.clear_events();
    }
}

fn quarry(world: &World, beacon: BeaconId) -> u32 {
    world.defend().row_of(beacon).expect("a Defend row").quarry
}

fn hit(world: &mut World, target: DamageTarget, amount: i64, by: SeatId) {
    world
        .request_damage(DamageOrder {
            target,
            amount: Damage::new(amount).expect("a positive amount"),
            by,
            source: None,
        })
        .expect("the order is filed");
}

/// Every Defend setting written, for a beacon that holds the whole sphere.
fn holding(pursue: Pursue, escort: bool) -> DefendSettings {
    DefendSettings {
        engagement_pct: 100,
        pursue,
        pickets: 0,
        escort,
        looks: false,
    }
}

#[test]
fn a_defend_beacons_unset_roe_is_free_fire() {
    assert_eq!(Roe::of_setting(0, MandateKind::Defend), Some(Roe::Free));
    assert_eq!(Roe::of_setting(0, MandateKind::Build), Some(Roe::Return));
    assert_eq!(
        Roe::of_setting(RETURN_FIRE, MandateKind::Defend),
        Some(Roe::Return)
    );

    // An explicit RETURN_FIRE starts no fight: an enemy raider in the sphere
    // is no quarry until it hits one of the seat's own, and an unset roe
    // takes it at once (item 148 (2)).
    let mut fixture = world();
    let here = field(&fixture);
    let quiet = defend(&mut fixture, seat(0), here, holding(Pursue::Never, false));
    let spot_1 = ground(&fixture, here, 60, 0);
    let enemy_home = beacon(&mut fixture, seat(1), spot_1, MandateKind::Build, HOLD_FIRE);
    let spot_2 = ground(&fixture, here, 4, 0);
    let raider = unit(&mut fixture, seat(1), enemy_home, UnitKind::Raider, spot_2);
    let mut free = fixture.clone();
    fixture.set_common(
        quiet,
        Common {
            roe: RETURN_FIRE,
            retreat_hp_pct: 0,
        },
    );
    let mut runner = pushing(fixture);
    play(&mut runner, 1);
    assert_eq!(
        quarry(runner.world(), quiet),
        NO_QUARRY,
        "RETURN_FIRE starts no fight"
    );
    let mut runner_free = {
        free.set_common(
            quiet,
            Common {
                roe: 0,
                retreat_hp_pct: 0,
            },
        );
        pushing(free)
    };
    play(&mut runner_free, 1);
    assert_eq!(
        quarry(runner_free.world(), quiet),
        AssetId::of_unit(raider).unwrap().raw(),
        "an unset roe on a Defend beacon is FREE_FIRE"
    );
    // The raider hits the beacon: now RETURN_FIRE answers it.
    hit(runner.world_mut(), DamageTarget::Beacon(quiet), 1, seat(1));
    play(&mut runner, 2);
    // The order above names no source, so the beacon remembers no attacker:
    // still no quarry. With the raider as the source it answers.
    assert_eq!(quarry(runner.world(), quiet), NO_QUARRY);
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(quiet),
            amount: Damage::new(1).unwrap(),
            by: seat(1),
            source: Some(AssetId::of_unit(raider).unwrap()),
        })
        .unwrap();
    play(&mut runner, 2);
    assert_eq!(
        quarry(runner.world(), quiet),
        AssetId::of_unit(raider).unwrap().raw(),
        "RETURN_FIRE answers the asset that hit its seat"
    );
}

#[test]
fn the_most_threatened_beacon_holds_the_most_threat() {
    let mut world = world();
    let here = field(&world);
    let r = sphere();
    let quiet = beacon(&mut world, seat(0), here, MandateKind::Build, 0);
    let east = ground(&world, here, 3 * r, 0);
    let threatened = beacon(&mut world, seat(0), east, MandateKind::Build, 0);
    let spot_3 = ground(&world, here, 6 * r, 0);
    let enemy_home = beacon(&mut world, seat(1), spot_3, MandateKind::Build, HOLD_FIRE);
    // The two cabled to the core, so the commander there sees what they see
    // (M7's `sense1b`: a playbook's ranking reads the commander's eyes); the
    // cables land on the next tick, and the groups form at its end.
    let home = core(&world, seat(0));
    assert!(world.lay_cable_directly(seat(0), home, quiet), "a cable");
    assert!(
        world.lay_cable_directly(seat(0), quiet, threatened),
        "a cable"
    );
    let mut runner = pushing(world);
    play(&mut runner, 2);
    let mut world = runner.into_world();
    let spec = BeaconSpec::MostThreatened(Filter::default());
    // No threat anywhere: every sum is zero, and the tie goes to the lowest id.
    let lowest = resolve_beacon_now(&world, seat(0), spec);
    assert_eq!(lowest, Some(core(&world, seat(0))));
    let spot_4 = ground(&world, east, 2, 0);
    unit(&mut world, seat(1), enemy_home, UnitKind::Raider, spot_4);
    assert_eq!(resolve_beacon_now(&world, seat(0), spec), Some(threatened));
    // Two raiders by the quiet beacon outweigh one by the other.
    let spot_5 = ground(&world, here, 2, 0);
    unit(&mut world, seat(1), enemy_home, UnitKind::Raider, spot_5);
    let spot_6 = ground(&world, here, -2, 0);
    unit(&mut world, seat(1), enemy_home, UnitKind::Raider, spot_6);
    assert_eq!(resolve_beacon_now(&world, seat(0), spec), Some(quiet));
    // The frozen snapshot answers as the live world does.
    let snapshot = Snapshot::capture(&world).expect("a world between ticks");
    assert_eq!(
        resolve_frozen(&snapshot, (&world, &world), seat(0), spec),
        Some(quiet)
    );
    // And `safest` ranks the threatened beacons behind every quiet one.
    let safest = resolve_beacon_now(&world, seat(0), BeaconSpec::Safest);
    assert_ne!(safest, Some(quiet));
    assert_ne!(safest, Some(threatened));
    assert_eq!(
        resolve_frozen(
            &snapshot,
            (&world, &world.sight()),
            seat(0),
            BeaconSpec::Safest
        ),
        safest
    );
}

#[test]
fn under_attack_reads_its_window() {
    let mut fixture = world();
    let here = field(&fixture);
    let target = beacon(&mut fixture, seat(0), here, MandateKind::Build, HOLD_FIRE);
    assert!(!beacon_under_attack(&fixture, target, 5_000), "never hit");
    let spot = ground(&fixture, here, 60, 0);
    let enemy_home = beacon(&mut fixture, seat(1), spot, MandateKind::Build, HOLD_FIRE);
    let raider = unit(&mut fixture, seat(1), enemy_home, UnitKind::Raider, spot);
    let mut runner = pushing(fixture);
    // A sourceless order is no attack: the combat memory records the last
    // enemy that hit, which is what the predicate reads.
    hit(runner.world_mut(), DamageTarget::Beacon(target), 1, seat(1));
    play(&mut runner, 1);
    assert!(!beacon_under_attack(runner.world(), target, 5_000));
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(target),
            amount: Damage::new(1).unwrap(),
            by: seat(1),
            source: Some(AssetId::of_unit(raider).unwrap()),
        })
        .unwrap();
    play(&mut runner, 1);
    assert!(beacon_under_attack(runner.world(), target, 5_000));
    assert!(
        beacon_under_attack(runner.world(), target, 0),
        "hit this tick"
    );
    // 2 s of game time later: inside a 5 s window, outside a 1 s one.
    play(&mut runner, 40);
    assert!(beacon_under_attack(runner.world(), target, 5_000));
    assert!(!beacon_under_attack(runner.world(), target, 1_000));
}

#[test]
fn guards_escort_the_commander_inside_the_sphere_only() {
    let mut fixture = world();
    let here = field(&fixture);
    let post = defend(&mut fixture, seat(0), here, holding(Pursue::Never, true));
    let guard = unit(&mut fixture, seat(0), post, UnitKind::Raider, here);
    let commander = fixture.commander_of(seat(0)).expect("a commander");
    let inside = ground(&fixture, here, sphere() >> 1, 0);
    let outside = ground(&fixture, here, sphere() * 3, 0);
    let row = unit_row(&fixture, commander);
    // The commander stands inside the sphere: the guard escorts it.
    assert!(fixture.place_unit_directly(commander, inside));
    let mut runner = pushing(fixture);
    runner.world_mut().send_unit_directly(row, inside);
    play(&mut runner, 400);
    let world = runner.world();
    assert!(
        within(unit_at(world, guard), unit_at(world, commander), 3),
        "the guard escorts the commander inside the sphere"
    );
    // Out of the sphere: the guard goes home and holds it.
    assert!(runner.world_mut().place_unit_directly(commander, outside));
    play(&mut runner, 900);
    let world = runner.world();
    assert!(
        within(unit_at(world, commander), outside, 3),
        "the commander left"
    );
    assert!(
        within(unit_at(world, guard), here, 3),
        "the guard does not leave its sphere to escort"
    );
}

#[test]
fn a_damaged_guard_walks_to_a_repair_drone() {
    let mut fixture = world();
    let here = field(&fixture);
    let post = defend(&mut fixture, seat(0), here, holding(Pursue::Never, false));
    let guard = unit(&mut fixture, seat(0), post, UnitKind::Raider, here);
    let mend_at = ground(&fixture, here, sphere() * 3, 0);
    let mender_home = beacon(&mut fixture, seat(0), mend_at, MandateKind::Build, 0);
    // Its Stake knows of the drone.
    assert!(fixture.lay_cable_directly(seat(0), post, mender_home));
    let drone = unit(
        &mut fixture,
        seat(0),
        mender_home,
        UnitKind::RepairDrone,
        mend_at,
    );
    let mut runner = pushing(fixture);
    hit(runner.world_mut(), DamageTarget::Unit(guard), 5, seat(1));
    let mut closest = i64::MAX;
    for _ in 0..1_200 {
        play(&mut runner, 1);
        let world = runner.world();
        closest = closest.min(distance2(unit_at(world, guard), unit_at(world, drone)));
    }
    assert!(
        closest <= Sq::of_radius(Fx::from_voxels(4)).raw(),
        "the damaged guard walked to the repair drone"
    );
}

#[test]
fn pursue_never_stops_at_the_engagement_radius() {
    // An unarmed enemy drone starts inside a half-sphere engagement radius
    // and walks home to a beacon inside the sphere and beyond that radius
    // (a Build beacon holds no seam, so its mining drone idles at home).
    let run = |pursue: Pursue| -> (u32, u32, UnitId) {
        let mut fixture = world();
        let here = field(&fixture);
        let post = defend(
            &mut fixture,
            seat(0),
            here,
            DefendSettings {
                engagement_pct: 50,
                pursue,
                pickets: 0,
                escort: false,
                looks: false,
            },
        );
        let away = ground(&fixture, here, (sphere() * 3) >> 2, 0);
        let enemy_home = beacon(&mut fixture, seat(1), away, MandateKind::Build, HOLD_FIRE);
        let spot_7 = ground(&fixture, here, 2, 0);
        let scout = unit(
            &mut fixture,
            seat(1),
            enemy_home,
            UnitKind::MiningDrone,
            spot_7,
        );
        let mut runner = pushing(fixture);
        play(&mut runner, 1);
        let first = quarry(runner.world(), post);
        play(&mut runner, 600);
        assert!(
            within(unit_at(runner.world(), scout), away, 3),
            "the drone went home"
        );
        (first, quarry(runner.world(), post), scout)
    };
    let (first, last, scout) = run(Pursue::Never);
    let scout = AssetId::of_unit(scout).unwrap().raw();
    assert_eq!(
        first, scout,
        "a threat inside the engagement radius is the quarry"
    );
    assert_eq!(last, NO_QUARRY, "NEVER lets it go at the engagement radius");
    let (first, last, scout) = run(Pursue::SphereEdge);
    let scout = AssetId::of_unit(scout).unwrap().raw();
    assert_eq!(first, scout);
    assert_eq!(last, scout, "SPHERE_EDGE follows it inside the sphere");
}

#[test]
fn a_picket_sees_past_the_sphere() {
    let mut fixture = world();
    let here = field(&fixture);
    let post = defend(
        &mut fixture,
        seat(0),
        here,
        DefendSettings {
            engagement_pct: 100,
            pursue: Pursue::Never,
            pickets: 1,
            escort: false,
            looks: false,
        },
    );
    let ring = sphere() + i32::from(rules().picket_radius_voxels());
    // An enemy scout parked at its own beacon just past the ring's first point,
    // beyond the Defend beacon's sphere.
    let lurker_at = ground(&fixture, here, ring + 2, 0);
    let lurker_home = beacon(
        &mut fixture,
        seat(1),
        lurker_at,
        MandateKind::Build,
        HOLD_FIRE,
    );
    unit(
        &mut fixture,
        seat(1),
        lurker_home,
        UnitKind::Scout,
        lurker_at,
    );
    let voxel = [
        lurker_at[0].floor_voxels(),
        lurker_at[1].floor_voxels(),
        lurker_at[2].floor_voxels(),
    ];
    assert!(
        !fixture
            .sight()
            .sees_at(seat(0), voxel, pharmakos_sim::sight::rows::Height::PLACE),
        "the sphere does not reach it"
    );
    unit(&mut fixture, seat(0), post, UnitKind::Scout, here);
    let mut runner = pushing(fixture);
    let mut seen = false;
    for _ in 0..800 {
        play(&mut runner, 1);
        seen |= runner.world().sight().sees_at(
            seat(0),
            voxel,
            pharmakos_sim::sight::rows::Height::PLACE,
        );
    }
    assert!(seen, "the picket saw past the sphere");
}

#[test]
fn a_wounded_commander_is_walked_to_a_repair_drone() {
    let mut world = world();
    let here = field(&world);
    let mended = beacon(&mut world, seat(0), here, MandateKind::Build, 0);
    unit(&mut world, seat(0), mended, UnitKind::RepairDrone, here);
    // No money, so the core fabricates no repair drone of its own for the
    // wounded commander standing in its sphere.
    world.set_treasury(seat(0), pharmakos_sim::math::quantity::Money::ZERO);
    // Unhurt, `safest` ranks by hit points and threat only: a tie at full
    // health goes to the lowest id, the core.
    assert_eq!(
        resolve_beacon_now(&world, seat(0), BeaconSpec::Safest),
        Some(core(&world, seat(0)))
    );
    // A sealed playbook that holds where it is, so only the reflex moves the
    // commander.
    let plan = Plan::compile(&hold_playbook(), world.rules()).expect("the playbook compiles");
    assert!(world.seal_playbook(seat(0), plan));
    let commander = world.commander_of(seat(0)).unwrap();
    let full = world.rules().unit_hp(UnitKind::Commander).raw();
    let mut runner = pushing(world);
    play(&mut runner, 1);
    // Down to a tenth of its hit points: the reflex fires (spec section 10,
    // HP at most 20 %) and walks the commander to the safest own beacon,
    // which, wounded, is the one whose sphere holds a repair drone first
    // (decision 6).
    hit(
        runner.world_mut(),
        DamageTarget::Unit(commander),
        i64::from(full - full.checked_div(10).unwrap()),
        seat(1),
    );
    play(&mut runner, 1);
    assert_eq!(
        resolve_beacon_now(runner.world(), seat(0), BeaconSpec::Safest),
        Some(mended)
    );
    let snapshot = Snapshot::capture(runner.world()).expect("a world between ticks");
    assert_eq!(
        resolve_frozen(
            &snapshot,
            (runner.world(), runner.world()),
            seat(0),
            BeaconSpec::Safest
        ),
        Some(mended)
    );
    // The reflex sends the commander to the mended beacon, and it walks
    // there: its destination is that beacon and it closes on it.
    let start = distance2(unit_at(runner.world(), commander), here);
    play(&mut runner, 600);
    let world = runner.world();
    let row = world.units().row_of(commander).unwrap().index();
    assert!(
        within(world.units().destinations()[row], here, 1),
        "the reflex walks the wounded commander to the repair drone's beacon"
    );
    assert!(
        distance2(unit_at(world, commander), here) < start,
        "and it is on its way"
    );
}

/// A playbook whose route holds for a minute and whose fallback holds at the
/// safest beacon.
fn hold_playbook() -> pharmakos_proto::gp::v1::Playbook {
    pharmakos_proto::json::decode(concat!(
        r#"{"schema_version":{"major":1},"#,
        r#""meta":{"title":"hold","author_kind":"HUMAN"},"#,
        r#""declarative":{"route":[{"label":"h","hold":{"ms":60000}}]},"#,
        r#""#,
        r#""fallback":{"hold":{"at":{"safest":{}}}},"#,
        r#""kind":"PLAYBOOK"}"#
    ))
    .expect("the playbook decodes")
}

#[test]
fn a_threat_in_the_sphere_fields_a_guard_and_pickets_fill_their_count() {
    let mut world = world();
    let here = field(&world);
    let post = defend(
        &mut world,
        seat(0),
        here,
        DefendSettings {
            engagement_pct: 100,
            pursue: Pursue::Never,
            pickets: 2,
            escort: false,
            looks: false,
        },
    );
    let defend = pharmakos_sim::mandate_for(MandateKind::Defend).expect("Defend runs");
    // Quiet: the pickets, counted as Survey's scouts, in the units band.
    let request = defend.request(&world, post).expect("a picket is wanted");
    assert_eq!(request.urgency, pharmakos_sim::Urgency::Units);
    assert_eq!(
        request.buys,
        pharmakos_sim::Purchase::Unit {
            kind: UnitKind::Scout,
            tagged: false
        }
    );
    unit(&mut world, seat(0), post, UnitKind::Scout, here);
    unit(&mut world, seat(0), post, UnitKind::Scout, here);
    assert_eq!(
        defend.request(&world, post),
        None,
        "the picket's count is filled"
    );
    // An armed enemy raider seen in the sphere is work in hand: a guard, in the
    // band the ladder puts first.
    let spot = ground(&world, here, 70, 0);
    let enemy_home = beacon(&mut world, seat(1), spot, MandateKind::Build, HOLD_FIRE);
    let spot = ground(&world, here, 5, 0);
    unit(&mut world, seat(1), enemy_home, UnitKind::Raider, spot);
    let request = defend.request(&world, post).expect("a guard is wanted");
    assert_eq!(request.urgency, pharmakos_sim::Urgency::DefendUnderAttack);
    assert_eq!(
        request.buys,
        pharmakos_sim::Purchase::Unit {
            kind: UnitKind::Raider,
            tagged: false
        }
    );
    // One guard for one threat: no more.
    unit(&mut world, seat(0), post, UnitKind::Raider, here);
    assert_eq!(defend.request(&world, post), None);
}

#[test]
fn an_armed_threat_outranks_an_unarmed_one_by_the_commander() {
    let mut fixture = world();
    let here = field(&fixture);
    let post = defend(&mut fixture, seat(0), here, holding(Pursue::Never, true));
    let commander = fixture.commander_of(seat(0)).unwrap();
    let by = ground(&fixture, here, 6, 0);
    assert!(fixture.place_unit_directly(commander, by));
    let spot = ground(&fixture, here, 70, 0);
    let enemy_home = beacon(&mut fixture, seat(1), spot, MandateKind::Build, HOLD_FIRE);
    let near_commander = ground(&fixture, here, 7, 0);
    unit(
        &mut fixture,
        seat(1),
        enemy_home,
        UnitKind::Scout,
        near_commander,
    );
    let far_side = ground(&fixture, here, -8, 0);
    let raider = unit(
        &mut fixture,
        seat(1),
        enemy_home,
        UnitKind::Raider,
        far_side,
    );
    let mut runner = pushing(fixture);
    play(&mut runner, 1);
    assert_eq!(
        quarry(runner.world(), post),
        AssetId::of_unit(raider).unwrap().raw(),
        "the guards go after the raider, not the scout by the commander"
    );
}

#[test]
fn the_frozen_snapshot_ranks_as_the_live_world_does() {
    let mut world = world();
    let here = field(&world);
    let r = sphere();
    beacon(&mut world, seat(0), here, MandateKind::Build, 0);
    let east = ground(&world, here, 3 * r, 0);
    let b = beacon(&mut world, seat(0), east, MandateKind::Defend, 0);
    let spot = ground(&world, here, 6 * r, 0);
    let enemy_home = beacon(&mut world, seat(1), spot, MandateKind::Build, HOLD_FIRE);
    // An armed raider and a dead one by the first; a finished autocannon and
    // a repair drone by the second.
    let spot = ground(&world, here, 3, 0);
    unit(&mut world, seat(1), enemy_home, UnitKind::Raider, spot);
    let spot = ground(&world, here, -3, 0);
    let dead = unit(&mut world, seat(1), enemy_home, UnitKind::Raider, spot);
    let spot = ground(&world, east, 4, 4);
    world
        .raise_structure(
            seat(1),
            enemy_home,
            pharmakos_sim::tables::StructureKind::Autocannon,
            spot,
        )
        .expect("a turret");
    let spot = ground(&world, east, 2, 0);
    unit(&mut world, seat(0), b, UnitKind::RepairDrone, spot);
    let commander = world.commander_of(seat(0)).unwrap();
    let mut runner = pushing(world);
    hit(
        runner.world_mut(),
        DamageTarget::Unit(dead),
        1_000_000,
        seat(0),
    );
    hit(
        runner.world_mut(),
        DamageTarget::Unit(commander),
        50,
        seat(1),
    );
    play(&mut runner, 1);
    let world = runner.world();
    let snapshot = Snapshot::capture(world).expect("a world between ticks");
    for spec in [
        BeaconSpec::Safest,
        BeaconSpec::MostThreatened(Filter::default()),
        BeaconSpec::MostThreatened(Filter {
            mandate: Some(MandateKind::Defend),
        }),
    ] {
        assert_eq!(
            resolve_beacon_now(world, seat(0), spec),
            resolve_frozen(&snapshot, (world, world), seat(0), spec),
            "{spec:?}"
        );
    }
}

/// A threat ranking counts the threat a beacon's sphere holds, its edge with it:
/// an enemy exactly the radius away counts and one a raw step further does not,
/// though the seat sees both, and each beacon is weighed by its own sphere. The
/// frozen snapshot agrees.
#[test]
fn a_ranking_counts_a_threat_on_the_spheres_edge_and_none_past_it() {
    for (past, counted) in [(0, true), (1, false)] {
        let mut world = world();
        // The core, whose picture is its commander's, and an outpost far off.
        let core = core(&world, seat(0));
        let here = beacon_at(&world, core);
        let field = field(&world);
        let outpost = beacon(&mut world, seat(0), field, MandateKind::Build, 0);
        let away = ground(&world, field, 3 * sphere(), 0);
        let enemy_home = beacon(&mut world, seat(1), away, MandateKind::Build, HOLD_FIRE);
        let [x, y, z] = here;
        let radius = world.sphere_radius_of(core);
        let at = [Fx::from_raw(x.raw() + radius.raw() + past), y, z];
        // The scout that sees the place, one of the core's eyes once a tick has
        // ended.
        let beside = ground(&world, here, radius.floor_voxels() - 2, 1);
        unit(&mut world, seat(0), core, UnitKind::Scout, beside);
        let mut runner = pushing(world);
        play(&mut runner, 2);
        let mut world = runner.into_world();
        unit(&mut world, seat(1), enemy_home, UnitKind::Raider, at);
        let raider = pharmakos_sim::sight::Target::unit(world.rules(), UnitKind::Raider, at);
        assert!(world.seen_by(seat(0), raider), "{past} past: in sight");
        let snapshot = Snapshot::capture(&world).expect("a world between ticks");
        // Of two whole beacons with no threat, the core is the lower id.
        let want = if counted { outpost } else { core };
        let live = resolve_beacon_now(&world, seat(0), BeaconSpec::Safest);
        assert_eq!(live, Some(want), "{past} past the edge");
        let spec = BeaconSpec::Safest;
        assert_eq!(
            resolve_frozen(&snapshot, (&world, &world), seat(0), spec),
            live,
            "{past} past: the frozen snapshot's"
        );
    }
}

#[test]
fn a_guard_in_pursuit_survives_save_and_restore() {
    let mut fixture = world();
    let here = field(&fixture);
    let post = defend(
        &mut fixture,
        seat(0),
        here,
        DefendSettings {
            engagement_pct: 100,
            pursue: Pursue::WhileInReach,
            pickets: 1,
            escort: false,
            looks: false,
        },
    );
    unit(&mut fixture, seat(0), post, UnitKind::Raider, here);
    unit(&mut fixture, seat(0), post, UnitKind::Scout, here);
    let away = ground(&fixture, here, sphere() * 2, 0);
    let enemy_home = beacon(&mut fixture, seat(1), away, MandateKind::Build, HOLD_FIRE);
    let spot = ground(&fixture, here, 4, 0);
    unit(
        &mut fixture,
        seat(1),
        enemy_home,
        UnitKind::MiningDrone,
        spot,
    );
    let mut runner = pushing(fixture);
    play(&mut runner, 200);
    let row = *runner.world().defend().row_of(post).unwrap();
    assert!(
        row.leg > 0 || row.quarry != NO_QUARRY,
        "state worth saving: {row:?}"
    );
    let bytes = Snapshot::capture(runner.world())
        .expect("a world between ticks")
        .to_bytes()
        .unwrap();
    let mut copy = Runner::new(world()).unwrap_or_else(|error| panic!("{error}"));
    Snapshot::from_bytes(&bytes)
        .unwrap()
        .restore_into(copy.world_mut())
        .unwrap();
    assert_eq!(copy.world().state_hash(), runner.world().state_hash());
    assert_eq!(copy.world().defend(), runner.world().defend());
    for _ in 0..200 {
        let a = runner.step().unwrap().expect("in the Push");
        let b = copy.step().unwrap().expect("in the Push");
        assert_eq!(a, b, "the restored run's chain is the unbroken one's");
        runner.clear_events();
        copy.clear_events();
    }
}

#[test]
fn a_protected_beacon_that_changes_its_writ_stays_protected() {
    let mut world = world();
    let here = field(&world);
    let post = defend(&mut world, seat(0), here, holding(Pursue::Never, false));
    let spot = ground(&world, here, 6, 0);
    let ward = beacon(&mut world, seat(0), spot, MandateKind::Build, 0);
    assert!(world.set_defend(post, holding(Pursue::Never, false), &[ward]));
    let row = world.beacons().row_of(ward).unwrap().index();
    world.switch_mandate_directly(row, MandateKind::Mine);
    assert_eq!(world.defend().protected(), &[(post, ward)]);
}

#[test]
fn an_empty_new_table_hashes_nothing() {
    let mut world = world();
    let before = world.state_hash();
    let here = field(&world);
    let post = world
        .place_beacon_directly(seat(0), here, MandateKind::Build, PRIORITY_NORMAL)
        .unwrap();
    let placed = world.state_hash();
    assert_ne!(placed, before);
    // A Defend beacon holds a row, which hashes; the same beacon switched back
    // holds none, and the world hashes as the Build beacon's did.
    let mut defended = world.clone();
    let row = defended.beacons().row_of(post).unwrap().index();
    defended.switch_mandate_directly(row, MandateKind::Defend);
    assert!(defended.defend().row_of(post).is_some());
    assert_ne!(defended.state_hash(), placed);
    defended.switch_mandate_directly(row, MandateKind::Build);
    assert!(defended.defend().rows().is_empty());
    assert_eq!(
        defended.state_hash(),
        placed,
        "an empty Defend table hashes nothing"
    );
    // And the explored table: one mark hashes, none hashes nothing.
    let mut explored = world.clone();
    assert!(explored.mark_explored_directly(seat(1), 7));
    assert_ne!(explored.state_hash(), placed);
    assert_eq!(world.state_hash(), placed);
}

#[test]
fn the_explored_table_survives_save_and_restore() {
    let mut world = world();
    let here = field(&world);
    assert!(world.mark_explored_directly(seat(1), 9));
    assert!(world.mark_explored_directly(seat(0), 40));
    assert!(
        !world.mark_explored_directly(seat(0), 40),
        "a mark is made once"
    );
    let post = defend(
        &mut world,
        seat(0),
        here,
        holding(Pursue::WhileInReach, true),
    );
    let spot_8 = ground(&world, here, 5, 0);
    let other = beacon(&mut world, seat(0), spot_8, MandateKind::Build, 0);
    assert!(world.set_defend(post, holding(Pursue::WhileInReach, true), &[other]));
    let hash = world.state_hash();
    let bytes = Snapshot::capture(&world)
        .expect("a world between ticks")
        .to_bytes()
        .unwrap();
    let mut restored = self::world();
    Snapshot::from_bytes(&bytes)
        .unwrap()
        .restore_into(&mut restored)
        .unwrap();
    assert_eq!(restored.state_hash(), hash);
    assert_eq!(restored.explored().rows(), &[(0, 40), (1, 9)]);
    assert_eq!(restored.defend(), world.defend());
}

/// Under `WHILE_IN_REACH` the guards follow their quarry by their own eyes
/// (M7's `sense1a`; `sensing.md`, section 4, "once out, the party's eyes"):
/// a quarry seen only by another of the seat's sensors, past the engagement
/// radius, is let go.
#[test]
fn a_quarry_no_guard_sees_is_let_go_while_in_reach() {
    let mut fixture = world();
    let here = field(&fixture);
    let post = defend(
        &mut fixture,
        seat(0),
        here,
        DefendSettings {
            engagement_pct: 50,
            pursue: Pursue::WhileInReach,
            pickets: 0,
            escort: false,
            looks: false,
        },
    );
    let guard = unit(&mut fixture, seat(0), post, UnitKind::Raider, here);
    let away = ground(&fixture, here, sphere() * 2, 0);
    let enemy_home = beacon(&mut fixture, seat(1), away, MandateKind::Build, HOLD_FIRE);
    let start = ground(&fixture, here, 4, 0);
    let drone = unit(
        &mut fixture,
        seat(1),
        enemy_home,
        UnitKind::MiningDrone,
        start,
    );
    let mut runner = pushing(fixture);
    play(&mut runner, 20);
    let chosen = AssetId::of_unit(drone).expect("an asset").raw();
    assert_eq!(
        quarry(runner.world(), post),
        chosen,
        "the drone is the quarry"
    );
    // Far past the sphere, where only another sensor of the seat sees it.
    let far = ground(runner.world(), here, sphere() + 20, 0);
    let watch_at = ground(runner.world(), far, 0, 4);
    let scout_at = ground(runner.world(), far, 2, 0);
    let watch = beacon(
        runner.world_mut(),
        seat(0),
        watch_at,
        MandateKind::Build,
        HOLD_FIRE,
    );
    unit(
        runner.world_mut(),
        seat(0),
        watch,
        UnitKind::Scout,
        scout_at,
    );
    assert!(runner.world_mut().place_unit_directly(drone, far));
    let world = runner.world();
    let row = world.units().row_of(drone).expect("the drone").index();
    let seen = world.unit_target(row).expect("a target");
    assert!(world.seen_by(seat(0), seen), "the seat sees it");
    let eyes = world
        .sensor_of(AssetId::of_unit(guard).expect("an asset"))
        .expect("the guard's eyes");
    assert!(!world.sensor_sees(&eyes, seen), "the guard does not");
    play(&mut runner, 2);
    assert_eq!(
        quarry(runner.world(), post),
        NO_QUARRY,
        "no guard sees it, so the guards let it go"
    );
}

/// A quarry past the sphere is chosen only where a guard or picket sees it
/// (M7's `sense1a`; decisions-log item 354 (4)): seat 0's commander, escorted
/// inside the sphere near its edge, sees a drone just past it, in the
/// commander's tier but out of the guard's sight, and the guards choose
/// nothing; with the guard put where it sees the drone, they choose it.
#[test]
fn a_quarry_past_the_sphere_is_chosen_only_where_a_guard_sees_it() {
    let mut fixture = world();
    let here = field(&fixture);
    let post = defend(
        &mut fixture,
        seat(0),
        here,
        holding(Pursue::WhileInReach, true),
    );
    let guard = unit(&mut fixture, seat(0), post, UnitKind::Raider, here);
    let commander = fixture.commander_of(seat(0)).expect("a commander");
    let escorted = ground(&fixture, here, sphere() - 2, 0);
    assert!(fixture.place_unit_directly(commander, escorted));
    let away = ground(&fixture, here, -3 * sphere(), 0);
    let enemy_home = beacon(&mut fixture, seat(1), away, MandateKind::Build, HOLD_FIRE);
    let drone_at = ground(&fixture, here, sphere() + 3, 0);
    let drone = unit(
        &mut fixture,
        seat(1),
        enemy_home,
        UnitKind::MiningDrone,
        drone_at,
    );
    let row = fixture.units().row_of(drone).expect("the drone").index();
    let seen = fixture.unit_target(row).expect("a target");
    assert!(fixture.seen_by(seat(0), seen), "the commander sees it");
    let eyes = fixture
        .sensor_of(AssetId::of_unit(guard).expect("an asset"))
        .expect("the guard's eyes");
    assert!(!fixture.sensor_sees(&eyes, seen), "the guard does not");
    let mut runner = pushing(fixture);
    let hold = |runner: &mut Runner, guard_at: [Fx; 3]| {
        let world = runner.world_mut();
        assert!(world.place_unit_directly(guard, guard_at));
        assert!(world.place_unit_directly(commander, escorted));
        assert!(world.place_unit_directly(drone, drone_at));
        play(runner, 1);
    };
    for _ in 0..30 {
        hold(&mut runner, here);
        assert_eq!(
            quarry(runner.world(), post),
            NO_QUARRY,
            "no guard sees it, so the guards choose nothing"
        );
    }
    let near = ground(runner.world(), drone_at, -6, 0);
    for _ in 0..30 {
        hold(&mut runner, near);
    }
    assert_eq!(
        quarry(runner.world(), post),
        AssetId::of_unit(drone).expect("an asset").raw(),
        "a guard sees it, so the guards choose it"
    );
}
