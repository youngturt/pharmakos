// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a unit finds out about its way, and what it does then (M7's
//! `sense1c-walk`; `docs/design/sensing.md`, section 5).
//!
//! A unit learns what it meets for itself: a step the ground refuses teaches it
//! the columns that step read, in its sight or not, since it has bumped into
//! them, and a charge teaches the raiders of the Stake that bought it the
//! columns it cut, those at a Stake only what they see of it. Each writes to its holder as a look does
//! ([`super::ground`]), so the seat learns of it when the unit reports.
//!
//! Then it waits for its turn to look round for a way on
//! ([`crate::pathing::look`]), over its seat's ground with what it has learnt
//! laid on it ([`Overlay`]). Finding none, or with no room for what the step
//! taught it, it takes the border to the next cluster of its route for closed
//! and asks for a route without it. With none left it is shut in: it stands,
//! asks again when it learns of a column that stands otherwise than it knew, or
//! when the news of its seat's Stake it stands at reaches the ground about it,
//! and otherwise after `sensing.shut_in_wait_ms`, when its borders open and it
//! forgets what it cannot see.
//!
//! So no walk is asked for ever without something new: a refused step teaches a
//! column, or leaves the unit farther along its route, or closes one of the
//! map's borders, and after that it waits. A column a unit has no room for is no
//! news to it.

use super::World;
use crate::ground::{Column, GroundBlocks, GroundTables, Learnt};
use crate::pathing::graph::Graphs;
use crate::pathing::look::{Square, way_out, way_round};
use crate::pathing::route::Terms;
use crate::pathing::router::{Refused, WalkState};
use crate::pathing::surface::Node;
use crate::picture::Holder;
use crate::tables::SeatId;

/// Whose word of the ground one unit goes by: its seat's, with what it and
/// those it stands with have learnt laid over it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Overlay {
    pub(super) seat: SeatId,
    /// The unit's own list, where it holds one.
    pub(super) unit: Option<usize>,
    /// The list of the group it stands with, cut off from its core.
    pub(super) group: Option<usize>,
    /// Whether what its seat was told and waits counts: at a Stake in touch.
    pub(super) queue: bool,
}

impl Overlay {
    /// The word of `column` seen last, and of two seen on one tick its own.
    /// `None` where nobody it goes by has one.
    pub(super) fn last_word(self, grounds: &GroundTables, column: u32) -> Option<Learnt> {
        let of = |blocks: &GroundBlocks, b: Option<usize>| blocks.of(b?, column);
        let told = grounds.told(self.seat, column);
        let queued = self.queue.then(|| grounds.queued(self.seat, column));
        [
            told,
            queued.flatten(),
            of(&grounds.groups, self.group),
            of(&grounds.units, self.unit),
        ]
        .into_iter()
        .flatten()
        // item 62: of two words of one tick the later in this fixed order counts.
        .max_by_key(|row| row.seen)
    }

    /// How `column` stands to it: by the word seen last, or as the map was made.
    pub(super) fn column(self, grounds: &GroundTables, column: u32) -> Column {
        self.last_word(grounds, column)
            .map_or_else(|| grounds.ground(self.seat, column), |row| row.what)
    }

    /// Every column of `square` a list has a word of, one with two words twice.
    fn columns<'a>(
        self,
        grounds: &'a GroundTables,
        square: &'a Square,
    ) -> impl Iterator<Item = u32> + 'a {
        let rows = |blocks: &'a GroundBlocks, b: Option<usize>| {
            b.map_or(&[][..], |b| blocks.rows(b)).iter()
        };
        let listed = rows(&grounds.groups, self.group)
            .chain(rows(&grounds.units, self.unit))
            .map(|row| row.column)
            .filter(|column| {
                let cluster = grounds.grid().cluster_of(*column);
                cluster
                    .and_then(|cluster| u16::try_from(cluster).ok())
                    .is_some_and(|cluster| square.holds(cluster))
            });
        let waiting = square
            .each()
            .filter(move |_| self.queue)
            .flat_map(move |cluster| grounds.queued_in(self.seat, u32::from(cluster)));
        listed.chain(waiting)
    }
}

/// How a look round ended.
enum Look {
    /// A way back to the unit's route, at this place of it.
    Back(usize),
    /// A way to where its seat's graph goes on from, or, with `true`, to where
    /// the unit is going.
    Out(bool),
    /// Its seat's graph has a way after all.
    Known,
    /// None.
    Nothing,
}

impl World {
    /// Every unit's ways: the borders it takes for closed, whether it is shut
    /// in, and what was counted of them.
    #[must_use]
    pub const fn ways(&self) -> &crate::pathing::ways::Ways {
        &self.ways
    }

    /// Whose word the unit in `row` goes by.
    pub(super) fn overlay_of(&self, row: usize) -> Option<Overlay> {
        let holder = self.holder_of_unit_row(row)?;
        let own = self.block_key(Holder::Unit(row));
        Some(Overlay {
            seat: self.units.seats().get(row).copied().map(SeatId::new)?,
            unit: (own.is_some() && self.grounds.units.key(row) == own).then_some(row),
            group: self.group_ground(holder),
            queue: matches!(holder, Holder::Seat(_)),
        })
    }

    /// The block of the list `holder` keeps, where it is a group cut off from its
    /// core that keeps one.
    pub(super) fn group_ground(&self, holder: Holder) -> Option<usize> {
        let Holder::Group(b) = holder else {
            return None;
        };
        let key = self.block_key(holder);
        (key.is_some() && self.grounds.groups.key(b) == key).then_some(b)
    }

    /// Every unit the ground refused a step on this tick learns the columns the
    /// step read, and waits for its turn to look round. One with no room for
    /// them gives up the border before it.
    pub(super) fn learn_from_refusals(&mut self) {
        let mut at: usize = 0;
        while let Some(refused) = self.router.refused().get(at).copied() {
            at = at.saturating_add(1);
            let kept = self.learn_a_refused_step(refused);
            self.ways.count_refused(refused.unit, self.tick.raw(), kept);
            if kept {
                self.router.look(refused.unit);
            } else {
                self.give_up_a_border(refused.unit);
            }
        }
    }

    /// The unit of `refused` learns the columns its step read: the one it
    /// stands on, the one it was to take, and a diagonal's two sides. `false`
    /// where it had no room for one of them, or made room by letting another
    /// column go.
    fn learn_a_refused_step(&mut self, refused: Refused) -> bool {
        let row = crate::math::index::row(refused.unit);
        let (fx, fy) = self.surface.coord_of(refused.from);
        let (tx, ty) = self.surface.coord_of(refused.to);
        let mut kept = true;
        for at in [[fx, fy], [tx, ty], [tx, fy], [fx, ty]] {
            kept &= self.unit_meets(row, at);
        }
        kept
    }

    /// The unit in `row` meets the column at `at`: it learns it, and has news
    /// where it stands otherwise than the unit knew. `false`, and no news, as
    /// [`World::learn_column`] answers it: what a unit has no room for would be
    /// news to it each time it met it.
    fn unit_meets(&mut self, row: usize, at: [i32; 2]) -> bool {
        let (Some(holder), Some(overlay)) = (self.holder_of_unit_row(row), self.overlay_of(row))
        else {
            return true;
        };
        let [x, y] = at;
        let Some(column) = self.grounds.grid().column(x, y) else {
            return true;
        };
        let top = i32::from(overlay.column(&self.grounds, column).top);
        let kept = self.learn_column(overlay.seat, holder, at);
        if let Ok(unit) = u32::try_from(row)
            && kept
            && top != self.surface.top(column)
        {
            self.ways.set_news(unit, true);
        }
        kept
    }

    /// The raiders of each Stake whose charge went off on this tick learn the
    /// columns it cut, once the ground stands as the cut left it. One that stands
    /// at a Stake learns those it sees, since the Stake hears what it learns, and
    /// news comes to a Stake by cable or on foot.
    pub(super) fn learn_the_cuts(&mut self) {
        let mut fired = core::mem::take(&mut self.fired_charges);
        let radius = self.rules.attack().charge_radius;
        for charge in &fired {
            let [x, y, _] = charge.centre;
            for row in 0..crate::math::index::row(self.units.len()) {
                if self.units.kinds().get(row) != Some(&crate::tables::UnitKind::Raider.id())
                    || self.sender_of(row) != Some(charge.beacon)
                {
                    continue;
                }
                let out = matches!(self.holder_of_unit_row(row), Some(Holder::Unit(_)));
                let sensor = self.unit_sensor(row);
                for [dx, dy] in disc(radius) {
                    let [x, y] = [x.saturating_add(dx), y.saturating_add(dy)];
                    if out || sensor.is_some_and(|at| at.sees_ground(&self.surface, x, y)) {
                        self.unit_meets(row, [x, y]);
                    }
                }
            }
        }
        fired.clear();
        self.fired_charges = fired;
    }

    /// Each drone whose edit this tick made learns the column it worked, which
    /// it may not see from where it stands.
    pub(super) fn learn_the_works(&mut self) {
        let mut worked = core::mem::take(&mut self.worked);
        for (unit, at) in &worked {
            self.unit_meets(crate::math::index::row(*unit), *at);
        }
        worked.clear();
        self.worked = worked;
    }

    /// `holder` was shown a column that stands otherwise than it knew, lower
    /// where it `fell`: the unit, or every unit that stands with the group.
    pub(super) fn has_news(&mut self, holder: Holder, fell: bool) {
        match holder {
            Holder::Unit(row) => {
                if let Ok(unit) = u32::try_from(row) {
                    self.unit_has_news(unit, fell);
                }
            }
            Holder::Group(_) => {
                for unit in 0..self.units.len() {
                    let row = crate::math::index::row(unit);
                    if (fell || !self.ways.has_news(unit))
                        && self.holder_of_unit_row(row) == Some(holder)
                    {
                        self.unit_has_news(unit, fell);
                    }
                }
            }
            Holder::Seat(_) => {}
        }
    }

    /// `unit` has news. Where a column `fell`, a wall may be down: one that walks
    /// round a border it took for closed opens it and asks again.
    fn unit_has_news(&mut self, unit: u32, fell: bool) {
        self.ways.set_news(unit, true);
        if fell
            && self.router.state(unit) == WalkState::Walking
            && !self.ways.closed(unit).is_none()
        {
            self.ways.open(unit);
            self.router.request(unit);
        }
    }

    /// The unit in `row` is sent somewhere else. It has not asked for a way there
    /// yet, so what it has learnt is news to that question.
    pub(super) fn begin_a_way(&mut self, unit: u32) {
        let row = crate::math::index::row(unit);
        self.ways.let_out(unit);
        if self.carries_ground(row) || !self.ways.closed(unit).is_none() {
            self.ways.set_news(unit, true);
        }
    }

    /// Whether the unit in `row` has learnt of ground its seat was not told of,
    /// and so may find a way its seat knows nothing of.
    pub(crate) fn carries_ground(&self, row: usize) -> bool {
        self.overlay_of(row)
            .and_then(|overlay| overlay.unit)
            .is_some_and(|b| !self.grounds.units.rows(b).is_empty())
    }

    /// The unit in `row` told a Stake what it had learnt, which its seat's graph
    /// takes in its turn: its borders open, and one that is shut in has news.
    pub(super) fn begin_again(&mut self, row: usize) {
        let Ok(unit) = u32::try_from(row) else {
            return;
        };
        self.ways.open(unit);
        if self.router.state(unit) == WalkState::Sealed {
            self.ways.set_news(unit, true);
        }
    }

    /// `seat`'s ground changed in `cluster`: the units that stand at its Stakes
    /// in touch hear it, and one that was refused near there begins again.
    pub(super) fn wake_those_near(&mut self, seat: SeatId, cluster: u32) {
        let Ok(cluster) = u16::try_from(cluster) else {
            return;
        };
        for unit in 0..self.units.len() {
            let row = crate::math::index::row(unit);
            let refused =
                self.router.state(unit) == WalkState::Sealed || !self.ways.closed(unit).is_none();
            if refused
                && self.units.seats().get(row) == Some(&seat.raw())
                && self.holder_of_unit_row(row) == Some(Holder::Seat(seat))
                && self
                    .node_of_unit(row)
                    .zip(self.graph(seat))
                    .is_some_and(|(at, graph)| Square::about(graph.clusters, at).holds(cluster))
            {
                self.begin_again(row);
            }
        }
    }

    /// The column the unit in `row` stands on.
    fn node_of_unit(&self, row: usize) -> Option<Node> {
        let [x, y, _] = self.units.positions().get(row).copied()?;
        self.surface.node_of(x.floor_voxels(), y.floor_voxels())
    }

    /// The column the unit in `row` is going to.
    fn goal_of_unit(&self, row: usize) -> Option<Node> {
        let [x, y, _] = self.units.destinations().get(row).copied()?;
        self.surface.node_of(x.floor_voxels(), y.floor_voxels())
    }

    /// Each unit that is shut in asks for a way again if it has news, or if it
    /// has waited long enough: then it opens its borders and forgets what it
    /// cannot see. One that walks, or has nowhere to go, is shut in no longer.
    pub(super) fn wake_the_shut_in(&mut self) {
        let now = self.tick.raw();
        let wait = self.rules.sensing().shut_in_wait_ticks.get();
        for unit in 0..self.units.len() {
            match self.router.state(unit) {
                WalkState::Idle | WalkState::Walking => self.ways.let_out(unit),
                WalkState::Sealed => {
                    let waited = self
                        .ways
                        .shut_since(unit)
                        .is_none_or(|since| now.saturating_sub(since) >= wait);
                    if waited {
                        self.ways.open(unit);
                        self.forget_the_unseen(crate::math::index::row(unit));
                        self.ways.set_news(unit, true);
                    }
                    if self.ways.has_news(unit) {
                        self.router.request(unit);
                    }
                }
                WalkState::Waiting | WalkState::Looking => {}
            }
        }
    }

    /// The unit in `row` forgets every column it learnt and cannot see.
    fn forget_the_unseen(&mut self, row: usize) {
        let Some(b) = self.overlay_of(row).and_then(|overlay| overlay.unit) else {
            return;
        };
        let sensor = self.unit_sensor(row);
        let mut at: usize = 0;
        while let Some(held) = self.grounds.units.rows(b).get(at).copied() {
            let seen = self
                .grounds
                .grid()
                .place(held.column)
                .zip(sensor)
                .is_some_and(|([x, y], sensor)| sensor.sees_ground(&self.surface, x, y));
            if seen {
                at = at.saturating_add(1);
            } else {
                self.grounds.unit_forgets(b, held.column);
            }
        }
    }

    /// **The turns of the look round**: each tick deals
    /// `sensing.surprise_searches_per_tick` places to the seats the match began
    /// with as the ground's are dealt ([`World::take_ground_turns`]), and at its
    /// place the next of a seat's units to wait for one looks, round and round.
    pub(super) fn take_looks(&mut self) {
        let places = self.rules.sensing().surprise_searches_per_tick.get();
        let first = u64::from(self.tick.raw()).saturating_mul(u64::from(places));
        for place in 0..places {
            let turn = first
                .saturating_add(u64::from(place))
                .checked_rem(u64::from(self.seats.len()))
                .and_then(|seat| u8::try_from(seat).ok());
            // E7: rule: a world with no seats has no turns
            let Some(seat) = turn.map(SeatId::new) else {
                return;
            };
            if let Some(unit) = self.next_to_look(seat) {
                self.ways
                    .set_next(usize::from(seat.raw()), unit.saturating_add(1));
                self.look_round(unit);
            }
        }
    }

    /// The first of `seat`'s units that waits to look round, from its place in
    /// the unit table on.
    fn next_to_look(&self, seat: SeatId) -> Option<u32> {
        let count = self.units.len();
        let from = self.ways.next(usize::from(seat.raw())).min(count);
        (from..count).chain(0..from).find(|unit| {
            let row = crate::math::index::row(*unit);
            self.router.state(*unit) == WalkState::Looking
                && self.units.seats().get(row) == Some(&seat.raw())
                && self
                    .units
                    .hit_points()
                    .get(row)
                    .is_some_and(|hp| hp.is_alive())
        })
    }

    /// `unit` looks round for a way on, and does as it finds.
    fn look_round(&mut self, unit: u32) {
        let now = self.tick.raw();
        self.ways.set_news(unit, false);
        let on_a_route = !self.router.route(unit).is_empty();
        let mut way = core::mem::take(&mut self.scratch.leg);
        let look = self.search_round(unit, &mut way);
        match look {
            Look::Back(rejoin) => self.router.take_way(unit, &way, Some(rejoin), false),
            Look::Out(whole) => self.router.take_way(unit, &way, None, whole),
            Look::Known => self.router.request(unit),
            Look::Nothing if on_a_route => self.give_up_a_border(unit),
            Look::Nothing => self.shut_in(unit),
        }
        self.scratch.leg = way;
        let found = matches!(look, Look::Back(_) | Look::Out(_));
        if found {
            self.ways.let_out(unit);
        }
        if !matches!(look, Look::Known) {
            self.ways.count_look(unit, now, found);
        }
    }

    /// Lay what `unit` goes by over its seat's ground, search, and take it up
    /// again. The way is written into `way`.
    fn search_round(&mut self, unit: u32, way: &mut Vec<Node>) -> Look {
        let row = crate::math::index::row(unit);
        let (Some(overlay), Some(start), Some(goal)) = (
            self.overlay_of(row),
            self.node_of_unit(row),
            self.goal_of_unit(row),
        ) else {
            return Look::Nothing;
        };
        let seat = usize::from(overlay.seat.raw());
        let cursor = crate::math::index::row(self.router.route_cursor(unit));
        let on_a_route = self.router.route(unit).get(cursor) == Some(&start);
        if !on_a_route && self.knows_a_way(overlay.seat, start, goal) {
            return Look::Known;
        }
        let Some(graph) = self.graph(overlay.seat) else {
            return Look::Nothing;
        };
        let square = Square::about(graph.clusters, start);
        if let Some(graph) = self.seat_graphs.get_mut(seat) {
            for column in overlay.columns(&self.grounds, &square) {
                graph.lay(column, overlay.column(&self.grounds, column).top);
            }
        }
        let graphs = Graphs {
            seats: &self.seat_graphs,
            grounds: &self.grounds,
            rules: &self.rules,
        };
        let look = if let Some(graph) = graphs.of(overlay.seat) {
            let surcharge = super::surcharge_in(
                (&self.route_zones, &self.route_spans),
                self.rules.attack().step_multiplier,
                unit,
            );
            let terms = Terms::new(surcharge, graph.price, self.ways.closed(unit));
            if on_a_route {
                let route = (self.router.route(unit), cursor);
                way_round(graph, &mut self.scratch, &square, terms, route, way)
                    .map_or(Look::Nothing, Look::Back)
            } else {
                let known = |node: Node| self.grounds.ground(overlay.seat, node).top;
                let ends = (start, goal);
                if way_out(graph, &mut self.scratch, &square, terms, ends, known, way) {
                    Look::Out(way.last() == Some(&goal))
                } else {
                    Look::Nothing
                }
            }
        } else {
            Look::Nothing
        };
        if let Some(graph) = self.seat_graphs.get_mut(seat) {
            for column in overlay.columns(&self.grounds, &square) {
                graph.lay(column, self.grounds.ground(overlay.seat, column).top);
            }
        }
        look
    }

    /// Whether the unit in `row`, on `at`, goes by a word of a column near it
    /// that is not in its seat's graph.
    fn has_a_word_near(&self, row: usize, at: Node) -> bool {
        let own = self.overlay_of(row);
        own.zip(own.and_then(|own| self.graph(own.seat)))
            .is_some_and(|(own, graph)| {
                let square = Square::about(graph.clusters, at);
                own.columns(&self.grounds, &square).next().is_some()
            })
    }

    /// Whether `seat`'s graph has a way from `from` to `to`.
    fn knows_a_way(&self, seat: SeatId, from: Node, to: Node) -> bool {
        self.graph(seat)
            .is_some_and(|graph| graph.connected(from, to))
    }

    /// `unit` takes the border to the next cluster of its route for closed, and
    /// asks for a route without it; or, with none before it, is shut in.
    fn give_up_a_border(&mut self, unit: u32) {
        let cursor = crate::math::index::row(self.router.route_cursor(unit));
        let seat = self.units.seats().get(crate::math::index::row(unit));
        let border = seat.and_then(|seat| {
            let clusters = self.graph(SeatId::new(*seat))?.clusters;
            let ahead = self.router.route(unit).iter().skip(cursor);
            let mut ahead = ahead.map(|node| clusters.cluster_of(*node));
            let here = ahead.next()?;
            let next = ahead.find(|cluster| *cluster != here)?;
            let [first, ..] = clusters.borders_between(here, next);
            first
        });
        match border {
            Some(border) => {
                self.ways.close(unit, border);
                self.router.request(unit);
            }
            None => self.shut_in(unit),
        }
    }

    /// `unit` knows of no way on: it stands.
    fn shut_in(&mut self, unit: u32) {
        self.router.seal(unit);
        self.ways.shut_in(unit, self.tick.raw());
        self.ways.set_news(unit, false);
    }

    /// Each unit this tick's serving found no route for looks round for one if
    /// it has news, its seat knows of no way and it goes by a word about the
    /// ground near it that its seat's graph has not taken, asks again without its
    /// closed borders if they alone were in the way, and is shut in otherwise.
    pub(super) fn settle_the_sealed(&mut self) {
        let mut at: usize = 0;
        while let Some(unit) = self.router.sealed_this_tick().get(at).copied() {
            at = at.saturating_add(1);
            let row = crate::math::index::row(unit);
            let ends = self.node_of_unit(row).zip(self.goal_of_unit(row));
            let seat = self.units.seats().get(row).copied().map(SeatId::new);
            let (Some((from, to)), Some(seat), true) = (ends, seat, self.ways.has_news(unit))
            else {
                self.shut_in(unit);
                continue;
            };
            let closed = !self.ways.closed(unit).is_none();
            self.ways.open(unit);
            if !self.knows_a_way(seat, from, to) {
                if self.has_a_word_near(row, from) {
                    self.router.look(unit);
                    self.ways.begin_waiting(unit, self.tick.raw());
                } else {
                    self.shut_in(unit);
                }
            } else if closed {
                self.ways.set_news(unit, false);
                self.router.request(unit);
            } else {
                self.shut_in(unit);
            }
        }
    }
}

/// The columns of a cut of `radius`, as steps from its centre
/// ([`crate::voxels::VoxelStore::cut`]).
fn disc(radius: i32) -> impl Iterator<Item = [i32; 2]> {
    let within = radius.saturating_mul(radius);
    (-radius..=radius).flat_map(move |dy| {
        (-radius..=radius)
            .filter(move |dx| {
                dx.saturating_mul(*dx).saturating_add(dy.saturating_mul(dy)) <= within
            })
            .map(move |dx| [dx, dy])
    })
}
