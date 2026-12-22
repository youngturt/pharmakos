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
//!   report of its own, and frees the row of one that falls. What a seat was
//!   last told of its structures is therefore kept here, as a Push plays
//!   ([`LastTold`]). A standing structure and a standing Stake hold their
//!   footing whatever is dug under them (`pharmakos_sim::world::support`), so
//!   each is where it last reported from.
//! * A **Stake that has fallen** has no report, since the sim has freed its
//!   row: it is told at once, and what was homed to it with it. For one that
//!   fell while cut off that is one report too few, which `sense1b2-marks`
//!   gives it.

use std::collections::{BTreeMap, BTreeSet};

use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::reports::LastReport;
use pharmakos_sim::runner::MatchPhase;
use pharmakos_sim::sight::Target;
use pharmakos_sim::tables::{BeaconId, SeatId, StructureKind, UnitId};
use pharmakos_sim::world::World;

use crate::feed::Witnesses;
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

/// A structure of a seat's own as the seat was last told of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ToldStructure {
    /// Its raw id.
    pub(crate) id: u32,
    /// Whose it is, raw.
    pub(crate) seat: u8,
    /// What it is, raw.
    pub(crate) kind: u8,
    /// The Stake it is homed to.
    home: BeaconId,
    /// Where it stands.
    pub(crate) at: [Fx; 3],
    /// How it faces, in quarter turns, which only its seat's own commander
    /// writes, by hand.
    pub(crate) rotation: u8,
    /// The tick it was first there: 0 for one that stood as the Push opened.
    raised: u32,
}

impl ToldStructure {
    /// The tick of its last report, while it is out of touch: that of the Stake
    /// it is homed to, or the tick it was raised where that is later, as a
    /// unit made in the field and a Stake never joined report as of their
    /// making. `None` while that Stake is in touch, and once it has fallen.
    fn out(&self, world: &World) -> Option<u32> {
        beacon_out(world, self.home)
            .map(|reported| reported.max(self.raised))
            .filter(|reported| *reported < world.tick().raw())
    }

    /// Whether a sensor that tells its seat sees its place, as high as it
    /// stands. `false` for a kind this build does not name, which the
    /// view refuses by name.
    fn place_seen(&self, world: &World) -> bool {
        StructureKind::from_id(self.kind).is_some_and(|kind| {
            let top = pharmakos_sim::sight::structure_top(world.rules(), kind);
            world.told_by(SeatId::new(self.seat), Target { at: self.at, top })
        })
    }
}

/// What each seat was last told, in this Push, of its own structures, and which
/// of its lost units it was told of: derived from the world tick by tick, never
/// hashed and never saved, since a sealed save's Push is played again from its
/// first tick.
///
/// It holds what the sim does not keep. A structure's row is freed when it
/// falls, so one that fell where its seat was not told is remembered here
/// ([`LastTold::note_loss`]) until it is told: by its Stake reporting again, by the
/// Stake's own fall, by a sensor that sees the empty place, or by the next Lull,
/// after which the next Push opens a new record.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct LastTold {
    /// The standing structures of the seats, by table row.
    structures: Vec<Option<ToldStructure>>,
    /// The structures that fell out of touch and whose loss is untold, by raw
    /// id.
    fallen: BTreeMap<u32, ToldStructure>,
    /// The units that fell out of touch and whose loss their seat was told, a
    /// sensor that tells it having seen them fall, by raw id. The sim keeps the
    /// last report of each until the next Push opens.
    told_units: BTreeSet<u32>,
}

impl LastTold {
    /// A new record as a Push opens, where every seat still knows all its own.
    pub(crate) fn open(world: &World) -> LastTold {
        let mut told = LastTold::default();
        told.note_structures(world, 0);
        told
    }

    /// Bring the record up to the tick just run, once its events are read: they
    /// ask of the structures as the tick before left them. Allocates only when
    /// the structure table grows.
    pub(crate) fn note(&mut self, world: &World) {
        self.note_structures(world, world.tick().raw());
        self.fallen
            .retain(|_, held| held.out(world).is_some() && !held.place_seen(world));
    }

    fn note_structures(&mut self, world: &World, now: u32) {
        let structures = world.structures();
        self.structures.resize(structures.ids().len(), None);
        let rows = structures
            .ids()
            .iter()
            .zip(structures.seats())
            .zip(structures.kinds())
            .zip(structures.homes())
            .zip(structures.positions())
            .zip(structures.rotations())
            .zip(structures.frees())
            .zip(structures.hit_points());
        for (slot, (((((((id, seat), kind), home), at), rotation), free), hp)) in
            self.structures.iter_mut().zip(rows)
        {
            if *free || !hp.is_alive() || !SeatId::new(*seat).is_some() {
                *slot = None;
                continue;
            }
            match slot {
                Some(held) if held.id == *id => {
                    held.rotation = *rotation;
                    held.at = *at;
                }
                _ => {
                    *slot = Some(ToldStructure {
                        id: *id,
                        seat: *seat,
                        kind: *kind,
                        home: *home,
                        at: *at,
                        rotation: *rotation,
                        raised: now,
                    });
                }
            }
        }
    }

    /// Read `event`, one of the tick just run, stamped with who witnessed it and
    /// whether it is about a thing out of touch, for a unit's or a structure's
    /// fall there: a unit's its own seat witnessed is told, and a structure's
    /// it did not is kept, as the tick before left the structure.
    pub(crate) fn note_loss(
        &mut self,
        event: &Event,
        (witnesses, out_of_touch): (Witnesses, bool),
    ) {
        let (true, Some(seat), Some(subject)) = (out_of_touch, event.seat, event.subject) else {
            return;
        };
        let (id, seen) = (subject.index(), witnesses.contains(seat));
        match event.kind {
            EventKind::UnitDestroyed if seen => {
                self.told_units.insert(id);
            }
            EventKind::StructureDestroyed if !seen => {
                if let Some(held) = self.standing(id).copied() {
                    self.fallen.insert(id, held);
                }
            }
            _ => {}
        }
    }

    /// Whether the seat of the raw unit id `unit`, which fell out of touch in
    /// this Push, was told so.
    pub(crate) fn told_lost(&self, unit: u32) -> bool {
        self.told_units.contains(&unit)
    }

    /// How many of `seat`'s units have fallen out of touch without its being
    /// told.
    pub(crate) fn units_untold(&self, world: &World, seat: SeatId) -> usize {
        units_out_of(world, seat)
            .filter(|report| !stands(world, report) && !self.told_lost(report.unit))
            .count()
    }

    /// How many of `seat`'s own things have fallen out of touch without its
    /// being told, its units and its structures.
    pub(crate) fn untold_losses(&self, world: &World, seat: SeatId) -> usize {
        self.units_untold(world, seat)
            .saturating_add(self.fallen_of(world, seat).count())
    }

    /// The standing structure `id`, as its seat was last told of it.
    fn standing(&self, id: u32) -> Option<&ToldStructure> {
        match pharmakos_sim::ids::unpack(id) {
            Ok((row, _)) => self
                .structures
                .get(row.index())?
                .as_ref()
                .filter(|held| held.id == id),
            // No id of a row: it names no structure.
            Err(_) => None,
        }
    }

    /// The structure in `row`, as its seat was last told of it, and the tick of
    /// that report, while it stands out of touch.
    pub(crate) fn structure_out(&self, world: &World, row: usize) -> Option<(ToldStructure, u32)> {
        let held = (*self.structures.get(row)?)?;
        held.out(world).map(|reported| (held, reported))
    }

    /// Every structure of `seat`'s that fell out of touch and whose loss it was
    /// not told, with the tick of its last report, in ascending id.
    pub(crate) fn fallen_of(
        &self,
        world: &World,
        seat: SeatId,
    ) -> impl Iterator<Item = (ToldStructure, u32)> {
        self.fallen
            .values()
            .filter(move |held| held.seat == seat.raw())
            .filter_map(move |held| held.out(world).map(|reported| (*held, reported)))
    }

    /// Whether `asset` is out of touch, or fell so untold: what happens to it is
    /// then no news its seat has had. `false` for an asset with no report, and
    /// for a wreck, which is nobody's.
    ///
    /// A structure is asked of this record, which still holds one the tick just
    /// run destroyed.
    pub(crate) fn asset_out(&self, world: &World, asset: AssetId) -> bool {
        match asset.tag() {
            AssetId::TAG_UNIT => unit_out(world, UnitId::new(asset.index())).is_some(),
            AssetId::TAG_BEACON => beacon_out(world, BeaconId::new(asset.index())).is_some(),
            AssetId::TAG_STRUCTURE => {
                self.fallen.contains_key(&asset.index())
                    || self
                        .standing(asset.index())
                        .is_some_and(|held| held.out(world).is_some())
            }
            _ => false,
        }
    }
}

/// Whether the unit `report` is of is out of touch: it fell so, or it did not
/// report this tick.
fn is_out(world: &World, report: &LastReport) -> bool {
    report.lost || report.reported < world.tick().raw()
}

#[cfg(test)]
mod tests {
    use super::LastTold;
    use crate::feed::Witnesses;
    use crate::host::{Host, Settings};
    use pharmakos_sim::encoding::Enc;
    use pharmakos_sim::events::{Event, EventKind};
    use pharmakos_sim::knowledge::AssetId;
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::{PRIORITY_NORMAL, SeatId, StructureKind};
    use pharmakos_sim::world::World;

    fn world() -> World {
        let settings = Settings {
            segment_lengths_ms: vec![5_000],
            round_limit: 3,
            first_round: None,
        };
        let rules = include_str!("../../../rules/rules.v1.json");
        Host::open_from(rules, 7, 2, &settings, None)
            .expect("a match")
            .world()
            .clone()
    }

    fn tick(world: &mut World, told: &mut LastTold) {
        world.step(&mut Enc::default()).expect("a tick");
        told.note(world);
    }

    /// A structure raised at a Stake already out of touch is told of as of its
    /// raising, never as of a report from before it was there, as a unit made
    /// in the field is; and one that falls so is kept until its Stake's report,
    /// or its fall, tells it.
    #[test]
    fn a_structure_raised_out_of_touch_reports_as_of_its_raising() {
        let me = SeatId::new(0);
        let mut world = world();
        let core = *world.beacons().positions().first().expect("a core");
        let [x, y, _] = core.map(pharmakos_sim::math::fixed::Fx::floor_voxels);
        let far = if x < 200 { 70 } else { -70 };
        let at = world.standing_point([x + far, y, 0]);
        let post = world
            .place_beacon_directly(me, at, MandateKind::Build, PRIORITY_NORMAL)
            .expect("room for a Stake");
        let mut told = LastTold::open(&world);
        for _ in 0..10 {
            tick(&mut world, &mut told);
        }
        let cut = super::beacon_out(&world, post).expect("no cable joins it");
        let beside = world.standing_point([x + far, y + 5, 0]);
        let gun = world
            .raise_structure(me, post, StructureKind::Sentry, beside)
            .expect("room for a Sentry");
        let row = world.structures().row_of(gun).expect("it stands").index();
        let asset = AssetId::of_structure(gun).expect("an id");
        tick(&mut world, &mut told);
        let raised = world.tick().raw();
        assert_eq!(told.structure_out(&world, row), None, "raised this tick");
        tick(&mut world, &mut told);
        let (held, reported) = told.structure_out(&world, row).expect("out of touch");
        assert_eq!((held.id, reported), (gun.raw(), raised));
        assert!(reported > cut, "and never as of before it was there");
        assert!(told.asset_out(&world, asset));

        let destroyed = |kind: EventKind| Event {
            tick: world.tick(),
            seq: 0,
            kind,
            seat: Some(me),
            subject: Some(asset),
            at: None,
            value: 0,
        };
        let unseen = (Witnesses::NONE, true);
        told.note_loss(&destroyed(EventKind::AssetRepaired), unseen);
        let seen = Witnesses::NONE.with(me).expect("a seat");
        told.note_loss(&destroyed(EventKind::StructureDestroyed), (seen, true));
        assert_eq!(told.fallen_of(&world, me).count(), 0, "told, or no loss");
        told.note_loss(&destroyed(EventKind::StructureDestroyed), unseen);
        let fallen = |told: &LastTold, world: &World, seat: SeatId| -> Vec<(u32, u32)> {
            told.fallen_of(world, seat)
                .map(|(held, reported)| (held.id, reported))
                .collect()
        };
        assert_eq!(fallen(&told, &world, me), [(gun.raw(), raised)]);
        assert!(fallen(&told, &world, SeatId::new(1)).is_empty());
        assert!(told.asset_out(&world, asset));
        tick(&mut world, &mut told);
        assert_eq!(fallen(&told, &world, me).len(), 1, "still untold");
        let commander = world.commander_of(me).expect("a commander");
        assert!(world.place_unit_directly(commander, beside));
        tick(&mut world, &mut told);
        assert!(
            fallen(&told, &world, me).is_empty(),
            "the commander stands where it was, and sees it gone"
        );
    }
}
