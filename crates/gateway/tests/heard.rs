// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a seat is told of gunfire (M8's `ears3`; `docs/design/sensing.md`,
//! section 3.6): the view's patches, the feed's line, the recap's and the
//! briefing's words, and that none of them says who fired or how many did.
//!
//! The two that fight are always the two other seats, out of the reader's sight.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

mod support;

use pharmakos_gateway::host::Host;
use pharmakos_gateway::limit::Limits;
use pharmakos_gateway::save::Boundary;
use pharmakos_gateway::scopes::{Scope, ScopeSet};
use pharmakos_gateway::surface::Surface;
use pharmakos_gateway::token::{Subject, Token};
use pharmakos_proto::json::{Json, base64};
use pharmakos_sim::air::Patch;
use pharmakos_sim::ears::{Heard, ROUND_TICKS};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::picture::Holder;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::world::{DamageOrder, DamageTarget, World};
use support::{
    admin_token, array_of, call, edited_from, hosted, result, seat_token, spectator_token, step,
    text_of, view_pages,
};

const ME: SeatId = SeatId::new(0);
const ONE: SeatId = SeatId::new(1);
const OTHER: SeatId = SeatId::new(2);

/// `MandateSettings.Roe`'s wire values.
const HOLD_FIRE: u8 = 1;
const FREE_FIRE: u8 = 3;

/// 400 ticks.
const PUSH_MS: i32 = 20_000;

/// 1 600 ticks: past the minute after which an age is told as another step.
const LONG_PUSH_MS: i32 = 80_000;

/// How far off a fight the reader's ears are: past every eye, inside gunfire's reach.
const OFF: i32 = 40;

/// Ticks enough for the guns to open fire and for every ear to have its turn.
const A_WHILE: u32 = 80;

/// The middle of the map, out of every core's hearing.
const FIELD: [i32; 2] = [192, 192];

/// A fight the two posts place apart from [`FIELD`]'s.
const APART: [i32; 2] = [140, 218];

/// And another, in a lower square than either.
const SOUTH_WEST: [i32; 2] = [140, 166];

/// One they place alike with it, and one that a far post does.
const ALIKE: [i32; 2] = [218, 192];
const ALIKE_FROM_AFAR: [i32; 2] = [166, 218];

/// Who of the reader's listens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ears {
    /// Two Stakes cabled to the core, which place a fight together.
    Posts,
    /// The same two, cabled to each other and not to the core.
    CutOff,
    /// The same, with the commander beside one of them: what they hear is told as the
    /// Push closes.
    ToldAtTheClose,
    /// One Stake cabled to the core, far off: a broad patch.
    OnePost,
    /// A scout in the field.
    Scout,
    /// The commander, in the field.
    Commander,
    /// Nobody.
    Nobody,
}

fn core(world: &World, of: SeatId) -> BeaconId {
    let row = world.beacons().row_of_ordinal(of, 0).expect("a core");
    BeaconId::new(world.beacons().ids()[row])
}

fn on(world: &World, [x, y]: [i32; 2]) -> [Fx; 3] {
    world.standing_point([x, y, 0])
}

fn stake(world: &mut World, of: SeatId, at: [i32; 2], writ: MandateKind, roe: u8) -> BeaconId {
    let at = on(world, at);
    let id = world
        .place_beacon_directly(of, at, writ, PRIORITY_NORMAL)
        .expect("a Stake");
    world.set_common(
        id,
        Common {
            roe,
            retreat_hp_pct: 0,
        },
    );
    id
}

fn unit(world: &mut World, home: BeaconId, kind: UnitKind, at: [i32; 2]) -> UnitId {
    let row = world.beacons().row_of(home).expect("a Stake").index();
    let of = SeatId::new(world.beacons().seats()[row]);
    let at = on(world, at);
    world.field_unit(of, home, kind, at).expect("a unit")
}

/// `seats.0`'s raider at `at` fires at `seats.1`'s guard and then at its Stake.
fn fight(world: &mut World, seats: (SeatId, SeatId), [x, y]: [i32; 2]) -> [DamageTarget; 2] {
    let gun_home = stake(world, seats.0, [x - 3, y], MandateKind::Defend, FREE_FIRE);
    let mark_home = stake(world, seats.1, [x + 6, y], MandateKind::Defend, HOLD_FIRE);
    let gun = unit(world, gun_home, UnitKind::Raider, [x - 1, y]);
    unit(world, mark_home, UnitKind::Raider, [x + 5, y]);
    [DamageTarget::Beacon(gun_home), DamageTarget::Unit(gun)]
}

/// Put the reader's `ears` in the field.
fn set_ears(world: &mut World, ears: Ears) {
    let [x, y] = FIELD;
    let home = core(world, ME);
    let post = |world: &mut World, at| stake(world, ME, at, MandateKind::Survey, HOLD_FIRE);
    let send = |world: &mut World, at| {
        let commander = world.commander_of(ME).expect("a commander");
        let at = on(world, at);
        assert!(world.place_unit_directly(commander, at));
    };
    match ears {
        Ears::Posts | Ears::CutOff | Ears::ToldAtTheClose => {
            let west = post(world, [x - OFF, y]);
            let south = post(world, [x, y - OFF]);
            assert!(world.lay_cable_directly(ME, west, south));
            if ears == Ears::Posts {
                assert!(world.lay_cable_directly(ME, home, west));
            }
            if ears == Ears::ToldAtTheClose {
                send(world, [x - OFF - 1, y]);
            }
        }
        Ears::OnePost => {
            let far = post(world, [x - 2 * OFF, y]);
            assert!(world.lay_cable_directly(ME, home, far));
        }
        Ears::Scout => {
            unit(world, home, UnitKind::Scout, [x - OFF, y]);
        }
        Ears::Commander => send(world, [x - OFF, y]),
        Ears::Nobody => {}
    }
}

/// What fires in [`another_gun_or_a_second_one_changes_nothing`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arms {
    OneAutocannon,
    TwoAutocannons,
    ARaider,
}

/// A fight inside one square, laid out as [`fight`] does, with `arms` for its gun.
fn arms_at(world: &mut World, arms: Arms) {
    let [x, y] = [FIELD[0] + 6, FIELD[1]];
    let home = stake(world, ONE, [x - 3, y], MandateKind::Defend, FREE_FIRE);
    let mark = stake(world, OTHER, [x + 6, y], MandateKind::Defend, HOLD_FIRE);
    unit(world, mark, UnitKind::Raider, [x + 5, y]);
    let places = match arms {
        Arms::OneAutocannon => &[0][..],
        Arms::TwoAutocannons => &[0, 2][..],
        Arms::ARaider => {
            unit(world, home, UnitKind::Raider, [x - 1, y]);
            &[]
        }
    };
    for dy in places {
        let at = on(world, [x - 1, y + dy]);
        world
            .raise_structure(ONE, home, StructureKind::Autocannon, at)
            .expect("a gun");
    }
}

/// A match in round 1's Lull with a fight at each of `fights` once its Push opens, and
/// each fight's Stake that would raise another gun and its gun.
fn scene(ears: Ears, seats: (SeatId, SeatId), fights: &[[i32; 2]]) -> (Surface, Vec<DamageTarget>) {
    scene_of(&hosted(3, PUSH_MS, 3), PUSH_MS, ears, seats, fights)
}

/// [`scene`] made from `hosted`, whose Pushes last `push_ms`.
fn scene_of(
    hosted: &Surface,
    push_ms: i32,
    ears: Ears,
    seats: (SeatId, SeatId),
    fights: &[[i32; 2]],
) -> (Surface, Vec<DamageTarget>) {
    let mut guns = Vec::new();
    let surface = edited_from(hosted, push_ms, |world| {
        set_ears(world, ears);
        for at in fights {
            guns.extend(fight(world, seats, *at));
        }
        world.step(&mut Enc::default()).expect("a tick");
    });
    (surface, guns)
}

/// [`scene`], `ticks` into its Push.
fn pushed(ears: Ears, seats: (SeatId, SeatId), fights: &[[i32; 2]], ticks: u32) -> Surface {
    let (mut surface, _) = scene(ears, seats, fights);
    assert!(surface.begin_push().expect("a hosted match"));
    assert_eq!(step(&mut surface, ticks), ticks);
    surface
}

fn world_of(surface: &Surface) -> &World {
    surface.host().expect("a match").world()
}

fn heard(surface: &mut Surface, token: &Token) -> Vec<Json> {
    view_pages(surface, token, "")
        .iter()
        .filter(|page| page.get("heard").is_some())
        .flat_map(|page| array_of(page, "heard"))
        .collect()
}

/// The feed's lines of gunfire, each its time and its words.
fn lines(surface: &mut Surface, token: &Token) -> Vec<Json> {
    let feed = result(
        &call(surface, token, "get_segment_feed", r#"{"detail":"full"}"#),
        "get_segment_feed",
    );
    array_of(&feed, "events")
        .into_iter()
        .filter(|event| text_of(event, "kind") == "gunfire_heard")
        .collect()
}

fn prose(surface: &mut Surface, token: &Token, method: &str) -> String {
    text_of(
        &result(&call(surface, token, method, "{}"), method),
        "prose",
    )
}

fn to_the_recap(surface: &mut Surface) {
    while let Some(report) = surface.step().expect("a tick") {
        if report.segment_ended {
            break;
        }
    }
}

fn next_lull(surface: &mut Surface) {
    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
}

fn silence(surface: &mut Surface, guns: &[DamageTarget]) {
    for gun in guns {
        surface
            .host_mut()
            .expect("a match")
            .file_damage(DamageOrder {
                target: *gun,
                amount: Damage::new(1_000_000).expect("a positive amount"),
                by: SeatId::NEUTRAL,
                source: None,
            })
            .expect("the order is filed");
    }
}

fn keys(row: &Json) -> Vec<&str> {
    let Json::Object(fields) = row else {
        panic!("a row is an object: {row:?}");
    };
    fields.iter().map(|(key, _)| key.as_str()).collect()
}

/// The raw answer: a row holds these keys and no other, and its patch the square that
/// fired. A new key is a decision, made here.
#[test]
fn a_patch_goes_out_with_no_name_owner_or_number() {
    let mut surface = pushed(Ears::Posts, (ONE, OTHER), &[FIELD], A_WHILE);
    let token = seat_token(&mut surface, 0);
    let rows = heard(&mut surface, &token);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let allowed = ["kind", "patch", "strength", "age_step", "now", "unreported"];
    for key in keys(&rows[0]) {
        assert!(allowed.contains(&key), "`{key}` is on no list");
    }
    assert_eq!(text_of(&rows[0], "kind"), "gunfire");
    assert_eq!(text_of(&rows[0], "age_step"), "fresh");
    assert_eq!(rows[0].get("now"), Some(&Json::Bool(true)));
    assert_eq!(rows[0].get("unreported"), None);
    let patch = base64::decode(&text_of(&rows[0], "patch")).expect("base64");
    assert_eq!(patch.len(), 32);
    // Column 8 and row 8 from the south: byte 17, bit 0.
    assert_eq!(patch[17] & 1, 1, "{patch:?}");

    // The fight is neither an entity nor a remembered contact.
    for page in view_pages(&mut surface, &token, "") {
        for list in ["entities", "remembered"] {
            if page.get(list).is_some() {
                let others = |row: &Json| text_of(row, "owner") != "seat.0";
                assert!(!array_of(&page, list).iter().any(others), "{list}");
            }
        }
    }
}

/// Everything the reader is told through a Push, its recap and the next Lull, byte for
/// byte, with the two that fight swapped.
#[test]
fn the_order_is_the_same_whoever_fired() {
    let everything = |seats| {
        let fights = [FIELD, APART, ALIKE];
        let mut surface = pushed(Ears::Posts, seats, &fights, A_WHILE);
        let token = seat_token(&mut surface, 0);
        let mut answers = Vec::new();
        let mut ask = |surface: &mut Surface, methods: &[&str]| {
            for method in methods {
                let params = if *method == "get_segment_feed" {
                    r#"{"detail":"full"}"#
                } else {
                    "{}"
                };
                let answer = call(surface, &token, method, params);
                answers.push(pharmakos_proto::json::write(&answer));
            }
        };
        ask(
            &mut surface,
            &["get_view", "get_segment_feed", "get_briefing"],
        );
        assert_eq!(world_of(&surface).heard_by(Holder::Seat(ME)).len(), 3);
        let rows = heard(&mut surface, &token);
        assert_eq!(rows.len(), 2, "{rows:?}");
        to_the_recap(&mut surface);
        ask(&mut surface, &["get_view", "get_segment_feed", "get_recap"]);
        next_lull(&mut surface);
        ask(&mut surface, &["get_view", "get_briefing", "get_recap"]);
        (answers, rows)
    };
    let (one, other) = (everything((ONE, OTHER)), everything((OTHER, ONE)));
    assert_eq!(one.1, other.1);
    for (a, b) in one.0.iter().zip(&other.0) {
        assert_eq!(a, b);
    }
}

/// Two fights in squares a far post cannot tell apart are two noises to the sim and one
/// row to the reader, in the briefing too.
#[test]
fn two_equal_patches_are_one_row() {
    let fights = [FIELD, ALIKE_FROM_AFAR];
    let mut surface = pushed(Ears::OnePost, (ONE, OTHER), &fights, A_WHILE);
    let token = seat_token(&mut surface, 0);
    let held = world_of(&surface).heard_by(Holder::Seat(ME));
    assert_eq!(held.len(), 2, "{held:?}");
    assert_eq!(held[0].patch, held[1].patch, "the scene");
    assert_eq!(heard(&mut surface, &token).len(), 1);

    to_the_recap(&mut surface);
    next_lull(&mut surface);
    let briefing = prose(&mut surface, &token, "get_briefing");
    assert_eq!(
        briefing.matches("somewhere in columns").count(),
        1,
        "{briefing}"
    );
    assert!(briefing.contains(", rows "), "{briefing}");
}

/// A scout's hearing is its own until it reports, and so is a Stake's on no cable.
#[test]
fn what_only_a_unit_heard_is_not_sent() {
    for ears in [Ears::Scout, Ears::CutOff] {
        let mut surface = pushed(ears, (ONE, OTHER), &[FIELD], A_WHILE);
        let token = seat_token(&mut surface, 0);
        assert!(
            somebody_holds_it(&surface),
            "{ears:?}: there is something to withhold"
        );
        assert!(heard(&mut surface, &token).is_empty(), "{ears:?}");
        assert!(lines(&mut surface, &token).is_empty(), "{ears:?}");
    }
}

fn somebody_holds_it(surface: &Surface) -> bool {
    let world = world_of(surface);
    let mine = |seats: &[u8], row: usize| seats[row] == ME.raw();
    let (units, beacons) = (world.units(), world.beacons());
    (0..units.ids().len()).any(|row| {
        mine(units.seats(), row) && !world.unit_heard(UnitId::new(units.ids()[row])).is_empty()
    }) || (0..beacons.ids().len()).any(|row| {
        mine(beacons.seats(), row)
            && !world
                .beacon_heard(BeaconId::new(beacons.ids()[row]))
                .is_empty()
    })
}

/// The reader's token at the host's own client, with the test switch on.
fn switched_on(surface: &mut Surface) -> Token {
    let scopes = ScopeSet::of(&[Scope::Observe, Scope::Plan, Scope::PlanSubmit, Scope::Docs]);
    let (tick, held) = (surface.time().tick, surface.match_id().to_owned());
    let (mine, handle) = surface
        .tokens()
        .mint(Subject::Seat(ME), &held, scopes, tick)
        .expect("minted");
    surface.offer_unreported_view(handle);
    let admin = admin_token(surface);
    let on = call(surface, &admin, "set_unreported_view", r#"{"on":true}"#);
    let _on = result(&on, "set_unreported_view");
    mine
}

/// The test switch shows it, marked, in a Push and in no other phase, and to the
/// host's own client alone.
#[test]
fn it_is_with_the_test_switch() {
    for ears in [Ears::Scout, Ears::CutOff] {
        let mut surface = pushed(ears, (ONE, OTHER), &[FIELD], A_WHILE);
        let other = seat_token(&mut surface, 0);
        let mine = switched_on(&mut surface);
        let rows = heard(&mut surface, &mine);
        assert!(!rows.is_empty(), "{ears:?}");
        for row in &rows {
            assert_eq!(row.get("unreported"), Some(&Json::Bool(true)), "{row:?}");
        }
        assert!(heard(&mut surface, &other).is_empty(), "{ears:?}");

        to_the_recap(&mut surface);
        assert!(heard(&mut surface, &mine).is_empty(), "{ears:?}: a recap");
        next_lull(&mut surface);
        assert!(heard(&mut surface, &mine).is_empty(), "{ears:?}: a Lull");
    }
}

/// What the commander hears itself is drawn as it happens, and is the seat's own once
/// the Push has closed, with nothing of a "now".
#[test]
fn what_the_commander_hears_is_sent_as_it_happens() {
    let mut surface = pushed(Ears::Commander, (ONE, OTHER), &[FIELD], A_WHILE);
    let token = seat_token(&mut surface, 0);
    assert!(world_of(&surface).heard_by(Holder::Seat(ME)).is_empty());
    let rows = heard(&mut surface, &token);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].get("now"), Some(&Json::Bool(true)));
    assert_eq!(rows[0].get("unreported"), None);

    to_the_recap(&mut surface);
    let told = heard(&mut surface, &token);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].get("now"), None);
    let nofog = spectator_token(&mut surface, true);
    assert!(
        heard(&mut surface, &nofog).is_empty(),
        "a spectator sees it all"
    );
}

/// The reader's Stake at `at`.
fn mine_at(world: &World, [x, y]: [i32; 2]) -> BeaconId {
    let (beacons, to) = (world.beacons(), on(world, [x, y]));
    let row = (0..beacons.ids().len())
        .find(|row| {
            let at = beacons.positions()[*row];
            beacons.seats()[*row] == ME.raw() && at[..2] == to[..2]
        })
        .expect("a Stake there");
    BeaconId::new(beacons.ids()[row])
}

/// What the reader's commander knows was heard, its Stake's group's while it stands
/// at one.
fn commanders(surface: &Surface) -> &[Heard] {
    let world = world_of(surface);
    world.unit_heard(world.commander_of(ME).expect("a commander"))
}

/// A Stake on no cable falls a moment after it first heard the guns: what it handed
/// the commander, however young, waits for the Push's close.
#[test]
fn what_a_falling_stake_handed_the_commander_waits() {
    let (mut surface, mut fallen) = scene(Ears::ToldAtTheClose, (ONE, OTHER), &[FIELD]);
    let token = seat_token(&mut surface, 0);
    let post = mine_at(world_of(&surface), [FIELD[0] - OFF, FIELD[1]]);
    assert!(surface.begin_push().expect("a hosted match"));
    for _ in 0..A_WHILE {
        if !world_of(&surface).beacon_heard(post).is_empty() {
            break;
        }
        step(&mut surface, 1);
    }
    assert_eq!(world_of(&surface).beacon_heard(post).len(), 1);
    // The guns with it, so that the commander hears nothing more of them itself.
    fallen.push(DamageTarget::Beacon(post));
    silence(&mut surface, &fallen);
    step(&mut surface, 1);
    assert!(
        world_of(&surface).beacon_heard(post).is_empty(),
        "the Stake fell"
    );
    let handed = commanders(&surface);
    assert_eq!(handed.len(), 1, "{handed:?}");
    assert!(
        handed[0].told - handed[0].first < ROUND_TICKS,
        "no later than what it heard itself would be: {handed:?}"
    );
    for _ in 0..30 {
        assert!(heard(&mut surface, &token).is_empty());
        step(&mut surface, 1);
    }
    to_the_recap(&mut surface);
    assert_eq!(heard(&mut surface, &token).len(), 1, "told at the close");
}

/// At a Stake on no cable the commander knows what the Stake's group does, and the
/// seat is not told it until the Push closes.
#[test]
fn a_commander_at_a_stake_out_of_touch_tells_nothing_yet() {
    let ears = Ears::ToldAtTheClose;
    let mut surface = pushed(ears, (ONE, OTHER), &[FIELD], A_WHILE);
    let token = seat_token(&mut surface, 0);
    assert_eq!(commanders(&surface).len(), 1, "the scene");
    assert!(heard(&mut surface, &token).is_empty());
    to_the_recap(&mut surface);
    assert_eq!(heard(&mut surface, &token).len(), 1);
}

/// One row of the wire's, for `patch`.
fn as_sent(patch: Patch) -> Vec<u8> {
    (patch.words().iter())
        .flat_map(|word| word.to_le_bytes())
        .collect()
}

/// Guns that the seat and its commander both hear are one row, as narrow as the two
/// make it together.
#[test]
fn guns_the_seat_and_its_commander_hear_are_one_row() {
    let mut surface = edited_from(&hosted(3, PUSH_MS, 3), PUSH_MS, |world| {
        set_ears(world, Ears::OnePost);
        let commander = world.commander_of(ME).expect("a commander");
        let out = on(world, [FIELD[0], FIELD[1] - OFF]);
        assert!(world.place_unit_directly(commander, out));
        fight(world, (ONE, OTHER), FIELD);
        world.step(&mut Enc::default()).expect("a tick");
    });
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    let token = seat_token(&mut surface, 0);
    let seats = world_of(&surface).heard_by(Holder::Seat(ME));
    let its = commanders(&surface);
    assert_eq!((seats.len(), its.len()), (1, 1), "the scene");
    assert_ne!(seats[0].patch, its[0].patch, "the scene");
    let both = seats[0].patch.crossed(its[0].patch);
    let rows = heard(&mut surface, &token);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(squares_of(&rows[0]), as_sent(both));
}

/// The seat knows its own gun beside its core for its own, so what the commander hears
/// of it in the field is not shown.
#[test]
fn the_seats_own_gun_is_not_shown_for_the_commanders_hearing_it() {
    let mut surface = edited_from(&hosted(3, PUSH_MS, 3), PUSH_MS, |world| {
        set_ears(world, Ears::Commander);
        let [gun_home, _] = fight(world, (ME, OTHER), FIELD);
        let DamageTarget::Beacon(gun_home) = gun_home else {
            panic!("a fight's first is its Stake");
        };
        assert!(world.lay_cable_directly(ME, core(world, ME), gun_home));
        world.step(&mut Enc::default()).expect("a tick");
    });
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    let token = seat_token(&mut surface, 0);
    assert_eq!(commanders(&surface).len(), 1, "it hears it");
    assert!(
        world_of(&surface).heard_by(Holder::Seat(ME)).is_empty(),
        "and the seat knows whose it is"
    );
    let rows = heard(&mut surface, &token);
    assert!(rows.is_empty(), "{rows:?}");
}

/// A commander whose Stake, in touch, falls beside it goes on showing what it hears of
/// the same guns: the seat was told all that the Stake handed it.
#[test]
fn a_commander_leaving_a_stake_in_touch_goes_on_telling() {
    let mut surface = edited_from(&hosted(3, LONG_PUSH_MS, 3), LONG_PUSH_MS, |world| {
        set_ears(world, Ears::ToldAtTheClose);
        let post = mine_at(world, [FIELD[0] - OFF, FIELD[1]]);
        assert!(world.lay_cable_directly(ME, core(world, ME), post));
        fight(world, (ONE, OTHER), FIELD);
        world.step(&mut Enc::default()).expect("a tick");
    });
    let post = mine_at(world_of(&surface), [FIELD[0] - OFF, FIELD[1]]);
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    let token = seat_token(&mut surface, 0);
    let held = world_of(&surface).heard_by(Holder::Seat(ME));
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(commanders(&surface), held, "at the Stake");
    silence(&mut surface, &[DamageTarget::Beacon(post)]);
    step(&mut surface, 230);
    // Nobody tells the seat any more, and its commander still hears them.
    let tick = world_of(&surface).tick().raw();
    let seats = world_of(&surface).heard_by(Holder::Seat(ME));
    let its = commanders(&surface);
    assert_eq!((seats.len(), its.len()), (1, 1), "the scene");
    assert!(tick - seats[0].last > 200, "the scene: {seats:?}");
    assert!(tick - its[0].last < 60, "the scene: {its:?}");
    let rows = heard(&mut surface, &token);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].get("now"), Some(&Json::Bool(true)), "{rows:?}");
}

/// Two noises told are one sentence with one place, and no number but the square's and
/// the clock's.
#[test]
fn the_recap_does_not_count_guns() {
    let fights = [FIELD, APART];
    let mut surface = pushed(Ears::Posts, (ONE, OTHER), &fights, A_WHILE);
    let token = seat_token(&mut surface, 0);
    to_the_recap(&mut surface);
    let told = lines(&mut surface, &token);
    assert_eq!(told.len(), 2, "{told:?}");
    let first = text_of(&told[0], "text");
    let square = first
        .strip_prefix("Gunfire heard about square ")
        .and_then(|rest| rest.strip_suffix('.'))
        .expect("the line names its square and nothing else");
    assert_eq!(square.len(), 2);
    let recap = prose(&mut surface, &token, "get_recap");
    let said = format!("Your machines heard gunfire, first about square {square} at ");
    assert!(recap.contains(&said), "{recap}");
    assert_eq!(recap.matches("gunfire").count(), 1, "{recap}");
    let (_, rest) = recap.split_once(&said).expect("just found");
    let (clock, _) = rest.split_once('.').expect("a sentence");
    assert!(clock.ends_with(" s"), "{clock}");

    // The same in the Lull and through the next Push, whose feed is another.
    next_lull(&mut surface);
    assert_eq!(prose(&mut surface, &token, "get_recap"), recap);
    assert!(surface.begin_push().expect("the next Push"));
    assert!(prose(&mut surface, &token, "get_recap").contains(&said));
}

/// Nobody heard it, or nobody told: no word anywhere, and none that something is missing.
#[test]
fn an_unheard_gun_is_not_mentioned() {
    for ears in [Ears::Nobody, Ears::Scout] {
        let mut surface = pushed(ears, (ONE, OTHER), &[FIELD], A_WHILE);
        let token = seat_token(&mut surface, 0);
        to_the_recap(&mut surface);
        let recap = prose(&mut surface, &token, "get_recap");
        next_lull(&mut surface);
        let briefing = prose(&mut surface, &token, "get_briefing");
        for text in [recap, briefing] {
            assert!(!text.to_lowercase().contains("heard"), "{ears:?}: {text}");
            assert!(!text.to_lowercase().contains("gunfire"), "{ears:?}: {text}");
        }
    }
}

/// The briefing names the squares of what the seat still holds, for a reader with no map.
#[test]
fn the_briefing_names_the_square() {
    let mut surface = pushed(Ears::Posts, (ONE, OTHER), &[FIELD], A_WHILE);
    let token = seat_token(&mut surface, 0);
    let line = text_of(&lines(&mut surface, &token)[0], "text");
    assert!(
        !prose(&mut surface, &token, "get_briefing").contains("gunfire"),
        "a Push"
    );
    to_the_recap(&mut surface);
    next_lull(&mut surface);
    let briefing = prose(&mut surface, &token, "get_briefing");
    let square = line
        .trim_start_matches("Gunfire heard ")
        .trim_end_matches('.');
    let said = format!("Your machines heard gunfire, and nobody knows whose: {square}, heard ");
    assert!(briefing.contains(&said), "{line} {briefing}");
    assert!(briefing.contains(", less than a minute ago."), "{briefing}");
}

/// Gunfire told as the Push closes, long after it stopped, says both times in the feed
/// and in the recap, and a save made then resumes to the same words.
#[test]
fn gunfire_told_late_says_when_it_was_heard() {
    let (mut surface, guns) = scene(Ears::Commander, (ONE, OTHER), &[FIELD]);
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, 260);
    silence(&mut surface, &guns);
    step(&mut surface, 100);
    let token = seat_token(&mut surface, 0);
    assert!(
        lines(&mut surface, &token).is_empty(),
        "nothing is told yet"
    );
    to_the_recap(&mut surface);
    let told = lines(&mut surface, &token);
    assert_eq!(told.len(), 1, "{told:?}");
    let text = text_of(&told[0], "text");
    assert!(text.contains(". Reported at 20 s, heard at "), "{text}");
    assert!(told[0].get("seen_ms").is_some(), "{told:?}");
    let recap = prose(&mut surface, &token, "get_recap");
    assert!(
        recap.contains(", reported at 20 s and heard at "),
        "{recap}"
    );

    next_lull(&mut surface);
    let last = surface.last_push(Boundary::Lull).expect("the last Push");
    let recap = prose(&mut surface, &token, "get_recap");
    let mut resumed = resumed_from(&surface);
    resumed
        .restore_last_push(Boundary::Lull, &last)
        .expect("a line told late is one a save may hold");
    let token = seat_token(&mut resumed, 0);
    assert_eq!(prose(&mut resumed, &token, "get_recap"), recap);
}

/// The same world in a surface of its own, with none of what the gateway kept.
fn resumed_from(surface: &Surface) -> Surface {
    let host: &Host = surface.host().expect("a match");
    assert!(host.runner().round() >= 2, "a round was played");
    edited_from(surface, PUSH_MS, |_| {})
}

/// "Now" does not come and go between shots, and ends with the silence that ends a noise.
#[test]
fn now_lasts_until_the_guns_are_silent() {
    let (mut surface, guns) = scene(Ears::Posts, (ONE, OTHER), &[FIELD]);
    let token = seat_token(&mut surface, 0);
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    for _ in 0..30 {
        step(&mut surface, 1);
        let rows = heard(&mut surface, &token);
        assert_eq!(rows[0].get("now"), Some(&Json::Bool(true)), "{rows:?}");
    }
    silence(&mut surface, &guns);
    step(&mut surface, 230);
    let rows = heard(&mut surface, &token);
    assert_eq!(rows.len(), 1, "still held");
    assert_eq!(rows[0].get("now"), None, "{rows:?}");
}

/// A row's patch as the wire spells it.
fn squares_of(row: &Json) -> Vec<u8> {
    base64::decode(&text_of(row, "patch")).expect("base64")
}

/// The seat's rows in the sim's own order, which is the hidden number's, as the wire
/// spells their patches.
fn in_hidden_order(surface: &Surface) -> Vec<Vec<u8>> {
    (world_of(surface).heard_by(Holder::Seat(ME)).iter())
        .map(|row| as_sent(row.patch))
        .collect()
}

/// What is sent comes by whether it was heard now, then by its age step, then by its
/// patch, where the sim's order, by a number no seat may learn, is another.
#[test]
fn the_order_is_made_of_what_is_sent() {
    let fights = [SOUTH_WEST, FIELD, APART];
    let (mut surface, guns) = scene_of(
        &hosted(3, LONG_PUSH_MS, 3),
        LONG_PUSH_MS,
        Ears::Posts,
        (ONE, OTHER),
        &fights,
    );
    let token = seat_token(&mut surface, 0);
    assert!(surface.begin_push().expect("a hosted match"));
    let sent = |surface: &mut Surface| -> Vec<Vec<u8>> {
        heard(surface, &token).iter().map(squares_of).collect()
    };
    step(&mut surface, A_WHILE);
    let hidden = in_hidden_order(&surface);
    let [low, middle, high] = &hidden[..] else {
        panic!("three noises: {hidden:?}");
    };
    // By the patches' bytes alone.
    let by_patch = [middle.clone(), high.clone(), low.clone()];
    assert!(by_patch.is_sorted(), "{by_patch:?}");
    assert_eq!(sent(&mut surface), by_patch);

    // FIELD's guns fall silent: it is last, though its patch is first.
    silence(&mut surface, &guns[2..4]);
    step(&mut surface, 230);
    let expected = [high.clone(), low.clone(), middle.clone()];
    let rows = heard(&mut surface, &token);
    let now: Vec<bool> = rows.iter().map(|row| row.get("now").is_some()).collect();
    assert_eq!(now, [true, true, false]);
    assert_eq!(in_hidden_order(&surface), hidden, "one noise each still");
    assert_eq!(sent(&mut surface), expected);

    // Then all of them: none is now, and the one silent for a minute is last.
    silence(&mut surface, &guns);
    step(&mut surface, 990);
    let rows = heard(&mut surface, &token);
    let steps: Vec<String> = rows.iter().map(|row| text_of(row, "age_step")).collect();
    assert_eq!(steps, ["fresh", "fresh", "a_minute"]);
    assert!(rows.iter().all(|row| row.get("now").is_none()));
    assert_eq!(sent(&mut surface), expected);
}

/// Neither the kind of gun that fires from a square nor how many there are changes a
/// byte of what the reader is shown or of its feed, but for when the first shot was
/// told, since one gun opens fire sooner than another.
#[test]
fn another_gun_or_a_second_one_changes_nothing() {
    let told = |arms: Arms| {
        let mut surface = edited_from(&hosted(3, PUSH_MS, 3), PUSH_MS, |world| {
            set_ears(world, Ears::Posts);
            arms_at(world, arms);
            world.step(&mut Enc::default()).expect("a tick");
        });
        assert!(surface.begin_push().expect("a hosted match"));
        step(&mut surface, A_WHILE);
        let token = seat_token(&mut surface, 0);
        let line = lines(&mut surface, &token);
        assert_eq!(line.len(), 1, "{arms:?}: {line:?}");
        let when = format!(r#""at_ms": {}"#, number(&line[0], "at_ms"));
        let feed = call(
            &mut surface,
            &token,
            "get_segment_feed",
            r#"{"detail":"full"}"#,
        );
        let feed = pharmakos_proto::json::write(&feed);
        assert_eq!(feed.matches(&when).count(), 1, "{arms:?}: {feed}");
        let view = call(&mut surface, &token, "get_view", "{}");
        assert!(
            view.get("result")
                .and_then(|page| page.get("heard"))
                .is_some()
        );
        let told = [
            pharmakos_proto::json::write(&view),
            feed.replace(&when, "told"),
        ];
        let shots = world_of(&surface).heard_by(Holder::Seat(ME)).len();
        assert_eq!(shots, 1, "{arms:?}: one square fires");
        told
    };
    let one = told(Arms::OneAutocannon);
    for other in [Arms::TwoAutocannons, Arms::ARaider] {
        for (a, b) in one.iter().zip(&told(other)) {
            assert_eq!(a, b, "{other:?}");
        }
    }
}

/// Of two fights told as one the recap names the one heard first, whose line is not
/// the first in the feed, and so it does after a resume.
#[test]
fn the_first_of_several_told_at_once_is_the_first_heard() {
    let (mut surface, guns) = scene(Ears::ToldAtTheClose, (ONE, OTHER), &[FIELD, APART]);
    let token = seat_token(&mut surface, 0);
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    silence(&mut surface, &guns[2..]);
    step(&mut surface, 100);
    silence(&mut surface, &guns[..2]);
    to_the_recap(&mut surface);
    let told = lines(&mut surface, &token);
    assert_eq!(told.len(), 2, "{told:?}");
    let seen: Vec<i64> = told.iter().map(|line| number(line, "seen_ms")).collect();
    let (first, second) = if seen[0] < seen[1] { (0, 1) } else { (1, 0) };
    assert_eq!(first, 1, "the feed's order is not the hearing's: {told:?}");
    let square = |at: usize| text_of(&told[at], "text")[..29].replace("Gunfire heard ", "");
    let recap = prose(&mut surface, &token, "get_recap");
    assert!(
        recap.contains(&format!("gunfire, first {}, reported", square(first))),
        "{recap} {told:?}"
    );
    assert!(!recap.contains(&square(second)), "{recap}");

    next_lull(&mut surface);
    let recap = prose(&mut surface, &token, "get_recap");
    assert_eq!(resumed_recap(&surface, Boundary::Lull), recap);
}

fn number(row: &Json, key: &str) -> i64 {
    match row.get(key) {
        Some(Json::Number(lexeme)) => lexeme.parse().expect("a whole number"),
        other => panic!("{key} is a number, not {other:?}"),
    }
}

/// `get_recap`'s words after a resume from a save of `surface`, which is in the Lull
/// after a round.
fn resumed_recap(surface: &Surface, boundary: Boundary) -> String {
    let last = surface.last_push(boundary).expect("the last Push");
    let mut resumed = resumed_from(surface);
    resumed
        .restore_last_push(boundary, &last)
        .expect("a save's own record");
    let token = seat_token(&mut resumed, 0);
    prose(&mut resumed, &token, "get_recap")
}

/// A seat that heard gunfire only roughly has no line in its feed, and its recap says
/// so, with no place and no time, and after a resume. One made as the next Push begins
/// has neither, and the recap says that.
#[test]
fn gunfire_too_broad_to_place_is_in_the_recap() {
    const BROADLY: &str = "Your machines heard gunfire, but too roughly to name a square.";
    const UNKEPT: &str =
        "This match was resumed since, and what your machines heard in this round was not kept.";
    let mut surface = pushed(Ears::OnePost, (ONE, OTHER), &[FIELD], A_WHILE);
    let token = seat_token(&mut surface, 0);
    to_the_recap(&mut surface);
    assert!(lines(&mut surface, &token).is_empty());
    let recap = prose(&mut surface, &token, "get_recap");
    assert!(recap.contains(BROADLY), "{recap}");
    assert_eq!(recap.matches("gunfire").count(), 1, "{recap}");
    // The others fired, and hold nothing they cannot account for.
    for seat in [1, 2] {
        let token = seat_token(&mut surface, seat);
        let recap = prose(&mut surface, &token, "get_recap");
        assert_eq!(
            recap.contains(BROADLY),
            holds_broad(&surface, seat),
            "{recap}"
        );
    }

    next_lull(&mut surface);
    let recap = prose(&mut surface, &token, "get_recap");
    assert!(recap.contains(BROADLY), "{recap}");
    assert_eq!(resumed_recap(&surface, Boundary::Lull), recap);
    let sealed = resumed_recap(&surface, Boundary::Sealed);
    assert!(sealed.contains(UNKEPT), "{sealed}");
    assert!(!sealed.contains(BROADLY), "{sealed}");
}

fn holds_broad(surface: &Surface, seat: u8) -> bool {
    let world = world_of(surface);
    let tight = world.rules().sensing().ear_tight_squares.get();
    (world.heard_by(Holder::Seat(SeatId::new(seat))).iter()).any(|row| row.patch.count() > tight)
}

/// A scout's older and broader copy of what the seat was told since is no news, and
/// the test switch does not mark one.
#[test]
fn a_scouts_older_copy_is_not_unreported() {
    let mut surface = edited_from(&hosted(3, PUSH_MS, 3), PUSH_MS, |world| {
        set_ears(world, Ears::Posts);
        let home = core(world, ME);
        let [x, y] = FIELD;
        unit(world, home, UnitKind::Scout, [x - 50, y - 50]);
        fight(world, (ONE, OTHER), FIELD);
        world.step(&mut Enc::default()).expect("a tick");
    });
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    let mine = switched_on(&mut surface);
    let world = world_of(&surface);
    let scout = (0..world.units().ids().len())
        .map(|row| UnitId::new(world.units().ids()[row]))
        .find(|unit| {
            let rows = world.unit_heard(*unit);
            !rows.is_empty() && rows != world.heard_by(Holder::Seat(ME))
        })
        .expect("the scout heard it too");
    let (theirs, told) = (
        world.unit_heard(scout)[0],
        world.heard_by(Holder::Seat(ME))[0],
    );
    assert_ne!(theirs.patch, told.patch, "the scene");
    assert!(theirs.patch.count() > told.patch.count(), "the scene");
    let rows = heard(&mut surface, &mine);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].get("unreported"), None, "{rows:?}");
}

/// What was heard comes after a list of entities past a page, each row once, in one
/// order, and a page's cut may fall between two rows: all through `get_view`.
#[test]
fn what_was_heard_is_paged_after_the_entities() {
    use pharmakos_gateway::viewfeed::VIEW_PAGE_BYTES;
    const ENVELOPE: usize = 2 * 1024;
    let fights = [SOUTH_WEST, FIELD, APART];
    let (mut surface, _) = scene_of(
        &hosted(3, LONG_PUSH_MS, 3),
        LONG_PUSH_MS,
        Ears::Posts,
        (ONE, OTHER),
        &fights,
    );
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    surface.set_limits(Limits {
        per_tick: u32::MAX,
        per_window: u32::MAX,
        window_ticks: 1,
    });
    let token = seat_token(&mut surface, 0);
    let all: Vec<Vec<u8>> = heard(&mut surface, &token).iter().map(squares_of).collect();
    assert_eq!(all.len(), fights.len());
    let mut sites = lone_ground(&surface);
    // More than a page of them, to learn what a full one takes.
    let mut walls = 1_700;
    let mut cut = false;
    for _ in 0..60 {
        lay(&mut surface, sites.drain(..walls));
        // Past the chunks, so that a page holds only the lists.
        let cursor = view_pages(&mut surface, &token, "")
            .last()
            .map(|page| text_of(page, "next_cursor"))
            .expect("a page");
        let pages = view_pages(&mut surface, &token, &cursor);
        let (mut rows, mut pages_with, mut lengths) = (Vec::new(), 0, Vec::new());
        for page in &pages {
            let bytes = pharmakos_proto::json::write(page).len();
            assert!(bytes <= VIEW_PAGE_BYTES + ENVELOPE, "{bytes} bytes");
            let entities = array_of(page, "entities");
            assert!(
                pages_with == 0 || entities.is_empty(),
                "the entities come first"
            );
            if page.get("heard").is_some() {
                pages_with += 1;
                rows.extend(array_of(page, "heard"));
            }
            if !entities.is_empty() || page.get("heard").is_some() {
                lengths.push(bytes);
            }
        }
        let patches: Vec<Vec<u8>> = rows.iter().map(squares_of).collect();
        assert_eq!(patches, all, "each once, in one order");
        cut |= pages_with > 1;
        if cut {
            break;
        }
        // A wall takes some 305 bytes and the rows some 600 together, so near a page's
        // end a wall at a time cannot step over them.
        let last = lengths.last().expect("a page");
        walls = (lengths[0].saturating_sub(*last))
            .checked_div(310)
            .expect("not nought")
            .max(1);
    }
    assert!(cut, "a page's cut fell among the rows");
}

/// Lone ground voxels far from every fight and ear, none touching another.
fn lone_ground(surface: &Surface) -> Vec<[i32; 3]> {
    use pharmakos_sim::voxels::Material;
    let world = world_of(surface);
    let top = |x: i32, y: i32| {
        (0..64).rev().map(|z| [x, y, z]).find(|at| {
            world
                .voxels()
                .get(*at)
                .is_some_and(|held| held != Material::AIR)
        })
    };
    (4..120)
        .chain(280..380)
        .step_by(2)
        .flat_map(|y| (4..380).step_by(2).filter_map(move |x| top(x, y)))
        .collect()
}

/// Walls of the reader's own at `sites`, through the host's queue.
fn lay(surface: &mut Surface, sites: impl Iterator<Item = [i32; 3]>) {
    use pharmakos_sim::voxels::{Material, VoxelEdit};
    for at in sites {
        let edit = VoxelEdit::Set {
            at,
            material: Material::WALL_SEAT_0,
            by: None,
        };
        while (surface.host_mut().expect("a match"))
            .file_voxel_edit(edit)
            .is_err()
        {
            assert_eq!(step(surface, 1), 1, "a tick takes the queue's share");
        }
    }
    assert_eq!(step(surface, 1), 1, "the last land");
}

/// The recap's words of gunfire, from their first on.
fn of_gunfire(recap: &str) -> &str {
    recap
        .split_once("Your machines heard gunfire")
        .map_or("", |(_, rest)| rest)
}

/// Play round 2 whole from round 1's recap.
fn round_two(surface: &mut Surface) {
    next_lull(surface);
    assert!(surface.begin_push().expect("round 2"));
    to_the_recap(surface);
}

/// Guns that fire on from one Push into the next are one noise, said once: the second
/// round's feed has no line of them, and its recap says where they are, as its view and
/// the next briefing do, and so after a resume. Broad gunfire beside them does not make
/// the place too rough to name.
#[test]
fn guns_that_fire_on_are_in_the_next_rounds_recap() {
    const FAR: [i32; 2] = [100, 280];
    for fights in [&[FIELD][..], &[FIELD, FAR]] {
        let mut surface = pushed(Ears::Posts, (ONE, OTHER), fights, A_WHILE);
        let token = seat_token(&mut surface, 0);
        to_the_recap(&mut surface);
        let told = lines(&mut surface, &token);
        assert_eq!(told.len(), 1, "{told:?}");
        let square = text_of(&told[0], "text").replace("Gunfire heard ", "");

        round_two(&mut surface);
        assert!(lines(&mut surface, &token).is_empty(), "said once");
        assert_eq!(
            holds_broad(&surface, 0),
            fights.len() == 2,
            "the scene: {fights:?}"
        );
        let recap = prose(&mut surface, &token, "get_recap");
        assert_eq!(of_gunfire(&recap), format!(" {square}"), "{recap}");
        next_lull(&mut surface);
        let briefing = prose(&mut surface, &token, "get_briefing");
        assert!(
            briefing.contains(square.trim_end_matches('.')),
            "{briefing}"
        );
        assert_eq!(resumed_recap(&surface, Boundary::Lull), recap);
    }
}

/// Gunfire of round 1 alone, narrow or broad, is still held in round 2 and is not in its
/// recap, live or after a resume.
#[test]
fn gunfire_of_the_round_before_is_not_in_the_recap() {
    for ears in [Ears::Posts, Ears::OnePost] {
        let (mut surface, guns) = scene(ears, (ONE, OTHER), &[FIELD]);
        let token = seat_token(&mut surface, 0);
        assert!(surface.begin_push().expect("a hosted match"));
        step(&mut surface, 200);
        silence(&mut surface, &guns);
        to_the_recap(&mut surface);
        let first = prose(&mut surface, &token, "get_recap");
        assert_ne!(of_gunfire(&first), "", "{ears:?}: {first}");

        round_two(&mut surface);
        assert_eq!(heard(&mut surface, &token).len(), 1, "{ears:?}: held still");
        let recap = prose(&mut surface, &token, "get_recap");
        assert_eq!(of_gunfire(&recap), "", "{ears:?}: {recap}");
        next_lull(&mut surface);
        assert_eq!(resumed_recap(&surface, Boundary::Lull), recap, "{ears:?}");
    }
}

/// A seat whose fog is lifted sees who fires, and is told of no gunfire in the view or
/// the briefing. The recap still says what its machines heard: a match lifts the fog as
/// it ends, and its last recap is of the round before that.
#[test]
fn lifted_fog_leaves_gunfire_to_the_recap_alone() {
    let mut surface = pushed(Ears::Posts, (ONE, OTHER), &[FIELD], A_WHILE);
    let token = seat_token(&mut surface, 0);
    assert_eq!(heard(&mut surface, &token).len(), 1, "the scene");
    surface.fog().eliminate(ME);
    assert!(heard(&mut surface, &token).is_empty());
    to_the_recap(&mut surface);
    assert!(heard(&mut surface, &token).is_empty());
    let recap = prose(&mut surface, &token, "get_recap");
    assert!(recap.contains("Your machines heard gunfire"), "{recap}");
    next_lull(&mut surface);
    let briefing = prose(&mut surface, &token, "get_briefing");
    assert!(!briefing.contains("gunfire"), "{briefing}");
    assert_eq!(
        world_of(&surface).heard_by(Holder::Seat(ME)).len(),
        1,
        "it holds some"
    );
}

/// The test switch shows what the reader's own machines hold, and never what another
/// seat's unit or Stake heard.
#[test]
fn the_test_switch_shows_nothing_of_another_seats_machines() {
    let mut out = Vec::new();
    let mut surface = edited_from(&hosted(3, PUSH_MS, 3), PUSH_MS, |world| {
        let [x, y] = FIELD;
        out.push(stake(
            world,
            ONE,
            [x - OFF, y],
            MandateKind::Survey,
            HOLD_FIRE,
        ));
        let home = core(world, ONE);
        unit(world, home, UnitKind::Scout, [x, y - OFF]);
        fight(world, (ONE, OTHER), FIELD);
        world.step(&mut Enc::default()).expect("a tick");
    });
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    let mine = switched_on(&mut surface);
    let world = world_of(&surface);
    assert!(!world.beacon_heard(out[0]).is_empty(), "their Stake did");
    let units = world.units();
    let theirs = (0..units.ids().len()).any(|row| {
        units.seats()[row] == ONE.raw()
            && !world.unit_heard(UnitId::new(units.ids()[row])).is_empty()
    });
    assert!(theirs, "and their unit");
    assert!(!somebody_holds_it(&surface), "and none of the reader's");
    let rows = heard(&mut surface, &mine);
    assert!(rows.is_empty(), "{rows:?}");
}

/// Two scouts out of touch hear the same guns, one from nearer: the test switch shows
/// what both hold, since the seat was told neither.
#[test]
fn what_two_machines_hold_is_shown_of_both() {
    let [x, y] = FIELD;
    for places in [
        [[x - 70, y - 10], [x + 30, y - 30]],
        [[x - 40, y], [x - 80, y]],
    ] {
        let mut surface = edited_from(&hosted(3, PUSH_MS, 3), PUSH_MS, |world| {
            let home = core(world, ME);
            for at in places {
                unit(world, home, UnitKind::Scout, at);
            }
            fight(world, (ONE, OTHER), FIELD);
            world.step(&mut Enc::default()).expect("a tick");
        });
        assert!(surface.begin_push().expect("a hosted match"));
        step(&mut surface, A_WHILE);
        let mine = switched_on(&mut surface);
        let rows = heard(&mut surface, &mine);
        assert_eq!(rows.len(), 2, "{places:?}: {rows:?}");
    }
}

/// Everything the reader is told through a Push, its recap and the next Lull is the same,
/// byte for byte, whether guns fired that only a machine out of touch heard, or nobody,
/// or none did. But for its rank: the guns cost their target some of its score, and a
/// seat is told in every Lull how its own ranks.
#[test]
fn guns_the_seat_was_not_told_of_change_nothing() {
    for ears in [Ears::CutOff, Ears::Scout, Ears::Nobody] {
        let told = |roe: u8| {
            let mut surface = edited_from(&hosted(3, PUSH_MS, 3), PUSH_MS, |world| {
                set_ears(world, ears);
                let [x, y] = FIELD;
                let gun_home = stake(world, ONE, [x - 3, y], MandateKind::Defend, roe);
                let mark_home = stake(world, OTHER, [x + 6, y], MandateKind::Defend, HOLD_FIRE);
                unit(world, gun_home, UnitKind::Raider, [x - 1, y]);
                unit(world, mark_home, UnitKind::Raider, [x + 5, y]);
                world.step(&mut Enc::default()).expect("a tick");
            });
            let token = seat_token(&mut surface, 0);
            let mut answers = Vec::new();
            let mut ask = |surface: &mut Surface, when: &str| {
                for (method, params) in [
                    ("get_view", "{}"),
                    ("get_segment_feed", r#"{"detail":"full"}"#),
                    ("get_briefing", "{}"),
                    ("get_recap", "{}"),
                ] {
                    let answer = call(surface, &token, method, params);
                    let mut answer = pharmakos_proto::json::write(&answer);
                    if (when, method) == ("the Lull", "get_briefing") {
                        for rank in 1..=3 {
                            answer = answer
                                .replace(&format!(r#""rank": {rank},"#), "its rank")
                                .replace(&format!("ranks you {rank} of 3"), "ranks you");
                        }
                    }
                    answers.push((format!("{when}: {method}"), answer));
                }
            };
            assert!(surface.begin_push().expect("a hosted match"));
            for _ in 0..4 {
                step(&mut surface, 40);
                ask(&mut surface, "the Push");
            }
            let holds = somebody_holds_it(&surface);
            to_the_recap(&mut surface);
            ask(&mut surface, "the recap");
            next_lull(&mut surface);
            ask(&mut surface, "the Lull");
            (answers, holds)
        };
        let (fired, held) = (told(FREE_FIRE), told(HOLD_FIRE));
        assert_eq!(fired.1, ears != Ears::Nobody, "{ears:?}: the scene");
        assert!(!held.1, "{ears:?}: none fired");
        for (a, b) in fired.0.iter().zip(&held.0) {
            assert_eq!(a, b, "{ears:?}");
        }
    }
}

/// The pages of `token`'s view that list entities or what was heard, as served but with
/// their chunks left out, one a line.
fn served(surface: &mut Surface, token: &Token) -> String {
    let mut out = String::new();
    for page in view_pages(surface, token, "") {
        let Json::Object(fields) = page else {
            panic!("a page is an object");
        };
        if !fields.iter().any(|(key, _)| key == "entities") {
            continue;
        }
        let kept = Json::Object(
            fields
                .into_iter()
                .filter(|(key, _)| key != "chunks")
                .collect(),
        );
        out.extend(
            pharmakos_proto::json::write(&kept)
                .lines()
                .map(str::trim_start),
        );
        out.push('\n');
    }
    out
}

/// The view of gunfire the client's decoder and its picture are made from (M8's `ears5`),
/// through the byte copy `godot/fixtures/view_heard.jsonl`, with the test switch on: in a
/// Push, a fight that stopped, others that go on, one of them in a broad patch, and one that a
/// scout alone hears; the next Lull's, with nothing of a "now" and nothing unreported; and
/// early in the next Push, new fights over what was heard a minute ago or more.
#[test]
fn the_view_heard_golden() {
    let [x, y] = FIELD;
    let far = [x + 120, y + 100];
    let mut stopped = Vec::new();
    let mut surface = edited_from(&hosted(3, LONG_PUSH_MS, 3), LONG_PUSH_MS, |world| {
        set_ears(world, Ears::Posts);
        let home = core(world, ME);
        unit(world, home, UnitKind::Scout, [x + 80, y + 100]);
        for at in [FIELD, APART, [x, y - 130], far] {
            let guns = fight(world, (ONE, OTHER), at);
            if at == FIELD {
                stopped.extend(guns);
            }
            // More to fire at, so that it goes on for half a minute.
            let mark = [at[0] + 6, at[1] + 3];
            stake(world, OTHER, mark, MandateKind::Defend, HOLD_FIRE);
        }
        world.step(&mut Enc::default()).expect("a tick");
    });
    let mut out = String::new();
    // How many rows the view holds, and of them those heard now, unreported, and a minute old.
    let mut told = |surface: &mut Surface| {
        let mine = switched_on(surface);
        out.push_str(&served(surface, &mine));
        let rows = heard(surface, &mine);
        let of = |key, value: &Json| {
            rows.iter()
                .filter(|row| row.get(key) == Some(value))
                .count()
        };
        let yes = Json::Bool(true);
        let old = Json::String(String::from("a_minute"));
        [
            rows.len(),
            of("now", &yes),
            of("unreported", &yes),
            of("age_step", &old),
        ]
    };
    assert!(surface.begin_push().expect("a hosted match"));
    step(&mut surface, A_WHILE);
    silence(&mut surface, &stopped);
    step(&mut surface, 520);
    assert_eq!(told(&mut surface), [4, 2, 1, 0]);

    to_the_recap(&mut surface);
    next_lull(&mut surface);
    assert_eq!(told(&mut surface), [3, 0, 0, 2]);

    let mut surface = edited_from(&surface, LONG_PUSH_MS, |world| {
        for at in [[x + 26, y + 26], [x + 60, y - 30], far] {
            fight(world, (ONE, OTHER), at);
        }
        world.step(&mut Enc::default()).expect("a tick");
    });
    assert!(surface.begin_push().expect("the next Push"));
    step(&mut surface, A_WHILE);
    assert_eq!(told(&mut surface), [5, 2, 1, 1]);
    assert_eq!(out.lines().count(), 3, "one completing page in each phase");
    held_to_golden("view_heard", &out);
}

/// Writes `out` as the fresh keyframe golden `case` and holds it to the committed one, byte
/// for byte.
fn held_to_golden(case: &str, out: &str) {
    let of = |root: std::path::PathBuf| root.join("golden").join("gateway").join(case);
    let fresh = of(support::target_dir());
    std::fs::create_dir_all(&fresh).expect("the fresh output's folder");
    std::fs::write(fresh.join("actual.keyframe.jsonl"), out).expect("the fresh output");
    let committed = of(support::workspace_root().join("tests")).join("expected.keyframe.jsonl");
    let expected = std::fs::read_to_string(&committed).unwrap_or_else(|_| {
        panic!(
            "no committed golden at {}: a new case is committed by copying the fresh output \
             beside it, byte for byte, once it is right",
            committed.display()
        )
    });
    assert_eq!(
        expected,
        out,
        "the golden at {} moved; the pull request has to say which input moved it",
        committed.display()
    );
}
