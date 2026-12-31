// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cells the other scouts of a Stake leave none of to a scout that asks where to
//! scan next: [`super::claimed`] for every cell at once.
//!
//! Asked cell by cell, it would read every unit of the match for each.

use super::{cell_of, scan_column};
use crate::attack::Party;
use crate::reserved::Reserved;
use crate::targeting::column_of;
use crate::world::World;

/// Scratch, empty between decisions: nothing gathered, and nothing in its two columns, which
/// are as long as the map has cells, by the cell's number.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct CellClaims {
    /// Whose `carried` is, once gathered.
    of: Option<Party>,
    /// How many scouts of that party explored each cell and are still to tell it.
    carried: Reserved<u32>,
    /// Whether the scout last asked for leaves each cell alone.
    closed: Reserved<bool>,
}

impl CellClaims {
    /// The scratch of a map of `cells` cells.
    pub(crate) fn with_room(cells: u32) -> CellClaims {
        let cells = crate::math::index::row(cells);
        let mut claims = CellClaims {
            of: None,
            carried: Reserved::with_capacity(cells),
            closed: Reserved::with_capacity(cells),
        };
        claims.carried.resize(cells, 0);
        claims.closed.resize(cells, false);
        claims
    }

    /// Forget what was gathered: a scout explored a cell, or the decision is over.
    pub(crate) fn clear(&mut self) {
        if self.of.take().is_some() {
            self.carried.fill(0);
            self.closed.fill(false);
        }
    }

    /// Gather the cells the scout in unit row `row`, of `party`, leaves alone.
    pub(super) fn gather<M: crate::seams::Meter + ?Sized>(
        &mut self,
        world: &World,
        (party, row): (Party, usize),
        meter: &M,
    ) {
        let units = crate::math::index::row(world.units().len());
        if self.of != Some(party) {
            self.of = Some(party);
            self.carried.fill(0);
            for other in (0..units).filter(|other| world.is_of_party(*other, party)) {
                meter.rows(1);
                for cell in world.explored_by(other) {
                    if let Some(count) = self.carried.get_mut(crate::math::index::row(cell)) {
                        *count = count.saturating_add(1);
                    }
                }
            }
        }
        for (closed, count) in self.closed.iter_mut().zip(&self.carried) {
            *closed = *count > 0;
        }
        if world.is_of_party(row, party) {
            // One it alone carries is no other's.
            for cell in world.explored_by(row).map(crate::math::index::row) {
                if let Some(closed) = self.closed.get_mut(cell) {
                    *closed = self.carried.get(cell).is_some_and(|count| *count > 1);
                }
            }
        }
        let scout = crate::tables::UnitKind::Scout.id();
        let to = world
            .units()
            .kinds()
            .iter()
            .zip(world.units().destinations());
        for (other, (kind, going)) in to.enumerate().take(row) {
            if *kind != scout || !world.is_of_party(other, party) {
                continue;
            }
            meter.rows(1);
            let to = column_of(*going);
            let cell = cell_of(to).filter(|cell| scan_column(world, party, *cell) == Some(to));
            if let Some(closed) = cell.and_then(|cell| self.slot(world, cell)) {
                *closed = true;
            }
        }
    }

    fn slot(&mut self, world: &World, cell: u32) -> Option<&mut bool> {
        let number = world.cell_number(cell)?;
        self.closed.get_mut(crate::math::index::row(number))
    }

    /// Whether the scout last gathered for leaves `cell` alone.
    pub(super) fn holds(&self, world: &World, cell: u32) -> bool {
        let number = world.cell_number(cell).map(crate::math::index::row);
        number.and_then(|number| self.closed.get(number)) == Some(&true)
    }
}
