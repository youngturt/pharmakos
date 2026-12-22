// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Doubt and the strip (M6's `tamp3`; `docs/design/study.md`, sections 3.4,
//! 3.5, 3.8 and 6.4): the doctrine's `scan` at the Stakes in doubt and its
//! `strip_sentry`.
//!
//! # Clearing doubt
//!
//! A Stake in doubt (`BeaconSummary.in_doubt`) studies nothing, and what it
//! marks is unconfirmed, until the seat's own commander scans it. The play
//! scans each one **the round's route passes**, and never walks out of its
//! way for one, since that walk is the round's to weigh: a step of the route
//! acts at the Stake, or the Stake stands within the commander's reach
//! (`commander.interface_range_voxels`) of the straight line from one step's
//! place to the next. The line is what Easy can name; the walk the sim finds
//! may bend, and the visit walks whatever is left of it.
//!
//! The route read is the whole of what the round offers the seal: its own plan
//! as it qualified, the strip, and the other last steps (the guns', the
//! network's, the pledge's, the countersigns), from where the commander
//! stands. The House is not in it: it goes to a second seal. A step whose place
//! the file does not name (a selector, a stepping stone, which stands somewhere
//! on the way) starts no leg and ends none, so a Stake beside it may be left
//! in doubt and none is ever visited for a guess. The scan goes in front of
//! the step the leg leads to. A Stake a step of the round already scans (a
//! countersign's) is cleared by that scan and gets no second one.
//!
//! # The strip
//!
//! A `strip_sentry` card sends the commander, before the route's first step
//! that takes it out of reach of where it stands, to one enemy Sentry the seat
//! knows of, in sight or remembered (the briefing's `known_guns`, the list the
//! Ledger warns by), to write one `tamper` row. The seat is never told which
//! Stake a Sentry answers to, so the visit is to the nearest Stake of that
//! enemy's the seat lists. Where that is not the Sentry's, or the Sentry has
//! gone since it was seen, the step fails `no_such_machine` and the route goes
//! on.
//!
//! It goes first because an enemy's home is most of a Push's walk away: at
//! the route's end, behind a round's other errands, the commander never
//! arrived in any of twenty matches. What stands behind it in the route is
//! done only with the time that is left, which is the play's price. A
//! placement's timeout is priced from the step before it
//! ([`crate::compose`], "Each step's timeout"), and the operator cannot price
//! the walk back from an enemy's Stake, so the one the strip is put in front
//! of gets the whole segment instead: it fails for want of time, and never for
//! a walk nobody priced.
//!
//! A Sentry whose Stake is further than the commander could walk in the whole
//! Push, with the work there done, is not gone for: the least walk is a floor
//! (the straight way, at the cheapest step), so one past it is out of reach
//! whatever the ground.
//!
//! An outpost's Sentry is taken before a core's: a Stake is known for a core
//! where the list tells the gun a core carries, at that Stake's own place.
//! Then the one nearest the seat's own core, which is the shorter walk.
//!
//! Nothing is kept between rounds, so a doctrine that means one strip a match
//! gates its card on one round.

use pharmakos_proto::json::Json;

use crate::candidates::distance2;
use crate::situation::{KnownMachine, Situation};
use crate::tuning::Tuning;
use crate::wire::{
    Misread, Refused, location_voxel, number, object, string, strip_comments, voxel_json,
};

/// The label of the step that clears `stake`'s doubt: one a Stake, and never
/// a countersign's ([`crate::house::scan_label`]), which may stand in the
/// same route.
pub(crate) fn clear_label(stake: &str) -> String {
    format!("clear_{stake}")
}

/// The label of the strip's step.
pub(crate) const STRIP_SENTRY: &str = "strip_sentry";

/// What became of a round's scans of the Stakes in doubt.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DoubtRound {
    /// None was asked for: no true `scan` card at the Stakes in doubt, or no
    /// plan of the round's own to read a route from.
    NotWanted,
    /// No Stake of the seat's is in doubt.
    NoneInDoubt,
    /// A countersign of the round's scans every one of them already.
    Countersigned,
    /// The route passes none of them.
    NotPassed {
        /// The Stakes left in doubt, by `b_NN`.
        stakes: Vec<String>,
    },
    /// The round's own plan does not read as a playbook with a route.
    Unread,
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
        /// The Stakes, by `b_NN`, in route order.
        stakes: Vec<String>,
        /// The Stakes in doubt the route does not pass, by `b_NN`.
        left: Vec<String>,
    },
}

/// What became of a round's strip.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StripRound {
    /// None was asked for: no true `strip_sentry` card, or the seat has no
    /// core.
    NotWanted,
    /// The seat knows of no enemy Sentry whose owner has a Stake the seat
    /// lists.
    NoneSeen,
    /// No Sentry it knows of could be reached and stripped in this Push.
    TooFar,
    /// The round's own plan does not read as a playbook with a route.
    Unread,
    /// The plan with the round's last steps qualified and the seal refused
    /// it at a door after the verifier.
    NotSealed,
    /// The plan with the round's last steps did not qualify.
    Withdrawn {
        /// The enemy Stake, by `e_NN`.
        stake: String,
    },
    /// The gateway refused a call offering it, or answered malformed.
    Refused(Refused),
    /// Sealed.
    Written {
        /// The enemy Stake, by `e_NN`.
        stake: String,
    },
}

/// The scans composed for this round, in route order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Clears {
    /// Each Stake with the place in the route its step goes in front of.
    stops: Vec<(usize, String)>,
    /// The Stakes in doubt the route does not pass, by `b_NN`.
    pub(crate) left: Vec<String>,
}

impl Clears {
    /// The Stakes, by `b_NN`, in route order.
    pub(crate) fn stakes(&self) -> Vec<String> {
        self.stops.iter().map(|(_, stake)| stake.clone()).collect()
    }

    /// The operations that write the scans. The last place goes first, so none
    /// moves the place of another; they go behind every other operation of the
    /// offer, whose route their places were read from ([`clears`]).
    pub(crate) fn ops(&self) -> Vec<Json> {
        self.stops
            .iter()
            .rev()
            .map(|(place, stake)| {
                let scan = vec![crate::network::press("SCAN")];
                add_step(
                    *place,
                    crate::network::visit(&clear_label(stake), stake, scan),
                )
            })
            .collect()
    }
}

/// The strip composed for this round.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Strip {
    /// The enemy Stake, by `e_NN`.
    pub(crate) stake: String,
    /// The step.
    step: Json,
    /// The place in the route it goes in front of ([`leaving`]).
    place: usize,
    /// The timeout the step it goes in front of gets, when that one carries
    /// its own: the segment's whole length (module docs).
    after_ms: Option<i64>,
}

impl Strip {
    /// The operations that write it, its place and the timeout behind it read
    /// from the round's own plan, so they go in front of every other operation
    /// of the offer.
    pub(crate) fn ops(&self) -> Vec<Json> {
        let mut ops = Vec::new();
        if let Some(timeout) = self.after_ms {
            ops.push(crate::playbook::op(
                "add",
                &format!("{ROUTE}{}/timeout_ms", self.place),
                Some(number(timeout)),
            ));
        }
        ops.push(add_step(self.place, self.step.clone()));
        ops
    }
}

/// Where a route's steps are, in a playbook.
const ROUTE: &str = "/declarative/route/";

/// The operation that puts `step` in front of the route's step at `place`.
fn add_step(place: usize, step: Json) -> Json {
    crate::playbook::op("add", &format!("{ROUTE}{place}"), Some(step))
}

/// The round's own plan does not read as a playbook with a route.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Unread;

/// The steps of the route of `text`.
///
/// # Errors
///
/// [`Unread`].
fn route_of(text: &str) -> Result<Vec<Json>, Unread> {
    let body = pharmakos_proto::json::read(&strip_comments(text)).map_err(|_| Unread)?;
    match body
        .get("declarative")
        .and_then(|declarative| declarative.get("route"))
    {
        Some(Json::Array(route)) => Ok(route.clone()),
        Some(_) | None => Err(Unread),
    }
}

/// `route` once `ops` are applied to it: each adds one whole step, at a place
/// or at the end, or a member of a step, which moves none.
///
/// # Errors
///
/// [`Unread`] for an operation that is neither.
fn with_ops(mut route: Vec<Json>, ops: &[Json]) -> Result<Vec<Json>, Unread> {
    for op in ops {
        let (Some(Json::String(verb)), Some(Json::String(path)), Some(value)) =
            (op.get("op"), op.get("path"), op.get("value"))
        else {
            return Err(Unread);
        };
        let place = path.strip_prefix(ROUTE).ok_or(Unread)?;
        if verb != "add" {
            return Err(Unread);
        }
        if place == "-" {
            route.push(value.clone());
        } else if let Some((step, _)) = place.split_once('/') {
            let step: usize = step.parse().map_err(|_| Unread)?;
            if step >= route.len() {
                return Err(Unread);
            }
        } else {
            let place: usize = place.parse().map_err(|_| Unread)?;
            if place > route.len() {
                return Err(Unread);
            }
            route.insert(place, value.clone());
        }
    }
    Ok(route)
}

/// Whether `step` already scans the Stake `id`.
fn scans(step: &Json, id: &str) -> bool {
    let Some(visit) = step.get("interface") else {
        return false;
    };
    let here = visit
        .get("beacon")
        .and_then(|beacon| beacon.get("beacon_id"))
        .is_some_and(|named| *named == string(id));
    let scan = crate::network::press("SCAN");
    here && matches!(visit.get("rows"), Some(Json::Array(rows)) if rows.contains(&scan))
}

/// The scans of the Stakes in doubt that the route of `text` passes once `ops`,
/// the offer's other operations, are applied to it (module docs), or why there
/// are none.
///
/// # Errors
///
/// [`DoubtRound::NoneInDoubt`], [`DoubtRound::Countersigned`],
/// [`DoubtRound::NotPassed`] and [`DoubtRound::Unread`].
pub(crate) fn clears(
    situation: &Situation,
    tuning: &Tuning,
    text: &str,
    ops: &[Json],
) -> Result<Clears, DoubtRound> {
    let mut doubted: Vec<(&str, [i32; 3])> = situation
        .own_beacons()
        .filter(|beacon| beacon.works.in_doubt)
        .map(|beacon| (beacon.id.as_str(), beacon.at))
        .collect();
    if doubted.is_empty() {
        return Err(DoubtRound::NoneInDoubt);
    }
    let route = route_of(text)
        .and_then(|route| with_ops(route, ops))
        .map_err(|Unread| DoubtRound::Unread)?;
    doubted.retain(|(id, _)| !route.iter().any(|step| scans(step, id)));
    if doubted.is_empty() {
        return Err(DoubtRound::Countersigned);
    }
    let mut stops: Vec<(usize, String)> = Vec::new();
    let mut stands = situation.commander().map(column);
    for (index, step) in route.iter().enumerate() {
        let to = match goes(situation, step).map_err(|_| DoubtRound::Unread)? {
            Goes::Nowhere => continue,
            Goes::Unsaid => {
                stands = None;
                continue;
            }
            Goes::To(to) => to,
        };
        let from = match stands {
            Some(from) => from,
            // A place with no leg to it is still a place the route acts at.
            None => to,
        };
        let mut passed: Vec<(i128, &str)> = doubted
            .iter()
            .filter(|(id, _)| !stops.iter().any(|(_, held)| held == id))
            .filter_map(|(id, at)| {
                passes(from, to, column(*at), tuning.interface_range_voxels)
                    .map(|along| (along, *id))
            })
            .collect();
        passed.sort_unstable_by_key(|(along, id)| (*along, id.len(), *id));
        stops.extend(passed.into_iter().map(|(_, id)| (index, id.to_owned())));
        stands = Some(to);
    }
    let left: Vec<String> = doubted
        .iter()
        .filter(|(id, _)| !stops.iter().any(|(_, held)| held == id))
        .map(|(id, _)| (*id).to_owned())
        .collect();
    if stops.is_empty() {
        return Err(DoubtRound::NotPassed { stakes: left });
    }
    Ok(Clears { stops, left })
}

/// The round's strip (module docs), or why there is none.
///
/// # Errors
///
/// [`StripRound::NotWanted`] when the seat has no core;
/// [`StripRound::NoneSeen`], [`StripRound::TooFar`] and [`StripRound::Unread`].
pub(crate) fn strip(
    situation: &Situation,
    tuning: &Tuning,
    text: &str,
) -> Result<Strip, StripRound> {
    let core = situation.core().ok_or(StripRound::NotWanted)?;
    let from = match situation.commander() {
        Some(at) => at,
        // A commander the seat is not shown works from its core.
        None => core.at,
    };
    let known: Vec<_> = situation
        .known_guns
        .iter()
        .filter(|gun| gun.machine == KnownMachine::Sentry)
        .filter_map(|sentry| {
            let stake = situation
                .beacons
                .iter()
                .filter(|beacon| !beacon.own && beacon.seat == sentry.seat)
                .filter_map(|beacon| distance2(beacon.at, sentry.at).map(|far| (far, beacon)))
                .min_by(|(a, x), (b, y)| (a, x.id.len(), &x.id).cmp(&(b, y.id.len(), &y.id)))
                .map(|(_, beacon)| beacon)?;
            let at_a_core = situation
                .known_guns
                .iter()
                .any(|gun| gun.machine == KnownMachine::Core && column(gun.at) == column(stake.at));
            let far = distance2(core.at, sentry.at)?;
            Some(((at_a_core, far, sentry.at), stake))
        })
        .collect();
    if known.is_empty() {
        return Err(StripRound::NoneSeen);
    }
    let ((_, _, at), stake) = known
        .into_iter()
        .filter(|(_, stake)| {
            least_ms(tuning, from, stake.at).is_some_and(|least| least <= situation.segment_ms)
        })
        .min_by_key(|(key, _)| *key)
        .ok_or(StripRound::TooFar)?;
    let row = object(vec![(
        "tamper",
        object(vec![
            ("act", string("STRIP_MACHINE")),
            ("machine", voxel_json(at)),
        ]),
    )]);
    let route = route_of(text).map_err(|Unread| StripRound::Unread)?;
    let place = leaving(situation, tuning, &route).map_err(|Unread| StripRound::Unread)?;
    Ok(Strip {
        stake: stake.id.clone(),
        step: crate::network::visit(STRIP_SENTRY, &stake.id, vec![row]),
        place,
        after_ms: route
            .get(place)
            .and_then(|step| step.get("timeout_ms"))
            .map(|_| situation.segment_ms),
    })
}

/// The least time a commander at `from` takes to strip a machine of the Stake
/// at `stake`, game milliseconds: the straight way to within its reach, at the
/// cheapest step, and the work there. A floor, never an estimate; `None` for a
/// figure that does not fit.
fn least_ms(tuning: &Tuning, from: [i32; 3], stake: [i32; 3]) -> Option<i64> {
    let across = |p: i32, q: i32| i64::from(p).checked_sub(i64::from(q)).map(i64::abs);
    let voxels = across(from[0], stake[0])?
        .max(across(from[1], stake[1])?)
        .checked_sub(i64::from(tuning.interface_range_voxels))?
        .max(0);
    tuning
        .least_walk_ms(voxels)?
        .checked_add(tuning.times.visit_handshake)?
        .checked_add(tuning.times.strip_machine)
}

/// The place in `route` of the first step that takes the commander out of
/// reach of where it stands, or somewhere the file does not say; the route's
/// end where none does. Where it stands, and not its home: a commander out at
/// an outpost goes for the Sentry from there, before it walks home.
///
/// # Errors
///
/// [`Unread`].
fn leaving(situation: &Situation, tuning: &Tuning, route: &[Json]) -> Result<usize, Unread> {
    let stands = situation.commander().map(column);
    for (index, step) in route.iter().enumerate() {
        let stays = match goes(situation, step).map_err(|_| Unread)? {
            Goes::Nowhere => true,
            Goes::Unsaid => false,
            Goes::To(to) => stands.is_some_and(|from| {
                passes(from, from, to, tuning.interface_range_voxels).is_some()
            }),
        };
        if !stays {
            return Ok(index);
        }
    }
    Ok(route.len())
}

/// Where a route step takes the commander.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goes {
    /// Nowhere: the step waits or acts where the commander stands.
    Nowhere,
    /// To this column.
    To([i32; 2]),
    /// Somewhere the file does not say.
    Unsaid,
}

impl Goes {
    /// To `at`, or somewhere the file does not say.
    const fn said(at: Option<[i32; 2]>) -> Goes {
        match at {
            Some(at) => Goes::To(at),
            None => Goes::Unsaid,
        }
    }
}

/// Where `step` takes the commander, as far as the file says.
///
/// # Errors
///
/// [`Misread`] for a voxel that is none.
fn goes(situation: &Situation, step: &Json) -> Result<Goes, Misread> {
    if let Some(visit) = step.get("interface") {
        return Ok(Goes::said(
            visit
                .get("beacon")
                .and_then(|beacon| beacon_column(situation, beacon)),
        ));
    }
    let walk = step
        .get("place_beacon")
        .map(|place| place.get("at"))
        .or_else(|| step.get("move").map(|walk| walk.get("to")));
    match walk {
        // Any other step waits or acts where the commander stands.
        None => Ok(Goes::Nowhere),
        Some(None) => Ok(Goes::Unsaid),
        Some(Some(at)) => location(situation, at),
    }
}

/// Where a `gp.v1.Location` is, as far as the file says: a voxel, a Stake by
/// its name, or a feature by its name. A stepping stone's `toward` names the
/// feature it heads for and not the place it stands.
///
/// # Errors
///
/// [`Misread`] for a voxel that is none.
fn location(situation: &Situation, at: &Json) -> Result<Goes, Misread> {
    if at.get("voxel").is_some() {
        return Ok(Goes::To(column(location_voxel(at)?)));
    }
    if let Some(anchor) = at.get("beacon_anchor") {
        return Ok(Goes::said(beacon_column(situation, anchor)));
    }
    let Some(Json::String(named)) = at
        .get("covering")
        .or_else(|| at.get("on"))
        .and_then(|feature| feature.get("feature_id"))
    else {
        return Ok(Goes::Unsaid);
    };
    Ok(Goes::said(
        situation
            .features
            .iter()
            .find(|feature| feature.id == *named)
            .map(|feature| feature.anchor),
    ))
}

/// The column of the Stake a `gp.v1.BeaconRef` names, of any seat's the seat
/// lists; `None` for a selector.
fn beacon_column(situation: &Situation, reference: &Json) -> Option<[i32; 2]> {
    let Some(Json::String(named)) = reference.get("beacon_id") else {
        return None;
    };
    situation
        .beacons
        .iter()
        .find(|beacon| beacon.id == *named)
        .map(|beacon| column(beacon.at))
}

/// A voxel's column.
const fn column([x, y, _]: [i32; 3]) -> [i32; 2] {
    [x, y]
}

/// Whether `stake` stands within `reach` of the straight line from `from` to
/// `to`, and if so how far along it: the dot product, so two Stakes one leg
/// passes are read in the order it passes them.
///
/// No sum here leaves an `i128`, whatever the columns: a difference of two
/// `i32`s is under 2^32, so a product of two under 2^64, and the one square
/// of such a product is taken only of one already known to be under
/// `reach * (|x| + |y|)`, which is 2^49.
fn passes(from: [i32; 2], to: [i32; 2], stake: [i32; 2], reach: u16) -> Option<i128> {
    let wide = |a: i32, b: i32| i128::from(i64::from(a) - i64::from(b));
    let leg = [wide(to[0], from[0]), wide(to[1], from[1])];
    let out = [wide(stake[0], from[0]), wide(stake[1], from[1])];
    let back = [wide(stake[0], to[0]), wide(stake[1], to[1])];
    let reach2 = i128::from(reach) * i128::from(reach);
    let length2 = leg[0] * leg[0] + leg[1] * leg[1];
    let along = out[0] * leg[0] + out[1] * leg[1];
    let near = if along <= 0 {
        out[0] * out[0] + out[1] * out[1] <= reach2
    } else if along >= length2 {
        back[0] * back[0] + back[1] * back[1] <= reach2
    } else {
        // The distance is `|across| / length`, and the length is at most the
        // two sides summed, so past that bound it is past the reach.
        let across = out[0] * leg[1] - out[1] * leg[0];
        across.abs() <= i128::from(reach) * (leg[0].abs() + leg[1].abs())
            && across * across <= reach2 * length2
    };
    near.then_some(along)
}

/// The round's sentence for the Stakes in doubt, for Easy's memo: those it
/// scans, those its route does not pass, and a turn at the seal. `None` where
/// there is nothing to say, and for a call the gateway refused, which the
/// host's log says.
#[must_use]
pub(crate) fn doubt_why(round: &DoubtRound) -> Option<String> {
    let left = |stakes: &[String]| {
        format!(
            "It leaves {} in doubt: its route does not pass there.",
            stakes.join(", ")
        )
    };
    match round {
        DoubtRound::Written { stakes, left: past } => {
            let scans = format!(
                "It scans {} on its way, to clear the doubt there.",
                stakes.join(", ")
            );
            Some(if past.is_empty() {
                scans
            } else {
                format!("{scans} {}", left(past))
            })
        }
        DoubtRound::NotPassed { stakes } => Some(left(stakes)),
        DoubtRound::Withdrawn { stakes } => Some(format!(
            "The Ledger turned down the round's last steps, so it scans none of {}.",
            stakes.join(", ")
        )),
        DoubtRound::NotSealed => Some(String::from(
            "The seal turned down the round's last steps, so it scans no Stake in doubt.",
        )),
        DoubtRound::NotWanted
        | DoubtRound::NoneInDoubt
        | DoubtRound::Countersigned
        | DoubtRound::Unread
        | DoubtRound::Refused(_) => None,
    }
}

/// The round's sentence for its strip, for Easy's memo: where it goes, or why
/// a strip its card asked for is not made. `None` where none was asked for,
/// and for a call the gateway refused, which the host's log says.
#[must_use]
pub(crate) fn strip_why(round: &StripRound) -> Option<String> {
    match round {
        StripRound::Written { stake } => Some(format!(
            "Its commander goes to {stake} to strip the Sentry there."
        )),
        StripRound::NoneSeen => Some(String::from("It knows of no enemy Sentry to strip.")),
        StripRound::TooFar => Some(String::from(
            "Every enemy Sentry it knows of is too far to reach and strip in this Push.",
        )),
        StripRound::Withdrawn { stake } => Some(format!(
            "The Ledger turned down the round's last steps, so it does not go to strip the \
             Sentry at {stake}."
        )),
        StripRound::NotSealed => Some(String::from(
            "The seal turned down the round's last steps, so it strips no Sentry.",
        )),
        StripRound::NotWanted | StripRound::Unread | StripRound::Refused(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Clears, DoubtRound, StripRound, clear_label, clears, doubt_why, passes, strip, strip_why,
    };
    use crate::situation::{Beacon, Feature, Kind, KnownGun, KnownMachine, Look, Situation, Works};
    use crate::tuning::{Richness, Tuning};
    use crate::wire::compact;

    fn tuning() -> Tuning {
        Tuning::read(include_str!("../../../rules/rules.v1.json")).expect("the rules text reads")
    }

    /// An own Stake, the core where `id` is `b_00`.
    fn own(id: &str, at: [i32; 2], in_doubt: bool) -> Beacon {
        Beacon {
            id: id.to_owned(),
            at: [at[0], at[1], 20],
            own: true,
            seat: 0,
            core: id == "b_00",
            powered: true,
            priority: None,
            look: None,
            sphere_radius_voxels: Some(24),
            works: Works {
                in_doubt,
                ..Works::default()
            },
        }
    }

    /// A look a second old, told as it was seen.
    const SEEN: Look = Look {
        seen_age_ms: 1_000,
        told_age_ms: 1_000,
        unconfirmed: false,
    };

    /// A Stake of `seat`'s the seat lists.
    fn theirs(id: &str, seat: u8, at: [i32; 2]) -> Beacon {
        Beacon {
            own: false,
            seat,
            core: false,
            look: Some(SEEN),
            sphere_radius_voxels: None,
            ..own(id, at, false)
        }
    }

    fn gun(seat: u8, machine: KnownMachine, at: [i32; 2]) -> KnownGun {
        KnownGun {
            seat,
            machine,
            at: [at[0], at[1], 20],
            look: SEEN,
        }
    }

    /// A playbook of `steps`, with a comment, as a player's file may hold.
    fn route(steps: &str) -> String {
        format!("{{\"declarative\": {{\"route\": [{steps}]}}}} // the round's own\n")
    }

    const HOME: &str = r#"{"interface": {"beacon": {"beacon_id": "b_00"}, "rows": []}}"#;
    const WAIT: &str = r#"{"hold": {"ms": 1000}}"#;
    const FAR: &str = r#"{"place_beacon": {"at": {"voxel": {"x": 100, "y": 0, "z": 20}}}}"#;
    const FAR_TIMED: &str =
        r#"{"place_beacon": {"at": {"voxel": {"x": 100, "y": 0, "z": 20}}}, "timeout_ms": 112000}"#;
    const ON_THE_VENT: &str =
        r#"{"place_beacon": {"at": {"covering": {"feature_id": "vent_100_100"}}}}"#;
    const TOWARD: &str = r#"{"place_beacon": {"at": {"toward": {"feature_id": "vent_100_100"}}}}"#;

    /// `situation` with the commander at `at`.
    fn from(at: [i32; 3], situation: Situation) -> Situation {
        Situation::of_places(
            Some(at),
            situation.beacons,
            situation.features,
            situation.known_guns,
        )
    }

    /// The core at the origin, three Stakes in doubt out along two legs and
    /// one far from both.
    fn doubted() -> Situation {
        Situation::of_places(
            Some([0, 0, 20]),
            vec![
                own("b_00", [0, 0], false),
                own("b_01", [80, 3], true),
                own("b_02", [40, -4], true),
                own("b_03", [98, 50], true),
                own("b_04", [50, 50], true),
            ],
            vec![Feature {
                id: String::from("vent_100_100"),
                kind: Kind::Vent,
                grade: Richness::Standard,
                anchor: [100, 100],
                live: true,
                covered: false,
                travel_ms: None,
            }],
            Vec::new(),
        )
    }

    /// Each Stake in doubt a leg passes is scanned in front of the step the
    /// leg leads to, the nearer first, and one no leg passes is not.
    #[test]
    fn the_stakes_in_doubt_a_route_passes_are_scanned_on_the_way() {
        let text = route(&[HOME, WAIT, FAR, ON_THE_VENT].join(", "));
        let found = clears(&doubted(), &tuning(), &text, &[]);
        assert_eq!(
            found
                .as_ref()
                .map(|found| (found.stakes(), found.left.clone())),
            Ok((
                ["b_02", "b_01", "b_03"].map(String::from).to_vec(),
                vec![String::from("b_04")]
            ))
        );
        let written: Vec<String> = found
            .iter()
            .flat_map(Clears::ops)
            .map(|op| compact(&op))
            .collect();
        let places: Vec<&str> = written
            .iter()
            .filter_map(|op| {
                ["route/2\"", "route/3\""]
                    .into_iter()
                    .find(|place| op.contains(place))
            })
            .collect();
        assert_eq!(places, ["route/3\"", "route/2\"", "route/2\""]);
        for (op, stake) in written.iter().zip(["b_03", "b_01", "b_02"]) {
            assert!(op.contains(&clear_label(stake)), "the last first: {op}");
            assert!(op.contains("\"SCAN\""), "{op}");
        }
    }

    /// A step whose place the file does not name starts no leg and ends none,
    /// and a Stake the route itself visits is passed.
    #[test]
    fn a_place_the_file_does_not_name_makes_no_leg() {
        let broken = route(&[TOWARD, FAR].join(", "));
        assert_eq!(
            clears(&doubted(), &tuning(), &broken, &[]),
            Err(DoubtRound::NotPassed {
                stakes: ["b_01", "b_02", "b_03", "b_04"].map(String::from).to_vec(),
            })
        );
        let visit = r#"{"interface": {"beacon": {"beacon_id": "b_04"}, "rows": []}}"#;
        let visited = route(&[TOWARD, visit].join(", "));
        let found = clears(&doubted(), &tuning(), &visited, &[]).expect("it visits one");
        assert_eq!(found.stakes(), ["b_04"]);
    }

    #[test]
    fn no_doubt_and_no_route_are_each_said() {
        let mut calm = doubted();
        for beacon in &mut calm.beacons {
            beacon.works.in_doubt = false;
        }
        assert_eq!(
            clears(&calm, &tuning(), &route(FAR), &[]),
            Err(DoubtRound::NoneInDoubt)
        );
        for text in [
            "not a playbook",
            "{}",
            r#"{"declarative": {"route": 7}}"#,
            r#"{"declarative": {"route": [{"move": {"to": {"voxel": {"x": "far"}}}}]}}"#,
        ] {
            assert_eq!(
                clears(&doubted(), &tuning(), text, &[]),
                Err(DoubtRound::Unread),
                "{text}"
            );
        }
    }

    /// The seat's core at the origin, seat 1's core with a Sentry beside it
    /// near, and its outpost with one further off.
    fn raidable() -> Situation {
        Situation::of_places(
            Some([0, 0, 20]),
            vec![
                own("b_00", [0, 0], false),
                theirs("e_01", 1, [60, 0]),
                theirs("e_02", 1, [200, 0]),
                theirs("e_03", 2, [198, 0]),
            ],
            Vec::new(),
            vec![
                gun(1, KnownMachine::Core, [60, 0]),
                gun(1, KnownMachine::Sentry, [64, 0]),
                gun(1, KnownMachine::Sentry, [196, 0]),
                gun(1, KnownMachine::Other, [10, 0]),
            ],
        )
    }

    /// An outpost's Sentry is taken before a nearer one at a core, at the
    /// nearest Stake of its own seat, in front of the first step that leaves
    /// home.
    #[test]
    fn a_strip_takes_an_outposts_sentry_first_and_goes_before_any_other_errand() {
        let text = route(&[HOME, WAIT, FAR].join(", "));
        let found = strip(&raidable(), &tuning(), &text).expect("a Sentry to strip");
        assert_eq!(
            found.stake, "e_02",
            "seat 2's nearer Stake is not its owner's"
        );
        let [op] = found.ops().try_into().expect("one operation");
        let op = compact(&op);
        assert!(op.contains("/declarative/route/2\""), "{op}");
        assert!(op.contains("\"STRIP_MACHINE\""), "{op}");
        assert!(op.contains("\"x\":196"), "{op}");

        let mut home_only = raidable();
        home_only.known_guns.remove(2);
        let found = strip(&home_only, &tuning(), &route(HOME)).expect("the core's Sentry");
        assert_eq!(found.stake, "e_01");
        let [op] = found.ops().try_into().expect("one operation");
        assert!(
            compact(&op).contains("/declarative/route/1\""),
            "at the end of a route that never leaves home: {op:?}"
        );
    }

    #[test]
    fn a_seat_that_knows_of_no_sentry_strips_none() {
        let mut none = raidable();
        none.known_guns
            .retain(|gun| gun.machine != KnownMachine::Sentry);
        let text = route(FAR);
        assert_eq!(strip(&none, &tuning(), &text), Err(StripRound::NoneSeen));
        // One whose owner has no Stake the seat lists has nowhere to visit.
        let mut unlisted = raidable();
        unlisted.beacons.retain(|beacon| beacon.seat != 1);
        assert_eq!(
            strip(&unlisted, &tuning(), &text),
            Err(StripRound::NoneSeen)
        );
        let mut coreless = raidable();
        coreless.beacons.retain(|beacon| !beacon.own);
        assert_eq!(
            strip(&coreless, &tuning(), &text),
            Err(StripRound::NotWanted)
        );
        assert_eq!(
            strip(&raidable(), &tuning(), "not a playbook"),
            Err(StripRound::Unread)
        );
    }

    /// A commander out at an outpost goes for the Sentry from there: the core's
    /// own visit, which opens every route Easy composes, is an errand too.
    #[test]
    fn a_strip_goes_before_the_walk_home_where_the_commander_is_out() {
        let out = from([150, 0, 20], raidable());
        let found = strip(&out, &tuning(), &route(&[WAIT, HOME, FAR].join(", ")));
        let [op] = found.expect("a Sentry").ops().try_into().expect("one");
        assert!(compact(&op).contains("/declarative/route/1\""), "{op:?}");
    }

    /// The placement a strip goes in front of was priced from home, so its
    /// timeout becomes the segment's whole length, before the strip moves its
    /// place; a step with no timeout of its own gets none.
    #[test]
    fn the_placement_behind_a_strip_gets_the_whole_segment() {
        let text = route(&[HOME, FAR_TIMED, FAR_TIMED].join(", "));
        let found = strip(&raidable(), &tuning(), &text).expect("a Sentry");
        let [timeout, step] = found.ops().try_into().expect("two operations");
        let timeout = compact(&timeout);
        assert!(
            timeout.contains("/declarative/route/1/timeout_ms\""),
            "{timeout}"
        );
        assert!(timeout.contains("480000"), "{timeout}");
        assert!(compact(&step).contains("/declarative/route/1\""));
        let untimed = strip(&raidable(), &tuning(), &route(FAR)).expect("a Sentry");
        assert_eq!(untimed.ops().len(), 1);
    }

    /// A Sentry the commander could not walk to and strip in the whole Push is
    /// not gone for: the nearer one at a core is, though an outpost's comes
    /// first; and with none in reach the strip is not written. The outpost
    /// Stake is 196 voxels past the reach, the core's 56, at a voxel a second,
    /// and the work is 9.5 s.
    #[test]
    fn a_sentry_past_the_pushs_walk_is_not_gone_for() {
        let text = route(FAR);
        let mut short = raidable();
        for (segment_ms, taken) in [
            (205_500, Ok("e_02")),
            (205_499, Ok("e_01")),
            (65_500, Ok("e_01")),
            (65_499, Err(StripRound::TooFar)),
        ] {
            short.segment_ms = segment_ms;
            let found = strip(&short, &tuning(), &text);
            assert_eq!(
                found.as_ref().map(|found| found.stake.as_str()),
                taken.as_ref().copied(),
                "{segment_ms}"
            );
        }
    }

    /// The walk to the strip is a leg of the route, and so is the walk back:
    /// a Stake the way there passes is scanned on the way there.
    #[test]
    fn the_way_to_a_strip_passes_stakes_too() {
        let mut both = raidable();
        both.beacons.push(own("b_01", [50, 0], true));
        both.beacons.push(own("b_02", [200, 100], true));
        let text = route(r#"{"place_beacon": {"at": {"voxel": {"x": 200, "y": 120, "z": 20}}}}"#);
        let taken = strip(&both, &tuning(), &text).expect("a Sentry");
        let ahead = taken.ops();
        let found = clears(&both, &tuning(), &text, &ahead).expect("two passed");
        assert_eq!(found.stakes(), ["b_01", "b_02"]);
        let places: Vec<bool> = found
            .ops()
            .iter()
            .map(compact)
            .zip(["route/1\"", "route/0\""])
            .map(|(op, place)| op.contains(place))
            .collect();
        assert_eq!(places, [true, true], "behind the strip, and before it");
    }

    /// The round's other last steps are walks too: the core's visit at the
    /// route's end takes the commander home past a Stake, and a step put at
    /// the front moves every place behind it.
    #[test]
    fn the_last_steps_are_legs_of_the_route() {
        let add = |place: &str, step: &str| {
            crate::playbook::op(
                "add",
                &format!("/declarative/route/{place}"),
                Some(pharmakos_proto::json::read(step).expect("a step")),
            )
        };
        let out = route(r#"{"place_beacon": {"at": {"voxel": {"x": 0, "y": 100, "z": 20}}}}"#);
        assert!(matches!(
            clears(&doubted(), &tuning(), &out, &[]),
            Err(DoubtRound::NotPassed { .. })
        ));
        let visit = r#"{"interface": {"beacon": {"beacon_id": "b_04"}, "rows": []}}"#;
        let behind = clears(&doubted(), &tuning(), &out, &[add("-", visit)]).expect("one");
        assert_eq!(behind.stops, [(1, String::from("b_04"))]);
        let ahead = [add("0", HOME), add("1/timeout_ms", "7"), add("-", visit)];
        let shifted = clears(&doubted(), &tuning(), &out, &ahead).expect("one");
        assert_eq!(shifted.stops, [(2, String::from("b_04"))]);
        // An operation that is no step added is not read past.
        for odd in [
            crate::playbook::op("remove", "/declarative/route/0", None),
            add("9", HOME),
            add("9/timeout_ms", "7"),
            add("first", HOME),
            crate::playbook::op("add", "/title", Some(crate::wire::string("x"))),
        ] {
            assert_eq!(
                clears(&doubted(), &tuning(), &out, std::slice::from_ref(&odd)),
                Err(DoubtRound::Unread),
                "{odd:?}"
            );
        }
    }

    /// A Stake the round already scans is not scanned twice, nor said to be
    /// left in doubt.
    #[test]
    fn a_countersigned_stake_gets_no_second_scan() {
        let scan = |stake: &str| {
            format!(
                r#"{{"interface": {{"beacon": {{"beacon_id": "{stake}"}}, "rows": [{{"press": {{"kind": "SCAN"}}}}]}}}}"#
            )
        };
        let one = route(&[String::from(FAR), scan("b_01")].join(", "));
        let found = clears(&doubted(), &tuning(), &one, &[]).expect("b_02 is passed");
        assert_eq!(found.stakes(), ["b_02"]);
        assert_eq!(found.left, ["b_03", "b_04"]);
        let all = ["b_01", "b_02", "b_03", "b_04"].map(scan).join(", ");
        assert_eq!(
            clears(&doubted(), &tuning(), &route(&all), &[]),
            Err(DoubtRound::Countersigned)
        );
    }

    /// A walk to a Stake by its name is a leg: the library's `to_core`.
    #[test]
    fn a_move_to_a_named_stake_is_a_leg() {
        let to_core = r#"{"move": {"to": {"beacon_anchor": {"beacon_id": "b_00"}}}}"#;
        let safest = r#"{"move": {"to": {"safest": {}}}}"#;
        let out = from([80, 0, 20], doubted());
        let found = clears(&out, &tuning(), &route(to_core), &[]).expect("two on the way home");
        assert_eq!(found.stakes(), ["b_01", "b_02"]);
        assert!(matches!(
            clears(&out, &tuning(), &route(safest), &[]),
            Err(DoubtRound::NotPassed { .. })
        ));
    }

    /// A leg passes a Stake within reach of its line, its two ends included,
    /// and the one it comes to first is the one read first.
    #[test]
    fn a_leg_passes_what_stands_within_reach_of_its_line() {
        let leg = |stake| passes([0, 0], [100, 0], stake, 4);
        assert!(leg([50, 4]).is_some(), "at the reach");
        assert!(leg([50, 5]).is_none(), "one column past it");
        assert!(leg([-4, 0]).is_some() && leg([-5, 0]).is_none(), "behind");
        assert!(leg([104, 0]).is_some() && leg([105, 0]).is_none(), "past");
        assert!(leg([103, 3]).is_none(), "round the end, not square to it");
        assert!(leg([20, 1]) < leg([60, -1]), "in the order it passes them");
        let slant = |stake| passes([0, 0], [30, 40], stake, 4);
        assert!(slant([18, 18]).is_some(), "3.6 columns from it");
        assert!(slant([19, 17]).is_none(), "5 columns from it");
        // A leg that goes nowhere is the place itself.
        assert!(passes([7, 7], [7, 7], [7, 11], 4).is_some());
        assert!(passes([7, 7], [7, 7], [7, 12], 4).is_none());
        // The widest columns an `i32` names, on the line and as far off it as
        // they go.
        let (low, high) = (i32::MIN, i32::MAX);
        assert!(passes([low, low], [high, high], [0, 0], u16::MAX).is_some());
        assert!(passes([low, low], [high, high], [low, high], u16::MAX).is_none());
    }

    /// The memo says what it scans, what it leaves in doubt, and why a strip
    /// its card asked for is not made; a refused call is the host's log's.
    #[test]
    fn the_memo_says_what_is_scanned_left_and_stripped() {
        let ids = |ids: &[&str]| ids.iter().map(|id| String::from(*id)).collect::<Vec<_>>();
        let doubts = [
            (
                DoubtRound::Written {
                    stakes: ids(&["b_00", "b_02"]),
                    left: Vec::new(),
                },
                Some("It scans b_00, b_02 on its way, to clear the doubt there."),
            ),
            (
                DoubtRound::Written {
                    stakes: ids(&["b_01"]),
                    left: ids(&["b_03"]),
                },
                Some(
                    "It scans b_01 on its way, to clear the doubt there. It leaves b_03 in doubt: \
                     its route does not pass there.",
                ),
            ),
            (
                DoubtRound::NotPassed {
                    stakes: ids(&["b_03", "b_04"]),
                },
                Some("It leaves b_03, b_04 in doubt: its route does not pass there."),
            ),
            (
                DoubtRound::Withdrawn {
                    stakes: ids(&["b_01"]),
                },
                Some("The Ledger turned down the round's last steps, so it scans none of b_01."),
            ),
            (DoubtRound::NoneInDoubt, None),
            (DoubtRound::Countersigned, None),
        ];
        for (round, said) in doubts {
            assert_eq!(doubt_why(&round).as_deref(), said, "{round:?}");
        }
        let stake = || String::from("e_01");
        let strips = [
            (
                StripRound::Written { stake: stake() },
                Some("Its commander goes to e_01 to strip the Sentry there."),
            ),
            (
                StripRound::NoneSeen,
                Some("It knows of no enemy Sentry to strip."),
            ),
            (
                StripRound::TooFar,
                Some("Every enemy Sentry it knows of is too far to reach and strip in this Push."),
            ),
            (
                StripRound::Withdrawn { stake: stake() },
                Some(
                    "The Ledger turned down the round's last steps, so it does not go to strip \
                     the Sentry at e_01.",
                ),
            ),
            (StripRound::NotWanted, None),
            (StripRound::Unread, None),
        ];
        for (round, said) in strips {
            assert_eq!(strip_why(&round).as_deref(), said, "{round:?}");
        }
    }
}
