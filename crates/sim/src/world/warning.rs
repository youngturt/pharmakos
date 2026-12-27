// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What word a seat had of the unit that took a Stake or a licensed building of
//! its ([`crate::warning`]; M7's `sense1d-pulse`; `docs/design/sensing.md`,
//! section 6).

use super::{STRUCTURE_TABLE_ROOM, World};
use crate::knowledge::AssetId;
use crate::picture::{Holder, Notice};
use crate::sight::Sensor;
use crate::tables::{BeaconId, SeatId, StructureId, StructureKind, UnitId};
use crate::warning::WarningTable;

/// The table a match of `seats` seats keeps: a row for each of `units` units
/// beside each of `beacons` Stakes and each structure that can stand at once.
pub(crate) fn warnings_of(seats: u32, units: u32, beacons: u32) -> WarningTable {
    let watchers = beacons.saturating_add(STRUCTURE_TABLE_ROOM);
    WarningTable::with_room(seats, watchers.saturating_mul(units))
}

/// A Stake or a licensed building whose fall can earn the Sensor Spire's
/// licence.
struct Watcher {
    asset: AssetId,
    seat: SeatId,
    /// Its own eyes, `None` while it has none.
    sensor: Option<Sensor>,
    /// Whose picture its own looks go to.
    holder: Option<Holder>,
}

impl World {
    /// Each seat's warnings ([`crate::warning`]).
    #[must_use]
    pub const fn warnings(&self) -> &WarningTable {
        &self.warnings
    }

    /// The warnings, to write: the settlement takes them ([`crate::licence`]).
    pub(crate) const fn warnings_mut(&mut self) -> &mut WarningTable {
        &mut self.warnings
    }

    /// An empty table of warnings with this world's own room, for a restore to
    /// fill.
    pub(crate) fn warnings_room(&self) -> WarningTable {
        warnings_of(self.seats.len(), self.unit_limit, self.beacon_limit)
    }

    /// Bring the warnings up to date: once a decision interval, once the units
    /// have reported and before any look of the tick is written
    /// ([`crate::survey::record_sightings`]). Allocates nothing.
    pub(crate) fn keep_warnings(&mut self) {
        let now = self.tick.raw();
        let mut table = core::mem::take(&mut self.warnings);
        let mut found = core::mem::take(self.sight_rows_mut());
        let beacons = crate::math::index::row(self.beacons.len());
        let structures = crate::math::index::row(self.structures.len());
        for at in 0..beacons.saturating_add(structures) {
            let watcher = match at.checked_sub(beacons) {
                None => self.watching_stake(at),
                Some(row) => self.watching_structure(row),
            };
            let Some(watcher) = watcher else {
                continue;
            };
            let asset = watcher.asset.raw();
            let begun = table.next_row();
            if let Some(sensor) = watcher.sensor {
                self.units_within(sensor.centre, sensor.radius, &mut found);
                for row in &found {
                    if let Some(unit) = self.enemy_in_sight(&sensor, row.index()) {
                        table.see((asset, unit.raw()), now, || {
                            self.pictured(watcher.seat, watcher.holder, unit)
                        });
                    }
                }
            }
            table.keep_out_of_sight(
                (asset, begun),
                now,
                |unit| self.unit_lives(unit),
                |out| crate::attack::fresh(self, out),
            );
        }
        table.finish();
        found.clear();
        *self.sight_rows_mut() = found;
        self.warnings = table;
    }

    /// The Stake in `row`, while it stands and is a seat's.
    fn watching_stake(&self, row: usize) -> Option<Watcher> {
        if !self.beacons.hit_points().get(row)?.is_alive() {
            return None;
        }
        let id = BeaconId::new(*self.beacons.ids().get(row)?);
        let seat = SeatId::new(*self.beacons.seats().get(row)?);
        let asset = AssetId::of_beacon(id).ok()?;
        seat.is_some().then(|| Watcher {
            asset,
            seat,
            sensor: self.sensor_of(asset),
            holder: self.holder_of_beacon_row(row),
        })
    }

    /// The structure in `row`, while it stands, is a seat's and is of a licensed
    /// kind, finished or going up.
    fn watching_structure(&self, row: usize) -> Option<Watcher> {
        if !self.structures.hit_points().get(row)?.is_alive() {
            return None;
        }
        StructureKind::from_id(*self.structures.kinds().get(row)?)?.licence()?;
        let id = StructureId::new(*self.structures.ids().get(row)?);
        let seat = SeatId::new(*self.structures.seats().get(row)?);
        let asset = AssetId::of_structure(id).ok()?;
        seat.is_some().then(|| Watcher {
            asset,
            seat,
            sensor: self.sensor_of(asset),
            holder: self.holder_of_structure_row(row),
        })
    }

    /// The living enemy unit in unit row `row`, when `sensor` sees it.
    fn enemy_in_sight(&self, sensor: &Sensor, row: usize) -> Option<AssetId> {
        let seat = SeatId::new(*self.units.seats().get(row)?);
        let enemy = seat.is_some() && seat != sensor.seat;
        if !enemy || !self.units.hit_points().get(row)?.is_alive() {
            return None;
        }
        let target = self.unit_target(row)?;
        let id = AssetId::of_unit(UnitId::new(*self.units.ids().get(row)?)).ok()?;
        self.sensor_sees(sensor, target).then_some(id)
    }

    /// Whether the unit `unit` names ([`AssetId::raw`]) is alive.
    fn unit_lives(&self, unit: u32) -> bool {
        self.units
            .row_of(UnitId::new(AssetId::new(unit).index()))
            .ok()
            .and_then(|row| self.units.hit_points().get(row.index()))
            .is_some_and(|hp| hp.is_alive())
    }

    /// What `seat`, and the group `holder` is, were told of `unit`, as far as
    /// either picture keeps it ([`World::notices_of`]).
    fn pictured(
        &self,
        seat: SeatId,
        holder: Option<Holder>,
        unit: AssetId,
    ) -> impl Iterator<Item = Notice> + use<> {
        let group = holder.map(|holder| self.notices_of(holder, unit.raw()));
        self.notices_of(Holder::Seat(seat), unit.raw())
            .chain(group.into_iter().flatten())
    }

    /// `fallen`, `seat`'s, was killed by a shot of `killer`'s, of the seat
    /// `by`. Where it is a Stake or a licensed building, `killer` is an enemy
    /// unit, and no word of it came in time ([`crate::warning`]), the seat has
    /// earned the Sensor Spire's licence, which it is awarded at the settlement.
    ///
    /// Called as the damage lands, while the pictures and the Stake's group are
    /// as they were.
    pub(super) fn note_a_fall(
        &mut self,
        fallen: AssetId,
        seat: SeatId,
        (by, killer): (SeatId, AssetId),
    ) {
        if killer.tag() != AssetId::TAG_UNIT || by == seat || !self.seat_can_earn(seat) {
            return;
        }
        let holder = match fallen.tag() {
            AssetId::TAG_BEACON => self
                .beacons
                .row_of(BeaconId::new(fallen.index()))
                .ok()
                .and_then(|row| self.holder_of_beacon_row(row.index())),
            AssetId::TAG_STRUCTURE => {
                let Ok(row) = self.structures.row_of(StructureId::new(fallen.index())) else {
                    return;
                };
                let kind = self.structures.kinds().get(row.index()).copied();
                if kind
                    .and_then(StructureKind::from_id)
                    .and_then(StructureKind::licence)
                    .is_none()
                {
                    return;
                }
                self.holder_of_structure_row(row.index())
            }
            _ => return,
        };
        let pictured = self.pictured(seat, holder, killer);
        let word = match self.warnings.of(fallen.raw(), killer.raw()) {
            Some(row) => row.word(pictured),
            None => pictured.map(|notice| notice.told).max(),
        };
        if !word.is_some_and(|told| crate::attack::fresh(self, told)) {
            let known = matches!(holder, Some(Holder::Seat(_)));
            self.warnings.note_unwarned(seat, fallen, known);
        }
    }

    /// Whether `seat` is in the match and does not hold the Sensor Spire's
    /// licence yet.
    fn seat_can_earn(&self, seat: SeatId) -> bool {
        use pharmakos_proto::gp::v1::Licence;
        self.seat_row(seat)
            .is_some_and(|row| self.seats.is_alive(row))
            && !self.licences.holds(seat, Licence::SensorSpire)
    }
}
