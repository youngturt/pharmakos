// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Steward's Proving House and its scans (M5's `study3`;
//! `docs/design/study.md`, sections 3.2, 3.8 and 6.4): the `raise_house` and
//! `scan` plays.
//!
//! # The House
//!
//! A House is written by a `raise_house` card whose reading holds, on its
//! line, at one Stake of the seat's: the core, or the quietest Stake a House
//! may be raised at. Only while it would earn something and while none is
//! already on its way, each said when it is not:
//!
//! - no House of the seat's on the line stands or is going up, as the view
//!   shows ([`HouseRound::Stands`]);
//! - no Stake of the seat's on the Build mandate holds a House target on the
//!   line on its Build list (`BeaconSummary.house_lines`): written and not
//!   yet raised, or fallen and to be raised again by its drones, so a round
//!   never writes a second ([`HouseRound::Waiting`]);
//! - the line is still open: the seat does not hold its last step
//!   ([`HouseRound::LineHeld`]);
//! - the Stake is the seat's own, standing, lit, Vouched or better in force
//!   (a ward included) and on the Build mandate, whose drones raise it: a
//!   House at a Stake below Vouched waits offline and earns nothing (the
//!   Ledger's `W0510`), and a Stake on another writ raises no target
//!   ([`HouseRound::NoStake`]);
//! - the treasury and the grid's headroom carry its price and its draw, read
//!   before the gateway is asked anything ([`HouseRound::Poor`]).
//!
//! **One House a round** (decided; the owner can veto): the first true card
//! in list order whose House may be written is the one composed, as the
//! engine places one post a round ([`crate::compose`], "One ranking"); a
//! second card's line waits for a later round. So the House costs the round
//! one call at most, `compose_build_target`, and Easy's budget one term
//! ([`crate::easy::HOUSE_CALLS`]).
//!
//! **The quietest Stake** is the one whose sphere holds the least threat of
//! the enemies the seat sees ([`crate::candidates::threat_at`]: the core's
//! `core_threat`, measured at that Stake), ties to the core, then to the
//! lowest handle.
//!
//! **Where it stands.** [`HOUSE_OFFSET_COLUMNS`] columns out from the Stake
//! on a diagonal, the first of the four, from the one pointing away from the
//! middle of the map and on clockwise, that lies on the map, off every way
//! the seat's own units walk that Easy can name ([`crate::sentry::ways`])
//! and more than one column, on either axis, from every structure of the
//! seat's the view shows: so the House never stands where the Sentry is
//! raised, on the four columns straight out from the core. The gateway's `compose_build_target` names the ground, as
//! it does the Sentry's (decisions-log item 243), and the target is written
//! with its line.
//!
//! **Funded in its card's place**, from the round's one purse: its price and
//! its draw come out of the budget where its card stands
//! ([`crate::doctrine::Claim::House`]), its time out of nothing, since its
//! step comes after the round's last steps ([`crate::easy`]'s `house_ops`):
//! at the core, at the route's start, behind the guns' step when that
//! stands first; at another Stake, at the route's end, after the scans.
//! **It is offered at a second seal**, once the other last steps have
//! sealed, so a House the Ledger turns down (its column taken by a target
//! the round placed, say) costs the round nothing but itself: the seal
//! before it stands ([`HouseRound::Withdrawn`]). The other last steps not
//! sealed, it is not offered ([`HouseRound::NotOffered`]); the second seal
//! taken by the Ledger's last word on a gun, it waits a round
//! ([`HouseRound::LastWordFirst`]); with no other last step, it is offered
//! alone, at the first.
//!
//! # The scans
//!
//! A `scan` card writes the commander's countersign (`study.md`, section
//! 3.8): a visit to each Stake where a bench of the seat's stands (the core
//! alone for the core's site), lit and Vouched or better in force, so the
//! Stake is online and the scan adds proof; each press is safe to repeat,
//! and a Stake already countersigned this Push is left as it was. The visits
//! come at the route's very end, after the pledge, ascending by handle, each
//! skipped rather than retried if it fails. Scanning a Stake in doubt is
//! [`crate::tamper`]'s.

use pharmakos_proto::doctrine::{HouseSite, Line};
use pharmakos_proto::json::Json;

use crate::situation::{Beacon, Hold, Situation};
use crate::tuning::Tuning;
use crate::wire::{Refused, Wire, malformed, number, object, string, voxel_json};

/// The label of the House's step.
pub(crate) const RAISE_HOUSE: &str = "raise_house";

/// The label of the scan's step at `stake`: one a Stake, so a draft names
/// each.
pub(crate) fn scan_label(stake: &str) -> String {
    format!("scan_{stake}")
}

/// A Proving House's blueprint id, as a Build target spells it.
const HOUSE_BLUEPRINT: &str = "proving_house";

/// How many columns out from its Stake, on a diagonal, a House stands.
///
/// PLACEHOLDER: the House's offset from its Stake, 3 columns on a diagonal — owner, S4's stage demo
pub const HOUSE_OFFSET_COLUMNS: i32 = 3;

/// One `raise_house` card whose reading holds, in list order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct HouseCard {
    /// Where its House stands.
    pub(crate) site: HouseSite,
    /// The line it studies.
    pub(crate) line: Line,
    /// The card, by its name.
    pub(crate) card: String,
}

/// What became of a round's House.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum HouseRound {
    /// None was asked for: no true `raise_house` card, or the seat is shown
    /// no core or no complete view.
    NotWanted,
    /// A House of the seat's on the line stands or is going up.
    Stands {
        /// The line.
        line: Line,
    },
    /// A Stake of the seat's on the Build mandate holds a House target on
    /// the line on its Build list, which its drones raise.
    Waiting {
        /// The Stake's `b_NN`.
        stake: String,
        /// The line.
        line: Line,
    },
    /// The seat holds the line's last step: a House on it would earn
    /// nothing more.
    LineHeld {
        /// The line.
        line: Line,
    },
    /// No Stake of the seat's may raise it: none at the card's site is lit,
    /// Vouched or better in force and on the Build mandate.
    NoStake {
        /// The line.
        line: Line,
    },
    /// The treasury or the grid's headroom cannot carry it.
    Poor {
        /// The line.
        line: Line,
    },
    /// No column near the Stake is clear for it.
    NoColumn {
        /// The Stake's `b_NN`.
        stake: String,
    },
    /// Easy's own arithmetic did not fit (a column, a threat sum or the
    /// grid's headroom past an integer), which no map holds.
    NotComposed,
    /// The gateway refused composing its target, or answered malformed.
    Refused(Refused),
    /// Composed, and the round's budget, after the claims before it, could
    /// not carry it.
    Unfunded {
        /// The Stake's `b_NN`.
        stake: String,
        /// The line.
        line: Line,
    },
    /// The plan with the House qualified and the seal refused it at a door
    /// after the verifier: the seal before it stands.
    NotSealed,
    /// The plan with the House did not qualify: the seal before it stands.
    Withdrawn {
        /// The Stake's `b_NN`.
        stake: String,
        /// The line.
        line: Line,
    },
    /// The round's other last steps were not sealed, so the House, offered
    /// only after them, was not offered: it waits for a round whose last
    /// steps seal.
    NotOffered {
        /// The Stake's `b_NN`.
        stake: String,
        /// The line.
        line: Line,
    },
    /// The round's second seal went to the Ledger's last word, a gun stood
    /// down, which comes first: the House waits a round.
    LastWordFirst {
        /// The Stake's `b_NN`.
        stake: String,
        /// The line.
        line: Line,
    },
    /// Sealed.
    Written {
        /// The Stake's `b_NN`.
        stake: String,
        /// The line.
        line: Line,
    },
}

/// A House composed for this round, before it is funded.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct House {
    /// The Stake's `b_NN`.
    pub(crate) stake: String,
    /// The line.
    pub(crate) line: Line,
    /// Whether the Stake is the core.
    pub(crate) at_core: bool,
    /// The step that writes its target.
    pub(crate) step: Json,
    /// Its price, whole $.
    pub(crate) cost_dollars: i64,
    /// Its draw once it stands, whole kW.
    pub(crate) draw_kw: i64,
}

/// Where a countersign's scans go: the sites of a `scan` card that names a
/// bench, so [`scans`] is never asked for the Stakes in doubt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CountersignSite {
    /// The core, while a bench stands there.
    Core,
    /// Every Stake where a bench stands.
    Benches,
}

/// What became of a round's scans.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ScanRound {
    /// None was asked for: no true `scan` card, or the seat is shown no
    /// complete view, so no Stake's grade is told.
    NotWanted,
    /// No Stake at the card's site holds a bench and is online.
    NoBench,
    /// The plan with the round's last steps qualified and the seal refused
    /// it at a door after the verifier.
    NotSealed,
    /// The plan with the round's last steps did not qualify.
    Withdrawn {
        /// The Stakes, by `b_NN`.
        stakes: Vec<String>,
    },
    /// The gateway refused a call offering them, or answered malformed.
    Refused(Refused),
    /// Sealed.
    Written {
        /// The Stakes, by `b_NN`, in the order they are visited.
        stakes: Vec<String>,
    },
}

/// The scans composed for this round: one step a Stake.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Scans {
    /// The Stakes, by `b_NN`, in the order they are visited.
    pub(crate) stakes: Vec<String>,
    /// The steps, one a Stake.
    pub(crate) steps: Vec<Json>,
}

/// Whether the Stake may hold a House that earns: lit, Vouched or better in
/// force as the view tells it, and on the Build mandate.
fn may_raise(situation: &Situation, beacon: &Beacon) -> bool {
    beacon.own && beacon.powered && beacon.works.building && online_grade(situation, &beacon.id)
}

/// Whether the view tells Vouched or better in force at the seat's own
/// beacon `id`: a ward's Vouched rests on its guarantors.
fn online_grade(situation: &Situation, id: &str) -> bool {
    matches!(
        situation.hold(id),
        Some(Hold::Vouched | Hold::Ward | Hold::Commissioned)
    )
}

/// The round's House, composed, or why there is none: the first of `cards`
/// whose House may be written (module docs). Composed before the round is
/// funded, as the Sentry is, since its target is the gateway's answer; funded
/// at its card's place ([`funded`]), its step comes with the last steps.
///
/// # Errors
///
/// The first card's reason when none may be written; [`HouseRound::NotWanted`]
/// when there is no card.
pub(crate) fn house(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    tuning: &Tuning,
    cards: &[HouseCard],
    sites: &[[i32; 2]],
) -> Result<House, HouseRound> {
    let core = situation.core().ok_or(HouseRound::NotWanted)?;
    let (first, rest) = cards.split_first().ok_or(HouseRound::NotWanted)?;
    if !situation.view_complete() {
        return Err(HouseRound::NotWanted);
    }
    // The round tells the first card's reason, in the doctrine's order; a
    // later card is read only for a House the first did not place.
    let first_why = match stake_for(situation, tuning, first) {
        Ok(stake) => {
            let at_core = stake.id == core.id;
            return compose(wire, situation, tuning, (stake, at_core, first.line), sites);
        }
        Err(why) => why,
    };
    for card in rest {
        if let Ok(stake) = stake_for(situation, tuning, card) {
            let at_core = stake.id == core.id;
            return compose(wire, situation, tuning, (stake, at_core, card.line), sites);
        }
    }
    Err(first_why)
}

/// The Stake a card's House goes to, or why it goes nowhere this round.
fn stake_for<'s>(
    situation: &'s Situation,
    tuning: &Tuning,
    card: &HouseCard,
) -> Result<&'s Beacon, HouseRound> {
    let line = card.line;
    if situation.house_seen(line) {
        return Err(HouseRound::Stands { line });
    }
    if let Some(waiting) = situation
        .own_beacons()
        .find(|beacon| beacon.works.building && beacon.works.house_lines.contains(&line))
    {
        return Err(HouseRound::Waiting {
            stake: waiting.id.clone(),
            line,
        });
    }
    if !situation.line_open(line) {
        return Err(HouseRound::LineHeld { line });
    }
    let stake = match card.site {
        HouseSite::Core => situation
            .core()
            .filter(|core| may_raise(situation, core))
            .ok_or(HouseRound::NoStake { line })?,
        HouseSite::QuietestVouched => {
            quietest(situation, tuning)?.ok_or(HouseRound::NoStake { line })?
        }
    };
    let headroom = situation
        .economy
        .supply_kw
        .checked_sub(situation.economy.draw_kw)
        .ok_or(HouseRound::NotComposed)?;
    if situation.economy.treasury < tuning.house_cost_dollars || headroom < tuning.house_draw_kw {
        return Err(HouseRound::Poor { line });
    }
    Ok(stake)
}

/// The quietest Stake a House may be raised at (module docs): the least
/// threat in its sphere, ties to the core, then to the lowest handle; `None`
/// when no Stake may raise one.
///
/// # Errors
///
/// [`HouseRound::NotComposed`] for a Stake whose sphere the seat is not told
/// or whose threat does not fit the arithmetic, which no map holds: never a
/// Stake passed over unsaid.
fn quietest<'s>(
    situation: &'s Situation,
    tuning: &Tuning,
) -> Result<Option<&'s Beacon>, HouseRound> {
    let mut weighed = Vec::new();
    for beacon in situation
        .own_beacons()
        .filter(|beacon| may_raise(situation, beacon))
    {
        let threat = crate::candidates::threat_at(situation, tuning, beacon)
            .ok_or(HouseRound::NotComposed)?;
        weighed.push((threat, beacon));
    }
    Ok(weighed
        .into_iter()
        .min_by(|(a, x), (b, y)| {
            (a, !x.core, x.id.len(), &x.id).cmp(&(b, !y.core, y.id.len(), &y.id))
        })
        .map(|(_, beacon)| beacon))
}

/// The House's target composed at its Stake and its step.
fn compose(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    tuning: &Tuning,
    (stake, at_core, line): (&Beacon, bool, Line),
    sites: &[[i32; 2]],
) -> Result<House, HouseRound> {
    let ways = crate::sentry::ways(situation, sites).ok_or(HouseRound::NotComposed)?;
    let [x, y] = column_for(situation, stake, &ways).map_err(|miss| match miss {
        Miss::Arithmetic => HouseRound::NotComposed,
        Miss::Hemmed => HouseRound::NoColumn {
            stake: stake.id.clone(),
        },
    })?;
    let answer = wire
        .call(
            "compose_build_target",
            object(vec![
                ("beacon_id", string(&stake.id)),
                ("blueprint_id", string(HOUSE_BLUEPRINT)),
                ("at", voxel_json([x, y, stake.at[2]])),
                ("rotation_quarter_turns", number(0)),
            ]),
        )
        .map_err(HouseRound::Refused)?;
    let target = match answer.get("target") {
        Some(Json::Object(fields)) => {
            let mut fields = fields.clone();
            fields.retain(|(key, _)| key != "line");
            fields.push((String::from("line"), string(line.proto_name())));
            Json::Object(fields)
        }
        _ => {
            return Err(HouseRound::Refused(malformed(
                "compose_build_target",
                "the answer carries no target",
            )));
        }
    };
    let step = crate::network::visit(
        RAISE_HOUSE,
        &stake.id,
        vec![object(vec![(
            "add_build_target",
            object(vec![("target", target)]),
        )])],
    );
    Ok(House {
        stake: stake.id.clone(),
        line,
        at_core,
        step,
        cost_dollars: tuning.house_cost_dollars,
        draw_kw: tuning.house_draw_kw,
    })
}

/// The four diagonals out from a Stake, clockwise: north-east, south-east,
/// south-west, north-west.
const DIAGONALS: [[i32; 2]; 4] = [[1, 1], [1, -1], [-1, -1], [-1, 1]];

/// Why a House has no column at its Stake.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Miss {
    /// A column does not fit the arithmetic, which no map holds.
    Arithmetic,
    /// None of the four is clear.
    Hemmed,
}

/// The House's column at `stake` (module docs): the diagonal pointing away
/// from the middle of the map first, then on clockwise.
fn column_for(
    situation: &Situation,
    stake: &Beacon,
    ways: &[crate::sentry::Walked],
) -> Result<[i32; 2], Miss> {
    let [sx, sy, _] = stake.at;
    let [mx, my] = crate::sentry::middle(situation).ok_or(Miss::Arithmetic)?;
    let away = [if sx >= mx { 1 } else { -1 }, if sy >= my { 1 } else { -1 }];
    let first = DIAGONALS
        .iter()
        .position(|diagonal| *diagonal == away)
        .ok_or(Miss::Arithmetic)?;
    let out = |at: i32, unit: i32| {
        unit.checked_mul(HOUSE_OFFSET_COLUMNS)
            .and_then(|step| at.checked_add(step))
            .ok_or(Miss::Arithmetic)
    };
    // Within one column on each axis, whatever the sign.
    let near = |a: i32, b: i32| a.checked_sub(b).is_some_and(|gap| (-1..=1).contains(&gap));
    for turn in 0..DIAGONALS.len() {
        let index = first.checked_add(turn).ok_or(Miss::Arithmetic)? % DIAGONALS.len();
        let [ux, uy] = *DIAGONALS.get(index).ok_or(Miss::Arithmetic)?;
        let column = [out(sx, ux)?, out(sy, uy)?];
        let clear = crate::sentry::on_the_map(column, situation.map_size)
            && !ways.iter().any(|way| way.columns().contains(&column))
            && !situation
                .own_structures()
                .iter()
                .any(|[x, y, _]| near(*x, column[0]) && near(*y, column[1]));
        if clear {
            return Ok(column);
        }
    }
    Err(Miss::Hemmed)
}

/// The round's House as its purse left it: composed and funded, it goes with
/// the last steps; composed and not funded, it is said so.
pub(crate) fn funded(house: Result<House, HouseRound>, funded: bool) -> Result<House, HouseRound> {
    match house {
        Ok(house) if funded => Ok(house),
        other => Err(unsealed(other)),
    }
}

/// What became of the round's House when it goes with no step: composed, it
/// was not funded (no plan of the round's own qualified, or the purse could
/// not carry it); otherwise, why it was not composed.
pub(crate) fn unsealed(house: Result<House, HouseRound>) -> HouseRound {
    match house {
        Ok(house) => HouseRound::Unfunded {
            stake: house.stake,
            line: house.line,
        },
        Err(why) => why,
    }
}

/// The round's scans, or why there are none: a visit to each Stake at the
/// card's site where a bench stands and that is lit and Vouched or better
/// in force, ascending by handle.
///
/// # Errors
///
/// [`ScanRound::NotWanted`] when the seat is shown no complete view, so no
/// Stake's grade is told; [`ScanRound::NoBench`] when no Stake qualifies.
pub(crate) fn scans(situation: &Situation, site: CountersignSite) -> Result<Scans, ScanRound> {
    if !situation.view_complete() {
        return Err(ScanRound::NotWanted);
    }
    let core = situation.core().map(|core| core.id.as_str());
    let stakes: Vec<String> = situation
        .benches()
        .into_iter()
        .filter(|stake| site == CountersignSite::Benches || Some(*stake) == core)
        .filter(|stake| {
            situation.own_beacons().any(|beacon| {
                beacon.id == *stake && beacon.powered && online_grade(situation, &beacon.id)
            })
        })
        .map(str::to_owned)
        .collect();
    if stakes.is_empty() {
        return Err(ScanRound::NoBench);
    }
    let steps = stakes
        .iter()
        .map(|stake| {
            crate::network::visit(
                &scan_label(stake),
                stake,
                vec![crate::network::press("SCAN")],
            )
        })
        .collect();
    Ok(Scans { stakes, steps })
}

/// A line in the player's words.
const fn line_words(line: Line) -> &'static str {
    match line {
        Line::Judgement => "the judgement line",
        Line::Kin => "the kin line",
    }
}

/// The round's sentence for its House, for Easy's memo: empty unless its
/// step was sealed.
#[must_use]
pub(crate) fn house_why(round: &HouseRound) -> Option<String> {
    match round {
        HouseRound::Written { stake, line } => Some(format!(
            "It raises a Proving House on {} at {stake}.",
            line_words(*line)
        )),
        _ => None,
    }
}

/// The round's sentence for its scans, for Easy's memo: empty unless they
/// were sealed.
#[must_use]
pub(crate) fn scan_why(round: &ScanRound) -> Option<String> {
    match round {
        ScanRound::Written { stakes } => Some(format!(
            "It scans {} to countersign the book there.",
            stakes.join(", ")
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{HouseRound, ScanRound, house_why, scan_why};
    use pharmakos_proto::doctrine::Line;

    #[test]
    fn only_a_sealed_house_or_scan_is_said() {
        assert_eq!(
            house_why(&HouseRound::Written {
                stake: String::from("b_03"),
                line: Line::Judgement,
            })
            .as_deref(),
            Some("It raises a Proving House on the judgement line at b_03.")
        );
        assert_eq!(house_why(&HouseRound::Poor { line: Line::Kin }), None);
        assert_eq!(
            scan_why(&ScanRound::Written {
                stakes: vec![String::from("b_00"), String::from("b_03")],
            })
            .as_deref(),
            Some("It scans b_00, b_03 to countersign the book there.")
        );
        assert_eq!(scan_why(&ScanRound::NoBench), None);
    }
}
