// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A seat is shown only what it has been told (M7's `sense2-told`;
//! `docs/design/sensing.md`, sections 3.1, 3.2 and 7; decisions-log items 337,
//! 351, 359 (1) and 360 (4)).
//!
//! Every test asks the four places a seat reads the world from: the view it is
//! drawn, the names it is given, the feed it is read, and the beacon list. The
//! contact is always a Stake of the other seat's, out in the field, away from
//! every Stake of the reader's: a Stake stands still, has a name, and falls
//! with a line of its own.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

mod support;

use pharmakos_gateway::surface::Surface;
use pharmakos_gateway::token::Token;
use pharmakos_proto::gp::api::v1::remembered_contact::AgeStep;
use pharmakos_proto::gp::api::v1::view_entity::Kind;
use pharmakos_proto::gp::api::v1::{
    BeaconSummary, GetBriefingResponse, GetSegmentFeedResponse, GetViewResponse,
    ListBeaconsResponse, RememberedContact, UnitsOut, ViewEntity,
};
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::json::Json;
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::holdfast::Press;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::picture::HOLDER_SEAT;
use pharmakos_sim::rote::{Act, Card, Machine, Reading};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::sight::Target;
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, World};
use support::{array_of, call, edited, result, seat_token, step, text_of, view, view_pages};

const ME: SeatId = SeatId::new(0);
const THEM: SeatId = SeatId::new(1);

/// A Push long enough for a scout to walk home from [`FAR`]: 1 200 ticks.
const LONG_PUSH_MS: i32 = 60_000;

/// A Push that closes while a scout sent out is still out: 400 ticks.
const PUSH_MS: i32 = 20_000;

/// `MandateSettings.Roe`'s hold fire.
const HOLD_FIRE: u8 = 1;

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
/// core, `aside` voxels to the side of that line: whole voxels, along the
/// longer axis of the line. On the map, or the scene is one no match reaches.
fn out(world: &World, d: i32, aside: i32) -> [Fx; 3] {
    let [ax, ay] = column_of_beacon(world, core(world, ME));
    let [bx, by] = column_of_beacon(world, core(world, THEM));
    let (dx, dy) = (bx - ax, by - ay);
    let [x, y] = if dx.abs() >= dy.abs() {
        [ax + d * dx.signum(), ay + aside]
    } else {
        [ax + aside, ay + d * dy.signum()]
    };
    assert!(
        world.voxels().top_solid_z(x, y).is_some(),
        "{d} out and {aside} aside is off the map"
    );
    world.standing_point([x, y, 0])
}

/// How far from the reader's core the first scene stands: past its sphere
/// (24), its commander's sight and everything homed to it.
const FAR: i32 = 60;

/// The enemy's Stake `d` out, and the id the table gave it.
fn enemy_stake(world: &mut World, d: i32, aside: i32) -> BeaconId {
    let at = out(world, d, aside);
    world
        .place_beacon_directly(THEM, at, MandateKind::Build, PRIORITY_NORMAL)
        .expect("room for a Stake")
}

/// A scout of the reader's, homed to its core, `d` out.
fn scout(world: &mut World, d: i32, aside: i32) -> UnitId {
    let at = out(world, d, aside);
    let home = core(world, ME);
    world
        .field_unit(ME, home, UnitKind::Scout, at)
        .expect("room for a scout")
}

fn target(world: &World, beacon: BeaconId) -> Target {
    let row = world.beacons().row_of(beacon).expect("a beacon").index();
    world.beacon_target(row).expect("it stands")
}

/// Some sensor of the reader's sees the Stake, told or not: every scene's own
/// check that there is something to withhold.
fn some_sensor_sees(surface: &Surface, beacon: BeaconId) -> bool {
    let world = surface.host().expect("a match").world();
    world.seen_by(ME, target(world, beacon))
}

fn told_now(surface: &Surface, beacon: BeaconId) -> bool {
    let world = surface.host().expect("a match").world();
    world.told_by(ME, target(world, beacon))
}

fn begin(surface: &mut Surface) {
    assert!(surface.begin_push().expect("a hosted match"), "the Push");
}

/// Play the Push out and open the next Lull, where a Stake first met in the
/// Push is given its name.
fn next_lull(surface: &mut Surface) {
    while let Some(report) = surface.step().expect("a tick") {
        if report.segment_ended {
            break;
        }
    }
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
}

/// Whether the seat's own picture holds a look at the Stake: it was told it.
fn in_the_picture(surface: &Surface, beacon: BeaconId) -> bool {
    let world = surface.host().expect("a match").world();
    let asset = AssetId::of_beacon(beacon).expect("a beacon's asset id");
    world.sightings().slot_of(ME, asset.raw()).is_some()
}

/// The map column an answer's `at` names; an axis at 0 is not written.
fn at_of(value: &Json) -> [i32; 2] {
    let at = value.get("at").expect("its place");
    let axis = |name: &str| match at.get(name) {
        Some(Json::Number(lexeme)) => lexeme.parse::<i32>().expect("a whole number"),
        None => 0,
        other => panic!("`{name}`: {other:?}"),
    };
    [axis("x"), axis("y")]
}

fn place_of(surface: &Surface, beacon: BeaconId) -> [i32; 2] {
    column_of_beacon(surface.host().expect("a match").world(), beacon)
}

/// The one enemy row, remembered: where the Stake was seen, with the look's
/// own age and no hit points.
fn assert_remembered(surface: &mut Surface, token: &Token, beacon: BeaconId, column: [i32; 2]) {
    let rows = enemy_rows(surface, token);
    assert_eq!(rows.len(), 1, "one Stake is known: {rows:?}");
    assert_eq!(at_of(&rows[0]), column, "{beacon:?}, where it was seen");
    assert!(
        matches!(rows[0].get("sighting_age_ms"), Some(Json::Number(age)) if age != "0"),
        "from memory, with the look's own age: {rows:?}"
    );
    assert_eq!(rows[0].get("hp"), None, "and no hit points: {rows:?}");
}

// ---------------------------------------------------------------------------
// What the seat reads
// ---------------------------------------------------------------------------

/// The entities of one kind the seat is drawn that are `owner`'s.
fn drawn(surface: &mut Surface, token: &Token, kind: &str, owner: SeatId) -> Vec<Json> {
    let (page, _) = view(surface, token, "");
    array_of(&page, "entities")
        .into_iter()
        .filter(|entity| {
            text_of(entity, "kind") == kind
                && text_of(entity, "owner") == format!("seat.{}", owner.raw())
        })
        .collect()
}

/// The rows of `list_beacons` that are not the seat's own.
fn enemy_rows(surface: &mut Surface, token: &Token) -> Vec<Json> {
    let listed = result(&call(surface, token, "list_beacons", "{}"), "list_beacons");
    array_of(&listed, "beacons")
        .into_iter()
        .filter(|row| text_of(row, "beacon_id").starts_with("e_"))
        .collect()
}

/// The lines of `kind` the segment's feed tells the seat.
fn lines(surface: &mut Surface, token: &Token, kind: &str) -> Vec<Json> {
    let feed = result(
        &call(surface, token, "get_segment_feed", r#"{"detail":"full"}"#),
        "get_segment_feed",
    );
    array_of(&feed, "events")
        .into_iter()
        .filter(|event| text_of(event, "kind") == kind)
        .collect()
}

fn fell(surface: &mut Surface, beacon: BeaconId) {
    strike_down(surface, DamageTarget::Beacon(beacon));
}

fn fell_unit(surface: &mut Surface, unit: UnitId) {
    strike_down(surface, DamageTarget::Unit(unit));
}

fn strike_down(surface: &mut Surface, target: DamageTarget) {
    let host = surface.host_mut().expect("a hosted match");
    host.file_damage(DamageOrder {
        target,
        amount: Damage::new(i64::from(i32::MAX)).expect("a positive amount"),
        by: SeatId::NEUTRAL,
        source: None,
    })
    .expect("the damage queue took the order");
}

/// Nothing of the enemy's Stake reaches the seat by any of its reads.
fn assert_untold(surface: &mut Surface, token: &Token, when: &str) {
    assert!(
        drawn(surface, token, "beacon", THEM).is_empty(),
        "not drawn, {when}"
    );
    assert_eq!(remembered(surface, token), [], "nor from memory, {when}");
    assert!(enemy_rows(surface, token).is_empty(), "not named, {when}");
    let briefing = result(&call(surface, token, "get_briefing", "{}"), "get_briefing");
    for list in ["known_stakes", "known_guns"] {
        if let Some(Json::Array(rows)) = briefing.get(list) {
            assert!(rows.is_empty(), "not in the briefing's {list}, {when}");
        }
    }
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

/// What a scout sees in the field is its own until it comes home
/// (`sensing.md`, 3.2): not drawn, not named, and what happens there is not in
/// the feed. When it stands at a Stake that speaks for the seat its look is
/// told, and is listed from memory: where the Stake was seen and how long ago.
#[test]
fn a_scouts_sighting_is_not_shown_until_it_reports() {
    let mut ids = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let theirs = enemy_stake(world, FAR, 0);
        let ours = scout(world, FAR - 3, 0);
        steps(world, 1);
        let home = out(world, 0, 0);
        world.send_unit_directly(ours.raw(), home);
        ids = Some((theirs, ours));
    });
    let (theirs, ours) = ids.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    assert!(
        some_sensor_sees(&surface, theirs),
        "the scout sees the Stake"
    );
    assert_untold(&mut surface, &token, "in the Lull");

    begin(&mut surface);
    step(&mut surface, 1);
    assert!(some_sensor_sees(&surface, theirs), "and still does");
    assert_untold(&mut surface, &token, "in the Push, before the report");

    // It walks home, and its look with it.
    let mut walked = 0;
    while !in_the_picture(&surface, theirs) {
        assert_eq!(step(&mut surface, 5), 5, "the scout tells before the end");
        walked += 5;
    }
    assert!(walked > 100, "it walked home before it told: {walked}");
    {
        let world = surface.host().expect("a match").world();
        let row = world.units().row_of(ours).expect("the scout lives").index();
        let [x, y, _] = world.units().positions()[row].map(Fx::floor_voxels);
        let [cx, cy] = column_of_beacon(world, core(world, ME));
        assert!(
            (x - cx).abs().max((y - cy).abs()) <= 32,
            "it told its seat at the core, not on the way: [{x}, {y}]"
        );
    }
    assert!(!told_now(&surface, theirs), "nothing sees the place now");
    assert!(
        drawn(&mut surface, &token, "beacon", THEM).is_empty(),
        "a look told is remembered, not drawn as if it were seen"
    );
    next_lull(&mut surface);
    let column = place_of(&surface, theirs);
    assert_remembered(&mut surface, &token, theirs, column);
}

/// A Survey scout's find is told as it comes home, where nothing sees the place
/// any more, and its line still says where (decisions-log item 357 (3)): the
/// line is itself the word of the look, and the seat's picture holds it.
#[test]
fn a_find_told_on_foot_says_where() {
    let mut theirs = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let home = core(world, ME);
        let row = world.beacons().row_of(home).expect("a core").index();
        world.switch_mandate_directly(row, MandateKind::Survey);
        theirs = Some(enemy_stake(world, FAR, 0));
        scout(world, FAR - 3, 0);
        steps(world, 1);
    });
    let theirs = theirs.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    let mut found = Vec::new();
    while found.is_empty() {
        assert_eq!(step(&mut surface, 10), 10, "the find is told in time");
        found = lines(&mut surface, &token, "enemy_beacon_found");
    }
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(!told_now(&surface, theirs), "nothing sees the place now");
    assert_eq!(at_of(&found[0]), place_of(&surface, theirs), "{found:?}");
}

/// What happens to a contact only a scout sees is not in the feed, and the
/// scout that saw it changes nothing by coming home later: its word is what it
/// saw, and the line had no witness that tells the seat.
#[test]
fn a_loss_only_a_scout_sees_is_not_in_the_feed() {
    let mut theirs = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        theirs = Some(enemy_stake(world, FAR, 0));
        scout(world, FAR - 3, 0);
        steps(world, 1);
    });
    let theirs = theirs.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    assert!(some_sensor_sees(&surface, theirs), "the scout sees it");
    fell(&mut surface, theirs);
    step(&mut surface, 1);
    assert!(
        lines(&mut surface, &token, "beacon_destroyed").is_empty(),
        "no sensor that tells the seat saw it fall"
    );
    let spectator = support::spectator_token(&mut surface, true);
    assert_eq!(
        lines(&mut surface, &spectator, "beacon_destroyed").len(),
        1,
        "it did fall, and a viewer with no fog is told"
    );
}

/// The reader's Stake out in the field, joined to its core by a cable with one
/// voxel dug out, and the enemy's Stake beside it, placed after the cut: what
/// the cut-off Stake sees is news its seat has not had.
struct CutOff {
    ours: BeaconId,
    theirs: BeaconId,
    /// Where the enemy's stands, which its fall takes with it.
    their_column: [i32; 2],
    /// The voxel missing from the cable.
    gap: [i32; 3],
}

/// Where the cut-off Stake stands: past the core's sphere, near enough that a
/// tick lays its cable.
const POST: i32 = 34;

/// Half way there, where its cable is dug out: inside the core's sphere.
const HALF_WAY: i32 = 17;

fn cut_off(surface_ms: i32) -> (Surface, CutOff) {
    cut_off_with(surface_ms, |_, _| {})
}

/// [`cut_off`], with whatever else `also` adds to its opening world.
fn cut_off_with(surface_ms: i32, also: impl FnOnce(&mut World, &CutOff)) -> (Surface, CutOff) {
    let mut scene = None;
    let surface = edited(surface_ms, |world| {
        let home = core(world, ME);
        let at = out(world, POST, 0);
        let ours = world
            .place_beacon_directly(ME, at, MandateKind::Build, PRIORITY_NORMAL)
            .expect("room for a Stake");
        assert!(world.lay_cable_directly(ME, home, ours), "it is laid");
        steps(world, 2);
        assert!(world.is_cable_whole(0), "and whole");
        // Dug out half way.
        let [x, y, _] = out(world, HALF_WAY, 0);
        let (x, y) = (x.floor_voxels(), y.floor_voxels());
        let gap = (0..256)
            .rev()
            .map(|z| [x, y, z])
            .find(|voxel| world.voxels().get(*voxel).and_then(Material::cable_of) == Some(ME))
            .expect("a cable voxel half way");
        world
            .request_voxel_edit(VoxelEdit::Set {
                at: gap,
                material: Material::DIRT,
                by: None,
            })
            .expect("the dig is filed");
        steps(world, 2);
        assert!(!world.is_cable_whole(0), "cut");
        // The enemy's Stake comes after the cut.
        let theirs = enemy_stake(world, POST + 16, 0);
        steps(world, 1);
        let their_column = column_of_beacon(world, theirs);
        let made = CutOff {
            ours,
            theirs,
            their_column,
            gap,
        };
        also(world, &made);
        scene = Some(made);
    });
    (surface, scene.expect("the scene was made"))
}

/// Lay the missing voxel, or dig it out again, and let the tick that reads the
/// network end.
fn set_gap(surface: &mut Surface, scene: &CutOff, whole: bool) {
    surface
        .host_mut()
        .expect("a hosted match")
        .file_voxel_edit(VoxelEdit::Set {
            at: scene.gap,
            material: if whole {
                Material::cable(ME).expect("seat 0 lays cable")
            } else {
                Material::DIRT
            },
            by: None,
        })
        .expect("the edit is filed");
    step(surface, 2);
    let world = surface.host().expect("a match").world();
    assert_eq!(world.is_cable_whole(0), whole, "the network reads it");
}

/// A Stake no cable joins to the core tells its seat nothing (`sensing.md`,
/// 3.1), and a cable that joins it tells the seat all it sees, at once.
#[test]
fn a_cut_off_stakes_sighting_is_shown_once_the_cable_joins() {
    let (mut surface, scene) = cut_off(LONG_PUSH_MS);
    let token = seat_token(&mut surface, 0);
    assert!(
        some_sensor_sees(&surface, scene.theirs),
        "the cut-off Stake sees the enemy's"
    );
    assert_untold(&mut surface, &token, "in the Lull, cut off");
    begin(&mut surface);
    step(&mut surface, 1);
    assert_untold(&mut surface, &token, "in the Push, cut off");

    set_gap(&mut surface, &scene, true);
    let seen = drawn(&mut surface, &token, "beacon", THEM);
    assert_eq!(seen.len(), 1, "drawn once the cable is whole: {seen:?}");
    assert!(seen[0].get("hp").is_some(), "as it stands: {seen:?}");
    assert!(
        in_the_picture(&surface, scene.theirs),
        "and its look is the seat's"
    );

    set_gap(&mut surface, &scene, false);
    assert!(
        drawn(&mut surface, &token, "beacon", THEM).is_empty(),
        "cut again, it is not drawn"
    );

    // What the cut-off Stake sees fall is not in the feed.
    fell(&mut surface, scene.theirs);
    step(&mut surface, 1);
    assert!(
        lines(&mut surface, &token, "beacon_destroyed").is_empty(),
        "its fall had no witness that tells the seat"
    );
    // The next Lull names what was told, and tells no more than that: the
    // Stake has fallen, and nothing that tells the seat saw it.
    let column = scene.their_column;
    next_lull(&mut surface);
    assert_remembered(&mut surface, &token, scene.theirs, column);
}

/// A Push draws the seat's commander and what it sees live, wherever it stands
/// (decisions-log item 360 (4)), by every read: a Stake only the commander
/// sees, out in the field away from every Stake of its seat, is drawn, named
/// and in the feed. One only a scout sees is none of the three. The rule fails
/// here if it counts only the sensors that write to the seat's own picture.
#[test]
fn the_commander_and_what_it_sees_are_drawn_live_in_a_push() {
    let mut ids = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let by_commander = enemy_stake(world, FAR, 0);
        let by_scout = enemy_stake(world, 0, -FAR);
        let commander = world.commander_of(ME).expect("a commander");
        let at = out(world, FAR - 3, 0);
        assert!(world.place_unit_directly(commander, at));
        scout(world, 3, -FAR);
        steps(world, 1);
        ids = Some((by_commander, by_scout));
    });
    let (by_commander, by_scout) = ids.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    for theirs in [by_commander, by_scout] {
        assert!(some_sensor_sees(&surface, theirs), "{theirs:?} is seen");
    }
    assert!(
        !in_the_picture(&surface, by_commander),
        "the commander has not told its look yet, and what it sees is shown"
    );
    let seen = drawn(&mut surface, &token, "beacon", THEM);
    assert_eq!(seen.len(), 1, "one of the two is drawn: {seen:?}");
    let column = place_of(&surface, by_commander);
    assert_eq!(at_of(&seen[0]), column, "the commander's");
    let rows = enemy_rows(&mut surface, &token);
    assert_eq!(rows.len(), 1, "one is named: {rows:?}");
    assert_eq!(at_of(&rows[0]), column, "the commander's");

    fell(&mut surface, by_commander);
    fell(&mut surface, by_scout);
    step(&mut surface, 1);
    let told = lines(&mut surface, &token, "beacon_destroyed");
    assert_eq!(told.len(), 1, "one fall is in the feed: {told:?}");
    assert_eq!(at_of(&told[0]), column, "the one the commander saw");
}

/// The seat's own things are always drawn (decisions-log items 351 (4) and 361
/// (3)). In a Push, a scout in the field and a Stake no cable joins are drawn
/// at their last reports, with the age and without their state (`sense2-push`;
/// `tests/push_view.rs` holds that rule); in the Lull after it both are drawn
/// as they stand. A wall is its owner's wherever it stands, in both. The wall
/// is built after the view is attached, where nothing that tells the seat sees
/// its column, so only the owner rule draws it.
#[test]
fn the_seats_own_field_unit_and_cut_off_stake_are_drawn() {
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let at = out(world, FAR, 0);
        world
            .place_beacon_directly(ME, at, MandateKind::Build, PRIORITY_NORMAL)
            .expect("room for a Stake");
        scout(world, 0, -FAR);
        steps(world, 1);
    });
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    let (wall_at, wall) = wall_by_the_post(&mut surface);
    {
        let world = surface.host().expect("a match").world();
        assert_eq!(
            world.voxels().get(wall_at),
            Some(wall),
            "the wall stands in the world"
        );
        assert!(
            !world.told_by(ME, Target::place(out(world, FAR, 0))),
            "nothing that tells the seat sees the post"
        );
        assert_eq!(
            world.told_ground_shown_from(ME, wall_at[0], wall_at[1]),
            None,
            "nor the wall's column"
        );
    }
    let stakes = drawn(&mut surface, &token, "beacon", ME);
    assert_eq!(stakes.len(), 2, "the core and the cut-off post: {stakes:?}");
    let reported = |entities: &[Json]| -> Vec<bool> {
        entities
            .iter()
            .map(|entity| {
                assert_eq!(
                    entity.get("hp").is_none(),
                    entity.get("last_report_age_ms").is_some(),
                    "its hit points, or the age of its last report: {entity:?}"
                );
                entity.get("hp").is_none()
            })
            .collect()
    };
    assert_eq!(
        reported(&stakes),
        [false, true],
        "the post is at its last report: {stakes:?}"
    );
    let scouts = |surface: &mut Surface| -> Vec<Json> {
        drawn(surface, &token, "unit", ME)
            .into_iter()
            .filter(|unit| text_of(unit, "subtype") == "scout")
            .collect()
    };
    assert_eq!(
        reported(&scouts(&mut surface)),
        [true],
        "and so is the scout in the field"
    );
    assert_eq!(
        voxel_shown(&mut surface, &token, wall_at),
        Some(wall.raw()),
        "its own wall is drawn as it stands"
    );

    next_lull(&mut surface);
    {
        let world = surface.host().expect("a match").world();
        assert_eq!(world.voxels().get(wall_at), Some(wall), "it still stands");
        assert_eq!(
            world.told_ground_shown_from(ME, wall_at[0], wall_at[1]),
            None,
            "and nothing that tells the seat sees it"
        );
    }
    let stakes = drawn(&mut surface, &token, "beacon", ME);
    assert_eq!(
        reported(&stakes),
        [false, false],
        "a Lull knows them as they stand: {stakes:?}"
    );
    assert_eq!(reported(&scouts(&mut surface)), [false]);
    assert_eq!(
        voxel_shown(&mut surface, &token, wall_at),
        Some(wall.raw()),
        "in the Lull it is drawn as it stands"
    );
}

/// A wall voxel of the reader's, built by the Stake [`FAR`] out: where, and
/// what it is made of.
fn wall_by_the_post(surface: &mut Surface) -> ([i32; 3], Material) {
    let world = surface.host().expect("a match").world();
    let [x, y, _] = out(world, FAR + 4, 2).map(Fx::floor_voxels);
    let z = world
        .voxels()
        .top_solid_z(x, y)
        .expect("ground by the post")
        + 1;
    let (at, material) = (
        [x, y, z],
        Material::wall(ME, false).expect("seat 0 builds walls"),
    );
    surface
        .host_mut()
        .expect("a hosted match")
        .file_voxel_edit(VoxelEdit::Set {
            at,
            material,
            by: Some(ME),
        })
        .expect("the wall is filed");
    step(surface, 2);
    (at, material)
}

/// The material the seat's keyframe draws at `at`.
fn voxel_shown(surface: &mut Surface, token: &Token, at: [i32; 3]) -> Option<u8> {
    let pages = view_pages(surface, token, "");
    voxel_in(&pages, at)
}

fn voxel_in(pages: &[Json], at: [i32; 3]) -> Option<u8> {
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
}

/// In a Lull a seat knows what its commander has seen, still in the field or
/// not (decisions-log item 351 (3)): a Stake it saw, and walked out of sight
/// of, is listed from memory once the Push has closed, though it told nobody
/// in the Push. What a scout in the field saw waits for its report, Lull or no
/// Lull.
#[test]
fn a_lull_shows_what_the_commander_saw() {
    /// Long enough for the commander to walk out of sight of the Stake, and
    /// too short for it to reach its core.
    const PUSH_MS: i32 = 10_000;
    let mut ids = None;
    let mut surface = edited(PUSH_MS, |world| {
        let by_commander = enemy_stake(world, FAR + 20, 0);
        let by_scout = enemy_stake(world, 0, -FAR);
        let commander = world.commander_of(ME).expect("a commander");
        let near = out(world, FAR + 17, 0);
        assert!(world.place_unit_directly(commander, near));
        scout(world, 3, -FAR);
        steps(world, 1);
        ids = Some((by_commander, by_scout));
    });
    let (by_commander, by_scout) = ids.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    assert!(told_now(&surface, by_commander), "the commander sees it");
    step(&mut surface, 195);
    assert!(!some_sensor_sees(&surface, by_commander), "it walked away");
    for theirs in [by_commander, by_scout] {
        assert!(
            !in_the_picture(&surface, theirs),
            "in the Push the seat's own picture has neither"
        );
    }

    next_lull(&mut surface);
    assert!(
        !told_now(&surface, by_commander),
        "it is nowhere near: this is memory"
    );
    assert!(
        !in_the_picture(&surface, by_scout),
        "the scout's look waits"
    );
    let column = place_of(&surface, by_commander);
    assert_remembered(&mut surface, &token, by_commander, column);
}

/// In a Lull the seat's commander still tells its seat what it sees, wherever
/// it stands (decisions-log items 351 (3) and 360 (4)): a Stake it stands by
/// out in the field at the Lull's opening is drawn as it stands, with its hit
/// points, and not from memory. The rule fails here too if it counts only the
/// sensors that write to the seat's own picture.
#[test]
fn a_lull_draws_what_the_commander_sees_there() {
    /// Too short for the commander to walk out of sight of the Stake.
    const PUSH_MS: i32 = 1_000;
    let mut theirs = None;
    let mut surface = edited(PUSH_MS, |world| {
        theirs = Some(enemy_stake(world, FAR + 3, 0));
        let commander = world.commander_of(ME).expect("a commander");
        let at = out(world, FAR, 0);
        assert!(world.place_unit_directly(commander, at));
        steps(world, 1);
    });
    let theirs = theirs.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    next_lull(&mut surface);
    assert!(told_now(&surface, theirs), "the commander still sees it");
    let seen = drawn(&mut surface, &token, "beacon", THEM);
    assert_eq!(seen.len(), 1, "it is drawn in the Lull: {seen:?}");
    assert_eq!(
        at_of(&seen[0]),
        place_of(&surface, theirs),
        "where it stands"
    );
    assert!(seen[0].get("hp").is_some(), "as it stands: {seen:?}");
}

/// Once the core falls, the oldest standing Stake's group speaks for the seat
/// (decisions-log item 351 (1)), and the told rule follows it: what a Stake of
/// that group sees, cabled to it and never to the core, is drawn at once and
/// named at the next Lull, and what a Stake no cable joins to it sees is
/// neither.
#[test]
fn the_group_that_speaks_once_the_core_falls_tells_the_seat() {
    let mut ids = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let place = |world: &mut World, d: i32, aside: i32| {
            let at = out(world, d, aside);
            world
                .place_beacon_directly(ME, at, MandateKind::Build, PRIORITY_NORMAL)
                .expect("room for a Stake")
        };
        let oldest = place(world, POST, 0);
        let far = place(world, FAR + 26, 0);
        // A Stake no cable joins to anything.
        place(world, FAR, -FAR);
        assert!(world.lay_cable_directly(ME, oldest, far), "it is laid");
        let by_far = enemy_stake(world, FAR + 36, 0);
        let by_alone = enemy_stake(world, FAR + 8, -FAR);
        steps(world, 2);
        ids = Some((by_far, by_alone));
    });
    let (by_far, by_alone) = ids.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    for theirs in [by_far, by_alone] {
        assert!(some_sensor_sees(&surface, theirs), "{theirs:?} is seen");
    }
    begin(&mut surface);
    step(&mut surface, 1);
    assert_untold(&mut surface, &token, "while the core stands");

    let home = core(surface.host().expect("a match").world(), ME);
    fell(&mut surface, home);
    step(&mut surface, 2);
    {
        let world = surface.host().expect("a match").world();
        let hp = world
            .beacons()
            .row_of(home)
            .ok()
            .and_then(|row| world.beacons().hit_points().get(row.index()).copied());
        assert!(hp.is_none_or(|hp| hp.raw() == 0), "the core has fallen");
    }
    assert!(told_now(&surface, by_far), "the oldest Stake's group tells");
    assert!(!told_now(&surface, by_alone), "a Stake on its own does not");
    let column = place_of(&surface, by_far);
    let seen = drawn(&mut surface, &token, "beacon", THEM);
    assert_eq!(seen.len(), 1, "one of the two is drawn: {seen:?}");
    assert_eq!(at_of(&seen[0]), column, "the one the group sees");
    // A Stake first met in the Push is given its name in the next Lull.
    next_lull(&mut surface);
    assert!(!told_now(&surface, by_alone), "nor in the Lull");
    let rows = enemy_rows(&mut surface, &token);
    assert_eq!(rows.len(), 1, "one is named: {rows:?}");
    assert_eq!(at_of(&rows[0]), column, "the one the group sees");
    assert!(rows[0].get("hp").is_some(), "as it stands: {rows:?}");
}

/// The ground a Stake sees is the seat's while a cable joins it: a hole dug by
/// a cut-off Stake is not drawn, a join sends it, and after a cut it stays as it
/// was told (M7's `sense2-ground`) while nothing further is. This holds what the key is for, end to
/// end, and not the key: a cut or a join is a voxel write, the network reads
/// it in the tick that lands it, and any write recomputes every modified chunk
/// for the viewer (`ViewFeed::refresh`), so a key that walked every sensor of
/// the seat passes here too. `crates/gateway/src/surface.rs`'s
/// `the_sight_key_walks_only_the_sensors_that_tell` holds the key itself: a
/// scout in the field and a cut-off Stake leave it as it was, a join moves it
/// and a cut moves it back.
#[test]
fn sight_key_moves_on_a_cut_and_on_a_join() {
    let (mut surface, scene) = cut_off(LONG_PUSH_MS);
    let token = seat_token(&mut surface, 0);
    // A column by the post, level with the four beside it, whose ground it
    // sees: with the top voxel gone the line to it is the one it was.
    let world = surface.host().expect("a match").world();
    let [px, py] = column_of_beacon(world, scene.ours);
    let top = |x: i32, y: i32| world.voxels().top_solid_z(x, y);
    let hole = (-8..=8)
        .flat_map(|dx| (-8..=8).map(move |dy| [px + dx, py + dy]))
        .filter(|[x, y]| [*x, *y] != [px, py])
        .filter(|[x, y]| {
            [[1, 0], [-1, 0], [0, 1], [0, -1]]
                .into_iter()
                .all(|[dx, dy]| top(x + dx, y + dy) == top(*x, *y))
        })
        .filter(|[x, y]| world.ground_shown_from(ME, *x, *y).is_some())
        .find_map(|[x, y]| Some([x, y, top(x, y)?]))
        .expect("level ground the post sees");
    let made = world.voxels().get(hole).expect("on the map").raw();
    support::erase(&mut surface, hole);
    begin(&mut surface);
    step(&mut surface, 2);
    let (_, mut cursor) = view(&mut surface, &token, "");
    {
        let world = surface.host().expect("a match").world();
        assert_eq!(world.voxels().get(hole), Some(Material::AIR), "it is dug");
        assert!(
            world
                .ground_shown_from(ME, hole[0], hole[1])
                .is_some_and(|floor| floor <= hole[2]),
            "the post sees into it"
        );
    }
    assert_eq!(
        voxel_shown(&mut surface, &token, hole),
        Some(made),
        "a hole only a cut-off Stake sees is not drawn"
    );

    set_gap(&mut surface, &scene, true);
    let pages = view_pages(&mut surface, &token, &cursor);
    assert_eq!(
        voxel_in(&pages, hole),
        Some(Material::AIR.raw()),
        "a join sends the ground by the post"
    );
    cursor = text_of(pages.last().expect("a page"), "next_cursor");
    // Its sensors look at the ground once a decision interval.
    step(&mut surface, 10);

    set_gap(&mut surface, &scene, false);
    let deeper = [hole[0], hole[1], hole[2] - 1];
    support::erase(&mut surface, deeper);
    step(&mut surface, 10);
    {
        let world = surface.host().expect("a match").world();
        assert_eq!(world.voxels().get(deeper), Some(Material::AIR), "deeper");
        assert!(
            world.ground_shown_from(ME, hole[0], hole[1]).is_some(),
            "the post sees into it still"
        );
    }
    let pages = view_pages(&mut surface, &token, &cursor);
    assert_ne!(voxel_in(&pages, hole), Some(made), "the hole stays");
    assert_eq!(
        voxel_shown(&mut surface, &token, hole),
        Some(Material::AIR.raw()),
        "as it was told"
    );
    assert_ne!(
        voxel_shown(&mut surface, &token, deeper),
        Some(Material::AIR.raw()),
        "and what a cut-off Stake sees after the cut is not drawn"
    );
}

// ---------------------------------------------------------------------------
// The two times, the word, and what is still out (`sense2-wire`)
// ---------------------------------------------------------------------------

fn briefing(surface: &mut Surface, token: &Token) -> GetBriefingResponse {
    let answer = result(&call(surface, token, "get_briefing", "{}"), "get_briefing");
    pharmakos_proto::json::decode_json(&support::canonical_answer(
        "gp.api.v1.GetBriefingResponse",
        &answer,
    ))
    .expect("the schema's own message")
}

/// The seat's one row of another seat's Stake.
fn enemy_row(surface: &mut Surface, token: &Token) -> BeaconSummary {
    let answer = result(&call(surface, token, "list_beacons", "{}"), "list_beacons");
    let listed: ListBeaconsResponse = pharmakos_proto::json::decode_json(
        &support::canonical_answer("gp.api.v1.ListBeaconsResponse", &answer),
    )
    .expect("the schema's own message");
    let mut rows = listed
        .beacons
        .into_iter()
        .filter(|row| row.beacon_id.starts_with("e_"));
    let row = rows.next().expect("one Stake is known");
    assert_eq!(rows.next(), None, "and one alone");
    row
}

/// What the seat is told in words of its one known Stake.
fn stake_words(surface: &mut Surface, token: &Token) -> String {
    let row = enemy_row(surface, token);
    let answer = call(
        surface,
        token,
        "get_beacon",
        &format!("{{\"beacon_id\":\"{}\"}}", row.beacon_id),
    );
    text_of(&result(&answer, "get_beacon"), "prose")
}

/// The seat's own look at an asset, and the tick it is asked on.
fn look_at(surface: &Surface, asset: AssetId) -> (pharmakos_sim::picture::Look, u32) {
    let world = surface.host().expect("a match").world();
    let table = world.sightings();
    let slot = table.slot_of(ME, asset.raw()).expect("in the picture");
    (table.look(slot).expect("its look"), world.tick().raw())
}

/// Game milliseconds between two ticks, as the wire holds them.
fn ms_between(now: u32, then: u32) -> i32 {
    i32::try_from((now - then) * 50).expect("an age")
}

/// Item 337 (2) and `sensing.md`, section 7: what a scout carried home is told
/// with two ages wherever the seat reads it, how long ago it was seen and how
/// long ago the seat was told, by the Stake's row, the briefing's Stakes and
/// its guns alike; and nothing the scout saw itself is unconfirmed.
#[test]
fn what_a_scout_carried_home_is_told_with_both_its_ages() {
    let mut ids = None;
    let mut surface = edited(LONG_PUSH_MS, |world| {
        let theirs = enemy_stake(world, FAR, 0);
        world.set_common(
            theirs,
            Common {
                roe: HOLD_FIRE,
                retreat_hp_pct: 0,
            },
        );
        let at = out(world, FAR, 4);
        let gun = world
            .raise_structure(THEM, theirs, StructureKind::Sentry, at)
            .expect("room for a gun");
        let ours = scout(world, FAR - 3, 0);
        steps(world, 1);
        let home = out(world, 0, 0);
        world.send_unit_directly(ours.raw(), home);
        ids = Some((theirs, gun));
    });
    let (theirs, gun) = ids.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    while !in_the_picture(&surface, theirs) {
        assert_eq!(step(&mut surface, 5), 5, "the scout tells before the end");
    }
    next_lull(&mut surface);

    let stake = AssetId::of_beacon(theirs).expect("an id");
    let (look, now) = look_at(&surface, stake);
    assert!(look.told > look.seen, "told later than it was seen");
    let (seen, told) = (ms_between(now, look.seen), ms_between(now, look.told));
    let row = enemy_row(&mut surface, &token);
    assert_eq!(
        (row.sighting_age_ms, row.told_age_ms, row.unconfirmed),
        (Some(seen), Some(told), false)
    );
    let words = stake_words(&mut surface, &token);
    assert!(
        words.contains(" ago, reported ") && !words.contains("unconfirmed"),
        "{words}"
    );
    let told_all = briefing(&mut surface, &token);
    let [known] = told_all.known_stakes.as_slice() else {
        panic!("one Stake: {:?}", told_all.known_stakes);
    };
    assert_eq!(
        (known.sighting_age_ms, known.told_age_ms, known.unconfirmed),
        (seen, Some(told), false)
    );
    let [sentry] = told_all.known_guns.as_slice() else {
        panic!("one gun: {:?}", told_all.known_guns);
    };
    let (look, now) = look_at(&surface, AssetId::of_structure(gun).expect("an id"));
    assert_eq!(
        (
            sentry.sighting_age_ms,
            sentry.told_age_ms,
            sentry.unconfirmed
        ),
        (
            ms_between(now, look.seen),
            Some(ms_between(now, look.told)),
            false
        )
    );
}

/// Item 337 (2) and `sensing.md`, section 3.3: what a Stake below Vouched sees
/// is told as unconfirmed, while it sees it and from memory after; and a look
/// told as it was seen is told one age, not two.
#[test]
fn what_a_raw_stake_sees_is_told_as_unconfirmed() {
    let (mut surface, scene) = cut_off(LONG_PUSH_MS);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    set_gap(&mut surface, &scene, true);
    next_lull(&mut surface);
    let live = enemy_row(&mut surface, &token);
    assert_eq!(
        (live.sighting_age_ms, live.told_age_ms, live.unconfirmed),
        (Some(0), None, true),
        "in sight, by a raw Stake alone"
    );
    let words = stake_words(&mut surface, &token);
    assert!(words.contains("That look is unconfirmed"), "{words}");

    begin(&mut surface);
    set_gap(&mut surface, &scene, false);
    next_lull(&mut surface);
    let asset = AssetId::of_beacon(scene.theirs).expect("an id");
    let (look, now) = look_at(&surface, asset);
    assert_eq!((look.seen, look.trusted()), (look.told, None));
    let row = enemy_row(&mut surface, &token);
    assert_eq!(
        (row.sighting_age_ms, row.told_age_ms, row.unconfirmed),
        (Some(ms_between(now, look.seen)), None, true),
        "from memory"
    );
    let words = stake_words(&mut surface, &token);
    assert!(
        words.contains("That look is unconfirmed") && !words.contains("reported"),
        "{words}"
    );
    let stakes = briefing(&mut surface, &token).known_stakes;
    let [known] = stakes.as_slice() else {
        panic!("one Stake: {stakes:?}");
    };
    assert_eq!((known.told_age_ms, known.unconfirmed), (None, true));
}

/// Decided here (`sensing.md`, section 3.3 keeps a trusted look beside a newer
/// unconfirmed one): a row tells the newer look, by its own ages and as
/// unconfirmed, and says nothing of the trusted one under it.
#[test]
fn a_trusted_look_under_a_newer_unconfirmed_one_is_not_what_the_row_tells() {
    let (mut surface, scene) = cut_off_with(LONG_PUSH_MS, |world, scene| {
        // Homed to the core, so it walks out of sight of the Stake once it
        // has told.
        let ours = scout(world, POST + 13, 0);
        let post = out(world, POST, 1);
        world.send_unit_directly(ours.raw(), post);
        assert_eq!(column_of_beacon(world, scene.theirs), scene.their_column);
    });
    let token = seat_token(&mut surface, 0);
    let asset = AssetId::of_beacon(scene.theirs).expect("an id");
    begin(&mut surface);
    set_gap(&mut surface, &scene, true);
    let mut played = 0;
    let look = loop {
        assert_eq!(step(&mut surface, 1), 1, "within the Push");
        played += 1;
        assert!(played < 1_000, "the scout has told and gone");
        let (look, _) = look_at(&surface, asset);
        if look.is_unconfirmed() && look.trusted().is_some() {
            break look;
        }
    };
    let trusted = look.trusted().expect("kept");
    assert!(trusted.seen < look.seen, "older than the look above it");
    next_lull(&mut surface);
    let row = enemy_row(&mut surface, &token);
    assert_eq!((row.sighting_age_ms, row.unconfirmed), (Some(0), true));

    begin(&mut surface);
    set_gap(&mut surface, &scene, false);
    next_lull(&mut surface);
    let (look, now) = look_at(&surface, asset);
    assert!(look.is_unconfirmed() && look.trusted().is_some());
    let row = enemy_row(&mut surface, &token);
    assert_eq!(
        (row.sighting_age_ms, row.unconfirmed),
        (Some(ms_between(now, look.seen)), true),
        "the newer look's age, not the trusted one's"
    );
}

/// Item 360 (4) and `sensing.md`, section 3.3: what the commander sees is
/// shown as it sees it, and what a unit saw itself is confirmed; so a Stake it
/// has in sight is not told as unconfirmed, though all the seat's picture yet
/// holds of it is a raw Stake's look.
#[test]
fn what_the_commander_has_in_sight_is_not_told_as_unconfirmed() {
    // Joined for a while in a Push, the raw post tells its look; then it is
    // cut off, and the next Push finds the commander by the enemy's Stake.
    let (mut before, scene) = cut_off(PUSH_MS);
    begin(&mut before);
    set_gap(&mut before, &scene, true);
    set_gap(&mut before, &scene, false);
    next_lull(&mut before);
    let mut surface = support::edited_from(&before, PUSH_MS, |world| {
        let commander = world.commander_of(ME).expect("a commander");
        let at = out(world, POST + 13, 0);
        assert!(world.place_unit_directly(commander, at));
    });
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    let asset = AssetId::of_beacon(scene.theirs).expect("an id");
    let (look, now) = look_at(&surface, asset);
    assert!(
        look.is_unconfirmed() && look.seen < now,
        "the picture holds the raw post's look: {look:?}"
    );
    let row = enemy_row(&mut surface, &token);
    assert_eq!((row.sighting_age_ms, row.unconfirmed), (Some(0), false));
}

/// A match whose core of the reader's surveys, with a scout of its out by the
/// enemy's Stake `d` out.
fn a_find(d: i32) -> Surface {
    edited(LONG_PUSH_MS, |world| {
        let home = core(world, ME);
        let row = world.beacons().row_of(home).expect("a core").index();
        world.switch_mandate_directly(row, MandateKind::Survey);
        enemy_stake(world, d, 0);
        scout(world, d - 3, 0);
        steps(world, 1);
    })
}

/// Play the Push out, into its recap.
fn to_the_recap(surface: &mut Surface) {
    while let Some(report) = surface.step().expect("a tick") {
        if report.segment_ended {
            break;
        }
    }
}

/// The segment's feed as the schema's own message.
fn whole_feed(surface: &mut Surface, token: &Token) -> GetSegmentFeedResponse {
    let answer = result(
        &call(
            surface,
            token,
            "get_segment_feed",
            r#"{"detail":"full","limit":256}"#,
        ),
        "get_segment_feed",
    );
    pharmakos_proto::json::decode_json(&support::canonical_answer(
        "gp.api.v1.GetSegmentFeedResponse",
        &answer,
    ))
    .expect("the schema's own message")
}

/// What the recap says of the find a feed line tells late.
fn recap_line(line: &pharmakos_proto::gp::api::v1::Event) -> String {
    use pharmakos_sim::math::quantity::Ms;
    let at = line.at.as_ref().expect("a find says where");
    pharmakos_gateway::strings::recap_found_late(
        pharmakos_gateway::strings::ReportTimes {
            told: Ms::new(line.at_ms),
            seen: Ms::new(line.seen_ms.expect("told later than it was seen")),
            several: false,
        },
        Some([at.x, at.y, at.z]),
    )
}

/// Item 359 (1) and `sensing.md`, sections 3.2 and 7: a find carried home is
/// one feed line with both its times, and the recap tells it by the telling,
/// in the one wording both use.
#[test]
fn a_late_find_is_told_with_both_its_times_in_the_feed_and_the_recap() {
    let mut surface = a_find(FAR);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    to_the_recap(&mut surface);
    let feed = whole_feed(&mut surface, &token);
    let found: Vec<_> = feed
        .events
        .iter()
        .filter(|event| event.kind == "enemy_beacon_found")
        .collect();
    let [line] = found.as_slice() else {
        panic!("one find: {found:?}");
    };
    let seen = line.seen_ms.expect("told later than it was seen");
    assert!(seen < line.at_ms, "{line:?}");
    assert!(
        feed.events
            .iter()
            .all(|event| event.seen_ms.is_none_or(|seen| seen < event.at_ms)),
        "a line told as it was seen has no second time"
    );
    let times =
        pharmakos_gateway::strings::reported_times(pharmakos_gateway::strings::ReportTimes {
            told: pharmakos_sim::math::quantity::Ms::new(line.at_ms),
            seen: pharmakos_sim::math::quantity::Ms::new(seen),
            several: false,
        });
    assert!(line.text.ends_with(&format!("{times}.")), "{line:?}");

    let recap = call(&mut surface, &token, "get_recap", "{}");
    let prose = text_of(&result(&recap, "get_recap"), "prose");
    assert!(prose.contains(&recap_line(line)), "{prose}");
    // The other seat is told nothing of it.
    let theirs = seat_token(&mut surface, 1);
    let other = call(&mut surface, &theirs, "get_recap", "{}");
    assert!(!text_of(&result(&other, "get_recap"), "prose").contains("Reported at"));
    support::write_golden("recap_late_report", &pharmakos_gateway::rpc::render(&recap));
}

/// `sensing.md`, section 7: both times are said where they differ. A scout that
/// still sees the Stake as it comes near home tells its look a few ticks after
/// it took it: the line's data keeps both times, and neither the feed nor the
/// recap gives one time twice in words.
#[test]
fn a_find_told_within_the_second_it_was_seen_gives_no_time_twice() {
    let mut surface = a_find(52);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    to_the_recap(&mut surface);
    let feed = whole_feed(&mut surface, &token);
    let line = feed
        .events
        .iter()
        .find(|event| event.kind == "enemy_beacon_found")
        .expect("the find's line");
    let seen = line.seen_ms.expect("told later than it was seen");
    assert!(
        seen < line.at_ms && seen.div_euclid(1_000) == line.at_ms.div_euclid(1_000),
        "both in one second: {line:?}"
    );
    assert_eq!(line.text, "A Survey scout of seat 0 found an enemy beacon.");
    let recap = call(&mut surface, &token, "get_recap", "{}");
    let prose = text_of(&result(&recap, "get_recap"), "prose");
    assert!(
        prose.contains(&recap_line(line)) && !prose.contains(", seen at"),
        "{prose}"
    );
}

/// Item 351 (3) and `sensing.md`, section 3.2: a commander standing by a
/// cut-off Stake tells what that Stake's group knows as the Push closes, on the
/// closing tick and after the segment's end. Those reports are late too: their
/// lines hold both times, the recap that ended with the segment lists them, and
/// the Lull's save gives both back.
#[test]
fn what_a_commander_tells_as_the_push_closes_is_in_that_pushs_recap() {
    use pharmakos_gateway::host::{Host, Settings};
    use pharmakos_gateway::save::Continuation;
    const SHORT_PUSH_MS: i32 = 5_000;
    let (mut surface, scene) = cut_off_with(SHORT_PUSH_MS, |world, _| {
        let commander = world.commander_of(ME).expect("a commander");
        let at = out(world, POST, 1);
        assert!(world.place_unit_directly(commander, at));
    });
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    to_the_recap(&mut surface);

    let feed = whole_feed(&mut surface, &token);
    let late: Vec<_> = feed
        .events
        .iter()
        .filter(|event| event.seen_ms.is_some())
        .collect();
    assert!(
        late.iter().any(|line| {
            line.at
                .as_ref()
                .is_some_and(|at| [at.x, at.y] == scene.their_column)
        }),
        "the Stake the post sees: {late:?}"
    );
    let ended = feed
        .events
        .iter()
        .position(|event| event.kind == "segment_ended")
        .expect("the segment's end");
    for line in &late {
        assert_eq!(
            (line.kind.as_str(), line.at_ms),
            ("enemy_beacon_found", SHORT_PUSH_MS)
        );
    }
    assert!(
        feed.events
            .iter()
            .skip(ended)
            .filter(|event| event.seen_ms.is_some())
            .count()
            == late.len(),
        "each is told after the segment's end: {:?}",
        feed.events
    );
    let listed = late
        .iter()
        .map(|line| recap_line(line))
        .collect::<Vec<String>>()
        .join(" ");
    let recap = |surface: &mut Surface, token: &Token| {
        text_of(
            &result(&call(surface, token, "get_recap", "{}"), "get_recap"),
            "prose",
        )
    };
    let prose = recap(&mut surface, &token);
    assert!(prose.contains(&listed), "{prose}");

    // And the next Lull, saved and resumed, says the same.
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    let shown = whole_feed(&mut surface, &token).events;
    assert_eq!(
        shown.iter().filter(|line| line.seen_ms.is_some()).count(),
        late.len(),
        "the Lull shows the same reports: {shown:?}"
    );
    let saved = surface.lull_save().expect("its Lull saves");
    let host = Host::open_from(
        &support::rules_json(),
        support::SEED,
        2,
        &Settings {
            segment_lengths_ms: vec![SHORT_PUSH_MS],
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
    .expect("it resumes");
    let again = seat_token(&mut resumed, 0);
    assert_eq!(whole_feed(&mut resumed, &again).events, shown);
    assert!(recap(&mut resumed, &again).contains(&listed));
}

/// The seat's last report of a unit.
fn last_report(surface: &Surface, unit: UnitId) -> pharmakos_sim::reports::LastReport {
    let world = surface.host().expect("a match").world();
    *world.last_reports().of(unit).expect("a row")
}

/// A scout of the reader's homed to its cut-off Stake, `d` out.
fn scout_of_the_post(world: &mut World, scene: &CutOff, d: i32) -> UnitId {
    let at = out(world, d, 0);
    world
        .field_unit(ME, scene.ours, UnitKind::Scout, at)
        .expect("room for a scout")
}

/// Item 359 (1): a scout is out from the tick it left its seat's Stakes, and
/// not from when it was last given a list. This one leaves the core for its
/// home, a Stake no cable joins, and stands there, where the two hand each
/// other what they hold; its trip goes on, and the briefing says so. The cable
/// joined, it is in touch and is not told as out.
#[test]
fn units_out_counts_a_scout_by_its_trip_not_its_list() {
    let mut ours = None;
    let (mut surface, scene) = cut_off_with(PUSH_MS, |world, scene| {
        ours = Some(scout_of_the_post(world, scene, 1));
    });
    let ours = ours.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    assert!(
        briefing(&mut surface, &token).units_out.is_empty(),
        "none is out before the first Push"
    );
    begin(&mut surface);
    let (mut left, mut arrived) = (None, None);
    loop {
        let report = surface.step().expect("a tick").expect("within the Push");
        let world = surface.host().expect("a match").world();
        let now = world.tick().raw();
        if last_report(&surface, ours).left == now {
            left = Some(now);
        }
        let row = world.units().row_of(ours).expect("it lives").index();
        let [x, y, _] = world.units().positions()[row].map(Fx::floor_voxels);
        let [px, py] = column_of_beacon(world, scene.ours);
        if arrived.is_none() && (x - px).abs().max((y - py).abs()) <= 4 {
            arrived = Some(now);
        }
        if report.segment_ended {
            break;
        }
        assert!(
            briefing_words(&mut surface, &token)
                .get("units_out")
                .is_none(),
            "told in a Lull only"
        );
    }
    let left = left.expect("it was in touch at the core");
    let arrived = arrived.expect("it came to its home");
    assert!(left + 20 < arrived, "it left {left} and came {arrived}");
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");

    let now = surface.host().expect("a match").world().tick().raw();
    let told = briefing(&mut surface, &token);
    let gone = ms_between(now, left);
    assert_eq!(
        told.units_out,
        vec![UnitsOut {
            beacon_id: "b_01".to_owned(),
            subtype: "scout".to_owned(),
            count: 1,
            longest_out_ms: gone,
        }]
    );
    assert!(
        gone > ms_between(now, arrived),
        "since it left the core, not since it came to its home"
    );
    assert!(
        told.prose
            .contains("Still out, their news not in yet: 1 scout of b_01, gone "),
        "{}",
        told.prose
    );
    let theirs = seat_token(&mut surface, 1);
    assert!(
        briefing(&mut surface, &theirs).units_out.is_empty(),
        "the other seat is told nothing of it"
    );

    begin(&mut surface);
    set_gap(&mut surface, &scene, true);
    next_lull(&mut surface);
    let told = briefing(&mut surface, &token);
    assert_eq!(told.units_out, Vec::new(), "its Stake speaks for the seat");
    assert!(!told.prose.contains("Still out"), "{}", told.prose);
}

/// The briefing as the wire writes it.
fn briefing_words(surface: &mut Surface, token: &Token) -> Json {
    result(&call(surface, token, "get_briefing", "{}"), "get_briefing")
}

/// Units of one home and kind are one row, by the first of them to leave; and a
/// unit that fell out of touch is told as nothing: no row in the Push it fell
/// in, and in the Lull, where a seat knows its own units (item 351 (4)), only
/// the ones that live are counted.
#[test]
fn a_unit_lost_out_of_touch_is_never_told_by_what_is_out() {
    let mut units = None;
    let (mut surface, _) = cut_off_with(PUSH_MS, |world, scene| {
        // One out at the post as the Push opens, and one that leaves the core
        // for it in the Push.
        units = Some((
            scout_of_the_post(world, scene, POST),
            scout_of_the_post(world, scene, 1),
        ));
    });
    let (first, second) = units.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    next_lull(&mut surface);
    let (older, younger) = (
        last_report(&surface, first).left,
        last_report(&surface, second).left,
    );
    assert!(older < younger, "the first left first");
    let now = surface.host().expect("a match").world().tick().raw();
    let row = |count: u32, longest_out_ms: i32| UnitsOut {
        beacon_id: "b_01".to_owned(),
        subtype: "scout".to_owned(),
        count,
        longest_out_ms,
    };
    // The post's own drones are out too, and are rows of their own.
    let scouts = |told: GetBriefingResponse| -> Vec<UnitsOut> {
        let mut rows = told.units_out;
        rows.retain(|row| row.subtype == "scout");
        rows
    };
    assert_eq!(
        scouts(briefing(&mut surface, &token)),
        vec![row(2, ms_between(now, older))]
    );

    begin(&mut surface);
    step(&mut surface, 1);
    surface
        .host_mut()
        .expect("a hosted match")
        .file_damage(DamageOrder {
            target: DamageTarget::Unit(first),
            amount: Damage::new(i64::from(i32::MAX)).expect("a positive amount"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .expect("the damage queue took the order");
    step(&mut surface, 1);
    assert!(last_report(&surface, first).lost, "it fell, out of touch");
    let words = briefing_words(&mut surface, &token);
    assert!(words.get("units_out").is_none(), "nothing in the Push");
    assert!(!text_of(&words, "prose").contains("Still out"));
    next_lull(&mut surface);
    assert!(last_report(&surface, first).lost, "its row is still held");
    let now = surface.host().expect("a match").world().tick().raw();
    let told = briefing(&mut surface, &token);
    assert!(
        told.prose.contains("1 scout of b_01, gone ") && !told.prose.contains("lost"),
        "{}",
        told.prose
    );
    assert_eq!(scouts(told), vec![row(1, ms_between(now, younger))]);
}

// ---------------------------------------------------------------------------
// What the view tells from memory (`sense2-seen`)
// ---------------------------------------------------------------------------

/// Every row of the view's `remembered`, over every page of one listing.
fn remembered_rows(surface: &mut Surface, token: &Token) -> Vec<Json> {
    view_pages(surface, token, "")
        .iter()
        .filter_map(|page| page.get("remembered").cloned())
        .flat_map(|rows| match rows {
            Json::Array(rows) => rows,
            other => panic!("a list: {other:?}"),
        })
        .collect()
}

/// [`remembered_rows`] as the schema's own message.
fn remembered(surface: &mut Surface, token: &Token) -> Vec<RememberedContact> {
    remembered_rows(surface, token)
        .iter()
        .map(|row| {
            pharmakos_proto::json::decode_json(&support::canonical_answer(
                "gp.api.v1.RememberedContact",
                row,
            ))
            .expect("the schema's own message")
        })
        .collect()
}

/// The seat's one remembered contact.
fn the_remembered(surface: &mut Surface, token: &Token) -> RememberedContact {
    let mut rows = remembered(surface, token);
    assert_eq!(rows.len(), 1, "one contact is remembered: {rows:?}");
    rows.remove(0)
}

/// The entities the seat is drawn, as the schema's own messages.
fn entities(surface: &mut Surface, token: &Token) -> Vec<ViewEntity> {
    let (page, _) = view(surface, token, "");
    let page: GetViewResponse = pharmakos_proto::json::decode_json(&support::canonical_answer(
        "gp.api.v1.GetViewResponse",
        &page,
    ))
    .expect("the schema's own message");
    page.entities
}

fn world_of(surface: &Surface) -> &World {
    surface.host().expect("a match").world()
}

fn voxel_of(at: [Fx; 3]) -> Voxel {
    let [x, y, z] = at.map(Fx::floor_voxels);
    Voxel { x, y, z }
}

/// A row that says what a thing was, whose, where and when, and nothing more.
fn row_of(
    surface: &Surface,
    asset: AssetId,
    like: &RememberedContact,
    (kind, subtype, title): (Kind, &str, &str),
) -> RememberedContact {
    let (look, now) = look_at(surface, asset);
    let (seen, told) = (ms_between(now, look.seen), ms_between(now, look.told));
    RememberedContact {
        id: like.id.clone(),
        kind: kind.into(),
        subtype: subtype.to_owned(),
        owner: "seat.1".to_owned(),
        at: Some(voxel_of(look.at)),
        title: title.to_owned(),
        look: like.look,
        seen_age_ms: seen,
        told_age_ms: (told != seen).then_some(told),
        age_step: AgeStep::Fresh.into(),
        unconfirmed: false,
        marked_by: Vec::new(),
    }
}

/// A scout of the reader's walks home with its look at an enemy Stake, a gun
/// beside it and a unit by both.
fn a_scout_carries_home() -> (Surface, [AssetId; 3]) {
    let mut ids = None;
    let surface = edited(LONG_PUSH_MS, |world| {
        let theirs = enemy_stake(world, FAR, 0);
        world.set_common(
            theirs,
            Common {
                roe: HOLD_FIRE,
                retreat_hp_pct: 0,
            },
        );
        let at = out(world, FAR, 4);
        let gun = world
            .raise_structure(THEM, theirs, StructureKind::Sentry, at)
            .expect("room for a gun");
        let at = out(world, FAR, -4);
        let unit = world
            .field_unit(THEM, theirs, UnitKind::Scout, at)
            .expect("room for a unit");
        let ours = scout(world, FAR - 3, 0);
        steps(world, 1);
        let home = out(world, 0, 0);
        world.send_unit_directly(ours.raw(), home);
        ids = Some([
            AssetId::of_beacon(theirs).expect("an id"),
            AssetId::of_structure(gun).expect("an id"),
            AssetId::of_unit(unit).expect("an id"),
        ]);
    });
    (surface, ids.expect("the scene was made"))
}

/// A Push tells what the seat remembers, in a list of its own: a Stake, a
/// structure and a unit a scout carried home, each where it was seen, with how
/// long ago it was seen and told. The ages run on with the Push and stand
/// still in the Lull, and nobody else is told of them. A look keeps a unit's
/// kind, so the unit is told as the kind it was seen to be.
#[test]
fn a_push_tells_a_remembered_contact_with_its_age() {
    let (mut surface, [stake, gun, unit]) = a_scout_carries_home();
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    while world_of(&surface)
        .sightings()
        .slot_of(ME, stake.raw())
        .is_none()
    {
        assert_eq!(remembered(&mut surface, &token), [], "before the report");
        assert_eq!(step(&mut surface, 5), 5, "the scout tells before the end");
    }
    let check = |surface: &mut Surface, stakes_name: &str| {
        let rows = remembered(surface, &token);
        let of = |kind: Kind| {
            let mut of_kind = rows.iter().filter(|row| row.kind() == kind);
            let row = of_kind.next().expect("told").clone();
            assert_eq!(of_kind.next(), None, "once: {rows:?}");
            row
        };
        assert_eq!(rows.len(), 3, "{rows:?}");
        let [stakes, guns, units] = [Kind::Beacon, Kind::Structure, Kind::Unit].map(of);
        assert!(stakes.id.starts_with(stakes_name), "{stakes:?}");
        assert!(guns.id.starts_with("s_") && guns.look.is_some(), "{guns:?}");
        assert!(units.id.starts_with("u_") && units.look.is_none());
        for (row, asset, what) in [
            (&stakes, stake, (Kind::Beacon, "", "Beacon")),
            (&guns, gun, (Kind::Structure, "sentry", "Sentry")),
            (&units, unit, (Kind::Unit, "scout", "Scout")),
        ] {
            assert_eq!(*row, row_of(surface, asset, row, what));
            assert!(row.told_age_ms.is_some_and(|told| told < row.seen_age_ms));
        }
        rows
    };
    let first = check(&mut surface, "v_");
    assert_eq!(step(&mut surface, 40), 40);
    let later = check(&mut surface, "v_");
    for (before, after) in first.iter().zip(&later) {
        assert_eq!(after.seen_age_ms, before.seen_age_ms + 2_000);
        assert_eq!(after.id, before.id, "one handle");
    }
    let other = seat_token(&mut surface, 1);
    assert!(
        remembered(&mut surface, &other)
            .iter()
            .all(|row| row.owner == "seat.0"),
        "each seat is told its own picture"
    );
    for nofog in [true, false] {
        let spectator = support::spectator_token(&mut surface, nofog);
        assert_eq!(remembered(&mut surface, &spectator), [], "{nofog}");
    }
    next_lull(&mut surface);
    // The Lull gives the Stake its name, and the briefing tells the same looks.
    let rows = check(&mut surface, "e_");
    let told = briefing(&mut surface, &token);
    let ages: Vec<_> = told
        .known_stakes
        .iter()
        .map(|known| (known.at, known.sighting_age_ms, known.age_step))
        .chain(
            told.known_guns
                .iter()
                .map(|known| (known.at, known.sighting_age_ms, known.age_step)),
        )
        .collect();
    let standing: Vec<_> = [Kind::Beacon, Kind::Structure]
        .iter()
        .flat_map(|kind| rows.iter().filter(move |row| row.kind() == *kind))
        .map(|row| (row.at, row.seen_age_ms, row.age_step))
        .collect();
    assert_eq!(ages, standing);
}

/// A contact is told once: as an entity while it is in sight, though the
/// seat's picture holds a look at it too, and from memory once it is not, under
/// the one handle. A Stake, whose place says whether it is in sight, and a
/// unit, which says so itself, alike.
#[test]
fn a_contact_in_sight_is_listed_once_and_live() {
    let mut unit = None;
    let (mut surface, scene) = cut_off_with(LONG_PUSH_MS, |world, scene| {
        world.set_common(
            scene.theirs,
            Common {
                roe: HOLD_FIRE,
                retreat_hp_pct: 0,
            },
        );
        let at = out(world, POST + 10, 0);
        unit = world.field_unit(THEM, scene.theirs, UnitKind::Raider, at);
    });
    let unit = AssetId::of_unit(unit.expect("room for a raider")).expect("an id");
    let token = seat_token(&mut surface, 0);
    let asset = AssetId::of_beacon(scene.theirs).expect("an id");
    begin(&mut surface);
    step(&mut surface, 1);
    assert_eq!(remembered(&mut surface, &token), [], "cut off, untold");
    let what = [
        ("beacon", asset, (Kind::Beacon, "", "Beacon")),
        ("unit", unit, (Kind::Unit, "raider", "Raider")),
    ];
    let mut handles = [None, None];
    for _ in 0..2 {
        set_gap(&mut surface, &scene, true);
        step(&mut surface, 5);
        for ((kind, asset, _), handle) in what.iter().zip(&mut handles) {
            look_at(&surface, *asset);
            let live = drawn(&mut surface, &token, kind, THEM);
            assert_eq!(live.len(), 1, "{live:?}");
            assert!(live[0].get("hp").is_some(), "as it stands: {live:?}");
            let id = text_of(&live[0], "id");
            assert_eq!(*handle.get_or_insert(id.clone()), id);
        }
        assert_eq!(remembered(&mut surface, &token), [], "listed once");

        set_gap(&mut surface, &scene, false);
        let rows = remembered(&mut surface, &token);
        assert_eq!(rows.len(), 2, "{rows:?}");
        for ((kind, asset, told), handle) in what.iter().zip(&handles) {
            assert!(drawn(&mut surface, &token, kind, THEM).is_empty());
            let row = rows.iter().find(|row| row.kind() == told.0).expect("told");
            assert_eq!(Some(&row.id), handle.as_ref(), "the same handle");
            assert!(row.unconfirmed, "a raw Stake's look: {row:?}");
            assert_eq!(
                RememberedContact {
                    unconfirmed: false,
                    ..row.clone()
                },
                row_of(&surface, *asset, row, *told)
            );
        }
    }
}

/// A remembered row carries what the thing was and when it was seen, and
/// nothing of how it is now: by an allow-list of its keys, and by the row not
/// moving, but for its age, when the thing is struck down out of sight.
#[test]
fn a_remembered_row_carries_nothing_of_how_it_is_now() {
    const ALLOWED: [&str; 12] = [
        "id",
        "kind",
        "subtype",
        "owner",
        "at",
        "title",
        "look",
        "seen_age_ms",
        "told_age_ms",
        "age_step",
        "unconfirmed",
        "marked_by",
    ];
    let (mut surface, [stake, _, unit]) = a_scout_carries_home();
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    while world_of(&surface)
        .sightings()
        .slot_of(ME, stake.raw())
        .is_none()
    {
        assert_eq!(step(&mut surface, 5), 5, "the scout tells before the end");
    }
    let rows = remembered_rows(&mut surface, &token);
    assert_eq!(rows.len(), 3, "{rows:?}");
    for row in &rows {
        let Json::Object(fields) = row else {
            panic!("a row is an object: {row:?}");
        };
        for (key, _) in fields {
            assert!(ALLOWED.contains(&key.as_str()), "`{key}` in {row:?}");
        }
    }

    let undated = |surface: &mut Surface| -> Vec<RememberedContact> {
        remembered(surface, &token)
            .into_iter()
            .map(|row| RememberedContact {
                seen_age_ms: 0,
                told_age_ms: None,
                ..row
            })
            .collect()
    };
    let before = undated(&mut surface);
    fell(&mut surface, BeaconId::new(stake.index()));
    fell_unit(&mut surface, UnitId::new(unit.index()));
    step(&mut surface, 3);
    assert!(
        world_of(&surface)
            .beacons()
            .row_of(BeaconId::new(stake.index()))
            .is_err(),
        "the Stake is gone, and its gun with it"
    );
    assert_eq!(undated(&mut surface), before, "and no row says so");

    // Fog lifted, the entities are all there is, and a row would say that the
    // fallen still stand.
    surface.fog().eliminate(ME);
    assert_eq!(remembered(&mut surface, &token), [], "fog lifted");
}

/// What only a unit in the field, or a Stake no cable joins, has seen is not
/// remembered by the seat, in a Push or in the Lull after it; nor is what a
/// cut-off Stake has marked, though in a Lull a seat knows its own Stakes as
/// they stand (decisions-log item 351 (4)).
#[test]
fn what_only_a_field_unit_saw_is_not_remembered_by_the_seat() {
    /// Too short for the scout to come home.
    const PUSH_MS: i32 = 5_000;
    let mut by_scout = None;
    let (mut surface, scene) = cut_off_with(PUSH_MS, |world, _| {
        by_scout = Some(enemy_stake(world, 0, -FAR));
        scout(world, 3, -FAR);
        steps(world, 1);
    });
    let by_scout = by_scout.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    for theirs in [by_scout, scene.theirs] {
        assert!(some_sensor_sees(&surface, theirs), "{theirs:?} is seen");
    }
    assert_eq!(remembered(&mut surface, &token), [], "in the Lull");
    begin(&mut surface);
    step(&mut surface, 5);
    assert_eq!(remembered(&mut surface, &token), [], "in the Push");
    next_lull(&mut surface);
    assert!(!in_the_picture(&surface, by_scout), "it is still out");
    assert_eq!(remembered(&mut surface, &token), [], "in the next Lull");

    // Marked in that Lull by the cut-off Stake, and then by the core, which
    // speaks for the seat.
    let marked_by = |poster: fn(&World, &CutOff) -> BeaconId| {
        let mut marked = support::edited_from(&surface, PUSH_MS, |world| {
            let asset = AssetId::of_beacon(scene.theirs).expect("an id");
            let poster = poster(world, &scene);
            assert!(world.post_mark_directly(ME, asset.raw(), poster));
        });
        let token = seat_token(&mut marked, 0);
        remembered(&mut marked, &token)
    };
    assert_eq!(marked_by(|_, scene| scene.ours), [], "nobody heard it");
    let told = marked_by(|world, _| core(world, ME));
    assert_eq!(told.len(), 1, "the core's own is told: {told:?}");
    assert_eq!(told[0].marked_by, ["b_00"]);
}

/// A building or a Stake a machine marked names the Stakes that marked it, as a
/// unit does: on the thing itself while it is in sight, and on its remembered
/// row, at the mark's own place, while it is not. The word of Stakes in doubt
/// alone is unconfirmed in both. A unit's mark stays where the unit was last
/// seen, whatever has become of the unit, and says of what kind it is.
#[test]
fn a_marked_building_names_the_stakes_that_marked_it() {
    let mut ids = None;
    let mut played = edited(5_000, |world| {
        let home = core(world, ME);
        let at = out(world, POST, 0);
        let post = world
            .place_beacon_directly(ME, at, MandateKind::Build, PRIORITY_NORMAL)
            .expect("room for a Stake");
        assert!(world.lay_cable_directly(ME, home, post), "it is laid");
        // One of each in the post's sight, and one of each far out of it.
        let mut marked = Vec::new();
        for (d, aside) in [(POST + 12, 0), (0, -FAR)] {
            let stake = enemy_stake(world, d, aside);
            let at = out(world, d, aside + 4);
            let house = world
                .raise_structure(THEM, stake, StructureKind::Generator, at)
                .expect("room for a building");
            marked.extend([
                AssetId::of_beacon(stake).expect("an id"),
                AssetId::of_structure(house).expect("an id"),
            ]);
        }
        let theirs = core(world, THEM);
        world.set_common(
            theirs,
            Common {
                roe: HOLD_FIRE,
                retreat_hp_pct: 0,
            },
        );
        let at = out(world, 0, -FAR - 10);
        let raider = world
            .field_unit(THEM, theirs, UnitKind::Raider, at)
            .expect("room for a raider");
        // The cable joins its Stakes from the next tick.
        steps(world, 1);
        ids = Some((home, post, marked, raider));
    });
    let (home, post, marked, raider) = ids.expect("the scene was made");
    begin(&mut played);
    next_lull(&mut played);
    // Marked in the Lull, where nothing moves.
    let mut stood = None;
    let mut before = support::edited_from(&played, LONG_PUSH_MS, |world| {
        for asset in marked {
            assert!(world.post_mark_directly(ME, asset.raw(), post));
            assert!(world.post_mark_directly(ME, asset.raw(), home));
        }
        // A unit marked where it stood, and gone from there since.
        let at = out(world, 0, -FAR - 10);
        assert!(world.place_unit_directly(raider, at));
        assert!(world.post_mark_directly(ME, raider.raw(), home));
        let away = out(world, 3, -FAR - 15);
        assert!(world.place_unit_directly(raider, away));
        stood = Some(at);
    });
    let stood = stood.expect("the scene was made");
    for doubted in [false, true] {
        let mut surface = support::edited_from(&before, LONG_PUSH_MS, |world| {
            if doubted {
                assert!(world.doubt_directly(home) && world.doubt_directly(post));
            }
        });
        let token = seat_token(&mut surface, 0);
        let live: Vec<ViewEntity> = entities(&mut surface, &token)
            .into_iter()
            .filter(|entity| entity.owner == "seat.1")
            .collect();
        assert_eq!(live.len(), 2, "one Stake and its building: {live:?}");
        for entity in &live {
            assert!(entity.hp.is_some(), "in sight: {entity:?}");
            assert_eq!(entity.marked_by, ["b_01", "b_00"], "{entity:?}");
            assert_eq!(entity.unconfirmed, doubted.then_some(true), "{entity:?}");
        }
        let rows = remembered(&mut surface, &token);
        assert_eq!(rows.len(), 3, "{rows:?}");
        for row in &rows {
            assert_eq!((row.seen_age_ms, row.told_age_ms), (0, None), "{row:?}");
            assert_eq!(row.unconfirmed, doubted, "{row:?}");
            if row.kind() == Kind::Unit {
                assert_eq!(row.marked_by, ["b_00"], "{row:?}");
                assert_eq!(
                    (row.subtype.as_str(), row.title.as_str()),
                    ("raider", "Raider")
                );
                assert_eq!(row.at, Some(voxel_of(stood)), "where it was marked");
            } else {
                assert_eq!(row.marked_by, ["b_01", "b_00"], "{row:?}");
            }
        }
        let world = world_of(&surface);
        let row = world.units().row_of(raider).expect("it lives").index();
        assert_ne!(
            Some(voxel_of(world.units().positions()[row])),
            Some(voxel_of(stood)),
            "it walked away"
        );
    }

    // The other seat is told nothing of the marks on its own things.
    let theirs = seat_token(&mut before, 1);
    assert!(
        entities(&mut before, &theirs)
            .iter()
            .all(|entity| entity.marked_by.is_empty() && entity.unconfirmed.is_none())
    );
}

/// Play one Push over `world`, with `play` in it, and its recap: the world is
/// left in the Lull after it, holding the marks the Push ended with.
fn through_a_push<T>(world: &mut World, play: impl FnOnce(&mut Runner) -> T) -> T {
    let mut runner = Runner::new(world.clone()).expect("a world in its Lull");
    assert!(runner.begin_push().expect("the Push begins"));
    let made = play(&mut runner);
    loop {
        let report = runner.step().expect("a tick").expect("still in the Push");
        runner.clear_events();
        if report.segment_ended {
            break;
        }
    }
    assert!(runner.end_recap().expect("the recap ends"));
    *world = runner.into_world();
    made
}

fn ticks(runner: &mut Runner, count: u32) {
    for _ in 0..count {
        let report = runner.step().expect("a tick").expect("still in the Push");
        assert!(!report.segment_ended, "the Push outlasts its scene");
        runner.clear_events();
    }
}

/// A Push long enough for a contact to be seen and marked, and short enough
/// that no mark of it lapses: 60 ticks.
const SCENE_MS: i32 = 3_000;

/// The ticks between two on which a sensor writes down what it sees
/// (`match.decision_tick_ms`), and the first of a Push after its opening one.
const LOOKS_EVERY: u32 = 5;
const A_LOOK: u32 = LOOKS_EVERY + 1;

/// The reader's core and a Stake a cable joins to it, neither of which sees the
/// other's surroundings, and an enemy raider that stands where it is put.
struct Raid {
    home: BeaconId,
    post: BeaconId,
    raider: UnitId,
}

/// Where a thing stands, as [`out`] takes it: how far out, and how far aside.
type Spot = (i32, i32);

/// In the core's sight, and in no other sensor's.
const BY_THE_CORE: Spot = (0, -10);

/// In the post's sight, and in no other sensor's.
const BY_THE_POST: Spot = (POST + 10, 0);

/// Where a contact is marked, out of every sensor's sight, and where it is gone
/// to since.
const MARKED: Spot = (0, -FAR);
const MARKED_TOO: Spot = (8, -FAR);
const GONE: Spot = (0, -FAR - 20);

const QUIET: Common = Common {
    roe: HOLD_FIRE,
    retreat_hp_pct: 0,
};

impl Raid {
    /// The core is Vouched, so its looks are trusted; the post is raw, so its
    /// are not.
    fn on(world: &mut World) -> Raid {
        let home = core(world, ME);
        assert!(world.press_directly(home, Press::Vouch));
        let at = out(world, POST, 0);
        let post = world
            .place_beacon_directly(ME, at, MandateKind::Build, PRIORITY_NORMAL)
            .expect("room for a Stake");
        assert!(world.lay_cable_directly(ME, home, post), "it is laid");
        world.set_common(home, QUIET);
        let theirs = core(world, THEM);
        world.set_common(theirs, QUIET);
        let at = out(world, GONE.0, GONE.1);
        let raider = world
            .field_unit(THEM, theirs, UnitKind::Raider, at)
            .expect("room for a raider");
        steps(world, 2);
        assert!(world.is_cable_whole(0), "and whole");
        Raid { home, post, raider }
    }

    fn put(&self, runner: &mut Runner, (d, aside): Spot) -> Voxel {
        let at = out(runner.world(), d, aside);
        assert!(runner.world_mut().place_unit_directly(self.raider, at));
        voxel_of(at)
    }

    /// The raider stands at `at` until the seat's picture holds it there, and
    /// goes: where it was seen, and on what tick.
    fn seen(&self, runner: &mut Runner, at: Spot) -> (Voxel, u32) {
        let asset = AssetId::of_unit(self.raider).expect("an id").raw();
        for _ in 0..2 * LOOKS_EVERY {
            let place = self.put(runner, at);
            ticks(runner, 1);
            let table = runner.world().sightings();
            let now = runner.world().tick().raw();
            let look = table.slot_of(ME, asset).and_then(|slot| table.look(slot));
            if let Some(look) = look.filter(|look| look.seen == now) {
                assert_eq!(voxel_of(look.at), place, "where it was put");
                self.put(runner, GONE);
                return (place, now);
            }
        }
        panic!("no sensor that tells the seat sees {at:?}");
    }

    /// The raider is marked at `at` for the Stake `by`, on this tick, and goes.
    fn marked(&self, runner: &mut Runner, at: Spot, by: BeaconId) -> (Voxel, u32) {
        let place = self.put(runner, at);
        let world = runner.world_mut();
        assert!(world.post_mark_directly(ME, self.raider.raw(), by));
        let now = world.tick().raw();
        self.put(runner, GONE);
        (place, now)
    }
}

fn doubt(runner: &mut Runner, beacon: BeaconId) {
    assert!(runner.world_mut().doubt_directly(beacon), "a Stake stands");
}

/// The row a Lull tells of the raider after `play`, which answers where and on
/// what tick the row should say it was seen: checked, and its word and the
/// Stakes it names returned.
fn told_after(play: impl FnOnce(&mut Runner, &Raid) -> (Voxel, u32)) -> (bool, Vec<String>) {
    let mut expected = None;
    let mut surface = edited(SCENE_MS, |world| {
        let raid = Raid::on(world);
        expected = Some(through_a_push(world, |runner| play(runner, &raid)));
    });
    let (place, seen) = expected.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    let row = the_remembered(&mut surface, &token);
    let now = world_of(&surface).tick().raw();
    assert_eq!(row.at, Some(place), "{row:?}");
    assert_eq!(
        (row.seen_age_ms, row.told_age_ms),
        (ms_between(now, seen), None),
        "{row:?}"
    );
    assert_eq!(row.subtype, "raider", "the mark names its kind: {row:?}");
    (row.unconfirmed, row.marked_by)
}

/// A contact the seat has seen and its Stakes have marked is told once, by the
/// fresher of the two, whole: its place, its age and its word are one
/// report's, and it names the Stakes either way. Of two as fresh the trusted
/// one is told, and of two alike the mark, whose place the seat's guns read
/// (`sensing.md`, sections 3.3 and 7).
#[test]
fn a_contact_seen_and_marked_is_told_by_the_fresher() {
    let core_named = |unconfirmed: bool| (unconfirmed, vec![String::from("b_00")]);
    let post_named = |unconfirmed: bool| (unconfirmed, vec![String::from("b_01")]);

    // A look since the mark stands, whatever the word of either.
    for doubted in [false, true] {
        let told = told_after(|runner, raid| {
            raid.marked(runner, MARKED, raid.post);
            if doubted {
                doubt(runner, raid.post);
            }
            ticks(runner, 1);
            raid.seen(runner, BY_THE_CORE)
        });
        assert_eq!(told, post_named(false), "the look is trusted: {doubted}");
    }
    let doubtful = told_after(|runner, raid| {
        raid.marked(runner, MARKED, raid.home);
        ticks(runner, 1);
        raid.seen(runner, BY_THE_POST)
    });
    assert_eq!(doubtful, core_named(true), "and here it is not");

    // A mark since the look moves the row to its own place, by its own word.
    for doubted in [false, true] {
        let told = told_after(|runner, raid| {
            raid.seen(runner, BY_THE_CORE);
            ticks(runner, 1);
            if doubted {
                doubt(runner, raid.post);
            }
            raid.marked(runner, MARKED, raid.post)
        });
        assert_eq!(told, post_named(doubted));
    }

    // Of one tick: the mark's place, unless only the look is trusted.
    let alike = told_after(|runner, raid| {
        raid.seen(runner, BY_THE_CORE);
        raid.marked(runner, MARKED, raid.post)
    });
    assert_eq!(alike, post_named(false));
    let look_trusted = told_after(|runner, raid| {
        let look = raid.seen(runner, BY_THE_CORE);
        doubt(runner, raid.post);
        raid.marked(runner, MARKED, raid.post);
        look
    });
    assert_eq!(look_trusted, post_named(false));
    let mark_trusted = told_after(|runner, raid| {
        raid.seen(runner, BY_THE_POST);
        raid.marked(runner, MARKED, raid.home)
    });
    assert_eq!(mark_trusted, core_named(false));
}

/// Of the marks two Stakes hold of one contact, the row is told by one of a
/// Stake not in doubt, as a gun takes no other, and then by the last marked. It
/// names both.
#[test]
fn a_contact_two_stakes_marked_is_told_by_the_trusted_and_then_the_later() {
    let both = |unconfirmed: bool| {
        let names = ["b_01", "b_00"].map(str::to_owned);
        (unconfirmed, names.to_vec())
    };
    for (doubts_the_post, later) in [(false, 0), (true, 0), (false, 3), (true, 3)] {
        let told = told_after(|runner, raid| {
            let by_the_post = raid.marked(runner, MARKED, raid.post);
            ticks(runner, later);
            let by_the_core = raid.marked(runner, MARKED_TOO, raid.home);
            if doubts_the_post {
                doubt(runner, raid.post);
                by_the_core
            } else {
                doubt(runner, raid.home);
                by_the_post
            }
        });
        assert_eq!(told, both(false), "{doubts_the_post}, {later}");
    }
    for doubted in [false, true] {
        for the_post_again in [false, true] {
            let told = told_after(|runner, raid| {
                raid.marked(runner, MARKED, raid.post);
                ticks(runner, 3);
                let mut last = raid.marked(runner, MARKED_TOO, raid.home);
                if the_post_again {
                    ticks(runner, 3);
                    last = raid.marked(runner, MARKED, raid.post);
                }
                if doubted {
                    doubt(runner, raid.home);
                    doubt(runner, raid.post);
                }
                last
            });
            assert_eq!(told, both(doubted), "{the_post_again}");
        }
    }
}

/// A mark takes nothing from a look the seat has had since, or on the mark's
/// own tick, at the same place: a Stake and a gun a scout carried home stay as
/// trusted, as old and as lately told as the briefing tells them, whether or
/// not the Stake that marked them is in doubt. A mark made since is told by its
/// own word and age.
#[test]
fn a_mark_takes_nothing_from_a_look_as_fresh_at_its_own_place() {
    for (doubted, looked_on) in [
        (false, 0),
        (true, 0),
        (false, LOOKS_EVERY),
        (true, LOOKS_EVERY),
    ] {
        let mut scene = None;
        let mut surface = edited(SCENE_MS, |world| {
            let raid = Raid::on(world);
            let theirs = enemy_stake(world, FAR, 0);
            world.set_common(theirs, QUIET);
            let at = out(world, FAR, 4);
            let gun = world
                .raise_structure(THEM, theirs, StructureKind::Sentry, at)
                .expect("room for a gun");
            let contacts = [
                AssetId::of_beacon(theirs).expect("an id"),
                AssetId::of_structure(gun).expect("an id"),
            ];
            // Past the ground of the post, where it would report at once.
            let ours = scout(world, FAR + 10, -8);
            let marked = through_a_push(world, |runner| {
                ticks(runner, A_LOOK);
                mark_all(runner, contacts, raid.post);
                let marked = runner.world().tick().raw();
                ticks(runner, looked_on);
                let home = out(runner.world(), 1, 0);
                assert!(runner.world_mut().place_unit_directly(ours, home));
                if doubted {
                    doubt(runner, raid.post);
                }
                marked
            });
            scene = Some((contacts, raid.post, marked));
        });
        let (contacts, post, marked) = scene.expect("the scene was made");
        let token = seat_token(&mut surface, 0);
        let rows = remembered(&mut surface, &token);
        assert_eq!(rows.len(), 2, "{rows:?}");
        for (asset, what) in contacts.into_iter().zip([
            (Kind::Beacon, "", "Beacon"),
            (Kind::Structure, "sentry", "Sentry"),
        ]) {
            assert_eq!(look_at(&surface, asset).0.seen, marked + looked_on);
            let row = rows.iter().find(|row| row.kind() == what.0).expect("told");
            assert_eq!(
                *row,
                RememberedContact {
                    marked_by: vec![String::from("b_01")],
                    ..row_of(&surface, asset, row, what)
                }
            );
            assert!(row.told_age_ms.is_some(), "told as it came home: {row:?}");
        }
        let mut told: Vec<_> = rows
            .iter()
            .map(|row| {
                (
                    row.kind(),
                    row.at,
                    row.seen_age_ms,
                    row.told_age_ms,
                    row.unconfirmed,
                )
            })
            .collect();
        told.sort_unstable_by_key(|(kind, ..)| *kind);
        assert_eq!(
            known_to_the_briefing(&mut surface, &token),
            told,
            "one look"
        );

        let mut again = 0;
        let mut since = support::edited_from(&surface, SCENE_MS, |world| {
            again = through_a_push(world, |runner| {
                ticks(runner, 1);
                mark_all(runner, contacts, post);
                runner.world().tick().raw()
            });
        });
        let token = seat_token(&mut since, 0);
        let rows = remembered(&mut since, &token);
        assert_eq!(rows.len(), 2, "{rows:?}");
        let age = ms_between(world_of(&since).tick().raw(), again);
        for row in rows {
            assert_eq!(
                (row.seen_age_ms, row.told_age_ms, row.unconfirmed),
                (age, None, doubted),
                "{row:?}"
            );
        }
    }
}

/// Mark each of `contacts`, where it stands, for the Stake `by`.
fn mark_all<const N: usize>(runner: &mut Runner, contacts: [AssetId; N], by: BeaconId) {
    for asset in contacts {
        assert!(runner.world_mut().post_mark_directly(ME, asset.raw(), by));
    }
}

/// One look as it is told: what at, its place, its two ages and whether it is
/// unconfirmed.
type ToldLook = (Kind, Option<Voxel>, i32, Option<i32>, bool);

/// The briefing's known Stakes and guns, by kind.
fn known_to_the_briefing(surface: &mut Surface, token: &Token) -> Vec<ToldLook> {
    let told = briefing(surface, token);
    let stakes = told.known_stakes.iter().map(|known| {
        (
            Kind::Beacon,
            known.at,
            known.sighting_age_ms,
            known.told_age_ms,
            known.unconfirmed,
        )
    });
    let guns = told.known_guns.iter().map(|known| {
        (
            Kind::Structure,
            known.at,
            known.sighting_age_ms,
            known.told_age_ms,
            known.unconfirmed,
        )
    });
    let mut known: Vec<_> = stakes.chain(guns).collect();
    known.sort_unstable_by_key(|(kind, ..)| *kind);
    known
}

/// What is remembered is told freshest first, and of one age by place, whatever
/// order the things came into the match in: the order says nothing the rows do
/// not.
#[test]
fn what_is_remembered_is_told_freshest_first_and_then_by_place() {
    for later in [3, 0] {
        let mut places = Vec::new();
        let mut surface = edited(SCENE_MS, |world| {
            let raid = Raid::on(world);
            let theirs = core(world, THEM);
            through_a_push(world, |runner| {
                // The first fielded stands further along both axes of the map.
                for (d, aside) in [(12, -FAR), (4, -FAR - 8)] {
                    let at = out(runner.world(), d, aside);
                    let unit = runner
                        .world_mut()
                        .field_unit(THEM, theirs, UnitKind::Raider, at)
                        .expect("room for a raider");
                    let asset = AssetId::of_unit(unit).expect("an id");
                    mark_all(runner, [asset], raid.home);
                    places.push(voxel_of(at));
                    ticks(runner, later);
                }
            });
        });
        places.reverse();
        let token = seat_token(&mut surface, 0);
        let rows = remembered(&mut surface, &token);
        let told: Vec<Voxel> = rows.iter().filter_map(|row| row.at).collect();
        assert_eq!(told, places, "{rows:?}");
        assert_eq!(
            rows[0].seen_age_ms < rows[1].seen_age_ms,
            later > 0,
            "{rows:?}"
        );
    }
}

/// The enemy's things the seat is drawn, by the Stakes that mark each.
fn marked_in_sight(surface: &mut Surface, token: &Token) -> Vec<(Kind, Vec<String>, Option<bool>)> {
    entities(surface, token)
        .into_iter()
        .filter(|entity| entity.owner == "seat.1")
        .map(|entity| (entity.kind(), entity.marked_by, entity.unconfirmed))
        .collect()
}

/// A mark of a Stake out of touch is no news its seat has had, so a thing in
/// sight does not name it either: in a Lull, in which a seat knows its own as
/// they stand and still not what a cut-off Stake saw (decisions-log item 351
/// (4)). A seat whose fog is lifted is told every mark.
#[test]
fn a_cut_off_stakes_mark_is_named_on_nothing_in_sight() {
    let by = |names: &[&str]| {
        [Kind::Beacon, Kind::Unit, Kind::Structure].map(|kind| {
            let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
            (kind, names, None)
        })
    };
    for (heard, named) in [(false, &[][..]), (true, &["b_00"][..])] {
        let (mut surface, _) = cut_off_with(SCENE_MS, |world, scene| {
            let home = core(world, ME);
            world.set_common(home, QUIET);
            let theirs = enemy_stake(world, 0, -14);
            world.set_common(theirs, QUIET);
            let at = out(world, 4, -14);
            let house = world
                .raise_structure(THEM, theirs, StructureKind::Generator, at)
                .expect("room for a building");
            let at = out(world, 0, -10);
            let raider = world
                .field_unit(THEM, theirs, UnitKind::Raider, at)
                .expect("room for a raider");
            let contacts = [
                AssetId::of_beacon(theirs).expect("an id"),
                AssetId::of_unit(raider).expect("an id"),
                AssetId::of_structure(house).expect("an id"),
            ];
            through_a_push(world, |runner| {
                ticks(runner, 50);
                assert!(runner.world_mut().place_unit_directly(raider, at));
                mark_all(runner, contacts, scene.ours);
                if heard {
                    mark_all(runner, contacts, home);
                }
                // Its word alone would leave each unconfirmed.
                doubt(runner, scene.ours);
            });
        });
        let token = seat_token(&mut surface, 0);
        assert_eq!(marked_in_sight(&mut surface, &token), by(named));
        if heard {
            surface.fog().eliminate(ME);
            let all: Vec<_> = marked_in_sight(&mut surface, &token)
                .into_iter()
                .filter(|(_, names, _)| !names.is_empty())
                .collect();
            assert_eq!(all, by(&["b_01", "b_00"]), "fog lifted");
        }
    }
}

/// So in a Push: a building in the core's sight that a gun of the post marked
/// names the post while a cable joins it, and stops as the cable is cut, though
/// the mark is still held.
#[test]
fn a_mark_is_not_named_once_a_cut_puts_its_stake_out_of_touch() {
    let (mut surface, scene) = cut_off_with(LONG_PUSH_MS, |world, scene| {
        for stake in [core(world, ME), scene.ours] {
            assert!(world.press_directly(stake, Press::Vouch));
            assert!(world.press_directly(stake, Press::Commission));
        }
        let at = out(world, POST - 2, 6);
        world
            .raise_structure(ME, scene.ours, StructureKind::Sentry, at)
            .expect("room for a gun");
        let marks = [Card {
            when: Reading::StructureInSight,
            act: Act::Mark,
        }];
        world
            .install_rote(
                scene.ours,
                Machine::Structure(StructureKind::Sentry),
                &marks,
            )
            .expect("the rote installs");
        let at = out(world, 20, 6);
        world
            .raise_structure(THEM, scene.theirs, StructureKind::Generator, at)
            .expect("room for a building");
    });
    let token = seat_token(&mut surface, 0);
    let named = |surface: &mut Surface| -> Vec<String> {
        let mut buildings: Vec<_> = marked_in_sight(surface, &token)
            .into_iter()
            .filter(|(kind, ..)| *kind == Kind::Structure)
            .collect();
        assert_eq!(buildings.len(), 1, "in the core's sight: {buildings:?}");
        buildings.remove(0).1
    };
    begin(&mut surface);
    set_gap(&mut surface, &scene, true);
    step(&mut surface, 5);
    assert_eq!(named(&mut surface), ["b_01"], "the gun marked it");
    set_gap(&mut surface, &scene, false);
    assert_eq!(world_of(&surface).marks().rows().len(), 1, "still held");
    assert!(named(&mut surface).is_empty(), "and no news");
}

/// The briefing's step is of the age a thing was seen at, as its remembered
/// row's is, and never of when the seat was told: a scout away for more than a
/// minute has just come home.
#[test]
fn the_briefings_age_step_is_of_when_a_thing_was_seen() {
    /// A minute and five seconds, and the walk in and out.
    const PUSH_MS: i32 = 70_000;
    let mut surface = edited(PUSH_MS, |world| {
        let theirs = enemy_stake(world, FAR, 0);
        world.set_common(theirs, QUIET);
        let at = out(world, FAR, 4);
        world
            .raise_structure(THEM, theirs, StructureKind::Sentry, at)
            .expect("room for a gun");
        let ours = scout(world, FAR - 3, 0);
        let asset = AssetId::of_beacon(theirs).expect("an id").raw();
        through_a_push(world, |runner| {
            ticks(runner, A_LOOK);
            // Kept away from both, and then let home.
            for _ in 0..130 {
                let away = out(runner.world(), 0, -FAR);
                assert!(runner.world_mut().place_unit_directly(ours, away));
                ticks(runner, 10);
                let told = runner.world().sightings().slot_of(ME, asset);
                assert_eq!(told, None, "not told yet");
            }
            let home = out(runner.world(), 1, 0);
            assert!(runner.world_mut().place_unit_directly(ours, home));
        });
    });
    let token = seat_token(&mut surface, 0);
    let rows = remembered(&mut surface, &token);
    let told = briefing(&mut surface, &token);
    let known: Vec<_> = told
        .known_stakes
        .iter()
        .map(|known| (known.sighting_age_ms, known.told_age_ms, known.age_step()))
        .chain(
            told.known_guns
                .iter()
                .map(|known| (known.sighting_age_ms, known.told_age_ms, known.age_step())),
        )
        .chain(
            rows.iter()
                .map(|row| (row.seen_age_ms, row.told_age_ms, row.age_step())),
        )
        .collect();
    assert_eq!(known.len(), 4, "a Stake and a gun, twice: {known:?}");
    for (seen, told, step) in known {
        assert!(
            seen >= 60_000 && told.is_some_and(|told| told < 60_000),
            "{seen} and {told:?}"
        );
        assert_eq!(step, AgeStep::AMinute);
    }
}

/// The steps a client draws age by turn on their boundaries and not a tick
/// before, on a remembered contact and beside the seat's own last reports.
#[test]
fn an_age_step_turns_on_its_boundary_and_not_before() {
    /// Longer than the last boundary.
    const PUSH_MS: i32 = 360_000;
    /// Each boundary, and the step before it and from it on.
    const TURNS: [(i32, AgeStep, AgeStep); 3] = [
        (60_000, AgeStep::Fresh, AgeStep::AMinute),
        (180_000, AgeStep::AMinute, AgeStep::ThreeMinutes),
        (300_000, AgeStep::ThreeMinutes, AgeStep::Older),
    ];
    let mut scene = None;
    let mut surface = edited(PUSH_MS, |world| {
        // The reader's own Stake, which no cable joins, and an enemy's it does
        // not see, which a scout tells as it comes home.
        let at = out(world, 0, -FAR);
        world
            .place_beacon_directly(ME, at, MandateKind::Build, PRIORITY_NORMAL)
            .expect("room for a Stake");
        let theirs = enemy_stake(world, FAR, 0);
        let ours = scout(world, FAR - 3, 0);
        steps(world, 1);
        let home = out(world, 0, 0);
        world.send_unit_directly(ours.raw(), home);
        scene = Some((theirs, ours));
    });
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    let (theirs, ours) = scene.expect("the scene was made");
    while !in_the_picture(&surface, theirs) {
        assert_eq!(step(&mut surface, 5), 5, "the scout tells before the end");
    }
    // Or it goes out to look again.
    fell_unit(&mut surface, ours);
    let ages = |surface: &mut Surface| {
        let row = the_remembered(surface, &token);
        let own = entities(surface, &token)
            .into_iter()
            .find(|entity| entity.last_report_age_ms.is_some() && entity.kind() == Kind::Beacon)
            .expect("the Stake out of touch");
        let reported = own.last_report_age_ms.expect("its age");
        [
            (row.seen_age_ms, row.age_step()),
            (reported, own.age_step()),
        ]
    };
    // The Stake reported as the Push opened, and the scout still saw the other
    // after: two ages, and the older turns first.
    let [(looked, _), (reported, _)] = ages(&mut surface);
    assert!(looked < reported, "{looked} and {reported}");
    for (boundary, before, after) in TURNS {
        for which in [1, 0] {
            let (age, _) = ages(&mut surface)[which];
            let ticks = u32::try_from((boundary - 50 - age).div_euclid(50)).expect("not yet there");
            assert_eq!(step(&mut surface, ticks), ticks);
            assert_eq!(ages(&mut surface)[which], (boundary - 50, before));
            assert_eq!(step(&mut surface, 1), 1);
            assert_eq!(ages(&mut surface)[which], (boundary, after));
        }
    }
    // Only what is told by an age has a step.
    for entity in entities(&mut surface, &token) {
        assert_eq!(
            entity.last_report_age_ms.is_some(),
            entity.age_step() != AgeStep::Unspecified,
            "{entity:?}"
        );
    }
}

/// While the commander sees a raider it is drawn live (decisions-log item 360
/// (4)). Once it does not, the seat has not been told of it, so it leaves the
/// view; and the Lull, in which a seat knows what its commander saw (item 351
/// (3)), tells it from memory.
#[test]
fn a_raider_the_commander_walks_away_from_is_told_again_as_the_push_closes() {
    /// Long enough for the commander to walk out of the raider's sight, and
    /// too short for it to reach its core.
    const PUSH_MS: i32 = 10_000;
    let mut raider = None;
    let mut surface = edited(PUSH_MS, |world| {
        let theirs = core(world, THEM);
        world.set_common(
            theirs,
            Common {
                roe: HOLD_FIRE,
                retreat_hp_pct: 0,
            },
        );
        let at = out(world, FAR + 20, 0);
        raider = world.field_unit(THEM, theirs, UnitKind::Raider, at);
        let commander = world.commander_of(ME).expect("a commander");
        let near = out(world, FAR + 17, 0);
        assert!(world.place_unit_directly(commander, near));
        steps(world, 1);
    });
    let raider = AssetId::of_unit(raider.expect("room for a raider")).expect("an id");
    let token = seat_token(&mut surface, 0);
    let live = |surface: &mut Surface| -> Vec<ViewEntity> {
        entities(surface, &token)
            .into_iter()
            .filter(|entity| entity.owner == "seat.1" && entity.kind() == Kind::Unit)
            .collect()
    };
    begin(&mut surface);
    step(&mut surface, 1);
    let seen = live(&mut surface);
    let [drawn] = seen.as_slice() else {
        panic!("the commander sees the raider: {seen:?}");
    };
    assert_eq!(
        (drawn.subtype.as_str(), drawn.hp.is_some()),
        ("raider", true)
    );
    let handle = drawn.id.clone();
    assert_eq!(remembered(&mut surface, &token), [], "live, and once");

    step(&mut surface, 195);
    assert_eq!(live(&mut surface), [], "it walked away");
    assert_eq!(
        remembered(&mut surface, &token),
        [],
        "and has told nobody yet"
    );

    next_lull(&mut surface);
    assert_eq!(live(&mut surface), []);
    let row = the_remembered(&mut surface, &token);
    assert_eq!(row.id, handle, "the handle it was drawn by");
    assert_eq!(
        row,
        row_of(&surface, raider, &row, (Kind::Unit, "raider", "Raider"))
    );
    assert!(row.seen_age_ms > 0, "{row:?}");
}

/// In a Lull a seat's own unit that is out says how long it has been, as the
/// briefing counts it; one at home, and the commander, say nothing, nor does
/// any in a Push. Each is drawn as it stands.
#[test]
fn a_unit_still_out_in_a_lull_says_so_and_one_at_home_does_not() {
    let mut ours = None;
    let (mut surface, scene) = cut_off_with(PUSH_MS, |world, scene| {
        ours = Some(scout_of_the_post(world, scene, POST));
        scout(world, 1, 0);
    });
    let ours = ours.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    let out_for = |surface: &mut Surface| -> Vec<Option<i32>> {
        let units: Vec<ViewEntity> = entities(surface, &token)
            .into_iter()
            .filter(|entity| entity.owner == "seat.0" && entity.kind() == Kind::Unit)
            .collect();
        assert!(
            units
                .iter()
                .filter(|unit| unit.subtype == "commander")
                .all(|unit| unit.out_ms.is_none()),
            "{units:?}"
        );
        let mut scouts: Vec<Option<i32>> = units
            .iter()
            .filter(|unit| unit.subtype == "scout")
            .map(|unit| {
                assert!(unit.out_ms.is_none() || unit.hp.is_some(), "{unit:?}");
                unit.out_ms
            })
            .collect();
        scouts.sort_unstable();
        scouts
    };
    begin(&mut surface);
    step(&mut surface, 5);
    assert_eq!(out_for(&mut surface), [None, None], "nothing in a Push");
    to_the_recap(&mut surface);
    assert_eq!(out_for(&mut surface), [None, None], "nor in its recap");
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");

    let now = world_of(&surface).tick().raw();
    let gone = ms_between(now, last_report(&surface, ours).left);
    assert!(gone > 0);
    assert_eq!(out_for(&mut surface), [None, Some(gone)]);
    let told = briefing(&mut surface, &token).units_out;
    assert!(
        told.iter()
            .any(|row| (row.subtype.as_str(), row.longest_out_ms) == ("scout", gone)),
        "the unit the briefing counts: {told:?}"
    );

    begin(&mut surface);
    set_gap(&mut surface, &scene, true);
    next_lull(&mut surface);
    assert_eq!(out_for(&mut surface), [None, None], "in touch again");
}

// ---------------------------------------------------------------------------
// What the Ledger reads of it (`sense2a`)
// ---------------------------------------------------------------------------

/// The Ledger's FULL diagnostics on a visit to `stake` that sets an Attack
/// whose target is the beacon `target`, by code and words. Every one is a
/// warning.
fn raid_from(
    surface: &mut Surface,
    token: &Token,
    stake: &str,
    target: &str,
) -> Vec<(String, String)> {
    raid_on(surface, token, stake, &format!(r#"{{"beacon":{target}}}"#))
}

/// [`raid_from`], on any Attack target, written whole.
fn raid_on(
    surface: &mut Surface,
    token: &Token,
    stake: &str,
    target: &str,
) -> Vec<(String, String)> {
    let playbook = format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"raid","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{{"label":"raid","interface":{{"beacon":{{"beacon_id":"{stake}"}},"rows":[{{"set_mandate":{{"roe":"FREE_FIRE","attack":{{"target":{target},"retarget":"NONE","staging":{{"x":0,"y":0,"z":40}},"launch":{{"segment_ms":0}},"after_action":"RETURN_HOME","waves":1}}}}}}]}},"on_fail":{{"action":"SKIP"}}}}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
    );
    let answer = result(
        &call(
            surface,
            token,
            "verify_plan",
            &format!(
                r#"{{"depth":"full","playbook_jsonc":{}}}"#,
                support::quote(&playbook)
            ),
        ),
        "verify_plan",
    );
    let report = answer.get("report").expect("a report");
    assert_eq!(
        report.get("qualifies"),
        Some(&Json::Bool(true)),
        "{report:?}"
    );
    array_of(report, "diagnostics")
        .iter()
        .map(|found| (text_of(found, "code"), text_of(found, "message")))
        .collect()
}

/// The words of the one diagnostic of `code`.
fn words_of<'a>(found: &'a [(String, String)], code: &str) -> &'a str {
    let mut of_code = found.iter().filter(|(raised, _)| raised == code);
    let (_, message) = of_code
        .next()
        .unwrap_or_else(|| panic!("no {code} in {found:?}"));
    assert!(of_code.next().is_none(), "one {code}: {found:?}");
    message
}

const NEAREST: &str = r#"{"nearest":{"filter":{"side":"ENEMY_KNOWN"}}}"#;

/// The Ledger's two ages of a look are the seat's picture's own and the ones
/// the seat's row of that Stake tells: when it was taken, which is what makes
/// it old, and when the seat was told. The look here is older than the reach
/// window, so `W0720` says both.
#[test]
fn the_scopes_told_ages_equal_the_seats_picture() {
    /// Past the reach window, in ticks.
    const LONG_AGO: u32 = 3_700;
    let mut theirs = None;
    let mut before = edited(LONG_PUSH_MS, |world| {
        let stake = enemy_stake(world, FAR, 0);
        let ours = scout(world, FAR - 3, 0);
        steps(world, 1);
        let home = out(world, 0, 0);
        world.send_unit_directly(ours.raw(), home);
        theirs = Some(stake);
    });
    let theirs = theirs.expect("the scene was made");
    let token = seat_token(&mut before, 0);
    // What the scout has not told, the Ledger does not say.
    assert!(some_sensor_sees(&before, theirs), "the scout sees it");
    let found = raid_from(&mut before, &token, "b_00", NEAREST);
    assert!(
        words_of(&found, "W0709").contains("no sighting"),
        "{found:?}"
    );

    begin(&mut before);
    while !in_the_picture(&before, theirs) {
        assert_eq!(step(&mut before, 5), 5, "the scout tells before the end");
    }
    next_lull(&mut before);
    let mut surface = support::edited_from(&before, LONG_PUSH_MS, |world| steps(world, LONG_AGO));
    let token = seat_token(&mut surface, 0);
    let (look, now) = look_at(&surface, AssetId::of_beacon(theirs).expect("an id"));
    let (seen, told) = (ms_between(now, look.seen), ms_between(now, look.told));
    assert!(told < seen, "told later than it was seen");
    let row = enemy_row(&mut surface, &token);
    assert_eq!(
        (row.sighting_age_ms, row.told_age_ms),
        (Some(seen), Some(told))
    );

    let both = format!("was last seen {seen} ms ago (your seat was told {told} ms ago)");
    let named = format!(r#"{{"beacon_id":"{}"}}"#, row.beacon_id);
    for target in [named.as_str(), NEAREST] {
        let found = raid_from(&mut surface, &token, "b_00", target);
        assert!(words_of(&found, "W0720").contains(&both), "{found:?}");
    }
}

/// The words of `W0724` where the Ledger raised it, which is once at most.
fn rumour_in(found: &[(String, String)]) -> Option<String> {
    found
        .iter()
        .any(|(code, _)| code == "W0724")
        .then(|| words_of(found, "W0724").to_owned())
}

/// The one enemy Stake by its handle, and the nearest known: what the Ledger
/// says of each at the core about its look being only rumour, and `None` where
/// it says nothing.
fn rumours(surface: &mut Surface, token: &Token) -> [Option<String>; 2] {
    let handle = enemy_row(surface, token).beacon_id;
    [format!(r#"{{"beacon_id":"{handle}"}}"#), NEAREST.to_owned()]
        .map(|target| rumour_in(&raid_from(surface, token, "b_00", &target)))
}

/// [`cut_off`], its Stake joined to the core as the first Push opens, played to
/// the next Lull. The Stake alone sees the enemy's, and its word is unconfirmed:
/// it stands below Vouched or, with `doubted`, is Vouched and in doubt.
fn joined_by_a_doubtful_stake(doubted: bool) -> (Surface, CutOff) {
    let (mut surface, scene) = cut_off_with(PUSH_MS, |world, scene| {
        if doubted {
            assert!(world.press_directly(scene.ours, Press::Vouch));
            assert!(world.doubt_directly(scene.ours));
        }
    });
    begin(&mut surface);
    set_gap(&mut surface, &scene, true);
    next_lull(&mut surface);
    (surface, scene)
}

/// `sensing.md`, section 3.3, and M8's `rumour0`: the Ledger is told what the
/// seat's rows tell. A Stake only a raw Stake sees, now or from memory, is a
/// rumour, and the report is word for word the same when the Stake that told it
/// is in doubt instead: neither says why. It still qualifies ([`raid_on`]).
#[test]
fn the_ledger_warns_of_a_stake_only_a_rumour_tells_of() {
    let told = [false, true].map(|doubted| {
        let (mut surface, scene) = joined_by_a_doubtful_stake(doubted);
        let token = seat_token(&mut surface, 0);
        let row = enemy_row(&mut surface, &token);
        assert_eq!((row.sighting_age_ms, row.unconfirmed), (Some(0), true));
        let live = rumours(&mut surface, &token);

        begin(&mut surface);
        set_gap(&mut surface, &scene, false);
        next_lull(&mut surface);
        let row = enemy_row(&mut surface, &token);
        assert!(row.sighting_age_ms > Some(0) && row.unconfirmed, "{row:?}");
        assert_eq!(rumours(&mut surface, &token), live, "from memory");
        live
    });
    assert_eq!(
        told[0], told[1],
        "below Vouched or in doubt, the same words"
    );
    let [Some(named), Some(nearest)] = &told[0] else {
        panic!("both are warned: {told:?}");
    };
    assert!(named.contains("`e_01` is a rumour"), "{named}");
    assert!(
        nearest.contains("any enemy beacon is a rumour") && !nearest.contains("e_01"),
        "{nearest}"
    );
}

/// The same scene with a confirmed look of the Stake in the seat's picture,
/// kept under the newer unconfirmed one: its row tells the newer, and the
/// Ledger says nothing, in sight or from memory.
#[test]
fn a_confirmed_look_beside_a_rumour_quiets_the_ledger() {
    let (mut surface, scene) = cut_off_with(LONG_PUSH_MS, |world, scene| {
        let ours = scout(world, POST + 13, 0);
        let post = out(world, POST, 1);
        world.send_unit_directly(ours.raw(), post);
        assert_eq!(column_of_beacon(world, scene.theirs), scene.their_column);
    });
    let token = seat_token(&mut surface, 0);
    let asset = AssetId::of_beacon(scene.theirs).expect("an id");
    for whole in [true, false] {
        begin(&mut surface);
        set_gap(&mut surface, &scene, whole);
        next_lull(&mut surface);
        let (look, _) = look_at(&surface, asset);
        assert!(look.is_unconfirmed() && look.trusted().is_some());
        let row = enemy_row(&mut surface, &token);
        assert_eq!(
            (row.sighting_age_ms == Some(0), row.unconfirmed),
            (whole, true)
        );
        assert_eq!(rumours(&mut surface, &token), [None, None], "{whole}");
    }
}

/// What the seat's own commander has in sight is confirmed, though all the
/// seat's picture holds of it yet is a rumour: the look in sight speaks, and
/// not the remembered one beside it.
#[test]
fn a_stake_the_commander_sees_is_no_rumour_to_the_ledger() {
    let (mut before, scene) = joined_by_a_doubtful_stake(false);
    begin(&mut before);
    set_gap(&mut before, &scene, false);
    next_lull(&mut before);
    let mut surface = support::edited_from(&before, PUSH_MS, |world| {
        let commander = world.commander_of(ME).expect("a commander");
        let at = out(world, POST + 13, 0);
        assert!(world.place_unit_directly(commander, at));
    });
    let token = seat_token(&mut surface, 0);
    let (look, _) = look_at(&surface, AssetId::of_beacon(scene.theirs).expect("an id"));
    assert!(look.is_unconfirmed() && look.trusted().is_none());
    let row = enemy_row(&mut surface, &token);
    assert_eq!((row.sighting_age_ms, row.unconfirmed), (Some(0), false));
    assert_eq!(rumours(&mut surface, &token), [None, None]);
}

/// Too short for a commander to walk out of the Stake's sight, or back into it.
const HUNT_MS: i32 = 1_000;

/// [`cut_off`], with the enemy's commander where the Stake sees it; and that
/// commander, with where it stood before.
fn hunted_scene() -> (Surface, CutOff, UnitId, [Fx; 3]) {
    let mut theirs = None;
    let (surface, scene) = cut_off_with(HUNT_MS, |world, _| {
        let commander = world.commander_of(THEM).expect("a commander");
        let row = world.units().row_of(commander).expect("it stands").index();
        theirs = Some((commander, world.units().positions()[row]));
        let at = out(world, POST + 10, 0);
        assert!(world.place_unit_directly(commander, at));
    });
    let (commander, home) = theirs.expect("the scene was made");
    (surface, scene, commander, home)
}

/// Whether the enemy's commander is drawn in sight, and what the Ledger says at
/// the core of a raid on it, named and not, about its look being only rumour:
/// `None` where it says nothing.
fn hunted(surface: &mut Surface) -> (bool, [Option<String>; 2]) {
    let token = seat_token(surface, 0);
    let said = [
        r#"{"enemy_commander":{"seat":1}}"#,
        r#"{"enemy_commander":{}}"#,
    ]
    .map(|target| rumour_in(&raid_on(surface, &token, "b_00", target)));
    let drawn = drawn(surface, &token, "unit", THEM);
    assert!(drawn.len() <= 1, "one commander: {drawn:?}");
    (!drawn.is_empty(), said)
}

/// A named commander by the same rows: the enemy's, seen by a raw Stake alone,
/// in sight and then from memory.
#[test]
fn the_ledger_warns_of_a_commander_only_a_rumour_tells_of() {
    let (mut surface, scene, commander, home) = hunted_scene();
    let asset = AssetId::of_unit(commander).expect("an id");
    begin(&mut surface);
    set_gap(&mut surface, &scene, true);
    next_lull(&mut surface);
    let (look, _) = look_at(&surface, asset);
    assert!(look.is_unconfirmed() && look.trusted().is_none());
    let (in_sight, live) = hunted(&mut surface);
    assert!(in_sight, "in the Stake's sight");
    let [Some(named), Some(any)] = &live else {
        panic!("both are warned: {live:?}");
    };
    assert!(named.contains("seat 1's commander is a rumour"), "{named}");
    assert!(
        any.contains("any enemy commander seen recently is a rumour"),
        "{any}"
    );

    let mut surface = support::edited_from(&surface, HUNT_MS, |world| {
        assert!(world.place_unit_directly(commander, home));
    });
    begin(&mut surface);
    next_lull(&mut surface);
    let (look, _) = look_at(&surface, asset);
    assert!(look.is_unconfirmed() && look.trusted().is_none());
    assert_eq!(
        hunted(&mut surface),
        (false, live),
        "gone home, from memory"
    );
}

/// The enemy's commander in the raw Stake's sight and in the seat's own
/// commander's too: that is confirmed, though all the seat's picture holds of
/// it yet is a rumour.
#[test]
fn a_commander_the_commander_sees_is_no_rumour_to_the_ledger() {
    let (mut before, scene, theirs, _) = hunted_scene();
    begin(&mut before);
    set_gap(&mut before, &scene, true);
    next_lull(&mut before);
    let mut surface = support::edited_from(&before, HUNT_MS, |world| {
        let ours = world.commander_of(ME).expect("a commander");
        let at = out(world, POST + 13, 0);
        assert!(world.place_unit_directly(ours, at));
    });
    let (look, _) = look_at(&surface, AssetId::of_unit(theirs).expect("an id"));
    assert!(look.is_unconfirmed() && look.trusted().is_none());
    assert_eq!(hunted(&mut surface), (true, [None, None]));
}

/// The enemy's commander in the raw Stake's sight alone, with a confirmed look
/// the seat's own commander took of it before kept under the newer one: the
/// Ledger says nothing.
#[test]
fn a_confirmed_look_beside_a_commanders_rumour_quiets_the_ledger() {
    let (opening, scene, theirs, _) = hunted_scene();
    let mut home = None;
    let mut before = support::edited_from(&opening, HUNT_MS, |world| {
        let ours = world.commander_of(ME).expect("a commander");
        let row = world.units().row_of(ours).expect("it stands").index();
        home = Some((ours, world.units().positions()[row]));
        let at = out(world, POST + 13, 0);
        assert!(world.place_unit_directly(ours, at));
    });
    let (ours, home) = home.expect("the commander stands");
    begin(&mut before);
    next_lull(&mut before);
    let asset = AssetId::of_unit(theirs).expect("an id");
    let (look, _) = look_at(&before, asset);
    assert!(!look.is_unconfirmed(), "its own commander saw it");

    let mut surface = support::edited_from(&before, HUNT_MS, |world| {
        assert!(world.place_unit_directly(ours, home));
    });
    begin(&mut surface);
    set_gap(&mut surface, &scene, true);
    next_lull(&mut surface);
    let (look, _) = look_at(&surface, asset);
    assert!(look.is_unconfirmed() && look.trusted().is_some());
    assert_eq!(hunted(&mut surface), (true, [None, None]));
}

/// `W0721` is the sim's own grouping, whole, cut and joined again: the Ledger
/// warns of a target the sim chooses at a Stake exactly while that Stake's
/// holder is not its seat's own picture. What the cut-off Stake itself sees
/// changes nothing the Ledger says.
#[test]
fn the_ledger_warns_of_a_stake_out_of_touch_as_the_sim_groups_it() {
    let (mut surface, scene) = cut_off(PUSH_MS);
    let token = seat_token(&mut surface, 0);
    let warned = |surface: &mut Surface| {
        let world = surface.host().expect("a match").world();
        let row = |beacon| world.beacons().row_of(beacon).expect("it stands").index();
        let in_touch = |beacon| world.pictures().group_of(row(beacon)) == HOLDER_SEAT;
        assert!(in_touch(core(world, ME)), "the core speaks");
        let post_is_out = !in_touch(scene.ours);
        let post = raid_from(surface, &token, "b_01", NEAREST);
        assert_eq!(
            post.iter().any(|(code, _)| code == "W0721"),
            post_is_out,
            "{post:?}"
        );
        let home = raid_from(surface, &token, "b_00", NEAREST);
        assert!(!home.iter().any(|(code, _)| code == "W0721"), "{home:?}");
        (post_is_out, post)
    };
    assert!(some_sensor_sees(&surface, scene.theirs), "the post sees it");
    let (out_of_touch, blind) = warned(&mut surface);
    assert!(out_of_touch, "cut off");

    // A post that sees more is told the same, word for word.
    let world = surface.host().expect("a match").world();
    let commander = world.commander_of(THEM).expect("a commander");
    let mut sees_more = support::edited_from(&surface, PUSH_MS, |world| {
        let at = out(world, POST + 13, 0);
        assert!(world.place_unit_directly(commander, at));
        steps(world, 1);
    });
    let more = seat_token(&mut sees_more, 0);
    assert_eq!(raid_from(&mut sees_more, &more, "b_01", NEAREST), blind);

    for whole in [true, false] {
        begin(&mut surface);
        set_gap(&mut surface, &scene, whole);
        next_lull(&mut surface);
        let (out_of_touch, _) = warned(&mut surface);
        assert_eq!(out_of_touch, !whole);
    }
}

/// The same once the core has fallen: the oldest Stake that stands speaks for
/// the seat (decisions-log item 351 (1)), so the Ledger reads it, and one
/// cabled to it, by the seat's own looks, and warns only at a Stake no cable
/// joins to them. The fallen core stays a name in the seat's view and speaks
/// for nobody.
#[test]
fn the_ledger_hears_the_oldest_stake_once_the_core_falls() {
    let mut ids = None;
    let mut surface = edited(PUSH_MS, |world| {
        let place = |world: &mut World, d: i32, aside: i32| {
            let at = out(world, d, aside);
            world
                .place_beacon_directly(ME, at, MandateKind::Build, PRIORITY_NORMAL)
                .expect("room for a Stake")
        };
        let oldest = place(world, POST, 0);
        let far = place(world, FAR + 26, 0);
        let alone = place(world, FAR, -FAR);
        assert!(world.lay_cable_directly(ME, oldest, far), "it is laid");
        steps(world, 2);
        ids = Some([("b_01", oldest), ("b_02", far), ("b_03", alone)]);
    });
    let stakes = ids.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    // No enemy beacon is known, so a Stake that reports to the seat is warned
    // of that (`W0709`), and any other of itself.
    let codes = |surface: &mut Surface, stake: &str| {
        let mut found: Vec<String> = raid_from(surface, &token, stake, NEAREST)
            .into_iter()
            .map(|(code, _)| code)
            .collect();
        found.retain(|code| ["W0709", "W0720", "W0721"].contains(&code.as_str()));
        found
    };
    let judged = |surface: &mut Surface| {
        stakes.map(|(name, beacon)| {
            let world = surface.host().expect("a match").world();
            let row = world.beacons().row_of(beacon).expect("it stands").index();
            let in_touch = world.pictures().group_of(row) == HOLDER_SEAT;
            let expected = if in_touch { "W0709" } else { "W0721" };
            assert_eq!(codes(surface, name), [expected], "{name}");
            in_touch
        })
    };
    assert_eq!(judged(&mut surface), [false; 3], "while the core stands");
    assert_eq!(codes(&mut surface, "b_00"), ["W0709"], "the core");

    begin(&mut surface);
    let home = core(surface.host().expect("a match").world(), ME);
    fell(&mut surface, home);
    next_lull(&mut surface);
    assert_eq!(
        judged(&mut surface),
        [true, true, false],
        "the oldest speaks"
    );
}

/// A pulse is seen by whoever sees the Spire, an enemy too, and by nobody else:
/// not the seat whose cut-off Stake it stands at, which has no news of it (M7's
/// `sense1d-pulse`; decisions-log item 383 (13)). The line says whose Spire
/// pulsed, where and when, the same words to both, and nothing of what the
/// pulse found; and whoever is drawn the Spire is told how far one reaches.
#[test]
fn a_pulse_is_seen_by_who_sees_the_spire() {
    const LINE: &str = "sensor_spire_pulsed";
    let rows = support::rules().sensor_spire();
    let period = rows.pulse_period_ticks.get();
    let mut column = [0; 2];
    // The first pulse falls just after the Push opens, and the Push outlasts the
    // second. `near` puts the enemy's commander where it sees the Spire.
    let mut pulsing = |near: bool| {
        let (mut surface, scene) = cut_off_with(75_000, |world, scene| {
            let at = out(world, POST, 3);
            column = [at[0].floor_voxels(), at[1].floor_voxels()];
            world
                .raise_structure(ME, scene.ours, StructureKind::SensorSpire, at)
                .expect("room for a Spire");
            steps(world, period - 3);
            if near {
                let at = out(world, POST + 2, 4);
                let walker = world.commander_of(THEM).expect("a commander");
                assert!(world.place_unit_directly(walker, at));
            }
        });
        let tokens = [0, 1].map(|seat| seat_token(&mut surface, seat));
        begin(&mut surface);
        step(&mut surface, 10);
        (surface, scene, tokens)
    };
    let drawn_reach = |surface: &mut Surface, token: &Token| {
        let spires = drawn(surface, token, "structure", ME);
        assert_eq!(spires.len(), 1, "the Spire is drawn: {spires:?}");
        spires[0].get("pulse_reach_voxels").cloned()
    };
    let reach = Some(Json::Number(rows.pulse_radius_voxels.to_string()));

    let (mut surface, _, [mine, theirs]) = pulsing(false);
    for (token, whose) in [(&mine, "its cut-off owner"), (&theirs, "an enemy far off")] {
        assert!(lines(&mut surface, token, LINE).is_empty(), "{whose}");
    }
    assert!(drawn(&mut surface, &theirs, "structure", ME).is_empty());

    let (mut surface, scene, [mine, theirs]) = pulsing(true);
    let seen = lines(&mut surface, &theirs, LINE);
    assert_eq!(seen.len(), 1, "the enemy sees it pulse: {seen:?}");
    assert_eq!(at_of(&seen[0]), column, "at the Spire");
    assert_eq!(drawn_reach(&mut surface, &theirs), reach);
    assert!(
        lines(&mut surface, &mine, LINE).is_empty(),
        "and its owner has no news of it"
    );

    // The cable is made good, and its owner sees the next.
    set_gap(&mut surface, &scene, true);
    step(&mut surface, period);
    let owned = lines(&mut surface, &mine, LINE);
    assert_eq!(owned.len(), 1, "the second alone: {owned:?}");
    assert_eq!(drawn_reach(&mut surface, &mine), reach);
    let said = |line: &Json| {
        let Json::Object(fields) = line else {
            panic!("a line is an object: {line:?}");
        };
        let mut fields = fields.clone();
        fields.retain(|(name, _)| name != "at_ms");
        fields
    };
    assert_eq!(said(&seen[0]), said(&owned[0]), "the same words to both");
    let said = said(&seen[0]);
    let names: Vec<&str> = said.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["kind", "text", "at"], "and nothing else is said");
}

/// A Sensor Spire's licence is earned by a loss, so its award is told no sooner
/// than the loss (M7's `sense1d-pulse`; `sensing.md`, section 7). Where the
/// Stake fell out of touch, the recap, the feed, the briefing and the editor's
/// locks say nothing of it, and the next Lull tells both, the loss first. Where
/// the seat knows of a loss that earned it, the recap tells it at once.
#[test]
fn an_award_is_told_no_sooner_than_the_loss_that_earned_it() {
    /// What the raider takes: the post, a Resonance Spire of the post's, or a
    /// Stake no cable ever joined.
    #[derive(Clone, Copy, Debug)]
    enum Lost {
        Post,
        Spire,
        Alone,
    }
    const AWARD: &str = "licence_awarded";
    // Whether the post is joined to the core, what is lost, in order, and
    // whether the award is told at once.
    let cases = [
        (false, vec![Lost::Post], false),
        (false, vec![Lost::Spire], false),
        (true, vec![Lost::Post], true),
        (true, vec![Lost::Spire], true),
        (true, vec![Lost::Post, Lost::Alone], true),
        (true, vec![Lost::Alone, Lost::Post], true),
    ];
    for (joined, falls, at_once) in cases {
        let mut ids = None;
        let (mut surface, scene) = cut_off_with(30_000, |world, scene| {
            // Only where it is to fall: three Stakes at the settlement earn the Radio
            // Mast's licence, another award.
            let alone = falls.iter().any(|lost| matches!(lost, Lost::Alone));
            let alone = alone.then(|| {
                let place = out(world, FAR, -FAR);
                world
                    .place_beacon_directly(ME, place, MandateKind::Build, PRIORITY_NORMAL)
                    .expect("room for a Stake")
            });
            let beside = out(world, POST, 4);
            let spire = world
                .raise_structure(ME, scene.ours, StructureKind::ResonanceSpire, beside)
                .expect("room for a Spire");
            let by = out(world, POST + 6, 0);
            let raider = world.field_unit(THEM, scene.theirs, UnitKind::Raider, by);
            ids = Some((alone, spire, raider.expect("room for a raider")));
        });
        let (alone, spire, raider) = ids.expect("the scene was made");
        let raider = AssetId::of_unit(raider).expect("a unit's asset id");
        let token = seat_token(&mut surface, 0);
        let locks = |surface: &mut Surface| {
            let answer = call(surface, &token, "get_vocabulary", "{}");
            let Json::Object(mut fields) = result(&answer, "get_vocabulary") else {
                panic!("the vocabulary is an object");
            };
            // The footer says which phase it is.
            fields.retain(|(name, _)| name != "_status");
            fields
        };
        let locked = locks(&mut surface);
        begin(&mut surface);
        if joined {
            set_gap(&mut surface, &scene, true);
        }
        step(&mut surface, 14);
        for lost in &falls {
            let target = match lost {
                Lost::Post => DamageTarget::Beacon(scene.ours),
                Lost::Spire => DamageTarget::Structure(spire),
                Lost::Alone => DamageTarget::Beacon(alone.expect("it was raised")),
            };
            let host = surface.host_mut().expect("a hosted match");
            host.file_damage(DamageOrder {
                target,
                amount: Damage::new(i64::from(i32::MAX)).expect("a positive amount"),
                by: THEM,
                source: Some(raider),
            })
            .expect("the damage queue took the order");
            step(&mut surface, 1);
        }
        let case = format!("joined: {joined}, falls: {falls:?}");
        let recap = |surface: &mut Surface| {
            let answer = result(&call(surface, &token, "get_recap", "{}"), "get_recap");
            let said = text_of(&answer, "prose").contains("Licence awarded: Sensor Spire.");
            assert_eq!(answer.get("licences_awarded").is_some(), said, "{case}");
            said
        };

        to_the_recap(&mut surface);
        let told = lines(&mut surface, &token, AWARD).len();
        assert_eq!(told, usize::from(at_once), "{case}");
        assert_eq!(recap(&mut surface), at_once, "{case}");
        let held = !briefing(&mut surface, &token).licences_held.is_empty();
        assert_eq!(held, at_once, "{case}");
        assert_eq!(locks(&mut surface) != locked, at_once, "{case}");

        assert!(surface.end_recap().expect("the recap ends"));
        surface.open_lull().expect("the next Lull");
        let feed = whole_feed(&mut surface, &token).events;
        let at = |kind: &str| feed.iter().rposition(|line| line.kind == kind);
        let award = at(AWARD).expect("told by now");
        let awards = feed.iter().filter(|line| line.kind == AWARD).count();
        assert_eq!(awards, 1, "once, {case}");
        if !at_once {
            assert!(at("loss_reported").expect("the loss") < award, "{case}");
        }
        assert!(recap(&mut surface), "{case}");
        assert_eq!(briefing(&mut surface, &token).licences_held.len(), 1);
        assert_ne!(locks(&mut surface), locked, "{case}");
    }
}
