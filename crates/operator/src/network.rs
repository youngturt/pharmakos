// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Easy's network (S4's slice 3; decisions-log item 271): its core and one
//! Stake beside it, both on the seat's roll and joined by buried cable
//! (`holdfast.md`, sections 6 and 8). S4's plan, section 5, leaves whether
//! Easy commissions to slice 3's lane, which decides: it does, in the plainest
//! way a player can, with the same rows and no more, and the "never
//! commission" doctrine (`scenarios/doctrines/never_commission.jsonc`, Easy
//! with no `network` card) measures what that is worth. Easy is recorded,
//! not tuned (item 227, point 35).
//!
//! # Which Stake
//!
//! The **partner** is the seat's own Stake, not the core, nearest the core by
//! columns (ties to the lowest id) whose column lies within the core's
//! sphere, so the core's own Build list can lay the whole run inside its
//! holding, and whose record holds a vouch, or which the Ledger has entered
//! so a vouch by hand may be pressed there. A Stake of the core's column is
//! no partner: a cable joins two different Stakes. Ties go to the lowest
//! number: a handle is `b_` and a zero-padded number, so a shorter handle is
//! a lower one, and handles of one length order as their text.
//!
//! The run never leaves the core's holding, so the Ledger's `E0520` never
//! refuses it: the sim walks a run one column a step, never away from its far
//! end on either axis, so every column of it lies in the box whose corners
//! are the two ends, and every column of that box is no farther from the
//! core, by columns, than the partner is. The core must carry the Build
//! mandate, since only a Build Stake lays cable (`holdfast.md`, section 8):
//! the `get_beacon` that reads its list reads its mandate too, and a core on
//! another writes nothing ([`NetworkRound::CoreNotBuilding`]).
//!
//! # What it writes
//!
//! Nothing until the core's record holds a vouch: a commission needs one
//! (`E0521`), and the core's vouch is the Sentry step's (decisions-log item
//! 261). Then, each round, only what is still missing, in two steps appended
//! to the route's end, each skipped rather than retried if it fails:
//!
//! - at the core: a commission while the record holds none, and a `cable`
//!   Build target from the core to the partner while the core's list
//!   (`get_beacon`) holds none to it;
//! - at the partner: a vouch by hand while its record holds none, then a
//!   commission while it holds none.
//!
//! The steps come last, so they never displace a goal, and their cable is
//! paid from what is left in the Push, as any Build target's is. The plan
//! with them is offered to the seal, which verifies it at FULL depth; one it
//! refuses is offered again without them ([`NetworkRound::Withdrawn`],
//! [`NetworkRound::NotSealed`]).
//!
//! # The Stakes beside the core
//!
//! What a Stake's machines and scouts learn reaches the seat only through
//! whole cable to its core (M7's `sense1b`; `docs/design/sensing.md`,
//! section 3.1): a Survey post or a raid's post that stands alone keeps what
//! its own group knows. So each round, whatever its doctrine's cards, Easy
//! cables its core to every Stake of its own whose column lies inside the
//! core's sphere, of any grade, dark ones included, and that the core's
//! Build list holds no cable to ([`joins`]): one step at the core, labelled
//! [`CABLE_CORE`], written beside the network's and falling with them. A
//! post placed this round is not on the snapshot yet, so it is cabled the
//! round after. The network's partner is left to the network's own row,
//! which lays the same cable. The run stays in the core's holding for the
//! reason the partner's does, so `E0520` never refuses it, and a cable needs
//! no vouch: only a commission does.

use pharmakos_proto::json::Json;

use crate::situation::{Hold, Situation};
use crate::wire::{Misread, Refused, Wire, array_of, malformed, object, string, text_of};

/// The label of the core's network step.
pub(crate) const COMMISSION_CORE: &str = "commission_core";

/// The label of the partner's network step.
pub(crate) const COMMISSION_STAKE: &str = "commission_stake";

/// The label of the step that cables the core to the Stakes beside it
/// ([`joins`]).
pub(crate) const CABLE_CORE: &str = "cable_core";

/// A cable's blueprint id, as a Build target spells it.
const CABLE_BLUEPRINT: &str = "cable";

/// What became of a round's network.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NetworkRound {
    /// None was asked for: the doctrine has no true network card (as
    /// `scenarios/doctrines/never_commission.jsonc`), or the seat is shown
    /// no core, no complete view or no sphere of its core.
    NotWanted,
    /// The core's record holds no vouch yet, so no commission can hold.
    CoreNotVouched,
    /// The core carries no Build mandate, so it lays no cable.
    CoreNotBuilding,
    /// No Stake of the seat's may be its partner (module docs).
    NoPartner,
    /// The core and the partner are both on the roll and the core's list
    /// lays a cable to it: nothing is left to write.
    Joined {
        /// The partner's `b_NN`.
        partner: String,
    },
    /// The plan with the rows qualified and the seal refused it at a door
    /// after the verifier: the plan without them was offered instead.
    NotSealed,
    /// The plan with the rows did not qualify: the plan without them was
    /// offered instead.
    Withdrawn {
        /// The partner's `b_NN`.
        partner: String,
    },
    /// Sealed with the rows still missing.
    Written {
        /// The partner's `b_NN`.
        partner: String,
    },
    /// The gateway refused a call composing or offering the rows, or
    /// answered one malformed: the plan without them was offered instead.
    Refused(Refused),
}

/// The network steps composed for this round, before they are checked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Network {
    /// The partner's `b_NN`.
    pub(crate) partner: String,
    /// The steps, the core's first, each with at least one row.
    pub(crate) steps: Vec<Json>,
}

impl Network {
    /// Whether the partner's step vouches for it by hand.
    pub(crate) fn vouches_partner(&self) -> bool {
        self.steps.iter().any(|step| {
            step.get("label") == Some(&Json::String(String::from(COMMISSION_STAKE)))
                && step
                    .get("interface")
                    .and_then(|interface| interface.get("rows"))
                    .is_some_and(|rows| match rows {
                        Json::Array(rows) => rows.contains(&press("VOUCH")),
                        _ => false,
                    })
        })
    }
}

/// The round's network steps, or why there are none.
pub(crate) fn network(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    vouches: bool,
    reads: &mut crate::reads::Reads,
) -> Result<Network, NetworkRound> {
    if !situation.view_complete() {
        return Err(NetworkRound::NotWanted);
    }
    let core = situation.core().ok_or(NetworkRound::NotWanted)?;
    let radius = core.sphere_radius_voxels.ok_or(NetworkRound::NotWanted)?;
    let core_hold = situation.hold(&core.id).ok_or(NetworkRound::NotWanted)?;
    if !matches!(core_hold, Hold::Vouched | Hold::Commissioned) {
        return Err(NetworkRound::CoreNotVouched);
    }
    let partner = partner(situation, core.at, radius, vouches)
        .map_err(NetworkRound::Refused)?
        .ok_or(NetworkRound::NoPartner)?;
    let list = core_list(wire, reads, &core.id).map_err(NetworkRound::Refused)?;
    if !list.building {
        return Err(NetworkRound::CoreNotBuilding);
    }
    let cabled = list.cables(&partner.0);
    let mut core_rows = Vec::new();
    if core_hold == Hold::Vouched {
        core_rows.push(press("COMMISSION"));
    }
    if !cabled {
        core_rows.push(cable_row(&core.id, &partner.0));
    }
    let mut partner_rows = Vec::new();
    // A ward has Vouched in force through its guarantor and no hand vouch
    // on its record, so a commission there needs the vouch first, as an
    // entered Stake's does (`holdfast.md`, section 7, "The price").
    if matches!(partner.1, Hold::Entered | Hold::Ward) {
        partner_rows.push(press("VOUCH"));
    }
    if partner.1 != Hold::Commissioned {
        partner_rows.push(press("COMMISSION"));
    }
    let mut steps = Vec::new();
    if !core_rows.is_empty() {
        steps.push(visit(COMMISSION_CORE, &core.id, core_rows));
    }
    if !partner_rows.is_empty() {
        steps.push(visit(COMMISSION_STAKE, &partner.0, partner_rows));
    }
    if steps.is_empty() {
        return Err(NetworkRound::Joined { partner: partner.0 });
    }
    Ok(Network {
        partner: partner.0,
        steps,
    })
}

/// The partner (module docs), its `b_NN` and its holdfast; `None` when no
/// Stake qualifies. A radius or a distance that does not fit the arithmetic
/// is no place the gateway could have named: the answer is refused as
/// malformed.
fn partner(
    situation: &Situation,
    core: [i32; 3],
    radius: i64,
    vouches: bool,
) -> Result<Option<(String, Hold)>, Refused> {
    let reach = radius
        .checked_mul(radius)
        .ok_or_else(|| malformed("list_beacons", "a sphere too wide to square"))?;
    let mut best: Option<(i64, String, Hold)> = None;
    for beacon in situation.own_beacons().filter(|beacon| !beacon.core) {
        let Some(hold) = situation.hold(&beacon.id) else {
            continue;
        };
        let may = match hold {
            Hold::Vouched | Hold::Commissioned => true,
            Hold::Entered | Hold::Ward => vouches,
            Hold::NotEntered => false,
        };
        if !may {
            continue;
        }
        let distance = columns_apart(beacon.at, core)
            .ok_or_else(|| malformed("list_beacons", "a Stake too far to measure"))?;
        if distance == 0 || distance > reach {
            continue;
        }
        let nearer = match &best {
            None => true,
            Some((best_distance, best_id, _)) => {
                (distance, beacon.id.len(), &beacon.id) < (*best_distance, best_id.len(), best_id)
            }
        };
        if nearer {
            best = Some((distance, beacon.id.clone(), hold));
        }
    }
    Ok(best.map(|(_, id, hold)| (id, hold)))
}

/// What became of a round's cables from the core to the Stakes beside it
/// (module docs, "The Stakes beside the core").
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum JoinRound {
    /// None was asked for: the seat is shown no core, no complete view or no
    /// sphere of its core.
    NotWanted,
    /// The core carries no Build mandate, so it lays no cable.
    CoreNotBuilding,
    /// Every Stake beside the core is cabled from it already, or none stands
    /// there: nothing is left to write.
    Joined,
    /// The plan with the rows qualified and the seal refused it at a door
    /// after the verifier: the plan without them was offered instead.
    NotSealed,
    /// The plan with the rows did not qualify: the plan without them was
    /// offered instead.
    Withdrawn {
        /// The Stakes the rows would have cabled, by `b_NN`.
        stakes: Vec<String>,
    },
    /// Sealed with the rows.
    Written {
        /// The Stakes cabled, by `b_NN`.
        stakes: Vec<String>,
    },
    /// The gateway refused the core's `get_beacon`, or answered it, or its
    /// list of the seat's Stakes, malformed: the plan without the rows was
    /// offered.
    Refused(Refused),
}

/// The round's cables from the core, composed before they are checked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Joins {
    /// The Stakes the step cables, by `b_NN`, lowest first.
    pub(crate) stakes: Vec<String>,
    /// The step at the core, one `cable` row a Stake.
    pub(crate) step: Json,
}

/// The step that cables the core to every Stake of the seat's own beside it
/// that its Build list holds no cable to (module docs), but the round's
/// network's partner, whose cable the network's own step writes (a round
/// with no network has no partner); or why there is none.
pub(crate) fn joins(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    reads: &mut crate::reads::Reads,
    network: Result<&Network, &NetworkRound>,
) -> Result<Joins, JoinRound> {
    if !situation.view_complete() {
        return Err(JoinRound::NotWanted);
    }
    let core = situation.core().ok_or(JoinRound::NotWanted)?;
    let radius = core.sphere_radius_voxels.ok_or(JoinRound::NotWanted)?;
    let reach = radius.checked_mul(radius).ok_or_else(|| {
        JoinRound::Refused(malformed("list_beacons", "a sphere too wide to square"))
    })?;
    let list = core_list(wire, reads, &core.id).map_err(JoinRound::Refused)?;
    if !list.building {
        return Err(JoinRound::CoreNotBuilding);
    }
    let mut stakes: Vec<&str> = Vec::new();
    for beacon in situation.own_beacons().filter(|beacon| !beacon.core) {
        let partner = matches!(network, Ok(network) if network.partner == beacon.id);
        if partner || list.cables(&beacon.id) {
            continue;
        }
        // A distance that does not fit the arithmetic is no place the
        // gateway could have named, as the partner's is not.
        let distance = columns_apart(beacon.at, core.at).ok_or_else(|| {
            JoinRound::Refused(malformed("list_beacons", "a Stake too far to measure"))
        })?;
        // A Stake of the core's column is not cabled: a cable joins two
        // different columns' Stakes.
        if distance == 0 || distance > reach {
            continue;
        }
        stakes.push(&beacon.id);
    }
    if stakes.is_empty() {
        return Err(JoinRound::Joined);
    }
    // Lowest first: a shorter handle is a lower one, and handles of one
    // length order as their text.
    stakes.sort_unstable_by(|a, b| (a.len(), *a).cmp(&(b.len(), *b)));
    let rows = stakes
        .iter()
        .map(|stake| cable_row(&core.id, stake))
        .collect();
    Ok(Joins {
        step: visit(CABLE_CORE, &core.id, rows),
        stakes: stakes.into_iter().map(String::from).collect(),
    })
}

/// The squared distance between two places by columns, `None` when it does
/// not fit.
fn columns_apart(a: [i32; 3], b: [i32; 3]) -> Option<i64> {
    let dx = i64::from(a[0]).checked_sub(i64::from(b[0]))?;
    let dy = i64::from(a[1]).checked_sub(i64::from(b[1]))?;
    dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)
}

/// The round's sentence for its cables from the core, for Easy's memo: empty
/// unless the rows were sealed.
#[must_use]
pub(crate) fn joins_why(round: &JoinRound) -> Option<String> {
    match round {
        JoinRound::Written { stakes } => Some(format!(
            "It lays cable from its core to {}, so what {} learns reaches it.",
            stakes.join(", "),
            if stakes.len() == 1 {
                "that Stake"
            } else {
                "those Stakes"
            }
        )),
        _ => None,
    }
}

/// What the core's `get_beacon` says of the network.
#[derive(Clone, PartialEq, Eq, Debug)]
struct CoreList {
    /// The core carries the Build mandate.
    building: bool,
    /// The far end of every `cable` target on its Build list, by `b_NN`.
    cabled: Vec<String>,
}

impl CoreList {
    /// Whether its Build list holds a `cable` target to `stake`.
    fn cables(&self, stake: &str) -> bool {
        self.cabled.iter().any(|far| far == stake)
    }
}

/// The core's mandate, and the far ends of the `cable` targets its Build
/// list holds.
///
/// # Errors
///
/// The refusal of `get_beacon`, and `MALFORMED` for a mandate the schema does
/// not name or a target that does not read.
fn core_list(
    wire: &mut Wire<'_, '_>,
    reads: &mut crate::reads::Reads,
    core: &str,
) -> Result<CoreList, Refused> {
    const MANDATE: &str = "gp.v1.BeaconFilter.MandateKind";
    let misread = |misread: Misread| misread.refused("get_beacon");
    let answer = reads.beacon(wire, core)?;
    // Left out for a beacon with no mandate, as proto3 leaves out a default.
    let building = match answer.get("mandate") {
        None => false,
        Some(value) => {
            let name = Wire::enum_name(MANDATE, Some(value)).ok_or_else(|| {
                malformed(
                    "get_beacon",
                    "a mandate that is no mandate the schema names",
                )
            })?;
            name == "BUILD"
        }
    };
    let mut cabled = Vec::new();
    for target in array_of(&answer, "build_targets").map_err(misread)? {
        if text_of(target, "blueprint_id").map_err(misread)? != CABLE_BLUEPRINT {
            continue;
        }
        let far = target
            .get("cable_to")
            .ok_or_else(|| malformed("get_beacon", "a cable target with no far end"))?;
        cabled.push(String::from(text_of(far, "beacon_id").map_err(misread)?));
    }
    Ok(CoreList { building, cabled })
}

/// A press row of `kind`.
pub(crate) fn press(kind: &str) -> Json {
    object(vec![("press", object(vec![("kind", string(kind))]))])
}

/// The row that writes a `cable` Build target from `core` to `partner`.
fn cable_row(core: &str, partner: &str) -> Json {
    object(vec![(
        "add_build_target",
        object(vec![(
            "target",
            object(vec![
                ("blueprint_id", string(CABLE_BLUEPRINT)),
                (
                    "anchor",
                    object(vec![(
                        "beacon_anchor",
                        object(vec![("beacon_id", string(core))]),
                    )]),
                ),
                ("cable_to", object(vec![("beacon_id", string(partner))])),
            ]),
        )]),
    )])
}

/// A step labelled `label` that visits `beacon` and writes `rows`, skipped
/// rather than retried if it fails.
pub(crate) fn visit(label: &str, beacon: &str, rows: Vec<Json>) -> Json {
    object(vec![
        ("label", string(label)),
        (
            "interface",
            object(vec![
                ("beacon", object(vec![("beacon_id", string(beacon))])),
                ("rows", Json::Array(rows)),
            ]),
        ),
        ("on_fail", object(vec![("action", string("SKIP"))])),
    ])
}

/// The round's sentence for its network, for Easy's memo: empty unless the
/// rows were sealed.
#[must_use]
pub(crate) fn network_why(round: &NetworkRound) -> Option<String> {
    match round {
        NetworkRound::Written { partner } => Some(format!(
            "It puts its core and {partner} on the roll and lays cable between them."
        )),
        _ => None,
    }
}
