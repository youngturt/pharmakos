// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the AI play harness measures before M5 closes, counted from the
//! events a replay kept whole (`study.md`, section 7; `s4-plan.md`, section
//! 8.7).
//!
//! Like [`super::holdfast`], these read the sim's own events ([`Kept`]), one
//! line a seat, every seat listed so that a zero is said and not left out,
//! recorded and not tuned on (item 227, point 35):
//!
//! * **Houses** (`houses`): the Proving Houses the seat stood (its
//!   `structure_completed` lines of the House's kind).
//! * **The algs granted** (`algs`, `first_alg_round`): each `licence_awarded`
//!   line of an alg or a part (a step of a study line, so neither Spire's
//!   licence), with the round whose settlement granted it,
//!   in the order granted; and the first such round, `null` for a seat the
//!   Ledger granted none. The time to the first alg, in rounds: a grant comes
//!   only at a settlement (`study.md`, section 3.1).
//! * **Proof** (`proof_entered`, `steps_granted`, by line): each
//!   `proof_entered` line's proof and the steps it granted, summed per line;
//!   `books_clean`, `countersigns` and `benches_lost` count their lines, and
//!   `loose_lost` the loose proof the lost benches took with them.
//! * **Challenges passed** (`challenges_passed`, `challenges_kept`): each
//!   `challenge_passed` line, and of those the ones whose proof was kept (its
//!   Stake witnessed) rather than loose. The sim tells one only at a Stake
//!   with a bench on a line still open, once per machine per stranger per
//!   Push, so the count stops once the seat's lines are complete: it is proof
//!   earned, not every challenge a raid met. [`super::holdfast`]'s
//!   `challenge` counts every challenge read and the shots opened on one.
//! * **Own fire** (`own_fire_shots`, `own_fire_blasts`, `own_hit`): each
//!   `own_fire` line, a card's shot on one of the seat's own or a shell's
//!   blast with the seat's own inside, and how many of the seat's own the
//!   hits held in all. It is logged only for a machine homed to a Stake with
//!   a finished House (`study.md`, section 3.4), so a seat with no House
//!   reports none, whatever its guns did; [`super::shots`] counts every gun's
//!   losses to its own fire.
//!
//! What none of these counts is what the sim's bus dropped: `complete` is
//! false when it dropped any event, since a lost line can move every count.

use pharmakos_proto::gp::v1::Licence;
use pharmakos_proto::json::Json;
use pharmakos_sim::events::{Event, EventKind, OwnFire};
use pharmakos_sim::study::Line;
use pharmakos_sim::tables::StructureKind;

use crate::exit::Failure;
use crate::scenario::nightly::number;
use crate::scenario::run::Kept;

/// One alg (or part) the Ledger granted a seat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grant {
    /// The licence granted.
    pub licence: Licence,
    /// The round whose settlement granted it, from 1.
    pub round: u32,
}

/// One seat's proof on one line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LineProof {
    /// The line.
    pub line: Line,
    /// The proof the Ledger entered on it, summed over the settlements.
    pub proof_entered: u64,
    /// The steps the Ledger granted by it.
    pub steps_granted: u64,
}

/// One seat's study.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeatStudy {
    /// The seat.
    pub seat: u8,
    /// Proving Houses stood.
    pub houses: u64,
    /// The algs and parts granted, in the order granted.
    pub algs: Vec<Grant>,
    /// Proof entered and steps granted, one entry a line in [`Line::ALL`]'s
    /// order.
    pub lines: Vec<LineProof>,
    /// `book_clean` lines.
    pub books_clean: u64,
    /// `stake_countersigned` lines.
    pub countersigns: u64,
    /// `bench_lost` lines.
    pub benches_lost: u64,
    /// The loose proof those benches lost.
    pub loose_lost: u64,
    /// `challenge_passed` lines.
    pub challenges_passed: u64,
    /// Of those, the ones whose proof was kept.
    pub challenges_kept: u64,
    /// `own_fire` lines told for a card's shot.
    pub own_fire_shots: u64,
    /// `own_fire` lines told for a shell's blast.
    pub own_fire_blasts: u64,
    /// How many of the seat's own those hits held.
    pub own_hit: u64,
}

impl SeatStudy {
    /// The first round the Ledger granted the seat an alg or a part in.
    #[must_use]
    pub fn first_alg_round(&self) -> Option<u32> {
        self.algs.iter().map(|grant| grant.round).min()
    }
}

/// M5's counts for one match.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Study {
    /// Whether the sim's bus dropped no event over the replay.
    pub complete: bool,
    /// One line a seat, in seat order.
    pub seats: Vec<SeatStudy>,
}

/// Count M5's measures over `kept`, for a match of `seats` seats whose bus
/// dropped `dropped` events.
///
/// # Errors
///
/// [`crate::exit::Exit::Internal`] for a line this module reads that names no
/// seat or a seat past the match's, a value it cannot read, and a count past
/// a `u64`: each is the sim and this build disagreeing, which no match's
/// folder can cause.
pub fn study_of(kept: &[Kept], seats: u32, dropped: u64) -> Result<Study, Failure> {
    let seats = u8::try_from(seats)
        .map_err(|_| Failure::internal("a match of more seats than a u8 names"))?;
    let mut lines: Vec<SeatStudy> = (0..seats)
        .map(|seat| SeatStudy {
            seat,
            houses: 0,
            algs: Vec::new(),
            lines: Line::ALL
                .iter()
                .map(|line| LineProof {
                    line: *line,
                    proof_entered: 0,
                    steps_granted: 0,
                })
                .collect(),
            books_clean: 0,
            countersigns: 0,
            benches_lost: 0,
            loose_lost: 0,
            challenges_passed: 0,
            challenges_kept: 0,
            own_fire_shots: 0,
            own_fire_blasts: 0,
            own_hit: 0,
        })
        .collect();
    for kept in kept {
        read(&mut lines, seats, kept)?;
    }
    Ok(Study {
        complete: dropped == 0,
        seats: lines,
    })
}

/// Count one line.
fn read(lines: &mut [SeatStudy], seats: u8, kept: &Kept) -> Result<(), Failure> {
    let event = &kept.event;
    match event.kind {
        EventKind::StructureCompleted
            if event.value == i64::from(StructureKind::ProvingHouse.id()) =>
        {
            add(&mut line_of(lines, seats, event)?.houses, 1)
        }
        EventKind::LicenceAwarded => {
            let licence = u8::try_from(event.value)
                .ok()
                .and_then(pharmakos_sim::licence::licence_of)
                .ok_or_else(|| unreadable(event))?;
            if Line::of_step(licence).is_some() {
                line_of(lines, seats, event)?.algs.push(Grant {
                    licence,
                    round: kept.round,
                });
            }
            Ok(())
        }
        EventKind::ProofEntered => {
            let line = u8::try_from(event.value & 0xFF)
                .ok()
                .and_then(Line::from_id)
                .ok_or_else(|| unreadable(event))?;
            let steps = part(event, 8, 0xFF)?;
            let proof = part(event, 16, i64::MAX >> 16)?;
            let entry = line_of(lines, seats, event)?
                .lines
                .iter_mut()
                .find(|entry| entry.line == line)
                .ok_or_else(|| Failure::internal("a line `Line::ALL` lacks"))?;
            add(&mut entry.proof_entered, proof)?;
            add(&mut entry.steps_granted, steps)
        }
        EventKind::BookClean => add(&mut line_of(lines, seats, event)?.books_clean, 1),
        EventKind::StakeCountersigned => add(&mut line_of(lines, seats, event)?.countersigns, 1),
        EventKind::BenchLost => {
            u8::try_from(event.value & 0xFF)
                .ok()
                .and_then(Line::from_id)
                .ok_or_else(|| unreadable(event))?;
            let loose = part(event, 8, i64::MAX >> 8)?;
            let line = line_of(lines, seats, event)?;
            add(&mut line.benches_lost, 1)?;
            add(&mut line.loose_lost, loose)
        }
        EventKind::ChallengePassed => {
            // The stranger in bits 0-31 and whether the proof was kept in bit
            // 32; any bit above is a layout this build does not know.
            if part(event, 33, i64::MAX >> 33)? != 0 {
                return Err(unreadable(event));
            }
            let kept_proof = part(event, 32, 1)? == 1;
            let line = line_of(lines, seats, event)?;
            add(&mut line.challenges_passed, 1)?;
            if kept_proof {
                add(&mut line.challenges_kept, 1)?;
            }
            Ok(())
        }
        EventKind::OwnFire => {
            let fire = OwnFire::of(event.value).ok_or_else(|| unreadable(event))?;
            let line = line_of(lines, seats, event)?;
            if fire.card == 0 {
                add(&mut line.own_fire_blasts, 1)?;
            } else {
                add(&mut line.own_fire_shots, 1)?;
            }
            add(&mut line.own_hit, u64::from(fire.own))
        }
        _ => Ok(()),
    }
}

/// The bits of `event`'s value from `shift`, masked by `mask`. Every value
/// this module reads is laid out in bits 0-62, so a negative one (bit 63 set)
/// is refused rather than read through the mask.
fn part(event: &Event, shift: u32, mask: i64) -> Result<u64, Failure> {
    if event.value < 0 {
        return Err(unreadable(event));
    }
    event
        .value
        .checked_shr(shift)
        .map(|value| value & mask)
        .and_then(|value| u64::try_from(value).ok())
        .ok_or_else(|| unreadable(event))
}

/// The line of `lines` for the seat `event` names, held to the match's seats.
fn line_of<'a>(
    lines: &'a mut [SeatStudy],
    seats: u8,
    event: &Event,
) -> Result<&'a mut SeatStudy, Failure> {
    let seat = seat_of(event, seats)?;
    lines
        .iter_mut()
        .find(|line| line.seat == seat)
        .ok_or_else(|| Failure::internal("a seat the match's list lacks"))
}

/// The seat `event` names, held to a match of `seats`.
pub(super) fn seat_of(event: &Event, seats: u8) -> Result<u8, Failure> {
    let seat = event
        .seat
        .map(pharmakos_sim::tables::SeatId::raw)
        .ok_or_else(|| {
            Failure::internal(format!(
                "the sim emitted `{}` for no seat",
                event.kind.name()
            ))
        })?;
    if seat >= seats {
        return Err(Failure::internal(format!(
            "the sim emitted `{}` for seat {seat} of a match of {seats}",
            event.kind.name()
        )));
    }
    Ok(seat)
}

/// A value this build cannot read.
pub(super) fn unreadable(event: &Event) -> Failure {
    Failure::internal(format!(
        "the sim emitted `{}` with a value this build cannot read: {}",
        event.kind.name(),
        event.value
    ))
}

/// Add `more` to `count`, refusing a count past a `u64`.
pub(super) fn add(count: &mut u64, more: u64) -> Result<(), Failure> {
    *count = count
        .checked_add(more)
        .ok_or_else(|| Failure::internal("more events than a u64 counts"))?;
    Ok(())
}

/// A licence's name in the tally: the rules' and the card words' own
/// spelling.
#[must_use]
pub const fn licence_name(licence: Licence) -> &'static str {
    match licence {
        Licence::Unspecified => "unspecified",
        Licence::ResonanceSpire => "resonance_spire",
        Licence::Arming => "arming",
        Licence::ClearLine => "clear_line",
        Licence::ClearBlast => "clear_blast",
        Licence::TargetChoice => "target_choice",
        Licence::KinTag => "kin_tag",
        Licence::KinNetwork => "kin_network",
        Licence::SensorSpire => "sensor_spire",
        Licence::RadioMast => "radio_mast",
    }
}

/// A line's name in the tally.
#[must_use]
pub const fn line_name(line: Line) -> &'static str {
    match line {
        Line::Judgement => "judgement",
        Line::Kin => "kin",
    }
}

/// The counts as the tally's `study` member, and an arena match's.
#[must_use]
pub fn render(study: &Study) -> Json {
    let object = |members: Vec<(&str, Json)>| {
        Json::Object(
            members
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    };
    let seats = study
        .seats
        .iter()
        .map(|seat| {
            object(vec![
                ("seat", number(&seat.seat)),
                ("houses", number(&seat.houses)),
                (
                    "first_alg_round",
                    match seat.first_alg_round() {
                        Some(round) => number(&round),
                        None => Json::Null,
                    },
                ),
                (
                    "algs",
                    Json::Array(
                        seat.algs
                            .iter()
                            .map(|grant| {
                                object(vec![
                                    ("alg", Json::String(licence_name(grant.licence).to_owned())),
                                    ("round", number(&grant.round)),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "lines",
                    Json::Array(
                        seat.lines
                            .iter()
                            .map(|entry| {
                                object(vec![
                                    ("line", Json::String(line_name(entry.line).to_owned())),
                                    ("proof_entered", number(&entry.proof_entered)),
                                    ("steps_granted", number(&entry.steps_granted)),
                                ])
                            })
                            .collect(),
                    ),
                ),
                ("books_clean", number(&seat.books_clean)),
                ("countersigns", number(&seat.countersigns)),
                ("benches_lost", number(&seat.benches_lost)),
                ("loose_lost", number(&seat.loose_lost)),
                ("challenges_passed", number(&seat.challenges_passed)),
                ("challenges_kept", number(&seat.challenges_kept)),
                ("own_fire_shots", number(&seat.own_fire_shots)),
                ("own_fire_blasts", number(&seat.own_fire_blasts)),
                ("own_hit", number(&seat.own_hit)),
            ])
        })
        .collect();
    object(vec![
        ("complete", Json::Bool(study.complete)),
        ("seats", Json::Array(seats)),
    ])
}

#[cfg(test)]
mod tests {
    use super::{Grant, render, study_of};
    use crate::scenario::run::Kept;
    use pharmakos_proto::gp::v1::Licence;
    use pharmakos_sim::events::{Event, EventKind};
    use pharmakos_sim::math::quantity::Tick;
    use pharmakos_sim::study::Line;
    use pharmakos_sim::tables::{SeatId, StructureKind};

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
    fn m5s_measures_are_counted_from_the_lines() {
        let house = i64::from(StructureKind::ProvingHouse.id());
        let judgement = i64::from(Line::Judgement.id());
        let kin = i64::from(Line::Kin.id());
        let kept = vec![
            line(1, EventKind::StructureCompleted, 0, house),
            line(1, EventKind::BookClean, 0, 40),
            line(1, EventKind::ChallengePassed, 0, (1 << 32) | 7),
            line(1, EventKind::ChallengePassed, 0, 9),
            line(1, EventKind::ProofEntered, 0, judgement | (500 << 16)),
            line(2, EventKind::StakeCountersigned, 0, 30),
            line(
                2,
                EventKind::ProofEntered,
                0,
                judgement | (1 << 8) | (900 << 16),
            ),
            line(
                2,
                EventKind::LicenceAwarded,
                0,
                i64::from(i32::from(Licence::Arming)),
            ),
            line(
                2,
                EventKind::LicenceAwarded,
                1,
                i64::from(i32::from(Licence::ResonanceSpire)),
            ),
            line(
                2,
                EventKind::LicenceAwarded,
                1,
                i64::from(i32::from(Licence::SensorSpire)),
            ),
            line(3, EventKind::BenchLost, 1, kin | (12 << 8)),
            line(
                3,
                EventKind::LicenceAwarded,
                1,
                i64::from(i32::from(Licence::KinTag)),
            ),
        ];
        let study = study_of(&kept, 2, 0).expect("every line reads");
        assert!(study.complete);
        let [zero, one] = study.seats.as_slice() else {
            panic!("a line a seat: {study:?}");
        };
        assert_eq!(zero.houses, 1);
        assert_eq!(zero.books_clean, 1);
        assert_eq!(zero.countersigns, 1);
        assert_eq!((zero.challenges_passed, zero.challenges_kept), (2, 1));
        assert_eq!(
            zero.algs,
            vec![Grant {
                licence: Licence::Arming,
                round: 2
            }]
        );
        assert_eq!(zero.first_alg_round(), Some(2));
        let judged = zero.lines.first().expect("the judgement line");
        assert_eq!((judged.proof_entered, judged.steps_granted), (1400, 1));
        // Neither Spire's licence is a step of a line, so seat 1's first alg
        // is the kin tag, in round 3.
        assert_eq!(one.first_alg_round(), Some(3));
        assert_eq!((one.benches_lost, one.loose_lost), (1, 12));
        let rendered = render(&study);
        let text = crate::scenario::nightly::compact(&rendered);
        assert!(text.contains("\"alg\": \"kin_tag\""), "{text}");
    }

    #[test]
    fn a_line_this_build_cannot_read_is_refused() {
        let no_line = vec![line(1, EventKind::ProofEntered, 0, 0xFE)];
        assert!(study_of(&no_line, 1, 0).is_err());
        let past_the_seats = vec![line(1, EventKind::BookClean, 2, 1)];
        assert!(study_of(&past_the_seats, 2, 0).is_err());
        // A line this build reads in the low byte, so only the sign refuses it.
        let negative = vec![line(
            1,
            EventKind::ProofEntered,
            0,
            i64::from(Line::Judgement.id()) | i64::MIN,
        )];
        assert!(study_of(&negative, 1, 0).is_err(), "bit 63 is no layout");
        let high_bits = vec![line(1, EventKind::ChallengePassed, 0, 1 << 40)];
        assert!(study_of(&high_bits, 1, 0).is_err(), "bits above 32");
        let no_licence = vec![line(1, EventKind::LicenceAwarded, 0, 99)];
        assert!(
            study_of(&no_licence, 1, 0).is_err(),
            "a licence no build names"
        );
        let mut no_seat = line(1, EventKind::BookClean, 0, 1);
        no_seat.event.seat = None;
        assert!(
            study_of(&[no_seat], 1, 0).is_err(),
            "a seat's line names a seat"
        );
        let dropped = study_of(&[], 1, 3).expect("no line to read");
        assert!(!dropped.complete, "a replay that dropped events says so");
    }
}
