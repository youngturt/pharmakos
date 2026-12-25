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

use pharmakos_sim::attack::{Aim, AttackSettings, Charge, Phase};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::features::FeatureKind;
use pharmakos_sim::ground::{Learnt, SeatGround};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Money};
use pharmakos_sim::pathing::router::WalkState;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::site::WallBox;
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
/// Its free fire.
const FREE_FIRE: u8 = 3;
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
    world_by(rules(), seats, segment_ms)
}

fn world_by(rules: RulesTable, seats: u32, segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats,
        rules,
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

/// What brings the ground within `reach` columns of `at` to its height.
fn levelled(world: &World, at: [i32; 2], reach: i32) -> Vec<([i32; 3], Material)> {
    let level = top(world, at);
    let mut edits = Vec::new();
    for x in (at[0] - reach)..=(at[0] + reach) {
        for y in (at[1] - reach)..=(at[1] + reach) {
            let top = top(world, [x, y]);
            edits.extend(((top + 1)..=level).map(|z| ([x, y, z], Material::STONE)));
            edits.extend(((level + 1)..=top).map(|z| ([x, y, z], Material::AIR)));
        }
    }
    edits
}

/// Bring the ground within `reach` columns of `at` to one height, and answer it.
fn level(runner: &mut Runner, at: [i32; 2], reach: i32) -> i32 {
    let edits = levelled(runner.world(), at, reach);
    set_voxels(runner, &edits);
    top(runner.world(), at)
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

/// Ruled: news comes to a Stake by cable or on foot. A raider that stands at its
/// Stake when a charge of the Stake's goes off far away learns nothing of the
/// cut, so neither does the Stake, in touch or not, until one that was out there
/// comes to it.
#[test]
fn a_cut_nobody_at_the_stake_saw_waits_for_a_raider_to_come_home() {
    for in_touch in [true, false] {
        let mut runner = pushing(world_of(2, LONG));
        let at = field(runner.world());
        let post = if in_touch {
            core(runner.world(), OURS)
        } else {
            let by = on(runner.world(), [at[0] - 60, at[1]]);
            stake(runner.world_mut(), OURS, by)
        };
        let [far, home] = [
            on(runner.world(), [at[0], at[1] + 60]),
            at_stake(runner.world(), post),
        ];
        let out = unit(runner.world_mut(), post, UnitKind::Raider, far);
        let stays = unit(runner.world_mut(), post, UnitKind::Raider, home);
        let hold = |runner: &mut Runner, out_at: [Fx; 3], ticks: u32| {
            for _ in 0..ticks {
                assert!(runner.world_mut().place_unit_directly(out, out_at));
                held(runner, stays, home, 1);
            }
        };
        hold(&mut runner, far, 2 * A_DECISION);
        let charge = Charge {
            beacon: post,
            seat: OURS,
            centre: [at[0], at[1], top(runner.world(), at) - 2],
            fires_at: runner.world().tick().raw() + 1,
        };
        let planted = runner.world_mut().plant_charge_directly(charge);
        planted.expect("a charge");
        hold(&mut runner, far, 2 * A_DECISION);
        let heard = |world: &World| {
            let kept = world.ground_kept_at(post).is_some_and(|list| {
                let column = number(world, at);
                list.columns().iter().any(|row| row.column == column)
            });
            kept || told(world, at).is_some()
        };
        assert!(
            carried(runner.world(), out, at).is_some(),
            "it was out there"
        );
        assert!(
            !heard(runner.world()),
            "in touch {in_touch}: nobody told it"
        );
        hold(&mut runner, home, 2 * A_DECISION);
        assert!(heard(runner.world()), "in touch {in_touch}: now it did");
    }
}

/// Decided: a charge teaches the raiders in the field of the force that planted
/// it what it cut, wherever they stand, and nobody else.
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

// ---------------------------------------------------------------------------
// The walk by the seat's own ground (M7's `sense1c-walk`)
// ---------------------------------------------------------------------------

/// The ticks a unit shut in stands before it asks again.
fn shut_in_wait() -> u32 {
    rules().sensing().shut_in_wait_ticks.get()
}

/// The unit table's row of `unit`, by which the router knows it.
fn row(world: &World, unit: UnitId) -> u32 {
    world.units().row_of(unit).expect("a unit").raw()
}

/// The column `unit` stands on.
fn stands(world: &World, unit: UnitId) -> [i32; 2] {
    let row = world.units().row_of(unit).expect("a unit").index();
    let [x, y, _] = world.units().positions()[row];
    [x.floor_voxels(), y.floor_voxels()]
}

/// The columns of the route `unit` walks.
fn route_of(world: &World, unit: UnitId) -> Vec<[i32; 2]> {
    let route = world.router().route(row(world, unit)).iter();
    route.map(|node| place(world, *node)).collect()
}

/// A Push in which seat 0's commander stands `from` columns from the middle of a
/// floor of one height, `reach` columns every way, that its seat knows of.
fn on_a_floor(reach: i32, from: [i32; 2]) -> (Runner, UnitId, [i32; 2]) {
    let mut runner = pushing(world_of(2, LONG));
    let at = field(runner.world());
    level(&mut runner, at, reach);
    runner.world_mut().know_ground_directly(OURS);
    let commander = runner.world().commander_of(OURS).expect("a commander");
    let by = on(runner.world(), [at[0] + from[0], at[1] + from[1]]);
    assert!(runner.world_mut().place_unit_directly(commander, by));
    (runner, commander, at)
}

/// Send `unit` to the column `to` and play the tick that serves its route.
fn sent(runner: &mut Runner, unit: UnitId, to: [i32; 2]) {
    let to = on(runner.world(), to);
    let row = row(runner.world(), unit);
    runner.world_mut().send_unit_directly(row, to);
    play(runner, 1, &mut Vec::new());
}

/// Play until `done`, for at most `ticks`; the ticks it took.
fn play_until(runner: &mut Runner, ticks: u32, done: impl Fn(&World) -> bool) -> Option<u32> {
    (1..=ticks).find(|_| {
        play(runner, 1, &mut Vec::new());
        done(runner.world())
    })
}

/// Ruled: a unit walks on what its seat knows. The way it is served crosses a
/// wall nobody told its seat of; it walks to it, meets it, and finds its way
/// round; and the seat is told by it when it is home, and not before.
#[test]
fn a_unit_walks_to_a_wall_its_seat_never_saw() {
    let (mut runner, commander, at) = on_a_floor(20, [-16, 0]);
    let wall = bar(runner.world(), at, 0, 8);
    set_voxels(&mut runner, &wall);
    let to = [at[0] + 16, at[1]];
    sent(&mut runner, commander, to);
    let crosses = |route: &[[i32; 2]]| {
        let on_it = |column: &&[i32; 2]| column[0] == at[0] && (column[1] - at[1]).abs() <= 8;
        route.iter().find(on_it).copied()
    };
    let through = crosses(&route_of(runner.world(), commander)).expect("the way it knows");
    assert_eq!(runner.world().ways().counts().refused, 0);
    let arrived = play_until(&mut runner, 1_500, |world| stands(world, commander) == to);
    let counts = runner.world().ways().counts();
    assert!(arrived.is_some(), "it comes round: {counts:?}");
    assert!(counts.refused > 0, "it met the wall: {counts:?}");
    assert!(counts.found > 0, "and looked round for the way: {counts:?}");
    assert_eq!(
        told(runner.world(), through),
        None,
        "its seat has not heard"
    );
}

/// Ruled: what a unit met joins its seat's ground when the unit reports, and the
/// next to walk there goes round.
#[test]
fn the_seat_learns_it_when_the_unit_is_home() {
    let (mut runner, commander, at) = on_a_floor(20, [-6, 0]);
    let wall = bar(runner.world(), at, 0, 3);
    set_voxels(&mut runner, &wall);
    sent(&mut runner, commander, [at[0] + 6, at[1]]);
    let met = play_until(&mut runner, 400, |world| world.ways().counts().refused > 0);
    assert!(met.is_some(), "it meets the wall");
    assert!(carried(runner.world(), commander, at).is_some());
    assert_eq!(told(runner.world(), at), None);
    let home = at_stake(runner.world(), core(runner.world(), OURS));
    held(&mut runner, commander, home, A_DECISION);
    let heard = told(runner.world(), at).expect("it told its Stake");
    assert_eq!(i32::from(heard.what.top), top(runner.world(), at));
    assert!(runner.world().ground_carried_by(commander).is_none());
    play(&mut runner, A_DECISION, &mut Vec::new());
    let by = on(runner.world(), [at[0] - 6, at[1]]);
    assert!(runner.world_mut().place_unit_directly(commander, by));
    let refused = runner.world().ways().counts().refused;
    sent(&mut runner, commander, [at[0] + 6, at[1]]);
    let to = [at[0] + 6, at[1]];
    let arrived = play_until(&mut runner, 400, |world| stands(world, commander) == to);
    assert!(arrived.is_some());
    assert_eq!(runner.world().ways().counts().refused, refused);
}

/// Decided: each seat walks by its own ground. Of two commanders sent the same
/// way at once, the one whose seat was told of the wall goes round it, and the
/// other goes to it.
#[test]
fn two_seats_walk_the_same_ground_by_different_ways() {
    let (mut runner, ours, at) = on_a_floor(20, [-16, 0]);
    runner.world_mut().know_ground_directly(THEIRS);
    let wall = bar(runner.world(), at, 0, 8);
    set_voxels(&mut runner, &wall);
    runner.world_mut().know_ground_directly(OURS);
    let theirs = runner.world().commander_of(THEIRS).expect("a commander");
    let by = on(runner.world(), [at[0] - 16, at[1]]);
    for commander in [ours, theirs] {
        assert!(runner.world_mut().place_unit_directly(commander, by));
        let row = row(runner.world(), commander);
        let to = on(runner.world(), [at[0] + 16, at[1]]);
        runner.world_mut().send_unit_directly(row, to);
    }
    play(&mut runner, 1, &mut Vec::new());
    let past = |unit| {
        let route = route_of(runner.world(), unit);
        assert_eq!(route.last(), Some(&[at[0] + 16, at[1]]));
        let over = route.iter().find(|column| column[0] == at[0]);
        (over.expect("it passes the wall's line")[1] - at[1]).abs()
    };
    assert!(past(ours) > 8, "round its end: {}", past(ours));
    assert!(past(theirs) <= 8, "into it: {}", past(theirs));
}

/// The middle of a cell in the middle of the map, far from every core.
const MIDDLE: [i32; 2] = [200, 200];

/// A match in which seat 0 has seen nothing but the cells of `seen`, and seat 1
/// nothing at all.
fn having_seen(seen: &[u32]) -> Runner {
    let runner = pushing(world_of(2, LONG));
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let mut cells: Vec<(u8, u32)> = seen.iter().map(|cell| (OURS.raw(), *cell)).collect();
    cells.sort_unstable();
    cells.dedup();
    save.ground.seen = cells;
    resumed(&save, 2).unwrap_or_else(|error| panic!("{error}"))
}

/// The cells a walk from `from` to `to`, four cells apart along x, keeps in
/// sight when it goes by the row of cells beside its own.
fn a_way_beside(from: [i32; 2], to: [i32; 2]) -> Vec<u32> {
    let along = (from[0]..=to[0]).map(|x| cell([x, from[1] + 16]));
    let ends = [from, to].map(cell);
    along.chain(ends).collect()
}

/// What the walk of `route` costs at each step's own cost, and what it costs
/// seat 0 with the fog price on ground it has never seen.
fn costs(world: &World, route: &[[i32; 2]]) -> (i32, i32) {
    let graph = world.graph(OURS).expect("seat 0 plays");
    let node = |at: [i32; 2]| world.surface().node_of(at[0], at[1]).expect("on the map");
    route.windows(2).fold((0, 0), |(clear, priced), step| {
        let (from, to) = (node(step[0]), node(step[1]));
        let own = graph.surface.step_cost_between(from, to).expect("a step");
        (clear + own, priced + graph.price.step(from, to, own).0)
    })
}

/// Decided: the fog price steers a route. Sent across ground never seen beside
/// ground it has seen, a unit goes by the ground seen where that is cheaper; one
/// whose seat has seen neither goes straight.
#[test]
fn a_route_goes_round_ground_never_seen_where_it_is_cheaper() {
    let [mx, my] = MIDDLE;
    let (from, to) = ([mx - 40, my], [mx + 40, my]);
    let served = |seen: &[u32]| {
        let mut runner = having_seen(seen);
        let commander = runner.world().commander_of(OURS).expect("a commander");
        let by = on(runner.world(), from);
        assert!(runner.world_mut().place_unit_directly(commander, by));
        sent(&mut runner, commander, to);
        let route = route_of(runner.world(), commander);
        assert_eq!(route.last(), Some(&to));
        (runner, route)
    };
    let beside = a_way_beside(from, to);
    let (_, straight) = served(&[]);
    let (runner, round) = served(&beside);
    let over = |route: &[[i32; 2]]| {
        let unseen = route.iter().filter(|at| !beside.contains(&cell(**at)));
        unseen.count()
    };
    assert!(
        over(&round) * 2 < over(&straight),
        "{} columns of ground never seen against {}",
        over(&round),
        over(&straight)
    );
    let (own, priced) = costs(runner.world(), &round);
    let (own_straight, priced_straight) = costs(runner.world(), &straight);
    assert!(own > own_straight, "it is the longer way");
    assert!(priced < priced_straight, "and the cheaper to its seat");
}

/// Decided: the estimate and the walk are one. Over ground never seen the seat
/// is quoted the fog price of the very route its unit is served; and nobody
/// walks slower over it: the unit arrives on the tick the route's own cost says.
#[test]
fn the_estimate_and_the_units_route_agree_over_unseen_ground() {
    use pharmakos_sim::pathing::estimate::{Speed, estimate};
    let [mx, my] = MIDDLE;
    let mut fogged = 0;
    for (from, to) in [
        ([mx - 40, my], [mx + 40, my]),
        ([mx, my - 40], [mx + 8, my + 40]),
        ([mx - 12, my - 6], [mx + 9, my + 5]),
    ] {
        let mut runner = having_seen(&a_way_beside(from, to));
        let world = runner.world();
        let graph = world.graph(OURS).expect("seat 0 plays");
        let node = |at: [i32; 2]| world.surface().node_of(at[0], at[1]).expect("on the map");
        let quoted = estimate(
            graph.surface,
            graph.clusters,
            &mut world.new_scratch().expect("a scratch"),
            node(from),
            node(to),
            graph.price.fog(),
            Speed::commander_of(world),
        )
        .expect("the scratch serves")
        .expect("a way");
        let commander = world.commander_of(OURS).expect("a commander");
        let by = on(world, from);
        assert!(runner.world_mut().place_unit_directly(commander, by));
        sent(&mut runner, commander, to);
        let (own, priced) = costs(runner.world(), &route_of(runner.world(), commander));
        assert_eq!(quoted.cost, priced, "{from:?} to {to:?}");
        fogged += u32::from(quoted.fogged);
        let speed = Speed::commander_of(runner.world()).cost_per_second;
        let due = pharmakos_sim::pathing::estimate::ticks_for_cost(own, speed);
        let bound = u32::try_from(quoted.ticks).expect("fits");
        let took = play_until(&mut runner, bound, |world| {
            world.router().arrived().contains(&row(world, commander))
        });
        let took = took.map(|ticks| i32::try_from(ticks).expect("fits"));
        assert_eq!(took, due, "at each step's own cost, within {bound}");
    }
    assert!(fogged >= 2, "over ground never seen");
}

/// Decided: no fog price is walked. Over ground its seat has seen and over
/// ground it has not, a unit arrives on the tick each step's own cost says.
#[test]
fn nobody_walks_slower_over_it() {
    use pharmakos_sim::pathing::estimate::{Speed, ticks_for_cost};
    let [mx, my] = MIDDLE;
    let (from, to) = ([mx - 10, my], [mx + 10, my]);
    for knows in [false, true] {
        let mut runner = having_seen(&[]);
        if knows {
            runner.world_mut().know_ground_directly(OURS);
        }
        let commander = runner.world().commander_of(OURS).expect("a commander");
        let by = on(runner.world(), from);
        assert!(runner.world_mut().place_unit_directly(commander, by));
        sent(&mut runner, commander, to);
        let (own, priced) = costs(runner.world(), &route_of(runner.world(), commander));
        assert_eq!(own < priced, !knows, "the price is on ground never seen");
        let speed = Speed::commander_of(runner.world()).cost_per_second;
        let due = ticks_for_cost(own, speed).expect("a time");
        let took = play_until(&mut runner, 1_000, |world| stands(world, commander) == to);
        assert_eq!(took, u32::try_from(due).ok(), "known: {knows}");
    }
}

/// Play `ticks` ticks, and the ticks of them on which the unit in `row` was
/// served a search or any unit looked round.
fn asked(runner: &mut Runner, row: u32, ticks: u32) -> Vec<u32> {
    let mut on = Vec::new();
    for _ in 0..ticks {
        let looks = runner.world().ways().counts().looks;
        play(runner, 1, &mut Vec::new());
        let world = runner.world();
        let served = world.router().served_this_tick().contains(&row);
        if served || world.ways().counts().looks > looks {
            on.push(world.tick().raw());
        }
    }
    on
}

/// Decided: no walk is asked for ever without something new. A unit walled in
/// asks no more until its wait is over, and then again; and sooner when it is
/// shown a column that changed.
#[test]
fn a_unit_shut_in_asks_again_only_on_something_new_or_after_its_wait() {
    let (mut runner, commander, at) = on_a_floor(20, [0, 0]);
    let mut ring = Vec::new();
    for dy in -4..=4_i32 {
        for dx in -4..=4_i32 {
            if dx.abs().max(dy.abs()) == 4 {
                let [x, y] = [at[0] + dx, at[1] + dy];
                let top = top(runner.world(), [x, y]);
                ring.extend((1..=4).map(|z| ([x, y, top + z], Material::STONE)));
            }
        }
    }
    set_voxels(&mut runner, &ring);
    sent(&mut runner, commander, [at[0] + 14, at[1]]);
    let row = row(runner.world(), commander);
    let sealed = |world: &World| world.router().state(row) == WalkState::Sealed;
    let first = play_until(&mut runner, 1_000, sealed);
    assert!(first.is_some(), "it finds no way");
    // The rest of what stands about it comes into its sight at its next look.
    let _ = asked(&mut runner, row, A_DECISION);
    for _ in 0..2 {
        assert!(sealed(runner.world()));
        let since = runner.world().ways().shut_since(row).expect("shut in");
        let again = since + shut_in_wait();
        let left = again - runner.world().tick().raw();
        assert_eq!(asked(&mut runner, row, left), [again], "after its wait");
        assert!(play_until(&mut runner, 1_000, sealed).is_some());
        let _ = asked(&mut runner, row, A_DECISION);
    }
    // A column changes in its sight, and one that does not.
    raise(&mut runner, &[[at[0] + 14, at[1]]]);
    assert_eq!(asked(&mut runner, row, A_DECISION), []);
    raise(&mut runner, &[[at[0] + 2, at[1] + 2]]);
    assert!(!asked(&mut runner, row, A_DECISION).is_empty(), "news");
    assert!(play_until(&mut runner, 1_000, sealed).is_some());
    let _ = asked(&mut runner, row, A_DECISION);
    assert!(sealed(runner.world()));
    let left = shut_in_wait().div_euclid(2);
    assert_eq!(asked(&mut runner, row, left), [], "and no more");
}

/// The columns `half` from `at` on a side of the square about it.
fn square_round(at: [i32; 2], half: i32) -> Vec<[i32; 2]> {
    (-half..=half)
        .flat_map(|dy| (-half..=half).map(move |dx| [dx, dy]))
        .filter(|[dx, dy]| dx.abs().max(dy.abs()) == half)
        .map(|[dx, dy]| [at[0] + dx, at[1] + dy])
        .collect()
}

/// Stone too high to climb on each of `columns`.
fn walls_on(world: &World, columns: &[[i32; 2]]) -> Vec<([i32; 3], Material)> {
    let on = |at: &[i32; 2]| {
        let [x, y] = *at;
        let top = top(world, *at);
        (1..=4).map(move |z| ([x, y, top + z], Material::STONE))
    };
    columns.iter().flat_map(on).collect()
}

/// Send `unit` to `to` and play `ticks` ticks: on how many of them it asked for a
/// way, and on how many it was shut in.
fn asks_and_waits(runner: &mut Runner, unit: UnitId, to: [i32; 2], ticks: u32) -> (usize, u32) {
    sent(runner, unit, to);
    let row = row(runner.world(), unit);
    let (mut asks, mut waits) = (0, 0);
    for _ in 0..ticks {
        asks += asked(runner, row, 1).len();
        waits += u32::from(runner.world().ways().shut_since(row).is_some());
    }
    (asks, waits)
}

/// Decided: a column a unit has no room for is no news to it. A unit whose list
/// was full before it met the wall round it, at the corner of four clusters,
/// closes its borders and waits as any other does.
#[test]
fn a_unit_with_a_full_list_that_is_shut_in_waits() {
    for goal in [[-14, -14], [0, -14], [-14, 0], [14, 14]] {
        let (mut runner, commander, at) = on_a_floor(24, [-6, -1]);
        let middle = [at[0] - 6, at[1] - 1];
        assert_eq!(middle.map(|v| v.rem_euclid(32)), [0, 0], "a corner");
        let bumps: Vec<_> = (0..=5)
            .flat_map(|half| square_round(middle, half))
            .collect();
        raise(&mut runner, &bumps);
        play(&mut runner, 2 * A_DECISION, &mut Vec::new());
        let list = runner.world().ground_carried_by(commander).expect("a list");
        let room = runner.world().rules().sensing().unit_ground_room.get();
        assert_eq!(list.columns().len(), usize::try_from(room).unwrap());
        let ring = walls_on(runner.world(), &square_round(middle, 2));
        set_voxels(&mut runner, &ring);
        let to = [middle[0] + goal[0], middle[1] + goal[1]];
        let ticks = 10 * shut_in_wait();
        let (asks, waits) = asks_and_waits(&mut runner, commander, to, ticks);
        let counts = runner.world().ways().counts();
        assert!(counts.no_room > 0, "{goal:?}: {counts:?}");
        assert!(2 * waits > ticks, "{goal:?}: {waits} of {ticks}");
        assert!(asks <= 100, "{goal:?}: {asks} asks");
    }
}

/// The same of a unit at a Stake out of touch that sees more columns than its
/// group has room for: what the group learns by letting another go is no news.
#[test]
fn a_unit_shut_in_at_a_stake_with_a_full_list_waits() {
    let (mut runner, commander, at) = on_a_floor(24, [0, 0]);
    let place = on(runner.world(), at);
    let post = stake(runner.world_mut(), OURS, place);
    play(&mut runner, A_DECISION, &mut Vec::new());
    // A trench shuts it in, over which it sees.
    let mut trench = Vec::new();
    for [x, y] in square_round(at, 2) {
        let top = top(runner.world(), [x, y]);
        trench.extend((0..4).map(|z| ([x, y, top - z], Material::AIR)));
    }
    set_voxels(&mut runner, &trench);
    let bumps: Vec<_> = (3..=11).flat_map(|half| square_round(at, half)).collect();
    raise(&mut runner, &bumps);
    play(&mut runner, 2 * A_DECISION, &mut Vec::new());
    let room = runner.world().rules().sensing().group_ground_room.get();
    let list = runner.world().ground_kept_at(post).expect("a list");
    assert_eq!(list.columns().len(), usize::try_from(room).unwrap());
    let dropped = runner.world().grounds().dropped();
    let ticks = 10 * shut_in_wait();
    let to = [at[0] + 20, at[1]];
    let (asks, waits) = asks_and_waits(&mut runner, commander, to, ticks);
    assert!(runner.world().grounds().dropped() > dropped, "still full");
    assert!(2 * waits > ticks, "{waits} of {ticks}");
    assert!(asks <= 100, "{asks} asks");
}

/// Step `world`, outside a Push, `ticks` times: units walk where they were sent
/// and no program sends them anywhere else.
fn walk(world: &mut World, ticks: u32) {
    let mut enc = Enc::with_capacity(0);
    for _ in 0..ticks {
        world.step(&mut enc).expect("the tick runs");
    }
}

/// Send the unit `unit` to the column `to`.
fn send(world: &mut World, unit: UnitId, to: [i32; 2]) {
    let (row, to) = (row(world, unit), on(world, to));
    world.send_unit_directly(row, to);
}

/// Thirty floors of one height, each in a cluster of its own, that both seats
/// know of; a wall nobody saw across the middle of each; and a raider on each
/// of the first `ours` for seat 0 and on each of the next `theirs` for seat 1,
/// all sent across at once. The world is outside a Push, so nobody sees or tells
/// anything, and its cores carry thirty raiders.
fn thirty_floors(ours: usize, theirs: usize) -> (World, Vec<UnitId>) {
    let mut message = rules().message().clone();
    let power = message.power.as_mut().expect("a power block");
    power.core_surplus_kw = 100;
    power.map_ceiling_kw = 1_000;
    let powered = RulesTable::from_message(&message).expect("a table");
    let mut world = world_by(powered, 2, LONG);
    let floors: Vec<[i32; 2]> = (0..30)
        .map(|n: i32| [80 + (n % 6) * 40, 112 + n.div_euclid(6) * 40])
        .collect();
    let make = |world: &mut World, edits: Vec<([i32; 3], Material)>| {
        for edits in edits.chunks(256) {
            for &(at, material) in edits {
                let by = None;
                let edit = VoxelEdit::Set { at, material, by };
                world.request_voxel_edit(edit).expect("filed");
            }
            walk(world, 1);
        }
    };
    for at in &floors {
        let edits = levelled(&world, *at, 6);
        make(&mut world, edits);
    }
    world.know_ground_directly(OURS);
    world.know_ground_directly(THEIRS);
    for at in &floors {
        let edits = bar(&world, *at, 1, 4);
        make(&mut world, edits);
    }
    let seats = [OURS].repeat(ours);
    let seats = seats.into_iter().chain([THEIRS].repeat(theirs));
    let mut raiders = Vec::new();
    for (seat, at) in seats.zip(&floors) {
        let (home, by) = (core(&world, seat), on(&world, [at[0] - 3, at[1]]));
        let raider = world.field_unit(seat, home, UnitKind::Raider, by);
        raiders.push(raider.expect("a raider"));
    }
    for (raider, at) in raiders.iter().zip(&floors) {
        send(&mut world, *raider, [at[0] + 5, at[1]]);
    }
    (world, raiders)
}

/// The units of `raiders` that wait to look round.
fn looking(world: &World, raiders: &[UnitId]) -> usize {
    let state = |unit: &&UnitId| world.router().state(row(world, **unit));
    let looks = |unit: &&UnitId| state(unit) == WalkState::Looking;
    raiders.iter().filter(looks).count()
}

/// Decided: `sensing.surprise_searches_per_tick` bounds the looks round of a
/// tick, for all the seats together, with thirty units refused at once; and
/// every one of them has its turn.
#[test]
fn no_more_than_the_rows_searches_run_in_a_tick() {
    let row = u64::from(rules().sensing().surprise_searches_per_tick.get());
    let (mut world, raiders) = thirty_floors(15, 15);
    let (mut most, mut waiting) = (0, 0);
    for _ in 0..400 {
        let before = world.ways().counts().looks;
        walk(&mut world, 1);
        most = most.max(world.ways().counts().looks - before);
        waiting = waiting.max(looking(&world, &raiders));
    }
    let counts = world.ways().counts();
    println!("thirty refused at once: {counts:?}, {waiting} waiting together");
    assert!(waiting >= 25, "refused at once: {waiting}");
    assert_eq!(most, row);
    assert_eq!(looking(&world, &raiders), 0, "each had its turn");
    // Two seats of fifteen: the last of a seat's waits its fifteenth turn.
    assert!(counts.longest_wait <= 2 * 15, "{counts:?}");
}

/// Decided: what thirty units learnt at once and tell at once is taken into
/// their seats' grounds two clusters a tick, as any news is, and a look round
/// leaves no mark on its seat's graph.
#[test]
fn no_more_than_the_rows_clusters_are_mended_in_a_tick() {
    let (mut world, raiders) = thirty_floors(15, 15);
    let clusters = world.grounds().grid().clusters();
    let digests = |world: &World| -> Vec<u64> {
        let of = |seat| (0..clusters).map(move |c| ground(world, seat).cluster_digest(c));
        [OURS, THEIRS].into_iter().flat_map(of).collect()
    };
    let as_it_knows = |world: &World| {
        [OURS, THEIRS].into_iter().all(|seat| {
            let graph = world.graph(seat).expect("it plays");
            let ground = ground(world, seat);
            (0..graph.surface.node_count()).all(|column| {
                let known = ground.column(column).expect("on the map");
                graph.surface.top(column) == i32::from(known.top)
            })
        })
    };
    let before = digests(&world);
    walk(&mut world, 200);
    let carries = |raider: &&UnitId| world.ground_carried_by(**raider).is_some();
    let met = raiders.iter().filter(carries).count();
    let looks = world.ways().counts().looks;
    assert!(met >= 25 && looks >= 25, "met: {met}, looks round: {looks}");
    assert_eq!(digests(&world), before, "and their seats heard nothing");
    assert!(as_it_knows(&world));
    let mut runner = pushing(world);
    for (at, raider) in raiders.iter().enumerate() {
        let seat = if at < 15 { OURS } else { THEIRS };
        let home = at_stake(runner.world(), core(runner.world(), seat));
        assert!(runner.world_mut().place_unit_directly(*raider, home));
    }
    let row = usize::try_from(rules().sensing().ground_clusters_per_tick.get()).unwrap();
    let (mut before, mut most, mut all) = (before, 0, 0);
    for _ in 0..60 {
        play(&mut runner, 1, &mut Vec::new());
        let after = digests(runner.world());
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        (most, all) = (most.max(changed), all + changed);
        before = after;
    }
    assert!(all >= 25, "their news reached it: {all} clusters");
    assert_eq!(most, row);
    assert!(as_it_knows(runner.world()));
}

/// Decided: the looks' places are dealt as the ground's turns are, so when a
/// seat's unit looks says nothing of what the other seats' units wait for.
#[test]
fn a_seats_search_turn_comes_whatever_the_others_ask() {
    let looks = |theirs: usize| {
        let (mut world, raiders) = thirty_floors(3, theirs);
        let mut turns = Vec::new();
        let mut waited = [false; 3];
        for tick in 0..200 {
            walk(&mut world, 1);
            for (at, raider) in raiders.iter().take(3).enumerate() {
                let waits = world.router().state(row(&world, *raider)) == WalkState::Looking;
                if waited[at] && !waits {
                    turns.push((tick, at));
                }
                waited[at] = waits;
            }
        }
        turns
    };
    let alone = looks(0);
    assert!(alone.len() >= 3, "each of the three looked: {alone:?}");
    assert_eq!(looks(27), alone);
}

/// Ruled: a unit walks on what its seat knows and is still held to the ground.
/// With craters and walls going up all over that nobody is told of, no unit
/// takes a step the ground it stands on refuses.
#[test]
fn no_step_is_taken_the_true_ground_refuses() {
    let (mut world, raiders) = thirty_floors(15, 15);
    let mut draw = 0x5E77_1E03_u64;
    let mut below = |limit: i32| {
        draw ^= draw << 13;
        draw ^= draw >> 7;
        draw ^= draw << 17;
        i32::try_from(draw % u64::try_from(limit).unwrap()).unwrap()
    };
    let mut steps = 0;
    for tick in 0..600 {
        if tick % 60 == 0 {
            for raider in &raiders {
                let [x, y] = stands(&world, *raider);
                let to = [x + below(81) - 40, y + below(81) - 40].map(|c| c.clamp(8, 375));
                send(&mut world, *raider, to);
            }
        }
        // Ground gone under a walker's next steps, and a wall across them.
        let near = stands(&world, raiders[usize::try_from(below(30)).unwrap()]);
        let at = [near[0] + below(9) - 4, near[1] + below(9) - 4];
        if tick % 8 == 0 {
            let edit = VoxelEdit::Crater {
                centre: [at[0], at[1], top(&world, at)],
                radius: 2,
                by: None,
            };
            world.request_voxel_edit(edit).expect("filed");
        } else if tick % 8 == 4 {
            let wall = bar(&world, at, 1, 2);
            for (at, material) in wall {
                let by = None;
                let edit = VoxelEdit::Set { at, material, by };
                world.request_voxel_edit(edit).expect("filed");
            }
        }
        let before = world.surface().clone();
        let from: Vec<_> = raiders.iter().map(|r| stands(&world, *r)).collect();
        walk(&mut world, 1);
        for (raider, from) in raiders.iter().zip(from) {
            let to = stands(&world, *raider);
            if to == from {
                continue;
            }
            steps += 1;
            let node = |at: [i32; 2]| before.node_of(at[0], at[1]).expect("on the map");
            let step = before.step_cost_between(node(from), node(to));
            assert!(step.is_some(), "tick {tick}: {from:?} to {to:?}");
        }
    }
    let counts = world.ways().counts();
    println!("{steps} steps, {counts:?}");
    assert!(steps > 500 && counts.refused > 100, "{steps}, {counts:?}");
}

/// A drone chooses where to stand over the ground it knows, and it knows each
/// column it works in the tick it works it. The drones of a Stake cut off from its
/// core, whose seat hears nothing of the walls they raise, close the ring they
/// stand in.
#[test]
fn drones_out_of_touch_close_the_ring_they_stand_in() {
    let mut runner = pushing(world_of(2, LONG));
    let [mx, my] = MIDDLE;
    let floor = level(&mut runner, MIDDLE, 8);
    let middle = on(runner.world(), MIDDLE);
    let world = runner.world_mut();
    let post = world
        .place_beacon_directly(OURS, middle, MandateKind::Build, PRIORITY_NORMAL)
        .expect("a Stake");
    let side = |min: [i32; 2], max: [i32; 2]| {
        let at = |v: i32| i16::try_from(v).expect("on the map");
        let column = |[x, y]: [i32; 2]| [at(mx + x), at(my + y)];
        WallBox {
            columns: ColumnBox::new(column(min), column(max)).expect("a box"),
            floor: at(floor),
            top: at(floor + 3),
        }
    };
    let sides = [
        side([-4, -4], [4, -4]),
        side([-4, 4], [4, 4]),
        side([-4, -3], [-4, 3]),
        side([4, -3], [4, 3]),
    ];
    for wall in sides {
        let [x, y] = wall.columns.min_column();
        let anchor = on(world, [i32::from(x), i32::from(y)]);
        world.add_wall_target(post, anchor, wall).expect("room");
    }
    world.set_site_funds_directly(post, Money::new(0), Money::new(1_000));
    for _ in 0..2 {
        unit(world, post, UnitKind::BuildDrone, middle);
    }
    let ring: Vec<_> = (-4..=4_i32)
        .flat_map(|x| (-4..=4_i32).map(move |y| [x, y]))
        .filter(|[x, y]| x.abs().max(y.abs()) == 4)
        .map(|[x, y]| [mx + x, my + y])
        .collect();
    let stands = |world: &World| {
        let kept = world.ground_kept_at(post);
        for at in ring.iter().filter(|at| top(world, **at) > floor) {
            let column = number(world, *at);
            let known = kept.as_ref().and_then(|list| {
                let rows = list.columns();
                rows.iter().find(|row| row.column == column).copied()
            });
            let known = known.map(|row| i32::from(row.what.top));
            assert_eq!(known, Some(top(world, *at)), "{at:?}");
        }
        ring.iter().all(|at| top(world, *at) >= floor + 3)
    };
    let took = play_until(&mut runner, 6_000, stands);
    let world = runner.world();
    let low: Vec<_> = ring
        .iter()
        .filter(|at| top(world, **at) < floor + 3)
        .collect();
    assert!(took.is_some(), "never raised: {low:?}");
    let told = ring.iter().filter(|at| told(world, **at).is_some()).count();
    assert_eq!(told, 0, "and its seat was told of none of it");
}

/// A unit that found no way in, and so walks the long way round a border it took
/// for closed, turns back when it sees a wall of the ring come down.
#[test]
fn a_unit_on_the_long_way_round_turns_back_when_a_wall_falls() {
    let mut runner = pushing(world_of(2, LONG));
    // The ring's west side is the first file of its cluster.
    let inside = [195, 200];
    let floor = level(&mut runner, inside, 16);
    runner.world_mut().know_ground_directly(OURS);
    let commander = runner.world().commander_of(OURS).expect("a commander");
    let by = on(runner.world(), [183, 200]);
    assert!(runner.world_mut().place_unit_directly(commander, by));
    let ring: Vec<_> = (-3..=3_i32)
        .flat_map(|x| (-3..=3_i32).map(move |y| [x, y]))
        .filter(|[x, y]| x.abs().max(y.abs()) == 3)
        .flat_map(|[x, y]| (1..=3).map(move |z| [inside[0] + x, inside[1] + y, floor + z]))
        .map(|at| (at, Material::STONE))
        .collect();
    set_voxels(&mut runner, &ring);
    sent(&mut runner, commander, inside);
    let row = row(runner.world(), commander);
    let turned_away = |world: &World| {
        !world.ways().closed(row).is_none() && world.router().state(row) == WalkState::Walking
    };
    play_until(&mut runner, 2_400, turned_away).expect("it goes the long way round");
    let [x, y] = stands(runner.world(), commander);
    // The wall nearest to it.
    let gap = [192, y.clamp(inside[1] - 2, inside[1] + 2)];
    println!("it stands on {x}, {y}; the gap is {gap:?}");
    let open: Vec<_> = (1..=3)
        .map(|z| ([gap[0], gap[1], floor + z], Material::AIR))
        .collect();
    set_voxels(&mut runner, &open);
    let there = |world: &World| stands(world, commander) == inside;
    let took = play_until(&mut runner, 400, there);
    assert!(took.is_some(), "{:?}", stands(runner.world(), commander));
}

/// The columns of a square ring `reach` out from `at`.
fn ring(at: [i32; 2], reach: i32) -> Vec<[i32; 2]> {
    (-reach..=reach)
        .flat_map(|dx| (-reach..=reach).map(move |dy| [dx, dy]))
        .filter(|[dx, dy]| dx.abs().max(dy.abs()) == reach)
        .map(|[dx, dy]| [at[0] + dx, at[1] + dy])
        .collect()
}

/// Raise a wall of seat 1's three high four columns out from `at`.
fn walled_round(runner: &mut Runner, at: [i32; 2]) {
    let wall = Material::wall(THEIRS, false).expect("a wall");
    let walls: Vec<_> = ring(at, 4)
        .into_iter()
        .flat_map(|[x, y]| {
            let top = top(runner.world(), [x, y]);
            (1..=3).map(move |up| ([x, y, top + up], wall))
        })
        .collect();
    set_voxels(runner, &walls);
}

/// Decided (`docs/design/sensing.md`, section 5): a group cut off from its core
/// hands each unit that leaves the ground it was told of. The first raid of a
/// Stake no cable joins walks to a wall that rings its target and brings the news
/// home; the second leaves its staging point, out of its Stake's reach, knowing
/// the way is closed, and does not walk there again.
#[test]
fn a_second_raid_from_a_cut_off_stake_does_not_walk_to_the_same_wall() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let [stands, staging, target] = [-44, 0, 44].map(|out| [at[0], at[1] + out]);
    walled_round(&mut runner, target);
    let place = on(runner.world(), stands);
    let [gather, goal] = [staging, target].map(|at| {
        on(runner.world(), at).map(|axis| i16::try_from(axis.floor_voxels()).expect("on the map"))
    });
    let world = runner.world_mut();
    let post = world
        .place_beacon_directly(OURS, place, MandateKind::Attack, PRIORITY_NORMAL)
        .expect("a Stake");
    let sent = AttackSettings {
        aim: Aim::Voxel(goal),
        staging: Some(gather),
        force_size: Some(1),
        waves: 2,
        ..AttackSettings::default()
    };
    let free = Common {
        roe: FREE_FIRE,
        retreat_hp_pct: 0,
    };
    world.set_common(post, free);
    assert!(world.set_attack(post, sent, &[]), "an Attack row");
    let raider = unit(world, post, UnitKind::Raider, place);
    let mut nearest = [i32::MAX; 2];
    let mut raids = 0;
    for _ in 0..12_000 {
        play(&mut runner, 1, &mut Vec::new());
        let world = runner.world();
        let row = world.attack().row_of(post).expect("an Attack Stake");
        raids = usize::try_from(row.waves_used).expect("a count");
        if row.phase == Phase::Launched {
            let row = world.units().row_of(raider).expect("alive").index();
            let [x, y, _] = world.units().positions()[row];
            let far = (x.floor_voxels() - target[0])
                .abs()
                .max((y.floor_voxels() - target[1]).abs());
            let held = &mut nearest[raids - 1];
            *held = far.min(*held);
        } else if raids == 2 {
            break;
        }
    }
    assert_eq!(raids, 2, "a second raid leaves");
    assert!(nearest[0] <= 6, "the first met the wall: {nearest:?}");
    assert!(nearest[1] >= 36, "the second stayed away: {nearest:?}");
}

/// Built (section 5): a unit leaving a cut-off Stake is handed the columns nearest
/// to where it is bound, and no more than half its room of them, so it can still
/// learn on its way.
#[test]
fn a_unit_is_handed_half_its_room_of_ground_the_nearest_first() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    level(&mut runner, at, 12);
    let place = on(runner.world(), at);
    let bound = [at[0] + 60, at[1]];
    let goal = on(runner.world(), bound)
        .map(|axis| i16::try_from(axis.floor_voxels()).expect("on the map"));
    let world = runner.world_mut();
    let post = world
        .place_beacon_directly(OURS, place, MandateKind::Attack, PRIORITY_NORMAL)
        .expect("a Stake");
    let quiet = Common {
        roe: HOLD_FIRE,
        retreat_hp_pct: 0,
    };
    world.set_common(post, quiet);
    let sent = AttackSettings {
        aim: Aim::Voxel(goal),
        force_size: Some(1),
        waves: 1,
        ..AttackSettings::default()
    };
    assert!(world.set_attack(post, sent, &[]), "an Attack row");
    play(&mut runner, A_DECISION, &mut Vec::new());
    let around: Vec<[i32; 2]> = (-6..=6)
        .flat_map(|dx| (-6..=6).map(move |dy| [at[0] + dx, at[1] + dy]))
        .collect();
    raise(&mut runner, &around);
    play(&mut runner, A_DECISION, &mut Vec::new());
    let raider = unit(runner.world_mut(), post, UnitKind::Raider, place);
    held(&mut runner, raider, place, A_DECISION);
    let away = on(runner.world(), [at[0], at[1] + 60]);
    held(&mut runner, raider, away, A_DECISION);

    let world = runner.world();
    let columns = |list: &[Learnt]| -> Vec<u32> { list.iter().map(|row| row.column).collect() };
    let kept = world.ground_kept_at(post).expect("the Stake's list");
    let kept = columns(kept.columns());
    let handed = world.ground_carried_by(raider).expect("its own");
    let handed = columns(handed.columns());
    let room = usize::try_from(rules().sensing().unit_ground_room.get()).unwrap();
    assert!(kept.len() > room, "more than it could hold: {}", kept.len());
    assert_eq!(handed.len() * 2, room);
    let far = |column: &u32| {
        let [x, y] = self::place(world, *column);
        (x - bound[0]).pow(2) + (y - bound[1]).pow(2)
    };
    let farthest = handed.iter().map(far).max();
    let left = kept.iter().filter(|column| !handed.contains(column));
    assert!(farthest <= left.map(far).min(), "the nearest first");
}

/// Decided (section 5): a scout that finds its way to a cell closed has looked at
/// it as far as it can, and goes home to tell of the wall. It does not stand
/// there or go on to its next cell first; that one it takes next.
#[test]
fn a_scout_shut_in_goes_home_and_tells_of_the_wall() {
    let world = world_of(2, LONG);
    let at = field(&world);
    let mut runner = pushing(world);
    let stands = on(runner.world(), at);
    let post = stake(runner.world_mut(), OURS, stands);
    let cells = probe(runner.world_mut(), post, at, &[[-4, 0], [-5, 0]]);
    let middle = [0, 1].map(|axis| (at[axis].div_euclid(16) - [4, 0][axis]) * 16 + 8);
    walled_round(&mut runner, middle);
    let scout = unit(runner.world_mut(), post, UnitKind::Scout, stands);
    let west = |world: &World| {
        let row = world.units().row_of(scout).expect("it lives").index();
        at[0] - world.units().positions()[row][0].floor_voxels()
    };
    let keeps = |world: &World| {
        let list = world.ground_kept_at(post);
        list.is_some_and(|list| {
            let column = |at| number(world, at);
            let known = |at| list.columns().iter().any(|row| row.column == column(at));
            ring(middle, 4).into_iter().all(known) && list.explored_on(cells[0]).is_some()
        })
    };
    let mut out = false;
    let mut told = false;
    for _ in 0..3_000 {
        play(&mut runner, 1, &mut Vec::new());
        out |= west(runner.world()) > 40;
        told = keeps(runner.world());
        if told {
            break;
        }
    }
    assert!(out, "it went to look");
    assert!(
        told,
        "its Stake knows of the wall and that the cell was looked at"
    );
    let list = runner.world().ground_kept_at(post).expect("its list");
    assert!(
        list.explored_on(cells[1]).is_none(),
        "it came straight home"
    );
    let next = play_until(&mut runner, 3_000, |world| {
        let list = world.ground_kept_at(post);
        list.is_some_and(|list| list.explored_on(cells[1]).is_some())
    });
    assert!(next.is_some(), "it looks at the next cell");
}
