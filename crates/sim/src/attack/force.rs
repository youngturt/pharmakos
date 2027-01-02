// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A force that goes on after its Stake fell or took another writ (M8's `orders2`;
//! `docs/design/sensing.md`, section 3.4).
//!
//! A raid is held by its Stake's Attack row while the Stake holds the writ. When
//! that ends, the raiders that do not hear of it become a **force of their own**
//! ([`Force`], opened by [`sever`]): the raid as it stood, with what they left with
//! as its orders, their avoid areas ([`AttackTable::left`]) and the place of their
//! Stake. The rest of the raid's code reads such a force as it reads a Stake's, by
//! its [`Party`].
//!
//! A raider leaves its force when it hears ([`hears`]), and is a Stake's again. A
//! record stands while one raider of it lives and has not heard, and no longer: the
//! last to leave or to fall takes it away on that tick.
//!
//! What walks home walks to where its Stake stood. Once one of the force sees that
//! place with no Stake there, the force turns to the Stake of its seat's that it
//! walks to soonest ([`turn_to_the_next`]).

use super::{
    AttackColumns, AttackRow, AttackTable, BeaconId, ChargeState, ColumnBox, Ended, Fx, Holder,
    MandateKind, NEVER, NO_CARRIER, Orders, Phase, Post, Reserved, Roe, SeatId, Target, World,
    advance, carrier_of, common_of, drop_breach, encode_row, encode_settings, end, force_of,
    lead_of, position_of, post_of, raiders_of, span_of, stands_on_the_map, table_len, widen,
};
use crate::seams::Meter;

/// No force: the raiders of a row are its Stake's ([`AttackRow::force`]).
pub const NO_FORCE: u32 = NO_CARRIER;

/// Whose a unit is: a Stake's, a force's that goes by a record of its own, or a
/// record's of the orders it left with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Party {
    /// The units of a Stake that go by its writ.
    Stake(BeaconId),
    /// The force of this key ([`Force::key`]).
    Force(u32),
    /// The units on the record of this key ([`crate::kept::Kept::key`]), none of
    /// which raids.
    Kept(u32),
}

/// A force out by a record of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Force {
    /// The raid as it stands: the row its Stake held, with what it left with as its
    /// orders and its settings, and nothing in it for mortars to shell. What it
    /// believes ([`AttackRow::believed`], [`AttackRow::believed_aim`]) is what the
    /// group of the Stake that sent it last heard of it.
    pub row: AttackRow,
    /// Whose it is.
    pub seat: SeatId,
    /// The Stake it walks home to: the one that sent it, and another once it has
    /// seen that gone.
    pub bound: BeaconId,
    /// Where that Stake stands, or stood.
    pub place: [Fx; 3],
}

impl Force {
    /// What names it while it is out: the lowest number no other force out has.
    #[must_use]
    pub const fn key(&self) -> u32 {
        self.row.force
    }
}

impl AttackTable {
    /// The tag of the block of the forces out by a record of their own, after
    /// [`AttackTable::UNHEARD_HASH_TAG`], which hashes nothing while there is none.
    pub const FORCE_HASH_TAG: u8 = 59;
    /// The tag of the block of the Stakes that wait for a force they sent under an
    /// earlier writ ([`AttackRow::waits`]), which hashes nothing while none does.
    pub const WAITS_HASH_TAG: u8 = 60;
    /// The tag of the block of what is believed of the forces out by a record of their
    /// own, after [`AttackTable::AIM_HASH_TAG`], which hashes nothing while each is as
    /// it is believed to be.
    pub const FORCE_BELIEF_HASH_TAG: u8 = 77;

    /// The forces out by a record of their own, in ascending key.
    #[must_use]
    pub fn forces(&self) -> &[Force] {
        &self.forces
    }

    /// Who is in one: `(raider, force)`, in ascending unit id, the raider's raw
    /// value and its force's key.
    #[must_use]
    pub fn members(&self) -> &[(u32, u32)] {
        &self.members
    }

    /// The avoid areas those forces left with, `(force, area)`, grouped by force in
    /// ascending key and in list order within a group.
    #[must_use]
    pub fn left(&self) -> &[(u32, ColumnBox)] {
        &self.left
    }

    /// The lowest number that names no force.
    fn free_key(&self) -> u32 {
        // Ascending, so the first that is not its own place leaves a gap there.
        (0..NO_FORCE)
            .zip(&self.forces)
            .find(|(free, force)| *free != force.key())
            .map_or(table_len(self.forces.len()), |(free, _)| free)
    }

    /// The charge `charge` went off: the breach it was planted for holds it no
    /// longer, be the raid its Stake's or one that goes on without it.
    pub(super) fn spend(&mut self, charge: &super::Charge) {
        let stakes = self.rows.iter_mut();
        let raids = stakes.chain(self.forces.iter_mut().map(|force| &mut force.row));
        for row in raids.filter(|row| row.beacon == charge.beacon) {
            if let Some(breach) = row.breach.as_mut()
                && breach.charge == ChargeState::Planted
                && charge.centre == [breach.wall[0], breach.wall[1], breach.footing]
            {
                breach.charge = ChargeState::None;
            }
        }
    }

    fn at_key(&self, key: u32) -> Result<usize, usize> {
        self.forces.binary_search_by_key(&key, Force::key)
    }

    /// The force of `key`.
    #[must_use]
    pub fn force(&self, key: u32) -> Option<&Force> {
        self.at_key(key).ok().and_then(|at| self.forces.get(at))
    }

    pub(super) fn force_mut(&mut self, key: u32) -> Option<&mut Force> {
        let at = self.at_key(key).ok()?;
        self.forces.get_mut(at)
    }

    /// The force the unit of raw id `unit` is in.
    #[must_use]
    pub fn force_of(&self, unit: u32) -> Option<u32> {
        let at = self
            .members
            .binary_search_by_key(&unit, |(unit, _)| *unit)
            .ok()?;
        self.members.get(at).map(|(_, key)| *key)
    }

    /// The raid of `party`.
    #[must_use]
    pub fn raid_of(&self, party: Party) -> Option<&AttackRow> {
        match party {
            Party::Stake(beacon) => self.row_of(beacon),
            Party::Force(key) => self.force(key).map(|force| &force.row),
            Party::Kept(_) => None,
        }
    }

    /// The raid of `party`, to write.
    pub(super) fn raid_mut(&mut self, party: Party) -> Option<&mut AttackRow> {
        match party {
            Party::Stake(beacon) => self.row_mut(beacon),
            Party::Force(key) => self.force_mut(key).map(|force| &mut force.row),
            Party::Kept(_) => None,
        }
    }

    /// The Stake that sent `party` on its raid, standing or not; `None` for one that
    /// is on none.
    #[must_use]
    pub fn sender_of(&self, party: Party) -> Option<BeaconId> {
        match party {
            Party::Stake(beacon) => Some(beacon),
            Party::Force(key) => self.force(key).map(|force| force.row.beacon),
            Party::Kept(_) => None,
        }
    }

    /// How many avoid areas the forces of `seat` left with.
    pub(crate) fn areas_left(&self, seat: SeatId) -> usize {
        self.left
            .iter()
            .filter(|(key, _)| self.force(*key).is_some_and(|force| force.seat == seat))
            .count()
    }

    /// Where the areas the force of `key` left with are in [`AttackTable::left`].
    pub(super) fn left_span(&self, key: u32) -> core::ops::Range<usize> {
        let start = self.left.partition_point(|(by, _)| *by < key);
        let end = self.left.partition_point(|(by, _)| *by <= key);
        start..end
    }

    /// Room for `units` raiders out by records, as many records, since each has one,
    /// and `areas` avoid areas they left with, whatever the table holds now.
    pub(super) fn reserve_forces(&mut self, units: usize, areas: usize) {
        self.forces.reserve_total(units);
        self.members.reserve_total(units);
        self.left.reserve_total(areas);
    }

    fn has_members(&self, key: u32) -> bool {
        self.members.iter().any(|(_, of)| *of == key)
    }

    /// The raider `unit` joins the force of `key`.
    fn join(&mut self, unit: u32, key: u32) {
        if let Err(at) = self.members.binary_search_by_key(&unit, |(unit, _)| *unit) {
            self.members.insert(at, (unit, key));
        }
    }

    /// The raider `unit` is in no force.
    fn part(&mut self, unit: u32) {
        self.members.retain(|(held, _)| *held != unit);
    }

    /// The force of `key` is no more.
    fn dissolve(&mut self, key: u32) {
        self.forces.retain(|force| force.key() != key);
        self.members.retain(|(_, of)| *of != key);
        self.left.retain(|(by, _)| *by != key);
    }

    /// Every force of `seat` is no more: the seat is out.
    pub(crate) fn dissolve_all_of(&mut self, seat: SeatId) {
        while let Some(key) = self
            .forces
            .iter()
            .find(|force| force.seat == seat)
            .map(Force::key)
        {
            self.dissolve(key);
        }
    }

    /// Give `beacon` a fresh row for a writ taken anew: it waits for the raiders it
    /// sent under the last one ([`AttackRow::waits`]).
    /// What it reads is reported to `meter`.
    pub(crate) fn open_anew(&mut self, beacon: BeaconId, meter: &dyn Meter) {
        meter.rows(self.forces.len());
        meter.rows(self.unheard.len());
        self.open(beacon);
        let waits = self.sent_before(beacon);
        if let Some(row) = self.row_mut(beacon) {
            row.waits = waits;
        }
    }

    /// Whether `beacon` sent raiders under an earlier writ that are out, or whose
    /// fall it has not heard of: what a new Attack writ waits for.
    fn sent_before(&self, beacon: BeaconId) -> bool {
        self.forces.iter().any(|force| force.row.beacon == beacon)
            || self.unheard.iter().any(|(by, _)| *by == beacon)
    }

    /// [`AttackTable::FORCE_BELIEF_HASH_TAG`]'s block, where a force is not as it is
    /// believed to be.
    pub(super) fn encode_force_beliefs(&self, enc: &mut crate::encoding::Enc) {
        let apart = || {
            let forces = self.forces.iter();
            forces.filter(|force| force.row.is_out_of_date() || force.row.aims_apart())
        };
        if apart().next().is_none() {
            return;
        }
        enc.u8(Self::FORCE_BELIEF_HASH_TAG);
        enc.len(table_len(apart().count()));
        for force in apart() {
            enc.u32(force.key());
            enc.u8(force.row.believed.id());
            for axis in force.row.believed_aim {
                enc.i32(axis.raw());
            }
        }
    }

    /// [`AttackTable::FORCE_HASH_TAG`]'s block, where a force is out, and
    /// [`AttackTable::WAITS_HASH_TAG`]'s, where a Stake waits for one.
    pub(super) fn encode_forces(&self, enc: &mut crate::encoding::Enc) {
        if !self.forces.is_empty() {
            enc.u8(Self::FORCE_HASH_TAG);
            enc.len(table_len(self.forces.len()));
            for force in &self.forces {
                enc.u32(force.key());
                enc.u8(force.seat.raw());
                enc.u32(force.bound.raw());
                for axis in force.place {
                    enc.i32(axis.raw());
                }
                encode_row(enc, &force.row);
                enc.u32(force.row.refused_at);
                if let Some(orders) = &force.row.orders {
                    encode_settings(enc, &orders.settings);
                    enc.u8(orders.roe);
                    enc.u8(orders.retreat_hp_pct);
                }
            }
            enc.len(table_len(self.members.len()));
            for (unit, key) in &self.members {
                enc.u32(*unit);
                enc.u32(*key);
            }
            enc.len(table_len(self.left.len()));
            for (key, area) in &self.left {
                enc.u32(*key);
                for axis in area.min_column().into_iter().chain(area.max_column()) {
                    enc.i32(i32::from(axis));
                }
            }
        }
        let waits = || self.rows.iter().filter(|row| row.waits);
        if waits().next().is_some() {
            enc.u8(Self::WAITS_HASH_TAG);
            enc.len(table_len(waits().count()));
            for row in waits() {
                enc.u32(row.beacon.raw());
            }
        }
    }
}

/// Whether what the Stake that sent the raid `row` is told now reaches its raider
/// in unit row `unit`: it stands at a Stake of that Stake's group, or, while the
/// force gathers, at its staging point, where its Stake gives it the word to launch
/// too.
pub(super) fn hears(world: &World, row: &AttackRow, picture: Holder, unit: u32) -> bool {
    world.unit_in_touch(crate::math::index::row(unit), picture) || is_staged(world, row, unit)
}

/// Whether the raider in unit row `unit` stands at the staging point its force
/// gathers at.
fn is_staged(world: &World, row: &AttackRow, unit: u32) -> bool {
    let staging = row
        .force_settings()
        .staging
        .filter(|_| row.phase == Phase::Gathering)
        .map(|at| world.standing_point(widen(at)));
    staging.is_some_and(|staging| {
        position_of(world, unit)
            .is_some_and(|here| crate::programs::within(here, staging, world.arrive_radius()))
    })
}

/// Whether the raider in unit row `unit` of `force` hears that its Stake has another
/// writ, or has fallen. Of a fall it hears, on its raid, from a Stake that speaks for
/// its seat, which knows what it lost; and with its raid done, at any Stake of its
/// seat, where it stays.
fn has_heard(world: &World, force: &Force, unit: u32) -> bool {
    if let Some(picture) = picture_of(world, force.row.beacon) {
        return hears(world, &force.row, picture, unit);
    }
    let row = crate::math::index::row(unit);
    match world.stake_stood_at(row) {
        None => false,
        Some(stake) => {
            force.row.phase != Phase::Launched
                || world.picture_of_beacon(stake) == Some(Holder::Seat(force.seat))
        }
    }
}

/// The picture the Stake `beacon` goes by, while it stands.
fn picture_of(world: &World, beacon: BeaconId) -> Option<Holder> {
    crate::defend::live_beacon_at(world, beacon)?;
    world.picture_of_beacon(beacon)
}

/// The unit id of unit row `unit`.
fn id_of(world: &World, unit: u32) -> Option<u32> {
    let ids = world.units().ids();
    ids.get(crate::math::index::row(unit)).copied()
}

/// The Attack writ of the Stake `beacon` ends, because it falls or is given another:
/// each raider of it that does not hear goes on in a force of its own, by what it
/// left with ([`Force`]). Called before anything of the writ is written over, and,
/// where the Stake `falls`, before those at it leave it. A Stake that falls gives no
/// word at a staging point. What it reads of the avoid areas is reported to `meter`.
///
/// A charge in the hands of a raider that hears is announced lost: the breach it was
/// bought for ends with the writ.
pub(crate) fn sever(world: &mut World, beacon: BeaconId, falls: bool, meter: &dyn Meter) {
    let (Some(mut row), Some(common), Some(say), Some(picture)) = (
        world.attack().row_of(beacon).copied(),
        common_of(world, beacon),
        super::say_of(world, beacon),
        world.picture_of_beacon(beacon),
    ) else {
        return;
    };
    let place = world.beacons().row_of(beacon).ok().and_then(|at| {
        let place = world.beacons().positions().get(at.index());
        place.copied()
    });
    let Some(place) = place else {
        return;
    };
    let seat = world.seat_of_beacon(beacon);
    let as_it_stood = row;
    let told = |world: &World, unit: u32| {
        if falls {
            world.unit_in_touch(crate::math::index::row(unit), picture)
        } else {
            hears(world, &as_it_stood, picture, unit)
        }
    };
    let carrier = carrier_of(world, &row);
    if row.charge_is(ChargeState::Loaded) && carrier.is_none_or(|unit| told(world, unit)) {
        drop_breach(world, &mut row, seat);
    }
    let party = Party::Stake(beacon);
    if raiders_of(world, party).all(|unit| told(world, unit)) {
        return;
    }
    let key = world.attack().free_key();
    let heard = raiders_of(world, party)
        .filter(|unit| told(world, *unit))
        .count();
    let heard = table_len(heard);
    for unit in crate::ids::Row::all().take(world.units().ids().len()) {
        let unit = unit.raw();
        if world.raids_for(crate::math::index::row(unit), party)
            && !told(world, unit)
            && let Some(id) = id_of(world, unit)
        {
            world.attack_mut().join(id, key);
        }
    }
    let orders = row.orders.unwrap_or(Orders {
        settings: row.settings,
        roe: common.roe,
        retreat_hp_pct: common.retreat_hp_pct,
        say,
    });
    let own = row.orders.is_some();
    row.force = key;
    left_alive(world, &mut row, heard);
    // A charge asked for and not yet bought is never bought for a force in the field.
    if row.charge_is(ChargeState::Wanted) {
        row.breach = None;
    }
    let force = Force {
        row: AttackRow {
            settings: orders.settings,
            orders: Some(orders),
            shelling: None,
            refused_at: NEVER,
            waits: false,
            force: key,
            ..row
        },
        seat,
        bound: beacon,
        place,
    };
    world.attack_mut().set_out(force, own, meter);
}

impl AttackTable {
    /// File `force`, with the avoid areas its Stake's row goes by: the ones kept for
    /// it where it has orders of its `own`, and otherwise the Stake's.
    fn set_out(&mut self, force: Force, own: bool, meter: &dyn Meter) {
        let key = force.key();
        if let Err(at) = self.at_key(key) {
            self.forces.insert(at, force);
        }
        let areas = if own { &self.kept } else { &self.avoid };
        meter.rows(areas.len());
        let mut at = self.left_span(key).end;
        let first = at;
        if let Some(areas) = areas.get(span_of(areas, force.row.beacon)) {
            for (_, area) in areas {
                self.left.insert(at, (key, *area));
                at = at.saturating_add(1);
            }
        }
        meter.rows(at.saturating_sub(first));
    }
}

/// How many avoid areas a force of `beacon` would leave with if its writ ended now
/// ([`sever`]). One unit to `meter` an area it reads.
pub(crate) fn areas_to_leave_with(world: &World, beacon: BeaconId, meter: &dyn Meter) -> usize {
    let attack = world.attack();
    let (Some(row), Some(picture)) = (attack.row_of(beacon), world.picture_of_beacon(beacon))
    else {
        return 0;
    };
    if raiders_of(world, Party::Stake(beacon)).all(|unit| hears(world, row, picture, unit)) {
        return 0;
    }
    let areas = if row.orders.is_some() {
        attack.kept()
    } else {
        attack.avoid()
    };
    meter.rows(areas.len());
    span_of(areas, beacon).len()
}

/// Bring every force that is out by a record of its own up to date, after the
/// Stakes' ([`super::update`]): who has heard leaves it, and it goes on.
pub(super) fn update(world: &mut World) {
    let mut index: usize = 0;
    while let Some(held) = world.attack().forces().get(index).copied() {
        let mut force = held;
        let key = force.key();
        let party = Party::Force(key);
        let picture = post_of_a_force(world, key).map(|post| post.picture);
        for unit in crate::ids::Row::all().take(world.units().ids().len()) {
            let unit = unit.raw();
            if world.raids_for(crate::math::index::row(unit), party)
                && has_heard(world, &force, unit)
            {
                // It tells the group that sent it, where it stands at one of its
                // Stakes, how the raid goes.
                let row = crate::math::index::row(unit);
                if picture.is_some_and(|picture| world.unit_in_touch(row, picture)) {
                    force.row.hear();
                }
                leave(world, &mut force, unit);
            }
        }
        ask_at_home(world, &mut force);
        if !world.attack().has_members(key) {
            world.attack_mut().dissolve(key);
            continue;
        }
        index = index.saturating_add(1);
        if let Some(post) = post_of(world, &force.row) {
            force.row = advance(world, force.row, &post);
            force.row.settle_the_aim();
            turn_to_the_next(world, &mut force);
        }
        if let Some(slot) = world.attack_mut().force_mut(key) {
            *slot = force;
        }
    }
}

/// The raider in unit row `unit` has heard, and is a Stake's: the one that sent it,
/// or, where that fell, the one it stands at.
fn leave(world: &mut World, force: &mut Force, unit: u32) {
    if carrier_of(world, &force.row) == Some(unit) {
        drop_breach(world, &mut force.row, force.seat);
    }
    let Some(id) = id_of(world, unit) else {
        return;
    };
    world.attack_mut().part(id);
    left_alive(world, &mut force.row, 1);
    if picture_of(world, force.row.beacon).is_none() {
        world.home_where_it_stands(crate::math::index::row(unit));
    }
}

/// `heard` living raiders of the force of `row` are a Stake's again: nobody fell, so
/// its retreat threshold is asked of the ones it goes on with
/// ([`AttackRow::launch_force`]).
fn left_alive(world: &World, row: &mut AttackRow, heard: u32) {
    let goes_on = force_of(world, row.party());
    row.launch_force = row.launch_force.saturating_sub(heard).max(goes_on);
}

/// A staging point is where a Stake gives its force the word. One that has fallen
/// gives none, so a force that gathers there goes home to ask once one of it stands
/// at the point and hears nothing.
fn ask_at_home(world: &mut World, force: &mut Force) {
    let party = Party::Force(force.key());
    if picture_of(world, force.row.beacon).is_none()
        && raiders_of(world, party).any(|unit| is_staged(world, &force.row, unit))
    {
        drop_breach(world, &mut force.row, force.seat);
        force.row.phase = Phase::Returning;
    }
}

/// A force that walks home to a Stake that is gone turns to the Stake of its seat's
/// that it walks to soonest, once one of it sees the place empty. It is taken to know
/// which of those stand.
fn turn_to_the_next(world: &mut World, force: &mut Force) {
    let goes_home = match force.row.phase {
        Phase::Launched => false,
        Phase::Gathering => force.row.force_settings().staging.is_none(),
        Phase::Returning => true,
    };
    if !goes_home || crate::defend::live_beacon_at(world, force.bound).is_some() {
        return;
    }
    let party = Party::Force(force.key());
    if !world.party_sees(party, Target::beacon(world.rules(), force.place)) {
        return;
    }
    let lead = lead_of(world, party).and_then(|unit| position_of(world, unit));
    let next = lead.and_then(|from| world.nearest_living_beacon(force.seat, from));
    if let Some(next) = next
        && let Some(at) = crate::defend::live_beacon_at(world, next)
    {
        force.bound = next;
        force.place = at;
    }
}

/// The raider of raw unit id `unit` fell. The last of a force takes its record with
/// it, its raid announced lost where it was on one.
pub(crate) fn lose_a_member(world: &mut World, unit: u32) {
    let Some(key) = world.attack().force_of(unit) else {
        return;
    };
    world.attack_mut().part(unit);
    if world.attack().has_members(key) {
        return;
    }
    if let Some(force) = world.attack().force(key).copied() {
        let mut row = force.row;
        match post_of(world, &row) {
            Some(post) if row.phase == Phase::Launched => {
                end(world, &mut row, &post, Ended::ForceLost);
            }
            _ => drop_breach(world, &mut row, force.seat),
        }
    }
    world.attack_mut().dissolve(key);
}

/// Whether the Stake of `row` still waits for the force it sent under an earlier
/// writ, by what it has heard: one is out, or raiders of it fell that it has not
/// heard of. Nobody tells it that one is shut in. Once it does not wait, it never does
/// again under this writ.
pub(super) fn still_waits(world: &World, row: &mut AttackRow) -> bool {
    if !row.waits {
        return false;
    }
    let attack = world.attack();
    let out = attack
        .forces()
        .iter()
        .any(|force| force.row.beacon == row.beacon);
    row.waits = out || super::raiders_unheard(world, row.beacon) > 0;
    row.waits
}

/// How a force is posted: its record's place for its Stake's, and its own orders. It
/// reads its Stake's group's picture where that stands, and its seat's where not.
pub(super) fn post_of_a_force(world: &World, key: u32) -> Option<Post> {
    let force = world.attack().force(key)?;
    let picture = picture_of(world, force.row.beacon).unwrap_or(Holder::Seat(force.seat));
    let staging = force
        .row
        .force_settings()
        .staging
        .map_or(force.place, |at| world.standing_point(widen(at)));
    Some(Post {
        seat: force.seat,
        picture,
        staging,
        roe: Roe::of_setting(force.row.orders?.roe, MandateKind::Attack)?,
    })
}

/// Where the force of `key` walks home to.
pub(super) fn home_of(world: &World, key: u32) -> Option<[Fx; 3]> {
    world.attack().force(key).map(|force| force.place)
}

/// The forces out by a record of their own, as a snapshot carries them (snapshot
/// version 38), a row a force in ascending key; who is in them; and the Stakes that
/// wait for one.
#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct ForceColumns {
    /// Each [`Force::row`], its key in the beacon column, with the avoid areas the
    /// forces left with, and no charge.
    pub rows: AttackColumns,
    /// Each one's Stake, a [`BeaconId`] raw value.
    pub sender: Vec<u32>,
    /// Each [`Force::seat`].
    pub seat: Vec<u8>,
    /// Each [`Force::bound`].
    pub bound: Vec<u32>,
    /// Each [`Force::place`], three axes a row, raw.
    pub place: Vec<i32>,
    /// Each row's [`AttackRow::refused_at`].
    pub refused_at: Vec<u32>,
    /// The [`Phase::id`] of each row's [`AttackRow::believed`].
    pub believed: Vec<u8>,
    /// Each row's [`AttackRow::believed_aim`], three axes a row, raw.
    pub believed_aim: Vec<i32>,
    /// Each row's [`Orders::roe`].
    pub roe: Vec<u8>,
    /// Each row's [`Orders::retreat_hp_pct`].
    pub retreat: Vec<u8>,
    /// [`AttackTable::members`]' raiders.
    pub member: Vec<u32>,
    /// Each of those rows' force.
    pub member_of: Vec<u32>,
    /// The Stakes that wait ([`AttackRow::waits`]), ascending.
    pub waits: Vec<u32>,
}

impl ForceColumns {
    /// The columns of `table`.
    #[must_use]
    pub fn of(table: &AttackTable) -> ForceColumns {
        let mut out = ForceColumns::default();
        let mut rows = Vec::with_capacity(table.forces().len());
        for force in table.forces() {
            rows.push(AttackRow {
                beacon: BeaconId::new(force.key()),
                ..force.row
            });
            out.sender.push(force.row.beacon.raw());
            out.seat.push(force.seat.raw());
            out.bound.push(force.bound.raw());
            out.place.extend(force.place.map(Fx::raw));
            out.refused_at.push(force.row.refused_at);
            out.believed.push(force.row.believed.id());
            out.believed_aim.extend(force.row.believed_aim.map(Fx::raw));
            let orders = force.row.orders;
            // E7: cannot miss: a record is opened with its orders, and nothing takes them
            out.roe.push(orders.map_or(0, |orders| orders.roe));
            out.retreat
                .push(orders.map_or(0, |orders| orders.retreat_hp_pct));
        }
        out.rows = AttackColumns::of_rows(&rows);
        for (key, area) in table.left() {
            out.rows.list_areas(&[(BeaconId::new(*key), *area)]);
        }
        for (unit, key) in table.members() {
            out.member.push(*unit);
            out.member_of.push(*key);
        }
        for row in table.rows().iter().filter(|row| row.waits) {
            out.waits.push(row.beacon.raw());
        }
        out
    }

    /// Whether a column has not one value a row of `n`, or one of places three.
    fn is_ragged(&self, n: usize) -> bool {
        let one = [
            self.sender.len(),
            self.seat.len(),
            self.bound.len(),
            self.refused_at.len(),
            self.roe.len(),
            self.retreat.len(),
            self.believed.len(),
        ];
        let three = [self.place.len(), self.believed_aim.len()];
        one.iter().any(|len| *len != n) || three.iter().any(|len| Some(*len) != n.checked_mul(3))
    }

    /// Lay these columns into `table`, restored from the same save, whose tick is
    /// `tick`, on a map whose last voxel is `last`, checked before anything is written: one length a row, the forces in
    /// ascending key, each with a raider in it, a `roe` this build names and a share
    /// of hit points, nothing asked for or held that a force in the field never
    /// does, a belief its Stake's group can hold of it, and areas and members of forces the file holds, ascending; and only
    /// Attack beacons waiting. That a member is a living raider of its force's seat,
    /// and that the ids are ones the match gave, is the snapshot's to check.
    ///
    /// # Errors
    ///
    /// `Err(column)`, naming the column a check refuses.
    pub fn restore(
        &self,
        table: &mut AttackTable,
        tick: u32,
        last: [i16; 3],
    ) -> Result<(), &'static str> {
        let rows = self.rows.checked_rows(&|key| key != NO_FORCE)?;
        let n = rows.len();
        if self.is_ragged(n) {
            return Err("force_row");
        }
        let ascending = |ids: &[u32]| ids.windows(2).all(|pair| matches!(pair, [a, b] if a < b));
        if !ascending(&self.rows.beacon) || self.rows.holds_a_charge() {
            return Err("force_row");
        }
        let known = |key: &u32| self.rows.beacon.binary_search(key).is_ok();
        let areas = self.rows.avoid_list().map_err(|_| "force_avoid")?;
        let grouped = self.rows.avoid_by.is_sorted();
        if !grouped || !self.rows.avoid_by.iter().all(known) {
            return Err("force_avoid");
        }
        if self.member.len() != self.member_of.len()
            || !ascending(&self.member)
            || !self.member_of.iter().all(known)
            || !self
                .rows
                .beacon
                .iter()
                .all(|key| self.member_of.contains(key))
        {
            return Err("force_member");
        }
        let waits = |raw: &u32| table.row_of(BeaconId::new(*raw)).is_some();
        if !ascending(&self.waits) || !self.waits.iter().all(waits) {
            return Err("force_waits");
        }
        let mut forces = Vec::with_capacity(n);
        let who = self.sender.iter().zip(&self.seat).zip(&self.bound);
        let how = self.roe.iter().zip(&self.retreat).zip(&self.refused_at);
        let places = self.place.as_chunks::<3>().0;
        let aims = self.believed_aim.as_chunks::<3>().0;
        let beliefs = self.believed.iter().zip(aims);
        for (((row, ((sender, seat), bound)), ((roe, retreat), refused_at)), (place, belief)) in
            rows.iter()
                .zip(who)
                .zip(how)
                .zip(places.iter().zip(beliefs))
        {
            let (believed, aim) = belief;
            let believed = Phase::from_id(*believed).ok_or("force_belief")?;
            let aim = aim.map(Fx::from_raw);
            // One that is out was sent, and nobody holds an aim for one that gathers.
            let can_be = (row.phase != Phase::Launched || believed == Phase::Launched)
                && (aim == row.aim_at
                    || (believed != Phase::Gathering && stands_on_the_map(aim, last)));
            if !can_be {
                return Err("force_belief");
            }
            if Roe::of_setting(*roe, MandateKind::Attack).is_none() || *retreat > 100 {
                return Err("force_orders");
            }
            if row.charge_is(ChargeState::Wanted) {
                return Err("force_charge");
            }
            if *refused_at != NEVER && *refused_at > tick {
                return Err("force_refused_at");
            }
            if !stands_on_the_map(place.map(Fx::from_raw), last) {
                return Err("force_place");
            }
            forces.push(Force {
                row: AttackRow {
                    beacon: BeaconId::new(*sender),
                    force: row.beacon.raw(),
                    believed,
                    believed_aim: aim,
                    refused_at: *refused_at,
                    orders: Some(Orders {
                        settings: row.settings,
                        roe: *roe,
                        retreat_hp_pct: *retreat,
                        say: crate::say::SayList::SILENT,
                    }),
                    ..*row
                },
                seat: SeatId::new(*seat),
                bound: BeaconId::new(*bound),
                place: place.map(Fx::from_raw),
            });
        }
        table.forces = Reserved::from(forces);
        let members = self
            .member
            .iter()
            .copied()
            .zip(self.member_of.iter().copied());
        table.members = members.collect::<Vec<_>>().into();
        let left = areas.into_iter().map(|(key, area)| (key.raw(), area));
        table.left = left.collect::<Vec<_>>().into();
        for raw in &self.waits {
            if let Some(row) = table.row_mut(BeaconId::new(*raw)) {
                row.waits = true;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        a_raid_in_a_push, a_raid_out, an_area, bring_home, push, restored, tell_the_roe,
    };
    use super::super::{Aim, AttackSettings, Breach, ChargeState, Phase, position_of};
    use super::{Force, Party};
    use crate::events::EventKind;
    use crate::math::fixed::Fx;
    use crate::picture::Holder;
    use crate::seams::MandateKind;
    use crate::snapshot::Snapshot;
    use crate::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitId, UnitKind};
    use crate::world::World;

    const OURS: SeatId = SeatId::new(0);

    fn row_of(unit: u32) -> usize {
        crate::math::index::row(unit)
    }

    fn id(world: &World, unit: u32) -> UnitId {
        let id = world.units().ids().get(row_of(unit)).copied();
        UnitId::new(id.unwrap_or_else(|| panic!("a unit")))
    }

    fn switch(world: &mut World, post: BeaconId, to: MandateKind) {
        let row = world.beacons().row_of(post);
        let row = row.unwrap_or_else(|error| panic!("{error:?}")).index();
        world.set_beacon_mandate(row, to);
    }

    fn fell(world: &mut World, post: BeaconId) {
        let row = world.beacons().row_of(post);
        let row = row.unwrap_or_else(|error| panic!("{error:?}")).index();
        if let Some(hp) = world.beacons_mut().hit_points_mut().get_mut(row) {
            *hp = crate::math::quantity::Hp::ZERO;
        }
    }

    fn the_force(world: &World) -> Force {
        match world.attack().forces() {
            [force] => *force,
            forces => panic!("one force, not {}", forces.len()),
        }
    }

    /// A column `by` east of the Stake at `from`.
    fn beside(world: &World, from: [Fx; 3], by: i32) -> [Fx; 3] {
        let [x, y, _] = from;
        world.standing_point([x.floor_voxels().saturating_add(by), y.floor_voxels(), 0])
    }

    fn put(world: &mut World, unit: u32, at: [Fx; 3]) {
        let unit = id(world, unit);
        assert!(world.place_unit_directly(unit, at));
    }

    /// Item 351's rule (`docs/design/sensing.md`, section 3.4): a raid out of touch
    /// goes on by what it left with when its Stake is given another writ, and each
    /// raider is the Stake's again as it hears, under the writ that holds then.
    #[test]
    fn a_raid_out_of_touch_goes_on_when_its_stake_is_given_other_work() {
        let (mut runner, post, unit) = a_raid_in_a_push();
        let world = runner.world_mut();
        world
            .attack_mut()
            .set_avoid(post, &[an_area(4), an_area(3)]);
        let left = world.attack().row_of(post).map(|row| row.settings);
        let home = crate::defend::live_beacon_at(world, post);
        let second = world.field_unit(
            OURS,
            post,
            UnitKind::Raider,
            home.unwrap_or_else(|| panic!("it stands")),
        );
        let second = second.unwrap_or_else(|| panic!("a raider"));
        world.units_report(|_, _| false);
        switch(world, post, MandateKind::Build);
        let force = the_force(world);
        assert_eq!(Some(force.row.settings), left);
        assert_eq!((force.row.beacon, force.bound), (post, post));
        assert_eq!(force.row.phase, Phase::Launched);
        assert_eq!(world.attack().left().len(), 2, "its areas went with it");
        assert_eq!(
            world.party_of(row_of(unit)),
            Some(Party::Force(force.key()))
        );
        let stayed = world.units().row_of(second);
        let stayed = stayed.unwrap_or_else(|error| panic!("{error:?}")).index();
        assert_eq!(world.party_of(stayed), Some(Party::Stake(post)), "it heard");
        assert!(world.attack().row_of(post).is_none());

        push(&mut runner);
        assert_eq!(the_force(runner.world()).row.phase, Phase::Launched);
        bring_home(runner.world_mut(), post, unit);
        push(&mut runner);
        let world = runner.world();
        assert!(world.attack().forces().is_empty(), "home, it hears");
        assert!(world.attack().members().is_empty());
        assert!(world.attack().left().is_empty());
        assert_eq!(world.units().homes().get(row_of(unit)), Some(&post));
    }

    /// The raiders of a force still out are its Stake's to count under the next
    /// writ too, and a new Attack launches nothing until the force is back.
    #[test]
    fn a_new_attack_waits_for_the_force_that_is_out() {
        let (mut runner, post, unit) = a_raid_in_a_push();
        let world = runner.world_mut();
        switch(world, post, MandateKind::Attack);
        let home = crate::defend::live_beacon_at(world, post);
        let home = home.unwrap_or_else(|| panic!("it stands"));
        let next = world.field_unit(OURS, post, UnitKind::Raider, home);
        assert!(next.is_some(), "a raider for the new writ");
        let aim = beside(world, home, -30).map(Fx::floor_voxels);
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.settings = AttackSettings {
                aim: Aim::Voxel(
                    aim.map(|axis| i16::try_from(axis).unwrap_or_else(|error| panic!("{error}"))),
                ),
                launch_ms: Some(0),
                waves: 1,
                ..AttackSettings::default()
            };
        }
        let raiders = |world: &World| {
            (0..world.units().ids().len())
                .filter(|row| world.sender_of(*row) == Some(post))
                .count()
        };
        assert_eq!(raiders(world), 2, "it takes itself to have both");
        for _ in 0..30 {
            push(&mut runner);
            let row = runner.world().attack().row_of(post).copied();
            let row = row.unwrap_or_else(|| panic!("an Attack row"));
            assert_eq!((row.phase, row.waits), (Phase::Gathering, true));
        }
        bring_home(runner.world_mut(), post, unit);
        push(&mut runner);
        push(&mut runner);
        let row = runner.world().attack().row_of(post).copied();
        let row = row.unwrap_or_else(|| panic!("an Attack row"));
        assert_eq!((row.phase, row.waits), (Phase::Launched, false));
        assert_eq!(row.launch_force, 2, "both went");
    }

    /// Switched twice while its first force is out, the record is of the one that
    /// left; and a second force the Stake sent since has a record of its own.
    #[test]
    fn each_force_goes_by_what_it_left_with() {
        let (mut world, post, _) = a_raid_out(60);
        let first = world.attack().row_of(post).map(|row| row.settings);
        switch(&mut world, post, MandateKind::Build);
        switch(&mut world, post, MandateKind::Attack);
        assert_eq!(Some(the_force(&world).row.settings), first);
        let home = crate::defend::live_beacon_at(&world, post);
        let out = beside(&world, home.unwrap_or_else(|| panic!("stands")), 40);
        let other = world.field_unit(OURS, post, UnitKind::Raider, out);
        assert!(other.is_some());
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.settings.aim = Aim::Voxel([20, 20, 20]);
            row.phase = Phase::Launched;
        }
        switch(&mut world, post, MandateKind::Defend);
        let forces = world.attack().forces();
        let aims: Vec<_> = forces.iter().map(|force| force.row.settings.aim).collect();
        assert_eq!(aims, [Aim::Voxel([10; 3]), Aim::Voxel([20; 3])]);
        let keys: Vec<_> = forces.iter().map(Force::key).collect();
        assert_eq!(keys, [0, 1]);
        assert_eq!(world.attack().members().len(), 2);
    }

    /// A raid whose Stake falls fights on, then walks to where that stood, sees it
    /// gone and turns to the Stake it comes to soonest, where it is that one's.
    #[test]
    fn a_raid_whose_stake_fell_goes_on_and_then_to_the_nearest_stake() {
        let (mut runner, post, unit) = a_raid_in_a_push();
        let core = crate::power::core_of(runner.world(), OURS);
        let core = core.unwrap_or_else(|| panic!("a core"));
        let home = crate::defend::live_beacon_at(runner.world(), post);
        let home = home.unwrap_or_else(|| panic!("it stands"));
        fell(runner.world_mut(), post);
        push(&mut runner);
        push(&mut runner);
        let force = the_force(runner.world());
        assert_eq!(force.row.phase, Phase::Launched, "it fights on");
        assert_eq!((force.bound, force.place), (post, home));
        assert_eq!(
            runner.world().sender_of(row_of(unit)),
            Some(post),
            "no other Stake counts it as its own"
        );

        // Done with its raid, it walks to the place its Stake stood at.
        if let Some(force) = runner.world_mut().attack_mut().force_mut(force.key()) {
            force.row.phase = Phase::Returning;
        }
        push(&mut runner);
        let walks = runner
            .world()
            .units()
            .destinations()
            .get(row_of(unit))
            .copied();
        assert_eq!(walks, Some(home));
        assert_eq!(the_force(runner.world()).bound, post, "it has not seen");

        let near = beside(runner.world(), home, 6);
        put(runner.world_mut(), unit, near);
        push(&mut runner);
        push(&mut runner);
        assert_eq!(the_force(runner.world()).bound, core, "it saw that gone");

        let there = crate::defend::live_beacon_at(runner.world(), core);
        put(
            runner.world_mut(),
            unit,
            there.unwrap_or_else(|| panic!("it stands")),
        );
        push(&mut runner);
        let world = runner.world();
        assert!(world.attack().forces().is_empty());
        assert_eq!(world.units().homes().get(row_of(unit)), Some(&core));
        assert_eq!(world.sender_of(row_of(unit)), Some(core));
    }

    /// With its last Stake gone a seat is out, its raiders with it.
    #[test]
    fn a_seat_with_no_stake_left_keeps_no_force() {
        let (mut runner, post, unit) = a_raid_in_a_push();
        let world = runner.world_mut();
        let core = crate::power::core_of(world, OURS).unwrap_or_else(|| panic!("a core"));
        fell(world, post);
        push(&mut runner);
        assert_eq!(runner.world().attack().forces().len(), 1);
        fell(runner.world_mut(), core);
        push(&mut runner);
        let world = runner.world();
        assert!(world.attack().forces().is_empty());
        assert!(world.attack().members().is_empty());
        let hp = world.units().hit_points().get(row_of(unit));
        assert!(hp.is_some_and(|hp| !hp.is_alive()));
    }

    /// The Stake it turns to falls on the way as well: it walks to where that stood,
    /// and then to the next.
    #[test]
    fn a_force_turns_again_where_the_next_stake_fell_too() {
        let (mut runner, post, unit) = a_raid_in_a_push();
        let world = runner.world_mut();
        let core = crate::power::core_of(world, OURS).unwrap_or_else(|| panic!("a core"));
        let home = crate::defend::live_beacon_at(world, post);
        let home = home.unwrap_or_else(|| panic!("it stands"));
        let site = beside(world, home, 40);
        let next = world.place_beacon_directly(OURS, site, MandateKind::Build, PRIORITY_NORMAL);
        let next = next.unwrap_or_else(|| panic!("a Stake"));
        fell(world, post);
        push(&mut runner);
        if let Some(force) = runner.world_mut().attack_mut().force_mut(0) {
            force.row.phase = Phase::Returning;
        }
        let near = beside(runner.world(), home, 6);
        put(runner.world_mut(), unit, near);
        push(&mut runner);
        push(&mut runner);
        assert_eq!(the_force(runner.world()).bound, next, "the nearest");
        fell(runner.world_mut(), next);
        push(&mut runner);
        assert_eq!(the_force(runner.world()).bound, next, "nobody has told it");
        let near = beside(runner.world(), site, 6);
        put(runner.world_mut(), unit, near);
        push(&mut runner);
        push(&mut runner);
        assert_eq!(the_force(runner.world()).bound, core);
    }

    /// On its raid a raider hears that its Stake fell from a Stake that speaks for
    /// its seat, and passes one that does not; with its raid done it stays there.
    #[test]
    fn a_stake_cut_off_tells_a_raider_on_its_raid_nothing() {
        for (phase, hears) in [(Phase::Launched, false), (Phase::Returning, true)] {
            let (mut world, post, unit) = a_raid_out(60);
            let home = crate::defend::live_beacon_at(&world, post);
            let site = beside(&world, home.unwrap_or_else(|| panic!("stands")), 30);
            let lone = world
                .place_beacon_directly(OURS, site, MandateKind::Build, PRIORITY_NORMAL)
                .unwrap_or_else(|| panic!("a Stake"));
            assert_ne!(world.picture_of_beacon(lone), Some(Holder::Seat(OURS)));
            super::sever(&mut world, post, true, &());
            fell(&mut world, post);
            put(&mut world, unit, site);
            world.units_report(|_, _| false);
            let mut force = the_force(&world);
            force.row.phase = phase;
            assert_eq!(super::has_heard(&world, &force, unit), hears, "{phase:?}");
        }
    }

    /// Nobody gives the word at the staging point of a Stake that fell: a raider that
    /// stands there hears nothing, and its force goes home to ask.
    #[test]
    fn a_staging_point_tells_nobody_that_its_stake_fell() {
        for falls in [false, true] {
            let (mut runner, post, unit) = a_raid_in_a_push();
            let world = runner.world_mut();
            let here = position_of(world, unit).unwrap_or_else(|| panic!("it stands"));
            let staging = here.map(|axis| {
                i16::try_from(axis.floor_voxels()).unwrap_or_else(|error| panic!("{error}"))
            });
            if let Some(row) = world.attack_mut().row_mut(post) {
                row.settings.staging = Some(staging);
                row.settings.aim = Aim::Unset;
                row.phase = Phase::Gathering;
                row.believed = Phase::Gathering;
            }
            if !falls {
                switch(world, post, MandateKind::Build);
                assert!(world.attack().forces().is_empty(), "it has the word there");
                continue;
            }
            fell(world, post);
            push(&mut runner);
            push(&mut runner);
            let world = runner.world();
            assert_eq!(the_force(world).row.phase, Phase::Returning);
            assert_eq!(the_force(world).bound, post);
            assert_eq!(world.sender_of(row_of(unit)), Some(post));
        }
    }

    /// Raiders that hear and are a Stake's again have not fallen: the ones that go on
    /// do not turn back for want of them.
    #[test]
    fn a_raider_that_hears_is_no_loss_to_the_rest() {
        let (mut runner, post, first) = a_raid_in_a_push();
        let world = runner.world_mut();
        let home = crate::defend::live_beacon_at(world, post);
        let home = home.unwrap_or_else(|| panic!("it stands"));
        let out = position_of(world, first).unwrap_or_else(|| panic!("it stands"));
        for at in [out, home] {
            assert!(world.field_unit(OURS, post, UnitKind::Raider, at).is_some());
        }
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.launch_force = 3;
            row.settings.retreat_pct = Some(80);
        }
        push(&mut runner);
        let raid = runner.world().attack().row_of(post).map(|row| row.phase);
        assert_eq!(raid, Some(Phase::Launched), "all three live");
        switch(runner.world_mut(), post, MandateKind::Build);
        assert_eq!(the_force(runner.world()).row.launch_force, 2);
        push(&mut runner);
        assert_eq!(the_force(runner.world()).row.phase, Phase::Launched);
        // One of the two comes home and hears; the other goes on.
        bring_home(runner.world_mut(), post, first);
        push(&mut runner);
        push(&mut runner);
        let force = the_force(runner.world());
        assert_eq!(
            (force.row.phase, force.row.launch_force),
            (Phase::Launched, 1)
        );
        assert_eq!(runner.world().attack().members().len(), 1);
    }

    /// A hurt raider out by a record walks to where its Stake stood, and not to the
    /// one it has been homed to since.
    #[test]
    fn a_hurt_raider_retreats_to_where_its_stake_stood() {
        let (mut runner, post, unit) = a_raid_in_a_push();
        let world = runner.world_mut();
        let home = crate::defend::live_beacon_at(world, post);
        let home = home.unwrap_or_else(|| panic!("it stands"));
        let at = world.beacons().row_of(post);
        let at = at.unwrap_or_else(|error| panic!("{error:?}")).index();
        world.set_beacon_common(at, 0, Some(90), &());
        // The threshold is one it left with, not one told since.
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.orders = None;
        }
        fell(world, post);
        push(&mut runner);
        let raider = id(runner.world(), unit);
        let place = position_of(runner.world(), unit).unwrap_or_else(|| panic!("it stands"));
        runner.world_mut().blast_damage(
            place,
            Fx::from_voxels(2),
            crate::math::quantity::Damage::new(30).unwrap_or_else(|error| panic!("{error:?}")),
            SeatId::new(1),
            None,
        );
        push(&mut runner);
        push(&mut runner);
        let world = runner.world();
        assert!(world.units().row_of(raider).is_ok(), "it lives");
        assert_eq!(world.units().retreats().get(row_of(unit)), Some(&post));
        let walks = world.units().destinations().get(row_of(unit)).copied();
        assert_eq!(walks, Some(home));
    }

    /// A seat whose only raid goes on without its Stake is attacking still.
    #[test]
    fn a_force_on_record_is_an_attack() {
        let (mut world, post, _) = a_raid_out(60);
        let theirs = crate::power::core_of(&world, SeatId::new(1));
        let theirs = theirs.unwrap_or_else(|| panic!("a core"));
        let target = crate::knowledge::AssetId::of_beacon(theirs);
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.target = target.unwrap_or_else(|error| panic!("{error:?}")).raw();
        }
        assert_eq!(world.attacking(0, 1), Some(true));
        switch(&mut world, post, MandateKind::Build);
        assert_eq!(world.attacking(0, 1), Some(true));
        assert_eq!(world.attacking(1, 0), Some(false));
    }

    /// A charge asked for and not bought is let go as a force leaves; one planted is
    /// the record's until it goes off, and another's leaves it alone.
    #[test]
    fn a_record_keeps_the_charge_it_planted_until_it_goes_off() {
        let breach = |charge| Breach {
            wall: [1, 2, 3],
            plant: [1, 3, 3],
            footing: 0,
            charge,
            carrier: super::NO_CARRIER,
        };
        let (mut world, post, _) = a_raid_out(60);
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.phase = Phase::Gathering;
            row.breach = Some(breach(ChargeState::Wanted));
        }
        switch(&mut world, post, MandateKind::Build);
        assert_eq!(the_force(&world).row.breach, None);

        let (mut world, post, _) = a_raid_out(60);
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.breach = Some(breach(ChargeState::Planted));
        }
        switch(&mut world, post, MandateKind::Build);
        let mut charge = super::super::Charge {
            beacon: post,
            seat: OURS,
            centre: [9, 2, 0],
            fires_at: 1,
        };
        let planted = |world: &World| the_force(world).row.charge_is(ChargeState::Planted);
        world.attack_mut().spend(&charge);
        assert!(planted(&world), "another's");
        charge.centre = [1, 2, 0];
        world.attack_mut().spend(&charge);
        assert!(!planted(&world), "its own");
    }

    /// The last of a force to fall takes the record with it on that tick, its raid
    /// announced lost, and its Stake, which has not heard, still counts it.
    #[test]
    fn a_force_lost_to_the_last_leaves_no_record() {
        let (mut runner, post, unit) = a_raid_in_a_push();
        switch(runner.world_mut(), post, MandateKind::Attack);
        runner.clear_events();
        let raider = id(runner.world(), unit);
        let place = position_of(runner.world(), unit).unwrap_or_else(|| panic!("it stands"));
        runner.world_mut().blast_damage(
            place,
            Fx::from_voxels(2),
            crate::math::quantity::Damage::new(1_000_000)
                .unwrap_or_else(|error| panic!("{error:?}")),
            SeatId::new(1),
            None,
        );
        push(&mut runner);
        let world = runner.world();
        assert!(
            world
                .units()
                .hit_points()
                .get(row_of(unit))
                .is_some_and(|hp| !hp.is_alive())
        );
        assert!(world.attack().forces().is_empty());
        let asset = crate::knowledge::AssetId::of_unit(raider);
        let asset = asset.unwrap_or_else(|error| panic!("{error:?}")).raw();
        assert_eq!(world.attack().unheard(), [(post, asset)]);
        assert!(world.attack().row_of(post).is_some_and(|row| row.waits));
        let ended = |kind| kind == EventKind::AttackEnded;
        let ended = runner.events().iter().filter(|event| ended(event.kind));
        assert_eq!(ended.count(), 1);
        push(&mut runner);
        assert!(
            runner
                .world()
                .attack()
                .row_of(post)
                .is_some_and(|row| row.waits)
        );
    }

    /// A raider out by a record fires by the `roe` it left with, whatever the Stake
    /// it left, or the one it is homed to since that fell, holds.
    #[test]
    fn a_raider_out_by_a_record_fires_by_the_roe_it_left_with() {
        let hurts = |told_first: bool, falls: bool| {
            let (mut runner, post, unit) = a_raid_in_a_push();
            let world = runner.world_mut();
            if told_first {
                bring_home(world, post, unit);
                world.units_report(|_, _| false);
            }
            if falls {
                fell(world, post);
            } else {
                switch(world, post, MandateKind::Build);
                tell_the_roe(world, post, 1);
            }
            let here = position_of(world, unit).unwrap_or_else(|| panic!("it stands"));
            let theirs = SeatId::new(1);
            let core = crate::power::core_of(world, theirs).unwrap_or_else(|| panic!("a core"));
            let at = beside(world, here, 3);
            let prey = world.field_unit(theirs, core, UnitKind::BuildDrone, at);
            let prey = prey.unwrap_or_else(|| panic!("a drone"));
            let whole = world.rules().unit(UnitKind::BuildDrone).hp;
            (0..60).any(|_| {
                push(&mut runner);
                let units = runner.world().units();
                let row = units.row_of(prey).ok();
                let hp = row.and_then(|row| units.hit_points().get(row.index()).copied());
                hp != Some(whole)
            })
        };
        assert!(hurts(false, false), "it was told nothing");
        assert!(hurts(false, true), "nor of the fall");
        assert!(!hurts(true, false), "home, it holds its fire");
    }

    /// A charge a raider carries as it hears is announced lost, and one in the hands
    /// of a raider that does not hear goes on with it.
    #[test]
    fn a_charge_goes_with_its_carrier() {
        for heard in [false, true] {
            let (mut world, post, unit) = a_raid_out(60);
            if heard {
                bring_home(&mut world, post, unit);
                world.units_report(|_, _| false);
            }
            let carrier = id(&world, unit).raw();
            if let Some(row) = world.attack_mut().row_mut(post) {
                row.breach = Some(Breach {
                    wall: [1, 2, 3],
                    plant: [1, 3, 3],
                    footing: 0,
                    charge: ChargeState::Loaded,
                    carrier,
                });
            }
            let before = world.events().len();
            switch(&mut world, post, MandateKind::Build);
            let lost = world.events().iter().skip(before);
            let lost = lost.filter(|event| event.kind == EventKind::ChargeLost);
            assert_eq!(lost.count(), usize::from(heard));
            assert_eq!(world.attack().forces().is_empty(), heard);
            let kept = world.attack().forces().first();
            let holds = |force: &Force| force.row.charge_is(ChargeState::Loaded);
            assert_eq!(kept.is_some_and(holds), !heard);
        }
    }

    /// The avoid areas a force left with count beside the list a new writ brings.
    #[test]
    fn the_room_counts_the_areas_a_force_left_with() {
        let room = usize::try_from(crate::world::seat_avoid_room_of(2))
            .unwrap_or_else(|error| panic!("{error}"));
        let (mut world, post, _) = a_raid_out(60);
        world.attack_mut().set_avoid(post, &[an_area(4); 10]);
        assert!(world.avoid_fits(post, room - 10, true, &()));
        assert!(
            !world.avoid_fits(post, room - 9, true, &()),
            "ten go with it"
        );
        switch(&mut world, post, MandateKind::Attack);
        assert_eq!(world.attack().left().len(), 10);
        assert!(world.avoid_fits(post, room - 10, false, &()));
        assert!(!world.avoid_fits(post, room - 9, false, &()));
        world
            .attack_mut()
            .set_avoid(post, &vec![an_area(2); room - 10]);
        let save = Snapshot::capture(&world).unwrap_or_else(|error| panic!("{error}"));
        assert!(restored(&save).is_ok());
        world
            .attack_mut()
            .set_avoid(post, &vec![an_area(2); room - 9]);
        let save = Snapshot::capture(&world).unwrap_or_else(|error| panic!("{error}"));
        let error = restored(&save).err().unwrap_or_default();
        assert!(error.contains("avoid"), "{error}");
    }

    /// A world with a force out by a record, its Stake on the writ anew, which waits.
    fn a_force_on_record() -> (World, BeaconId, u32) {
        let (mut world, post, unit) = a_raid_out(60);
        world
            .attack_mut()
            .set_avoid(post, &[an_area(4), an_area(3)]);
        switch(&mut world, post, MandateKind::Attack);
        (world, post, unit)
    }

    /// Each part of a record, who is in it, the areas it left with and the wait of
    /// its Stake are hashed.
    #[test]
    fn what_a_force_on_record_holds_is_hashed() {
        type Change = fn(&mut World, BeaconId);
        fn edit(world: &mut World, change: impl FnOnce(&mut Force)) {
            let force = world.attack_mut().force_mut(0);
            change(force.unwrap_or_else(|| panic!("a force")));
        }
        let (world, post, _) = a_force_on_record();
        let changes: [Change; 12] = [
            |world, _| edit(world, |force| force.seat = SeatId::new(1)),
            |world, _| edit(world, |force| force.bound = BeaconId::new(0)),
            |world, _| edit(world, |force| force.place[0] = Fx::from_raw(7)),
            |world, _| edit(world, |force| force.row.beacon = BeaconId::new(0)),
            |world, _| edit(world, |force| force.row.phase = Phase::Returning),
            |world, _| edit(world, |force| force.row.target = 3),
            |world, _| edit(world, |force| force.row.refused_at = 0),
            |world, _| {
                edit(world, |force| {
                    if let Some(orders) = force.row.orders.as_mut() {
                        orders.roe = 1;
                    }
                });
            },
            |world, _| {
                edit(world, |force| {
                    if let Some(orders) = force.row.orders.as_mut() {
                        orders.retreat_hp_pct = 40;
                    }
                });
            },
            |world, _| {
                world.attack_mut().members.clear();
            },
            |world, _| {
                world.attack_mut().left.clear();
            },
            |world, post| {
                if let Some(row) = world.attack_mut().row_mut(post) {
                    row.waits = false;
                }
            },
        ];
        for (at, change) in changes.into_iter().enumerate() {
            let mut other = world.clone();
            change(&mut other, post);
            assert_ne!(other.state_hash(), world.state_hash(), "{at}");
        }
    }

    /// A Stake of seat 1's, as a column of one.
    fn theirs_of(save: &Snapshot) -> Vec<u32> {
        let rows = save.beacon_id.iter().zip(&save.beacon_seat);
        let theirs = rows.filter(|(_, seat)| **seat == 1).map(|(id, _)| *id);
        theirs.take(1).collect()
    }

    /// What a save holds of a record is laid back as it was, its rooms too, and a
    /// save that no run writes is refused.
    #[test]
    fn a_force_on_record_survives_a_save() {
        type Bend = fn(&mut Snapshot);
        let (mut world, _, _) = a_force_on_record();
        if let Some(force) = world.attack_mut().force_mut(0) {
            force.row.refused_at = 0;
            force.row.phase = Phase::Returning;
            force.row.believed = Phase::Launched;
            force.row.believed_aim = [Fx::from_voxels(3); 3];
        }
        let save = Snapshot::capture(&world).unwrap_or_else(|error| panic!("a save: {error}"));
        let copy = restored(&save).unwrap_or_else(|error| panic!("it loads: {error}"));
        assert_eq!(copy.attack(), world.attack());
        assert_eq!(copy.state_hash(), world.state_hash());
        assert!(copy.attack().members.capacity() >= world.attack().members.capacity());

        let bends: [(&str, Bend); 33] = [
            ("force_row", |save| save.forces.believed.clear()),
            ("force_row", |save| save.forces.believed_aim.push(0)),
            ("force_belief", |save| save.forces.believed = vec![9]),
            ("force_belief", |save| save.forces.believed = vec![0]),
            ("force_belief", |save| {
                save.forces.believed_aim = vec![-1, 5, 5];
            }),
            ("force_belief", |save| {
                // One that is out was sent.
                save.forces.rows.phase = vec![1];
                save.forces.believed = vec![2];
            }),
            ("force_row", |save| save.forces.sender.clear()),
            ("force_row", |save| save.forces.place.push(0)),
            ("force_row", |save| save.forces.rows.charge_beacon.push(0)),
            ("force_row", |save| save.forces.sender = vec![u32::MAX]),
            ("force_row", |save| save.forces.bound = vec![u32::MAX]),
            ("attack_phase", |save| save.forces.rows.phase = vec![9]),
            ("attack_beacon", |save| {
                save.forces.rows.beacon = vec![super::NO_FORCE];
                save.forces.member_of = vec![super::NO_FORCE];
            }),
            ("force_avoid", |save| save.forces.rows.avoid_box.clear()),
            ("force_avoid", |save| save.forces.rows.avoid_by = vec![0, 1]),
            // No raider is in it.
            ("force_member", |save| {
                save.forces.member.clear();
                save.forces.member_of.clear();
            }),
            ("force_member", |save| save.forces.member_of.clear()),
            ("force_member", |save| save.forces.member_of = vec![1]),
            // A unit the match never made, and one of the other seat.
            ("force_member", |save| save.forces.member = vec![u32::MAX]),
            ("force_member", |save| {
                save.forces.seat = vec![1];
                save.forces.sender = theirs_of(save);
                save.forces.bound = theirs_of(save);
            }),
            ("force_row", |save| save.forces.seat = vec![1]),
            // The raider has fallen.
            ("force_member", |save| {
                let at = save
                    .unit_id
                    .iter()
                    .position(|id| save.forces.member.contains(id));
                let at = at.unwrap_or_else(|| panic!("its raider"));
                if let Some(hp) = save.unit_hp.get_mut(at) {
                    *hp = 0;
                }
            }),
            ("force_orders", |save| save.forces.roe = vec![9]),
            ("force_orders", |save| save.forces.retreat = vec![101]),
            ("force_refused_at", |save| save.forces.refused_at = vec![9]),
            ("force_waits", |save| save.forces.waits = vec![0]),
            ("force_waits", |save| {
                let twice = [save.forces.waits.clone(), save.forces.waits.clone()];
                save.forces.waits = twice.concat();
            }),
            ("force_charge", |save| {
                save.forces.rows.phase = vec![0];
                save.forces.rows.flags = vec![64];
                save.forces.rows.charge = vec![1];
            }),
            ("force_row", |save| save.forces.seat.clear()),
            ("force_row", |save| save.forces.rows.charge_seat.push(9)),
            ("force_place", |save| save.forces.place = vec![i32::MIN; 3]),
            // The other seat's core.
            ("force_row", |save| save.forces.sender = theirs_of(save)),
            ("force_row", |save| save.forces.bound = theirs_of(save)),
        ];
        for (at, (part, bend)) in bends.into_iter().enumerate() {
            let mut save = save.clone();
            bend(&mut save);
            let error = restored(&save).err();
            assert!(
                error.as_ref().is_some_and(|error| error.contains(part)),
                "{at}: {part}: {error:?}"
            );
        }
    }

    /// A match saved with a record open goes on as the one it was saved from does.
    #[test]
    fn a_save_with_a_force_on_record_plays_on_the_same() {
        let (mut runner, post, _) = a_raid_in_a_push();
        switch(runner.world_mut(), post, MandateKind::Build);
        push(&mut runner);
        let mut one = runner.world().clone();
        let save = Snapshot::capture(&one).unwrap_or_else(|error| panic!("a save: {error}"));
        let mut two = restored(&save).unwrap_or_else(|error| panic!("it loads: {error}"));
        assert_eq!(the_force(&two), the_force(&one));
        for tick in 0..200 {
            for world in [&mut one, &mut two] {
                let mut enc = crate::encoding::Enc::with_capacity(0);
                world
                    .step(&mut enc)
                    .unwrap_or_else(|error| panic!("a tick: {error}"));
            }
            assert_eq!(one.state_hash(), two.state_hash(), "tick {tick}");
        }
    }

    /// A record is named by the lowest number that is free.
    #[test]
    fn a_key_is_the_lowest_that_is_free() {
        let (mut world, post, _) = a_raid_out(60);
        switch(&mut world, post, MandateKind::Attack);
        let force = the_force(&world);
        let table = world.attack_mut();
        for key in [2, 1] {
            let row = super::AttackRow {
                force: key,
                ..force.row
            };
            table.set_out(Force { row, ..force }, false, &());
        }
        table.dissolve(1);
        assert_eq!(table.free_key(), 1);
        table.dissolve(0);
        assert_eq!(table.free_key(), 0);
    }
}
