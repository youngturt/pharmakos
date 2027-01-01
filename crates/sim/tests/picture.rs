// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a report says and when it was made (M7's `sense1b2`;
//! `docs/design/sensing.md`, sections 3.2, 3.3 and 7): whether a look is
//! confirmed and the trusted look kept beside one that is not; when a unit
//! left, its last report and a Stake's; how long a homecoming line's look was
//! carried; and that an order brings its Stake what it names. And the news a
//! machine carries beside its looks (M7's `sense1b3`; sections 6 and 7).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::attack::Aim;
use pharmakos_sim::events::{Event, EventKind, NewsLine, SightingLine};
use pharmakos_sim::holdfast::{Grade, Press};
use pharmakos_sim::interpreter::Plan;
use pharmakos_sim::knowledge::{AssetId, Position};
use pharmakos_sim::mandate::TargetBlocked;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Money};
use pharmakos_sim::news::{News, NewsKind};
use pharmakos_sim::picture::{Glimpse, Look, Medium, Word};
use pharmakos_sim::reports::{FallenStake, LastReport};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::sight::Target;
use pharmakos_sim::site::{BuildSettings, Terraform};
use pharmakos_sim::snapshot::{
    FallenStakeRow, LastReportRow, Snapshot, SnapshotError, UnconfirmedRow,
};
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind,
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
/// A game tick, in game milliseconds.
const TICK_MS: u32 = 50;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

/// A world of Pushes `segment_ms` long.
fn world(segment_ms: i32) -> World {
    world_of(2, segment_ms)
}

/// [`world`] for `seats` seats.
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
    strike(runner, DamageTarget::Unit(unit));
}

/// Seat 1 brings `target` down on the next tick.
fn strike(runner: &mut Runner, target: DamageTarget) {
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target,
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

/// Set `edits` in the ground, over as many ticks as the edit queue asks.
fn set_voxels(runner: &mut Runner, edits: &[([i32; 3], Material)]) {
    let mut left = edits;
    while let Some((&(at, material), rest)) = left.split_first() {
        match runner.world_mut().request_voxel_edit(VoxelEdit::Set {
            at,
            material,
            by: None,
        }) {
            Ok(()) => left = rest,
            Err(FileRefused::QueueFull { .. }) => play(runner, 1, &mut Vec::new()),
            Err(error) => panic!("an edit at {at:?}: {error:?}"),
        }
    }
    play(runner, 1, &mut Vec::new());
}

/// The voxels of a ridge across [`Field`]'s levelled ground at column `x`, of
/// `material`: taller than any eye there, so nothing on one side of it sees
/// what stands on the other.
fn ridge(
    runner: &Runner,
    x: i32,
    y: i32,
    base: i32,
    material: Material,
) -> Vec<([i32; 3], Material)> {
    assert!(
        runner.world().voxels().top_solid_z(x, y).is_some(),
        "on the map"
    );
    ((y - 1)..=(y + 1))
        .flat_map(|row| ((base + 1)..=(base + 10)).map(move |z| ([x, row, z], material)))
        .collect()
}

/// Raise a ridge across the levelled ground at column `x` ([`ridge`]).
fn raise_ridge(runner: &mut Runner, x: i32, y: i32) {
    let base = runner.world().voxels().top_solid_z(x, y).expect("ground");
    let stone = ridge(runner, x, y, base, Material::STONE);
    set_voxels(runner, &stone);
}

/// Take the ridge at column `x` down again.
fn level_ridge(runner: &mut Runner, x: i32, y: i32) {
    let base = runner.world().voxels().top_solid_z(x, y).expect("ground") - 10;
    let air = ridge(runner, x, y, base, Material::AIR);
    set_voxels(runner, &air);
}

/// Where seat 0's sensors that have a unit at `at` in sight stand.
fn seers_of_a_unit(world: &World, at: [Fx; 3]) -> Vec<[Fx; 3]> {
    let target = pharmakos_sim::sight::Target::of_sighting(
        world.rules(),
        pharmakos_sim::knowledge::AssetKind::Unit.id(),
        pharmakos_sim::tables::NO_BLUEPRINT,
        at,
    )
    .expect("a unit");
    let mut seers = Vec::new();
    let mut walk = 0;
    while let Some((sensor, next)) = world.sensor_at(walk) {
        if sensor.seat == OURS && world.sensor_sees(&sensor, target) {
            seers.push(sensor.centre);
        }
        walk = next;
    }
    seers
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

/// Bring the ground of `columns` to `level`.
fn level_ground(runner: &mut Runner, columns: impl Iterator<Item = [i32; 2]>, level: i32) {
    let mut edits = Vec::new();
    for [x, y] in columns {
        let top = runner.world().voxels().top_solid_z(x, y).expect("ground");
        edits.extend(((top + 1)..=level).map(|z| ([x, y, z], Material::STONE)));
        edits.extend(((level + 1)..=top).map(|z| ([x, y, z], Material::AIR)));
    }
    set_voxels(runner, &edits);
}

/// [`Field`], cabled to the core when `cabled`, and vouched when `vouched`.
fn a_post(cabled: bool, vouched: bool) -> Field {
    let world = world(LONG);
    let [x, y] = field(&world);
    let level = world.voxels().top_solid_z(x, y).expect("ground");
    let mut runner = pushing(world);
    let strip =
        ((x - 44)..=(x + 6)).flat_map(|column| ((y - 1)..=(y + 1)).map(move |r| [column, r]));
    level_ground(&mut runner, strip, level);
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

/// Ruled (item 337 (2)): what a Stake's guns see carries its word too. A Sentry
/// of a raw post sees a raider past the post's own sphere, and the seat is told
/// of it unconfirmed; the same gun's look is confirmed once the post is
/// vouched.
#[test]
fn a_look_from_a_raw_stakes_gun_is_unconfirmed() {
    for vouched in [false, true] {
        let Field {
            mut runner,
            post,
            raider,
            middle: [x, y],
        } = a_post(true, vouched);
        // The cable read whole before the raider is in sight.
        let away = on(runner.world(), x, y + 70);
        held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
        let (gun_at, far) = (on(runner.world(), x - 18, y), on(runner.world(), x - 30, y));
        runner
            .world_mut()
            .raise_structure(OURS, post, StructureKind::Sentry, gun_at)
            .expect("a gun");
        held(&mut runner, (raider, far), A_DECISION, &mut Vec::new());
        assert_eq!(
            seers_of_a_unit(runner.world(), far),
            [gun_at],
            "the gun alone has it in sight"
        );
        let look = told(runner.world(), asset_of(raider)).expect("the seat is told");
        assert_eq!(look.is_unconfirmed(), !vouched);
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
    assert_eq!(
        look.word,
        Word::Unconfirmed {
            trusted: None,
            medium: Medium::Told,
        }
    );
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
            }),
            medium: Medium::Told,
        },
        "the trusted one stands beside it"
    );

    let mut runner = with_doubt(&runner, post, false);
    held(&mut runner, (raider, nearer), A_DECISION, &mut Vec::new());
    let look = told(runner.world(), asset_of(raider)).expect("told");
    assert_eq!(look.word, Word::Confirmed, "trusted again");
}

/// How old a look of a unit is when a machine that sees its place empty strikes
/// it off, `sensing.unit_strike_off_ms` in ticks: the owner's minute.
const A_MINUTE: u32 = 1_200;

/// A raider seen for sure at one place, then by a post in doubt at another,
/// and gone from both; then ridges, so the post sees neither place. `fields`
/// puts a machine of the post's down with only the doubtful place in sight, or
/// only the trusted one, and holds it there: of the row's two looks the one
/// whose place it sees empty is struck, and the other stands.
fn strikes_only_what_it_sees(fields: impl Fn(&mut Runner, BeaconId, [i32; 2], bool)) {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(true, true);
    let asset = asset_of(raider);
    let (sure_at, raw_at) = (on(runner.world(), x - 20, y), on(runner.world(), x + 4, y));
    held(&mut runner, (raider, sure_at), A_DECISION, &mut Vec::new());
    let sure = told(runner.world(), asset).expect("told");
    assert_eq!((sure.word, sure.at), (Word::Confirmed, sure_at));
    let mut runner = with_doubt(&runner, post, true);
    held(&mut runner, (raider, raw_at), A_DECISION, &mut Vec::new());
    let both = told(runner.world(), asset).expect("told");
    assert_eq!(both.at, raw_at);
    assert_eq!(both.trusted(), Some(sure.glimpse()));
    let away = on(runner.world(), x, y + 70);
    put(&mut runner, raider, away);
    raise_ridge(&mut runner, x - 10, y);
    raise_ridge(&mut runner, x + 2, y);
    for place in [sure_at, raw_at] {
        assert!(
            seers_of_a_unit(runner.world(), place).is_empty(),
            "the recipe: nothing of the seat's sees either place"
        );
    }
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    for sees_the_doubtful in [true, false] {
        let mut runner = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
        fields(&mut runner, post, [x, y], sees_the_doubtful);
        for (place, seen) in [(raw_at, sees_the_doubtful), (sure_at, !sees_the_doubtful)] {
            assert_eq!(!seers_of_a_unit(runner.world(), place).is_empty(), seen);
        }
        let left = told(runner.world(), asset);
        if sees_the_doubtful {
            assert_eq!(left, Some(sure), "the trusted look is the row again");
        } else {
            assert_eq!(
                left,
                Some(Look {
                    word: Word::Unconfirmed {
                        trusted: None,
                        medium: Medium::Told,
                    },
                    ..both
                }),
                "the doubtful look stands alone"
            );
        }
    }
}

/// Decided (section 3.3, "Seen gone"): of a row's two looks each is struck off
/// by its own place: a scout with only the doubtful place in sight strikes that
/// look, and the trusted one is the row again; one with only the trusted place
/// in sight strikes that one, and the doubtful look stands.
#[test]
fn a_scout_strikes_only_the_look_whose_place_it_sees_empty() {
    strikes_only_what_it_sees(|runner, post, [x, y], sees_the_doubtful| {
        let stand = if sees_the_doubtful { x + 10 } else { x - 26 };
        let by = on(runner.world(), stand, y);
        let scout = unit(runner.world_mut(), OURS, post, UnitKind::Scout, by);
        held(runner, (scout, by), A_MINUTE + A_DECISION, &mut Vec::new());
    });
}

/// Ruled (item 351 (6)): any machine strikes, and a gun as a scout does: only
/// the look whose place it sees empty.
#[test]
fn a_strike_ends_only_the_look_whose_place_was_seen_empty() {
    strikes_only_what_it_sees(|runner, post, [x, y], sees_the_doubtful| {
        let stand = if sees_the_doubtful { x + 6 } else { x - 28 };
        let by = on(runner.world(), stand, y);
        runner
            .world_mut()
            .raise_structure(OURS, post, StructureKind::Sentry, by)
            .expect("a gun");
        play(runner, A_MINUTE + A_DECISION, &mut Vec::new());
    });
}

/// Ruled (item 351 (6)): any machine that sees an old contact's place empty
/// strikes it off, a Stake at once. A raider in the field beside an enemy
/// Stake that falls strikes it off its own list on the next decision.
#[test]
fn a_raider_strikes_off_a_stake_it_sees_gone_at_once() {
    let Field {
        mut runner,
        post,
        raider: theirs,
        middle: [x, y],
    } = a_post(false, true);
    let aside = on(runner.world(), x, y + 70);
    put(&mut runner, theirs, aside);
    let at = on(runner.world(), x - 40, y);
    let enemy = stake(runner.world_mut(), THEIRS, at);
    let asset = AssetId::of_beacon(enemy).expect("an id").raw();
    let by = on(runner.world(), x - 34, y);
    let ours = unit(runner.world_mut(), OURS, post, UnitKind::Raider, by);
    held(&mut runner, (ours, by), A_DECISION, &mut Vec::new());
    let (place, seen) = runner.world().unit_knows(ours, asset).expect("it sees it");
    assert_eq!(place, at);
    strike(&mut runner, DamageTarget::Beacon(enemy));
    held(&mut runner, (ours, by), A_DECISION, &mut Vec::new());
    assert!(now(&runner) - seen < A_MINUTE, "long before a minute");
    assert_eq!(runner.world().unit_knows(ours, asset), None);
}

/// Ruled (item 351 (6)): a unit is struck off only once its last look is a
/// minute old, so one that has just stepped out of sight stays on the map; and
/// a gun strikes as any machine does.
#[test]
fn a_gun_strikes_off_a_unit_only_after_a_minute() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(true, true);
    let away = on(runner.world(), x, y + 70);
    held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
    let (gun_at, far) = (on(runner.world(), x - 18, y), on(runner.world(), x - 30, y));
    runner
        .world_mut()
        .raise_structure(OURS, post, StructureKind::Sentry, gun_at)
        .expect("a gun");
    held(&mut runner, (raider, far), A_DECISION, &mut Vec::new());
    assert_eq!(
        seers_of_a_unit(runner.world(), far),
        [gun_at],
        "the gun alone has the place in sight"
    );
    let asset = asset_of(raider);
    let look = told(runner.world(), asset).expect("the seat is told");
    assert_eq!(look.at, far);
    let left = look.seen + A_MINUTE - 1 - now(&runner);
    held(&mut runner, (raider, away), left, &mut Vec::new());
    assert_eq!(
        told(runner.world(), asset),
        Some(look),
        "a tick short of a minute, it stands with its age"
    );
    held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
    assert_eq!(told(runner.world(), asset), None, "and then it is struck");
}

/// Decided: a ruin is nobody's, so a gun seen brought down is gone though its
/// ruin lies where it stood, and leaves the seat's table at once (closes what
/// items 343 (8), 349 (3) and 350 (4) left).
#[test]
fn a_gun_seen_ruined_leaves_the_table() {
    let Field {
        mut runner,
        raider,
        middle: [x, y],
        ..
    } = a_post(true, true);
    let away = on(runner.world(), x, y + 70);
    let far = on(runner.world(), x, y + 60);
    let home = stake(runner.world_mut(), THEIRS, far);
    let at = on(runner.world(), x - 20, y);
    let gun = runner
        .world_mut()
        .raise_structure(THEIRS, home, StructureKind::Mortar, at)
        .expect("a gun");
    let asset = AssetId::of_structure(gun).expect("an id").raw();
    held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
    let seen = told(runner.world(), asset).expect("the seat is told").seen;
    strike(&mut runner, DamageTarget::Beacon(home));
    held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
    let structures = runner.world().structures();
    let row = structures.row_of(gun).expect("its ruin lies there").index();
    assert_eq!(structures.positions()[row], at);
    assert_eq!(structures.seats()[row], SeatId::NEUTRAL.raw(), "a ruin");
    assert!(structures.hit_points()[row].is_alive(), "and it stands");
    assert!(now(&runner) - seen < A_MINUTE, "long before a minute");
    assert_eq!(told(runner.world(), asset), None);
}

/// Decided: a building raised in a fallen one's place is a contact of its own,
/// and does not keep the old one on the table.
#[test]
fn a_building_whose_place_another_took_leaves_the_table() {
    let Field {
        mut runner,
        raider,
        middle: [x, y],
        ..
    } = a_post(true, true);
    let away = on(runner.world(), x, y + 70);
    let home = core(runner.world(), THEIRS);
    let at = on(runner.world(), x - 20, y);
    let raise = |runner: &mut Runner| {
        let gun = runner
            .world_mut()
            .raise_structure(THEIRS, home, StructureKind::Mortar, at)
            .expect("a gun");
        (gun, AssetId::of_structure(gun).expect("an id").raw())
    };
    let (gun, first) = raise(&mut runner);
    held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
    assert!(told(runner.world(), first).is_some(), "the seat is told");
    strike(&mut runner, DamageTarget::Structure(gun));
    held(&mut runner, (raider, away), 1, &mut Vec::new());
    let (_, second) = raise(&mut runner);
    held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
    assert_eq!(told(runner.world(), first), None);
    let look = told(runner.world(), second).expect("the new one is told");
    assert_eq!(look.at, at);
}

/// Item 351 (and 353): what a machine cannot see it says nothing of. An enemy
/// gun falls behind a ridge, inside the post's sphere: its look stands for
/// longer than a minute, and is struck once the ridge is down.
#[test]
fn a_place_hidden_by_a_ridge_strikes_nothing() {
    let Field {
        mut runner,
        raider,
        middle: [x, y],
        ..
    } = a_post(true, true);
    let away = on(runner.world(), x, y + 70);
    let home = core(runner.world(), THEIRS);
    let (gun_at, unit_at) = (on(runner.world(), x - 20, y), on(runner.world(), x - 16, y));
    let gun = runner
        .world_mut()
        .raise_structure(THEIRS, home, StructureKind::Mortar, gun_at)
        .expect("a gun");
    let contacts = [
        AssetId::of_structure(gun).expect("an id").raw(),
        asset_of(raider),
    ];
    held(&mut runner, (raider, unit_at), A_DECISION, &mut Vec::new());
    raise_ridge(&mut runner, x - 10, y);
    let looks = contacts.map(|asset| told(runner.world(), asset).expect("told"));
    put(&mut runner, raider, away);
    strike(&mut runner, DamageTarget::Structure(gun));
    held(
        &mut runner,
        (raider, away),
        A_MINUTE + A_DECISION,
        &mut Vec::new(),
    );
    assert_eq!(
        contacts.map(|asset| told(runner.world(), asset)),
        looks.map(Some),
        "nothing sees either place"
    );
    level_ridge(&mut runner, x - 10, y);
    held(&mut runner, (raider, away), A_DECISION, &mut Vec::new());
    assert_eq!(
        contacts.map(|asset| told(runner.world(), asset)),
        [None, None],
        "and with the ridge down both are struck"
    );
}

/// Ruled (section 3.2): news travels on foot, and "it is gone" is news. A
/// scout that sees an enemy Stake gone strikes it off its own list; its group
/// holds the Stake until the scout is home.
#[test]
fn a_scouts_strike_reaches_its_group_only_when_it_is_home() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(false, true);
    let away = on(runner.world(), x, y + 70);
    put(&mut runner, raider, away);
    // Past the post's sphere (24) and its reach (30).
    let at = on(runner.world(), x - 44, y);
    let enemy = stake(runner.world_mut(), THEIRS, at);
    let asset = AssetId::of_beacon(enemy).expect("an id").raw();
    let (out, home) = (on(runner.world(), x - 36, y), on(runner.world(), x, y));
    let scout = unit(runner.world_mut(), OURS, post, UnitKind::Scout, out);
    held(&mut runner, (scout, out), A_DECISION, &mut Vec::new());
    held(&mut runner, (scout, home), A_DECISION, &mut Vec::new());
    let look = runner.world().picture_holds(post, asset);
    assert_eq!(look.map(|(place, _)| place), Some(at), "brought home");
    held(&mut runner, (scout, out), A_DECISION, &mut Vec::new());
    strike(&mut runner, DamageTarget::Beacon(enemy));
    held(&mut runner, (scout, out), A_DECISION, &mut Vec::new());
    assert_eq!(runner.world().unit_knows(scout, asset), None, "it saw it");
    assert_eq!(
        runner.world().picture_holds(post, asset),
        look,
        "and its group has not heard"
    );
    held(&mut runner, (scout, home), A_DECISION, &mut Vec::new());
    assert_eq!(runner.world().picture_holds(post, asset), None, "told");
}

/// Decided (section 3.3, "Seen gone"): a place seen empty says nothing of where
/// else a unit was seen since. A raider of ours strikes an enemy unit off the
/// place it saw it at a minute before; its post, which saw the unit elsewhere
/// seconds ago, keeps that look when the raider comes home.
#[test]
fn an_old_places_strike_leaves_a_newer_look_of_another_place() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(false, true);
    let asset = asset_of(raider);
    let away = on(runner.world(), x, y + 70);
    // Past the post's sphere, and inside it but past our raider's sight.
    let (old, new) = (on(runner.world(), x - 44, y), on(runner.world(), x + 5, y));
    let (out, home) = (on(runner.world(), x - 38, y), on(runner.world(), x, y));
    let ours = unit(runner.world_mut(), OURS, post, UnitKind::Raider, out);
    let both = |runner: &mut Runner, at: [Fx; 3], us: [Fx; 3], ticks: u32| {
        for _ in 0..ticks {
            put(runner, ours, us);
            held(runner, (raider, at), 1, &mut Vec::new());
        }
    };
    both(&mut runner, old, out, A_DECISION);
    let (place, seen) = runner.world().unit_knows(ours, asset).expect("seen");
    assert_eq!(place, old);
    let left = seen + A_MINUTE - 20 - now(&runner);
    both(&mut runner, away, out, left);
    both(&mut runner, new, out, A_DECISION);
    let fresh = runner.world().picture_holds(post, asset).expect("seen");
    assert_eq!(fresh.0, new, "by the post");
    assert_eq!(
        runner.world().unit_knows(ours, asset),
        Some((old, seen)),
        "and by it alone"
    );
    both(&mut runner, away, out, A_DECISION + 20);
    assert_eq!(runner.world().unit_knows(ours, asset), None, "struck");
    both(&mut runner, away, home, A_DECISION);
    assert!(now(&runner) - fresh.1 < A_MINUTE, "a look seconds old");
    assert_eq!(runner.world().picture_holds(post, asset), Some(fresh));
}

/// Decided (section 3.3): a Stake below Vouched renews only the unconfirmed
/// look of what it sees, and that a thing still stands where the trusted look
/// put it is nothing seen gone, however old that look: a scout's trusted looks
/// of an enemy gun and of a raider that has not moved both stay beside the raw
/// post's own.
#[test]
fn a_raw_stake_never_strikes_a_trusted_look_of_what_still_stands() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(true, false);
    let home = core(runner.world(), THEIRS);
    let (gun_at, unit_at) = (on(runner.world(), x - 20, y), on(runner.world(), x - 16, y));
    let gun = runner
        .world_mut()
        .raise_structure(THEIRS, home, StructureKind::Mortar, gun_at)
        .expect("a gun");
    let contacts = [
        AssetId::of_structure(gun).expect("an id").raw(),
        asset_of(raider),
    ];
    let by = on(runner.world(), x + 2, y);
    let scout = unit(runner.world_mut(), OURS, post, UnitKind::Scout, by);
    for _ in 0..A_DECISION {
        put(&mut runner, scout, by);
        held(&mut runner, (raider, unit_at), 1, &mut Vec::new());
    }
    let sure = contacts.map(|asset| told(runner.world(), asset).expect("told"));
    assert!(sure.iter().all(|look| look.word == Word::Confirmed));
    kill(&mut runner, scout);
    held(
        &mut runner,
        (raider, unit_at),
        A_MINUTE + A_DECISION,
        &mut Vec::new(),
    );
    assert!(runner.world().grade_in_force(post) < Some(Grade::Vouched));
    for (asset, sure) in contacts.into_iter().zip(sure) {
        let look = told(runner.world(), asset).expect("still told");
        assert!(look.seen > sure.seen + A_MINUTE, "renewed since");
        assert!(look.is_unconfirmed(), "on the raw post's word");
        let kept = look.trusted().expect("and the trusted look stands beside");
        assert!(kept.seen < look.seen - A_MINUTE, "older than a minute");
        assert_eq!(kept.at, look.at);
    }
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
    assert_eq!(
        seen.word,
        Word::Unconfirmed {
            trusted: None,
            medium: Medium::Told,
        }
    );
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
    assert_eq!(
        look.word,
        Word::Unconfirmed {
            trusted: None,
            medium: Medium::Told,
        }
    );
    assert!(look.told > look.seen, "told later than seen");
}

/// Decided (item 359 (1)): from the tick a unit leaves its seat's Stakes its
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

/// Decided (item 359 (1)): a unit's last report is the later of the tick it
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

/// Decided (item 359 (1)): a unit that falls away from every Stake that speaks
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

/// Decided (item 359 (1)): a Stake that falls was in touch on the tick it fell,
/// its sensors having told the seat during it: a unit there last reported on
/// that tick, and is out from the next.
#[test]
fn a_unit_at_a_stake_that_falls_reports_on_that_tick_and_is_out_from_the_next() {
    let Field {
        mut runner,
        post,
        middle: [x, y],
        ..
    } = a_post(true, true);
    let by = on(runner.world(), x, y);
    let scout = unit(runner.world_mut(), OURS, post, UnitKind::Scout, by);
    held(&mut runner, (scout, by), A_DECISION, &mut Vec::new());
    assert_eq!(last(runner.world(), scout).left, now(&runner), "in touch");
    strike(&mut runner, DamageTarget::Beacon(post));
    held(&mut runner, (scout, by), 1, &mut Vec::new());
    let fell = now(&runner);
    let standing = runner
        .world()
        .beacons()
        .row_of(post)
        .is_ok_and(|row| runner.world().beacons().hit_points()[row.index()].is_alive());
    assert!(!standing, "it fell on this tick");
    let kept = last(runner.world(), scout);
    assert_eq!((kept.left, kept.reported), (fell, fell));
    held(&mut runner, (scout, by), 5, &mut Vec::new());
    assert_eq!(last(runner.world(), scout), kept, "out from the next");
}

/// Decided: a seat out of the match has no last report, its units disbanded
/// where they stood, and a save taken then restores.
#[test]
fn an_eliminated_seat_has_no_last_reports() {
    let mut world = world_of(3, LONG);
    let gone = SeatId::new(2);
    let home = core(&world, gone);
    let at = at_stake(&world, home);
    let out = {
        let [x, y] = field(&world);
        on(&world, x, y)
    };
    for at in [at, out] {
        unit(&mut world, gone, home, UnitKind::Scout, at);
    }
    let of_it = |runner: &Runner| {
        let rows = runner.world().last_reports().rows();
        rows.iter().filter(|row| row.seat == gone.raw()).count()
    };
    let post = stake(&mut world, gone, out);
    let mut runner = pushing(world);
    play(&mut runner, 3, &mut Vec::new());
    strike(&mut runner, DamageTarget::Beacon(post));
    play(&mut runner, 1, &mut Vec::new());
    assert!(of_it(&runner) >= 2, "each has one");
    assert!(runner.world().fallen_stakes().of(post).is_some());
    strike(&mut runner, DamageTarget::Beacon(home));
    play(&mut runner, 1, &mut Vec::new());
    assert!(!runner.world().seats().is_alive(2), "out of the match");
    assert_eq!(of_it(&runner), 0);
    assert_eq!(runner.world().fallen_stakes().rows(), []);
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    let mut fresh = world_of(3, LONG);
    assert_eq!(save.restore_into(&mut fresh), Ok(()));
}

/// Decided (item 359 (1)): a Stake's last report is every tick its group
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

/// Ruled (item 362 (8)): a Stake that falls while its group does not speak for
/// the seat keeps its last report, where it stood and when, once its row is
/// gone, through the recap and the Lull, until the next Push opens. One that
/// falls in touch is told, and keeps none.
#[test]
fn a_stake_that_falls_cut_off_keeps_its_last_report() {
    for cabled in [false, true] {
        let mut world = world(10_000);
        let [x, y] = field(&world);
        let at = on(&world, x, y);
        let home = core(&world, OURS);
        let post = stake(&mut world, OURS, at);
        assert!(!cabled || world.lay_cable_directly(OURS, home, post));
        let mut runner = pushing(world);
        play(&mut runner, 30, &mut Vec::new());
        let reported = stake_reported(runner.world(), post);
        assert_eq!(reported == now(&runner), cabled, "in touch when cabled");
        strike(&mut runner, DamageTarget::Beacon(post));
        play(&mut runner, 30, &mut Vec::new());
        assert!(
            runner.world().beacons().row_of(post).is_err(),
            "its row is gone"
        );
        let kept = FallenStake {
            beacon: post.raw(),
            seat: OURS.raw(),
            reported,
            at,
        };
        let held = |runner: &Runner| runner.world().fallen_stakes().rows().to_vec();
        let expected = if cabled { Vec::new() } else { vec![kept] };
        assert_eq!(held(&runner), expected);
        while runner.step().expect("the tick runs").is_some() {}
        assert_eq!(held(&runner), expected, "in the recap");
        assert!(runner.end_recap().unwrap(), "the recap closes");
        assert_eq!(held(&runner), expected, "in the Lull");
        assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
        assert_eq!(held(&runner), [], "known fallen");
        assert_eq!(runner.world().fallen_stakes_refused(), 0);
    }
}

/// Decided: a seat keeps as many fallen Stakes' reports as its share of the
/// beacon table. It may raise and lose more in one Push, and the one past its
/// room keeps none, counted.
#[test]
fn a_fallen_stake_past_its_seats_room_is_refused_and_counted() {
    let mut runner = pushing(world(LONG));
    let [x, y] = field(runner.world());
    let room = runner.world().fallen_stakes().per_seat();
    assert!(room > 1);
    let raised: Vec<BeaconId> = (0..=room)
        .map(|_| {
            let at = on(runner.world(), x, y);
            let post = stake(runner.world_mut(), OURS, at);
            play(&mut runner, 2, &mut Vec::new());
            strike(&mut runner, DamageTarget::Beacon(post));
            play(&mut runner, 3, &mut Vec::new());
            post
        })
        .collect();
    let (last, first) = raised.split_last().expect("some");
    let fallen = runner.world().fallen_stakes();
    assert!(first.iter().all(|post| fallen.of(*post).is_some()));
    assert_eq!(fallen.of(*last), None, "past the room");
    assert_eq!(runner.world().fallen_stakes_refused(), 1);
}

/// Decided: a Stake its own seat recycles, out of touch as it is, leaves no
/// last report: the seat's commander took it down by hand.
#[test]
fn a_stake_its_seat_recycles_leaves_no_last_report() {
    let mut world = world(LONG);
    let [x, y] = field(&world);
    let at = on(&world, x, y);
    let post = stake(&mut world, OURS, at);
    let commander = world.commander_of(OURS).expect("a commander");
    assert!(world.place_unit_directly(commander, on(&world, x - 2, y)));
    let text = r#"{"schema_version":{"major":1},"meta":{"title":"t","author_kind":"HUMAN"},
        "kind":"PLAYBOOK","declarative":{"route":[{"label":"r","interface":{
        "beacon":{"beacon_id":"b_01"},"rows":[{"recycle":{}}]}}]},
        "fallback":{"hold":{"at":{"beacon_anchor":{"safest":{}}}}}}"#;
    let playbook = pharmakos_proto::json::decode(text).expect("a playbook");
    let plan = Plan::compile(&playbook, &rules()).expect("it compiles");
    let mut runner = Runner::new(world).expect("a runner");
    runner.seal_playbook(OURS, plan).expect("a Lull takes it");
    runner.begin_push().expect("the Push begins");
    let mut reported = None;
    for _ in 0..1_200 {
        play(&mut runner, 1, &mut Vec::new());
        let beacons = runner.world().beacons();
        let Ok(row) = beacons.row_of(post) else {
            break;
        };
        reported = Some((beacons.reported_at()[row.index()], now(&runner)));
    }
    assert!(runner.world().beacons().row_of(post).is_err(), "it went");
    let (reported, before) = reported.expect("it stood");
    assert!(reported < before, "it was cut off");
    assert!(runner.world().fallen_stakes().rows().is_empty());
}

/// A match with a cut-off Stake fallen in this Push, its save and that row.
/// A Stake the seat cabled to its core, two rows after it, fell in touch and
/// left none.
fn a_fallen_stake_saved() -> (Runner, Snapshot) {
    let Field {
        mut runner, post, ..
    } = a_post(false, false);
    let home = core(runner.world(), OURS);
    let [x, y, _] = runner.world().beacons().positions()[row_of(runner.world(), home)];
    let at = on(runner.world(), x.floor_voxels() - 12, y.floor_voxels());
    let told = stake(runner.world_mut(), OURS, at);
    assert_eq!(told.raw(), post.raw() + 2);
    assert!(runner.world_mut().lay_cable_directly(OURS, home, told));
    play(&mut runner, 5, &mut Vec::new());
    assert_eq!(stake_reported(runner.world(), told), now(&runner));
    for fallen in [post, told] {
        strike(&mut runner, DamageTarget::Beacon(fallen));
    }
    play(&mut runner, 5, &mut Vec::new());
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    assert_eq!(save.fallen_stakes.len(), 1);
    (runner, save)
}

/// The fallen Stakes' last reports are saved and hashed (AGENTS.md section
/// 4.8), and a save no run wrote is refused with the typed refusal.
#[test]
fn a_fallen_stakes_report_round_trips_is_hashed_and_refused_when_malformed() {
    let (mut runner, save) = a_fallen_stake_saved();
    let mut back = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
    let hash = runner.world().state_hash();
    assert_eq!(back.world().state_hash(), hash);
    assert_eq!(
        Snapshot::capture(back.world()).expect("between ticks"),
        save
    );
    let moved: [(&str, MoveFallen); 4] = [
        ("which Stake", |row| row.0 += 2),
        ("whose", |row| row.1 = THEIRS.raw()),
        ("when", |row| row.2 -= 1),
        ("where", |row| row.3[2] += 1),
    ];
    for (what, change) in moved {
        let mut other = save.clone();
        change(&mut other.fallen_stakes[0]);
        let other = resumed(&other).unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_ne!(other.world().state_hash(), hash, "{what} is hashed");
    }
    let mut none = save.clone();
    none.fallen_stakes.clear();
    let none = resumed(&none).unwrap_or_else(|error| panic!("{error}"));
    assert_ne!(none.world().state_hash(), hash, "that there is one");

    for (what, change, refused) in BROKEN_FALLEN {
        let mut broken = save.clone();
        change(&mut broken);
        let error = broken.restore_into(&mut world(LONG)).expect_err(what);
        assert!(refused(&error), "{what}: {error}");
    }
    for _ in 0..60 {
        play(&mut runner, 1, &mut Vec::new());
        play(&mut back, 1, &mut Vec::new());
        assert_eq!(runner.world().state_hash(), back.world().state_hash());
    }
}

/// One change to a fallen Stake's row.
type MoveFallen = fn(&mut FallenStakeRow);

/// Fallen Stakes' last reports no run writes.
const BROKEN_FALLEN: [Broken; 8] = [
    (
        "one Stake twice",
        |s| s.fallen_stakes.push(s.fallen_stakes[0]),
        ragged,
    ),
    (
        "a Stake that stands",
        |s| s.fallen_stakes[0].0 = s.beacon_id[0],
        range,
    ),
    (
        "an id no Stake has",
        |s| s.fallen_stakes[0].0 = u32::MAX,
        range,
    ),
    (
        "a Stake its row never held",
        |s| s.fallen_stakes[0].0 += 1 << 12,
        range,
    ),
    (
        "a row no Stake ever took",
        |s| s.fallen_stakes[0].0 = u32::try_from(s.beacon_id.len()).expect("a row"),
        range,
    ),
    ("an absent seat", |s| s.fallen_stakes[0].1 = 9, range),
    (
        "a report no earlier than the save",
        |s| s.fallen_stakes[0].2 = s.tick,
        range,
    ),
    (
        "more than a seat's room",
        |s| {
            // Its row given sixty times over since.
            let row = s.fallen_stakes[0];
            let held = s.beacon_id.iter_mut().find(|id| **id == row.0);
            *held.expect("its row") += 60 << 12;
            s.fallen_stakes = (0..60)
                .map(|issue| (row.0 + (issue << 12), row.1, row.2, row.3))
                .collect();
        },
        |error| matches!(error, SnapshotError::OverFallenRoom { seat: 0, .. }),
    ),
];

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
    // raider; once the raider is gone from every eye, a scout of its own handed
    // the post's looks and out; and one lost.
    let lone_at = on(runner.world(), x - 40, y);
    let lone = stake(runner.world_mut(), OURS, lone_at);
    held(&mut runner, (raider, near), A_DECISION, &mut Vec::new());
    let near = on(runner.world(), x, y + 70);
    put(&mut runner, raider, near);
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
        save.sighting_unconfirmed.iter().any(|row| row.1 == 1),
        "a trusted look beside a doubtful one"
    );
    for (whose, blocks) in [
        ("a group's", &save.pictures.groups),
        ("a unit's", &save.pictures.units),
    ] {
        assert!(!blocks.unconfirmed.is_empty(), "{whose} doubtful look");
    }
    assert!(
        save.last_reports.iter().any(|row| row.6 == 1),
        "a lost unit"
    );
    assert!(
        save.last_reports
            .iter()
            .any(|row| row.6 == 0 && row.4 < save.tick),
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
    let moved: [(&str, Change); 6] = [
        ("a seat's word", |s| {
            let row = trusted_of(s);
            *row = (row.0, 0, [0; 3], 0, 0);
        }),
        ("a group's word", |s| {
            s.pictures.groups.unconfirmed.pop().expect("a word");
        }),
        ("a unit's word", |s| {
            s.pictures.units.unconfirmed.pop().expect("a word");
        }),
        ("a unit's last report", |s| {
            let row = lost_of(s);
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
const BROKEN_WORDS: [Broken; 10] = [
    (
        "a word of a sighting the save lacks",
        |s| {
            s.sighting_unconfirmed.push((u32::MAX, 0, [0; 3], 0, 0));
        },
        ragged,
    ),
    (
        "a word whose flag is no flag",
        |s| trusted_of(s).1 = 4,
        ragged,
    ),
    (
        "a word by radio that keeps no trusted look and holds one",
        |s| trusted_of(s).1 = 2,
        range,
    ),
    (
        "a word that keeps no trusted look and holds one",
        |s| trusted_of(s).1 = 0,
        range,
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
            trusted_of(s).3 = u32::MAX;
        },
        range,
    ),
    (
        "a trusted look told before it was seen",
        |s| {
            let row = trusted_of(s);
            row.4 = row.3 - 1;
        },
        range,
    ),
    (
        "a trusted look told after the save",
        |s| {
            let tick = s.tick;
            trusted_of(s).4 = tick + 1;
        },
        range,
    ),
    (
        "a group's word past its looks",
        |s| {
            let word = (u32::MAX, 0, [0; 3], 0, 0);
            s.pictures.groups.unconfirmed.push(word);
        },
        ragged,
    ),
    (
        "a unit's word past its looks",
        |s| {
            let word = (u32::MAX, 0, [0; 3], 0, 0);
            s.pictures.units.unconfirmed.push(word);
        },
        ragged,
    ),
];

/// One contact struck off seat 0's picture by a strike of `kinds`, its trusted
/// looks up to `trusted` and its unconfirmed ones up to `doubtful`, as the file
/// carries it.
fn struck(s: &mut Snapshot, kinds: u8, trusted: u32, doubtful: u32) {
    s.pictures.seat_struck = pharmakos_sim::snapshot::BlocksFile {
        key: vec![u32::from(OURS.raw())],
        looks: vec![0],
        struck: vec![1],
        struck_asset: vec![1],
        struck_tick: vec![trusted],
        struck_doubtful: vec![doubtful],
        struck_kinds: vec![kinds],
        struck_told: vec![(0, 0, 0)],
        ..pharmakos_sim::snapshot::BlocksFile::default()
    };
}

/// Strikes no run writes.
const BROKEN_STRIKES: [Broken; 7] = [
    ("a strike of nothing", |s| struck(s, 0, 0, 0), range),
    ("a strike of a third kind", |s| struck(s, 7, 5, 5), range),
    (
        "a tick of trusted looks it does not answer",
        |s| struck(s, 2, 5, 5),
        range,
    ),
    (
        "a tick of doubtful looks it does not answer",
        |s| struck(s, 1, 5, 5),
        range,
    ),
    (
        "a strike after the save",
        |s| {
            let tick = s.tick;
            struck(s, 3, 5, tick + 1);
        },
        range,
    ),
    (
        "a strike column a row short",
        |s| {
            struck(s, 3, 5, 5);
            s.pictures.seat_struck.struck_kinds.pop();
        },
        ragged,
    ),
    (
        "a told column a row short",
        |s| {
            struck(s, 3, 5, 5);
            s.pictures.seat_struck.struck_told.pop();
        },
        ragged,
    ),
];

/// Last reports no run writes, a Stake's and a unit's.
const BROKEN_REPORTS: [Broken; 15] = [
    (
        "a living unit with no last report",
        |s| {
            let at = s.last_reports.iter().position(|row| row.6 == 0);
            s.last_reports.remove(at.expect("alive"));
        },
        range,
    ),
    ("no last report at all", |s| s.last_reports.clear(), range),
    (
        "a last report of an id no unit has",
        |s| {
            let row = *lost_of(s);
            s.last_reports
                .push((u32::MAX, row.1, row.2, row.3, row.4, row.5, 1));
        },
        range,
    ),
    (
        "a last report whose flag is no flag",
        |s| lost_of(s).6 = 2,
        ragged,
    ),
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
            lost_of(s).1 = 9;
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
            let mut rows = s.last_reports.iter_mut();
            rows.find(|row| row.6 == 0).expect("alive").6 = 1;
        },
        range,
    ),
    (
        "a lost unit its row never held",
        |s| {
            let row = *lost_of(s);
            s.last_reports
                .push((row.0 + (1 << 12), row.1, row.2, 0, 0, row.5, 1));
        },
        range,
    ),
    (
        "more lost units than a seat's room",
        |s| {
            // Its row given four hundred times over since.
            let row = *lost_of(s);
            let held = s.unit_id.iter_mut().find(|id| **id == row.0);
            *held.expect("its row") += 400 << 12;
            s.last_reports
                .extend((1..=400).map(|more| (row.0 + (more << 12), row.1, row.2, 0, 0, row.5, 1)));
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
    let mut struck_off = save.clone();
    struck(&mut struck_off, 1, 5, 0);
    assert_eq!(restore(&struck_off), Ok(()), "one kind alone restores");
    for (what, change, refused) in BROKEN_WORDS
        .into_iter()
        .chain(BROKEN_STRIKES)
        .chain(BROKEN_REPORTS)
    {
        let mut broken = save.clone();
        change(&mut broken);
        let error = restore(&broken).expect_err(what);
        assert!(refused(&error), "{what}: {error}");
    }
    let room = runner.world().last_reports().lost_room();
    assert!(room > 0, "a seat has room for its losses");
}

/// The first unconfirmed sighting that keeps a trusted look.
fn trusted_of(save: &mut Snapshot) -> &mut UnconfirmedRow {
    let mut rows = save.sighting_unconfirmed.iter_mut();
    rows.find(|row| row.1 == 1).expect("a trusted look")
}

/// The first lost unit's last report.
fn lost_of(save: &mut Snapshot) -> &mut LastReportRow {
    let mut rows = save.last_reports.iter_mut();
    rows.find(|row| row.6 == 1).expect("lost")
}

/// The news of `kind` that `held` holds.
fn news_of(held: &[News], kind: NewsKind) -> Vec<News> {
    held.iter()
        .filter(|news| news.kind == kind)
        .copied()
        .collect()
}

/// The lines of `kind` told to seat 0.
fn lines(feed: &[Event], kind: EventKind) -> Vec<Event> {
    feed.iter()
        .filter(|event| event.kind == kind && event.seat == Some(OURS))
        .copied()
        .collect()
}

/// [`a_post`] with nothing joined to it and the enemy's raider out of its
/// sight, and a raider of its own struck down beside it.
fn a_loss_at_a_lone_post() -> (Field, UnitId, [Fx; 3]) {
    let mut post = a_post(false, true);
    let [x, y] = post.middle;
    let runner = &mut post.runner;
    let away = on(runner.world(), x, y + 70);
    put(runner, post.raider, away);
    let at = on(runner.world(), x - 4, y);
    let ours = unit(runner.world_mut(), OURS, post.post, UnitKind::Raider, at);
    held(runner, (ours, at), A_DECISION, &mut Vec::new());
    kill(runner, ours);
    play(runner, 2, &mut Vec::new());
    (post, ours, at)
}

/// Decided (`sensing.md`, section 7): what a cut-off group saw of its seat's
/// losses is told when a cable joins it, once, with how long it was carried.
#[test]
fn a_join_tells_what_a_cut_off_group_saw() {
    let (field, ours, at) = a_loss_at_a_lone_post();
    let Field {
        mut runner, post, ..
    } = field;
    let lost = news_of(runner.world().beacon_news(post), NewsKind::Lost);
    assert_eq!(lost.len(), 1);
    assert_eq!((lost[0].subject, lost[0].at), (asset_of(ours), at));
    let home = core(runner.world(), OURS);
    let mut feed = Vec::new();
    play(&mut runner, 100, &mut feed);
    assert!(
        news_of(runner.world().beacon_news(home), NewsKind::Lost).is_empty(),
        "the seat has not heard"
    );
    assert!(lines(&feed, EventKind::LossReported).is_empty());
    assert!(runner.world_mut().lay_cable_directly(OURS, home, post));
    play(&mut runner, 200, &mut feed);
    let told = lines(&feed, EventKind::LossReported);
    assert_eq!(told.len(), 1, "told once: {told:?}");
    assert_eq!(told[0].subject, AssetId::of_unit(ours).ok());
    assert_eq!(told[0].at.map(Position::to_array), Some(at));
    assert_eq!(told[0].told_at, None, "a join tells it at no one Stake");
    let line = NewsLine::of_value(told[0].value).expect("a line's value");
    assert_eq!(line.detail, u32::from(UnitKind::Raider.id()));
    assert_eq!(
        line.carried_ms,
        (told[0].tick.raw() - lost[0].seen) * TICK_MS
    );
}

/// What a machine knows of is what its own group's sensors, or its own, see
/// now; a unit is at a Stake while it stands in its reach; and a commander
/// stands by a whole group, where its Stakes are its own.
#[test]
fn a_machine_sees_by_its_own_group_and_a_commander_stands_by_one() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(false, true);
    play(&mut runner, 5, &mut Vec::new());
    let world = runner.world();
    let theirs = world.units().row_of(raider).expect("it stands");
    let place = pharmakos_sim::sight::Target::unit(
        world.rules(),
        UnitKind::Raider,
        world.units().positions()[theirs.index()],
    );
    let [gun, home] = [post, core(world, OURS)].map(|at| AssetId::of_beacon(at).expect("in range"));
    assert!(world.machine_sees(gun, place), "the post sees it");
    assert!(!world.machine_sees(home, place), "the core does not");
    assert_eq!(world.unit_stands_at(raider), None, "it is in the field");

    let commander = world.commander_of(OURS).expect("a commander");
    assert!(!world.commander_stands_by(OURS, post));
    // On the post's far side, out of the core's reach.
    let [cx, cy] = [0, 1].map(|axis| at_stake(world, core(world, OURS))[axis].floor_voxels());
    let by = on(
        world,
        x + 14 * (x - cx).signum(),
        y + 14 * (y - cy).signum(),
    );
    held(&mut runner, (commander, by), A_DECISION, &mut Vec::new());
    let world = runner.world();
    assert!(world.commander_stands_by(OURS, post));
    assert!(!world.commander_stands_by(OURS, core(world, OURS)));
    assert!(!world.commander_stands_by(THEIRS, post), "never another's");
    assert_eq!(world.unit_stands_at(commander), Some(post));
}

/// Decided: a group keeps `sensing.news_room` pieces of news, and the oldest
/// makes way for one more, counted.
#[test]
fn news_past_its_room_drops_the_oldest_and_counts_it() {
    let Field {
        mut runner,
        post,
        middle: [x, y],
        ..
    } = a_post(false, true);
    let room = runner.world().rules().sensing().news_room.get();
    let at = on(runner.world(), x - 4, y);
    let fell: Vec<u32> = (0..=room)
        .map(|_| {
            let ours = unit(runner.world_mut(), OURS, post, UnitKind::Raider, at);
            held(&mut runner, (ours, at), 2, &mut Vec::new());
            kill(&mut runner, ours);
            play(&mut runner, 2, &mut Vec::new());
            asset_of(ours)
        })
        .collect();
    let (oldest, kept) = fell.split_first().expect("some");
    let news: Vec<u32> = news_of(runner.world().beacon_news(post), NewsKind::Lost)
        .iter()
        .map(|news| news.subject)
        .collect();
    assert_eq!(news.len(), kept.len());
    assert!(!news.contains(oldest) && kept.iter().all(|asset| news.contains(asset)));
    assert_eq!(runner.world().news_dropped(), 1);
}

/// Decided (`sensing.md`, section 6): the seat learns at once that a link is
/// down, and where from the scout that saw the place, once it is home; the line
/// names the Stake it was told at.
#[test]
fn a_cut_a_scout_saw_is_placed_when_the_scout_is_home() {
    let Field {
        mut runner,
        middle: [x, y],
        ..
    } = a_post(true, true);
    let home = core(runner.world(), OURS);
    let [hx, hy, _] = at_stake(runner.world(), home);
    let [cx, cy] = [
        i32::midpoint(x, hx.floor_voxels()),
        i32::midpoint(y, hy.floor_voxels()),
    ];
    let out = on(runner.world(), cx, cy);
    let scout = unit(runner.world_mut(), OURS, home, UnitKind::Scout, out);
    held(&mut runner, (scout, out), 5, &mut Vec::new());
    // Every cable voxel of the columns about the middle.
    let laid: Vec<([i32; 3], Material)> = (cx - 2..=cx + 2)
        .flat_map(|column| (cy - 9..=cy + 9).map(move |row| (column, row)))
        .flat_map(|(column, row)| (0..64).map(move |z| [column, row, z]))
        .filter(|at| {
            let held = runner.world().voxels().get(*at);
            held.is_some_and(|held| held.cable_of().is_some())
        })
        .map(|at| (at, Material::AIR))
        .collect();
    assert!(!laid.is_empty(), "the cable runs there");
    for (at, material) in laid {
        let edit = VoxelEdit::Set {
            at,
            material,
            by: None,
        };
        runner.world_mut().request_voxel_edit(edit).expect("filed");
    }
    let mut feed = Vec::new();
    held(&mut runner, (scout, out), 60, &mut feed);
    assert_eq!(lines(&feed, EventKind::CableCut).len(), 1, "down at once");
    assert!(lines(&feed, EventKind::CutFound).is_empty(), "and no place");
    let seen = news_of(runner.world().unit_news(scout), NewsKind::CableCut);
    assert_eq!(seen.len(), 1, "the scout saw it");
    let by = at_stake(runner.world(), home);
    held(&mut runner, (scout, by), A_DECISION, &mut feed);
    let told = lines(&feed, EventKind::CutFound);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].at.map(Position::to_array), Some(seen[0].at));
    assert_eq!(told[0].told_at, Some(home));
    let line = NewsLine::of_value(told[0].value).expect("a line's value");
    assert!(line.carried_ms > 0, "carried home");
}

/// Decided (`sensing.md`, section 6): a cable cut where nothing of its Stake's
/// group sees waits as `cut_unseen`, which names no column; the crew walks the
/// run, finds the gap and lays it again. A stretch it could not reach it looks
/// at once the ground lets it. Ground and walls hide a cut from the crew as from
/// anyone, wherever along the run it is.
#[test]
fn a_cut_nobody_saw_names_no_column_until_the_crew_does() {
    for along in [0, 1, 3, 5, 10] {
        a_crew_finds_a_hidden_cut(along);
    }
}

/// The scene of [`a_cut_nobody_saw_names_no_column_until_the_crew_does`], its gap
/// and the ridges about it `along` columns further from the crew's Stake.
fn a_crew_finds_a_hidden_cut(along: i32) {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(false, true);
    let away = on(runner.world(), x, y + 70);
    put(&mut runner, raider, away);
    let at = on(runner.world(), x - 40, y);
    let world = runner.world_mut();
    world.set_treasury(OURS, Money::new(1_000_000));
    let crew = world
        .place_beacon_directly(OURS, at, MandateKind::Build, PRIORITY_NORMAL)
        .expect("a Stake");
    world.set_build_settings_directly(
        crew,
        BuildSettings {
            repair_threshold_pct: 0,
            rebuild_destroyed: true,
            terraform: Terraform::None,
        },
    );
    assert!(world.lay_cable_directly(OURS, crew, post), "laid");
    play(&mut runner, 5, &mut Vec::new());
    assert!(runner.world().is_cable_whole(0));
    // Ten columns from the crew's Stake, or more, and behind a ridge from it and
    // from the post.
    let gap = [x - 30 + along, y];
    raise_ridge(&mut runner, x - 34 + along, y);
    raise_ridge(&mut runner, x - 26 + along, y);
    let world = runner.world_mut();
    world
        .add_cable_target_directly(crew, [2, 1])
        .expect("a target");
    let drone = unit(world, OURS, crew, UnitKind::BuildDrone, at);
    let cable = (0..64)
        .map(|z| [gap[0], gap[1], z])
        .find(|at| {
            let held = world.voxels().get(*at);
            held.is_some_and(|held| held.cable_of().is_some())
        })
        .expect("the cable runs there");
    let edit = VoxelEdit::Set {
        at: cable,
        material: Material::AIR,
        by: None,
    };
    world.request_voxel_edit(edit).expect("filed");
    let known = |runner: &Runner| news_of(runner.world().beacon_news(crew), NewsKind::CableCut);
    let mut feed = Vec::new();
    held(&mut runner, (drone, at), 40, &mut feed);
    assert_eq!(lines(&feed, EventKind::CableCut).len(), 1);
    assert!(known(&runner).is_empty(), "nobody saw where");
    let unseen = i64::from(TargetBlocked::CutUnseen.id());
    let waits: Vec<Event> = lines(&feed, EventKind::BuildTargetBlocked)
        .into_iter()
        .filter(|event| event.value & 0xFF == unseen)
        .collect();
    assert_eq!(waits.len(), 1, "one wait: {feed:?}");
    assert_eq!(waits[0].at, None, "and it names no column");
    play(&mut runner, 400, &mut feed);
    assert!(
        known(&runner).is_empty(),
        "the ridges and the strip's own walls shut the crew out, {along} along"
    );
    let level = runner.world().voxels().top_solid_z(x, y).expect("ground");
    let lanes = ((x - 42)..=(x - 20 + along))
        .flat_map(|column| [-4, -3, -2, 2, 3, 4].map(|row| [column, y + row]));
    level_ground(&mut runner, lanes, level);
    assert!(
        known(&runner).is_empty(),
        "nothing at the Stake sees it still, {along} along"
    );
    let in_sight = |runner: &Runner, at: [Fx; 3]| {
        let world = runner.world();
        let sensor = AssetId::of_unit(drone)
            .ok()
            .and_then(|id| world.sensor_of(id));
        sensor.is_some_and(|sensor| world.sensor_sees(&sensor, Target::place(at)))
    };
    let mut found = None;
    for _ in 0..2_000 {
        play(&mut runner, 1, &mut feed);
        if found.is_none() {
            found = known(&runner).first().copied();
            assert!(
                found.is_none_or(|found| in_sight(&runner, found.at)),
                "the crew sees what it finds, {along} along"
            );
        }
        if runner.world().is_cable_whole(0) {
            break;
        }
    }
    let found = found.expect("the crew found it");
    assert_eq!(
        [found.at[0].floor_voxels(), found.at[1].floor_voxels()],
        gap
    );
    assert!(runner.world().is_cable_whole(0), "and mended it");
    play(&mut runner, 2, &mut feed);
    assert!(known(&runner).is_empty(), "a mended cut is no news");
}

/// Decided (item 372 (7)): a look keeps what kind of unit it is of, in the
/// field, in a group's picture and in its seat's.
#[test]
fn a_look_of_a_raider_says_it_is_a_raider() {
    let Field {
        mut runner,
        post,
        raider,
        middle: [x, y],
    } = a_post(false, true);
    let asset = asset_of(raider);
    let near = on(runner.world(), x - 20, y);
    held(&mut runner, (raider, near), A_DECISION, &mut Vec::new());
    let raider_id = UnitKind::Raider.id();
    let look = runner.world().picture_looks(post);
    let look = look.iter().find(|look| look.asset == asset);
    assert_eq!(look.map(|look| look.blueprint), Some(raider_id));
    let home = core(runner.world(), OURS);
    assert!(runner.world_mut().lay_cable_directly(OURS, home, post));
    held(&mut runner, (raider, near), 200, &mut Vec::new());
    let look = told(runner.world(), asset).expect("told");
    assert_eq!(look.blueprint, raider_id);
}

/// A save whose group, unit and seat all hold news, and whose Stake was
/// scanned.
fn a_save_with_news() -> (Runner, Snapshot) {
    let (field, _, at) = a_loss_at_a_lone_post();
    let Field {
        mut runner,
        post,
        middle: [x, y],
        ..
    } = field;
    // A scout leaves the post with what it knows; another brings the core the
    // news.
    let (out, by) = (
        on(runner.world(), x, y - 60),
        at_stake(runner.world(), core(runner.world(), OURS)),
    );
    let world = runner.world_mut();
    let near = world.standing_point([x - 2, y, 0]);
    let stays = unit(world, OURS, post, UnitKind::Scout, near);
    let brings = unit(world, OURS, post, UnitKind::Scout, at);
    for place in [None, Some((out, by))] {
        for _ in 0..A_DECISION {
            let (one, other) = place.unwrap_or((near, at));
            put(&mut runner, stays, one);
            put(&mut runner, brings, other);
            play(&mut runner, 1, &mut Vec::new());
        }
    }
    runner.world_mut().scan_directly(post);
    play(&mut runner, 1, &mut Vec::new());
    let save = Snapshot::capture(runner.world()).expect("between ticks");
    let news = [
        ("a group", &save.pictures.news_groups),
        ("a unit", &save.pictures.news_units),
        ("a seat", &save.pictures.news_seats),
    ];
    for (whose, file) in news {
        assert!(!file.rows.is_empty(), "{whose} holds none");
    }
    assert!(save.beacon_scanned_at.iter().any(|tick| *tick > 0));
    (runner, save)
}

/// News, a Stake's last scan and how far a crew has looked are saved and hashed
/// (AGENTS.md section 4.8), and a match resumed plays on to the same chain.
#[test]
fn the_news_round_trips_and_is_hashed() {
    let (mut runner, save) = a_save_with_news();
    let mut back = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
    let hash = runner.world().state_hash();
    assert_eq!(back.world().state_hash(), hash);
    let again = Snapshot::capture(back.world()).expect("between ticks");
    assert_eq!(again, save, "saved again as it was");
    let moved: [(&str, Change); 6] = [
        ("a group's news", |s| s.pictures.news_groups.rows[0].5 -= 1),
        ("a unit's news", |s| s.pictures.news_units.rows[0].5 -= 1),
        ("a seat's news", |s| s.pictures.news_seats.rows[0].5 -= 1),
        ("where it was", |s| s.pictures.news_groups.rows[0].4[1] += 1),
        ("what it was", |s| s.pictures.news_groups.rows[0].3 = 1),
        ("a last scan", |s| {
            let mut ticks = s.beacon_scanned_at.iter_mut();
            *ticks.find(|tick| **tick > 0).expect("one scanned") -= 1;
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

/// News no run writes.
const BROKEN_NEWS: [Broken; 14] = [
    (
        "news blocks a count short",
        |s| {
            s.pictures.news_groups.len.pop();
        },
        ragged,
    ),
    (
        "news blocks a row short",
        |s| {
            s.pictures.news_units.rows.pop();
        },
        ragged,
    ),
    (
        "one piece of news twice",
        |s| {
            let file = &mut s.pictures.news_seats;
            let row = file.rows[0];
            file.rows.insert(0, row);
            file.len[0] += 1;
        },
        ragged,
    ),
    (
        "news past a seat's room",
        |s| {
            let file = &mut s.pictures.news_seats;
            let row = file.rows[0];
            file.rows = (0..10_000)
                .map(|n| (row.0, n, row.2, row.3, row.4, row.5, row.6))
                .collect();
            file.len[0] = 10_000;
        },
        range,
    ),
    (
        "news kept under another seat's id",
        |s| s.pictures.news_seats.key[0] = 1,
        range,
    ),
    (
        "news of a fourth kind",
        |s| s.pictures.news_groups.rows[0].0 = 4,
        range,
    ),
    (
        "news of a loss with an actor",
        |s| s.pictures.news_groups.rows[0].2 = 1,
        range,
    ),
    (
        "news of a kind of thing past a byte",
        |s| s.pictures.news_groups.rows[0].3 = 256,
        range,
    ),
    (
        "news of a hand at no Stake",
        |s| {
            let row = &mut s.pictures.news_groups.rows[0];
            (row.0, row.2, row.3) = (1, 1, 0);
        },
        range,
    ),
    (
        "news of a cut between no Stakes",
        |s| s.pictures.news_groups.rows[0].0 = 2,
        range,
    ),
    (
        "news seen after the save",
        |s| s.pictures.news_groups.rows[0].5 = s.tick + 1,
        range,
    ),
    (
        "a scan after the save",
        |s| s.beacon_scanned_at[0] = s.tick + 1,
        range,
    ),
    (
        "news of a hand of the Stake's own seat",
        |s| a_hand_of(s, OURS),
        range,
    ),
    (
        "a scan column a row short",
        |s| {
            s.beacon_scanned_at.pop();
        },
        ragged,
    ),
];

/// Must-trip: news no run wrote is refused with the typed refusal.
#[test]
fn a_restore_refuses_news_no_run_writes() {
    let (_, save) = a_save_with_news();
    let mut theirs = save.clone();
    a_hand_of(&mut theirs, THEIRS);
    assert_eq!(theirs.restore_into(&mut world(LONG)), Ok(()));
    for (what, change, refused) in BROKEN_NEWS {
        let mut broken = save.clone();
        change(&mut broken);
        let error = broken.restore_into(&mut world(LONG)).expect_err(what);
        assert!(refused(&error), "{what}: {error:?}");
    }

    // A Stake that fell leaves its row free, with no scan on it.
    let (_, mut save) = a_fallen_stake_saved();
    let free = save.beacon_free.iter().position(|free| *free != 0);
    save.beacon_scanned_at[free.expect("a free row")] = 1;
    let error = save.restore_into(&mut world(LONG)).expect_err("a scan");
    assert!(range(&error), "a scan of a free row: {error:?}");
}

/// A group's first piece of news made word of a hand of `by`'s at a Stake of
/// seat 0's.
fn a_hand_of(save: &mut Snapshot, by: SeatId) {
    let stake = save.beacon_seat.iter().position(|seat| *seat == OURS.raw());
    let stake = BeaconId::new(save.beacon_id[stake.expect("a Stake")]);
    let subject = AssetId::of_beacon(stake).expect("an id").raw();
    let row = &mut save.pictures.news_groups.rows[0];
    (row.0, row.1, row.2, row.3) = (NewsKind::HandSeen.id(), subject, by.raw(), 0);
}
