// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a unit in the field goes by once its Stake says something else (M8's
//! `orders3`; `docs/design/sensing.md`, section 3.5).
//!
//! A guard, a scout or a drone goes by its Stake's settings. When those change, by a
//! visit, by another writ or because the Stake fell, a unit that does not hear goes on
//! by the ones it left with: its Stake's orders as they stood are filed as a record
//! ([`Kept`], opened by [`open`]), and every unit that went by them until then is a
//! member of it. The rest of the sim asks whose a unit is ([`World::party_of`]) and
//! reads the record where it read the Stake. Raiders on a raid have records of their
//! own ([`crate::attack::force`]).
//!
//! A unit leaves its record when it hears ([`hears_at`]), and is a Stake's again. A
//! record stands while one unit of it lives and has not heard.
//!
//! The table also keeps each unit's **refuge** ([`Refuge`]): the Stake with a repair
//! drone it knew of when it last left one, where it retreats to when it is hurt.

use crate::attack::Party;
use crate::encoding::Enc;
use crate::math::fixed::Fx;
use crate::picture::Holder;
use crate::reserved::Reserved;
use crate::seams::{MandateKind, Meter};
use crate::sight::Target;
use crate::tables::{
    BeaconId, ColumnBox, Common, DefendSettings, NO_QUARRY, Pursue, SeatId, UnitKind,
};
use crate::world::World;

/// The orders a Stake's units in the field left with, and what they do by them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kept {
    /// What names it while it stands: the lowest number no other record has.
    pub key: u32,
    /// The Stake that gave the orders, standing or not.
    pub sender: BeaconId,
    /// Whose it is.
    pub seat: SeatId,
    /// The Stake its units take for home: the sender, and another once one of them
    /// has seen that gone.
    pub bound: BeaconId,
    /// Where that Stake stands, or stood.
    pub place: [Fx; 3],
    /// The radius of the sphere the Stake held.
    pub sphere: Fx,
    /// The writ.
    pub mandate: MandateKind,
    /// Its rules of engagement and its retreat threshold.
    pub common: Common,
    /// Its Defend settings; the defaults under another writ.
    pub guard: DefendSettings,
    /// What the guards on it are after ([`NO_QUARRY`] for nothing).
    pub quarry: u32,
    /// Where on the ring its pickets stand.
    pub leg: u8,
    /// What its units may say by radio (M8's `voice2a`). The snapshot carries it beside
    /// the records ([`crate::say::SayColumns`]).
    pub say: crate::say::SayList,
}

/// Where a unit in the field goes when it is hurt: the Stake with a repair drone it
/// knew of as it last left one, and where that stood.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refuge {
    /// The Stake, standing or not.
    pub stake: BeaconId,
    /// Where it stood.
    pub place: [Fx; 3],
}

/// The records and the refuges. Hashed and saved whole.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct KeptTable {
    /// The records, in ascending key.
    records: Reserved<Kept>,
    /// Who is on one: `(unit, record)`, in ascending raw unit id.
    members: Reserved<(u32, u32)>,
    /// The probe areas of the Survey records with a scout on them, `(record, area)`,
    /// grouped by record in ascending key and in list order within a group.
    probes: Reserved<(u32, ColumnBox)>,
    /// The protect lists of the Defend records, laid out as `probes`.
    protected: Reserved<(u32, BeaconId)>,
    /// Each unit's refuge, in ascending raw unit id; none for one that knows of none.
    refuges: Reserved<(u32, Refuge)>,
}

/// A count of a table's rows as the hash writes it.
fn count(rows: usize) -> u32 {
    // E7: cannot miss: the rows of a table counted in `u32`
    u32::try_from(rows).unwrap_or(u32::MAX)
}

/// Where the rows of `key` are in `rows`, grouped by key in ascending order.
fn span<T>(rows: &[(u32, T)], key: u32) -> core::ops::Range<usize> {
    rows.partition_point(|(by, _)| *by < key)..rows.partition_point(|(by, _)| *by <= key)
}

impl KeptTable {
    /// The tag of the records' block in the state hash, after
    /// [`crate::attack::AttackTable::WAITS_HASH_TAG`]; nothing while there is none.
    pub const HASH_TAG: u8 = 61;
    /// The tag of the refuges' block; nothing while no unit has one.
    pub const REFUGE_HASH_TAG: u8 = 62;
    /// The tag of the block of records whose guards go to look at gunfire, after
    /// [`crate::tables::DefendTable::LOOKS_HASH_TAG`]; nothing while none does.
    pub const LOOKS_HASH_TAG: u8 = 83;

    /// Room for `units` units on records, as many records, since each has one, and as
    /// many refuges; `probes` probe areas; and a protect list of `protected` Stakes a
    /// record.
    pub fn reserve(&mut self, units: u32, probes: u32, protected: u32) {
        let rows = crate::math::index::row(units);
        self.records.reserve_total(rows);
        self.members.reserve_total(rows);
        self.refuges.reserve_total(rows);
        self.probes.reserve_total(crate::math::index::row(probes));
        self.protected
            .reserve_total(crate::math::index::row(units.saturating_mul(protected)));
    }

    /// The records, in ascending key.
    #[must_use]
    pub fn records(&self) -> &[Kept] {
        &self.records
    }

    /// Who is on one, `(unit, record)`, in ascending raw unit id.
    #[must_use]
    pub fn members(&self) -> &[(u32, u32)] {
        &self.members
    }

    /// Each unit's refuge, in ascending raw unit id.
    #[must_use]
    pub fn refuges(&self) -> &[(u32, Refuge)] {
        &self.refuges
    }

    fn at_key(&self, key: u32) -> Result<usize, usize> {
        self.records.binary_search_by_key(&key, |kept| kept.key)
    }

    /// The record of `key`.
    #[must_use]
    pub fn record(&self, key: u32) -> Option<&Kept> {
        self.at_key(key).ok().and_then(|at| self.records.get(at))
    }

    /// The record of `key`, to write.
    pub(crate) fn record_mut(&mut self, key: u32) -> Option<&mut Kept> {
        let at = self.at_key(key).ok()?;
        self.records.get_mut(at)
    }

    /// The units on the record of `key` may say `list`. `false` where there is none.
    pub(crate) fn set_say(&mut self, key: u32, list: crate::say::SayList) -> bool {
        self.record_mut(key).map(|kept| kept.say = list).is_some()
    }

    /// The record the unit of raw id `unit` is on.
    #[must_use]
    pub fn key_of(&self, unit: u32) -> Option<u32> {
        let at = self
            .members
            .binary_search_by_key(&unit, |(unit, _)| *unit)
            .ok()?;
        self.members.get(at).map(|(_, key)| *key)
    }

    /// The probe areas of the record of `key`, in list order.
    pub fn probes_of(&self, key: u32) -> impl Iterator<Item = ColumnBox> + '_ {
        let rows = self.probes.get(span(&self.probes, key));
        rows.into_iter().flatten().map(|(_, area)| *area)
    }

    /// The protect list of the record of `key`, in list order.
    pub fn protected_by(&self, key: u32) -> impl Iterator<Item = BeaconId> + '_ {
        let rows = self.protected.get(span(&self.protected, key));
        rows.into_iter().flatten().map(|(_, stake)| *stake)
    }

    /// How many probe areas the records of `seat` hold: they count in the room its
    /// lists have ([`crate::world::seat_list_room_of`]).
    #[must_use]
    pub fn probes_held(&self, seat: SeatId) -> usize {
        self.probes
            .iter()
            .filter(|(key, _)| self.record(*key).is_some_and(|kept| kept.seat == seat))
            .count()
    }

    /// The refuge of the unit of raw id `unit`.
    #[must_use]
    pub fn refuge_of(&self, unit: u32) -> Option<Refuge> {
        let at = self
            .refuges
            .binary_search_by_key(&unit, |(unit, _)| *unit)
            .ok()?;
        self.refuges.get(at).map(|(_, refuge)| *refuge)
    }

    /// The unit of raw id `unit` knows `refuge`, or none.
    pub(crate) fn set_refuge(&mut self, unit: u32, refuge: Option<Refuge>) {
        let at = self.refuges.binary_search_by_key(&unit, |(unit, _)| *unit);
        match (at, refuge) {
            (Ok(at), Some(refuge)) => {
                if let Some(slot) = self.refuges.get_mut(at) {
                    slot.1 = refuge;
                }
            }
            (Err(at), Some(refuge)) => self.refuges.insert(at, (unit, refuge)),
            (Ok(at), None) => {
                self.refuges.remove(at);
            }
            (Err(_), None) => {}
        }
    }

    /// The lowest number that names no record.
    fn free_key(&self) -> u32 {
        // Ascending, so the first that is not its own place leaves a gap there.
        (0_u32..)
            .zip(self.records.iter())
            .find(|(free, kept)| *free != kept.key)
            .map_or(count(self.records.len()), |(free, _)| free)
    }

    fn has_members(&self, key: u32) -> bool {
        self.members.iter().any(|(_, of)| *of == key)
    }

    fn join(&mut self, unit: u32, key: u32) {
        if let Err(at) = self.members.binary_search_by_key(&unit, |(unit, _)| *unit) {
            self.members.insert(at, (unit, key));
        }
    }

    /// The unit of raw id `unit` is on no record, and one it was the last on goes.
    fn part(&mut self, unit: u32) {
        let Some(key) = self.key_of(unit) else {
            return;
        };
        self.members.retain(|(held, _)| *held != unit);
        if !self.has_members(key) {
            self.drop_record(key);
        }
    }

    fn drop_record(&mut self, key: u32) {
        self.records.retain(|kept| kept.key != key);
        self.members.retain(|(_, of)| *of != key);
        self.probes.retain(|(by, _)| *by != key);
        self.protected.retain(|(by, _)| *by != key);
    }

    /// How many probe areas every record holds.
    pub(crate) fn probe_count(&self) -> usize {
        self.probes.len()
    }

    /// The unit of raw id `unit` fell.
    pub(crate) fn lose(&mut self, unit: u32) {
        self.part(unit);
        self.set_refuge(unit, None);
    }

    /// The hash's blocks: the records, then the refuges.
    pub fn encode(&self, enc: &mut Enc) {
        let place = |enc: &mut Enc, at: [Fx; 3]| {
            for axis in at {
                enc.i32(axis.raw());
            }
        };
        if !self.records.is_empty() {
            enc.u8(Self::HASH_TAG);
            enc.len(count(self.records.len()));
            for kept in &self.records {
                enc.u32(kept.key);
                enc.u32(kept.sender.raw());
                enc.u8(kept.seat.raw());
                enc.u32(kept.bound.raw());
                place(enc, kept.place);
                enc.i32(kept.sphere.raw());
                enc.u8(kept.mandate.id());
                enc.u8(kept.common.roe);
                enc.u8(kept.common.retreat_hp_pct);
                enc.u8(kept.guard.engagement_pct);
                enc.u8(kept.guard.pursue.id());
                enc.u8(kept.guard.pickets);
                enc.bool(kept.guard.escort);
                enc.u32(kept.quarry);
                enc.u8(kept.leg);
            }
            enc.len(count(self.members.len()));
            for (unit, key) in &self.members {
                enc.u32(*unit);
                enc.u32(*key);
            }
            enc.len(count(self.probes.len()));
            for (key, area) in &self.probes {
                enc.u32(*key);
                for axis in area.min_column().into_iter().chain(area.max_column()) {
                    enc.i32(i32::from(axis));
                }
            }
            enc.len(count(self.protected.len()));
            for (key, stake) in &self.protected {
                enc.u32(*key);
                enc.u32(stake.raw());
            }
        }
        // Whose guards go to look, a block of its own that writes nothing while none does
        // (M8's `ears4`).
        let looks = || self.records.iter().filter(|kept| kept.guard.looks);
        if looks().next().is_some() {
            enc.u8(Self::LOOKS_HASH_TAG);
            enc.len(count(looks().count()));
            for kept in looks() {
                enc.u32(kept.key);
            }
        }
        if !self.refuges.is_empty() {
            enc.u8(Self::REFUGE_HASH_TAG);
            enc.len(count(self.refuges.len()));
            for (unit, refuge) in &self.refuges {
                enc.u32(*unit);
                enc.u32(refuge.stake.raw());
                place(enc, refuge.place);
            }
        }
    }
}

/// Everything of `seat` is no more: the seat is out.
pub(crate) fn forget_seat(world: &mut World, seat: SeatId) {
    for row in 0..world.units().ids().len() {
        if world.units().seats().get(row) == Some(&seat.raw())
            && let Some(unit) = world.units().ids().get(row).copied()
        {
            world.kept_mut().lose(unit);
        }
    }
}

/// The kind of the living unit in `row`, but for a commander, which goes by its plan.
fn kind_in(world: &World, row: usize) -> Option<UnitKind> {
    let units = world.units();
    let alive = units.hit_points().get(row)?.is_alive();
    UnitKind::from_id(*units.kinds().get(row)?).filter(|kind| alive && *kind != UnitKind::Commander)
}

/// Whether the unit in `row` goes by the orders of the Stake `beacon`, whose picture is
/// `picture`, and does not hear it: what [`open`] puts on a record. Raiders on a raid
/// go by [`crate::attack::force`]'s.
fn does_not_hear(world: &World, row: usize, beacon: BeaconId, picture: Holder) -> bool {
    let Some(kind) = kind_in(world, row) else {
        return false;
    };
    world.party_of(row) == Some(Party::Stake(beacon))
        && !(kind == UnitKind::Raider && world.attack().row_of(beacon).is_some())
        && !world.unit_in_touch(row, picture)
}

/// How many probe areas a record would hold if the orders of `beacon` changed now. One
/// unit to `meter` a row read.
pub(crate) fn probes_to_keep(world: &World, beacon: BeaconId, meter: &dyn Meter) -> usize {
    let Some(picture) = world.picture_of_beacon(beacon) else {
        return 0;
    };
    // Another writ's scouts look at none, whatever a settings row wrote there.
    let row = world.beacons().row_of(beacon);
    if row.map(|row| world.beacons().mandates().get(row.index()))
        != Ok(Some(&MandateKind::Survey.id()))
    {
        return 0;
    }
    let units = world.units().ids().len();
    meter.rows(units);
    let any = (0..units).any(|row| {
        kind_in(world, row) == Some(UnitKind::Scout) && does_not_hear(world, row, beacon, picture)
    });
    if any {
        meter.rows(world.targets().beacons().len());
        crate::survey::probe_areas(world, Party::Stake(beacon)).count()
    } else {
        0
    }
}

/// The orders of the Stake `beacon` are about to change, or it falls: file them as a
/// record for its units that do not hear, and say its key. `None` where every one of
/// them hears. Called before anything of the orders is written over, and, for a fall,
/// before those at the Stake leave it. What it reads is reported to `meter`.
pub(crate) fn open(world: &mut World, beacon: BeaconId, meter: &dyn Meter) -> Option<u32> {
    // One that stands at the Stake hears what comes, on an older record or not.
    if !world.kept().records().is_empty() {
        meter.rows(world.units().ids().len());
    }
    hear(world, |kept| kept.sender == beacon);
    let picture = world.picture_of_beacon(beacon)?;
    let row = world.beacons().row_of(beacon).ok()?.index();
    let beacons = world.beacons();
    let units = world.units().ids().len();
    meter.rows(units);
    if !(0..units).any(|row| does_not_hear(world, row, beacon, picture)) {
        return None;
    }
    let guard = world.defend().row_of(beacon);
    let key = world.kept().free_key();
    let kept = Kept {
        key,
        sender: beacon,
        seat: SeatId::new(*beacons.seats().get(row)?),
        bound: beacon,
        place: *beacons.positions().get(row)?,
        sphere: world.sphere_radius_of(beacon),
        mandate: MandateKind::from_id(*beacons.mandates().get(row)?)?,
        common: *beacons.commons().get(row)?,
        // E7: rule: a Stake on another writ has no guards to hold settings for
        guard: guard.map_or_else(DefendSettings::default, |row| row.settings),
        quarry: guard.map_or(NO_QUARRY, |row| row.quarry),
        // E7: rule: nor pickets, whose leg is then the first
        leg: guard.map_or(0, |row| row.leg),
        say: beacons.says().get(row)?.units,
    };
    let mut scouts = false;
    meter.rows(units);
    for row in 0..units {
        if does_not_hear(world, row, beacon, picture)
            && let Some(id) = world.units().ids().get(row).copied()
        {
            scouts |=
                kept.mandate == MandateKind::Survey && kind_in(world, row) == Some(UnitKind::Scout);
            world.kept_mut().join(id, key);
        }
    }
    world.file_the_record(kept, scouts, meter);
    Some(key)
}

impl World {
    /// File `kept`, whose units have joined it, with the protect list its Stake holds
    /// and, where it has `scouts`, the probe areas.
    fn file_the_record(&mut self, kept: Kept, scouts: bool, meter: &dyn Meter) {
        let mut table = core::mem::take(self.kept_mut());
        let key = kept.key;
        if let Err(at) = table.at_key(key) {
            table.records.insert(at, kept);
        }
        if scouts {
            meter.rows(self.targets().beacons().len());
            let mut at = span(&table.probes, key).end;
            for area in crate::survey::probe_areas(self, Party::Stake(kept.sender)) {
                table.probes.insert(at, (key, area));
                at = at.saturating_add(1);
            }
        }
        meter.rows(self.defend().protected().len());
        let mut at = span(&table.protected, key).end;
        for stake in self.defend().protected_by(kept.sender) {
            table.protected.insert(at, (key, stake));
            at = at.saturating_add(1);
        }
        *self.kept_mut() = table;
    }
}

/// A visit has written what it says to `beacon`: the units out by orders that say what
/// the Stake's say now, as far as they go by them, are the Stake's again. What it reads
/// is reported to `meter`.
pub(crate) fn settle(world: &mut World, beacon: BeaconId, meter: &dyn Meter) {
    let mut key: u32 = 0;
    // In ascending key, past the ones that go as their last unit leaves them.
    while let Some(kept) = world
        .kept()
        .records()
        .iter()
        .find(|kept| kept.key >= key)
        .copied()
    {
        key = kept.key.saturating_add(1);
        if kept.sender == beacon {
            settle_one(world, &kept, meter);
        }
    }
}

/// [`settle`] for the record `kept`.
fn settle_one(world: &mut World, kept: &Kept, meter: &dyn Meter) {
    let (beacon, key) = (kept.sender, kept.key);
    let Ok(row) = world.beacons().row_of(beacon) else {
        return;
    };
    if world.beacons().mandates().get(row.index()) != Some(&kept.mandate.id()) {
        return;
    }
    let common = world.beacons().commons().get(row.index()).copied();
    let retreat = common.is_some_and(|now| now.retreat_hp_pct != kept.common.retreat_hp_pct);
    let roe = common.is_some_and(|now| now.roe != kept.common.roe);
    let says = world.beacons().says().get(row.index());
    let says = says.is_some_and(|now| now.units != kept.say);
    // What the guards read of the settings; the count of pickets is the Stake's.
    let read = |settings: DefendSettings| {
        (
            settings.engagement_reading(),
            settings.pursue_reading(),
            settings.escort,
            settings.looks,
        )
    };
    let guard = world.defend().row_of(beacon).map(|row| read(row.settings));
    meter.rows(world.defend().protected().len());
    // A Stake that fell is off the live list, and no guard on a record minds it.
    let stands = |stake: &BeaconId| crate::defend::live_beacon_at(world, *stake).is_some();
    let guards = guard.is_some_and(|now| now != read(kept.guard))
        || !world
            .defend()
            .protected_by(beacon)
            .filter(stands)
            .eq(world.kept().protected_by(key).filter(stands));
    meter.rows(world.targets().beacons().len());
    let probes = kept.mandate == MandateKind::Survey
        && !crate::survey::probe_areas(world, Party::Stake(beacon)).eq(world.kept().probes_of(key));
    meter.rows(world.units().ids().len());
    for row in 0..world.units().ids().len() {
        let Some(id) = world.units().ids().get(row).copied() else {
            continue;
        };
        if world.kept().key_of(id) != Some(key) {
            continue;
        }
        let kind = kind_in(world, row);
        let armed = kind.is_some_and(|kind| world.rules().unit(kind).weapon.is_some());
        let own = match kind {
            Some(UnitKind::Raider) => guards,
            Some(UnitKind::Scout) => probes,
            _ => false,
        };
        if !(retreat || says || own || (roe && armed)) {
            world.kept_mut().part(id);
        }
    }
    // Without a scout on it, nobody reads its areas.
    meter.rows(world.units().ids().len());
    let scouts = (0..world.units().ids().len()).any(|row| {
        world.party_of(row) == Some(Party::Kept(key))
            && kind_in(world, row) == Some(UnitKind::Scout)
    });
    if !scouts {
        world.kept_mut().probes.retain(|(by, _)| *by != key);
    }
}

/// The Stake that tells the unit in `row`, on `kept`, how its orders stand now. While
/// the sender stands, any Stake of its group. Once it has fallen, a Stake that speaks
/// for the seat, which knows what it lost, or the one the record has turned to.
fn hears_at(world: &World, kept: &Kept, row: usize) -> Option<BeaconId> {
    if crate::defend::live_beacon_at(world, kept.sender).is_some() {
        let picture = world.picture_of_beacon(kept.sender)?;
        return world.unit_in_touch(row, picture).then_some(kept.sender);
    }
    let bound = crate::defend::live_beacon_at(world, kept.bound);
    let here = world.units().positions().get(row).copied()?;
    if bound.is_some_and(|at| crate::programs::within(here, at, world.arrive_radius())) {
        return Some(kept.bound);
    }
    let stake = world.stake_stood_at(row)?;
    let speaks = world.picture_of_beacon(stake) == Some(Holder::Seat(kept.seat));
    (speaks || stake == kept.bound).then_some(stake)
}

/// Every unit on a record `which` names that hears is a Stake's again: its own Stake's,
/// or, where that fell, the one it hears it at.
fn hear(world: &mut World, which: impl Fn(&Kept) -> bool) {
    if world.kept().records().is_empty() {
        return;
    }
    for row in 0..world.units().ids().len() {
        let Some(Party::Kept(key)) = world.party_of(row) else {
            continue;
        };
        let kept = world.kept().record(key).copied();
        let Some(kept) = kept.filter(|kept| which(kept)) else {
            continue;
        };
        let (Some(at), Some(id)) = (
            hears_at(world, &kept, row),
            world.units().ids().get(row).copied(),
        ) else {
            continue;
        };
        world.kept_mut().part(id);
        if let Some(home) = world.units_mut().homes_mut().get_mut(row) {
            *home = at;
        }
    }
}

/// Bring every record up to date, before the units' programs run: who has heard
/// leaves it, and one whose Stake is gone turns to another ([`turn_to_the_next`]).
pub(crate) fn update(world: &mut World) {
    hear(world, |_| true);
    let mut index: usize = 0;
    while let Some(kept) = world.kept().records().get(index).copied() {
        index = index.saturating_add(1);
        turn_to_the_next(world, kept);
    }
}

/// Units that take a Stake for home that is gone turn to the Stake of their seat's that
/// the one that sees its place empty walks to soonest. They are taken to know which of
/// those stand, as a raid is ([`crate::attack::force`]).
fn turn_to_the_next(world: &mut World, kept: Kept) {
    if crate::defend::live_beacon_at(world, kept.bound).is_some() {
        return;
    }
    let place = Target::beacon(world.rules(), kept.place);
    let party = Party::Kept(kept.key);
    let sees = (0..world.units().ids().len())
        .find(|row| world.is_of_party(*row, party) && world.unit_row_sees(*row, place));
    let from = sees.and_then(|row| world.units().positions().get(row).copied());
    let next = from.and_then(|from| world.nearest_living_beacon(kept.seat, from));
    if let Some(next) = next
        && let Some(at) = crate::defend::live_beacon_at(world, next)
        && let Some(slot) = world.kept_mut().record_mut(kept.key)
    {
        slot.bound = next;
        slot.place = at;
    }
}

impl World {
    /// The record the unit in `row` is on, if it is on one.
    pub(crate) fn kept_of_unit(&self, row: usize) -> Option<&Kept> {
        match self.party_of(row)? {
            Party::Kept(key) => self.kept().record(key),
            Party::Stake(_) | Party::Force(_) => None,
        }
    }

    /// The Stake a unit out by a record takes for home, and where it takes it to stand.
    pub(crate) fn bound_of_unit(&self, row: usize) -> Option<(BeaconId, [Fx; 3])> {
        match self.party_of(row)? {
            Party::Stake(_) => None,
            Party::Force(key) => self
                .attack()
                .force(key)
                .map(|force| (force.bound, force.place)),
            Party::Kept(key) => self.kept().record(key).map(|kept| (kept.bound, kept.place)),
        }
    }

    /// Where the unit in `row` goes home to: where it takes its Stake to stand, or
    /// where its home stands. `None` for a home that does not.
    pub(crate) fn home_place(&self, row: usize) -> Option<[Fx; 3]> {
        match self.bound_of_unit(row) {
            Some((_, place)) => Some(place),
            None => crate::defend::live_beacon_at(self, *self.units().homes().get(row)?),
        }
    }

    /// The picture `party` plans by: its Stake's group's while that stands, and its
    /// seat's once it has fallen.
    pub(crate) fn picture_of_party(&self, party: Party) -> Option<Holder> {
        let (sender, seat) = match party {
            Party::Stake(beacon) => return self.picture_of_beacon(beacon),
            Party::Force(key) => {
                let force = self.attack().force(key)?;
                (force.row.beacon, force.seat)
            }
            Party::Kept(key) => {
                let kept = self.kept().record(key)?;
                (kept.sender, kept.seat)
            }
        };
        crate::defend::live_beacon_at(self, sender)
            .and_then(|_| self.picture_of_beacon(sender))
            .or(Some(Holder::Seat(seat)))
    }

    /// The Stake of the group `holder` with a repair drone that a unit of `seat` at
    /// `from` walks to soonest, ties to the lowest id; `None` where it knows no way to
    /// one.
    pub(crate) fn refuge_in(
        &mut self,
        seat: SeatId,
        holder: Holder,
        from: [Fx; 3],
    ) -> Option<Refuge> {
        let in_group = |world: &World, id: u32| {
            let stake = BeaconId::new(id);
            world.picture_of_beacon(stake) == Some(holder) && world.repairs_at(seat, stake)
        };
        // Nothing to look for, and most groups have none.
        if !self
            .living_beacons_of(seat)
            .any(|(id, _)| in_group(self, id))
        {
            return None;
        }
        // One it knows no way to is none.
        let stake = self.soonest_from(seat, from, |world, add| {
            for (id, at) in world.living_beacons_of(seat) {
                if in_group(world, id) {
                    add(crate::targeting::column_of(at), id);
                }
            }
        })?;
        let stake = BeaconId::new(stake);
        let place = crate::defend::live_beacon_at(self, stake)?;
        Some(Refuge { stake, place })
    }

    /// The unit in `row` leaves a Stake of the group `holder`, or falls hurt at one: it
    /// knows where a repair drone of that group's stands, the one it is already on its
    /// way to or the one it walks to soonest. Where the group has none it keeps what it
    /// knew, unless that was a Stake of this group, which knows better.
    pub(crate) fn hand_the_refuge(&mut self, row: usize, holder: Holder) {
        let (Some(unit), Some(seat), Some(from)) = (
            self.units().ids().get(row).copied(),
            self.units().seats().get(row).copied().map(SeatId::new),
            self.units().positions().get(row).copied(),
        ) else {
            return;
        };
        if kind_in(self, row).is_none() {
            return;
        }
        let held = self.kept().refuge_of(unit);
        let bound = self.units().retreats().get(row).copied();
        let ours = |stake: BeaconId| self.picture_of_beacon(stake) == Some(holder);
        if held.is_some_and(|held| {
            bound == Some(held.stake) && ours(held.stake) && self.repairs_at(seat, held.stake)
        }) {
            return;
        }
        let held = held.filter(|held| !ours(held.stake));
        let refuge = self.refuge_in(seat, holder, from).or(held);
        self.kept_mut().set_refuge(unit, refuge);
    }

    /// The refuge the unit in `row`, of `seat` and at `from`, knows of: in touch, its
    /// group's ([`World::hand_the_refuge`]); in the field, the one it left with, until
    /// it sees that gone or stands there and finds no drone.
    pub(crate) fn known_refuge(
        &mut self,
        row: usize,
        seat: SeatId,
        from: [Fx; 3],
    ) -> Option<Refuge> {
        let unit = self.units().ids().get(row).copied()?;
        if let Some(holder) = self.touched_by(row) {
            self.hand_the_refuge(row, holder);
        }
        let held = self.kept().refuge_of(unit)?;
        let there = crate::programs::within(from, held.place, self.arrive_radius());
        if self.sees_it_gone(row, held) || (there && !self.repairs_at(seat, held.stake)) {
            self.kept_mut().set_refuge(unit, None);
            // The next one it hears of, if it stands where one is told.
            let holder = self.touched_by(row)?;
            let next = self.refuge_in(seat, holder, from);
            self.kept_mut().set_refuge(unit, next);
            return next;
        }
        Some(held)
    }

    /// Whether the unit in `row` sees the place of `refuge` with no Stake on it.
    pub(crate) fn sees_it_gone(&self, row: usize, refuge: Refuge) -> bool {
        crate::defend::live_beacon_at(self, refuge.stake).is_none()
            && self.unit_row_sees(row, Target::beacon(self.rules(), refuge.place))
    }
}

/// The records and the refuges as a snapshot carries them (snapshot version 39).
#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct KeptColumns {
    /// Each [`Kept::key`], ascending.
    pub key: Vec<u32>,
    /// Each [`Kept::sender`].
    pub sender: Vec<u32>,
    /// Each [`Kept::seat`].
    pub seat: Vec<u8>,
    /// Each [`Kept::bound`].
    pub bound: Vec<u32>,
    /// Each [`Kept::place`], three axes a row, raw.
    pub place: Vec<i32>,
    /// Each [`Kept::sphere`], raw.
    pub sphere: Vec<i32>,
    /// Each [`Kept::mandate`]'s id.
    pub mandate: Vec<u8>,
    /// Each `roe`.
    pub roe: Vec<u8>,
    /// Each retreat threshold.
    pub retreat: Vec<u8>,
    /// Each engagement radius, `pursue`, picket count, escort flag and whether a guard
    /// goes to look at gunfire, five a row.
    pub guard: Vec<u8>,
    /// Each [`Kept::quarry`].
    pub quarry: Vec<u32>,
    /// Each [`Kept::leg`].
    pub leg: Vec<u8>,
    /// Who is on a record: the units, ascending.
    pub member: Vec<u32>,
    /// Each of those rows' record.
    pub member_of: Vec<u32>,
    /// The probe areas' records.
    pub probe_by: Vec<u32>,
    /// Each area's lowest and highest columns, four axes a row.
    pub probe: Vec<i16>,
    /// The protect lists' records.
    pub protected_by: Vec<u32>,
    /// Each protected Stake.
    pub protected: Vec<u32>,
    /// The units that know a refuge, ascending.
    pub refuge_of: Vec<u32>,
    /// Each one's Stake.
    pub refuge: Vec<u32>,
    /// Where each stood, three axes a row, raw.
    pub refuge_place: Vec<i32>,
}

/// Whether `ids` ascend, each once.
fn ascending(ids: &[u32]) -> bool {
    ids.windows(2).all(|pair| matches!(pair, [a, b] if a < b))
}

/// Whether `place` is where a Stake can stand, on a map whose last voxel is `last`.
fn on_the_map(place: &[i32; 3], last: [i16; 3]) -> bool {
    let [x, y, z] = place.map(|axis| Fx::from_raw(axis).floor_voxels());
    let [across, down, up] = last.map(i32::from);
    (0..=across).contains(&x) && (0..=down).contains(&y) && (0..=up.saturating_add(1)).contains(&z)
}

impl KeptColumns {
    /// The columns of `table`.
    #[must_use]
    pub fn of(table: &KeptTable) -> KeptColumns {
        let mut out = KeptColumns::default();
        for kept in &table.records {
            out.key.push(kept.key);
            out.sender.push(kept.sender.raw());
            out.seat.push(kept.seat.raw());
            out.bound.push(kept.bound.raw());
            out.place.extend(kept.place.map(Fx::raw));
            out.sphere.push(kept.sphere.raw());
            out.mandate.push(kept.mandate.id());
            out.roe.push(kept.common.roe);
            out.retreat.push(kept.common.retreat_hp_pct);
            let guard = kept.guard;
            out.guard.extend([
                guard.engagement_pct,
                guard.pursue.id(),
                guard.pickets,
                u8::from(guard.escort),
                u8::from(guard.looks),
            ]);
            out.quarry.push(kept.quarry);
            out.leg.push(kept.leg);
        }
        for (unit, key) in &table.members {
            out.member.push(*unit);
            out.member_of.push(*key);
        }
        for (key, area) in &table.probes {
            out.probe_by.push(*key);
            out.probe.extend(area.min_column());
            out.probe.extend(area.max_column());
        }
        for (key, stake) in &table.protected {
            out.protected_by.push(*key);
            out.protected.push(stake.raw());
        }
        for (unit, refuge) in &table.refuges {
            out.refuge_of.push(*unit);
            out.refuge.push(refuge.stake.raw());
            out.refuge_place.extend(refuge.place.map(Fx::raw));
        }
        out
    }

    /// The table these columns describe, on a map whose last voxel is `last`, checked
    /// for what the columns alone say: one length a row, the records in ascending key,
    /// each with a unit on it, orders this build names, and lists of records the file
    /// holds, in order. That a member is a living unit of its record's seat, and that
    /// the ids are ones the match gave, is the snapshot's to check.
    ///
    /// # Errors
    ///
    /// `Err(column)`, naming the column a check refuses.
    pub fn restore(&self, last: [i16; 3]) -> Result<KeptTable, &'static str> {
        self.check_the_shape(last)?;
        let mut table = KeptTable::default();
        self.restore_records(&mut table, last)?;
        self.restore_lists(&mut table)?;
        Ok(table)
    }

    /// Every column is the length its rows make it, and every list is in order and of
    /// records the file holds.
    fn check_the_shape(&self, last: [i16; 3]) -> Result<(), &'static str> {
        let n = self.key.len();
        let lengths = [
            self.sender.len(),
            self.seat.len(),
            self.bound.len(),
            self.sphere.len(),
            self.mandate.len(),
            self.roe.len(),
            self.retreat.len(),
            self.quarry.len(),
            self.leg.len(),
        ];
        if lengths.iter().any(|len| *len != n)
            || Some(self.place.len()) != n.checked_mul(3)
            || Some(self.guard.len()) != n.checked_mul(5)
            || !ascending(&self.key)
        {
            return Err("kept_row");
        }
        let known = |key: &u32| self.key.binary_search(key).is_ok();
        let listed = |by: &[u32]| by.is_sorted() && by.iter().all(known);
        if self.member.len() != self.member_of.len()
            || !ascending(&self.member)
            || !self.member_of.iter().all(known)
            || !self.key.iter().all(|key| self.member_of.contains(key))
        {
            return Err("kept_member");
        }
        if !listed(&self.probe_by) || Some(self.probe.len()) != self.probe_by.len().checked_mul(4) {
            return Err("kept_probe");
        }
        if !listed(&self.protected_by) || self.protected.len() != self.protected_by.len() {
            return Err("kept_protected");
        }
        let places = self.refuge_place.as_chunks::<3>().0;
        if !ascending(&self.refuge_of)
            || self.refuge.len() != self.refuge_of.len()
            || Some(self.refuge_place.len()) != self.refuge_of.len().checked_mul(3)
            || !places.iter().all(|place| on_the_map(place, last))
        {
            return Err("kept_refuge");
        }
        Ok(())
    }

    /// The records.
    fn restore_records(&self, table: &mut KeptTable, last: [i16; 3]) -> Result<(), &'static str> {
        let who = self.key.iter().zip(&self.sender).zip(&self.seat);
        let home = self.bound.iter().zip(self.place.as_chunks::<3>().0);
        let how = self.mandate.iter().zip(&self.roe).zip(&self.retreat);
        let guards = self.guard.as_chunks::<5>().0.iter();
        let state = self.sphere.iter().zip(&self.quarry).zip(&self.leg);
        for (
            ((((key, sender), seat), (bound, place)), ((mandate, roe), retreat)),
            (guard, state),
        ) in who.zip(home).zip(how).zip(guards.zip(state))
        {
            let ((sphere, quarry), leg) = state;
            let [engagement_pct, pursue, pickets, escort, looks] = *guard;
            let (Some(mandate), Some(pursue)) =
                (MandateKind::from_id(*mandate), Pursue::from_id(pursue))
            else {
                return Err("kept_orders");
            };
            // A Defend writ's settings and state are no other writ's.
            let guards = *guard != [0; 5] || *quarry != NO_QUARRY || *leg != 0;
            if crate::world::Roe::of_setting(*roe, mandate).is_none()
                || *retreat > 100
                || engagement_pct > 100
                || escort > 1
                || looks > 1
                || *leg >= crate::defend::PICKET_LEGS
                || (guards && mandate != MandateKind::Defend)
            {
                return Err("kept_orders");
            }
            if !on_the_map(place, last) || *sphere < 0 {
                return Err("kept_place");
            }
            table.records.push(Kept {
                key: *key,
                sender: BeaconId::new(*sender),
                seat: SeatId::new(*seat),
                bound: BeaconId::new(*bound),
                place: place.map(Fx::from_raw),
                sphere: Fx::from_raw(*sphere),
                mandate,
                common: Common {
                    roe: *roe,
                    retreat_hp_pct: *retreat,
                },
                guard: DefendSettings {
                    engagement_pct,
                    pursue,
                    pickets,
                    escort: escort == 1,
                    looks: looks == 1,
                },
                quarry: *quarry,
                leg: *leg,
                say: crate::say::SayList::SILENT,
            });
        }
        Ok(())
    }

    /// Who is on them, their lists, and the refuges.
    fn restore_lists(&self, table: &mut KeptTable) -> Result<(), &'static str> {
        let areas = self.probe.as_chunks::<4>().0;
        let places = self.refuge_place.as_chunks::<3>().0;
        let writ = |key: &u32| table.record(*key).map(|kept| kept.mandate);
        if !self
            .probe_by
            .iter()
            .all(|by| writ(by) == Some(MandateKind::Survey))
        {
            return Err("kept_probe");
        }
        if !self
            .protected_by
            .iter()
            .all(|by| writ(by) == Some(MandateKind::Defend))
        {
            return Err("kept_protected");
        }
        for (key, [lx, ly, hx, hy]) in self.probe_by.iter().zip(areas) {
            let area = ColumnBox::new([*lx, *ly], [*hx, *hy]).ok_or("kept_probe")?;
            table.probes.push((*key, area));
        }
        let member = self.member.iter().copied();
        table.members = member.zip(self.member_of.iter().copied()).collect();
        let stakes = self.protected.iter().copied().map(BeaconId::new);
        table.protected = self.protected_by.iter().copied().zip(stakes).collect();
        let refuges = self.refuge.iter().zip(places).map(|(stake, place)| Refuge {
            stake: BeaconId::new(*stake),
            place: place.map(Fx::from_raw),
        });
        table.refuges = self.refuge_of.iter().copied().zip(refuges).collect();
        Ok(())
    }
}
