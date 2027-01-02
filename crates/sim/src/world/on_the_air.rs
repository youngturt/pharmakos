// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The passes that keep the keys, the sets and the last touches
//! ([`crate::on_the_air`]; `docs/design/sensing.md`, section 3.7).
//!
//! Two run on a tick of a Push. The first is with the last reports, and reads who is in
//! touch as this tick's sensors did, before the tick's falls. The second is after the
//! cable pass, over the groups as the joins then stand, and runs in every phase. Both
//! take a unit at the Stake it is counted at. On a decision tick a third takes each unit
//! at every Stake it stands by, by the rule its report goes by (`World::report`).
//!
//! Their work is linear in the Stakes, the units and the words held, and in every pair of
//! a unit and a Stake of its seat it stands by on a decision tick. It is counted
//! ([`World::air_rows`]).

use super::World;
use crate::air::{Aerial, Floor, Shape, Sound, Strength};
use crate::interpreter::StepFailure;
use crate::on_the_air::{KeyRefused, Mute, OnTheAir, Set, Spoken};
use crate::picture::{Holder, Reach};
use crate::sight::speaks_for;
use crate::tables::{BeaconId, SeatId, StructureKind};
use crate::voice::PageLength;

/// Every row of a table of `count` rows.
fn rows(count: u32) -> core::ops::Range<usize> {
    0..crate::math::index::row(count)
}

impl World {
    /// The keys, the sets and the last touches.
    #[must_use]
    pub const fn on_the_air(&self) -> &OnTheAir {
        &self.on_the_air
    }

    /// Press the key of `beacon`: it is on the air, with a fresh page of `length`. It
    /// hears from its Keybearer, whose hand presses it, what that knows of home. Its
    /// group and its units hear as the tick ends.
    ///
    /// It asks for no Mast: [`World::commit_key_press`] does, which a playbook reaches.
    ///
    /// # Errors
    ///
    /// [`KeyRefused`], and nothing is changed.
    pub fn put_on_the_air(
        &mut self,
        beacon: BeaconId,
        length: PageLength,
    ) -> Result<(), KeyRefused> {
        let row = self
            .beacons
            .row_of(beacon)
            .map_err(|_| KeyRefused::NoStake)?
            .index();
        if !self.beacons.stands(row) {
            return Err(KeyRefused::NoStake);
        }
        let record = self.beacons.pressed().get(row);
        if !record.is_some_and(|record| crate::holdfast::may_join(*record)) {
            return Err(KeyRefused::NotCommissioned);
        }
        self.on_the_air.press(row, beacon, length)?;
        self.keybearer_tells(row);
        Ok(())
    }

    /// `seat`'s Keybearer presses the key of `beacon` by hand (`gp.v1.PressRow`'s `KEY`):
    /// [`World::put_on_the_air`], within a Mast's reach.
    ///
    /// # Errors
    ///
    /// Nothing is changed by any of them. In this order: [`StepFailure::BeaconGone`] for a
    /// beacon that does not stand or is another seat's, [`StepFailure::NotCommissioned`],
    /// and [`StepFailure::NoMast`] where no lit Mast of the seat's hears it.
    pub(crate) fn commit_key_press(
        &mut self,
        seat: SeatId,
        beacon: BeaconId,
        length: PageLength,
        meter: &dyn crate::seams::Meter,
    ) -> Result<(), StepFailure> {
        meter.rows(1);
        let row = self
            .beacons
            .row_of(beacon)
            .map_err(|_| StepFailure::BeaconGone)?
            .index();
        if self.beacons.seats().get(row) != Some(&seat.raw()) || !self.beacons.stands(row) {
            return Err(StepFailure::BeaconGone);
        }
        let record = self.beacons.pressed().get(row);
        if !record.is_some_and(|record| crate::holdfast::may_join(*record)) {
            return Err(StepFailure::NotCommissioned);
        }
        if !self.a_mast_hears(seat, row, meter) {
            return Err(StepFailure::NoMast);
        }
        self.put_on_the_air(beacon, length)
            .map(|()| self.tell_of_the_key(seat, (beacon, row), length))
            .map_err(|refused| match refused {
                KeyRefused::NoStake => StepFailure::BeaconGone,
                // E7: cannot miss: no match is long enough for the last press
                KeyRefused::NotCommissioned | KeyRefused::PressesSpent => {
                    StepFailure::NotCommissioned
                }
            })
    }

    /// `seat` is told that the Stake `beacon` in `row` is on the air, and for how many
    /// beats: a hand of its own did it.
    fn tell_of_the_key(
        &mut self,
        seat: SeatId,
        (beacon, row): (BeaconId, usize),
        length: PageLength,
    ) {
        // E7: cannot miss: a Stake that stands has a place, and an id an asset holds
        let (Some(at), Ok(asset)) = (
            self.beacons.positions().get(row).copied(),
            crate::knowledge::AssetId::of_beacon(beacon),
        ) else {
            return;
        };
        self.emit(
            self.tick,
            crate::events::Emission::of(crate::events::EventKind::StakeOnTheAir)
                .seat(seat)
                .subject(asset)
                .at(crate::knowledge::Position::from_array(at))
                .value(i64::from(length.beats())),
        );
    }

    /// Whether a finished Radio Mast of `seat` stands, lit or not.
    #[must_use]
    pub fn has_a_mast(&self, seat: SeatId) -> bool {
        let of = self.structures.seats().iter().zip(self.structures.kinds());
        let mut masts = (0_usize..).zip(of).filter(|(_, (owner, kind))| {
            **owner == seat.raw()
                && crate::tables::StructureKind::from_id(**kind)
                    == Some(crate::tables::StructureKind::RadioMast)
        });
        masts.any(|(row, _)| {
            let stands = self.structures.hit_points().get(row);
            stands.is_some_and(|hp| hp.is_alive())
                && self.structures.building().get(row) == Some(&false)
        })
    }

    /// Whether a lit Mast of `seat` hears the shout of the Stake in `row` clearly, in
    /// quiet air, as the ground lies. A Mast still going up hears nothing.
    fn a_mast_hears(&self, seat: SeatId, row: usize, meter: &dyn crate::seams::Meter) -> bool {
        let eye = |kind| Some(self.rules.structure(kind)?.heights.eye);
        let stake = (self.beacons.positions().get(row))
            .and_then(|at| crate::sight::end(*at, self.rules.beacon_row().heights.eye));
        let (Some(stake), Some(tall)) = (stake, eye(StructureKind::RadioMast)) else {
            return false;
        };
        let clearly = Some(Strength::Clear);
        let mut read = 0_usize;
        let hears = rows(self.structures.len()).any(|at| {
            read = read.saturating_add(1);
            if self.structures.kinds().get(at) != Some(&StructureKind::RadioMast.id())
                || !crate::power::structure_is_live(self, seat, at)
            {
                return false;
            }
            let mast = self.structures.positions().get(at);
            let Some(mast) = mast.and_then(|mast| crate::sight::end(*mast, tall)) else {
                return false;
            };
            let shout = Sound::new(
                self.rules.radio().shout,
                (stake, Aerial::SET),
                (mast, Aerial::Mast(Shape::Round)),
                Floor::QUIET,
            );
            // A line is asked only where the ground can change the answer.
            shout.strength(true) >= clearly
                || (shout.strength(false) >= clearly && self.surface().clear(stake, mast))
        });
        meter.rows(read);
        hears
    }

    /// The set `of` speaks on the running beat: its own page holds the beat used from
    /// here on, and it keeps where and when it spoke. Nobody hears it: this is the page's
    /// half of a call ([`World::voices`] has the whole), and only tests call it.
    ///
    /// # Errors
    ///
    /// [`Mute`], and nothing is changed.
    pub fn use_the_beat(&mut self, of: Set) -> Result<(), Mute> {
        let (row, at) = match of {
            Set::Stake(beacon) => {
                let row = self.beacons.row_of(beacon).map_err(|_| Mute::NoSet)?;
                let row = row.index();
                let at = self.beacons.positions().get(row);
                (row, at.filter(|_| self.beacons.stands(row)))
            }
            Set::Unit(unit) => {
                let row = self.units.row_of(unit).map_err(|_| Mute::NoSet)?;
                let row = row.index();
                let at = self.units.positions().get(row);
                (row, at.filter(|_| self.lives_in(row)))
            }
        };
        let square = at.and_then(|at| self.square_of(*at)).ok_or(Mute::NoSet)?;
        let now = Spoken {
            tick: self.tick,
            square,
        };
        let beat = self.rules.radio().beat;
        match of {
            Set::Stake(_) => self.on_the_air.stake_speaks(row, now, beat),
            Set::Unit(_) => self.on_the_air.unit_speaks(row, now, beat),
        }
    }

    /// The Stake in `row` hears what its seat's Keybearer knows of home: that one raised
    /// it, or pressed its key.
    fn keybearer_tells(&mut self, row: usize) {
        let touch = self
            .beacons
            .seats()
            .get(row)
            .and_then(|seat| self.commander_of(SeatId::new(*seat)))
            .and_then(|commander| self.units.row_of(commander).ok())
            .and_then(|commander| self.on_the_air.touch_of_unit(commander.index()));
        if let Some(touch) = touch {
            self.on_the_air.tell_stake(row, touch);
        }
    }

    /// The Stake just raised in `row` knows what its Keybearer knew.
    pub(super) fn a_stake_is_raised(&mut self, row: usize) {
        self.keybearer_tells(row);
        self.voices.a_stake_is_raised(row, self.tick.raw());
    }

    /// The unit just made in `row` knows of home what the Stake in `stake` that made it
    /// does, and has its page.
    pub(super) fn a_unit_is_made(&mut self, row: usize, stake: usize) {
        if let Some(touch) = self.on_the_air.touch_of_stake(stake) {
            self.on_the_air.tell_unit(row, touch);
        }
        let copy = self.on_the_air.copy_for(stake);
        self.on_the_air.set_copy(row, copy);
        self.voices.forget_unit(row, self.tick.raw());
    }

    /// The pressed record of the Stake in `row` was written. One struck from the roll
    /// goes off the air: its key stands on its commission.
    pub(super) fn hold_the_key_to_the_roll(&mut self, row: usize) {
        let record = self.beacons.pressed().get(row);
        if !record.is_some_and(|record| crate::holdfast::may_join(*record)) {
            self.on_the_air.silence(row);
        }
    }

    pub(super) fn lives_in(&self, row: usize) -> bool {
        self.units
            .hit_points()
            .get(row)
            .is_some_and(|hp| hp.is_alive())
    }

    /// Whether a machine of `seat` that writes to `holder` is in touch with home.
    fn is_home(holder: Option<Holder>, seat: Option<&u8>) -> bool {
        seat.is_some_and(|seat| speaks_for(holder, SeatId::new(*seat)))
    }

    /// How many rows the passes of the last tick went through: Stakes, units, words
    /// told, and Stakes a unit was held against. Diagnostic, never hashed, never
    /// snapshotted.
    #[must_use]
    pub const fn air_rows(&self) -> u32 {
        self.air_rows
    }

    fn count_air(&mut self, rows: usize) {
        // E7: cannot miss: a count of table rows
        let rows = u32::try_from(rows).unwrap_or(u32::MAX);
        self.air_rows = self.air_rows.saturating_add(rows);
    }

    /// The first pass, with [`World::keep_reports`] and by its rule of who is in touch:
    /// a Stake or a unit cut off as the tick ends was still in touch on it. A Push that
    /// opens resets none of this, unlike the last reports: a Stake cut off knows of home
    /// in the next round what it knew in the last.
    pub(super) fn keep_last_touches(&mut self) {
        let now = self.tick;
        for row in rows(self.beacons.len()) {
            if Self::is_home(
                self.holder_of_beacon_row(row),
                self.beacons.seats().get(row),
            ) {
                self.on_the_air.tell_stake(row, now);
            }
        }
        self.meet();
    }

    /// The second pass, once the groups are re-formed: what is known meets across the
    /// new joins. A Stake joined to home only now has home's own word through it.
    pub(super) fn share_last_touches(&mut self) {
        self.meet();
    }

    /// Every unit tells the Stake it is counted at which beats of its page it knows are
    /// used, each group shares what its Stakes know, and every unit hears from its Stake.
    ///
    /// All is told before anything is handed on, and joining is in no order, so which
    /// row comes first changes nothing.
    fn meet(&mut self) {
        let begun = self.on_the_air.has_begun();
        if begun {
            for row in rows(self.units.len()) {
                if let Some(stake) = self.counted_at(row) {
                    self.unit_tells(row, stake);
                }
            }
        }
        self.groups_share();
        for row in rows(self.units.len()) {
            let Some(stake) = self.counted_at(row) else {
                continue;
            };
            if let Some(touch) = self.on_the_air.touch_of_stake(stake) {
                self.on_the_air.tell_unit(row, touch);
            }
            if begun {
                self.unit_takes_its_page(row, stake);
                self.on_the_air.unit_learns(row, stake);
            }
        }
        let units = crate::math::index::row(self.units.len());
        self.count_air(units.saturating_mul(if begun { 2 } else { 1 }));
    }

    /// The third, as units come and go on a decision tick, over the Stakes in `reach`: a
    /// unit that stands by several of its seat's Stakes tells and hears each of their
    /// groups, as it tells each of them its looks. The groups share
    /// what it told with the next pass, and what one of them told it, it tells the others
    /// on the next decision tick.
    pub(super) fn meet_in_reach(&mut self, reach: &[Reach]) {
        let begun = self.on_the_air.has_begun();
        let mut walks: usize = 0;
        if begun {
            for row in rows(self.units.len()) {
                if self.on_the_air.copy(row).is_none() {
                    continue;
                }
                walks = walks.saturating_add(1);
                for stake in self.stood_by(row, reach) {
                    self.unit_tells(row, stake);
                }
            }
        }
        for row in rows(self.units.len()) {
            walks = walks.saturating_add(1);
            for stake in self.stood_by(row, reach) {
                if let Some(touch) = self.on_the_air.touch_of_stake(stake) {
                    self.on_the_air.tell_unit(row, touch);
                }
                if begun {
                    self.unit_takes_its_page(row, stake);
                }
            }
            // Once it has its page, whichever of them its own Stake is.
            if self.on_the_air.copy(row).is_some() {
                walks = walks.saturating_add(1);
                for stake in self.stood_by(row, reach) {
                    self.on_the_air.unit_learns(row, stake);
                }
            }
        }
        self.count_air(walks.saturating_mul(reach.len()));
    }

    /// The rows of the Stakes in `reach` that the unit in `row` stands by, where it
    /// lives.
    fn stood_by<'a>(
        &self,
        row: usize,
        reach: &'a [Reach],
    ) -> impl Iterator<Item = usize> + use<'a> {
        let seat = self.units.seats().get(row).copied();
        let place = self.units.positions().get(row).copied();
        let place = place.filter(|_| self.lives_in(row));
        reach
            .iter()
            .filter(move |stake| super::picture::in_reach(stake, seat, place))
            .filter_map(|stake| usize::try_from(stake.row).ok())
    }

    /// The row of the Stake the unit in `row` is counted at, where it lives. That Stake
    /// stands, or falls this tick: its fall clears it (`World::stake_fell`).
    fn counted_at(&self, row: usize) -> Option<usize> {
        let stake = usize::try_from(self.pictures.at_stake(row)).ok()?;
        self.lives_in(row).then_some(stake)
    }

    fn unit_tells(&mut self, row: usize, stake: usize) {
        if let Some(copy) = self.on_the_air.copy(row) {
            self.on_the_air.learn(stake, copy);
        }
    }

    /// The unit in `row`, at the Stake in `stake`, takes its own Stake's page where that
    /// one is of the same group, or none if that is off the air.
    fn unit_takes_its_page(&mut self, row: usize, stake: usize) {
        let home = self.units.homes().get(row).copied();
        let home = home.and_then(|home| self.beacons.row_of(home).ok());
        if let Some(home) = home.map(crate::ids::Row::index)
            && self.holder_of_beacon_row(home) == self.holder_of_beacon_row(stake)
        {
            let copy = self.on_the_air.copy_for(home);
            self.on_the_air.set_copy(row, copy);
        }
    }

    /// The Stakes of each group share the latest of their last touches and all they know
    /// of pages. One of them gathers it, and each then takes it from that one.
    fn groups_share(&mut self) {
        let mut speaks: [Option<usize>; 256] = [None; 256];
        let mut told = 0_u32;
        for gathering in [true, false] {
            for row in rows(self.beacons.len()) {
                let first = match self.holder_of_beacon_row(row) {
                    None => continue,
                    Some(Holder::Seat(seat)) => speaks
                        .get_mut(usize::from(seat.raw()))
                        .map(|first| *first.get_or_insert(row)),
                    // A group is named by one of its rows ([`World::regroup`]).
                    Some(Holder::Group(name)) => Some(name),
                    Some(Holder::Unit(_)) => None,
                };
                let Some(first) = first.filter(|first| *first != row) else {
                    continue;
                };
                let (from, to) = if gathering {
                    (row, first)
                } else {
                    (first, row)
                };
                if let Some(touch) = self.on_the_air.touch_of_stake(from) {
                    self.on_the_air.tell_stake(to, touch);
                }
                told = told.saturating_add(self.on_the_air.learn_from(to, from));
            }
        }
        let stakes = crate::math::index::row(self.beacons.len()).saturating_mul(2);
        self.count_air(stakes.saturating_add(crate::math::index::row(told)));
    }
}
