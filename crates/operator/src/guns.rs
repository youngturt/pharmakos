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
//! # Over its own traffic (M3's `site`)
//!
//! Easy's traffic rule ([`crate::site`]): a kind whose rote at the grade may
//! fire on the seat's own units (the vocabulary's `spares`, its basic rote's
//! included) and one of whose guns at the core holds a way of the seat's own
//! in its danger area is stood down instead, by its `<machine>.stand_down`
//! rote, and the step then goes first in the route ([`Guns::first`]). Each
//! kind left on a rote that may fire is kept with the guns it covers
//! ([`Guns::firing`]), so the Ledger's warning on one of them stands it down
//! at a second seal ([`Guns::stood_down_too`]).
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

use crate::sentry::Walked;
use crate::situation::{GunArea, Hold, Situation};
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
        /// The kinds it stood down over the seat's own traffic, by machine,
        /// each with why, in row order (M3's `site`).
        stood_down: Vec<StoodDown>,
        /// What the Ledger's arc warnings on the seal made of the guns it
        /// left on a rote that may fire (M3's `site`).
        last_word: LastWord,
    },
    /// The gateway refused a call composing or offering the step, or
    /// answered one malformed: the plan without it was offered instead.
    Refused(Refused),
}

/// A kind of gun the round's step stood down over the seat's own traffic
/// (M3's `site`; [`crate::site`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StoodDown {
    /// The machine, `autocannon`, `mortar` or `core`.
    pub machine: String,
    /// Why.
    pub why: OverTraffic,
}

/// Why a kind of gun was read as over the seat's own traffic.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OverTraffic {
    /// A way of the seat's own runs inside one of its guns' danger area.
    Walked,
    /// The view told no danger area on one of its guns, so Easy cannot say
    /// that none does.
    Untold,
    /// The seal of the round's last steps carried the Ledger's arc warning
    /// on one of its guns, which Easy's own rule read clear.
    Warned(String),
}

/// What the Ledger's arc warnings on the seal of the round's last steps made
/// of the guns the step left on a rote that may fire on the seat's own units
/// (M3's `site`; [`crate::site`], "The Ledger has the last word").
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LastWord {
    /// The step left no gun on such a rote, or the seal's report warns on
    /// none of them.
    Clear,
    /// It warned on one, and a second seal stood its kind down: the warning
    /// is in [`GunsRound::Written`]'s `stood_down`.
    Resealed,
    /// It warned on one whose kind the library lists no stand-down rote
    /// for, so it was left as sealed.
    NoStandDown,
    /// It warned on one, and the plan with the kind stood down did not
    /// qualify: the first seal stands.
    Withdrawn,
    /// It warned on one, and the seal refused the plan with the kind stood
    /// down at a door after the verifier: the first seal stands.
    NotSealed,
    /// It warned on one, and the gateway refused a call of the second seal,
    /// or answered one malformed: the first seal stands.
    Refused(Box<Refused>),
    /// The seal's report did not read, so what it warns on is not known:
    /// `MALFORMED`, and the first seal stands.
    Unread(Box<Refused>),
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
    /// The kinds it stands down, in row order.
    pub(crate) stood_down: Vec<StoodDown>,
    /// Whether the step goes first in the route: it stands a kind down, so
    /// the gun holds its fire from the commander's first visit.
    pub(crate) first: bool,
    /// Each kind left on a rote that may fire on the seat's own units, with
    /// the guns of it at the core and the row that would stand it down.
    pub(crate) firing: Vec<Firing>,
    /// The step's rows, each with the kind it arms (`None` for the vouch).
    rows: Vec<(Option<Gun>, Json)>,
    /// The core's `b_NN`.
    core: String,
}

/// A kind of gun the step leaves on a rote that may fire on the seat's own
/// units, since none of its guns at the core holds a way in its danger area.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Firing {
    /// The kind.
    gun: Gun,
    /// Where each of its guns at the core stands.
    at: Vec<[i32; 3]>,
    /// The stand-down rote's id and install row, when the library lists it.
    down: Option<(String, Json)>,
}

impl Guns {
    /// Where each gun the step leaves on a rote that may fire stands.
    pub(crate) fn firing_at(&self) -> Vec<[i32; 3]> {
        self.firing
            .iter()
            .flat_map(|firing| firing.at.iter().copied())
            .collect()
    }

    /// The step again with each kind of [`Guns::firing`] that stands at a
    /// voxel of `warned` stood down instead, each said with the warning's
    /// code: the step and what it stands down, first in the route; `None`
    /// when no such kind can be stood down (none is warned, or the library
    /// lists no stand-down rote for it).
    pub(crate) fn stood_down_too(&self, warned: &[([i32; 3], String)]) -> Option<Guns> {
        let mut again = self.clone();
        let mut changed = false;
        for firing in &self.firing {
            let Some(code) = warned
                .iter()
                .find(|(at, _)| firing.at.contains(at))
                .map(|(_, code)| code)
            else {
                continue;
            };
            let Some((id, row)) = &firing.down else {
                continue;
            };
            let swapped = (Some(firing.gun), row.clone());
            if let Some(at) = again
                .rows
                .iter()
                .position(|(gun, _)| *gun == Some(firing.gun))
            {
                let named = at_rote(&again.rows, at);
                if let (Some(slot), Some(name)) =
                    (again.rows.get_mut(at), again.rotes.get_mut(named))
                {
                    *slot = swapped;
                    id.clone_into(name);
                }
            } else {
                again.rows.push(swapped);
                again.rotes.push(id.clone());
            }
            again.stood_down.push(StoodDown {
                machine: firing.gun.machine().to_owned(),
                why: OverTraffic::Warned(code.clone()),
            });
            again.firing.retain(|kept| kept.gun != firing.gun);
            changed = true;
        }
        if !changed {
            return None;
        }
        again.first = true;
        again.step = crate::sentry::at_core(
            ARM_GUNS,
            &again.core,
            again.rows.iter().map(|(_, row)| row.clone()).collect(),
        );
        Some(again)
    }
}

/// The index in [`Guns::rotes`] of the rote the row at `row` installs: the
/// rows less the vouch, which installs none.
fn at_rote(rows: &[(Option<Gun>, Json)], row: usize) -> usize {
    rows.iter()
        .take(row)
        .filter(|(gun, _)| gun.is_some())
        .count()
}

/// The round's step arming the guns at the core, or why there is none.
/// `listed` is the doctrine's card, a kind of gun with its rote at each
/// grade; `vouches` whether a true card of the doctrine vouches for the core.
/// Each gun the card would arm and the step leaves out is pushed to
/// `unarmed`, with its reason.
pub(crate) fn guns(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    (vouches, listed, sites): (bool, &[crate::doctrine::Armed], &[[i32; 2]]),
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
    // The rote each listed kind runs at the grade, its basic one included:
    // a basic rote may fire on the seat's own units, and the traffic rule
    // reads it (M3's `site`).
    let wanted: Vec<(Gun, &str)> = listed
        .iter()
        .filter_map(|(gun, rotes)| {
            pharmakos_proto::doctrine::rote_at(rotes, grade).map(|rote| (*gun, rote))
        })
        .collect();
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
    let ways =
        crate::sentry::ways(situation, sites).ok_or_else(|| GunsRound::Refused(arithmetic()))?;
    let mut arming = Arming::default();
    if vouch {
        arming.rows.push((
            None,
            object(vec![("press", object(vec![("kind", string("VOUCH"))]))]),
        ));
    }
    for (gun, rote) in armed {
        let areas = areas_of(situation, gun, core.at);
        arming.arm((wire, reads), (gun, rote, grade), (&areas, &ways), unarmed)?;
    }
    let Arming {
        rows,
        rotes,
        stood_down,
        firing,
    } = arming;
    if rotes.is_empty() {
        return Err(if unarmed.is_empty() {
            GunsRound::Basic
        } else {
            GunsRound::NoneArmed
        });
    }
    let step = crate::sentry::at_core(
        ARM_GUNS,
        &core.id,
        rows.iter().map(|(_, row)| row.clone()).collect(),
    );
    Ok(Guns {
        step,
        rotes,
        vouched: vouch,
        first: !stood_down.is_empty(),
        stood_down,
        firing,
        rows,
        core: core.id.clone(),
    })
}

/// What the core's visit is building as each listed kind is read: its
/// install rows (with the vouch's), the rotes they install, the kinds stood
/// down and the kinds left firing on the seat's own.
#[derive(Default)]
struct Arming {
    rows: Vec<(Option<Gun>, Json)>,
    rotes: Vec<String>,
    stood_down: Vec<StoodDown>,
    firing: Vec<Firing>,
}

impl Arming {
    /// Reads one kind's rote at `grade` and adds its row: its stand-down's
    /// when a rote that may fire on the seat's own has a gun of the kind
    /// over a way (`areas` over `ways`), and none when the kind is left on
    /// its basic rote. A rote the library does not list is pushed to
    /// `unarmed`.
    ///
    /// # Errors
    ///
    /// The gateway's refusal of a read, or `MALFORMED` for a distance past
    /// the arithmetic.
    fn arm(
        &mut self,
        (wire, reads): (&mut Wire<'_, '_>, &mut crate::reads::Reads),
        (gun, rote, grade): (Gun, &str, Grade),
        (areas, ways): (&[GunArea], &[Walked]),
        unarmed: &mut Vec<Unarmed>,
    ) -> Result<(), GunsRound> {
        let spares = reads
            .spares(wire, rote, gun.machine())
            .map_err(GunsRound::Refused)?;
        let Some(spares) = spares else {
            unarmed.push(Unarmed::Missing(rote.to_owned()));
            return Ok(());
        };
        let may_fire = !spares.contains(&grade);
        let over = if may_fire {
            over_traffic(areas, ways).map_err(GunsRound::Refused)?
        } else {
            None
        };
        let down = stand_down(gun);
        let stands_down = over.is_some();
        let chosen = if let Some(why) = over {
            self.stood_down.push(StoodDown {
                machine: gun.machine().to_owned(),
                why,
            });
            down
        } else {
            if may_fire {
                let row = reads
                    .rote_row(wire, down, gun.machine())
                    .map_err(GunsRound::Refused)?;
                self.firing.push(Firing {
                    gun,
                    at: areas.iter().map(|area| area.at).collect(),
                    down: row.map(|row| (down.to_owned(), row)),
                });
            }
            rote
        };
        // A kind left on its basic rote, which it runs until another is
        // installed, costs no row.
        if !stands_down && chosen == gun.basic() {
            return Ok(());
        }
        if let Some(row) = reads
            .rote_row(wire, chosen, gun.machine())
            .map_err(GunsRound::Refused)?
        {
            self.rows.push((Some(gun), row));
            self.rotes.push(chosen.to_owned());
        } else {
            self.stood_down.retain(|kind| kind.machine != gun.machine());
            unarmed.push(Unarmed::Missing(chosen.to_owned()));
        }
        Ok(())
    }
}

/// The id of the rote that stands a kind of gun down (decisions-log items
/// 290 (3) and 306 (2)): it holds its fire, and the seat's own with it.
const fn stand_down(gun: Gun) -> &'static str {
    match gun {
        Gun::Core => "core.stand_down",
        Gun::Autocannon => "autocannon.stand_down",
        Gun::Mortar => "mortar.stand_down",
    }
}

/// The guns of a kind at the core, each with its danger area as the view
/// tells it: the core's own gun at the core's voxel (with no reach when the
/// view tells none), and every autocannon or mortar of the seat's the view
/// shows, since the core's list raises them.
fn areas_of(situation: &Situation, gun: Gun, core: [i32; 3]) -> Vec<GunArea> {
    let mut areas: Vec<GunArea> = situation
        .gun_areas()
        .iter()
        .filter(|area| area.machine == gun.machine())
        .copied()
        .collect();
    if gun == Gun::Core {
        areas.retain(|area| area.at == core);
        if areas.is_empty() {
            areas.push(GunArea {
                machine: "core",
                at: core,
                reach: None,
                blast: 0,
            });
        }
    }
    areas
}

/// Why the guns in `areas` are over the seat's own traffic, or `None` when
/// none of them holds a column of `ways` in its danger area, the way to its
/// own column apart ([`crate::site`]).
///
/// # Errors
///
/// `MALFORMED` when a distance does not fit the arithmetic, which no map
/// holds.
fn over_traffic(areas: &[GunArea], ways: &[Walked]) -> Result<Option<OverTraffic>, Refused> {
    for area in areas {
        let Some(radius) = area.radius() else {
            return Ok(Some(OverTraffic::Untold));
        };
        let [x, y, _] = area.at;
        let traffic = ways
            .iter()
            .filter(|way| way.columns().last() != Some(&[x, y]));
        if crate::site::over_traffic([x, y], radius, traffic).ok_or_else(arithmetic)? {
            return Ok(Some(OverTraffic::Walked));
        }
    }
    Ok(None)
}

/// The refusal for a distance past the arithmetic, which no map holds.
fn arithmetic() -> Refused {
    crate::wire::malformed("get_view", "a gun's distance from a way does not fit")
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
        GunsRound::Written {
            rotes, stood_down, ..
        } => {
            let armed = format!("It arms the guns at its core with {}.", rotes.join(" and "));
            if stood_down.is_empty() {
                return Some(armed);
            }
            let kinds: Vec<&str> = stood_down
                .iter()
                .map(|kind| kind.machine.as_str())
                .collect();
            Some(format!(
                "{armed} It stands down its {} there, which may fire on its own units where they walk.",
                kinds.join(" and ")
            ))
        }
        _ => None,
    }
}
