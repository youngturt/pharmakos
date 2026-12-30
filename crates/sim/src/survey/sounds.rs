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
//! tell the soonest of several places ([`WORK_A_TURN`]), and one for the walk to it and
//! home. A square with no clear
//! way there and home is refused, and is not asked again while the scout knows of the same
//! guns and the same ground and stands in the same square ([`Search`]). After that it may
//! be, but only once the scout has asked for all it never asked for, and the one refused
//! longest ago first. What the others of a group are about is gathered once a decision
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
    Known, Pick, REPRICE_DECISIONS, armed_reach, bound_ticks, claimed, each_cell, goes_out,
    threatened, ticks_left,
};
use crate::air::{Patch, Square};
use crate::attack::Party;
use crate::ears::{Heard, ROUND_TICKS, Search, Weighing};
use crate::math::fixed::{Fx, Sq};
use crate::pathing::Speed;
use crate::pathing::estimate::{ServedWalk, WalkError, ticks_of, walk_that_meets};
use crate::picture::Holder;
use crate::reserved::Reserved;
use crate::sight::Sensor;
use crate::tables::{NEVER_ATTACKED, SeatId, UnitKind};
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
type Gun = ([Fx; 3], Sq);

/// The middle column of `square`, where a machine on it stands.
fn middle_of(world: &World, square: Square) -> [Fx; 3] {
    let (x, y) = world.rules().squares().middle(square);
    world.standing_point([x, y, 0])
}

/// The Survey scout in unit row `row` has looked at each square it stands in the middle
/// of, or whose middle its `sensor` sees.
pub(super) fn look_about(world: &mut World, sensor: &Sensor, row: usize) {
    let Some(holder) = world.holder_of_unit_row(row) else {
        return;
    };
    let open = world
        .heard_by(holder)
        .iter()
        .fold(Patch::EMPTY, |open, heard| open.joined(heard.unlooked()));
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
        let [x, y, _] = middle_of(world, *square);
        crate::programs::within(sensor.centre, [x, y, z], reach)
            || sensor.sees_ground(world.land().heights, x.floor_voxels(), y.floor_voxels())
    });
    let seen = seen.fold(Patch::EMPTY, |seen, square| {
        seen.joined(Patch::only(square))
    });
    if !seen.is_empty() {
        world.looked_at(holder, seen);
    }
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
pub(super) fn carries_looks(world: &World, carried: Holder, picture: Holder) -> bool {
    let rows = world.heard_by(carried);
    let room = crate::math::index::row(world.rules().sensing().unit_ear_room.get());
    rows.iter()
        .filter(|heard| !heard.looked.is_empty())
        .any(|heard| {
            let news = match world.heard_of(picture, heard.noise) {
                Some(known) => !heard.looked.crossed(known.unlooked()).is_empty(),
                None => true,
            };
            news && rows
                .iter()
                .filter(|other| other.rank() > heard.rank())
                .count()
                < room
        })
}

/// What a scout does about where guns were heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Look {
    /// It goes there, for this noise.
    Go(u32, [Fx; 3]),
    /// It is out to this noise still, and waits for its turn to ask the way on
    /// ([`World::deal_walks`]). Until then it does what it would with nothing heard.
    Wait(u32),
}

/// Where `scout` goes to look, and the noise it goes for: on to the square it is on its
/// way to for `claim`, the noise it went for; then to the rest of that patch; then to
/// the freshest tight patch open to it. `None` where there is none, or none yet.
///
/// On its way it is held to the route it has, and no walk is priced. For a new square
/// one way there and one home are, in the scout's turn ([`World::deal_walks`]). What it is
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
    group.know_the_guns(world, holder);
    let mut asked = Asked {
        scout,
        holder,
        threats,
        group: &group,
        mates: group.mates_of(world, scout, claim, holder == picture),
        search,
        is_its_turn,
        stamp: None,
    };
    let answer = asked.go_on(world, claim, meter);
    let search = Search {
        weighing: if asked.search.waiting {
            asked.search.weighing
        } else {
            Weighing::NONE
        },
        ..asked.search
    };
    world.set_search(scout.row, &search);
    // It may have given a patch up just now.
    group.learn(world.heard_by(holder));
    world.put_group_scratch(group);
    answer
}

/// The scout in unit row `row`, of `party`, is out to another noise than it was, or to
/// none: those of its group decided after it know.
pub(super) fn tell_the_others(world: &mut World, row: usize, party: Party) {
    let mut group = world.take_group_scratch();
    if group.of.is_some() && group.of == world.picture_of_party(party) {
        group.leaves(row);
        if let Some(out) = Out::of(world, row, party) {
            let at = group
                .out
                .partition_point(|of| (of.noise, of.row) < (out.noise, out.row));
            group.out.insert(at, out);
        }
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
            .saturating_mul(room(rooms.of_a_unit))
            .saturating_add(room(rooms.beacons).saturating_mul(room(rooms.of_a_group)))
            .saturating_add(room(rooms.of_a_seat));
        GroupScratch {
            looks: Reserved::with_capacity(rows),
            out: Reserved::with_capacity(room(rooms.units)),
            parties: Reserved::with_capacity(room(rooms.units)),
            told: Reserved::with_capacity(room(rooms.beacons).saturating_add(1)),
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
            let looked = world.heard_by(holder).iter();
            let looked = looked.filter(|heard| !heard.looked.is_empty());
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

    /// The scout in unit row `row` is out to nothing: it is being decided.
    fn leaves(&mut self, row: usize) {
        self.out.retain(|out| out.row != row);
    }

    /// A scout of the group is done with what `rows` say was looked at.
    fn learn(&mut self, rows: &[Heard]) {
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
        self.guns.clear();
        let guns = &mut self.guns;
        world.for_each_look(holder, |look| {
            if let Some(reach) = armed_reach(world, &look) {
                guns.push((look.at, reach));
            }
        });
    }

    /// What the others leave `scout`, which is out to `claim`; `told` where it stands
    /// where its group tells it so.
    ///
    /// Of two out to one noise or one square, as two groups that joined may have sent,
    /// the one of the lower row goes on as if the other were not, and the other lets it
    /// go once it is told. A row is used again, so the lower may be either's, the older's
    /// or the younger's: it only has to be one of the two that both agree on.
    fn mates_of(&self, world: &World, scout: Scout, claim: Option<u32>, told: bool) -> Mates {
        let mut mates = Mates {
            taken: Patch::EMPTY,
            another: false,
            alone: self
                .parties
                .iter()
                .all(|(party, scouts)| *party != scout.party || *scouts <= 1),
            yields: false,
            before: claim.map(|noise| (scout.row, noise, scout.to)),
        };
        for out in &self.out {
            mates.another |= out.party == scout.party;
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
        if to_it.any(|out| !mates.gives_way(world, out)) {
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
    /// The squares of every patch another is out to.
    taken: Patch,
    /// Whether one that is out to a patch is of the scout's own Stake.
    another: bool,
    /// Whether the scout is the only one of its Stake's that goes out.
    alone: bool,
    /// Whether the scout leaves the noise it is out to to another.
    yields: bool,
    /// The scout's row, the noise it is out to and the square it was sent to.
    before: Option<(usize, u32, [Fx; 3])>,
}

impl Mates {
    /// Whether `out` is out to the noise the scout is out to, or to the same square.
    fn meets(&self, world: &World, out: &Out) -> bool {
        self.before.is_some_and(|(_, noise, to)| {
            out.noise == noise || world.units().destinations().get(out.row) == Some(&to)
        })
    }

    /// Whether `out` is the one of the two to let it go.
    fn gives_way(&self, world: &World, out: &Out) -> bool {
        self.before.is_some_and(|(row, ..)| row < out.row) && self.meets(world, out)
    }
}

/// How far [`Asked::weigh`] came in a turn.
enum Weighed {
    /// The soonest, with none of the turn's work done.
    Soonest(Square),
    /// It goes on in the next turn.
    NotYet(Weighing),
    /// There was a way to none of them, and each was refused.
    NoWay,
}

/// How much counted work a scout's turn does telling which of several squares it walks to
/// soonest before it leaves the next walk to the next turn.
///
/// PLACEHOLDER: 2000 pops of a turn's choice — main session, at hardening, with the tick's budgets.
const WORK_A_TURN: u64 = 2_000;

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
    /// What it was refused, and whether it waits for its turn.
    search: Search,
    /// Whether it may ask one way still.
    is_its_turn: bool,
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
            let on_its_way = heard
                .unlooked()
                .squares()
                .any(|square| middle_of(world, square) == to);
            if on_its_way {
                if self.goes_under_a_gun(world, meter) {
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
        let left = kept.map(|heard| self.left(world, &heard));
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
    /// that, to the one it was refused longest ago. Past its turn, or after a refusal, it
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
                self.search.waiting = true;
                return noise.map(Look::Wait);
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
            if !swept {
                swept = true;
                let shut = self.plainly_shut(world, all);
                if !shut.is_empty() {
                    self.refuse(world, shut);
                    continue;
                }
            }
            // Those it began to tell apart stand though fresher guns were heard since:
            // a turn does a part of it, and in a battle the freshest are others each time.
            let may = all.less(asked);
            let mut weighing = self.search.weighing.among(may);
            if weighing.is_over() {
                weighing.left = new;
            }
            self.search.weighing = Weighing::NONE;
            let next = if weighing.is_over() {
                self.search.refused.oldest(all)?
            } else {
                match self.weigh(world, weighing, meter) {
                    Weighed::Soonest(next) => next,
                    Weighed::NotYet(weighing) => {
                        self.search.weighing = weighing;
                        self.search.waiting = true;
                        return noise.map(Look::Wait);
                    }
                    Weighed::NoWay => {
                        self.is_its_turn = false;
                        continue;
                    }
                }
            };
            let to = middle_of(world, next);
            if !self.is_there_and_back(world, to, meter) {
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

    /// Whether the scout may go to look for `heard`: the patch is tight and off its own
    /// group's raids, and the scout was not being hit while it was heard.
    fn may_go(&self, world: &World, heard: &Heard) -> bool {
        heard.patch.count() <= world.rules().sensing().ear_tight_squares.get()
            && heard.patch.crossed(self.group.ways).is_empty()
            && !self.was_hit_during(world, heard)
    }

    /// The hearings the scout may go to look for, with the squares of each left to look
    /// at ([`Asked::left`]) that it was not refused by what it knows still. None with no
    /// square left.
    fn open<'w>(&'w self, world: &'w World) -> impl Iterator<Item = (&'w Heard, Patch)> + 'w {
        let refused = self.search.refused.now();
        world
            .heard_by(self.holder)
            .iter()
            .filter(|heard| self.may_go(world, heard))
            .map(move |heard| (heard, self.left(world, heard).less(refused)))
            .filter(|(_, open)| !open.is_empty())
    }

    /// The squares of `heard` left to look at, whether the scout was refused them or not:
    /// not looked at as far as it knows, and not closed to it by the others.
    fn left(&self, world: &World, heard: &Heard) -> Patch {
        let closed = self.group.closed(world, &self.mates, heard);
        heard.unlooked().less(closed).less(self.mates.taken)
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
    fn is_kept_back<M: crate::seams::Meter + ?Sized>(&self, world: &World, meter: &M) -> bool {
        meter.rows(1);
        let its_turn = self.mates.alone && world.owes_a_cell(self.scout.row);
        if !self.mates.another && !its_turn {
            return false;
        }
        let party = self.scout.party;
        let known = Known {
            seat: self.scout.seat,
            scout: Some(self.scout.row),
        };
        let mut left = false;
        each_cell(
            world,
            known,
            party,
            self.scout.here,
            Pick::Unexplored,
            &mut |_, point| {
                left = left
                    || !threatened(self.threats, point)
                        && !claimed(world, party, self.scout.row, point);
            },
        );
        left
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
            let at = middle_of(world, *square);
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
    /// the way there and home is asked in a turn that priced none.
    fn weigh<M: crate::seams::Meter + ?Sized>(
        &mut self,
        world: &mut World,
        mut weighing: Weighing,
        meter: &M,
    ) -> Weighed {
        let mut work = 0;
        loop {
            let Weighing { best, left } = weighing;
            meter.rows(1);
            let next = left
                .squares()
                .map(|square| (self.least_to(world, square), square))
                .filter(|(least, square)| {
                    best.is_none_or(|(best, cost)| (*least, square.raw()) < (cost, best.raw()))
                })
                // item 62: the key is the square's own number
                .min_by_key(|(least, square)| (*least, square.raw()))
                .map(|(_, square)| square);
            let is_only = best.is_none() && left.count() == 1;
            let found = match (next, best) {
                (None, Some((best, _))) => Some(best),
                (None, None) => return Weighed::NoWay,
                (Some(next), _) => is_only.then_some(next),
            };
            if let Some(found) = found.filter(|_| work == 0) {
                return Weighed::Soonest(found);
            }
            let Some(next) = next.filter(|_| !is_only && work < WORK_A_TURN) else {
                if next.is_none() {
                    weighing.left = Patch::EMPTY;
                }
                return Weighed::NotYet(weighing);
            };
            let to = (self.scout.here, middle_of(world, next));
            let (walk, spent) = self.served(world, to, meter, |at| self.is_under_a_gun(at));
            work = work.saturating_add(spent.max(1));
            weighing.left = left.less(Patch::only(next));
            match walk {
                None => self.refuse(world, Patch::only(next)),
                Some(walk) => {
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
        let [from, to] = [self.scout.here, middle_of(world, square)].map(|at| {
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
        left.iter().any(|node| {
            let (x, y) = world.surface().coord_of(*node);
            self.is_under_a_gun(world.standing_point([x, y, 0]))
        })
    }

    /// Whether the scout walks to `to`, and home from there, by ways that pass no gun
    /// known of, and in time for the Lull, with the slack a list's walk takes
    /// ([`super::list_leaves_time`]).
    fn is_there_and_back<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        to: [Fx; 3],
        meter: &M,
    ) -> bool {
        let here = self.scout.here;
        let Some(out) = self.walk(world, (here, to), meter, |at| self.is_under_a_gun(at)) else {
            return false;
        };
        let back = match world.home_place(self.scout.row) {
            None => Some(0),
            Some(home) => self.walk(world, (to, home), meter, |at| self.is_under_a_gun(at)),
        };
        back.is_some_and(|back| {
            out.saturating_add(back).saturating_add(slack(world)) < i64::from(ticks_left(world))
        })
    }

    /// The ticks of the walk served between two places, at the latest. `None` as
    /// [`Asked::served`] has it.
    fn walk<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        ends: ([Fx; 3], [Fx; 3]),
        meter: &M,
        meets: impl Fn([Fx; 3]) -> bool,
    ) -> Option<i64> {
        let speed = Speed {
            link_ticks: world.link_ticks(),
            ..Speed::of_kind(world.rules(), UnitKind::Scout)
        };
        let walk = self.served(world, ends, meter, meets).0?;
        let clear = ServedWalk {
            cost: walk.clear,
            ..walk
        };
        // No speed walks nowhere, and a walk past a tick count is past any Push.
        ticks_of(clear, speed).ok().flatten().map(i64::from)
    }

    /// The walk served between two places, and the counted work it took to say. `None`
    /// where there is none, or `meets` says yes to a column of it.
    fn served<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        (from, to): ([Fx; 3], [Fx; 3]),
        meter: &M,
        meets: impl Fn([Fx; 3]) -> bool,
    ) -> (Option<ServedWalk>, u64) {
        let seat = self.scout.seat;
        world.with_scratch(|world, scratch| {
            let nodes = [from, to].map(|at| {
                let [x, y] = column_of(at);
                world.surface().node_of(x, y)
            });
            let (Some(graph), [Some(from), Some(to)]) = (world.graph(seat), nodes) else {
                return (None, 0);
            };
            let before = crate::targeting::popped(scratch);
            let walked = walk_that_meets(&graph, scratch, (from, to), |node| {
                let (x, y) = graph.surface.coord_of(node);
                meets(world.standing_point([x, y, 0]))
            });
            let work = crate::targeting::popped_since(before, scratch);
            meter.measured(work);
            let walk = match walked {
                Ok((walk, false)) => Some(walk),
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

/// The slack of a trip there and back.
fn slack(world: &World) -> i64 {
    2 * i64::from(world.decision_ticks()) * i64::from(REPRICE_DECISIONS)
        + 2 * i64::from(world.link_ticks())
}

/// The squares that hold, or lie beside, the way of a raid the group whose picture is
/// `picture` has out ([`crate::attack::raids_of`]): what fires there is most likely the
/// raid. Those whose middle is within one square's side of the straight line from where
/// the raid gathers to what it goes after, its two ends among it.
fn raid_ways(world: &World, picture: Holder) -> Patch {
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

/// The squares where guns were heard over more ground than a scout is sent to, that
/// `scout` knows of nobody having looked at and that are off its group's raids; `None`
/// where there are none.
pub(super) fn loud_ground<M: crate::seams::Meter + ?Sized>(
    world: &World,
    scout: Scout,
    meter: &M,
) -> Option<Patch> {
    if !goes_out(world, scout.row) {
        return None;
    }
    let holder = world.holder_of_unit_row(scout.row)?;
    let tight = world.rules().sensing().ear_tight_squares.get();
    let mut loud = Patch::EMPTY;
    for heard in world.heard_by(holder) {
        meter.rows(1);
        if heard.patch.count() > tight {
            loud = loud.joined(heard.unlooked());
        }
    }
    if loud.is_empty() {
        return None;
    }
    let picture = world.picture_of_party(scout.party)?;
    Some(loud.less(raid_ways(world, picture))).filter(|loud| !loud.is_empty())
}

#[cfg(test)]
mod tests {
    //! Two rules a match shows only by chance: a scout that is only just in time goes
    //! home with what it looked at, and broad patches leave a raid's way out.

    use super::{
        Asked, GroupScratch, Mates, Scout, WORK_A_TURN, Weighed, Weighing, give_up, loud_ground,
        next_look,
    };
    use crate::air::{Patch, Square};
    use crate::attack::{Party, Phase};
    use crate::ears::HeardRow;
    use crate::math::fixed::Fx;
    use crate::seams::MandateKind;
    use crate::snapshot::Snapshot;
    use crate::tables::{BeaconId, PRIORITY_NORMAL, SeatId, UnitKind};
    use crate::{MatchSettings, RulesTable, Runner, World, WorldConfig};

    const OURS: SeatId = SeatId::new(0);

    fn a_world() -> World {
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        World::new(&WorldConfig {
            match_seed: 0x00F1_2E00_C0DE_0001,
            seats: 2,
            rules: RulesTable::load(&path).unwrap_or_else(|error| panic!("{error}")),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![60_000],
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
            super::super::goes_home(&world, row, Party::Stake(post), there)
        };
        assert!(!goes(Patch::EMPTY), "it has nothing to tell");
        assert!(goes(Patch::only(Square::from_raw(9))));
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
        assert_eq!(loud_ground(&world, scout, &()), Some(all), "no raid is out");
        let aim = world.standing_point([bx, by, 0]);
        if let Some(raid) = world.attack_mut().row_mut(raiders) {
            (raid.phase, raid.believed) = (Phase::Launched, Phase::Launched);
            (raid.aim_at, raid.believed_aim) = (aim, aim);
        }
        let loud = loud_ground(&world, scout, &()).unwrap_or_else(|| panic!("more ground"));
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
        let to = super::middle_of(&world, square);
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
                taken: Patch::EMPTY,
                another: false,
                alone: true,
                yields: false,
                before: None,
            },
            search: crate::ears::Search::default(),
            is_its_turn: true,
            stamp: None,
        }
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
                let ends = (scout.here, super::middle_of(&world, square));
                if let (Some(walk), work) = asked.served(&mut world, ends, &(), |_| false) {
                    walks.push((walk.clear, square.raw(), work));
                }
            }
            let least = walks.iter().min().map(|(_, square, _)| *square);
            let dearest = walks.iter().map(|(.., work)| *work).max().unwrap_or(0);
            let mut weighing = Weighing {
                best: None,
                left: squares,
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
                    Weighed::Soonest(found) => break Some(found.raw()),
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
