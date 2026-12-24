// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the AI play harness measures before S4's slice 1 closes, counted from
//! the events a replay kept whole (`s4-plan.md`, section 7; decisions-log
//! item 258).
//!
//! The feed carries a line's kind, words and audience and not its value, so
//! these counts read the sim's own events ([`Kept`]), which the tally's
//! replay keeps beside the feed. Each is per seat, recorded and not tuned on
//! (item 227, point 35):
//!
//! * **Sentries built**: `structure_completed` lines whose kind is the
//!   Sentry's, by seat.
//! * **Losses to the seat's own fire**: `killing_shot` lines whose victim is
//!   the firer's own seat's, by round, seat, cause, victim and firer. The
//!   cause is the plan's: `commander` (the seat's commander), `repair` (a
//!   repair drone), `mining` (a mining drone), `pursuit` (a unit chasing: out
//!   with its Attack beacon's launched force, or a Defend beacon's guard
//!   while its guards have a quarry; a unit answering fire from where it
//!   stands is not pursuing) and `other` (anything else, named by `victim`).
//!   A firer whose row had gone when its shot landed (a mortar's shell can
//!   outlive its mortar) is named `null`.
//! * **Commander deaths to the seat's own fire**: the `commander` cause's
//!   count, per seat, every seat listed, so a zero is said and not left out.
//! * **The first Sentry**: each seat's first Sentry to stand (its first
//!   `structure_completed` of the Sentry's kind), and how many of the seat's
//!   own drones it destroyed. The newcomer the plan asks about is read as the
//!   seat played from outside (`outside_seat`): the program playing it stands
//!   in for a newcomer. The plan's newcomer is a person in the Probation
//!   match, which these commands never play; the reading is the main
//!   session's, and the owner can veto it.
//! * **Sentry credit against bystanders**: the kill credit a seat was paid
//!   for a destruction whose killing shot was its own Sentry's, on another
//!   seat's asset, where that seat had no launched Attack force going after
//!   the Sentry's seat ([`KillingShot::victim_attacking`]: one of its beacons
//!   or its commander, or a voxel inside the sphere of one of its beacons; a
//!   force still gathering is not attacking); with how many such
//!   destructions. The plan asks it of three-seat matches; it is counted in
//!   every match, and `seats` says which this was.
//!
//! **What none of these counts.** A death under a fallen region has no
//! killing shot (a collapse's damage carries no source, though it is credited
//! to the seats that cut it), so a seat's losses to its own mortar's
//! undermining are not among its own-fire losses. Like the counts, these
//! read only what the sim's bus kept: an event it dropped is in neither, and
//! `events_dropped` says how many were. The tally's `seats_played` says who
//! played each seat, for a count "per difficulty".
//!
//! A credit is the Sentry's when the killing shot was: the shot is told on
//! the tick its victim dies and the credit settled on that same tick, so a
//! `kill_credited` line is matched to the `killing_shot` of its tick and its
//! victim. A destruction a Sentry finished is the Sentry's credit even when
//! other guns wore the victim down first; the line says what share the seat
//! was paid, which is its whole damage's.

use std::collections::BTreeMap;
use std::num::NonZeroU8;

use pharmakos_proto::json::Json;
use pharmakos_sim::events::{Event, EventKind, KillingShot};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::tables::{StructureKind, UnitKind};

use crate::exit::Failure;
use crate::scenario::nightly::{number, text};
use crate::scenario::run::Kept;

/// Why a seat lost something to its own fire: the plan's causes, and
/// `other`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Cause {
    /// The seat's commander.
    Commander,
    /// A repair drone.
    Repair,
    /// A mining drone.
    Mining,
    /// A unit pursuing.
    Pursuit,
    /// Anything else.
    Other,
}

impl Cause {
    /// The cause of a shot's victim, the victim's kind first and then whether
    /// it was pursuing: a drone is its job, whatever it was doing.
    fn of(shot: &KillingShot) -> Cause {
        match victim_unit(shot) {
            Some(UnitKind::Commander) => Cause::Commander,
            Some(UnitKind::RepairDrone) => Cause::Repair,
            Some(UnitKind::MiningDrone) => Cause::Mining,
            _ if shot.victim_pursuing => Cause::Pursuit,
            _ => Cause::Other,
        }
    }

    /// The name the tally prints.
    const fn name(self) -> &'static str {
        match self {
            Cause::Commander => "commander",
            Cause::Repair => "repair",
            Cause::Mining => "mining",
            Cause::Pursuit => "pursuit",
            Cause::Other => "other",
        }
    }
}

/// One line of the losses to a seat's own fire.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OwnLoss {
    /// The round, counted from 1.
    pub round: u32,
    /// The seat that lost it, which fired the shot.
    pub seat: u8,
    /// Why.
    pub cause: Cause,
    /// What it was, by name.
    pub victim: &'static str,
    /// What fired the shot, by name, or `None` for a firer whose row had
    /// gone when its shot landed (a mortar's shell can outlive its mortar).
    pub firer: Option<&'static str>,
    /// How many.
    pub count: u64,
}

/// One seat's first Sentry, and the seat's own drones it destroyed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FirstSentry {
    /// The seat.
    pub seat: u8,
    /// Its first Sentry to stand, or `None` when it stood none.
    pub sentry: Option<AssetId>,
    /// How many of the seat's own drones that Sentry destroyed.
    pub own_drones_destroyed: u64,
}

/// One seat's Sentry credit against bystanders.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BystanderCredit {
    /// The seat paid.
    pub seat: u8,
    /// How many destructions.
    pub kills: u64,
    /// The `$` it was paid for them.
    pub credit: i64,
}

/// Slice 1's counts for one match, every seat listed in each per-seat list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shots {
    /// Sentries built, by seat: `(seat, count)`.
    pub sentries_built: Vec<(u8, u64)>,
    /// The losses to each seat's own fire, by round, seat, cause, victim and
    /// firer.
    pub own_fire: Vec<OwnLoss>,
    /// Commander deaths to each seat's own fire: `(seat, count)`.
    pub own_commander_deaths: Vec<(u8, u64)>,
    /// Each seat's first Sentry.
    pub first_sentry: Vec<FirstSentry>,
    /// Each seat's Sentry credit against bystanders.
    pub bystander_credit: Vec<BystanderCredit>,
}

/// A `killing_shot` line read: its tick, firer's seat, firer and value.
struct Shot {
    tick: u32,
    seat: u8,
    firer: AssetId,
    told: KillingShot,
}

/// Count slice 1's measures over `kept`, for a match of `seats` seats.
///
/// # Errors
///
/// [`crate::exit::Exit::Internal`] for a `killing_shot` whose value or
/// firer cannot be read, a line this module reads that names no seat, a seat
/// past the match's, and a count past a `u64` or a credit past an `i64`:
/// each is the sim and this build disagreeing, which no match's folder can
/// cause.
pub fn shots_of(kept: &[Kept], seats: u32) -> Result<Shots, Failure> {
    let seats = u8::try_from(seats)
        .map_err(|_| Failure::internal("a match of more seats than a u8 names"))?;
    let seat_of = |event: &Event| -> Result<u8, Failure> {
        let seat = event
            .seat
            .map(pharmakos_sim::tables::SeatId::raw)
            .ok_or_else(|| {
                Failure::internal(format!(
                    "the sim emitted `{}` for no seat",
                    event.kind.name()
                ))
            })?;
        if seat < seats {
            Ok(seat)
        } else {
            Err(Failure::internal(format!(
                "the sim emitted `{}` for seat {seat} of a match of {seats}",
                event.kind.name()
            )))
        }
    };
    let mut built = per_seat(seats);
    let mut first: BTreeMap<u8, AssetId> = BTreeMap::new();
    let mut shots: Vec<Shot> = Vec::new();
    let mut own: BTreeMap<(u32, u8, Cause, &'static str, Option<&'static str>), u64> =
        BTreeMap::new();
    for kept in kept {
        let event = &kept.event;
        match event.kind {
            EventKind::StructureCompleted
                if event.value == i64::from(StructureKind::Sentry.id()) =>
            {
                let seat = seat_of(event)?;
                bump(&mut built, seat, 1)?;
                if let Some(sentry) = event.subject {
                    first.entry(seat).or_insert(sentry);
                }
            }
            EventKind::KillingShot => {
                let seat = seat_of(event)?;
                let firer = event.subject.ok_or_else(|| {
                    Failure::internal("the sim emitted `killing_shot` with no firer")
                })?;
                let shot = KillingShot::of_value(event.value).ok_or_else(|| {
                    Failure::internal(format!(
                        "the sim emitted `killing_shot` with a value this build cannot read: {}",
                        event.value
                    ))
                })?;
                if shot.victim_seat.raw() == seat {
                    let key = (
                        kept.round,
                        seat,
                        Cause::of(&shot),
                        asset_name(shot.victim, shot.victim_kind)?.ok_or_else(|| {
                            Failure::internal("the sim told a killing shot on a victim of no kind")
                        })?,
                        asset_name(firer, shot.firer_kind)?,
                    );
                    add(own.entry(key).or_insert(0), 1)?;
                }
                shots.push(Shot {
                    tick: event.tick.raw(),
                    seat,
                    firer,
                    told: shot,
                });
            }
            _ => {}
        }
    }
    let bystander = bystander_credit(kept, &shots, seats, &seat_of)?;
    let mut commander = per_seat(seats);
    for ((_, seat, cause, _, _), count) in &own {
        if *cause == Cause::Commander {
            bump(&mut commander, *seat, *count)?;
        }
    }
    let first_sentry = first_sentries(seats, &first, &shots)?;
    Ok(Shots {
        sentries_built: built,
        own_fire: own
            .into_iter()
            .map(|((round, seat, cause, victim, firer), count)| OwnLoss {
                round,
                seat,
                cause,
                victim,
                firer,
                count,
            })
            .collect(),
        own_commander_deaths: commander,
        first_sentry,
        bystander_credit: bystander,
    })
}

/// Each seat's first Sentry, and how many of the seat's own drones (build,
/// mining and repair) its shots destroyed.
fn first_sentries(
    seats: u8,
    first: &BTreeMap<u8, AssetId>,
    shots: &[Shot],
) -> Result<Vec<FirstSentry>, Failure> {
    let mut lines = Vec::with_capacity(usize::from(seats));
    for seat in 0..seats {
        let sentry = first.get(&seat).copied();
        let mut destroyed = 0_u64;
        for shot in shots {
            let drone = matches!(
                victim_unit(&shot.told),
                Some(UnitKind::BuildDrone | UnitKind::MiningDrone | UnitKind::RepairDrone)
            );
            if Some(shot.firer) == sentry
                && shot.seat == seat
                && shot.told.victim_seat.raw() == seat
                && drone
            {
                add(&mut destroyed, 1)?;
            }
        }
        lines.push(FirstSentry {
            seat,
            sentry,
            own_drones_destroyed: destroyed,
        });
    }
    Ok(lines)
}

/// Each seat's Sentry credit against bystanders: the `kill_credited` lines
/// matched, by tick and victim, to a `killing_shot` of the seat's own Sentry
/// on a seat that was not attacking it.
fn bystander_credit(
    kept: &[Kept],
    shots: &[Shot],
    seats: u8,
    seat_of: &dyn Fn(&Event) -> Result<u8, Failure>,
) -> Result<Vec<BystanderCredit>, Failure> {
    let mut by_seat: Vec<BystanderCredit> = (0..seats)
        .map(|seat| BystanderCredit {
            seat,
            kills: 0,
            credit: 0,
        })
        .collect();
    for kept in kept {
        let event = &kept.event;
        if event.kind != EventKind::KillCredited {
            continue;
        }
        let seat = seat_of(event)?;
        let Some(victim) = event.subject else {
            return Err(Failure::internal(
                "the sim emitted `kill_credited` about nothing",
            ));
        };
        let sentrys = shots.iter().any(|shot| {
            shot.tick == event.tick.raw()
                && shot.told.victim == victim
                && shot.seat == seat
                && shot.firer.tag() == AssetId::TAG_STRUCTURE
                && shot.told.firer_kind.map(NonZeroU8::get) == Some(StructureKind::Sentry.id())
                && shot.told.victim_seat.raw() != seat
                && !shot.told.victim_attacking
        });
        if !sentrys {
            continue;
        }
        let Some(line) = by_seat.get_mut(usize::from(seat)) else {
            return Err(Failure::internal("a seat the match's list lacks"));
        };
        add(&mut line.kills, 1)?;
        line.credit = line
            .credit
            .checked_add(event.value)
            .ok_or_else(|| Failure::internal("more credit than an i64 counts"))?;
    }
    Ok(by_seat)
}

/// A count for every seat of a match of `seats`, each at zero.
fn per_seat(seats: u8) -> Vec<(u8, u64)> {
    (0..seats).map(|seat| (seat, 0)).collect()
}

/// Add `more` to `seat`'s line of `lines`.
fn bump(lines: &mut [(u8, u64)], seat: u8, more: u64) -> Result<(), Failure> {
    let (_, count) = lines
        .get_mut(usize::from(seat))
        .ok_or_else(|| Failure::internal("a seat the match's list lacks"))?;
    add(count, more)
}

/// Add `more` to `count`, refusing a count past a `u64`.
fn add(count: &mut u64, more: u64) -> Result<(), Failure> {
    *count = count
        .checked_add(more)
        .ok_or_else(|| Failure::internal("more events than a u64 counts"))?;
    Ok(())
}

/// A shot's victim's unit kind, when the victim is a unit of a kind this
/// build names.
fn victim_unit(shot: &KillingShot) -> Option<UnitKind> {
    if shot.victim.tag() != AssetId::TAG_UNIT {
        return None;
    }
    shot.victim_kind
        .map(NonZeroU8::get)
        .and_then(UnitKind::from_id)
}

/// An asset's name, by its id's table and its kind: the view's subtype for a
/// unit or a structure (`raider`, `sentry`) and `beacon` for a beacon; `None`
/// for a unit or a structure the line gives no kind, which a firer whose row
/// had gone is.
///
/// # Errors
///
/// [`crate::exit::Exit::Internal`] for a kind this build does not name and an
/// asset of a table no shot is fired from or at: the sim and this build
/// disagreeing.
fn asset_name(asset: AssetId, kind: Option<NonZeroU8>) -> Result<Option<&'static str>, Failure> {
    let unnamed = || {
        Failure::internal(format!(
            "the sim told a killing shot naming an asset {} of a kind this build does not name",
            asset.raw()
        ))
    };
    let Some(kind) = kind.map(NonZeroU8::get) else {
        return match asset.tag() {
            AssetId::TAG_BEACON => Ok(Some("beacon")),
            AssetId::TAG_UNIT | AssetId::TAG_STRUCTURE => Ok(None),
            _ => Err(unnamed()),
        };
    };
    match asset.tag() {
        AssetId::TAG_UNIT => UnitKind::from_id(kind)
            .map(|kind| Some(pharmakos_gateway::view::unit_subtype(kind)))
            .ok_or_else(unnamed),
        AssetId::TAG_STRUCTURE => StructureKind::from_id(kind)
            .map(|kind| Some(pharmakos_gateway::view::structure_subtype(kind)))
            .ok_or_else(unnamed),
        _ => Err(unnamed()),
    }
}

/// The counts as the tally's `shots` member.
#[must_use]
pub fn render(shots: &Shots) -> Json {
    let per_seat = |name: &str, lines: &[(u8, u64)]| {
        Json::Array(
            lines
                .iter()
                .map(|(seat, count)| {
                    Json::Object(vec![
                        (String::from("seat"), number(seat)),
                        (name.to_owned(), number(count)),
                    ])
                })
                .collect(),
        )
    };
    Json::Object(vec![
        (
            String::from("sentries_built"),
            per_seat("count", &shots.sentries_built),
        ),
        (
            String::from("own_fire"),
            Json::Array(
                shots
                    .own_fire
                    .iter()
                    .map(|loss| {
                        Json::Object(vec![
                            (String::from("round"), number(&loss.round)),
                            (String::from("seat"), number(&loss.seat)),
                            (String::from("cause"), text(loss.cause.name())),
                            (String::from("victim"), text(loss.victim)),
                            (
                                String::from("firer"),
                                match loss.firer {
                                    Some(firer) => text(firer),
                                    None => Json::Null,
                                },
                            ),
                            (String::from("count"), number(&loss.count)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            String::from("own_commander_deaths"),
            per_seat("count", &shots.own_commander_deaths),
        ),
        (
            String::from("first_sentry"),
            Json::Array(
                shots
                    .first_sentry
                    .iter()
                    .map(|first| {
                        Json::Object(vec![
                            (String::from("seat"), number(&first.seat)),
                            (
                                String::from("sentry"),
                                match first.sentry {
                                    Some(sentry) => number(&sentry.raw()),
                                    None => Json::Null,
                                },
                            ),
                            (
                                String::from("own_drones_destroyed"),
                                number(&first.own_drones_destroyed),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            String::from("bystander_credit"),
            Json::Array(
                shots
                    .bystander_credit
                    .iter()
                    .map(|line| {
                        Json::Object(vec![
                            (String::from("seat"), number(&line.seat)),
                            (String::from("kills"), number(&line.kills)),
                            (String::from("credit"), number(&line.credit)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::{BystanderCredit, Cause, FirstSentry, OwnLoss, shots_of};
    use crate::exit::Exit;
    use crate::scenario::run::Kept;
    use core::num::NonZeroU8;
    use pharmakos_sim::events::{Event, EventKind, KillingShot};
    use pharmakos_sim::knowledge::AssetId;
    use pharmakos_sim::math::quantity::Tick;
    use pharmakos_sim::tables::{SeatId, StructureId, StructureKind, UnitId, UnitKind};

    fn unit(id: u32) -> AssetId {
        AssetId::of_unit(UnitId::new(id)).expect("an id")
    }

    fn structure(id: u32) -> AssetId {
        AssetId::of_structure(StructureId::new(id)).expect("an id")
    }

    fn kept(
        round: u32,
        tick: u32,
        kind: EventKind,
        seat: u8,
        subject: AssetId,
        value: i64,
    ) -> Kept {
        Kept {
            round,
            event: Event {
                tick: Tick::new(tick),
                seq: 0,
                kind,
                seat: Some(SeatId::new(seat)),
                subject: Some(subject),
                at: None,
                value,
                told_at: None,
                knower: None,
            },
        }
    }

    fn sentry_stood(round: u32, seat: u8, sentry: AssetId) -> Kept {
        kept(
            round,
            1,
            EventKind::StructureCompleted,
            seat,
            sentry,
            i64::from(StructureKind::Sentry.id()),
        )
    }

    /// A shot of `seat`'s `firer` (a Sentry's kind) on `victim`, a unit of
    /// `kind` of `victim_seat`.
    fn shot(
        round: u32,
        tick: u32,
        seat: u8,
        firer: AssetId,
        (victim, victim_seat, kind): (AssetId, u8, UnitKind),
        (pursuing, attacking): (bool, bool),
    ) -> Kept {
        let value = KillingShot {
            victim,
            victim_seat: SeatId::new(victim_seat),
            victim_kind: NonZeroU8::new(kind.id()),
            firer_kind: NonZeroU8::new(StructureKind::Sentry.id()),
            victim_pursuing: pursuing,
            victim_attacking: attacking,
        }
        .value();
        kept(round, tick, EventKind::KillingShot, seat, firer, value)
    }

    /// A match of three seats: seat 0 stands two Sentries and its first
    /// kills its own mining drone and commander and a scout of seat 1's that
    /// was not attacking it (credited), and seat 1's own shot kills a raider
    /// of its own out pursuing; seat 2 stands none. Its counts, and seat 0's
    /// and seat 1's first Sentries.
    fn a_three_seat_match() -> (super::Shots, AssetId, AssetId) {
        let first = structure(4);
        let second = structure(9);
        let theirs = structure(5);
        let mut events = vec![
            sentry_stood(1, 0, first),
            sentry_stood(1, 1, theirs),
            sentry_stood(2, 0, second),
            shot(
                1,
                10,
                0,
                first,
                (unit(20), 0, UnitKind::MiningDrone),
                (false, false),
            ),
            shot(
                1,
                11,
                0,
                first,
                (unit(21), 0, UnitKind::Commander),
                (false, false),
            ),
            shot(
                2,
                30,
                0,
                first,
                (unit(22), 1, UnitKind::Scout),
                (false, false),
            ),
            kept(2, 30, EventKind::KillCredited, 0, unit(22), 40),
            // Seat 0's second Sentry kills an attacker of seat 1's: credited,
            // but it was attacking, so not a bystander.
            shot(
                2,
                31,
                0,
                second,
                (unit(23), 1, UnitKind::Raider),
                (true, true),
            ),
            kept(2, 31, EventKind::KillCredited, 0, unit(23), 70),
            shot(
                2,
                32,
                1,
                theirs,
                (unit(24), 1, UnitKind::Raider),
                (true, false),
            ),
        ];
        // A credit on another tick is not the Sentry's.
        events.push(kept(2, 33, EventKind::KillCredited, 0, unit(22), 999));
        (shots_of(&events, 3).expect("counted"), first, theirs)
    }

    /// Sentries built, the losses to a seat's own fire by cause, and the
    /// commander deaths among them, every seat listed.
    #[test]
    fn the_sentries_and_the_losses_to_own_fire_are_counted_per_seat() {
        let (shots, _, _) = a_three_seat_match();
        assert_eq!(shots.sentries_built, vec![(0, 2), (1, 1), (2, 0)]);
        let loss = |round, seat, cause, victim, count| OwnLoss {
            round,
            seat,
            cause,
            victim,
            firer: Some("sentry"),
            count,
        };
        assert_eq!(
            shots.own_fire,
            vec![
                loss(1, 0, Cause::Commander, "commander", 1),
                loss(1, 0, Cause::Mining, "mining_drone", 1),
                loss(2, 1, Cause::Pursuit, "raider", 1),
            ]
        );
        assert_eq!(shots.own_commander_deaths, vec![(0, 1), (1, 0), (2, 0)]);
    }

    /// Each seat's first Sentry with the seat's own drones it destroyed, and
    /// the credit a Sentry earned on a seat that was not attacking.
    #[test]
    fn the_first_sentry_and_the_bystander_credit_are_counted_per_seat() {
        let (shots, first, theirs) = a_three_seat_match();
        assert_eq!(
            shots.first_sentry,
            vec![
                FirstSentry {
                    seat: 0,
                    sentry: Some(first),
                    own_drones_destroyed: 1,
                },
                FirstSentry {
                    seat: 1,
                    sentry: Some(theirs),
                    own_drones_destroyed: 0,
                },
                FirstSentry {
                    seat: 2,
                    sentry: None,
                    own_drones_destroyed: 0,
                },
            ]
        );
        assert_eq!(
            shots.bystander_credit,
            vec![
                BystanderCredit {
                    seat: 0,
                    kills: 1,
                    credit: 40,
                },
                BystanderCredit {
                    seat: 1,
                    kills: 0,
                    credit: 0,
                },
                BystanderCredit {
                    seat: 2,
                    kills: 0,
                    credit: 0,
                },
            ]
        );
    }

    /// The whole path, sim to count, over a committed scenario in which seat
    /// 0 raises a Sentry at its core (`scenarios/s4/a-sentry-at-the-core`):
    /// the replay keeps the sim's events whole, the Sentry is counted built
    /// and first, and every killing shot the feed carried is one the kept
    /// events hold.
    #[test]
    fn a_replay_keeps_the_events_slice_one_counts() {
        use std::path::Path;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crates/gamectl sits two levels below the workspace root");
        let scenario = crate::scenario::load(
            root,
            Path::new("scenarios/s4/a-sentry-at-the-core.scenario.jsonc"),
        )
        .expect("the scenario loads");
        let rounds = core::num::NonZeroU32::new(2).expect("two rounds");
        let (played, _) =
            crate::scenario::run::replay(root, &scenario, rounds).expect("the replay plays");
        let shots = shots_of(&played.kept, 2).expect("counted");
        assert!(
            shots
                .sentries_built
                .first()
                .is_some_and(|(_, built)| *built >= 1),
            "seat 0's Sentry stood: {:?}",
            shots.sentries_built
        );
        assert!(
            shots
                .first_sentry
                .first()
                .is_some_and(|first| first.sentry.is_some()),
            "and is seat 0's first"
        );
        let fed = played
            .events
            .iter()
            .filter(|fired| fired.kind == EventKind::KillingShot.name())
            .count();
        let kept = played
            .kept
            .iter()
            .filter(|kept| kept.event.kind == EventKind::KillingShot)
            .count();
        assert_eq!(fed, kept, "the feed and the kept events agree");
        assert_eq!(played.dropped, 0, "nothing was dropped");
    }

    /// A line the sim and this build disagree on is refused, never counted.
    #[test]
    fn a_line_this_build_cannot_read_is_refused() {
        let unreadable = kept(1, 1, EventKind::KillingShot, 0, structure(1), -1);
        assert_eq!(
            shots_of(&[unreadable], 2).expect_err("refused").code,
            Exit::Internal
        );
        let past = sentry_stood(1, 2, structure(1));
        assert_eq!(
            shots_of(&[past], 2).expect_err("refused").code,
            Exit::Internal,
            "a seat past the match's"
        );
        let odd_kind = kept(
            1,
            1,
            EventKind::KillingShot,
            0,
            structure(1),
            KillingShot {
                victim: unit(3),
                victim_seat: SeatId::new(0),
                victim_kind: NonZeroU8::new(200),
                firer_kind: None,
                victim_pursuing: false,
                victim_attacking: false,
            }
            .value(),
        );
        assert_eq!(
            shots_of(&[odd_kind], 2).expect_err("refused").code,
            Exit::Internal,
            "a kind this build does not name"
        );
    }
}
