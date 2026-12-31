// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The passes that keep the keys, the sets and the last touches
//! ([`crate::on_the_air`]; `docs/design/sensing.md`, section 3.7).
//!
//! Two run on a tick of a Push. The first is with the last reports, and reads who is in
//! touch as this tick's sensors did, before the tick's falls. The second is after the
//! cable pass, over the groups as the joins then stand, and runs in every phase.

use super::World;
use crate::on_the_air::{KeyRefused, Mute, OnTheAir, Set, Spoken};
use crate::picture::Holder;
use crate::sight::speaks_for;
use crate::tables::{BeaconId, SeatId};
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
    /// No playbook reaches it yet: only tests call it.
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
        self.on_the_air.press(row, length)?;
        self.keybearer_tells(row);
        Ok(())
    }

    /// The set `of` speaks on the running beat: its own page holds the beat used from
    /// here on, and it keeps where and when it spoke. Nobody hears it.
    ///
    /// No machine speaks yet: only tests call it.
    ///
    /// # Errors
    ///
    /// [`Mute`], and nothing is changed.
    pub fn use_the_beat(&mut self, of: Set) -> Result<(), Mute> {
        let (row, at) = match of {
            Set::Stake(beacon) => {
                let row = self.beacons.row_of(beacon).map_err(|_| Mute::NoSet)?;
                let row = row.index();
                (row, self.beacons.positions().get(row))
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
        match of {
            Set::Stake(_) => self.on_the_air.stake_speaks(row, now),
            Set::Unit(_) => self.on_the_air.unit_speaks(row, now),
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
    }

    /// The unit just made in `row` knows of home what the Stake in `stake` that made it
    /// does, and has its page.
    pub(super) fn a_unit_is_made(&mut self, row: usize, stake: usize) {
        if let Some(touch) = self.on_the_air.touch_of_stake(stake) {
            self.on_the_air.tell_unit(row, touch);
        }
        let id = self.beacons.ids().get(stake).copied().map(BeaconId::new);
        let copy = id.and_then(|id| self.on_the_air.copy_for(stake, id));
        self.on_the_air.set_copy(row, copy);
    }

    /// The pressed record of the Stake in `row` was written. One struck from the roll
    /// goes off the air: its key stands on its commission.
    pub(super) fn hold_the_key_to_the_roll(&mut self, row: usize) {
        let record = self.beacons.pressed().get(row);
        if !record.is_some_and(|record| crate::holdfast::may_join(*record)) {
            self.on_the_air.silence(row);
        }
    }

    fn lives_in(&self, row: usize) -> bool {
        self.units
            .hit_points()
            .get(row)
            .is_some_and(|hp| hp.is_alive())
    }

    /// Whether a machine of `seat` that writes to `holder` is in touch with home.
    fn is_home(holder: Option<Holder>, seat: Option<&u8>) -> bool {
        seat.is_some_and(|seat| speaks_for(holder, SeatId::new(*seat)))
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
        self.units_hear_their_stakes();
        self.join_pages();
    }

    /// The second pass, once the groups are re-formed: Stakes joined by cable share the
    /// latest of their last touches, and pages meet across the new joins. A Stake joined
    /// to home only now has home's own word through it.
    pub(super) fn share_last_touches(&mut self) {
        for row in rows(self.beacons.len()) {
            let Some(group) = self.holder_of_beacon_row(row) else {
                continue;
            };
            // Later is never undone, so whichever row is told first, all end alike.
            let latest = rows(self.beacons.len())
                .filter(|other| self.holder_of_beacon_row(*other) == Some(group))
                .filter_map(|other| self.on_the_air.touch_of_stake(other))
                .max();
            if let Some(latest) = latest {
                self.on_the_air.tell_stake(row, latest);
            }
        }
        self.units_hear_their_stakes();
        self.join_pages();
    }

    /// Each unit that stands at a Stake has that Stake's last touch, if later. It gives
    /// the Stake none of its own: a scout brings no word of home's Masts.
    fn units_hear_their_stakes(&mut self) {
        for row in rows(self.units.len()) {
            let touch = usize::try_from(self.pictures.at_stake(row))
                .ok()
                .filter(|_| self.lives_in(row))
                .and_then(|stake| self.on_the_air.touch_of_stake(stake));
            if let Some(touch) = touch {
                self.on_the_air.tell_unit(row, touch);
            }
        }
    }

    /// Join the copies of each page that are in touch with each other.
    ///
    /// All is gathered before anything is handed on, and joining is in no order, so
    /// which row comes first changes nothing:
    ///
    /// 1. a unit in touch with the Stake whose page it holds tells it the beats it used,
    ///    and one in touch with home tells home, each only where its copy is of that
    ///    Stake's latest press;
    /// 2. a Stake in touch with home and home tell each other;
    /// 3. a unit in touch with its own Stake takes that Stake's page, or none if that is
    ///    off the air; and one that is in touch with home alone hears which beats of its
    ///    page home has heard.
    fn join_pages(&mut self) {
        if !self.on_the_air.has_begun() {
            return;
        }
        for row in rows(self.units.len()) {
            let Some(copy) = self.on_the_air.copy(row) else {
                continue;
            };
            let Ok(stake) = self.beacons.row_of(copy.stake) else {
                continue;
            };
            let holder = self.holder_of_unit_row(row);
            let with_stake = holder == self.holder_of_beacon_row(stake.index());
            let with_home = Self::is_home(holder, self.units.seats().get(row));
            if let Some(page) = self.on_the_air.same_page(stake.index(), copy) {
                if with_stake {
                    page.used = page.used.joined(copy.used);
                }
                if with_home {
                    page.heard = page.heard.joined(copy.used);
                }
            }
        }
        for row in rows(self.beacons.len()) {
            if Self::is_home(
                self.holder_of_beacon_row(row),
                self.beacons.seats().get(row),
            ) && let Some(page) = self.on_the_air.page_mut(row)
            {
                page.used = page.used.joined(page.heard);
                page.heard = page.used;
            }
        }
        for row in rows(self.units.len()) {
            if self.lives_in(row) {
                self.hand_the_page(row);
            }
        }
    }

    /// [`World::join_pages`]' last step for the unit in `row`.
    fn hand_the_page(&mut self, row: usize) {
        let holder = self.holder_of_unit_row(row);
        let home = self.units.homes().get(row).copied();
        let home = home.and_then(|id| Some((id, self.beacons.row_of(id).ok()?.index())));
        if let Some((id, stake)) = home
            && holder == self.holder_of_beacon_row(stake)
        {
            let copy = self.on_the_air.copy_for(stake, id);
            self.on_the_air.set_copy(row, copy);
        } else if Self::is_home(holder, self.units.seats().get(row))
            && let Some(mut copy) = self.on_the_air.copy(row)
            && let Ok(stake) = self.beacons.row_of(copy.stake)
            && let Some(page) = self.on_the_air.same_page(stake.index(), copy)
        {
            copy.used = copy.used.joined(page.heard);
            self.on_the_air.set_copy(row, Some(copy));
        }
    }
}
