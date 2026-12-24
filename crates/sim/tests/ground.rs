// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Each seat's own ground (M7's `sense1c-ground`; `docs/design/sensing.md`,
//! section 5): who learns of a changed column and when the seat is told, the
//! queue and its fixed turns, which cells are seen and which explored, and that
//! all of it is saved, hashed and held to its rooms.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::attack::Charge;
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::features::FeatureKind;
use pharmakos_sim::ground::{Learnt, SeatGround};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::pathing::router::WalkState;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{GroundRow, Snapshot};
use pharmakos_sim::survey::cell_of;
use pharmakos_sim::tables::{
    AreaKind, BeaconId, ColumnBox, Common, PRIORITY_NORMAL, SeatId, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, FileRefused, World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_5E45_0001;
const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);
/// `MandateSettings.Roe`'s hold fire.
const HOLD_FIRE: u8 = 1;
/// More ticks than a decision interval, so every machine has decided, looked
/// and reported at least once.
const A_DECISION: u32 = 12;
/// The length of a Push no test here plays to its end.
const LONG: i32 = 600_000;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn world_of(seats: u32, segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn core(world: &World, of: SeatId) -> BeaconId {
    let row = world.beacons().row_of_ordinal(of, 0).expect("a core");
    BeaconId::new(world.beacons().ids()[row])
}

fn at_stake(world: &World, stake: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(stake).expect("a Stake").index();
    world.beacons().positions()[row]
}

/// The column halfway between the two cores, which no sensor sees until a test
/// puts one there.
fn field(world: &World) -> [i32; 2] {
    let [ax, ay, _] = at_stake(world, core(world, OURS));
    let [bx, by, _] = at_stake(world, core(world, THEIRS));
    [
        i32::midpoint(ax.floor_voxels(), bx.floor_voxels()),
        i32::midpoint(ay.floor_voxels(), by.floor_voxels()),
    ]
}

/// Where a thing stands on the column `(x, y)`.
fn on(world: &World, [x, y]: [i32; 2]) -> [Fx; 3] {
    world.standing_point([x, y, 0])
}

fn pushing(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner.begin_push().expect("the Push begins");
    runner
}

/// Step `runner` `ticks` times, gathering what the ticks announce.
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

/// Play `ticks` ticks, putting `unit` back at `at` before each.
fn held(runner: &mut Runner, unit: UnitId, at: [Fx; 3], ticks: u32) {
    for _ in 0..ticks {
        assert!(runner.world_mut().place_unit_directly(unit, at), "put");
        play(runner, 1, &mut Vec::new());
    }
}

/// A Stake of `of`'s at `at` that fields nothing and fires on nobody.
fn stake(world: &mut World, of: SeatId, at: [Fx; 3]) -> BeaconId {
    let id = world
        .place_beacon_directly(of, at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a Stake");
    let quiet = Common {
        roe: HOLD_FIRE,
        retreat_hp_pct: 0,
    };
    world.set_common(id, quiet);
    world.set_scouts(id, 0);
    id
}

fn unit(world: &mut World, home: BeaconId, kind: UnitKind, at: [Fx; 3]) -> UnitId {
    world.field_unit(OURS, home, kind, at).expect("a unit")
}

/// Set `edits` in the ground, over as many ticks as the edit queue asks.
fn set_voxels(runner: &mut Runner, edits: &[([i32; 3], Material)]) {
    let mut left = edits;
    while let Some((&(at, material), rest)) = left.split_first() {
        let by = None;
        let edit = VoxelEdit::Set { at, material, by };
        match runner.world_mut().request_voxel_edit(edit) {
            Ok(()) => left = rest,
            Err(FileRefused::QueueFull { .. }) => play(runner, 1, &mut Vec::new()),
            Err(error) => panic!("an edit at {at:?}: {error:?}"),
        }
    }
    play(runner, 1, &mut Vec::new());
}

fn top(world: &World, [x, y]: [i32; 2]) -> i32 {
    world.voxels().top_solid_z(x, y).expect("ground")
}

/// The voxel on top of the column `at`, of stone: what raises it by one.
fn raised(world: &World, at: [i32; 2]) -> ([i32; 3], Material) {
    ([at[0], at[1], top(world, at) + 1], Material::STONE)
}

/// Raise each column of `at` by one voxel.
fn raise(runner: &mut Runner, at: &[[i32; 2]]) {
    let edits: Vec<_> = at.iter().map(|at| raised(runner.world(), *at)).collect();
    set_voxels(runner, &edits);
}

/// Bring the ground within `reach` columns of `at` to one height, and answer it.
fn level(runner: &mut Runner, at: [i32; 2], reach: i32) -> i32 {
    let level = top(runner.world(), at);
    let mut edits = Vec::new();
    for x in (at[0] - reach)..=(at[0] + reach) {
        for y in (at[1] - reach)..=(at[1] + reach) {
            let top = top(runner.world(), [x, y]);
            edits.extend(((top + 1)..=level).map(|z| ([x, y, z], Material::STONE)));
            edits.extend(((level + 1)..=top).map(|z| ([x, y, z], Material::AIR)));
        }
    }
    set_voxels(runner, &edits);
    level
}

fn ground(world: &World, of: SeatId) -> SeatGround<'_> {
    world.ground_of(of).expect("a seat")
}

fn number(world: &World, at: [i32; 2]) -> u32 {
    let column = world.grounds().grid().column(at[0], at[1]);
    column.expect("on the map")
}

fn place(world: &World, column: u32) -> [i32; 2] {
    world.grounds().grid().place(column).expect("on the map")
}

/// What seat 0 was told of the column at `at`, waiting or not.
fn told(world: &World, at: [i32; 2]) -> Option<Learnt> {
    let (ground, column) = (ground(world, OURS), number(world, at));
    ground.queued(column).or_else(|| ground.told(column))
}

/// What `unit` carries of the column at `at`.
fn carried(world: &World, unit: UnitId, at: [i32; 2]) -> Option<Learnt> {
    let list = world.ground_carried_by(unit)?;
    let column = number(world, at);
    list.columns()
        .iter()
        .find(|row| row.column == column)
        .copied()
}

fn cell(at: [i32; 2]) -> u32 {
    cell_of(at).expect("a cell")
}

fn resumed(save: &Snapshot, seats: u32) -> Result<Runner, String> {
    let mut runner = Runner::new(world_of(seats, LONG)).unwrap_or_else(|error| panic!("{error}"));
    runner.restore(save).map_err(|error| error.to_string())?;
    runner.clear_events();
    Ok(runner)
}

/// Ruled: a crater nobody saw is on nobody's ground, and costs a sensor's
/// asking about it and nothing more.
#[test]
fn a_crater_nobody_saw_changes_no_seats_ground() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let height = top(runner.world(), at);
    set_voxels(&mut runner, &[([at[0], at[1], height], Material::AIR)]);
    play(&mut runner, 40, &mut Vec::new());
    let world = runner.world();
    assert!(top(world, at) < height, "it is dug");
    let column = number(world, at);
    for seat in [OURS, THEIRS] {
        let ground = ground(world, seat);
        assert_eq!(ground.told(column), None);
        assert_eq!(ground.queued(column), None);
        let known = ground.column(column).expect("a column");
        assert_eq!(i32::from(known.top), height, "it stands as generated");
        assert_eq!(ground.differs(column), [true, true], "and is asked about");
    }
}

/// Decided: news travels on foot. A scout carries the crater it saw, and its
/// seat is told as it comes home, of the tick it was seen on.
#[test]
fn a_crater_a_scout_saw_is_told_when_it_is_home() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let home = core(runner.world(), OURS);
    let by = on(runner.world(), at);
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, by);
    let pit = [at[0] + 2, at[1]];
    let height = top(runner.world(), pit);
    let dug = ([pit[0], pit[1], height], Material::AIR);
    set_voxels(&mut runner, &[dug]);
    held(&mut runner, scout, by, 2 * A_DECISION);
    let seen = carried(runner.world(), scout, pit).expect("the scout saw it");
    assert_eq!(i32::from(seen.what.top), height - 1);
    assert_eq!(told(runner.world(), pit), None, "and nobody was told");

    let stands = at_stake(runner.world(), home);
    held(&mut runner, scout, stands, A_DECISION);
    let world = runner.world();
    assert_eq!(told(world, pit), Some(seen), "told as it was seen");
    assert!(
        world.ground_carried_by(scout).is_none(),
        "and carried no more"
    );
    play(&mut runner, 144, &mut Vec::new());
    let ground = ground(runner.world(), OURS);
    let column = number(runner.world(), pit);
    assert_eq!(ground.told(column), Some(seen), "its turn came");
    assert_eq!(ground.column(column), Some(seen.what));
    assert_eq!(ground.differs(column), [false, false]);
}

/// Decided: the queue holds the columns as they were seen. A pit dug deeper
/// after the scout left it, while the news of it waits, is told as the scout
/// saw it, or the seat would be told of ground nobody saw.
#[test]
fn a_queued_cluster_tells_what_was_seen_and_not_what_stands_now() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let home = core(runner.world(), OURS);
    let by = on(runner.world(), at);
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, by);
    // The four clusters about a corner, so that news of the last waits.
    let corner = at.map(|c| c.div_euclid(32) * 32);
    let by = on(runner.world(), corner);
    let raised: Vec<[i32; 2]> = [[-2, -2], [2, -2], [-2, 2], [2, 2]]
        .map(|[dx, dy]| [corner[0] + dx, corner[1] + dy])
        .to_vec();
    let last = raised[3];
    raise(&mut runner, &raised);
    held(&mut runner, scout, by, 2 * A_DECISION);
    let seen = carried(runner.world(), scout, last).expect("the scout saw it");

    let stands = at_stake(runner.world(), home);
    let column = number(runner.world(), last);
    let mut waited = 0;
    let higher: Vec<_> = (1..=3)
        .map(|by| {
            (
                [last[0], last[1], i32::from(seen.what.top) + by],
                Material::STONE,
            )
        })
        .collect();
    for _ in 0..A_DECISION {
        held(&mut runner, scout, stands, 1);
        let ground = ground(runner.world(), OURS);
        if let Some(row) = ground.queued(column) {
            if waited == 0 {
                for (at, material) in &higher {
                    let (at, material, by) = (*at, *material, None);
                    let edit = VoxelEdit::Set { at, material, by };
                    runner.world_mut().request_voxel_edit(edit).expect("filed");
                }
            }
            assert_eq!(row, seen);
            waited += 1;
        }
    }
    assert!(waited > 1, "it waited while the ground changed: {waited}");
    let ground = ground(runner.world(), OURS);
    assert_eq!(ground.told(column), Some(seen));
    assert_eq!(top(runner.world(), last), i32::from(seen.what.top) + 3);
    assert_eq!(
        ground.differs(column),
        [true, true],
        "what stands is unseen"
    );
}

/// A [`GroundRow`] of a word of the column at `at`, one voxel higher than it
/// stands and seen on tick 0.
fn a_word(world: &World, at: [i32; 2]) -> GroundRow {
    let high = i16::try_from(top(world, at) + 1).expect("a height");
    let stone = Material::STONE.raw();
    (number(world, at), 0, high, high, stone, false)
}

/// The middle column of each cluster, in the clusters' order.
fn cluster_middles(world: &World) -> Vec<[i32; 2]> {
    let grid = world.grounds().grid();
    let mut middles = vec![None; usize::try_from(grid.clusters()).unwrap()];
    for column in 0..grid.columns() {
        let at = place(world, column);
        if at.map(|c| c.rem_euclid(32)) == [16, 16] {
            let cluster = grid.cluster_of(column).expect("a cluster");
            middles[usize::try_from(cluster).unwrap()] = Some(at);
        }
    }
    middles
        .into_iter()
        .map(|at| at.expect("a middle"))
        .collect()
}

/// `runner`'s match with a word of each cluster of `order` waiting for each of
/// `seats`, in that order.
fn with_waiting(runner: &Runner, seats: &[SeatId], order: &[u32]) -> Snapshot {
    let world = runner.world();
    let middles = cluster_middles(world);
    let mut save = Snapshot::capture(world).expect("between ticks");
    let ground = &mut save.ground;
    assert!(ground.queued.is_empty() && ground.told.is_empty());
    for seat in seats {
        let mut clusters = order.to_vec();
        clusters.sort_unstable();
        for cluster in clusters {
            let at = middles[usize::try_from(cluster).unwrap()];
            ground.queued.push((seat.raw(), a_word(world, at)));
        }
        ground.order.extend(order.iter().map(|c| (seat.raw(), *c)));
    }
    save
}

/// The tick each of seat 0's clusters was first taken on, over the `ticks` ticks
/// after `save`, and the most clusters any tick changed in all the seats'
/// grounds.
fn turns(save: &Snapshot, seats: u32, ticks: u32) -> (Vec<Option<u32>>, usize) {
    let mut world = world_of(seats, LONG);
    save.restore_into(&mut world)
        .unwrap_or_else(|error| panic!("{error}"));
    let mut enc = Enc::with_capacity(0);
    let digests = |world: &World| -> Vec<Vec<u64>> {
        (0..=u8::MAX)
            .map_while(|seat| world.ground_of(SeatId::new(seat)))
            .map(|ground| {
                let clusters = ground.grid().clusters();
                (0..clusters).map(|c| ground.cluster_digest(c)).collect()
            })
            .collect()
    };
    let mut before = digests(&world);
    let mut taken = vec![None; before[0].len()];
    let mut most = 0;
    for _ in 0..ticks {
        world.step(&mut enc).expect("the tick runs");
        let after = digests(&world);
        let now = world.tick().raw();
        for (cluster, first) in taken.iter_mut().enumerate() {
            if first.is_none() && before[0][cluster] != after[0][cluster] {
                *first = Some(now);
            }
        }
        let changed = before.iter().flatten().zip(after.iter().flatten());
        most = most.max(changed.filter(|(one, other)| one != other).count());
        before = after;
    }
    (taken, most)
}

/// Decided (item 351): the turns are dealt to the seats the match began with,
/// whatever is waiting, so a seat's news comes on the same ticks whether the
/// others have nothing queued or a map's worth, and when one of them is out of
/// the match. The worst wait is a seat told of every cluster at once: 216
/// ticks with three seats, 144 with two, 72 with one.
#[test]
fn a_seats_turns_come_whatever_the_others_have_queued() {
    for (seats, worst) in [(1_u8, 72), (2, 144), (3, 216)] {
        let count = u32::from(seats);
        let mut runner = pushing(world_of(count, LONG));
        if seats == 3 {
            // The third seat falls: its turns stay its own.
            let last = core(runner.world(), SeatId::new(2));
            let order = DamageOrder {
                target: DamageTarget::Beacon(last),
                amount: Damage::new(1_000_000).expect("a positive amount"),
                by: OURS,
                source: None,
            };
            runner.world_mut().request_damage(order).expect("filed");
            play(&mut runner, 1, &mut Vec::new());
            assert!(!runner.world().seats().is_alive(2), "it fell");
        }
        let clusters: Vec<u32> = (0..runner.world().grounds().grid().clusters()).collect();
        assert_eq!(clusters.len(), 144);
        let everyone: Vec<SeatId> = (0..seats).map(SeatId::new).collect();
        let from = runner.world().tick().raw();
        let alone = with_waiting(&runner, &[OURS], &clusters);
        let (taken, _) = turns(&alone, count, worst + 1);
        let crowded = with_waiting(&runner, &everyone, &clusters);
        let (among, _) = turns(&crowded, count, worst + 1);
        assert_eq!(among, taken, "{seats} seats");
        let last = taken.iter().map(|at| at.expect("taken")).max();
        let waited = last.expect("a last one") - from;
        assert!(
            (worst - 2..=worst).contains(&waited),
            "{seats} seats: the last waited {waited} ticks"
        );
    }
}

/// Decided: `sensing.ground_clusters_per_tick` bounds what changes in a tick, for
/// all the seats together.
#[test]
fn no_more_than_the_rows_clusters_change_in_a_tick() {
    let runner = pushing(world_of(2, LONG));
    let clusters: Vec<u32> = (0..runner.world().grounds().grid().clusters()).collect();
    let full = with_waiting(&runner, &[OURS, THEIRS], &clusters);
    let (_, most) = turns(&full, 2, 60);
    let row = rules().sensing().ground_clusters_per_tick;
    assert_eq!(most, usize::try_from(row.get()).unwrap());
}

/// Decided: the clusters are taken in the order they were told of, and later
/// news of one is laid into its entry, which keeps its place.
#[test]
fn the_oldest_news_goes_first() {
    let runner = pushing(world_of(2, LONG));
    let world = runner.world();
    let middles = cluster_middles(world);
    let home = at_stake(world, core(world, OURS));
    let near = [home[0].floor_voxels(), home[1].floor_voxels()];
    // The core's own cluster, whose middle the core sees, waits last but one.
    let grid = world.grounds().grid();
    let mine = grid.cluster_of(number(world, near)).expect("a cluster");
    let mut order: Vec<u32> = (0..16)
        .map(|n| n * 55 % grid.clusters())
        .filter(|cluster| *cluster != mine)
        .collect();
    order.insert(order.len() - 1, mine);
    let seen = middles[usize::try_from(mine).unwrap()];
    let save = with_waiting(&runner, &[OURS], &order);
    let mut runner = resumed(&save, 2).unwrap_or_else(|error| panic!("{error}"));
    // Twice, so that it stands otherwise than the word that waits.
    raise(&mut runner, &[seen]);
    raise(&mut runner, &[seen]);
    let mut taken: Vec<u32> = Vec::new();
    let mut left = order.clone();
    let mut laid = false;
    for _ in 0..40 {
        let ground = ground(runner.world(), OURS);
        let waiting = ground.waiting();
        let changed = |cluster: u32| {
            let at = middles[usize::try_from(cluster).unwrap()];
            ground.told(number(runner.world(), at)).is_some()
        };
        while let Some(first) = left.first().copied().filter(|c| changed(*c)) {
            taken.push(first);
            left.remove(0);
        }
        assert!(!left.iter().any(|cluster| changed(*cluster)));
        assert!(waiting.starts_with(&left), "{waiting:?} keep {left:?}");
        let row = ground.queued(number(runner.world(), seen));
        laid |= row.is_some_and(|row| row.seen > 0);
        play(&mut runner, 1, &mut Vec::new());
    }
    assert_eq!(taken, order);
    assert!(laid, "and later news came of it while it waited");
}

/// The cells `scout` has seen, and the ones whose middle column its own sensor
/// has a line to.
fn cells_of(world: &World, scout: UnitId) -> [Vec<u32>; 2] {
    let sensor = AssetId::of_unit(scout)
        .ok()
        .and_then(|id| world.sensor_of(id))
        .expect("a sensor");
    let list = world
        .ground_carried_by(scout)
        .expect("it carries something");
    let grid = world.grounds().grid();
    let mut cells = [Vec::new(), Vec::new()];
    for number in 0..grid.cells() {
        let id = grid.cell_id(number).expect("a cell");
        let middle = [id & 0xFFFF, id >> 16].map(|c| i32::try_from(c).unwrap() * 16 + 8);
        if list.has_seen(id) {
            cells[0].push(id);
        }
        if sensor.sees_ground(world.surface(), middle[0], middle[1]) {
            cells[1].push(id);
        }
    }
    cells
}

/// Decided: a cell is seen by one line to its middle. One a ridge hides the
/// middle of is not, though columns of it stand in the open, and is once the
/// ridge is gone.
#[test]
fn a_cell_is_seen_by_one_line_to_its_middle() {
    let world = world_of(2, LONG);
    let at = field(&world).map(|c| c.div_euclid(16) * 16 + 8);
    let mut runner = pushing(world);
    let base = level(&mut runner, at, 22);
    let home = core(runner.world(), OURS);
    let by = on(runner.world(), at);
    // The middle of the next cell east, behind a wall two columns before it.
    let next = [at[0] + 16, at[1]];
    let wall = |material: Material| -> Vec<([i32; 3], Material)> {
        ((next[1] - 1)..=(next[1] + 1))
            .flat_map(|y| (1..=10).map(move |up| ([next[0] - 2, y, base + up], material)))
            .collect()
    };
    set_voxels(&mut runner, &wall(Material::STONE));
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, by);
    held(&mut runner, scout, by, A_DECISION);
    let [seen, lines] = cells_of(runner.world(), scout);
    assert_eq!(seen, lines, "each by its middle, and no other");
    assert!(seen.contains(&cell(at)), "its own among them");
    assert!(!seen.contains(&cell(next)), "the wall hides the middle");
    let sensor = AssetId::of_unit(scout)
        .ok()
        .and_then(|id| runner.world().sensor_of(id));
    let corner = [next[0], next[1] - 7];
    assert!(
        sensor.is_some_and(|s| s.sees_ground(runner.world().surface(), corner[0], corner[1])),
        "though a corner of the cell is in sight"
    );
    set_voxels(&mut runner, &wall(Material::AIR));
    held(&mut runner, scout, by, A_DECISION);
    let list = runner.world().ground_carried_by(scout).expect("a list");
    assert!(list.has_seen(cell(next)), "and without it the cell is seen");
}

/// Decided: seen and explored are two tests, so a raider that walks past leaves
/// Survey its work.
#[test]
fn a_cell_a_raider_saw_is_still_unexplored() {
    let world = world_of(2, LONG);
    let at = field(&world).map(|c| c.div_euclid(16) * 16 + 8);
    let mut runner = pushing(world);
    let home = core(runner.world(), OURS);
    let by = on(runner.world(), at);
    let raider = unit(runner.world_mut(), home, UnitKind::Raider, by);
    held(&mut runner, raider, by, A_DECISION);
    let seen = |world: &World| ground(world, OURS).has_seen(cell(at));
    assert!(!seen(runner.world()), "the seat has not heard");
    let stands = at_stake(runner.world(), home);
    held(&mut runner, raider, stands, A_DECISION);
    assert!(seen(runner.world()), "the raider told it");
    assert!(!ground(runner.world(), THEIRS).has_seen(cell(at)));
    let explored = runner.world().explored();
    assert_eq!(explored.explored_on(OURS, cell(at)), None);
}

/// A Survey Stake of seat 0's on the column `at`, with a probe area over the
/// scan columns of three cells to its west, and those cells, nearest first.
fn a_survey(world: &mut World, at: [i32; 2]) -> (BeaconId, Vec<u32>) {
    let on_it = on(world, at);
    let post = stake(world, OURS, on_it);
    let cells = probe(world, post, at, &[[-2, 0], [-3, 0], [-4, 0]]);
    (post, cells)
}

/// Give `post`, on the column `at`, a probe area over the scan columns of the
/// cells that lie `from` its own, a row of neighbours, and answer them.
fn probe(world: &mut World, post: BeaconId, at: [i32; 2], from: &[[i32; 2]]) -> Vec<u32> {
    let middle = |cells: [i32; 2], axis: usize| (at[axis].div_euclid(16) + cells[axis]) * 16 + 8;
    let middles: Vec<[i32; 2]> = from
        .iter()
        .map(|cells| [middle(*cells, 0), middle(*cells, 1)])
        .collect();
    let end = |axis: usize, past: i32| {
        let along = middles.iter().map(|middle| middle[axis] + past);
        let end = if past < 0 { along.min() } else { along.max() };
        i16::try_from(end.expect("a cell")).unwrap()
    };
    let area = ColumnBox::new([end(0, -2), end(1, -2)], [end(0, 2), end(1, 2)]);
    let place = on(world, middles[0]);
    let area = area.expect("a box the right way out");
    world
        .add_area(post, AreaKind::Probe, place, area)
        .expect("the probe area fits");
    middles.into_iter().map(cell).collect()
}

/// The ticks `area_surveyed` was told to seat 0 on, and where.
fn surveyed(feed: &[Event]) -> Vec<(u32, Option<BeaconId>)> {
    feed.iter()
        .filter(|event| event.kind == EventKind::AreaSurveyed && event.seat == Some(OURS))
        .map(|event| (event.tick.raw(), event.told_at))
        .collect()
}

/// Decided: what a scout scanned reaches its seat with its report, by the tick
/// it scanned it on, and `area_surveyed` follows the telling.
#[test]
fn a_scouts_explored_cells_reach_its_seat_with_its_report() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let home = core(runner.world(), OURS);
    let (post, cells) = a_survey(runner.world_mut(), at);
    assert!(runner.world_mut().lay_cable_directly(OURS, home, post));
    let stands = on(runner.world(), at);
    let scout = unit(runner.world_mut(), post, UnitKind::Scout, stands);
    let mut feed = Vec::new();
    let mut scanned = vec![None; cells.len()];
    let mut told_on = None;
    for _ in 0..3_000 {
        play(&mut runner, 1, &mut feed);
        let world = runner.world();
        let on_foot = |cell: &u32| world.ground_carried_by(scout)?.explored_on(*cell);
        let known = |cell: &u32| world.explored().explored_on(OURS, *cell);
        for (cell, scanned) in cells.iter().zip(&mut scanned) {
            *scanned = on_foot(cell).or(*scanned);
        }
        if cells.iter().all(|cell| known(cell).is_some()) {
            told_on = Some(world.tick().raw());
            break;
        }
        assert!(surveyed(&feed).is_empty(), "nothing before the telling");
    }
    let told_on = told_on.expect("the scout came home");
    let known: Vec<Option<u32>> = cells
        .iter()
        .map(|cell| runner.world().explored().explored_on(OURS, *cell))
        .collect();
    assert_eq!(known, scanned, "each by the tick it was scanned on");
    assert!(known.iter().flatten().all(|on| *on < told_on));
    assert_eq!(surveyed(&feed), [(told_on, Some(post))]);
}

/// Decided: a scout asks the cells it carries before its seat's, so it goes on
/// to the next cell and is never sent back to one it has scanned; nor is
/// another scout of its Stake sent to one the first carries, so the two share
/// the cells between them. The two scouts' cells lie west and north of the
/// Stake, so neither passes over the other's.
#[test]
fn a_scout_does_not_scan_a_cell_it_or_another_carries_again() {
    for (scouts, sides) in [
        (1, &[&[[-2, 0], [-3, 0], [-4, 0]][..]][..]),
        (2, &[&[[-4, 0]], &[[0, -4]]]),
    ] {
        let world = world_of(2, LONG);
        let at = field(&world);
        let mut runner = pushing(world);
        let place = on(runner.world(), at);
        let post = stake(runner.world_mut(), OURS, place);
        let cells: Vec<u32> = sides
            .iter()
            .flat_map(|side| probe(runner.world_mut(), post, at, side))
            .collect();
        let stands = on(runner.world(), at);
        let scouts: Vec<UnitId> = (0..scouts)
            .map(|_| unit(runner.world_mut(), post, UnitKind::Scout, stands))
            .collect();
        // Whether each cell was scanned by the end of the tick before.
        let mut scanned = vec![false; cells.len()];
        let mut going: Vec<Option<u32>> = vec![None; scouts.len()];
        let mut done = false;
        for _ in 0..3_000 {
            play(&mut runner, 1, &mut Vec::new());
            let world = runner.world();
            for (scout, going) in scouts.iter().zip(&mut going) {
                let row = world.units().row_of(*scout).expect("it lives").index();
                let [x, y, _] = world.units().destinations()[row];
                let to = cell_of([x.floor_voxels(), y.floor_voxels()]);
                let sent = cells.iter().position(|cell| Some(*cell) == to);
                if to != *going
                    && let Some(at) = sent
                {
                    assert!(!scanned[at], "sent to cell {at} again");
                }
                *going = to;
            }
            let lists = || scouts.iter().map(|scout| world.ground_carried_by(*scout));
            let kept = world.ground_kept_at(post);
            let by = |cell: &u32| {
                let mut lists = lists().chain([kept]);
                lists.any(|list| list.is_some_and(|list| list.explored_on(*cell).is_some()))
            };
            scanned = cells.iter().map(by).collect();
            let told = |cell: &u32| kept.is_some_and(|kept| kept.explored_on(*cell).is_some());
            done = cells.iter().all(told);
            if done {
                break;
            }
        }
        assert!(done, "all of it scanned, and told at the Stake");
    }
}

/// Decided: a group cut off from its core keeps what its machines learnt, and
/// its seat is shown nothing until a cable joins them.
#[test]
fn cells_seen_at_a_cut_off_stake_wait_for_the_join() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let home = core(runner.world(), OURS);
    let (post, cells) = a_survey(runner.world_mut(), at);
    let stands = on(runner.world(), at);
    unit(runner.world_mut(), post, UnitKind::Scout, stands);
    let bump = [at[0] + 3, at[1]];
    raise(&mut runner, &[bump]);
    let mut feed = Vec::new();
    play(&mut runner, 2_000, &mut feed);
    let world = runner.world();
    let kept = world.ground_kept_at(post).expect("the group keeps it");
    let scanned: Vec<Option<u32>> = cells.iter().map(|c| kept.explored_on(*c)).collect();
    assert!(scanned.iter().all(Option::is_some), "all of it scanned");
    assert!(kept.has_seen(cell(at)));
    let column = number(world, bump);
    let learnt = kept.columns().iter().find(|row| row.column == column);
    let learnt = *learnt.expect("and the ground it saw");
    let explored = |world: &World| -> Vec<Option<u32>> {
        cells
            .iter()
            .map(|cell| world.explored().explored_on(OURS, *cell))
            .collect()
    };
    assert!(explored(world).iter().all(Option::is_none));
    assert!(!ground(world, OURS).has_seen(cell(at)));
    assert_eq!(told(world, bump), None);
    assert!(surveyed(&feed).is_empty());

    assert!(runner.world_mut().lay_cable_directly(OURS, home, post));
    play(&mut runner, 200, &mut feed);
    let world = runner.world();
    assert_eq!(explored(world), scanned);
    assert!(ground(world, OURS).has_seen(cell(at)));
    assert_eq!(told(world, bump).map(|row| row.what), Some(learnt.what));
    assert!(
        world.ground_kept_at(post).is_none(),
        "the group is the seat's"
    );
    let [(_, None)] = surveyed(&feed)[..] else {
        panic!("said once, at no one Stake: {:?}", surveyed(&feed));
    };
}

/// Decided: a cut leaves each side with what the group kept, and a join of two
/// groups cut off from the core merges what each did.
#[test]
fn cut_off_groups_join_and_part_with_what_they_kept() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let posts = [at, [at[0] - 40, at[1]]].map(|at| {
        let place = on(runner.world(), at);
        stake(runner.world_mut(), OURS, place)
    });
    let bumps = [[at[0] + 3, at[1]], [at[0] - 43, at[1]]];
    raise(&mut runner, &bumps);
    play(&mut runner, A_DECISION, &mut Vec::new());
    let keeps = |world: &World, post: BeaconId, bump: [i32; 2]| {
        let list = world.ground_kept_at(post).expect("it keeps something");
        let column = number(world, bump);
        list.columns().iter().any(|row| row.column == column)
    };
    let all = |world: &World| posts.map(|post| bumps.map(|bump| keeps(world, post, bump)));
    let apart = all(runner.world());
    assert_eq!(apart, [[true, false], [false, true]], "each its own");
    let cabled = runner.world_mut();
    assert!(cabled.lay_cable_directly(OURS, posts[0], posts[1]));
    play(&mut runner, 60, &mut Vec::new());
    assert_eq!(all(runner.world()), [[true; 2]; 2], "one group");
    let mid = [at[0] - 20, at[1]];
    let laid = (0..64).map(|z| [mid[0], mid[1], z]).find(|at| {
        let held = runner.world().voxels().get(*at);
        held.is_some_and(|held| held.cable_of().is_some())
    });
    set_voxels(&mut runner, &[(laid.expect("the cable"), Material::AIR)]);
    play(&mut runner, A_DECISION, &mut Vec::new());
    assert_eq!(all(runner.world()), [[true; 2]; 2], "each side keeps it");
}

/// Decided: what the commander saw joins its seat's ground as the Push closes,
/// wherever it stands, with what the group it stands by kept; or sooner, at a
/// Stake that speaks for the seat.
#[test]
fn what_the_commander_saw_joins_the_seats_ground_as_the_push_closes() {
    // A Push of ten seconds, 200 ticks.
    let world = world_of(2, 10_000);
    let at = field(&world).map(|c| c.div_euclid(16) * 16 + 8);
    let mut runner = pushing(world);
    let commander = runner.world().commander_of(OURS).expect("a commander");
    let by = on(runner.world(), at);
    let bump = [at[0] + 3, at[1]];
    held(&mut runner, commander, by, A_DECISION);
    raise(&mut runner, &[bump]);
    let mut last = None;
    loop {
        assert!(runner.world_mut().place_unit_directly(commander, by));
        let Some(report) = runner.step().expect("the tick runs") else {
            break;
        };
        runner.clear_events();
        if runner.world().ground_carried_by(commander).is_some() {
            last = carried(runner.world(), commander, bump);
        }
        let closed = runner.phase() != pharmakos_sim::runner::MatchPhase::Push;
        assert_eq!(told(runner.world(), bump).is_some(), closed, "{report:?}");
        if closed {
            break;
        }
    }
    let told_of = told(runner.world(), bump);
    assert!(
        last.is_some() && told_of == last,
        "what it saw: {told_of:?}"
    );
    assert!(ground(runner.world(), OURS).has_seen(cell(at)));

    // Sooner, at the core.
    let mut runner = pushing(world_of(2, LONG));
    let commander = runner.world().commander_of(OURS).expect("a commander");
    held(&mut runner, commander, by, A_DECISION);
    raise(&mut runner, &[bump]);
    held(&mut runner, commander, by, A_DECISION);
    assert_eq!(told(runner.world(), bump), None);
    let stands = at_stake(runner.world(), core(runner.world(), OURS));
    held(&mut runner, commander, stands, A_DECISION);
    assert!(told(runner.world(), bump).is_some());
}

/// Decided: a vent answers from the seat's ground. One an enemy buried unseen
/// stays open to every seat until a machine of its looks and tells.
#[test]
fn a_buried_vent_stays_open_to_a_seat_that_has_not_looked() {
    let world = world_of(2, LONG);
    let [mx, my] = field(&world);
    let features = world.features().features().iter().enumerate();
    let (index, vent) = features
        .filter(|(_, feature)| feature.kind == FeatureKind::Vent)
        .min_by_key(|(index, vent)| {
            let at = vent.footprint[0];
            ((at.x - mx).pow(2) + (at.y - my).pow(2), *index)
        })
        .map(|(index, vent)| (index, vent.clone()))
        .expect("a vent");
    let at = [vent.footprint[0].x, vent.footprint[0].y];
    let mut runner = pushing(world);
    let buried: Vec<_> = vent
        .footprint
        .iter()
        .map(|column| raised(runner.world(), [column.x, column.y]))
        .collect();
    set_voxels(&mut runner, &buried);
    play(&mut runner, 20, &mut Vec::new());
    let world = runner.world();
    assert!(
        !world
            .features()
            .is_live(index, world.surface(), world.voxels()),
        "it is buried"
    );
    let open = |world: &World| [OURS, THEIRS].map(|seat| ground(world, seat).feature_open(index));
    assert_eq!(open(world), [Some(true); 2]);

    let home = core(world, OURS);
    let by = on(world, [at[0] - 4, at[1]]);
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, by);
    held(&mut runner, scout, by, A_DECISION);
    let stands = at_stake(runner.world(), home);
    held(&mut runner, scout, stands, A_DECISION);
    play(&mut runner, 144, &mut Vec::new());
    assert_eq!(open(runner.world()), [Some(false), Some(true)]);
}

/// A unit made between two decisions stands at its Stake before its coming is
/// taken in, and looks at nothing of its own until then: what is in its sight
/// is its Stake's to tell.
#[test]
fn a_unit_made_between_decisions_carries_nothing_from_its_own_stake() {
    let mut runner = pushing(world_of(2, LONG));
    let home = core(runner.world(), OURS);
    let stands = at_stake(runner.world(), home);
    let [x, y, _] = stands.map(Fx::floor_voxels);
    // Ground changes on a tick that decides, and the unit is made after it.
    raise(&mut runner, &[[x + 4, y]]);
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, stands);
    for _ in 0..A_DECISION {
        assert!(runner.world().ground_carried_by(scout).is_none());
        held(&mut runner, scout, stands, 1);
    }
}

/// Another seat's cable is never read as one (`holdfast.md`, section 8): a
/// scout that stands over it learns of no changed column, and one that looks
/// into a pit dug down to it learns what it learns of the pit beside it, which
/// no cable crosses (decisions-log item 380 (7)). The ground under a cable is
/// stone where the floor round it is dirt.
#[test]
fn another_seats_cable_is_read_as_the_ground_it_lies_in() {
    let world = world_of(2, LONG);
    let at = field(&world).map(|c| c.div_euclid(16) * 16 + 8);
    let mut runner = pushing(world);
    let posts = [[at[0], at[1] - 10], [at[0], at[1] + 10]].map(|at| {
        let place = on(runner.world(), at);
        stake(runner.world_mut(), THEIRS, place)
    });
    let cabled = runner.world_mut();
    assert!(cabled.lay_cable_directly(THEIRS, posts[0], posts[1]));
    play(&mut runner, 5, &mut Vec::new());
    let cable = |world: &World, [x, y]: [i32; 2]| {
        let voxels = world.voxels();
        (0..64).rfind(|z| {
            let held = voxels.get([x, y, *z]);
            held.is_some_and(|held| held.cable_of() == Some(THEIRS))
        })
    };
    let laid = |dy: &i32| cable(runner.world(), [at[0], at[1] + dy]).is_some();
    let laid = (-10..=10).filter(laid).count();
    assert!(laid > 10, "the cable lies there: {laid}");
    let home = core(runner.world(), OURS);
    let by = on(runner.world(), at);
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, by);
    held(&mut runner, scout, by, A_DECISION);
    let list = runner.world().ground_carried_by(scout).expect("a list");
    assert!(list.has_seen(cell(at)), "it looked");
    assert_eq!(list.columns(), &[], "and saw nothing changed");

    let pit = [at[0], at[1] + 2];
    let down_to = cable(runner.world(), pit).expect("the cable");
    let deep = top(runner.world(), pit) - down_to;
    let beside = [-1, 1]
        .map(|dx| [pit[0] + dx, pit[1]])
        .into_iter()
        .find(|at| cable(runner.world(), *at).is_none())
        .expect("a column no cable crosses");
    let mut dug = Vec::new();
    for x in (pit[0] - 1)..=(pit[0] + 1) {
        for y in (pit[1] - 1)..=(pit[1] + 1) {
            let top = top(runner.world(), [x, y]);
            dug.extend(((top - deep + 1)..=top).map(|z| ([x, y, z], Material::AIR)));
        }
    }
    set_voxels(&mut runner, &dug);
    held(&mut runner, scout, by, A_DECISION);
    let seen = |at| carried(runner.world(), scout, at).expect("it saw the pit");
    assert_eq!(i32::from(seen(pit).what.top), down_to);
    let under = runner.world().voxels().get([pit[0], pit[1], down_to - 1]);
    assert_eq!(under, Some(Material::STONE), "stone lies under it");
    assert_eq!(seen(beside).what.material, Material::DIRT.raw());
    assert_eq!(seen(pit).what.material, seen(beside).what.material);
}

/// Decided: a unit's list is full at `sensing.unit_ground_room` columns. It
/// learns no more, and what it knows it keeps, each column it could not learn
/// counted.
#[test]
fn a_full_unit_learns_no_more_and_it_is_counted() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let home = core(runner.world(), OURS);
    let by = on(runner.world(), at);
    let scout = unit(runner.world_mut(), home, UnitKind::Scout, by);
    raise(&mut runner, &[[at[0] + 1, at[1]]]);
    held(&mut runner, scout, by, A_DECISION);
    let known = |world: &World| carried(world, scout, [at[0] + 1, at[1]]).map(|row| row.what);
    let first = known(runner.world());
    assert!(first.is_some());
    assert_eq!(runner.world().grounds().unlearnt(), 0);
    let room = runner.world().rules().sensing().unit_ground_room.get();
    let around: Vec<[i32; 2]> = (-6..=6)
        .flat_map(|dx| (2..=9).map(move |dy| [at[0] + dx, at[1] + dy]))
        .collect();
    raise(&mut runner, &around);
    held(&mut runner, scout, by, A_DECISION);
    let list = runner.world().ground_carried_by(scout).expect("a list");
    assert_eq!(list.columns().len(), usize::try_from(room).unwrap());
    assert!(runner.world().grounds().unlearnt() > 0);
    assert_eq!(known(runner.world()), first);
}

/// Decided: a group's list is full at `sensing.group_ground_room` columns, and
/// the one seen longest ago makes way for one more, counted: here the far
/// columns a scout brought home, which the Stake cannot see again. What is in
/// its sight is seen again each look, so a group in sight of more than it can
/// hold lets go of one a look and sensor, and not of its whole list.
#[test]
fn a_full_group_drops_the_column_seen_longest_ago_and_counts_it() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    level(&mut runner, at, 12);
    let place = on(runner.world(), at);
    let post = stake(runner.world_mut(), OURS, place);
    play(&mut runner, A_DECISION, &mut Vec::new());
    let far = [at[0] - 60, at[1]];
    let away = on(runner.world(), far);
    let scout = unit(runner.world_mut(), post, UnitKind::Scout, place);
    held(&mut runner, scout, away, A_DECISION);
    let brought = [far[0] + 2, far[1]];
    raise(&mut runner, &[brought]);
    held(&mut runner, scout, away, A_DECISION);
    held(&mut runner, scout, place, A_DECISION);
    let keeps = |world: &World| {
        let list = world.ground_kept_at(post).expect("a list");
        let column = number(world, brought);
        list.columns().iter().any(|row| row.column == column)
    };
    assert!(keeps(runner.world()), "the scout told it");

    let room = usize::try_from(rules().sensing().group_ground_room.get()).unwrap();
    let around: Vec<[i32; 2]> = (-9..=9)
        .flat_map(|dx| (-9..=9).map(move |dy| [at[0] + dx, at[1] + dy]))
        .collect();
    raise(&mut runner, &around);
    play(&mut runner, A_DECISION, &mut Vec::new());
    let world = runner.world();
    let list = world.ground_kept_at(post).expect("a list");
    assert_eq!(list.columns().len(), room, "{} raised", around.len());
    assert!(!keeps(world), "it made way");
    let dropped = world.grounds().dropped();
    assert!(dropped > 0, "and was counted");
    play(&mut runner, 10 * A_DECISION, &mut Vec::new());
    let since = runner.world().grounds().dropped() - dropped;
    // Two sensors, the Stake and the scout, and a look every five ticks.
    assert!(since <= 2 * 10 * 3, "one a look and sensor: {since}");
}

/// A match whose ground, queue, seen cells, unit's list and group's list all
/// hold something.
fn a_full_save() -> (Runner, Snapshot) {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let home = core(runner.world(), OURS);
    let (post, _) = a_survey(runner.world_mut(), at);
    let stands = on(runner.world(), at);
    unit(runner.world_mut(), post, UnitKind::Scout, stands);
    let [hx, hy, _] = at_stake(runner.world(), home).map(Fx::floor_voxels);
    raise(&mut runner, &[[hx + 4, hy], [at[0] + 3, at[1]]]);
    play(&mut runner, 500, &mut Vec::new());
    // A raider in the field with a bump of its own, and one that brings the
    // seat news of several clusters on the save's own tick.
    let world = runner.world_mut();
    let [by, corner] = [[at[0], at[1] + 60], at.map(|c| c.div_euclid(32) * 32 - 32)];
    let place = on(world, by);
    let raider = unit(world, home, UnitKind::Raider, place);
    let place_two = on(world, corner);
    let brings = unit(world, home, UnitKind::Scout, place_two);
    let mut bumps: Vec<[i32; 2]> = [[-2, -2], [2, -2], [-2, 2], [2, 2]]
        .map(|[dx, dy]| [corner[0] + dx, corner[1] + dy])
        .to_vec();
    bumps.push([by[0] + 2, by[1]]);
    raise(&mut runner, &bumps);
    for _ in 0..A_DECISION {
        assert!(runner.world_mut().place_unit_directly(raider, place));
        held(&mut runner, brings, place_two, 1);
    }
    let core_at = at_stake(runner.world(), home);
    while ground(runner.world(), OURS).waiting().is_empty() {
        assert!(runner.world_mut().place_unit_directly(raider, place));
        held(&mut runner, brings, core_at, 1);
    }
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    let file = &save.ground;
    assert!(!file.told.is_empty() && !file.queued.is_empty() && !file.seen.is_empty());
    for (whose, blocks) in [("a unit", &file.units), ("a group", &file.groups)] {
        assert!(
            !blocks.rows.is_empty() && !blocks.seen.is_empty(),
            "{whose}"
        );
    }
    assert!(!file.units.explored.is_empty() || !file.groups.explored.is_empty());
    (runner, save)
}

/// The ground is saved and hashed (AGENTS.md section 4.8). A restore takes every
/// cluster's digest afresh, so a write that had not marked its cluster would
/// part the two hashes here (its must-trip twin, which skips the mark, is
/// `ground.rs`'s `a_write_that_skips_the_mark_is_found`); and it works out the
/// columns that differ again, each as the running match has it.
#[test]
fn the_ground_round_trips_and_every_write_marks_its_cluster() {
    let (mut runner, save) = a_full_save();
    let bytes = save.to_bytes().expect("the snapshot encodes");
    let save = Snapshot::from_bytes(&bytes).expect("the bytes decode");
    let mut back = resumed(&save, 2).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(back.world().state_hash(), runner.world().state_hash());
    let again = Snapshot::capture(back.world()).expect("between ticks");
    assert_eq!(again.ground, save.ground);
    for seat in [OURS, THEIRS] {
        let [one, other] = [runner.world(), back.world()].map(|world| ground(world, seat));
        assert_eq!(one.digest(), other.digest());
        assert!(
            (0..one.grid().columns()).all(|column| one.differs(column) == other.differs(column)
                && one.column(column) == other.column(column)),
            "seat {seat:?}'s differing columns"
        );
    }
    for _ in 0..300 {
        let [one, two] = [&mut runner, &mut back].map(|runner| {
            let report = runner.step().expect("a tick").expect("in the Push");
            runner.clear_events();
            report.hash
        });
        assert_eq!(one, two, "the resumed run parted from the saved one");
    }
}

/// What [`a_match_resumes_alike_from_every_tick`] does before the tick `at` of
/// its run: a raider held in the open and a second one fielded there and at the
/// core, a pit, and two falls, each on the tick between two decisions it names.
struct Script {
    home: BeaconId,
    post: BeaconId,
    raider: UnitId,
    place: [Fx; 3],
    stands: [Fx; 3],
    pit: [i32; 3],
}

impl Script {
    /// The ticks of three decision intervals, the first of them a decision.
    const TICKS: u32 = 15;

    fn before(&self, runner: &mut Runner, at: u32) {
        let world = runner.world_mut();
        let falls = |target: DamageTarget| DamageOrder {
            target,
            amount: Damage::new(1_000_000).expect("a positive amount"),
            by: THEIRS,
            source: None,
        };
        let edit = |at: [i32; 3]| VoxelEdit::Set {
            at,
            material: Material::AIR,
            by: None,
        };
        match at {
            0 => world.request_voxel_edit(edit(self.pit)).expect("filed"),
            // Made between two decisions, in the open and at the core, beside
            // ground that changed since the last.
            6 => {
                let [x, y, z] = self.pit;
                let deeper = edit([x, y, z - 1]);
                world.request_voxel_edit(deeper).expect("filed");
                unit(world, self.home, UnitKind::Raider, self.place);
                unit(world, self.home, UnitKind::Scout, self.stands);
            }
            11 => world
                .request_damage(falls(DamageTarget::Unit(self.raider)))
                .expect("filed"),
            12 => world
                .request_damage(falls(DamageTarget::Beacon(self.post)))
                .expect("filed"),
            _ => {}
        }
        if at < 11 {
            assert!(world.place_unit_directly(self.raider, self.place), "put");
        }
    }

    /// Play the tick `at` on `runner`, and answer its hash.
    fn play(&self, runner: &mut Runner, at: u32) -> u64 {
        self.before(runner, at);
        let report = runner.step().expect("a tick").expect("in the Push");
        runner.clear_events();
        report.hash
    }
}

/// A match resumed from a save taken after any tick runs as the one saved does
/// (AGENTS.md section 4.8), a unit's list being empty at the save or not. The
/// seats look at the ground between two decisions, so what a look asks must be
/// in the save whichever tick it is taken on.
#[test]
fn a_match_resumes_alike_from_every_tick() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let home = core(runner.world(), OURS);
    let place = on(runner.world(), at);
    let stands = at_stake(runner.world(), home);
    let post_at = on(runner.world(), [at[0], at[1] + 40]);
    let post = stake(runner.world_mut(), OURS, post_at);
    let raider = unit(runner.world_mut(), home, UnitKind::Raider, place);
    // Its seat is told of the cells about the pit, so that back out there it
    // carries nothing until the pit is dug.
    for by in [place, stands, place] {
        held(&mut runner, raider, by, 20);
    }
    assert!(runner.world().ground_carried_by(raider).is_none());
    let pit = [at[0] + 2, at[1]];
    let script = Script {
        home,
        post,
        raider,
        place,
        stands,
        pit: [pit[0], pit[1], top(runner.world(), pit)],
    };
    let fresh = world_of(2, LONG);
    let mut resumed: Vec<(u32, Runner)> = Vec::new();
    for at in 0..Script::TICKS {
        let hash = script.play(&mut runner, at);
        assert_eq!(runner.world().is_decision_tick(), at.is_multiple_of(5));
        for (from, back) in &mut resumed {
            let again = script.play(back, at);
            assert_eq!(again, hash, "saved after tick {from}, parted on tick {at}");
        }
        let save = Snapshot::capture(runner.world()).expect("between ticks");
        let mut back = Runner::new(fresh.clone()).unwrap_or_else(|error| panic!("{error}"));
        back.restore(&save)
            .unwrap_or_else(|error| panic!("saved after tick {at}: {error}"));
        back.clear_events();
        assert_eq!(back.world().state_hash(), hash);
        resumed.push((at, back));
        if at == 2 {
            let carries = carried(runner.world(), raider, pit);
            assert!(carries.is_some(), "it saw the pit since the decision");
        }
    }
    let beacons = runner.world().beacons();
    let row = beacons.row_of(post).ok();
    assert!(
        row.is_none_or(|row| !beacons.stands(row.index())),
        "the post fell"
    );
}

/// A save no run writes is refused by the part of it that is wrong: a list kept
/// for another unit, one past its room, and rows that disagree. (What the
/// tables themselves refuse is `ground.rs`'s
/// `a_snapshot_no_run_writes_is_refused`.)
#[test]
fn a_restore_refuses_a_ground_no_run_writes() {
    let (runner, save) = a_full_save();
    let refused = |what: &str, part: &str, bend: &dyn Fn(&mut Snapshot)| {
        let mut save = save.clone();
        bend(&mut save);
        let Err(error) = resumed(&save, 2) else {
            panic!("{what} was restored");
        };
        assert!(error.contains(part), "{what}: {error}");
    };
    let sensing = runner.world().rules().sensing();
    let (unit_room, group_room) = (sensing.unit_ground_room, sensing.group_ground_room);
    refused("another unit's list", "ground_units", &|save| {
        let kept = save.ground.units.key.iter_mut();
        for key in kept.filter(|key| **key != u32::MAX) {
            *key += 1;
        }
    });
    let over = |blocks: &mut pharmakos_sim::snapshot::GroundBlocksFile, room: u32| {
        let kept = blocks.len.iter().position(|len| *len > 0).expect("a list");
        let first = blocks.rows[0];
        let before = blocks.len[..kept].iter().sum::<u32>();
        assert_eq!(before, 0);
        let held = blocks.len[kept];
        blocks.rows.drain(..usize::try_from(held).unwrap());
        for column in (0..=room).rev() {
            let row = (column, first.1, first.2, first.3, first.4, first.5);
            blocks.rows.insert(0, row);
        }
        blocks.len[kept] = room + 1;
    };
    refused("a unit's list past its room", "ground_units", &|save| {
        over(&mut save.ground.units, unit_room.get());
    });
    refused("a group's list past its room", "ground_groups", &|save| {
        over(&mut save.ground.groups, group_room.get());
    });
    refused("a count its rows do not fill", "ground_groups", &|save| {
        save.ground.groups.rows.pop();
    });
    refused("a queue with no order", "ground_order", &|save| {
        save.ground.order.clear();
    });
    refused("a column told twice", "ground_told", &|save| {
        let row = save.ground.told[0];
        save.ground.told.insert(0, row);
    });
}

/// A save whose units' ways no run writes is refused: a row no unit holds, a
/// unit shut in since no tick. (What the ways refuse of themselves is
/// `pathing/ways.rs`'s `parts_no_run_writes_are_refused`.)
#[test]
fn a_restore_refuses_the_ways_of_a_unit_no_table_holds() {
    let (runner, save) = a_full_save();
    let past = runner.world().units().len();
    let refused = |what: &str, bend: &dyn Fn(&mut Snapshot)| {
        let mut save = save.clone();
        bend(&mut save);
        let Err(error) = resumed(&save, 2) else {
            panic!("{what} was restored");
        };
        assert!(error.contains("unit_ways"), "{what}: {error}");
    };
    refused("a border closed to no unit", &|save| {
        save.ways.closed.push((past, 0));
    });
    refused("news of no unit", &|save| save.ways.news.push(past));
    refused("a unit shut in since no tick", &|save| {
        save.unit_walk_state[0] = WalkState::Sealed.id();
        save.ways.shut.clear();
    });
}

/// A wall too high to climb across the way of whoever walks east from `at`:
/// the columns `ahead` of it, `reach` to either side.
fn bar(world: &World, at: [i32; 2], ahead: i32, reach: i32) -> Vec<([i32; 3], Material)> {
    let mut edits = Vec::new();
    for dy in -reach..=reach {
        let [x, y] = [at[0] + ahead, at[1] + dy];
        let top = top(world, [x, y]);
        edits.extend((1..=4).map(|z| ([x, y, top + z], Material::STONE)));
    }
    edits
}

/// File `edits` between two ticks: the next one makes them.
fn filed(runner: &mut Runner, edits: &[([i32; 3], Material)]) {
    for &(at, material) in edits {
        let by = None;
        let edit = VoxelEdit::Set { at, material, by };
        runner.world_mut().request_voxel_edit(edit).expect("filed");
    }
}

/// Ruled: a unit that meets what it did not expect learns it, and its seat does
/// not until the unit reports. The wall goes up under the commander's next
/// step on each tick of a decision interval in turn, so that no look can be
/// what taught it.
#[test]
fn a_unit_learns_the_wall_it_bumps_into_and_its_seat_does_not() {
    for wait in 0..5 {
        let mut runner = pushing(world_of(2, LONG));
        let at = field(runner.world());
        level(&mut runner, at, 12);
        let commander = runner.world().commander_of(OURS).expect("a commander");
        let row = commander.raw();
        let from = on(runner.world(), [at[0] - 8, at[1]]);
        assert!(runner.world_mut().place_unit_directly(commander, from));
        let to = on(runner.world(), [at[0] + 10, at[1]]);
        runner.world_mut().send_unit_directly(row, to);
        play(&mut runner, 30 + wait, &mut Vec::new());
        let stands = runner.world().units().positions()[0];
        let stands = [stands[0].floor_voxels(), stands[1].floor_voxels()];
        let wall = bar(runner.world(), stands, 1, 3);
        filed(&mut runner, &wall);
        let mut met = None;
        for _ in 0..20 {
            play(&mut runner, 1, &mut Vec::new());
            let world = runner.world();
            if let Some(refused) = world.router().refused().first().copied() {
                assert_eq!(refused.unit, row);
                met = Some((world.tick().raw(), world.surface().coord_of(refused.to)));
                break;
            }
        }
        let (tick, (x, y)) = met.expect("the ground refuses a step");
        let learnt = carried(runner.world(), commander, [x, y]).expect("it learnt the column");
        assert_eq!(learnt.seen, tick, "as it met it");
        assert_eq!(i32::from(learnt.what.top), top(runner.world(), [x, y]));
        assert_eq!(told(runner.world(), [x, y]), None, "and told nobody");
    }
}

/// Decided: a charge teaches the force that planted it what it cut, wherever
/// the raiders stand, and nobody else.
#[test]
fn a_charge_teaches_its_force_the_columns_it_cut() {
    let mut runner = pushing(world_of(2, LONG));
    let at = field(runner.world());
    let post = {
        let by = on(runner.world(), [at[0] - 60, at[1]]);
        stake(runner.world_mut(), OURS, by)
    };
    let home = core(runner.world(), OURS);
    let by = on(runner.world(), [at[0], at[1] + 60]);
    let raider = unit(runner.world_mut(), post, UnitKind::Raider, by);
    let other = unit(runner.world_mut(), home, UnitKind::Raider, by);
    let [x, y] = at;
    let footing = top(runner.world(), at) - 2;
    let charge = Charge {
        beacon: post,
        seat: OURS,
        centre: [x, y, footing],
        fires_at: runner.world().tick().raw() + 1,
    };
    let planted = runner.world_mut().plant_charge_directly(charge);
    planted.expect("a charge");
    held(&mut runner, raider, by, 2);
    let world = runner.world();
    assert_eq!(top(world, at), footing, "the ground is cut");
    let learnt = carried(world, raider, at).expect("its force learns of it");
    assert_eq!(i32::from(learnt.what.top), footing);
    assert!(carried(world, other, at).is_none());
    assert_eq!(told(world, at), None);
}
