// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the machines hear of guns firing (M8's `ears1`; `docs/design/sensing.md`,
//! section 3.6): who hears, what they are told and when, what they leave out, and
//! that nothing says who fired.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::air::{Patch, Square};
use pharmakos_sim::ears::{Heard, ROUND_TICKS, SoundKind};
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_5E45_0001;
const OURS: SeatId = SeatId::new(0);
const ONE: SeatId = SeatId::new(1);
const OTHER: SeatId = SeatId::new(2);

/// `MandateSettings.Roe`'s wire values.
const HOLD_FIRE: u8 = 1;
const FREE_FIRE: u8 = 3;

/// How far off a fight our posts stand: past every eye, and inside half the reach of
/// gunfire, so no ground between them hides it.
const OFF: i32 = 40;
/// Ticks enough for every gun of a fight to fire and every ear to have its turn.
const A_WHILE: u32 = 40;
/// Past a decision tick: a unit put at a Stake has told it by then.
const ARRIVES: u32 = 6;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn world() -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 3,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![600_000],
            round_limit: 3,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn pushing() -> Runner {
    let mut runner = Runner::new(world()).unwrap_or_else(|error| panic!("{error}"));
    runner.begin_push().expect("the Push begins");
    runner
}

fn play(runner: &mut Runner, ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"))
            .expect("still in the Push");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
}

fn now(runner: &Runner) -> u32 {
    runner.world().tick().raw()
}

fn core(world: &World, of: SeatId) -> BeaconId {
    let row = world.beacons().row_of_ordinal(of, 0).expect("a core");
    BeaconId::new(world.beacons().ids()[row])
}

fn at_stake(world: &World, stake: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(stake).expect("a Stake").index();
    world.beacons().positions()[row]
}

fn column(at: [Fx; 3]) -> [i32; 2] {
    [at[0].floor_voxels(), at[1].floor_voxels()]
}

fn on(world: &World, [x, y]: [i32; 2]) -> [Fx; 3] {
    world.standing_point([x, y, 0])
}

fn square(world: &World, [x, y]: [i32; 2]) -> Square {
    let [x, y] = [x, y].map(|side| i16::try_from(side).expect("a column"));
    world.rules().squares().square_at(x, y).expect("on the map")
}

/// The column furthest from every core whose own ground is level for a fight, with
/// room for a post [`OFF`] to every side.
fn far_field(world: &World) -> [i32; 2] {
    let cores = [OURS, ONE, OTHER].map(|seat| column(at_stake(world, core(world, seat))));
    let level = |[x, y]: [i32; 2]| {
        let tops: Vec<_> = (x - 1..=x + 4)
            .flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)))
            .map(|(x, y)| world.voxels().top_solid_z(x, y))
            .collect();
        tops.iter().all(|top| *top == tops[0])
    };
    let away = |[x, y]: [i32; 2]| {
        cores
            .iter()
            .map(|[cx, cy]| (cx - x).pow(2) + (cy - y).pow(2))
            .min()
    };
    let [width, depth, _] = world.voxels().size();
    let [width, depth] = [width, depth].map(|side| i32::try_from(side).expect("a side"));
    let spot = (OFF + 10..width - OFF - 10)
        .step_by(3)
        .flat_map(|x| (OFF + 10..depth - OFF - 10).step_by(3).map(move |y| [x, y]))
        .filter(|at| level(*at))
        .max_by_key(|at| (away(*at), *at))
        .expect("level ground");
    assert!(
        away(spot) > Some(97 * 97),
        "no core hears a fight at {spot:?}"
    );
    spot
}

fn stake(world: &mut World, of: SeatId, at: [i32; 2], roe: u8) -> BeaconId {
    let at = on(world, at);
    let id = world
        .place_beacon_directly(of, at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a Stake");
    let common = Common {
        roe,
        retreat_hp_pct: 0,
    };
    world.set_common(id, common);
    id
}

fn unit(world: &mut World, home: BeaconId, kind: UnitKind, at: [i32; 2]) -> UnitId {
    let row = world.beacons().row_of(home).expect("a Stake").index();
    let of = SeatId::new(world.beacons().seats()[row]);
    let at = on(world, at);
    world.field_unit(of, home, kind, at).expect("a unit")
}

fn lives(world: &World, unit: UnitId) -> bool {
    world.units().row_of(unit).is_ok()
}

fn kill(runner: &mut Runner, unit: UnitId) {
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Unit(unit),
            amount: Damage::new(1_000_000).expect("a positive amount"),
            by: OTHER,
            source: None,
        })
        .expect("the order is filed");
}

/// A raider that fires at a scout beside it, both kept where they are. The scout is
/// replaced as it falls.
#[derive(Clone, Copy)]
struct Fight {
    gun: UnitId,
    gun_at: [i32; 2],
    mark: UnitId,
    mark_home: BeaconId,
}

impl Fight {
    /// `of`'s raider at `at` fires at `at_whom`'s scout, both homed to Stakes of
    /// theirs far off.
    fn new(world: &mut World, (of, at_whom): (SeatId, SeatId), at: [i32; 2]) -> Fight {
        let gun_home = core(world, of);
        let mark_home = core(world, at_whom);
        world.set_common(
            gun_home,
            Common {
                roe: FREE_FIRE,
                retreat_hp_pct: 0,
            },
        );
        let gun = unit(world, gun_home, UnitKind::Raider, at);
        let mark = unit(world, mark_home, UnitKind::Scout, Fight::beside(at));
        Fight {
            gun,
            gun_at: at,
            mark,
            mark_home,
        }
    }

    fn beside([x, y]: [i32; 2]) -> [i32; 2] {
        [x + 2, y]
    }

    /// Put both back before a tick.
    fn keep(&mut self, world: &mut World) {
        let beside = Fight::beside(self.gun_at);
        if !lives(world, self.mark) {
            self.mark = unit(world, self.mark_home, UnitKind::Scout, beside);
        }
        for (unit, at) in [(self.gun, self.gun_at), (self.mark, beside)] {
            let at = on(world, at);
            assert!(world.place_unit_directly(unit, at), "put");
        }
    }
}

/// Play `ticks` with `fights` going on and each unit of `held` kept where it is told.
/// Answers how many shots were fired.
fn fight(
    runner: &mut Runner,
    fights: &mut [Fight],
    held: &[(UnitId, [i32; 2])],
    ticks: u32,
    feed: &mut Vec<Event>,
) -> usize {
    let mut shots = 0;
    for _ in 0..ticks {
        for fight in fights.iter_mut() {
            fight.keep(runner.world_mut());
        }
        hold(runner, held);
        play(runner, 1, feed);
        shots += runner.world().shots().len();
    }
    shots
}

fn hold(runner: &mut Runner, held: &[(UnitId, [i32; 2])]) {
    for (unit, at) in held {
        let at = on(runner.world(), *at);
        assert!(runner.world_mut().place_unit_directly(*unit, at), "put");
    }
}

/// What `seat` is told.
fn told(world: &World, seat: SeatId) -> &[Heard] {
    world.beacon_heard(core(world, seat))
}

fn only(rows: &[Heard]) -> Heard {
    assert_eq!(rows.len(), 1, "one noise: {rows:?}");
    rows[0]
}

fn lines(feed: &[Event], seat: SeatId) -> Vec<Event> {
    feed.iter()
        .filter(|event| event.kind == EventKind::GunfireHeard && event.seat == Some(seat))
        .copied()
        .collect()
}

fn resumed(save: &Snapshot) -> Runner {
    let mut runner = Runner::new(world()).unwrap_or_else(|error| panic!("{error}"));
    runner.restore(save).expect("the save restores");
    runner.clear_events();
    runner
}

fn join(world: &mut World, one: BeaconId, other: BeaconId) {
    assert!(world.lay_cable_directly(OURS, one, other), "laid");
}

#[test]
fn a_gun_out_of_sight_is_heard_as_a_patch_that_holds_it() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let post = stake(runner.world_mut(), OURS, [at[0] - OFF, at[1]], HOLD_FIRE);
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    let shots = fight(&mut runner, &mut one, &[], A_WHILE, &mut Vec::new());
    assert!(shots >= 2, "{shots} shots");
    let world = runner.world();
    let heard = only(world.beacon_heard(post));
    assert!(heard.patch.holds(square(world, at)));
    assert_eq!(heard.sounds_like, SoundKind::Gunfire);
    assert!(heard.first < heard.last && heard.last <= now(&runner));
    assert!(
        told(world, OURS).is_empty(),
        "a post on no cable tells nobody"
    );
    // The two that fight see each other's units: the gun's own seat knows its gun,
    // and the scout's saw it.
    assert!(told(world, ONE).is_empty() && told(world, OTHER).is_empty());
}

#[test]
fn a_seat_is_not_told_what_only_a_scout_heard_until_it_reports() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let home = core(runner.world(), OURS);
    let out = [at[0] - OFF, at[1]];
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, out);
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    let mut feed = Vec::new();
    fight(&mut runner, &mut one, &[(scout, out)], A_WHILE, &mut feed);
    let carried = only(runner.world().unit_heard(scout));
    assert!(told(runner.world(), OURS).is_empty(), "nobody has told it");
    assert!(lines(&feed, OURS).is_empty());
    let by = column(at_stake(runner.world(), home));
    fight(&mut runner, &mut [], &[(scout, by)], A_WHILE, &mut feed);
    let known = only(told(runner.world(), OURS));
    assert_eq!(
        (known.patch, known.first, known.last),
        (carried.patch, carried.first, carried.last)
    );
    assert!(known.told > known.last, "told when it was told");
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    assert!(save.ears.units.is_empty(), "handed over");
    let tight = runner.world().rules().sensing().ear_tight_squares.get();
    assert_eq!(
        lines(&feed, OURS).len(),
        usize::from(known.patch.count() <= tight)
    );
}

#[test]
fn a_dead_scouts_ears_tell_nobody() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let home = core(runner.world(), OURS);
    let out = [at[0] - OFF, at[1]];
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, out);
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    fight(
        &mut runner,
        &mut one,
        &[(scout, out)],
        A_WHILE,
        &mut Vec::new(),
    );
    assert_eq!(runner.world().unit_heard(scout).len(), 1);
    kill(&mut runner, scout);
    play(&mut runner, A_WHILE, &mut Vec::new());
    assert!(!lives(runner.world(), scout));
    assert!(told(runner.world(), OURS).is_empty());
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    assert!(
        save.ears
            .units
            .iter()
            .all(|(_, key, _)| *key != scout.raw())
    );
}

/// Two posts of ours, each [`OFF`] from a fight, on two sides of it.
fn two_posts(runner: &mut Runner, [x, y]: [i32; 2]) -> [BeaconId; 2] {
    [[x - OFF, y], [x, y - OFF]].map(|at| stake(runner.world_mut(), OURS, at, HOLD_FIRE))
}

#[test]
fn two_cabled_stakes_cross_to_a_smaller_patch_and_two_not_joined_do_not() {
    let patches = |joined: bool| {
        let mut runner = pushing();
        let at = far_field(runner.world());
        let posts = two_posts(&mut runner, at);
        if joined {
            join(runner.world_mut(), posts[0], posts[1]);
        }
        let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
        play(&mut runner, 2, &mut Vec::new());
        fight(&mut runner, &mut one, &[], A_WHILE, &mut Vec::new());
        posts.map(|post| only(runner.world().beacon_heard(post)).patch)
    };
    let [west, south] = patches(false);
    let [one, same] = patches(true);
    assert_eq!(one, same, "one group, one picture");
    assert_eq!(one, west.crossed(south));
    assert!(one.count() < west.count().min(south.count()));
}

/// Cut every cable voxel in the columns about `at`.
fn cut_about(runner: &mut Runner, [x, y]: [i32; 2]) {
    let mut cut = 0;
    let columns = (x - 4..=x + 4).flat_map(|x| (y - 4..=y + 4).map(move |y| [x, y]));
    for [x, y] in columns {
        for z in 0..64 {
            let at = [x, y, z];
            let held = runner.world().voxels().get(at);
            if held.is_some_and(|held| held.cable_of().is_some()) {
                cut += 1;
                let edit = VoxelEdit::Set {
                    at,
                    material: Material::AIR,
                    by: None,
                };
                runner
                    .world_mut()
                    .request_voxel_edit(edit)
                    .expect("an edit");
            }
        }
    }
    assert!(cut > 0, "the cable ran there");
}

#[test]
fn a_cut_keeps_both_copies_and_a_join_crosses_them() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let posts = two_posts(&mut runner, at);
    join(runner.world_mut(), posts[0], posts[1]);
    play(&mut runner, 2, &mut Vec::new());
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    fight(&mut runner, &mut one, &[], A_WHILE, &mut Vec::new());
    kill(&mut runner, one[0].gun);
    play(&mut runner, 12, &mut Vec::new());
    let before = only(runner.world().beacon_heard(posts[0]));
    let heard = |runner: &Runner| posts.map(|post| runner.world().beacon_heard(post).to_vec());
    let near = column(at_stake(runner.world(), posts[0]));
    cut_about(&mut runner, near);
    play(&mut runner, 30, &mut Vec::new());
    let holders = Snapshot::capture(runner.world())
        .expect("a save")
        .ears
        .groups;
    assert_eq!(holders.len(), 2, "two groups now");
    assert_eq!(heard(&runner), [vec![before], vec![before]]);
    // Each hears another noise alone, and the join crosses the two.
    let mut two = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    fight(&mut runner, &mut two, &[], 220, &mut Vec::new());
    let apart = heard(&runner);
    let last = |rows: &[Heard]| {
        rows.iter()
            .max_by_key(|row| row.last)
            .copied()
            .expect("one")
    };
    let [west, south] = [last(&apart[0]).patch, last(&apart[1]).patch];
    join(runner.world_mut(), posts[0], posts[1]);
    play(&mut runner, 30, &mut Vec::new());
    let [one, same] = heard(&runner);
    assert_eq!(one, same);
    assert_eq!(last(&one).patch, west.crossed(south));
}

/// Everything seat 0 can know of what was heard: its rows, its post's and its feed.
fn all_we_know(seats: (SeatId, SeatId)) -> (String, Vec<String>) {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let posts = two_posts(&mut runner, at);
    let home = core(runner.world(), OURS);
    join(runner.world_mut(), posts[0], posts[1]);
    join(runner.world_mut(), home, posts[0]);
    play(&mut runner, 2, &mut Vec::new());
    let places = [at, [at[0], at[1] + 26]];
    let mut fights = places.map(|at| Fight::new(runner.world_mut(), seats, at));
    let mut feed = Vec::new();
    let shots = fight(&mut runner, &mut fights, &[], A_WHILE, &mut feed);
    assert!(shots >= 4);
    let rows = told(runner.world(), OURS);
    assert_eq!(rows.len(), 2, "both squares: {rows:?}");
    let ours = feed.iter().filter(|event| event.seat == Some(OURS));
    (
        format!("{rows:?}"),
        ours.map(|event| format!("{event:?}")).collect(),
    )
}

#[test]
fn who_fired_changes_nothing() {
    let [one, other] = [(ONE, OTHER), (OTHER, ONE)].map(all_we_know);
    assert_eq!(one.0, other.0);
    let lines = |feed: &[String]| -> Vec<String> {
        // The stamp's place in the tick is the sim's own; the gateway numbers what
        // it tells.
        feed.iter()
            .filter(|line| line.contains("GunfireHeard"))
            .map(|line| line.split("seq").next().unwrap_or_default().to_owned())
            .collect()
    };
    assert_eq!(lines(&one.1), lines(&other.1));
}

#[test]
fn a_tight_patch_is_announced_once_and_names_a_square_of_it() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let posts = two_posts(&mut runner, at);
    let home = core(runner.world(), OURS);
    join(runner.world_mut(), posts[0], posts[1]);
    join(runner.world_mut(), home, posts[0]);
    play(&mut runner, 2, &mut Vec::new());
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    let mut feed = Vec::new();
    fight(&mut runner, &mut one, &[], 200, &mut feed);
    let row = only(told(runner.world(), OURS));
    let tight = runner.world().rules().sensing().ear_tight_squares.get();
    let said = lines(&feed, OURS);
    assert!(row.patch.count() <= tight, "two posts make it a place");
    assert_eq!(said.len(), 1, "{said:?}");
    let named = u8::try_from(said[0].value).expect("a square");
    assert!(row.patch.holds(Square::from_raw(named)));
    assert_eq!((said[0].subject, said[0].at), (None, None));
    assert!(lines(&feed, ONE).is_empty() && lines(&feed, OTHER).is_empty());
}

#[test]
fn every_gun_sounds_the_same() {
    let rows = |kind: Option<StructureKind>| {
        let mut runner = pushing();
        let at = far_field(runner.world());
        let post = stake(runner.world_mut(), OURS, [at[0] - OFF, at[1]], HOLD_FIRE);
        let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
        if let Some(kind) = kind {
            // Its own gun joins the raider's, in the raider's square.
            let world = runner.world_mut();
            let home = stake(world, ONE, [at[0], at[1] + 1], FREE_FIRE);
            let spot = on(world, [at[0] - 1, at[1]]);
            world.raise_structure(ONE, home, kind, spot).expect("a gun");
        }
        fight(&mut runner, &mut one, &[], A_WHILE, &mut Vec::new());
        let heard = only(runner.world().beacon_heard(post));
        (heard.patch, heard.strength, heard.sounds_like)
    };
    let raider = rows(None);
    for kind in [
        StructureKind::Sentry,
        StructureKind::Autocannon,
        StructureKind::Mortar,
    ] {
        assert_eq!(rows(Some(kind)), raider, "{kind:?}");
    }
}

#[test]
fn a_seat_out_of_touch_hears_its_own_raid_until_the_raider_is_home() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let post = stake(runner.world_mut(), OURS, [at[0] - OFF, at[1]], HOLD_FIRE);
    let mut one = [Fight::new(runner.world_mut(), (OURS, ONE), at)];
    fight(&mut runner, &mut one, &[], A_WHILE, &mut Vec::new());
    let world = runner.world();
    assert!(
        only(world.beacon_heard(post))
            .patch
            .holds(square(world, at))
    );
    assert!(
        world.unit_heard(one[0].gun).is_empty(),
        "it knows its own gun"
    );
    let home = [at[0] - OFF + 2, at[1]];
    fight(
        &mut runner,
        &mut [],
        &[(one[0].gun, home)],
        A_WHILE,
        &mut Vec::new(),
    );
    assert!(
        runner.world().beacon_heard(post).is_empty(),
        "the raider came home and said it was its own fire"
    );
}

#[test]
fn a_gun_in_touch_is_left_out_on_every_tick_of_the_round() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let posts = two_posts(&mut runner, at);
    join(runner.world_mut(), posts[0], posts[1]);
    let near = stake(runner.world_mut(), OURS, [at[0], at[1] + 6], HOLD_FIRE);
    join(runner.world_mut(), posts[0], near);
    play(&mut runner, 2, &mut Vec::new());
    let mut phases = std::collections::BTreeSet::new();
    for phase in 0..ROUND_TICKS {
        while now(&runner) % ROUND_TICKS != phase {
            play(&mut runner, 1, &mut Vec::new());
        }
        let mut one = [Fight::new(runner.world_mut(), (OURS, ONE), at)];
        for _ in 0..25 {
            fight(&mut runner, &mut one, &[], 1, &mut Vec::new());
            if !runner.world().shots().is_empty() {
                phases.insert(now(&runner) % ROUND_TICKS);
            }
            for post in posts {
                assert_eq!(runner.world().beacon_heard(post), &[], "our own gun");
            }
        }
        kill(&mut runner, one[0].gun);
        kill(&mut runner, one[0].mark);
        play(&mut runner, 2, &mut Vec::new());
    }
    assert_eq!(
        phases.len(),
        10,
        "a shot on every tick of a round: {phases:?}"
    );
}

#[test]
fn a_scout_home_does_not_report_our_own_guns() {
    for gun_dies in [false, true] {
        let mut runner = pushing();
        let at = far_field(runner.world());
        let post = stake(runner.world_mut(), OURS, [at[0], at[1] + 6], HOLD_FIRE);
        let out = [at[0] - OFF, at[1]];
        let scout = unit(runner.world_mut(), post, UnitKind::Scout, out);
        let mut one = [Fight::new(runner.world_mut(), (OURS, ONE), at)];
        fight(
            &mut runner,
            &mut one,
            &[(scout, out)],
            A_WHILE,
            &mut Vec::new(),
        );
        assert_eq!(runner.world().unit_heard(scout).len(), 1, "it heard it");
        assert!(runner.world().beacon_heard(post).is_empty());
        if gun_dies {
            kill(&mut runner, one[0].gun);
        }
        let home = [at[0], at[1] + 8];
        fight(
            &mut runner,
            &mut [],
            &[(scout, home)],
            A_WHILE,
            &mut Vec::new(),
        );
        assert!(
            runner.world().beacon_heard(post).is_empty(),
            "the post knows its own gun, dead or not"
        );
        assert!(runner.world().unit_heard(scout).is_empty());
    }
}

/// A stranger's gun heard long ago is not taken for our own because one of ours
/// fires from the same square since, and says so.
#[test]
fn our_later_fire_does_not_hide_an_earlier_stranger() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let post = stake(runner.world_mut(), OURS, [at[0] - OFF, at[1]], HOLD_FIRE);
    let mut theirs = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    fight(&mut runner, &mut theirs, &[], A_WHILE, &mut Vec::new());
    kill(&mut runner, theirs[0].gun);
    play(&mut runner, ROUND_TICKS, &mut Vec::new());
    let heard = only(runner.world().beacon_heard(post));
    play(&mut runner, 400, &mut Vec::new());
    let mut ours = [Fight::new(runner.world_mut(), (OURS, ONE), at)];
    fight(&mut runner, &mut ours, &[], A_WHILE, &mut Vec::new());
    let home = [at[0] - OFF + 2, at[1]];
    fight(
        &mut runner,
        &mut [],
        &[(ours[0].gun, home)],
        A_WHILE,
        &mut Vec::new(),
    );
    assert_eq!(
        only(runner.world().beacon_heard(post)),
        heard,
        "the stranger's stays, and our own goes"
    );
}

/// A unit that leaves a Stake takes with it where the guns there fired from, so no
/// other Stake is told of them as strangers.
#[test]
fn what_leaves_a_stake_does_not_make_strangers_of_its_guns() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let post = stake(runner.world_mut(), OURS, at, HOLD_FIRE);
    let other = stake(runner.world_mut(), OURS, [at[0], at[1] + 60], HOLD_FIRE);
    let mut one = [Fight::new(
        runner.world_mut(),
        (OURS, ONE),
        [at[0], at[1] + 3],
    )];
    let gun = one[0].gun;
    for _ in 0..ROUND_TICKS {
        fight(&mut runner, &mut one, &[], A_WHILE, &mut Vec::new());
        assert!(runner.world().beacon_heard(post).is_empty());
        // Out of its Stake's reach for a round, by a tick more each time.
        let out = [at[0] + 40, at[1] + 30];
        let ticks = ROUND_TICKS + 1;
        fight(&mut runner, &mut [], &[(gun, out)], ticks, &mut Vec::new());
        assert!(runner.world().unit_heard(gun).is_empty(), "its own gun");
    }
    let there = [at[0], at[1] + 62];
    fight(
        &mut runner,
        &mut [],
        &[(gun, there)],
        A_WHILE,
        &mut Vec::new(),
    );
    assert!(
        runner.world().beacon_heard(other).is_empty(),
        "the other Stake is told of no stranger"
    );
}

/// A match with a fight in it, and where our commander stands to hear it.
fn a_commander_out() -> (Runner, [i32; 2], (UnitId, [i32; 2])) {
    let runner = pushing();
    let at = far_field(runner.world());
    let ours = runner.world().commander_of(OURS).expect("a commander");
    (runner, at, (ours, [at[0] - OFF, at[1]]))
}

/// What a player may be told at once of what our seat heard.
fn at_once(runner: &Runner) -> Vec<Heard> {
    runner.world().seat_heard_with_commander(OURS)
}

#[test]
fn what_the_commander_heard_itself_is_told_at_once() {
    let (mut runner, at, out) = a_commander_out();
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    fight(&mut runner, &mut one, &[out], A_WHILE, &mut Vec::new());
    assert!(told(runner.world(), OURS).is_empty(), "it is out of touch");
    let own = only(runner.world().unit_heard(out.0));
    assert_eq!(only(&at_once(&runner)), own);
    let home = column(at_stake(runner.world(), core(runner.world(), OURS)));
    let home = [(out.0, home)];
    fight(&mut runner, &mut [], &home, 2, &mut Vec::new());
    only(told(runner.world(), OURS));
    assert_eq!(at_once(&runner), told(runner.world(), OURS), "home");
}

/// However young the row, and however much of the same guns the commander hears
/// itself after: what a group no cable joins handed it waits.
#[test]
fn what_a_group_handed_the_commander_is_not_told_at_once() {
    let (mut runner, at, out) = a_commander_out();
    let post = stake(runner.world_mut(), OURS, out.1, HOLD_FIRE);
    let by = [(out.0, [out.1[0] + 2, out.1[1]])];
    fight(&mut runner, &mut [], &by, 2, &mut Vec::new());
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    for _ in 0..A_WHILE {
        if !runner.world().beacon_heard(post).is_empty() {
            break;
        }
        fight(&mut runner, &mut one, &by, 1, &mut Vec::new());
    }
    only(runner.world().beacon_heard(post));
    assert!(at_once(&runner).is_empty(), "at the post");
    let away = [(out.0, [at[0], at[1] - OFF])];
    fight(&mut runner, &mut one, &away, 1, &mut Vec::new());
    let handed = only(runner.world().unit_heard(out.0));
    assert!(now(&runner) - handed.first < ROUND_TICKS, "{handed:?}");
    assert!(at_once(&runner).is_empty(), "handed a moment ago");
    fight(&mut runner, &mut one, &away, A_WHILE, &mut Vec::new());
    let since = only(runner.world().unit_heard(out.0));
    assert!(since.last > handed.last, "it heard them itself since");
    assert!(at_once(&runner).is_empty(), "part of it was handed");
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    let back = resumed(&save);
    assert_eq!(back.world().state_hash(), runner.world().state_hash());
    assert!(at_once(&back).is_empty(), "and it is so after a restore");
    let again = Snapshot::capture(back.world()).expect("between ticks");
    assert_eq!(again, save);
}

/// What its core hands a commander, the seat was told: what the commander hears of
/// those guns itself is crossed with it at once. A Stake out of touch marks it all.
#[test]
fn what_the_seat_told_its_commander_does_not_keep_its_own_hearing_back() {
    let (mut runner, at, out) = a_commander_out();
    let post = stake(runner.world_mut(), OURS, [at[0], at[1] + OFF], HOLD_FIRE);
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    fight(&mut runner, &mut one, &[out], A_WHILE, &mut Vec::new());
    let home = column(at_stake(runner.world(), core(runner.world(), OURS)));
    fight(
        &mut runner,
        &mut one,
        &[(out.0, home)],
        ARRIVES,
        &mut Vec::new(),
    );
    let seats = only(told(runner.world(), OURS));
    // It hears them again from another side.
    let away = [(out.0, [at[0], at[1] - OFF])];
    fight(&mut runner, &mut one, &away, 1, &mut Vec::new());
    assert_eq!(only(&at_once(&runner)).patch, seats.patch, "handed alone");
    fight(&mut runner, &mut one, &away, A_WHILE, &mut Vec::new());
    let its = only(runner.world().unit_heard(out.0));
    let both = only(&at_once(&runner));
    assert_eq!(both.patch, seats.patch.crossed(its.patch));
    assert_eq!(both.last, its.last, "and what it heard since");
    assert!(its.last > only(told(runner.world(), OURS)).last);
    assert!(
        both.patch.count() < seats.patch.count(),
        "it is told at once"
    );
    // Past a Stake that no cable joins to the core.
    let by = [(out.0, [at[0], at[1] + OFF])];
    fight(&mut runner, &mut one, &by, ARRIVES, &mut Vec::new());
    assert!(!runner.world().beacon_heard(post).is_empty());
    fight(&mut runner, &mut one, &away, A_WHILE, &mut Vec::new());
    let its = only(runner.world().unit_heard(out.0));
    let seats = only(told(runner.world(), OURS));
    assert_ne!(seats.patch.crossed(its.patch), seats.patch, "it knows more");
    assert_eq!(only(&at_once(&runner)), seats, "all of it waits");
}

/// A group out of touch fired from a square the seat was told of. Its commander learns
/// so there, and the seat's row stays where it was: the seat has not been told.
#[test]
fn what_a_group_fired_takes_no_row_of_the_seats_away() {
    let (mut runner, at, out) = a_commander_out();
    let post = stake(runner.world_mut(), OURS, [at[0], at[1] + OFF], HOLD_FIRE);
    let mut one = [Fight::new(runner.world_mut(), (OURS, ONE), at)];
    fight(&mut runner, &mut one, &[out], A_WHILE, &mut Vec::new());
    let home = column(at_stake(runner.world(), core(runner.world(), OURS)));
    fight(
        &mut runner,
        &mut [],
        &[(out.0, home)],
        ARRIVES,
        &mut Vec::new(),
    );
    let seats = only(told(runner.world(), OURS));
    // The raider that fired tells the post, and then the commander passes it.
    let beside = [at[0], at[1] + OFF];
    let raider = (one[0].gun, beside);
    fight(&mut runner, &mut [], &[raider], ARRIVES, &mut Vec::new());
    assert!(runner.world().beacon_heard(post).is_empty(), "its own fire");
    fight(
        &mut runner,
        &mut [],
        &[raider, (out.0, beside)],
        ARRIVES,
        &mut Vec::new(),
    );
    fight(
        &mut runner,
        &mut [],
        &[raider, out],
        ARRIVES,
        &mut Vec::new(),
    );
    assert_eq!(only(told(runner.world(), OURS)), seats);
    assert_eq!(
        only(&at_once(&runner)),
        seats,
        "it says nothing of the post"
    );
}

#[test]
fn guns_the_seat_and_its_commander_heard_are_told_as_one() {
    let (mut runner, at, out) = a_commander_out();
    let home = core(runner.world(), OURS);
    let post = stake(runner.world_mut(), OURS, [at[0], at[1] - OFF], HOLD_FIRE);
    join(runner.world_mut(), home, post);
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    fight(&mut runner, &mut one, &[out], A_WHILE, &mut Vec::new());
    let seats = only(told(runner.world(), OURS));
    let its = only(runner.world().unit_heard(out.0));
    let both = only(&at_once(&runner));
    assert_eq!(both.patch, seats.patch.crossed(its.patch));
    assert!(both.patch.count() < seats.patch.count().min(its.patch.count()));
    assert!(both.patch.holds(square(runner.world(), at)));
}

#[test]
fn our_own_gun_in_touch_is_not_told_for_the_commanders_hearing_it() {
    let (mut runner, at, out) = a_commander_out();
    let home = core(runner.world(), OURS);
    let near = stake(runner.world_mut(), OURS, [at[0], at[1] + 6], HOLD_FIRE);
    join(runner.world_mut(), home, near);
    let mut one = [Fight::new(runner.world_mut(), (OURS, ONE), at)];
    fight(&mut runner, &mut one, &[out], A_WHILE, &mut Vec::new());
    only(runner.world().unit_heard(out.0));
    assert!(told(runner.world(), OURS).is_empty());
    assert!(at_once(&runner).is_empty(), "the seat knows its own gun");
}

#[test]
fn a_dark_stake_hears_nothing() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let post = stake(runner.world_mut(), OURS, [at[0] - OFF, at[1]], HOLD_FIRE);
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    for _ in 0..A_WHILE {
        runner.world_mut().set_dormant(post, true);
        fight(&mut runner, &mut one, &[], 1, &mut Vec::new());
    }
    assert_eq!(runner.world().ears().board().len(), 1, "guns fired");
    assert!(runner.world().beacon_heard(post).is_empty());
}

#[test]
fn a_minute_of_fire_is_heard_anew_once() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let post = stake(runner.world_mut(), OURS, [at[0] - OFF, at[1]], HOLD_FIRE);
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    let sensing = *runner.world().rules().sensing();
    let anew = sensing.gunfire_anew_ticks.get();
    fight(&mut runner, &mut one, &[], anew - 20, &mut Vec::new());
    only(runner.world().beacon_heard(post));
    fight(&mut runner, &mut one, &[], 60, &mut Vec::new());
    assert_eq!(runner.world().beacon_heard(post).len(), 2, "a second noise");
    // Silence ends it, and firing again is a third.
    let silence = sensing.gunfire_silence_ticks.get();
    fight(
        &mut runner,
        &mut [],
        &[(one[0].gun, [at[0], at[1] - 8])],
        1,
        &mut Vec::new(),
    );
    kill(&mut runner, one[0].gun);
    play(&mut runner, silence + 2, &mut Vec::new());
    let mut again = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    fight(&mut runner, &mut again, &[], A_WHILE, &mut Vec::new());
    assert_eq!(runner.world().beacon_heard(post).len(), 3);
    // And each is forgotten three minutes after it was last heard.
    kill(&mut runner, again[0].gun);
    play(
        &mut runner,
        sensing.ear_memory_ticks.get() + 12,
        &mut Vec::new(),
    );
    assert!(runner.world().beacon_heard(post).is_empty());
}

#[test]
fn nothing_fires_on_a_heard_square() {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let post = stake(runner.world_mut(), OURS, [at[0] - OFF, at[1]], FREE_FIRE);
    let near = [at[0] - OFF + 3, at[1]];
    let raider = unit(runner.world_mut(), post, UnitKind::Raider, near);
    let world = runner.world_mut();
    let spot = on(world, [at[0] - OFF, at[1] + 4]);
    world
        .raise_structure(OURS, post, StructureKind::Mortar, spot)
        .expect("a mortar");
    let mut one = [Fight::new(runner.world_mut(), (ONE, OTHER), at)];
    for _ in 0..200 {
        fight(&mut runner, &mut one, &[], 1, &mut Vec::new());
        let ours = |shot: &&pharmakos_sim::world::Shot| shot.seat == OURS;
        assert_eq!(runner.world().shots().iter().filter(ours).count(), 0);
    }
    assert_eq!(runner.world().beacon_heard(post).len(), 1, "it heard");
    let row = runner
        .world()
        .units()
        .row_of(raider)
        .expect("alive")
        .index();
    let stood = column(runner.world().units().positions()[row]);
    let gone = (stood[0] - near[0]).abs().max((stood[1] - near[1]).abs());
    assert!(gone < 24, "nor does a raider set out for it: {stood:?}");
}

/// A match with rows and squares fired from in a seat, a group and a unit, part-way
/// through a round, and its save.
fn a_full_save() -> (Runner, Snapshot, [Fight; 4]) {
    let mut runner = pushing();
    let at = far_field(runner.world());
    let world = runner.world_mut();
    let posts =
        [[at[0] - OFF, at[1]], [at[0], at[1] - OFF]].map(|at| stake(world, OURS, at, HOLD_FIRE));
    let home = core(world, OURS);
    join(world, home, posts[0]);
    let out = [at[0] + OFF, at[1]];
    let scout = unit(world, home, UnitKind::Scout, out);
    let mut fights = [
        Fight::new(world, (ONE, OTHER), at),
        // Our own raider, out of touch.
        Fight::new(world, (OURS, ONE), [at[0], at[1] + 26]),
        // One at the core's own post, and one at the post nothing joins.
        Fight::new(world, (OURS, ONE), [at[0] - OFF, at[1] + 3]),
        Fight::new(world, (OURS, ONE), [at[0], at[1] - OFF + 3]),
    ];
    while now(&runner) < 40 || now(&runner) % ROUND_TICKS != 5 {
        fight(
            &mut runner,
            &mut fights,
            &[(scout, out)],
            1,
            &mut Vec::new(),
        );
    }
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    let ears = &save.ears;
    for (what, file) in [
        ("a group", &ears.groups),
        ("a unit", &ears.units),
        ("a seat", &ears.seats),
    ] {
        assert!(!file.is_empty(), "{what} holds none");
    }
    assert!(!ears.board.is_empty());
    for (whose, file) in [
        ("a group's", &ears.fired_groups),
        ("a unit's", &ears.fired_units),
        ("a seat's", &ears.fired_seats),
    ] {
        assert!(!file.is_empty(), "{whose} guns fired from nowhere");
    }
    (runner, save, fights)
}

type Change = fn(&mut Snapshot);

#[test]
fn what_was_heard_round_trips_and_is_hashed() {
    let (mut runner, save, _) = a_full_save();
    let mut back = resumed(&save);
    let hash = runner.world().state_hash();
    assert_eq!(back.world().state_hash(), hash);
    let again = Snapshot::capture(back.world()).expect("between ticks");
    assert_eq!(again, save, "saved again as it was");
    let moved: [(&str, Change); 19] = [
        ("what was handed to a unit", |s| {
            let row = &mut s.ears.units[0].2[0];
            row.11 = !row.11;
        }),
        ("the next number", |s| s.ears.next += 1),
        ("a noise's first", |s| s.ears.board[0].2 -= 1),
        ("a noise's last", |s| s.ears.board[0].3 = s.tick),
        ("a group's row", |s| s.ears.groups[0].2[0].7 -= 1),
        ("a unit's row", |s| s.ears.units[0].2[0].7 -= 1),
        ("a seat's row", |s| s.ears.seats[0].2[0].7 -= 1),
        ("a patch", |s| s.ears.groups[0].2[0].4 = [u64::MAX; 4]),
        ("a strength", |s| {
            let strength = &mut s.ears.groups[0].2[0].5;
            *strength = if *strength == 1 { 2 } else { 1 };
        }),
        ("a first tick", |s| s.ears.groups[0].2[0].6 -= 1),
        ("when it was told", |s| s.ears.groups[0].2[0].8 = s.tick),
        ("what a unit fired", |s| s.ears.fired_units[0].2[0].1 -= 1),
        ("what a group fired", |s| s.ears.fired_groups[0].2[0].1 -= 1),
        ("what a seat fired", |s| s.ears.fired_seats[0].2[0].1 -= 1),
        ("a square fired from", |s| {
            let row = s.ears.fired_units[0].2.last_mut().expect("a square");
            row.0 += 1;
        }),
        ("a noise's number", |s| {
            s.ears.board.last_mut().expect("a noise").1 = s.ears.next;
            s.ears.next += 1;
        }),
        ("whom a noise was said to", |s| s.ears.board[0].4 ^= 1),
        ("a row's square", |s| {
            s.ears.board.clear();
            s.ears.units.clear();
            s.ears.seats.clear();
            s.ears.groups.truncate(1);
            let row = &mut s.ears.groups[0].2[0];
            row.4 = [u64::MAX; 4];
            row.1 ^= 1;
        }),
        ("a tight row said", |s| {
            let row = &mut s.ears.seats[0].2[0];
            row.4 = [0; 4];
            row.4[usize::from(row.1 >> 6)] = 1 << (row.1 & 63);
            row.9 = !row.9;
        }),
    ];
    for (what, change) in moved {
        let mut other = save.clone();
        change(&mut other);
        let other = resumed(&other);
        assert_ne!(other.world().state_hash(), hash, "{what} is hashed");
    }
    for _ in 0..60 {
        play(&mut runner, 1, &mut Vec::new());
        play(&mut back, 1, &mut Vec::new());
        assert_eq!(runner.world().state_hash(), back.world().state_hash());
    }
}

/// Must-trip: what no run writes is refused.
#[test]
fn a_restore_refuses_hearings_no_run_writes() {
    let (_, save, _) = a_full_save();
    let broken: [(&str, Change); 31] = [
        ("a group handed its own", |s| {
            s.ears.groups[0].2[0].11 = true;
        }),
        ("a seat handed its own", |s| s.ears.seats[0].2[0].11 = true),
        ("a square twice", |s| {
            let row = s.ears.board[0];
            s.ears.board.push(row);
        }),
        ("a noise that ends before it begins", |s| {
            s.ears.board[0].2 = s.ears.board[0].3 + 1;
        }),
        ("a noise to come", |s| s.ears.board[0].3 = s.tick + 1),
        ("a number not yet given", |s| {
            s.ears.board[0].1 = s.ears.next;
        }),
        ("a row of a number not yet given", |s| {
            s.ears.groups[0].2[0].0 = s.ears.next;
        }),
        ("a row's square off its patch", |s| {
            s.ears.groups[0].2[0].4 = [0; 4];
        }),
        ("another maker", |s| s.ears.groups[0].2[0].2 = 2),
        ("another sound", |s| s.ears.groups[0].2[0].3 = 0),
        ("another strength", |s| s.ears.groups[0].2[0].5 = 4),
        ("a hearing that ends before it begins", |s| {
            s.ears.groups[0].2[0].6 = s.ears.groups[0].2[0].7 + 1;
        }),
        ("a hearing to come", |s| {
            s.ears.groups[0].2[0].7 = s.tick + 1;
        }),
        ("told before it was heard", |s| s.ears.groups[0].2[0].8 = 0),
        ("told in a time to come", |s| {
            s.ears.groups[0].2[0].8 = s.tick + 1;
        }),
        ("a group told aloud", |s| s.ears.groups[0].2[0].9 = true),
        ("a loose patch told aloud", |s| {
            let row = &mut s.ears.seats[0].2[0];
            (row.4, row.9) = ([u64::MAX; 4], true);
        }),
        ("one noise twice", |s| {
            let row = s.ears.groups[0].2[0];
            s.ears.groups[0].2.push(row);
        }),
        ("one noise from two squares", |s| {
            let row = &mut s.ears.groups[0].2[0];
            row.4 = [u64::MAX; 4];
            row.1 ^= 1;
        }),
        ("a group's block for another Stake", |s| {
            s.ears.groups[0].1 += 1;
        }),
        ("a block past the table", |s| s.ears.units[0].0 = 1_000_000),
        ("an empty block", |s| s.ears.units[0].2.clear()),
        ("a block twice", |s| {
            let block = s.ears.seats[0].clone();
            s.ears.seats.push(block);
        }),
        ("past a unit's room", |s| {
            s.ears.next = 1_000;
            let row = s.ears.units[0].2[0];
            s.ears.units[0].2 = (100..117)
                .map(|n| {
                    let mut row = row;
                    row.0 = n;
                    row
                })
                .collect();
        }),
        ("a square fired from twice", |s| {
            let row = s.ears.fired_units[0].2[0];
            s.ears.fired_units[0].2.push(row);
        }),
        ("a shot to come", |s| {
            s.ears.fired_units[0].2[0].1 = s.tick + 1;
        }),
        ("a shot with no stretch", |s| {
            s.ears.fired_units[0].2[0].2 = 0;
        }),
        ("a shot before the match", |s| {
            s.ears.fired_units[0].2[0].2 = u64::MAX;
        }),
        ("said to a seat there is not", |s| {
            s.ears.board[0].4 = 1 << 63;
        }),
        ("more numbers than squares and ticks", |s| {
            s.ears.next = u32::MAX;
        }),
        ("fired for nobody", |s| s.ears.fired_units[0].1 += 1_000),
    ];
    for (what, change) in broken {
        let mut other = save.clone();
        change(&mut other);
        let error = other.restore_into(&mut world()).expect_err(what);
        assert!(
            matches!(error, SnapshotError::OutOfRange(_)),
            "{what}: {error:?}"
        );
    }
}

#[test]
fn a_patchs_middle_is_a_square_of_it() {
    let ring: Patch = [0_u8, 1, 2, 16, 18, 32, 33, 34]
        .into_iter()
        .fold(Patch::EMPTY, |patch, raw| {
            patch.joined(Patch::only(Square::from_raw(raw)))
        });
    // The middle itself, 17, is not of it: the nearest, and the lowest of four.
    assert_eq!(ring.middle(), Some(Square::from_raw(1)));
    assert_eq!(Patch::EMPTY.middle(), None);
    assert_eq!(ring.squares().count(), 8);
    assert_eq!(
        ring.without(Square::from_raw(17))
            .without(Square::from_raw(0))
            .count(),
        7
    );
}
