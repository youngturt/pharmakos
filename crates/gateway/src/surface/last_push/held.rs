// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lines a seat has not been told yet ([`crate::held`]), as a save carries
//! them (format version 17; M7's `sense1b3`).
//!
//! A save is made in a Lull, as a Push begins, or as a match ends. The Lull has
//! told each seat its own state by then, so what is left waiting is an
//! enemy's part, held by a unit or a Stake that stands, and that is all a save
//! holds: a line of any other shape is refused.
//!
//! The bounds, each refused past as damaged:
//!
//! * a line is of a kind that waits, with an enemy's part ([`placing`]), of a
//!   seat of this match, on a tick the world has reached, with a value, a
//!   subject and a place its kind is told by, and the lines are in the order
//!   they happened; a mark is against a Stake of its seat's, which holds the
//!   line, for the hand of another seat of the match;
//! * at most [`HELD_LINES_A_SEAT`] a seat;
//! * each line is held by at least one unit or Stake of its seat that stands,
//!   each named once;
//! * the credit a seat was not told of, held or lost, is no more than the world
//!   counts for it.

use std::collections::BTreeMap;

use super::{
    array_at, damaged, i32_of, i64_of, member, nullable, object, only_keys, seat_json, seat_of,
    signed, string_at, text, u32_of, unsigned,
};
use crate::error::Error;
use crate::held::{
    Bearer, Credit, Credits, HELD_LINES_A_SEAT, HeldLine, HeldLines, Of, Part, Placing, placing,
};
use pharmakos_proto::json::Json;
use pharmakos_proto::said;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::knowledge::{AssetId, Position};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{MS_PER_TICK, Tick};
use pharmakos_sim::tables::{BeaconId, SeatId, UnitId};
use pharmakos_sim::tamper::Mark;
use pharmakos_sim::world::World;

/// The most bytes one held line takes in a save, held by as many units and
/// Stakes as a seat of any match fields: for [`crate::save::Save::max_bytes`].
pub(crate) const HELD_LINE_BYTES: usize = 64 * 1024;

/// A match's held lines as a save carries them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct SavedHeld {
    lines: Vec<HeldLine>,
    gone: BTreeMap<u8, Credits>,
}

impl SavedHeld {
    /// What a save carries of `held`.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a line a save cannot hold: one of a
    /// seat's own state, which the Lull tells.
    pub(super) fn of(held: &HeldLines) -> Result<SavedHeld, Error> {
        if held
            .lines()
            .iter()
            .any(|line| line.of != Of::Line(Part::Enemy))
        {
            return Err(Error::internal(
                "a save is made with a line of a seat's own state still untold",
            ));
        }
        Ok(SavedHeld {
            lines: held.lines().to_vec(),
            gone: held.gone()?,
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.gone.is_empty()
    }

    /// The queue a resume puts back, the recap's record made on `recorded`.
    pub(super) fn restored(&self, recorded: Tick) -> HeldLines {
        HeldLines::restored(self.lines.clone(), self.gone.clone(), Some(recorded))
    }

    pub(super) fn render(&self) -> Json {
        let lines = self.lines.iter().map(render_line).collect();
        let gone = self
            .gone
            .iter()
            .map(|(seat, credits)| {
                object(vec![
                    ("seat", seat_json(SeatId::new(*seat))),
                    ("kills", unsigned(credits.kills)),
                    ("shared_kills", unsigned(credits.shared)),
                    ("dollars", signed(credits.value)),
                ])
            })
            .collect();
        object(vec![
            ("lines", Json::Array(lines)),
            ("gone", Json::Array(gone)),
        ])
    }

    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a member this build did not
    /// write. [`SavedHeld::check`] holds the rest to the match.
    pub(super) fn parse(value: &Json) -> Result<SavedHeld, Error> {
        only_keys(value, &["lines", "gone"])?;
        let lines = array_at(value, "lines")?
            .iter()
            .map(parse_line)
            .collect::<Result<Vec<HeldLine>, Error>>()?;
        let mut gone: BTreeMap<u8, Credits> = BTreeMap::new();
        for row in array_at(value, "gone")? {
            only_keys(row, &["seat", "kills", "shared_kills", "dollars"])?;
            let seat = seat_of(member(row, "seat")?)?.raw();
            if gone.keys().next_back().is_some_and(|last| *last >= seat) {
                return Err(damaged(
                    "its untold credit is not a row a seat, ascending, each once",
                ));
            }
            gone.insert(
                seat,
                Credits {
                    kills: u32_of(member(row, "kills")?, "kills")?,
                    shared: u32_of(member(row, "shared_kills")?, "shared_kills")?,
                    value: i64_of(member(row, "dollars")?, "dollars")?,
                },
            );
        }
        Ok(SavedHeld { lines, gone })
    }

    /// The module doc's bounds that need the match.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a queue the gateway of this
    /// match never held.
    pub(super) fn check(&self, world: &World) -> Result<(), Error> {
        let seats = world.seats().seats();
        if self.gone.keys().any(|seat| !seats.contains(seat)) {
            return Err(damaged(
                "its untold credit names a seat this match has not got",
            ));
        }
        let mut last = Tick::ZERO;
        for line in &self.lines {
            if line.event.tick < last || line.event.tick > world.tick() {
                return Err(damaged(
                    "its held lines are not in the order they happened, up to the world's tick",
                ));
            }
            last = line.event.tick;
            check_line(line, world)?;
        }
        let queue = self.restored(world.tick());
        for seat in seats {
            let seat = SeatId::new(*seat);
            let holds = self.lines.iter().filter(|line| line.seat == seat).count();
            if holds > HELD_LINES_A_SEAT {
                return Err(damaged(said!(
                    "it holds {} lines for seat {}, past the {} a seat has room for",
                    holds,
                    seat.raw(),
                    HELD_LINES_A_SEAT
                )));
            }
            let untold = queue
                .untold_credit(seat)
                .map_err(|_| damaged("its untold credit is past what a count holds"))?;
            let tally = world.tally(seat).ok_or_else(|| {
                Error::internal(said!("the world holds no tally for seat {}", seat.raw()))
            })?;
            if untold.kills > tally.kills
                || untold.shared > tally.shared_kills
                || !(0..=tally.destroyed.raw()).contains(&untold.value)
            {
                return Err(damaged(said!(
                    "it holds more credit untold for seat {} than the seat was credited with",
                    seat.raw()
                )));
            }
        }
        Ok(())
    }
}

/// The mark `event` tells of, or `None` for a line of any other kind.
fn marked(event: &Event) -> Option<Mark> {
    (event.kind == EventKind::MarkedAgainst)
        .then(|| Mark::of_value(event.value))
        .flatten()
}

/// One line against the match (the module doc's bounds).
fn check_line(line: &HeldLine, world: &World) -> Result<(), Error> {
    let kind = || pharmakos_proto::json::grammar::quoted(line.event.kind.name());
    let waits = matches!(
        placing(&line.event),
        Placing::Held(_, Part::Enemy | Part::Both)
    );
    if !waits || !super::super::reads_when_told(&line.event) {
        return Err(damaged(said!(
            "it holds a `{}` line that no seat waits for, or that this build cannot read",
            kind()
        )));
    }
    let credited = line.event.kind == EventKind::KillCredited;
    if (credited && line.event.value < 0) || (!credited && line.credit != Credit::default()) {
        return Err(damaged(said!(
            "it holds a `{}` line with a credit that is not one",
            kind()
        )));
    }
    let ours = |bearer: &Bearer| match bearer {
        Bearer::Stake(stake) => world.beacons().row_of(*stake).is_ok_and(|row| {
            world.beacons().stands(row.index())
                && world.beacons().seats().get(row.index()) == Some(&line.seat.raw())
        }),
        Bearer::Unit(unit) => {
            crate::own::unit_stands(world, *unit)
                && world.units().row_of(*unit).is_ok_and(|row| {
                    world.units().seats().get(row.index()) == Some(&line.seat.raw())
                })
        }
    };
    if let Some(Mark::HandSeen { by, .. }) = marked(&line.event) {
        // The Stake the mark is against is a bearer of it, so `ours` holds it to
        // the seat below.
        let stake = line.event.subject.is_some_and(|subject| {
            let stake = Bearer::Stake(BeaconId::new(subject.index()));
            subject.tag() == AssetId::TAG_BEACON && line.bearers.contains(&stake)
        });
        if !stake || by == line.seat || !world.seats().seats().contains(&by.raw()) {
            return Err(damaged(said!(
                "it holds a `{}` line that is not of another seat's hand at a Stake that holds it",
                kind()
            )));
        }
    }
    let mut named: Vec<(bool, u32)> = line
        .bearers
        .iter()
        .map(|bearer| match bearer {
            Bearer::Stake(stake) => (true, stake.raw()),
            Bearer::Unit(unit) => (false, unit.raw()),
        })
        .collect();
    named.sort_unstable();
    named.dedup();
    if line.bearers.is_empty()
        || named.len() != line.bearers.len()
        || !line.bearers.iter().all(ours)
    {
        return Err(damaged(said!(
            "it holds a `{}` line for no unit or Stake of its seat's that stands, or for one \
             twice",
            kind()
        )));
    }
    let carried = super::super::carried_ms(&line.event).map_err(|_| {
        damaged(said!(
            "a held `{}` line says no time it was carried",
            kind()
        ))
    })?;
    let happened = i64::from(line.event.tick.raw()).checked_mul(i64::from(MS_PER_TICK));
    let whole_ticks = i64::from(carried).checked_rem(i64::from(MS_PER_TICK)) == Some(0);
    if !whole_ticks || happened.is_none_or(|happened| i64::from(carried) > happened) {
        return Err(damaged(said!(
            "a held `{}` line was carried {} ms, which is not a tick of the match before it",
            kind(),
            carried
        )));
    }
    Ok(())
}

fn render_line(line: &HeldLine) -> Json {
    let bearers = line
        .bearers
        .iter()
        .map(|bearer| match bearer {
            Bearer::Stake(stake) => object(vec![("stake", unsigned(stake.raw()))]),
            Bearer::Unit(unit) => object(vec![("unit", unsigned(unit.raw()))]),
        })
        .collect();
    object(vec![
        ("seat", seat_json(line.seat)),
        ("tick", unsigned(line.event.tick.raw())),
        ("kind", text(line.event.kind.name())),
        (
            "subject",
            nullable(line.event.subject, |subject| unsigned(subject.raw())),
        ),
        (
            "at",
            nullable(line.event.at, |at| {
                Json::Array(
                    at.to_array()
                        .iter()
                        .map(|axis| signed(axis.raw()))
                        .collect(),
                )
            }),
        ),
        ("value", signed(line.event.value)),
        ("seen", Json::Bool(line.seen)),
        ("bearers", Json::Array(bearers)),
        ("shared", Json::Bool(line.credit.shared)),
        ("commander", Json::Bool(line.credit.commander)),
    ])
}

fn parse_line(value: &Json) -> Result<HeldLine, Error> {
    only_keys(
        value,
        &[
            "seat",
            "tick",
            "kind",
            "subject",
            "at",
            "value",
            "seen",
            "bearers",
            "shared",
            "commander",
        ],
    )?;
    let seat = seat_of(member(value, "seat")?)?;
    let kind = EventKind::from_name(string_at(value, "kind")?)
        .ok_or_else(|| damaged("it holds a line of a kind the sim does not write"))?;
    let subject = match member(value, "subject")? {
        Json::Null => None,
        raw => Some(AssetId::new(u32_of(raw, "subject")?)),
    };
    let at = match member(value, "at")? {
        Json::Null => None,
        Json::Array(axes) => match axes.as_slice() {
            [x, y, z] => Some(Position::from_array([
                Fx::from_raw(i32_of(x, "at")?),
                Fx::from_raw(i32_of(y, "at")?),
                Fx::from_raw(i32_of(z, "at")?),
            ])),
            _ => return Err(damaged("a held line's place is not three coordinates")),
        },
        _ => {
            return Err(damaged(
                "a held line's place is not three coordinates or null",
            ));
        }
    };
    let flag = |key: &str| match member(value, key)? {
        Json::Bool(on) => Ok(*on),
        _ => Err(damaged(said!(
            "a held line's `{}` is neither true nor false",
            pharmakos_proto::json::grammar::quoted(key)
        ))),
    };
    let bearers = array_at(value, "bearers")?
        .iter()
        .map(|bearer| match bearer {
            Json::Object(entries) => match entries.as_slice() {
                [(key, id)] if key == "stake" => {
                    Ok(Bearer::Stake(BeaconId::new(u32_of(id, "stake")?)))
                }
                [(key, id)] if key == "unit" => Ok(Bearer::Unit(UnitId::new(u32_of(id, "unit")?))),
                _ => Err(damaged(
                    "a held line's bearer is neither a unit nor a Stake",
                )),
            },
            _ => Err(damaged("a held line's bearer is not an object")),
        })
        .collect::<Result<Vec<Bearer>, Error>>()?;
    Ok(HeldLine {
        seat,
        event: Event {
            tick: Tick::new(u32_of(member(value, "tick")?, "tick")?),
            seq: 0,
            kind,
            seat: Some(seat),
            subject,
            at,
            value: i64_of(member(value, "value")?, "value")?,
            told_at: None,
            knower: None,
        },
        seen: flag("seen")?,
        bearers,
        of: Of::Line(Part::Enemy),
        drop: None,
        credit: Credit {
            shared: flag("shared")?,
            commander: flag("commander")?,
        },
    })
}
