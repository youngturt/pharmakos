// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the AI play harness measures before S4's slice 2 closes, counted from
//! the events a replay kept whole (`s4-plan.md`, section 7; decisions-log
//! item 264).
//!
//! Like [`super::shots`], these read the sim's own events ([`Kept`]), per
//! seat, every seat listed so that a zero is said and not left out, recorded
//! and not tuned on (item 227, point 35):
//!
//! * **Sentries that ran a Challenge card** (`challenge`): of the Sentries a
//!   seat stood (its `structure_completed` lines of the Sentry's kind), how
//!   many ever had a challenge read (`challenge_read`). A Sentry puts a
//!   challenge only while its rote holds a card that reads one and Vouched
//!   is in force at its Stake, and a challenge is read once it has run the
//!   rules table's `structures.sentry_challenge_ms`, so a Sentry with a
//!   challenge read is one whose challenge ran its time: from that beat a
//!   Challenge card can read it (an unanswered contact on a beat it moves).
//!   Whether the card then fired or stayed quiet depends on the cards above
//!   it; `fired_on_challenge` counts the shots opened by a card reading
//!   `unanswered_in_arc`, and `answered` and `unanswered` the challenges read
//!   each way. "Ran" is the main session's reading of the plan's "ever run a
//!   Challenge card" (the owner can veto it).
//! * **Walk time on vouch presses** (`vouching`): each visit in which the
//!   seat's Keybearer pressed a vouch (a `stake_vouched` line while the
//!   visit is open), with the walk that led to it and its time on site, in
//!   game milliseconds. The walk runs from the seat's last `step_started`,
//!   `visit_ended` or `reflex_cleared` before the visit began, which is in
//!   practice the visit's own step's start: a `move` step that brought the
//!   Keybearer nearer first is its own walk and not counted here. A visit
//!   opens at `visit_started` and closes at the `visit_ended` that names its
//!   beacon; one the sim ends with no such line (its step failed, a rule
//!   fired and took the seat's decision, the Push ended, or the seat began
//!   another visit) is closed there and counted among `cut_visits`, its time
//!   on site to that tick. A `visit_ended` that names another beacon closes
//!   nothing: a deploy's first rows end with one and open with none. A visit
//!   whose rows were all vouches is `vouch_only`, and its walk is the walk
//!   spent on vouching and nothing else. A press the record already held
//!   changes nothing and tells no line (decisions-log item 259 (1)), so a
//!   visit that pressed only such a vouch is not counted: its time is spent,
//!   unseen here, on nothing; a vouch pressed while no visit is open (in a
//!   deploy's rows) is among `vouches` and in no visit.
//! * **Rounds a driven Stake spent Unkeyed** (`stakes`): every Stake a seat
//!   drove in the match (`beacon_placed`; the founding Stake is not driven
//!   by a step and is not listed), the round it was driven in, the round a
//!   hand vouched it in or `null`, and how many rounds it stood Unkeyed:
//!   from the round it was driven up to the round it was vouched in, that
//!   round left out since the vouch came in its Push; or, never vouched, up
//!   to the round it fell in or the last round replayed, both counted. It is
//!   `redriven` when the seat had lost a Stake (`beacon_destroyed`) on the
//!   same column earlier in the match: the plan's re-driven Stake, "a new
//!   Stake driven there must be vouched ... again" (`holdfast.md`, section
//!   14), read as the same column, since a Stake stands where it was
//!   driven. A Stake vouched by the match's first-round setting is the
//!   founding one, so none here is.
//!
//! What none of these counts is what the sim's bus dropped: `events_dropped`
//! says how many events were, and `complete` is false when any were, since a
//! lost line can move every count here (a Stake whose fall was lost stands
//! Unkeyed to the end; a lost `visit_started` loses its visit).

use std::collections::{BTreeMap, BTreeSet};

use pharmakos_proto::json::Json;
use pharmakos_sim::events::{ChallengeRead, Event, EventKind};
use pharmakos_sim::knowledge::{AssetId, Position};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::MS_PER_TICK;
use pharmakos_sim::rote::Reading;
use pharmakos_sim::tables::StructureKind;

use crate::exit::Failure;
use crate::scenario::nightly::number;
use crate::scenario::run::Kept;

/// One seat's Sentries and their challenges.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Challenges {
    /// The seat.
    pub seat: u8,
    /// The Sentries it stood.
    pub sentries: u64,
    /// Of those, the ones that ever had a challenge read.
    pub ran_challenge: u64,
    /// Challenges read whose contact answered.
    pub answered: u64,
    /// Challenges read whose contact did not.
    pub unanswered: u64,
    /// Shots opened by a card reading `unanswered_in_arc`.
    pub fired_on_challenge: u64,
}

/// One seat's visits that pressed a vouch.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Vouching {
    /// The seat.
    pub seat: u8,
    /// Vouches pressed.
    pub vouches: u64,
    /// Visits that pressed at least one.
    pub visits: u64,
    /// Of those, the ones the sim ended with no `visit_ended`.
    pub cut_visits: u64,
    /// Their walks, game milliseconds.
    pub walk_ms: u64,
    /// Their time on site, game milliseconds.
    pub on_site_ms: u64,
    /// Visits whose every row was a vouch.
    pub vouch_only_visits: u64,
    /// Those visits' walks, game milliseconds: the walking spent on vouching
    /// alone.
    pub vouch_only_walk_ms: u64,
}

/// One Stake a seat drove.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stake {
    /// The seat.
    pub seat: u8,
    /// The Stake.
    pub beacon: AssetId,
    /// The round it was driven in.
    pub driven: u32,
    /// The round a hand vouched it in, if one did.
    pub vouched: Option<u32>,
    /// The round it fell in, if it did.
    pub fell: Option<u32>,
    /// Rounds it stood Unkeyed (the module docs).
    pub rounds_unkeyed: u32,
    /// Whether the seat had lost a Stake on its column earlier.
    pub redriven: bool,
}

/// Slice 2's counts for one match.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Holdfast {
    /// Whether the sim's bus dropped no event over the replay, so every line
    /// these count from was read.
    pub complete: bool,
    /// Each seat's Sentries and their challenges.
    pub challenge: Vec<Challenges>,
    /// Each seat's visits that pressed a vouch.
    pub vouching: Vec<Vouching>,
    /// Every Stake driven, in the order driven.
    pub stakes: Vec<Stake>,
}

/// A visit in progress for one seat: when it began, the walk before it, how
/// many rows it will commit and the vouches pressed so far.
#[derive(Clone, Copy)]
struct Visit {
    beacon: Option<AssetId>,
    began: u32,
    walk_from: u32,
    rows: i64,
    vouches: u64,
}

/// Count slice 2's measures over `kept`, for a match of `seats` seats whose
/// replay played `rounds` rounds and whose bus dropped `dropped` events.
///
/// # Errors
///
/// [`crate::exit::Exit::Internal`] for a line this module reads that names
/// no seat or a seat past the match's, a value it cannot read, a beacon line
/// with no beacon or place, and a count past a `u64`: each is the sim and
/// this build disagreeing, which no match's folder can cause.
pub fn holdfast_of(
    kept: &[Kept],
    seats: u32,
    rounds: u32,
    dropped: u64,
) -> Result<Holdfast, Failure> {
    let seats = u8::try_from(seats)
        .map_err(|_| Failure::internal("a match of more seats than a u8 names"))?;
    let mut count = Count::new(seats);
    for kept in kept {
        count.read(kept)?;
    }
    count.finish(rounds, dropped == 0)
}

/// The counts as the events are read.
struct Count {
    seats: u8,
    challenge: Vec<Challenges>,
    vouching: Vec<Vouching>,
    /// The Sentries that have had a challenge read.
    ran: BTreeSet<AssetId>,
    /// Each seat's tick its Keybearer's last walk began from.
    walk_from: BTreeMap<u8, u32>,
    /// Each seat's visit in progress.
    visits: BTreeMap<u8, Visit>,
    stakes: Vec<Stake>,
    /// Every column a seat lost a Stake on, with the seat.
    fallen: Vec<(u8, [Fx; 2])>,
}

impl Count {
    fn new(seats: u8) -> Count {
        Count {
            seats,
            challenge: (0..seats)
                .map(|seat| Challenges {
                    seat,
                    sentries: 0,
                    ran_challenge: 0,
                    answered: 0,
                    unanswered: 0,
                    fired_on_challenge: 0,
                })
                .collect(),
            vouching: (0..seats)
                .map(|seat| Vouching {
                    seat,
                    ..Vouching::default()
                })
                .collect(),
            ran: BTreeSet::new(),
            walk_from: BTreeMap::new(),
            visits: BTreeMap::new(),
            stakes: Vec::new(),
            fallen: Vec::new(),
        }
    }

    /// The seat a line names, held to the match's seats.
    fn seat_of(&self, event: &Event) -> Result<u8, Failure> {
        let seat = event
            .seat
            .map(pharmakos_sim::tables::SeatId::raw)
            .ok_or_else(|| {
                Failure::internal(format!(
                    "the sim emitted `{}` for no seat",
                    event.kind.name()
                ))
            })?;
        if seat < self.seats {
            Ok(seat)
        } else {
            Err(Failure::internal(format!(
                "the sim emitted `{}` for seat {seat} of a match of {}",
                event.kind.name(),
                self.seats
            )))
        }
    }

    /// Count one line.
    fn read(&mut self, kept: &Kept) -> Result<(), Failure> {
        let event = &kept.event;
        let tick = event.tick.raw();
        match event.kind {
            EventKind::StructureCompleted
                if event.value == i64::from(StructureKind::Sentry.id()) =>
            {
                let seat = self.seat_of(event)?;
                add(&mut line_of(&mut self.challenge, seat)?.sentries, 1)
            }
            EventKind::ChallengeRead => self.challenge_read(event),
            EventKind::FiredOnCard => {
                let seat = self.seat_of(event)?;
                let reading = u8::try_from((event.value >> 24) & 0xFF)
                    .ok()
                    .and_then(Reading::from_id)
                    .ok_or_else(|| unreadable("fired_on_card", event.value))?;
                if reading == Reading::UnansweredInArc {
                    add(
                        &mut line_of(&mut self.challenge, seat)?.fired_on_challenge,
                        1,
                    )?;
                }
                Ok(())
            }
            EventKind::StepStarted | EventKind::ReflexCleared => {
                self.walk_from.insert(self.seat_of(event)?, tick);
                Ok(())
            }
            // The sim ends a visit with no `visit_ended` when its step fails
            // or a rule takes the seat's decision.
            EventKind::StepFailed | EventKind::RuleFired => {
                let seat = self.seat_of(event)?;
                self.close(seat, tick, true)
            }
            // And when the Push ends: every seat's open visit is cut there.
            EventKind::SegmentEnded => {
                for seat in 0..self.seats {
                    self.close(seat, tick, true)?;
                }
                Ok(())
            }
            EventKind::VisitStarted => {
                let seat = self.seat_of(event)?;
                self.close(seat, tick, true)?;
                // A visit is a step's, so its seat's step started before it.
                let from = self.walk_from.get(&seat).copied().ok_or_else(|| {
                    Failure::internal("the sim began a visit for a seat no step had started for")
                })?;
                self.visits.insert(
                    seat,
                    Visit {
                        beacon: event.subject,
                        began: tick,
                        walk_from: from,
                        rows: event.value,
                        vouches: 0,
                    },
                );
                Ok(())
            }
            EventKind::StakeVouched => self.vouched(kept),
            EventKind::VisitEnded => self.visit_ended(event),
            EventKind::BeaconPlaced => {
                let seat = self.seat_of(event)?;
                let (beacon, at) = beacon_and_place(event)?;
                let redriven = self.fallen.contains(&(seat, at));
                self.stakes.push(Stake {
                    seat,
                    beacon,
                    driven: kept.round,
                    vouched: None,
                    fell: None,
                    rounds_unkeyed: 0,
                    redriven,
                });
                Ok(())
            }
            EventKind::BeaconDestroyed => {
                let seat = self.seat_of(event)?;
                let (beacon, at) = beacon_and_place(event)?;
                self.fallen.push((seat, at));
                if let Some(stake) = self.standing(seat, beacon) {
                    stake.fell = Some(kept.round);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// A `challenge_read` line.
    fn challenge_read(&mut self, event: &Event) -> Result<(), Failure> {
        let seat = self.seat_of(event)?;
        let read = ChallengeRead::of_value(event.value)
            .ok_or_else(|| unreadable("challenge_read", event.value))?;
        // The measure is the Sentries' (the module doc): from M3 every gun
        // may read a challenge, and another gun's read is not counted here.
        if read.machine != pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry) {
            return Ok(());
        }
        let sentry = event
            .subject
            .ok_or_else(|| Failure::internal("the sim emitted `challenge_read` with no Sentry"))?;
        let first = self.ran.insert(sentry);
        let line = line_of(&mut self.challenge, seat)?;
        if read.answered {
            add(&mut line.answered, 1)?;
        } else {
            add(&mut line.unanswered, 1)?;
        }
        if first {
            add(&mut line.ran_challenge, 1)?;
        }
        Ok(())
    }

    /// A `stake_vouched` line: a vouch in the seat's visit, and the round its
    /// Stake was vouched in.
    fn vouched(&mut self, kept: &Kept) -> Result<(), Failure> {
        let event = &kept.event;
        let seat = self.seat_of(event)?;
        if let Some(visit) = self.visits.get_mut(&seat) {
            add(&mut visit.vouches, 1)?;
        }
        add(&mut line_of(&mut self.vouching, seat)?.vouches, 1)?;
        let beacon = event
            .subject
            .ok_or_else(|| Failure::internal("the sim emitted `stake_vouched` about no Stake"))?;
        if let Some(stake) = self.standing(seat, beacon)
            && stake.vouched.is_none()
        {
            stake.vouched = Some(kept.round);
        }
        Ok(())
    }

    /// A `visit_ended` line: it closes the seat's open visit when it names
    /// that visit's beacon, and the seat's next walk begins here.
    fn visit_ended(&mut self, event: &Event) -> Result<(), Failure> {
        let seat = self.seat_of(event)?;
        let tick = event.tick.raw();
        self.walk_from.insert(seat, tick);
        if self
            .visits
            .get(&seat)
            .is_some_and(|visit| visit.beacon == event.subject)
        {
            self.close(seat, tick, false)?;
        }
        Ok(())
    }

    /// Close the seat's open visit at `tick`, if it has one, counting it
    /// when it pressed a vouch; `cut` when the sim ended it with no
    /// `visit_ended`.
    fn close(&mut self, seat: u8, tick: u32, cut: bool) -> Result<(), Failure> {
        let Some(visit) = self.visits.remove(&seat) else {
            return Ok(());
        };
        if visit.vouches == 0 {
            return Ok(());
        }
        let walk = ms_between(visit.walk_from, visit.began)?;
        let on_site = ms_between(visit.began, tick)?;
        let line = line_of(&mut self.vouching, seat)?;
        add(&mut line.visits, 1)?;
        if cut {
            add(&mut line.cut_visits, 1)?;
        }
        add(&mut line.walk_ms, walk)?;
        add(&mut line.on_site_ms, on_site)?;
        if i64::try_from(visit.vouches).is_ok_and(|vouches| vouches == visit.rows) {
            add(&mut line.vouch_only_visits, 1)?;
            add(&mut line.vouch_only_walk_ms, walk)?;
        }
        Ok(())
    }

    /// The seat's Stake `beacon` names that has not fallen, the latest
    /// driven.
    fn standing(&mut self, seat: u8, beacon: AssetId) -> Option<&mut Stake> {
        self.stakes
            .iter_mut()
            .rev()
            .find(|stake| stake.seat == seat && stake.beacon == beacon && stake.fell.is_none())
    }

    /// The counts, each Stake's rounds Unkeyed worked out over a replay of
    /// `rounds` rounds.
    fn finish(mut self, rounds: u32, complete: bool) -> Result<Holdfast, Failure> {
        for stake in &mut self.stakes {
            let last = match (stake.vouched, stake.fell) {
                (Some(vouched), _) => Some(vouched),
                (None, Some(fell)) => fell.checked_add(1),
                (None, None) => rounds.checked_add(1),
            };
            stake.rounds_unkeyed = last
                .and_then(|last| last.checked_sub(stake.driven))
                .ok_or_else(|| {
                    Failure::internal("a Stake vouched or fallen before it was driven")
                })?;
        }
        Ok(Holdfast {
            complete,
            challenge: self.challenge,
            vouching: self.vouching,
            stakes: self.stakes,
        })
    }
}

/// A beacon line's beacon and its column.
fn beacon_and_place(event: &Event) -> Result<(AssetId, [Fx; 2]), Failure> {
    let beacon = event.subject.ok_or_else(|| {
        Failure::internal(format!(
            "the sim emitted `{}` about no beacon",
            event.kind.name()
        ))
    })?;
    let Some(Position { x, y, .. }) = event.at else {
        return Err(Failure::internal(format!(
            "the sim emitted `{}` with no place",
            event.kind.name()
        )));
    };
    Ok((beacon, [x, y]))
}

/// The game milliseconds from tick `from` to tick `to`.
fn ms_between(from: u32, to: u32) -> Result<u64, Failure> {
    to.checked_sub(from)
        .and_then(|ticks| u64::from(ticks).checked_mul(u64::from(MS_PER_TICK.unsigned_abs())))
        .ok_or_else(|| Failure::internal("a visit that ended before its walk began"))
}

/// The line of `lines` for `seat`.
fn line_of<T: SeatLine>(lines: &mut [T], seat: u8) -> Result<&mut T, Failure> {
    lines
        .iter_mut()
        .find(|line| line.seat() == seat)
        .ok_or_else(|| Failure::internal("a seat the match's list lacks"))
}

/// A per-seat line.
trait SeatLine {
    fn seat(&self) -> u8;
}

impl SeatLine for Challenges {
    fn seat(&self) -> u8 {
        self.seat
    }
}

impl SeatLine for Vouching {
    fn seat(&self) -> u8 {
        self.seat
    }
}

/// A value this build cannot read.
fn unreadable(kind: &str, value: i64) -> Failure {
    Failure::internal(format!(
        "the sim emitted `{kind}` with a value this build cannot read: {value}"
    ))
}

/// Add `more` to `count`, refusing a count past a `u64`.
fn add(count: &mut u64, more: u64) -> Result<(), Failure> {
    *count = count
        .checked_add(more)
        .ok_or_else(|| Failure::internal("more events than a u64 counts"))?;
    Ok(())
}

/// The counts as the tally's `holdfast` member.
#[must_use]
pub fn render(holdfast: &Holdfast) -> Json {
    let object = |members: Vec<(&str, Json)>| {
        Json::Object(
            members
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    };
    // A round the Stake was not vouched or did not fall in is `null`.
    let round = |round: Option<u32>| match round {
        Some(round) => number(&round),
        None => Json::Null,
    };
    object(vec![
        ("complete", Json::Bool(holdfast.complete)),
        (
            "challenge",
            Json::Array(
                holdfast
                    .challenge
                    .iter()
                    .map(|line| {
                        object(vec![
                            ("seat", number(&line.seat)),
                            ("sentries", number(&line.sentries)),
                            ("ran_challenge", number(&line.ran_challenge)),
                            ("answered", number(&line.answered)),
                            ("unanswered", number(&line.unanswered)),
                            ("fired_on_challenge", number(&line.fired_on_challenge)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "vouching",
            Json::Array(
                holdfast
                    .vouching
                    .iter()
                    .map(|line| {
                        object(vec![
                            ("seat", number(&line.seat)),
                            ("vouches", number(&line.vouches)),
                            ("visits", number(&line.visits)),
                            ("cut_visits", number(&line.cut_visits)),
                            ("walk_ms", number(&line.walk_ms)),
                            ("on_site_ms", number(&line.on_site_ms)),
                            ("vouch_only_visits", number(&line.vouch_only_visits)),
                            ("vouch_only_walk_ms", number(&line.vouch_only_walk_ms)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "stakes",
            Json::Array(
                holdfast
                    .stakes
                    .iter()
                    .map(|stake| {
                        object(vec![
                            ("seat", number(&stake.seat)),
                            ("beacon", number(&stake.beacon.raw())),
                            ("driven", number(&stake.driven)),
                            ("vouched", round(stake.vouched)),
                            ("fell", round(stake.fell)),
                            ("rounds_unkeyed", number(&stake.rounds_unkeyed)),
                            ("redriven", Json::Bool(stake.redriven)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::{Challenges, Stake, Vouching, holdfast_of};
    use crate::scenario::run::Kept;
    use pharmakos_sim::events::{ChallengeRead, Event, EventKind};
    use pharmakos_sim::knowledge::{AssetId, Position};
    use pharmakos_sim::math::fixed::Fx;
    use pharmakos_sim::math::quantity::Tick;
    use pharmakos_sim::rote::Reading;
    use pharmakos_sim::tables::{SeatId, StructureKind, UnitKind};

    /// A line of seat 0's, or of `seat`.
    fn line(round: u32, tick: u32, kind: EventKind, seat: u8) -> Kept {
        Kept {
            round,
            event: Event {
                tick: Tick::new(tick),
                seq: 0,
                kind,
                seat: Some(SeatId::new(seat)),
                subject: None,
                at: None,
                value: 0,
                told_at: None,
                knower: None,
            },
        }
    }

    fn about(mut kept: Kept, subject: u32, value: i64) -> Kept {
        kept.event.subject = Some(AssetId::new(subject));
        kept.event.value = value;
        kept
    }

    fn at(mut kept: Kept, x: i16) -> Kept {
        kept.event.at = Some(Position {
            x: Fx::from_voxels(x),
            y: Fx::from_voxels(4),
            z: Fx::from_voxels(1),
        });
        kept
    }

    /// The made-up match's lines, and its Stakes' ids.
    fn made_up_match() -> (Vec<Kept>, [u32; 3]) {
        let sentry = 0x2000_0001;
        let read = |answered| {
            ChallengeRead {
                answered,
                contact: pharmakos_sim::events::ContactKind::Unit(UnitKind::Raider),
                contact_seat: SeatId::new(u8::from(!answered)),
                machine: pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            }
            .value()
        };
        let fired = i64::from(Reading::UnansweredInArc.id()) << 24 | 2;
        let (b, c, d, e) = (0x4000_0001, 0x4000_0002, 0x4000_0003, 0x4000_0004);
        let kept = vec![
            at(about(line(1, 5, EventKind::BeaconPlaced, 0), b, 1), 10),
            at(about(line(1, 6, EventKind::BeaconPlaced, 0), c, 1), 20),
            about(
                line(1, 7, EventKind::StructureCompleted, 0),
                sentry,
                i64::from(StructureKind::Sentry.id()),
            ),
            about(
                line(1, 8, EventKind::StructureCompleted, 1),
                sentry + 1,
                i64::from(StructureKind::Sentry.id()),
            ),
            about(line(1, 30, EventKind::ChallengeRead, 0), sentry, read(true)),
            about(
                line(1, 31, EventKind::ChallengeRead, 0),
                sentry,
                read(false),
            ),
            about(line(1, 32, EventKind::FiredOnCard, 0), sentry, fired),
            line(2, 100, EventKind::StepStarted, 0),
            about(line(2, 140, EventKind::VisitStarted, 0), b, 1),
            about(line(2, 150, EventKind::StakeVouched, 0), b, 1),
            // A deploy's first rows end with a `visit_ended` naming another
            // beacon, which closes nothing.
            about(line(2, 155, EventKind::VisitEnded, 0), c, 1),
            about(line(2, 160, EventKind::VisitEnded, 0), b, 1),
            // A vouch whose visit is cut by a failed step.
            line(2, 161, EventKind::StepStarted, 1),
            about(line(2, 171, EventKind::VisitStarted, 1), e, 2),
            about(line(2, 181, EventKind::StakeVouched, 1), e, 1),
            line(2, 191, EventKind::StepFailed, 1),
            at(about(line(2, 170, EventKind::BeaconDestroyed, 0), c, 0), 20),
            at(about(line(3, 200, EventKind::BeaconPlaced, 0), d, 1), 20),
        ];
        (kept, [b, c, d])
    }

    /// Every measure from one made-up match: a Sentry that ran a Challenge
    /// card, a walk to a vouch-only visit, a Stake vouched a round after it
    /// was driven, and one driven again where another fell, never vouched.
    #[test]
    fn slice_twos_measures_are_counted_from_the_lines() {
        let (kept, [b, c, d]) = made_up_match();
        let counted = holdfast_of(&kept, 2, 4, 0).expect("the lines read");
        assert!(counted.complete);
        assert_eq!(
            counted.challenge,
            vec![
                Challenges {
                    seat: 0,
                    sentries: 1,
                    ran_challenge: 1,
                    answered: 1,
                    unanswered: 1,
                    fired_on_challenge: 1,
                },
                Challenges {
                    seat: 1,
                    sentries: 1,
                    ran_challenge: 0,
                    answered: 0,
                    unanswered: 0,
                    fired_on_challenge: 0,
                },
            ]
        );
        assert_eq!(
            counted.vouching,
            vec![
                Vouching {
                    seat: 0,
                    vouches: 1,
                    visits: 1,
                    cut_visits: 0,
                    walk_ms: 2_000,
                    on_site_ms: 1_000,
                    vouch_only_visits: 1,
                    vouch_only_walk_ms: 2_000,
                },
                Vouching {
                    seat: 1,
                    vouches: 1,
                    visits: 1,
                    cut_visits: 1,
                    walk_ms: 500,
                    on_site_ms: 1_000,
                    vouch_only_visits: 0,
                    vouch_only_walk_ms: 0,
                },
            ]
        );
        let stake = |beacon: u32, driven, vouched, fell, rounds_unkeyed, redriven| Stake {
            seat: 0,
            beacon: AssetId::new(beacon),
            driven,
            vouched,
            fell,
            rounds_unkeyed,
            redriven,
        };
        assert_eq!(
            counted.stakes,
            vec![
                stake(b, 1, Some(2), None, 1, false),
                stake(c, 1, None, Some(2), 2, false),
                stake(d, 3, None, None, 2, true),
            ]
        );
    }

    /// A line that names a seat past the match's, or a value the layout does
    /// not read, is this build and the sim disagreeing: refused, never
    /// counted.
    #[test]
    fn a_line_this_build_cannot_read_is_refused() {
        let past = vec![line(1, 1, EventKind::StakeVouched, 3)];
        assert!(holdfast_of(&past, 2, 1, 0).is_err());
        let unread = vec![about(line(1, 1, EventKind::ChallengeRead, 0), 1, 1 << 40)];
        assert!(holdfast_of(&unread, 2, 1, 0).is_err());
        let no_walk = vec![line(1, 1, EventKind::VisitStarted, 0)];
        assert!(holdfast_of(&no_walk, 2, 1, 0).is_err());
        let dropped = holdfast_of(&[], 2, 1, 3).expect("nothing to read");
        assert!(!dropped.complete, "a replay that dropped events says so");
    }
}
