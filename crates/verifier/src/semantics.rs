// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Stage 4, **semantics**: the rules that need meaning.
//!
//! Where [`crate::structure`] asks "is this the right shape" and
//! [`crate::resolve`] asks "does this name anything", this stage asks "is this
//! allowed" — and it is the last stage of QUICK.
//!
//! # Termination, the half that needs positions
//!
//! Spec section 10: "a jump only ever goes forward, and every wait has a
//! timeout". Both are here, because both need the label table
//! [`crate::resolve`] built. Together with the size budget and the firing limits
//! they are the whole of why a playbook halts: the route is finite, it only ever
//! moves down it, and nothing in it can block for ever.
//!
//! # Placement, and what this stage cannot know
//!
//! A `place_beacon` site "must lie inside one of your own spheres, and not on a
//! column any building stands on" (`gp.v1.PlaceBeaconStep`). The
//! commander walks there first, and there is no placement range to stand
//! within any more (walk-in; decisions-log item 127 (12), amending item 11).
//! The sphere is a fact about the sealed playbook and the seat's view, so
//! `E0403` checks it; whether the walk arrives, and whether the site is still
//! legal when it does, are run-time failures that `on_fail` answers like any
//! other (`no_path`, `illegal_site`).
//!
//! # Targeting: what a name or a pick under `on` is
//!
//! `on` stands a structure on a heat vent (docs/design/targeting.md, "Sites":
//! the pick "ranks only vents"), so a seam under it — a seam pick, a seam's
//! name, or `covered {}` under a deploy that covers a seam — is `E0413`. This
//! is S1's targeting verifier's reading (task `tgtv`): the page defines `on`
//! over vents alone, and S1's only blueprint is the Generator.
//! `seam_choice: SAFEST` read as NEAREST until S2's threat estimate and was
//! `W0501` (decisions-log item 127 (9), S1's plan's decision 6); S2's `dfnd`
//! built the model, so nothing raises it now: SAFEST digs the nearest seam no
//! known threat's weapon reaches (S2's plan, decision 12).
//!
//! # Avoiding known threats with none sighted (task `vfy3`)
//!
//! A move paced `AVOID_KNOWN_THREATS` adds the rules row's surcharge per step
//! inside a known threat's range (decision 12, built by S2's `atk`), and
//! a known threat is an armed enemy the seat sees when the step starts. A view
//! with no enemy beacon in live vision shows none, so `I0005` says the move
//! goes as `DIRECT` does unless one is seen when it starts: the editor's
//! explanation and no more.
//!
//! # S2's Defend and Attack, and the wall's sphere (task `vfy2`)
//!
//! A protect list names the seat's own beacons and an Attack target an
//! enemy's (`E0414`); an Attack target named by its handle, or the enemy
//! commander, rests on a sighting inside the reach window (`E0418`), the
//! sightings' ages read and compared and nothing ranked; a picket is as many
//! scouts as a beacon holds (`E0508`); and a wall box's columns stand inside
//! the sphere of the beacon whose mandate holds it (`E0416`), by the column
//! test the view allows.
//!
//! # The licensed buildings' licences, and one Resonance Spire per beacon (S3's `vfy5`)
//!
//! A `queue_structure` row for a licensed blueprint — `resonance_spire` from
//! S3, `sensor_spire` from M7, `radio_mast` from M8 — needs its own licence in the seat's frozen view
//! (`E0507`; spec section 8, decisions-log item 153 (3)). The licence is the seat's, so
//! it is checked whichever beacon the visit names, a selector's included. No
//! count limits the Sensor Spire or the Radio Mast; below, a Spire is a Resonance Spire. A second
//! one at a beacon is refused at plan time twice over (`E0513`; S3's plan,
//! E4): a second queue at one beacon named by its handle in one list (the
//! route, or one handler's body), and a route's queue at a beacon where the
//! frozen view holds one, each only where the file makes it certain. A
//! second queue is one whose earlier queue ran for certain before it: in the
//! same step, or in an earlier step with no `skip_if`, whose `on_fail` ends
//! the route (so it either queued or the later step never runs), and which
//! nothing can step over on the way (no jump lands between the two, and, in
//! the route, no handler resumes by skipping the step in flight). A step
//! guarded by `skip_if` is not refused for a Spire that stands: the guard
//! may be the author's own test for it. A `recycle_structure` row at that
//! beacon that may run before the queue lifts both refusals (decisions-log
//! item 249): one in another list, which may run at any time, or one of the
//! same list between the two queues, or before the route's queue. The view
//! does not say which column the Spire stands on, so any recycle there may
//! be the Spire's, and the sim counts only a live one. A handler's queue where one stands is
//! not refused here: a handler is how a seat rebuilds a destroyed Spire (spec section 8:
//! "Destroyed structures are rebuilt without earning the licence again"), and
//! the sim refuses one at run time if the Spire still stands then, since the
//! plan-time answer can go stale. Both codes stood behind `E0009` until S3's `lic`
//! gave the Spire an effect, so the verdict never ran ahead of the sim's compile
//! (S3's plan, R4); `E0009` now refuses every other blueprint, as the sim's
//! compile does.
//!
//! # A grown sphere (S3's `vfy5`)
//!
//! The sphere a new site must lie in (`E0403`) and the sphere a visited
//! beacon's Build target must lie in (`E0416`) are each beacon's own radius:
//! the one the seat's view holds for it, which the gateway serves grown by a
//! finished Spire, or the rules table's base radius when the view holds none
//! (S3's plan, E3 and decision 6). A beacon a `place_beacon` puts up has the
//! base radius: no Spire stands at a beacon that does not stand yet.
//!
//! # No dry runs
//!
//! Everything below is a comparison between a number in the file, a number in
//! the rules table and a fact in the seat's own frozen view. Nothing is
//! projected, nothing is simulated, no condition is evaluated over a future
//! world (AGENTS.md section 3 rule 2).

use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
use pharmakos_proto::gp::v1::beacon_filter::{MandateKind, Side};
use pharmakos_proto::gp::v1::feature_ref;
use pharmakos_proto::gp::v1::handler::Resume;
use pharmakos_proto::gp::v1::mandate_settings::Mandate as MandateArm;
use pharmakos_proto::gp::v1::move_step::Pace;
use pharmakos_proto::gp::v1::on_fail::Action;
use pharmakos_proto::gp::v1::{
    Area, AttackSettings, BeaconFilter, BeaconRef, BuildTarget, DefendSettings, FeatureRef,
    InterfaceStep, Licence, Location, MandateSettings, Playbook, Step, Voxel, attack_target,
    beacon_ref, interface_row, kin_tag_row, location, mandate_settings, protected_asset, step,
};
use pharmakos_sim::tables::StructureKind;
use std::collections::BTreeMap;

use crate::limits::Limits;
use crate::pointer;
use crate::report::{Builder, Diag, number, patch_add, patch_remove, patch_replace};
use crate::resolve::Symbols;
use crate::scope::{FeatureKind, KnownBeacon, Ownership, Scope, Sighted, Sighting};
use crate::strings;
use crate::structure::arm_name;
use crate::walk::{self, AreaOf, BeaconSlot, Carrier, Holder, List, Slot, Visit};
use pharmakos_proto::gp::v1::OnFail;
use pharmakos_proto::json::grammar::{Said, quoted};

/// Run the stage.
pub(crate) fn run(
    playbook: &Playbook,
    scope: &Scope,
    limits: &Limits,
    symbols: &Symbols,
    out: &mut Builder,
) {
    let mut recycles = Recycles {
        scope,
        limits,
        step: None,
        found: Vec::new(),
        vouches: std::collections::BTreeSet::new(),
        vouch_unnamed: false,
        underwrites: std::collections::BTreeSet::new(),
        cable_holders: BTreeMap::new(),
        queues_spire: false,
    };
    walk::walk(playbook, &mut recycles);
    let mut visitor = Semantics {
        scope,
        limits,
        symbols,
        out,
        step: None,
        spires: BTreeMap::new(),
        recycles: recycles.found,
        vouches: recycles.vouches,
        vouch_unnamed: recycles.vouch_unnamed,
        underwrites: recycles.underwrites,
        cable_holders: recycles.cable_holders,
        queues_spire: recycles.queues_spire,
        cables_told: std::collections::BTreeSet::new(),
        flow: Flow::of(playbook, symbols),
        sites: Vec::new(),
        route_vouches: Vec::new(),
        visit_vouched: std::collections::BTreeSet::new(),
        route_underwrites: Vec::new(),
        heard: None,
        rumours_told: std::collections::BTreeSet::new(),
    };
    walk::walk(playbook, &mut visitor);

    // A handler's resume jump, which hangs off the handler rather than a step.
    if let Some(declarative) = playbook.declarative.as_ref() {
        for (index, handler) in declarative.handlers.iter().enumerate() {
            if handler.resume() == Resume::JumpForward && handler.resume_at_label.is_empty() {
                out.emit(Diag::new(
                    "E0304",
                    pointer::child(&pointer::at("/declarative/handlers", index), "resume"),
                ));
            }
        }
    }
}

impl Semantics<'_> {
    /// `W0504` (S4's slice 2; `holdfast.md`, sections 3 and 13): an install
    /// row whose rote holds cards that need a grade above the one its Stake
    /// will have when the row runs. That grade is Vouched where the frozen
    /// snapshot's record holds a hand vouch or a press row of the route is
    /// sure to have vouched it before this row ([`Semantics::vouched`]), and
    /// Unkeyed otherwise; a vouch behind a `skip_if` or in a rule's response
    /// may not come first, so the Ledger says "may". The cards are skipped in
    /// the Push until the Stake is Vouched. The Fix adds a vouch before the
    /// row, where the Ledger has entered the Stake; where it has not, no vouch
    /// can come in this Push, and the warning stands alone.
    ///
    /// A ward (M4's `sur2`) has Vouched in force with no hand vouch, so it
    /// raises no `W0504`: where its Vouched rests on one guarantor, `W0508`
    /// says so ([`Semantics::rests_on_guarantors`]). A Stake one underwrite of
    /// the playbook would make a ward raises `W0509` in `W0504`'s place
    /// ([`Semantics::rests_on_a_planned_underwrite`]).
    fn rote_above_its_grade(
        &mut self,
        id: &str,
        rows_base: &str,
        index: usize,
        install: &pharmakos_proto::gp::v1::InstallRoteRow,
        at: &str,
    ) {
        let Some(rote) = install.rote.as_ref() else {
            return;
        };
        // A rote for a machine the build does not name is `E0516`'s, and
        // names no gun whose cards are skipped.
        let Some(gun) = pharmakos_sim::rote::Machine::from_wire(&rote.machine)
            .and_then(crate::arc::Gun::of_machine)
        else {
            return;
        };
        let facts = self.scope.holdfast(id);
        self.rote_above_commissioned(id, rows_base, index, rote, at, facts);
        if self.vouched_first(id) {
            return;
        }
        let above: Vec<u32> = rote
            .cards
            .iter()
            .zip(1_u32..)
            .filter(|(card, _)| card_needs_vouched(card))
            .map(|(_, place)| place)
            .collect();
        let Some(first) = above.first().copied() else {
            return;
        };
        let row_at = pointer::at(rows_base, index);
        let skipped = Skipped {
            id,
            install_at: pointer::child(&row_at, "install_rote"),
            beacon_at: pointer::child(&pointer::child(at, "beacon"), "beacon_id"),
            machines: strings::gun_crew(gun),
            first,
            count: above.len(),
            row_at: row_at.clone(),
        };
        if facts.warded {
            self.rests_on_guarantors(&skipped);
            return;
        }
        if self.rests_on_a_planned_underwrite(&skipped) {
            return;
        }
        let mut diag = Diag::new("W0504", pointer::child(&row_at, "install_rote"))
            .arg_text("id", id)
            .arg_word("machines", strings::gun_crew(gun))
            .arg("first", first)
            .arg("count", above.len())
            .related(pointer::child(&pointer::child(at, "beacon"), "beacon_id"));
        if facts.entered || self.scope.enters_at_once() {
            diag = diag.fix(
                "Vouch for the Stake first, in this visit",
                patch_add(&row_at, &vouch_row()),
                Applicability::MaybeIncorrect,
            );
        }
        self.out.emit(diag);
    }

    /// Each Proving House a row of a visit to `id` plans, warned where the
    /// Stake is below Vouched (`W0510`, through [`Self::house_below_vouched`]):
    /// an added Build target at a Build Stake (any other mandate is `E0503`'s),
    /// a Build mandate's targets set (`set_mandate`, which switches the Stake
    /// to Build), and a Build mandate's targets replaced at a Stake already on
    /// Build (`set_mandate_settings` edits a mandate's settings without
    /// switching to it, so at any other Stake it raises nothing this Push).
    fn houses_in_row(
        &mut self,
        id: &str,
        row: &pharmakos_proto::gp::v1::InterfaceRow,
        row_at: &str,
        at: &str,
        mandate: MandateKind,
    ) {
        let (arm, settings) = match row.row.as_ref() {
            Some(interface_row::Row::AddBuildTarget(add)) => {
                if mandate == MandateKind::Build
                    && let Some(target) = add.target.as_ref()
                    && is_house(target)
                {
                    let blueprint =
                        pointer::join(row_at, &["add_build_target", "target", "blueprint_id"]);
                    self.house_below_vouched(id, blueprint, row_at, at);
                }
                return;
            }
            Some(interface_row::Row::SetMandate(settings)) => ("set_mandate", settings),
            Some(interface_row::Row::SetMandateSettings(settings))
                if mandate == MandateKind::Build =>
            {
                ("set_mandate_settings", settings)
            }
            _ => return,
        };
        let Some(MandateArm::Build(build)) = settings.mandate.as_ref() else {
            return;
        };
        let targets = pointer::join(row_at, &[arm, "build", "targets"]);
        for index in houses(&build.targets) {
            let blueprint = pointer::child(&pointer::at(&targets, index), "blueprint_id");
            self.house_below_vouched(id, blueprint, row_at, at);
        }
    }

    /// `W0510` (M5's `study2`; `study.md` sections 3.2 and 4): a Build target
    /// of a visit to `id` that raises a Proving House at a Stake that will be
    /// below Vouched: the frozen snapshot's record holds no hand vouch there,
    /// the Stake is no ward, no row of the playbook vouches for it, nor any
    /// vouch at a beacon the file does not name (a selector), which may be
    /// this one, and no underwrite the playbook plans would make it a ward
    /// (an Unkeyed ward is Vouched in force, `holdfast::grade_in_force`). A Stake below Vouched is offline (section 3.2), so the
    /// House's run waits there and it earns no proof. The Ledger reads the
    /// visit's own rows and the record, never the Push, so a vouch written
    /// anywhere in the playbook quiets it: the House is finished long after
    /// the visit's rows commit. The Fix vouches first, in this visit, where a
    /// vouch can hold (the Ledger has entered the Stake).
    fn house_below_vouched(&mut self, id: &str, blueprint: String, row_at: &str, at: &str) {
        let facts = self.scope.holdfast(id);
        if facts.vouched || facts.warded || self.vouches.contains(id) || self.vouch_unnamed {
            return;
        }
        if (facts.entered || self.scope.enters_at_once()) && !self.planned_guarantors(id).is_empty()
        {
            return;
        }
        let mut diag = Diag::new("W0510", blueprint)
            .arg_text("id", id)
            .related(pointer::child(&pointer::child(at, "beacon"), "beacon_id"));
        if facts.entered || self.scope.enters_at_once() {
            diag = diag.fix(
                "Vouch for the Stake first, in this visit",
                patch_add(row_at, &vouch_row()),
                Applicability::MaybeIncorrect,
            );
        }
        self.out.emit(diag);
    }

    /// Whether `id` is sure to be vouched by hand before the row being walked
    /// runs: the frozen snapshot's record holds the vouch, an earlier row of
    /// this visit pressed it, or a vouch of an earlier route step reaches a
    /// route row with nothing stepping over it on the way
    /// (`Flow::bypassed`). A rule's response may run before any route step,
    /// so it counts the snapshot's record and its own visit alone.
    fn vouched_first(&self, id: &str) -> bool {
        let by_the_route = self.step.is_some_and(|here| {
            here.list == List::Route
                && self.route_vouches.iter().any(|(stake, step)| {
                    stake == id
                        && *step < here.index
                        && !self.flow.bypassed(List::Route, *step, here.index)
                })
        });
        self.scope.holdfast(id).vouched || self.visit_vouched.contains(id) || by_the_route
    }

    /// `E0521` and `W0506` (S4's slice 3; `holdfast.md`, section 13): a
    /// commission at a Stake where no hand vouch can come first fails in the
    /// Push (`not_vouched_by_hand`), since inherited trust never admits; and
    /// `E0523` and `W0507` (M4's `sur2`; section 7) the same of an
    /// underwrite, since a ward, which holds no hand vouch, is never
    /// underwritten.
    /// Refused when the record holds no vouch and either no vouch can hold
    /// there this round (the Ledger has not entered the Stake) or no row of
    /// this playbook vouches there; warned ("may") when a vouch row is
    /// written but is not sure to run first (it sits behind a `skip_if`, in a
    /// rule's response, or later), or one stands at a beacon the file does
    /// not name (a selector), which may be this Stake. Either carries a Fix
    /// that vouches first, in this visit, where a vouch can hold.
    fn needs_a_hand_vouch(
        &mut self,
        id: &str,
        rows_base: &str,
        index: usize,
        at: &str,
        kind: HandPress,
    ) {
        if self.vouched_first(id) {
            return;
        }
        let vouchable = self.scope.holdfast(id).entered || self.scope.enters_at_once();
        let written = self.vouches.contains(id) || self.vouch_unnamed;
        let (refused, warned) = match kind {
            HandPress::Commission => ("E0521", "W0506"),
            HandPress::Underwrite => ("E0523", "W0507"),
        };
        let (code, why) = match (vouchable, written) {
            (true, true) => (warned, ""),
            (true, false) => (refused, strings::NO_VOUCH_ROW),
            (false, _) => (refused, strings::NO_VOUCH_CAN_HOLD),
        };
        let row_at = pointer::at(rows_base, index);
        let mut diag = Diag::new(code, pointer::child(&row_at, "press"))
            .arg_text("id", id)
            .related(pointer::child(&pointer::child(at, "beacon"), "beacon_id"));
        if code == refused {
            diag = diag.arg_word("why", why);
        }
        if vouchable {
            diag = diag.fix(
                "Vouch for the Stake first, in this visit",
                patch_add(&row_at, &vouch_row()),
                Applicability::MaybeIncorrect,
            );
        }
        self.out.emit(diag);
    }

    /// `W0505` (S4's slice 3): a rote installed at a Stake where Commissioned
    /// is not in force at the frozen snapshot holds cards that need it (a
    /// card that marks or reads a mark). The Sentries there skip them while
    /// the Stake is not on the roll and joined by whole cable to another
    /// Stake on it, and read on down the list. The Ledger reads no ground and
    /// no cable, so it says "may": a commission or a cable laid in this Push
    /// may join the Stake before the row runs. No Fix: a join is a cable's
    /// and a press's, not one row's.
    fn rote_above_commissioned(
        &mut self,
        id: &str,
        rows_base: &str,
        index: usize,
        rote: &pharmakos_proto::gp::v1::Rote,
        at: &str,
        facts: crate::StakeHoldfast,
    ) {
        if facts.grade() >= pharmakos_sim::holdfast::Grade::Commissioned {
            return;
        }
        // As for `W0504`: a rote for no machine is `E0516`'s.
        let Some(gun) = pharmakos_sim::rote::Machine::from_wire(&rote.machine)
            .and_then(crate::arc::Gun::of_machine)
        else {
            return;
        };
        let above: Vec<u32> = rote
            .cards
            .iter()
            .zip(1_u32..)
            .filter(|(card, _)| card_needs_commissioned(card))
            .map(|(_, place)| place)
            .collect();
        let Some(first) = above.first().copied() else {
            return;
        };
        let row_at = pointer::at(rows_base, index);
        self.out.emit(
            Diag::new("W0505", pointer::child(&row_at, "install_rote"))
                .arg_text("id", id)
                .arg_word("machines", strings::gun_crew(gun))
                .arg("first", first)
                .arg("count", above.len())
                .related(pointer::child(&pointer::child(at, "beacon"), "beacon_id")),
        );
    }

    /// `W0508` (M4's `sur2`; `holdfast.md`, section 7): a rote's cards that
    /// need Vouched at a ward, whose Vouched rests on one guarantor. They run
    /// while it stands; if it falls, its wards drop to Unkeyed on the next
    /// tick and the guns there skip them. The view names the ward's
    /// guarantors ([`Scope::guarantors_of`]); under two or more it falls only
    /// when the last is gone, so the Ledger warns of one alone. The warning
    /// names the guarantor's Resonance Spire when the ward stands in its
    /// holding only by the ground the Spire grows. A second guarantor this
    /// playbook pledges silences it only where the pledge is sure to have
    /// run before the row: an earlier route step with nothing stepping over
    /// it on the way ([`Semantics::pledged_first`]), at a Stake
    /// [`Semantics::planned_guarantors`] counts. No Fix: a vouch by hand or a
    /// second guarantor is the player's choice of walk.
    fn rests_on_guarantors(&mut self, skipped: &Skipped<'_>) {
        let [guarantor] = self.scope.guarantors_of(skipped.id) else {
            return;
        };
        if self
            .planned_guarantors(skipped.id)
            .iter()
            .any(|planned| planned.as_str() != guarantor.as_str() && self.pledged_first(planned))
        {
            return;
        }
        let (spire, lost) = if self.held_only_by_a_spire(guarantor, skipped.id) {
            (strings::WARD_BY_SPIRE, strings::WARD_LOST_EITHER)
        } else {
            ("", strings::WARD_LOST_IT)
        };
        self.out.emit(
            Diag::new("W0508", skipped.install_at.clone())
                .arg_text("id", skipped.id)
                .arg_text("guarantor", guarantor)
                .arg_word("spire", spire)
                .arg_word("lost", lost)
                .arg_word("machines", skipped.machines)
                .arg("first", skipped.first)
                .arg("count", skipped.count)
                .related(skipped.beacon_at.clone()),
        );
    }

    /// `W0509` (M4's `sur2`; `holdfast.md`, section 7): a rote's cards that
    /// need Vouched at a Stake no hand vouch is sure to reach first, which
    /// one underwrite this playbook presses makes a ward. The Stake may be a
    /// ward (the Ledger has entered it, or the match enters at once), and
    /// one Stake [`Semantics::planned_guarantors`] counts covers it.
    /// [`Semantics::planned_guarantors`] reads the view's places and radii,
    /// the test `E0403` reads. A ward is worked out at a tick's end, so the
    /// cards are skipped until the tick after the pledge, and again if the
    /// guarantor falls. The warning stands in `W0504`'s place, and only where
    /// the pledge is one: under two, `W0504` still says the cards may be
    /// skipped when the row runs. Whether a row runs is the Push's, so the
    /// Ledger says "may".
    fn rests_on_a_planned_underwrite(&mut self, skipped: &Skipped<'_>) -> bool {
        let facts = self.scope.holdfast(skipped.id);
        if !(facts.entered || self.scope.enters_at_once()) {
            return false;
        }
        let planned = self.planned_guarantors(skipped.id);
        let [guarantor] = planned.as_slice() else {
            return false;
        };
        // The same Fix `W0504` carries: a vouch before the row makes the
        // cards the Stake's own, whatever becomes of the guarantor.
        let diag = Diag::new("W0509", skipped.install_at.clone())
            .arg_text("id", skipped.id)
            .arg_text("guarantor", guarantor.as_str())
            .arg_word("machines", skipped.machines)
            .arg("first", skipped.first)
            .arg("count", skipped.count)
            .related(skipped.beacon_at.clone())
            .fix(
                "Vouch for the Stake first, in this visit",
                patch_add(&skipped.row_at, &vouch_row()),
                Applicability::MaybeIncorrect,
            );
        self.out.emit(diag);
        true
    }

    /// The Stakes an underwrite of this playbook, named by its handle, would
    /// make guarantors of `id`: each one the press can work at (its record
    /// holds a hand vouch, or a row of the playbook vouches it where the
    /// Ledger has entered it, so a gone beacon's name, which holds no facts,
    /// is never one) whose holding takes `id`'s place by the view's places
    /// and radii. An underwrite at a selector names no guarantor and is not
    /// read.
    fn planned_guarantors(&self, id: &str) -> Vec<&String> {
        self.underwrites
            .iter()
            .filter(|guarantor| {
                let facts = self.scope.holdfast(guarantor);
                let known = self.scope.beacon(guarantor).is_some();
                guarantor.as_str() != id
                    && known
                    && (facts.vouched
                        || ((facts.entered || self.scope.enters_at_once())
                            && (self.vouches.contains(guarantor.as_str()) || self.vouch_unnamed)))
                    && self.holds(guarantor, id, Reach::AsTheViewHolds)
            })
            .collect()
    }

    /// Whether an underwrite at `id` is sure to have run before the row
    /// being walked: a press row of an earlier route step with no `skip_if`
    /// whose `on_fail` ends the route, with nothing stepping over it on the
    /// way (`Flow::bypassed`), as [`Semantics::vouched_first`] reads a vouch.
    /// A ward is worked out at the end of the tick its pledge commits in, so
    /// a pledge in the visit being walked is not yet one.
    fn pledged_first(&self, id: &str) -> bool {
        self.step.is_some_and(|here| {
            here.list == List::Route
                && self.route_underwrites.iter().any(|(stake, step)| {
                    stake == id
                        && *step < here.index
                        && !self.flow.bypassed(List::Route, *step, here.index)
                })
        })
    }

    /// Whether `holder`'s holding takes `stake`'s place, both of the seat's
    /// own beacons in the view: the squared distance between them within the
    /// holder's radius squared, at the radius the view holds for it or at the
    /// rules table's base.
    fn holds(&self, holder: &str, stake: &str, reach: Reach) -> bool {
        let (Some(holder), Some(stake)) = (self.scope.beacon(holder), self.scope.beacon(stake))
        else {
            return false;
        };
        if holder.side != Ownership::Own || stake.side != Ownership::Own {
            return false;
        }
        let radius = match reach {
            Reach::AsTheViewHolds => self.radius_of(Some(holder)),
            Reach::Base => self.radius_of(None),
        };
        squared_distance(&holder.at, &stake.at) <= squared(radius)
    }

    /// Whether `ward` stands in `guarantor`'s holding only by the ground a
    /// Resonance Spire grows it by: inside the radius the view holds, and
    /// outside the base.
    fn held_only_by_a_spire(&self, guarantor: &str, ward: &str) -> bool {
        self.scope.sphere_radius(guarantor).is_some()
            && self.holds(guarantor, ward, Reach::AsTheViewHolds)
            && !self.holds(guarantor, ward, Reach::Base)
    }

    /// `I0005` (S2's plan, decision 12): a move paced `AVOID_KNOWN_THREATS`
    /// prices the known threats, the armed enemies the seat sees when the step
    /// starts (`crates/sim/src/defend.rs`). The view carries sightings of
    /// other seats' beacons and commanders and no other enemy asset, so the
    /// note reads the one thing it holds that can be armed and seen now: an
    /// enemy beacon in live vision (age 0), whose core or structures may be
    /// armed. A commander carries no weapon, and an older sighting is not
    /// seen now, so neither counts. With none, the note says the move goes as
    /// `DIRECT` does unless an armed enemy is seen when it starts; it claims
    /// nothing about the units the view does not carry. It ranks nothing,
    /// prices no route and guesses at no threat the Push may bring (AGENTS.md
    /// section 3 rule 2).
    fn pace(&mut self, at: &str, entry: &Step) {
        let Some(step::Kind::Move(walk_to)) = entry.kind.as_ref() else {
            return;
        };
        let beacon_in_sight = self.scope.sightings().iter().any(|sighting| {
            sighting.age_ms == 0
                && match sighting.what {
                    Sighted::Beacon(_) => true,
                    Sighted::Commander(_) => false,
                }
        });
        if walk_to.pace == i32::from(Pace::AvoidKnownThreats) && !beacon_in_sight {
            self.out.emit(Diag::new(
                "I0005",
                pointer::child(&pointer::child(at, "move"), "pace"),
            ));
        }
    }
}

/// The licence a structure needs, by the sim's own table
/// ([`StructureKind::licence`]), with that licence's name in the string table;
/// `None` for a structure no licence covers (spec section 8; S3's plan, E4).
fn licence_of(kind: StructureKind) -> Option<(Licence, &'static str)> {
    let name = match kind {
        StructureKind::ResonanceSpire => strings::LICENCE_RESONANCE_SPIRE,
        StructureKind::SensorSpire => strings::LICENCE_SENSOR_SPIRE,
        StructureKind::RadioMast => strings::LICENCE_RADIO_MAST,
        StructureKind::Generator
        | StructureKind::Autocannon
        | StructureKind::Mortar
        | StructureKind::SurveyPost
        | StructureKind::Wall
        | StructureKind::Sentry
        | StructureKind::Cable
        | StructureKind::ProvingHouse => return None,
    };
    kind.licence().map(|licence| (licence, name))
}

/// Whether a card of a playbook's rote needs Vouched in force, by the sim's
/// own rule ([`pharmakos_sim::rote::Card::needs`], the higher of its
/// reading's and its action's). A card the structure stage refuses (no
/// reading or no action) needs nothing here.
fn card_needs_vouched(card: &pharmakos_proto::gp::v1::Card) -> bool {
    wire_card::sim_card(card)
        .is_some_and(|card| card.needs() == pharmakos_sim::holdfast::Grade::Vouched)
}

/// Whether the sim's card for `card` needs Commissioned (S4's slice 3): a
/// card that marks, or reads a mark.
fn card_needs_commissioned(card: &pharmakos_proto::gp::v1::Card) -> bool {
    wire_card::sim_card(card)
        .is_some_and(|card| card.needs() == pharmakos_sim::holdfast::Grade::Commissioned)
}

/// The sim's card for a playbook's card, as the compile reads it, or `None`
/// for one with no reading or no action.
pub(crate) fn sim_card(card: &pharmakos_proto::gp::v1::Card) -> Option<pharmakos_sim::rote::Card> {
    wire_card::sim_card(card)
}

/// The sim's card for a playbook's card, through the sim's one mapping
/// (`pharmakos_sim::rote::card_of`), which the compile reads too.
mod wire_card {
    /// The card, or `None` for one the structure stage refuses: no reading,
    /// no action, or a reading no machine that runs a rote reads (`E0522`).
    pub(super) fn sim_card(
        card: &pharmakos_proto::gp::v1::Card,
    ) -> Option<pharmakos_sim::rote::Card> {
        pharmakos_sim::rote::card_of(card).ok()
    }
}

/// The press kinds the Ledger reads.
#[derive(Clone, Copy)]
enum PressKind {
    Vouch,
    Commission,
    Underwrite,
}

/// The presses that need a hand vouch at their Stake, each with its own
/// refusal and warning ([`Semantics::needs_a_hand_vouch`]).
#[derive(Clone, Copy)]
enum HandPress {
    Commission,
    Underwrite,
}

/// Whether `press` is a row of `kind`.
fn is_press(press: pharmakos_proto::gp::v1::PressRow, kind: PressKind) -> bool {
    let wanted = match kind {
        PressKind::Vouch => pharmakos_proto::gp::v1::press_row::Kind::Vouch,
        PressKind::Commission => pharmakos_proto::gp::v1::press_row::Kind::Commission,
        PressKind::Underwrite => pharmakos_proto::gp::v1::press_row::Kind::Underwrite,
    };
    press.kind == i32::from(wanted)
}

/// Which radius [`Semantics::holds`] reads.
#[derive(Clone, Copy)]
enum Reach {
    /// The one the view holds for the beacon, grown by a Spire, or the base.
    AsTheViewHolds,
    /// The rules table's base.
    Base,
}

/// A rote's cards that need Vouched at a Stake with no hand vouch sure to
/// come first, for the warnings that say what they rest on (`W0504`,
/// `W0508`, `W0509`).
struct Skipped<'a> {
    /// The Stake.
    id: &'a str,
    /// The install row.
    install_at: String,
    /// The visit's beacon.
    beacon_at: String,
    /// The guns at the Stake that run the rote, in the string table's words.
    machines: &'static str,
    /// The first such card's place, from 1.
    first: u32,
    /// How many there are.
    count: usize,
    /// The install row's own pointer, where a Fix's vouch goes before it.
    row_at: String,
}

/// The blueprint of a Proving House (M5's `study0`).
const PROVING_HOUSE: &str = "proving_house";

/// Whether a Build target raises a Proving House.
fn is_house(target: &pharmakos_proto::gp::v1::BuildTarget) -> bool {
    target.blueprint_id == PROVING_HOUSE
}

/// The indices of the Build targets in `targets` that raise a Proving House.
fn houses(targets: &[pharmakos_proto::gp::v1::BuildTarget]) -> impl Iterator<Item = usize> + '_ {
    targets
        .iter()
        .enumerate()
        .filter(|(_, target)| is_house(target))
        .map(|(index, _)| index)
}

/// The press row a Fix adds: a vouch.
fn vouch_row() -> pharmakos_proto::json::Json {
    use pharmakos_proto::json::Json;
    Json::Object(vec![(
        String::from("press"),
        Json::Object(vec![(
            String::from("kind"),
            Json::String(String::from("VOUCH")),
        )]),
    )])
}

/// The blueprint a beacon holds one of (spec section 8: "one Resonance Spire
/// per beacon, because two spires interfere with each other").
const SPIRE: &str = "resonance_spire";

/// Which list a step is in, as a key: `None` for the route, the handler's
/// index for its body.
type ListKey = Option<usize>;

/// The step the walk is in, as `E0513` reads it, set by `entry` before the
/// step's own leaves.
#[derive(Clone, Copy)]
struct Here {
    list: List,
    index: usize,
    /// It has a `skip_if`, so it may not run.
    guarded: bool,
    /// Its `on_fail` ends the route, so when it fails nothing after it runs.
    aborts: bool,
}

/// A `recycle_structure` row at a beacon the visit names by its handle, for
/// `E0513`: it may recycle the Spire a queue there would otherwise meet.
struct Recycle {
    beacon: String,
    list: List,
    step: usize,
    row: usize,
}

/// The pass that finds every [`Recycle`] before the stage's own walk, since a
/// handler's may run before a route step the walk meets first.
struct Recycles<'a> {
    scope: &'a Scope,
    limits: &'a Limits,
    step: Option<(List, usize)>,
    found: Vec<Recycle>,
    /// Every Stake a vouch row of the playbook names by its handle, in any
    /// list, for `E0521` (S4's slice 3).
    vouches: std::collections::BTreeSet<String>,
    /// Whether a vouch row stands in a visit whose beacon the file does not
    /// name (a selector), which may vouch for any Stake.
    vouch_unnamed: bool,
    /// Every Stake an underwrite row of the playbook names by its handle, in
    /// any list, for `W0509` (M4's `sur2`).
    underwrites: std::collections::BTreeSet<String>,
    /// The holding of each Build target the playbook writes for a cable, by
    /// the cable's two ends' handles in ascending order, for `E0520`;
    /// `None` for one whose holder the view does not place.
    cable_holders: BTreeMap<[String; 2], Vec<Option<Holding>>>,
    /// Whether any row of the playbook queues a Resonance Spire, for
    /// `E0520`.
    queues_spire: bool,
}

impl Visit for Recycles<'_> {
    fn held_target(&mut self, _at: &str, target: &BuildTarget, holder: Holder<'_>) {
        if let Some((near, far)) = crate::network::cable_handles(target) {
            self.cable_holders
                .entry(ends_key(near, far))
                .or_default()
                .push(holding(self.scope, self.limits, holder));
        }
    }

    fn entry(&mut self, _at: &str, _entry: &Step, list: List, index: usize) {
        self.step = Some((list, index));
    }

    fn interface(&mut self, _at: &str, interface: &InterfaceStep) {
        let named = match interface
            .beacon
            .as_ref()
            .and_then(|beacon| beacon.r#ref.as_ref())
        {
            Some(beacon_ref::Ref::BeaconId(id)) => Some(id),
            _ => None,
        };
        for (row, held) in interface.rows.iter().enumerate() {
            match (held.row.as_ref(), named, self.step) {
                (Some(interface_row::Row::RecycleStructure(_)), Some(id), Some((list, step))) => {
                    self.found.push(Recycle {
                        beacon: id.clone(),
                        list,
                        step,
                        row,
                    });
                }
                (Some(interface_row::Row::QueueStructure(queue)), _, _)
                    if queue.blueprint_id == SPIRE =>
                {
                    self.queues_spire = true;
                }
                (Some(interface_row::Row::Press(press)), named, _)
                    if is_press(*press, PressKind::Vouch) =>
                {
                    match named {
                        Some(id) => {
                            self.vouches.insert(id.clone());
                        }
                        None => self.vouch_unnamed = true,
                    }
                }
                // An underwrite at a selector names no guarantor the Ledger
                // can place, so `W0509` reads only the named ones.
                (Some(interface_row::Row::Press(press)), Some(id), _)
                    if is_press(*press, PressKind::Underwrite) =>
                {
                    self.underwrites.insert(id.clone());
                }
                _ => {}
            }
        }
    }
}

/// Whether a `recycle_structure` row at `beacon` may run before the queue
/// at `to` in `list`, and after the one at `from` when it is given: a row
/// of another list may run at any time, and one of the same list when it
/// lies between the two (a jump only goes forward).
fn may_recycle(
    recycles: &[Recycle],
    beacon: &str,
    list: List,
    from: Option<(usize, usize)>,
    to: (usize, usize),
) -> bool {
    recycles.iter().any(|recycle| {
        let at = (recycle.step, recycle.row);
        recycle.beacon == beacon
            && (recycle.list != list || (at < to && from.is_none_or(|from| at > from)))
    })
}

/// One Spire queued earlier in a list, for `E0513`.
struct Queued {
    /// The pointer to its row.
    at: String,
    /// The step it is in.
    step: usize,
    /// Its row in the step's visit.
    row: usize,
    /// Whether it queued for certain if a later step in its list runs: no
    /// `skip_if`, and an `on_fail` that ends the route.
    certain: bool,
}

/// Where a list's steps can be stepped over, for `E0513`: the indices every
/// jump into the list lands on, and, for the route, whether a handler can
/// resume by skipping the step in flight.
struct Flow {
    route_targets: Vec<usize>,
    route_skippable: bool,
    body_targets: Vec<Vec<usize>>,
}

impl Flow {
    fn of(playbook: &Playbook, symbols: &Symbols) -> Flow {
        let mut flow = Flow {
            route_targets: Vec::new(),
            route_skippable: false,
            body_targets: Vec::new(),
        };
        let Some(declarative) = playbook.declarative.as_ref() else {
            return flow;
        };
        let jumps = |steps: &[Step], list: List| -> Vec<usize> {
            steps
                .iter()
                .filter_map(|entry| entry.on_fail.as_ref())
                .filter(|on_fail| on_fail.action() == Action::JumpForward)
                .filter_map(|on_fail| symbols.index_in(list, &on_fail.jump_to_label))
                .collect()
        };
        flow.route_targets = jumps(&declarative.route, List::Route);
        for (index, handler) in declarative.handlers.iter().enumerate() {
            flow.body_targets
                .push(jumps(&handler.body, List::Body(index)));
            match handler.resume() {
                Resume::SkipStep => flow.route_skippable = true,
                Resume::JumpForward => {
                    if let Some(target) = symbols.index_in(List::Route, &handler.resume_at_label) {
                        flow.route_targets.push(target);
                    }
                }
                _ => {}
            }
        }
        flow
    }

    /// Whether the step at `earlier` can be stepped over on the way to the
    /// step at `later` in `list`: a jump lands after the one and at or before
    /// the other, or, in the route, a handler can skip the step in flight.
    fn bypassed(&self, list: List, earlier: usize, later: usize) -> bool {
        let targets = match list {
            List::Route => {
                if self.route_skippable {
                    return true;
                }
                &self.route_targets
            }
            List::Body(handler) => match self.body_targets.get(handler) {
                Some(targets) => targets,
                // A body the walk names is a handler the playbook holds.
                None => return true,
            },
        };
        targets
            .iter()
            .any(|&target| target > earlier && target <= later)
    }
}

/// Whether a step's `on_fail` ends the route. An absent one reads as SKIP
/// (the register's S3-08), which does not.
fn ends_the_route(on_fail: Option<&OnFail>) -> bool {
    on_fail.is_some_and(|on_fail| on_fail.action() == Action::AbortRoute)
}

struct Semantics<'a> {
    scope: &'a Scope,
    limits: &'a Limits,
    symbols: &'a Symbols,
    out: &'a mut Builder,
    /// The step the walk is in.
    step: Option<Here>,
    /// The Spires queued so far at each beacon, by list, for `E0513`.
    spires: BTreeMap<(ListKey, String), Vec<Queued>>,
    /// Every `recycle_structure` row at a beacon named by its handle, for
    /// `E0513`.
    recycles: Vec<Recycle>,
    /// Every Stake a vouch row of the playbook names, from the pre-walk.
    vouches: std::collections::BTreeSet<String>,
    /// Whether a vouch row stands at a beacon the file does not name
    /// ([`Recycles::vouch_unnamed`]).
    vouch_unnamed: bool,
    /// Every Stake an underwrite row of the playbook names, from the
    /// pre-walk.
    underwrites: std::collections::BTreeSet<String>,
    /// The holdings of the playbook's cable targets, from the pre-walk.
    cable_holders: BTreeMap<[String; 2], Vec<Option<Holding>>>,
    /// Whether the playbook queues a Resonance Spire, from the pre-walk.
    queues_spire: bool,
    /// The cables `E0520` has judged, so each is judged once, at the first
    /// target that writes it.
    cables_told: std::collections::BTreeSet<[String; 2]>,
    /// Where each list's steps can be stepped over, for `E0513`.
    flow: Flow,
    /// The columns of the `place_beacon` voxel sites met so far, in file
    /// order, for `E0422`.
    sites: Vec<[i32; 2]>,
    /// Each vouch of the route that is sure to have committed once its step
    /// is passed, for `W0504`: its Stake and its step, a step with no
    /// `skip_if` whose `on_fail` ends the route, so a later step of the route
    /// runs only after the vouch has.
    route_vouches: Vec<(String, usize)>,
    /// The Stakes a press row earlier in the visit being walked vouches, for
    /// `W0504`: rows commit in order and a failed row fails the step, so an
    /// install row after one runs only once the vouch has.
    visit_vouched: std::collections::BTreeSet<String>,
    /// Each underwrite of the route sure to have committed once its step is
    /// passed, for `W0508`, as [`Semantics::route_vouches`] holds vouches.
    route_underwrites: Vec<(String, usize)>,
    /// The seat's Stakes that report to it, or may once a cable being laid is
    /// whole, for `W0721`; worked out at the first target that asks.
    heard: Option<std::collections::BTreeSet<String>>,
    /// The Attack targets `W0724` has been said of, so it is said once for
    /// each, at the first row that names it.
    rumours_told: std::collections::BTreeSet<Quarry>,
}

/// What an Attack target asks for, as `W0724` counts targets.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Quarry {
    /// The beacon or the commander the file names.
    Named(Sighted),
    /// The nearest known enemy beacon.
    NearestBeacon,
    /// The nearest enemy commander.
    NearestCommander,
}

/// Whether the seat holds a look among `candidates` and no confirmed one of
/// any of them, for `W0724` on a target the sim chooses. It counts words and
/// ranks nothing.
fn only_rumours<'a>(scope: &Scope, mut candidates: impl Iterator<Item = &'a Sighting>) -> bool {
    candidates
        .next()
        .is_some_and(|first| scope.only_unconfirmed(&first.what))
        && candidates.all(|seen| scope.only_unconfirmed(&seen.what))
}

/// The Stake that speaks for the seat, as the sim chooses it: its own standing
/// Stake with the lowest number, which is its core while that stands. The view
/// also lists the names of Stakes that are gone, `b_00` among them once the
/// core has fallen, and none of those speaks ([`Scope::gone`]). A handle is
/// `b_` and the number, two digits or more, so the shorter handle is the lower
/// number and handles of one length compare as they are written.
fn speaker(scope: &Scope) -> Option<&str> {
    scope
        .own_beacons()
        .filter(|known| !scope.gone(&known.beacon_id))
        .map(|known| known.beacon_id.as_str())
        .min_by_key(|id| (id.len(), *id))
}

/// Every one of the seat's own standing Stakes joined to `speaker` by cable:
/// one the view was told is whole, or one a Build target of the view's or of
/// the file (`written`, by its two ends) lays.
fn joined_to(
    speaker: &str,
    scope: &Scope,
    written: &BTreeMap<[String; 2], Vec<Option<Holding>>>,
) -> std::collections::BTreeSet<String> {
    let mut joins: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut join = |one, other| {
        joins.entry(one).or_default().push(other);
        joins.entry(other).or_default().push(one);
    };
    for cable in scope.cables() {
        if cable.whole || !cable.laid_by.is_empty() {
            join(cable.from.as_str(), cable.to.as_str());
        }
    }
    for [one, other] in written.keys() {
        join(one.as_str(), other.as_str());
    }
    let own = |id: &str| {
        scope
            .beacon(id)
            .is_some_and(|known| known.side == Ownership::Own)
            && !scope.gone(id)
    };
    let mut heard = std::collections::BTreeSet::from([speaker.to_owned()]);
    let mut next = vec![speaker];
    // Each Stake is taken up once, so the walk is bounded by the seat's Stakes
    // and the cables it reads.
    while let Some(stake) = next.pop() {
        for other in joins.get(stake).into_iter().flatten() {
            if own(other) && heard.insert((*other).to_owned()) {
                next.push(other);
            }
        }
    }
    heard
}

impl Visit for Semantics<'_> {
    /// `E0421` (S3's `vfy6`): an enemy beacon's handle in a slot that names
    /// one of the seat's own beacons. Since S3-04 the view holds the enemy
    /// beacons the seat sighted, so a handle there resolves here and nothing
    /// else refused it; the sim compiles it to `BeaconSpec::Foreign`, which
    /// resolves to nothing, and the step fails `no_target` at run time. An
    /// Attack target is the one slot an enemy beacon stands in, and an
    /// `interface` step's beacon and a protect list's are `E0405`'s and
    /// `E0414`'s already.
    fn beacon(&mut self, at: &str, reference: &BeaconRef, slot: BeaconSlot) {
        let BeaconSlot::Own(role) = slot else {
            return;
        };
        let Some(beacon_ref::Ref::BeaconId(id)) = reference.r#ref.as_ref() else {
            return;
        };
        if self
            .scope
            .beacon(id)
            .is_some_and(|known| known.side == Ownership::EnemyKnown)
        {
            self.out.emit(
                Diag::new("E0421", pointer::child(at, "beacon_id"))
                    .arg_text("id", id)
                    .arg_word("role", role),
            );
        }
    }

    fn entry(&mut self, at: &str, entry: &Step, list: List, index: usize) {
        self.step = Some(Here {
            list,
            index,
            guarded: entry.skip_if.is_some(),
            aborts: ends_the_route(entry.on_fail.as_ref()),
        });
        self.jump(at, entry, list, index);
        self.waits(at, entry);
        self.pace(at, entry);
        if let Some(step::Kind::PlaceBeacon(place)) = entry.kind.as_ref()
            && let Some(initial) = place.initial.as_ref()
            && initial.kin_tag == i32::from(kin_tag_row::Tagging::On)
        {
            let tag_at = pointer::join(at, &["place_beacon", "initial", "kin_tag"]);
            self.kin_tag_held(tag_at.clone(), patch_remove(&tag_at));
        }
        if let Some(step::Kind::PlaceBeacon(place)) = entry.kind.as_ref()
            && let Some(MandateArm::Build(build)) = place
                .initial
                .as_ref()
                .and_then(|initial| initial.mandate.as_ref())
                .and_then(|mandate| mandate.mandate.as_ref())
            // A vouch at a selector may name the new Stake, but holds this
            // Push only where the Ledger enters a placed Stake at once.
            && !(self.scope.enters_at_once() && self.vouch_unnamed)
        {
            let targets = pointer::join(
                at,
                &["place_beacon", "initial", "mandate", "build", "targets"],
            );
            for index in houses(&build.targets) {
                self.out.emit(Diag::new(
                    "W0511",
                    pointer::child(&pointer::at(&targets, index), "blueprint_id"),
                ));
            }
        }
    }

    fn interface(&mut self, at: &str, interface: &InterfaceStep) {
        self.visit_vouched.clear();
        self.licences(at, interface);
        self.algs(at, interface);
        self.kin_tags(at, interface);
        self.turns(at, interface);
        self.recycles(at, interface);
        self.tampered_machines(at, interface);
        let Some(target) = interface.beacon.as_ref() else {
            return;
        };
        let Some(beacon_ref::Ref::BeaconId(id)) = target.r#ref.as_ref() else {
            // A selector is late-bound: what it picks is not known until the
            // step starts, so nothing here can judge it (spec section 10),
            // but that it picks one of the seat's own.
            if target.r#ref.is_some() {
                self.tampers_at_its_own(at, interface, strings::TAMPER_AT_A_SELECTOR);
            }
            return;
        };
        let Some(known) = self.scope.beacon(id) else {
            // Unknown to the seat: `E0401` from the resolve stage already says
            // so, and saying it twice helps nobody.
            return;
        };
        if known.side == Ownership::EnemyKnown {
            self.visits_an_enemy(at, interface, id);
            return;
        }
        self.tampers_at_its_own(at, interface, strings::TAMPER_AT_YOUR_OWN);
        self.one_spire(at, interface, known);
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let row_at = pointer::at(&rows_base, index);
            match row.row.as_ref() {
                Some(interface_row::Row::Recycle(_)) if known.is_core => {
                    self.out.emit(
                        Diag::new("E0504", pointer::child(&row_at, "recycle"))
                            .arg_text("id", id)
                            .related(pointer::child(&pointer::child(at, "beacon"), "beacon_id")),
                    );
                }
                // S4's slice 2: a vouch at a Stake the Ledger has not
                // entered can never work in this Push, since the Ledger
                // enters only at a settlement; the sim fails it with
                // `not_entered` (`holdfast.md`, section 13).
                Some(interface_row::Row::Press(press))
                    if is_press(*press, PressKind::Vouch)
                        && !self.scope.enters_at_once()
                        && !self.scope.holdfast(id).entered
                        // A vouch the record already holds commits and changes
                        // nothing, entered or not (the sim's `commit_press`).
                        && !self.scope.holdfast(id).vouched =>
                {
                    self.out.emit(
                        Diag::new("E0517", pointer::child(&row_at, "press"))
                            .arg_text("id", id)
                            .related(pointer::child(&pointer::child(at, "beacon"), "beacon_id")),
                    );
                }
                Some(interface_row::Row::Press(press))
                    if is_press(*press, PressKind::Commission) =>
                {
                    self.needs_a_hand_vouch(id, &rows_base, index, at, HandPress::Commission);
                }
                Some(interface_row::Row::Press(press))
                    if is_press(*press, PressKind::Underwrite) =>
                {
                    self.needs_a_hand_vouch(id, &rows_base, index, at, HandPress::Underwrite);
                    if let Some(here) = self.step
                        && here.list == List::Route
                        && !here.guarded
                        && here.aborts
                    {
                        self.route_underwrites.push((id.clone(), here.index));
                    }
                }
                Some(interface_row::Row::Press(press)) if is_press(*press, PressKind::Vouch) => {
                    // Entered, so the vouch holds once the row commits.
                    self.visit_vouched.insert(id.clone());
                    if let Some(here) = self.step
                        && here.list == List::Route
                        && !here.guarded
                        && here.aborts
                    {
                        self.route_vouches.push((id.clone(), here.index));
                    }
                }
                Some(interface_row::Row::InstallRote(install)) => {
                    self.rote_above_its_grade(id, &rows_base, index, install, at);
                }
                Some(interface_row::Row::AddBuildTarget(_))
                    if known.mandate != MandateKind::Build =>
                {
                    self.out.emit(
                        Diag::new("E0503", pointer::child(&row_at, "add_build_target"))
                            .arg_text("id", id)
                            .arg("mandate", known.mandate.as_str_name())
                            .related(pointer::child(&pointer::child(at, "beacon"), "beacon_id")),
                    );
                }
                _ => {}
            }
            self.houses_in_row(id, row, &row_at, at, known.mandate);
        }
    }

    fn place_site(&mut self, at: &str, site: &Location) {
        let Some(location::Place::Voxel(voxel)) = site.place.as_ref() else {
            // A site given as a beacon anchor is that beacon's own place, which
            // is inside its own sphere by construction.
            return;
        };
        if !self.in_bounds(voxel) {
            // `E0402` already says the voxel is off the map.
            return;
        }
        self.one_building(at, voxel, strings::SITE_FAILS);
        self.sites.push([voxel.x, voxel.y]);
        if self.scope.own_beacons().next().is_none() {
            // The seat knows no beacon of its own, so there is no sphere to test
            // against. A seat always has a core, so this is a scope the gateway
            // could only build before a match starts.
            return;
        }
        let inside = self.scope.own_beacons().any(|beacon| {
            squared_distance(&beacon.at, voxel) <= squared(self.radius_of(Some(beacon)))
        });
        if !inside {
            self.out.emit(
                Diag::new("E0403", pointer::child(at, "voxel"))
                    .arg("x", voxel.x)
                    .arg("y", voxel.y)
                    .arg("z", voxel.z)
                    .map_ref(*voxel),
            );
        }
    }

    fn voxel(&mut self, at: &str, voxel: &Voxel) {
        if self.in_bounds(voxel) {
            return;
        }
        let [sx, sy, sz] = self.limits.map_size();
        self.out.emit(
            Diag::new("E0402", at)
                .arg("x", voxel.x)
                .arg("y", voxel.y)
                .arg("z", voxel.z)
                .arg("sx", sx)
                .arg("sy", sy)
                .arg("sz", sz)
                .map_ref(*voxel),
        );
    }

    fn filter(&mut self, at: &str, filter: &BeaconFilter) {
        // `gp.v1.BeaconFilter`: "An enemy beacon carries none of your tags, so a
        // tag filter and ENEMY_KNOWN together select nothing — a verifier
        // warning, not an error."
        if filter.side() == Side::EnemyKnown && !filter.tags.is_empty() {
            self.out.emit(
                Diag::new("E0404", at)
                    .related(pointer::child(at, "tags"))
                    .fix(
                        "Drop the tag filter",
                        patch_remove(&pointer::child(at, "tags")),
                        Applicability::MaybeIncorrect,
                    ),
            );
        }
    }

    fn area(&mut self, at: &str, area: &Area, _of: AreaOf) {
        let (Some(low), Some(high)) = (area.min.as_ref(), area.max.as_ref()) else {
            // A half-written area is `E0101`'s business, not this check's.
            return;
        };
        if low.x <= high.x && low.y <= high.y && low.z <= high.z {
            return;
        }
        self.out.emit(
            Diag::new("E0406", at)
                .arg("minx", low.x)
                .arg("miny", low.y)
                .arg("minz", low.z)
                .arg("maxx", high.x)
                .arg("maxy", high.y)
                .arg("maxz", high.z)
                .map_ref(*low)
                .map_ref(*high),
        );
    }

    fn location(&mut self, at: &str, place: &Location, slot: Slot<'_>) {
        let Some(location::Place::On(feature)) = place.place.as_ref() else {
            return;
        };
        let deploy = match slot {
            Slot::BuildAnchor { deploy } => deploy,
            Slot::RemoveAnchor => None,
            // `E0408` from the structure stage: `on` cannot stand here at all.
            Slot::PlaceSite | Slot::Elsewhere | Slot::Broadcast | Slot::CableEnd => return,
        };
        let Some(chosen) = feature.r#ref.as_ref() else {
            return;
        };
        let removing = matches!(slot, Slot::RemoveAnchor);
        let what = match chosen {
            // A description under remove_build_target is `E0410` already.
            feature_ref::Ref::Seam(_) if !removing => Said::from(strings::SEAM_PICK),
            feature_ref::Ref::FeatureId(id) if self.is_seam(id) => {
                pharmakos_proto::said!("`{}`", quoted(id))
            }
            feature_ref::Ref::Covered(_)
                if deploy.is_some_and(|cover| self.names_a_seam(cover)) =>
            {
                Said::from(strings::COVERED_SEAM)
            }
            _ => return,
        };
        self.out.emit(
            Diag::new(
                "E0413",
                pointer::child(&pointer::child(at, "on"), arm_name(chosen)),
            )
            .arg("what", what),
        );
    }

    fn mandate(
        &mut self,
        at: &str,
        settings: &MandateSettings,
        carrier: Carrier,
        holder: Holder<'_>,
    ) {
        if settings.mandate.is_none() {
            self.out.emit(Diag::new("E0502", at));
        }
        // An omitted count has nothing to check; a written 0 fields no scout
        // (decisions-log item 184 (3)).
        if let Some(mandate_settings::Mandate::Survey(survey)) = settings.mandate.as_ref()
            && let Some(scouts) = survey.scout_count
        {
            self.scouts(&pointer::child(at, "survey"), "scout_count", scouts);
        }
        match settings.mandate.as_ref() {
            Some(mandate_settings::Mandate::Defend(defend)) => {
                self.defend(&pointer::child(at, "defend"), defend);
            }
            Some(mandate_settings::Mandate::Attack(attack)) => {
                self.attack(&pointer::child(at, "attack"), attack, carrier, holder);
            }
            _ => {}
        }
        // An omitted threshold has nothing to check; a written 0 is retreat
        // off (decisions-log item 177 (3)).
        if let Some(pct) = settings.retreat_hp_pct {
            self.percent(at, "retreat_hp_pct", pct);
        }
        // An omitted threshold has nothing to check (S3's plan, task `con5b`).
        if let Some(mandate_settings::Mandate::Build(build)) = settings.mandate.as_ref()
            && let Some(threshold) = build.repair_threshold_pct
        {
            self.percent(
                &pointer::child(at, "build"),
                "repair_threshold_pct",
                threshold,
            );
        }
    }

    fn held_target(&mut self, at: &str, target: &BuildTarget, holder: Holder<'_>) {
        self.anchor_sphere(at, target, holder);
        self.cable_holding(at, target);
        self.wall_sphere(at, target, holder);
        if let Some(Location {
            place: Some(location::Place::Voxel(voxel)),
        }) = target.anchor.as_ref()
            && self.in_bounds(voxel)
        {
            self.one_building(&pointer::child(at, "anchor"), voxel, strings::TARGET_WAITS);
        }
    }

    fn build_target(&mut self, at: &str, target: &BuildTarget) {
        if target.rotation_quarter_turns <= 3 {
            return;
        }
        let at_field = pointer::child(at, "rotation_quarter_turns");
        self.out.emit(
            Diag::new("E0505", at_field.clone())
                .arg("found", target.rotation_quarter_turns)
                .fix(
                    "Bring the rotation into range",
                    patch_replace(&at_field, &number(target.rotation_quarter_turns % 4)),
                    Applicability::MaybeIncorrect,
                ),
        );
    }
}

impl Semantics<'_> {
    /// `E0422` (decisions-log item 246): one building stands on a column, so
    /// `voxel`, a Build target's anchor or a `place_beacon` site, cannot
    /// stand on the column of one of the seat's own beacons the view shows,
    /// or of a site this playbook places one at earlier in the file. The
    /// seat's own facts only: another seat's buildings, and the seat's own
    /// structures, are the Push's to find, and the Ledger sees no terrain
    /// (items 243 (5) and 146 (4)). `then` says what follows.
    fn one_building(&mut self, at: &str, voxel: &Voxel, then: &'static str) {
        let column = [voxel.x, voxel.y];
        let what = if let Some(beacon) = self
            .scope
            .own_beacons()
            .find(|beacon| [beacon.at.x, beacon.at.y] == column)
        {
            pharmakos_proto::said!("your beacon `{}` stands", quoted(&beacon.beacon_id))
        } else if self.sites.contains(&column) {
            Said::from(strings::BEACON_THIS_PLAYBOOK_PLACES)
        } else {
            return;
        };
        self.out.emit(
            Diag::new("E0422", pointer::child(at, "voxel"))
                .arg("what", what)
                .arg("x", voxel.x)
                .arg("y", voxel.y)
                .arg("then", then)
                .map_ref(*voxel),
        );
    }

    /// S2's Defend settings against the seat's view: a protect list names the
    /// seat's own beacons (`E0414`), and a picket is as many scouts as a
    /// beacon holds (`E0508`, as Survey's count).
    fn defend(&mut self, at: &str, defend: &DefendSettings) {
        let protect_at = pointer::child(at, "protect");
        for (index, entry) in defend.protect.iter().enumerate() {
            let Some(protected_asset::Asset::Beacon(beacon)) = entry.asset.as_ref() else {
                continue;
            };
            let Some(beacon_ref::Ref::BeaconId(id)) = beacon.r#ref.as_ref() else {
                continue;
            };
            if let Some(known) = self.scope.beacon(id)
                && known.side == Ownership::EnemyKnown
            {
                self.out.emit(
                    Diag::new(
                        "E0414",
                        pointer::child(
                            &pointer::child(&pointer::at(&protect_at, index), "beacon"),
                            "beacon_id",
                        ),
                    )
                    .arg_text("id", id)
                    .arg("side", strings::SIDE_ENEMY)
                    .arg("role", strings::ROLE_PROTECT)
                    .arg("wanted", strings::WANTED_OWN),
                );
            }
        }
        if let Some(pickets) = defend.picket_scouts {
            // The picket's ceiling is Defend's own byte column (the sim's
            // `DefendSettings::pickets`, S2's `dfnd`; register S2-18).
            self.scouts(at, "picket_scouts", pickets);
        }
    }

    /// S2's Attack target against the seat's view: a handle names an enemy
    /// beacon (`E0414`); a target named by its handle rests on a sighting
    /// (`E0418`), warned when it is older than the reach window (`W0720`,
    /// decisions-log item 355 (1): a Stake stands still, so a raid goes on an
    /// old look of one and decides on arrival); one seat's commander rests on
    /// a sighting inside the reach window (`E0418`), since a commander moves;
    /// the enemy commander with no seat named qualifies without one, with a
    /// warning (`W0708`), because the sim chooses it at launch and holds the
    /// force until a fresh sighting exists. The nearest known enemy beacon
    /// (S2's `atk2`) is chosen at launch from every enemy beacon the seat
    /// remembers, whatever the look's age, so it qualifies with or without
    /// one, and is warned without one (`W0709`) or when the freshest is older
    /// than the window (`W0720`). A target the sim chooses at a Stake that
    /// does not report to the seat is chosen from what that Stake's own group
    /// knows, so it is warned of that instead (`W0721`;
    /// [`Semantics::hears_alone`]). Where the seat was told of a look later
    /// than it was taken, the words give both times, and only the look's own
    /// is compared (`docs/design/sensing.md`, section 7).
    ///
    /// **A look's word bars nothing** (the same, section 3.3), so a target the
    /// seat holds only unconfirmed looks of qualifies as any other, and is
    /// warned of (`W0724`; M8's `rumour0`): a fact of its own, said beside
    /// whatever the look's age raises ([`Semantics::rumour`]).
    ///
    /// **Freshness is a plan-time test** (spec section 6: "Freshness is a
    /// qualification test at plan time only; the target is pinned at the
    /// seal"), and spec section 10 takes it from the seat's one reach window.
    /// The check reads the sightings' ages and compares them with the window:
    /// it never ranks a sighting, never guesses where an asset went since, and
    /// never models an enemy (AGENTS.md section 3 rule 2). A selector target
    /// is chosen in the sim when its force launches, from the seat's looks
    /// then (a commander's inside the window, a beacon's of any age since M7's
    /// `reach1`), so here it is only warned of; a voxel target rests on no
    /// sighting.
    fn attack(&mut self, at: &str, attack: &AttackSettings, carrier: Carrier, holder: Holder<'_>) {
        let Some(target) = attack.target.as_ref() else {
            return;
        };
        let target_at = pointer::child(at, "target");
        let window = i64::from(self.limits.reach_memory_ms());
        match target.target.as_ref() {
            Some(attack_target::Target::Beacon(beacon)) => {
                let Some(beacon_ref::Ref::BeaconId(id)) = beacon.r#ref.as_ref() else {
                    self.nearest_known_beacon(beacon, &target_at, window, carrier, holder);
                    return;
                };
                let here = pointer::child(&pointer::child(&target_at, "beacon"), "beacon_id");
                let Some(known) = self.scope.beacon(id) else {
                    // `E0401` from the resolve stage.
                    return;
                };
                if known.side == Ownership::Own {
                    self.out.emit(
                        Diag::new("E0414", here)
                            .arg_text("id", id)
                            .arg("side", strings::SIDE_OWN)
                            .arg("role", strings::ROLE_ATTACK_TARGET)
                            .arg("wanted", strings::WANTED_ENEMY),
                    );
                    return;
                }
                let freshest = self.scope.beacon_sighting(id);
                match freshest {
                    None => self.out.emit(
                        Diag::new("E0418", here.clone())
                            .arg("what", strings::never_sighted(id))
                            .arg("max", window)
                            .map_ref(known.at),
                    ),
                    // A Stake stands still: a raid may go on any remembered
                    // look of one, warned of its age (item 355 (1)); it goes
                    // where the Stake was seen and decides there.
                    Some(sighting) if i64::from(sighting.age_ms) > window => self.out.emit(
                        Diag::new("W0720", here.clone())
                            .arg("what", strings::id_sighted_ago(id, self.ages(sighting)))
                            .arg("max", window)
                            .map_ref(sighting.at),
                    ),
                    Some(_) => {}
                }
                self.named_rumour(here, freshest, strings::stake_named(id));
            }
            Some(attack_target::Target::EnemyCommander(commander)) => {
                let here = pointer::child(&target_at, "enemy_commander");
                self.attack_commander(here, commander.seat, window, carrier, holder);
            }
            Some(attack_target::Target::Voxel(_)) | None => {}
        }
    }

    /// [`Semantics::attack`] on an enemy commander, `named` by its seat or
    /// left unset for the nearest.
    fn attack_commander(
        &mut self,
        here: String,
        named: Option<u32>,
        window: i64,
        carrier: Carrier,
        holder: Holder<'_>,
    ) {
        // The owner's answer of 2026-10-26: unset, the target hunts the
        // nearest enemy commander the seat has a fresh sighting of at launch,
        // so it qualifies with or without one (below); set, that seat's
        // commander only, and never the playbook's own seat or one past any
        // match's (E0419). An age is compared and nothing is ranked: which
        // commander is nearest is the sim's, at launch.
        if let Some(seat) = named {
            let why = if seat == u32::from(self.scope.seat().raw()) {
                Some(strings::SEAT_IS_OWN)
            } else if u8::try_from(seat).is_err() {
                Some(strings::SEAT_PAST_ANY_MATCH)
            } else {
                None
            };
            if let Some(why) = why {
                self.out.emit(
                    Diag::new("E0419", pointer::child(&here, "seat"))
                        .arg("seat", seat)
                        .arg("why", why),
                );
                return;
            }
        }
        let freshest = self
            .scope
            .commander_sightings()
            .filter(|seen| match (named, &seen.what) {
                (Some(seat), crate::Sighted::Commander(of)) => u32::from(of.raw()) == seat,
                (None, _) => true,
                (Some(_), crate::Sighted::Beacon(_)) => false,
            })
            .min_by_key(|seen| seen.age_ms);
        let (never, subject) = match named {
            Some(seat) => (
                strings::commander_never_sighted(seat),
                strings::seats_commander(seat),
            ),
            None => (
                Said::from(strings::NO_COMMANDER_SIGHTED),
                Said::from(strings::THE_ENEMY_COMMANDER),
            ),
        };
        // Set, a seat with no fresh sighting is refused (`E0418`): the file
        // names one commander, and the seat has not seen it. Unset, the
        // owner's ruling of 2026-10-27 (S2's `vfy4`): the target is the
        // nearest fresh sighting *at launch*, and the sim holds the force,
        // counted, until one exists, so the file qualifies and says so
        // (`W0708`). Same ages, same window; only the severity differs.
        let code = if named.is_some() { "E0418" } else { "W0708" };
        match freshest {
            None => self.out.emit(
                Diag::new(code, here.clone())
                    .arg("what", never)
                    .arg("max", window),
            ),
            Some(sighting) if i64::from(sighting.age_ms) > window => self.out.emit(
                Diag::new(code, here.clone())
                    .arg("what", strings::sighted_ago(subject, self.ages(sighting)))
                    .arg("max", window)
                    .map_ref(sighting.at),
            ),
            Some(_) => {}
        }
        match named {
            Some(seat) => self.named_rumour(here, freshest, strings::seats_commander(seat)),
            None => self.nearest_commander(here, window, carrier, holder),
        }
    }

    /// The nearest enemy commander, whose own looks `W0708` has judged:
    /// `W0721` beside it at a Stake that does not report to the seat, since the
    /// sim reads the group's looks there and not the seat's; and otherwise
    /// `W0724` when every look the sim may choose from is unconfirmed. A
    /// commander moves, so those are the looks inside the reach window; with
    /// none, the force waits for a later one, and `W0708` says so.
    fn nearest_commander(
        &mut self,
        here: String,
        window: i64,
        carrier: Carrier,
        holder: Holder<'_>,
    ) {
        if let Some(stake) = self.hears_alone(carrier, holder) {
            self.out.emit(
                Diag::new("W0721", here)
                    .arg("stake", stake)
                    .arg("target", strings::THE_NEAREST_ENEMY_COMMANDER)
                    .arg("known", strings::KNOWS_A_COMMANDER_SEEN_RECENTLY),
            );
            return;
        }
        let scope = self.scope;
        let candidates = scope
            .commander_sightings()
            .filter(|seen| i64::from(seen.age_ms) <= window);
        if only_rumours(scope, candidates) {
            self.rumour(
                here,
                Quarry::NearestCommander,
                strings::ANY_ENEMY_COMMANDER_SEEN_RECENTLY,
                None,
            );
        }
    }

    /// `W0724` for a target the file names, given the seat's look of it if it
    /// holds one: when it holds only unconfirmed ones, whatever their age.
    fn named_rumour(&mut self, here: String, look: Option<&Sighting>, target: Said) {
        let Some(look) = look else { return };
        if self.scope.only_unconfirmed(&look.what) {
            let quarry = Quarry::Named(look.what.clone());
            self.rumour(here, quarry, target, Some(look.at));
        }
    }

    /// `W0724` (M8's `rumour0`), once for one target however many rows name
    /// it. It says that the look is unconfirmed and never why: which Stake told
    /// it, whether that one stands below Vouched or is in doubt, and whether it came
    /// by radio are not in the view. No Fix: whom to raid, and whether to look again first, are the
    /// player's.
    fn rumour(&mut self, here: String, quarry: Quarry, target: impl Into<Said>, at: Option<Voxel>) {
        if !self.rumours_told.insert(quarry) {
            return;
        }
        let diag = Diag::new("W0724", here).arg("target", target);
        self.out.emit(match at {
            Some(at) => diag.map_ref(at),
            None => diag,
        });
    }

    /// How long ago the seat's look `sighting` was taken, and how long ago the
    /// seat was told of it where that is later.
    fn ages(&self, sighting: &Sighting) -> strings::Ages {
        strings::Ages {
            seen_ms: sighting.age_ms,
            told_ms: self.scope.told_age_ms(sighting),
        }
    }

    /// The Stake a settings block is set at, for `W0721`, when it does not
    /// report to the seat, so the sim chooses its Attack target from what its
    /// own group of Stakes knows (M7's `sense2a`; `docs/design/sensing.md`,
    /// sections 3.1 and 4): `None` for one that does, or that the file does
    /// not name, and for the name of a Stake that is gone, where no raid is
    /// set and no cable would change anything.
    ///
    /// The groups are read from the view as the sim makes them
    /// (`World::regroup`): standing Stakes joined by whole cable are one, and
    /// the seat's is the one its lowest-numbered of them is in. A cable not whole
    /// that a Build target of the view's or of this file lays may be whole
    /// before the raid launches, so it joins too and the check stays silent,
    /// as `network.rs` reads a cable. The view tells the seat its own Stakes
    /// and whether its own cables are whole, and nothing more is read, so
    /// neither the warning nor its words tell what a group cut off from the
    /// seat knows.
    ///
    /// A Stake the file places is joined to nothing, since no cable target can
    /// name it, so it is always a group of its own.
    fn hears_alone(&mut self, carrier: Carrier, holder: Holder<'_>) -> Option<Said> {
        let speaker = speaker(self.scope)?;
        if carrier == Carrier::Initial {
            return Some(Said::from(strings::THE_STAKE_PLACED));
        }
        let Holder::Visited(reference) = holder else {
            return None;
        };
        let Some(beacon_ref::Ref::BeaconId(id)) = reference.r#ref.as_ref() else {
            return None;
        };
        if self.scope.beacon(id)?.side != Ownership::Own || self.scope.gone(id) {
            return None;
        }
        let heard = self
            .heard
            .get_or_insert_with(|| joined_to(speaker, self.scope, &self.cable_holders));
        (!heard.contains(id)).then(|| strings::stake_named(id))
    }

    /// The nearest known enemy beacon as an Attack target (S2's `atk2`):
    /// `W0709` when the seat remembers no enemy beacon, and `W0720` when its
    /// freshest look of one is older than the reach window (M7's `reach1`);
    /// and `W0721` in place of both at a Stake that does not report to the
    /// seat (M7's `sense2a`). Beside either age, `W0724` when every look the
    /// seat holds of an enemy beacon is unconfirmed (M8's `rumour0`), naming
    /// none and placing none on the map, since which is nearest is the sim's.
    /// Any other selector says nothing here.
    ///
    /// Advice, on the looks the sim chooses from. A machine that sees a
    /// beacon's place empty strikes its look off on the next decision tick
    /// (decisions-log item 371), so the snapshot holds none of a beacon seen
    /// gone. One that fell where the seat saw nothing is still held, and the
    /// sim sends the force to it as to any other.
    fn nearest_known_beacon(
        &mut self,
        beacon: &BeaconRef,
        target_at: &str,
        window: i64,
        carrier: Carrier,
        holder: Holder<'_>,
    ) {
        if !crate::refusals::is_nearest_known_enemy_beacon(beacon) {
            return;
        }
        let here = pointer::child(&pointer::child(target_at, "beacon"), "nearest");
        // The seat's own looks are not the ones the sim reads there, so
        // neither warning about them stands.
        if let Some(stake) = self.hears_alone(carrier, holder) {
            self.out.emit(
                Diag::new("W0721", here)
                    .arg("stake", stake)
                    .arg("target", strings::THE_NEAREST_ENEMY_BEACON)
                    .arg("known", strings::KNOWS_A_BEACON),
            );
            return;
        }
        // Decisions-log item 150 (2), S2's `atk2`: the sim chooses
        // the beacon at launch, nearest the staging point, and holds
        // the force, counted, until the seat knows one, so the file
        // qualifies; with no enemy beacon remembered it says so, and
        // with only looks older than the window it says the raid goes
        // on an old look (item 355 (1)). An age is compared and nothing
        // is ranked: the freshest sighting is read only to say how old
        // it is, and which beacon is nearest is the sim's (AGENTS.md
        // section 3 rule 2).
        let scope = self.scope;
        let looks = || {
            scope
                .sightings()
                .iter()
                .filter_map(|seen| match &seen.what {
                    Sighted::Beacon(id)
                        if scope
                            .beacon(id)
                            .is_none_or(|known| known.side != Ownership::Own) =>
                    {
                        Some((id, seen))
                    }
                    Sighted::Beacon(_) | Sighted::Commander(_) => None,
                })
        };
        match looks().min_by_key(|(_, seen)| seen.age_ms) {
            None => self
                .out
                .emit(Diag::new("W0709", here.clone()).arg("what", strings::NO_BEACON_SIGHTED)),
            Some((id, sighting)) if i64::from(sighting.age_ms) > window => {
                self.out.emit(
                    Diag::new("W0720", here.clone())
                        .arg(
                            "what",
                            strings::sighted_ago(
                                strings::freshest_enemy_beacon(id),
                                self.ages(sighting),
                            ),
                        )
                        .arg("max", window)
                        .map_ref(sighting.at),
                );
            }
            Some(_) => {}
        }
        if only_rumours(scope, looks().map(|(_, seen)| seen)) {
            self.rumour(here, Quarry::NearestBeacon, strings::ANY_ENEMY_BEACON, None);
        }
    }

    /// `E0416`: a wall box's column outside the sphere of the beacon whose
    /// mandate holds the wall (decisions-log item 12: the sphere is
    /// building's only range).
    ///
    /// **The column test, which the file and the view can make.** A column
    /// whose distance from the beacon in x and y alone is past the radius has
    /// no voxel inside the sphere at any height, so it is refused here; the
    /// sphere is round, so the box's four corner columns are the farthest and
    /// are the ones tested. Whether every wall voxel, from the ground's top to
    /// `max.z`, lies inside the sphere in three dimensions needs the ground,
    /// which the view does not carry, and is the sim's to judge when it builds
    /// (S2's `site`). A beacon the file does not place or name by its handle
    /// (a deploy `covering` a feature, a selector) is not known until the
    /// Push, so nothing is judged for it.
    fn wall_sphere(&mut self, at: &str, target: &BuildTarget, holder: Holder<'_>) {
        let Some(wall_box) = target.wall_box.as_ref() else {
            return;
        };
        let (Some(low), Some(high)) = (wall_box.min.as_ref(), wall_box.max.as_ref()) else {
            return;
        };
        if low.x > high.x || low.y > high.y || low.z > high.z {
            return;
        }
        let Some((centre, radius)) = self.holder_sphere(holder) else {
            return;
        };
        for (x, y) in [
            (low.x, low.y),
            (high.x, low.y),
            (low.x, high.y),
            (high.x, high.y),
        ] {
            if column_outside(&centre, radius, x, y) {
                self.out.emit(
                    Diag::new("E0416", pointer::child(at, "wall_box"))
                        .arg("what", strings::WALL_BOX_COLUMN)
                        .arg("x", x)
                        .arg("y", y)
                        .map_ref(Voxel { x, y, z: centre.z }),
                );
                return;
            }
        }
    }

    /// `E0416` for a Build target's voxel anchor, whatever its blueprint (the
    /// Generator and S2's base kit alike): "Must lie inside one of your own
    /// spheres: inside the sphere of the beacon whose mandate holds the
    /// target" (`playbook.proto`'s `BuildTarget.anchor`). The same column
    /// test as [`Semantics::wall_sphere`], for the same reason: the view
    /// carries no ground, so the height half is the sim's at the site. An
    /// anchor `on` a feature is placed by the sim inside the sphere by
    /// construction, and an unnamed holder is not known until the Push.
    fn anchor_sphere(&mut self, at: &str, target: &BuildTarget, holder: Holder<'_>) {
        let Some(location::Place::Voxel(anchor)) = target
            .anchor
            .as_ref()
            .and_then(|anchor| anchor.place.as_ref())
        else {
            return;
        };
        let Some((centre, radius)) = self.holder_sphere(holder) else {
            return;
        };
        if column_outside(&centre, radius, anchor.x, anchor.y) {
            self.out.emit(
                Diag::new(
                    "E0416",
                    pointer::child(&pointer::child(at, "anchor"), "voxel"),
                )
                .arg("what", strings::ANCHOR_COLUMN)
                .arg("x", anchor.x)
                .arg("y", anchor.y)
                .map_ref(*anchor),
            );
        }
    }

    /// `E0520` (S4's slice 3; `holdfast.md`, section 13): a cable the
    /// playbook writes whose run leaves the holding of every Build Stake that
    /// lays it. A column whose own ground lies outside all of their spheres,
    /// at any height, is never laid, so the cable is never whole. Refused only
    /// where that is certain:
    ///
    /// - the view does not hold the cable whole;
    /// - every Build target that names it (the view's and this playbook's) is
    ///   held by a Stake the view places;
    /// - no Spire may grow a sphere in the Push: the playbook queues none, and
    ///   none of the seat's stands going up;
    /// - the run, as the sim walks it (from its lower id end, which the view
    ///   gives for a cable the sim has named, and otherwise both ways must
    ///   do), meets a column outside all their holdings that no run of the
    ///   seat's other cables crosses, since the sim counts a column holding
    ///   the seat's cable from any run as laid.
    ///
    /// Judged once a cable, at the first target that writes it, and named at
    /// a column every way of walking it meets where there is one. A run that
    /// dips out where the ground falls away is the Push's
    /// (`build_target_blocked`, `outside_sphere`).
    fn cable_holding(&mut self, at: &str, target: &BuildTarget) {
        let Some((near, far)) = crate::network::cable_handles(target) else {
            return;
        };
        let own = |id: &str| {
            self.scope
                .beacon(id)
                .filter(|known| known.side == Ownership::Own)
        };
        let (Some(near_known), Some(far_known)) = (own(near), own(far)) else {
            return;
        };
        let near_at = [near_known.at.x, near_known.at.y];
        let far_at = [far_known.at.x, far_known.at.y];
        let key = ends_key(near, far);
        if near == far || !self.cables_told.insert(key.clone()) || self.spire_may_grow() {
            return;
        }
        let known = self.scope.cable(near, far);
        let mut holders: Vec<Option<Holding>> = match self.cable_holders.get(&key) {
            Some(written) => written.clone(),
            None => Vec::new(),
        };
        let ways: Vec<crate::network::Way> = match known {
            Some(cable) if cable.whole => return,
            Some(cable) => {
                for stake in &cable.laid_by {
                    holders.push(own(stake).map(|held| Holding::of(self.scope, self.limits, held)));
                }
                if cable.from == near {
                    vec![(near_at, far_at)]
                } else {
                    vec![(far_at, near_at)]
                }
            }
            None => vec![(near_at, far_at), (far_at, near_at)],
        };
        let Some(holders) = holders.into_iter().collect::<Option<Vec<Holding>>>() else {
            return;
        };
        let laid_elsewhere = self.other_runs(&key);
        let Some([x, y]) = crate::network::certain(&ways, |[x, y]| {
            holders.iter().all(|held| !held.takes_column(x, y)) && !laid_elsewhere.contains(&[x, y])
        }) else {
            return;
        };
        self.out.emit(
            Diag::new("E0520", pointer::child(at, "cable_to"))
                .arg_text("from", near)
                .arg_text("to", far)
                .arg("x", x)
                .arg("y", y),
        );
    }

    /// Whether a Resonance Spire may finish in the Push and grow a sphere:
    /// the playbook queues one, or one of the seat's stands going up (the
    /// view holds a Spire at a Stake whose sphere it does not hold grown).
    fn spire_may_grow(&self) -> bool {
        self.queues_spire
            || self.scope.own_beacons().any(|known| {
                self.scope.spire_at(&known.beacon_id)
                    && self.scope.sphere_radius(&known.beacon_id).is_none()
            })
    }

    /// Every column of the runs of the seat's other cables in the view, each
    /// walked as the sim walks it: a column there may already hold the seat's
    /// cable, which the sim counts as laid for any run through it.
    fn other_runs(&self, key: &[String; 2]) -> std::collections::BTreeSet<[i32; 2]> {
        let column = |id: &str| {
            self.scope
                .beacon(id)
                .filter(|known| known.side == Ownership::Own)
                .map(|known| [known.at.x, known.at.y])
        };
        self.scope
            .cables()
            .iter()
            .filter(|cable| ends_key(&cable.from, &cable.to) != *key)
            .filter_map(|cable| Some((column(&cable.from)?, column(&cable.to)?)))
            .flat_map(|(from, to)| pharmakos_sim::cable::laid_columns(from, to))
            .collect()
    }

    /// Where the beacon holding a target stands, and its sphere's radius, when
    /// the file names it: a deploy's voxel site, at the base radius, or one of
    /// the seat's own beacons visited by its handle, at the radius the view
    /// holds for it. Anything else is not known before the Push.
    fn holder_sphere(&self, holder: Holder<'_>) -> Option<(Voxel, Radius)> {
        holding(self.scope, self.limits, holder).map(|held| (held.centre, held.radius))
    }

    /// A sphere's radius in whole voxels: the one the view holds for `beacon`,
    /// grown by a finished Spire, or the rules table's base radius for a beacon
    /// the view holds none for, and for a beacon that does not stand yet
    /// (`None`), which no Spire has grown (S3's plan, E3). Unset is the
    /// view's one spelling of the base: [`crate::Input::new`] refuses a
    /// radius at or below it, and one past the sim's `i16` bound.
    fn radius_of(&self, beacon: Option<&KnownBeacon>) -> Radius {
        radius_for(self.scope, self.limits, beacon)
    }

    /// `E0507`: a `queue_structure` row for a licensed blueprint the seat
    /// does not hold the licence for. The licence is the seat's, so the
    /// visit's beacon is not read. A blueprint no licence covers is `E0009`'s
    /// alone until S4's catalogue (`E0506` stays unemitted; S3's plan, E4).
    fn licences(&mut self, at: &str, interface: &InterfaceStep) {
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::QueueStructure(queue)) = row.row.as_ref() else {
                continue;
            };
            let Some((licence, name)) =
                StructureKind::from_blueprint_id(&queue.blueprint_id).and_then(licence_of)
            else {
                continue;
            };
            if self.scope.holds(licence) {
                continue;
            }
            self.out.emit(
                Diag::new(
                    "E0507",
                    pointer::child(
                        &pointer::child(&pointer::at(&rows_base, index), "queue_structure"),
                        "blueprint_id",
                    ),
                )
                .arg_text("id", &queue.blueprint_id)
                .arg("licence", name),
            );
        }
    }

    /// The judgement line's words on an install row's cards (M5, `study.md`
    /// section 3.1): `E0525`, a shot held to a check its gun does not fit
    /// (clear line on a gun whose shell bursts, clear blast on one whose shot
    /// does not; `PlanError::CheckOffTheGun`), by the rules table's weapon
    /// rows; and `E0526`, a word naming an alg the seat does not hold, one
    /// diagnostic per alg at the word that names it. The algs are the seat's
    /// licences in the frozen view, and a seat never loses one in a match, so
    /// a rote that passes here stays runnable (decided, `study.md` section
    /// 3.1). A machine the build does not name, or a card the structure stage
    /// refuses, is not read here.
    fn algs(&mut self, at: &str, interface: &InterfaceStep) {
        use pharmakos_sim::rote::{Act, Alg, Algs, Check};
        let held = Algs::of_licences(self.scope.licences().iter().copied());
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::InstallRote(install)) = row.row.as_ref() else {
                continue;
            };
            let Some(rote) = install.rote.as_ref() else {
                continue;
            };
            let Some(machine) = pharmakos_sim::rote::Machine::from_wire(&rote.machine) else {
                continue;
            };
            let Some(gun) = crate::arc::Gun::of_machine(machine) else {
                continue;
            };
            let bursts = gun.splashes(self.limits);
            let cards_at = pointer::child(
                &pointer::child(
                    &pointer::child(&pointer::at(&rows_base, index), "install_rote"),
                    "rote",
                ),
                "cards",
            );
            for (place, card) in rote.cards.iter().enumerate() {
                let Some(sim) = sim_card(card) else {
                    continue;
                };
                let here = pointer::at(&cards_at, place);
                let fire_at = pointer::child(&pointer::child(&here, "act"), "fire");
                if let Act::Fire(shot) = sim.act
                    && !shot.check.fits(bursts)
                    && let Some(check) = shot.check.wire_name()
                {
                    let fits = if bursts {
                        Check::ClearBlast
                    } else {
                        Check::ClearLine
                    };
                    let check_at = pointer::child(&fire_at, "check");
                    let mut diag = Diag::new("E0525", check_at.clone())
                        .arg_text("id", &rote.machine)
                        .arg("check", check)
                        .arg(
                            "why",
                            if bursts {
                                strings::CHECK_FITS_A_SHELL
                            } else {
                                strings::CHECK_FITS_A_SHOT
                            },
                        );
                    // The check the gun fits, where the seat holds its alg;
                    // otherwise the raw shot, which seals wherever the card
                    // does, so the Fix never trades one refusal for another.
                    diag = match fits
                        .alg()
                        .filter(|alg| held.holds(*alg))
                        .and(fits.wire_name())
                    {
                        Some(name) => diag.fix(
                            strings::FIX_THE_CHECK_ITS_GUN_FITS,
                            patch_replace(
                                &check_at,
                                &pharmakos_proto::json::Json::String(name.to_owned()),
                            ),
                            Applicability::MaybeIncorrect,
                        ),
                        None => diag.fix(
                            strings::FIX_DROP_THE_CHECK,
                            patch_remove(&check_at),
                            Applicability::MaybeIncorrect,
                        ),
                    };
                    self.out.emit(diag);
                }
                for alg in sim.algs().iter() {
                    if held.holds(alg) {
                        continue;
                    }
                    let word_at = match alg {
                        Alg::Arming => pointer::child(&here, "when"),
                        Alg::ClearLine | Alg::ClearBlast => pointer::child(&fire_at, "check"),
                        Alg::TargetChoice => pointer::child(&fire_at, "choose"),
                    };
                    let diag = Diag::new("E0526", word_at.clone())
                        .arg_text("id", &rote.machine)
                        .arg("alg", strings::alg_name(alg));
                    let diag = raw_word_fix(diag, alg, machine, &word_at);
                    self.out.emit(diag);
                }
            }
        }
    }

    /// `E0527`: a visit's `set_kin_tag` row that sets the tag on where the
    /// seat does not hold the kin tag (M5's `study1k`; `study.md` sections
    /// 3.1 and 5). The part is the seat's, so the visit's beacon is not read;
    /// a seat never loses it in a match, so a row that passes here commits.
    /// Setting it off needs nothing.
    fn kin_tags(&mut self, at: &str, interface: &InterfaceStep) {
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::SetKinTag(kin_tag)) = row.row.as_ref() else {
                continue;
            };
            if kin_tag.tagging != i32::from(kin_tag_row::Tagging::On) {
                continue;
            }
            let row_at = pointer::at(&rows_base, index);
            let tag_at = pointer::join(&row_at, &["set_kin_tag", "tagging"]);
            self.kin_tag_held(tag_at, patch_remove(&row_at));
        }
    }

    /// `E0527` at `at` unless the seat holds the kin tag, with `fix` (the
    /// row's removal, or the initial setting's) as its Fix: the beacon then
    /// makes its units untagged, which seals wherever the seat stands.
    fn kin_tag_held(&mut self, at: String, fix: String) {
        if self.scope.holds(Licence::KinTag) {
            return;
        }
        self.out.emit(Diag::new("E0527", at).fix(
            strings::FIX_LEAVE_THE_KIN_TAG_OFF,
            fix,
            Applicability::MaybeIncorrect,
        ));
    }

    /// `E0513`: one Spire per beacon, for a beacon of the seat's own the visit
    /// names by its handle. A second queue there in the same list, and a
    /// route's queue there while the frozen view holds a Spire standing; see
    /// the module doc for why a handler's queue where one stands is the sim's.
    fn one_spire(&mut self, at: &str, interface: &InterfaceStep, known: &KnownBeacon) {
        // The walk calls `entry` before any leaf of its step, and an
        // `interface` is only ever a step, so a step is always set here.
        let Some(step) = self.step else {
            return;
        };
        let list = step.list;
        let key: ListKey = match list {
            List::Route => None,
            List::Body(handler) => Some(handler),
        };
        let beacon_at = pointer::child(&pointer::child(at, "beacon"), "beacon_id");
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::QueueStructure(queue)) = row.row.as_ref() else {
                continue;
            };
            if queue.blueprint_id != SPIRE {
                continue;
            }
            let here = pointer::child(&pointer::at(&rows_base, index), "queue_structure");
            let id = &known.beacon_id;
            let now = (step.index, index);
            let recycles = &self.recycles;
            let earlier = self.spires.get(&(key, id.clone())).and_then(|queued| {
                queued.iter().find(|first| {
                    // In one step the rows commit in order and a failed row
                    // fails the step, so a later row runs only after the
                    // earlier one queued.
                    (first.step == step.index
                        || (first.certain && !self.flow.bypassed(list, first.step, step.index)))
                        && !may_recycle(recycles, id, list, Some((first.step, first.row)), now)
                })
            });
            if let Some(first) = earlier {
                self.out.emit(
                    Diag::new("E0513", here.clone())
                        .arg_text("id", id)
                        .arg("why", strings::SPIRE_QUEUED_EARLIER)
                        .related(first.at.clone()),
                );
            } else if list == List::Route
                && !step.guarded
                && self.scope.spire_at(id)
                && !may_recycle(&self.recycles, id, list, None, now)
            {
                self.out.emit(
                    Diag::new("E0513", here.clone())
                        .arg_text("id", id)
                        .arg("why", strings::SPIRE_STANDS)
                        .related(beacon_at.clone())
                        .map_ref(known.at),
                );
            }
            self.spires
                .entry((key, id.clone()))
                .or_default()
                .push(Queued {
                    at: here,
                    step: step.index,
                    row: index,
                    certain: !step.guarded && step.aborts,
                });
        }
    }

    /// "A jump only ever goes forward" — and it has to have somewhere to go.
    fn jump(&mut self, at: &str, entry: &Step, list: List, index: usize) {
        let Some(on_fail) = entry.on_fail.as_ref() else {
            return;
        };
        if on_fail.action() != Action::JumpForward {
            return;
        }
        let here = pointer::child(at, "on_fail");
        if on_fail.jump_to_label.is_empty() {
            self.out.emit(Diag::new("E0304", here));
            return;
        }
        let Some(target) = self.symbols.index_in(list, &on_fail.jump_to_label) else {
            // `E0305` from the resolve stage.
            return;
        };
        if target <= index {
            self.out.emit(
                Diag::new("E0301", pointer::child(&here, "jump_to_label"))
                    .arg_text("label", &on_fail.jump_to_label)
                    .related(list_entry(list, target)),
            );
        }
    }

    /// "Every wait has a timeout", and a hold lasts a positive time.
    fn waits(&mut self, at: &str, entry: &Step) {
        match entry.kind.as_ref() {
            Some(pharmakos_proto::gp::v1::step::Kind::WaitUntil(_)) if entry.timeout_ms <= 0 => {
                self.out
                    .emit(Diag::new("E0302", pointer::child(at, "timeout_ms")).fix(
                        "Add a timeout",
                        // `add`, and the label says why: a wait with no timeout
                        // is a step with **no `timeout_ms` member at all**, so
                        // an RFC 6902 `replace` would be refused by a
                        // conformant applier (see `crate::report`).
                        patch_add(&pointer::child(at, "timeout_ms"), &number(30_000)),
                        Applicability::HasPlaceholders,
                    ));
            }
            Some(pharmakos_proto::gp::v1::step::Kind::Hold(hold)) if hold.ms <= 0 => {
                let field = pointer::child(&pointer::child(at, "hold"), "ms");
                self.out
                    .emit(Diag::new("E0303", field.clone()).arg("found", hold.ms).fix(
                        "Hold for a while",
                        // `add`: `"hold": {}` is the ordinary way to write a
                        // hold with no duration, and there is nothing at
                        // `/hold/ms` for a `replace` to target.
                        patch_add(&field, &number(5_000)),
                        Applicability::HasPlaceholders,
                    ));
            }
            _ => {}
        }
    }

    /// S2-15: a `scout_count` past the byte a beacon's column holds, which
    /// the sim's compile refuses (`PlanError::ScoutsOutOfRange`). The most is
    /// the column's type, `u8`, and not a rules row: it is the sim's storage,
    /// a technical limit and not a balance cap, so it is read from the type
    /// rather than written down a second time.
    fn scouts(&mut self, at: &str, field: &'static str, found: u32) {
        let most = u32::from(u8::MAX);
        if found <= most {
            return;
        }
        let here = pointer::child(at, field);
        self.out.emit(
            Diag::new("E0508", here.clone())
                .arg("field", field)
                .arg("found", found)
                .arg("most", most)
                .fix(
                    "Ask for as many scouts as a beacon holds",
                    patch_replace(&here, &number(most)),
                    Applicability::MaybeIncorrect,
                ),
        );
    }

    /// "Integer percent, 0-100."
    fn percent(&mut self, at: &str, field: &'static str, found: u32) {
        if found <= 100 {
            return;
        }
        let here = pointer::child(at, field);
        self.out.emit(
            Diag::new("E0501", here.clone())
                .arg("field", field)
                .arg("found", found)
                .fix(
                    "Clamp it to 100",
                    patch_replace(&here, &number(100)),
                    Applicability::MaybeIncorrect,
                ),
        );
    }

    /// Whether the seat's view holds a feature of this name, and it is a seam.
    /// A name the view does not hold is `E0412`'s, not this stage's.
    fn is_seam(&self, feature_id: &str) -> bool {
        self.scope
            .feature(feature_id)
            .is_some_and(|known| known.kind == FeatureKind::Seam)
    }

    /// Whether a `covering` reference names a seam: a seam pick, or the name
    /// of a seam the view holds.
    fn names_a_seam(&self, cover: &FeatureRef) -> bool {
        match cover.r#ref.as_ref() {
            Some(feature_ref::Ref::Seam(_)) => true,
            Some(feature_ref::Ref::FeatureId(id)) => self.is_seam(id),
            _ => false,
        }
    }

    /// An install row's `turn` (S4's slice 1): a rotation past three quarter
    /// turns is `E0505`, as a Build target's is, and a tower off the map is
    /// `E0402`. Whether a Sentry stands there is the Push's to say
    /// (`no_such_machine`): the Ledger does not know what will have been
    /// raised by the time the commander arrives.
    fn turns(&mut self, at: &str, interface: &InterfaceStep) {
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::InstallRote(install)) = row.row.as_ref() else {
                continue;
            };
            let install_at = pointer::child(&pointer::at(&rows_base, index), "install_rote");
            // M5: a reline's House is named by a voxel, as a turn's tower.
            if let Some(house) = install
                .reline
                .as_ref()
                .and_then(|reline| reline.house.as_ref())
            {
                self.voxel(
                    &pointer::child(&pointer::child(&install_at, "reline"), "house"),
                    house,
                );
            }
            let Some(turn) = install.turn.as_ref() else {
                continue;
            };
            let turn_at = pointer::child(&install_at, "turn");
            if turn.rotation_quarter_turns > 3 {
                let at_field = pointer::child(&turn_at, "rotation_quarter_turns");
                self.out.emit(
                    Diag::new("E0505", at_field.clone())
                        .arg("found", turn.rotation_quarter_turns)
                        .fix(
                            "Bring the rotation into range",
                            patch_replace(&at_field, &number(turn.rotation_quarter_turns % 4)),
                            Applicability::MaybeIncorrect,
                        ),
                );
            }
            if let Some(tower) = turn.tower.as_ref() {
                self.voxel(&pointer::child(&turn_at, "tower"), tower);
            }
        }
    }

    /// A `recycle_structure` row's voxel off the map is `E0402`, as the sim's
    /// compile refuses it (decisions-log item 249). Whether a structure
    /// stands there is the Push's to say (`no_structure_there`), and
    /// `W0503`'s to warn of at FULL.
    fn recycles(&mut self, at: &str, interface: &InterfaceStep) {
        let rows_base = pointer::child(at, "rows");
        for (index, row) in interface.rows.iter().enumerate() {
            let Some(interface_row::Row::RecycleStructure(recycle)) = row.row.as_ref() else {
                continue;
            };
            if let Some(structure) = recycle.structure.as_ref() {
                self.voxel(
                    &pointer::child(
                        &pointer::child(&pointer::at(&rows_base, index), "recycle_structure"),
                        "structure",
                    ),
                    structure,
                );
            }
        }
    }

    /// `E0405`: a visit to an enemy's beacon `id`, which takes no row but a
    /// `tamper` row (M6's `tamp0`); one beside another row is `E0528`'s.
    fn visits_an_enemy(&mut self, at: &str, interface: &InterfaceStep, id: &str) {
        if tamper_rows(interface).next().is_some() {
            return;
        }
        self.out.emit(
            Diag::new(
                "E0405",
                pointer::child(&pointer::child(at, "beacon"), "beacon_id"),
            )
            .arg_text("id", id),
        );
    }

    /// `E0529` on each `tamper` row of a visit to one of the seat's own
    /// beacons, `why` saying how the visit names one (M6's `tamp0`).
    fn tampers_at_its_own(&mut self, at: &str, interface: &InterfaceStep, why: &'static str) {
        let rows_base = pointer::child(at, "rows");
        for (index, _) in tamper_rows(interface) {
            let row_at = pointer::at(&rows_base, index);
            self.out.emit(
                Diag::new("E0529", pointer::child(&row_at, "tamper"))
                    .arg_word("why", why)
                    .related(pointer::child(at, "beacon")),
            );
        }
    }

    /// A `tamper` row's machine off the map is `E0402`, as the sim's compile
    /// refuses it (M6's `tamp0`). Whether a machine stands there is the
    /// Push's to say (`no_such_machine`), read when the commander arrives.
    fn tampered_machines(&mut self, at: &str, interface: &InterfaceStep) {
        let rows_base = pointer::child(at, "rows");
        for (index, tamper) in tamper_rows(interface) {
            if let Some(machine) = tamper.machine.as_ref() {
                let row_at = pointer::at(&rows_base, index);
                self.voxel(&pointer::join(&row_at, &["tamper", "machine"]), machine);
            }
        }
    }

    /// Whether a voxel is a place on this map at all.
    fn in_bounds(&self, voxel: &Voxel) -> bool {
        let [sx, sy, sz] = self.limits.map_size();
        let within = |value: i32, extent: i32| value >= 0 && value < extent;
        within(voxel.x, sx) && within(voxel.y, sy) && within(voxel.z, sz)
    }
}

/// A visit's `tamper` rows, each with its place in the rows.
fn tamper_rows(
    interface: &InterfaceStep,
) -> impl Iterator<Item = (usize, &pharmakos_proto::gp::v1::TamperRow)> {
    interface
        .rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| match row.row.as_ref() {
            Some(interface_row::Row::Tamper(tamper)) => Some((index, tamper)),
            _ => None,
        })
}

/// The pointer to the step at `index` of the list `list` names.
fn list_entry(list: List, index: usize) -> String {
    match list {
        List::Route => pointer::at("/declarative/route", index),
        List::Body(handler) => pointer::at(
            &pointer::child(&pointer::at("/declarative/handlers", handler), "body"),
            index,
        ),
    }
}

/// A sphere's radius, as the two places it comes from hold it: the rules
/// table's base row, an `i32`, or a grown radius the view holds, which
/// [`crate::Input::new`] holds to the sim's `i16` bound.
#[derive(Clone, Copy)]
enum Radius {
    Base(i32),
    Grown(u32),
}

/// A radius squared, in whole voxels squared, as an `i128`: both arms are
/// 32-bit, so the square is below `2^64`, far inside an `i128`, whatever
/// bound a caller holds the radius to. `saturating_mul` is how the product is
/// written without an operator the crate's lints refuse; by the type, it
/// never saturates.
fn squared(radius: Radius) -> i128 {
    let radius = match radius {
        Radius::Base(base) => i128::from(base),
        Radius::Grown(grown) => i128::from(grown),
    };
    // A radius is at most a `u32` (2^32), so its square is under 2^64:
    // exact in `i128` by the type (fix pass 4, item 1).
    radius.wrapping_mul(radius)
}

/// A cable's two ends' handles in ascending order: the key its targets are
/// gathered by.
fn ends_key(one: &str, other: &str) -> [String; 2] {
    if one <= other {
        [one.to_owned(), other.to_owned()]
    } else {
        [other.to_owned(), one.to_owned()]
    }
}

/// A sphere's radius in whole voxels ([`Semantics::radius_of`]).
fn radius_for(scope: &Scope, limits: &Limits, beacon: Option<&KnownBeacon>) -> Radius {
    match beacon.and_then(|known| scope.sphere_radius(&known.beacon_id)) {
        Some(grown) => Radius::Grown(grown.get()),
        None => Radius::Base(limits.beacon_sphere_radius_voxels()),
    }
}

/// Whether `holder`'s holding takes `stake`'s place, at the radius the view
/// holds for it: what makes one a guarantor of the other.
pub(crate) fn holding_takes(
    scope: &Scope,
    limits: &Limits,
    holder: &KnownBeacon,
    stake: &KnownBeacon,
) -> bool {
    squared_distance(&holder.at, &stake.at) <= squared(radius_for(scope, limits, Some(holder)))
}

/// The holding of a beacon that holds a Build target, as the view knows it:
/// where the beacon stands and its sphere's radius.
#[derive(Clone, Copy)]
pub(crate) struct Holding {
    centre: Voxel,
    radius: Radius,
}

impl Holding {
    /// The holding of one of the seat's own beacons in the view, at the
    /// radius the view holds for it.
    pub(crate) fn of(scope: &Scope, limits: &Limits, known: &KnownBeacon) -> Holding {
        Holding {
            centre: known.at,
            radius: radius_for(scope, limits, Some(known)),
        }
    }

    /// Whether some voxel of the column `(x, y)` lies inside the holding:
    /// its distance in x and y alone is within the radius.
    pub(crate) fn takes_column(&self, x: i32, y: i32) -> bool {
        !column_outside(&self.centre, self.radius, x, y)
    }
}

/// Where the beacon holding a target stands, and its sphere's radius, when
/// the file names it: a deploy's voxel site, at the base radius, or one of
/// the seat's own beacons visited by its handle, at the radius the view
/// holds for it. Anything else is not known before the Push.
pub(crate) fn holding(scope: &Scope, limits: &Limits, holder: Holder<'_>) -> Option<Holding> {
    match holder {
        Holder::Site(voxel) => Some(Holding {
            centre: *voxel,
            radius: radius_for(scope, limits, None),
        }),
        Holder::Visited(beacon) => {
            let Some(beacon_ref::Ref::BeaconId(id)) = beacon.r#ref.as_ref() else {
                return None;
            };
            // Unknown is `E0401`'s, and an enemy beacon is `E0405`'s.
            scope
                .beacon(id)
                .filter(|known| known.side == Ownership::Own)
                .map(|known| Holding::of(scope, limits, known))
        }
        Holder::Unnamed => None,
    }
}

/// Whether a column lies wholly outside the sphere of `radius` about
/// `centre`: its distance in x and y alone is past the radius, so no voxel of
/// it at any height is inside.
fn column_outside(centre: &Voxel, radius: Radius, x: i32, y: i32) -> bool {
    let column = Voxel { x, y, z: centre.z };
    squared_distance(centre, &column) > squared(radius)
}

/// Squared distance between two voxels, in whole voxels squared.
///
/// Squared, never a square root: a range check is `d2 <= r2` and there is no
/// float anywhere near it (AGENTS.md section 4.2). In `i128` (fix pass 4, item
/// 1: it was an `i64` that saturated, which a playbook's `i32` coordinates at
/// their extremes reached): two `i32`s differ by under 2^32, a square is under
/// 2^64 and three of them under 2^66, exact by the type, so nothing wraps.
fn squared_distance(a: &Voxel, b: &Voxel) -> i128 {
    let axis = |one: i32, other: i32| {
        let delta = i128::from(one).wrapping_sub(i128::from(other));
        delta.wrapping_mul(delta)
    };
    axis(a.x, b.x)
        .wrapping_add(axis(a.y, b.y))
        .wrapping_add(axis(a.z, b.z))
}

/// `E0526`'s Fix: the raw word in the alg's place, a check or a chooser left
/// out, and arming's reading the unanswered one `machine`'s sensor reads.
fn raw_word_fix(
    diag: Diag,
    alg: pharmakos_sim::rote::Alg,
    machine: pharmakos_sim::rote::Machine,
    word_at: &str,
) -> Diag {
    use pharmakos_sim::rote::{Alg, Reading};
    match alg {
        Alg::Arming => {
            let raw = if machine.reads(Reading::UnansweredInArc) {
                Reading::UnansweredInArc
            } else {
                Reading::UnansweredInReach
            };
            let reading = pharmakos_proto::json::Json::Object(vec![(
                raw.wire_name().to_owned(),
                pharmakos_proto::json::Json::Object(Vec::new()),
            )]);
            diag.fix(
                strings::FIX_THE_RAW_READING,
                patch_replace(word_at, &reading),
                Applicability::MaybeIncorrect,
            )
        }
        Alg::ClearLine | Alg::ClearBlast => diag.fix(
            strings::FIX_DROP_THE_CHECK,
            patch_remove(word_at),
            Applicability::MaybeIncorrect,
        ),
        Alg::TargetChoice => diag.fix(
            strings::FIX_DROP_THE_CHOOSER,
            patch_remove(word_at),
            Applicability::MaybeIncorrect,
        ),
    }
}

#[cfg(test)]
mod tests {
    //! S3's plan, task `con5b`: E0501 checks a written threshold, and an
    //! omitted one has nothing to check.

    use crate::limits::Limits;
    use crate::report::{Builder, number, patch_replace};
    use crate::resolve::Symbols;
    use crate::scope::Scope;
    use pharmakos_proto::gp::api::v1::Diagnostic;
    use pharmakos_proto::gp::v1::Playbook;
    use pharmakos_proto::json;
    use pharmakos_sim::knowledge::SeatEconomy;
    use pharmakos_sim::rules::RulesTable;
    use pharmakos_sim::tables::SeatId;

    const AT: &str =
        "/declarative/route/0/interface/rows/0/set_mandate_settings/build/repair_threshold_pct";

    fn e0501(build: &str) -> Vec<Diagnostic> {
        let text = format!(
            concat!(
                "{{\"schema_version\":{{\"major\":1}},",
                "\"meta\":{{\"title\":\"e0501\",\"author_kind\":\"HUMAN\"}},",
                "\"declarative\":{{\"route\":[",
                r#"{{"label":"v","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":["#,
                r#"{{"set_mandate_settings":{{"build":{build}}}}}]}},"timeout_ms":120000}}"#,
                "]}},",
                "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
                "\"kind\":\"PLAYBOOK\"}}"
            ),
            build = build
        );
        let playbook: Playbook =
            json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"));
        let rules = RulesTable::load(std::path::Path::new("../../rules/rules.v1.json"))
            .expect("the committed rules table");
        let limits = Limits::from_rules(&rules).expect("the committed limits");
        let scope = Scope::new(SeatId::new(0), SeatEconomy::default());
        let symbols = Symbols::of(&playbook);
        let mut out = Builder::default();
        super::run(&playbook, &scope, &limits, &symbols, &mut out);
        out.into_diagnostics()
            .into_iter()
            .filter(|diagnostic| diagnostic.code == "E0501")
            .collect()
    }

    #[test]
    fn a_written_threshold_past_100_is_refused_with_its_fix() {
        let found = e0501(r#"{"repair_threshold_pct":101}"#);
        assert_eq!(found.len(), 1, "{found:?}");
        let diagnostic = found.first().expect("one E0501");
        assert_eq!(diagnostic.path, AT);
        assert_eq!(
            diagnostic
                .suggestions
                .iter()
                .map(|suggestion| suggestion.json_patch.as_str())
                .collect::<Vec<_>>(),
            vec![patch_replace(AT, &number(100)).as_str()]
        );
    }

    /// Each structure a licence unlocks is named here, under the sim's own
    /// licence for it, and no other is: a licensed kind left out would be
    /// queued by a seat without its licence.
    #[test]
    fn every_licensed_structure_is_named_with_the_sims_licence() {
        use pharmakos_sim::tables::StructureKind;
        let mut names = Vec::new();
        for kind in StructureKind::ALL {
            let found = super::licence_of(kind);
            assert_eq!(
                found.map(|(licence, _)| licence),
                kind.licence(),
                "{kind:?}"
            );
            names.extend(found.map(|(_, name)| name));
        }
        assert_eq!(names, ["Resonance Spire", "Sensor Spire", "Radio Mast"]);
    }

    #[test]
    fn a_written_zero_and_an_omitted_threshold_are_not_refused() {
        assert!(e0501(r#"{"repair_threshold_pct":0}"#).is_empty());
        assert!(e0501("{}").is_empty());
    }
}
