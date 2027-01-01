// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is heard, how well, and from roughly where (`docs/design/signals.md`,
//! section 3; `docs/design/m8-plan-ears.md`, section 2).
//!
//! # The one sum
//!
//! A sound is heard when `loudness * gain * gain`, quartered when ground stands
//! between, is at least `floor * distance squared`. Four times the floor is
//! [`Strength::Clear`] and sixteen times it [`Strength::Plain`]. Distance is
//! between the two columns, on the map, in whole voxels: a height decides only
//! whether ground stands between. Gain counts once at each end, so the sum is
//! the same from both.
//!
//! # The rough place
//!
//! The map is cut into 16 by 16 squares ([`Grid`]). What a listener gets is a
//! [`Patch`], a set of those squares: the ones in a wedge toward the sound, a
//! quarter turn wide when faint, an eighth when clear and a sixteenth when
//! plain, and the listener's own. The wedges stand on one fixed grid of sixteen
//! directions, so a stronger hearing from one place lies inside a weaker one.
//! A sound is heard from its square's middle column and never from where in the
//! square it was made, so the true square is always in the patch: the direction
//! the wedge is cut from is the direction to that very column.
//!
//! # It cannot overflow
//!
//! Every column is an `i16`, so a squared distance is under 2^33, and the sum is
//! compared multiplied out in `u128`, never divided: its two sides stay under
//! 2^76. The `saturating_` calls are the crate's way of writing arithmetic whose
//! bound is known, and none of them can saturate.
//!
//! Pure functions over whole numbers: nothing here is state. What was heard is
//! kept in [`crate::ears`].

use core::fmt;

use crate::sight::line::{End, clear};

/// How many squares the map is cut into along each side.
pub const SQUARES_ALONG: u8 = 16;

/// How loud a sound is made: the distance, in voxels, at which a plain set
/// hears it faintly over open ground in quiet air. The sum takes its square.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Loudness(u16);

impl Loudness {
    /// The loudness heard faintly as far as `voxels` away.
    #[must_use]
    pub const fn reaching(voxels: u16) -> Loudness {
        Loudness(voxels)
    }

    /// The voxels away it is heard at, faintly.
    #[must_use]
    pub const fn voxels(self) -> u16 {
        self.0
    }

    /// The loudness as the sum takes it.
    fn squared(self) -> u64 {
        u64::from(self.0).saturating_pow(2)
    }

    /// The greatest squared distance, in voxels, at which this loudness is
    /// heard at all between two aerials of these gains: over open ground in
    /// quiet air. Ground and static only shorten it.
    #[must_use]
    pub fn reach_squared(self, from: Gain, to: Gain) -> u64 {
        // The two gains are in quarters, so their product is in sixteenths.
        self.squared()
            .saturating_mul(u64::from(from.0))
            .saturating_mul(u64::from(to.0))
            >> 4
    }
}

/// How much an aerial favours one direction, in quarters: a plain round set is
/// four of them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Gain(u32);

impl Gain {
    /// A plain round set's, every way ([`Aerial::SET`]).
    pub const SET: Gain = Gain(4);
}

/// One of the eight directions a dish is set to, north along the map's `y` axis and
/// east along its `x` axis, as the playbook and the client have them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aim {
    /// Along `x`.
    East,
    /// Between `x` and `y`.
    NorthEast,
    /// Along `y`.
    North,
    /// Between `y` and `x` reversed.
    NorthWest,
    /// Against `x`.
    West,
    /// Between `x` reversed and `y` reversed.
    SouthWest,
    /// Against `y`.
    South,
    /// Between `y` reversed and `x`.
    SouthEast,
}

impl Aim {
    /// The [`Bearing::sixteenth`] that begins at the middle of the aim.
    const fn middle(self) -> u8 {
        match self {
            Aim::East => 0,
            Aim::NorthEast => 2,
            Aim::North => 4,
            Aim::NorthWest => 6,
            Aim::West => 8,
            Aim::SouthWest => 10,
            Aim::South => 12,
            Aim::SouthEast => 14,
        }
    }
}

/// An aerial's shape. It hears exactly as it speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// The same every way.
    Round,
    /// Four times the gain in the eighth of a turn it is set to, both edges
    /// counting as in, and a quarter of it every other way.
    Dish(Aim),
}

/// What a set speaks and hears through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aerial {
    /// A unit's or a Stake's own set.
    Plain(Shape),
    /// A Mast's, four times the gain of a plain one of its shape.
    Mast(Shape),
}

impl Aerial {
    /// The set every unit and Stake carries: gain 1 all round.
    pub const SET: Aerial = Aerial::Plain(Shape::Round);

    /// The gain toward a column `along` and `across` columns away. An aerial's
    /// own column is every way at once, so it is in any dish's aim.
    #[must_use]
    pub fn gain(self, along: i32, across: i32) -> Gain {
        let (mast, shape) = match self {
            Aerial::Plain(shape) => (false, shape),
            Aerial::Mast(shape) => (true, shape),
        };
        let ahead = match shape {
            Shape::Round => None,
            Shape::Dish(aim) => Some(Bearing::of(along, across).is_none_or(|bearing| {
                let past = bearing.sixteenth.wrapping_sub(aim.middle()) & 15;
                past == 0 || past == 15 || (past == 1 && bearing.on_edge)
            })),
        };
        Gain(match (mast, ahead) {
            (false, None) | (true, Some(false)) => 4,
            (false, Some(true)) | (true, None) => 16,
            (false, Some(false)) => 1,
            (true, Some(true)) => 64,
        })
    }
}

/// How much sound there must be to hear one: the quiet air's hiss, which counts
/// as 1, and any static on top.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Floor(u64);

impl Floor {
    /// Quiet air.
    pub const QUIET: Floor = Floor(1);

    /// Quiet air and this much static.
    #[must_use]
    pub fn with_static(noise: u32) -> Floor {
        Floor(u64::from(noise).saturating_add(1))
    }
}

/// How well a sound is heard, weakest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Strength {
    /// At least the floor: a quarter turn.
    Faint,
    /// At least 4 times it: an eighth.
    Clear,
    /// At least 16 times it: a sixteenth.
    Plain,
}

impl Strength {
    /// The strength's id in the hash and the snapshot. Never reused.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Strength::Faint => 1,
            Strength::Clear => 2,
            Strength::Plain => 3,
        }
    }

    /// The strength `id` names, or `None` for an id this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Strength> {
        match id {
            1 => Some(Strength::Faint),
            2 => Some(Strength::Clear),
            3 => Some(Strength::Plain),
            _ => None,
        }
    }
}

/// One sound on its way to one listener.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sound {
    from: End,
    to: End,
    /// Loudness and both gains, in sixteenths.
    made: u128,
    /// What it must reach to be faint over open ground, in sixteenths.
    needs: u128,
}

impl Sound {
    /// A sound of `loudness` made at `from` through `speaker`, and listened for
    /// at `to` through `listener`, over `floor` there.
    #[must_use]
    pub fn new(
        loudness: Loudness,
        (from, speaker): (End, Aerial),
        (to, listener): (End, Aerial),
        floor: Floor,
    ) -> Sound {
        let along = i32::from(to.x).saturating_sub(i32::from(from.x));
        let across = i32::from(to.y).saturating_sub(i32::from(from.y));
        let out = speaker.gain(along, across);
        let back = listener.gain(along.saturating_neg(), across.saturating_neg());
        Sound {
            from,
            to,
            made: u128::from(loudness.squared())
                .saturating_mul(u128::from(out.0))
                .saturating_mul(u128::from(back.0)),
            needs: u128::from(apart_squared(along, across))
                .saturating_mul(u128::from(floor.0))
                .saturating_mul(16),
        }
    }

    /// How well it is heard, with ground between or without; `None` when it is
    /// not.
    #[must_use]
    pub fn strength(&self, ground_between: bool) -> Option<Strength> {
        let needs = if ground_between {
            self.needs.saturating_mul(4)
        } else {
            self.needs
        };
        if self.made < needs {
            None
        } else if self.made < needs.saturating_mul(4) {
            Some(Strength::Faint)
        } else if self.made < needs.saturating_mul(16) {
            Some(Strength::Clear)
        } else {
            Some(Strength::Plain)
        }
    }

    /// Whether ground between would change what is heard: a sound too weak even
    /// over open ground, or so near that ground leaves it plain, needs no line.
    #[must_use]
    pub fn asks_for_a_line(&self) -> bool {
        self.strength(false) != self.strength(true)
    }

    /// How well it is heard over the ground `surface` answers
    /// ([`crate::sight::line::clear`]'s own question), which is asked last and
    /// only when it can change the answer.
    #[must_use]
    pub fn heard(&self, surface: impl Fn(i32, i32) -> i32) -> Option<Strength> {
        // Most sounds are out of reach, and are done with here.
        let open = self.strength(false)?;
        let behind = self.strength(true);
        if behind == Some(open) || clear(surface, self.from, self.to) {
            Some(open)
        } else {
            behind
        }
    }
}

/// The squared distance `along` and `across` columns away.
fn apart_squared(along: i32, across: i32) -> u64 {
    let square = |side: i32| u64::from(side.unsigned_abs()).saturating_pow(2);
    square(along).saturating_add(square(across))
}

/// Which way something lies, on the fixed grid of sixteen directions.
///
/// They are bounded by the whole-number directions (1, 0), (12, 5), (1, 1) and
/// (5, 12) and their quarter turns: 22.6 degrees where an exact sixteenth is
/// 22.5.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Bearing {
    /// The sixteenth, 0 to 15, from the `x` axis toward the `y` axis; one that
    /// begins at a bound holds it.
    sixteenth: u8,
    /// Whether it lies on that bound exactly, and so in the sixteenth before it
    /// too.
    on_edge: bool,
}

impl Bearing {
    /// The bearing of what is `along` and `across` columns away, or `None` for
    /// the same column.
    fn of(along: i32, across: i32) -> Option<Bearing> {
        let (along, across) = (i64::from(along), i64::from(across));
        // Turned by whole quarters into the first one, its first bound in it
        // and its last out.
        let (quarter, x, y) = if along > 0 && across >= 0 {
            (0, along, across)
        } else if along <= 0 && across > 0 {
            (4, across, along.saturating_neg())
        } else if along < 0 && across <= 0 {
            (8, along.saturating_neg(), across.saturating_neg())
        } else if along >= 0 && across < 0 {
            (12, across.saturating_neg(), along)
        } else {
            return None;
        };
        // How far past each inner bound: the cross product's sign.
        let past = |bound_x: i64, bound_y: i64| {
            bound_x
                .saturating_mul(y)
                .saturating_sub(bound_y.saturating_mul(x))
        };
        let (sixteenth, over) = [(3, past(5, 12)), (2, past(1, 1)), (1, past(12, 5))]
            .into_iter()
            .find(|(_, over)| *over >= 0)
            .unwrap_or((0, y));
        Some(Bearing {
            sixteenth: quarter | sixteenth,
            on_edge: over == 0,
        })
    }
}

/// A map that does not cut into 16 by 16 whole squares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UncutMap {
    /// The side that does not cut, in columns.
    pub columns: i32,
}

impl fmt::Display for UncutMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a map side of {} columns does not cut into {SQUARES_ALONG} whole squares; it must be a \
             multiple of {SQUARES_ALONG} from {SQUARES_ALONG} to {}",
            self.columns,
            i16::MAX
        )
    }
}

impl std::error::Error for UncutMap {}

/// One of the map's 256 squares: its row times 16 and its place along the row.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Square(u8);

impl Square {
    /// Square 0, at the map's origin.
    pub const FIRST: Square = Square(0);

    /// The square of this number: every number is one.
    #[must_use]
    pub const fn from_raw(raw: u8) -> Square {
        Square(raw)
    }

    /// Every square, in order.
    pub fn all() -> impl Iterator<Item = Square> {
        (0..=u8::MAX).map(Square)
    }

    /// Its number.
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }
}

/// How the map is cut into squares: how many columns each is wide and deep.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grid {
    wide: i32,
    deep: i32,
}

impl Grid {
    /// The cut of a map `size_x` by `size_y` columns.
    ///
    /// # Errors
    ///
    /// [`UncutMap`] when a side is not a whole number of squares, or is longer
    /// than a column's coordinate.
    pub fn of(size_x: i32, size_y: i32) -> Result<Grid, UncutMap> {
        let along = i32::from(SQUARES_ALONG);
        let cut = |columns: i32| {
            columns
                .checked_div(along)
                .filter(|side| {
                    *side > 0
                        && side.checked_mul(along) == Some(columns)
                        && columns <= i32::from(i16::MAX)
                })
                .ok_or(UncutMap { columns })
        };
        Ok(Grid {
            wide: cut(size_x)?,
            deep: cut(size_y)?,
        })
    }

    /// The square the column `(x, y)` is in, or `None` off the map.
    #[must_use]
    pub fn square_at(self, x: i16, y: i16) -> Option<Square> {
        let place = |at: i16, side: i32| {
            i32::from(at)
                .checked_div_euclid(side)
                .and_then(|place| u8::try_from(place).ok())
                .filter(|place| *place < SQUARES_ALONG)
        };
        let (along, row) = (place(x, self.wide)?, place(y, self.deep)?);
        Some(Square(row << 4 | along))
    }

    /// How many columns the longer side of a square is.
    #[must_use]
    pub fn side(self) -> i32 {
        self.wide.max(self.deep)
    }

    /// The column a square's sounds are heard from: its middle, or the higher
    /// of its two middle columns each way when its side is even.
    #[must_use]
    pub fn middle(self, square: Square) -> (i32, i32) {
        let at = |place: u8, side: i32| {
            i32::from(place)
                .saturating_mul(side)
                .saturating_add(side >> 1)
        };
        (at(square.0 & 15, self.wide), at(square.0 >> 4, self.deep))
    }
}

/// A set of squares: roughly where a sound came from.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Patch([u64; 4]);

impl Patch {
    /// No square.
    pub const EMPTY: Patch = Patch([0; 4]);

    /// The set whose bits these are, 64 squares a word, lowest first.
    #[must_use]
    pub const fn from_words(words: [u64; 4]) -> Patch {
        Patch(words)
    }

    /// Its bits, as [`Patch::from_words`] takes them.
    #[must_use]
    pub const fn words(self) -> [u64; 4] {
        self.0
    }

    /// The one square.
    #[must_use]
    pub const fn only(square: Square) -> Patch {
        let bit = 1_u64 << (square.0 & 63);
        Patch(match square.0 >> 6 {
            0 => [bit, 0, 0, 0],
            1 => [0, bit, 0, 0],
            2 => [0, 0, bit, 0],
            _ => [0, 0, 0, bit],
        })
    }

    /// The squares in either.
    #[must_use]
    pub fn joined(self, other: Patch) -> Patch {
        let mut words = self.0;
        for (word, other) in words.iter_mut().zip(other.0) {
            *word |= other;
        }
        Patch(words)
    }

    /// The squares in both: what two hearings of one sound say together.
    #[must_use]
    pub fn crossed(self, other: Patch) -> Patch {
        let mut words = self.0;
        for (word, other) in words.iter_mut().zip(other.0) {
            *word &= other;
        }
        Patch(words)
    }

    /// Whether it holds `square`.
    #[must_use]
    pub fn holds(self, square: Square) -> bool {
        !self.crossed(Patch::only(square)).is_empty()
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self == Patch::EMPTY
    }

    /// It without `square`.
    #[must_use]
    pub fn without(self, square: Square) -> Patch {
        self.less(Patch::only(square))
    }

    /// It without the squares of `other`.
    #[must_use]
    pub fn less(self, other: Patch) -> Patch {
        let mut words = self.0;
        for (word, gone) in words.iter_mut().zip(other.0) {
            *word &= !gone;
        }
        Patch(words)
    }

    /// The squares it holds, ascending.
    pub fn squares(self) -> impl Iterator<Item = Square> {
        self.0
            .into_iter()
            .zip([0_u8, 64, 128, 192])
            .flat_map(|(word, first)| {
                // Each step clears the lowest bit set.
                core::iter::successors(Some(word), |word| Some(word & word.wrapping_sub(1)))
                    .take_while(|word| *word != 0)
                    .filter_map(move |word| {
                        // E7: cannot miss: a word that is not 0 has its lowest bit below 64
                        let place = u8::try_from(word.trailing_zeros()).ok()?;
                        Some(Square(first | place))
                    })
            })
    }

    /// The square of it nearest its middle, ties to the lowest number: the one to
    /// name where only one can be. `None` when it holds none.
    #[must_use]
    pub fn middle(self) -> Option<Square> {
        // The middle is the sums over the count, so each distance is taken that many
        // times as long, and nothing is divided.
        let place = |square: Square| (u64::from(square.0 & 15), u64::from(square.0 >> 4));
        let count = u64::from(self.count());
        let (along, down) = self.squares().map(place).fold((0_u64, 0_u64), |sum, at| {
            (sum.0.saturating_add(at.0), sum.1.saturating_add(at.1))
        });
        // item 62: the key ends in the square's own number
        self.squares().min_by_key(|square| {
            let (x, y) = place(*square);
            let off = |at: u64, sum: u64| at.saturating_mul(count).abs_diff(sum).saturating_pow(2);
            (off(x, along).saturating_add(off(y, down)), *square)
        })
    }

    /// How many squares it holds.
    #[must_use]
    pub fn count(self) -> u32 {
        self.0
            .iter()
            .fold(0, |count, word| count.saturating_add(word.count_ones()))
    }
}

/// The sixteen directions round one listener, as the squares in each: worked
/// out once for a listener, and read once for each sound it hears.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rose {
    grid: Grid,
    x: i32,
    y: i32,
    own: Patch,
    sixteenths: [Patch; 16],
}

impl Rose {
    /// The rose round the column `(x, y)`, or `None` off the map.
    ///
    /// `within` is the greatest squared distance a square's middle may lie at,
    /// for a sound whose loudness is known to every listener
    /// ([`Loudness::reach_squared`]); `None` bounds nothing, for one whose is
    /// not. It must be no less than the reach of any sound the rose is read
    /// for, or a patch would leave the true square out.
    #[must_use]
    pub fn of(grid: Grid, x: i16, y: i16, within: Option<u64>) -> Option<Rose> {
        let own = Patch::only(grid.square_at(x, y)?);
        let (x, y) = (i32::from(x), i32::from(y));
        let mut sixteenths = [Patch::EMPTY; 16];
        for square in Square::all() {
            let (to_x, to_y) = grid.middle(square);
            let (along, across) = (to_x.saturating_sub(x), to_y.saturating_sub(y));
            if within.is_some_and(|most| apart_squared(along, across) > most) {
                continue;
            }
            let Some(bearing) = Bearing::of(along, across) else {
                continue;
            };
            let before = bearing.sixteenth.wrapping_sub(1) & 15;
            let mut put = |sixteenth: u8| {
                if let Some(patch) = sixteenths.get_mut(usize::from(sixteenth)) {
                    *patch = patch.joined(Patch::only(square));
                }
            };
            put(bearing.sixteenth);
            if bearing.on_edge {
                put(before);
            }
        }
        Some(Rose {
            grid,
            x,
            y,
            own,
            sixteenths,
        })
    }

    /// Where a sound of `strength` from `square` seems to come from: the wedge
    /// toward the square's middle, and the listener's own square. Heard on that
    /// very column, it is the listener's own square alone.
    #[must_use]
    pub fn patch(&self, square: Square, strength: Strength) -> Patch {
        let (to_x, to_y) = self.grid.middle(square);
        let Some(bearing) = Bearing::of(to_x.saturating_sub(self.x), to_y.saturating_sub(self.y))
        else {
            return self.own;
        };
        // An eighth is two sixteenths and a quarter four, on the same grid.
        let (wide, first) = match strength {
            Strength::Plain => (1, bearing.sixteenth),
            Strength::Clear => (2, bearing.sixteenth & 0b1110),
            Strength::Faint => (4, bearing.sixteenth & 0b1100),
        };
        self.sixteenths
            .iter()
            .skip(usize::from(first))
            .take(wide)
            .fold(self.own, |patch, sixteenth| patch.joined(*sixteenth))
    }
}
