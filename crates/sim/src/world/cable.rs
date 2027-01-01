// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The world's side of buried cable (S4's slice 3; [`crate::cable`];
//! `docs/design/holdfast.md`, section 8): naming a cable, the once-a-tick
//! pass that forgets a cable whose end is gone, reads each cable's
//! wholeness, tells a cut and a re-lay once, and works the joins out.

use super::World;
use crate::cable::{Cable, CableRefused};
use crate::events::{CableCutValue, CutCause, Emission, EventKind};
use crate::knowledge::{AssetId, Position};
use crate::tables::{BeaconId, SeatId};
use crate::voxels::{Material, VoxelEdit};

/// The seats whose cable voxels one edit removed (decisions-log item 274),
/// one bit a seat, as [`Material::cable_of`] names them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CutCables(u8);

impl CutCables {
    /// No seat's cable.
    pub(crate) const NONE: CutCables = CutCables(0);

    /// Note a removed voxel that held `before`: a seat's cable, or nothing
    /// to note.
    pub(crate) fn note(&mut self, before: Material) {
        if let Some(bit) = before
            .cable_of()
            .and_then(|seat| 1u8.checked_shl(u32::from(seat.raw())))
        {
            self.0 |= bit;
        }
    }

    /// Whether the edit removed a voxel of `seat`'s cable.
    fn holds(self, seat: SeatId) -> bool {
        1u8.checked_shl(u32::from(seat.raw()))
            .is_some_and(|bit| self.0 & bit != 0)
    }
}

/// One edit [`crate::world::Phase::Voxels`] applied this tick, and the seats
/// whose cable voxels it removed: what the tick's cable pass reads a cut's
/// cause from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AppliedEdit {
    /// The edit.
    pub(crate) edit: VoxelEdit,
    /// The seats whose cable it removed.
    pub(crate) cut: CutCables,
}

/// Whether the disc of `radius` about `centre` holds `column`.
fn reaches_column(centre: [i32; 2], radius: i32, column: [i32; 2]) -> bool {
    let [cx, cy] = centre.map(i64::from);
    let [x, y] = column.map(i64::from);
    let r = i64::from(radius);
    // A difference of two i32 coordinates fits an i64, and its square may
    // not: a column too far to square is not in any disc a filed edit has.
    let (Some(dx), Some(dy)) = (x.checked_sub(cx), y.checked_sub(cy)) else {
        return false;
    };
    let (Some(d2), Some(r2)) = (
        dx.checked_mul(dx)
            .and_then(|xx| dy.checked_mul(dy).and_then(|yy| xx.checked_add(yy))),
        r.checked_mul(r),
    ) else {
        return false;
    };
    d2 <= r2
}

impl World {
    /// Every named cable ([`crate::cable::CableTable`]).
    #[must_use]
    pub const fn cables(&self) -> &crate::cable::CableTable {
        &self.cables
    }

    /// Every mark a seat's machines have posted ([`crate::marks::MarkTable`]).
    #[must_use]
    pub const fn marks(&self) -> &crate::marks::MarkTable {
        &self.marks
    }

    /// Whether the cable at `at` in [`World::cables`] was whole at the last
    /// tick's end.
    #[must_use]
    pub fn is_cable_whole(&self, at: usize) -> bool {
        self.network.is_whole(at)
    }

    /// The height `seat` holds its cable at in the column `(x, y)` of a cable
    /// of its own, where nobody it hears looks: as deep under the map's ground
    /// as a cable is laid. `None` where it was told the ground is dug down that
    /// far, and off the map.
    #[must_use]
    pub fn cable_held_at(&self, seat: SeatId, [x, y]: [i32; 2]) -> Option<i32> {
        let told = self.column_told(seat, x, y)?;
        let made = self.grounds.made(x, y);
        let z = i32::from(made.top).checked_sub(self.rules.cable().depth_voxels)?;
        (i32::from(told.footing) > z).then_some(z)
    }

    /// The column a live beacon stands on, or `None` for one with no live
    /// row.
    pub(crate) fn beacon_column(&self, beacon: BeaconId) -> Option<[i32; 2]> {
        let row = self.beacons.row_of(beacon).ok()?;
        let at = *self.beacons.positions().get(row.index())?;
        Some(crate::targeting::column_of(at))
    }

    /// Whether `beacon` is a live beacon of `seat`: its row held and its hit
    /// points above nothing. A beacon that has fallen keeps its row while
    /// kill credit is owed on it, and a seat's founding Stake keeps its row
    /// for good, so a held row alone is not a live beacon (decisions-log
    /// item 275).
    pub(crate) fn is_seats_beacon(&self, seat: SeatId, beacon: BeaconId) -> bool {
        self.beacons.row_of(beacon).is_ok_and(|row| {
            self.beacons.stands(row.index())
                && self.beacons.seats().get(row.index()) == Some(&seat.raw())
        })
    }

    /// Name the cable `seat` lays between `one` and `other`, or find it
    /// named; the place it holds in [`World::cables`].
    ///
    /// # Errors
    ///
    /// [`CableRefused::Full`] past the seat's room
    /// ([`crate::world::seat_cable_room_of`]).
    pub(crate) fn name_cable(
        &mut self,
        seat: SeatId,
        one: BeaconId,
        other: BeaconId,
    ) -> Result<usize, CableRefused> {
        let room = super::seat_cable_room_of(self.seats.len());
        let named = self
            .cables
            .name(seat, crate::cable::ends_of(one, other), room);
        if named.is_ok() {
            self.network.mark_dirty();
        }
        named
    }

    /// The two live Stakes of `seat` a cable target's ordinals name (its
    /// `b_NN`s), or `None` when either names no live Stake of the seat.
    #[must_use]
    pub(crate) fn cable_ends_of(&self, seat: SeatId, ordinals: [u32; 2]) -> Option<[BeaconId; 2]> {
        let end = |ordinal: u32| {
            let row = self.beacons.row_of_ordinal(seat, ordinal)?;
            if !self.beacons.stands(row) {
                return None;
            }
            self.beacons.ids().get(row).copied().map(BeaconId::new)
        };
        Some([end(ordinals[0])?, end(ordinals[1])?])
    }

    /// Name the cable `seat` lays between `one` and `other` and file the
    /// edits that lay it whole, at its depth below the ground as it lies
    /// now, every column between the two Stakes, crossing another seat's
    /// cable as the drones do: `false` when either is no live Stake of the
    /// seat, another seat's cable leaves a column no voxel to cross by, the
    /// seat's room is spent, or an edit is refused. The edits land at the next tick, and the joins at its end.
    ///
    /// Fixture API: a playbook lays a cable through a `cable` Build target
    /// ([`World::add_cable_target`]), whose drones pay for each voxel.
    pub fn lay_cable_directly(&mut self, seat: SeatId, one: BeaconId, other: BeaconId) -> bool {
        if !self.is_seats_beacon(seat, one) || !self.is_seats_beacon(seat, other) {
            return false;
        }
        let (Some(near), Some(far), Some(material)) = (
            self.beacon_column(one),
            self.beacon_column(other),
            crate::voxels::Material::cable(seat),
        ) else {
            return false;
        };
        // The voxels the drones would lay, crossing another seat's cable as
        // they do. A column where another seat's cable leaves no voxel to
        // cross by refuses the lay before anything is named or filed, so
        // nothing of another seat's is overwritten.
        let mut voxels = Vec::new();
        for column in crate::cable::laid_columns(near, far) {
            let Some(at) = super::site::cable_voxel_at(self, seat, column, |_| true) else {
                return false;
            };
            let theirs = self
                .voxels
                .get(at)
                .and_then(crate::voxels::Material::cable_of)
                .is_some_and(|owner| owner != seat);
            if theirs {
                return false;
            }
            voxels.push(at);
        }
        if self.name_cable(seat, one, other).is_err() {
            return false;
        }
        for at in voxels {
            let edit = crate::voxels::VoxelEdit::Set {
                at,
                material,
                by: Some(seat),
            };
            if self.request_voxel_edit(edit).is_err() {
                return false;
            }
        }
        true
    }

    /// Write a `cable` Build target on `beacon` between the two Stakes of its
    /// seat its ordinals name, as a committed interface row does
    /// ([`World::add_cable_target`]), first in the build order.
    ///
    /// Fixture API: a playbook writes a cable target through an
    /// `add_build_target` or a `set_mandate_settings` row.
    ///
    /// # Errors
    ///
    /// As [`World::add_cable_target`].
    pub fn add_cable_target_directly(
        &mut self,
        beacon: BeaconId,
        ordinals: [u32; 2],
    ) -> Result<(), crate::interpreter::StepFailure> {
        self.add_cable_target(beacon, ordinals, crate::tables::BuildOrder::default(), &())
            .map(|_| ())
    }

    /// Post a mark for `seat` of the contact `contact` (its raw asset id,
    /// which is a unit's own), where it stands, as if the machine of the Stake
    /// `poster` had marked it on this tick
    /// ([`crate::marks::MarkTable::post`]). The Stake itself is the marking
    /// machine, as a core's gun is, so the place follows the contact while the
    /// Stake's own sphere sees it. `false` when `contact` is no standing unit,
    /// structure or Stake of another seat, when `poster` is no live Stake of
    /// the seat, or when the seat holds its room of marks.
    ///
    /// Fixture API: a machine posts a mark through a rote's `mark` card.
    pub fn post_mark_directly(&mut self, seat: SeatId, contact: u32, poster: BeaconId) -> bool {
        let (Some(contact), Ok(machine)) = (
            self.contact_of(AssetId::new(contact)),
            AssetId::of_beacon(poster),
        ) else {
            return false;
        };
        let is_theirs = self.is_seats_beacon(seat, poster);
        let beacons = &self.beacons;
        let marker = crate::marks::Marker {
            machine,
            stake: poster,
        };
        is_theirs
            && contact.seat != seat
            && self
                .marks
                .post(seat, contact, marker, self.tick.raw(), |stake| {
                    beacons.is_in_doubt(stake)
                })
                != crate::marks::Posted::Full
    }

    /// Write a `cable` Build target on `beacon` between the two Stakes of
    /// its seat its ordinals name (S4's slice 3), naming the cable in the
    /// [`crate::cable::CableTable`]. The same cable written again on the
    /// same beacon writes nothing, quietly; one beacon's target and another
    /// beacon's may name the same cable, and either lays it. Answers
    /// the new target's row, or `None` when the beacon already held it.
    ///
    /// # Errors
    ///
    /// [`crate::interpreter::StepFailure::NoTarget`] when an ordinal names no
    /// live Stake of the seat, and
    /// [`crate::interpreter::StepFailure::TargetsUnwritten`] past the seat's
    /// cable room or the target table's.
    pub(crate) fn add_cable_target(
        &mut self,
        beacon: BeaconId,
        ordinals: [u32; 2],
        build: crate::tables::BuildOrder,
        meter: &dyn crate::seams::Meter,
    ) -> Result<Option<usize>, crate::interpreter::StepFailure> {
        use crate::interpreter::StepFailure;
        let seat = self.seat_of_beacon(beacon);
        let ends = self
            .cable_ends_of(seat, ordinals)
            .ok_or(StepFailure::NoTarget)?;
        let key = crate::cable::ends_of(ends[0], ends[1]);
        meter.rows(self.targets.cable_ends().len());
        let held = self
            .targets
            .beacons()
            .iter()
            .zip(self.targets.cable_ends())
            .any(|(of, written)| {
                *of == beacon
                    && *written != crate::tables::NO_CABLE
                    && crate::cable::ends_of(written[0], written[1]) == key
            });
        if held {
            return Ok(None);
        }
        self.check_room_for_one(beacon, meter)?;
        let near = self
            .beacons
            .row_of(ends[0])
            .map_err(|_| StepFailure::NoTarget)?;
        let at = *self
            .beacons
            .positions()
            .get(near.index())
            .ok_or(StepFailure::NoTarget)?;
        let row = self
            .targets
            .add_bound_metered(
                beacon,
                crate::tables::TargetKind::Build,
                crate::tables::StructureKind::Cable.id(),
                at,
                crate::tables::ColumnBox::default(),
                (
                    crate::targeting::NO_FEATURE,
                    crate::targeting::DESCRIPTION_VOXEL,
                ),
                build,
                meter,
            )
            .map_err(|_| StepFailure::TargetsUnwritten)?;
        // The cable is named last, and the row undone if it cannot be, so a
        // refused step changes no hashed table.
        if !self.targets.make_cable(row, ends) || self.name_cable(seat, ends[0], ends[1]).is_err() {
            self.targets.remove(row);
            return Err(StepFailure::TargetsUnwritten);
        }
        Ok(Some(row))
    }

    /// Check a settings list's cables before the list replaces the beacon's
    /// (S4's slice 3): every one names two live Stakes of the seat, and the
    /// seat has room to name each it has not named yet, so writing the list
    /// cannot fail half way.
    ///
    /// # Errors
    ///
    /// [`crate::interpreter::StepFailure::NoTarget`] for an end that names no
    /// live Stake, and [`crate::interpreter::StepFailure::TargetsUnwritten`]
    /// past the seat's cable room.
    pub(crate) fn check_cable_entries(
        &self,
        beacon: BeaconId,
        cables: impl Iterator<Item = [u32; 2]>,
        meter: &dyn crate::seams::Meter,
    ) -> Result<(), crate::interpreter::StepFailure> {
        use crate::interpreter::StepFailure;
        let seat = self.seat_of_beacon(beacon);
        let held = self
            .cables
            .rows()
            .iter()
            .filter(|row| row.seat == seat.raw())
            .count();
        let room = super::seat_cable_room_of(self.seats.len());
        let mut new = 0_usize;
        for ordinals in cables {
            meter.rows(self.cables.rows().len());
            let ends = self
                .cable_ends_of(seat, ordinals)
                .ok_or(StepFailure::NoTarget)?;
            if self
                .cables
                .find(seat, crate::cable::ends_of(ends[0], ends[1]))
                .is_none()
            {
                new = new.saturating_add(1);
            }
        }
        if u32::try_from(held.saturating_add(new))
            .ok()
            .is_none_or(|count| count > room)
        {
            return Err(StepFailure::TargetsUnwritten);
        }
        Ok(())
    }

    /// Remove `beacon`'s cable Build target between the two Stakes its
    /// ordinals name, in either order: `false` when it holds none. What its
    /// drones laid stays in the ground.
    pub(crate) fn remove_cable_target(
        &mut self,
        beacon: BeaconId,
        ordinals: [u32; 2],
        meter: &dyn crate::seams::Meter,
    ) -> bool {
        let seat = self.seat_of_beacon(beacon);
        let Some(ends) = self.cable_ends_of(seat, ordinals) else {
            return false;
        };
        let key = crate::cable::ends_of(ends[0], ends[1]);
        meter.rows(self.targets.cable_ends().len());
        let slot = self
            .targets
            .beacons()
            .iter()
            .zip(self.targets.cable_ends())
            .position(|(of, written)| {
                *of == beacon
                    && *written != crate::tables::NO_CABLE
                    && crate::cable::ends_of(written[0], written[1]) == key
            });
        match slot {
            Some(slot) => {
                self.targets.remove(slot);
                true
            }
            None => false,
        }
    }

    /// Whether a Build target of the cable's seat names it. A cable never
    /// whole that no target names is forgotten, so a seat's room is not spent
    /// on cables it wrote and took back; what its drones laid stays in the
    /// ground, and a target naming it again finds those columns laid.
    fn cable_is_targeted(&self, cable: &Cable) -> bool {
        self.targets
            .beacons()
            .iter()
            .zip(self.targets.cable_ends())
            .any(|(layer, written)| {
                *written != crate::tables::NO_CABLE
                    && crate::cable::ends_of(written[0], written[1]) == cable.ends
                    && self.seat_of_beacon(*layer).raw() == cable.seat
            })
    }

    /// Whether a cable's two ends both still stand, as the live beacons of
    /// its seat they were named as.
    fn cable_stands(&self, cable: &Cable) -> bool {
        let seat = SeatId::new(cable.seat);
        cable
            .ends
            .iter()
            .all(|end| self.is_seats_beacon(seat, *end))
    }

    /// Remove every cable Build target an end of which no longer stands: a
    /// target names its cable by its ends, and a new Stake driven where one
    /// stood is another beacon, named again by a new target.
    fn forget_cable_targets(&mut self) {
        let mut slot = 0_usize;
        while let Some(ends) = self.targets.cable_ends().get(slot).copied() {
            let seat = self
                .targets
                .beacons()
                .get(slot)
                .and_then(|layer| self.beacons.row_of(*layer).ok())
                .and_then(|row| self.beacons.seats().get(row.index()).copied())
                .map(SeatId::new);
            let stands = ends == crate::tables::NO_CABLE
                || seat.is_some_and(|seat| ends.iter().all(|end| self.is_seats_beacon(seat, *end)));
            if stands {
                slot = slot.saturating_add(1);
            } else {
                self.targets.remove(slot);
            }
        }
    }

    /// The tick's cable pass, last of the Match phase, after the rows the
    /// tick freed are gone (`holdfast.md`, sections 5, 8 and 15):
    ///
    /// 1. A cable an end of which no longer stands is forgotten: it stays in
    ///    the ground and joins nothing, and a new Stake driven there must be
    ///    named as an end again. The Build targets that would lay it go with
    ///    it.
    /// 2. When the voxels may have changed under a cable this tick, every
    ///    cable's run is read again, and each whole cable found broken is
    ///    told once by `cable_cut`, where its first gap from its near end is,
    ///    and each broken one found whole by `cable_whole`.
    /// 3. The joins are worked out from the whole cables and the pressed
    ///    records; they hold until the next tick's end, so a Stake lost in
    ///    one tick's fighting changes its neighbours' grades from the next.
    pub(super) fn cable_pass(&mut self) {
        self.cable_pass_telling(true);
    }

    /// The pass as a restore and the world's construction run it: the same
    /// reading of the voxels and the joins, and no line, since what was told
    /// before the save is on the record.
    pub(crate) fn rework_network(&mut self) {
        self.network.mark_dirty();
        self.cable_pass_telling(false);
    }

    fn cable_pass_telling(&mut self, tell: bool) {
        let mut cables =
            core::mem::replace(&mut self.cables, crate::cable::CableTable::with_capacity(0));
        let forgot = cables.forget(|cable| !self.cable_stands(cable));
        self.cables = cables;
        if forgot {
            self.forget_cable_targets();
            self.network.mark_dirty();
        }
        let dug = self.network.is_dirty();
        if dug {
            self.read_cables(tell);
        }
        // A cable never whole that no target names is forgotten once its
        // wholeness has been read on this tick, so a cable laid whole by the
        // edits this tick applied is kept; the table's places then move, and
        // the wholeness is read again, telling nothing new.
        let mut cables =
            core::mem::replace(&mut self.cables, crate::cable::CableTable::with_capacity(0));
        let untargeted = cables.forget(|cable| !cable.ever_whole && !self.cable_is_targeted(cable));
        self.cables = cables;
        if untargeted {
            self.network.mark_dirty();
            self.read_cables(false);
        }
        let rows = self.beacons.ids().len();
        let mut network = core::mem::take(&mut self.network);
        {
            let beacons = &self.beacons;
            let joinable = |row: usize| {
                beacons.stands(row)
                    && beacons
                        .seats()
                        .get(row)
                        .is_some_and(|seat| SeatId::new(*seat).is_some())
                    && beacons
                        .pressed()
                        .get(row)
                        .is_some_and(|record| crate::holdfast::may_join(*record))
            };
            let edges = self
                .cables
                .rows()
                .iter()
                .enumerate()
                .filter_map(|(at, cable)| {
                    let a = beacons.row_of(cable.ends[0]).ok()?.index();
                    let b = beacons.row_of(cable.ends[1]).ok()?.index();
                    Some((at, [a, b]))
                });
            network.join(rows, joinable, edges);
        }
        if tell {
            self.tell_joins(&network);
        }
        network.forget_before();
        self.network = network;
        // M7's `sense1b`: the groups re-form on the cables this pass read
        // whole. A restore keeps the groups its file holds.
        if tell {
            self.regroup();
            self.settle_news(dug);
        }
        // The tick's applied edits have been read for what cut a cable.
        self.applied.clear();
        // Surety reads what the cable pass settled: the rows the tick freed
        // are gone, and a ward is told after the joins.
        self.surety_pass(tell);
    }

    /// Tell each Stake whose join this pass changed (decisions-log item 274;
    /// `holdfast.md`, section 3, rule 5): `stake_joined` for one the network
    /// now joins, and `stake_set_apart` for one it no longer joins while it
    /// stands on the roll with Vouched in force. A Stake that fell or was
    /// struck leaves the network by that, and its own line tells it.
    fn tell_joins(&mut self, network: &crate::cable::Network) {
        for (row, joined) in network.changes() {
            let (Some(false), Some(seat), Some(record), Some(beacon), Some(place)) = (
                self.beacons.frees().get(row).copied(),
                self.beacons
                    .seats()
                    .get(row)
                    .map(|seat| SeatId::new(*seat))
                    .filter(|seat| seat.is_some()),
                self.beacons.pressed().get(row).copied(),
                self.beacons.ids().get(row).copied(),
                self.beacons.positions().get(row).copied(),
            ) else {
                continue;
            };
            // A fallen Stake is told by its own line, `beacon_destroyed`,
            // and not as set apart.
            if !crate::holdfast::may_join(record) || !self.beacons.stands(row) {
                continue;
            }
            let kind = if joined {
                EventKind::StakeJoined
            } else {
                EventKind::StakeSetApart
            };
            let mut emission = Emission::of(kind)
                .seat(seat)
                .at(Position::from_array(place));
            if let Ok(asset) = AssetId::of_beacon(BeaconId::new(beacon)) {
                emission = emission.subject(asset);
            }
            self.emit(self.tick, emission);
        }
    }

    /// What cut `seat`'s cable from `near` to `far` at `column`: among the
    /// edits the tick applied that removed a voxel of `seat`'s cable and
    /// whose footprint holds the column (a set's own column, a blast's or a
    /// charge's disc), one centred on the run before one centred off it,
    /// each in the order applied, by its kind and seat; none, a collapse,
    /// since only the support rule's fall then took the voxel
    /// ([`CutCause`]). An edit that removed none of the seat's cable is no
    /// cause, wherever it landed: a dig above the cable leaves it whole.
    fn cut_cause(&self, seat: SeatId, near: [i32; 2], far: [i32; 2], column: [i32; 2]) -> CutCause {
        let mut stray = None;
        for applied in &self.applied {
            if !applied.cut.holds(seat) {
                continue;
            }
            let (centre, radius, by, dig) = match applied.edit {
                VoxelEdit::Set { at, by, .. } => (at, 0, by, true),
                VoxelEdit::Crater { centre, radius, by }
                | VoxelEdit::Cut { centre, radius, by } => (centre, radius, by, false),
            };
            let [x, y, _] = centre;
            if !reaches_column([x, y], radius, column) {
                continue;
            }
            let on_run = crate::cable::laid_columns(near, far).any(|laid| laid == [x, y]);
            let cause = match by {
                None => CutCause::NoSeat,
                Some(by) if by == seat => {
                    if dig {
                        CutCause::OwnDig
                    } else {
                        CutCause::OwnBlast
                    }
                }
                Some(_) if on_run => CutCause::EnemyAimed,
                Some(_) => CutCause::EnemyStray,
            };
            if on_run {
                return cause;
            }
            stray.get_or_insert(cause);
        }
        stray.unwrap_or(CutCause::Collapse)
    }

    /// Read every cable's run again, and tell each change of wholeness when
    /// `tell`.
    fn read_cables(&mut self, tell: bool) {
        let count = self.cables.rows().len();
        let mut network = core::mem::take(&mut self.network);
        let whole = network.whole_mut(count);
        for (at, slot) in whole.iter_mut().enumerate() {
            let Some(cable) = self.cables.rows().get(at).copied() else {
                continue;
            };
            let seat = SeatId::new(cable.seat);
            let (Some(near), Some(far)) = (
                self.beacon_column(cable.ends[0]),
                self.beacon_column(cable.ends[1]),
            ) else {
                continue;
            };
            let gap = crate::cable::first_gap(&self.voxels, seat, near, far);
            *slot = gap.is_none();
            if *slot == cable.reported_whole {
                continue;
            }
            let (Ok(near_asset), Ok(far_asset)) = (
                AssetId::of_beacon(cable.ends[0]),
                AssetId::of_beacon(cable.ends[1]),
            ) else {
                continue;
            };
            if let Some(row) = self.cables.row_mut(at) {
                row.reported_whole = *slot;
                if *slot {
                    row.ever_whole = true;
                }
            }
            if !tell {
                continue;
            }
            let (kind, column, value) = match gap {
                Some(column) => {
                    let cut = CableCutValue {
                        far: far_asset,
                        cause: Some(self.cut_cause(seat, near, far, column)),
                    };
                    (EventKind::CableCut, column, cut.value())
                }
                None => (EventKind::CableWhole, near, i64::from(far_asset.raw())),
            };
            let at = Position::from_array(self.standing_point([column[0], column[1], 0]));
            let emission = Emission::of(kind)
                .seat(seat)
                .subject(near_asset)
                .at(at)
                .value(value);
            self.emit(self.tick, emission);
            if kind == EventKind::CableCut {
                self.pictures.news.cut_now.push(crate::news::News {
                    kind: crate::news::NewsKind::CableCut,
                    subject: near_asset.raw(),
                    actor: crate::news::NO_ACTOR,
                    detail: far_asset.raw(),
                    at: at.to_array(),
                    seen: self.tick.raw(),
                    medium: crate::picture::Medium::Told,
                });
            }
        }
        self.network = network;
    }
}

#[cfg(test)]
mod tests {
    use super::{AppliedEdit, CutCables};
    use crate::events::CutCause;
    use crate::rules::RulesTable;
    use crate::runner::MatchSettings;
    use crate::tables::SeatId;
    use crate::voxels::{Material, VoxelEdit};
    use crate::world::{World, WorldConfig};

    const SEAT: SeatId = SeatId::new(0);
    const ENEMY: SeatId = SeatId::new(1);
    const NEAR: [i32; 2] = [10, 10];
    const FAR: [i32; 2] = [16, 10];
    const COLUMN: [i32; 2] = [13, 10];

    fn world() -> World {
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
            match_settings: MatchSettings::default(),
        })
        .unwrap_or_else(|error| panic!("the committed table describes a world: {error}"))
    }

    /// `edit`, and whether it removed a voxel of `seat`'s cable.
    fn applied(edit: VoxelEdit, took: Option<SeatId>) -> AppliedEdit {
        let mut cut = CutCables::NONE;
        if let Some(seat) = took {
            cut.note(Material::cable(seat).unwrap_or_else(|| panic!("a seat's cable")));
        }
        AppliedEdit { edit, cut }
    }

    fn cause(world: &mut World, edits: &[AppliedEdit]) -> CutCause {
        world.applied.clear();
        world.applied.extend_from_slice(edits);
        let cause = world.cut_cause(SEAT, NEAR, FAR, COLUMN);
        world.applied.clear();
        cause
    }

    /// Decisions-log item 275: a cable target names no fallen Stake, though
    /// a founding Stake's row is held for good.
    #[test]
    fn a_cable_target_names_no_fallen_stake() {
        let mut world = world();
        assert!(world.cable_ends_of(SEAT, [0, 0]).is_some());
        let row = world
            .beacons
            .row_of_ordinal(SEAT, 0)
            .unwrap_or_else(|| panic!("seat 0 has a founding Stake"));
        if let Some(hp) = world.beacons.hit_points_mut().get_mut(row) {
            *hp = crate::math::quantity::Hp::ZERO;
        }
        assert!(
            world.beacons.frees().get(row) == Some(&false),
            "its row is held"
        );
        assert_eq!(world.cable_ends_of(SEAT, [0, 0]), None);
    }

    /// Decisions-log item 274: a cut's cause is an edit that took a voxel of
    /// the seat's own cable in the cut's column, one on the run before one
    /// off it; an edit that took none of it is no cause, however near it
    /// landed; with none, the ground fell.
    #[test]
    fn a_cut_is_named_by_the_edit_that_took_the_cable() {
        let mut world = world();
        let [x, y] = COLUMN;
        let dig_above = |by| VoxelEdit::Set {
            at: [x, y, 40],
            material: Material::AIR,
            by: Some(by),
        };
        let shell_beside = VoxelEdit::Crater {
            centre: [x, y + 2, 30],
            radius: 2,
            by: Some(ENEMY),
        };
        let shell_on = VoxelEdit::Crater {
            centre: [x, y, 30],
            radius: 2,
            by: Some(ENEMY),
        };
        assert_eq!(cause(&mut world, &[]), CutCause::Collapse);
        // A dig above the cable took none of it: the shell beside is named.
        assert_eq!(
            cause(
                &mut world,
                &[
                    applied(dig_above(SEAT), None),
                    applied(shell_beside, Some(SEAT))
                ]
            ),
            CutCause::EnemyStray
        );
        // An edit that took only another seat's cable is no cause.
        assert_eq!(
            cause(&mut world, &[applied(shell_on, Some(ENEMY))]),
            CutCause::Collapse
        );
        // One on the run is named before one beside it, whatever the order.
        assert_eq!(
            cause(
                &mut world,
                &[
                    applied(shell_beside, Some(SEAT)),
                    applied(shell_on, Some(SEAT))
                ]
            ),
            CutCause::EnemyAimed
        );
        // A disc that does not hold the column is no cause.
        let far_off = VoxelEdit::Cut {
            centre: [x, y + 5, 30],
            radius: 2,
            by: Some(ENEMY),
        };
        assert_eq!(
            cause(&mut world, &[applied(far_off, Some(SEAT))]),
            CutCause::Collapse
        );
        assert_eq!(
            cause(&mut world, &[applied(dig_above(SEAT), Some(SEAT))]),
            CutCause::OwnDig
        );
        let nobody = VoxelEdit::Set {
            at: [x, y, 30],
            material: Material::AIR,
            by: None,
        };
        assert_eq!(
            cause(&mut world, &[applied(nobody, Some(SEAT))]),
            CutCause::NoSeat
        );
    }
}
