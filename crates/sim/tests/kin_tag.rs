// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The kin tag (M5's `study1k`; `docs/design/study.md`, sections 3.1 and 5):
//! a beacon's kin-tag setting, set on only where its seat holds the part;
//! each unit the beacon makes while it is on pays `units.kin_tag_cost_dollars`
//! for the part and carries the tag; and a machine at a Stake Vouched in force
//! reads a tagged unit of its own seat as a friend at once, putting it no
//! challenge, where an Unkeyed one reads nothing of the tag. The tags are
//! hashed state, carried by the snapshot, and a restore refuses a tag no run
//! could have put.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_proto::gp::v1::Licence;
use pharmakos_proto::json;
use pharmakos_sim::events::{Event, EventKind, Fabricated};
use pharmakos_sim::holdfast::{FirstRound, Press};
use pharmakos_sim::interpreter::{StepFailed, StepFailure};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::math::quantity::{Hp, Money};
use pharmakos_sim::rote::{Act, Card, Machine, Reading, Shot};
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::{
    DamageOrder, DamageTarget, Plan, Purchase, RulesError, RulesTable, World, WorldConfig,
};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0006;
const SEAT: SeatId = SeatId::new(0);
/// A beacon's rule of engagement that never fires, not even back.
const HOLD_FIRE: u8 = 1;
/// Enough `$` that nothing here waits for money.
const RICH: i64 = 100_000;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn rules() -> RulesTable {
    RulesTable::load(&root().join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world_with(first_round: FirstRound) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![120_000],
            round_limit: 3,
            first_round: Some(first_round),
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn world() -> World {
    world_with(FirstRound::WarmStart)
}

fn core(world: &World, of: SeatId) -> BeaconId {
    let row = world
        .beacons()
        .row_of_ordinal(of, 0)
        .unwrap_or_else(|| panic!("seat {} has a core", of.raw()));
    BeaconId::new(u32::try_from(row).expect("a beacon row"))
}

fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    world.standing_point([from[0].floor_voxels() + dx, from[1].floor_voxels() + dy, 0])
}

fn beacon_at(world: &World, beacon: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(beacon).expect("a beacon");
    world.beacons().positions()[row.index()]
}

fn hold(world: &mut World, beacon: BeaconId) {
    world.set_common(
        beacon,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 0,
        },
    );
}

fn kin_tag_of(world: &World, beacon: BeaconId) -> bool {
    let row = world.beacons().row_of(beacon).expect("a beacon");
    world.beacons().kin_tags()[row.index()]
}

fn tagged(world: &World, unit: UnitId) -> bool {
    let row = world.units().row_of(unit).expect("a live unit");
    world.units().kin_tags()[row.index()]
}

fn hp(world: &World, unit: UnitId) -> Hp {
    let row = world.units().row_of(unit).expect("a live unit");
    world.units().hit_points()[row.index()]
}

// --- The setting and the part. ----------------------------------------------

#[test]
fn setting_the_tag_on_needs_the_part_and_off_needs_nothing() {
    let mut world = world();
    let home = core(&world, SEAT);
    assert_eq!(
        world.set_kin_tag_directly(SEAT, home, true),
        Err(StepFailure::NotLicensed)
    );
    assert!(!kin_tag_of(&world, home), "a refused row writes nothing");
    assert_eq!(world.set_kin_tag_directly(SEAT, home, false), Ok(()));
    assert!(world.award_licence_directly(SEAT, Licence::KinTag, 1));
    assert_eq!(world.set_kin_tag_directly(SEAT, home, true), Ok(()));
    assert!(kin_tag_of(&world, home));
    assert_eq!(world.set_kin_tag_directly(SEAT, home, false), Ok(()));
    assert!(!kin_tag_of(&world, home));
}

#[test]
fn a_zero_price_for_the_part_is_refused_at_load() {
    let mut message = rules().message().clone();
    message
        .units
        .as_mut()
        .expect("a units block")
        .kin_tag_cost_dollars = 0;
    let refused = RulesTable::from_message(&message);
    assert!(
        matches!(
            refused,
            Err(RulesError::OutOfRange { ref field, .. }) if field == "units.kin_tag_cost_dollars"
        ),
        "{refused:?}"
    );
}

/// A Defend post wants a picket: its request carries the part only once the
/// post's setting is on, at the unit's price plus the part's.
#[test]
fn a_tagged_request_pays_for_the_part() {
    let mut world = world();
    let home = core(&world, SEAT);
    let post = world
        .place_beacon_directly(
            SEAT,
            ground(&world, beacon_at(&world, home), 8, 0),
            MandateKind::Defend,
            PRIORITY_NORMAL,
        )
        .expect("a post");
    assert!(world.set_defend(
        post,
        pharmakos_sim::tables::DefendSettings {
            engagement_pct: 100,
            pursue: pharmakos_sim::tables::Pursue::Never,
            pickets: 2,
            escort: false,
            looks: false,
        },
        &[],
    ));
    let defend = pharmakos_sim::mandate_for(MandateKind::Defend).expect("Defend runs");
    let scout = world.rules().unit(UnitKind::Scout).cost;
    let part = world.rules().kin_tag_cost();
    assert_eq!(part, Money::new(5));

    let request = defend.request(&world, post).expect("a picket is wanted");
    assert_eq!(
        request.buys,
        Purchase::Unit {
            kind: UnitKind::Scout,
            tagged: false
        }
    );
    assert_eq!(request.cost, scout);

    assert!(world.award_licence_directly(SEAT, Licence::KinTag, 1));
    world
        .set_kin_tag_directly(SEAT, post, true)
        .expect("the seat holds the part");
    let request = defend.request(&world, post).expect("a picket is wanted");
    assert_eq!(
        request.buys,
        Purchase::Unit {
            kind: UnitKind::Scout,
            tagged: true
        }
    );
    assert_eq!(request.cost, Money::new(scout.raw() + part.raw()));
}

// --- The row, played. ------------------------------------------------------

/// A whole playbook around `route`, as canonical `gp.v1` JSON.
fn playbook(route: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"kin\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{route}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        route = route
    );
    json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
}

/// Seal `route` for seat 0 and play `ticks` ticks; seat 0's lines.
fn play(world: World, route: &str, ticks: u32) -> (Runner, Vec<Event>) {
    let plan = Plan::compile(&playbook(route), &rules()).expect("compiles");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    let mut feed = Vec::new();
    for _ in 0..ticks {
        if runner.step().unwrap().is_none() {
            break;
        }
        feed.extend(
            runner
                .events()
                .iter()
                .filter(|event| event.seat == Some(SEAT))
                .copied(),
        );
        runner.clear_events();
    }
    (runner, feed)
}

const SET_ON: &str = r#"{"label":"tag","interface":{"beacon":{"beacon_id":"b_00"},"rows":[{"set_kin_tag":{"tagging":"ON"}}]},"timeout_ms":60000,"on_fail":{"action":"SKIP"}}"#;

fn failures(feed: &[Event]) -> Vec<StepFailure> {
    feed.iter()
        .filter(|event| event.kind == EventKind::StepFailed)
        .map(|event| StepFailed::decode(event.value).expect("a failure").reason)
        .collect()
}

#[test]
fn an_unset_row_is_refused_at_compile() {
    let unset = SET_ON.replace(r#"{"tagging":"ON"}"#, "{}");
    let refused = Plan::compile(&playbook(&unset), &rules());
    assert!(
        matches!(
            refused,
            Err(pharmakos_sim::PlanError::UnsetEnum("set_kin_tag.tagging"))
        ),
        "{refused:?}"
    );
}

#[test]
fn a_row_setting_the_tag_on_fails_not_licensed_without_the_part() {
    let world = world();
    let home = core(&world, SEAT);
    let (runner, feed) = play(world, SET_ON, 1_200);
    assert_eq!(failures(&feed), vec![StepFailure::NotLicensed]);
    assert!(!kin_tag_of(runner.world(), home));
}

/// The row commits, and the core then makes its drones with the tag: each
/// paid for at its price and the part's, each line saying so.
#[test]
fn a_row_setting_the_tag_on_tags_every_unit_made_after_it() {
    let mut world = world();
    let home = core(&world, SEAT);
    assert!(world.award_licence_directly(SEAT, Licence::KinTag, 1));
    world.set_treasury(SEAT, Money::new(RICH));
    let before: Vec<u32> = (0..world.units().ids().len())
        .filter(|row| !world.units().frees()[*row])
        .map(|row| world.units().ids()[row])
        .collect();
    // The tag first, then the core switched to Defend with pickets, so every
    // picket it fields is made after the tag's row committed.
    let route = SET_ON.replace(
        r#"{"set_kin_tag":{"tagging":"ON"}}"#,
        r#"{"set_kin_tag":{"tagging":"ON"}},{"set_mandate":{"defend":{"picket_scouts":3}}}"#,
    );
    let (runner, feed) = play(world, &route, 2_400);
    let world = runner.world();
    assert!(failures(&feed).is_empty(), "{:?}", failures(&feed));
    assert!(kin_tag_of(world, home));
    for id in &before {
        if let Ok(row) = world.units().row_of(UnitId::new(*id)) {
            assert!(!world.units().kin_tags()[row.index()], "a unit made before");
        }
    }
    let committed = feed
        .iter()
        .find(|event| event.kind == EventKind::StepCompleted)
        .expect("the visit completed")
        .tick;
    let made: Vec<(bool, Fabricated)> = feed
        .iter()
        .filter(|event| event.kind == EventKind::UnitFabricated && event.tick != committed)
        .map(|event| {
            let line = Fabricated::of_value(event.value).expect("a fabrication line");
            (event.tick > committed, line)
        })
        .collect();
    assert!(
        made.iter().any(|(after, _)| *after),
        "the core made a unit after the row"
    );
    assert!(
        made.iter().all(|(after, line)| line.tagged == *after),
        "tagged exactly after the commit: {made:?}"
    );
    for event in feed
        .iter()
        .filter(|event| event.kind == EventKind::UnitFabricated)
    {
        let unit = UnitId::new(event.subject.expect("a subject").index());
        if world.units().row_of(unit).is_ok() {
            assert!(tagged(world, unit));
        }
    }
}

#[test]
fn a_fabrication_line_written_before_the_tag_decodes_untagged() {
    for kind in [UnitKind::BuildDrone, UnitKind::Scout, UnitKind::Raider] {
        let old = i64::from(kind.id());
        assert_eq!(
            Fabricated::of_value(old),
            Some(Fabricated {
                kind,
                tagged: false
            })
        );
        let new = Fabricated { kind, tagged: true }.encode();
        assert_eq!(new, old | (1 << 8));
        assert_eq!(
            Fabricated::of_value(new).map(|line| line.tagged),
            Some(true)
        );
    }
    assert_eq!(
        Fabricated::of_value(1 << 9),
        None,
        "a bit the layout does not use"
    );
}

// --- The challenge's answer. ------------------------------------------------

/// A Sentry of seat 0's six voxels east of its core, whose cards hold fire on
/// a friend that answered and fire on any motion; the core vouched by hand
/// when `vouch`. The world, the core and the Sentry's place.
fn guarded(vouch: bool) -> (World, BeaconId, [Fx; 3]) {
    let mut world = world_with(FirstRound::ColdStart);
    let home = core(&world, SEAT);
    hold(&mut world, home);
    let centre = beacon_at(&world, home);
    let here = ground(&world, centre, 6, 0);
    world
        .raise_structure(SEAT, home, StructureKind::Sentry, here)
        .expect("a Sentry");
    let cards = [
        Card {
            when: Reading::Answered,
            act: Act::HoldFire,
        },
        Card {
            when: Reading::MotionInArc,
            act: Act::Fire(Shot::RAW),
        },
    ];
    world
        .install_rote(home, Machine::Structure(StructureKind::Sentry), &cards)
        .expect("the rote installs");
    if vouch {
        assert!(world.press_directly(home, Press::Vouch));
    }
    assert!(world.award_licence_directly(SEAT, Licence::KinTag, 1));
    (world, home, here)
}

/// A raider of seat 0's (its home holding fire) that walks across the
/// Sentry's arc, tagged or not.
fn friend(world: &mut World, home: BeaconId, here: [Fx; 3], kin: bool) -> UnitId {
    let start = ground(world, here, -4, 9);
    let unit = if kin {
        world.field_kin_unit(SEAT, home, UnitKind::Raider, start)
    } else {
        world.field_unit(SEAT, home, UnitKind::Raider, start)
    }
    .expect("a raider");
    let end = ground(world, here, 4, 12);
    world.send_unit_directly(unit.raw(), end);
    unit
}

/// Play `ticks` of a Push; the lines and the world.
fn push(world: World, ticks: u32) -> (Vec<Event>, World) {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    for _ in 0..ticks {
        let report = runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"));
        assert!(report.is_some(), "still in the Push");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
    (feed, runner.world().clone())
}

/// An untagged friend crossing the arc is challenged, and until its answer is
/// read the motion card fires on it: own fire. A tagged one is known at once
/// and the hold card keeps the gun quiet.
#[test]
fn a_vouched_sentry_knows_a_tagged_friend_at_once() {
    let (mut world, home, here) = guarded(true);
    friend(&mut world, home, here, false);
    let (feed, _) = push(world, 200);
    assert!(
        feed.iter()
            .any(|event| event.kind == EventKind::FiredOnCard),
        "the untagged friend was fired on before its answer was read"
    );

    let (mut world, home, here) = guarded(true);
    let kin = friend(&mut world, home, here, true);
    assert!(tagged(&world, kin));
    let full = hp(&world, kin);
    let (feed, world) = push(world, 200);
    assert_eq!(
        hp(&world, kin),
        full,
        "the tagged friend was never fired on"
    );
    assert!(
        feed.iter()
            .all(|event| event.kind != EventKind::FiredOnCard),
        "the Sentry held its fire"
    );
}

/// A tagged friend takes no challenge: a Vouched machine knows it without
/// one, so the challenge table holds none on it.
#[test]
fn a_tagged_friend_is_put_no_challenge() {
    let (mut world, home, here) = guarded(true);
    let kin = friend(&mut world, home, here, true);
    let plain = friend(&mut world, home, here, false);
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let mut challenged_plain = false;
    for _ in 0..120 {
        runner.step().expect("the tick runs");
        let challenges = runner.world().holdfast().challenges();
        assert!(
            challenges.iter().all(|row| row.unit != kin.raw()),
            "no challenge is put on a tagged friend"
        );
        challenged_plain |= challenges.iter().any(|row| row.unit == plain.raw());
        runner.clear_events();
    }
    assert!(challenged_plain, "the untagged friend was challenged");
}

/// Below Vouched the tag means nothing: the same rote at an Unkeyed Stake
/// skips its answered card, so its motion card fires on a tagged friend as
/// on any other.
#[test]
fn an_unkeyed_sentry_reads_nothing_of_the_tag() {
    let (mut world, home, here) = guarded(false);
    friend(&mut world, home, here, true);
    let (feed, _) = push(world, 200);
    assert!(
        feed.iter()
            .any(|event| event.kind == EventKind::FiredOnCard),
        "the raw Sentry fired on it"
    );
}

// --- Hashed state and the snapshot. ------------------------------------------

#[test]
fn the_tags_are_hashed_and_round_trip_through_the_snapshot() {
    let mut world = world();
    let home = core(&world, SEAT);
    let plain = world.state_hash();
    assert!(world.award_licence_directly(SEAT, Licence::KinTag, 1));
    let licensed = world.state_hash();
    world.set_kin_tag_directly(SEAT, home, true).expect("held");
    let set = world.state_hash();
    assert_ne!(set, licensed, "the setting is hashed");
    let at = beacon_at(&world, home);
    let unit = world
        .field_kin_unit(SEAT, home, UnitKind::Scout, ground(&world, at, 3, 3))
        .expect("a scout");
    let fielded = world.state_hash();
    assert!(tagged(&world, unit));
    // No beacon makes a commander, tagged least of all: the press refuses
    // one, and writes nothing.
    assert_eq!(
        world.field_kin_unit(SEAT, home, UnitKind::Commander, ground(&world, at, 4, 4)),
        None
    );
    assert_eq!(world.state_hash(), fielded);
    assert_ne!(plain, set);

    let mut file = Snapshot::capture(&world).expect("between ticks");
    // The Ledger grants the kin tag as the kin line's first step, and a
    // restore holds the seat's licences to its lines' steps; the fixture
    // awarded the licence alone, so the file is given the step it implies.
    file.study_line
        .push((SEAT.raw(), pharmakos_sim::study::Line::Kin.id(), 1, 0, 0));
    file.study_line.sort_unstable();
    let mut fresh = Runner::new(self::world()).unwrap_or_else(|error| panic!("{error}"));
    fresh.restore(&file).expect("the file restores");
    assert_eq!(
        Snapshot::capture(fresh.world()).expect("between ticks"),
        file,
        "the restored world writes the file it was read from"
    );
    assert_ne!(fielded, set, "the tagged unit is hashed");
    assert!(kin_tag_of(fresh.world(), home));
    assert!(tagged(fresh.world(), unit));
}

#[test]
fn a_restore_refuses_a_tag_no_run_could_put() {
    let mut world = world();
    let home = core(&world, SEAT);
    let at = beacon_at(&world, home);
    world
        .field_unit(SEAT, home, UnitKind::Scout, ground(&world, at, 3, 3))
        .expect("a scout");
    let good = Snapshot::capture(&world).expect("between ticks");
    let restores = |file: &Snapshot| {
        let mut fresh = Runner::new(self::world()).unwrap_or_else(|error| panic!("{error}"));
        fresh.restore(file)
    };
    assert_eq!(restores(&good), Ok(()));

    let commander = good
        .unit_kind
        .iter()
        .position(|kind| *kind == UnitKind::Commander.id())
        .expect("a commander");
    let mut on_the_commander = good.clone();
    on_the_commander.unit_kin_tag[commander] = 1;
    assert_eq!(
        restores(&on_the_commander),
        Err(SnapshotError::OutOfRange("unit_kin_tag"))
    );

    let mut not_a_flag = good.clone();
    let scout = good
        .unit_kind
        .iter()
        .position(|kind| *kind == UnitKind::Scout.id())
        .expect("the scout");
    not_a_flag.unit_kin_tag[scout] = 2;
    assert!(restores(&not_a_flag).is_err(), "a flag is 0 or 1");
}

/// A freed row holds no tag: a beacon and a unit that fell, settled by a
/// tick, leave rows a restore refuses a tag on (the review of the pull
/// request: a test that read only a fresh world never had a free row).
#[test]
fn a_restore_refuses_a_tag_on_a_freed_row() {
    let mut world = world();
    let home = core(&world, SEAT);
    let at = beacon_at(&world, home);
    let post = world
        .place_beacon_directly(
            SEAT,
            ground(&world, at, 8, 0),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("a beacon");
    let scout = world
        .field_unit(SEAT, home, UnitKind::Scout, ground(&world, at, 3, 3))
        .expect("a scout");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    for target in [DamageTarget::Beacon(post), DamageTarget::Unit(scout)] {
        runner
            .world_mut()
            .request_damage(DamageOrder {
                target,
                amount: Damage::new(1_000_000).expect("an amount"),
                by: SeatId::NEUTRAL,
                source: None,
            })
            .expect("the order is filed");
    }
    assert_eq!(runner.begin_push(), Ok(true));
    for _ in 0..4 {
        runner.step().expect("the tick runs");
        runner.clear_events();
    }
    let good = Snapshot::capture(runner.world()).expect("between ticks");
    let restores = |file: &Snapshot| {
        let mut fresh = Runner::new(self::world()).unwrap_or_else(|error| panic!("{error}"));
        fresh.restore(file)
    };
    assert_eq!(restores(&good), Ok(()));
    let beacon_row = good
        .beacon_free
        .iter()
        .position(|free| *free == 1)
        .expect("the fallen beacon's row is free");
    let unit_row = good
        .unit_free
        .iter()
        .position(|free| *free == 1)
        .expect("the fallen scout's row is free");
    let mut on_a_free_beacon = good.clone();
    on_a_free_beacon.beacon_kin_tag[beacon_row] = 1;
    assert_eq!(
        restores(&on_a_free_beacon),
        Err(SnapshotError::OutOfRange("beacon_kin_tag"))
    );
    let mut on_a_free_unit = good.clone();
    on_a_free_unit.unit_kin_tag[unit_row] = 1;
    assert_eq!(
        restores(&on_a_free_unit),
        Err(SnapshotError::OutOfRange("unit_kin_tag"))
    );
}
