// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How each seat's ground is learnt, moved and told (M7's `sense1c-ground`;
//! `docs/design/sensing.md`, section 5; [`crate::ground`]).
//!
//! A sensor writes the ground it sees to its holder, as it writes a look
//! ([`World::holder_at_walk`]): the seat's queue, a unit's own list, or the list
//! of a group cut off from its core. A list moves as looks do: reported at a
//! Stake, copied by a cut, told to the seat by a join, and read by a commander
//! that stands by as the Push closes. What the seat is told waits its turn
//! ([`World::take_ground_turns`]).
//!
//! Survey asks a seat's ground which cells are explored ([`crate::survey`]),
//! and what the seat is told of a way is asked of the graph over it
//! ([`crate::pathing::graph`]).

use super::{World, graphs_for};
use crate::attack::Party;
use crate::events::{Emission, EventKind};
use crate::ground::{
    Ask, Column, Grid, GroundBlocks, GroundList, GroundRooms, GroundTables, Learnt, Made,
    SeatGround, Word, Wrote, column_as_seen,
};
use crate::knowledge::AssetId;
use crate::math::fixed::Fx;
use crate::picture::{Holder, NO_HOLDER};
use crate::rules::RulesTable;
use crate::sight::{Gaze, Sensor};
use crate::tables::{BeaconId, SeatId, UnitId, UnitKind};
use crate::terrain::GeneratedSurface;
use crate::voxels::{CHUNK_EDGE_I32, VoxelStore};

/// The rooms of the ground tables in a match of `seats` seats whose tables hold
/// `beacons` and `units` rows.
pub(crate) fn ground_rooms_of(
    rules: &RulesTable,
    seats: u32,
    beacons: u32,
    units: u32,
) -> GroundRooms {
    let sensing = rules.sensing();
    GroundRooms {
        seats,
        units,
        beacons,
        unit_columns: sensing.unit_ground_room.get(),
        group_columns: sensing.group_ground_room.get(),
    }
}

/// The map as it was generated. `voxels` is the map before any edit.
pub(crate) fn made_columns(
    grid: Grid,
    voxels: &VoxelStore,
    surface: &GeneratedSurface,
    features: &crate::features::FeatureTable,
) -> Made {
    let read = |[x, y]: [i32; 2], feature: Option<&crate::features::Feature>| {
        // E7: rule: a column with no ground tops out at -1, as the pathing surface has it
        let top = surface.top(x, y).unwrap_or(-1);
        column_as_seen(None, [x, y], top, voxels, feature)
    };
    let ore_down = |[x, y]: [i32; 2], top: i32| {
        (0..crate::features::SEAM_DEPTH_VOXELS)
            .take_while(|depth| {
                let held = voxels.get([x, y, top.saturating_sub(*depth)]);
                held.is_some_and(|held| held.ore_richness().is_some())
            })
            .fold(0_i32, |deep, _| deep.saturating_add(1))
    };
    let mut ore: Vec<(u32, i32)> = Vec::new();
    let mut columns: Vec<Column> = (0..grid.columns())
        .map_while(|column| grid.place(column))
        .map(|at| read(at, None))
        .collect();
    for feature in features.features() {
        for at in &feature.footprint {
            let Some(column) = grid.column(at.x, at.y) else {
                continue;
            };
            if let Some(slot) = columns.get_mut(crate::math::index::row(column)) {
                *slot = read([at.x, at.y], Some(feature));
            }
            if feature.kind == crate::features::FeatureKind::Seam {
                ore.push((column, ore_down([at.x, at.y], at.top)));
            }
        }
    }
    // A column lies in one feature, so the ids are distinct.
    ore.sort_unstable();
    Made { columns, ore }
}

/// One part in how many of a unit's ground room the list of the Stake it leaves
/// may take: the rest stays free for what it learns on its way.
///
/// PLACEHOLDER: the share of a unit's ground room its Stake's list may take, one half — owner, at S4's stage demo.
const HANDED_SHARE: u32 = 2;

/// The square of how far the columns `a` and `b` lie apart.
fn square_between([ax, ay]: [i32; 2], [bx, by]: [i32; 2]) -> i64 {
    let apart = |a: i32, b: i32| i64::from(a).saturating_sub(i64::from(b));
    let (dx, dy) = (apart(ax, bx), apart(ay, by));
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}

/// Whose list a telling reads: a unit's by its row, or a group's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    Unit(usize),
    Group(usize),
    /// A group's as it stood before the pass that re-forms the groups.
    Before(usize),
}

impl World {
    /// `seat`'s ground (`sensing.md`, section 5): its columns, what waits over
    /// them, its vents and seams, the cells it has seen, and one digest of them
    /// all. `None` for a seat the match has not got.
    #[must_use]
    pub fn ground_of(&self, seat: SeatId) -> Option<SeatGround<'_>> {
        (u32::from(seat.raw()) < self.seats.len())
            .then(|| SeatGround::new(seat, &self.grounds, &self.features))
    }

    /// Every table of the seats' grounds.
    #[must_use]
    pub const fn grounds(&self) -> &GroundTables {
        &self.grounds
    }

    /// What the unit `unit` knows of the ground and has not told, or `None` for
    /// one that carries nothing or is no longer in the world. A read, as
    /// [`World::unit_knows`] is.
    #[must_use]
    pub fn ground_carried_by(&self, unit: UnitId) -> Option<GroundList<'_>> {
        let row = self.units.row_of(unit).ok()?.index();
        self.read_list(Source::Unit(row))
    }

    /// What the group of the Stake `beacon` knows of the ground and has not
    /// told, or `None` where that is nothing, for a Stake in touch, whose looks
    /// go to its seat, and for one that no longer stands.
    #[must_use]
    pub fn ground_kept_at(&self, beacon: BeaconId) -> Option<GroundList<'_>> {
        match self.picture_of_beacon(beacon)? {
            Holder::Group(row) => self.read_list(Source::Group(row)),
            Holder::Seat(_) | Holder::Unit(_) => None,
        }
    }

    /// `source`'s list, where it holds anything.
    fn read_list(&self, source: Source) -> Option<GroundList<'_>> {
        let (blocks, b) = self.blocks_of(source)?;
        blocks.holds(b).then(|| GroundList::new(blocks, b))
    }

    /// `source`'s blocks and block, while the block is kept for who it names.
    fn blocks_of(&self, source: Source) -> Option<(&GroundBlocks, usize)> {
        let (blocks, b, holder) = match source {
            Source::Unit(row) => (&self.grounds.units, row, Holder::Unit(row)),
            Source::Group(row) => (&self.grounds.groups, row, Holder::Group(row)),
            Source::Before(row) => (self.grounds.set_aside(), row, Holder::Group(row)),
        };
        let key = self.block_key(holder);
        (key.is_some() && blocks.key(b) == key).then_some((blocks, b))
    }

    /// The columns `source` learnt.
    fn list(&self, source: Source) -> &[Learnt] {
        self.blocks_of(source)
            .map_or(&[], |(blocks, b)| blocks.rows(b))
    }

    /// How the column `[x, y]` stands, as `seat` sees it.
    pub(super) fn true_column(&self, seat: SeatId, [x, y]: [i32; 2]) -> Column {
        let top = self
            .surface
            .node_of(x, y)
            .map_or(-1, |node| self.surface.top(node));
        let made = self.grounds.made(x, y);
        // The map is generated with every vent and seam open, so only a column
        // of one is made open.
        let feature = (made.open)
            .then(|| self.features.at_column(x, y))
            .flatten()
            .and_then(|index| self.features.get(index));
        let here = self.grounds.made_at(x, y, top);
        column_as_seen(Some((seat, made, here)), [x, y], top, &self.voxels, feature)
    }

    /// Hold every column of the map against what each seat knows of it: what a
    /// restore works out again.
    pub(super) fn compare_all_ground(&mut self) {
        for column in 0..self.grounds.grid().columns() {
            if let Some(at) = self.grounds.grid().place(column) {
                self.compare_ground(column, at);
            }
        }
    }

    /// The work [`World::compare_settled_ground`] did on the last tick, done
    /// again, which changes nothing: for a harness to time on a copy.
    pub fn compare_ground_directly(&mut self) {
        self.compare_settled_ground();
    }

    /// The look at the ground of every sensor of `seat`'s, taken now: for a
    /// harness to time on a copy.
    pub fn look_at_ground_directly(&mut self, seat: SeatId) {
        self.look_at_the_ground(seat);
    }

    /// Tell `seat` how the whole map stands, as if a sensor of its in touch had
    /// this tick looked at every column and into every cell. What stands
    /// otherwise than the seat was told waits its turns. For a harness.
    pub fn tell_ground_directly(&mut self, seat: SeatId) {
        for column in 0..self.grounds.grid().columns() {
            if self.grounds.asks(Ask::Unheard, seat, column)
                && let Some(at) = self.grounds.grid().place(column)
            {
                let row = self.as_seen_now(seat, column, at);
                self.lay_ground(seat, row, Word::Seen);
            }
        }
        for cell in 0..self.grounds.grid().cells() {
            self.grounds.see(seat, cell);
        }
    }

    /// [`World::tell_ground_directly`], and every turn taken at once, each
    /// cluster mended in its own: the seat walks by the map as it stands, with
    /// no fog price on it. For a harness, whose layout went up out of sight.
    pub fn know_ground_directly(&mut self, seat: SeatId) {
        self.tell_ground_directly(seat);
        while let Some(cluster) = self.take_a_turn(seat) {
            self.mend_the_graphs();
            self.wake_those_near(seat, cluster);
        }
    }

    /// Hold the column at `at` against what each seat knows of it.
    fn compare_ground(&mut self, column: u32, at: [i32; 2]) {
        for seat in (0..=u8::MAX)
            .take(crate::math::index::row(self.seats.len()))
            .map(SeatId::new)
        {
            let truth = self.true_column(seat, at);
            self.grounds.compare(seat, column, truth);
        }
    }

    /// Hold the columns of every chunk the tick changed against what each seat
    /// knows of them, once the pathing surface has their tops.
    pub(super) fn compare_settled_ground(&mut self) {
        for at in 0..self.voxels.settled().len() {
            let corner = |world: &World, at: usize| {
                let chunk = world.voxels.settled().get(at).copied()?;
                let [x, y, _] = world.voxels.chunk_origin(chunk)?;
                Some([x, y])
            };
            let Some([x0, y0]) = corner(self, at) else {
                continue;
            };
            // One pass for a stack of chunks: they hold the same columns.
            if (0..at).any(|before| corner(self, before) == Some([x0, y0])) {
                continue;
            }
            for dy in 0..CHUNK_EDGE_I32 {
                for dx in 0..CHUNK_EDGE_I32 {
                    let place = [x0.saturating_add(dx), y0.saturating_add(dy)];
                    let [x, y] = place;
                    if let Some(column) = self.grounds.grid().column(x, y) {
                        self.compare_ground(column, place);
                    }
                }
            }
        }
    }

    /// **The seats' turns** (`sensing.md`, section 5): each tick deals
    /// `sensing.ground_clusters_per_tick` places to the seats the match began
    /// with, round and round, and at its place a seat's oldest waiting cluster
    /// changes in its ground, whole. The places are dealt by the tick alone: a
    /// seat with nothing waiting leaves its place empty, and one out of the
    /// match keeps its turns, so how long a seat waits tells it nothing of what
    /// the others were told.
    ///
    /// The seat's graph is mended with the cluster its turn took
    /// ([`crate::pathing::graph`]), once a seat and tick.
    pub(super) fn take_ground_turns(&mut self) {
        let places = self.rules.sensing().ground_clusters_per_tick.get();
        let first = u64::from(self.tick.raw()).saturating_mul(u64::from(places));
        for place in 0..places {
            let turn = first
                .saturating_add(u64::from(place))
                .checked_rem(u64::from(self.seats.len()))
                .and_then(|seat| u8::try_from(seat).ok());
            // E7: rule: a world with no seats has no turns
            let Some(seat) = turn else {
                return;
            };
            if let Some(cluster) = self.take_a_turn(SeatId::new(seat)) {
                self.wake_those_near(SeatId::new(seat), cluster);
            }
        }
        self.mend_the_graphs();
    }

    /// `seat`'s oldest waiting cluster changes in its ground, and its graph is
    /// marked there. The cluster, or `None` where nothing waits.
    fn take_a_turn(&mut self, seat: SeatId) -> Option<u32> {
        let cluster = self.grounds.take_turn(seat)?;
        if let Some(graph) = self.seat_graphs.get_mut(usize::from(seat.raw())) {
            graph.take(&self.grounds, seat, cluster);
        }
        Some(cluster)
    }

    /// Mend each seat's graph where its turns marked it.
    fn mend_the_graphs(&mut self) {
        for graph in &mut self.seat_graphs {
            graph.mend(&mut self.scratch);
        }
    }

    /// Build each seat's graph again from its restored ground: the first seat's
    /// whole, and each other's from it.
    pub(super) fn rebuild_seat_graphs(&mut self) {
        let graphs = graphs_for(self.seats.len());
        self.seat_graphs.truncate(graphs);
        while self.seat_graphs.len() < graphs
            && let Some(one) = self.seat_graphs.first().cloned()
        {
            self.seat_graphs.push(one);
        }
        let Some((first, others)) = self.seat_graphs.split_first_mut() else {
            return;
        };
        let ground = |seat: u8| (&self.grounds, SeatId::new(seat));
        first.rebuild(&self.surface, ground(0), &mut self.scratch);
        for (seat, graph) in (1..=u8::MAX).zip(others) {
            graph.rebuild_beside(first, ground(seat), &mut self.scratch);
        }
    }

    /// The sensors of each seat whose tick this is look at the ground
    /// ([`World::looks_at_the_ground_now`]).
    pub(crate) fn take_ground_looks(&mut self) {
        for seat in (0..=u8::MAX)
            .take(crate::math::index::row(self.seats.len()))
            .map(SeatId::new)
        {
            if self.looks_at_the_ground_now(seat) && self.seat_is_in(seat) {
                self.look_at_the_ground(seat);
                self.commander_looks_at_features(seat);
            }
        }
    }

    /// Every sensor of `seat`'s looks at the ground, in the sensor walk's order
    /// ([`World::sensor_at`]): at the columns that would be news to its holder,
    /// and at the cells its holder and its seat have never seen.
    ///
    /// A unit in the reach of a Stake of its seat's that is not counted at it
    /// yet, one just made there or just come home, does not look: the next
    /// decision takes its coming in ([`World::units_report`]), and what is in
    /// its sight there is the Stake's to tell. It is asked of where the unit
    /// stands and of the Stake it was last at, which a save holds.
    fn look_at_the_ground(&mut self, seat: SeatId) {
        self.fill_reach();
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.sensor_at(at) {
            at = next;
            if sensor.seat != seat {
                continue;
            }
            let Some(holder) = self.holder_at_walk(next.saturating_sub(1)) else {
                continue;
            };
            if let Holder::Unit(row) = holder
                && self.stake_at(row) != NO_HOLDER
            {
                continue;
            }
            self.take_in_the_ground(&sensor, holder, Gaze::Sight);
        }
        self.pictures.reach.clear();
    }

    /// `sensor` tells `holder` of the ground it takes in by `gaze`: the columns
    /// that would be news to it, and the cells it and its seat have never seen.
    pub(crate) fn take_in_the_ground(&mut self, sensor: &Sensor, holder: Holder, gaze: Gaze) {
        match holder {
            Holder::Seat(_) => self.seat_looks(sensor, gaze),
            Holder::Unit(_) | Holder::Group(_) => self.list_looks(sensor, holder, gaze),
        }
        self.look_at_cells(sensor, holder, gaze);
    }

    /// Whether `seat` is a seat of the match still in it.
    fn seat_is_in(&self, seat: SeatId) -> bool {
        self.seats
            .seats()
            .iter()
            .position(|held| *held == seat.raw())
            .is_some_and(|index| self.seats.is_alive(index))
    }

    /// `sensor` tells its seat, as it sees it, of every column in its sight that
    /// stands otherwise than the seat was told.
    fn seat_looks(&mut self, sensor: &Sensor, gaze: Gaze) {
        let seat = sensor.seat;
        let [[x0, x1], [y0, y1]] = square(sensor);
        for y in y0..=y1 {
            let mut x = x0;
            while let Some(found) = self.grounds.next(Ask::Unheard, seat, y, x, x1) {
                x = found.saturating_add(1);
                if !gaze.takes_in_ground(sensor, &self.surface, found, y) {
                    continue;
                }
                if let Some(column) = self.grounds.grid().column(found, y) {
                    let row = self.as_seen_now(seat, column, [found, y]);
                    self.lay_ground(seat, row, Word::Seen);
                }
            }
        }
    }

    /// The column at `at` as `seat` sees it on this tick.
    fn as_seen_now(&self, seat: SeatId, column: u32, at: [i32; 2]) -> Learnt {
        Learnt {
            column,
            seen: self.tick.raw(),
            what: self.true_column(seat, at),
        }
    }

    /// `seat` is told `row`: it waits its turn, and the seat's sensors are asked
    /// about the column again only while it stands otherwise.
    fn lay_ground(&mut self, seat: SeatId, row: Learnt, word: Word) {
        if self.grounds.lay(seat, row, word)
            && let Some(at) = self.grounds.grid().place(row.column)
        {
            let truth = self.true_column(seat, at);
            self.grounds.compare(seat, row.column, truth);
        }
    }

    /// `holder` learns `row`: a unit or a group into its list, and a seat into
    /// its queue. `false` where a list had no room for it, or made room by
    /// letting another column go.
    ///
    /// A unit, or those that stand with the group, have news of their way where
    /// the column stands higher or lower than the holder knew
    /// ([`World::has_news`]). What a full group learns by letting another column
    /// go is none: in sight of more than it can hold it would have news for ever.
    fn list_learns(&mut self, holder: Holder, row: Learnt, word: Word) -> bool {
        let known = self
            .claimed(holder)
            .and_then(|(blocks, b)| blocks.of(b, row.column))
            .map(|held| held.what);
        let wrote = match holder {
            Holder::Unit(b) => self.grounds.unit_learns(b, row, word),
            Holder::Group(b) => self.grounds.group_learns(b, row, word),
            Holder::Seat(seat) => {
                self.lay_ground(seat, row, word);
                return true;
            }
        };
        let known = known.or_else(|| {
            let seat = self.seat_of_holder(holder)?;
            Some(self.grounds.ground(seat, row.column))
        });
        if wrote == Wrote::Learnt
            && let Some(known) = known
            && known.top != row.what.top
        {
            self.has_news(holder, row.what.top < known.top);
        }
        matches!(wrote, Wrote::Learnt | Wrote::Known)
    }

    /// `holder` learns how the column at `at` stands now, where that is
    /// otherwise than it knows: a unit's or a group's list by the rule of a look
    /// ([`World::list_looks`]), which holds the columns the seat's ground has
    /// wrong. `false` as [`World::list_learns`] answers it.
    pub(super) fn learn_column(&mut self, seat: SeatId, holder: Holder, at: [i32; 2]) -> bool {
        let [x, y] = at;
        let Some(column) = self.grounds.grid().column(x, y) else {
            return true;
        };
        let news = match holder {
            Holder::Seat(seat) => self.grounds.asks(Ask::Unheard, seat, column),
            Holder::Unit(_) | Holder::Group(_) => {
                self.claim_ground(holder);
                self.grounds.asks(Ask::Wrong, seat, column)
                    || self
                        .claimed(holder)
                        .is_some_and(|(blocks, b)| blocks.of(b, column).is_some())
            }
        };
        if !news {
            return true;
        }
        let row = self.as_seen_now(seat, column, at);
        self.list_learns(holder, row, Word::Seen)
    }

    /// Keep `holder`'s block for the unit or the group it is, emptying it if it
    /// was kept for another. `false` for a holder with no block.
    fn claim_ground(&mut self, holder: Holder) -> bool {
        let (Some(key), Some((blocks, b))) = (
            self.block_key(holder),
            match holder {
                Holder::Unit(b) => Some((&mut self.grounds.units, b)),
                Holder::Group(b) => Some((&mut self.grounds.groups, b)),
                Holder::Seat(_) => None,
            },
        ) else {
            return false;
        };
        blocks.claim(b, key);
        true
    }

    /// The block [`World::claim_ground`] has just kept for `holder`, which stays
    /// its own while its sensors look.
    fn claimed(&self, holder: Holder) -> Option<(&GroundBlocks, usize)> {
        match holder {
            Holder::Unit(b) => Some((&self.grounds.units, b)),
            Holder::Group(b) => Some((&self.grounds.groups, b)),
            Holder::Seat(_) => None,
        }
    }

    /// `sensor` writes to the list of `holder`, a unit or a group, every column
    /// in its sight that stands otherwise than the holder knows: first those
    /// the list has already, then those where the seat's ground is wrong. A
    /// column on the list that is in sight is seen again, changed or not, so
    /// the one a full group lets go is the one longest out of its sight.
    ///
    /// A list with no room left is asked for no more than one column a look: a
    /// unit's, whose rule is to learn no more, and a group's once every column
    /// it holds was seen on this tick.
    fn list_looks(&mut self, sensor: &Sensor, holder: Holder, gaze: Gaze) {
        if !self.claim_ground(holder) {
            return;
        }
        let held = |world: &World, at: usize| {
            let (blocks, b) = world.claimed(holder)?;
            blocks.rows(b).get(at).copied()
        };
        let seat = sensor.seat;
        let now = self.tick.raw();
        let [[x0, x1], [y0, y1]] = square(sensor);
        let mut at: usize = 0;
        while let Some(held) = held(self, at) {
            at = at.saturating_add(1);
            let Some([x, y]) = self.grounds.grid().place(held.column) else {
                continue;
            };
            if x < x0 || x > x1 || y < y0 || y > y1 {
                continue;
            }
            if held.seen < now && gaze.takes_in_ground(sensor, &self.surface, x, y) {
                let row = self.as_seen_now(seat, held.column, [x, y]);
                self.list_learns(holder, row, Word::Seen);
            }
        }
        for y in y0..=y1 {
            let mut x = x0;
            while let Some(found) = self.grounds.next(Ask::Wrong, seat, y, x, x1) {
                x = found.saturating_add(1);
                let Some(column) = self.grounds.grid().column(found, y) else {
                    continue;
                };
                let known = self
                    .claimed(holder)
                    .is_some_and(|(blocks, b)| blocks.of(b, column).is_some());
                if known || !gaze.takes_in_ground(sensor, &self.surface, found, y) {
                    continue;
                }
                let spent = match holder {
                    Holder::Unit(row) => self.grounds.unit_is_full(row),
                    Holder::Group(row) => self.grounds.group_is_spent(row, now),
                    Holder::Seat(_) => false,
                };
                let row = self.as_seen_now(seat, column, [found, y]);
                self.list_learns(holder, row, Word::Seen);
                if spent {
                    return;
                }
            }
        }
    }

    /// `sensor` marks for `holder` every cell whose middle column it sees the
    /// ground of, by one line, that neither the holder nor its seat has seen.
    fn look_at_cells(&mut self, sensor: &Sensor, holder: Holder, gaze: Gaze) {
        let [[x0, x1], [y0, y1]] = square(sensor);
        for [x, y] in middles([x0, x1], [y0, y1]) {
            let cell = crate::survey::cell_of([x, y]);
            let Some(cell) = cell.and_then(|cell| self.grounds.grid().cell_number(cell)) else {
                continue;
            };
            let grounds = &self.grounds;
            let seen = grounds.has_seen(sensor.seat, cell)
                || match holder {
                    Holder::Seat(_) => false,
                    Holder::Unit(b) => grounds.units.has_seen(b, cell),
                    Holder::Group(b) => grounds.groups.has_seen(b, cell),
                };
            if seen || !gaze.takes_in_ground(sensor, &self.surface, x, y) {
                continue;
            }
            match holder {
                Holder::Seat(seat) => self.grounds.see(seat, cell),
                Holder::Unit(b) => self.grounds.unit_sees(b, cell),
                Holder::Group(b) => self.grounds.group_sees(b, cell),
            }
        }
    }

    /// Take what each seat's sensors see as the match opens out of its mask, on
    /// a world no tick has been played on: its first Lull comes before its first
    /// look. The first tick makes the masks the seen cells' again
    /// ([`World::begin_tick`]). Asked when the world is made, once a layout is
    /// placed on it, and on a restore.
    pub(crate) fn open_the_masks(&mut self) {
        if self.tick != crate::world::Tick::ZERO {
            return;
        }
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.sensor_at(at) {
            at = next;
            let [xs, ys] = square(&sensor);
            for [x, y] in middles(xs, ys) {
                let cell = crate::survey::cell_of([x, y]);
                if let Some(cell) = cell.and_then(|cell| self.grounds.grid().cell_number(cell))
                    && sensor.sees_ground(&self.surface, x, y)
                {
                    self.grounds.uncover(sensor.seat, cell);
                }
            }
        }
    }

    /// The Survey scout in unit row `row`, of `party`, explored the cell
    /// `cell` on this tick. Its holder knows it, and while that is not the
    /// picture its Stake scans by, so does the scout, which would otherwise
    /// scan the cell again once it left. `true` when its seat learnt by it of a
    /// cell it had not explored.
    pub(crate) fn mark_explored(&mut self, row: usize, party: Party, cell: u32) -> bool {
        let now = self.tick.raw();
        let (Some(holder), Some(number)) = (
            self.holder_of_unit_row(row),
            self.grounds.grid().cell_number(cell),
        ) else {
            return false;
        };
        if let Holder::Group(b) = holder
            && self.claim_ground(holder)
        {
            self.grounds.group_explores(b, number, now);
        }
        if let Holder::Seat(seat) = holder {
            return self.explored.tell(seat, cell, now);
        }
        if self.picture_of_party(party) != Some(holder) && self.claim_ground(Holder::Unit(row)) {
            self.grounds.unit_explores(row, number, now);
        }
        false
    }

    /// The tick the cell `cell` was last explored on, as the Survey scout in
    /// unit row `scout` knows it: by its own list, its Stake's group's, the
    /// group's whose Stake it stands at, and its seat's, the latest of them.
    /// `None` for `scout` asks the seat alone.
    pub(crate) fn explored_as_known(
        &self,
        seat: SeatId,
        scout: Option<usize>,
        cell: u32,
    ) -> Option<u32> {
        let told = self.explored.explored_on(seat, cell);
        let Some(row) = scout else {
            return told;
        };
        let group = |holder: Option<Holder>| match holder? {
            Holder::Group(group) => self.list_explored(Source::Group(group), cell),
            Holder::Seat(_) | Holder::Unit(_) => None,
        };
        let party = self.party_of(row);
        [
            told,
            self.list_explored(Source::Unit(row), cell),
            group(party.and_then(|party| self.picture_of_party(party))),
            group(self.holder_of_unit_row(row)),
        ]
        .into_iter()
        .flatten()
        .max()
    }

    /// The tick `source` explored the cell `cell` on.
    fn list_explored(&self, source: Source, cell: u32) -> Option<u32> {
        let (blocks, b) = self.blocks_of(source)?;
        blocks.explored_on(b, self.grounds.grid().cell_number(cell)?)
    }

    /// Whether a living scout of `party`, but for the one in unit row `row`,
    /// explored the cell `cell` and is still to tell it.
    pub(crate) fn carried_by_another(&self, party: Party, row: usize, cell: u32) -> bool {
        (0..self.units.ids().len())
            .filter(|other| *other != row && self.is_of_party(*other, party))
            .any(|other| self.list_explored(Source::Unit(other), cell).is_some())
    }

    /// The cells the scout in unit row `row` explored and is still to tell, by number.
    pub(crate) fn explored_by(&self, row: usize) -> impl Iterator<Item = u32> + '_ {
        let held = self.blocks_of(Source::Unit(row));
        let cells = held.map(|(blocks, b)| blocks.explored_cells(b));
        cells.into_iter().flatten().map(|(cell, _)| cell)
    }

    /// The number of the cell `cell` ([`crate::ground::Grid::cell_number`]).
    pub(crate) fn cell_number(&self, cell: u32) -> Option<u32> {
        self.grounds.grid().cell_number(cell)
    }

    /// Whether the scout in unit row `row` explored a cell later than the
    /// picture its `party` scans by, or its seat, knows of.
    pub(crate) fn carries_explored(&self, row: usize, party: Party) -> bool {
        let Some((blocks, b)) = self.blocks_of(Source::Unit(row)) else {
            return false;
        };
        let Some(seat) = self.units.seats().get(row).copied().map(SeatId::new) else {
            return false;
        };
        let group = match self.picture_of_party(party) {
            Some(Holder::Group(row)) => self.blocks_of(Source::Group(row)),
            _ => None,
        };
        blocks.explored_cells(b).any(|(cell, tick)| {
            let told = self
                .grounds
                .grid()
                .cell_id(cell)
                .and_then(|id| self.explored.explored_on(seat, id));
            let kept = group.and_then(|(blocks, b)| blocks.explored_on(b, cell));
            told.max(kept).is_none_or(|known| known < tick)
        })
    }

    /// What `source` knows of the ground, told to `to`: every column by the tick
    /// it was seen on, the cells seen and the cells explored. The source keeps
    /// it.
    fn tell_ground(&mut self, source: Source, to: Holder) {
        self.grounds.begin_telling();
        if self
            .blocks_of(source)
            .is_none_or(|(blocks, b)| !blocks.holds(b))
        {
            return;
        }
        if !matches!(to, Holder::Seat(_)) && !self.claim_ground(to) {
            return;
        }
        for at in 0..self.list(source).len() {
            let Some(row) = self.list(source).get(at).copied() else {
                break;
            };
            self.list_learns(to, row, Word::PassedOn);
        }
        for cell in 0..self.grounds.grid().cells() {
            let Some((blocks, b)) = self.blocks_of(source) else {
                return;
            };
            let (seen, explored) = (blocks.has_seen(b, cell), blocks.explored_on(b, cell));
            if seen {
                match to {
                    Holder::Seat(seat) => self.grounds.see(seat, cell),
                    Holder::Unit(b) => self.grounds.unit_sees(b, cell),
                    Holder::Group(b) => self.grounds.group_sees(b, cell),
                }
            }
            let Some(tick) = explored else {
                continue;
            };
            match to {
                Holder::Seat(seat) => {
                    if let Some(id) = self.grounds.grid().cell_id(cell)
                        && self.explored.tell(seat, id, tick)
                    {
                        self.grounds.note_fresh(cell);
                    }
                }
                Holder::Unit(b) => self.grounds.unit_explores(b, cell, tick),
                Holder::Group(b) => self.grounds.group_explores(b, cell, tick),
            }
        }
    }

    /// Unit row `row`, leaving a Stake of the group `holder`, cut off from its
    /// core, is handed the columns the group learnt: the ones nearest to where it
    /// is bound, ties to the lowest, up to [`HANDED_SHARE`] of the unit's room.
    /// Not the cells the group saw: those it tells for itself.
    ///
    /// A Stake in touch hands nothing over: what it learns is its seat's ground.
    pub(super) fn hand_the_ground(&mut self, row: usize, holder: Holder) {
        let Holder::Group(group) = holder else {
            return;
        };
        let Some([x, y, _]) = self.bound_for(row) else {
            return;
        };
        let to = [x.floor_voxels(), y.floor_voxels()];
        if !self.claim_ground(Holder::Unit(row)) {
            return;
        }
        let room = self.grounds.units.room().div_ceil(HANDED_SHARE);
        let mut last: Option<(i64, u32)> = None;
        for _ in 0..room {
            let grid = self.grounds.grid();
            let next = self
                .list(Source::Group(group))
                .iter()
                .filter_map(|held| {
                    let away = square_between(grid.place(held.column)?, to);
                    Some(((away, held.column), *held))
                })
                .filter(|(key, _)| last.is_none_or(|last| *key > last))
                // item 62: the key ends in the column, unique within a list.
                .min_by_key(|(key, _)| *key);
            let Some((key, held)) = next else {
                return;
            };
            self.grounds.unit_learns(row, held, Word::PassedOn);
            last = Some(key);
        }
    }

    /// Where the unit in `row` is bound: a raider for what its Stake sends its
    /// force at, any other unit for where it walks.
    fn bound_for(&mut self, row: usize) -> Option<[Fx; 3]> {
        let raids = self.units.kinds().get(row) == Some(&UnitKind::Raider.id());
        self.party_of(row)
            .filter(|_| raids)
            .and_then(|party| crate::attack::sent_at(self, party))
            .or_else(|| self.units.destinations().get(row).copied())
    }

    /// Unit row `row` tells the group `holder` of the Stake `stake`, which it
    /// came to, what it knows of the ground, and keeps it for the other groups
    /// in reach ([`World::ground_reported`] ends the report).
    pub(super) fn report_ground(
        &mut self,
        row: usize,
        (holder, stake): (Holder, Option<BeaconId>),
        scout: Option<UnitId>,
    ) {
        self.tell_ground(Source::Unit(row), holder);
        let (Some(home), Some(here)) = (
            self.units.homes().get(row).copied(),
            self.units.positions().get(row).copied(),
        ) else {
            return;
        };
        if let Holder::Seat(seat) = holder {
            self.say_surveyed((seat, home), here, (stake, scout));
        }
    }

    /// Unit row `row`'s report is done: it forgets what it told, but for the
    /// cells it explored while the picture its Stake scans by knows less.
    pub(super) fn ground_reported(&mut self, row: usize) {
        let keeps = self
            .party_of(row)
            .is_some_and(|party| self.carries_explored(row, party));
        self.grounds.unit_told(row, keeps);
        self.begin_again(row);
    }

    /// What `holder`, a unit's list or a group's, knows of the ground, told to
    /// `seat` by the commander that stands by the Stake `stake`, or, with none,
    /// is still in the field; `holder` keeps it.
    pub(super) fn tell_seat_the_ground(
        &mut self,
        seat: SeatId,
        holder: Holder,
        stake: Option<BeaconId>,
    ) {
        let source = match holder {
            Holder::Unit(row) => Source::Unit(row),
            Holder::Group(row) => Source::Group(row),
            Holder::Seat(_) => return,
        };
        self.tell_ground(source, Holder::Seat(seat));
        if let Holder::Group(_) = holder {
            for row in 0..crate::math::index::row(self.beacons.len()) {
                if self.holder_of_beacon_row(row) == Some(holder) {
                    self.say_surveyed_at(seat, row, stake);
                }
            }
        }
    }

    /// The lists of the groups a pass re-forms, `old` the holder column it
    /// leaves and `next` the one it makes: a cut leaves each side with what the
    /// group kept, a join merges what each kept, and a group joined to its
    /// seat's tells it. Nothing goes from a seat to a group cut off from it,
    /// which walks by its seat's ground.
    pub(super) fn move_grounds(&mut self, old: &[u32], next: &[u32]) {
        if !self.grounds.set_groups_aside() {
            return;
        }
        let rows = next.len();
        for m in 0..rows {
            let (Some(to), Some(from @ Holder::Group(before))) =
                (self.holder_in(next, m, false), self.holder_in(old, m, true))
            else {
                continue;
            };
            // Each source once for each new holder.
            let told = (0..m).any(|row| {
                self.holder_in(next, row, false) == Some(to)
                    && self.holder_in(old, row, true) == Some(from)
            });
            if told {
                continue;
            }
            self.tell_ground(Source::Before(before), to);
            if let Holder::Seat(seat) = to {
                for row in m..rows {
                    if self.holder_in(next, row, false) == Some(to)
                        && self.holder_in(old, row, true) == Some(from)
                    {
                        self.say_surveyed_at(seat, row, None);
                    }
                }
            }
        }
        self.grounds.groups_moved();
    }

    /// [`World::say_surveyed`] for the Stake in beacon row `row`, asked from
    /// where it stands.
    fn say_surveyed_at(&mut self, seat: SeatId, row: usize, stake: Option<BeaconId>) {
        if !self.beacons.stands(row) {
            return;
        }
        if let (Some(home), Some(here)) = (
            self.beacons.ids().get(row).copied().map(BeaconId::new),
            self.beacons.positions().get(row).copied(),
        ) {
            self.say_surveyed((seat, home), here, (stake, None));
        }
    }

    /// The telling just made was the first `seat` heard of a cell of `home`'s
    /// probe areas, and none a scout at `here` can reach is left: say so, told
    /// at `stake` and known of by `scout`.
    fn say_surveyed(
        &mut self,
        (seat, home): (SeatId, BeaconId),
        here: [Fx; 3],
        (stake, scout): (Option<BeaconId>, Option<UnitId>),
    ) {
        if self.grounds.any_fresh()
            && crate::survey::any_probed(self, Party::Stake(home), |cell| {
                self.grounds
                    .grid()
                    .cell_number(cell)
                    .is_some_and(|cell| self.grounds.is_fresh(cell))
            })
        {
            crate::survey::report_surveyed(self, (seat, Party::Stake(home)), here, (stake, scout));
        }
    }

    /// `home`'s probe areas are surveyed as far as `seat` knows.
    pub(crate) fn emit_surveyed(
        &mut self,
        (seat, home): (SeatId, BeaconId),
        (stake, scout): (Option<BeaconId>, Option<UnitId>),
    ) {
        self.emit(
            self.tick,
            Emission::of(EventKind::AreaSurveyed)
                .seat(seat)
                .subject_of(AssetId::of_beacon(home))
                .told_at(stake)
                .knower(scout),
        );
    }
}

/// The columns `[[west, east], [north, south]]` `sensor`'s radius lies in, a
/// square round it.
fn square(sensor: &Sensor) -> [[i32; 2]; 2] {
    let [x, y, _] = sensor.centre;
    [x, y].map(|at| {
        [
            at.saturating_sub(sensor.radius).floor_voxels(),
            at.saturating_add(sensor.radius).floor_voxels(),
        ]
    })
}

/// The middle column of every cell that has it inside `x` and `y`, row by row.
fn middles(x: [i32; 2], y: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
    let along = |[low, high]: [i32; 2]| {
        let half = crate::survey::CELL_VOXELS.div_euclid(2);
        let first = low
            .max(0)
            .saturating_sub(half)
            .div_euclid(crate::survey::CELL_VOXELS)
            .max(0);
        (first..)
            .map(move |cell| {
                cell.saturating_mul(crate::survey::CELL_VOXELS)
                    .saturating_add(half)
            })
            .skip_while(move |middle| *middle < low)
            .take_while(move |middle| *middle <= high)
    };
    along(y).flat_map(move |y| along(x).map(move |x| [x, y]))
}

#[cfg(test)]
mod tests {
    use super::super::{MatchSettings, World, WorldConfig};
    use crate::default_rules_path;
    use crate::rules::RulesTable;
    use crate::voxels::Material;

    /// What the map made is told as deep as any seam, any skin and a voxel
    /// below them go.
    #[test]
    fn what_the_map_made_at_a_height_is_what_it_made() {
        let path = default_rules_path().unwrap_or_else(|| panic!("no rules table"));
        let world = World::new(&WorldConfig {
            match_seed: 0x00F1_2E00_5E45_0001,
            seats: 3,
            rules: RulesTable::load(&path).unwrap_or_else(|error| panic!("{error}")),
            match_settings: MatchSettings::default(),
        })
        .unwrap_or_else(|error| panic!("{error}"));
        for column in 0..world.grounds.grid().columns() {
            let Some([x, y]) = world.grounds.grid().place(column) else {
                panic!("{column} is off the map");
            };
            let top = i32::from(world.grounds.made(x, y).top);
            for z in (top - 5)..=(top + 1) {
                let held = world.voxels.get([x, y, z]).unwrap_or(Material::AIR);
                if !held.is_bedrock() {
                    assert_eq!(world.grounds.made_at(x, y, z), held, "at {x}, {y}, {z}");
                }
            }
        }
    }
}
