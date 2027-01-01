// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A scout goes to look where guns were heard (M8's `ears2`;
//! `docs/design/sensing.md`, section 3.6).
//!
//! A Survey scout reads what it knows was heard ([`World::heard_by`]): its Stake's
//! group's hearings while it stands at one, and its own once it is out.
//!
//! * **A tight patch is a place to go** ([`next_look`]): one of at most
//!   `sensing.ear_tight_squares` squares, the freshest first and then the soonest
//!   walk. It is taken before a scan and after a sighting that needs a second look.
//! * **A broad patch sends nobody.** It says which of the cells due a scan are scanned
//!   first ([`loud_ground`]).
//!
//! # What keeps a scout from going back and forth
//!
//! A scout on its way goes on. A square is done with once a scout has seen its middle
//! ([`look_about`]), whatever fires there after, until there is a new noise, which is
//! once a minute at most. A scout on its way that finds a gun over the route it holds,
//! or no way on, is done with the whole patch ([`give_up`]), as with a cell it cannot
//! scan ([`super::looked_from_afar`]).
//!
//! # What it costs
//!
//! The walk to a place and home again is priced only when a scout chooses one, and the
//! scouts of the match take turns at that ([`World::deal_walks`]): as many as it takes to
//! tell the soonest of several places ([`WORK_A_TURN`]), one for the way home from it, and
//! one for the way there. So a turn costs that work and the one walk begun before it was
//! done at the most. The way home is asked before the last turn, so where home, the ground
//! or a gun that may reach it is another by then, it is asked once more ([`WayHome`]); if
//! that comes to nothing too, the square is refused. A walk itself is priced whole: to give
//! one up part-way would refuse places a scout can walk to, and to go on with it in a later
//! turn would mean keeping the route so far in every save, as a route is straightened over
//! its whole length.
//!
//! A square with no clear way there and home is refused, and is not asked again while the
//! scout knows of the same guns and the same ground and stands in the same square
//! ([`Search`]). After that it may be, but only once the scout has asked for all it never
//! asked for, and the one refused longest ago first. What the others of a group are about,
//! and what they leave one that is out to nothing, is gathered once a decision
//! ([`GroupScratch`]).
//!
//! # What keeps it no worse a scout
//!
//! With nothing heard, nothing here answers anything. One scout goes to a patch for
//! the whole group, and one of a Stake's while that Stake has ground never explored.
//! Where that one is all the Stake has, it scans a cell of that ground between one
//! patch and the next.
//! None goes to guns heard while it was being hit itself, by a way there or home that
//! passes a gun it knows of, where it could not be home before the Lull, or where the
//! group's own raid fights or is on its way to ([`raid_ways`]).

use super::{
    Known, REPRICE_DECISIONS, armed_reach, bound_ticks, goes_out, has_cell, threatened, ticks_left,
};
use crate::air::{Patch, Square};
use crate::attack::Party;
use crate::ears::{Heard, ROUND_TICKS, Search, WayHome, Weighing};
use crate::math::fixed::{Fx, Sq};
use crate::pathing::Speed;
use crate::pathing::estimate::{ServedWalk, WalkError, ticks_of, walk_that_meets};
use crate::picture::Holder;
use crate::reserved::Reserved;
use crate::sight::Sensor;
use crate::tables::{ColumnBox, NEVER_ATTACKED, SeatId, UnitKind};
use crate::targeting::column_of;
use crate::world::World;

/// One scout as a decision finds it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Scout {
    pub(super) seat: SeatId,
    pub(super) party: Party,
    /// Its unit row.
    pub(super) row: usize,
    /// Where it stands.
    pub(super) here: [Fx; 3],
    /// Where it was sent.
    pub(super) to: [Fx; 3],
}

/// A gun, and how far it reaches.
pub(crate) type Gun = ([Fx; 3], Sq);

/// The middle column of `square`, where `seat` takes a machine on it to stand
/// ([`World::told_point`]): a scout goes by the ground its seat was told of, so what was
/// dug where nobody of its seat saw changes nothing it does.
fn middle_of(world: &World, seat: SeatId, square: Square) -> [Fx; 3] {
    let (x, y) = world.rules().squares().middle(square);
    world.told_point(seat, [x, y])
}

/// Each Survey scout has looked at each square it stands in the middle of, or whose
/// middle it sees. What it sees it sees of the true ground, with its own eyes.
pub(crate) fn look_about<M: crate::seams::Meter + ?Sized>(world: &mut World, meter: &M) {
    // What each group's and seat's hearings have left to look at, read once: most scouts
    // stand at a Stake, and one list is kept for all that do.
    let mut group = world.take_group_scratch();
    for row in 0..crate::math::index::row(world.units().len()) {
        let Some((sensor, _)) = world.survey_scout_sensor(row) else {
            continue;
        };
        if !super::seat_alive(world, sensor.seat) {
            continue;
        }
        let Some(holder) = world.holder_of_unit_row(row) else {
            continue;
        };
        let known = group.unlooked.iter().position(|(of, _)| *of == holder);
        let open = if let Some((_, open)) = known.and_then(|at| group.unlooked.get(at)) {
            *open
        } else {
            let rows = world.heard_by(holder);
            meter.rows(rows.len());
            rows.iter()
                .fold(Patch::EMPTY, |open, heard| open.joined(heard.unlooked()))
        };
        meter.rows(1);
        let seen = seen_of(world, &sensor, open);
        if !seen.is_empty() {
            world.looked_at(holder, seen);
        }
        let left = open.less(seen);
        match known.and_then(|at| group.unlooked.get_mut(at)) {
            Some((_, open)) => *open = left,
            None if !matches!(holder, Holder::Unit(_)) => group.unlooked.push((holder, left)),
            None => {}
        }
    }
    group.unlooked.clear();
    world.put_group_scratch(group);
}

/// The squares of `open` that `sensor` stands in the middle of, or whose middle it sees.
pub(crate) fn seen_of(world: &World, sensor: &Sensor, open: Patch) -> Patch {
    // Most squares are far past anything it sees, and there may be many scouts: those
    // are left out by their columns alone, before the ground there is read.
    let reach = world.arrive_radius();
    let far = sensor.radius.max(reach).floor_voxels().saturating_add(2);
    let [hx, hy] = column_of(sensor.centre);
    let grid = world.rules().squares();
    let near = open.squares().filter(|square| {
        let (x, y) = grid.middle(*square);
        x.abs_diff(hx).max(y.abs_diff(hy)) <= far.unsigned_abs()
    });
    let [_, _, z] = sensor.centre;
    let seen = near.filter(|square| {
        let (x, y) = grid.middle(*square);
        let [px, py, _] = world.standing_point([x, y, 0]);
        crate::programs::within(sensor.centre, [px, py, z], reach)
            || sensor.sees_ground(world.land().heights, x, y)
    });
    seen.fold(Patch::EMPTY, |seen, square| {
        seen.joined(Patch::only(square))
    })
}

/// The scout in unit row `row` found that it cannot go on to where `noise` came from:
/// it has looked at that patch as far as it can.
pub(super) fn give_up(world: &mut World, row: usize, noise: u32) {
    if let Some(holder) = world.holder_of_unit_row(row)
        && let Some(patch) = world.heard_of(holder, noise).map(|heard| heard.patch)
    {
        world.looked_at(holder, patch);
        let mut group = world.take_group_scratch();
        let party = world.party_of(row);
        if group.of.is_some() && group.of == party.and_then(|party| world.picture_of_party(party)) {
            group.learn(world.heard_by(holder));
        }
        world.put_group_scratch(group);
    }
}

/// Whether `carried`, which a scout knows, says of a square that it was looked at where
/// the group whose picture is `picture` does not know it. Of another group's hearings,
/// only what the scout would be handed as it leaves.
pub(super) fn carries_looks<M: crate::seams::Meter + ?Sized>(
    world: &World,
    carried: Holder,
    picture: Holder,
    meter: &M,
) -> bool {
    let rows = world.heard_by(carried);
    meter.rows(rows.len());
    // Gunfire and voices have a room each, and one never makes way for the other.
    let guns = crate::math::index::row(world.rules().sensing().unit_ear_room.get());
    let voices = crate::math::index::row(world.rules().radio().unit_room.get());
    rows.iter()
        .filter(|heard| !heard.looked.is_empty())
        .any(|heard| {
            let news = match world.heard_of(picture, heard.noise) {
                Some(known) => !heard.looked.crossed(known.unlooked()).is_empty(),
                None => true,
            };
            let room = if heard.is_a_voice() { voices } else { guns };
            news && rows
                .iter()
                .filter(|other| other.family() == heard.family() && other.rank() > heard.rank())
                .count()
                < room
        })
}

/// What a scout does about where guns were heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Look {
    /// It goes there, for this noise.
    Go(u32, [Fx; 3]),
    /// It is out to this noise still, and waits where it stands for its turn to ask the
    /// way on ([`World::deal_walks`]).
    Hold(u32),
    /// It waits likewise, but where it stands it may not stay: it does what it would with
    /// nothing heard.
    Wait(u32),
}

impl Look {
    /// The noise it is out to.
    pub(super) const fn noise(self) -> u32 {
        match self {
            Look::Go(noise, _) | Look::Hold(noise) | Look::Wait(noise) => noise,
        }
    }
}

/// Where `scout` goes to look, and the noise it goes for: on to the square it is on its
/// way to for `claim`, the noise it went for; then to the rest of that patch; then to
/// the freshest tight patch open to it. `None` where there is none, or none yet.
///
/// On its way it is held to the route it has, and no walk is priced. For a new square
/// one way home and one there are, in turns of the scout's ([`World::deal_walks`]). What it is
/// refused it remembers ([`crate::ears::Refusals`]), and it lets a noise go once it was
/// refused every square of it that is open.
pub(super) fn next_look<M: crate::seams::Meter + ?Sized>(
    world: &mut World,
    scout: Scout,
    claim: Option<u32>,
    threats: &[Gun],
    meter: &M,
) -> Option<Look> {
    if !goes_out(world, scout.row) {
        return None;
    }
    let is_its_turn = world.takes_its_turn(scout.row);
    let search = world.search_of(scout.row);
    if search.waiting && !is_its_turn && claim.is_none() {
        return None;
    }
    let holder = world.holder_of_unit_row(scout.row)?;
    if world.heard_by(holder).is_empty() {
        return None;
    }
    let picture = world.picture_of_party(scout.party)?;
    let mut group = world.take_group_scratch();
    if group.of != Some(picture) {
        group.gather(world, (scout.seat, picture), meter);
    }
    // One out to nothing that stands where its group tells it is left what the last such
    // one was, and most often that is nothing.
    let is_led = claim.is_none() && holder == picture;
    if is_led {
        group.lead(world, holder, meter);
        if group.leads.is_empty() {
            world.put_group_scratch(group);
            if search.waiting {
                let search = Search {
                    waiting: false,
                    weighing: Weighing::NONE,
                    ..search
                };
                world.set_search(scout.row, &search);
            }
            return None;
        }
    }
    group.know_the_guns(world, holder);
    let mut asked = Asked {
        scout,
        holder,
        threats,
        group: &group,
        mates: group.mates_of((scout, claim), (is_led, holder == picture), world, meter),
        is_led,
        search,
        is_its_turn,
        gave_up: false,
        stamp: None,
    };
    let answer = asked.go_on(world, claim, meter);
    let gave_up = asked.gave_up;
    let search = Search {
        weighing: if asked.search.waiting {
            asked.search.weighing
        } else {
            Weighing::NONE
        },
        ..asked.search
    };
    world.set_search(scout.row, &search);
    if gave_up {
        group.learn(world.heard_by(holder));
    }
    world.put_group_scratch(group);
    answer
}

/// The scout in unit row `row`, of `party`, was decided: where it is out to another noise
/// than it was, or to none, those of its group decided after it know.
pub(super) fn tell_the_others<M: crate::seams::Meter + ?Sized>(
    world: &mut World,
    row: usize,
    party: Party,
    meter: &M,
) {
    let mut group = world.take_group_scratch();
    if group.of.is_some() && group.of == world.picture_of_party(party) {
        meter.looking(true);
        meter.rows(group.out.len());
        let held = group.out.iter().position(|out| out.row == row);
        let noise = held.and_then(|at| group.out.get(at)).map(|out| out.noise);
        if noise != world.sound_claimed(row) {
            if let Some(at) = held {
                group.out.remove(at);
            }
            if let Some(out) = Out::of(world, row, party) {
                let at = group
                    .out
                    .partition_point(|of| (of.noise, of.row) < (out.noise, out.row));
                group.out.insert(at, out);
            }
            group.leads_of = None;
        }
        meter.looking(false);
    }
    world.put_group_scratch(group);
}

/// One scout that is out to look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Out {
    row: usize,
    party: Party,
    noise: u32,
    /// The squares of that noise, as the scout knows them.
    patch: Patch,
}

impl Out {
    fn of(world: &World, row: usize, party: Party) -> Option<Out> {
        let noise = world.sound_claimed(row)?;
        let holder = world.holder_of_unit_row(row)?;
        let patch = world.heard_of(holder, noise)?.patch;
        Some(Out {
            row,
            party,
            noise,
            patch,
        })
    }
}

/// What the Survey scouts of one group are about and know, gathered once a decision for
/// all of them; and the guns the last of them to ask knew of. Scratch, empty between
/// ticks.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct GroupScratch {
    /// The group's picture, once gathered.
    of: Option<Holder>,
    /// The squares of each noise that a scout of the group is done with, ascending by
    /// noise, one row a noise.
    looks: Reserved<(u32, Patch)>,
    /// Those out to look, one row a scout, ascending by noise and then by unit row.
    out: Reserved<Out>,
    /// How many scouts of each party go out.
    parties: Reserved<(Party, u32)>,
    /// The holders other than units whose rows are among `looks`.
    told: Reserved<Holder>,
    /// The holder whose hearings `leads` are of, until a scout is out to another noise or
    /// is done with a square.
    leads_of: Option<Holder>,
    /// Each of that holder's hearings that a scout out to nothing may go to, by its place
    /// among them, with the squares left to look at ([`GroupScratch::lead`]).
    leads: Reserved<(usize, Patch)>,
    /// The squares of every patch one is out to; as old as `leads`.
    taken: Patch,
    /// The squares [`loud_ground`] answers with that holder's hearings; as old likewise.
    loud: Patch,
    /// The squares each holder other than a unit has left to look at ([`look_about`]).
    unlooked: Reserved<(Holder, Patch)>,
    /// [`raid_ways`].
    ways: Patch,
    /// The seat's ground as the last tick left it, in one number.
    ground: u64,
    /// Whose guns `guns` are.
    armed: Option<Holder>,
    /// The guns that holder remembers.
    guns: Reserved<Gun>,
}

impl GroupScratch {
    /// The scratch of a world of `rooms` whose holders keep `looks` looks at the most.
    pub(crate) fn with_room(rooms: crate::ears::EarRooms, looks: u32) -> GroupScratch {
        let room = crate::math::index::row;
        // A row of each unit's, of each other Stake's group's and of the seat's.
        let rows = room(rooms.units)
            .saturating_mul(room(rooms.whole_unit()))
            .saturating_add(room(rooms.beacons).saturating_mul(room(rooms.whole_group())))
            .saturating_add(room(rooms.whole_seat()));
        GroupScratch {
            looks: Reserved::with_capacity(rows),
            out: Reserved::with_capacity(room(rooms.units)),
            parties: Reserved::with_capacity(room(rooms.units)),
            told: Reserved::with_capacity(room(rooms.beacons).saturating_add(1)),
            unlooked: Reserved::with_capacity(
                room(rooms.beacons).saturating_add(room(rooms.seats)),
            ),
            leads: Reserved::with_capacity(room(rooms.whole_seat().max(rooms.whole_group()))),
            guns: Reserved::with_capacity(room(looks)),
            ..GroupScratch::default()
        }
    }

    /// Forget what was gathered, keeping the rooms.
    pub(crate) fn clear(&mut self) {
        self.of = None;
        self.looks.clear();
        self.out.clear();
        self.parties.clear();
        self.told.clear();
        self.leads_of = None;
        self.leads.clear();
        self.taken = Patch::EMPTY;
        self.loud = Patch::EMPTY;
        self.ways = Patch::EMPTY;
        self.ground = 0;
        self.armed = None;
        self.guns.clear();
    }

    /// Gather what the Survey scouts of `seat` whose picture is `picture` are about.
    fn gather<M: crate::seams::Meter + ?Sized>(
        &mut self,
        world: &World,
        (seat, picture): (SeatId, Holder),
        meter: &M,
    ) {
        self.clear();
        self.of = Some(picture);
        self.ways = raid_ways(world, picture);
        self.ground = world.told_ground_digest(seat);
        let units = world.units();
        let scouts = units
            .kinds()
            .iter()
            .zip(units.seats())
            .enumerate()
            .filter(|(row, (kind, of))| {
                **kind == UnitKind::Scout.id()
                    && **of == seat.raw()
                    && super::is_survey_scout(world, *row)
            })
            .map(|(row, _)| row);
        for row in scouts {
            meter.rows(1);
            let Some(party) = world.party_of(row) else {
                continue;
            };
            if world.picture_of_party(party) != Some(picture) {
                continue;
            }
            if goes_out(world, row) {
                match self.parties.iter_mut().find(|(of, _)| *of == party) {
                    Some((_, scouts)) => *scouts = scouts.saturating_add(1),
                    None => self.parties.push((party, 1)),
                }
            }
            self.out.extend(Out::of(world, row, party));
            let Some(holder) = world.holder_of_unit_row(row) else {
                continue;
            };
            if !matches!(holder, Holder::Unit(_)) {
                if self.told.contains(&holder) {
                    continue;
                }
                self.told.push(holder);
            }
            let looked = world.heard_by(holder);
            meter.rows(looked.len());
            let looked = looked.iter().filter(|heard| !heard.looked.is_empty());
            self.looks
                .extend(looked.map(|heard| (heard.noise, heard.looked)));
        }
        // item 62: ends in the unit's row
        self.out.sort_unstable_by_key(|out| (out.noise, out.row));
        self.looks.sort_unstable();
        self.looks.dedup_by(|(noise, looked), (kept, of_it)| {
            let same = noise == kept;
            if same {
                *of_it = of_it.joined(*looked);
            }
            same
        });
    }

    /// What the group leaves a scout of its that is out to nothing and reads `holder`'s
    /// hearings, the same for each of them: worked out again only once it changed.
    fn lead<M: crate::seams::Meter + ?Sized>(&mut self, world: &World, holder: Holder, meter: &M) {
        if self.leads_of == Some(holder) {
            return;
        }
        let mut leads = core::mem::take(&mut self.leads);
        leads.clear();
        let taken = self.out.iter().map(|out| out.patch);
        self.taken = taken.fold(Patch::EMPTY, Patch::joined);
        let nobody = Mates {
            row: usize::MAX,
            taken: self.taken,
            yields: false,
            before: None,
        };
        let rows = world.heard_by(holder);
        meter.rows(rows.len().saturating_add(self.out.len()));
        for (at, heard) in rows.iter().enumerate() {
            if self.is_a_place(world, heard) {
                let left = self.left(world, &nobody, heard);
                if !left.is_empty() {
                    leads.push((at, left));
                }
            }
        }
        self.leads = leads;
        self.loud = loud_of(world, rows).less(self.ways);
        self.leads_of = Some(holder);
    }

    /// Whether a scout may be sent for `heard`: its patch is tight, and off the group's
    /// own raids.
    fn is_a_place(&self, world: &World, heard: &Heard) -> bool {
        heard.patch.count() <= world.rules().sensing().ear_tight_squares.get()
            && heard.patch.crossed(self.ways).is_empty()
    }

    /// The squares of `heard` left to look at: not looked at as far as its holder knows,
    /// and not closed by `mates`.
    fn left(&self, world: &World, mates: &Mates, heard: &Heard) -> Patch {
        let closed = self.closed(world, mates, heard);
        heard.unlooked().less(closed).less(mates.taken)
    }

    /// A scout of the group is done with what `rows` say was looked at.
    fn learn(&mut self, rows: &[Heard]) {
        self.leads_of = None;
        for heard in rows.iter().filter(|heard| !heard.looked.is_empty()) {
            match self
                .looks
                .binary_search_by_key(&heard.noise, |(noise, _)| *noise)
            {
                Ok(at) => {
                    if let Some((_, looked)) = self.looks.get_mut(at) {
                        *looked = looked.joined(heard.looked);
                    }
                }
                Err(at) => self.looks.insert(at, (heard.noise, heard.looked)),
            }
        }
    }

    /// The guns `holder` remembers.
    fn know_the_guns(&mut self, world: &World, holder: Holder) {
        if self.armed == Some(holder) {
            return;
        }
        self.armed = Some(holder);
        let mut guns = core::mem::take(&mut self.guns).into_inner();
        guns.clear();
        remembered_guns(world, holder, &mut guns);
        self.guns = guns.into();
    }

    /// What the others leave `scout`, which is out to `claim`; `told` where it stands
    /// where its group tells it so, and `is_led` where it is out to nothing besides, as
    /// [`GroupScratch::lead`] found it.
    ///
    /// Of two out to one noise or one square, as two groups that joined may have sent,
    /// the one of the lower row goes on as if the other were not, and the other lets it
    /// go once it is told. A row is used again, so the lower may be either's, the older's
    /// or the younger's: it only has to be one of the two that both agree on.
    fn mates_of<M: crate::seams::Meter + ?Sized>(
        &self,
        (scout, claim): (Scout, Option<u32>),
        (is_led, told): (bool, bool),
        world: &World,
        meter: &M,
    ) -> Mates {
        let mut mates = Mates {
            row: scout.row,
            taken: self.taken,
            yields: false,
            before: claim.map(|noise| (noise, column_of(scout.to))),
        };
        if is_led {
            return mates;
        }
        mates.taken = Patch::EMPTY;
        meter.rows(self.out.len());
        for out in self.out.iter().filter(|out| out.row != scout.row) {
            if mates.gives_way(world, out) {
                continue;
            }
            mates.taken = mates.taken.joined(out.patch);
            mates.yields |= told && mates.meets(world, out);
        }
        mates
    }

    /// The squares of `noise` that the others are done with, or all of them where one is
    /// out to it.
    fn closed(&self, world: &World, mates: &Mates, heard: &Heard) -> Patch {
        let from = self.out.partition_point(|out| out.noise < heard.noise);
        let mut to_it = self
            .out
            .iter()
            .skip(from)
            .take_while(|out| out.noise == heard.noise);
        if to_it.any(|out| out.row != mates.row && !mates.gives_way(world, out)) {
            return heard.patch;
        }
        self.looks
            .binary_search_by_key(&heard.noise, |(noise, _)| *noise)
            .ok()
            .and_then(|at| self.looks.get(at))
            // E7: rule: a noise nobody was out to has no square of it done with
            .map_or(Patch::EMPTY, |(_, looked)| *looked)
    }
}

/// What the other Survey scouts of a scout's group are about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Mates {
    /// The scout's own row.
    row: usize,
    /// The squares of every patch another is out to.
    taken: Patch,
    /// Whether the scout leaves the noise it is out to to another.
    yields: bool,
    /// The noise the scout is out to and the column it was sent to.
    before: Option<(u32, [i32; 2])>,
}

impl Mates {
    /// Whether `out` is out to the noise the scout is out to, or to the same square.
    fn meets(&self, world: &World, out: &Out) -> bool {
        self.before.is_some_and(|(noise, to)| {
            let going = world.units().destinations().get(out.row);
            out.noise == noise || going.is_some_and(|going| column_of(*going) == to)
        })
    }

    /// Whether `out` is the one of the two to let it go.
    fn gives_way(&self, world: &World, out: &Out) -> bool {
        self.before.is_some() && self.row < out.row && self.meets(world, out)
    }
}

/// The guns `holder` remembers, put after what `guns` holds.
pub(crate) fn remembered_guns(world: &World, holder: Holder, guns: &mut Vec<Gun>) {
    world.for_each_look(holder, |look| {
        if let Some(reach) = armed_reach(world, &look) {
            guns.push((look.at, reach));
        }
    });
}

/// The ticks `walk` takes at `speed`, at the latest, with every step at its own cost.
pub(crate) fn ticks_of_walk(walk: ServedWalk, speed: Speed) -> Option<u32> {
    let clear = ServedWalk {
        cost: walk.clear,
        ..walk
    };
    // No speed walks nowhere, and a walk past a tick count is past any Push.
    u32::try_from(ticks_of(clear, speed).ok().flatten()?).ok()
}

/// The walk served between two places over the ground `seat` was told of, with the columns
/// it lies in, and the counted work it took to say. `None` where there is none, or `shut`
/// says yes to a place it passes.
pub(crate) fn served_walk<M: crate::seams::Meter + ?Sized>(
    world: &mut World,
    seat: SeatId,
    (from, to): ([Fx; 3], [Fx; 3]),
    shut: &dyn Fn([Fx; 3]) -> bool,
    meter: &M,
) -> (Option<(ServedWalk, ColumnBox)>, u64) {
    world.with_scratch(|world, scratch| {
        let nodes = [from, to].map(|at| {
            let [x, y] = column_of(at);
            world.surface().node_of(x, y)
        });
        let (Some(graph), [Some(from), Some(to)]) = (world.graph(seat), nodes) else {
            return (None, 0);
        };
        let before = crate::targeting::popped(scratch);
        let stands = |node| {
            let (x, y) = graph.surface.coord_of(node);
            let z = graph.surface.standing_z(node);
            // E7: cannot miss: a column of the map
            [x, y, z].map(|v| i16::try_from(v).unwrap_or(0))
        };
        let with = |columns, node| {
            let [x, y, _] = stands(node);
            around(columns, [x, y])
        };
        let mut columns = with(with(None, from), to);
        let walked = walk_that_meets(&graph, scratch, (from, to), |node| {
            columns = with(columns, node);
            shut(stands(node).map(Fx::from_voxels))
        });
        let work = crate::targeting::popped_since(before, scratch);
        meter.measured(work);
        let walk = match walked {
            Ok((walk, false)) => columns.map(|columns| (walk, columns)),
            Ok((_, true)) | Err(WalkError::NoPath(_)) => None,
            Err(WalkError::Stalled { .. }) => {
                scratch.stalled.bump();
                None
            }
        };
        // E7: rule: work past what a tally counts is more than a turn's
        (walk, work.unwrap_or(u64::MAX))
    })
}

/// How far [`Asked::weigh`] came in a turn.
enum Weighed {
    /// The soonest is told, with none of the turn's work done.
    Soonest(Square, Weighing),
    /// It goes on in the next turn.
    NotYet(Weighing),
    /// There was a way to none of them, and each was refused.
    NoWay,
}

/// How much counted work a scout's turn does telling which of several squares it walks to
/// soonest before it leaves the next walk to the next turn. With the one walk begun
/// before that, which is priced whole, it bounds a turn.
///
/// PLACEHOLDER: 500 pops of a turn's choice — main session, at hardening, with the tick's budgets.
const WORK_A_TURN: u64 = 500;

/// A scout asking where to look, and what it knows.
struct Asked<'a> {
    scout: Scout,
    /// Whose hearings it reads.
    holder: Holder,
    /// The armed enemies seen now.
    threats: &'a [Gun],
    /// Its group, and the guns it remembers.
    group: &'a GroupScratch,
    mates: Mates,
    /// Whether what is open to it is what [`GroupScratch::lead`] found.
    is_led: bool,
    /// What it was refused, and whether it waits for its turn.
    search: Search,
    /// Whether it may ask one way still.
    is_its_turn: bool,
    /// Whether it is done with a patch it could not go on to.
    gave_up: bool,
    /// [`Asked::stamp`], once worked out.
    stamp: Option<u64>,
}

impl Asked<'_> {
    /// [`next_look`], what the group knows gathered.
    fn go_on<M: crate::seams::Meter + ?Sized>(
        &mut self,
        world: &mut World,
        claim: Option<u32>,
        meter: &M,
    ) -> Option<Look> {
        self.search.waiting = false;
        let claim = claim.filter(|_| !self.mates.yields);
        let kept = claim.and_then(|noise| world.heard_of(self.holder, noise).copied());
        if let Some(heard) = kept.filter(|heard| self.may_go(world, heard)) {
            let to = self.scout.to;
            // By the column alone: the ground there may have been told since otherwise.
            let grid = world.rules().squares();
            let [x, y] = column_of(to);
            let mut squares = heard.unlooked().squares();
            let on_its_way = squares.any(|square| grid.middle(square) == (x, y));
            if on_its_way {
                if self.goes_under_a_gun(world, meter) {
                    self.gave_up = true;
                    give_up(world, self.scout.row, heard.noise);
                } else if !self.is_late(world, to) {
                    return Some(Look::Go(heard.noise, to));
                }
            }
        }
        self.age_the_refusals(world);
        // One that was refused all that is left of its noise since it last set out for it
        // lets it go, for its mates, and for the other noises.
        let since = self.search.refused.since();
        let left = kept.map(|heard| self.group.left(world, &self.mates, &heard));
        if let Some(heard) = kept
            && left.is_some_and(|left| !left.less(since).is_empty())
            && let Some(look) = self.ask(world, Some(heard.noise), meter)
        {
            return Some(look);
        }
        self.search.refused.begin_anew();
        if self.open(world).next().is_none() || self.is_kept_back(world, meter) {
            return None;
        }
        self.ask(world, None, meter)
    }

    /// Ask the way to an open square of `noise`, the one the scout is out to, or of any:
    /// of what it never asked for, to the soonest of the freshest; where there is none of
    /// that, to the one it was refused longest ago. It takes a turn, or several, to tell
    /// that one, then one for the way home from it, and then one for the way there, which
    /// is so asked by the guns known as it sets out. The way home holds while what it was
    /// asked by stands: if that changed, it is asked in one turn more, and if it changed
    /// again the square is refused, so nobody sets out by an old answer and nobody asks
    /// without end. Past its turn, or after a refusal, it
    /// waits for its next one while any is open.
    fn ask<M: crate::seams::Meter + ?Sized>(
        &mut self,
        world: &mut World,
        noise: Option<u32>,
        meter: &M,
    ) -> Option<Look> {
        let mut swept = false;
        loop {
            let mut open = self.open_of(world, noise, meter).peekable();
            open.peek()?;
            if !self.is_its_turn {
                drop(open);
                return self.wait(world, noise);
            }
            let asked = self.search.refused.all();
            // Of what it never asked for: the freshest hearings' squares.
            let (mut all, mut new, mut last) = (Patch::EMPTY, Patch::EMPTY, 0);
            for (heard, open) in open {
                all = all.joined(open);
                let fresh = open.less(asked);
                if fresh.is_empty() || !new.is_empty() && heard.last < last {
                    continue;
                }
                if heard.last > last {
                    new = Patch::EMPTY;
                }
                (new, last) = (new.joined(fresh), heard.last);
            }
            // One that goes on telling squares apart swept them as it began: the ways home
            // and there are asked by what it knows then.
            if !swept && self.search.weighing.among(all).is_over() {
                swept = true;
                let shut = self.plainly_shut(world, all);
                if !shut.is_empty() {
                    self.refuse(world, shut);
                    continue;
                }
            }
            // Those it began to tell apart stand though fresher guns were heard since:
            // a turn does a part of it, and in a battle the freshest are others each time.
            let begun = core::mem::replace(&mut self.search.weighing, Weighing::NONE);
            let mut weighing = begun.among(all);
            if weighing.is_over() {
                if noise.is_none() && !begun.is_over() {
                    // Others took all of it. It begins anew behind its mates, or it could
                    // keep them from their turns for as long as that goes on.
                    return self.wait(world, noise);
                }
                weighing.left = new;
            }
            if weighing.is_over() {
                weighing.left = Patch::only(self.search.refused.oldest(all)?);
            }
            let (next, told) = match self.weigh(world, weighing, meter) {
                Weighed::Soonest(next, told) => (next, told),
                Weighed::NotYet(weighing) => {
                    self.search.weighing = weighing;
                    return self.wait(world, noise);
                }
                Weighed::NoWay => {
                    self.is_its_turn = false;
                    continue;
                }
            };
            let to = middle_of(world, self.scout.seat, next);
            let home = world.home_place(self.scout.row);
            let back = match (home, told.back) {
                (None, _) => Some(0),
                (Some(home), Some(back)) if back.by == self.home_by(home, back.columns) => {
                    Some(back.ticks)
                }
                (Some(_), Some(back)) if back.is_second => None,
                (Some(home), before) => {
                    if let Some((ticks, columns)) = self.walk(world, (to, home), meter) {
                        let back = WayHome {
                            ticks,
                            columns,
                            by: self.home_by(home, columns),
                            is_second: before.is_some(),
                        };
                        self.search.weighing = Weighing {
                            back: Some(back),
                            ..told
                        };
                        return self.wait(world, noise);
                    }
                    None
                }
            };
            let is_clear = back.is_some_and(|back| self.is_there_and_back(world, to, back, meter));
            if !is_clear {
                self.refuse(world, Patch::only(next));
                self.is_its_turn = false;
                continue;
            }
            // The hearing it is of, the freshest: where two read the same, whichever.
            let found = self
                .open_of(world, noise, meter)
                .filter(|(_, open)| open.holds(next))
                .map(|(heard, _)| (core::cmp::Reverse(heard.last), heard.patch, heard.noise))
                .min()
                .map(|(.., noise)| noise)?;
            if noise == Some(found) {
                self.search.refused.begin_anew();
            } else {
                self.search = Search::default();
            }
            return Some(Look::Go(found, to));
        }
    }

    /// The scout waits for its next turn: one out to `noise` where it stands, so that the
    /// walks it weighs are from there, unless it stands under a gun known of or must start
    /// home by now.
    fn wait(&mut self, world: &World, noise: Option<u32>) -> Option<Look> {
        self.search.waiting = true;
        let here = self.scout.here;
        let stays = !self.is_under_a_gun(here) && !self.is_late(world, here);
        noise.map(if stays { Look::Hold } else { Look::Wait })
    }

    /// [`Asked::open`], of `noise` alone where it is given.
    fn open_of<'w, M: crate::seams::Meter + ?Sized>(
        &'w self,
        world: &'w World,
        noise: Option<u32>,
        meter: &'w M,
    ) -> impl Iterator<Item = (&'w Heard, Patch)> + 'w {
        self.open(world).filter(move |(heard, _)| {
            meter.rows(1);
            noise.is_none_or(|noise| heard.noise == noise)
        })
    }

    /// Whether the scout may go to look for `heard`: it is a place to go
    /// ([`GroupScratch::is_a_place`]), and the scout was not being hit while it was heard.
    fn may_go(&self, world: &World, heard: &Heard) -> bool {
        self.group.is_a_place(world, heard) && !self.was_hit_during(world, heard)
    }

    /// The hearings the scout may go to look for, with the squares of each left to look
    /// at ([`GroupScratch::left`]) that it was not refused by what it knows still. None
    /// with no square left.
    fn open<'w>(&'w self, world: &'w World) -> impl Iterator<Item = (&'w Heard, Patch)> + 'w {
        let refused = self.search.refused.now();
        let rows = world.heard_by(self.holder);
        let led = self.is_led.then_some(&self.group.leads);
        let led = led.into_iter().flatten();
        let led = led.filter_map(|(at, left)| rows.get(*at).map(|heard| (heard, *left)));
        let own = (!self.is_led).then_some(rows).into_iter().flatten();
        let own = own
            .filter(|heard| self.group.is_a_place(world, heard))
            .map(|heard| (heard, self.group.left(world, &self.mates, heard)));
        led.chain(own)
            .filter(|(heard, _)| !self.was_hit_during(world, heard))
            .map(move |(heard, left)| (heard, left.less(refused)))
            .filter(|(_, open)| !open.is_empty())
    }

    /// Whether the scout was last hit while `heard` was, or within a round of it. Of
    /// the hits it took, a unit keeps the last alone: one hit then and again since may
    /// go.
    fn was_hit_during(&self, world: &World, heard: &Heard) -> bool {
        let hit = world.units().arms().get(self.scout.row);
        hit.map(|arms| arms.attacked_at)
            .filter(|at| *at != NEVER_ATTACKED)
            .is_some_and(|at| {
                at.saturating_add(ROUND_TICKS) >= heard.first
                    && at <= heard.last.saturating_add(ROUND_TICKS)
            })
    }

    /// Whether the Stake's ground keeps the scout from a new patch: there is ground
    /// never explored that is the scout's to scan ([`super::nearest_cell`]), and either
    /// another of the Stake's scouts is out to a patch already, or this one is all the
    /// Stake has and has scanned nothing since the last patch it went to.
    fn is_kept_back<M: crate::seams::Meter + ?Sized>(&self, world: &mut World, meter: &M) -> bool {
        let (row, party) = (self.scout.row, self.scout.party);
        meter.rows(self.group.out.len());
        let mut out = self.group.out.iter();
        let another = out.any(|out| out.row != row && out.party == party);
        let mut parties = self.group.parties.iter();
        let its_turn =
            world.owes_a_cell(row) && parties.all(|(of, scouts)| *of != party || *scouts <= 1);
        if !another && !its_turn {
            return false;
        }
        let known = Known {
            seat: self.scout.seat,
            scout: Some(row),
        };
        let who = (row, self.scout.here);
        has_cell(world, (known, party), who, self.threats, meter)
    }

    /// The guns and the ground the scout goes by, and the square it stands in, in one
    /// number that is never zero.
    fn stamp(&mut self, world: &World) -> u64 {
        let from = world.square_of(self.scout.here);
        *self.stamp.get_or_insert_with(|| {
            let mut all = crate::encoding::StreamingDigest::new();
            all.update(&[u8::from(from.is_some()), from.map_or(0, Square::raw)]);
            all.update(&self.group.ground.to_le_bytes());
            for ([x, y, z], reach) in self.threats.iter().chain(&self.group.guns) {
                for side in [x, y, z] {
                    all.update(&side.raw().to_le_bytes());
                }
                all.update(&reach.raw().to_le_bytes());
            }
            all.finish().max(1)
        })
    }

    /// What a way to `home` that lies within `columns` is priced by ([`WayHome::by`]): a gun
    /// that reaches none of them cannot be over it. A gun counts for where it stands,
    /// seen or remembered.
    fn home_by(&self, home: [Fx; 3], columns: ColumnBox) -> u64 {
        let ends = (columns.min_column(), columns.max_column());
        let ends = (ends.0.map(i32::from), ends.1.map(i32::from));
        let remembered = self.group.guns.iter();
        let remembered = remembered.filter(|gun| !self.threats.contains(gun));
        let mut guns = 0_u64;
        for (at, reach) in self.threats.iter().chain(remembered) {
            if may_reach(*at, *reach, ends) {
                let mut gun = crate::encoding::StreamingDigest::new();
                for side in at {
                    gun.update(&side.raw().to_le_bytes());
                }
                gun.update(&reach.raw().to_le_bytes());
                // A sum: the same guns in any order are the same guns.
                guns = guns.wrapping_add(gun.finish());
            }
        }
        let mut all = crate::encoding::StreamingDigest::new();
        for side in home {
            all.update(&side.raw().to_le_bytes());
        }
        all.update(&self.group.ground.to_le_bytes());
        all.update(&guns.to_le_bytes());
        all.finish().max(1)
    }

    /// What was refused by other guns, over other ground or from elsewhere may be asked
    /// for again, after what never was.
    fn age_the_refusals(&mut self, world: &World) {
        if self.search.stamp != 0 && self.stamp(world) != self.search.stamp {
            self.search.refused.grow_old();
            self.search.stamp = 0;
        }
    }

    /// The scout goes to none of `squares` by the guns and the ground it knows.
    fn refuse(&mut self, world: &World, squares: Patch) {
        for square in squares.squares() {
            self.search.refused.refuse(square);
            self.search.stamp = self.stamp(world);
        }
    }

    /// Of `squares`, those it needs no walk to refuse: under a gun, too far to be home
    /// from before the Lull however straight it went, or with no way there at all.
    fn plainly_shut(&self, world: &World, squares: Patch) -> Patch {
        let graph = world.graph(self.scout.seat);
        let from = column_of(self.scout.here);
        let shut = squares.squares().filter(|square| {
            let at = middle_of(world, self.scout.seat, *square);
            self.is_under_a_gun(at)
                || self.is_late(world, at)
                || !graph.is_some_and(|graph| graph.joins(from, column_of(at)))
        });
        shut.fold(Patch::EMPTY, |shut, square| {
            shut.joined(Patch::only(square))
        })
    }

    /// Go on telling which of `weighing`'s squares has the middle the scout walks to
    /// soonest by a way that passes no gun known of, ties to the lowest: the walks served
    /// to them are priced, the nearest in a straight line first, until none left can cost
    /// less than the best, for no walk costs less than the line. One there is no such walk
    /// to is refused. Once it has priced [`WORK_A_TURN`] it stops till its next turn, and
    /// the way home and there is asked in turns that priced none.
    ///
    /// It is the soonest as each was priced: exactly the soonest for a scout that stands
    /// still between its turns and hears of no other gun or ground meanwhile.
    fn weigh<M: crate::seams::Meter + ?Sized>(
        &mut self,
        world: &mut World,
        mut weighing: Weighing,
        meter: &M,
    ) -> Weighed {
        let mut work = 0;
        loop {
            let Weighing { best, left, .. } = weighing;
            meter.rows(1);
            let next = left
                .squares()
                .map(|square| (self.least_to(world, square), square))
                .filter(|(least, square)| {
                    best.is_none_or(|(best, cost)| (*least, square.raw()) < (cost, best.raw()))
                })
                // item 62: the key is the square's own number
                .min_by_key(|(least, square)| (*least, square.raw()));
            let is_only = best.is_none() && left.count() == 1;
            let found = match (next, best) {
                (None, Some(best)) => Some(best),
                (None, None) => return Weighed::NoWay,
                (Some((least, next)), _) => is_only.then_some((next, least)),
            };
            if let Some((found, cost)) = found.filter(|_| work == 0) {
                let told = Weighing {
                    best: Some((found, cost)),
                    left: Patch::EMPTY,
                    ..weighing
                };
                return Weighed::Soonest(found, told);
            }
            let next = next.map(|(_, square)| square);
            let Some(next) = next.filter(|_| !is_only && work < WORK_A_TURN) else {
                if next.is_none() {
                    weighing.left = Patch::EMPTY;
                }
                return Weighed::NotYet(weighing);
            };
            let to = (self.scout.here, middle_of(world, self.scout.seat, next));
            let (walk, spent) = self.served(world, to, meter);
            work = work.saturating_add(spent.max(1));
            weighing.left = left.less(Patch::only(next));
            match walk {
                None => self.refuse(world, Patch::only(next)),
                Some((walk, _)) => {
                    let sooner = best
                        .is_none_or(|(best, cost)| (walk.clear, next.raw()) < (cost, best.raw()));
                    if sooner {
                        weighing.best = Some((next, walk.clear));
                    }
                }
            }
        }
    }

    /// The least a walk from where the scout stands to the middle of `square` may cost.
    fn least_to(&self, world: &World, square: Square) -> i64 {
        let middle = middle_of(world, self.scout.seat, square);
        let [from, to] = [self.scout.here, middle].map(|at| {
            let [x, y] = column_of(at);
            world.surface().node_of(x, y)
        });
        // E7: rule: off the map there is no walk, which pricing it says
        from.zip(to).map_or(0, |(from, to)| {
            i64::from(world.surface().heuristic(from, to))
        })
    }

    fn is_under_a_gun(&self, at: [Fx; 3]) -> bool {
        threatened(self.threats, at) || threatened(&self.group.guns, at)
    }

    /// Whether where the scout goes, or what is left of the route it holds there, is
    /// under a gun known of. One still waiting to be served its route is asked again
    /// once it has it.
    fn goes_under_a_gun<M: crate::seams::Meter + ?Sized>(&self, world: &World, meter: &M) -> bool {
        if self.is_under_a_gun(self.scout.to) {
            return true;
        }
        let Ok(unit) = u32::try_from(self.scout.row) else {
            return false;
        };
        let router = world.router();
        let cursor = crate::math::index::row(router.route_cursor(unit));
        // E7: rule: a route walked to its end has none of it left
        let left = router.route(unit).get(cursor..).unwrap_or(&[]);
        meter.rows(1);
        let columns = || left.iter().map(|node| world.surface().coord_of(*node));
        // The box about what is left: most guns known of are nowhere near it.
        let (mut low, mut high) = ([i32::MAX; 2], [i32::MIN; 2]);
        for (x, y) in columns() {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
        let guns = self.threats.iter().chain(&self.group.guns);
        guns.filter(|(at, reach)| may_reach(*at, *reach, (low, high)))
            .any(|gun| {
                let ([gx, gy, _], reach) = *gun;
                columns().any(|(x, y)| {
                    // By the column first, which reads no ground.
                    let [cx, cy] = [x, y].map(whole);
                    Sq::between([gx, gy, Fx::ZERO], [cx, cy, Fx::ZERO]) <= reach
                        && threatened(
                            core::slice::from_ref(gun),
                            world.told_point(self.scout.seat, [x, y]),
                        )
                })
            })
    }

    /// Whether the scout walks to `to` by a way that passes no gun known of, and is home
    /// from there, `back` ticks later, in time for the Lull, with the slack a list's walk
    /// takes ([`super::list_leaves_time`]).
    fn is_there_and_back<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        to: [Fx; 3],
        back: u32,
        meter: &M,
    ) -> bool {
        let out = self.walk(world, (self.scout.here, to), meter);
        out.map(|(out, _)| i64::from(out).saturating_add(i64::from(back)))
            .is_some_and(|trip| trip.saturating_add(slack(world)) < i64::from(ticks_left(world)))
    }

    /// The ticks of the walk served between two places, at the latest, and the columns it
    /// lies in. `None` as [`Asked::served`] has it.
    fn walk<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        ends: ([Fx; 3], [Fx; 3]),
        meter: &M,
    ) -> Option<(u32, ColumnBox)> {
        let speed = Speed {
            link_ticks: world.link_ticks(),
            ..Speed::of_kind(world.rules(), UnitKind::Scout)
        };
        let (walk, columns) = self.served(world, ends, meter).0?;
        Some((ticks_of_walk(walk, speed)?, columns))
    }

    /// The walk served between two places with the columns it lies in, and the counted work it took to say. `None`
    /// where there is none, or it passes under a gun known of.
    fn served<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        (from, to): ([Fx; 3], [Fx; 3]),
        meter: &M,
    ) -> (Option<(ServedWalk, ColumnBox)>, u64) {
        let shut = |at| self.is_under_a_gun(at);
        served_walk(world, self.scout.seat, (from, to), &shut, meter)
    }

    /// Whether the scout on its way to `to` could no longer be home from it before the
    /// Lull, however straight it went.
    fn is_late(&self, world: &World, to: [Fx; 3]) -> bool {
        let out = bound_ticks(world, self.scout.here, to);
        let back = world
            .home_place(self.scout.row)
            .map_or(0, |home| bound_ticks(world, to, home));
        out.saturating_add(back).saturating_add(slack(world)) >= i64::from(ticks_left(world))
    }
}

/// The least box about `columns` and the column `[x, y]`.
fn around(columns: Option<ColumnBox>, [x, y]: [i16; 2]) -> Option<ColumnBox> {
    let Some(columns) = columns else {
        return ColumnBox::new([x, y], [x, y]);
    };
    let ([lx, ly], [hx, hy]) = (columns.min_column(), columns.max_column());
    ColumnBox::new([lx.min(x), ly.min(y)], [hx.max(x), hy.max(y)])
}

/// The side `v` of a column of the map.
fn whole(v: i32) -> Fx {
    // E7: cannot miss: a column of the map, and a box about none is asked for no column
    Fx::from_voxels(i16::try_from(v).unwrap_or(0))
}

/// Whether a gun at `at` could reach a column of the box between `low` and `high`, at
/// whatever height the ground there is.
pub(crate) fn may_reach(at: [Fx; 3], reach: Sq, (low, high): ([i32; 2], [i32; 2])) -> bool {
    let [x, y, z] = at;
    let near = |v: Fx, low: i32, high: i32| {
        let [low, high] = [low, high].map(whole);
        v.max(low).min(high)
    };
    Sq::between(at, [near(x, low[0], high[0]), near(y, low[1], high[1]), z]) <= reach
}

/// The slack of a trip there and back.
pub(crate) fn slack(world: &World) -> i64 {
    2 * i64::from(world.decision_ticks()) * i64::from(REPRICE_DECISIONS)
        + 2 * i64::from(world.link_ticks())
}

/// The squares that hold, or lie beside, the way of a raid the group whose picture is
/// `picture` has out ([`crate::attack::raids_of`]): what fires there is most likely the
/// raid. Those whose middle is within one square's side of the straight line from where
/// the raid gathers to what it goes after, its two ends among it.
pub(crate) fn raid_ways(world: &World, picture: Holder) -> Patch {
    let grid = world.rules().squares();
    let mut ways = Patch::EMPTY;
    for (from, to) in crate::attack::raids_of(world, picture) {
        let ends = (column_of(from), column_of(to));
        for square in Square::all() {
            let (x, y) = grid.middle(square);
            if is_beside([x, y], ends, grid.side()) {
                ways = ways.joined(Patch::only(square));
            }
        }
    }
    ways
}

/// Whether `at` is within `reach` columns of the straight line between two columns.
fn is_beside(at: [i32; 2], (from, to): ([i32; 2], [i32; 2]), reach: i32) -> bool {
    // Columns of the map, inside `i16`: every product here is inside an `i64`.
    let less = |a: [i32; 2], b: [i32; 2]| {
        let [ax, ay] = a.map(i64::from);
        let [bx, by] = b.map(i64::from);
        [ax - bx, ay - by]
    };
    let dot = |[ax, ay]: [i64; 2], [bx, by]: [i64; 2]| ax * bx + ay * by;
    let (line, off) = (less(to, from), less(at, from));
    let (long, along) = (dot(line, line), dot(off, line));
    let near = i64::from(reach) * i64::from(reach);
    if along <= 0 {
        return dot(off, off) <= near;
    }
    if along >= long {
        let past = less(at, to);
        return dot(past, past) <= near;
    }
    let ([lx, ly], [ox, oy]) = (line, off);
    let across = lx * oy - ly * ox;
    // The square of a cross product of two such differences passes an `i64` on no map.
    across.saturating_mul(across) <= near.saturating_mul(long)
}

/// The squares where guns or voices were heard over more ground than a scout is sent to, that
/// `scout` knows of nobody having looked at and that are off its group's raids; `None`
/// where there are none.
pub(super) fn loud_ground<M: crate::seams::Meter + ?Sized>(
    world: &mut World,
    scout: Scout,
    meter: &M,
) -> Option<Patch> {
    if !goes_out(world, scout.row) {
        return None;
    }
    let holder = world.holder_of_unit_row(scout.row)?;
    if world.heard_by(holder).is_empty() {
        return None;
    }
    let picture = world.picture_of_party(scout.party)?;
    let mut group = world.take_group_scratch();
    if group.of != Some(picture) {
        group.gather(world, (scout.seat, picture), meter);
    }
    let loud = if holder == picture {
        group.lead(world, holder, meter);
        group.loud
    } else {
        let rows = world.heard_by(holder);
        meter.rows(rows.len());
        loud_of(world, rows).less(group.ways)
    };
    world.put_group_scratch(group);
    Some(loud).filter(|loud| !loud.is_empty())
}

/// The squares left to look at of those of `rows` that are no place to send a scout to.
fn loud_of(world: &World, rows: &[Heard]) -> Patch {
    let tight = world.rules().sensing().ear_tight_squares.get();
    let broad = rows.iter().filter(|heard| heard.patch.count() > tight);
    broad.fold(Patch::EMPTY, |loud, heard| loud.joined(heard.unlooked()))
}

#[cfg(test)]
mod tests {
    //! Two rules a match shows only by chance: a scout that is only just in time goes
    //! home with what it looked at, and broad patches leave a raid's way out.

    use super::{
        Asked, GroupScratch, Look, Mates, Scout, Search, WORK_A_TURN, Weighed, Weighing, give_up,
        loud_ground, next_look,
    };
    use crate::air::{Patch, Square};
    use crate::attack::{Party, Phase};
    use crate::ears::HeardRow;
    use crate::math::fixed::{Fx, Sq};
    use crate::seams::MandateKind;
    use crate::snapshot::Snapshot;
    use crate::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitKind};
    use crate::targeting::column_of;
    use crate::{MatchSettings, RulesTable, Runner, World, WorldConfig};

    const OURS: SeatId = SeatId::new(0);

    fn a_world() -> World {
        a_world_of(60_000)
    }

    /// A world whose Push lasts `push_ms`.
    fn a_world_of(push_ms: i32) -> World {
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        World::new(&WorldConfig {
            match_seed: 0x00F1_2E00_C0DE_0001,
            seats: 2,
            rules: RulesTable::load(&path).unwrap_or_else(|error| panic!("{error}")),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![push_ms],
                round_limit: 1,
                first_round: None,
            },
        })
        .unwrap_or_else(|error| panic!("a world: {error}"))
    }

    fn core(world: &World, seat: SeatId) -> [i32; 2] {
        let core = crate::power::core_of(world, seat);
        let at = core.and_then(|core| crate::defend::live_beacon_at(world, core));
        let [x, y, _] = at.unwrap_or_else(|| panic!("a core"));
        [x.floor_voxels(), y.floor_voxels()]
    }

    fn stake(world: &mut World, [x, y]: [i32; 2], kind: MandateKind) -> BeaconId {
        let at = world.standing_point([x, y, 0]);
        world
            .place_beacon_directly(OURS, at, kind, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"))
    }

    /// The row of a scout of `post`'s at `at`.
    fn scout(world: &mut World, post: BeaconId, at: [Fx; 3]) -> usize {
        let unit = world
            .field_unit(OURS, post, UnitKind::Scout, at)
            .unwrap_or_else(|| panic!("a scout"));
        let row = world.units().row_of(unit);
        row.unwrap_or_else(|error| panic!("{error:?}")).index()
    }

    fn pushed(world: World, ticks: u32) -> Runner {
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true));
        for _ in 0..ticks {
            let ran = runner.step().unwrap_or_else(|error| panic!("{error}"));
            assert!(ran.is_some(), "still in the Push");
        }
        runner
    }

    fn restored(save: &Snapshot) -> World {
        let mut world = a_world();
        save.restore_into(&mut world)
            .unwrap_or_else(|error| panic!("it loads: {error}"));
        world
    }

    /// One noise from `patch`, `looked` at so far.
    fn a_row(save: &Snapshot, patch: Patch, looked: Patch) -> HeardRow {
        let source = patch.squares().next().unwrap_or(Square::FIRST).raw();
        let (words, seen, tick) = (patch.words(), looked.words(), save.tick);
        (
            7, source, 1, 1, words, 1, tick, tick, tick, false, seen, false,
        )
    }

    /// What a scout looked at is worth a walk home before the Lull, though it learnt
    /// nothing else out there.
    #[test]
    fn a_scout_goes_home_in_time_with_nothing_but_its_looks() {
        let mut world = a_world();
        let ([ax, ay], [bx, by]) = (core(&world, OURS), core(&world, SeatId::new(1)));
        let at = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        let post = stake(&mut world, at, MandateKind::Survey);
        world.set_scouts(post, 0);
        let there = world.standing_point([at[0] + 60, at[1], 0]);
        let row = scout(&mut world, post, there);
        let mut runner = pushed(world, 1_170);
        let id = runner.world().units().ids().get(row).copied();
        let key = id.unwrap_or_else(|| panic!("the scout"));
        let id = crate::tables::UnitId::new(key);
        assert!(runner.world_mut().place_unit_directly(id, there), "out");
        assert!(runner.step().is_ok_and(|ran| ran.is_some()), "a tick more");
        let mut save =
            Snapshot::capture(runner.world()).unwrap_or_else(|error| panic!("a save: {error}"));
        let mut goes = |looked: Patch| {
            let patch = Patch::only(Square::from_raw(9));
            let index = u32::try_from(row).unwrap_or_else(|error| panic!("{error}"));
            let heard = a_row(&save, patch, looked);
            save.ears.next = 100;
            save.ears.units = vec![(index, key, vec![heard])];
            let world = restored(&save);
            let holder = world.holder_of_unit_row(row);
            assert_eq!(
                holder,
                Some(crate::picture::Holder::Unit(row)),
                "out of touch"
            );
            super::super::goes_home(&world, row, Party::Stake(post), there, &())
        };
        assert!(!goes(Patch::EMPTY), "it has nothing to tell");
        assert!(goes(Patch::only(Square::from_raw(9))));
    }

    /// A place to look at stands at the height its seat was told of, though the ground
    /// there was dug since.
    #[test]
    fn a_place_stands_on_the_ground_its_seat_was_told_of() {
        let mut runner = pushed(a_world(), 5);
        let theirs = core(runner.world(), SeatId::new(1));
        let [x, y] = theirs.map(|v| i16::try_from(v).unwrap_or_else(|error| panic!("{error}")));
        let square = runner.world().rules().squares().square_at(x, y);
        let square = square.unwrap_or_else(|| panic!("on the map"));
        let (x, y) = runner.world().rules().squares().middle(square);
        let told = |runner: &Runner| super::middle_of(runner.world(), OURS, square);
        let before = (told(&runner), runner.world().standing_point([x, y, 0]));
        let top = runner.world().voxels().top_solid_z(x, y);
        let edit = crate::voxels::VoxelEdit::Set {
            at: [x, y, top.unwrap_or_else(|| panic!("ground"))],
            material: crate::voxels::Material::AIR,
            by: None,
        };
        let dug = runner.world_mut().request_voxel_edit(edit);
        dug.unwrap_or_else(|error| panic!("{error:?}"));
        for _ in 0..5 {
            let ran = runner.step().unwrap_or_else(|error| panic!("{error}"));
            assert!(ran.is_some(), "still in the Push");
        }
        assert_ne!(runner.world().standing_point([x, y, 0]), before.1, "dug");
        assert_eq!(told(&runner), before.0);
    }

    /// The ground a broad patch has scanned first is not that of the group's own raid.
    #[test]
    fn a_broad_patch_leaves_out_the_groups_own_raid() {
        let mut world = a_world();
        let ([ax, ay], [bx, by]) = (core(&world, OURS), core(&world, SeatId::new(1)));
        let [x, y] = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        let post = stake(&mut world, [x, y - 6], MandateKind::Survey);
        let raiders = stake(&mut world, [x, y + 6], MandateKind::Attack);
        assert!(world.lay_cable_directly(OURS, post, raiders), "laid");
        world.set_scouts(post, 0);
        let here = world.standing_point([x, y - 6, 0]);
        let row = scout(&mut world, post, here);
        let all = Square::all().fold(Patch::EMPTY, |all, one| all.joined(Patch::only(one)));
        let mut save = Snapshot::capture(pushed(world, 20).world())
            .unwrap_or_else(|error| panic!("a save: {error}"));
        let heard = a_row(&save, all, Patch::EMPTY);
        save.ears.next = 100;
        // The group's rows are kept under the Stake that leads it.
        let led = [post, raiders].into_iter().find_map(|lead| {
            let mut save = save.clone();
            let at = save.beacon_id.iter().position(|id| *id == lead.raw())?;
            let at = u32::try_from(at).ok()?;
            save.ears.groups = vec![(at, lead.raw(), vec![heard])];
            let world = restored(&save);
            (world.beacon_heard(post).len() == 1).then_some(world)
        });
        let mut world = led.unwrap_or_else(|| panic!("one leads"));
        let scout = Scout {
            seat: OURS,
            party: Party::Stake(post),
            row,
            here,
            to: here,
        };
        assert_eq!(
            loud_ground(&mut world, scout, &()),
            Some(all),
            "no raid is out"
        );
        let mut group = world.take_group_scratch();
        group.clear();
        world.put_group_scratch(group);
        let aim = world.standing_point([bx, by, 0]);
        if let Some(raid) = world.attack_mut().row_mut(raiders) {
            (raid.phase, raid.believed) = (Phase::Launched, Phase::Launched);
            (raid.aim_at, raid.believed_aim) = (aim, aim);
        }
        let loud = loud_ground(&mut world, scout, &()).unwrap_or_else(|| panic!("more ground"));
        let squares = [[x, y + 6], [bx, by]].map(|[x, y]| {
            let side = |at: i32| i16::try_from(at).unwrap_or_else(|error| panic!("{error}"));
            let square = world.rules().squares().square_at(side(x), side(y));
            square.unwrap_or_else(|| panic!("on the map"))
        });
        assert!(squares.iter().all(|square| !loud.holds(*square)), "its way");
    }

    /// A post at the middle with `scouts` at it that has heard one noise, number 7, from
    /// the square far off that is answered too.
    fn a_post_that_heard(scouts: usize) -> (World, BeaconId, Vec<usize>, Square) {
        let mut world = a_world();
        let ([ax, ay], [bx, by]) = (core(&world, OURS), core(&world, SeatId::new(1)));
        let at = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        let post = stake(&mut world, at, MandateKind::Survey);
        world.set_scouts(post, 0);
        let here = world.standing_point([at[0], at[1], 0]);
        let rows = (0..scouts).map(|_| scout(&mut world, post, here)).collect();
        let runner = pushed(world, 20);
        let mut save =
            Snapshot::capture(runner.world()).unwrap_or_else(|error| panic!("a save: {error}"));
        let square = runner.world().square_of(world_point(runner.world(), at));
        let square = square.unwrap_or_else(|| panic!("on the map"));
        let heard = a_row(&save, Patch::only(square), Patch::EMPTY);
        let at = save.beacon_id.iter().position(|id| *id == post.raw());
        let at = at.and_then(|at| u32::try_from(at).ok());
        save.ears.next = 100;
        save.ears.groups = vec![(
            at.unwrap_or_else(|| panic!("a row")),
            post.raw(),
            vec![heard],
        )];
        (restored(&save), post, rows, square)
    }

    fn world_point(world: &World, [x, y]: [i32; 2]) -> [Fx; 3] {
        world.standing_point([x + 40, y, 0])
    }

    /// The scout in `row` as a decision finds it, on its way to `to`.
    fn on_its_way(world: &World, post: BeaconId, row: usize, to: [Fx; 3]) -> Scout {
        let here = world.units().positions().get(row).copied();
        Scout {
            seat: OURS,
            party: Party::Stake(post),
            row,
            here: here.unwrap_or_else(|| panic!("a place")),
            to,
        }
    }

    /// Whether the group's gathered scratch says that noise 7 was looked at at `square`.
    fn mates_know(world: &mut World, square: Square) -> bool {
        let group = world.take_group_scratch();
        let mut looks = group.looks.iter();
        let known = looks.any(|(noise, looked)| *noise == 7 && looked.holds(square));
        world.put_group_scratch(group);
        known
    }

    /// What a scout gives up on its way the mates decided after it know in the same
    /// decision, whether it was shut in or found a gun over the place.
    #[test]
    fn what_a_scout_gives_up_its_mates_know_at_once() {
        let (mut world, post, rows, square) = a_post_that_heard(2);
        let row = rows.first().copied().unwrap_or_else(|| panic!("a scout"));
        let to = super::middle_of(&world, OURS, square);
        let scout = on_its_way(&world, post, row, to);
        let gathered = |world: &mut World| {
            let mut group = world.take_group_scratch();
            let picture = world.picture_of_party(Party::Stake(post));
            let picture = picture.unwrap_or_else(|| panic!("it stands"));
            group.gather(world, (OURS, picture), &());
            world.put_group_scratch(group);
        };
        gathered(&mut world);
        assert!(!mates_know(&mut world, square));
        let mut shut = world.clone();
        gathered(&mut shut);
        give_up(&mut shut, row, 7);
        assert!(mates_know(&mut shut, square), "shut in");
        let gun = (to, crate::math::fixed::Sq::of_radius(Fx::from_voxels(4)));
        let look = next_look(&mut world, scout, Some(7), &[gun], &());
        assert_eq!(look, None);
        assert!(mates_know(&mut world, square), "a gun over it");
    }

    /// `scout` asking on its turn, with nobody else out and no gun known.
    fn asking<'a>(world: &World, scout: Scout, group: &'a GroupScratch) -> Asked<'a> {
        let holder = world.holder_of_unit_row(scout.row);
        Asked {
            scout,
            holder: holder.unwrap_or_else(|| panic!("a holder")),
            threats: &[],
            group,
            mates: Mates {
                row: scout.row,
                taken: Patch::EMPTY,
                yields: false,
                before: None,
            },
            is_led: false,
            gave_up: false,
            search: crate::ears::Search::default(),
            is_its_turn: true,
            stamp: None,
        }
    }

    /// The world, and a scout of a Stake's on its turn, out to nothing, that began to weigh
    /// `begun` in a turn before.
    fn on_its_turn(begun: impl Fn(Square) -> Weighing) -> (World, Scout) {
        let (mut world, post, rows, square) = a_post_that_heard(1);
        let row = rows.first().copied().unwrap_or_else(|| panic!("a scout"));
        let search = Search {
            waiting: true,
            weighing: begun(square),
            ..Search::default()
        };
        world.set_search(row, &search);
        world.give_a_turn(row);
        let to = world.standing_point([100, 100, 0]);
        let scout = on_its_way(&world, post, row, to);
        (world, scout)
    }

    /// What a scout began to weigh and others have taken since is begun anew behind its
    /// mates, in a later turn: none can keep the others waiting that way. What it began
    /// and still may go to it goes on with.
    #[test]
    fn a_choice_that_came_to_nothing_costs_the_turn() {
        let other = Square::from_raw(3);
        let only = |square: Square| Weighing {
            left: Patch::only(square),
            ..Weighing::NONE
        };
        for (is_open, begins) in [(false, false), (true, true)] {
            let (mut world, scout) = on_its_turn(|open| only(if is_open { open } else { other }));
            let look = next_look(&mut world, scout, None, &[], &());
            let search = world.search_of(scout.row);
            assert!(look.is_none() && search.waiting, "{search:?}");
            assert_eq!(search.weighing.best.is_some(), begins, "{search:?}");
            assert_eq!(search.weighing.is_over(), !begins, "{search:?}");
        }
    }

    /// Where all there is was refused before, a scout asks for the one refused longest
    /// ago, not for the lowest.
    #[test]
    fn of_places_refused_a_scout_asks_for_the_oldest() {
        let (world, post, rows, high) = a_post_that_heard(1);
        let row = rows.first().copied().unwrap_or_else(|| panic!("a scout"));
        let low = Square::from_raw(high.raw().saturating_sub(1));
        let mut save = Snapshot::capture(&world).unwrap_or_else(|error| panic!("{error}"));
        let heard = save.ears.groups.first_mut().and_then(|of| of.2.first_mut());
        heard.unwrap_or_else(|| panic!("a noise")).4 =
            Patch::only(low).joined(Patch::only(high)).words();
        for order in [[low, high], [high, low]] {
            let mut world = restored(&save);
            let mut search = Search::default();
            for square in order {
                search.refused.refuse(square);
            }
            search.refused.grow_old();
            world.set_search(row, &search);
            world.give_a_turn(row);
            let to = world.standing_point([100, 100, 0]);
            let scout = on_its_way(&world, post, row, to);
            assert_eq!(next_look(&mut world, scout, None, &[], &()), None);
            let best = world.search_of(row).weighing.best;
            assert_eq!(best.map(|(square, _)| square), order.first().copied());
        }
    }

    /// A gun at the column `[x, y]` that reaches four columns.
    fn a_gun(world: &World, [x, y]: [i32; 2]) -> super::Gun {
        let reach = crate::math::fixed::Sq::of_radius(Fx::from_voxels(4));
        (world.standing_point([x, y, 0]), reach)
    }

    /// The way home is asked a turn before the scout sets out. Where what it was asked by
    /// stands, the scout goes; where that changed, it is asked once more; where it changed
    /// again, or a gun is over it now, the square is refused. It goes by no old answer.
    #[test]
    fn a_way_home_that_changed_is_asked_again_once() {
        let (world, at_home) = on_its_turn(|square| Weighing {
            left: Patch::only(square),
            ..Weighing::NONE
        });
        let row = at_home.row;
        let left = world.search_of(row).weighing.left;
        let square = left.squares().next().unwrap_or_else(|| panic!("one"));
        let home = world.home_place(row).unwrap_or_else(|| panic!("a home"));
        let to = column_of(super::middle_of(&world, OURS, square));
        // It asks from the far side of the place, and off to one side: a gun by its home is
        // over the way home alone.
        let ([hx, hy], [x, y]) = (column_of(home), to);
        let here = world.standing_point([2 * x - hx, 2 * y - hy, 0]);
        let scout = Scout { here, ..at_home };
        let begun = world.clone();
        let turn = |world: &mut World, guns: &[super::Gun]| {
            world.give_a_turn(row);
            let mut group = world.take_group_scratch();
            group.clear();
            world.put_group_scratch(group);
            let look = next_look(world, scout, None, guns, &());
            (look, world.search_of(row))
        };
        let priced = |guns: &[super::Gun]| {
            let mut world = begun.clone();
            let (look, search) = turn(&mut world, guns);
            assert!(look.is_none() && search.waiting, "{search:?}");
            let back = search.weighing.back;
            (world, back.unwrap_or_else(|| panic!("priced: {search:?}")))
        };
        let (asked, back) = priced(&[]);
        assert!(!back.is_second && back.ticks > 0, "{back:?}");
        let goes = |world: &World, guns: &[super::Gun]| {
            let (look, search) = turn(&mut world.clone(), guns);
            assert_eq!(
                look.is_some(),
                !search.waiting && search.refused.all().is_empty()
            );
            assert_eq!(
                look.is_none(),
                search.refused.now().holds(square) || search.waiting
            );
            look == Some(Look::Go(7, super::middle_of(world, OURS, square)))
        };
        assert!(goes(&asked, &[]), "nothing changed");
        let far = a_gun(&world, [hx - (x - hx), hy - (y - hy)]);
        assert!(
            goes(&asked, &[far]),
            "a gun that reaches no column of the way"
        );
        // Over its home: with the way home as it was saved it would have set out.
        let over = a_gun(&world, [hx, hy]);
        let (look, search) = turn(&mut asked.clone(), &[over]);
        assert_eq!(look, None);
        assert!(search.refused.now().holds(square), "{search:?}");
        // Two places for a gun that may be over the way, by the box about it, and is not.
        let beside =
            |n: i32| (0..40).map(move |off| [hx + ((x - hx) * n).div_euclid(8), y - 20 + off]);
        let beside = (0..=8).flat_map(beside);
        let beside: Vec<super::Gun> = beside
            .map(|at| a_gun(&world, at))
            .filter(|gun| {
                let (_, search) = turn(&mut asked.clone(), &[*gun]);
                search.weighing.back.is_some_and(|back| back.is_second)
            })
            .collect();
        let ([one, .., other], true) = (&beside[..], beside.len() > 1) else {
            panic!("the way home has room beside it: {beside:?}");
        };
        let mut again = asked.clone();
        let (look, search) = turn(&mut again, &[*one]);
        assert!(
            look.is_none() && search.waiting,
            "it asks again: {search:?}"
        );
        assert!(goes(&again, &[*one]), "and goes, as that stands");
        let (look, search) = turn(&mut again, &[*other]);
        assert_eq!(look, None);
        let refused = search.refused.now().holds(square) && search.weighing.is_over();
        assert!(refused, "it asks no third time: {search:?}");
    }

    /// The columns a walk is said to lie in hold every one it passes, where it goes round
    /// something too.
    #[test]
    fn a_walk_lies_in_the_columns_told() {
        let (mut world, post, rows, _) = a_post_that_heard(1);
        let row = rows.first().copied().unwrap_or_else(|| panic!("a scout"));
        let to = world.standing_point([100, 100, 0]);
        let scout = on_its_way(&world, post, row, to);
        let group = GroupScratch::default();
        let asked = asking(&world, scout, &group);
        let mut round = 0;
        for square in (0..=255).step_by(9).map(Square::from_raw) {
            let ends = (scout.here, super::middle_of(&world, OURS, square));
            let (Some((_, columns)), _) = asked.served(&mut world, ends, &()) else {
                continue;
            };
            let (from, to) = (column_of(ends.0), column_of(ends.1));
            let passed = world.with_scratch(|world, scratch| {
                let graph = world.graph(OURS).unwrap_or_else(|| panic!("ground"));
                let [from, to] = [from, to].map(|[x, y]| graph.surface.node_of(x, y));
                let pair = from.zip(to).unwrap_or_else(|| panic!("on the map"));
                let mut passed = Vec::new();
                let walked = super::walk_that_meets(&graph, scratch, pair, |node| {
                    passed.push(graph.surface.coord_of(node));
                    false
                });
                assert!(walked.is_ok());
                passed
            });
            assert!(!passed.is_empty());
            assert!(passed.iter().all(|(x, y)| columns.contains(*x, *y)));
            let is_between = |at: i32, one: i32, two: i32| at >= one.min(two) && at <= one.max(two);
            round +=
                usize::from(!passed.iter().all(|(x, y)| {
                    is_between(*x, from[0], to[0]) && is_between(*y, from[1], to[1])
                }));
        }
        assert!(round > 0, "one goes round something");
    }

    /// A way home is priced by where home is, the ground told of and the guns that may
    /// reach it, seen or remembered and in whatever order, and by nothing else.
    #[test]
    fn a_way_home_holds_for_what_it_was_priced_by() {
        let (world, post, rows, _) = a_post_that_heard(1);
        let row = rows.first().copied().unwrap_or_else(|| panic!("a scout"));
        let home = world.standing_point([100, 100, 0]);
        let scout = on_its_way(&world, post, row, home);
        let columns = crate::tables::ColumnBox::new([100, 100], [140, 120]);
        let columns = columns.unwrap_or_else(|| panic!("a box"));
        let by = |home: [Fx; 3], seen: &[super::Gun], known: &[super::Gun], ground: u64| {
            let mut group = GroupScratch {
                ground,
                ..GroupScratch::default()
            };
            for gun in known {
                group.guns.push(*gun);
            }
            let asked = Asked {
                threats: seen,
                ..asking(&world, scout, &group)
            };
            asked.home_by(home, columns)
        };
        let [one, two, off] = [[120, 122], [98, 100], [120, 126]].map(|at| a_gun(&world, at));
        let held = by(home, &[one, two], &[], 1);
        for (what, same) in [
            ("in another order", by(home, &[two, one], &[], 1)),
            ("one out of sight", by(home, &[two], &[one], 1)),
            ("one seen and remembered", by(home, &[one, two], &[one], 1)),
            (
                "one that reaches it nowhere",
                by(home, &[one, off, two], &[off], 1),
            ),
        ] {
            assert_eq!(same, held, "{what}");
        }
        let elsewhere = world.standing_point([101, 100, 0]);
        for (what, changed) in [
            ("a gun the less", by(home, &[one], &[], 1)),
            (
                "a gun the more",
                by(home, &[one, two], &[a_gun(&world, [139, 110])], 1),
            ),
            ("other ground", by(home, &[one, two], &[], 2)),
            ("another home", by(elsewhere, &[one, two], &[], 1)),
        ] {
            assert_ne!(changed, held, "{what}");
        }
    }

    /// Whether a gun is over the route a scout holds is told by the ground its seat was
    /// told of: deep ground dug under the route since does not take it out of the reach.
    #[test]
    fn a_gun_is_over_a_held_route_by_the_ground_told_of() {
        let mut world = a_world_of(600_000);
        let ([ax, ay], [bx, by]) = (core(&world, OURS), core(&world, SeatId::new(1)));
        let [x, y] = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        let post = stake(&mut world, [x, y], MandateKind::Survey);
        world.set_scouts(post, 0);
        let here = world.standing_point([x, y, 0]);
        let row = scout(&mut world, post, here);
        let end = |v: i32| i16::try_from(v).unwrap_or_else(|error| panic!("{error}"));
        let area = [[end(x + 80), end(y)], [end(x + 88), end(y + 8)]];
        let area = crate::tables::ColumnBox::new(area[0], area[1]);
        let area = area.unwrap_or_else(|| panic!("an area"));
        let added = world.add_area(post, crate::tables::AreaKind::Probe, here, area);
        added.unwrap_or_else(|error| panic!("{error:?}"));
        let mut runner = pushed(world, 40);
        let unit = u32::try_from(row).unwrap_or_else(|error| panic!("{error}"));
        let left = |world: &World| -> Vec<[i32; 2]> {
            let from = crate::math::index::row(world.router().route_cursor(unit));
            let route = world.router().route(unit).iter().skip(from);
            let columns = route.map(|node| world.surface().coord_of(*node));
            columns.map(|(x, y)| [x, y]).collect()
        };
        let route = left(runner.world());
        let far = |[cx, _]: &&[i32; 2]| *cx > x + 50 && *cx < x + 60;
        let [cx, cy] = *route
            .iter()
            .find(far)
            .unwrap_or_else(|| panic!("{route:?}"));
        let gun = {
            let at = world_at(runner.world(), [cx, cy + 6]);
            let [.., z] = world_at(runner.world(), [cx, cy]);
            ([at[0], at[1], z], Sq::of_radius(Fx::from_voxels(8)))
        };
        let is_over = |world: &World| {
            let to = world.units().destinations().get(row).copied();
            let to = to.unwrap_or_else(|| panic!("on its way"));
            let scout = on_its_way(world, post, row, to);
            let group = GroupScratch::default();
            let asked = Asked {
                threats: &[gun],
                ..asking(world, scout, &group)
            };
            assert!(!asked.is_under_a_gun(to), "where it goes is clear of it");
            asked.goes_under_a_gun(world, &())
        };
        assert!(is_over(runner.world()));
        for [x, y] in route.iter().filter(|[x, y]| {
            let [dx, dy] = [x - cx, y - cy - 6];
            dx * dx + dy * dy <= 64
        }) {
            let top = runner.world().voxels().top_solid_z(*x, *y);
            let top = top.unwrap_or_else(|| panic!("ground"));
            for z in top - 9..=top {
                let edit = crate::voxels::VoxelEdit::Set {
                    at: [*x, *y, z],
                    material: crate::voxels::Material::AIR,
                    by: None,
                };
                let dug = runner.world_mut().request_voxel_edit(edit);
                dug.unwrap_or_else(|error| panic!("{error:?}"));
            }
        }
        for _ in 0..3 {
            let ran = runner.step().unwrap_or_else(|error| panic!("{error}"));
            assert!(ran.is_some(), "still in the Push");
        }
        let world = runner.world();
        assert!(left(world).contains(&[cx, cy]), "it holds the route");
        let clear = left(world)
            .iter()
            .all(|at| Sq::between(gun.0, world_at(world, *at)) > gun.1);
        assert!(clear, "the gun reaches none of the route as it is");
        assert!(is_over(world), "nobody told the seat");
    }

    /// The standing place at a column as the ground is.
    fn world_at(world: &World, [x, y]: [i32; 2]) -> [Fx; 3] {
        world.standing_point([x, y, 0])
    }

    /// The box leaves out no gun that reaches a column of it.
    #[test]
    fn a_gun_that_reaches_a_column_of_a_box_may_reach_the_box() {
        let reach = crate::math::fixed::Sq::of_radius(Fx::from_voxels(12));
        let (low, high) = ([20, 30], [34, 33]);
        let (mut near, mut far) = (0, 0);
        for (x, y) in (0..60).flat_map(|x| (0..60).map(move |y| (x, y))) {
            let gun = [x, y, 9].map(Fx::from_voxels);
            let reaches = (20..=34)
                .flat_map(|x| (30..=33).map(move |y| (x, y)))
                .any(|(x, y)| {
                    crate::math::fixed::Sq::between(gun, [x, y, 9].map(Fx::from_voxels)) <= reach
                });
            assert_eq!(
                super::may_reach(gun, reach, (low, high)),
                reaches,
                "{x} {y}"
            );
            near += u32::from(reaches);
            far += u32::from(!reaches);
        }
        assert!(near > 100 && far > 100);
    }

    /// One that is out and waits for its turn stays where it is, but under a gun known of
    /// and where it must start home by now.
    #[test]
    fn a_scout_waits_where_it_stands_unless_it_may_not() {
        let (world, post, rows, _) = a_post_that_heard(1);
        let row = rows.first().copied().unwrap_or_else(|| panic!("a scout"));
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        let mut waits = |to_the_end: bool, guns: &[super::Gun]| {
            // Until only the slack of a trip is left.
            while to_the_end
                && super::slack(runner.world()) < i64::from(super::ticks_left(runner.world()))
            {
                let ran = runner.step().unwrap_or_else(|error| panic!("{error}"));
                assert!(ran.is_some(), "still in the Push");
            }
            let world = runner.world();
            let scout = on_its_way(world, post, row, world.standing_point([40, 40, 0]));
            let group = GroupScratch::default();
            let mut asked = Asked {
                threats: guns,
                ..asking(world, scout, &group)
            };
            (asked.wait(world, None), asked.wait(world, Some(7)))
        };
        let near = crate::math::fixed::Sq::of_radius(Fx::from_voxels(400));
        assert_eq!(waits(false, &[]), (None, Some(Look::Hold(7))));
        let gun = ([Fx::from_voxels(60); 3], near);
        assert_eq!(waits(false, &[gun]), (None, Some(Look::Wait(7))), "a gun");
        assert_eq!(waits(true, &[]), (None, Some(Look::Wait(7))), "too late");
    }

    /// The cells gathered at once are those that [`crate::survey::claimed`] says of one
    /// by one, for each scout of a Stake on ground nobody explored.
    #[test]
    fn the_cells_gathered_are_the_cells_claimed() {
        let mut world = a_world_of(600_000);
        let ([ax, ay], [bx, by]) = (core(&world, OURS), core(&world, SeatId::new(1)));
        let [x, y] = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        let post = stake(&mut world, [x, y], MandateKind::Survey);
        world.set_scouts(post, 0);
        let here = world.standing_point([x, y, 0]);
        let rows: Vec<usize> = (0..4).map(|_| scout(&mut world, post, here)).collect();
        let end = |v: i32| i16::try_from(v).unwrap_or_else(|error| panic!("{error}"));
        let area =
            crate::tables::ColumnBox::new([end(x - 40), end(y - 40)], [end(x + 40), end(y + 40)]);
        let area = area.unwrap_or_else(|| panic!("an area"));
        let by = world.standing_point([x, y, 0]);
        let added = world.add_area(post, crate::tables::AreaKind::Probe, by, area);
        added.unwrap_or_else(|error| panic!("{error:?}"));
        let party = Party::Stake(post);
        let mut runner = pushed(world, 20);
        let (mut held, mut carried) = (0, 0);
        let empty = a_world_of(600_000).take_cell_claims();
        for _ in 0..120 {
            for _ in 0..13 {
                let ran = runner.step().unwrap_or_else(|error| panic!("{error}"));
                assert!(ran.is_some(), "still in the Push");
            }
            let world = runner.world();
            let mut claims = world.clone().take_cell_claims();
            assert_eq!(claims, empty, "between decisions");
            let tally = Tally::default();
            for row in &rows {
                carried += world.explored_by(*row).count();
                claims.gather(world, (party, *row), &tally);
                for area in crate::survey::probe_areas(world, party) {
                    for (cell, ..) in crate::survey::cells_of(area) {
                        let is_held = claims.holds(world, cell);
                        assert_eq!(is_held, crate::survey::claimed(world, party, *row, cell));
                        held += usize::from(is_held);
                    }
                }
            }
            // What the four carry is read once for them all, and of each its mates before it.
            assert!(tally.0.get() <= 4 + 3 + 2 + 1, "{tally:?}");
        }
        assert!(held > 100 && carried > 2, "{held} {carried}");
    }

    /// Counts the rows read.
    #[derive(Debug, Default)]
    struct Tally(core::cell::Cell<usize>);

    impl crate::seams::Meter for Tally {
        fn rows(&self, rows: usize) {
            self.0.set(self.0.get().saturating_add(rows));
        }

        fn measured(&self, _units: Result<u64, crate::seams::Unmeasured>) {}
    }

    /// The square told over several turns is the one whose served walk costs least of
    /// all, ties to the lowest, and no turn begins a walk past its work.
    #[test]
    fn the_soonest_told_over_turns_is_the_soonest_of_all() {
        let (mut world, post, rows, _) = a_post_that_heard(1);
        let row = rows.first().copied().unwrap_or_else(|| panic!("a scout"));
        let to = world.standing_point([100, 100, 0]);
        let scout = on_its_way(&world, post, row, to);
        let group = GroupScratch::default();
        let mut asked = asking(&world, scout, &group);
        let mut most_turns = 0;
        for step in [1, 7, 19, 31, 53, 87] {
            // Twelve of the squares there are, spread otherwise each time.
            let squares = (0..12_u8).map(|n| Square::from_raw(n.wrapping_mul(step)));
            let squares = squares.fold(Patch::EMPTY, |all, one| all.joined(Patch::only(one)));
            let mut walks = Vec::new();
            for square in squares.squares() {
                let ends = (scout.here, super::middle_of(&world, OURS, square));
                if let (Some((walk, _)), work) = asked.served(&mut world, ends, &()) {
                    walks.push((walk.clear, square.raw(), work));
                }
            }
            let least = walks.iter().min().map(|(_, square, _)| *square);
            let dearest = walks.iter().map(|(.., work)| *work).max().unwrap_or(0);
            let mut weighing = Weighing {
                best: None,
                left: squares,
                back: None,
            };
            let mut turns = 1;
            let found = loop {
                let before = world.with_scratch(|_, scratch| crate::targeting::popped(scratch));
                let told = asked.weigh(&mut world, weighing, &());
                let spent = world
                    .with_scratch(|_, scratch| crate::targeting::popped_since(before, scratch));
                let spent = spent.unwrap_or_else(|_| panic!("counted"));
                assert!(spent < WORK_A_TURN + dearest, "{spent} in a turn");
                match told {
                    Weighed::Soonest(found, _) => break Some(found.raw()),
                    Weighed::NoWay => break None,
                    Weighed::NotYet(next) => weighing = next,
                }
                turns += 1;
            };
            assert_eq!(found, least, "of {walks:?}");
            most_turns = most_turns.max(turns);
        }
        assert!(most_turns > 3, "{most_turns}");
    }

    /// What was refused is held by every gun known, seen or remembered, by the ground, and
    /// by the square the scout stands in, and by nothing else.
    #[test]
    fn a_refusal_holds_for_what_the_scout_knew_and_where_it_stood() {
        let (world, post, rows, _) = a_post_that_heard(1);
        let row = rows.first().copied().unwrap_or_else(|| panic!("a scout"));
        let place = |x: i32, y: i32| world.standing_point([x, y, 0]);
        let scout = on_its_way(&world, post, row, place(100, 100));
        let reach = crate::math::fixed::Sq::of_radius(Fx::from_voxels(4));
        let stamp = |here: [Fx; 3], seen: &[super::Gun], known: &[super::Gun], ground: u64| {
            let mut group = GroupScratch {
                ground,
                ..GroupScratch::default()
            };
            for gun in known {
                group.guns.push(*gun);
            }
            let mut asked = Asked {
                threats: seen,
                ..asking(&world, Scout { here, ..scout }, &group)
            };
            asked.stamp(&world)
        };
        let ([here, beside, off], gun) =
            ([(100, 100), (101, 100), (120, 100)], (place(80, 80), reach));
        let [here, beside, off] = [here, beside, off].map(|(x, y)| place(x, y));
        let [square, same, other] = [here, beside, off].map(|at| world.square_of(at));
        assert!(square == same && square != other);
        let held = stamp(here, &[], &[], 1);
        assert_eq!(stamp(beside, &[], &[], 1), held, "a step in the square");
        for (what, changed) in [
            ("from elsewhere", stamp(off, &[], &[], 1)),
            ("a gun seen", stamp(here, &[gun], &[], 1)),
            ("a gun remembered", stamp(here, &[], &[gun], 1)),
            ("other ground", stamp(here, &[], &[], 2)),
        ] {
            assert_ne!(changed, held, "{what}");
        }
    }
}
