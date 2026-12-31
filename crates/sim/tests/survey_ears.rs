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
use pharmakos_sim::ears::{Heard, HeardRow, ROUND_TICKS, SearchRow, WayHomeRow};
use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::survey::{REFRESH_INTERVAL, cell_of};
use pharmakos_sim::tables::{
    AreaKind, BeaconId, ColumnBox, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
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

/// Whoever is to be sent is sent: a decision to ask, and four turns, two to find the
/// place and one each for the way home and the way there, of the two seats' each.
const SENT: u32 = 48;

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

/// The match gone on with no save between: a copy with all it holds, saved or not.
fn uncut(runner: &Runner) -> Runner {
    let mut on = Runner::new(runner.world().clone()).unwrap_or_else(|error| panic!("{error}"));
    on.clear_events();
    on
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
    // Which of six is the soonest is told over a few turns more.
    play(&mut one, 3 * SENT);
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
        // Two turns each, and a turn is every other decision.
        play(&mut runner, 3 * SENT);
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
    play(&mut runner, SENT);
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
    // It stands on the way there: the way served goes under it, and the scout stays.
    let halfway = |world: &World, aside: i32| {
        let ([ax, ay], [bx, by]) = (field(world), middle(world, chosen(world)));
        let (long, wide) = ((bx - ax).abs(), (by - ay).abs());
        let [x, y] = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        if long > wide {
            [x, y + aside]
        } else {
            [x + aside, y]
        }
    };
    let (runner, post, unit) = knows_of_a_gun(|world| halfway(world, 0));
    let mut under = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
    for _ in 0..200 {
        play(&mut under, 1);
        assert!(!is_out_to(&under, unit, there), "the way there is under it");
    }
    // It stands beside the way: the scout sets out, and is under it at no tick.
    let (runner, post, unit) = knows_of_a_gun(|world| halfway(world, 20));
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
    let mut sets_out = false;
    for _ in 0..1_500 {
        play(&mut walked, 1);
        if is_out_to(&walked, unit, there) {
            sets_out = true;
            let at = place(walked.world(), unit);
            assert!(Sq::between(at, gun) > reach, "it walks under the gun");
        }
    }
    assert!(sets_out, "the way there is clear of it");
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

/// A gun nobody knew of stands on the way, and the place itself is clear of it: the
/// scout sees it from its leg, and by the route it holds is done with the place.
#[test]
fn a_gun_on_the_route_it_holds_turns_a_scout_back() {
    let (runner, post, scouts) = post_with(1);
    let unit = scouts[0];
    let there = near(runner.world())[60];
    let to = middle(runner.world(), there);
    let mut runner = heard(&runner, Who::Group(post), &[(7, Patch::only(there), 20, 0)]);
    play(&mut runner, SENT);
    assert!(is_out_to(&runner, unit, Patch::only(there)), "it sets out");
    let [hx, hy] = column(place(runner.world(), unit));
    let half = [i32::midpoint(hx, to[0]), i32::midpoint(hy, to[1])];
    let row = runner.world().beacons().row_of_ordinal(THEIRS, 0);
    let core = BeaconId::new(runner.world().beacons().ids()[row.expect("a core")]);
    let spot = on(runner.world(), half);
    runner
        .world_mut()
        .raise_structure(THEIRS, core, StructureKind::Sentry, spot)
        .expect("a Sentry");
    let weapon = runner.world().rules().structure(StructureKind::Sentry);
    let weapon = weapon.and_then(|row| row.weapon).expect("a gun");
    let reach = Sq::of_radius(weapon.range());
    assert!(
        Sq::between(on(runner.world(), to), spot) > reach,
        "the place is clear of it"
    );
    let mut turned = false;
    for _ in 0..1_500 {
        play(&mut runner, 1);
        let at = place(runner.world(), unit);
        assert!(Sq::between(at, spot) > reach, "it walks under the gun");
        turned |= !is_out_to(&runner, unit, Patch::only(there));
        assert!(
            !turned || !is_out_to(&runner, unit, Patch::only(there)),
            "it turns back for good"
        );
    }
    assert!(turned, "it turns back");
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
    for push in (30_000..=90_000).step_by(2_000) {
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
            play(&mut trial, SENT);
            is_out_to(&trial, unit, there)
        })
    };
    assert!(!sent(aim), "that is our own raid");
    assert!(sent(off), "a fight away from it still draws a scout");
}

/// A Stake with one scout and ground never explored looks at one patch and scans one
/// cell, in turn; with none left, it goes from patch to patch.
#[test]
fn a_stakes_only_scout_scans_between_two_patches() {
    let trip = |explored: bool| {
        let mut world = world(LONG);
        let at = field(&world);
        let post = stake(&mut world, OURS, at, MandateKind::Survey);
        all_about(&mut world, post, at);
        if explored {
            all_explored(&mut world);
        }
        let unit = scout(&mut world, post);
        let mut runner = pushing(world);
        play(&mut runner, 1);
        let squares = near(runner.world());
        let noises: Vec<Noise> = [3, 20, 40, 60]
            .into_iter()
            .zip(7..)
            .map(|(at, noise)| (noise, Patch::only(squares[at]), 1, 0))
            .collect();
        let mut runner = heard(&runner, Who::Group(post), &noises);
        // How long it was out to nothing before each patch but the first.
        let mut waits: Vec<u32> = Vec::new();
        let (mut last, mut since) = (None, 0);
        for _ in 0..2_000 {
            play(&mut runner, 1);
            let noise = noises
                .iter()
                .find(|(_, patch, _, _)| is_out_to(&runner, unit, *patch))
                .map(|(noise, ..)| *noise);
            since += 1;
            if noise.is_some() {
                if last.is_some() && last != noise {
                    waits.push(since);
                }
                (last, since) = (noise, 0);
            }
        }
        waits
    };
    let waits = trip(false);
    assert!(!waits.is_empty(), "it looks at more than one");
    assert!(
        waits.iter().all(|wait| *wait > SENT),
        "a cell between any two: {waits:?}"
    );
    let waits = trip(true);
    assert!(
        !waits.is_empty() && waits.iter().all(|wait| *wait <= SENT),
        "from patch to patch: {waits:?}"
    );
}

/// Two groups had each sent a scout to one noise when a cable joined them. Once the
/// scouts stand where they are told so, the one of the higher row lets it go.
#[test]
fn two_groups_that_join_send_one_scout_between_them() {
    let mut world = world(LONG);
    let [x, y] = field(&world);
    let posts = [[x, y - 9], [x, y + 9]].map(|at| stake(&mut world, OURS, at, MandateKind::Survey));
    all_explored(&mut world);
    let scouts = posts.map(|post| scout(&mut world, post));
    let mut runner = pushing(world);
    play(&mut runner, 40);
    let there = Patch::only(near(runner.world())[70]);
    let noise = [(7, there, 20, 0)];
    let runner = heard(&runner, Who::Group(posts[0]), &noise);
    let mut runner = heard(&runner, Who::Group(posts[1]), &noise);
    let out = |runner: &Runner| scouts.map(|scout| is_out_to(runner, scout, there));
    play(&mut runner, SENT);
    assert_eq!(out(&runner), [true, true], "each knows of its own alone");
    while scouts
        .iter()
        .any(|scout| runner.world().unit_stands_at(*scout).is_some())
    {
        play(&mut runner, 1);
    }
    let laid = runner
        .world_mut()
        .lay_cable_directly(OURS, posts[0], posts[1]);
    assert!(laid, "laid");
    // Out in the field neither knows of the other.
    play(&mut runner, SENT);
    assert_eq!(out(&runner), [true, true], "nobody told them");
    for _ in 0..SENT {
        for (scout, at) in scouts.into_iter().zip([[x, y - 9], [x, y + 9]]) {
            put(&mut runner, scout, at);
        }
        play(&mut runner, 1);
    }
    let [first, second] = scouts.map(|scout| row_of(runner.world(), scout));
    assert!(first < second);
    play(&mut runner, SENT);
    for _ in 0..200 {
        assert_eq!(out(&runner), [true, false], "the lower row goes");
        play(&mut runner, 1);
    }
}

/// So too where both are still at their Stakes as the groups join: the one of the
/// higher row lets it go before it leaves.
#[test]
fn a_scout_just_sent_leaves_it_to_the_other_groups() {
    let mut world = world(LONG);
    let [x, y] = field(&world);
    let posts = [[x, y - 9], [x, y + 9]].map(|at| stake(&mut world, OURS, at, MandateKind::Survey));
    all_explored(&mut world);
    let scouts = posts.map(|post| scout(&mut world, post));
    let mut runner = pushing(world);
    play(&mut runner, 40);
    let there = Patch::only(near(runner.world())[70]);
    let noise = [(7, there, 20, 0)];
    let runner = heard(&runner, Who::Group(posts[0]), &noise);
    let mut runner = heard(&runner, Who::Group(posts[1]), &noise);
    let out = |runner: &Runner| scouts.map(|scout| is_out_to(runner, scout, there));
    while out(&runner) != [true, true] {
        assert!(now(&runner) < 400, "each knows of its own alone");
        play(&mut runner, 1);
    }
    let at_home = |runner: &Runner| scouts.map(|scout| runner.world().unit_stands_at(scout));
    let world = runner.world_mut();
    assert!(world.lay_cable_directly(OURS, posts[0], posts[1]), "laid");
    while out(&runner) == [true, true] {
        assert!(
            at_home(&runner).iter().all(Option::is_some),
            "before they leave"
        );
        play(&mut runner, 1);
    }
    let [first, second] = scouts.map(|scout| row_of(runner.world(), scout));
    assert!(first < second);
    assert_eq!(out(&runner), [true, false], "the lower row goes on");
}

/// What a scout of the group has looked at and is still to tell of is left to it: no
/// other is sent there. A group learns it when the scout is home, and the others at
/// once: a gap that is known (`docs/design/sensing.md`, section 3.6).
#[test]
fn nobody_goes_where_a_scout_that_is_still_out_has_looked() {
    let (mut runner, post, scouts) = post_with(2);
    let squares = near(runner.world());
    let there = Patch::only(squares[4]);
    let away = middle(runner.world(), squares[40]);
    put(&mut runner, scouts[0], away);
    play(&mut runner, 1);
    let sent = |looked: Patch| {
        let trial = heard(&runner, Who::Group(post), &[(7, there, 5, 0)]);
        let trial = heard(&trial, Who::Unit(scouts[0]), &[(7, there, 5, 0)]);
        let mut save = Snapshot::capture(trial.world()).expect("between ticks");
        for (_, key, rows) in &mut save.ears.units {
            if *key == scouts[0].raw() {
                rows[0].10 = looked.words();
            }
        }
        let mut trial = resumed(&save);
        // The one that is out lives far off, and is not the one that goes.
        play(&mut trial, SENT);
        is_out_to(&trial, scouts[1], there)
    };
    assert!(!sent(there), "it has been looked at");
    // That the looks are what kept it: with no word of the noise it goes.
    let mut told = heard(&runner, Who::Group(post), &[(7, there, 5, 0)]);
    play(&mut told, SENT);
    assert!(is_out_to(&told, scouts[1], there));
}

/// A scout held up on its way turns home while it can still be there by the Lull.
#[test]
fn a_scout_held_up_on_its_way_turns_home_in_time() {
    // Too short for the hearing to be forgotten before the trip no longer fits.
    const A_PUSH: i32 = 170_000;
    let mut world = world(A_PUSH);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_explored(&mut world);
    let unit = scout(&mut world, post);
    let mut runner = pushing(world);
    play(&mut runner, 20);
    let squares = near(runner.world());
    let there = Patch::only(squares[30]);
    let mut runner = heard(&runner, Who::Group(post), &[(7, there, 10, 0)]);
    play(&mut runner, SENT);
    assert!(is_out_to(&runner, unit, there), "it sets out");
    while runner.world().unit_heard(unit).is_empty()
        || runner.world().beacon_heard(post) == runner.world().unit_heard(unit)
            && column(place(runner.world(), unit)) == at
    {
        play(&mut runner, 1);
    }
    play(&mut runner, 60);
    let held = column(place(runner.world(), unit));
    let end = pharmakos_sim::math::quantity::Ms::new(A_PUSH).to_ticks_floor();
    let mut turned = None;
    while now(&runner) + 1 < end {
        put(&mut runner, unit, held);
        play(&mut runner, 1);
        if !is_out_to(&runner, unit, there) {
            turned = Some(now(&runner));
            break;
        }
    }
    let turned = turned.expect("it turns for home");
    // While there is time to go there and home, and no longer: it does not wait until it
    // can only just be home from where it stands.
    let to = middle(runner.world(), squares[30]);
    let across = |[ax, ay]: [i32; 2], [bx, by]: [i32; 2]| ax.abs_diff(bx).max(ay.abs_diff(by));
    let trip = across(held, to) + across(to, at);
    assert!(end - turned > 5 * trip, "{turned} of {end}, {trip} voxels");
    let mut home = false;
    while now(&runner) + 1 < end {
        play(&mut runner, 1);
        let [x, y] = column(place(runner.world(), unit));
        home |= (x - at[0]).abs() <= 3 && (y - at[1]).abs() <= 3;
    }
    assert!(home, "it turned on tick {turned} and was home by {end}");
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
    play(&mut stakes, SENT);
    assert!(!is_out_to(&stakes, scouts[0], there), "nobody told it");
    let mut own = heard(&runner, Who::Unit(scouts[0]), &[(7, there, 5, 0)]);
    put(&mut own, scouts[0], away);
    play(&mut own, SENT);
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
    let mut owes = save.clone();
    owes.ears.claims.clear();
    let mut paid = owes.clone();
    paid.ears.owing.clear();
    let hash_of = |save: &Snapshot| resumed(save).world().state_hash();
    assert_ne!(hash_of(&owes), hash_of(&paid), "who owes a cell");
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
    let broken: [(&str, Change); 10] = [
        ("a scout out that owes none", |s| s.ears.owing.clear()),
        ("a scout that owes a cell twice", |s| {
            let row = s.ears.owing[0];
            s.ears.owing.push(row);
        }),
        ("a row there is not that owes a cell", |s| {
            s.ears.owing = vec![1_000_000];
        }),
        ("one that is no scout that owes a cell", |s| {
            let row = s
                .unit_kind
                .iter()
                .position(|kind| *kind != UnitKind::Scout.id());
            s.ears.owing = vec![u32::try_from(row.expect("a commander")).expect("a row")];
        }),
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

/// A scout that knows of a gun on the way to the one place that was heard, and of the
/// noise there: `(match, post, scout, the square)`. It has asked and was refused.
fn a_way_refused() -> (Runner, BeaconId, UnitId, Square) {
    let chosen = |world: &World| near(world)[12];
    let (runner, post, unit) = knows_of_a_gun(|world| {
        let ([ax, ay], [bx, by]) = (field(world), middle(world, chosen(world)));
        [i32::midpoint(ax, bx), i32::midpoint(ay, by)]
    });
    let there = chosen(runner.world());
    let mut runner = heard(&runner, Who::Group(post), &[(7, Patch::only(there), 20, 0)]);
    play(&mut runner, SENT);
    (runner, post, unit, there)
}

fn searches(runner: &Runner) -> Vec<SearchRow> {
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    save.ears.searches
}

#[test]
fn a_square_refused_is_not_asked_again_until_something_changes() {
    let (runner, post, unit, there) = a_way_refused();
    let row = u32::try_from(row_of(runner.world(), unit)).expect("a row");
    let refused = searches(&runner);
    let only = vec![there.raw()];
    let [(of, waits, None, [0, 0, 0, 0], squares, now, since, stamp, None)] = &refused[..] else {
        panic!("one scout was refused: {refused:?}");
    };
    let got = (*of, *waits, squares, *now, *since);
    assert_eq!(got, (row, false, &only, 1, 0), "and asks no more");
    let stamp = *stamp;
    let mut later = resumed(&Snapshot::capture(runner.world()).expect("between ticks"));
    // The seat learns of ground three times in this while, and it asks again each time.
    let (mut before, mut asks, mut by) = (refused.clone(), 0, vec![stamp]);
    for _ in 0..200 {
        play(&mut later, 1);
        let now = searches(&later);
        asks += u32::from(now != before && now[0].1);
        if !now[0].1 && now != before {
            assert_eq!((&now[0].4, now[0].5), (&only, 1), "and is refused again");
            assert!(!by.contains(&now[0].7), "by ground it did not know");
            by.push(now[0].7);
        }
        before = now;
    }
    assert_eq!((asks, by.len()), (3, 4), "of the 40 decisions there are");
    // Refused by other guns or over other ground: it asks again, and hears the same.
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    save.ears.searches[0].7 = stamp ^ 2;
    let mut other = resumed(&save);
    let mut asked = false;
    for _ in 0..SENT {
        play(&mut other, 1);
        asked |= searches(&other).iter().any(|(_, waits, ..)| *waits);
    }
    assert!(asked, "it asks again");
    assert_eq!(searches(&other), refused);
    // Another noise with a clear way: it goes there, and may ask anew after.
    let clear = near(runner.world()).into_iter().find(|square| {
        let ([ax, ay], [gx, gy]) = (field(runner.world()), middle(runner.world(), there));
        let [x, y] = middle(runner.world(), *square);
        (x - ax) * (gx - ax) + (y - ay) * (gy - ay) < 0
    });
    let clear = Patch::only(clear.expect("a square behind"));
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let block = save.ears.groups.iter_mut();
    let block = block.into_iter().find(|(_, key, _)| *key == post.raw());
    let (_, _, rows) = block.expect("the group's");
    let mut another = rows[0];
    (another.0, another.1, another.4) = (
        8,
        clear.squares().next().expect("a square").raw(),
        clear.words(),
    );
    rows.push(another);
    let mut moved = resumed(&save);
    play(&mut moved, SENT);
    assert!(is_out_to(&moved, unit, clear));
    assert!(
        searches(&moved)
            .iter()
            .all(|(_, _, _, _, squares, ..)| squares.is_empty()),
        "nothing is refused any more"
    );
}

#[test]
fn scouts_ask_the_way_one_at_a_time_and_all_have_their_turn() {
    const SCOUTS: usize = 6;
    let mut world = world(LONG);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_explored(&mut world);
    let units = [0; SCOUTS].map(|_| scout(&mut world, post));
    let mut runner = pushing(world);
    play(&mut runner, 20);
    let squares = near(runner.world());
    let noises: Vec<Noise> = (0..SCOUTS)
        .zip(7..)
        .map(|(n, noise)| (noise, Patch::only(squares[4 + 5 * n]), 20, 0))
        .collect();
    let mut runner = heard(&runner, Who::Group(post), &noises);
    let out = |runner: &Runner| {
        let save = Snapshot::capture(runner.world()).expect("between ticks");
        save.ears.claims.len()
    };
    let mut gone = vec![false; units.len()];
    let mut before = out(&runner);
    let turns = u32::try_from(SCOUTS).expect("few") * 8;
    for _ in 0..5 * (turns + 3) {
        play(&mut runner, 1);
        let now = out(&runner);
        assert!(now <= before + 1, "one at a time");
        before = now;
        for (gone, unit) in gone.iter_mut().zip(&units) {
            *gone |= noises
                .iter()
                .any(|(_, patch, ..)| is_out_to(&runner, *unit, *patch));
        }
    }
    assert_eq!(
        gone,
        vec![true; units.len()],
        "each within the turns there are"
    );
}

#[test]
fn a_scout_that_waits_and_several_that_are_out_round_trip() {
    let mut world = world(LONG);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_explored(&mut world);
    for _ in 0..4 {
        scout(&mut world, post);
    }
    let mut runner = pushing(world);
    play(&mut runner, 20);
    let squares = near(runner.world());
    let noises: Vec<Noise> = (0..4)
        .zip(7..)
        .map(|(n, noise)| (noise, Patch::only(squares[4 + 5 * n]), 20, 0))
        .collect();
    let mut runner = heard(&runner, Who::Group(post), &noises);
    // All at their Stake and waiting; some out and some waiting; all out.
    let mut seen = [false; 3];
    for _ in 0..120 {
        play(&mut runner, 1);
        let save = Snapshot::capture(runner.world()).expect("between ticks");
        let waiting = save.ears.searches.iter().filter(|row| row.1).count();
        let case = match (save.ears.claims.len(), waiting) {
            (0, 1..) => 0,
            (1.., 1..) => 1,
            (2.., 0) => 2,
            _ => continue,
        };
        if std::mem::replace(&mut seen[case], true) {
            continue;
        }
        let bytes = save.to_bytes().expect("it is written");
        let read = Snapshot::from_bytes(&bytes).expect("it is read");
        let mut back = resumed(&read);
        let again = Snapshot::capture(back.world()).expect("between ticks");
        assert_eq!(again, save, "saved again as it was");
        let mut on = uncut(&runner);
        let hash = back.world().state_hash();
        assert_eq!(hash, runner.world().state_hash());
        let mut other = save.clone();
        if case < 2 {
            other.ears.searches.clear();
            assert_ne!(resumed(&other).world().state_hash(), hash, "who waits");
        }
        if !save.ears.turns.is_empty() {
            let mut other = save.clone();
            other.ears.turns[0] ^= 1;
            assert_ne!(resumed(&other).world().state_hash(), hash, "whose turn");
        }
        for _ in 0..60 {
            play(&mut back, 1);
            play(&mut on, 1);
            assert_eq!(back.world().state_hash(), on.world().state_hash());
        }
    }
    assert_eq!(seen, [true; 3], "each came up");
}

/// A change to a scout's row and its home's that keeps it from going out.
type Stays = fn(&mut Snapshot, u32, usize);

/// Must-trip: what no run writes of a scout's claim, or of what it was refused.
#[test]
fn a_restore_refuses_a_look_by_a_scout_that_does_not_go() {
    let home = |s: &Snapshot, row: u32| {
        let row = usize::try_from(row).expect("a row");
        let home = s.unit_home[row];
        s.beacon_id
            .iter()
            .position(|id| *id == home)
            .expect("its Stake")
    };
    let (_, out) = a_look_under_way();
    let (runner, ..) = a_way_refused();
    let refused = Snapshot::capture(runner.world()).expect("between ticks");
    let goes: [(&str, Stays); 3] = [
        ("one on its way back to be mended", |s, row, home| {
            let row = usize::try_from(row).expect("a row");
            s.unit_retreat[row] = s.beacon_id[home];
        }),
        ("one of a Stake that surveys nothing", |s, _, home| {
            s.beacon_mandate[home] = MandateKind::Build.id();
        }),
        ("one of a dark Stake", |s, _, home| {
            s.beacon_dormant[home] = 1;
        }),
    ];
    for (what, change) in goes {
        for (save, row) in [
            (&out, out.ears.claims[0].0),
            (&refused, refused.ears.searches[0].0),
        ] {
            let mut other = save.clone();
            let at = home(save, row);
            change(&mut other, row, at);
            let error = other.restore_into(&mut world(LONG)).expect_err(what);
            assert!(
                matches!(error, SnapshotError::OutOfRange(field) if field.starts_with("ears_")),
                "{what}: {error:?}"
            );
        }
    }
}

#[test]
fn a_restore_refuses_refusals_and_turns_no_run_writes() {
    let (runner, ..) = a_way_refused();
    let refused = Snapshot::capture(runner.world()).expect("between ticks");
    let broken: [(&str, Change); 23] = [
        ("a way to ask by one that asks for none", |s| {
            let next = s.ears.searches[0].4.remove(0);
            s.ears.searches[0].2 = Some((next, 0));
            s.ears.searches[0].5 = 0;
            s.ears.searches[0].7 = 0;
        }),
        ("a way to ask to a square refused", |s| {
            s.ears.searches[0].1 = true;
            s.ears.searches[0].2 = Some((s.ears.searches[0].4[0], 0));
        }),
        ("a way to ask to what it has not heard", |s| {
            s.ears.searches[0].1 = true;
            s.ears.searches[0].2 = Some((s.ears.searches[0].4[0] ^ 1, 0));
        }),
        ("squares to weigh by one that asks for none", |s| {
            s.ears.searches[0].3 = near_words(s, 0);
        }),
        ("squares to weigh that were refused", |s| {
            s.ears.searches[0].1 = true;
            s.ears.searches[0].3 = near_words(s, 0);
        }),
        ("squares to weigh of what it has not heard", |s| {
            s.ears.searches[0].1 = true;
            s.ears.searches[0].3 = near_words(s, 1);
        }),
        ("the soonest to weigh again", |s| {
            clear_of_refusals(s);
            s.ears.searches[0].2 = Some((s.ears.groups[0].2[0].1, 5));
            s.ears.searches[0].3 = s.ears.groups[0].2[0].4;
        }),
        ("a way home from no square", |s| {
            clear_of_refusals(s);
            s.ears.searches[0].3 = s.ears.groups[0].2[0].4;
            s.ears.searches[0].8 = Some(A_WAY_HOME);
        }),
        ("a way home by nothing", |s| {
            has_a_way_home(s, (5, [40, 40, 60, 60], 0, false));
        }),
        ("a way home inside out", |s| {
            has_a_way_home(s, (5, [60, 40, 40, 60], 9, false));
        }),
        ("a way home off the map", |s| {
            has_a_way_home(s, (5, [40, -1, 60, 60], 9, false));
        }),
        ("a walk that costs less than nothing", |s| {
            clear_of_refusals(s);
            s.ears.searches[0].2 = Some((s.ears.groups[0].2[0].1, -1));
        }),
        ("one refused twice", |s| {
            let row = s.ears.searches[0].clone();
            s.ears.searches.push(row);
        }),
        ("one refused nothing", |s| {
            let row = s.ears.searches[0].0;
            s.ears.searches = vec![(row, false, None, [0; 4], Vec::new(), 0, 0, 0, None)];
        }),
        ("guns that refused nothing", |s| {
            s.ears.searches[0].1 = true;
            s.ears.searches[0].4.clear();
            s.ears.searches[0].5 = 0;
        }),
        ("refused by nothing", |s| s.ears.searches[0].7 = 0),
        ("one square refused twice", |s| {
            let square = s.ears.searches[0].4[0];
            s.ears.searches[0].4.push(square);
        }),
        ("more refused by what it knows than were", |s| {
            s.ears.searches[0].5 = 2;
        }),
        ("refused since it set out, and out to nothing", |s| {
            s.ears.searches[0].6 = 1;
        }),
        ("more refused since it set out than were", |s| {
            s.ears.searches[0].6 = 2;
        }),
        ("a row there is not", |s| s.ears.searches[0].0 = 1_000_000),
        ("turns of a seat there is not", |s| s.ears.turns.push(1)),
        ("a turn past the units", |s| s.ears.turns[0] = 1_000_000),
    ];
    for (what, change) in broken {
        let mut other = refused.clone();
        change(&mut other);
        let error = other.restore_into(&mut world(LONG)).expect_err(what);
        assert!(
            matches!(error, SnapshotError::OutOfRange(field) if field.starts_with("ears_")),
            "{what}: {error:?}"
        );
    }
}

/// The words of the square refused first, `off` squares on.
fn near_words(save: &Snapshot, off: u8) -> [u64; 4] {
    Patch::only(Square::from_raw(save.ears.searches[0].4[0] ^ off)).words()
}

/// The first of them waits, and was refused nothing.
fn clear_of_refusals(save: &mut Snapshot) {
    let row = save.ears.searches[0].0;
    save.ears.searches[0] = (row, true, None, [0; 4], Vec::new(), 0, 0, 0, None);
}

const A_WAY_HOME: WayHomeRow = (5, [40, 40, 60, 60], 9, false);

/// The first of them has told the soonest and waits to ask the way there, and `back` is
/// its way home.
fn has_a_way_home(save: &mut Snapshot, back: WayHomeRow) {
    clear_of_refusals(save);
    save.ears.searches[0].2 = Some((save.ears.groups[0].2[0].1, 5));
    save.ears.searches[0].8 = Some(back);
}

/// A way home once priced is saved and hashed, every part of it.
#[test]
fn a_way_home_is_saved_and_hashed() {
    let (runner, ..) = a_way_refused();
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    let with = |back: WayHomeRow| {
        let mut save = save.clone();
        has_a_way_home(&mut save, back);
        let bytes = save.to_bytes().expect("it is written");
        let read = Snapshot::from_bytes(&bytes).expect("it is read");
        let world = resumed(&read);
        let again = Snapshot::capture(world.world()).expect("between ticks");
        assert_eq!(again.ears, save.ears, "saved again as it was");
        world.world().state_hash()
    };
    let hashes: std::collections::BTreeSet<u64> = [
        A_WAY_HOME,
        (6, [40, 40, 60, 60], 9, false),
        (5, [41, 40, 60, 60], 9, false),
        (5, [40, 41, 60, 60], 9, false),
        (5, [40, 40, 61, 60], 9, false),
        (5, [40, 40, 60, 61], 9, false),
        (5, [40, 40, 60, 60], 8, false),
        (5, [40, 40, 60, 60], 9, true),
    ]
    .into_iter()
    .map(with)
    .collect();
    assert_eq!(hashes.len(), 8);
}

#[test]
fn both_seats_scouts_have_their_turns() {
    let mut world = world(LONG);
    let at = field(&world);
    let spots = squares_by(&world, at);
    let beside = middle(&world, spots[6]);
    let mut posts = Vec::new();
    for (seat, spot) in [(OURS, at), (THEIRS, beside)] {
        let post = stake(&mut world, seat, spot, MandateKind::Survey);
        let by = on(&world, spot);
        let unit = world.field_unit(seat, post, UnitKind::Scout, by);
        posts.push((post, unit.expect("a scout"), spot));
    }
    let mut runner = pushing(world);
    play(&mut runner, 20);
    let mut wanted = Vec::new();
    for (post, unit, spot) in posts {
        let there = squares_by(runner.world(), spot);
        let there = patch(&[there[2], there[9]]);
        // Each seat's own noise.
        let number = 7 + u32::try_from(wanted.len()).expect("few");
        runner = heard(&runner, Who::Group(post), &[(number, there, 5, 0)]);
        wanted.push((unit, there));
    }
    play(&mut runner, SENT);
    for (unit, there) in wanted {
        assert!(is_out_to(&runner, unit, there), "{unit:?}");
    }
}

/// A post with a scout, an enemy raider that walks to and fro over the way to the first
/// of two squares, a step every 5 ticks, and the second square, clear, behind the post.
/// `noises` says what is heard of the two.
fn past_a_raider(
    mated: bool,
    noises: impl Fn([Square; 2]) -> Vec<Noise>,
) -> (Runner, UnitId, UnitId, [Square; 2], [[i32; 2]; 3]) {
    let made = |mate: Option<[i32; 2]>| {
        let mut world = world(LONG);
        let at = field(&world);
        let post = stake(&mut world, OURS, at, MandateKind::Survey);
        all_explored(&mut world);
        let unit = scout(&mut world, post);
        if let Some(at) = mate {
            let post = stake(&mut world, OURS, at, MandateKind::Survey);
            scout(&mut world, post);
        }
        // The other seat's core holds its fire, and so does its raider.
        let row = world.beacons().row_of_ordinal(THEIRS, 0).expect("a core");
        let core = BeaconId::new(world.beacons().ids()[row]);
        let hold = Common {
            roe: 1,
            retreat_hp_pct: 0,
        };
        world.set_common(core, hold);
        let far = on(&world, core_at(&world, THEIRS));
        let raider = world.field_unit(THEIRS, core, UnitKind::Raider, far);
        let mut runner = pushing(world);
        play(&mut runner, 100);
        (runner, post, unit, raider.expect("a raider"))
    };
    let (runner, post, unit, _) = made(None);
    let world = runner.world();
    let (at, squares) = (field(world), near(world));
    let blocked = squares[12];
    let off = |square: Square| {
        let [x, y] = middle(world, square);
        [x - at[0], y - at[1]]
    };
    let [bx, by] = off(blocked);
    let clear = squares.iter().copied().skip(16).find(|square| {
        let [x, y] = off(*square);
        x * bx + y * by < 0
    });
    let clear = clear.expect("a square behind");
    // The way it walks there with nobody on it.
    let mut free = heard(
        &runner,
        Who::Group(post),
        &[(7, Patch::only(blocked), 20, 0)],
    );
    let step = loop {
        play(&mut free, 1);
        assert!(now(&free) < 1_000, "it never set out");
        let [x, y] = column(place(free.world(), unit));
        if (x - at[0]).pow(2) + (y - at[1]).pow(2) > 16 * 16 {
            break [x, y];
        }
    };
    let [x, y] = off(clear);
    let beside = [at[0] + x.div_euclid(4), at[1] + y.div_euclid(4)];
    let (mut runner, post, unit, raider) = made(mated.then_some(beside));
    put(&mut runner, raider, step);
    let noises = noises([blocked, clear]);
    let runner = heard(&runner, Who::Group(post), &noises);
    (
        runner,
        unit,
        raider,
        [blocked, clear],
        [0, 1, 2].map(|on| [step[0] + on, step[1]]),
    )
}

/// It goes to the clear one, whatever moves about the other.
fn goes_to_the_clear_one(noises: impl Fn([Square; 2]) -> Vec<Noise>) {
    let (mut runner, unit, raider, [blocked, clear], steps) = past_a_raider(false, noises);
    let mut refused = false;
    for tick in 0..400_usize {
        put(&mut runner, raider, steps[tick.div_euclid(5) % 3]);
        play(&mut runner, 1);
        assert!(
            !is_out_to(&runner, unit, Patch::only(blocked)),
            "past a raider"
        );
        refused |= searches(&runner)
            .iter()
            .any(|row| refused_in(row).holds(blocked));
        if is_out_to(&runner, unit, Patch::only(clear)) {
            assert!(refused, "it asked for the other first");
            return;
        }
    }
    panic!("it never went: {:?}", searches(&runner));
}

#[test]
fn a_gun_that_moves_does_not_keep_a_scout_from_the_rest_of_a_patch() {
    goes_to_the_clear_one(|both| vec![(7, patch(&both), 20, 0)]);
}

#[test]
fn a_gun_that_moves_does_not_keep_a_scout_from_an_older_patch() {
    goes_to_the_clear_one(|[blocked, clear]| {
        vec![
            (7, Patch::only(clear), 40, 30),
            (8, Patch::only(blocked), 20, 0),
        ]
    });
}

/// The squares refused by what the scout of `row` knows still.
fn refused_in(row: &SearchRow) -> Patch {
    let (.., squares, now, _, _, _) = row;
    let last = squares.iter().rev().take(usize::from(*now));
    patch(&last.map(|raw| Square::from_raw(*raw)).collect::<Vec<_>>())
}

/// One the scout has gone out for is let go once every square left of it was refused,
/// however the guns have moved since: it is no use to its mates shut, and the scout has
/// other noises to go to.
#[test]
fn a_scout_refused_all_of_its_patch_lets_it_go() {
    let both = |runner: &Runner, at: [[i32; 2]; 3], blocked: Square| {
        // Another square whose way the raider stands on wherever it is.
        let world = runner.world();
        let mut save = Snapshot::capture(world).expect("between ticks");
        save.ears.groups.clear();
        let free = resumed(&save);
        let scout = |world: &World| {
            let kinds = world.units().kinds();
            let row = kinds.iter().position(|kind| *kind == UnitKind::Scout.id());
            UnitId::new(world.units().ids()[row.expect("a scout")])
        };
        let post = BeaconId::new(world.units().homes()[row_of(world, scout(world))].raw());
        let crossed = |square: &Square| {
            let mut free = heard(&free, Who::Group(post), &[(7, Patch::only(*square), 20, 0)]);
            let unit = scout(free.world());
            let raider = free
                .world()
                .units()
                .kinds()
                .iter()
                .position(|kind| *kind == UnitKind::Raider.id());
            let raider = UnitId::new(free.world().units().ids()[raider.expect("a raider")]);
            let far = core_at(free.world(), THEIRS);
            put(&mut free, raider, far);
            (0..200).any(|_| {
                play(&mut free, 1);
                let [x, y] = column(place(free.world(), unit));
                at.iter()
                    .all(|[ax, ay]| (x - ax).pow(2) + (y - ay).pow(2) <= 9)
            })
        };
        let others = near(world).into_iter().skip(8).take(24);
        others
            .filter(|square| *square != blocked)
            .find(crossed)
            .expect("another past it")
    };
    let (trial, _, _, [blocked, _], steps) =
        past_a_raider(false, |[one, _]| vec![(7, Patch::only(one), 20, 0)]);
    let other = both(&trial, steps, blocked);
    let (runner, unit, raider, [blocked, clear], steps) = past_a_raider(false, |[one, clear]| {
        vec![
            (7, patch(&[one, other]), 20, 0),
            (8, Patch::only(clear), 40, 30),
        ]
    });
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let row = u32::try_from(row_of(runner.world(), unit)).expect("a row");
    save.ears.claims = vec![(row, 7)];
    save.ears.owing = vec![row];
    let mut runner = resumed(&save);
    let mut held = 0;
    for tick in 0..400_usize {
        put(&mut runner, raider, steps[tick.div_euclid(5) % 3]);
        play(&mut runner, 1);
        assert!(
            !is_out_to(&runner, unit, patch(&[blocked, other])),
            "past a raider"
        );
        let save = Snapshot::capture(runner.world()).expect("between ticks");
        held += u32::from(save.ears.claims.contains(&(row, 7)));
        if is_out_to(&runner, unit, Patch::only(clear)) {
            assert!(held > 0, "it held on to it first");
            return;
        }
    }
    panic!("it held on to it: {:?}", searches(&runner));
}

/// A square refused for a gun seen is asked for again as soon as the gun is gone.
#[test]
fn a_scout_goes_once_the_gun_it_saw_is_gone() {
    let (mut runner, unit, raider, [blocked, _], steps) =
        past_a_raider(false, |[blocked, _]| vec![(7, Patch::only(blocked), 20, 0)]);
    for _ in 0..40 {
        put(&mut runner, raider, steps[0]);
        play(&mut runner, 1);
    }
    assert!(refused_in(&searches(&runner)[0]).holds(blocked), "refused");
    let away = core_at(runner.world(), THEIRS);
    put(&mut runner, raider, away);
    play(&mut runner, SENT);
    assert!(is_out_to(&runner, unit, Patch::only(blocked)));
}

/// A scout that asks again and again, as a gun moves about its way, leaves the scouts
/// after it their turns.
#[test]
fn a_scout_refused_again_and_again_takes_no_turn_from_another() {
    let (runner, first, raider, [_, clear], steps) =
        past_a_raider(true, |[blocked, _]| vec![(7, Patch::only(blocked), 20, 0)]);
    // The other's Stake, which no cable joins to the first's.
    let units = runner.world().units();
    let kinds = units.kinds().iter();
    let mut row = kinds
        .enumerate()
        .filter(|(_, kind)| **kind == UnitKind::Scout.id());
    let (row, _) = row.next_back().expect("the second scout");
    let (post, unit) = (units.homes()[row], UnitId::new(units.ids()[row]));
    let mut runner = heard(&runner, Who::Group(post), &[(8, Patch::only(clear), 20, 0)]);
    assert!(row_of(runner.world(), first) < row);
    let mut asked = 0;
    for tick in 0..200_usize {
        put(&mut runner, raider, steps[tick.div_euclid(5) % 3]);
        play(&mut runner, 1);
        asked += u32::from(searches(&runner).iter().any(|row| row.1));
        if is_out_to(&runner, unit, Patch::only(clear)) {
            return;
        }
    }
    panic!("it never had its turn, {asked}: {:?}", searches(&runner));
}

/// What was refused from one place may be clear from another: it is asked for again at
/// once from there.
#[test]
fn a_scout_asks_again_from_elsewhere() {
    let there = |world: &World| near(world)[12];
    let beyond = |world: &World, by: i32| {
        let ([ax, ay], [bx, by_]) = (field(world), middle(world, there(world)));
        let long = (bx - ax).abs().max((by_ - ay).abs());
        [
            bx + ((bx - ax) * by).div_euclid(long),
            by_ + ((by_ - ay) * by).div_euclid(long),
        ]
    };
    // The gun is past the square, and the scout past the gun.
    let (mut runner, post, unit) = knows_of_a_gun(|world| beyond(world, 20));
    let square = Patch::only(there(runner.world()));
    let away = beyond(runner.world(), 40);
    for _ in 0..10 {
        put(&mut runner, unit, away);
        play(&mut runner, 1);
    }
    let noise = [(7, square, 20, 0)];
    let mut runner = heard(&runner, Who::Unit(unit), &noise);
    for _ in 0..60 {
        put(&mut runner, unit, away);
        play(&mut runner, 1);
        assert!(!is_out_to(&runner, unit, square), "past the gun");
    }
    assert!(
        refused_in(&searches(&runner)[0]).holds(there(runner.world())),
        "refused"
    );
    // The group is told as it comes home, and nothing but its place is new.
    let mut runner = heard(&runner, Who::Group(post), &noise);
    let home = field(runner.world());
    put(&mut runner, unit, home);
    play(&mut runner, SENT);
    assert!(is_out_to(&runner, unit, square));
}

/// What was too far to be home from before the Lull is not in the next Push.
#[test]
fn too_far_for_one_push_is_not_too_far_for_the_next() {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    let config = WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: RulesTable::load(&path).unwrap_or_else(|error| panic!("the rules: {error}")),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![60_000, 60_000],
            round_limit: 2,
            first_round: None,
        },
    };
    let new = || World::new(&config).unwrap_or_else(|error| panic!("the world: {error}"));
    let mut world = new();
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_explored(&mut world);
    let unit = scout(&mut world, post);
    let mut runner = pushing(world);
    play(&mut runner, 1_100);
    let there = near(runner.world())[4];
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let row = runner
        .world()
        .beacons()
        .row_of(post)
        .expect("a Stake")
        .raw();
    let (words, tick) = (Patch::only(there).words(), save.tick);
    let heard = (
        7,
        there.raw(),
        1,
        1,
        words,
        1,
        tick,
        tick,
        tick,
        false,
        [0; 4],
        false,
    );
    save.ears.next = 100;
    save.ears.groups = vec![(row, post.raw(), vec![heard])];
    let mut runner = Runner::new(new()).expect("a match");
    runner.restore(&save).expect("it restores");
    play(&mut runner, SENT);
    assert!(refused_in(&searches(&runner)[0]).holds(there), "too late");
    while runner.phase() == pharmakos_sim::runner::MatchPhase::Push {
        runner.step().expect("the tick runs");
        runner.clear_events();
    }
    assert!(
        !searches(&runner).is_empty(),
        "it was refused as the Push closed"
    );
    assert_eq!(runner.end_recap(), Ok(true), "the recap closes");
    assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
    assert_eq!(searches(&runner), [], "nothing of the last one's");
    play(&mut runner, SENT);
    assert!(is_out_to(&runner, unit, Patch::only(there)));
}

/// A cell a mate is on its way to keeps no other scout from a patch.
#[test]
fn a_cell_a_mate_goes_to_keeps_nobody_back() {
    let mut world = world(LONG);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_about(&mut world, post, at);
    let squares = near(&world);
    let left = cell_of(middle(&world, squares[30])).expect("a cell");
    let [width, depth, _] = world
        .voxels()
        .size()
        .map(|side| i32::try_from(side).expect("a side"));
    for x in (0..width).step_by(8) {
        for y in (0..depth).step_by(8) {
            if let Some(cell) = cell_of([x, y]).filter(|cell| *cell != left) {
                world.mark_explored_directly(OURS, cell);
            }
        }
    }
    let scouts = [0; 3].map(|_| scout(&mut world, post));
    let mut runner = pushing(world);
    play(&mut runner, 1);
    let places = [squares[12], squares[20], squares[28]];
    let noises: Vec<Noise> = places
        .iter()
        .zip(7..)
        .map(|(square, noise)| (noise, Patch::only(*square), 1, 0))
        .collect();
    let mut runner = heard(&runner, Who::Group(post), &noises);
    let out = |runner: &Runner| {
        let out = scouts.map(|scout| is_out_to(runner, scout, patch(&places)));
        out.iter().filter(|out| **out).count()
    };
    let scanned = |runner: &Runner| {
        let to = scouts.map(|scout| cell_of(going(runner.world(), scout)));
        !to.contains(&Some(left))
    };
    play(&mut runner, 10);
    while out(&runner) < 2 {
        assert!(
            !scanned(&runner),
            "two are out while the third is on its way to the cell"
        );
        play(&mut runner, 1);
    }
    assert!(!scanned(&runner));
}

/// While there is a broad patch, what is heard after turns no scout round that is on its
/// way to ground due again.
#[test]
fn a_scout_on_its_way_to_due_ground_goes_on() {
    let mut world = world(LONG);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_about(&mut world, post, at);
    all_explored(&mut world);
    let unit = scout(&mut world, post);
    let mut runner = pushing(world);
    let window = runner.world().rules().attack().reach_memory;
    let wait = window.to_ticks_floor() - now(&runner) - 1;
    play(&mut runner, wait);
    let squares = near(runner.world());
    let far = patch(&squares[20..27]);
    let mut runner = heard(&runner, Who::Group(post), &[(7, far, 20, 0)]);
    play(&mut runner, SENT);
    let to = going(runner.world(), unit);
    assert!(far.holds(square_at(runner.world(), to)));
    while !known(&runner, post, unit).is_empty() && runner.world().unit_stands_at(unit).is_some() {
        play(&mut runner, 1);
    }
    let by = patch(&squares[..7]);
    let both = [(7, far, 60, 40), (8, by, 5, 0)];
    let mut runner = heard(&runner, Who::Unit(unit), &both);
    play(&mut runner, SENT);
    assert_eq!(going(runner.world(), unit), to);
}

/// A place nobody could be home from in time is refused with no walk priced, and so
/// costs no turn.
#[test]
fn a_place_too_far_to_be_home_from_costs_no_turn() {
    let sets_out = |far: bool| {
        let mut world = world(90_000);
        let at = field(&world);
        let post = stake(&mut world, OURS, at, MandateKind::Survey);
        all_explored(&mut world);
        let unit = scout(&mut world, post);
        let mut runner = pushing(world);
        play(&mut runner, 200);
        let squares = near(runner.world());
        let by = Patch::only(squares[0]);
        let mut noises = vec![(7, by, 40, 30)];
        if far {
            noises.push((8, Patch::only(squares[squares.len() - 1]), 20, 0));
        }
        let mut runner = heard(&runner, Who::Group(post), &noises);
        let from = now(&runner);
        while !is_out_to(&runner, unit, by) {
            play(&mut runner, 1);
            assert!(now(&runner) < from + 200, "it never went");
        }
        now(&runner)
    };
    assert_eq!(sets_out(true), sets_out(false));
}

/// None goes to a place it can walk to clear and only come home from past a gun.
#[test]
fn a_scout_does_not_go_where_a_known_gun_is_on_the_way_home() {
    let there = |world: &World| near(world)[12];
    let along = |world: &World, tenths: i32| {
        let ([ax, ay], [bx, by]) = (field(world), middle(world, there(world)));
        [
            ax + ((bx - ax) * tenths).div_euclid(10),
            ay + ((by - ay) * tenths).div_euclid(10),
        ]
    };
    let goes = |guarded: bool| {
        let (mut runner, _, unit) = if guarded {
            knows_of_a_gun(|world| along(world, 4))
        } else {
            let (runner, post, scouts) = post_with(1);
            (runner, post, scouts[0])
        };
        let square = Patch::only(there(runner.world()));
        let away = along(runner.world(), 18);
        for _ in 0..10 {
            put(&mut runner, unit, away);
            play(&mut runner, 1);
        }
        let mut runner = heard(&runner, Who::Unit(unit), &[(7, square, 20, 0)]);
        (0..SENT).any(|_| {
            put(&mut runner, unit, away);
            play(&mut runner, 1);
            is_out_to(&runner, unit, square)
        })
    };
    assert_eq!([false, true].map(goes), [true, false]);
}

/// Which square of a wide patch is the soonest takes several turns to tell. It is told in
/// the end though each turn finds another noise the freshest, and a save in the midst
/// of it plays on the same.
#[test]
fn a_scout_tells_the_soonest_of_many_in_a_battle() {
    let mut world = world(LONG);
    let at = field(&world);
    let post = stake(&mut world, OURS, at, MandateKind::Survey);
    all_explored(&mut world);
    let unit = scout(&mut world, post);
    let mut runner = pushing(world);
    play(&mut runner, 20);
    let squares = near(runner.world());
    let (one, other) = (patch(&squares[30..36]), patch(&squares[44..50]));
    let (mut midway, mut priced) = (0, false);
    for turn in 0..60 {
        // The seat has every second turn: the freshest is the other at each of its own.
        let (a, b) = if turn % 4 < 2 { (0, 3) } else { (3, 0) };
        let noises = [(7, one, 20, a), (8, other, 20, b)];
        runner = heard(&runner, Who::Group(post), &noises);
        play(&mut runner, 5);
        if is_out_to(&runner, unit, one.joined(other)) {
            assert!(midway > 1, "over several turns, {midway}");
            assert!(priced, "the way home in one of its own");
            return;
        }
        let now = searches(&runner);
        let homeward = now.iter().any(|row| row.8.is_some());
        if now.iter().any(|row| row.2.is_some() && row.3 != [0; 4]) || homeward {
            midway += u32::from(!homeward);
            priced |= homeward;
            let save = Snapshot::capture(runner.world()).expect("between ticks");
            let bytes = save.to_bytes().expect("it is written");
            let mut back = resumed(&Snapshot::from_bytes(&bytes).expect("it is read"));
            assert_eq!(searches(&back), now);
            let changes: [fn(&mut SearchRow); 2] = if homeward {
                [
                    |row| row.8 = None,
                    |row| row.8 = row.8.map(|back| (back.0 + 1, back.1, back.2, back.3)),
                ]
            } else {
                [
                    |row| row.2 = row.2.map(|(best, cost)| (best, cost + 1)),
                    |row| row.3 = [0; 4],
                ]
            };
            for change in changes {
                let mut save = save.clone();
                change(&mut save.ears.searches[0]);
                let hash = resumed(&save).world().state_hash();
                assert_ne!(hash, runner.world().state_hash(), "it is hashed");
            }
            let mut on = uncut(&runner);
            for runner in [&mut back, &mut on] {
                play(runner, 40);
            }
            assert_eq!(back.world().state_hash(), on.world().state_hash());
        }
    }
    panic!("it never told: {:?}", searches(&runner));
}

/// Between two squares of its patch a scout stands still until it had its turns, and the
/// walks it weighs are all from there.
#[test]
fn a_scout_stands_still_while_it_waits_for_the_way_on() {
    let (runner, post, scouts) = post_with(1);
    let squares = near(runner.world());
    let there = patch(&[squares[30], squares[60], squares[61]]);
    let mut runner = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
    let (mut waited, mut before) = (0, None);
    for _ in 0..3_000 {
        play(&mut runner, 1);
        let save = Snapshot::capture(runner.world()).expect("between ticks");
        let waits = save.ears.searches.iter().any(|row| row.1);
        let at = place(runner.world(), scouts[0]);
        if waits && !save.ears.claims.is_empty() {
            waited += 1;
            let still = before.replace(at).is_none_or(|before| before == at);
            assert!(still, "it moved while it waited");
            assert_eq!(going(runner.world(), scouts[0]), column(at));
        } else {
            before = None;
        }
    }
    assert!(waited > 10, "it had to wait for the way on, {waited}");
}

/// Dig the ground under `at` a voxel deeper, for the next tick, and make no noise.
fn dig(runner: &mut Runner, [x, y]: [i32; 2]) {
    let world = runner.world_mut();
    let top = world.voxels().top_solid_z(x, y).expect("ground");
    let edit = VoxelEdit::Set {
        at: [x, y, top],
        material: Material::AIR,
        by: None,
    };
    world.request_voxel_edit(edit).expect("room for an edit");
}

/// Ground that is dug where a scout is going, which nobody of its seat saw, tells it
/// nothing: where it goes, when it is there and all it does stay as they were.
#[test]
fn ground_dug_out_of_sight_turns_no_scout_round() {
    a_hole_tells_it_nothing(|| {
        let (runner, post, scouts) = post_with(1);
        let squares = near(runner.world());
        let there = patch(&[squares[40], squares[41]]);
        let mut runner = heard(&runner, Who::Group(post), &[(7, there, 20, 0)]);
        while !is_out_to(&runner, scouts[0], there) {
            play(&mut runner, 1);
        }
        (runner, scouts[0])
    });
}

/// And so where it walks to a cell to scan.
#[test]
fn ground_dug_out_of_sight_changes_no_walk_to_a_cell() {
    a_hole_tells_it_nothing(|| {
        let mut world = world(LONG);
        let at = field(&world);
        let post = stake(&mut world, OURS, at, MandateKind::Survey);
        probe(
            &mut world,
            post,
            [at[0] + 70, at[1]],
            [at[0] + 78, at[1] + 8],
        );
        let unit = scout(&mut world, post);
        let mut runner = pushing(world);
        while going(runner.world(), unit)[0] < at[0] + 60 {
            play(&mut runner, 1);
        }
        (runner, unit)
    });
}

/// Of a match as `sets_out` leaves it, the scout walking to a place far off: the walk is
/// the same whether the ground there is dug or not, until the scout comes near.
fn a_hole_tells_it_nothing(sets_out: impl Fn() -> (Runner, UnitId)) {
    let path = |dug: bool| {
        let (mut runner, unit) = sets_out();
        let to = going(runner.world(), unit);
        play(&mut runner, 10);
        let high = on(runner.world(), to);
        if dug {
            dig(&mut runner, to);
        }
        let mut path = Vec::new();
        for _ in 0..1_500 {
            play(&mut runner, 1);
            let world = runner.world();
            let row = row_of(world, unit);
            path.push((place(world, unit), world.units().destinations()[row]));
        }
        assert_eq!(on(runner.world(), to) != high, dug, "the ground there");
        // What it does once it sees the hole is its own affair.
        let sees = path.iter().position(|(at, _)| {
            let [x, y] = column(*at);
            (x - to[0]).pow(2) + (y - to[1]).pow(2) < 30 * 30
        });
        path.truncate(sees.expect("it comes near"));
        path
    };
    let (as_it_was, dug) = (path(false), path(true));
    assert!(as_it_was.len() > 100, "the hole is far off");
    assert_eq!(dug, as_it_was);
}
