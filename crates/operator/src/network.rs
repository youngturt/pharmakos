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

use pharmakos_proto::json::Json;

use crate::situation::{Hold, Situation};
use crate::wire::{Misread, Refused, Wire, array_of, malformed, object, string, text_of};

/// The label of the core's network step.
pub(crate) const COMMISSION_CORE: &str = "commission_core";

/// The label of the partner's network step.
pub(crate) const COMMISSION_STAKE: &str = "commission_stake";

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
    let partner = partner(situation, core.at, radius, vouches).ok_or(NetworkRound::NoPartner)?;
    let list = core_list(wire, reads, &core.id, &partner.0).map_err(NetworkRound::Refused)?;
    if !list.building {
        return Err(NetworkRound::CoreNotBuilding);
    }
    let cabled = list.cabled;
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
/// Stake qualifies, or a distance does not fit the arithmetic.
fn partner(
    situation: &Situation,
    core: [i32; 3],
    radius: i64,
    vouches: bool,
) -> Option<(String, Hold)> {
    let reach = radius.checked_mul(radius)?;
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
        let dx = i64::from(beacon.at[0]).checked_sub(i64::from(core[0]))?;
        let dy = i64::from(beacon.at[1]).checked_sub(i64::from(core[1]))?;
        let distance = dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)?;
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
    best.map(|(_, id, hold)| (id, hold))
}

/// What the core's `get_beacon` says of the network.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct CoreList {
    /// The core carries the Build mandate.
    building: bool,
    /// Its Build list holds a `cable` target to the partner.
    cabled: bool,
}

/// The core's mandate, and whether its Build list holds a `cable` target to
/// `partner`.
///
/// # Errors
///
/// The refusal of `get_beacon`, and `MALFORMED` for a mandate the schema does
/// not name or a target that does not read.
fn core_list(
    wire: &mut Wire<'_, '_>,
    reads: &mut crate::reads::Reads,
    core: &str,
    partner: &str,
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
    let mut cabled = false;
    for target in array_of(&answer, "build_targets").map_err(misread)? {
        if text_of(target, "blueprint_id").map_err(misread)? != CABLE_BLUEPRINT {
            continue;
        }
        let far = target
            .get("cable_to")
            .ok_or_else(|| malformed("get_beacon", "a cable target with no far end"))?;
        if text_of(far, "beacon_id").map_err(misread)? == partner {
            cabled = true;
        }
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
