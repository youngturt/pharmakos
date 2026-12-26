// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A seat's own score and rank outside a Lull, as it was last told them (M7's
//! `sense1c-reads`; decisions-log item 383 (14)).
//!
//! In a Lull the standing is the sim's audit of the world as it stands
//! ([`pharmakos_sim::audit`]). While a Push plays, and in its recap, that audit
//! would tell a seat of a loss, a hit or a kill before any machine brought word
//! of it. So the seat's line is worked out from what it was told:
//!
//! * its `$`, which is always as it stands;
//! * each of its own things at the worth it had when the seat was last told of
//!   it, until the seat is told of its loss;
//! * what it destroyed, but for the kills of this Push it was not told of.
//!
//! Its rank is that line's place among the other seats' as the Push opened, the
//! last the seat was told of them, and so is its band on the BMI's ladder
//! ([`ToldStanding::ladder`]). A seat that is out is on no standing, which
//! everybody is told as it happens.
//!
//! Derived from the world tick by tick, never hashed and never saved, as
//! [`LastTold`] is and for its reason.

use std::collections::BTreeMap;

use pharmakos_proto::said;
use pharmakos_sim::audit::{AuditLine, FinalAudit, final_audit, line_of};
use pharmakos_sim::knowledge::{AssetId, AssetKind};
use pharmakos_sim::math::quantity::Money;
use pharmakos_sim::tables::{BeaconId, SeatId, StructureId, UnitId};
use pharmakos_sim::world::{Valued, World};

use crate::error::Error;
use crate::held::Credits;
use crate::own::LastTold;

/// What one own thing was worth when its seat was last told of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Worth {
    seat: u8,
    value: Money,
}

/// The standings as each seat was last told them in this Push.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct ToldStanding {
    /// Every audited seat's line as the Push opened.
    opened: Vec<AuditLine>,
    /// Each own thing's worth as last told, by its kind's id and its own.
    worth: BTreeMap<(u8, u32), Worth>,
}

impl ToldStanding {
    /// A new record as a Push opens, where every seat still knows all its own
    /// and was just told its place.
    pub(crate) fn open(world: &World) -> ToldStanding {
        let mut told = ToldStanding {
            opened: final_audit(world).lines,
            worth: BTreeMap::new(),
        };
        world.for_each_value(|thing| told.keep(&thing));
        told
    }

    /// Keep what `thing` is worth now.
    fn keep(&mut self, thing: &Valued) {
        self.worth.insert(
            (thing.kind.id(), thing.id),
            Worth {
                seat: thing.seat.raw(),
                value: thing.value,
            },
        );
    }

    /// Bring the record up to the tick just run, after `last_told`: the worth
    /// of each thing its seat is told of as it stands, and of one just raised,
    /// is what it is now, and a thing whose loss is told is worth nothing. What
    /// is left of a structure is nobody's, and says nothing of its worth.
    pub(crate) fn note(&mut self, world: &World, last_told: &LastTold) {
        world.for_each_value(|thing| {
            let held = self.worth.contains_key(&(thing.kind.id(), thing.id));
            if thing.seat.is_some() && (!held || !is_untold(world, last_told, &thing)) {
                self.keep(&thing);
            }
        });
        self.worth.retain(|(kind, id), _| {
            stands(world, *kind, *id)
                || asset_of(*kind, *id).is_some_and(|asset| {
                    last_told.asset_out(world, asset) && last_told.loss_untold(asset)
                })
        });
    }

    /// `seat`'s line as it was last told it, `untold` being the credit of this
    /// Push it was not told of.
    fn line(
        &self,
        world: &World,
        last_told: &LastTold,
        seat: SeatId,
        untold: Credits,
    ) -> Result<AuditLine, Error> {
        let past = || Error::internal(said!("seat {}'s told score is past its type", seat.raw()));
        let now = line_of(world, seat);
        let mut held = world.treasury(seat).raw();
        for worth in self.worth.values() {
            if worth.seat == seat.raw() {
                held = held.checked_add(worth.value.raw()).ok_or_else(past)?;
            }
        }
        let destroyed = now
            .destroyed
            .raw()
            .checked_sub(untold.value)
            .ok_or_else(past)?;
        let fallen =
            u32::try_from(last_told.fallen_stakes_of(world, seat).count()).map_err(|_| past())?;
        Ok(AuditLine {
            seat,
            held: Money::new(held),
            destroyed: Money::new(destroyed),
            score: Money::new(held.checked_add(destroyed).ok_or_else(past)?),
            beacons_lost: now.beacons_lost.checked_sub(fallen).ok_or_else(past)?,
        })
    }

    /// The audit `seat` is told its place in: its own line as it was last told
    /// it ([`ToldStanding::line`]), and every other seat still audited as the
    /// Push opened.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a sum past its integer, and for a
    /// seat audited now that was not as the Push opened.
    pub(crate) fn audit(
        &self,
        world: &World,
        last_told: &LastTold,
        seat: SeatId,
        untold: Credits,
    ) -> Result<(AuditLine, FinalAudit), Error> {
        let own = self.line(world, last_told, seat, untold)?;
        let lines = final_audit(world)
            .lines
            .iter()
            .map(|now| self.told_of(now.seat, &own))
            .collect::<Result<Vec<AuditLine>, Error>>()?;
        let told = FinalAudit {
            lines,
            // Nobody wins a Push still playing, or its recap.
            winners: Vec::new(),
        };
        Ok((own, told))
    }

    /// Every seat's held value as `seat` was last told it, by seat index and
    /// `None` for a seat out of the match: the BMI's ladder, as
    /// [`crate::surface::held_values`] reads it off the world.
    ///
    /// # Errors
    ///
    /// As [`ToldStanding::audit`].
    pub(crate) fn ladder(
        &self,
        world: &World,
        last_told: &LastTold,
        seat: SeatId,
        untold: Credits,
    ) -> Result<Vec<(SeatId, Option<Money>)>, Error> {
        let own = self.line(world, last_told, seat, untold)?;
        crate::surface::held_values(world)
            .into_iter()
            .map(|(other, held)| match held {
                None => Ok((other, None)),
                Some(_) => Ok((other, Some(self.told_of(other, &own)?.held))),
            })
            .collect()
    }

    /// What the seat whose line is `own` was last told of `seat`'s: its own, or
    /// the other's as the Push opened.
    fn told_of(&self, seat: SeatId, own: &AuditLine) -> Result<AuditLine, Error> {
        if seat == own.seat {
            return Ok(*own);
        }
        self.opened
            .iter()
            .find(|line| line.seat == seat)
            .copied()
            .ok_or_else(|| {
                Error::internal(said!(
                    "seat {} is audited and was not as the Push opened",
                    seat.raw()
                ))
            })
    }
}

/// Whether `thing` is told at its last report alone: it is out of touch, and no
/// sensor that tells its seat sees it.
fn is_untold(world: &World, last_told: &LastTold, thing: &Valued) -> bool {
    let row = thing.row;
    let (out, at) = match thing.kind {
        AssetKind::Beacon => (
            crate::own::stake_out(world, row).is_some(),
            world.beacon_target(row),
        ),
        AssetKind::Structure => (
            last_told.structure_out(world, row).is_some(),
            world.structure_target(row),
        ),
        AssetKind::Unit | AssetKind::Commander => (
            crate::own::unit_out(world, UnitId::new(thing.id)).is_some(),
            world.unit_target(row),
        ),
        AssetKind::Wreck | AssetKind::Unknown => return false,
    };
    out && !at.is_some_and(|at| world.told_by(thing.seat, at))
}

/// Whether the thing `id` of the kind `kind` stands.
fn stands(world: &World, kind: u8, id: u32) -> bool {
    let (row, hit_points) = if kind == AssetKind::Beacon.id() {
        let row = world.beacons().row_of(BeaconId::new(id)).ok();
        (row, world.beacons().hit_points())
    } else if kind == AssetKind::Structure.id() {
        let row = world.structures().row_of(StructureId::new(id)).ok();
        (row, world.structures().hit_points())
    } else {
        let row = world.units().row_of(UnitId::new(id)).ok();
        (row, world.units().hit_points())
    };
    row.and_then(|row| hit_points.get(row.index()))
        .is_some_and(|hp| hp.is_alive())
}

/// The asset `id` of the kind `kind` is, or `None` for an id no asset has.
fn asset_of(kind: u8, id: u32) -> Option<AssetId> {
    if kind == AssetKind::Beacon.id() {
        AssetId::of_beacon(BeaconId::new(id)).ok()
    } else if kind == AssetKind::Structure.id() {
        AssetId::of_structure(StructureId::new(id)).ok()
    } else {
        AssetId::of_unit(UnitId::new(id)).ok()
    }
}
