// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! News a unit or a group carries beside its looks (M7's `sense1b3`;
//! `docs/design/sensing.md`, sections 6 and 7).
//!
//! A look says where another seat's thing is. Some of what a machine sees is
//! no look, and its seat knows it only once it is told: a hand at work at one
//! of the seat's Stakes, the place its cable was cut, a thing of its own
//! seen lost, and what only a voice on the air tells (M8's `voice2a`): who was hit,
//! whose target is gone, and that the Keybearer is hunted. Each is a [`News`], of one of
//! six closed kinds, written to the
//! holder of the sensor that saw it and moved as looks are (`World::learn`,
//! in `crates/sim/src/world/news.rs`): reported at a Stake, handed to a unit
//! as it leaves one, copied by a cut, merged by a join, read by a commander
//! that stands by, and gone with the unit or the group that held it.
//!
//! [`NewsBlocks`] keeps it: one block a holder, of a fixed room, sorted by
//! [`News::key`], so nothing grows inside a tick. **A unit and a group hold
//! `sensing.news_room` rows each**, and in a full block the oldest makes way
//! and is counted. **A seat keeps what it was told** in a block of its own,
//! with that room for each Stake it may hold: it is what says a second telling
//! is no news, and where the seat's crews know a cable to be cut.

use crate::encoding::Enc;
use crate::math::fixed::Fx;
use crate::picture::{BlocksRefused, Medium, NO_KEY};
use crate::reserved::Reserved;
use crate::tables::SeatId;

/// What a piece of news is about. Closed: a new kind is a new id at the end.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum NewsKind {
    /// An enemy commander at work on a tampering act at a Stake of the
    /// seat's.
    HandSeen,
    /// The place where a cable of the seat's is cut.
    CableCut,
    /// A thing of the seat's own, lost.
    Lost,
    /// A Stake or a unit of the seat's said that it was hit.
    UnderAttack,
    /// One said that the target of its attack is gone.
    TargetGone,
    /// One said that an armed enemy has the seat's Keybearer in range.
    Hunted,
}

impl NewsKind {
    /// Every kind, in ascending id order.
    pub const ALL: [NewsKind; 6] = [
        NewsKind::HandSeen,
        NewsKind::CableCut,
        NewsKind::Lost,
        NewsKind::UnderAttack,
        NewsKind::TargetGone,
        NewsKind::Hunted,
    ];

    /// The kind's id in the hash and the snapshot. Never reused.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            NewsKind::HandSeen => 1,
            NewsKind::CableCut => 2,
            NewsKind::Lost => 3,
            NewsKind::UnderAttack => 4,
            NewsKind::TargetGone => 5,
            NewsKind::Hunted => 6,
        }
    }

    /// The kind `id` names, or `None` for an id this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<NewsKind> {
        match id {
            1 => Some(NewsKind::HandSeen),
            2 => Some(NewsKind::CableCut),
            3 => Some(NewsKind::Lost),
            4 => Some(NewsKind::UnderAttack),
            5 => Some(NewsKind::TargetGone),
            6 => Some(NewsKind::Hunted),
            _ => None,
        }
    }

    /// Whether it is only ever said by radio. Every other kind is seen first.
    #[must_use]
    pub const fn is_only_said(self) -> bool {
        match self {
            NewsKind::UnderAttack | NewsKind::TargetGone | NewsKind::Hunted => true,
            NewsKind::HandSeen | NewsKind::CableCut | NewsKind::Lost => false,
        }
    }

    /// Whether it is of the Push it happened in, and nobody brings it into the next: the
    /// Lull told each seat all of it.
    #[must_use]
    pub const fn is_of_its_push(self) -> bool {
        matches!(self, NewsKind::Lost) || self.is_only_said()
    }
}

/// The bit of a hand's [`News::detail`] a group's row sets where its own Stake
/// was marked against for that hand: the mark's line says it, so telling the
/// row is telling nothing.
pub const HAND_MARKED: u32 = 1 << 8;

/// The actor of news that names none ([`News::actor`]).
pub const NO_ACTOR: u8 = u8::MAX;

/// One piece of news.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct News {
    /// What it is about.
    pub kind: NewsKind,
    /// The thing it is about, as [`crate::knowledge::AssetId::raw`]: the Stake
    /// a hand was at, the cable's near end, the thing lost, the Stake or unit hit, the
    /// target gone, or the Keybearer hunted.
    pub subject: u32,
    /// Whose commander the hand was, whose the hunter is, or [`NO_ACTOR`] for the other
    /// kinds.
    pub actor: u8,
    /// A hand: the machine it worked at, a
    /// [`crate::tables::StructureKind::id`], or 0 for the key-core, and in a
    /// group's row whether it was marked ([`HAND_MARKED`]). A cut: the
    /// cable's far end, as [`crate::knowledge::AssetId::raw`]. A loss: the lost
    /// thing's kind id in its own table, 0 for a Stake. Of the others, 0.
    pub detail: u32,
    /// Where it was.
    pub at: [Fx; 3],
    /// The tick it was last seen on.
    pub seen: u32,
    /// How it came.
    pub medium: Medium,
}

/// What makes two pieces of news one: the kind, the subject, the actor, and a
/// cable's far end.
pub type NewsKey = (NewsKind, u32, u8, u32);

impl News {
    /// What makes two pieces of news one ([`NewsKey`]).
    #[must_use]
    pub const fn key(&self) -> NewsKey {
        let far = match self.kind {
            NewsKind::CableCut => self.detail,
            NewsKind::HandSeen
            | NewsKind::Lost
            | NewsKind::UnderAttack
            | NewsKind::TargetGone
            | NewsKind::Hunted => 0,
        };
        (self.kind, self.subject, self.actor, far)
    }
}

/// What [`NewsBlocks::write`] did with a piece of news.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewsWrote {
    /// The holder knew nothing of it, or had only a report of it by radio.
    New,
    /// The holder knew nothing of it, and forgot its oldest news for it.
    NewOverOldest,
    /// The holder knew an older word of it, seen on the tick given.
    Fresher {
        /// The tick of the word it replaced.
        over: u32,
    },
    /// The holder knew it, seen as late or later, or this is a report of what it saw.
    Known,
    /// The block is full of newer news, so this one, the oldest, made way.
    Oldest,
    /// There is no such block, or it has no room at all.
    Refused,
}

impl NewsWrote {
    /// Whether a piece of news was forgotten for room.
    #[must_use]
    pub const fn dropped(self) -> bool {
        matches!(self, NewsWrote::NewOverOldest | NewsWrote::Oldest)
    }

    /// Whether the holder knew nothing of it, kept or not.
    #[must_use]
    pub const fn is_new(self) -> bool {
        matches!(
            self,
            NewsWrote::New | NewsWrote::NewOverOldest | NewsWrote::Oldest
        )
    }
}

/// Every block's rows as the snapshot carries them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct NewsColumns {
    /// Each block's key, or [`NO_KEY`].
    pub key: Vec<u32>,
    /// How many rows each block holds.
    pub len: Vec<u32>,
    /// Every row, block by block.
    pub rows: Vec<News>,
}

/// Fixed blocks of news (see the module docs): block `b` holds up to
/// [`NewsBlocks::room`] rows, sorted by [`News::key`]. Hashed and saved whole.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NewsBlocks {
    /// Rows a block holds at most.
    room: u32,
    /// Each block's key: the id of the holder it is kept for.
    key: Reserved<u32>,
    /// How many rows each block holds.
    len: Reserved<u32>,
    /// `room` rows a block, the first `len` of each in use.
    rows: Reserved<News>,
}

/// The rooms of the news tables ([`NewsTables::reserve`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NewsRooms {
    /// The seats of the match.
    pub seats: u32,
    /// The beacon table's rows.
    pub beacons: u32,
    /// The unit table's rows.
    pub units: u32,
    /// Rows a unit and a group keep: `sensing.news_room`.
    pub carried: u32,
    /// Rows a seat keeps: `carried` for each Stake it may hold.
    pub told: u32,
    /// Cables the match may name in all.
    pub cables: u32,
    /// Things of the seats' that may fall in one tick: every unit, structure
    /// and beacon.
    pub fallen: u32,
}

/// A thing of a seat's lost this tick, until the tick's end asks who saw it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Fallen {
    /// Whose it was.
    pub(crate) seat: SeatId,
    /// The news of it.
    pub(crate) news: News,
    /// Whether it fell in touch with its seat, which knows of it already.
    pub(crate) in_touch: bool,
}

/// A row a pass that re-forms the groups gathered ([`NewsTables::gather`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gathered {
    /// The holder it is for, as `World::regroup` packs one.
    pub(crate) to: u32,
    /// Whether the seat's own picture held it: a copy, of which nothing is lost
    /// or told.
    pub(crate) seats: bool,
    /// Whether it is of a hand at a Stake that was in the group it came from,
    /// which marked that Stake for it already.
    pub(crate) marked: bool,
    /// The news.
    pub(crate) news: News,
}

/// Every holder's news, and the scratch that moves it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NewsTables {
    /// The groups', a block a naming Stake's row.
    pub(crate) groups: NewsBlocks,
    /// The units', a block a unit row.
    pub(crate) units: NewsBlocks,
    /// What each seat was told, a block a seat.
    pub(crate) seats: NewsBlocks,
    /// Scratch, empty between ticks: the rows gathered for each holder a pass
    /// re-forms.
    pub(crate) gather: Reserved<Gathered>,
    /// Scratch: the rows one report or one hand-off moves.
    pub(crate) moved: Reserved<News>,
    /// Scratch: each cable found cut this tick, at its first gap.
    pub(crate) cut_now: Reserved<News>,
    /// Scratch: what fell this tick.
    pub(crate) fallen_now: Reserved<Fallen>,
}

impl NewsTables {
    /// Tables of `rooms`, every holder knowing nothing.
    #[must_use]
    pub fn new(rooms: NewsRooms) -> NewsTables {
        let mut tables = NewsTables {
            groups: NewsBlocks::new(0, rooms.carried),
            units: NewsBlocks::new(0, rooms.carried),
            seats: NewsBlocks::new(0, rooms.told),
            gather: Reserved::default(),
            moved: Reserved::default(),
            cut_now: Reserved::default(),
            fallen_now: Reserved::default(),
        };
        tables.reserve(rooms);
        tables
    }

    /// The rooms [`NewsTables::new`] gives, kept for what is held.
    pub fn reserve(&mut self, rooms: NewsRooms) {
        self.groups.reserve(rooms.beacons, rooms.carried);
        self.units.reserve(rooms.units, rooms.carried);
        self.seats.reserve(rooms.seats, rooms.told);
        let widest = rooms.told.max(rooms.carried);
        // As `Pictures::gather`: at most a beacon row's worth of whole blocks.
        self.gather.reserve_total(crate::math::index::row(
            rooms.beacons.saturating_mul(widest),
        ));
        self.moved.reserve_total(crate::math::index::row(widest));
        self.cut_now
            .reserve_total(crate::math::index::row(rooms.cables));
        self.fallen_now
            .reserve_total(crate::math::index::row(rooms.fallen));
    }

    /// The groups' news.
    #[must_use]
    pub const fn groups(&self) -> &NewsBlocks {
        &self.groups
    }

    /// The units' news.
    #[must_use]
    pub const fn units(&self) -> &NewsBlocks {
        &self.units
    }

    /// What each seat was told.
    #[must_use]
    pub const fn seats(&self) -> &NewsBlocks {
        &self.seats
    }

    /// Restore every block from a snapshot's columns.
    ///
    /// # Errors
    ///
    /// The kind of block refused, by its column name, and why.
    pub fn restore(
        &mut self,
        groups: &NewsColumns,
        units: &NewsColumns,
        seats: &NewsColumns,
    ) -> Result<(), (&'static str, BlocksRefused)> {
        self.groups
            .restore(groups)
            .map_err(|why| ("news_groups", why))?;
        self.units
            .restore(units)
            .map_err(|why| ("news_units", why))?;
        self.seats.restore(seats).map_err(|why| ("news_seats", why))
    }

    /// The three hash blocks, each nothing while it is empty.
    pub fn encode(&self, enc: &mut Enc) {
        self.groups.encode(enc, NewsBlocks::GROUP_HASH_TAG);
        self.units.encode(enc, NewsBlocks::UNIT_HASH_TAG);
        self.seats.encode(enc, NewsBlocks::SEAT_HASH_TAG);
    }

    /// Tables with no block, that allocate nothing: what a pass leaves behind
    /// while it holds the tables themselves.
    pub(crate) fn none() -> NewsTables {
        NewsTables::new(NewsRooms {
            seats: 0,
            beacons: 0,
            units: 0,
            carried: 0,
            told: 0,
            cables: 0,
            fallen: 0,
        })
    }

    /// Drop every row `stale` names, whoever holds it.
    pub(crate) fn forget(&mut self, mut stale: impl FnMut(&News) -> bool) {
        self.rewrite(|news| (!stale(news)).then_some(*news));
    }

    /// Put what `now` answers in place of every row, whoever holds it: the row
    /// is dropped for `None`, and stays as it is for an answer about anything
    /// else.
    pub(crate) fn rewrite(&mut self, mut now: impl FnMut(&News) -> Option<News>) {
        for blocks in [&mut self.groups, &mut self.units, &mut self.seats] {
            blocks.rewrite(&mut now);
        }
    }

    /// Whether anyone holds a row of `kind`.
    #[must_use]
    pub(crate) fn holds_any(&self, kind: NewsKind) -> bool {
        [&self.groups, &self.units, &self.seats]
            .iter()
            .any(|blocks| blocks.holds_any(kind))
    }
}

/// An unused row, filling a block's room past its length. Never read.
const BLANK: News = News {
    kind: NewsKind::HandSeen,
    subject: 0,
    actor: NO_ACTOR,
    detail: 0,
    at: [Fx::ZERO; 3],
    seen: 0,
    medium: Medium::Told,
};

impl NewsBlocks {
    /// The hash tags of the three kinds of block, after the fallen Stakes' 33
    /// ([`crate::reports::FallenStakes::HASH_TAG`]).
    pub const GROUP_HASH_TAG: u8 = 34;
    /// See [`NewsBlocks::GROUP_HASH_TAG`].
    pub const UNIT_HASH_TAG: u8 = 35;
    /// See [`NewsBlocks::GROUP_HASH_TAG`].
    pub const SEAT_HASH_TAG: u8 = 36;

    /// `blocks` blocks of `room` rows each, every one kept for nobody.
    #[must_use]
    pub fn new(blocks: u32, room: u32) -> NewsBlocks {
        let mut table = NewsBlocks {
            room,
            key: Reserved::default(),
            len: Reserved::default(),
            rows: Reserved::default(),
        };
        table.reserve(blocks, room);
        table
    }

    /// Room for `blocks` blocks of `room` rows, keeping what the blocks that
    /// stay hold. What the world's one statement of its tables' rooms calls at
    /// construction and at a restore.
    pub fn reserve(&mut self, blocks: u32, room: u32) {
        let n = crate::math::index::row(blocks);
        let rows = crate::math::index::row(blocks.saturating_mul(room));
        if room != self.room {
            // A new room re-lays every block: none is kept.
            self.key.clear();
            self.len.clear();
            self.rows.clear();
            self.room = room;
        }
        self.key.reserve_total(n);
        self.len.reserve_total(n);
        self.rows.reserve_total(rows);
        self.key.resize(n, NO_KEY);
        self.len.resize(n, 0);
        self.rows.resize(rows, BLANK);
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

    /// Empty block `b` and keep it for `key`.
    pub fn reset(&mut self, b: usize, key: u32) {
        if let (Some(k), Some(n)) = (self.key.get_mut(b), self.len.get_mut(b)) {
            *k = key;
            *n = 0;
        }
    }

    /// Keep block `b` for `key`, emptying it first if it was kept for anyone
    /// else.
    pub fn claim(&mut self, b: usize, key: u32) {
        if self.key(b) != Some(key) {
            self.reset(b, key);
        }
    }

    /// Where block `b`'s rows start in the row column.
    fn start(&self, b: usize) -> Option<usize> {
        let room = crate::math::index::row(self.room);
        let start = b.checked_mul(room)?;
        (start.checked_add(room)? <= self.rows.len()).then_some(start)
    }

    /// Block `b`'s rows, ascending by [`News::key`]: empty for a block past the
    /// table.
    #[must_use]
    pub fn rows(&self, b: usize) -> &[News] {
        let (Some(start), Some(len)) = (self.start(b), self.len.get(b)) else {
            return &[];
        };
        let end = start.saturating_add(crate::math::index::row(*len));
        // E7: cannot miss: every block's span lies inside its column, laid whole at `reserve`; a block past the table holds nothing
        self.rows.get(start..end).unwrap_or(&[])
    }

    /// The row block `b` holds of `key`.
    #[must_use]
    pub fn of(&self, b: usize, key: NewsKey) -> Option<News> {
        let rows = self.rows(b);
        rows.binary_search_by_key(&key, News::key)
            .ok()
            .and_then(|at| rows.get(at).copied())
    }

    /// Write `news` into block `b`. A word that came by no radio stands over one that did,
    /// whatever their ticks, and is new to who had only the report; of two alike in that the
    /// word seen last is kept. In a full block the oldest of its rows and `news` makes way,
    /// ties to the lowest [`News::key`]. So the order news is written in changes nothing,
    /// but in a full block where a report gives way to an older word seen.
    pub fn write(&mut self, b: usize, news: News) -> NewsWrote {
        let (Some(start), Some(len)) = (self.start(b), self.len.get(b).copied()) else {
            return NewsWrote::Refused;
        };
        if self.room == 0 {
            return NewsWrote::Refused;
        }
        let key = news.key();
        let held = self.rows(b).binary_search_by_key(&key, News::key);
        if let Ok(at) = held {
            let Some(row) = self.rows.get_mut(start.saturating_add(at)) else {
                return NewsWrote::Refused;
            };
            if news.medium < row.medium {
                *row = news;
                return NewsWrote::New;
            }
            if news.medium > row.medium || row.seen >= news.seen {
                return NewsWrote::Known;
            }
            let over = row.seen;
            *row = news;
            return NewsWrote::Fresher { over };
        }
        let mut wrote = NewsWrote::New;
        if len >= self.room {
            let oldest = self
                .rows(b)
                .iter()
                .enumerate()
                // item 62: the key ends in `News::key`, unique within a block.
                .min_by_key(|(_, row)| (row.seen, row.key()))
                .map(|(at, row)| (at, (row.seen, row.key())));
            match oldest {
                Some((at, age)) if age < (news.seen, key) => {
                    self.remove(b, at);
                    wrote = NewsWrote::NewOverOldest;
                }
                _ => return NewsWrote::Oldest,
            }
        }
        let rows = self.rows(b);
        let at = rows.partition_point(|row| row.key() < key);
        let end = start.saturating_add(rows.len()).saturating_add(1);
        if let Some(tail) = self.rows.get_mut(start.saturating_add(at)..end) {
            tail.rotate_right(1);
            if let Some(slot) = tail.first_mut() {
                *slot = news;
            }
        }
        if let Some(n) = self.len.get_mut(b) {
            *n = n.saturating_add(1);
        }
        wrote
    }

    /// Take the row at place `at` out of block `b`.
    fn remove(&mut self, b: usize, at: usize) {
        let Some(start) = self.start(b) else {
            return;
        };
        let end = start.saturating_add(self.rows(b).len());
        if let Some(tail) = self.rows.get_mut(start.saturating_add(at)..end)
            && !tail.is_empty()
        {
            tail.rotate_left(1);
            if let Some(n) = self.len.get_mut(b) {
                *n = n.saturating_sub(1);
            }
        }
    }

    /// Put what `now` answers in place of every row, in every block, keeping
    /// their order: a row is dropped for `None`, and stays as it is for an
    /// answer of another [`News::key`].
    pub fn rewrite(&mut self, mut now: impl FnMut(&News) -> Option<News>) {
        for b in 0..self.blocks() {
            let mut at: usize = 0;
            while let Some(row) = self.rows(b).get(at).copied() {
                let Some(new) = now(&row) else {
                    self.remove(b, at);
                    continue;
                };
                let slot = self
                    .start(b)
                    .and_then(|start| self.rows.get_mut(start.checked_add(at)?));
                if let Some(slot) = slot
                    && new.key() == row.key()
                {
                    *slot = new;
                }
                at = at.saturating_add(1);
            }
        }
    }

    /// Whether any block holds a row of `kind`.
    #[must_use]
    pub fn holds_any(&self, kind: NewsKind) -> bool {
        (0..self.blocks()).any(|b| self.rows(b).iter().any(|row| row.kind == kind))
    }

    /// The hash block for these blocks under `tag`: nothing while every block
    /// is empty, and otherwise the tag, how many hold anything, and for each in
    /// block order its index, its key and its rows.
    pub fn encode(&self, enc: &mut Enc, tag: u8) {
        let held = (0..self.blocks())
            .filter(|b| !self.rows(*b).is_empty())
            .count();
        if held == 0 {
            return;
        }
        enc.u8(tag);
        // E7: cannot miss: a count of blocks, which the table holds in a `u32` (`reserve`)
        enc.len(u32::try_from(held).unwrap_or(u32::MAX));
        for b in 0..self.blocks() {
            let rows = self.rows(b);
            if rows.is_empty() {
                continue;
            }
            // E7: cannot miss: a block index, which the table holds in a `u32` (`reserve`)
            enc.u32(u32::try_from(b).unwrap_or(u32::MAX));
            enc.u32(self.key(b).unwrap_or(NO_KEY));
            // E7: cannot miss: a block holds at most its `u32` room
            enc.len(u32::try_from(rows.len()).unwrap_or(u32::MAX));
            for row in rows {
                enc.u8(row.kind.id() | row.medium.bit(0x80));
                enc.u32(row.subject);
                enc.u8(row.actor);
                enc.u32(row.detail);
                for axis in row.at {
                    enc.i32(axis.raw());
                }
                enc.u32(row.seen);
            }
        }
    }

    /// Every block as the snapshot carries it, up to the last that holds
    /// anything, so a save does not depend on how many the world was built
    /// with.
    #[must_use]
    pub fn columns(&self) -> NewsColumns {
        let mut columns = NewsColumns::default();
        let last = (0..self.blocks())
            .rev()
            .find(|b| !self.rows(*b).is_empty())
            .map_or(0, |b| b.saturating_add(1));
        for b in 0..last {
            let rows = self.rows(b);
            let key = if rows.is_empty() { None } else { self.key(b) };
            // E7: rule: a block that holds nothing is saved as kept for nobody: whom it was kept for says nothing
            columns.key.push(key.unwrap_or(NO_KEY));
            // E7: cannot miss: a block holds at most its `u32` room
            let len = u32::try_from(rows.len()).unwrap_or(u32::MAX);
            columns.len.push(len);
            columns.rows.extend_from_slice(rows);
        }
        columns
    }

    /// Replace every block from a snapshot's columns, keeping the table's
    /// blocks and room. A block the columns leave out is kept for nobody.
    ///
    /// # Errors
    ///
    /// [`BlocksRefused`], and the table is as it was: a column that is not the
    /// length its counts give, rows not strictly ascending by [`News::key`], or
    /// rows in a block kept for nobody ([`BlocksRefused::Ragged`]); more blocks
    /// than the table's; or a block past its room.
    pub fn restore(&mut self, columns: &NewsColumns) -> Result<(), BlocksRefused> {
        let given = columns.key.len();
        if columns.len.len() != given {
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
        let mut at: usize = 0;
        for (b, (key, len)) in columns.key.iter().zip(&columns.len).enumerate() {
            if *len > self.room {
                return Err(BlocksRefused::OverRoom {
                    // E7: cannot miss: a block index, which the table holds in a `u32` (`reserve`)
                    block: u32::try_from(b).unwrap_or(u32::MAX),
                    rows: *len,
                    room: self.room,
                });
            }
            let end = at.saturating_add(crate::math::index::row(*len));
            let rows = columns.rows.get(at..end).ok_or(BlocksRefused::Ragged)?;
            let ragged = rows.windows(2).any(|pair| match pair {
                [a, b] => a.key() >= b.key(),
                _ => false,
            });
            if ragged || (*key == NO_KEY && !rows.is_empty()) {
                return Err(BlocksRefused::Ragged);
            }
            at = end;
        }
        if at != columns.rows.len() {
            return Err(BlocksRefused::Ragged);
        }
        for b in 0..self.blocks() {
            self.reset(b, NO_KEY);
        }
        let mut at: usize = 0;
        for (b, (key, len)) in columns.key.iter().zip(&columns.len).enumerate() {
            self.reset(b, *key);
            let end = at.saturating_add(crate::math::index::row(*len));
            for row in columns.rows.get(at..end).into_iter().flatten() {
                self.write(b, *row);
            }
            at = end;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{NO_ACTOR, News, NewsBlocks, NewsKind, NewsWrote};
    use crate::math::fixed::Fx;
    use crate::picture::{BlocksRefused, Medium, NO_KEY};

    fn lost(subject: u32, seen: u32) -> News {
        News {
            kind: NewsKind::Lost,
            subject,
            actor: NO_ACTOR,
            detail: 2,
            at: [Fx::ZERO; 3],
            seen,
            medium: Medium::Told,
        }
    }

    #[test]
    fn the_oldest_makes_way_whatever_order_news_comes_in() {
        let orders = [
            [1_u32, 2, 3],
            [1, 3, 2],
            [2, 1, 3],
            [2, 3, 1],
            [3, 1, 2],
            [3, 2, 1],
        ];
        for order in orders {
            let mut blocks = NewsBlocks::new(1, 2);
            blocks.claim(0, 7);
            let dropped = order
                .iter()
                .filter(|n| blocks.write(0, lost(10 - **n, **n)).dropped())
                .count();
            assert_eq!(dropped, 1, "one of three makes way in a room of two");
            assert_eq!(blocks.rows(0), [lost(7, 3), lost(8, 2)], "order {order:?}");
        }
    }

    #[test]
    fn a_later_word_replaces_an_older_one_and_not_the_other_way() {
        let mut blocks = NewsBlocks::new(1, 2);
        blocks.claim(0, 7);
        assert_eq!(blocks.write(0, lost(1, 5)), NewsWrote::New);
        assert_eq!(blocks.write(0, lost(1, 4)), NewsWrote::Known);
        assert_eq!(blocks.write(0, lost(1, 9)), NewsWrote::Fresher { over: 5 });
        assert_eq!(blocks.rows(0), [lost(1, 9)]);
        assert_eq!(blocks.write(1, lost(1, 9)), NewsWrote::Refused);
    }

    /// What was seen stands over a report of it whichever was seen later, and is news to
    /// whoever had only the report.
    #[test]
    fn a_word_seen_stands_over_a_report_whatever_their_ticks() {
        let report = |seen| News {
            medium: Medium::Radio,
            ..lost(1, seen)
        };
        for seen in [4, 5, 6] {
            let mut blocks = NewsBlocks::new(1, 2);
            blocks.claim(0, 7);
            assert_eq!(blocks.write(0, report(5)), NewsWrote::New);
            assert_eq!(blocks.write(0, lost(1, seen)), NewsWrote::New, "{seen}");
            assert_eq!(blocks.rows(0), [lost(1, seen)]);
            for later in [seen, 9] {
                assert_eq!(blocks.write(0, report(later)), NewsWrote::Known);
                assert_eq!(blocks.rows(0), [lost(1, seen)]);
            }
        }
    }

    #[test]
    fn a_restore_refuses_what_no_block_holds() {
        let mut from = NewsBlocks::new(2, 2);
        from.claim(1, 7);
        from.write(1, lost(1, 5));
        from.write(1, lost(2, 5));
        let good = from.columns();
        let mut to = NewsBlocks::new(2, 2);
        assert_eq!(to.restore(&good), Ok(()));
        assert_eq!(to.rows(1), from.rows(1));

        let mut ragged = good.clone();
        ragged.rows.reverse();
        assert_eq!(to.restore(&ragged), Err(BlocksRefused::Ragged));
        let mut short = good.clone();
        short.rows.pop();
        assert_eq!(to.restore(&short), Err(BlocksRefused::Ragged));
        let mut nobody = good.clone();
        nobody.key = vec![NO_KEY; 2];
        assert_eq!(to.restore(&nobody), Err(BlocksRefused::Ragged));
        let mut over = good.clone();
        over.len = vec![0, 3];
        assert!(matches!(
            to.restore(&over),
            Err(BlocksRefused::OverRoom { .. })
        ));
        let mut many = good;
        many.key.push(8);
        many.len.push(0);
        assert!(matches!(
            to.restore(&many),
            Err(BlocksRefused::TooMany { .. })
        ));
        assert_eq!(to.rows(1), from.rows(1), "a refused restore writes nothing");
    }
}
