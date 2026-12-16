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
//! The route read is the round's own plan as it qualified, before the last
//! steps join it, from where the commander stands. A step whose place the
//! file does not name (a selector, a stepping stone, which stands somewhere
//! on the way) starts no leg and ends none, so a Stake beside it may be left
//! in doubt and none is ever visited for a guess. The scan goes in front of
//! the step the leg leads to.
//!
//! # The strip
//!
//! A `strip_sentry` card sends the commander, before the route's first step
//! that leaves home, to one enemy Sentry the seat knows of, in sight or
//! remembered (the briefing's `known_guns`, the list the Ledger warns by), to
//! write one `tamper` row. The seat is never told which Stake a Sentry answers
//! to, so the visit is to the nearest Stake of that enemy's the seat lists.
//! Where that is not the Sentry's, or the Sentry has gone since it was seen,
//! the step fails `no_such_machine` and the route goes on.
//!
//! It goes first because an enemy's home is most of a Push's walk away: at
//! the route's end, behind a round's other errands, the commander never
//! arrived in any of twenty matches. What stands behind it in the route is
//! done only with the time that is left, which is the play's price.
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
use crate::wire::{Misread, Refused, location_voxel, object, string, strip_comments, voxel_json};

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
}

impl Clears {
    /// The Stakes, by `b_NN`, in route order.
    pub(crate) fn stakes(&self) -> Vec<String> {
        self.stops.iter().map(|(_, stake)| stake.clone()).collect()
    }
}

/// The strip composed for this round.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Strip {
    /// The enemy Stake, by `e_NN`.
    pub(crate) stake: String,
    /// The step.
    pub(crate) step: Json,
    /// The place in the route it goes in front of: the first step that leaves
    /// home, or the route's end where none does.
    place: usize,
}

/// The operations that write the round's scans of Stakes in doubt and its
/// strip, the strip in front of a scan at the same place. The last place goes
/// first, so none moves the place of another; they go before any other
/// operation on the route, whose places they were read from. One the round
/// has none of (its `Err`, which says why, is the caller's to keep) adds none.
pub(crate) fn ops(
    clears: &Result<Clears, DoubtRound>,
    strip: &Result<Strip, StripRound>,
) -> Vec<Json> {
    let mut steps: Vec<(usize, Json)> = strip
        .iter()
        .map(|strip| (strip.place, strip.step.clone()))
        .chain(
            clears
                .iter()
                .flat_map(|clears| clears.stops.iter())
                .map(|(place, stake)| {
                    let scan = vec![crate::network::press("SCAN")];
                    (
                        *place,
                        crate::network::visit(&clear_label(stake), stake, scan),
                    )
                }),
        )
        .collect();
    // Stable, so two at one place keep the order above.
    steps.sort_by_key(|(place, _)| *place);
    steps
        .into_iter()
        .rev()
        .map(|(place, step)| {
            crate::playbook::op("add", &format!("/declarative/route/{place}"), Some(step))
        })
        .collect()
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

/// The scans of the Stakes in doubt that the route of `text` passes (module
/// docs), or why there are none.
///
/// # Errors
///
/// [`DoubtRound::NoneInDoubt`], [`DoubtRound::NotPassed`] and
/// [`DoubtRound::Unread`].
pub(crate) fn clears(
    situation: &Situation,
    tuning: &Tuning,
    text: &str,
) -> Result<Clears, DoubtRound> {
    let doubted: Vec<(&str, [i32; 3])> = situation
        .own_beacons()
        .filter(|beacon| beacon.works.in_doubt)
        .map(|beacon| (beacon.id.as_str(), beacon.at))
        .collect();
    if doubted.is_empty() {
        return Err(DoubtRound::NoneInDoubt);
    }
    let route = route_of(text).map_err(|Unread| DoubtRound::Unread)?;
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
    if stops.is_empty() {
        return Err(DoubtRound::NotPassed {
            stakes: doubted.iter().map(|(id, _)| (*id).to_owned()).collect(),
        });
    }
    Ok(Clears { stops })
}

/// The round's strip (module docs), or why there is none.
///
/// # Errors
///
/// [`StripRound::NotWanted`] when the seat has no core;
/// [`StripRound::NoneSeen`] and [`StripRound::Unread`].
pub(crate) fn strip(
    situation: &Situation,
    tuning: &Tuning,
    text: &str,
) -> Result<Strip, StripRound> {
    let core = situation.core().ok_or(StripRound::NotWanted)?;
    let target = situation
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
        .min_by_key(|(key, _)| *key);
    let ((_, _, at), stake) = target.ok_or(StripRound::NoneSeen)?;
    let row = object(vec![(
        "tamper",
        object(vec![
            ("act", string("STRIP_MACHINE")),
            ("machine", voxel_json(at)),
        ]),
    )]);
    Ok(Strip {
        stake: stake.id.clone(),
        step: crate::network::visit(STRIP_SENTRY, &stake.id, vec![row]),
        place: leaving(situation, tuning, text).map_err(|Unread| StripRound::Unread)?,
    })
}

/// The place in the route of `text` of the first step that takes the
/// commander out of reach of where it stands, or somewhere the file does not
/// say; the route's end where none does.
///
/// # Errors
///
/// [`Unread`].
fn leaving(situation: &Situation, tuning: &Tuning, text: &str) -> Result<usize, Unread> {
    let route = route_of(text)?;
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
    if let Some(place) = step.get("place_beacon").or_else(|| step.get("hold")) {
        return match place.get("at") {
            // A hold with no place waits where the commander stands.
            None if step.get("hold").is_some() => Ok(Goes::Nowhere),
            None => Ok(Goes::Unsaid),
            Some(at) => location(situation, at),
        };
    }
    if step.get("move").is_some() {
        return Ok(Goes::Unsaid);
    }
    Ok(Goes::Nowhere)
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

/// The round's sentence for the doubt it clears, for Easy's memo: empty
/// unless the scans were sealed.
#[must_use]
pub(crate) fn doubt_why(round: &DoubtRound) -> Option<String> {
    match round {
        DoubtRound::Written { stakes } => Some(format!(
            "It scans {} on its way, to clear the doubt there.",
            stakes.join(", ")
        )),
        _ => None,
    }
}

/// The round's sentence for its strip, for Easy's memo: empty unless it was
/// sealed.
#[must_use]
pub(crate) fn strip_why(round: &StripRound) -> Option<String> {
    match round {
        StripRound::Written { stake } => Some(format!(
            "Its commander goes to {stake} to strip the Sentry there."
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DoubtRound, StripRound, clear_label, clears, doubt_why, ops, passes, strip, strip_why,
    };
    use crate::situation::{Beacon, Feature, Kind, KnownGun, KnownMachine, Situation, Works};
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
            sighting_age_ms: None,
            sphere_radius_voxels: Some(24),
            works: Works {
                in_doubt,
                ..Works::default()
            },
        }
    }

    /// A Stake of `seat`'s the seat lists.
    fn theirs(id: &str, seat: u8, at: [i32; 2]) -> Beacon {
        Beacon {
            own: false,
            seat,
            core: false,
            sighting_age_ms: Some(1_000),
            sphere_radius_voxels: None,
            ..own(id, at, false)
        }
    }

    fn gun(seat: u8, machine: KnownMachine, at: [i32; 2]) -> KnownGun {
        KnownGun {
            seat,
            machine,
            at: [at[0], at[1], 20],
        }
    }

    /// A playbook of `steps`, with a comment, as a player's file may hold.
    fn route(steps: &str) -> String {
        format!("{{\"declarative\": {{\"route\": [{steps}]}}}} // the round's own\n")
    }

    const NO_DOUBT: Result<super::Clears, DoubtRound> = Err(DoubtRound::NotWanted);
    const NO_STRIP: Result<super::Strip, StripRound> = Err(StripRound::NotWanted);
    const HOME: &str = r#"{"interface": {"beacon": {"beacon_id": "b_00"}, "rows": []}}"#;
    const WAIT: &str = r#"{"hold": {"for_ms": 1000}}"#;
    const FAR: &str = r#"{"place_beacon": {"at": {"voxel": {"x": 100, "y": 0, "z": 20}}}}"#;
    const ON_THE_VENT: &str =
        r#"{"place_beacon": {"at": {"covering": {"feature_id": "vent_100_100"}}}}"#;
    const TOWARD: &str = r#"{"place_beacon": {"at": {"toward": {"feature_id": "vent_100_100"}}}}"#;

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
        let found = clears(&doubted(), &tuning(), &text);
        assert_eq!(
            found.as_ref().map(super::Clears::stakes),
            Ok(["b_02", "b_01", "b_03"].map(String::from).to_vec())
        );
        let written: Vec<String> = ops(&found, &NO_STRIP).iter().map(compact).collect();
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
            clears(&doubted(), &tuning(), &broken),
            Err(DoubtRound::NotPassed {
                stakes: ["b_01", "b_02", "b_03", "b_04"].map(String::from).to_vec(),
            })
        );
        let visit = r#"{"interface": {"beacon": {"beacon_id": "b_04"}, "rows": []}}"#;
        let visited = route(&[TOWARD, visit].join(", "));
        let found = clears(&doubted(), &tuning(), &visited).expect("it visits one");
        assert_eq!(found.stakes(), ["b_04"]);
    }

    #[test]
    fn no_doubt_and_no_route_are_each_said() {
        let mut calm = doubted();
        for beacon in &mut calm.beacons {
            beacon.works.in_doubt = false;
        }
        assert_eq!(
            clears(&calm, &tuning(), &route(FAR)),
            Err(DoubtRound::NoneInDoubt)
        );
        for text in [
            "not a playbook",
            "{}",
            r#"{"declarative": {"route": 7}}"#,
            r#"{"declarative": {"route": [{"hold": {"at": {"voxel": {"x": "far"}}}}]}}"#,
        ] {
            assert_eq!(
                clears(&doubted(), &tuning(), text),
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
        let [op] = ops(&NO_DOUBT, &Ok(found))
            .try_into()
            .expect("one operation");
        let op = compact(&op);
        assert!(op.contains("/declarative/route/2\""), "{op}");
        assert!(op.contains("\"STRIP_MACHINE\""), "{op}");
        assert!(op.contains("\"x\":196"), "{op}");

        let mut home_only = raidable();
        home_only.known_guns.remove(2);
        let found = strip(&home_only, &tuning(), &route(HOME)).expect("the core's Sentry");
        assert_eq!(found.stake, "e_01");
        let [op] = ops(&NO_DOUBT, &Ok(found))
            .try_into()
            .expect("one operation");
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

    /// A strip and a scan at one place: the strip stands first.
    #[test]
    fn a_strip_stands_in_front_of_a_scan_at_the_same_place() {
        let mut both = raidable();
        both.beacons.push(own("b_01", [50, 0], true));
        let text = route(FAR);
        let scans = clears(&both, &tuning(), &text);
        let taken = strip(&both, &tuning(), &text);
        let written: Vec<String> = ops(&scans, &taken).iter().map(compact).collect();
        assert_eq!(written.len(), 2, "one of each: {written:?}");
        assert!(written.iter().all(|op| op.contains("route/0\"")));
        // Each is inserted in front of what stands there, so the last one
        // written is the first the commander does.
        assert!(
            written
                .last()
                .is_some_and(|op| op.contains("STRIP_MACHINE"))
        );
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

    #[test]
    fn only_what_was_sealed_is_said() {
        assert_eq!(
            doubt_why(&DoubtRound::Written {
                stakes: vec![String::from("b_00"), String::from("b_02")],
            })
            .as_deref(),
            Some("It scans b_00, b_02 on its way, to clear the doubt there.")
        );
        assert_eq!(doubt_why(&DoubtRound::NoneInDoubt), None);
        assert_eq!(
            strip_why(&StripRound::Written {
                stake: String::from("e_01"),
            })
            .as_deref(),
            Some("Its commander goes to e_01 to strip the Sentry there.")
        );
        assert_eq!(strip_why(&StripRound::NoneSeen), None);
    }
}
