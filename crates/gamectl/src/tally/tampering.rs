// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the AI play harness measures of M6, tampering: strips, marks and
//! scans, counted from the events a replay kept whole (`study.md`, sections
//! 3.4, 3.5 and 3.8; `s4-plan.md`, section 8.8).
//!
//! Like [`super::study`], these read the sim's own events ([`Kept`]), one
//! line a seat, every seat listed so that a zero is said and not left out,
//! recorded and not tuned on (item 227, point 35):
//!
//! * **Strips by the seat's commander** (`machines_stripped`,
//!   `stakes_stripped`, `strips_broken`, `first_strip_round`): each
//!   `tamper_done` line, by whether it was one machine's or a whole Stake's;
//!   each `tamper_broken` line, work that broke before it was done; and the
//!   first round a strip was finished in, `null` for a seat that finished
//!   none. A step that never began the work is neither: the feed's
//!   `step_failed` lines in the tally's own `counts` hold it.
//! * **Marks against the seat** (`hands_seen`, `log_anomalies`): each
//!   `marked_against` line, by its cause. One is made only against a Stake
//!   not already in doubt, so the two summed are the times a Stake of the
//!   seat's fell in doubt, and a strip nobody saw is in neither.
//! * **Scans by the seat's commander** (`scans`, `scans_mended`,
//!   `doubts_cleared`): each `stake_scanned` line, and of those the ones that
//!   found a machine stripped and the ones that ended a doubt.
//!
//! What none of these counts is what the sim's bus dropped: `complete` is
//! false when it dropped any event, since a lost line can move every count.

use pharmakos_proto::json::Json;
use pharmakos_sim::events::EventKind;
use pharmakos_sim::tamper::{Mark, ScanFound, Stripped};

use super::study::{add, seat_of, unreadable};
use crate::exit::Failure;
use crate::scenario::nightly::number;
use crate::scenario::run::Kept;

/// One seat's tampering, done and suffered.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SeatTampering {
    /// The seat.
    pub seat: u8,
    /// Machines its commander stripped, one at a time.
    pub machines_stripped: u64,
    /// Whole Stakes its commander stripped.
    pub stakes_stripped: u64,
    /// Its commander's work at a target that broke before it was done.
    pub strips_broken: u64,
    /// The first round its commander finished a strip in.
    pub first_strip_round: Option<u32>,
    /// Marks against its Stakes for a hand seen at work.
    pub hands_seen: u64,
    /// Marks against its Stakes for a House's log that did not match.
    pub log_anomalies: u64,
    /// Scans its commander finished.
    pub scans: u64,
    /// Of those, the ones that found a machine stripped, and mended it.
    pub scans_mended: u64,
    /// Of those, the ones that ended a doubt.
    pub doubts_cleared: u64,
}

/// M6's counts for one match.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tampering {
    /// Whether the sim's bus dropped no event over the replay.
    pub complete: bool,
    /// One line a seat, in seat order.
    pub seats: Vec<SeatTampering>,
}

/// Count M6's measures over `kept`, for a match of `seats` seats whose bus
/// dropped `dropped` events.
///
/// # Errors
///
/// [`crate::exit::Exit::Internal`] for a line this module reads that names no
/// seat or a seat past the match's, a value it cannot read, and a count past
/// a `u64`: each is the sim and this build disagreeing, which no match's
/// folder can cause.
pub fn tampering_of(kept: &[Kept], seats: u32, dropped: u64) -> Result<Tampering, Failure> {
    let seats = u8::try_from(seats)
        .map_err(|_| Failure::internal("a match of more seats than a u8 names"))?;
    let mut lines: Vec<SeatTampering> = (0..seats)
        .map(|seat| SeatTampering {
            seat,
            ..SeatTampering::default()
        })
        .collect();
    for kept in kept {
        read(&mut lines, seats, kept)?;
    }
    Ok(Tampering {
        complete: dropped == 0,
        seats: lines,
    })
}

/// Count one line.
fn read(lines: &mut [SeatTampering], seats: u8, kept: &Kept) -> Result<(), Failure> {
    let event = &kept.event;
    if !matches!(
        event.kind,
        EventKind::TamperDone
            | EventKind::TamperBroken
            | EventKind::MarkedAgainst
            | EventKind::StakeScanned
    ) {
        return Ok(());
    }
    let seat = seat_of(event, seats)?;
    let line = lines
        .iter_mut()
        .find(|line| line.seat == seat)
        .ok_or_else(|| Failure::internal("a seat the match's list lacks"))?;
    match event.kind {
        EventKind::TamperDone => {
            // The events come in tick order, so the first seen is the first.
            if line.first_strip_round.is_none() {
                line.first_strip_round = Some(kept.round);
            }
            match Stripped::of_value(event.value).ok_or_else(|| unreadable(event))? {
                Stripped::Machine(_) => add(&mut line.machines_stripped, 1),
                Stripped::Stake => add(&mut line.stakes_stripped, 1),
            }
        }
        EventKind::TamperBroken => add(&mut line.strips_broken, 1),
        EventKind::MarkedAgainst => {
            match Mark::of_value(event.value).ok_or_else(|| unreadable(event))? {
                Mark::HandSeen { .. } => add(&mut line.hands_seen, 1),
                Mark::LogAnomaly { .. } => add(&mut line.log_anomalies, 1),
            }
        }
        EventKind::StakeScanned => {
            let found = ScanFound::of_value(event.value).ok_or_else(|| unreadable(event))?;
            add(&mut line.scans, 1)?;
            add(&mut line.scans_mended, u64::from(found.stripped() > 0))?;
            add(&mut line.doubts_cleared, u64::from(found.doubt))
        }
        _ => Ok(()),
    }
}

/// The counts as the tally's `tampering` member, and an arena match's.
#[must_use]
pub fn render(tampering: &Tampering) -> Json {
    let object = |members: Vec<(&str, Json)>| {
        Json::Object(
            members
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    };
    let seats = tampering
        .seats
        .iter()
        .map(|seat| {
            object(vec![
                ("seat", number(&seat.seat)),
                ("machines_stripped", number(&seat.machines_stripped)),
                ("stakes_stripped", number(&seat.stakes_stripped)),
                ("strips_broken", number(&seat.strips_broken)),
                (
                    "first_strip_round",
                    match seat.first_strip_round {
                        Some(round) => number(&round),
                        None => Json::Null,
                    },
                ),
                ("hands_seen", number(&seat.hands_seen)),
                ("log_anomalies", number(&seat.log_anomalies)),
                ("scans", number(&seat.scans)),
                ("scans_mended", number(&seat.scans_mended)),
                ("doubts_cleared", number(&seat.doubts_cleared)),
            ])
        })
        .collect();
    object(vec![
        ("complete", Json::Bool(tampering.complete)),
        ("seats", Json::Array(seats)),
    ])
}

#[cfg(test)]
mod tests {
    use super::{SeatTampering, render, tampering_of};
    use crate::scenario::run::Kept;
    use pharmakos_sim::events::{Event, EventKind};
    use pharmakos_sim::math::quantity::Tick;
    use pharmakos_sim::tables::{SeatId, StructureKind};
    use pharmakos_sim::tamper::{Mark, ScanFound, Stripped};

    fn line(round: u32, kind: EventKind, seat: u8, value: i64) -> Kept {
        Kept {
            round,
            event: Event {
                tick: Tick::new(round.saturating_mul(100)),
                seq: 0,
                kind,
                seat: Some(SeatId::new(seat)),
                subject: None,
                at: None,
                value,
                told_at: None,
                knower: None,
            },
        }
    }

    #[test]
    fn m6s_measures_are_counted_from_the_lines() {
        let sentry = StructureKind::Sentry;
        let hand = Mark::HandSeen {
            by: SeatId::new(1),
            machine: Some(sentry),
        };
        let scan = |sentries, doubt| {
            ScanFound {
                sentries,
                doubt,
                ..ScanFound::default()
            }
            .encode()
        };
        let kept = vec![
            line(2, EventKind::TamperBroken, 1, 40),
            line(
                3,
                EventKind::TamperDone,
                1,
                Stripped::Machine(sentry).encode(),
            ),
            line(3, EventKind::MarkedAgainst, 0, hand.encode()),
            line(4, EventKind::TamperDone, 1, Stripped::Stake.encode()),
            line(
                4,
                EventKind::MarkedAgainst,
                0,
                Mark::LogAnomaly { machine: None }.encode(),
            ),
            line(4, EventKind::StakeScanned, 0, scan(2, true)),
            line(5, EventKind::StakeScanned, 0, scan(0, true)),
            line(5, EventKind::StakeScanned, 0, scan(0, false)),
            line(5, EventKind::BookClean, 0, 1),
        ];
        let tampering = tampering_of(&kept, 2, 0).expect("every line reads");
        assert!(tampering.complete);
        assert_eq!(
            tampering.seats,
            vec![
                SeatTampering {
                    seat: 0,
                    hands_seen: 1,
                    log_anomalies: 1,
                    scans: 3,
                    scans_mended: 1,
                    doubts_cleared: 2,
                    ..SeatTampering::default()
                },
                SeatTampering {
                    seat: 1,
                    machines_stripped: 1,
                    stakes_stripped: 1,
                    strips_broken: 1,
                    first_strip_round: Some(3),
                    ..SeatTampering::default()
                },
            ]
        );
        let text = crate::scenario::nightly::compact(&render(&tampering));
        assert!(text.contains("\"first_strip_round\": null"), "{text}");
        assert!(text.contains("\"first_strip_round\": 3"), "{text}");
    }

    #[test]
    fn a_line_this_build_cannot_read_is_refused() {
        for kind in [
            EventKind::TamperDone,
            EventKind::MarkedAgainst,
            EventKind::StakeScanned,
        ] {
            assert!(
                tampering_of(&[line(1, kind, 0, i64::MIN)], 1, 0).is_err(),
                "{kind:?}"
            );
        }
        let past_the_seats = line(1, EventKind::TamperBroken, 2, 1);
        assert!(tampering_of(&[past_the_seats], 2, 0).is_err());
        let mut no_seat = line(1, EventKind::TamperBroken, 0, 1);
        no_seat.event.seat = None;
        assert!(tampering_of(&[no_seat], 1, 0).is_err());
        let dropped = tampering_of(&[], 1, 3).expect("no line to read");
        assert!(!dropped.complete, "a replay that dropped events says so");
    }
}
