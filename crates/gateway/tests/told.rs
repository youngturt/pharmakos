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
use pharmakos_proto::json::Json;
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::sight::Target;
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitId, UnitKind};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, World};
use support::{array_of, call, edited, result, seat_token, step, text_of, view, view_pages};

const ME: SeatId = SeatId::new(0);
const THEM: SeatId = SeatId::new(1);

/// A Push long enough for a scout to walk home from [`FAR`]: 1 200 ticks.
const LONG_PUSH_MS: i32 = 60_000;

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
/// longer axis of the line.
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
    let host = surface.host_mut().expect("a hosted match");
    host.file_damage(DamageOrder {
        target: DamageTarget::Beacon(beacon),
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
        scene = Some(CutOff {
            ours,
            theirs,
            their_column,
            gap,
        });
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

/// Until `sense2-push`, the seat's own things are drawn live wherever they
/// stand: a scout in the field, a Stake no cable joins and a wall beside it,
/// with their state, in a Push and in the Lull after it (decisions-log item
/// 351 (4)). The wall is built after the view is attached, where nothing that
/// tells the seat sees its column, so only the owner rule draws it.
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
    let (wall_at, wall) = {
        let world = surface.host().expect("a match").world();
        let [x, y, _] = out(world, FAR + 4, 2).map(Fx::floor_voxels);
        let z = world
            .voxels()
            .top_solid_z(x, y)
            .expect("ground by the post")
            + 1;
        (
            [x, y, z],
            Material::wall(ME, false).expect("seat 0 builds walls"),
        )
    };
    surface
        .host_mut()
        .expect("a hosted match")
        .file_voxel_edit(VoxelEdit::Set {
            at: wall_at,
            material: wall,
            by: Some(ME),
        })
        .expect("the wall is filed");
    step(&mut surface, 2);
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
    assert!(stakes.iter().all(|stake| stake.get("hp").is_some()));
    let units = drawn(&mut surface, &token, "unit", ME);
    let scouts: Vec<&Json> = units
        .iter()
        .filter(|unit| text_of(unit, "subtype") == "scout")
        .collect();
    assert_eq!(scouts.len(), 1, "the scout in the field: {units:?}");
    assert!(scouts[0].get("hp").is_some(), "with its hit points");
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
    assert_eq!(
        voxel_shown(&mut surface, &token, wall_at),
        Some(wall.raw()),
        "in the Lull it is drawn as it stands"
    );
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
/// a cut-off Stake is not drawn, a join sends it, and a cut takes it back to
/// the ground the map was made with. This holds what the key is for, end to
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

    for whole in [true, false] {
        set_gap(&mut surface, &scene, whole);
        let pages = view_pages(&mut surface, &token, &cursor);
        let want = if whole { Material::AIR.raw() } else { made };
        assert_eq!(
            voxel_in(&pages, hole),
            Some(want),
            "the ground by the post is sent again, joined: {whole}"
        );
        cursor = text_of(pages.last().expect("a page"), "next_cursor");
    }
}
