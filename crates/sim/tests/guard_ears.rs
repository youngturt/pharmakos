// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A guard goes to look where guns were heard (M8's `ears4`;
//! `docs/design/sensing.md`, section 3.6): one guard, once for each noise, no farther
//! than its Stake's `pursue` lets it, and home again.
//!
//! What was heard is written into a save ([`heard`]), as `tests/survey_ears.rs` does.
//! `tests/kept.rs` holds the guard that is out when its Stake's setting changes.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::air::{Patch, Square};
use pharmakos_sim::attack::{Aim, AttackSettings, Phase};
use pharmakos_sim::ears::HeardRow;
use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    BeaconId, Common, DefendSettings, NO_QUARRY, PRIORITY_NORMAL, Pursue, SeatId, StructureKind,
    UnitId, UnitKind,
};
use pharmakos_sim::world::{World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0001;
const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);
/// The number of the noise most tests here write.
const NOISE: u32 = 7;
/// Longer than every seat's turn to ask takes to come round, for each Stake it has.
const SENT: u32 = 60;
/// Longer than any guard here takes there and home.
const A_TRIP: u32 = 2_000;

fn world() -> World {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: RulesTable::load(&path).unwrap_or_else(|error| panic!("the rules: {error}")),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![600_000],
            round_limit: 1,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn play(runner: &mut Runner, ticks: u32) {
    for _ in 0..ticks {
        runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"))
            .expect("still in the Push");
        runner.clear_events();
    }
}

fn column(at: [Fx; 3]) -> [i32; 2] {
    [at[0].floor_voxels(), at[1].floor_voxels()]
}

fn core_at(world: &World, of: SeatId) -> [i32; 2] {
    let row = world.beacons().row_of_ordinal(of, 0).expect("a core");
    column(world.beacons().positions()[row])
}

/// The middle of the two cores, out of reach of either's gun.
fn field(world: &World) -> [i32; 2] {
    let ([ax, ay], [bx, by]) = (core_at(world, OURS), core_at(world, THEIRS));
    [i32::midpoint(ax, bx), i32::midpoint(ay, by)]
}

fn on(world: &World, [x, y]: [i32; 2]) -> [Fx; 3] {
    world.standing_point([x, y, 0])
}

fn row_of(world: &World, unit: UnitId) -> usize {
    world.units().row_of(unit).expect("alive").index()
}

fn place(world: &World, unit: UnitId) -> [Fx; 3] {
    world.units().positions()[row_of(world, unit)]
}

fn middle(world: &World, square: Square) -> [i32; 2] {
    let (x, y) = world.rules().squares().middle(square);
    [x, y]
}

fn put(runner: &mut Runner, unit: UnitId, at: [i32; 2]) {
    let at = on(runner.world(), at);
    assert!(runner.world_mut().place_unit_directly(unit, at), "put");
}

/// Guards that go to look, as far as `pursue` lets them and with the whole sphere held.
fn looking(pursue: Pursue) -> DefendSettings {
    DefendSettings {
        engagement_pct: 100,
        pursue,
        pickets: 0,
        escort: false,
        looks: true,
    }
}

/// A Defend Stake in the field with `settings` and `guards` raiders at it.
fn post_with(settings: DefendSettings, guards: usize) -> (Runner, BeaconId, Vec<UnitId>) {
    let mut world = world();
    let at = on(&world, field(&world));
    let post = world
        .place_beacon_directly(OURS, at, MandateKind::Defend, PRIORITY_NORMAL)
        .expect("a Stake");
    assert!(world.set_defend(post, settings, &[]));
    let guards = (0..guards)
        .map(|_| {
            world
                .field_unit(OURS, post, UnitKind::Raider, at)
                .expect("a guard")
        })
        .collect();
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    play(&mut runner, 30);
    (runner, post, guards)
}

/// The squares whose middle is a place to stand, more than `least` and at most `most`
/// voxels from the field's middle, nearest first.
fn squares_off(world: &World, least: i16, most: i16) -> Vec<Square> {
    let from = on(world, field(world));
    let within = |at, voxels| Sq::between(from, at) <= Sq::of_radius(Fx::from_voxels(voxels));
    let mut squares: Vec<Square> = Square::all()
        .filter(|square| {
            let [x, y] = middle(world, *square);
            let node = world.surface().node_of(x, y);
            let at = on(world, [x, y]);
            node.is_some_and(|node| world.surface().walkable(node))
                && within(at, most)
                && !within(at, least)
        })
        .collect();
    squares.sort_by_key(|square| Sq::between(from, on(world, middle(world, *square))));
    squares
}

/// The match gone on, the group of `post` having heard each noise of `noises`, a number
/// and a patch, a tick after the one before it, and nothing else.
fn heard(runner: &Runner, post: BeaconId, noises: &[(u32, Patch)]) -> Runner {
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let tick = save.tick;
    let mut rows: Vec<HeardRow> = (1..)
        .zip(noises)
        .map(|(at, (noise, patch))| {
            let source = patch.squares().next().expect("a square").raw();
            let (last, words) = (tick - 25 + at, patch.words());
            (
                *noise, source, 1, 1, words, 1, last, last, last, false, [0; 4], false,
            )
        })
        .collect();
    rows.sort_unstable_by_key(|row| row.0);
    save.ears.next = 100;
    let row = runner.world().beacons().row_of(post).expect("a Stake");
    let row = u32::try_from(row.index()).expect("a row");
    save.ears.groups.retain(|(at, _, _)| *at != row);
    save.ears.groups.push((row, post.raw(), rows));
    save.ears.groups.sort_unstable_by_key(|(at, _, _)| *at);
    resumed(&save)
}

fn resumed(save: &Snapshot) -> Runner {
    let mut runner = Runner::new(world()).unwrap_or_else(|error| panic!("{error}"));
    runner
        .restore(save)
        .unwrap_or_else(|error| panic!("the save restores: {error}"));
    runner.clear_events();
    runner
}

fn save(runner: &Runner) -> Snapshot {
    Snapshot::capture(runner.world()).expect("between ticks")
}

/// Where each of `guards` is out to look.
fn out(runner: &Runner, guards: &[UnitId]) -> Vec<Option<Square>> {
    let leg = |guard: &UnitId| runner.world().guard_leg(*guard);
    guards
        .iter()
        .map(|guard| leg(guard).map(|leg| leg.square))
        .collect()
}

/// Play until a guard is out to look, for as long as it may take: whether one is.
fn sends(runner: &mut Runner, guards: &[UnitId]) -> bool {
    (0..SENT).any(|_| {
        play(runner, 1);
        out(runner, guards).iter().any(Option::is_some)
    })
}

fn is_home(runner: &Runner, unit: UnitId) -> bool {
    let world = runner.world();
    let home = on(world, field(world));
    Sq::between(place(world, unit), home) <= Sq::of_radius(Fx::from_voxels(4))
}

/// A Stake with two guards that go as far as any, told of guns in one square past its
/// sphere, and one of them on its way there.
fn one_on_its_way() -> (Runner, BeaconId, Vec<UnitId>, Square) {
    one_on_its_way_by(looking(Pursue::WhileInReach))
}

/// [`one_on_its_way`], from a Stake with `settings`.
fn one_on_its_way_by(settings: DefendSettings) -> (Runner, BeaconId, Vec<UnitId>, Square) {
    let (runner, post, guards) = post_with(settings, 2);
    let there = squares_off(runner.world(), 32, 44)[0];
    let mut runner = heard(&runner, post, &[(NOISE, Patch::only(there))]);
    assert!(sends(&mut runner, &guards), "one goes");
    (runner, post, guards, there)
}

/// [`one_on_its_way_by`], to about as far as one goes and out of touch by now.
fn one_out_of_touch(settings: DefendSettings) -> (Runner, BeaconId, Vec<UnitId>, Square) {
    let (runner, post, guards) = post_with(settings, 2);
    for there in squares_off(runner.world(), 38, 48).into_iter().rev() {
        let mut runner = heard(&runner, post, &[(NOISE, Patch::only(there))]);
        if sends(&mut runner, &guards) {
            out_of_touch(&mut runner, guards[0]);
            return (runner, post, guards, there);
        }
    }
    panic!("nobody goes");
}

#[test]
fn a_guard_goes_once_and_comes_home() {
    let (mut runner, post, guards, there) = one_on_its_way();
    // The one of the lowest id, and no other.
    assert_eq!(out(&runner, &guards), [Some(there), None]);
    assert!(runner.world().is_done_with(post, NOISE));
    let to = on(runner.world(), middle(runner.world(), there));
    let mut nearest = Sq::of_radius(Fx::from_voxels(100));
    for _ in 0..A_TRIP {
        play(&mut runner, 1);
        nearest = nearest.min(Sq::between(place(runner.world(), guards[0]), to));
        assert_eq!(out(&runner, &guards)[1], None, "the other stays");
        if out(&runner, &guards)[0].is_none() {
            break;
        }
    }
    // It saw the place, by its own eyes.
    let eyes = runner
        .world()
        .rules()
        .unit(UnitKind::Raider)
        .vision_radius_voxels;
    assert!(
        nearest <= Sq::of_radius(Fx::from_voxels(eyes)),
        "{nearest:?}"
    );
    let mut home = false;
    for _ in 0..A_TRIP {
        play(&mut runner, 1);
        assert_eq!(out(&runner, &guards), [None, None], "once");
        home = home || is_home(&runner, guards[0]);
    }
    assert!(home, "it comes home");
    // The same guns heard again are no new noise, whichever guard is asked.
    let mut again = heard(&runner, post, &[(NOISE, Patch::only(there))]);
    assert!(!sends(&mut again, &guards));
    // Another noise is.
    let mut other = heard(&runner, post, &[(NOISE + 1, Patch::only(there))]);
    assert!(sends(&mut other, &guards));
}

/// One that has looked is out until it is back in touch: its Stake sends no other before.
#[test]
fn no_other_goes_until_the_first_is_back() {
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 3);
    let squares = squares_off(runner.world(), 38, 48);
    let noises = [
        (NOISE, Patch::only(squares[0])),
        (NOISE + 1, Patch::only(squares[1])),
    ];
    let mut runner = heard(&runner, post, &noises);
    assert!(sends(&mut runner, &guards), "one goes");
    let mut was_away = false;
    for _ in 0..2 * A_TRIP {
        play(&mut runner, 1);
        let world = runner.world();
        let is_away = world.unit_stands_at(guards[0]).is_none();
        if was_away && !is_away {
            break;
        }
        let others = &out(&runner, &guards)[1..];
        assert_eq!(others, [None, None], "with the first away: {is_away}");
        was_away |= is_away;
    }
    assert!(was_away, "it was out of touch");
    // Then the other noise has its turn.
    let next = out(&runner, &guards).iter().any(Option::is_some);
    assert!(next || sends(&mut runner, &guards), "the next goes");
}

#[test]
fn off_by_default() {
    assert!(!DefendSettings::default().looks);
    let settings = DefendSettings {
        looks: false,
        ..looking(Pursue::WhileInReach)
    };
    let (runner, post, guards) = post_with(settings, 2);
    let there = squares_off(runner.world(), 32, 44)[0];
    let mut runner = heard(&runner, post, &[(NOISE, Patch::only(there))]);
    assert!(!sends(&mut runner, &guards));
    assert!(!runner.world().is_done_with(post, NOISE));
}

#[test]
fn the_last_guard_stays() {
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 1);
    let there = Patch::only(squares_off(runner.world(), 32, 44)[0]);
    let mut alone = heard(&runner, post, &[(NOISE, there)]);
    assert!(!sends(&mut alone, &guards), "it is the only one");
    // One that is hurt is not one that stays, nor one that goes.
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let told = heard(&runner, post, &[(NOISE, there)]);
    for hurt in &guards {
        let mut save = save(&told);
        save.unit_hp[row_of(told.world(), *hurt)] -= 1;
        assert!(!sends(&mut resumed(&save), &guards), "one is hurt");
    }
    // With a third the unhurt one of the lower id goes.
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 3);
    let told = heard(&runner, post, &[(NOISE, there)]);
    let mut save = save(&told);
    save.unit_hp[row_of(told.world(), guards[0])] -= 1;
    let mut runner = resumed(&save);
    assert!(sends(&mut runner, &guards));
    let sent: Vec<bool> = out(&runner, &guards).iter().map(Option::is_some).collect();
    assert_eq!(sent, [false, true, false]);
}

#[test]
fn one_hurt_on_its_way_turns_back() {
    let (runner, _, guards, _) = one_on_its_way();
    let mut save = save(&runner);
    save.unit_hp[row_of(runner.world(), guards[0])] -= 1;
    let mut runner = resumed(&save);
    play(&mut runner, 1);
    assert_eq!(out(&runner, &guards), [None, None]);
}

#[test]
fn a_quarry_calls_it_back() {
    let (mut runner, post, guards, _) = one_on_its_way();
    let row = runner.world().beacons().row_of_ordinal(THEIRS, 0);
    let core = BeaconId::new(runner.world().beacons().ids()[row.expect("a core")]);
    let [x, y] = field(runner.world());
    let at = on(runner.world(), [x + 6, y]);
    let threat = runner
        .world_mut()
        .field_unit(THEIRS, core, UnitKind::Raider, at)
        .expect("a threat");
    play(&mut runner, 1);
    assert_eq!(out(&runner, &guards), [None, None], "at once");
    let to = runner.world().units().destinations()[row_of(runner.world(), guards[0])];
    let by_it = Sq::between(to, place(runner.world(), threat));
    let world = runner.world();
    let stands = Sq::between(place(world, guards[0]), place(world, threat));
    let range = world.rules().unit(UnitKind::Raider).weapon.expect("a gun");
    assert!(
        by_it <= Sq::of_radius(Fx::from_voxels(2)) || stands <= Sq::of_radius(range.range()),
        "it goes after the quarry"
    );
    // While it has one, no other noise is asked after, so none is done with unseen.
    let there = Patch::only(squares_off(runner.world(), 32, 44)[0]);
    let mut told = heard(&runner, post, &[(NOISE + 1, there)]);
    assert!(!sends(&mut told, &guards));
    let units = told.world().units();
    let row = row_of(told.world(), threat);
    assert!(units.hit_points()[row].is_alive(), "it is still there");
    assert!(!told.world().is_done_with(post, NOISE + 1));
}

fn a_commander(world: &World) -> UnitId {
    let units = world.units();
    let at = (0..units.ids().len())
        .find(|row| {
            units.kinds()[*row] == UnitKind::Commander.id() && units.seats()[*row] == OURS.raw()
        })
        .expect("a commander");
    UnitId::new(units.ids()[at])
}

/// Our commander, put beside the field's middle or as far off as its core.
fn commander_to(runner: &mut Runner, is_there: bool) {
    let world = runner.world();
    let commander = a_commander(world);
    let ([x, y], core) = (field(world), core_at(world, OURS));
    let to = if is_there { [x + 8, y] } else { core };
    put(runner, commander, to);
}

/// The guard on its way, played until it is out of touch and still far from `there`.
fn out_of_touch(runner: &mut Runner, guard: UnitId) {
    for _ in 0..A_TRIP {
        play(runner, 1);
        assert!(runner.world().guard_leg(guard).is_some(), "on its way");
        if runner.world().unit_stands_at(guard).is_none() {
            return;
        }
    }
    panic!("it never leaves");
}

/// Its Stake's quarry is no news to a guard out of touch: it goes on, and home after,
/// and only there does it hear of it.
#[test]
fn a_quarry_calls_back_nobody_that_has_not_heard() {
    let (mut runner, post, guards, there) = one_out_of_touch(looking(Pursue::WhileInReach));
    let row = runner.world().beacons().row_of_ordinal(THEIRS, 0);
    let core = BeaconId::new(runner.world().beacons().ids()[row.expect("a core")]);
    let ([x, y], [tx, ty]) = (field(runner.world()), middle(runner.world(), there));
    // On the far side of the Stake from where the guard goes.
    let behind = |at: i32, to: i32| at - ((to - at) * 2).div_euclid(5);
    let off = [behind(x, tx), behind(y, ty)];
    let at = on(runner.world(), off);
    let threat = runner
        .world_mut()
        .field_unit(THEIRS, core, UnitKind::Raider, at)
        .expect("a threat");
    let hold = |runner: &mut Runner| {
        for unit in [threat, guards[1]] {
            let hp = runner.world().rules().unit(UnitKind::Raider).hp;
            assert!(runner.world_mut().set_unit_hp_directly(unit, hp));
        }
        put(runner, threat, off);
        play(runner, 1);
    };
    let (mut looked, mut away) = (false, 0);
    for _ in 0..A_TRIP {
        hold(&mut runner);
        let world = runner.world();
        if world.guard_is_out_for(guards[0]).is_none() {
            break;
        }
        away += 1;
        let quarry = world.defend().row_of(post).expect("a Stake").quarry;
        assert!(away < 6 || quarry != NO_QUARRY, "its Stake has one");
        let to = world.units().destinations()[row_of(world, guards[0])];
        let to_it = Sq::between(to, place(world, threat));
        assert!(to_it > Sq::of_radius(Fx::from_voxels(8)), "not after it");
        looked |= world.guard_leg(guards[0]).is_none();
    }
    assert!(looked && away > 20, "it looked, and came home: {away}");
    for _ in 0..6 {
        hold(&mut runner);
    }
    assert_eq!(runner.world().unit_stands_at(guards[0]), Some(post));
}

/// A commander to escort keeps every guard at home, calls one back that is in touch, and
/// is no news to one that is not.
#[test]
fn a_commander_to_escort_comes_first() {
    let escorts = DefendSettings {
        escort: true,
        ..looking(Pursue::WhileInReach)
    };
    let (mut runner, post, guards) = post_with(escorts, 2);
    let there = Patch::only(squares_off(runner.world(), 32, 44)[0]);
    commander_to(&mut runner, true);
    play(&mut runner, 6);
    let mut told = heard(&runner, post, &[(NOISE, there)]);
    assert!(!sends(&mut told, &guards), "it is there");
    assert!(!told.world().is_done_with(post, NOISE));
    commander_to(&mut told, false);
    assert!(sends(&mut told, &guards), "it is not");
    let mut near = resumed(&save(&told));
    commander_to(&mut near, true);
    play(&mut near, 6);
    assert_eq!(out(&near, &guards), [None, None], "called back");
    assert_eq!(near.world().guard_is_out_for(guards[0]), None);
    let (mut away, _, guards, _) = one_out_of_touch(escorts);
    commander_to(&mut away, true);
    play(&mut away, 12);
    assert!(out(&away, &guards)[0].is_some(), "it has not heard");
    // Nor does it come home for that, once it has looked: it comes to its own place.
    while out(&away, &guards)[0].is_some() {
        play(&mut away, 1);
    }
    let mut ticks = 0;
    loop {
        commander_to(&mut away, true);
        play(&mut away, 1);
        let world = away.world();
        if world.guard_is_out_for(guards[0]).is_none() {
            break;
        }
        ticks += 1;
        let commander = world.units().positions()[row_of(world, a_commander(world))];
        let to = world.units().destinations()[row_of(world, guards[0])];
        assert_ne!(column(to), column(commander), "after {ticks} ticks");
    }
    assert!(ticks > 5, "it is out of touch as it turns: {ticks}");
}

/// Who is out goes by the Stake that sent it. One that has another home since holds up
/// nobody there.
#[test]
fn one_sent_by_another_stake_holds_nobody_up() {
    let (runner, post, guards, there) = one_out_of_touch(looking(Pursue::WhileInReach));
    let mut world = runner.world().clone();
    let [x, y] = field(&world);
    let at = on(&world, [x, y + 6]);
    let other = world
        .place_beacon_directly(OURS, at, MandateKind::Defend, PRIORITY_NORMAL)
        .expect("a Stake");
    assert!(world.set_defend(other, looking(Pursue::WhileInReach), &[]));
    for _ in 0..2 {
        let guard = world.field_unit(OURS, other, UnitKind::Raider, at);
        guard.expect("a guard");
    }
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    play(&mut runner, 6);
    let mut save = save(&heard(&runner, other, &[(NOISE, Patch::only(there))]));
    let row = row_of(runner.world(), guards[0]);
    let done = |runner: &Runner| runner.world().is_done_with(other, NOISE);
    save.unit_home[row] = other.raw();
    let mut rehomed = resumed(&save);
    assert_eq!(rehomed.world().guard_is_out_for(guards[0]), Some(post));
    play(&mut rehomed, 30);
    assert!(done(&rehomed), "the other Stake asks");
    // One it sent itself does.
    save.ears.legs[0].3 = other.raw();
    let mut its_own = resumed(&save);
    play(&mut its_own, 30);
    assert!(!done(&its_own), "one of its own is out");
}

#[test]
fn it_goes_no_farther_than_pursue() {
    let within = DefendSettings {
        engagement_pct: 75,
        ..looking(Pursue::Never)
    };
    // Past what a guard at the Stake sees, which it need not go to.
    let reach = [
        (within, 13, 18),
        (looking(Pursue::SphereEdge), 18, 24),
        (looking(Pursue::WhileInReach), 24, 48),
    ];
    for (settings, least, limit) in reach {
        let (runner, post, guards) = post_with(settings, 2);
        let centre = on(runner.world(), field(runner.world()));
        let radius = Sq::of_radius(Fx::from_voxels(limit));
        let sent = |square: Square| {
            let mut told = heard(&runner, post, &[(NOISE, Patch::only(square))]);
            let goes = sends(&mut told, &guards);
            let mut ticks = 0;
            while out(&told, &guards)[0].is_some() && ticks < A_TRIP {
                let at = place(told.world(), guards[0]);
                assert!(
                    Sq::between(at, centre) <= radius,
                    "{settings:?}: on its way"
                );
                play(&mut told, 1);
                ticks += 1;
            }
            goes
        };
        let inside = squares_off(runner.world(), least, limit);
        assert!(
            inside.iter().take(6).any(|square| sent(*square)),
            "{settings:?}: inside"
        );
        let beyond = squares_off(runner.world(), limit, limit + 24);
        assert!(!beyond.is_empty());
        for square in beyond.iter().take(3) {
            assert!(!sent(*square), "{settings:?}: beyond");
        }
        // It is not asked after at all, so a Stake told to go farther may still look.
        let mut told = heard(&runner, post, &[(NOISE, Patch::only(beyond[0]))]);
        assert!(!sends(&mut told, &guards));
        assert!(!told.world().is_done_with(post, NOISE), "{settings:?}");
    }
}

/// One already out, whose place turns out to be farther than it may go, turns back.
#[test]
fn one_out_past_its_limit_turns_back() {
    let (runner, _, guards, _) = one_on_its_way();
    let mut save = save(&runner);
    let mut onward = resumed(&save);
    play(&mut onward, 6);
    assert!(out(&onward, &guards)[0].is_some(), "it goes on");
    let beyond = squares_off(runner.world(), 50, 72)[0];
    save.ears.legs[0].2 = u16::from(beyond.raw());
    let mut past = resumed(&save);
    play(&mut past, 6);
    assert_eq!(out(&past, &guards)[0], None);
}

#[test]
fn a_broad_patch_sends_no_guard() {
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let tight = runner.world().rules().sensing().ear_tight_squares.get();
    let tight = usize::try_from(tight).expect("a count");
    let squares = squares_off(runner.world(), 0, 48);
    let patch = |count: usize| {
        let of = squares.iter().rev().take(count);
        of.fold(Patch::EMPTY, |all, one| all.joined(Patch::only(*one)))
    };
    let mut broad = heard(&runner, post, &[(NOISE, patch(tight + 1))]);
    assert!(!sends(&mut broad, &guards));
    let mut narrow = heard(&runner, post, &[(NOISE, patch(tight))]);
    assert!(sends(&mut narrow, &guards));
}

/// A unit's room is a quarter of its group's: what it goes for stays in it, however much
/// else was heard since.
#[test]
fn it_takes_with_it_the_noise_it_goes_for() {
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let there = squares_off(runner.world(), 32, 44)[0];
    let everywhere = squares_off(runner.world(), 0, 48)
        .iter()
        .fold(Patch::EMPTY, |all, one| all.joined(Patch::only(*one)));
    let mut noises = vec![(NOISE, Patch::only(there))];
    let room = runner.world().rules().sensing().unit_ear_room.get();
    noises.extend((0..=room).map(|at| (NOISE + 1 + at, everywhere)));
    let mut runner = heard(&runner, post, &noises);
    assert!(sends(&mut runner, &guards));
    let to = on(runner.world(), middle(runner.world(), there));
    let mut nearest = Sq::between(place(runner.world(), guards[0]), to);
    while out(&runner, &guards)[0].is_some() {
        play(&mut runner, 1);
        nearest = nearest.min(Sq::between(place(runner.world(), guards[0]), to));
    }
    let eyes = runner.world().rules().unit(UnitKind::Raider);
    let seen = Sq::of_radius(Fx::from_voxels(eyes.vision_radius_voxels));
    assert!(nearest <= seen, "it got there: {nearest:?}");
}

/// Two Stakes that heard one noise each send a guard, and no two ask on one tick.
#[test]
fn one_stake_asks_at_a_time() {
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let mut world = runner.world().clone();
    let [x, y] = field(&world);
    let at = on(&world, [x, y + 6]);
    let other = world
        .place_beacon_directly(OURS, at, MandateKind::Defend, PRIORITY_NORMAL)
        .expect("a Stake");
    assert!(world.set_defend(other, looking(Pursue::WhileInReach), &[]));
    let mut all = guards;
    for _ in 0..2 {
        let guard = world.field_unit(OURS, other, UnitKind::Raider, at);
        all.push(guard.expect("a guard"));
    }
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    play(&mut runner, 30);
    let there = Patch::only(squares_off(runner.world(), 32, 40)[0]);
    let mut runner = heard(&runner, post, &[(NOISE, there)]);
    if runner.world().beacon_heard(other).is_empty() {
        runner = heard(&runner, other, &[(NOISE, there)]);
    }
    let done = |runner: &Runner| {
        let of = |stake| u32::from(runner.world().is_done_with(stake, NOISE));
        of(post) + of(other)
    };
    let mut before = done(&runner);
    assert_eq!(before, 0);
    for _ in 0..2 * SENT {
        play(&mut runner, 1);
        let now = done(&runner);
        assert!(now <= before + 1, "one at a time");
        before = now;
    }
    assert_eq!(before, 2, "each has its turn");
}

#[test]
fn it_fires_on_nothing_it_does_not_see() {
    // An enemy's scout stands beside the way, past the engagement zone: the guard walks
    // by with its gun in reach of it, and neither goes after it nor fires.
    let half = DefendSettings {
        engagement_pct: 50,
        ..looking(Pursue::WhileInReach)
    };
    let (mut runner, post, guards, there) = one_on_its_way_by(half);
    let row = runner.world().beacons().row_of_ordinal(THEIRS, 0);
    let core = BeaconId::new(runner.world().beacons().ids()[row.expect("a core")]);
    let zone = Sq::of_radius(Fx::from_voxels(14));
    let centre = on(runner.world(), field(runner.world()));
    while Sq::between(place(runner.world(), guards[0]), centre) <= zone {
        assert_eq!(out(&runner, &guards)[0], Some(there), "still on its way");
        play(&mut runner, 1);
    }
    let [x, y] = column(place(runner.world(), guards[0]));
    let ([cx, cy], beside) = (field(runner.world()), 2);
    let by = [
        x + beside * (x - cx).signum(),
        y + beside * (y - cy).signum(),
    ];
    let at = on(runner.world(), by);
    let bystander = runner
        .world_mut()
        .field_unit(THEIRS, core, UnitKind::Scout, at)
        .expect("a bystander");
    let whole = runner.world().rules().unit(UnitKind::Scout).hp;
    let mut in_range = 0;
    while out(&runner, &guards)[0].is_some() {
        put(&mut runner, bystander, by);
        play(&mut runner, 1);
        let world = runner.world();
        assert_eq!(
            world.units().hit_points()[row_of(world, bystander)],
            whole,
            "nothing fired at it"
        );
        let quarry = world.defend().row_of(post).expect("a Defend Stake").quarry;
        assert_eq!(quarry, NO_QUARRY);
        let off = Sq::between(place(world, guards[0]), place(world, bystander));
        let gun = world.rules().unit(UnitKind::Raider).weapon.expect("a gun");
        in_range += u32::from(off <= Sq::of_radius(gun.range()));
    }
    assert!(in_range > 0, "it was in reach");
}

/// A Stake that knows of a Sentry of theirs at `gun`, with two guards.
fn knows_of_a_gun(gun: impl Fn(&World) -> [i32; 2]) -> (Runner, BeaconId, Vec<UnitId>) {
    let (mut runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let home = field(runner.world());
    let [gx, gy] = gun(runner.world());
    let row = runner.world().beacons().row_of_ordinal(THEIRS, 0);
    let core = BeaconId::new(runner.world().beacons().ids()[row.expect("a core")]);
    let spot = on(runner.world(), [gx, gy]);
    let sentry = runner
        .world_mut()
        .raise_structure(THEIRS, core, StructureKind::Sentry, spot)
        .expect("a Sentry");
    let at = on(runner.world(), home);
    let asset = pharmakos_sim::knowledge::AssetId::of_structure(sentry).expect("an asset");
    for off in [26, 24, 22, 20, 18, 16, 14, 12] {
        for [dx, dy] in [[0, 1], [0, -1], [1, 0], [-1, 0]] {
            let eyes = runner
                .world_mut()
                .field_unit(OURS, post, UnitKind::Scout, at)
                .expect("a pair of eyes");
            put(&mut runner, eyes, [gx + off * dx, gy + off * dy]);
            play(&mut runner, 1);
            if runner.world().units().row_of(eyes).is_ok() {
                put(&mut runner, eyes, home);
            }
            play(&mut runner, 2);
            if runner.world().picture_holds(post, asset.raw()).is_some() {
                return (runner, post, guards);
            }
        }
    }
    panic!("nobody saw the gun");
}

#[test]
fn it_walks_under_no_gun_its_stake_knows_of() {
    let chosen = |world: &World| squares_off(world, 36, 46)[0];
    let (runner, post, guards) = knows_of_a_gun(|world| {
        let [x, y] = middle(world, chosen(world));
        [x + 3, y]
    });
    let there = Patch::only(chosen(runner.world()));
    let mut under = heard(&runner, post, &[(NOISE, there)]);
    assert!(!sends(&mut under, &guards), "the square is under it");
    assert!(under.world().is_done_with(post, NOISE), "weighed once");
    // A gun on the way: that is refused once, and the noise is done with.
    let (runner, post, guards) = knows_of_a_gun(|world| {
        let ([ax, ay], [bx, by]) = (field(world), middle(world, chosen(world)));
        [(ax + 2 * bx).div_euclid(3), (ay + 2 * by).div_euclid(3)]
    });
    let mut on_the_way = heard(&runner, post, &[(NOISE, there)]);
    assert!(!sends(&mut on_the_way, &guards), "the way is under it");
    assert!(on_the_way.world().is_done_with(post, NOISE));
    // One out already turns back as the gun is known.
    let mut save = save(&on_the_way);
    let row = u32::try_from(row_of(on_the_way.world(), guards[0])).expect("a row");
    let square = u16::from(chosen(runner.world()).raw());
    save.ears.legs.push((row, NOISE, square, post.raw(), false));
    let mut going = resumed(&save);
    play(&mut going, 12);
    assert_eq!(out(&going, &guards), [None, None]);
}

/// It goes for the noise heard last, to the square of it nearest to itself.
#[test]
fn it_goes_for_the_last_heard_and_the_nearest_of_it() {
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let squares = squares_off(runner.world(), 28, 46);
    let (near, far) = (squares[0], squares[squares.len() - 1]);
    let goes = |noises: &[(u32, Patch)]| {
        let mut told = heard(&runner, post, noises);
        assert!(sends(&mut told, &guards));
        out(&told, &guards)[0]
    };
    let (one, other) = (Patch::only(near), Patch::only(far));
    assert_eq!(goes(&[(NOISE, one), (NOISE + 1, other)]), Some(far));
    assert_eq!(goes(&[(NOISE, other), (NOISE + 1, one)]), Some(near));
    // The numbers say nothing of it.
    assert_eq!(goes(&[(NOISE + 1, one), (NOISE, other)]), Some(far));
    assert_eq!(goes(&[(NOISE, one.joined(other))]), Some(near));
    // By where the guard stands, and not by the squares' numbers.
    let last = *squares.iter().max_by_key(|square| square.raw()).unwrap();
    let world = runner.world();
    let from = place(world, guards[0]);
    let off = |square: Square| Sq::between(on(world, middle(world, square)), from);
    let farther = squares
        .iter()
        .find(|square| square.raw() < last.raw() && off(**square) > off(last))
        .expect("one farther of a lower number");
    let both = Patch::only(last).joined(Patch::only(*farther));
    assert_eq!(goes(&[(NOISE, both)]), Some(last));
}

/// One held up on its way turns back while it can still be home before the Lull.
#[test]
fn one_that_is_late_turns_back() {
    let (mut runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let left = |runner: &Runner| 12_000_u32.saturating_sub(runner.world().tick().raw());
    while left(&runner) > 2_000 {
        play(&mut runner, 1);
    }
    let there = Patch::only(squares_off(runner.world(), 32, 44)[0]);
    let mut runner = heard(&runner, post, &[(NOISE, there)]);
    assert!(sends(&mut runner, &guards), "there is time");
    play(&mut runner, 20);
    let at = column(place(runner.world(), guards[0]));
    while out(&runner, &guards)[0].is_some() && left(&runner) > 10 {
        put(&mut runner, guards[0], at);
        play(&mut runner, 1);
    }
    assert!(left(&runner) > 100, "in time: {}", left(&runner));
    assert!(left(&runner) < 1_800, "not before: {}", left(&runner));
    while left(&runner) > 10 {
        play(&mut runner, 1);
    }
    assert!(is_home(&runner, guards[0]), "it is home");
}

/// What fires on the way of the group's own raid is most likely the raid.
#[test]
fn it_does_not_look_at_its_own_raid() {
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let mut world = runner.world().clone();
    let [x, y] = field(&world);
    let raiders = world
        .place_beacon_directly(
            OURS,
            on(&world, [x, y + 6]),
            MandateKind::Attack,
            PRIORITY_NORMAL,
        )
        .expect("a Stake");
    assert!(world.lay_cable_directly(OURS, post, raiders), "laid");
    let squares = squares_off(&world, 32, 44);
    let aim = squares[0];
    let [ax, ay] = middle(&world, aim);
    let side = |at: i32| i16::try_from(at).expect("a voxel");
    let target = on(&world, [ax, ay])[2].floor_voxels();
    let settings = AttackSettings {
        aim: Aim::Voxel([side(ax), side(ay), side(target)]),
        force_size: Some(1),
        waves: 1,
        ..AttackSettings::default()
    };
    assert!(world.set_attack(raiders, settings, &[]), "an Attack row");
    let common = Common {
        roe: 3,
        retreat_hp_pct: 0,
    };
    world.set_common(raiders, common);
    let gather = on(&world, [x, y + 6]);
    let raider = world.field_unit(OURS, raiders, UnitKind::Raider, gather);
    raider.expect("a raider");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    for _ in 0..200 {
        play(&mut runner, 1);
        if runner.world().attack().rows()[0].phase == Phase::Launched {
            break;
        }
    }
    assert_eq!(runner.world().attack().rows()[0].phase, Phase::Launched);
    let off = squares
        .iter()
        .find(|square| {
            let [bx, by] = middle(runner.world(), **square);
            (bx - x) * (ax - x) + (by - y) * (ay - y) < -20 * 20
        })
        .expect("a square behind");
    let sent = |square: Square| {
        // Whichever of the two leads the group holds what it heard.
        [post, raiders].map(|lead| {
            let mut told = heard(&runner, lead, &[(NOISE, Patch::only(square))]);
            let sent = sends(&mut told, &guards);
            (sent, told.world().is_done_with(post, NOISE))
        })
    };
    assert!(!sent(aim).iter().any(|(sent, _)| *sent), "that is our raid");
    assert!(sent(aim).iter().any(|(_, done)| *done), "and weighed once");
    assert!(sent(*off).iter().any(|(sent, _)| *sent), "that is not");
}

/// A Stake on another writ forgets what it was done with, and one on Defend does not.
#[test]
fn another_writ_forgets_what_was_done_with() {
    let (mut runner, post, ..) = one_on_its_way();
    play(&mut runner, 1);
    assert!(runner.world().is_done_with(post, NOISE));
    runner.world_mut().set_writ(post, MandateKind::Mine);
    play(&mut runner, 1);
    let world = runner.world_mut();
    world.set_writ(post, MandateKind::Defend);
    assert!(world.set_defend(post, looking(Pursue::WhileInReach), &[]));
    assert!(!world.is_done_with(post, NOISE));
}

/// Of a seat's Stakes that could each send one, which goes first turns with the tick.
#[test]
fn a_seats_stakes_take_turns() {
    let (runner, post, _) = post_with(looking(Pursue::WhileInReach), 2);
    let mut world = runner.world().clone();
    let [x, y] = field(&world);
    let at = on(&world, [x, y + 6]);
    let other = world
        .place_beacon_directly(OURS, at, MandateKind::Defend, PRIORITY_NORMAL)
        .expect("a Stake");
    assert!(world.set_defend(other, looking(Pursue::WhileInReach), &[]));
    for _ in 0..2 {
        let guard = world.field_unit(OURS, other, UnitKind::Raider, at);
        guard.expect("a guard");
    }
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    play(&mut runner, 30);
    let there = Patch::only(squares_off(runner.world(), 32, 40)[0]);
    let mut first = Vec::new();
    for _ in 0..4 {
        // A round of the two seats' turns.
        play(&mut runner, 10);
        let mut told = heard(&runner, post, &[(NOISE, there)]);
        if told.world().beacon_heard(other).is_empty() {
            told = heard(&told, other, &[(NOISE, there)]);
        }
        let done = |told: &Runner| [post, other].map(|of| told.world().is_done_with(of, NOISE));
        while done(&told) == [false, false] {
            play(&mut told, 1);
        }
        first.push(done(&told));
    }
    assert_ne!(first[0], first[1], "{first:?}");
    assert_eq!(first[..2], first[2..], "round and round");
}

#[test]
fn it_is_home_by_the_lull() {
    let (runner, post, guards) = post_with(looking(Pursue::WhileInReach), 2);
    let there = Patch::only(squares_off(runner.world(), 32, 44)[0]);
    let mut late = runner;
    let left = |runner: &Runner| 12_000_u32.saturating_sub(runner.world().tick().raw());
    while left(&late) > 200 {
        play(&mut late, 1);
    }
    let mut late = heard(&late, post, &[(NOISE, there)]);
    assert!(!sends(&mut late, &guards), "no time is left");
}

#[test]
fn a_guard_out_to_look_round_trips_and_is_hashed() {
    let (mut runner, _, guards, _) = one_on_its_way();
    play(&mut runner, 5);
    let save = save(&runner);
    let bytes = save.to_bytes().expect("it is written");
    let mut back = resumed(&Snapshot::from_bytes(&bytes).expect("it is read"));
    let hash = runner.world().state_hash();
    assert_eq!(back.world().state_hash(), hash);
    assert_eq!(Snapshot::capture(back.world()).expect("a save"), save);
    let moved: [(&str, Change); 7] = [
        ("which Stake sent it", |s| {
            s.ears.legs[0].3 = s.beacon_id[0];
        }),
        ("whether it is on its way home", |s| {
            s.ears.legs[0].4 = true;
        }),
        ("who is out", |s| s.ears.legs.clear()),
        ("where to", |s| s.ears.legs[0].2 ^= 1),
        ("what is done with", |s| s.ears.done.clear()),
        ("which noise is", |s| s.ears.done[0].3[0] = 3),
        ("whether guards look", |s| {
            s.ears.legs.clear();
            s.defend_looks[0] = 0;
        }),
    ];
    let mut hashes = vec![hash];
    for (what, change) in moved {
        let mut other = save.clone();
        change(&mut other);
        let other = resumed(&other).world().state_hash();
        assert!(!hashes.contains(&other), "{what}");
        hashes.push(other);
    }
    for _ in 0..400 {
        play(&mut runner, 1);
        play(&mut back, 1);
        assert_eq!(runner.world().state_hash(), back.world().state_hash());
    }
    assert_eq!(out(&back, &guards), out(&runner, &guards));
}

type Change = fn(&mut Snapshot);

/// Must-trip: what no run writes is refused.
#[test]
fn a_restore_refuses_a_guard_out_that_no_run_sends() {
    let (runner, ..) = one_on_its_way();
    let save = save(&runner);
    let broken: [(&str, &str, Change); 21] = [
        ("one no Stake sent", "ears_legs", |s| {
            s.ears.legs[0].3 = BeaconId::NONE.raw();
        }),
        ("one the other seat sent", "ears_legs", |s| {
            let theirs = s.beacon_seat.iter().position(|seat| *seat == THEIRS.raw());
            s.ears.legs[0].3 = s.beacon_id[theirs.expect("their core")];
        }),
        ("a scout on its way home", "ears_legs", |s| {
            let row = usize::try_from(s.ears.legs[0].0).expect("a row");
            s.unit_kind[row] = UnitKind::Scout.id();
            s.ears.legs[0].4 = true;
        }),
        ("one of a Stake that does not look", "ears_legs", |s| {
            s.defend_looks[0] = 0;
        }),
        ("a square past the last", "ears_legs", |s| {
            s.ears.legs[0].2 = 256;
        }),
        ("a scout", "ears_legs", |s| {
            let row = usize::try_from(s.ears.legs[0].0).expect("a row");
            s.unit_kind[row] = UnitKind::Scout.id();
        }),
        ("a commander", "ears_legs", |s| s.ears.legs[0].0 = 0),
        ("a row there is not", "ears_legs", |s| {
            s.ears.legs[0].0 = 1_000_000;
        }),
        ("a noise it knows nothing of", "ears_legs", |s| {
            s.ears.legs[0].1 = 50;
        }),
        ("a noise nobody numbered", "ears_legs", |s| {
            s.ears.legs[0].1 = s.ears.next;
        }),
        ("one out twice", "ears_legs", |s| {
            let leg = s.ears.legs[0];
            s.ears.legs.push(leg);
        }),
        ("two of one Stake", "ears_legs", |s| {
            let first = s.ears.legs[0];
            let row = usize::try_from(first.0).expect("a row");
            let other = (0..s.unit_kind.len())
                .find(|other| {
                    *other != row
                        && s.unit_kind[*other] == s.unit_kind[row]
                        && s.unit_home[*other] == s.unit_home[row]
                })
                .expect("its other guard");
            let other = u32::try_from(other).expect("a row");
            s.ears.legs.push((other, first.1, first.2, first.3, true));
            s.ears.legs.sort_unstable();
        }),
        ("one on its way to be mended", "ears_legs", |s| {
            let row = usize::try_from(s.ears.legs[0].0).expect("a row");
            s.unit_retreat[row] = s.unit_home[row];
        }),
        ("a setting that is neither", "defend_looks", |s| {
            s.defend_looks[0] = 2;
        }),
        ("done with a noise nobody numbered", "ears_done", |s| {
            s.ears.done[0].3 = vec![s.ears.next];
        }),
        ("done with nothing", "ears_done", |s| {
            s.ears.done[0].3.clear();
        }),
        ("done with one twice", "ears_done", |s| {
            s.ears.done[0].3 = vec![NOISE, NOISE];
        }),
        ("done with more than it lists", "ears_done", |s| {
            s.ears.done[0].3 = (0..33).collect();
        }),
        ("a list let go of that was never full", "ears_done", |s| {
            s.ears.done[0].2 = 1;
        }),
        ("another Stake's list", "ears_done", |s| {
            s.ears.done[0].1 += 1;
        }),
        ("a Stake that defends nothing", "ears_done", |s| {
            let mut core = s.ears.done[0].clone();
            core.0 = 0;
            core.1 = s.beacon_id[0];
            s.ears.done.insert(0, core);
        }),
    ];
    for (what, field, change) in broken {
        let mut other = save.clone();
        change(&mut other);
        let error = other.restore_into(&mut world()).expect_err(what);
        assert!(
            matches!(error, SnapshotError::OutOfRange(found) if found == field),
            "{what}: {error:?}"
        );
    }
}
