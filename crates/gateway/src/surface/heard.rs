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

/// Take `row` into `best`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a patch of no square, which the sim never
/// keeps: the square a sound came from is always in it.
fn take_in(best: &mut Best, row: &Heard) -> Result<(), Error> {
    if row.patch.is_empty() {
        return Err(Error::internal("a sound was heard from no square"));
    }
    let of = (row.last, row.strength);
    best.entry((row.sounds_like, row.patch))
        .and_modify(|held| *held = (held.0.max(of.0), held.1.max(of.1)))
        .or_insert(of);
    Ok(())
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
    let mut reported = Best::new();
    for row in world.heard_by(Holder::Seat(seat)) {
        take_in(&mut reported, row)?;
    }
    if told != Told::Reported {
        for row in commander_hears(world, seat) {
            take_in(&mut reported, row)?;
        }
    }
    // A noise is one until its square is silent this long, so that is how long it is
    // heard now. A shorter while would come and go between the shots of a slow gun,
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
        let mut unreported = Best::new();
        for row in machines_hold(world, seat) {
            take_in(&mut unreported, row)?;
        }
        for row in &unreported {
            let row = of(row, true)?;
            // What the seat was told as fresh and as well is no news.
            let known = rows.iter().any(|told| {
                (told.kind, told.patch) == (row.kind, row.patch)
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

/// What every unit and Stake of `seat`'s holds.
fn machines_hold(world: &World, seat: SeatId) -> impl Iterator<Item = &Heard> {
    let (units, beacons) = (world.units(), world.beacons());
    let of_units = (units.ids().iter().zip(units.seats()))
        .filter(move |(_, owner)| **owner == seat.raw())
        .flat_map(|(id, _)| world.unit_heard(pharmakos_sim::tables::UnitId::new(*id)));
    let of_stakes = (beacons.ids().iter().zip(beacons.seats()))
        .filter(move |(_, owner)| **owner == seat.raw())
        .flat_map(|(id, _)| world.beacon_heard(pharmakos_sim::tables::BeaconId::new(*id)));
    of_units.chain(of_stakes)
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
/// it holds nothing: in a Lull, whose rows are all reported. A page of them, two
/// that read the same said once.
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
    let mut said: Vec<String> = Vec::new();
    for row in heard_by(world, seat, now, Told::Reported)? {
        let words = strings::heard_patch(row.patch, tight, row.strength, row.step);
        if !said.contains(&words) {
            said.push(words);
        }
    }
    let (listed, more) = study_page(said);
    Ok(strings::briefing_heard(&listed, more))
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
/// more than a round of listening after the last shot heard; `None` for one told
/// as it is heard, and for every other kind.
///
/// The event does not carry when, so it is read off the seat's own row: a tight
/// patch with that square for its middle, as the event names one. Of two, the one
/// heard last.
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
    let last = world
        .heard_by(Holder::Seat(seat))
        .iter()
        .filter(|row| row.patch.count() <= tight && row.patch.middle() == Some(square))
        .map(|row| row.last)
        .max()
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

/// Keep `first` unless its seat has one.
pub(super) fn keep_first(kept: &mut Vec<FirstHeard>, first: FirstHeard) {
    if kept.iter().all(|held| held.seat != first.seat) {
        kept.push(first);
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
pub(super) fn recap_line(kept: Option<&[FirstHeard]>, seat: SeatId) -> Option<String> {
    let Some(kept) = kept else {
        return Some(strings::RECAP_HEARD_UNKEPT.to_owned());
    };
    let first = kept.iter().find(|first| first.seat == seat)?;
    Some(strings::recap_heard(first.square, first.told, first.heard))
}

#[cfg(test)]
mod tests {
    use super::{AgeStep, HeardPatch, Patch, SoundKind, Square, Strength, wire_patch};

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
