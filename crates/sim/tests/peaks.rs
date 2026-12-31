// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A line of sight walked by blocks answers as one walked column by column
//! (`pharmakos_sim::sight::peaks`), whatever the ground and however it changed.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use core::cell::Cell;
use core::num::NonZeroI32;

use pharmakos_sim::chunks::ChunkDigests;
use pharmakos_sim::pathing::surface::{StepCosts, Surface};
use pharmakos_sim::sight::line::{self, End};
use pharmakos_sim::sight::peaks;
use pharmakos_sim::voxels::{Material, VoxelStore};

/// The map's side: three chunks, so every kind of block has edges inside it.
const SIDE: i32 = 96;
/// Its height.
const HIGH: i32 = 64;

/// A small counter-based generator (`SplitMix64`), the same on every machine.
struct Draws(u64);

impl Draws {
    fn below(&mut self, limit: i32) -> i32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let limit = u64::try_from(limit).expect("a limit");
        i32::try_from((z ^ (z >> 31)).rem_euclid(limit)).expect("a small draw")
    }
}

fn costs() -> StepCosts {
    StepCosts::new(NonZeroI32::new(10).expect("a cost"), 14, 4, 2)
}

/// A store whose column `(x, y)` is solid up to `top(x, y)`, all air at -1.
fn store(top: impl Fn(i32, i32) -> i32) -> VoxelStore {
    let size = [SIDE, SIDE, HIGH].map(|side| u32::try_from(side).expect("a side"));
    let mut store = VoxelStore::new(size).expect("a store");
    for y in 0..SIDE {
        for x in 0..SIDE {
            for z in 0..=top(x, y) {
                assert!(store.set([x, y, z], Material::STONE));
            }
        }
    }
    store
}

fn end(x: i32, y: i32, height: i32) -> End {
    let [x, y, height] = [x, y, height].map(|at| i16::try_from(at).expect("a small number"));
    End { x, y, height }
}

/// How many lines were clear, and how many not.
#[derive(Default, Debug)]
struct Told {
    clear: u32,
    hidden: u32,
}

/// Ask one line both ways and of both walks.
fn ask(surface: &Surface, from: End, to: End, told: &mut Told) {
    let columns = line::clear(|x, y| surface.surface_at(x, y), from, to);
    assert_eq!(surface.clear(from, to), columns, "{from:?} {to:?}");
    assert_eq!(surface.clear(to, from), columns, "back: {to:?} {from:?}");
    *(if columns {
        &mut told.clear
    } else {
        &mut told.hidden
    }) += 1;
}

/// Many lines over `surface`: drawn anywhere; along each of the eight directions, so
/// that a diagonal goes through corners only; through corners now and then, being
/// whole times a short step of odd sides; along the map's edges; and each at heights
/// about the ground's own, so that they graze it.
fn ask_many(surface: &Surface, draws: &mut Draws, lines: u32) -> Told {
    let mut told = Told::default();
    let on = |x: i32, y: i32| (0..SIDE).contains(&x) && (0..SIDE).contains(&y);
    for case in 0..lines {
        let (x, y) = (draws.below(SIDE), draws.below(SIDE));
        let (mut to_x, mut to_y) = (draws.below(SIDE), draws.below(SIDE));
        let far = draws.below(SIDE) + 1;
        let (step_x, step_y) = match case % 4 {
            0 => (0, 0),
            1 => (draws.below(3) - 1, draws.below(3) - 1),
            2 => (
                [-5, -3, -1, 1, 3, 5][usize::try_from(draws.below(6)).expect("one of six")],
                1,
            ),
            _ => (
                1,
                [-7, -3, -1, 1, 3, 7][usize::try_from(draws.below(6)).expect("one of six")],
            ),
        };
        if (step_x, step_y) != (0, 0) {
            let mut times = far;
            while !on(x + step_x * times, y + step_y * times) {
                times -= 1;
            }
            (to_x, to_y) = (x + step_x * times, y + step_y * times);
        }
        let (mut x, mut to_x) = (x, to_x);
        if case % 16 == 0 {
            // Along an edge of the map.
            (x, to_x) = if draws.below(2) == 0 {
                (0, 0)
            } else {
                (SIDE - 1, SIDE - 1)
            };
        }
        let mut height = |x: i32, y: i32| match draws.below(4) {
            // An eye over its own ground, and the ground's height about some other place.
            0 | 1 => surface.surface_at(x, y) + 1 + draws.below(3),
            2 => surface.surface_at(draws.below(SIDE), draws.below(SIDE)) + draws.below(3) - 1,
            _ => draws.below(HIGH + 8) - 4,
        };
        let (from, to) = (height(x, y), height(to_x, to_y));
        ask(surface, end(x, y, from), end(to_x, to_y, to), &mut told);
        // Level, as high as the ground is anywhere, and one either side of it.
        if case % 8 == 0 {
            for level in [from - 1, from, from + 1] {
                ask(surface, end(x, y, level), end(to_x, to_y, level), &mut told);
            }
        }
    }
    told
}

/// Blocks of side `1 << shift`, low and high by turns.
fn checkers(x: i32, y: i32, shift: u32) -> i32 {
    if ((x >> shift) + (y >> shift)) % 2 == 0 {
        5
    } else {
        30
    }
}

/// What a walk says it read is what it read: each block and column asked for, and at
/// most one more at a corner that the first column settled and for the column the line
/// starts in.
#[test]
fn a_walk_counts_what_it_reads() {
    let mut draws = Draws(77);
    for (name, store) in grounds() {
        let surface = Surface::new(&store, costs()).expect("a surface");
        for _ in 0..4_000 {
            let mut anywhere = || end(draws.below(SIDE), draws.below(SIDE), draws.below(HIGH));
            let (from, to) = (anywhere(), anywhere());
            let (columns, blocks) = (Cell::new(0_u32), Cell::new(0_u32));
            let walked = surface.walk(from, to);
            let again = peaks::walk(
                |x, y| {
                    columns.set(columns.get() + 1);
                    surface.surface_at(x, y)
                },
                |size, x, y| {
                    blocks.set(blocks.get() + 1);
                    surface.peaks().surface_of(size, x, y)
                },
                from,
                to,
            );
            assert_eq!(walked, again, "{name}");
            let (columns, blocks) = (columns.get(), blocks.get());
            assert!(walked.read >= columns + blocks, "{name}: {walked:?}");
            assert!(
                walked.read <= 2 * columns + blocks + 1,
                "{name}: {walked:?}"
            );
        }
    }
    // Over level ground a line is as many large blocks as it crosses.
    let level = Surface::new(&store(|_, _| 3), costs()).expect("a surface");
    let at = |x, y| end(x, y, 9);
    assert_eq!(level.walk(at(1, 5), at(95, 5)).read, 3);
    // And two columns more at each corner of blocks it goes through.
    assert_eq!(level.walk(at(0, 0), at(95, 95)).read, 3 + 2 * 2);
}

/// Every kind of ground the walk may meet.
fn grounds() -> Vec<(&'static str, VoxelStore)> {
    let noise = |x: i32, y: i32, salt: u64| {
        let at = u64::try_from(y * SIDE + x).expect("a column");
        Draws(salt ^ (at << 20)).below(1 << 16)
    };
    vec![
        ("flat", store(|_, _| 9)),
        ("all air", store(|_, _| -1)),
        // A wall on every eighth column, with a gate in each.
        (
            "walls",
            store(|x, y| if x % 8 == 3 && y % 13 != 5 { 30 } else { 9 }),
        ),
        // One high pillar in most blocks, which most lines pass beside.
        (
            "pillars",
            store(|x, y| if noise(x, y, 1) % 64 == 0 { 40 } else { 5 }),
        ),
        (
            "hills",
            store(|x, y| ((x - 40).abs() + (y - 50).abs()).rem_euclid(41) + 3),
        ),
        ("rough", store(|x, y| 10 + noise(x, y, 2) % 3)),
        ("wild", store(|x, y| noise(x, y, 3) % HIGH)),
        // Low blocks that touch at their corners alone, of either size: a line through
        // the corner asks two high columns, and neither is in a block it enters.
        ("small checkers", store(|x, y| checkers(x, y, 3))),
        ("large checkers", store(|x, y| checkers(x, y, 5))),
        // A bowl, whose floor rises about as fast as a line out of it.
        (
            "a bowl",
            store(|x, y| (x.max(y) * 2).div_euclid(5).min(HIGH - 1)),
        ),
    ]
}

#[test]
fn a_line_by_blocks_is_the_line_by_columns() {
    let mut draws = Draws(8);
    for (name, store) in grounds() {
        let surface = Surface::new(&store, costs()).expect("a surface");
        let told = ask_many(&surface, &mut draws, 12_000);
        assert!(told.clear > 1_000, "{name}: {told:?}");
        assert!(name == "all air" || told.hidden > 500, "{name}: {told:?}");
    }
}

/// A line that grazes: over one column raised to exactly the line's height it is
/// clear, and one voxel more hides, at every place along a level line and in every
/// direction.
#[test]
fn a_line_over_a_top_as_high_as_itself_is_clear_and_one_more_hides() {
    for (to_x, to_y) in [
        (95, 48),
        (0, 48),
        (48, 95),
        (48, 0),
        (95, 95),
        (0, 0),
        (95, 71),
        (7, 90),
    ] {
        for part in 1..8 {
            let at = |to: i32| 48 + ((to - 48) * part).div_euclid(8);
            for (top, clear) in [(19, true), (20, false)] {
                let mut ground = store(|_, _| 3);
                // Three by three, so that the line meets it wherever it is rounded to.
                for x in at(to_x) - 1..=at(to_x) + 1 {
                    for y in at(to_y) - 1..=at(to_y) + 1 {
                        for z in 4..=top {
                            ground.set([x, y, z], Material::STONE);
                        }
                    }
                }
                let surface = Surface::new(&ground, costs()).expect("a surface");
                let (from, to) = (end(48, 48, 20), end(to_x, to_y, 20));
                assert_eq!(surface.clear(from, to), clear, "{to:?}, {part}, {top}");
                ask(&surface, from, to, &mut Told::default());
            }
        }
    }
}

/// Ground dug and raised, by one voxel and by craters: each chunk that settled is read
/// again, as the tick reads it, and then the surface is the one a fresh read of the
/// store gives, block tops and all, and lines answer alike.
#[test]
fn ground_dug_or_raised_answers_as_ground_read_anew() {
    let mut draws = Draws(26);
    for (name, mut store) in grounds() {
        let mut surface = Surface::new(&store, costs()).expect("a surface");
        let mut digests = ChunkDigests::new(store.chunk_count());
        store.settle_all(&mut digests);
        let mut touched = Vec::new();
        for round in 0..40 {
            for _ in 0..4 {
                let (x, y) = (draws.below(SIDE), draws.below(SIDE));
                let top = store.top_solid_z(x, y).unwrap_or(-1);
                match draws.below(4) {
                    0 => {
                        store.crater([x, y, top.max(0)], 1 + draws.below(5), &mut touched);
                    }
                    1 | 2 => {
                        for z in top + 1..(top + 1 + draws.below(12)).min(HIGH) {
                            store.set([x, y, z], Material::STONE);
                        }
                    }
                    _ => {
                        if top >= 0 {
                            store.set([x, y, top], Material::AIR);
                        }
                    }
                }
            }
            store.settle(&mut digests);
            for chunk in store.settled() {
                surface.refresh_chunk(&store, *chunk);
            }
            let anew = Surface::new(&store, costs()).expect("a surface");
            assert!(surface == anew, "{name}, round {round}");
            ask_many(&surface, &mut draws, 60);
        }
    }
}

/// An end off the map is asked column by column, and hides nothing out there.
#[test]
fn a_line_that_leaves_the_map_is_answered_too() {
    let surface = Surface::new(&store(|x, _| x % 7), costs()).expect("a surface");
    let mut told = Told::default();
    for (x, y) in [(-9, 4), (4, -9), (SIDE + 3, 50), (50, SIDE + 40)] {
        for height in [2, 7, 9] {
            ask(&surface, end(x, y, height), end(40, 41, 8), &mut told);
        }
    }
    assert!(told.clear > 0 && told.hidden > 0, "{told:?}");
}
