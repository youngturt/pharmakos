// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! M8's `orders1`: a raid fights by everything it left with, and its Stake
//! fields nobody in place of raiders it has not heard are lost
//! (`docs/design/m8-plan.md`, section 2; `docs/design/sensing.md`, section 4.1).
//!
//! An order reaches a Stake as a playbook's visit writes it: the commander walks
//! to the Stake and commits the row while the raid is held in the field. The rest
//! is put in the world through fixture seams, as `tests/attack.rs` does.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_sim::attack::{Aim, AttackRow, AttackSettings, Phase};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::interpreter::{Plan, StepFailed, StepFailure};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::say::{EntryRow, ForWhom, SayColumns, SayEntry, SayList, Says, What, When};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    BeaconId, ColumnBox, Common, PRIORITY_NORMAL, SeatId, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{
    DamageOrder, DamageTarget, FileRefused, World, WorldConfig, seat_avoid_room_of,
    seat_loss_room_of,
};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_0B0E_0001;
const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);

/// `MandateSettings.Roe`'s wire value for it.
const FREE_FIRE: u8 = 3;

/// More ticks than a decision interval, so every Stake has decided and every
/// machine has looked and reported at least once.
const A_DECISION: u32 = 12;
/// Enough ticks for a Stake that wants a raider to have paid for one and made it.
const A_WHILE: u32 = 400;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn world(segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

/// A Push no test here plays to its end.
const LONG: i32 = 600_000;

fn core(world: &World, of: SeatId) -> BeaconId {
    let row = world.beacons().row_of_ordinal(of, 0).expect("a core");
    BeaconId::new(world.beacons().ids()[row])
}

fn column(world: &World, stake: BeaconId) -> [i32; 2] {
    let row = world.beacons().row_of(stake).expect("a Stake").index();
    pharmakos_sim::targeting::column_of(world.beacons().positions()[row])
}

/// The column halfway between the two cores, far out of sight of both.
fn field(world: &World) -> [i32; 2] {
    let [ax, ay] = column(world, core(world, OURS));
    let [bx, by] = column(world, core(world, THEIRS));
    [i32::midpoint(ax, bx), i32::midpoint(ay, by)]
}

fn on(world: &World, [x, y]: [i32; 2]) -> [Fx; 3] {
    world.standing_point([x, y, 0])
}

fn voxel(at: [Fx; 3]) -> [i16; 3] {
    at.map(|axis| i16::try_from(axis.floor_voxels()).expect("a voxel"))
}

fn area([lx, ly]: [i32; 2], [hx, hy]: [i32; 2]) -> ColumnBox {
    let axis = |axis: i32| i16::try_from(axis).expect("a column");
    ColumnBox::new([axis(lx), axis(ly)], [axis(hx), axis(hy)]).expect("a box")
}

/// Bring the ground of the field west of its middle to one level, which seat 0
/// knows, so what a raider walks round there is an area and no slope.
fn level_the_field(world: &mut World) {
    let [x, y] = field(world);
    let level = world.voxels().top_solid_z(x, y).expect("ground");
    let mut edits = Vec::new();
    for column in (x - 42)..=(x + 2) {
        for row in (y - 14)..=(y + 14) {
            let top = world.voxels().top_solid_z(column, row).expect("ground");
            edits.extend(((top + 1)..=level).map(|z| ([column, row, z], Material::STONE)));
            edits.extend(((level + 1)..=top).map(|z| ([column, row, z], Material::AIR)));
        }
    }
    let mut enc = Enc::with_capacity(0);
    let mut left = edits.as_slice();
    while let Some((&(at, material), rest)) = left.split_first() {
        match world.request_voxel_edit(VoxelEdit::Set {
            at,
            material,
            by: None,
        }) {
            Ok(()) => left = rest,
            Err(FileRefused::QueueFull { .. }) => {
                world.step(&mut enc).expect("a tick");
            }
            Err(error) => panic!("an edit at {at:?}: {error:?}"),
        }
    }
    world.step(&mut enc).expect("a tick");
    world.know_ground_directly(OURS);
}

/// An Attack Stake of seat 0's on `at`, sending one raider at a time at `aim`,
/// joined to its core.
fn attack_stake(world: &mut World, at: [i32; 2], aim: [Fx; 3], avoid: &[ColumnBox]) -> BeaconId {
    let at = on(world, at);
    let post = world
        .place_beacon_directly(OURS, at, MandateKind::Attack, PRIORITY_NORMAL)
        .expect("a Stake");
    world.set_common(
        post,
        Common {
            roe: FREE_FIRE,
            retreat_hp_pct: 0,
        },
    );
    let settings = AttackSettings {
        aim: Aim::Voxel(voxel(aim)),
        force_size: Some(1),
        waves: 1,
        ..AttackSettings::default()
    };
    assert!(world.set_attack(post, settings, avoid));
    let home = core(world, OURS);
    assert!(world.lay_cable_directly(OURS, home, post), "laid");
    post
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

/// [`play`], putting `unit` back at `at` before every tick.
fn held(runner: &mut Runner, (unit, at): (UnitId, [Fx; 3]), ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        assert!(runner.world_mut().place_unit_directly(unit, at), "put");
        play(runner, 1, feed);
    }
}

fn count(feed: &[Event], kind: EventKind) -> usize {
    feed.iter()
        .filter(|event| event.kind == kind && event.seat == Some(OURS))
        .count()
}

/// How many raiders seat 0's Stakes made.
fn raiders_made(feed: &[Event]) -> usize {
    let made = |event: &&Event| {
        event.kind == EventKind::UnitFabricated
            && event.seat == Some(OURS)
            && event.value == i64::from(UnitKind::Raider.id())
    };
    feed.iter().filter(made).count()
}

/// Seat 1 takes `amount` hit points from `unit` on the next tick.
fn hurt(runner: &mut Runner, unit: UnitId, amount: i64) {
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Unit(unit),
            amount: Damage::new(amount).expect("a positive amount"),
            by: THEIRS,
            source: None,
        })
        .expect("the order is filed");
}

fn row(runner: &Runner, post: BeaconId) -> AttackRow {
    *runner.world().attack().row_of(post).expect("an Attack row")
}

/// The raiders the Stake `post` has not heard are lost.
fn unheard(runner: &Runner, post: BeaconId) -> Vec<u32> {
    let waits = runner.world().attack().unheard().iter();
    waits
        .filter(|(by, _)| *by == post)
        .map(|(_, raider)| *raider)
        .collect()
}

fn kept(runner: &Runner, post: BeaconId) -> Vec<ColumnBox> {
    runner.world().attack().kept_of(post).collect()
}

/// The raid the tests of what it left with send out, with the commander on its
/// way to change its Stake's mind.
struct Raid {
    runner: Runner,
    post: BeaconId,
    raider: UnitId,
    /// Where the raider is held, in the field.
    out: [Fx; 3],
    /// Where it was sent: straight across [`Raid::across`] from there.
    aim: [Fx; 3],
    /// The area it left with, between the two.
    across: ColumnBox,
    /// What seat 0's commander was sealed with.
    plan: Plan,
}

/// The new area the commander writes at the Stake, away from everything.
fn elsewhere(world: &World) -> ColumnBox {
    let [x, y] = field(world);
    area([x + 20, y], [x + 22, y + 2])
}

/// The threshold the commander writes: any wound at all sends a raider home.
const TOLD_PCT: u8 = 100;

/// A raid out of touch, its Stake told of a new area and a new threshold by a
/// visit while it was: `b_01` stands near the core.
fn a_raid_told_nothing() -> Raid {
    let mut fixture = world(LONG);
    level_the_field(&mut fixture);
    let [x, y] = field(&fixture);
    let (out, aim) = (on(&fixture, [x - 38, y]), on(&fixture, [x - 2, y]));
    let across = area([x - 25, y - 6], [x - 15, y + 6]);
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    let post = attack_stake(&mut fixture, [cx + 6, cy + 6], aim, &[across]);
    let there = on(&fixture, [cx + 6, cy + 6]);
    let raider = fixture
        .field_unit(OURS, post, UnitKind::Raider, there)
        .expect("a raider");
    let told = elsewhere(&fixture);
    let plan = visits(&[("b_01", areas(&[told]), Some(TOLD_PCT))]);
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(OURS, plan.clone())
        .expect("a Lull takes a seal");
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert_eq!(count(&feed, EventKind::AttackLaunched), 1, "it launches");
    assert!(kept(&runner, post).is_empty(), "nothing to keep yet");
    while count(&feed, EventKind::RowCommitted) == 0 {
        assert_eq!(count(&feed, EventKind::StepFailed), 0);
        assert!(feed.len() < 10_000, "the visit commits");
        held(&mut runner, (raider, out), 1, &mut feed);
    }
    assert_eq!(count(&feed, EventKind::AttackEnded), 0, "still out");
    let world = runner.world();
    let live: Vec<_> = world.attack().avoid_of(post).collect();
    assert_eq!(live, [told], "what the Stake holds");
    let common = world.beacons().commons()[world.beacons().row_of(post).unwrap().index()];
    assert_eq!(common.retreat_hp_pct, TOLD_PCT);
    Raid {
        runner,
        post,
        raider,
        out,
        aim,
        across,
        plan,
    }
}

/// The `avoid_areas` of `list`, as a playbook writes them.
fn areas(list: &[ColumnBox]) -> String {
    let point = |[x, y]: [i16; 2]| format!("{{\"x\":{x},\"y\":{y},\"z\":0}}");
    let boxes: Vec<String> = list
        .iter()
        .map(|area| {
            let (min, max) = (point(area.min_column()), point(area.max_column()));
            format!("{{\"min\":{min},\"max\":{max}}}")
        })
        .collect();
    boxes.join(",")
}

/// A playbook that visits each beacon named in turn, writes it the `avoid_areas`
/// and the `retreat_hp_pct` given, and then stands.
fn visits(steps: &[(&str, String, Option<u8>)]) -> Plan {
    let steps: Vec<String> = steps
        .iter()
        .map(|(beacon, areas, pct)| {
            let pct = pct.map_or(String::new(), |pct| format!("\"retreat_hp_pct\":{pct},"));
            format!(
                concat!(
                    "{{\"label\":\"write_{beacon}\",",
                    "\"interface\":{{\"beacon\":{{\"beacon_id\":\"{beacon}\"}},",
                    "\"rows\":[{{\"set_mandate_settings\":{{{pct}",
                    "\"attack\":{{\"avoid_areas\":[{areas}]}}}}}}]}},",
                    "\"timeout_ms\":500000,\"on_fail\":{{\"action\":\"SKIP\"}}}}"
                ),
                beacon = beacon,
                pct = pct,
                areas = areas,
            )
        })
        .collect();
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"orders\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{steps},",
            "{{\"label\":\"stand\",\"hold\":{{\"ms\":60000}}}}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        steps = steps.join(","),
    );
    let playbook: gp::v1::Playbook = pharmakos_proto::json::decode(&text).expect("a playbook");
    Plan::compile(&playbook, &rules()).expect("it compiles")
}

/// Let the raider go from where it is held and watch it to its target: whether it
/// crossed the area it left with.
fn crosses(raid: &mut Raid) -> bool {
    let ([lx, ly], [hx, hy]) = (raid.across.min_column(), raid.across.max_column());
    let inside = |[x, y]: [i32; 2]| {
        (i32::from(lx)..=i32::from(hx)).contains(&x) && (i32::from(ly)..=i32::from(hy)).contains(&y)
    };
    let to = pharmakos_sim::targeting::column_of(raid.aim);
    let mut crossed = false;
    assert!(
        raid.runner
            .world_mut()
            .place_unit_directly(raid.raider, raid.out)
    );
    for _ in 0..3_000 {
        play(&mut raid.runner, 1, &mut Vec::new());
        let units = raid.runner.world().units();
        let at = units.positions()[units.row_of(raid.raider).expect("alive").index()];
        let at = pharmakos_sim::targeting::column_of(at);
        crossed |= inside(at);
        if (at[0] - to[0]).abs() <= 3 && (at[1] - to[1]).abs() <= 3 {
            return crossed;
        }
    }
    panic!("the raider comes to its target");
}

/// Decided (item 386, `m8-plan.md` section 2): a raider in the field routes round
/// the areas it left with, whatever its Stake is told since.
#[test]
fn a_raid_out_of_touch_keeps_the_avoid_areas_it_left_with() {
    let mut raid = a_raid_told_nothing();
    assert_eq!(kept(&raid.runner, raid.post), [raid.across]);
    assert!(!crosses(&mut raid), "round the area it left with");
}

/// Decided (item 386): a raider in the field retreats at the threshold it left
/// with. Its Stake, told to call back any raider that is hurt, does not reach it.
#[test]
fn a_raid_out_of_touch_keeps_its_retreat_threshold() {
    let mut raid = a_raid_told_nothing();
    let orders = row(&raid.runner, raid.post).orders.expect("its own orders");
    assert_eq!(orders.retreat_hp_pct, 0, "the one it left with");
    let mut feed = Vec::new();
    hurt(&mut raid.runner, raid.raider, 5);
    held(&mut raid.runner, (raid.raider, raid.out), 5, &mut feed);
    assert_eq!(count(&feed, EventKind::RetreatAnnounced), 0, "it fights on");
}

/// Decided (section 4.1): once none of the force is out of touch it goes by what
/// its Stake holds, the areas and the threshold with the rest.
#[test]
fn a_raid_that_hears_takes_up_both() {
    let mut raid = a_raid_told_nothing();
    let world = raid.runner.world();
    let home = on(world, column(world, raid.post));
    let mut feed = Vec::new();
    held(&mut raid.runner, (raid.raider, home), 2, &mut feed);
    let heard = row(&raid.runner, raid.post);
    assert_eq!((heard.phase, heard.orders), (Phase::Launched, None));
    assert!(kept(&raid.runner, raid.post).is_empty());

    let save = raid.runner.capture().expect("between ticks");
    let mut again = Raid {
        runner: resumed(&save, None).unwrap_or_else(|error| panic!("{error}")),
        ..raid
    };
    assert!(crosses(&mut again), "straight across what it left with");

    hurt(&mut raid.runner, raid.raider, 5);
    held(&mut raid.runner, (raid.raider, raid.out), 5, &mut feed);
    assert_eq!(count(&feed, EventKind::RetreatAnnounced), 1, "it goes home");
}

/// The raid's end, in the field: the raider held where it was sent, still out of
/// touch.
fn end_in_the_field(raid: &mut Raid, feed: &mut Vec<Event>) {
    held(&mut raid.runner, (raid.raider, raid.aim), 3, feed);
    assert_eq!(count(feed, EventKind::AttackEnded), 1, "it arrives");
    assert_eq!(row(&raid.runner, raid.post).phase, Phase::Gathering);
}

/// Decided (section 4.1): a raid that is over and out of touch still has nobody to
/// tell it anything. It walks home round the areas it left with and by the
/// threshold it left with, and takes up its Stake's once it is there.
#[test]
fn a_raid_over_in_the_field_goes_home_by_what_it_left_with() {
    let mut raid = a_raid_told_nothing();
    let mut feed = Vec::new();
    end_in_the_field(&mut raid, &mut feed);
    assert_eq!(kept(&raid.runner, raid.post), [raid.across]);
    hurt(&mut raid.runner, raid.raider, 5);
    held(&mut raid.runner, (raid.raider, raid.aim), 5, &mut feed);
    assert_eq!(count(&feed, EventKind::RetreatAnnounced), 0, "no wire");

    // Home is past the area from here. A save of it plays on alike.
    let (raider, out) = (raid.raider, raid.out);
    assert!(raid.runner.world_mut().place_unit_directly(raider, out));
    let save = raid.runner.capture().expect("between ticks");
    let mut copy = resumed(&save, Some(&raid.plan)).unwrap_or_else(|error| panic!("{error}"));
    let ([lx, ly], [hx, hy]) = (raid.across.min_column(), raid.across.max_column());
    let mut past = false;
    for tick in 0..3_000 {
        if past {
            break;
        }
        play(&mut raid.runner, 1, &mut feed);
        copy.step().expect("the tick runs").expect("in the Push");
        let hashes = [&raid.runner, &copy].map(|runner| runner.world().state_hash());
        assert_eq!(hashes[0], hashes[1], "tick {tick}");
        let units = raid.runner.world().units();
        let at = units.positions()[units.row_of(raider).expect("alive").index()];
        let [x, y] = pharmakos_sim::targeting::column_of(at);
        let inside = (i32::from(lx)..=i32::from(hx)).contains(&x)
            && (i32::from(ly)..=i32::from(hy)).contains(&y);
        assert!(!inside, "round the area it left with");
        past = x > i32::from(hx);
    }
    assert!(past, "it walks home");
    assert!(row(&raid.runner, raid.post).orders.is_some(), "still out");

    let there = on(raid.runner.world(), column(raid.runner.world(), raid.post));
    held(&mut raid.runner, (raid.raider, there), 2, &mut feed);
    assert_eq!(row(&raid.runner, raid.post).orders, None, "it is told");
    assert!(kept(&raid.runner, raid.post).is_empty());
}

/// An Attack Stake near the core whose one raider was sent out and is held in the
/// field, in a match of Pushes `segment_ms` long.
fn a_raid_out(segment_ms: i32) -> (Runner, BeaconId, UnitId, [Fx; 3]) {
    let mut fixture = world(segment_ms);
    let [x, y] = field(&fixture);
    let (out, aim) = (on(&fixture, [x, y]), on(&fixture, [x - 30, y]));
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    let post = attack_stake(&mut fixture, [cx + 6, cy + 6], aim, &[]);
    let there = on(&fixture, [cx + 6, cy + 6]);
    let raider = fixture
        .field_unit(OURS, post, UnitKind::Raider, there)
        .expect("a raider");
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    runner.clear_events();
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert_eq!(count(&feed, EventKind::AttackLaunched), 1, "it launches");
    held(&mut runner, (raider, out), A_DECISION, &mut feed);
    assert_eq!(raiders_made(&feed), 0, "it is out");
    (runner, post, raider, out)
}

/// The raider of [`a_raid_out`] struck down where it is held, and the tick after.
fn a_raid_lost(segment_ms: i32) -> (Runner, BeaconId, UnitId, [Fx; 3]) {
    let (mut runner, post, raider, out) = a_raid_out(segment_ms);
    hurt(&mut runner, raider, 1_000_000);
    play(&mut runner, 2, &mut Vec::new());
    assert!(runner.world().units().row_of(raider).is_err(), "it fell");
    (runner, post, raider, out)
}

fn asset(unit: UnitId) -> u32 {
    AssetId::of_unit(unit).expect("an id").raw()
}

/// Decided (item 386 (7), `m8-plan.md` section 2): the force is over, and its Stake, which nobody has told,
/// takes it for launched and makes nobody in its place. One whose raider fell in
/// its sight makes the next at once.
#[test]
fn a_stake_fields_nobody_for_a_force_it_has_not_heard_is_lost() {
    let (mut runner, post, raider, _) = a_raid_lost(LONG);
    let mut feed = Vec::new();
    play(&mut runner, A_WHILE, &mut feed);
    let lost = row(&runner, post);
    assert_eq!(lost.phase, Phase::Gathering, "the force is over");
    assert_eq!(
        (lost.believed, unheard(&runner, post)),
        (Phase::Launched, vec![asset(raider)]),
        "and its Stake has not heard"
    );
    assert_eq!(raiders_made(&feed), 0);

    let (mut runner, post, raider, _) = a_raid_out(LONG);
    let home = on(runner.world(), column(runner.world(), post));
    held(&mut runner, (raider, home), 1, &mut feed);
    hurt(&mut runner, raider, 1_000_000);
    feed.clear();
    play(&mut runner, A_WHILE, &mut feed);
    assert_eq!(raiders_made(&feed), 1, "it saw it fall");
}

/// Decided (the same rule): a Stake that has heard its raid is over takes itself to
/// have the raider still out, whoever told it, and fields nobody for it when it
/// falls unseen. So it does for one that falls on its way to a staging point.
#[test]
fn a_straggler_lost_unseen_is_not_replaced() {
    let mut fixture = world(LONG);
    let [x, y] = field(&fixture);
    let (out, aim) = (on(&fixture, [x, y]), on(&fixture, [x - 30, y]));
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    let near = [cx + 6, cy + 6];
    let post = attack_stake(&mut fixture, near, aim, &[]);
    let pair = AttackSettings {
        force_size: Some(2),
        ..fixture.attack().row_of(post).expect("a row").settings
    };
    assert!(fixture.set_attack(post, pair, &[]));
    let home = on(&fixture, near);
    let [first, straggler] = [(); 2].map(|()| {
        fixture
            .field_unit(OURS, post, UnitKind::Raider, home)
            .expect("a raider")
    });
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    runner.clear_events();
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert_eq!(count(&feed, EventKind::AttackLaunched), 1, "it launches");
    let both = |runner: &mut Runner, places: [[Fx; 3]; 2], feed: &mut Vec<Event>| {
        for _ in 0..A_DECISION {
            for (unit, at) in [first, straggler].into_iter().zip(places) {
                assert!(runner.world_mut().place_unit_directly(unit, at));
            }
            play(runner, 1, feed);
        }
    };
    both(&mut runner, [out, out], &mut feed);
    both(&mut runner, [aim, aim], &mut feed);
    assert_eq!(count(&feed, EventKind::AttackEnded), 1, "it arrives");
    both(&mut runner, [home, out], &mut feed);
    let told = row(&runner, post);
    assert_eq!(
        (told.phase, told.believed),
        (Phase::Gathering, Phase::Gathering)
    );
    hurt(&mut runner, straggler, 1_000_000);
    play(&mut runner, A_WHILE, &mut feed);
    assert_eq!(unheard(&runner, post), [asset(straggler)]);
    assert_eq!(raiders_made(&feed), 0, "nobody told it");

    // The one at home falls in its sight, and is replaced alone.
    hurt(&mut runner, first, 1_000_000);
    play(&mut runner, A_WHILE, &mut feed);
    assert_eq!(unheard(&runner, post), [asset(straggler)]);
    assert_eq!(raiders_made(&feed), 1, "the one it saw fall");
}

/// Decided (the same rule): so it does for a raider that never left on a raid, and
/// falls unseen on its way to a staging point in the field.
#[test]
fn a_raider_lost_unseen_while_it_gathers_is_not_replaced() {
    let mut fixture = world(LONG);
    let [x, y] = field(&fixture);
    let (out, aim) = (on(&fixture, [x, y]), on(&fixture, [x - 30, y]));
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    let post = attack_stake(&mut fixture, [cx + 6, cy + 6], aim, &[]);
    let staged = AttackSettings {
        staging: Some(voxel(on(&fixture, [x + 4, y + 10]))),
        ..fixture.attack().row_of(post).expect("a row").settings
    };
    assert!(fixture.set_attack(post, staged, &[]));
    let raider = fixture
        .field_unit(OURS, post, UnitKind::Raider, out)
        .expect("a raider");
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    runner.clear_events();
    let mut feed = Vec::new();
    held(&mut runner, (raider, out), A_DECISION, &mut feed);
    assert_eq!(row(&runner, post).phase, Phase::Gathering);
    hurt(&mut runner, raider, 1_000_000);
    play(&mut runner, A_WHILE, &mut feed);
    assert_eq!(unheard(&runner, post), [asset(raider)]);
    assert_eq!(raiders_made(&feed), 0);
}

/// Decided (item 386 (7), `m8-plan.md` section 2): the fabricator is freed when a raider of the force is
/// back in touch, when news of its loss reaches the Stake's group, and as the
/// Push closes.
#[test]
fn news_of_the_loss_frees_the_fabricator() {
    // A scout that saw it fall brings the news home.
    let (mut runner, post, raider, out) = a_raid_out(LONG);
    let home = core(runner.world(), OURS);
    let scout = runner
        .world_mut()
        .field_unit(OURS, home, UnitKind::Scout, out)
        .expect("a scout");
    let mut feed = Vec::new();
    held(&mut runner, (scout, out), 1, &mut feed);
    hurt(&mut runner, raider, 1_000_000);
    held(&mut runner, (scout, out), A_WHILE, &mut feed);
    assert_eq!(raiders_made(&feed), 0, "it is out too");
    assert_eq!(unheard(&runner, post), [asset(raider)]);
    let there = on(runner.world(), column(runner.world(), home));
    held(&mut runner, (scout, there), A_DECISION, &mut feed);
    assert_eq!(count(&feed, EventKind::LossReported), 1, "the seat is told");
    let heard = row(&runner, post);
    assert_eq!(heard.believed, heard.phase);
    assert!(unheard(&runner, post).is_empty());
    play(&mut runner, A_WHILE, &mut feed);
    assert_eq!(raiders_made(&feed), 1, "news of it");

    // The Push closes, and a seat knows its own in the Lull.
    let (mut runner, post, _, _) = a_raid_lost(60_000);
    let mut feed = Vec::new();
    while runner.step().expect("the tick runs").is_some() {
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
    runner.clear_events();
    assert_eq!(raiders_made(&feed), 0);
    let known = row(&runner, post);
    assert_eq!(known.believed, known.phase);
    assert!(unheard(&runner, post).is_empty());
    assert!(runner.end_recap().unwrap(), "the recap closes");
    assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
    let mut feed = Vec::new();
    play(&mut runner, A_WHILE, &mut feed);
    assert!(raiders_made(&feed) >= 1, "it knows");
}

/// A force that comes home from a raid that is over tells its Stake so by being
/// there; one that gathers again in the field has told nobody.
#[test]
fn a_raider_home_tells_its_stake_the_raid_is_over() {
    let (mut runner, post, raider, _) = a_raid_out(LONG);
    let [x, y] = field(runner.world());
    let aim = on(runner.world(), [x - 30, y]);
    let mut feed = Vec::new();
    held(&mut runner, (raider, aim), 3, &mut feed);
    assert_eq!(count(&feed, EventKind::AttackEnded), 1, "it arrives");
    let over = row(&runner, post);
    assert_eq!(
        (over.phase, over.believed),
        (Phase::Gathering, Phase::Launched)
    );
    let home = on(runner.world(), column(runner.world(), post));
    held(&mut runner, (raider, home), 2, &mut feed);
    assert_eq!(row(&runner, post).believed, Phase::Gathering, "it is told");
}

/// A Stake that no cable joins to its seat hears of a loss its seat knows of once
/// one does, or once a unit walks to it from the seat's Stakes with the news.
#[test]
fn a_stake_set_apart_hears_of_the_loss_once_it_is_told() {
    for walks in [false, true] {
        a_stake_set_apart_is_told(walks);
    }
}

/// One case of it: by a scout that `walks` there, or by a cable.
fn a_stake_set_apart_is_told(walks: bool) {
    let mut fixture = world(LONG);
    let [x, y] = field(&fixture);
    let (at, aim) = (on(&fixture, [x, y]), on(&fixture, [x - 30, y]));
    let post = fixture
        .place_beacon_directly(OURS, at, MandateKind::Attack, PRIORITY_NORMAL)
        .expect("a Stake");
    let settings = AttackSettings {
        aim: Aim::Voxel(voxel(aim)),
        force_size: Some(1),
        waves: 1,
        ..AttackSettings::default()
    };
    assert!(fixture.set_attack(post, settings, &[]));
    let raider = fixture
        .field_unit(OURS, post, UnitKind::Raider, at)
        .expect("a raider");
    let home = core(&fixture, OURS);
    let there = on(&fixture, column(&fixture, home));
    let scout = fixture
        .field_unit(OURS, home, UnitKind::Scout, there)
        .expect("a scout");
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    assert_eq!(row(&runner, post).phase, Phase::Launched);
    held(&mut runner, (raider, there), A_DECISION, &mut feed);
    hurt(&mut runner, raider, 1_000_000);
    held(&mut runner, (scout, there), A_DECISION, &mut feed);
    assert_eq!(
        (row(&runner, post).believed, unheard(&runner, post)),
        (Phase::Launched, vec![asset(raider)]),
        "its seat saw it fall, and no cable tells the Stake"
    );
    if walks {
        let away = on(runner.world(), [x + 70, y]);
        held(&mut runner, (scout, away), A_DECISION, &mut feed);
        assert_eq!(unheard(&runner, post), [asset(raider)], "on its way");
        held(&mut runner, (scout, at), A_DECISION, &mut feed);
    } else {
        assert!(runner.world_mut().lay_cable_directly(OURS, home, post));
        play(&mut runner, A_DECISION, &mut feed);
    }
    let told = row(&runner, post);
    assert_eq!(told.believed, told.phase);
    assert!(unheard(&runner, post).is_empty());
    assert_eq!(
        count(&feed, EventKind::LossReported),
        0,
        "the seat saw it fall, and is told nothing it knows"
    );
}

/// `save` through its bytes, restored into a fresh runner whose seat 0 was sealed
/// with `plan`, which no save holds.
fn resumed(save: &Snapshot, plan: Option<&Plan>) -> Result<Runner, SnapshotError> {
    let bytes = save.to_bytes().expect("the save encodes");
    let save = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut runner = Runner::new(world(LONG)).unwrap_or_else(|error| panic!("{error}"));
    if let Some(plan) = plan {
        runner
            .seal_playbook(OURS, plan.clone())
            .expect("a Lull takes a seal");
    }
    runner.restore(&save)?;
    Ok(runner)
}

/// A match saved while a raid is out by its own orders, and one saved while a
/// Stake waits for a force that is lost, play on from the save as they did
/// without it.
#[test]
fn a_save_in_mid_raid_restores_the_same() {
    let raid = a_raid_told_nothing();
    let (lost, post, _, _) = a_raid_lost(LONG);
    let ours = vec![
        (raid.runner, raid.post, Some(raid.plan)),
        (lost, post, None),
    ];
    for (at, (mut runner, post, plan)) in ours.into_iter().enumerate() {
        let before = row(&runner, post);
        assert_eq!(before.orders.is_some(), at == 0);
        assert_eq!(unheard(&runner, post).is_empty(), at == 0);
        let save = runner.capture().expect("between ticks");
        let mut copy = resumed(&save, plan.as_ref()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(copy.world().attack(), runner.world().attack());
        for tick in 0..300 {
            let one = runner.step().expect("the tick runs").expect("in the Push");
            let other = copy.step().expect("the tick runs").expect("in the Push");
            assert_eq!(one, other, "{at}: tick {tick}");
        }
    }
}

/// A list that says these at once, in a murmur, in this order.
fn says(kinds: &[What]) -> SayList {
    let mut list = SayList::SILENT;
    for what in kinds {
        let entry = SayEntry {
            what: *what,
            for_whom: ForWhom::Murmur,
            when: When::AtOnce,
        };
        assert_eq!(list.add(entry), Ok(()));
    }
    list
}

/// M8's `voice2a`: a raid says by radio what it left to say, and so does a force whose
/// Stake has other work by now; a save keeps both, and refuses what no run writes.
#[test]
fn a_raid_out_of_touch_says_by_the_list_it_left_with() {
    let (left, now) = (says(&[What::TargetGone, What::EnemyNear]), says(&[]));
    let (mut runner, post, raider, out) = a_raid_out(LONG);
    let home = on(runner.world(), column(runner.world(), post));
    let tell = |runner: &mut Runner, units| {
        let lists = Says {
            stake: SayList::SILENT,
            units,
        };
        assert_eq!(runner.world_mut().set_say_directly(post, lists), Ok(()));
    };
    let list = |runner: &Runner| {
        let world = runner.world();
        let row = world.units().row_of(raider).expect("alive").index();
        world.say_of_unit(row)
    };
    held(&mut runner, (raider, home), A_DECISION, &mut Vec::new());
    tell(&mut runner, left);
    held(&mut runner, (raider, out), A_DECISION, &mut Vec::new());
    assert_eq!(row(&runner, post).orders, None, "nothing to keep yet");
    assert_eq!(list(&runner), Some(left), "its Stake's");
    tell(&mut runner, now);
    assert_eq!(
        row(&runner, post).orders.map(|orders| orders.say),
        Some(left)
    );
    assert_eq!(list(&runner), Some(left), "what it left with");

    let rows: Vec<EntryRow> = vec![(4, 1, 1), (1, 1, 1)];
    let holds = |runner: &Runner, column: &'static str, of: fn(&mut SayColumns) -> &mut Lists| {
        let mut save = runner.capture().expect("between ticks");
        let copy = resumed(&save, None).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(copy.world().attack(), runner.world().attack());
        assert_eq!(copy.world().state_hash(), runner.world().state_hash());
        let lists = of(&mut save.say).clone();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].1, rows);
        let spoils: [fn(&mut Lists); 4] = [
            |lists| lists[0].0 += 40,
            |lists| lists[0].1.clear(),
            |lists| lists[0].1[1] = lists[0].1[0],
            |lists| lists.push(lists[0].clone()),
        ];
        for (at, spoil) in spoils.into_iter().enumerate() {
            let mut save = save.clone();
            spoil(of(&mut save.say));
            let refused = resumed(&save, None).err();
            assert_eq!(refused, Some(SnapshotError::OutOfRange(column)), "{at}");
        }
        of(&mut save.say)[0].1.pop();
        let other = resumed(&save, None).unwrap_or_else(|error| panic!("{error}"));
        assert_ne!(other.world().state_hash(), copy.world().state_hash());
    };
    holds(&runner, "say_raid", |say| &mut say.raids);
    switch(&mut runner, post, MandateKind::Build);
    assert_eq!(list(&runner), Some(left), "a force of its own");
    holds(&runner, "say_force", |say| &mut say.forces);
}

/// The lists of a [`SayColumns`] that goes by a key.
type Lists = Vec<(u32, Vec<EntryRow>)>;

/// A save has a Stake wait only for word of raiders the match made that have
/// fallen, each once and in order, and of no more than its seat's room.
#[test]
fn a_save_of_losses_no_run_writes_is_refused() {
    let (runner, post, raider, _) = a_raid_lost(LONG);
    let save = runner.capture().expect("between ticks");
    let refused = |losses: Vec<u32>| {
        let mut save = save.clone();
        save.raid.unheard_by = vec![post.raw(); losses.len()];
        save.raid.unheard = losses;
        resumed(&save, None).err()
    };
    let out_of_range = Some(SnapshotError::OutOfRange("raid_unheard"));
    let fallen = asset(raider);
    assert_eq!(refused(vec![fallen]), None);
    assert_eq!(refused(vec![fallen, fallen]), out_of_range);
    let units = runner.world().units();
    let lives = asset(UnitId::new(units.ids()[0]));
    assert!(units.hit_points()[0].is_alive());
    assert_eq!(refused(vec![lives]), out_of_range, "it lives");
    assert_eq!(refused(vec![fallen + 1]), out_of_range, "never made");
    let room = seat_loss_room_of(2);
    assert_eq!(
        refused((0..=room).collect()),
        Some(SnapshotError::OverLossRoom {
            seat: 0,
            rows: room + 1,
            room
        })
    );
}

/// The areas a force left with are held to its seat's room as the ones its Stakes
/// hold are, each Stake counted for the longer of its two lists: a save at the room
/// loads and one past it is refused.
#[test]
fn a_save_over_the_room_is_refused() {
    let raid = a_raid_told_nothing();
    let save = raid.runner.capture().expect("between ticks");
    let room = seat_avoid_room_of(2);
    for (areas, over) in [(room, false), (room + 1, true)] {
        let mut save = save.clone();
        save.raid.orders.avoid_by = vec![raid.post.raw(); usize::try_from(areas).unwrap()];
        save.raid.orders.avoid_box = (0..areas).flat_map(|_| [1, 1, 2, 2]).collect();
        match (resumed(&save, None), over) {
            (Ok(runner), false) => {
                assert_eq!(
                    kept(&runner, raid.post).len(),
                    usize::try_from(areas).unwrap()
                );
            }
            (Err(error), true) => assert_eq!(
                error,
                SnapshotError::OverAvoidRoom {
                    seat: 0,
                    areas,
                    room
                }
            ),
            (Ok(_), true) => panic!("{areas} areas in a room of {room} load"),
            (Err(error), false) => panic!("{areas} areas in a room of {room}: {error}"),
        }
    }
}

/// A list a force left with takes its room until the force hears: a visit that
/// would pass the seat's room with it writes nothing and fails its step, and one
/// that fills the room commits.
#[test]
fn a_commit_past_the_room_a_force_left_with_holds_is_refused() {
    for (written, fits) in [(2, true), (3, false)] {
        let mut fixture = world(LONG);
        let [x, y] = field(&fixture);
        let (out, aim) = (on(&fixture, [x, y]), on(&fixture, [x - 30, y]));
        let [cx, cy] = column(&fixture, core(&fixture, OURS));
        let corner = area([1, 1], [2, 2]);
        // `b_01`'s raid leaves with a list that fills the room but for two areas,
        // and its Stake is told of one; then `b_02` is told of more.
        let long = usize::try_from(seat_avoid_room_of(2)).unwrap() - 2;
        let near = [cx + 6, cy + 6];
        let post = attack_stake(&mut fixture, near, aim, &vec![corner; long]);
        let other = attack_stake(&mut fixture, [cx - 6, cy + 6], aim, &[]);
        let home = on(&fixture, near);
        let raider = fixture
            .field_unit(OURS, post, UnitKind::Raider, home)
            .expect("a raider");
        let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
        let steps = [
            ("b_01", areas(&[corner]), None),
            ("b_02", areas(&vec![corner; written]), None),
        ];
        runner
            .seal_playbook(OURS, visits(&steps))
            .expect("a Lull takes a seal");
        assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
        let mut feed = Vec::new();
        play(&mut runner, 2, &mut feed);
        let done = |feed: &[Event]| {
            count(feed, EventKind::RowCommitted) + count(feed, EventKind::StepFailed)
        };
        while done(&feed) < 2 {
            assert!(feed.len() < 10_000, "each visit is decided");
            held(&mut runner, (raider, out), 1, &mut feed);
        }
        assert_eq!(kept(&runner, post).len(), long, "kept whole");
        assert_eq!(runner.world().attack().avoid_of(post).count(), 1);
        let held = runner.world().attack().avoid_of(other).count();
        let failed: Vec<_> = feed
            .iter()
            .filter(|event| event.kind == EventKind::StepFailed)
            .map(|event| StepFailed::decode(event.value).expect("it decodes").reason)
            .collect();
        if fits {
            assert_eq!((held, failed), (written, vec![]));
        } else {
            assert_eq!((held, failed), (0, vec![StepFailure::TargetsUnwritten]));
        }
        let save = runner.capture().expect("between ticks");
        assert!(resumed(&save, None).is_ok(), "and the match saves");
    }
}

/// Item 351's rule (section 3.4): the areas a raid left with are its own when its
/// Stake is given other work, and it routes round them still.
#[test]
fn a_raid_that_outlives_its_writ_routes_round_the_areas_it_left_with() {
    let mut raid = a_raid_told_nothing();
    switch(&mut raid.runner, raid.post, MandateKind::Build);
    let left = raid.runner.world().attack().left().to_vec();
    assert_eq!(left, [(0, raid.across)]);
    assert!(!crosses(&mut raid), "round the area it left with");
}

fn switch(runner: &mut Runner, post: BeaconId, to: MandateKind) {
    let world = runner.world_mut();
    let row = world.beacons().row_of(post).expect("a Stake").index();
    world.switch_mandate_directly(row, to);
}

/// Section 3.4: a raider of a fallen Stake is homed to the nearest that stands, for
/// its power, and that one does not count it as its own: it makes the raider its own
/// writ asks for.
#[test]
fn a_stake_does_not_count_the_raiders_of_one_that_fell() {
    let mut fixture = world(LONG);
    let [x, y] = field(&fixture);
    let (out, aim) = (on(&fixture, [x, y]), on(&fixture, [x - 30, y]));
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    let post = attack_stake(&mut fixture, [cx + 6, cy + 6], aim, &[]);
    let there = on(&fixture, [cx + 6, cy + 6]);
    let raider = fixture
        .field_unit(OURS, post, UnitKind::Raider, there)
        .expect("a raider");
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    held(&mut runner, (raider, out), A_DECISION, &mut feed);
    // The nearest to the raider once `post` is gone.
    let near = [i32::midpoint(cx, x), i32::midpoint(cy, y)];
    let next = attack_stake(runner.world_mut(), near, aim, &[]);
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(post),
            amount: Damage::new(1_000_000).expect("a positive amount"),
            by: THEIRS,
            source: None,
        })
        .expect("the order is filed");
    feed.clear();
    held(&mut runner, (raider, out), A_WHILE, &mut feed);
    let units = runner.world().units();
    let home = units.homes()[units.row_of(raider).expect("alive").index()];
    assert_eq!(home, next, "for its power");
    assert_eq!(raiders_made(&feed), 1, "one of its own");
}

/// Section 3.4: under a new writ of guards too, a Stake takes itself to have the
/// raider it has not heard is lost, and makes nobody in its place while one threat is
/// in sight.
#[test]
fn a_stake_switched_to_defend_counts_the_raider_it_has_not_heard_is_lost() {
    let made = |heard: bool| {
        let (mut runner, post, raider, _) = if heard {
            let (mut runner, post, raider, out) = a_raid_out(LONG);
            let home = on(runner.world(), column(runner.world(), post));
            held(&mut runner, (raider, home), 1, &mut Vec::new());
            hurt(&mut runner, raider, 1_000_000);
            play(&mut runner, 2, &mut Vec::new());
            (runner, post, raider, out)
        } else {
            a_raid_lost(LONG)
        };
        assert!(runner.world().units().row_of(raider).is_err(), "it fell");
        switch(&mut runner, post, MandateKind::Defend);
        let world = runner.world_mut();
        let [x, y] = column(world, post);
        let at = on(world, [x + 4, y]);
        let theirs = core(world, THEIRS);
        let threat = world
            .field_unit(THEIRS, theirs, UnitKind::Raider, at)
            .expect("a threat");
        let mut feed = Vec::new();
        for _ in 0..A_WHILE {
            let world = runner.world_mut();
            if world.units().row_of(threat).is_err() || world.beacons().row_of(post).is_err() {
                break;
            }
            held(&mut runner, (threat, at), 1, &mut feed);
        }
        raiders_made(&feed)
    };
    assert!(made(true) > 0, "it saw it fall, and wants a guard");
    assert_eq!(made(false), 0, "nobody has told it");
}

/// A visit that gives a Stake the Attack writ anew reaches a raider at the staging
/// point with all it says: the raider goes by the new settings, not by blank ones.
#[test]
fn a_raider_at_its_staging_point_takes_up_a_new_writ_whole() {
    let mut fixture = world(LONG);
    let [x, y] = field(&fixture);
    let out = on(&fixture, [x, y]);
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    let post = attack_stake(&mut fixture, [cx + 6, cy + 6], out, &[]);
    let settings = AttackSettings {
        staging: Some(voxel(out)),
        force_size: Some(2),
        waves: 1,
        aim: Aim::Voxel(voxel(on(&fixture, [x - 30, y]))),
        ..AttackSettings::default()
    };
    assert!(fixture.set_attack(post, settings, &[]));
    let raider = fixture
        .field_unit(OURS, post, UnitKind::Raider, out)
        .expect("a raider");
    let [nx, ny, nz] = voxel(on(&fixture, [x - 10, y]));
    let point = format!("{{\"x\":{nx},\"y\":{ny},\"z\":{nz}}}");
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"anew\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{{\"label\":\"anew\",",
            "\"interface\":{{\"beacon\":{{\"beacon_id\":\"b_01\"}},",
            "\"rows\":[{{\"set_mandate\":{{\"attack\":{{",
            "\"target\":{{\"voxel\":{point}}},\"staging\":{point},",
            "\"launch\":{{\"force_size\":2}}}}}}}}]}},",
            "\"timeout_ms\":500000}}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        point = point,
    );
    let playbook: gp::v1::Playbook = pharmakos_proto::json::decode(&text).expect("a playbook");
    let plan = Plan::compile(&playbook, &rules()).expect("it compiles");
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(OURS, plan)
        .expect("a Lull takes a seal");
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    while count(&feed, EventKind::RowCommitted) == 0 {
        assert_eq!(count(&feed, EventKind::StepFailed), 0);
        assert!(feed.len() < 10_000, "the visit commits");
        held(&mut runner, (raider, out), 1, &mut feed);
    }
    let told = row(&runner, post);
    assert_eq!(told.settings.staging, Some([nx, ny, nz]));
    assert_eq!(told.orders, None, "it goes by all of the new writ");
    assert!(runner.world().attack().forces().is_empty());
}

/// So does one that gives the Stake another writ: the raider is on no record of the
/// orders it had, or of blank ones (M8's `orders3`).
#[test]
fn a_raider_at_its_staging_point_takes_up_another_writ_whole() {
    let mut fixture = world(LONG);
    let [x, y] = field(&fixture);
    let out = on(&fixture, [x, y]);
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    let post = attack_stake(&mut fixture, [cx + 6, cy + 6], out, &[]);
    let settings = AttackSettings {
        staging: Some(voxel(out)),
        force_size: Some(2),
        waves: 1,
        aim: Aim::Voxel(voxel(on(&fixture, [x - 30, y]))),
        ..AttackSettings::default()
    };
    assert!(fixture.set_attack(post, settings, &[]));
    let raider = fixture
        .field_unit(OURS, post, UnitKind::Raider, out)
        .expect("a raider");
    let text = concat!(
        "{\"schema_version\":{\"major\":1},",
        "\"meta\":{\"title\":\"anew\",\"author_kind\":\"HUMAN\"},",
        "\"declarative\":{\"route\":[{\"label\":\"anew\",",
        "\"interface\":{\"beacon\":{\"beacon_id\":\"b_01\"},",
        "\"rows\":[{\"set_mandate\":{\"roe\":\"HOLD_FIRE\",\"defend\":{}}}]},",
        "\"timeout_ms\":500000}]},",
        "\"fallback\":{\"hold\":{\"at\":{\"safest\":{}}}},",
        "\"kind\":\"PLAYBOOK\"}"
    );
    let playbook: gp::v1::Playbook = pharmakos_proto::json::decode(text).expect("a playbook");
    let plan = Plan::compile(&playbook, &rules()).expect("it compiles");
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(OURS, plan)
        .expect("a Lull takes a seal");
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    while count(&feed, EventKind::RowCommitted) == 0 {
        assert_eq!(count(&feed, EventKind::StepFailed), 0);
        assert!(feed.len() < 10_000, "the visit commits");
        held(&mut runner, (raider, out), 1, &mut feed);
    }
    assert!(runner.world().attack().forces().is_empty());
    assert_eq!(runner.world().kept().records(), []);
}
