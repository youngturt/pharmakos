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
//! scouts of the match take turns at that ([`World::deal_walks`]): one to find the
//! soonest of several places, and one for the walk to it and home. A square no clear way
//! goes to is refused, and is not asked again until the scout knows of other guns or
//! other ground, or goes for another noise ([`Search`]). What the others of a group are
//! about is gathered once a decision ([`GroupScratch`]).
//!
//! # What keeps it no worse a scout
//!
//! With nothing heard, nothing here answers anything. One scout goes to a patch for
//! the whole group, and one of a Stake's while that Stake has ground never explored.
//! Where that one is all the Stake has, it scans a cell of that ground between one
//! patch and the next.
//! None goes to guns heard while it was being hit itself, by a way that passes a gun it
//! knows of, where it could not be home before the Lull, or where the group's own raid
//! fights or is on its way to ([`raid_ways`]).

use super::{
    Known, Pick, REPRICE_DECISIONS, armed_reach, bound_ticks, each_cell, goes_out, threatened,
    ticks_left,
};
use crate::air::{Patch, Square};
use crate::attack::Party;
use crate::ears::{Heard, ROUND_TICKS, Search};
use crate::math::fixed::{Fx, Sq};
use crate::pathing::Speed;
use crate::pathing::estimate::{ServedWalk, WalkError, ticks_of, walk_that_meets};
use crate::pathing::soonest::take_soonest;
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
/// one way there and one home are, in the scout's turn ([`World::deal_walks`]). A square
/// refused stays refused ([`crate::ears::Search`]).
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
        chosen: asked.search.chosen.filter(|_| asked.search.waiting),
        ..asked.search
    };
    world.set_search(scout.row, search);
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
    /// go once it is told.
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
        self.forget_old_refusals();
        if let Some(noise) = kept.map(|heard| heard.noise)
            && let Some(look) = self.ask(world, Some(noise), meter)
        {
            return Some(look);
        }
        if self.open(world).next().is_none() || self.is_kept_back(world, meter) {
            return None;
        }
        self.ask(world, None, meter)
    }

    /// Ask the way to the soonest open square of `noise`, the one the scout is out to,
    /// or of the freshest open to it. Past its turn, or after a refusal, it waits for its
    /// next one while any is open.
    fn ask<M: crate::seams::Meter + ?Sized>(
        &mut self,
        world: &mut World,
        noise: Option<u32>,
        meter: &M,
    ) -> Option<Look> {
        let wanted = |heard: &Heard, last: u32| match noise {
            Some(noise) => heard.noise == noise,
            None => heard.last == last,
        };
        loop {
            // The freshest of those open.
            let last = self
                .open(world)
                .map(|(heard, _)| heard)
                .filter(|heard| noise.is_none_or(|noise| heard.noise == noise))
                .map(|heard| heard.last)
                .max()?;
            if !self.is_its_turn {
                self.search.waiting = true;
                return noise.map(Look::Wait);
            }
            let (mut left, mut all) = (Patch::EMPTY, Patch::EMPTY);
            for (heard, open) in self.open(world) {
                meter.rows(1);
                if wanted(heard, last) {
                    left = left.joined(open);
                }
                if noise.is_none_or(|noise| heard.noise == noise) {
                    all = all.joined(open);
                }
            }
            // One found in the turn before stands though fresher guns were heard since.
            let chosen = self.search.chosen.take().filter(|next| all.holds(*next));
            let next = if let Some(next) = chosen {
                next
            } else {
                let Some((next, searched)) = self.soonest(world, left, meter) else {
                    self.refuse(left);
                    continue;
                };
                if searched {
                    // To find it was this turn's work; the walk there is the next one's.
                    self.search.chosen = Some(next);
                    self.search.waiting = true;
                    return noise.map(Look::Wait);
                }
                next
            };
            let to = middle_of(world, next);
            if !self.is_there_and_back(world, to, meter) {
                self.refuse(Patch::only(next));
                self.is_its_turn = false;
                continue;
            }
            // The hearing it is of, the freshest: where two read the same, whichever.
            let found = self
                .open(world)
                .filter(|(heard, open)| {
                    noise.is_none_or(|noise| heard.noise == noise) && open.holds(next)
                })
                .map(|(heard, _)| (core::cmp::Reverse(heard.last), heard.patch, heard.noise))
                .min()
                .map(|(.., noise)| noise)?;
            if noise != Some(found) {
                self.search = Search::default();
            }
            return Some(Look::Go(found, to));
        }
    }

    /// Whether the scout may go to look for `heard`: the patch is tight and off its own
    /// group's raids, and the scout was not being hit while it was heard.
    fn may_go(&self, world: &World, heard: &Heard) -> bool {
        heard.patch.count() <= world.rules().sensing().ear_tight_squares.get()
            && heard.patch.crossed(self.group.ways).is_empty()
            && !self.was_hit_during(world, heard)
    }

    /// The hearings the scout may go to look for, with the squares of each left to look
    /// at: not looked at as far as the scout knows, not closed to it by the others of
    /// its group ([`GroupScratch::closed`]), and not refused. None with no square left.
    fn open<'w>(&'w self, world: &'w World) -> impl Iterator<Item = (&'w Heard, Patch)> + 'w {
        let shut = self.mates.taken.joined(self.search.refused);
        world
            .heard_by(self.holder)
            .iter()
            .filter(|heard| self.may_go(world, heard))
            .map(move |heard| {
                let closed = self.group.closed(world, &self.mates, heard);
                (heard, heard.unlooked().less(closed).less(shut))
            })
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
    /// never explored, that the scout could scan, and either another of the Stake's
    /// scouts is out to a patch already, or this one is all the Stake has and has
    /// scanned nothing since the last patch it went to.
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
            &mut |_, point| left = left || !threatened(self.threats, point),
        );
        left
    }

    /// The guns and the ground the scout goes by, in one number.
    fn stamp(&mut self) -> u64 {
        *self.stamp.get_or_insert_with(|| {
            let mut all = crate::encoding::StreamingDigest::new();
            all.update(&self.group.ground.to_le_bytes());
            for ([x, y, z], reach) in self.threats.iter().chain(&self.group.guns) {
                for side in [x, y, z] {
                    all.update(&side.raw().to_le_bytes());
                }
                all.update(&reach.raw().to_le_bytes());
            }
            all.finish()
        })
    }

    /// What was refused by other guns or over other ground is open again.
    fn forget_old_refusals(&mut self) {
        if !self.search.refused.is_empty() && self.stamp() != self.search.stamp {
            self.search = Search::default();
        }
    }

    /// The scout goes to none of `squares` by the guns and the ground it knows.
    fn refuse(&mut self, squares: Patch) {
        self.search.refused = self.search.refused.joined(squares);
        self.search.stamp = self.stamp();
    }

    /// Of `squares`, the one whose middle the scout walks to soonest: none under a gun,
    /// or too far to be home from before the Lull however straight it went. And whether
    /// it took a search, as it does where there are two or more.
    fn soonest<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        squares: Patch,
        meter: &M,
    ) -> Option<(Square, bool)> {
        let [x, y] = column_of(self.scout.here);
        let start = world.surface().node_of(x, y)?;
        let (next, searched) = world.with_scratch(|world, scratch| {
            let graph = world.graph(self.scout.seat)?;
            let before = crate::targeting::popped(scratch);
            scratch.clear_places();
            for square in squares.squares() {
                let at = middle_of(world, square);
                let [x, y] = column_of(at);
                if !self.is_under_a_gun(at)
                    && !self.is_late(world, at)
                    && let Some(node) = graph.surface.node_of(x, y)
                {
                    let number = square.raw();
                    // item 62: the key is the square's own number
                    let named = (u64::from(number), u32::from(number));
                    scratch.add_place(&graph, start, node, named);
                }
            }
            let searched = scratch.places_listed() > 1;
            let next = take_soonest(&graph, scratch, start)?;
            meter.measured(crate::targeting::popped_since(before, scratch));
            Some((next, searched))
        })?;
        let next = u8::try_from(next).ok().map(Square::from_raw)?;
        Some((next, searched))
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

    /// Whether the scout walks to `to` by a way that passes no gun known of, and could
    /// walk home from there before the Lull, with the slack a list's walk takes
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
            Some(home) => self.walk(world, (to, home), meter, |_| false),
        };
        back.is_some_and(|back| {
            out.saturating_add(back).saturating_add(slack(world)) < i64::from(ticks_left(world))
        })
    }

    /// The ticks of the walk served between two places, at the latest. `None` where
    /// there is none, or `meets` says yes to a column of it.
    fn walk<M: crate::seams::Meter + ?Sized>(
        &self,
        world: &mut World,
        (from, to): ([Fx; 3], [Fx; 3]),
        meter: &M,
        meets: impl Fn([Fx; 3]) -> bool,
    ) -> Option<i64> {
        let speed = Speed {
            link_ticks: world.link_ticks(),
            ..Speed::of_kind(world.rules(), UnitKind::Scout)
        };
        let seat = self.scout.seat;
        world.with_scratch(|world, scratch| {
            let nodes = [from, to].map(|at| {
                let [x, y] = column_of(at);
                world.surface().node_of(x, y)
            });
            let (Some(graph), [Some(from), Some(to)]) = (world.graph(seat), nodes) else {
                return None;
            };
            let before = crate::targeting::popped(scratch);
            let walked = walk_that_meets(&graph, scratch, (from, to), |node| {
                let (x, y) = graph.surface.coord_of(node);
                meets(world.standing_point([x, y, 0]))
            });
            meter.measured(crate::targeting::popped_since(before, scratch));
            match walked {
                Ok((walk, false)) => {
                    let clear = ServedWalk {
                        cost: walk.clear,
                        ..walk
                    };
                    // No speed walks nowhere, and a walk past a tick count is past any
                    // Push.
                    ticks_of(clear, speed).ok().flatten().map(i64::from)
                }
                Ok((_, true)) | Err(WalkError::NoPath(_)) => None,
                Err(WalkError::Stalled { .. }) => {
                    scratch.stalled.bump();
                    None
                }
            }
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

    use super::{Scout, loud_ground};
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
}
