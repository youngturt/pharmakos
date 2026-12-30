// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is heard, how well, and from roughly where (M8's `ears0`;
//! `docs/design/m8-plan-ears.md`, sections 2 and 3).

#![allow(
    clippy::expect_used,
    reason = "clippy.toml sets allow-expect-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: a panic lint, not a determinism lint (AGENTS.md section 5)."
)]

use pharmakos_sim::air::{
    Aerial, Aim, Floor, Grid, Loudness, Patch, Rose, Shape, Sound, Square, Strength, UncutMap,
};
use pharmakos_sim::sight::line::End;

const GUN: Loudness = Loudness::reaching(96);
const STRENGTHS: [Strength; 3] = [Strength::Faint, Strength::Clear, Strength::Plain];
const AIMS: [Aim; 8] = [
    Aim::East,
    Aim::NorthEast,
    Aim::North,
    Aim::NorthWest,
    Aim::West,
    Aim::SouthWest,
    Aim::South,
    Aim::SouthEast,
];

const fn end(x: i16, y: i16) -> End {
    End { x, y, height: 1 }
}

fn map() -> Grid {
    Grid::of(384, 384).expect("the match's map cuts")
}

/// A gun at the origin, listened for by a plain set at `(x, y)`.
fn gun(x: i16, y: i16) -> Sound {
    Sound::new(
        GUN,
        (end(0, 0), Aerial::SET),
        (end(x, y), Aerial::SET),
        Floor::QUIET,
    )
}

fn flat(_: i32, _: i32) -> i32 {
    0
}

fn wall(_: i32, _: i32) -> i32 {
    9
}

/// Columns every seventh and eleventh way over the map, and its corners.
fn listeners() -> Vec<(i16, i16)> {
    let mut columns: Vec<(i16, i16)> = (0..384)
        .step_by(29)
        .flat_map(|x| (0..384).step_by(31).map(move |y| (x, y)))
        .collect();
    // The corners, a square's own middle and the column beside it.
    columns.extend([(0, 383), (383, 0), (383, 383), (204, 204), (203, 204)]);
    columns
}

/// Each ring to the voxel: at 96, 48 and 24 it is heard so well, and one
/// column to the side, the least there is, one step worse.
#[test]
fn strength_is_exact_at_each_ring() {
    for (ring, at, past) in [
        (96, Some(Strength::Faint), None),
        (48, Some(Strength::Clear), Some(Strength::Faint)),
        (24, Some(Strength::Plain), Some(Strength::Clear)),
    ] {
        assert_eq!(gun(ring, 0).strength(false), at, "{ring}");
        assert_eq!(gun(0, -ring).strength(false), at, "{ring}");
        assert_eq!(gun(ring, 1).strength(false), past, "past {ring}");
    }
    assert_eq!(gun(0, 0).strength(true), Some(Strength::Plain));
    // One more or less of static moves the ring by the same rule: a floor of 4
    // halves every distance.
    let loud = |x, noise| {
        Sound::new(
            GUN,
            (end(0, 0), Aerial::SET),
            (end(x, 0), Aerial::SET),
            Floor::with_static(noise),
        )
        .strength(false)
    };
    assert_eq!(loud(48, 3), Some(Strength::Faint));
    assert_eq!(loud(48, 4), None);
}

#[test]
fn ground_between_halves_the_reach() {
    for (open, hidden, heard) in [
        (96, 48, Strength::Faint),
        (48, 24, Strength::Clear),
        (24, 12, Strength::Plain),
    ] {
        assert_eq!(gun(open, 0).heard(flat), Some(heard));
        assert_eq!(gun(hidden, 0).heard(wall), Some(heard));
        assert_ne!(gun(hidden, 1).heard(wall), Some(heard), "past {hidden}");
    }
    assert_eq!(gun(48, 1).heard(wall), None);
}

/// The ground is asked only where it can change the answer.
#[test]
fn no_line_is_asked_where_ground_changes_nothing() {
    let never = |x: i32, y: i32| -> i32 { panic!("asked about ({x}, {y})") };
    assert_eq!(gun(97, 0).heard(never), None);
    assert_eq!(gun(12, 0).heard(never), Some(Strength::Plain));
    for x in [13, 96] {
        assert!(gun(x, 0).asks_for_a_line(), "{x}");
    }
}

/// Swapped end for end, with their aerials, over ground that hides some lines
/// and not others.
#[test]
fn the_sum_is_the_same_from_both_ends() {
    let ground = |x: i32, y: i32| i32::from(x.rem_euclid(11) == 3 && y.rem_euclid(5) != 1) * 4;
    let shapes = AIMS
        .map(Shape::Dish)
        .into_iter()
        .chain([Shape::Round])
        .flat_map(|shape| [Aerial::Plain(shape), Aerial::Mast(shape)]);
    let aerials: Vec<Aerial> = shapes.collect();
    let (mut heard, mut hidden) = (0, 0);
    for (n, (x, y)) in listeners().into_iter().enumerate() {
        let there = aerials
            .get(n.rem_euclid(aerials.len()))
            .copied()
            .expect("one");
        for here in &aerials {
            let (a, b) = ((end(150, 170), *here), (end(x, y), there));
            let out = Sound::new(GUN, a, b, Floor::QUIET);
            let back = Sound::new(GUN, b, a, Floor::QUIET);
            assert_eq!(out.heard(ground), back.heard(ground), "{a:?} {b:?}");
            heard += u32::from(out.heard(ground).is_some());
            hidden += u32::from(out.heard(ground) != out.heard(flat));
        }
    }
    assert!(heard > 100 && hidden > 20, "{heard} heard, {hidden} hidden");
}

/// A dish: four times the gain in its eighth, a quarter elsewhere, and a Mast
/// four times a plain set whichever it wears.
#[test]
fn a_dish_favours_its_own_eighth() {
    let gain = |aerial: Aerial, x, y| {
        // The loudness of 1 reaches, squared, as far as the gain says.
        Loudness::reaching(4).reach_squared(aerial.gain(x, y), Aerial::SET.gain(1, 0))
    };
    assert_eq!(gain(Aerial::SET, 7, -3), 16);
    assert_eq!(gain(Aerial::Mast(Shape::Round), 7, -3), 64);
    // Each aim's middle, by its own whole-number direction.
    let ways = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    for (n, aim) in AIMS.into_iter().enumerate() {
        for (m, (x, y)) in ways.into_iter().enumerate() {
            let (plain, mast) = (
                Aerial::Plain(Shape::Dish(aim)),
                Aerial::Mast(Shape::Dish(aim)),
            );
            let wanted = if n == m { 64 } else { 4 };
            assert_eq!(gain(plain, x * 9, y * 9), wanted, "{aim:?} {x} {y}");
            assert_eq!(gain(mast, x * 9, y * 9), wanted * 4, "{aim:?} {x} {y}");
        }
    }
    // Both edges of the eighth are in, and one step past either is out.
    let east = Aerial::Plain(Shape::Dish(Aim::East));
    for side in [1, -1] {
        assert_eq!(gain(east, 24, 10 * side), 64);
        assert_eq!(gain(east, 24, 11 * side), 4);
    }
    assert_eq!(gain(east, 0, 0), 64, "its own column");
}

/// North is `+y` and east `+x`, as `gp/v1/playbook.proto` has a facing.
#[test]
fn north_is_along_y() {
    for (aim, x, y) in [
        (Aim::North, 0, 9),
        (Aim::East, 9, 0),
        (Aim::South, 0, -9),
        (Aim::West, -9, 0),
        (Aim::NorthEast, 9, 9),
        (Aim::SouthEast, 9, -9),
        (Aim::SouthWest, -9, -9),
        (Aim::NorthWest, -9, 9),
    ] {
        let dish = Aerial::Plain(Shape::Dish(aim));
        assert!(dish.gain(x, y) > dish.gain(-x, -y), "{aim:?}");
    }
}

/// Every square, every strength, from a grid of listeners: heard at all, the
/// true square is in the patch, bounded by the reach or not; and a stronger
/// patch lies inside a weaker one.
#[test]
fn the_true_square_is_always_in_the_patch() {
    let grid = map();
    let reach = GUN.reach_squared(Aerial::SET.gain(0, 0), Aerial::SET.gain(0, 0));
    assert_eq!(reach, 96 * 96);
    let mut heard = 0;
    for (x, y) in listeners() {
        let bounded = Rose::of(grid, x, y, Some(reach)).expect("on the map");
        let open = Rose::of(grid, x, y, None).expect("on the map");
        for square in Square::all() {
            for strength in STRENGTHS {
                assert!(open.patch(square, strength).holds(square));
            }
            let (from_x, from_y) = grid.middle(square);
            let from = end(
                i16::try_from(from_x).expect("a column"),
                i16::try_from(from_y).expect("a column"),
            );
            let sound = Sound::new(
                GUN,
                (from, Aerial::SET),
                (end(x, y), Aerial::SET),
                Floor::QUIET,
            );
            for ground in [false, true] {
                if let Some(strength) = sound.strength(ground) {
                    assert!(bounded.patch(square, strength).holds(square));
                    heard += 1;
                }
            }
        }
    }
    assert!(heard > 5_000, "{heard}");
}

#[test]
fn a_stronger_patch_lies_inside_a_weaker_one() {
    let mut smaller = 0;
    for (x, y) in listeners() {
        let rose = Rose::of(map(), x, y, Some(96 * 96)).expect("on the map");
        for square in Square::all() {
            let [faint, clear, plain] = STRENGTHS.map(|strength| rose.patch(square, strength));
            assert_eq!(clear.crossed(faint), clear);
            assert_eq!(plain.crossed(clear), plain);
            smaller += u32::from(plain.count() < clear.count() && clear.count() < faint.count());
        }
    }
    assert!(smaller > 1_000, "the wedges narrow: {smaller}");
}

/// Two listeners of one sound, whatever each made of it, hold its square in
/// common.
#[test]
fn a_cross_is_never_empty() {
    let roses: Vec<Rose> = listeners()
        .into_iter()
        .step_by(5)
        .filter_map(|(x, y)| Rose::of(map(), x, y, None))
        .collect();
    let mut tight = 0;
    for square in Square::all() {
        for (a, b) in roses.iter().zip(roses.iter().skip(1)) {
            for strength in STRENGTHS {
                let cross = a
                    .patch(square, strength)
                    .crossed(b.patch(square, Strength::Plain));
                assert!(cross.holds(square) && !cross.is_empty());
                tight += u32::from(cross.count() == 1);
            }
        }
    }
    assert!(tight > 0, "some cross pins the square");
}

/// The sixteenths a direction is in, both edges in, by another working: folded
/// into the first eighth by its signs and its longer side, and compared there
/// as a slope.
fn by_folding(along: i32, across: i32) -> Vec<u8> {
    let (long, short) = (along.abs().max(across.abs()), along.abs().min(across.abs()));
    // How far round the eighth the slope lies: 0 on the axis, 4 on the
    // diagonal, 2 on the bound between.
    let step: i32 = if short == 0 {
        0
    } else if short == long {
        4
    } else {
        2 + (12 * short - 5 * long).signum()
    };
    // Four steps an eighth, counted round from the x axis: thirty-two in all.
    let half = if across.abs() <= along.abs() {
        step
    } else {
        8 - step
    };
    let turned = match (along >= 0, across >= 0) {
        (true, true) => half,
        (false, true) => 16 - half,
        (false, false) => 16 + half,
        (true, false) => 32 - half,
    }
    .rem_euclid(32);
    // An odd step is inside a sixteenth, an even one on the bound of two.
    [turned - 1, turned]
        .into_iter()
        .filter(|step| turned % 2 == 0 || *step == turned)
        .map(|step| u8::try_from(step.rem_euclid(32) >> 1).expect("a sixteenth"))
        .collect()
}

#[test]
fn a_wedge_matches_a_second_working() {
    let grid = map();
    for (x, y) in listeners() {
        let rose = Rose::of(grid, x, y, Some(96 * 96)).expect("on the map");
        let own = grid.square_at(x, y).expect("on the map");
        let to = |square: Square| {
            let (to_x, to_y) = grid.middle(square);
            (to_x - i32::from(x), to_y - i32::from(y))
        };
        for heard in Square::all() {
            let (along, across) = to(heard);
            for (strength, wide) in [
                (Strength::Faint, 4),
                (Strength::Clear, 2),
                (Strength::Plain, 1),
            ] {
                // The bound a sound lies on opens its own wedge.
                let toward = if (along, across) == (0, 0) {
                    None
                } else {
                    let of = by_folding(along, across);
                    let later = if of == [15, 0] {
                        Some(&0)
                    } else {
                        of.iter().max()
                    };
                    later.map(|sixteenth| sixteenth - sixteenth.rem_euclid(wide))
                };
                let mut wanted = Patch::only(own);
                for square in Square::all() {
                    let (along, across) = to(square);
                    let near = along * along + across * across <= 96 * 96;
                    let inside = (along, across) != (0, 0)
                        && by_folding(along, across).iter().any(|sixteenth| {
                            Some(sixteenth - sixteenth.rem_euclid(wide)) == toward
                        });
                    if near && inside {
                        wanted = wanted.joined(Patch::only(square));
                    }
                }
                assert_eq!(
                    rose.patch(heard, strength),
                    wanted,
                    "from ({x}, {y}) to {heard:?}, {strength:?}"
                );
            }
        }
    }
}

#[test]
fn a_map_that_does_not_cut_into_squares_is_refused() {
    for columns in [0, -384, 8, 383, 385, 32_768] {
        assert_eq!(Grid::of(columns, 384), Err(UncutMap { columns }));
        assert_eq!(Grid::of(384, columns), Err(UncutMap { columns }));
    }
    let said = UncutMap { columns: 385 }.to_string();
    assert!(said.contains("385") && said.contains("16"), "{said}");
    // Every column of a map that does is in one square, 24 by 24 of them.
    let grid = map();
    for (x, y, square) in [
        (0, 0, 0),
        (23, 23, 0),
        (24, 0, 1),
        (0, 24, 16),
        (383, 383, 255),
    ] {
        assert_eq!(grid.square_at(x, y).map(Square::raw), Some(square));
    }
    // The column a square is heard from: its middle one, the higher of two.
    let corners = |grid: Grid| {
        let mut squares = Square::all().map(|square| grid.middle(square));
        (squares.next(), squares.last())
    };
    assert_eq!(corners(grid), (Some((12, 12)), Some((372, 372))));
    let odd = Grid::of(48, 80).expect("three columns by five");
    assert_eq!(corners(odd), (Some((1, 2)), Some((46, 77))));
    for (x, y) in [(-1, 0), (0, -1), (384, 0), (0, 384)] {
        assert_eq!(grid.square_at(x, y), None);
        assert_eq!(Rose::of(grid, x, y, None), None);
    }
    for square in Square::all() {
        let (x, y) = grid.middle(square);
        let column = |at: i32| i16::try_from(at).expect("a column");
        assert_eq!(grid.square_at(column(x), column(y)), Some(square));
    }
    let set = Square::all()
        .step_by(37)
        .fold(Patch::EMPTY, |set, square| set.joined(Patch::only(square)));
    assert_eq!(Patch::from_words(set.words()), set);
    assert_eq!(set.count(), 7);
}

/// The loudest set, the best aerials, the worst static and the farthest two
/// columns there can be, each against the answer worked out by hand.
#[test]
fn nothing_overflows_at_the_far_corner() {
    let (low, high) = (end(i16::MIN, i16::MIN), end(i16::MAX, i16::MAX));
    let mast = |aim| Aerial::Mast(Shape::Dish(aim));
    let across = |loudness, floor| {
        Sound::new(
            loudness,
            (low, mast(Aim::NorthEast)),
            (high, mast(Aim::SouthWest)),
            floor,
        )
    };
    // 65,535 squared, sixteen times over at each end, against twice 65,535
    // squared: 128 times the floor.
    let loudest = Loudness::reaching(u16::MAX);
    assert_eq!(
        across(loudest, Floor::QUIET).strength(true),
        Some(Strength::Plain)
    );
    assert_eq!(
        across(loudest, Floor::with_static(127)).strength(false),
        Some(Strength::Faint)
    );
    assert_eq!(
        across(loudest, Floor::with_static(128)).strength(false),
        None
    );
    assert_eq!(
        across(Loudness::reaching(1), Floor::with_static(u32::MAX)).strength(true),
        None
    );
    let grid = Grid::of(32_752, 32_752).expect("2,047 columns a square");
    let rose = Rose::of(grid, 32_751, 32_751, None).expect("on the map");
    let corner = Square::all().next().expect("the first square");
    for strength in STRENGTHS {
        assert!(rose.patch(corner, strength).holds(corner));
    }
}
