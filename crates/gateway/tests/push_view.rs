// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a Push shows a seat of its **own** things, and the test switch that
//! shows the other way in the same match (M7's `sense2-push`;
//! `docs/design/sensing.md`, section 7; decisions-log items 337 (2) and (7),
//! 351 (1) and (4), 359 (1), 360 (4) and 361 (5)).
//!
//! `tests/told.rs` holds what a Push shows of everybody else's.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

mod support;

use pharmakos_gateway::limit::IN_PROCESS_LIMITS;
use pharmakos_gateway::probation::Preset;
use pharmakos_gateway::scopes::{Scope, ScopeSet};
use pharmakos_gateway::surface::{InProcess, Surface};
use pharmakos_gateway::token::{Handle, Subject, Token};
use pharmakos_proto::gp::api::v1::remembered_contact::AgeStep;
use pharmakos_proto::gp::api::v1::view_entity::Kind;
use pharmakos_proto::gp::api::v1::{
    BeaconSummary, GetBeaconResponse, GetBriefingResponse, GetRecapResponse, GetViewResponse,
    ListBeaconsResponse, ViewEntity,
};
use pharmakos_proto::json::Json;
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Ms};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::study::Line;
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, World};
use support::{
    admin_token, array_of, call, code, edited, result, seat_token, spectator_token, step, text_of,
    view, view_pages,
};

const ME: SeatId = SeatId::new(0);
const THEM: SeatId = SeatId::new(1);

/// A Push long enough to walk out of touch in: 1 200 ticks.
const LONG_PUSH_MS: i32 = 60_000;

/// A Push that closes soon: 100 ticks.
const SHORT_PUSH_MS: i32 = 5_000;

/// `MandateSettings.Roe`'s hold fire.
const HOLD_FIRE: u8 = 1;

/// Game milliseconds in a tick (spec section 4: 20 Hz).
const TICK_MS: u32 = 50;

/// How far from the seat's core a thing out of touch stands: past the core's
/// sphere (24), its commander's sight and everything homed to it.
const FAR: i32 = 60;

// ---------------------------------------------------------------------------
// The scene
// ---------------------------------------------------------------------------

fn steps(world: &mut World, ticks: u32) {
    let mut enc = Enc::default();
    for _ in 0..ticks {
        world.step(&mut enc).expect("a tick");
    }
}

fn core(world: &World, seat: SeatId) -> BeaconId {
    world
        .beacons()
        .ids()
        .iter()
        .zip(world.beacons().seats())
        .filter(|(_, owner)| **owner == seat.raw())
        .map(|(id, _)| *id)
        .min()
        .map(BeaconId::new)
        .expect("a core")
}

fn column_of_beacon(world: &World, beacon: BeaconId) -> [i32; 2] {
    let row = world.beacons().row_of(beacon).expect("a beacon").index();
    let [x, y, _] = world.beacons().positions()[row];
    [x.floor_voxels(), y.floor_voxels()]
}

/// Where a thing stands `d` voxels from the reader's core towards the enemy's
/// core, `aside` voxels to the side of that line.
fn out(world: &World, d: i32, aside: i32) -> [Fx; 3] {
    let [ax, ay] = column_of_beacon(world, core(world, ME));
    let [bx, by] = column_of_beacon(world, core(world, THEM));
    let (dx, dy) = (bx - ax, by - ay);
    let [x, y] = if dx.abs() >= dy.abs() {
        [ax + d * dx.signum(), ay + aside]
    } else {
        [ax + aside, ay + d * dy.signum()]
    };
    world.standing_point([x, y, 0])
}

/// A scout of the reader's, homed to its core, `d` out.
fn scout(world: &mut World, d: i32, aside: i32) -> UnitId {
    let at = out(world, d, aside);
    let home = core(world, ME);
    world
        .field_unit(ME, home, UnitKind::Scout, at)
        .expect("room for a scout")
}

/// A Stake of `seat`'s `d` out, which no cable joins to anything.
fn stake(world: &mut World, seat: SeatId, d: i32, aside: i32) -> BeaconId {
    let at = out(world, d, aside);
    world
        .place_beacon_directly(seat, at, MandateKind::Build, PRIORITY_NORMAL)
        .expect("room for a Stake")
}

/// A match with one scout of the reader's [`FAR`] out, out of touch since it
/// was fielded there, on its way home.
fn a_scout_walking_home() -> (Surface, UnitId) {
    let mut sent = None;
    let surface = edited(LONG_PUSH_MS, |world| {
        let unit = scout(world, FAR, 0);
        steps(world, 1);
        let home = out(world, 0, 0);
        world.send_unit_directly(unit.raw(), home);
        sent = Some(unit);
    });
    (surface, sent.expect("the scout"))
}

fn world_of(surface: &Surface) -> &World {
    surface.host().expect("a match").world()
}

fn place_of(surface: &Surface, unit: UnitId) -> [i32; 3] {
    let units = world_of(surface).units();
    let row = units.row_of(unit).expect("it lives").index();
    units.positions()[row].map(Fx::floor_voxels)
}

/// The unit's last report: where, and the tick.
fn report_of(surface: &Surface, unit: UnitId) -> ([i32; 3], u32) {
    let report = world_of(surface)
        .last_reports()
        .of(unit)
        .expect("a last report");
    (report.at.map(Fx::floor_voxels), report.reported)
}

fn age_of(surface: &Surface, reported: u32) -> i32 {
    let ticks = world_of(surface).tick().raw() - reported;
    i32::try_from(ticks * TICK_MS).expect("an age")
}

fn begin(surface: &mut Surface) {
    assert!(surface.begin_push().expect("a hosted match"), "the Push");
}

/// Play the Push out, into its recap.
fn to_the_recap(surface: &mut Surface) {
    while let Some(report) = surface.step().expect("a tick") {
        if report.segment_ended {
            break;
        }
    }
}

fn next_lull(surface: &mut Surface) {
    to_the_recap(surface);
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
}

fn damage(surface: &mut Surface, target: DamageTarget) {
    surface
        .host_mut()
        .expect("a hosted match")
        .file_damage(DamageOrder {
            target,
            amount: Damage::new(i64::from(i32::MAX)).expect("a positive amount"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .expect("the damage queue took the order");
    step(surface, 1);
}

// ---------------------------------------------------------------------------
// What a viewer reads
// ---------------------------------------------------------------------------

/// A whole keyframe, as the schema's own messages.
fn seen(surface: &mut Surface, token: &Token) -> Vec<ViewEntity> {
    view_pages(surface, token, "")
        .iter()
        .flat_map(|page| view_message(page).entities)
        .collect()
}

fn view_message(page: &Json) -> GetViewResponse {
    pharmakos_proto::json::decode_json(&support::canonical_answer(
        "gp.api.v1.GetViewResponse",
        page,
    ))
    .expect("a GetViewResponse")
}

fn owned(entities: &[ViewEntity], kind: Kind, subtype: &str, owner: SeatId) -> Vec<ViewEntity> {
    entities
        .iter()
        .filter(|entity| {
            entity.kind() == kind
                && entity.owner == format!("seat.{}", owner.raw())
                && (subtype.is_empty() || entity.subtype == subtype)
        })
        .cloned()
        .collect()
}

/// The reader's one scout, as `token` is drawn it.
fn the_scout(surface: &mut Surface, token: &Token) -> ViewEntity {
    let mut scouts = owned(&seen(surface, token), Kind::Unit, "scout", ME);
    assert_eq!(scouts.len(), 1, "{scouts:?}");
    scouts.remove(0)
}

fn at_of(entity: &ViewEntity) -> [i32; 3] {
    let at = entity.at.as_ref().expect("its place");
    [at.x, at.y, at.z]
}

/// Drawn as it stands, and marked nothing.
fn assert_live(entity: &ViewEntity, why: &str) {
    assert!(entity.hp.is_some(), "{why}: {entity:?}");
    assert_eq!(entity.last_report_age_ms, None, "{why}");
    assert_eq!(entity.unreported, None, "{why}");
}

/// A row at its last report says what the thing is, where and how long ago,
/// and nothing of how it is now.
fn assert_reported(entity: &ViewEntity, at: [i32; 3], age_ms: i32) {
    assert!(
        (1..60_000).contains(&age_ms),
        "a last report is in the past, and these are fresh"
    );
    let row = ViewEntity {
        id: entity.id.clone(),
        kind: entity.kind,
        subtype: entity.subtype.clone(),
        owner: String::from("seat.0"),
        title: entity.title.clone(),
        at: Some(pharmakos_proto::gp::v1::Voxel {
            x: at[0],
            y: at[1],
            z: at[2],
        }),
        // The grade its owner pressed, by hand, and what a thing is built as.
        grade: entity.grade,
        look: entity.look,
        last_report_age_ms: Some(age_ms),
        age_step: AgeStep::Fresh.into(),
        ..ViewEntity::default()
    };
    assert_eq!(*entity, row, "nothing of how it is now");
    assert!(!entity.id.is_empty() && !entity.title.is_empty());
}

fn own_rows(surface: &mut Surface, token: &Token) -> Vec<BeaconSummary> {
    let answer = result(&call(surface, token, "list_beacons", "{}"), "list_beacons");
    let listed: ListBeaconsResponse = pharmakos_proto::json::decode_json(
        &support::canonical_answer("gp.api.v1.ListBeaconsResponse", &answer),
    )
    .expect("a ListBeaconsResponse");
    listed
        .beacons
        .into_iter()
        .filter(|row| row.owner == "seat.0")
        .collect()
}

fn briefing(surface: &mut Surface, token: &Token) -> GetBriefingResponse {
    let answer = result(&call(surface, token, "get_briefing", "{}"), "get_briefing");
    pharmakos_proto::json::decode_json(&support::canonical_answer(
        "gp.api.v1.GetBriefingResponse",
        &answer,
    ))
    .expect("a GetBriefingResponse")
}

/// The lines of `kind` the segment's feed tells the reader.
fn lines(surface: &mut Surface, token: &Token, kind: &str) -> Vec<Json> {
    let feed = result(
        &call(
            surface,
            token,
            "get_segment_feed",
            r#"{"detail":"full","limit":256}"#,
        ),
        "get_segment_feed",
    );
    array_of(&feed, "events")
        .into_iter()
        .filter(|event| text_of(event, "kind") == kind)
        .collect()
}

// ---------------------------------------------------------------------------
// The Push view
// ---------------------------------------------------------------------------

/// A unit out of touch is drawn at its last report, where it was then, with
/// the age and its kind and nothing of how it is now, however far it has
/// walked since; the tick it is in touch again it is drawn as it stands; and a
/// Lull draws it so wherever it is.
#[test]
fn a_push_draws_an_own_unit_out_of_touch_at_its_last_report() {
    let (mut surface, unit) = a_scout_walking_home();
    let token = seat_token(&mut surface, 0);
    let known = the_scout(&mut surface, &token);
    assert_live(&known, "in a Lull a seat knows all its own");
    assert_eq!(at_of(&known), place_of(&surface, unit));

    begin(&mut surface);
    let (at, reported) = report_of(&surface, unit);
    step(&mut surface, 20);
    let mut walked = 0;
    loop {
        assert_eq!(step(&mut surface, 5), 5, "it is home before the end");
        let row = the_scout(&mut surface, &token);
        assert_eq!(row.id, known.id, "the same unit, by the same name");
        assert_eq!(row.title, known.title);
        if report_of(&surface, unit).1 == world_of(&surface).tick().raw() {
            assert_live(&row, "in touch");
            assert_eq!(at_of(&row), place_of(&surface, unit));
            break;
        }
        assert_eq!(
            report_of(&surface, unit),
            (at, reported),
            "it has told nobody"
        );
        assert_reported(&row, at, age_of(&surface, reported));
        assert_ne!(at, place_of(&surface, unit), "it walks on");
        walked += 1;
    }
    assert!(walked > 5, "it was out of touch for a while: {walked}");
}

/// A recap is still the Push's picture: a unit out of touch as the Push closed
/// stays at its last report until the Lull opens.
#[test]
fn a_recap_draws_an_own_unit_as_the_push_left_it() {
    let mut fielded = None;
    let mut surface = edited(SHORT_PUSH_MS, |world| {
        fielded = Some(scout(world, FAR + 20, 0));
        steps(world, 1);
    });
    let unit = fielded.expect("the scout");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    to_the_recap(&mut surface);
    let (at, reported) = report_of(&surface, unit);
    assert_reported(
        &the_scout(&mut surface, &token),
        at,
        age_of(&surface, reported),
    );
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    let live = the_scout(&mut surface, &token);
    assert_live(&live, "in a Lull a seat knows all its own");
    assert_eq!(at_of(&live), place_of(&surface, unit));
}

/// The told rule comes first: a unit out of touch that the commander sees is
/// drawn as the commander sees it. Lost again, it is drawn at its last report
/// from a Stake, which is older than what the seat last saw of it.
#[test]
fn an_own_unit_out_of_touch_is_drawn_live_while_the_commander_sees_it() {
    let mut ids = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let unit = scout(world, FAR, 0);
        let commander = world.commander_of(ME).expect("a commander");
        let beside = out(world, FAR - 3, 0);
        assert!(world.place_unit_directly(commander, beside));
        steps(world, 1);
        ids = Some(unit);
    });
    let unit = ids.expect("the scout");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 2);
    let live = the_scout(&mut surface, &token);
    assert_live(&live, "the commander stands by it");
    assert_eq!(at_of(&live), place_of(&surface, unit));

    // The commander walks home (its safe playbook), out of sight of it.
    for _ in 0..100 {
        step(&mut surface, 10);
        let row = the_scout(&mut surface, &token);
        if row.hp.is_none() {
            let (at, reported) = report_of(&surface, unit);
            assert_reported(&row, at, age_of(&surface, reported));
            return;
        }
    }
    panic!("the commander never lost sight of the scout");
}

/// What `get_beacon` tells of a Stake of the caller's own beside its row.
const DETAIL: [&str; 5] = [
    "mandate",
    "settings",
    "build_targets",
    "build_target_lines",
    "lists",
];

/// A Stake no cable joins to the group that speaks for the seat is drawn at
/// its last report, with the age, and so is what is homed to it; the core is
/// drawn as it stands. The beacon reads say the same, in their fields and in
/// words.
#[test]
fn a_push_draws_a_cut_off_stake_with_its_age() {
    let mut post = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let ours = stake(world, ME, FAR, 0);
        let at = out(world, FAR + 6, 0);
        world
            .raise_structure(ME, ours, StructureKind::Sentry, at)
            .expect("room for a Sentry");
        let house = out(world, FAR, 6);
        world
            .add_house_target_directly(ours, house, Line::Judgement)
            .expect("room for a target");
        steps(world, 1);
        post = Some(ours);
    });
    let post = post.expect("the post");
    let token = seat_token(&mut surface, 0);
    let name = {
        let rows = own_rows(&mut surface, &token);
        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter()
                .all(|row| row.hp.is_some() && row.last_report_age_ms.is_none()),
            "a Lull knows both: {rows:?}"
        );
        rows[1].beacon_id.clone()
    };
    let page = |surface: &mut Surface| {
        let params = format!(r#"{{"beacon_id":"{name}"}}"#);
        result(&call(surface, &token, "get_beacon", &params), "get_beacon")
    };
    let known = page(&mut surface);
    let words = text_of(&known, "prose");
    assert!(words.contains("HP") && words.contains("mandate"), "{words}");
    let told: Vec<&str> = DETAIL
        .into_iter()
        .filter(|key| known.get(key).is_some())
        .collect();
    assert_eq!(told, DETAIL, "a Lull tells them all: {known:?}");
    begin(&mut surface);
    step(&mut surface, 20);

    let (at, age_ms) = {
        let beacons = world_of(&surface).beacons();
        let row = beacons.row_of(post).expect("it stands").index();
        (
            beacons.positions()[row].map(Fx::floor_voxels),
            age_of(&surface, beacons.reported_at()[row]),
        )
    };
    let entities = seen(&mut surface, &token);
    let stakes = owned(&entities, Kind::Beacon, "", ME);
    assert_eq!(stakes.len(), 2, "{stakes:?}");
    assert_live(&stakes[0], "the core");
    assert_reported(&stakes[1], at, age_ms);
    assert_eq!(stakes[1].id, name, "by the name its seat gave it");
    let guns = owned(&entities, Kind::Structure, "sentry", ME);
    assert_eq!(guns.len(), 1, "{guns:?}");
    assert_eq!(guns[0].last_report_age_ms, Some(age_ms), "by its Stake's");
    assert_eq!(guns[0].hp, None, "{guns:?}");
    assert_eq!(guns[0].building, None);

    let rows = own_rows(&mut surface, &token);
    assert_eq!(rows.len(), 2);
    assert!(rows[0].hp.is_some() && rows[0].core, "{rows:?}");
    assert_eq!(
        rows[1],
        BeaconSummary {
            beacon_id: name.clone(),
            at: rows[1].at,
            owner: String::from("seat.0"),
            last_report_age_ms: Some(age_ms),
            ..BeaconSummary::default()
        },
        "nothing of how it is now"
    );
    let answer = page(&mut surface);
    let prose = text_of(&answer, "prose");
    assert!(prose.contains("out of touch"), "{prose}");
    for word in ["HP", "mandate"] {
        assert!(!prose.contains(word), "`{word}` is how it is now: {prose}");
    }
    for key in DETAIL {
        assert_eq!(answer.get(key), None, "`{key}` is how it is now");
    }

    next_lull(&mut surface);
    let rows = own_rows(&mut surface, &token);
    assert!(rows[1].hp.is_some() && rows[1].last_report_age_ms.is_none());
}

/// A cable that joins the Stake again draws it and the scout beside it as they
/// stand, at once, and a cut puts both back at their last reports.
#[test]
fn a_stake_is_drawn_live_the_tick_a_cable_joins_it() {
    /// Near enough that a tick lays its cable; half way, where it is dug out.
    const POST: i32 = 34;
    const HALF_WAY: i32 = 17;
    let mut gap = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let ours = stake(world, ME, POST, 0);
        assert!(world.lay_cable_directly(ME, core(world, ME), ours));
        scout(world, POST, 3);
        steps(world, 2);
        let [x, y, _] = out(world, HALF_WAY, 0).map(Fx::floor_voxels);
        gap = (0..256)
            .rev()
            .map(|z| [x, y, z])
            .find(|voxel| world.voxels().get(*voxel).and_then(Material::cable_of) == Some(ME));
    });
    let gap = gap.expect("a cable voxel half way");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    let there = |surface: &mut Surface| -> [ViewEntity; 2] {
        [
            owned(&seen(surface, &token), Kind::Beacon, "", ME).remove(1),
            the_scout(surface, &token),
        ]
    };
    let set = |surface: &mut Surface, material: Material| {
        surface
            .host_mut()
            .expect("a hosted match")
            .file_voxel_edit(VoxelEdit::Set {
                at: gap,
                material,
                by: None,
            })
            .expect("the edit is filed");
        step(surface, 5);
    };
    for thing in there(&mut surface) {
        assert_live(&thing, "joined");
    }
    set(&mut surface, Material::DIRT);
    for thing in there(&mut surface) {
        assert!(
            thing.hp.is_none() && thing.last_report_age_ms.is_some(),
            "cut: {thing:?}"
        );
    }
    set(&mut surface, Material::cable(ME).expect("cable"));
    for thing in there(&mut surface) {
        assert_live(&thing, "joined again");
    }
}

/// The commander is drawn as it stands wherever it is (decisions-log item 360
/// (4)): it has no last report.
#[test]
fn a_push_draws_the_commander_live_wherever_it_stands() {
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let commander = world.commander_of(ME).expect("a commander");
        let at = out(world, FAR, 0);
        assert!(world.place_unit_directly(commander, at));
        steps(world, 1);
    });
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    for _ in 0..3 {
        step(&mut surface, 5);
        let commander = world_of(&surface).commander_of(ME).expect("it lives");
        let drawn = owned(&seen(&mut surface, &token), Kind::Unit, "commander", ME);
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        assert_live(&drawn[0], "in the field");
        assert_eq!(at_of(&drawn[0]), place_of(&surface, commander));
    }
}

/// How many units the briefing's prose says the seat fields.
fn units_told(surface: &mut Surface, token: &Token) -> String {
    let prose = briefing(surface, token).prose;
    prose
        .split(". ")
        .find(|sentence| sentence.contains("unit"))
        .unwrap_or_else(|| panic!("a sentence about units: {prose}"))
        .to_owned()
}

/// A unit that falls out of touch stays drawn at its last report, exactly as a
/// living one is, until its death is told: here by the next Lull. Until then
/// no read says otherwise: the feed has no line of it, and the briefing counts
/// it still (decisions-log item 361 (5)).
#[test]
fn a_unit_that_dies_out_of_touch_stays_drawn_until_its_death_is_told() {
    let (mut surface, unit) = a_scout_walking_home();
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 40);
    let before = the_scout(&mut surface, &token);
    let fielded = units_told(&mut surface, &token);
    let (at, reported) = report_of(&surface, unit);

    damage(&mut surface, DamageTarget::Unit(unit));
    step(&mut surface, 5);
    assert!(
        world_of(&surface)
            .last_reports()
            .of(unit)
            .expect("kept")
            .lost,
        "it fell"
    );
    let after = the_scout(&mut surface, &token);
    assert_reported(&after, at, age_of(&surface, reported));
    assert_eq!(
        ViewEntity {
            last_report_age_ms: before.last_report_age_ms,
            ..after
        },
        before,
        "nothing but the age moved"
    );
    assert!(lines(&mut surface, &token, "unit_destroyed").is_empty());
    assert_eq!(units_told(&mut surface, &token), fielded, "still counted");

    next_lull(&mut surface);
    assert!(
        owned(&seen(&mut surface, &token), Kind::Unit, "scout", ME).is_empty(),
        "the Lull tells it is gone"
    );
    assert_ne!(
        units_told(&mut surface, &token),
        fielded,
        "and counts it out"
    );
}

/// A match resumed in the Lull after such a death tells each reader exactly
/// what the live one does: the line of a loss its seat was not told is not
/// told to it by the save.
#[test]
fn a_resume_tells_no_loss_its_seat_was_not_told() {
    use pharmakos_gateway::host::{Host, Settings};
    use pharmakos_gateway::save::Continuation;
    let (mut live, unit) = a_scout_walking_home();
    begin(&mut live);
    step(&mut live, 40);
    damage(&mut live, DamageTarget::Unit(unit));
    next_lull(&mut live);
    let saved = live.lull_save().expect("a Lull saves");
    let host = Host::open_from(
        &support::rules_json(),
        support::SEED,
        2,
        &Settings {
            segment_lengths_ms: vec![LONG_PUSH_MS],
            round_limit: 3,
            first_round: None,
        },
        None,
    )
    .expect("a match");
    let mut resumed = Surface::new(
        support::MATCH,
        support::SEED,
        host.rules().clone(),
        pharmakos_gateway::fog::FogPolicy::fogged(),
        &[ME, THEM],
    )
    .expect("a surface")
    .resume(
        host,
        &saved,
        Continuation {
            generation: 1,
            last_tick: 0,
        },
    )
    .expect("the Lull resumes");
    let read = |surface: &mut Surface| -> Vec<usize> {
        let readers = [
            seat_token(surface, 0),
            seat_token(surface, 1),
            spectator_token(surface, true),
        ];
        readers
            .iter()
            .map(|token| lines(surface, token, "unit_destroyed").len())
            .collect()
    };
    assert_eq!(read(&mut live), [0, 0, 1], "it fell, and no seat was told");
    assert_eq!(read(&mut resumed), [0, 0, 1], "nor by the save");
}

/// A death out of touch that a sensor telling the seat sees is told at once:
/// its line is in the feed, and the unit is neither drawn nor counted.
#[test]
fn a_death_the_commander_sees_is_told_at_once() {
    let mut ids = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let unit = scout(world, FAR, 0);
        let commander = world.commander_of(ME).expect("a commander");
        let beside = out(world, FAR - 3, 0);
        assert!(world.place_unit_directly(commander, beside));
        steps(world, 1);
        ids = Some(unit);
    });
    let unit = ids.expect("the scout");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 2);
    let fielded = units_told(&mut surface, &token);
    damage(&mut surface, DamageTarget::Unit(unit));
    assert!(
        world_of(&surface)
            .last_reports()
            .of(unit)
            .expect("kept")
            .lost,
        "it was out of touch"
    );
    assert_eq!(lines(&mut surface, &token, "unit_destroyed").len(), 1);
    assert!(owned(&seen(&mut surface, &token), Kind::Unit, "scout", ME).is_empty());
    assert_ne!(units_told(&mut surface, &token), fielded, "counted out");
    // And it stays told once the commander has walked on.
    step(&mut surface, 300);
    assert!(owned(&seen(&mut surface, &token), Kind::Unit, "scout", ME).is_empty());
    assert_ne!(units_told(&mut surface, &token), fielded);
}

/// The reader's cut-off Stake [`FAR`] out with a Sentry homed to it, in a Push
/// long enough to be cut off in.
fn a_post_with_a_sentry(commander_by_it: bool) -> (Surface, BeaconId, StructureId) {
    let mut ids = None;
    let surface = edited(LONG_PUSH_MS, |world| {
        let post = stake(world, ME, FAR, 0);
        let at = out(world, FAR + 6, 0);
        let gun = world
            .raise_structure(ME, post, StructureKind::Sentry, at)
            .expect("room for a Sentry");
        if commander_by_it {
            let commander = world.commander_of(ME).expect("a commander");
            let beside = out(world, FAR + 3, 0);
            assert!(world.place_unit_directly(commander, beside));
        }
        steps(world, 1);
        ids = Some((post, gun));
    });
    let (post, gun) = ids.expect("the post");
    (surface, post, gun)
}

/// The reader's Sentries, as `token` is drawn them.
fn sentries(surface: &mut Surface, token: &Token) -> Vec<ViewEntity> {
    owned(&seen(surface, token), Kind::Structure, "sentry", ME)
}

/// What the recap says the reader lost over the match, in its field and in its
/// words.
fn losses_told(surface: &mut Surface, token: &Token) -> (u32, String) {
    let answer = result(&call(surface, token, "get_recap", "{}"), "get_recap");
    let recap: GetRecapResponse = pharmakos_proto::json::decode_json(&support::canonical_answer(
        "gp.api.v1.GetRecapResponse",
        &answer,
    ))
    .expect("a GetRecapResponse");
    (recap.tally.expect("the seat's tally").losses, recap.prose)
}

/// A structure that falls at a Stake out of touch stays drawn at that Stake's
/// last report, exactly as a standing one is, until its loss is told: here by
/// the next Lull. Until then the feed has no line of it, and the recap does not
/// count it. Who sees everything is told at once.
#[test]
fn a_structure_that_falls_out_of_touch_stays_drawn_until_its_loss_is_told() {
    let (mut surface, _, gun) = a_post_with_a_sentry(false);
    let token = seat_token(&mut surface, 0);
    let watcher = spectator_token(&mut surface, true);
    begin(&mut surface);
    step(&mut surface, 20);
    let before = sentries(&mut surface, &token);
    assert_eq!(before.len(), 1, "{before:?}");
    assert!(before[0].last_report_age_ms.is_some(), "{before:?}");

    damage(&mut surface, DamageTarget::Structure(gun));
    step(&mut surface, 5);
    assert!(sentries(&mut surface, &watcher).is_empty(), "it fell");
    assert_eq!(
        lines(&mut surface, &watcher, "structure_destroyed").len(),
        1
    );
    let after = sentries(&mut surface, &token);
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!(
        after[0].last_report_age_ms,
        before[0].last_report_age_ms.map(|age| age + 6 * 50),
        "older by the ticks played"
    );
    assert_eq!(
        ViewEntity {
            last_report_age_ms: before[0].last_report_age_ms,
            ..after[0].clone()
        },
        before[0],
        "nothing but the age moved"
    );
    assert!(lines(&mut surface, &token, "structure_destroyed").is_empty());

    to_the_recap(&mut surface);
    assert_eq!(sentries(&mut surface, &token).len(), 1, "a recap draws it");
    let (losses, prose) = losses_told(&mut surface, &token);
    assert_eq!(losses, 0, "{prose}");
    assert!(prose.contains("lost no assets"), "{prose}");

    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    assert!(
        sentries(&mut surface, &token).is_empty(),
        "the Lull tells it is gone"
    );
    let (losses, prose) = losses_told(&mut surface, &token);
    assert_eq!(losses, 1, "{prose}");
    assert!(prose.contains("lost 1 asset"), "{prose}");
    // And it stays told: the Push that follows reads the same recap.
    begin(&mut surface);
    step(&mut surface, 5);
    assert!(sentries(&mut surface, &token).is_empty());
    assert_eq!(losses_told(&mut surface, &token).0, 1);
}

/// One that falls where the commander sees it is told at once, though its Stake
/// is out of touch.
#[test]
fn a_structures_loss_the_commander_sees_is_told_at_once() {
    let (mut surface, _, gun) = a_post_with_a_sentry(true);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 2);
    let live = sentries(&mut surface, &token);
    assert_live(&live[0], "the commander stands by it");
    damage(&mut surface, DamageTarget::Structure(gun));
    assert_eq!(lines(&mut surface, &token, "structure_destroyed").len(), 1);
    assert!(sentries(&mut surface, &token).is_empty());
    to_the_recap(&mut surface);
    assert!(sentries(&mut surface, &token).is_empty(), "it stays told");
    assert_eq!(losses_told(&mut surface, &token).0, 1);
}

/// A structure fallen untold, and one its Stake's fall ruined, go with that
/// Stake: drawn while its fall is untold, and gone once it is told, here by the
/// commander, who walks home past it and sees where it stood.
#[test]
fn a_fallen_structure_goes_with_its_stake() {
    let mut ids = None;
    let surface = edited(LONG_PUSH_MS, |world| {
        let post = stake(world, ME, FAR, 0);
        let guns = [-5, 5].map(|aside| {
            let at = out(world, FAR - 5, aside);
            world
                .raise_structure(ME, post, StructureKind::Sentry, at)
                .expect("room for a Sentry")
        });
        let commander = world.commander_of(ME).expect("a commander");
        let beyond = out(world, FAR + 50, 0);
        assert!(world.place_unit_directly(commander, beyond));
        steps(world, 1);
        ids = Some((post, guns));
    });
    let (post, guns) = ids.expect("the post");
    let mut surface = surface.with_preset(Preset::Probation, Some(ME));
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 5);
    damage(&mut surface, DamageTarget::Structure(guns[0]));
    damage(&mut surface, DamageTarget::Beacon(post));
    assert_eq!(sentries(&mut surface, &token).len(), 2, "both untold");
    assert_eq!(own_rows(&mut surface, &token).len(), 2, "and the Stake");
    for untold in ["beacon_destroyed", "ledger_memo"] {
        assert!(lines(&mut surface, &token, untold).is_empty(), "{untold}");
    }
    let mut walked = 0;
    while own_rows(&mut surface, &token).len() == 2 {
        assert_eq!(step(&mut surface, 10), 10, "the commander passes it");
        walked += 1;
    }
    assert!(walked > 2, "it had to walk there: {walked}");
    assert!(sentries(&mut surface, &token).is_empty(), "told with it");
    assert_eq!(lines(&mut surface, &token, "ledger_memo").len(), 1);
    let stakes = owned(&seen(&mut surface, &token), Kind::Beacon, "", ME);
    assert_eq!(stakes.len(), 1, "{stakes:?}");
    to_the_recap(&mut surface);
    assert!(sentries(&mut surface, &token).is_empty(), "it stays told");
    let (losses, prose) = losses_told(&mut surface, &token);
    assert_eq!(losses, 3, "the Stake and its Sentries: {prose}");
}

/// A Stake that falls out of touch where the commander sees it is told at
/// once, and what its fall ruined with it: its line is in the feed, and neither
/// is drawn, listed or left out of the recap's count.
#[test]
fn a_stakes_fall_the_commander_sees_is_told_at_once() {
    let (mut surface, post, _) = a_post_with_a_sentry(true);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 2);
    damage(&mut surface, DamageTarget::Beacon(post));
    assert!(
        world_of(&surface).fallen_stakes().of(post).is_some(),
        "it was out of touch"
    );
    assert_eq!(lines(&mut surface, &token, "beacon_destroyed").len(), 1);
    assert_eq!(own_rows(&mut surface, &token).len(), 1);
    assert!(sentries(&mut surface, &token).is_empty());
    to_the_recap(&mut surface);
    assert_eq!(own_rows(&mut surface, &token).len(), 1, "it stays told");
    let (losses, prose) = losses_told(&mut surface, &token);
    assert_eq!(losses, 2, "the Stake and its Sentry: {prose}");
}

/// The recap counts out a unit lost out of touch no sooner than the view beside
/// it and the briefing do: the next Lull tells all three.
#[test]
fn a_recap_counts_no_loss_its_seat_was_not_told() {
    let mut fielded = None;
    let mut surface = edited(SHORT_PUSH_MS, |world| {
        fielded = Some(scout(world, FAR + 20, 0));
        steps(world, 1);
    });
    let unit = fielded.expect("the scout");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 5);
    let counted = units_told(&mut surface, &token);
    damage(&mut surface, DamageTarget::Unit(unit));
    to_the_recap(&mut surface);
    let drawn = the_scout(&mut surface, &token);
    assert!(drawn.last_report_age_ms.is_some(), "{drawn:?}");
    assert_eq!(units_told(&mut surface, &token), counted);
    let (losses, prose) = losses_told(&mut surface, &token);
    assert_eq!(losses, 0, "{prose}");
    assert!(prose.contains("lost no assets"), "{prose}");
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    let (losses, prose) = losses_told(&mut surface, &token);
    assert_eq!(losses, 1, "{prose}");
}

/// Two cut-off Stakes of the reader's cabled to each other, `FAR` out, the
/// first with a Sentry and a standing wall it ordered: everything the view
/// draws that goes with a Stake.
fn an_outpost() -> (Surface, BeaconId) {
    use pharmakos_sim::site::WallBox;
    use pharmakos_sim::tables::ColumnBox;
    let mut post = None;
    let surface = edited(LONG_PUSH_MS, |world| {
        // A Survey fields nothing here, so nothing but the fall moves.
        let [ours, other] = [0, 14].map(|aside| {
            let at = out(world, FAR, aside);
            world
                .place_beacon_directly(ME, at, MandateKind::Survey, PRIORITY_NORMAL)
                .expect("room for a Stake")
        });
        assert!(world.lay_cable_directly(ME, ours, other));
        let at = out(world, FAR + 6, 0);
        world
            .raise_structure(ME, ours, StructureKind::Sentry, at)
            .expect("room for a Sentry");
        let at = out(world, FAR, -6);
        let [x, y, z] = at.map(Fx::floor_voxels);
        let coordinate = |value: i32| i16::try_from(value).expect("on the map");
        let column = [coordinate(x), coordinate(y)];
        let wall = WallBox {
            columns: ColumnBox::new(column, column).expect("a box"),
            floor: coordinate(z - 1),
            top: coordinate(z + 1),
        };
        world.add_wall_target(ours, at, wall).expect("room");
        for z in z..=z + 1 {
            world
                .request_voxel_edit(VoxelEdit::Set {
                    at: [x, y, z],
                    material: Material::wall(ME, false).expect("a wall"),
                    by: Some(ME),
                })
                .expect("the wall is filed");
        }
        steps(world, 2);
        post = Some(ours);
    });
    (surface, post.expect("the post"))
}

/// Everything the reader is told of its own things but their ages and its
/// units, which move: the view's rows, the beacon reads, the briefing's
/// counts and what its beacons cover.
#[derive(PartialEq, Debug)]
struct OwnThings {
    drawn: Vec<ViewEntity>,
    listed: Vec<BeaconSummary>,
    pages: Vec<GetBeaconResponse>,
    counted: String,
    covered: Vec<bool>,
}

impl OwnThings {
    /// Read by read, and row by row, so that a failure names the row.
    fn assert_same(&self, before: &OwnThings, when: &str) {
        for (now, then) in self.drawn.iter().zip(&before.drawn) {
            assert_eq!(now, then, "{when}");
        }
        assert_eq!(self, before, "{when}");
    }
}

fn own_things(surface: &mut Surface, token: &Token) -> OwnThings {
    let mut drawn = seen(surface, token);
    drawn.retain(|row| row.owner == "seat.0" && row.kind() != Kind::Unit);
    for row in &mut drawn {
        row.last_report_age_ms = row.last_report_age_ms.map(|_| 0);
        row.age_step = AgeStep::Unspecified.into();
        // The commander walks home and enters its core.
        row.entered = None;
    }
    let mut listed = own_rows(surface, token);
    for row in &mut listed {
        row.last_report_age_ms = row.last_report_age_ms.map(|_| 0);
    }
    let pages = ["b_00", "b_01", "b_02"]
        .into_iter()
        .filter_map(|name| page_of(surface, token, name))
        .collect();
    OwnThings {
        drawn,
        listed,
        pages,
        counted: units_told(surface, token),
        covered: covered(surface, token),
    }
}

/// Everything `get_beacon` answers of `name` but its last report's age, or
/// `None` where it names nothing.
fn page_of(surface: &mut Surface, token: &Token, name: &str) -> Option<GetBeaconResponse> {
    let params = format!(r#"{{"beacon_id":"{name}"}}"#);
    let answer = call(surface, token, "get_beacon", &params);
    let mut page: GetBeaconResponse = pharmakos_proto::json::decode_json(
        &support::canonical_answer("gp.api.v1.GetBeaconResponse", answer.get("result")?),
    )
    .expect("a GetBeaconResponse");
    let summary = page.summary.as_mut().expect("a summary");
    if let Some(age) = &mut summary.last_report_age_ms {
        *age = 0;
        // Its sentence says the age too.
        page.prose.clear();
    }
    Some(page)
}

/// Which features the map summary says the reader's beacons cover.
fn covered(surface: &mut Surface, token: &Token) -> Vec<bool> {
    let answer = call(surface, token, "get_map_summary", "{}");
    array_of(&result(&answer, "get_map_summary"), "features")
        .iter()
        .map(|feature| feature.get("covered") == Some(&Json::Bool(true)))
        .collect()
}

/// Ruled (item 362 (8)): a Stake that falls while cut off stays at its last
/// report until its fall is told, here by the next Lull, and every read says
/// so: what the view draws of it, of its Sentry, its wall and its cable, in
/// their order; the beacon reads; the briefing's counts; what it covers; the
/// feed, which has no line of it; and the recap's losses. Who sees everything
/// is told at once.
#[test]
fn a_stake_that_falls_cut_off_stays_drawn_until_its_fall_is_told() {
    let (mut surface, post) = an_outpost();
    let token = seat_token(&mut surface, 0);
    let watcher = spectator_token(&mut surface, true);
    begin(&mut surface);
    step(&mut surface, 5);
    let before = own_things(&mut surface, &token);
    let drawn = |things: &OwnThings, kind: Kind, subtype: &str| {
        owned(&things.drawn, kind, subtype, ME).len()
    };
    let parts = [
        (Kind::Beacon, "", 3),
        (Kind::Structure, "sentry", 1),
        (Kind::Structure, "wall", 1),
        (Kind::Cable, "", 1),
    ];
    for (kind, subtype, many) in parts {
        assert_eq!(drawn(&before, kind, subtype), many, "{before:#?}");
    }
    assert_eq!((before.listed.len(), before.pages.len()), (3, 3));
    let age = |surface: &mut Surface| own_rows(surface, &token)[1].last_report_age_ms;
    let aged = age(&mut surface).expect("cut off");

    damage(&mut surface, DamageTarget::Beacon(post));
    step(&mut surface, 5);
    assert!(
        world_of(&surface).beacons().row_of(post).is_err(),
        "it fell"
    );
    assert_eq!(lines(&mut surface, &watcher, "beacon_destroyed").len(), 1);
    own_things(&mut surface, &token).assert_same(&before, "in the Push");
    // A tick on: a seat's calls in one are counted.
    step(&mut surface, 1);
    assert_eq!(age(&mut surface), Some(aged + 7 * 50), "but the ages");
    for kind in ["beacon_destroyed", "structure_ruined"] {
        assert!(lines(&mut surface, &token, kind).is_empty(), "{kind}");
    }

    to_the_recap(&mut surface);
    own_things(&mut surface, &token).assert_same(&before, "in the recap");
    let (losses, prose) = losses_told(&mut surface, &token);
    assert_eq!(losses, 0, "{prose}");
    assert!(prose.contains("lost no assets"), "{prose}");

    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    // Host time passes: a seat's calls in one tick are counted.
    surface
        .set_host_clock(Ms::new(1_000), Ms::new(1_000))
        .expect("a Lull");
    let after = own_things(&mut surface, &token);
    assert_eq!((after.listed.len(), after.pages.len()), (2, 2));
    assert_eq!(drawn(&after, Kind::Beacon, ""), 2);
    assert_eq!(drawn(&after, Kind::Structure, "sentry"), 0);
    assert_eq!(drawn(&after, Kind::Cable, ""), 0);
    assert_ne!(after.counted, before.counted);
    let (losses, prose) = losses_told(&mut surface, &token);
    assert_eq!(losses, 2, "the Stake and its Sentry: {prose}");
    begin(&mut surface);
    step(&mut surface, 5);
    assert_eq!(own_rows(&mut surface, &token).len(), 2, "it stays told");
}

/// The reader's core on `writ`, with two cut-off Stakes, `b_01` and `b_02`, on
/// its list among others: protected before and after itself, or each the far
/// end of a cable it is ordered to lay, between sites on its own ground.
fn a_core_that_names_its_outposts(writ: MandateKind) -> (Surface, [BeaconId; 2]) {
    let mut posts = None;
    let surface = edited(LONG_PUSH_MS, |world| {
        let home = core(world, ME);
        let ours = [0, 14].map(|aside| {
            let at = out(world, FAR, aside);
            world
                .place_beacon_directly(ME, at, MandateKind::Survey, PRIORITY_NORMAL)
                .expect("room for a Stake")
        });
        world.set_writ(home, writ);
        if writ == MandateKind::Defend {
            let settings = pharmakos_sim::tables::DefendSettings::default();
            assert!(world.set_defend(home, settings, &[ours[0], home, ours[1]]));
        } else {
            // Out of its sphere, so nothing is built and only a fall changes
            // the list.
            let site = |world: &mut World, aside: i32| {
                let at = out(world, FAR - 20, aside);
                let blueprint = StructureKind::Generator.id();
                world.add_target(home, blueprint, at).expect("room");
            };
            site(world, -8);
            world.add_cable_target_directly(home, [0, 1]).expect("room");
            site(world, 0);
            world.add_cable_target_directly(home, [2, 0]).expect("room");
        }
        steps(world, 2);
        posts = Some(ours);
    });
    (surface, posts.expect("the posts"))
}

/// A Stake in touch whose list names a cut-off one names it still, in its
/// place, until that one's fall is told: its protect list, and the cables it
/// is ordered to lay (item 362 (8)). Two fall, one after the other.
#[test]
fn a_stakes_lists_name_a_fallen_one_until_its_fall_is_told() {
    for writ in [MandateKind::Defend, MandateKind::Build] {
        let (mut surface, posts) = a_core_that_names_its_outposts(writ);
        let token = seat_token(&mut surface, 0);
        begin(&mut surface);
        step(&mut surface, 5);
        let page = |surface: &mut Surface| page_of(surface, &token, "b_00").expect("the core");
        let lines = |page: &GetBeaconResponse| -> Vec<String> {
            let entries = page.lists.iter().flat_map(|list| list.entry_lines.iter());
            let targets = page.build_target_lines.iter();
            entries.chain(targets).cloned().collect()
        };
        let named = |page: &GetBeaconResponse| -> Vec<bool> {
            let names = |line: &String| ["b_01", "b_02"].iter().any(|name| line.contains(name));
            lines(page).iter().map(names).collect()
        };
        let before = page(&mut surface);
        let expected = if writ == MandateKind::Defend {
            vec![true, false, true]
        } else {
            vec![false, true, false, true]
        };
        assert_eq!(named(&before), expected, "{before:#?}");
        for post in posts {
            damage(&mut surface, DamageTarget::Beacon(post));
            step(&mut surface, 5);
            assert!(world_of(&surface).beacons().row_of(post).is_err());
            assert_eq!(page(&mut surface), before, "{writ:?}, in the Push");
        }
        to_the_recap(&mut surface);
        assert_eq!(page(&mut surface), before, "{writ:?}, in the recap");
        next_lull(&mut surface);
        let after = page(&mut surface);
        assert!(!named(&after).contains(&true), "{after:#?}");
        assert_eq!(lines(&after).len() + 2, lines(&before).len());
    }
}

/// What a seat's beacons cover, in a Push, is what those it was last told of
/// do: a cut-off Stake over a vent or a seam covers it until its fall is told.
#[test]
fn a_fallen_stake_covers_what_it_did_until_its_fall_is_told() {
    let mut post = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let [cx, cy] = column_of_beacon(world, core(world, ME));
        let far = |[x, y]: [i32; 2]| (x - cx).pow(2) + (y - cy).pow(2) > FAR.pow(2);
        let anchor = world
            .ground()
            .features
            .features()
            .iter()
            .map(|feature| feature.anchor)
            .find(|anchor| far(*anchor))
            .expect("a feature in the field");
        let at = world.standing_point([anchor[0] + 3, anchor[1], 0]);
        post = world.place_beacon_directly(ME, at, MandateKind::Build, PRIORITY_NORMAL);
        steps(world, 1);
    });
    let post = post.expect("room for a Stake");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 5);
    let before = covered(&mut surface, &token);
    damage(&mut surface, DamageTarget::Beacon(post));
    step(&mut surface, 5);
    assert_eq!(covered(&mut surface, &token), before);
    next_lull(&mut surface);
    let after = covered(&mut surface, &token);
    let many = |covered: &[bool]| covered.iter().filter(|held| **held).count();
    assert!(many(&after) < many(&before), "{before:?} {after:?}");
}

/// The Ledger's memo on a dark Stake comes when the fall is told: at once where
/// the commander saw it, when it comes to see the empty place, and otherwise as
/// the next Lull opens; and once.
#[test]
fn no_memo_tells_a_fall_its_seat_was_not_told() {
    for beside in [false, true] {
        let (surface, post, _) = a_post_with_a_sentry(beside);
        let mut surface = surface.with_preset(Preset::Probation, Some(ME));
        let token = seat_token(&mut surface, 0);
        begin(&mut surface);
        step(&mut surface, 2);
        damage(&mut surface, DamageTarget::Beacon(post));
        let memos = lines(&mut surface, &token, "ledger_memo");
        assert_eq!(memos.len(), usize::from(beside), "{memos:?}");
        next_lull(&mut surface);
        let memos = lines(&mut surface, &token, "ledger_memo");
        assert_eq!(memos.len(), 1, "{memos:?}");
    }
}

/// How a study runs at a Stake out of touch is how that Stake is now: in a
/// Push the briefing leaves its bench out and keeps the core's.
#[test]
fn a_push_briefing_leaves_out_a_bench_out_of_touch() {
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let home = core(world, ME);
        let ours = stake(world, ME, FAR, 0);
        for (beacon, d) in [(home, 6), (ours, FAR + 6)] {
            let at = out(world, d, 0);
            world
                .raise_house(ME, beacon, at, Line::Judgement)
                .expect("room for a House");
        }
        steps(world, 1);
    });
    let token = seat_token(&mut surface, 0);
    let benches = |surface: &mut Surface| -> usize {
        briefing(surface, &token)
            .study
            .iter()
            .map(|line| line.benches.len())
            .sum()
    };
    begin(&mut surface);
    step(&mut surface, 200);
    assert_eq!(benches(&mut surface), 1, "the core's");
    next_lull(&mut surface);
    assert_eq!(benches(&mut surface), 2, "a Lull knows both");
}

// ---------------------------------------------------------------------------
// The test switch
// ---------------------------------------------------------------------------

/// The seat token the host minted for its own client, with its handle.
fn client(surface: &mut Surface) -> (Token, Handle) {
    let scopes = ScopeSet::of(&[Scope::Observe, Scope::Plan, Scope::PlanSubmit, Scope::Docs]);
    let tick = surface.time().tick;
    let held = surface.match_id().to_owned();
    surface
        .tokens()
        .mint(Subject::Seat(ME), &held, scopes, tick)
        .expect("minted")
}

fn turn(surface: &mut Surface, admin: &Token, on: bool) -> Json {
    call(
        surface,
        admin,
        "set_unreported_view",
        &format!(r#"{{"on":{on}}}"#),
    )
}

/// What `get_view` tells `token` of the switch: that there is one, and that it
/// is on.
fn switch_told(surface: &mut Surface, token: &Token) -> (bool, bool) {
    let pages = view_pages(surface, token, "");
    let told: Vec<(bool, bool)> = pages
        .iter()
        .map(|page| {
            let page = view_message(page);
            (page.unreported_view_available, page.unreported_view_on)
        })
        .collect();
    assert!(
        told.windows(2).all(|pair| pair[0] == pair[1]),
        "every page says the same: {told:?}"
    );
    told[0]
}

/// The scene the switch is read in: in the field, a scout of the reader's by
/// an enemy Stake, and a cut-off Stake of its own by another.
fn a_field_unreported() -> Surface {
    edited(LONG_PUSH_MS, |world| {
        scout(world, FAR - 3, 0);
        stake(world, THEM, FAR, 0);
        stake(world, ME, 0, -FAR);
        stake(world, THEM, 8, -FAR);
        steps(world, 1);
    })
}

/// No host has the switch unless it was started with it: the call is refused
/// with its typed code, and no view says there is one.
#[test]
fn the_switch_is_unavailable_without_the_host_flag() {
    let mut surface = a_field_unreported();
    let token = seat_token(&mut surface, 0);
    let admin = admin_token(&mut surface);
    for on in [true, false] {
        assert_eq!(code(&turn(&mut surface, &admin, on)), "NOT_FOUND");
    }
    assert_eq!(switch_told(&mut surface, &token), (false, false));
    begin(&mut surface);
    step(&mut surface, 1);
    assert_eq!(code(&turn(&mut surface, &admin, true)), "NOT_FOUND");
    assert_eq!(switch_told(&mut surface, &token), (false, false));
    assert!(
        seen(&mut surface, &token)
            .iter()
            .all(|entity| entity.unreported.is_none()),
    );
}

/// `get_view` tells the host's client that there is a switch and whether it is
/// on, in every phase, so a client that connects again draws its banner right;
/// it tells nobody else. A call that does not say which way is refused.
#[test]
fn get_view_says_whether_the_switch_is_on() {
    let mut surface = a_field_unreported();
    let (mine, handle) = client(&mut surface);
    surface.offer_unreported_view(handle);
    let admin = admin_token(&mut surface);
    let others = [
        seat_token(&mut surface, 0),
        seat_token(&mut surface, 1),
        spectator_token(&mut surface, true),
        spectator_token(&mut surface, false),
    ];
    assert_eq!(switch_told(&mut surface, &mine), (true, false), "off");
    for params in ["{}", r#"{"on":"yes"}"#, r#"{"on":null}"#] {
        let refused = call(&mut surface, &admin, "set_unreported_view", params);
        assert_eq!(code(&refused), "INVALID_ARGUMENT", "{params}");
    }
    assert_eq!(switch_told(&mut surface, &mine), (true, false), "still off");
    for on in [true, true, false, true] {
        let answer = result(&turn(&mut surface, &admin, on), "set_unreported_view");
        assert!(matches!(answer, Json::Object(_)));
        assert_eq!(switch_told(&mut surface, &mine), (true, on));
        for other in &others {
            assert_eq!(switch_told(&mut surface, other), (false, false));
        }
    }
    begin(&mut surface);
    step(&mut surface, 1);
    assert_eq!(switch_told(&mut surface, &mine), (true, true), "in a Push");
    to_the_recap(&mut surface);
    assert_eq!(switch_told(&mut surface, &mine), (true, true), "a recap");
}

/// While it is on, a Push carries what every sensor of the seat's own sees as
/// it happens, each thing the seat was not told marked, and draws the seat's
/// own things as they stand, marked the same way. What the seat was told is
/// drawn as it always was. A Lull and a recap are drawn as with it off.
#[test]
fn the_live_switch_marks_what_was_not_reported() {
    let mut surface = a_field_unreported();
    let (mine, handle) = client(&mut surface);
    surface.offer_unreported_view(handle);
    let admin = admin_token(&mut surface);
    let _on = result(&turn(&mut surface, &admin, true), "set_unreported_view");
    assert!(
        seen(&mut surface, &mine)
            .iter()
            .all(|entity| entity.unreported.is_none() && entity.owner != "seat.1"),
        "a Lull is the told view"
    );
    begin(&mut surface);
    step(&mut surface, 10);

    let live = seen(&mut surface, &mine);
    assert!(
        live.iter()
            .all(|entity| entity.last_report_age_ms.is_none()),
        "nothing is at its last report: {live:?}"
    );
    let marks = |kind: Kind, subtype: &str, owner: SeatId| -> Vec<Option<bool>> {
        owned(&live, kind, subtype, owner)
            .iter()
            .map(|entity| {
                assert!(entity.hp.is_some(), "as it stands: {entity:?}");
                entity.unreported
            })
            .collect()
    };
    assert_eq!(marks(Kind::Unit, "scout", ME), [Some(true)]);
    assert_eq!(marks(Kind::Unit, "commander", ME), [None]);
    assert_eq!(marks(Kind::Beacon, "", ME), [None, Some(true)]);
    assert_eq!(
        marks(Kind::Beacon, "", THEM),
        [Some(true), Some(true)],
        "one a scout sees, and one a cut-off Stake does"
    );

    // Off, the same tick is the told view again.
    let _off = result(&turn(&mut surface, &admin, false), "set_unreported_view");
    let told = seen(&mut surface, &mine);
    assert!(told.iter().all(|entity| entity.unreported.is_none()));
    assert!(owned(&told, Kind::Beacon, "", THEM).is_empty());
    assert!(
        owned(&told, Kind::Unit, "scout", ME)[0]
            .last_report_age_ms
            .is_some()
    );

    // On again, through the recap.
    let _on = result(&turn(&mut surface, &admin, true), "set_unreported_view");
    assert!(
        seen(&mut surface, &mine)
            .iter()
            .any(|entity| entity.unreported == Some(true))
    );
    to_the_recap(&mut surface);
    assert!(
        seen(&mut surface, &mine)
            .iter()
            .all(|entity| entity.unreported.is_none()),
        "a recap is the told view"
    );
}

/// A contact is in one list or the other in the switch's view too: what the
/// seat remembers and a scout in the field sees is an entity there, not
/// reported, and is remembered again with the switch off.
#[test]
fn the_live_switch_lists_a_remembered_contact_once() {
    let mut surface = edited(SHORT_PUSH_MS, |world| {
        let theirs = stake(world, THEM, FAR, 0);
        world.set_common(
            theirs,
            Common {
                roe: HOLD_FIRE,
                retreat_hp_pct: 0,
            },
        );
        let at = out(world, FAR, 4);
        world
            .raise_structure(THEM, theirs, StructureKind::Generator, at)
            .expect("room for a building");
        let by_the_stake = out(world, FAR, -4);
        let raider = world
            .field_unit(THEM, theirs, UnitKind::Raider, by_the_stake)
            .expect("room for a raider");
        let told = scout(world, FAR - 3, 0);
        // One scout has come home and told of them, and another has them in
        // sight.
        let mut runner = Runner::new(world.clone()).expect("a world in its Lull");
        assert!(runner.begin_push().expect("the Push begins"));
        for tick in 1.. {
            if tick == 10 {
                let home = out(runner.world(), 1, 0);
                assert!(runner.world_mut().place_unit_directly(told, home));
            }
            let report = runner.step().expect("a tick").expect("still in the Push");
            if report.segment_ended {
                break;
            }
        }
        assert!(runner.end_recap().expect("the recap ends"));
        *world = runner.into_world();
        assert!(world.place_unit_directly(raider, by_the_stake));
        scout(world, FAR - 3, 0);
    });
    let (mine, handle) = client(&mut surface);
    surface.offer_unreported_view(handle);
    let admin = admin_token(&mut surface);
    begin(&mut surface);
    step(&mut surface, 1);
    let mut listed = |on: bool| {
        let _turned = result(&turn(&mut surface, &admin, on), "set_unreported_view");
        let pages: Vec<GetViewResponse> = view_pages(&mut surface, &mine, "")
            .iter()
            .map(view_message)
            .collect();
        let live: Vec<_> = pages
            .iter()
            .flat_map(|page| &page.entities)
            .filter(|entity| entity.owner == "seat.1")
            .map(|entity| (entity.kind(), entity.unreported))
            .collect();
        let mut remembered: Vec<_> = pages
            .iter()
            .flat_map(|page| &page.remembered)
            .map(pharmakos_proto::gp::api::v1::RememberedContact::kind)
            .collect();
        remembered.sort_unstable();
        (live, remembered)
    };
    let mut kinds = [Kind::Beacon, Kind::Unit, Kind::Structure];
    let seen = kinds.map(|kind| (kind, Some(true)));
    kinds.sort_unstable();
    for _ in 0..2 {
        assert_eq!(listed(false), (Vec::new(), kinds.to_vec()), "off");
        assert_eq!(listed(true), (seen.to_vec(), Vec::new()), "on");
    }
}

/// The ground the seat's untold sensors see is in the switch's view, and a
/// cursor of the view before the flip is answered with a keyframe.
#[test]
fn the_live_switch_draws_the_ground_a_field_unit_sees() {
    let mut surface = a_field_unreported();
    let (mine, handle) = client(&mut surface);
    surface.offer_unreported_view(handle);
    let admin = admin_token(&mut surface);
    begin(&mut surface);
    step(&mut surface, 2);
    let (_, cursor) = view(&mut surface, &mine, "");
    let at = {
        let world = world_of(&surface);
        let [x, y, _] = out(world, FAR - 2, 2).map(Fx::floor_voxels);
        [x, y, world.voxels().top_solid_z(x, y).expect("ground")]
    };
    support::erase(&mut surface, at);
    step(&mut surface, 2);
    let drawn = |pages: &[Json]| -> Option<u8> {
        support::chunks_of(pages)
            .into_iter()
            .find_map(|((ox, oy, oz), voxels)| {
                let (dx, dy, dz) = (at[0] - ox, at[1] - oy, at[2] - oz);
                let inside = |d: i32| (0..32).contains(&d);
                if !(inside(dx) && inside(dy) && inside(dz)) {
                    return None;
                }
                let index = usize::try_from(dx + 32 * dy + 1024 * dz).expect("inside the chunk");
                voxels.get(index).copied()
            })
    };
    let air = Some(Material::AIR.raw());
    let told = view_pages(&mut surface, &mine, "");
    assert_ne!(drawn(&told), air, "a scout saw it, and has told nobody");
    let _on = result(&turn(&mut surface, &admin, true), "set_unreported_view");
    let stale = call(
        &mut surface,
        &mine,
        "get_view",
        &format!(r#"{{"cursor":{}}}"#, support::quote(&cursor)),
    );
    assert_eq!(code(&stale), "STALE_SNAPSHOT", "the other view's cursor");
    let live = view_pages(&mut surface, &mine, "");
    assert_eq!(drawn(&live), air, "drawn as the scout sees it");
}

/// Every token that is not the host's own client's, by who holds it.
struct Readers {
    admin: Token,
    all: Vec<(&'static str, Token)>,
    /// The view cursor each is at.
    cursors: Vec<String>,
}

/// The tokens a host mints beside its client's, and those a socket may hold:
/// the seat's advisor, a built-in seat (the Steward and the external seat are
/// both called through a token the host minted), a second token of the
/// client's own seat, every other seat's, the spectators' and the lobby's.
fn readers(surface: &mut Surface) -> Readers {
    let mut minted = |seat: SeatId, scratch_view: bool| -> Token {
        let scopes = ScopeSet::of(&[Scope::Observe, Scope::Plan, Scope::Docs]);
        let tick = surface.time().tick;
        let held = surface.match_id().to_owned();
        let (token, handle) = surface
            .tokens()
            .mint(Subject::Seat(seat), &held, scopes, tick)
            .expect("minted");
        surface.register_in_process(
            handle,
            InProcess {
                limits: IN_PROCESS_LIMITS,
                scratch_view,
            },
        );
        token
    };
    let advisor = minted(ME, true);
    let hosted_same = minted(ME, false);
    let built_in = minted(THEM, false);
    let admin = admin_token(surface);
    let all = vec![
        ("the advisor", advisor),
        ("a token the host minted for the same seat", hosted_same),
        ("a built-in seat", built_in),
        ("another token of the same seat", seat_token(surface, 0)),
        ("the other seat", seat_token(surface, 1)),
        ("a spectator with no fog", spectator_token(surface, true)),
        ("a spectator", spectator_token(surface, false)),
        ("the lobby", admin.clone()),
    ];
    let cursors = vec![String::new(); all.len()];
    Readers {
        admin,
        all,
        cursors,
    }
}

/// Everything each reader is answered now: its view, from its own last cursor,
/// and every read of the world, the feed and the recap. A seat is refused none
/// of them, so that a misspelt call cannot pass for an answer that is equal.
fn answers(surface: &mut Surface, readers: &mut Readers, mine: &Token) -> Vec<String> {
    let mut out = Vec::new();
    for ((who, token), cursor) in readers.all.iter().zip(readers.cursors.iter_mut()) {
        let (page, next) = view(surface, token, cursor);
        *cursor = next;
        out.push(format!("{who} get_view {page:?}"));
    }
    let mut asked: Vec<(&str, &Token)> = readers.all.iter().map(|(w, t)| (*w, t)).collect();
    asked.push(("the client", mine));
    for (who, token) in asked {
        for (method, params) in [
            ("get_status", "{}"),
            ("get_briefing", "{}"),
            ("list_beacons", "{}"),
            ("get_map_summary", "{}"),
            ("get_segment_feed", r#"{"detail":"full","limit":256}"#),
            ("get_recap", "{}"),
            ("get_economy_forecast", "{}"),
            ("get_beacon", r#"{"beacon_id":"b_00"}"#),
            ("get_beacon", r#"{"beacon_id":"b_01"}"#),
            ("wait_for", r#"{"trigger":"feed_digest","timeout_ms":0}"#),
            ("wait_for", r#"{"trigger":"phase_change","timeout_ms":0}"#),
        ] {
            let answer = call(surface, token, method, params);
            if !["a spectator with no fog", "a spectator", "the lobby"].contains(&who) {
                let _told = result(&answer, &format!("{who} {method} {params}"));
            }
            out.push(format!("{who} {method} {answer:?}"));
        }
    }
    out
}

/// The switch changes the one token's view and nothing else. Two matches are
/// played alike but for the flip, the client reading its view as a client does
/// in both; every other reader's every answer, the client's own other reads,
/// and the match's hashes are the same in both, in a Lull, through a Push that
/// kills a scout out of touch, in its recap and in the next Lull.
///
/// What the host writes to disk is held byte for byte by
/// `the_test_switch_changes_nothing_the_host_writes` in `tests/host_loop.rs`.
#[test]
fn the_live_switch_reaches_no_other_reader() {
    struct Played {
        surface: Surface,
        mine: Token,
        cursor: String,
        readers: Readers,
        on: bool,
    }
    let play = |on: bool| -> Played {
        let mut surface = a_field_unreported();
        // Each reader asks more in one tick than a socket may: a refusal for
        // that would hide an answer.
        surface.set_limits(IN_PROCESS_LIMITS);
        let (mine, handle) = client(&mut surface);
        surface.offer_unreported_view(handle);
        let readers = readers(&mut surface);
        let _turned = result(&turn(&mut surface, &readers.admin, on), "the switch");
        Played {
            surface,
            mine,
            cursor: String::new(),
            readers,
            on,
        }
    };
    let mut both = [play(true), play(false)];
    let compare = |both: &mut [Played; 2], when: &str, differs: bool| {
        let mut views = Vec::new();
        let mut told = Vec::new();
        let mut hashes = Vec::new();
        for played in both.iter_mut() {
            let (page, next) = view(&mut played.surface, &played.mine, &played.cursor);
            played.cursor = next;
            views.push(array_of(&page, "entities"));
            told.push(answers(
                &mut played.surface,
                &mut played.readers,
                &played.mine,
            ));
            hashes.push(world_of(&played.surface).state_hash());
        }
        assert_eq!(views[0] != views[1], differs, "the client's view, {when}");
        assert_eq!(told[0].len(), told[1].len());
        for (on, off) in told[0].iter().zip(&told[1]) {
            assert_eq!(on, off, "{when}");
        }
        assert_eq!(hashes[0], hashes[1], "{when}");
    };
    compare(&mut both, "in the Lull", false);
    for played in &mut both {
        begin(&mut played.surface);
        // The switch's view is another than the match's own, so a client asks
        // for a keyframe there.
        played.cursor = String::new();
    }
    for round in 0..4 {
        for played in &mut both {
            step(&mut played.surface, 40);
        }
        compare(&mut both, &format!("look {round} of the Push"), true);
    }
    for played in &mut both {
        let world = world_of(&played.surface);
        let unit = world
            .last_reports()
            .rows()
            .iter()
            .find(|row| row.seat == ME.raw() && row.kind == UnitKind::Scout.id())
            .map(|row| UnitId::new(row.unit))
            .expect("the scout");
        damage(&mut played.surface, DamageTarget::Unit(unit));
    }
    compare(&mut both, "after the scout fell", true);
    // Off and on again in the one that has it on, which makes a second feed.
    for played in &mut both {
        step(&mut played.surface, 1);
    }
    for on in [false, true] {
        let first = &mut both[0];
        assert!(first.on);
        let _turned = result(
            &turn(&mut first.surface, &first.readers.admin, on),
            "a flip",
        );
        first.cursor = String::new();
    }
    for played in &mut both {
        step(&mut played.surface, 40);
    }
    compare(&mut both, "after a second flip", true);
    for played in &mut both {
        to_the_recap(&mut played.surface);
        // And back in the match's own.
        played.cursor = String::new();
    }
    compare(&mut both, "in the recap", false);
    for played in &mut both {
        assert!(played.surface.end_recap().expect("the recap ends"));
        played.surface.open_lull().expect("the next Lull");
    }
    compare(&mut both, "in the next Lull", false);
}

/// Each flip is one line of the audit log beside the call's own, naming the
/// admin and which way, and no token; a refused call flips nothing.
#[test]
fn a_flip_is_audited() {
    let mut surface = edited(SHORT_PUSH_MS, |_| {});
    let (mine, handle) = client(&mut surface);
    surface.offer_unreported_view(handle);
    let admin = admin_token(&mut surface);
    let refused = turn(&mut surface, &mine, true);
    assert_eq!(code(&refused), "FORBIDDEN_SCOPE", "a seat cannot");
    begin(&mut surface);
    for on in [true, false] {
        let _turned = result(&turn(&mut surface, &admin, on), "set_unreported_view");
    }
    let log = surface.audit().lines();
    let flips: Vec<&String> = log
        .iter()
        .filter(|line| line.contains("turn unreported view"))
        .collect();
    assert_eq!(flips.len(), 2, "{log:?}");
    assert!(flips[0].contains("turn unreported view on"), "{flips:?}");
    assert!(flips[1].contains("turn unreported view off"), "{flips:?}");
    for flip in &flips {
        assert!(flip.contains("admin"), "who turned it: {flip}");
    }
    assert_eq!(
        log.iter()
            .filter(|line| line.contains("set_unreported_view"))
            .count(),
        3,
        "and each call has its own line, the refused one too: {log:?}"
    );
}
