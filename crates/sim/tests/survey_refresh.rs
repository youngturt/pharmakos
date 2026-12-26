// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lane `srvy`: Survey's scouts refresh the sightings their seat holds before
//! the next Lull (spec section 6's Survey row, "They refresh those sightings
//! before the next Lull, so the playbook is written on fresh knowledge";
//! decisions-log item 13; item 173 (1): the sentence binds the refresh of
//! sightings a seat already holds, not a first discovery).
//!
//! Two causes kept a held sighting stale, and each has a test of its own:
//!
//! * the refresh pass was the Push's last minute for every scout, and a scout
//!   scanning further than a minute's walk from the sighting could not reach
//!   it in that minute ([`a_scout_sets_off_in_time_for_a_far_sighting`]);
//! * a sighting stopped being due once it had left the reach window, and a
//!   Push is longer than the window, so a sighting the scan had kept the
//!   scouts from was out of the window by the pass and never re-checked
//!   ([`the_refresh_pass_rechecks_a_sighting_past_the_reach_window`]).
//!
//! [`a_held_enemy_beacon_sighting_is_fresh_at_every_later_lull`] is the
//! property on the committed seeds, played by the sim alone: a seat-0 Survey
//! post beside its core with two scouts and the far half of the map as its
//! probe area (the arrangement Easy's Survey post makes), four rounds on the
//! rules table's own ladder.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::encoding::Enc;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::knowledge::{AssetId, AssetKind};
use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::math::quantity::Ms;
use pharmakos_sim::runner::{MatchPhase, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::survey::{Drop, REFRESH_INTERVAL, REPRICE_DECISIONS};
use pharmakos_sim::tables::{
    AreaKind, BeaconId, ColumnBox, PRIORITY_NORMAL, SeatId, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::fmt::Write as _;
use std::path::PathBuf;

/// What a walk of seat 0's is asked of.
fn walk_ground(world: &World) -> pharmakos_sim::targeting::Ground<'_> {
    world.ground(SeatId::new(0)).expect("seat 0 plays")
}

/// The surv tests' seed (`tests/survey.rs`).
const SEED: u64 = 0x00F1_2E00_C0DE_0001;

/// The committed seeds and seat counts: Probation's seed 20 with two seats,
/// and the determinism and scenario seeds with two and three; and seed 2 with
/// three seats, where PR #210's first review found a scout displaced from a
/// sighting it had walked toward for minutes (fix pass 1, item 1); and seed
/// 29 with two seats, where review 3 found the commander's sighting two
/// columns behind seat 1's core left 725 s old after the scout that renewed
/// the core was killed (fix pass 3, item 2).
const COMMITTED: [(u64, u32); 7] = [
    (20, 2),
    (0x0102_0304_0506_0708, 2),
    (0x0102_0304_0506_0708, 3),
    (0x0000_0000_CA5C_ADED, 2),
    (0x0000_0000_CA5C_ADED, 3),
    (2, 3),
    (29, 2),
];

/// The rounds the property plays: the ladder's three lengths and one more.
const ROUNDS: u32 = 4;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

/// Reach memory in whole ticks, as Survey's re-scan reads it.
fn window() -> u32 {
    rules().attack().reach_memory.to_ticks_floor()
}

fn seat(raw: u8) -> SeatId {
    SeatId::new(raw)
}

fn world(seed: u64, seats: u32, segment_lengths_ms: Vec<i32>, round_limit: u32) -> World {
    world_on(rules(), seed, seats, segment_lengths_ms, round_limit)
}

/// [`world`] on a table of the caller's.
fn world_on(
    rules: RulesTable,
    seed: u64,
    seats: u32,
    segment_lengths_ms: Vec<i32>,
    round_limit: u32,
) -> World {
    World::new(&WorldConfig {
        match_seed: seed,
        seats,
        rules,
        match_settings: MatchSettings {
            segment_lengths_ms,
            round_limit,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

/// A world whose scout sees `vision` voxels, the committed table otherwise.
fn sighted_world(vision: u32, segment_lengths_ms: Vec<i32>) -> World {
    world_on(sighted_rules(vision), SEED, 2, segment_lengths_ms, 1)
}

/// The committed table with a scout that sees `vision` voxels.
fn sighted_rules(vision: u32) -> RulesTable {
    let mut message = rules().message().clone();
    message
        .units
        .as_mut()
        .and_then(|units| units.scout.as_mut())
        .expect("a scout row")
        .vision_radius_voxels = vision;
    RulesTable::from_message(&message).unwrap_or_else(|error| panic!("the edited table: {error}"))
}

fn core(world: &World, of: SeatId) -> BeaconId {
    world
        .beacons()
        .ids()
        .iter()
        .zip(world.beacons().seats())
        .filter(|(_, owner)| **owner == of.raw())
        .map(|(id, _)| *id)
        .min()
        .map(BeaconId::new)
        .expect("a core")
}

fn beacon_at(world: &World, beacon: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(beacon).expect("a live beacon");
    world.beacons().positions()[row.index()]
}

fn column(point: [Fx; 3]) -> [i32; 2] {
    [point[0].floor_voxels(), point[1].floor_voxels()]
}

fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    let [x, y] = column(from);
    world.standing_point([x + dx, y + dy, 0])
}

fn boxed(x0: i32, y0: i32, x1: i32, y1: i32) -> ColumnBox {
    ColumnBox::new(
        [i16::try_from(x0).unwrap(), i16::try_from(y0).unwrap()],
        [i16::try_from(x1).unwrap(), i16::try_from(y1).unwrap()],
    )
    .expect("a box the right way out")
}

/// The map's last column on each axis.
fn last_column(world: &World) -> [i32; 2] {
    let map = world.rules().message().map.as_ref().expect("a map block");
    [
        i32::try_from(map.size_x).unwrap() - 1,
        i32::try_from(map.size_y).unwrap() - 1,
    ]
}

/// A seat-0 Survey beacon at `at`, with no scout count, so its fabricator
/// fields none: each test fields its own.
fn survey_post(world: &mut World, at: [Fx; 3]) -> BeaconId {
    let post = world
        .place_beacon_directly(seat(0), at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a beacon");
    world.set_scouts(post, 0);
    // Cabled to seat 0's core, however far, so the post speaks for the seat
    // and what its scouts bring home is the seat's (M7's `sense1b`); a
    // fixture's run, which a playbook lays only inside a Build holding.
    let home = core(world, seat(0));
    assert!(
        world.lay_cable_directly(seat(0), home, post),
        "a cable home"
    );
    post
}

/// What `scout` carries of `asset`, out in the field (M7's `sense1b`: a unit
/// away keeps its own list until it reports).
fn knows(world: &World, scout: UnitId, asset: AssetId) -> Option<([Fx; 3], u32)> {
    world.unit_knows(scout, asset.raw())
}

/// Bring `units` to `post`, so each reports what it saw (M7's `sense1b`: a
/// unit tells its Stake on coming to it): moved there directly, as a fixture,
/// and a decision interval and more played, so each has reported.
fn report(runner: &mut Runner, units: &[UnitId], post: BeaconId, feed: &mut Vec<Event>) {
    let at = beacon_at(runner.world(), post);
    for unit in units {
        assert!(
            runner.world_mut().place_unit_directly(*unit, at),
            "a living unit"
        );
    }
    let interval = Ms::new(rules().decision_tick_ms()).to_ticks_ceil().max(1);
    play(runner, interval + 1, feed);
}

/// [`report`], and then lose `units`: one that falls before it reports
/// tells nothing, so these tests' lost scouts report first.
fn report_then_kill(runner: &mut Runner, units: &[UnitId], post: BeaconId, feed: &mut Vec<Event>) {
    report(runner, units, post, feed);
    for unit in units {
        kill(runner, *unit);
    }
}

fn scout_at(world: &mut World, post: BeaconId, at: [Fx; 3]) -> UnitId {
    world
        .field_unit(seat(0), post, UnitKind::Scout, at)
        .expect("a scout")
}

fn play(runner: &mut Runner, ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        runner
            .step()
            .expect("the tick runs")
            .expect("still in the Push");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
}

/// Play the running Push to its end.
fn play_out(runner: &mut Runner, feed: &mut Vec<Event>) {
    while runner.step().expect("the tick runs").is_some() {
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
}

/// Where seat 0 remembers `asset`, and the tick it saw it on, or `None`.
fn remembered(world: &World, asset: AssetId) -> Option<([Fx; 3], u32)> {
    let table = world.sightings();
    (0..table.seats().len())
        .find(|row| table.seats()[*row] == 0 && table.assets()[*row] == asset.raw())
        .map(|row| (table.places()[row], table.seen_at()[row]))
}

fn going(world: &World, unit: UnitId) -> [Fx; 3] {
    let row = world.units().row_of(unit).expect("a live unit");
    world.units().destinations()[row.index()]
}

/// The age in ticks of the stalest sighting `of` holds, enemy beacons only
/// when `beacons`, or `None` when it holds none.
fn stalest(world: &World, of: SeatId, beacons: bool) -> Option<u32> {
    let table = world.sightings();
    let now = world.tick().raw();
    (0..table.seats().len())
        .filter(|row| {
            table.seats()[*row] == of.raw()
                && (!beacons || table.kinds()[*row] == AssetKind::Beacon.id())
        })
        .map(|row| now - table.seen_at()[row])
        .max()
}

/// One Lull of [`surveyed`]'s match.
struct Lull {
    round: u32,
    /// The stalest enemy-beacon sighting seat 0 holds, in ticks.
    beacon: Option<u32>,
    /// The stalest sighting of any kind seat 0 holds, in ticks.
    any: Option<u32>,
    /// Seat 0's living Survey scouts.
    scouts: usize,
    /// The scouts it lost in the Push before.
    lost: usize,
    /// Every sighting of any kind seat 0 holds past reach memory: its kind,
    /// asset id, age in ticks, and whether it is excused ([`excused`]).
    stale: Vec<(u8, u32, u32, Result<String, String>)>,
    /// Seat 0's Survey drops of the Push before, once each for every asset
    /// and reason (`Scratch::survey_drops`): the asset id, the reason and the
    /// last decision tick it was dropped on.
    drops: Vec<(u32, Drop, u32)>,
    /// The ticks of the Push before on which a scout of seat 0's died.
    deaths: Vec<u32>,
    /// Every scout seat 0 fielded during the Push before: the first decision
    /// tick it was decided on (the one after it was first met), its unit id,
    /// and whether that decision sent it off (its destination is not where it
    /// stood).
    fielded: Vec<(u32, u32, bool)>,
}

/// One decision tick of a Push, with where seat 0's living scouts stood and
/// were sent.
type Decision = (u32, Vec<([Fx; 3], [Fx; 3])>);

/// What [`excused`] reads of a Push: the ticks a scout of seat 0's died on,
/// every [`Decision`], and the tick the Push ended on.
struct Watched<'a> {
    drops: &'a [(u32, Drop, u32)],
    deaths: &'a [u32],
    sent: &'a [Decision],
    end: u32,
    /// Seat 0's Survey post, where its scouts tell what they saw (M7's
    /// `sense1b`).
    home: [Fx; 3],
}

/// What [`play_push`] watches of one Push of seat 0's scouts.
#[derive(Default)]
struct Track {
    /// The ticks a scout of seat 0's died on.
    deaths: Vec<u32>,
    /// Every decision tick.
    sent: Vec<Decision>,
    /// Every scout fielded in the Push: its first decision tick, unit id,
    /// and whether that decision sent it off.
    fielded: Vec<(u32, u32, bool)>,
    /// The scouts met at a decision of the Push so far.
    decided: Vec<u32>,
    /// The scouts first met after the Push's first decision, waiting for the
    /// decision after.
    waiting: Vec<u32>,
}

/// Play the running Push to its end, extending `feed` with its events and
/// keeping `track` of seat 0's scouts.
fn play_push(runner: &mut Runner, feed: &mut Vec<Event>, track: &mut Track) {
    loop {
        let before = scouts_sent(runner.world());
        let stepped = runner.step().expect("the tick runs");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
        if stepped.is_none() {
            return;
        }
        let world = runner.world();
        let now = world.tick().raw();
        let after = scouts_sent(world);
        if before
            .iter()
            .any(|(id, _, _)| !after.iter().any(|(held, _, _)| held == id))
        {
            track.deaths.push(now);
        }
        if world.is_decision_tick() {
            // A scout first met after the Push's first decision was fielded
            // in the Push: its first decision is the next one.
            for (id, at, to) in &after {
                if let Some(index) = track.waiting.iter().position(|held| held == id) {
                    track.waiting.remove(index);
                    track.fielded.push((now, *id, at != to));
                }
                if !track.decided.contains(id) {
                    if !track.sent.is_empty() {
                        track.waiting.push(*id);
                    }
                    track.decided.push(*id);
                }
            }
            track
                .sent
                .push((now, after.iter().map(|(_, at, to)| (*at, *to)).collect()));
        }
    }
}

/// Where seat 0's living scouts stand and are sent, by unit id.
fn scouts_sent(world: &World) -> Vec<(u32, [Fx; 3], [Fx; 3])> {
    let units = world.units();
    (0..units.ids().len())
        .filter(|row| {
            units.kinds()[*row] == UnitKind::Scout.id()
                && units.seats()[*row] == 0
                && units.hit_points()[*row].is_alive()
        })
        .map(|row| {
            (
                units.ids()[row],
                units.positions()[row],
                units.destinations()[row],
            )
        })
        .collect()
}

/// The ticks a scout takes, at the latest, on the walk the router serves
/// from `from` to `to`.
fn served_ticks(world: &World, from: [Fx; 3], to: [Fx; 3]) -> u32 {
    use pharmakos_sim::pathing::Speed;
    use pharmakos_sim::pathing::estimate::{walk_cost, walk_ticks};
    let surface = world.surface();
    let clusters = walk_ground(world).graph.clusters;
    let mut scratch = pharmakos_sim::pathing::search::Scratch::for_map(surface, clusters.size())
        .expect("a scratch");
    let [fx, fy] = column(from);
    let [tx, ty] = column(to);
    let start = surface.node_of(fx, fy).expect("on the map");
    let goal = surface.node_of(tx, ty).expect("on the map");
    let walk = walk_cost(surface, clusters, &mut scratch, (start, goal)).expect("a walk");
    let speed = Speed {
        link_ticks: world.link_ticks(),
        ..Speed::of_kind(world.rules(), UnitKind::Scout)
    };
    let ticks = walk_ticks(walk, speed)
        .expect("priced")
        .expect("a scout walks");
    u32::try_from(ticks).expect("a tick count")
}

/// How many Survey scouts of `of`'s are alive.
fn live_scouts(world: &World, of: SeatId) -> usize {
    let units = world.units();
    units
        .kinds()
        .iter()
        .zip(units.seats())
        .zip(units.hit_points())
        .filter(|((kind, owner), hp)| {
            **kind == UnitKind::Scout.id() && **owner == of.raw() && hp.is_alive()
        })
        .count()
}

/// [`surveyed`]'s world: seat 0's Survey post twelve columns from its core
/// toward seat 1's, cabled to the core, two scouts, and the far half of the
/// map its probe area.
fn surveyed_world(rules: RulesTable, seed: u64, seats: u32) -> World {
    let mut world = world_on(rules, seed, seats, vec![180_000, 300_000, 480_000], ROUNDS);
    // Seat 1's core is armed, as a visit's rote would arm it: a core's gun
    // starts a match stood down (decisions-log item 303), and these matches
    // are about the scouts seat 0 loses to it. Seat 0's stays stood down, so
    // its own scouts walk out past it.
    let their_core = core(&world, seat(1));
    world
        .install_rote(
            their_core,
            pharmakos_sim::rote::Machine::Core,
            &pharmakos_sim::rote::REACH_BASIC,
        )
        .expect("the rote table has room");
    let mine = beacon_at(&world, core(&world, seat(0)));
    let theirs = beacon_at(&world, core(&world, seat(1)));
    let [mx, my] = column(mine);
    let [tx, ty] = column(theirs);
    let (dx, dy) = (tx - mx, ty - my);
    let length = (dx * dx + dy * dy).isqrt();
    let post_at = world.standing_point([
        mx + (dx * 12).div_euclid(length),
        my + (dy * 12).div_euclid(length),
        0,
    ]);
    // Cabled to the core (`survey_post`).
    let post = survey_post(&mut world, post_at);
    // Two scouts, and a count of two, so its fabricator replaces a lost one,
    // as Easy's post asks.
    world.set_scouts(post, 2);
    let [last_x, last_y] = last_column(&world);
    let area = if dx.abs() >= dy.abs() {
        let middle = i32::midpoint(mx, tx);
        if dx > 0 {
            boxed(middle, 0, last_x, last_y)
        } else {
            boxed(0, 0, middle, last_y)
        }
    } else {
        let middle = i32::midpoint(my, ty);
        if dy > 0 {
            boxed(0, middle, last_x, last_y)
        } else {
            boxed(0, 0, last_x, middle)
        }
    };
    world
        .add_area(post, AreaKind::Probe, theirs, area)
        .expect("the probe area fits");
    scout_at(&mut world, post, post_at);
    scout_at(&mut world, post, post_at);
    world
}

/// One committed match played by the sim alone: seat 0's Survey post twelve
/// columns from its core toward seat 1's, two scouts, and the half of the map
/// on seat 1's side of the cores' midpoint (across the axis the cores lie
/// further apart on) as its probe area. At every Lull after the first, the
/// round, the stalest sightings seat 0 holds, its living scouts, the scouts
/// it lost, its stale sightings with whether each is [`excused`], and the
/// Push before's drops, scout deaths and fielded scouts.
fn surveyed(world: World) -> Vec<Lull> {
    let post_at = {
        let beacons = world.beacons();
        let row = (0..beacons.ids().len())
            .find(|row| {
                beacons.seats()[*row] == 0 && beacons.mandates()[*row] == MandateKind::Survey.id()
            })
            .expect("seat 0's Survey post");
        beacon_at(&world, BeaconId::new(beacons.ids()[row]))
    };
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    let mut feed: Vec<Event> = Vec::new();
    let mut lulls = Vec::new();
    let mut track = Track::default();
    let window = window();
    for round in 1..=ROUNDS {
        if round > 1 {
            let lost = feed
                .iter()
                .filter(|event| {
                    event.kind == EventKind::UnitDestroyed
                        && event.seat == Some(seat(0))
                        && event.value == i64::from(UnitKind::Scout.id())
                })
                .count();
            feed.clear();
            let drops: Vec<(u32, Drop, u32)> = runner
                .world_mut()
                .scratch_mut()
                .survey_drops()
                .iter()
                .filter(|(who, _, _, _)| *who == 0)
                .map(|(_, asset, why, at)| (*asset, *why, *at))
                .collect();
            let world = runner.world();
            let table = world.sightings();
            let now = world.tick().raw();
            let watched = Watched {
                drops: &drops,
                deaths: &track.deaths,
                sent: &track.sent,
                end: now,
                home: post_at,
            };
            let stale = (0..table.seats().len())
                .filter(|row| table.seats()[*row] == 0 && now - table.seen_at()[*row] > window)
                .map(|row| {
                    (
                        table.kinds()[row],
                        table.assets()[row],
                        now - table.seen_at()[row],
                        excused(
                            world,
                            &watched,
                            table.kinds()[row],
                            table.assets()[row],
                            table.places()[row],
                        ),
                    )
                })
                .collect();
            let track = core::mem::take(&mut track);
            lulls.push(Lull {
                round,
                beacon: stalest(world, seat(0), true),
                any: stalest(world, seat(0), false),
                scouts: live_scouts(world, seat(0)),
                lost,
                stale,
                drops,
                deaths: track.deaths,
                fielded: track.fielded,
            });
        }
        assert_eq!(runner.phase(), MatchPhase::Lull, "round {round}'s Lull");
        assert_eq!(runner.begin_push(), Ok(true), "round {round}'s Push");
        play_push(&mut runner, &mut feed, &mut track);
        if runner.phase() == MatchPhase::Recap {
            runner.end_recap().expect("the recap closes");
        }
        if runner.phase() != MatchPhase::Lull {
            break;
        }
    }
    lulls
}

/// Whether a stale sighting of `asset`, of asset kind `kind`, remembered at
/// `place`, is excused, and how (`Ok`), or why not (`Err`), from what its
/// Push `watched`. Excused only:
///
/// * when it is no enemy beacon's, its last drop is not a scout lost, and
///   its Push dropped it as under threat (`Drop::UnderThreat`): a gun the
///   seat's scouts saw covered its place, so
///   it was no destination (decision 12). From rules revision 8 a scout
///   sights a core from outside the core's gun, so it turns back at the gun's
///   edge, having renewed the core and whatever else it saw from there, and
///   a sighting it cannot see from there is not renewed. An enemy beacon's
///   sighting is never excused this way: a scout that sees the gun over a
///   beacon sees the beacon. **This excuse stands on a question held for
///   the owner** (S3's `tune3`, Q1a: whether a unit or structure sighting
///   under a seen gun should go stale): it states the rules as they stand,
///   and it goes if the owner rules that such a sighting must be renewed; or
/// * when its Push dropped it as out of reach and for no other reason
///   (`Drop::OutOfReach` alone: never listed, and no scout alone could reach
///   it before the Lull); or
/// * when its last drop was a scout lost (`Drop::ScoutLost`), and on the
///   first decision after the last death before that drop either a scout of
///   the seat set off for it (the departure tick is the proof) or no living
///   scout of the seat, setting off then, could have reached it and walked
///   home to the post, where the look is told (M7's `sense1b`), before the
///   Lull on the walks the router serves (each scout's walks and the ticks
///   left are the proof): the death came too late for any replacement,
///   which is the loss item 173 (2) accepts.
///
/// Every other combination, and a sighting no drop names, is not.
fn excused(
    world: &World,
    watched: &Watched<'_>,
    kind: u8,
    asset: u32,
    place: [Fx; 3],
) -> Result<String, String> {
    let mine: Vec<(Drop, u32)> = watched
        .drops
        .iter()
        .filter(|(dropped, _, _)| *dropped == asset)
        .map(|(_, why, at)| (*why, *at))
        .collect();
    if !mine.is_empty() && mine.iter().all(|(why, _)| *why == Drop::OutOfReach) {
        return Ok("out of reach alone".to_owned());
    }
    let Some((Drop::ScoutLost, at)) = mine.iter().max_by_key(|(_, at)| *at).copied() else {
        // Not lost with a scout: under a gun the seat saw, if it was dropped
        // so on this Push and is no beacon.
        return match mine
            .iter()
            .filter(|(why, _)| *why == Drop::UnderThreat)
            .max_by_key(|(_, at)| *at)
        {
            Some((_, at)) if kind != AssetKind::Beacon.id() => {
                Ok(format!("under a gun the seat saw on {at}"))
            }
            _ => Err(format!("dropped as {mine:?}")),
        };
    };
    let Some(death) = watched
        .deaths
        .iter()
        .copied()
        .filter(|died| *died <= at)
        .max()
    else {
        return Err(format!(
            "a scout lost on {at} with no death before it: {mine:?}"
        ));
    };
    let Some((tick, scouts)) = watched.sent.iter().find(|(tick, _)| *tick > death) else {
        return Err(format!(
            "a scout lost on {death}, and no decision after it: {mine:?}"
        ));
    };
    if scouts.iter().any(|(_, to)| *to == place) {
        return Ok(format!(
            "a scout lost on {death}, the replacement set off on {tick}"
        ));
    }
    let left = watched.end - tick;
    // There and home, where the look is told (M7's `sense1b`).
    let back = served_ticks(world, place, watched.home);
    let walks: Vec<u32> = scouts
        .iter()
        .map(|(from, _)| served_ticks(world, *from, place) + back)
        .collect();
    if walks.iter().all(|walk| *walk > left) {
        return Ok(format!(
            "a scout lost on {death}; on {tick}, {left} ticks before the Lull, no scout could reach it (walks {walks:?})"
        ));
    }
    Err(format!(
        "a scout lost on {death}, and on {tick}, {left} ticks before the Lull, no scout set off though one could (walks {walks:?}): {mine:?}"
    ))
}

/// The property: on the committed seeds, at every Lull after seat 0 first
/// holds an enemy beacon's sighting, while one of its Survey scouts is alive,
/// every sighting of any kind it holds is inside reach memory, but for one
/// [`excused`] names: a sighting other than an enemy beacon's under a gun
/// the seat saw, one dropped as out of reach alone, or a scout lost with its
/// replacement's departure shown or the death too late for any replacement.
/// Any other stale sighting fails, and a stale enemy beacon always does
/// unless a death or the distance excuses it.
///
/// Until rules revision 8 the first excuse was not needed on these seeds: a
/// scout that sighted a core stood inside its gun, renewed what stood about
/// the core and often died there (decisions-log item 173 (2)). At the
/// committed sight no scout is lost on any of them, every enemy beacon is
/// renewed from the gun's edge, and what stands under the gun out of sight
/// from there (a commander behind its core) goes stale, dropped as under
/// threat and never silently. Whether a scout should walk under a gun it
/// sees for such a sighting is the owner's to rule; the code follows
/// decision 12 as it stands.
#[test]
fn a_held_enemy_beacon_sighting_is_fresh_at_every_later_lull() {
    let mut fresh: Vec<String> = Vec::new();
    let mut stale: Vec<String> = Vec::new();
    for (seed, seats) in COMMITTED {
        let mut held = false;
        let mut world = surveyed_world(rules(), seed, seats);
        // How long a scout takes over ground its seat has never seen is not in
        // question here, so seat 0 has seen it.
        world.know_ground_directly(seat(0));
        for lull in surveyed(world) {
            let Some(age) = lull.beacon else {
                assert!(
                    !held,
                    "seed {seed:#x}/{seats}: a held sighting is only ever forgotten by a re-check that finds the beacon gone, and no beacon of seat 1's is destroyed here"
                );
                continue;
            };
            held = true;
            let any = lull.any.unwrap_or(age);
            let mut line = format!(
                "seed {seed:#x}/{seats}, round {}'s Lull: stalest enemy beacon {} ms, stalest of any kind {} ms, {} scouts alive, {} lost",
                lull.round,
                age * 50,
                any * 50,
                lull.scouts,
                lull.lost,
            );
            if lull.scouts == 0 {
                continue;
            }
            let mut unexcused: Vec<String> = Vec::new();
            for (kind, asset, age, verdict) in &lull.stale {
                match verdict {
                    Ok(how) => write!(line, "; asset {asset} stale, {how}").expect("a String"),
                    Err(why) => {
                        unexcused.push(format!("kind {kind} asset {asset} {} ms: {why}", age * 50));
                    }
                }
            }
            if unexcused.is_empty() {
                fresh.push(line);
            } else {
                stale.push(format!("{line}: {unexcused:?}"));
            }
        }
    }
    eprintln!("fresh: {fresh:#?}\nstale: {stale:#?}");
    assert!(stale.is_empty(), "a held sighting went stale: {stale:#?}");
    assert!(
        fresh.len() >= 5,
        "enough Lulls follow a first sighting to make the property mean something: {fresh:#?}"
    );
}

/// The scout's sight until rules revision 8, in voxels: the core gun's own
/// range, so a scout that sighted a core stood inside the gun.
const SIGHT_BEFORE_REVISION_8: u32 = 24;

/// A seed with two seats whose scouts lose one of their own at seat 1's core,
/// on a table whose scout sees [`SIGHT_BEFORE_REVISION_8`] voxels, the
/// committed table otherwise: a scout that sights the core stands inside its
/// gun. Its outcome, exactly: one scout lost in the Push before round 4's Lull
/// (tick 12740), a replacement fielded on 12746 and sent off on its first
/// decision, and one raider's sighting stale at that Lull, dropped as out of
/// reach alone. Seed 29, which review 3 and 4 found this rule on, sends no
/// scout as far as the core since a scout takes the cell it walks to soonest
/// (M7's `sense1c-reads`).
#[test]
fn seed_31_at_the_old_sight_loses_one_scout_and_replaces_it() {
    let lulls = surveyed(surveyed_world(
        sighted_rules(SIGHT_BEFORE_REVISION_8),
        31,
        2,
    ));
    for lull in &lulls {
        eprintln!(
            "round {}: stale {:?}, deaths {:?}, fielded {:?}, drops {:?}",
            lull.round, lull.stale, lull.deaths, lull.fielded, lull.drops
        );
    }
    assert_eq!(
        lulls
            .iter()
            .map(|lull| (lull.round, lull.deaths.clone(), lull.fielded.clone()))
            .collect::<Vec<_>>(),
        vec![
            (2, vec![], vec![]),
            (3, vec![], vec![]),
            (4, vec![12740], vec![(12746, 16391, true)]),
        ],
        "one scout lost at the core, replaced and sent off on its first decision"
    );
    assert_eq!(
        lulls
            .iter()
            .map(|lull| (lull.round, lull.stale.clone()))
            .collect::<Vec<_>>(),
        vec![
            (2, vec![]),
            (3, vec![]),
            (4, vec![(2, 5, 10484, Ok("out of reach alone".to_owned()))]),
        ],
        "one stale look, and why"
    );
}

/// Seed 49 with two seats on the committed table, whose scout sights a core
/// from outside the core gun (rules revision 8), with news on foot (M7's
/// `sense1b`): what a scout sees is its post's, and through the post's cable
/// the seat's, when it comes home. Its outcome, exactly: no scout lost in any
/// round; at round 2's Lull seat 0 holds no enemy beacon; at round 3's it holds
/// seat 1's core, its commander and a unit beside it, each stale and each
/// dropped as out of reach alone (no walk there and home in the Push left
/// leaves the look inside the window); at round 4's the core is fresh and
/// nothing is stale.
#[test]
fn seed_49_at_the_committed_sight() {
    let scout = rules().unit(UnitKind::Scout).vision_radius_voxels;
    let gun = rules().core_weapon().range_voxels;
    assert!(
        scout > gun,
        "the committed scout ({scout}) sights a core from outside its gun ({gun})"
    );
    let lulls = surveyed(surveyed_world(rules(), 49, 2));
    for lull in &lulls {
        eprintln!(
            "round {}: beacon {:?}, stale {:?}, deaths {:?}, fielded {:?}, drops {:?}",
            lull.round, lull.beacon, lull.stale, lull.deaths, lull.fielded, lull.drops
        );
    }
    assert_eq!(
        lulls
            .iter()
            .map(|lull| (lull.round, lull.beacon))
            .collect::<Vec<_>>(),
        vec![(2, None), (3, Some(4484)), (4, Some(3184))],
        "no enemy beacon held at round 2's Lull, then seat 1's core, stale and then fresh"
    );
    assert!(
        lulls
            .iter()
            .all(|lull| lull.deaths.is_empty() && lull.fielded.is_empty()),
        "no scout lost"
    );
    let excuses: Vec<Vec<(u8, u32, String)>> = lulls
        .iter()
        .map(|lull| {
            lull.stale
                .iter()
                .map(|(kind, asset, _, verdict)| {
                    let (Ok(how) | Err(how)) = verdict;
                    (*kind, *asset, how.clone())
                })
                .collect()
        })
        .collect();
    let commander = AssetKind::Commander.id();
    let reach = "out of reach alone".to_owned();
    assert_eq!(
        excuses,
        vec![
            vec![],
            vec![
                (commander, 4, reach.clone()),
                (AssetKind::Unit.id(), 5, reach.clone()),
                (AssetKind::Beacon.id(), 268_435_457, reach),
            ],
            vec![],
        ],
        "the core and what stood by it out of reach at round 3's Lull; none stale at round 4's"
    );
}

/// A scout scanning far from a held sighting sets off in time to refresh it
/// before the Lull, though the walk back is longer than the Push's last
/// [`REFRESH_INTERVAL`].
#[test]
fn a_scout_sets_off_in_time_for_a_far_sighting() {
    // One Push of five minutes.
    let mut world = world(SEED, 2, vec![300_000], 1);
    // The map's centre: open ground, far from either core.
    let [last_x, last_y] = last_column(&world);
    let field = world.standing_point([last_x.div_euclid(2), last_y.div_euclid(2), 0]);
    let post = survey_post(&mut world, field);
    // An unarmed enemy beacon well outside the post's sphere, where the scout
    // starts, so the scout's first look sights it.
    let sphere = i32::from(rules().sphere_radius_voxels());
    let lone_at = ground(&world, field, -(sphere + 16), 0);
    let lone = world
        .place_beacon_directly(seat(1), lone_at, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon");
    // Far more ground to the east than a scout scans in a Push, starting
    // well past the scout's sight of the beacon.
    let [fx, _] = column(field);
    let [last_x, last_y] = last_column(&world);
    world
        .add_area(
            post,
            AreaKind::Probe,
            ground(&world, field, 40, 0),
            boxed(fx + 40, 0, last_x, last_y),
        )
        .expect("the probe area fits");
    let scout = scout_at(&mut world, post, lone_at);
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    let lone = AssetId::of_beacon(lone).unwrap();
    let (place, first) = knows(runner.world(), scout, lone).expect("sighted");

    // Scanning, the scout leaves the beacon behind; before the Push's last
    // minute it turns back for it, from further than a minute's walk.
    let end = runner.world().match_state().segment_ticks();
    let pass = end - REFRESH_INTERVAL.to_ticks_ceil();
    let mut set_off: Option<(u32, [Fx; 3])> = None;
    while runner.world().tick().raw() < pass {
        play(&mut runner, 1, &mut feed);
        let world = runner.world();
        let row = world.units().row_of(scout).expect("alive");
        let at = world.units().positions()[row.index()];
        if going(world, scout) != place {
            set_off = None;
        } else if set_off.is_none() {
            set_off = Some((world.tick().raw(), at));
        }
    }
    let (tick, from) =
        set_off.expect("the scout set off for the beacon before the Push's last minute");
    let walk = served_ticks(runner.world(), from, place);
    assert!(
        walk > REFRESH_INTERVAL.to_ticks_ceil(),
        "it set off on tick {tick} on a walk of {walk} ticks, longer than the last minute's"
    );

    play_out(&mut runner, &mut feed);
    let (_, last) = remembered(runner.world(), lone).expect("still held");
    let age = runner.world().tick().raw() - last;
    assert!(
        last > first && age <= window(),
        "refreshed before the Lull: seen on tick {first}, then {last}, {age} ticks before the Push ended"
    );
    assert!(
        feed.iter()
            .any(|event| event.kind == EventKind::SightingRefreshed && event.subject == Some(lone)),
        "the refresh is reported"
    );
}

/// A held sighting older than reach memory is still due a re-check: the
/// refresh pass takes it.
#[test]
fn the_refresh_pass_rechecks_a_sighting_past_the_reach_window() {
    // One long Push, and a post with no probe area, so nothing is left to
    // scan and every decision is the refresh pass's.
    let mut world = world(SEED, 2, vec![600_000], 1);
    // The map's centre: open ground, far from either core.
    let [last_x, last_y] = last_column(&world);
    let field = world.standing_point([last_x.div_euclid(2), last_y.div_euclid(2), 0]);
    let post = survey_post(&mut world, field);
    let sphere = i32::from(rules().sphere_radius_voxels());
    let lone_at = ground(&world, field, -(sphere + 16), 0);
    let lone = world
        .place_beacon_directly(seat(1), lone_at, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon");
    // A first scout sights it, brings it home and is lost.
    let first = scout_at(&mut world, post, lone_at);
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    let lone = AssetId::of_beacon(lone).unwrap();
    report_then_kill(&mut runner, &[first], post, &mut feed);
    play(&mut runner, 10, &mut feed);
    assert_eq!(
        live_scouts(runner.world(), seat(0)),
        0,
        "the first scout is lost"
    );
    let (place, seen) = remembered(runner.world(), lone).expect("sighted");

    // Past the reach window, a second scout: it goes to re-check it.
    let out_of_window = seen + window() + 20;
    let now = runner.world().tick().raw();
    play(&mut runner, out_of_window - now, &mut feed);
    assert_eq!(
        remembered(runner.world(), lone).map(|(_, tick)| tick),
        Some(seen),
        "held, and not renewed: the post's sphere does not reach it"
    );
    let post_at = beacon_at(runner.world(), post);
    let second = scout_at(runner.world_mut(), post, post_at);
    play(&mut runner, 6, &mut feed);
    assert_eq!(
        going(runner.world(), second),
        place,
        "a sighting out of the reach window is re-checked, not left to go stale for good"
    );
}

/// An enemy raider homed to seat 1's core, put down at `at`.
fn passer_by(world: &mut World, at: [Fx; 3]) -> UnitId {
    let home = core(world, seat(1));
    world
        .field_unit(seat(1), home, UnitKind::Raider, at)
        .expect("a raider")
}

/// Take `unit` out of every seat-0 sensor: stand it beside seat 1's core.
fn away(world: &mut World, unit: UnitId) {
    let home = beacon_at(world, core(world, seat(1)));
    let there = ground(world, home, 0, -6);
    assert!(world.place_unit_directly(unit, there), "a living unit");
}

/// Destroy `unit` at once, on seat 1's order.
fn kill(runner: &mut Runner, unit: UnitId) {
    runner
        .world_mut()
        .request_damage(pharmakos_sim::world::DamageOrder {
            target: pharmakos_sim::world::DamageTarget::Unit(unit),
            amount: pharmakos_sim::math::quantity::Damage::new(1_000_000).expect("positive"),
            by: seat(1),
            source: None,
        })
        .expect("the order is filed");
}

/// A scout already walking to a due sighting keeps it when another scout of
/// its seat, in a lower unit row, becomes free: the newcomer takes the other
/// sighting (fix pass 1, item 1; the old rule gave the sighting to the lower
/// row and sent the walker elsewhere).
#[test]
fn a_scout_walking_to_a_sighting_keeps_it() {
    // Vision 8, so a scout at the post sees neither sighting's place.
    let mut world = sighted_world(8, vec![600_000]);
    let [last_x, last_y] = last_column(&world);
    let field = world.standing_point([last_x.div_euclid(2), last_y.div_euclid(2), 0]);
    let post = survey_post(&mut world, field);
    let east = ground(&world, field, 40, 0);
    let west = ground(&world, field, -40, 0);
    let first = passer_by(&mut world, east);
    let second = passer_by(&mut world, west);
    // A scout at each raider sights it and brings it home; the one in the
    // lower row is then lost, so its row is free for the newcomer.
    let lost = scout_at(&mut world, post, east);
    let walker = scout_at(&mut world, post, west);
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    away(runner.world_mut(), first);
    away(runner.world_mut(), second);
    // Both bring their sightings home; the walker sets off again from the
    // post, carrying the post's picture.
    report(&mut runner, &[lost, walker], post, &mut feed);
    kill(&mut runner, lost);
    play(&mut runner, 10, &mut feed);
    let first = AssetId::of_unit(first).unwrap();
    let second = AssetId::of_unit(second).unwrap();
    let (first_place, first_seen) = remembered(runner.world(), first).expect("sighted");
    let (second_place, _) = remembered(runner.world(), second).expect("sighted");

    // Both due: the walker, alone, sets off for the first.
    let due = REFRESH_INTERVAL.to_ticks_ceil();
    let now = runner.world().tick().raw();
    play(&mut runner, first_seen + due + 10 - now, &mut feed);
    assert_eq!(
        going(runner.world(), walker),
        first_place,
        "the walker re-checks the first"
    );
    // A newcomer, in the freed lower row.
    let post_at = beacon_at(runner.world(), post);
    let newcomer = scout_at(runner.world_mut(), post, post_at);
    let row = |world: &World, unit: UnitId| world.units().row_of(unit).expect("alive").index();
    assert!(
        row(runner.world(), newcomer) < row(runner.world(), walker),
        "the arrangement needs the newcomer below the walker"
    );
    play(&mut runner, 6, &mut feed);
    assert_eq!(
        going(runner.world(), walker),
        first_place,
        "the walker keeps the sighting it is walking to"
    );
    assert_eq!(
        going(runner.world(), newcomer),
        second_place,
        "the newcomer takes the other"
    );
}

/// Where a scout stood when it decided, and the ticks the Push had left.
type Decided = ([Fx; 3], u32);

/// The departure rule, pinned at its tick: a scout that sees two voxels, so a
/// sighting is renewed only on arrival, sets off on a decision on which its
/// served walk to the sighting, plus the slack (twice the re-pricing cadence
/// in decision intervals, and one re-ask), is at least what the Push has
/// left; not while the last pricing decision before it found time; and
/// arrives before the Lull.
#[test]
fn a_scout_sets_off_on_the_decision_its_walk_needs() {
    let mut world = sighted_world(2, vec![300_000]);
    let [last_x, last_y] = last_column(&world);
    let field = world.standing_point([last_x.div_euclid(2), last_y.div_euclid(2), 0]);
    let post = survey_post(&mut world, field);
    let sphere = i32::from(rules().sphere_radius_voxels());
    let lone_at = ground(&world, field, -(sphere + 16), 0);
    let lone = world
        .place_beacon_directly(seat(1), lone_at, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon");
    let [fx, _] = column(field);
    world
        .add_area(
            post,
            AreaKind::Probe,
            ground(&world, field, 40, 0),
            boxed(fx + 40, 0, last_x, last_y),
        )
        .expect("the probe area fits");
    let scout = scout_at(&mut world, post, lone_at);
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    let lone = AssetId::of_beacon(lone).unwrap();
    let (place, first) = knows(runner.world(), scout, lone).expect("sighted");
    // A trip is there and back (M7's `sense1b`): the walk the rule prices
    // ends at the post, where what the scout saw is told.
    let home_at = beacon_at(runner.world(), post);

    let interval = Ms::new(rules().decision_tick_ms()).to_ticks_ceil().max(1);
    let slack = 2 * interval * REPRICE_DECISIONS + 2 * runner.world().link_ticks();
    let started = runner.world().match_state().segment_started().raw();
    let end = started + runner.world().match_state().segment_ticks();
    // Per decision: where the scout stood and what the Push had left when it
    // decided; the departure is the decision that first sent it to the place.
    let mut before: Option<Decided> = None;
    let mut departure: Option<(u32, [Fx; 3], u32, Option<Decided>)> = None;
    while departure.is_none() && runner.world().tick().raw() < end {
        let world = runner.world();
        let row = world.units().row_of(scout).expect("alive").index();
        let at = world.units().positions()[row];
        let was = going(world, scout);
        play(&mut runner, 1, &mut feed);
        let world = runner.world();
        let tick = world.tick().raw();
        // The tick just played was a decision tick: the Push's first tick,
        // then every interval.
        let elapsed = tick - started;
        if elapsed == 0 || !(elapsed - 1).is_multiple_of(interval) {
            continue;
        }
        let left = end - tick;
        if was != place && going(world, scout) == place {
            departure = Some((tick, at, left, before));
        }
        // A pricing decision: the Push's first decision, then every
        // `REPRICE_DECISIONS`th.
        if (elapsed - 1)
            .div_euclid(interval)
            .is_multiple_of(REPRICE_DECISIONS)
        {
            before = Some((at, left));
        }
    }
    let (tick, at, left, before) = departure.expect("the scout sets off for the beacon");
    let walk =
        served_ticks(runner.world(), at, place) + served_ticks(runner.world(), place, home_at);
    assert!(
        walk + slack >= left,
        "set off on tick {tick} with {left} ticks left, on a walk of {walk} ticks and a slack of {slack}"
    );
    let (then_at, then_left) = before.expect("a decision before the departure");
    let then_walk =
        served_ticks(runner.world(), then_at, place) + served_ticks(runner.world(), place, home_at);
    assert!(
        then_walk + slack < then_left,
        "not a cadence late: at the pricing decision before, {then_left} ticks left on a walk of {then_walk}"
    );
    assert!(
        walk > REFRESH_INTERVAL.to_ticks_ceil(),
        "the walk is longer than the last minute's, so the fixed pass would not have done: {walk}"
    );
    play_out(&mut runner, &mut feed);
    let (_, last) = remembered(runner.world(), lone).expect("told at home");
    assert!(
        last > first,
        "renewed on arrival, and told at home before the Lull"
    );
}

/// File `edit`, stepping the world once when the edit queue is full.
fn file(world: &mut World, enc: &mut Enc, edit: VoxelEdit) {
    if world.request_voxel_edit(edit).is_err() {
        world.step(enc).expect("a tick");
        world.request_voxel_edit(edit).expect("room after a tick");
    }
}

/// A ring of stone three voxels high, `radius` columns round `centre`: a
/// wall no walker climbs, with no gap.
fn ring(world: &mut World, centre: [i32; 2], radius: i32) {
    let mut enc = Enc::with_capacity(64 * 1024);
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let d2 = dx * dx + dy * dy;
            if d2 < (radius - 1) * (radius - 1) || d2 > radius * radius {
                continue;
            }
            let (x, y) = (centre[0] + dx, centre[1] + dy);
            let Some(top) = world.voxels().top_solid_z(x, y) else {
                continue;
            };
            for z in top + 1..=top + 3 {
                file(
                    world,
                    &mut enc,
                    VoxelEdit::Set {
                        at: [x, y, z],
                        material: Material::STONE,
                        by: None,
                    },
                );
            }
        }
    }
    // Step until the graph has settled every edit filed.
    for _ in 0..3 {
        world.step(&mut enc).expect("a tick");
    }
}

/// A due sighting no walk reaches is no destination, and the drop is counted
/// (`Scratch::survey_unserved`), never silent (fix pass 1, item 5).
#[test]
fn a_sighting_no_walk_reaches_is_counted() {
    let mut world = sighted_world(8, vec![600_000]);
    let [last_x, last_y] = last_column(&world);
    let field = world.standing_point([last_x.div_euclid(2), last_y.div_euclid(2), 0]);
    let post = survey_post(&mut world, field);
    let inside = ground(&world, field, 40, 0);
    ring(&mut world, column(inside), 4);
    let inside = world.standing_point([column(inside)[0], column(inside)[1], 0]);
    let raider = passer_by(&mut world, inside);
    // A scout inside the ring sights the raider, brings it home and is
    // lost; the raider leaves.
    let lost = scout_at(&mut world, post, inside);
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    away(runner.world_mut(), raider);
    report_then_kill(&mut runner, &[lost], post, &mut feed);
    play(&mut runner, 10, &mut feed);
    let raider = AssetId::of_unit(raider).unwrap();
    let (place, seen) = remembered(runner.world(), raider).expect("sighted");

    // Due, and a scout at the post with nothing to scan: no walk reaches the
    // place, so the scout does not go, and the drop is counted.
    let due = REFRESH_INTERVAL.to_ticks_ceil();
    let now = runner.world().tick().raw();
    play(&mut runner, seen + due + 1 - now, &mut feed);
    let post_at = beacon_at(runner.world(), post);
    let scout = scout_at(runner.world_mut(), post, post_at);
    let before = runner.world_mut().scratch_mut().survey_unserved().unwrap();
    play(&mut runner, 6, &mut feed);
    let after = runner.world_mut().scratch_mut().survey_unserved().unwrap();
    assert_ne!(going(runner.world(), scout), place, "no walk reaches it");
    assert!(after > before, "the drop is counted: {before} then {after}");
}

/// `scouts` Survey scouts at the map's centre with a probe strip along the
/// south edge (always something to scan, far from the sightings), and one
/// unarmed enemy beacon at each of `offsets` from the centre, each sighted on
/// the Push's first decision by a scout that is then lost. One Push of
/// `push_ms`. Each beacon sighting's age at the Lull, in ticks, in the order
/// of `offsets`, and the Push's [`Drops`].
fn serial(world: World, scouts: usize, offsets: &[(i32, i32)]) -> (Vec<u32>, Drops) {
    let mut world = world;
    let [last_x, last_y] = last_column(&world);
    let (cx, cy) = (last_x.div_euclid(2), last_y.div_euclid(2));
    let field = world.standing_point([cx, cy, 0]);
    let post = survey_post(&mut world, field);
    let strip_at = world.standing_point([cx, 8, 0]);
    world
        .add_area(post, AreaKind::Probe, strip_at, boxed(0, 0, last_x, 40))
        .expect("the probe area fits");
    let mut beacons = Vec::new();
    let mut lost = Vec::new();
    for (dx, dy) in offsets {
        let at = world.standing_point([cx + dx, cy + dy, 0]);
        let owner = seat(1);
        beacons.push(
            world
                .place_beacon_directly(owner, at, MandateKind::None, PRIORITY_NORMAL)
                .expect("a beacon"),
        );
        lost.push(scout_at(&mut world, post, at));
    }
    for _ in 0..scouts {
        scout_at(&mut world, post, field);
    }
    // The tours are timed over ground the seat has seen.
    world.know_ground_directly(seat(0));
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    report_then_kill(&mut runner, &lost, post, &mut feed);
    play_out(&mut runner, &mut feed);
    let now = runner.world().tick().raw();
    let ages = beacons
        .iter()
        .map(|beacon| {
            let (_, seen) =
                remembered(runner.world(), AssetId::of_beacon(*beacon).unwrap()).expect("held");
            now - seen
        })
        .collect();
    let scratch = runner.world_mut().scratch_mut();
    let counted = [
        scratch.survey_under_threat().unwrap(),
        scratch.survey_scout_lost().unwrap(),
        scratch.survey_out_of_reach().unwrap(),
        scratch.survey_crowded_out().unwrap(),
        scratch.survey_drops_unlogged().unwrap(),
    ]
    .iter()
    .sum();
    let logged = scratch
        .survey_drops()
        .iter()
        .filter(|(who, _, _, _)| *who == 0)
        .map(|(_, asset, why, _)| (*asset, *why))
        .collect();
    let assets = beacons
        .iter()
        .map(|beacon| AssetId::of_beacon(*beacon).unwrap().raw())
        .collect();
    (
        ages,
        Drops {
            assets,
            logged,
            counted,
        },
    )
}

/// One Push's Survey drops of seat 0's: the beacons' asset ids in the order
/// of the offsets, the drop log, (asset id, reason) once each, and the sum
/// of the reason tallies.
struct Drops {
    assets: Vec<u32>,
    logged: Vec<(u32, Drop)>,
    counted: u64,
}

/// One scout and two beacons a hundred columns either side of its post, in
/// one Push of ten minutes: visiting one then the other fits easily, so both
/// are fresh at the Lull (PR #210's second review: the scout answered for
/// the first, left for it late, and had seven seconds left for the second).
#[test]
fn one_scout_refreshes_two_sightings_in_turn() {
    let (ages, drops) = serial(sighted_world(24, vec![600_000]), 1, &[(-100, 0), (100, 0)]);
    assert!(
        ages.iter().all(|age| *age <= window()),
        "every sighting fresh at the Lull: ages {ages:?} ticks"
    );
    assert_eq!(
        drops.counted, 0,
        "every sighting fits a list: {:?}",
        drops.logged
    );
}

/// Two scouts and three beacons: the same, with the work shared.
#[test]
fn two_scouts_refresh_three_sightings() {
    let (ages, drops) = serial(
        sighted_world(24, vec![600_000]),
        2,
        &[(-100, 0), (100, 0), (0, 100)],
    );
    assert!(
        ages.iter().all(|age| *age <= window()),
        "every sighting fresh at the Lull: ages {ages:?} ticks"
    );
    assert_eq!(
        drops.counted, 0,
        "every sighting fits a list: {:?}",
        drops.logged
    );
}

/// Three seats' worth of sightings and two scouts: the two enemy cores and a
/// forward beacon of seat 1's, each sighted on the Push's first decision by a
/// scout then lost, in one Push of eight minutes. The cores' autocannons
/// reach as far as a scout sees, so a refresh costs the scout, and the post
/// fields another (decisions-log item 173 (2)); every sighting is fresh at
/// the Lull.
#[test]
fn two_scouts_refresh_both_enemy_cores_and_a_forward_beacon() {
    let mut world = World::new(&WorldConfig {
        match_seed: SEED,
        seats: 3,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![480_000],
            round_limit: 1,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"));
    let [last_x, last_y] = last_column(&world);
    let (cx, cy) = (last_x.div_euclid(2), last_y.div_euclid(2));
    let field = world.standing_point([cx, cy, 0]);
    let post = survey_post(&mut world, field);
    world.set_scouts(post, 2);
    let strip_at = world.standing_point([cx, 8, 0]);
    world
        .add_area(post, AreaKind::Probe, strip_at, boxed(0, 0, last_x, 40))
        .expect("the probe area fits");
    let one = beacon_at(&world, core(&world, seat(1)));
    let two = beacon_at(&world, core(&world, seat(2)));
    let forward_at = world.standing_point([
        i32::midpoint(cx, column(one)[0]),
        i32::midpoint(cy, column(one)[1]),
        0,
    ]);
    let forward = world
        .place_beacon_directly(seat(1), forward_at, MandateKind::None, PRIORITY_NORMAL)
        .expect("a beacon");
    let mut lost = Vec::new();
    for at in [one, two, forward_at] {
        lost.push(scout_at(&mut world, post, at));
    }
    scout_at(&mut world, post, field);
    scout_at(&mut world, post, field);
    world.know_ground_directly(seat(0));
    let assets = [
        AssetId::of_beacon(core(&world, seat(1))).unwrap(),
        AssetId::of_beacon(core(&world, seat(2))).unwrap(),
        AssetId::of_beacon(forward).unwrap(),
    ];
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true));
    let mut feed = Vec::new();
    play(&mut runner, 10, &mut feed);
    report_then_kill(&mut runner, &lost, post, &mut feed);
    play_out(&mut runner, &mut feed);
    let now = runner.world().tick().raw();
    let ages: Vec<u32> = assets
        .iter()
        .map(|asset| now - remembered(runner.world(), *asset).expect("held").1)
        .collect();
    assert!(
        ages.iter().all(|age| *age <= window()),
        "every sighting fresh at the Lull: ages {ages:?} ticks"
    );
}

/// A sighting no list reaches before the Lull is counted under a reason
/// (`survey::Drop`), never silently stale: one scout, three beacons spread
/// far, in a Push of four minutes. Each stale sighting is in the drop log,
/// and the tallies count each logged (asset, reason) once a Push, not once a
/// decision.
#[test]
fn a_sighting_no_list_reaches_is_counted() {
    let world = sighted_world(24, vec![240_000]);
    let (ages, drops) = serial(world, 1, &[(-150, 0), (150, 0), (0, -150)]);
    let window = window();
    let stale: Vec<usize> = (0..ages.len())
        .filter(|index| ages[*index] > window)
        .collect();
    assert!(
        !stale.is_empty(),
        "the arrangement leaves one stale: ages {ages:?}"
    );
    for index in &stale {
        let asset = drops.assets[*index];
        assert!(
            drops.logged.iter().any(|(dropped, _)| *dropped == asset),
            "stale sighting {index} is counted under a reason: ages {ages:?}, drops {:?}",
            drops.logged
        );
    }
    assert_eq!(
        drops.counted,
        u64::try_from(drops.logged.len()).unwrap(),
        "each (sighting, reason) is counted once a Push, not once a decision: {:?}",
        drops.logged
    );
    eprintln!("ages {ages:?}, drops {:?}", drops.logged);
}

/// Review 3's `star4-60`: one scout, four beacons sixty columns out on the
/// four compass points. The rank order's tour (192 s) does not fit the
/// window; a circular one does, and the insertion finds it.
#[test]
fn a_star_of_four_is_toured_round() {
    let (ages, _) = serial(
        sighted_world(24, vec![600_000]),
        1,
        &[(-60, 0), (60, 0), (0, 60), (0, -60)],
    );
    assert!(
        ages.iter().all(|age| *age <= window()),
        "every sighting fresh at the Lull: ages {ages:?} ticks"
    );
}

/// Each tick's walking scouts of seat 0's: unit id and column.
type Walked = Vec<Vec<(u32, [i32; 2])>>;

/// The runner after `rounds` Pushes, each tick's walking scouts of seat 0's
/// over them, and the feed the Pushes wrote.
fn walked_over(world: World, rounds: u32) -> (Runner, Walked, Vec<Event>) {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    let mut feed: Vec<Event> = Vec::new();
    let mut walked: Walked = Vec::new();
    for round in 1..=rounds {
        assert_eq!(runner.begin_push(), Ok(true), "round {round}'s Push");
        while runner.phase() == MatchPhase::Push {
            play(&mut runner, 1, &mut feed);
            let world = runner.world();
            let walking = scouts_sent(world)
                .into_iter()
                .filter(|(id, _, _)| {
                    world
                        .units()
                        .ids()
                        .iter()
                        .position(|unit| unit == id)
                        .and_then(|row| u32::try_from(row).ok())
                        .is_some_and(|row| {
                            world.router().state(row)
                                == pharmakos_sim::pathing::router::WalkState::Walking
                        })
                })
                .map(|(id, at, _)| (id, column(at)))
                .collect();
            walked.push(walking);
        }
        if runner.phase() == MatchPhase::Recap && round < rounds {
            runner.end_recap().expect("the recap closes");
        }
    }
    (runner, walked, feed)
}

/// Hold that no scout walked for a minute inside a box of eight columns, over
/// windows a hundred ticks apart, and say how many scout-minutes were held.
fn never_turned_on_the_spot(walked: &[Vec<(u32, [i32; 2])>]) -> usize {
    /// A minute of ticks: a scout walks over a hundred columns in them.
    const SPAN: usize = 1_200;
    /// The windows are a hundred ticks apart.
    const EVERY: usize = 100;
    let mut compared: usize = 0;
    for window in walked.windows(SPAN).step_by(EVERY) {
        let Some(first) = window.first() else {
            continue;
        };
        for (id, _) in first {
            // Its column on every tick of the window, if it walked throughout.
            let columns: Option<Vec<[i32; 2]>> = window
                .iter()
                .map(|tick| {
                    tick.iter()
                        .find(|(other, _)| other == id)
                        .map(|(_, at)| *at)
                })
                .collect();
            let Some(columns) = columns else {
                continue;
            };
            let span = |axis: usize| {
                let on = columns.iter().map(|at| at[axis]);
                on.clone().max().unwrap_or(0) - on.min().unwrap_or(0)
            };
            compared += 1;
            assert!(
                span(0).max(span(1)) > 8,
                "scout {id} walked for {SPAN} ticks inside a box of {} by {} columns about {:?}",
                span(0),
                span(1),
                columns.first()
            );
        }
    }
    compared
}

/// No scout turns on the spot at the edge of its sight of a gun, on the
/// committed table, whose scout sights a core from outside the core's gun
/// (rules revision 8): the match `scenarios/s3/survey-keeps-a-core-fresh`
/// played when the defect was found (its probe area then reached north to
/// row 240), played by the sim alone. Seat 0's post stands beside its core
/// with two scouts and seat 1's corner of the map as its probe area, on the
/// golden seed, for a Push of 300 s and one of 480 s.
///
/// A known threat is what a seat sees on the tick, so the cells under seat
/// 1's core gun are closed to a scout only while it sees the core. A scout
/// that picked its nearest open cell afresh on every decision stood on the
/// edge of its sight of the core from the tick it found it (4226) to the end
/// of the match, turning toward a cell under the gun, away from it and back,
/// over the same two columns, because the cell stayed unexplored and was open
/// again whenever the gun left its sight. A scout walking to a cell whose
/// scan column a seen gun covers has now looked at it
/// (`survey::looked_from_afar`), so the cell draws it back only once, a
/// reach memory later. Held here: no scout walks for a minute inside a box
/// of eight columns. (A scout that sights a gun over the cell it set off for
/// does turn round, once, and walks back the way it came: that is the rule,
/// and a box of eight columns over a minute lets it.)
#[test]
fn a_walking_scout_is_never_turned_on_the_spot_at_the_edge_of_its_sight() {
    let mut world = world(0x0000_0000_CA5C_ADED, 2, vec![300_000, 480_000], 2);
    // Seat 1's core gun is armed, as a visit's rote would arm it (a core's
    // gun starts a match stood down, decisions-log item 303): the case is
    // the cells under it.
    let their_core = core(&world, seat(1));
    world
        .install_rote(
            their_core,
            pharmakos_sim::rote::Machine::Core,
            &pharmakos_sim::rote::REACH_BASIC,
        )
        .expect("the rote table has room");
    let theirs = beacon_at(&world, core(&world, seat(1)));
    let post_at = world.standing_point([360, 30, 0]);
    let post = survey_post(&mut world, post_at);
    world.set_scouts(post, 2);
    world
        .add_area(post, AreaKind::Probe, theirs, boxed(200, 240, 383, 383))
        .expect("the probe area fits");
    let (_, walked, feed) = walked_over(world, 2);
    assert!(
        feed.iter()
            .any(|event| event.kind == EventKind::EnemyBeaconFound && event.seat == Some(seat(0))),
        "the recipe: a scout comes within sight of seat 1's core"
    );
    let compared = never_turned_on_the_spot(&walked);
    assert!(
        compared >= 50,
        "the scouts walked whole minutes of both Pushes, or this compares nothing: {compared}"
    );
}

/// A scout that sees a gun over the scan column it is walking to has looked
/// at that cell: the cell is marked on that tick, as a scan from its column
/// marks it, and is due a look again only once the mark is older than reach
/// memory (S3's plan, decision 7). The same match as
/// [`a_walking_scout_is_never_turned_on_the_spot_at_the_edge_of_its_sight`],
/// with one scout and one cell, whose scan column lies under seat 1's core
/// gun.
///
/// Without the mark the cell stayed unexplored for ever, and open again on
/// every tick the seat did not see the gun (a known threat is what a seat
/// sees on the tick): the scout walked up to the edge of its sight of the
/// core, turned for home, and turned back as soon as the core left its
/// sight, for the rest of the match. With several cells to scan it left for
/// the next one and came back to this one after each, as often as it had
/// nothing nearer.
///
/// Held: the scout marks the cell from outside the gun as it sees the core, and
/// carries both home (M7's `sense1b` and `sense1c-ground`), so its seat is told
/// of the core and that the area is surveyed on one tick; the scout never
/// stands inside the gun and lives, it never turns on the spot, and in the
/// second Push, longer than reach memory, it looks again and the mark is
/// renewed.
#[test]
fn a_scout_that_sees_a_gun_over_its_scan_cell_has_looked_at_it() {
    let mut world = world(0x0000_0000_CA5C_ADED, 2, vec![300_000, 480_000], 2);
    let theirs = beacon_at(&world, core(&world, seat(1)));
    let post_at = world.standing_point([360, 30, 0]);
    let post = survey_post(&mut world, post_at);
    world.set_scouts(post, 1);
    // One coarse cell: columns 336 to 351 both ways, scanned from (344, 344).
    world
        .add_area(post, AreaKind::Probe, theirs, boxed(336, 336, 351, 351))
        .expect("the probe area fits");
    let scan_from = world.standing_point([344, 344, 0]);
    let gun = Sq::of_radius(Fx::from_voxels(world.rules().core_weapon().range_voxels));
    assert!(
        Sq::between(scan_from, theirs) <= gun,
        "the recipe: the cell's scan column lies under seat 1's core gun"
    );
    let cell = pharmakos_sim::survey::cell_of([344, 344]).expect("a cell");
    let (runner, walked, feed) = walked_over(world, 2);
    let world = runner.world();

    let surveyed: Vec<u32> = feed
        .iter()
        .filter(|event| event.kind == EventKind::AreaSurveyed && event.seat == Some(seat(0)))
        .map(|event| event.tick.raw())
        .collect();
    let told = feed
        .iter()
        .find(|event| event.kind == EventKind::EnemyBeaconFound && event.seat == Some(seat(0)))
        .map(|event| event.tick.raw())
        .expect("the scout brings seat 1's core home");
    let [found] = surveyed[..] else {
        panic!("the area is reported surveyed once: {surveyed:?}");
    };
    assert_eq!(found, told, "both told as the scout comes home");
    let marked = world
        .explored()
        .explored_on(seat(0), cell)
        .expect("the cell is marked");
    assert!(
        marked > told,
        "the second Push is longer than reach memory, so the scout looked again: marked on {marked}, first told on {told}"
    );

    assert_eq!(live_scouts(world, seat(0)), 1, "the scout lives");
    let nearest = walked
        .iter()
        .flatten()
        .map(|(_, [x, y])| {
            let on = |c: i32| Fx::from_voxels(i16::try_from(c).expect("a column"));
            Sq::between([on(*x), on(*y), theirs[2]], theirs)
        })
        .min()
        .expect("the scout walked");
    let closest = walked
        .iter()
        .enumerate()
        .flat_map(|(i, row)| row.iter().map(move |(_, c)| (i, *c)))
        .min_by_key(|(_, [x, y])| {
            let on = |c: i32| Fx::from_voxels(i16::try_from(c).expect("a column"));
            Sq::between([on(*x), on(*y), theirs[2]], theirs)
        });
    assert!(
        nearest > gun,
        "the scout never walked under the gun: closest {closest:?}, core {:?}",
        column(theirs)
    );
    let compared = never_turned_on_the_spot(&walked);
    assert!(
        compared >= 50,
        "the scout walked whole minutes of both Pushes, or this compares nothing: {compared}"
    );
}

/// Rule A for a scout's next cell (decisions-log item 226 (5)): of two cells to
/// scan it takes the one it walks to soonest over the ground its seat knows, and
/// not the nearer by the line, which lies behind a wall. A wall its seat was not
/// told of moves no pick.
#[test]
fn a_scout_takes_the_cell_it_walks_to_soonest() {
    for told in [true, false] {
        let mut world = world(SEED, 2, vec![300_000], 2);
        // The middle of a coarse cell, with cells whose middles lie 48 columns
        // east of it, behind the wall, and 64 west.
        let here = [184, 184];
        let [near, soon] = [[232, 184], [120, 184]];
        let mut enc = Enc::with_capacity(64 * 1024);
        for y in 124..=244 {
            let top = world.voxels().top_solid_z(208, y).expect("ground");
            for z in (top + 1)..=(top + 3) {
                let edit = VoxelEdit::Set {
                    at: [208, y, z],
                    material: Material::STONE,
                    by: None,
                };
                file(&mut world, &mut enc, edit);
            }
        }
        for _ in 0..3 {
            world.step(&mut enc).expect("a tick");
        }
        if told {
            world.know_ground_directly(seat(0));
        }
        let at = world.standing_point([here[0], here[1], 0]);
        let post = survey_post(&mut world, at);
        for [x, y] in [near, soon] {
            let place = world.standing_point([x, y, 0]);
            world
                .add_area(
                    post,
                    AreaKind::Probe,
                    place,
                    boxed(x - 2, y - 2, x + 2, y + 2),
                )
                .expect("the probe area fits");
        }
        let scout = scout_at(&mut world, post, at);
        let mut runner = Runner::new(world).expect("a runner");
        assert_eq!(runner.begin_push(), Ok(true));
        play(&mut runner, 12, &mut Vec::new());
        let to = column(going(runner.world(), scout));
        assert_eq!(to, if told { soon } else { near }, "told of it: {told}");
    }
}
