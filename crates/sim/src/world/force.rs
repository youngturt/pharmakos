// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The one ground a raid asks (M7's `sense1c-walk`; `docs/design/sensing.md`,
//! section 5): its seat's, with what the force has learnt laid on it.
//!
//! The force is the living raiders of one Attack Stake. What each goes by
//! ([`super::ways::Overlay`]) is one word of the ground between them, the word
//! seen last of each column. A raid asks it whether its way is sealed, whether
//! the wall it means to blow still stands, whether its carrier reaches the place
//! to plant at, and where to cut ([`crate::attack`]). So a wall blown open is a
//! gap to the raid that blew it, out of touch or not, and one its force has not
//! seen fall still stands to it.

use super::World;
use crate::ground::{Column, GroundTables, Learnt};
use crate::pathing::graph::{Graph, Purpose};
use crate::pathing::surface::Node;
use crate::reserved::Reserved;
use crate::tables::{BeaconId, SeatId, UnitKind};

/// What a force has learnt, gathered for one of its questions; empty between
/// them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct ForceGround {
    /// Each column on a list of the force's, ascending, by the word seen last.
    rows: Reserved<Learnt>,
    /// The groups whose lists are in `rows`.
    groups: Reserved<usize>,
    /// Whether one of the force stands at a Stake in touch, and so goes by what
    /// its seat was told and waits.
    queue: bool,
}

impl ForceGround {
    /// Room for the lists of `units` units of `unit_room` columns and of
    /// `beacons` groups of `group_room`.
    pub(super) fn new(
        (units, unit_room): (u32, u32),
        (beacons, group_room): (u32, u32),
    ) -> ForceGround {
        let rows = units
            .saturating_mul(unit_room)
            .saturating_add(beacons.saturating_mul(group_room));
        ForceGround {
            rows: Reserved::with_capacity(crate::math::index::row(rows)),
            groups: Reserved::with_capacity(crate::math::index::row(beacons)),
            queue: false,
        }
    }

    fn clear(&mut self) {
        self.rows.clear();
        self.groups.clear();
        self.queue = false;
    }

    /// The word of `column` on the lists.
    fn of(&self, column: u32) -> Option<Learnt> {
        let at = self.rows.binary_search_by_key(&column, |row| row.column);
        self.rows.get(at.ok()?).copied()
    }

    /// How `column` stands by the word seen last: the force's, or `seat`'s.
    fn column(&self, grounds: &GroundTables, seat: SeatId, column: u32) -> Column {
        let queued = self.queue.then(|| grounds.queued(seat, column));
        [
            grounds.told(seat, column),
            queued.flatten(),
            self.of(column),
        ]
        .into_iter()
        .flatten()
        // item 62: the key holds the whole word.
        .min_by_key(latest_first)
        .map_or_else(|| grounds.ground(seat, column), |row| row.what)
    }
}

/// The order of a force's words of one column: the one seen last first, and of
/// two seen on one tick the lower.
fn latest_first(row: &Learnt) -> (core::cmp::Reverse<u32>, i16, i16, u8, bool) {
    let what = row.what;
    let seen = core::cmp::Reverse(row.seen);
    (seen, what.top, what.footing, what.material, what.open)
}

impl World {
    /// Whether the unit in `row` is one of the force of the Stake `beacon`.
    pub(super) fn raids_for(&self, row: usize, beacon: BeaconId) -> bool {
        self.units.homes().get(row) == Some(&beacon)
            && self.units.kinds().get(row) == Some(&UnitKind::Raider.id())
            && self
                .units
                .hit_points()
                .get(row)
                .is_some_and(|hp| hp.is_alive())
    }

    /// Lay what the force of `beacon` has learnt over `seat`'s graph, which
    /// answers for that ground until [`World::take_up_the_force`].
    pub(crate) fn lay_the_force(&mut self, seat: SeatId, beacon: BeaconId) {
        let mut force = core::mem::take(&mut self.force_ground);
        force.clear();
        for row in 0..crate::math::index::row(self.units.len()) {
            let raids = self.raids_for(row, beacon);
            let Some(overlay) = raids.then(|| self.overlay_of(row)).flatten() else {
                continue;
            };
            force.queue |= overlay.queue;
            if let Some(b) = overlay.unit {
                force.rows.extend_from_slice(self.grounds.units.rows(b));
            }
            if let Some(b) = overlay.group.filter(|b| !force.groups.contains(b)) {
                force.groups.push(b);
                force.rows.extend_from_slice(self.grounds.groups.rows(b));
            }
        }
        // item 62: the key holds the whole row, so two that tie are the same.
        force
            .rows
            .sort_unstable_by_key(|row| (row.column, latest_first(row)));
        force.rows.dedup_by_key(|row| row.column);
        self.force_ground = force;
        self.lay_force_tops(seat, true);
    }

    /// Take up again what [`World::lay_the_force`] laid.
    pub(crate) fn take_up_the_force(&mut self, seat: SeatId) {
        self.lay_force_tops(seat, false);
        self.force_ground.clear();
    }

    /// Hold every column the force has a word of at the height it knows, or with
    /// `laid` false at the seat's own, and join `seat`'s graph again.
    fn lay_force_tops(&mut self, seat: SeatId, laid: bool) {
        let (grounds, force) = (&self.grounds, &self.force_ground);
        let Some(graph) = self.seat_graphs.get_mut(usize::from(seat.raw())) else {
            return;
        };
        let top = |column: u32| {
            if laid {
                force.column(grounds, seat, column).top
            } else {
                grounds.ground(seat, column).top
            }
        };
        for row in &force.rows {
            graph.lay_and_mark(row.column, top(row.column));
        }
        if force.queue {
            for cluster in grounds.waiting(seat) {
                for column in grounds.queued_in(seat, *cluster) {
                    graph.lay_and_mark(column, top(column));
                }
            }
        }
        graph.rejoin();
    }

    /// How `column` stands by the word of the force that is laid; with none
    /// laid, as `seat` knows it.
    pub(crate) fn force_column(&self, seat: SeatId, column: Node) -> Column {
        self.force_ground.column(&self.grounds, seat, column)
    }

    /// How `column` stands by the word of the force of `beacon`, of `seat`,
    /// asked for the one column.
    pub(crate) fn column_to_the_force(
        &self,
        seat: SeatId,
        beacon: BeaconId,
        column: Node,
    ) -> Column {
        (0..crate::math::index::row(self.units.len()))
            .filter(|row| self.raids_for(*row, beacon))
            .filter_map(|row| self.overlay_of(row)?.last_word(&self.grounds, column))
            // item 62: the key holds the whole word.
            .min_by_key(latest_first)
            .map_or_else(|| self.grounds.ground(seat, column), |row| row.what)
    }

    /// The ground `seat` knows, with the force's laid on it while it is.
    pub(crate) fn known_ground(&self, seat: SeatId) -> Option<Graph<'_>> {
        self.graph(seat, Purpose::Estimate)
    }
}
