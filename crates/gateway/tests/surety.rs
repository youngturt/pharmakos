// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Surety on the view feed (M4, `sur0`; `docs/design/holdfast.md`, sections
//! 7 and 13; decisions-log item 314): a guarantor's mark and a ward's
//! guarantors, by the viewer's own names, told to the beacon's own seat
//! alone; an enemy that sees the ward is told its grade in force and nothing
//! else of its trust.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

mod support;

use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::host::Host;
use pharmakos_gateway::surface::Surface;
use pharmakos_proto::json::Json;
use pharmakos_sim::holdfast::{FirstRound, Press};
use pharmakos_sim::math::quantity::Ms;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId};
use pharmakos_sim::world::{World, WorldConfig};
use support::{FIRST_LULL_MS, MATCH, SEED, SEGMENT_MS, array_of, rules, seat_token, text_of};

fn config() -> WorldConfig {
    WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![SEGMENT_MS],
            round_limit: 3,
            first_round: Some(FirstRound::WarmStart),
        },
    }
}

/// A casual match under Warm start, resumed from a world in which seat 0's
/// core, vouched by the setting, is underwritten, and a second Stake of seat
/// 0 stands six columns from it, inside its holding: the ward.
fn with_a_ward() -> Surface {
    let mut world = World::new(&config()).expect("a world");
    let core = BeaconId::new(
        u32::try_from(
            world
                .beacons()
                .row_of_ordinal(SeatId::new(0), 0)
                .expect("seat 0's core"),
        )
        .expect("a row"),
    );
    let at = world.beacons().positions()[world.beacons().row_of(core).unwrap().index()];
    let x = at[0].floor_voxels();
    let y = at[1].floor_voxels();
    let spot = world.standing_point([x + 6, y, 0]);
    let ward = world
        .place_beacon_directly(SeatId::new(0), spot, MandateKind::Build, PRIORITY_NORMAL)
        .expect("room for a beacon");
    assert!(world.press_directly(core, Press::Underwrite));
    hosting(&world, ward)
}

/// A casual match resumed from `world`, in which `ward` is a ward, at its
/// first Lull.
fn hosting(world: &World, ward: BeaconId) -> Surface {
    let bytes = Snapshot::capture(world)
        .expect("a world between ticks")
        .to_bytes()
        .expect("it encodes");
    let mut host = Host::open(&config(), None).expect("a match");
    host.resume(&bytes).expect("the world resumes");
    assert!(
        host.world().is_warded(ward),
        "the restore worked the ward out"
    );
    let mut surface = Surface::new(
        MATCH,
        SEED,
        rules(),
        FogPolicy::casual(),
        &[SeatId::new(0), SeatId::new(1)],
    )
    .expect("a match id");
    surface.attach(host).expect("attached");
    surface
        .set_phase_remaining_ms(Ms::new(FIRST_LULL_MS))
        .expect("a custom match takes a countdown");
    surface.open_lull().expect("the Lull");
    surface
}

/// Every entity the viewer is sent, over every page.
fn entities(surface: &mut Surface, seat: u8) -> Vec<Json> {
    let token = seat_token(surface, seat);
    support::view_pages(surface, &token, "")
        .iter()
        .flat_map(|page| array_of(page, "entities"))
        .collect()
}

/// Every beacon of `owner` among what the viewer is sent.
fn beacons_of(listed: &[Json], owner: &str) -> Vec<Json> {
    listed
        .iter()
        .filter(|entity| text_of(entity, "kind") == "beacon" && text_of(entity, "owner") == owner)
        .cloned()
        .collect()
}

#[test]
fn the_own_seat_is_told_its_guarantor_and_its_wards_guarantors() {
    let mut surface = with_a_ward();
    let listed = entities(&mut surface, 0);
    let own = beacons_of(&listed, "seat.0");
    let core = own
        .iter()
        .find(|entity| text_of(entity, "id") == "b_00")
        .expect("the core is listed");
    assert_eq!(core.get("underwritten"), Some(&Json::Bool(true)));
    assert_eq!(text_of(core, "grade"), "vouched");
    assert!(core.get("guarantors").is_none(), "a guarantor is no ward");
    let ward = own
        .iter()
        .find(|entity| text_of(entity, "id") == "b_01")
        .expect("the ward is listed");
    assert_eq!(text_of(ward, "grade"), "vouched", "Vouched through surety");
    assert_eq!(
        ward.get("guarantors"),
        Some(&Json::Array(vec![Json::String(String::from("b_00"))])),
        "{ward:?}"
    );
    assert!(ward.get("underwritten").is_none());
    assert!(
        ward.get("pressed").is_none(),
        "the record's grade is lower than the grade in force, so no hollow mark"
    );
}

#[test]
fn an_enemy_that_sees_the_ward_is_told_its_grade_and_nothing_else_of_its_trust() {
    let mut surface = with_a_ward();
    let listed = entities(&mut surface, 1);
    let theirs = beacons_of(&listed, "seat.0");
    assert_eq!(theirs.len(), 2, "a casual match shows seat 0's two Stakes");
    for beacon in &theirs {
        assert_eq!(text_of(beacon, "grade"), "vouched");
        for key in ["underwritten", "guarantors", "pressed", "entered"] {
            assert!(
                beacon.get(key).is_none(),
                "{key} told to an enemy: {beacon:?}"
            );
        }
    }
}

#[test]
fn a_no_fog_spectator_is_told_surety_and_a_fogged_spectator_and_admin_are_not() {
    let mut surface = with_a_ward();
    let listed = |surface: &mut Surface, token: &pharmakos_gateway::token::Token| -> Vec<Json> {
        support::view_pages(surface, token, "")
            .iter()
            .flat_map(|page| array_of(page, "entities"))
            .filter(|entity| text_of(entity, "kind") == "beacon")
            .collect()
    };
    let nofog = support::spectator_token(&mut surface, true);
    let seen = listed(&mut surface, &nofog);
    assert!(
        seen.iter()
            .any(|entity| entity.get("underwritten") == Some(&Json::Bool(true))),
        "a no-fog spectator sees every seat's trust: {seen:?}"
    );
    assert!(seen.iter().any(|entity| entity.get("guarantors").is_some()));
    let fogged = support::spectator_token(&mut surface, false);
    let admin = support::admin_token(&mut surface);
    for token in [&fogged, &admin] {
        for entity in listed(&mut surface, token) {
            for key in ["underwritten", "guarantors"] {
                assert!(entity.get(key).is_none(), "{key} told: {entity:?}");
            }
        }
    }
}

/// The Ledger is told a ward's guarantors by the sim (M4's `sur2`;
/// decisions-log item 317): a rote installed at the ward in a hosted match
/// raises `W0508` naming its one guarantor, and no `W0504`, so the scope the
/// gateway builds from a world the sim made passes the scope's own check.
#[test]
fn the_ledger_names_a_wards_one_guarantor_in_a_hosted_match() {
    let mut surface = with_a_ward();
    let token = seat_token(&mut surface, 0);
    let text = concat!(
        r#"{"schema_version":{"major":1},"meta":{"title":"case","author_kind":"HUMAN"},"#,
        r#""kind":"PLAYBOOK","declarative":{"route":[{"label":"v","interface":{"#,
        r#""beacon":{"beacon_id":"b_01"},"rows":[{"install_rote":{"rote":{"id":"sentry.kin","#,
        r#""machine":"sentry","cards":[{"when":{"unanswered_in_arc":{}},"act":{"fire":{}}},"#,
        r#"{"when":{"answered":{}},"act":{"hold_fire":{}}}]}}}]}}]},"#,
        r#""fallback":{"hold":{"at":{"beacon_anchor":{"safest":{}}}}}}"#
    );
    let params = format!(r#"{{"playbook_jsonc":{}}}"#, support::quote(text));
    let answer = support::call(&mut surface, &token, "verify_plan", &params);
    let checked = support::result(&answer, "verify_plan");
    let diagnostics = checked
        .get("report")
        .map(|report| array_of(report, "diagnostics"))
        .expect("a report");
    let codes: Vec<String> = diagnostics
        .iter()
        .map(|diagnostic| text_of(diagnostic, "code"))
        .collect();
    assert!(!codes.contains(&"W0504".to_owned()), "{codes:?}");
    let warned: Vec<String> = diagnostics
        .iter()
        .filter(|diagnostic| text_of(diagnostic, "code") == "W0508")
        .map(|diagnostic| text_of(diagnostic, "message"))
        .collect();
    assert_eq!(warned.len(), 1, "{codes:?}");
    assert!(
        warned[0].contains("rest on one guarantor, `b_00`"),
        "{warned:?}"
    );
}

/// A seat's own guarantor at `dx` voxels west of its core and a ward 6
/// further, placed in `world`: the guarantor vouched by hand and
/// underwritten. Returns (guarantor, ward).
fn guarantor_and_ward(world: &mut World, seat: u8, dx: i32) -> (BeaconId, BeaconId) {
    let core = world
        .beacons()
        .row_of_ordinal(SeatId::new(seat), 0)
        .expect("the seat's core");
    let at = world.beacons().positions()[core];
    let x = at[0].floor_voxels();
    let y = at[1].floor_voxels();
    let mut stake = |dx: i32| {
        let spot = world.standing_point([x + dx, y, 0]);
        world
            .place_beacon_directly(SeatId::new(seat), spot, MandateKind::Build, PRIORITY_NORMAL)
            .expect("room for a beacon")
    };
    let guarantor = stake(dx);
    let ward = stake(dx - 6);
    assert!(world.press_directly(guarantor, Press::Vouch));
    assert!(world.press_directly(guarantor, Press::Underwrite));
    (guarantor, ward)
}

/// Knock `beacon` down: damage past any beacon's hit points, filed for the
/// next tick.
fn knock_down(surface: &mut Surface, beacon: BeaconId) {
    let host = surface.host_mut().expect("a hosted match");
    assert!(
        host.file_damage(pharmakos_sim::world::DamageOrder {
            target: pharmakos_sim::world::DamageTarget::Beacon(beacon),
            amount: pharmakos_sim::math::quantity::Damage::new(i64::from(i32::MAX))
                .expect("a positive amount"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .is_ok(),
        "the damage queue took the order"
    );
}

/// Step the Push to its segment's end, filing `knock` before the tick whose
/// count of ticks stepped reaches `at`.
fn run_knocking(surface: &mut Surface, at: u32, knock: &[BeaconId]) {
    assert!(surface.begin_push().expect("the Push begins"));
    let mut stepped = 0_u32;
    loop {
        if stepped == at {
            for beacon in knock {
                knock_down(surface, *beacon);
            }
        }
        let report = surface.step().expect("a tick").expect("a Push tick");
        stepped = stepped.saturating_add(1);
        if report.segment_ended {
            break;
        }
    }
}

/// `seat`'s recap prose.
fn recap(surface: &mut Surface, seat: u8) -> String {
    let token = seat_token(surface, seat);
    let answer = support::call(surface, &token, "get_recap", "{}");
    text_of(&support::result(&answer, "get_recap"), "prose")
}

/// The recap names a fallen guarantor and the wards it dropped (M4's surety;
/// decisions-log item 321). Seat 1's Stakes are placed before seat 0's, so
/// the sim, which tells a tick's drops by beacon row, tells seat 1's first;
/// both guarantors fall in the Push's first tick, to damage no seat is
/// credited with, so their rows are freed before that tick's surety pass
/// tells the wards dropped, and each seat's recap still names its own and
/// none of the other's. The record keeps its order
/// through a save: the Lull's save resumes, and its recap says the same.
#[test]
fn the_recap_names_a_fallen_guarantor_and_its_dropped_ward() {
    let mut world = World::new(&config()).expect("a world");
    let (theirs, their_ward) = guarantor_and_ward(&mut world, 1, 20);
    let (ours, our_ward) = guarantor_and_ward(&mut world, 0, -20);
    let rows: Vec<usize> = [theirs, their_ward, ours, our_ward]
        .iter()
        .map(|beacon| world.beacons().row_of(*beacon).expect("a row").index())
        .collect();
    assert!(
        rows.windows(2).all(|pair| pair[0] < pair[1]),
        "seat 1's Stakes take the lower rows: {rows:?}"
    );
    let mut surface = hosting(&world, our_ward);
    assert!(
        surface
            .host()
            .expect("hosted")
            .world()
            .is_warded(their_ward)
    );
    run_knocking(&mut surface, 0, &[theirs, ours]);
    let own = recap(&mut surface, 0);
    assert!(
        own.contains(" Guarantor b_01 fell at 0 s: b_02 dropped to Unkeyed."),
        "{own}"
    );
    assert_eq!(own.matches("Guarantor").count(), 1, "{own}");
    let other = recap(&mut surface, 1);
    assert!(
        other.contains(" Guarantor b_01 fell at 0 s: b_02 dropped to Unkeyed."),
        "{other}"
    );
    assert_eq!(other.matches("Guarantor").count(), 1, "{other}");

    assert!(surface.end_recap().expect("the recap ends"));
    surface.open_lull().expect("the next Lull");
    let saved = surface.lull_save().expect("a Lull saves");
    let host = Host::open(&config(), None).expect("a match");
    let mut resumed = Surface::new(
        MATCH,
        SEED,
        rules(),
        FogPolicy::casual(),
        &[SeatId::new(0), SeatId::new(1)],
    )
    .expect("a match id")
    .resume(
        host,
        &saved,
        pharmakos_gateway::save::Continuation {
            generation: 1,
            last_tick: 0,
        },
    )
    .expect("the Lull's save resumes");
    assert_eq!(recap(&mut resumed, 0), own);
    assert_eq!(recap(&mut resumed, 1), other);
}

/// A guarantor that falls in the segment's closing tick is the closed
/// segment's: the sim closes the segment before that tick's surety pass
/// tells the ward dropped, and the recap still names it, at the segment's
/// end.
#[test]
fn a_guarantor_that_falls_in_the_closing_tick_is_told() {
    let mut world = World::new(&config()).expect("a world");
    let (ours, our_ward) = guarantor_and_ward(&mut world, 0, -20);
    let mut surface = hosting(&world, our_ward);
    let closing = u32::try_from(SEGMENT_MS)
        .expect("a positive length")
        .checked_div(50)
        .expect("ticks of 50 ms")
        .checked_sub(1)
        .expect("a segment of ticks");
    run_knocking(&mut surface, closing, &[ours]);
    let own = recap(&mut surface, 0);
    assert!(
        own.contains(" Guarantor b_01 fell at 1 s: b_02 dropped to Unkeyed."),
        "{own}"
    );
}
