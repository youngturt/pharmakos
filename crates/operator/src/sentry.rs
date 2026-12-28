// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Sentry Easy raises beside its core (S4's slice 1; S4's plan, section
//! 5: "Easy uses the same rows as a player and only the shipped rotes, places
//! Sentries facing away from its own holdings, and is recorded, not tuned";
//! decisions-log item 245).
//!
//! # When
//!
//! A round raises one when a complete view shows the seat no Sentry of its
//! own, finished or going up (a raised Sentry stands as a structure from the
//! moment its target is paid for), the seat is shown its core, and the
//! treasury and the grid's headroom carry the Sentry's price and draw. It is
//! **funded last**, from what the round's ranked goals and the Spires leave
//! ([`crate::compose`]), so it never displaces a goal that earns; its time,
//! one `add_build_target` row in a visit to the core, comes out of the hold
//! as the core's other steps' does. One Sentry at the core is all Easy
//! raises: a later slice's lane decides more.
//!
//! # Where, and which way
//!
//! **Where its own units do not walk.** A basic Sentry fires on whatever
//! moves in the quarter it faces, its own units included (the owner's
//! ruling: friendly fire is real, decisions-log item 229, points 20 and 21).
//! So Easy faces it only where its arc, to the gun's reach
//! (`structures.sentry.weapon.range_voxels`), holds none of the ways the
//! seat's own units walk that Easy can name: from the core to each of its
//! other beacons, where drones and the commander go; from each own beacon to
//! each live seam inside its sphere, where its miners haul (a core mines with
//! the drone it starts with, as the sim reads it, item 127 (6)), and the
//! seam's disc itself, [`SEAM_DISC_COLUMNS`] around its anchor, where they
//! dig; from the core to each structure of the seat's the view shows, where
//! its build and repair drones go; from the core to the site of every goal the
//! round weighs, funded or not, where this round's drones will go; and from
//! the core toward the middle of the map, where its stones, posts and scouts
//! head. A way is read at every column along it, and a column is in an arc by
//! the
//! sim's own quarter (a column on a diagonal is in two), widened by
//! [`SENTRY_SIDE_MARGIN_COLUMNS`] on each side, since a unit's path is not
//! the straight way.
//!
//! Easy tries first the quarter that points from the core away from the
//! middle of the map, then the others clockwise from it, and takes the first
//! clear one. The Sentry's column is [`SENTRY_OFFSET_COLUMNS`] columns out
//! from the core along that quarter (a column off the map is passed over),
//! and it faces the same way, so its arc opens away from the core. With no
//! clear quarter, none is raised ([`SentryRound::NoClearFacing`]).
//!
//! **One target per Sentry.** A destroyed Sentry leaves its Build target on
//! the core's list, and the sim skips a new target on an anchor a target
//! already claims (and rebuilds none unless `rebuild_destroyed` is set). So
//! before it raises one, Easy reads the core's list (`get_beacon`) and its
//! step takes every Sentry target on it out, then adds the new one.
//!
//! **A Sentry that stands is read again every round**, by the same rule from
//! where it stands, because the seat's holdings grow: when its facing is no
//! longer clear, Easy turns it to the first clear quarter with an install
//! row's turn at the core (`install_rote.turn`, no rote: it keeps the basic
//! one), which costs the row's time and no `$`.
//!
//! **A Sentry hemmed in is recycled.** With no clear quarter from where it
//! stands, Easy never keeps it facing its own ways: its step takes the
//! Sentry targets off the core's list (`remove_build_target`), and the sim
//! recycles what a dropped target raised, refunding
//! `economy.recycle_refund_percent` of its remaining value (S2's decision 26;
//! the owner's answer of 2026-11-29: "Yes, in item 245 (Recommended)"). A
//! later round raises one again by the rule above once a quarter clears. A
//! Sentry no target on the core's list anchors is reached by no row Easy may
//! write (a structure with no target of its own waits for the recycling row
//! the owner's answer of the same day adds), so it is left as it faces and
//! said ([`SentryRound::Stranded`]).
//!
//! **Vouched, and on the kin-mark rote** (S4's slice 2; decisions-log item
//! 261). Once the view tells the seat its core may be vouched (the Ledger has
//! entered it: at round 1's settlement under a cold start, at once under a
//! warm one) or already is (a home-vouched start, or an earlier round's
//! vouch), Easy's Sentry step at the core starts with the rows a player
//! writes: a vouch by hand when the record does not yet hold one, then the
//! install of the library's `sentry.kin` (read from `get_vocabulary`'s rotes,
//! the same file a player opens), so its Sentry fires on what moves in its
//! arc and has not answered, and spares the seat's own units, which answer
//! its challenge. They come first in
//! the step, so a later row that fails (a claimed column, a Sentry that fell)
//! does not take them with it. A Sentry that stands facing clear, which needs
//! no turn, gets a step of these rows alone. No read tells a seat which rote
//! a Stake runs, so Easy writes the install each round it has a Sentry, and
//! it replaces the rote with itself. A library without `sentry.kin` leaves
//! the rows out, and a refused or unreadable vocabulary leaves them out and
//! is said in the round's report (`Played::kin_unread`); either way the
//! Sentry runs the rote it has.
//!
//! **On the ground the gateway names.** The sim takes a Build target's voxel
//! as written, so Easy asks the gateway's `compose_build_target` for the
//! target on that column (decisions-log item 243): its anchor is the voxel
//! over the column's ground, inside the core's sphere. A refusal (the column
//! outside the sphere, walled, off the map) raises nothing this round and is
//! said in [`SentryRound::Refused`].
//!
//! # The Ledger has the last word
//!
//! Easy's quarter is a rough guess. The verifier's arc warnings
//! (`W0710` to `W0713`, decisions-log item 241) read the seat's own beacons,
//! hauls, Build sites and route against the arc the target writes. When the
//! qualifying plan carries one on the Sentry's row (the raise or the turn),
//! Easy takes the warning's Fix, which turns the Sentry to the first facing
//! clear of all four, when Easy's own rule finds that facing clear too, and
//! verifies again; if it is still warned, no Fix was offered, or Easy's rule
//! refuses its facing, it takes the step out. A plan that does not qualify
//! with the Sentry's step is composed again without it, so the Sentry never
//! costs the round its goals. Nothing is tuned: what Easy's Sentries do to the
//! enemy is recorded by the nightly scenarios, not chased (the owner's word
//! of 2026-11-25 on meta gameplay); it is a rear guard (the owner's word of
//! 2026-11-29: "Keep the rear guard").

use pharmakos_proto::json::Json;

use crate::situation::Kind;
use crate::situation::{Hold, Situation};
use crate::tuning::Tuning;
use crate::wire::{
    Misread, Refused, Wire, array_of, malformed, number, object, string, text_of, voxel_json,
};
use pharmakos_proto::doctrine::Grade;

/// How many columns out from the core Easy's Sentry stands.
///
/// PLACEHOLDER: Easy's Sentry column, 4 columns from the core — owner, S5, with Normal and Hard
pub const SENTRY_OFFSET_COLUMNS: i32 = 4;

/// The Sentry's blueprint id, as the rules text and a Build target spell it.
pub(crate) const SENTRY_BLUEPRINT: &str = "sentry";

/// How many columns Easy widens a Sentry's arc by on each side when it reads
/// whether a way its own units walk crosses it: a unit's path bends around
/// the ground, so the straight way is not where every step of it falls.
///
/// PLACEHOLDER: Easy's arc margin, 2 columns on each side — owner, S5, with Normal and Hard
pub const SENTRY_SIDE_MARGIN_COLUMNS: i64 = 2;

/// How far around its anchor a seam's disc reaches, in columns: where a
/// seam's miners dig. The map generator stamps each seam as a disc of this
/// radius (`crates/sim/src/mapgen.rs`' `SEAM_DISC_RADIUS`), and no answer a
/// seat is given carries it, so Easy restates it here.
///
/// PLACEHOLDER: the seam disc's reach as Easy reads it, 5 columns, the map generator's own — owner, S5, with the map rows
pub const SEAM_DISC_COLUMNS: i32 = 5;

/// The raising step's label.
pub(crate) const RAISE_SENTRY: &str = "raise_sentry";

/// The turning step's label.
pub(crate) const TURN_SENTRY: &str = "turn_sentry";

/// The recycling step's label.
pub(crate) const RECYCLE_SENTRY: &str = "recycle_sentry";

/// The step's label that installs the kin-mark rote, [`KIN_ROTE`], at the
/// core (vouching for it first when it must) alone, for a Sentry that stands
/// facing clear.
pub(crate) const KIN_SENTRY: &str = "kin_mark";

/// The same step's label for any other rote a doctrine names: `kin_mark`
/// names the kin-mark rote's step only.
pub(crate) const ROTE_SENTRY: &str = "sentry_rote";

/// The library rote Easy installs at its core once it may be vouched
/// (decisions-log item 261).
pub(crate) const KIN_ROTE: &str = "sentry.kin";

/// The rote every Sentry runs until another is installed: the machine's
/// built-in default (`library/rotes/sentry.basic.jsonc`), which a doctrine's
/// Sentry at a grade that lists it never installs.
pub(crate) const BASIC_ROTE: &str = pharmakos_proto::doctrine::BASIC_SENTRY_ROTE;

/// What a Sentry's kin rows could not be, for the round's report: the
/// vocabulary read the gateway refused, and the rote the doctrine names that
/// the library does not list.
pub(crate) struct KinNotes<'round> {
    /// The refused read ([`crate::easy::Played::kin_unread`]).
    pub(crate) unread: &'round mut Option<Refused>,
    /// The rote not listed ([`crate::easy::Played::rote_missing`]).
    pub(crate) missing: &'round mut Option<String>,
    /// The round's shared reads: the library's rotes and the core's list.
    pub(crate) reads: &'round mut crate::reads::Reads,
}

/// What a Sentry step writes at the core for the kin-mark rote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kin {
    /// The core is vouched already: the install alone.
    Install,
    /// A vouch by hand, then the install.
    VouchAndInstall,
    /// A vouch by hand alone: the rote the list holds at the vouched grade
    /// names an alg the seat does not hold yet (M5's `study3`), so the
    /// Sentry keeps the rote it runs, and the vouch is made all the same,
    /// since the alg is earned at a vouched Stake.
    Vouch,
}

/// The kin-mark rows, first in the Sentry's step, which they are and the
/// rote they install.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct KinRows {
    rows: Vec<Json>,
    kin: Kin,
    rote: String,
}

/// What became of a round's Sentry.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SentryRound {
    /// None was asked for: no core shown, a view that did not complete (so a
    /// standing one could not be seen), or a treasury or headroom short of
    /// its price or draw.
    NotWanted,
    /// None was composed: a way, a column or the step's price did not fit
    /// Easy's own arithmetic, which no map holds.
    NotComposed(SentryFault),
    /// None was raised: from each column Easy would raise it on, the arc of
    /// its quarter holds a way the seat's own units walk.
    NoClearFacing,
    /// A Sentry of the seat's stands facing `facing`, and its arc holds none
    /// of the seat's own ways: nothing is written.
    Stands {
        /// Quarter turns clockwise from north.
        facing: u32,
    },
    /// A Sentry of the seat's stands facing `facing`, its arc clear, and
    /// Easy's step installed the kin-mark rote at the core, vouching for it
    /// first when the record did not hold the vouch, and was sealed (S4's
    /// slice 2; decisions-log item 261).
    Kinned {
        /// Quarter turns clockwise from north.
        facing: u32,
    },
    /// A standing Sentry was turned from `from` to `facing`, by Easy's rule
    /// or by the Ledger's Fix of the turn, and sealed.
    Faced {
        /// The facing it stood with.
        from: u32,
        /// Quarter turns clockwise from north.
        facing: u32,
    },
    /// A standing Sentry hemmed in, the arc of every quarter from where it
    /// stands holding a way the seat's own units walk, was recycled: its
    /// Build target taken off the core's list, which recycles what it raised,
    /// and sealed.
    Recycled {
        /// The facing it stood with.
        facing: u32,
    },
    /// A standing Sentry hemmed in, as for [`SentryRound::Recycled`], that no
    /// Sentry target on the core's list anchors, so no row Easy may write
    /// reaches it: left as it faces.
    Stranded {
        /// The facing it stands with.
        facing: u32,
    },
    /// The gateway refused a call composing it needed (`get_beacon` of the
    /// core, `compose_build_target`), or answered one malformed.
    Refused(Refused),
    /// Its target was composed, and the round's budget, after its ranked
    /// goals and the Spires, could not carry it.
    Unfunded,
    /// Composed, and the round sealed no plan of its own: its safe playbook
    /// instead, or nothing.
    NotSealed,
    /// Composed and funded, and the plan with its step did not qualify; the
    /// plan composed again without it did, and was sealed, so the Sentry did
    /// not cost the round its goals.
    Withdrawn,
    /// Sealed, facing `facing` quarter turns clockwise from north, as Easy
    /// chose it.
    Raised {
        /// Quarter turns clockwise from north.
        facing: u32,
    },
    /// Sealed, turned by the Ledger's Fix to `facing`.
    Turned {
        /// Quarter turns clockwise from north.
        facing: u32,
    },
    /// Its step (the raise or the turn) taken out of the plan: the Ledger
    /// warned on its arc with `code`, and no Fix cleared it (none offered,
    /// one that did not read, one whose facing Easy's own rule refuses, or
    /// one the Ledger still warned).
    Dropped {
        /// The first arc warning on its step.
        code: String,
    },
    /// Taken out of the plan: its arc check was refused or did not read, so
    /// whether its arc covers the seat's own ground is not known.
    Unchecked {
        /// The refusal, or `MALFORMED` for an answer that did not read.
        refused: Refused,
    },
    /// Sealed as composed though warned (`code`) or unchecked (`None`):
    /// taking its step out was refused.
    Kept {
        /// The first arc warning on its step, when one was read.
        code: Option<String>,
        /// The refusal of the removal, or `MALFORMED`.
        refused: Refused,
    },
}

/// Why a Sentry was not composed ([`SentryRound::NotComposed`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SentryFault {
    /// A way, a column or a distance did not fit the arithmetic.
    Arithmetic,
    /// The step's time could not be priced (`crate::price`).
    Unpriced,
}

/// What a round's Sentry step does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Action {
    /// Raises one beside the core.
    Raise,
    /// Turns the one that stands, from the facing it stands with.
    Turn {
        /// The facing it stands with.
        from: u32,
    },
    /// Recycles the one that stands, hemmed in, by taking its target out.
    Recycle,
    /// Installs a rote at the core (vouching for it first when it must), for
    /// the one that stands facing clear.
    Kin {
        /// What the rows write.
        kin: Kin,
        /// The rote they install.
        rote: String,
    },
}

/// A Sentry step composed for this round, before funding.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Sentry {
    /// The core's `b_NN`, whose visit writes the row.
    pub(crate) core: String,
    /// Raise or turn.
    pub(crate) action: Action,
    /// The step that raises or turns it.
    pub(crate) step: Json,
    /// Quarter turns clockwise from north.
    pub(crate) facing: u32,
    /// Which of the four facings Easy's own rule finds clear from the
    /// Sentry's column, by facing: a Fix is taken only to one of these.
    pub(crate) clear: [bool; 4],
    /// Game milliseconds its step costs the route ([`crate::price`]).
    pub(crate) time_ms: i64,
    /// Whole $ the target takes when it is paid for; 0 for a turn or a
    /// recycle.
    pub(crate) cost_dollars: i64,
    /// Whole kW it draws once it stands; 0 for a turn or a recycle, which
    /// draw nothing more.
    pub(crate) draw_kw: i64,
    /// The kin-mark rows its step starts with, if any.
    pub(crate) kin: Option<(Kin, String)>,
}

/// The round's Sentry step, composed through the gateway when it raises one,
/// or why there is none. `sites` are the columns the round's weighed goals
/// send drones to, funded or not. A refused or unreadable vocabulary read for
/// the kin-mark rote is put in `kin_unread`, and the step goes on without
/// its rows.
pub(crate) fn sentry(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    tuning: &Tuning,
    sites: &[[i32; 2]],
    vouches: bool,
    rotes: &[(Grade, String)],
    notes: &mut KinNotes<'_>,
) -> Result<Sentry, SentryRound> {
    let arithmetic = SentryRound::NotComposed(SentryFault::Arithmetic);
    let core = situation.core().ok_or(SentryRound::NotWanted)?;
    if !situation.view_complete() {
        return Err(SentryRound::NotWanted);
    }
    let ways = ways(situation, sites).ok_or_else(|| arithmetic.clone())?;
    let order = preference(situation).ok_or_else(|| arithmetic.clone())?;
    let reach = tuning.sentry_range_voxels;
    let clear_from = |column: [i32; 2]| -> Option<[bool; 4]> {
        Some([
            clear(0, column, &ways, reach)?,
            clear(1, column, &ways, reach)?,
            clear(2, column, &ways, reach)?,
            clear(3, column, &ways, reach)?,
        ])
    };
    let facing_of = |clear: [bool; 4], facing: u32| match facing {
        0 => clear[0],
        1 => clear[1],
        2 => clear[2],
        _ => clear[3],
    };
    if let Some(standing) = situation.own_sentry_standing() {
        let [x, y, _] = standing.at;
        let clear = clear_from([x, y]).ok_or_else(|| arithmetic.clone())?;
        let kin = kin_rows(wire, situation, vouches, rotes, notes);
        return match turned(&core.id, standing, clear, order, tuning, kin.as_ref())? {
            Some(turn) => Ok(turn),
            None => recycled(wire, notes.reads, &core.id, standing, clear, tuning),
        };
    }
    if situation.economy.treasury < tuning.sentry_cost_dollars
        || situation
            .economy
            .supply_kw
            .checked_sub(situation.economy.draw_kw)
            .is_none_or(|headroom| headroom < tuning.sentry_draw_kw)
    {
        return Err(SentryRound::NotWanted);
    }
    let [cx, cy, cz] = core.at;
    let mut chosen = None;
    for facing in order {
        let [x, y] = column_of([cx, cy], facing).ok_or_else(|| arithmetic.clone())?;
        if !on_the_map([x, y], situation.map_size) {
            continue;
        }
        let clear = clear_from([x, y]).ok_or_else(|| arithmetic.clone())?;
        if facing_of(clear, facing) {
            chosen = Some((facing, [x, y, cz], clear));
            break;
        }
    }
    let (facing, column, clear) = chosen.ok_or(SentryRound::NoClearFacing)?;
    let kin = kin_rows(wire, situation, vouches, rotes, notes);
    let stale = sentry_targets(wire, notes.reads, &core.id).map_err(SentryRound::Refused)?;
    let answer = wire
        .call(
            "compose_build_target",
            object(vec![
                ("beacon_id", string(&core.id)),
                ("blueprint_id", string(SENTRY_BLUEPRINT)),
                ("at", voxel_json(column)),
                ("rotation_quarter_turns", number(i64::from(facing))),
            ]),
        )
        .map_err(SentryRound::Refused)?;
    let target = answer.get("target").cloned().ok_or_else(|| {
        SentryRound::Refused(malformed(
            "compose_build_target",
            "the answer carries no target",
        ))
    })?;
    let step = raise_step(
        &core.id,
        target,
        &stale,
        kin.as_ref().map(|kin| kin.rows.as_slice()),
    );
    let time_ms = crate::price::step_ms(&step, tuning)
        .ok_or(SentryRound::NotComposed(SentryFault::Unpriced))?;
    Ok(Sentry {
        core: core.id.clone(),
        action: Action::Raise,
        step,
        facing,
        clear,
        time_ms,
        cost_dollars: tuning.sentry_cost_dollars,
        draw_kw: tuning.sentry_draw_kw,
        kin: kin.map(|kin| (kin.kin, kin.rote)),
    })
}

/// The rows that install the doctrine's rote for the core's grade
/// (`rotes`, the doctrine's `raise_sentry` card: the rote of the highest
/// grade listed at or below the grade in force), first in the core's step,
/// a vouch by hand before it when the doctrine vouches (`vouches`) and the
/// Ledger has entered the core. `None` when the view does not tell the core's
/// holdfast; when the rote for the grade is the built-in default,
/// [`BASIC_ROTE`], which every Sentry runs until another is installed, or
/// none is listed (a doctrine that vouches never has either at the vouched
/// grade: `pharmakos_proto::doctrine::check` refuses it); when the library
/// holds no such rote, which is put in `notes.missing`; and when the
/// vocabulary read is refused or does not read, which is put in
/// `notes.unread`.
/// A doctrine that never vouches (`scenarios/doctrines/never_vouch.jsonc`)
/// has a vouched grade's rows only at a core vouched already.
fn kin_rows(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    vouches: bool,
    rotes: &[(Grade, String)],
    notes: &mut KinNotes<'_>,
) -> Option<KinRows> {
    let (kin, grade) = match situation.core_hold()? {
        // A ward's Vouched rests on its guarantors, and the network and the
        // pledge need a hand's: a doctrine that vouches does so at a ward too.
        Hold::Entered | Hold::Ward if vouches => (Kin::VouchAndInstall, Grade::Vouched),
        Hold::Vouched | Hold::Ward => (Kin::Install, Grade::Vouched),
        Hold::Commissioned => (Kin::Install, Grade::Commissioned),
        Hold::Entered | Hold::NotEntered => (Kin::Install, Grade::Unkeyed),
    };
    // A rote that names an alg the seat does not hold yet is passed over
    // (M5's `study3`): the library's locks are read only when a rote other
    // than the basic one could be installed at all.
    let locked = if pharmakos_proto::doctrine::rote_at(rotes, grade, |_| true)
        .is_some_and(|rote| rote != BASIC_ROTE)
    {
        match notes.reads.locked(wire) {
            Ok(locked) => locked,
            Err(refused) => {
                *notes.unread = Some(refused);
                return None;
            }
        }
    } else {
        Vec::new()
    };
    let may = pharmakos_proto::doctrine::rote_at(rotes, grade, |rote| {
        !locked.iter().any(|held| held == rote)
    })
    .filter(|rote| *rote != BASIC_ROTE);
    let Some(rote) = may.map(str::to_owned) else {
        // The vouched grade's rote waits on an alg: a doctrine that vouches
        // still vouches, by hand alone, rather than never (the alg is earned
        // only at a vouched Stake). The rote named is the one that waits.
        let waiting = pharmakos_proto::doctrine::rote_at(rotes, grade, |_| true)
            .filter(|rote| *rote != BASIC_ROTE)?;
        return (kin == Kin::VouchAndInstall).then(|| KinRows {
            rows: vec![vouch_row()],
            kin: Kin::Vouch,
            rote: waiting.to_owned(),
        });
    };
    let install = match notes.reads.rote_row(wire, &rote, SENTRY_BLUEPRINT) {
        Ok(Some(row)) => row,
        Ok(None) => {
            *notes.missing = Some(rote);
            return None;
        }
        Err(refused) => {
            *notes.unread = Some(refused);
            return None;
        }
    };
    let mut rows = Vec::new();
    if kin == Kin::VouchAndInstall {
        rows.push(vouch_row());
    }
    rows.push(install);
    Some(KinRows { rows, kin, rote })
}

/// A vouch by hand, as an interface row.
fn vouch_row() -> Json {
    object(vec![("press", object(vec![("kind", string("VOUCH"))]))])
}

/// The turn of the Sentry that stands, by Easy's rule from where it stands
/// (`clear`, by facing): [`SentryRound::Stands`] when its facing is clear,
/// the turn to the first clear quarter in `order` otherwise, and `None`, so
/// it is recycled, when no quarter is clear.
fn turned(
    core: &str,
    standing: crate::situation::StandingSentry,
    clear: [bool; 4],
    order: [u32; 4],
    tuning: &Tuning,
    kin: Option<&KinRows>,
) -> Result<Option<Sentry>, SentryRound> {
    let open = |facing: u32| match facing {
        0 => clear[0],
        1 => clear[1],
        2 => clear[2],
        _ => clear[3],
    };
    if open(standing.facing) {
        let Some(kin) = kin else {
            return Err(SentryRound::Stands {
                facing: standing.facing,
            });
        };
        let label = if kin.rote == KIN_ROTE {
            KIN_SENTRY
        } else {
            ROTE_SENTRY
        };
        let step = at_core(label, core, kin.rows.clone());
        let time_ms = crate::price::step_ms(&step, tuning)
            .ok_or(SentryRound::NotComposed(SentryFault::Unpriced))?;
        return Ok(Some(Sentry {
            core: core.to_owned(),
            action: Action::Kin {
                kin: kin.kin,
                rote: kin.rote.clone(),
            },
            step,
            facing: standing.facing,
            clear,
            time_ms,
            cost_dollars: 0,
            draw_kw: 0,
            kin: Some((kin.kin, kin.rote.clone())),
        }));
    }
    let Some(facing) = order.into_iter().find(|facing| open(*facing)) else {
        return Ok(None);
    };
    let step = turn_step(
        core,
        standing.at,
        facing,
        kin.map(|kin| kin.rows.as_slice()),
    );
    let time_ms = crate::price::step_ms(&step, tuning)
        .ok_or(SentryRound::NotComposed(SentryFault::Unpriced))?;
    Ok(Some(Sentry {
        core: core.to_owned(),
        action: Action::Turn {
            from: standing.facing,
        },
        step,
        facing,
        clear,
        time_ms,
        cost_dollars: 0,
        draw_kw: 0,
        kin: kin.map(|kin| (kin.kin, kin.rote.clone())),
    }))
}

/// The recycle of the Sentry that stands hemmed in: one step at the core
/// taking every Sentry target on its list out, which recycles what the one
/// anchored on the Sentry's column raised; [`SentryRound::Stranded`] when
/// none is anchored there.
fn recycled(
    wire: &mut Wire<'_, '_>,
    reads: &mut crate::reads::Reads,
    core: &str,
    standing: crate::situation::StandingSentry,
    clear: [bool; 4],
    tuning: &Tuning,
) -> Result<Sentry, SentryRound> {
    let targets = sentry_targets(wire, reads, core).map_err(SentryRound::Refused)?;
    let [x, y, _] = standing.at;
    let mut anchored = false;
    for anchor in &targets {
        let column = anchor_column(anchor)
            .map_err(|misread| SentryRound::Refused(misread.refused("get_beacon")))?;
        anchored |= column == Some([x, y]);
    }
    if !anchored {
        return Err(SentryRound::Stranded {
            facing: standing.facing,
        });
    }
    let step = at_core(RECYCLE_SENTRY, core, removals(&targets));
    let time_ms = crate::price::step_ms(&step, tuning)
        .ok_or(SentryRound::NotComposed(SentryFault::Unpriced))?;
    Ok(Sentry {
        core: core.to_owned(),
        action: Action::Recycle,
        step,
        facing: standing.facing,
        clear,
        time_ms,
        cost_dollars: 0,
        draw_kw: 0,
        kin: None,
    })
}

/// The column a target's anchor stands on, when it is a voxel (`None` for
/// an anchor on a feature, which no Sentry's is).
///
/// # Errors
///
/// [`Misread`] for a voxel anchor whose `x` or `y` is not a coordinate.
pub(crate) fn anchor_column(anchor: &Json) -> Result<Option<[i32; 2]>, Misread> {
    let Some(voxel) = anchor.get("voxel") else {
        return Ok(None);
    };
    let axis = |key: &str| -> Result<i32, Misread> {
        let wanted = || Misread::new(key, "a coordinate");
        let at = voxel
            .get(key)
            .and_then(crate::wire::int)
            .ok_or_else(wanted)?;
        i32::try_from(at).map_err(|_| wanted())
    };
    Ok(Some([axis("x")?, axis("y")?]))
}

/// The anchors of the Sentry targets on the core's Build list
/// (`GetBeaconResponse.build_targets`, the round's one read of it): what a
/// destroyed Sentry leaves, which the raise takes out before it adds its own.
///
/// # Errors
///
/// The refusal of `get_beacon`, and `MALFORMED` for a target that does not
/// read.
fn sentry_targets(
    wire: &mut Wire<'_, '_>,
    reads: &mut crate::reads::Reads,
    core: &str,
) -> Result<Vec<Json>, Refused> {
    let misread = |misread: Misread| misread.refused("get_beacon");
    let answer = reads.beacon(wire, core)?;
    let mut stale = Vec::new();
    for target in array_of(&answer, "build_targets").map_err(misread)? {
        if text_of(target, "blueprint_id").map_err(misread)? != SENTRY_BLUEPRINT {
            continue;
        }
        let anchor = target
            .get("anchor")
            .ok_or_else(|| malformed("get_beacon", "a Sentry target with no anchor"))?;
        stale.push(anchor.clone());
    }
    Ok(stale)
}

/// The step that raises the Sentry at the core: one `remove_build_target`
/// row for each of `stale`, the Sentry targets the core's list holds, then
/// one `add_build_target` row; skipped rather than retried if it fails (the
/// core gone, the column taken).
pub(crate) fn raise_step(core: &str, target: Json, stale: &[Json], kin: Option<&[Json]>) -> Json {
    let mut rows = match kin {
        Some(kin) => kin.to_vec(),
        None => Vec::new(),
    };
    rows.extend(removals(stale));
    rows.push(object(vec![(
        "add_build_target",
        object(vec![("target", target)]),
    )]));
    at_core(RAISE_SENTRY, core, rows)
}

/// One `remove_build_target` row for each of `anchors`.
fn removals(anchors: &[Json]) -> Vec<Json> {
    anchors
        .iter()
        .map(|anchor| {
            object(vec![(
                "remove_build_target",
                object(vec![("anchor", anchor.clone())]),
            )])
        })
        .collect()
}

/// A step labelled `label` that visits the core and writes `rows`, skipped
/// rather than retried if it fails.
pub(crate) fn at_core(label: &str, core: &str, rows: Vec<Json>) -> Json {
    object(vec![
        ("label", string(label)),
        (
            "interface",
            object(vec![
                ("beacon", object(vec![("beacon_id", string(core))])),
                ("rows", Json::Array(rows)),
            ]),
        ),
        ("on_fail", object(vec![("action", string("SKIP"))])),
    ])
}

/// Whether a column lies on the map, `0 <= x < size` on both axes.
pub(crate) const fn on_the_map([x, y]: [i32; 2], [sx, sy, _]: [i32; 3]) -> bool {
    x >= 0 && y >= 0 && x < sx && y < sy
}

/// One straight way from one column to another.
type Way = ([i32; 2], [i32; 2]);

/// The ways the seat's own units walk that Easy can name (module docs,
/// "Where, and which way"): the core to each other own beacon, each own
/// beacon to each live seam inside its sphere and that seam's disc, the core
/// to each structure of the seat's the view shows and to each of `sites`,
/// and the core toward the middle of the map, each read column by column.
/// `None` when the middle of the map or a way's span does not fit, which no
/// map holds.
pub(crate) fn ways(situation: &Situation, sites: &[[i32; 2]]) -> Option<Vec<Walked>> {
    let core = situation.core()?;
    let [cx, cy, _] = core.at;
    let mut ways = vec![([cx, cy], middle(situation)?)];
    for [x, y, _] in situation.own_structures() {
        ways.push(([cx, cy], [*x, *y]));
    }
    for site in sites {
        ways.push(([cx, cy], *site));
    }
    let mut discs: Vec<[i32; 2]> = Vec::new();
    for beacon in situation.own_beacons() {
        let [bx, by, _] = beacon.at;
        if !beacon.core {
            ways.push(([cx, cy], [bx, by]));
        }
        let Some(radius) = beacon.sphere_radius_voxels else {
            continue;
        };
        let within = |a: i32, b: i32| {
            i64::from(a)
                .checked_sub(i64::from(b))
                .and_then(i64::checked_abs)
                .is_some_and(|gap| gap <= radius)
        };
        for seam in &situation.features {
            let [sx, sy] = seam.anchor;
            if seam.kind == Kind::Seam && seam.live && within(sx, bx) && within(sy, by) {
                ways.push(([bx, by], [sx, sy]));
                if !discs.contains(&[sx, sy]) {
                    discs.push([sx, sy]);
                }
            }
        }
    }
    ways.into_iter()
        .map(walked)
        .chain(discs.into_iter().map(disc))
        .collect()
}

/// The middle of the map, as whole columns.
pub(crate) fn middle(situation: &Situation) -> Option<[i32; 2]> {
    let [sx, sy, _] = situation.map_size;
    let half = |size: i32| size.checked_sub(1)?.checked_div(2);
    Some([half(sx)?, half(sy)?])
}

/// The four quarters in the order Easy tries them: the one pointing from the
/// core away from the middle of the map, then clockwise. A core at the very
/// middle tries north first.
fn preference(situation: &Situation) -> Option<[u32; 4]> {
    let [cx, cy, _] = situation.core()?.at;
    let [mx, my] = middle(situation)?;
    let away = [
        i64::from(cx).checked_sub(i64::from(mx))?,
        i64::from(cy).checked_sub(i64::from(my))?,
    ];
    // A core at the very middle points away from it nowhere: the rule
    // tries north first.
    let Some(first) = quarter_of(away) else {
        return Some([0, 1, 2, 3]);
    };
    let turn = |by: u32| first.checked_add(by).map(|facing| facing % 4);
    Some([first, turn(1)?, turn(2)?, turn(3)?])
}

/// The column `SENTRY_OFFSET_COLUMNS` out from `core` along `facing`.
fn column_of([cx, cy]: [i32; 2], facing: u32) -> Option<[i32; 2]> {
    let [ux, uy] = unit_of(facing);
    Some([
        cx.checked_add(ux.checked_mul(SENTRY_OFFSET_COLUMNS)?)?,
        cy.checked_add(uy.checked_mul(SENTRY_OFFSET_COLUMNS)?)?,
    ])
}

/// Columns the seat's own units walk or work on: a straight way read column
/// by column, or a seam's disc.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Walked(Vec<[i32; 2]>);

impl Walked {
    /// The columns, in the order they were read.
    pub(crate) fn columns(&self) -> &[[i32; 2]] {
        &self.0
    }

    /// A way of these columns, for the tests of the rules that read ways.
    #[cfg(test)]
    pub(crate) const fn of(columns: Vec<[i32; 2]>) -> Walked {
        Walked(columns)
    }
}

/// Every column of the square [`SEAM_DISC_COLUMNS`] around a seam's anchor
/// (the disc and its corners, the cautious reading); `None` for an anchor
/// whose square does not fit the arithmetic, which no map holds.
fn disc([sx, sy]: [i32; 2]) -> Option<Walked> {
    let mut columns = Vec::new();
    for dx in -SEAM_DISC_COLUMNS..=SEAM_DISC_COLUMNS {
        for dy in -SEAM_DISC_COLUMNS..=SEAM_DISC_COLUMNS {
            columns.push([sx.checked_add(dx)?, sy.checked_add(dy)?]);
        }
    }
    Some(Walked(columns))
}

/// Whether a Sentry at `from` facing `facing` holds, within `reach`, no
/// column of any of `ways` in its arc; `None` when a distance does not fit
/// the arithmetic, which no map holds.
fn clear(facing: u32, from: [i32; 2], ways: &[Walked], reach: i64) -> Option<bool> {
    for way in ways {
        for at in &way.0 {
            if in_arc(facing, from, *at, reach)? {
                return Some(false);
            }
        }
    }
    Some(true)
}

/// Every column along a straight way, both ends included; `None` for a way
/// whose span does not fit the arithmetic, which no map holds.
fn walked((start, end): Way) -> Option<Walked> {
    let dx = end[0].checked_sub(start[0])?;
    let dy = end[1].checked_sub(start[1])?;
    let steps = dx.checked_abs()?.max(dy.checked_abs()?);
    let along = |from: i32, by: i32, step: i32| -> Option<i32> {
        if steps == 0 {
            return Some(from);
        }
        from.checked_add(by.checked_mul(step)?.checked_div(steps)?)
    };
    (0..=steps)
        .map(|step| Some([along(start[0], dx, step)?, along(start[1], dy, step)?]))
        .collect::<Option<Vec<_>>>()
        .map(Walked)
}

/// Whether `at` is in the arc of a Sentry at `from` facing `facing`, within
/// `reach`: the sim's quarter (the sim's `rote::in_quarter`: ahead of
/// it, by at least its offset across, so a diagonal is in two quarters and
/// the Sentry's own column in none), widened across by
/// [`SENTRY_SIDE_MARGIN_COLUMNS`], and its reach as a squared distance.
fn in_arc(facing: u32, from: [i32; 2], at: [i32; 2], reach: i64) -> Option<bool> {
    let dx = i64::from(at[0]).checked_sub(i64::from(from[0]))?;
    let dy = i64::from(at[1]).checked_sub(i64::from(from[1]))?;
    let (ahead, across) = match facing {
        0 => (dy, dx),
        1 => (dx, dy),
        2 => (dy.checked_neg()?, dx),
        _ => (dx.checked_neg()?, dy),
    };
    let gap = dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)?;
    let within = gap <= reach.checked_mul(reach)?;
    let wide = across.checked_abs()? <= ahead.checked_add(SENTRY_SIDE_MARGIN_COLUMNS)?;
    Some(ahead > 0 && wide && within)
}

/// The step that turns the Sentry standing at `tower`: one install row's
/// turn at the core, no rote (it keeps the one it runs), skipped rather than
/// retried if it fails.
pub(crate) fn turn_step(core: &str, tower: [i32; 3], facing: u32, kin: Option<&[Json]>) -> Json {
    let mut rows = match kin {
        Some(kin) => kin.to_vec(),
        None => Vec::new(),
    };
    rows.push(object(vec![(
        "install_rote",
        object(vec![(
            "turn",
            object(vec![
                ("tower", voxel_json(tower)),
                ("rotation_quarter_turns", number(i64::from(facing))),
            ]),
        )]),
    )]));
    at_core(TURN_SENTRY, core, rows)
}

/// The quarter a way points along, `x` on a tie: 0 north (+y), 1 east (+x),
/// 2 south, 3 west, as `BuildTarget.rotation_quarter_turns` reads; `None`
/// for no way at all.
pub(crate) fn quarter_of([dx, dy]: [i64; 2]) -> Option<u32> {
    if dx == 0 && dy == 0 {
        return None;
    }
    Some(if dx.checked_abs()? >= dy.checked_abs()? {
        if dx > 0 { 1 } else { 3 }
    } else if dy > 0 {
        0
    } else {
        2
    })
}

/// One column's step along a quarter.
const fn unit_of(facing: u32) -> [i32; 2] {
    match facing {
        0 => [0, 1],
        1 => [1, 0],
        2 => [0, -1],
        _ => [-1, 0],
    }
}

/// Why the Sentry is raised.
///
/// PLACEHOLDER: the wording is the operator's, in English, until the one string table exists — owner, S6
pub(crate) fn sentry_why(sentry: &Sentry) -> String {
    let said = sentry_action_why(sentry);
    match &sentry.kin {
        Some((kin, rote)) if !matches!(sentry.action, Action::Kin { .. }) => {
            format!("{} {said}", kin_why(&sentry.core, *kin, rote))
        }
        _ => said,
    }
}

/// The rows' sentence: the kin-mark rote's own (decisions-log item 261), or
/// another rote's install.
fn kin_why(core: &str, kin: Kin, rote: &str) -> String {
    if kin == Kin::Vouch {
        return format!(
            "Vouch for the core {core} by hand; its Sentry keeps the rote it runs until the \
             seat holds the alg {rote} names."
        );
    }
    if rote != KIN_ROTE {
        return match kin {
            Kin::VouchAndInstall => {
                format!("Vouch for the core {core} by hand and install {rote} there.")
            }
            Kin::Install | Kin::Vouch => format!("Install {rote} at the core {core}."),
        };
    }
    let first = match kin {
        Kin::VouchAndInstall => {
            format!("Vouch for the core {core} by hand and install {KIN_ROTE} there")
        }
        Kin::Install | Kin::Vouch => {
            format!("Install {KIN_ROTE} at the core {core}, which is vouched")
        }
    };
    format!(
        "{first}, so the Sentry fires on what moves in its arc and has not answered its \
         challenge, and spares your own units, which answer it."
    )
}

/// The Sentry step's own sentence, before the kin-mark rows'.
fn sentry_action_why(sentry: &Sentry) -> String {
    match &sentry.action {
        Action::Kin { kin, rote } => format!(
            "Your Sentry stands facing {}, clear of your own ways. {}",
            facing_word(sentry.facing),
            kin_why(&sentry.core, *kin, rote)
        ),
        Action::Raise => format!(
            "Raise a Sentry beside the core {}, facing {}, where none of your own units walk, \
             for $ {} and {} kW of draw once it stands.",
            sentry.core,
            facing_word(sentry.facing),
            sentry.cost_dollars,
            sentry.draw_kw
        ),
        Action::Turn { from } => format!(
            "Turn your Sentry from {} to {} at the core {}, so its arc holds none of the ways \
             your own units walk.",
            facing_word(*from),
            facing_word(sentry.facing),
            sentry.core
        ),
        Action::Recycle => format!(
            "Recycle your Sentry, facing {}, at the core {}: the arc of every quarter from where \
             it stands holds a way your own units walk, so its Build target is taken out, and \
             recycling it refunds part of what it is still worth.",
            facing_word(sentry.facing),
            sentry.core
        ),
    }
}

/// The Sentry's step's sentence as the round left it (M4's `draft1`): the
/// facing the arc check settled on, a Fix's turn included, and, for a step
/// the Ledger warned on whose removal was refused, that the warning stands.
/// None when no step of it is left in the plan.
pub(crate) fn settled_why(sentry: &Sentry, round: &crate::SentryRound) -> Option<String> {
    let faced = |facing: u32| {
        let mut settled = sentry.clone();
        settled.facing = facing;
        sentry_why(&settled)
    };
    match round {
        crate::SentryRound::Raised { facing }
        | crate::SentryRound::Turned { facing }
        | crate::SentryRound::Faced { facing, .. }
        | crate::SentryRound::Kinned { facing }
        | crate::SentryRound::Recycled { facing } => Some(faced(*facing)),
        crate::SentryRound::Kept { .. } => Some(format!(
            "{} The Ledger warns that its arc may cover your own units, and the step could not \
             be taken out.",
            sentry_why(sentry)
        )),
        _ => None,
    }
}

/// A facing in words.
const fn facing_word(facing: u32) -> &'static str {
    match facing {
        0 => "north",
        1 => "east",
        2 => "south",
        _ => "west",
    }
}

#[cfg(test)]
mod tests {
    use super::{Walked, clear, in_arc, quarter_of, walked};

    #[test]
    fn a_column_is_in_the_arc_the_sims_quarter_puts_it_in_widened_within_reach() {
        // East from (0, 0), reach 16, widened by two columns on each side.
        assert_eq!(in_arc(1, [0, 0], [5, 0], 16), Some(true));
        assert_eq!(
            in_arc(1, [0, 0], [5, 5], 16),
            Some(true),
            "a diagonal is in two quarters"
        );
        assert_eq!(in_arc(0, [0, 0], [5, 5], 16), Some(true));
        assert_eq!(
            in_arc(1, [0, 0], [5, 7], 16),
            Some(true),
            "within the margin"
        );
        assert_eq!(
            in_arc(1, [0, 0], [5, 8], 16),
            Some(false),
            "past the margin"
        );
        assert_eq!(
            in_arc(1, [0, 0], [0, 0], 16),
            Some(false),
            "its own column is in none"
        );
        assert_eq!(
            in_arc(1, [0, 0], [0, 2], 16),
            Some(false),
            "level with it is not ahead"
        );
        assert_eq!(in_arc(1, [0, 0], [-5, 0], 16), Some(false));
        assert_eq!(in_arc(1, [0, 0], [16, 0], 16), Some(true));
        assert_eq!(
            in_arc(1, [0, 0], [17, 0], 16),
            Some(false),
            "past its reach"
        );
        assert_eq!(in_arc(3, [0, 0], [-3, 2], 16), Some(true));
        assert_eq!(in_arc(2, [0, 0], [1, -4], 16), Some(true));
    }

    #[test]
    fn a_way_is_walked_column_by_column_and_a_crossed_arc_is_not_clear() {
        assert_eq!(
            walked(([0, 0], [4, 2])),
            Some(Walked(vec![[0, 0], [1, 0], [2, 1], [3, 1], [4, 2]]))
        );
        assert_eq!(walked(([3, 3], [3, 3])), Some(Walked(vec![[3, 3]])));
        assert_eq!(walked(([i32::MIN, 0], [i32::MAX, 0])), None);
        // A way passing three columns north of a Sentry.
        let ways = [walked(([-10, 3], [10, 3])).expect("it fits")];
        assert_eq!(
            clear(0, [0, 0], &ways, 16),
            Some(false),
            "it crosses the north arc"
        );
        assert_eq!(clear(2, [0, 0], &ways, 16), Some(true), "nothing south");
        assert_eq!(
            clear(1, [0, 0], &ways, 16),
            Some(false),
            "its east end is in the east arc"
        );
        assert_eq!(
            clear(0, [0, 0], &ways, 2),
            Some(true),
            "out of a short reach"
        );
    }

    #[test]
    fn a_way_is_read_as_its_quarter_x_on_a_tie() {
        for (way, quarter) in [
            ([0, 5], Some(0)),
            ([5, 0], Some(1)),
            ([0, -5], Some(2)),
            ([-5, 0], Some(3)),
            ([3, 3], Some(1)),
            ([-3, 3], Some(3)),
            ([2, -7], Some(2)),
            ([0, 0], None),
            ([i64::MIN, 0], None),
        ] {
            assert_eq!(quarter_of(way), quarter, "{way:?}");
        }
    }
}
