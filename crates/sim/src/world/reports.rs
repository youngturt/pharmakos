// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pass that keeps each of a seat's own things' last report (M7's
//! `sense1b2`; `docs/design/sensing.md`, sections 3.2 and 7): its units'
//! ([`crate::reports`]) and its Stakes', standing
//! ([`crate::tables::BeaconTable::reported_at`]) and fallen
//! ([`crate::reports::FallenStakes`]).

use super::World;
use crate::math::fixed::Fx;
use crate::reports::{
    FallenRefused, FallenStake, FallenStakes, LastReport, LastReports, LoseRefused,
};
use crate::tables::{SeatId, UnitKind};

/// One unit row as the pass reads it.
struct Counted {
    unit: u32,
    seat: SeatId,
    kind: u8,
    at: [Fx; 3],
    alive: bool,
}

impl World {
    /// When each seat's units left, and their last reports (M7's `sense1b2`).
    #[must_use]
    pub const fn last_reports(&self) -> &LastReports {
        &self.last_reports
    }

    /// How many lost units' last reports the table refused for room since the
    /// world was built or last restored ([`LoseRefused::NoRoom`]). Diagnostic,
    /// never hashed, never snapshotted.
    #[must_use]
    pub const fn last_reports_refused(&self) -> u64 {
        self.last_reports_refused
    }

    /// The last reports of the Stakes that fell out of touch since the Push
    /// opened (M7's `sense1b2-marks`; item 362 (8)).
    #[must_use]
    pub const fn fallen_stakes(&self) -> &FallenStakes {
        &self.fallen_stakes
    }

    /// How many fallen Stakes' last reports the table refused for room since
    /// the world was built or last restored ([`FallenRefused`]). Diagnostic,
    /// never hashed, never snapshotted.
    #[must_use]
    pub const fn fallen_stakes_refused(&self) -> u64 {
        self.fallen_stakes_refused
    }

    /// The Stake in `row` as the pass finds it on the tick it fell: standing
    /// as the tick before ended, and no longer. `None` for every other row, one
    /// raised this tick among them, and for one its seat recycled, which
    /// reported as it went ([`World::recycle_beacon`]).
    fn fallen_now(&self, row: usize) -> Option<FallenStake> {
        let beacons = &self.beacons;
        if self.beacon_alive.get(row) != Some(&true) || beacons.hit_points().get(row)?.is_alive() {
            return None;
        }
        let reported = *beacons.reported_at().get(row)?;
        if reported >= self.tick.raw() {
            return None;
        }
        Some(FallenStake {
            beacon: *beacons.ids().get(row)?,
            seat: *beacons.seats().get(row)?,
            reported,
            at: *beacons.positions().get(row)?,
        })
    }

    /// Unit row `row` as the pass counts it: a seat's unit other than its
    /// commander, which has no last report. `None` for any other row.
    fn counted(&self, row: usize) -> Option<Counted> {
        let units = &self.units;
        let seat = SeatId::new(*units.seats().get(row)?);
        let kind = *units.kinds().get(row)?;
        if !seat.is_some() || kind == UnitKind::Commander.id() {
            return None;
        }
        Some(Counted {
            unit: *units.ids().get(row)?,
            seat,
            kind,
            at: *units.positions().get(row)?,
            alive: units.hit_points().get(row)?.is_alive(),
        })
    }

    /// Keep every own thing's last report, once a tick of a Push: this tick
    /// for each unit and each Stake in touch, and for the rest what it was.
    ///
    /// Run before the tick's fallen Stakes are settled and before the cable
    /// pass re-forms the groups, so what is in touch is read as this tick's
    /// sensors were ([`World::holder_at_walk`]): a unit or a Stake cut off as
    /// the tick ends told its seat this tick, and its last report is this
    /// tick's. A unit found fallen is told if it fell in touch, and its row
    /// goes; out of touch, its row stays, lost. A Stake found fallen out of
    /// touch keeps its last report ([`World::fallen_stakes`]).
    ///
    /// The last touches are kept with them ([`World::keep_last_touches`]).
    pub(super) fn keep_reports(&mut self) {
        let now = self.tick.raw();
        let mut reports = core::mem::take(&mut self.last_reports);
        for row in 0..crate::math::index::row(self.units.len()) {
            let Some(unit) = self.counted(row) else {
                continue;
            };
            let told = crate::sight::speaks_for(self.holder_of_unit_row(row), unit.seat);
            let held = reports
                .of(crate::tables::UnitId::new(unit.unit))
                .map(|report| report.lost);
            match (unit.alive, held) {
                (true, None) => reports.write(LastReport::now(&unit, now)),
                (true, Some(_)) if told => reports.write(LastReport::now(&unit, now)),
                (false, Some(false)) if told => {
                    reports.retain(|report| report.unit != unit.unit);
                }
                (false, Some(false)) => match reports.lose(unit.unit) {
                    Ok(()) => {}
                    Err(LoseRefused::NoRoom { .. }) => {
                        self.last_reports_refused = self.last_reports_refused.saturating_add(1);
                    }
                },
                // A unit out keeps what it had, and so does one already lost;
                // one that fell before it was ever counted has no report.
                (true, Some(_)) | (false, Some(true) | None) => {}
            }
        }
        self.last_reports = reports;
        for row in 0..crate::math::index::row(self.beacons.len()) {
            let told = self.beacons.seats().get(row).is_some_and(|seat| {
                crate::sight::speaks_for(self.holder_of_beacon_row(row), SeatId::new(*seat))
            });
            if let Some(fallen) = self.fallen_now(row) {
                if !told && let Err(FallenRefused { .. }) = self.fallen_stakes.keep(fallen) {
                    self.fallen_stakes_refused = self.fallen_stakes_refused.saturating_add(1);
                }
            } else if told
                && self.beacons.stands(row)
                && let Some(at) = self.beacons.reported_at_mut().get_mut(row)
            {
                *at = now;
            }
        }
        self.keep_last_touches();
    }

    /// A Push opens on `tick`: the Lull before it told every seat all its own
    /// (item 351 (4)), so each unit and each standing Stake reports as of now,
    /// and a unit or a Stake lost in the Push before is known lost and has no
    /// row. When a
    /// unit left stays as it was.
    pub(super) fn open_reports(&mut self, tick: u32) {
        let mut reports = core::mem::take(&mut self.last_reports);
        reports.retain(|report| {
            !report.lost
                && self
                    .units
                    .row_of(crate::tables::UnitId::new(report.unit))
                    .is_ok_and(|row| {
                        self.units
                            .hit_points()
                            .get(row.index())
                            .is_some_and(|hp| hp.is_alive())
                    })
        });
        for row in 0..crate::math::index::row(self.units.len()) {
            let Some(unit) = self.counted(row).filter(|unit| unit.alive) else {
                continue;
            };
            let now = LastReport::now(&unit, tick);
            let left = reports
                .of(crate::tables::UnitId::new(unit.unit))
                .map_or(now.left, |report| report.left);
            reports.write(LastReport { left, ..now });
        }
        self.last_reports = reports;
        self.fallen_stakes.retain(|_| false);
        for row in 0..crate::math::index::row(self.beacons.len()) {
            if self.beacons.stands(row)
                && let Some(at) = self.beacons.reported_at_mut().get_mut(row)
            {
                *at = tick;
            }
        }
    }

    /// `seat` is out of the match: its units were disbanded where they stood,
    /// which it knows, so none of them has a last report, nor has any Stake it
    /// lost.
    pub(super) fn forget_reports(&mut self, seat: SeatId) {
        self.last_reports.retain(|report| report.seat != seat.raw());
        self.fallen_stakes
            .retain(|fallen| fallen.seat != seat.raw());
    }
}

impl LastReport {
    /// `unit`'s report as it stands on `tick`.
    fn now(unit: &Counted, tick: u32) -> LastReport {
        LastReport {
            unit: unit.unit,
            seat: unit.seat.raw(),
            kind: unit.kind,
            left: tick,
            reported: tick,
            at: unit.at,
            lost: false,
        }
    }
}
