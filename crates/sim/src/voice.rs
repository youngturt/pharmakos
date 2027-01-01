// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How loud a set speaks, on which beat, and in what order the sets of one seat
//! take their turns (`docs/design/m8-plan-voices.md`, section 2).
//!
//! Who hears a voice, and how well, is [`crate::air`]'s one sum. This asks it, and
//! has no second one: the loudness of a call is found by asking the sum itself
//! ([`Call::home`]).
//!
//! Pure functions over whole numbers: nothing here is state. The passes that call them
//! each tick are `World`'s (`crates/sim/src/world/voices.rs`).

use core::num::NonZeroU32;

use crate::air::{Aerial, Floor, Loudness, Sound, Square, Strength};
use crate::math::fixed::Fx;
use crate::math::quantity::Tick;
use crate::sight::line::End;

/// The loudness of a murmur as it was measured with, clear to a plain set 24 voxels off.
/// A match reads its rules table's ([`crate::radio::RadioRows::murmur`]), and a test
/// holds the committed table to this.
pub const MURMUR: Loudness = Loudness::reaching(48);

/// [`MURMUR`]'s like for a shout: how far off a plain set hears it faintly, in voxels,
/// which is how far off a round Mast hears it clearly.
const SHOUT_VOXELS: u16 = 192;

/// [`MURMUR`]'s like for a shout, the loudest a set speaks.
pub const SHOUT: Loudness = Loudness::reaching(SHOUT_VOXELS);

/// [`MURMUR`]'s like for the ticks of one beat: 15 seconds.
pub const BEAT_TICKS: u32 = 300;

/// How many ticks a beat has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BeatTicks(NonZeroU32);

impl BeatTicks {
    /// [`BEAT_TICKS`].
    pub const MEASURED: BeatTicks = BeatTicks(NonZeroU32::MIN.saturating_add(BEAT_TICKS - 1));

    /// A beat of `ticks`.
    #[must_use]
    pub const fn of(ticks: NonZeroU32) -> BeatTicks {
        BeatTicks(ticks)
    }

    /// The ticks.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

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

/// What a tick may spend on step B's listening, calling and looking for cover, in the
/// unit of [`crate::sight::peaks::Walk::read`]: one block or column read, or one row of
/// a room gone through. Each seat has an equal share, its own whatever the others do
/// ([`Share::of`]).
///
/// It is what bounds a tick, on any ground: `crates/bench/src/voices/burst.rs` times it.
pub const TICK_WORK: u32 = 275_000;

/// What a listener's turn is charged before it is asked of anything, the rows of its
/// rooms apart, each of which counts one: its rose is worked out, and which voices are
/// its own.
pub const LISTENER_WORK: u32 = 600;

/// What asking whether a set hears a voice is charged, its line apart.
pub const PAIR_WORK: u32 = 4;

/// What a line is charged beside what it reads.
pub const LINE_WORK: u32 = 30;

/// What a row to write is charged, or one item of a report taken in.
pub const ROW_WORK: u32 = 10;

/// The part of a seat's share that looking for cover may have of a tick: one in this
/// many. So neither it nor the seat's hearing can keep the other waiting for ever.
pub const COVER_PART: NonZeroU32 = NonZeroU32::MIN.saturating_add(3);

/// What is left of one seat's share of [`TICK_WORK`] in a tick.
///
/// Whoever spends asks [`Share::is_spent`] before a listener's turn and before each voice
/// after its first. So a seat may pass its share by the beginning of one turn (the
/// listener's rooms) and one voice: its line, and then the row it is written in or the
/// whole report it is taken in as. A report is a row an item, and a pass over the beacon
/// rows, the reader's rows of sound and the calls of the Push, which it is charged for.
/// It never passes it by more.
///
/// Outside it, each once a tick and bounded by the match's own rooms:
///
/// * **Who has news** (`World::note_who_has_news`): every set out of touch is asked
///   whether it knows a thing its list names and that it has not told. It goes through no
///   more than its own rooms, and stops at the first such thing.
/// * **The calls of whoever is back in touch** (`World::tell_of_own_calls`): one pass over
///   the calls of the Push, `radio.call_log_room` a seat.
/// * **The calls a unit brings** (`World::tell_of_its_calls`): its last two, on the tick it
///   comes to a Stake.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Share {
    left: u32,
}

impl Share {
    /// A seat's share, in a match of `seats`.
    #[must_use]
    pub const fn of(seats: NonZeroU32) -> Share {
        Share {
            left: TICK_WORK.div_euclid(seats.get()),
        }
    }

    /// A share of `left`, so that a test can spend it on a small scene.
    #[cfg(test)]
    pub(crate) const fn holding(left: u32) -> Share {
        Share { left }
    }

    /// What is left.
    #[cfg(test)]
    pub(crate) const fn left(self) -> u32 {
        self.left
    }

    /// One part in `parts` of what is left.
    #[must_use]
    pub const fn part(self, parts: NonZeroU32) -> Share {
        Share {
            left: self.left.div_euclid(parts.get()),
        }
    }

    /// Charge `work`. Past the share's end there is nothing left to charge.
    pub const fn spend(&mut self, work: u32) {
        self.left = self.left.saturating_sub(work);
    }

    /// Whether the rest waits for the next tick.
    #[must_use]
    pub const fn is_spent(self) -> bool {
        self.left == 0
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
    /// Every length, ascending.
    pub const ALL: [PageLength; 3] = [
        PageLength::Sixteen,
        PageLength::ThirtyTwo,
        PageLength::SixtyFour,
    ];

    /// The length of a page of `beats`, where there is one.
    #[must_use]
    pub fn of_beats(beats: u32) -> Option<PageLength> {
        PageLength::ALL
            .into_iter()
            .find(|length| u32::from(length.beats()) == beats)
    }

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
    /// The beat running on the match's `tick`, where a beat has `length` ticks.
    #[must_use]
    pub const fn at(tick: Tick, length: BeatTicks) -> Beat {
        Beat(tick.raw().div_euclid(length.get()))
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
    /// Whether it is held over ([`held_over`]).
    pub held_over: bool,
    /// The square it stands in.
    pub square: Square,
    /// Its exact place.
    pub place: [Fx; 3],
}

/// The square a seat's sets are gone round from on a beat, drawn from `rng`, the seat's own
/// stream of it.
#[must_use]
pub fn starting_square(mut rng: crate::math::random::StreamRng) -> Square {
    // All 256 values are squares, so the low byte of a draw is a fair one.
    let [low, ..] = rng.next_u64().to_le_bytes();
    Square::from_raw(low)
}

/// Whether a set goes before those that are not held over: it was waiting when the
/// running beat began, and did not speak in the beat before.
///
/// `since` is the beat from which it has had something to say, and `spoke` the beat it
/// last spoke on. One that spoke in the beat before and at once had more to say is no
/// one the burst passed over: it would go before sets that have not spoken at all.
#[must_use]
pub fn held_over(since: Beat, spoke: Option<Beat>, running: Beat) -> bool {
    let before = running.0.checked_sub(1);
    since < running && spoke.map(Beat::raw) != before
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
