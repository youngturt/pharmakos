// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Listening for guns, and how what was heard moves (M8's `ears1`;
//! `docs/design/sensing.md`, section 3.6; the tables are [`crate::ears`]).
//!
//! The combat phase ends here: the tick's shots go on the noise board and on the
//! list of the holder each gun writes to, and then the machines whose tick this is
//! listen. A row moves as news does ([`super::news`]): reported at a Stake, handed
//! to a unit as it leaves one, copied by a cut, crossed by a join, read by a
//! commander that stands by, and gone with the unit or the group that held it. The
//! squares a holder's guns fired from move with its rows, so what a unit takes to
//! any Stake of its seat never makes a stranger of the guns it left with.
//!
//! **Nothing here asks who fired.** A holder leaves a noise out for what it knows
//! itself: that a gun of its own fired from that square, or that an armed enemy
//! stands there, seen this round.

use super::World;
use crate::air::{Aerial, Floor, Gain, Loudness, Patch, Rose, Sound, Square};
use crate::ears::{EarRooms, Fired, Heard, NoisesSpent, ROUND_TICKS, SoundKind, Sounding};
use crate::events::{Emission, EventKind};
use crate::knowledge::{AssetId, AssetKind};
use crate::math::fixed::Fx;
use crate::picture::{Holder, Look, NO_KEY};
use crate::reserved::Reserved;
use crate::rules::RulesTable;
use crate::sight::line::End;
use crate::tables::{BeaconId, SeatId, StructureId, StructureKind, UnitId, UnitKind};

/// The rooms of the hearing tables in a match of `seats` seats.
pub(crate) fn ear_rooms_of(rules: &RulesTable, seats: u32, beacons: u32, units: u32) -> EarRooms {
    let sensing = rules.sensing();
    EarRooms {
        seats,
        beacons,
        units,
        of_a_unit: sensing.unit_ear_room.get(),
        of_a_group: sensing.group_ear_room.get(),
        of_a_seat: sensing.seat_ear_room.get(),
        fired_memory: fired_memory_of(rules),
    }
}

/// The ticks a shot of a holder's own is remembered for: a row last heard at the end
/// of its memory may have been first heard as long before as a noise lasts.
fn fired_memory_of(rules: &RulesTable) -> u32 {
    let sensing = rules.sensing();
    sensing
        .ear_memory_ticks
        .get()
        .saturating_add(sensing.gunfire_anew_ticks.get())
        .saturating_add(ROUND_TICKS)
}

/// What a unit carries home of what it heard.
#[derive(Clone, Debug)]
pub(super) struct CarriedEars {
    rows: Reserved<Heard>,
    fired: Fired,
}

impl World {
    /// What the machines heard, and the squares that fire
    /// ([`crate::ears::EarTables`]).
    #[must_use]
    pub const fn ears(&self) -> &crate::ears::EarTables {
        &self.ears
    }

    /// How many hearings made way for want of room since the world was built or
    /// last restored. Diagnostic, as [`World::news_dropped`] is.
    #[must_use]
    pub const fn ears_dropped(&self) -> u64 {
        self.ears_dropped
    }

    /// The tick's shots are made to sound, and the machines whose tick this is
    /// listen.
    ///
    /// # Errors
    ///
    /// [`NoisesSpent`] when a noise can be given no number.
    pub(super) fn hear_the_guns(&mut self) -> Result<(), NoisesSpent> {
        self.sound_the_shots()?;
        self.listen();
        let now = self.tick.raw();
        if now.is_multiple_of(ROUND_TICKS) {
            let rows = now.saturating_sub(self.rules.sensing().ear_memory_ticks.get());
            let fired = now.saturating_sub(fired_memory_of(&self.rules));
            self.ears.forget_before(rows, fired);
        }
        Ok(())
    }

    /// Hear the tick's shots over again from `before`, the tables as they stood before
    /// the combat phase that fired them: they end as they are. For the bench, which
    /// has no other way to time hearing apart from the fight.
    ///
    /// # Errors
    ///
    /// As the combat phase.
    pub fn hear_again(&mut self, before: crate::ears::EarTables) -> Result<(), super::TickError> {
        let dropped = self.ears_dropped;
        self.ears = before;
        let heard = self.hear_the_guns();
        self.ears_dropped = dropped;
        heard.map_err(|NoisesSpent| super::TickError::NoisesSpent)
    }

    /// Put the tick's shots on the board, a square each, and on the list of each
    /// gun's holder.
    fn sound_the_shots(&mut self) -> Result<(), NoisesSpent> {
        let now = self.tick.raw();
        let shots = core::mem::take(&mut self.shots);
        let mut squares = Patch::EMPTY;
        for shot in &shots {
            // E7: cannot miss: a gun stands on the map
            let Some(square) = self.square_of(shot.at) else {
                continue;
            };
            squares = squares.joined(Patch::only(square));
            if let Some(holder) = self.holder_of_asset(shot.asset)
                && let Some((blocks, b, key)) = self.fired_of(holder)
            {
                blocks.claim(b, key);
                blocks.mark(b, square, now);
            }
        }
        self.shots = shots;
        let sensing = self.rules.sensing();
        let ends = (
            sensing.gunfire_silence_ticks.get(),
            sensing.gunfire_anew_ticks.get(),
        );
        self.ears.board.mark(squares, now, ends)
    }

    /// The square `at` is in.
    pub(crate) fn square_of(&self, at: [Fx; 3]) -> Option<Square> {
        let [x, y] = crate::targeting::column_of(at);
        self.rules
            .squares()
            .square_at(i16::try_from(x).ok()?, i16::try_from(y).ok()?)
    }

    /// The holder `asset` writes to.
    fn holder_of_asset(&self, asset: AssetId) -> Option<Holder> {
        let id = asset.index();
        match asset.tag() {
            AssetId::TAG_UNIT => {
                let row = self.units.row_of(UnitId::new(id)).ok()?;
                self.holder_of_unit_row(row.index())
            }
            AssetId::TAG_STRUCTURE => {
                let row = self.structures.row_of(StructureId::new(id)).ok()?;
                self.holder_of_structure_row(row.index())
            }
            AssetId::TAG_BEACON => {
                let row = self.beacons.row_of(BeaconId::new(id)).ok()?;
                self.holder_of_beacon_row(row.index())
            }
            _ => None,
        }
    }

    /// Where `holder`'s block is, and the key it is kept for.
    fn ear_block(&self, holder: Holder) -> Option<(usize, u32)> {
        Some(match holder {
            Holder::Seat(seat) => (usize::from(seat.raw()), u32::from(seat.raw())),
            Holder::Group(row) | Holder::Unit(row) => (row, self.block_key(holder)?),
        })
    }

    fn fired_of(&mut self, holder: Holder) -> Option<(&mut crate::ears::FiredBlocks, usize, u32)> {
        let (b, key) = self.ear_block(holder)?;
        let blocks = match holder {
            Holder::Seat(_) => &mut self.ears.fired_seats,
            Holder::Group(_) => &mut self.ears.fired_groups,
            Holder::Unit(_) => &mut self.ears.fired_units,
        };
        Some((blocks, b, key))
    }

    /// The squares `holder` knows its own guns fired from.
    fn own_fire(&self, holder: Holder) -> Fired {
        let blocks = match holder {
            Holder::Seat(_) => &self.ears.fired_seats,
            Holder::Group(_) => &self.ears.fired_groups,
            Holder::Unit(_) => &self.ears.fired_units,
        };
        self.ear_block(holder)
            .map_or(Fired::NONE, |(b, key)| blocks.of(b, key))
    }

    /// What `holder` heard, ascending by the noise's hidden number.
    #[must_use]
    pub fn heard_by(&self, holder: Holder) -> &[Heard] {
        let blocks = match holder {
            Holder::Seat(_) => &self.ears.seats,
            Holder::Group(_) => &self.ears.groups,
            Holder::Unit(_) => &self.ears.units,
        };
        self.ear_block(holder)
            .map_or(&[], |(b, key)| blocks.rows_for(b, key))
    }

    /// What a player may be told at once of what `seat` heard, for the gateway: the
    /// seat's own rows, each noise crossed with what its commander heard itself in the
    /// field, one row a noise, in the order of [`World::heard_by`]. A row any part of
    /// which a group handed the commander waits for the Push's close, and what guns of
    /// the seat's or the commander's account for is left out.
    #[must_use]
    pub fn seat_heard_with_commander(&self, seat: SeatId) -> Vec<Heard> {
        let holder = Holder::Seat(seat);
        let mut rows = self.heard_by(holder).to_vec();
        let commander = self
            .commander_of(seat)
            .and_then(|unit| self.units.row_of(unit).ok())
            .and_then(|row| self.holder_of_unit_row(row.index()))
            .filter(|theirs| matches!(theirs, Holder::Unit(_)));
        let Some(commander) = commander else {
            return rows;
        };
        for heard in self.heard_by(commander).iter().filter(|row| !row.handed) {
            match rows.binary_search_by_key(&heard.noise, |row| row.noise) {
                Ok(at) => {
                    if let Some(row) = rows.get_mut(at) {
                        let both = row.merged(*heard);
                        if !both.patch.is_empty() {
                            *row = both;
                        }
                    }
                }
                Err(at) => rows.insert(at, *heard),
            }
        }
        let own = [self.own_fire(holder), self.own_fire(commander)];
        rows.retain(|row| !own.iter().any(|fired| fired.accounts_for(row)));
        rows
    }

    /// What the holder that `beacon`'s Stake writes to heard: its seat where its group
    /// speaks for one, and otherwise the group.
    #[must_use]
    pub fn beacon_heard(&self, beacon: BeaconId) -> &[Heard] {
        self.beacons
            .row_of(beacon)
            .ok()
            .and_then(|row| self.holder_of_beacon_row(row.index()))
            .map_or(&[], |holder| self.heard_by(holder))
    }

    /// What `unit` knows was heard: its own in the field, and its Stake's group's at
    /// one, as [`World::unit_news`] reads.
    #[must_use]
    pub fn unit_heard(&self, unit: UnitId) -> &[Heard] {
        self.units
            .row_of(unit)
            .ok()
            .and_then(|row| self.holder_of_unit_row(row.index()))
            .map_or(&[], |holder| self.heard_by(holder))
    }

    /// Write `heard` to `holder`, counting what made way where `counted`.
    fn write_heard(&mut self, holder: Holder, heard: Heard, counted: bool) {
        let Some((b, key)) = self.ear_block(holder) else {
            return;
        };
        let blocks = match holder {
            Holder::Seat(_) => &mut self.ears.seats,
            Holder::Group(_) => &mut self.ears.groups,
            Holder::Unit(_) => &mut self.ears.units,
        };
        blocks.claim(b, key);
        if blocks.write(b, heard) && counted {
            self.ears_dropped = self.ears_dropped.saturating_add(1);
        }
    }

    /// The machines whose tick of the round this is, by their rows, hear every
    /// noise of the round: the Stakes, then the units.
    fn listen(&mut self) {
        let now = self.tick.raw();
        // Gunfire sounds from as high as a Sentry's gun stands, whichever gun it is,
        // so no height tells one gun from another.
        // E7: cannot miss: the rules table refuses at load a table with no Sentry
        let Some(gun) = self.rules.structure(StructureKind::Sentry) else {
            return;
        };
        let mut soundings = core::mem::take(&mut self.ears.soundings);
        soundings.clear();
        for noise in self.ears.board.rows() {
            if now.saturating_sub(noise.last) >= ROUND_TICKS {
                continue;
            }
            let (x, y) = self.rules.squares().middle(noise.square);
            if let Some(from) = crate::sight::end(self.standing_point([x, y, 0]), gun.heights.eye) {
                soundings.push(Sounding {
                    noise: *noise,
                    from,
                });
            }
        }
        if !soundings.is_empty() {
            let due = |rows: u32| {
                (now % ROUND_TICKS..rows)
                    .step_by(crate::math::index::row(ROUND_TICKS))
                    .map(crate::math::index::row)
            };
            for row in due(self.beacons.len()) {
                if let Some((holder, ear)) = self.stake_ear(row)
                    && !(0..row).any(|other| self.stands_in_for(other, holder, ear))
                {
                    self.hear(holder, ear, &soundings);
                }
            }
            for row in due(self.units.len()) {
                if let Some((holder, ear)) = self.unit_ear(row)
                    && !self.is_a_second_ear(row, holder, ear)
                {
                    self.hear(holder, ear, &soundings);
                }
            }
        }
        soundings.clear();
        self.ears.soundings = soundings;
    }

    /// Beacon row `row`'s ear and the holder it writes to: a standing Stake's that
    /// is not dark. Its sphere sees while it is dark; its set needs power.
    fn stake_ear(&self, row: usize) -> Option<(Holder, End)> {
        if !self.beacons.stands(row) || self.beacons.dormant().get(row) != Some(&false) {
            return None;
        }
        let at = self.beacons.positions().get(row).copied()?;
        let ear = crate::sight::end(at, self.rules.beacon_row().heights.eye)?;
        Some((self.holder_of_beacon_row(row)?, ear))
    }

    /// Unit row `row`'s ear and the holder it writes to: a living unit's that is not
    /// powered down, as its eyes are ([`World::unit_sensor`]).
    fn unit_ear(&self, row: usize) -> Option<(Holder, End)> {
        let sensor = self.unit_sensor(row)?;
        let ear = crate::sight::end(sensor.centre, sensor.eye)?;
        Some((self.holder_of_unit_row(row)?, ear))
    }

    /// Whether the Stake in beacon row `other` hears for `holder` in `ear`'s square.
    fn stands_in_for(&self, other: usize, holder: Holder, ear: End) -> bool {
        self.stake_ear(other)
            .is_some_and(|(theirs, at)| theirs == holder && self.share_a_square(at, ear))
    }

    fn share_a_square(&self, a: End, b: End) -> bool {
        let squares = self.rules.squares();
        squares.square_at(a.x, a.y) == squares.square_at(b.x, b.y)
    }

    /// Whether another of `holder`'s machines hears for it in the square of unit row
    /// `row`: a Stake, or the unit of the lowest id. A unit in the field is a holder
    /// of its own.
    fn is_a_second_ear(&self, row: usize, holder: Holder, ear: End) -> bool {
        if matches!(holder, Holder::Unit(_)) {
            return false;
        }
        let id = self.units.ids().get(row);
        (0..crate::math::index::row(self.beacons.len()))
            .any(|other| self.stands_in_for(other, holder, ear))
            || (0..crate::math::index::row(self.units.len())).any(|other| {
                self.units.ids().get(other) < id
                    && self.unit_ear(other).is_some_and(|(theirs, at)| {
                        theirs == holder && self.share_a_square(at, ear)
                    })
            })
    }

    /// `holder` listens at `ear` for every one of `soundings`, and keeps what it
    /// hears and cannot account for.
    fn hear(&mut self, holder: Holder, ear: End, soundings: &[Sounding]) {
        let now = self.tick.raw();
        let grid = self.rules.squares();
        let loudness = Loudness::reaching(self.rules.sensing().gunfire_reach_voxels.get());
        // Every gun is as loud as every other and every listener knows it, so what
        // is heard at all is within the reach.
        let within = loudness.reach_squared(Gain::SET, Gain::SET);
        // Each worked out when the first noise asks for it: most ears hear none.
        let mut known: Option<(Fired, Patch)> = None;
        let mut rose: Option<Rose> = None;
        for Sounding { noise, from } in soundings {
            let sound = Sound::new(
                loudness,
                (*from, Aerial::SET),
                (ear, Aerial::SET),
                Floor::QUIET,
            );
            let surface = self.land().heights;
            let Some(strength) = sound.heard(|x, y| surface.surface_at(x, y)) else {
                continue;
            };
            let (own, enemies) =
                known.get_or_insert_with(|| (self.own_fire(holder), self.armed_in_sight(holder)));
            if enemies.holds(noise.square) {
                continue;
            }
            if rose.is_none() {
                rose = Rose::of(grid, ear.x, ear.y, Some(within));
            }
            // E7: cannot miss: an ear stands on the map
            let Some(rose) = &rose else {
                return;
            };
            let heard = Heard {
                noise: noise.number,
                source: noise.square,
                made_by: SoundKind::Gunfire,
                sounds_like: SoundKind::Gunfire,
                patch: rose.patch(noise.square, strength),
                strength,
                first: noise.last,
                last: noise.last,
                told: now,
                looked: Patch::EMPTY,
                handed: false,
                announced: false,
            };
            if own.accounts_for(&heard) {
                // What it had of this noise it takes for its own too.
                self.forget_heard(holder, |row| row.noise == noise.number);
            } else {
                self.write_heard(holder, heard, true);
            }
        }
    }

    /// Drop every row of `holder`'s that `gone` names.
    fn forget_heard(&mut self, holder: Holder, gone: impl Fn(&Heard) -> bool) {
        let Some((b, key)) = self.ear_block(holder) else {
            return;
        };
        let blocks = match holder {
            Holder::Seat(_) => &mut self.ears.seats,
            Holder::Group(_) => &mut self.ears.groups,
            Holder::Unit(_) => &mut self.ears.units,
        };
        blocks.claim(b, key);
        blocks.forget(b, gone);
    }

    /// The squares where `holder` has a look of this round at something armed. Every
    /// Stake counts, as it does to a scout: nobody knows which has a core's gun.
    fn armed_in_sight(&self, holder: Holder) -> Patch {
        let now = self.tick.raw();
        let armed = |look: &Look| match AssetKind::from_id(look.kind) {
            Some(AssetKind::Beacon) => true,
            Some(AssetKind::Structure) => StructureKind::from_id(look.blueprint)
                .and_then(|kind| self.rules.structure(kind))
                .is_some_and(|row| row.weapon.is_some()),
            Some(AssetKind::Unit) => UnitKind::from_id(look.blueprint)
                .is_some_and(|kind| self.rules.unit(kind).weapon.is_some()),
            _ => false,
        };
        let mut squares = Patch::EMPTY;
        self.for_each_look(holder, |look| {
            if now.saturating_sub(look.seen) < ROUND_TICKS
                && armed(&look)
                && let Some(square) = self.square_of(look.at)
            {
                squares = squares.joined(Patch::only(square));
            }
        });
        squares
    }

    /// `holder` is told `rows`, with the squares the guns of whoever tells it fired
    /// from: those first, so neither a row it is told nor one it had is of a gun it
    /// now knows for its own.
    fn tell_ears(&mut self, holder: Holder, rows: &[Heard], fired: &Fired) {
        let now = self.tick.raw();
        self.take_in_fire(holder, fired);
        let own = self.own_fire(holder);
        for row in rows.iter().filter(|row| !own.accounts_for(row)) {
            let told = Heard {
                told: now,
                handed: false,
                announced: false,
                ..*row
            };
            self.write_heard(holder, told, true);
        }
    }

    /// `holder` learns that guns of its own fired from the squares of `fired`, and
    /// drops the rows they account for.
    fn take_in_fire(&mut self, holder: Holder, fired: &Fired) {
        if fired.is_empty() {
            return;
        }
        if let Some((blocks, b, key)) = self.fired_of(holder) {
            blocks.claim(b, key);
            blocks.take_in(b, fired);
        }
        let own = self.own_fire(holder);
        self.forget_heard(holder, |row| own.accounts_for(row));
    }

    /// What unit row `row` heard, taken off it to be told ([`World::report`]); the
    /// caller hands it back to [`World::put_carried_ears`].
    pub(super) fn take_unit_ears(&mut self, row: usize) -> CarriedEars {
        let mut rows = core::mem::take(&mut self.ears.moved);
        rows.clear();
        rows.extend_from_slice(self.heard_by(Holder::Unit(row)));
        let fired = self.own_fire(Holder::Unit(row));
        self.forget_ears(Holder::Unit(row));
        CarriedEars { rows, fired }
    }

    /// Give the buffer of [`World::take_unit_ears`] back.
    pub(super) fn put_carried_ears(&mut self, carried: CarriedEars) {
        let mut rows = carried.rows;
        rows.clear();
        self.ears.moved = rows;
    }

    /// `holder` is told what a unit carried home.
    pub(super) fn report_ears(&mut self, holder: Holder, carried: &CarriedEars) {
        self.tell_ears(holder, &carried.rows, &carried.fired);
    }

    /// `seat` is told what `holder` heard; `holder` keeps it.
    pub(super) fn tell_seat_the_ears(&mut self, seat: SeatId, holder: Holder) {
        let mut moved = core::mem::take(&mut self.ears.moved);
        moved.clear();
        moved.extend_from_slice(self.heard_by(holder));
        let fired = self.own_fire(holder);
        self.tell_ears(Holder::Seat(seat), &moved, &fired);
        moved.clear();
        self.ears.moved = moved;
    }

    /// Unit row `row`, leaving a Stake of `holder`'s, is handed what the group
    /// heard, the freshest its room holds, and where the group's guns fired from.
    pub(super) fn hand_ears(&mut self, row: usize, holder: Holder) {
        let now = self.tick.raw();
        let mut moved = core::mem::take(&mut self.ears.moved);
        moved.clear();
        moved.extend_from_slice(self.heard_by(holder));
        let fired = self.own_fire(holder);
        self.forget_ears(Holder::Unit(row));
        self.take_in_fire(Holder::Unit(row), &fired);
        for heard in &moved {
            let handed = Heard {
                told: now,
                handed: true,
                announced: false,
                ..*heard
            };
            self.write_heard(Holder::Unit(row), handed, false);
        }
        moved.clear();
        self.ears.moved = moved;
    }

    /// Empty `holder`'s blocks, keeping them for it.
    fn forget_ears(&mut self, holder: Holder) {
        // E7: rule: a row its table does not hold keeps its block for nobody
        let (b, key) = self.ear_block(holder).unwrap_or(match holder {
            Holder::Seat(seat) => (usize::from(seat.raw()), NO_KEY),
            Holder::Group(row) | Holder::Unit(row) => (row, NO_KEY),
        });
        let ears = &mut self.ears;
        let (heard, fired) = match holder {
            Holder::Seat(_) => (&mut ears.seats, &mut ears.fired_seats),
            Holder::Group(_) => (&mut ears.groups, &mut ears.fired_groups),
            Holder::Unit(_) => (&mut ears.units, &mut ears.fired_units),
        };
        heard.reset(b, key);
        fired.reset(b, key);
    }

    /// Unit row `row` is dead or freed: what it heard goes with it.
    pub(super) fn drop_unit_ears(&mut self, row: usize) {
        self.ears.units.claim(row, NO_KEY);
        self.ears.fired_units.claim(row, NO_KEY);
        self.ears.set_claim(row, None);
    }

    /// `holder` knows that the squares of `seen` have been looked at, in every row
    /// that holds them.
    pub(crate) fn looked_at(&mut self, holder: Holder, seen: Patch) {
        let Some((b, key)) = self.ear_block(holder) else {
            return;
        };
        let blocks = match holder {
            Holder::Seat(_) => &mut self.ears.seats,
            Holder::Group(_) => &mut self.ears.groups,
            Holder::Unit(_) => &mut self.ears.units,
        };
        if blocks.rows_for(b, key).is_empty() {
            return;
        }
        for row in blocks.rows_mut(b) {
            row.looked = row.looked.joined(seen.crossed(row.patch));
        }
    }

    /// `holder`'s row of `noise`.
    pub(crate) fn heard_of(&self, holder: Holder, noise: u32) -> Option<&Heard> {
        let rows = self.heard_by(holder);
        let at = rows.binary_search_by_key(&noise, |row| row.noise).ok()?;
        rows.get(at)
    }

    /// The number of the noise the scout in unit row `row` is out to look at.
    pub(crate) fn sound_claimed(&self, row: usize) -> Option<u32> {
        self.ears.claim_of(row)
    }

    /// The scout in unit row `row` is out to look at `noise`, or at none.
    pub(crate) fn claim_sound(&mut self, row: usize, noise: Option<u32>) {
        self.ears.set_claim(row, noise);
    }

    /// The scouts that no longer go to look, and those that know nothing of the noise
    /// they went for any more, let it go. At the tick's end, so a claim is always of a
    /// noise its scout knows of.
    pub(super) fn let_claims_go(&mut self) {
        for row in 0..crate::math::index::row(self.units.len()) {
            let Some(noise) = self.ears.claim_of(row) else {
                continue;
            };
            let holds = crate::survey::goes_out(self, row)
                && self
                    .holder_of_unit_row(row)
                    .is_some_and(|holder| self.heard_of(holder, noise).is_some());
            if !holds {
                self.ears.set_claim(row, None);
            }
        }
    }

    /// No Stake is in the group named by beacon row `row`.
    pub(super) fn drop_group_ears(&mut self, row: usize) {
        self.ears.groups.claim(row, NO_KEY);
        self.ears.fired_groups.claim(row, NO_KEY);
    }

    /// Gather what `source` heard for the holder `to`, packed as `key`
    /// ([`World::move_pictures`]). A seat is told now what a group of its own heard;
    /// anything else was in the new holder before, under another name.
    pub(super) fn gather_ears(&mut self, (key, to): (u32, Holder), source: Holder) {
        let now = self.tick.raw();
        let kept = to == source;
        let told_now = matches!(to, Holder::Seat(_)) && !kept;
        let fired = self.own_fire(source);
        let mut gather = core::mem::take(&mut self.ears.gather);
        for heard in self.heard_by(source) {
            gather.push((
                key,
                Heard {
                    told: if told_now { now } else { heard.told },
                    announced: kept && heard.announced,
                    ..*heard
                },
            ));
        }
        self.ears.gather = gather;
        if !fired.is_empty() {
            self.ears.gather_fired.push((key, fired));
        }
    }

    /// Rebuild `holder`, packed as `key`, from what [`World::gather_ears`] gathered.
    pub(super) fn rebuild_ears(&mut self, key: u32, holder: Holder) {
        self.forget_ears(holder);
        let gather = core::mem::take(&mut self.ears.gather);
        let gather_fired = core::mem::take(&mut self.ears.gather_fired);
        for (_, fired) in gather_fired.iter().filter(|(to, _)| *to == key) {
            self.take_in_fire(holder, fired);
        }
        let own = self.own_fire(holder);
        for (_, heard) in gather
            .iter()
            .filter(|(to, heard)| *to == key && !own.accounts_for(heard))
        {
            self.write_heard(holder, *heard, true);
        }
        self.ears.gather = gather;
        self.ears.gather_fired = gather_fired;
    }

    /// Empty what [`World::gather_ears`] gathered.
    pub(super) fn clear_gathered_ears(&mut self) {
        self.ears.gather.clear();
        self.ears.gather_fired.clear();
    }

    /// Say each patch a seat was told this tick that is tight
    /// (`sensing.ear_tight_squares`), once while its noise lasts, in the order of the patches' own bytes,
    /// which says nothing of who fired or when. Last of the tick, when all it is told
    /// has been told.
    pub(super) fn announce_the_heard(&mut self) {
        let tight = self.rules.sensing().ear_tight_squares.get();
        for seat in 0..self.seats.len() {
            let b = crate::math::index::row(seat);
            // E7: cannot miss: a match has at most 255 seats
            let Ok(raw) = u8::try_from(seat) else {
                return;
            };
            // A row dropped or made way for, and heard again, was said already.
            let ears = &mut self.ears;
            for row in ears.seats.rows_mut(b) {
                if row.patch.count() <= tight && ears.board.was_said(row.noise, raw) {
                    row.announced = true;
                }
            }
            loop {
                let next = self
                    .ears
                    .seats
                    .rows(b)
                    .iter()
                    .filter(|row| !row.announced && row.patch.count() <= tight)
                    .map(|row| row.patch)
                    .min();
                let Some(patch) = next else {
                    break;
                };
                let ears = &mut self.ears;
                for row in ears.seats.rows_mut(b) {
                    if row.patch == patch {
                        row.announced = true;
                        ears.board.say(row.noise, raw);
                    }
                }
                // E7: cannot miss: a patch holds its noise's square
                let Some(square) = patch.middle() else {
                    continue;
                };
                self.emit(
                    self.tick,
                    Emission::of(EventKind::GunfireHeard)
                        .seat(SeatId::new(raw))
                        .value(i64::from(square.raw())),
                );
            }
        }
    }
}
