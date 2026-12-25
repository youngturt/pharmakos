// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The judgement line's algs as card words (M5's `study1`;
//! `docs/design/study.md`, sections 3.1 and 3.4; decisions-log item 325): a
//! card naming an alg its seat does not hold is skipped and counted, arming
//! reads a stranger in the holding whether it moves or not, clear line and
//! clear blast pass over a contact a shot would take one of the seat's own
//! with, the choosers pick among contacts, and own fire is told at a Stake
//! with a bench.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp::v1::Licence;
use pharmakos_sim::events::{Event, EventKind, OwnFire};
use pharmakos_sim::holdfast::{FirstRound, Grade, Press};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Hp;
use pharmakos_sim::power::dark_load;
use pharmakos_sim::rote::{Act, Card, Check, Chooser, Machine, Reading, RoteRefusal, Shot};
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::study::Line;
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_HIGH, PRIORITY_LOW, PRIORITY_NORMAL, SeatId, StructureKind, UnitId,
    UnitKind,
};
use pharmakos_sim::world::CombatDrop;
use pharmakos_sim::{RulesTable, World, WorldConfig};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0005;
const SEAT: SeatId = SeatId::new(0);
const ENEMY: SeatId = SeatId::new(1);
/// A beacon's rule of engagement that never fires, not even back.
const HOLD_FIRE: u8 = 1;

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world() -> World {
    world_of(rules())
}

fn world_of(rules: RulesTable) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules,
        match_settings: MatchSettings {
            segment_lengths_ms: vec![60_000],
            round_limit: 3,
            first_round: Some(FirstRound::WarmStart),
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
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

fn held_beacon(world: &mut World, of: SeatId, at: [Fx; 3]) -> BeaconId {
    let id = world
        .place_beacon_directly(of, at, MandateKind::Build, PRIORITY_NORMAL)
        .unwrap_or_else(|| panic!("a beacon for seat {}", of.raw()));
    hold(world, id);
    id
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

fn fire(when: Reading, check: Check, choose: Chooser) -> Card {
    Card {
        when,
        act: Act::Fire(Shot { check, choose }),
    }
}

fn of_kind(events: &[Event], kind: EventKind) -> Vec<Event> {
    events
        .iter()
        .filter(|event| event.kind == kind)
        .copied()
        .collect()
}

fn hp(world: &World, unit: UnitId) -> Option<Hp> {
    let row = world.units().row_of(unit).ok()?;
    world.units().hit_points().get(row.index()).copied()
}

/// A Sentry of seat 0's six voxels east of its core (vouched by hand under
/// Warm start, the core's own gun held), running `cards`, with `algs` awarded
/// and a judgement House at the core; seat 1's beacon far off. The world,
/// the core and the Sentry's place.
fn sentry(cards: &[Card], algs: &[Licence]) -> (World, BeaconId, [Fx; 3]) {
    sentry_in(world(), cards, algs)
}

/// [`sentry`] in a world of the caller's.
fn sentry_in(mut world: World, cards: &[Card], algs: &[Licence]) -> (World, BeaconId, [Fx; 3]) {
    let home = core(&world, SEAT);
    hold(&mut world, home);
    let centre = beacon_at(&world, home);
    let house = ground(&world, centre, -5, 0);
    world
        .raise_house(SEAT, home, house, Line::Judgement)
        .expect("a House");
    let here = ground(&world, centre, 6, 0);
    world
        .raise_structure(SEAT, home, StructureKind::Sentry, here)
        .expect("a Sentry");
    world
        .install_rote(home, Machine::Structure(StructureKind::Sentry), cards)
        .expect("the rote installs");
    // The core is pressed to the grade its cards need: a word held to an
    // alg needs Vouched, the marked-first chooser Commissioned.
    let needs = cards.iter().map(|card| card.needs()).max();
    if needs >= Some(Grade::Vouched) {
        assert!(world.press_directly(home, Press::Vouch));
    }
    if needs >= Some(Grade::Commissioned) {
        assert!(world.press_directly(home, Press::Commission));
    }
    for licence in algs {
        assert!(world.award_licence_directly(SEAT, *licence, 0));
    }
    (world, home, here)
}

fn enemy_beacon(world: &mut World, here: [Fx; 3]) -> BeaconId {
    let far = ground(world, here, 0, 40);
    held_beacon(world, ENEMY, far)
}

/// Play `ticks`, calling `each_tick` before each one; the Push's lines.
fn push(
    world: World,
    ticks: u64,
    each_tick: &mut dyn FnMut(&mut World, u64),
) -> (Vec<Event>, World) {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    for tick in 0..ticks {
        each_tick(runner.world_mut(), tick);
        let report = runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"));
        assert!(report.is_some(), "still in the Push");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
    (feed, runner.world().clone())
}

/// A raider of seat 1's that walks from `from` to `to` (each relative to the
/// Sentry) across the Sentry's arc and stops there.
fn walker(world: &mut World, here: [Fx; 3], from: (i32, i32), to: (i32, i32)) -> UnitId {
    let theirs = enemy_beacon(world, here);
    let start = ground(world, here, from.0, from.1);
    let raider = world
        .field_unit(ENEMY, theirs, UnitKind::Raider, start)
        .expect("a raider");
    let end = ground(world, here, to.0, to.1);
    world.send_unit_directly(raider.raw(), end);
    raider
}

// --- The alg lock, at run time. -------------------------------------------

#[test]
fn a_card_naming_an_alg_its_seat_does_not_hold_is_skipped_and_counted() {
    let card = fire(Reading::UnansweredInArc, Check::ClearLine, Chooser::Nearest);
    let (mut world, _, here) = sentry(&[card], &[]);
    walker(&mut world, here, (-4, 9), (4, 12));
    let (feed, world) = push(world, 120, &mut |_, _| {});
    assert!(of_kind(&feed, EventKind::FiredOnCard).is_empty());
    assert!(world.combat_counts().dropped(CombatDrop::CardLocked) > 0);

    let (mut world, _, here) = sentry(&[card], &[Licence::ClearLine]);
    walker(&mut world, here, (-4, 9), (4, 12));
    let (feed, world) = push(world, 120, &mut |_, _| {});
    assert!(!of_kind(&feed, EventKind::FiredOnCard).is_empty());
    assert_eq!(world.combat_counts().dropped(CombatDrop::CardLocked), 0);
}

/// A check its gun does not fit is refused at the install, as the compile
/// refuses it (`E0525`): no rote holds one, so a Push never meets one.
#[test]
fn an_install_refuses_a_check_its_gun_does_not_fit() {
    let blast = fire(
        Reading::UnansweredInArc,
        Check::ClearBlast,
        Chooser::Nearest,
    );
    let raw = Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(Shot::RAW),
    };
    let (mut world, home, _) = sentry(&[raw], &[]);
    assert_eq!(
        world.install_rote(home, Machine::Structure(StructureKind::Sentry), &[blast]),
        Err(RoteRefusal::CheckOffTheGun)
    );
}

/// A save whose rote holds a check its gun does not fit is no file a run
/// writes, and the restore refuses it.
#[test]
fn a_restore_refuses_a_check_its_gun_does_not_fit() {
    let raw = Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(Shot::RAW),
    };
    let (world, _, _) = sentry(&[raw], &[]);
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let good = Snapshot::capture(runner.world()).expect("between ticks");
    let restores = |file: &Snapshot| {
        let mut fresh = Runner::new(self::world()).unwrap_or_else(|error| panic!("{error}"));
        fresh.restore(file).is_ok()
    };
    assert!(restores(&good), "the file as written restores");
    let mut unfit = good.clone();
    let blast = Act::Fire(Shot {
        check: Check::ClearBlast,
        choose: Chooser::Nearest,
    });
    unfit.rote_act[0] = blast.id();
    assert!(!restores(&unfit), "clear blast on a Sentry");
}

// --- Arming. ----------------------------------------------------------------

/// Fire events after the world's tick `after`, by the tick each line carries.
fn fired_after(feed: &[Event], after: u32) -> usize {
    of_kind(feed, EventKind::FiredOnCard)
        .iter()
        .filter(|event| event.tick.raw() > after)
        .count()
}

#[test]
fn arming_reads_a_stranger_in_the_holding_once_it_stands_still() {
    // The Sentry holds fire while the raider paces inside the core's holding,
    // then the raider stands still and the card under test is installed.
    // Only arming reads a contact that no longer moves.
    let run = |card: Card, algs: &[Licence]| {
        let quiet = [Card {
            when: Reading::Answered,
            act: Act::HoldFire,
        }];
        let (mut world, home, here) = sentry(&quiet, algs);
        let theirs = enemy_beacon(&mut world, here);
        let spots = [ground(&world, here, -1, 9), ground(&world, here, 1, 9)];
        let raider = world
            .field_unit(ENEMY, theirs, UnitKind::Raider, spots[0])
            .expect("a raider");
        let mut stood: Option<(u32, [Fx; 3])> = None;
        let (feed, end) = push(world, 300, &mut |world, tick| {
            let Ok(row) = world.units().row_of(raider) else {
                return;
            };
            let at = world.units().positions()[row.index()];
            match stood {
                // Held where it stopped: placed on its own column, which is
                // no motion.
                Some((_, there)) => {
                    let _ = world.place_unit_directly(raider, there);
                }
                // Four seconds of pacing to and fro, so the Sentry challenges
                // it and the challenge runs out unanswered.
                None if tick < 80 => {
                    if tick % 20 == 0 {
                        let side = usize::from(tick % 40 < 20);
                        world.send_unit_directly(raider.raw(), spots[side]);
                    }
                }
                None => {
                    stood = Some((world.tick().raw(), at));
                    let _ = world.place_unit_directly(raider, at);
                    world
                        .install_rote(home, Machine::Structure(StructureKind::Sentry), &[card])
                        .expect("the card under test installs");
                }
            }
        });
        let (stood, _) = stood.expect("the raider stands");
        assert!(
            !end.holdfast().challenges().is_empty(),
            "the Sentry still holds its challenge of the raider"
        );
        assert_eq!(end.combat_counts().dropped(CombatDrop::CardLocked), 0);
        (feed, stood)
    };
    let raw = Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(Shot::RAW),
    };
    let (feed, stood) = run(raw, &[]);
    assert_eq!(
        fired_after(&feed, stood),
        0,
        "unanswered motion is read only while it moves"
    );
    let arming = fire(Reading::StrangerInHolding, Check::None, Chooser::Nearest);
    let (feed, stood) = run(arming, &[Licence::Arming]);
    assert!(
        fired_after(&feed, stood) > 0,
        "a stranger in the holding is read standing still"
    );
}

/// The power side of arming (decisions-log item 338 (1)): a stood-down gun
/// draws its idle draw while its beacon is dark, and its whole draw once the
/// beacon is lit and it holds a stranger. Weighed at its idle draw alone, a
/// core whose surplus covers its load exactly would cost nothing dark, relight
/// at once, be shed as its Sentry armed, and so on for as long as the stranger
/// kept moving. It is weighed with its guns armed, so it goes dark once and
/// waits; with the armed draw spare as well it never goes dark.
///
/// The revive margin is weighed the same way (item 340): a Sentry whose armed
/// draw is more than the margin, at a core whose surplus leaves the margin
/// spare with it stood down, would clear the margin dark and be shed armed.
#[test]
fn a_beacon_whose_gun_arms_does_not_flicker() {
    let arming = [fire(
        Reading::StrangerInHolding,
        Check::None,
        Chooser::Nearest,
    )];
    let algs = [Licence::Arming];
    // The core's homed load with its Sentry stood down, read from the grid.
    let (mut world, home, _) = sentry(&arming, &algs);
    world.set_dormant(home, true);
    let load = dark_load(&world, SEAT).expect("the grid's read").draw.raw();
    let armed = {
        let row = rules()
            .message()
            .structures
            .and_then(|block| block.sentry)
            .expect("the Sentry's row");
        i32::try_from(row.draw_kw).expect("a draw")
            - i32::try_from(row.idle_draw_kw.expect("an idle draw")).expect("a draw")
    };
    assert!(armed > 0, "a Sentry draws more armed than stood down");
    let margin = revive_margin();

    for (heavier, spare, sheds) in [
        (0, 0, 1),
        (0, armed, 0),
        (margin, margin, 1),
        (margin, armed + margin, 0),
    ] {
        let mut message = rules().message().clone();
        message
            .structures
            .as_mut()
            .and_then(|block| block.sentry.as_mut())
            .expect("the Sentry's row")
            .draw_kw += u32::try_from(heavier).expect("a draw");
        message
            .power
            .as_mut()
            .expect("the power block")
            .core_surplus_kw = u32::try_from(load + spare).expect("a surplus");
        let table = RulesTable::from_message(&message).expect("the edited table loads");
        let (mut world, home, here) = sentry_in(world_of(table), &arming, &algs);
        let theirs = enemy_beacon(&mut world, here);
        let spots = [ground(&world, here, -1, 9), ground(&world, here, 1, 9)];
        let raider = world
            .field_unit(ENEMY, theirs, UnitKind::Raider, spots[0])
            .expect("a raider");
        let (feed, end) = push(world, 300, &mut |world, tick| {
            if tick % 20 == 0 && world.units().row_of(raider).is_ok() {
                let side = usize::from(tick % 40 < 20);
                world.send_unit_directly(raider.raw(), spots[side]);
            }
        });
        let told = |kind: EventKind| {
            of_kind(&feed, kind)
                .iter()
                .filter(|event| event.seat == Some(SEAT))
                .count()
        };
        assert!(
            !of_kind(&feed, EventKind::FiredOnCard).is_empty(),
            "{spare} kW spare: the Sentry armed"
        );
        assert_eq!(
            (
                told(EventKind::BeaconBrownedOut),
                told(EventKind::BeaconRevived)
            ),
            (sheds, 0),
            "{spare} kW spare: the core goes dark {sheds} time(s) and does not flicker"
        );
        let row = end.beacons().row_of(home).expect("the core").index();
        assert_eq!(end.beacons().dormant()[row], sheds > 0);
    }
}

fn revive_margin() -> i32 {
    let power = rules().message().power.expect("the power block");
    i32::try_from(power.revive_margin_kw).expect("a margin")
}

/// Seat 0's core, a HIGH beacon east of it whose Sentry arms itself on a
/// stranger in the holding, and a LOW beacon west of it with one Survey Post,
/// under a core surplus that covers every stood-down load and `spare` kW more.
/// The world, the two beacons and the Sentry's place.
///
/// The Sentry draws `heavier` kW more than the rules say once armed.
fn raised_and_lower(heavier: i32, spare: i32) -> (World, BeaconId, BeaconId, [Fx; 3]) {
    let arming = [fire(
        Reading::StrangerInHolding,
        Check::None,
        Chooser::Nearest,
    )];
    let build = |table: RulesTable| {
        let mut world = world_of(table);
        let home = core(&world, SEAT);
        hold(&mut world, home);
        let centre = beacon_at(&world, home);
        let [east, west] = [16, -16].map(|dx| ground(&world, centre, dx, 0));
        let mut place = |at, priority| {
            let id = world
                .place_beacon_directly(SEAT, at, MandateKind::Build, priority)
                .expect("a beacon");
            hold(&mut world, id);
            id
        };
        let raised = place(east, PRIORITY_HIGH);
        let lower = place(west, PRIORITY_LOW);
        let here = ground(&world, east, 6, 0);
        let house = ground(&world, east, -5, 0);
        let post = ground(&world, west, -4, 0);
        world
            .raise_house(SEAT, raised, house, Line::Judgement)
            .expect("a House");
        for (beacon, kind, at) in [
            (raised, StructureKind::Sentry, here),
            (lower, StructureKind::SurveyPost, post),
        ] {
            world
                .raise_structure(SEAT, beacon, kind, at)
                .expect("a structure");
        }
        world
            .install_rote(raised, Machine::Structure(StructureKind::Sentry), &arming)
            .expect("the rote installs");
        assert!(world.press_directly(raised, Press::Vouch));
        assert!(world.award_licence_directly(SEAT, Licence::Arming, 0));
        (world, raised, lower, here)
    };
    let (mut world, raised, lower, _) = build(rules());
    for beacon in [core(&world, SEAT), raised, lower] {
        world.set_dormant(beacon, true);
    }
    let load = dark_load(&world, SEAT).expect("the grid's read").draw.raw();
    let mut message = rules().message().clone();
    message
        .power
        .as_mut()
        .expect("the power block")
        .core_surplus_kw = u32::try_from(load + spare).expect("a surplus");
    message
        .structures
        .as_mut()
        .and_then(|block| block.sentry.as_mut())
        .expect("the Sentry's row")
        .draw_kw += u32::try_from(heavier).expect("a draw");
    build(RulesTable::from_message(&message).expect("the edited table loads"))
}

/// The swap's bar reads a dark beacon's guns armed (decisions-log item 340).
/// One kilowatt short of every load, the raised beacon is shed as its Sentry
/// arms and the lower one relights. Weighed stood down, the raised one's load
/// fits once the lower is shed, so the two would trade places for as long as
/// the stranger kept moving. A kilowatt more carries the Sentry armed, and the
/// raised beacon never goes dark.
#[test]
fn a_raised_beacon_whose_gun_arms_does_not_trade_places() {
    for (spare, sheds) in [(-1, 1), (0, 0)] {
        let (mut world, raised, lower, here) = raised_and_lower(0, spare);
        let theirs = enemy_beacon(&mut world, here);
        let spots = [ground(&world, here, -1, 9), ground(&world, here, 1, 9)];
        let raider = world
            .field_unit(ENEMY, theirs, UnitKind::Raider, spots[0])
            .expect("a raider");
        let (feed, end) = push(world, 300, &mut |world, tick| {
            if tick % 20 == 0 && world.units().row_of(raider).is_ok() {
                let side = usize::from(tick % 40 < 20);
                world.send_unit_directly(raider.raw(), spots[side]);
            }
        });
        assert!(
            !of_kind(&feed, EventKind::FiredOnCard).is_empty(),
            "{spare} kW: the Sentry armed"
        );
        assert_eq!(
            (
                told_of(&feed, EventKind::BeaconBrownedOut, raised),
                told_of(&feed, EventKind::BeaconRevived, raised)
            ),
            (sheds, 0),
            "{spare} kW: the raised beacon goes dark {sheds} time(s) and stays"
        );
        assert_eq!(is_dark(&end, raised), sheds > 0);
        assert_eq!(is_dark(&end, lower), sheds == 0, "the other is lit instead");
    }
}

/// A dark beacon whose load fits only while its guns stand down is one the
/// swap sheds for: the raised beacon relights, with its Sentry's armed draw
/// covered, and the lower one goes dark in its place.
#[test]
fn a_raise_sheds_a_lower_beacon_for_the_guns_it_would_arm() {
    let (mut world, raised, lower, _) = raised_and_lower(0, 0);
    world.set_dormant(raised, true);
    let (feed, end) = push(world, 20, &mut |_, _| {});
    assert!(!is_dark(&end, raised), "the raised beacon relights");
    assert!(is_dark(&end, lower), "and the lower one is shed for it");
    assert_eq!(told_of(&feed, EventKind::BeaconRevived, raised), 1);
    assert_eq!(told_of(&feed, EventKind::BeaconBrownedOut, lower), 1);
    assert_eq!(told_of(&feed, EventKind::BeaconRevived, lower), 0);
}

/// A swap that frees more than the raised beacon needed relights the lower one
/// in the same settle: with the margin spare beside both of them stood down,
/// nothing is told of the lower beacon, which is never dark for a tick.
#[test]
fn a_raise_never_darkens_a_lower_beacon_for_one_tick() {
    let margin = revive_margin();
    let (mut world, raised, lower, _) = raised_and_lower(margin, margin);
    world.set_dormant(raised, true);
    let (feed, end) = push(world, 20, &mut |_, _| {});
    assert!(!is_dark(&end, raised), "the raised beacon relights");
    assert!(!is_dark(&end, lower), "and the lower one is lit as well");
    assert_eq!(told_of(&feed, EventKind::BeaconRevived, raised), 1);
    assert_eq!(told_of(&feed, EventKind::BeaconBrownedOut, lower), 0);
    assert_eq!(told_of(&feed, EventKind::BeaconRevived, lower), 0);
}

fn told_of(feed: &[Event], kind: EventKind, beacon: BeaconId) -> usize {
    of_kind(feed, kind)
        .iter()
        .filter(|event| event.subject == AssetId::of_beacon(beacon).ok())
        .count()
}

fn is_dark(world: &World, beacon: BeaconId) -> bool {
    let row = world.beacons().row_of(beacon).expect("a beacon");
    world.beacons().dormant()[row.index()]
}

// --- Clear blast and own fire. ---------------------------------------------

/// Seat 0's mortar running `cards` at a vouched field Stake with a
/// judgement House, and seat 1's raider moving in its reach; with
/// `escort`, a scout of seat 0's put at the raider's side each tick.
fn mortar(cards: &[Card], algs: &[Licence], escort: bool) -> (Vec<Event>, World) {
    let mut world = world();
    let core = core(&world, SEAT);
    let here = ground(&world, beacon_at(&world, core), 12, 0);
    let spot = ground(&world, here, -6, -6);
    let home = held_beacon(&mut world, SEAT, spot);
    world
        .raise_structure(SEAT, home, StructureKind::Mortar, here)
        .expect("a mortar");
    world
        .install_rote(home, Machine::Structure(StructureKind::Mortar), cards)
        .expect("the rote installs");
    assert!(world.press_directly(home, Press::Vouch));
    let at = ground(&world, spot, 0, -4);
    world
        .raise_house(SEAT, home, at, Line::Judgement)
        .expect("a House");
    for licence in algs {
        assert!(world.award_licence_directly(SEAT, *licence, 0));
    }
    let theirs = enemy_beacon(&mut world, here);
    // Inside the mortar's own sight of 12 (M7's `sense1a`: it fires on its
    // own eyes but for a mark).
    let start = ground(&world, here, -4, 8);
    let raider = world
        .field_unit(ENEMY, theirs, UnitKind::Raider, start)
        .expect("a raider");
    // Kept moving there, a step and back every few ticks, since its own
    // walk home leaves that sight before a challenge has run.
    let steps = [start, ground(&world, here, -3, 8)];
    let scout = escort.then(|| {
        world
            .field_unit(SEAT, home, UnitKind::Scout, start)
            .expect("a scout")
    });
    push(world, 200, &mut |world, tick| {
        if tick % 4 == 0 {
            let _ = world.place_unit_directly(raider, steps[usize::from(tick % 8 == 0)]);
        }
        if let Some(scout) = scout
            && let Ok(row) = world.units().row_of(raider)
        {
            let at = world.units().positions()[row.index()];
            let _ = world.place_unit_directly(scout, at);
        }
    })
}

#[test]
fn a_raw_shell_on_its_own_is_logged_as_own_fire_at_a_stake_with_a_bench() {
    let raw = Card {
        when: Reading::UnansweredInReach,
        act: Act::Fire(Shot::RAW),
    };
    let (feed, _) = mortar(&[raw], &[], true);
    let hit = of_kind(&feed, EventKind::BlastHitOwn);
    assert!(!hit.is_empty(), "the escort is caught in the blast");
    let logged = of_kind(&feed, EventKind::OwnFire);
    assert_eq!(logged.len(), hit.len(), "each blast on its own is logged");
    for event in &logged {
        assert_eq!(event.seat, Some(SEAT));
        let own = OwnFire::of(event.value).expect("a value the build reads");
        assert_eq!(own.reading, None, "a blast does not carry its card");
        assert!(own.own >= 1);
        assert_eq!(own.machine, Machine::Structure(StructureKind::Mortar));
    }
}

#[test]
fn clear_blast_holds_a_shell_its_own_would_stand_in() {
    let card = fire(
        Reading::UnansweredInReach,
        Check::ClearBlast,
        Chooser::Nearest,
    );
    let (feed, _) = mortar(&[card], &[Licence::ClearBlast], true);
    assert!(of_kind(&feed, EventKind::FiredOnCard).is_empty());
    assert!(of_kind(&feed, EventKind::BlastHitOwn).is_empty());
    assert!(of_kind(&feed, EventKind::OwnFire).is_empty());

    let (feed, _) = mortar(&[card], &[Licence::ClearBlast], false);
    assert!(
        !of_kind(&feed, EventKind::FiredOnCard).is_empty(),
        "with none of its own near, the shell flies"
    );
}

// --- Clear line. --------------------------------------------------------------

#[test]
fn clear_line_holds_a_shot_with_its_own_on_the_line() {
    let run = |card: Card, algs: &[Licence]| {
        let (mut world, home, here) = sentry(&[card], algs);
        let raider = walker(&mut world, here, (-4, 12), (4, 12));
        let scout = world
            .field_unit(SEAT, home, UnitKind::Scout, here)
            .expect("a scout");
        push(world, 160, &mut |world, _| {
            // Halfway along the line from the Sentry to the raider.
            if let Ok(row) = world.units().row_of(raider) {
                let at = world.units().positions()[row.index()];
                let mid = [0, 1]
                    .map(|axis| i32::midpoint(here[axis].floor_voxels(), at[axis].floor_voxels()));
                let point = world.standing_point([mid[0], mid[1], 0]);
                let _ = world.place_unit_directly(scout, point);
            }
        })
        .0
    };
    let raw = Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(Shot::RAW),
    };
    assert!(!of_kind(&run(raw, &[]), EventKind::FiredOnCard).is_empty());
    let clear = fire(Reading::UnansweredInArc, Check::ClearLine, Chooser::Nearest);
    assert!(
        of_kind(&run(clear, &[Licence::ClearLine]), EventKind::FiredOnCard).is_empty(),
        "a friend on the line holds the shot"
    );
}

// --- The choosers. ---------------------------------------------------------

/// Two raiders of seat 1's pacing a voxel to and fro at `a` and `b` (relative
/// to the Sentry), so the Sentry's challenge of each stays unanswered motion,
/// with a
/// scout of seat 0's beside `scout_by` when given; which raider the Sentry
/// hits first.
fn first_hit(choose: Chooser, a: (i32, i32), b: (i32, i32), scout_by: Option<(i32, i32)>) -> char {
    first_hit_marked(choose, a, b, scout_by, None, false)
}

/// [`first_hit`], with a second Sentry of seat 0's at `marker` (relative to
/// the first), at a joined Stake of its own, that marks what moves in its
/// arc.
fn first_hit_marked(
    choose: Chooser,
    a: (i32, i32),
    b: (i32, i32),
    scout_by: Option<(i32, i32)>,
    marker: Option<(i32, i32)>,
    cabled_to_the_core: bool,
) -> char {
    first_hit_in_doubt(choose, (a, b), scout_by, marker, cabled_to_the_core, false)
}

/// [`first_hit_marked`], the marking Sentry's Stake in doubt when `doubt`.
fn first_hit_in_doubt(
    choose: Chooser,
    (a, b): ((i32, i32), (i32, i32)),
    scout_by: Option<(i32, i32)>,
    marker: Option<(i32, i32)>,
    cabled_to_the_core: bool,
    doubt: bool,
) -> char {
    let card = fire(Reading::UnansweredInArc, Check::None, choose);
    let (mut world, home, here) = sentry(&[card], &[Licence::TargetChoice]);
    if let Some((dx, dy)) = marker {
        let at = ground(&world, here, dx, dy);
        // A mark card needs a joined Stake: the marker's, cabled to a
        // second one, each vouched and commissioned.
        let spot = ground(&world, at, 0, -3);
        let stake = held_beacon(&mut world, SEAT, spot);
        let other = ground(&world, at, -6, -3);
        let joined = held_beacon(&mut world, SEAT, other);
        for beacon in [stake, joined] {
            assert!(world.press_directly(beacon, Press::Vouch));
            assert!(world.press_directly(beacon, Press::Commission));
        }
        assert!(world.lay_cable_directly(SEAT, stake, joined));
        if cabled_to_the_core {
            assert!(world.lay_cable_directly(SEAT, home, stake));
        } else {
            // The gun's Stake commissioned on a network of its own: its
            // commission is in force, and the marker's network is another.
            let apart = ground(&world, here, 6, -6);
            let partner = held_beacon(&mut world, SEAT, apart);
            assert!(world.press_directly(partner, Press::Vouch));
            assert!(world.press_directly(partner, Press::Commission));
            assert!(world.lay_cable_directly(SEAT, home, partner));
        }
        world
            .raise_structure(SEAT, stake, StructureKind::Sentry, at)
            .expect("the marking Sentry");
        let mark = Card {
            when: Reading::MotionInArc,
            act: Act::Mark,
        };
        world
            .install_rote(stake, Machine::Structure(StructureKind::Sentry), &[mark])
            .expect("the marking rote installs");
        if doubt {
            assert!(world.doubt_directly(stake));
        }
    }
    let theirs = enemy_beacon(&mut world, here);
    let spots = [a, b].map(|(dx, dy)| {
        [
            ground(&world, here, dx, dy),
            ground(&world, here, dx, dy + 1),
        ]
    });
    let raiders = spots.map(|spot| {
        world
            .field_unit(ENEMY, theirs, UnitKind::Raider, spot[0])
            .expect("a raider")
    });
    let scout = scout_by.map(|(dx, dy)| {
        let at = ground(&world, here, dx, dy);
        let scout = world
            .field_unit(SEAT, home, UnitKind::Scout, at)
            .expect("a scout");
        (scout, at)
    });
    let full = [hp(&world, raiders[0]), hp(&world, raiders[1])];
    let mut first = None;
    push(world, 200, &mut |world, tick| {
        if first.is_none() {
            for (which, raider) in raiders.iter().enumerate() {
                if hp(world, *raider) != full[which] {
                    first = Some(if which == 0 { 'a' } else { 'b' });
                }
            }
        }
        let side = usize::from(tick % 60 < 30);
        if tick % 30 == 0 {
            for (raider, spot) in raiders.iter().zip(&spots) {
                world.send_unit_directly(raider.raw(), spot[side]);
            }
        }
        if let Some((scout, at)) = scout {
            let _ = world.place_unit_directly(scout, at);
        }
    });
    first.expect("the Sentry hits a raider")
}

#[test]
fn nearest_my_stake_takes_the_contact_nearest_the_home_beacon() {
    // `a` is further from the gun and nearer the core, west of the Sentry.
    let a = (-4, 11);
    let b = (3, 10);
    assert_eq!(first_hit(Chooser::Nearest, a, b, None), 'b');
    assert_eq!(first_hit(Chooser::NearestMyStake, a, b, None), 'a');
}

#[test]
fn furthest_from_own_takes_the_contact_its_own_stand_furthest_from() {
    let a = (-3, 10);
    let b = (3, 10);
    assert_eq!(
        first_hit(Chooser::FurthestFromOwn, a, b, Some((-3, 8))),
        'b'
    );
    assert_eq!(first_hit(Chooser::FurthestFromOwn, a, b, Some((3, 8))), 'a');
}

#[test]
fn marked_first_takes_the_contact_its_seat_has_marked() {
    // `b` is the nearer; only `a` is in the marking Sentry's arc and reach.
    let a = (-5, 12);
    let b = (3, 10);
    assert_eq!(
        first_hit_marked(Chooser::Nearest, a, b, None, Some((-14, 0)), true),
        'b'
    );
    assert_eq!(
        first_hit_marked(Chooser::MarkedFirst, a, b, None, Some((-14, 0)), true),
        'a'
    );
}

#[test]
fn marked_first_passes_over_a_contact_only_a_stake_in_doubt_marked() {
    // The same scene, the marker's Stake in doubt: its mark puts nothing
    // first, and the gun takes the nearer contact (decisions-log item 342).
    let spots = ((-5, 12), (3, 10));
    let marker = Some((-14, 0));
    for (doubt, first) in [(false, 'a'), (true, 'b')] {
        assert_eq!(
            first_hit_in_doubt(Chooser::MarkedFirst, spots, None, marker, true, doubt),
            first,
            "in doubt: {doubt}"
        );
    }
}

#[test]
fn marked_first_reads_only_the_marks_that_reach_its_stake() {
    // The same scene, with the marker's network not cabled to the gun's
    // Stake: its marks never reach the gun, which takes the nearer contact
    // (`holdfast.md`, section 8; the review of PR 371).
    let a = (-5, 12);
    let b = (3, 10);
    assert_eq!(
        first_hit_marked(Chooser::MarkedFirst, a, b, None, Some((-14, 0)), false),
        'b'
    );
}
