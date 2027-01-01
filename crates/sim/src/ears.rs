// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the machines hear of guns firing (M8's `ears1`; `docs/design/sensing.md`,
//! section 3.6).
//!
//! [`crate::air`] is the sum: how well a sound is heard, and roughly where from.
//! This keeps what was heard. The world listens and moves it
//! (`crates/sim/src/world/ears.rs`).
//!
//! # The noise board
//!
//! Shots are gathered into the map's 256 squares, one [`Noise`] a square that
//! fires. A noise has a number, so that two machines that heard it know it for
//! one. **The number and the square are hidden**: they are hashed and saved, and
//! nothing outside this crate can read them of what a machine heard ([`Heard`]).
//!
//! # What a holder keeps
//!
//! Each holder ([`crate::picture::Holder`]) has two blocks, as it has one of news
//! ([`crate::news`]). [`HeardBlocks`] holds what it heard, a row a noise, in a
//! fixed room where the oldest makes way. [`FiredBlocks`] holds the squares its
//! own guns fired from and roughly when, which is how it knows its own fire from a
//! stranger's: nothing here or in the world's half asks who truly fired.
//!
//! # Two hearings of one noise
//!
//! They become one row whose patch is the squares both hold ([`Heard::merged`]).
//! Every patch holds the square its noise came from: a hearing is cut that way,
//! a cross of two that do does, and a save with one that does not is refused. So
//! no cross is ever empty.
//!
//! # What a scout has looked at
//!
//! A row also says which of its squares a Survey scout has looked at since
//! ([`Heard::looked`]), and moves as the rest of it does. A scout that goes to look
//! claims the noise ([`EarTables::claim_of`]), so no other of its group does
//! (`crates/sim/src/survey/sounds.rs`).

use serde::{Deserialize, Serialize};

use crate::air::{Patch, Square, Strength};
use crate::encoding::Enc;
use crate::picture::NO_KEY;
use crate::reserved::Reserved;
use crate::tables::{BeaconId, ColumnBox};

/// The ticks of one round of listening: each machine listens on one tick of it,
/// for the sounds of the whole round, so it hears each once. Ten, because with
/// five the dearest tick was over the millisecond the lane is held to (`ears0`,
/// decisions-log item 398). Technical, and no row: it moves a hearing by at most
/// half a second.
pub const ROUND_TICKS: u32 = 10;

/// A sound last heard fewer ticks ago than this was heard just now (`heard_near`): two
/// rounds of listening. A shot is heard up to a round after it was fired, so in one
/// round a lone shot could fall between two decisions and never be told of.
pub const JUST_HEARD_TICKS: u32 = 2 * ROUND_TICKS;

/// How many squares the map is cut into.
const SQUARES: usize = 256;

/// What makes a sound. Closed: a new kind is a new id at the end.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum SoundKind {
    /// Guns firing. Every gun sounds the same.
    Gunfire,
    /// A voice on the air, from a Stake's set (M8's `voice2a`).
    Stake,
    /// One that goes out through a Radio Mast.
    Mast,
    /// The Keybearer's set.
    Keybearer,
    /// A Survey scout's.
    Scout,
    /// A raider's.
    Raider,
    /// A drone's, whatever its work.
    Drone,
    /// A voice heard too faintly to say which kind of set made it. What a holder takes
    /// it for, and never what made it.
    Voice,
}

impl SoundKind {
    /// The kind's id in the hash and the snapshot. Never reused.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            SoundKind::Gunfire => 1,
            SoundKind::Stake => 2,
            SoundKind::Mast => 3,
            SoundKind::Keybearer => 4,
            SoundKind::Scout => 5,
            SoundKind::Raider => 6,
            SoundKind::Drone => 7,
            SoundKind::Voice => 8,
        }
    }

    /// The kind of the set a unit of `kind` carries.
    #[must_use]
    pub const fn of_unit(kind: crate::tables::UnitKind) -> SoundKind {
        use crate::tables::UnitKind;
        match kind {
            UnitKind::Commander => SoundKind::Keybearer,
            UnitKind::Scout => SoundKind::Scout,
            UnitKind::Raider => SoundKind::Raider,
            UnitKind::BuildDrone | UnitKind::MiningDrone | UnitKind::RepairDrone => {
                SoundKind::Drone
            }
        }
    }

    /// Whether it is a voice on the air.
    #[must_use]
    pub const fn is_a_voice(self) -> bool {
        !matches!(self, SoundKind::Gunfire)
    }

    /// Whether it is a kind of set that makes one.
    #[must_use]
    pub const fn is_a_set(self) -> bool {
        self.is_a_voice() && !matches!(self, SoundKind::Voice)
    }

    /// The kind `id` names, or `None` for an id this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<SoundKind> {
        match id {
            1 => Some(SoundKind::Gunfire),
            2 => Some(SoundKind::Stake),
            3 => Some(SoundKind::Mast),
            4 => Some(SoundKind::Keybearer),
            5 => Some(SoundKind::Scout),
            6 => Some(SoundKind::Raider),
            7 => Some(SoundKind::Drone),
            8 => Some(SoundKind::Voice),
            _ => None,
        }
    }
}

/// One square that guns fire from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Noise {
    /// The square.
    pub(crate) square: Square,
    /// Its number, given once and never again.
    pub(crate) number: u32,
    /// The tick of its first shot.
    pub(crate) first: u32,
    /// The tick of its last.
    pub(crate) last: u32,
    /// The seats that were told of it by an event, a bit each.
    pub(crate) said: u64,
}

/// Every number a noise may have is given out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NoisesSpent;

/// The squares that fire now, ascending: at most one row a square.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct NoiseBoard {
    rows: Reserved<Noise>,
    /// The number the next noise gets.
    next: u32,
}

impl NoiseBoard {
    /// The board's hash tag, after the refuges' 62
    /// ([`crate::kept::KeptTable::REFUGE_HASH_TAG`]).
    pub const HASH_TAG: u8 = 63;

    fn reserve(&mut self) {
        self.rows.reserve_total(SQUARES);
    }

    /// The rows, ascending by square.
    pub(crate) fn rows(&self) -> &[Noise] {
        &self.rows
    }

    /// How many squares are on it.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether no square is.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Guns fired from `squares` at `now`. A square silent for `silence` ticks is
    /// taken off first, so firing again it is a new noise, as one that has been on
    /// the board for `anew` ticks is. New numbers go out in the squares' order,
    /// never in the order the guns fired, which is their seats'.
    ///
    /// # Errors
    ///
    /// [`NoisesSpent`] when there is no number left to give.
    pub(crate) fn mark(
        &mut self,
        squares: Patch,
        now: u32,
        (silence, anew): (u32, u32),
    ) -> Result<(), NoisesSpent> {
        self.rows
            .retain(|noise| now.saturating_sub(noise.last) < silence);
        for square in squares.squares() {
            let at = self.rows.partition_point(|noise| noise.square < square);
            let held = self.rows.get_mut(at).filter(|noise| noise.square == square);
            match held {
                Some(noise) if now.saturating_sub(noise.first) < anew => noise.last = now,
                held => {
                    let noise = Noise {
                        square,
                        number: self.next,
                        first: now,
                        last: now,
                        said: 0,
                    };
                    self.next = self.next.checked_add(1).ok_or(NoisesSpent)?;
                    if let Some(held) = held {
                        *held = noise;
                    } else {
                        self.rows.insert(at, noise);
                    }
                }
            }
        }
        Ok(())
    }

    /// The number the next noise or voice gets.
    pub(crate) const fn next(&self) -> u32 {
        self.next
    }

    /// The next hidden number, for a voice on the air: one counter for both, so no row that
    /// was heard is of two things.
    ///
    /// # Errors
    ///
    /// [`NoisesSpent`] when there is none left to give.
    pub(crate) fn number(&mut self) -> Result<u32, NoisesSpent> {
        let number = self.next;
        self.next = number.checked_add(1).ok_or(NoisesSpent)?;
        Ok(number)
    }

    /// Whether `seat` was told of noise `number` by an event, while it is on the
    /// board.
    pub(crate) fn was_said(&self, number: u32, seat: u8) -> bool {
        self.rows
            .iter()
            .any(|noise| noise.number == number && noise.said & seat_bit(seat) != 0)
    }

    /// `seat` is told of noise `number` by an event.
    pub(crate) fn say(&mut self, number: u32, seat: u8) {
        if let Some(noise) = self.rows.iter_mut().find(|noise| noise.number == number) {
            noise.said |= seat_bit(seat);
        }
    }

    /// Nothing until a gun has fired, and otherwise the tag, the next number and
    /// each row.
    fn encode(&self, enc: &mut Enc) {
        if self.next == 0 {
            return;
        }
        enc.u8(NoiseBoard::HASH_TAG);
        enc.u32(self.next);
        enc.len(count(self.rows.len()));
        for noise in &self.rows {
            enc.u8(noise.square.raw());
            enc.u32(noise.number);
            enc.u32(noise.first);
            enc.u32(noise.last);
            enc.u64(noise.said);
        }
    }
}

/// `seat`'s bit of [`Noise::said`].
pub(crate) fn seat_bit(seat: u8) -> u64 {
    // E7: cannot miss: a match has at most 64 seats (`support::MAX_SEATS`)
    1_u64.checked_shl(u32::from(seat)).unwrap_or(0)
}

/// A length as the hash and the snapshot write it.
fn count(rows: usize) -> u32 {
    // E7: cannot miss: a count of blocks or of rows in one, which `reserve` states in a `u32`
    u32::try_from(rows).unwrap_or(u32::MAX)
}

/// One noise as one holder heard it: always unconfirmed, and it names nothing.
///
/// What is private to the crate says which noise it is, where it truly was, what
/// truly made it, and what its holder's seat was told of it: no reader outside can
/// ask, and its `Debug` leaves it out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    /// The noise's number.
    pub(crate) noise: u32,
    /// The square it came from. In [`Heard::patch`], always.
    pub(crate) source: Square,
    /// What truly made it, kept apart from [`Heard::sounds_like`] from the start:
    /// a set that lies about what it is will part the two.
    pub(crate) made_by: SoundKind,
    /// What it sounds like.
    pub sounds_like: SoundKind,
    /// Roughly where it came from.
    pub patch: Patch,
    /// How well it was heard, at best.
    pub strength: Strength,
    /// The tick of the first shot heard of it.
    pub first: u32,
    /// The tick of the last.
    pub last: u32,
    /// The tick this holder was first told of it.
    pub told: u32,
    /// The squares of [`Heard::patch`] that a Survey scout is done with, as far as this
    /// holder knows: it has looked at them since, or it gave the whole patch up, for a
    /// gun over its way or for no way (`survey::sounds::give_up`), and then nobody has
    /// seen them. More shots leave it as it is: only a new noise is a new row.
    pub looked: Patch,
    /// Whether any of it came from the group of a Stake its unit left that spoke for
    /// no seat (`World::hand_ears`), so the seat may not have been told it, however
    /// much the unit has heard itself since. A unit's rows only.
    pub(crate) handed: bool,
    /// Whether the seat was told that the patch is tight. A seat's rows only.
    pub(crate) announced: bool,
}

impl core::fmt::Debug for Heard {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Heard")
            .field("sounds_like", &self.sounds_like)
            .field("patch", &self.patch)
            .field("strength", &self.strength)
            .field("first", &self.first)
            .field("last", &self.last)
            .field("told", &self.told)
            .field("looked", &self.looked)
            .finish_non_exhaustive()
    }
}

/// What puts one row before another where one must make way: its age, then what
/// can be read of it. The number comes last, where the two rows read the same.
pub(crate) type Rank = (u32, Patch, Strength, u32, u32, u32);

/// No noise: what a unit that has none to look at claims. No noise has this number
/// ([`NoiseBoard::mark`]).
const NO_NOISE: u32 = u32::MAX;

impl Heard {
    /// This row and `other`, both of one noise, as one: the squares both hold, the
    /// better strength and what it sounded like then, the earliest first, the latest last, the earliest telling,
    /// and those of the squares left that either was looked at in; handed if either
    /// was. The same whichever way round.
    #[must_use]
    pub(crate) fn merged(self, other: Heard) -> Heard {
        let patch = self.patch.crossed(other.patch);
        Heard {
            patch,
            looked: self.looked.joined(other.looked).crossed(patch),
            strength: self.strength.max(other.strength),
            sounds_like: if other.strength > self.strength {
                other.sounds_like
            } else {
                self.sounds_like
            },
            first: self.first.min(other.first),
            last: self.last.max(other.last),
            told: self.told.min(other.told),
            handed: self.handed || other.handed,
            announced: self.announced || other.announced,
            ..self
        }
    }

    /// Which rows it shares a room with: voices make way for voices, and gunfire for
    /// gunfire, so a busy air pushes no gunfire out.
    pub(crate) const fn family(&self) -> Family {
        if self.made_by.is_a_voice() {
            Family::Voices
        } else {
            Family::Guns
        }
    }

    /// Whether it is a voice on the air, and not gunfire.
    #[must_use]
    pub const fn is_a_voice(&self) -> bool {
        self.made_by.is_a_voice()
    }

    /// The squares no scout is done with yet, as far as the holder knows.
    #[must_use]
    pub fn unlooked(&self) -> Patch {
        self.patch.less(self.looked)
    }

    pub(crate) const fn rank(&self) -> Rank {
        (
            self.last,
            self.patch,
            self.strength,
            self.first,
            self.told,
            self.noise,
        )
    }
}

/// What share a room in a block ([`Heard::family`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Family {
    /// Guns firing.
    Guns,
    /// Voices on the air.
    Voices,
}

/// Fixed blocks of what was heard: block `b` holds up to a room of rows of gunfire and a
/// room of voices, sorted together by [`Heard::noise`]. Hashed and saved whole.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HeardBlocks {
    /// Rows of gunfire a block holds at most.
    room: u32,
    /// Voices it holds at most.
    voice_room: u32,
    /// Each block's key: the id of the holder it is kept for.
    key: Reserved<u32>,
    /// How many rows each block holds.
    len: Reserved<u32>,
    /// Both rooms a block, the first `len` of each in use.
    rows: Reserved<Heard>,
}

/// An unused row, filling a block's room past its length. Never read.
const BLANK: Heard = Heard {
    noise: 0,
    source: Square::FIRST,
    made_by: SoundKind::Gunfire,
    sounds_like: SoundKind::Gunfire,
    patch: Patch::EMPTY,
    strength: Strength::Faint,
    first: 0,
    last: 0,
    told: 0,
    looked: Patch::EMPTY,
    handed: false,
    announced: false,
};

impl HeardBlocks {
    /// The hash tags of the three kinds of block, after the board's
    /// ([`NoiseBoard::HASH_TAG`]).
    pub const GROUP_HASH_TAG: u8 = 64;
    /// See [`HeardBlocks::GROUP_HASH_TAG`].
    pub const UNIT_HASH_TAG: u8 = 65;
    /// See [`HeardBlocks::GROUP_HASH_TAG`].
    pub const SEAT_HASH_TAG: u8 = 66;
    /// The hash tags of what was looked at, for the three kinds of block, after
    /// [`FiredBlocks::SEAT_HASH_TAG`].
    pub const GROUP_LOOKED_HASH_TAG: u8 = 70;
    /// See [`HeardBlocks::GROUP_LOOKED_HASH_TAG`].
    pub const UNIT_LOOKED_HASH_TAG: u8 = 71;
    /// See [`HeardBlocks::GROUP_LOOKED_HASH_TAG`].
    pub const SEAT_LOOKED_HASH_TAG: u8 = 72;
    /// The hash tag of the units' rows that were handed over, after
    /// [`EarTables::CLAIM_HASH_TAG`].
    pub const UNIT_HANDED_HASH_TAG: u8 = 74;
    /// The hash tags of the voices, for the three kinds of block, after
    /// [`crate::voices::Voices::WAITING_HASH_TAG`].
    pub const UNIT_VOICE_HASH_TAG: u8 = 91;
    /// See [`HeardBlocks::UNIT_VOICE_HASH_TAG`].
    pub const GROUP_VOICE_HASH_TAG: u8 = 92;
    /// See [`HeardBlocks::UNIT_VOICE_HASH_TAG`].
    pub const SEAT_VOICE_HASH_TAG: u8 = 93;

    /// Room for `blocks` blocks of `room` rows of gunfire and `voice_room` voices. Other
    /// rooms than the table's re-lay every block, keeping none.
    fn reserve(&mut self, blocks: u32, (room, voice_room): (u32, u32)) {
        let n = crate::math::index::row(blocks);
        let whole = room.saturating_add(voice_room);
        let rows = crate::math::index::row(blocks.saturating_mul(whole));
        if (room, voice_room) != (self.room, self.voice_room) {
            self.key.clear();
            self.len.clear();
            self.rows.clear();
            self.room = room;
            self.voice_room = voice_room;
        }
        self.key.reserve_total(n);
        self.len.reserve_total(n);
        self.rows.reserve_total(rows);
        self.key.resize(n, NO_KEY);
        self.len.resize(n, 0);
        self.rows.resize(rows, BLANK);
    }

    /// Rows of gunfire a block holds at most.
    #[must_use]
    pub const fn room(&self) -> u32 {
        self.room
    }

    /// Voices a block holds at most.
    #[must_use]
    pub const fn voice_room(&self) -> u32 {
        self.voice_room
    }

    const fn room_of(&self, family: Family) -> u32 {
        match family {
            Family::Guns => self.room,
            Family::Voices => self.voice_room,
        }
    }

    /// Whether block `b` has no room for another of `family`.
    fn is_full_of(&self, b: usize, family: Family) -> bool {
        let held = self.rows(b).iter().filter(|row| row.family() == family);
        held.count() >= crate::math::index::row(self.room_of(family))
    }

    /// How many blocks the table holds.
    #[must_use]
    pub fn blocks(&self) -> usize {
        self.key.len()
    }

    /// Empty block `b` and keep it for `key`.
    pub(crate) fn reset(&mut self, b: usize, key: u32) {
        if let (Some(k), Some(n)) = (self.key.get_mut(b), self.len.get_mut(b)) {
            *k = key;
            *n = 0;
        }
    }

    /// Keep block `b` for `key`, emptying it first if it was kept for anyone else.
    pub(crate) fn claim(&mut self, b: usize, key: u32) {
        if self.key.get(b) != Some(&key) {
            self.reset(b, key);
        }
    }

    /// Where block `b`'s rows start in the row column.
    fn start(&self, b: usize) -> Option<usize> {
        let room = crate::math::index::row(self.room.saturating_add(self.voice_room));
        let start = b.checked_mul(room)?;
        (start.checked_add(room)? <= self.rows.len()).then_some(start)
    }

    /// Block `b`'s rows: empty for a block past the table.
    #[must_use]
    pub fn rows(&self, b: usize) -> &[Heard] {
        let (Some(start), Some(len)) = (self.start(b), self.len.get(b)) else {
            return &[];
        };
        let end = start.saturating_add(crate::math::index::row(*len));
        // E7: cannot miss: every block's span lies inside its column, laid whole at `reserve`; a block past the table holds nothing
        self.rows.get(start..end).unwrap_or(&[])
    }

    /// Block `b`'s rows while it is kept for `key`, and none otherwise.
    pub(crate) fn rows_for(&self, b: usize, key: u32) -> &[Heard] {
        if self.key.get(b) == Some(&key) {
            self.rows(b)
        } else {
            &[]
        }
    }

    /// Block `b`'s rows, to write what orders none of them.
    pub(crate) fn rows_mut(&mut self, b: usize) -> &mut [Heard] {
        let len = self.rows(b).len();
        let Some(start) = self.start(b) else {
            return &mut [];
        };
        let end = start.saturating_add(len);
        // E7: cannot miss: as `rows`
        self.rows.get_mut(start..end).unwrap_or(&mut [])
    }

    /// Write `heard` into block `b`: into the row of its noise where there is one
    /// ([`Heard::merged`]), and otherwise beside the rest, the lowest of a full room
    /// and `heard` making way: by what `stays` says of it, the higher staying longer,
    /// and then by [`Heard::rank`]. Answers whether one did.
    pub(crate) fn write(&mut self, b: usize, heard: Heard, stays: impl Fn(&Heard) -> u8) -> bool {
        let rows = self.rows(b);
        let place = rows.binary_search_by_key(&heard.noise, |row| row.noise);
        if let Ok(at) = place {
            if let Some(row) = self.rows_mut(b).get_mut(at) {
                *row = row.merged(heard);
            }
            return false;
        }
        let family = heard.family();
        let full = self.is_full_of(b, family);
        if full {
            let lowest = self
                .rows(b)
                .iter()
                .enumerate()
                .filter(|(_, row)| row.family() == family)
                // item 62: the rank ends in the noise's number, unique within a block
                .min_by_key(|(_, row)| (stays(row), row.rank()))
                .map(|(at, row)| (at, (stays(row), row.rank())));
            match lowest {
                Some((at, rank)) if rank < (stays(&heard), heard.rank()) => self.remove(b, at),
                _ => return true,
            }
        }
        let at = self.rows(b).partition_point(|row| row.noise < heard.noise);
        if let Some(n) = self.len.get_mut(b) {
            *n = n.saturating_add(1);
        }
        if let Some(tail) = self.rows_mut(b).get_mut(at..) {
            tail.rotate_right(1);
            if let Some(slot) = tail.first_mut() {
                *slot = heard;
            }
        }
        full
    }

    /// Take the row at place `at` out of block `b`.
    fn remove(&mut self, b: usize, at: usize) {
        if let Some(tail) = self.rows_mut(b).get_mut(at..)
            && !tail.is_empty()
        {
            tail.rotate_left(1);
            if let Some(n) = self.len.get_mut(b) {
                *n = n.saturating_sub(1);
            }
        }
    }

    /// Drop every row of block `b` that `gone` names.
    pub(crate) fn forget(&mut self, b: usize, gone: impl Fn(&Heard) -> bool) {
        let mut at: usize = 0;
        while let Some(row) = self.rows(b).get(at) {
            if gone(row) {
                self.remove(b, at);
            } else {
                at = at.saturating_add(1);
            }
        }
    }

    /// Block `b`'s rows of `family`.
    fn rows_of(&self, b: usize, family: Family) -> impl Iterator<Item = &Heard> + Clone {
        let rows = self.rows(b).iter();
        rows.filter(move |row| row.family() == family)
    }

    /// Nothing while no block holds a row of `family`, and otherwise the tag, how many do,
    /// and for each in block order its index, its key and those rows. What was looked at
    /// and what was handed over of gunfire have blocks of their own, from before there were
    /// voices; a voice's is beside it.
    fn encode(&self, enc: &mut Enc, tag: u8, family: Family) {
        let held = || {
            let blocks = 0..self.blocks();
            blocks.filter(move |b| self.rows_of(*b, family).next().is_some())
        };
        let blocks = held().count();
        if blocks == 0 {
            return;
        }
        enc.u8(tag);
        enc.len(count(blocks));
        for b in held() {
            enc.u32(count(b));
            // E7: cannot miss: the table holds block `b`
            enc.u32(self.key.get(b).copied().unwrap_or(NO_KEY));
            let rows = self.rows_of(b, family);
            enc.len(count(rows.clone().count()));
            for row in rows {
                enc.u32(row.noise);
                enc.u8(row.source.raw());
                enc.u8(row.made_by.id());
                enc.u8(row.sounds_like.id());
                for word in row.patch.words() {
                    enc.u64(word);
                }
                enc.u8(row.strength.id());
                enc.u32(row.first);
                enc.u32(row.last);
                enc.u32(row.told);
                enc.bool(row.announced);
                if family == Family::Voices {
                    for word in row.looked.words() {
                        enc.u64(word);
                    }
                    enc.bool(row.handed);
                }
            }
        }
    }

    /// Nothing while no row was looked at, and otherwise the tag, how many were, and
    /// for each in block order its block, its noise and the squares. Apart from the
    /// rows, so a match where nobody goes to look hashes as it did.
    fn encode_looked(&self, enc: &mut Enc, tag: u8) {
        let looked = || {
            (0..self.blocks()).flat_map(|b| {
                let rows = self.rows_of(b, Family::Guns);
                let rows = rows.filter(|row| !row.looked.is_empty());
                rows.map(move |row| (b, row))
            })
        };
        let rows = looked().count();
        if rows == 0 {
            return;
        }
        enc.u8(tag);
        enc.len(count(rows));
        for (b, row) in looked() {
            enc.u32(count(b));
            enc.u32(row.noise);
            for word in row.looked.words() {
                enc.u64(word);
            }
        }
    }

    /// Nothing while no row was handed over, and otherwise the tag, how many were, and
    /// for each in block order its block and its noise.
    fn encode_handed(&self, enc: &mut Enc, tag: u8) {
        let handed = || {
            (0..self.blocks()).flat_map(|b| {
                let rows = self.rows_of(b, Family::Guns).filter(|row| row.handed);
                rows.map(move |row| (b, row.noise))
            })
        };
        let rows = handed().count();
        if rows == 0 {
            return;
        }
        enc.u8(tag);
        enc.len(count(rows));
        for (b, noise) in handed() {
            enc.u32(count(b));
            enc.u32(noise);
        }
    }
}

/// When guns fired from one square: the last tick, and the stretches of
/// [`FiredBlocks::span`] ticks it was fired from in, a bit each, the last tick's
/// stretch the lowest bit and each older one a bit higher.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct When {
    last: u32,
    stretches: u64,
}

/// The stretch of `span` ticks `tick` is in.
fn stretch(tick: u32, span: u32) -> u32 {
    // E7: cannot miss: `reserve` states a span of at least one tick
    tick.checked_div(span).unwrap_or(tick)
}

impl When {
    /// Both, whichever way round.
    fn joined(self, other: When, span: u32) -> When {
        let (early, late) = if self.last <= other.last {
            (self, other)
        } else {
            (other, self)
        };
        let apart = stretch(late.last, span).saturating_sub(stretch(early.last, span));
        // E7: rule: a stretch 64 before the last is past every memory
        let older = early.stretches.checked_shl(apart).unwrap_or(0);
        When {
            last: late.last,
            stretches: late.stretches | older,
        }
    }

    /// Whether a match at `tick` can hold it: the last tick's stretch is one, and none
    /// is before the match began.
    fn can_be(self, tick: u32, span: u32) -> bool {
        let before = self
            .stretches
            .checked_shr(stretch(self.last, span).saturating_add(1));
        self.last <= tick && self.stretches & 1 == 1 && before.is_none_or(|before| before == 0)
    }

    /// Whether a gun fired while `heard` was, or within a round of it: to the tick
    /// at the last shot, and to the stretch before that.
    fn meets(self, heard: &Heard, span: u32) -> bool {
        let first = heard.first.saturating_sub(ROUND_TICKS.saturating_sub(1));
        let until = heard.last.saturating_add(ROUND_TICKS.saturating_sub(1));
        if self.last < first {
            return false;
        }
        if self.last <= until {
            return true;
        }
        let newest = stretch(self.last, span);
        let (oldest, newer) = (
            newest.saturating_sub(stretch(first, span)),
            newest.saturating_sub(stretch(until, span)),
        );
        (newer..=oldest.min(63)).any(|back| {
            self.stretches
                .checked_shr(back)
                .is_some_and(|stretches| stretches & 1 == 1)
        })
    }
}

/// The squares one holder's own guns fired from, and when.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Fired {
    squares: Patch,
    /// By square; read only for the squares held.
    when: [When; SQUARES],
    /// [`FiredBlocks::span`] of the blocks it was read from.
    span: u32,
}

impl Fired {
    /// No square.
    pub(crate) const NONE: Fired = Fired {
        squares: Patch::EMPTY,
        when: [When {
            last: 0,
            stretches: 0,
        }; SQUARES],
        span: 1,
    };

    pub(crate) fn is_empty(&self) -> bool {
        self.squares.is_empty()
    }

    fn when(&self, square: Square) -> Option<When> {
        self.squares
            .holds(square)
            .then(|| self.when.get(usize::from(square.raw())).copied())
            .flatten()
    }

    /// Whether it accounts for `heard`: a gun of the holder's fired from its very
    /// square while it was heard, or within a round of it ([`When::meets`]). The
    /// holder takes the noise for its own then, whoever else fired there. No gun accounts
    /// for a voice.
    pub(crate) fn accounts_for(&self, heard: &Heard) -> bool {
        heard.family() == Family::Guns
            && self
                .when(heard.source)
                .is_some_and(|when| when.meets(heard, self.span))
    }
}

/// Each holder's [`Fired`], a block a holder. It cannot be full.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FiredBlocks {
    /// Each block's key, as [`HeardBlocks`]'.
    key: Reserved<u32>,
    /// The squares each block holds.
    squares: Reserved<Patch>,
    /// 256 a block, by square; written and read only for the squares held.
    when: Reserved<When>,
    /// The ticks of a stretch ([`When`]): 63 of them cover the longest any row
    /// needs a shot remembered for.
    span: u32,
}

impl FiredBlocks {
    /// The hash tags, after [`HeardBlocks::SEAT_HASH_TAG`].
    pub const GROUP_HASH_TAG: u8 = 67;
    /// See [`FiredBlocks::GROUP_HASH_TAG`].
    pub const UNIT_HASH_TAG: u8 = 68;
    /// See [`FiredBlocks::GROUP_HASH_TAG`].
    pub const SEAT_HASH_TAG: u8 = 69;

    /// Room for `blocks` blocks, each shot remembered for `memory` ticks.
    fn reserve(&mut self, blocks: u32, memory: u32) {
        self.span = memory.div_ceil(63).max(1);
        let n = crate::math::index::row(blocks);
        let ticks = n.saturating_mul(SQUARES);
        self.key.reserve_total(n);
        self.squares.reserve_total(n);
        self.when.reserve_total(ticks);
        self.key.resize(n, NO_KEY);
        self.squares.resize(n, Patch::EMPTY);
        self.when.resize(ticks, When::default());
    }

    /// Empty block `b` and keep it for `key`.
    pub(crate) fn reset(&mut self, b: usize, key: u32) {
        if let (Some(k), Some(squares)) = (self.key.get_mut(b), self.squares.get_mut(b)) {
            *k = key;
            *squares = Patch::EMPTY;
        }
    }

    /// Keep block `b` for `key`, emptying it first if it was kept for anyone else.
    pub(crate) fn claim(&mut self, b: usize, key: u32) {
        if self.key.get(b) != Some(&key) {
            self.reset(b, key);
        }
    }

    fn slot(b: usize, square: Square) -> usize {
        b.saturating_mul(SQUARES)
            .saturating_add(usize::from(square.raw()))
    }

    /// When block `b` holds that `square` was fired from.
    fn when(&self, b: usize, square: Square) -> Option<When> {
        self.squares
            .get(b)
            .filter(|squares| squares.holds(square))
            .and_then(|_| self.when.get(FiredBlocks::slot(b, square)).copied())
    }

    /// A gun of block `b`'s holder fired from `square` at `tick`.
    pub(crate) fn mark(&mut self, b: usize, square: Square, tick: u32) {
        let once = When {
            last: tick,
            stretches: 1,
        };
        self.join(b, square, once);
    }

    fn join(&mut self, b: usize, square: Square, when: When) {
        let joined = match self.when(b, square) {
            Some(held) => held.joined(when, self.span),
            None => when,
        };
        if let (Some(squares), Some(slot)) = (
            self.squares.get_mut(b),
            self.when.get_mut(FiredBlocks::slot(b, square)),
        ) {
            *squares = squares.joined(Patch::only(square));
            *slot = joined;
        }
    }

    /// What block `b` holds while it is kept for `key`, and nothing otherwise.
    pub(crate) fn of(&self, b: usize, key: u32) -> Fired {
        let mut fired = Fired {
            span: self.span,
            ..Fired::NONE
        };
        if self.key.get(b) == Some(&key) {
            for square in self.held(b) {
                if let (Some(slot), Some(when)) = (
                    fired.when.get_mut(usize::from(square.raw())),
                    self.when(b, square),
                ) {
                    *slot = when;
                    fired.squares = fired.squares.joined(Patch::only(square));
                }
            }
        }
        fired
    }

    /// The squares block `b` holds, ascending.
    fn held(&self, b: usize) -> impl Iterator<Item = Square> + use<> {
        // E7: rule: a block past the table holds none
        self.squares.get(b).copied().unwrap_or_default().squares()
    }

    /// Take `fired` into block `b`.
    pub(crate) fn take_in(&mut self, b: usize, fired: &Fired) {
        for square in fired.squares.squares() {
            if let Some(when) = fired.when(square) {
                self.join(b, square, when);
            }
        }
    }

    /// Forget every square last fired from before `since`.
    fn forget_before(&mut self, since: u32) {
        for b in 0..self.key.len() {
            for square in self.held(b) {
                if self.when(b, square).is_some_and(|when| when.last < since)
                    && let Some(squares) = self.squares.get_mut(b)
                {
                    *squares = squares.without(square);
                }
            }
        }
    }

    /// As [`HeardBlocks::encode`]: each held square and when, for a row.
    fn encode(&self, enc: &mut Enc, tag: u8) {
        let held =
            || (0..self.key.len()).filter(|b| self.squares.get(*b).is_some_and(|s| !s.is_empty()));
        let blocks = held().count();
        if blocks == 0 {
            return;
        }
        enc.u8(tag);
        enc.len(count(blocks));
        for b in held() {
            enc.u32(count(b));
            // E7: cannot miss: the table holds block `b`
            enc.u32(self.key.get(b).copied().unwrap_or(NO_KEY));
            enc.len(count(self.held(b).count()));
            for square in self.held(b) {
                enc.u8(square.raw());
                // E7: cannot miss: a square the block holds has its ticks
                let when = self.when(b, square).unwrap_or_default();
                enc.u32(when.last);
                enc.u64(when.stretches);
            }
        }
    }
}

/// The rooms of the tables ([`EarTables::new`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EarRooms {
    /// The seats of the match.
    pub seats: u32,
    /// The beacon table's rows.
    pub beacons: u32,
    /// The unit table's rows.
    pub units: u32,
    /// Rows a unit keeps: `sensing.unit_ear_room`.
    pub of_a_unit: u32,
    /// Rows a group keeps: `sensing.group_ear_room`.
    pub of_a_group: u32,
    /// Rows a seat keeps: `sensing.seat_ear_room`.
    pub of_a_seat: u32,
    /// Voices a unit keeps: `radio.unit_voice_room`.
    pub voices_of_a_unit: u32,
    /// Voices a group keeps: `radio.group_voice_room`.
    pub voices_of_a_group: u32,
    /// Voices a seat keeps: `radio.seat_voice_room`.
    pub voices_of_a_seat: u32,
    /// The ticks a holder remembers a shot of its own for.
    pub fired_memory: u32,
}

impl EarRooms {
    /// Every row a unit keeps.
    #[must_use]
    pub const fn whole_unit(&self) -> u32 {
        self.of_a_unit.saturating_add(self.voices_of_a_unit)
    }

    /// Every row a group keeps.
    #[must_use]
    pub const fn whole_group(&self) -> u32 {
        self.of_a_group.saturating_add(self.voices_of_a_group)
    }

    /// Every row a seat keeps.
    #[must_use]
    pub const fn whole_seat(&self) -> u32 {
        self.of_a_seat.saturating_add(self.voices_of_a_seat)
    }
}

/// One noise of the round, as every ear listens for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Sounding {
    pub(crate) noise: Noise,
    /// Where it is heard from: over the square's middle column.
    pub(crate) from: crate::sight::line::End,
}

/// How many scouts of the match ask the way to where guns were heard on one decision
/// tick: each goes on telling which of several squares is the soonest, or prices one walk
/// there and one home. A bound on a tick's work, as the
/// router's repaths a tick are; a scout that waits goes on as if it had heard nothing.
///
/// PLACEHOLDER: one scout a decision tick of the match — owner, at S4's close.
pub(crate) const QUESTIONS_A_DECISION: u32 = 1;

/// What a scout that looks for a clear way to where guns were heard has found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Search {
    /// Whether it waits for its turn to ask the way
    /// ([`crate::world::World::deal_walks`]).
    pub(crate) waiting: bool,
    /// The squares it is telling the soonest of; none unless it waits.
    pub(crate) weighing: Weighing,
    /// The squares it was refused: under a gun it knew of or by a way past one, there or
    /// home, too far to be home from before the Lull, or with no way there.
    pub(crate) refused: Refusals,
    /// The guns and the ground it knew, and the square it asked from, as the last of
    /// them were refused, in one number that is never zero; zero once it knows others.
    pub(crate) stamp: u64,
}

/// Every square of `rows`' patches.
pub(crate) fn squares_of(rows: &[Heard]) -> Patch {
    let patches = rows.iter().map(|heard| heard.patch);
    patches.fold(Patch::EMPTY, Patch::joined)
}

/// The squares a scout is telling the soonest of, over as many turns as it takes, and
/// then the way home from that one: a turn prices no more walks than [`crate::survey`]
/// lets it. All are of something it has heard, and it was refused none of them by what
/// it knows still.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Weighing {
    /// The soonest so far, each as it was priced, and what the walk to it costs; where it
    /// is the only one, what that costs at the least.
    pub(crate) best: Option<(Square, i64)>,
    /// Those no walk was priced to yet.
    pub(crate) left: Patch,
    /// The way home from `best`, once that is told and the way home is priced: what is
    /// left to ask is the way there.
    pub(crate) back: Option<WayHome>,
}

/// A way home as a scout priced it, a turn or more before it sets out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WayHome {
    /// How many ticks it takes.
    pub(crate) ticks: u32,
    /// The columns it goes through all lie in here.
    pub(crate) columns: ColumnBox,
    /// Where home is, the ground its seat was told of and the guns it knew that may reach
    /// into `columns`, in one number that is never zero.
    pub(crate) by: u64,
    /// Whether it was priced once before, by what no longer stood as the scout came to
    /// set out. It is not priced a third time.
    pub(crate) is_second: bool,
}

impl Weighing {
    pub(crate) const NONE: Weighing = Weighing {
        best: None,
        left: Patch::EMPTY,
        back: None,
    };

    /// Whether there is nothing to tell apart.
    pub(crate) fn is_over(&self) -> bool {
        self.best.is_none() && self.left.is_empty()
    }

    /// What is left of it where only `squares` may be gone to.
    pub(crate) fn among(self, squares: Patch) -> Weighing {
        let best = self.best.filter(|(best, _)| squares.holds(*best));
        Weighing {
            best,
            left: self.left.less(self.left.less(squares)),
            back: self.back.filter(|_| best.is_some()),
        }
    }
}

impl WayHome {
    fn sides(&self) -> [i16; 4] {
        let ([lx, ly], [hx, hy]) = (self.columns.min_column(), self.columns.max_column());
        [lx, ly, hx, hy]
    }

    fn row(&self) -> WayHomeRow {
        (self.ticks, self.sides(), self.by, self.is_second)
    }

    /// The way home `row` says, or `None` where no scout holds that.
    fn read((ticks, sides, by, is_second): WayHomeRow) -> Option<WayHome> {
        let [lx, ly, hx, hy] = sides;
        let columns = ColumnBox::new([lx, ly], [hx, hy])?;
        let stands = by != 0 && lx >= 0 && ly >= 0;
        stands.then_some(WayHome {
            ticks,
            columns,
            by,
            is_second,
        })
    }
}

/// The squares a scout was refused, the one refused longest ago first.
///
/// The last [`Refusals::now`] of them were refused by the guns and the ground it knows,
/// from where it stands, and it does not ask for those. The rest are old: it asks for
/// them again, longest ago first, once there is nothing it never asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Refusals {
    /// Their numbers; zeros past `len`.
    squares: [u8; SQUARES],
    len: u16,
    now: u16,
    /// How many of the last were refused since the scout took up the noise it is out to,
    /// or last set out for a square of it; zero while it is out to none.
    since: u16,
}

impl Refusals {
    const NONE: Refusals = Refusals {
        squares: [0; SQUARES],
        len: 0,
        now: 0,
        since: 0,
    };

    /// What `squares`, `now` and `since` say, as a save carries them, or `None` where no
    /// scout holds that.
    fn read(squares: &[u8], now: u16, since: u16) -> Option<Refusals> {
        let mut read = Refusals::NONE;
        for square in squares {
            let square = Square::from_raw(*square);
            if read.all().holds(square) {
                return None;
            }
            read.refuse(square);
        }
        (now <= read.len && since <= read.len).then_some(Refusals { now, since, ..read })
    }

    /// The numbers of the squares, the one refused longest ago first.
    fn listed(&self) -> &[u8] {
        // E7: cannot miss: at most every square of the map is listed, once each
        self.squares.get(..usize::from(self.len)).unwrap_or(&[])
    }

    /// The last `count` of them.
    fn last(&self, count: u16) -> Patch {
        let last = self.listed().iter().rev().take(usize::from(count));
        last.fold(Patch::EMPTY, |last, square| {
            last.joined(Patch::only(Square::from_raw(*square)))
        })
    }

    pub(crate) fn all(&self) -> Patch {
        self.last(self.len)
    }

    /// Those refused by what the scout knows still.
    pub(crate) fn now(&self) -> Patch {
        self.last(self.now)
    }

    /// Those refused since the scout last set out for the noise it is out to.
    pub(crate) fn since(&self) -> Patch {
        self.last(self.since)
    }

    /// Of `squares`, the one refused longest ago.
    pub(crate) fn oldest(&self, squares: Patch) -> Option<Square> {
        let mut listed = self.listed().iter().map(|square| Square::from_raw(*square));
        listed.find(|square| squares.holds(*square))
    }

    /// `square` is refused now.
    pub(crate) fn refuse(&mut self, square: Square) {
        let held = self.listed().iter().position(|raw| *raw == square.raw());
        let len = usize::from(self.len);
        // Whether it is not among the last `count` already.
        let joins = |count: u16| {
            let from = len.checked_sub(usize::from(count));
            held.is_none_or(|at| from.is_some_and(|from| at < from))
        };
        let (now, since) = (joins(self.now), joins(self.since));
        let end = match held {
            Some(at) => {
                if let Some(left) = self.squares.get_mut(at..len) {
                    left.rotate_left(1);
                }
                len.checked_sub(1)
            }
            None => Some(len),
        };
        if let Some(slot) = end.and_then(|end| self.squares.get_mut(end)) {
            *slot = square.raw();
            self.len = self.len.saturating_add(u16::from(held.is_none()));
            self.now = self.now.saturating_add(u16::from(now));
            self.since = self.since.saturating_add(u16::from(since));
        }
    }

    /// The scout knows other guns or other ground, or asks from elsewhere.
    pub(crate) fn grow_old(&mut self) {
        self.now = 0;
    }

    /// The scout sets out, or is out to nothing.
    pub(crate) fn begin_anew(&mut self) {
        self.since = 0;
    }
}

impl Search {
    /// Nothing refused, and nothing to ask.
    const NONE: Search = Search {
        waiting: false,
        weighing: Weighing::NONE,
        refused: Refusals::NONE,
        stamp: 0,
    };
}

impl Default for Search {
    fn default() -> Search {
        Search::NONE
    }
}

/// Where a guard goes to look, and for which noise (M8's `ears4`; `crate::defend::looks`).
/// It is kept until the guard is back in touch: till then its Stake takes it to be out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Leg {
    /// The noise's hidden number.
    pub noise: u32,
    /// The square it goes to the middle of.
    pub square: Square,
    /// The Stake that sent it.
    pub sender: BeaconId,
    /// Whether it has looked, or turned back, and is on its way home.
    pub is_over: bool,
}

/// How many noises a Stake lists as done with ([`Done`]): half of what a group's room
/// holds. Past it the oldest go, and count as done with along with all before them.
pub const DONE_ROOM: usize = 32;

/// The noises a Defend Stake is done with: it sent a guard to look, or found that it could
/// not. A number is given once, in the order the noises began, so what is under `below` is
/// older than every one listed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Done {
    /// The Stake these are kept for, by its id, or [`NO_KEY`].
    key: u32,
    /// Every noise of a lower number is done with; zero until the list was full once.
    below: u32,
    /// Their numbers, ascending; zeros past `len`.
    listed: [u32; DONE_ROOM],
    len: u8,
}

impl Done {
    const NONE: Done = Done {
        key: NO_KEY,
        below: 0,
        listed: [0; DONE_ROOM],
        len: 0,
    };

    fn listed(&self) -> &[u32] {
        // E7: cannot miss: `len` is at most the list's length
        self.listed.get(..usize::from(self.len)).unwrap_or(&[])
    }

    fn holds(&self, noise: u32) -> bool {
        noise < self.below || self.listed().binary_search(&noise).is_ok()
    }

    /// `noise` is done with.
    fn add(&mut self, noise: u32) {
        if self.holds(noise) {
            return;
        }
        if usize::from(self.len) == DONE_ROOM {
            let oldest = self.listed().first().copied();
            // E7: cannot miss: a full list has a first
            let oldest = oldest.map_or(noise, |oldest| oldest.min(noise));
            // E7: rule: no noise is given the last number (`NO_NOISE`)
            self.below = oldest.saturating_add(1);
            if oldest == noise {
                return;
            }
            self.listed.rotate_left(1);
            self.len = self.len.saturating_sub(1);
        }
        let len = usize::from(self.len);
        let at = self.listed().partition_point(|held| *held < noise);
        if let Some(from) = self.listed.get_mut(at..=len) {
            from.rotate_right(1);
            if let Some(slot) = from.first_mut() {
                *slot = noise;
            }
            self.len = self.len.saturating_add(1);
        }
    }

    /// What a row of the snapshot says, or `None` where no Stake holds that.
    fn read(key: u32, below: u32, listed: &[u32]) -> Option<Done> {
        let mut read = Done {
            key,
            below,
            ..Done::NONE
        };
        let ascends = listed
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a < b));
        let holds = !listed.is_empty()
            && listed.len() <= DONE_ROOM
            && ascends
            && listed.first().is_some_and(|first| *first >= below)
            && (below == 0 || listed.len() == DONE_ROOM);
        if !holds {
            return None;
        }
        for (slot, noise) in read.listed.iter_mut().zip(listed) {
            *slot = *noise;
        }
        read.len = u8::try_from(listed.len()).ok()?;
        Some(read)
    }
}

/// Every holder's rows and squares, the board, and the scratch that moves them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct EarTables {
    pub(crate) board: NoiseBoard,
    /// The groups', a block a naming Stake's row.
    pub(crate) groups: HeardBlocks,
    /// The units', a block a unit row.
    pub(crate) units: HeardBlocks,
    /// The seats', a block a seat.
    pub(crate) seats: HeardBlocks,
    pub(crate) fired_groups: FiredBlocks,
    pub(crate) fired_units: FiredBlocks,
    pub(crate) fired_seats: FiredBlocks,
    /// The number of the noise each unit row is out to look at, or [`NO_NOISE`].
    claims: Reserved<u32>,
    /// Whether each unit row, a scout's, has gone to look since it last scanned a cell
    /// ([`EarTables::owes_a_cell`]).
    owing: Reserved<bool>,
    /// What each unit row, a scout's, was refused, and whether it waits to ask.
    searches: Reserved<Search>,
    /// The unit row from which each seat's next to ask the way is looked for.
    turns: Reserved<u32>,
    /// Where each unit row, a guard's, is out to look.
    legs: Reserved<Option<Leg>>,
    /// The noises each beacon row, a Defend Stake's, is done with.
    done: Reserved<Done>,
    /// Scratch, empty between ticks: the rows whose turn it is.
    pub(crate) granted: Reserved<usize>,
    /// Scratch, empty between ticks: the round's noises.
    pub(crate) soundings: Reserved<Sounding>,
    /// Scratch: the rows one report or one hand-off moves.
    pub(crate) moved: Reserved<Heard>,
    /// Scratch: the rows a pass that re-forms the groups gathered, each with the
    /// holder it is for, as `World::regroup` packs one.
    pub(crate) gather: Reserved<(u32, Heard)>,
    /// Scratch: as `gather`, the squares fired from.
    pub(crate) gather_fired: Reserved<(u32, Fired)>,
}

impl EarTables {
    /// The hash tag of the claims, after [`HeardBlocks::SEAT_LOOKED_HASH_TAG`].
    pub const CLAIM_HASH_TAG: u8 = 73;
    /// The hash tag of who owes a cell, after [`HeardBlocks::UNIT_HANDED_HASH_TAG`].
    pub const OWING_HASH_TAG: u8 = 75;
    /// The hash tag of what scouts were refused, after
    /// [`crate::attack::AttackTable::FORCE_BELIEF_HASH_TAG`].
    pub const SEARCH_HASH_TAG: u8 = 78;
    /// The hash tag of the seats' turns to ask the way.
    pub const TURN_HASH_TAG: u8 = 79;
    /// The hash tag of the guards out to look.
    pub const LEG_HASH_TAG: u8 = 80;
    /// The hash tag of the noises Stakes are done with.
    pub const DONE_HASH_TAG: u8 = 81;

    /// Tables of `rooms`, nobody having heard anything.
    #[must_use]
    pub fn new(rooms: EarRooms) -> EarTables {
        let mut tables = EarTables::default();
        tables.reserve(rooms);
        tables
    }

    /// The rooms [`EarTables::new`] gives, kept for what is held.
    pub fn reserve(&mut self, rooms: EarRooms) {
        self.board.reserve();
        self.groups
            .reserve(rooms.beacons, (rooms.of_a_group, rooms.voices_of_a_group));
        self.units
            .reserve(rooms.units, (rooms.of_a_unit, rooms.voices_of_a_unit));
        self.seats
            .reserve(rooms.seats, (rooms.of_a_seat, rooms.voices_of_a_seat));
        self.fired_groups.reserve(rooms.beacons, rooms.fired_memory);
        self.fired_units.reserve(rooms.units, rooms.fired_memory);
        self.fired_seats.reserve(rooms.seats, rooms.fired_memory);
        let units = crate::math::index::row(rooms.units);
        self.claims.reserve_total(units);
        self.claims.resize(units, NO_NOISE);
        self.owing.reserve_total(units);
        self.owing.resize(units, false);
        self.searches.reserve_total(units);
        self.searches.resize(units, Search::NONE);
        self.legs.reserve_total(units);
        self.legs.resize(units, None);
        let beacons = crate::math::index::row(rooms.beacons);
        self.done.reserve_total(beacons);
        self.done.resize(beacons, Done::NONE);
        let seats = crate::math::index::row(rooms.seats);
        self.turns.reserve_total(seats);
        self.turns.resize(seats, 0);
        self.granted
            .reserve_total(crate::math::index::row(QUESTIONS_A_DECISION));
        self.soundings.reserve_total(SQUARES);
        let widest = rooms
            .whole_seat()
            .max(rooms.whole_group())
            .max(rooms.whole_unit());
        self.moved.reserve_total(crate::math::index::row(widest));
        // At most one source a Stake that a new group holds, and so a beacon row's
        // worth of whole blocks.
        self.gather.reserve_total(crate::math::index::row(
            rooms.beacons.saturating_mul(widest),
        ));
        self.gather_fired
            .reserve_total(crate::math::index::row(rooms.beacons));
    }

    /// The groups' rows, a block a naming Stake's row.
    #[must_use]
    pub const fn groups(&self) -> &HeardBlocks {
        &self.groups
    }

    /// The units' rows, a block a unit row.
    #[must_use]
    pub const fn units(&self) -> &HeardBlocks {
        &self.units
    }

    /// The seats' rows, a block a seat.
    #[must_use]
    pub const fn seats(&self) -> &HeardBlocks {
        &self.seats
    }

    /// The number of the noise the unit in `row` is out to look at.
    pub(crate) fn claim_of(&self, row: usize) -> Option<u32> {
        self.claims
            .get(row)
            .copied()
            .filter(|noise| *noise != NO_NOISE)
    }

    /// The unit in `row` is out to look at `noise`, or at none.
    pub(crate) fn set_claim(&mut self, row: usize, noise: Option<u32>) {
        if let Some(slot) = self.claims.get_mut(row) {
            // E7: rule: no claim is written as the number no noise has
            *slot = noise.unwrap_or(NO_NOISE);
        }
    }

    /// Whether the scout in unit row `row` has gone to look since it last scanned a
    /// cell: a Stake's only scout scans one before it goes to look again.
    pub(crate) fn owes_a_cell(&self, row: usize) -> bool {
        self.owing.get(row) == Some(&true)
    }

    /// The scout in unit row `row` owes a cell, or no longer does.
    pub(crate) fn set_owing(&mut self, row: usize, owes: bool) {
        if let Some(slot) = self.owing.get_mut(row) {
            *slot = owes;
        }
    }

    /// The unit rows that owe a cell, ascending.
    fn owing(&self) -> impl Iterator<Item = u32> + '_ {
        let rows = self.owing.iter().enumerate().filter(|(_, owes)| **owes);
        rows.map(|(row, _)| count(row))
    }

    /// What the scout in unit row `row` was refused.
    pub(crate) fn search_of(&self, row: usize) -> Search {
        // E7: rule: a row past the table has asked for nothing
        self.searches.get(row).copied().unwrap_or(Search::NONE)
    }

    /// Whether the scout in unit row `row` was refused anything, or waits to ask.
    pub(crate) fn is_searching(&self, row: usize) -> bool {
        self.searches
            .get(row)
            .is_some_and(|search| *search != Search::NONE)
    }

    pub(crate) fn set_search(&mut self, row: usize, search: &Search) {
        if let Some(slot) = self.searches.get_mut(row) {
            *slot = *search;
        }
    }

    /// Of the unit rows `of` says yes to that wait to ask the way, one: of those out to
    /// a noise already, or else of the others, the one that began to tell its squares
    /// apart in a turn before, or else the first from the turn of seat `seat` on and
    /// round again. The seat's next turn begins past it, but where it is out to a noise:
    /// such a one is served out of the round, and those that are not keep their places.
    pub(crate) fn take_turn(&mut self, seat: usize, of: impl Fn(usize) -> bool) -> Option<usize> {
        let count = self.searches.len();
        let turn = self.turns.get_mut(seat)?;
        let from = crate::math::index::row(*turn).min(count);
        let (mut of_those_out, mut of_the_others) = ([None; 2], [None; 2]);
        for row in (from..count).chain(0..from) {
            let search = self.searches.get(row).filter(|search| search.waiting);
            let Some(search) = search.filter(|_| of(row)) else {
                continue;
            };
            let is_out = self.claims.get(row).is_some_and(|noise| *noise != NO_NOISE);
            let [begun, not_begun] = if is_out {
                &mut of_those_out
            } else {
                &mut of_the_others
            };
            let slot = if search.weighing.is_over() {
                not_begun
            } else {
                begun
            };
            *slot = slot.or(Some(row));
        }
        if let Some(out) = of_those_out.into_iter().flatten().next() {
            return Some(out);
        }
        let next = of_the_others.into_iter().flatten().next()?;
        *turn = u32::try_from(next).ok()?.saturating_add(1);
        Some(next)
    }

    /// Forget what every scout was refused, and who waits to ask the way.
    pub(crate) fn clear_searches(&mut self) {
        self.searches.fill(Search::NONE);
    }

    /// Every search that holds something, by its unit row, ascending.
    fn searching(&self) -> impl Iterator<Item = (u32, &Search)> + '_ {
        let rows = self.searches.iter().enumerate();
        rows.filter(|(_, search)| **search != Search::NONE)
            .map(|(row, search)| (count(row), search))
    }

    /// Where the guard in unit row `row` is out to look.
    pub(crate) fn leg_of(&self, row: usize) -> Option<Leg> {
        self.legs.get(row).copied().flatten()
    }

    /// The guard in unit row `row` is out to look at `leg`, or at none.
    pub(crate) fn set_leg(&mut self, row: usize, leg: Option<Leg>) {
        if let Some(slot) = self.legs.get_mut(row) {
            *slot = leg;
        }
    }

    /// Whether the Stake in beacon row `row`, whose id is `key`, is done with `noise`.
    pub(crate) fn is_done_with(&self, (row, key): (usize, u32), noise: u32) -> bool {
        self.done
            .get(row)
            .is_some_and(|done| done.key == key && done.holds(noise))
    }

    /// The Stake in beacon row `row`, whose id is `key`, is done with `noise`.
    pub(crate) fn done_with(&mut self, (row, key): (usize, u32), noise: u32) {
        if let Some(done) = self.done.get_mut(row) {
            if done.key != key {
                *done = Done { key, ..Done::NONE };
            }
            done.add(noise);
        }
    }

    /// Forget what the Stakes that `stays` does not say yes to, by row and id, were done
    /// with.
    pub(crate) fn forget_the_done(&mut self, stays: impl Fn(usize, u32) -> bool) {
        for (row, done) in self.done.iter_mut().enumerate() {
            if done.key != NO_KEY && !stays(row, done.key) {
                *done = Done::NONE;
            }
        }
    }

    /// Every guard out to look, by its unit row, ascending.
    pub(crate) fn out_to_look(&self) -> impl Iterator<Item = (u32, Leg)> + '_ {
        let rows = self.legs.iter().enumerate();
        rows.filter_map(|(row, leg)| Some((count(row), (*leg)?)))
    }

    /// Every Stake that is done with a noise, by its beacon row, ascending.
    fn those_done(&self) -> impl Iterator<Item = (u32, &Done)> + '_ {
        let rows = self.done.iter().enumerate();
        rows.filter(|(_, done)| done.len > 0)
            .map(|(row, done)| (count(row), done))
    }

    /// Every claim: a unit row and its noise's number, ascending by row.
    fn claimed(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        (0..self.claims.len()).filter_map(|row| Some((count(row), self.claim_of(row)?)))
    }

    /// The squares that fire now.
    #[must_use]
    pub const fn board(&self) -> &NoiseBoard {
        &self.board
    }

    /// Forget every row last heard before `rows`, and every square last fired from
    /// before `fired`.
    pub(crate) fn forget_before(&mut self, rows: u32, fired: u32) {
        for blocks in [&mut self.groups, &mut self.units, &mut self.seats] {
            for b in 0..blocks.blocks() {
                blocks.forget(b, |row| row.last < rows);
            }
        }
        for blocks in [
            &mut self.fired_groups,
            &mut self.fired_units,
            &mut self.fired_seats,
        ] {
            blocks.forget_before(fired);
        }
    }

    /// The board, then each kind of holder's rows, then their squares, then what was
    /// looked at, who is out to look, what was handed over, who owes a cell, what scouts
    /// were refused, and the seats' turns to ask the way: each nothing while it holds
    /// nothing (decisions-log item 136's block rule).
    pub fn encode(&self, enc: &mut Enc) {
        self.board.encode(enc);
        self.groups
            .encode(enc, HeardBlocks::GROUP_HASH_TAG, Family::Guns);
        self.units
            .encode(enc, HeardBlocks::UNIT_HASH_TAG, Family::Guns);
        self.seats
            .encode(enc, HeardBlocks::SEAT_HASH_TAG, Family::Guns);
        self.fired_groups.encode(enc, FiredBlocks::GROUP_HASH_TAG);
        self.fired_units.encode(enc, FiredBlocks::UNIT_HASH_TAG);
        self.fired_seats.encode(enc, FiredBlocks::SEAT_HASH_TAG);
        self.encode_the_looking(enc);
        for (blocks, tag) in [
            (&self.units, HeardBlocks::UNIT_VOICE_HASH_TAG),
            (&self.groups, HeardBlocks::GROUP_VOICE_HASH_TAG),
            (&self.seats, HeardBlocks::SEAT_VOICE_HASH_TAG),
        ] {
            blocks.encode(enc, tag, Family::Voices);
        }
    }

    /// The part of [`EarTables::encode`] that is there for the scouts that go to look:
    /// from what was looked at on.
    pub fn encode_the_looking(&self, enc: &mut Enc) {
        self.groups
            .encode_looked(enc, HeardBlocks::GROUP_LOOKED_HASH_TAG);
        self.units
            .encode_looked(enc, HeardBlocks::UNIT_LOOKED_HASH_TAG);
        self.seats
            .encode_looked(enc, HeardBlocks::SEAT_LOOKED_HASH_TAG);
        let claims = self.claimed().count();
        if claims > 0 {
            enc.u8(EarTables::CLAIM_HASH_TAG);
            enc.len(count(claims));
            for (row, noise) in self.claimed() {
                enc.u32(row);
                enc.u32(noise);
            }
        }
        self.units
            .encode_handed(enc, HeardBlocks::UNIT_HANDED_HASH_TAG);
        let owing = self.owing().count();
        if owing > 0 {
            enc.u8(EarTables::OWING_HASH_TAG);
            enc.len(count(owing));
            for row in self.owing() {
                enc.u32(row);
            }
        }
        let searches = self.searching().count();
        if searches > 0 {
            enc.u8(EarTables::SEARCH_HASH_TAG);
            enc.len(count(searches));
            for (row, search) in self.searching() {
                enc.u32(row);
                enc.bool(search.waiting);
                enc.bool(search.weighing.best.is_some());
                if let Some((best, cost)) = search.weighing.best {
                    enc.u8(best.raw());
                    enc.i64(cost);
                }
                for word in search.weighing.left.words() {
                    enc.u64(word);
                }
                let refused = &search.refused;
                enc.len(u32::from(refused.len));
                enc.bytes(refused.listed());
                enc.u16(refused.now);
                enc.u16(refused.since);
                enc.u64(search.stamp);
                enc.bool(search.weighing.back.is_some());
                if let Some(back) = search.weighing.back {
                    enc.u32(back.ticks);
                    for side in back.sides() {
                        enc.i32(i32::from(side));
                    }
                    enc.u64(back.by);
                    enc.bool(back.is_second);
                }
            }
        }
        if self.turns.iter().any(|turn| *turn > 0) {
            enc.u8(EarTables::TURN_HASH_TAG);
            enc.len(count(self.turns.len()));
            for turn in &self.turns {
                enc.u32(*turn);
            }
        }
        let legs = self.out_to_look().count();
        if legs > 0 {
            enc.u8(EarTables::LEG_HASH_TAG);
            enc.len(count(legs));
            for (row, leg) in self.out_to_look() {
                enc.u32(row);
                enc.u32(leg.noise);
                enc.u8(leg.square.raw());
                enc.u32(leg.sender.raw());
                enc.bool(leg.is_over);
            }
        }
        let done = self.those_done().count();
        if done > 0 {
            enc.u8(EarTables::DONE_HASH_TAG);
            enc.len(count(done));
            for (row, done) in self.those_done() {
                enc.u32(row);
                enc.u32(done.key);
                enc.u32(done.below);
                enc.len(u32::from(done.len));
                for noise in done.listed() {
                    enc.u32(*noise);
                }
            }
        }
    }
}

/// One noise on the board as the snapshot carries it: its square, its number, the
/// ticks of its first and last shot, and the seats an event told of it, a bit each.
pub type NoiseRow = (u8, u32, u32, u32, u64);

/// One square a holder's guns fired from as the snapshot carries it: the square, the
/// last tick, and the stretches before it, a bit each.
pub type FiredRow = (u8, u32, u64);

/// One [`Heard`] as the snapshot carries it: its noise and that noise's square;
/// what made it and what it sounds like ([`SoundKind::id`]); its patch's words; its
/// [`Strength::id`]; the ticks of the first and last shot heard and of the first
/// telling; whether its seat was told it is tight; the words of the squares looked
/// at; and whether any of it was handed to the unit that holds it.
pub type HeardRow = (
    u32,
    u8,
    u8,
    u8,
    [u64; 4],
    u8,
    u32,
    u32,
    u32,
    bool,
    [u64; 4],
    bool,
);

/// What one scout was refused as the snapshot carries it ([`EarsFile::searches`]): its
/// unit row; whether it waits; the soonest square so far with what the walk there costs,
/// and the words of those still to weigh; the squares it was refused, longest ago first;
/// how many of the last by what it knows still, and how many since it set out; what
/// it knew, in one number; and the way home from the soonest, once priced.
pub type SearchRow = (
    u32,
    bool,
    Option<(u8, i64)>,
    [u64; 4],
    Vec<u8>,
    u16,
    u16,
    u64,
    Option<WayHomeRow>,
);

/// A way home a scout priced as the snapshot carries it: its ticks; the columns it lies
/// in, `[min x, min y, max x, max y]`; what it was priced by, in one number; and whether
/// it was priced twice.
pub type WayHomeRow = (u32, [i16; 4], u64, bool);

/// One kind of holder's blocks of `R` as the snapshot carries them, in block order,
/// the ones that hold nothing left out: each block's index, its key and its rows.
pub type BlockRows<R> = Vec<(u32, u32, Vec<R>)>;

/// [`EarTables`] as the snapshot carries them.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct EarsFile {
    /// The board, ascending by square.
    pub board: Vec<NoiseRow>,
    /// The number the next noise gets.
    pub next: u32,
    /// The groups' rows, each block's ascending by noise.
    pub groups: BlockRows<HeardRow>,
    /// The units'.
    pub units: BlockRows<HeardRow>,
    /// The seats'.
    pub seats: BlockRows<HeardRow>,
    /// The squares each group's guns fired from, ascending.
    pub fired_groups: BlockRows<FiredRow>,
    /// Each unit's.
    pub fired_units: BlockRows<FiredRow>,
    /// Each seat's.
    pub fired_seats: BlockRows<FiredRow>,
    /// Who is out to look at what: a unit row and its noise's number, ascending by
    /// row.
    pub claims: Vec<(u32, u32)>,
    /// The unit rows of the scouts that have gone to look since they last scanned a
    /// cell, ascending.
    pub owing: Vec<u32>,
    /// What each scout that asks the way has found, or waits to, ascending by unit row
    /// ([`SearchRow`]).
    pub searches: Vec<SearchRow>,
    /// The unit row each seat's next turn to ask the way begins at, or nothing while
    /// none has had one.
    pub turns: Vec<u32>,
    /// The guards out to look (M8's `ears4`), ascending by row ([`LegRow`]).
    pub legs: Vec<LegRow>,
    /// The noises each Defend Stake is done with: its beacon row, its id, the number every
    /// lower one of which is done with, and the others, ascending; by row.
    pub done: Vec<(u32, u32, u32, Vec<u32>)>,
}

/// A guard out to look as the snapshot carries it ([`Leg`]): its unit row, its noise's
/// number, the number of the square it goes to, the id of the Stake that sent it, and
/// whether it is on its way home.
pub type LegRow = (u32, u32, u16, u32, bool);

/// A column of an [`EarsFile`] that no run writes, by its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EarsRefused(pub &'static str);

/// Whom a restore finds a block may be kept for: every id by its row.
#[derive(Clone, Copy, Debug)]
pub struct EarHolders<'a> {
    /// The beacon table's ids.
    pub beacons: &'a [u32],
    /// The unit table's ids.
    pub units: &'a [u32],
    /// The tick of the save.
    pub tick: u32,
    /// `sensing.ear_tight_squares`.
    pub tight: u32,
}

impl EarsFile {
    /// `tables` as the snapshot carries them.
    #[must_use]
    pub fn of(tables: &EarTables) -> EarsFile {
        let heard = |blocks: &HeardBlocks| {
            (0..blocks.blocks())
                .filter(|b| !blocks.rows(*b).is_empty())
                .map(|b| {
                    let rows = blocks.rows(b).iter().map(|row| {
                        (
                            row.noise,
                            row.source.raw(),
                            row.made_by.id(),
                            row.sounds_like.id(),
                            row.patch.words(),
                            row.strength.id(),
                            row.first,
                            row.last,
                            row.told,
                            row.announced,
                            row.looked.words(),
                            row.handed,
                        )
                    });
                    // E7: cannot miss: the table holds block `b`
                    let key = blocks.key.get(b).copied().unwrap_or(NO_KEY);
                    (count(b), key, rows.collect())
                })
                .collect()
        };
        let fired = |blocks: &FiredBlocks| {
            (0..blocks.key.len())
                .filter(|b| blocks.squares.get(*b).is_some_and(|s| !s.is_empty()))
                .map(|b| {
                    let rows = blocks
                        .held(b)
                        .filter_map(|square| Some((square, blocks.when(b, square)?)))
                        .map(|(square, when)| (square.raw(), when.last, when.stretches));
                    // E7: cannot miss: the table holds block `b`
                    let key = blocks.key.get(b).copied().unwrap_or(NO_KEY);
                    (count(b), key, rows.collect())
                })
                .collect()
        };
        EarsFile {
            board: tables
                .board
                .rows
                .iter()
                .map(|noise| {
                    (
                        noise.square.raw(),
                        noise.number,
                        noise.first,
                        noise.last,
                        noise.said,
                    )
                })
                .collect(),
            next: tables.board.next,
            groups: heard(&tables.groups),
            units: heard(&tables.units),
            seats: heard(&tables.seats),
            fired_groups: fired(&tables.fired_groups),
            fired_units: fired(&tables.fired_units),
            fired_seats: fired(&tables.fired_seats),
            claims: tables.claimed().collect(),
            owing: tables.owing().collect(),
            searches: tables
                .searching()
                .map(|(row, search)| {
                    let refused = &search.refused;
                    (
                        row,
                        search.waiting,
                        search.weighing.best.map(|(best, cost)| (best.raw(), cost)),
                        search.weighing.left.words(),
                        refused.listed().to_vec(),
                        refused.now,
                        refused.since,
                        search.stamp,
                        search.weighing.back.map(|back| back.row()),
                    )
                })
                .collect(),
            turns: if tables.turns.iter().any(|turn| *turn > 0) {
                tables.turns.to_vec()
            } else {
                Vec::new()
            },
            legs: tables
                .out_to_look()
                .map(|(row, leg)| {
                    let square = u16::from(leg.square.raw());
                    (row, leg.noise, square, leg.sender.raw(), leg.is_over)
                })
                .collect(),
            done: tables
                .those_done()
                .map(|(row, done)| (row, done.key, done.below, done.listed().to_vec()))
                .collect(),
        }
    }

    /// The tables of `rooms` that hold this.
    ///
    /// # Errors
    ///
    /// [`EarsRefused`] for what no run writes: rows out of order or twice, more
    /// than a room, a block for no holder or an empty one, a kind or a strength
    /// this build does not define, a voice said to be of a kind too faint to tell or of
    /// none though it was clear, a number not yet given, ticks out of order or
    /// not yet played, a patch that does not hold its noise's square, a square looked
    /// at outside its patch, a noise with two squares, a telling where none was due,
    /// a group's or a seat's row said to be handed to it,
    /// and claims out of order, past the units or on a number not yet given. Whether
    /// a claim is a scout's, on a noise it knows of, is the snapshot's to say
    /// (`Snapshot::check_claims`).
    pub fn restore(
        &self,
        rooms: EarRooms,
        holders: EarHolders<'_>,
    ) -> Result<EarTables, EarsRefused> {
        let mut tables = EarTables::new(rooms);
        // Every number met and its square: one noise has one.
        let mut sources: Vec<(u32, u8)> = Vec::new();
        tables
            .board
            .rows
            .extend(self.board_rows(rooms.seats, holders.tick)?);
        for noise in &tables.board.rows {
            sources.push((noise.number, noise.square.raw()));
        }
        tables.board.next = self.next;
        let seat_keys: Vec<u32> = (0..rooms.seats).collect();
        for (file, blocks, keys, what) in [
            (
                &self.groups,
                &mut tables.groups,
                holders.beacons,
                "ears_groups",
            ),
            (&self.units, &mut tables.units, holders.units, "ears_units"),
            (&self.seats, &mut tables.seats, &seat_keys, "ears_seats"),
        ] {
            let refused = || EarsRefused(what);
            let told = what == "ears_seats";
            let handed = what == "ears_units";
            check_blocks(file, blocks.blocks(), keys).ok_or_else(refused)?;
            for (b, key, rows) in file {
                let b = crate::math::index::row(*b);
                blocks.reset(b, *key);
                let mut after = None;
                for row in rows {
                    let heard = self
                        .heard(row, holders.tick)
                        .filter(|heard| after.is_none_or(|after| after < heard.noise))
                        .filter(|heard| {
                            !heard.announced || (told && heard.patch.count() <= holders.tight)
                        })
                        .filter(|heard| !heard.handed || handed)
                        .ok_or_else(refused)?;
                    after = Some(heard.noise);
                    sources.push((heard.noise, heard.source.raw()));
                    if blocks.is_full_of(b, heard.family()) {
                        return Err(refused());
                    }
                    blocks.write(b, heard, |_| 0);
                }
            }
        }
        sources.sort_unstable();
        let two = sources
            .iter()
            .zip(sources.iter().skip(1))
            .any(|(a, b)| a.0 == b.0 && a.1 != b.1);
        if two {
            return Err(EarsRefused("ears_noise"));
        }
        for (file, blocks, keys, what) in [
            (
                &self.fired_groups,
                &mut tables.fired_groups,
                holders.beacons,
                "ears_fired_groups",
            ),
            (
                &self.fired_units,
                &mut tables.fired_units,
                holders.units,
                "ears_fired_units",
            ),
            (
                &self.fired_seats,
                &mut tables.fired_seats,
                &seat_keys,
                "ears_fired_seats",
            ),
        ] {
            let refused = || EarsRefused(what);
            check_blocks(file, blocks.key.len(), keys).ok_or_else(refused)?;
            for (b, key, rows) in file {
                let b = crate::math::index::row(*b);
                blocks.reset(b, *key);
                let mut after = None;
                for (square, last, stretches) in rows {
                    let when = When {
                        last: *last,
                        stretches: *stretches,
                    };
                    if after.is_some_and(|after| after >= *square)
                        || !when.can_be(holders.tick, blocks.span)
                    {
                        return Err(refused());
                    }
                    after = Some(*square);
                    blocks.join(b, Square::from_raw(*square), when);
                }
            }
        }
        self.claims_into(&mut tables, rooms.units)?;
        self.looks_into(&mut tables, (rooms.units, holders.beacons))?;
        Ok(tables)
    }

    /// The guards out to look and what their Stakes are done with, read back into
    /// `tables`, for `units` unit rows and Stakes of the ids `beacons`. Whether each is a
    /// guard of a Stake that looks is the snapshot's to say (`Snapshot::check_claims`).
    fn looks_into(
        &self,
        tables: &mut EarTables,
        (units, beacons): (u32, &[u32]),
    ) -> Result<(), EarsRefused> {
        let mut after = None;
        for (row, noise, square, sender, is_over) in &self.legs {
            let square = u8::try_from(*square).map_err(|_| EarsRefused("ears_legs"))?;
            if after.is_some_and(|after| after >= *row)
                || *row >= units
                || *noise >= self.next
                || *sender == BeaconId::NONE.raw()
            {
                return Err(EarsRefused("ears_legs"));
            }
            after = Some(*row);
            let leg = Leg {
                noise: *noise,
                square: Square::from_raw(square),
                sender: BeaconId::new(*sender),
                is_over: *is_over,
            };
            tables.set_leg(crate::math::index::row(*row), Some(leg));
        }
        let mut after = None;
        for (row, key, below, listed) in &self.done {
            let refused = EarsRefused("ears_done");
            let at = crate::math::index::row(*row);
            let done = Done::read(*key, *below, listed).ok_or(refused)?;
            if after.is_some_and(|after| after >= *row)
                || beacons.get(at) != Some(key)
                || listed.last().is_none_or(|last| *last >= self.next)
            {
                return Err(refused);
            }
            after = Some(*row);
            // E7: rule: a row past the table is refused above, by its id
            if let Some(slot) = tables.done.get_mut(at) {
                *slot = done;
            }
        }
        Ok(())
    }

    /// The claims and who owes a cell read back into `tables`, which hold `units` unit rows.
    fn claims_into(&self, tables: &mut EarTables, units: u32) -> Result<(), EarsRefused> {
        let mut after = None;
        for (row, noise) in &self.claims {
            let stands =
                after.is_none_or(|after| after < *row) && *row < units && *noise < self.next;
            if !stands {
                return Err(EarsRefused("ears_claims"));
            }
            after = Some(*row);
            tables.set_claim(crate::math::index::row(*row), Some(*noise));
        }
        let ascending = self
            .owing
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a < b));
        if !ascending || self.owing.iter().any(|row| *row >= units) {
            return Err(EarsRefused("ears_owing"));
        }
        // Whoever is out owes one.
        let owes = |(row, _): &(u32, u32)| self.owing.binary_search(row).is_ok();
        if !self.claims.iter().all(owes) {
            return Err(EarsRefused("ears_owing"));
        }
        for row in &self.owing {
            tables.set_owing(crate::math::index::row(*row), true);
        }
        let mut after = None;
        for (row, waiting, best, left, squares, now, since, stamp, back) in &self.searches {
            let Some(refused) = Refusals::read(squares, *now, *since) else {
                return Err(EarsRefused("ears_searches"));
            };
            let search = Search {
                waiting: *waiting,
                weighing: Weighing {
                    best: best.map(|(best, cost)| (Square::from_raw(best), cost)),
                    left: Patch::from_words(*left),
                    back: back
                        .map(|back| WayHome::read(back).ok_or(EarsRefused("ears_searches")))
                        .transpose()?,
                },
                refused,
                stamp: *stamp,
            };
            let out = self.claims.iter().any(|(of, _)| of == row);
            let stands = after.is_none_or(|after| after < *row)
                && *row < units
                && search != Search::NONE
                && (search.waiting || search.weighing.is_over())
                && search.weighing.left.crossed(refused.now()).is_empty()
                && search.weighing.best.is_none_or(|(best, cost)| {
                    cost >= 0 && !refused.now().holds(best) && !search.weighing.left.holds(best)
                })
                && (back.is_none()
                    || search.weighing.best.is_some() && search.weighing.left.is_empty())
                && (*stamp == 0) == (*now == 0)
                && (*since == 0 || out);
            if !stands {
                return Err(EarsRefused("ears_searches"));
            }
            after = Some(*row);
            tables.set_search(crate::math::index::row(*row), &search);
        }
        let turns = &self.turns;
        let taken = turns.len() == tables.turns.len()
            && turns.iter().all(|turn| *turn <= units)
            && turns.iter().any(|turn| *turn > 0);
        if !turns.is_empty() && !taken {
            return Err(EarsRefused("ears_turns"));
        }
        for (slot, turn) in tables.turns.iter_mut().zip(turns) {
            *slot = *turn;
        }
        Ok(())
    }

    /// The board read back, for a match of `seats_of_match` seats saved at `tick`.
    fn board_rows(&self, seats_of_match: u32, tick: u32) -> Result<Vec<Noise>, EarsRefused> {
        // A tick gives a number to each square at most.
        let given = u64::from(tick).saturating_add(1).saturating_mul(256);
        if u64::from(self.next) > given {
            return Err(EarsRefused("ears_board"));
        }
        let mut board: Vec<Noise> = Vec::new();
        // The bits of the seats of the match.
        let seats = (0..64)
            .filter(|seat| u32::from(*seat) < seats_of_match)
            .fold(0, |bits, seat| bits | seat_bit(seat));
        for (square, number, first, last, said) in &self.board {
            let after = board.last().map(|noise| noise.square.raw());
            if after.is_some_and(|after| after >= *square)
                || *number >= self.next
                || first > last
                || *last > tick
                || said & !seats != 0
            {
                return Err(EarsRefused("ears_board"));
            }
            board.push(Noise {
                square: Square::from_raw(*square),
                number: *number,
                first: *first,
                last: *last,
                said: *said,
            });
        }
        Ok(board)
    }

    /// `row` read back, or `None` for one no run writes.
    fn heard(&self, row: &HeardRow, tick: u32) -> Option<Heard> {
        let (
            noise,
            source,
            made_by,
            sounds_like,
            words,
            strength,
            first,
            last,
            told,
            announced,
            looked,
            handed,
        ) = *row;
        let heard = Heard {
            noise,
            source: Square::from_raw(source),
            made_by: SoundKind::from_id(made_by)?,
            sounds_like: SoundKind::from_id(sounds_like)?,
            patch: Patch::from_words(words),
            strength: Strength::from_id(strength)?,
            first,
            last,
            told,
            looked: Patch::from_words(looked),
            handed,
            announced,
        };
        // Nobody lies about its set yet, so what is heard of it is what it is.
        let kind = match heard.made_by {
            SoundKind::Gunfire => heard.sounds_like == SoundKind::Gunfire,
            made_by if heard.strength == Strength::Faint => {
                made_by.is_a_set() && heard.sounds_like == SoundKind::Voice
            }
            made_by => made_by.is_a_set() && heard.sounds_like == made_by,
        };
        let stands = kind
            && noise < self.next
            && heard.patch.holds(heard.source)
            && heard.looked.less(heard.patch).is_empty()
            && first <= last
            && last <= tick
            && first <= told
            && told <= tick;
        stands.then_some(heard)
    }
}

/// Whether `file`'s blocks are ones a table of `blocks` writes: ascending, each
/// holding something, and each kept for the holder in its row, `keys` naming them.
fn check_blocks<R>(file: &BlockRows<R>, blocks: usize, keys: &[u32]) -> Option<()> {
    let mut after = None;
    for (b, key, rows) in file {
        let at = crate::math::index::row(*b);
        let stands = after.is_none_or(|after| after < *b)
            && at < blocks
            && keys.get(at) == Some(key)
            && !rows.is_empty();
        if !stands {
            return None;
        }
        after = Some(*b);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(noise: u32, last: u32) -> Heard {
        Heard {
            noise,
            source: Square::FIRST,
            patch: Patch::only(Square::FIRST),
            first: last,
            last,
            told: last,
            ..BLANK
        }
    }

    fn patch(squares: &[u8]) -> Patch {
        squares.iter().fold(Patch::EMPTY, |patch, raw| {
            patch.joined(Patch::only(Square::from_raw(*raw)))
        })
    }

    /// A noise done with stays so, whatever was done with since: a full list lets its oldest
    /// go, and takes all that are older for done with.
    #[test]
    fn a_noise_done_with_stays_so() {
        let mut done = Done {
            key: 1,
            ..Done::NONE
        };
        // The even numbers from 1000 down.
        for (at, ()) in (0_u32..).zip([(); DONE_ROOM]) {
            done.add(1_000 - 2 * at);
        }
        let first = done.listed().first().copied();
        assert_eq!(first, Some(938));
        assert!(!done.holds(5) && !done.holds(939), "never done with");
        done.add(939);
        assert!(done.holds(938) && done.holds(939) && done.holds(940));
        assert!(done.holds(5), "older than all it lists");
        assert_eq!(done.listed().first(), Some(&939));
        assert_eq!(done.listed().len(), DONE_ROOM);
        assert!(done.listed().is_sorted());
        done.add(3);
        assert_eq!(done.listed().first(), Some(&939), "it was already");
        assert_eq!(
            Done::read(done.key, done.below, done.listed()),
            Some(done),
            "read back as it was"
        );
    }

    /// Of several refused the one refused longest ago is told, whatever its number, and
    /// one refused again is the latest of them.
    #[test]
    fn the_one_refused_longest_ago_is_the_oldest() {
        let mut refused = Refusals::NONE;
        for raw in [9, 4, 7] {
            refused.refuse(Square::from_raw(raw));
        }
        let oldest = |refused: &Refusals, of: &[u8]| refused.oldest(patch(of)).map(Square::raw);
        assert_eq!(oldest(&refused, &[4, 7, 9]), Some(9));
        assert_eq!(oldest(&refused, &[4, 7]), Some(4));
        assert_eq!(oldest(&refused, &[5]), None);
        refused.refuse(Square::from_raw(9));
        assert_eq!(oldest(&refused, &[4, 7, 9]), Some(4));
        refused.refuse(Square::from_raw(4));
        assert_eq!(oldest(&refused, &[4, 7, 9]), Some(7));
    }

    /// Those out already have their turns before those that are not, and of either the one
    /// that began to weigh first, and the rest round and round.
    #[test]
    fn those_out_have_their_turns_first() {
        let rooms = EarRooms {
            seats: 1,
            beacons: 1,
            units: 6,
            of_a_unit: 1,
            of_a_group: 1,
            of_a_seat: 1,
            voices_of_a_unit: 1,
            voices_of_a_group: 1,
            voices_of_a_seat: 1,
            fired_memory: 1,
        };
        let mut tables = EarTables::new(rooms);
        let begun = Weighing {
            left: patch(&[3]),
            ..Weighing::NONE
        };
        let waits = |weighing| Search {
            waiting: true,
            weighing,
            ..Search::NONE
        };
        // Rows 0, 1 and 3 are out to nothing, 2, 4 and 5 to a noise.
        for (row, weighing) in [
            (0, Weighing::NONE),
            (1, begun),
            (2, Weighing::NONE),
            (3, Weighing::NONE),
            (4, begun),
            (5, Weighing::NONE),
        ] {
            tables.set_search(row, &waits(weighing));
        }
        for row in [2, 4, 5] {
            tables.set_claim(row, Some(7));
        }
        let mut turns = Vec::new();
        while let Some(row) = tables.take_turn(0, |_| true) {
            tables.set_search(row, &Search::NONE);
            turns.push(row);
        }
        assert_eq!(turns, [4, 2, 5, 1, 3, 0]);
    }

    /// One that is out and asks again and again takes no turn of those that are not: they
    /// have theirs round and round between.
    #[test]
    fn one_out_that_asks_often_keeps_nobody_from_its_round() {
        let rooms = EarRooms {
            seats: 1,
            beacons: 1,
            units: 6,
            of_a_unit: 1,
            of_a_group: 1,
            of_a_seat: 1,
            voices_of_a_unit: 1,
            voices_of_a_group: 1,
            voices_of_a_seat: 1,
            fired_memory: 1,
        };
        let mut tables = EarTables::new(rooms);
        let waits = |waiting| Search {
            waiting,
            ..Search::NONE
        };
        for row in 0..6 {
            tables.set_search(row, &waits(true));
        }
        tables.set_claim(2, Some(7));
        let mut turns = Vec::new();
        for turn in 0..24 {
            tables.set_search(2, &waits(turn % 2 == 0));
            turns.extend(tables.take_turn(0, |_| true));
        }
        let (out, others): (Vec<usize>, Vec<usize>) = turns.iter().partition(|row| **row == 2);
        assert_eq!(out.len(), 12);
        assert_eq!(others, [0, 1, 3, 4, 5, 0, 1, 3, 4, 5, 0, 1]);
    }

    /// Crossing, the better strength, the ends and the telling: none cares which
    /// hearing came first.
    #[test]
    fn merging_is_the_same_in_every_order() {
        let rows = [
            (patch(&[0, 1, 2]), patch(&[1]), Strength::Faint, 10, 30, 31),
            (patch(&[0, 2, 9]), patch(&[2]), Strength::Plain, 12, 40, 44),
            (patch(&[0, 1, 2, 9]), patch(&[9]), Strength::Clear, 8, 9, 50),
        ]
        .map(|(patch, looked, strength, first, last, told)| Heard {
            patch,
            strength,
            first,
            last,
            told,
            looked,
            ..heard(4, 0)
        });
        let [a, b, c] = rows;
        let whole = a.merged(b).merged(c);
        for (one, two, three) in [(a, c, b), (b, a, c), (b, c, a), (c, a, b), (c, b, a)] {
            assert_eq!(one.merged(two).merged(three), whole);
            assert_eq!(one.merged(two.merged(three)), whole);
        }
        assert_eq!(whole.patch, patch(&[0, 2]));
        assert_eq!(whole.looked, patch(&[2]), "of the squares left");
        assert_eq!(whole.unlooked(), patch(&[0]));
        assert_eq!((whole.first, whole.last, whole.told), (8, 40, 31));
        assert_eq!(whole.merged(whole), whole);
    }

    /// In a full block the row last heard longest ago makes way, whatever order they
    /// came in, and a row that would be the lowest is the one not kept.
    #[test]
    fn what_makes_way_is_the_oldest_and_is_counted() {
        let rows = [(5, 50), (1, 10), (4, 40), (2, 20), (3, 30)].map(|(n, t)| heard(n, t));
        for turn in 0..rows.len() {
            let mut blocks = HeardBlocks::default();
            blocks.reserve(2, (3, 3));
            blocks.reset(1, 7);
            let mut dropped = 0;
            for row in rows.iter().cycle().skip(turn).take(rows.len()) {
                dropped += u32::from(blocks.write(1, *row, |_| 0));
            }
            let kept: Vec<u32> = blocks.rows_for(1, 7).iter().map(|row| row.noise).collect();
            assert_eq!(kept, [3, 4, 5], "from {turn}");
            assert_eq!(dropped, 2);
            assert!(blocks.rows(0).is_empty() && blocks.rows_for(1, 8).is_empty());
        }
    }

    /// A row said to stay does, and the oldest of the rest makes way for a fresher one.
    #[test]
    fn a_row_that_stays_makes_the_next_oldest_make_way() {
        let mut blocks = HeardBlocks::default();
        blocks.reserve(1, (3, 3));
        blocks.reset(0, 7);
        for (noise, last) in [(1, 10), (2, 20), (3, 30), (4, 40)] {
            blocks.write(0, heard(noise, last), |row| u8::from(row.noise == 1));
        }
        let kept: Vec<u32> = blocks.rows_for(0, 7).iter().map(|row| row.noise).collect();
        assert_eq!(kept, [1, 3, 4]);
    }

    #[test]
    fn a_square_keeps_its_number_until_it_is_silent_or_old() {
        let mut board = NoiseBoard::default();
        board.reserve();
        let ends = (200, 1_200);
        let number = |board: &NoiseBoard, raw: u8| {
            let square = Square::from_raw(raw);
            let held = board.rows().iter().find(|noise| noise.square == square);
            held.map(|noise| noise.number)
        };
        // Numbered by the squares' order, not by who fired first.
        assert_eq!(board.mark(patch(&[9, 3]), 0, ends), Ok(()));
        assert_eq!((number(&board, 3), number(&board, 9)), (Some(0), Some(1)));
        for tick in (100..1_200).step_by(100) {
            assert_eq!(board.mark(patch(&[3]), tick, ends), Ok(()));
        }
        assert_eq!((number(&board, 3), number(&board, 9)), (Some(0), None));
        assert_eq!(board.mark(patch(&[3]), 1_200, ends), Ok(()));
        assert_eq!(number(&board, 3), Some(2), "a minute old");
        assert_eq!(board.mark(patch(&[3]), 1_400, ends), Ok(()));
        assert_eq!(number(&board, 3), Some(3), "ten seconds silent");
        board.next = u32::MAX;
        assert_eq!(board.mark(patch(&[4]), 1_401, ends), Err(NoisesSpent));
    }

    #[test]
    fn a_holders_own_fire_accounts_for_a_round_and_no_more() {
        let mut blocks = FiredBlocks::default();
        blocks.reserve(1, 4_810);
        blocks.reset(0, 0);
        blocks.mark(0, Square::FIRST, 100);
        let own = blocks.of(0, 0);
        for (first, ours) in [(90, true), (109, true), (110, false)] {
            assert_eq!(
                own.accounts_for(&heard(1, first)),
                ours,
                "first heard at {first}"
            );
        }
        assert!(blocks.of(0, 1).is_empty(), "kept for another");
        blocks.mark(0, Square::FIRST, 60);
        assert_eq!(
            blocks.when(0, Square::FIRST).map(|when| when.last),
            Some(100)
        );
        blocks.forget_before(101);
        assert!(blocks.of(0, 0).is_empty());
    }

    /// Fire since does not account for what was heard before it, and fire on and off
    /// accounts for each time it was heard, whichever order it was told in.
    #[test]
    fn a_holders_own_fire_is_told_from_an_earlier_strangers() {
        for ticks in [[1_000, 2_000, 4_000], [4_000, 1_000, 2_000]] {
            let mut blocks = FiredBlocks::default();
            blocks.reserve(2, 4_810);
            blocks.reset(0, 0);
            blocks.reset(1, 0);
            for tick in ticks {
                blocks.mark(1, Square::FIRST, tick);
                blocks.take_in(0, &blocks.of(1, 0));
                blocks.reset(1, 0);
            }
            let own = blocks.of(0, 0);
            for (at, ours) in [
                (500, false),
                (1_000, true),
                (1_500, false),
                (2_005, true),
                (3_000, false),
                (4_009, true),
                (4_010, false),
            ] {
                assert_eq!(own.accounts_for(&heard(1, at)), ours, "heard at {at}");
                // A voice from the same square is no gun's.
                let voice = Heard {
                    made_by: SoundKind::Scout,
                    ..heard(1, at)
                };
                assert!(!own.accounts_for(&voice), "said at {at}");
            }
        }
    }

    /// A square refused again goes to the end, and is counted among the last once.
    #[test]
    fn what_was_refused_is_kept_longest_ago_first() {
        let square = Square::from_raw;
        let these = |squares: &[u8]| {
            let squares = squares.iter().map(|raw| Patch::only(square(*raw)));
            squares.fold(Patch::EMPTY, Patch::joined)
        };
        let mut refused = Refusals::NONE;
        for raw in [5, 3, 9] {
            refused.refuse(square(raw));
        }
        assert_eq!(refused.listed(), [5, 3, 9]);
        assert_eq!(
            (refused.now(), refused.since()),
            (these(&[3, 5, 9]), these(&[3, 5, 9]))
        );
        refused.grow_old();
        assert_eq!(
            (refused.now(), refused.all()),
            (Patch::EMPTY, these(&[3, 5, 9]))
        );
        assert_eq!(refused.oldest(these(&[3, 9])), Some(square(3)));
        refused.begin_anew();
        for _ in 0..2 {
            refused.refuse(square(5));
            assert_eq!(refused.listed(), [3, 9, 5]);
            assert_eq!((refused.now(), refused.since()), (these(&[5]), these(&[5])));
        }
        refused.refuse(square(9));
        assert_eq!(
            (refused.now(), refused.all()),
            (these(&[5, 9]), these(&[3, 5, 9]))
        );
        assert_eq!(refused.oldest(these(&[3, 5, 9])), Some(square(3)));
        // Every square there is, and round again.
        for _ in 0..2 {
            for one in Square::all() {
                refused.refuse(one);
            }
            assert_eq!(refused.listed().len(), SQUARES);
            assert_eq!(refused.now().count(), 256);
        }
        assert_eq!(refused.oldest(refused.all()), Some(Square::FIRST));
        let again = Refusals::read(refused.listed(), 256, 256);
        assert_eq!(again, Some(refused));
    }
}
