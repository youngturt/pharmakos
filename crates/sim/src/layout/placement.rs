// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The view a layout is placed through: the world as a private field, and the
//! reads and constructors placement uses, nothing else. Its parent module,
//! the placement itself, cannot reach the field (a parent does not see a
//! child's private items), so it cannot mark a chunk or a cluster or open a
//! tick: the state the snapshot's door reads is out of its reach by type.

use crate::attack::AttackSettings;
use crate::math::fixed::Fx;
use crate::rules::RulesTable;
use crate::seams::MandateKind;
use crate::tables::{
    BeaconId, BeaconTable, QuarterTurns, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use crate::world::{PlaceRefused, World};

/// A world held for one lobby layout (see the module docs).
#[derive(Debug)]
pub(crate) struct Placement<'w> {
    world: &'w mut World,
}

impl<'w> Placement<'w> {
    /// The view of `world`, for the snapshot's door to hand placement.
    pub(crate) const fn new(world: &'w mut World) -> Placement<'w> {
        Placement { world }
    }

    /// How many seats the match has.
    pub(crate) const fn seat_count(&self) -> u32 {
        self.world.seats().len()
    }

    /// Each seat's share of the world's beacon rows.
    pub(crate) const fn beacon_share(&self) -> u32 {
        self.world.beacon_share()
    }

    /// The most beacons the world holds.
    pub(crate) const fn beacon_limit(&self) -> u32 {
        self.world.beacon_limit()
    }

    /// The beacons, to read.
    pub(crate) const fn beacons(&self) -> &BeaconTable {
        self.world.beacons()
    }

    /// The rules table.
    pub(crate) const fn rules(&self) -> &RulesTable {
        self.world.rules()
    }

    /// The point a walker stands at on column `(x, y)`.
    pub(crate) fn standing(&self, x: i32, y: i32) -> Option<[Fx; 3]> {
        self.world.land().standing(x, y)
    }

    /// The units `seat` holds.
    pub(crate) fn units_held_by(&self, seat: SeatId) -> u32 {
        self.world.units_held_by(seat)
    }

    /// The units `seat` may hold.
    pub(crate) fn unit_room_of(&self, seat: SeatId) -> u32 {
        self.world.unit_room_of(seat)
    }

    /// Place a beacon, as play's deploy does.
    pub(crate) fn place_beacon(
        &mut self,
        seat: SeatId,
        at: [Fx; 3],
        mandate: MandateKind,
    ) -> Result<BeaconId, PlaceRefused> {
        self.world.place_beacon(seat, at, mandate)
    }

    /// Write an Attack beacon's settings, with no avoid areas, and tell its group
    /// where the Stake it is pinned to stands, as the commander that gives the
    /// order in play does ([`World::set_attack_settings`]).
    pub(crate) fn set_attack(&mut self, beacon: BeaconId, settings: AttackSettings) -> bool {
        let set = self.world.set_attack(beacon, settings, &[]);
        if set && let crate::attack::Aim::Beacon(target) = settings.aim {
            self.world.tell_where_it_stands(beacon, target);
        }
        set
    }

    /// Each seat's share of the world's structure rows.
    pub(crate) const fn structure_share(&self) -> u32 {
        crate::world::room_per_seat(crate::world::STRUCTURE_TABLE_ROOM, self.world.seats().len())
    }

    /// The structures `seat` holds.
    pub(crate) fn structures_held_by(&self, seat: SeatId) -> u32 {
        self.world.structures_held_by(seat)
    }

    /// Whether a building stands on the column `(x, y)`, whoever's it is: the
    /// sim's own rule, one building to a column (decisions-log item 246).
    pub(crate) fn building_on(&self, x: i32, y: i32) -> bool {
        self.world.land().building_on(x, y)
    }

    /// The seat's core, as the grid names it.
    pub(crate) fn core_of(&self, seat: SeatId) -> Option<BeaconId> {
        crate::power::core_of(self.world, seat)
    }

    /// Whether a Resonance Spire stands homed to `beacon`.
    pub(crate) fn spire_on(&self, beacon: BeaconId) -> bool {
        self.world.spire_on(beacon)
    }

    /// The cards the rote table holds.
    pub(crate) fn rotes_held(&self) -> usize {
        self.world.rotes().rows().len()
    }

    /// The cards installed at `beacon` for `machine`.
    pub(crate) fn rote_cards_at(&self, beacon: BeaconId, machine: crate::rote::Machine) -> usize {
        self.world.rotes().installed(beacon, machine).count()
    }

    /// The most cards the rote table holds.
    pub(crate) fn rote_room(&self) -> usize {
        self.world.rotes().room()
    }

    /// Raise a finished structure, facing `facing`, as
    /// [`World::raise_structure`] does.
    pub(crate) fn raise_structure(
        &mut self,
        seat: SeatId,
        home: BeaconId,
        kind: StructureKind,
        at: [Fx; 3],
        facing: QuarterTurns,
    ) -> Option<StructureId> {
        let id = self.world.raise_structure(seat, home, kind, at)?;
        self.world.turn_structure(id, facing).then_some(id)
    }

    /// Install a rote at a beacon, as an `install_rote` row does.
    pub(crate) fn install_rote(
        &mut self,
        beacon: BeaconId,
        machine: crate::rote::Machine,
        cards: &[crate::rote::Card],
    ) -> Result<(), crate::rote::RoteRefusal> {
        self.world.install_rote(beacon, machine, cards)
    }

    /// Grant `seat` `licence` as held from round 1, the lobby's round: `false`
    /// when the seat holds it already or the table names no such licence.
    pub(crate) fn grant_licence(
        &mut self,
        seat: SeatId,
        licence: pharmakos_proto::gp::v1::Licence,
    ) -> bool {
        self.world.licences_mut().award(seat, licence, 1)
    }

    /// Fabricate a unit at a beacon, as a factory does.
    pub(crate) fn fabricate(
        &mut self,
        seat: SeatId,
        beacon: BeaconId,
        kind: UnitKind,
    ) -> Option<UnitId> {
        self.world.fabricate(seat, beacon, kind, false)
    }
}
