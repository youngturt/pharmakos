// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! M8's `orders3`: a guard, a scout or a drone in the field goes by the orders it
//! left with until it hears (`docs/design/sensing.md`, section 3.5).
//!
//! An order reaches a Stake as a playbook's visit writes it: the commander walks
//! to the Stake and commits the row while the unit is held in the field. The rest
//! is put in the world through fixture seams, as `tests/orders.rs` does.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::interpreter::{Plan, StepFailed, StepFailure};
use pharmakos_sim::kept::{Kept, KeptColumns, Refuge};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::say::{EntryRow, ForWhom, SayColumns, SayEntry, SayList, Says, What, When};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    AreaKind, BeaconId, ColumnBox, Common, DefendSettings, PRIORITY_NORMAL, Pursue, SeatId, UnitId,
    UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, World, WorldConfig, seat_list_room_of};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_0B0E_0001;
const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);

/// `MandateSettings.Roe`'s wire value for it.
const FREE_FIRE: u8 = 3;

/// More ticks than a decision interval, so every machine has looked and reported at
/// least once.
const A_DECISION: u32 = 12;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

/// A world whose Push no test here plays to its end.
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

fn area([lx, ly]: [i32; 2], [hx, hy]: [i32; 2]) -> ColumnBox {
    let axis = |axis: i32| i16::try_from(axis).expect("a column");
    ColumnBox::new([axis(lx), axis(ly)], [axis(hx), axis(hy)]).expect("a box")
}

/// A Stake of seat 0's on `at` with `mandate`, on free fire and joined to its core.
fn stake(world: &mut World, at: [i32; 2], mandate: MandateKind) -> BeaconId {
    let at = on(world, at);
    let post = world
        .place_beacon_directly(OURS, at, mandate, PRIORITY_NORMAL)
        .expect("a Stake");
    world.set_common(
        post,
        Common {
            roe: FREE_FIRE,
            retreat_hp_pct: 0,
        },
    );
    let home = core(world, OURS);
    assert!(world.lay_cable_directly(OURS, home, post), "laid");
    post
}

fn unit(world: &mut World, home: BeaconId, kind: UnitKind) -> UnitId {
    let at = on(world, column(world, home));
    world.field_unit(OURS, home, kind, at).expect("a unit")
}

fn position(world: &World, unit: UnitId) -> [Fx; 3] {
    world.units().positions()[world.units().row_of(unit).expect("alive").index()]
}

fn home_of(world: &World, unit: UnitId) -> BeaconId {
    world.units().homes()[world.units().row_of(unit).expect("alive").index()]
}

fn near(a: [Fx; 3], b: [Fx; 3], voxels: i16) -> bool {
    Sq::between(a, b) <= Sq::of_radius(Fx::from_voxels(voxels))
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

/// [`play`], putting each of `units` back where it is held before every tick.
fn held(runner: &mut Runner, units: &[(UnitId, [Fx; 3])], ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        for (unit, at) in units {
            assert!(runner.world_mut().place_unit_directly(*unit, *at), "put");
        }
        play(runner, 1, feed);
    }
}

fn count(feed: &[Event], kind: EventKind) -> usize {
    feed.iter()
        .filter(|event| event.kind == kind && event.seat == Some(OURS))
        .count()
}

/// Seat 1 takes `amount` hit points from `target` on the next tick.
fn hurt(runner: &mut Runner, target: DamageTarget, amount: i64) {
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target,
            amount: Damage::new(amount).expect("a positive amount"),
            by: THEIRS,
            source: None,
        })
        .expect("the order is filed");
}

/// A playbook that commits each row in turn, in a visit of its own to the Stake
/// `b_01`, and then stands.
fn visits(rows: &[String]) -> Plan {
    let mut steps: Vec<String> = (0..)
        .zip(rows)
        .map(|(at, row)| {
            format!(
                concat!(
                    "{{\"label\":\"write_{at}\",",
                    "\"interface\":{{\"beacon\":{{\"beacon_id\":\"b_01\"}},",
                    "\"rows\":[{row}]}},",
                    "\"timeout_ms\":500000,\"on_fail\":{{\"action\":\"SKIP\"}}}}"
                ),
                at = at,
                row = row,
            )
        })
        .collect();
    steps.push("{\"label\":\"stand\",\"hold\":{\"ms\":60000}}".to_owned());
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"kept\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{steps}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        steps = steps.join(","),
    );
    let playbook: gp::v1::Playbook = pharmakos_proto::json::decode(&text).expect("a playbook");
    Plan::compile(&playbook, &rules()).expect("it compiles")
}

/// A settings row that says `text`.
fn settings(text: &str) -> String {
    format!("{{\"set_mandate_settings\":{{{text}}}}}")
}

/// A settings row that gives a Survey Stake the probe areas `list`.
fn probes(list: &[ColumnBox]) -> String {
    let point = |[x, y]: [i16; 2]| format!("{{\"x\":{x},\"y\":{y},\"z\":0}}");
    let boxes: Vec<String> = list
        .iter()
        .map(|area| {
            let (min, max) = (point(area.min_column()), point(area.max_column()));
            format!("{{\"min\":{min},\"max\":{max}}}")
        })
        .collect();
    settings(&format!(
        "\"survey\":{{\"probe_areas\":[{}]}}",
        boxes.join(",")
    ))
}

/// A Push whose commander is on its way to write to `post`, with units of that Stake
/// in the field.
struct Out {
    runner: Runner,
    post: BeaconId,
    units: Vec<(UnitId, [Fx; 3])>,
    plan: Plan,
    feed: Vec<Event>,
}

impl Out {
    /// [`Out::before`], played through every visit that writes a row of `rows`.
    fn with(
        mandate: MandateKind,
        kinds: &[UnitKind],
        rows: &[String],
        dress: impl Fn(&mut World, BeaconId),
    ) -> Out {
        let mut out = Out::before(mandate, kinds, rows, dress);
        out.until_written(rows.len());
        out
    }

    /// A Stake with `mandate`, as `dress` leaves it, its units of `kinds` in the field
    /// and nothing of `rows` written yet.
    fn before(
        mandate: MandateKind,
        kinds: &[UnitKind],
        rows: &[String],
        dress: impl Fn(&mut World, BeaconId),
    ) -> Out {
        let mut fixture = world();
        let [cx, cy] = column(&fixture, core(&fixture, OURS));
        let post = stake(&mut fixture, [cx - 34, cy + 6], mandate);
        if mandate == MandateKind::Survey {
            fixture.set_scouts(post, 0);
        }
        dress(&mut fixture, post);
        let [x, y] = field(&fixture);
        let units = (0..)
            .zip(kinds)
            .map(|(at, kind)| {
                (
                    unit(&mut fixture, post, *kind),
                    on(&fixture, [x, y + 2 * at]),
                )
            })
            .collect();
        let plan = visits(rows);
        let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
        runner
            .seal_playbook(OURS, plan.clone())
            .expect("a Lull takes a seal");
        assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
        let mut out = Out {
            runner,
            post,
            units,
            plan,
            feed: Vec::new(),
        };
        play(&mut out.runner, A_DECISION, &mut out.feed);
        out
    }

    /// Hold the units out until `rows` rows are written.
    fn until_written(&mut self, rows: usize) {
        for _ in 0..10_000 {
            if count(&self.feed, EventKind::RowCommitted) >= rows {
                return;
            }
            assert_eq!(count(&self.feed, EventKind::StepFailed), 0);
            held(&mut self.runner, &self.units, 1, &mut self.feed);
        }
        panic!("the visit commits");
    }

    fn records(&self) -> &[Kept] {
        self.runner.world().kept().records()
    }

    fn key_of(&self, at: usize) -> Option<u32> {
        self.runner.world().kept().key_of(self.units[at].0.raw())
    }

    /// Put every unit at its Stake for a tick.
    fn hear(&mut self) {
        let home = on(self.runner.world(), column(self.runner.world(), self.post));
        let there: Vec<_> = self.units.iter().map(|(unit, _)| (*unit, home)).collect();
        held(&mut self.runner, &there, A_DECISION, &mut self.feed);
    }
}

/// `count` probe areas in a row, `east` columns east of the field's middle.
fn strip(world: &World, east: i32) -> ColumnBox {
    let [x, y] = field(world);
    area([x + east, y], [x + east + 20, y + 4])
}

/// A scout out while its Stake is told to look elsewhere.
fn a_scout_told_nothing() -> Out {
    let to = strip(&world(), -60);
    Out::with(
        MandateKind::Survey,
        &[UnitKind::Scout],
        &[probes(&[to])],
        |world, post| {
            let at = on(world, column(world, post));
            let from = strip(world, 10);
            world
                .add_area(post, AreaKind::Probe, at, from)
                .expect("it fits");
        },
    )
}

/// Decided (section 3.5): a scout in the field looks at the areas it left with, and
/// at its Stake's new ones once it has heard.
#[test]
fn a_scout_out_of_touch_keeps_the_areas_it_left_with() {
    let mut out = a_scout_told_nothing();
    let world = out.runner.world();
    let key = out.key_of(0).expect("on a record");
    let areas: Vec<_> = world.kept().probes_of(key).collect();
    assert_eq!(areas, [strip(world, 10)]);
    let [x, _] = field(world);

    // Let it go: it scans to the east, and never to the west.
    let mut furthest = x;
    for _ in 0..600 {
        play(&mut out.runner, 1, &mut out.feed);
        if out.key_of(0).is_none() {
            break;
        }
        let at = position(out.runner.world(), out.units[0].0);
        furthest = furthest.max(at[0].floor_voxels());
    }
    assert!(furthest > x + 4, "to the areas it left with: {furthest}");

    out.hear();
    assert_eq!(out.records(), [], "it hears");
    assert_eq!(out.runner.world().kept().probes_held(OURS), 0);
}

/// A guard out while its Stake is told `row`, as it left with a rule to fire at will
/// and to follow whoever it sees.
fn a_guard_told(row: &str) -> Out {
    Out::with(
        MandateKind::Defend,
        &[UnitKind::Raider],
        &[settings(row)],
        |world, post| {
            let settings = DefendSettings {
                engagement_pct: 100,
                pursue: Pursue::WhileInReach,
                pickets: 0,
                escort: false,
                looks: false,
            };
            let core = core(world, OURS);
            assert!(world.set_defend(post, settings, &[core]));
        },
    )
}

/// Decided (section 3.5): a guard in the field fires by the rule it left with. One
/// that has heard holds its fire.
#[test]
fn a_guard_out_of_touch_keeps_its_rules_of_engagement() {
    let mut out = a_guard_told("\"roe\":\"HOLD_FIRE\"");
    let key = out.key_of(0).expect("on a record");
    let kept = *out.runner.world().kept().record(key).expect("its record");
    assert_eq!(kept.common.roe, FREE_FIRE);
    let list: Vec<_> = out.runner.world().kept().protected_by(key).collect();
    assert_eq!(list, [core(out.runner.world(), OURS)]);

    let wounded = |out: &mut Out| {
        // The threat is inside the guard's zone, on the side away from the core and its
        // gun, and the guard is a column past where its Stake's pickets walk, out of touch.
        let world = out.runner.world();
        let [x, y] = column(world, out.post);
        let [cx, _] = column(world, core(world, OURS));
        let edge = world.sphere_radius_of(out.post).floor_voxels();
        let ring = i32::from(rules().picket_radius_voxels());
        let side = (x - cx).signum();
        let at = on(world, [x + side * (edge - 1), y]);
        let by = on(world, [x + side * (edge + ring + 1), y]);
        let theirs = core(out.runner.world(), THEIRS);
        let threat = out
            .runner
            .world_mut()
            .field_unit(THEIRS, theirs, UnitKind::Scout, at)
            .expect("a threat");
        let full = rules().unit(UnitKind::Scout).hp;
        let there = [(out.units[0].0, by), (threat, at)];
        held(&mut out.runner, &there, A_DECISION, &mut out.feed);
        // It follows whoever it is after out of the zone, and has it in range.
        let by_it = on(out.runner.world(), [x + side * (edge + ring - 1), y]);
        let there = [(out.units[0].0, by), (threat, by_it)];
        for _ in 0..60 {
            let units = out.runner.world().units();
            let Ok(row) = units.row_of(threat) else {
                return true;
            };
            if units.hit_points()[row.index()] != full {
                return true;
            }
            held(&mut out.runner, &there, 1, &mut out.feed);
        }
        false
    };
    let mut told = a_guard_told("\"roe\":\"HOLD_FIRE\"");
    told.hear();
    assert_eq!(told.records(), []);
    assert!(wounded(&mut out), "it fires as it was told to");
    assert!(!wounded(&mut told), "it has heard");
}

/// Decided (section 3.6): a guard out to look where guns were heard goes on when its
/// Stake is told to send nobody, until it hears; and one its Stake never sent does not
/// begin to.
#[test]
fn a_guard_out_keeps_the_setting_it_left_with() {
    const NOISE: u32 = 7;
    let told = |looks: bool| {
        let row = settings(&format!("\"defend\":{{\"look_at_gunfire\":{}}}", !looks));
        let mut out = Out::with(
            MandateKind::Defend,
            &[UnitKind::Raider],
            &[row],
            |world, post| {
                let settings = DefendSettings {
                    engagement_pct: 100,
                    pursue: Pursue::WhileInReach,
                    pickets: 0,
                    escort: false,
                    looks,
                };
                assert!(world.set_defend(post, settings, &[]));
            },
        );
        let key = out.key_of(0).expect("on a record");
        let kept = *out.runner.world().kept().record(key).expect("its record");
        assert_eq!(kept.guard.looks, looks, "what it left with");
        let world = out.runner.world();
        let now = world.defend().row_of(out.post).expect("a Defend Stake");
        assert_eq!(now.settings.looks, !looks, "what its Stake says now");
        // It stands past its Stake's pickets, on its way to a square it does not see yet.
        let [x, y] = column(world, out.post);
        let place = |square| {
            let (sx, sy) = world.rules().squares().middle(square);
            [sx - x, sy - y]
        };
        let square = pharmakos_sim::air::Square::all()
            .find(|square| {
                let [dx, dy] = place(*square);
                let node = world.surface().node_of(x + dx, y + dy);
                (45 * 45..47 * 47).contains(&(dx * dx + dy * dy))
                    && node.is_some_and(|node| world.surface().walkable(node))
            })
            .expect("a square that far off");
        let [dx, dy] = place(square).map(|side| (side * 32).div_euclid(46));
        let by = on(world, [x + dx, y + dy]);
        held(&mut out.runner, &[(out.units[0].0, by)], 1, &mut out.feed);
        let world = out.runner.world();
        let unit = out.units[0].0;
        let row_of_unit = world.units().row_of(unit).expect("alive").index();
        let row = u32::try_from(row_of_unit).expect("a row");
        let mut save = Snapshot::capture(world).expect("between ticks");
        let words = pharmakos_sim::air::Patch::only(square).words();
        let (tick, raw) = (save.tick, square.raw());
        let heard = (
            NOISE, raw, 1, 1, words, 1, tick, tick, tick, false, [0; 4], false,
        );
        save.ears.next = 100;
        save.ears.units.retain(|(at, _, _)| *at != row);
        save.ears.units.push((row, unit.raw(), vec![heard]));
        save.ears.units.sort_unstable_by_key(|(at, _, _)| *at);
        let stands = world.units().homes()[row_of_unit];
        save.ears.legs = vec![(row, NOISE, u16::from(raw), stands.raw(), false)];
        (out, save, by)
    };
    let (mut out, save, by) = told(true);
    out.runner.restore(&save).expect("the save restores");
    let unit = out.units[0].0;
    held(&mut out.runner, &[(unit, by)], A_DECISION, &mut out.feed);
    assert!(out.runner.world().guard_leg(unit).is_some(), "it goes on");
    assert!(out.key_of(0).is_some());
    out.hear();
    assert_eq!(out.runner.world().guard_leg(unit), None, "it has heard");

    let (mut out, save, _) = told(false);
    let refused = out.runner.restore(&save);
    assert!(refused.is_err(), "no run sends it: {refused:?}");
}

/// Whether guards go to look is a thing of its own (M8's `ears4`): a row that does not
/// name it leaves it as it is, and one that changes nothing else keeps a guard that is
/// out on its record, until another says what it left with again.
#[test]
fn what_a_row_does_not_say_of_looking_stands() {
    let now = |out: &Out| {
        let row = out.runner.world().defend().row_of(out.post);
        row.expect("a Defend Stake").settings.looks
    };
    let told = |rows: &[&str]| {
        let rows: Vec<String> = rows
            .iter()
            .map(|row| settings(&format!("\"defend\":{{{row}}}")))
            .collect();
        let dress = |world: &mut World, post| {
            let settings = DefendSettings {
                looks: true,
                ..DefendSettings::default()
            };
            assert!(world.set_defend(post, settings, &[]));
        };
        Out::with(MandateKind::Defend, &[UnitKind::Raider], &rows, dress)
    };
    let (off, on) = ("\"look_at_gunfire\":false", "\"look_at_gunfire\":true");
    let silent = told(&["\"engagement_radius_pct\":50"]);
    assert!(now(&silent), "it says nothing of looking");
    let stood_down = told(&[off]);
    assert!(!now(&stood_down));
    assert!(stood_down.key_of(0).is_some(), "out by what it left with");
    let again = told(&[off, on]);
    assert!(now(&again));
    assert_eq!(again.key_of(0), None, "its Stake's again");
}

/// Two worlds that differ only in whether the guards of a record go to look hash
/// differently (M8's `ears4`).
#[test]
fn whether_a_records_guards_look_is_hashed() {
    let out = a_guard_told("\"defend\":{\"look_at_gunfire\":true}");
    let save = Snapshot::capture(out.runner.world()).expect("between ticks");
    let hash = |save: &Snapshot| {
        let runner = resumed(save, Some(&out.plan)).expect("it restores");
        assert_eq!(&Snapshot::capture(runner.world()).expect("a save"), save);
        runner.world().state_hash()
    };
    let mut other = save.clone();
    assert_eq!(other.kept.guard.len(), 5, "one record's settings");
    other.kept.guard[4] ^= 1;
    assert_ne!(hash(&save), hash(&other));
}

/// Decided (section 3.5): a unit in the field retreats at the threshold it left with.
#[test]
fn a_guard_out_of_touch_keeps_its_retreat_threshold() {
    let mut out = a_guard_told("\"retreat_hp_pct\":100");
    let mut told = a_guard_told("\"retreat_hp_pct\":100");
    told.hear();
    let retreats = |out: &mut Out| {
        out.feed.clear();
        hurt(&mut out.runner, DamageTarget::Unit(out.units[0].0), 5);
        held(&mut out.runner, &out.units, 5, &mut out.feed);
        count(&out.feed, EventKind::RetreatAnnounced) > 0
    };
    assert!(!retreats(&mut out), "it fights on");
    assert!(retreats(&mut told), "it has heard");
}

/// Decided (section 3.5): a visit that changes nothing a unit goes by opens no record,
/// for each unit by itself.
#[test]
fn a_visit_that_changes_nothing_for_a_unit_leaves_it_to_its_stake() {
    let same = a_guard_told("\"roe\":\"FREE_FIRE\"");
    assert_eq!(same.records(), []);
    // Neither fires, so a rule of engagement is nothing to them.
    let rows = [settings("\"roe\":\"HOLD_FIRE\"")];
    let unarmed = Out::with(MandateKind::Survey, &[UnitKind::Scout], &rows, |_, _| {});
    assert_eq!(unarmed.records(), []);
    let rows = [settings("\"retreat_hp_pct\":40")];
    let drone = Out::with(
        MandateKind::Build,
        &[UnitKind::RepairDrone],
        &rows,
        |_, _| {},
    );
    assert_eq!(drone.records().len(), 1, "it retreats by one");
}

/// Decided (section 3.5): units hear one by one, and one that is on a record stays on
/// it when its Stake changes its mind again.
#[test]
fn a_stake_told_twice_has_units_out_by_both() {
    let mut out = Out::with(
        MandateKind::Defend,
        &[UnitKind::Raider; 2],
        &[settings("\"retreat_hp_pct\":40")],
        |_, _| {},
    );
    assert_eq!(out.records().len(), 1);
    // One comes by and hears, and goes out again.
    let home = on(out.runner.world(), column(out.runner.world(), out.post));
    let there = [(out.units[0].0, home), out.units[1]];
    held(&mut out.runner, &there, A_DECISION, &mut out.feed);
    assert_eq!((out.key_of(0), out.key_of(1)), (None, Some(0)));
    held(&mut out.runner, &out.units, A_DECISION, &mut out.feed);
    let row = out
        .runner
        .world()
        .beacons()
        .row_of(out.post)
        .expect("it stands")
        .index();
    out.runner
        .world_mut()
        .switch_mandate_directly(row, MandateKind::Survey);
    let pct: Vec<_> = out
        .records()
        .iter()
        .map(|kept| (kept.key, kept.mandate, kept.common.retreat_hp_pct))
        .collect();
    assert_eq!(
        pct,
        [(0, MandateKind::Defend, 0), (1, MandateKind::Defend, 40)]
    );
    assert_eq!((out.key_of(0), out.key_of(1)), (Some(1), Some(0)));
}

/// Decided (sections 3.4 and 3.5): the units of a fallen Stake go on by its orders.
/// They hear at a Stake that speaks for the seat, and are its units from there.
#[test]
fn a_unit_of_a_fallen_stake_goes_on_until_it_hears() {
    let mut out = Out::with(MandateKind::Defend, &[UnitKind::Raider], &[], |_, _| {});
    held(&mut out.runner, &out.units, A_DECISION, &mut out.feed);
    let place = on(out.runner.world(), column(out.runner.world(), out.post));
    hurt(&mut out.runner, DamageTarget::Beacon(out.post), 1_000_000);
    held(&mut out.runner, &out.units, A_DECISION, &mut out.feed);
    let kept = out.records()[0];
    assert_eq!(
        (kept.sender, kept.bound, kept.place),
        (out.post, out.post, place)
    );

    // It sees the place empty, and turns to the core.
    let [x, y] = pharmakos_sim::targeting::column_of(place);
    let by = on(out.runner.world(), [x - 8, y]);
    held(
        &mut out.runner,
        &[(out.units[0].0, by)],
        A_DECISION,
        &mut out.feed,
    );
    let core = core(out.runner.world(), OURS);
    assert_eq!(out.records()[0].bound, core, "the one that stands");
    let at = on(out.runner.world(), column(out.runner.world(), core));
    held(
        &mut out.runner,
        &[(out.units[0].0, at)],
        A_DECISION,
        &mut out.feed,
    );
    assert_eq!(out.records(), []);
    assert_eq!(home_of(out.runner.world(), out.units[0].0), core);
}

/// A guard that left a group with a repair drone at one of its Stakes, which has
/// since lost it: the drone fell while the guard was out.
fn a_guard_whose_drone_is_lost() -> (Out, [Fx; 3]) {
    let mut fixture = world();
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    let yard = [cx - 14, cy];
    let post = stake(&mut fixture, [cx + 6, cy + 6], MandateKind::Defend);
    let mends = stake(&mut fixture, yard, MandateKind::Mine);
    let drone = unit(&mut fixture, mends, UnitKind::RepairDrone);
    let guard = unit(&mut fixture, post, UnitKind::Raider);
    let away = on(&fixture, field(&fixture));
    let place = on(&fixture, yard);
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut out = Out {
        runner,
        post,
        units: vec![(guard, away)],
        plan: visits(&[settings("\"retreat_hp_pct\":0")]),
        feed: Vec::new(),
    };
    play(&mut out.runner, A_DECISION, &mut out.feed);
    held(&mut out.runner, &out.units, A_DECISION, &mut out.feed);
    assert_eq!(
        out.runner.world().kept().refuge_of(guard.raw()),
        Some(Refuge {
            stake: mends,
            place
        })
    );
    hurt(&mut out.runner, DamageTarget::Unit(drone), 1_000_000);
    held(&mut out.runner, &out.units, A_DECISION, &mut out.feed);
    assert!(out.runner.world().units().row_of(drone).is_err(), "it fell");
    (out, place)
}

/// Decided (section 3.5): a hurt unit in the field goes to where it last heard of a
/// repair drone, though that has fallen since, and learns there that it has.
#[test]
fn a_hurt_unit_goes_where_it_last_heard_of_a_drone() {
    let (mut out, place) = a_guard_whose_drone_is_lost();
    let guard = out.units[0].0;
    hurt(&mut out.runner, DamageTarget::Unit(guard), 5);
    let told = |out: &Out| {
        let refuge = out.runner.world().kept().refuge_of(guard.raw());
        refuge.map(|refuge| refuge.place)
    };
    let mut reached = false;
    for _ in 0..4_000 {
        play(&mut out.runner, 1, &mut out.feed);
        if near(position(out.runner.world(), guard), place, 14) {
            reached = true;
        }
        if told(&out) != Some(place) {
            break;
        }
    }
    assert!(reached, "to the yard");
    assert_ne!(
        told(&out),
        Some(place),
        "it hears there that the drone is lost"
    );
}

/// `save` through its bytes, restored into a fresh runner whose seat 0 was sealed
/// with `plan`, which no save holds.
fn resumed(save: &Snapshot, plan: Option<&Plan>) -> Result<Runner, SnapshotError> {
    let bytes = save.to_bytes().expect("the save encodes");
    let save = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut runner = Runner::new(world()).unwrap_or_else(|error| panic!("{error}"));
    if let Some(plan) = plan {
        runner
            .seal_playbook(OURS, plan.clone())
            .expect("a Lull takes a seal");
    }
    runner.restore(&save)?;
    Ok(runner)
}

/// A match saved while units are out by orders of their own plays on from the save as
/// it did without it.
#[test]
fn a_save_with_units_on_records_restores_the_same() {
    let (lost, _) = a_guard_whose_drone_is_lost();
    let ours = vec![
        (a_scout_told_nothing(), true),
        (a_guard_told("\"roe\":\"HOLD_FIRE\""), true),
        (lost, false),
    ];
    for (at, (mut out, sealed)) in ours.into_iter().enumerate() {
        let save = out.runner.capture().expect("between ticks");
        let plan = sealed.then_some(&out.plan);
        let mut copy = resumed(&save, plan).unwrap_or_else(|error| panic!("{at}: {error}"));
        assert_eq!(copy.world().kept(), out.runner.world().kept());
        for tick in 0..300 {
            let one = out
                .runner
                .step()
                .expect("the tick runs")
                .expect("in the Push");
            let other = copy.step().expect("the tick runs").expect("in the Push");
            assert_eq!(one, other, "{at}: tick {tick}");
        }
    }
}

/// A way to spoil a save's records.
type Spoil = fn(&mut KeptColumns);

/// A save whose records no run could have written is refused, by the column at fault.
#[test]
fn a_save_of_records_no_run_writes_is_refused() {
    let cases: [(&str, &str, Spoil); 14] = [
        ("a row short", "kept_row", |kept| kept.leg.clear()),
        ("a Stake never made", "kept_row", |kept| kept.sender[0] = 77),
        ("another seat's", "kept_row", |kept| kept.seat[0] = 1),
        ("a quarry that is no unit", "kept_row", |kept| {
            kept.quarry[0] = AssetId::of_beacon(BeaconId::new(0)).unwrap().raw();
        }),
        ("no such writ", "kept_orders", |kept| kept.mandate[0] = 99),
        ("no such rule", "kept_orders", |kept| kept.roe[0] = 9),
        ("past all of it", "kept_orders", |kept| {
            kept.retreat[0] = 101;
        }),
        ("off the ring", "kept_orders", |kept| kept.leg[0] = 8),
        ("off the map", "kept_place", |kept| kept.place[0] = -65_536),
        ("nobody on it", "kept_member", |kept| {
            kept.member.clear();
            kept.member_of.clear();
        }),
        ("on none", "kept_member", |kept| kept.member_of[0] = 5),
        ("the commander's", "kept_member", |kept| kept.member[0] = 0),
        ("nobody's list", "kept_protected", |kept| {
            kept.protected_by[0] = 5;
        }),
        ("twice", "kept_protected", |kept| {
            kept.protected_by.push(kept.protected_by[0]);
            kept.protected.push(kept.protected[0]);
        }),
    ];
    let out = a_guard_told("\"roe\":\"HOLD_FIRE\"");
    let save = out.runner.capture().expect("between ticks");
    assert!(resumed(&save, None).is_ok(), "as it was written");
    for (what, column, spoil) in cases {
        let mut save = save.clone();
        spoil(&mut save.kept);
        assert_eq!(
            resumed(&save, None).err(),
            Some(SnapshotError::OutOfRange(column)),
            "{what}"
        );
    }

    let (out, _) = a_guard_whose_drone_is_lost();
    let save = out.runner.capture().expect("between ticks");
    let cases: [Spoil; 3] = [
        |kept| kept.refuge[0] = 77,
        |kept| kept.refuge_of[0] = 77,
        |kept| kept.refuge_place.clear(),
    ];
    for spoil in cases {
        let mut save = save.clone();
        spoil(&mut save.kept);
        assert_eq!(
            resumed(&save, None).err(),
            Some(SnapshotError::OutOfRange("kept_refuge"))
        );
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

/// M8's `voice2a`: a scout in the field says by radio what it left to say, and what its
/// Stake now tells it to once it has heard. What the Stake itself may say is none of its.
#[test]
fn a_unit_out_of_touch_says_by_the_list_it_left_with() {
    let (left, now) = (
        says(&[What::EnemyNear, What::UnderAttack]),
        [What::CableCut],
    );
    let row = |stake: &str| {
        let units = r#"{"what":"CABLE_CUT","for_whom":"MURMUR","when":"AT_ONCE"}"#;
        format!(r#"{{"set_say":{{"stake":[{stake}],"units":[{units}]}}}}"#)
    };
    let dress = |world: &mut World, post| {
        let lists = Says {
            stake: SayList::SILENT,
            units: left,
        };
        assert_eq!(world.set_say_directly(post, lists), Ok(()));
    };
    let mut out = Out::with(MandateKind::Survey, &[UnitKind::Scout], &[row("")], dress);
    let list = |out: &Out| {
        let world = out.runner.world();
        let scout = world.units().row_of(out.units[0].0).expect("alive").index();
        world.say_of_unit(scout).expect("a list")
    };
    let of_stake = |out: &Out| {
        let world = out.runner.world();
        world.beacons().says()[world.beacons().row_of(out.post).unwrap().index()]
    };
    assert!(out.key_of(0).is_some(), "on a record");
    assert_eq!((list(&out), of_stake(&out).units), (left, says(&now)));

    let save = out.runner.capture().expect("between ticks");
    let copy = resumed(&save, Some(&out.plan)).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(copy.world().state_hash(), out.runner.world().state_hash());
    assert_eq!(copy.world().kept(), out.runner.world().kept());
    let key = out.key_of(0).unwrap();
    let held: Vec<EntryRow> = vec![(1, 1, 1), (2, 1, 1)];
    assert_eq!(save.say.kept, [(key, held.clone())]);
    let spoils: [fn(&mut SayColumns); 7] = [
        |say| say.kept[0].0 += 1,
        |say| say.kept[0].1.clear(),
        |say| say.kept[0].1[1].0 = 1,
        |say| say.kept[0].1[1].0 = 6,
        |say| say.kept[0].1[1].1 = 2,
        |say| say.kept[0].1[1].2 = 3,
        |say| say.kept.push(say.kept[0].clone()),
    ];
    for (at, spoil) in spoils.into_iter().enumerate() {
        let mut save = save.clone();
        spoil(&mut save.say);
        let refused = resumed(&save, None).err();
        assert_eq!(refused, Some(SnapshotError::OutOfRange("say_kept")), "{at}");
    }
    let mut other = save.clone();
    other.say.kept[0].1.pop();
    let other = resumed(&other, Some(&out.plan)).unwrap_or_else(|error| panic!("{error}"));
    assert_ne!(
        other.world().state_hash(),
        copy.world().state_hash(),
        "hashed"
    );

    out.hear();
    assert_eq!(out.records(), [], "it hears");
    assert_eq!(list(&out), says(&now));

    // Told what the Stake alone may say, nobody has anything to remember.
    let mine = r#"{"what":"TARGET_GONE","for_whom":"MURMUR","when":"ONLY_AT_HOME"}"#;
    let out = Out::with(
        MandateKind::Survey,
        &[UnitKind::Scout],
        &[row(mine)],
        |world, post| {
            let lists = Says {
                stake: SayList::SILENT,
                units: says(&now),
            };
            assert_eq!(world.set_say_directly(post, lists), Ok(()));
        },
    );
    assert_eq!(out.records(), []);
    assert!(!of_stake(&out).stake.is_silent());
}

/// Everything a record or a refuge holds is hashed: a save that differs in any of it
/// alone plays another first tick.
#[test]
fn everything_a_record_holds_is_hashed() {
    let first = |save: &Snapshot| {
        let runner = resumed(save, None).unwrap_or_else(|error| panic!("{error}"));
        runner.world().state_hash()
    };
    let guard = a_guard_told("\"roe\":\"HOLD_FIRE\"");
    let scout = a_scout_told_nothing();
    let (lost, _) = a_guard_whose_drone_is_lost();
    let core = core(guard.runner.world(), OURS).raw();
    assert_eq!(core, 0, "what the changes below write");
    let of_guard: &[Spoil] = &[
        |kept| {
            kept.key[0] = 4;
            kept.member_of[0] = 4;
            kept.protected_by[0] = 4;
        },
        |kept| kept.sender[0] = 0,
        |kept| kept.bound[0] = 0,
        |kept| kept.place[0] += 1,
        |kept| kept.sphere[0] += 1,
        |kept| kept.roe[0] = 1,
        |kept| kept.retreat[0] = 7,
        |kept| kept.guard[0] = 7,
        |kept| kept.guard[1] = 1,
        |kept| kept.guard[2] = 7,
        |kept| kept.guard[3] = 1,
        |kept| kept.leg[0] = 3,
        |kept| {
            kept.protected.clear();
            kept.protected_by.clear();
        },
    ];
    let of_scout: &[Spoil] = &[
        |kept| kept.probe[2] += 1,
        |kept| {
            kept.probe.clear();
            kept.probe_by.clear();
        },
    ];
    let of_lost: &[Spoil] = &[|kept| kept.refuge[0] = 0, |kept| kept.refuge_place[0] += 1];
    let cases = vec![(guard, of_guard), (scout, of_scout), (lost, of_lost)];
    for (out, changes) in cases {
        let save = out.runner.capture().expect("between ticks");
        let as_written = first(&save);
        for (at, change) in changes.iter().enumerate() {
            let mut save = save.clone();
            change(&mut save.kept);
            assert_ne!(first(&save), as_written, "change {at}");
        }
    }
}

/// The probe areas scouts left with take their seat's room until they hear: a save
/// that holds more in all is refused.
#[test]
fn the_areas_scouts_left_with_take_room() {
    let out = a_scout_told_nothing();
    let mut save = out.runner.capture().expect("between ticks");
    let room = seat_list_room_of(2);
    // The Stake holds one itself.
    let rows = usize::try_from(room).unwrap();
    save.kept.probe_by = vec![0; rows];
    save.kept.probe = (0..rows).flat_map(|_| [1, 1, 2, 2]).collect();
    assert_eq!(
        resumed(&save, None).err(),
        Some(SnapshotError::OverListRoom {
            seat: 0,
            rows: room + 1,
            room
        })
    );
}

/// And a visit that would pass the room with them writes nothing and fails its step,
/// where one that fills it commits.
#[test]
fn a_visit_past_the_room_the_areas_left_with_hold_is_refused() {
    let room = usize::try_from(seat_list_room_of(2)).unwrap();
    let half = room >> 1;
    // The threshold told is 40, and one that stands at it already changes nothing.
    for (rows, stood, fits) in [(half, 0, true), (half + 1, 0, false), (half + 1, 40, true)] {
        let mut fixture = world();
        let [cx, cy] = column(&fixture, core(&fixture, OURS));
        let post = stake(&mut fixture, [cx + 6, cy + 6], MandateKind::Survey);
        fixture.set_scouts(post, 0);
        fixture.set_common(
            post,
            Common {
                roe: FREE_FIRE,
                retreat_hp_pct: stood,
            },
        );
        let (at, one) = (on(&fixture, [cx + 6, cy + 6]), strip(&fixture, 10));
        for _ in 0..rows {
            fixture
                .add_area(post, AreaKind::Probe, at, one)
                .expect("it fits");
        }
        let scout = unit(&mut fixture, post, UnitKind::Scout);
        let away = on(&fixture, field(&fixture));
        // The Stake keeps its list, and the scout goes on by a list as long.
        let plan = visits(&[settings("\"retreat_hp_pct\":40")]);
        let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
        runner
            .seal_playbook(OURS, plan)
            .expect("a Lull takes a seal");
        assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
        let mut feed = Vec::new();
        play(&mut runner, 2, &mut feed);
        while count(&feed, EventKind::RowCommitted) + count(&feed, EventKind::StepFailed) == 0 {
            assert!(feed.len() < 10_000, "the visit is decided");
            held(&mut runner, &[(scout, away)], 1, &mut feed);
        }
        let failed: Vec<_> = feed
            .iter()
            .filter(|event| event.kind == EventKind::StepFailed)
            .map(|event| StepFailed::decode(event.value).expect("it decodes").reason)
            .collect();
        let world = runner.world();
        let row = world.beacons().row_of(post).expect("it stands").index();
        let told = world.beacons().commons()[row].retreat_hp_pct;
        if fits {
            let kept = if stood == 40 { 0 } else { rows };
            assert_eq!((world.kept().probes_held(OURS), told), (kept, 40));
            assert_eq!(failed, []);
        } else {
            assert_eq!((world.kept().probes_held(OURS), told), (0, 0));
            assert_eq!(failed, [StepFailure::TargetsUnwritten]);
        }
        let save = runner.capture().expect("between ticks");
        assert!(resumed(&save, None).is_ok(), "and the match saves");
    }
}

/// A target a visit adds takes room as a list does, the areas scouts left with counted.
#[test]
fn a_target_added_past_the_room_is_refused() {
    let room = usize::try_from(seat_list_room_of(2)).unwrap();
    for (rows, fits) in [(room - 1, true), (room, false)] {
        let mut fixture = world();
        let [cx, cy] = column(&fixture, core(&fixture, OURS));
        let post = stake(&mut fixture, [cx + 6, cy + 6], MandateKind::Survey);
        fixture.set_scouts(post, 0);
        let (at, one) = (on(&fixture, [cx + 6, cy + 6]), strip(&fixture, 10));
        for _ in 0..rows {
            fixture
                .add_area(post, AreaKind::Probe, at, one)
                .expect("it fits");
        }
        let [x, y, z] = on(&fixture, [cx + 10, cy + 10]).map(Fx::floor_voxels);
        let row = format!(
            concat!(
                "{{\"add_build_target\":{{\"target\":{{\"blueprint_id\":\"autocannon\",",
                "\"anchor\":{{\"voxel\":{{\"x\":{x},\"y\":{y},\"z\":{z}}}}}}}}}}}"
            ),
            x = x,
            y = y,
            z = z,
        );
        let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
        runner
            .seal_playbook(OURS, visits(&[row]))
            .expect("a Lull takes a seal");
        assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
        let mut feed = Vec::new();
        while count(&feed, EventKind::RowCommitted) + count(&feed, EventKind::StepFailed) == 0 {
            assert!(feed.len() < 10_000, "the visit is decided");
            play(&mut runner, 1, &mut feed);
        }
        assert_eq!(count(&feed, EventKind::RowCommitted) == 1, fits);
        assert_eq!(runner.world().targets().beacons().len(), room);
        let save = runner.capture().expect("between ticks");
        assert!(resumed(&save, None).is_ok(), "and the match saves");
    }
}

/// Probe areas a visit wrote to a Stake that surveys nothing go on no record: its
/// scouts are pickets, and the match saves with them out.
#[test]
fn a_picket_out_of_touch_keeps_no_probe_areas() {
    let one = strip(&world(), 10);
    let rows = [probes(&[one]), settings("\"retreat_hp_pct\":40")];
    let out = Out::with(MandateKind::Defend, &[UnitKind::Scout], &rows, |_, _| {});
    let key = out.key_of(0).expect("on a record");
    assert_eq!(out.runner.world().kept().probes_of(key).count(), 0);
    let save = out.runner.capture().expect("between ticks");
    assert!(resumed(&save, None).is_ok(), "the match saves");
}

/// A repair drone behind a wall nobody knows a way through is no refuge: a hurt unit
/// goes on as where there is none.
#[test]
fn a_drone_no_way_leads_to_is_no_refuge() {
    let mut fixture = world();
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    // A group of two, out of reach of each other and of the core, whose drones are not
    // theirs to know of.
    let yard = [cx - 70, cy + 6];
    let [post, mends] = [
        ([cx - 38, cy + 6], MandateKind::Defend),
        (yard, MandateKind::Mine),
    ]
    .map(|(at, mandate)| {
        let at = on(&fixture, at);
        fixture
            .place_beacon_directly(OURS, at, mandate, PRIORITY_NORMAL)
            .expect("a Stake")
    });
    assert!(fixture.lay_cable_directly(OURS, post, mends), "laid");
    unit(&mut fixture, mends, UnitKind::RepairDrone);
    let guard = unit(&mut fixture, post, UnitKind::Raider);
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    let half: i32 = 3;
    for dy in -half..=half {
        for dx in -half..=half {
            if dx.abs() != half && dy.abs() != half {
                continue;
            }
            let (x, y) = (yard[0] + dx, yard[1] + dy);
            let top = runner.world().voxels().top_solid_z(x, y).expect("ground");
            for z in (top + 1)..=(top + 8) {
                let edit = VoxelEdit::Set {
                    at: [x, y, z],
                    material: Material::STONE,
                    by: None,
                };
                while runner.world_mut().request_voxel_edit(edit).is_err() {
                    play(&mut runner, 1, &mut feed);
                }
            }
        }
    }
    play(&mut runner, 2 * A_DECISION, &mut feed);
    runner.world_mut().know_ground_directly(OURS);
    hurt(&mut runner, DamageTarget::Unit(guard), 5);
    play(&mut runner, 2 * A_DECISION, &mut feed);
    assert_eq!(runner.world().kept().refuge_of(guard.raw()), None);
}

/// A Stake on a guard's protect list that fell is nothing to it: told its first orders
/// again, the Stake has its guard back.
#[test]
fn a_fallen_stake_on_a_protect_list_keeps_nobody_on_a_record() {
    let rows = ["HOLD_FIRE", "FREE_FIRE"].map(|roe| settings(&format!("\"roe\":\"{roe}\"")));
    let other = std::cell::Cell::new(None);
    let mut out = Out::before(
        MandateKind::Defend,
        &[UnitKind::Raider],
        &rows,
        |world, post| {
            let core = core(world, OURS);
            let [cx, cy] = column(world, core);
            let more = stake(world, [cx - 14, cy], MandateKind::Mine);
            other.set(Some(more));
            assert!(world.set_defend(post, DefendSettings::default(), &[core, more]));
        },
    );
    out.until_written(1);
    let key = out.key_of(0).expect("on a record");
    assert_eq!(out.runner.world().kept().protected_by(key).count(), 2);
    let other = other.get().expect("placed");
    hurt(&mut out.runner, DamageTarget::Beacon(other), 1_000_000);
    out.until_written(2);
    assert_eq!(
        out.runner.world().defend().protected_by(out.post).count(),
        1
    );
    assert_eq!(out.records(), []);
}

/// A hurt unit gives up a refuge it finds without a drone, though it hears nothing of
/// that Stake's group there: it stands in its own Stake's reach.
#[test]
fn a_refuge_without_a_drone_is_given_up_at_the_place() {
    let mut fixture = world();
    let [cx, cy] = column(&fixture, core(&fixture, OURS));
    // Two groups of one, the yard in reach of the guard's own Stake.
    let (at, yard) = ([cx - 40, cy + 6], [cx - 68, cy + 6]);
    let [post, mends] = [(at, MandateKind::Defend), (yard, MandateKind::Mine)].map(|(at, writ)| {
        let at = on(&fixture, at);
        fixture
            .place_beacon_directly(OURS, at, writ, PRIORITY_NORMAL)
            .expect("a Stake")
    });
    let drone = unit(&mut fixture, mends, UnitKind::RepairDrone);
    let guard = unit(&mut fixture, post, UnitKind::Raider);
    let beyond = on(&fixture, [yard[0] - 12, yard[1]]);
    let away = on(&fixture, field(&fixture));
    let place = on(&fixture, yard);
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut feed = Vec::new();
    let refuge = |runner: &Runner| runner.world().kept().refuge_of(guard.raw());
    // It hears of the drone past the yard, out of its own Stake's reach.
    held(&mut runner, &[(guard, beyond)], A_DECISION, &mut feed);
    held(&mut runner, &[(guard, away)], A_DECISION, &mut feed);
    let stake = mends;
    assert_eq!(refuge(&runner), Some(Refuge { stake, place }));
    hurt(&mut runner, DamageTarget::Unit(drone), 1_000_000);
    hurt(&mut runner, DamageTarget::Unit(guard), 5);
    held(&mut runner, &[(guard, away)], 2, &mut feed);
    assert_eq!(refuge(&runner), Some(Refuge { stake, place }));
    held(&mut runner, &[(guard, place)], 2 * A_DECISION, &mut feed);
    assert_eq!(refuge(&runner), None);
}
