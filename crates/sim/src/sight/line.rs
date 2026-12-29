// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A line of sight: whether the ground between two points hides one from the
//! other (`docs/design/sensing.md`, section 2).
//!
//! # The rule
//!
//! Both points stand over a column, at a whole height. The line runs from the
//! middle of one column to the middle of the other, and every column it passes
//! over is asked whether its top stands above the line anywhere over that
//! column. One that does hides the far point. The two end columns never block,
//! so a thing on a ridge sees down both of its sides. A column is solid up to
//! its top, so an overhang hides what is behind it.
//!
//! A line that passes exactly through the corner four columns share is hidden
//! there only when **both** columns beside it stand above it: a wall built
//! corner to corner hides, and one pillar beside the line does not.
//!
//! # Why it is exact, and the same from both ends
//!
//! Nothing is sampled and nothing is rounded. A line `ax` columns along and
//! `ay` across leaves its columns at multiples of `1 / (2 * ax * ay)` of its
//! length, so every crossing, and the line's height there, is a whole number
//! once scaled by `2 * ax * ay`. Walked from the other end the same columns are
//! crossed at the same places, so the answer is the same: what sees is seen.
//!
//! # It cannot overflow
//!
//! A point's coordinates are `i16`s, so the line's own heights, scaled, are
//! under 2^50 and every sum of them fits an `i64` with room to spare. The
//! `saturating_` calls are the crate's way of writing arithmetic whose bound is
//! known. One can saturate: a surface no map has, above 2^30, scaled on the
//! longest line. It then still stands above the line, as it does unscaled.

/// One end of a line of sight: a column, and a height over it.
///
/// Heights are on the scale of a column's top **surface**: ground whose top
/// solid voxel is `z` has its surface at `z + 1`, and an eye `e` voxels above
/// that ground is at `z + 1 + e`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct End {
    /// The column's `x`.
    pub x: i16,
    /// The column's `y`.
    pub y: i16,
    /// The height, in whole voxels.
    pub height: i16,
}

/// A crossing no line reaches: the next one along an axis the line does not
/// move on.
const NEVER: i64 = i64::MAX;

/// Whether the ground leaves the line from `from` to `to` clear.
///
/// `surface` answers the height of a column's top surface ([`End`]'s scale);
/// it is asked about each column the line passes over but its two ends, each
/// at most once, in order from `from`, and no more once one hides the line.
/// The walk takes at most one step for each column of `|dx| + |dy|`, and
/// allocates nothing.
#[must_use]
pub fn clear(surface: impl Fn(i32, i32) -> i32, from: End, to: End) -> bool {
    let (x0, y0) = (i32::from(from.x), i32::from(from.y));
    let (x1, y1) = (i32::from(to.x), i32::from(to.y));
    let along = i64::from(x1.saturating_sub(x0).abs());
    let across = i64::from(y1.saturating_sub(y0).abs());
    let (step_x, step_y) = (
        x1.saturating_sub(x0).signum(),
        y1.saturating_sub(y0).signum(),
    );
    // The whole line, in the unit every crossing is a multiple of. An axis the
    // line does not move on counts as one column, so the unit is never zero.
    let (wide, deep) = (along.max(1), across.max(1));
    let whole = wide.saturating_mul(deep).saturating_mul(2);
    let start = i64::from(from.height).saturating_mul(whole);
    let rise = i64::from(to.height).saturating_sub(i64::from(from.height));
    let height_at = |at: i64| start.saturating_add(rise.saturating_mul(at));
    // Every height of the line lies between its two ends', so ground no higher
    // than the lower hides nothing and ground above the higher hides it: only
    // what stands between them needs the line's height there.
    let (low, high) = (
        i32::from(from.height.min(to.height)),
        i32::from(from.height.max(to.height)),
    );
    let hides = |x: i32, y: i32, at: i64| {
        let top = surface(x, y);
        top > low && (top > high || i64::from(top).saturating_mul(whole) > height_at(at))
    };

    let mut next_x = if along > 0 { deep } else { NEVER };
    let mut next_y = if across > 0 { wide } else { NEVER };
    let (mut x, mut y) = (x0, y0);
    let mut entered: i64 = 0;
    let mut left = along.saturating_add(across);
    while left > 0 {
        let leaves = next_x.min(next_y);
        // The line is straight, so it is lowest over a column where it enters
        // or where it leaves.
        let lowest = if rise < 0 { leaves } else { entered };
        if (x, y) != (x0, y0) && hides(x, y, lowest) {
            return false;
        }
        let (over_x, over_y) = (next_x == leaves, next_y == leaves);
        if over_x
            && over_y
            && hides(x.saturating_add(step_x), y, leaves)
            && hides(x, y.saturating_add(step_y), leaves)
        {
            return false;
        }
        if over_x {
            x = x.saturating_add(step_x);
            next_x = next_x.saturating_add(deep.saturating_mul(2));
            left = left.saturating_sub(1);
        }
        if over_y {
            y = y.saturating_add(step_y);
            next_y = next_y.saturating_add(wide.saturating_mul(2));
            left = left.saturating_sub(1);
        }
        entered = leaves;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{End, clear};
    use std::cell::RefCell;

    const fn end(x: i16, y: i16, height: i16) -> End {
        End { x, y, height }
    }

    /// Ground at surface 0 with the named columns raised.
    fn ground(raised: &[(i32, i32, i32)]) -> impl Fn(i32, i32) -> i32 + use<> {
        let raised = raised.to_vec();
        move |x, y| {
            raised
                .iter()
                .find(|(at_x, at_y, _)| (*at_x, *at_y) == (x, y))
                .map_or(0, |(_, _, height)| *height)
        }
    }

    #[test]
    fn a_wall_between_hides_and_one_as_high_as_the_line_does_not() {
        for (wall, seen) in [(1, true), (2, true), (3, false)] {
            let ground = ground(&[(3, 0, wall)]);
            assert_eq!(clear(&ground, end(0, 0, 2), end(6, 0, 2)), seen, "{wall}");
            assert!(clear(&ground, end(0, 3, 2), end(6, 3, 2)), "beside it");
        }
    }

    #[test]
    fn the_two_end_columns_never_block() {
        let ground = ground(&[(0, 0, 9), (4, 0, 9)]);
        assert!(clear(&ground, end(0, 0, 1), end(4, 0, 1)));
        assert!(clear(&ground, end(0, 0, 1), end(0, 0, 5)), "its own column");
        assert!(clear(&ground, end(0, 0, 1), end(1, 0, 1)), "the next one");
    }

    /// A line that climbs is lowest over a column where it enters, and one
    /// that falls where it leaves: from height 0 to height 4 over four columns
    /// the line is half a voxel up as it enters the first and one and a half
    /// as it leaves it.
    #[test]
    fn a_sloping_line_is_read_at_its_lowest_over_each_column() {
        let low = ground(&[(1, 0, 1)]);
        assert!(!clear(&low, end(0, 0, 0), end(4, 0, 4)), "climbing");
        assert!(!clear(&low, end(4, 0, 4), end(0, 0, 0)), "falling");
        let high = ground(&[(2, 0, 1)]);
        assert!(
            clear(&high, end(0, 0, 0), end(4, 0, 4)),
            "one and a half up"
        );
    }

    /// Through a corner exactly: a wall built corner to corner hides, a single
    /// pillar beside the corner does not.
    #[test]
    fn a_corner_hides_only_when_both_its_sides_do() {
        let both = ground(&[(1, 0, 5), (0, 1, 5)]);
        let one = ground(&[(1, 0, 5)]);
        assert!(!clear(&both, end(0, 0, 1), end(1, 1, 1)));
        assert!(clear(&one, end(0, 0, 1), end(1, 1, 1)));
        let wall = ground(&[(0, 3, 5), (1, 2, 5), (2, 1, 5), (3, 0, 5)]);
        assert!(!clear(&wall, end(0, 0, 1), end(3, 3, 1)), "no leak");
        assert!(!clear(&wall, end(0, 0, 1), end(3, 2, 1)), "nor off it");
    }

    /// A small counter-based generator (`SplitMix64`), so the sweep below is
    /// the same on every machine.
    fn draw(n: u64, limit: u64) -> i16 {
        let mut z = n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        i16::try_from((z ^ (z >> 31)).rem_euclid(limit))
            .unwrap_or_else(|error| panic!("a small draw: {error}"))
    }

    /// The same answer by the rule's own words, with no shortcut: for every
    /// column of the box, the part of the line over it found by fractions of
    /// `whole`, and its lowest height there against the column's surface.
    fn by_the_rule(surface: &impl Fn(i32, i32) -> i32, from: End, to: End) -> bool {
        let [x0, y0, h0] = [from.x, from.y, from.height].map(i64::from);
        let [x1, y1, h1] = [to.x, to.y, to.height].map(i64::from);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let whole = 2 * dx.abs().max(1) * dy.abs().max(1);
        let height = |at: i64| h0 * whole + (h1 - h0) * at;
        // The span of the line inside one column along one axis, in `whole`s.
        let span = |start: i64, delta: i64, column: i64| -> Option<(i64, i64)> {
            if delta == 0 {
                return (column == start).then_some((0, whole));
            }
            let part = whole
                .checked_div(2 * delta.abs())
                .unwrap_or_else(|| panic!("it moves"));
            let steps = (column - start) * delta.signum();
            Some((
                ((2 * steps - 1) * part).max(0),
                ((2 * steps + 1) * part).min(whole),
            ))
        };
        let mut corners: Vec<i64> = Vec::new();
        for x in x0.min(x1)..=x0.max(x1) {
            for y in y0.min(y1)..=y0.max(y1) {
                if (x, y) == (x0, y0) || (x, y) == (x1, y1) {
                    continue;
                }
                let (Some(a), Some(b)) = (span(x0, dx, x), span(y0, dy, y)) else {
                    continue;
                };
                let (enters, leaves) = (a.0.max(b.0), a.1.min(b.1));
                if enters > leaves {
                    continue;
                }
                let [column, row] = [x, y].map(|at| {
                    i32::try_from(at).unwrap_or_else(|error| panic!("a column: {error}"))
                });
                let top = i64::from(surface(column, row)) * whole;
                if top <= height(enters).min(height(leaves)) {
                    continue;
                }
                if enters < leaves {
                    return false;
                }
                // Touched at a corner alone: it hides with the other one.
                if corners.contains(&enters) {
                    return false;
                }
                corners.push(enters);
            }
        }
        true
    }

    #[test]
    fn the_walk_is_the_rule_and_the_same_from_both_ends() {
        let mut hidden = 0;
        for case in 0..20_000_u64 {
            let n = |k: u64, limit: u64| draw(case * 8 + k, limit);
            let surface = move |x: i32, y: i32| {
                let at =
                    u64::try_from(x * 64 + y).unwrap_or_else(|error| panic!("a column: {error}"));
                i32::from(draw(case ^ (at << 32), 5))
            };
            let from = end(n(0, 14), n(1, 14), n(2, 9));
            let to = end(n(3, 14), n(4, 14), n(5, 9));
            let seen = clear(surface, from, to);
            assert_eq!(seen, clear(surface, to, from), "{case}: {from:?} {to:?}");
            assert_eq!(seen, by_the_rule(&surface, from, to), "{case}");
            hidden += i32::from(!seen);
        }
        assert!((2_000..18_000).contains(&hidden), "both answers: {hidden}");
    }

    /// Each column once, in order, the ends never, and nothing past the first
    /// that hides the line; the farthest line there is walks to its end.
    #[test]
    fn the_ground_is_asked_once_a_column() {
        let asked = RefCell::new(Vec::new());
        let ask = |x: i32, y: i32| {
            asked.borrow_mut().push((x, y));
            0
        };
        assert!(clear(ask, end(0, 0, 1), end(4, 1, 1)));
        assert_eq!(*asked.borrow(), [(1, 0), (2, 0), (2, 1), (3, 1)]);
        let wall = |x: i32, y: i32| {
            asked.borrow_mut().push((x, y));
            9
        };
        asked.borrow_mut().clear();
        assert!(!clear(wall, end(0, 0, 1), end(9, 0, 1)));
        assert_eq!(*asked.borrow(), [(1, 0)]);
        let far = (
            end(i16::MIN, i16::MIN, i16::MAX),
            end(i16::MAX, 0, i16::MAX),
        );
        assert!(clear(|_, _| i32::from(i16::MAX), far.0, far.1));
        let (low, high) = (
            end(i16::MIN, i16::MIN, i16::MIN),
            end(i16::MAX, i16::MAX, i16::MAX),
        );
        for (from, to) in [(low, high), (high, low)] {
            assert!(clear(|_, _| i32::from(i16::MIN), from, to));
            assert!(!clear(|_, _| i32::MAX, from, to));
        }
    }
}
