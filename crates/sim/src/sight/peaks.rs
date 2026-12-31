// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The highest top of each block of columns, and the walk of a line of sight
//! that steps over every block it passes clear above.
//!
//! The answer is [`super::line::clear`]'s own, always: a block is stepped over
//! only when no column of it can stand above the line anywhere over the block,
//! so asking them one by one would have found nothing. Leaving it, the walk
//! stands where the walk of columns stands, and asks the two columns beside a
//! corner as that one does, whichever blocks they are in. Columns are asked one
//! by one in the blocks that are not stepped over.
//!
//! # Derived, and never hashed or saved
//!
//! [`Peaks`] is a pure function of the tops of one [`Surface`], which holds it and
//! writes it with every top it writes. A restore reads the tops from the voxels
//! again ([`Surface::refresh_all`]), and these with them.
//!
//! [`Surface`]: crate::pathing::surface::Surface
//! [`Surface::refresh_all`]: crate::pathing::surface::Surface::refresh_all

use super::line::End;
use crate::reserved::Reserved;

/// A small block's side is two to this power of columns.
const SMALL: u32 = 3;

/// A large block's. A chunk's side is whole blocks of it
/// (`a_chunk_is_whole_blocks`), so what a changed chunk moves is in the blocks of
/// that chunk alone.
const LARGE: u32 = 5;

/// How many small blocks a large one is wide, as a power of two.
const SMALL_IN_LARGE: u32 = LARGE - SMALL;

/// The surface of a block nobody can answer for: above every line, whose ends are
/// `i16`s, so no line steps over it.
const ABOVE_ALL: i32 = 1 << 15;

/// A crossing no line reaches, and far from where a sum would wrap.
const NEVER: i64 = i64::MAX >> 1;

/// The two sizes of block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    /// 8 columns by 8.
    Small,
    /// 32 by 32.
    Large,
}

impl Size {
    /// The power of two its side is.
    const fn shift(self) -> u32 {
        match self {
            Size::Small => SMALL,
            Size::Large => LARGE,
        }
    }
}

/// The highest top of each block of a map, `-1` where all of it is air.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Peaks {
    /// The map's sides in small blocks, and in large.
    small_wide: i32,
    large_wide: i32,
    small: Reserved<i16>,
    large: Reserved<i16>,
}

/// Why there are no [`Peaks`] of a map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PeaksError {
    /// A side is not a whole number of large blocks, or is none.
    NotWholeBlocks {
        /// The side, in columns.
        side: i32,
    },
}

/// How many blocks of side `1 << shift` cover `columns`.
const fn blocks(columns: i32, shift: u32) -> i32 {
    columns.saturating_add((1 << shift) - 1) >> shift
}

/// A row of blocks and a place in it, as one index.
fn index(wide: i32, across: i32, down: i32) -> Option<usize> {
    // A map's sides are `i16`s' worth of columns, so no index of one wraps.
    usize::try_from(down.wrapping_mul(wide).wrapping_add(across)).ok()
}

impl Peaks {
    /// The peaks of a map of `size_x` columns by `size_y`, all of it air.
    ///
    /// # Errors
    ///
    /// [`PeaksError`], for a side of which the large blocks are not a whole number.
    pub fn new(size_x: i32, size_y: i32) -> Result<Peaks, PeaksError> {
        for side in [size_x, size_y] {
            if side <= 0 || side & ((1 << LARGE) - 1) != 0 {
                return Err(PeaksError::NotWholeBlocks { side });
            }
        }
        let room = |shift: u32| {
            index(size_x >> shift, 0, size_y >> shift)
                .ok_or(PeaksError::NotWholeBlocks { side: size_x })
        };
        let (small, large) = (room(SMALL)?, room(LARGE)?);
        Ok(Peaks {
            small_wide: size_x >> SMALL,
            large_wide: size_x >> LARGE,
            small: vec![-1; small].into(),
            large: vec![-1; large].into(),
        })
    }

    /// The surface of the highest column in the block of `size` that is `across` and
    /// `down` of them from the map's corner, which must be on it.
    #[must_use]
    pub fn surface_of(&self, size: Size, across: i32, down: i32) -> i32 {
        let (rows, wide) = match size {
            Size::Small => (&self.small, self.small_wide),
            Size::Large => (&self.large, self.large_wide),
        };
        index(wide, across, down)
            .and_then(|at| rows.get(at))
            // E7: rule: a block nobody can answer for is above every line, so none steps over it
            .map_or(ABOVE_ALL, |top| i32::from(*top).saturating_add(1))
    }

    /// The column `(x, y)` went from top `before` to `after`, `tops` giving every
    /// column's as it now is, `-1` off the map.
    pub(crate) fn moved(
        &mut self,
        (x, y): (i32, i32),
        (before, after): (i16, i16),
        tops: impl Fn(i32, i32) -> i16,
    ) {
        let (bx, by) = (x >> SMALL, y >> SMALL);
        let (Some(small), Some(large)) = (
            index(self.small_wide, bx, by),
            index(self.large_wide, x >> LARGE, y >> LARGE),
        ) else {
            return;
        };
        let highest = |rows: &Reserved<i16>, at: usize| rows.get(at).copied();
        let (Some(held), Some(over)) = (highest(&self.small, small), highest(&self.large, large))
        else {
            return;
        };
        if after < before && before >= held {
            self.read_small(bx, by, &tops);
            if held >= over {
                self.read_large(x >> LARGE, y >> LARGE);
            }
        } else if after > held {
            if let Some(slot) = self.small.get_mut(small) {
                *slot = after;
            }
            if after > over
                && let Some(slot) = self.large.get_mut(large)
            {
                *slot = after;
            }
        }
    }

    /// Read every block again that holds a column from `(x0, y0)` to one short of
    /// `(x1, y1)`.
    pub fn read(
        &mut self,
        (x0, y0): (i32, i32),
        (x1, y1): (i32, i32),
        tops: impl Fn(i32, i32) -> i16,
    ) {
        for by in y0 >> SMALL..blocks(y1, SMALL) {
            for bx in x0 >> SMALL..blocks(x1, SMALL) {
                self.read_small(bx, by, &tops);
            }
        }
        for by in y0 >> LARGE..blocks(y1, LARGE) {
            for bx in x0 >> LARGE..blocks(x1, LARGE) {
                self.read_large(bx, by);
            }
        }
    }

    /// Read one small block from the tops of its columns.
    fn read_small(&mut self, bx: i32, by: i32, tops: &impl Fn(i32, i32) -> i16) {
        let side = 1 << SMALL;
        let mut highest = -1;
        for y in (0..side).map(|dy| (by << SMALL).saturating_add(dy)) {
            for x in (0..side).map(|dx| (bx << SMALL).saturating_add(dx)) {
                highest = tops(x, y).max(highest);
            }
        }
        if let Some(slot) = index(self.small_wide, bx, by).and_then(|at| self.small.get_mut(at)) {
            *slot = highest;
        }
    }

    /// Read one large block from its small ones.
    fn read_large(&mut self, bx: i32, by: i32) {
        let side = 1 << SMALL_IN_LARGE;
        let mut highest = -1;
        for y in (0..side).map(|dy| (by << SMALL_IN_LARGE).saturating_add(dy)) {
            for x in (0..side).map(|dx| (bx << SMALL_IN_LARGE).saturating_add(dx)) {
                let held = index(self.small_wide, x, y).and_then(|at| self.small.get(at));
                highest = held.copied().unwrap_or(-1).max(highest);
            }
        }
        if let Some(slot) = index(self.large_wide, bx, by).and_then(|at| self.large.get_mut(at)) {
            *slot = highest;
        }
    }
}

/// A line, its places in the unit [`super::line::clear`] uses, in which every
/// crossing is a whole number: along the axis that runs `along` columns, the `n`th
/// is at `across * (2n + 1)`.
///
/// Its sums are written `wrapping_`, and none of them wraps: an end is three `i16`s, so
/// the whole line is under 2^34, no crossing asked of is past a block beyond it, and
/// a height, scaled, is under 2^51. Saturating, they made the walk a sixth longer.
struct Line {
    from: (i32, i32),
    step: (i32, i32),
    /// Half of how far apart two crossings are, along each axis.
    half: (i64, i64),
    /// The whole line.
    whole: i64,
    /// Its height at its start, and what it rises, both scaled.
    start: i64,
    rise: i64,
    /// What counts the crossings along each axis.
    count: (Count, Count),
}

/// Where a walk by columns, or by blocks of one size, stands on its line.
struct Cells {
    /// The column or block, counted in its own size.
    x: i32,
    y: i32,
    /// The next crossing into another along each axis, and how far apart they are.
    next: (i64, i64),
    apart: (i64, i64),
}

impl Cells {
    /// Cross where the line leaves, along both axes at a corner.
    fn cross(&mut self, step: (i32, i32), leaves: i64) {
        if self.next.0 == leaves {
            self.x = self.x.wrapping_add(step.0);
            self.next.0 = self.next.0.wrapping_add(self.apart.0);
        }
        if self.next.1 == leaves {
            self.y = self.y.wrapping_add(step.1);
            self.next.1 = self.next.1.wrapping_add(self.apart.1);
        }
    }
}

/// Counts the crossings along one axis, which lie `half` along the line and then every
/// two of it. A walk asks at each block it goes into, so the division is done once a
/// line and its answer multiplied with after.
struct Count {
    half: i64,
    apart: i64,
    /// 2^32 over `apart`, rounded down.
    share: i64,
}

impl Count {
    /// `half` is at least 1.
    fn of(half: i64) -> Count {
        let apart = half.wrapping_mul(2);
        Count {
            half,
            apart,
            share: (1_i64 << 32).div_euclid(apart.max(1)),
        }
    }

    /// How many there are up to `at`, and it included.
    fn up_to(&self, at: i64) -> i64 {
        let along = at.wrapping_add(self.half);
        if along >= 1 << 31 {
            // A line longer than any map's.
            return along.div_euclid(self.apart.max(1));
        }
        // The share is short by less than one part of 2^32, and `along` is under 2^31,
        // so this is short by one at most.
        let count = along.wrapping_mul(self.share) >> 32;
        let past = along.wrapping_sub(count.wrapping_mul(self.apart)) >= self.apart;
        count.wrapping_add(i64::from(past))
    }
}

impl Line {
    fn new(from: End, to: End) -> Line {
        let (x0, y0) = (i32::from(from.x), i32::from(from.y));
        let (x1, y1) = (i32::from(to.x), i32::from(to.y));
        let wide = i64::from(x1.saturating_sub(x0).abs()).max(1);
        let deep = i64::from(y1.saturating_sub(y0).abs()).max(1);
        let whole = wide.saturating_mul(deep).saturating_mul(2);
        Line {
            from: (x0, y0),
            step: (
                x1.saturating_sub(x0).signum(),
                y1.saturating_sub(y0).signum(),
            ),
            half: (deep, wide),
            whole,
            start: i64::from(from.height).saturating_mul(whole),
            rise: i64::from(to.height).saturating_sub(i64::from(from.height)),
            count: (Count::of(deep), Count::of(wide)),
        }
    }

    /// The columns, or the blocks of side `1 << shift`, from the place `at`, which is
    /// the line's start or a crossing already made.
    fn cells(&self, shift: u32, at: i64) -> Cells {
        let axis = |from: i32, step: i32, half: i64, count: &Count| {
            if step == 0 {
                return (from >> shift, NEVER);
            }
            let crossed = count.up_to(at);
            // E7: cannot miss: no more than the columns between two ends, which are `i16`s
            let column =
                from.saturating_add(step.saturating_mul(i32::try_from(crossed).unwrap_or(0)));
            let within = column & ((1 << shift) - 1);
            let left = if step < 0 {
                within
            } else {
                ((1 << shift) - 1) - within
            };
            let more = crossed.saturating_add(i64::from(left)).saturating_mul(2);
            (column >> shift, half.saturating_mul(more.saturating_add(1)))
        };
        let (x, next_x) = axis(self.from.0, self.step.0, self.half.0, &self.count.0);
        let (y, next_y) = axis(self.from.1, self.step.1, self.half.1, &self.count.1);
        Cells {
            x,
            y,
            next: (next_x, next_y),
            apart: (self.half.0 << (shift + 1), self.half.1 << (shift + 1)),
        }
    }

    /// Whether ground whose surface is `surface` stands above the line somewhere from
    /// `entered` to `leaves`: the line is straight, so it is lowest at one of them.
    fn hides(&self, surface: i32, entered: i64, leaves: i64) -> bool {
        let lowest = if self.rise < 0 { leaves } else { entered };
        i64::from(surface).wrapping_mul(self.whole)
            > self.start.wrapping_add(self.rise.wrapping_mul(lowest))
    }

    /// Whether both columns beside a corner the line crosses at `at` stand above it,
    /// `(x, y)` being the column it leaves.
    fn corner_hides(
        &self,
        (x, y): (i32, i32),
        at: i64,
        surface: &impl Fn(i32, i32) -> i32,
    ) -> bool {
        self.hides(surface(x.saturating_add(self.step.0), y), at, at)
            && self.hides(surface(x, y.saturating_add(self.step.1)), at, at)
    }

    /// Whether the line is clear from `entered` to `until`, column by column, as
    /// [`super::line::clear`] walks it. Both are crossings, or the line's ends.
    fn by_columns(
        &self,
        mut entered: i64,
        until: i64,
        surface: &impl Fn(i32, i32) -> i32,
        read: &mut u32,
    ) -> bool {
        let mut at = self.cells(0, entered);
        loop {
            let leaves = at.next.0.min(at.next.1);
            if leaves >= self.whole {
                // The column the line ends in, which hides nothing.
                return true;
            }
            *read = read.wrapping_add(1);
            if entered > 0 && self.hides(surface(at.x, at.y), entered, leaves) {
                return false;
            }
            if at.next.0 == at.next.1 {
                *read = read.wrapping_add(CORNER);
                if self.corner_hides((at.x, at.y), leaves, surface) {
                    return false;
                }
            }
            if leaves >= until {
                return true;
            }
            at.cross(self.step, leaves);
            entered = leaves;
        }
    }

    /// The same, block by block of `size`, a block being stepped over where nothing in
    /// it stands above the line, and walked in smaller steps where something may.
    fn by_blocks(
        &self,
        size: Size,
        mut entered: i64,
        until: i64,
        surface: &impl Fn(i32, i32) -> i32,
        highest: &impl Fn(Size, i32, i32) -> i32,
        read: &mut u32,
    ) -> bool {
        let shift = size.shift();
        let mut at = self.cells(shift, entered);
        loop {
            let leaves = at.next.0.min(at.next.1).min(until);
            *read = read.wrapping_add(1);
            if self.hides(highest(size, at.x, at.y), entered, leaves) {
                let clear = match size {
                    Size::Large => {
                        self.by_blocks(Size::Small, entered, leaves, surface, highest, read)
                    }
                    Size::Small => self.by_columns(entered, leaves, surface, read),
                };
                if !clear {
                    return false;
                }
            } else if at.next.0 == at.next.1 && leaves < self.whole {
                // Where it leaves by a corner of the block, both columns beside it are
                // in others. At a corner of columns on the block's side one of them is
                // in this block, and hides nothing.
                let last = |cell: i32, step: i32| {
                    let first = cell << shift;
                    if step < 0 {
                        first
                    } else {
                        first | ((1 << shift) - 1)
                    }
                };
                let column = (last(at.x, self.step.0), last(at.y, self.step.1));
                *read = read.wrapping_add(CORNER);
                if self.corner_hides(column, leaves, surface) {
                    return false;
                }
            }
            if leaves >= until {
                return true;
            }
            at.cross(self.step, leaves);
            entered = leaves;
        }
    }
}

/// What walking a line came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Walk {
    /// Whether the ground leaves it clear.
    pub clear: bool,
    /// What was read to find out: the blocks and columns gone through, and two
    /// for each corner asked about. A function of the ground and the line alone, so
    /// it may decide what a tick has time for.
    pub read: u32,
}

/// What a corner counts as: the two columns beside it.
const CORNER: u32 = 2;

/// Whether the ground leaves the line from `from` to `to` clear:
/// [`super::line::clear`]'s answer, by blocks, and what it took.
///
/// `surface` answers the height of a column's top surface, and `highest` the
/// highest of them in a block, counted in blocks of its size. Both ends must be on the
/// map the two answer for; every column and block asked of then is.
#[must_use]
pub fn walk(
    surface: impl Fn(i32, i32) -> i32,
    highest: impl Fn(Size, i32, i32) -> i32,
    from: End,
    to: End,
) -> Walk {
    let line = Line::new(from, to);
    let mut read = 0;
    let clear = line.by_blocks(Size::Large, 0, line.whole, &surface, &highest, &mut read);
    Walk { clear, read }
}

#[cfg(test)]
mod tests {
    use super::{ABOVE_ALL, Count, LARGE, Peaks, PeaksError, SMALL, Size};
    use crate::voxels::CHUNK_EDGE;

    /// So a chunk's blocks are its own, and reading them again is enough.
    #[test]
    fn a_chunk_is_whole_blocks() {
        const { assert!(SMALL < LARGE) };
        assert_eq!(CHUNK_EDGE.rem_euclid(1 << LARGE), 0);
    }

    /// A map with part of a block at its edge would have columns no block answers for.
    #[test]
    fn a_side_that_is_not_whole_blocks_is_refused() {
        for side in [-32, 0, 1, 31, 33, 48, i32::MAX] {
            let refused = Err(PeaksError::NotWholeBlocks { side });
            assert_eq!(Peaks::new(side, 64), refused);
            assert_eq!(Peaks::new(64, side), refused);
        }
        for side in [32, 64, 384] {
            assert!(Peaks::new(side, 32).is_ok_and(|peaks| {
                peaks.surface_of(Size::Large, 0, 0) == 0
                    // Off the map no line steps over anything, however high it is.
                    && peaks.surface_of(Size::Small, -1, 0) == ABOVE_ALL
                    && ABOVE_ALL > i32::from(i16::MAX)
            }));
        }
    }

    /// The count is the division's own answer, on either side of every crossing.
    #[test]
    fn crossings_are_counted_as_a_division_counts_them() {
        let halves = (1..400).chain([1_023, 4_097, 65_534, 65_535]);
        for half in halves {
            let count = Count::of(half);
            let ends = [1 << 31, 1 << 33].map(|end: i64| end.div_euclid(2 * half));
            let near = |n: i64| (n - 3).max(0)..n + 3;
            for n in (0..400).chain(near(ends[0])).chain(near(ends[1])) {
                for at in [-1, 0, 1].map(|off| half * (2 * n + 1) + off) {
                    assert_eq!(
                        count.up_to(at),
                        (at + half).div_euclid(2 * half),
                        "{half}, {at}"
                    );
                }
            }
        }
    }
}
