// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a Stake and its units may say by radio (M8's `voice2a`; `gp.v1.SayRow`;
//! `docs/design/m8-plan-voices.md`, section 3).
//!
//! Two lists on a Stake ([`Says`]), its own and its units'. A list that is empty is
//! silence, which is how every Stake starts. A change of writ leaves both as they are.
//! A unit in the field goes by the list it left with, which its record keeps
//! ([`World::say_of_unit`]).

use crate::air::Loudness;
use crate::attack::Party;
use crate::encoding::Enc;
use crate::interpreter::StepFailure;
use crate::radio::{KINDS, RadioRows};
use crate::seams::Meter;
use crate::tables::{BeaconId, UnitKind};
use crate::world::World;

/// The entries a list has room for: one of each kind.
pub const SAY_ROOM: usize = crate::math::index::row(KINDS);

/// A kind of news a set may say (`gp.v1.SayRow.What`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum What {
    /// An enemy, by its own machines' eyes or a Sensor Spire's pulse.
    EnemyNear,
    /// It was hit.
    UnderAttack,
    /// A cable of its seat's was found cut.
    CableCut,
    /// Its Attack target was seen gone.
    TargetGone,
    /// An armed enemy has its seat's Keybearer in range, both in sight.
    CommanderHunted,
}

impl What {
    /// Every kind, in id order.
    pub const ALL: [What; SAY_ROOM] = [
        What::EnemyNear,
        What::UnderAttack,
        What::CableCut,
        What::TargetGone,
        What::CommanderHunted,
    ];

    /// Its id, the schema's.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            What::EnemyNear => 1,
            What::UnderAttack => 2,
            What::CableCut => 3,
            What::TargetGone => 4,
            What::CommanderHunted => 5,
        }
    }

    /// The kind `id` names.
    #[must_use]
    pub fn from_id(id: u8) -> Option<What> {
        What::ALL.into_iter().find(|what| what.id() == id)
    }

    /// What a set says by news of `kind`, where it says such news.
    pub(crate) const fn by_radio(kind: crate::news::NewsKind) -> Option<What> {
        use crate::news::NewsKind;
        match kind {
            NewsKind::UnderAttack => Some(What::UnderAttack),
            NewsKind::TargetGone => Some(What::TargetGone),
            NewsKind::Hunted => Some(What::CommanderHunted),
            NewsKind::CableCut => Some(What::CableCut),
            NewsKind::HandSeen | NewsKind::Lost => None,
        }
    }

    /// Its name in the schema.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            What::EnemyNear => "ENEMY_NEAR",
            What::UnderAttack => "UNDER_ATTACK",
            What::CableCut => "CABLE_CUT",
            What::TargetGone => "TARGET_GONE",
            What::CommanderHunted => "COMMANDER_HUNTED",
        }
    }
}

/// Whom an entry is meant to reach, and so how loud it is said
/// (`gp.v1.SayRow.ForWhom`). `CALL` and `SHOUT` are refused at the seal until they have
/// an effect ([`crate::interpreter::REFUSE_SAY_LOUD`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ForWhom {
    /// Friends close by.
    Murmur,
}

impl ForWhom {
    /// Its id, the schema's.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            ForWhom::Murmur => 1,
        }
    }

    /// The one `id` names.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<ForWhom> {
        match id {
            1 => Some(ForWhom::Murmur),
            _ => None,
        }
    }

    /// How loud it is said.
    #[must_use]
    pub const fn loudness(self, rows: &RadioRows) -> Loudness {
        match self {
            ForWhom::Murmur => rows.murmur,
        }
    }
}

/// When an entry is said (`gp.v1.SayRow.When`). `FROM_COVER` is refused at the seal until
/// it has an effect ([`crate::interpreter::REFUSE_SAY_FROM_COVER`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    /// On the first beat the set may use.
    AtOnce,
    /// Never by radio.
    OnlyAtHome,
}

impl When {
    /// Its id, the schema's.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            When::AtOnce => 1,
            When::OnlyAtHome => 2,
        }
    }

    /// The one `id` names.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<When> {
        match id {
            1 => Some(When::AtOnce),
            2 => Some(When::OnlyAtHome),
            _ => None,
        }
    }
}

/// One entry of a list (`gp.v1.SayRow.Entry`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SayEntry {
    /// Which news.
    pub what: What,
    /// Whom it is meant to reach.
    pub for_whom: ForWhom,
    /// When it is said.
    pub when: When,
}

/// An entry as the hash and the snapshot write it: the three ids.
pub type EntryRow = (u8, u8, u8);

impl SayEntry {
    const fn row(self) -> EntryRow {
        (self.what.id(), self.for_whom.id(), self.when.id())
    }

    fn read((what, for_whom, when): EntryRow) -> Option<SayEntry> {
        Some(SayEntry {
            what: What::from_id(what)?,
            for_whom: ForWhom::from_id(for_whom)?,
            when: When::from_id(when)?,
        })
    }
}

/// What one set may say, first first, each kind once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SayList {
    /// The entries, with no gap before the last.
    entries: [Option<SayEntry>; SAY_ROOM],
}

impl SayList {
    /// Silence.
    pub const SILENT: SayList = SayList {
        entries: [None; SAY_ROOM],
    };

    /// The entries, in order.
    pub fn entries(&self) -> impl Iterator<Item = SayEntry> + '_ {
        self.entries.iter().flatten().copied()
    }

    /// Whether it says nothing.
    #[must_use]
    pub const fn is_silent(&self) -> bool {
        matches!(self.entries, [None, ..])
    }

    /// `entry` at the end.
    ///
    /// # Errors
    ///
    /// The kind, where the list has one of it already. So no list is ever too long.
    pub fn add(&mut self, entry: SayEntry) -> Result<(), What> {
        if self.entries().any(|held| held.what == entry.what) {
            return Err(entry.what);
        }
        match self.entries.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => {
                *slot = Some(entry);
                Ok(())
            }
            // E7: cannot miss: a list with a room for each kind and none of this one
            None => Err(entry.what),
        }
    }

    fn rows(&self) -> Vec<EntryRow> {
        self.entries().map(SayEntry::row).collect()
    }

    fn read(rows: &[EntryRow]) -> Option<SayList> {
        let mut list = SayList::SILENT;
        for row in rows {
            list.add(SayEntry::read(*row)?).ok()?;
        }
        Some(list)
    }

    fn encode(&self, enc: &mut Enc) {
        enc.len(count(self.entries().count()));
        for entry in self.entries() {
            let (what, for_whom, when) = entry.row();
            enc.u8(what);
            enc.u8(for_whom);
            enc.u8(when);
        }
    }
}

/// What a Stake and its units may say.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Says {
    /// The Stake's own list.
    pub stake: SayList,
    /// Its units'.
    pub units: SayList,
}

impl Says {
    /// Silence, how every Stake starts.
    pub const SILENT: Says = Says {
        stake: SayList::SILENT,
        units: SayList::SILENT,
    };
}

fn count(rows: usize) -> u32 {
    // E7: cannot miss: the rows of a table counted in `u32`
    u32::try_from(rows).unwrap_or(u32::MAX)
}

/// Every list that is not silence, as the snapshot carries them.
#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SayColumns {
    /// Each Stake with something in a list: its beacon row, its own list and its
    /// units', ascending.
    pub stakes: Vec<(u32, Vec<EntryRow>, Vec<EntryRow>)>,
    /// Each record of orders kept ([`crate::kept::Kept::key`]) with a list, ascending.
    pub kept: Vec<(u32, Vec<EntryRow>)>,
    /// Each Attack Stake, by id, whose force goes by orders of its own
    /// ([`crate::attack::Orders`]) with a list, ascending.
    pub raids: Vec<(u32, Vec<EntryRow>)>,
    /// Each force out by a record of its own ([`crate::attack::Force::key`]) with a
    /// list, ascending.
    pub forces: Vec<(u32, Vec<EntryRow>)>,
}

impl SayColumns {
    /// What `world` holds.
    #[must_use]
    pub fn of(world: &World) -> SayColumns {
        let list = |(key, list): (u32, SayList)| (key, list.rows());
        SayColumns {
            stakes: of_stakes(world)
                .map(|(row, says)| (row, says.stake.rows(), says.units.rows()))
                .collect(),
            kept: of_kept(world).map(list).collect(),
            raids: of_raids(world).map(list).collect(),
            forces: of_forces(world).map(list).collect(),
        }
    }

    /// Lay the lists into the tables of the same save.
    ///
    /// # Errors
    ///
    /// The column of a list no run keeps: one out of order, of a Stake that does not
    /// stand or of orders nobody goes by, an empty one, or one that names a kind twice or
    /// a value this build does not know.
    pub fn restore(
        &self,
        beacons: &mut crate::tables::BeaconTable,
        kept: &mut crate::kept::KeptTable,
        attack: &mut crate::attack::AttackTable,
    ) -> Result<(), &'static str> {
        if !self
            .stakes
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.0 < b.0))
        {
            return Err("say_stake");
        }
        for (row, stake, units) in &self.stakes {
            let index = crate::math::index::row(*row);
            let says = SayList::read(stake)
                .zip(SayList::read(units))
                .map(|(stake, units)| Says { stake, units })
                .filter(|says| *says != Says::SILENT && beacons.stands(index));
            let slot = beacons.says_mut().get_mut(index);
            *slot.ok_or("say_stake")? = says.ok_or("say_stake")?;
        }
        lay(&self.kept, "say_kept", |key, list| kept.set_say(key, list))?;
        lay(&self.raids, "say_raid", |beacon, list| {
            attack.set_orders_say(Party::Stake(BeaconId::new(beacon)), list)
        })?;
        lay(&self.forces, "say_force", |key, list| {
            attack.set_orders_say(Party::Force(key), list)
        })
    }
}

/// Give each of `lists` to `put`, which says whether anything of that key keeps one.
fn lay(
    lists: &[(u32, Vec<EntryRow>)],
    what: &'static str,
    mut put: impl FnMut(u32, SayList) -> bool,
) -> Result<(), &'static str> {
    if !lists
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if a.0 < b.0))
    {
        return Err(what);
    }
    for (key, rows) in lists {
        let list = SayList::read(rows).filter(|list| !list.is_silent());
        if !put(*key, list.ok_or(what)?) {
            return Err(what);
        }
    }
    Ok(())
}

fn of_stakes(world: &World) -> impl Iterator<Item = (u32, Says)> + '_ {
    let rows = (0_u32..).zip(world.beacons().says().iter().copied());
    rows.filter(|(_, says)| *says != Says::SILENT)
}

fn of_kept(world: &World) -> impl Iterator<Item = (u32, SayList)> + '_ {
    let records = world.kept().records().iter();
    records
        .map(|kept| (kept.key, kept.say))
        .filter(|(_, list)| !list.is_silent())
}

fn of_raids(world: &World) -> impl Iterator<Item = (u32, SayList)> + '_ {
    let rows = world.attack().rows().iter();
    rows.filter_map(|row| Some((row.beacon.raw(), row.orders?.say)))
        .filter(|(_, list)| !list.is_silent())
}

fn of_forces(world: &World) -> impl Iterator<Item = (u32, SayList)> + '_ {
    let forces = world.attack().forces().iter();
    forces
        .filter_map(|force| Some((force.key(), force.row.orders?.say)))
        .filter(|(_, list)| !list.is_silent())
}

/// The hash tag of what may be said.
pub const SAY_HASH_TAG: u8 = 97;

impl World {
    /// Write what the Stake in `row` and its units may say, as a committed `set_say` row
    /// does. Its units that do not hear go on by the list they left with, which a record
    /// keeps ([`crate::kept`], [`crate::attack::Orders`]); what that reads is reported to
    /// `meter`.
    ///
    /// # Errors
    ///
    /// [`StepFailure::BeaconGone`] for a row that holds no standing Stake, and
    /// [`StepFailure::TargetsUnwritten`] where its seat has no room left for the probe
    /// areas its scouts would leave with. Neither writes anything.
    pub(crate) fn set_beacon_say(
        &mut self,
        row: usize,
        says: Says,
        meter: &dyn Meter,
    ) -> Result<(), StepFailure> {
        if !self.beacons().stands(row) {
            return Err(StepFailure::BeaconGone);
        }
        let id = self.beacons().ids().get(row).copied().map(BeaconId::new);
        let now = self.beacons().says().get(row).copied();
        let (Some(beacon), Some(now)) = (id, now) else {
            return Err(StepFailure::BeaconGone);
        };
        let tells = now.units != says.units;
        if tells {
            self.room_to_leave_by(beacon, meter)?;
            crate::attack::keep_the_orders(self, beacon, meter);
            crate::kept::open(self, beacon, meter);
        }
        if let Some(slot) = self.beacons_mut().says_mut().get_mut(row) {
            *slot = says;
        }
        if tells {
            crate::attack::settle_the_orders(self, beacon, meter);
            crate::kept::settle(self, beacon, meter);
        }
        Ok(())
    }

    /// Whether the seat of `beacon` has room for the probe areas its scouts leave with if
    /// its orders change and none of its lists do.
    fn room_to_leave_by(&self, beacon: BeaconId, meter: &dyn Meter) -> Result<(), StepFailure> {
        let left = crate::kept::probes_to_keep(self, beacon, meter);
        if left == 0 {
            return Ok(());
        }
        meter.rows(self.kept().probe_count());
        let held = self.kept().probes_held(self.seat_of_beacon(beacon));
        self.check_list_room(
            beacon,
            None::<core::iter::Empty<crate::world::BuildEntry>>,
            left.saturating_add(held),
            &core::iter::empty::<crate::tables::TargetKind>(),
            meter,
        )
        .map_err(|_| StepFailure::TargetsUnwritten)
    }

    /// Set what `beacon` and its units may say directly, as a committed `set_say` row of
    /// its seat's would.
    ///
    /// Fixture API, like [`World::set_kin_tag_directly`]: a visit sets it, and nothing
    /// outside a test or a scenario fixture may call this.
    ///
    /// # Errors
    ///
    /// The row's own refusals ([`World::set_beacon_say`]).
    pub fn set_say_directly(&mut self, beacon: BeaconId, says: Says) -> Result<(), StepFailure> {
        let row = self.beacons().row_of(beacon);
        let row = row.map_err(|_| StepFailure::BeaconGone)?;
        self.set_beacon_say(row.index(), says, &())
    }

    /// The list the unit in `row` goes by: the one it left with where its Stake has
    /// another now, and its Stake's otherwise. The Keybearer's is its core's. `None` for
    /// a unit whose Stake is gone and that is on no record.
    #[must_use]
    pub fn say_of_unit(&self, row: usize) -> Option<SayList> {
        let party = self.party_of(row)?;
        if let Party::Kept(key) = party {
            return self.kept().record(key).map(|kept| kept.say);
        }
        if self.units().kinds().get(row) == Some(&UnitKind::Raider.id())
            && let Some(orders) = self.attack().raid_of(party).and_then(|raid| raid.orders)
        {
            return Some(orders.say);
        }
        let stake = self.beacons().row_of(self.sender_of(row)?).ok()?;
        self.beacons()
            .says()
            .get(stake.index())
            .map(|says| says.units)
    }

    /// Every list that is not silence, in a block that is not there while none is
    /// (decisions-log item 136's block rule).
    pub(crate) fn encode_says(&self, enc: &mut Enc) {
        let lists = || of_kept(self).chain(of_raids(self)).chain(of_forces(self));
        if of_stakes(self).next().is_none() && lists().next().is_none() {
            return;
        }
        enc.u8(SAY_HASH_TAG);
        enc.len(count(of_stakes(self).count()));
        for (row, says) in of_stakes(self) {
            enc.u32(row);
            says.stake.encode(enc);
            says.units.encode(enc);
        }
        let put = |enc: &mut Enc, lists: &mut dyn Iterator<Item = (u32, SayList)>, held: usize| {
            enc.len(count(held));
            for (key, list) in lists {
                enc.u32(key);
                list.encode(enc);
            }
        };
        put(enc, &mut of_kept(self), of_kept(self).count());
        put(enc, &mut of_raids(self), of_raids(self).count());
        put(enc, &mut of_forces(self), of_forces(self).count());
    }
}
