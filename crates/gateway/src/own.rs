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
//! [`pharmakos_sim::tables::BeaconTable::reported_at`], and
//! [`pharmakos_sim::world::World::fallen_stakes`] for a Stake that fell out of
//! touch); this module is the one place the gateway reads them, so the view,
//! the feed, the briefing and the beacon reads agree on which of a seat's
//! things it is told of as they stand.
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
//! * A **Stake that fell out of touch** keeps its last report, and is told as a
//!   standing one is (item 362 (8)), until its seat learns of the fall: by a
//!   sensor that tells it, which saw the fall or sees the empty place, or by the
//!   next Lull. What went with it is kept with it, and told with it: the
//!   structures the fall ruined, the walls and cables it had ordered, the
//!   cables that ended there, and its place in the lists of the seat's other
//!   Stakes: the protect lists that named it and the cables ordered to it.

use std::collections::{BTreeMap, BTreeSet};

use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::holdfast::Grade;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::reports::LastReport;
use pharmakos_sim::runner::MatchPhase;
use pharmakos_sim::sight::Target;
use pharmakos_sim::tables::{
    BeaconId, ColumnBox, NO_CABLE, NO_WALL, SeatId, StructureKind, TargetKind, UnitId,
};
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
    unit_stands(world, UnitId::new(report.unit))
}

/// Whether the unit `unit` stands.
pub(crate) fn unit_stands(world: &World, unit: UnitId) -> bool {
    let units = world.units();
    units.row_of(unit).is_ok_and(|row| {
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

/// A Stake of a seat's own as the seat was last told of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ToldStake {
    /// Its raw id.
    pub(crate) id: u32,
    /// Whose it is, raw.
    pub(crate) seat: u8,
    /// Its place in its seat's own names, `b_NN`.
    pub(crate) ordinal: u32,
    /// Where it stands.
    pub(crate) at: [Fx; 3],
    /// What its pressed record holds, which only its seat's own commander
    /// writes, by hand.
    pub(crate) pressed: Grade,
    /// Its sphere's radius in voxels when it was last told: a Spire finished or
    /// lost since is no news its seat has had.
    radius: i16,
}

impl ToldStake {
    /// Whether a sensor that tells its seat sees its place, as high as it
    /// stands.
    fn place_seen(&self, world: &World) -> bool {
        let top = world.rules().beacon_row().heights.top;
        world.told_by(SeatId::new(self.seat), Target { at: self.at, top })
    }

    /// Whether its sphere, as last told, holds `point`.
    fn covers(&self, point: [Fx; 3]) -> bool {
        Sq::between(self.at, point) <= Sq::of_radius(Fx::from_voxels(self.radius))
    }
}

/// A cable a Stake's Build targets order, as they write it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ToldLay {
    /// Its two Stakes, the near one first, as it was written.
    pub(crate) ends: [BeaconId; 2],
    /// Its place in the order its Stake's targets are read in.
    pub(crate) order: u32,
    /// Its rotation, in quarter turns.
    pub(crate) rotation: u8,
    /// Why it waits, by [`pharmakos_sim::mandate::TargetBlocked::id`], or 0.
    pub(crate) wait: u8,
}

/// One row of a list a Stake holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ordered {
    /// A Build target that is a wall: its order, its box of columns and its
    /// top.
    Wall(u32, ColumnBox, i16),
    /// A Build target that is a cable.
    Cable(ToldLay),
    /// Any other Build target, by its order: it holds its place in the list.
    Site(u32),
    /// A Stake on a Defend Stake's protect list.
    Protects(BeaconId),
}

impl Ordered {
    /// Its order among the Build targets, or `None` on a protect list, which
    /// is read as it stands.
    const fn order(&self) -> Option<u32> {
        match self {
            Ordered::Wall(order, ..) | Ordered::Site(order) => Some(*order),
            Ordered::Cable(lay) => Some(lay.order),
            Ordered::Protects(_) => None,
        }
    }

    /// Whether it names the Stake `beacon`, and so goes from its list when
    /// that Stake falls.
    fn names(&self, beacon: BeaconId) -> bool {
        match self {
            Ordered::Cable(lay) => lay.ends.contains(&beacon),
            Ordered::Protects(of) => *of == beacon,
            Ordered::Wall(..) | Ordered::Site(_) => false,
        }
    }
}

/// A row that went from a standing Stake's list with a Stake whose fall the
/// seat was not told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ToldRow {
    /// The Stake whose list it is on.
    by: BeaconId,
    /// How many rows of that list came before it as it went.
    place: usize,
    /// The row.
    row: Ordered,
}

/// A cable of a seat's that went from the world with a Stake whose fall the
/// seat was not told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ToldCable {
    /// Its two Stakes, the lower id first.
    pub(crate) ends: [BeaconId; 2],
    /// Whose it is, raw.
    seat: u8,
    /// The Stake it went with: one of its ends, or the one laying it.
    with: u32,
}

/// What each seat was last told, in this Push, of its own Stakes and
/// structures, and which of its lost units it was told of: derived from the
/// world tick by tick, never hashed and never saved, since a sealed save's Push
/// is played again from its first tick.
///
/// It holds what the sim does not keep. A structure's row is freed when it
/// falls, and a Stake's with everything the Stake had ordered, so what fell
/// where its seat was not told is remembered here ([`LastTold::note_loss`])
/// until it is told: by a sensor that sees the empty place, or by the next Lull,
/// after which the next Push opens a new record; and a structure also by its
/// Stake reporting again, or with its Stake's own fall.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct LastTold {
    /// The standing Stakes of the seats, by table row.
    stakes: Vec<Option<ToldStake>>,
    /// The Stakes that fell out of touch and whose loss is untold, by raw id.
    /// The sim keeps when each last reported.
    fallen_stakes: BTreeMap<u32, ToldStake>,
    /// The Build targets and the protect lists of the standing Stakes, each
    /// row with its Stake, in the tables' order.
    orders: Vec<(BeaconId, Ordered)>,
    /// The rows that went from a standing Stake's list with an untold fallen
    /// Stake they name, in the order they went.
    fallen_rows: Vec<ToldRow>,
    /// The walls the untold fallen Stakes had ordered, each with its Stake.
    fallen_walls: Vec<(ToldStake, ColumnBox, i16)>,
    /// The cables the world holds, each with its seat.
    cables: Vec<(u8, [BeaconId; 2])>,
    /// The cables that went with an untold fallen Stake.
    fallen_cables: Vec<ToldCable>,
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
        told.note_stakes(world);
        told.note_structures(world, 0);
        told
    }

    /// Bring the record up to the tick just run, once its events are read: they
    /// ask of the Stakes and structures as the tick before left them. Allocates
    /// only when a table it follows grows.
    pub(crate) fn note(&mut self, world: &World) {
        self.note_stakes(world);
        self.note_structures(world, world.tick().raw());
        self.fallen_stakes.retain(|_, held| !held.place_seen(world));
        // A structure goes with its Stake, so the Stakes are read first.
        let mut fallen = std::mem::take(&mut self.fallen);
        fallen.retain(|_, held| self.report_of(world, held).is_some() && !held.place_seen(world));
        self.fallen = fallen;
        let LastTold {
            fallen_stakes,
            fallen_walls,
            fallen_cables,
            ..
        } = self;
        fallen_walls.retain(|(held, ..)| fallen_stakes.contains_key(&held.id));
        fallen_cables.retain(|cable| fallen_stakes.contains_key(&cable.with));
        self.forget_told_rows();
    }

    /// Drop every kept row that names a Stake whose fall was told: the seat
    /// knows the row went with it. A row kept before it, and counted with it in
    /// its place, moves up.
    fn forget_told_rows(&mut self) {
        let mut at = 0_usize;
        while let Some(kept) = self.fallen_rows.get(at).copied() {
            let known = |beacon: BeaconId| self.known_stake(beacon).is_some();
            let stays = match kept.row {
                Ordered::Cable(lay) => lay.ends.into_iter().all(known),
                Ordered::Protects(of) => known(of),
                Ordered::Wall(..) | Ordered::Site(_) => false,
            };
            if stays {
                at = at.saturating_add(1);
                continue;
            }
            self.fallen_rows.remove(at);
            // Where the row would stand as each earlier one is put back.
            let mut place = kept.place;
            for earlier in self.fallen_rows.iter_mut().take(at).rev() {
                if !same_list(earlier, &kept) {
                    continue;
                }
                if earlier.place > place {
                    earlier.place = earlier.place.saturating_sub(1);
                } else {
                    place = place.saturating_add(1);
                }
            }
        }
    }

    /// The standing Stakes, and the walls and cables they order.
    fn note_stakes(&mut self, world: &World) {
        let beacons = world.beacons();
        self.stakes.resize(beacons.ids().len(), None);
        let rows = beacons
            .ids()
            .iter()
            .zip(beacons.seats())
            .zip(beacons.ordinals())
            .zip(beacons.positions());
        for ((row, slot), (((id, seat), ordinal), at)) in
            self.stakes.iter_mut().enumerate().zip(rows)
        {
            let beacon = BeaconId::new(*id);
            let (true, Some(pressed)) = (beacons.stands(row), world.pressed_grade(beacon)) else {
                *slot = None;
                continue;
            };
            let held = slot.filter(|held| held.id == *id);
            let mut now = ToldStake {
                id: *id,
                seat: *seat,
                ordinal: *ordinal,
                at: *at,
                pressed,
                radius: world.sphere_radius_voxels_of(beacon),
            };
            if let Some(held) = held
                && stake_out(world, row).is_some()
                && !now.place_seen(world)
            {
                now.radius = held.radius;
            }
            *slot = Some(now);
        }
        self.note_orders(world);
        self.cables.clear();
        self.cables.extend(
            world
                .cables()
                .rows()
                .iter()
                .map(|cable| (cable.seat, cable.ends)),
        );
    }

    /// The lists the standing Stakes hold. A kept row goes with the list it was
    /// on: when its Stake falls or changes its mandate, and, on a protect list,
    /// when its seat's commander writes the list anew, which replaces it whole.
    /// A Build list is also added to and taken from row by row, so one written
    /// anew is not told apart, and keeps the row until the fall is told.
    fn note_orders(&mut self, world: &World) {
        let (targets, defend, beacons) = (world.targets(), world.defend(), world.beacons());
        let orders = &self.orders;
        self.fallen_rows.retain(|kept| {
            let Ok(row) = beacons.row_of(kept.by) else {
                return false;
            };
            if !beacons.stands(row.index()) {
                return false;
            }
            if kept.row.order().is_some() {
                let build = pharmakos_sim::seams::MandateKind::Build.id();
                return beacons.mandates().get(row.index()) == Some(&build);
            }
            let held = orders.iter().filter_map(|(by, row)| match row {
                Ordered::Protects(of) if *by == kept.by => Some(*of),
                _ => None,
            });
            defend.row_of(kept.by).is_some() && defend.protected_by(kept.by).eq(held)
        });
        self.orders.clear();
        self.orders.extend(
            targets
                .beacons()
                .iter()
                .zip(targets.kinds())
                .zip(targets.areas())
                .zip(targets.wall_tops())
                .zip(targets.cable_ends())
                .zip(targets.orders())
                .zip(targets.rotations())
                .zip(targets.blocked())
                .filter(|(((((((_, kind), _), _), _), _), _), _)| **kind == TargetKind::Build.id())
                .map(
                    |(((((((beacon, _), area), top), ends), order), rotation), wait)| {
                        let row = if *ends != NO_CABLE {
                            Ordered::Cable(ToldLay {
                                ends: *ends,
                                order: *order,
                                rotation: *rotation,
                                wait: *wait,
                            })
                        } else if *top != NO_WALL {
                            Ordered::Wall(*order, *area, *top)
                        } else {
                            Ordered::Site(*order)
                        };
                        (*beacon, row)
                    },
                ),
        );
        self.orders.extend(
            defend
                .protected()
                .iter()
                .map(|(by, of)| (*by, Ordered::Protects(*of))),
        );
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
    /// whether it is about a thing out of touch, for the fall there of a unit, a
    /// structure or a Stake: a unit's its own seat witnessed is told, and a
    /// structure's or a Stake's it did not is kept, as the tick before left the
    /// thing. A ruin is nobody's, so the stamp of a structure its Stake's fall
    /// ruined says nothing of its seat: it is kept when that fall was, which
    /// the sim tells first. News brought of a loss tells it
    /// ([`EventKind::LossReported`]).
    pub(crate) fn note_loss(
        &mut self,
        world: &World,
        event: &Event,
        (witnesses, out_of_touch): (Witnesses, bool),
    ) {
        if event.kind == EventKind::StructureRuined {
            if let Some(held) = event
                .subject
                .and_then(|subject| self.ruined(world, subject.index()))
                && self.fallen_stakes.contains_key(&held.home.raw())
                && !witnesses.contains(SeatId::new(held.seat))
            {
                self.fallen.insert(held.id, held);
            }
            return;
        }
        let (Some(seat), Some(subject)) = (event.seat, event.subject) else {
            return;
        };
        let (id, seen) = (subject.index(), witnesses.contains(seat));
        if event.kind == EventKind::LossReported {
            self.tell_loss(subject);
            return;
        }
        if !out_of_touch {
            if event.kind == EventKind::BeaconDestroyed {
                self.strike_rows(BeaconId::new(id), false);
            }
            return;
        }
        match event.kind {
            EventKind::UnitDestroyed if seen => {
                self.told_units.insert(id);
            }
            EventKind::StructureDestroyed if !seen => {
                if let Some(held) = self.standing(id).copied() {
                    self.fallen.insert(id, held);
                }
            }
            EventKind::BeaconDestroyed => self.note_stake_loss(id, seen),
            _ => {}
        }
    }

    /// The structure `id`, ruined on the tick just run, as the tick before left
    /// it; and one raised on that very tick, which the record does not hold yet,
    /// as its ruin keeps it, its Stake's seat its own: the sim counted it among
    /// that seat's losses, as it counts every other.
    fn ruined(&self, world: &World, id: u32) -> Option<ToldStructure> {
        if let Some(held) = self.standing(id) {
            return Some(*held);
        }
        let structures = world.structures();
        let row = structures
            .row_of(pharmakos_sim::tables::StructureId::new(id))
            .ok()?
            .index();
        let home = *structures.homes().get(row)?;
        Some(ToldStructure {
            id,
            seat: self.fallen_stakes.get(&home.raw())?.seat,
            kind: *structures.kinds().get(row)?,
            home,
            at: *structures.positions().get(row)?,
            rotation: *structures.rotations().get(row)?,
            // It stood before the tick's end, which is as late as anything
            // that has not reported since can be told of.
            raised: world.tick().raw().saturating_sub(1),
        })
    }

    /// A machine brought word that `subject` fell: its seat knows.
    fn tell_loss(&mut self, subject: AssetId) {
        let id = subject.index();
        match subject.tag() {
            AssetId::TAG_UNIT => {
                self.told_units.insert(id);
            }
            AssetId::TAG_STRUCTURE => {
                self.fallen.remove(&id);
            }
            AssetId::TAG_BEACON => {
                self.fallen_stakes.remove(&id);
            }
            _ => {}
        }
    }

    /// Whether the seat of `subject`, which fell out of touch in this Push, has
    /// not been told so.
    pub(crate) fn loss_untold(&self, subject: AssetId) -> bool {
        match subject.tag() {
            AssetId::TAG_UNIT => !self.told_lost(subject.index()),
            AssetId::TAG_STRUCTURE => self.fallen.contains_key(&subject.index()),
            _ => self.fell_untold(subject),
        }
    }

    /// The Stake the structure `id` is homed to, as its seat was last told of it.
    pub(crate) fn home_of(&self, id: u32) -> Option<BeaconId> {
        self.standing(id)
            .or_else(|| self.fallen.get(&id))
            .map(|held| held.home)
    }

    /// The Stake `id` fell out of touch, `seen` by its seat or not: seen, it is
    /// told from here; unseen, it is kept with what went with it.
    fn note_stake_loss(&mut self, id: u32, seen: bool) {
        let slot = match pharmakos_sim::ids::unpack(id) {
            Ok((row, _)) => self.stakes.get_mut(row.index()),
            // No id of a row: it names no Stake.
            Err(_) => None,
        };
        let Some(held) = slot.and_then(|slot| slot.take_if(|held| held.id == id)) else {
            return;
        };
        if seen {
            self.strike_rows(BeaconId::new(id), false);
            return;
        }
        self.fallen_stakes.insert(id, held);
        let theirs = |beacon: &BeaconId| beacon.raw() == id;
        for (_, ordered) in self.orders.iter().filter(|(by, _)| theirs(by)) {
            if let Ordered::Wall(_, area, top) = ordered {
                self.fallen_walls.push((held, *area, *top));
            }
        }
        for (seat, ends) in &self.cables {
            let laying = self.orders.iter().any(|(by, ordered)| {
                matches!(ordered, Ordered::Cable(lay)
                    if theirs(by)
                        && pharmakos_sim::cable::ends_of(lay.ends[0], lay.ends[1]) == *ends)
            });
            if laying || ends.iter().any(theirs) {
                self.fallen_cables.push(ToldCable {
                    ends: *ends,
                    seat: *seat,
                    with: id,
                });
            }
        }
        self.strike_rows(BeaconId::new(id), true);
    }

    /// Take from the recorded lists every row that names the fallen Stake
    /// `beacon`, as the sim took it from the world's, and, for a fall its seat
    /// was not told (`keep`), keep it with its place.
    fn strike_rows(&mut self, beacon: BeaconId, keep: bool) {
        while let Some(at) = self.orders.iter().position(|(_, row)| row.names(beacon)) {
            let (by, row) = self.orders.remove(at);
            if !keep || by == beacon {
                continue;
            }
            let before = |(index, (of, other)): &(usize, &(BeaconId, Ordered))| {
                *of == by
                    && match (other.order(), row.order()) {
                        (Some(other), Some(order)) => (other, *index) < (order, at),
                        (None, None) => *index < at,
                        _ => false,
                    }
            };
            self.fallen_rows.push(ToldRow {
                by,
                place: self.orders.iter().enumerate().filter(before).count(),
                row,
            });
        }
    }

    /// The cables `beacon`'s Build targets ordered to a Stake whose fall its
    /// seat was not told, the last to go first, each with its place: put back
    /// in that order, each at its place, they make the list the seat was last
    /// told of.
    pub(crate) fn fallen_lays_of(
        &self,
        beacon: BeaconId,
    ) -> impl Iterator<Item = (usize, ToldLay)> {
        self.fallen_rows
            .iter()
            .rev()
            .filter_map(move |kept| match kept.row {
                Ordered::Cable(lay) if kept.by == beacon => Some((kept.place, lay)),
                _ => None,
            })
    }

    /// The Stakes on `beacon`'s protect list whose fall its seat was not told,
    /// as [`LastTold::fallen_lays_of`] gives the cables.
    pub(crate) fn fallen_protected_by(
        &self,
        beacon: BeaconId,
    ) -> impl Iterator<Item = (usize, BeaconId)> {
        self.fallen_rows
            .iter()
            .rev()
            .filter_map(move |kept| match kept.row {
                Ordered::Protects(of) if kept.by == beacon => Some((kept.place, of)),
                _ => None,
            })
    }

    /// The tick of the last report of `beacon`, while it is out of touch: it
    /// stands so, or it fell so and its seat was not told. `None` for one in
    /// touch, and for one whose fall was told.
    fn stake_report(&self, world: &World, beacon: BeaconId) -> Option<u32> {
        if let Ok(row) = world.beacons().row_of(beacon)
            && world.beacons().stands(row.index())
        {
            return stake_out(world, row.index());
        }
        // Until its fall is read the record still holds it standing.
        let known = self.fallen_stakes.contains_key(&beacon.raw())
            || self
                .stakes
                .iter()
                .flatten()
                .any(|held| held.id == beacon.raw());
        let fallen = world.fallen_stakes().of(beacon).filter(|_| known)?;
        Some(fallen.reported)
    }

    /// The tick of `held`'s last report, while it is out of touch: that of the
    /// Stake it is homed to, or the tick it was raised where that is later, as a
    /// unit made in the field and a Stake never joined report as of their
    /// making. `None` while that Stake is in touch, and once its fall is told.
    fn report_of(&self, world: &World, held: &ToldStructure) -> Option<u32> {
        self.stake_report(world, held.home)
            .map(|reported| reported.max(held.raised))
            .filter(|reported| *reported < world.tick().raw())
    }

    /// The standing Stake in `row`, as its seat was last told of it.
    pub(crate) fn stake(&self, row: usize) -> Option<&ToldStake> {
        self.stakes.get(row)?.as_ref()
    }

    /// Every Stake of `seat`'s that fell out of touch and whose loss it was not
    /// told, with the tick of its last report, in ascending id.
    pub(crate) fn fallen_stakes_of(
        &self,
        world: &World,
        seat: SeatId,
    ) -> impl Iterator<Item = (ToldStake, u32)> {
        self.fallen_stakes
            .values()
            .filter(move |held| held.seat == seat.raw())
            .filter_map(move |held| {
                let fallen = world.fallen_stakes().of(BeaconId::new(held.id))?;
                Some((*held, fallen.reported))
            })
    }

    /// Whether `stake` is a Stake that fell out of touch and whose loss its seat
    /// was not told.
    pub(crate) fn fell_untold(&self, stake: AssetId) -> bool {
        stake.tag() == AssetId::TAG_BEACON && self.fallen_stakes.contains_key(&stake.index())
    }

    /// Whether the sphere of one of `seat`'s own Stakes holds `point`, each as
    /// the seat was last told of it, a fallen one untold among them.
    pub(crate) fn covers(&self, world: &World, seat: SeatId, point: [Fx; 3]) -> bool {
        let standing = self
            .stakes
            .iter()
            .flatten()
            .filter(|held| held.seat == seat.raw());
        standing
            .copied()
            .chain(self.fallen_stakes_of(world, seat).map(|(held, _)| held))
            .any(|held| held.covers(point))
    }

    /// The boxes and tops of the walls `seat`'s untold fallen Stakes had
    /// ordered.
    pub(crate) fn fallen_walls_of(&self, seat: SeatId) -> impl Iterator<Item = (ColumnBox, i16)> {
        self.fallen_walls
            .iter()
            .filter(move |(held, ..)| held.seat == seat.raw())
            .map(|(_, area, top)| (*area, *top))
    }

    /// The cables of `seat`'s that went with an untold fallen Stake.
    pub(crate) fn fallen_cables_of(&self, seat: SeatId) -> impl Iterator<Item = &ToldCable> {
        self.fallen_cables
            .iter()
            .filter(move |cable| cable.seat == seat.raw())
    }

    /// The Stake `beacon`, standing or fallen untold, as its seat was last told
    /// of it.
    pub(crate) fn known_stake(&self, beacon: BeaconId) -> Option<&ToldStake> {
        self.fallen_stakes.get(&beacon.raw()).or_else(|| {
            self.stakes
                .iter()
                .flatten()
                .find(|held| held.id == beacon.raw())
        })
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
    /// being told, its units, its structures and its Stakes: each one the sim
    /// counted among the seat's losses.
    pub(crate) fn untold_losses(&self, world: &World, seat: SeatId) -> usize {
        self.units_untold(world, seat)
            .saturating_add(self.fallen_of(world, seat).count())
            .saturating_add(self.fallen_stakes_of(world, seat).count())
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
        self.report_of(world, &held)
            .map(|reported| (held, reported))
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
            .filter_map(move |held| {
                self.report_of(world, held)
                    .map(|reported| (*held, reported))
            })
    }

    /// Whether `asset` is out of touch, or fell so untold: what happens to it is
    /// then no news its seat has had. `false` for an asset with no report, and
    /// for a wreck, which is nobody's.
    ///
    /// A structure and a Stake are asked of this record, which still holds one
    /// the tick just run destroyed.
    pub(crate) fn asset_out(&self, world: &World, asset: AssetId) -> bool {
        match asset.tag() {
            AssetId::TAG_UNIT => unit_out(world, UnitId::new(asset.index())).is_some(),
            AssetId::TAG_BEACON => self
                .stake_report(world, BeaconId::new(asset.index()))
                .is_some(),
            AssetId::TAG_STRUCTURE => {
                self.fallen.contains_key(&asset.index())
                    || self
                        .standing(asset.index())
                        .is_some_and(|held| self.report_of(world, held).is_some())
            }
            _ => false,
        }
    }
}

/// Whether two kept rows are on one list of one Stake: its Build targets, or
/// its protect list.
fn same_list(one: &ToldRow, other: &ToldRow) -> bool {
    one.by == other.by && one.row.order().is_some() == other.row.order().is_some()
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
    use pharmakos_sim::math::quantity::Damage;
    use pharmakos_sim::runner::Runner;
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::{BeaconId, DefendSettings, PRIORITY_NORMAL, SeatId, StructureKind};
    use pharmakos_sim::world::{DamageOrder, DamageTarget, World};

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
        let stake = world.beacons().row_of(post).expect("it stands").index();
        let cut = super::stake_out(&world, stake).expect("no cable joins it");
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
            told_at: None,
            knower: None,
        };
        let unseen = (Witnesses::NONE, true);
        told.note_loss(&world, &destroyed(EventKind::AssetRepaired), unseen);
        let seen = Witnesses::NONE.with(me).expect("a seat");
        told.note_loss(
            &world,
            &destroyed(EventKind::StructureDestroyed),
            (seen, true),
        );
        assert_eq!(told.fallen_of(&world, me).count(), 0, "told, or no loss");
        told.note_loss(&world, &destroyed(EventKind::StructureDestroyed), unseen);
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

    /// A core that protects four cut-off Stakes, itself between them.
    fn protecting() -> (Runner, BeaconId, [BeaconId; 4]) {
        let me = SeatId::new(0);
        let mut world = world();
        let home = BeaconId::new(*world.beacons().ids().first().expect("a core"));
        let core = *world.beacons().positions().first().expect("a core");
        let [x, y, _] = core.map(pharmakos_sim::math::fixed::Fx::floor_voxels);
        let far = if x < 200 { 70 } else { -70 };
        let posts = [-45, -15, 15, 45].map(|aside| {
            let at = world.standing_point([x + far, y + aside, 0]);
            world
                .place_beacon_directly(me, at, MandateKind::Survey, PRIORITY_NORMAL)
                .expect("room for a Stake")
        });
        world.set_writ(home, MandateKind::Defend);
        let (before, after) = posts.split_at(2);
        let list = [before, &[home], after].concat();
        assert!(world.set_defend(home, DefendSettings::default(), &list));
        let mut runner = Runner::new(world).expect("a runner");
        runner.begin_push().expect("the Push begins");
        (runner, home, posts)
    }

    fn play(runner: &mut Runner, told: &mut LastTold) {
        runner.step().expect("the tick runs").expect("a Push");
        told.note(runner.world());
    }

    /// The protect list of `home` as its seat is told of it.
    fn told_list(world: &World, told: &LastTold, home: BeaconId) -> Vec<BeaconId> {
        let mut list: Vec<BeaconId> = world.defend().protected_by(home).collect();
        for (place, of) in told.fallen_protected_by(home) {
            list.insert(place, of);
        }
        list
    }

    /// `post` falls, its seat witnessing it or not.
    fn fell(runner: &mut Runner, told: &mut LastTold, post: BeaconId, witnesses: Witnesses) {
        let filed = runner.world_mut().request_damage(DamageOrder {
            target: DamageTarget::Beacon(post),
            amount: Damage::new(i64::from(i32::MAX)).expect("a positive amount"),
            by: SeatId::NEUTRAL,
            source: None,
        });
        assert!(filed.is_ok());
        runner.step().expect("the tick runs").expect("a Push");
        let world = runner.world();
        let on = |(_, of): &(BeaconId, BeaconId)| *of == post;
        assert!(!world.defend().protected().iter().any(on), "it fell");
        let event = Event {
            tick: world.tick(),
            seq: 0,
            kind: EventKind::BeaconDestroyed,
            seat: Some(SeatId::new(0)),
            subject: AssetId::of_beacon(post).ok(),
            at: None,
            value: 0,
            told_at: None,
            knower: None,
        };
        told.note_loss(world, &event, (witnesses, true));
        told.note(world);
    }

    /// Whichever order Stakes on a list fall in, and whichever fall is told
    /// first, by the commander standing where it stood, the list reads as it
    /// did but for the ones told.
    #[test]
    fn a_list_keeps_its_order_while_its_fallen_are_told_one_by_one() {
        // Three of the four fall in each order.
        type Order = fn([BeaconId; 4]) -> [BeaconId; 3];
        let orders: [Order; 4] = [
            |[a, b, _, d]| [a, b, d],
            |[a, b, _, d]| [d, b, a],
            |[a, b, _, d]| [b, d, a],
            |[a, b, _, d]| [d, a, b],
        ];
        for order in orders {
            for seen in [0, 1, 2] {
                let (mut runner, home, posts) = protecting();
                let falls = order(posts);
                let mut told = LastTold::open(runner.world());
                play(&mut runner, &mut told);
                let whole = told_list(runner.world(), &told, home);
                assert_eq!(whole.len(), 5);
                let sight = *falls.get(seen).expect("one of the three");
                let beacons = runner.world().beacons();
                let row = beacons.row_of(sight).expect("it stands").index();
                let place = *beacons.positions().get(row).expect("its place");
                for fall in falls {
                    fell(&mut runner, &mut told, fall, Witnesses::NONE);
                    assert_eq!(told_list(runner.world(), &told, home), whole, "{falls:?}");
                }
                let commander = runner
                    .world()
                    .commander_of(SeatId::new(0))
                    .expect("a commander");
                assert!(runner.world_mut().place_unit_directly(commander, place));
                play(&mut runner, &mut told);
                let left: Vec<BeaconId> = whole.into_iter().filter(|of| *of != sight).collect();
                assert_eq!(
                    told_list(runner.world(), &told, home),
                    left,
                    "{falls:?}, {seen}"
                );
            }
        }
    }

    /// A fall its seat saw leaves the list at once; and a protect list the
    /// commander writes anew, which replaces it whole, holds what it wrote.
    #[test]
    fn a_list_drops_a_fall_its_seat_saw_and_one_written_anew_keeps_none() {
        let (mut runner, home, [a, b, c, d]) = protecting();
        let mut told = LastTold::open(runner.world());
        play(&mut runner, &mut told);
        let me = Witnesses::NONE.with(SeatId::new(0)).expect("a seat");
        fell(&mut runner, &mut told, a, me);
        assert_eq!(told_list(runner.world(), &told, home), [b, home, c, d]);
        fell(&mut runner, &mut told, c, Witnesses::NONE);
        assert_eq!(told_list(runner.world(), &told, home), [b, home, c, d]);
        let (world, settings) = (runner.world_mut(), DefendSettings::default());
        assert!(world.set_defend(home, settings, &[d, b]));
        play(&mut runner, &mut told);
        assert_eq!(told_list(runner.world(), &told, home), [d, b]);
        fell(&mut runner, &mut told, d, Witnesses::NONE);
        assert_eq!(told_list(runner.world(), &told, home), [d, b]);
        runner.world_mut().set_writ(home, MandateKind::Build);
        play(&mut runner, &mut told);
        assert_eq!(
            told_list(runner.world(), &told, home),
            [],
            "its list went with it"
        );
    }
}
