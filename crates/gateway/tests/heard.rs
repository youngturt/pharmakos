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
use pharmakos_gateway::save::Boundary;
use pharmakos_gateway::scopes::{Scope, ScopeSet};
use pharmakos_gateway::surface::Surface;
use pharmakos_gateway::token::{Subject, Token};
use pharmakos_proto::json::{Json, base64};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::picture::Holder;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::tables::{BeaconId, Common, PRIORITY_NORMAL, SeatId, UnitId, UnitKind};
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

/// How far off a fight the reader's ears are: past every eye, inside gunfire's reach.
const OFF: i32 = 40;

/// Ticks enough for the guns to open fire and for every ear to have its turn.
const A_WHILE: u32 = 80;

/// The middle of the map, out of every core's hearing.
const FIELD: [i32; 2] = [192, 192];

/// A fight the two posts place apart from [`FIELD`]'s.
const APART: [i32; 2] = [140, 218];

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

/// A match in round 1's Lull with a fight at each of `fights` once its Push opens, and
/// each fight's gun and the Stake that would raise another.
fn scene(ears: Ears, seats: (SeatId, SeatId), fights: &[[i32; 2]]) -> (Surface, Vec<DamageTarget>) {
    let mut guns = Vec::new();
    let surface = edited_from(&hosted(3, PUSH_MS, 3), PUSH_MS, |world| {
        let [x, y] = FIELD;
        let home = core(world, ME);
        let post = |world: &mut World, at| stake(world, ME, at, MandateKind::Survey, HOLD_FIRE);
        match ears {
            Ears::Posts | Ears::CutOff => {
                let west = post(world, [x - OFF, y]);
                let south = post(world, [x, y - OFF]);
                assert!(world.lay_cable_directly(ME, west, south));
                if ears == Ears::Posts {
                    assert!(world.lay_cable_directly(ME, home, west));
                }
            }
            Ears::OnePost => {
                let far = post(world, [x - 2 * OFF, y]);
                assert!(world.lay_cable_directly(ME, home, far));
            }
            Ears::Scout => {
                unit(world, home, UnitKind::Scout, [x - OFF, y]);
            }
            Ears::Commander => {
                let commander = world.commander_of(ME).expect("a commander");
                let at = on(world, [x - OFF, y]);
                assert!(world.place_unit_directly(commander, at));
            }
            Ears::Nobody => {}
        }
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

/// The test switch shows it, marked, in a Push and in no other phase, and to the
/// host's own client alone.
#[test]
fn it_is_with_the_test_switch() {
    for ears in [Ears::Scout, Ears::CutOff] {
        let mut surface = pushed(ears, (ONE, OTHER), &[FIELD], A_WHILE);
        let other = seat_token(&mut surface, 0);
        let scopes = ScopeSet::of(&[Scope::Observe, Scope::Plan, Scope::PlanSubmit, Scope::Docs]);
        let (tick, held) = (surface.time().tick, surface.match_id().to_owned());
        let (mine, handle) = surface
            .tokens()
            .mint(Subject::Seat(ME), &held, scopes, tick)
            .expect("minted");
        surface.offer_unreported_view(handle);
        let admin = admin_token(&mut surface);
        let on = call(
            &mut surface,
            &admin,
            "set_unreported_view",
            r#"{"on":true}"#,
        );
        let _on = result(&on, "set_unreported_view");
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
    assert_eq!(host.runner().round(), 2);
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
