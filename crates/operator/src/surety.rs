// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The underwrite play (M4's `sur3`; S4's plan, section 8.6;
//! `holdfast.md`, section 7): one press at the core that covers its holding.
//! A Keybearer underwrites a Stake its own hand has vouched; every entered
//! Stake of the seat inside that Stake's holding with no hand vouch of its
//! own then has Vouched in force with no walk, for as long as the guarantor
//! stands.
//!
//! # When it is written
//!
//! Only by a doctrine with a true `underwrite` card, and only once the pledge
//! would cover a Stake. Each round, nothing is written unless:
//!
//! - the core's record holds a hand vouch (`Vouched` or `Commissioned`, never
//!   a ward's Vouched, which no hand pressed: the sim fails an underwrite
//!   there, `not_vouched_by_hand`, and the Ledger refuses it, `E0523`). The
//!   vouch is the `vouch` card's, written in the Sentry's visit or the guns'
//!   (decisions-log item 306), so a round that vouches the core pledges the
//!   round after: a pledge in the same Push, behind a vouch a step may skip,
//!   is one the Ledger warns may fail (`W0507`);
//! - the core carries no underwrite yet (the view's `underwritten`);
//! - some entered Stake of the seat's, no hand vouch on its record and no
//!   guarantor covering it, stands inside the core's holding, judged as the
//!   Ledger judges a planned pledge's (`W0509`): the squared distance from
//!   the core, in three dimensions, within the radius the view holds for it.
//!   The network's partner, which the same round vouches for by hand, is not
//!   counted: it is no ward once its vouch commits.
//!
//! The step is one visit to the core, a single `UNDERWRITE` press, appended
//! after the guns' and the network's steps and skipped rather than retried if
//! it fails, so it never displaces a goal; it rides in the same patch and the
//! same offer to the seal, so it costs no call beyond the last steps' patch and seal.
//!
//! Easy's own doctrine plays no `underwrite` card (the lane's decision,
//! which S4's plan leaves to it; the owner can veto): `first.watch` and the
//! ladder's rungs take the play up in `ladder2`, so the goldens Easy's
//! output pins move once.

use pharmakos_proto::json::Json;

use crate::situation::{Hold, Situation};
use crate::wire::Refused;

/// The label of the core's underwrite step.
pub(crate) const UNDERWRITE_CORE: &str = "underwrite_core";

/// What became of a round's underwrite.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SuretyRound {
    /// None was asked for: the doctrine has no true `underwrite` card, or the
    /// seat is shown no complete view, no core or no sphere of its core.
    NotWanted,
    /// The core's record holds no hand vouch, so a pledge there would fail.
    CoreNotVouched,
    /// A place or radius the view told is too far out for its squared
    /// distance to be counted in an `i64`: no answer the gateway gives, so
    /// nothing is written rather than a holding guessed.
    OutOfRange,
    /// The core carries its underwrite already: nothing is left to write.
    Pledged,
    /// No entered Stake of the seat's that the pledge would cover stands
    /// inside the core's holding.
    NoWards,
    /// The plan with the step qualified and the seal refused it at a door
    /// after the verifier: the plan without it was offered instead.
    NotSealed,
    /// The plan with the step did not qualify: the plan without it was
    /// offered instead.
    Withdrawn {
        /// The Stakes it would have covered, by `b_NN`.
        wards: Vec<String>,
    },
    /// Sealed.
    Written {
        /// The Stakes it covers once it commits, by `b_NN`.
        wards: Vec<String>,
    },
    /// The gateway refused a call composing or offering the step, or
    /// answered one malformed: the plan without it was offered instead.
    Refused(Refused),
}

/// The underwrite composed for this round, before it is checked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Surety {
    /// The Stakes it would cover, by `b_NN`, lowest first.
    pub(crate) wards: Vec<String>,
    /// The step: one visit to the core, one press.
    pub(crate) step: Json,
}

/// The round's underwrite step, or why there is none (module docs);
/// `vouched_by_hand` the Stake the round's network vouches for, if any.
pub(crate) fn surety(
    situation: &Situation,
    vouched_by_hand: Option<&str>,
) -> Result<Surety, SuretyRound> {
    if !situation.view_complete() {
        return Err(SuretyRound::NotWanted);
    }
    let core = situation.core().ok_or(SuretyRound::NotWanted)?;
    let radius = core.sphere_radius_voxels.ok_or(SuretyRound::NotWanted)?;
    let hold = situation.hold(&core.id).ok_or(SuretyRound::NotWanted)?;
    if !matches!(hold, Hold::Vouched | Hold::Commissioned) {
        return Err(SuretyRound::CoreNotVouched);
    }
    if situation.underwritten(&core.id) {
        return Err(SuretyRound::Pledged);
    }
    let reach = radius.checked_mul(radius).ok_or(SuretyRound::OutOfRange)?;
    let mut wards: Vec<String> = Vec::new();
    for beacon in situation
        .own_beacons()
        .filter(|beacon| !beacon.core)
        .filter(|beacon| situation.hold(&beacon.id) == Some(Hold::Entered))
        .filter(|beacon| vouched_by_hand != Some(beacon.id.as_str()))
    {
        let distance = squared_distance(core.at, beacon.at).ok_or(SuretyRound::OutOfRange)?;
        if distance <= reach {
            wards.push(beacon.id.clone());
        }
    }
    if wards.is_empty() {
        return Err(SuretyRound::NoWards);
    }
    // A handle is `b_` and a zero-padded number: a shorter one is lower.
    wards.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
    let step = crate::network::visit(
        UNDERWRITE_CORE,
        &core.id,
        vec![crate::network::press("UNDERWRITE")],
    );
    Ok(Surety { wards, step })
}

/// The squared distance between two voxels, in three dimensions, as the
/// Ledger measures a holding; `None` where it does not fit the arithmetic.
fn squared_distance(a: [i32; 3], b: [i32; 3]) -> Option<i64> {
    let mut sum: i64 = 0;
    for (one, other) in a.into_iter().zip(b) {
        let delta = i64::from(one).checked_sub(i64::from(other))?;
        sum = sum.checked_add(delta.checked_mul(delta)?)?;
    }
    Some(sum)
}

/// The round's sentence for its underwrite, for Easy's memo and a draft's
/// part: empty unless the step was sealed.
#[must_use]
pub(crate) fn surety_why(round: &SuretyRound) -> Option<String> {
    match round {
        SuretyRound::Written { wards } => Some(format!(
            "It underwrites its core, so {} {} vouched with no walk while the core stands.",
            wards.join(", "),
            if wards.len() == 1 { "is" } else { "are" }
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_is_the_ledgers_three_dimensions() {
        assert_eq!(squared_distance([0, 0, 0], [3, 4, 12]), Some(169));
        assert_eq!(
            squared_distance([i32::MIN, 0, 0], [i32::MAX, 0, 0]),
            None,
            "past what an i64 holds"
        );
        assert_eq!(squared_distance([1, 1, 1], [1, 1, 1]), Some(0));
    }

    #[test]
    fn only_a_sealed_pledge_is_said() {
        assert_eq!(
            surety_why(&SuretyRound::Written {
                wards: vec!["b_02".to_owned()]
            })
            .as_deref(),
            Some("It underwrites its core, so b_02 is vouched with no walk while the core stands.")
        );
        assert_eq!(
            surety_why(&SuretyRound::Written {
                wards: vec!["b_02".to_owned(), "b_10".to_owned()]
            })
            .as_deref(),
            Some(
                "It underwrites its core, so b_02, b_10 are vouched with no walk while the core \
                 stands."
            )
        );
        assert_eq!(surety_why(&SuretyRound::NoWards), None);
        assert_eq!(
            surety_why(&SuretyRound::Withdrawn {
                wards: vec!["b_02".to_owned()]
            }),
            None
        );
    }
}
