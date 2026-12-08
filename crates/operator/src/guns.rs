// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The guns Easy arms at its core (M3's `gun3`; S4's plan, section 8.5;
//! decisions-log item 306): a doctrine's `arm_guns` card names, for each kind
//! of gun with no arc (the core's own gun, the autocannon and the mortar), the
//! rote it runs at each grade of holdfast, read as the Sentry's are
//! ([`pharmakos_proto::doctrine::rote_at`]: the highest grade listed at or
//! below the grade in force).
//!
//! # Which guns
//!
//! A gun runs the rote installed at its home: the beacon whose Build target
//! raised it, and a core's own beacon for the core's gun (the sim's
//! `combat::Mount`). So the core's visit installs for the core's gun, which
//! stands from the match's first tick, and for each autocannon or mortar the
//! core's own Build list raises: a kind the card lists is armed only when the
//! seat's complete view shows it a structure of that kind and the core's list
//! (`get_beacon`, asked only then) holds a target of its blueprint, and the
//! core's gun always. A kind with nothing to arm costs no row.
//!
//! Each gun is armed or left out on its own: a rote the library does not
//! list leaves out the gun it was named for, and a core's list that cannot
//! be read leaves out the guns it raises, while the rest are armed; each
//! left out is told with its reason ([`Unarmed`]). A refused read of the
//! library's rotes, which every gun's row needs, arms none.
//!
//! # What it writes
//!
//! One step at the core, appended to the route's end after every goal and
//! the Sentry, so it never displaces one, ahead of the network's steps, and
//! skipped rather than retried if it fails. For each gun
//! armed, the library's rote for the grade (read from `get_vocabulary`'s
//! rotes, the file a player opens), unless that rote is the kind's basic one,
//! which every such gun runs until another is installed: the core's gun's is
//! `core.basic`, which holds its fire (the owner's answer, item 303), so a
//! doctrine that lists it first leaves the core's gun stood down until the
//! core may be vouched. No read tells a seat which rote a Stake runs, so the
//! step is written each round it has a rote to install, as the Sentry's is.
//!
//! When the doctrine vouches and the Ledger has entered the core but no hand
//! has vouched it, the step starts with the vouch by hand, as the Sentry's
//! does: the Sentry's step may be withdrawn, unfunded or skipped, and the
//! guns must not wait a round on it. A second vouch at a Stake the route has
//! vouched already commits and changes nothing (the sim's `commit_press`, the
//! verifier's `E0517`), so the two never disagree.
//!
//! The step rides with the network's in one patch and one offer to the seal,
//! which verifies at FULL depth as `verify_plan` does; a plan they stop
//! qualifying, or that the seal turns down, is offered without them
//! ([`GunsRound::Withdrawn`], [`GunsRound::NotSealed`]), so they never cost
//! the round its own plan and cost Easy's call budget nothing of their own
//! (`crate::easy`'s `NETWORK_CALLS`). The core's list and the library's
//! rotes are the round's shared reads ([`crate::reads`]).

use pharmakos_proto::doctrine::{Grade, Gun};
use pharmakos_proto::json::Json;

use crate::situation::{Hold, Situation};
use crate::wire::{Misread, Refused, Wire, array_of, object, string, text_of};

/// The label of the step that arms the guns at the core.
pub(crate) const ARM_GUNS: &str = "arm_guns";

/// What became of a round's guns.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum GunsRound {
    /// None was asked for: the doctrine has no true `arm_guns` card, or the
    /// seat is shown no core or no complete view, or the view does not tell
    /// the core's holdfast.
    NotWanted,
    /// Every gun the card arms runs its kind's basic rote at the grade in
    /// force, or the card lists no rote at that grade, or no gun of a kind
    /// it would arm stands raised by the core's list: nothing to install.
    Basic,
    /// Every gun the card would arm was left out, each for the reason the
    /// round's [`crate::easy::Played::unarmed`] gives: no step was written.
    NoneArmed,
    /// The plan with the step, and the network's steps if any, did not
    /// qualify: the plan without them was offered instead.
    Withdrawn,
    /// The plan with the step qualified, and the seal refused it at a door
    /// after the verifier: the plan without it was offered instead.
    NotSealed,
    /// The step was sealed, installing these rotes in this order.
    Written {
        /// The rotes installed, by id.
        rotes: Vec<String>,
        /// Whether the step vouched for the core by hand first.
        vouched: bool,
    },
    /// The gateway refused a call composing or offering the step, or
    /// answered one malformed: the plan without it was offered instead.
    Refused(Refused),
}

/// A gun the card would arm that the round's step left out, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unarmed {
    /// The library lists no rote of this id, which the card names for the
    /// gun at the grade in force.
    Missing(String),
    /// The core's Build list could not be read: the gateway's refusal of
    /// `get_beacon`, or `MALFORMED` for a list that did not read. The guns
    /// its targets raise were left out; the core's own gun was not.
    ListUnread(Refused),
}

/// The step composed for this round, before it is checked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Guns {
    /// The step at the core.
    pub(crate) step: Json,
    /// The rotes it installs, by id, in row order.
    pub(crate) rotes: Vec<String>,
    /// Whether it vouches for the core by hand first.
    pub(crate) vouched: bool,
}

/// The round's step arming the guns at the core, or why there is none.
/// `listed` is the doctrine's card, a kind of gun with its rote at each
/// grade; `vouches` whether a true card of the doctrine vouches for the core.
/// Each gun the card would arm and the step leaves out is pushed to
/// `unarmed`, with its reason.
pub(crate) fn guns(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    (vouches, listed): (bool, &[crate::doctrine::Armed]),
    (reads, unarmed): (&mut crate::reads::Reads, &mut Vec<Unarmed>),
) -> Result<Guns, GunsRound> {
    let core = situation.core().ok_or(GunsRound::NotWanted)?;
    if !situation.view_complete() {
        return Err(GunsRound::NotWanted);
    }
    let (grade, vouch) = match situation.core_hold().ok_or(GunsRound::NotWanted)? {
        Hold::Commissioned => (Grade::Commissioned, false),
        Hold::Vouched => (Grade::Vouched, false),
        Hold::Entered if vouches => (Grade::Vouched, true),
        Hold::Entered | Hold::NotEntered => (Grade::Unkeyed, false),
    };
    // The rote each listed kind runs at the grade, less the kind's basic one.
    let wanted: Vec<(Gun, &str)> = listed
        .iter()
        .filter_map(|(gun, rotes)| {
            pharmakos_proto::doctrine::rote_at(rotes, grade)
                .filter(|rote| *rote != gun.basic())
                .map(|rote| (*gun, rote))
        })
        .collect();
    if wanted.is_empty() {
        return Err(GunsRound::Basic);
    }
    // The core's list is asked only when the view shows the seat a gun of
    // a kind the card would arm: a gun no Build target of the seat's raised
    // stands nowhere. Unread, it leaves out the guns it raises, and the
    // core's own gun is armed still.
    let raised = if wanted
        .iter()
        .any(|(gun, _)| *gun != Gun::Core && situation.owns_gun(gun.machine()))
    {
        match raised_at(wire, reads, &core.id) {
            Ok(raised) => raised,
            Err(refused) => {
                unarmed.push(Unarmed::ListUnread(refused));
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    let armed: Vec<(Gun, &str)> = wanted
        .into_iter()
        .filter(|(gun, _)| *gun == Gun::Core || raised.contains(gun))
        .collect();
    if armed.is_empty() {
        return Err(if unarmed.is_empty() {
            GunsRound::Basic
        } else {
            GunsRound::NoneArmed
        });
    }
    let mut rows = Vec::new();
    if vouch {
        rows.push(object(vec![(
            "press",
            object(vec![("kind", string("VOUCH"))]),
        )]));
    }
    let mut rotes = Vec::with_capacity(armed.len());
    for (gun, rote) in armed {
        match reads
            .rote_row(wire, rote, gun.machine())
            .map_err(GunsRound::Refused)?
        {
            Some(row) => {
                rows.push(row);
                rotes.push(rote.to_owned());
            }
            None => unarmed.push(Unarmed::Missing(rote.to_owned())),
        }
    }
    if rotes.is_empty() {
        return Err(GunsRound::NoneArmed);
    }
    Ok(Guns {
        step: crate::sentry::at_core(ARM_GUNS, &core.id, rows),
        rotes,
        vouched: vouch,
    })
}

/// The kinds of gun with no arc whose Build targets the core's own list
/// holds: the guns whose rote the core's visit installs.
///
/// # Errors
///
/// The gateway's refusal of `get_beacon`, or `MALFORMED` for an answer whose
/// list does not read.
fn raised_at(
    wire: &mut Wire<'_, '_>,
    reads: &mut crate::reads::Reads,
    core: &str,
) -> Result<Vec<Gun>, Refused> {
    let misread = |misread: Misread| misread.refused("get_beacon");
    let answer = reads.beacon(wire, core)?;
    let mut raised = Vec::new();
    for target in array_of(&answer, "build_targets").map_err(misread)? {
        let blueprint = text_of(target, "blueprint_id").map_err(misread)?;
        if let Some(gun) = Gun::of_machine(blueprint)
            && !raised.contains(&gun)
        {
            raised.push(gun);
        }
    }
    Ok(raised)
}

/// The round's guns in the "why" line, when the step was written.
pub(crate) fn guns_why(round: &GunsRound) -> Option<String> {
    match round {
        GunsRound::Written { rotes, .. } => Some(format!(
            "It arms the guns at its core with {}.",
            rotes.join(" and ")
        )),
        _ => None,
    }
}
