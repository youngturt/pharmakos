// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The passes that make voices and hear them ([`crate::voices`];
//! `docs/design/m8-plan-voices.md`, section 2).
//!
//! **Speaking** is the last of the programs phase. What is a beat old makes way first.
//! Then each seat makes at most one call: of its sets that are out of touch with home and
//! have news their list names, the one whose turn comes first ([`crate::voice::Turn`]).
//!
//! **Hearing** is the last of the combat phase. Each seat's machines are asked of the
//! voices they were not asked of, on their tick of the ears' round, until the seat's share
//! of the tick's work is spent ([`crate::voice::Share`]); the rest wait. What is left of the
//! share counts for the air page how far the seat's calls carried.

use super::World;
use crate::air::{Aerial, Floor, Patch, Rose, Shape, Sound, Square, Strength};
use crate::ears::{Heard, NoisesSpent, SoundKind};
use crate::events::{Emission, EventKind};
use crate::knowledge::{AssetId, AssetKind, Position};
use crate::math::fixed::{Fx, Sq};
use crate::math::index::count;
use crate::math::quantity::Tick;
use crate::math::random::{Stream, StreamRng};
use crate::news::{NO_ACTOR, NewsKind};
use crate::on_the_air::{Beats, PageCopy, Spoken};
use crate::picture::{Holder, Look, Medium};
use crate::reserved::Reserved;
use crate::say::{SayList, What, When};
use crate::sight::line::End;
use crate::sight::{Target, speaks_for};
use crate::tables::{BeaconId, NEVER_ATTACKED, SeatId, StructureKind, UnitKind};
use crate::voice::{
    Beat, LINE_WORK, LISTENER_WORK, PAIR_WORK, ROW_WORK, Share, Turn, Waiting as Place,
};
use crate::voices::{Gone, Item, Items, Listener, Logged, Marks, Speaker, Voice, Waiting, mark_of};

/// A set by its row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SetRow {
    /// A Stake's, by beacon row.
    Stake(usize),
    /// A unit's, by unit row.
    Unit(usize),
}

/// A set that may have something to say: out of touch with home, and with power.
#[derive(Clone, Copy, Debug)]
struct Teller {
    set: SetRow,
    seat: SeatId,
    /// Whom it knows what it knows with.
    holder: Holder,
    /// When it, or a Stake of the group it speaks for, last spoke.
    spoke: Option<u32>,
    /// When it was last in touch with home.
    touch: u32,
    /// When it last left a Stake, which knew what it did: 0 for a Stake.
    parted: u32,
    list: SayList,
}

/// What is old to a teller goes by where in a tick the thing was written. A tick goes:
/// drones look along their cables, units leave and come to Stakes, looks are taken, **the
/// sets speak**, hits land, **the touch of whoever is in touch is kept**, the groups are
/// formed anew, and cuts are seen.
impl Teller {
    /// Whether something written on `seen` before the sets spoke, a look taken or a target
    /// seen gone, is untold.
    fn is_new_before_speaking(&self, seen: u32) -> bool {
        self.spoke.is_none_or(|spoke| seen > spoke) && seen > self.touch && seen >= self.parted
    }

    /// Whether a hit that landed on `seen`, after the sets spoke, is: one that lands on the
    /// tick of a call was not in it.
    fn is_new_hit(&self, seen: u32) -> bool {
        self.spoke.is_none_or(|spoke| seen >= spoke) && seen > self.touch && seen >= self.parted
    }

    /// Whether a cut seen on `seen` is, as of `now`. The cut that parts a Stake from home is
    /// seen on the tick of its last touch and after it. A drone finds one before the sets
    /// speak, so none is said on its own tick: it would be said twice.
    fn is_new_cut(&self, seen: u32, now: u32) -> bool {
        let since = self.spoke.max(Some(self.touch)).max(Some(self.parted));
        Some(seen) >= since && seen < now
    }
}

fn rows(held: u32) -> core::ops::Range<usize> {
    0..crate::math::index::row(held)
}

/// The rooms of a match of `seats` seats, `beacons` beacon rows and `units` unit rows.
pub(crate) fn voice_rooms_of(
    rules: &crate::RulesTable,
    (seats, beacons, units): (u32, u32, u32),
) -> crate::voices::VoiceRooms {
    let radio = rules.radio();
    crate::voices::VoiceRooms {
        seats,
        beacons,
        units,
        of_a_seat: super::seat_beacon_limit_of(seats),
        beat: radio.beat,
        log: radio.log_room.get(),
    }
}

impl World {
    /// The voices on the air, and what is kept to hear and count them.
    #[must_use]
    pub const fn voices(&self) -> &crate::voices::Voices {
        &self.voices
    }

    /// How many voices made way before everybody had been asked of them, since the world
    /// was built or last restored. Diagnostic, as [`World::news_dropped`] is.
    #[must_use]
    pub const fn voices_unasked(&self) -> u64 {
        self.voices_unasked
    }

    /// How many calls the air page had no row for, since the world was built or last
    /// restored: a seat raised more Stakes in a Push than it has rows. Diagnostic.
    #[must_use]
    pub const fn calls_unlisted(&self) -> u64 {
        self.calls_unlisted
    }

    /// The sets speak: one call a seat.
    ///
    /// # Errors
    ///
    /// [`NoisesSpent`] when a voice can be given no number.
    pub(super) fn speak(&mut self) -> Result<(), NoisesSpent> {
        if !self.on_the_air.has_begun() {
            return Ok(());
        }
        let now = self.tick.raw();
        let beat = self.rules.radio().beat;
        self.let_old_voices_go(beat.get());
        self.voices.let_old_calls_go(now, beat);
        self.note_who_has_news();
        let mut made = core::mem::take(&mut self.voices.made);
        made.clear();
        for seat in rows(self.seats.len()) {
            let seat = self.seats.seats().get(seat).copied().map(SeatId::new);
            if let Some(seat) = seat
                && let Some(first) = self.first_to_speak(seat)
                && let Some(voice) = self.call(&first)
            {
                made.push(voice);
            }
        }
        // item 62: two alike in the whole key are one to any listener, and then the lower
        // seat's goes first: the sort is stable, and a seat makes one.
        made.sort_by_key(Voice::order);
        let mut given = Ok(());
        for voice in &mut *made {
            match self.ears.board.number() {
                Ok(number) => voice.number = number,
                Err(spent) => given = Err(spent),
            }
            self.voices.put(*voice);
        }
        // Known by where and when, never by who spoke.
        for voice in &*made {
            self.voices.mark(voice.tick, voice.square, voice.known);
        }
        made.clear();
        self.voices.made = made;
        given
    }

    /// Voices a beat old make way, asked about or not.
    fn let_old_voices_go(&mut self, beat: u32) {
        let now = self.tick.raw();
        let old = |voice: &Voice| now.saturating_sub(voice.tick) >= beat;
        let gone = self.voices.board.partition_point(old);
        if gone > 0 {
            let asked = self.asked_by_all();
            let unasked = gone.saturating_sub(asked);
            self.voices_unasked = self
                .voices_unasked
                .saturating_add(u64::from(count(unasked)));
            self.voices.drop_first(gone);
        }
    }

    /// How many of the first voices on the board every listener was asked of.
    pub(super) fn asked_by_all(&self) -> usize {
        let places = self.voices.stakes.iter().chain(self.voices.units.iter());
        let places = places.map(|listener| self.voices.place_of(*listener));
        // E7: rule: with nobody to ask, every voice was
        places.min().unwrap_or(self.voices.board.len())
    }

    /// The Stake in `row` as one that may speak: on the air, lit, and out of touch.
    fn stake_teller(&self, row: usize) -> Option<Teller> {
        if !self.stake_has_a_set(row) {
            return None;
        }
        let seat = SeatId::new(self.beacons.seats().get(row).copied()?);
        let holder = self.holder_of_beacon_row(row)?;
        if speaks_for(Some(holder), seat) {
            return None;
        }
        // What one Stake of a group said, it said for all of them.
        let spoke = rows(self.beacons.len())
            .filter(|other| self.holder_of_beacon_row(*other) == Some(holder))
            .filter_map(|other| self.on_the_air.calls_of_stake(other))
            .map(|calls| calls.last.tick)
            .max();
        let touch = self.on_the_air.touch_of_stake(row)?;
        Some(Teller {
            set: SetRow::Stake(row),
            seat,
            holder,
            spoke: spoke.map(Tick::raw),
            touch: touch.raw(),
            parted: 0,
            list: self.beacons.says().get(row)?.stake,
        })
    }

    /// The unit in `row` as one: in the field, with power and a page.
    fn unit_teller(&self, row: usize) -> Option<Teller> {
        if !self.unit_has_a_set(row) {
            return None;
        }
        let seat = SeatId::new(self.units.seats().get(row).copied()?);
        let holder = self.holder_of_unit_row(row)?;
        if !matches!(holder, Holder::Unit(_)) {
            return None;
        }
        let spoke = self.on_the_air.calls_of_unit(row);
        Some(Teller {
            set: SetRow::Unit(row),
            seat,
            holder,
            spoke: spoke.map(|calls| calls.last.tick.raw()),
            touch: self.on_the_air.touch_of_unit(row)?.raw(),
            parted: self.voices.parted.get(row).copied()?,
            list: self.say_of_unit(row)?,
        })
    }

    /// Whether the Stake in `row` stands, is lit and is on the air.
    pub(super) fn stake_has_a_set(&self, row: usize) -> bool {
        self.beacons.stands(row)
            && self.beacons.dormant().get(row) == Some(&false)
            && self.on_the_air.page(row).is_some()
    }

    /// Whether the unit in `row` lives, is not powered down and has a page.
    pub(super) fn unit_has_a_set(&self, row: usize) -> bool {
        self.on_the_air.copy(row).is_some() && self.unit_sensor(row).is_some()
    }

    /// Keep since when each set has had something to say.
    fn note_who_has_news(&mut self) {
        let now = self.tick.raw();
        let since = |held: Option<u32>, has: bool| has.then(|| held.unwrap_or(now));
        for row in rows(self.beacons.len()) {
            let has = self
                .stake_teller(row)
                .is_some_and(|it| self.has_something_to_say(&it));
            if let Some(slot) = self.voices.stake_since.get_mut(row) {
                *slot = since(*slot, has);
            }
        }
        for row in rows(self.units.len()) {
            let has = self
                .unit_teller(row)
                .is_some_and(|it| self.has_something_to_say(&it));
            if let Some(slot) = self.voices.unit_since.get_mut(row) {
                *slot = since(*slot, has);
            }
        }
    }

    /// Whether another Stake speaks for the group of the one in `row`: one of a lower id
    /// with something to say.
    fn is_spoken_for(&self, row: usize) -> bool {
        let id = self.beacons.ids().get(row);
        let holder = self.holder_of_beacon_row(row);
        rows(self.beacons.len()).any(|other| {
            self.voices
                .stake_since
                .get(other)
                .is_some_and(Option::is_some)
                && self.beacons.ids().get(other) < id
                && self.holder_of_beacon_row(other) == holder
        })
    }

    /// Of `seat`'s sets with something to say on a beat they may use, the one whose turn
    /// it is.
    fn first_to_speak(&self, seat: SeatId) -> Option<Teller> {
        let beat = self.rules.radio().beat;
        let running = Beat::at(self.tick, beat);
        let start = StreamRng::new(
            self.match_seed(),
            Stream::Voices,
            running.raw(),
            seat.raw(),
            0,
        );
        let start = crate::voice::starting_square(start);
        let mut first: Option<((Turn, u8), Teller)> = None;
        let mut offer = |teller: Option<Teller>, since: Option<u32>, at: Option<[Fx; 3]>| {
            let (Some(teller), Some(since), Some(at)) = (teller, since, at) else {
                return;
            };
            let Some(square) = self.square_of(at) else {
                return;
            };
            let spoke = match teller.set {
                SetRow::Stake(row) => self.on_the_air.calls_of_stake(row),
                SetRow::Unit(row) => self.on_the_air.calls_of_unit(row),
            };
            let spoke = spoke.map(|calls| Beat::at(calls.last.tick, beat));
            let since = Beat::at(Tick::new(since), beat);
            let place = Place {
                held_over: crate::voice::held_over(since, spoke, running),
                square,
                place: at,
            };
            let key = (place.turn(start), self.kind_of(teller.set).id());
            let goes_first = first.as_ref().is_none_or(|(held, other)| {
                // Two on one place are parted by what they are, and then by what they say.
                key < *held || (key == *held && self.content(&teller) < self.content(other))
            });
            if goes_first {
                first = Some((key, teller));
            }
        };
        let theirs = |owner: Option<&u8>| owner == Some(&seat.raw());
        for row in rows(self.beacons.len()) {
            if theirs(self.beacons.seats().get(row))
                && self
                    .on_the_air
                    .stake_is_mute(row, self.tick, beat)
                    .is_none()
                && let Some(since) = self.voices.stake_since.get(row).copied().flatten()
                && !self.is_spoken_for(row)
            {
                let at = self.beacons.positions().get(row).copied();
                offer(self.stake_teller(row), Some(since), at);
            }
        }
        for row in rows(self.units.len()) {
            if theirs(self.units.seats().get(row))
                && self.on_the_air.unit_is_mute(row, self.tick, beat).is_none()
                && let Some(since) = self.voices.unit_since.get(row).copied().flatten()
            {
                let at = self.units.positions().get(row).copied();
                offer(self.unit_teller(row), Some(since), at);
            }
        }
        first.map(|(_, teller)| teller)
    }

    fn kind_of(&self, set: SetRow) -> SoundKind {
        match set {
            SetRow::Stake(_) => SoundKind::Stake,
            SetRow::Unit(row) => self
                .units
                .kinds()
                .get(row)
                .and_then(|kind| UnitKind::from_id(*kind))
                // E7: cannot miss: a living unit's row holds a kind this build defines
                .map_or(SoundKind::Drone, SoundKind::of_unit),
        }
    }

    /// What `teller` would say, in one number.
    fn content(&self, teller: &Teller) -> u64 {
        let mut sum = crate::voices::Sum::new();
        self.to_say(teller).0.encode(&mut sum);
        sum.finish()
    }

    /// `teller` speaks: its beat is used, its call waits to be counted and is written
    /// down, and the voice is its to put on the board once it has a number.
    fn call(&mut self, teller: &Teller) -> Option<Voice> {
        let beat = self.rules.radio().beat;
        let now = self.tick;
        let (items, loudness) = self.to_say(teller);
        let loudness = loudness?;
        let (at, eye, asset) = match teller.set {
            SetRow::Stake(row) => (
                self.beacons.positions().get(row).copied()?,
                self.rules.beacon_row().heights.eye,
                AssetId::of_beacon(BeaconId::new(*self.beacons.ids().get(row)?)).ok()?,
            ),
            SetRow::Unit(row) => (
                self.units.positions().get(row).copied()?,
                self.unit_sensor(row)?.eye,
                AssetId::of_unit(crate::tables::UnitId::new(*self.units.ids().get(row)?)).ok()?,
            ),
        };
        let from = crate::sight::end(at, eye)?;
        let square = self.square_of(at)?;
        let spoken = Spoken { tick: now, square };
        let (spoke, page) = match teller.set {
            SetRow::Stake(row) => (
                self.on_the_air.stake_speaks(row, spoken, beat),
                self.on_the_air.copy_for(row)?,
            ),
            SetRow::Unit(row) => (
                self.on_the_air.unit_speaks(row, spoken, beat),
                self.on_the_air.copy(row)?,
            ),
        };
        // E7: cannot miss: only one that is not mute has its turn
        spoke.ok()?;
        let who = Speaker {
            seat: teller.seat.raw(),
            asset: asset.raw(),
        };
        let kind = self.kind_of(teller.set);
        let is_listed = self.voices.call(
            Waiting {
                seat: who.seat,
                tick: now.raw(),
                stake: page.stake,
                from,
                loudness,
                after: 0,
            },
            Beat::at(now, beat).raw(),
        );
        if !is_listed {
            self.calls_unlisted = self.calls_unlisted.saturating_add(1);
        }
        self.voices
            .write_down(Logged::made(now.raw(), who, kind, at, loudness));
        Some(Voice::made(
            now.raw(),
            who,
            kind,
            (page.stake, page.press, page.length),
            (square, at, from),
            loudness,
            items,
            self.marks_of(teller.holder),
        ))
    }

    /// A mark for each Stake that knows what `holder` does: none for a unit in the field.
    pub(super) fn marks_of(&self, holder: Holder) -> Marks {
        if matches!(holder, Holder::Unit(_)) {
            return 0;
        }
        rows(self.beacons.len())
            .filter(|row| self.holder_of_beacon_row(*row) == Some(holder))
            .fold(0, |marks, row| marks | mark_of(row))
    }

    /// Whether `teller` knows anything its list names that it has not told.
    fn has_something_to_say(&self, teller: &Teller) -> bool {
        let said = teller.list.entries().filter(|it| it.when == When::AtOnce);
        said.into_iter()
            .any(|entry| self.each_item(teller, entry.what, &mut |_| true))
    }

    /// What `teller` says: of each kind its list names, in the list's order, the freshest
    /// first, as many as a call carries; and how loud, for the loudest of them.
    fn to_say(&self, teller: &Teller) -> (Items, Option<crate::air::Loudness>) {
        let radio = self.rules.radio();
        let room = crate::math::index::row(radio.items.get());
        let mut items = Items::default();
        let mut loudness: Option<crate::air::Loudness> = None;
        for entry in teller.list.entries() {
            if entry.when != When::AtOnce {
                continue;
            }
            let from = items.len();
            self.each_item(teller, entry.what, &mut |item| {
                items.push_by_age(from, room, item);
                false
            });
            if items.len() > from {
                let said = entry.for_whom.loudness(radio);
                loudness = Some(loudness.map_or(said, |held| {
                    if held.voxels() < said.voxels() {
                        said
                    } else {
                        held
                    }
                }));
            }
        }
        (items, loudness)
    }

    /// Every item of the kind `what` that `teller` has not told, to `each`, until it
    /// answers `true`; `true` where it did.
    fn each_item(&self, teller: &Teller, what: What, each: &mut dyn FnMut(Item) -> bool) -> bool {
        match what {
            What::EnemyNear => self
                .first_look(teller.holder, None, |look| {
                    (Self::is_its_own_new_look(teller, &look) && each(Item::of_look(&look)))
                        .then_some(())
                })
                .is_some(),
            What::UnderAttack => self.each_hit(teller, each),
            What::CableCut => {
                let news = self.news_of(teller.holder).iter();
                news.filter(|news| {
                    news.kind == NewsKind::CableCut
                        && teller.is_new_cut(news.seen, self.tick.raw())
                        && news.medium == Medium::Told
                })
                .any(|news| each(Item::of_news(what, news)))
            }
            What::TargetGone => self.each_gone(teller, each),
            What::CommanderHunted => self.hunter(teller).is_some_and(each),
        }
    }

    /// Whether `look` is of an enemy, taken by the holder's own machines, and untold: one
    /// brought is told later than it was seen.
    fn is_its_own_new_look(teller: &Teller, look: &Look) -> bool {
        teller.is_new_before_speaking(look.seen)
            && look.told == look.seen
            && !look.is_by_radio()
            && crate::defend::enemy(teller.seat, look.owner)
    }

    /// The untold hits on `teller`, or on any Stake of the group it speaks for, each by its
    /// last: however long ago, since a set waits for its beat.
    fn each_hit(&self, teller: &Teller, each: &mut dyn FnMut(Item) -> bool) -> bool {
        let hit = |arms: Option<&crate::tables::Arms>| {
            let at = arms?.attacked_at;
            (at != NEVER_ATTACKED && teller.is_new_hit(at)).then_some(at)
        };
        let item = |subject: AssetId, at: [Fx; 3], seen: u32| Item {
            what: What::UnderAttack,
            subject: subject.raw(),
            whose: NO_ACTOR,
            kind: 0,
            blueprint: 0,
            detail: 0,
            at,
            seen,
        };
        match teller.set {
            SetRow::Unit(row) => {
                let id = self.units.ids().get(row).copied();
                let asset = id.and_then(|id| AssetId::of_unit(crate::tables::UnitId::new(id)).ok());
                let at = self.units.positions().get(row).copied();
                asset
                    .zip(at)
                    .zip(hit(self.units.arms().get(row)))
                    .is_some_and(|((asset, at), seen)| each(item(asset, at, seen)))
            }
            SetRow::Stake(_) => rows(self.beacons.len())
                .filter(|row| self.holder_of_beacon_row(*row) == Some(teller.holder))
                .filter(|row| self.beacons.stands(*row))
                .filter_map(|row| {
                    let id = BeaconId::new(*self.beacons.ids().get(row)?);
                    let at = self.beacons.positions().get(row).copied()?;
                    let seen = hit(self.beacons.arms().get(row))?;
                    Some(item(AssetId::of_beacon(id).ok()?, at, seen))
                })
                .any(each),
        }
    }

    /// The targets `teller`, or a Stake of the group it speaks for, was told are gone.
    fn each_gone(&self, teller: &Teller, each: &mut dyn FnMut(Item) -> bool) -> bool {
        let item = |gone: &Gone| Item {
            what: What::TargetGone,
            subject: gone.asset,
            whose: NO_ACTOR,
            kind: 0,
            blueprint: 0,
            detail: 0,
            at: gone.at,
            seen: gone.seen,
        };
        let of = |gone: Option<&Option<Gone>>| {
            let gone = gone.and_then(Option::as_ref);
            gone.filter(|gone| teller.is_new_before_speaking(gone.told))
                .map(item)
        };
        match teller.set {
            SetRow::Unit(row) => of(self.voices.unit_gone.get(row)).is_some_and(each),
            SetRow::Stake(_) => rows(self.beacons.len())
                .filter(|row| self.holder_of_beacon_row(*row) == Some(teller.holder))
                .filter_map(|row| of(self.voices.stake_gone.get(row)))
                .any(each),
        }
    }

    /// The enemy that has the Keybearer in range, where `teller` sees both: the nearest
    /// of those, ties to the lowest id. An enemy Stake is none, since nobody knows which
    /// carries a gun.
    fn hunter(&self, teller: &Teller) -> Option<Item> {
        let commander = self.commander_of(teller.seat)?;
        let row = self.units.row_of(commander).ok()?.index();
        let at = self.units.positions().get(row).copied()?;
        if !self.units.hit_points().get(row)?.is_alive() {
            return None;
        }
        let mut nearest: Option<((Sq, u32), Look)> = None;
        self.for_each_look(teller.holder, |look| {
            if !Self::is_its_own_new_look(teller, &look) {
                return;
            }
            let Some(range) = self.gun_range_of(&look) else {
                return;
            };
            let key = (Sq::between(look.at, at), look.asset);
            if key.0 <= Sq::of_radius(range) && nearest.is_none_or(|(held, _)| key < held) {
                nearest = Some((key, look));
            }
        });
        let (_, look) = nearest?;
        let target = Target::unit(&self.rules, UnitKind::Commander, at);
        let sees = match teller.set {
            SetRow::Unit(unit) => unit == row || self.unit_row_sees(unit, target),
            SetRow::Stake(_) => rows(self.beacons.len())
                .filter(|stake| self.holder_of_beacon_row(*stake) == Some(teller.holder))
                .any(|stake| self.stake_row_sees(stake, target)),
        };
        sees.then(|| {
            AssetId::of_unit(commander).ok().map(|commander| Item {
                what: What::CommanderHunted,
                subject: commander.raw(),
                whose: look.owner,
                kind: 0,
                blueprint: 0,
                detail: 0,
                at,
                seen: look.seen,
            })
        })?
    }

    /// How far the gun of what `look` shows reaches, for a unit or a building with one.
    fn gun_range_of(&self, look: &Look) -> Option<Fx> {
        let weapon = match AssetKind::from_id(look.kind)? {
            AssetKind::Unit => self.rules.unit(UnitKind::from_id(look.blueprint)?).weapon?,
            AssetKind::Structure => {
                self.rules
                    .structure(StructureKind::from_id(look.blueprint)?)?
                    .weapon?
            }
            _ => return None,
        };
        Some(weapon.range())
    }

    /// The raider in unit row `row`, of a force sent for `target`, sees that it is gone
    /// from `at`. One that stands at a Stake tells it at once.
    pub(crate) fn a_target_is_gone(&mut self, row: usize, target: u32, at: [Fx; 3]) {
        if self.on_the_air.copy(row).is_none() {
            return;
        }
        let now = self.tick.raw();
        let gone = Gone {
            asset: target,
            at,
            seen: now,
            told: now,
        };
        let slot = match usize::try_from(self.pictures.at_stake(row)) {
            Ok(stake) if stake < self.voices.stake_gone.len() => {
                self.voices.stake_gone.get_mut(stake)
            }
            _ => self.voices.unit_gone.get_mut(row),
        };
        // Once: a force strikes its target on every tick it stands there.
        if let Some(slot) = slot
            && slot.is_none_or(|held| held.asset != target)
        {
            *slot = Some(gone);
        }
    }
}

/// A Stake is asked before a unit where both had their turn on one tick.
const STAKES_FIRST: u8 = 0;
const THEN_UNITS: u8 = 1;

/// One of a holder's machines that could ask for it in a square.
///
/// The holder, the square, and then a Stake before a unit, by its row or its id; and the
/// row.
pub(super) type Ear = ((u8, u32), Square, (u8, u32), usize);

/// One with voices to be asked of: when its turn came, a Stake before a unit, its row.
type Due = (u32, u8, usize);

/// Room to work in, empty between ticks.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Hands {
    ears: Reserved<Ear>,
    due: Reserved<Due>,
    fresh: Reserved<Heard>,
}

impl Hands {
    /// Room for every machine of the match, and for every voice of a board.
    pub(crate) fn reserve(&mut self, machines: usize, voices: usize) {
        self.ears.reserve_total(machines);
        self.due.reserve_total(machines);
        self.fresh.reserve_total(voices);
    }
}

const fn holder_key(holder: Holder) -> (u8, u32) {
    match holder {
        Holder::Seat(seat) => (0, u32::from_le_bytes([seat.raw(), 0, 0, 0])),
        Holder::Group(row) => (1, count(row)),
        Holder::Unit(row) => (2, count(row)),
    }
}

impl World {
    /// The machines listen for voices, each on its tick of the round, and where a seat's
    /// share is spent the rest wait their turn. What is left of it counts for the air page.
    pub(super) fn hear_the_voices(&mut self) {
        if self.voices.board.is_empty() && !self.voices.is_counting() {
            return;
        }
        let Some(seats) = core::num::NonZeroU32::new(self.seats.len()) else {
            return;
        };
        let mut hands = core::mem::take(&mut self.voices.hands);
        if !self.voices.board.is_empty() {
            self.find_ears(&mut hands.ears);
        }
        for seat in rows(self.seats.len()) {
            let Some(seat) = self.seats.seats().get(seat).copied().map(SeatId::new) else {
                continue;
            };
            let mut share = share_of(seats);
            self.seat_listens(seat, &mut share, &mut hands);
            self.count_for_the_air_page(seat, Some(&mut share));
        }
        self.second_ears_follow(&hands.ears);
        hands.ears.clear();
        self.voices.hands = hands;
        let gone = self.asked_by_all();
        self.voices.drop_first(gone);
    }

    /// Every set that hears, sorted so that the first of each holder's in a square is
    /// the one that asks. One that hears nothing now is asked of nothing said till now.
    pub(super) fn find_ears(&mut self, ears: &mut Reserved<Ear>) {
        let deaf = Listener {
            through: self.tick.raw(),
            past: None,
        };
        ears.clear();
        let squares = self.rules.squares();
        for row in rows(self.beacons.len()) {
            let ear = self.stake_ear(row).filter(|_| self.stake_has_a_set(row));
            let placed =
                ear.and_then(|(holder, at)| Some((holder, squares.square_at(at.x, at.y)?)));
            if let Some((holder, square)) = placed {
                let rank = (STAKES_FIRST, count(row));
                ears.push((holder_key(holder), square, rank, row));
            } else if let Some(slot) = self.voices.stakes.get_mut(row) {
                *slot = deaf;
            }
        }
        for row in rows(self.units.len()) {
            let ear = self.unit_ear(row).filter(|_| self.unit_has_a_set(row));
            let placed =
                ear.and_then(|(holder, at)| Some((holder, squares.square_at(at.x, at.y)?)));
            let id = self.units.ids().get(row).copied();
            if let Some(((holder, square), id)) = placed.zip(id) {
                ears.push((holder_key(holder), square, (THEN_UNITS, id), row));
            } else if let Some(slot) = self.voices.units.get_mut(row) {
                *slot = deaf;
            }
        }
        for slot in self
            .voices
            .stakes
            .iter_mut()
            .skip(crate::math::index::row(self.beacons.len()))
        {
            *slot = deaf;
        }
        for slot in self
            .voices
            .units
            .iter_mut()
            .skip(crate::math::index::row(self.units.len()))
        {
            *slot = deaf;
        }
        ears.sort_unstable();
    }

    /// The machines that stood in another's place were asked of what it was.
    pub(super) fn second_ears_follow(&mut self, ears: &[Ear]) {
        let mut first: Option<(&Ear, Listener)> = None;
        for ear in ears {
            let (holder, square, (class, _), row) = ear;
            let column = match *class {
                STAKES_FIRST => &mut self.voices.stakes,
                _ => &mut self.voices.units,
            };
            let Some(slot) = column.get_mut(*row) else {
                continue;
            };
            match first {
                Some((of, came)) if (of.0, of.1) == (*holder, *square) => {
                    *slot = came.max(*slot);
                }
                _ => first = Some((ear, *slot)),
            }
        }
    }

    /// `seat`'s machines whose turn has come are asked, the one that waited longest first,
    /// until its share is spent.
    fn seat_listens(&mut self, seat: SeatId, share: &mut Share, hands: &mut Hands) {
        let now = self.tick.raw();
        hands.due.clear();
        let mut before: Option<&Ear> = None;
        for ear in &hands.ears {
            let (holder, square, (class, _), row) = ear;
            let is_first = before.is_none_or(|of| (of.0, of.1) != (*holder, *square));
            before = Some(ear);
            let (column, owners) = match *class {
                STAKES_FIRST => (&self.voices.stakes, self.beacons.seats()),
                _ => (&self.voices.units, self.units.seats()),
            };
            if !is_first || owners.get(*row) != Some(&seat.raw()) {
                continue;
            }
            let Some(listener) = column.get(*row) else {
                continue;
            };
            let due = listener.due(count(*row) % crate::ears::ROUND_TICKS);
            if due <= now {
                hands.due.push((due, *class, *row));
            }
        }
        hands.due.sort_unstable();
        for (_, class, row) in &hands.due {
            let who = match *class {
                STAKES_FIRST => SetRow::Stake(*row),
                _ => SetRow::Unit(*row),
            };
            if !self.listen_for_voices((seat, who), share, &mut hands.fresh) {
                break;
            }
        }
        hands.due.clear();
    }

    fn listener_mut(&mut self, set: SetRow) -> Option<&mut Listener> {
        match set {
            SetRow::Stake(row) => self.voices.stakes.get_mut(row),
            SetRow::Unit(row) => self.voices.units.get_mut(row),
        }
    }

    /// `who` is asked of every voice it was not asked of. `false` where the share was spent
    /// first: it goes on from there on the next tick.
    fn listen_for_voices(
        &mut self,
        (seat, who): (SeatId, SetRow),
        share: &mut Share,
        fresh: &mut Reserved<Heard>,
    ) -> bool {
        let now = self.tick.raw();
        let ear = match who {
            SetRow::Stake(row) => self.stake_ear(row),
            SetRow::Unit(row) => self.unit_ear(row),
        };
        let (Some((holder, at)), Some(mut listener)) = (ear, self.listener_mut(who).map(|it| *it))
        else {
            return true;
        };
        let begins = self.voices.place_of(listener);
        let mut done = true;
        if begins < self.voices.board.len() {
            if share.is_spent() {
                return false;
            }
            let looks = self.looks_held(holder);
            let held = self.heard_by(holder).len().saturating_add(looks);
            share.spend(LISTENER_WORK.saturating_add(count(held)));
            let theirs = self.marks_of(holder);
            let mut rose: Option<Rose> = None;
            fresh.clear();
            for place in begins..self.voices.board.len() {
                // Whoever's turn is begun is asked of one at least, so no turn is paid for
                // over and over.
                if place > begins && share.is_spent() {
                    done = false;
                    break;
                }
                let Some(voice) = self.voices.board.get(place).copied() else {
                    break;
                };
                listener.past = Some(voice.number);
                share.spend(PAIR_WORK);
                if self.is_known_to(&voice, (holder, theirs)) {
                    continue;
                }
                let Some(strength) = self.how_well(&voice, at, share) else {
                    continue;
                };
                share.spend(ROW_WORK);
                if self.takes_the_report((seat, who, holder), &voice, strength, share) {
                    continue;
                }
                if rose.is_none() {
                    rose = Rose::of(self.rules.squares(), at.x, at.y, None);
                }
                // E7: cannot miss: an ear stands on the map
                let Some(rose) = &rose else {
                    break;
                };
                fresh.push(heard_as(&voice, rose, strength, now));
            }
            for heard in fresh.iter() {
                self.write_heard(holder, *heard, true);
            }
            fresh.clear();
        }
        if done {
            listener = Listener {
                through: now,
                past: None,
            };
        }
        if let Some(slot) = self.listener_mut(who) {
            *slot = listener;
        }
        done
    }

    /// How many looks `holder` holds.
    fn looks_held(&self, holder: Holder) -> usize {
        match holder {
            Holder::Seat(seat) => self.sightings.rows_of(seat).len(),
            Holder::Group(row) => self.pictures.groups.looks(row).len(),
            Holder::Unit(row) => self.pictures.units.looks(row).len(),
        }
    }

    /// Whether `holder`, whose Stakes are `theirs`, knows `voice` for its own side's: its
    /// own call, one a unit brought word of, or for a unit in the field one its home Stake
    /// knew as it left.
    pub(super) fn is_known_to(&self, voice: &Voice, (holder, theirs): (Holder, Marks)) -> bool {
        let Holder::Unit(row) = holder else {
            return voice.known & theirs != 0;
        };
        let its_own = self
            .on_the_air
            .calls_of_unit(row)
            .is_some_and(|calls| calls.holds(voice.tick, voice.square));
        let parted = self.voices.parted.get(row).copied();
        let home = self.units.homes().get(row).copied();
        its_own
            || (parted.is_some_and(|parted| parted >= voice.tick)
                && home
                    .and_then(|home| self.beacons.row_of(home).ok())
                    .is_some_and(|home| voice.known & mark_of(home.index()) != 0))
    }

    /// How well a set at `at` hears `voice`: the line is asked only where it would matter.
    fn how_well(&self, voice: &Voice, at: End, share: &mut Share) -> Option<Strength> {
        let (from, to) = ((voice.from, Aerial::SET), (at, Aerial::SET));
        let sound = Sound::new(voice.loudness, from, to, Floor::QUIET);
        over_the_ground(&sound, (voice.from, at), self.land().heights, Some(share))
    }

    /// Where `voice` is heard well enough, says it is of the reader's side and was made on
    /// a beat the reader takes for unused, it is read: everything it tells is told to
    /// `holder`, unconfirmed, and `true`.
    ///
    /// A reader with no word of the page, or of another press of it, takes every beat for
    /// unused (`sensing.md`, section 3.7). A Stake then knows that page from the voice, with
    /// this beat used; a unit in the field keeps its own Stake's page and no other.
    fn takes_the_report(
        &mut self,
        (seat, who, holder): (SeatId, SetRow, Holder),
        voice: &Voice,
        strength: Strength,
        share: &mut Share,
    ) -> bool {
        if strength < Strength::Clear || voice.claimed.seat != seat.raw() {
            return false;
        }
        let (stake, press, length) = voice.page;
        let reader = match who {
            SetRow::Stake(row) => Some(row),
            SetRow::Unit(row) => usize::try_from(self.pictures.at_stake(row))
                .ok()
                .filter(|_| !matches!(holder, Holder::Unit(_))),
        };
        let word = match (reader, who) {
            (Some(reader), _) => self.on_the_air.word(reader, stake),
            (None, SetRow::Unit(row)) => {
                self.on_the_air.copy(row).filter(|copy| copy.stake == stake)
            }
            (None, SetRow::Stake(_)) => None,
        };
        let word = word.filter(|word| word.press == press);
        let beat = Beat::at(Tick::new(voice.tick), self.rules.radio().beat).on(length);
        if word.is_some_and(|word| word.used.holds(beat)) {
            return false;
        }
        match (reader, who) {
            (Some(_), _) => {
                let learnt = PageCopy {
                    stake,
                    press,
                    length,
                    used: Beats::NONE,
                }
                .with(beat);
                for row in rows(self.beacons.len()) {
                    if self.holder_of_beacon_row(row) == Some(holder) {
                        self.on_the_air.learn(row, learnt);
                    }
                }
            }
            (None, SetRow::Unit(row)) => {
                if let Some(word) = word {
                    self.on_the_air.set_copy(row, Some(word.with(beat)));
                }
            }
            (None, SetRow::Stake(_)) => {}
        }
        let now = self.tick.raw();
        for item in voice.items.iter() {
            share.spend(ROW_WORK);
            if let Some(look) = item.look(now) {
                self.tell(holder, look);
            }
            // A cut mended since it was said is no news.
            let stands = item
                .news()
                .is_none_or(|news| self.learn(holder, news, super::news::How::Radio).is_some());
            if stands && holder == Holder::Seat(seat) {
                self.tell_of_a_report(seat, item);
            }
        }
        // What is gone through once more to take it in: the Stakes, for its page and for who
        // knows it, the rows of sound, and for home the calls of the Push.
        let stakes = self.beacons.len().saturating_mul(2);
        share.spend(stakes.saturating_add(count(self.heard_by(holder).len())));
        self.know_for_its_own(holder, voice.tick, voice.square);
        if holder == Holder::Seat(seat) {
            share.spend(count(self.voices.logged_mut().len()));
            let (caller, tick) = (voice.claimed, voice.tick);
            let from = self.bearing_of(who, voice, strength);
            self.tell_of_own_calls(Some((caller, tick, from)));
        }
        true
    }

    /// Where `set` heard `voice` from.
    fn bearing_of(&self, set: SetRow, voice: &Voice, strength: Strength) -> Option<Patch> {
        let (_, at) = match set {
            SetRow::Stake(row) => self.stake_ear(row)?,
            SetRow::Unit(row) => self.unit_ear(row)?,
        };
        let rose = Rose::of(self.rules.squares(), at.x, at.y, None)?;
        Some(rose.patch(voice.square, strength))
    }

    /// `holder` knows what was said on `tick` in `square` for its own side's: every Stake of
    /// its knows it, and what it took it for is dropped.
    fn know_for_its_own(&mut self, holder: Holder, tick: u32, square: Square) {
        let marks = self.marks_of(holder);
        self.voices.mark(tick, square, marks);
        self.forget_heard(holder, |row| {
            row.is_a_voice() && (row.first, row.source) == (tick, square)
        });
    }

    /// Whether `heard`, told to `holder`, is a voice one of its Stakes knows for its own
    /// side's.
    pub(super) fn is_an_own_voice(&self, holder: Holder, heard: &Heard) -> bool {
        heard.is_a_voice()
            && self
                .voices
                .numbered(heard.noise)
                .is_some_and(|voice| self.is_known_to(voice, (holder, self.marks_of(holder))))
    }

    /// The unit in `row`, back at the Stake in `stake`, one of `holder`'s, tells of its
    /// last calls: those voices are known there for its own. And it hands on what target it
    /// saw go.
    pub(super) fn tell_of_its_calls(&mut self, row: usize, (holder, stake): (Holder, usize)) {
        if let Some(calls) = self.on_the_air.calls_of_unit(row) {
            for spoken in [Some(calls.last), calls.before].into_iter().flatten() {
                self.know_for_its_own(holder, spoken.tick.raw(), spoken.square);
            }
        }
        self.voices.hand_the_gone(row, stake, self.tick.raw());
    }

    /// The unit in `row` leaves a Stake.
    pub(super) fn parts(&mut self, row: usize) {
        if !self.on_the_air.has_begun() {
            return;
        }
        let now = self.tick.raw();
        if let Some(slot) = self.voices.parted.get_mut(row) {
            *slot = now;
        }
    }

    /// Each seat is told of its own calls of the Push that it did not know of: of those
    /// whose set is back in touch, and of the one `taken` by radio.
    pub(super) fn tell_of_own_calls(&mut self, taken: Option<(Speaker, u32, Option<Patch>)>) {
        let now = self.tick.raw();
        for at in 0..self.voices.logged_mut().len() {
            let Some(call) = self.voices.logged_mut().get(at).copied() else {
                return;
            };
            if call.told.is_some() {
                continue;
            }
            let told = match taken {
                Some((who, tick, from)) => {
                    ((call.claimed, call.tick) == (who, tick)).then_some((now, from))
                }
                None => self.is_back_in_touch(call.claimed).then_some((now, None)),
            };
            if told.is_none() {
                continue;
            }
            if let Some(slot) = self.voices.logged_mut().get_mut(at) {
                slot.told = told;
            }
            self.emit(
                self.tick,
                Emission::of(EventKind::OwnCallKnown)
                    .seat(SeatId::new(call.seat))
                    .subject(AssetId::new(call.claimed.asset))
                    .at(Position::from_array(call.place))
                    .value(i64::from(call.tick)),
            );
        }
    }

    /// Whether `who` stands or lives, and its seat hears from it.
    fn is_back_in_touch(&self, who: Speaker) -> bool {
        let asset = AssetId::new(who.asset);
        let seat = SeatId::new(who.seat);
        let holder = match asset.tag() {
            AssetId::TAG_BEACON => self
                .beacons
                .row_of(BeaconId::new(asset.index()))
                .ok()
                .filter(|row| self.beacons.stands(row.index()))
                .and_then(|row| self.holder_of_beacon_row(row.index())),
            AssetId::TAG_UNIT => self
                .units
                .row_of(crate::tables::UnitId::new(asset.index()))
                .ok()
                .filter(|row| self.lives_in(row.index()))
                .and_then(|row| self.holder_of_unit_row(row.index())),
            _ => None,
        };
        speaks_for(holder, seat)
    }

    /// `seat` is told that a report brought `item`.
    fn tell_of_a_report(&mut self, seat: SeatId, item: &Item) {
        self.emit(
            self.tick,
            Emission::of(EventKind::ReportTaken)
                .seat(seat)
                .subject(AssetId::new(item.subject))
                .at(Position::from_array(item.at))
                .value(i64::from(item.what.id())),
        );
    }

    /// Count the enemy Masts each of `seat`'s waiting calls carries to, as far as the seat
    /// knows where they stand and what the ground is, with what is left of `share`; with no
    /// share to keep to, all of them.
    fn count_for_the_air_page(&mut self, seat: SeatId, mut share: Option<&mut Share>) {
        while let Some(call) = self.voices.waiting_of(seat.raw()).first().copied() {
            if share.as_ref().is_some_and(|share| share.is_spent()) {
                return;
            }
            let Some((mast, at)) = self.enemy_mast_after(seat, call.after) else {
                self.voices.counted(seat.raw(), false);
                continue;
            };
            if let Some(share) = &mut share {
                share.spend(PAIR_WORK);
            }
            let ends = (call.from, at);
            let hears = Aerial::Mast(Shape::Round);
            let sound = Sound::new(
                call.loudness,
                (ends.0, Aerial::SET),
                (at, hears),
                Floor::QUIET,
            );
            let ground = self.seat_graphs.get(usize::from(seat.raw()));
            // E7: rule: a match has a graph for each of its seats, and a call is a seat's
            let Some(ground) = ground.map(crate::pathing::graph::SeatGraph::surface) else {
                self.voices.counted(seat.raw(), false);
                continue;
            };
            if over_the_ground(&sound, ends, ground, share.as_deref_mut()).is_some() {
                self.voices.counted(seat.raw(), true);
            } else {
                self.voices.asked_up_to(seat.raw(), mast);
            }
        }
    }

    /// The first enemy Mast after the asset `after` that `seat` remembers, and where its
    /// set is.
    pub(super) fn enemy_mast_after(&self, seat: SeatId, after: u32) -> Option<(u32, End)> {
        let eye = self.rules.structure(StructureKind::RadioMast)?.heights.eye;
        self.first_look(Holder::Seat(seat), Some(after), |look| {
            let is_one = crate::defend::enemy(seat, look.owner)
                && AssetKind::from_id(look.kind) == Some(AssetKind::Structure)
                && StructureKind::from_id(look.blueprint) == Some(StructureKind::RadioMast);
            is_one
                .then(|| Some((look.asset, crate::sight::end(look.at, eye)?)))
                .flatten()
        })
    }

    /// The Push is over: every call still waiting is counted for the recap.
    pub(crate) fn finish_the_air_page(&mut self) {
        for seat in rows(self.seats.len()) {
            if let Some(seat) = self.seats.seats().get(seat).copied() {
                self.count_for_the_air_page(SeatId::new(seat), None);
            }
        }
    }
}

/// A seat's share of a tick.
#[cfg(not(test))]
const fn share_of(seats: core::num::NonZeroU32) -> Share {
    Share::of(seats)
}

/// A seat's share of a tick, or the smaller one a test set.
#[cfg(test)]
fn share_of(seats: core::num::NonZeroU32) -> Share {
    super::voices_tests::share().unwrap_or(Share::of(seats))
}

/// How well `sound` is heard between `ends` over `ground`, which is asked about the line
/// only where it would matter.
pub(super) fn over_the_ground(
    sound: &Sound,
    (from, to): (End, End),
    ground: &crate::pathing::surface::Surface,
    share: Option<&mut Share>,
) -> Option<Strength> {
    let open = sound.strength(false)?;
    let behind = sound.strength(true);
    if behind == Some(open) {
        return behind;
    }
    let line = ground.walk(from, to);
    if let Some(share) = share {
        share.spend(LINE_WORK.saturating_add(line.read));
    }
    if line.clear { Some(open) } else { behind }
}

/// `voice` as one that heard it `strength` well on `now` has it: what it is said to be only
/// where it was clear, and what it is where it was plain.
fn heard_as(voice: &Voice, rose: &Rose, strength: Strength, now: u32) -> Heard {
    Heard {
        noise: voice.number,
        source: voice.square,
        made_by: voice.made_by,
        sounds_like: match strength {
            Strength::Faint => SoundKind::Voice,
            Strength::Clear => voice.sounds_like,
            Strength::Plain => voice.made_by,
        },
        patch: rose.patch(voice.square, strength),
        strength,
        first: voice.tick,
        last: voice.tick,
        told: now,
        looked: Patch::EMPTY,
        handed: false,
        announced: false,
    }
}
