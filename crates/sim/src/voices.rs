// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The voices on the air, and what is kept to hear, drop and count them
//! (`docs/design/m8-plan-voices.md`, section 2; M8's `voice2a`).
//!
//! * **The board**: every call of the last beat that somebody has still to be asked
//!   about ([`Voice`]).
//! * **The listeners**: how far along the board each Stake and each unit has come
//!   ([`Listener`]).
//! * **Since when** each set has had something to say, when each unit last left a Stake,
//!   and which target each was told is gone ([`Gone`]).
//! * **The air page**: the calls waiting to be counted ([`Waiting`]) and what was counted
//!   ([`AirCount`]), a Stake with its units.
//! * **The call log** ([`Logged`]): each seat's own calls of the Push.
//!
//! What was heard is in [`crate::ears`], beside gunfire. The passes are `World`'s
//! (`crates/sim/src/world/voices.rs`).
//!
//! # Who spoke
//!
//! A voice holds who made it. [`Voice::sender`] is who truly did: it is hashed and saved,
//! nothing outside this crate can read it, and no rule does. [`Voice::claimed`] is who it
//! says it is. In M8 they are always one, and a save where they differ is refused.

use serde::{Deserialize, Serialize};

use crate::air::{Loudness, Patch, Square};
use crate::ears::SoundKind;
use crate::encoding::{Enc, StreamingDigest};
use crate::knowledge::{AssetId, AssetKind};
use crate::math::fixed::Fx;
use crate::math::index::count;
use crate::news::{NO_ACTOR, News, NewsKind};
use crate::picture::{Look, Medium, Word};
use crate::reserved::Reserved;
use crate::say::What;
use crate::sight::line::End;
use crate::tables::{BeaconId, BeaconTable, UnitTable};
use crate::voice::{Beat, BeatTicks, PageLength};

/// How many voices a seat may put on the board on one tick: its call and, from `voice5`,
/// a tag's murmur.
pub const VOICES_A_TICK: u32 = 2;

/// The most items a call carries ([`crate::radio::KINDS`]).
pub const ITEM_ROOM: usize = crate::math::index::row(crate::radio::KINDS);

/// Some beacon rows, a bit each, as [`crate::on_the_air`] has them.
pub(crate) type Marks = u128;

/// `row`'s bit of [`Marks`]. A row past the bits has none.
pub(crate) fn mark_of(row: usize) -> Marks {
    // E7: cannot miss: a beacon row, and under 128 (`on_the_air`'s `every_beacon_row_has_a_bit`)
    1_u128.checked_shl(count(row)).unwrap_or(0)
}

/// A digest taken a value at a time, which allocates nothing: of a tick's calls there are
/// few, and the row that holds one is hashed every tick.
pub(crate) struct Sum(StreamingDigest);

impl Sum {
    pub(crate) fn new() -> Sum {
        Sum(StreamingDigest::new())
    }

    pub(crate) fn finish(&self) -> u64 {
        self.0.finish()
    }

    fn u8(&mut self, value: u8) {
        self.0.update(&[value]);
    }

    fn u16(&mut self, value: u16) {
        self.0.update(&value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.0.update(&value.to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.0.update(&value.to_le_bytes());
    }
}

/// A set, by its seat and what carries it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Speaker {
    /// Whose it is.
    pub seat: u8,
    /// The Stake or the unit, as [`AssetId::raw`].
    pub asset: u32,
}

/// One thing a call tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Item {
    /// Which news.
    pub what: What,
    /// What it is about, as [`AssetId::raw`]: the enemy seen, the Stake or unit hit, the
    /// cable's near end, the target, or the Keybearer.
    pub subject: u32,
    /// Whose the enemy is, or whose machine hunts; [`crate::news::NO_ACTOR`] for the
    /// others.
    pub whose: u8,
    /// An enemy's [`crate::knowledge::AssetKind::id`], and 0 for the others.
    pub kind: u8,
    /// What an enemy was seen as ([`Look::blueprint`]), and 0 for the others.
    pub blueprint: u8,
    /// A cable's far end ([`News::detail`]), and 0 for the others.
    pub detail: u32,
    /// Where it was.
    pub at: [Fx; 3],
    /// The tick it was seen on.
    pub seen: u32,
}

impl Item {
    /// The item that tells of `look`.
    #[must_use]
    pub const fn of_look(look: &Look) -> Item {
        Item {
            what: What::EnemyNear,
            subject: look.asset,
            whose: look.owner,
            kind: look.kind,
            blueprint: look.blueprint,
            detail: 0,
            at: look.at,
            seen: look.seen,
        }
    }

    /// The item that tells `news` under the name `what`.
    #[must_use]
    pub const fn of_news(what: What, news: &News) -> Item {
        Item {
            what,
            subject: news.subject,
            whose: news.actor,
            kind: 0,
            blueprint: 0,
            detail: news.detail,
            at: news.at,
            seen: news.seen,
        }
    }

    /// The look it brings whoever takes it on `now`: unconfirmed, whoever said it.
    #[must_use]
    pub fn look(&self, now: u32) -> Option<Look> {
        (self.what == What::EnemyNear).then_some(Look {
            asset: self.subject,
            owner: self.whose,
            kind: self.kind,
            blueprint: self.blueprint,
            at: self.at,
            seen: self.seen,
            told: now,
            word: Word::Unconfirmed {
                trusted: None,
                medium: Medium::Radio,
            },
        })
    }

    /// The news it brings whoever takes it.
    #[must_use]
    pub const fn news(&self) -> Option<News> {
        let kind = match self.what {
            What::EnemyNear => return None,
            What::UnderAttack => NewsKind::UnderAttack,
            What::CableCut => NewsKind::CableCut,
            What::TargetGone => NewsKind::TargetGone,
            What::CommanderHunted => NewsKind::Hunted,
        };
        Some(News {
            kind,
            subject: self.subject,
            actor: self.whose,
            detail: self.detail,
            at: self.at,
            seen: self.seen,
            medium: Medium::Radio,
        })
    }

    const fn row(&self) -> ItemRow {
        let [x, y, z] = self.at;
        (
            self.what.id(),
            self.subject,
            [self.whose, self.kind, self.blueprint],
            self.detail,
            [x.raw(), y.raw(), z.raw()],
            self.seen,
        )
    }

    /// What `row` says of something seen by `tick`, said by a set of `seat`'s in a match of
    /// `seats`, or `None` where no set says that. Whoever takes it in keeps it as a look or
    /// as news, so it is held to what a save of either is.
    fn read(
        (what, subject, [whose, kind, blueprint], detail, at, seen): ItemRow,
        (tick, seat, seats): (u32, u8, u32),
        holders: VoiceHolders<'_>,
    ) -> Option<Item> {
        let what = What::from_id(what)?;
        let asset = AssetId::new(subject).tag();
        let at = at.map(Fx::from_raw);
        let an_enemy = whose != seat && u32::from(whose) < seats;
        let fits = match what {
            What::EnemyNear => {
                an_enemy
                    && detail == 0
                    && crate::snapshot::names_its_kind(blueprint, kind)
                    && tag_of_a_look(kind) == Some(asset)
            }
            What::CableCut => {
                let ends = [asset, AssetId::new(detail).tag()];
                whose == NO_ACTOR && (kind, blueprint) == (0, 0) && ends == [AssetId::TAG_BEACON; 2]
            }
            What::UnderAttack => {
                let hit = matches!(asset, AssetId::TAG_BEACON | AssetId::TAG_UNIT);
                whose == NO_ACTOR && (kind, blueprint, detail) == (0, 0, 0) && hit
            }
            What::TargetGone => {
                let is_a_stake = asset == AssetId::TAG_BEACON;
                whose == NO_ACTOR && (kind, blueprint, detail) == (0, 0, 0) && is_a_stake
            }
            What::CommanderHunted => {
                let is_a_unit = asset == AssetId::TAG_UNIT;
                an_enemy && (kind, blueprint, detail) == (0, 0, 0) && is_a_unit
            }
        };
        (fits && seen <= tick && holders.square(at).is_some()).then_some(Item {
            what,
            subject,
            whose,
            kind,
            blueprint,
            detail,
            at,
            seen,
        })
    }

    fn encode(&self, sum: &mut Sum) {
        let (what, subject, bytes, detail, at, seen) = self.row();
        sum.u8(what);
        sum.u32(subject);
        for byte in bytes {
            sum.u8(byte);
        }
        sum.u32(detail);
        for side in at {
            sum.i32(side);
        }
        sum.u32(seen);
    }
}

/// The tag of the asset a look of `kind` ([`AssetKind::id`]) is of, where a sensor notes
/// such a thing.
fn tag_of_a_look(kind: u8) -> Option<u8> {
    match AssetKind::from_id(kind)? {
        AssetKind::Commander | AssetKind::Unit => Some(AssetId::TAG_UNIT),
        AssetKind::Beacon => Some(AssetId::TAG_BEACON),
        AssetKind::Structure => Some(AssetId::TAG_STRUCTURE),
        AssetKind::Unknown | AssetKind::Wreck => None,
    }
}

/// Whether a set of `kind` is one `who` carries: a Stake's or a unit's.
fn carries(who: Speaker, kind: SoundKind) -> bool {
    let tag = if kind == SoundKind::Stake {
        AssetId::TAG_BEACON
    } else {
        AssetId::TAG_UNIT
    };
    AssetId::new(who.asset).tag() == tag
}

/// What a call carries, first first, with no gap before the last.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Items {
    items: [Option<Item>; ITEM_ROOM],
}

impl Items {
    /// The items, in order.
    pub fn iter(&self) -> impl Iterator<Item = &Item> + '_ {
        self.items.iter().flatten()
    }

    /// How many.
    #[must_use]
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    /// Whether there is none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        matches!(self.items, [None, ..])
    }

    /// `item` at the end. `false` where there is no room for it.
    pub(crate) fn push(&mut self, item: Item) -> bool {
        match self.items.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => {
                *slot = Some(item);
                true
            }
            None => false,
        }
    }

    /// `item` among those from place `from` on, the freshest first: where there is none
    /// left of `room`, the stalest makes way. Two of one tick go by what they are of.
    pub(crate) fn push_by_age(&mut self, from: usize, room: usize, item: Item) {
        let rank = |item: &Item| (core::cmp::Reverse(item.seen), item.subject, item.detail);
        let held = self.len().min(room);
        let Some(theirs) = self.items.get(from..held) else {
            return;
        };
        let place = theirs
            .iter()
            .flatten()
            .take_while(|held| rank(held) < rank(&item))
            .count();
        let at = from.saturating_add(place);
        let end = held.saturating_add(1).min(room);
        if let Some(tail) = self.items.get_mut(at..end)
            && !tail.is_empty()
        {
            tail.rotate_right(1);
            if let Some(slot) = tail.first_mut() {
                *slot = Some(item);
            }
        }
    }

    pub(crate) fn encode(&self, sum: &mut Sum) {
        sum.u32(count(self.len()));
        for item in self.iter() {
            item.encode(sum);
        }
    }
}

/// One call, as it was made.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Voice {
    /// Its hidden number: from the counter the noises' come from, so none is of both, and
    /// given in the order [`Voice::order`] sets.
    pub(crate) number: u32,
    /// The tick it was made on.
    pub(crate) tick: u32,
    /// Who truly made it. No rule reads it.
    sender: Speaker,
    /// Who it says made it.
    pub(crate) claimed: Speaker,
    /// The kind of set that truly made it.
    pub(crate) made_by: SoundKind,
    /// The kind of set it says it is.
    pub(crate) sounds_like: SoundKind,
    /// The page it was made on: the Stake's whose it is, which press, and its length.
    pub(crate) page: (BeaconId, u32, PageLength),
    /// The square it was made in.
    pub(crate) square: Square,
    /// The exact place.
    pub(crate) place: [Fx; 3],
    /// The set itself, which is heard from a little over its place.
    pub(crate) from: End,
    /// How loud. Every set that speaks in this build does so through a plain one
    /// ([`crate::air::Aerial::SET`]).
    pub(crate) loudness: Loudness,
    /// What it tells.
    pub(crate) items: Items,
    /// The Stakes that know it for their own side's.
    pub(crate) known: Marks,
    /// The seats that were told by an event where it came from, a bit each.
    pub(crate) said: u64,
    /// Of all the above but the last two, which alone change: so a tick hashes a row in
    /// three words. Derived.
    digest: u64,
}

impl core::fmt::Debug for Voice {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Voice")
            .field("tick", &self.tick)
            .finish_non_exhaustive()
    }
}

impl Voice {
    /// The voice with its digest taken.
    fn sealed(mut self) -> Voice {
        let mut sum = Sum::new();
        self.encode(&mut sum);
        self.digest = sum.finish();
        self
    }

    fn encode(&self, sum: &mut Sum) {
        sum.u32(self.number);
        sum.u32(self.tick);
        for who in [self.sender, self.claimed] {
            sum.u8(who.seat);
            sum.u32(who.asset);
        }
        sum.u8(self.made_by.id());
        sum.u8(self.sounds_like.id());
        sum.u32(self.page.0.raw());
        sum.u32(self.page.1);
        sum.u8(self.page.2.beats());
        sum.u8(self.square.raw());
        for side in self.place {
            sum.i32(side.raw());
        }
        for side in [self.from.x, self.from.y, self.from.height] {
            sum.i32(i32::from(side));
        }
        sum.u16(self.loudness.voxels());
        self.items.encode(sum);
    }
}

/// How far along the board a listener has come.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Listener {
    /// The tick its last turn was done on: it was asked of every voice up to it.
    pub through: u32,
    /// The number of the last voice it was asked of since.
    pub past: Option<u32>,
}

impl Listener {
    /// The tick its next turn comes on, or came on if it still waits: the first after
    /// [`Listener::through`] that is `turn` ticks into a round.
    #[must_use]
    pub const fn due(self, turn: u32) -> u32 {
        let into = self.through % crate::ears::ROUND_TICKS;
        let round = self.through.saturating_sub(into).saturating_add(turn);
        if round > self.through {
            round
        } else {
            round.saturating_add(crate::ears::ROUND_TICKS)
        }
    }
}

/// A call waiting to be counted for the air page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Waiting {
    /// Whose.
    pub seat: u8,
    /// When it was made. A seat makes one a tick.
    pub tick: u32,
    /// The Stake whose page it was made on.
    pub stake: BeaconId,
    /// The set it was made by, as a line starts from it.
    pub from: End,
    /// How loud.
    pub loudness: Loudness,
    /// The last enemy Mast asked about, by its asset id, and 0 before the first.
    pub after: u32,
}

/// What a seat may know of how a Stake and its units used the air this Push.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AirCount {
    /// Whose Stake.
    pub seat: u8,
    /// The Stake whose page they spoke on.
    pub stake: BeaconId,
    /// The calls they made.
    pub calls: u32,
    /// The beats they made them on.
    pub beats: u32,
    /// The calls an enemy Mast the seat knew of could hear, at least faintly.
    pub carried: u32,
    /// The calls that were never counted so.
    pub uncounted: u32,
    /// The beat of the last call, in the match.
    last_beat: u32,
}

/// A target a raider saw is gone: kept until its set or its Stake's has said so.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gone {
    /// The target, as [`AssetId::raw`].
    pub(crate) asset: u32,
    /// Where it was.
    pub(crate) at: [Fx; 3],
    /// When it was seen to be gone.
    pub(crate) seen: u32,
    /// When whoever holds this was told.
    pub(crate) told: u32,
}

/// One of a seat's own calls of the Push.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Logged {
    /// Whose.
    pub seat: u8,
    /// When it was made.
    pub tick: u32,
    /// Who it says made it.
    pub claimed: Speaker,
    /// Who truly did. No rule reads it.
    sender: Speaker,
    /// The kind of set that truly did.
    pub(crate) made_by: SoundKind,
    /// Where from.
    pub place: [Fx; 3],
    /// How loud.
    pub loudness: Loudness,
    /// When its seat was told of it, and where home heard it from if it took the call by
    /// radio.
    pub told: Option<(u32, Option<Patch>)>,
}

impl core::fmt::Debug for Logged {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Logged")
            .field("seat", &self.seat)
            .field("tick", &self.tick)
            .field("claimed", &self.claimed)
            .field("place", &self.place)
            .field("told", &self.told)
            .finish_non_exhaustive()
    }
}

/// The rooms of [`Voices`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VoiceRooms {
    /// The seats of the match.
    pub seats: u32,
    /// The beacon table's rows.
    pub beacons: u32,
    /// The unit table's rows.
    pub units: u32,
    /// How many Stakes a seat may hold.
    pub of_a_seat: u32,
    /// The ticks of a beat.
    pub beat: BeatTicks,
    /// Rows a seat's call log keeps: `radio.call_log_room`.
    pub log: u32,
}

/// The rows of `rows`, sorted by seat, that are `seat`'s.
fn span_of<T>(rows: &[T], seat: u8, of: impl Fn(&T) -> u8) -> core::ops::Range<usize> {
    let start = rows.partition_point(|row| of(row) < seat);
    let end = rows.partition_point(|row| of(row) <= seat);
    start..end
}

/// Everything kept of the voices on the air.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Voices {
    /// The voices, ascending by tick and by number.
    pub(crate) board: Reserved<Voice>,
    /// How far each Stake's set has come, by beacon row.
    pub(crate) stakes: Reserved<Listener>,
    /// How far each unit's has, by unit row.
    pub(crate) units: Reserved<Listener>,
    /// Since when each Stake's set has had something to say.
    pub(crate) stake_since: Reserved<Option<u32>>,
    /// Since when each unit's has.
    pub(crate) unit_since: Reserved<Option<u32>>,
    /// The tick each unit last left a Stake on, and 0 for one that has left none since a
    /// key was first pressed: till then it knew what the Stake did.
    pub(crate) parted: Reserved<u32>,
    /// The target each Stake was last told is gone, by beacon row.
    pub(crate) stake_gone: Reserved<Option<Gone>>,
    /// The one each unit in the field saw go, by unit row.
    pub(crate) unit_gone: Reserved<Option<Gone>>,
    /// The calls waiting to be counted, by seat and then by tick.
    waiting: Reserved<Waiting>,
    /// What was counted, by seat and then by Stake.
    counts: Reserved<AirCount>,
    /// Each seat's calls, by seat and then by tick.
    log: Reserved<Logged>,
    rooms: Option<VoiceRooms>,
    /// The voices of this tick, empty between ticks.
    pub(crate) made: Reserved<Voice>,
    /// The hearing's room to work in, empty between ticks.
    pub(crate) hands: crate::world::Hands,
}

impl Voices {
    /// The hash tag of the board.
    pub const BOARD_HASH_TAG: u8 = 87;
    /// The hash tag of the listeners.
    pub const LISTENER_HASH_TAG: u8 = 88;
    /// The hash tag of since when a set has had something to say.
    pub const SINCE_HASH_TAG: u8 = 89;
    /// The hash tag of the calls waiting to be counted.
    pub const WAITING_HASH_TAG: u8 = 90;
    /// The hash tag of the air page's counts.
    pub const COUNT_HASH_TAG: u8 = 95;
    /// The hash tag of the call log.
    pub const LOG_HASH_TAG: u8 = 96;

    /// Tables of `rooms`, nobody ever having spoken.
    #[must_use]
    pub fn new(rooms: VoiceRooms) -> Voices {
        let mut voices = Voices::default();
        voices.reserve(rooms);
        voices
    }

    /// The rooms [`Voices::new`] gives, kept for what is held.
    pub(crate) fn reserve(&mut self, rooms: VoiceRooms) {
        let row = crate::math::index::row;
        let (beacons, units) = (row(rooms.beacons), row(rooms.units));
        let a_beat = rooms.seats.saturating_mul(rooms.beat.get());
        // A voice goes before anybody speaks on the tick it is a beat old.
        self.board
            .reserve_total(row(a_beat.saturating_mul(VOICES_A_TICK)));
        self.stakes.reserve_total(beacons);
        self.stakes.resize(beacons, Listener::default());
        self.units.reserve_total(units);
        self.units.resize(units, Listener::default());
        self.stake_since.reserve_total(beacons);
        self.stake_since.resize(beacons, None);
        self.unit_since.reserve_total(units);
        self.unit_since.resize(units, None);
        self.parted.reserve_total(units);
        self.parted.resize(units, 0);
        self.stake_gone.reserve_total(beacons);
        self.stake_gone.resize(beacons, None);
        self.unit_gone.reserve_total(units);
        self.unit_gone.resize(units, None);
        self.waiting.reserve_total(row(a_beat));
        // Twice what it may hold at once, for those that fall and are raised again.
        self.counts.reserve_total(row(rooms
            .seats
            .saturating_mul(rooms.of_a_seat)
            .saturating_mul(2)));
        self.log
            .reserve_total(row(rooms.seats.saturating_mul(rooms.log)));
        self.made
            .reserve_total(row(rooms.seats.saturating_mul(VOICES_A_TICK)));
        self.hands
            .reserve(beacons.saturating_add(units), self.board.capacity());
        self.rooms = Some(rooms);
    }

    /// How many voices somebody has still to be asked about.
    #[must_use]
    pub fn on_the_board(&self) -> usize {
        self.board.len()
    }

    /// How far the Stake in beacon row `row` has come.
    #[must_use]
    pub fn stake(&self, row: usize) -> Option<Listener> {
        self.stakes.get(row).copied()
    }

    /// How far the unit in unit row `row` has.
    #[must_use]
    pub fn unit(&self, row: usize) -> Option<Listener> {
        self.units.get(row).copied()
    }

    /// The call numbered `number`, while it is on the board.
    pub(crate) fn numbered(&self, number: u32) -> Option<&Voice> {
        let at = self
            .board
            .binary_search_by_key(&number, |voice| voice.number)
            .ok()?;
        self.board.get(at)
    }

    /// The Stakes of `marks` know every voice of `tick` from `square` for their own side's:
    /// by where and when, never by who spoke.
    pub(crate) fn mark(&mut self, tick: u32, square: Square, marks: Marks) {
        let from = self.board.partition_point(|voice| voice.tick < tick);
        let theirs = self.board.iter_mut().skip(from);
        for voice in theirs.take_while(|voice| voice.tick == tick) {
            if voice.square == square {
                voice.known |= marks;
            }
        }
    }

    /// Whether `seat` was told by an event where voice `number` came from, while it is on
    /// the board.
    pub(crate) fn was_said(&self, number: u32, seat: u8) -> bool {
        self.numbered(number)
            .is_some_and(|voice| voice.said & crate::ears::seat_bit(seat) != 0)
    }

    /// `seat` is told where voice `number` came from by an event.
    pub(crate) fn say(&mut self, number: u32, seat: u8) {
        let at = self
            .board
            .binary_search_by_key(&number, |voice| voice.number);
        if let Some(voice) = at.ok().and_then(|at| self.board.get_mut(at)) {
            voice.said |= crate::ears::seat_bit(seat);
        }
    }

    /// Put `voice` on the board. The first on an empty one is where everybody begins:
    /// nobody has anything older to be asked.
    pub(crate) fn put(&mut self, voice: Voice) {
        if self.board.is_empty() {
            let from = Listener {
                through: voice.tick.saturating_sub(1),
                past: None,
            };
            self.stakes.fill(from);
            self.units.fill(from);
        }
        self.board.push(voice.sealed());
    }

    /// The place on the board of the first voice `listener` was not asked of.
    pub(crate) fn place_of(&self, listener: Listener) -> usize {
        place_on(&self.board, listener)
    }

    /// Take the first `gone` voices off the board. An empty board keeps nobody's place.
    pub(crate) fn drop_first(&mut self, gone: usize) {
        if gone == 0 {
            return;
        }
        let gone = gone.min(self.board.len());
        self.board.drain(..gone);
        if self.board.is_empty() {
            self.stakes.fill(Listener::default());
            self.units.fill(Listener::default());
        }
    }

    /// The Stake in beacon row `row` fell: it knows no voice any more, and has nothing to
    /// say.
    pub(crate) fn stake_fell(&mut self, row: usize) {
        let bit = mark_of(row);
        for voice in &mut self.board {
            voice.known &= !bit;
        }
        if let Some(since) = self.stake_since.get_mut(row) {
            *since = None;
        }
        if let Some(gone) = self.stake_gone.get_mut(row) {
            *gone = None;
        }
    }

    /// A Stake is raised in beacon row `row` on `now`: it hears what is said from then on.
    pub(crate) fn a_stake_is_raised(&mut self, row: usize, now: u32) {
        let begins = self.begins(now);
        if let Some(listener) = self.stakes.get_mut(row) {
            *listener = begins;
        }
    }

    /// Unit row `row` is free, or a unit is made in it, on `now`.
    pub(crate) fn forget_unit(&mut self, row: usize, now: u32) {
        let begins = self.begins(now);
        if let Some(listener) = self.units.get_mut(row) {
            *listener = begins;
        }
        if let Some(since) = self.unit_since.get_mut(row) {
            *since = None;
        }
        if let Some(parted) = self.parted.get_mut(row) {
            *parted = 0;
        }
        if let Some(gone) = self.unit_gone.get_mut(row) {
            *gone = None;
        }
    }

    /// The unit in `row`, at the Stake in `stake`, hands it word of the target it saw go.
    /// The latest seen is kept.
    pub(crate) fn hand_the_gone(&mut self, row: usize, stake: usize, now: u32) {
        let Some(gone) = self.unit_gone.get(row).copied().flatten() else {
            return;
        };
        if let Some(slot) = self.stake_gone.get_mut(stake)
            && slot.is_none_or(|held| held.seen < gone.seen)
        {
            *slot = Some(Gone { told: now, ..gone });
        }
    }

    /// The unit in `row` has nothing more to hand on.
    pub(crate) fn drop_the_gone(&mut self, row: usize) {
        if let Some(gone) = self.unit_gone.get_mut(row) {
            *gone = None;
        }
    }

    /// The place of one that hears what is said after `now`.
    fn begins(&self, now: u32) -> Listener {
        if self.board.is_empty() {
            Listener::default()
        } else {
            Listener {
                through: now,
                past: None,
            }
        }
    }

    /// `seat` made the call `waiting` of, on the beat numbered `beat`, which waits to be
    /// counted. A full room lets the seat's oldest go, which then counts as never counted.
    /// `false` where the seat's air page has no room for the Stake.
    pub(crate) fn call(&mut self, waiting: Waiting, beat: u32) -> bool {
        let Some(rooms) = self.rooms else {
            return false;
        };
        let (seat, stake) = (waiting.seat, waiting.stake);
        let at = self
            .counts
            .partition_point(|row| (row.seat, row.stake.raw()) < (seat, stake.raw()));
        let held = self.counts.get_mut(at);
        if let Some(row) = held.filter(|row| (row.seat, row.stake) == (seat, stake)) {
            row.calls = row.calls.saturating_add(1);
            if row.last_beat != beat {
                row.beats = row.beats.saturating_add(1);
                row.last_beat = beat;
            }
        } else {
            let theirs = span_of(&self.counts, seat, |row| row.seat).len();
            let room = crate::math::index::row(rooms.of_a_seat.saturating_mul(2));
            if theirs >= room {
                return false;
            }
            self.counts.insert(
                at,
                AirCount {
                    seat,
                    stake,
                    calls: 1,
                    beats: 1,
                    carried: 0,
                    uncounted: 0,
                    last_beat: beat,
                },
            );
        }
        let theirs = span_of(&self.waiting, seat, |row| row.seat);
        if theirs.len() >= crate::math::index::row(rooms.beat.get()) {
            self.make_way(theirs.start);
        }
        let end = self.waiting.partition_point(|row| row.seat <= seat);
        self.waiting.insert(end, waiting);
        true
    }

    /// The call at `at` is a beat old and was never counted.
    fn make_way(&mut self, at: usize) {
        if at >= self.waiting.len() {
            return;
        }
        let gone = self.waiting.remove(at);
        if let Some(count) = self.count_mut(gone.seat, gone.stake) {
            count.uncounted = count.uncounted.saturating_add(1);
        }
    }

    /// Every call made `beat` ticks before `now` or earlier makes way, uncounted.
    pub(crate) fn let_old_calls_go(&mut self, now: u32, beat: BeatTicks) {
        let mut at: usize = 0;
        while let Some(waiting) = self.waiting.get(at) {
            if now.saturating_sub(waiting.tick) >= beat.get() {
                self.make_way(at);
            } else {
                at = at.saturating_add(1);
            }
        }
    }

    fn count_mut(&mut self, seat: u8, stake: BeaconId) -> Option<&mut AirCount> {
        let key = (seat, stake.raw());
        let at = self
            .counts
            .binary_search_by_key(&key, |row| (row.seat, row.stake.raw()))
            .ok()?;
        self.counts.get_mut(at)
    }

    /// Whether any call waits to be counted.
    #[must_use]
    pub fn is_counting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The calls of `seat` that wait to be counted, the oldest first.
    #[must_use]
    pub fn waiting_of(&self, seat: u8) -> &[Waiting] {
        let span = span_of(&self.waiting, seat, |row| row.seat);
        // E7: cannot miss: a span of the rows themselves
        self.waiting.get(span).unwrap_or(&[])
    }

    /// The oldest waiting call of `seat` was asked about every enemy Mast up to `after`.
    pub(crate) fn asked_up_to(&mut self, seat: u8, after: u32) {
        let at = self.waiting.partition_point(|row| row.seat < seat);
        if let Some(row) = self.waiting.get_mut(at).filter(|row| row.seat == seat) {
            row.after = after;
        }
    }

    /// The oldest waiting call of `seat` is counted, and carried to an enemy Mast or to
    /// none.
    pub(crate) fn counted(&mut self, seat: u8, carried: bool) {
        let at = self.waiting.partition_point(|row| row.seat < seat);
        if self.waiting.get(at).is_none_or(|row| row.seat != seat) {
            return;
        }
        let done = self.waiting.remove(at);
        if carried && let Some(count) = self.count_mut(done.seat, done.stake) {
            count.carried = count.carried.saturating_add(1);
        }
    }

    /// What `seat` may know of how its Stakes used the air this Push, by Stake.
    #[must_use]
    pub fn counts_of(&self, seat: u8) -> &[AirCount] {
        let span = span_of(&self.counts, seat, |row| row.seat);
        // E7: cannot miss: a span of the rows themselves
        self.counts.get(span).unwrap_or(&[])
    }

    /// `seat`'s calls of this Push, the oldest first: all of them, whether it was told of
    /// them or not ([`Logged::told`]).
    #[must_use]
    pub fn log_of(&self, seat: u8) -> &[Logged] {
        let span = span_of(&self.log, seat, |row| row.seat);
        // E7: cannot miss: a span of the rows themselves
        self.log.get(span).unwrap_or(&[])
    }

    /// Every row of every seat's log.
    pub(crate) fn logged_mut(&mut self) -> &mut [Logged] {
        &mut self.log
    }

    /// Put `logged` in its seat's log. A full one lets its oldest go.
    pub(crate) fn write_down(&mut self, logged: Logged) {
        let Some(rooms) = self.rooms else {
            return;
        };
        let theirs = span_of(&self.log, logged.seat, |row| row.seat);
        if theirs.len() >= crate::math::index::row(rooms.log) {
            self.log.remove(theirs.start);
        }
        let end = self.log.partition_point(|row| row.seat <= logged.seat);
        self.log.insert(end, logged);
    }

    /// A Push opens: its counts and its log begin empty, and no target of the one before is
    /// news any more.
    pub(crate) fn open_push(&mut self) {
        self.waiting.clear();
        self.counts.clear();
        self.log.clear();
        self.stake_gone.fill(None);
        self.unit_gone.fill(None);
    }

    /// The board and the listeners, since when each set has something to say, the calls
    /// that wait, the counts and the log: each nothing while it holds nothing
    /// (decisions-log item 136's block rule).
    pub fn encode(&self, enc: &mut Enc) {
        if !self.board.is_empty() {
            enc.u8(Voices::BOARD_HASH_TAG);
            enc.len(count(self.board.len()));
            for voice in &self.board {
                enc.u64(voice.digest);
                let [low, high] = halves(voice.known);
                enc.u64(low);
                enc.u64(high);
                enc.u64(voice.said);
            }
            enc.u8(Voices::LISTENER_HASH_TAG);
            for listener in self.stakes.iter().chain(self.units.iter()) {
                enc.u32(listener.through);
                enc.bool(listener.past.is_some());
                if let Some(past) = listener.past {
                    enc.u32(past);
                }
            }
        }
        let since = || {
            let rows = self.stake_since.iter().chain(self.unit_since.iter());
            (0_u32..)
                .zip(rows)
                .filter_map(|(n, since)| Some((n, (*since)?)))
        };
        let parted = || {
            (0_u32..)
                .zip(self.parted.iter())
                .filter(|(_, tick)| **tick > 0)
        };
        let gone = || {
            let rows = self.stake_gone.iter().chain(self.unit_gone.iter());
            (0_u32..)
                .zip(rows)
                .filter_map(|(n, gone)| Some((n, gone.as_ref()?)))
        };
        let held = [since().count(), parted().count(), gone().count()];
        if held != [0; 3] {
            enc.u8(Voices::SINCE_HASH_TAG);
            for rows in held {
                enc.len(count(rows));
            }
            for (row, tick) in since() {
                enc.u32(row);
                enc.u32(tick);
            }
            for (row, tick) in parted() {
                enc.u32(row);
                enc.u32(*tick);
            }
            for (row, gone) in gone() {
                let [x, y, z] = raw_of(gone.at);
                enc.u32(row);
                enc.u32(gone.asset);
                for side in [x, y, z] {
                    enc.i32(side);
                }
                enc.u32(gone.seen);
                enc.u32(gone.told);
            }
        }
        if !self.waiting.is_empty() {
            enc.u8(Voices::WAITING_HASH_TAG);
            enc.len(count(self.waiting.len()));
            for row in &self.waiting {
                enc.u8(row.seat);
                enc.u32(row.tick);
                enc.u32(row.stake.raw());
                for side in [row.from.x, row.from.y, row.from.height] {
                    enc.i32(i32::from(side));
                }
                enc.u16(row.loudness.voxels());
                enc.u32(row.after);
            }
        }
        if !self.counts.is_empty() {
            enc.u8(Voices::COUNT_HASH_TAG);
            enc.len(count(self.counts.len()));
            for row in &self.counts {
                enc.u8(row.seat);
                for word in [
                    row.stake.raw(),
                    row.calls,
                    row.beats,
                    row.carried,
                    row.uncounted,
                    row.last_beat,
                ] {
                    enc.u32(word);
                }
            }
        }
        if !self.log.is_empty() {
            enc.u8(Voices::LOG_HASH_TAG);
            enc.len(count(self.log.len()));
            for row in &self.log {
                row.encode(enc);
            }
        }
    }
}

/// The place on `board` of the first voice `listener` was not asked of.
pub(crate) fn place_on(board: &[Voice], listener: Listener) -> usize {
    let done = board.partition_point(|voice| voice.tick <= listener.through);
    let asked = listener.past.map_or(0, |past| {
        board.partition_point(|voice| voice.number <= past)
    });
    done.max(asked)
}

/// The low 64 marks and the high.
const fn halves(marks: Marks) -> [u64; 2] {
    let [
        l0,
        l1,
        l2,
        l3,
        l4,
        l5,
        l6,
        l7,
        h0,
        h1,
        h2,
        h3,
        h4,
        h5,
        h6,
        h7,
    ] = marks.to_le_bytes();
    [
        u64::from_le_bytes([l0, l1, l2, l3, l4, l5, l6, l7]),
        u64::from_le_bytes([h0, h1, h2, h3, h4, h5, h6, h7]),
    ]
}

impl Logged {
    /// A call as it is made: its seat does not know of it yet.
    pub(crate) const fn made(
        tick: u32,
        who: Speaker,
        made_by: SoundKind,
        place: [Fx; 3],
        loudness: Loudness,
    ) -> Logged {
        Logged {
            seat: who.seat,
            tick,
            claimed: who,
            sender: who,
            made_by,
            place,
            loudness,
            told: None,
        }
    }

    fn encode(&self, enc: &mut Enc) {
        enc.u8(self.seat);
        enc.u32(self.tick);
        for who in [self.claimed, self.sender] {
            enc.u8(who.seat);
            enc.u32(who.asset);
        }
        enc.u8(self.made_by.id());
        for side in self.place {
            enc.i32(side.raw());
        }
        enc.u16(self.loudness.voxels());
        enc.bool(self.told.is_some());
        if let Some((tick, from)) = self.told {
            enc.u32(tick);
            enc.bool(from.is_some());
            if let Some(from) = from {
                for word in from.words() {
                    enc.u64(word);
                }
            }
        }
    }
}

/// An [`Item`] as a save carries it: its kind, what it is about, whose, which kind of
/// asset and what it was seen as, its detail, its place and when it was seen.
pub type ItemRow = (u8, u32, [u8; 3], u32, [i32; 3], u32);

/// A set as a save carries it: its seat and its asset.
pub type SpeakerRow = (u8, u32);

/// A [`Voice`] as a save carries it.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct VoiceRow {
    /// Its hidden number.
    pub number: u32,
    /// The tick it was made on.
    pub tick: u32,
    /// Who truly made it.
    pub sender: SpeakerRow,
    /// Who it says did.
    pub claimed: SpeakerRow,
    /// The kind of set that truly made it ([`SoundKind::id`]), and the one it says it is.
    pub kinds: (u8, u8),
    /// The Stake whose page it was made on, the press, and the page's beats.
    pub page: (u32, u32, u8),
    /// The exact place.
    pub place: [i32; 3],
    /// How high over the ground's zero the set is.
    pub height: i16,
    /// How loud, as the voxels it reaches.
    pub loudness: u16,
    /// What it tells.
    pub items: Vec<ItemRow>,
    /// The Stakes that know it for their own, a bit a beacon row, the lower word first.
    pub known: [u64; 2],
    /// The seats an event told where it came from, a bit each.
    pub said: u64,
}

/// A [`Waiting`] as a save carries it: the seat, the tick, the Stake, where the set is,
/// the voxels it reaches and the last enemy Mast asked about.
pub type WaitingRow = (u8, u32, u32, [i16; 3], u16, u32);

/// An [`AirCount`] as a save carries it: the seat, the Stake, the calls, the beats, those
/// that carried, those never counted, and the last call's beat.
pub type AirCountRow = (u8, u32, u32, u32, u32, u32, u32);

/// A [`Logged`] as a save carries it: the seat, the tick, who it says made it and who did,
/// the kind of set, the place, the voxels it reaches, and when and whence the seat heard
/// of it.
pub type LoggedRow = (
    u8,
    u32,
    SpeakerRow,
    SpeakerRow,
    u8,
    [i32; 3],
    u16,
    Option<(u32, Option<[u64; 4]>)>,
);

/// A target told to be gone as a save carries it: the row that was told, the target, where
/// it was, when it was seen gone and when it was told.
pub type GoneRow = (u32, u32, [i32; 3], u32, u32);

/// [`Voices`] as a save carries them.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct VoicesFile {
    /// The board, ascending by tick and by number.
    pub board: Vec<VoiceRow>,
    /// How far each listener has come, the beacon rows and then the unit rows: nothing
    /// while the board is empty.
    pub listeners: Vec<(u32, Option<u32>)>,
    /// Since when each Stake has had something to say, by row, where it has.
    pub stake_since: Vec<(u32, u32)>,
    /// Since when each unit has.
    pub unit_since: Vec<(u32, u32)>,
    /// When each unit last left a Stake, by row, where it has.
    pub parted: Vec<(u32, u32)>,
    /// The target each Stake was told is gone, by row, where it was.
    pub stake_gone: Vec<GoneRow>,
    /// The one each unit in the field saw go.
    pub unit_gone: Vec<GoneRow>,
    /// The calls waiting to be counted.
    pub waiting: Vec<WaitingRow>,
    /// The air page's counts.
    pub counts: Vec<AirCountRow>,
    /// The call log.
    pub log: Vec<LoggedRow>,
}

/// A column of a [`VoicesFile`] that no run writes, by its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VoicesRefused(pub &'static str);

/// What a restore holds a [`VoicesFile`] against.
#[derive(Clone, Copy, Debug)]
pub struct VoiceHolders<'a> {
    /// The restored Stakes.
    pub beacons: &'a BeaconTable,
    /// The restored units.
    pub units: &'a UnitTable,
    /// The tick the save was made on.
    pub tick: u32,
    /// The number the next noise or voice gets.
    pub next: u32,
    /// How the map is cut.
    pub squares: crate::air::Grid,
    /// The restored pages, which a voice on the air is made on.
    pub air: &'a crate::on_the_air::OnTheAir,
}

impl VoiceHolders<'_> {
    /// Whether `stake` is one of `seat`'s, or one that stood and whose row another took.
    fn is_of(&self, (seat, stake): (u8, BeaconId)) -> bool {
        match self.beacons.row_of(stake) {
            Ok(row) => self.beacons.seats().get(row.index()) == Some(&seat),
            Err(_) => crate::snapshot::given(self.beacons.ids(), stake.raw()),
        }
    }

    /// The square `place` is in, or `None` off the map.
    fn square(&self, place: [Fx; 3]) -> Option<Square> {
        let [x, y] = crate::targeting::column_of(place);
        self.squares
            .square_at(i16::try_from(x).ok()?, i16::try_from(y).ok()?)
    }
}

const fn speaker_row(who: Speaker) -> SpeakerRow {
    (who.seat, who.asset)
}

fn raw_of(place: [Fx; 3]) -> [i32; 3] {
    place.map(Fx::raw)
}

/// Every row of `column` that holds something, with its number.
fn held<T: Copy>(column: &[Option<T>]) -> Vec<(u32, T)> {
    (0_u32..)
        .zip(column)
        .filter_map(|(row, held)| Some((row, (*held)?)))
        .collect()
}

fn gone_rows(column: &[Option<Gone>]) -> Vec<GoneRow> {
    let rows = held(column).into_iter();
    rows.map(|(row, gone)| (row, gone.asset, raw_of(gone.at), gone.seen, gone.told))
        .collect()
}

impl VoicesFile {
    /// `voices` as a save carries them.
    #[must_use]
    pub fn of(voices: &Voices) -> VoicesFile {
        let listeners = voices.stakes.iter().chain(voices.units.iter());
        let board = voices.board.iter().map(|voice| VoiceRow {
            number: voice.number,
            tick: voice.tick,
            sender: speaker_row(voice.sender),
            claimed: speaker_row(voice.claimed),
            kinds: (voice.made_by.id(), voice.sounds_like.id()),
            page: (voice.page.0.raw(), voice.page.1, voice.page.2.beats()),
            place: raw_of(voice.place),
            height: voice.from.height,
            loudness: voice.loudness.voxels(),
            items: voice.items.iter().map(Item::row).collect(),
            known: halves(voice.known),
            said: voice.said,
        });
        VoicesFile {
            listeners: if voices.board.is_empty() {
                Vec::new()
            } else {
                listeners.map(|it| (it.through, it.past)).collect()
            },
            board: board.collect(),
            stake_since: held(&voices.stake_since),
            unit_since: held(&voices.unit_since),
            parted: (0_u32..)
                .zip(voices.parted.iter().copied())
                .filter(|(_, tick)| *tick > 0)
                .collect(),
            stake_gone: gone_rows(&voices.stake_gone),
            unit_gone: gone_rows(&voices.unit_gone),
            waiting: voices
                .waiting
                .iter()
                .map(|row| {
                    let from = [row.from.x, row.from.y, row.from.height];
                    let reach = row.loudness.voxels();
                    (row.seat, row.tick, row.stake.raw(), from, reach, row.after)
                })
                .collect(),
            counts: voices
                .counts
                .iter()
                .map(|row| {
                    (
                        row.seat,
                        row.stake.raw(),
                        row.calls,
                        row.beats,
                        row.carried,
                        row.uncounted,
                        row.last_beat,
                    )
                })
                .collect(),
            log: voices
                .log
                .iter()
                .map(|row| {
                    (
                        row.seat,
                        row.tick,
                        speaker_row(row.claimed),
                        speaker_row(row.sender),
                        row.made_by.id(),
                        raw_of(row.place),
                        row.loudness.voxels(),
                        row.told.map(|(tick, from)| (tick, from.map(Patch::words))),
                    )
                })
                .collect(),
        }
    }

    /// The tables of `rooms` that hold this.
    ///
    /// # Errors
    ///
    /// [`VoicesRefused`] for what no run writes. Of the board: more than its room, rows
    /// out of order, a voice a beat old or in the future or with a number not yet given,
    /// one whose sender is not who it says, or no set of its seat, one in no square, more
    /// items than a call carries or one no set says, a mark for a beacon row that holds no
    /// Stake, a page no Stake of its seat had or of another length than somebody knows it
    /// to be, two calls of a seat on a tick, and two of a set on a beat. Of the rest: a
    /// listener in the future, or asked of a voice no later than its last turn; one kept
    /// with no voice on the board; a set that is not there with something to say, that left
    /// a Stake or that was told of a target, or since a tick to come; a call waiting that is a beat old, two of a seat on a tick, or of a
    /// Stake with no counts; a Stake counted twice, or with more beats or carried calls
    /// than calls; a target gone that is no Stake; and a log or a room overfull, out of
    /// order or off the map.
    pub fn restore(
        &self,
        rooms: VoiceRooms,
        holders: VoiceHolders<'_>,
    ) -> Result<Voices, VoicesRefused> {
        let mut voices = Voices::new(rooms);
        self.restore_board(&mut voices, rooms, holders)?;
        self.restore_listeners(&mut voices, holders)?;
        let stakes = (&self.stake_since, holders.beacons.frees());
        let units = (&self.unit_since, holders.units.frees());
        for ((rows, frees), column, what) in [
            (stakes, &mut voices.stake_since, "voice_stake_since"),
            (units, &mut voices.unit_since, "voice_unit_since"),
        ] {
            for (row, tick) in ascending(rows, what)? {
                let row = crate::math::index::row(*row);
                let stands = frees.get(row) == Some(&false) && *tick <= holders.tick;
                let slot = column.get_mut(row).filter(|_| stands);
                *slot.ok_or(VoicesRefused(what))? = Some(*tick);
            }
        }
        for (row, tick) in ascending(&self.parted, "voice_parted")? {
            let row = crate::math::index::row(*row);
            let lives = holders.units.frees().get(row) == Some(&false);
            let can_be = lives && *tick > 0 && *tick <= holders.tick;
            let slot = voices.parted.get_mut(row).filter(|_| can_be);
            *slot.ok_or(VoicesRefused("voice_parted"))? = *tick;
        }
        self.restore_the_gone(&mut voices, holders)?;
        self.restore_counts(&mut voices, rooms, holders)?;
        self.restore_log(&mut voices, rooms, holders)?;
        Ok(voices)
    }

    fn restore_the_gone(
        &self,
        voices: &mut Voices,
        holders: VoiceHolders<'_>,
    ) -> Result<(), VoicesRefused> {
        for (rows, frees, column, what) in [
            (
                &self.stake_gone,
                holders.beacons.frees(),
                &mut voices.stake_gone,
                "voice_stake_gone",
            ),
            (
                &self.unit_gone,
                holders.units.frees(),
                &mut voices.unit_gone,
                "voice_unit_gone",
            ),
        ] {
            let refused = VoicesRefused(what);
            let mut after: Option<u32> = None;
            for (row, asset, at, seen, told) in rows {
                let n = crate::math::index::row(*row);
                let at = at.map(Fx::from_raw);
                let fits = after.is_none_or(|after| after < *row)
                    && frees.get(n) == Some(&false)
                    && seen <= told
                    && *told <= holders.tick
                    && AssetId::new(*asset).tag() == AssetId::TAG_BEACON
                    && holders.square(at).is_some();
                after = Some(*row);
                let slot = column.get_mut(n).filter(|_| fits);
                *slot.ok_or(refused)? = Some(Gone {
                    asset: *asset,
                    at,
                    seen: *seen,
                    told: *told,
                });
            }
        }
        Ok(())
    }

    fn restore_board(
        &self,
        voices: &mut Voices,
        rooms: VoiceRooms,
        holders: VoiceHolders<'_>,
    ) -> Result<(), VoicesRefused> {
        let refused = VoicesRefused("voice_board");
        if self.board.len() > voices.board.capacity() {
            return Err(refused);
        }
        let mut after: Option<(u32, u32)> = None;
        // Who called on which tick, and which set on which beat.
        let (mut ticks, mut beats) = (Vec::new(), Vec::new());
        // The length of each page spoken on.
        let mut lengths = std::collections::BTreeMap::new();
        for row in &self.board {
            let voice = row.read(rooms, holders).ok_or(refused)?;
            let place = (voice.tick, voice.number);
            if after.is_some_and(|after| after.0 > place.0 || after.1 >= place.1) {
                return Err(refused);
            }
            after = Some(place);
            let (stake, press, length) = voice.page;
            if *lengths.entry((stake.raw(), press)).or_insert(length) != length {
                return Err(refused);
            }
            let beat = Beat::at(crate::math::quantity::Tick::new(voice.tick), rooms.beat);
            ticks.push((voice.sender.seat, voice.tick));
            beats.push((voice.sender, beat.raw()));
            voices.board.push(voice.sealed());
        }
        ticks.sort_unstable();
        beats.sort_unstable();
        if is_twice(&ticks) || is_twice(&beats) {
            return Err(refused);
        }
        Ok(())
    }

    fn restore_listeners(
        &self,
        voices: &mut Voices,
        holders: VoiceHolders<'_>,
    ) -> Result<(), VoicesRefused> {
        let refused = VoicesRefused("voice_listeners");
        let rows = voices.stakes.len().saturating_add(voices.units.len());
        let expected = if self.board.is_empty() { 0 } else { rows };
        if self.listeners.len() != expected {
            return Err(refused);
        }
        let slots = voices.stakes.iter_mut().chain(voices.units.iter_mut());
        for (slot, (through, past)) in slots.zip(&self.listeners) {
            let asked = |past: u32| {
                let voice = self.board.iter().find(|row| row.number == past);
                past < holders.next && voice.is_none_or(|row| row.tick > *through)
            };
            if *through > holders.tick || !past.is_none_or(asked) {
                return Err(refused);
            }
            *slot = Listener {
                through: *through,
                past: *past,
            };
        }
        Ok(())
    }

    fn restore_counts(
        &self,
        voices: &mut Voices,
        rooms: VoiceRooms,
        holders: VoiceHolders<'_>,
    ) -> Result<(), VoicesRefused> {
        let refused = VoicesRefused("voice_counts");
        let room = crate::math::index::row(rooms.of_a_seat.saturating_mul(2));
        let running = Beat::at(crate::math::quantity::Tick::new(holders.tick), rooms.beat).raw();
        for (seat, stake, calls, beats, carried, uncounted, last_beat) in &self.counts {
            let counted = carried.checked_add(*uncounted).ok_or(refused)?;
            let of_its_seat = holders.is_of((*seat, BeaconId::new(*stake)));
            let key = (*seat, *stake);
            let held = voices.counts.last();
            let fits = u32::from(*seat) < rooms.seats
                && held.is_none_or(|last| (last.seat, last.stake.raw()) < key)
                && (1..=*calls).contains(beats)
                && counted <= *calls
                && of_its_seat
                && *last_beat <= running;
            if !fits || voices.counts_of(*seat).len() >= room {
                return Err(refused);
            }
            voices.counts.push(AirCount {
                seat: *seat,
                stake: BeaconId::new(*stake),
                calls: *calls,
                beats: *beats,
                carried: *carried,
                uncounted: *uncounted,
                last_beat: *last_beat,
            });
        }
        let refused = VoicesRefused("voice_waiting");
        for (seat, tick, stake, [x, y, height], reach, after) in &self.waiting {
            let held = voices.waiting.last().copied();
            let is_young =
                *tick <= holders.tick && holders.tick.saturating_sub(*tick) < rooms.beat.get();
            let stake = BeaconId::new(*stake);
            let known = voices.count_mut(*seat, stake).is_some();
            let asked = *after == 0 || AssetId::new(*after).tag() == AssetId::TAG_STRUCTURE;
            let fits = held.is_none_or(|last| (last.seat, last.tick) < (*seat, *tick))
                && is_young
                && known
                && asked
                && *reach > 0
                && holders.squares.square_at(*x, *y).is_some();
            if !fits {
                return Err(refused);
            }
            voices.waiting.push(Waiting {
                seat: *seat,
                tick: *tick,
                stake,
                from: End {
                    x: *x,
                    y: *y,
                    height: *height,
                },
                loudness: Loudness::reaching(*reach),
                after: *after,
            });
        }
        Ok(())
    }

    fn restore_log(
        &self,
        voices: &mut Voices,
        rooms: VoiceRooms,
        holders: VoiceHolders<'_>,
    ) -> Result<(), VoicesRefused> {
        let refused = VoicesRefused("voice_log");
        for (seat, tick, claimed, sender, kind, place, reach, told) in &self.log {
            let (claimed, sender) = (speaker(*claimed), speaker(*sender));
            let made_by = SoundKind::from_id(*kind).filter(|kind| kind.is_a_set());
            let place = place.map(Fx::from_raw);
            let square = holders.square(place);
            // Where home heard it from holds where it was made.
            let from_there = |from: &Option<[u64; 4]>| {
                let from = from.map(Patch::from_words);
                from.is_none_or(|from| square.is_some_and(|square| from.holds(square)))
            };
            let held = voices.log.last();
            let fits = u32::from(*seat) < rooms.seats
                && held.is_none_or(|last| (last.seat, last.tick) < (*seat, *tick))
                && *tick <= holders.tick
                && claimed == sender
                && sender.seat == *seat
                && *reach > 0
                && square.is_some()
                && made_by.is_some_and(|kind| carries(sender, kind))
                && told.as_ref().is_none_or(|(told, from)| {
                    (*tick..=holders.tick).contains(told) && from_there(from)
                });
            let room = crate::math::index::row(rooms.log);
            if !fits || voices.log_of(*seat).len() >= room {
                return Err(refused);
            }
            let told = match told {
                Some((tick, Some(words))) => Some((*tick, Some(Patch::from_words(*words)))),
                Some((tick, None)) => Some((*tick, None)),
                None => None,
            };
            voices.log.push(Logged {
                seat: *seat,
                tick: *tick,
                claimed,
                sender,
                made_by: made_by.ok_or(refused)?,
                place,
                loudness: Loudness::reaching(*reach),
                told,
            });
        }
        Ok(())
    }
}

const fn speaker((seat, asset): SpeakerRow) -> Speaker {
    Speaker { seat, asset }
}

/// Whether anything is in `sorted` twice.
fn is_twice<T: PartialEq>(sorted: &[T]) -> bool {
    sorted
        .windows(2)
        .any(|pair| matches!(pair, [a, b] if a == b))
}

/// `rows` while their numbers ascend, and a refusal otherwise.
fn ascending<'a>(
    rows: &'a [(u32, u32)],
    what: &'static str,
) -> Result<impl Iterator<Item = &'a (u32, u32)> + use<'a>, VoicesRefused> {
    let in_order = rows
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if a.0 < b.0));
    in_order.then(|| rows.iter()).ok_or(VoicesRefused(what))
}

impl VoiceRow {
    /// The voice this says, or `None` where no run puts that on the board.
    fn read(&self, rooms: VoiceRooms, holders: VoiceHolders<'_>) -> Option<Voice> {
        let (sender, claimed) = (speaker(self.sender), speaker(self.claimed));
        let place = self.place.map(Fx::from_raw);
        let square = holders.square(place)?;
        let [x, y] = crate::targeting::column_of(place);
        let made_by = SoundKind::from_id(self.kinds.0).filter(|kind| kind.is_a_set())?;
        let sounds_like = SoundKind::from_id(self.kinds.1).filter(|kind| kind.is_a_set())?;
        let (stake, press, beats) = self.page;
        let length = PageLength::of_beats(u32::from(beats))?;
        let [low, high] = self.known;
        let known = u128::from(low) | u128::from(high).checked_shl(u64::BITS)?;
        let mut stands = 0;
        for (row, free) in holders.beacons.frees().iter().enumerate() {
            stands |= if *free { 0 } else { mark_of(row) };
        }
        let mut items = Items::default();
        for row in &self.items {
            if !items.push(Item::read(
                *row,
                (self.tick, sender.seat, rooms.seats),
                holders,
            )?) {
                return None;
            }
        }
        let seats = 1_u64.checked_shl(rooms.seats)?.checked_sub(1)?;
        let fits = self.tick <= holders.tick
            && holders.tick.saturating_sub(self.tick) < rooms.beat.get()
            && self.number < holders.next
            && sender == claimed
            && made_by == sounds_like
            && u32::from(sender.seat) < rooms.seats
            && carries(sender, made_by)
            && press > 0
            && holders.is_of((sender.seat, BeaconId::new(stake)))
            && holders
                .air
                .could_be((BeaconId::new(stake), press, length), holders.beacons)
            && self.loudness > 0
            && !items.is_empty()
            && known & !stands == 0
            && self.said & !seats == 0;
        fits.then_some(Voice {
            number: self.number,
            tick: self.tick,
            sender,
            claimed,
            made_by,
            sounds_like,
            page: (BeaconId::new(stake), press, length),
            square,
            place,
            from: End {
                x: i16::try_from(x).ok()?,
                y: i16::try_from(y).ok()?,
                height: self.height,
            },
            loudness: Loudness::reaching(self.loudness),
            items,
            known,
            said: self.said,
            digest: 0,
        })
    }
}

impl Voice {
    /// A voice as it is made on `tick`, with no number yet.
    #[expect(
        clippy::too_many_arguments,
        reason = "each is one thing a call is made of, and it is made in one place"
    )]
    pub(crate) const fn made(
        tick: u32,
        who: Speaker,
        kind: SoundKind,
        page: (BeaconId, u32, PageLength),
        (square, place, from): (Square, [Fx; 3], End),
        loudness: Loudness,
        items: Items,
        known: Marks,
    ) -> Voice {
        Voice {
            number: 0,
            tick,
            sender: who,
            claimed: who,
            made_by: kind,
            sounds_like: kind,
            page,
            square,
            place,
            from,
            loudness,
            items,
            known,
            said: 0,
            digest: 0,
        }
    }

    /// What puts one call of a tick before another as they are numbered: nothing of whose
    /// it is or of which row. Two that are alike in all of it are one to any listener.
    pub(crate) fn order(&self) -> (u8, [i32; 3], u16, u8) {
        (
            self.square.raw(),
            raw_of(self.place),
            self.loudness.voxels(),
            self.sounds_like.id(),
        )
    }
}
