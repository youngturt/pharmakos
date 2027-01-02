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
use crate::ears::{
    EarRooms, Family, Fired, Heard, NoisesSpent, QUESTIONS_A_DECISION, ROUND_TICKS, Search,
    SoundKind, Sounding, Weighing,
};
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
        voices_of_a_unit: rules.radio().unit_room.get(),
        voices_of_a_group: rules.radio().group_room.get(),
        voices_of_a_seat: rules.radio().seat_room.get(),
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

    /// Decide the Survey scouts as the programs phase does, the work reported to `meter`,
    /// which hears what of it is done for where guns were heard
    /// ([`crate::seams::Meter::looking`]). For a measurement, on a copy of the world.
    pub fn decide_scouts_again<M: crate::seams::Meter + ?Sized>(&mut self, meter: &M) {
        crate::survey::decide_scouts(self, meter);
    }

    /// Have the Survey scouts look about as the programs phase does, and let go what they
    /// hold at the tick's end. For a measurement, on a copy of the world.
    pub fn look_about_again<M: crate::seams::Meter + ?Sized>(&mut self, meter: &M) {
        crate::survey::sounds::look_about(self, meter);
        self.let_claims_go();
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
    /// which a group out of touch with the seat handed the commander waits for the
    /// Push's close, and what the seat knows its own guns for is left out.
    ///
    /// The commander has no gun, so what it knows of its own side's fire is what Stakes
    /// handed it: where a Stake was out of touch, that is news the seat waits for, and
    /// it takes no row out here.
    #[must_use]
    pub fn seat_heard_with_commander(&self, seat: SeatId) -> Vec<Heard> {
        let holder = Holder::Seat(seat);
        let mut rows = self.heard_by(holder).to_vec();
        rows.retain(|row| !row.is_a_voice());
        let commander = self
            .commander_of(seat)
            .and_then(|unit| self.units.row_of(unit).ok())
            .and_then(|row| self.holder_of_unit_row(row.index()))
            .filter(|theirs| matches!(theirs, Holder::Unit(_)));
        let Some(commander) = commander else {
            return rows;
        };
        let theirs = self.heard_by(commander).iter();
        for heard in theirs.filter(|row| !row.handed && !row.is_a_voice()) {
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
        let own = self.own_fire(holder);
        rows.retain(|row| !own.accounts_for(row));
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
    ///
    /// The noise a scout or a guard is out to look at never makes way, and what a scout is done
    /// with makes way after the rest: without either it would go home, be told the same
    /// noise there and set out again, for as long as enough others were fresher.
    pub(super) fn write_heard(&mut self, holder: Holder, heard: Heard, counted: bool) {
        let Some((b, key)) = self.ear_block(holder) else {
            return;
        };
        let scout = match holder {
            Holder::Unit(row) if crate::survey::is_survey_scout(self, row) => Some(row),
            _ => None,
        };
        let claim = match holder {
            Holder::Unit(row) => {
                let leg = self.ears.leg_of(row).filter(|leg| !leg.is_over);
                let leg = leg.map(|leg| leg.noise);
                scout.and_then(|row| self.ears.claim_of(row)).or(leg)
            }
            _ => None,
        };
        // A row it is handed is ranked by its age alone: its Stake knows that already.
        let told_it = counted;
        let stays = |row: &Heard| match row {
            row if claim == Some(row.noise) => 2,
            row if scout.is_some() && told_it && !row.looked.is_empty() => 1,
            _ => 0,
        };
        let blocks = match holder {
            Holder::Seat(_) => &mut self.ears.seats,
            Holder::Group(_) => &mut self.ears.groups,
            Holder::Unit(_) => &mut self.ears.units,
        };
        blocks.claim(b, key);
        if blocks.write(b, heard, stays) && counted {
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
    pub(super) fn stake_ear(&self, row: usize) -> Option<(Holder, End)> {
        if !self.beacons.stands(row) || self.beacons.dormant().get(row) != Some(&false) {
            return None;
        }
        let at = self.beacons.positions().get(row).copied()?;
        let ear = crate::sight::end(at, self.rules.beacon_row().heights.eye)?;
        Some((self.holder_of_beacon_row(row)?, ear))
    }

    /// Unit row `row`'s ear and the holder it writes to: a living unit's that is not
    /// powered down, as its eyes are ([`World::unit_sensor`]).
    pub(super) fn unit_ear(&self, row: usize) -> Option<(Holder, End)> {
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
    pub(super) fn forget_heard(&mut self, holder: Holder, gone: impl Fn(&Heard) -> bool) {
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
        for row in rows {
            if own.accounts_for(row) || self.is_an_own_voice(holder, row) {
                continue;
            }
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
    /// heard, the freshest its room holds and with them the noise it is out to look at,
    /// and where the group's guns fired from. Each is marked as handed where the group
    /// speaks for no seat: what a seat's own Stakes hand, the seat was told.
    pub(super) fn hand_ears(&mut self, row: usize, holder: Holder) {
        let now = self.tick.raw();
        let mut moved = core::mem::take(&mut self.ears.moved);
        moved.clear();
        moved.extend_from_slice(self.heard_by(holder));
        let fired = self.own_fire(holder);
        let out_of_touch = !matches!(holder, Holder::Seat(_));
        self.forget_ears(Holder::Unit(row));
        self.take_in_fire(Holder::Unit(row), &fired);
        for heard in &moved {
            let handed = Heard {
                told: now,
                handed: out_of_touch,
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
        self.ears.set_leg(row, None);
        self.ears.set_owing(row, false);
        self.ears.set_search(row, &Search::default());
    }

    /// Where the guard in unit row `row` was sent to look, until it is back in touch
    /// ([`crate::defend::looks`]).
    pub(crate) fn leg_of(&self, row: usize) -> Option<crate::ears::Leg> {
        self.ears.leg_of(row)
    }

    /// Where the guard `unit` is on its way to look for guns that were heard, if it is.
    #[must_use]
    pub fn guard_leg(&self, unit: UnitId) -> Option<crate::ears::Leg> {
        let leg = self.ears.leg_of(self.units.row_of(unit).ok()?.index());
        leg.filter(|leg| !leg.is_over)
    }

    /// The Stake that takes the guard `unit` to be out to look: from when it sends it
    /// until it is back in touch, whether it is on its way there or home.
    #[must_use]
    pub fn guard_is_out_for(&self, unit: UnitId) -> Option<BeaconId> {
        let leg = self.ears.leg_of(self.units.row_of(unit).ok()?.index())?;
        Some(leg.sender)
    }

    /// Every guard sent to look that is not back in touch, by its unit row, ascending.
    pub(crate) fn guards_out(&self) -> impl Iterator<Item = (usize, crate::ears::Leg)> + '_ {
        let rows = self.ears.out_to_look();
        rows.map(|(row, leg)| (crate::math::index::row(row), leg))
    }

    /// Whether `stake` has a guard out to look.
    pub(crate) fn has_a_guard_out(&self, stake: BeaconId) -> bool {
        self.ears.out_to_look().any(|(_, leg)| leg.sender == stake)
    }

    pub(crate) fn set_leg(&mut self, row: usize, leg: Option<crate::ears::Leg>) {
        self.ears.set_leg(row, leg);
    }

    /// Whether `stake` is done with `noise`: it sent a guard to look, or could not.
    #[must_use]
    pub fn is_done_with(&self, stake: BeaconId, noise: u32) -> bool {
        self.beacons
            .row_of(stake)
            .is_ok_and(|row| self.ears.is_done_with((row.index(), stake.raw()), noise))
    }

    pub(crate) fn done_with(&mut self, stake: BeaconId, noise: u32) {
        if let Ok(row) = self.beacons.row_of(stake) {
            self.ears.done_with((row.index(), stake.raw()), noise);
        }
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

    /// The scout in unit row `row` is out to look at `noise`, or at none. One that is
    /// out owes a cell from then on ([`World::owes_a_cell`]).
    pub(crate) fn claim_sound(&mut self, row: usize, noise: Option<u32>) {
        self.ears.set_claim(row, noise);
        if noise.is_some() {
            self.ears.set_owing(row, true);
        }
    }

    /// Whether the scout in unit row `row` has gone to look since it last scanned a
    /// cell.
    pub(crate) fn owes_a_cell(&self, row: usize) -> bool {
        self.ears.owes_a_cell(row)
    }

    /// The scout in unit row `row` scanned a cell. One it scans on its way to look is
    /// not the one it owes.
    pub(crate) fn scanned_a_cell(&mut self, row: usize) {
        if self.ears.claim_of(row).is_none() {
            self.ears.set_owing(row, false);
        }
    }

    /// The rows whose turn it is to ask the way to where guns were heard, one scout's
    /// question each: [`QUESTIONS_A_DECISION`] places are dealt to the seats the match
    /// began with as the look round's are ([`World::take_looks`]), by the tick alone, so
    /// no seat learns from its wait what another does; and at its place the next of a
    /// seat's scouts to wait for one asks, round and round.
    pub(crate) fn deal_walks(&mut self) {
        self.ears.granted.clear();
        let decision = self.tick.raw().checked_div(self.decision_ticks());
        // E7: cannot miss: a decision comes every tick at the most
        let Some(decision) = decision else {
            return;
        };
        let first = u64::from(decision).saturating_mul(u64::from(QUESTIONS_A_DECISION));
        for place in 0..QUESTIONS_A_DECISION {
            let turn = first
                .saturating_add(u64::from(place))
                .checked_rem(u64::from(self.seats.len()))
                .and_then(|seat| u8::try_from(seat).ok());
            // E7: rule: a world with no seats has no turns
            let Some(seat) = turn else {
                return;
            };
            let seats = self.units.seats();
            let of = |row: usize| seats.get(row) == Some(&seat);
            if let Some(row) = self.ears.take_turn(usize::from(seat), of) {
                self.ears.granted.push(row);
            }
        }
    }

    /// `holder` hears `heard`.
    #[cfg(test)]
    pub(crate) fn hear_directly(&mut self, holder: Holder, heard: Heard) {
        self.write_heard(holder, heard, true);
    }

    /// It is the turn of the scout in unit row `row`.
    #[cfg(test)]
    pub(crate) fn give_a_turn(&mut self, row: usize) {
        self.ears.granted.push(row);
    }

    /// Whether it is the turn of the scout in unit row `row` to ask the way, which it
    /// takes.
    pub(crate) fn takes_its_turn(&mut self, row: usize) -> bool {
        let before = self.ears.granted.len();
        self.ears.granted.retain(|granted| *granted != row);
        self.ears.granted.len() < before
    }

    /// Every scout was decided. One whose turn it was, and that did something else, has
    /// had it and waits no more.
    pub(crate) fn end_the_turns(&mut self) {
        while let Some(row) = self.ears.granted.pop() {
            let search = Search {
                waiting: false,
                weighing: Weighing::NONE,
                ..self.ears.search_of(row)
            };
            self.ears.set_search(row, &search);
        }
    }

    /// What the scout in unit row `row` was refused.
    pub(crate) fn search_of(&self, row: usize) -> Search {
        self.ears.search_of(row)
    }

    pub(crate) fn set_search(&mut self, row: usize, search: &Search) {
        self.ears.set_search(row, search);
    }

    /// The scouts that no longer go to look, and those that know nothing of the noise
    /// they went for any more, let it go. At the tick's end, so a claim is always of a
    /// noise its scout knows of. One that no longer goes out owes no cell either, and is
    /// refused nothing; nor is one that knows of no noise.
    ///
    /// A guard turns back that its orders no longer send, or that knows nothing of its
    /// noise any more, and is out no longer once it is back in touch
    /// ([`crate::defend::looks`]); and only a Defend Stake is done with a noise.
    pub(super) fn let_claims_go(&mut self) {
        let (beacons, defend) = (&self.beacons, &self.defend);
        self.ears.forget_the_done(|row, key| {
            beacons.ids().get(row) == Some(&key) && defend.row_of(BeaconId::new(key)).is_some()
        });
        for row in 0..crate::math::index::row(self.units.len()) {
            if let Some(leg) = self.ears.leg_of(row) {
                let holder = self.holder_of_unit_row(row);
                let goes = !leg.is_over
                    && crate::defend::looks::goes_to_look(self, row)
                    && holder.is_some_and(|holder| self.heard_of(holder, leg.noise).is_some());
                if !goes {
                    crate::defend::looks::turn_back(self, row);
                }
            }
            if self.ears.owes_a_cell(row) && !crate::survey::goes_out(self, row) {
                self.ears.set_owing(row, false);
            }
            let claim = self.ears.claim_of(row);
            if claim.is_none() && !self.ears.is_searching(row) {
                continue;
            }
            let holder = self.holder_of_unit_row(row);
            if let Some(noise) = claim {
                let holds = crate::survey::goes_out(self, row)
                    && holder.is_some_and(|holder| self.heard_of(holder, noise).is_some());
                if !holds {
                    self.ears.set_claim(row, None);
                }
            }
            if self.ears.is_searching(row) {
                self.settle_search(row, holder);
            }
        }
    }

    /// What the scout in unit row `row`, whose hearings `holder` keeps, was refused, made
    /// good at a tick's end ([`World::let_claims_go`]): nothing where it goes nowhere or
    /// has heard nothing, no square to weigh that is of no hearing any more, and nothing
    /// counted for a noise it is not out to.
    fn settle_search(&mut self, row: usize, holder: Option<Holder>) {
        // E7: rule: a unit no table holds has heard nothing
        let rows = holder.map_or(&[][..], |holder| self.heard_by(holder));
        let search = if rows.is_empty() || !crate::survey::goes_out(self, row) {
            Search::default()
        } else {
            let mut search = self.ears.search_of(row);
            if !search.weighing.is_over() {
                search.weighing = search.weighing.among(crate::ears::squares_of(rows));
            }
            if self.ears.claim_of(row).is_none() {
                search.refused.begin_anew();
            }
            search
        };
        self.ears.set_search(row, &search);
    }

    /// Forget what every scout was refused: a Push opens.
    pub(super) fn clear_searches(&mut self) {
        self.ears.clear_searches();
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
        for (_, heard) in gather.iter().filter(|(to, _)| *to == key) {
            if !own.accounts_for(heard) && !self.is_an_own_voice(holder, heard) {
                self.write_heard(holder, *heard, true);
            }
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
            let (ears, voices) = (&mut self.ears, &self.voices);
            for row in ears.seats.rows_mut(b) {
                if row.patch.count() > tight || row.announced {
                    continue;
                }
                row.announced = match row.family() {
                    Family::Guns => ears.board.was_said(row.noise, raw),
                    Family::Voices => voices.was_said(row.noise, raw),
                };
            }
            self.announce((b, raw), tight, Family::Guns);
            self.announce((b, raw), tight, Family::Voices);
        }
    }

    /// [`World::announce_the_heard`] of the seat in block `b` and of `family`.
    fn announce(&mut self, (b, seat): (usize, u8), tight: u32, family: Family) {
        let kind = match family {
            Family::Guns => EventKind::GunfireHeard,
            Family::Voices => EventKind::VoicePlaced,
        };
        let is_next =
            |row: &Heard| row.family() == family && !row.announced && row.patch.count() <= tight;
        loop {
            let rows = self.ears.seats.rows(b).iter();
            let next = rows.filter(|row| is_next(row)).map(|row| row.patch).min();
            let Some(patch) = next else {
                return;
            };
            let (ears, voices) = (&mut self.ears, &mut self.voices);
            for row in ears.seats.rows_mut(b) {
                if row.family() == family && row.patch == patch {
                    row.announced = true;
                    match family {
                        Family::Guns => ears.board.say(row.noise, seat),
                        Family::Voices => voices.say(row.noise, seat),
                    }
                }
            }
            // E7: cannot miss: a patch holds its noise's square
            let Some(square) = patch.middle() else {
                continue;
            };
            self.emit(
                self.tick,
                Emission::of(kind)
                    .seat(SeatId::new(seat))
                    .value(i64::from(square.raw())),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    //! What a scout that is out to look at a noise holds on to, and what it does where
    //! it is shut in. The rest is in `tests/survey_ears.rs`.

    use super::{Heard, Holder, SoundKind};
    use crate::air::{Patch, Square, Strength};
    use crate::seams::MandateKind;
    use crate::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitKind};
    use crate::{MatchSettings, RulesTable, Runner, World, WorldConfig};

    const NOISE: u32 = 7;

    /// The square in place `n` of `squares`, alone.
    fn the_nth(squares: &[Square], n: usize) -> Patch {
        let square = squares.get(n).copied();
        Patch::only(square.unwrap_or_else(|| panic!("a square")))
    }

    /// A Survey post midway between the cores with nowhere to scan and one scout at it,
    /// in a Push: the post, the scout's row and the squares off in the field, by how
    /// far they are.
    fn a_post() -> (Runner, BeaconId, usize, Vec<Square>) {
        let seat = SeatId::new(0);
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        let mut world = World::new(&WorldConfig {
            match_seed: 0x00F1_2E00_C0DE_0001,
            seats: 2,
            rules: RulesTable::load(&path).unwrap_or_else(|error| panic!("{error}")),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![600_000],
                round_limit: 1,
                first_round: None,
            },
        })
        .unwrap_or_else(|error| panic!("a world: {error}"));
        let cores = [seat, SeatId::new(1)].map(|seat| {
            let core = crate::power::core_of(&world, seat);
            let at = core.and_then(|core| crate::defend::live_beacon_at(&world, core));
            let [x, y, _] = at.unwrap_or_else(|| panic!("a core"));
            [x.floor_voxels(), y.floor_voxels()]
        });
        let [[ax, ay], [bx, by]] = cores;
        let [x, y] = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        let at = world.standing_point([x, y, 0]);
        let post = world
            .place_beacon_directly(seat, at, MandateKind::Survey, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        world.set_scouts(post, 0);
        let scout = world
            .field_unit(seat, post, UnitKind::Scout, at)
            .unwrap_or_else(|| panic!("a scout"));
        let row = world.units().row_of(scout);
        let row = row.unwrap_or_else(|error| panic!("{error:?}")).index();
        let off = |square: Square, [x, y]: [i32; 2]| {
            let (sx, sy) = world.rules().squares().middle(square);
            (sx - x) * (sx - x) + (sy - y) * (sy - y)
        };
        let mut squares: Vec<Square> = Square::all()
            .filter(|square| {
                let (sx, sy) = world.rules().squares().middle(*square);
                let node = world.surface().node_of(sx, sy);
                node.is_some_and(|node| world.surface().walkable(node))
                    && cores.iter().all(|core| off(*square, *core) > 48 * 48)
                    && off(*square, [x, y]) > 32 * 32
            })
            .collect();
        // item 62: ends in the square's own number
        squares.sort_unstable_by_key(|square| (off(*square, [x, y]), square.raw()));
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true));
        for _ in 0..100 {
            a_tick(&mut runner);
        }
        (runner, post, row, squares)
    }

    fn a_tick(runner: &mut Runner) {
        let ran = runner.step().unwrap_or_else(|error| panic!("{error}"));
        assert!(ran.is_some(), "still in the Push");
        runner.clear_events();
    }

    /// `noise` as heard from `patch`, last `ago` ticks ago.
    fn heard(world: &World, noise: u32, patch: Patch, ago: u32) -> Heard {
        let last = world.tick().raw() - ago;
        Heard {
            noise,
            source: patch.squares().next().unwrap_or(Square::FIRST),
            made_by: SoundKind::Gunfire,
            sounds_like: SoundKind::Gunfire,
            patch,
            strength: Strength::Clear,
            first: last,
            last,
            told: last,
            looked: Patch::EMPTY,
            handed: false,
            announced: false,
        }
    }

    fn group_of(world: &World, post: BeaconId) -> Holder {
        let row = world.beacons().row_of(post);
        let row = row.unwrap_or_else(|error| panic!("{error:?}")).index();
        world
            .holder_of_beacon_row(row)
            .unwrap_or_else(|| panic!("it stands"))
    }

    /// When the fresher noises are heard.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum When {
        /// By its Stake's group, before it sets out.
        Before,
        /// By the scout, on its way there.
        OnTheWay,
        /// By the scout, once it has looked.
        AfterTheLook,
    }

    /// However many fresher noises fill its ears, a scout keeps the one it went for
    /// until it has looked, and what it looked at until it has told: it sets out once.
    #[test]
    fn a_scout_keeps_the_noise_it_went_for() {
        for many in [16, 40] {
            for when in [When::Before, When::OnTheWay, When::AfterTheLook] {
                let (mut runner, post, row, squares) = a_post();
                let there = the_nth(&squares, 30);
                let tight = runner.world().rules().sensing().ear_tight_squares.get();
                // Too much ground for a scout to be sent to.
                let broad = squares
                    .iter()
                    .rev()
                    .take(20)
                    .fold(Patch::EMPTY, |all, one| all.joined(Patch::only(*one)));
                assert!(broad.count() > tight);
                let fill = |world: &mut World, holder: Holder| {
                    for noise in 1_000..1_000 + many {
                        let fresh = heard(world, noise, broad, 0);
                        world.write_heard(holder, fresh, true);
                    }
                };
                let world = runner.world_mut();
                let group = group_of(world, post);
                let old = heard(world, NOISE, there, 60);
                world.write_heard(group, old, true);
                if when == When::Before {
                    fill(world, group);
                }
                let (mut set_out, mut was_out, mut told) = (0, false, false);
                let mut filled = when == When::Before;
                for _ in 0..3_000 {
                    a_tick(&mut runner);
                    let world = runner.world_mut();
                    let out = world.sound_claimed(row).is_some();
                    set_out += u32::from(out && !was_out);
                    was_out = out;
                    let own = world.heard_of(Holder::Unit(row), NOISE).copied();
                    let due = own.is_some_and(|own| match when {
                        When::Before => false,
                        When::OnTheWay => out,
                        When::AfterTheLook => own.unlooked().is_empty(),
                    });
                    if due && !filled {
                        filled = true;
                        fill(world, Holder::Unit(row));
                        let room = world.rules().sensing().unit_ear_room.get();
                        let held = world.heard_by(Holder::Unit(row)).len();
                        assert_eq!(held, crate::math::index::row(room), "its ears are full");
                        assert!(world.heard_of(Holder::Unit(row), NOISE).is_some());
                    }
                    told |= world
                        .heard_of(group, NOISE)
                        .is_some_and(|known| known.unlooked().is_empty());
                }
                assert!(filled, "{when:?}");
                assert_eq!((set_out, told), (1, true), "{many}, {when:?}");
            }
        }
    }

    /// A scout held up on its leg, its order as it was, lets go of the noise while it
    /// could still walk there and home before the Lull.
    #[test]
    fn a_scout_held_up_on_its_leg_turns_home_in_time() {
        let (mut runner, post, row, squares) = a_post();
        while crate::survey::ticks_left(runner.world()) > 4_000 {
            a_tick(&mut runner);
        }
        let there = the_nth(&squares, 30);
        let world = runner.world_mut();
        let group = group_of(world, post);
        let noise = heard(world, NOISE, there, 0);
        world.write_heard(group, noise, true);
        while runner.world().sound_claimed(row).is_none()
            || !matches!(
                runner.world().holder_of_unit_row(row),
                Some(Holder::Unit(_))
            )
        {
            assert!(crate::survey::ticks_left(runner.world()) > 3_000, "it goes");
            a_tick(&mut runner);
        }
        let units = runner.world().units();
        let held = units.positions().get(row).copied();
        let to = units.destinations().get(row).copied();
        let (held, to) = held.zip(to).unwrap_or_else(|| panic!("the scout"));
        while runner.world().sound_claimed(row).is_some() {
            if let Some(at) = runner.world_mut().units_mut().positions_mut().get_mut(row) {
                *at = held;
            }
            a_tick(&mut runner);
        }
        let world = runner.world();
        let home = world.home_place(row).unwrap_or_else(|| panic!("a home"));
        let trip = crate::survey::bound_ticks(world, held, to)
            + crate::survey::bound_ticks(world, to, home);
        let left = i64::from(crate::survey::ticks_left(world));
        assert!(held != home && to != home, "it was on its way");
        assert!(left < 2_900, "it did not turn at once: {left}");
        assert!(left >= trip, "{left} ticks for {trip}");
    }

    /// A scout that is shut in on its way to look is done with that patch: it does not
    /// set out for it again.
    #[test]
    fn a_scout_shut_in_on_its_way_gives_the_patch_up() {
        let (mut runner, post, row, squares) = a_post();
        let there = the_nth(&squares, 30).joined(the_nth(&squares, 31));
        let world = runner.world_mut();
        let group = group_of(world, post);
        let new = heard(world, NOISE, there, 0);
        world.write_heard(group, new, true);
        while runner.world().holder_of_unit_row(row) != Some(Holder::Unit(row)) {
            a_tick(&mut runner);
        }
        let world = runner.world_mut();
        assert_eq!(world.sound_claimed(row), Some(NOISE), "it is out");
        let its = world.heard_of(Holder::Unit(row), NOISE);
        assert_eq!(
            its.map(Heard::unlooked),
            Some(there),
            "and has seen nothing"
        );
        let unit = u32::try_from(row).unwrap_or_else(|error| panic!("{error}"));
        world.router.seal(unit);
        let now = world.tick.raw();
        world.ways.shut_in(unit, now);
        let decision = world.decision_ticks();
        for _ in 0..decision {
            a_tick(&mut runner);
        }
        let world = runner.world();
        assert_eq!(world.sound_claimed(row), None);
        let its = world.heard_of(Holder::Unit(row), NOISE);
        assert_eq!(its.map(Heard::unlooked), Some(Patch::EMPTY), "all of it");
    }

    /// A cell a scout comes by on its way to look is not the one it owes; one it scans
    /// once it is out to nothing is. And one that turns back to be mended owes none, and
    /// its save is one that restores.
    #[test]
    fn a_scout_owes_a_cell_until_it_scans_one_of_its_own() {
        let (mut runner, post, row, squares) = a_post();
        let world = runner.world_mut();
        let group = group_of(world, post);
        let noise = heard(world, NOISE, the_nth(&squares, 30), 0);
        world.write_heard(group, noise, true);
        world.claim_sound(row, Some(NOISE));
        world.scanned_a_cell(row);
        assert!(world.owes_a_cell(row), "on its way");
        world.claim_sound(row, None);
        assert!(world.owes_a_cell(row), "it let the noise go");
        let mut paid = world.clone();
        paid.scanned_a_cell(row);
        assert!(!paid.owes_a_cell(row));
        world.let_claims_go();
        assert!(world.owes_a_cell(row), "a tick changes nothing");
        if let Some(to) = world.units_mut().retreats_mut().get_mut(row) {
            *to = post;
        }
        world.claim_sound(row, Some(NOISE));
        world.let_claims_go();
        assert!(!world.owes_a_cell(row) && world.sound_claimed(row).is_none());
        let save = crate::snapshot::Snapshot::capture(world);
        let mut save = save.unwrap_or_else(|error| panic!("a save: {error}"));
        // The noise was written past the board that numbers them.
        save.ears.next = 100;
        let (mut other, ..) = a_post();
        other
            .restore(&save)
            .unwrap_or_else(|error| panic!("it restores: {error}"));
        assert!(!other.world().owes_a_cell(row));
    }

    /// A turn is had once, whatever the scout did in it.
    #[test]
    fn a_turn_a_scout_does_not_take_is_gone() {
        let (mut runner, _, row, squares) = a_post();
        let world = runner.world_mut();
        let waits = crate::ears::Search {
            waiting: true,
            weighing: crate::ears::Weighing {
                best: None,
                left: the_nth(&squares, 3),
                back: None,
            },
            ..crate::ears::Search::default()
        };
        world.set_search(row, &waits);
        while world.ears.granted.is_empty() {
            world.tick = world.tick.next().unwrap_or_else(|| panic!("a tick"));
            world.deal_walks();
        }
        world.end_the_turns();
        assert_eq!(world.search_of(row), crate::ears::Search::default());
    }

    /// Of two out to one noise the one in the lower row of the table goes on, though a
    /// row that was used again holds the younger of the two.
    #[test]
    fn the_lower_row_goes_on_whichever_is_the_older() {
        let (mut runner, post, row, squares) = a_post();
        let seat = SeatId::new(0);
        let there = the_nth(&squares, 30);
        let world = runner.world_mut();
        let at = world.home_place(row).unwrap_or_else(|| panic!("a home"));
        let field = |world: &mut World| {
            let unit = world.field_unit(seat, post, UnitKind::Scout, at);
            let unit = unit.unwrap_or_else(|| panic!("a scout"));
            let row = world.units().row_of(unit);
            row.unwrap_or_else(|error| panic!("{error:?}")).index()
        };
        let older = field(world);
        if let Some(hp) = world.units_mut().hit_points_mut().get_mut(row) {
            *hp = crate::math::quantity::Hp::new(0);
        }
        while runner.world().units().frees().get(row) == Some(&false) {
            a_tick(&mut runner);
        }
        let world = runner.world_mut();
        assert_eq!(field(world), row, "its row is used again");
        assert!(row < older);
        // Until both stand where their group tells them.
        let group = group_of(runner.world(), post);
        while [row, older].map(|row| runner.world().holder_of_unit_row(row)) != [Some(group); 2] {
            a_tick(&mut runner);
        }
        let world = runner.world_mut();
        let group = group_of(world, post);
        let noise = heard(world, NOISE, there, 0);
        world.write_heard(group, noise, true);
        let to = there.squares().next().map(|square| {
            let (x, y) = world.rules().squares().middle(square);
            world.standing_point([x, y, 0])
        });
        for scout in [row, older] {
            world.claim_sound(scout, Some(NOISE));
            let unit = u32::try_from(scout).unwrap_or_else(|error| panic!("{error}"));
            world.send_unit(unit, to.unwrap_or_else(|| panic!("a place")));
        }
        for _ in 0..runner.world().decision_ticks() {
            a_tick(&mut runner);
        }
        let out = [row, older].map(|row| runner.world().sound_claimed(row));
        assert_eq!(out, [Some(NOISE), None]);
    }
}
