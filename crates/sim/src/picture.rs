// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pictures a seat's knowledge is split into away from its core (M7's
//! `sense1b`; `docs/design/sensing.md`, section 3).
//!
//! A seat's picture, the one its player is shown, is the
//! [`crate::tables::SightingTable`], held by the group of Stakes that speaks
//! for the seat. Everything else a seat's machines know lives here, in
//! [`Blocks`]: one block a holder, each of a fixed room, so a write inside a
//! tick moves at most one block's rows and never grows a column.
//!
//! - **A group's picture** (section 3.1): the Stakes of one seat joined by
//!   whole cable that do not speak for the seat, named by the Stake among them
//!   placed first. Its block is that Stake's beacon row.
//! - **A unit's list** (section 3.2): what a unit away from its seat's Stakes
//!   has seen and not yet told. Its block is the unit's row.
//!
//! Each block is kept for one holder, by its id ([`Blocks::key`]): a unit's
//! id, or the naming Stake's beacon id. A row reused by another unit or
//! Stake starts empty ([`Blocks::reset`]), so a list never outlives its
//! holder: a unit that falls before it reports reports nothing (ruled,
//! section 3.2).
//!
//! Every block keeps, beside its looks, the contacts it has **struck off**
//! (section 3.3, "Seen gone"), and the tick up to which its looks are answered:
//! for a Stake or a building, the tick a machine saw its place empty; for a unit,
//! which may since have been seen elsewhere, the look of that place
//! ([`Look::disproved`]). A look taken at or before that tick does not bring the
//! contact back, so a report that arrives late never undoes a newer word.
//!
//! # A look's word
//!
//! A look taken by a sensor of a Stake below Vouched, or of one in doubt, or read in a
//! report by radio, is **unconfirmed** wherever it is told ([`Word`]; section 3.3, "Unconfirmed").
//! A doubtful word never takes away a trusted one: the last trusted look of the
//! contact is kept in the same row beside a newer unconfirmed one, each by the
//! fresher look, so no room changes and the order looks arrive in changes
//! nothing ([`Look::merged`]). Only a machine's own eyes strike a contact off,
//! which is a trusted word too: an unconfirmed look taken after the strike is
//! kept, and the strike stands beside it until a trusted look ends it.
//!
//! The two looks a row keeps may be of two places, so each is struck by its
//! own ([`Look::disproved`]): a machine that sees the unconfirmed look's place
//! empty strikes that look alone, and the trusted one is the row again; one
//! that sees the trusted look's place empty strikes that one, and the
//! unconfirmed look stands. A [`Strike`] says which it answers wherever it is
//! told.

use crate::encoding::Enc;
use crate::math::fixed::Fx;
use crate::reserved::Reserved;

/// Where a contact stood in one look at it, and that look's two ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Glimpse {
    /// Where the contact stood when it was seen.
    pub at: [Fx; 3],
    /// The tick it was seen on.
    pub seen: u32,
    /// The tick the holder was told it.
    pub told: u32,
}

/// How a holder came by what it knows (M8's `voice2a`). Closed: M9 adds the link.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub enum Medium {
    /// By its own machines, or by one that came to it.
    #[default]
    Told,
    /// By a voice on the air, which anybody may have made.
    Radio,
}

impl Medium {
    /// What the word adds to the byte a row of the hash and the snapshot begins with:
    /// nothing, or `radio`. So no row that came by no radio hashes otherwise than before
    /// there was one.
    pub(crate) const fn bit(self, radio: u8) -> u8 {
        match self {
            Medium::Told => 0,
            Medium::Radio => radio,
        }
    }
}

/// Whether a look is trusted (`docs/design/sensing.md`, section 3.3,
/// "Unconfirmed"), and, where it is not, the last trusted look of the same
/// contact, older than it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Word {
    /// A sensor of a Stake at Vouched or above and not in doubt took it, or a
    /// unit did.
    #[default]
    Confirmed,
    /// A sensor of a Stake below Vouched, or of one in doubt, took it, or it came by
    /// radio, whoever said it.
    Unconfirmed {
        /// The last trusted look of the contact, seen before this one;
        /// `None` when the holder knows of none.
        trusted: Option<Glimpse>,
        /// How this one came.
        medium: Medium,
    },
}

/// Which looks of a contact a strike answers, each up to a tick: the one a
/// machine saw their place empty on, or, for a contact that moves, that of the
/// look it disproved (`docs/design/sensing.md`, section 3.3, "Seen gone").
///
/// A trusted look and an unconfirmed one may be of two places, so a strike
/// says which it is about ([`Look::disproved`]). Two strikes of one contact
/// are one ([`Strike::and`]), whatever order they come in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Strike {
    /// Its trusted looks alone.
    Trusted(u32),
    /// Its unconfirmed looks alone.
    Doubtful(u32),
    /// Both, each up to its own tick.
    Both {
        /// The tick the trusted looks are answered up to.
        trusted: u32,
        /// The tick the unconfirmed looks are answered up to.
        doubtful: u32,
    },
}

impl Strike {
    /// The whole contact, as of `tick`: every look of it up to then.
    #[must_use]
    pub const fn whole(tick: u32) -> Strike {
        Strike::Both {
            trusted: tick,
            doubtful: tick,
        }
    }

    /// The strike that answers the trusted looks up to `trusted` and the
    /// unconfirmed ones up to `doubtful`; `None` for neither.
    #[must_use]
    pub const fn of(trusted: Option<u32>, doubtful: Option<u32>) -> Option<Strike> {
        Some(match (trusted, doubtful) {
            (Some(trusted), Some(doubtful)) => Strike::Both { trusted, doubtful },
            (Some(trusted), None) => Strike::Trusted(trusted),
            (None, Some(doubtful)) => Strike::Doubtful(doubtful),
            (None, None) => return None,
        })
    }

    /// The tick the trusted looks are answered up to, if they are.
    #[must_use]
    pub const fn trusted(self) -> Option<u32> {
        match self {
            Strike::Trusted(tick) | Strike::Both { trusted: tick, .. } => Some(tick),
            Strike::Doubtful(_) => None,
        }
    }

    /// The tick the unconfirmed looks are answered up to, if they are.
    #[must_use]
    pub const fn doubtful(self) -> Option<u32> {
        match self {
            Strike::Doubtful(tick) | Strike::Both { doubtful: tick, .. } => Some(tick),
            Strike::Trusted(_) => None,
        }
    }

    /// The last tick up to which any look of the contact is answered.
    #[must_use]
    pub fn latest(self) -> u32 {
        match self {
            Strike::Trusted(tick) | Strike::Doubtful(tick) => tick,
            Strike::Both { trusted, doubtful } => trusted.max(doubtful),
        }
    }

    /// This strike and `other`, of one contact, as one.
    #[must_use]
    pub fn and(self, other: Strike) -> Strike {
        // `None` is below every tick.
        Strike::of(
            self.trusted().max(other.trusted()),
            self.doubtful().max(other.doubtful()),
        )
        // E7: cannot miss: each of the two answers something, so the two do
        .unwrap_or(self)
    }

    /// What of this strike still stands beside `held`, the look its holder
    /// keeps of the contact: a trusted look ends the strike of the trusted
    /// ones, and answers by itself every unconfirmed look no newer than it.
    #[must_use]
    pub(crate) fn beside(self, held: Option<&Look>) -> Option<Strike> {
        let Some(sure) = held.and_then(Look::trusted) else {
            return Some(self);
        };
        Strike::of(None, self.doubtful().filter(|tick| *tick > sure.seen))
    }
}

/// One look a holder keeps: what was seen, whose, where, the two ticks
/// (section 7: when it was seen, and when this holder was told), and whether
/// it is confirmed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    /// The asset seen, as [`crate::knowledge::AssetId::raw`].
    pub asset: u32,
    /// The seat that owns it.
    pub owner: u8,
    /// Its [`crate::knowledge::AssetKind::id`].
    pub kind: u8,
    /// What a structure or a unit was seen as, its own kind's id, or
    /// [`crate::tables::NO_BLUEPRINT`]
    /// ([`crate::tables::SightingTable::blueprints`]).
    pub blueprint: u8,
    /// Where it stood when it was seen.
    pub at: [Fx; 3],
    /// The tick it was seen on.
    pub seen: u32,
    /// The tick this holder was told it: the tick it was seen, for a holder
    /// that saw it itself.
    pub told: u32,
    /// Whether it is confirmed, and the last trusted look where it is not.
    pub word: Word,
}

impl Look {
    /// Whether the look is unconfirmed ([`Word::Unconfirmed`]).
    #[must_use]
    pub const fn is_unconfirmed(&self) -> bool {
        matches!(self.word, Word::Unconfirmed { .. })
    }

    /// Whether the contact stands still: a Stake or a building, whose one
    /// place is every look's.
    #[must_use]
    pub(crate) const fn is_of_what_stands(&self) -> bool {
        self.kind == crate::knowledge::AssetKind::Beacon.id()
            || self.kind == crate::knowledge::AssetKind::Structure.id()
    }

    /// This look's own place and ticks, whatever its word.
    #[must_use]
    pub const fn glimpse(&self) -> Glimpse {
        Glimpse {
            at: self.at,
            seen: self.seen,
            told: self.told,
        }
    }

    /// The last trusted look of the contact: this look itself when it is
    /// confirmed, and what it keeps beside it when it is not.
    #[must_use]
    pub const fn trusted(&self) -> Option<Glimpse> {
        match self.word {
            Word::Confirmed => Some(self.glimpse()),
            Word::Unconfirmed { trusted, .. } => trusted,
        }
    }

    /// This look's own place and ticks, and how it came, when it is unconfirmed.
    const fn doubtful(&self) -> Option<(Glimpse, Medium)> {
        match self.word {
            Word::Confirmed => None,
            Word::Unconfirmed { medium, .. } => Some((self.glimpse(), medium)),
        }
    }

    /// Whether it came by radio.
    #[must_use]
    pub const fn is_by_radio(&self) -> bool {
        matches!(
            self.word,
            Word::Unconfirmed {
                medium: Medium::Radio,
                ..
            }
        )
    }

    /// This look, told to another holder on `now`: both what it says and the
    /// trusted look beside it.
    #[must_use]
    pub const fn told_at(self, now: u32) -> Look {
        let word = match self.word {
            Word::Unconfirmed {
                trusted: Some(Glimpse { at, seen, told: _ }),
                medium,
            } => Word::Unconfirmed {
                medium,
                trusted: Some(Glimpse {
                    at,
                    seen,
                    told: now,
                }),
            },
            word => word,
        };
        Look {
            told: now,
            word,
            ..self
        }
    }

    /// `base` with these two looks of its contact: the unconfirmed one kept
    /// only where it is the newer, and the trusted one beside it. `None` for
    /// neither.
    fn of_glimpses(
        base: Look,
        trusted: Option<Glimpse>,
        doubtful: Option<(Glimpse, Medium)>,
    ) -> Option<Look> {
        let (shown, word) = match (trusted, doubtful) {
            (None, None) => return None,
            (Some(sure), None) => (sure, Word::Confirmed),
            (Some(sure), Some((raw, _))) if raw.seen <= sure.seen => (sure, Word::Confirmed),
            (trusted, Some((raw, medium))) => (raw, Word::Unconfirmed { trusted, medium }),
        };
        Some(Look {
            at: shown.at,
            seen: shown.seen,
            told: shown.told,
            word,
            ..base
        })
    }

    /// This look and `other`, two looks of one contact, as one row: of the
    /// trusted looks the fresher, of the unconfirmed ones the fresher, by the
    /// tick each was seen, of two of one tick the sooner told, and of two told at
    /// once the one that came by no radio; and an unconfirmed look no newer than the trusted one not at all. The order
    /// looks are merged in changes nothing.
    #[must_use]
    pub(crate) fn merged(self, other: Look) -> Look {
        let trusted = fresher(self.trusted(), other.trusted());
        let doubtful = fresher_doubt(self.doubtful(), other.doubtful());
        // Whose look is shown says whose the contact is and what it was seen
        // as.
        let shown_by = |look: Look| {
            Look::of_glimpses(look, trusted, doubtful).filter(|row| row.glimpse() == look.glimpse())
        };
        shown_by(self)
            .or_else(|| shown_by(other))
            // E7: cannot miss: the look shown is one of the two rows' own, since a trusted look kept beside an unconfirmed one is older than it
            .unwrap_or(self)
    }

    /// This look less what `strike`, which its holder keeps, already answers:
    /// each of its looks taken on the tick of a strike of its kind or before.
    /// `None` when nothing is left.
    #[must_use]
    pub(crate) fn since_strike(self, strike: Strike) -> Option<Look> {
        let after = |glimpse: &Glimpse, tick: Option<u32>| tick.is_none_or(|t| glimpse.seen > t);
        Look::of_glimpses(
            self,
            self.trusted().filter(|g| after(g, strike.trusted())),
            self.doubtful().filter(|(g, _)| after(g, strike.doubtful())),
        )
    }

    /// What is left of this look when `strike` reaches its holder, or `None`
    /// for nothing: a trusted look taken on the strike's own tick outlives it,
    /// and an unconfirmed one does not, since the strike is the trusted word
    /// of the two. So whether an unconfirmed look or a strike of its tick
    /// comes first changes nothing ([`Look::since_strike`]).
    #[must_use]
    pub(crate) fn struck(self, strike: Strike) -> Option<Look> {
        Look::of_glimpses(
            self,
            self.trusted()
                .filter(|g| strike.trusted().is_none_or(|t| g.seen >= t)),
            self.doubtful()
                .filter(|(g, _)| strike.doubtful().is_none_or(|t| g.seen > t)),
        )
    }

    /// The strike a machine makes on `tick` that saw empty the places `empty`
    /// answers `true` for, each look this row keeps judged by its own place;
    /// `None` when it disproved neither.
    ///
    /// A Stake or a building stands in one place, which is every look's: its
    /// strike answers every look up to `tick`, and the contact whole unless one
    /// of the two looks this row keeps stands.
    ///
    /// Any other contact moves, and a place seen empty says nothing of where
    /// else it was seen since: its strike answers the looks up to the one it
    /// disproves and no later one, so another holder's newer look, of another
    /// place, stands. An unconfirmed look alone is struck alone, since another
    /// holder may keep a trusted one; a trusted look alone takes with it the
    /// unconfirmed ones no newer, which it answered itself.
    #[must_use]
    pub(crate) fn disproved(&self, tick: u32, empty: impl Fn(&Glimpse) -> bool) -> Option<Strike> {
        let still = self.is_of_what_stands();
        let up_to = |glimpse: Glimpse| {
            if still {
                tick
            } else {
                // The tick after the look's own, since a trusted look of a
                // strike's own tick outlives it ([`Look::struck`]).
                // E7: cannot miss: a look is judged on a later tick than its own, so this is at most `tick`
                glimpse.seen.saturating_add(1)
            }
        };
        let gone = |glimpse: Option<Glimpse>| glimpse.filter(&empty).map(up_to);
        let doubtful = self.doubtful().map(|(glimpse, _)| glimpse);
        let (sure, raw) = (gone(self.trusted()), gone(doubtful));
        match (sure, raw) {
            (Some(sure), None) if self.doubtful().is_none() => Some(Strike::whole(sure)),
            (None, Some(raw)) if still && self.trusted().is_none() => Some(Strike::whole(raw)),
            (sure, raw) => Strike::of(sure, raw),
        }
    }

    /// Whether this look holds a trusted look of its contact fresher than any
    /// `held` keeps: what a doubtful word held there does not answer.
    #[must_use]
    pub(crate) fn trusted_over(&self, held: &Look) -> bool {
        self.trusted()
            .is_some_and(|sure| held.trusted().is_none_or(|kept| kept.seen < sure.seen))
    }
}

/// The fresher of two looks of one contact, by the tick each was seen; of two
/// of one tick, the sooner told; `a` where they tie.
fn fresher(a: Option<Glimpse>, b: Option<Glimpse>) -> Option<Glimpse> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let newer = b.seen > a.seen || (b.seen == a.seen && b.told < a.told);
            Some(if newer { b } else { a })
        }
        (a, b) => a.or(b),
    }
}

/// [`fresher`] of two unconfirmed looks; where they tie, one that came by no radio.
fn fresher_doubt(
    a: Option<(Glimpse, Medium)>,
    b: Option<(Glimpse, Medium)>,
) -> Option<(Glimpse, Medium)> {
    let (Some((one, by)), Some((other, or_by))) = (a, b) else {
        return a.or(b);
    };
    let medium = if (one.seen, one.told) == (other.seen, other.told) {
        by.min(or_by)
    } else if fresher(Some(one), Some(other)) == Some(one) {
        by
    } else {
        or_by
    };
    Some((fresher(Some(one), Some(other))?, medium))
}

/// A contact a holder has struck off, or one look of it: its place was seen
/// empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Struck {
    /// The asset, as [`crate::knowledge::AssetId::raw`].
    pub asset: u32,
    /// Which looks of it are answered, and up to when.
    pub strike: Strike,
    /// The look the holder was last told of the contact by, kept past the
    /// strike for an enemy unit in a group's or a seat's picture, whose word may
    /// still be a warning ([`crate::warning`]; M7's `sense1d-pulse`). `None` for
    /// any other row.
    pub told: Option<Notice>,
}

/// When a holder was told of a contact, and when the look it was told by was
/// taken. The later told is the greater.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Notice {
    /// The tick the holder was told.
    pub told: u32,
    /// The tick the contact was seen on, at most `told`.
    pub seen: u32,
}

/// What [`Blocks::write`] did with a look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrote {
    /// The holder knew the contact, and its row changed: the fresher look is
    /// kept, or a fresher trusted look beside a newer unconfirmed one.
    Again,
    /// A new look, in room the holder had.
    New,
    /// A new look, after the holder's own oldest made way for it.
    NewOverOldest,
    /// The holder holds a look at least as fresh, and kept it.
    Older,
    /// The holder struck the contact off at or after the tick it was seen.
    Struck,
    /// Nothing was written: the holder's room is nothing, or the block is
    /// past the table.
    Refused,
}

/// What [`Blocks::restore`] refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlocksRefused {
    /// A block's looks or struck rows are not strictly ascending by asset,
    /// or a column is not the length its counts give.
    Ragged,
    /// More blocks than the table holds.
    TooMany {
        /// How many the columns give.
        blocks: u32,
        /// How many the table holds.
        room: u32,
    },
    /// A block holds more than its room.
    OverRoom {
        /// The block.
        block: u32,
        /// How many rows the columns give it.
        rows: u32,
        /// Its room.
        room: u32,
    },
}

/// One holder's block as the snapshot carries it: its key, its looks and its
/// struck rows, each ascending by asset.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BlockColumns {
    /// Each block's key, or [`NO_KEY`].
    pub key: Vec<u32>,
    /// How many looks each block holds.
    pub looks: Vec<u32>,
    /// How many struck rows each block holds.
    pub struck: Vec<u32>,
    /// Every look, block by block.
    pub look_rows: Vec<Look>,
    /// Every struck row, block by block.
    pub struck_rows: Vec<Struck>,
}

/// A block kept for nobody.
pub const NO_KEY: u32 = u32::MAX;

/// Fixed blocks of looks (see the module docs): block `b` holds up to
/// [`Blocks::room`] looks and as many struck rows, each sorted by asset.
///
/// Hashed and saved whole. Its room is set at construction and at every
/// restore (`World::reserve_table_rooms`), and nothing grows inside a tick:
/// every column is the blocks times the room long from the start.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Blocks {
    /// Rows a block holds at most.
    room: u32,
    /// Each block's key: the id of the holder it is kept for.
    key: Reserved<u32>,
    /// How many looks each block holds.
    len: Reserved<u32>,
    /// How many struck rows each block holds.
    struck_len: Reserved<u32>,
    /// `room` looks a block, the first `len` of each in use.
    looks: Reserved<Look>,
    /// `room` struck rows a block, the first `struck_len` in use.
    struck: Reserved<Struck>,
}

/// An unused look, filling a block's room past its length. Never read: every
/// reader takes a block's first `len`.
const BLANK: Look = Look {
    asset: 0,
    owner: 0,
    kind: 0,
    blueprint: 0,
    at: [Fx::ZERO; 3],
    seen: 0,
    told: 0,
    word: Word::Confirmed,
};

/// An unused struck row, as [`BLANK`].
const BLANK_STRUCK: Struck = Struck {
    asset: 0,
    strike: Strike::whole(0),
    told: None,
};

impl Blocks {
    /// The hash tags of the two kinds of block, after the tags the world's
    /// other blocks hold.
    pub const GROUP_HASH_TAG: u8 = 21;
    /// See [`Blocks::GROUP_HASH_TAG`].
    pub const UNIT_HASH_TAG: u8 = 22;
    /// The hash tags of the two kinds of block's unconfirmed looks, after the
    /// seats' own ([`crate::tables::SightingTable::WORD_HASH_TAG`]).
    pub const GROUP_WORD_HASH_TAG: u8 = 26;
    /// See [`Blocks::GROUP_WORD_HASH_TAG`].
    pub const UNIT_WORD_HASH_TAG: u8 = 27;
    /// The hash tags of the two kinds of block's strikes that answer one kind
    /// of look otherwise than the other, after the Stakes' last reports' 29
    /// ([`Blocks::encode_strikes`]).
    pub const GROUP_STRIKE_HASH_TAG: u8 = 30;
    /// See [`Blocks::GROUP_STRIKE_HASH_TAG`].
    pub const UNIT_STRIKE_HASH_TAG: u8 = 31;
    /// The hash tag of the looks the groups were last told by of what they struck
    /// off, after the warnings' 51 and 52 ([`crate::warning::WarningTable`]).
    pub const GROUP_STRUCK_TOLD_HASH_TAG: u8 = 53;

    /// `blocks` blocks of `room` rows each, every one kept for nobody.
    #[must_use]
    pub fn new(blocks: u32, room: u32) -> Blocks {
        let mut table = Blocks {
            room,
            key: Reserved::default(),
            len: Reserved::default(),
            struck_len: Reserved::default(),
            looks: Reserved::default(),
            struck: Reserved::default(),
        };
        table.reserve(blocks, room);
        table
    }

    /// Room for `blocks` blocks of `room` rows, keeping what the blocks that
    /// stay hold. What the world's one statement of its tables' rooms calls
    /// at construction and at a restore.
    pub fn reserve(&mut self, blocks: u32, room: u32) {
        let n = crate::math::index::row(blocks);
        let rows = crate::math::index::row(blocks.saturating_mul(room));
        if room != self.room {
            // A new room re-lays every block: none is kept.
            self.key.clear();
            self.len.clear();
            self.struck_len.clear();
            self.looks.clear();
            self.struck.clear();
            self.room = room;
        }
        self.key.reserve_total(n);
        self.len.reserve_total(n);
        self.struck_len.reserve_total(n);
        self.looks.reserve_total(rows);
        self.struck.reserve_total(rows);
        self.key.resize(n, NO_KEY);
        self.len.resize(n, 0);
        self.struck_len.resize(n, 0);
        self.looks.resize(rows, BLANK);
        self.struck.resize(rows, BLANK_STRUCK);
    }

    /// Rows a block holds at most.
    #[must_use]
    pub const fn room(&self) -> u32 {
        self.room
    }

    /// How many blocks the table holds.
    #[must_use]
    pub fn blocks(&self) -> usize {
        self.key.len()
    }

    /// The id block `b` is kept for, or `None` for a block past the table.
    #[must_use]
    pub fn key(&self, b: usize) -> Option<u32> {
        self.key.get(b).copied()
    }

    /// Whether block `b` is kept for the holder of id `key`.
    #[must_use]
    pub fn is_for(&self, b: usize, key: u32) -> bool {
        self.key(b) == Some(key)
    }

    /// Empty block `b` and keep it for `key`.
    pub fn reset(&mut self, b: usize, key: u32) {
        if let (Some(k), Some(n), Some(s)) = (
            self.key.get_mut(b),
            self.len.get_mut(b),
            self.struck_len.get_mut(b),
        ) {
            *k = key;
            *n = 0;
            *s = 0;
        }
    }

    /// Keep block `b` for `key`, emptying it first if it was kept for anyone
    /// else.
    pub fn claim(&mut self, b: usize, key: u32) {
        if !self.is_for(b, key) {
            self.reset(b, key);
        }
    }

    /// The span of block `b`'s rows in the row columns.
    fn span(&self, b: usize) -> Option<core::ops::Range<usize>> {
        let room = crate::math::index::row(self.room);
        let start = b.checked_mul(room)?;
        let end = start.checked_add(room)?;
        (end <= self.looks.len()).then_some(start..end)
    }

    /// Block `b`'s looks, ascending by asset: empty for a block past the
    /// table.
    #[must_use]
    pub fn looks(&self, b: usize) -> &[Look] {
        let (Some(span), Some(len)) = (self.span(b), self.len.get(b)) else {
            return &[];
        };
        let len = crate::math::index::row(*len);
        self.looks
            .get(span.start..span.start.saturating_add(len))
            // E7: cannot miss: every block's span lies inside its columns, laid whole at `reserve`; a block past the table holds nothing
            .unwrap_or(&[])
    }

    /// Block `b`'s struck rows, ascending by asset.
    #[must_use]
    pub fn struck(&self, b: usize) -> &[Struck] {
        let (Some(span), Some(len)) = (self.span(b), self.struck_len.get(b)) else {
            return &[];
        };
        let len = crate::math::index::row(*len);
        self.struck
            .get(span.start..span.start.saturating_add(len))
            // E7: cannot miss: every block's span lies inside its columns, laid whole at `reserve`; a block past the table holds nothing
            .unwrap_or(&[])
    }

    /// Whether block `b` holds nothing: no look and no struck row.
    #[must_use]
    pub fn is_empty_block(&self, b: usize) -> bool {
        self.looks(b).is_empty() && self.struck(b).is_empty()
    }

    /// The look block `b` holds of `asset`.
    #[must_use]
    pub fn look_of(&self, b: usize, asset: u32) -> Option<Look> {
        let looks = self.looks(b);
        looks
            .binary_search_by_key(&asset, |look| look.asset)
            .ok()
            .and_then(|at| looks.get(at).copied())
    }

    /// What block `b` struck `asset` off by.
    #[must_use]
    pub fn struck_at(&self, b: usize, asset: u32) -> Option<Strike> {
        self.struck_row(b, asset).map(|row| row.strike)
    }

    /// Block `b`'s struck row of `asset`.
    #[must_use]
    pub fn struck_row(&self, b: usize, asset: u32) -> Option<Struck> {
        let struck = self.struck(b);
        struck
            .binary_search_by_key(&asset, |row| row.asset)
            .ok()
            .and_then(|at| struck.get(at).copied())
    }

    /// Write `look` into block `b`, holding it to at most `cap` looks (its
    /// room or less: a group's room grows with its Stakes, section 3.3).
    ///
    /// The fresher look wins, by the tick it was seen, a trusted look and an
    /// unconfirmed one each among its own ([`Look::merged`]): a look no
    /// fresher than the one held is not written ([`Wrote::Older`]), and
    /// neither is one taken at or before the tick the block struck its contact
    /// off ([`Wrote::Struck`]). A fresher trusted look takes the contact off
    /// the struck rows ([`Strike::beside`]); an unconfirmed one is kept beside
    /// the strike. A new look in a full block takes the place of the block's
    /// own oldest, by the tick it was seen, ties to the lowest asset.
    pub fn write(&mut self, b: usize, look: Look, cap: u32) -> Wrote {
        self.write_sparing(b, look, cap, |_| false)
    }

    /// [`Blocks::write`], a look of a contact `spared` answers `true` for
    /// making way only once every look the block holds is one.
    pub(crate) fn write_sparing(
        &mut self,
        b: usize,
        look: Look,
        cap: u32,
        spared: impl Fn(u32) -> bool,
    ) -> Wrote {
        let cap = cap.min(self.room);
        let Some(span) = self.span(b) else {
            return Wrote::Refused;
        };
        if cap == 0 {
            return Wrote::Refused;
        }
        let since = match self.struck_at(b, look.asset) {
            Some(strike) => look.since_strike(strike),
            None => Some(look),
        };
        let Some(look) = since else {
            return Wrote::Struck;
        };
        self.settle_strike(b, &look);
        // E7: cannot miss: a block past the table holds nothing
        let len = self.len.get(b).copied().unwrap_or(0);
        let rows = crate::math::index::row(len);
        let Some(block) = self
            .looks
            .get_mut(span.start..span.start.saturating_add(rows))
        else {
            return Wrote::Refused;
        };
        match block.binary_search_by_key(&look.asset, |held| held.asset) {
            Ok(at) => match block.get_mut(at) {
                Some(held) => {
                    let merged = held.merged(look);
                    if merged == *held {
                        Wrote::Older
                    } else {
                        *held = merged;
                        Wrote::Again
                    }
                }
                None => Wrote::Older,
            },
            Err(at) => {
                let outcome = if len >= cap {
                    let Some(oldest) = oldest_of(block, spared) else {
                        return Wrote::Refused;
                    };
                    self.remove_look(b, oldest);
                    Wrote::NewOverOldest
                } else {
                    Wrote::New
                };
                // A row taken out moves the place this one goes, so it is
                // found again.
                let at = match outcome {
                    Wrote::NewOverOldest => self
                        .looks(b)
                        .partition_point(|held| held.asset < look.asset),
                    _ => at,
                };
                self.insert_look(b, at, look);
                outcome
            }
        }
    }

    /// Insert `look` at place `at` of block `b`, which has room for it.
    fn insert_look(&mut self, b: usize, at: usize, look: Look) {
        let (Some(span), Some(len)) = (self.span(b), self.len.get(b).copied()) else {
            return;
        };
        let rows = crate::math::index::row(len);
        if rows >= span.len() || at > rows {
            return;
        }
        let Some(block) = self
            .looks
            .get_mut(span.start..span.start.saturating_add(rows).saturating_add(1))
        else {
            return;
        };
        if let Some(tail) = block.get_mut(at..) {
            tail.rotate_right(1);
        }
        if let Some(slot) = block.get_mut(at) {
            *slot = look;
        }
        if let Some(n) = self.len.get_mut(b) {
            *n = n.saturating_add(1);
        }
    }

    /// Take the look at place `at` out of block `b`.
    fn remove_look(&mut self, b: usize, at: usize) {
        let (Some(span), Some(len)) = (self.span(b), self.len.get(b).copied()) else {
            return;
        };
        let rows = crate::math::index::row(len);
        if at >= rows {
            return;
        }
        if let Some(tail) = self
            .looks
            .get_mut(span.start.saturating_add(at)..span.start.saturating_add(rows))
        {
            tail.rotate_left(1);
        }
        if let Some(n) = self.len.get_mut(b) {
            *n = n.saturating_sub(1);
        }
    }

    /// Block `b`'s holder now keeps `held`, a look its strikes do not answer:
    /// of the strike of its contact, only what stands beside it stays
    /// ([`Strike::beside`]).
    pub(crate) fn settle_strike(&mut self, b: usize, held: &Look) {
        let asset = held.asset;
        let Some(strike) = self.struck_at(b, asset) else {
            return;
        };
        let left = strike.beside(Some(held));
        let (Some(span), Some(len)) = (self.span(b), self.struck_len.get(b).copied()) else {
            return;
        };
        let rows = crate::math::index::row(len);
        let Some(block) = self
            .struck
            .get_mut(span.start..span.start.saturating_add(rows))
        else {
            return;
        };
        let Ok(at) = block.binary_search_by_key(&asset, |row| row.asset) else {
            return;
        };
        if let Some(strike) = left {
            if let Some(row) = block.get_mut(at) {
                row.strike = strike;
            }
            return;
        }
        if let Some(tail) = block.get_mut(at..) {
            tail.rotate_left(1);
        }
        if let Some(n) = self.struck_len.get_mut(b) {
            *n = n.saturating_sub(1);
        }
    }

    /// Strike `gone.asset` off block `b` by `gone.strike`: each look it answers
    /// goes ([`Look::struck`]), and the block remembers the strike, so an older
    /// look of the kind it answers does not come back. What of the strike a
    /// trusted look the block still keeps answers is not remembered
    /// ([`Strike::beside`]). The latest told of the contact's notices stays
    /// with its row. A full block's struck rows lose their own oldest first.
    pub fn strike(&mut self, b: usize, gone: Struck) {
        let Struck {
            asset,
            strike,
            told,
        } = gone;
        let Some(span) = self.span(b) else {
            return;
        };
        let mut left = None;
        if let Some(look) = self.look_of(b, asset) {
            let at = self.looks(b).partition_point(|held| held.asset < asset);
            left = look.struck(strike);
            match left {
                Some(rest) => {
                    if let Some(slot) = self.looks.get_mut(span.start.saturating_add(at)) {
                        *slot = rest;
                    }
                }
                None => self.remove_look(b, at),
            }
        }
        let Some(strike) = strike.beside(left.as_ref()) else {
            return;
        };
        // E7: cannot miss: a block past the table holds nothing
        let len = self.struck_len.get(b).copied().unwrap_or(0);
        let rows = crate::math::index::row(len);
        let Some(block) = self
            .struck
            .get_mut(span.start..span.start.saturating_add(rows))
        else {
            return;
        };
        match block.binary_search_by_key(&asset, |row| row.asset) {
            Ok(at) => {
                if let Some(row) = block.get_mut(at) {
                    row.strike = row.strike.and(strike);
                    row.told = row.told.max(told);
                }
            }
            Err(mut at) => {
                if rows >= span.len() {
                    // The oldest struck row makes way, ties to the lowest asset.
                    let Some(oldest) = block
                        .iter()
                        .enumerate()
                        // item 62: the key ends in the asset, unique within a block.
                        .min_by_key(|(_, row)| (row.strike.latest(), row.asset))
                        .map(|(at, _)| at)
                    else {
                        return;
                    };
                    if let Some(tail) = block.get_mut(oldest..) {
                        tail.rotate_left(1);
                    }
                    if let Some(n) = self.struck_len.get_mut(b) {
                        *n = n.saturating_sub(1);
                    }
                    if oldest < at {
                        at = at.saturating_sub(1);
                    }
                }
                // E7: cannot miss: a block past the table holds nothing
                let len = self.struck_len.get(b).copied().unwrap_or(0);
                let rows = crate::math::index::row(len);
                let Some(block) = self
                    .struck
                    .get_mut(span.start..span.start.saturating_add(rows).saturating_add(1))
                else {
                    return;
                };
                if let Some(tail) = block.get_mut(at..) {
                    tail.rotate_right(1);
                }
                if let Some(row) = block.get_mut(at) {
                    *row = Struck {
                        asset,
                        strike,
                        told,
                    };
                }
                if let Some(n) = self.struck_len.get_mut(b) {
                    *n = n.saturating_add(1);
                }
            }
        }
    }

    /// Hold block `b` to at most `cap` looks, its own oldest making way.
    pub fn shrink_to(&mut self, b: usize, cap: u32) {
        while self.looks(b).len() > crate::math::index::row(cap) {
            let Some(oldest) = oldest_of(self.looks(b), |_| false) else {
                return;
            };
            self.remove_look(b, oldest);
        }
    }

    /// The hash block for these blocks under `tag`: nothing while every block
    /// is empty, and otherwise the tag, how many blocks hold anything, and
    /// for each in block order its index, its key, its looks and its struck
    /// rows.
    pub fn encode(&self, enc: &mut Enc, tag: u8) {
        let held = (0..self.blocks())
            .filter(|b| !self.is_empty_block(*b))
            .count();
        if held == 0 {
            return;
        }
        enc.u8(tag);
        // E7: cannot miss: a count of blocks, which the table holds in a `u32` (`reserve`)
        enc.len(u32::try_from(held).unwrap_or(u32::MAX));
        for b in 0..self.blocks() {
            if self.is_empty_block(b) {
                continue;
            }
            // E7: cannot miss: a block index, which the table holds in a `u32` (`reserve`)
            enc.u32(u32::try_from(b).unwrap_or(u32::MAX));
            enc.u32(self.key(b).unwrap_or(NO_KEY));
            let looks = self.looks(b);
            // E7: cannot miss: a block holds at most its `u32` room
            enc.len(u32::try_from(looks.len()).unwrap_or(u32::MAX));
            for look in looks {
                enc.u32(look.asset);
                enc.u8(look.owner);
                enc.u8(look.kind);
                enc.u8(look.blueprint);
                for axis in look.at {
                    enc.i32(axis.raw());
                }
                enc.u32(look.seen);
                enc.u32(look.told);
            }
            let struck = self.struck(b);
            // E7: cannot miss: a block holds at most its `u32` room
            enc.len(u32::try_from(struck.len()).unwrap_or(u32::MAX));
            for row in struck {
                enc.u32(row.asset);
                enc.u32(row.strike.latest());
            }
        }
    }

    /// The hash block for these blocks' unconfirmed looks under `tag` (M7's
    /// `sense1b2`): nothing while every look is confirmed, and otherwise the
    /// tag, how many looks are not, and for each in block and asset order its
    /// block, its asset and the trusted look kept beside it.
    pub fn encode_words(&self, enc: &mut Enc, tag: u8) {
        let rows = (0..self.blocks()).flat_map(|b| {
            // E7: cannot miss: a block index, which the table holds in a `u32` (`reserve`)
            let block = u32::try_from(b).unwrap_or(u32::MAX);
            self.looks(b).iter().map(move |look| (block, look))
        });
        encode_words(enc, tag, rows);
    }

    /// The hash block for these blocks' strikes that answer trusted looks and
    /// unconfirmed ones up to two ticks, or one kind alone, under `tag` (M7's
    /// `sense1b2`): nothing while every strike answers both up to the one tick
    /// [`Blocks::encode`] writes, and otherwise the tag, how many do not, and
    /// for each in block and asset order its block, its asset and what it
    /// answers.
    pub fn encode_strikes(&self, enc: &mut Enc, tag: u8) {
        let rows = (0..self.blocks()).flat_map(|b| {
            // E7: cannot miss: a block index, which the table holds in a `u32` (`reserve`)
            let block = u32::try_from(b).unwrap_or(u32::MAX);
            self.struck(b)
                .iter()
                .filter(|row| row.strike != Strike::whole(row.strike.latest()))
                .map(move |row| (block, row))
        });
        let held = rows.clone().count();
        if held == 0 {
            return;
        }
        enc.u8(tag);
        // E7: cannot miss: a count of rows of a table counted in `u32`
        enc.len(u32::try_from(held).unwrap_or(u32::MAX));
        for (block, row) in rows {
            enc.u32(block);
            enc.u32(row.asset);
            for answered in [row.strike.trusted(), row.strike.doubtful()] {
                enc.bool(answered.is_some());
                if let Some(tick) = answered {
                    enc.u32(tick);
                }
            }
        }
    }

    /// The hash block for the looks these blocks' holders were last told by of
    /// what they struck off, under `tag` (M7's `sense1d-pulse`): nothing while
    /// no struck row keeps one, and otherwise the tag, how many do, and for each
    /// in block and asset order its block, its asset and its [`Notice`].
    pub fn encode_struck_told(&self, enc: &mut Enc, tag: u8) {
        let rows = (0..self.blocks()).flat_map(|b| {
            // E7: cannot miss: a block index, which the table holds in a `u32` (`reserve`)
            let block = u32::try_from(b).unwrap_or(u32::MAX);
            self.struck(b)
                .iter()
                .filter_map(move |row| Some((block, row.asset, row.told?)))
        });
        let held = rows.clone().count();
        if held == 0 {
            return;
        }
        enc.u8(tag);
        // E7: cannot miss: a count of rows of a table counted in `u32`
        enc.len(u32::try_from(held).unwrap_or(u32::MAX));
        for (block, asset, told) in rows {
            enc.u32(block);
            enc.u32(asset);
            enc.u32(told.told);
            enc.u32(told.seen);
        }
    }

    /// Every block as the snapshot carries it.
    #[must_use]
    pub fn columns(&self) -> BlockColumns {
        let mut columns = BlockColumns::default();
        // Up to the last block that holds anything: the rest are empty, so a
        // save does not depend on how many blocks the world was built with.
        let last = (0..self.blocks())
            .rev()
            .find(|b| !self.is_empty_block(*b))
            .map_or(0, |b| b.saturating_add(1));
        for b in 0..last {
            columns.key.push(self.key(b).unwrap_or(NO_KEY));
            let looks = self.looks(b);
            let struck = self.struck(b);
            columns
                .looks
                // E7: cannot miss: a block holds at most its `u32` room
                .push(u32::try_from(looks.len()).unwrap_or(u32::MAX));
            columns
                .struck
                // E7: cannot miss: a block holds at most its `u32` room
                .push(u32::try_from(struck.len()).unwrap_or(u32::MAX));
            columns.look_rows.extend_from_slice(looks);
            columns.struck_rows.extend_from_slice(struck);
        }
        columns
    }

    /// Replace every block from a snapshot's columns, keeping the table's
    /// blocks and room. A block the columns leave out is kept for nobody.
    ///
    /// # Errors
    ///
    /// [`BlocksRefused`], and the table is as it was.
    pub fn restore(&mut self, columns: &BlockColumns) -> Result<(), BlocksRefused> {
        let given = columns.key.len();
        if columns.looks.len() != given || columns.struck.len() != given {
            return Err(BlocksRefused::Ragged);
        }
        if given > self.blocks() {
            return Err(BlocksRefused::TooMany {
                // E7: cannot miss: a count told only once it is past the table's `u32` blocks
                blocks: u32::try_from(given).unwrap_or(u32::MAX),
                // E7: cannot miss: the table holds its blocks in a `u32` (`reserve`)
                room: u32::try_from(self.blocks()).unwrap_or(u32::MAX),
            });
        }
        // Check everything before writing anything.
        let mut look_at: usize = 0;
        let mut struck_at: usize = 0;
        for b in 0..given {
            let (Some(n), Some(s)) = (columns.looks.get(b), columns.struck.get(b)) else {
                return Err(BlocksRefused::Ragged);
            };
            for rows in [*n, *s] {
                if rows > self.room {
                    return Err(BlocksRefused::OverRoom {
                        // E7: cannot miss: a block index, which the table holds in a `u32` (`reserve`)
                        block: u32::try_from(b).unwrap_or(u32::MAX),
                        rows,
                        room: self.room,
                    });
                }
            }
            let n = crate::math::index::row(*n);
            let s = crate::math::index::row(*s);
            let looks = columns
                .look_rows
                .get(look_at..look_at.saturating_add(n))
                .ok_or(BlocksRefused::Ragged)?;
            let struck = columns
                .struck_rows
                .get(struck_at..struck_at.saturating_add(s))
                .ok_or(BlocksRefused::Ragged)?;
            if looks.windows(2).any(|w| match w {
                [a, b] => a.asset >= b.asset,
                _ => false,
            }) || struck.windows(2).any(|w| match w {
                [a, b] => a.asset >= b.asset,
                _ => false,
            }) {
                return Err(BlocksRefused::Ragged);
            }
            look_at = look_at.saturating_add(n);
            struck_at = struck_at.saturating_add(s);
        }
        if look_at != columns.look_rows.len() || struck_at != columns.struck_rows.len() {
            return Err(BlocksRefused::Ragged);
        }
        let mut look_at: usize = 0;
        let mut struck_at: usize = 0;
        for b in 0..self.blocks() {
            // E7: rule: a block the columns leave out is kept for nobody, as this restore's doc says
            let key = columns.key.get(b).copied().unwrap_or(NO_KEY);
            self.reset(b, key);
            // E7: rule: a block the columns leave out holds nothing
            let n = crate::math::index::row(columns.looks.get(b).copied().unwrap_or(0));
            // E7: rule: a block the columns leave out holds nothing
            let s = crate::math::index::row(columns.struck.get(b).copied().unwrap_or(0));
            let Some(span) = self.span(b) else {
                continue;
            };
            if let (Some(to), Some(from)) = (
                self.looks.get_mut(span.start..span.start.saturating_add(n)),
                columns.look_rows.get(look_at..look_at.saturating_add(n)),
            ) {
                to.copy_from_slice(from);
            }
            if let (Some(to), Some(from)) = (
                self.struck
                    .get_mut(span.start..span.start.saturating_add(s)),
                columns
                    .struck_rows
                    .get(struck_at..struck_at.saturating_add(s)),
            ) {
                to.copy_from_slice(from);
            }
            if let (Some(len), Some(slen)) = (self.len.get_mut(b), self.struck_len.get_mut(b)) {
                // E7: cannot miss: `n` was checked against the `u32` room above
                *len = u32::try_from(n).unwrap_or(0);
                // E7: cannot miss: `s` was checked against the `u32` room above
                *slen = u32::try_from(s).unwrap_or(0);
            }
            look_at = look_at.saturating_add(n);
            struck_at = struck_at.saturating_add(s);
        }
        Ok(())
    }
}

/// A beacon row or unit row that holds no picture: no Stake, or a unit at
/// none.
pub const NO_HOLDER: u32 = u32::MAX;

/// A beacon row whose group speaks for its seat: its picture is the seat's,
/// the [`crate::tables::SightingTable`].
pub const HOLDER_SEAT: u32 = u32::MAX - 1;

/// Who holds a look: the seat's own picture, a group's, or a unit's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Holder {
    /// The seat's picture, held by the group that speaks for it.
    Seat(crate::tables::SeatId),
    /// A group that does not speak for its seat, by its naming Stake's row.
    Group(usize),
    /// A unit away from its seat's Stakes, by its row.
    Unit(usize),
}

/// What a seat's machines know away from its core, beside the seat's own
/// picture (M7's `sense1b`; see the module docs). Hashed and saved whole.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pictures {
    /// Each beacon row's holder as the last tick's end left it:
    /// [`HOLDER_SEAT`], the naming Stake's row of its group, or [`NO_HOLDER`]
    /// for a row that holds no standing Stake. State, because a cut copies
    /// and a join merges by what each Stake held before (section 3.1).
    pub(crate) group_of: Reserved<u32>,
    /// Each unit row's Stake, by beacon row, as the last tick left it: the
    /// standing Stake of its seat it stood at, or [`NO_HOLDER`]. State,
    /// because a unit reports on coming to a Stake and is handed what its
    /// group knows on leaving one (section 3.2).
    pub(crate) at_stake: Reserved<u32>,
    /// The groups' pictures, a block a naming Stake's row.
    pub(crate) groups: Blocks,
    /// The units' lists, a block a unit row.
    pub(crate) units: Blocks,
    /// The contacts each seat's picture has struck off, a block a seat (its
    /// looks unused: the seat's looks are the sighting table's).
    pub(crate) seat_struck: Blocks,
    /// Scratch, empty between ticks: every standing Stake's reach this tick.
    pub(crate) reach: Reserved<Reach>,
    /// Scratch: the union-find parents over beacon rows.
    pub(crate) parent: Reserved<u32>,
    /// Scratch: each beacon row's holder as this pass works it out.
    pub(crate) next: Reserved<u32>,
    /// Scratch: the packed key of each holder a pass re-forms.
    pub(crate) rebuilt: Reserved<u32>,
    /// Scratch: the looks gathered for each holder a pass re-forms, by the
    /// new holder's naming row (or [`HOLDER_SEAT`] with the seat beside it).
    pub(crate) gather: Reserved<(u32, Look)>,
    /// Scratch: the struck rows gathered as [`Pictures::gather`].
    pub(crate) gather_struck: Reserved<(u32, Struck)>,
    /// Scratch: the looks one report or one hand-off moves.
    pub(crate) moved: Reserved<Look>,
    /// Scratch: the struck rows one report moves.
    pub(crate) moved_struck: Reserved<Struck>,
    /// What each holder knows beside its looks (M7's `sense1b3`;
    /// [`crate::news`]).
    pub(crate) news: crate::news::NewsTables,
}

/// A standing Stake as a unit comes to it: its row, its seat, where it stands
/// and the squared map distance a unit must be within (its holding and the
/// pickets' ring past it; `docs/design/sensing.md`, section 3.2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Reach {
    pub(crate) row: u32,
    pub(crate) seat: u8,
    pub(crate) centre: [Fx; 3],
    pub(crate) within: crate::math::fixed::Sq,
}

impl Pictures {
    /// The holder-column block's tag in the state hash, after
    /// [`Blocks::UNIT_HASH_TAG`].
    pub const HOLDERS_HASH_TAG: u8 = 23;
    /// The seat struck-off block's tag.
    pub const SEAT_STRUCK_HASH_TAG: u8 = 24;
    /// The tag of the seats' strikes that answer one kind of look otherwise
    /// than the other, after [`Blocks::UNIT_STRIKE_HASH_TAG`].
    pub const SEAT_STRIKE_HASH_TAG: u8 = 32;
    /// The tag of the looks the seats were last told by of what they struck off,
    /// after [`Blocks::GROUP_STRUCK_TOLD_HASH_TAG`].
    pub const SEAT_STRUCK_TOLD_HASH_TAG: u8 = 54;

    /// Pictures for `news.seats` seats of `seat_room` looks each,
    /// `news.beacons` beacon rows and `news.units` unit rows of `unit_room`
    /// looks each, every
    /// holder empty; the news' rooms are `news`'s.
    #[must_use]
    pub fn new(seat_room: u32, unit_room: u32, news: crate::news::NewsRooms) -> Pictures {
        let mut pictures = Pictures {
            group_of: Reserved::default(),
            at_stake: Reserved::default(),
            groups: Blocks::new(0, seat_room),
            units: Blocks::new(0, unit_room),
            seat_struck: Blocks::new(0, seat_room),
            reach: Reserved::default(),
            parent: Reserved::default(),
            next: Reserved::default(),
            rebuilt: Reserved::default(),
            gather: Reserved::default(),
            gather_struck: Reserved::default(),
            moved: Reserved::default(),
            moved_struck: Reserved::default(),
            news: crate::news::NewsTables::new(news),
        };
        pictures.reserve(seat_room, unit_room, news);
        pictures
    }

    /// The rooms [`Pictures::new`] gives, kept for what is held: the world's
    /// one statement of its tables' rooms calls it at construction and at a
    /// restore.
    pub fn reserve(&mut self, seat_room: u32, unit_room: u32, news: crate::news::NewsRooms) {
        let crate::news::NewsRooms {
            seats,
            beacons: beacon_rows,
            units: unit_rows,
            ..
        } = news;
        self.news.reserve(news);
        let beacons = crate::math::index::row(beacon_rows);
        let units = crate::math::index::row(unit_rows);
        self.group_of.reserve_total(beacons);
        self.at_stake.reserve_total(units);
        let held = self.group_of.len();
        self.group_of.resize(beacons.max(held), NO_HOLDER);
        let held = self.at_stake.len();
        self.at_stake.resize(units.max(held), NO_HOLDER);
        self.groups.reserve(beacon_rows, seat_room);
        self.units.reserve(unit_rows, unit_room);
        self.seat_struck.reserve(seats, seat_room);
        // A pass gathers at most every source's rows once for each holder a
        // member of it joins, and the members are the beacon rows: so at
        // most a beacon row's worth of whole pictures.
        let gathered = crate::math::index::row(beacon_rows.saturating_mul(seat_room));
        self.reach.reserve_total(beacons);
        self.parent.reserve_total(beacons);
        self.next.reserve_total(beacons);
        self.rebuilt.reserve_total(beacons);
        self.gather.reserve_total(gathered);
        self.gather_struck.reserve_total(gathered);
        let moved = crate::math::index::row(seat_room.max(unit_room));
        self.moved.reserve_total(moved);
        self.moved_struck.reserve_total(moved);
    }

    /// The holder of beacon row `row` as the last tick's end left it.
    #[must_use]
    pub fn group_of(&self, row: usize) -> u32 {
        // E7: rule: a row past the column holds no picture: a save carries each column up to its last held row (`held_part`)
        self.group_of.get(row).copied().unwrap_or(NO_HOLDER)
    }

    /// The Stake unit row `row` stood at as the last tick left it.
    #[must_use]
    pub fn at_stake(&self, row: usize) -> u32 {
        // E7: rule: a row past the column stands at no Stake: a save carries each column up to its last held row (`held_part`)
        self.at_stake.get(row).copied().unwrap_or(NO_HOLDER)
    }

    /// Each beacon row's holder, the whole column.
    #[must_use]
    pub fn group_of_column(&self) -> &[u32] {
        &self.group_of
    }

    /// Each unit row's Stake, the whole column.
    #[must_use]
    pub fn at_stake_column(&self) -> &[u32] {
        &self.at_stake
    }

    /// `column` up to its last row that holds something: what a save
    /// carries, so it does not depend on how many rows the world was built
    /// with.
    #[must_use]
    pub fn held_part(column: &[u32]) -> &[u32] {
        let end = column
            .iter()
            .rposition(|holder| *holder != NO_HOLDER)
            .map_or(0, |at| at.saturating_add(1));
        // E7: cannot miss: `end` is at most the column's length
        column.get(..end).unwrap_or(&[])
    }

    /// Set both holder columns from a restored snapshot, whose lengths the
    /// caller has checked are at most these columns' own; the rows past them
    /// hold nothing.
    pub fn restore_holders(&mut self, group_of: &[u32], at_stake: &[u32]) {
        for (to, from) in self.group_of.iter_mut().zip(group_of) {
            *to = *from;
        }
        for (to, from) in self.at_stake.iter_mut().zip(at_stake) {
            *to = *from;
        }
    }

    /// Restore the three kinds of block from a snapshot's columns.
    ///
    /// # Errors
    ///
    /// The kind refused, by its column name, and why. The blocks restored
    /// before it keep their restored rows; the caller drops the whole value.
    pub fn restore_blocks(
        &mut self,
        groups: &BlockColumns,
        units: &BlockColumns,
        seat_struck: &BlockColumns,
    ) -> Result<(), (&'static str, BlocksRefused)> {
        self.groups
            .restore(groups)
            .map_err(|why| ("picture_groups", why))?;
        self.units
            .restore(units)
            .map_err(|why| ("picture_units", why))?;
        self.seat_struck
            .restore(seat_struck)
            .map_err(|why| ("picture_seat_struck", why))
    }

    /// What each holder knows beside its looks.
    #[must_use]
    pub const fn news(&self) -> &crate::news::NewsTables {
        &self.news
    }

    /// The groups' pictures.
    #[must_use]
    pub const fn groups(&self) -> &Blocks {
        &self.groups
    }

    /// The units' lists.
    #[must_use]
    pub const fn units(&self) -> &Blocks {
        &self.units
    }

    /// What each seat's picture has struck off.
    #[must_use]
    pub const fn seat_struck(&self) -> &Blocks {
        &self.seat_struck
    }

    /// The state hash's blocks for the pictures: the holder columns (nothing
    /// while every row holds [`NO_HOLDER`]), then each kind of block.
    pub fn encode(&self, enc: &mut Enc) {
        let held = |column: &[u32]| column.iter().filter(|h| **h != NO_HOLDER).count();
        let (groups, units) = (held(&self.group_of), held(&self.at_stake));
        if groups != 0 || units != 0 {
            enc.u8(Self::HOLDERS_HASH_TAG);
            for column in [&self.group_of, &self.at_stake] {
                // E7: cannot miss: a count of rows of a table counted in `u32`
                enc.len(u32::try_from(held(column)).unwrap_or(u32::MAX));
                for (row, holder) in column.iter().enumerate() {
                    if *holder != NO_HOLDER {
                        // E7: cannot miss: a row of a table counted in `u32`
                        enc.u32(u32::try_from(row).unwrap_or(u32::MAX));
                        enc.u32(*holder);
                    }
                }
            }
        }
        self.groups.encode(enc, Blocks::GROUP_HASH_TAG);
        self.units.encode(enc, Blocks::UNIT_HASH_TAG);
        self.seat_struck.encode(enc, Self::SEAT_STRUCK_HASH_TAG);
    }

    /// The state hash's blocks for the pictures' unconfirmed looks (M7's
    /// `sense1b2`; [`Blocks::encode_words`]), the groups' and then the units'.
    pub fn encode_words(&self, enc: &mut Enc) {
        self.groups.encode_words(enc, Blocks::GROUP_WORD_HASH_TAG);
        self.units.encode_words(enc, Blocks::UNIT_WORD_HASH_TAG);
    }

    /// The state hash's blocks for the strikes that answer trusted looks and
    /// unconfirmed ones differently (M7's `sense1b2`;
    /// [`Blocks::encode_strikes`]): the groups', the units' and the seats'.
    pub fn encode_strikes(&self, enc: &mut Enc) {
        self.groups
            .encode_strikes(enc, Blocks::GROUP_STRIKE_HASH_TAG);
        self.units.encode_strikes(enc, Blocks::UNIT_STRIKE_HASH_TAG);
        self.seat_struck
            .encode_strikes(enc, Self::SEAT_STRIKE_HASH_TAG);
    }

    /// The state hash's blocks for the looks the groups and the seats were last
    /// told by of what they struck off (M7's `sense1d-pulse`;
    /// [`Blocks::encode_struck_told`]).
    pub fn encode_struck_told(&self, enc: &mut Enc) {
        self.groups
            .encode_struck_told(enc, Blocks::GROUP_STRUCK_TOLD_HASH_TAG);
        self.seat_struck
            .encode_struck_told(enc, Self::SEAT_STRUCK_TOLD_HASH_TAG);
    }
}

/// The hash block for the unconfirmed looks among `rows`, each with who holds
/// it: nothing while every one is confirmed, and otherwise `tag`, their count,
/// and for each its holder, its asset, whether a trusted look is kept beside it
/// and that look's place and ticks.
pub(crate) fn encode_words<L: core::borrow::Borrow<Look>>(
    enc: &mut Enc,
    tag: u8,
    rows: impl Iterator<Item = (u32, L)> + Clone,
) {
    let held = rows
        .clone()
        .filter(|(_, look)| look.borrow().is_unconfirmed())
        .count();
    if held == 0 {
        return;
    }
    enc.u8(tag);
    // E7: cannot miss: a count of rows of a table counted in `u32`
    enc.len(u32::try_from(held).unwrap_or(u32::MAX));
    for (holder, look) in rows {
        let look = look.borrow();
        let Word::Unconfirmed { trusted, medium } = look.word else {
            continue;
        };
        enc.u32(holder);
        enc.u32(look.asset);
        enc.u8(u8::from(trusted.is_some()) | medium.bit(2));
        if let Some(sure) = trusted {
            for axis in sure.at {
                enc.i32(axis.raw());
            }
            enc.u32(sure.seen);
            enc.u32(sure.told);
        }
    }
}

/// The place of the oldest look in `looks`, by the tick it was seen, ties to
/// the lowest asset, one `spared` answers `true` for only where every one is;
/// `None` for no look.
fn oldest_of(looks: &[Look], spared: impl Fn(u32) -> bool) -> Option<usize> {
    looks
        .iter()
        .enumerate()
        // item 62: the key ends in the asset, unique within a block.
        .min_by_key(|(_, look)| (spared(look.asset), look.seen, look.asset))
        .map(|(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(asset: u32, seen: u32) -> Look {
        Look {
            asset,
            owner: 1,
            kind: 2,
            blueprint: 0,
            at: [
                Fx::from_voxels(i16::try_from(asset).unwrap_or(0)),
                Fx::ZERO,
                Fx::ZERO,
            ],
            seen,
            told: seen,
            word: Word::Confirmed,
        }
    }

    /// A struck row that keeps no word of its contact.
    fn struck_by(asset: u32, strike: Strike) -> Struck {
        Struck {
            asset,
            strike,
            told: None,
        }
    }

    /// As [`look`], from a Stake below Vouched, with no trusted look beside it.
    fn doubtful(asset: u32, seen: u32) -> Look {
        Look {
            at: [Fx::ZERO; 3],
            word: Word::Unconfirmed {
                trusted: None,
                medium: Medium::Told,
            },
            ..look(asset, seen)
        }
    }

    /// Every order of `looks` written into a block of their own, and the row
    /// each leaves.
    fn every_order(looks: [Look; 3]) -> Vec<Option<Look>> {
        const ORDERS: [[usize; 3]; 6] = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        ORDERS
            .iter()
            .map(|order| {
                let mut blocks = Blocks::new(1, 4);
                blocks.claim(0, 1);
                for at in order {
                    if let Some(look) = looks.get(*at) {
                        blocks.write(0, *look, 4);
                    }
                }
                blocks.look_of(0, 3)
            })
            .collect()
    }

    #[test]
    fn a_trusted_look_and_a_doubtful_one_are_each_kept_by_the_fresher() {
        for medium in [Medium::Told, Medium::Radio] {
            let doubtful = |asset, seen| Look {
                word: Word::Unconfirmed {
                    trusted: None,
                    medium,
                },
                ..doubtful(asset, seen)
            };
            let kept = Look {
                word: Word::Unconfirmed {
                    trusted: Some(look(3, 10).glimpse()),
                    medium,
                },
                ..doubtful(3, 20)
            };
            for row in every_order([look(3, 5), look(3, 10), doubtful(3, 20)]) {
                assert_eq!(
                    row,
                    Some(kept),
                    "the newer doubtful look, the last trusted one"
                );
            }
            for row in every_order([doubtful(3, 5), doubtful(3, 10), look(3, 10)]) {
                assert_eq!(
                    row,
                    Some(look(3, 10)),
                    "a doubtful look no newer than a trusted one is not kept"
                );
            }
        }
    }

    #[test]
    fn a_trusted_look_older_than_the_doubtful_one_held_still_joins_it() {
        let mut blocks = Blocks::new(1, 4);
        blocks.claim(0, 1);
        assert_eq!(blocks.write(0, doubtful(3, 20), 4), Wrote::New);
        assert_eq!(blocks.write(0, look(3, 10), 4), Wrote::Again);
        assert_eq!(blocks.write(0, look(3, 8), 4), Wrote::Older);
        let row = blocks.look_of(0, 3).unwrap_or_else(|| panic!("held"));
        assert_eq!((row.seen, row.is_unconfirmed()), (20, true));
        assert_eq!(row.trusted(), Some(look(3, 10).glimpse()));
        // Told on, both looks are told then, and neither changes its word.
        let told = row.told_at(30);
        assert_eq!((told.seen, told.told), (20, 30));
        assert_eq!(
            told.trusted(),
            Some(Glimpse {
                told: 30,
                ..look(3, 10).glimpse()
            })
        );
    }

    #[test]
    fn a_doubtful_look_after_a_strike_stands_beside_it() {
        let mut blocks = Blocks::new(1, 4);
        blocks.claim(0, 1);
        blocks.write(0, look(3, 10), 4);
        blocks.write(0, doubtful(3, 25), 4);
        blocks.strike(0, struck_by(3, Strike::whole(20)));
        assert_eq!(
            blocks.look_of(0, 3),
            Some(doubtful(3, 25)),
            "the strike took the older trusted look and left the newer doubtful one"
        );
        assert_eq!(blocks.struck_at(0, 3), Some(Strike::whole(20)));
        assert_eq!(
            blocks.write(0, look(3, 15), 4),
            Wrote::Struck,
            "the strike still answers a late trusted look"
        );
        assert_eq!(blocks.write(0, doubtful(3, 18), 4), Wrote::Struck);
        // The strike came first here, and the doubtful look after it.
        blocks.strike(0, struck_by(4, Strike::whole(20)));
        assert_eq!(blocks.write(0, doubtful(4, 21), 4), Wrote::New);
        assert_eq!(
            blocks.struck_at(0, 4),
            Some(Strike::whole(20)),
            "it lifts no strike"
        );
        assert_eq!(blocks.write(0, look(4, 22), 4), Wrote::Again);
        assert_eq!(blocks.struck_at(0, 4), None, "a trusted look does");
    }

    /// Each of the two looks a row keeps is struck by its own place, and the
    /// strike says which it answers, in whatever order it and the looks come.
    #[test]
    fn a_strike_answers_the_look_whose_place_was_seen_empty() {
        let row = look(3, 10).merged(doubtful(3, 20));
        let (sure, raw) = (look(3, 10).glimpse(), doubtful(3, 20).glimpse());
        let each = Strike::Both {
            trusted: 11,
            doubtful: 21,
        };
        for (gone, strike, left) in [
            (vec![raw], Some(Strike::Doubtful(21)), Some(look(3, 10))),
            (vec![sure], Some(Strike::Trusted(11)), Some(doubtful(3, 20))),
            (vec![sure, raw], Some(each), None),
            (vec![], None, Some(row)),
        ] {
            assert_eq!(row.disproved(40, |place| gone.contains(place)), strike);
            let Some(strike) = strike else { continue };
            assert_eq!(row.struck(strike), left);
            // Told a holder before the looks, between them and after.
            for at in 0..3 {
                let mut blocks = Blocks::new(1, 4);
                blocks.claim(0, 1);
                for (order, held) in [look(3, 10), doubtful(3, 20)].into_iter().enumerate() {
                    if order == at {
                        blocks.strike(0, struck_by(3, strike));
                    }
                    blocks.write(0, held, 4);
                }
                if at == 2 {
                    blocks.strike(0, struck_by(3, strike));
                }
                assert_eq!(blocks.look_of(0, 3), left, "{strike:?} at place {at}");
                assert_eq!(blocks.struck_at(0, 3), Some(strike), "remembered");
            }
        }
    }

    /// An unconfirmed look alone is struck alone where its contact moves, as
    /// its trusted look elsewhere may stand, and a look of it no further than
    /// its own tick, as a newer one may be of another place; a Stake or a
    /// building has one place, whose strike answers every look up to now.
    #[test]
    fn a_strike_of_a_doubtful_look_alone_is_whole_only_for_what_stands_still() {
        use crate::knowledge::AssetKind;
        for (kind, strike, whole) in [
            (AssetKind::Unit, Strike::Doubtful(21), Strike::whole(21)),
            (
                AssetKind::Commander,
                Strike::Doubtful(21),
                Strike::whole(21),
            ),
            (AssetKind::Beacon, Strike::whole(40), Strike::whole(40)),
            (AssetKind::Structure, Strike::whole(40), Strike::whole(40)),
        ] {
            let seen = Look {
                kind: kind.id(),
                ..doubtful(3, 20)
            };
            assert_eq!(seen.disproved(40, |_| true), Some(strike), "{kind:?}");
            let sure = Look {
                kind: kind.id(),
                ..look(3, 20)
            };
            assert_eq!(sure.disproved(40, |_| true), Some(whole), "{kind:?}");
            // Another holder's looks: an older one goes, and a newer one goes
            // only where it can be of no other place.
            assert_eq!(look(3, 19).struck(whole), None);
            let stands = whole == Strike::whole(40);
            assert_eq!(look(3, 30).struck(whole).is_none(), stands, "{kind:?}");
            assert_eq!(look(3, 30).since_strike(whole).is_none(), stands);
        }
    }

    /// A strike and an unconfirmed look of one tick leave the strike alone,
    /// whichever comes first; a trusted look of that tick, held, outlives it.
    #[test]
    fn a_strike_answers_a_doubtful_look_of_its_own_tick_in_either_order() {
        for first in [true, false] {
            let mut blocks = Blocks::new(1, 4);
            blocks.claim(0, 1);
            if first {
                blocks.strike(0, struck_by(3, Strike::whole(20)));
            }
            blocks.write(0, doubtful(3, 20), 4);
            if !first {
                blocks.strike(0, struck_by(3, Strike::whole(20)));
            }
            assert_eq!(blocks.look_of(0, 3), None, "strike first: {first}");
            assert_eq!(blocks.struck_at(0, 3), Some(Strike::whole(20)));
        }
        let mut blocks = Blocks::new(1, 4);
        blocks.claim(0, 1);
        blocks.write(0, look(3, 20), 4);
        blocks.strike(0, struck_by(3, Strike::whole(20)));
        assert_eq!(blocks.look_of(0, 3), Some(look(3, 20)));
        assert_eq!(blocks.struck_at(0, 3), None);
    }

    /// A trusted look ends the strike of the trusted ones, and leaves a later
    /// strike of the unconfirmed ones standing.
    #[test]
    fn a_trusted_look_ends_only_the_strikes_it_answers() {
        let mut blocks = Blocks::new(1, 4);
        blocks.claim(0, 1);
        blocks.strike(0, struck_by(3, Strike::Trusted(10)));
        blocks.strike(0, struck_by(3, Strike::Doubtful(40)));
        assert_eq!(
            blocks.struck_at(0, 3),
            Some(Strike::Both {
                trusted: 10,
                doubtful: 40
            })
        );
        assert_eq!(blocks.write(0, look(3, 30), 4), Wrote::New);
        assert_eq!(blocks.struck_at(0, 3), Some(Strike::Doubtful(40)));
        assert_eq!(blocks.write(0, doubtful(3, 35), 4), Wrote::Struck);
        assert_eq!(blocks.write(0, look(3, 40), 4), Wrote::Again);
        assert_eq!(blocks.struck_at(0, 3), None);
    }

    /// A full block's spared look makes way only when every look is spared.
    #[test]
    fn a_spared_look_makes_way_last() {
        let mut blocks = Blocks::new(1, 2);
        blocks.claim(0, 1);
        blocks.write(0, look(1, 10), 2);
        blocks.write(0, look(2, 20), 2);
        assert_eq!(
            blocks.write_sparing(0, look(3, 30), 2, |asset| asset == 1),
            Wrote::NewOverOldest
        );
        assert_eq!(assets(&blocks, 0), [(1, 10), (3, 30)]);
        blocks.write_sparing(0, look(4, 40), 2, |_| true);
        assert_eq!(assets(&blocks, 0), [(3, 30), (4, 40)]);
    }

    fn assets(blocks: &Blocks, b: usize) -> Vec<(u32, u32)> {
        blocks.looks(b).iter().map(|l| (l.asset, l.seen)).collect()
    }

    #[test]
    fn a_block_keeps_its_looks_sorted_and_the_fresher_look_wins() {
        let mut blocks = Blocks::new(2, 4);
        blocks.claim(1, 7);
        assert_eq!(blocks.write(1, look(5, 10), 4), Wrote::New);
        assert_eq!(blocks.write(1, look(2, 10), 4), Wrote::New);
        assert_eq!(blocks.write(1, look(9, 10), 4), Wrote::New);
        assert_eq!(assets(&blocks, 1), [(2, 10), (5, 10), (9, 10)]);
        assert_eq!(
            blocks.write(1, look(5, 4), 4),
            Wrote::Older,
            "an older look is not kept"
        );
        assert_eq!(blocks.write(1, look(5, 12), 4), Wrote::Again);
        assert_eq!(assets(&blocks, 1), [(2, 10), (5, 12), (9, 10)]);
        assert!(blocks.looks(0).is_empty(), "another block is untouched");
    }

    #[test]
    fn a_full_block_loses_its_own_oldest_look() {
        let mut blocks = Blocks::new(1, 3);
        blocks.claim(0, 1);
        blocks.write(0, look(1, 30), 3);
        blocks.write(0, look(2, 10), 3);
        blocks.write(0, look(3, 20), 3);
        assert_eq!(blocks.write(0, look(4, 40), 3), Wrote::NewOverOldest);
        assert_eq!(assets(&blocks, 0), [(1, 30), (3, 20), (4, 40)]);
        // A cap below the room is held too.
        assert_eq!(blocks.write(0, look(0, 50), 2), Wrote::NewOverOldest);
        assert_eq!(assets(&blocks, 0), [(0, 50), (1, 30), (4, 40)]);
        blocks.shrink_to(0, 2);
        assert_eq!(assets(&blocks, 0), [(0, 50), (4, 40)]);
    }

    #[test]
    fn a_struck_contact_comes_back_only_by_a_fresher_look() {
        let mut blocks = Blocks::new(1, 4);
        blocks.claim(0, 1);
        blocks.write(0, look(3, 10), 4);
        blocks.strike(0, struck_by(3, Strike::whole(20)));
        assert!(blocks.looks(0).is_empty());
        assert_eq!(blocks.struck_at(0, 3), Some(Strike::whole(20)));
        assert_eq!(
            blocks.write(0, look(3, 15), 4),
            Wrote::Struck,
            "a late report is no news"
        );
        assert_eq!(blocks.write(0, look(3, 20), 4), Wrote::Struck);
        assert_eq!(blocks.write(0, look(3, 21), 4), Wrote::New);
        assert_eq!(
            blocks.struck_at(0, 3),
            None,
            "the fresher look ends the strike"
        );
        // A look newer than the strike is not struck.
        blocks.strike(0, struck_by(3, Strike::whole(21)));
        assert_eq!(assets(&blocks, 0), [(3, 21)]);
    }

    #[test]
    fn a_block_kept_for_another_holder_starts_empty() {
        let mut blocks = Blocks::new(1, 4);
        blocks.claim(0, 1);
        blocks.write(0, look(3, 10), 4);
        blocks.claim(0, 1);
        assert_eq!(blocks.looks(0).len(), 1);
        blocks.claim(0, 2);
        assert!(blocks.is_empty_block(0));
        assert!(blocks.is_for(0, 2));
    }

    #[test]
    fn full_struck_rows_lose_their_oldest() {
        let mut blocks = Blocks::new(1, 2);
        blocks.claim(0, 1);
        blocks.strike(0, struck_by(5, Strike::whole(10)));
        blocks.strike(0, struck_by(1, Strike::whole(20)));
        blocks.strike(0, struck_by(3, Strike::whole(30)));
        let struck: Vec<(u32, u32)> = blocks
            .struck(0)
            .iter()
            .map(|r| (r.asset, r.strike.latest()))
            .collect();
        assert_eq!(struck, [(1, 20), (3, 30)]);
    }

    #[test]
    fn blocks_restore_what_they_wrote_and_refuse_a_ragged_file() {
        let mut blocks = Blocks::new(3, 4);
        blocks.claim(0, 4);
        blocks.write(0, look(1, 1), 4);
        blocks.claim(2, 6);
        blocks.write(2, look(8, 3), 4);
        blocks.strike(2, struck_by(9, Strike::whole(5)));
        let columns = blocks.columns();
        let mut other = Blocks::new(3, 4);
        assert_eq!(other.restore(&columns), Ok(()));
        assert_eq!(other, blocks);
        let mut ragged = columns.clone();
        if let Some(first) = ragged.looks.first_mut() {
            *first = 2;
        }
        assert_eq!(other.restore(&ragged), Err(BlocksRefused::Ragged));
        let mut over = columns;
        over.key.push(NO_KEY);
        over.looks.push(0);
        over.struck.push(0);
        over.key.push(NO_KEY);
        over.looks.push(0);
        over.struck.push(0);
        assert_eq!(
            other.restore(&over),
            Err(BlocksRefused::TooMany { blocks: 5, room: 3 })
        );
        assert_eq!(
            other, blocks,
            "a refused restore leaves the table as it was"
        );
    }
}
