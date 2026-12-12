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
//! core's list (`get_beacon`, asked only when the card lists a kind besides
//! the core's gun) holds a target of its blueprint, and the core's gun
//! always. A gun of a kind stands on its target's column, so the guns of a
//! kind at the core are the guns the view shows on those columns (M3's
//! `site`): a gun of the same kind homed to another beacon runs that
//! beacon's rote, not this one. A kind with nothing to arm costs no row.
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
//! which every such gun runs until another is installed, and the kind can
//! never have been stood down: the core's gun's is `core.basic`, which holds
//! its fire (the owner's answer, item 303), so a doctrine that lists it
//! first leaves the core's gun stood down until the core may be vouched. A
//! machine runs the rote last installed for it at its home (the sim's
//! `rote` module), and no read tells a seat which that is, so a kind whose
//! card lists, at some grade, a rote that may fire on the seat's own at that
//! grade, which Easy may have stood down in an earlier round, has its basic
//! rote written whenever it is the one the card names: a gun stood down over
//! a way returns to its card once the way is clear. The step is written each
//! round it has a rote to install, as the Sentry's is.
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
//! in its danger area, or whose danger area the view does not tell (a gun
//! with no reach told, or a target of the core's list with no gun on its
//! column yet), is stood down instead, by its `<machine>.stand_down` rote,
//! and the step then goes first in the route ([`Guns::first`]). Each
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
        /// The kinds it stood down over the seat's own traffic, each with
        /// why, in row order (M3's `site`).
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
    /// The kind.
    pub gun: Gun,
    /// Why.
    pub why: OverTraffic,
}

/// Why a kind of gun was read as over the seat's own traffic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverTraffic {
    /// A way of the seat's own runs inside one of its guns' danger area.
    Walked,
    /// The view tells no danger area for one of its guns at the core: it
    /// tells no reach on one, or a target of the core's list has no gun of
    /// the kind on its column yet. Easy cannot say that none is over a way.
    Untold,
    /// The seal of the round's last steps carried the Ledger's arc warning
    /// on one of its guns, which Easy's own rule read clear.
    Warned(Warning),
}

/// A Ledger arc warning Easy read on a gun it left on a rote that may fire
/// on the seat's own units (M3's `site`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Warning {
    /// Its code, one of the Ledger's arc warnings.
    pub code: &'static str,
    /// Whether the report named the gun by its voxel; `false` when the
    /// report only counted warnings of the code past its cap (its typed
    /// `left_out` field), so every gun left firing was taken as warned.
    pub named: bool,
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
    /// is in [`GunsRound::Written`]'s `stood_down`. Each warned kind the
    /// library lists no stand-down rote for was left as sealed.
    Resealed {
        /// The warned kinds left as sealed, with no stand-down rote listed.
        no_stand_down: Vec<Gun>,
    },
    /// It warned only on kinds the library lists no stand-down rote for, so
    /// they were left as sealed.
    NoStandDown(Vec<Gun>),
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
    /// The kind may fire on the seat's own units over its traffic, and the
    /// library lists no rote that stands it down: its guns keep the rote
    /// they ran (M3's `site`).
    NoStandDown(Gun),
    /// The core's Build list could not be read: the gateway's refusal of
    /// `get_beacon`, or `MALFORMED` for a list that did not read. The guns
    /// its targets raise were left out; the core's own gun was not.
    ListUnread(Refused),
    /// Every rote the card lists for the kind at or below the grade in force
    /// names an alg the seat does not hold yet (M5's `study3`): its guns
    /// keep the rote they run.
    Locked(Gun),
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
    /// voxel of `warned` stood down instead, each said with its warning:
    /// the step and what it stands down, first in the route, or `None` when
    /// no warned kind can be stood down; and the warned kinds the library
    /// lists no stand-down rote for, which are left as they were sealed.
    pub(crate) fn stood_down_too(
        &self,
        warned: &[([i32; 3], Warning)],
    ) -> (Option<Guns>, Vec<Gun>) {
        let mut again = self.clone();
        let mut changed = false;
        let mut no_stand_down = Vec::new();
        for firing in &self.firing {
            let Some(warning) = warned
                .iter()
                .find(|(at, _)| firing.at.contains(at))
                .map(|(_, warning)| *warning)
            else {
                continue;
            };
            let Some((id, row)) = &firing.down else {
                no_stand_down.push(firing.gun);
                continue;
            };
            again.install((firing.gun, id), row);
            again.stood_down.push(StoodDown {
                gun: firing.gun,
                why: OverTraffic::Warned(warning),
            });
            again.firing.retain(|kept| kept.gun != firing.gun);
            changed = true;
        }
        if !changed {
            return (None, no_stand_down);
        }
        again.first = true;
        again.step = crate::sentry::at_core(
            ARM_GUNS,
            &again.core,
            again.rows.iter().map(|(_, row)| row.clone()).collect(),
        );
        (Some(again), no_stand_down)
    }

    /// Installs rote `id` for `gun` by `row`: in place of the kind's row
    /// when the step has one, and after the rest when it has none. The
    /// rotes stand one to each row but the vouch's, so the kind's row and
    /// its rote are found together.
    fn install(&mut self, (gun, id): (Gun, &str), row: &Json) {
        let found = self
            .rows
            .iter_mut()
            .filter(|(kind, _)| kind.is_some())
            .zip(self.rotes.iter_mut())
            .find(|((kind, _), _)| *kind == Some(gun));
        if let Some(((_, slot), name)) = found {
            row.clone_into(slot);
            id.clone_into(name);
            return;
        }
        self.rows.push((Some(gun), row.clone()));
        self.rotes.push(id.to_owned());
    }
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
        // A ward's Vouched rests on its guarantors (as the Sentry's).
        Hold::Entered | Hold::Ward if vouches => (Grade::Vouched, true),
        Hold::Vouched | Hold::Ward => (Grade::Vouched, false),
        Hold::Entered | Hold::NotEntered => (Grade::Unkeyed, false),
    };
    // Each listed kind with a rote at the grade, its basic one included: a
    // basic rote may fire on the seat's own units, and the traffic rule
    // reads it (M3's `site`).
    let wanted: Vec<&crate::doctrine::Armed> = listed
        .iter()
        .filter(|(_, card)| pharmakos_proto::doctrine::rote_at(card, grade, |_| true).is_some())
        .collect();
    // The core's list is asked only when the card would arm a kind besides
    // the core's gun: the guns of those kinds at the core are the ones its
    // targets raise, risen or not. Unread, it leaves out the guns it raises,
    // and the core's own gun is armed still.
    let raised = if wanted.iter().any(|(gun, _)| *gun != Gun::Core) {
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
    let wanted: Vec<&crate::doctrine::Armed> = wanted
        .into_iter()
        .filter(|(gun, _)| *gun == Gun::Core || raised.iter().any(|target| target.gun == *gun))
        .collect();
    // The rote each kind runs at the grade: a rote that names an alg the
    // seat does not hold yet is passed over (M5's `study3`), so the
    // library's locks are read once some kind is to be armed.
    let locked = if wanted.is_empty() {
        Vec::new()
    } else {
        reads.locked(wire).map_err(GunsRound::Refused)?
    };
    let may = |rote: &str| !locked.iter().any(|held| held == rote);
    let mut armed: Vec<Kind<'_>> = Vec::new();
    for (gun, card) in wanted {
        match pharmakos_proto::doctrine::rote_at(card, grade, may) {
            Some(rote) => armed.push(Kind {
                gun: *gun,
                rote,
                card,
                grade,
            }),
            // A kind the card lists nothing for at the grade stands as it
            // is; one whose every rote there is locked is said.
            None if pharmakos_proto::doctrine::rote_at(card, grade, |_| true).is_some() => {
                unarmed.push(Unarmed::Locked(*gun));
            }
            None => {}
        }
    }
    let ways =
        crate::sentry::ways(situation, sites).ok_or_else(|| GunsRound::Refused(arithmetic()))?;
    let mut arming = Arming::default();
    if vouch {
        arming.rows.push((
            None,
            object(vec![("press", object(vec![("kind", string("VOUCH"))]))]),
        ));
    }
    for kind in armed {
        let areas = areas_of(situation, kind.gun, core.at, &raised);
        arming.arm((wire, reads), kind, (areas.as_deref(), &ways), unarmed)?;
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

/// One kind the card arms at the core: the kind, its rote at the grade in
/// force, the card's rote at each grade it lists, and that grade.
#[derive(Clone, Copy)]
struct Kind<'a> {
    gun: Gun,
    rote: &'a str,
    card: &'a [(Grade, String)],
    grade: Grade,
}

impl Arming {
    /// Reads one kind's rote at the grade and adds its row: its
    /// stand-down's when a rote that may fire on the seat's own has a gun of
    /// the kind over a way (`areas` over `ways`; `areas` is `None` when a
    /// gun of the kind the core's list raises stands nowhere the view
    /// shows), and none when the kind is left on its basic rote and can
    /// never have been stood down ([`may_ever_fire`]). A rote the library
    /// does not list is pushed to `unarmed`.
    ///
    /// # Errors
    ///
    /// The gateway's refusal of a read, or `MALFORMED` for a distance past
    /// the arithmetic.
    fn arm(
        &mut self,
        (wire, reads): (&mut Wire<'_, '_>, &mut crate::reads::Reads),
        kind: Kind<'_>,
        (areas, ways): (Option<&[GunArea]>, &[Walked]),
        unarmed: &mut Vec<Unarmed>,
    ) -> Result<(), GunsRound> {
        let Kind {
            gun,
            rote,
            card,
            grade,
        } = kind;
        let spares = reads
            .spares(wire, rote, gun.machine())
            .map_err(GunsRound::Refused)?;
        let Some(spares) = spares else {
            unarmed.push(Unarmed::Missing(rote.to_owned()));
            return Ok(());
        };
        let may_fire = !spares.contains(&grade);
        let over = match (may_fire, areas) {
            (false, _) => None,
            (true, None) => Some(OverTraffic::Untold),
            (true, Some(areas)) => over_traffic(areas, ways).map_err(GunsRound::Refused)?,
        };
        let down = stand_down(gun);
        let down_row = if may_fire {
            reads
                .rote_row(wire, down, gun.machine())
                .map_err(GunsRound::Refused)?
        } else {
            None
        };
        let (chosen, row) = match (over, down_row) {
            (Some(_), None) => {
                // Nothing stands the kind down: its guns keep what they ran.
                unarmed.push(Unarmed::NoStandDown(gun));
                return Ok(());
            }
            (Some(why), Some(row)) => {
                self.stood_down.push(StoodDown { gun, why });
                (down, Some(row))
            }
            (None, down_row) => {
                // A rote that may fire reads clear only over areas told.
                if let (true, Some(areas)) = (may_fire, areas) {
                    self.firing.push(Firing {
                        gun,
                        at: areas.iter().map(|area| area.at).collect(),
                        down: down_row.map(|row| (down.to_owned(), row)),
                    });
                }
                // A kind left on its basic rote runs it until another is
                // installed, and costs no row unless an earlier round may
                // have stood it down.
                if rote == gun.basic() && !may_ever_fire(wire, reads, gun, card)? {
                    return Ok(());
                }
                let row = reads
                    .rote_row(wire, rote, gun.machine())
                    .map_err(GunsRound::Refused)?;
                (rote, row)
            }
        };
        if let Some(row) = row {
            self.rows.push((Some(gun), row));
            self.rotes.push(chosen.to_owned());
        } else {
            unarmed.push(Unarmed::Missing(chosen.to_owned()));
        }
        Ok(())
    }
}

/// Whether the card lists, at some grade of holdfast, a rote that may fire
/// on the seat's own units at that grade (a rote runs from its grade until
/// the next listed, [`pharmakos_proto::doctrine::rote_at`]): Easy may then
/// have stood the kind down in an earlier round, and its guns run the
/// stand-down until another rote is installed. A rote the library does not
/// list was never installed, and stood nothing down.
///
/// # Errors
///
/// The gateway's refusal of `get_vocabulary`, the round's shared read.
fn may_ever_fire(
    wire: &mut Wire<'_, '_>,
    reads: &mut crate::reads::Reads,
    gun: Gun,
    card: &[(Grade, String)],
) -> Result<bool, GunsRound> {
    for grade in [Grade::Unkeyed, Grade::Vouched, Grade::Commissioned] {
        for rote in installable_at(card, grade) {
            let spares = reads
                .spares(wire, rote, gun.machine())
                .map_err(GunsRound::Refused)?;
            if spares.is_some_and(|spares| !spares.contains(&grade)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Every rote the card may have installed at `grade`, whichever algs the
/// seat held when it did: every rote listed at or below it, since a rote
/// listed at a higher grade that waits on an alg passes the grade down to
/// the one before it (a grade listed again waits on an alg, M5's `study3`).
fn installable_at(card: &[(Grade, String)], grade: Grade) -> Vec<&str> {
    card.iter()
        .filter(|(listed, _)| *listed <= grade)
        .map(|(_, rote)| rote.as_str())
        .collect()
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
/// view tells none), and for an autocannon or a mortar, each gun of the kind
/// the view shows on the column of a target of the core's list (`raised`),
/// where a gun its target raises stands. `None` when a target of the kind
/// has no gun of it on its column, or anchors on no voxel: the gun it
/// raises may rise this round, where the view tells no danger area.
fn areas_of(
    situation: &Situation,
    gun: Gun,
    core: [i32; 3],
    raised: &[Raised],
) -> Option<Vec<GunArea>> {
    let of_kind = situation
        .gun_areas()
        .iter()
        .filter(|area| area.machine == gun.machine());
    if gun == Gun::Core {
        let mut areas: Vec<GunArea> = of_kind.filter(|area| area.at == core).copied().collect();
        if areas.is_empty() {
            areas.push(GunArea {
                machine: "core",
                at: core,
                reach: None,
                blast: 0,
            });
        }
        return Some(areas);
    }
    let mut areas = Vec::new();
    for target in raised.iter().filter(|target| target.gun == gun) {
        let [x, y] = target.column?;
        let mut on_it = of_kind
            .clone()
            .filter(|area| matches!(area.at, [ax, ay, _] if ax == x && ay == y))
            .peekable();
        on_it.peek()?;
        areas.extend(on_it.copied());
    }
    Some(areas)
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

/// A Build target of a gun with no arc on the core's own list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Raised {
    /// The kind it raises.
    gun: Gun,
    /// The column its anchor stands on, where the gun stands once raised;
    /// `None` for an anchor on a feature.
    column: Option<[i32; 2]>,
}

/// The Build targets of guns with no arc on the core's own list: the guns
/// whose rote the core's visit installs, and where they stand once raised.
///
/// # Errors
///
/// The gateway's refusal of `get_beacon`, or `MALFORMED` for an answer whose
/// list does not read.
fn raised_at(
    wire: &mut Wire<'_, '_>,
    reads: &mut crate::reads::Reads,
    core: &str,
) -> Result<Vec<Raised>, Refused> {
    let misread = |misread: Misread| misread.refused("get_beacon");
    let answer = reads.beacon(wire, core)?;
    let mut raised = Vec::new();
    for target in array_of(&answer, "build_targets").map_err(misread)? {
        let blueprint = text_of(target, "blueprint_id").map_err(misread)?;
        if let Some(gun) = Gun::of_machine(blueprint) {
            let anchor = target
                .get("anchor")
                .ok_or_else(|| misread(Misread::new("anchor", "a target's anchor")))?;
            let column = crate::sentry::anchor_column(anchor).map_err(misread)?;
            raised.push(Raised { gun, column });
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
            let armed = format!(
                "It installs {} for the guns at its core.",
                rotes.join(" and ")
            );
            if stood_down.is_empty() {
                return Some(armed);
            }
            let kinds: Vec<&str> = stood_down.iter().map(|kind| kind_words(kind.gun)).collect();
            Some(format!(
                "{armed} It stands down its {} there, which may fire on its own units.",
                kinds.join(" and ")
            ))
        }
        _ => None,
    }
}

/// A kind of gun at the core, in the "why" line.
const fn kind_words(gun: Gun) -> &'static str {
    match gun {
        Gun::Core => "core gun",
        Gun::Autocannon => "autocannons",
        Gun::Mortar => "mortars",
    }
}

#[cfg(test)]
mod tests {
    use super::{OverTraffic, over_traffic};
    use crate::sentry::Walked;
    use crate::situation::GunArea;

    /// A way that ends at a gun's own column is the way to it, not traffic
    /// over it; a way that passes the column, or ends inside the area
    /// elsewhere, is. A mortar's blast widens its area past its reach, and
    /// a gun whose reach is not told is untold whatever the ways.
    #[test]
    fn the_way_to_a_guns_own_column_is_not_traffic_over_it() {
        let way = |columns: &[[i32; 2]]| Walked::of(columns.to_vec());
        let gun = |reach: Option<u32>, blast: u32| GunArea {
            machine: "mortar",
            at: [10, 10, 5],
            reach,
            blast,
        };
        let to_it = way(&[[0, 10], [5, 10], [10, 10]]);
        let past_it = way(&[[0, 10], [10, 10], [20, 10]]);
        let beside_it = way(&[[0, 12], [12, 12]]);
        assert_eq!(over_traffic(&[gun(Some(4), 0)], &[to_it]), Ok(None));
        assert_eq!(
            over_traffic(&[gun(Some(4), 0)], &[past_it]),
            Ok(Some(OverTraffic::Walked))
        );
        assert_eq!(
            over_traffic(&[gun(Some(4), 0)], &[beside_it]),
            Ok(Some(OverTraffic::Walked))
        );
        let far = || way(&[[0, 15], [16, 15]]);
        assert_eq!(over_traffic(&[gun(Some(4), 0)], &[far()]), Ok(None));
        assert_eq!(
            over_traffic(&[gun(Some(4), 4)], &[far()]),
            Ok(Some(OverTraffic::Walked))
        );
        assert_eq!(
            over_traffic(&[gun(None, 0)], &[]),
            Ok(Some(OverTraffic::Untold))
        );
    }
}
