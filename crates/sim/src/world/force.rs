// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The one ground a raid asks, and the one a drone asks (M7's `sense1c-walk`;
//! `docs/design/sensing.md`, section 5): its seat's, with what the force or the
//! drone has learnt laid on it.
//!
//! The force is the living raiders of one Attack Stake, or of one that goes on
//! without its Stake ([`crate::attack::force`]). What each goes by
//! ([`super::ways::Overlay`]) is one word of the ground between them, the word
//! seen last of each column. While one of the force is in the field, a raider at a
//! Stake has no word in it: what that Stake has heard since reaches the others by
//! no wire ([`World::speakers_of`]). A raid asks it whether its way is sealed, whether
//! the wall it means to blow still stands, whether its carrier reaches the place
//! to plant at, and where to cut ([`crate::attack`]). So a wall blown open is a
//! gap to the raid that blew it, out of touch or not, and one its force has not
//! seen fall still stands to it.
//!
//! A drone of a group cut off from its core knows what the group has seen, and
//! its seat does not. Its program chooses where to stand over that ground, so it
//! never sets out for the far side of a wall it raised itself.

use super::World;
use crate::attack::Party;
use crate::ground::{Column, GroundBlocks, GroundTables, Learnt};
use crate::pathing::graph::Graph;
use crate::pathing::meet::{Joins, Meeting, meeting};
use crate::pathing::surface::Node;
use crate::picture::Holder;
use crate::reserved::Reserved;
use crate::seams::Meter;
use crate::tables::{BeaconId, SeatId, UnitKind};

/// What a force or a drone has learnt, gathered for its questions; empty
/// between them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct ForceGround {
    /// Each column on a list of the force's, ascending, by the word seen last.
    rows: Reserved<Learnt>,
    /// The groups whose lists are in `rows`.
    groups: Reserved<usize>,
    /// Whether the force stands at a Stake in touch, and so goes by what its seat
    /// was told and waits.
    queue: bool,
    /// Whether walks are priced over what is laid, so the whole graph is mended
    /// to it, and not what joins it alone.
    walked: bool,
    /// The drone's word that is laid.
    drone: Option<DroneWord>,
    /// Whether it holds a column otherwise than the drone's seat does.
    otherwise: bool,
    /// What was found over the drone's ground while it is laid.
    joins: Joins,
}

/// Whose words a drone goes by: its seat, and the blocks of its group and its
/// own that hold any.
type DroneWord = (SeatId, Option<usize>, Option<usize>);

impl ForceGround {
    /// Room for the lists of `units` units of `unit_room` columns and of
    /// `beacons` groups of `group_room`, on a map of `columns`.
    pub(super) fn new(
        (units, unit_room): (u32, u32),
        (beacons, group_room): (u32, u32),
        columns: u32,
    ) -> ForceGround {
        let rows = units
            .saturating_mul(unit_room)
            .saturating_add(beacons.saturating_mul(group_room));
        ForceGround {
            rows: Reserved::with_capacity(crate::math::index::row(rows)),
            groups: Reserved::with_capacity(crate::math::index::row(beacons)),
            queue: false,
            walked: false,
            drone: None,
            otherwise: false,
            joins: Joins::new(columns),
        }
    }

    fn clear(&mut self) {
        self.rows.clear();
        self.groups.clear();
        self.queue = false;
        self.walked = false;
        self.drone = None;
        self.otherwise = false;
        self.joins.clear();
    }

    /// Keep one word of each column, the one seen last, ascending by column.
    fn keep_the_latest(&mut self) {
        // item 62: the key holds the whole row, so two that tie are the same.
        self.rows
            .sort_unstable_by_key(|row| (row.column, latest_first(row)));
        self.rows.dedup_by_key(|row| row.column);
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
    /// Whose the unit in `row` is: the force it is out with by a record of its own
    /// ([`crate::attack::force`]), the record of the orders it left with
    /// ([`crate::kept`]), or the Stake it is homed to.
    pub(crate) fn party_of(&self, row: usize) -> Option<Party> {
        let unit = *self.units.ids().get(row)?;
        let home = *self.units.homes().get(row)?;
        let kept = || self.kept.key_of(unit).map(Party::Kept);
        let force = self.attack.force_of(unit).map(Party::Force);
        Some(force.or_else(kept).unwrap_or(Party::Stake(home)))
    }

    /// Whose `unit` is ([`World::party_of`]); `None` for one no longer in the world. Two
    /// living raiders of one party went out by the same orders.
    #[must_use]
    pub fn party_of_unit(&self, unit: crate::tables::UnitId) -> Option<Party> {
        self.party_of(self.units.row_of(unit).ok()?.index())
    }

    /// The Stake that counts the unit in `row` as its own: its home, or, for one out
    /// by a record, the Stake that sent it, standing or not.
    pub(crate) fn sender_of(&self, row: usize) -> Option<BeaconId> {
        match self.party_of(row)? {
            Party::Kept(key) => self.kept.record(key).map(|kept| kept.sender),
            party => self.attack.sender_of(party),
        }
    }

    /// Whether the unit in `row` lives and is of `party`.
    pub(crate) fn is_of_party(&self, row: usize, party: Party) -> bool {
        // Most are not, and the home says so for one lookup.
        if let Party::Stake(home) = party
            && self.units.homes().get(row) != Some(&home)
        {
            return false;
        }
        self.party_of(row) == Some(party)
            && self
                .units
                .hit_points()
                .get(row)
                .is_some_and(|hp| hp.is_alive())
    }

    /// Whether the unit in `row` is one of the raiders of `party`.
    pub(crate) fn raids_for(&self, row: usize, party: Party) -> bool {
        self.units.kinds().get(row) == Some(&UnitKind::Raider.id()) && self.is_of_party(row, party)
    }

    /// The unit rows whose word the raiders of `party` go by, ascending:
    /// its raiders in the field, or all of them where none is.
    pub(crate) fn speakers_of(&self, party: Party) -> impl Iterator<Item = usize> + '_ {
        let rows = 0..crate::math::index::row(self.units.len());
        let out = rows
            .clone()
            .any(|row| self.raids_for(row, party) && self.unit_in_the_field(row));
        rows.filter(move |row| {
            self.raids_for(*row, party) && (!out || self.unit_in_the_field(*row))
        })
    }

    /// Lay what the raiders of `party` have learnt over `seat`'s graph, which
    /// answers for that ground until [`World::take_up_the_force`]: whether a way
    /// joins two places of it and, where it is `walked`, what the walk costs.
    pub(crate) fn lay_the_force(&mut self, seat: SeatId, party: Party, walked: bool) {
        let mut force = core::mem::take(&mut self.force_ground);
        force.clear();
        force.walked = walked;
        for row in self.speakers_of(party) {
            let Some(overlay) = self.overlay_of(row) else {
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
        force.keep_the_latest();
        self.force_ground = force;
        self.lay_force_tops(seat, true);
    }

    /// Lay what the Stakes of the group `picture` know over `seat`'s graph, as
    /// [`World::lay_the_force`] lays a force's: what a group cut off from its core
    /// has learnt, or what the seat was told and waits.
    pub(crate) fn lay_the_group(&mut self, seat: SeatId, picture: Holder, walked: bool) {
        let mut force = core::mem::take(&mut self.force_ground);
        force.clear();
        force.walked = walked;
        force.queue = matches!(picture, Holder::Seat(_));
        if let Some(b) = self.group_ground(picture) {
            force.rows.extend_from_slice(self.grounds.groups.rows(b));
        }
        self.force_ground = force;
        self.lay_force_tops(seat, true);
    }

    /// How `column` stands to the Stakes of the group `picture`, of `seat`: by the
    /// word seen last, asked for the one column.
    pub(crate) fn column_to_a_group(&self, seat: SeatId, picture: Holder, column: Node) -> Column {
        let overlay = super::ways::Overlay {
            seat,
            unit: None,
            group: self.group_ground(picture),
            queue: matches!(picture, Holder::Seat(_)),
        };
        overlay.column(&self.grounds, column)
    }

    /// Lay what the drone in `row` goes by over its seat's heights for its
    /// program: [`World::a_way_joins`] answers for that ground until another
    /// drone's is laid or [`World::take_up_the_drones`]. What its seat was told
    /// and waits is not laid: it is the seat's own ground within seconds.
    pub(crate) fn lay_the_drones(&mut self, row: usize) {
        let Some(overlay) = self.overlay_of(row) else {
            return;
        };
        let held =
            |blocks: &GroundBlocks, b: Option<usize>| b.filter(|b| !blocks.rows(*b).is_empty());
        let group = held(&self.grounds.groups, overlay.group);
        let unit = held(&self.grounds.units, overlay.unit);
        let word = (group.is_some() || unit.is_some()).then_some((overlay.seat, group, unit));
        let laid = self.force_ground.drone;
        if word == laid || (word.is_none() && laid.is_none_or(|(seat, ..)| seat != overlay.seat)) {
            return;
        }
        self.take_up_the_drones();
        let Some((seat, group, unit)) = word else {
            return;
        };
        let force = &mut self.force_ground;
        force.drone = word;
        let rows = |blocks: &GroundBlocks, b: Option<usize>, to: &mut Reserved<Learnt>| {
            if let Some(b) = b {
                to.extend_from_slice(blocks.rows(b));
            }
        };
        rows(&self.grounds.groups, group, &mut force.rows);
        rows(&self.grounds.units, unit, &mut force.rows);
        force.keep_the_latest();
        if let Some(graph) = self.seat_graphs.get_mut(usize::from(seat.raw())) {
            let mut otherwise = false;
            for row in &force.rows {
                let top = force.column(&self.grounds, seat, row.column).top;
                otherwise |= graph.lay(row.column, top);
            }
            force.otherwise = otherwise;
        }
    }

    /// Take up again what [`World::lay_the_drones`] laid.
    pub(crate) fn take_up_the_drones(&mut self) {
        let force = &mut self.force_ground;
        let Some((seat, ..)) = force.drone else {
            return;
        };
        if let Some(graph) = self.seat_graphs.get_mut(usize::from(seat.raw())) {
            for row in &force.rows {
                graph.lay(row.column, self.grounds.ground(seat, row.column).top);
            }
        }
        force.clear();
    }

    /// Whether a way joins the columns `a` and `b` over the ground `seat` knows,
    /// or over the ground of its drone while that is laid. Past the square about
    /// the two ([`crate::pathing::meet`]) a drone goes by its seat's. One unit to
    /// `meter` a column searched.
    pub(crate) fn a_way_joins<M: Meter + ?Sized>(
        &self,
        seat: SeatId,
        (a, b): (Node, Node),
        meter: &M,
    ) -> bool {
        let Some(graph) = self.graph(seat) else {
            return false;
        };
        let force = &self.force_ground;
        if !force.otherwise || force.drone.is_none_or(|(whose, ..)| whose != seat) {
            return graph.connected(a, b);
        }
        let (met, searched) = meeting(graph.surface, &force.joins, a, b);
        meter.rows(searched);
        match met {
            Meeting::Joined => true,
            Meeting::Apart => false,
            Meeting::Out(a, b) => graph.connected(a, b),
        }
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
        if force.walked {
            graph.mend(&mut self.scratch);
        } else {
            graph.rejoin();
        }
    }

    /// How `column` stands by the word of the force that is laid; with none
    /// laid, as `seat` knows it.
    pub(crate) fn force_column(&self, seat: SeatId, column: Node) -> Column {
        self.force_ground.column(&self.grounds, seat, column)
    }

    /// How `column` stands by the word of the raiders of `party`, of `seat`,
    /// asked for the one column.
    pub(crate) fn column_to_the_force(&self, seat: SeatId, party: Party, column: Node) -> Column {
        self.speakers_of(party)
            .filter_map(|row| self.overlay_of(row)?.last_word(&self.grounds, column))
            // item 62: the key holds the whole word.
            .min_by_key(latest_first)
            .map_or_else(|| self.grounds.ground(seat, column), |row| row.what)
    }

    /// The ground `seat` knows, with the force's laid on it while it is.
    pub(crate) fn known_ground(&self, seat: SeatId) -> Option<Graph<'_>> {
        self.graph(seat)
    }
}
