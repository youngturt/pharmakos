// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a playbook's descriptions are read by (M7's `sense1c-reads`;
//! [`crate::known`]): a seat's own knowledge in a Lull, and its commander's in a
//! Push.

use super::World;
use crate::ground::Column;
use crate::known::{Building, Known, Openness};
use crate::picture::{Holder, Look};
use crate::seams::Meter;
use crate::tables::{SeatId, StructureKind};
use crate::targeting::column_of;

/// The most buildings a holder can know of that are not its seat's own: one a
/// look its picture has room for, since it keeps a look at a building long gone
/// beside one at what stands in its row now, and one a ruin in sight.
pub(super) fn known_room_of(unit_ceiling: u32, beacon_limit: u32) -> usize {
    crate::math::index::row(
        super::sighting_room_of(unit_ceiling, beacon_limit).saturating_add(super::STRUCTURE_ROWS),
    )
}

impl World {
    /// The features each seat's commander holds to be open ([`crate::known`]).
    #[must_use]
    pub const fn heard(&self) -> &crate::known::Heard {
        &self.heard
    }

    /// What `seat` knows, as a planning read is answered: every vent and seam
    /// as the seat was last told, and every building its picture holds.
    ///
    /// A host's question between two ticks: it allocates.
    #[must_use]
    pub fn known_to(&self, seat: SeatId) -> Known {
        let mut known = Known::with_room(0);
        let open = self.open_to(seat, Holder::Seat(seat));
        self.fill_known(seat, Holder::Seat(seat), open, &mut known, &());
        known
    }

    /// How the column `(x, y)` lies as `seat` was last told: as the map was made
    /// where it was told nothing. `None` off the map, and for a column it holds
    /// to have no ground.
    #[must_use]
    pub fn column_told(&self, seat: SeatId, x: i32, y: i32) -> Option<Column> {
        self.column_known_to(seat, Holder::Seat(seat), [x, y])
    }

    /// How the column `(x, y)` lies as `eyes`, one of `seat`'s holders, knows it:
    /// a group cut off by its own word, a machine in the field by what it
    /// carries. `None` as [`World::column_told`].
    pub(crate) fn column_known_to(
        &self,
        seat: SeatId,
        eyes: Holder,
        [x, y]: [i32; 2],
    ) -> Option<Column> {
        let column = self.grounds.grid().column(x, y)?;
        let known = match eyes {
            Holder::Unit(row) => self.overlay_of(row)?.column(&self.grounds, column),
            Holder::Seat(_) | Holder::Group(_) => self.column_to_a_group(seat, eyes, column),
        };
        (known.footing >= 0).then_some(known)
    }

    /// Fill the world's own [`Known`] with what `seat`'s commander knows now,
    /// for the read that follows ([`World::ground_as_heard`]).
    pub(crate) fn recall(&mut self, seat: SeatId, meter: &dyn Meter) {
        let mut known = core::mem::replace(&mut self.known, Known::with_room(0));
        let eyes = self.commander_picture(seat);
        self.fill_known(seat, eyes, self.heard.of(seat), &mut known, meter);
        self.known = known;
    }

    /// `known` as `holder`, of `seat`, knows the buildings, and `open` the
    /// features. One unit to `meter` a look and a structure row read.
    ///
    /// Its picture holds every other seat's building it was told of. A report
    /// nobody vouches for informs and decides nothing, so an unconfirmed look
    /// counts only by the trusted one beside it. A ruin is nobody's and no
    /// picture keeps one: a ruin is known of while a sensor that tells the
    /// holder sees it.
    fn fill_known(
        &self,
        seat: SeatId,
        holder: Holder,
        open: Openness,
        known: &mut Known,
        meter: &dyn Meter,
    ) {
        known.seat = seat;
        known.open = open;
        known.buildings.clear();
        let generator = StructureKind::Generator.id();
        let mut read: usize = 0;
        self.for_each_look(holder, |look: Look| {
            read = read.saturating_add(1);
            if let Some(glimpse) = look.trusted()
                && look.is_of_what_stands()
                && look.owner != seat.raw()
            {
                known.buildings.push(Building {
                    column: column_of(glimpse.at),
                    generator: look.kind == crate::knowledge::AssetKind::Structure.id()
                        && look.blueprint == generator,
                });
            }
        });
        let structures = &self.structures;
        for (row, (((owner, hp), kind), at)) in structures
            .seats()
            .iter()
            .zip(structures.hit_points())
            .zip(structures.kinds())
            .zip(structures.positions())
            .enumerate()
        {
            read = read.saturating_add(1);
            if SeatId::new(*owner).is_some() || !hp.is_alive() {
                continue;
            }
            if let Some(target) = self.structure_target(row)
                && self.holder_sees_metered(holder, target, meter)
            {
                known.buildings.push(Building {
                    column: column_of(*at),
                    generator: *kind == generator,
                });
            }
        }
        meter.rows(read);
    }

    /// The features `holder`, of `seat`, holds to be open: those with a column
    /// it was last told lies open.
    fn open_to(&self, seat: SeatId, holder: Holder) -> Openness {
        let mut open = Openness::default();
        for (index, feature) in self.features.features().iter().enumerate() {
            let known = feature.footprint.iter().any(|at| {
                self.grounds
                    .grid()
                    .column(at.x, at.y)
                    .is_some_and(|column| self.column_to_a_group(seat, holder, column).open)
            });
            open.set(index, known);
        }
        open
    }

    /// As a Push opens each commander goes by what its seat knows.
    pub(super) fn commanders_hear_the_briefing(&mut self) {
        for seat in (0..=u8::MAX).take(self.heard.rows().len()).map(SeatId::new) {
            let open = self.open_to(seat, Holder::Seat(seat));
            self.heard.hear(seat, open);
        }
    }

    /// `seat`'s commander, about to decide, hears what the Stake it stands by
    /// knows: its seat's ground at one that speaks for the seat, its group's at
    /// one cut off. One in the field hears nothing.
    pub(super) fn commander_hears(&mut self, seat: SeatId) {
        let eyes = self.commander_picture(seat);
        if matches!(eyes, Holder::Unit(_)) {
            return;
        }
        let open = self.open_to(seat, eyes);
        self.heard.hear(seat, open);
    }

    /// `seat`'s commander looks at the vents and seams in its sight: one with
    /// an open column it sees is open, one whose every column it sees and
    /// finds covered is not, and of any other it holds what it held.
    pub(super) fn commander_looks_at_features(&mut self, seat: SeatId) {
        let sensor = self
            .commander_of(seat)
            .and_then(|commander| self.units.row_of(commander).ok())
            .and_then(|row| self.unit_sensor(row.index()));
        let Some(sensor) = sensor else {
            return;
        };
        let [cx, cy] = column_of(sensor.centre);
        let radius = sensor.radius.floor_voxels();
        let mut open = self.heard.of(seat);
        for (index, feature) in self.features.features().iter().enumerate() {
            let [min_x, min_y, max_x, max_y] = feature.bounds;
            let beside = |low: i32, high: i32, at: i32| {
                low.saturating_sub(radius) <= at && at <= high.saturating_add(radius)
            };
            if !beside(min_x, max_x, cx) || !beside(min_y, max_y, cy) {
                continue;
            }
            let mut whole = true;
            let mut lies_open = false;
            for at in &feature.footprint {
                if !sensor.sees_ground(&self.surface, at.x, at.y) {
                    whole = false;
                } else if self.true_column(seat, [at.x, at.y]).open {
                    lies_open = true;
                    break;
                }
            }
            if lies_open || whole {
                open.set(index, lies_open);
            }
        }
        self.heard.hear(seat, open);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::{AssetId, AssetKind};
    use crate::math::fixed::Fx;
    use crate::picture::Word;
    use crate::runner::MatchSettings;
    use crate::tables::StructureId;
    use crate::{RulesTable, WorldConfig};
    use std::path::Path;

    /// A picture full of looks at buildings, most of them long gone and their
    /// rows used again, fits the room a tick has for it.
    #[test]
    fn a_picture_full_of_buildings_long_gone_fits_the_room() {
        let rules = RulesTable::load(Path::new("../../rules/rules.v1.json"))
            .unwrap_or_else(|error| panic!("the rules: {error}"));
        let mut world = World::new(&WorldConfig {
            match_seed: 20,
            seats: 3,
            match_settings: MatchSettings {
                segment_lengths_ms: rules.segment_lengths_ms().to_vec(),
                round_limit: 4,
                first_round: None,
            },
            rules,
        })
        .unwrap_or_else(|error| panic!("a world: {error:?}"));
        let seat = SeatId::new(0);
        let holder = Holder::Seat(seat);
        let most = world.sightings.per_seat();
        for look in 0..most {
            // A row of the structure table, and how often it was used before.
            let (row, used) = (look % 128, look.div_euclid(128));
            let asset = AssetId::of_structure(StructureId::new((used << 12) | row))
                .unwrap_or_else(|error| panic!("an id: {error:?}"));
            world.tell(
                holder,
                Look {
                    asset: asset.raw(),
                    owner: 1,
                    kind: AssetKind::Structure.id(),
                    blueprint: StructureKind::Generator.id(),
                    at: [Fx::ZERO; 3],
                    seen: 0,
                    told: 0,
                    word: Word::Confirmed,
                },
            );
        }
        let mut known = core::mem::replace(&mut world.known, Known::with_room(0));
        let room = known.buildings.capacity();
        world.fill_known(seat, holder, Openness::default(), &mut known, &());
        let held = known.buildings.len();
        assert_eq!(held, crate::math::index::row(most), "each look is known");
        assert_eq!(known.buildings.capacity(), room, "and none grew it");
    }
}
