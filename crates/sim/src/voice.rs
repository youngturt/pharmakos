// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How loud a set speaks, on which beat, and in what order the sets of one seat
//! take their turns (`docs/design/m8-plan-voices.md`, section 2).
//!
//! Who hears a voice, and how well, is [`crate::air`]'s one sum. This asks it, and
//! has no second one: the loudness of a call is found by asking the sum itself
//! ([`Call::home`]).
//!
//! Pure functions over whole numbers: nothing here is state, and nothing in a tick
//! calls them yet.

use crate::air::{Aerial, Floor, Loudness, Sound, Square, Strength};
use crate::math::fixed::Fx;
use crate::math::quantity::Tick;
use crate::sight::line::End;

/// The loudness of a murmur, for whoever is near: clear to a plain set 24 voxels
/// off.
// PLACEHOLDER: a murmur's loudness, clear at 24 voxels between plain sets — owner, at S4's close
pub const MURMUR: Loudness = Loudness::reaching(48);

/// How far off a plain set hears a shout faintly, in voxels, which is how far off a
/// round Mast hears it clearly.
// PLACEHOLDER: a shout's loudness, clear to a round Mast at 192 voxels — owner, at S4's close
const SHOUT_VOXELS: u16 = 192;

/// The loudness of a shout, the loudest a set speaks.
pub const SHOUT: Loudness = Loudness::reaching(SHOUT_VOXELS);

/// The ticks of one beat: 15 seconds.
// PLACEHOLDER: a beat, 15 seconds — owner, at S4's close
pub const BEAT_TICKS: u32 = 300;

/// A call to one Mast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Call {
    /// The least loudness the Mast hears clearly, and a shout where none is enough.
    pub loudness: Loudness,
    /// Whether the Mast hears it clearly. A call that falls short is made all the
    /// same: it is a rule that no set speaks louder than a shout.
    pub carries: bool,
}

impl Call {
    /// The call from `speaker` to `mast`, each where it stands and through its
    /// aerial, in quiet air. The caller says where the Mast is, how it is turned and
    /// how the ground lies **as the speaker last knew them**: `clear` answers whether
    /// that ground leaves a line clear
    /// ([`crate::pathing::surface::Surface::clear`]).
    ///
    /// It is asked for one line at most, and only where it can change the answer.
    #[must_use]
    pub fn home(
        speaker: (End, Aerial),
        mast: (End, Aerial),
        clear: impl FnOnce(End, End) -> bool,
    ) -> Call {
        let open = Call::over(speaker, mast, false);
        let behind = Call::over(speaker, mast, true);
        if open == behind || clear(speaker.0, mast.0) {
            open
        } else {
            behind
        }
    }

    /// The call with ground between, or without.
    fn over(speaker: (End, Aerial), mast: (End, Aerial), ground_between: bool) -> Call {
        let is_clear = |voxels: u16| {
            Sound::new(Loudness::reaching(voxels), speaker, mast, Floor::QUIET)
                .strength(ground_between)
                >= Some(Strength::Clear)
        };
        if !is_clear(SHOUT_VOXELS) {
            return Call {
                loudness: SHOUT,
                carries: false,
            };
        }
        // Louder is never heard worse, so the least is where the answer turns. It is
        // not under `low`, and `high` is clear.
        let (mut low, mut high) = (0_u16, SHOUT_VOXELS);
        while low < high {
            let middle = low.midpoint(high);
            if is_clear(middle) {
                high = middle;
            } else {
                low = middle.saturating_add(1);
            }
        }
        Call {
            loudness: Loudness::reaching(high),
            carries: true,
        }
    }
}

/// How many beats a page has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageLength {
    /// 16 beats: four minutes.
    Sixteen,
    /// 32 beats: eight minutes, the longest Push.
    ThirtyTwo,
    /// 64 beats.
    SixtyFour,
}

impl PageLength {
    /// The number of beats: a power of two, at most the bits of one word.
    #[must_use]
    pub const fn beats(self) -> u8 {
        match self {
            PageLength::Sixteen => 16,
            PageLength::ThirtyTwo => 32,
            PageLength::SixtyFour => 64,
        }
    }
}

/// One beat of the match, counted from its first. It is the same for every page.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Beat(u32);

impl Beat {
    /// The beat running on the match's `tick`.
    #[must_use]
    pub const fn at(tick: Tick) -> Beat {
        Beat(tick.raw().div_euclid(BEAT_TICKS))
    }

    /// Its number in the match.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// The beat of a page of this length that is live while it runs: a page is gone
    /// through from its first beat again once it ends.
    #[must_use]
    pub fn on(self, page: PageLength) -> PageBeat {
        // Less than the page's length, so the low byte is all of it.
        let [low, ..] = self.0.to_le_bytes();
        PageBeat(low & page.beats().wrapping_sub(1))
    }
}

/// One beat of a page, from 0: always less than the page's length.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct PageBeat(u8);

impl PageBeat {
    /// Its number in the page.
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }
}

/// A set with something to say on a beat it may use, as its place in its seat's
/// order reads it.
///
/// **Two sets of a seat can stand on one exact place, and then neither goes first by
/// this.** Their caller must part them by what they are and what they say, and never by
/// row or by id, which holds the row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Waiting {
    /// Whether it was waiting already when the running beat began.
    pub held_over: bool,
    /// The square it stands in.
    pub square: Square,
    /// Its exact place.
    pub place: [Fx; 3],
}

/// A place in the order of one seat's sets, first to speak lowest.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Turn {
    /// Those held over come first, so nobody waits longer than the sets it began to
    /// wait with take, though the beat turns meanwhile.
    fresh: bool,
    /// How many squares on from the starting one, round the map's 256.
    round: u8,
    place: [Fx; 3],
}

impl Waiting {
    /// Its place in the order that starts from the square `start`, which is drawn for
    /// its seat and the running beat.
    #[must_use]
    pub const fn turn(&self, start: Square) -> Turn {
        Turn {
            fresh: !self.held_over,
            round: self.square.raw().wrapping_sub(start.raw()),
            place: self.place,
        }
    }
}
