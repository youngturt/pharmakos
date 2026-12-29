// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Recycling a structure on site, and a recycled beacon's structures
//! (decisions-log item 249, the owner's answers of 2026-11-29): a
//! `recycle_structure` row recycles a live structure of the visited beacon's
//! by its column, refunds its remaining value's recycle percent, and takes
//! its Build target, the one that raised it or the point target waiting on
//! its column, so nothing buys it again; a structure no target holds (a
//! mandate switch's, a Spire's) is recycled the same way, and one still
//! going up for what its hit points say; a row whose column holds none fails
//! `no_structure_there`; and a recycled beacon's structures are recycled with
//! it, refunded, where before they were left as ruins, so an enemy's damage
//! to them is credited as a recycled beacon's is (a destroyed beacon's are
//! still ruined: `tests/runner.rs`,
//! `a_beacon_death_ruins_the_structures_homed_to_it`).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report."
)]

use pharmakos_proto::gp;
use pharmakos_proto::json;
use pharmakos_sim::events::EventKind;
use pharmakos_sim::interpreter::{Plan, StepFailed, StepFailure};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Money};
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::site::{BuildSettings, Terraform};
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, StructureId, StructureKind};
use pharmakos_sim::{DamageOrder, DamageTarget, Event, RulesTable, World, WorldConfig};
use std::path::PathBuf;

/// The seed `tests/build_site.rs` plays on.
const SEED: u64 = 0x00A1_B2C3_D4E5_F607;

const SEAT: SeatId = SeatId::new(0);

/// Enough `$` that nothing here waits for money.
const RICH: i64 = 100_000;

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world() -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 3,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![180_000],
            round_limit: 1,
            first_round: None,
        },
    })
    .expect("the rules table describes a map")
}

fn core(world: &World) -> BeaconId {
    let row = world
        .beacons()
        .row_of_ordinal(SEAT, 0)
        .expect("the seat has a core");
    BeaconId::new(u32::try_from(row).expect("a beacon row"))
}

fn column_of_beacon(world: &World, beacon: BeaconId) -> [i32; 2] {
    let row = world
        .beacons()
        .row_of(beacon)
        .expect("a live beacon")
        .index();
    let [x, y, _] = world
        .beacons()
        .positions()
        .get(row)
        .copied()
        .expect("a position");
    [x.floor_voxels(), y.floor_voxels()]
}

fn point(at: [i32; 3]) -> [Fx; 3] {
    at.map(|axis| Fx::from_voxels(i16::try_from(axis).expect("a coordinate")))
}

fn top(world: &World, [x, y]: [i32; 2]) -> i32 {
    world.voxels().top_solid_z(x, y).expect("ground")
}

/// A column `offset` from `beacon`'s holding no feature.
fn open_column(world: &World, beacon: BeaconId, [dx, dy]: [i32; 2]) -> [i32; 2] {
    let [cx, cy] = column_of_beacon(world, beacon);
    let (x, y) = (cx + dx, cy + dy);
    assert!(
        world.features().at_column(x, y).is_none(),
        "the column ({x}, {y}) holds a feature; pick another offset"
    );
    [x, y]
}

/// A rich seat 0 whose core builds under NONE and rebuilds what is
/// destroyed, so a structure the recycle left a Build target for would be
/// bought again.
fn fixture() -> World {
    let mut world = world();
    world.set_treasury(SEAT, Money::new(RICH));
    let beacon = core(&world);
    world.set_build_settings_directly(
        beacon,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: true,
            terraform: Terraform::None,
        },
    );
    world
}

fn playbook(route: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"recycle\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{route}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        route = route
    );
    json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
}

/// A visit to `b_00` writing `rows`, labelled `label`.
fn visit(label: &str, rows: &str) -> String {
    format!(
        r#"{{"label":"{label}","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":[{rows}]}},"timeout_ms":120000}}"#
    )
}

/// A hold of `ms`, so what a visit wrote is bought before the next one.
fn hold(ms: u32) -> String {
    format!(r#"{{"label":"wait","hold":{{"ms":{ms}}}}}"#)
}

fn target_row(blueprint: &str, [x, y, z]: [i32; 3]) -> String {
    format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"{blueprint}","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}}}}}}}}"#
    )
}

fn recycle_row([x, y, z]: [i32; 3]) -> String {
    format!(r#"{{"recycle_structure":{{"structure":{{"x":{x},"y":{y},"z":{z}}}}}}}"#)
}

fn push(world: World, route: &str) -> Runner {
    let plan = Plan::compile(&playbook(route), &rules()).expect("compiles");
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
    runner
}

/// Step `ticks` ticks, collecting every event of `kinds`.
fn run(runner: &mut Runner, ticks: u32, kinds: &[EventKind]) -> Vec<Event> {
    let mut seen = Vec::new();
    for _ in 0..ticks {
        if runner.step().unwrap().is_none() {
            break;
        }
        seen.extend(
            runner
                .events()
                .iter()
                .filter(|event| kinds.contains(&event.kind))
                .copied(),
        );
        runner.clear_events();
    }
    seen
}

/// Seat 0's treasury.
fn treasury(world: &World) -> i64 {
    world
        .seats()
        .treasuries()
        .first()
        .expect("seat 0 is seated")
        .raw()
}

/// The recycle refund of a structure worth `value` `$` whole: `percent` of
/// it, rounded down as the sim's `economy::percent_of` rounds.
fn refund_of(value: i64, percent: impl Into<i64>) -> i64 {
    (value * percent.into())
        .checked_div(100)
        .expect("a hundred is not zero")
}

fn of_kind(events: &[Event], kind: EventKind) -> Vec<&Event> {
    events.iter().filter(|event| event.kind == kind).collect()
}

const TOLD: [EventKind; 6] = [
    EventKind::StructureQueued,
    EventKind::StructureCompleted,
    EventKind::StructureRecycled,
    EventKind::StructureRuined,
    EventKind::StepFailed,
    EventKind::BeaconRecycled,
];

/// A bought Autocannon is recycled by its column, named at another height:
/// its refund is the recycle percent of its remaining value, its Build
/// target goes with it, and with `rebuild_destroyed` on nothing is bought
/// again.
#[test]
fn a_structure_is_recycled_on_site_by_its_column() {
    let world = fixture();
    let beacon = core(&world);
    let column = open_column(&world, beacon, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let route = [
        visit("build", &target_row("autocannon", [x, y, ground + 1])),
        hold(30_000),
        visit("recycle", &recycle_row([x, y, ground + 9])),
    ]
    .join(",");
    let mut runner = push(world, &route);
    let events = run(&mut runner, 2_400, &TOLD);
    assert_eq!(
        of_kind(&events, EventKind::StructureCompleted).len(),
        1,
        "raised whole before the recycle: {events:?}"
    );
    let recycled = of_kind(&events, EventKind::StructureRecycled);
    assert_eq!(recycled.len(), 1, "{events:?}");
    // A whole Autocannon: 60 $ at full hit points, half of it back.
    let cost = 60;
    let percent = rules().recycle_refund_percent();
    assert_eq!(
        recycled.first().map(|event| event.value),
        Some(refund_of(cost, percent)),
        "{events:?}"
    );
    assert_eq!(
        of_kind(&events, EventKind::StructureQueued).len(),
        1,
        "not bought again: {events:?}"
    );
    assert!(
        of_kind(&events, EventKind::StepFailed).is_empty(),
        "{events:?}"
    );
    assert_eq!(
        runner.world().targets().row_count(),
        0,
        "its target went with it"
    );
}

/// A recycle whose column holds no structure of the beacon's recycles
/// nothing and fails the step `no_structure_there`.
#[test]
fn a_recycle_of_an_empty_column_fails_the_step() {
    let world = fixture();
    let beacon = core(&world);
    let column = open_column(&world, beacon, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    let mut runner = push(world, &visit("recycle", &recycle_row([x, y, ground + 1])));
    let events = run(&mut runner, 600, &TOLD);
    let failures: Vec<StepFailure> = of_kind(&events, EventKind::StepFailed)
        .into_iter()
        .map(|event| StepFailed::decode(event.value).expect("decodes").reason)
        .collect();
    assert_eq!(failures, vec![StepFailure::NoStructureThere], "{events:?}");
    assert!(
        of_kind(&events, EventKind::StructureRecycled).is_empty(),
        "{events:?}"
    );
}

/// The row recycles only the visited beacon's structure: one homed to
/// another of the seat's beacons on the column is left standing, and the
/// step fails `no_structure_there`.
#[test]
fn a_recycle_takes_only_the_visited_beacons_structure() {
    let mut world = fixture();
    let core_beacon = core(&world);
    let [cx, cy] = column_of_beacon(&world, core_beacon);
    let site = [cx + 8, cy];
    let other = world
        .place_beacon_directly(
            SEAT,
            point([site[0], site[1], top(&world, site) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a beacon");
    let column = open_column(&world, other, [3, 2]);
    let ground = top(&world, column);
    world
        .raise_structure(
            SEAT,
            other,
            StructureKind::Autocannon,
            point([column[0], column[1], ground + 1]),
        )
        .expect("room in the table");
    let mut runner = push(
        world,
        &visit("recycle", &recycle_row([column[0], column[1], ground + 1])),
    );
    let events = run(&mut runner, 600, &TOLD);
    let failures: Vec<StepFailure> = of_kind(&events, EventKind::StepFailed)
        .into_iter()
        .map(|event| StepFailed::decode(event.value).expect("decodes").reason)
        .collect();
    assert_eq!(failures, vec![StepFailure::NoStructureThere], "{events:?}");
    assert!(
        of_kind(&events, EventKind::StructureRecycled).is_empty(),
        "{events:?}"
    );
}

/// A recycled beacon's structures are recycled with it, each refunded, and
/// none is left as a ruin: the treasury takes the beacon's refund and each
/// structure's, and nothing else.
#[test]
fn a_recycled_beacon_recycles_its_structures() {
    let mut world = fixture();
    let core_beacon = core(&world);
    let [cx, cy] = column_of_beacon(&world, core_beacon);
    let site = [cx + 8, cy];
    let beacon = world
        .place_beacon_directly(
            SEAT,
            point([site[0], site[1], top(&world, site) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a beacon");
    for offset in [[3, 2], [-3, 2]] {
        let column = open_column(&world, beacon, offset);
        let ground = top(&world, column);
        world
            .raise_structure(
                SEAT,
                beacon,
                StructureKind::Autocannon,
                point([column[0], column[1], ground + 1]),
            )
            .expect("room in the table");
    }
    let mut runner = push(world, &hold(60_000));
    let _ = run(&mut runner, 2, &TOLD);
    runner.clear_events();
    let before = treasury(runner.world());
    assert!(runner.world_mut().recycle_beacon(SEAT, beacon), "recycled");
    let after = treasury(runner.world());
    let told: Vec<Event> = runner
        .events()
        .iter()
        .filter(|event| TOLD.contains(&event.kind))
        .copied()
        .collect();
    runner.clear_events();
    let later = run(&mut runner, 40, &TOLD);
    let recycled = of_kind(&told, EventKind::StructureRecycled);
    assert_eq!(recycled.len(), 2, "both recycled: {told:?}");
    let whole = refund_of(60, rules().recycle_refund_percent());
    assert!(
        recycled.iter().all(|event| event.value == whole),
        "each a whole Autocannon's refund: {told:?}"
    );
    let refunds: i64 = recycled.iter().map(|event| event.value).sum();
    let beacon_refund: i64 = of_kind(&told, EventKind::BeaconRecycled)
        .iter()
        .map(|event| event.value)
        .sum();
    assert_eq!(
        after - before,
        refunds + beacon_refund,
        "the treasury takes every refund and nothing else: {told:?}"
    );
    assert!(
        of_kind(&told, EventKind::StructureRuined).is_empty()
            && of_kind(&later, EventKind::StructureRuined).is_empty(),
        "and none ruined: {told:?} {later:?}"
    );
}

/// An enemy's damage to a recycled beacon's structure is credited to it, as
/// a recycled beacon's own is (item 18; S2's decision 26), where a ruin
/// credited nobody; and the seat counts the beacon among its losses, not the
/// structure it recycled.
#[test]
fn an_enemys_damage_to_a_recycled_beacons_structure_is_credited() {
    let mut world = fixture();
    let core_beacon = core(&world);
    let [cx, cy] = column_of_beacon(&world, core_beacon);
    let site = [cx + 8, cy];
    let beacon = world
        .place_beacon_directly(
            SEAT,
            point([site[0], site[1], top(&world, site) + 1]),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("room for a beacon");
    let column = open_column(&world, beacon, [3, 2]);
    let ground = top(&world, column);
    let structure: StructureId = world
        .raise_structure(
            SEAT,
            beacon,
            StructureKind::Autocannon,
            point([column[0], column[1], ground + 1]),
        )
        .expect("room in the table");
    let enemy = SeatId::new(1);
    let mut runner = push(world, &hold(60_000));
    let _ = run(&mut runner, 2, &TOLD);
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Structure(structure),
            amount: Damage::new(10).expect("a damage"),
            by: enemy,
            source: None,
        })
        .expect("room");
    let _ = run(&mut runner, 1, &TOLD);
    let tally = |runner: &Runner, seat: SeatId| runner.world().tally(seat).expect("seated");
    let (own, theirs) = (tally(&runner, SEAT), tally(&runner, enemy));
    assert!(runner.world_mut().recycle_beacon(SEAT, beacon), "recycled");
    let events = run(
        &mut runner,
        40,
        &[EventKind::KillCredited, EventKind::StructureRuined],
    );
    assert!(
        of_kind(&events, EventKind::StructureRuined).is_empty(),
        "{events:?}"
    );
    assert_eq!(
        tally(&runner, enemy).kills,
        theirs.kills + 1,
        "the enemy's damage is credited: {events:?}"
    );
    assert!(
        tally(&runner, enemy).destroyed.raw() > theirs.destroyed.raw(),
        "with the value it destroyed: {events:?}"
    );
    assert_eq!(
        tally(&runner, SEAT).losses,
        own.losses + 1,
        "the beacon is a loss, and the structure recycled with it is not"
    );
}

/// A structure no target holds, left standing by a mandate switch, is
/// recycled by the row like any other: nothing waits to buy it again and the
/// step does not fail.
#[test]
fn a_structure_a_mandate_switch_left_is_recycled_by_the_row() {
    let mut world = fixture();
    let beacon = core(&world);
    let column = open_column(&world, beacon, [5, 3]);
    let ground = top(&world, column);
    world
        .raise_structure(
            SEAT,
            beacon,
            StructureKind::Autocannon,
            point([column[0], column[1], ground + 1]),
        )
        .expect("room in the table");
    let row = world.beacons().row_of(beacon).expect("the core").index();
    world.switch_mandate_directly(row, MandateKind::Survey);
    let mut runner = push(
        world,
        &visit("recycle", &recycle_row([column[0], column[1], ground + 1])),
    );
    let events = run(&mut runner, 600, &TOLD);
    assert_eq!(
        of_kind(&events, EventKind::StructureRecycled).len(),
        1,
        "{events:?}"
    );
    assert!(
        of_kind(&events, EventKind::StepFailed).is_empty(),
        "{events:?}"
    );
}

/// The point target waiting on the column is the structure's Build target
/// too: a target written over a standing structure it did not raise waits
/// unlinked, and the row takes it, so it does not buy the structure again at
/// full price on the next decision tick.
#[test]
fn a_recycle_takes_the_point_target_waiting_on_its_column() {
    let mut world = fixture();
    let beacon = core(&world);
    let column = open_column(&world, beacon, [5, 3]);
    let [x, y] = column;
    let ground = top(&world, column);
    world
        .raise_structure(
            SEAT,
            beacon,
            StructureKind::Autocannon,
            point([x, y, ground + 1]),
        )
        .expect("room in the table");
    let route = [
        visit("target", &target_row("autocannon", [x, y, ground + 1])),
        hold(10_000),
        visit("recycle", &recycle_row([x, y, ground + 1])),
    ]
    .join(",");
    let mut runner = push(world, &route);
    let events = run(&mut runner, 2_400, &TOLD);
    assert_eq!(
        of_kind(&events, EventKind::StructureRecycled).len(),
        1,
        "{events:?}"
    );
    assert!(
        of_kind(&events, EventKind::StructureQueued).is_empty(),
        "nothing bought again: {events:?}"
    );
    assert_eq!(
        runner.world().targets().row_count(),
        0,
        "the waiting target went with it"
    );
}

/// A Resonance Spire still going up is recycled for what its hit points say,
/// short of a whole one's refund; its frame is gone, the fabricator raises
/// nothing, and the sphere keeps its base.
#[test]
fn a_spire_going_up_is_recycled_for_its_hit_points() {
    use pharmakos_proto::gp::v1::Licence;
    let licensed = || {
        let mut world = fixture();
        world.award_licence_directly(SEAT, Licence::ResonanceSpire, 1);
        world
    };
    let queue = r#"{"label":"spire","interface":{"beacon":{"beacon_id":"b_00"},"rows":[{"queue_structure":{"blueprint_id":"resonance_spire"}}]},"timeout_ms":120000,"on_fail":{"action":"SKIP"}}"#;
    // Where the core's fabricator puts it: one run to find it.
    let mut finder = push(licensed(), queue);
    let _ = run(&mut finder, 200, &TOLD);
    let structures = finder.world().structures();
    let row = (0..structures.ids().len())
        .find(|row| structures.kinds().get(*row) == Some(&StructureKind::ResonanceSpire.id()))
        .expect("the Spire is going up");
    let at = structures.positions().get(row).copied().expect("a place");
    let spot = [
        at[0].floor_voxels(),
        at[1].floor_voxels(),
        at[2].floor_voxels(),
    ];
    let route = [
        queue.to_owned(),
        hold(5_000),
        visit("recycle", &recycle_row(spot)),
    ]
    .join(",");
    let world = licensed();
    let beacon = core(&world);
    let base = Fx::from_voxels(rules().sphere_radius_voxels());
    let cost = world.structure_cost(StructureKind::ResonanceSpire).raw();
    let mut runner = push(world, &route);
    let events = run(&mut runner, 2_400, &TOLD);
    let recycled = of_kind(&events, EventKind::StructureRecycled);
    assert_eq!(recycled.len(), 1, "{events:?}");
    let refund = recycled.first().map_or(0, |event| event.value);
    let whole = refund_of(cost, rules().recycle_refund_percent());
    assert!(
        refund < whole,
        "a frame's refund, {refund} $, is short of a whole Spire's {whole} $"
    );
    assert!(
        of_kind(&events, EventKind::StructureCompleted).is_empty(),
        "never finished: {events:?}"
    );
    assert!(
        of_kind(&events, EventKind::StepFailed).is_empty(),
        "{events:?}"
    );
    let world = runner.world();
    assert!(!world.spire_on(beacon), "no Spire stands");
    assert_eq!(
        world.sphere_radius_of(beacon),
        base,
        "the sphere kept its base"
    );
    let structures = world.structures();
    assert!(
        (0..structures.ids().len()).all(|row| {
            structures.kinds().get(row) != Some(&StructureKind::ResonanceSpire.id())
                || structures
                    .hit_points()
                    .get(row)
                    .is_some_and(|hp| !hp.is_alive())
        }),
        "the frame is gone and the fabricator raised no other"
    );
}

/// Either Spire and a Radio Mast, which no Build target raises, is recycled by the row like any
/// other structure of the beacon's: a queued capability structure was out of
/// reach of every row before item 249.
#[test]
fn a_licensed_building_is_recycled_by_the_row() {
    for kind in [
        StructureKind::ResonanceSpire,
        StructureKind::SensorSpire,
        StructureKind::RadioMast,
    ] {
        a_whole_one_is_recycled(kind);
    }
}

/// A finished `kind` at the core is recycled by the row for a whole one's
/// refund.
fn a_whole_one_is_recycled(kind: StructureKind) {
    let mut world = fixture();
    let beacon = core(&world);
    let column = open_column(&world, beacon, [5, 3]);
    let ground = top(&world, column);
    world
        .raise_structure(
            SEAT,
            beacon,
            kind,
            point([column[0], column[1], ground + 1]),
        )
        .expect("room in the table");
    let cost = world.structure_cost(kind).raw();
    let mut runner = push(
        world,
        &visit("recycle", &recycle_row([column[0], column[1], ground + 1])),
    );
    let events = run(&mut runner, 600, &TOLD);
    let recycled = of_kind(&events, EventKind::StructureRecycled);
    assert_eq!(recycled.len(), 1, "{events:?}");
    assert_eq!(
        recycled.first().map(|event| event.value),
        Some(refund_of(cost, rules().recycle_refund_percent())),
        "a whole {kind:?}'s refund: {events:?}"
    );
    assert!(
        of_kind(&events, EventKind::StepFailed).is_empty(),
        "{events:?}"
    );
}

/// A Spire recycled by the row and queued again in the same visit: the
/// licence stays, and the sim counts only a live Spire, so the queue commits
/// (decisions-log item 249). The Ledger lets the same file through
/// (`crates/verifier/tests/verifier.rs`,
/// `a_recycle_that_may_run_first_lifts_the_one_spire_refusal`).
#[test]
fn a_spire_recycled_then_queued_again_is_queued() {
    use pharmakos_proto::gp::v1::Licence;
    let mut world = fixture();
    world.award_licence_directly(SEAT, Licence::ResonanceSpire, 1);
    let beacon = core(&world);
    let column = open_column(&world, beacon, [5, 3]);
    let ground = top(&world, column);
    world
        .raise_structure(
            SEAT,
            beacon,
            StructureKind::ResonanceSpire,
            point([column[0], column[1], ground + 1]),
        )
        .expect("room in the table");
    let rows = format!(
        r#"{},{{"queue_structure":{{"blueprint_id":"resonance_spire"}}}}"#,
        recycle_row([column[0], column[1], ground + 1])
    );
    let mut runner = push(world, &visit("again", &rows));
    let events = run(&mut runner, 600, &TOLD);
    assert_eq!(
        of_kind(&events, EventKind::StructureRecycled).len(),
        1,
        "{events:?}"
    );
    assert_eq!(
        of_kind(&events, EventKind::StructureQueued).len(),
        1,
        "queued again: {events:?}"
    );
    assert!(
        of_kind(&events, EventKind::StepFailed).is_empty(),
        "{events:?}"
    );
}
