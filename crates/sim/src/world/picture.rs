// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How news moves (M7's `sense1b`; `docs/design/sensing.md`, sections 3.1 and
//! 3.2): along whole cable, and on foot.
//!
//! A sensor writes what it sees to its **holder** ([`World::holder_at_walk`]):
//! a Stake's sphere, guns and buildings to their Stake's group, a unit at a
//! standing Stake of its seat to that Stake's group, any other unit to its own
//! list. A unit that comes to a Stake reports its list to the Stake's group,
//! whole; one that leaves is handed what the group knows, its target first,
//! then the freshest looks, as many as its room holds ([`World::units_report`]).
//! At the tick's end the cable pass re-forms the groups: a cut leaves each
//! side with what it knew, a join merges the pictures, and the group that
//! holds the seat's oldest standing Stake speaks for the seat
//! ([`World::regroup`]).

use super::World;
use crate::attack::Party;
use crate::holdfast::Grade;
use crate::knowledge::AssetId;
use crate::math::fixed::{Fx, Sq};
use crate::picture::{
    Glimpse, HOLDER_SEAT, Holder, Look, NO_HOLDER, NO_KEY, Notice, Reach, Strike, Struck, Word,
    Wrote,
};
use crate::tables::{SeatId, Sighted, UnitKind};

impl World {
    /// The holder beacon row `row`'s sensors write to: its group's, as the
    /// last tick's end left it. A Stake placed since is a group of one, named
    /// by itself. `None` for a row that holds no seat's beacon.
    #[must_use]
    pub(crate) fn holder_of_beacon_row(&self, row: usize) -> Option<Holder> {
        let seat = SeatId::new(*self.beacons.seats().get(row)?);
        if !seat.is_some() {
            return None;
        }
        Some(match self.pictures.group_of(row) {
            HOLDER_SEAT => Holder::Seat(seat),
            NO_HOLDER => Holder::Group(row),
            name => Holder::Group(usize::try_from(name).ok()?),
        })
    }

    /// The holder unit row `row` writes to: the group of the Stake it stood
    /// at as the last tick left it, or its own list.
    #[must_use]
    pub(crate) fn holder_of_unit_row(&self, row: usize) -> Option<Holder> {
        match self.pictures.at_stake(row) {
            NO_HOLDER => Some(Holder::Unit(row)),
            stake => {
                let stake = usize::try_from(stake).ok()?;
                // A unit writes only into a group of its own seat's. No run
                // reaches the other arm: `stake_fell` clears every unit's
                // Stake before the row can change seats.
                let own = self.units.seats().get(row)? == self.beacons.seats().get(stake)?;
                if own {
                    self.holder_of_beacon_row(stake)
                } else {
                    Some(Holder::Unit(row))
                }
            }
        }
    }

    /// The holder structure row `row` writes to: its home Stake's group.
    #[must_use]
    pub(crate) fn holder_of_structure_row(&self, row: usize) -> Option<Holder> {
        let home = *self.structures.homes().get(row)?;
        let beacon = self.beacons.row_of(home).ok()?.index();
        self.holder_of_beacon_row(beacon)
    }

    /// The holder of the sensor at position `at` of the sensor walk
    /// ([`World::sensor_at`]): every beacon row, then every unit row, then
    /// every structure row.
    #[must_use]
    pub(crate) fn holder_at_walk(&self, at: usize) -> Option<Holder> {
        let beacons = crate::math::index::row(self.beacons.len());
        let units = crate::math::index::row(self.units.len());
        if at < beacons {
            self.holder_of_beacon_row(at)
        } else if at < beacons.saturating_add(units) {
            self.holder_of_unit_row(at.saturating_sub(beacons))
        } else {
            self.holder_of_structure_row(at.saturating_sub(beacons.saturating_add(units)))
        }
    }

    /// The Stake, by its beacon row, whose sensor stands at position `at` of the
    /// sensor walk ([`World::sensor_at`]): a beacon row is its own, a unit's
    /// the Stake it stood at as the last tick left it, and a structure's its
    /// home. `None` for a unit away from every Stake.
    #[must_use]
    pub(crate) fn stake_at_walk(&self, at: usize) -> Option<usize> {
        let beacons = crate::math::index::row(self.beacons.len());
        let units = crate::math::index::row(self.units.len());
        if at < beacons {
            Some(at)
        } else if at < beacons.saturating_add(units) {
            match self.pictures.at_stake(at.saturating_sub(beacons)) {
                NO_HOLDER => None,
                stake => usize::try_from(stake).ok(),
            }
        } else {
            let row = at.saturating_sub(beacons.saturating_add(units));
            let home = *self.structures.homes().get(row)?;
            Some(self.beacons.row_of(home).ok()?.index())
        }
    }

    /// The word a look taken now carries from the sensor at position `at` of
    /// the sensor walk (`docs/design/sensing.md`, section 3.3, "Unconfirmed"):
    /// unconfirmed from a Stake's sphere, gun or building where that Stake's
    /// grade in force is below Vouched or it is in doubt (item 337 (2);
    /// `study.md`, section 3.7), and confirmed from a unit, which saw it
    /// itself, whatever Stake it stands at.
    #[must_use]
    pub(crate) fn word_at_walk(&self, at: usize) -> Word {
        let beacons = crate::math::index::row(self.beacons.len());
        let units = crate::math::index::row(self.units.len());
        let stake = if at < beacons {
            self.beacons
                .ids()
                .get(at)
                .map(|id| crate::tables::BeaconId::new(*id))
        } else if at < beacons.saturating_add(units) {
            return Word::Confirmed;
        } else {
            self.structures
                .homes()
                .get(at.saturating_sub(beacons.saturating_add(units)))
                .copied()
        };
        let trusted = stake.is_some_and(|stake| {
            self.grade_in_force(stake)
                .is_some_and(|grade| grade >= Grade::Vouched)
                && !self.beacons.is_in_doubt(stake)
        });
        if trusted {
            Word::Confirmed
        } else {
            Word::Unconfirmed {
                trusted: None,
                medium: crate::picture::Medium::Told,
            }
        }
    }

    /// The word a look taken now carries from the structure in `row`: its home
    /// Stake's ([`World::word_at_walk`]).
    #[must_use]
    pub(crate) fn word_of_structure_row(&self, row: usize) -> Word {
        let before = self.beacons.len().saturating_add(self.units.len());
        self.word_at_walk(crate::math::index::row(before).saturating_add(row))
    }

    /// The seat whose holder `holder` is.
    #[must_use]
    pub(crate) fn seat_of_holder(&self, holder: Holder) -> Option<SeatId> {
        let seat = match holder {
            Holder::Seat(seat) => seat,
            Holder::Group(row) => SeatId::new(*self.beacons.seats().get(row)?),
            Holder::Unit(row) => SeatId::new(*self.units.seats().get(row)?),
        };
        seat.is_some().then_some(seat)
    }

    /// How many looks `holder` may keep (section 3.3): the seat's picture
    /// its whole room; a group `sensing.group_room_per_stake` for each Stake
    /// in it, up to the same; a unit `sensing.unit_room`.
    #[must_use]
    pub(crate) fn picture_cap(&self, holder: Holder) -> u32 {
        let whole = self.sightings.per_seat();
        match holder {
            Holder::Seat(_) => whole,
            Holder::Group(name) => {
                // E7: cannot miss: a beacon row, which the table counts in `u32`
                let named = u32::try_from(name).unwrap_or(u32::MAX);
                let members = self
                    .pictures
                    .group_of
                    .iter()
                    .enumerate()
                    .filter(|(row, holder)| {
                        **holder == named || (*row == name && **holder == NO_HOLDER)
                    })
                    .count();
                // E7: cannot miss: a count of beacon rows, which the table counts in `u32`
                let members = u32::try_from(members.max(1)).unwrap_or(u32::MAX);
                self.rules
                    .sensing()
                    .group_room_per_stake
                    .get()
                    .saturating_mul(members)
                    .min(whole)
            }
            Holder::Unit(_) => self.rules.sensing().unit_room.get(),
        }
    }

    /// The id the block of `holder` is kept for: the naming Stake's or the
    /// unit's. `None` for the seat's picture, which has no block.
    pub(super) fn block_key(&self, holder: Holder) -> Option<u32> {
        match holder {
            Holder::Seat(_) => None,
            Holder::Group(row) => self.beacons.ids().get(row).copied(),
            Holder::Unit(row) => self.units.ids().get(row).copied(),
        }
    }

    /// Tell `holder` of `look`: the fresher look wins, a trusted look and an
    /// unconfirmed one each among its own, and a look taken at or before the
    /// tick the holder struck its contact off is no news
    /// ([`crate::picture::Blocks::write`]). A commander whose list is full
    /// keeps the contacts its orders name before any other
    /// ([`orders_name`]), since an order brings what it names.
    pub(crate) fn tell(&mut self, holder: Holder, look: Look) -> Wrote {
        let cap = self.picture_cap(holder);
        match holder {
            Holder::Seat(seat) => {
                let b = usize::from(seat.raw());
                let since = match self.pictures.seat_struck.struck_at(b, look.asset) {
                    Some(strike) => look.since_strike(strike),
                    None => Some(look),
                };
                let Some(look) = since else {
                    return Wrote::Struck;
                };
                let outcome = self.sightings.see(seat, look);
                self.sighting_drops.count(seat, outcome);
                let wrote = match outcome {
                    Sighted::Again => Wrote::Again,
                    Sighted::New => Wrote::New,
                    Sighted::NewOverStalest => Wrote::NewOverOldest,
                    Sighted::Older => return Wrote::Older,
                    Sighted::Refused => return Wrote::Refused,
                };
                // A trusted look ends the strike; an unconfirmed one stands
                // beside it.
                self.pictures.seat_struck.settle_strike(b, &look);
                wrote
            }
            Holder::Group(row) => {
                let Some(key) = self.block_key(holder) else {
                    return Wrote::Refused;
                };
                self.pictures.groups.claim(row, key);
                self.pictures.groups.write(row, look, cap)
            }
            Holder::Unit(row) => {
                let Some(key) = self.block_key(holder) else {
                    return Wrote::Refused;
                };
                let orders = self.commanded_by_row(row);
                let plan = orders.and_then(|seat| self.interpreter.plan(seat));
                let commanders = &self.commanders;
                self.pictures.units.claim(row, key);
                self.pictures
                    .units
                    .write_sparing(row, look, cap, |asset| orders_name(plan, commanders, asset))
            }
        }
    }

    /// The seat, by its index, whose commander unit row `row` holds; `None`
    /// for any other unit.
    fn commanded_by_row(&self, row: usize) -> Option<usize> {
        let id = self.units.ids().get(row)?;
        let seat = SeatId::new(*self.units.seats().get(row)?);
        self.commander_of(seat)
            .is_some_and(|commander| commander.raw() == *id)
            .then(|| usize::from(seat.raw()))
    }

    /// Strike `asset` off `holder` by `strike`: the place of each look it
    /// answers was seen empty (section 3.3, "Seen gone";
    /// [`crate::picture::Blocks::strike`]). A group and a seat keep the look
    /// they were last told of a unit by, past the strike ([`World::notices_of`]).
    pub(crate) fn strike_off(&mut self, holder: Holder, asset: u32, strike: Strike) {
        self.strike_off_told(
            holder,
            Struck {
                asset,
                strike,
                told: None,
            },
        );
    }

    /// [`World::strike_off`], of a row another picture kept, whose `told` moves
    /// with it.
    fn strike_off_told(&mut self, holder: Holder, gone: Struck) {
        let Struck { asset, strike, .. } = gone;
        let keeps =
            !matches!(holder, Holder::Unit(_)) && AssetId::new(asset).tag() == AssetId::TAG_UNIT;
        let told = if keeps {
            gone.told.max(self.notices_of(holder, asset).max())
        } else {
            None
        };
        let gone = Struck { told, ..gone };
        match holder {
            Holder::Seat(seat) => {
                let mut left = None;
                if let Some(slot) = self.sightings.slot_of(seat, asset)
                    && let Some(look) = self.sightings.look(slot)
                {
                    left = look.struck(strike);
                    match left {
                        Some(rest) => self.sightings.set_look(slot, rest),
                        None => self.sightings.forget(slot),
                    }
                }
                let Some(strike) = strike.beside(left.as_ref()) else {
                    return;
                };
                self.pictures
                    .seat_struck
                    .claim(usize::from(seat.raw()), u32::from(seat.raw()));
                self.pictures
                    .seat_struck
                    .strike(usize::from(seat.raw()), Struck { strike, ..gone });
            }
            Holder::Group(row) | Holder::Unit(row) => {
                let Some(key) = self.block_key(holder) else {
                    return;
                };
                let blocks = match holder {
                    Holder::Group(_) => &mut self.pictures.groups,
                    _ => &mut self.pictures.units,
                };
                blocks.claim(row, key);
                blocks.strike(row, gone);
            }
        }
    }

    /// What `holder`, a group or a seat, was told of `asset`, as far as its
    /// picture keeps it: by the look it holds, by the trusted one beside it, and
    /// by the last one it has since struck off.
    pub(crate) fn notices_of(
        &self,
        holder: Holder,
        asset: u32,
    ) -> impl Iterator<Item = Notice> + use<> {
        let look = self.look_in(holder, asset);
        let sure = look.as_ref().and_then(Look::trusted);
        let gone = match holder {
            Holder::Seat(seat) => self
                .pictures
                .seat_struck
                .struck_row(usize::from(seat.raw()), asset),
            Holder::Group(row) => self
                .block_key(holder)
                .filter(|key| self.pictures.groups.is_for(row, *key))
                .and_then(|_| self.pictures.groups.struck_row(row, asset)),
            Holder::Unit(_) => None,
        };
        let of = |glimpse: Glimpse| Notice {
            told: glimpse.told,
            seen: glimpse.seen,
        };
        [
            look.map(|look| of(look.glimpse())),
            sure.map(of),
            gone.and_then(|gone| gone.told),
        ]
        .into_iter()
        .flatten()
    }

    /// The look `holder` keeps of `asset`.
    #[must_use]
    pub(crate) fn look_in(&self, holder: Holder, asset: u32) -> Option<Look> {
        match holder {
            Holder::Seat(seat) => {
                let slot = self.sightings.slot_of(seat, asset)?;
                self.sightings.look(slot)
            }
            Holder::Group(row) => self
                .block_key(holder)
                .filter(|key| self.pictures.groups.is_for(row, *key))
                .and_then(|_| self.pictures.groups.look_of(row, asset)),
            Holder::Unit(row) => self
                .block_key(holder)
                .filter(|key| self.pictures.units.is_for(row, *key))
                .and_then(|_| self.pictures.units.look_of(row, asset)),
        }
    }

    /// Whether `from` holds anything `to` does not know: a look `to` holds
    /// no look of, or an older one, or only a doubtful one where `from`'s is
    /// trusted ([`World::is_news_to`]), or a contact struck off that `to`
    /// holds a look of which the strike answers.
    #[must_use]
    pub(crate) fn news_for(&self, from: Holder, to: Holder) -> bool {
        let mut news = false;
        self.for_each_look(from, |look| {
            news = news || self.is_news_to(&look, to);
        });
        news || self.struck_of(from).iter().any(|gone| {
            self.look_in(to, gone.asset)
                .is_some_and(|held| held.struck(gone.strike) != Some(held))
        })
    }

    /// Whether `look` tells `to` something: `to` holds no look of its
    /// contact, or an older one, or one with no trusted look as fresh as
    /// `look`'s (`docs/design/sensing.md`, section 3.3: a doubtful word never
    /// stands in for a trusted one), less what `to` has struck off since.
    #[must_use]
    pub(crate) fn is_news_to(&self, look: &Look, to: Holder) -> bool {
        let Some(held) = self.look_in(to, look.asset) else {
            return true;
        };
        let strike = self
            .struck_of(to)
            .iter()
            .find(|gone| gone.asset == look.asset)
            .map(|gone| gone.strike);
        let fresh = match strike {
            Some(strike) => look.since_strike(strike),
            None => Some(*look),
        };
        fresh.is_some_and(|look| held.seen < look.seen || look.trusted_over(&held))
    }

    /// Every look `holder` keeps, in asset order, to `each`. Allocates
    /// nothing.
    pub(crate) fn for_each_look(&self, holder: Holder, mut each: impl FnMut(Look)) {
        self.first_look(holder, None, |look| {
            each(look);
            None::<()>
        });
    }

    /// What `of` answers for the first look `holder` keeps, in asset order and
    /// past the asset `after` where it names one, that it answers for; `None`
    /// when it answers for none. It reads no look past that one, so a walk that
    /// writes the picture between two answers and goes on from the last one's
    /// asset reads each look once. Allocates nothing.
    pub(crate) fn first_look<T>(
        &self,
        holder: Holder,
        after: Option<u32>,
        of: impl FnMut(Look) -> Option<T>,
    ) -> Option<T> {
        let passed = |asset: u32| after.is_some_and(|after| asset <= after);
        let (blocks, row) = match holder {
            Holder::Seat(seat) => {
                let rows = self.sightings.rows_of(seat);
                let skip = self
                    .sightings
                    .assets()
                    .get(rows.clone())?
                    .partition_point(|asset| passed(*asset));
                return rows
                    .skip(skip)
                    .filter_map(|slot| self.sightings.look(slot))
                    .find_map(of);
            }
            Holder::Group(row) => (&self.pictures.groups, row),
            Holder::Unit(row) => (&self.pictures.units, row),
        };
        if !blocks.is_for(row, self.block_key(holder)?) {
            return None;
        }
        let looks = blocks.looks(row);
        let skip = looks.partition_point(|look| passed(look.asset));
        looks.get(skip..)?.iter().copied().find_map(of)
    }

    /// How many looks `holder` keeps: what [`World::look_at`] counts to.
    #[must_use]
    pub(crate) fn picture_len(&self, holder: Holder) -> usize {
        match holder {
            Holder::Seat(seat) => self.sightings.rows_of(seat).len(),
            Holder::Group(row) => match self.block_key(holder) {
                Some(key) if self.pictures.groups.is_for(row, key) => {
                    self.pictures.groups.looks(row).len()
                }
                _ => 0,
            },
            Holder::Unit(row) => match self.block_key(holder) {
                Some(key) if self.pictures.units.is_for(row, key) => {
                    self.pictures.units.looks(row).len()
                }
                _ => 0,
            },
        }
    }

    /// The `i`th look `holder` keeps, in asset order for a group or a unit
    /// and in the seat table's order for the seat; `None` past
    /// [`World::picture_len`]. Lets a reader walk a picture by index while it
    /// writes elsewhere.
    #[must_use]
    pub(crate) fn look_at(&self, holder: Holder, i: usize) -> Option<Look> {
        match holder {
            Holder::Seat(seat) => {
                let rows = self.sightings.rows_of(seat);
                let slot = rows.start.checked_add(i).filter(|slot| *slot < rows.end)?;
                self.sightings.look(slot)
            }
            Holder::Group(row) => self
                .block_key(holder)
                .filter(|key| self.pictures.groups.is_for(row, *key))
                .and_then(|_| self.pictures.groups.looks(row).get(i).copied()),
            Holder::Unit(row) => self
                .block_key(holder)
                .filter(|key| self.pictures.units.is_for(row, *key))
                .and_then(|_| self.pictures.units.looks(row).get(i).copied()),
        }
    }

    /// The holder whose picture beacon `beacon`'s mandate reads: its group's
    /// (section 4).
    #[must_use]
    pub(crate) fn picture_of_beacon(&self, beacon: crate::tables::BeaconId) -> Option<Holder> {
        let row = self.beacons.row_of(beacon).ok()?.index();
        self.holder_of_beacon_row(row)
    }

    /// Tell `beacon`'s group that the Stake `target` stands where it does, seen
    /// now: what a layout's order knows of the Stake it names
    /// ([`crate::layout`]). Nothing for either that is no standing Stake.
    pub(crate) fn tell_where_it_stands(
        &mut self,
        beacon: crate::tables::BeaconId,
        target: crate::tables::BeaconId,
    ) {
        let beacons = &self.beacons;
        let stake = beacons.row_of(target).ok().and_then(|row| {
            let owner = beacons.seats().get(row.index()).copied()?;
            let at = beacons.positions().get(row.index()).copied()?;
            Some((owner, at))
        });
        let (Some((owner, at)), Some(group), Ok(asset)) = (
            stake,
            self.picture_of_beacon(beacon),
            AssetId::of_beacon(target),
        ) else {
            return;
        };
        self.tell(group, self.standing_now(asset, owner, None, at));
    }

    /// Tell `seat` of every standing Stake and structure of the other seats', as
    /// if a sensor of its in touch saw each this tick. For a harness.
    pub fn know_buildings_directly(&mut self, seat: SeatId) {
        let mut looks: Vec<Look> = Vec::new();
        let beacons = &self.beacons;
        for (((id, owner), hp), at) in beacons
            .ids()
            .iter()
            .zip(beacons.seats())
            .zip(beacons.hit_points())
            .zip(beacons.positions())
        {
            if let Ok(asset) = AssetId::of_beacon(crate::tables::BeaconId::new(*id))
                && hp.is_alive()
            {
                looks.push(self.standing_now(asset, *owner, None, *at));
            }
        }
        let structures = &self.structures;
        for ((((id, owner), kind), hp), at) in structures
            .ids()
            .iter()
            .zip(structures.seats())
            .zip(structures.kinds())
            .zip(structures.hit_points())
            .zip(structures.positions())
        {
            if let Ok(asset) = AssetId::of_structure(crate::tables::StructureId::new(*id))
                && hp.is_alive()
            {
                looks.push(self.standing_now(asset, *owner, Some(*kind), *at));
            }
        }
        for look in looks {
            if look.owner != seat.raw() && SeatId::new(look.owner).is_some() {
                self.tell(Holder::Seat(seat), look);
            }
        }
    }

    /// A look, taken now, at `owner`'s Stake, or structure of `kind`, at `at`.
    fn standing_now(&self, asset: AssetId, owner: u8, kind: Option<u8>, at: [Fx; 3]) -> Look {
        let now = self.tick.raw();
        let what = match kind {
            None => crate::knowledge::AssetKind::Beacon,
            Some(_) => crate::knowledge::AssetKind::Structure,
        };
        Look {
            asset: asset.raw(),
            owner,
            kind: what.id(),
            blueprint: kind.unwrap_or(crate::tables::NO_BLUEPRINT),
            at,
            seen: now,
            told: now,
            word: Word::Confirmed,
        }
    }

    /// What beacon `beacon`'s picture holds of `asset`, as an
    /// [`crate::knowledge::AssetId::raw`]: the place it was last seen and
    /// the tick it was seen on (M7's `sense1b`). `None` for a contact it does
    /// not hold, or a `beacon` that no longer stands. A read, as
    /// [`World::sightings`] is the seat's.
    #[must_use]
    pub fn picture_holds(
        &self,
        beacon: crate::tables::BeaconId,
        asset: u32,
    ) -> Option<([Fx; 3], u32)> {
        let holder = self.picture_of_beacon(beacon)?;
        self.look_in(holder, asset).map(|look| (look.at, look.seen))
    }

    /// Every look beacon `beacon`'s picture holds, in its holder's order
    /// (M7's `sense1b`); empty for a `beacon` that no longer stands. A host's
    /// question, never asked inside a tick: it allocates.
    #[must_use]
    pub fn picture_looks(&self, beacon: crate::tables::BeaconId) -> Vec<Look> {
        let mut looks = Vec::new();
        if let Some(holder) = self.picture_of_beacon(beacon) {
            self.for_each_look(holder, |look| looks.push(look));
        }
        looks
    }

    /// What unit `unit`'s picture holds of `asset`, as an
    /// [`crate::knowledge::AssetId::raw`]: its own list in the field, its
    /// Stake's group's at one (M7's `sense1b`, section 3.2); the place it was
    /// last seen and the tick it was seen on. `None` for a contact it does
    /// not hold, or a unit no longer in the world.
    #[must_use]
    pub fn unit_knows(&self, unit: crate::tables::UnitId, asset: u32) -> Option<([Fx; 3], u32)> {
        let row = self.units.row_of(unit).ok()?.index();
        let holder = self.holder_of_unit_row(row)?;
        self.look_in(holder, asset).map(|look| (look.at, look.seen))
    }

    /// Whether a sensor whose holder is `holder` sees `target` right now:
    /// what the group's own Stakes, guns, buildings and the units standing at
    /// them see. Walked sensor by sensor; allocates nothing.
    #[must_use]
    pub(crate) fn holder_sees(&self, holder: Holder, target: crate::sight::Target) -> bool {
        self.holder_sees_metered(holder, target, &())
    }

    /// [`World::holder_sees`], reporting the sensor positions its walk reads
    /// to `meter` ([`crate::seams::Meter`]), up to the sensor that sees the
    /// target or the end. What it answers is [`World::holder_sees`]'s.
    pub(crate) fn holder_sees_metered<M: crate::seams::Meter + ?Sized>(
        &self,
        holder: Holder,
        target: crate::sight::Target,
        meter: &M,
    ) -> bool {
        if let Holder::Unit(row) = holder {
            return self.unit_holder_sees(row, target, meter);
        }
        self.walk_sees_metered(holder, target, meter)
    }

    /// [`World::holder_sees_metered`] for the list of the unit in `row`, which only the
    /// unit itself writes to: its own sensor, at its own place in the walk, and no other.
    fn unit_holder_sees<M: crate::seams::Meter + ?Sized>(
        &self,
        row: usize,
        target: crate::sight::Target,
        meter: &M,
    ) -> bool {
        // One in touch writes to its Stake's group, and its own list has no eyes.
        if self.holder_of_unit_row(row) != Some(Holder::Unit(row)) {
            return false;
        }
        let at = crate::math::index::row(self.beacons.len()).saturating_add(row);
        self.sensor_at_metered(at, meter)
            .is_some_and(|(sensor, next)| {
                next == at.saturating_add(1)
                    && sensor.sees_metered(self.land().heights, target, meter)
            })
    }

    /// [`World::holder_sees_metered`] by the whole walk, whoever `holder` is.
    fn walk_sees_metered<M: crate::seams::Meter + ?Sized>(
        &self,
        holder: Holder,
        target: crate::sight::Target,
        meter: &M,
    ) -> bool {
        let surface = self.land().heights;
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.sensor_at_metered(at, meter) {
            at = next;
            if self.holder_at_walk(next.saturating_sub(1)) == Some(holder)
                && sensor.sees_metered(surface, target, meter)
            {
                return true;
            }
        }
        false
    }

    /// The eyes of the seat's commander (M7's `sense1b`): the holder its
    /// looks go to, its own list in the field or its Stake's group's at one;
    /// the seat's picture for a seat whose commander has fallen.
    #[must_use]
    pub(crate) fn commander_picture(&self, seat: SeatId) -> Holder {
        self.commander_of(seat)
            .and_then(|commander| self.units.row_of(commander).ok())
            .and_then(|row| self.holder_of_unit_row(row.index()))
            .unwrap_or(Holder::Seat(seat))
    }

    /// The standing Stake of its seat unit row `row` is at (section 3.2):
    /// inside its holding, or as near as its pickets walk, measured on the
    /// map whatever the heights; its own home where it is within that, since
    /// a unit at its own post reports to it, and otherwise the nearest of
    /// several, ties to the lowest row. Without the first rule a scout parked
    /// at its post where a neighbour's ground overlaps it counted as at the
    /// neighbour, carried that group's news, and turned home for ever.
    /// Reads [`crate::picture::Pictures::reach`], which the caller fills
    /// ([`World::fill_reach`]).
    pub(super) fn stake_at(&self, row: usize) -> u32 {
        let units = &self.units;
        let (Some(seat), Some(hp), Some(place)) = (
            units.seats().get(row).copied(),
            units.hit_points().get(row).copied(),
            units.positions().get(row).copied(),
        ) else {
            return NO_HOLDER;
        };
        if !hp.is_alive() {
            return NO_HOLDER;
        }
        let home = units
            .homes()
            .get(row)
            .and_then(|home| self.beacons.row_of(*home).ok())
            .and_then(|home| u32::try_from(home.index()).ok());
        let mut best: Option<(bool, Sq, u32)> = None;
        for stake in &self.pictures.reach {
            if stake.seat != seat {
                continue;
            }
            let flat = [stake.centre[0], stake.centre[1], place[2]];
            let d2 = Sq::between(place, flat);
            // `false` sorts first: the unit's own home before any other.
            let key = (home != Some(stake.row), d2, stake.row);
            if d2 <= stake.within && best.is_none_or(|best| key < best) {
                best = Some(key);
            }
        }
        best.map_or(NO_HOLDER, |(_, _, row)| row)
    }

    /// Fill [`crate::picture::Pictures::reach`] with every standing seat's
    /// Stake's reach: its sphere and the pickets' ring past it.
    pub(super) fn fill_reach(&mut self) {
        let mut reach = core::mem::take(&mut self.pictures.reach);
        reach.clear();
        for row in 0..crate::math::index::row(self.beacons.len()) {
            if let Some(stake) = self.reach_of(row) {
                reach.push(stake);
            }
        }
        self.pictures.reach = reach;
    }

    /// The reach of the standing seat's Stake in beacon row `row`.
    fn reach_of(&self, row: usize) -> Option<Reach> {
        let seat = self.beacons.seats().get(row).copied()?;
        let id = self.beacons.ids().get(row).copied()?;
        let centre = self.beacons.positions().get(row).copied()?;
        if !SeatId::new(seat).is_some() || !self.beacons.stands(row) {
            return None;
        }
        let ring = Fx::from_voxels(self.rules.picket_radius_voxels());
        let radius = self
            .sphere_radius_of(crate::tables::BeaconId::new(id))
            .checked_add(ring)
            // E7: cannot miss: the rules table refuses at load a picket ring whose sum with the largest sphere, a Spire's, is past `i16` voxels (`rules.rs`'s `picket_radius_of`)
            .unwrap_or(Fx::from_voxels(i16::MAX));
        Some(Reach {
            // E7: cannot miss: a beacon row, which the table counts in `u32`
            row: u32::try_from(row).unwrap_or(u32::MAX),
            seat,
            centre,
            within: Sq::of_radius(radius),
        })
    }

    /// The Stake the unit `unit` stood at when units last came and went, on a
    /// decision tick ([`World::units_report`]), or `None` for one in the field
    /// and one no longer in the world.
    #[must_use]
    pub fn unit_stands_at(&self, unit: crate::tables::UnitId) -> Option<crate::tables::BeaconId> {
        let row = self.units.row_of(unit).ok()?.index();
        self.stake_in_row(self.pictures.at_stake(row))
    }

    /// Whether the unit in `row` stands at a Stake of the group `picture`, its
    /// home's: one it is counted at, or its home itself, where one just made, or
    /// just come, is counted on the next decision.
    pub(crate) fn unit_in_touch(&self, row: usize, picture: Holder) -> bool {
        match self.holder_of_unit_row(row) {
            Some(Holder::Unit(_)) => self.stands_at_its_home(row),
            holder => holder == Some(picture),
        }
    }

    /// Whether the unit in `row` is in the field: it stands at no Stake of its
    /// seat, its home counted as [`World::unit_in_touch`] counts it.
    pub(super) fn unit_in_the_field(&self, row: usize) -> bool {
        matches!(self.holder_of_unit_row(row), Some(Holder::Unit(_)))
            && !self.stands_at_its_home(row)
    }

    /// The Stake the unit in `row` stands at: the one it is counted at, or its home
    /// where it stands in the reach of that ([`World::unit_in_touch`]).
    pub(crate) fn stake_stood_at(&self, row: usize) -> Option<crate::tables::BeaconId> {
        self.stake_in_row(self.pictures.at_stake(row)).or_else(|| {
            let home = self.units.homes().get(row).copied();
            home.filter(|_| self.stands_at_its_home(row))
        })
    }

    /// The picture of the Stake the unit in `row` stands at, or `None` in the field.
    pub(crate) fn touched_by(&self, row: usize) -> Option<Holder> {
        self.stake_stood_at(row)
            .and_then(|stake| self.picture_of_beacon(stake))
    }

    /// The unit in `row` is homed to the Stake it stands at from here on.
    pub(crate) fn home_where_it_stands(&mut self, row: usize) {
        if let Some(stake) = self.stake_stood_at(row)
            && let Some(home) = self.units.homes_mut().get_mut(row)
        {
            *home = stake;
        }
    }

    /// Whether the unit in `row` stands in the reach of its home now.
    fn stands_at_its_home(&self, row: usize) -> bool {
        let units = &self.units;
        let home = units.homes().get(row);
        let home = home.and_then(|home| self.beacons.row_of(*home).ok());
        let seat = units.seats().get(row).copied();
        let place = units.positions().get(row).copied();
        home.and_then(|home| self.reach_of(home.index()))
            .is_some_and(|home| in_reach(&home, seat, place))
    }

    /// Whether `seat`'s living commander stands by the Stake `stake`'s group: in
    /// the reach of a Stake of it, whose news it then tells as a Push closes
    /// ([`World::commanders_tell_their_seats`]).
    #[must_use]
    pub fn commander_stands_by(&self, seat: SeatId, stake: crate::tables::BeaconId) -> bool {
        let Some(group) = self
            .beacons
            .row_of(stake)
            .ok()
            .and_then(|row| self.holder_of_beacon_row(row.index()))
        else {
            return false;
        };
        let commander = self
            .commander_of(seat)
            .and_then(|commander| self.units.row_of(commander).ok())
            .map(crate::ids::Row::index)
            .filter(|row| {
                self.units
                    .hit_points()
                    .get(*row)
                    .is_some_and(|hp| hp.is_alive())
            });
        let Some(place) = commander.and_then(|row| self.units.positions().get(row).copied()) else {
            return false;
        };
        (0..crate::math::index::row(self.beacons.len())).any(|row| {
            self.holder_of_beacon_row(row) == Some(group)
                && self
                    .reach_of(row)
                    .is_some_and(|reach| in_reach(&reach, Some(seat.raw()), Some(place)))
        })
    }

    /// Whether the machine `asset` knows of what stands at `target` now: a
    /// sensor that tells what `asset` tells sees it, `asset`'s own or its
    /// group's. `false` for a thing no longer in the world.
    #[must_use]
    pub fn machine_sees(&self, asset: AssetId, target: crate::sight::Target) -> bool {
        let holder = match asset.tag() {
            AssetId::TAG_UNIT => self
                .units
                .row_of(crate::tables::UnitId::new(asset.index()))
                .ok()
                .and_then(|row| self.holder_of_unit_row(row.index())),
            AssetId::TAG_BEACON => self
                .beacons
                .row_of(crate::tables::BeaconId::new(asset.index()))
                .ok()
                .and_then(|row| self.holder_of_beacon_row(row.index())),
            AssetId::TAG_STRUCTURE => self
                .structures
                .row_of(crate::tables::StructureId::new(asset.index()))
                .ok()
                .and_then(|row| self.holder_of_structure_row(row.index())),
            _ => None,
        };
        holder.is_some_and(|holder| self.holder_sees(holder, target))
    }

    /// Every unit's coming and going, in ascending unit row (section 3.2),
    /// before the tick's sensors look: a unit that falls empties its list
    /// unreported; one that leaves a standing Stake of its seat is handed
    /// that group's picture, and one that comes to one reports its list to
    /// that Stake's group, whole, in that order when it walks from one
    /// Stake's ground straight into another's. `scout` names the units whose reports land as a
    /// Survey scout's (their feed lines, [`crate::survey`]).
    pub(crate) fn units_report(&mut self, scout: impl Fn(&World, usize) -> bool) {
        self.fill_reach();
        let now = self.tick.raw();
        for row in 0..crate::math::index::row(self.units.len()) {
            let alive = self
                .units
                .hit_points()
                .get(row)
                .is_some_and(|hp| hp.is_alive())
                && self
                    .units
                    .seats()
                    .get(row)
                    .is_some_and(|seat| SeatId::new(*seat).is_some());
            let Some(id) = self.units.ids().get(row).copied() else {
                continue;
            };
            if !alive {
                // A unit that falls before it reports reports nothing.
                if self.pictures.units.key(row) != Some(NO_KEY) {
                    self.pictures.units.reset(row, NO_KEY);
                }
                self.pictures.news.units.claim(row, NO_KEY);
                self.drop_unit_ears(row);
                self.grounds.units.claim(row, NO_KEY);
                if let Some(at) = self.pictures.at_stake.get_mut(row) {
                    *at = NO_HOLDER;
                }
                continue;
            }
            self.pictures.units.claim(row, id);
            self.grounds.units.claim(row, id);
            let new = self.stake_at(row);
            let old = self.pictures.at_stake(row);
            if new == old {
                continue;
            }
            // Leaving one Stake, it is handed what that Stake's group knows,
            // whether it walks out into the field or straight into another
            // Stake's ground, as a commander walking between posts beside
            // its core does; coming to one, it reports there what it holds,
            // what it was just handed among it.
            if let Some(holder) = usize::try_from(old)
                .ok()
                .and_then(|b| self.holder_of_beacon_row(b))
            {
                self.hand_off(row, holder, now);
            }
            if let Some(holder) = usize::try_from(new)
                .ok()
                .and_then(|b| self.holder_of_beacon_row(b))
            {
                self.report(row, (holder, new), now, scout(self, row));
            }
            if let Some(at) = self.pictures.at_stake.get_mut(row) {
                *at = new;
            }
        }
        // M8's `voice1`: pages and last touches go by the same reach.
        let mut reach = core::mem::take(&mut self.pictures.reach);
        self.meet_in_reach(&reach);
        reach.clear();
        self.pictures.reach = reach;
    }

    /// The Stake of beacon row `stake` fell this tick: every living unit at
    /// it, in ascending unit row, is handed its group's picture and stands
    /// in the field, as a unit that walks out does; a dead one empties its
    /// list unreported. Called at the death's edge, before the tick's
    /// regroup empties a group no Stake stands in and before the row can be
    /// freed, so a core, whose row is never freed, and a Stake whose row a
    /// credit holds back hand over as any other does, and no unit names a
    /// freed row (which a restore refuses) or the next Stake to take it
    /// (M7's `sense1b` review, second pass).
    pub(crate) fn stake_fell(&mut self, stake: usize) {
        let holder = self.holder_of_beacon_row(stake);
        let now = self.tick.raw();
        for row in 0..self.pictures.at_stake.len() {
            if usize::try_from(self.pictures.at_stake(row)).ok() != Some(stake) {
                continue;
            }
            let alive = self
                .units
                .hit_points()
                .get(row)
                .is_some_and(|hp| hp.is_alive());
            match holder {
                Some(holder) if alive => {
                    self.hand_off(row, holder, now);
                    if let Some(at) = self.pictures.at_stake.get_mut(row) {
                        *at = NO_HOLDER;
                    }
                }
                _ => self.forget_unit_row(row),
            }
        }
    }

    /// Unit row `row` is freed: it forgets the Stake it stood at and its
    /// list, so the next unit to take the row starts in the field with an
    /// empty list rather than as its last occupant (M7's `sense1b` review).
    pub(crate) fn forget_unit_row(&mut self, row: usize) {
        if let Some(at) = self.pictures.at_stake.get_mut(row) {
            *at = NO_HOLDER;
        }
        if self
            .pictures
            .units
            .key(row)
            .is_some_and(|key| key != NO_KEY)
        {
            self.pictures.units.reset(row, NO_KEY);
        }
        self.pictures.news.units.claim(row, NO_KEY);
        self.drop_unit_ears(row);
        self.grounds.units.claim(row, NO_KEY);
    }

    /// Unit row `row` reports its list, whole, to `holder`, the group of the
    /// Stake it is at, and to the group of every other Stake of its seat
    /// whose reach it stands in, each group once, and keeps nothing: each
    /// look told to each group now, and each contact it struck off struck
    /// off there. A unit beside its own uncabled post and its seat's core
    /// tells both, as it stands by both; what it is at decides only what it
    /// is handed as it leaves.
    ///
    /// What it carries as news goes with its looks (M7's `sense1b3`), and what
    /// it knows of the ground (M7's `sense1c-ground`).
    fn report(&mut self, row: usize, (holder, stake): (Holder, u32), now: u32, scout: bool) {
        let mut moved = core::mem::take(&mut self.pictures.moved);
        let mut struck = core::mem::take(&mut self.pictures.moved_struck);
        moved.clear();
        struck.clear();
        moved.extend_from_slice(self.pictures.units.looks(row));
        struck.extend_from_slice(self.pictures.units.struck(row));
        if let Some(id) = self.units.ids().get(row).copied() {
            self.pictures.units.reset(row, id);
        }
        let mut news = self.take_unit_news(row);
        let ears = self.take_unit_ears(row);
        let list = Carried {
            row,
            looks: &moved,
            struck: &struck,
            news: &news,
            ears: &ears,
            scout: self
                .units
                .ids()
                .get(row)
                .copied()
                .map(crate::tables::UnitId::new)
                .filter(|_| scout),
        };
        self.report_to((holder, stake), list, now);
        let place = self.units.positions().get(row).copied();
        let seat = self.units.seats().get(row).copied();
        let reach = core::mem::take(&mut self.pictures.reach);
        for (at, stake) in reach.iter().enumerate() {
            let Some(other) = in_reach(stake, seat, place)
                .then(|| usize::try_from(stake.row).ok())
                .flatten()
                .and_then(|b| self.holder_of_beacon_row(b))
            else {
                continue;
            };
            // Each group once: skip the Stake's group when it is the one
            // reported to first, or an earlier Stake in reach shares it.
            let earlier = reach.iter().take(at).any(|before| {
                in_reach(before, seat, place)
                    && usize::try_from(before.row)
                        .ok()
                        .and_then(|b| self.holder_of_beacon_row(b))
                        == Some(other)
            });
            if other != holder && !earlier {
                self.report_to((other, stake.row), list, now);
            }
        }
        self.pictures.reach = reach;
        self.voices.drop_the_gone(row);
        self.ground_reported(row);
        moved.clear();
        struck.clear();
        news.clear();
        self.pictures.news.moved = news;
        self.put_carried_ears(ears);
        self.pictures.moved = moved;
        self.pictures.moved_struck = struck;
    }

    /// `list`, one unit's report, told to `holder` at `now`, at the Stake in
    /// beacon row `stake`.
    fn report_to(&mut self, (holder, stake): (Holder, u32), list: Carried<'_>, now: u32) {
        // Before its rows: a voice known for its own side's is no stranger's.
        if let Ok(stake) = usize::try_from(stake) {
            self.tell_of_its_calls(list.row, (holder, stake));
        }
        let stake = self.stake_in_row(stake);
        for gone in list.struck {
            self.strike_off(holder, gone.asset, gone.strike);
        }
        for look in list.looks {
            let told = look.told_at(now);
            let before = self.look_in(holder, look.asset);
            let wrote = self.tell(holder, told);
            if list.scout.is_some() && matches!(holder, Holder::Seat(_)) {
                crate::survey::reported(self, holder, told, (before, wrote), (stake, list.scout));
            }
        }
        for news in list.news {
            self.learn(holder, *news, super::news::How::Brought(stake));
        }
        self.report_ears(holder, list.ears);
        self.report_ground(list.row, (holder, stake), list.scout);
    }

    /// The Stake in beacon row `row`, a holder column's row.
    fn stake_in_row(&self, row: u32) -> Option<crate::tables::BeaconId> {
        let row = usize::try_from(row).ok()?;
        self.beacons
            .ids()
            .get(row)
            .copied()
            .map(crate::tables::BeaconId::new)
    }

    /// Unit row `row`, leaving its Stake, is handed what `holder` knows, as
    /// many looks as its room holds, each told to it now, in
    /// [`hand_rank`]'s order: its target first, then what stands (Stakes,
    /// buildings, wrecks) freshest first, then what moves. A unit's look is
    /// worth least to carry, since units move, and the fresh ones would
    /// otherwise crowd out of the room the standing contacts a raid, a strip
    /// or a re-check plans by. A commander is handed before all of them the
    /// contacts its sealed plan's Attack orders name, in the plan's order: an
    /// order brings what it names (section 3.2;
    /// [`World::set_attack_settings`]). It is handed its news and the ground a
    /// group cut off from its core learnt too ([`World::hand_the_ground`]), and
    /// where a repair drone of the group's stands ([`World::hand_the_refuge`]).
    fn hand_off(&mut self, row: usize, holder: Holder, now: u32) {
        self.parts(row);
        self.hand_the_refuge(row, holder);
        let room = crate::math::index::row(self.picture_cap(Holder::Unit(row)));
        let target = self.unit_target_asset(row);
        let mut moved = core::mem::take(&mut self.pictures.moved);
        moved.clear();
        let plan = self
            .commanded_by_row(row)
            .and_then(|seat| self.interpreter.plan(seat));
        for named in plan
            .into_iter()
            .flat_map(|plan| contacts_named(plan, &self.commanders))
        {
            if moved.len() < room
                && !moved.iter().any(|look| look.asset == named)
                && let Some(look) = self.look_in(holder, named)
            {
                moved.push(look);
            }
        }
        // Then the first by rank, as many as the room left holds, kept sorted
        // by insertion after the named ones.
        let named = moved.len();
        self.for_each_look(holder, |look| {
            let (first, rest) = moved.split_at(named);
            if first.iter().any(|held| held.asset == look.asset) {
                return;
            }
            let key = hand_rank(target, &look);
            let at =
                named.saturating_add(rest.partition_point(|held| hand_rank(target, held) < key));
            if at < room {
                if moved.len() >= room {
                    moved.pop();
                }
                moved.insert(at, look);
            }
        });
        if let Some(id) = self.units.ids().get(row).copied() {
            self.pictures.units.reset(row, id);
        }
        let cap = self.picture_cap(Holder::Unit(row));
        for look in &moved {
            self.pictures.units.write(row, look.told_at(now), cap);
        }
        moved.clear();
        self.pictures.moved = moved;
        self.hand_news(row, holder);
        self.hand_ears(row, holder);
        self.hand_the_ground(row, holder);
    }

    /// Each look unit row `row` would be handed leaving a Stake of
    /// `holder`'s ([`World::hand_off`]), in its order, to `each`, until
    /// `each` answers `true`; `true` when one did. Allocates nothing: it
    /// walks `holder`'s looks once for each look it hands, at most the
    /// unit's room of them, and is asked only of a unit standing at
    /// another group's Stake ([`crate::survey`]'s walk home).
    pub(crate) fn any_handed(
        &self,
        row: usize,
        holder: Holder,
        mut each: impl FnMut(&Look) -> bool,
    ) -> bool {
        let room = crate::math::index::row(self.picture_cap(Holder::Unit(row)));
        let target = self.unit_target_asset(row);
        let mut last: Option<HandRank> = None;
        for _ in 0..room {
            let mut next: Option<(HandRank, Look)> = None;
            self.for_each_look(holder, |look| {
                let key = hand_rank(target, &look);
                if last.is_none_or(|last| key > last)
                    && next.as_ref().is_none_or(|(best, _)| key < *best)
                {
                    next = Some((key, look));
                }
            });
            let Some((key, look)) = next else {
                return false;
            };
            if each(&look) {
                return true;
            }
            last = Some(key);
        }
        false
    }

    /// The asset unit row `row` is out to find, where its mandate names one:
    /// what it is handed first as it leaves its Stake (section 3.2).
    fn unit_target_asset(&self, row: usize) -> Option<u32> {
        let party = self.party_of(row)?;
        crate::attack::force_target_asset(self, party).or_else(|| match party {
            Party::Stake(home) => crate::defend::quarry_asset(self, home),
            Party::Force(_) => None,
            Party::Kept(key) => self
                .kept
                .record(key)
                .map(|kept| kept.quarry)
                .filter(|quarry| *quarry != crate::tables::NO_QUARRY),
        })
    }

    /// The commanders' looks, told to their seats (ruled, question 3; item
    /// 351): in a Lull a seat knows what its commander has seen, still in the
    /// field or not, and a commander standing by a Stake its seat's cable
    /// does not reach tells what that Stake's group knows, read on the spot:
    /// the group it is at, whose picture its eyes are, and every other group
    /// whose Stake's reach it stands in. So a player walks the commander to
    /// an uncabled post to bring its news home. Called as the Push closes;
    /// the commander and the groups keep what they hold.
    pub(crate) fn commanders_tell_their_seats(&mut self) {
        let now = self.tick.raw();
        self.fill_reach();
        for row in 0..crate::math::index::row(self.units.len()) {
            let commander = self.units.kinds().get(row).copied() == Some(UnitKind::Commander.id())
                && self
                    .units
                    .hit_points()
                    .get(row)
                    .is_some_and(|hp| hp.is_alive());
            let Some(seat) = self
                .units
                .seats()
                .get(row)
                .map(|seat| SeatId::new(*seat))
                .filter(|seat| seat.is_some() && commander)
            else {
                continue;
            };
            // Its eyes: its own list in the field, or, at a Stake of a group
            // that does not speak for its seat, that group's picture, which
            // is what its looks went to there and what it reads on the spot.
            if let Some(eyes @ (Holder::Unit(_) | Holder::Group(_))) = self.holder_of_unit_row(row)
            {
                let stake = self.stake_in_row(self.pictures.at_stake(row));
                self.tell_seat_from(seat, eyes, (now, stake));
            }
            // And every other group whose Stake's reach it stands in, each
            // once: it stands by them all, as a unit's report does.
            let place = self.units.positions().get(row).copied();
            let raw = Some(seat.raw());
            let reach = core::mem::take(&mut self.pictures.reach);
            for (at, stake) in reach.iter().enumerate() {
                let Some(group @ Holder::Group(_)) = in_reach(stake, raw, place)
                    .then(|| usize::try_from(stake.row).ok())
                    .flatten()
                    .and_then(|b| self.holder_of_beacon_row(b))
                else {
                    continue;
                };
                let earlier = reach.iter().take(at).any(|before| {
                    in_reach(before, raw, place)
                        && usize::try_from(before.row)
                            .ok()
                            .and_then(|b| self.holder_of_beacon_row(b))
                            == Some(group)
                });
                if !earlier && self.holder_of_unit_row(row) != Some(group) {
                    let stake = self.stake_in_row(stake.row);
                    self.tell_seat_from(seat, group, (now, stake));
                }
            }
            self.pictures.reach = reach;
        }
        self.pictures.reach.clear();
    }

    /// What `holder` knows, its looks and its strikes, told to `seat` at
    /// `now`; `holder` keeps it all. What a group tells its seat this way is
    /// what its Stakes' sensors and the scouts that reported to it saw, so
    /// it raises the lines a scout's report to the seat raises
    /// ([`crate::survey::reported`]: an enemy beacon found, a sighting
    /// refreshed), at the tick the seat is told (`sensing.md`, section 7):
    /// a post's news a commander brings home is said when it comes home. A
    /// commander's own looks raise none, as a unit's report other than a
    /// scout's raises none. Its news is told with them (M7's `sense1b3`).
    /// `stake` is the Stake it stands by, or `None` in the field.
    fn tell_seat_from(
        &mut self,
        seat: SeatId,
        holder: Holder,
        (now, stake): (u32, Option<crate::tables::BeaconId>),
    ) {
        let lines = matches!(holder, Holder::Group(_));
        let mut moved = core::mem::take(&mut self.pictures.moved);
        let mut struck = core::mem::take(&mut self.pictures.moved_struck);
        moved.clear();
        struck.clear();
        self.for_each_look(holder, |look| moved.push(look));
        struck.extend_from_slice(self.struck_of(holder));
        for gone in &struck {
            self.strike_off(Holder::Seat(seat), gone.asset, gone.strike);
        }
        for look in &moved {
            let told = look.told_at(now);
            let before = self.look_in(Holder::Seat(seat), look.asset);
            let wrote = self.tell(Holder::Seat(seat), told);
            if lines {
                let from = (stake, None);
                crate::survey::reported(self, Holder::Seat(seat), told, (before, wrote), from);
            }
        }
        moved.clear();
        struck.clear();
        self.pictures.moved = moved;
        self.pictures.moved_struck = struck;
        self.tell_seat_the_news(seat, holder, stake);
        self.tell_seat_the_ears(seat, holder);
        self.tell_seat_the_ground(seat, holder, stake);
    }

    /// Re-form the groups after the cable pass (section 3.1): the Stakes of
    /// one seat joined by whole cable, of any grade and dark ones included,
    /// named by their lowest row; the group holding the seat's standing Stake
    /// placed first speaks for the seat. Where a Stake's holder changed, a
    /// cut leaves each side with what it knew and a join merges the
    /// pictures, the fresher look winning; a group that holds nobody now is
    /// emptied.
    pub(crate) fn regroup(&mut self) {
        let rows = crate::math::index::row(self.beacons.len());
        let mut parent = core::mem::take(&mut self.pictures.parent);
        let mut next = core::mem::take(&mut self.pictures.next);
        parent.clear();
        next.clear();
        let member = |world: &World, row: usize| {
            world.beacons.stands(row)
                && world
                    .beacons
                    .seats()
                    .get(row)
                    .is_some_and(|seat| SeatId::new(*seat).is_some())
        };
        for row in 0..rows {
            // E7: cannot miss: a beacon row, which the table counts in `u32`
            parent.push(u32::try_from(row).unwrap_or(u32::MAX));
        }
        for (at, cable) in self.cables.rows().iter().enumerate() {
            if !self.network.is_whole(at) {
                continue;
            }
            let (Ok(a), Ok(b)) = (
                self.beacons.row_of(cable.ends[0]),
                self.beacons.row_of(cable.ends[1]),
            ) else {
                continue;
            };
            let (a, b) = (a.index(), b.index());
            if !member(self, a) || !member(self, b) {
                continue;
            }
            let (Some(ra), Some(rb)) = (root(&mut parent, a), root(&mut parent, b)) else {
                continue;
            };
            if ra != rb
                && let Some(slot) = parent.get_mut(ra.max(rb))
            {
                // E7: cannot miss: a beacon row, which the table counts in `u32`
                *slot = u32::try_from(ra.min(rb)).unwrap_or(u32::MAX);
            }
        }
        // The speaker of each seat: the root of its standing Stake placed
        // first.
        for row in 0..rows {
            let holder = if member(self, row) {
                // E7: cannot miss: a beacon row, which the table counts in `u32`
                root(&mut parent, row).map_or(NO_HOLDER, |r| u32::try_from(r).unwrap_or(NO_HOLDER))
            } else {
                NO_HOLDER
            };
            next.push(holder);
        }
        // Each seat's speaker, named before any row is marked, so every
        // member of the speaking group is marked alike.
        let mut first: [Option<(u32, usize)>; 256] = [None; 256];
        for row in 0..rows {
            let (true, Some(seat), Some(ordinal)) = (
                member(self, row),
                self.beacons.seats().get(row).copied(),
                self.beacons.ordinals().get(row).copied(),
            ) else {
                continue;
            };
            if let Some(slot) = first.get_mut(usize::from(seat))
                && slot.is_none_or(|held| (ordinal, row) < held)
            {
                *slot = Some((ordinal, row));
            }
        }
        let mut speakers = [NO_HOLDER; 256];
        for (slot, first) in speakers.iter_mut().zip(first) {
            if let Some((_, row)) = first {
                // E7: cannot miss: `next` holds every beacon row
                *slot = next.get(row).copied().unwrap_or(NO_HOLDER);
            }
        }
        for row in 0..rows {
            let (Some(name), Some(seat)) = (
                next.get(row).copied().filter(|n| *n != NO_HOLDER),
                self.beacons.seats().get(row).copied(),
            ) else {
                continue;
            };
            if speakers.get(usize::from(seat)) == Some(&name)
                && let Some(slot) = next.get_mut(row)
            {
                *slot = HOLDER_SEAT;
            }
        }
        let changed = (0..rows).any(|row| next.get(row) != self.pictures.group_of.get(row));
        if changed {
            self.move_pictures(&next);
        }
        for (to, from) in self.pictures.group_of.iter_mut().zip(next.iter()) {
            *to = *from;
        }
        parent.clear();
        next.clear();
        self.pictures.parent = parent;
        self.pictures.next = next;
    }

    /// The holder beacon row `row` held under the holder column `column`.
    /// Under the old column (`placed`), a Stake placed since the last pass
    /// held its own group of one; under the new one, a row that holds no
    /// standing Stake holds nothing.
    pub(super) fn holder_in(&self, column: &[u32], row: usize, placed: bool) -> Option<Holder> {
        let seat = SeatId::new(*self.beacons.seats().get(row)?);
        if !seat.is_some() {
            return None;
        }
        match column.get(row).copied()? {
            HOLDER_SEAT => Some(Holder::Seat(seat)),
            NO_HOLDER => placed.then_some(Holder::Group(row)),
            name => Some(Holder::Group(usize::try_from(name).ok()?)),
        }
    }

    /// The tick up to which `seat` has struck off its trusted looks at `asset`,
    /// or its `unconfirmed` ones: their place was seen empty then, so an older
    /// word of the contact is answered. `None` where it struck none.
    #[must_use]
    pub fn struck_off(&self, seat: SeatId, asset: AssetId, unconfirmed: bool) -> Option<u32> {
        self.struck_of(Holder::Seat(seat))
            .iter()
            .find(|struck| struck.asset == asset.raw())
            .and_then(|struck| {
                if unconfirmed {
                    struck.strike.doubtful()
                } else {
                    struck.strike.trusted()
                }
            })
    }

    /// The struck rows `holder` keeps.
    pub(crate) fn struck_of(&self, holder: Holder) -> &[Struck] {
        match holder {
            Holder::Seat(seat) => self.pictures.seat_struck.struck(usize::from(seat.raw())),
            Holder::Group(row) => match self.block_key(holder) {
                Some(key) if self.pictures.groups.is_for(row, key) => {
                    self.pictures.groups.struck(row)
                }
                _ => &[],
            },
            Holder::Unit(row) => match self.block_key(holder) {
                Some(key) if self.pictures.units.is_for(row, key) => {
                    self.pictures.units.struck(row)
                }
                _ => &[],
            },
        }
    }

    /// Empty `holder`'s picture, keeping it for its holder.
    fn empty_holder(&mut self, holder: Holder) {
        match holder {
            Holder::Seat(seat) => {
                let rows = self.sightings.rows_of(seat);
                for slot in rows.rev() {
                    self.sightings.forget(slot);
                }
                let b = usize::from(seat.raw());
                self.pictures.seat_struck.reset(b, u32::from(seat.raw()));
            }
            Holder::Group(row) => {
                if let Some(key) = self.block_key(holder) {
                    self.pictures.groups.reset(row, key);
                }
            }
            Holder::Unit(row) => {
                if let Some(key) = self.block_key(holder) {
                    self.pictures.units.reset(row, key);
                }
            }
        }
    }

    /// Move the pictures from the old holder column to `next` (see
    /// [`World::regroup`]). First every changed holder's sources are read
    /// whole, as the last tick's end left them; then each is rebuilt from
    /// them, the fresher look winning; then a group no row holds now is
    /// emptied. So a cut that copies and a join that merges in one pass both
    /// read what each side knew before either moved.
    fn move_pictures(&mut self, next: &[u32]) {
        let rows = next.len();
        let old = core::mem::take(&mut self.pictures.group_of);
        let mut gather = core::mem::take(&mut self.pictures.gather);
        let mut gather_struck = core::mem::take(&mut self.pictures.gather_struck);
        let mut rebuilt = core::mem::take(&mut self.pictures.rebuilt);
        gather.clear();
        gather_struck.clear();
        rebuilt.clear();
        self.pictures.news.gather.clear();
        self.clear_gathered_ears();
        for row in 0..rows {
            let Some(new) = self.holder_in(next, row, false) else {
                continue;
            };
            // Each new holder once, at the first row that holds it.
            if (0..row).any(|before| self.holder_in(next, before, false) == Some(new)) {
                continue;
            }
            let members = |world: &World, m: usize| world.holder_in(next, m, false) == Some(new);
            let unchanged = (0..rows)
                .filter(|m| members(self, *m))
                .all(|m| self.holder_in(&old, m, true) == Some(new));
            if unchanged {
                continue;
            }
            let key = pack(new, self.seat_of_holder(new));
            rebuilt.push(key);
            for m in 0..rows {
                if !members(self, m) {
                    continue;
                }
                let Some(source) = self.holder_in(&old, m, true) else {
                    continue;
                };
                // Each source once for this holder.
                if (0..m).any(|before| {
                    members(self, before) && self.holder_in(&old, before, true) == Some(source)
                }) {
                    continue;
                }
                self.for_each_look(source, |look| gather.push((key, look)));
                for gone in self.struck_of(source) {
                    gather_struck.push((key, *gone));
                }
                self.gather_news((key, new), source, &old);
                self.gather_ears((key, new), source);
            }
        }
        self.move_grounds(&old, next);
        // The new column, so a group's room counts its members now.
        let mut column = old;
        for (to, from) in column.iter_mut().zip(next) {
            *to = *from;
        }
        self.pictures.group_of = column;
        for key in rebuilt.iter().copied() {
            let Some(holder) = self.holder_of_key(key) else {
                continue;
            };
            self.empty_holder(holder);
            for (_, gone) in gather_struck.iter().filter(|(k, _)| *k == key) {
                self.strike_off_told(holder, *gone);
            }
            for (_, look) in gather.iter().filter(|(k, _)| *k == key) {
                self.tell(holder, *look);
            }
            self.rebuild_news(key, holder);
            self.rebuild_ears(key, holder);
        }
        self.pictures.news.gather.clear();
        self.clear_gathered_ears();
        for row in 0..rows {
            // E7: cannot miss: a beacon row, which the table counts in `u32`
            let named = u32::try_from(row).unwrap_or(NO_HOLDER);
            let held = next.contains(&named);
            if !held && self.pictures.groups.key(row) != Some(NO_KEY) {
                self.pictures.groups.reset(row, NO_KEY);
            }
            if !held {
                self.pictures.news.groups.claim(row, NO_KEY);
                self.drop_group_ears(row);
            }
        }
        // A group that lost a Stake and kept its name was not rebuilt, and
        // its room counts its members now (section 3.3, "room grows with its
        // Stakes"): it forgets its oldest looks down to that room.
        for row in 0..rows {
            if let Some(Holder::Group(named)) = self.holder_in(next, row, false)
                && named == row
            {
                let cap = self.picture_cap(Holder::Group(named));
                self.pictures.groups.shrink_to(named, cap);
            }
        }
        gather.clear();
        gather_struck.clear();
        rebuilt.clear();
        self.pictures.gather = gather;
        self.pictures.gather_struck = gather_struck;
        self.pictures.rebuilt = rebuilt;
    }

    /// The holder a [`pack`]ed key names.
    fn holder_of_key(&self, key: u32) -> Option<Holder> {
        match HOLDER_SEAT.checked_sub(key) {
            Some(seat) if seat < self.seats.len() => {
                Some(Holder::Seat(SeatId::new(u8::try_from(seat).ok()?)))
            }
            _ => Some(Holder::Group(usize::try_from(key).ok()?)),
        }
    }
}

/// What one unit carries home, off its list and about to be told
/// ([`World::report`]).
#[derive(Clone, Copy, Debug)]
struct Carried<'a> {
    /// The unit's row, whose list of the ground is told with the rest.
    row: usize,
    looks: &'a [Look],
    struck: &'a [Struck],
    news: &'a [crate::news::News],
    ears: &'a super::ears::CarriedEars,
    /// The Survey scout whose report it is, whose looks land with their feed
    /// lines.
    scout: Option<crate::tables::UnitId>,
}

/// The contact an Attack order of aim `aim` names: a Stake by its handle, or
/// a seat's commander, where `commanders` holds each seat's. `None` for an
/// order that names none (a voxel, the nearest known, any commander).
pub(super) fn contact_named(
    aim: crate::attack::Aim,
    commanders: &[crate::tables::UnitId],
) -> Option<u32> {
    use crate::attack::Aim;
    use crate::knowledge::AssetId;
    match aim {
        Aim::Beacon(target) => AssetId::of_beacon(target).ok(),
        Aim::Commander(Some(seat)) => commanders
            .get(usize::from(seat))
            .filter(|commander| commander.is_some())
            .and_then(|commander| AssetId::of_unit(*commander).ok()),
        Aim::Unset | Aim::Voxel(_) | Aim::Commander(None) | Aim::NearestKnownBeacon => None,
    }
    .map(AssetId::raw)
}

/// Every contact `plan`'s Attack orders name, in the plan's order.
fn contacts_named<'a>(
    plan: &'a crate::interpreter::Plan,
    commanders: &'a [crate::tables::UnitId],
) -> impl Iterator<Item = u32> + 'a {
    plan.attack_targets()
        .filter_map(|target| crate::interpreter::exec::attack_aim(target).ok())
        .filter_map(|aim| contact_named(aim, commanders))
}

/// Whether an Attack order of `plan`, a commander's, names `asset`: such a
/// look is the last to make way in the commander's list ([`World::tell`]).
fn orders_name(
    plan: Option<&crate::interpreter::Plan>,
    commanders: &[crate::tables::UnitId],
    asset: u32,
) -> bool {
    plan.is_some_and(|plan| contacts_named(plan, commanders).any(|named| named == asset))
}

/// The root of `row` in the union-find `parent`, halving the path.
fn root(parent: &mut [u32], row: usize) -> Option<usize> {
    let mut at = row;
    loop {
        let up = usize::try_from(*parent.get(at)?).ok()?;
        if up == at {
            return Some(at);
        }
        let grand = *parent.get(up)?;
        if let Some(slot) = parent.get_mut(at) {
            *slot = grand;
        }
        at = up;
    }
}

/// A holder as one scratch key: a group by its naming row, a seat's picture
/// by [`HOLDER_SEAT`] less its seat, which no beacon row reaches.
fn pack(holder: Holder, seat: Option<SeatId>) -> u32 {
    match holder {
        Holder::Seat(_) => HOLDER_SEAT.saturating_sub(u32::from(seat.map_or(0, SeatId::raw))),
        // E7: cannot miss: a beacon row, which the table counts in `u32`
        Holder::Group(row) | Holder::Unit(row) => u32::try_from(row).unwrap_or(NO_HOLDER),
    }
}

/// A look's place in a hand-off ([`World::hand_off`]): the unit's target
/// first, then what stands before what moves, then the freshest, ties to
/// the lowest asset. Unique for each asset, so the order is total.
type HandRank = (bool, bool, core::cmp::Reverse<u32>, u32);

/// [`HandRank`] of `look` for a unit out to find `target`.
fn hand_rank(target: Option<u32>, look: &Look) -> HandRank {
    let moves = look.kind == crate::knowledge::AssetKind::Commander.id()
        || look.kind == crate::knowledge::AssetKind::Unit.id();
    (
        target != Some(look.asset),
        moves,
        core::cmp::Reverse(look.seen),
        look.asset,
    )
}

/// Whether a unit of `seat` at `place` stands in `stake`'s reach, measured
/// on the map whatever the heights ([`World::stake_at`]'s test).
pub(super) fn in_reach(stake: &Reach, seat: Option<u8>, place: Option<[Fx; 3]>) -> bool {
    let (Some(seat), Some(place)) = (seat, place) else {
        return false;
    };
    let flat = [stake.centre[0], stake.centre[1], place[2]];
    stake.seat == seat && Sq::between(place, flat) <= stake.within
}

#[cfg(test)]
mod tests {
    //! How news moves (M7's `sense1b`; `docs/design/sensing.md`, sections 3.1
    //! to 3.3): along whole cable and on foot, the fresher look winning, and a
    //! contact struck off staying off against an older word.

    use super::super::{World, WorldConfig};
    use crate::encoding::Enc;
    use crate::knowledge::{AssetId, AssetKind};
    use crate::math::fixed::Fx;
    use crate::math::quantity::Hp;
    use crate::picture::{HOLDER_SEAT, Holder, Look, NO_HOLDER, Strike, Word, Wrote};
    use crate::rules::RulesTable;
    use crate::runner::MatchSettings;
    use crate::seams::MandateKind;
    use crate::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitId, UnitKind};

    const SEAT: SeatId = SeatId::new(0);

    fn world() -> World {
        static BASE: std::sync::OnceLock<World> = std::sync::OnceLock::new();
        BASE.get_or_init(|| world_with(MatchSettings::default()))
            .clone()
    }

    /// A world whose Pushes run ten ticks.
    fn short_push_world() -> World {
        world_with(MatchSettings {
            segment_lengths_ms: vec![500],
            ..MatchSettings::default()
        })
    }

    fn world_with(match_settings: MatchSettings) -> World {
        let rules = RulesTable::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("rules")
                .join("rules.v1.json"),
        )
        .unwrap_or_else(|error| panic!("the committed rules table loads: {error}"));
        World::new(&WorldConfig {
            match_seed: crate::DETERMINISM_MATCH_SEED,
            seats: 2,
            rules,
            match_settings,
        })
        .unwrap_or_else(|error| panic!("a world: {error}"))
    }

    fn core(world: &World) -> BeaconId {
        crate::power::core_of(world, SEAT).unwrap_or_else(|| panic!("seat 0 has a core"))
    }

    fn core_at(world: &World) -> [Fx; 3] {
        crate::defend::live_beacon_at(world, core(world)).unwrap_or_else(|| panic!("it stands"))
    }

    /// The standing point `voxels` east of the core.
    fn east(world: &World, voxels: i32) -> [Fx; 3] {
        let [x, y, _] = core_at(world);
        world.standing_point([x.floor_voxels().saturating_add(voxels), y.floor_voxels(), 0])
    }

    /// A unit's own list is asked of its own sensor alone, and that answers as the walk
    /// of every sensor does: for each unit of a crowded field, as its callers ask
    /// ([`World::holder_of_unit_row`]) in touch and out of it, and for its own list while
    /// it is in touch, which sees nothing.
    #[test]
    fn a_units_own_eyes_answer_as_the_whole_walk_does() {
        let mut world = world();
        let theirs = SeatId::new(1);
        let core_of = |world: &World, seat| {
            crate::power::core_of(world, seat).unwrap_or_else(|| panic!("a core"))
        };
        for (n, off) in (-90..=90_i32).step_by(20).enumerate() {
            let (seat, kind) = match n % 3 {
                0 => (SEAT, UnitKind::Raider),
                1 => (theirs, UnitKind::Raider),
                _ => (SEAT, UnitKind::Scout),
            };
            let (home, at) = (core_of(&world, seat), east(&world, off));
            let unit = world.field_unit(seat, home, kind, at);
            assert!(unit.is_some(), "room for a unit");
        }
        let mut runner = crate::runner::Runner::new(world).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
        // In touch and out of touch, seen and not.
        let mut asked = std::collections::BTreeMap::new();
        for _ in 0..30 {
            for _ in 0..5 {
                assert!(runner.step().is_ok(), "the tick runs");
            }
            let world = runner.world();
            let units = world.units();
            let places = || units.positions().iter().zip(units.hit_points());
            for row in 0..units.positions().len() {
                let as_asked = world
                    .holder_of_unit_row(row)
                    .unwrap_or_else(|| panic!("a holder"));
                let is_out = as_asked == Holder::Unit(row);
                for (at, _) in places().filter(|(_, hp)| hp.is_alive()) {
                    let target = crate::sight::Target::unit(world.rules(), UnitKind::Raider, *at);
                    for holder in [as_asked, Holder::Unit(row)] {
                        let sees = world.holder_sees(holder, target);
                        let walked = world.walk_sees_metered(holder, target, &());
                        assert_eq!(sees, walked, "{holder:?} of {target:?}");
                        assert!(is_out || holder == as_asked || !sees, "no eyes of its own");
                    }
                    let sees = world.holder_sees(as_asked, target);
                    *asked.entry((is_out, sees)).or_insert(0_u32) += 1;
                }
            }
        }
        let is_each = asked.len() == 4 && asked.values().all(|count| *count > 20);
        assert!(is_each, "in touch and out, seen and not: {asked:?}");
    }

    /// An enemy unit's look, seen on `seen`.
    fn look(id: u32, seen: u32) -> Look {
        let asset = AssetId::of_unit(UnitId::new(id))
            .unwrap_or_else(|error| panic!("an id: {error:?}"))
            .raw();
        Look {
            asset,
            owner: 1,
            kind: AssetKind::Unit.id(),
            blueprint: UnitKind::Raider.id(),
            at: [Fx::ZERO; 3],
            seen,
            told: seen,
            word: Word::Confirmed,
        }
    }

    fn row_of_unit(world: &World, unit: UnitId) -> usize {
        world
            .units
            .row_of(unit)
            .unwrap_or_else(|error| panic!("a unit: {error:?}"))
            .index()
    }

    fn row_of_beacon(world: &World, beacon: BeaconId) -> usize {
        world
            .beacons
            .row_of(beacon)
            .unwrap_or_else(|error| panic!("a beacon: {error:?}"))
            .index()
    }

    fn scout_at(world: &mut World, at: [Fx; 3]) -> (UnitId, usize) {
        let home = core(world);
        let unit = world
            .field_unit(SEAT, home, UnitKind::Scout, at)
            .unwrap_or_else(|| panic!("a scout"));
        (unit, row_of_unit(world, unit))
    }

    fn steps(world: &mut World, ticks: u32) {
        let mut enc = Enc::with_capacity(0);
        for _ in 0..ticks {
            world
                .step(&mut enc)
                .unwrap_or_else(|error| panic!("a tick: {error}"));
        }
    }

    /// Ruled (section 3.2): away from its seat's Stakes a unit keeps its own
    /// list, and on coming to one it reports it whole, told now, keeping
    /// nothing; until then the seat knows nothing of it.
    #[test]
    fn a_unit_away_keeps_its_own_list_and_reports_it_whole_on_coming_home() {
        let mut world = world();
        let far = east(&world, 90);
        let (unit, row) = scout_at(&mut world, far);
        world.units_report(|_, _| false);
        assert_eq!(
            world.pictures.at_stake(row),
            NO_HOLDER,
            "out of every holding"
        );
        let own = Holder::Unit(row);
        assert_eq!(world.holder_of_unit_row(row), Some(own));
        let seen = look(500, 0);
        assert_eq!(world.tell(own, seen), Wrote::New);
        assert_eq!(
            world.look_in(Holder::Seat(SEAT), seen.asset),
            None,
            "the seat is not told"
        );
        steps(&mut world, 3);
        let home = core_at(&world);
        assert!(world.place_unit_directly(unit, home), "home");
        world.units_report(|_, _| false);
        let now = world.tick.raw();
        let told = world
            .look_in(Holder::Seat(SEAT), seen.asset)
            .unwrap_or_else(|| panic!("reported"));
        assert_eq!((told.seen, told.told), (0, now), "seen then, told now");
        assert_eq!(world.picture_len(own), 0, "it keeps nothing");
        assert_eq!(world.holder_of_unit_row(row), Some(Holder::Seat(SEAT)));
    }

    /// Ruled: a unit that falls before it reports reports nothing.
    #[test]
    fn a_unit_that_falls_before_it_reports_reports_nothing() {
        let mut world = world();
        let far = east(&world, 90);
        let (_, row) = scout_at(&mut world, far);
        world.units_report(|_, _| false);
        let seen = look(501, 0);
        world.tell(Holder::Unit(row), seen);
        if let Some(hp) = world.units.hit_points_mut().get_mut(row) {
            *hp = Hp::ZERO;
        }
        world.units_report(|_, _| false);
        assert_eq!(world.picture_len(Holder::Unit(row)), 0, "its list is gone");
        assert_eq!(world.look_in(Holder::Seat(SEAT), seen.asset), None);
    }

    /// Decided (section 3.2): a unit leaving a Stake is handed the freshest of
    /// what its group knows, as many as its room holds, each told to it then.
    #[test]
    fn a_unit_leaving_is_handed_the_freshest_its_room_holds() {
        let mut world = world();
        let room = world.rules.sensing().unit_room.get();
        for id in 0..room.saturating_add(5) {
            world.tell(Holder::Seat(SEAT), look(600 + id, id));
        }
        let home = core_at(&world);
        let (unit, row) = scout_at(&mut world, home);
        world.units_report(|_, _| false);
        assert_eq!(
            world.holder_of_unit_row(row),
            Some(Holder::Seat(SEAT)),
            "at home"
        );
        let far = east(&world, 90);
        assert!(world.place_unit_directly(unit, far), "away");
        world.units_report(|_, _| false);
        let own = Holder::Unit(row);
        let held = u32::try_from(world.picture_len(own)).unwrap_or(u32::MAX);
        assert_eq!(held, room, "a full room");
        let mut oldest = u32::MAX;
        world.for_each_look(own, |handed| oldest = oldest.min(handed.seen));
        assert_eq!(oldest, 5, "the five oldest stay behind");
    }

    /// Decided (section 3.3): the fresher look wins whichever comes first,
    /// and a contact struck off stays off against a look no newer than the
    /// strike.
    #[test]
    fn the_fresher_look_wins_and_a_strike_holds_against_an_older_word() {
        let mut world = world();
        let seat = Holder::Seat(SEAT);
        let newer = look(700, 20);
        assert_eq!(world.tell(seat, newer), Wrote::New);
        assert_eq!(world.tell(seat, look(700, 10)), Wrote::Older);
        assert_eq!(world.look_in(seat, newer.asset).map(|l| l.seen), Some(20));
        world.strike_off(seat, newer.asset, Strike::whole(30));
        assert_eq!(world.look_in(seat, newer.asset), None, "struck off");
        assert_eq!(
            world.tell(seat, look(700, 25)),
            Wrote::Struck,
            "an older word"
        );
        assert_eq!(
            world.tell(seat, look(700, 31)),
            Wrote::New,
            "seen again since"
        );
    }

    /// Ruled (section 3.1): a Stake no cable joins to the core is a group of
    /// one with a picture of its own; a whole cable merges the two, the
    /// fresher look winning; a cut leaves each side what it knew.
    #[test]
    fn cable_merges_two_pictures_and_a_cut_leaves_each_what_it_knew() {
        let mut world = world();
        let at = east(&world, 12);
        let lone = world
            .place_beacon_directly(SEAT, at, MandateKind::Build, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        steps(&mut world, 1);
        let row = row_of_beacon(&world, lone);
        assert_eq!(
            world.holder_of_beacon_row(row),
            Some(Holder::Group(row)),
            "alone"
        );
        let theirs = look(800, 5);
        let ours = look(801, 6);
        world.tell(Holder::Group(row), theirs);
        world.tell(Holder::Seat(SEAT), ours);
        world.tell(Holder::Group(row), look(801, 9));
        assert_eq!(world.look_in(Holder::Seat(SEAT), theirs.asset), None);
        let core = core(&world);
        assert!(world.lay_cable_directly(SEAT, core, lone), "a cable");
        steps(&mut world, 2);
        assert_eq!(
            world.pictures.group_of(row),
            HOLDER_SEAT,
            "joined to the core"
        );
        let seat = Holder::Seat(SEAT);
        assert_eq!(world.look_in(seat, theirs.asset).map(|l| l.seen), Some(5));
        assert_eq!(
            world.look_in(seat, ours.asset).map(|l| l.seen),
            Some(9),
            "the fresher"
        );
        // Cut it: take the cable's voxel in the column halfway along.
        let near = world
            .beacon_column(core)
            .unwrap_or_else(|| panic!("a column"));
        let far = world
            .beacon_column(lone)
            .unwrap_or_else(|| panic!("a column"));
        let columns: Vec<[i32; 2]> = crate::cable::laid_columns(near, far).collect();
        let [x, y] = columns
            .get(columns.len().div_euclid(2))
            .copied()
            .unwrap_or_else(|| panic!("a run"));
        let at = (-64..256)
            .map(|z| [x, y, z])
            .find(|at| {
                world
                    .voxels
                    .get(*at)
                    .and_then(crate::voxels::Material::cable_of)
                    == Some(SEAT)
            })
            .unwrap_or_else(|| panic!("the cable's voxel"));
        world
            .request_voxel_edit(crate::voxels::VoxelEdit::Set {
                at,
                material: crate::voxels::Material::AIR,
                by: None,
            })
            .unwrap_or_else(|error| panic!("an edit: {error:?}"));
        steps(&mut world, 2);
        assert_eq!(
            world.holder_of_beacon_row(row),
            Some(Holder::Group(row)),
            "cut off"
        );
        for holder in [seat, Holder::Group(row)] {
            assert_eq!(world.look_in(holder, theirs.asset).map(|l| l.seen), Some(5));
            assert_eq!(world.look_in(holder, ours.asset).map(|l| l.seen), Some(9));
        }
    }

    /// Ruled (section 3.1, question 1): when the core falls, the seat's
    /// oldest standing Stake speaks for it, and the seat knows what that
    /// Stake's group knew.
    #[test]
    fn when_the_core_falls_the_oldest_standing_stake_speaks() {
        let mut world = world();
        let first = world
            .place_beacon_directly(SEAT, east(&world, 12), MandateKind::Build, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        let second = world
            .place_beacon_directly(SEAT, east(&world, -12), MandateKind::Build, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        steps(&mut world, 1);
        let (one, two) = (row_of_beacon(&world, first), row_of_beacon(&world, second));
        world.tell(Holder::Group(one), look(900, 3));
        world.tell(Holder::Seat(SEAT), look(901, 4));
        let core_row = row_of_beacon(&world, core(&world));
        if let Some(hp) = world.beacons.hit_points_mut().get_mut(core_row) {
            *hp = Hp::ZERO;
        }
        world.regroup();
        assert_eq!(
            world.pictures.group_of(one),
            HOLDER_SEAT,
            "the oldest speaks"
        );
        assert_eq!(world.holder_of_beacon_row(two), Some(Holder::Group(two)));
        let seat = Holder::Seat(SEAT);
        assert!(
            world.look_in(seat, look(900, 3).asset).is_some(),
            "what it knew"
        );
        assert!(
            world.look_in(seat, look(901, 4).asset).is_none(),
            "not the fallen core's"
        );
    }

    /// Ruled (question 3): as the Push closes, the seat knows what its
    /// commander has seen, still in the field or not; the commander keeps its
    /// list.
    #[test]
    fn the_seat_knows_what_its_commander_saw_as_the_push_closes() {
        let mut world = world();
        let commander = world
            .commander_of(SEAT)
            .unwrap_or_else(|| panic!("a commander"));
        let row = row_of_unit(&world, commander);
        let far = east(&world, 90);
        assert!(world.place_unit_directly(commander, far), "out");
        world.units_report(|_, _| false);
        let seen = look(950, 2);
        world.tell(Holder::Unit(row), seen);
        assert_eq!(world.look_in(Holder::Seat(SEAT), seen.asset), None);
        world.commanders_tell_their_seats();
        assert!(
            world.look_in(Holder::Seat(SEAT), seen.asset).is_some(),
            "told"
        );
        assert!(
            world.look_in(Holder::Unit(row), seen.asset).is_some(),
            "and kept"
        );
    }

    /// An enemy Stake's look, seen on `seen`.
    fn stake_look(id: u32, seen: u32) -> Look {
        let asset = AssetId::of_beacon(BeaconId::new(id))
            .unwrap_or_else(|error| panic!("an id: {error:?}"))
            .raw();
        Look {
            kind: AssetKind::Beacon.id(),
            asset,
            ..look(0, seen)
        }
    }

    /// A Stake of seat 0's `voxels` east of its core, joined to nothing.
    fn lone_stake(world: &mut World, voxels: i32) -> (BeaconId, usize) {
        let at = east(world, voxels);
        let lone = world
            .place_beacon_directly(SEAT, at, MandateKind::Build, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        steps(world, 1);
        let row = row_of_beacon(world, lone);
        assert_eq!(
            world.holder_of_beacon_row(row),
            Some(Holder::Group(row)),
            "alone"
        );
        (lone, row)
    }

    /// Decided (section 3.2): a unit is at its own home where it stands in
    /// its reach, though another Stake of its seat is nearer, and coming
    /// there it reports to the group of every Stake whose reach it stands
    /// in, each once: it stands by them all.
    #[test]
    fn a_unit_by_its_own_post_and_the_core_reports_to_both() {
        let mut world = world();
        let (lone, lone_row) = lone_stake(&mut world, 12);
        let far = east(&world, 90);
        let unit = world
            .field_unit(SEAT, lone, UnitKind::Scout, far)
            .unwrap_or_else(|| panic!("a scout"));
        let row = row_of_unit(&world, unit);
        world.units_report(|_, _| false);
        let seen = look(1000, 0);
        world.tell(Holder::Unit(row), seen);
        let between = east(&world, 4);
        assert!(world.place_unit_directly(unit, between), "by both");
        world.units_report(|_, _| false);
        assert_eq!(
            world.pictures.at_stake(row),
            u32::try_from(lone_row).unwrap_or(u32::MAX),
            "at its own home, though the core is nearer"
        );
        for holder in [Holder::Seat(SEAT), Holder::Group(lone_row)] {
            assert!(
                world.look_in(holder, seen.asset).is_some(),
                "{holder:?} is told"
            );
        }
        assert_eq!(world.picture_len(Holder::Unit(row)), 0, "it keeps nothing");
    }

    /// Decided (question 3's reading): a commander standing by a Stake that
    /// no cable joins to the core tells its seat, as the Push closes, what
    /// that Stake's group knows, read on the spot; the group keeps it.
    #[test]
    fn a_commander_by_an_uncabled_stake_tells_its_seat_what_that_group_knows() {
        let mut world = world();
        let (lone, lone_row) = lone_stake(&mut world, 12);
        let seen = stake_look(1001, 4);
        world.tell(Holder::Group(lone_row), seen);
        let commander = world
            .commander_of(SEAT)
            .unwrap_or_else(|| panic!("a commander"));
        let at = crate::defend::live_beacon_at(&world, lone).unwrap_or_else(|| panic!("it stands"));
        assert!(world.place_unit_directly(commander, at), "by the post");
        world.units_report(|_, _| false);
        assert_eq!(world.look_in(Holder::Seat(SEAT), seen.asset), None);
        world.commanders_tell_their_seats();
        assert_eq!(
            world
                .look_in(Holder::Seat(SEAT), seen.asset)
                .map(|l| l.seen),
            Some(4),
            "told, as seen then"
        );
        assert!(
            world.look_in(Holder::Group(lone_row), seen.asset).is_some(),
            "and kept"
        );
        assert_eq!(
            found_lines(&world),
            1,
            "the post's news is said as it comes home"
        );
    }

    /// A commander's own look of an enemy Stake, told as the Push closes,
    /// raises no line: only a scout's news or a group's says one.
    #[test]
    fn a_commanders_own_look_told_as_the_push_closes_raises_no_line() {
        let mut world = world();
        let commander = world
            .commander_of(SEAT)
            .unwrap_or_else(|| panic!("a commander"));
        let row = row_of_unit(&world, commander);
        let far = east(&world, 90);
        assert!(world.place_unit_directly(commander, far), "out");
        world.units_report(|_, _| false);
        let seen = stake_look(1001, 4);
        world.tell(Holder::Unit(row), seen);
        world.commanders_tell_their_seats();
        assert!(
            world.look_in(Holder::Seat(SEAT), seen.asset).is_some(),
            "told"
        );
        assert_eq!(found_lines(&world), 0, "and no line said");
    }

    /// Decided (section 3.2): an order brings what it names, whichever way it
    /// names it, a Stake or a seat's commander, and nothing for an order that
    /// names no contact; the look keeps the word it had.
    #[test]
    fn an_order_brings_the_contact_it_names_and_no_other() {
        use crate::attack::{Aim, AttackEdit};
        let mut world = world();
        let (lone, _) = lone_stake(&mut world, 12);
        world.set_writ(lone, MandateKind::Attack);
        // The commander counts as at its core.
        world.units_report(|_, _| false);
        let theirs = world
            .commander_of(SeatId::new(1))
            .unwrap_or_else(|| panic!("a commander"));
        let hunted = Look {
            kind: AssetKind::Commander.id(),
            word: Word::Unconfirmed {
                trusted: None,
                medium: crate::picture::Medium::Told,
            },
            ..look(theirs.raw(), 1)
        };
        let named = stake_look(1500, 1);
        let other = stake_look(1501, 1);
        for held in [hunted, named, other] {
            world.tell(Holder::Seat(SEAT), held);
        }
        let holder = world
            .picture_of_beacon(lone)
            .unwrap_or_else(|| panic!("it stands"));
        let order = |world: &mut World, aim: Aim| {
            world.set_attack_settings(lone, &AttackEdit::default(), Some(aim), &());
        };
        order(&mut world, Aim::NearestKnownBeacon);
        order(&mut world, Aim::Commander(None));
        assert_eq!(world.picture_len(holder), 0, "neither names a contact");
        let now = world.tick.raw();
        for (aim, held) in [
            (Aim::Beacon(BeaconId::new(1500)), named),
            (Aim::Commander(Some(1)), hunted),
        ] {
            order(&mut world, aim);
            assert_eq!(
                world.look_in(holder, held.asset),
                Some(Look { told: now, ..held }),
                "brought, its word with it"
            );
        }
        assert_eq!(world.look_in(holder, other.asset), None);
    }

    /// How many `enemy_beacon_found` lines the world holds for [`SEAT`].
    fn found_lines(world: &World) -> usize {
        world
            .events()
            .iter()
            .filter(|event| {
                event.kind == crate::events::EventKind::EnemyBeaconFound && event.seat == Some(SEAT)
            })
            .count()
    }

    /// Decided (section 3.2): a unit leaving is handed what stands before
    /// what moves, so fresh looks of units never crowd a group's Stakes out
    /// of a full room, and a group never holds news no unit can carry.
    #[test]
    fn a_unit_leaving_is_handed_what_stands_before_what_moves() {
        let mut world = world();
        let room = world.rules.sensing().unit_room.get();
        for id in 0..room.saturating_add(5) {
            world.tell(Holder::Seat(SEAT), look(1100 + id, 100 + id));
        }
        let stakes: Vec<Look> = (0..3).map(|id| stake_look(1200 + id, id)).collect();
        for stake in &stakes {
            world.tell(Holder::Seat(SEAT), *stake);
        }
        let home = core_at(&world);
        let (unit, row) = scout_at(&mut world, home);
        world.units_report(|_, _| false);
        let far = east(&world, 90);
        assert!(world.place_unit_directly(unit, far), "away");
        world.units_report(|_, _| false);
        let own = Holder::Unit(row);
        for stake in &stakes {
            assert!(
                world.look_in(own, stake.asset).is_some(),
                "the old Stake {} is handed before fresher units",
                stake.asset
            );
        }
        assert_eq!(
            u32::try_from(world.picture_len(own)).unwrap_or(u32::MAX),
            room,
            "a full room"
        );
    }

    /// `sure`, a trusted look, with a doubtful one of its contact, seen on
    /// `seen` ten voxels off, told beside it.
    fn doubted(sure: Look, seen: u32) -> Look {
        let [x, y, z] = sure.at;
        let off = Fx::from_voxels(10);
        Look {
            at: [
                x.checked_add(off).unwrap_or_else(|| panic!("on the map")),
                y,
                z,
            ],
            seen,
            told: seen,
            word: Word::Unconfirmed {
                trusted: Some(sure.glimpse()),
                medium: crate::picture::Medium::Told,
            },
            ..sure
        }
    }

    /// Decided (section 3.3): a join of two groups and a commander's telling
    /// keep both looks of a row, each with its word.
    #[test]
    fn a_join_and_the_commanders_telling_keep_both_looks_and_their_words() {
        let mut world = world();
        let (lone, lone_row) = lone_stake(&mut world, 12);
        let held = doubted(look(1300, 1), 2);
        assert_eq!(world.tell(Holder::Group(lone_row), held), Wrote::New);
        let seat = Holder::Seat(SEAT);
        // Told by the commander standing by the post as the Push closes.
        let mut by = world.clone();
        let commander = by
            .commander_of(SEAT)
            .unwrap_or_else(|| panic!("a commander"));
        let at = crate::defend::live_beacon_at(&by, lone).unwrap_or_else(|| panic!("it stands"));
        assert!(by.place_unit_directly(commander, at), "by the post");
        by.units_report(|_, _| false);
        assert_eq!(by.look_in(seat, held.asset), None);
        by.commanders_tell_their_seats();
        let now = by.tick.raw();
        assert_eq!(by.look_in(seat, held.asset), Some(held.told_at(now)));
        // Merged by a cable.
        let core = core(&world);
        assert!(world.lay_cable_directly(SEAT, core, lone), "a cable");
        steps(&mut world, 2);
        assert_eq!(world.holder_of_beacon_row(lone_row), Some(seat), "joined");
        assert_eq!(world.look_in(seat, held.asset), Some(held));
    }

    /// A strike of one look of two is told as that wherever it goes: a scout's
    /// report takes away the look whose place it saw empty and no other, from
    /// a holder of both and from one that is told the other later; and a pass
    /// that rebuilds the picture changes nothing.
    #[test]
    fn a_strike_of_one_look_leaves_the_other_wherever_it_is_told() {
        let (sure, held) = (look(1310, 3), doubted(look(1310, 3), 5));
        let raw = Look {
            word: Word::Unconfirmed {
                trusted: None,
                medium: crate::picture::Medium::Told,
            },
            ..held
        };
        for (strike, left) in [(Strike::Doubtful(8), sure), (Strike::Trusted(8), raw)] {
            let mut world = world();
            let (lone, lone_row) = lone_stake(&mut world, 12);
            steps(&mut world, 10);
            let far = east(&world, 90);
            let (unit, row) = scout_at(&mut world, far);
            world.units_report(|_, _| false);
            let own = Holder::Unit(row);
            world.tell(own, held);
            world.strike_off(own, held.asset, strike);
            assert_eq!(world.look_in(own, held.asset), Some(left));
            let (seat, group) = (Holder::Seat(SEAT), Holder::Group(lone_row));
            world.tell(seat, held);
            assert!(world.news_for(own, seat), "the strike is news");
            let home = core_at(&world);
            assert!(world.place_unit_directly(unit, home), "home");
            world.units_report(|_, _| false);
            assert_eq!(world.look_in(seat, held.asset), Some(left), "{strike:?}");
            // The post, which still holds both, is joined: the strike the seat
            // keeps answers the one look and not the other.
            world.tell(group, held);
            let core = core(&world);
            assert!(world.lay_cable_directly(SEAT, core, lone), "a cable");
            steps(&mut world, 2);
            assert_eq!(world.look_in(group, held.asset), None, "the seat's now");
            assert_eq!(world.look_in(seat, held.asset), Some(left), "{strike:?}");
        }
    }

    /// A doubtful look of a strike's own tick is answered whichever comes
    /// first, and so is not brought back or lost by a later join.
    #[test]
    fn a_doubtful_look_of_the_strikes_own_tick_is_answered_in_either_order() {
        for strike_first in [true, false] {
            let mut world = world();
            let (_, lone_row) = lone_stake(&mut world, 12);
            let doubtful = Look {
                word: Word::Unconfirmed {
                    trusted: None,
                    medium: crate::picture::Medium::Told,
                },
                ..look(1320, 1)
            };
            for holder in [Holder::Seat(SEAT), Holder::Group(lone_row)] {
                if strike_first {
                    world.strike_off(holder, doubtful.asset, Strike::whole(1));
                }
                world.tell(holder, doubtful);
                if !strike_first {
                    world.strike_off(holder, doubtful.asset, Strike::whole(1));
                }
                assert_eq!(world.look_in(holder, doubtful.asset), None);
            }
        }
    }

    /// Decided (section 3.3): a trusted look its group lacks is news beside a
    /// newer doubtful one, unless the group has seen its place empty since;
    /// and a strike is news where it answers either look the group keeps.
    #[test]
    fn a_trusted_look_beside_a_newer_doubtful_one_is_news() {
        let mut world = world();
        let (_, lone_row) = lone_stake(&mut world, 12);
        let far = east(&world, 90);
        let (_, row) = scout_at(&mut world, far);
        world.units_report(|_, _| false);
        let (own, group) = (Holder::Unit(row), Holder::Group(lone_row));
        let sure = look(1330, 10);
        let raw = Look {
            word: Word::Unconfirmed {
                trusted: None,
                medium: crate::picture::Medium::Told,
            },
            ..doubted(sure, 20)
        };
        world.tell(group, raw);
        world.tell(own, sure);
        assert!(world.news_for(own, group), "the group has no trusted look");
        world.strike_off(group, sure.asset, Strike::whole(15));
        assert_eq!(world.look_in(group, sure.asset), Some(raw), "the newer");
        assert!(!world.news_for(own, group), "it saw the place empty since");

        let other = look(1331, 10);
        world.tell(group, doubted(other, 20));
        assert!(!world.news_for(own, group), "nothing of it to tell");
        world.strike_off(own, other.asset, Strike::whole(15));
        assert!(world.news_for(own, group), "it answers the trusted look");
        world.strike_off(group, other.asset, Strike::whole(15));
        assert!(!world.news_for(own, group), "and is told once");
    }

    /// Decided (section 3.2): an order brings what it names, however much else
    /// the commander knows: it is handed the contacts its sealed plan's Attack
    /// orders name before any other, they make way last in its full list, and
    /// the order still tells the Stake.
    #[test]
    fn an_order_brings_its_target_past_a_full_room() {
        use crate::attack::{Aim, AttackEdit};
        let mut world = world();
        let (lone, _) = lone_stake(&mut world, 40);
        world.set_writ(lone, MandateKind::Attack);
        let text = r#"{"schema_version":{"major":1},"meta":{"title":"t","author_kind":"HUMAN"},
            "kind":"PLAYBOOK","declarative":{"route":[
            {"label":"a","interface":{"beacon":{"beacon_id":"b_01"},"rows":[
            {"set_mandate":{"attack":{"target":{"beacon":{"beacon_id":"e_01"}},
            "retarget":"NONE","launch":{"segment_ms":0},"after_action":"RETURN_HOME",
            "waves":1}}}]}},
            {"label":"b","interface":{"beacon":{"beacon_id":"b_01"},"rows":[
            {"set_mandate":{"attack":{"target":{"enemy_commander":{"seat":1}},
            "retarget":"NONE","launch":{"segment_ms":0},"after_action":"RETURN_HOME",
            "waves":1}}}]}}]},
            "fallback":{"hold":{"at":{"safest":{}}}}}"#;
        let playbook: pharmakos_proto::gp::v1::Playbook = pharmakos_proto::json::decode(text)
            .unwrap_or_else(|error| panic!("a playbook: {error}"));
        let mut plan = crate::interpreter::Plan::compile(&playbook, world.rules())
            .unwrap_or_else(|error| panic!("it compiles: {error:?}"));
        let target = BeaconId::new(1500);
        plan.pin_foreign(|_| Some(target));
        assert!(world.seal_playbook(SEAT, plan));

        let theirs = world
            .commander_of(SeatId::new(1))
            .unwrap_or_else(|| panic!("a commander"));
        let hunted = Look {
            kind: AssetKind::Commander.id(),
            ..look(theirs.raw(), 1)
        };
        let named = stake_look(1500, 1);
        let room = world.rules.sensing().unit_room.get();
        // The commander at its core, whose seat knows more fresher Stakes than
        // a unit's room.
        world.units_report(|_, _| false);
        for id in 0..room.saturating_add(8) {
            world.tell(Holder::Seat(SEAT), stake_look(1600 + id, 10 + id));
        }
        world.tell(Holder::Seat(SEAT), named);
        world.tell(Holder::Seat(SEAT), hunted);
        let commander = world
            .commander_of(SEAT)
            .unwrap_or_else(|| panic!("a commander"));
        let far = east(&world, 90);
        assert!(world.place_unit_directly(commander, far), "out");
        world.units_report(|_, _| false);
        let own = world.commander_picture(SEAT);
        assert!(matches!(own, Holder::Unit(_)), "{own:?}");
        let len = |world: &World| u32::try_from(world.picture_len(own)).unwrap_or(u32::MAX);
        assert_eq!(len(&world), room, "a full room");
        // What it sees on its way makes no room of them either.
        for id in 0..room {
            assert_eq!(
                world.tell(own, stake_look(1700 + id, 100 + id)),
                Wrote::NewOverOldest
            );
        }
        assert_eq!(len(&world), room);
        let holder = world
            .picture_of_beacon(lone)
            .unwrap_or_else(|| panic!("it stands"));
        for (aim, asset) in [
            (Aim::Beacon(target), named.asset),
            (Aim::Commander(Some(1)), hunted.asset),
        ] {
            assert_eq!(world.look_in(holder, asset), None);
            world.set_attack_settings(lone, &AttackEdit::default(), Some(aim), &());
            assert_eq!(
                world.look_in(holder, asset).map(|look| look.seen),
                Some(1),
                "{aim:?} is brought"
            );
        }
    }

    /// The words of the looks and what each strike answers are saved and
    /// hashed for every kind of holder: two worlds that differ in one alone
    /// hash apart, and each restores as itself.
    #[test]
    fn every_holders_words_and_strikes_round_trip_and_are_hashed() {
        use crate::snapshot::Snapshot;
        let mut base = world();
        let (_, lone_row) = lone_stake(&mut base, 12);
        let far = east(&base, 90);
        let (_, row) = scout_at(&mut base, far);
        steps(&mut base, 20);
        base.units_report(|_, _| false);
        let holders = [
            Holder::Seat(SEAT),
            Holder::Group(lone_row),
            Holder::Unit(row),
        ];
        let sure = look(1340, 1);
        let mut elsewhere = sure;
        elsewhere.at = [Fx::from_voxels(3), Fx::ZERO, Fx::ZERO];
        for holder in holders {
            // One row, told four ways: the shown look is the same in the last
            // three, so only its word tells them apart.
            let rows = [
                Look {
                    word: Word::Confirmed,
                    ..doubted(sure, 5)
                },
                doubted(sure, 5),
                Look {
                    at: doubted(sure, 5).at,
                    ..doubted(elsewhere, 5)
                },
                Look {
                    word: Word::Unconfirmed {
                        trusted: None,
                        medium: crate::picture::Medium::Told,
                    },
                    ..doubted(sure, 5)
                },
            ];
            let looks = rows.map(|row| {
                let mut world = base.clone();
                assert_eq!(world.tell(holder, row), Wrote::New);
                world
            });
            let strikes = [
                Strike::whole(9),
                Strike::Trusted(9),
                Strike::Doubtful(9),
                Strike::Both {
                    trusted: 9,
                    doubtful: 7,
                },
                Strike::Both {
                    trusted: 7,
                    doubtful: 9,
                },
            ]
            .map(|strike| {
                let mut world = base.clone();
                world.strike_off(holder, 77, strike);
                world
            });
            let worlds: Vec<World> = looks.into_iter().chain(strikes).collect();
            let hashes: Vec<u64> = worlds.iter().map(World::state_hash).collect();
            for (at, hash) in hashes.iter().enumerate() {
                assert!(
                    !hashes.iter().take(at).any(|other| other == hash),
                    "{holder:?}: world {at} hashes as an earlier one"
                );
            }
            for (world, hash) in worlds.iter().zip(&hashes) {
                let saved = Snapshot::capture(world).unwrap_or_else(|error| panic!("{error:?}"));
                let mut back = self::world();
                saved
                    .restore_into(&mut back)
                    .unwrap_or_else(|error| panic!("a restore: {error:?}"));
                assert_eq!(back.state_hash(), *hash);
                for asset in [sure.asset, 77] {
                    assert_eq!(back.look_in(holder, asset), world.look_in(holder, asset));
                }
                assert_eq!(back.struck_of(holder), world.struck_of(holder));
            }
        }
    }

    /// The pictures are saved and hashed (AGENTS.md §4.8): a world holding a
    /// group, a unit's list and a strike restores to the same state hash and
    /// the same pictures.
    #[test]
    fn the_pictures_round_trip_through_a_snapshot() {
        let mut world = world();
        let lone = world
            .place_beacon_directly(SEAT, east(&world, 12), MandateKind::Build, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        let far = east(&world, 90);
        let (_, unit_row) = scout_at(&mut world, far);
        steps(&mut world, 1);
        world.units_report(|_, _| false);
        let row = row_of_beacon(&world, lone);
        world.tell(Holder::Group(row), look(990, 1));
        world.tell(Holder::Unit(unit_row), look(991, 1));
        world.strike_off(Holder::Seat(SEAT), look(992, 0).asset, Strike::whole(1));
        let saved = crate::snapshot::Snapshot::capture(&world)
            .unwrap_or_else(|error| panic!("a capture: {error:?}"));
        let mut back = self::world();
        saved
            .restore_into(&mut back)
            .unwrap_or_else(|error| panic!("a restore: {error:?}"));
        assert_eq!(back.state_hash(), world.state_hash());
        assert_eq!(
            back.pictures.group_of_column(),
            world.pictures.group_of_column()
        );
        assert_eq!(
            back.pictures.at_stake_column(),
            world.pictures.at_stake_column()
        );
        let (group, unit) = (look(990, 1).asset, look(991, 1).asset);
        assert_eq!(
            back.look_in(Holder::Group(row), group),
            world.look_in(Holder::Group(row), group)
        );
        assert!(back.look_in(Holder::Group(row), group).is_some());
        assert_eq!(
            back.look_in(Holder::Unit(unit_row), unit),
            world.look_in(Holder::Unit(unit_row), unit)
        );
        assert!(back.look_in(Holder::Unit(unit_row), unit).is_some());
        assert_eq!(
            back.struck_of(Holder::Seat(SEAT)),
            world.struck_of(Holder::Seat(SEAT))
        );
        assert!(
            !back.struck_of(Holder::Seat(SEAT)).is_empty(),
            "the strike is kept"
        );
    }

    /// Cut the cable between `one` and `other`: take its voxel in the column
    /// halfway along.
    fn cut(world: &mut World, one: BeaconId, other: BeaconId) {
        let near = world
            .beacon_column(one)
            .unwrap_or_else(|| panic!("a column"));
        let far = world
            .beacon_column(other)
            .unwrap_or_else(|| panic!("a column"));
        let columns: Vec<[i32; 2]> = crate::cable::laid_columns(near, far).collect();
        let [x, y] = columns
            .get(columns.len().div_euclid(2))
            .copied()
            .unwrap_or_else(|| panic!("a run"));
        let at = (-64..256)
            .map(|z| [x, y, z])
            .find(|at| {
                world
                    .voxels
                    .get(*at)
                    .and_then(crate::voxels::Material::cable_of)
                    == Some(SEAT)
            })
            .unwrap_or_else(|| panic!("the cable's voxel"));
        world
            .request_voxel_edit(crate::voxels::VoxelEdit::Set {
                at,
                material: crate::voxels::Material::AIR,
                by: None,
            })
            .unwrap_or_else(|error| panic!("an edit: {error:?}"));
    }

    /// Two of seat 0's Stakes joined by cable to each other and not to the
    /// core, their group filled to its room: the group's name and room.
    fn a_full_pair(world: &mut World) -> (BeaconId, BeaconId, usize, u32) {
        let (one, one_row) = lone_stake(world, 12);
        let (other, _) = lone_stake(world, 24);
        assert!(world.lay_cable_directly(SEAT, one, other), "a cable");
        steps(world, 2);
        let Some(Holder::Group(named)) = world.holder_of_beacon_row(one_row) else {
            panic!("the recipe: the two Stakes are one group, not the core's");
        };
        let room = world.picture_cap(Holder::Group(named));
        let per = world.rules.sensing().group_room_per_stake.get();
        assert!(room > per, "the recipe: two Stakes' room");
        for id in 0..room {
            world.tell(Holder::Group(named), look(2_000_u32.saturating_add(id), 1));
        }
        assert_eq!(
            world.picture_len(Holder::Group(named)),
            crate::math::index::row(room),
            "the recipe: full"
        );
        (one, other, named, room)
    }

    /// A freed unit row forgets the Stake its last unit stood at, and its
    /// list (M7's `sense1b` review): the next unit to take the row, another
    /// seat's, starts in the field and is handed nothing of the first seat's.
    /// Until the fix it stood at seat 0's core until the next decision tick,
    /// and leaving it there was handed seat 0's picture.
    #[test]
    fn a_freed_unit_row_starts_its_next_unit_in_the_field() {
        let mut world = world();
        let home = core_at(&world);
        let (unit, row) = scout_at(&mut world, home);
        world.units_report(|_, _| false);
        assert_eq!(
            world.holder_of_unit_row(row),
            Some(Holder::Seat(SEAT)),
            "the recipe: at its core"
        );
        let secret = look(700, 1);
        world.tell(Holder::Seat(SEAT), secret);
        if let Some(hp) = world.units.hit_points_mut().get_mut(row) {
            *hp = Hp::ZERO;
        }
        world.free_settled_rows();
        assert!(world.units.row_of(unit).is_err(), "the recipe: freed");
        assert_eq!(
            world.pictures.at_stake(row),
            NO_HOLDER,
            "it forgot its Stake"
        );
        let other = SeatId::new(1);
        let theirs =
            crate::power::core_of(&world, other).unwrap_or_else(|| panic!("seat 1 has a core"));
        let far = east(&world, 90);
        let next = world
            .field_unit(other, theirs, UnitKind::Scout, far)
            .unwrap_or_else(|| panic!("a scout of seat 1's"));
        assert_eq!(row_of_unit(&world, next), row, "the recipe: the same row");
        assert_eq!(world.holder_of_unit_row(row), Some(Holder::Unit(row)));
        world.units_report(|_, _| false);
        assert_eq!(world.look_in(Holder::Unit(row), secret.asset), None);
        assert_eq!(world.look_in(Holder::Seat(other), secret.asset), None);
    }

    /// A unit's Stake falls (M7's `sense1b` review, second pass): the unit
    /// stands in the field with what the group knew, before the tick's
    /// regroup empties that group. The row is then held a while, as an owed
    /// credit holds it, and freed: a save taken then restores, and another
    /// seat's Stake taking the row is not the unit's holder. Until the fix
    /// the unit named the row until the next decision tick.
    #[test]
    fn a_unit_at_a_fallen_stake_stands_in_the_field_with_its_picture() {
        use crate::snapshot::Snapshot;
        let mut world = world();
        let (stake, stake_row) = lone_stake(&mut world, 40);
        let at =
            crate::defend::live_beacon_at(&world, stake).unwrap_or_else(|| panic!("it stands"));
        let (row, known) = a_unit_that_knows(&mut world, stake_row, at);
        fell(&mut world, stake_row);
        assert_eq!(world.holder_of_unit_row(row), Some(Holder::Unit(row)));
        assert!(
            world.look_in(Holder::Unit(row), known.asset).is_some(),
            "it walked out with what the group knew"
        );
        world.free_settled_rows();
        assert!(world.beacons.row_of(stake).is_err(), "the recipe: freed");
        let saved = Snapshot::capture(&world).unwrap_or_else(|error| panic!("{error:?}"));
        let mut back = self::world();
        saved
            .restore_into(&mut back)
            .unwrap_or_else(|error| panic!("a save taken then restores: {error:?}"));
        let next = world
            .place_beacon_directly(SeatId::new(1), at, MandateKind::Build, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("seat 1's Stake"));
        assert_eq!(
            row_of_beacon(&world, next),
            stake_row,
            "the recipe: the same row"
        );
        assert_eq!(world.holder_of_unit_row(row), Some(Holder::Unit(row)));
    }

    /// A fallen core hands over as any Stake does, though its row is never
    /// freed (M7's `sense1b` review, second pass; until the fix its units
    /// read its emptied group until the next decision tick, and were then
    /// handed nothing).
    #[test]
    fn a_unit_at_a_fallen_core_keeps_what_its_seat_knew() {
        let mut world = world();
        let _ = lone_stake(&mut world, 40);
        let home = core(&world);
        let core_row = row_of_beacon(&world, home);
        let at = core_at(&world);
        let (row, known) = a_unit_that_knows(&mut world, core_row, at);
        fell(&mut world, core_row);
        assert_eq!(world.holder_of_unit_row(row), Some(Holder::Unit(row)));
        world.units_report(|_, _| false);
        assert!(world.look_in(Holder::Unit(row), known.asset).is_some());
    }

    /// Both Stakes of one group fall in one tick of a Push, between decision
    /// ticks, as the tick itself runs it: the living unit there stands in the field with as
    /// much of the group's picture as it carries, and the dead one beside
    /// it, freed in the same tick, leaves nothing in its row.
    #[test]
    fn a_whole_group_falling_in_a_push_leaves_its_living_unit_what_it_carries() {
        let mut world = world();
        let (one, _) = lone_stake(&mut world, 40);
        let (other, _) = lone_stake(&mut world, 52);
        assert!(world.lay_cable_directly(SEAT, one, other), "a cable");
        steps(&mut world, 2);
        let named = row_of_beacon(&world, one);
        assert_eq!(
            world.holder_of_beacon_row(row_of_beacon(&world, other)),
            Some(Holder::Group(named)),
            "the recipe: one group"
        );
        for id in 0..world.picture_cap(Holder::Group(named)) {
            world.tell(Holder::Group(named), look(2_000_u32.saturating_add(id), 1));
        }
        let at =
            crate::defend::live_beacon_at(&world, other).unwrap_or_else(|| panic!("it stands"));
        let (_, living) = scout_at(&mut world, at);
        let (_, dead) = scout_at(&mut world, at);
        // The Push's first tick is a decision tick, on which the units
        // report; the Stakes fall on the next, where only their fall can
        // move the units at them.
        let tick = world.tick;
        world.open_push(tick);
        steps(&mut world, 1);
        for unit in [living, dead] {
            assert_eq!(
                world.holder_of_unit_row(unit),
                Some(Holder::Group(named)),
                "the recipe: at the group's Stake"
            );
        }
        for stake in [one, other] {
            let row = row_of_beacon(&world, stake);
            if let Some(hp) = world.beacons.hit_points_mut().get_mut(row) {
                *hp = Hp::ZERO;
            }
        }
        if let Some(hp) = world.units.hit_points_mut().get_mut(dead) {
            *hp = Hp::ZERO;
        }
        steps(&mut world, 1);
        assert!(!world.is_decision_tick(), "the recipe: no unit reported");
        assert_eq!(world.holder_of_unit_row(living), Some(Holder::Unit(living)));
        assert_eq!(
            world.picture_len(Holder::Unit(living)),
            crate::math::index::row(world.picture_cap(Holder::Unit(living)))
        );
        assert_eq!(world.pictures.at_stake(dead), NO_HOLDER);
        assert_eq!(world.pictures.units.key(dead), Some(super::NO_KEY));
    }

    /// Ruled (question 3): the seat knows in the Lull what its commander has
    /// seen, though a Stake falls on the tick the Push closes: its core,
    /// with the commander in the field, whose picture the tick's regroup
    /// rebuilds, and an uncabled post with the commander at it, which tells
    /// what it carried away from there (M7's `sense1b` review, third pass).
    #[test]
    fn a_stake_falling_as_the_push_closes_keeps_the_commanders_news() {
        for core_falls in [true, false] {
            let mut world = short_push_world();
            let (post, post_row) = lone_stake(&mut world, 40);
            let commander = world
                .commander_of(SEAT)
                .unwrap_or_else(|| panic!("a commander"));
            let row = row_of_unit(&world, commander);
            let place = if core_falls {
                east(&world, 90)
            } else {
                crate::defend::live_beacon_at(&world, post).unwrap_or_else(|| panic!("it stands"))
            };
            let tick = world.tick;
            world.open_push(tick);
            let ran = world.match_state.segment_ticks().saturating_sub(1);
            steps(&mut world, ran);
            assert!(world.place_unit_directly(commander, place), "placed");
            world.units_report(|_, _| false);
            let holder = if core_falls {
                Holder::Unit(row)
            } else {
                Holder::Group(post_row)
            };
            assert_eq!(world.holder_of_unit_row(row), Some(holder), "the recipe");
            let seen = look(950, 2);
            world.tell(holder, seen);
            assert_eq!(world.look_in(Holder::Seat(SEAT), seen.asset), None);
            let falls = if core_falls {
                row_of_beacon(&world, core(&world))
            } else {
                post_row
            };
            if let Some(hp) = world.beacons.hit_points_mut().get_mut(falls) {
                *hp = Hp::ZERO;
            }
            assert_eq!(world.match_state.phase(), crate::runner::MatchPhase::Push);
            steps(&mut world, 1);
            assert_eq!(world.match_state.phase(), crate::runner::MatchPhase::Recap);
            assert!(
                world.look_in(Holder::Seat(SEAT), seen.asset).is_some(),
                "told, the core falling: {core_falls}"
            );
        }
    }

    /// A unit never writes into another seat's group, whatever its Stake
    /// column names.
    #[test]
    fn a_unit_naming_another_seats_stake_writes_its_own_list() {
        let mut world = world();
        let far = east(&world, 90);
        let (_, row) = scout_at(&mut world, far);
        let theirs = crate::power::core_of(&world, SeatId::new(1))
            .unwrap_or_else(|| panic!("seat 1 has a core"));
        let named =
            u32::try_from(row_of_beacon(&world, theirs)).unwrap_or_else(|_| panic!("a row"));
        world.units_report(|_, _| false);
        if let Some(at) = world.pictures.at_stake.get_mut(row) {
            *at = named;
        }
        assert_eq!(world.pictures.at_stake(row), named, "the recipe");
        assert_eq!(world.holder_of_unit_row(row), Some(Holder::Unit(row)));
    }

    /// A scout at `at`, the Stake of beacon row `stake`, whose group holds
    /// one look: the scout's row and the look.
    fn a_unit_that_knows(world: &mut World, stake: usize, at: [Fx; 3]) -> (usize, Look) {
        let (_, row) = scout_at(world, at);
        world.units_report(|_, _| false);
        let holder = world
            .holder_of_beacon_row(stake)
            .unwrap_or_else(|| panic!("a holder"));
        assert_eq!(
            world.holder_of_unit_row(row),
            Some(holder),
            "the recipe: at the Stake"
        );
        let known = look(700, 1);
        world.tell(holder, known);
        (row, known)
    }

    /// The Stake of beacon row `stake` falls, its death settles and the
    /// tick's regroup runs, its row still held.
    fn fell(world: &mut World, stake: usize) {
        if let Some(hp) = world.beacons.hit_points_mut().get_mut(stake) {
            *hp = Hp::ZERO;
        }
        world.settle_beacon_deaths();
        world.cable_pass();
    }

    /// Decided (section 3.3, "room grows with its Stakes"): a group that
    /// loses a Stake and keeps its name forgets its oldest looks down to its
    /// smaller room (M7's `sense1b` review; until the fix it kept them all).
    #[test]
    fn a_group_that_loses_a_stake_forgets_down_to_its_room() {
        let mut world = world();
        let (one, other, named, room) = a_full_pair(&mut world);
        cut(&mut world, one, other);
        steps(&mut world, 2);
        let kept = world
            .holder_of_beacon_row(named)
            .unwrap_or_else(|| panic!("a holder"));
        let cap = world.picture_cap(kept);
        assert!(cap < room, "the recipe: one Stake's room");
        assert_eq!(world.picture_len(kept), crate::math::index::row(cap));
    }

    /// A restore refuses holders no run writes (M7's `sense1b` review): a
    /// group of two seats' Stakes, a unit at another seat's Stake, and a
    /// group holding more than its Stakes' room.
    #[test]
    fn a_restore_refuses_holders_no_run_writes() {
        use crate::snapshot::{Snapshot, SnapshotError};
        let mut world = world();
        let (one, _, named, _) = a_full_pair(&mut world);
        let far = east(&world, 90);
        let (_, unit_row) = scout_at(&mut world, far);
        world.units_report(|_, _| false);
        let saved = Snapshot::capture(&world).unwrap_or_else(|error| panic!("{error:?}"));
        let theirs = crate::power::core_of(&world, SeatId::new(1))
            .unwrap_or_else(|| panic!("seat 1 has a core"));
        let their_row = row_of_beacon(&world, theirs);
        let own_row = row_of_beacon(&world, one);
        let refused = |snapshot: Snapshot| {
            let mut back = self::world();
            snapshot.restore_into(&mut back).err()
        };
        let mut mixed = saved.clone();
        let column = &mut mixed.pictures.group_of;
        let need = own_row.max(their_row).saturating_add(1);
        if column.len() < need {
            column.resize(need, NO_HOLDER);
        }
        // Seat 1's core joins seat 0's pair, whose name still names
        // itself, so only the check of a group's seats can refuse it.
        let name = u32::try_from(named).unwrap_or_else(|_| panic!("a row"));
        assert_eq!(own_row, named, "the recipe: the pair is named by `one`");
        if let Some(holder) = column.get_mut(their_row) {
            *holder = name;
        }
        assert!(matches!(
            refused(mixed),
            Some(SnapshotError::OutOfRange("picture_group_of"))
        ));
        let mut astray = saved.clone();
        let column = &mut astray.pictures.at_stake;
        if column.len() <= unit_row {
            column.resize(unit_row.saturating_add(1), NO_HOLDER);
        }
        if let Some(stake) = column.get_mut(unit_row) {
            *stake = u32::try_from(their_row).unwrap_or_else(|_| panic!("a row"));
        }
        assert!(matches!(
            refused(astray),
            Some(SnapshotError::OutOfRange("picture_at_stake"))
        ));
        // A Stake of its own that fell, as a tick that settles its death
        // never leaves it.
        let mut world = self::world();
        let (stake, stake_row) = lone_stake(&mut world, 40);
        let at =
            crate::defend::live_beacon_at(&world, stake).unwrap_or_else(|| panic!("it stands"));
        let _ = scout_at(&mut world, at);
        world.units_report(|_, _| false);
        let mut fallen = Snapshot::capture(&world).unwrap_or_else(|error| panic!("{error:?}"));
        assert!(refused(fallen.clone()).is_none(), "the recipe: standing");
        if let Some(hp) = fallen.beacon_hp.get_mut(stake_row) {
            *hp = 0;
        }
        let error = refused(fallen);
        assert!(
            matches!(error, Some(SnapshotError::OutOfRange("picture_at_stake"))),
            "{error:?}"
        );
        // The pair's second Stake read as a group of its own: the pair's
        // block now holds two Stakes' looks for one.
        let mut over = saved;
        let named = u32::try_from(named).unwrap_or_else(|_| panic!("a row"));
        for holder in &mut over.pictures.group_of {
            if *holder == named {
                *holder = NO_HOLDER;
            }
        }
        assert!(matches!(
            refused(over),
            Some(SnapshotError::OutOfRange("picture_groups"))
        ));
    }
}
