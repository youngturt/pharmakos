// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Line of sight (M7's `sense1a`; `docs/design/sensing.md`, section 2): a
//! sensor sees what stands in its radius when no column between its eye and
//! the thing's top stands above the line, over the world's ground as it
//! stands, and every reader asks the same rule.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_sim::attack::{Aim, AttackSettings};
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::holdfast::{Grade, Press};
use pharmakos_sim::interpreter::{BeaconSpec, Filter, resolve_beacon_in, resolve_beacon_now};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::rote::{Act, Card, Machine, Reading, Shot};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::sight::rows::Height;
use pharmakos_sim::sight::{Columns, Sensor, SensorKind, Target};
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{
    BeaconId, Common, DefendSettings, NO_QUARRY, PRIORITY_NORMAL, Pursue, SeatId, StructureKind,
    UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{FileRefused, World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_5E45_0001;

/// `MandateSettings.Roe`'s wire values.
const FREE_FIRE: u8 = 3;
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

/// A raider's own sensor standing at `at`, of `of`'s.
fn raider_sensor(world: &World, of: SeatId, at: [Fx; 3]) -> Sensor {
    let row = world.rules().unit(UnitKind::Raider);
    Sensor {
        seat: of,
        centre: at,
        radius: Fx::from_voxels(row.vision_radius_voxels),
        eye: row.heights.eye,
        kind: SensorKind::Unit(UnitKind::Raider),
    }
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

/// A ridge between two raiders hides each from the other, and a crater
/// through it gives the sight back: ground hides, both ways, and the ground
/// a line reads is the world's as it stands.
#[test]
fn a_ridge_hides_both_ways_and_a_crater_opens_it() {
    let (world, [x, y], level) = strip();
    let (a, b) = (on(&world, x - 5, y), on(&world, x + 5, y));
    let see = |world: &World, from: [Fx; 3], to: [Fx; 3]| {
        world.sensor_sees(
            &raider_sensor(world, seat(0), from),
            Target::unit(world.rules(), UnitKind::Raider, to),
        )
    };
    assert!(see(&world, a, b) && see(&world, b, a), "open ground");
    let world = shaped(world, &wall(x, [y - 1, y + 1], level, 2));
    assert!(!see(&world, a, b), "the ridge hides b from a");
    assert!(!see(&world, b, a), "and a from b");
    let world = shaped(world, &crater(x, [y, y], level, 2));
    assert!(
        see(&world, a, b) && see(&world, b, a),
        "the crater opens it"
    );
}

/// A wall between a raider of seat 1's and every sensor of seat 0's hides it
/// from seat 0: `seen_by` and the owned `Sight` agree, with it and without.
#[test]
fn a_wall_hides_a_raider_from_the_seat_and_the_owned_sight_agrees() {
    let (mut world, [x, y], level) = strip();
    let home = world
        .place_beacon_directly(
            seat(0),
            on(&world, x - 8, y),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("a beacon for seat 0");
    let enemy_home = world
        .place_beacon_directly(
            seat(1),
            on(&world, x + 9, y + 1),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("a beacon for seat 1");
    let _ = (home, enemy_home);
    let _scout = world
        .field_unit(seat(0), home, UnitKind::Raider, on(&world, x - 4, y))
        .expect("seat 0's raider");
    let theirs = on(&world, x + 4, y);
    let raider = Target::unit(world.rules(), UnitKind::Raider, theirs);
    assert!(world.seen_by(seat(0), raider), "seen over open ground");
    assert!(
        world.sight().sees(seat(0), raider),
        "and the owned sight agrees"
    );
    let mut world = shaped(world, &wall(x, [y - 1, y + 1], level, 3));
    let theirs = on(&world, x + 4, y);
    let raider = Target::unit(world.rules(), UnitKind::Raider, theirs);
    assert!(!world.seen_by(seat(0), raider), "the wall hides it");
    assert!(
        !world.sight().sees(seat(0), raider),
        "from the owned sight too"
    );
    let _ = &mut world;
}

/// Ground along one row of columns, `y == 0`; every other row is open.
struct Row(Vec<i32>);

impl Columns for Row {
    fn surface_at(&self, x: i32, y: i32) -> i32 {
        if y != 0 {
            return i32::MIN;
        }
        usize::try_from(x)
            .ok()
            .and_then(|x| self.0.get(x).copied())
            .unwrap_or(i32::MIN)
    }
}

/// A gun's eye clears a parapet lower than it: a gun standing on ground 0
/// with its eye 3 up, behind a wall 2 high on the next column, sees a unit 3
/// columns out and further, and the unit at 2 lies in the wall's shadow; a
/// wall as high as its eye blinds it.
#[test]
fn a_guns_eye_clears_a_parapet_and_a_wall_its_height_blinds_it() {
    let rules = rules();
    let gun = rules
        .structure(StructureKind::Autocannon)
        .expect("an autocannon row");
    assert_eq!(gun.heights.eye.voxels(), 3, "the committed eye");
    let place = |x: i16| [Fx::from_voxels(x), Fx::ZERO, Fx::ZERO];
    let sensor = Sensor {
        seat: seat(0),
        centre: place(0),
        radius: Fx::from_voxels(64),
        eye: gun.heights.eye,
        kind: SensorKind::Structure(StructureKind::Autocannon),
    };
    let target = |x: i16| Target::unit(&rules, UnitKind::Raider, place(x));
    let mut ground = vec![0; 24];
    ground[1] = 2;
    let parapet = Row(ground.clone());
    assert!(!sensor.sees(&parapet, target(2)), "the parapet's shadow");
    for x in 3..20 {
        assert!(
            sensor.sees(&parapet, target(x)),
            "column {x} is seen over it"
        );
    }
    ground[1] = 3;
    let blind = Row(ground);
    for x in 2..20 {
        assert!(!sensor.sees(&blind, target(x)), "column {x} is hidden");
    }
}

/// The two ends of a line never hide it, and the radius is asked first: a
/// unit on a hilltop and a sensor on a ridge see each other whatever their
/// own columns hold, and a target out of the radius is unseen over open
/// ground.
#[test]
fn the_ends_never_hide_a_line_and_the_radius_comes_first() {
    let rules = rules();
    let at = |x: i16, z: i16| [Fx::from_voxels(x), Fx::ZERO, Fx::from_voxels(z)];
    let row = rules.unit(UnitKind::Raider);
    let sensor = |x: i16, z: i16| Sensor {
        seat: seat(0),
        centre: at(x, z),
        radius: Fx::from_voxels(row.vision_radius_voxels),
        eye: row.heights.eye,
        kind: SensorKind::Unit(UnitKind::Raider),
    };
    // A ridge at column 0 and a hill at column 6, both standing high: their
    // own columns are each line's ends.
    let ground = Row(vec![9, 0, 0, 0, 0, 0, 9]);
    assert!(sensor(0, 9).sees(&ground, Target::unit(&rules, UnitKind::Raider, at(6, 9))));
    assert!(sensor(6, 9).sees(&ground, Target::unit(&rules, UnitKind::Raider, at(0, 9))));
    let open = Row(vec![0; 64]);
    let reach = row.vision_radius_voxels;
    assert!(sensor(0, 0).sees(&open, Target::place(at(reach, 0))));
    assert!(!sensor(0, 0).sees(&open, Target::place(at(reach + 1, 0))));
}

/// Over generated ground, a raider sees another exactly when the other sees
/// it: eye and top are one height for a raider, and the walk is the same
/// line either way.
#[test]
fn over_generated_ground_two_raiders_see_each_other_or_neither() {
    let world = world();
    let [x, y] = field(&world);
    let mut seen = 0_u32;
    let mut hidden = 0_u32;
    for step in 0..400_i32 {
        let (ax, ay) = (x + (step * 7) % 23 - 11, y + (step * 11) % 19 - 9);
        let (bx, by) = (x + (step * 13) % 21 - 10, y + (step * 5) % 17 - 8);
        let (a, b) = (on(&world, ax, ay), on(&world, bx, by));
        let ab = world.sensor_sees(
            &raider_sensor(&world, seat(0), a),
            Target::unit(world.rules(), UnitKind::Raider, b),
        );
        let ba = world.sensor_sees(
            &raider_sensor(&world, seat(0), b),
            Target::unit(world.rules(), UnitKind::Raider, a),
        );
        assert_eq!(ab, ba, "{a:?} and {b:?}");
        // Over ground that hides nothing, the radius alone answers.
        let in_reach = raider_sensor(&world, seat(0), a)
            .sees(&Open, Target::unit(world.rules(), UnitKind::Raider, b));
        if ab {
            seen += 1;
        } else if in_reach {
            hidden += 1;
        }
    }
    assert!(seen > 0, "a sweep that sees nothing proves nothing");
    assert!(
        hidden > 0,
        "and one the ground hides nothing in proves no line: a radius alone would pass it"
    );
}

/// Ground that hides nothing: every column off the map.
struct Open;

impl Columns for Open {
    fn surface_at(&self, _x: i32, _y: i32) -> i32 {
        i32::MIN
    }
}

/// The owned `Sight` a host holds answers as the world does, for things and
/// for places, round a ridge.
#[test]
fn the_owned_sight_answers_as_the_world_does_round_a_ridge() {
    let (world, [x, y], level) = strip();
    let mut world = shaped(world, &wall(x, [y - 1, y + 1], level, 2));
    let home = world
        .place_beacon_directly(
            seat(0),
            on(&world, x - 8, y),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("a beacon for seat 0");
    world
        .field_unit(seat(0), home, UnitKind::Scout, on(&world, x - 3, y))
        .expect("a scout");
    let sight = world.sight();
    let mut compared = 0_u32;
    for dx in -10..=10 {
        for dy in -2..=2 {
            let at = on(&world, x + dx, y + dy);
            for top in [
                Height::PLACE,
                world.rules().unit(UnitKind::Raider).heights.top,
            ] {
                let target = Target { at, top };
                assert_eq!(
                    sight.sees(seat(0), target),
                    world.seen_by(seat(0), target),
                    "{at:?}"
                );
                compared += 1;
            }
            assert_eq!(
                sight.ground_shown_from(seat(0), x + dx, y + dy),
                world.ground_shown_from(seat(0), x + dx, y + dy),
                "the ground of ({}, {})",
                x + dx,
                y + dy
            );
        }
    }
    assert!(compared > 100);
}

/// The told rule (M7's `sense2-told`; `sensing.md`, sections 3.1 and 7): a
/// sensor tells its seat what it sees where its looks go to the seat's own
/// picture, and so does the seat's commander wherever it stands. A scout in
/// the field and a Stake no cable joins to the core see, and tell nothing; the
/// scout tells once it stands at the core, and the Stake once a cable joins it.
/// The world's reads and the owned `Sight`'s are one rule.
#[test]
fn only_what_writes_the_seats_picture_and_its_commander_tell_the_seat() {
    let told = |world: &World, sensor: SensorKind| {
        let mut found = 0_u32;
        let mut at = 0;
        while let Some((held, next)) = world.told_sensor_at(seat(0), at) {
            assert_eq!(held.seat, seat(0), "another seat's sensor tells it nothing");
            found += u32::from(held.kind == sensor);
            at = next;
        }
        found
    };
    let of = |world: &World, sensor: SensorKind| {
        let mut found = 0_u32;
        let mut at = 0;
        while let Some((held, next)) = world.sensor_at(at) {
            found += u32::from(held.seat == seat(0) && held.kind == sensor);
            at = next;
        }
        found
    };
    let agree = |world: &World| {
        let sight = world.sight();
        let [x, y] = field(world);
        for dx in -24..=24 {
            for dy in [-6, 0, 6] {
                let target = Target::place(on(world, x + dx, y + dy));
                let told = world.told_by(seat(0), target);
                assert_eq!(told, sight.told_sees(seat(0), target));
                assert!(world.seen_by(seat(0), target) || !told);
                assert_eq!(
                    world.told_ground_shown_from(seat(0), x + dx, y + dy),
                    sight.told_ground_shown_from(seat(0), x + dx, y + dy),
                );
            }
        }
    };
    let scout = SensorKind::Unit(UnitKind::Scout);
    let commander = SensorKind::Unit(UnitKind::Commander);

    let mut world = world();
    let home = core(&world, seat(0));
    assert_eq!(told(&world, SensorKind::Sphere), 1, "the core tells");
    assert_eq!(told(&world, commander), 1);

    let [x, y] = field(&world);
    let (out, by) = (on(&world, x, y), on(&world, x + 3, y));
    let ours = world
        .field_unit(seat(0), home, UnitKind::Scout, out)
        .expect("a scout");
    let leader = world.commander_of(seat(0)).expect("a commander");
    let place = Target::place(by);
    assert!(world.seen_by(seat(0), place), "the scout sees it");
    assert!(!world.told_by(seat(0), place), "and has told nobody");
    assert_eq!((of(&world, scout), told(&world, scout)), (1, 0));
    agree(&world);

    assert!(world.place_unit_directly(leader, out), "beside the scout");
    let mut runner = running(world);
    step(&mut runner, 1, &mut Vec::new());
    let mut world = runner.into_world();
    assert_eq!(told(&world, commander), 1, "the commander, in the field");
    assert_eq!(told(&world, scout), 0, "beside it, the scout tells nothing");
    let [cx, cy, _] = world
        .unit_target(world.units().row_of(leader).expect("it lives").index())
        .expect("it stands")
        .at
        .map(Fx::floor_voxels);
    assert!(
        world.told_by(seat(0), Target::place(on(&world, cx, cy))),
        "what the commander sees is told as it sees it"
    );
    agree(&world);

    // A Stake out there, no cable to it; and the scout sent to the core.
    let post = world
        .place_beacon_directly(seat(0), by, MandateKind::Build, PRIORITY_NORMAL)
        .expect("a post");
    let at_core = core_at(&world, seat(0));
    assert!(world.place_unit_directly(ours, at_core));
    let mut runner = running(world);
    // A decision comes at least every ten ticks, and a unit is found at its
    // Stake on one.
    step(&mut runner, 10, &mut Vec::new());
    let world = runner.into_world();
    assert_eq!(of(&world, SensorKind::Sphere), 2, "{post:?} sees");
    assert_eq!(told(&world, SensorKind::Sphere), 1, "and tells nothing");
    assert_eq!(told(&world, scout), 1, "the scout is home, and tells");
    agree(&world);
}

/// A cable that joins a Stake to the core gives its seat all the Stake sees,
/// at the end of the tick that reads it whole.
#[test]
fn a_whole_cable_makes_a_stake_tell_its_seat() {
    let mut world = world();
    let home = core(&world, seat(0));
    let [ax, ay, _] = core_at(&world, seat(0)).map(Fx::floor_voxels);
    let [fx, fy] = field(&world);
    // Thirty columns out along the longer way to the field, past the core's
    // own sphere.
    let (dx, dy) = (fx - ax, fy - ay);
    let along = |far: i32| {
        if dx.abs() >= dy.abs() {
            [ax + far * dx.signum(), ay]
        } else {
            [ax, ay + far * dy.signum()]
        }
    };
    let [px, py] = along(30);
    let at = on(&world, px, py);
    let post = world
        .place_beacon_directly(seat(0), at, MandateKind::Build, PRIORITY_NORMAL)
        .expect("a post");
    let [sx, sy] = along(36);
    let place = Target::place(on(&world, sx, sy));
    assert!(world.seen_by(seat(0), place), "the post sees past itself");
    assert!(!world.told_by(seat(0), place), "and tells nobody");
    assert!(world.lay_cable_directly(seat(0), home, post), "laid");
    let mut runner = running(world);
    step(&mut runner, 2, &mut Vec::new());
    let world = runner.into_world();
    assert!(world.is_cable_whole(0));
    assert!(world.told_by(seat(0), place), "joined, it tells its seat");
    assert!(world.sight().told_sees(seat(0), place));
}

/// The frozen snapshot's threat ranking counts what the seat sees, as the
/// live world's does: a raider inside a beacon's sphere and behind a wall is
/// no threat the seat knows of, and the two resolvers agree on every ranked
/// selector, the hosted world and its owned `Sight` alike.
#[test]
fn the_frozen_ranking_counts_only_what_the_seat_sees() {
    let (world, [x, y], level) = strip();
    let mut world = shaped(world, &wall(x, [y - 1, y + 1], level, 4));
    let outpost = world
        .place_beacon_directly(
            seat(0),
            on(&world, x - 3, y),
            MandateKind::Defend,
            PRIORITY_NORMAL,
        )
        .expect("an outpost for seat 0");
    let enemy_home = world
        .place_beacon_directly(
            seat(1),
            on(&world, x + 9, y + 1),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("a beacon for seat 1");
    world
        .field_unit(seat(1), enemy_home, UnitKind::Raider, on(&world, x + 3, y))
        .expect("seat 1's raider");
    let raider = Target::unit(world.rules(), UnitKind::Raider, on(&world, x + 3, y));
    assert!(
        world.in_own_sphere(seat(0), {
            let [rx, ry, rz] = raider.at;
            [rx.floor_voxels(), ry.floor_voxels(), rz.floor_voxels()]
        }),
        "inside the outpost's sphere"
    );
    assert!(!world.seen_by(seat(0), raider), "and behind the wall");
    let snapshot = Snapshot::capture(&world).expect("a world between ticks");
    let sight = world.sight();
    for spec in [
        BeaconSpec::Safest,
        BeaconSpec::MostThreatened(Filter::default()),
    ] {
        let live = resolve_beacon_now(&world, seat(0), spec);
        assert_eq!(
            resolve_beacon_in(&snapshot, world.rules(), &world, seat(0), spec, None),
            live,
            "{spec:?}, over the world"
        );
        assert_eq!(
            resolve_beacon_in(&snapshot, world.rules(), &sight, seat(0), spec, None),
            live,
            "{spec:?}, over the owned sight"
        );
    }
    let _ = outpost;
}

/// A plain grid of column tops on the surface scale, `i32::MIN` off it.
struct Grid {
    size: i32,
    surface: Vec<i32>,
}

impl Grid {
    fn flat(size: i32, surface: i32) -> Grid {
        Grid {
            size,
            surface: vec![surface; usize::try_from(size * size).unwrap()],
        }
    }

    fn set(&mut self, x: i32, y: i32, surface: i32) {
        self.surface[usize::try_from(y * self.size + x).unwrap()] = surface;
    }
}

impl Columns for Grid {
    fn surface_at(&self, x: i32, y: i32) -> i32 {
        if x < 0 || y < 0 || x >= self.size || y >= self.size {
            return i32::MIN;
        }
        self.surface[usize::try_from(y * self.size + x).unwrap()]
    }
}

/// A changed column is drawn from its open face up: untouched ground from its
/// top voxel, so a tunnel under it stays unseen; a wall from its foot, the
/// ground beside it; a crater from its own floor; and a column at the edge of
/// the map by the columns on it.
#[test]
fn a_column_is_shown_from_its_open_face_up() {
    use pharmakos_sim::sight::{Face, open_face};
    let face = |floor, top| Some(Face { floor, top });
    let mut grid = Grid::flat(8, 10);
    assert_eq!(
        open_face(&grid, 3, 3),
        face(9, 10),
        "untouched: its top voxel"
    );
    grid.set(3, 3, 14);
    assert_eq!(
        open_face(&grid, 3, 3),
        face(9, 14),
        "a wall: from its foot to its top"
    );
    assert_eq!(
        open_face(&grid, 4, 3),
        face(9, 10),
        "beside a wall: unchanged"
    );
    grid.set(5, 5, 6);
    assert_eq!(
        open_face(&grid, 5, 5),
        face(5, 10),
        "a crater: from its floor, seen into at its rim"
    );
    assert_eq!(
        open_face(&grid, 5, 4),
        face(5, 10),
        "its rim shows its wall"
    );
    assert_eq!(open_face(&grid, 0, 0), face(9, 10), "the map's edge");
    assert_eq!(open_face(&grid, -1, 0), None, "off the map");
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

/// The hit points the unit `id` holds, 0 once it is gone.
fn unit_hp(world: &World, id: UnitId) -> i32 {
    world
        .units()
        .row_of(id)
        .map_or(0, |row| world.units().hit_points()[row.index()].raw())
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

/// A gun fires only on what its own eyes see (M7's `sense1a`; `sensing.md`,
/// section 4): seat 0's scout past a wall sees a raider moving that the
/// autocannon behind the wall does not, and the gun holds; with a crater
/// through the wall, it fires.
#[test]
fn a_gun_fires_only_on_what_its_own_eyes_see() {
    let (mut world, [x, y], level) = strip();
    let home = world
        .place_beacon_directly(
            seat(0),
            on(&world, x - 9, y),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("a beacon for seat 0");
    // A quiet writ fields nothing, so nothing of seat 0's walks in the
    // reach of a gun that fires on any motion.
    quiet(&mut world, home);
    let gun = world
        .raise_structure(
            seat(0),
            home,
            StructureKind::Autocannon,
            on(&world, x - 6, y),
        )
        .expect("an autocannon");
    let gun = AssetId::of_structure(gun).expect("an asset");
    // Seat 1's home stands far off, so nothing of its own walks near.
    let their_spot = on(&world, x, y + 60);
    let theirs = holding_fire(&mut world, seat(1), their_spot);
    // The scout stands at a home of its own, so it stays to watch.
    let watch_at = on(&world, x + 1, y + 1);
    let watch = holding_fire(&mut world, seat(0), watch_at);
    quiet(&mut world, watch);
    world
        .field_unit(seat(0), watch, UnitKind::Scout, watch_at)
        .expect("seat 0's scout");
    let spots = [on(&world, x + 3, y), on(&world, x + 4, y)];
    let walker = world
        .field_unit(seat(1), theirs, UnitKind::Raider, spots[0])
        .expect("seat 1's raider");
    let world = shaped(world, &wall(x - 3, [y - 1, y + 1], level, 6));
    let seen = target_of(&world, walker);
    assert!(world.seen_by(seat(0), seen), "the scout sees it");
    assert!(!own_eyes_see(&world, gun, seen), "the gun does not");
    let mut runner = running(world);
    let mut feed = Vec::new();
    jiggle(&mut runner, walker, spots, 60, &mut feed);
    let full = runner.world().unit_max_hp(UnitKind::Raider).raw();
    assert_eq!(
        unit_hp(runner.world(), walker),
        full,
        "the gun held its fire"
    );
    // A raw gun fires on its own seat's walkers too (decisions-log item 290
    // (3)), so only a line on seat 1's counts: the target's seat is the
    // value's third byte.
    assert!(
        fired_on_seat_1(&feed, gun).is_empty(),
        "the gun fired no card on seat 1's"
    );
    let world = shaped(
        runner.into_world(),
        &crater(x - 3, [y - 1, y + 1], level, 6),
    );
    let mut runner = running(world);
    jiggle(&mut runner, walker, spots, 60, &mut feed);
    assert!(
        !fired_on_seat_1(&feed, gun).is_empty(),
        "with the wall cratered the gun sees it, and fires"
    );
    assert!(unit_hp(runner.world(), walker) < full, "and hits");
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

/// A raider fires only on what its own eyes see (M7's `sense1a`): seat 0's
/// scout past a wall sees an enemy raider in the reach of seat 0's raider,
/// whose own line the wall blocks, and it holds; with a crater through the
/// wall, it fires.
#[test]
fn a_raider_never_fires_through_a_wall_its_seat_sees_past() {
    let (mut world, [x, y], level) = strip();
    let home = world
        .place_beacon_directly(
            seat(0),
            on(&world, x - 4, y),
            MandateKind::Build,
            PRIORITY_NORMAL,
        )
        .expect("a beacon for seat 0");
    world.set_common(
        home,
        Common {
            roe: FREE_FIRE,
            retreat_hp_pct: 0,
        },
    );
    let ours = world
        .field_unit(seat(0), home, UnitKind::Raider, on(&world, x - 2, y))
        .expect("seat 0's raider");
    let ours = AssetId::of_unit(ours).expect("an asset");
    world
        .field_unit(seat(0), home, UnitKind::Scout, on(&world, x + 3, y))
        .expect("seat 0's scout");
    let their_spot = on(&world, x, y + 60);
    let theirs = holding_fire(&mut world, seat(1), their_spot);
    let stand = on(&world, x + 1, y);
    let enemy = world
        .field_unit(seat(1), theirs, UnitKind::Raider, stand)
        .expect("seat 1's raider");
    let world = shaped(world, &wall(x, [y - 1, y + 1], level, 6));
    let seen = target_of(&world, enemy);
    assert!(world.seen_by(seat(0), seen), "the scout sees it");
    assert!(!own_eyes_see(&world, ours, seen), "the raider does not");
    // The raider is the one gun of seat 0's in reach: the strip lies midway
    // between the cores, past both cores' guns, and the scout is unarmed.
    let mut runner = running(world);
    let mut feed = Vec::new();
    jiggle(&mut runner, enemy, [stand, stand], 40, &mut feed);
    let full = runner.world().unit_max_hp(UnitKind::Raider).raw();
    assert_eq!(
        unit_hp(runner.world(), enemy),
        full,
        "no shot through the wall"
    );
    let world = shaped(runner.into_world(), &crater(x, [y - 1, y + 1], level, 6));
    let mut runner = running(world);
    jiggle(&mut runner, enemy, [stand, stand], 40, &mut feed);
    assert!(
        unit_hp(runner.world(), enemy) < full,
        "with the wall cratered the raider sees it, and fires"
    );
}

/// Step `runner` `ticks` times, putting each of `holds` back where it stands
/// before every tick, so a walker stays in a wall's shadow or its gun's
/// reach.
fn held(runner: &mut Runner, holds: &[(UnitId, [Fx; 3])], ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        for &(unit, at) in holds {
            assert!(runner.world_mut().place_unit_directly(unit, at), "held");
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

/// A mortar shells a marked contact it cannot see while its seat sees it
/// (the owner's ruling, decisions-log item 351; `sensing.md`, section 4.1):
/// the raider stands past the mortar's own twelve voxels of sight and inside
/// its reach, and the marking gun sees and marks it.
#[test]
fn a_mortar_shells_a_mark_past_its_own_sight_while_its_seat_sees_it() {
    let MarkNetwork {
        world,
        spots,
        raider,
        gun: mortar,
        ..
    } = a_mark_network(StructureKind::Mortar, |world, x, y| on(world, x - 13, y));
    let seen = target_of(&world, raider);
    assert!(world.seen_by(seat(0), seen), "the marking gun sees it");
    assert!(!own_eyes_see(&world, mortar, seen), "the mortar does not");
    let mut runner = running(world);
    let mut feed = Vec::new();
    // Eight ticks at a time, so the raider is put at each spot by turns.
    for _ in 0..15 {
        jiggle(&mut runner, raider, spots, 8, &mut feed);
        if let Some(shot) = fired_on_seat_1(&feed, mortar).first() {
            assert_eq!(
                (shot.value >> 24) & 0xFF,
                i64::from(Reading::MarkedInRange.id()),
                "on its marked card"
            );
            let unseen = target_of(runner.world(), raider);
            assert!(
                !own_eyes_see(runner.world(), mortar, unseen),
                "the mortar fired on what it could not see"
            );
            return;
        }
    }
    panic!("the mortar never shelled the mark: {feed:?}");
}

/// An Attack raider fires on its hunted commander only where it sees it
/// itself (M7's `sense1a`): seat 0's scout sees seat 1's commander behind a
/// wall, in the raider's reach, and the raider holds; with the wall cratered
/// it fires.
#[test]
fn an_attack_raider_holds_fire_on_a_quarry_only_another_sensor_sees() {
    let (mut world, [x, y], level) = strip();
    let post = world
        .place_beacon_directly(
            seat(0),
            on(&world, x - 6, y),
            MandateKind::Attack,
            PRIORITY_NORMAL,
        )
        .expect("an Attack beacon");
    world.set_common(
        post,
        Common {
            roe: FREE_FIRE,
            retreat_hp_pct: 0,
        },
    );
    let hunt = AttackSettings {
        aim: Aim::Commander(Some(1)),
        force_size: Some(1),
        waves: 1,
        ..AttackSettings::default()
    };
    assert!(world.set_attack(post, hunt, &[]), "an Attack row");
    let stand = on(&world, x - 2, y);
    let ours = world
        .field_unit(seat(0), post, UnitKind::Raider, stand)
        .expect("seat 0's raider");
    let commander = world.commander_of(seat(1)).expect("seat 1's commander");
    let quarry_at = on(&world, x + 2, y);
    assert!(world.place_unit_directly(commander, quarry_at));
    let watch_at = on(&world, x + 4, y + 1);
    let watch = holding_fire(&mut world, seat(0), watch_at);
    quiet(&mut world, watch);
    world
        .field_unit(seat(0), watch, UnitKind::Scout, watch_at)
        .expect("seat 0's scout");
    assert!(world.lay_cable_directly(seat(0), post, watch), "one group");
    let world = shaped(world, &wall(x, [y - 1, y + 1], level, 6));
    let seen = target_of(&world, commander);
    assert!(world.seen_by(seat(0), seen), "the scout sees it");
    let eyes = AssetId::of_unit(ours).expect("an asset");
    assert!(!own_eyes_see(&world, eyes, seen), "the raider does not");
    let holds = [(ours, stand), (commander, quarry_at)];
    let mut runner = running(world);
    let mut feed = Vec::new();
    held(&mut runner, &holds, 80, &mut feed);
    let full = runner.world().unit_max_hp(UnitKind::Commander).raw();
    assert_eq!(unit_hp(runner.world(), commander), full, "the raider held");
    let world = shaped(runner.into_world(), &crater(x, [y - 1, y + 1], level, 6));
    let mut runner = running(world);
    held(&mut runner, &holds, 80, &mut feed);
    assert!(
        unit_hp(runner.world(), commander) < full,
        "with the wall cratered the raider sees it, and fires"
    );
}

/// A Defend guard fires on its quarry only where it sees it itself (M7's
/// `sense1a`): inside the sphere the quarry is chosen by the Stake's
/// picture, which seat 0's scout makes at a Stake cabled to it (`sense1b`),
/// but the guard behind the wall holds; with the wall cratered it fires.
#[test]
fn a_guard_holds_fire_on_a_quarry_only_another_sensor_sees() {
    let (mut world, [x, y], level) = strip();
    let post = world
        .place_beacon_directly(
            seat(0),
            on(&world, x - 6, y),
            MandateKind::Defend,
            PRIORITY_NORMAL,
        )
        .expect("a Defend beacon");
    let guarding = DefendSettings {
        engagement_pct: 100,
        pursue: Pursue::Never,
        pickets: 0,
        escort: false,
    };
    assert!(world.set_defend(post, guarding, &[]), "a Defend row");
    let stand = on(&world, x - 2, y);
    let guard = world
        .field_unit(seat(0), post, UnitKind::Raider, stand)
        .expect("seat 0's guard");
    let their_spot = on(&world, x, y + 60);
    let theirs = holding_fire(&mut world, seat(1), their_spot);
    let drone_at = on(&world, x + 2, y);
    let drone = world
        .field_unit(seat(1), theirs, UnitKind::MiningDrone, drone_at)
        .expect("seat 1's drone");
    let watch_at = on(&world, x + 4, y + 1);
    let watch = holding_fire(&mut world, seat(0), watch_at);
    quiet(&mut world, watch);
    world
        .field_unit(seat(0), watch, UnitKind::Scout, watch_at)
        .expect("seat 0's scout");
    assert!(world.lay_cable_directly(seat(0), post, watch), "one group");
    let world = shaped(world, &wall(x, [y - 1, y + 1], level, 6));
    let seen = target_of(&world, drone);
    assert!(world.seen_by(seat(0), seen), "the scout sees it");
    let eyes = AssetId::of_unit(guard).expect("an asset");
    assert!(!own_eyes_see(&world, eyes, seen), "the guard does not");
    let holds = [(guard, stand), (drone, drone_at)];
    let mut runner = running(world);
    let mut feed = Vec::new();
    held(&mut runner, &holds, 80, &mut feed);
    let chosen = AssetId::of_unit(drone).expect("an asset").raw();
    let quarry = |world: &World| world.defend().row_of(post).expect("a Defend row").quarry;
    assert_eq!(quarry(runner.world()), chosen, "the drone is the quarry");
    let full = runner.world().unit_max_hp(UnitKind::MiningDrone).raw();
    assert_eq!(unit_hp(runner.world(), drone), full, "the guard held");
    let world = shaped(runner.into_world(), &crater(x, [y - 1, y + 1], level, 6));
    let mut runner = running(world);
    held(&mut runner, &holds, 80, &mut feed);
    assert!(
        unit_hp(runner.world(), drone) < full,
        "with the wall cratered the guard sees it, and fires"
    );
    assert_ne!(quarry(runner.world()), NO_QUARRY, "still its quarry");
}
