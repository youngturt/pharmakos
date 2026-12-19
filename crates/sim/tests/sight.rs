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

use pharmakos_sim::interpreter::{BeaconSpec, Filter, resolve_beacon_in, resolve_beacon_now};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::sight::rows::Height;
use pharmakos_sim::sight::{Columns, Sensor, SensorKind, Target};
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, StructureKind, UnitKind};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{FileRefused, World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_5E45_0001;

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
