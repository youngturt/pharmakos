// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What M7's sensing will cost, measured before any of its rules change
//! (`docs/design/sensing.md`, section 8; S4's lane `sight0`).
//!
//! Five questions, each answered on the sim's own code or the hosted gate's
//! own world, and each the source of a room or a bound the design sets:
//!
//! * **Lines to things** ([`Peak`]). Every decision tick of the gate's segment,
//!   the pairs that would ask for a line: every sensor and every enemy thing in
//!   its radius, which is what taking sightings asks; and every armed thing and
//!   every enemy its rule walks in its weapon's range, which is the most a
//!   choice of target asks in one tick. The largest set of each is timed, as it
//!   is met, twice over [`pharmakos_sim::sight::line::clear`]: on the ground as
//!   it stands, where a hidden line stops early, and over ground that hides
//!   nothing.
//! * **Lines to the ground** ([`Ground`]). A seat is told of ground too, so at
//!   each minute's end every sensor is swept: a line to every column in its
//!   radius, the still ones (Stakes, structures) apart from the units.
//! * **News of the ground** ([`News`]). Each seat's own ground, kept as the
//!   design keeps it: the generated map's heights until one of the seat's
//!   sensors has a clear line to a column of another height. How many clusters
//!   that tells the seats of, and how many lines it takes.
//! * **The seats' own grounds** ([`Kept`]). What the sim does for them
//!   ([`pharmakos_sim::ground`]): the finding of the columns that differ, timed
//!   on a copy of each tick that wrote ground; each seat's look, on a copy of
//!   each minute's last tick; the longest any cluster waited for its turn,
//!   beside the longest one can; and the most columns a unit and a cut-off group
//!   held, beside their rooms, with what the full ones could not keep.
//! * **Reports and their holders** ([`Holders`]). Every decision tick, what
//!   each unit away from its seat's Stakes has seen since it left, and what
//!   each Stake has seen or been told, as if no Stake were cabled to another:
//!   the split that holds the most rows. A thing in a sensor's radius counts
//!   as seen, and nothing is struck off. It leaves out what a unit is handed
//!   as it leaves and a trusted look kept beside a newer one, it is one
//!   segment and not a match of them, and few units are away at this load.
//!
//! **Patched walks** are beside the pathfinder's own figures
//! ([`crate::p3::patch_figures`], [`crate::p3::detour_figures`]).
//!
//! **These are sizing figures.** They certify nothing, no gate and no alarm
//! reads them, and they are run by hand (`tests/sensing.rs`).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use pharmakos_sim::math::fixed::{Fx, Sq};
use pharmakos_sim::pathing::surface::{Node, Surface};
use pharmakos_sim::sight::line::{End, clear};
use pharmakos_sim::sight::{Sensor, SensorKind};
use pharmakos_sim::tables::{BeaconId, StructureKind, UnitId, UnitKind};
use pharmakos_sim::world::World;

use crate::error::Error;
use crate::g3::layout::{GATE_SEATS, Quarters};
use crate::g3::segment::{GateLoad, open_gate};
use crate::g3::sight::{Asset, assets};
use crate::g3::stream::CRATERS_PER_SECOND;
use crate::hosted;
use crate::stats::{Summary, micros};

/// The eye height the lines are measured at, in voxels over the ground: one
/// that clears the lowest wall, as the design asks of a gun. A stand-in until
/// the rules carry a row a kind; the second timing does not depend on it.
const EYE: i32 = 3;

/// The height of the thing looked at, over the ground it stands on.
const TOP: i32 = 1;

/// How near, on the map, a unit stands to a Stake it has come to: the design's
/// picket ring of thirty voxels and the two short a picket may stop.
const COMES_TO: i16 = 32;

/// How many times each set of lines is timed, the fastest kept.
const RUNS: usize = 3;

/// The gate's ticks a minute, and a tick's length.
const TICKS_PER_MINUTE: u64 = 1_200;
const TICKS_PER_SECOND: u64 = 20;
const MS_PER_TICK: i32 = 50;

/// One set of lines, asked once each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Asked {
    /// Lines asked for.
    pub lines: u64,
    /// Of them, hidden by the ground.
    pub hidden: u64,
    /// Columns read on the ground as it stands.
    pub columns: u64,
    /// The time on the ground as it stands, fastest of [`RUNS`].
    pub ns: u128,
    /// Columns read when nothing hides a line.
    pub whole_columns: u64,
    /// The time when nothing hides a line.
    pub whole_ns: u128,
}

/// The decision tick that asked for the most lines of one kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Peak {
    /// The tick, counted from the segment's first.
    pub tick: u64,
    /// Its lines.
    pub asked: Asked,
    /// The lines of every decision tick together.
    pub all: u64,
}

/// Every column in the radius of some sensors, a line to each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Swept {
    /// The sensors.
    pub sensors: u64,
    /// The lines asked for.
    pub lines: u64,
    /// The time, fastest of [`RUNS`].
    pub ns: u128,
}

/// The ground in sight at one minute's end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ground {
    /// The minute, from 1.
    pub minute: u64,
    /// Stakes' spheres and structures.
    pub still: Swept,
    /// Units.
    pub units: Swept,
}

/// What the seats were told of the ground.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct News {
    /// Clusters told of after the segment's first second, one count a seat and
    /// decision tick: a mend each.
    pub clusters: u64,
    /// The most in one decision tick, all the seats together.
    pub most_clusters: u64,
    /// The most lines asked in one decision tick: a seat's sensors, each
    /// column in reach that stands otherwise than the seat believes, and no
    /// more for a column once one is clear.
    pub most_lines: u64,
    /// The most columns one seat was wrong about at the end.
    pub wrong_at_end: u64,
}

/// What the sim did for the seats' own grounds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kept {
    /// Finding the columns that differ, over the ticks that wrote ground.
    pub finding: Summary,
    /// Those ticks.
    pub finds: u64,
    /// One seat's look at the ground with every sensor of its, at the minutes'
    /// ends.
    pub look: Summary,
    /// The most ticks a cluster waited for its turn, those that wait still among
    /// them.
    pub longest_wait: u64,
    /// The most ticks one can: a seat told of every cluster at once.
    pub worst_wait: u64,
    /// The most clusters waiting for one seat.
    pub most_waiting: usize,
    /// The most columns one unit carried, and the room it has.
    pub one_unit: usize,
    /// `sensing.unit_ground_room`.
    pub unit_room: u32,
    /// The most columns one group cut off from its core kept.
    pub one_group: usize,
    /// `sensing.group_ground_room`.
    pub group_room: u32,
    /// Columns a full unit could not learn, over the segment.
    pub unlearnt: u64,
    /// Columns a full group let go, over the segment.
    pub dropped: u64,
}

/// The most rows held at one moment, as the module docs count them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Holders {
    /// The most one unit carried.
    pub one_unit: usize,
    /// The most every unit of one seat carried between them.
    pub seat_units: usize,
    /// The most units of one seat away from its Stakes at once.
    pub away: usize,
    /// The most one Stake held.
    pub one_stake: usize,
    /// The most every Stake of one seat held between them.
    pub seat_stakes: usize,
    /// The most different things one seat's holders held between them.
    pub seat_contacts: usize,
}

/// How far the ground has moved from the generated map's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Moved {
    /// Columns of another height.
    pub columns: usize,
    /// Clusters holding at least one.
    pub clusters: usize,
}

/// What the segment found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SensingReport {
    /// The map seed.
    pub seed: u64,
    /// The ticks played.
    pub ticks: u64,
    /// The decision ticks the holders were read on.
    pub samples: u64,
    /// Every sensor and every enemy thing in its radius.
    pub sightings: Peak,
    /// Every armed thing and every enemy its rule walks in its range.
    pub guns: Peak,
    /// Each minute's ground.
    pub ground: Vec<Ground>,
    /// What the seats were told of it.
    pub news: News,
    /// What the sim did for their grounds.
    pub kept: Kept,
    /// The most held.
    pub holders: Holders,
    /// The ground at the end.
    pub moved: Moved,
}

/// One end of a line at `at`, `over` voxels above where it stands.
fn end(at: [Fx; 3], over: i32) -> Result<End, Error> {
    let whole = |value: i32| i16::try_from(value).map_err(|_| Error::Overflow("a line's end"));
    Ok(End {
        x: whole(at[0].floor_voxels())?,
        y: whole(at[1].floor_voxels())?,
        height: whole(
            at[2]
                .floor_voxels()
                .checked_add(over)
                .ok_or(Error::Overflow("a line's height"))?,
        )?,
    })
}

/// The ground as it stands, for a walk over it. A line's two ends are on the
/// map, so every column between them is; one that is not is counted, and
/// [`Stands::done`] refuses the figure.
struct Stands<'a> {
    surface: &'a Surface,
    off_the_map: Cell<u64>,
}

impl<'a> Stands<'a> {
    fn new(world: &'a World) -> Stands<'a> {
        Stands {
            surface: world.ground().surface,
            off_the_map: Cell::new(0),
        }
    }

    /// The height a thing on `(x, y)` stands at.
    fn at(&self, x: i32, y: i32) -> i32 {
        if let Some(node) = self.surface.node_of(x, y) {
            self.surface.standing_z(node)
        } else {
            self.off_the_map.set(self.off_the_map.get() + 1);
            0
        }
    }

    /// Refuse a figure whose lines left the map.
    fn done(&self) -> Result<(), Error> {
        match self.off_the_map.get() {
            0 => Ok(()),
            columns => Err(Error::Drift(format!(
                "a line asked for {columns} columns off the map"
            ))),
        }
    }
}

/// The generated map's height at `node`, as the surface writes it.
fn generated_top(world: &World, node: Node) -> i32 {
    let (x, y) = world.ground().surface.coord_of(node);
    world.generated_surface().top(x, y).unwrap_or(-1)
}

/// Time `pairs` over `ground`, fastest of [`RUNS`].
fn timed(pairs: &[(End, End)], ground: &impl Fn(i32, i32) -> i32) -> Result<u128, Error> {
    let mut times: Vec<u128> = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let started = Instant::now();
        for (from, to) in pairs {
            std::hint::black_box(clear(ground, *from, *to));
        }
        times.push(started.elapsed().as_nanos());
    }
    times
        .into_iter()
        .min()
        .ok_or_else(|| Error::Empty("lines timed no times".to_owned()))
}

/// Ask `pairs` of `world`'s ground.
fn ask(world: &World, pairs: &[(End, End)]) -> Result<Asked, Error> {
    let ground = Stands::new(world);
    let stands = |x: i32, y: i32| ground.at(x, y);
    // The same read, and an answer that hides nothing.
    let nothing_hides =
        |x: i32, y: i32| std::hint::black_box(stands(x, y)).min(i32::from(i16::MIN));
    let read = Cell::new(0_u64);
    let (mut hidden, mut columns, mut whole_columns) = (0, 0, 0);
    for (from, to) in pairs {
        read.set(0);
        let seen = clear(
            |x, y| {
                read.set(read.get() + 1);
                stands(x, y)
            },
            *from,
            *to,
        );
        hidden += u64::from(!seen);
        columns += read.get();
        read.set(0);
        let open = clear(
            |x, y| {
                read.set(read.get() + 1);
                nothing_hides(x, y)
            },
            *from,
            *to,
        );
        if !open {
            return Err(Error::Drift("a line hidden by nothing".to_owned()));
        }
        whole_columns += read.get();
    }
    let asked = Asked {
        lines: count(pairs.len())?,
        hidden,
        columns,
        ns: timed(pairs, &stands)?,
        whole_columns,
        whole_ns: timed(pairs, &nothing_hides)?,
    };
    ground.done()?;
    Ok(asked)
}

/// A length as a `u64`.
fn count(value: usize) -> Result<u64, Error> {
    u64::try_from(value).map_err(|_| Error::Overflow("a count"))
}

/// The lines `world` would ask for now: the sightings', then the guns'.
fn pairs(world: &World) -> Result<[Vec<(End, End)>; 2], Error> {
    let things = assets(world);
    let mut sightings: Vec<(End, End)> = Vec::new();
    let mut at: usize = 0;
    while let Some((sensor, next)) = world.sensor_at(at) {
        at = next;
        for thing in things
            .iter()
            .filter(|thing| thing.seat != sensor.seat.raw())
        {
            if Sq::between(thing.at, sensor.centre) <= Sq::of_radius(sensor.radius) {
                sightings.push((end(sensor.centre, EYE)?, end(thing.at, TOP)?));
            }
        }
    }
    let mut guns: Vec<(End, End)> = Vec::new();
    for (gun, range) in things
        .iter()
        .filter_map(|gun| gun.range.map(|range| (gun, range)))
    {
        let reach = Sq::of_radius(Fx::from_voxels(range));
        for target in things.iter().filter(|target| target.askable_by(gun)) {
            if Sq::between(gun.at, target.at) <= reach {
                guns.push((end(gun.at, EYE)?, end(target.at, TOP)?));
            }
        }
    }
    Ok([sightings, guns])
}

impl Peak {
    /// Count `pairs`, asked on `tick`, and time them when they are the most.
    fn read(&mut self, world: &World, tick: u64, pairs: &[(End, End)]) -> Result<(), Error> {
        let lines = count(pairs.len())?;
        self.all += lines;
        if lines > self.asked.lines {
            self.tick = tick;
            self.asked = ask(world, pairs)?;
        }
        Ok(())
    }
}

/// The line from `sensor` to the ground of `(x, y)`, or `None` when it is out
/// of the sensor's radius or off the map.
fn ground_line(
    world: &World,
    sensor: &Sensor,
    x: i32,
    y: i32,
) -> Result<Option<(End, End)>, Error> {
    let surface = world.ground().surface;
    let Some(node) = surface.node_of(x, y) else {
        return Ok(None);
    };
    let whole = |value: i32| {
        i16::try_from(value)
            .map(Fx::from_voxels)
            .map_err(|_| Error::Overflow("a column's place"))
    };
    let place = [whole(x)?, whole(y)?, whole(surface.standing_z(node))?];
    if Sq::between(place, sensor.centre) > Sq::of_radius(sensor.radius) {
        return Ok(None);
    }
    Ok(Some((end(sensor.centre, EYE)?, end(place, 0)?)))
}

/// Sweep every sensor `still` or not.
fn sweep(world: &World, still: bool) -> Result<Swept, Error> {
    let mut lines: Vec<(End, End)> = Vec::new();
    let mut sensors: u64 = 0;
    for sensor in world.sight().sensors() {
        if matches!(sensor.kind, SensorKind::Unit(_)) == still {
            continue;
        }
        sensors += 1;
        let [x, y, _] = sensor.centre.map(Fx::floor_voxels);
        let reach = sensor.radius.floor_voxels();
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                lines.extend(ground_line(world, sensor, x + dx, y + dy)?);
            }
        }
    }
    let ground = Stands::new(world);
    let swept = Swept {
        sensors,
        lines: count(lines.len())?,
        ns: timed(&lines, &|x, y| ground.at(x, y))?,
    };
    ground.done()?;
    Ok(swept)
}

/// Each seat's own ground, followed over the segment.
#[derive(Debug)]
struct Grounds {
    seats: Vec<(u8, Vec<i32>)>,
    news: News,
}

impl Grounds {
    /// Every seat believing the generated map.
    fn new(world: &World) -> Result<Grounds, Error> {
        let generated: Vec<i32> = (0..world.ground().surface.node_count())
            .map(|node| generated_top(world, node))
            .collect();
        let seats = hosted::seat_ids(GATE_SEATS)?
            .into_iter()
            .map(|seat| (seat.raw(), generated.clone()))
            .collect();
        Ok(Grounds {
            seats,
            news: News::default(),
        })
    }

    /// Tell each seat what its sensors see of the ground now. The segment's
    /// first second, in which every seat first looks round what the layout
    /// built, is told and not counted.
    fn read(&mut self, world: &World, tick: u64) -> Result<(), Error> {
        let ground = world.ground();
        let surface = ground.surface;
        let stands = Stands::new(world);
        let sight = world.sight();
        let (mut mends, mut lines, mut most_wrong) = (0, 0, 0);
        for (seat, believed) in &mut self.seats {
            let mut told: BTreeSet<u16> = BTreeSet::new();
            let mut wrong = 0;
            for (node, height) in (0..surface.node_count()).zip(believed.iter_mut()) {
                if surface.top(node) == *height {
                    continue;
                }
                let (x, y) = surface.coord_of(node);
                let mut seen = false;
                let own = |sensor: &&Sensor| sensor.seat.raw() == *seat;
                for sensor in sight.sensors().iter().filter(own) {
                    if let Some((from, to)) = ground_line(world, sensor, x, y)? {
                        lines += 1;
                        seen = clear(|x, y| stands.at(x, y), from, to);
                    }
                    if seen {
                        break;
                    }
                }
                if seen {
                    *height = surface.top(node);
                    told.insert(ground.clusters.cluster_of(node));
                } else {
                    wrong += 1;
                }
            }
            mends += told.len() as u64;
            most_wrong = most_wrong.max(wrong);
        }
        self.news.wrong_at_end = most_wrong;
        if tick > TICKS_PER_SECOND {
            self.news.clusters += mends;
            self.news.most_clusters = self.news.most_clusters.max(mends);
            self.news.most_lines = self.news.most_lines.max(lines);
        }
        stands.done()
    }
}

/// The sim's own grounds, followed over the segment.
#[derive(Debug, Default)]
struct Watched {
    /// Each find of the columns that differ.
    finds: Vec<u128>,
    /// Each seat's look at each minute's end.
    looks: Vec<u128>,
    /// The tick each cluster that waits began to, by seat and cluster.
    since: BTreeMap<(u8, u32), u64>,
    longest_wait: u64,
    most_waiting: usize,
    one_unit: usize,
    one_group: usize,
}

impl Watched {
    /// Read `world` as `tick` left it.
    fn read(&mut self, world: &World, tick: u64) -> Result<(), Error> {
        if !world.voxels().settled().is_empty() {
            let mut copy = world.clone();
            let started = Instant::now();
            copy.compare_ground_directly();
            self.finds.push(started.elapsed().as_nanos());
        }
        let mut since = BTreeMap::new();
        for seat in hosted::seat_ids(GATE_SEATS)? {
            let ground = world
                .ground_of(seat)
                .ok_or_else(|| Error::Drift("a seat with no ground".to_owned()))?;
            let waiting = ground.waiting();
            self.most_waiting = self.most_waiting.max(waiting.len());
            for cluster in waiting {
                let key = (seat.raw(), *cluster);
                // One that was not waiting on the tick before began to on this.
                let from = match self.since.get(&key) {
                    Some(from) => *from,
                    None => tick,
                };
                since.insert(key, from);
            }
        }
        for from in self.since.values() {
            self.longest_wait = self.longest_wait.max(tick - from);
        }
        self.since = since;
        for unit in world.units().ids() {
            if let Some(list) = world.ground_carried_by(UnitId::new(*unit)) {
                self.one_unit = self.one_unit.max(list.columns().len());
            }
        }
        for stake in world.beacons().ids() {
            if let Some(list) = world.ground_kept_at(BeaconId::new(*stake)) {
                self.one_group = self.one_group.max(list.columns().len());
            }
        }
        Ok(())
    }

    /// Time each seat's look at `world`'s ground.
    fn look(&mut self, world: &World) -> Result<(), Error> {
        for seat in hosted::seat_ids(GATE_SEATS)? {
            let mut copy = world.clone();
            let started = Instant::now();
            copy.look_at_ground_directly(seat);
            self.looks.push(started.elapsed().as_nanos());
        }
        Ok(())
    }

    /// The figures, `world` being the segment's last.
    fn done(self, world: &World) -> Result<Kept, Error> {
        let sensing = world.rules().sensing();
        let turns = u64::from(world.grounds().grid().clusters()) * u64::from(GATE_SEATS);
        Ok(Kept {
            finds: count(self.finds.len())?,
            finding: Summary::of(self.finds)?,
            look: Summary::of(self.looks)?,
            longest_wait: self.longest_wait,
            worst_wait: turns.div_ceil(u64::from(sensing.ground_clusters_per_tick.get())),
            most_waiting: self.most_waiting,
            one_unit: self.one_unit,
            unit_room: sensing.unit_ground_room.get(),
            one_group: self.one_group,
            group_room: sensing.group_ground_room.get(),
            unlearnt: world.grounds().unlearnt(),
            dropped: world.grounds().dropped(),
        })
    }
}

/// What one holder holds: the things, by their place in [`assets`]' naming.
type Held = BTreeSet<(u8, u32)>;

/// Every holder of every seat, followed over the segment.
#[derive(Debug, Default)]
struct Books {
    /// Each unit away from its seat's Stakes, by id, with its seat.
    units: BTreeMap<u32, (u8, Held)>,
    /// Each Stake, by id, with its seat.
    stakes: BTreeMap<u32, (u8, Held)>,
    most: Holders,
}

/// Whether two places are within `reach` of each other on the map, whatever
/// their heights.
fn near(a: [Fx; 3], b: [Fx; 3], reach: i16) -> bool {
    let flat = |at: [Fx; 3]| [at[0], at[1], Fx::from_voxels(0)];
    Sq::between(flat(a), flat(b)) <= Sq::of_radius(Fx::from_voxels(reach))
}

impl Books {
    /// The enemy things of `seat`'s within `radius` of `at`.
    fn seen(things: &[Asset], seat: u8, at: [Fx; 3], radius: Fx) -> Held {
        let limit = Sq::of_radius(radius);
        things
            .iter()
            .filter(|thing| thing.seat != seat && Sq::between(thing.at, at) <= limit)
            .map(|thing| thing.name)
            .collect()
    }

    /// Add `news` to the book of Stake `stake`.
    fn tell(&mut self, stake: u32, seat: u8, news: Held) {
        self.stakes
            .entry(stake)
            .or_insert_with(|| (seat, Held::new()))
            .1
            .extend(news);
    }

    /// Read one decision tick of `world`.
    fn read(&mut self, world: &World) -> Result<(), Error> {
        let things = assets(world);
        let rules = world.rules();
        let beacons = world.beacons();
        let mut stakes: Vec<(u32, u8, [Fx; 3])> = Vec::new();
        for (((id, seat), at), hp) in beacons
            .ids()
            .iter()
            .zip(beacons.seats())
            .zip(beacons.positions())
            .zip(beacons.hit_points())
        {
            if hp.is_alive() {
                stakes.push((*id, *seat, *at));
            }
        }
        self.stakes
            .retain(|id, _| stakes.iter().any(|(stake, ..)| stake == id));
        for (id, seat, at) in &stakes {
            let radius = world.sphere_radius_of(BeaconId::new(*id));
            self.tell(*id, *seat, Self::seen(&things, *seat, *at, radius));
        }
        let structures = world.structures();
        for (((((seat, kind), at), hp), free), home) in structures
            .seats()
            .iter()
            .zip(structures.kinds())
            .zip(structures.positions())
            .zip(structures.hit_points())
            .zip(structures.frees())
            .zip(structures.homes())
        {
            let row = StructureKind::from_id(*kind).and_then(|kind| rules.structure(kind));
            if let Some(row) = row
                && !*free
                && hp.is_alive()
                && stakes.iter().any(|(stake, ..)| *stake == home.raw())
            {
                let radius = Fx::from_voxels(row.vision_radius_voxels);
                self.tell(home.raw(), *seat, Self::seen(&things, *seat, *at, radius));
            }
        }
        let units = world.units();
        let mut living: BTreeSet<u32> = BTreeSet::new();
        for ((((id, seat), kind), at), hp) in units
            .ids()
            .iter()
            .zip(units.seats())
            .zip(units.kinds())
            .zip(units.positions())
            .zip(units.hit_points())
        {
            if !hp.is_alive() {
                continue;
            }
            let kind = UnitKind::from_id(*kind)
                .ok_or_else(|| Error::Drift(format!("unit {id} is of no kind: {kind}")))?;
            living.insert(*id);
            let radius = Fx::from_voxels(rules.unit(kind).vision_radius_voxels);
            let news = Self::seen(&things, *seat, *at, radius);
            let come_to = stakes
                .iter()
                .find(|(_, owner, stake)| owner == seat && near(*stake, *at, COMES_TO));
            if let Some((stake, ..)) = come_to {
                self.tell(*stake, *seat, news);
                if let Some((_, carried)) = self.units.remove(id) {
                    self.tell(*stake, *seat, carried);
                }
            } else {
                self.units
                    .entry(*id)
                    .or_insert_with(|| (*seat, Held::new()))
                    .1
                    .extend(news);
            }
        }
        // A unit that fell told nobody.
        self.units.retain(|id, _| living.contains(id));
        self.count();
        Ok(())
    }

    /// Keep the most held, seat by seat.
    fn count(&mut self) {
        let mut seats: BTreeMap<u8, (Holders, Held)> = BTreeMap::new();
        for (seat, held) in self.units.values() {
            let (now, all) = seats.entry(*seat).or_default();
            now.one_unit = now.one_unit.max(held.len());
            now.seat_units += held.len();
            now.away += 1;
            all.extend(held);
        }
        for (seat, held) in self.stakes.values() {
            let (now, all) = seats.entry(*seat).or_default();
            now.one_stake = now.one_stake.max(held.len());
            now.seat_stakes += held.len();
            all.extend(held);
        }
        let most = &mut self.most;
        for (now, all) in seats.values() {
            most.one_unit = most.one_unit.max(now.one_unit);
            most.seat_units = most.seat_units.max(now.seat_units);
            most.away = most.away.max(now.away);
            most.one_stake = most.one_stake.max(now.one_stake);
            most.seat_stakes = most.seat_stakes.max(now.seat_stakes);
            most.seat_contacts = most.seat_contacts.max(all.len());
        }
    }
}

/// The columns and clusters whose height is not the generated map's.
fn moved(world: &World) -> Moved {
    let ground = world.ground();
    let mut clusters: BTreeSet<u16> = BTreeSet::new();
    let mut columns: usize = 0;
    for node in 0..ground.surface.node_count() {
        if generated_top(world, node) != ground.surface.top(node) {
            columns += 1;
            clusters.insert(ground.clusters.cluster_of(node));
        }
    }
    Moved {
        columns,
        clusters: clusters.len(),
    }
}

/// Play the gate's segment with raids, Sentries and every gun on algs, its
/// heaviest load, and read the lines, the holders and the ground.
///
/// # Errors
///
/// As [`open_gate`]; [`Error::Gateway`] for a refused tick; and
/// [`Error::Empty`] for a segment that asked for no line or held no row, which
/// would be a measurement of nothing.
pub fn measure(root: &Path, seed: u64, segment_ms: i32) -> Result<SensingReport, Error> {
    let gate = open_gate(
        root,
        seed,
        segment_ms,
        CRATERS_PER_SECOND,
        Quarters::FULL,
        GateLoad::RAIDS_SENTRIES_ALGS,
    )?;
    let mut surface = gate.surface;
    let mut stream = gate.stream;
    let cadence = hosted::world(&surface)?
        .rules()
        .decision_tick_ms()
        .checked_div(MS_PER_TICK)
        .and_then(|ticks| u64::try_from(ticks).ok())
        .filter(|ticks| *ticks > 0)
        .ok_or_else(|| Error::Rules("a decision shorter than a tick".to_owned()))?;
    let mut books = Books::default();
    let mut grounds = Grounds::new(hosted::world(&surface)?)?;
    let mut watched = Watched::default();
    let (mut sightings, mut guns) = (Peak::default(), Peak::default());
    let mut ground: Vec<Ground> = Vec::new();
    let (mut played, mut samples) = (0_u64, 0_u64);
    loop {
        {
            let host = surface
                .host_mut()
                .map_err(|error| Error::gateway("filing the crater stream", &error))?;
            stream.file(host, played)?;
        }
        let report = surface
            .step()
            .map_err(|error| Error::gateway("stepping a tick", &error))?;
        let Some(report) = report else { break };
        played += 1;
        let world = hosted::world(&surface)?;
        watched.read(world, played)?;
        if played.is_multiple_of(cadence) {
            books.read(world)?;
            grounds.read(world, played)?;
            let [looked, aimed] = pairs(world)?;
            sightings.read(world, played, &looked)?;
            guns.read(world, played, &aimed)?;
            samples += 1;
        }
        if played.is_multiple_of(TICKS_PER_MINUTE) || report.segment_ended {
            watched.look(world)?;
            ground.push(Ground {
                minute: played.div_ceil(TICKS_PER_MINUTE),
                still: sweep(world, true)?,
                units: sweep(world, false)?,
            });
        }
        if report.segment_ended {
            break;
        }
    }
    if books.most.seat_contacts == 0 || sightings.asked.lines == 0 {
        return Err(Error::Empty("the segment saw nothing".to_owned()));
    }
    Ok(SensingReport {
        seed,
        ticks: played,
        samples,
        sightings,
        guns,
        ground,
        news: grounds.news,
        kept: watched.done(hosted::world(&surface)?)?,
        holders: books.most,
        moved: moved(hosted::world(&surface)?),
    })
}

/// One set of lines in words.
fn asked_words(asked: &Asked) -> String {
    format!(
        "{} lines, {} hidden: {} columns in {}; nothing hiding, {} columns in {}",
        asked.lines,
        asked.hidden,
        asked.columns,
        micros(asked.ns),
        asked.whole_columns,
        micros(asked.whole_ns),
    )
}

/// The report in lines of text, for the person who ran it.
#[must_use]
pub fn report_lines(report: &SensingReport, os: &str) -> Vec<String> {
    let Holders {
        one_unit,
        seat_units,
        away,
        one_stake,
        seat_stakes,
        seat_contacts,
    } = report.holders;
    let mut text = vec![format!(
        "sensing, sizing figures that certify nothing: seed {:#018x} on {os}, {} ticks, {} \
         decision ticks read",
        report.seed, report.ticks, report.samples,
    )];
    for (what, peak) in [("sightings", &report.sightings), ("guns", &report.guns)] {
        text.push(format!(
            "{what}: {} lines over the segment, the most on tick {}, {}",
            peak.all,
            peak.tick,
            asked_words(&peak.asked),
        ));
    }
    for minute in &report.ground {
        let words = |swept: &Swept| {
            format!(
                "{} sensors, {} lines in {}",
                swept.sensors,
                swept.lines,
                micros(swept.ns)
            )
        };
        text.push(format!(
            "the ground swept, minute {}: still, {}; units, {}",
            minute.minute,
            words(&minute.still),
            words(&minute.units),
        ));
    }
    let News {
        clusters,
        most_clusters,
        most_lines,
        wrong_at_end,
    } = report.news;
    text.push(format!(
        "news of the ground after the first second: {clusters} clusters told, at most \
         {most_clusters} on one decision tick, over at most {most_lines} lines; a seat wrong \
         about at most {wrong_at_end} columns at the end",
    ));
    let kept = &report.kept;
    text.push(format!(
        "the seats' own grounds: the columns that differ found on {} ticks, p50 {}, p99 {}, at \
         most {}; one seat's look p50 {}, at most {}; at most {} clusters waiting for a seat, the \
         longest {} ticks where the worst is {}; one unit held at most {} columns of {}, one \
         cut-off group {} of {}; {} columns no full unit could learn, {} a full group let go",
        kept.finds,
        micros(kept.finding.p50_ns),
        micros(kept.finding.p99_ns),
        micros(kept.finding.max_ns),
        micros(kept.look.p50_ns),
        micros(kept.look.max_ns),
        kept.most_waiting,
        kept.longest_wait,
        kept.worst_wait,
        kept.one_unit,
        kept.unit_room,
        kept.one_group,
        kept.group_room,
        kept.unlearnt,
        kept.dropped,
    ));
    text.push(format!(
        "holders, the most at once: one unit {one_unit} rows, a seat's units {seat_units} over \
         at most {away} away; one Stake {one_stake}, a seat's Stakes {seat_stakes}; \
         {seat_contacts} different things a seat",
    ));
    text.push(format!(
        "ground no longer as generated: {} columns in {} clusters",
        report.moved.columns, report.moved.clusters,
    ));
    text
}
