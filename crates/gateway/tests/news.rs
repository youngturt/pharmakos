// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! News carried home (M7's `sense1b3`; `docs/design/sensing.md`, section 7;
//! decisions-log items 337 (2), 351 (4), 371 and 372): a seat reads what a
//! machine of its own did or saw once that machine is in touch again. In a Lull
//! it knows its own state, and never an enemy's part of what one out of touch
//! did. What falls with the last machine that knew it is never told.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

mod support;

use pharmakos_gateway::error::Code;
use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::held::{Machine, Part, Placing, placing};
use pharmakos_gateway::host::{Host, Settings};
use pharmakos_gateway::probation::Preset;
use pharmakos_gateway::save::{Boundary, Continuation};
use pharmakos_gateway::surface::Surface;
use pharmakos_gateway::surface::last_push::LastPush;
use pharmakos_gateway::token::Token;
use pharmakos_proto::gp::api::v1::{
    Event as Line, GetBriefingResponse, GetRecapResponse, GetSegmentFeedResponse, GetViewResponse,
    RememberedContact,
};
use pharmakos_proto::gp::v1::{Licence, Voxel};
use pharmakos_proto::json::Json;
use pharmakos_sim::attack::{Aim, AttackSettings, Phase};
use pharmakos_sim::audit::{final_audit, line_of};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::events::{CardSkipped, Event, EventKind, KillingShot};
use pharmakos_sim::holdfast::{Grade, Press};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Tick};
use pharmakos_sim::rote::{Act, Card, Machine as Gunner, Reading};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::study::Line as Study;
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::tamper::Mark;
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, World};
use support::{call, edited, edited_from, result, seat_token, step};

const ME: SeatId = SeatId::new(0);
const THEM: SeatId = SeatId::new(1);

/// A Push long enough for a unit to walk home from [`FAR`]: 1 200 ticks.
const LONG_PUSH_MS: i32 = 60_000;

/// A Push that closes while a unit sent out is still out: 100 ticks.
const SHORT_PUSH_MS: i32 = 5_000;

/// Past the core's sphere, its commander's sight and everything homed to it.
const FAR: i32 = 60;

/// Where the reader's Stake in the field stands: past the core's sphere, near
/// enough that a tick lays its cable.
const POST: i32 = 34;

/// A Push long enough for a scout to bring word of a Stake and a force to go
/// there and back.
const RAID_PUSH_MS: i32 = 120_000;

/// When a force leaves for an enemy Stake its own Stake is told of meanwhile.
const SCOUTED_MS: i32 = 25_000;

/// Half way there, where its cable is dug out: inside the core's sphere.
const HALF_WAY: i32 = 17;

/// A Stake that starts no fight: `MandateSettings.Roe`'s hold fire.
const QUIET: Common = Common {
    roe: 1,
    retreat_hp_pct: 0,
};

/// `MandateSettings.Roe`'s free fire, which an attack launches on.
const FREE_FIRE: Common = Common {
    roe: 3,
    retreat_hp_pct: 0,
};

// ---------------------------------------------------------------------------
// The scenes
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
        .map(|(id, _)| BeaconId::new(*id))
        .min_by_key(|beacon| beacon.raw())
        .expect("a core")
}

fn place_of_beacon(world: &World, beacon: BeaconId) -> [Fx; 3] {
    world.beacons().positions()[world.beacons().row_of(beacon).expect("a beacon").index()]
}

/// Where a thing stands `d` voxels from the reader's core towards the enemy's,
/// `aside` voxels to the side of that line, along its longer axis.
fn out(world: &World, d: i32, aside: i32) -> [Fx; 3] {
    let [ax, ay, _] = place_of_beacon(world, core(world, ME)).map(Fx::floor_voxels);
    let [bx, by, _] = place_of_beacon(world, core(world, THEM)).map(Fx::floor_voxels);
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

fn stake(
    world: &mut World,
    seat: SeatId,
    (d, aside): (i32, i32),
    mandate: MandateKind,
) -> BeaconId {
    let at = out(world, d, aside);
    let id = world
        .place_beacon_directly(seat, at, mandate, PRIORITY_NORMAL)
        .expect("room for a Stake");
    world.set_common(id, QUIET);
    id
}

fn unit(world: &mut World, home: BeaconId, kind: UnitKind, (d, aside): (i32, i32)) -> UnitId {
    let at = out(world, d, aside);
    let row = world.beacons().row_of(home).expect("its home").index();
    let seat = SeatId::new(world.beacons().seats()[row]);
    world
        .field_unit(seat, home, kind, at)
        .expect("room for a unit")
}

/// The reader's Stake at [`POST`], joined to its core by a whole cable, and every
/// core holding its fire.
fn a_joined_post(world: &mut World, mandate: MandateKind) -> BeaconId {
    for seat in [ME, THEM] {
        let core = core(world, seat);
        world.set_common(core, QUIET);
    }
    let post = stake(world, ME, (POST, 0), mandate);
    let home = core(world, ME);
    assert!(world.lay_cable_directly(ME, home, post), "it is laid");
    steps(world, 2);
    assert!(world.is_cable_whole(0), "and whole");
    post
}

/// The voxel of cable half way to the post.
fn half_way(world: &World) -> [i32; 3] {
    let [x, y, _] = out(world, HALF_WAY, 0).map(Fx::floor_voxels);
    (0..256)
        .rev()
        .map(|z| [x, y, z])
        .find(|voxel| world.voxels().get(*voxel).and_then(Material::cable_of) == Some(ME))
        .expect("a cable voxel half way")
}

/// The reader's gun at a Stake whose cable is cut, and what stands by it.
struct Scene {
    post: BeaconId,
    gun: AssetId,
    /// An enemy scout beside the gun, which only the post's machines see.
    victim: UnitId,
    /// A drone of the reader's, homed to the post.
    drone: UnitId,
    /// The voxel missing from the cable.
    gap: [i32; 3],
}

fn a_cut_off_gun(segment_ms: i32) -> (Surface, Scene) {
    let mut scene = None;
    let surface = edited(segment_ms, |world| {
        let post = a_joined_post(world, MandateKind::Build);
        let gap = half_way(world);
        world
            .request_voxel_edit(VoxelEdit::Set {
                at: gap,
                material: Material::DIRT,
                by: None,
            })
            .expect("the dig is filed");
        steps(world, 2);
        assert!(!world.is_cable_whole(0), "cut");
        let at = out(world, POST + 4, 0);
        let gun = world
            .raise_structure(ME, post, StructureKind::Autocannon, at)
            .expect("room for a gun");
        // It shoots only what a test has it shoot.
        world
            .install_rote(
                post,
                Gunner::Structure(StructureKind::Autocannon),
                &[Card {
                    when: Reading::MotionInReach,
                    act: Act::HoldFire,
                }],
            )
            .expect("room for its rote");
        let drone = unit(world, post, UnitKind::RepairDrone, (POST, 2));
        let theirs = core(world, THEM);
        let victim = unit(world, theirs, UnitKind::Scout, (POST + 8, 0));
        scene = Some(Scene {
            post,
            gun: AssetId::of_structure(gun).expect("an id"),
            victim,
            drone,
            gap,
        });
    });
    (surface, scene.expect("the scene was made"))
}

fn world_of(surface: &Surface) -> &World {
    surface.host().expect("a match").world()
}

fn begin(surface: &mut Surface) {
    assert!(surface.begin_push().expect("a hosted match"), "the Push");
}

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

/// Everything `target` has, dealt by `by`'s `source`, and the tick that lands it.
fn strike(surface: &mut Surface, target: DamageTarget, by: SeatId, source: Option<AssetId>) {
    surface
        .host_mut()
        .expect("a hosted match")
        .file_damage(DamageOrder {
            target,
            amount: Damage::new(i64::from(i32::MAX)).expect("a positive amount"),
            by,
            source,
        })
        .expect("the damage queue took the order");
    step(surface, 1);
}

fn assert_fell(surface: &Surface, unit: UnitId) {
    assert!(world_of(surface).units().row_of(unit).is_err(), "it fell");
}

/// The gun's own killing shot.
fn shoot(surface: &mut Surface, scene: &Scene) {
    strike(
        surface,
        DamageTarget::Unit(scene.victim),
        ME,
        Some(scene.gun),
    );
}

/// Lay the missing voxel, and let the tick that reads the network end.
fn join(surface: &mut Surface, scene: &Scene) {
    surface
        .host_mut()
        .expect("a hosted match")
        .file_voxel_edit(VoxelEdit::Set {
            at: scene.gap,
            material: Material::cable(ME).expect("seat 0 lays cable"),
            by: None,
        })
        .expect("the edit is filed");
    step(surface, 2);
    assert!(world_of(surface).is_cable_whole(0), "the network reads it");
}

// ---------------------------------------------------------------------------
// What the seat reads
// ---------------------------------------------------------------------------

fn feed(surface: &mut Surface, token: &Token) -> Vec<Line> {
    let answer = result(
        &call(
            surface,
            token,
            "get_segment_feed",
            r#"{"detail":"full","limit":256}"#,
        ),
        "get_segment_feed",
    );
    pharmakos_proto::json::decode_json::<GetSegmentFeedResponse>(&support::canonical_answer(
        "gp.api.v1.GetSegmentFeedResponse",
        &answer,
    ))
    .expect("the schema's own message")
    .events
}

fn of_kind(surface: &mut Surface, token: &Token, kind: &str) -> Vec<Line> {
    let mut lines = feed(surface, token);
    lines.retain(|line| line.kind == kind);
    lines
}

fn recap(surface: &mut Surface, token: &Token) -> GetRecapResponse {
    let answer = result(&call(surface, token, "get_recap", "{}"), "get_recap");
    pharmakos_proto::json::decode_json(&support::canonical_answer(
        "gp.api.v1.GetRecapResponse",
        &answer,
    ))
    .expect("the schema's own message")
}

/// The seat's own kills and what they were worth, as the recap tells them.
fn kills(surface: &mut Surface, token: &Token) -> (u32, i32) {
    let tally = recap(surface, token).tally.expect("a tally");
    (tally.kills, tally.value_destroyed_dollars)
}

/// Seat 0's displayed score but for its `$`, which is always as it stands, and
/// its rank.
fn placed(surface: &mut Surface, token: &Token) -> (i64, u32) {
    let answer = result(&call(surface, token, "get_briefing", "{}"), "get_briefing");
    let standing = pharmakos_proto::json::decode_json::<GetBriefingResponse>(
        &support::canonical_answer("gp.api.v1.GetBriefingResponse", &answer),
    )
    .expect("the schema's own message")
    .standing
    .expect("a standing");
    let dollars = world_of(surface).treasury(ME).raw();
    (i64::from(standing.score) - dollars, standing.rank)
}

/// [`placed`], as the final audit has it now.
fn audited(surface: &Surface) -> (i64, u32) {
    let world = world_of(surface);
    let audit = final_audit(world);
    let score = line_of(world, ME).score.raw() - world.treasury(ME).raw();
    (
        score,
        audit.rank_of(ME).expect("a sum").expect("a rank").get(),
    )
}

fn marks(surface: &mut Surface, token: &Token) -> Vec<Line> {
    of_kind(surface, token, "marked_against")
}

/// Whether the seat is told that a Stake of its own is in doubt, which the view
/// and the list of its Stakes say alike.
fn says_doubt(surface: &mut Surface, token: &Token) -> bool {
    let listed = result(&call(surface, token, "list_beacons", "{}"), "list_beacons");
    let (view, _) = support::view(surface, token, "");
    let says = |answer: &Json| pharmakos_proto::json::write(answer).contains("\"in_doubt\": true");
    assert_eq!(says(&listed), says(&view), "the view and the list agree");
    says(&listed)
}

fn remembered(surface: &mut Surface, token: &Token) -> Vec<RememberedContact> {
    let (page, _) = support::view(surface, token, "");
    pharmakos_proto::json::decode_json::<GetViewResponse>(&support::canonical_answer(
        "gp.api.v1.GetViewResponse",
        &page,
    ))
    .expect("the schema's own message")
    .remembered
}

fn voxel(at: [Fx; 3]) -> Voxel {
    let [x, y, z] = at.map(Fx::floor_voxels);
    Voxel { x, y, z }
}

/// No line of the feed tells of the enemy the gun shot.
fn assert_nothing_of_the_kill(surface: &mut Surface, token: &Token, when: &str) {
    for kind in ["killing_shot", "kill_credited", "unit_destroyed"] {
        assert_eq!(of_kind(surface, token, kind), [], "`{kind}`, {when}");
    }
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

/// A cut-off gun's kill is told when its cable is whole again, with when it
/// happened, and the credit for it with it.
#[test]
fn a_killing_shot_out_of_touch_is_told_when_its_machine_is() {
    let (mut surface, scene) = a_cut_off_gun(LONG_PUSH_MS);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    shoot(&mut surface, &scene);
    assert_fell(&surface, scene.victim);
    assert_nothing_of_the_kill(&mut surface, &token, "cut off");
    step(&mut surface, 20);
    assert_nothing_of_the_kill(&mut surface, &token, "still cut off");

    join(&mut surface, &scene);
    for kind in ["killing_shot", "kill_credited"] {
        let lines = of_kind(&mut surface, &token, kind);
        let [line] = lines.as_slice() else {
            panic!("one `{kind}`: {lines:?}");
        };
        let seen = line.seen_ms.expect("told later than it happened");
        assert!(
            (50 * 20..50 * 24).contains(&(line.at_ms - seen)),
            "{line:?}"
        );
        assert!(line.at.is_some(), "the gun saw where: {line:?}");
        assert_eq!(line.told_at, None, "a cable brought it: {line:?}");
    }
    to_the_recap(&mut surface);
    assert_eq!(kills(&mut surface, &token).0, 1);
}

/// In a Lull a seat knows its own state (decisions-log item 351 (4)): the drone
/// it lost at a cut-off Stake. What that Stake's gun shot is an enemy's part,
/// and neither the feed nor the recap says it happened, until the next Push
/// joins the cable.
#[test]
fn a_cut_off_guns_kill_is_not_told_in_the_lull() {
    let (mut surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    shoot(&mut surface, &scene);
    strike(&mut surface, DamageTarget::Unit(scene.drone), THEM, None);
    let lost = "A repair drone of seat 0 was lost out of touch.";
    let losses = |surface: &mut Surface, token: &Token| -> Vec<Line> {
        of_kind(surface, token, "loss_reported")
    };
    assert_eq!(losses(&mut surface, &token), []);
    to_the_recap(&mut surface);
    assert_eq!(losses(&mut surface, &token), [], "nor in the recap");
    let tally = |surface: &mut Surface, token: &Token| {
        let tally = recap(surface, token).tally.expect("a tally");
        (tally.kills, tally.value_destroyed_dollars, tally.losses)
    };
    assert_eq!(tally(&mut surface, &token), (0, 0, 0), "nor the kill");

    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    let told = losses(&mut surface, &token);
    let [line] = told.as_slice() else {
        panic!("one loss: {told:?}");
    };
    assert_eq!((line.text.as_str(), &line.at), (lost, &None), "{line:?}");
    assert_nothing_of_the_kill(&mut surface, &token, "in the Lull");
    assert_eq!(tally(&mut surface, &token), (0, 0, 1), "in its recap");

    begin(&mut surface);
    join(&mut surface, &scene);
    let shots = of_kind(&mut surface, &token, "killing_shot");
    assert_eq!(shots.len(), 1, "a Push later: {shots:?}");
    assert!(
        shots[0].seen_ms.is_some_and(|seen| seen < 0),
        "before this Push began: {shots:?}"
    );
    assert_eq!(kills(&mut surface, &token).0, 1, "and the record holds it");
}

/// A credit for a hit that was not the killing shot, or that came from no machine,
/// waits with whoever of its seat's saw the thing fall (item 361 (5)): the cut-off
/// post's machines here. Neither the Push nor the Lull tells it, and the cable
/// joined does.
#[test]
fn a_credit_waits_for_the_machine_that_saw_the_thing_fall() {
    for wounded_first in [false, true] {
        let (mut surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
        let token = seat_token(&mut surface, 0);
        begin(&mut surface);
        step(&mut surface, 1);
        let by = if wounded_first {
            surface
                .host_mut()
                .expect("a hosted match")
                .file_damage(DamageOrder {
                    target: DamageTarget::Unit(scene.victim),
                    amount: Damage::new(1).expect("a positive amount"),
                    by: ME,
                    source: Some(scene.gun),
                })
                .expect("filed");
            step(&mut surface, 1);
            THEM
        } else {
            ME
        };
        strike(&mut surface, DamageTarget::Unit(scene.victim), by, None);
        assert_fell(&surface, scene.victim);
        assert_nothing_of_the_kill(&mut surface, &token, "in the Push");
        next_lull(&mut surface);
        assert_nothing_of_the_kill(&mut surface, &token, "in the Lull");
        assert_eq!(kills(&mut surface, &token), (0, 0));
        begin(&mut surface);
        join(&mut surface, &scene);
        let told = of_kind(&mut surface, &token, "kill_credited");
        let [line] = told.as_slice() else {
            panic!("one credit: {told:?}");
        };
        assert!(line.at.is_some(), "the post saw where: {line:?}");
        assert_eq!(of_kind(&mut surface, &token, "killing_shot"), []);
        assert_eq!(kills(&mut surface, &token).0, 1);
    }
}

/// A credit for a thing no machine of its seat's saw fall is never told, however
/// long the match, and its count is what the recap leaves out.
#[test]
fn a_credit_nobody_saw_is_never_told() {
    let (surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let mut far = None;
    let mut surface = edited_from(&surface, SHORT_PUSH_MS, |world| {
        let theirs = core(world, THEM);
        far = Some(unit(world, theirs, UnitKind::Scout, (POST + 2 * FAR, 0)));
    });
    let far = far.expect("a scout far off");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    strike(&mut surface, DamageTarget::Unit(far), ME, None);
    assert_fell(&surface, far);
    next_lull(&mut surface);
    assert_nothing_of_the_kill(&mut surface, &token, "in the Lull");
    assert_eq!(kills(&mut surface, &token), (0, 0));
    begin(&mut surface);
    join(&mut surface, &scene);
    assert_nothing_of_the_kill(&mut surface, &token, "the post in touch");
    next_lull(&mut surface);
    assert_eq!(kills(&mut surface, &token), (0, 0), "nor a round later");
    let counted = world_of(&surface).tally(ME).expect("a tally").kills;
    assert_eq!(counted, 1, "the sim counts it");
    assert_eq!(surface.held_lines_dropped(), 0, "it took nobody's room");
}

/// A raider that comes home with its news on the very tick a Push closes tells it
/// to the commander at that Stake, as one that came a tick sooner does.
#[test]
fn a_unit_home_on_the_closing_tick_tells_the_commander_there() {
    let scene_of = |segment_ms: i32| {
        let (surface, scene) = a_cut_off_gun(segment_ms);
        let mut ids = None;
        let mut surface = edited_from(&surface, segment_ms, |world| {
            let commander = world.commander_of(ME).expect("a commander");
            let beside = out(world, POST, 1);
            assert!(world.place_unit_directly(commander, beside));
            let raider = unit(world, scene.post, UnitKind::Raider, (POST + FAR, 0));
            let theirs = core(world, THEM);
            let far = unit(world, theirs, UnitKind::Scout, (POST + FAR + 4, 0));
            ids = Some((raider, far));
        });
        let (raider, far) = ids.expect("the scene was made");
        let stand = r#"{"label":"stand","hold":{"ms":60000}}"#;
        seal(&mut surface, ME, stand);
        begin(&mut surface);
        step(&mut surface, 1);
        let source = AssetId::of_unit(raider).ok();
        strike(&mut surface, DamageTarget::Unit(far), ME, source);
        assert_fell(&surface, far);
        (surface, scene.post, raider)
    };
    let (mut watched, post, raider) = scene_of(LONG_PUSH_MS);
    let mut ticks = 2;
    while world_of(&watched).unit_stands_at(raider) != Some(post) {
        assert_eq!(step(&mut watched, 1), 1, "it walks home in time");
        ticks += 1;
    }
    assert!(ticks > 10, "it was out when it shot");
    for after in [0, 1] {
        let (mut surface, post, raider) = scene_of((ticks + after) * 50);
        let token = seat_token(&mut surface, 0);
        assert_eq!(of_kind(&mut surface, &token, "killing_shot"), []);
        to_the_recap(&mut surface);
        assert_eq!(
            world_of(&surface).unit_stands_at(raider),
            Some(post),
            "home as the Push closes, or a tick before"
        );
        let told = of_kind(&mut surface, &token, "killing_shot");
        assert_eq!(told.len(), 1, "{after} ticks after: {told:?}");
        assert_eq!(kills(&mut surface, &token).0, 1);
    }
}

/// Seals, for `seat`, a playbook of the one step `step`.
fn seal(surface: &mut Surface, seat: SeatId, step: &str) {
    let playbook = format!(
        concat!(
            r#"{{"schema_version":{{"major":1}},"meta":{{"title":"One step","author_kind":"HUMAN"}},"#,
            r#""kind":"PLAYBOOK","declarative":{{"route":[{}]}},"#,
            r#""fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
        ),
        step
    );
    let token = seat_token(surface, seat.raw());
    let text = pharmakos_proto::json::write(&Json::String(playbook));
    let asked = format!(r#"{{"playbook_jsonc":{}}}"#, text.trim_end());
    let sealed = result(&call(surface, &token, "submit_plan", &asked), "submit_plan");
    assert_eq!(
        sealed.get("accepted"),
        Some(&Json::Bool(true)),
        "{sealed:?}"
    );
}

/// Seals, for the enemy, the strip of the gun at `at` that its own editor writes.
fn seal_a_strip(surface: &mut Surface, at: [i32; 3]) {
    let token = seat_token(surface, 1);
    let [x, y, z] = at;
    let asked = format!(r#"{{"at":{{"x":{x},"y":{y},"z":{z}}},"act":"strip_machine"}}"#);
    let answer = support::canonical_answer(
        "gp.api.v1.ComposeTamperResponse",
        &result(
            &call(surface, &token, "compose_tamper", &asked),
            "compose_tamper",
        ),
    );
    let Some(Json::String(stake)) = answer.get("beacon_id") else {
        panic!("a Stake: {answer:?}");
    };
    let row = pharmakos_proto::json::write(answer.get("row").expect("a row"));
    let strip = format!(
        r#"{{"label":"strip","interface":{{"beacon":{{"beacon_id":"{stake}"}},"rows":[{{"tamper":{}}}]}}}}"#,
        row.trim_end()
    );
    seal(surface, THEM, &strip);
}

/// An enemy's hand at a cut-off Stake is an enemy's part: the seat is not told of
/// the mark, nor shown the doubt, in the Push, the recap or the Lull, and both
/// come together when the cable is joined.
#[test]
fn a_hand_at_a_cut_off_stake_is_told_when_it_is_joined() {
    let (surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let gun = StructureId::new(scene.gun.index());
    let mut surface = edited_from(&surface, SHORT_PUSH_MS, |world| {
        let commander = world.commander_of(THEM).expect("a commander");
        let beside = out(world, POST + 6, 0);
        assert!(world.place_unit_directly(commander, beside));
    });
    let world = world_of(&surface);
    let row = world.structures().row_of(gun).expect("it stands").index();
    let at = world.structures().positions()[row].map(Fx::floor_voxels);
    seal_a_strip(&mut surface, at);
    let token = seat_token(&mut surface, 0);
    let told = |surface: &mut Surface| (marks(surface, &token).len(), says_doubt(surface, &token));
    begin(&mut surface);
    while !world_of(&surface).beacons().is_in_doubt(scene.post) {
        assert_eq!(step(&mut surface, 5), 5, "the post sees the hand in time");
    }
    assert_eq!(told(&mut surface), (0, false), "in the Push");
    to_the_recap(&mut surface);
    assert_eq!(told(&mut surface), (0, false), "in the recap");
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    assert_eq!(told(&mut surface), (0, false), "in the Lull");
    begin(&mut surface);
    join(&mut surface, &scene);
    assert_eq!(told(&mut surface), (1, true), "joined");
    let line = &marks(&mut surface, &token)[0];
    assert!(
        line.text
            .contains("The commander of seat 1 was seen at work"),
        "{line:?}"
    );
}

/// As a Push closes, a seat's commander tells it what the cut-off Stake it stands
/// by knows (item 351 (2)): its gun's kill, at that Stake, and in that Push's
/// recap.
#[test]
fn a_commander_beside_a_cut_off_gun_tells_its_kill_as_the_push_closes() {
    let (surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let mut surface = edited_from(&surface, SHORT_PUSH_MS, |world| {
        let commander = world.commander_of(ME).expect("a commander");
        let at = out(world, POST, 1);
        assert!(world.place_unit_directly(commander, at));
    });
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    shoot(&mut surface, &scene);
    step(&mut surface, 20);
    // The commander sees the scout fall, and not whose shot it was.
    assert_eq!(of_kind(&mut surface, &token, "killing_shot"), []);
    to_the_recap(&mut surface);
    let shots = of_kind(&mut surface, &token, "killing_shot");
    let [line] = shots.as_slice() else {
        panic!("one shot: {shots:?}");
    };
    let post = voxel(place_of_beacon(world_of(&surface), scene.post));
    assert_eq!(
        (line.at_ms, line.told_at),
        (SHORT_PUSH_MS, Some(post)),
        "{line:?}"
    );
    assert_eq!(kills(&mut surface, &token).0, 1);
}

/// What a House out of touch logs of its own Stake's machines is the seat's own
/// state (item 351 (4)): the mark and the doubt it left are told together, in
/// the Lull, and nothing the seat reads says either before.
#[test]
fn a_cut_off_stakes_doubt_is_told_with_the_mark_that_left_it() {
    let (surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let mut surface = edited_from(&surface, SHORT_PUSH_MS, |world| {
        assert!(world.press_directly(scene.post, Press::Vouch));
        let at = out(world, POST, -8);
        world
            .raise_house(ME, scene.post, at, Study::Judgement)
            .expect("room for a House");
        assert!(world.strip_directly(scene.post));
    });
    let token = seat_token(&mut surface, 0);
    let told = |surface: &mut Surface| (marks(surface, &token).len(), says_doubt(surface, &token));
    begin(&mut surface);
    step(&mut surface, 10);
    assert!(
        world_of(&surface).beacons().is_in_doubt(scene.post),
        "the House logged it"
    );
    assert_eq!(told(&mut surface), (0, false), "in the Push");
    to_the_recap(&mut surface);
    assert_eq!(told(&mut surface), (0, false), "in the recap");
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    assert_eq!(told(&mut surface), (1, true), "in the Lull");
}

/// Everything seat 0 has out of touch falls, and the gun's kill before it: the
/// final audit moves, and drops the seat's rank.
fn lose_the_post(surface: &mut Surface, scene: &Scene) {
    let before = audited(surface);
    assert_eq!(before.1, 1, "a Stake and a gun ahead");
    shoot(surface, scene);
    strike(surface, DamageTarget::Unit(scene.drone), THEM, None);
    strike(surface, DamageTarget::Beacon(scene.post), THEM, None);
    let now = audited(surface);
    assert!(now.0 < before.0 && now.1 == 2, "{before:?} to {now:?}");
}

/// A seat's own score and rank in a Push are as it was last told (item 383
/// (14)): a kill, a loss and a fallen Stake that no machine brought word of move
/// neither, while the Push plays and in its recap; one its core sees moves its
/// score at once.
#[test]
fn a_loss_nobody_told_of_moves_neither_score_nor_rank() {
    let (surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let mut seen = None;
    let mut surface = edited_from(&surface, SHORT_PUSH_MS, |world| {
        let home = core(world, ME);
        seen = Some(unit(world, home, UnitKind::RepairDrone, (4, 0)));
    });
    let token = seat_token(&mut surface, 0);
    let lull = placed(&mut surface, &token);
    assert_eq!(lull, audited(&surface), "a Lull's is the audit's");
    begin(&mut surface);
    step(&mut surface, 1);
    let opened = placed(&mut surface, &token);
    lose_the_post(&mut surface, &scene);
    assert_eq!(placed(&mut surface, &token), opened, "in the Push");
    let seen = seen.expect("a drone at the core");
    strike(&mut surface, DamageTarget::Unit(seen), THEM, None);
    let told = placed(&mut surface, &token);
    assert!(told.0 < opened.0, "its core saw that one: {told:?}");
    assert_eq!(told.1, opened.1, "and the other seat's score is the Lull's");
    // What the core makes since is told and audited alike.
    let untold = told.0 - audited(&surface).0;
    to_the_recap(&mut surface);
    let recap = placed(&mut surface, &token);
    assert_eq!(recap.0 - audited(&surface).0, untold, "in the recap");
    assert_eq!(recap.1, told.1);
}

/// The band the next BMI is forecast at is a rank as well: a loss of the seat's
/// own that nobody told it of, and the fall of the Stakes ahead of it that
/// nobody saw, move neither it nor the seat's place, in the Push or the recap.
#[test]
fn a_fall_nobody_told_of_moves_no_band() {
    fn forecast(surface: &mut Surface, token: &Token) -> Json {
        let answer = call(surface, token, "get_economy_forecast", "{}");
        let told = result(&answer, "get_economy_forecast");
        told.get("bmi_next_dollars").expect("a forecast").clone()
    }
    // Its own, which put it ahead.
    let (mut surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let token = seat_token(&mut surface, 0);
    let ahead = forecast(&mut surface, &token);
    begin(&mut surface);
    step(&mut surface, 1);
    lose_the_post(&mut surface, &scene);
    assert_eq!(forecast(&mut surface, &token), ahead, "in the Push");
    to_the_recap(&mut surface);
    assert_eq!(forecast(&mut surface, &token), ahead, "in the recap");
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    let behind = forecast(&mut surface, &token);
    assert_ne!(behind, ahead, "the Lull settles it");

    // The other seat's, which put the seat behind.
    let (from, _) = a_cut_off_gun(SHORT_PUSH_MS);
    let mut far = Vec::new();
    let mut scene_of = || {
        edited_from(&from, SHORT_PUSH_MS, |world| {
            far = [POST + FAR, POST + FAR + 12, POST + FAR + 24]
                .map(|d| stake(world, THEM, (d, 0), MandateKind::Build))
                .to_vec();
        })
    };
    // The same match twice, but for the fall.
    let mut quiet = scene_of();
    let mut fallen = scene_of();
    let tokens = [&mut quiet, &mut fallen].map(|surface| {
        let token = seat_token(surface, 0);
        begin(surface);
        step(surface, 1);
        token
    });
    let [quiet_token, token] = &tokens;
    let place = placed(&mut fallen, token);
    assert_eq!(place.1, 2, "three Stakes behind");
    assert_eq!(forecast(&mut fallen, token), behind);
    placed(&mut quiet, quiet_token);
    forecast(&mut quiet, quiet_token);
    for one in far {
        strike(&mut fallen, DamageTarget::Beacon(one), THEM, None);
        step(&mut quiet, 1);
    }
    assert_eq!(audited(&fallen).1, 1, "ahead, as the world stands");
    assert_eq!(placed(&mut fallen, token), place, "in the Push");
    assert_eq!(forecast(&mut fallen, token), behind, "in the Push");
    placed(&mut quiet, quiet_token);
    forecast(&mut quiet, quiet_token);
    // A tick's own calls.
    step(&mut fallen, 1);
    step(&mut quiet, 1);
    for (method, asked) in [
        ("get_status", "{}"),
        ("get_briefing", "{}"),
        ("get_economy_forecast", "{}"),
        ("get_map_summary", "{}"),
        ("list_beacons", "{}"),
        ("get_beacon", r#"{"beacon_id":"b_00"}"#),
        ("get_view", "{}"),
    ] {
        let told = result(&call(&mut fallen, token, method, asked), method);
        let without = result(&call(&mut quiet, quiet_token, method, asked), method);
        assert!(told == without, "{method} moved: {told:?}, not {without:?}");
    }
}

/// With the fog lifted there is nothing untold: the forecast's band moves with
/// the fall of a seat, where a fogged seat's stays as last told.
#[test]
fn a_seat_with_no_fog_is_forecast_by_the_ladder_as_it_stands() {
    for casual in [false, true] {
        let mut surface = if casual {
            support::hosted_casual(3, SHORT_PUSH_MS, 3)
        } else {
            support::hosted(3, SHORT_PUSH_MS, 3)
        };
        let token = seat_token(&mut surface, 0);
        let forecast = |surface: &mut Surface| {
            let answer = call(surface, &token, "get_economy_forecast", "{}");
            let told = result(&answer, "get_economy_forecast");
            told.get("bmi_next_dollars").expect("a forecast").clone()
        };
        let before = forecast(&mut surface);
        begin(&mut surface);
        step(&mut surface, 1);
        let fallen = support::core_beacon(&surface, 2).0;
        strike(&mut surface, DamageTarget::Beacon(fallen), THEM, None);
        to_the_recap(&mut surface);
        let after = forecast(&mut surface);
        assert_eq!(after != before, casual, "{before:?} to {after:?}");
    }
}

/// A wall of the seat's own is its own knowledge, out of touch as in it: no
/// Build target is anchored in the wall its map draws.
#[test]
fn no_target_stands_in_the_seats_own_wall_out_of_touch() {
    let (surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let mut wall = [0; 3];
    let mut surface = edited_from(&surface, SHORT_PUSH_MS, |world| {
        let [x, y, z] = out(world, POST + 2, 4).map(Fx::floor_voxels);
        wall = [x, y, z];
        for z in z..z + 3 {
            world
                .request_voxel_edit(VoxelEdit::Set {
                    at: [x, y, z],
                    material: Material::wall(ME, false).expect("a wall"),
                    by: Some(ME),
                })
                .expect("the wall is filed");
        }
        steps(world, 2);
    });
    let [x, y, z] = wall;
    let world = world_of(&surface);
    let told = world.column_told(ME, x, y).expect("told of the ground");
    assert_eq!(i32::from(told.top) + 1, z, "it was told of no wall there");
    assert!(world.beacons().row_of(scene.post).is_ok(), "b_01 stands");
    let token = seat_token(&mut surface, 0);
    let mut ask = |x: i32| {
        let asked = format!(
            r#"{{"beacon_id":"b_01","blueprint_id":"sentry","at":{{"x":{x},"y":{y},"z":{z}}}}}"#
        );
        call(&mut surface, &token, "compose_build_target", &asked)
    };
    let refused = format!("{:?}", ask(x));
    assert!(refused.contains("a wall stands"), "{refused}");
    let beside = ask(x + 2);
    assert!(beside.get("result").is_some(), "{beside:?}");

    // Another seat's wall on top of it, untold, changes nothing.
    let mut surface = edited_from(&surface, SHORT_PUSH_MS, |world| {
        wall_up(world, [x, y, z + 3], Material::wall(THEM, false));
        steps(world, 2);
    });
    let refused = format!("{:?}", ask_for_a_sentry(&mut surface, wall));
    assert!(refused.contains("a wall stands"), "{refused}");
}

/// A wall of the seat's own in a hole it was not told of lies below the ground its
/// map draws: the target stands on that ground, whether the hole is there or not,
/// and the answer tells of none.
#[test]
fn a_target_tells_nothing_of_an_untold_hole() {
    let (surface, _) = a_cut_off_gun(SHORT_PUSH_MS);
    let mut at = [0; 3];
    let mut surface = edited_from(&surface, SHORT_PUSH_MS, |world| {
        let [x, y, z] = out(world, POST + 2, 4).map(Fx::floor_voxels);
        at = [x, y, z];
        for z in z - 4..z {
            wall_up(world, [x, y, z], Some(Material::AIR));
        }
        steps(world, 2);
        for z in z - 4..z - 1 {
            wall_up(world, [x, y, z], Material::wall(ME, false));
        }
        steps(world, 2);
        let told = world.column_told(ME, x, y).expect("told of the ground");
        assert_eq!(i32::from(told.top) + 1, z, "it was told of no hole");
        assert_eq!(world.voxels().top_solid_z(x, y), Some(z - 2), "the wall");
    });
    let answer = ask_for_a_sentry(&mut surface, at);
    assert_eq!(anchored_at(&answer), Some(Json::Number(at[2].to_string())));
}

/// The height of the voxel a `compose_build_target` answer anchors in.
fn anchored_at(answer: &Json) -> Option<Json> {
    let told = result(answer, "compose_build_target");
    let voxel = told.get("target")?.get("anchor")?.get("voxel")?;
    voxel.get("z").cloned()
}

/// Set the voxel at `at` to `material`.
fn wall_up(world: &mut World, at: [i32; 3], material: Option<Material>) {
    world
        .request_voxel_edit(VoxelEdit::Set {
            at,
            material: material.expect("a wall"),
            by: None,
        })
        .expect("the edit is filed");
}

/// What `compose_build_target` answers for a Sentry of the post's at a voxel.
fn ask_for_a_sentry(surface: &mut Surface, [x, y, z]: [i32; 3]) -> Json {
    let token = seat_token(surface, 0);
    let asked = format!(
        r#"{{"beacon_id":"b_01","blueprint_id":"sentry","at":{{"x":{x},"y":{y},"z":{z}}}}}"#
    );
    call(surface, &token, "compose_build_target", &asked)
}

/// A wall of the seat's own that fell out of touch is off its map, and no Build
/// target is refused for it: the target is anchored on the ground it stood on.
#[test]
fn a_target_stands_where_the_seats_own_wall_stood() {
    let mut at = [0; 3];
    let mut gap = [0; 3];
    let mut surface = edited(SHORT_PUSH_MS, |world| {
        a_joined_post(world, MandateKind::Build);
        gap = half_way(world);
        let [x, y, z] = out(world, POST + 2, 4).map(Fx::floor_voxels);
        at = [x, y, z];
        for z in z..z + 3 {
            wall_up(world, [x, y, z], Material::wall(ME, false));
        }
        steps(world, 2);
    });
    let [x, y, z] = at;
    let edit = |surface: &mut Surface, at: [i32; 3], material: Material| {
        let edit = VoxelEdit::Set {
            at,
            material,
            by: None,
        };
        let host = surface.host_mut().expect("a hosted match");
        host.file_voxel_edit(edit).expect("the edit is filed");
    };
    begin(&mut surface);
    step(&mut surface, 40);
    edit(&mut surface, gap, Material::DIRT);
    step(&mut surface, 5);
    for z in z..z + 3 {
        edit(&mut surface, [x, y, z], Material::AIR);
    }
    next_lull(&mut surface);
    let world = world_of(&surface);
    let told = world.column_told(ME, x, y).expect("told of the ground");
    assert_eq!(i32::from(told.top), z + 2, "it was told of the wall");
    assert_eq!(world.voxels().top_solid_z(x, y), Some(z - 1), "it is gone");
    let answer = ask_for_a_sentry(&mut surface, at);
    assert_eq!(anchored_at(&answer), Some(Json::Number(at[2].to_string())));
}

/// The Lull settles them: the seat knows its own again, and its place among the
/// others.
#[test]
fn the_lull_settles_them() {
    let (mut surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    lose_the_post(&mut surface, &scene);
    to_the_recap(&mut surface);
    assert_ne!(placed(&mut surface, &token), audited(&surface));
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    assert_eq!(placed(&mut surface, &token), audited(&surface));
}

/// What a Stake knew of the enemy falls with it, where nothing else of the
/// seat's knew it (item 337 (2)).
#[test]
fn a_fallen_stakes_enemy_news_falls_with_it() {
    let (mut surface, scene) = a_cut_off_gun(LONG_PUSH_MS);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    shoot(&mut surface, &scene);
    // Its drone would carry it off.
    strike(&mut surface, DamageTarget::Unit(scene.drone), THEM, None);
    strike(&mut surface, DamageTarget::Beacon(scene.post), THEM, None);
    step(&mut surface, 5);
    next_lull(&mut surface);
    assert_nothing_of_the_kill(&mut surface, &token, "in the Lull");
    begin(&mut surface);
    next_lull(&mut surface);
    assert_nothing_of_the_kill(&mut surface, &token, "nor a round later");
    assert_eq!(kills(&mut surface, &token), (0, 0), "nor in the count");
    assert_eq!(
        surface.held_lines_dropped(),
        0,
        "it fell, for no want of room"
    );
}

/// The reader's Attack Stake, its cable whole throughout, with `force` raiders
/// out by an enemy Stake it was sent to.
struct Attack {
    post: BeaconId,
    theirs: BeaconId,
    force: Vec<UnitId>,
}

fn an_attack(segment_ms: i32, force: u32) -> (Surface, Attack) {
    let mut scene = None;
    let surface = edited(segment_ms, |world| {
        let post = a_joined_post(world, MandateKind::Attack);
        let theirs = stake(world, THEM, (POST + FAR, 0), MandateKind::Build);
        // The post learns of the Stake from a scout that sees it as the Push
        // opens and walks home, before the force is due to leave.
        unit(world, post, UnitKind::Scout, (POST + 34, 0));
        let raiders = (0..force)
            .map(|at| {
                let aside = i32::try_from(at).expect("a few") * 2;
                unit(world, post, UnitKind::Raider, (POST, aside))
            })
            .collect();
        let settings = AttackSettings {
            aim: Aim::Beacon(theirs),
            launch_ms: Some(SCOUTED_MS),
            waves: 1,
            ..AttackSettings::default()
        };
        assert!(world.set_attack(post, settings, &[]), "an Attack row");
        world.set_common(post, FREE_FIRE);
        scene = Some(Attack {
            post,
            theirs,
            force: raiders,
        });
    });
    (surface, scene.expect("the scene was made"))
}

/// Step until the attack is in flight, or is no longer.
fn until_launched(surface: &mut Surface, scene: &Attack, launched: bool) {
    let in_flight = |surface: &Surface| {
        let attack = world_of(surface)
            .attack()
            .row_of(scene.post)
            .expect("a row");
        attack.phase == Phase::Launched
    };
    while in_flight(surface) != launched {
        assert_eq!(step(surface, 1), 1, "within the Push");
    }
}

/// The attack launches, and its force walks out of the post's sight.
fn launched(surface: &mut Surface, scene: &Attack) {
    until_launched(surface, scene, true);
    let lead = scene.force[0];
    for _ in 0..1_000 {
        let world = world_of(surface);
        let row = world.units().row_of(lead).expect("it lives").index();
        let [x, y, _] = world.units().positions()[row].map(Fx::floor_voxels);
        let [px, py, _] = place_of_beacon(world, scene.post).map(Fx::floor_voxels);
        if (x - px).abs().max((y - py).abs()) >= 36 {
            return;
        }
        assert_eq!(step(surface, 1), 1);
    }
    panic!("the force never left the post");
}

/// An attack's force knows how it went, and its Stake, joined to the core all
/// the while, does not: the line waits for a raider to come home, and says where
/// it came to.
#[test]
fn an_attack_that_ended_afar_is_told_when_the_force_is_home() {
    let (mut surface, scene) = an_attack(RAID_PUSH_MS, 2);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    launched(&mut surface, &scene);
    strike(&mut surface, DamageTarget::Beacon(scene.theirs), THEM, None);
    until_launched(&mut surface, &scene, false);
    assert_eq!(of_kind(&mut surface, &token, "attack_ended"), []);
    assert!(world_of(&surface).is_cable_whole(0), "its Stake in touch");
    let mut told = Vec::new();
    while told.is_empty() {
        assert_eq!(step(&mut surface, 5), 5, "a raider comes home in time");
        told = of_kind(&mut surface, &token, "attack_ended");
    }
    let [line] = told.as_slice() else {
        panic!("one end: {told:?}");
    };
    assert!(
        line.seen_ms.is_some_and(|seen| seen < line.at_ms),
        "{line:?}"
    );
    let home = voxel(place_of_beacon(world_of(&surface), scene.post));
    assert_eq!(line.told_at, Some(home), "{line:?}");
    assert!(
        line.text.contains("ended its attack: "),
        "whole, with why: {line:?}"
    );
}

/// The raider that knew how the attack ended falls on that very tick: another of the
/// raid, still in the field, brings the line, and nobody is told sooner.
#[test]
fn the_end_of_an_attack_waits_for_who_is_left_when_its_teller_falls() {
    // The attack ends on the tick its force sees that the Stake is gone.
    let raid = || {
        let (mut surface, scene) = an_attack(2 * RAID_PUSH_MS, 2);
        begin(&mut surface);
        launched(&mut surface, &scene);
        strike(&mut surface, DamageTarget::Beacon(scene.theirs), THEM, None);
        (surface, scene)
    };
    let (mut trial, scene) = raid();
    let gone = world_of(&trial).tick().raw();
    until_launched(&mut trial, &scene, false);
    let ends = world_of(&trial).tick().raw() - gone;
    let (mut surface, scene) = raid();
    let token = seat_token(&mut surface, 0);
    assert_eq!(step(&mut surface, ends - 1), ends - 1);
    until_launched(&mut surface, &scene, true);
    let [lead, other] = [scene.force[0], scene.force[1]];
    strike(&mut surface, DamageTarget::Unit(lead), THEM, None);
    let row = world_of(&surface).attack().row_of(scene.post);
    assert_eq!(row.expect("a row").phase, Phase::Gathering, "on that tick");
    assert_fell(&surface, lead);
    assert!(world_of(&surface).units().row_of(other).is_ok());
    for _ in 0..5 {
        assert_eq!(of_kind(&mut surface, &token, "attack_ended"), [], "afar");
        assert_eq!(step(&mut surface, 1), 1);
    }
    let mut told = Vec::new();
    while told.is_empty() {
        assert_eq!(step(&mut surface, 5), 5, "the other comes home in time");
        told = of_kind(&mut surface, &token, "attack_ended");
    }
    assert_eq!(told.len(), 1, "{told:?}");
}

/// A raid whose Stake fell goes on without it (`docs/design/sensing.md`, section
/// 3.4), and is homed to another Stake meanwhile: how it went is still its raiders'
/// to bring.
#[test]
fn an_attack_that_outlived_its_stake_is_told_when_a_raider_is_home() {
    // They walk to where the post stood and on to the core.
    let (mut surface, scene) = an_attack(2 * RAID_PUSH_MS, 2);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    launched(&mut surface, &scene);
    strike(&mut surface, DamageTarget::Beacon(scene.post), THEM, None);
    let on_its_raid = |surface: &Surface| {
        let forces = world_of(surface).attack().forces();
        let [force] = forces else {
            panic!("one force goes on: {forces:?}");
        };
        force.row.phase == Phase::Launched
    };
    assert!(on_its_raid(&surface));
    strike(&mut surface, DamageTarget::Beacon(scene.theirs), THEM, None);
    while on_its_raid(&surface) {
        assert_eq!(step(&mut surface, 1), 1, "it finds the place empty");
    }
    assert_eq!(of_kind(&mut surface, &token, "attack_ended"), []);
    let mut told = Vec::new();
    while told.is_empty() {
        assert_eq!(step(&mut surface, 5), 5, "a raider comes home in time");
        told = of_kind(&mut surface, &token, "attack_ended");
    }
    let [line] = told.as_slice() else {
        panic!("one end: {told:?}");
    };
    assert!(
        line.seen_ms.is_some_and(|seen| seen < line.at_ms),
        "{line:?}"
    );
    let core = core(world_of(&surface), ME);
    let home = voxel(place_of_beacon(world_of(&surface), core));
    assert_eq!(line.told_at, Some(home), "{line:?}");
}

/// A force with nobody left brings nothing: that its attack is over is the
/// seat's own state, told in the Lull, and where its target was is not.
#[test]
fn a_force_wiped_out_is_told_at_the_lull_and_not_where_its_target_was() {
    let (mut surface, scene) = an_attack(RAID_PUSH_MS, 2);
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    launched(&mut surface, &scene);
    for raider in &scene.force {
        strike(&mut surface, DamageTarget::Unit(*raider), THEM, None);
    }
    until_launched(&mut surface, &scene, false);
    assert_eq!(of_kind(&mut surface, &token, "attack_ended"), []);
    to_the_recap(&mut surface);
    assert_eq!(of_kind(&mut surface, &token, "attack_ended"), []);
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    let told = of_kind(&mut surface, &token, "attack_ended");
    let [line] = told.as_slice() else {
        panic!("one end: {told:?}");
    };
    assert_eq!((&line.at, &line.told_at), (&None, &None), "{line:?}");
    assert!(line.text.contains("ended its attack"), "{line:?}");
    assert_eq!(of_kind(&mut surface, &token, "loss_reported").len(), 2);
}

/// A unit that falls out of touch takes with it what it knew of the enemy; its
/// own loss is its seat's to know in the Lull.
#[test]
fn a_unit_that_falls_out_of_touch_tells_none_of_its_enemy_news() {
    let mut ids = None;
    let mut surface = edited(SHORT_PUSH_MS, |world| {
        for seat in [ME, THEM] {
            let core = core(world, seat);
            world.set_common(core, QUIET);
        }
        let (home, theirs) = (core(world, ME), core(world, THEM));
        let raider = unit(world, home, UnitKind::Raider, (FAR, 0));
        let victim = unit(world, theirs, UnitKind::Scout, (FAR + 4, 0));
        ids = Some((raider, victim));
    });
    let (raider, victim) = ids.expect("the scene was made");
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    let source = AssetId::of_unit(raider).ok();
    strike(&mut surface, DamageTarget::Unit(victim), ME, source);
    assert_fell(&surface, victim);
    assert_nothing_of_the_kill(&mut surface, &token, "in the field");
    strike(&mut surface, DamageTarget::Unit(raider), THEM, None);
    next_lull(&mut surface);
    assert_nothing_of_the_kill(&mut surface, &token, "in the Lull");
    assert_eq!(of_kind(&mut surface, &token, "loss_reported").len(), 1);
    assert_eq!(kills(&mut surface, &token), (0, 0));
}

/// The match resumed from `surface`'s own Lull save.
fn resumed(surface: &Surface, segment_ms: i32) -> Surface {
    let saved = surface.lull_save().expect("its Lull saves");
    let host = Host::open_from(
        &support::rules_json(),
        support::SEED,
        2,
        &Settings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round: None,
        },
        None,
    )
    .expect("a match");
    Surface::new(
        support::MATCH,
        support::SEED,
        host.rules().clone(),
        FogPolicy::fogged(),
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
    .expect("it resumes")
}

/// A line held as a round closes is in the save of the Lull after it, and is
/// told after a resume as it is without one, in every word.
#[test]
fn a_held_line_survives_a_save() {
    let (mut surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    begin(&mut surface);
    step(&mut surface, 1);
    shoot(&mut surface, &scene);
    next_lull(&mut surface);
    let mut again = resumed(&surface, SHORT_PUSH_MS);
    let mut told = Vec::new();
    for match_ in [&mut surface, &mut again] {
        let token = seat_token(match_, 0);
        assert_nothing_of_the_kill(match_, &token, "in the Lull");
        assert_eq!(kills(match_, &token), (0, 0));
        begin(match_);
        join(match_, &scene);
        let mut lines = of_kind(match_, &token, "killing_shot");
        lines.extend(of_kind(match_, &token, "kill_credited"));
        assert_eq!(lines.len(), 2, "{lines:?}");
        told.push((lines, kills(match_, &token)));
    }
    assert_eq!(told[0], told[1]);
}

/// The member of a save that holds the lines, written over by `edit`, read and
/// restored into the match it is of.
fn restored(surface: &mut Surface, edit: impl FnOnce(&mut Json)) -> Result<(), String> {
    let mut member = surface
        .last_push(Boundary::Lull)
        .expect("the last Push")
        .render();
    edit(&mut member);
    LastPush::parse(&member)
        .and_then(|last| surface.restore_last_push(Boundary::Lull, &last))
        .map_err(|error| {
            assert_eq!(error.code(), Code::InvalidArgument, "{}", error.message());
            error.message().to_owned()
        })
}

fn member<'a>(value: &'a mut Json, key: &str) -> &'a mut Json {
    let Json::Object(entries) = value else {
        panic!("an object: {value:?}");
    };
    entries
        .iter_mut()
        .find(|(name, _)| name == key)
        .map_or_else(|| panic!("no `{key}`"), |(_, value)| value)
}

fn held_lines(member_: &mut Json) -> &mut Vec<Json> {
    match member(member(member_, "held"), "lines") {
        Json::Array(lines) => lines,
        other => panic!("a list: {other:?}"),
    }
}

fn number(value: i64) -> Json {
    Json::Number(value.to_string())
}

/// A change to a save's `last_push` member.
type Edit = Box<dyn FnOnce(&mut Json)>;

/// Each shape a held line is refused in, with words of its refusal.
fn held_damages(
    now: i64,
    post: BeaconId,
    theirs: BeaconId,
) -> Vec<(&'static str, &'static str, Edit)> {
    let set = |key: &'static str, value: Json| -> Edit {
        Box::new(move |saved: &mut Json| *member(&mut held_lines(saved)[0], key) = value)
    };
    let stake = |id: i64| Json::Object(vec![(String::from("stake"), number(id))]);
    let post = i64::from(post.raw());
    let their_core = i64::from(theirs.raw());
    let text = |value: &str| Json::String(value.to_owned());
    vec![
        (
            "a kind told live",
            "no seat waits for",
            set("kind", text("ore_delivered")),
        ),
        (
            "a world line",
            "no seat waits for",
            set("kind", text("unit_destroyed")),
        ),
        (
            "a kind of no build's",
            "a kind the sim does not write",
            set("kind", text("x")),
        ),
        (
            "the seat's own part",
            "no seat waits for",
            set("kind", text("bench_lost")),
        ),
        (
            "a tick to come",
            "in the order they happened",
            set("tick", number(now + 1)),
        ),
        (
            "a tick past a count",
            "tick",
            set("tick", number(i64::from(u32::MAX) + 1)),
        ),
        (
            "nobody to bring it",
            "no unit or Stake",
            set("bearers", Json::Array(Vec::new())),
        ),
        (
            "a bearer twice",
            "for one twice",
            set("bearers", Json::Array(vec![stake(post), stake(post)])),
        ),
        (
            "an enemy's Stake",
            "no unit or Stake",
            set("bearers", Json::Array(vec![stake(their_core)])),
        ),
        (
            "a bearer of no kind",
            "neither a unit nor a Stake",
            set("bearers", Json::Array(vec![Json::Object(Vec::new())])),
        ),
        (
            "two coordinates",
            "three coordinates",
            set("at", Json::Array(vec![number(1), number(2)])),
        ),
        ("a seat of no match", "seat", set("seat", number(7))),
        ("a value unread", "cannot read", set("value", number(-1))),
        (
            "a flag that is not one",
            "neither true nor false",
            set("seen", number(1)),
        ),
    ]
}

/// The first held line made a mark against `stake` for the hand of `by`'s.
fn a_mark_of(by: SeatId, stake: BeaconId) -> Edit {
    let mark = Mark::HandSeen { by, machine: None };
    let subject = AssetId::of_beacon(stake).expect("an id").raw();
    Box::new(move |saved: &mut Json| {
        let line = &mut held_lines(saved)[0];
        *member(line, "kind") = Json::String(String::from("marked_against"));
        *member(line, "subject") = number(i64::from(subject));
        *member(line, "value") = number(mark.told(0));
    })
}

/// Each shape a held mark is refused in: the lines are `post`'s.
fn mark_damages(post: BeaconId, theirs: BeaconId) -> Vec<(&'static str, &'static str, Edit)> {
    let words = "not of another seat's hand";
    vec![
        ("a mark of its own hand", words, a_mark_of(ME, post)),
        (
            "a mark of no seat of the match",
            words,
            a_mark_of(SeatId::new(2), post),
        ),
        (
            "a mark against another Stake",
            words,
            a_mark_of(THEM, theirs),
        ),
    ]
}

/// Each shape the list of them is refused in, with words of its refusal.
fn list_damages() -> Vec<(&'static str, &'static str, Edit)> {
    vec![
        (
            "a key of no build's",
            "",
            Box::new(|saved| {
                if let Json::Object(entries) = &mut held_lines(saved)[0] {
                    entries.push((String::from("x"), Json::Null));
                }
            }),
        ),
        (
            "past a seat's room",
            "past the 256 a seat has room for",
            Box::new(|saved| {
                let lines = held_lines(saved);
                let line = lines[0].clone();
                lines.resize(257, line);
            }),
        ),
        (
            "more credit than the world counts",
            "more credit untold",
            Box::new(|saved| {
                *member(member(saved, "held"), "gone") = Json::Array(vec![Json::Object(vec![
                    (String::from("seat"), number(0)),
                    (String::from("kills"), number(9)),
                    (String::from("shared_kills"), number(0)),
                    (String::from("dollars"), number(0)),
                ])]);
            }),
        ),
        (
            "a list left out",
            "lines",
            Box::new(|saved| *member(saved, "held") = Json::Object(Vec::new())),
        ),
    ]
}

/// Held lines are outside input when a save is read: each shape the gateway
/// never writes is refused as a damaged file, and the good member still
/// restores after it.
#[test]
fn a_held_line_no_match_wrote_is_refused() {
    let (mut surface, scene) = a_cut_off_gun(SHORT_PUSH_MS);
    begin(&mut surface);
    step(&mut surface, 1);
    shoot(&mut surface, &scene);
    next_lull(&mut surface);
    assert_eq!(restored(&mut surface, |_| {}), Ok(()), "the good member");
    let now = i64::from(surface.time().tick.raw());
    let theirs = core(world_of(&surface), THEM);
    for (what, words, damage) in held_damages(now, scene.post, theirs)
        .into_iter()
        .chain(mark_damages(scene.post, theirs))
        .chain(list_damages())
    {
        let refused = restored(&mut surface, damage).expect_err(what);
        assert!(refused.contains(words), "{what}: {refused}");
        assert_eq!(restored(&mut surface, |_| {}), Ok(()), "after {what}");
    }
    assert_eq!(
        restored(&mut surface, a_mark_of(THEM, scene.post)),
        Ok(()),
        "a good mark"
    );
}

/// A seat's lines past its room let the oldest go, and each is counted.
#[test]
fn lines_past_a_seats_room_are_let_go_and_counted() {
    let (surface, scene) = a_cut_off_gun(LONG_PUSH_MS);
    // More enemy scouts by the gun than it has lines, a few at a time.
    let mut victims = Vec::new();
    let mut surface = edited_from(&surface, LONG_PUSH_MS, |world| {
        let theirs = core(world, THEM);
        for at in 0..140 {
            victims.push(unit(world, theirs, UnitKind::Scout, (POST + 6, at % 12)));
        }
    });
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    step(&mut surface, 1);
    for victim in &victims {
        strike(
            &mut surface,
            DamageTarget::Unit(*victim),
            ME,
            Some(scene.gun),
        );
    }
    // A shot and a credit each: 280 lines, 24 past the room.
    assert_eq!(surface.held_lines_dropped(), 24);
    join(&mut surface, &scene);
    to_the_recap(&mut surface);
    assert_eq!(
        kills(&mut surface, &token).0,
        128,
        "a kill nobody will tell of is not in the count"
    );
}

/// What a raider comes home with is one caption, which names the Stake it came
/// to, on the first line of it alone.
#[test]
fn a_homecoming_is_one_caption_and_names_its_stake() {
    let (surface, scene) = an_attack(RAID_PUSH_MS, 1);
    let mut surface = surface.with_preset(Preset::Custom, Some(ME));
    let token = seat_token(&mut surface, 0);
    begin(&mut surface);
    launched(&mut surface, &scene);
    // A raider brings the Stake down, and the attack ends with it.
    let lead = AssetId::of_unit(scene.force[0]).ok();
    strike(&mut surface, DamageTarget::Beacon(scene.theirs), ME, lead);
    until_launched(&mut surface, &scene, false);
    let late = |surface: &mut Surface| -> Vec<Line> {
        let mut lines = feed(surface, &token);
        lines.retain(|line| line.told_at.is_some());
        lines
    };
    while late(&mut surface).is_empty() {
        assert_eq!(step(&mut surface, 1), 1, "a raider comes home in time");
    }
    let told = late(&mut surface);
    assert!(
        told.len() >= 3,
        "the shot, its credit and the end: {told:?}"
    );
    let home = voxel(place_of_beacon(world_of(&surface), scene.post));
    assert!(
        told.iter().all(|line| line.told_at.as_ref() == Some(&home)),
        "{told:?}"
    );
    let captions: Vec<&str> = told
        .iter()
        .filter_map(|line| line.caption.as_deref())
        .collect();
    assert_eq!(captions, ["News came home to b_01."], "{told:?}");
}

/// A mark made no later than the tick the seat saw its contact's place empty is
/// answered with the looks, and brings no row back (item 372 (7)); one made
/// before, of a place not seen since, is told.
#[test]
fn a_mark_the_seat_has_seen_gone_makes_no_remembered_row() {
    for seen_gone in [true, false] {
        let mut ids = None;
        let mut surface = edited(LONG_PUSH_MS, |world| {
            let post = a_joined_post(world, MandateKind::Build);
            let theirs = stake(world, THEM, (POST + 20, 0), MandateKind::Build);
            let at = out(world, POST + 14, 0);
            let house = world
                .raise_structure(THEM, theirs, StructureKind::Generator, at)
                .expect("room for a building");
            steps(world, 6);
            let house_id = AssetId::of_structure(house).expect("an id");
            let home = core(world, ME);
            assert!(world.post_mark_directly(ME, house_id.raw(), home));
            ids = Some((post, house, house_id));
        });
        let (post, house, house_id) = ids.expect("the scene was made");
        let token = seat_token(&mut surface, 0);
        begin(&mut surface);
        step(&mut surface, 1);
        let fell = |surface: &mut Surface, target: DamageTarget| {
            strike(surface, target, SeatId::NEUTRAL, None);
        };
        if seen_gone {
            // It falls, and its ruin with it, in the post's sight.
            fell(&mut surface, DamageTarget::Structure(house));
            step(&mut surface, 6);
            assert!(
                world_of(&surface).struck_off(ME, house_id, false).is_some()
                    || world_of(&surface).struck_off(ME, house_id, true).is_some(),
                "the seat saw its place empty"
            );
        }
        fell(&mut surface, DamageTarget::Beacon(post));
        step(&mut surface, 6);
        let rows = remembered(&mut surface, &token);
        let told = rows.iter().any(|row| row.subtype == "generator");
        assert_eq!(told, !seen_gone, "{rows:?}");
    }
}

/// Every kind the sim's bus carries, by name, and when its line is told: a kind
/// this table does not name fails here until someone says who brings it, and
/// whose part it is. A kind placed by its value is placed here as value 0 of the
/// reader's own seat places it.
#[test]
fn every_private_kind_is_placed() {
    let named: Vec<(&str, Placing)> = PLACED
        .iter()
        .flat_map(|(when, kinds)| kinds.iter().map(|kind| (*kind, *when)))
        .collect();
    let mut missing = Vec::new();
    for kind in EventKind::ALL {
        let event = Event {
            tick: Tick::ZERO,
            seq: 0,
            kind,
            seat: Some(ME),
            subject: None,
            at: None,
            value: 0,
            told_at: None,
            knower: None,
        };
        match named.iter().find(|(name, _)| *name == kind.name()) {
            Some((name, when)) => assert_eq!(placing(&event), *when, "`{name}`"),
            None => missing.push(kind.name()),
        }
    }
    assert_eq!(missing, Vec::<&str>::new(), "placed in no row");
    assert_eq!(named.len(), EventKind::ALL.len(), "a row a kind");
}

/// A kind whose value says whose the other thing was waits as an enemy's part
/// where that is another seat, and as the seat's own state where it is not. A
/// licence a loss earned waits for the loss, and any other is told as it is
/// awarded.
#[test]
fn a_line_about_two_seats_is_placed_by_whose_the_other_is() {
    let own = Placing::Held(Machine::Subject, Part::Own);
    let enemy = Placing::Held(Machine::Subject, Part::Enemy);
    let shot = |victim_seat: SeatId| {
        KillingShot {
            victim: AssetId::of_beacon(BeaconId::new(1)).expect("an id"),
            victim_seat,
            victim_kind: None,
            firer_kind: None,
            victim_pursuing: false,
            victim_attacking: false,
        }
        .value()
    };
    let skipped = |contact_seat: SeatId| {
        CardSkipped {
            place: 1,
            needs: Grade::Vouched,
            in_force: Grade::Unkeyed,
            contact_kind: 1,
            contact_seat,
            machine: Gunner::Structure(StructureKind::Autocannon),
        }
        .value()
    };
    let fired = |target: SeatId| i64::from(target.raw()) << 16 | 1;
    let hand = |by: SeatId| Mark::HandSeen { by, machine: None }.told(40);
    let log = Mark::LogAnomaly { machine: None }.told(0);
    for (kind, value, when) in [
        (EventKind::KillingShot, shot(THEM), enemy),
        (EventKind::KillingShot, shot(ME), own),
        (EventKind::CardSkipped, skipped(THEM), enemy),
        (EventKind::CardSkipped, skipped(ME), own),
        (EventKind::FiredOnCard, fired(THEM), enemy),
        (EventKind::FiredOnCard, fired(ME), own),
        (EventKind::MarkedAgainst, hand(THEM), enemy),
        (EventKind::MarkedAgainst, log, own),
        (
            EventKind::LicenceAwarded,
            i64::from(i32::from(Licence::SensorSpire)),
            Placing::Held(Machine::Loss, Part::Own),
        ),
        (
            EventKind::LicenceAwarded,
            i64::from(i32::from(Licence::ResonanceSpire)),
            Placing::Live,
        ),
    ] {
        let event = Event {
            tick: Tick::ZERO,
            seq: 0,
            kind,
            seat: Some(ME),
            subject: None,
            at: None,
            value,
            told_at: None,
            knower: None,
        };
        assert_eq!(placing(&event), when, "`{}`, {value:#x}", kind.name());
    }
}

/// The table [`every_private_kind_is_placed`] reads, a row a way of telling.
const PLACED: &[(Placing, &[&str])] = &[
    (
        Placing::World,
        &[
            "match_started",
            "lull_opened",
            "push_started",
            "segment_ended",
            "recap_opened",
            "match_ended",
            "beacon_destroyed",
            "structure_ruined",
            "seat_eliminated",
            "commander_died",
            "unit_sealed_in",
            "beacon_placed",
            "structure_completed",
            "final_audit",
            "ruin_buried",
            "unit_destroyed",
            "structure_destroyed",
            "shell_landed",
            "wreck_left",
            "wreck_buried",
            "region_collapsed",
            "asset_fell",
            "asset_repaired",
            "ground_refilled",
            "charge_planted",
            "charge_detonated",
            "sensor_spire_pulsed",
        ],
    ),
    (
        Placing::Live,
        &[
            "plan_sealed",
            "step_started",
            "step_completed",
            "step_skipped",
            "step_failed",
            "rule_fired",
            "rule_ended",
            "reflex_fired",
            "reflex_cleared",
            "visit_started",
            "row_committed",
            "visit_ended",
            "fallback_engaged",
            "rote_installed",
            "sentry_turned",
            "stake_vouched",
            "stake_commissioned",
            "stake_struck",
            "stake_underwritten",
            "stake_countersigned",
            "tamper_done",
            "tamper_broken",
            "stake_scanned",
            "beacon_browned_out",
            "beacon_revived",
            "unit_fabricated",
            "structure_queued",
            "ore_delivered",
            "salvage_delivered",
            "beacon_recycled",
            "structure_recycled",
            "settled",
            "licence_awarded",
            "licence_voided",
            "proof_entered",
            "cable_cut",
            "cable_whole",
            "cable_laid",
            "enemy_beacon_found",
            "sighting_refreshed",
            "stake_on_the_air",
            "own_call_known",
            "report_taken",
            "voice_placed",
            "hand_reported",
            "cable_cut_found",
            "loss_reported",
            "gunfire_heard",
        ],
    ),
    (
        Placing::Held(Machine::Subject, Part::Own),
        &[
            "stake_entered",
            "book_clean",
            "stake_set_apart",
            "stake_joined",
            "ward_covered",
            "ward_dropped",
            "bench_lost",
            "blast_hit_own",
            "own_fire",
            "retreat_announced",
            "attack_launched",
            "build_target_blocked",
            "fired_on_card",
            "killing_shot",
        ],
    ),
    (
        Placing::Held(Machine::Subject, Part::Enemy),
        &[
            "returned_fire",
            "challenge_read",
            "mark_posted",
            "challenge_passed",
            "card_skipped",
            "marked_against",
        ],
    ),
    (Placing::Held(Machine::Force, Part::Own), &["charge_lost"]),
    (Placing::Held(Machine::Force, Part::Both), &["attack_ended"]),
    (Placing::Held(Machine::Scout, Part::Own), &["area_surveyed"]),
    (
        Placing::Held(Machine::Shot, Part::Enemy),
        &["kill_credited"],
    ),
];
