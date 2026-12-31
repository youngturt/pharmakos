// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The ground as each seat knows it (M7's `sense1c-ground`;
//! `docs/design/sensing.md`, section 5; decisions-log items 337 and 351).
//!
//! # A seat's ground
//!
//! For every column its height, what its top is made of, a wall's footing and
//! owner, and whether a vent or a seam is open there ([`Column`]); and for
//! every cell of 16 by 16 columns whether the seat has ever seen it. It is the
//! generated map's until the seat is told another, so a [`Sheet`] keeps only
//! what a seat was told, each column with the tick it was seen on, and is
//! hashed by cluster as the voxels are by chunk: **every write marks its
//! cluster**, and a mark missed leaves a stale digest that nothing shows until
//! a replay disagrees (AGENTS.md section 4.8, the fourth place).
//!
//! # The queue
//!
//! What a seat is told waits in a second sheet laid over the first. An entry
//! holds the columns **as they were seen**, never a cluster's name to look up
//! later, which would tell the seat of ground nobody saw. There is one entry a
//! cluster at most: later news of it is laid into the entry, which keeps its
//! place, so the queue's room is the map's clusters and it cannot overflow. The
//! turns that take from it are dealt by the tick alone
//! (`World::take_ground_turns`), so how long a seat waits tells it nothing of
//! the others.
//!
//! # What a unit and a group carry
//!
//! A unit in the field and a group cut off from its core each keep a list
//! ([`GroundBlocks`]): the columns learnt, the cells seen, and the cells a
//! Survey scout explored. The columns have a stated room. **A full unit learns
//! no more**, since one that forgot an old column for a new one could walk
//! between the same two walls for ever; in a full group the column seen longest
//! ago makes way. Both are counted. The cells have one entry each and no room
//! to pass.
//!
//! # Which columns a sensor is asked about
//!
//! Two sets of one bit a column and seat, worked out from the rest and never
//! hashed or saved: where a seat's ground stands otherwise than the true one,
//! which is what a unit or a group may learn, and where what the seat was told,
//! queued or not, does, which is news to the seat.
//!
//! **The word seen last is kept**, whoever tells it and in whatever order. A
//! column on a unit's or a group's list is seen again while it is in sight. A
//! seat's own sensors are asked only about a column that is news, so one that
//! stands as the seat was told keeps the tick it was told with.

use core::num::NonZeroU32;

use crate::encoding::{Enc, digest};
use crate::features::{Feature, FeatureKind, FeatureTable, SEAM_DEPTH_VOXELS};
use crate::math::index::row as slot;
use crate::picture::NO_KEY;
use crate::reserved::Reserved;
use crate::survey::CELL_VOXELS;
use crate::tables::SeatId;
use crate::voxels::{Material, TerrainKind, VoxelStore};

/// The tick of a column nobody was told of, and of a cell nobody explored.
const NEVER: u32 = u32::MAX;

/// One column of the ground, as it stands or as a seat knows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Column {
    /// Its top solid voxel, or -1 for a column with none.
    pub top: i16,
    /// The solid voxel its wall stands on; its top where it carries no wall.
    pub footing: i16,
    /// What its top is made of, as [`Material::raw`]: a wall's names its owner.
    pub material: u8,
    /// Whether a vent's or a seam's material still lies open to use here
    /// ([`crate::features::FeatureTable::is_live`], this column's part of it).
    pub open: bool,
}

/// The ground where the map made `made`: that, or in raised ground the dirt it
/// was raised with.
#[must_use]
pub fn made_or_filled(made: Material) -> Material {
    if made.is_solid() {
        made
    } else {
        Material::DIRT
    }
}

/// The ground at a height the map made `made`, read from `beside`: the voxel
/// there, or the one under another seat's cable that lies there.
///
/// Ground only falls, and only dirt is ever laid, so any other kind is never
/// found higher than the map made it. Where `beside` would be, it is the ground
/// under a cable, and told as such it would show the cable's run as a line of
/// stone across a floor of dirt.
#[must_use]
pub fn ground_beside(beside: Material, made: Material) -> Material {
    let kind = |material: Material| material.terrain().map(|(kind, _)| kind);
    let may_lie_there = match (kind(beside), kind(made)) {
        (Some(TerrainKind::Dirt), _) | (Some(_), Some(TerrainKind::Stone)) => true,
        (beside, there) => made.is_solid() && beside == there,
    };
    if may_lie_there {
        beside
    } else {
        made_or_filled(made)
    }
}

/// The map as it was generated: every column in [`Grid::column`]'s order, and
/// what the map made below their tops, as far as [`Made::at`] tells it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Made {
    /// Each column.
    pub columns: Vec<Column>,
    /// Each column of a seam, ascending, with how many voxels deep its ore goes
    /// from its top.
    pub ore: Vec<(u32, i32)>,
}

/// The column at `[x, y]` as a seat sees it where its top solid voxel is `top`.
/// `by` is the seat, the column as it was generated and what the map made at
/// that height, or `None` for the map as it was generated, which holds no cable.
///
/// Another seat's cable is never read as one, wherever a seat looks
/// (`holdfast.md`, section 8). A cable takes the place of the ground's top
/// voxel, so such a top is read as the generated one where it lies as high, and
/// in ground dug or raised since as the ground round it ([`ground_beside`]).
///
/// `feature` is the vent or seam whose footprint holds the column.
#[must_use]
pub fn column_as_seen(
    by: Option<(SeatId, Column, Material)>,
    [x, y]: [i32; 2],
    top: i32,
    voxels: &VoxelStore,
    feature: Option<&Feature>,
) -> Column {
    // E7: rule: a voxel off the map is air
    let at = |z: i32| voxels.get([x, y, z]).unwrap_or(Material::AIR);
    let hidden = |material: Material| {
        let owner = material.cable_of();
        owner.is_some_and(|owner| by.is_some_and(|(seat, _, _)| owner != seat))
    };
    let made = by.map(|(_, made, _)| made);
    let mut material = at(top);
    if let Some(made) = made.filter(|made| hidden(material) && i32::from(made.top) == top) {
        material = Material::from_raw(made.material);
    }
    let mut under = top;
    while under > 0 && (hidden(material) || (under < top && material.is_air())) {
        under = under.saturating_sub(1);
        material = at(under);
    }
    if let Some((_, _, made)) = by
        && under < top
    {
        material = ground_beside(material, made);
    }
    let mut footing = top;
    while footing >= 0 && (at(footing).wall_of().is_some() || at(footing).is_air()) {
        footing = footing.saturating_sub(1);
    }
    let open = feature.is_some_and(|feature| match feature.kind {
        FeatureKind::Vent => material.vent_richness().is_some(),
        FeatureKind::Seam => feature
            .footprint
            .iter()
            .find(|column| column.x == x && column.y == y)
            .is_some_and(|column| {
                (0..SEAM_DEPTH_VOXELS).any(|depth| {
                    let ore = at(column.top.saturating_sub(depth));
                    ore.ore_richness().is_some() || hidden(ore)
                })
            }),
    });
    // E7: cannot miss: a height is a voxel coordinate of the map (`RulesTable::map_last_voxel`), or -1 for no ground
    let short = |z: i32| i16::try_from(z).unwrap_or(-1);
    Column {
        top: short(top),
        footing: short(footing),
        material: material.raw(),
        open,
    }
}

/// How the map's columns, clusters and cells are numbered.
///
/// A column is `y * width + x`, as the pathing surface numbers its nodes; a
/// cluster is numbered row by row, as [`crate::pathing::clusters`] numbers its
/// own; and so is a cell here, whose id elsewhere packs its two coordinates
/// ([`crate::survey::cell_of`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grid {
    width: NonZeroU32,
    depth: NonZeroU32,
    edge: NonZeroU32,
}

/// `a / b`, rounded up. No size a map has reaches the sum's saturation.
fn parts(a: NonZeroU32, b: NonZeroU32) -> u32 {
    a.get().div_ceil(b.get())
}

impl Grid {
    /// The columns of one cell, along an axis.
    const CELL: NonZeroU32 = match NonZeroU32::new(CELL_VOXELS.unsigned_abs()) {
        Some(cell) => cell,
        None => NonZeroU32::MIN,
    };

    /// The grid of a map `size` voxels, its clusters `edge` columns square;
    /// `None` for a map or a cluster with no column, or with more columns than
    /// a `u32` numbers.
    #[must_use]
    pub fn new(size: [i32; 3], edge: i32) -> Option<Grid> {
        let [width, depth, _] = size;
        let positive = |v: i32| u32::try_from(v).ok().and_then(NonZeroU32::new);
        let grid = Grid {
            width: positive(width)?,
            depth: positive(depth)?,
            edge: positive(edge)?,
        };
        grid.width.checked_mul(grid.depth)?;
        Some(grid)
    }

    /// The map's columns.
    #[must_use]
    pub const fn columns(self) -> u32 {
        self.width.get().saturating_mul(self.depth.get())
    }

    /// The map's clusters.
    #[must_use]
    pub fn clusters(self) -> u32 {
        parts(self.width, self.edge).saturating_mul(parts(self.depth, self.edge))
    }

    /// The map's cells.
    #[must_use]
    pub fn cells(self) -> u32 {
        parts(self.width, Self::CELL).saturating_mul(parts(self.depth, Self::CELL))
    }

    /// The columns of a whole cluster.
    const fn cluster_columns(self) -> u32 {
        self.edge.get().saturating_mul(self.edge.get())
    }

    /// The words of one bit a cell.
    fn cell_words(self) -> u32 {
        self.cells().div_ceil(u64::BITS)
    }

    /// The words of one bit a column, for one row of the map.
    const fn row_words(self) -> u32 {
        self.width.get().div_ceil(u64::BITS)
    }

    /// The number of the column at `(x, y)`, or `None` off the map.
    #[must_use]
    pub fn column(self, x: i32, y: i32) -> Option<u32> {
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        (x < self.width.get() && y < self.depth.get())
            .then(|| y.saturating_mul(self.width.get()).saturating_add(x))
    }

    /// Where the column numbered `column` lies, `[x, y]`.
    #[must_use]
    pub fn place(self, column: u32) -> Option<[i32; 2]> {
        let x = column.checked_rem(self.width.get())?;
        let y = column.checked_div(self.width.get())?;
        Some([i32::try_from(x).ok()?, i32::try_from(y).ok()?])
    }

    /// The cluster the column numbered `column` lies in.
    #[must_use]
    pub fn cluster_of(self, column: u32) -> Option<u32> {
        let x = column.checked_rem(self.width.get())?;
        let y = column.checked_div(self.width.get())?;
        let (cx, cy) = (
            x.checked_div(self.edge.get())?,
            y.checked_div(self.edge.get())?,
        );
        Some(
            cy.saturating_mul(parts(self.width, self.edge))
                .saturating_add(cx),
        )
    }

    /// The columns of cluster `cluster`, ascending.
    pub(crate) fn columns_of(self, cluster: u32) -> impl Iterator<Item = u32> {
        self.columns_in(cluster, self.edge)
    }

    /// The columns of the cell numbered `cell`, ascending.
    fn columns_of_cell(self, cell: u32) -> impl Iterator<Item = u32> {
        self.columns_in(cell, Self::CELL)
    }

    /// The columns of the square numbered `number`, ascending, where the map is
    /// laid in squares `edge` columns wide, numbered row by row.
    fn columns_in(self, number: u32, edge: NonZeroU32) -> impl Iterator<Item = u32> {
        let across = parts(self.width, edge);
        // E7: cannot miss: a map has a column, so at least one square across
        let cx = number.checked_rem(across).unwrap_or(0);
        // E7: cannot miss: as above
        let cy = number.checked_div(across).unwrap_or(0);
        let span = move |c: u32, extent: NonZeroU32| {
            let low = c.saturating_mul(edge.get());
            low..low.saturating_add(edge.get()).min(extent.get())
        };
        span(cy, self.depth).flat_map(move |y| {
            span(cx, self.width).map(move |x| y.saturating_mul(self.width.get()).saturating_add(x))
        })
    }

    /// The number here of the cell `cell` ([`crate::survey::cell_of`]), or
    /// `None` for one no column of the map lies in.
    #[must_use]
    pub fn cell_number(self, cell: u32) -> Option<u32> {
        let (cx, cy) = crate::survey::unpack(cell)?;
        let (cx, cy) = (u32::try_from(cx).ok()?, u32::try_from(cy).ok()?);
        let across = parts(self.width, Self::CELL);
        (cx < across && cy < parts(self.depth, Self::CELL))
            .then(|| cy.saturating_mul(across).saturating_add(cx))
    }

    /// The id of the cell numbered `number` ([`Grid::cell_number`]'s inverse).
    #[must_use]
    pub fn cell_id(self, number: u32) -> Option<u32> {
        let across = parts(self.width, Self::CELL);
        let cx = i32::try_from(number.checked_rem(across)?).ok()?;
        let cy = i32::try_from(number.checked_div(across)?).ok()?;
        crate::survey::pack(cx, cy)
    }
}

/// A column a seat was told of, or one a unit or a group learnt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Learnt {
    /// The column's number ([`Grid::column`]).
    pub column: u32,
    /// The tick it was seen on.
    pub seen: u32,
    /// How it stood.
    pub what: Column,
}

/// The bytes of one [`Learnt`] under a digest.
const LEARNT_BYTES: u32 = 14;

impl Learnt {
    /// This row under a cluster's digest: fixed width, little-endian, as
    /// [`Enc`] writes.
    fn bytes(&self, into: &mut Vec<u8>) {
        into.extend_from_slice(&self.column.to_le_bytes());
        into.extend_from_slice(&self.seen.to_le_bytes());
        into.extend_from_slice(&self.what.top.to_le_bytes());
        into.extend_from_slice(&self.what.footing.to_le_bytes());
        into.push(self.what.material);
        into.push(u8::from(self.what.open));
    }

    /// This row in the hash.
    fn encode(&self, enc: &mut Enc) {
        enc.u32(self.column);
        enc.u32(self.seen);
        enc.bytes(&self.what.top.to_le_bytes());
        enc.bytes(&self.what.footing.to_le_bytes());
        enc.u8(self.what.material);
        enc.bool(self.what.open);
    }
}

/// What each seat was told of the map's columns, by cluster: a column it was
/// told nothing of holds none. A seat's ground is one, and its queue another.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Sheet {
    grid: Grid,
    /// Each seat's columns, seat by seat.
    what: Reserved<Column>,
    /// The tick each was seen on, or [`NEVER`].
    seen: Reserved<u32>,
    /// How many columns each cluster holds, seat by seat.
    held: Reserved<u32>,
    /// Each cluster's digest: 0 while it holds none.
    digests: Reserved<u64>,
    /// The clusters written since their digest was taken. Empty between ticks.
    marked: Reserved<bool>,
    /// Scratch: the bytes one digest is taken over.
    bytes: Reserved<u8>,
}

impl Sheet {
    /// A sheet of `seats` seats told nothing.
    fn new(grid: Grid, seats: u32) -> Sheet {
        let mut sheet = Sheet {
            grid,
            what: Reserved::default(),
            seen: Reserved::default(),
            held: Reserved::default(),
            digests: Reserved::default(),
            marked: Reserved::default(),
            bytes: Reserved::default(),
        };
        sheet.reserve(seats);
        sheet
    }

    /// Room for `seats` seats, keeping what the seats that stay were told.
    fn reserve(&mut self, seats: u32) {
        let columns = slot(seats.saturating_mul(self.grid.columns()));
        let clusters = slot(seats.saturating_mul(self.grid.clusters()));
        self.what.reserve_total(columns);
        self.seen.reserve_total(columns);
        self.held.reserve_total(clusters);
        self.digests.reserve_total(clusters);
        self.marked.reserve_total(clusters);
        self.bytes.reserve_total(slot(
            self.grid.cluster_columns().saturating_mul(LEARNT_BYTES),
        ));
        self.what.resize(columns, Column::default());
        self.seen.resize(columns, NEVER);
        self.held.resize(clusters, 0);
        self.digests.resize(clusters, 0);
        self.marked.resize(clusters, false);
    }

    /// Where `seat`'s column `column` is kept.
    fn at(&self, seat: SeatId, column: u32) -> Option<usize> {
        (column < self.grid.columns()).then(|| {
            let before = u32::from(seat.raw()).saturating_mul(self.grid.columns());
            slot(before.saturating_add(column))
        })
    }

    /// Where `seat`'s cluster `cluster` is kept.
    fn cluster_at(&self, seat: SeatId, cluster: u32) -> usize {
        let before = u32::from(seat.raw()).saturating_mul(self.grid.clusters());
        slot(before.saturating_add(cluster))
    }

    /// What `seat` was told of `column`, or `None` for nothing.
    #[must_use]
    pub fn get(&self, seat: SeatId, column: u32) -> Option<Learnt> {
        let at = self.at(seat, column)?;
        let seen = self.seen.get(at).copied().filter(|seen| *seen != NEVER)?;
        let what = self.what.get(at).copied()?;
        Some(Learnt { column, seen, what })
    }

    /// How many columns of `cluster` `seat` was told of.
    #[must_use]
    pub fn held(&self, seat: SeatId, cluster: u32) -> u32 {
        let at = self.cluster_at(seat, cluster);
        // E7: rule: a seat the match has not got was told nothing
        self.held.get(at).copied().unwrap_or(0)
    }

    /// Write `row` for `seat` in place of what it held, and mark its cluster.
    fn set(&mut self, seat: SeatId, row: Learnt) {
        let (Some(at), Some(cluster)) =
            (self.at(seat, row.column), self.grid.cluster_of(row.column))
        else {
            return;
        };
        let (Some(what), Some(seen)) = (self.what.get_mut(at), self.seen.get_mut(at)) else {
            return;
        };
        let new = *seen == NEVER;
        *what = row.what;
        *seen = row.seen;
        let at = self.cluster_at(seat, cluster);
        if let Some(held) = self.held.get_mut(at).filter(|_| new) {
            *held = held.saturating_add(1);
        }
        self.mark(at);
    }

    /// Forget what `seat` was told of `column`, mark its cluster, and answer it.
    fn take(&mut self, seat: SeatId, column: u32) -> Option<Learnt> {
        let row = self.get(seat, column)?;
        let at = self.at(seat, column)?;
        *self.what.get_mut(at)? = Column::default();
        *self.seen.get_mut(at)? = NEVER;
        let at = self.cluster_at(seat, self.grid.cluster_of(column)?);
        if let Some(held) = self.held.get_mut(at) {
            *held = held.saturating_sub(1);
        }
        self.mark(at);
        Some(row)
    }

    /// Note that the cluster kept at `at` was written, so that
    /// [`Sheet::settle`] takes its digest again.
    fn mark(&mut self, at: usize) {
        if let Some(marked) = self.marked.get_mut(at) {
            *marked = true;
        }
    }

    /// The digest of `cluster` as `seat` was told of it: 0 for nothing.
    fn digest_of(&self, seat: SeatId, cluster: u32, bytes: &mut Vec<u8>) -> u64 {
        if self.held(seat, cluster) == 0 {
            return 0;
        }
        bytes.clear();
        for row in self
            .grid
            .columns_of(cluster)
            .filter_map(|column| self.get(seat, column))
        {
            row.bytes(bytes);
        }
        digest(bytes)
    }

    /// Every seat and cluster of the sheet, in the order they are kept.
    fn clusters(&self) -> impl Iterator<Item = (SeatId, u32)> + use<> {
        let clusters = self.grid.clusters();
        // E7: cannot miss: a map has a column, so at least one cluster
        let seats = self.held.len().checked_div(slot(clusters)).unwrap_or(0);
        (0..=u8::MAX)
            .take(seats)
            .flat_map(move |seat| (0..clusters).map(move |cluster| (SeatId::new(seat), cluster)))
    }

    /// Take the digest of every marked cluster again. The tick's last writes to
    /// the sheet come before it, and the hash after.
    fn settle(&mut self) {
        let mut bytes = core::mem::take(&mut self.bytes);
        for (at, (seat, cluster)) in self.clusters().enumerate() {
            if self.marked.get(at) != Some(&true) {
                continue;
            }
            let taken = self.digest_of(seat, cluster, &mut bytes);
            if let (Some(kept), Some(marked)) = (self.digests.get_mut(at), self.marked.get_mut(at))
            {
                *kept = taken;
                *marked = false;
            }
        }
        bytes.clear();
        self.bytes = bytes;
    }

    /// The digest of `cluster` as the last tick left it, 0 for one `seat` was
    /// told nothing of.
    #[must_use]
    pub fn digest(&self, seat: SeatId, cluster: u32) -> u64 {
        let at = self.cluster_at(seat, cluster);
        // E7: rule: a seat the match has not got was told nothing
        self.digests.get(at).copied().unwrap_or(0)
    }

    /// Every row of the sheet, seat by seat, ascending by column in each
    /// cluster and the clusters in order.
    fn rows(&self) -> impl Iterator<Item = (SeatId, Learnt)> + '_ {
        self.clusters()
            .filter(|(seat, cluster)| self.held(*seat, *cluster) > 0)
            .flat_map(move |(seat, cluster)| {
                self.grid
                    .columns_of(cluster)
                    .filter_map(move |column| self.get(seat, column))
                    .map(move |row| (seat, row))
            })
    }
}

/// Whose word a column is written by, which settles two of one tick: the look
/// was before the tick's edits and what a charge cut is learnt after them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Word {
    /// The writer sees the column now, so its word is the later one.
    Seen,
    /// Another passed it on: a word seen on the same tick stands.
    PassedOn,
}

impl Word {
    /// Whether `row`, by this word, says something later than `held`.
    fn is_later(self, held: &Learnt, row: &Learnt) -> bool {
        match self {
            Word::Seen => held.seen < row.seen || (held.seen == row.seen && held.what != row.what),
            Word::PassedOn => held.seen < row.seen,
        }
    }
}

/// What a write into a full block does ([`GroundBlocks::write`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Full {
    /// The column is not learnt: a unit's rule.
    TurnsAway,
    /// The column seen longest ago makes way: a group's rule.
    DropsTheOldest,
}

/// What [`GroundBlocks::write`] did with a column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrote {
    /// It was learnt, or a later word of it was.
    Learnt,
    /// It was learnt, and the column seen longest ago made way for it.
    LearntOverOldest,
    /// It was known, seen as late or later.
    Known,
    /// The block was full, and it was not learnt.
    TurnedAway,
    /// There is no such block.
    Refused,
}

/// A kind of block's rows as a snapshot carries them, up to the last block that
/// holds anything.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BlockParts {
    /// Each block's key, or [`NO_KEY`].
    pub key: Vec<u32>,
    /// How many columns each block holds.
    pub len: Vec<u32>,
    /// Every column learnt, block by block, ascending by number.
    pub rows: Vec<Learnt>,
    /// Each cell seen, `(block, cell)`, ascending; a cell by its id
    /// ([`crate::survey::cell_of`]).
    pub seen: Vec<(u32, u32)>,
    /// Each cell explored and the tick, `(block, cell, tick)`, ascending.
    pub explored: Vec<(u32, u32, u32)>,
}

/// What each unit, or each group, knows of the ground its seat does not (see
/// the module docs): a block a row, kept for the id in its key.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GroundBlocks {
    grid: Grid,
    /// Columns a block holds at most.
    room: u32,
    /// The id each block is kept for.
    key: Reserved<u32>,
    /// How many columns each block holds.
    len: Reserved<u32>,
    /// `room` rows a block, the first `len` in use, ascending by column.
    rows: Reserved<Learnt>,
    /// The cells each block has seen, one bit a cell.
    seen: Reserved<u64>,
    /// The tick each block's cells were explored on, or [`NEVER`].
    explored: Reserved<u32>,
    /// How many cells each block has seen or explored.
    cells: Reserved<u32>,
}

/// An unused row, filling a block's room past its length. Never read.
const BLANK: Learnt = Learnt {
    column: 0,
    seen: 0,
    what: Column {
        top: 0,
        footing: 0,
        material: 0,
        open: false,
    },
};

/// The word and the bit of `number` among bits kept 64 to a word.
fn bit(number: u32) -> (usize, u64) {
    (slot(number >> 6), 1_u64 << (number & 63))
}

/// The numbers of the bits set in `words`, ascending.
fn set_bits(words: &[u64]) -> impl Iterator<Item = u32> + '_ {
    (0_u32..).zip(words).flat_map(|(at, word)| {
        let first = at.saturating_mul(u64::BITS);
        (0..u64::BITS)
            .filter(move |bit| *word != 0 && word & (1_u64 << bit) != 0)
            .map(move |bit| first.saturating_add(bit))
    })
}

impl GroundBlocks {
    /// `blocks` blocks of `room` columns, every one kept for nobody.
    fn new(grid: Grid, blocks: u32, room: u32) -> GroundBlocks {
        let mut table = GroundBlocks {
            grid,
            room,
            key: Reserved::default(),
            len: Reserved::default(),
            rows: Reserved::default(),
            seen: Reserved::default(),
            explored: Reserved::default(),
            cells: Reserved::default(),
        };
        table.reserve(blocks);
        table
    }

    /// Room for `blocks` blocks, keeping what the blocks that stay hold.
    fn reserve(&mut self, blocks: u32) {
        let n = slot(blocks);
        let rows = slot(blocks.saturating_mul(self.room));
        let words = slot(blocks.saturating_mul(self.grid.cell_words()));
        let cells = slot(blocks.saturating_mul(self.grid.cells()));
        self.key.reserve_total(n);
        self.len.reserve_total(n);
        self.rows.reserve_total(rows);
        self.seen.reserve_total(words);
        self.explored.reserve_total(cells);
        self.cells.reserve_total(n);
        self.key.resize(n, NO_KEY);
        self.len.resize(n, 0);
        self.rows.resize(rows, BLANK);
        self.seen.resize(words, 0);
        self.explored.resize(cells, NEVER);
        self.cells.resize(n, 0);
    }

    /// Columns a block holds at most.
    #[must_use]
    pub const fn room(&self) -> u32 {
        self.room
    }

    /// How many blocks the table holds.
    #[must_use]
    pub fn blocks(&self) -> usize {
        self.key.len()
    }

    /// The id block `b` is kept for, or `None` past the table.
    #[must_use]
    pub fn key(&self, b: usize) -> Option<u32> {
        self.key.get(b).copied()
    }

    /// Whether block `b` holds anything.
    #[must_use]
    pub fn holds(&self, b: usize) -> bool {
        self.len.get(b).is_some_and(|len| *len > 0)
            || self.cells.get(b).is_some_and(|cells| *cells > 0)
    }

    /// Whether any block holds anything.
    fn holds_any(&self) -> bool {
        (0..self.blocks()).any(|b| self.holds(b))
    }

    /// The span block `b` takes of a column kept `each` a block.
    fn span(b: usize, each: u32) -> core::ops::Range<usize> {
        let each = slot(each);
        let low = b.saturating_mul(each);
        low..low.saturating_add(each)
    }

    /// Empty block `b` and keep it for `key`.
    pub fn reset(&mut self, b: usize, key: u32) {
        if self.cells.get(b).is_some_and(|cells| *cells > 0) {
            if let Some(seen) = self.seen.get_mut(Self::span(b, self.grid.cell_words())) {
                seen.fill(0);
            }
            if let Some(explored) = self.explored.get_mut(Self::span(b, self.grid.cells())) {
                explored.fill(NEVER);
            }
        }
        if let (Some(k), Some(len), Some(cells)) = (
            self.key.get_mut(b),
            self.len.get_mut(b),
            self.cells.get_mut(b),
        ) {
            *k = key;
            *len = 0;
            *cells = 0;
        }
    }

    /// Keep block `b` for `key`, emptying it first if it was kept for another.
    pub fn claim(&mut self, b: usize, key: u32) {
        if self.key(b) != Some(key) {
            self.reset(b, key);
        }
    }

    /// Empty block `b` of all but the cells it explored.
    fn keep_explored(&mut self, b: usize) {
        if let Some(seen) = self.seen.get_mut(Self::span(b, self.grid.cell_words())) {
            seen.fill(0);
        }
        let explored = self.explored_cells(b).count();
        if let (Some(len), Some(cells)) = (self.len.get_mut(b), self.cells.get_mut(b)) {
            *len = 0;
            // E7: cannot miss: at most the map's cells, which a `u32` counts
            *cells = u32::try_from(explored).unwrap_or(u32::MAX);
        }
    }

    /// The columns block `b` learnt, ascending by number.
    #[must_use]
    pub fn rows(&self, b: usize) -> &[Learnt] {
        // E7: rule: a block past the table holds nothing
        let len = self.len.get(b).copied().unwrap_or(0);
        let low = Self::span(b, self.room).start;
        // E7: cannot miss: a block's rows lie inside its span, laid whole at `reserve`
        self.rows
            .get(low..low.saturating_add(slot(len)))
            .unwrap_or(&[])
    }

    /// What block `b` learnt of `column`.
    #[must_use]
    pub fn of(&self, b: usize, column: u32) -> Option<Learnt> {
        let rows = self.rows(b);
        let at = rows.binary_search_by_key(&column, |row| row.column).ok()?;
        rows.get(at).copied()
    }

    /// The tick the column seen longest ago in a **full** block was seen on;
    /// `None` while there is room.
    fn full_since(&self, b: usize) -> Option<u32> {
        let rows = self.rows(b);
        (rows.len() >= slot(self.room))
            .then(|| rows.iter().map(|row| row.seen).min())
            .flatten()
    }

    /// Write `row` into block `b`: the later word is kept ([`Word`]), and `full` says
    /// what a new column does to a full block. Where the oldest makes way, ties
    /// go to the lowest column, and a column older than every one held is
    /// itself the one that does, so the order columns are written in changes
    /// nothing.
    pub fn write(&mut self, b: usize, row: Learnt, word: Word, full: Full) -> Wrote {
        let low = Self::span(b, self.room).start;
        if b >= self.blocks() || self.room == 0 {
            return Wrote::Refused;
        }
        let rows = self.rows(b);
        if let Ok(at) = rows.binary_search_by_key(&row.column, |held| held.column) {
            let Some(held) = self.rows.get_mut(low.saturating_add(at)) else {
                return Wrote::Refused;
            };
            if !word.is_later(held, &row) {
                return Wrote::Known;
            }
            *held = row;
            return Wrote::Learnt;
        }
        let mut wrote = Wrote::Learnt;
        if rows.len() >= slot(self.room) {
            // item 62: the key ends in the column, unique within a block.
            let age = |held: &Learnt| (held.seen, held.column);
            let oldest = rows.iter().map(age).min();
            match oldest {
                Some(oldest) if full == Full::DropsTheOldest && oldest < age(&row) => {
                    self.remove(b, oldest.1);
                    wrote = Wrote::LearntOverOldest;
                }
                _ => return Wrote::TurnedAway,
            }
        }
        let rows = self.rows(b);
        let at = rows.partition_point(|held| held.column < row.column);
        let end = low.saturating_add(rows.len()).saturating_add(1);
        if let Some(tail) = self.rows.get_mut(low.saturating_add(at)..end) {
            tail.rotate_right(1);
            if let Some(first) = tail.first_mut() {
                *first = row;
            }
        }
        if let Some(len) = self.len.get_mut(b) {
            *len = len.saturating_add(1);
        }
        wrote
    }

    /// Take `column` out of block `b`.
    fn remove(&mut self, b: usize, column: u32) {
        let rows = self.rows(b);
        let Ok(at) = rows.binary_search_by_key(&column, |row| row.column) else {
            return;
        };
        let low = Self::span(b, self.room).start;
        let end = low.saturating_add(rows.len());
        if let Some(tail) = self.rows.get_mut(low.saturating_add(at)..end) {
            tail.rotate_left(1);
        }
        if let Some(len) = self.len.get_mut(b) {
            *len = len.saturating_sub(1);
        }
    }

    /// Whether block `b` has seen the cell numbered `cell`.
    #[must_use]
    pub fn has_seen(&self, b: usize, cell: u32) -> bool {
        let (word, mask) = bit(cell);
        self.seen
            .get(Self::span(b, self.grid.cell_words()))
            .and_then(|words| words.get(word))
            .is_some_and(|held| held & mask != 0)
    }

    /// Mark the cell numbered `cell` seen in block `b`.
    fn see(&mut self, b: usize, cell: u32) {
        let (word, mask) = bit(cell);
        let new = self
            .seen
            .get_mut(Self::span(b, self.grid.cell_words()))
            .and_then(|words| words.get_mut(word))
            .is_some_and(|held| {
                let new = *held & mask == 0;
                *held |= mask;
                new
            });
        if let Some(cells) = self.cells.get_mut(b).filter(|_| new) {
            *cells = cells.saturating_add(1);
        }
    }

    /// The tick block `b` explored the cell numbered `cell` on.
    #[must_use]
    pub fn explored_on(&self, b: usize, cell: u32) -> Option<u32> {
        self.explored
            .get(Self::span(b, self.grid.cells()))?
            .get(slot(cell))
            .copied()
            .filter(|tick| *tick != NEVER)
    }

    /// Mark the cell numbered `cell` explored in block `b` on `tick`, unless it
    /// knows of a later look.
    fn explore(&mut self, b: usize, cell: u32, tick: u32) {
        let held = self
            .explored
            .get_mut(Self::span(b, self.grid.cells()))
            .and_then(|cells| cells.get_mut(slot(cell)));
        let Some(held) = held else {
            return;
        };
        let new = *held == NEVER;
        if new || *held < tick {
            *held = tick;
        }
        if let Some(cells) = self.cells.get_mut(b).filter(|_| new) {
            *cells = cells.saturating_add(1);
        }
    }

    /// The cells block `b` has seen, by number, ascending.
    pub fn seen_cells(&self, b: usize) -> impl Iterator<Item = u32> + '_ {
        let words = self
            .seen
            .get(Self::span(b, self.grid.cell_words()))
            // E7: rule: a block past the table holds nothing
            .unwrap_or(&[]);
        set_bits(words)
    }

    /// The cells block `b` explored, by number, ascending, each with its tick.
    pub fn explored_cells(&self, b: usize) -> impl Iterator<Item = (u32, u32)> + '_ {
        let ticks = self
            .explored
            .get(Self::span(b, self.grid.cells()))
            // E7: rule: a block past the table holds nothing
            .unwrap_or(&[]);
        (0_u32..)
            .zip(ticks)
            .filter(|(_, tick)| **tick != NEVER)
            .map(|(cell, tick)| (cell, *tick))
    }

    /// The hash block for these blocks under `tag`: nothing while every block is
    /// empty, and otherwise the tag, how many hold anything, and for each in
    /// block order its index, its key, its columns and its cells.
    fn encode(&self, enc: &mut Enc, tag: u8) {
        let held = (0..self.blocks()).filter(|b| self.holds(*b)).count();
        if held == 0 {
            return;
        }
        // E7: cannot miss: a count of blocks, rows or cells, each of which `reserve` counts in a `u32`
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        enc.u8(tag);
        enc.len(count(held));
        for b in (0..self.blocks()).filter(|b| self.holds(*b)) {
            enc.u32(count(b));
            // E7: cannot miss: the block is one of the table's
            enc.u32(self.key(b).unwrap_or(NO_KEY));
            enc.len(count(self.rows(b).len()));
            for row in self.rows(b) {
                row.encode(enc);
            }
            enc.len(count(self.seen_cells(b).count()));
            for cell in self.seen_cells(b) {
                enc.u32(cell);
            }
            enc.len(count(self.explored_cells(b).count()));
            for (cell, tick) in self.explored_cells(b) {
                enc.u32(cell);
                enc.u32(tick);
            }
        }
    }

    /// Every block as a snapshot carries it. The key of a block that holds
    /// nothing is neither hashed nor saved, so nothing may be decided by it: a
    /// writer claims its block first ([`GroundBlocks::claim`]).
    #[must_use]
    pub fn parts(&self) -> BlockParts {
        let mut parts = BlockParts::default();
        let last = (0..self.blocks())
            .rev()
            .find(|b| self.holds(*b))
            .map_or(0, |b| b.saturating_add(1));
        // E7: cannot miss: a block's index or its rows, each of which `reserve` counts in a `u32`
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        for b in 0..last {
            let key = self.key(b).filter(|_| self.holds(b));
            // E7: rule: a block that holds nothing is saved as kept for nobody
            parts.key.push(key.unwrap_or(NO_KEY));
            parts.len.push(count(self.rows(b).len()));
            parts.rows.extend_from_slice(self.rows(b));
            for cell in self
                .seen_cells(b)
                .filter_map(|cell| self.grid.cell_id(cell))
            {
                parts.seen.push((count(b), cell));
            }
            for (cell, tick) in self.explored_cells(b) {
                if let Some(cell) = self.grid.cell_id(cell) {
                    parts.explored.push((count(b), cell, tick));
                }
            }
        }
        parts
    }

    /// Fill empty blocks from a snapshot's rows.
    fn restore(
        &mut self,
        parts: &BlockParts,
        limits: &Limits,
        what: &'static str,
    ) -> Result<(), GroundRefused> {
        let ragged = GroundRefused::Ragged(what);
        let blocks = parts.key.len();
        let rows = parts
            .len
            .iter()
            .fold(0_usize, |sum, len| sum.saturating_add(slot(*len)));
        if parts.len.len() != blocks || blocks > self.blocks() || rows != parts.rows.len() {
            return Err(ragged);
        }
        if parts.len.iter().any(|len| *len > self.room) {
            return Err(GroundRefused::OverRoom(what));
        }
        for (b, key) in parts.key.iter().enumerate() {
            self.reset(b, *key);
        }
        let mut left = parts.rows.as_slice();
        for (b, len) in parts.len.iter().enumerate() {
            let (mine, rest) = left.split_at_checked(slot(*len)).ok_or(ragged)?;
            left = rest;
            if !mine.is_sorted_by(|a, b| a.column < b.column) {
                return Err(ragged);
            }
            for row in mine {
                limits.check(row, self.grid, what)?;
                self.write(b, *row, Word::PassedOn, Full::TurnsAway);
            }
        }
        let block = |b: u32| Some(slot(b)).filter(|b| *b < blocks).ok_or(ragged);
        let number = |cell: u32| {
            self.grid
                .cell_number(cell)
                .ok_or(GroundRefused::OutOfRange(what))
        };
        // A cell's id and its number run the same way within a block, so the
        // rows are strictly ascending as they were written.
        if !parts.seen.is_sorted_by(|a, b| a < b)
            || !parts.explored.is_sorted_by(|a, b| (a.0, a.1) < (b.0, b.1))
        {
            return Err(ragged);
        }
        let mut seen = Vec::with_capacity(parts.seen.len());
        for (b, cell) in &parts.seen {
            seen.push((block(*b)?, number(*cell)?));
        }
        let mut explored = Vec::with_capacity(parts.explored.len());
        for (b, cell, tick) in &parts.explored {
            if *tick > limits.tick {
                return Err(GroundRefused::OutOfRange(what));
            }
            explored.push((block(*b)?, number(*cell)?, *tick));
        }
        for (b, cell) in seen {
            self.see(b, cell);
        }
        for (b, cell, tick) in explored {
            self.explore(b, cell, tick);
        }
        // A block that holds nothing is kept for nobody, and one kept for
        // nobody holds nothing.
        if (0..blocks).any(|b| self.holds(b) != (self.key(b) != Some(NO_KEY))) {
            return Err(ragged);
        }
        Ok(())
    }
}

/// Why a snapshot's ground was refused, by the part of it that was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroundRefused {
    /// Its columns disagree in length, or its rows are not in order.
    Ragged(&'static str),
    /// It names a column, a cell or a height the map has not got, a seat the
    /// match has not got, or a tick not yet played.
    OutOfRange(&'static str),
    /// A block holds more columns than its room.
    OverRoom(&'static str),
}

/// What a snapshot's rows may name.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// The tick the snapshot was taken at.
    pub(crate) tick: u32,
    /// The map's height, in voxels.
    pub(crate) height: i32,
    /// The match's seats.
    pub(crate) seats: u32,
}

impl Limits {
    /// Whether `row` is one a run writes.
    fn check(&self, row: &Learnt, grid: Grid, what: &'static str) -> Result<(), GroundRefused> {
        let Column { top, footing, .. } = row.what;
        let stands = footing >= -1
            && footing <= top
            && i32::from(top) < self.height
            && row.seen <= self.tick;
        if stands && row.column < grid.columns() {
            Ok(())
        } else {
            Err(GroundRefused::OutOfRange(what))
        }
    }
}

/// Every seat's ground as a snapshot carries it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GroundParts {
    /// What each seat was told, its turn having come.
    pub told: Vec<(u8, Learnt)>,
    /// What each seat was told that still waits.
    pub queued: Vec<(u8, Learnt)>,
    /// Each seat's waiting clusters, `(seat, cluster)`, the oldest first.
    pub order: Vec<(u8, u32)>,
    /// The cells each seat has seen, `(seat, cell)`, ascending; a cell by its
    /// id ([`crate::survey::cell_of`]).
    pub seen: Vec<(u8, u32)>,
    /// What the units carry.
    pub units: BlockParts,
    /// What the groups cut off from their cores keep.
    pub groups: BlockParts,
}

/// The rooms of the ground tables ([`GroundTables::reserve`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GroundRooms {
    /// The seats of the match.
    pub seats: u32,
    /// The unit table's rows.
    pub units: u32,
    /// The beacon table's rows.
    pub beacons: u32,
    /// Columns a unit learns: `sensing.unit_ground_room`.
    pub unit_columns: u32,
    /// Columns a cut-off group keeps: `sensing.group_ground_room`.
    pub group_columns: u32,
}

/// Which columns a sensor is asked about ([`GroundTables::next`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ask {
    /// Where the seat's ground stands otherwise than the true one.
    Wrong,
    /// Where what the seat was told, queued or not, does.
    Unheard,
}

/// What the seats, their units and their cut-off groups know of the ground (see
/// the module docs).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GroundTables {
    grid: Grid,
    /// The map as it was generated: worked out again on a restore, never hashed
    /// or saved.
    made: Reserved<Column>,
    /// [`Made::ore`], held beside it.
    ore: Reserved<(u32, i32)>,
    /// What each seat was told, its turn having come.
    told: Sheet,
    /// What each seat was told that still waits.
    queued: Sheet,
    /// Each seat's waiting clusters, the oldest first: a map's worth a seat, of
    /// which the first [`GroundTables::waiting`] are in use.
    order: Reserved<u32>,
    /// How many clusters each seat has waiting.
    waiting: Reserved<u32>,
    /// The cells each seat has seen, one bit a cell.
    seen: Reserved<u64>,
    /// Whether each column lies in a cell its seat has never seen, seat by seat:
    /// the fog mask of the seat's estimates. Derived from `seen`.
    unseen: Reserved<bool>,
    /// [`Ask::Wrong`]'s bits, seat by seat and row by row. Derived.
    wrong: Reserved<u64>,
    /// [`Ask::Unheard`]'s bits. Derived.
    unheard: Reserved<u64>,
    /// What each unit carries, a block a unit row.
    pub(crate) units: GroundBlocks,
    /// What each cut-off group keeps, a block a naming Stake's row.
    pub(crate) groups: GroundBlocks,
    /// Scratch, empty between ticks: the groups' blocks as they stood before a
    /// pass that re-forms the groups.
    before: GroundBlocks,
    /// Scratch: the cells one telling was the first to tell a seat were
    /// explored, one bit a cell.
    fresh: Reserved<u64>,
    /// How often a full unit was shown a column it could not learn. Diagnostic,
    /// never hashed: begun again on a restore.
    unlearnt: u64,
    /// How many columns made way in a full group. Diagnostic, as `unlearnt` is.
    dropped: u64,
}

impl GroundTables {
    /// The seats' grounds' tag in the hash, after the crews' searches' 38.
    pub const TOLD_HASH_TAG: u8 = 39;
    /// The queues' tag.
    pub const QUEUE_HASH_TAG: u8 = 40;
    /// The seats' seen cells' tag.
    pub const SEEN_HASH_TAG: u8 = 41;
    /// The units' lists' tag.
    pub const UNIT_HASH_TAG: u8 = 42;
    /// The groups' lists' tag.
    pub const GROUP_HASH_TAG: u8 = 43;

    /// Tables of `rooms` on a map generated as `made`, nobody told anything.
    #[must_use]
    pub fn new(grid: Grid, made: Made, rooms: GroundRooms) -> GroundTables {
        let mut tables = GroundTables {
            grid,
            made: made.columns.into(),
            ore: made.ore.into(),
            told: Sheet::new(grid, 0),
            queued: Sheet::new(grid, 0),
            order: Reserved::default(),
            waiting: Reserved::default(),
            seen: Reserved::default(),
            unseen: Reserved::default(),
            wrong: Reserved::default(),
            unheard: Reserved::default(),
            units: GroundBlocks::new(grid, 0, rooms.unit_columns),
            groups: GroundBlocks::new(grid, 0, rooms.group_columns),
            before: GroundBlocks::new(grid, 0, rooms.group_columns),
            fresh: Reserved::default(),
            unlearnt: 0,
            dropped: 0,
        };
        tables.reserve(rooms);
        tables
    }

    /// The rooms [`GroundTables::new`] gives, kept for what is held.
    pub fn reserve(&mut self, rooms: GroundRooms) {
        let grid = self.grid;
        let GroundRooms {
            seats,
            units,
            beacons,
            ..
        } = rooms;
        let clusters = slot(seats.saturating_mul(grid.clusters()));
        let words = slot(seats.saturating_mul(grid.cell_words()));
        let columns = slot(seats.saturating_mul(grid.columns()));
        let bits = slot(
            seats
                .saturating_mul(grid.row_words())
                .saturating_mul(grid.depth.get()),
        );
        self.made.reserve_total(slot(grid.columns()));
        // Never written again: the seams are the map's.
        self.ore.reserve_total(self.ore.len());
        self.told.reserve(seats);
        self.queued.reserve(seats);
        self.order.reserve_total(clusters);
        self.waiting.reserve_total(slot(seats));
        self.seen.reserve_total(words);
        self.unseen.reserve_total(columns);
        self.wrong.reserve_total(bits);
        self.unheard.reserve_total(bits);
        self.units.reserve(units);
        self.groups.reserve(beacons);
        self.before.reserve(beacons);
        self.fresh.reserve_total(slot(grid.cell_words()));
        self.order.resize(clusters, 0);
        self.waiting.resize(slot(seats), 0);
        self.seen.resize(words, 0);
        self.unseen.resize(columns, true);
        self.wrong.resize(bits, 0);
        self.unheard.resize(bits, 0);
        self.fresh.resize(slot(grid.cell_words()), 0);
    }

    /// How the map's columns, clusters and cells are numbered.
    #[must_use]
    pub const fn grid(&self) -> Grid {
        self.grid
    }

    /// What the units carry.
    #[must_use]
    pub const fn units(&self) -> &GroundBlocks {
        &self.units
    }

    /// What the groups cut off from their cores keep.
    #[must_use]
    pub const fn groups(&self) -> &GroundBlocks {
        &self.groups
    }

    /// How often a full unit was shown a column it could not learn, counted
    /// once a unit and look, since the world was built or last restored.
    #[must_use]
    pub const fn unlearnt(&self) -> u64 {
        self.unlearnt
    }

    /// How many columns made way in a full group since the world was built or
    /// last restored.
    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }

    /// The column at `(x, y)` as it was generated.
    pub(crate) fn made(&self, x: i32, y: i32) -> Column {
        let column = self.grid.column(x, y);
        let made = column.and_then(|column| self.made.get(slot(column)).copied());
        // E7: rule: a column off the map is no ground
        made.unwrap_or_default()
    }

    /// What the map made at height `z` of the column `(x, y)`: its top, a
    /// seam's ore as deep as it goes, the dirt of the map's skin, and stone below
    /// ([`crate::mapgen`]'s steps). The bedrock under it reads as stone, which
    /// nothing is ever dug to.
    pub(crate) fn made_at(&self, x: i32, y: i32, z: i32) -> Material {
        let made = self.made(x, y);
        let depth = i32::from(made.top).saturating_sub(z);
        let ore = || {
            let column = self.grid.column(x, y)?;
            let at = self.ore.binary_search_by_key(&column, |(c, _)| *c).ok()?;
            self.ore.get(at).map(|(_, deep)| *deep)
        };
        if depth < 0 {
            Material::AIR
        } else if depth == 0 || ore().is_some_and(|deep| depth < deep) {
            Material::from_raw(made.material)
        } else if depth < crate::mapgen::TERRAIN_SKIN_VOXELS {
            Material::DIRT
        } else {
            Material::STONE
        }
    }

    /// `column` as `seat` holds it, its turn having come: the generated one
    /// until it is told another.
    pub(crate) fn ground(&self, seat: SeatId, column: u32) -> Column {
        let made = || self.made.get(slot(column)).copied();
        self.told
            .get(seat, column)
            .map(|row| row.what)
            .or_else(made)
            // E7: rule: a column off the map is no ground
            .unwrap_or_default()
    }

    /// The last `seat` was told of `column`, queued or not, or `None` for a
    /// column it was told nothing of.
    fn last_told(&self, seat: SeatId, column: u32) -> Option<Learnt> {
        self.queued
            .get(seat, column)
            .or_else(|| self.told.get(seat, column))
    }

    /// What `seat` was told of `column`, its turn having come.
    pub(crate) fn told(&self, seat: SeatId, column: u32) -> Option<Learnt> {
        self.told.get(seat, column)
    }

    /// What `seat` was told of `column` that still waits.
    pub(crate) fn queued(&self, seat: SeatId, column: u32) -> Option<Learnt> {
        self.queued.get(seat, column)
    }

    /// The columns of `cluster` that `seat` has waiting.
    pub(crate) fn queued_in(&self, seat: SeatId, cluster: u32) -> impl Iterator<Item = u32> {
        (self.queued.held(seat, cluster) > 0)
            .then(|| self.grid.columns_of(cluster))
            .into_iter()
            .flatten()
            .filter(move |column| self.queued.get(seat, *column).is_some())
    }

    /// `seat` is told `row`: laid into its queue unless what it was told last is
    /// as late ([`Word`]). `true` when it was laid.
    pub(crate) fn lay(&mut self, seat: SeatId, row: Learnt, word: Word) -> bool {
        let Some(cluster) = self.grid.cluster_of(row.column) else {
            return false;
        };
        let known = self.last_told(seat, row.column);
        if known.is_some_and(|known| !word.is_later(&known, &row)) {
            return false;
        }
        if self.queued.held(seat, cluster) == 0 {
            let first = u32::from(seat.raw()).saturating_mul(self.grid.clusters());
            let Some(waiting) = self.waiting.get_mut(usize::from(seat.raw())) else {
                return false;
            };
            let end = slot(first.saturating_add(*waiting));
            if let Some(place) = self.order.get_mut(end) {
                *place = cluster;
                *waiting = waiting.saturating_add(1);
            }
        }
        self.queued.set(seat, row);
        true
    }

    /// `seat`'s waiting clusters, the oldest first.
    #[must_use]
    pub fn waiting(&self, seat: SeatId) -> &[u32] {
        let first = u32::from(seat.raw()).saturating_mul(self.grid.clusters());
        let held = self.waiting.get(usize::from(seat.raw())).copied();
        // E7: rule: a seat the match has not got has nothing waiting
        let len = held.unwrap_or(0);
        // E7: cannot miss: a seat's clusters lie inside its span, laid whole at `reserve`
        self.order
            .get(slot(first)..slot(first.saturating_add(len)))
            .unwrap_or(&[])
    }

    /// `seat`'s turn: its oldest waiting cluster is laid into its ground, every
    /// column of it at once. The cluster, or `None` where nothing waits.
    pub(crate) fn take_turn(&mut self, seat: SeatId) -> Option<u32> {
        let cluster = self.waiting(seat).first().copied()?;
        for column in self.grid.columns_of(cluster) {
            if let Some(row) = self.queued.take(seat, column) {
                self.told.set(seat, row);
                // Nothing waits over it now, so its ground is what it was told.
                let news = self.asks(Ask::Unheard, seat, column);
                self.ask(Ask::Wrong, seat, column, news);
            }
        }
        let first = slot(u32::from(seat.raw()).saturating_mul(self.grid.clusters()));
        let waiting = self.waiting.get_mut(usize::from(seat.raw()))?;
        let end = first.saturating_add(slot(*waiting));
        *waiting = waiting.saturating_sub(1);
        self.order.get_mut(first..end)?.rotate_left(1);
        Some(cluster)
    }

    /// The word and the bit [`Ask`]'s sets keep `seat`'s column `(x, y)` at.
    fn ask_bit(&self, seat: SeatId, x: u32, y: u32) -> (usize, u64) {
        let rows = u32::from(seat.raw())
            .saturating_mul(self.grid.depth.get())
            .saturating_add(y);
        let (word, mask) = bit(x);
        let before = slot(rows.saturating_mul(self.grid.row_words()));
        (before.saturating_add(word), mask)
    }

    /// Where `column` lies as [`GroundTables::ask_bit`] takes it.
    fn ask_place(&self, column: u32) -> Option<(u32, u32)> {
        let width = self.grid.width.get();
        Some((column.checked_rem(width)?, column.checked_div(width)?))
    }

    /// Whether `column` is in `seat`'s `which` set.
    pub(crate) fn asks(&self, which: Ask, seat: SeatId, column: u32) -> bool {
        let Some((x, y)) = self.ask_place(column) else {
            return false;
        };
        let (word, mask) = self.ask_bit(seat, x, y);
        let words = match which {
            Ask::Wrong => &self.wrong,
            Ask::Unheard => &self.unheard,
        };
        words.get(word).is_some_and(|held| held & mask != 0)
    }

    /// Put `column` in `seat`'s `which` set, or take it out.
    fn ask(&mut self, which: Ask, seat: SeatId, column: u32, on: bool) {
        let Some((x, y)) = self.ask_place(column) else {
            return;
        };
        let (word, mask) = self.ask_bit(seat, x, y);
        let words = match which {
            Ask::Wrong => &mut self.wrong,
            Ask::Unheard => &mut self.unheard,
        };
        if let Some(held) = words.get_mut(word) {
            if on {
                *held |= mask;
            } else {
                *held &= !mask;
            }
        }
    }

    /// Hold what `seat` knows of `column` against how it stands, `truth`, and
    /// put it in the sets it belongs in.
    pub(crate) fn compare(&mut self, seat: SeatId, column: u32, truth: Column) {
        let ground = self.ground(seat, column);
        let known = self.queued.get(seat, column).map_or(ground, |row| row.what);
        self.ask(Ask::Wrong, seat, column, ground != truth);
        self.ask(Ask::Unheard, seat, column, known != truth);
    }

    /// The first column of `seat`'s `which` set on row `y` from `x` to `last`,
    /// by its x.
    pub(crate) fn next(&self, which: Ask, seat: SeatId, y: i32, x: i32, last: i32) -> Option<i32> {
        let last = u32::try_from(last)
            .ok()?
            .min(self.grid.width.get().saturating_sub(1));
        let (mut x, y) = (u32::try_from(x.max(0)).ok()?, u32::try_from(y).ok()?);
        if y >= self.grid.depth.get() {
            return None;
        }
        let words = match which {
            Ask::Wrong => &self.wrong,
            Ask::Unheard => &self.unheard,
        };
        while x <= last {
            let (word, _) = self.ask_bit(seat, x, y);
            let left = words.get(word)? >> (x & 63);
            if left != 0 {
                let found = x.saturating_add(left.trailing_zeros());
                return (found <= last).then(|| i32::try_from(found).ok()).flatten();
            }
            x = (x | 63).saturating_add(1);
        }
        None
    }

    /// How many columns are in `seat`'s two sets: where its ground is wrong,
    /// and where what it was told is.
    #[must_use]
    pub fn differing(&self, seat: SeatId) -> [u32; 2] {
        let row = self.grid.row_words().saturating_mul(self.grid.depth.get());
        let span = GroundBlocks::span(usize::from(seat.raw()), row);
        [&self.wrong, &self.unheard].map(|words| {
            words
                .get(span.clone())
                // E7: rule: a seat the match has not got knows nothing wrong
                .unwrap_or(&[])
                .iter()
                .fold(0, |sum, word| u32::saturating_add(sum, word.count_ones()))
        })
    }

    /// Whether `seat` has seen the cell numbered `cell`.
    #[must_use]
    pub fn has_seen(&self, seat: SeatId, cell: u32) -> bool {
        let (word, mask) = bit(cell);
        self.seen
            .get(GroundBlocks::span(
                usize::from(seat.raw()),
                self.grid.cell_words(),
            ))
            .and_then(|words| words.get(word))
            .is_some_and(|held| held & mask != 0)
    }

    /// Mark the cell numbered `cell` seen by `seat`.
    pub(crate) fn see(&mut self, seat: SeatId, cell: u32) {
        let (word, mask) = bit(cell);
        let span = GroundBlocks::span(usize::from(seat.raw()), self.grid.cell_words());
        let new = self
            .seen
            .get_mut(span)
            .and_then(|words| words.get_mut(word))
            .is_some_and(|held| {
                let new = *held & mask == 0;
                *held |= mask;
                new
            });
        if new {
            self.uncover(seat, cell);
        }
    }

    /// Take the cell numbered `cell` out of `seat`'s mask.
    pub(crate) fn uncover(&mut self, seat: SeatId, cell: u32) {
        let columns = self.unseen_span(seat);
        if let Some(unseen) = self.unseen.get_mut(columns) {
            for column in self.grid.columns_of_cell(cell) {
                if let Some(unseen) = unseen.get_mut(slot(column)) {
                    *unseen = false;
                }
            }
        }
    }

    /// Make every seat's mask again from the cells it has seen.
    pub(crate) fn cover_the_unseen(&mut self) {
        self.unseen.fill(true);
        let words = crate::math::index::row(self.grid.cell_words().max(1));
        for seat in (0..=u8::MAX)
            .take(self.seen.len().div_euclid(words))
            .map(SeatId::new)
        {
            for cell in 0..self.grid.cells() {
                if self.has_seen(seat, cell) {
                    self.uncover(seat, cell);
                }
            }
        }
    }

    /// Where `seat`'s columns lie in the mask.
    fn unseen_span(&self, seat: SeatId) -> core::ops::Range<usize> {
        GroundBlocks::span(usize::from(seat.raw()), self.grid.columns())
    }

    /// One entry a column of the map, by its number: `true` where `seat` has
    /// never seen the cell it lies in. The fog mask of what the seat is told of
    /// a way ([`crate::pathing::estimate::Fog`]). Before a match's first tick,
    /// which no look has come before, the cells its sensors stand in sight of
    /// are out of it too. `None` for a seat the match has not got.
    #[must_use]
    pub fn unseen(&self, seat: SeatId) -> Option<&[bool]> {
        self.unseen.get(self.unseen_span(seat))
    }

    /// The cells `seat` has seen, by number, ascending.
    pub fn seen_cells(&self, seat: SeatId) -> impl Iterator<Item = u32> + '_ {
        let span = GroundBlocks::span(usize::from(seat.raw()), self.grid.cell_words());
        // E7: rule: a seat the match has not got has seen nothing
        set_bits(self.seen.get(span).unwrap_or(&[]))
    }

    /// Write `row` into unit row `b`'s list, counting it where there is no room.
    pub(crate) fn unit_learns(&mut self, b: usize, row: Learnt, word: Word) -> Wrote {
        let wrote = self.units.write(b, row, word, Full::TurnsAway);
        if wrote == Wrote::TurnedAway {
            self.unlearnt = self.unlearnt.saturating_add(1);
        }
        wrote
    }

    /// Write `row` into group `b`'s list, counting the column that made way.
    pub(crate) fn group_learns(&mut self, b: usize, row: Learnt, word: Word) -> Wrote {
        let wrote = self.groups.write(b, row, word, Full::DropsTheOldest);
        if matches!(wrote, Wrote::LearntOverOldest | Wrote::TurnedAway) {
            self.dropped = self.dropped.saturating_add(1);
        }
        wrote
    }

    /// Whether group `b` is full of columns seen on `now`, so that another seen
    /// now would only push one of them out.
    pub(crate) fn group_is_spent(&self, b: usize, now: u32) -> bool {
        self.groups.full_since(b).is_some_and(|since| since >= now)
    }

    /// Whether unit row `b`'s list is full.
    pub(crate) fn unit_is_full(&self, b: usize) -> bool {
        self.units.full_since(b).is_some()
    }

    /// The unit in row `b` forgets what it learnt of `column`.
    pub(crate) fn unit_forgets(&mut self, b: usize, column: u32) {
        self.units.remove(b, column);
    }

    /// Mark the cell numbered `cell` seen by the unit in row `b`.
    pub(crate) fn unit_sees(&mut self, b: usize, cell: u32) {
        self.units.see(b, cell);
    }

    /// Mark the cell numbered `cell` seen by group `b`.
    pub(crate) fn group_sees(&mut self, b: usize, cell: u32) {
        self.groups.see(b, cell);
    }

    /// Mark the cell numbered `cell` explored on `tick` by the unit in row `b`.
    pub(crate) fn unit_explores(&mut self, b: usize, cell: u32, tick: u32) {
        self.units.explore(b, cell, tick);
    }

    /// Mark the cell numbered `cell` explored on `tick` by group `b`.
    pub(crate) fn group_explores(&mut self, b: usize, cell: u32, tick: u32) {
        self.groups.explore(b, cell, tick);
    }

    /// The unit in row `b` told what it carries: it keeps none of it, but for
    /// the cells it explored while `explored` says the Stake it scans for does
    /// not know of them.
    pub(crate) fn unit_told(&mut self, b: usize, explored: bool) {
        if explored {
            self.units.keep_explored(b);
        } else if let Some(key) = self.units.key(b) {
            self.units.reset(b, key);
        }
    }

    /// Set the groups' blocks aside for a pass that re-forms the groups, every
    /// group holding nothing; `false`, and nothing done, where none held
    /// anything.
    pub(crate) fn set_groups_aside(&mut self) -> bool {
        if !self.groups.holds_any() {
            return false;
        }
        core::mem::swap(&mut self.groups, &mut self.before);
        true
    }

    /// The groups' blocks as they stood before the pass.
    pub(crate) const fn set_aside(&self) -> &GroundBlocks {
        &self.before
    }

    /// The pass is over: empty the scratch.
    pub(crate) fn groups_moved(&mut self) {
        for b in 0..self.before.blocks() {
            self.before.reset(b, NO_KEY);
        }
    }

    /// Begin a telling: no cell it tells of is new yet.
    pub(crate) fn begin_telling(&mut self) {
        self.fresh.fill(0);
    }

    /// Note that the telling was the first to tell a seat the cell numbered
    /// `cell` was explored.
    pub(crate) fn note_fresh(&mut self, cell: u32) {
        let (word, mask) = bit(cell);
        if let Some(held) = self.fresh.get_mut(word) {
            *held |= mask;
        }
    }

    /// Whether the telling told a seat of the cell numbered `cell` first.
    pub(crate) fn is_fresh(&self, cell: u32) -> bool {
        let (word, mask) = bit(cell);
        self.fresh.get(word).is_some_and(|held| held & mask != 0)
    }

    /// Whether the telling told a seat of any cell first.
    pub(crate) fn any_fresh(&self) -> bool {
        self.fresh.iter().any(|word| *word != 0)
    }

    /// Take the digests of the clusters written since the last call: after the
    /// tick's last write, before the hash.
    pub(crate) fn settle(&mut self) {
        self.told.settle();
        self.queued.settle();
    }

    /// The five hash blocks, each nothing while it is empty: every seat's ground
    /// by its clusters' digests, the queues by theirs in the order they wait,
    /// the seats' seen cells, and what the units and the groups carry.
    pub fn encode(&self, enc: &mut Enc) {
        // E7: cannot miss: at most a cluster a seat, which `reserve` counts in a `u32`
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let told = || {
            self.told
                .clusters()
                .filter(|(seat, cluster)| self.told.held(*seat, *cluster) > 0)
        };
        let clusters = told().count();
        if clusters > 0 {
            enc.u8(Self::TOLD_HASH_TAG);
            enc.len(count(clusters));
            for (seat, cluster) in told() {
                enc.u8(seat.raw());
                enc.u32(cluster);
                enc.u64(self.told.digest(seat, cluster));
            }
        }
        let seats = || (0..=u8::MAX).take(self.waiting.len()).map(SeatId::new);
        if self.waiting.iter().any(|waiting| *waiting > 0) {
            enc.u8(Self::QUEUE_HASH_TAG);
            for seat in seats() {
                enc.len(count(self.waiting(seat).len()));
                for cluster in self.waiting(seat) {
                    enc.u32(*cluster);
                    enc.u64(self.queued.digest(seat, *cluster));
                }
            }
        }
        if self.seen.iter().any(|word| *word != 0) {
            enc.u8(Self::SEEN_HASH_TAG);
            for word in &self.seen {
                enc.u64(*word);
            }
        }
        self.units.encode(enc, Self::UNIT_HASH_TAG);
        self.groups.encode(enc, Self::GROUP_HASH_TAG);
    }

    /// Everything a snapshot carries: what differs from the generated map, the
    /// queues, the cells and the lists.
    #[must_use]
    pub fn parts(&self) -> GroundParts {
        let rows = |sheet: &Sheet| sheet.rows().map(|(seat, row)| (seat.raw(), row)).collect();
        let seats = || (0..=u8::MAX).take(self.waiting.len()).map(SeatId::new);
        GroundParts {
            told: rows(&self.told),
            queued: rows(&self.queued),
            order: seats()
                .flat_map(|seat| self.waiting(seat).iter().map(move |c| (seat.raw(), *c)))
                .collect(),
            seen: seats()
                .flat_map(|seat| self.seen_cells(seat).map(move |cell| (seat.raw(), cell)))
                .filter_map(|(seat, cell)| Some((seat, self.grid.cell_id(cell)?)))
                .collect(),
            units: self.units.parts(),
            groups: self.groups.parts(),
        }
    }

    /// Fill tables that hold nothing from a snapshot's parts, every digest
    /// taken again. The two sets of differing columns are the caller's to work
    /// out, once the world stands.
    ///
    /// # Errors
    ///
    /// [`GroundRefused`], and the tables are then no use.
    pub(crate) fn restore(
        &mut self,
        parts: &GroundParts,
        limits: &Limits,
    ) -> Result<(), GroundRefused> {
        let seat_of = |seat: u8, what: &'static str| {
            if u32::from(seat) < limits.seats {
                Ok(SeatId::new(seat))
            } else {
                Err(GroundRefused::OutOfRange(what))
            }
        };
        for (sheet, rows, what) in [
            (&mut self.told, &parts.told, "ground_told"),
            (&mut self.queued, &parts.queued, "ground_queued"),
        ] {
            let mut last = None;
            for (seat, row) in rows {
                let seat = seat_of(*seat, what)?;
                limits.check(row, self.grid, what)?;
                // As `Sheet::rows` writes them, so none is written twice.
                let place = Some((seat, self.grid.cluster_of(row.column), row.column));
                if place <= last {
                    return Err(GroundRefused::Ragged(what));
                }
                last = place;
                sheet.set(seat, *row);
            }
        }
        // What waits is no earlier a word than what was told before it.
        let stale = parts.queued.iter().any(|(seat, row)| {
            self.told
                .get(SeatId::new(*seat), row.column)
                .is_some_and(|told| told.seen > row.seen)
        });
        if stale {
            return Err(GroundRefused::OutOfRange("ground_queued"));
        }
        self.restore_order(parts, seat_of)?;
        if !parts.seen.is_sorted_by(|a, b| a < b) {
            return Err(GroundRefused::Ragged("ground_seen"));
        }
        for (seat, cell) in &parts.seen {
            let cell = self
                .grid
                .cell_number(*cell)
                .ok_or(GroundRefused::OutOfRange("ground_seen"))?;
            self.see(seat_of(*seat, "ground_seen")?, cell);
        }
        self.units.restore(&parts.units, limits, "ground_units")?;
        self.groups
            .restore(&parts.groups, limits, "ground_groups")?;
        self.settle();
        Ok(())
    }

    /// The queues' order: every cluster that holds a waiting column once, and
    /// no other, seat by seat.
    fn restore_order(
        &mut self,
        parts: &GroundParts,
        seat_of: impl Fn(u8, &'static str) -> Result<SeatId, GroundRefused>,
    ) -> Result<(), GroundRefused> {
        const WHAT: &str = "ground_order";
        let held = self
            .queued
            .clusters()
            .filter(|(seat, cluster)| self.queued.held(*seat, *cluster) > 0)
            .count();
        if held != parts.order.len() || !parts.order.is_sorted_by_key(|(seat, _)| *seat) {
            return Err(GroundRefused::Ragged(WHAT));
        }
        for (seat, cluster) in &parts.order {
            let seat = seat_of(*seat, WHAT)?;
            if *cluster >= self.grid.clusters() {
                return Err(GroundRefused::OutOfRange(WHAT));
            }
            if self.queued.held(seat, *cluster) == 0 || self.waiting(seat).contains(cluster) {
                return Err(GroundRefused::Ragged(WHAT));
            }
            let first = u32::from(seat.raw()).saturating_mul(self.grid.clusters());
            let Some(waiting) = self.waiting.get_mut(usize::from(seat.raw())) else {
                return Err(GroundRefused::OutOfRange(WHAT));
            };
            if let Some(place) = self.order.get_mut(slot(first.saturating_add(*waiting))) {
                *place = *cluster;
                *waiting = waiting.saturating_add(1);
            }
        }
        Ok(())
    }
}

/// What one unit carries of the ground, or one group cut off from its core
/// keeps, read ([`crate::world::World::ground_carried_by`],
/// [`crate::world::World::ground_kept_at`]).
#[derive(Clone, Copy, Debug)]
pub struct GroundList<'a> {
    blocks: &'a GroundBlocks,
    b: usize,
}

impl<'a> GroundList<'a> {
    /// Block `b` of `blocks`.
    pub(crate) const fn new(blocks: &'a GroundBlocks, b: usize) -> GroundList<'a> {
        GroundList { blocks, b }
    }

    /// The columns learnt, ascending by number.
    #[must_use]
    pub fn columns(&self) -> &'a [Learnt] {
        self.blocks.rows(self.b)
    }

    /// Whether the cell `cell` ([`crate::survey::cell_of`]) was seen.
    #[must_use]
    pub fn has_seen(&self, cell: u32) -> bool {
        let number = self.blocks.grid.cell_number(cell);
        number.is_some_and(|number| self.blocks.has_seen(self.b, number))
    }

    /// The tick the cell `cell` was explored on.
    #[must_use]
    pub fn explored_on(&self, cell: u32) -> Option<u32> {
        let number = self.blocks.grid.cell_number(cell)?;
        self.blocks.explored_on(self.b, number)
    }
}

/// One seat's ground, read ([`crate::world::World::ground_of`]).
#[derive(Clone, Copy, Debug)]
pub struct SeatGround<'a> {
    seat: SeatId,
    tables: &'a GroundTables,
    features: &'a FeatureTable,
}

impl<'a> SeatGround<'a> {
    /// `seat`'s part of `tables`, on a map of `features`.
    pub(crate) const fn new(
        seat: SeatId,
        tables: &'a GroundTables,
        features: &'a FeatureTable,
    ) -> SeatGround<'a> {
        SeatGround {
            seat,
            tables,
            features,
        }
    }

    /// How the map's columns, clusters and cells are numbered.
    #[must_use]
    pub const fn grid(&self) -> Grid {
        self.tables.grid
    }

    /// The column numbered `column` as the seat holds it, what waits left out:
    /// the generated one until it is told another. `None` off the map.
    #[must_use]
    pub fn column(&self, column: u32) -> Option<Column> {
        (column < self.tables.grid.columns()).then(|| self.tables.ground(self.seat, column))
    }

    /// What the seat was told of the column numbered `column`, its turn having
    /// come; `None` where it was told nothing.
    #[must_use]
    pub fn told(&self, column: u32) -> Option<Learnt> {
        self.tables.told.get(self.seat, column)
    }

    /// What waits over the column numbered `column`.
    #[must_use]
    pub fn queued(&self, column: u32) -> Option<Learnt> {
        self.tables.queued.get(self.seat, column)
    }

    /// The clusters that wait, the oldest first.
    #[must_use]
    pub fn waiting(&self) -> &'a [u32] {
        self.tables.waiting(self.seat)
    }

    /// Whether the column numbered `column` stands otherwise than the seat's
    /// ground has it, and otherwise than the seat was last told, which may still
    /// wait. Worked out from the world, so no seat is told it.
    #[must_use]
    pub fn differs(&self, column: u32) -> [bool; 2] {
        [Ask::Wrong, Ask::Unheard].map(|which| self.tables.asks(which, self.seat, column))
    }

    /// One digest of the seat's ground as the last tick left it, without what waits.
    pub(crate) fn told_digest(&self) -> u64 {
        let mut all = crate::encoding::StreamingDigest::new();
        for cluster in 0..self.tables.grid.clusters() {
            all.update(&self.cluster_digest(cluster).to_le_bytes());
        }
        all.finish()
    }

    /// The digest of the cluster numbered `cluster` as the seat's ground has it,
    /// 0 while that is as it was generated.
    #[must_use]
    pub fn cluster_digest(&self, cluster: u32) -> u64 {
        self.tables.told.digest(self.seat, cluster)
    }

    /// Whether the seat was last told that the vent or seam at `index` of the
    /// map's features lies open: `None` for no such feature.
    #[must_use]
    pub fn feature_open(&self, index: usize) -> Option<bool> {
        let feature = self.features.get(index)?;
        Some(feature.footprint.iter().any(|at| {
            self.tables.grid.column(at.x, at.y).is_some_and(|column| {
                match self.tables.last_told(self.seat, column) {
                    Some(told) => told.what.open,
                    None => self.tables.ground(self.seat, column).open,
                }
            })
        }))
    }

    /// Whether the seat has ever seen the cell `cell`
    /// ([`crate::survey::cell_of`]).
    #[must_use]
    pub fn has_seen(&self, cell: u32) -> bool {
        self.tables
            .grid
            .cell_number(cell)
            .is_some_and(|cell| self.tables.has_seen(self.seat, cell))
    }

    /// The cells the seat has seen, by id, ascending by number.
    pub fn seen_cells(&self) -> impl Iterator<Item = u32> + 'a {
        let grid = self.tables.grid;
        self.tables
            .seen_cells(self.seat)
            .filter_map(move |cell| grid.cell_id(cell))
    }

    /// One digest of all of it: the seat's ground, what waits and in what
    /// order, and the cells it has seen, as the last tick left them.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut enc = Enc::with_capacity(0);
        let grid = self.tables.grid;
        for cluster in 0..grid.clusters() {
            enc.u64(self.tables.told.digest(self.seat, cluster));
        }
        for cluster in self.waiting() {
            enc.u32(*cluster);
            enc.u64(self.tables.queued.digest(self.seat, *cluster));
        }
        for cell in self.tables.seen_cells(self.seat) {
            enc.u32(cell);
        }
        enc.finish()
    }
}

#[cfg(test)]
mod tests {
    //! The tables alone: the numbering, the fourth place's mark, the rooms and
    //! what a restore refuses. How the ground is learnt and told is
    //! `tests/ground.rs`'s.

    use super::GroundRefused::{OutOfRange, OverRoom, Ragged};
    use super::{
        Ask, Column, Full, Grid, GroundBlocks, GroundParts, GroundRefused, GroundRooms,
        GroundTables, Learnt, Limits, Made, Sheet, Word, Wrote,
    };
    use crate::encoding::Enc;
    use crate::tables::SeatId;

    const SEAT: SeatId = SeatId::new(0);
    const OTHER: SeatId = SeatId::new(1);
    const LIMITS: Limits = Limits {
        tick: 100,
        height: 64,
        seats: 2,
    };

    /// The value at `index` of `list`, which the test filled.
    fn at<T>(list: &mut [T], index: usize) -> &mut T {
        list.get_mut(index).unwrap_or_else(|| panic!("a value"))
    }

    fn grid() -> Grid {
        Grid::new([100, 70, 64], 32).unwrap_or_else(|| panic!("a grid"))
    }

    fn tables() -> GroundTables {
        let grid = grid();
        let made = Made {
            columns: vec![column(10); crate::math::index::row(grid.columns())],
            ore: Vec::new(),
        };
        let rooms = GroundRooms {
            seats: 2,
            units: 3,
            beacons: 3,
            unit_columns: 4,
            group_columns: 4,
        };
        GroundTables::new(grid, made, rooms)
    }

    fn column(top: i16) -> Column {
        Column {
            top,
            footing: top,
            material: 1,
            open: false,
        }
    }

    fn learnt(at: u32, seen: u32, top: i16) -> Learnt {
        Learnt {
            column: at,
            seen,
            what: column(top),
        }
    }

    #[test]
    fn every_column_lies_in_one_cluster_and_a_cell_number_names_its_id() {
        let grid = grid();
        assert_eq!((grid.clusters(), grid.cells()), (4 * 3, 7 * 5));
        let mut met = vec![0_u32; crate::math::index::row(grid.columns())];
        for cluster in 0..grid.clusters() {
            for column in grid.columns_of(cluster) {
                assert_eq!(grid.cluster_of(column), Some(cluster));
                *at(&mut met, crate::math::index::row(column)) += 1;
            }
        }
        assert!(met.iter().all(|times| *times == 1));
        for cell in 0..grid.cells() {
            let id = grid.cell_id(cell).unwrap_or_else(|| panic!("a cell"));
            assert_eq!(grid.cell_number(id), Some(cell));
        }
        assert_eq!(grid.column(100, 0), None);
        assert_eq!(grid.place(105), Some([5, 1]));
    }

    /// Whether every digest `sheet` keeps is the one its columns give.
    fn digests_hold(sheet: &Sheet) -> bool {
        let mut bytes = Vec::new();
        sheet.clusters().all(|(seat, cluster)| {
            sheet.digest(seat, cluster) == sheet.digest_of(seat, cluster, &mut bytes)
        })
    }

    #[test]
    fn every_write_marks_its_cluster() {
        let mut tables = tables();
        for (seat, at) in [(SEAT, 5), (SEAT, 6_999), (OTHER, 5)] {
            assert!(tables.lay(seat, learnt(at, 7, 3), Word::PassedOn));
        }
        tables.settle();
        assert!(digests_hold(&tables.queued) && digests_hold(&tables.told));
        assert_ne!(tables.queued.digest(SEAT, 0), 0);
        // A turn writes both sheets.
        assert_eq!(tables.take_turn(SEAT), Some(0));
        tables.settle();
        assert!(digests_hold(&tables.queued) && digests_hold(&tables.told));
        assert_eq!(tables.queued.digest(SEAT, 0), 0);
        assert_ne!(tables.told.digest(SEAT, 0), 0);
    }

    /// The must-trip twin: a write that skips the mark leaves a digest of what
    /// is no longer there, which is what the check above looks for.
    #[test]
    fn a_write_that_skips_the_mark_is_found() {
        let mut tables = tables();
        assert!(tables.lay(SEAT, learnt(5, 7, 3), Word::PassedOn));
        tables.settle();
        let kept = tables.queued.at(SEAT, 5).unwrap_or(usize::MAX);
        if let Some(what) = tables.queued.what.get_mut(kept) {
            *what = column(4);
        }
        tables.settle();
        assert!(!digests_hold(&tables.queued));
    }

    #[test]
    fn the_queue_keeps_an_entry_a_cluster_and_the_word_seen_last() {
        let mut tables = tables();
        assert!(tables.lay(SEAT, learnt(40, 7, 3), Word::PassedOn));
        assert!(tables.lay(SEAT, learnt(5, 8, 3), Word::PassedOn));
        assert!(tables.lay(SEAT, learnt(41, 9, 3), Word::PassedOn));
        assert_eq!(tables.waiting(SEAT), &[1, 0]);
        assert!(
            !tables.lay(SEAT, learnt(41, 9, 5), Word::PassedOn),
            "seen no later"
        );
        assert!(tables.lay(SEAT, learnt(41, 9, 5), Word::Seen), "seen now");
        assert!(tables.lay(SEAT, learnt(41, 10, 6), Word::PassedOn));
        assert_eq!(tables.take_turn(SEAT), Some(1));
        assert_eq!(tables.waiting(SEAT), &[0]);
        assert_eq!(tables.told.get(SEAT, 41), Some(learnt(41, 10, 6)));
        assert!(
            !tables.lay(SEAT, learnt(41, 4, 2), Word::PassedOn),
            "an older word"
        );
        assert!(tables.waiting(OTHER).is_empty());
        assert_eq!(tables.take_turn(OTHER), None);
        // Every cluster at once fits.
        for cluster in 0..tables.grid.clusters() {
            let at = tables.grid.columns_of(cluster).next();
            assert!(tables.lay(OTHER, learnt(at.unwrap_or(u32::MAX), 9, 1), Word::PassedOn));
        }
        assert_eq!(tables.waiting(OTHER).len(), 12);
    }

    #[test]
    fn a_full_unit_learns_no_more_and_a_full_group_drops_its_oldest() {
        let mut tables = tables();
        for (at, seen) in [(9, 5), (3, 6), (7, 7), (1, 8)] {
            assert_eq!(
                tables.unit_learns(0, learnt(at, seen, 1), Word::PassedOn),
                Wrote::Learnt
            );
            assert_eq!(
                tables.group_learns(0, learnt(at, seen, 1), Word::PassedOn),
                Wrote::Learnt
            );
        }
        assert_eq!((tables.unlearnt(), tables.dropped()), (0, 0));
        let late = learnt(5, 9, 1);
        assert_eq!(
            tables.unit_learns(0, late, Word::PassedOn),
            Wrote::TurnedAway
        );
        assert_eq!(tables.units.of(0, 5), None);
        assert_eq!(tables.units.of(0, 9), Some(learnt(9, 5, 1)));
        assert_eq!(
            tables.group_learns(0, late, Word::PassedOn),
            Wrote::LearntOverOldest
        );
        assert_eq!(tables.groups.of(0, 5), Some(late));
        assert_eq!(tables.groups.of(0, 9), None);
        assert_eq!((tables.unlearnt(), tables.dropped()), (1, 1));
        // A later word of a column it knows needs no room.
        assert_eq!(
            tables.unit_learns(0, learnt(9, 9, 2), Word::PassedOn),
            Wrote::Learnt
        );
        assert_eq!(
            tables.unit_learns(0, learnt(9, 9, 3), Word::PassedOn),
            Wrote::Known
        );
        // Of two words of one tick, what it sees now is the later.
        assert_eq!(
            tables.unit_learns(0, learnt(9, 9, 3), Word::Seen),
            Wrote::Learnt
        );
        assert_eq!(tables.units.of(0, 9), Some(learnt(9, 9, 3)));
        assert_eq!(
            tables.unit_learns(0, learnt(9, 9, 3), Word::Seen),
            Wrote::Known
        );
        // One older than all it holds is itself the one that makes way.
        assert_eq!(
            tables.group_learns(0, learnt(2, 1, 1), Word::PassedOn),
            Wrote::TurnedAway
        );
        assert_eq!(tables.dropped(), 2);
        let columns: Vec<u32> = tables.groups.rows(0).iter().map(|row| row.column).collect();
        assert_eq!(columns, [1, 3, 5, 7]);
    }

    #[test]
    fn the_columns_asked_about_are_the_ones_that_differ() {
        let mut tables = tables();
        for at in [70_u32, 95, 163] {
            tables.compare(SEAT, at, column(4));
        }
        let along = |tables: &GroundTables, which, y| {
            let mut found = Vec::new();
            let mut x = 0;
            while let Some(at) = tables.next(which, SEAT, y, x, 99) {
                found.push(at);
                x = at + 1;
            }
            found
        };
        assert_eq!(along(&tables, Ask::Wrong, 0), [70, 95]);
        assert_eq!(along(&tables, Ask::Unheard, 1), [63]);
        assert_eq!(tables.next(Ask::Wrong, SEAT, 0, 0, 69), None);
        assert_eq!(tables.next(Ask::Wrong, OTHER, 0, 0, 99), None);
        // Told of it, the seat needs no telling, but its ground is wrong until
        // its turn.
        assert!(tables.lay(SEAT, learnt(70, 5, 4), Word::PassedOn));
        tables.compare(SEAT, 70, column(4));
        assert_eq!(tables.differing(SEAT), [3, 2]);
        assert_eq!(tables.take_turn(SEAT), Some(2));
        assert_eq!(tables.differing(SEAT), [2, 2]);
    }

    /// Tables that hold something of everything.
    fn filled() -> GroundTables {
        let mut tables = tables();
        assert!(tables.lay(SEAT, learnt(5, 7, 3), Word::PassedOn));
        assert_eq!(tables.take_turn(SEAT), Some(0));
        assert!(tables.lay(SEAT, learnt(40, 8, 3), Word::PassedOn));
        assert!(tables.lay(SEAT, learnt(5, 9, 4), Word::PassedOn));
        assert!(tables.lay(OTHER, learnt(6_999, 9, 4), Word::PassedOn));
        tables.see(OTHER, 34);
        tables.units.reset(1, 77);
        tables.unit_learns(1, learnt(8, 3, 2), Word::PassedOn);
        tables.unit_sees(1, 4);
        tables.unit_explores(1, 4, 6);
        tables.groups.reset(2, 9);
        tables.group_learns(2, learnt(9, 3, 2), Word::PassedOn);
        tables.group_explores(2, 30, 6);
        tables.settle();
        tables
    }

    fn hash(tables: &GroundTables) -> u64 {
        let mut enc = Enc::with_capacity(0);
        tables.encode(&mut enc);
        enc.finish()
    }

    #[test]
    fn the_tables_round_trip_and_empty_ones_hash_nothing() {
        let mut enc = Enc::with_capacity(0);
        tables().encode(&mut enc);
        assert!(enc.body().is_empty());
        let filled = filled();
        let mut back = tables();
        assert_eq!(back.restore(&filled.parts(), &LIMITS), Ok(()));
        assert_eq!(back.parts(), filled.parts());
        assert_eq!(hash(&back), hash(&filled));
        for (tag, change) in [(39, 0), (40, 1), (41, 2), (42, 3), (43, 4)] {
            let mut other = filled.clone();
            match change {
                0 => other.told.set(SEAT, learnt(5, 7, 2)),
                1 => other.queued.set(SEAT, learnt(5, 9, 2)),
                2 => other.see(SEAT, 0),
                3 => other.unit_sees(1, 5),
                _ => other.group_explores(2, 30, 7),
            }
            other.settle();
            assert_ne!(hash(&other), hash(&filled), "block {tag} is hashed");
        }
    }

    #[test]
    fn a_snapshot_no_run_writes_is_refused() {
        let refused = |what: &str, bend: &dyn Fn(&mut GroundParts), why: GroundRefused| {
            let mut parts = filled().parts();
            bend(&mut parts);
            assert_eq!(tables().restore(&parts, &LIMITS), Err(why), "{what}");
        };
        refused(
            "a column twice",
            &|p| {
                let row = *at(&mut p.told, 0);
                p.told.push(row);
            },
            Ragged("ground_told"),
        );
        refused(
            "a column off the map",
            &|p| at(&mut p.told, 0).1.column = 7_000,
            OutOfRange("ground_told"),
        );
        refused(
            "a tick not played",
            &|p| at(&mut p.queued, 0).1.seen = 101,
            OutOfRange("ground_queued"),
        );
        refused(
            "a wall over its own top",
            &|p| at(&mut p.told, 0).1.what.footing = 9,
            OutOfRange("ground_told"),
        );
        refused(
            "a seat too many",
            &|p| at(&mut p.queued, 2).0 = 2,
            OutOfRange("ground_queued"),
        );
        refused(
            "news older than what was told",
            &|p| at(&mut p.queued, 0).1.seen = 6,
            OutOfRange("ground_queued"),
        );
        refused(
            "an entry with no place",
            &|p| {
                p.order.pop();
            },
            Ragged("ground_order"),
        );
        refused(
            "a place twice",
            &|p| *at(&mut p.order, 1) = *at(&mut p.order, 0),
            Ragged("ground_order"),
        );
        refused(
            "a cell off the map",
            &|p| at(&mut p.seen, 0).1 = 90,
            OutOfRange("ground_seen"),
        );
        refused(
            "a count the rows do not fill",
            &|p| *at(&mut p.units.len, 1) = 2,
            Ragged("ground_units"),
        );
        refused(
            "a list past its room",
            &|p| {
                *at(&mut p.units.len, 1) = 5;
                p.units.rows = (0..5).map(|at| learnt(at, 3, 2)).collect();
            },
            OverRoom("ground_units"),
        );
        refused(
            "a cell explored later than now",
            &|p| at(&mut p.groups.explored, 0).2 = 101,
            OutOfRange("ground_groups"),
        );
        refused(
            "a block kept for nobody that holds something",
            &|p| *at(&mut p.groups.key, 2) = crate::picture::NO_KEY,
            Ragged("ground_groups"),
        );
        refused(
            "more blocks than the table",
            &|p| {
                p.groups.key.push(4);
                p.groups.len.push(0);
            },
            Ragged("ground_groups"),
        );
    }

    #[test]
    fn a_reset_block_holds_nothing() {
        let mut blocks = GroundBlocks::new(grid(), 2, 4);
        blocks.claim(1, 5);
        assert_eq!(
            blocks.write(1, learnt(3, 3, 3), Word::PassedOn, Full::TurnsAway),
            Wrote::Learnt
        );
        blocks.see(1, 3);
        blocks.explore(1, 9, 4);
        blocks.explore(1, 9, 2);
        assert_eq!(blocks.explored_on(1, 9), Some(4));
        blocks.keep_explored(1);
        assert!(blocks.holds(1) && blocks.rows(1).is_empty() && !blocks.has_seen(1, 3));
        blocks.claim(1, 6);
        assert!(!blocks.holds(1) && blocks.explored_on(1, 9).is_none());
        assert_eq!(
            blocks.write(2, learnt(3, 3, 3), Word::PassedOn, Full::TurnsAway),
            Wrote::Refused
        );
    }
}
