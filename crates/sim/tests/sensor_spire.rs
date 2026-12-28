// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Sensor Spire's pulse (M7's `sense1d-pulse`; `docs/design/sensing.md`,
//! section 6): what it finds and how far, who is told and with what word, when
//! it comes, and that its time is saved and hashed.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints."
)]

use pharmakos_sim::encoding::Enc;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::holdfast::Press;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::picture::{Look, Word};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, FileRefused};
use pharmakos_sim::{MatchSettings, RulesTable, World, WorldConfig, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x0000_0000_ca5c_aded;
const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);
/// `MandateSettings.Roe`'s hold fire.
const HOLD_FIRE: u8 = 1;
/// More ticks than a decision interval, so every machine has decided, looked
/// and reported at least once.
const A_DECISION: u32 = 12;
/// How far west of the post its Spire stands.
const SPIRE_WEST: i32 = 2;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

/// The rules' ticks between two pulses.
fn period() -> u32 {
    rules().sensor_spire().pulse_period_ticks.get()
}

/// The rules' reach of a pulse, in voxels.
fn reach() -> i32 {
    i32::from(rules().sensor_spire().pulse_radius_voxels)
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

/// A post of seat 0's in the field, joined to nothing, holding its fire, on
/// ground levelled west of it, with a finished Sensor Spire beside it.
struct Post {
    runner: Runner,
    stake: BeaconId,
    spire: StructureId,
    /// The post's column.
    middle: [i32; 2],
    /// The columns the levelling changed, `y` the post's own.
    levelled: Vec<i32>,
    /// Everything announced since the Spire was raised.
    feed: Vec<Event>,
}

impl Post {
    fn new() -> Post {
        let world = world();
        let core = |of: SeatId| {
            let row = world.beacons().row_of_ordinal(of, 0).expect("a core");
            world.beacons().positions()[row]
        };
        let ([ax, ay, _], [bx, by, _]) = (core(OURS), core(THEIRS));
        let x = i32::midpoint(ax.floor_voxels(), bx.floor_voxels());
        let y = i32::midpoint(ay.floor_voxels(), by.floor_voxels());
        let level = world.voxels().top_solid_z(x, y).expect("ground");
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true));
        let (mut edits, mut levelled) = (Vec::new(), Vec::new());
        for column in (x - 56)..=(x + 6) {
            for row in (y - 1)..=(y + 1) {
                let top = runner
                    .world()
                    .voxels()
                    .top_solid_z(column, row)
                    .expect("ground");
                if row == y && top != level {
                    levelled.push(column);
                }
                edits.extend(((top + 1)..=level).map(|z| ([column, row, z], Material::STONE)));
                edits.extend(((level + 1)..=top).map(|z| ([column, row, z], Material::AIR)));
            }
        }
        set_voxels(&mut runner, &edits);
        let ours = stake(&mut runner, OURS, [x, y]);
        let spire = raise(
            &mut runner,
            (OURS, ours),
            StructureKind::SensorSpire,
            [x - SPIRE_WEST, y],
        );
        runner.clear_events();
        let mut post = Post {
            runner,
            stake: ours,
            spire,
            middle: [x, y],
            levelled,
            feed: Vec::new(),
        };
        post.play(1);
        post
    }

    fn now(&self) -> u32 {
        self.runner.world().tick().raw()
    }

    /// Play `ticks`, keeping what they announce.
    fn play(&mut self, ticks: u32) {
        self.hold(&[], ticks);
    }

    /// [`Post::play`], putting each of `units` back at its column before every
    /// tick.
    fn hold(&mut self, units: &[(UnitId, [i32; 2])], ticks: u32) {
        for _ in 0..ticks {
            for (unit, [x, y]) in units {
                let world = self.runner.world_mut();
                let at = world.standing_point([*x, *y, 0]);
                assert!(world.place_unit_directly(*unit, at), "put");
            }
            self.runner.step().expect("the tick runs").expect("a tick");
            self.feed.extend_from_slice(self.runner.events());
            self.runner.clear_events();
        }
    }

    /// The tick `spire` was finished, once a tick has ended with it standing.
    fn finished(&self, spire: StructureId) -> u32 {
        self.runner
            .world()
            .pulses()
            .rows()
            .iter()
            .find(|row| row.structure == spire.raw())
            .expect("the Spire keeps its time")
            .finished
    }

    /// Play to the end of the tick `tick`, holding `units`.
    fn hold_until(&mut self, units: &[(UnitId, [i32; 2])], tick: u32) {
        let left = tick.strict_sub(self.now());
        self.hold(units, left);
    }

    /// What the group of `stake` holds of `asset`.
    fn told(&self, stake: BeaconId, asset: AssetId) -> Option<Look> {
        self.runner
            .world()
            .picture_looks(stake)
            .iter()
            .find(|look| look.asset == asset.raw())
            .copied()
    }

    /// Whether the post's group was told how the column `[x, y]` stands now.
    fn learnt(&self, [x, y]: [i32; 2]) -> bool {
        let world = self.runner.world();
        let column = world.grounds().grid().column(x, y).expect("on the map");
        world
            .ground_kept_at(self.stake)
            .is_some_and(|list| list.columns().iter().any(|learnt| learnt.column == column))
    }

    /// The ticks `spire` pulsed on.
    fn pulses(&self, spire: StructureId) -> Vec<u32> {
        let spire = AssetId::of_structure(spire).expect("a structure's id");
        self.feed
            .iter()
            .filter(|event| {
                event.kind == EventKind::SensorSpirePulsed && event.subject == Some(spire)
            })
            .map(|event| event.tick.raw())
            .collect()
    }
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
            Err(FileRefused::QueueFull { .. }) => {
                runner.step().expect("the tick runs").expect("a tick");
            }
            Err(error) => panic!("an edit at {at:?}: {error:?}"),
        }
    }
    runner.step().expect("the tick runs").expect("a tick");
}

/// A Stake of `of`'s at `at` that fields nothing and fires on nobody.
fn stake(runner: &mut Runner, of: SeatId, [x, y]: [i32; 2]) -> BeaconId {
    let world = runner.world_mut();
    let at = world.standing_point([x, y, 0]);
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

fn raise(
    runner: &mut Runner,
    (of, home): (SeatId, BeaconId),
    kind: StructureKind,
    [x, y]: [i32; 2],
) -> StructureId {
    let world = runner.world_mut();
    let at = world.standing_point([x, y, 0]);
    world
        .raise_structure(of, home, kind, at)
        .expect("room for a building")
}

fn raider(runner: &mut Runner, home: BeaconId, [x, y]: [i32; 2]) -> UnitId {
    let world = runner.world_mut();
    let at = world.standing_point([x, y, 0]);
    world
        .field_unit(THEIRS, home, UnitKind::Raider, at)
        .expect("a raider")
}

fn unit_asset(unit: UnitId) -> AssetId {
    AssetId::of_unit(unit).expect("a unit's id")
}

/// A pulse finds every enemy thing within its reach, whatever hides it and
/// however low it lies, and nothing a voxel past it; and the ground there.
#[test]
fn a_pulse_sees_over_a_ridge_and_not_past_its_radius() {
    let mut post = Post::new();
    let [x, y] = post.middle;
    let spire_x = x - SPIRE_WEST;
    // Higher than any eye there, between the post and all it might see.
    let level = post
        .runner
        .world()
        .voxels()
        .top_solid_z(x, y)
        .expect("ground");
    let ridge: Vec<_> = ((y - 1)..=(y + 1))
        .flat_map(|row| {
            ((level + 1)..=(level + 10)).map(move |z| ([x - 10, row, z], Material::STONE))
        })
        .collect();
    set_voxels(&mut post.runner, &ridge);
    let theirs = stake(&mut post.runner, THEIRS, [x - 30, y]);
    let gun = raise(
        &mut post.runner,
        (THEIRS, theirs),
        StructureKind::Mortar,
        [x - 34, y],
    );
    let edge = [spire_x - reach(), y];
    let beyond = [edge[0] - 1, y];
    let hidden = [x - 16, y];
    let raiders = [hidden, edge, beyond].map(|at| (raider(&mut post.runner, theirs, at), at));
    let [behind, at_the_edge, over_the_edge] = raiders.map(|(unit, _)| unit_asset(unit));
    let theirs = AssetId::of_beacon(theirs).expect("a Stake's id");
    let gun = AssetId::of_structure(gun).expect("a structure's id");

    let first = post.finished(post.spire) + period();
    post.hold_until(&raiders, first - 1);
    for asset in [behind, at_the_edge, over_the_edge, theirs, gun] {
        assert_eq!(post.told(post.stake, asset), None, "hidden from every eye");
    }
    let ground = |post: &Post, within: &dyn Fn(i32) -> bool| {
        let columns = post.levelled.iter().filter(|column| within(**column));
        let heard = columns.map(|column| post.learnt([*column, y]));
        heard.collect::<Vec<bool>>()
    };
    // Past the post's own sight as well, which was open until the ridge rose.
    let behind_it = |column: i32| (edge[0]..x - 26).contains(&column);
    let heard = ground(&post, &behind_it);
    assert!(
        !heard.is_empty() && heard.iter().all(|heard| !heard),
        "and the ground behind the ridge with it"
    );
    post.hold(&raiders, 1);
    assert_eq!(post.pulses(post.spire), [first]);
    for (asset, what) in [
        (behind, "a raider behind the ridge"),
        (at_the_edge, "a raider at the edge of its reach"),
        (theirs, "a Stake"),
        (gun, "a gun"),
    ] {
        let look = post
            .told(post.stake, asset)
            .unwrap_or_else(|| panic!("{what} is told"));
        assert_eq!((look.seen, look.told), (first, first), "{what}");
    }
    assert_eq!(
        post.told(post.stake, over_the_edge),
        None,
        "a voxel past it"
    );
    let heard = ground(&post, &behind_it);
    assert!(
        heard.iter().all(|heard| *heard),
        "the changed ground behind the ridge is told: {heard:?}"
    );
    let heard = ground(&post, &|column| column < edge[0]);
    assert!(
        !heard.is_empty() && heard.iter().all(|heard| !heard),
        "and none past its reach: {heard:?}"
    );
}

/// The Spire's own Stake's group is told, every Stake cabled to it with it, and
/// no other: not a lone Stake of the seat's, and not the seat, until a cable
/// brings what the group holds.
#[test]
fn a_pulse_tells_its_own_group_and_no_other() {
    let mut post = Post::new();
    let [x, y] = post.middle;
    let theirs = stake(&mut post.runner, THEIRS, [x, y + 70]);
    let joined = stake(&mut post.runner, OURS, [x + 6, y]);
    let lone = stake(&mut post.runner, OURS, [x + 6, y - 30]);
    let core = {
        let world = post.runner.world();
        let row = world.beacons().row_of_ordinal(OURS, 0).expect("a core");
        BeaconId::new(world.beacons().ids()[row])
    };
    let home = post.stake;
    assert!(
        post.runner
            .world_mut()
            .lay_cable_directly(OURS, home, joined)
    );
    let far = [x - 40, y];
    let unit = raider(&mut post.runner, theirs, far);
    let seen = unit_asset(unit);
    let first = post.finished(post.spire) + period();
    post.hold_until(&[(unit, far)], first);
    for stake in [post.stake, joined] {
        assert!(post.told(stake, seen).is_some(), "its own group");
    }
    for stake in [lone, core] {
        assert!(post.told(stake, seen).is_none(), "{stake:?} is another's");
    }
    let sightings = |post: &Post| {
        let table = post.runner.world().sightings();
        table
            .seats()
            .iter()
            .zip(table.assets())
            .any(|(seat, asset)| *seat == OURS.raw() && *asset == seen.raw())
    };
    assert!(!sightings(&post), "a cut-off Spire tells its seat nothing");

    let said = post
        .feed
        .iter()
        .find(|event| event.kind == EventKind::SensorSpirePulsed)
        .expect("the pulse is announced");
    assert_eq!(said.seat, Some(OURS));
    assert_eq!(said.value, i64::from(reach()), "how far, and no more");
    assert_eq!((said.told_at, said.knower), (None, None));

    assert!(
        post.runner
            .world_mut()
            .lay_cable_directly(OURS, core, post.stake)
    );
    post.hold(&[(unit, far)], A_DECISION);
    assert!(sightings(&post), "a join brings it");
}

/// A pulse's word is its Stake's: unconfirmed at a raw one, and a vouched
/// one's is confirmed.
#[test]
fn a_raw_stakes_pulse_is_unconfirmed() {
    for vouched in [false, true] {
        let mut post = Post::new();
        let [x, y] = post.middle;
        if vouched {
            let core = {
                let world = post.runner.world();
                let row = world.beacons().row_of_ordinal(OURS, 0).expect("a core");
                BeaconId::new(world.beacons().ids()[row])
            };
            let home = post.stake;
            let world = post.runner.world_mut();
            assert!(world.lay_cable_directly(OURS, core, home));
            assert!(world.press_directly(home, Press::Vouch));
        }
        let theirs = stake(&mut post.runner, THEIRS, [x, y + 70]);
        let far = [x - 40, y];
        let unit = raider(&mut post.runner, theirs, far);
        let first = post.finished(post.spire) + period();
        post.hold_until(&[(unit, far)], first);
        let word = if vouched {
            let world = post.runner.world();
            let slot = world
                .sightings()
                .seats()
                .iter()
                .zip(world.sightings().assets())
                .position(|(seat, asset)| *seat == OURS.raw() && *asset == unit_asset(unit).raw())
                .expect("the seat is told");
            world.sightings().look(slot).expect("a look").word
        } else {
            post.told(post.stake, unit_asset(unit)).expect("told").word
        };
        assert_eq!(
            word == Word::Confirmed,
            vouched,
            "vouched: {vouched}, {word:?}"
        );
    }
}

/// A pulse that comes due while its Stake is dark is missed, and the next comes
/// at the time it had.
#[test]
fn a_dark_stakes_spire_does_not_pulse() {
    let mut post = Post::new();
    let [x, y] = post.middle;
    let first = post.finished(post.spire) + period();
    let row = |post: &Post| {
        let world = post.runner.world();
        world
            .beacons()
            .row_of(post.stake)
            .expect("the post")
            .index()
    };
    // Guns enough that its seat's grid cannot carry the post.
    let mut guns = Vec::new();
    post.play(1);
    while !post.runner.world().beacons().dormant()[row(&post)] {
        let at = [
            x + 1 + i32::try_from(guns.len()).expect("a count") % 5,
            y + 1,
        ];
        let home = (OURS, post.stake);
        guns.push(raise(&mut post.runner, home, StructureKind::Sentry, at));
        post.play(1);
    }
    let left = first + 1 - post.now();
    post.play(left);
    assert!(post.runner.world().beacons().dormant()[row(&post)]);
    assert!(post.pulses(post.spire).is_empty(), "dark, it is silent");
    for gun in guns {
        post.runner
            .world_mut()
            .request_damage(DamageOrder {
                target: DamageTarget::Structure(gun),
                amount: Damage::new(1_000_000).expect("a damage"),
                by: SeatId::NEUTRAL,
                source: None,
            })
            .expect("the damage queue has room");
    }
    let left = first + period() - post.now();
    post.play(left);
    assert!(!post.runner.world().beacons().dormant()[row(&post)], "lit");
    assert_eq!(post.pulses(post.spire), [first + period()]);
}

/// Two Spires at one Stake each pulse at their own time, so the second looks
/// between the first one's pulses; and one that falls pulses no more.
#[test]
fn a_second_spire_at_a_stake_looks_between_the_firsts_pulses() {
    let mut post = Post::new();
    let [x, y] = post.middle;
    let apart = 400;
    post.play(apart);
    let home = (OURS, post.stake);
    let second = raise(
        &mut post.runner,
        home,
        StructureKind::SensorSpire,
        [x + 2, y],
    );
    post.play(1);
    let (one, two) = (post.finished(post.spire), post.finished(second));
    assert_eq!(two, one + apart + 1);
    post.hold_until(&[], one + period());
    post.runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Structure(post.spire),
            amount: Damage::new(1_000_000).expect("a damage"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .expect("the damage queue has room");
    post.hold_until(&[], two + 2 * period());
    assert_eq!(post.pulses(post.spire), [one + period()]);
    assert_eq!(post.pulses(second), [two + period(), two + 2 * period()]);
    assert_eq!(post.runner.world().pulses().rows().len(), 1);
}

/// A pulse that finds a Stake's place empty strikes it off, as any machine's
/// look does.
#[test]
fn a_pulse_strikes_off_what_is_gone() {
    let mut post = Post::new();
    let [x, y] = post.middle;
    let theirs = stake(&mut post.runner, THEIRS, [x - 40, y]);
    let asset = AssetId::of_beacon(theirs).expect("a Stake's id");
    let first = post.finished(post.spire) + period();
    post.hold_until(&[], first);
    assert!(post.told(post.stake, asset).is_some());
    post.runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(theirs),
            amount: Damage::new(1_000_000).expect("a damage"),
            by: OURS,
            source: None,
        })
        .expect("the damage queue has room");
    post.hold_until(&[], first + period() - 1);
    assert!(post.told(post.stake, asset).is_some(), "nobody has looked");
    post.play(1);
    assert!(post.told(post.stake, asset).is_none());
}

/// A Spire's time is saved and hashed: a match resumed from its save plays on to
/// the same chain, through the next pulse.
#[test]
fn a_spires_time_round_trips_and_is_hashed() {
    let mut post = Post::new();
    let first = post.finished(post.spire) + period();
    post.hold_until(&[], first - 5);
    let save = Snapshot::capture(post.runner.world()).expect("between ticks");
    assert_eq!(save.spires_finished, [(post.spire.raw(), first - period())]);
    let bytes = save.to_bytes().expect("encoding");
    let decoded = Snapshot::from_bytes(&bytes).expect("decoding");
    let mut back = world();
    decoded.restore_into(&mut back).expect("restoring");
    let mut on = post.runner.world().clone();
    assert_eq!(back.state_hash(), on.state_hash());
    assert_eq!(back.pulses(), on.pulses());
    let mut enc = Enc::with_capacity(64 * 1024);
    for _ in 0..10 {
        assert_eq!(
            back.step(&mut enc).expect("a tick"),
            on.step(&mut enc).expect("a tick")
        );
    }
    let mut later = save.clone();
    later.spires_finished[0].1 -= 1;
    let mut moved = world();
    later.restore_into(&mut moved).expect("restoring");
    assert_ne!(moved.state_hash(), post.runner.world().state_hash());
}

/// Every Spire's time no run writes is refused.
#[test]
fn a_restore_refuses_a_spires_time_no_run_writes() {
    let mut post = Post::new();
    let [x, y] = post.middle;
    let home = (OURS, post.stake);
    let second = raise(
        &mut post.runner,
        home,
        StructureKind::SensorSpire,
        [x + 2, y],
    );
    let mast = raise(&mut post.runner, home, StructureKind::Mortar, [x + 4, y]);
    post.play(A_DECISION);
    let save = Snapshot::capture(post.runner.world()).expect("between ticks");
    assert_eq!(save.spires_finished.len(), 2);
    assert_eq!(save.spires_finished[1].0, second.raw());
    let range = || SnapshotError::OutOfRange("spires_finished");
    let ragged = || SnapshotError::Ragged("spires_finished");
    let cases = [
        (
            "a time twice",
            vec![save.spires_finished[0], save.spires_finished[0]],
            ragged(),
        ),
        (
            "times out of order",
            save.spires_finished.iter().rev().copied().collect(),
            ragged(),
        ),
        (
            "a gun's",
            vec![save.spires_finished[0], (mast.raw(), save.tick)],
            range(),
        ),
        (
            "one of a structure never raised",
            vec![save.spires_finished[0], (0xfff, save.tick)],
            range(),
        ),
        (
            "one finished later than now",
            vec![save.spires_finished[0], (second.raw(), save.tick + 1)],
            range(),
        ),
        (
            "a standing Spire with none",
            vec![save.spires_finished[0]],
            range(),
        ),
    ];
    for (what, rows, earned) in cases {
        let mut broken = save.clone();
        broken.spires_finished = rows;
        let mut into = world();
        assert_eq!(broken.restore_into(&mut into), Err(earned), "{what}");
        assert!(into.pulses().rows().is_empty(), "{what}: nothing written");
    }
}
