// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Marks as places (M7's `sense1b2-marks`; `docs/design/sensing.md`, section
//! 4.1): a mark names where the machine that marked it last saw its contact. A
//! mortar shells that place, and every other gun fires only on what its own
//! eyes see.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::events::{ChallengeRead, ContactKind, Event, EventKind};
use pharmakos_sim::holdfast::{Grade, Press};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::marks::MarkRow;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::rote::{Act, Card, Machine, Reading, Shot};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::sight::Target;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, FileRefused, World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_5E45_0001;

const HOLD_FIRE: u8 = 1;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn world() -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![600_000],
            round_limit: 3,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn seat(raw: u8) -> SeatId {
    SeatId::new(raw)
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
        .map_or_else(|| panic!("seat {} has a core", of.raw()), BeaconId::new)
}

fn core_at(world: &World, of: SeatId) -> [Fx; 3] {
    let row = world.beacons().row_of(core(world, of)).expect("a core");
    world.beacons().positions()[row.index()]
}

/// The column halfway between the two cores: out of both seats' spheres and
/// their commanders' sight.
fn field(world: &World) -> [i32; 2] {
    let [ax, ay, _] = core_at(world, seat(0));
    let [bx, by, _] = core_at(world, seat(1));
    [
        i32::midpoint(ax.floor_voxels(), bx.floor_voxels()),
        i32::midpoint(ay.floor_voxels(), by.floor_voxels()),
    ]
}

/// Every edit set, a tick at a time as the queue has room, and the world
/// given back between ticks.
fn shaped(world: World, edits: &[([i32; 3], Material)]) -> World {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    // A world shaped once is in its Push already.
    runner.begin_push().expect("the Push begins");
    let mut left = edits;
    while !left.is_empty() {
        while let Some((&(at, material), rest)) = left.split_first() {
            match runner.world_mut().request_voxel_edit(VoxelEdit::Set {
                at,
                material,
                by: None,
            }) {
                Ok(()) => left = rest,
                Err(FileRefused::QueueFull { .. }) => break,
                Err(error) => panic!("an edit at {at:?}: {error:?}"),
            }
        }
        runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"));
    }
    runner.into_world()
}

/// The edits that level every column of the box `x0..=x1` by `y0..=y1` to
/// the top solid `z` of `level`.
fn levelled(
    world: &World,
    [x0, x1]: [i32; 2],
    [y0, y1]: [i32; 2],
    level: i32,
) -> Vec<([i32; 3], Material)> {
    let mut edits = Vec::new();
    for x in x0..=x1 {
        for y in y0..=y1 {
            let top = world.voxels().top_solid_z(x, y).expect("ground");
            for z in (top + 1)..=level {
                edits.push(([x, y, z], Material::STONE));
            }
            for z in (level + 1)..=top {
                edits.push(([x, y, z], Material::AIR));
            }
        }
    }
    edits
}

/// A wall of stone `high` voxels on every column of `x` by `y0..=y1`, over
/// ground levelled to `level`.
fn wall(x: i32, [y0, y1]: [i32; 2], level: i32, high: i32) -> Vec<([i32; 3], Material)> {
    let mut edits = Vec::new();
    for y in y0..=y1 {
        for z in (level + 1)..=(level + high) {
            edits.push(([x, y, z], Material::STONE));
        }
    }
    edits
}

/// A crater through the wall at `x`: the column cleared back to `level`.
fn crater(x: i32, [y0, y1]: [i32; 2], level: i32, high: i32) -> Vec<([i32; 3], Material)> {
    let mut edits = Vec::new();
    for y in y0..=y1 {
        for z in (level + 1)..=(level + high) {
            edits.push(([x, y, z], Material::AIR));
        }
    }
    edits
}

/// Where a thing stands on the column `(x, y)`: its standing point.
fn on(world: &World, x: i32, y: i32) -> [Fx; 3] {
    world.standing_point([x, y, 0])
}

/// A levelled strip across the field, 21 columns by 3, at the field's own
/// top: `(world, [x, y] of the strip's middle, the level)`.
fn strip() -> (World, [i32; 2], i32) {
    let world = world();
    let [x, y] = field(&world);
    let level = world.voxels().top_solid_z(x, y).expect("ground");
    let edits = levelled(&world, [x - 10, x + 10], [y - 1, y + 1], level);
    (shaped(world, &edits), [x, y], level)
}

/// A world in its Push, ready to be stepped.
fn running(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner.begin_push().expect("the Push begins");
    runner
}

/// Step `runner` `ticks` times, gathering what the ticks announce.
fn step(runner: &mut Runner, ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"))
            .expect("still in the Push");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
}

/// Whether the unit `id`'s own eyes see `target`.
fn own_eyes_see(world: &World, id: AssetId, target: Target) -> bool {
    world
        .sensor_of(id)
        .is_some_and(|eyes| world.sensor_sees(&eyes, target))
}

/// The line of sight drawn to the unit `id` as it stands.
fn target_of(world: &World, id: UnitId) -> Target {
    let row = world.units().row_of(id).expect("a unit").index();
    world.unit_target(row).expect("a target")
}

/// A beacon of `of` at `at` that holds its fire, so what stands at it fires
/// on nobody.
fn holding_fire(world: &mut World, of: SeatId, at: [Fx; 3]) -> BeaconId {
    let id = world
        .place_beacon_directly(of, at, MandateKind::Build, PRIORITY_NORMAL)
        .unwrap_or_else(|| panic!("a beacon for seat {}", of.raw()));
    world.set_common(
        id,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 0,
        },
    );
    id
}

/// The card lines `gun` fired on a unit of seat 1's. A raw card fires on its
/// own seat's walkers too (decisions-log item 290 (3)), so only seat 1's
/// count: the target's seat is the value's third byte.
fn fired_on_seat_1(feed: &[Event], gun: AssetId) -> Vec<Event> {
    feed.iter()
        .filter(|event| {
            event.kind == EventKind::FiredOnCard
                && event.subject == Some(gun)
                && (event.value >> 16) & 0xFF == 1
        })
        .copied()
        .collect()
}

/// Put `beacon` on the Survey writ, keeping its settings: with no list it
/// fields nothing and sends nothing out.
fn quiet(world: &mut World, beacon: BeaconId) {
    let row = world.beacons().row_of(beacon).expect("the beacon stands");
    let common = world.beacons().commons()[row.index()];
    world.set_writ(beacon, MandateKind::Survey);
    world.set_common(beacon, common);
}

/// Step `runner` `ticks` times, putting `unit` at one of `spots` and then
/// the other every few ticks, so a gun that fires on motion reads it moving.
fn jiggle(
    runner: &mut Runner,
    unit: UnitId,
    spots: [[Fx; 3]; 2],
    ticks: u32,
    feed: &mut Vec<Event>,
) {
    for tick in 0..ticks {
        if tick % 4 == 0 {
            let spot = spots[usize::from(tick % 8 == 0)];
            let _ = runner.world_mut().place_unit_directly(unit, spot);
        }
        step(runner, 1, feed);
    }
}

/// A Stake of seat 0's at `at` on the Survey writ, so it fields nothing,
/// with a gun of `kind` at `gun_at` running `cards`, vouched and
/// commissioned: the Stake and the gun.
fn gun_stake(
    world: &mut World,
    at: [Fx; 3],
    kind: StructureKind,
    gun_at: [Fx; 3],
    cards: &[Card],
) -> (BeaconId, AssetId) {
    let home = world
        .place_beacon_directly(seat(0), at, MandateKind::Build, PRIORITY_NORMAL)
        .expect("a Stake for seat 0");
    quiet(world, home);
    let gun = world
        .raise_structure(seat(0), home, kind, gun_at)
        .expect("a gun");
    world
        .install_rote(home, Machine::Structure(kind), cards)
        .expect("the rote installs");
    assert!(world.press_directly(home, Press::Vouch));
    assert!(world.press_directly(home, Press::Commission));
    (home, AssetId::of_structure(gun).expect("an asset"))
}

/// A gun that only marks what moves in its reach.
const MARKS: [Card; 1] = [Card {
    when: Reading::MotionInReach,
    act: Act::Mark,
}];

/// A gun that fires only on a marked contact.
const ON_A_MARK: [Card; 1] = [Card {
    when: Reading::MarkedInRange,
    act: Act::Fire(Shot::RAW),
}];

/// Seat 0's marking autocannon east of a seat 1 raider on the strip, on a
/// Stake cabled to a second Stake whose gun, of `kind` at `gun_at`, fires
/// only on marks.
fn a_mark_network(
    kind: StructureKind,
    gun_at: impl Fn(&World, i32, i32) -> [Fx; 3],
) -> MarkNetwork {
    let (mut world, [x, y], level) = strip();
    let marker_at = on(&world, x + 6, y);
    let marker_stake = on(&world, x + 8, y - 6);
    let (marker_home, _) = gun_stake(
        &mut world,
        marker_stake,
        StructureKind::Autocannon,
        marker_at,
        &MARKS,
    );
    let gun_at = gun_at(&world, x, y);
    let gun_stake_at = on(&world, x - 8, y - 6);
    let (gun_home, gun) = gun_stake(&mut world, gun_stake_at, kind, gun_at, &ON_A_MARK);
    assert!(world.lay_cable_directly(seat(0), marker_home, gun_home));
    let their_spot = on(&world, x, y + 60);
    let theirs = holding_fire(&mut world, seat(1), their_spot);
    let spots = [on(&world, x + 2, y), on(&world, x + 3, y)];
    let raider = world
        .field_unit(seat(1), theirs, UnitKind::Raider, spots[0])
        .expect("seat 1's raider");
    MarkNetwork {
        world,
        spots,
        raider,
        gun,
        gun_home,
        middle: [x, y],
        level,
    }
}

/// What [`a_mark_network`] sets up.
struct MarkNetwork {
    world: World,
    /// The two places the raider is put at by turns, so it moves.
    spots: [[Fx; 3]; 2],
    /// Seat 1's raider.
    raider: UnitId,
    /// The second gun, which fires only on marks.
    gun: AssetId,
    /// Its Stake.
    gun_home: BeaconId,
    /// The strip's middle column.
    middle: [i32; 2],
    /// The strip's level.
    level: i32,
}

/// A gun of the network takes a mark only where it sees the contact itself
/// (M7's `sense1a`; `sensing.md`, section 4.1): seat 0's marking gun sees a
/// raider and marks it, and the gun behind a wall, cabled to it, holds; with
/// the wall cratered it sees the raider, and fires on the mark.
#[test]
fn a_gun_takes_a_mark_only_where_it_sees_the_contact_itself() {
    let MarkNetwork {
        world,
        spots,
        raider,
        gun,
        gun_home,
        middle: [x, y],
        level,
    } = a_mark_network(StructureKind::Autocannon, |world, x, y| on(world, x - 6, y));
    let world = shaped(world, &wall(x - 2, [y - 1, y + 1], level, 6));
    let seen = target_of(&world, raider);
    assert!(world.seen_by(seat(0), seen), "the marking gun sees it");
    assert!(!own_eyes_see(&world, gun, seen), "the second gun does not");
    let mut runner = running(world);
    let mut feed = Vec::new();
    jiggle(&mut runner, raider, spots, 80, &mut feed);
    assert!(
        feed.iter().any(|event| event.kind == EventKind::MarkPosted),
        "the raider is marked"
    );
    for event in feed
        .iter()
        .filter(|event| event.kind == EventKind::MarkPosted)
    {
        assert_ne!(event.subject, Some(gun), "the second gun marks nothing");
    }
    assert_eq!(
        runner.world().grade_in_force(gun_home),
        Some(Grade::Commissioned),
        "the mark reaches the second gun's Stake"
    );
    assert!(
        fired_on_seat_1(&feed, gun).is_empty(),
        "the second gun holds on a mark it cannot see"
    );
    let world = shaped(
        runner.into_world(),
        &crater(x - 2, [y - 1, y + 1], level, 6),
    );
    let mut runner = running(world);
    jiggle(&mut runner, raider, spots, 80, &mut feed);
    let fired = fired_on_seat_1(&feed, gun);
    assert!(
        !fired.is_empty(),
        "with the wall cratered it fires on the mark"
    );
    assert_eq!(
        (fired[0].value >> 24) & 0xFF,
        i64::from(Reading::MarkedInRange.id()),
        "on its marked card"
    );
}

/// The one mark seat 0 holds.
fn the_mark(world: &World) -> MarkRow {
    match world.marks().rows() {
        [row] => *row,
        rows => panic!("one mark, not {rows:?}"),
    }
}

/// Where the raider stands out of every sight of seat 0's.
fn away(network: &MarkNetwork) -> [Fx; 3] {
    let [x, y] = network.middle;
    on(&network.world, x, y + 60)
}

/// The match as [`a_mark_network`] sets it up, run until seat 0 holds its
/// first mark, of the raider: it waits out of sight until the mortar, which
/// is raised with its cooldown still to run, stands ready.
fn marked(network: &MarkNetwork, feed: &mut Vec<Event>) -> Runner {
    let mut runner = running(network.world.clone());
    let away = away(network);
    for _ in 0..=shell_cooldown(runner.world()) {
        assert!(runner.world_mut().place_unit_directly(network.raider, away));
        step(&mut runner, 1, feed);
    }
    for tick in 0..200_u32 {
        if !runner.world().marks().is_empty() {
            return runner;
        }
        if tick.is_multiple_of(4) {
            let spot = network.spots[usize::from(tick.is_multiple_of(8))];
            assert!(runner.world_mut().place_unit_directly(network.raider, spot));
        }
        step(&mut runner, 1, feed);
    }
    panic!("the raider is never marked: {feed:?}");
}

/// How many ticks a mortar cools down between two shells.
fn shell_cooldown(world: &World) -> u32 {
    let mortar = world.rules().structure(StructureKind::Mortar);
    let weapon = mortar.and_then(|row| row.weapon).expect("a mortar's");
    weapon.cooldown_ticks()
}

/// Kill `unit` where it stands, by a hit nobody is credited with.
fn kill(world: &mut World, unit: UnitId) {
    world
        .request_damage(DamageOrder {
            target: DamageTarget::Unit(unit),
            amount: Damage::new(100_000).expect("a positive amount"),
            by: seat(0),
            source: None,
        })
        .expect("the order files");
}

/// A mortar shells the place a mark names, once its contact has stepped out of
/// every sight, and when it has fallen: nobody told it either (M7's
/// `sense1b2-marks`; `sensing.md`, section 4.1). It sees neither the place nor
/// the contact itself.
#[test]
fn a_mortar_shells_a_marks_place_after_its_contact_steps_out_of_sight() {
    let network = a_mark_network(StructureKind::Mortar, |world, x, y| on(world, x - 13, y));
    let away = away(&network);
    for falls in [false, true] {
        let mut feed = Vec::new();
        let mut runner = marked(&network, &mut feed);
        let mark = the_mark(runner.world());
        let last_seen = target_of(runner.world(), network.raider);
        assert_eq!(mark.at, last_seen.at, "the place it was seen at");
        assert!(!own_eyes_see(runner.world(), network.gun, last_seen));
        assert!(
            runner.world().shells().is_empty(),
            "a mark is read from the next beat"
        );
        if falls {
            kill(runner.world_mut(), network.raider);
        } else {
            assert!(runner.world_mut().place_unit_directly(network.raider, away));
            let gone = target_of(runner.world(), network.raider);
            assert!(!runner.world().seen_by(seat(0), gone), "out of every sight");
        }
        feed.clear();
        step(&mut runner, 2, &mut feed);
        assert_eq!(
            runner.world().shells().aims(),
            [last_seen.at],
            "it shells the mark's place; the contact falls: {falls}"
        );
        let shot = fired_on_seat_1(&feed, network.gun);
        assert_eq!(shot.len(), 1, "{feed:?}");
        assert_eq!(
            (shot[0].value >> 24) & 0xFF,
            i64::from(Reading::MarkedInRange.id()),
            "on its marked card"
        );
        // The one that falls is hit at the end of this beat, and is marked
        // once more before it.
        let mark = MarkRow {
            seen: mark.seen + u32::from(falls),
            ..mark
        };
        assert_eq!(
            the_mark(runner.world()),
            mark,
            "the mark says nothing of where its contact went"
        );
        // It lapses by its own time, and never by what became of the contact.
        let lasts = runner.world().rules().cable().mark_ticks.get();
        let cooled = mark.seen + 1 + shell_cooldown(runner.world());
        assert!(cooled + 1 < mark.seen + lasts, "a second shell in its time");
        while runner.world().tick().raw() < cooled {
            step(&mut runner, 1, &mut feed);
        }
        assert_eq!(
            runner.world().shells().aims(),
            [last_seen.at],
            "it shells the place again; the contact falls: {falls}"
        );
        assert_eq!(
            runner.world().units().row_of(network.raider).is_err(),
            falls,
            "and by now it has"
        );
        while runner.world().tick().raw() + 1 < mark.seen + lasts {
            step(&mut runner, 1, &mut feed);
        }
        assert_eq!(the_mark(runner.world()), mark);
        step(&mut runner, 2, &mut feed);
        assert!(runner.world().marks().is_empty(), "unmarked for its time");
    }
}

/// A Stake in doubt never says where a contact that counts is: with one contact
/// marked by two Stakes at two places, the nearer by the one in doubt, a mortar
/// shells the place the other gave, and a card that reads unconfirmed contacts
/// passes the contact over, since a mark confirms it (items 337 (3) and
/// 342 (1)).
#[test]
fn a_mortar_never_shells_the_place_only_a_stake_in_doubt_gives() {
    let holds = |when: Reading| Card {
        when,
        act: Act::HoldFire,
    };
    let (mut world, [x, y], _) = strip();
    let (gun_at, stake_at) = (on(&world, x - 13, y), on(&world, x - 8, y - 6));
    let cards = [holds(Reading::UnconfirmedInRange), ON_A_MARK[0]];
    let (home, mortar) = gun_stake(&mut world, stake_at, StructureKind::Mortar, gun_at, &cards);
    let [wary, sure] = [-24, -18].map(|dy| {
        let (gun_at, stake_at) = (on(&world, x - 10, y + dy), on(&world, x - 8, y + dy));
        let kind = StructureKind::Autocannon;
        let resting = [holds(Reading::MotionInReach)];
        gun_stake(&mut world, stake_at, kind, gun_at, &resting).0
    });
    assert!(world.lay_cable_directly(seat(0), home, sure));
    assert!(world.lay_cable_directly(seat(0), sure, wary));
    assert!(world.doubt_directly(wary));
    let away = on(&world, x, y + 60);
    let theirs = holding_fire(&mut world, seat(1), away);
    let raider = world
        .field_unit(seat(1), theirs, UnitKind::Raider, away)
        .expect("seat 1's raider");
    let mut runner = running(world);
    let mut feed = Vec::new();
    for _ in 0..=shell_cooldown(runner.world()) {
        assert!(runner.world_mut().place_unit_directly(raider, away));
        step(&mut runner, 1, &mut feed);
    }
    let contact = AssetId::of_unit(raider).expect("an asset").raw();
    let [near, far] = [(wary, x), (sure, x + 5)].map(|(poster, column)| {
        let at = on(runner.world(), column, y);
        assert!(runner.world_mut().place_unit_directly(raider, at));
        let world = runner.world_mut();
        assert!(world.post_mark_directly(seat(0), contact, poster));
        at
    });
    assert!(runner.world_mut().place_unit_directly(raider, away));
    let places: Vec<_> = runner
        .world()
        .marks()
        .rows()
        .iter()
        .map(|row| row.at)
        .collect();
    assert_eq!(places, [near, far], "each Stake's own place");
    for stake in [home, wary, sure] {
        let grade = runner.world().grade_in_force(stake);
        assert_eq!(grade, Some(Grade::Commissioned), "on the network");
    }
    feed.clear();
    step(&mut runner, 4, &mut feed);
    assert_eq!(fired_on_seat_1(&feed, mortar).len(), 1, "{feed:?}");
    assert_eq!(runner.world().shells().aims(), [far]);
}

/// Who stands beside the line of fire, where the gun does not see it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hidden {
    /// A scout of the gun's seat, made with its kin tag.
    Scout,
    /// The seat's Keybearer.
    Keybearer,
}

/// Clear line spares the friends the gun knows of, and no other: a scout behind
/// a screen beside the line does not hold the shot, until kin on the network
/// passes its place on from the Stake that sees it; and the seat's own
/// Keybearer there always does, seen or not (`sensing.md`, section 4.1; items
/// 300 and 301).
#[test]
fn clear_line_spares_a_hidden_friend_only_once_the_gun_is_told_of_it() {
    use pharmakos_proto::gp::v1::Licence;
    use pharmakos_sim::rote::{Check, Chooser};
    for (who, kin, fires) in [
        (Hidden::Scout, false, true),
        (Hidden::Scout, true, false),
        (Hidden::Keybearer, false, false),
    ] {
        let mut world = world();
        let [x, y] = field(&world);
        let level = world.voxels().top_solid_z(x, y).expect("ground");
        let flat = levelled(&world, [x - 10, x + 10], [y - 1, y + 8], level);
        world = shaped(world, &flat);
        let card = Card {
            when: Reading::MotionInReach,
            act: Act::Fire(Shot {
                check: Check::ClearLine,
                choose: Chooser::Nearest,
            }),
        };
        let (gun_at, stake_at) = (on(&world, x - 6, y), on(&world, x - 8, y - 6));
        let kind = StructureKind::Autocannon;
        let (home, gun) = gun_stake(&mut world, stake_at, kind, gun_at, &[card]);
        let (rest_at, watch_at) = (on(&world, x + 6, y + 8), on(&world, x, y + 8));
        let resting = [Card {
            when: Reading::MotionInReach,
            act: Act::HoldFire,
        }];
        let (watcher, _) = gun_stake(&mut world, watch_at, kind, rest_at, &resting);
        assert!(world.lay_cable_directly(seat(0), home, watcher));
        assert!(world.award_licence_directly(seat(0), Licence::ClearLine, 0));
        if kin {
            assert!(world.award_licence_directly(seat(0), Licence::KinNetwork, 0));
        }
        // Homeward is past the friend, so as the raider walks the line of fire
        // nears it.
        let theirs_at = on(&world, x, y + 60);
        let theirs = holding_fire(&mut world, seat(1), theirs_at);
        let spots = [on(&world, x + 2, y), on(&world, x + 3, y)];
        let raider = world
            .field_unit(seat(1), theirs, UnitKind::Raider, theirs_at)
            .expect("seat 1's raider");
        let beside = on(&world, x, y + 2);
        let friend = match who {
            Hidden::Scout => world
                .field_kin_unit(seat(0), watcher, UnitKind::Scout, beside)
                .expect("a scout"),
            Hidden::Keybearer => world.commander_of(seat(0)).expect("a commander"),
        };
        let screen: Vec<_> = (x - 5..=x + 1)
            .flat_map(|column| wall(column, [y + 1, y + 1], level, 6))
            .collect();
        let mut runner = running(shaped(world, &screen));
        let mut feed = Vec::new();
        // The raider comes once the two Stakes are joined.
        step(&mut runner, 4, &mut feed);
        for tick in 0..100_u32 {
            assert!(runner.world_mut().place_unit_directly(friend, beside));
            if tick.is_multiple_of(4) {
                let spot = spots[usize::from(tick.is_multiple_of(8))];
                // Refused once the shots have killed it.
                let _ = runner.world_mut().place_unit_directly(raider, spot);
            }
            let hidden = target_of(runner.world(), friend);
            assert!(!own_eyes_see(runner.world(), gun, hidden), "{who:?}");
            let stake = AssetId::of_beacon(watcher).expect("an asset");
            assert!(own_eyes_see(runner.world(), stake, hidden), "{who:?}");
            step(&mut runner, 1, &mut feed);
        }
        let opened = fired_on_seat_1(&feed, gun);
        assert_eq!(!opened.is_empty(), fires, "{who:?}, kin {kin}: {opened:?}");
    }
}

/// A mark's place moves with its contact while the machine that marked it sees
/// it, and with no card reading it: the Sentry marks what moves in its arc,
/// and the raider walks on behind it, out of the arc and in its eyes. Behind a
/// wall, the place stays where the Sentry last saw it.
#[test]
fn a_mark_follows_its_contact_while_its_marker_sees_it() {
    let (mut world, [x, y], level) = strip();
    let gun_at = on(&world, x, y);
    let stake_at = on(&world, x + 2, y - 6);
    let (home, gun) = gun_stake(
        &mut world,
        stake_at,
        StructureKind::Sentry,
        gun_at,
        &[Card {
            when: Reading::MotionInArc,
            act: Act::Mark,
        }],
    );
    // A second Stake, so the first is joined and works as Commissioned.
    let (other_at, other_gun) = (on(&world, x + 12, y - 6), on(&world, x + 14, y - 4));
    let (other, _) = gun_stake(
        &mut world,
        other_at,
        StructureKind::Sentry,
        other_gun,
        &[Card {
            when: Reading::MotionInArc,
            act: Act::HoldFire,
        }],
    );
    assert!(world.lay_cable_directly(seat(0), home, other));
    let their_spot = on(&world, x, y + 60);
    let theirs = holding_fire(&mut world, seat(1), their_spot);
    let ahead = on(&world, x, y + 6);
    let raider = world
        .field_unit(seat(1), theirs, UnitKind::Raider, ahead)
        .expect("seat 1's raider");
    let world = shaped(world, &wall(x - 6, [y - 2, y + 2], level, 6));
    let mut runner = running(world);
    let mut feed = Vec::new();
    let spots = [ahead, on(runner.world(), x + 1, y + 6)];
    for _ in 0..20 {
        if !runner.world().marks().is_empty() {
            break;
        }
        jiggle(&mut runner, raider, spots, 8, &mut feed);
    }
    let marked = the_mark(runner.world());
    assert_eq!(marked.marker, gun.raw(), "the Sentry's");
    assert_eq!(marked.at, target_of(runner.world(), raider).at);
    let (beside, hidden) = (on(runner.world(), x - 4, y), on(runner.world(), x - 9, y));
    let mut last = marked.at;
    for (spot, seen) in [(beside, true), (hidden, false)] {
        assert!(runner.world_mut().place_unit_directly(raider, spot));
        let target = target_of(runner.world(), raider);
        assert_eq!(own_eyes_see(runner.world(), gun, target), seen);
        step(&mut runner, 1, &mut feed);
        if seen {
            last = target_of(runner.world(), raider).at;
        }
        let now = the_mark(runner.world());
        assert_eq!(now.at, last, "seen: {seen}");
        assert_eq!(now.seen, marked.seen, "no card marked it again");
    }
}

/// A Sentry that marks the structures and Stakes it sees.
const MARKS_BUILDINGS: [Card; 1] = [Card {
    when: Reading::StructureInSight,
    act: Act::Mark,
}];

/// How many beats until a Sentry at a Stake cabled before the Push marks what
/// it sees: the first ends with the network joined, and the second marks.
const UNTIL_MARKED: u32 = 2;

/// Seat 0's Sentry on the strip, marking the buildings it sees, on a Stake
/// cabled to a second Stake whose gun, of `kind` at the strip's western end,
/// runs `cards`; and a Generator and a Stake of seat 1's, both west of the
/// Sentry, out of the quarter it faces and inside its eyes, the Generator the
/// nearer.
struct Buildings {
    world: World,
    sentry: AssetId,
    gun: AssetId,
    generator: StructureId,
    stake: BeaconId,
}

fn buildings(kind: StructureKind, cards: &[Card]) -> Buildings {
    let (mut world, [x, y], _) = strip();
    let (sentry_at, sentry_stake) = (on(&world, x + 6, y), on(&world, x + 8, y - 6));
    let (sentry_home, sentry) = gun_stake(
        &mut world,
        sentry_stake,
        StructureKind::Sentry,
        sentry_at,
        &MARKS_BUILDINGS,
    );
    let (gun_at, gun_stake_at) = (on(&world, x - 13, y), on(&world, x - 8, y - 6));
    let (gun_home, gun) = gun_stake(&mut world, gun_stake_at, kind, gun_at, cards);
    assert!(world.lay_cable_directly(seat(0), sentry_home, gun_home));
    let (stake_at, generator_at) = (on(&world, x - 4, y), on(&world, x + 1, y));
    let stake = holding_fire(&mut world, seat(1), stake_at);
    quiet(&mut world, stake);
    let generator = world
        .raise_structure(seat(1), stake, StructureKind::Generator, generator_at)
        .expect("seat 1's Generator");
    Buildings {
        world,
        sentry,
        gun,
        generator,
        stake,
    }
}

/// A Commissioned Sentry marks the nearest building it sees, behind it as
/// well as before it, and a mortar the mark reaches shells its place. No other
/// gun fires on a marked building, seeing it or not (M7's `sense1b2-marks`;
/// `sensing.md`, section 4.1).
#[test]
fn a_commissioned_sentry_marks_a_structure_and_a_mortar_shells_it() {
    for (kind, fires) in [
        (StructureKind::Mortar, true),
        (StructureKind::Autocannon, false),
    ] {
        let set = buildings(kind, &ON_A_MARK);
        let generator = AssetId::of_structure(set.generator).expect("an asset");
        let row = set.world.structures().row_of(set.generator).expect("it");
        let place = set.world.structures().positions()[row.index()];
        let target = Target::structure(set.world.rules(), StructureKind::Generator, place);
        assert!(own_eyes_see(&set.world, set.sentry, target));
        // The mortar does not see the building, and the autocannon does.
        assert_eq!(own_eyes_see(&set.world, set.gun, target), !fires);
        let mut runner = running(set.world);
        let mut feed = Vec::new();
        step(&mut runner, UNTIL_MARKED, &mut feed);
        let mark = the_mark(runner.world());
        assert_eq!(
            (mark.contact, mark.contact_seat, mark.kind, mark.at),
            (
                generator.raw(),
                1,
                ContactKind::Structure(StructureKind::Generator),
                place
            )
        );
        step(&mut runner, 100, &mut feed);
        let shot = fired_on_seat_1(&feed, set.gun);
        assert_eq!(!shot.is_empty(), fires, "{kind:?}: {feed:?}");
        assert!(fired_on_seat_1(&feed, set.sentry).is_empty(), "it marks");
        if let Some(shot) = shot.first() {
            assert_eq!(
                ContactKind::at(
                    shot.value,
                    pharmakos_sim::events::FIRED_ON_CARD_KIND_SHIFT,
                    pharmakos_sim::events::FIRED_ON_CARD_CLASS_SHIFT
                ),
                Some(ContactKind::Structure(StructureKind::Generator)),
                "the line says a building, never the unit its kind's id names"
            );
            assert_eq!(runner.world().shells().aims().first(), Some(&place));
        }
    }
}

/// Raze `target`, by a hit nobody is credited with.
fn raze(world: &mut World, target: DamageTarget) {
    world
        .request_damage(DamageOrder {
            target,
            amount: Damage::new(100_000).expect("a positive amount"),
            by: seat(0),
            source: None,
        })
        .expect("the order files");
}

/// A building stands still, so a mark of one lapses at once when the machine
/// that marked it sees its place empty (item 351 (6), read of marks), and the
/// next nearest is marked, a Stake among them. A building that falls where its
/// marker no longer looks is told to nobody, and its mark runs its time.
#[test]
fn a_marked_structure_seen_gone_lapses_at_once() {
    let resting = [Card {
        when: Reading::MotionInReach,
        act: Act::HoldFire,
    }];
    let set = buildings(StructureKind::Autocannon, &resting);
    let generator = AssetId::of_structure(set.generator).expect("an asset");
    let mut runner = running(set.world);
    let mut feed = Vec::new();
    step(&mut runner, UNTIL_MARKED, &mut feed);
    let marked = the_mark(runner.world());
    assert_eq!(marked.contact, generator.raw(), "the nearer of the two");

    // The Sentry falls first, so nobody sees the Generator go.
    let mut blind = running(runner.world().clone());
    let sentry = StructureId::new(set.sentry.index());
    raze(blind.world_mut(), DamageTarget::Structure(sentry));
    step(&mut blind, 1, &mut feed);
    raze(blind.world_mut(), DamageTarget::Structure(set.generator));
    step(&mut blind, 10, &mut feed);
    assert!(
        blind.world().structures().row_of(set.generator).is_err(),
        "the Generator is gone"
    );
    let held = the_mark(blind.world());
    assert_eq!((held.contact, held.at), (marked.contact, marked.at));

    raze(runner.world_mut(), DamageTarget::Structure(set.generator));
    // The hit lands at the end of its tick; on the next beat the Sentry sees
    // the place empty.
    step(&mut runner, 2, &mut feed);
    let next = the_mark(runner.world());
    assert_eq!(
        (next.contact, next.kind),
        (
            AssetId::of_beacon(set.stake).expect("an asset").raw(),
            ContactKind::Stake
        ),
        "the Generator's mark is gone, and the Stake is marked in its place"
    );
}

/// A `mark_posted` line says a structure or a Stake by two bits every line
/// before M7 holds zero, so an older line still reads as the unit's it was.
#[test]
fn a_structure_marks_value_says_a_structure_and_an_older_value_reads_as_a_unit() {
    let set = buildings(StructureKind::Mortar, &ON_A_MARK);
    let mut runner = running(set.world);
    let mut feed = Vec::new();
    step(&mut runner, UNTIL_MARKED, &mut feed);
    let posted = feed
        .iter()
        .find(|event| event.kind == EventKind::MarkPosted)
        .expect("the mark is told");
    let read = ChallengeRead::of_value(posted.value).expect("this build's own line");
    assert_eq!(
        (read.contact, read.contact_seat, read.answered),
        (
            ContactKind::Structure(StructureKind::Generator),
            seat(1),
            false
        )
    );
    assert_eq!(posted.value & 0b110, 0b010, "the structure's bit");
    // What a build before M7 wrote for a raider of seat 1's a Sentry marked.
    let older = (i64::from(UnitKind::Raider.id()) << 8) | (1 << 16);
    assert_eq!(
        ChallengeRead::of_value(older).map(|read| read.contact),
        Some(ContactKind::Unit(UnitKind::Raider))
    );
}

/// The gun of the saved network that did not post its one mark.
fn the_other_gun(save: &Snapshot) -> u32 {
    let asset = |id: &u32| AssetId::of_structure(StructureId::new(*id)).expect("an asset");
    let mut guns = save.structure_id.iter().map(|id| asset(id).raw());
    guns.find(|gun| *gun != save.mark_marker[0])
        .expect("two guns")
}

/// The columns one mark takes in a save, changed one at a time.
type MarkChange = (&'static str, fn(&mut Snapshot));

/// Marks no run posts, each one change away from one that a run did.
const BROKEN_MARKS: &[MarkChange] = &[
    ("a contact column that is short", |s| {
        s.mark_contact.pop();
    }),
    ("a contact's seat column that is short", |s| {
        s.mark_contact_seat.pop();
    }),
    ("a contact's kind column that is short", |s| {
        s.mark_contact_kind.pop();
    }),
    ("a marker column that is short", |s| {
        s.mark_marker.pop();
    }),
    ("a place column that is short", |s| {
        s.mark_at.pop();
    }),
    ("a contact of its own seat", |s| s.mark_contact_seat[0] = 0),
    ("a contact of the seat that does not own it", |s| {
        s.mark_contact_seat[0] = 2;
    }),
    ("a kind the contact's row denies", |s| {
        s.mark_contact_kind[0] = UnitKind::Scout.id();
    }),
    ("a kind no unit has", |s| s.mark_contact_kind[0] = 250),
    ("a contact never issued", |s| {
        s.mark_contact[0] = 9_999;
    }),
    ("a marker never raised", |s| {
        s.mark_marker[0] = AssetId::of_structure(StructureId::new(9_999))
            .expect("an asset")
            .raw();
    }),
    ("a marker of another Stake", |s| {
        s.mark_marker[0] = the_other_gun(s);
    }),
    ("a marker that runs no rote", |s| {
        let marker = AssetId::new(s.mark_marker[0]).index();
        let row = s.structure_id.iter().position(|id| *id == marker);
        s.structure_kind[row.expect("its row")] = StructureKind::Generator.id();
    }),
    ("a poster never raised", |s| {
        s.mark_poster[0] = 9_999;
        s.mark_marker[0] = AssetId::of_beacon(BeaconId::new(9_999))
            .expect("an asset")
            .raw();
    }),
    ("a marker that is a unit", |s| {
        s.mark_marker[0] = s.mark_contact[0];
    }),
];

/// A mark's every column goes round a save, moves the hash, and is refused at
/// a restore where no run could have written it. A save of the version before
/// M7's marks is refused whole.
#[test]
fn a_restore_refuses_a_mark_no_run_posts() {
    let network = a_mark_network(StructureKind::Mortar, |world, x, y| on(world, x - 13, y));
    let mut feed = Vec::new();
    let runner = marked(&network, &mut feed);
    let save = Snapshot::capture(runner.world()).expect("a save");
    let restore = |save: &Snapshot| {
        let mut fresh = network.world.clone();
        save.restore_into(&mut fresh).map(|()| fresh)
    };
    let back = restore(&save).expect("the save as written restores");
    assert_eq!(back.marks().rows(), runner.world().marks().rows());
    assert_eq!(back.state_hash(), runner.world().state_hash());
    let mut elsewhere = save.clone();
    elsewhere.mark_at[0][0] += 1 << 16;
    let moved = restore(&elsewhere).expect("another place restores");
    assert_ne!(moved.state_hash(), back.state_hash(), "the place is hashed");
    for (what, change) in BROKEN_MARKS {
        let mut broken = save.clone();
        change(&mut broken);
        let refused = restore(&broken).expect_err(what);
        assert!(
            matches!(
                refused,
                SnapshotError::OutOfRange("mark") | SnapshotError::Ragged("mark")
            ),
            "{what}: {refused}"
        );
    }
    let mut older = save;
    older.version = 29;
    assert!(
        matches!(
            Snapshot::from_bytes(&older.to_bytes().expect("its bytes")),
            Err(SnapshotError::Version { found: 29, .. })
        ),
        "a save of version 29 holds no mark's place"
    );
}
