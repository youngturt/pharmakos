// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a scout goes for the guns that were heard (M8's `ears2`;
//! `docs/design/sensing.md`, section 3.6): a tight patch draws one scout, a broad one
//! only orders the ground due a scan, nobody goes back and forth, and with nothing
//! heard nothing changes.
//!
//! What was heard is written into a save ([`heard`]), so each test says which squares
//! and when; `tests/ears.rs` holds how a gun gets there.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::air::{Patch, Square};
use pharmakos_sim::attack::{Aim, AttackSettings, Phase};
use pharmakos_sim::ears::{Heard, HeardRow, ROUND_TICKS};
use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::survey::{REFRESH_INTERVAL, cell_of};
use pharmakos_sim::tables::{
    AreaKind, BeaconId, ColumnBox, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::world::{World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_C0DE_0001;
const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);
/// A Push long enough for every walk here.
const LONG: i32 = 600_000;
const FREE_FIRE: u8 = 3;

fn world(push_ms: i32) -> World {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: RulesTable::load(&path).unwrap_or_else(|error| panic!("the rules: {error}")),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![push_ms],
            round_limit: 1,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn pushing(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    runner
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

/// Two decisions' worth of ticks: whoever is to be sent is sent.
const SENT: u32 = 12;

fn now(runner: &Runner) -> u32 {
    runner.world().tick().raw()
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

fn stake(world: &mut World, of: SeatId, at: [i32; 2], kind: MandateKind) -> BeaconId {
    let at = on(world, at);
    let id = world
        .place_beacon_directly(of, at, kind, PRIORITY_NORMAL)
        .expect("a Stake");
    if kind == MandateKind::Survey {
        world.set_scouts(id, 0);
    }
    id
}

fn scout(world: &mut World, post: BeaconId) -> UnitId {
    let row = world.beacons().row_of(post).expect("a Stake").index();
    let at = world.beacons().positions()[row];
    world
        .field_unit(OURS, post, UnitKind::Scout, at)
        .expect("a scout")
}

fn all_explored(world: &mut World) {
    let [width, depth, _] = world.voxels().size();
    let cells: std::collections::BTreeSet<u32> = (0..width)
        .step_by(8)
        .flat_map(|x| (0..depth).step_by(8).map(move |y| [x, y]))
        .filter_map(|at| cell_of(at.map(|side| i32::try_from(side).expect("a column"))))
        .collect();
    for cell in cells {
        world.mark_explored_directly(OURS, cell);
    }
}

fn row_of(world: &World, unit: UnitId) -> usize {
    world.units().row_of(unit).expect("alive").index()
}

fn place(world: &World, unit: UnitId) -> [Fx; 3] {
    world.units().positions()[row_of(world, unit)]
}

fn going(world: &World, unit: UnitId) -> [i32; 2] {
    column(world.units().destinations()[row_of(world, unit)])
}

fn put(runner: &mut Runner, unit: UnitId, at: [i32; 2]) {
    let at = on(runner.world(), at);
    assert!(runner.world_mut().place_unit_directly(unit, at), "put");
}

fn square_at(world: &World, [x, y]: [i32; 2]) -> Square {
    let [x, y] = [x, y].map(|side| i16::try_from(side).expect("a column"));
    world.rules().squares().square_at(x, y).expect("on the map")
}

fn middle(world: &World, square: Square) -> [i32; 2] {
    let (x, y) = world.rules().squares().middle(square);
    [x, y]
}

fn patch(squares: &[Square]) -> Patch {
    squares.iter().fold(Patch::EMPTY, |patch, square| {
        patch.joined(Patch::only(*square))
    })
}

/// The squares whose middles stand in the field, away from both cores and out of sight
/// of `from`, that a walk reaches, nearest `from` first.
fn squares_by(world: &World, from: [i32; 2]) -> Vec<Square> {
    let far = |[ax, ay]: [i32; 2], [bx, by]: [i32; 2]| (ax - bx).pow(2) + (ay - by).pow(2);
    let cores = [OURS, THEIRS].map(|seat| core_at(world, seat));
    let mut squares: Vec<(i32, u8)> = (0..=255)
        .map(|raw| (middle(world, Square::from_raw(raw)), raw))
        .filter(|(at, _)| {
            let node = world.surface().node_of(at[0], at[1]);
            node.is_some_and(|node| world.surface().walkable(node))
        })
        .filter(|(at, _)| cores.iter().all(|core| far(*core, *at) > 48 * 48))
        .map(|(at, raw)| (far(from, at), raw))
        .filter(|(off, _)| *off > 32 * 32)
        .collect();
    squares.sort_unstable();
    squares
        .into_iter()
        .map(|(_, raw)| Square::from_raw(raw))
        .collect()
}

/// Who heard.
#[derive(Clone, Copy)]
enum Who {
    /// The group of this Stake, which leads it.
    Group(BeaconId),
    Unit(UnitId),
}

/// A noise: its number, the squares it may have come from, and the ticks before now of
/// its first and last shot.
type Noise = (u32, Patch, u32, u32);

/// The match gone on, with `who` having heard `noises` and nothing else.
fn heard(runner: &Runner, who: Who, noises: &[Noise]) -> Runner {
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let tick = save.tick;
    let world = runner.world();
    let rows: Vec<HeardRow> = noises
        .iter()
        .map(|(noise, patch, first, last)| {
            let source = patch.squares().next().expect("a square").raw();
            let (first, last) = (tick - first, tick - last);
            let words = patch.words();
            (
                *noise, source, 1, 1, words, 1, first, last, last, false, [0; 4], false,
            )
        })
        .collect();
    save.ears.next = 100;
    let (file, row, key) = match who {
        Who::Group(stake) => {
            let row = world.beacons().row_of(stake).expect("a Stake").index();
            (&mut save.ears.groups, row, stake.raw())
        }
        Who::Unit(unit) => (&mut save.ears.units, row_of(world, unit), unit.raw()),
    };
    let row = u32::try_from(row).expect("a row");
    file.retain(|(at, _, _)| *at != row);
    file.push((row, key, rows));
    file.sort_unstable_by_key(|(at, _, _)| *at);
    resumed(&save)
}

fn resumed(save: &Snapshot) -> Runner {
    let push = save.match_segment_lengths_ms[0];
    let mut runner = Runner::new(world(push)).unwrap_or_else(|error| panic!("{error}"));
    runner
        .restore(save)
        .unwrap_or_else(|error| panic!("the save restores: {error}"));
    runner.clear_events();
    runner
}

/// One post in the field that is told of nowhere to scan, and `scouts` at it.
fn post_with(scouts: usize) -> (Runner, BeaconId, Vec<UnitId>) {
    let mut world = world(LONG);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    let scouts = (0..scouts).map(|_| scout(&mut world, post)).collect();
    let mut runner = pushing(world);
    play(&mut runner, 100);
    (runner, post, scouts)
}

fn near(world: &World) -> Vec<Square> {
    squares_by(world, field(world))
}

fn is_out_to(runner: &Runner, unit: UnitId, squares: Patch) -> bool {
    let to = going(runner.world(), unit);
    let world = runner.world();
    squares.squares().any(|square| middle(world, square) == to)
}

/// What `unit` and the group of `post` know was heard.
fn known(runner: &Runner, post: BeaconId, unit: UnitId) -> Vec<Heard> {
    let world = runner.world();
    let rows = world
        .beacon_heard(post)
        .iter()
        .chain(world.unit_heard(unit));
    rows.copied().collect()
}

/// Play until `unit` knows it has looked at the whole of a patch, and answer
/// how many squares it set out for.
fn look_through(runner: &mut Runner, post: BeaconId, unit: UnitId) -> usize {
    let mut legs: Vec<[i32; 2]> = Vec::new();
    for _ in 0..4_000 {
        play(runner, 1);
        let to = going(runner.world(), unit);
        let rows = known(runner, post, unit);
        if rows.iter().any(|row| row.unlooked().is_empty()) {
            return legs.len();
        }
        if rows.iter().any(|row| is_out_to(runner, unit, row.patch)) && legs.last() != Some(&to) {
            legs.push(to);
        }
    }
    panic!("it never finished: {legs:?}");
}

#[test]
fn a_scout_goes_to_a_tight_patch() {
    let (runner, post, scouts) = post_with(1);
    let there = near(runner.world())[4];
    let mut runner = heard(&runner, Who::Group(post), &[(7, Patch::only(there), 20, 0)]);
    play(&mut runner, SENT);
    assert_eq!(
        going(runner.world(), scouts[0]),
        middle(runner.world(), there)
    );
    look_through(&mut runner, post, scouts[0]);
    // It saw the place, from as near as its eyes needed.
    let at = place(runner.world(), scouts[0]);
    let to = on(runner.world(), middle(runner.world(), there));
    assert!(Sq::between(at, to) <= Sq::of_radius(Fx::from_voxels(28)));
    // And its Stake knows it once it is back beside it.
    let home = field(runner.world());
    for _ in 0..40 {
        put(&mut runner, scouts[0], home);
        play(&mut runner, 1);
    }
    let kept = runner.world().beacon_heard(post);
    assert!(kept.iter().all(|row| row.unlooked().is_empty()), "{kept:?}");
    assert_eq!(kept.len(), 1);
}

#[test]
fn the_freshest_is_looked_at_first() {
    let (runner, post, scouts) = post_with(1);
    let squares = near(runner.world());
    let noises = [
        (7, Patch::only(squares[0]), 90, 80),
        (8, Patch::only(squares[9]), 90, 10),
    ];
    let mut runner = heard(&runner, Who::Group(post), &noises);
    play(&mut runner, SENT);
    assert!(is_out_to(&runner, scouts[0], noises[1].1));
}

#[test]
fn a_broad_patch_sends_nobody_and_orders_the_due_cells() {
    let (runner, post, scouts) = post_with(1);
    let tight = runner.world().rules().sensing().ear_tight_squares.get();
    let mut squares = near(runner.world());
    squares.truncate(usize::try_from(tight).expect("a count") + 1);
    let broad = patch(&squares);
    let idle = going(runner.world(), scouts[0]);
    let mut loose = heard(&runner, Who::Group(post), &[(7, broad, 20, 0)]);
    play(&mut loose, 200);
    assert_eq!(going(loose.world(), scouts[0]), idle, "it sends nobody");
    squares.pop();
    let mut one = heard(&runner, Who::Group(post), &[(7, patch(&squares), 20, 0)]);
    play(&mut one, SENT);
    assert!(
        is_out_to(&one, scouts[0], patch(&squares)),
        "a tight one does"
    );

    // Every cell due again: the nearest, and with a broad patch the nearest in it.
    let mut world = world(LONG);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_about(&mut world, post, at);
    all_explored(&mut world);
    let scouts = [scout(&mut world, post)];
    let mut runner = pushing(world);
    let window = runner
        .world()
        .rules()
        .attack()
        .reach_memory
        .to_ticks_floor();
    let wait = window - now(&runner) - 1;
    play(&mut runner, wait);
    let far: Vec<Square> = near(runner.world()).into_iter().skip(20).take(7).collect();
    let far = patch(&far);
    let mut without = heard(&runner, Who::Group(post), &[(7, far, 900, 899)]);
    without = {
        let mut save = Snapshot::capture(without.world()).expect("between ticks");
        save.ears.groups.clear();
        resumed(&save)
    };
    let mut with = heard(&runner, Who::Group(post), &[(7, far, 20, 0)]);
    let square_of_leg = |runner: &Runner| {
        let to = going(runner.world(), scouts[0]);
        square_at(runner.world(), to)
    };
    play(&mut without, SENT);
    play(&mut with, SENT);
    assert!(
        !far.holds(square_of_leg(&without)),
        "the nearest is another"
    );
    assert!(far.holds(square_of_leg(&with)), "in the patch first");
}

#[test]
fn one_scout_for_one_patch_across_the_group() {
    let mut world = world(LONG);
    let [x, y] = field(&world);
    let posts = [[x, y - 6], [x, y + 6]].map(|at| stake(&mut world, OURS, at, MandateKind::Survey));
    assert!(world.lay_cable_directly(OURS, posts[0], posts[1]), "laid");
    all_explored(&mut world);
    let scouts = posts.map(|post| scout(&mut world, post));
    let mut runner = pushing(world);
    play(&mut runner, 40);
    let squares = near(runner.world());
    let there = patch(&squares[4..6]);
    // The group's rows are kept under the one that leads it.
    let lead = |runner: &Runner| {
        posts
            .into_iter()
            .find(|post| {
                let trial = std::panic::catch_unwind(|| {
                    heard(runner, Who::Group(*post), &[(7, there, 20, 0)])
                });
                trial.is_ok_and(|trial| {
                    posts
                        .iter()
                        .all(|post| trial.world().beacon_heard(*post).len() == 1)
                })
            })
            .expect("one leads")
    };
    let lead = lead(&runner);
    let out = |runner: &Runner| {
        scouts
            .iter()
            .filter(|scout| is_out_to(runner, **scout, there))
            .count()
    };
    let mut one = heard(&runner, Who::Group(lead), &[(7, there, 20, 0)]);
    let mut two = heard(
        &runner,
        Who::Group(lead),
        &[(7, there, 20, 0), (8, there, 20, 0)],
    );
    for _ in 0..200 {
        for runner in [&mut one, &mut two] {
            play(runner, 1);
            assert!(out(runner) <= 1, "one scout, for one noise or for two");
        }
    }
    assert_eq!((out(&one), out(&two)), (1, 1));
}

#[test]
fn unexplored_ground_keeps_its_scouts() {
    let sent = |explored: bool| {
        let mut world = world(LONG);
        let at = field(&world);
        let post = stake(&mut world, OURS, at, MandateKind::Survey);
        all_about(&mut world, post, at);
        if explored {
            all_explored(&mut world);
        }
        let scouts = [0; 3].map(|_| scout(&mut world, post));
        let mut runner = pushing(world);
        play(&mut runner, 1);
        let squares = near(runner.world());
        let places = patch(&[squares[3], squares[8], squares[14]]);
        let noises = [
            (7, Patch::only(squares[3]), 1, 0),
            (8, Patch::only(squares[8]), 1, 0),
            (9, Patch::only(squares[14]), 1, 0),
        ];
        let mut runner = heard(&runner, Who::Group(post), &noises);
        play(&mut runner, 5);
        scouts
            .iter()
            .filter(|scout| is_out_to(&runner, **scout, places))
            .count()
    };
    assert_eq!(sent(false), 1, "the others explore");
    assert_eq!(sent(true), 3, "with none left, each takes one");
}

/// `post` scans the columns from `low` to `high`.
fn probe(world: &mut World, post: BeaconId, low: [i32; 2], high: [i32; 2]) {
    let corner = |at: [i32; 2]| at.map(|side| i16::try_from(side).expect("a column"));
    let area = ColumnBox::new(corner(low), corner(high)).expect("the right way out");
    let by = on(world, low);
    world
        .add_area(post, AreaKind::Probe, by, area)
        .expect("it fits");
}

/// `post` scans the ground about `at`, 90 columns to every side.
fn all_about(world: &mut World, post: BeaconId, [x, y]: [i32; 2]) {
    let [width, depth, _] = world
        .voxels()
        .size()
        .map(|side| i32::try_from(side).expect("a side"));
    let low = [(x - 90).max(0), (y - 90).max(0)];
    let high = [(x + 90).min(width - 1), (y + 90).min(depth - 1)];
    probe(world, post, low, high);
}

#[test]
fn a_scout_outside_its_probe_areas_finishes_a_patch() {
    let mut world = world(LONG);
    let [x, y] = field(&world);
    let post = stake(&mut world, OURS, [x, y], MandateKind::Survey);
    probe(&mut world, post, [x + 4, y - 2], [x + 40, y + 2]);
    let unit = scout(&mut world, post);
    let mut runner = pushing(world);
    play(&mut runner, 1);
    let off: Vec<Square> = near(runner.world())
        .into_iter()
        .filter(|square| (middle(runner.world(), *square)[1] - y).abs() > 40)
        .collect();
    // Two that no one place sees.
    let [ax, ay] = middle(runner.world(), off[0]);
    let other = off
        .iter()
        .find(|square| {
            let [bx, by] = middle(runner.world(), **square);
            (ax - bx).pow(2) + (ay - by).pow(2) > 60 * 60
        })
        .expect("one far from it");
    let there = patch(&[off[0], *other]);
    let mut runner = heard(&runner, Who::Group(post), &[(7, there, 1, 0)]);
    play(&mut runner, 5);
    assert!(is_out_to(&runner, unit, there), "it leaves its patrol");
    assert_eq!(look_through(&mut runner, post, unit), 2, "both, in turn");
    play(&mut runner, SENT);
    assert!(!is_out_to(&runner, unit, there), "and is done with it");
}

#[test]
fn a_scout_does_not_go_back_while_the_guns_go_on() {
    let (runner, post, scouts) = post_with(1);
    let there = Patch::only(near(runner.world())[4]);
    let mut runner = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
    look_through(&mut runner, post, scouts[0]);
    play(&mut runner, SENT);
    for _ in 0..40 {
        // It is heard firing still, by the scout itself.
        let mut save = Snapshot::capture(runner.world()).expect("between ticks");
        let tick = save.tick;
        for (_, _, rows) in &mut save.ears.units {
            for row in rows {
                row.7 = tick;
            }
        }
        runner = resumed(&save);
        for _ in 0..5 {
            play(&mut runner, 1);
            assert!(!is_out_to(&runner, scouts[0], there), "it does not go back");
        }
    }
}

#[test]
fn it_goes_again_for_a_new_minute() {
    let (runner, post, scouts) = post_with(1);
    let there = Patch::only(near(runner.world())[4]);
    let mut runner = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
    look_through(&mut runner, post, scouts[0]);
    let home = field(runner.world());
    for _ in 0..40 {
        put(&mut runner, scouts[0], home);
        play(&mut runner, 1);
    }
    play(&mut runner, 200);
    assert!(!is_out_to(&runner, scouts[0], there));
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let tick = save.tick;
    let row = &mut save.ears.groups[0].2;
    let mut again = row[0];
    (again.0, again.6, again.7, again.8, again.10) = (8, tick, tick, tick, [0; 4]);
    row.push(again);
    let mut runner = resumed(&save);
    play(&mut runner, SENT);
    assert!(is_out_to(&runner, scouts[0], there), "a new noise is new");
}

/// A post whose scout has seen a Sentry of theirs at `gun`, and is back. The Sentry's
/// place is remembered.
fn knows_of_a_gun(gun: impl Fn(&World) -> [i32; 2]) -> (Runner, BeaconId, UnitId) {
    let mut world = world(LONG);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_explored(&mut world);
    let unit = scout(&mut world, post);
    let [gx, gy] = gun(&world);
    let row = world.beacons().row_of_ordinal(THEIRS, 0).expect("a core");
    let core = BeaconId::new(world.beacons().ids()[row]);
    let spot = on(&world, [gx, gy]);
    let sentry = world
        .raise_structure(THEIRS, core, StructureKind::Sentry, spot)
        .expect("a Sentry");
    let mut runner = pushing(world);
    let asset = pharmakos_sim::knowledge::AssetId::of_structure(sentry).expect("an asset");
    let holds = |runner: &Runner| runner.world().picture_holds(post, asset.raw()).is_some();
    for off in [26, 24, 22, 20, 18, 16, 14, 12] {
        for [dx, dy] in [[0, 1], [0, -1], [1, 0], [-1, 0]] {
            put(&mut runner, unit, [gx + off * dx, gy + off * dy]);
            play(&mut runner, 1);
            put(&mut runner, unit, at);
            play(&mut runner, 30);
            if holds(&runner) {
                assert!(runner.world().units().row_of(unit).is_ok(), "it lives");
                return (runner, post, unit);
            }
        }
    }
    panic!("it never saw the gun");
}

#[test]
fn it_never_walks_under_a_known_gun_to_look() {
    let chosen = |world: &World| near(world)[12];
    // The gun stands a little past the square: the square itself is under it.
    let (runner, post, unit) = knows_of_a_gun(|world| {
        let [x, y] = middle(world, chosen(world));
        [x + 3, y]
    });
    let there = Patch::only(chosen(runner.world()));
    let mut under = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
    for _ in 0..200 {
        play(&mut under, 1);
        assert!(!is_out_to(&under, unit, there), "the square is under it");
    }
    // The gun stands on the way: whatever way is served, none of it is under the gun.
    let (runner, post, unit) = knows_of_a_gun(|world| {
        let ([ax, ay], [bx, by]) = (field(world), middle(world, chosen(world)));
        [i32::midpoint(ax, bx), i32::midpoint(ay, by)]
    });
    let gun = {
        let structures = runner.world().structures();
        structures.positions()[structures.positions().len() - 1]
    };
    let weapon = runner
        .world()
        .rules()
        .structure(StructureKind::Sentry)
        .and_then(|row| row.weapon)
        .expect("a gun");
    let reach = Sq::of_radius(weapon.range());
    let mut walked = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
    for _ in 0..1_500 {
        play(&mut walked, 1);
        if is_out_to(&walked, unit, there) {
            let at = place(walked.world(), unit);
            assert!(Sq::between(at, gun) > reach, "it walks under the gun");
        }
    }
    // One that no gun is on the way to it does go to, off to the other side.
    let ([ax, ay], [gx, gy]) = (field(runner.world()), column(gun));
    let clear = near(runner.world())
        .into_iter()
        .find(|square| {
            let [x, y] = middle(runner.world(), *square);
            (x - ax) * (gx - ax) + (y - ay) * (gy - ay) < 0
        })
        .expect("a square behind");
    let clear = Patch::only(clear);
    let mut other = heard(&runner, Who::Group(post), &[(7, clear, 20, 0)]);
    play(&mut other, SENT);
    assert!(is_out_to(&other, unit, clear));
}

#[test]
fn a_scout_turned_back_by_a_gun_does_not_go_again() {
    let (runner, post, scouts) = post_with(1);
    let unit = scouts[0];
    let there = near(runner.world())[30];
    let to = middle(runner.world(), there);
    let there = Patch::only(there);
    let mut runner = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
    play(&mut runner, SENT);
    assert!(is_out_to(&runner, unit, there), "it sets out");
    // The gun that was heard is where it was heard, and nobody knows of it. It is off
    // the middle, which the second look a sighting gets goes to as well.
    let row = runner.world().beacons().row_of_ordinal(THEIRS, 0);
    let core = BeaconId::new(runner.world().beacons().ids()[row.expect("a core")]);
    let spot = on(runner.world(), [to[0] + 3, to[1]]);
    runner
        .world_mut()
        .raise_structure(THEIRS, core, StructureKind::Sentry, spot)
        .expect("a Sentry");
    let (mut out, mut turns) = (true, 0);
    for _ in 0..3_000 {
        play(&mut runner, 1);
        if runner.world().units().row_of(unit).is_err() {
            break;
        }
        let goes = is_out_to(&runner, unit, there);
        turns += u32::from(goes != out);
        out = goes;
    }
    assert_eq!((out, turns), (false, 1), "it turns back once and for all");
}

#[test]
fn it_is_home_by_the_lull() {
    let trip = |push_ms: i32| {
        let mut world = world(push_ms);
        let at = field(&world);
        let post = stake(&mut world, OURS, at, MandateKind::Survey);
        all_explored(&mut world);
        let unit = scout(&mut world, post);
        let mut runner = pushing(world);
        play(&mut runner, 20);
        let there = Patch::only(near(runner.world())[12]);
        let mut runner = heard(&runner, Who::Group(post), &[(7, there, 10, 0)]);
        let end = pharmakos_sim::math::quantity::Ms::new(push_ms).to_ticks_floor();
        let mut went = false;
        let mut looked = false;
        while now(&runner) + 1 < end {
            play(&mut runner, 1);
            went |= is_out_to(&runner, unit, there);
            let kept = runner.world().beacon_heard(post);
            looked |= kept.iter().any(|row| row.unlooked().is_empty());
        }
        (went, looked)
    };
    assert_eq!(trip(20_000), (false, false), "no time for it: it stays");
    let mut went = false;
    for push in (30_000..=150_000).step_by(20_000) {
        let (goes, home) = trip(push);
        assert_eq!(goes, home, "in {push} ms: one that goes is back to tell");
        assert!(goes || !went, "and more time never keeps it");
        went = goes;
    }
    assert!(went, "with time enough it goes");
}

#[test]
fn a_group_does_not_look_at_its_own_raid() {
    let mut world = world(LONG);
    let [x, y] = field(&world);
    let post = stake(&mut world, OURS, [x, y - 6], MandateKind::Survey);
    let raiders = stake(&mut world, OURS, [x, y + 6], MandateKind::Attack);
    assert!(world.lay_cable_directly(OURS, post, raiders), "laid");
    all_explored(&mut world);
    let unit = scout(&mut world, post);
    let squares = near(&world);
    let aim = squares[10];
    let [ax, ay] = middle(&world, aim);
    let side = |at: i32| i16::try_from(at).expect("a voxel");
    let target = on(&world, [ax, ay]);
    let settings = AttackSettings {
        aim: Aim::Voxel([side(ax), side(ay), side(target[2].floor_voxels())]),
        force_size: Some(1),
        waves: 1,
        ..AttackSettings::default()
    };
    assert!(world.set_attack(raiders, settings, &[]), "an Attack row");
    let common = Common {
        roe: FREE_FIRE,
        retreat_hp_pct: 0,
    };
    world.set_common(raiders, common);
    let gather = on(&world, [x, y + 6]);
    world
        .field_unit(OURS, raiders, UnitKind::Raider, gather)
        .expect("a raider");
    let quiet = pushing(world.clone());
    let mut runner = pushing(world);
    for _ in 0..200 {
        play(&mut runner, 1);
        if runner.world().attack().rows()[0].phase == Phase::Launched {
            break;
        }
    }
    assert_eq!(runner.world().attack().rows()[0].phase, Phase::Launched);
    drop(quiet);
    // Off the way: on the far side of the post from what the raid is after.
    let off = squares
        .iter()
        .find(|square| {
            let [bx, by] = middle(runner.world(), **square);
            (bx - x) * (ax - x) + (by - y) * (ay - y) < -40 * 40
        })
        .copied()
        .expect("a square behind");
    let sent = |square: Square| {
        let there = Patch::only(square);
        // Whichever of the two leads the group holds what it heard.
        [post, raiders].iter().any(|lead| {
            let mut trial = heard(&runner, Who::Group(*lead), &[(7, there, 1, 0)]);
            play(&mut trial, 6);
            is_out_to(&trial, unit, there)
        })
    };
    assert!(!sent(aim), "that is our own raid");
    assert!(sent(off), "a fight away from it still draws a scout");
}

#[test]
fn a_scout_out_of_touch_does_not_know_what_its_stake_heard() {
    let (mut runner, post, scouts) = post_with(1);
    let squares = near(runner.world());
    let away = middle(runner.world(), squares[30]);
    let there = Patch::only(squares[4]);
    put(&mut runner, scouts[0], away);
    play(&mut runner, 10);
    let mut stakes = heard(&runner, Who::Group(post), &[(7, there, 5, 0)]);
    put(&mut stakes, scouts[0], away);
    play(&mut stakes, 8);
    assert!(!is_out_to(&stakes, scouts[0], there), "nobody told it");
    let mut own = heard(&runner, Who::Unit(scouts[0]), &[(7, there, 5, 0)]);
    put(&mut own, scouts[0], away);
    play(&mut own, 8);
    assert!(is_out_to(&own, scouts[0], there), "what it heard itself");
}

#[test]
fn a_scout_does_not_go_to_guns_it_heard_while_it_was_hit() {
    let (mut runner, post, scouts) = post_with(1);
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    save.unit_attacked_at[row_of(runner.world(), scouts[0])] = save.tick;
    runner = resumed(&save);
    play(&mut runner, 200);
    let there = Patch::only(near(runner.world())[4]);
    let mut then = heard(&runner, Who::Group(post), &[(7, there, 200, 150)]);
    play(&mut then, SENT);
    assert!(!is_out_to(&then, scouts[0], there), "it was hit then");
    const { assert!(ROUND_TICKS < 100) };
    let mut since = heard(&runner, Who::Group(post), &[(7, there, 50, 0)]);
    play(&mut since, SENT);
    assert!(is_out_to(&since, scouts[0], there), "that was since");
}

/// A match with a scout out to look and a square looked at, and its save.
fn a_look_under_way() -> (Runner, Snapshot) {
    let (runner, post, _) = post_with(1);
    let squares = near(runner.world());
    let there = patch(&[squares[4], squares[40]]);
    let mut runner = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
    loop {
        play(&mut runner, 1);
        let save = Snapshot::capture(runner.world()).expect("between ticks");
        let looked = |rows: &[HeardRow]| rows.iter().any(|row| row.10 != [0; 4]);
        if !save.ears.claims.is_empty() && save.ears.units.iter().any(|b| looked(&b.2)) {
            return (runner, save);
        }
        assert!(now(&runner) < 3_000, "it never looked");
    }
}

type Change = fn(&mut Snapshot);

#[test]
fn what_was_looked_at_round_trips_and_is_hashed() {
    let (mut runner, save) = a_look_under_way();
    let bytes = save.to_bytes().expect("it is written");
    let read = Snapshot::from_bytes(&bytes).expect("it is read");
    let mut back = resumed(&read);
    let hash = runner.world().state_hash();
    assert_eq!(back.world().state_hash(), hash);
    let again = Snapshot::capture(back.world()).expect("between ticks");
    assert_eq!(again, save, "saved again as it was");
    let moved: [(&str, Change); 3] = [
        ("a square looked at", |s| s.ears.units[0].2[0].10 = [0; 4]),
        ("a group's square looked at", |s| {
            let row = &mut s.ears.groups[0].2[0];
            row.10 = row.4;
        }),
        ("who is out", |s| s.ears.claims.clear()),
    ];
    for (what, change) in moved {
        let mut other = save.clone();
        change(&mut other);
        assert_ne!(resumed(&other).world().state_hash(), hash, "{what}");
    }
    for _ in 0..200 {
        play(&mut runner, 1);
        play(&mut back, 1);
        assert_eq!(runner.world().state_hash(), back.world().state_hash());
    }
}

/// Must-trip: what no run writes is refused.
#[test]
fn a_restore_refuses_looks_no_run_writes() {
    let (_, save) = a_look_under_way();
    let broken: [(&str, Change); 6] = [
        ("a square looked at outside its patch", |s| {
            s.ears.units[0].2[0].10 = [u64::MAX; 4];
        }),
        ("out to a noise it knows nothing of", |s| {
            s.ears.claims[0].1 = 50;
        }),
        ("out to a noise nobody numbered", |s| {
            s.ears.claims[0].1 = s.ears.next;
        }),
        ("one scout out twice", |s| {
            let claim = s.ears.claims[0];
            s.ears.claims.push(claim);
        }),
        ("a row there is not", |s| s.ears.claims[0].0 = 1_000_000),
        ("a raider out to look", |s| {
            let row = usize::try_from(s.ears.claims[0].0).expect("a row");
            s.unit_kind[row] = UnitKind::Raider.id();
        }),
    ];
    for (what, change) in broken {
        let mut other = save.clone();
        change(&mut other);
        let error = other.restore_into(&mut world(LONG)).expect_err(what);
        assert!(
            matches!(error, SnapshotError::OutOfRange(_)),
            "{what}: {error:?}"
        );
    }
}

/// Every leg three scouts are sent on with nothing heard, over `ticks`: the tick, the
/// scout and the column, folded into one number, and how many there were.
fn legs(ticks: u32) -> (usize, u64) {
    let mut world = world(LONG);
    let [x, y] = field(&world);
    let post = stake(&mut world, OURS, [x, y], MandateKind::Survey);
    probe(&mut world, post, [x + 4, y - 2], [x + 40, y + 2]);
    let free = stake(&mut world, OURS, [x, y + 12], MandateKind::Survey);
    all_about(&mut world, free, [x, y]);
    let scouts = [post, free, free].map(|post| scout(&mut world, post));
    let mut runner = pushing(world);
    let mut last = [[0; 2]; 3];
    let (mut count, mut fold) = (0, 0xCBF2_9CE4_8422_2325_u64);
    for _ in 0..ticks {
        play(&mut runner, 1);
        for (scout, last) in scouts.iter().zip(&mut last) {
            if runner.world().units().row_of(*scout).is_err() {
                continue;
            }
            let to = going(runner.world(), *scout);
            if to == *last {
                continue;
            }
            *last = to;
            count += 1;
            let words = [now(&runner), scout.raw()].map(u64::from);
            let ends = to.map(|side| u64::from(side.unsigned_abs()));
            for word in words.into_iter().chain(ends) {
                fold = (fold ^ word).wrapping_mul(0x0000_0100_0000_01B3);
            }
        }
    }
    (count, fold)
}

/// Recorded on the tree before this lane: with nothing heard, every leg of three
/// scouts, through the ground never explored and into the ground due again, is the one
/// it was. A change of theirs that moves it says why.
const LEGS: (usize, u64) = (149, 14_531_598_366_060_040_630);

#[test]
fn with_nothing_heard_every_leg_is_the_same() {
    assert!(REFRESH_INTERVAL.to_ticks_ceil() < 5_000);
    assert_eq!(legs(5_000), LEGS);
}
