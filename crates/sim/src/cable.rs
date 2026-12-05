// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Buried cable and the seat's network (S4's slice 3;
//! `docs/design/holdfast.md`, section 8 and its speaking rules).
//!
//! A cable is a run of cable voxels ([`crate::voxels::Material::cable`]), one
//! per column, a set depth below the ground, between two of a seat's Stakes.
//! Build drones lay it from a `cable` Build target ([`crate::world::site`]);
//! what is laid stays in the ground whatever becomes of the target, and is
//! named here, in the [`CableTable`], by its seat and its two ends.
//!
//! Three things are worked out from it, and only one is stored:
//!
//! * **Whether a cable is whole** — every column of its run ([`Run`]) holds
//!   the seat's cable somewhere — is read from the voxels the chunk digests
//!   already hash, and never stored ([`Network`]).
//! * **Whether it was whole when last reported** is stored, a bit a cable
//!   (`reported_whole`), so a cut and a re-lay are each told once
//!   (`cable_cut`, `cable_whole`). So is whether it was ever whole
//!   (`ever_whole`), which a re-lay reads as a wall reads its `wall_done`.
//! * **The joins** — which Stakes the network joins — are worked out once a
//!   tick, at the end of the tick, from the whole cables and the pressed
//!   records, and never stored ([`Network`]); a restore works them out again.

use crate::encoding::Enc;
use crate::math::quantity::{MS_PER_TICK, Money};
use crate::reserved::Reserved;
use crate::rules::RulesError;
use crate::tables::{BeaconId, SeatId};
use crate::voxels::{Material, VoxelStore};
use pharmakos_proto::gp;
use std::num::NonZeroU32;

/// How many cables one seat's Stakes may have named in all, a Stake: a
/// technical bound, so the table is reserved once and a cable named inside a
/// tick allocates nothing; a seat's room is its beacon share times this
/// ([`seat_cable_room_of`]).
///
/// PLACEHOLDER: cables a Stake, 4 — owner, at the three towers' close.
pub const CABLES_PER_BEACON: u32 = 4;

/// How many cables one seat may have named in all in a match whose seats
/// may each hold `beacon_share` beacons: [`CABLES_PER_BEACON`] a beacon. The
/// seats' rooms add up to the table's.
#[must_use]
pub const fn seat_cable_room_of(beacon_share: u32) -> u32 {
    beacon_share.saturating_mul(CABLES_PER_BEACON)
}

/// The cable rows of the rules table (`structures.cable_cost_per_voxel`,
/// `structures.cable_ms_per_voxel`, `materials.cable_depth_voxels`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CableRows {
    /// One cable voxel's price.
    pub cost_per_voxel: Money,
    /// One cable voxel's time, in ticks: at least one.
    pub ticks_per_voxel: NonZeroU32,
    /// How deep a cable lies below the ground's top, in voxels: at least one.
    pub depth_voxels: i32,
    /// How many ticks a mark lasts once its contact goes unmarked
    /// (`structures.mark_ms`; [`crate::marks`]): at least one.
    pub mark_ticks: NonZeroU32,
}

impl CableRows {
    /// Read the rows from `message`.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] for a missing `structures` or `materials`
    /// block, and [`RulesError::OutOfRange`] for a time that is not a positive
    /// whole number of ticks or a depth of 0 or past the sim's coordinates.
    pub fn read(message: &gp::v1::RulesTable) -> Result<CableRows, RulesError> {
        let structures = message
            .structures
            .as_ref()
            .ok_or(RulesError::MissingBlock("structures"))?;
        let materials = message
            .materials
            .as_ref()
            .ok_or(RulesError::MissingBlock("materials"))?;
        let ms = structures.cable_ms_per_voxel;
        let refused_time = |why: &str| RulesError::OutOfRange {
            field: "structures.cable_ms_per_voxel".to_owned(),
            value: format!("{ms}; {why}"),
        };
        let tick_ms = MS_PER_TICK.unsigned_abs();
        if ms.checked_rem(tick_ms) != Some(0) {
            return Err(refused_time(
                "a cable voxel's time must be a whole number of ticks, or the tick it is laid on \
                 would need a rounding rule",
            ));
        }
        let ticks_per_voxel = ms
            .checked_div(tick_ms)
            .and_then(NonZeroU32::new)
            .ok_or_else(|| refused_time("a cable voxel laid in no time has no tick to go in"))?;
        let depth = materials.cable_depth_voxels;
        let depth_voxels = i32::try_from(depth)
            .ok()
            .filter(|depth| *depth > 0 && *depth <= i32::from(i16::MAX))
            .ok_or_else(|| RulesError::OutOfRange {
                field: "materials.cable_depth_voxels".to_owned(),
                value: format!("{depth}; a cable lies at least one voxel below the ground"),
            })?;
        let mark_ms = structures.mark_ms;
        let mark_ticks = (mark_ms.checked_rem(tick_ms) == Some(0))
            .then(|| mark_ms.checked_div(tick_ms).and_then(NonZeroU32::new))
            .flatten()
            .ok_or_else(|| RulesError::OutOfRange {
                field: "structures.mark_ms".to_owned(),
                value: format!(
                    "{mark_ms}; a mark lasts a positive whole number of ticks, or the tick it \
                     lapses on would need a rounding rule"
                ),
            })?;
        Ok(CableRows {
            cost_per_voxel: Money::new(i64::from(structures.cable_cost_per_voxel)),
            ticks_per_voxel,
            depth_voxels,
            mark_ticks,
        })
    }
}

/// A cable's two ends, the lower beacon id first, so a cable named from
/// either end is the same cable.
#[must_use]
pub fn ends_of(one: BeaconId, other: BeaconId) -> [BeaconId; 2] {
    if one.raw() <= other.raw() {
        [one, other]
    } else {
        [other, one]
    }
}

/// One named cable: its seat, its two ends ([`ends_of`]), and the two bits a
/// once-only report and a re-lay read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cable {
    /// The seat that laid it.
    pub seat: u8,
    /// Its two ends, the lower beacon id first.
    pub ends: [BeaconId; 2],
    /// Whether it was whole when last reported: a cut is told when a whole
    /// cable is found broken, and a re-lay when a broken one is found whole.
    pub reported_whole: bool,
    /// Whether it has ever been whole: drones re-lay a cut length only under
    /// `rebuild_destroyed` once it has (as a wall's `wall_done`).
    pub ever_whole: bool,
}

/// Why a cable could not be named.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CableRefused {
    /// The seat has named its whole room of cables ([`seat_cable_room_of`]).
    Full,
}

/// Every named cable, in the order they were first named. Hashed state.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CableTable {
    rows: Reserved<Cable>,
}

impl CableTable {
    /// The hash block's tag ([`crate::world::World`]'s state hash).
    pub const HASH_TAG: u8 = 14;

    /// A table with room for `rows` cables, never growing.
    #[must_use]
    pub fn with_capacity(rows: u32) -> CableTable {
        CableTable {
            rows: Reserved::with_capacity(crate::math::index::row(rows)),
        }
    }

    /// Room for `rows` cables in all, as the world's one statement of its
    /// tables' rooms gives it at construction and at every restore.
    pub fn reserve_rows(&mut self, rows: u32) {
        self.rows.reserve_total(crate::math::index::row(rows));
    }

    /// Every cable, in the table's order.
    #[must_use]
    pub fn rows(&self) -> &[Cable] {
        &self.rows
    }

    /// Whether no cable is named.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The cable `seat` named between `ends`, by its place in the table.
    #[must_use]
    pub fn find(&self, seat: SeatId, ends: [BeaconId; 2]) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.seat == seat.raw() && row.ends == ends)
    }

    /// Name the cable `seat` lays between `ends`, or find it named already;
    /// `room` is the seat's room ([`seat_cable_room_of`]).
    ///
    /// # Errors
    ///
    /// [`CableRefused::Full`] when the seat has named its whole room.
    pub fn name(
        &mut self,
        seat: SeatId,
        ends: [BeaconId; 2],
        room: u32,
    ) -> Result<usize, CableRefused> {
        if let Some(at) = self.find(seat, ends) {
            return Ok(at);
        }
        let held = self
            .rows
            .iter()
            .filter(|row| row.seat == seat.raw())
            .count();
        if u32::try_from(held).ok().is_none_or(|held| held >= room) {
            return Err(CableRefused::Full);
        }
        self.rows.push(Cable {
            seat: seat.raw(),
            ends,
            reported_whole: false,
            ever_whole: false,
        });
        Ok(self.rows.len().saturating_sub(1))
    }

    /// The cable at `at`, to write its two bits.
    pub fn row_mut(&mut self, at: usize) -> Option<&mut Cable> {
        self.rows.get_mut(at)
    }

    /// Drop every cable `stale` names, keeping the others' order: what is
    /// laid stays in the ground, and joins nothing.
    pub fn forget(&mut self, mut stale: impl FnMut(&Cable) -> bool) -> bool {
        let before = self.rows.len();
        self.rows.retain(|row| !stale(row));
        self.rows.len() != before
    }

    /// Write the hash block: nothing while no cable is named, otherwise the
    /// tag, the count, and each cable's seat, ends and two bits, in order.
    pub fn encode(&self, enc: &mut Enc) {
        if self.rows.is_empty() {
            return;
        }
        enc.u8(CableTable::HASH_TAG);
        // E7: rule: the table's room, a beacon share times four a seat, is
        // far below `u32::MAX` rows
        enc.len(u32::try_from(self.rows.len()).unwrap_or(u32::MAX));
        for row in &*self.rows {
            enc.u8(row.seat);
            enc.u32(row.ends[0].raw());
            enc.u32(row.ends[1].raw());
            enc.u8(u8::from(row.reported_whole) | (u8::from(row.ever_whole) << 1));
        }
    }

    /// Replace the rows with `rows`, as a restore reads them, keeping the
    /// table's room.
    pub fn restore(&mut self, rows: &[Cable]) {
        self.rows.clear();
        self.rows.extend_from_slice(rows);
    }
}

/// The columns of a cable's run, from one end's column to the other's: a
/// straight run in which each column touches the last by a face, so the
/// cable has no diagonal gap ([`Run::new`]). Allocates nothing.
#[derive(Clone, Debug)]
pub struct Run {
    at: [i32; 2],
    to: [i32; 2],
    delta: [i64; 2],
    step: [i32; 2],
    error: i64,
    done: bool,
}

impl Run {
    /// The run from column `from` to column `to`, both ends included.
    #[must_use]
    pub fn new(from: [i32; 2], to: [i32; 2]) -> Run {
        let [x0, y0] = from;
        let [x1, y1] = to;
        // Two `i32`s differ by less than an `i64` holds, so neither step
        // saturates.
        let dx = i64::from(x1).saturating_sub(i64::from(x0)).saturating_abs();
        let dy = i64::from(y1).saturating_sub(i64::from(y0)).saturating_abs();
        Run {
            at: from,
            to,
            delta: [dx, dy],
            step: [if x1 >= x0 { 1 } else { -1 }, if y1 >= y0 { 1 } else { -1 }],
            error: dx.saturating_sub(dy),
            done: false,
        }
    }
}

impl Iterator for Run {
    type Item = [i32; 2];

    fn next(&mut self) -> Option<[i32; 2]> {
        if self.done {
            return None;
        }
        let here = self.at;
        if here == self.to {
            self.done = true;
            return Some(here);
        }
        let [dx, dy] = self.delta;
        // One axis a step, so each column touches the last by a face: an
        // axis already at its end never steps, and otherwise the error term
        // picks the axis the straight line is further behind on.
        let step_x = if here[0] == self.to[0] {
            false
        } else if here[1] == self.to[1] {
            true
        } else {
            self.error.saturating_mul(2) > dy.saturating_neg()
        };
        if step_x {
            self.error = self.error.saturating_sub(dy);
            self.at[0] = here[0].saturating_add(self.step[0]);
        } else {
            self.error = self.error.saturating_add(dx);
            self.at[1] = here[1].saturating_add(self.step[1]);
        }
        Some(here)
    }
}

/// Whether column `(x, y)` holds `seat`'s cable anywhere in it.
#[must_use]
pub fn column_holds(voxels: &VoxelStore, seat: SeatId, column: [i32; 2]) -> bool {
    let Some(cable) = Material::cable(seat) else {
        return false;
    };
    let Some(mut z) = voxels.top_solid_z(column[0], column[1]) else {
        return false;
    };
    loop {
        if voxels.get([column[0], column[1], z]) == Some(cable) {
            return true;
        }
        if z <= 0 {
            return false;
        }
        z = z.saturating_sub(1);
    }
}

/// The columns of the run from `from` to `to` that a cable lies in: every
/// column between its two Stakes. A Stake's own column is its footing,
/// which no edit reaches, and the cable meets the key-core there, so a run
/// is whole when every column between the two holds the seat's cable.
pub fn laid_columns(from: [i32; 2], to: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
    Run::new(from, to).filter(move |column| *column != from && *column != to)
}

/// The first column of the run from `from` to `to` that holds none of
/// `seat`'s cable ([`laid_columns`]), or `None` when the run is whole.
#[must_use]
pub fn first_gap(
    voxels: &VoxelStore,
    seat: SeatId,
    from: [i32; 2],
    to: [i32; 2],
) -> Option<[i32; 2]> {
    laid_columns(from, to).find(|column| !column_holds(voxels, seat, *column))
}

/// How many columns of the run from `from` to `to` hold none of `seat`'s
/// cable ([`laid_columns`]): 0 exactly when [`first_gap`] is `None`. `None`
/// only for a count past `u32`, which no map holds.
#[must_use]
pub fn gaps(voxels: &VoxelStore, seat: SeatId, from: [i32; 2], to: [i32; 2]) -> Option<u32> {
    laid_columns(from, to)
        .filter(|column| !column_holds(voxels, seat, *column))
        .try_fold(0_u32, |count, _| count.checked_add(1))
}

/// A beacon row the network joins to no other ([`Network::component`]).
pub const NO_COMPONENT: u32 = u32::MAX;

/// The network as the last tick's end worked it out: whether each cable is
/// whole, and whether each beacon row is joined. Derived, never hashed or
/// saved: a restore works it out again from the voxels, the cables and the
/// pressed records ([`Network::is_dirty`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Network {
    /// Each cable's wholeness, by its place in the [`CableTable`].
    whole: Reserved<bool>,
    /// Each beacon row's join.
    joined: Reserved<bool>,
    /// Each beacon row's join as the last pass left it, held from the start
    /// of a pass's [`Network::join`] to its [`Network::changes`] read, and
    /// empty between passes, so it is never state (decisions-log item 274).
    before: Reserved<bool>,
    /// The union-find scratch over beacon rows: each row's parent.
    parent: Reserved<u32>,
    /// The union-find scratch: how many joinable rows each root holds.
    members: Reserved<u32>,
    /// Each beacon row's network: its component's root row when joined,
    /// [`NO_COMPONENT`] otherwise. Two joined Stakes share a network when
    /// their components are equal ([`Network::component`]).
    component: Reserved<u32>,
    /// Whether the voxels may have changed under a cable since its wholeness
    /// was last read, so the next pass reads every cable's run again.
    dirty: bool,
}

impl Network {
    /// Room for `beacon_rows` beacon rows and `cables` cables, as the
    /// world's one statement of its tables' rooms gives it.
    pub fn reserve(&mut self, beacon_rows: u32, cables: u32) {
        let rows = crate::math::index::row(beacon_rows);
        self.joined.reserve_total(rows);
        self.before.reserve_total(rows);
        self.parent.reserve_total(rows);
        self.members.reserve_total(rows);
        self.component.reserve_total(rows);
        self.whole.reserve_total(crate::math::index::row(cables));
        self.dirty = true;
    }

    /// Whether the beacon at row `index` is joined.
    #[must_use]
    pub fn is_joined(&self, index: usize) -> bool {
        self.joined.get(index) == Some(&true)
    }

    /// The network the beacon at row `index` was joined into at the last
    /// tick's end, or `None` when it was not joined: a mark posted at one
    /// Stake reaches another while both name the same network.
    #[must_use]
    pub fn component(&self, index: usize) -> Option<u32> {
        self.component
            .get(index)
            .copied()
            .filter(|component| *component != NO_COMPONENT)
    }

    /// Whether the cable at `at` in the [`CableTable`] was whole at the last
    /// tick's end.
    #[must_use]
    pub fn is_whole(&self, at: usize) -> bool {
        self.whole.get(at) == Some(&true)
    }

    /// Say the voxels may have changed under a cable.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Whether the next pass reads every cable's run again.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The wholeness scratch, sized to `cables` and to be filled by the
    /// world's pass, which clears the dirty mark.
    pub(crate) fn whole_mut(&mut self, cables: usize) -> &mut [bool] {
        self.whole.clear();
        self.whole.resize(cables, false);
        self.dirty = false;
        &mut self.whole
    }

    /// Work the joins out: `joinable(row)` says whether the beacon at a row
    /// may join ([`crate::holdfast::may_join`], live and of a seat), and
    /// `edges` lists each cable's place in the [`CableTable`] with its two
    /// rows; only a whole cable joins. A joinable row is joined when its
    /// component, through joinable rows only, holds another.
    pub(crate) fn join(
        &mut self,
        rows: usize,
        joinable: impl Fn(usize) -> bool,
        edges: impl Iterator<Item = (usize, [usize; 2])>,
    ) {
        self.parent.clear();
        self.members.clear();
        // The joins the last pass left, kept for this pass's changes: the
        // two buffers trade places, so neither grows.
        core::mem::swap(&mut self.joined, &mut self.before);
        self.joined.clear();
        self.component.clear();
        for row in 0..rows {
            // E7: rule: the beacon table's room is far below `u32::MAX` rows,
            // and a parent past it is a root no `get` finds
            self.parent.push(u32::try_from(row).unwrap_or(u32::MAX));
            self.members.push(0);
            self.joined.push(false);
            self.component.push(NO_COMPONENT);
        }
        for (cable, [a, b]) in edges {
            if !self.is_whole(cable) || !joinable(a) || !joinable(b) {
                continue;
            }
            let (Some(ra), Some(rb)) = (self.root(a), self.root(b)) else {
                continue;
            };
            if ra != rb
                && let Some(slot) = self.parent.get_mut(ra.max(rb))
            {
                // E7: rule: as the parents' own push above
                *slot = u32::try_from(ra.min(rb)).unwrap_or(u32::MAX);
            }
        }
        for row in 0..rows {
            if joinable(row)
                && let Some(root) = self.root(row)
                && let Some(count) = self.members.get_mut(root)
            {
                *count = count.saturating_add(1);
            }
        }
        for row in 0..rows {
            let joined = joinable(row)
                && self
                    .root(row)
                    .and_then(|root| self.members.get(root))
                    .is_some_and(|count| *count >= 2);
            if let Some(slot) = self.joined.get_mut(row) {
                *slot = joined;
            }
            if joined
                && let Some(root) = self.root(row)
                && let Ok(root) = u32::try_from(root)
                && let Some(slot) = self.component.get_mut(row)
            {
                *slot = root;
            }
        }
    }

    /// Each beacon row whose join this pass's [`Network::join`] changed, with
    /// its join now: a row the last pass did not hold counts as not joined.
    pub(crate) fn changes(&self) -> impl Iterator<Item = (usize, bool)> + '_ {
        self.joined
            .iter()
            .enumerate()
            .filter_map(|(row, joined)| {
                let was = self.before.get(row) == Some(&true);
                (was != *joined).then_some((row, *joined))
            })
            .chain(
                self.before
                    .iter()
                    .enumerate()
                    .skip(self.joined.len())
                    .filter_map(|(row, was)| was.then_some((row, false))),
            )
    }

    /// Empty the last pass's joins once this pass has read its changes.
    pub(crate) fn forget_before(&mut self) {
        self.before.clear();
    }

    /// The root of row `row`'s component, halving the path as it climbs.
    fn root(&mut self, row: usize) -> Option<usize> {
        let mut at = row;
        loop {
            let parent = usize::try_from(*self.parent.get(at)?).ok()?;
            if parent == at {
                return Some(at);
            }
            let grand = *self.parent.get(parent)?;
            if let Some(slot) = self.parent.get_mut(at) {
                *slot = grand;
            }
            at = parent;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(from: [i32; 2], to: [i32; 2]) -> Vec<[i32; 2]> {
        Run::new(from, to).collect()
    }

    #[test]
    fn a_run_steps_one_axis_at_a_time_from_end_to_end() {
        for (from, to) in [
            ([0, 0], [5, 0]),
            ([0, 0], [0, -4]),
            ([3, 2], [-4, 7]),
            ([10, 10], [2, 1]),
            ([0, 0], [1, 1]),
            ([5, 5], [5, 5]),
        ] {
            let columns = run(from, to);
            assert_eq!(columns.first(), Some(&from));
            assert_eq!(columns.last(), Some(&to));
            let length = from[0].abs_diff(to[0]) + from[1].abs_diff(to[1]);
            assert_eq!(
                u32::try_from(columns.len()).ok(),
                Some(length + 1),
                "{from:?} to {to:?}"
            );
            for pair in columns.windows(2) {
                if let [a, b] = pair {
                    assert_eq!(a[0].abs_diff(b[0]) + a[1].abs_diff(b[1]), 1, "a face apart");
                }
            }
        }
    }

    #[test]
    fn a_run_keeps_close_to_the_straight_line() {
        let columns = run([0, 0], [8, 4]);
        for [x, y] in columns {
            // Twice the distance from the line 4x - 8y = 0, over its length,
            // stays within one column.
            assert!((4 * x - 8 * y).abs() <= 8, "({x}, {y}) strays");
        }
    }

    #[test]
    fn the_ends_name_one_cable_from_either_side() {
        let a = BeaconId::new(3);
        let b = BeaconId::new(9);
        assert_eq!(ends_of(a, b), ends_of(b, a));
        assert_eq!(ends_of(b, a), [a, b]);
    }

    #[test]
    fn a_seat_names_no_more_than_its_room() {
        let mut table = CableTable::with_capacity(8);
        let seat = SeatId::new(0);
        let a = BeaconId::new(1);
        assert_eq!(table.name(seat, ends_of(a, BeaconId::new(2)), 2), Ok(0));
        assert_eq!(table.name(seat, ends_of(BeaconId::new(2), a), 2), Ok(0));
        assert_eq!(table.name(seat, ends_of(a, BeaconId::new(3)), 2), Ok(1));
        assert_eq!(
            table.name(seat, ends_of(a, BeaconId::new(4)), 2),
            Err(CableRefused::Full)
        );
        assert_eq!(
            table.name(SeatId::new(1), ends_of(a, BeaconId::new(4)), 2),
            Ok(2),
            "one seat's cables never fill another's"
        );
    }

    #[test]
    fn a_stake_is_joined_only_through_joinable_stakes() {
        let mut network = Network::default();
        network.reserve(5, 4);
        network.whole_mut(4).fill(true);
        // 0 - 1 - 2, and 3 - 4 where 4 may not join, and a broken 2 - 3.
        let joinable = |row: usize| row != 4;
        if let Some(broken) = network.whole.get_mut(3) {
            *broken = false;
        }
        network.join(
            5,
            joinable,
            [(0, [0, 1]), (1, [1, 2]), (2, [3, 4]), (3, [2, 3])].into_iter(),
        );
        assert!(network.is_joined(0));
        assert!(network.is_joined(1));
        assert!(network.is_joined(2));
        assert!(!network.is_joined(3), "its only partner is not on the roll");
        assert!(!network.is_joined(4));
    }
}
