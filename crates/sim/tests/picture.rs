// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a report says and when it was made (M7's `sense1b2`;
//! `docs/design/sensing.md`, sections 3.2, 3.3 and 7): whether a look is
//! confirmed and the trusted look kept beside one that is not; when a unit
//! left, its last report and a Stake's; how long a homecoming line's look was
//! carried; and that an order brings its Stake what it names.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::attack::Aim;
use pharmakos_sim::events::{Event, EventKind, SightingLine};
use pharmakos_sim::holdfast::{Grade, Press};
use pharmakos_sim::interpreter::Plan;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Money};
use pharmakos_sim::picture::{Glimpse, Look, Word};
use pharmakos_sim::reports::LastReport;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{BeaconId, Common, PRIORITY_NORMAL, SeatId, UnitId, UnitKind};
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
/// A game tick, in game milliseconds.
const TICK_MS: u32 = 50;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

/// A world of Pushes `segment_ms` long.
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

/// The length of a Push no test here plays to its end.
const LONG: i32 = 600_000;

fn core(world: &World, of: SeatId) -> BeaconId {
    let row = world.beacons().row_of_ordinal(of, 0).expect("a core");
    BeaconId::new(world.beacons().ids()[row])
}

fn row_of(world: &World, stake: BeaconId) -> usize {
    world.beacons().row_of(stake).expect("a Stake").index()
}

fn at_stake(world: &World, stake: BeaconId) -> [Fx; 3] {
    world.beacons().positions()[row_of(world, stake)]
}

/// The column halfway between the two cores.
fn field(world: &World) -> [i32; 2] {
    let [ax, ay, _] = at_stake(world, core(world, OURS));
    let [bx, by, _] = at_stake(world, core(world, THEIRS));
    [
        i32::midpoint(ax.floor_voxels(), bx.floor_voxels()),
        i32::midpoint(ay.floor_voxels(), by.floor_voxels()),
    ]
}

/// Where a thing stands on the column `(x, y)`.
fn on(world: &World, x: i32, y: i32) -> [Fx; 3] {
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

/// [`play`], putting `unit` back at `at` before every tick.
fn held(runner: &mut Runner, (unit, at): (UnitId, [Fx; 3]), ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        put(runner, unit, at);
        play(runner, 1, feed);
    }
}

fn put(runner: &mut Runner, unit: UnitId, at: [Fx; 3]) {
    assert!(runner.world_mut().place_unit_directly(unit, at), "put");
}

/// Play this Push out, close its recap and open the next.
fn next_push(runner: &mut Runner) {
    while runner.step().expect("the tick runs").is_some() {}
    assert!(runner.end_recap().unwrap(), "the recap closes");
    assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
    runner.clear_events();
}

/// Seat 1 strikes `unit` down on the next tick.
fn kill(runner: &mut Runner, unit: UnitId) {
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Unit(unit),
            amount: Damage::new(1_000_000).expect("a positive amount"),
            by: THEIRS,
            source: None,
        })
        .expect("the order is filed");
}

/// The tick `runner` stands at: the last one played, and on a Push just
/// opened, its first.
fn now(runner: &Runner) -> u32 {
    runner.world().tick().raw()
}

/// A Stake of `of`'s at `at` that fields nothing and fires on nobody.
fn stake(world: &mut World, of: SeatId, at: [Fx; 3]) -> BeaconId {
    let id = world
        .place_beacon_directly(of, at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a Stake");
    world.set_common(
        id,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 0,
        },
    );
    id
}

fn unit(world: &mut World, of: SeatId, home: BeaconId, kind: UnitKind, at: [Fx; 3]) -> UnitId {
    world.field_unit(of, home, kind, at).expect("a unit")
}

fn asset_of(unit: UnitId) -> u32 {
    AssetId::of_unit(unit).expect("an id").raw()
}

/// What seat 0 remembers of `asset`.
fn told(world: &World, asset: u32) -> Option<Look> {
    let sightings = world.sightings();
    let slot = sightings
        .seats()
        .iter()
        .zip(sightings.assets())
        .position(|(seat, held)| *seat == OURS.raw() && *held == asset)?;
    let look = sightings.look(slot);
    assert_eq!(
        sightings.unconfirmed().nth(slot),
        look.map(|look| look.is_unconfirmed()),
        "the column says what the look does"
    );
    assert_eq!(
        sightings.trusted(slot),
        look.and_then(|look| look.trusted())
    );
    look
}

fn last(world: &World, unit: UnitId) -> LastReport {
    *world.last_reports().of(unit).expect("a last report")
}

fn stake_reported(world: &World, stake: BeaconId) -> u32 {
    world.beacons().reported_at()[row_of(world, stake)]
}

/// A post of seat 0's in the field, on ground levelled west of it (the two
/// cores stand on the map's east side) so nothing hides, and seat 1's raider in
/// its sight.
struct Field {
    runner: Runner,
    post: BeaconId,
    raider: UnitId,
    /// The post's column.
    middle: [i32; 2],
}

/// [`Field`], cabled to the core when `cabled`, and vouched when `vouched`.
fn a_post(cabled: bool, vouched: bool) -> Field {
    let world = world(LONG);
    let [x, y] = field(&world);
    let level = world.voxels().top_solid_z(x, y).expect("ground");
    let mut runner = pushing(world);
    let mut edits = Vec::new();
    for column in (x - 44)..=(x + 6) {
        for row in (y - 1)..=(y + 1) {
            let top = runner
                .world()
                .voxels()
                .top_solid_z(column, row)
                .expect("ground");
            edits.extend(((top + 1)..=level).map(|z| ([column, row, z], Material::STONE)));
            edits.extend(((level + 1)..=top).map(|z| ([column, row, z], Material::AIR)));
        }
    }
    let mut left = edits.as_slice();
    while let Some((&(at, material), rest)) = left.split_first() {
        match runner.world_mut().request_voxel_edit(VoxelEdit::Set {
            at,
            material,
            by: None,
        }) {
            Ok(()) => left = rest,
            Err(FileRefused::QueueFull { .. }) => play(&mut runner, 1, &mut Vec::new()),
            Err(error) => panic!("an edit at {at:?}: {error:?}"),
        }
    }
    play(&mut runner, 1, &mut Vec::new());
    let world = runner.world_mut();
    let home = core(world, OURS);
    let at = on(world, x, y);
    let post = stake(world, OURS, at);
    if cabled {
        assert!(world.lay_cable_directly(OURS, home, post), "laid");
    }
    if vouched {
        assert!(world.press_directly(post, Press::Vouch));
    }
    let away = on(world, x, y + 70);
    let theirs = stake(world, THEIRS, away);
    let near = on(world, x - 20, y);
    let raider = unit(world, THEIRS, theirs, UnitKind::Raider, near);
    Field {
        runner,
        post,
        raider,
        middle: [x, y],
    }
}

/// The match with `stake` put in doubt or out of it: the column a mark against
/// a Stake writes, set in a save.
fn with_doubt(runner: &Runner, stake: BeaconId, doubt: bool) -> Runner {
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    save.beacon_in_doubt[row_of(runner.world(), stake)] = u8::from(doubt);
    resumed(&save).unwrap_or_else(|error| panic!("{error}"))
}

fn resumed(save: &Snapshot) -> Result<Runner, String> {
    let mut runner = Runner::new(world(LONG)).unwrap_or_else(|error| panic!("{error}"));
    runner.restore(save).map_err(|error| error.to_string())?;
    runner.clear_events();
    Ok(runner)
}

/// Decided (section 3.3): what a Stake below Vouched sees, its seat is told
/// unconfirmed, with nothing trusted beside it; a Vouched Stake's look is
/// confirmed.
#[test]
fn a_look_from_a_stake_below_vouched_reaches_the_seat_unconfirmed() {
    for vouched in [false, true] {
        let Field {
            mut runner,
            post,
            raider,
            middle: [x, y],
        } = a_post(true, vouched);
        let near = on(runner.world(), x - 20, y);
        held(&mut runner, (raider, near), A_DECISION, &mut Vec::new());
        let grade = runner.world().grade_in_force(post).expect("it stands");
        assert_eq!(grade >= Grade::Vouched, vouched, "{grade:?}");
        let look = told(runner.world(), asset_of(raider)).expect("the seat is told");
        assert_eq!(look.is_unconfirmed(), !vouched);
        assert_eq!(
            look.trusted().is_some(),
            vouched,
            "a confirmed look is its own trusted one, and a first unconfirmed one has none"
        );
    }
}

/// Decided (section 3.3, and `study.md` section 3.7): a Vouched Stake in doubt
/// tells its seat unconfirmed looks too.
#[test]
fn a_look_from_a_stake_in_doubt_is_unconfirmed() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(true, true);
    // The cable read whole before the raider is in sight.
    let away = on(runner.world(), x, y + 70);
    held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
    let mut runner = with_doubt(&runner, post, true);
    let near = on(runner.world(), x - 20, y);
    held(&mut runner, (raider, near), A_DECISION, &mut Vec::new());
    assert!(runner.world().grade_in_force(post) >= Some(Grade::Vouched));
    let look = told(runner.world(), asset_of(raider)).expect("the seat is told");
    assert_eq!(look.word, Word::Unconfirmed { trusted: None });
}

/// Ruled (section 3.3): what a unit saw itself is confirmed, whatever the
/// grade of the Stake it stands at.
#[test]
fn a_units_own_look_is_confirmed_at_any_stake() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(true, false);
    let by = on(runner.world(), x - 18, y);
    let scout = unit(runner.world_mut(), OURS, post, UnitKind::Scout, by);
    // Past the post's own sphere, inside the scout's sight.
    let far = on(runner.world(), x - 38, y);
    for _ in 0..A_DECISION {
        put(&mut runner, scout, by);
        held(&mut runner, (raider, far), 1, &mut Vec::new());
    }
    assert!(runner.world().grade_in_force(post) < Some(Grade::Vouched));
    let look = told(runner.world(), asset_of(raider)).expect("told at once, at a joined Stake");
    assert_eq!(look.word, Word::Confirmed);
}

/// Decided (section 3.3): the last trusted look is kept beside a newer
/// unconfirmed one, place and ticks; and once the doubt ends the next look
/// stands alone again.
#[test]
fn a_doubtful_word_never_takes_away_a_trusted_look() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(true, true);
    let (near, nearer) = (on(runner.world(), x - 20, y), on(runner.world(), x - 14, y));
    held(&mut runner, (raider, near), A_DECISION, &mut Vec::new());
    let sure = told(runner.world(), asset_of(raider)).expect("told");
    assert_eq!((sure.word, sure.at), (Word::Confirmed, near));

    let mut runner = with_doubt(&runner, post, true);
    held(&mut runner, (raider, nearer), A_DECISION, &mut Vec::new());
    let look = told(runner.world(), asset_of(raider)).expect("told");
    assert!(look.seen > sure.seen, "a newer look");
    assert_eq!(look.at, nearer);
    assert_eq!(
        look.word,
        Word::Unconfirmed {
            trusted: Some(Glimpse {
                at: near,
                seen: sure.seen,
                told: sure.told
            })
        },
        "the trusted one stands beside it"
    );

    let mut runner = with_doubt(&runner, post, false);
    held(&mut runner, (raider, nearer), A_DECISION, &mut Vec::new());
    let look = told(runner.world(), asset_of(raider)).expect("told");
    assert_eq!(look.word, Word::Confirmed, "trusted again");
}

/// Decided (section 3.2): what a unit is handed as it leaves keeps its word:
/// a raw post's look, carried to the core, is told there unconfirmed.
#[test]
fn a_handed_look_keeps_its_word() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(false, false);
    let asset = asset_of(raider);
    let near = on(runner.world(), x - 20, y);
    held(&mut runner, (raider, near), A_DECISION, &mut Vec::new());
    let seen = runner
        .world()
        .picture_looks(post)
        .into_iter()
        .find(|look| look.asset == asset)
        .expect("the post saw it");
    assert_eq!(seen.word, Word::Unconfirmed { trusted: None });
    assert_eq!(told(runner.world(), asset), None, "and told nobody");

    // Gone from every eye before the scout comes, so all it has is the post's.
    let gone = on(runner.world(), x, y + 70);
    put(&mut runner, raider, gone);
    let by = on(runner.world(), x, y);
    let scout = unit(runner.world_mut(), OURS, post, UnitKind::Scout, by);
    let to = |runner: &mut Runner, at: [Fx; 3]| {
        for _ in 0..A_DECISION {
            put(runner, scout, at);
            held(runner, (raider, gone), 1, &mut Vec::new());
        }
    };
    to(&mut runner, by);
    let home = at_stake(runner.world(), core(runner.world(), OURS));
    let halfway = on(
        runner.world(),
        i32::midpoint(x, home[0].floor_voxels()),
        i32::midpoint(y, home[1].floor_voxels()),
    );
    to(&mut runner, halfway);
    assert!(
        runner.world().unit_knows(scout, asset).is_some(),
        "handed it as it left"
    );
    to(&mut runner, home);
    let look = told(runner.world(), asset).expect("brought home");
    assert_eq!(look.word, Word::Unconfirmed { trusted: None });
    assert!(look.told > look.seen, "told later than seen");
}

/// Decided (item 359 (3)): from the tick a unit leaves its seat's Stakes its
/// row keeps that tick, however long it is out; and coming home it reports
/// again.
#[test]
fn a_unit_out_keeps_the_tick_it_left() {
    let mut world = world(LONG);
    let home = core(&world, OURS);
    let (by, [x, y]) = (at_stake(&world, home), field(&world));
    let out = on(&world, x, y);
    let scout = unit(&mut world, OURS, home, UnitKind::Scout, by);
    let mut runner = pushing(world);
    held(&mut runner, (scout, by), A_DECISION, &mut Vec::new());
    let before = last(runner.world(), scout);
    assert_eq!(
        (before.left, before.reported, before.at, before.lost),
        (now(&runner), now(&runner), by, false),
        "at home it reports every tick"
    );
    held(&mut runner, (scout, out), A_DECISION, &mut Vec::new());
    let left = last(runner.world(), scout);
    assert!(
        left.left >= before.left && left.left < now(&runner),
        "it left within a decision: {left:?}"
    );
    held(&mut runner, (scout, out), 40, &mut Vec::new());
    assert_eq!(last(runner.world(), scout), left, "and that tick is kept");
    held(&mut runner, (scout, by), A_DECISION, &mut Vec::new());
    assert_eq!(
        last(runner.world(), scout).left,
        now(&runner),
        "home again, in touch"
    );
}

/// Decided (section 7): a line of what a scout brought home keeps how long the
/// look was carried, for a Stake found and for one seen again, and a line
/// written before the field still reads as itself.
#[test]
fn a_homecoming_line_carries_its_seen_age() {
    let mut world = world(LONG);
    let home = core(&world, OURS);
    let [x, y] = field(&world);
    let (spot, by) = (on(&world, x, y), on(&world, x + 5, y));
    let theirs = stake(&mut world, THEIRS, spot);
    let enemy = AssetId::of_beacon(theirs).expect("an id");
    let post = on(&world, x, y - 90);
    let post = stake(&mut world, OURS, post);
    let scout = unit(&mut world, OURS, post, UnitKind::Scout, by);
    let mut runner = pushing(world);
    let at_home = at_stake(runner.world(), home);
    let line = |feed: &[Event], kind: EventKind| -> Vec<(u32, SightingLine)> {
        feed.iter()
            .filter(|event| {
                event.kind == kind && event.seat == Some(OURS) && event.subject == Some(enemy)
            })
            .map(|event| {
                let line = SightingLine::of_value(event.value).expect("a line's value");
                (event.tick.raw(), line)
            })
            .collect()
    };

    let mut feed = Vec::new();
    held(&mut runner, (scout, by), 60, &mut feed);
    assert!(
        line(&feed, EventKind::EnemyBeaconFound).is_empty(),
        "no line of what is not yet told"
    );
    // Out of sight of it for a while, on the way.
    let away = on(runner.world(), x, y - 45);
    held(&mut runner, (scout, away), 100, &mut feed);
    held(&mut runner, (scout, at_home), A_DECISION, &mut feed);
    let first = told(runner.world(), enemy.raw()).expect("told");
    assert_eq!(
        line(&feed, EventKind::EnemyBeaconFound),
        vec![(
            first.told,
            SightingLine {
                replaced_ms: 0,
                carried_ms: (first.told - first.seen) * TICK_MS
            }
        )]
    );
    assert!(first.told - first.seen >= 100, "carried a while");

    feed.clear();
    held(&mut runner, (scout, at_home), 1_300, &mut feed);
    held(&mut runner, (scout, by), 60, &mut feed);
    held(&mut runner, (scout, away), 40, &mut feed);
    held(&mut runner, (scout, at_home), A_DECISION, &mut feed);
    let again = told(runner.world(), enemy.raw()).expect("told");
    assert_eq!(
        line(&feed, EventKind::SightingRefreshed),
        vec![(
            again.told,
            SightingLine {
                replaced_ms: (again.seen - first.seen) * TICK_MS,
                carried_ms: (again.told - again.seen) * TICK_MS
            }
        )]
    );
}

/// A value written before the field reads as it did: the replaced memory's age
/// alone, told as it was seen; and no line writes a negative one.
#[test]
fn an_older_lines_value_still_decodes_as_itself() {
    for old in [0_i64, 61_500, i64::from(i32::MAX)] {
        let line = SightingLine::of_value(old).expect("an older line's");
        assert_eq!(i64::from(line.replaced_ms), old);
        assert_eq!(line.carried_ms, 0);
        assert_eq!(line.value(), old, "and is written as it was");
    }
    for line in [
        SightingLine {
            replaced_ms: 7,
            carried_ms: 9,
        },
        SightingLine {
            replaced_ms: u32::MAX,
            carried_ms: u32::MAX >> 1,
        },
    ] {
        assert!(line.value() >= 0);
        assert_eq!(SightingLine::of_value(line.value()), Some(line));
    }
    assert_eq!(SightingLine::of_value(-1), None);
}

/// Decided (section 3.2): an order brings what it names. A scout tells the
/// seat of a far enemy Stake; the commander, at its core, deploys an Attack
/// Stake inside the core's sphere against it. No cable joins the new Stake, so
/// all it knows of its target is what the order brings: where it stands and
/// when it was seen, told on the tick the order commits.
#[test]
fn an_attack_order_hands_its_stake_the_target_it_names() {
    let mut world = world(LONG);
    let [x, y] = field(&world);
    let (spot, by) = (on(&world, x, y), on(&world, x, y - 5));
    let theirs = stake(&mut world, THEIRS, spot);
    let target = AssetId::of_beacon(theirs).expect("an id").raw();
    let home = core(&world, OURS);
    let at_home = at_stake(&world, home);
    let scout = unit(&mut world, OURS, home, UnitKind::Scout, by);
    let [hx, hy, _] = at_home.map(Fx::floor_voxels);
    world.set_treasury(OURS, Money::new(10_000));
    let [sx, sy, sz] = on(&world, hx - 14, hy).map(Fx::floor_voxels);
    let text = format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"t","author_kind":"HUMAN"}},
        "kind":"PLAYBOOK","declarative":{{"route":[{{"label":"s","place_beacon":{{
        "at":{{"voxel":{{"x":{sx},"y":{sy},"z":{sz}}}}},"initial":{{"mandate":{{"attack":{{
        "target":{{"beacon":{{"beacon_id":"e_01"}}}},"retarget":"NONE",
        "staging":{{"x":{sx},"y":{sy},"z":{sz}}},"launch":{{"segment_ms":0}},
        "after_action":"RETURN_HOME","waves":1}}}}}}}}}}]}},
        "fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
    );
    let playbook = pharmakos_proto::json::decode(&text).expect("a playbook");
    let mut plan = Plan::compile(&playbook, &rules()).expect("it compiles");
    plan.pin_foreign(|_| Some(theirs));
    let mut runner = Runner::new(world).expect("a runner");
    runner.seal_playbook(OURS, plan).expect("a Lull takes it");
    runner.begin_push().expect("the Push begins");
    let mut feed = Vec::new();
    held(&mut runner, (scout, by), A_DECISION, &mut feed);
    held(&mut runner, (scout, at_home), A_DECISION, &mut feed);
    let known = told(runner.world(), target).expect("the scout told the seat");
    let ordered = (0..1_200).find_map(|_| {
        held(&mut runner, (scout, at_home), 1, &mut feed);
        let attack = runner.world().attack();
        attack
            .rows()
            .iter()
            .find(|row| row.settings.aim == Aim::Beacon(theirs))
            .map(|row| row.beacon)
    });
    let raised = ordered.unwrap_or_else(|| panic!("the order commits: {feed:?}"));
    let brought = runner
        .world()
        .picture_looks(raised)
        .into_iter()
        .find(|look| look.asset == target)
        .expect("the order brings it");
    assert_eq!(
        brought,
        Look {
            told: now(&runner),
            ..known
        },
        "the look as the seat's commander holds it, told now"
    );
}

/// Decided (item 359 (3)): a unit's last report is the later of the tick it
/// left its last Stake and the Push's first tick, each with where it stood
/// then.
#[test]
fn a_units_last_report_is_its_last_stake_or_the_push_start() {
    let mut world = world(20_000);
    let home = core(&world, OURS);
    let (by, [x, y]) = (at_stake(&world, home), field(&world));
    let (out, further) = (on(&world, x, y), on(&world, x + 10, y));
    let scout = unit(&mut world, OURS, home, UnitKind::Scout, by);
    let mut runner = pushing(world);
    held(&mut runner, (scout, by), A_DECISION, &mut Vec::new());
    held(&mut runner, (scout, out), 60, &mut Vec::new());
    let first = last(runner.world(), scout);
    assert_eq!(first.reported, first.left, "its last Stake, the later");
    put(&mut runner, scout, further);
    // Its walk home is stopped only as the Push closes: what matters is that
    // it is out as the next one opens.
    for _ in 0..(400 - A_DECISION - 60 - 1) {
        put(&mut runner, scout, further);
        play(&mut runner, 1, &mut Vec::new());
    }
    put(&mut runner, scout, further);
    next_push(&mut runner);
    let opened = now(&runner);
    let second = last(runner.world(), scout);
    assert_eq!(second.left, first.left, "it has not come home since");
    assert_eq!(second.reported, opened, "the Push's first tick, the later");
    let row = runner.world().units().row_of(scout).expect("it lives");
    assert_eq!(
        second.at,
        runner.world().units().positions()[row.index()],
        "where it stood as the Push opened"
    );
    held(&mut runner, (scout, out), 40, &mut Vec::new());
    assert_eq!(last(runner.world(), scout), second, "and it is kept");
}

/// Decided (item 359 (3)): a unit that falls away from every Stake that speaks
/// for its seat keeps its last report, marked lost, until the next Push opens;
/// one that falls in touch is known to have fallen and keeps none.
#[test]
fn a_unit_that_dies_out_of_touch_keeps_its_last_report_until_the_next_push() {
    let mut world = world(20_000);
    let home = core(&world, OURS);
    let (by, [x, y]) = (at_stake(&world, home), field(&world));
    let out = on(&world, x, y);
    let away = unit(&mut world, OURS, home, UnitKind::Scout, out);
    let near = unit(&mut world, OURS, home, UnitKind::Scout, by);
    let mut runner = pushing(world);
    for _ in 0..A_DECISION {
        put(&mut runner, near, by);
        held(&mut runner, (away, out), 1, &mut Vec::new());
    }
    let kept = last(runner.world(), away);
    kill(&mut runner, away);
    kill(&mut runner, near);
    play(&mut runner, 30, &mut Vec::new());
    assert!(runner.world().units().row_of(away).is_err(), "it is gone");
    assert_eq!(
        last(runner.world(), away),
        LastReport { lost: true, ..kept }
    );
    assert_eq!(runner.world().last_reports().of(near), None, "known fallen");

    next_push(&mut runner);
    assert_eq!(runner.world().last_reports().of(away), None, "known lost");
    assert_eq!(runner.world().last_reports_refused(), 0);
}

/// Decided (item 359 (3)): a Stake's last report is every tick its group
/// speaks for the seat, and the last of them once it does not.
#[test]
fn a_cut_off_stakes_last_report_is_the_tick_its_group_stopped_speaking() {
    let Field {
        mut runner,
        post,
        middle: [x, y],
        ..
    } = a_post(true, true);
    play(&mut runner, 5, &mut Vec::new());
    assert_eq!(stake_reported(runner.world(), post), now(&runner));
    // Cut: every cable voxel in a slab of columns halfway home.
    let home = at_stake(runner.world(), core(runner.world(), OURS));
    let [cx, cy] = [
        i32::midpoint(x, home[0].floor_voxels()),
        i32::midpoint(y, home[1].floor_voxels()),
    ];
    let mut cut = 0;
    for column in (cx - 3)..=(cx + 3) {
        for row in (cy - 40)..=(cy + 40) {
            for z in 0..64 {
                let at = [column, row, z];
                let laid = runner
                    .world()
                    .voxels()
                    .get(at)
                    .is_some_and(|held| held.cable_of().is_some());
                if laid {
                    cut += 1;
                    runner
                        .world_mut()
                        .request_voxel_edit(VoxelEdit::Set {
                            at,
                            material: Material::AIR,
                            by: None,
                        })
                        .expect("an edit");
                }
            }
        }
    }
    assert!(cut > 0, "the cable ran there");
    let speaks = |runner: &Runner| {
        let at = at_stake(runner.world(), post);
        let mut found = false;
        let mut next = 0;
        while let Some((sensor, after)) = runner.world().told_sensor_at(OURS, next) {
            found |= sensor.centre == at;
            next = after;
        }
        found
    };
    let mut stopped = None;
    for _ in 0..20 {
        let spoke = speaks(&runner);
        play(&mut runner, 1, &mut Vec::new());
        if spoke {
            stopped = Some(now(&runner));
        }
    }
    assert!(!speaks(&runner), "cut off");
    let stopped = stopped.expect("it spoke");
    assert!(stopped < now(&runner));
    assert_eq!(stake_reported(runner.world(), post), stopped);
}

/// Decided: a Stake raised in the field and never joined reports as of the
/// tick it was raised, and as of each later Push's first tick.
#[test]
fn a_stake_raised_and_never_joined_reports_as_of_its_raising() {
    let world = world(10_000);
    let [x, y] = field(&world);
    let mut runner = pushing(world);
    play(&mut runner, 30, &mut Vec::new());
    let raised_at = now(&runner);
    let at = on(runner.world(), x, y);
    let lone = stake(runner.world_mut(), OURS, at);
    assert_eq!(stake_reported(runner.world(), lone), raised_at);
    play(&mut runner, 40, &mut Vec::new());
    assert_eq!(stake_reported(runner.world(), lone), raised_at);
    next_push(&mut runner);
    let opened = now(&runner);
    assert_eq!(stake_reported(runner.world(), lone), opened);
    play(&mut runner, 10, &mut Vec::new());
    assert_eq!(stake_reported(runner.world(), lone), opened);
}

/// A match holding one of everything this lane saves: an unconfirmed look with
/// a trusted one beside it in the seat's picture, unconfirmed looks in a
/// group's and a unit's, a unit out, a unit lost, and a cut-off Stake.
fn a_full_save() -> (Runner, Snapshot) {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(true, true);
    let near = on(runner.world(), x - 20, y);
    held(&mut runner, (raider, near), A_DECISION, &mut Vec::new());
    let mut runner = with_doubt(&runner, post, true);
    // A second post beside it that nothing joins, raw, in sight of the same
    // raider; a scout of its own handed its looks and out; and one lost.
    let lone_at = on(runner.world(), x - 40, y);
    let lone = stake(runner.world_mut(), OURS, lone_at);
    let world = runner.world_mut();
    let scout = unit(world, OURS, lone, UnitKind::Scout, lone_at);
    let lost = unit(world, OURS, lone, UnitKind::Scout, lone_at);
    for _ in 0..A_DECISION {
        put(&mut runner, scout, lone_at);
        put(&mut runner, lost, lone_at);
        held(&mut runner, (raider, near), 1, &mut Vec::new());
    }
    let out = on(runner.world(), x, y - 70);
    for _ in 0..A_DECISION {
        put(&mut runner, scout, out);
        held(&mut runner, (raider, near), 1, &mut Vec::new());
    }
    kill(&mut runner, lost);
    held(&mut runner, (raider, near), 5, &mut Vec::new());
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    assert!(
        save.sighting_unconfirmed
            .iter()
            .any(|(_, trusted)| trusted.is_some()),
        "a trusted look beside a doubtful one"
    );
    assert!(save.last_reports.iter().any(|row| row.6), "a lost unit");
    assert!(
        save.last_reports
            .iter()
            .any(|row| !row.6 && row.4 < save.tick),
        "a unit out"
    );
    assert!(
        save.beacon_reported_at
            .iter()
            .any(|at| *at != 0 && *at < save.tick),
        "a Stake out of touch"
    );
    (runner, save)
}

/// A change to a save.
type Change = fn(&mut Snapshot);

/// The new columns are saved and hashed (AGENTS.md section 4.8): a match
/// resumed from its save holds the same state and plays on to the same chain;
/// and each column moves the hash.
#[test]
fn the_word_and_the_last_reports_round_trip_and_are_hashed() {
    let (mut runner, save) = a_full_save();
    let mut back = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
    let hash = runner.world().state_hash();
    assert_eq!(back.world().state_hash(), hash);
    assert_eq!(
        Snapshot::capture(back.world()).expect("between ticks"),
        save,
        "saved again as it was"
    );
    let moved: [(&str, Change); 4] = [
        ("a seat's word", |s| {
            let row = s
                .sighting_unconfirmed
                .iter_mut()
                .find(|(_, trusted)| trusted.is_some())
                .expect("a trusted look");
            row.1 = None;
        }),
        ("a unit's last report", |s| {
            let row = s.last_reports.iter_mut().find(|row| row.6).expect("lost");
            row.5[0] += 1;
        }),
        ("when a unit left", |s| {
            let row = s
                .last_reports
                .iter_mut()
                .find(|row| row.3 > 0)
                .expect("one that left");
            row.3 -= 1;
        }),
        ("a Stake's last report", |s| {
            let at = s
                .beacon_reported_at
                .iter_mut()
                .find(|at| **at > 0)
                .expect("one reported");
            *at -= 1;
        }),
    ];
    for (what, change) in moved {
        let mut other = save.clone();
        change(&mut other);
        let other = resumed(&other).unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_ne!(other.world().state_hash(), hash, "{what} is hashed");
    }
    for _ in 0..60 {
        play(&mut runner, 1, &mut Vec::new());
        play(&mut back, 1, &mut Vec::new());
        assert_eq!(runner.world().state_hash(), back.world().state_hash());
    }
}

/// One change to a save, and which refusal it earns.
type Broken = (&'static str, Change, fn(&SnapshotError) -> bool);

fn ragged(error: &SnapshotError) -> bool {
    matches!(error, SnapshotError::Ragged(_))
}

fn range(error: &SnapshotError) -> bool {
    matches!(error, SnapshotError::OutOfRange(_))
}

/// Words no run writes.
const BROKEN_WORDS: [Broken; 6] = [
    (
        "a word of a sighting the save lacks",
        |s| s.sighting_unconfirmed.push((u32::MAX, None)),
        ragged,
    ),
    (
        "one sighting's word twice",
        |s| {
            let row = s.sighting_unconfirmed[0];
            s.sighting_unconfirmed.insert(0, row);
        },
        ragged,
    ),
    (
        "a trusted look no older than the one it stands beside",
        |s| {
            let row = trusted_of(s);
            row.1 = u32::MAX;
        },
        range,
    ),
    (
        "a trusted look told before it was seen",
        |s| {
            let row = trusted_of(s);
            row.2 = row.1 - 1;
        },
        range,
    ),
    (
        "a trusted look told after the save",
        |s| {
            let tick = s.tick;
            trusted_of(s).2 = tick + 1;
        },
        range,
    ),
    (
        "a group's word past its looks",
        |s| s.pictures.groups.unconfirmed.push((u32::MAX, None)),
        ragged,
    ),
];

/// Last reports no run writes, a Stake's and a unit's.
const BROKEN_REPORTS: [Broken; 10] = [
    (
        "a Stake column a row short",
        |s| {
            s.beacon_reported_at.pop();
        },
        ragged,
    ),
    (
        "a Stake's report after the save",
        |s| s.beacon_reported_at[0] = s.tick + 1,
        range,
    ),
    (
        "last reports out of order",
        |s| s.last_reports.reverse(),
        ragged,
    ),
    (
        "a last report of an absent seat",
        |s| {
            let row = s.last_reports.iter_mut().find(|row| row.6).expect("lost");
            row.1 = 9;
        },
        range,
    ),
    (
        "a last report of the wrong seat",
        |s| s.last_reports[0].1 ^= 1,
        range,
    ),
    (
        "a commander's last report",
        |s| s.last_reports[0].2 = UnitKind::Commander.id(),
        range,
    ),
    (
        "a unit that reported before it left",
        |s| {
            let row = s
                .last_reports
                .iter_mut()
                .find(|row| row.4 > 0)
                .expect("one that reported");
            row.3 = row.4;
            row.4 -= 1;
        },
        range,
    ),
    (
        "a last report after the save",
        |s| s.last_reports[0].4 = s.tick + 1,
        range,
    ),
    (
        "a unit alive marked lost",
        |s| {
            let row = s.last_reports.iter_mut().find(|row| !row.6).expect("alive");
            row.6 = true;
        },
        range,
    ),
    (
        "more lost units than a seat's room",
        |s| {
            let row = *s.last_reports.iter().find(|row| row.6).expect("lost");
            let next = s.last_reports.last().expect("a row").0 + 1_000;
            s.last_reports
                .extend((0..5_000).map(|more| (next + more, row.1, row.2, 0, 0, row.5, true)));
        },
        |error| matches!(error, SnapshotError::OverReportRoom { seat: 0, .. }),
    ),
];

/// Must-trip: a save no run wrote is refused, column by column, with the typed
/// refusal, before any of it is used.
#[test]
fn a_restore_refuses_words_and_last_reports_no_run_writes() {
    let (runner, save) = a_full_save();
    let restore = |save: &Snapshot| {
        let mut fresh = world(LONG);
        save.restore_into(&mut fresh)
    };
    assert_eq!(restore(&save), Ok(()), "the save as written restores");
    for (what, change, refused) in BROKEN_WORDS.into_iter().chain(BROKEN_REPORTS) {
        let mut broken = save.clone();
        change(&mut broken);
        let error = restore(&broken).expect_err(what);
        assert!(refused(&error), "{what}: {error}");
    }
    let room = runner.world().last_reports().lost_room();
    assert!(room > 0, "a seat has room for its losses");
}

/// The first trusted look kept beside an unconfirmed sighting.
fn trusted_of(save: &mut Snapshot) -> &mut ([i32; 3], u32, u32) {
    save.sighting_unconfirmed
        .iter_mut()
        .find_map(|(_, trusted)| trusted.as_mut())
        .expect("a trusted look")
}
