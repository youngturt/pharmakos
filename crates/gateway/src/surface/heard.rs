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
    for row in rows {
        take_in(
            &mut best,
            (row.sounds_like, row.patch),
            (row.last, row.strength),
        )?;
    }
    Ok(best)
}

/// The rows `seat` is told as its own: what it holds, and in a Push what its
/// commander hears itself.
fn seat_rows(world: &World, seat: SeatId, told: Told) -> Vec<Heard> {
    let mut rows = world.heard_by(Holder::Seat(seat)).to_vec();
    if told != Told::Reported {
        rows.extend(commander_hears(world, seat));
    }
    rows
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
    // A noise is one until its square is silent this long, so for this long it was
    // heard "now". A shorter while would come and go between the shots of a slow gun,
    // and tell it from a quick one.
    let silence = world.rules().sensing().gunfire_silence_ticks.get();
    let of = |(key, held): (&(SoundKind, Patch), &(u32, Strength)), unreported| {
        let ((kind, patch), (last, strength)) = (*key, *held);
        Ok::<_, Error>(HeardPatch {
            kind,
            patch,
            strength,
            step: age_step(age_ms(now.raw(), last)?),
            now: told != Told::Reported && now.raw().saturating_sub(last) < silence,
            unreported,
        })
    };
    let mut rows = (reported.iter())
        .map(|row| of(row, false))
        .collect::<Result<Vec<HeardPatch>, Error>>()?;
    if told == Told::Everything {
        for row in &best_of(machines_hold(world, seat))? {
            let row = of(row, true)?;
            // One no narrower, fresher or better heard than a patch the seat was told
            // that it shares a square with is taken for the same sound, as a scout's
            // older copy is. Nobody can say that it is: another sound close by, which
            // the seat was not told of, is left out with it.
            let known = rows.iter().any(|told| {
                told.kind == row.kind
                    && !told.patch.crossed(row.patch).is_empty()
                    && told.patch.count() <= row.patch.count()
                    && told.now >= row.now
                    && told.step <= row.step
                    && told.strength >= row.strength
            });
            if !known {
                rows.push(row);
            }
        }
    }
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
    Ok(rows)
}

/// What `seat`'s commander hears itself in the field.
///
/// Its list also holds what a Stake's group handed it as it left, and at a Stake
/// it reads the group's: neither is told before that group reports, so the rows it
/// was handed and those of a Stake out of touch are left out. A row it heard
/// itself was told it within the round it was heard.
fn commander_hears(world: &World, seat: SeatId) -> impl Iterator<Item = &Heard> {
    let rows = match world.commander_of(seat) {
        Some(commander) => world.unit_heard(commander),
        // A seat out of the match has no commander, and it hears nothing.
        None => &[][..],
    };
    let beacons = world.beacons();
    let of_a_stake_out = beacons
        .ids()
        .iter()
        .zip(beacons.seats())
        .enumerate()
        .filter(|(row, (_, owner))| {
            **owner == seat.raw() && crate::own::stake_out(world, *row).is_some()
        })
        .any(|(_, (id, _))| world.beacon_heard(pharmakos_sim::tables::BeaconId::new(*id)) == rows);
    let own = if of_a_stake_out { &[][..] } else { rows };
    own.iter()
        .filter(|row| row.told.saturating_sub(row.first) < ROUND_TICKS)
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
    /// The message, `gp.api.v1.HeardPatch`.
    pub(super) fn json(&self) -> Json {
        let named =
            |of: &str, name: &str| Json::String(pharmakos_proto::scope::wire_name(of, name));
        let kind = match self.kind {
            SoundKind::Gunfire => "GUNFIRE",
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
    let rows = (world.heard_by(Holder::Seat(seat)).iter())
        .filter(|row| row.patch.count() <= tight && row.patch.middle() == Some(square))
        .map(|row| (row.told, row.last));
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
    /// The seats that hold some of the round that is too broad for one.
    pub(super) unplaced: Vec<SeatId>,
}

/// The seats that hold, as the round closes, gunfire heard or told in it whose patch
/// is too broad for the feed to name. What a seat forgot before then is not known, so
/// the recap says nothing of it.
pub(super) fn unplaced(world: &World, since: Tick) -> Vec<SeatId> {
    let tight = world.rules().sensing().ear_tight_squares.get();
    (world.seats().seats().iter())
        .map(|seat| SeatId::new(*seat))
        .filter(|seat| {
            (world.heard_by(Holder::Seat(*seat)).iter())
                .any(|row| row.patch.count() > tight && row.last.max(row.told) > since.raw())
        })
        .collect()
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

/// The recap's sentence for `seat`, or `None` where it was told of no gunfire.
/// `kept` is `None` where a resume did not keep the segment's feed.
pub(super) fn recap_line(kept: Option<&RoundHeard>, seat: SeatId) -> Option<String> {
    let Some(kept) = kept else {
        return Some(strings::RECAP_HEARD_UNKEPT.to_owned());
    };
    match kept.placed.iter().find(|first| first.seat == seat) {
        Some(first) => Some(strings::recap_heard(first.square, first.told, first.heard)),
        None => (kept.unplaced.contains(&seat)).then(|| strings::RECAP_HEARD_BROADLY.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AgeStep, Best, FirstHeard, HeardPatch, Ms, Patch, RoundHeard, SeatId, SoundKind, Square,
        Strength, first_of_feed, keep_first, last_heard, places_said, recap_line, take_in,
        wire_patch,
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
                unplaced: Vec::new(),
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
