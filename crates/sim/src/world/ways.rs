// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a unit finds out about its way (M7's `sense1c-walk`;
//! `docs/design/sensing.md`, section 5).
//!
//! A unit learns what it meets for itself: a step the ground refuses teaches it
//! the columns that step read, in its sight or not, since it has bumped into
//! them, and a charge teaches the raiders of the Stake that bought it the
//! columns it cut. Each writes to its holder as a look does
//! ([`super::ground`]), so the seat learns of it when the unit reports.

use super::World;
use crate::pathing::router::Refused;
use crate::tables::{SeatId, UnitKind};

impl World {
    /// Every unit the ground refused a step on this tick learns the columns the
    /// step read.
    pub(super) fn learn_from_refusals(&mut self) {
        let mut at: usize = 0;
        while let Some(refused) = self.router.refused().get(at).copied() {
            at = at.saturating_add(1);
            self.learn_a_refused_step(refused);
        }
    }

    /// The unit of `refused` learns the columns its step read: the one it
    /// stands on, the one it was to take, and a diagonal's two sides. `false`
    /// where it had no room for one of them, or made room by letting another
    /// column go.
    fn learn_a_refused_step(&mut self, refused: Refused) -> bool {
        let row = crate::math::index::row(refused.unit);
        let (Some(holder), Some(seat)) = (
            self.holder_of_unit_row(row),
            self.units.seats().get(row).copied().map(SeatId::new),
        ) else {
            return true;
        };
        let (fx, fy) = self.surface.coord_of(refused.from);
        let (tx, ty) = self.surface.coord_of(refused.to);
        let mut kept = true;
        for at in [[fx, fy], [tx, ty], [tx, fy], [fx, ty]] {
            kept &= self.learn_column(seat, holder, at);
        }
        kept
    }

    /// The raiders of each Stake whose charge went off on this tick learn the
    /// columns it cut, once the ground stands as the cut left it.
    pub(super) fn learn_the_cuts(&mut self) {
        let mut fired = core::mem::take(&mut self.fired_charges);
        let radius = self.rules.attack().charge_radius;
        for charge in &fired {
            let [x, y, _] = charge.centre;
            for row in 0..crate::math::index::row(self.units.len()) {
                let raids = self.units.homes().get(row) == Some(&charge.beacon)
                    && self.units.kinds().get(row) == Some(&UnitKind::Raider.id())
                    && self
                        .units
                        .hit_points()
                        .get(row)
                        .is_some_and(|hp| hp.is_alive());
                let Some(holder) = raids.then(|| self.holder_of_unit_row(row)).flatten() else {
                    continue;
                };
                for [dx, dy] in disc(radius) {
                    let at = [x.saturating_add(dx), y.saturating_add(dy)];
                    self.learn_column(charge.seat, holder, at);
                }
            }
        }
        fired.clear();
        self.fired_charges = fired;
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
