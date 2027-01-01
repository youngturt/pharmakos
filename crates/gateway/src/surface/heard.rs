// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a seat is told was heard (M8's `ears3`; `docs/design/sensing.md`,
//! section 3.6): the rows of `GetViewResponse.heard`, the briefing's sentence
//! of them, and the recap's line.
//!
//! The sim keeps, beside each row a reader may see, which sound it is of and
//! where it truly was, and lets nobody outside ask. Its rows come in the order
//! of that hidden number, so their order here is taken anew from what is sent
//! ([`heard_by`]), and two rows of one patch are one: how many sounds lie behind
//! a patch is not told.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use pharmakos_proto::gp::api::v1::remembered_contact::AgeStep;
use pharmakos_proto::json::Json;
use pharmakos_proto::said;
use pharmakos_sim::air::{Patch, Square, Strength};
use pharmakos_sim::ears::{Heard, ROUND_TICKS, SoundKind};
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::math::quantity::{Ms, Tick};
use pharmakos_sim::picture::Holder;
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::world::World;

use super::knowledge::{age_ms, age_step, step_field, study_page};
use crate::error::Error;
use crate::feed::SegmentFeed;
use crate::fog::Audience;
use crate::strings::{self, ReportTimes};

/// The enums' full names, for their wire spelling (decisions-log item 80).
const KIND_ENUM: &str = "gp.api.v1.HeardPatch.Kind";
const STRENGTH_ENUM: &str = "gp.api.v1.HeardPatch.Strength";

/// Which of a seat's rows a reader is told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Told {
    /// The seat's own: what a Lull and a recap tell.
    Reported,
    /// And what its commander hears itself, in a Push.
    InAPush,
    /// And what its other machines hold and have not reported, marked: the test
    /// switch's view of a Push.
    Everything,
}

/// One patch as a seat is told it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct HeardPatch {
    kind: SoundKind,
    pub(super) patch: Patch,
    pub(super) strength: Strength,
    pub(super) step: AgeStep,
    now: bool,
    unreported: bool,
}

/// The best of the rows of one patch: the last tick any was heard, and how well.
type Best = BTreeMap<(SoundKind, Patch), (u32, Strength)>;

/// Take a row of `patch`, last heard at `last` as well as `strength`, into `best`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a patch of no square, which the sim never
/// keeps: the square a sound came from is always in it.
fn take_in(
    best: &mut Best,
    (kind, patch): (SoundKind, Patch),
    (last, strength): (u32, Strength),
) -> Result<(), Error> {
    if patch.is_empty() {
        return Err(Error::internal("a sound was heard from no square"));
    }
    best.entry((kind, patch))
        .and_modify(|held| *held = (held.0.max(last), held.1.max(strength)))
        .or_insert((last, strength));
    Ok(())
}

/// The best of `rows`.
///
/// # Errors
///
/// As [`take_in`].
fn best_of<'a>(rows: impl IntoIterator<Item = &'a Heard>) -> Result<Best, Error> {
    let mut best = Best::new();
    // `HeardPatch` has no word for a voice on the air yet (M8's `voice4` adds it), so one
    // is left out, and never called gunfire.
    for row in rows.into_iter().filter(|row| !row.is_a_voice()) {
        take_in(
            &mut best,
            (row.sounds_like, row.patch),
            (row.last, row.strength),
        )?;
    }
    Ok(best)
}

/// The rows `seat` is told as its own: what it holds, and in a Push crossed with what
/// its commander hears itself in the field ([`World::seat_heard_with_commander`]).
fn seat_rows(world: &World, seat: SeatId, told: Told) -> Vec<Heard> {
    if told == Told::Reported {
        world.heard_by(Holder::Seat(seat)).to_vec()
    } else {
        world.seat_heard_with_commander(seat)
    }
}

/// What `seat` is told was heard, as of the tick `now`: what is heard now first,
/// then by age step, then by the patch and the other fields sent. Nothing kept
/// back decides the order.
///
/// # Errors
///
/// As [`take_in`] and [`age_ms`].
pub(super) fn heard_by(
    world: &World,
    seat: SeatId,
    now: Tick,
    told: Told,
) -> Result<Vec<HeardPatch>, Error> {
    let reported = best_of(&seat_rows(world, seat, told))?;
    let in_a_push = told != Told::Reported;
    // A noise is one until its square is silent this long, so for this long it was
    // heard "now". A shorter while would come and go between the shots of a slow gun,
    // and tell it from a quick one.
    let silence = world.rules().sensing().gunfire_silence_ticks.get();
    let heard_now = |last| in_a_push && now.raw().saturating_sub(last) < silence;
    let mut rows = patches_of(&reported, now, heard_now)?;
    if told == Told::Everything {
        let held = patches_of(&best_of(machines_hold(world, seat))?, now, heard_now)?;
        let news = not_told(&rows, held);
        rows.extend(news);
    }
    put_in_order(&mut rows);
    Ok(rows)
}

/// `best` as patches a seat was told, as of the tick `now`; `heard_now` says of the
/// tick a patch was last heard whether that is now.
///
/// # Errors
///
/// As [`age_ms`].
fn patches_of(
    best: &Best,
    now: Tick,
    heard_now: impl Fn(u32) -> bool,
) -> Result<Vec<HeardPatch>, Error> {
    (best.iter())
        .map(|((kind, patch), (last, strength))| {
            Ok(HeardPatch {
                kind: *kind,
                patch: *patch,
                strength: *strength,
                step: age_step(age_ms(now.raw(), *last)?),
                now: heard_now(*last),
                unreported: false,
            })
        })
        .collect()
}

/// Those of `held`, what a seat's machines hold, that none of the patches it was `told`
/// is taken for ([`HeardPatch::stands_for`]), marked unreported. Each is held against
/// what the seat was told and never against another of them, so no order of theirs shows.
fn not_told(told: &[HeardPatch], held: Vec<HeardPatch>) -> Vec<HeardPatch> {
    held.into_iter()
        .filter(|row| !told.iter().any(|told| told.stands_for(row)))
        .map(|row| HeardPatch {
            unreported: true,
            ..row
        })
        .collect()
}

/// The order patches are sent in ([`heard_by`]).
fn put_in_order(rows: &mut [HeardPatch]) {
    rows.sort_unstable_by_key(|row| {
        (
            Reverse(row.now),
            row.step,
            wire_patch(row.patch),
            row.kind,
            row.strength,
            row.unreported,
        )
    });
}

/// What every unit and Stake of `seat`'s holds, each holder's rows once: the Stakes of
/// a group and the units at them all read the group's.
fn machines_hold(world: &World, seat: SeatId) -> impl Iterator<Item = &Heard> {
    let (units, beacons) = (world.units(), world.beacons());
    let of_units = (units.ids().iter().zip(units.seats()))
        .filter(move |(_, owner)| **owner == seat.raw())
        .map(|(id, _)| world.unit_heard(pharmakos_sim::tables::UnitId::new(*id)));
    let of_stakes = (beacons.ids().iter().zip(beacons.seats()))
        .filter(move |(_, owner)| **owner == seat.raw())
        .map(|(id, _)| world.beacon_heard(pharmakos_sim::tables::BeaconId::new(*id)));
    let mut holders: Vec<&[Heard]> = Vec::new();
    for rows in of_units.chain(of_stakes) {
        // One holder's rows are one slice, wherever they are read from.
        if !rows.is_empty() && !holders.iter().any(|held| std::ptr::eq(*held, rows)) {
            holders.push(rows);
        }
    }
    holders.into_iter().flatten()
}

/// A patch as the wire writes it: a bit a square, the lowest first.
fn wire_patch(patch: Patch) -> Vec<u8> {
    (patch.words().iter())
        .flat_map(|word| word.to_le_bytes())
        .collect()
}

impl HeardPatch {
    /// Whether this patch, which the seat was told, is taken for the same sound as
    /// `row`, which a machine of its own holds: they share a square, and `row` is no
    /// narrower, fresher or better heard, as a scout's older copy is. Nobody can say
    /// that it is the same: another sound close by, which the seat was not told of, is
    /// left out with it.
    fn stands_for(&self, row: &HeardPatch) -> bool {
        self.kind == row.kind
            && !self.patch.crossed(row.patch).is_empty()
            && self.patch.count() <= row.patch.count()
            && self.now >= row.now
            && self.step <= row.step
            && self.strength >= row.strength
    }

    /// The message, `gp.api.v1.HeardPatch`.
    pub(super) fn json(&self) -> Json {
        let named =
            |of: &str, name: &str| Json::String(pharmakos_proto::scope::wire_name(of, name));
        let kind = match self.kind {
            SoundKind::Gunfire => "GUNFIRE",
            // E7: cannot miss: `best_of` leaves every voice out
            SoundKind::Stake
            | SoundKind::Mast
            | SoundKind::Keybearer
            | SoundKind::Scout
            | SoundKind::Raider
            | SoundKind::Drone
            | SoundKind::Voice => "KIND_UNSPECIFIED",
        };
        let strength = match self.strength {
            Strength::Faint => "FAINT",
            Strength::Clear => "CLEAR",
            Strength::Plain => "PLAIN",
        };
        let patch = pharmakos_proto::json::base64::encode(&wire_patch(self.patch));
        let mut fields = vec![
            (String::from("kind"), named(KIND_ENUM, kind)),
            (String::from("patch"), Json::String(patch)),
            (String::from("strength"), named(STRENGTH_ENUM, strength)),
            step_field(self.step),
        ];
        // Written only where true, as `ViewEntity`'s are.
        for (name, holds) in [("now", self.now), ("unreported", self.unreported)] {
            if holds {
                fields.push((String::from(name), Json::Bool(true)));
            }
        }
        Json::Object(fields)
    }
}

/// The briefing's sentence of what `seat` heard and still holds, or `None` where
/// it holds nothing: in a Lull, whose rows are all reported. A page of them, each
/// place once, as it was last heard: two rows of one place are two noises, and saying
/// both would count them.
///
/// # Errors
///
/// As [`heard_by`].
pub(super) fn briefing_line(
    world: &World,
    seat: SeatId,
    now: Tick,
) -> Result<Option<String>, Error> {
    let tight = world.rules().sensing().ear_tight_squares.get();
    let (listed, more) = study_page(places_said(
        &heard_by(world, seat, now, Told::Reported)?,
        tight,
    ));
    Ok(strings::briefing_heard(&listed, more))
}

/// The briefing's words for `rows`, freshest first: each place once, by the first row
/// there.
fn places_said(rows: &[HeardPatch], tight: u32) -> Vec<String> {
    let mut places: Vec<String> = Vec::new();
    let mut said: Vec<String> = Vec::new();
    for row in rows {
        let place = strings::heard_place(row.patch, tight);
        if !places.contains(&place) {
            said.push(strings::heard_patch(&place, row.strength, row.step));
            places.push(place);
        }
    }
    said
}

/// The square a `gunfire_heard` event names.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a value that is none.
pub(super) fn square_of(event: &Event) -> Result<Square, Error> {
    u8::try_from(event.value)
        .map(Square::from_raw)
        .map_err(|_| {
            Error::internal(said!(
                "gunfire was heard about square {}, and the map has 256",
                event.value
            ))
        })
}

/// Both times of a `gunfire_heard` line, told at `at_ms`, where its seat was told
/// a round of listening or more after the last shot heard; `None` for one told
/// as it is heard, and for every other kind.
///
/// The event does not carry when, so it is read off the seat's own row: a tight
/// patch with that square for its middle, as the event names one, and first told this
/// tick where there is one, so that a fresher row of the same square does not hide
/// that the line is late. Of two alike, the one heard last: so two patches of one
/// middle told on one tick both say the later time, and one the seat was told of
/// before, that a late report narrows, may take the time of a fresher one.
///
/// # Errors
///
/// As [`square_of`], and [`crate::error::Code::Internal`] where the seat holds no
/// such row: the sim announces a row of its own tick.
pub(super) fn times_of(
    world: &World,
    event: &Event,
    at_ms: Ms,
) -> Result<Option<ReportTimes>, Error> {
    let (EventKind::GunfireHeard, Some(seat)) = (event.kind, event.seat) else {
        return Ok(None);
    };
    let square = square_of(event)?;
    let tight = world.rules().sensing().ear_tight_squares.get();
    let rows = gunfire_about(world.heard_by(Holder::Seat(seat)), square, tight);
    let last = last_heard(rows, event.tick.raw())
        .ok_or_else(|| Error::internal("a seat was told of gunfire that it does not hold"))?;
    let carried = age_ms(event.tick.raw(), last)?;
    if carried < age_ms(ROUND_TICKS, 0)? {
        return Ok(None);
    }
    let seen = i32::try_from(carried)
        .ok()
        .and_then(|carried| at_ms.raw().checked_sub(carried))
        .map(Ms::new)
        .ok_or_else(|| Error::internal("a line is told too long after it was heard"))?;
    Ok(Some(ReportTimes {
        told: at_ms,
        seen,
        several: false,
    }))
}

/// When each row of gunfire in `rows` that a line would place about `square` was told and
/// last heard: one of at most `tight` squares with it for its middle. A voice there is no
/// gunfire, and dates none.
fn gunfire_about(
    rows: &[Heard],
    square: Square,
    tight: u32,
) -> impl Iterator<Item = (u32, u32)> + '_ {
    rows.iter()
        .filter(move |row| {
            !row.is_a_voice() && row.patch.count() <= tight && row.patch.middle() == Some(square)
        })
        .map(|row| (row.told, row.last))
}

/// The last of `rows`' ticks, each the tick a row was told and the tick it was last
/// heard: among those told on `tick` where there are any, and otherwise of all.
fn last_heard(rows: impl Iterator<Item = (u32, u32)>, tick: u32) -> Option<u32> {
    rows.max_by_key(|(told, last)| (*told == tick, *last))
        .map(|(_, last)| last)
}

/// What the recap tells of a round's gunfire, by seat.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct RoundHeard {
    /// The first that each seat's feed named a square for.
    pub(super) placed: Vec<FirstHeard>,
    /// What each seat that holds some of the round holds of it, for one whose feed
    /// named none: a noise that lasts over a Lull is said once, in the round before.
    pub(super) held: Vec<(SeatId, HeldPlace)>,
}

/// Where the gunfire of a round is that a seat holds as it closes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HeldPlace {
    /// About a square, the middle of a tight patch.
    About(Square),
    /// In patches all too broad for the feed to name a square.
    Broadly,
}

/// What each seat holds, as the round that began after the tick `since` closes, of
/// the gunfire heard or told in it. What a seat forgot before then is not known, so the
/// recap says nothing of it.
///
/// # Errors
///
/// As [`heard_by`].
pub(super) fn held_of_the_round(
    world: &World,
    since: Tick,
) -> Result<Vec<(SeatId, HeldPlace)>, Error> {
    let tight = world.rules().sensing().ear_tight_squares.get();
    let mut held = Vec::new();
    for seat in world.seats().seats() {
        let seat = SeatId::new(*seat);
        let rows = (world.heard_by(Holder::Seat(seat)).iter())
            .filter(|row| is_of_the_round((row.last, row.told), since));
        let rows = patches_of(&best_of(rows)?, world.tick(), |_| false)?;
        if let Some(place) = place_held(rows, tight) {
            held.push((seat, place));
        }
    }
    Ok(held)
}

/// Whether gunfire last heard and first told at these ticks was heard or told in the
/// round that began after `since`.
const fn is_of_the_round((last, told): (u32, u32), since: Tick) -> bool {
    last > since.raw() || told > since.raw()
}

/// The place the recap gives for `rows`: of several tight ones the first as they are
/// sent, so that nothing kept back chooses it.
fn place_held(mut rows: Vec<HeardPatch>, tight: u32) -> Option<HeldPlace> {
    put_in_order(&mut rows);
    let about = (rows.iter())
        .filter(|row| row.patch.count() <= tight)
        .find_map(|row| row.patch.middle());
    match about {
        Some(square) => Some(HeldPlace::About(square)),
        None => (!rows.is_empty()).then_some(HeldPlace::Broadly),
    }
}

/// The first gunfire a seat was told of in a segment, for the recap: never how
/// often there was more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FirstHeard {
    pub(super) seat: SeatId,
    /// `None` where a save's line does not name one.
    pub(super) square: Option<Square>,
    pub(super) told: Ms,
    /// When it was heard, where it was told late.
    pub(super) heard: Option<Ms>,
}

impl FirstHeard {
    /// When it was told, and then when it was heard: as it was told, where the line
    /// gives no other time.
    const fn order(&self) -> (Ms, Ms) {
        match self.heard {
            Some(heard) => (self.told, heard),
            None => (self.told, self.told),
        }
    }
}

/// Keep `first` unless its seat has one told before it, or told with it and heard no
/// later: the feed's order within one tick is the patches', and not when they were
/// heard.
pub(super) fn keep_first(kept: &mut Vec<FirstHeard>, first: FirstHeard) {
    match kept.iter_mut().find(|held| held.seat == first.seat) {
        Some(held) if first.order() < held.order() => *held = first,
        Some(_) => {}
        None => kept.push(first),
    }
}

/// The first gunfire each seat was told of, read off the lines of a feed a save
/// restored: the recap's record of it is not in the save.
pub(super) fn first_of_feed(feed: &SegmentFeed) -> Vec<FirstHeard> {
    let mut kept = Vec::new();
    for line in feed.events() {
        if line.kind.name() == EventKind::GunfireHeard.name()
            && let Audience::Private(seat) = line.audience
        {
            keep_first(
                &mut kept,
                FirstHeard {
                    seat,
                    square: strings::gunfire_square(&line.text),
                    told: line.at_ms,
                    heard: line.seen_ms,
                },
            );
        }
    }
    kept
}

/// The recap's sentence for `seat`, or `None` where it was told of no gunfire: the
/// first its feed named, and otherwise what it holds of the round, with no time.
/// `kept` is `None` where a resume did not keep the segment's feed.
pub(super) fn recap_line(kept: Option<&RoundHeard>, seat: SeatId) -> Option<String> {
    let Some(kept) = kept else {
        return Some(strings::RECAP_HEARD_UNKEPT.to_owned());
    };
    match kept.placed.iter().find(|first| first.seat == seat) {
        Some(first) => Some(strings::recap_heard(first.square, first.told, first.heard)),
        None => (kept.held.iter().find(|(of, _)| *of == seat)).map(|(_, place)| match place {
            HeldPlace::About(square) => strings::recap_held(*square),
            HeldPlace::Broadly => strings::RECAP_HEARD_BROADLY.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AgeStep, Best, FirstHeard, HeardPatch, HeldPlace, Holder, Ms, Patch, RoundHeard, SeatId,
        SoundKind, Square, Strength, Tick, Told, first_of_feed, gunfire_about, heard_by,
        is_of_the_round, keep_first, last_heard, not_told, place_held, places_said, recap_line,
        take_in, wire_patch,
    };
    use crate::strings;

    const SEAT: SeatId = SeatId::new(0);

    /// Two rows of one patch are its freshest tick and its best strength, whichever
    /// comes first, and another patch is its own.
    #[test]
    fn two_rows_of_one_patch_are_its_freshest_and_best() {
        let of = |raw| (SoundKind::Gunfire, Patch::only(Square::from_raw(raw)));
        let rows = [
            (of(7), (40, Strength::Plain)),
            (of(7), (90, Strength::Faint)),
            (of(8), (10, Strength::Clear)),
        ];
        let backwards: Vec<_> = rows.iter().rev().copied().collect();
        for order in [&rows[..], &backwards] {
            let mut best = Best::new();
            for (patch, row) in order {
                take_in(&mut best, *patch, *row).expect("a patch of a square");
            }
            assert_eq!(best.get(&of(7)), Some(&(90, Strength::Plain)));
            assert_eq!(best.get(&of(8)), Some(&(10, Strength::Clear)));
            assert_eq!(best.len(), 2);
        }
        let nowhere = (SoundKind::Gunfire, Patch::EMPTY);
        assert!(take_in(&mut Best::new(), nowhere, (1, Strength::Faint)).is_err());
    }

    /// A match in which seat 0's core heard a voice of seat 1's and no gun.
    fn a_voice_was_heard() -> pharmakos_sim::world::World {
        use pharmakos_sim::holdfast::Press;
        use pharmakos_sim::math::quantity::Damage;
        use pharmakos_sim::say::{ForWhom, SayEntry, SayList, Says, What, When};
        use pharmakos_sim::tables::{BeaconId, UnitKind};
        use pharmakos_sim::voice::PageLength;
        use pharmakos_sim::world::{DamageOrder, DamageTarget, World, WorldConfig};

        let path = pharmakos_sim::default_rules_path().expect("the rules table");
        let rules = pharmakos_sim::RulesTable::load(&path).expect("it loads");
        let world = World::new(&WorldConfig {
            match_seed: 0x00F1_2E00_0B0E_0001,
            seats: 2,
            rules,
            match_settings: pharmakos_sim::MatchSettings {
                segment_lengths_ms: vec![600_000],
                round_limit: 1,
                first_round: None,
            },
        });
        let mut runner =
            pharmakos_sim::runner::Runner::new(world.expect("a world")).expect("a match");
        runner.begin_push().expect("a Push");
        let mut units = SayList::SILENT;
        let entry = SayEntry {
            what: What::UnderAttack,
            for_whom: ForWhom::Murmur,
            when: When::AtOnce,
        };
        units.add(entry).expect("room for one");
        let world = runner.world_mut();
        let cores = [SEAT, SeatId::new(1)].map(|seat| {
            let row = world.beacons().row_of_ordinal(seat, 0).expect("a core");
            let core = BeaconId::new(*world.beacons().ids().get(row).expect("its row"));
            for press in [Press::Vouch, Press::Commission] {
                assert!(world.press_directly(core, press));
            }
            world
                .put_on_the_air(core, PageLength::Sixteen)
                .expect("keyed");
            (
                core,
                *world.beacons().positions().get(row).expect("its row"),
            )
        });
        let [(ours, here), (theirs, there)] = cores;
        let says = Says {
            stake: SayList::SILENT,
            units,
        };
        world.set_say_directly(theirs, says).expect("its lists");
        let unit = world
            .field_unit(SeatId::new(1), theirs, UnitKind::Scout, there)
            .expect("a scout");
        // It leaves its Stake with the page, and is hit beside our core.
        let [x, y, _] = here.map(pharmakos_sim::math::fixed::Fx::floor_voxels);
        let middle = runner.world().surface().size()[0].div_euclid(2);
        let beside = [if x < middle { x + 36 } else { x - 36 }, y, 0];
        for tick in 0..60 {
            let world = runner.world_mut();
            let at = if tick < 8 {
                there
            } else {
                world.standing_point(beside)
            };
            assert!(world.place_unit_directly(unit, at));
            if tick == 20 {
                let gun = pharmakos_sim::knowledge::AssetId::of_beacon(ours).expect("an id");
                world
                    .request_damage(DamageOrder {
                        target: DamageTarget::Unit(unit),
                        amount: Damage::new(1).expect("a positive amount"),
                        by: SEAT,
                        source: Some(gun),
                    })
                    .expect("the order is filed");
            }
            runner.step().expect("the tick runs").expect("a tick");
        }
        runner.world().clone()
    }

    /// A voice on the air is never told of as gunfire, nor does it date gunfire's line.
    #[test]
    fn a_voice_is_no_gunfire() {
        let world = a_voice_was_heard();
        let held = world.heard_by(Holder::Seat(SEAT));
        let [voice] = held else {
            panic!("one voice and nothing else: {held:?}");
        };
        assert!(voice.is_a_voice());
        for told in [Told::Reported, Told::Everything] {
            let rows = heard_by(&world, SEAT, world.tick(), told).expect("read");
            assert!(rows.is_empty(), "no patch has a word for it");
        }
        let middle = voice.patch.middle().expect("a patch of a square");
        let about = gunfire_about(held, middle, 256);
        assert_eq!(about.count(), 0);
    }

    fn squares(of: &[u8]) -> Patch {
        of.iter().fold(Patch::EMPTY, |patch, raw| {
            patch.joined(Patch::only(Square::from_raw(*raw)))
        })
    }

    fn a_row(of: &[u8]) -> HeardPatch {
        HeardPatch {
            kind: SoundKind::Gunfire,
            patch: squares(of),
            strength: Strength::Clear,
            step: AgeStep::AMinute,
            now: false,
            unreported: false,
        }
    }

    /// What a machine holds is taken for what the seat was told only where they share a
    /// square and it is no narrower, fresher or better heard.
    #[test]
    fn a_told_patch_stands_for_one_no_better() {
        let told = a_row(&[7, 8]);
        let copy = a_row(&[8, 9]);
        assert!(told.stands_for(&copy));
        for (better, how) in [
            (a_row(&[9, 10]), "elsewhere"),
            (a_row(&[8]), "narrower"),
            (HeardPatch { now: true, ..copy }, "now"),
            (
                HeardPatch {
                    step: AgeStep::Fresh,
                    ..copy
                },
                "fresher",
            ),
            (
                HeardPatch {
                    strength: Strength::Plain,
                    ..copy
                },
                "better heard",
            ),
        ] {
            assert!(!told.stands_for(&better), "{how}");
            assert_eq!(
                not_told(&[told], vec![better, copy]),
                [HeardPatch {
                    unreported: true,
                    ..better
                }],
                "{how}"
            );
        }
    }

    /// Of two that machines hold, one that would stand for the other had the seat been
    /// told it does not hide it, whichever comes first.
    #[test]
    fn what_was_not_told_hides_nothing() {
        let (narrow, broad) = (a_row(&[8]), a_row(&[7, 8, 9]));
        assert!(narrow.stands_for(&broad));
        for held in [vec![narrow, broad], vec![broad, narrow]] {
            assert_eq!(not_told(&[], held).len(), 2);
        }
    }

    /// Gunfire is of a round where it was heard in it, or told in it by a machine that
    /// heard it before.
    #[test]
    fn gunfire_is_of_the_round_it_was_heard_or_told_in() {
        let since = Tick::new(400);
        assert!(is_of_the_round((401, 30), since), "heard since");
        assert!(is_of_the_round((390, 410), since), "told since");
        assert!(!is_of_the_round((400, 400), since));
    }

    /// The recap's place is of the first tight patch as they are sent, by its age step
    /// and then its bytes, and broad ones give none.
    #[test]
    fn the_place_held_is_the_first_as_sent() {
        let fresh = HeardPatch {
            step: AgeStep::Fresh,
            ..a_row(&[200])
        };
        let (low, broad) = (a_row(&[7]), a_row(&[1, 2, 3]));
        let about = |raw| Some(HeldPlace::About(Square::from_raw(raw)));
        for (rows, place) in [
            (vec![low, broad, fresh], about(200)),
            (vec![low, a_row(&[9])], about(9)),
            (vec![broad, low], about(7)),
            (vec![broad], Some(HeldPlace::Broadly)),
            (vec![], None),
        ] {
            let backwards = rows.iter().rev().copied().collect();
            assert_eq!(place_held(rows, 2), place);
            assert_eq!(place_held(backwards, 2), place);
        }
        assert_eq!(place_held(vec![broad], 3), about(2), "as many as are tight");
    }

    /// One place is said once, however differently its rows read.
    #[test]
    fn the_briefing_says_a_place_once() {
        let row = |patch, strength, step| HeardPatch {
            kind: SoundKind::Gunfire,
            patch,
            strength,
            step,
            now: false,
            unreported: false,
        };
        let c6 = Square::from_raw(156);
        // Another patch with the same square for its middle.
        let wide = (Square::all())
            .map(|other| Patch::only(c6).joined(Patch::only(other)))
            .find(|patch| patch.count() == 2 && patch.middle() == Some(c6))
            .expect("a square beside it");
        let said = places_said(
            &[
                row(Patch::only(c6), Strength::Faint, AgeStep::Fresh),
                row(wide, Strength::Plain, AgeStep::AMinute),
            ],
            6,
        );
        assert_eq!(
            said,
            ["about square C6, heard faintly, less than a minute ago"]
        );
    }

    /// A line told on a tick takes the time of what was told on it, and not of a
    /// fresher row the seat had already.
    #[test]
    fn a_fresher_row_does_not_hide_a_late_line() {
        let rows = [(100, 480), (500, 200), (500, 210)];
        assert_eq!(last_heard(rows.into_iter(), 500), Some(210));
        assert_eq!(last_heard(rows.into_iter(), 501), Some(480));
        assert_eq!(last_heard([].into_iter(), 1), None);
    }

    /// The first is the first told, and of what was told at once the first heard.
    #[test]
    fn the_first_told_is_kept_and_of_one_tick_the_first_heard() {
        let row = |raw, told, heard: Option<i32>| FirstHeard {
            seat: SEAT,
            square: Some(Square::from_raw(raw)),
            told: Ms::new(told),
            heard: heard.map(Ms::new),
        };
        let mut kept = Vec::new();
        for first in [
            row(1, 9_000, None),
            row(2, 9_000, Some(7_000)),
            row(3, 9_000, Some(4_000)),
            row(4, 9_000, Some(5_000)),
            row(5, 9_500, Some(1_000)),
        ] {
            keep_first(&mut kept, first);
        }
        assert_eq!(kept, [row(3, 9_000, Some(4_000))]);
    }

    /// A resumed feed's lines give the same first, and one that names no square, as an
    /// earlier build wrote it, is told without one. A resume that has no feed says so.
    #[test]
    fn a_resumed_recap_says_what_it_can() {
        use crate::feed::{Event, Kind, SegmentFeed, Witnesses};
        let line = |text: &str, seen: i32| Event {
            at_ms: Ms::new(9_000),
            kind: Kind::new("gunfire_heard").expect("a kind"),
            text: text.to_owned(),
            audience: super::Audience::Private(SEAT),
            memo: None,
            place: None,
            seen_ms: Some(Ms::new(seen)),
            brought_to: None,
            caption: None,
            out_of_touch: false,
        };
        let said = |lines: Vec<Event>| {
            let mut feed = SegmentFeed::new(1, 1, 1);
            for line in lines {
                feed.publish(line, Witnesses::NONE).expect("a line");
            }
            let kept = RoundHeard {
                placed: first_of_feed(&feed),
                held: Vec::new(),
            };
            recap_line(Some(&kept), SEAT)
        };
        assert_eq!(said(Vec::new()), None);
        assert_eq!(
            said(vec![line("The machines of seat 0 heard gunfire.", 4_000)]).as_deref(),
            Some("Your machines heard gunfire, first reported at 9 s and heard at 4 s.")
        );
        assert_eq!(
            said(vec![
                line("Gunfire heard about square C6.", 6_000),
                line("Gunfire heard about square 40.", 4_000),
            ])
            .as_deref(),
            Some(
                "Your machines heard gunfire, first about square 40, reported at 9 s and heard at 4 s."
            )
        );
        assert_eq!(
            recap_line(None, SEAT).as_deref(),
            Some(strings::RECAP_HEARD_UNKEPT)
        );
        assert_eq!(
            strings::RECAP_HEARD_UNKEPT,
            "This match was resumed since, and what your machines heard in this round was not kept."
        );
    }

    #[test]
    fn a_square_is_its_bit_on_the_wire() {
        for square in Square::all() {
            let bytes = wire_patch(Patch::only(square));
            assert_eq!(bytes.len(), 32);
            for (at, byte) in bytes.iter().enumerate() {
                let expected = if at == usize::from(square.raw() >> 3) {
                    1_u8 << (square.raw() & 7)
                } else {
                    0
                };
                assert_eq!(*byte, expected, "{square:?}, byte {at}");
            }
        }
    }

    /// A page of the view takes all that a seat and its commander can hold, 144 rows,
    /// in a small part of its bytes; more go on the next page, as a remembered contact
    /// does ([`crate::viewfeed::EntityList`]).
    #[test]
    fn every_row_a_seat_can_hold_fits_a_page_many_times() {
        let row = HeardPatch {
            kind: SoundKind::Gunfire,
            patch: Patch::from_words([u64::MAX; 4]),
            strength: Strength::Plain,
            step: AgeStep::ThreeMinutes,
            now: true,
            unreported: true,
        };
        let cost = crate::viewfeed::listed_bytes(&row.json());
        let all = cost.checked_mul(144).expect("a small number");
        let room = all.checked_mul(8).expect("a small number");
        assert!(
            room < crate::viewfeed::VIEW_PAGE_BYTES,
            "{cost} bytes a row"
        );
    }
}
