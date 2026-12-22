// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a seat knows of its **own** things outside a Lull (M7's `sense2-push`;
//! `docs/design/sensing.md`, sections 3.2 and 7; decisions-log items 337 (2),
//! 351 (4), 359 (1) and 361 (5)).
//!
//! In a Lull a seat knows all its own. While a Push plays, and in its recap, it
//! knows how a thing of its own is only while that thing is **in touch**: a
//! unit at a Stake of a group that speaks for the seat, or a Stake of such a
//! group. Out of touch, the seat knows the thing's **last report**: that it
//! was there, where, and when. The sim keeps both
//! ([`pharmakos_sim::world::World::last_reports`],
//! [`pharmakos_sim::tables::BeaconTable::reported_at`]); this module is the one
//! place the gateway reads them, so the view, the feed, the briefing and the
//! beacon reads agree on which of a seat's things it is told of as they stand.
//!
//! A thing in touch reports on every tick of a Push, so it is in touch exactly
//! when its last report is this tick's. No tick runs in a recap, which reads
//! the Push's last one.
//!
//! * The seat's **commander** has no last report, and is always told as it
//!   stands (item 360 (4)).
//! * A **structure** is told of by the Stake it is homed to: the sim keeps no
//!   report of its own.
//! * A thing **with no report** is told as it stands: a Stake or a structure
//!   that has fallen, whose row the sim has freed. For a Stake that fell while
//!   cut off that is one report too few, which `sense1b2-marks` gives it.

use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::reports::LastReport;
use pharmakos_sim::runner::MatchPhase;
use pharmakos_sim::sight::Target;
use pharmakos_sim::tables::{BeaconId, SeatId, StructureId, UnitId};
use pharmakos_sim::world::World;

use crate::fog::{FogPolicy, Viewer};

/// Whether `viewer` is told its own things by their last reports in `phase`: a
/// seat, outside a Lull, whose fog is not lifted. In a Lull a seat knows all
/// its own (item 351 (4)), and a match with no fog, a seat that is out and a
/// match that has ended lift what a viewer is shown (`sensing.md`, section 7).
pub(crate) fn told_by_report(viewer: Viewer, phase: MatchPhase, fog: &FogPolicy) -> bool {
    match viewer {
        Viewer::Seat(seat) => !matches!(phase, MatchPhase::Lull) && !fog.unfogged(seat),
        Viewer::Spectator { .. } | Viewer::Admin => false,
    }
}

/// A unit's last report while it is out of touch, fallen there or standing;
/// `None` for one in touch, and for one with no report, a commander among them.
pub(crate) fn unit_out(world: &World, unit: UnitId) -> Option<&LastReport> {
    world
        .last_reports()
        .of(unit)
        .filter(|report| is_out(world, report))
}

/// Every last report of `seat`'s units out of touch, fallen there or standing,
/// in ascending unit id.
///
/// The two are never told apart: which of them has fallen is what the seat has
/// not heard.
pub(crate) fn units_out_of(world: &World, seat: SeatId) -> impl Iterator<Item = &LastReport> {
    world
        .last_reports()
        .rows()
        .iter()
        .filter(move |report| report.seat == seat.raw() && is_out(world, report))
}

/// Whether the unit `report` is of stands.
pub(crate) fn stands(world: &World, report: &LastReport) -> bool {
    let units = world.units();
    units.row_of(UnitId::new(report.unit)).is_ok_and(|row| {
        units
            .hit_points()
            .get(row.index())
            .is_some_and(|hp| hp.is_alive())
    })
}

/// The tick of the last report of the Stake in `row`, while it stands out of
/// touch; `None` for one in touch, and for a row that holds no standing Stake.
pub(crate) fn stake_out(world: &World, row: usize) -> Option<u32> {
    let beacons = world.beacons();
    if !beacons.stands(row) {
        return None;
    }
    beacons
        .reported_at()
        .get(row)
        .copied()
        .filter(|reported| *reported < world.tick().raw())
}

/// [`stake_out`], by the Stake's id; `None` for one the table no longer holds.
pub(crate) fn beacon_out(world: &World, beacon: BeaconId) -> Option<u32> {
    match world.beacons().row_of(beacon) {
        Ok(row) => stake_out(world, row.index()),
        // A Stake that has fallen: it has no report (the module docs).
        Err(_) => None,
    }
}

/// Whether `seat`'s own Stake `beacon` is told at its last report alone: it is
/// out of touch, and no sensor that tells the seat sees it.
pub(crate) fn beacon_untold(world: &World, seat: SeatId, beacon: BeaconId) -> bool {
    let beacons = world.beacons();
    let top = world.rules().beacon_row().heights.top;
    beacons.row_of(beacon).is_ok_and(|row| {
        stake_out(world, row.index()).is_some()
            && beacons
                .positions()
                .get(row.index())
                .is_some_and(|at| !world.told_by(seat, Target { at: *at, top }))
    })
}

/// The tick of the last report of the structure in `row`: that of the Stake it
/// is homed to, while the structure stands and that Stake is out of touch. A
/// fallen structure's row may be freed in the tick it falls or kept while its
/// kill is owed, so one that has fallen has no report either way.
pub(crate) fn structure_out(world: &World, row: usize) -> Option<u32> {
    let structures = world.structures();
    if !structures.hit_points().get(row)?.is_alive() {
        return None;
    }
    beacon_out(world, *structures.homes().get(row)?)
}

/// Whether `asset` is out of touch: what happens to it is then no news its
/// seat has had. `false` for an asset with no report, and for a wreck, which
/// is nobody's.
pub(crate) fn asset_out(world: &World, asset: AssetId) -> bool {
    match asset.tag() {
        AssetId::TAG_UNIT => unit_out(world, UnitId::new(asset.index())).is_some(),
        AssetId::TAG_BEACON => beacon_out(world, BeaconId::new(asset.index())).is_some(),
        AssetId::TAG_STRUCTURE => world
            .structures()
            .row_of(StructureId::new(asset.index()))
            .is_ok_and(|row| structure_out(world, row.index()).is_some()),
        _ => false,
    }
}

/// Whether the unit `report` is of is out of touch: it fell so, or it did not
/// report this tick.
fn is_out(world: &World, report: &LastReport) -> bool {
    report.lost || report.reported < world.tick().raw()
}
