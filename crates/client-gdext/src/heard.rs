// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the seat was told was heard, as patches of the ground (M8's `ears5`;
//! `docs/design/sensing.md`, sections 3.6 and 7): `GetViewResponse.heard` read and refused, each
//! square's look, the words' row under the cursor, and which patches are newly heard now.
//!
//! **It decides nothing** (AGENTS.md section 3 rule 4). Which squares, how well and how long ago are
//! the gateway's, drawn as sent: a patch is never spread, narrowed, moved or counted, and nothing
//! here says who fired. A square that several patches cover is drawn once, by the freshest, so two
//! patches of one look are one wash and an overlap is no darker, which would point at a place.
//!
//! A patch's middle is only where its sound is played from ([`HeardPatch::middle`]): no drawing and
//! no word names it.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fmt;
use std::iter::repeat;

use pharmakos_proto::gp::api::v1::HeardPatch as Sent;
use pharmakos_proto::gp::api::v1::heard_patch;

use crate::view::AgeStep;

/// How many squares the map is cut into along each side (`HeardPatch.patch`).
pub const ALONG: usize = 16;

/// How many squares a map has.
pub const SQUARES: usize = ALONG * ALONG;

/// A patch's bytes: a bit a square.
const PATCH_BYTES: usize = 32;

/// The most rows a listing may tell the seat: what it holds and what its commander hears itself
/// (`sensing.seat_ear_room` and `unit_ear_room`; `tests/heard.rs` holds the two sums equal).
pub const MOST_TOLD: usize = 144;

/// The most `unreported` rows a listing may carry. A match holds at most 300 units, each hearing 16
/// patches (`sensing.unit_ear_room`), and some 41 groups of 64 (`sensing.group_ear_room`): 7,424, and
/// this is twice that and more. The switch is a test's, and this only bounds what is held.
pub const MOST_UNREPORTED: usize = 16_000;

/// Why a page's rows of what was heard are refused, and the page with them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeardError {
    /// A patch that is not 32 bytes, with how many it was.
    Length(usize),
    /// A patch of no square.
    Empty,
    /// A kind this build has no name for, the unset one among them.
    Kind(i32),
    /// A strength this build has no name for, the unset one among them.
    Strength(i32),
    /// An age step this build has no name for, the unset one among them.
    AgeStep(i32),
    /// `now` outside a Push, which alone has one.
    NowOutsideAPush,
    /// `unreported` where no test switch is on in a Push.
    UnreportedUnasked,
    /// One patch of one kind twice, both told or both unreported.
    Twice,
    /// More rows than the seat's machines can hold.
    TooMany {
        /// Whether they are the unreported ones.
        unreported: bool,
        /// The most there may be.
        most: usize,
    },
}

impl fmt::Display for HeardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length(got) => write!(formatter, "a patch is {got} bytes, not {PATCH_BYTES}"),
            Self::Empty => write!(formatter, "a patch holds no square"),
            Self::Kind(value) => write!(formatter, "a patch is of the unknown kind {value}"),
            Self::Strength(value) => {
                write!(
                    formatter,
                    "a patch was heard with the unknown strength {value}"
                )
            }
            Self::AgeStep(value) => write!(formatter, "a patch has the unknown age step {value}"),
            Self::NowOutsideAPush => write!(formatter, "a patch is heard now and this is no Push"),
            Self::UnreportedUnasked => write!(
                formatter,
                "a patch is said to be unreported and this is no Push whose test switch is on"
            ),
            Self::Twice => write!(formatter, "one patch is told twice"),
            Self::TooMany { unreported, most } => write!(
                formatter,
                "more than {most} {} patches are listed",
                if *unreported { "unreported" } else { "told" }
            ),
        }
    }
}

impl std::error::Error for HeardError {}

/// What a patch sounded like.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    /// `GUNFIRE`.
    Gunfire,
}

impl Kind {
    fn of_wire(kind: i32) -> Result<Self, HeardError> {
        match heard_patch::Kind::try_from(kind) {
            Ok(heard_patch::Kind::Gunfire) => Ok(Self::Gunfire),
            Ok(heard_patch::Kind::Unspecified) | Err(_) => Err(HeardError::Kind(kind)),
        }
    }

    /// The wire's own lower-case spelling.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gunfire => "gunfire",
        }
    }
}

/// How well a patch was heard, worst first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Strength {
    /// `FAINT`.
    Faint,
    /// `CLEAR`.
    Clear,
    /// `PLAIN`.
    Plain,
}

impl Strength {
    fn of_wire(strength: i32) -> Result<Self, HeardError> {
        match heard_patch::Strength::try_from(strength) {
            Ok(heard_patch::Strength::Faint) => Ok(Self::Faint),
            Ok(heard_patch::Strength::Clear) => Ok(Self::Clear),
            Ok(heard_patch::Strength::Plain) => Ok(Self::Plain),
            Ok(heard_patch::Strength::Unspecified) | Err(_) => Err(HeardError::Strength(strength)),
        }
    }

    /// The wire's own lower-case spelling.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Faint => "faint",
            Self::Clear => "clear",
            Self::Plain => "plain",
        }
    }
}

/// A set of the map's squares, a bit each, as sent: never empty.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Patch([u8; PATCH_BYTES]);

impl Patch {
    /// The patch the wire's bytes are.
    ///
    /// # Errors
    ///
    /// [`HeardError::Length`] and [`HeardError::Empty`].
    pub fn of_wire(bytes: &[u8]) -> Result<Self, HeardError> {
        let bytes =
            <[u8; PATCH_BYTES]>::try_from(bytes).map_err(|_| HeardError::Length(bytes.len()))?;
        if bytes == [0; PATCH_BYTES] {
            return Err(HeardError::Empty);
        }
        Ok(Self(bytes))
    }

    /// Whether each of the map's squares is in it, along x and then y from the lowest of each.
    pub fn covers(&self) -> impl Iterator<Item = bool> + '_ {
        self.0.iter().flat_map(|byte| {
            (0..u8::BITS)
                .zip(repeat(byte))
                .map(|(bit, byte)| byte >> bit & 1 == 1)
        })
    }

    /// Whether the square `along` x and `up` y is in it.
    #[must_use]
    pub fn holds(&self, along: usize, up: usize) -> bool {
        along < ALONG && self.covers().nth(up * ALONG + along) == Some(true)
    }

    /// Whether it and `other` share a square.
    fn touches(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).any(|(one, two)| one & two != 0)
    }

    /// Its middle, in squares along x and up y from the map's corner.
    fn middle(&self) -> [f32; 2] {
        let (mut count, mut along, mut up) = (0.0_f32, 0.0_f32, 0.0_f32);
        for (square, _) in self.covers().enumerate().filter(|(_, held)| *held) {
            count += 1.0;
            along += (square & (ALONG - 1)) as f32 + 0.5;
            up += (square >> ALONG.trailing_zeros()) as f32 + 0.5;
        }
        [along / count, up / count]
    }
}

/// One patch the seat was told of, or, with the test switch on, was not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HeardPatch {
    /// What it sounded like.
    pub kind: Kind,
    /// The squares it may have come from.
    pub patch: Patch,
    /// How well it was heard, at best.
    pub strength: Strength,
    /// How long ago it was last heard, in the steps the gateway draws an age by.
    pub step: AgeStep,
    /// Whether it was heard in the last ten seconds of a Push.
    pub now: bool,
    /// Whether the seat was not told, which only the gateway's test switch sends.
    pub unreported: bool,
}

impl HeardPatch {
    /// A row as sent, in a Push or not, with the test switch on or not.
    ///
    /// # Errors
    ///
    /// The [`HeardError`] of what the schema tells a decoder to refuse.
    pub fn of_wire(row: &Sent, in_push: bool, switch_on: bool) -> Result<Self, HeardError> {
        if row.now && !in_push {
            return Err(HeardError::NowOutsideAPush);
        }
        if row.unreported && !(in_push && switch_on) {
            return Err(HeardError::UnreportedUnasked);
        }
        Ok(Self {
            kind: Kind::of_wire(row.kind)?,
            patch: Patch::of_wire(&row.patch)?,
            strength: Strength::of_wire(row.strength)?,
            step: AgeStep::of_wire(row.age_step).ok_or(HeardError::AgeStep(row.age_step))?,
            now: row.now,
            unreported: row.unreported,
        })
    }

    /// How it is drawn: 1 where it was heard in the last ten seconds, then 2 to 5 by the steps of
    /// its age, freshest first ([`Look`]).
    const fn look(&self) -> Look {
        if self.now {
            return 1;
        }
        match self.step {
            AgeStep::Fresh => 2,
            AgeStep::AMinute => 3,
            AgeStep::ThreeMinutes => 4,
            AgeStep::Older => 5,
        }
    }

    /// The column in the middle of its patch, on a map `extent` columns along x and y: where its
    /// sound is played from, and nothing else's place.
    #[must_use]
    pub fn middle(&self, extent: [u32; 2]) -> [i32; 2] {
        let [along, up] = self.patch.middle();
        let [wide, deep] = extent.map(|side| side as f32 / ALONG as f32);
        [(along * wide) as i32, (up * deep) as i32]
    }
}

/// A page's `rows` as sent, in a Push or not, with the test switch on or not.
///
/// # Errors
///
/// As [`HeardPatch::of_wire`], of the first refused.
pub fn read(rows: &[Sent], in_push: bool, switch_on: bool) -> Result<Vec<HeardPatch>, HeardError> {
    rows.iter()
        .map(|row| HeardPatch::of_wire(row, in_push, switch_on))
        .collect()
}

/// How a square is drawn: 0 for not at all, 1 for heard in the last ten seconds, and 2 to 5 for the
/// four steps of an age, freshest first. `scripts/heard.gd`'s shares are in this order.
pub type Look = u8;

/// Each of the map's squares' look, among the `rows` that are `unreported` or among those that are
/// not: the freshest of those that cover it, along x and then y from the lowest of each.
#[must_use]
pub fn wash(rows: &[HeardPatch], unreported: bool) -> [Look; SQUARES] {
    let mut looks: [Look; SQUARES] = [0; SQUARES];
    for row in rows.iter().filter(|row| row.unreported == unreported) {
        let look = row.look();
        for (square, held) in looks.iter_mut().zip(row.patch.covers()) {
            if held && (*square == 0 || look < *square) {
                *square = look;
            }
        }
    }
    looks
}

/// The one of `rows` to say where the cursor is over the square `along` x and `up` y, among those
/// that are `unreported` or those that are not: the freshest there, and of two alike the better
/// heard. One is said and never how many there are.
#[must_use]
pub fn said_at(
    rows: &[HeardPatch],
    [along, up]: [usize; 2],
    unreported: bool,
) -> Option<&HeardPatch> {
    rows.iter()
        .filter(|row| row.unreported == unreported && row.patch.holds(along, up))
        .min_by_key(|row| (row.look(), Reverse(row.strength)))
}

/// Refuses a listing's `rows` so far, joined over its pages, past the most there may be or with one
/// told twice.
///
/// # Errors
///
/// [`HeardError::TooMany`] and [`HeardError::Twice`].
pub fn check_listing<'a>(
    rows: impl Iterator<Item = &'a HeardPatch> + Clone,
) -> Result<(), HeardError> {
    for (unreported, most) in [(false, MOST_TOLD), (true, MOST_UNREPORTED)] {
        let listed = rows.clone().filter(|row| row.unreported == unreported);
        if listed.count() > most {
            return Err(HeardError::TooMany { unreported, most });
        }
    }
    let mut told = BTreeSet::new();
    for row in rows {
        if !told.insert((row.unreported, row.kind, row.patch)) {
            return Err(HeardError::Twice);
        }
    }
    Ok(())
}

/// Those of `rows`, a complete view's, that begin to be heard now: told, heard in the last ten
/// seconds, and neither so in the view `before` nor in the place of one that was. A patch of
/// `before` that no row of `rows` is any longer has narrowed, or moved with the commander's own
/// hearing, into the row that shares a square with it. So a new noise that begins beside one that ends,
/// in the same view, is silent: the two cannot be told apart by what is sent.
#[must_use]
pub fn begun<'a>(before: &[HeardPatch], rows: &'a [HeardPatch]) -> Vec<&'a HeardPatch> {
    let is_now = |row: &&HeardPatch| row.now && !row.unreported;
    let same = |one: &HeardPatch, two: &HeardPatch| (one.kind, one.patch) == (two.kind, two.patch);
    let was: Vec<&HeardPatch> = before.iter().filter(is_now).collect();
    let replaced: Vec<&&HeardPatch> = was
        .iter()
        .filter(|old| !rows.iter().any(|row| !row.unreported && same(old, row)))
        .collect();
    rows.iter()
        .filter(is_now)
        .filter(|row| !was.iter().any(|old| same(old, row)))
        .filter(|row| {
            !replaced
                .iter()
                .any(|old| old.kind == row.kind && old.patch.touches(&row.patch))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        ALONG, HeardError, HeardPatch, Kind, MOST_TOLD, MOST_UNREPORTED, PATCH_BYTES, Patch, Sent,
        Strength, begun, check_listing, said_at, wash,
    };
    use crate::view::AgeStep;

    /// The patch of `squares`, each its number.
    fn patch(squares: &[usize]) -> Patch {
        let mut bytes = [0_u8; PATCH_BYTES];
        for square in squares {
            *bytes.get_mut(square >> 3).expect("on the map") |= 1 << (square & 7);
        }
        Patch::of_wire(&bytes).expect("a patch")
    }

    /// A told row of `squares`, heard now and faintly.
    fn now(squares: &[usize]) -> HeardPatch {
        HeardPatch {
            kind: Kind::Gunfire,
            patch: patch(squares),
            strength: Strength::Faint,
            step: AgeStep::Fresh,
            now: true,
            unreported: false,
        }
    }

    fn aged(squares: &[usize], step: AgeStep) -> HeardPatch {
        HeardPatch {
            now: false,
            step,
            ..now(squares)
        }
    }

    fn sent() -> Sent {
        Sent {
            kind: 1,
            patch: patch(&[17 * 8]).0.to_vec(),
            strength: 1,
            age_step: 1,
            now: false,
            unreported: false,
        }
    }

    /// A page's row is refused, each for its own reason, where the schema tells a decoder to.
    #[test]
    fn each_refusal_has_its_own_error() {
        let refused = |change: &dyn Fn(&mut Sent), in_push, switch_on| {
            let mut row = sent();
            change(&mut row);
            HeardPatch::of_wire(&row, in_push, switch_on).expect_err("refused")
        };
        let short = |row: &mut Sent| row.patch.truncate(31);
        let long = |row: &mut Sent| row.patch.push(0);
        let none = |row: &mut Sent| row.patch.clear();
        assert_eq!(refused(&short, true, false), HeardError::Length(31));
        assert_eq!(refused(&long, true, false), HeardError::Length(33));
        assert_eq!(refused(&none, true, false), HeardError::Length(0));
        let empty = |row: &mut Sent| row.patch.fill(0);
        assert_eq!(refused(&empty, true, false), HeardError::Empty);
        for value in [0, 2, -1] {
            let kind = |row: &mut Sent| row.kind = value;
            assert_eq!(refused(&kind, true, false), HeardError::Kind(value));
        }
        for value in [0, 4, -1] {
            let strength = |row: &mut Sent| row.strength = value;
            assert_eq!(refused(&strength, true, false), HeardError::Strength(value));
        }
        for value in [0, 5, -1] {
            let step = |row: &mut Sent| row.age_step = value;
            assert_eq!(refused(&step, true, false), HeardError::AgeStep(value));
        }
        let now = |row: &mut Sent| row.now = true;
        assert_eq!(refused(&now, false, false), HeardError::NowOutsideAPush);
        let unreported = |row: &mut Sent| row.unreported = true;
        for (in_push, switch_on) in [(true, false), (false, true), (false, false)] {
            assert_eq!(
                refused(&unreported, in_push, switch_on),
                HeardError::UnreportedUnasked
            );
        }
        let row = HeardPatch::of_wire(&sent(), false, false).expect("a row");
        assert_eq!(row, aged(&[17 * 8], AgeStep::Fresh));
    }

    /// A listing past the most a seat's machines hold is refused, and so is one patch twice; an
    /// unreported row may repeat a told one's patch.
    #[test]
    fn a_listing_past_the_cap_or_told_twice_is_refused() {
        let rows = |count: usize, unreported| -> Vec<HeardPatch> {
            (1..=count)
                .map(|number| {
                    // Each its own set of squares: the number in binary.
                    let squares: Vec<usize> =
                        (0..16).filter(|bit| number >> bit & 1 == 1).collect();
                    HeardPatch {
                        unreported,
                        ..now(&squares)
                    }
                })
                .collect()
        };
        for (most, unreported) in [(MOST_TOLD, false), (MOST_UNREPORTED, true)] {
            assert_eq!(check_listing(rows(most, unreported).iter()), Ok(()));
            assert_eq!(
                check_listing(rows(most + 1, unreported).iter()),
                Err(HeardError::TooMany { unreported, most })
            );
        }
        let one = now(&[3]);
        let faded = aged(&[3], AgeStep::Older);
        assert_eq!(check_listing([one, faded].iter()), Err(HeardError::Twice));
        let untold = HeardPatch {
            unreported: true,
            ..one
        };
        assert_eq!(check_listing([one, untold].iter()), Ok(()));
        assert_eq!(
            check_listing([untold, untold].iter()),
            Err(HeardError::Twice)
        );
    }

    /// Every square of a patch has one look and no other square has any, however broad it is; and
    /// of two patches over one square the freshest is drawn, once.
    #[test]
    fn a_patch_is_drawn_whole_and_unmarked() {
        let squares: Vec<usize> = (0..256).filter(|square| square % 3 == 0).collect();
        for (row, look) in [
            (now(&squares), 1),
            (aged(&squares, AgeStep::Fresh), 2),
            (aged(&squares, AgeStep::AMinute), 3),
            (aged(&squares, AgeStep::ThreeMinutes), 4),
            (aged(&squares, AgeStep::Older), 5),
        ] {
            let looks = wash(&[row], false);
            for (square, drawn) in looks.iter().enumerate() {
                let held = squares.contains(&square);
                assert_eq!(*drawn, if held { look } else { 0 }, "square {square}");
            }
            assert_eq!(wash(&[row], true), [0; 256], "and on its own layer alone");
        }
        let (old, new) = (aged(&[1, 2, 3], AgeStep::Older), now(&[3, 4]));
        let either = wash(&[new, old], false);
        assert_eq!(either, wash(&[old, new], false));
        assert_eq!(either.get(..6), Some(&[0, 5, 5, 1, 1, 0][..]));
        assert_eq!(
            wash(&[now(&[3]), now(&[2, 3, 4])], false),
            wash(&[now(&[2, 3, 4])], false),
            "one patch over another of its look is no darker"
        );
    }

    /// The words are of the freshest patch under the cursor, the better heard of two alike.
    #[test]
    fn the_freshest_patch_under_the_cursor_is_said() {
        let square = |square: usize| [square % ALONG, square >> 4];
        let old = HeardPatch {
            strength: Strength::Plain,
            ..aged(&[20, 21], AgeStep::Older)
        };
        let faint = now(&[21, 22]);
        let clear = HeardPatch {
            strength: Strength::Clear,
            ..now(&[22])
        };
        let untold = HeardPatch {
            unreported: true,
            ..now(&[40])
        };
        let rows = [faint, clear, old, untold];
        let said = |at| said_at(&rows, square(at), false);
        assert_eq!(said(20), Some(&old));
        assert_eq!(said(21), Some(&faint));
        assert_eq!(said(22), Some(&clear));
        assert_eq!(said(40), None);
        assert_eq!(said_at(&rows, square(40), true), Some(&untold));
        assert_eq!(said_at(&rows, [16, 0], false), None, "off the map");
        assert_eq!(said_at(&rows, [0, 16], false), None, "off the map");
    }

    /// A patch is played from its middle, on a map of any size.
    #[test]
    fn the_middle_of_a_patch_is_where_it_is_heard() {
        let map = [384, 384];
        assert_eq!(now(&[0]).middle(map), [12, 12]);
        assert_eq!(now(&[8 * 16 + 8]).middle(map), [204, 204]);
        assert_eq!(now(&[0, 1, 16, 17]).middle(map), [24, 24]);
        assert_eq!(now(&[255]).middle([160, 320]), [155, 310]);
    }

    /// What begins to be heard: a new patch, and one heard again after a silence; not one still
    /// heard, one that narrowed, one that is not heard now, or one the seat was not told of.
    #[test]
    fn a_noise_begins_once() {
        let broad = now(&[1, 2, 3, 4]);
        let begins = |before: &[HeardPatch], rows: &[HeardPatch]| -> Vec<Patch> {
            begun(before, rows).iter().map(|row| row.patch).collect()
        };
        assert_eq!(begins(&[], &[broad]), [broad.patch]);
        assert!(begins(&[broad], &[broad]).is_empty(), "it goes on");
        let narrow = now(&[2, 3]);
        assert!(begins(&[broad], &[narrow]).is_empty(), "it narrowed");
        assert!(begins(&[narrow], &[broad]).is_empty(), "and back");
        assert_eq!(
            begins(&[broad], &[broad, narrow]),
            [narrow.patch],
            "another inside it, which goes on"
        );
        let quiet = aged(&[1, 2, 3, 4], AgeStep::Fresh);
        assert!(begins(&[broad], &[quiet]).is_empty(), "it stopped");
        assert!(begins(&[], &[quiet]).is_empty(), "over ten seconds ago");
        assert_eq!(
            begins(&[quiet], &[broad]),
            [broad.patch],
            "it goes on again"
        );
        let untold = HeardPatch {
            unreported: true,
            ..broad
        };
        assert!(begins(&[], &[untold]).is_empty(), "not told");
        assert_eq!(begins(&[untold], &[broad]), [broad.patch], "told at last");
    }
}
