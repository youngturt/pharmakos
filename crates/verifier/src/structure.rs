// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Stage 2, **structure**: shape and limits.
//!
//! Everything that can be decided by walking the tree once, with no symbol table
//! and no knowledge of the world: the blocks a playbook must have, the names its
//! parts must carry, the ranges its numbers must sit in, the shape of its
//! conditions, and the one size budget.
//!
//! # Limits and termination (spec section 10)
//!
//! "Every playbook halts. These limits are technical — bounded cost and
//! guaranteed termination — and in the story they are the Ledger's
//! seal-inspection rules." This stage owns three of the four:
//!
//! * **Size** — one budget, and `size_units` is on the report whether the
//!   playbook fits or not, so the editor's meter reads the verifier's number
//!   rather than counting for itself.
//! * **Rule firing** — a cooldown at or above the floor, and `max_fires` between
//!   one and the ceiling. Both numbers are rules-table rows.
//! * **Conditions** — four levels and twenty-four nodes, integer comparisons
//!   only.
//!
//! The fourth, "jumps go forward and every wait has a timeout", needs the label
//! table and belongs to [`crate::semantics`].
//!
//! # Durations are `int32` milliseconds and are never negative
//!
//! Decisions-log item 46: every duration in `gp.v1` is `int32` game
//! milliseconds, so the canonical JSON writes a bare number and spec section
//! 10's worked example loads as written — and a negative one is **rejected here,
//! with a JSON Pointer**, rather than at decode where there would be no pointer
//! to give. `E0109` is that rejection.
//!
//! # Targeting's sites: which arm is legal where
//!
//! S1's targeting vocabulary (docs/design/targeting.md, "Sites") adds two
//! `Location` arms, each a `gp.v1.FeatureRef`, and each is legal in exactly one
//! place: `covering` in a `place_beacon`'s `at`, and `on` in a Build target's
//! anchor (plus, as a `feature_id` only, `remove_build_target`'s). `covered {}`
//! is legal only under `on` in a Build target inside the `initial` of a
//! `place_beacon` whose `at` is `covering`. Whether an arm may stand where it
//! stands is a question about the file alone, so it is asked here, by
//! [`Sites`] over the shared walk, which knows the slot each `Location` is in;
//! `E0407` to `E0411` are its answers, and an unset rank, an unset choice and,
//! under `covering`, an unset coverage are `E0111`, like every other unset
//! choice. Whether a name exists is [`crate::resolve`]'s question and whether
//! the thing named is a vent is [`crate::semantics`]'s. Nothing here ranks.
//!
//! # Omitted settings (S1-39)
//!
//! An omitted `MoveStep.pace`, `MineSettings.seam_choice`,
//! `MineSettings.pillar_spacing` and `BuildSettings.terraform` read as named
//! defaults, each with an `I0003` note; see [`walk_action`]. From S2 so does
//! `MandateSettings.roe`, by writ (S2's plan, decision 4; decisions-log item
//! 148 (2)).
//!
//! # A wall's box (S2's wire, task `con4`)
//!
//! `BuildTarget.wall_box` is a `wall` target's voxels and is refused on any
//! other blueprint (`E0509`): a structure's footprint is its blueprint's, and a
//! box written on a `generator` would otherwise be read by nothing, which is a
//! silent strip. A `wall` target was refused for its blueprint (`E0019`, with
//! the rest of S2's base kit) until S2's `site` lane built walls; that code is
//! retired and raised by nothing now. From S2's `vfy2` a `wall` target's own shape is checked here too
//! (`Sites::wall`): its box is required (`E0101`), it is not turned
//! (`E0511`), its anchor is a voxel inside the box (`E0417`), and the box can
//! stand `materials.wall_min_height_voxels` above the ground (`E0512`).
//!
//! # Defend and Attack (S2's `vfy2`)
//!
//! An empty arm requires nothing here (its refusal in a deploy's `initial` is
//! `E0012` or `E0013`, as the sim's); an arm that writes anything in a deploy
//! or a switch writes every required field; an edit writes what it changes,
//! held to its range (`Sites::defend`, `Sites::attack`). An omitted `roe`
//! reads by writ with `I0003`, the fifth named default: `FREE_FIRE` on a
//! Defend or an Attack beacon and `RETURN_FIRE` on the others (decisions-log
//! item 148 (2)), and a Build beacon's repair threshold of 0 is `I0004` (S2's
//! plan, decisions 4 and 38). A protected, probe or avoid area missing a
//! corner is `E0101`, as a wall's box is (decisions-log item 146 (4)). From
//! S3's `vfy5` an Attack arm that writes `breach_allowed: true` is `I0006`:
//! only a mortar whose beacon's `roe` is `FREE_FIRE` shells a breach
//! (decisions-log item 151 (2) (c) (4)).
//! The sim's handler ceiling is `E0113`.

use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
use pharmakos_proto::gp::v1::beacon_filter::{MandateKind, Side};
use pharmakos_proto::gp::v1::beacon_units_by_role::Role;
use pharmakos_proto::gp::v1::build_settings::Terraform;
use pharmakos_proto::gp::v1::defend_settings::Pursue;
use pharmakos_proto::gp::v1::feature_ref::{self, Coverage, Rank};
use pharmakos_proto::gp::v1::handler::Resume;
use pharmakos_proto::gp::v1::mandate_settings::Roe;
use pharmakos_proto::gp::v1::mine_settings::SeamChoice;
use pharmakos_proto::gp::v1::move_step::Pace;
use pharmakos_proto::gp::v1::on_fail::Action;
use pharmakos_proto::gp::v1::tamper_row::Act;
use pharmakos_proto::gp::v1::{
    Area, AttackSettings, BeaconFilter, BeaconRef, BuildTarget, Condition, DefendSettings,
    FeatureRef, Freshness, Handler, IntCompare, Location, MandateSettings, NearPlace, Playbook,
    ProtectedAsset, Step, attack_target, beacon_ref, condition, enemy_structure_near, fallback,
    freshness, heard_near, int_compare, interface_row, location, mandate_settings, near_place,
    protected_asset, step,
};
use pharmakos_proto::json::Json;

use crate::limits::{CONDITION_MAX_DEPTH, CONDITION_MAX_NODES, Limits};
use crate::pointer::{self, Here};
use crate::report::{
    Builder, Diag, number, patch_add, patch_add_text, patch_add_word, patch_remove, patch_replace,
};
use crate::size;
use crate::strings;
use crate::walk::{self, AreaOf, Carrier, Holder, List, Slot, Visit};
use pharmakos_proto::json::grammar::Said;

use std::collections::BTreeMap;

/// Run the stage.
pub(crate) fn run(playbook: &Playbook, limits: &Limits, out: &mut Builder) {
    required_blocks(playbook, out);
    budget(playbook, limits, out);

    if let Some(declarative) = playbook.declarative.as_ref() {
        if declarative.route.is_empty() {
            out.emit(Diag::new("E0102", "/declarative/route"));
        }
        route_ceiling(declarative.route.len(), out);
        for (index, entry) in declarative.route.iter().enumerate() {
            walk_route_entry(entry, &pointer::at("/declarative/route", index), out);
        }
        unique_names(
            declarative.route.iter().map(|entry| entry.label.as_str()),
            "/declarative/route",
            "within the route",
            "label",
            out,
        );
        for (index, handler) in declarative.handlers.iter().enumerate() {
            walk_handler(
                handler,
                &pointer::at("/declarative/handlers", index),
                limits,
                out,
            );
        }
        unique_names(
            declarative
                .handlers
                .iter()
                .map(|handler| handler.id.as_str()),
            "/declarative/handlers",
            "within the playbook",
            "id",
            out,
        );
        handler_ceiling(declarative.handlers.len(), out);
    }

    if let Some(tail) = playbook.fallback.as_ref() {
        // The guaranteed tail runs for the rest of the Push once the route is
        // done, so its places are checked exactly as a step's are: a fallback
        // that holds nowhere is the same bug as a move that walks nowhere, and
        // it lasts longer.
        match tail.posture.as_ref() {
            None => out.emit(Diag::new("E0111", "/fallback").arg("field", "posture")),
            Some(fallback::Posture::Hold(hold)) => {
                check_location(hold.at.as_ref(), "/fallback/hold/at", "`at`", out);
            }
            Some(fallback::Posture::Shadow(shadow)) => match shadow.beacon.as_ref() {
                None => {
                    out.emit(Diag::new("E0101", "/fallback/shadow/beacon").arg("what", "`beacon`"));
                }
                Some(target) => check_beacon_ref(target, "/fallback/shadow/beacon", out),
            },
            Some(fallback::Posture::Patrol(patrol)) => {
                let at = "/fallback/patrol/waypoints";
                // A patrol walks its waypoints for ever: with none it walks
                // nowhere, and the sim's compile refuses it (S3's `vfyq2`,
                // fix pass 1, item 6).
                if patrol.waypoints.is_empty() {
                    out.emit(Diag::new("E0101", at).arg("what", "`waypoints`"));
                }
                for (index, waypoint) in patrol.waypoints.iter().enumerate() {
                    check_location(Some(waypoint), &pointer::at(at, index), "`waypoint`", out);
                }
            }
        }
    }

    walk::walk(playbook, &mut Sites { limits, out });
}

/// The four blocks every playbook carries (`proto/gp/v1/playbook.proto`:
/// "Required" means the verifier rejects the playbook without it).
fn required_blocks(playbook: &Playbook, out: &mut Builder) {
    if playbook.meta.is_none() {
        out.emit(Diag::new("E0101", "/meta").arg("what", "`meta`"));
    }
    if playbook.declarative.is_none() {
        out.emit(Diag::new("E0101", "/declarative").arg("what", "`declarative`"));
    }
    if playbook.fallback.is_none() {
        out.emit(
            Diag::new("E0101", "/fallback")
                .arg("what", "the `fallback` block")
                .fix(
                    "Add a fallback that holds at the safest beacon",
                    patch_add("/fallback", &fallback_stub()),
                    Applicability::HasPlaceholders,
                ),
        );
    }
}

/// `{"hold":{"at":{"beacon_anchor":{"safest":{}}}}}` — the guaranteed tail of
/// spec section 10, in its plainest form.
fn fallback_stub() -> pharmakos_proto::json::Json {
    use pharmakos_proto::json::Json;
    Json::Object(vec![(
        "hold".to_owned(),
        Json::Object(vec![(
            "at".to_owned(),
            Json::Object(vec![(
                "beacon_anchor".to_owned(),
                Json::Object(vec![("safest".to_owned(), Json::Object(Vec::new()))]),
            )]),
        )]),
    )])
}

/// The one size budget (item 94).
fn budget(playbook: &Playbook, limits: &Limits, out: &mut Builder) {
    let units = size::size_units(playbook);
    if units > limits.size_budget_units() {
        out.emit(
            Diag::new("E0110", "/declarative")
                .arg("found", units)
                .arg("budget", limits.size_budget_units()),
        );
    }
}

/// An `install_rote` row's shape (S4's slice 1), each as the sim's compile
/// refuses it (`compile_install`): a row with neither a rote nor a turn, a
/// rote with no card or with a card missing its reading or its action
/// (`E0101`, and `E0111` for a block that says nothing), more cards than the
/// sim compiles (`E0115`, the ceiling the sim's own `MAX_ROTE_CARDS`), a rote
/// for a machine that runs none (`E0516`), a card that reads what its
/// machine's sensor does not read (`E0522`, by the sim's own
/// `rote::off_the_sensor`, as `PlanError::OffTheSensor`), a card that marks
/// what the network marked or fires at an unconfirmed contact (`E0531`,
/// [`misuses_a_mark`]), a card that does anything but mark an enemy structure
/// in sight (`E0532`, [`acts_on_a_structure`]), and a turn that
/// names no tower (`E0101`), and a reline that names no House (`E0101`) or
/// no line (`E0524`; M5). The turn's rotation and its tower's place on the
/// map, and the House's, are the semantic stage's (`E0505`, `E0402`).
fn install_row(at: &str, install: &pharmakos_proto::gp::v1::InstallRoteRow, out: &mut Builder) {
    if install.rote.is_none() && install.turn.is_none() && install.reline.is_none() {
        out.emit(Diag::new("E0101", at).arg("what", "`rote`, `turn` or `reline`"));
        return;
    }
    if let Some(reline) = install.reline.as_ref() {
        let reline_at = pointer::child(at, "reline");
        if reline.house.is_none() {
            out.emit(
                Diag::new("E0101", pointer::child(&reline_at, "house")).arg("what", "`house`"),
            );
        }
        if reline.line == 0 {
            out.emit(
                Diag::new("E0524", pointer::child(&reline_at, "line"))
                    .arg("why", "a reline names the line it sets"),
            );
        }
    }
    if let Some(rote) = install.rote.as_ref() {
        let rote_at = pointer::child(at, "rote");
        let machine = pharmakos_sim::rote::Machine::from_wire(&rote.machine);
        if machine.is_none() {
            out.emit(
                Diag::new("E0516", pointer::child(&rote_at, "machine"))
                    .arg_text("id", &rote.machine),
            );
        }
        let cards_at = pointer::child(&rote_at, "cards");
        if rote.cards.is_empty() {
            out.emit(Diag::new("E0101", cards_at.clone()).arg("what", "`cards`"));
        }
        let max = pharmakos_sim::rote::MAX_ROTE_CARDS;
        if rote.cards.len() > max {
            out.emit(
                Diag::new("E0115", pointer::at(&cards_at, max))
                    .arg("found", rote.cards.len())
                    .arg("max", max),
            );
        }
        for (index, card) in rote.cards.iter().enumerate() {
            let here = pointer::at(&cards_at, index);
            match card.when.as_ref() {
                None => out
                    .emit(Diag::new("E0101", pointer::child(&here, "when")).arg("what", "`when`")),
                Some(when) if when.reading.is_none() => out.emit(
                    Diag::new("E0111", pointer::child(&here, "when")).arg("field", "reading"),
                ),
                Some(when) => {
                    if let (Some(machine), Some(reading)) = (machine, when.reading)
                        && let Some(unread) = pharmakos_sim::rote::off_the_sensor(machine, reading)
                    {
                        let at = pointer::child(&here, "when");
                        // The twin says the same thing on the machine's own
                        // sensor, and a reading holds nothing else.
                        let twin =
                            Json::Object(vec![(unread.twin.to_owned(), Json::Object(Vec::new()))]);
                        out.emit(
                            Diag::new("E0522", at.clone())
                                .arg_text("id", &rote.machine)
                                .arg("reading", unread.reading)
                                .fix(
                                    strings::FIX_READ_THE_TWIN,
                                    patch_replace(&at, &twin),
                                    Applicability::MachineApplicable,
                                ),
                        );
                    }
                }
            }
            match card.act.as_ref() {
                None => {
                    out.emit(Diag::new("E0101", pointer::child(&here, "act")).arg("what", "`act`"));
                }
                Some(act) if act.action.is_none() => out
                    .emit(Diag::new("E0111", pointer::child(&here, "act")).arg("field", "action")),
                Some(_) => {
                    misuses_a_mark(&here, (machine, &rote.machine), card, out);
                    acts_on_a_structure(&here, &rote.machine, card, out);
                }
            }
        }
    }
    if let Some(turn) = install.turn.as_ref()
        && turn.tower.is_none()
    {
        out.emit(
            Diag::new(
                "E0101",
                pointer::child(&pointer::child(at, "turn"), "tower"),
            )
            .arg("what", "`tower`"),
        );
    }
}

/// `E0532`: a card that does anything but mark an enemy structure in its
/// machine's sight (M7; `sensing.md`, section 4.1), by the sim's own
/// `rote::Card::acts_on_a_structure`, as `PlanError::ActsOnAStructure`. A card
/// the sim cannot map is another code's. The Fix keeps the reading the player
/// picked and makes the card a mark card.
fn acts_on_a_structure(
    here: &str,
    spelt: &str,
    card: &pharmakos_proto::gp::v1::Card,
    out: &mut Builder,
) {
    let Ok(card) = pharmakos_sim::rote::card_of(card) else {
        return;
    };
    if !card.acts_on_a_structure() {
        return;
    }
    let act_at = pointer::child(here, "act");
    let mark = Json::Object(vec![(
        pharmakos_sim::rote::Act::Mark.wire_name().to_owned(),
        Json::Object(Vec::new()),
    )]);
    out.emit(
        Diag::new("E0532", act_at.clone())
            .arg_text("id", spelt)
            .arg("act", card.act.wire_name())
            .fix(
                strings::FIX_MARK_THE_STRUCTURE,
                patch_replace(&act_at, &mark),
                Applicability::MaybeIncorrect,
            ),
    );
}

/// `E0531`: a card that marks what the network marked, or fires at an
/// unconfirmed contact (M6; `study.md`, section 3.7), by the sim's own
/// `rote::Card::misuses_a_mark`, as `PlanError::MisusesAMark`. A card the sim
/// cannot map is another code's. The Fix keeps what the player picked: a mark
/// card reads the stranger its own sensor finds, and a fire card keeps its
/// reading and holds.
fn misuses_a_mark(
    here: &str,
    (machine, spelt): (Option<pharmakos_sim::rote::Machine>, &str),
    card: &pharmakos_proto::gp::v1::Card,
    out: &mut Builder,
) {
    use pharmakos_sim::rote::{Act, Reading};
    let Ok(card) = pharmakos_sim::rote::card_of(card) else {
        return;
    };
    if !card.misuses_a_mark() {
        return;
    }
    let arm = |name: &str| Json::Object(vec![(name.to_owned(), Json::Object(Vec::new()))]);
    let act_at = pointer::child(here, "act");
    let diag = Diag::new("E0531", act_at.clone())
        .arg_text("id", spelt)
        .arg("act", card.act.wire_name())
        .arg("reading", card.when.wire_name());
    let diag = if card.act == Act::Mark {
        // A machine this build does not know has no sensor to read (`E0516`).
        let own = machine.map(|machine| {
            if machine.reads(Reading::UnansweredInArc) {
                Reading::UnansweredInArc
            } else {
                Reading::UnansweredInReach
            }
        });
        match own {
            Some(own) => diag.fix(
                strings::FIX_MARK_WHAT_ITS_SENSOR_FINDS,
                patch_replace(&pointer::child(here, "when"), &arm(own.wire_name())),
                Applicability::MaybeIncorrect,
            ),
            None => diag,
        }
    } else {
        diag.fix(
            strings::FIX_HOLD_FIRE_ON_IT,
            patch_replace(&act_at, &arm(Act::HoldFire.wire_name())),
            Applicability::MaybeIncorrect,
        )
    };
    out.emit(diag);
}

/// `E0113`: more handlers than the sim compiles (decisions-log item 145 (5)).
///
/// The ceiling is the sim's own `MAX_HANDLERS`, read here and never written a
/// second time, so the editor's verdict and the seal's agree on it. It is
/// reachable inside the size budget: a handler with an empty body costs one
/// unit, and the budget is above the ceiling. The diagnostic points at the
/// first handler past it.
fn handler_ceiling(found: usize, out: &mut Builder) {
    let max = pharmakos_sim::interpreter::MAX_HANDLERS;
    if found <= max {
        return;
    }
    out.emit(
        Diag::new("E0113", pointer::at("/declarative/handlers", max))
            .arg("found", found)
            .arg("max", max),
    );
}

/// `E0114`: more route steps than the sim compiles (S3's `vfyq2`, fix pass
/// 3b).
///
/// The ceiling is the sim's own `MAX_ROUTE_STEPS`, read here and never
/// written a second time, as [`handler_ceiling`] reads `MAX_HANDLERS`. The
/// size budget (E0110) is a rules value, so a table whose budget passes the
/// ceiling would let a route the sim refuses qualify. The diagnostic points
/// at the first step past it.
fn route_ceiling(found: usize, out: &mut Builder) {
    let max = pharmakos_sim::interpreter::MAX_ROUTE_STEPS;
    if found <= max {
        return;
    }
    out.emit(
        Diag::new("E0114", pointer::at("/declarative/route", max))
            .arg("found", found)
            .arg("max", max),
    );
}

/// One route step.
fn walk_route_entry(entry: &Step, at: &str, out: &mut Builder) {
    if entry.label.is_empty() {
        out.emit(Diag::new("E0104", at).arg("what", "the step"));
    }
    if entry.timeout_ms < 0 {
        negative(out, at, "timeout_ms", entry.timeout_ms);
    }
    if let Some(guard) = entry.skip_if.as_ref() {
        walk_condition_root(guard, &pointer::child(at, "skip_if"), out);
    }
    let Some(kind) = entry.kind.as_ref() else {
        out.emit(Diag::new("E0103", at));
        return;
    };
    walk_action(kind, at, out);
}

/// A Build target's removal names its anchor's place, and a cable's names
/// two different Stakes of the seat's own (S4's slice 3).
fn remove_build_target_row(
    remove: &pharmakos_proto::gp::v1::RemoveBuildTargetRow,
    row_at: &str,
    out: &mut Builder,
) {
    let anchor_at = pointer::child(&pointer::child(row_at, "remove_build_target"), "anchor");
    match remove.anchor.as_ref() {
        None => out.emit(Diag::new("E0101", anchor_at).arg("what", "`anchor`")),
        Some(anchor) if anchor.place.is_none() => {
            out.emit(Diag::new("E0111", anchor_at).arg("field", "place"));
        }
        Some(_) => {}
    }
    // A cable to remove is named by its two Stakes (S4's slice 3).
    if let (Some(far), Some(anchor)) = (remove.cable_to.as_ref(), remove.anchor.as_ref())
        && anchor.place.is_some()
    {
        let near = match anchor.place.as_ref() {
            Some(location::Place::BeaconAnchor(beacon)) => own_stake(beacon),
            _ => Err(strings::CABLE_ANCHOR_NOT_A_STAKE),
        };
        let removal_at = pointer::child(row_at, "remove_build_target");
        let why = match (near, own_stake(far)) {
            (Err(why), _) => Some(("anchor", why)),
            (_, Err(why)) => Some(("cable_to", why)),
            (Ok(near), Ok(far)) if near == far => Some(("cable_to", strings::CABLE_ONE_STAKE)),
            (Ok(_), Ok(_)) => None,
        };
        if let Some((field, why)) = why {
            out.emit(Diag::new("E0519", pointer::child(&removal_at, field)).arg("why", why));
        }
    }
}

/// An interface step's shape: the beacon it visits and each row's required
/// blocks ([`walk_action`]).
fn check_interface(
    interface: &pharmakos_proto::gp::v1::InterfaceStep,
    here: &str,
    out: &mut Builder,
) {
    match interface.beacon.as_ref() {
        None => {
            out.emit(Diag::new("E0101", pointer::child(here, "beacon")).arg("what", "`beacon`"));
        }
        Some(target) => {
            check_beacon_ref(target, &pointer::child(here, "beacon"), out);
        }
    }
    for (index, row) in interface.rows.iter().enumerate() {
        let row_at = pointer::at(&pointer::child(here, "rows"), index);
        match row.row.as_ref() {
            None => out.emit(Diag::new("E0101", row_at).arg("what", "the interface row")),
            Some(interface_row::Row::QueueStructure(queue)) => {
                if queue.blueprint_id.is_empty() {
                    out.emit(
                        Diag::new("E0101", pointer::child(&row_at, "queue_structure"))
                            .arg("what", "`blueprint_id`"),
                    );
                }
            }
            // A row that adds or removes a Build target names it; the
            // sim's compile requires both blocks (S3's `vfyq2`, fix
            // pass 1, item 6). The target's own anchor is checked
            // where every Build target is ([`Sites::build_target`]).
            Some(interface_row::Row::AddBuildTarget(add)) => {
                if add.target.is_none() {
                    out.emit(
                        Diag::new(
                            "E0101",
                            pointer::child(&pointer::child(&row_at, "add_build_target"), "target"),
                        )
                        .arg("what", "`target`"),
                    );
                }
            }
            Some(interface_row::Row::RemoveBuildTarget(remove)) => {
                remove_build_target_row(remove, &row_at, out);
            }
            Some(interface_row::Row::InstallRote(install)) => {
                install_row(&pointer::child(&row_at, "install_rote"), install, out);
            }
            // A structure's recycle names the structure; the sim's
            // compile requires the voxel (decisions-log item 249).
            Some(interface_row::Row::RecycleStructure(recycle)) => {
                if recycle.structure.is_none() {
                    out.emit(
                        Diag::new(
                            "E0101",
                            pointer::child(
                                &pointer::child(&row_at, "recycle_structure"),
                                "structure",
                            ),
                        )
                        .arg("what", "`structure`"),
                    );
                }
            }
            // A press names its kind; the sim's compile refuses a press of
            // none (S4's slice 2).
            Some(interface_row::Row::Press(press)) => {
                if press.kind == 0 {
                    out.emit(
                        Diag::new("E0111", pointer::child(&row_at, "press")).arg("field", "kind"),
                    );
                }
            }
            // A kin-tag row says on or off; the sim's compile refuses one
            // that says neither (M5's `study1k`).
            Some(interface_row::Row::SetKinTag(kin_tag)) => {
                if kin_tag.tagging == 0 {
                    out.emit(
                        Diag::new("E0111", pointer::child(&row_at, "set_kin_tag"))
                            .arg("field", "tagging"),
                    );
                }
            }
            Some(interface_row::Row::SetSay(say)) => {
                let say_at = pointer::child(&row_at, "set_say");
                say_list(&say.stake, &pointer::child(&say_at, "stake"), out);
                say_list(&say.units, &pointer::child(&say_at, "units"), out);
            }
            Some(interface_row::Row::Tamper(tamper)) => {
                let alone = interface.rows.len() == 1;
                tamper_row(&pointer::child(&row_at, "tamper"), tamper, alone, out);
            }
            Some(
                interface_row::Row::SetMandate(_)
                | interface_row::Row::SetMandateSettings(_)
                | interface_row::Row::SetPriority(_)
                | interface_row::Row::Recycle(_),
            ) => {}
        }
    }
}

/// One list of a `set_say` row: every entry says what, for whom and when (`E0111`), and no
/// kind of news is there twice (`E0534`; M8's `voice2a`). A number the schema does not
/// name is `E0018`'s.
fn say_list(entries: &[pharmakos_proto::gp::v1::say_row::Entry], at: &str, out: &mut Builder) {
    use pharmakos_proto::gp::v1::say_row::What;
    let mut said: Vec<What> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let here = pointer::at(at, index);
        for (field, value) in [
            ("what", entry.what),
            ("for_whom", entry.for_whom),
            ("when", entry.when),
        ] {
            if value == 0 {
                out.emit(Diag::new("E0111", here.clone()).arg("field", field));
            }
        }
        let Some(what) = What::try_from(entry.what)
            .ok()
            .filter(|what| *what != What::Unspecified)
        else {
            continue;
        };
        if said.contains(&what) {
            out.emit(
                Diag::new("E0534", pointer::child(&here, "what"))
                    .arg("what", what.as_str_name())
                    .fix(
                        strings::FIX_DROP_THE_ENTRY,
                        patch_remove(&here),
                        Applicability::MaybeIncorrect,
                    ),
            );
        } else {
            said.push(what);
        }
    }
}

/// `E0533`: a key press's page is one of the lengths the rules table lists, and no other
/// press has one (M8's `voice2a`).
fn press_page(
    press: pharmakos_proto::gp::v1::PressRow,
    at: &str,
    limits: &Limits,
    out: &mut Builder,
) {
    let page_at = pointer::child(at, "page_beats");
    let beats = press.page_beats;
    if press.kind == i32::from(pharmakos_proto::gp::v1::press_row::Kind::Key) {
        let length = pharmakos_sim::voice::PageLength::of_beats(beats);
        if !length.is_some_and(|length| limits.radio().has_page(length)) {
            out.emit(
                Diag::new("E0533", page_at)
                    .arg("found", beats)
                    .arg("why", strings::PAGE_OF_NO_LENGTH),
            );
        }
    } else if beats != 0 {
        out.emit(
            Diag::new("E0533", page_at.clone())
                .arg("found", beats)
                .arg("why", strings::PAGE_BESIDE_NO_KEY)
                .fix(
                    strings::FIX_DROP_THE_PAGE,
                    patch_remove(&page_at),
                    Applicability::MaybeIncorrect,
                ),
        );
    }
}

/// A `tamper` row's shape (M6's `tamp0`; `gp.v1.TamperRow`), as the sim's
/// compile refuses it: alone in its step (`E0528`), its act named (`E0111`),
/// and the machine named where the act strips one (`E0101`) and not where it
/// strips the whole Stake (`E0530`). An act this build does not name is the
/// enum check's (`E0018`).
fn tamper_row(
    at: &str,
    tamper: &pharmakos_proto::gp::v1::TamperRow,
    alone: bool,
    out: &mut Builder,
) {
    if !alone {
        out.emit(Diag::new("E0528", at));
    }
    match Act::try_from(tamper.act) {
        Ok(Act::Unspecified) => out.emit(Diag::new("E0111", at).arg("field", "act")),
        Ok(Act::StripMachine) if tamper.machine.is_none() => {
            out.emit(Diag::new("E0101", pointer::child(at, "machine")).arg("what", "`machine`"));
        }
        Ok(Act::StripStake) if tamper.machine.is_some() => {
            let machine_at = pointer::child(at, "machine");
            out.emit(Diag::new("E0530", machine_at.clone()).fix(
                strings::FIX_DROP_THE_MACHINE,
                patch_remove(&machine_at),
                Applicability::MaybeIncorrect,
            ));
        }
        Ok(Act::StripMachine | Act::StripStake) | Err(_) => {}
    }
}

/// One step's action: present, and naming what it needs.
///
/// **How an omitted enum or setting inside the body reads (the register's
/// S1-39), decided.** `proto/gp/v1/playbook.proto`'s header says an unset enum
/// is a verifier error, and spec section 10's worked example — which
/// `examples/playbooks/expand_east.jsonc` copies verbatim — omits three
/// settings the rule would then refuse: `MoveStep.pace` on its third step, and
/// `MineSettings.seam_choice` and `pillar_spacing`. S1's plan's decision 11,
/// ruled with the plan by decisions-log item 128, answers all of them at once:
/// an omitted `pace` reads as DIRECT, `seam_choice` as NEAREST,
/// `pillar_spacing` as 0 (no pillars) and `BuildSettings.terraform` as NONE,
/// each with an `I0003` note, so the spec's example verifies and says what it
/// was read as. They are four invented defaults, named as such in the plan and
/// the header; targeting's new `*_UNSPECIFIED` values stay errors, as adopted.
/// [`Sites`] raises the notes over the shared walk, in document order. The
/// envelope's own tags — `kind` and `author_kind` — are unaffected and are
/// checked at decode, because item 76 settles them by name.
fn walk_action(kind: &step::Kind, at: &str, out: &mut Builder) {
    match kind {
        step::Kind::Move(walk_to) => {
            let here = pointer::child(at, "move");
            check_location(
                walk_to.to.as_ref(),
                &pointer::child(&here, "to"),
                "`to`",
                out,
            );
        }
        step::Kind::Interface(interface) => {
            check_interface(interface, &pointer::child(at, "interface"), out);
        }
        step::Kind::PlaceBeacon(place) => {
            let here = pointer::child(at, "place_beacon");
            check_location(place.at.as_ref(), &pointer::child(&here, "at"), "`at`", out);
        }
        step::Kind::WaitUntil(wait) => {
            let here = pointer::child(at, "wait_until");
            match wait.condition.as_ref() {
                None => out.emit(
                    Diag::new("E0101", pointer::child(&here, "condition"))
                        .arg("what", "`condition`"),
                ),
                Some(condition) => {
                    walk_condition_root(condition, &pointer::child(&here, "condition"), out);
                }
            }
        }
        step::Kind::Hold(hold) => {
            if hold.ms < 0 {
                negative(out, &pointer::child(at, "hold"), "ms", hold.ms);
            }
        }
        step::Kind::Broadcast(broadcast) => {
            if broadcast.payload.is_none() {
                out.emit(
                    Diag::new("E0101", pointer::child(at, "broadcast")).arg("what", "the payload"),
                );
            }
        }
    }
}

/// A place a step names: present at all, and naming a place.
///
/// `Location.place` is a choice set exactly like `Step.kind`, `Fallback.posture`
/// and `Handler.resume`, and this stage's rule for all of them is the schema's:
/// an unset choice is an error, never a default. It is easy to miss on a
/// `Location` because the message can be *written* — `"to": {}` is valid JSON
/// and decodes without complaint — and a step that walks nowhere would otherwise
/// seal clean and then do nothing for a whole Push, which is the most expensive
/// way for a playbook to be wrong.
///
/// `what` names the field for `E0101` when the whole message is absent; the
/// unset-choice case is `E0111`, pointed at the `Location` itself, because there
/// is no member under it to point at.
fn check_location(place: Option<&Location>, at: &str, what: &'static str, out: &mut Builder) {
    let Some(place) = place else {
        out.emit(Diag::new("E0101", at.to_owned()).arg("what", what));
        return;
    };
    match place.place.as_ref() {
        None => out.emit(Diag::new("E0111", at.to_owned()).arg("field", "place")),
        Some(location::Place::BeaconAnchor(target)) => {
            check_beacon_ref(target, &pointer::child(at, "beacon_anchor"), out);
        }
        // Targeting's two sites name a place too, so there is nothing more to
        // check here: [`Sites`] judges them in the slot they stand in, a Build
        // target's anchor included, which this function is never handed.
        Some(
            location::Place::Voxel(_)
            | location::Place::Safest(_)
            | location::Place::On(_)
            | location::Place::Covering(_)
            | location::Place::Toward(_),
        ) => {}
    }
}

/// Targeting's sites, judged where they stand, and the omitted settings'
/// notes (S1-39): the two checks of this stage that need the shared walk.
///
/// This replaces the refusal S1's targeting proto shipped (task `con2`), which
/// emitted `E0003` at either arm wherever it stood until the rules below
/// landed; `E0003` is decode's again, for the words held back to a later
/// version, and `on` and `covering` are v1 vocabulary (decisions-log item 130
/// (4)).
struct Sites<'a> {
    limits: &'a Limits,
    out: &'a mut Builder,
}

/// Which site arm a `FeatureRef` is under, with what that arm reads.
#[derive(Clone, Copy)]
enum Arm<'a> {
    /// `covering`, in a `place_beacon`'s `at`.
    Covering,
    /// `on`, in a Build target's anchor; `deploy` is the enclosing
    /// `place_beacon`'s `covering`, if the target is in its `initial`.
    On { deploy: Option<&'a FeatureRef> },
    /// `toward`'s feature, in a `place_beacon`'s `at`. A pick under it is
    /// read as a `covering`'s is, from the commander's column, so it takes
    /// the same rank and coverage (S3's `vfy6`).
    Toward,
}

impl Visit for Sites<'_> {
    fn interface(&mut self, at: &str, interface: &pharmakos_proto::gp::v1::InterfaceStep) {
        for (index, row) in interface.rows.iter().enumerate() {
            if let Some(interface_row::Row::Press(press)) = row.row.as_ref() {
                let row_at = pointer::at(&pointer::child(at, "rows"), index);
                press_page(
                    *press,
                    &pointer::child(&row_at, "press"),
                    self.limits,
                    self.out,
                );
            }
        }
    }

    fn entry(&mut self, at: &str, entry: &Step, _list: List, _index: usize) {
        // S3's plan, decision 8 (the register's S3-08): an absent `on_fail`,
        // or one whose `action` is unset, reads as SKIP, the sim's
        // `DEFAULT_ON_FAIL`, said where it is omitted. Before the move's own
        // note, in field order.
        match entry.on_fail.as_ref() {
            None if self.out.takes_default_note() => {
                // Every word borrowed and the patch written as text: this note
                // is raised once per step, so what it copies is paid per step
                // (`tests/quick_cost.rs`).
                let here = pointer::child(at, "on_fail");
                let patch = patch_add_text(&here, SKIP_BLOCK);
                self.out.emit(
                    Diag::new("I0003", here)
                        .arg_word("field", "on_fail")
                        .arg_word("value", Action::Skip.as_str_name())
                        .fix(
                            strings::FIX_WRITE_DEFAULT,
                            patch,
                            Applicability::MachineApplicable,
                        ),
                );
            }
            Some(on_fail) if on_fail.action == i32::from(Action::OnFailUnspecified) => {
                self.default_note(
                    &pointer::child(at, "on_fail"),
                    "action",
                    Action::Skip.as_str_name(),
                    true,
                );
            }
            // Past the notes' cap, or past the size budget: counted, not
            // written (`Builder::takes_default_note`).
            None | Some(_) => {}
        }
        if let Some(step::Kind::Move(walk_to)) = entry.kind.as_ref()
            && walk_to.pace == i32::from(Pace::Unspecified)
        {
            self.default_note(&pointer::child(at, "move"), "pace", "DIRECT", true);
        }
    }

    /// A half-written area has no voxels to protect, probe or avoid, and the
    /// sim refuses one at compile (`compile_area`'s
    /// `MissingBlock("area.min")`), so each missing corner is `E0101`,
    /// as a wall's box already is (decisions-log item 146 (4)). A wall's box
    /// is [`Sites::wall`]'s, which names it so.
    fn area(&mut self, at: &str, area: &Area, of: AreaOf) {
        match of {
            AreaOf::WallBox => return,
            AreaOf::Protected | AreaOf::Probe | AreaOf::Avoid => {}
        }
        for (present, corner) in [(area.min.is_some(), "min"), (area.max.is_some(), "max")] {
            if !present {
                self.out
                    .emit(Diag::new("E0101", pointer::child(at, corner)).arg(
                        "what",
                        pharmakos_proto::said!("`{}.{}`", of.field(), corner),
                    ));
            }
        }
    }

    fn location(&mut self, at: &str, place: &Location, slot: Slot<'_>) {
        match place.place.as_ref() {
            Some(location::Place::Covering(feature)) => {
                let here = pointer::child(at, "covering");
                if matches!(slot, Slot::PlaceSite) {
                    self.feature(feature, &here, Arm::Covering);
                } else {
                    self.out.emit(Diag::new("E0407", here));
                }
            }
            Some(location::Place::On(feature)) => {
                let here = pointer::child(at, "on");
                match slot {
                    Slot::BuildAnchor { deploy } => {
                        self.feature(feature, &here, Arm::On { deploy });
                    }
                    Slot::RemoveAnchor => match feature.r#ref.as_ref() {
                        None => self.out.emit(Diag::new("E0111", here).arg("field", "ref")),
                        Some(feature_ref::Ref::FeatureId(_)) => {}
                        Some(description) => self.out.emit(Diag::new(
                            "E0410",
                            pointer::child(&here, arm_name(description)),
                        )),
                    },
                    Slot::PlaceSite | Slot::Elsewhere | Slot::Broadcast => {
                        self.out.emit(Diag::new("E0408", here));
                    }
                    // A cable's end is a Stake by `b_NN`: `E0519`'s, from
                    // the target's own check.
                    Slot::CableEnd => {}
                }
            }
            // S3's `toward` (S1's plan, decision 3): legal only in a
            // `place_beacon`'s `at`, as `covering` is (`Location.toward`), and
            // its feature is named or described as a `covering`'s is (S3's
            // `vfy6`), as the sim's compile reads it (S3's `pred`).
            Some(location::Place::Toward(toward)) => {
                let here = pointer::child(at, "toward");
                if !matches!(slot, Slot::PlaceSite) {
                    self.out.emit(Diag::new("E0420", here));
                    return;
                }
                let feature_at = pointer::child(&here, "feature");
                match toward.feature.as_ref() {
                    None => self
                        .out
                        .emit(Diag::new("E0101", feature_at).arg("what", "`feature`")),
                    Some(feature) => self.feature(feature, &feature_at, Arm::Toward),
                }
            }
            _ => {}
        }
    }

    fn build_target(&mut self, at: &str, target: &BuildTarget) {
        // Every Build target, under whichever carrier, stands at an anchor:
        // the sim's compile requires the block and a place in it (S3's
        // `vfyq2`, fix pass 1, item 6), and so does every later rule that
        // reads the target.
        let anchor_at = pointer::child(at, "anchor");
        match target.anchor.as_ref() {
            None => self
                .out
                .emit(Diag::new("E0101", anchor_at).arg("what", "`anchor`")),
            Some(anchor) if anchor.place.is_none() => self
                .out
                .emit(Diag::new("E0111", anchor_at).arg("field", "place")),
            Some(_) => {}
        }
        // M5: a line is a Proving House target's alone, and every one names
        // its line (`PlanError::HouseLine`). An unknown line's number is the
        // enum check's (`E0018`).
        let house = target.blueprint_id == "proving_house";
        if house && target.line == 0 {
            self.out.emit(
                Diag::new("E0524", pointer::child(at, "line"))
                    .arg("why", "a `proving_house` target names its `line`"),
            );
        } else if !house && target.line != 0 && !target.blueprint_id.is_empty() {
            self.out.emit(
                Diag::new("E0524", pointer::child(at, "line"))
                    .arg("why", "only a `proving_house` target names a `line`"),
            );
        }
        // The one blueprint laid between two Stakes (S4's slice 3).
        if crate::blueprints::joins_two_stakes(&target.blueprint_id) {
            self.cable_target(at, target);
            return;
        }
        // A far end on any other blueprint is refused, as a box off a wall is.
        if target.cable_to.is_some() && !target.blueprint_id.is_empty() {
            self.out.emit(
                Diag::new("E0518", pointer::child(at, "cable_to"))
                    .arg_text("id", &target.blueprint_id),
            );
        }
        // The one blueprint that fills a box (`crate::BLUEPRINT_SLOTS`).
        if crate::blueprints::fills_a_box(&target.blueprint_id) {
            self.wall(at, target);
            return;
        }
        // An empty blueprint id is `E0101`'s (the refusals' check), and a box
        // under it would say nothing more.
        if target.wall_box.is_none() || target.blueprint_id.is_empty() {
            return;
        }
        let here = pointer::child(at, "wall_box");
        self.out.emit(
            Diag::new("E0509", here.clone())
                .arg_text("id", &target.blueprint_id)
                .fix(
                    strings::FIX_DROP_WALL_BOX,
                    patch_remove(&here),
                    // The author may have meant a wall rather than no box.
                    Applicability::MaybeIncorrect,
                ),
        );
    }

    fn mandate(
        &mut self,
        at: &str,
        settings: &MandateSettings,
        carrier: Carrier,
        _holder: Holder<'_>,
    ) {
        // A `set_mandate_settings` row edits the current mandate: a field it
        // leaves out is one it does not write, not one it sets to the default,
        // and writing the default out would add a field the sim charges for.
        // So the note, and its Fix, stand only where the beacon's settings
        // start from nothing.
        //
        // S2's Defend and Attack arms are checked under every carrier, for
        // the ranges of what they write, and, outside an edit, for what they
        // must write (`defend` and `attack` below).
        match settings.mandate.as_ref() {
            Some(mandate_settings::Mandate::Defend(defend)) => {
                self.defend(&pointer::child(at, "defend"), defend, carrier);
            }
            Some(mandate_settings::Mandate::Attack(attack)) => {
                self.attack(&pointer::child(at, "attack"), attack, carrier);
            }
            _ => {}
        }
        self.clears(at, settings, carrier);
        if carrier == Carrier::Edit {
            return;
        }
        // S2's plan, decision 4, as decisions-log item 148 (2) amends it: an
        // omitted `roe` reads by writ, FREE_FIRE on a Defend or an Attack
        // beacon and RETURN_FIRE on the others (the sim's `Roe::of_setting`,
        // whose Defend and Attack arms are S2's `dfnd`'s and `atk`'s),
        // said where the settings start from nothing and the block names a
        // writ (a block with none is `E0502`'s).
        // `omitted_roe` answers every writ, so only a block with no writ
        // goes without the note.
        if let Some(mandate) = settings.mandate.as_ref()
            && settings.roe == i32::from(Roe::Unspecified)
        {
            self.default_note(at, "roe", omitted_roe(mandate).as_str_name(), true);
        }
        match settings.mandate.as_ref() {
            Some(mandate_settings::Mandate::Build(build)) => {
                let here = pointer::child(at, "build");
                if build.terraform == i32::from(Terraform::Unspecified) {
                    self.default_note(&here, "terraform", "NONE", true);
                }
                // S2's plan, decision 38: the threshold is read as written, and
                // 0 (omitted or written) means a structure is never repaired.
                // No Fix: what percentage to repair at is the author's call.
                if matches!(build.repair_threshold_pct, None | Some(0)) {
                    self.out.emit(Diag::new(
                        "I0004",
                        pointer::child(&here, "repair_threshold_pct"),
                    ));
                }
            }
            Some(mandate_settings::Mandate::Mine(mine)) => {
                let here = pointer::child(at, "mine");
                if mine.seam_choice == i32::from(SeamChoice::Unspecified) {
                    self.default_note(&here, "seam_choice", "NEAREST", true);
                }
                // Only an omitted spacing reads as the default: a written 0 is
                // what the author wrote (decisions-log item 184 (3)), so it is
                // also the Fix's spelling of the default.
                if mine.pillar_spacing.is_none() {
                    self.default_note_with(
                        &here,
                        "pillar_spacing",
                        strings::NO_PILLARS,
                        Some(patch_add(
                            &pointer::child(&here, "pillar_spacing"),
                            &number(0),
                        )),
                    );
                }
            }
            _ => {}
        }
    }
}

impl Sites<'_> {
    /// A `cable` target (S4's slice 3; `BuildTarget.cable_to`): its anchor a
    /// `beacon_anchor` and its `cable_to` each one of the seat's own Stakes
    /// by `b_NN`, two different ones, and no turn, as the sim's compile
    /// reads it (`E0519`); no box (`E0509`).
    fn cable_target(&mut self, at: &str, target: &BuildTarget) {
        let near = match target
            .anchor
            .as_ref()
            .and_then(|anchor| anchor.place.as_ref())
        {
            Some(location::Place::BeaconAnchor(beacon)) => own_stake(beacon),
            // A missing anchor is `E0101`'s and an empty one `E0111`'s, above.
            None => return,
            Some(_) => Err(strings::CABLE_ANCHOR_NOT_A_STAKE),
        };
        let Some(far) = target.cable_to.as_ref() else {
            self.out
                .emit(Diag::new("E0101", pointer::child(at, "cable_to")).arg("what", "`cable_to`"));
            return;
        };
        let far = own_stake(far);
        self.cable_ends(at, "anchor", near, far);
        if target.rotation_quarter_turns != 0 {
            self.out.emit(
                Diag::new("E0519", pointer::child(at, "rotation_quarter_turns"))
                    .arg("why", strings::CABLE_TURNED),
            );
        }
        if target.wall_box.is_some() {
            self.out.emit(
                Diag::new("E0509", pointer::child(at, "wall_box"))
                    .arg_text("id", &target.blueprint_id),
            );
        }
    }

    /// A cable's two ends, read (`own_stake`): each one of the seat's own
    /// Stakes, and two different ones (`E0519`).
    fn cable_ends(
        &mut self,
        at: &str,
        anchor: &str,
        near: Result<u32, &'static str>,
        far: Result<u32, &'static str>,
    ) {
        match (near, far) {
            (Err(why), _) => self
                .out
                .emit(Diag::new("E0519", pointer::child(at, anchor)).arg("why", why)),
            (_, Err(why)) => self
                .out
                .emit(Diag::new("E0519", pointer::child(at, "cable_to")).arg("why", why)),
            (Ok(near), Ok(far)) if near == far => self.out.emit(
                Diag::new("E0519", pointer::child(at, "cable_to"))
                    .arg("why", strings::CABLE_ONE_STAKE),
            ),
            (Ok(_), Ok(_)) => {}
        }
    }

    /// A `wall` target's own shape (S2's plan, decisions 10 and 40; `con4`'s
    /// `BuildTarget.wall_box`): the box is required, the wall is not turned,
    /// its anchor is a voxel inside the box, and the box is tall enough.
    ///
    /// **The height test is the half the file can decide.** A wall fills each
    /// column from the ground's top up to `max.z`, and `min.z` lies at or below
    /// the ground, so a column's wall is at most `max.z - min.z` voxels tall.
    /// When that is below `materials.wall_min_height_voxels`, no column can
    /// stand tall enough and `E0512` refuses the box. Where the ground actually
    /// is, the view does not say, so whether `min.z` reaches it and whether
    /// every column clears the minimum over it are the sim's to judge when it
    /// builds the wall (S2's `site`). Whether every column lies inside the
    /// holding beacon's sphere reads the view, and is the semantics stage's
    /// (`E0416`).
    fn wall(&mut self, at: &str, target: &BuildTarget) {
        if target.rotation_quarter_turns != 0 {
            let here = pointer::child(at, "rotation_quarter_turns");
            self.out.emit(
                Diag::new("E0511", here.clone())
                    .arg("found", target.rotation_quarter_turns)
                    .fix(
                        strings::FIX_DROP_ROTATION,
                        patch_remove(&here),
                        // A wall's rotation is 0 and nothing reads another.
                        Applicability::MachineApplicable,
                    ),
            );
        }
        let Some(wall_box) = target.wall_box.as_ref() else {
            self.out
                .emit(Diag::new("E0101", pointer::child(at, "wall_box")).arg("what", "`wall_box`"));
            return;
        };
        // A half-written box has no voxels to fill or to price, so each
        // missing corner is required, as the seal's price door needs it.
        let box_at = pointer::child(at, "wall_box");
        for (present, corner) in [
            (wall_box.min.is_some(), "min"),
            (wall_box.max.is_some(), "max"),
        ] {
            if !present {
                self.out.emit(
                    Diag::new("E0101", pointer::child(&box_at, corner))
                        .arg("what", pharmakos_proto::said!("`wall_box.{}`", corner)),
                );
            }
        }
        let (Some(low), Some(high)) = (wall_box.min.as_ref(), wall_box.max.as_ref()) else {
            return;
        };
        if low.x > high.x || low.y > high.y || low.z > high.z {
            // `E0406`'s: an inside-out box has no height and no inside.
            return;
        }
        let tall = i64::from(high.z).saturating_sub(i64::from(low.z));
        let least = i64::from(self.limits.wall_min_height_voxels());
        if tall < least {
            self.out.emit(
                Diag::new("E0512", pointer::child(at, "wall_box"))
                    .arg("found", tall)
                    .arg("min", least)
                    .map_ref(*low)
                    .map_ref(*high),
            );
        }
        let anchor_at = pointer::child(at, "anchor");
        match target
            .anchor
            .as_ref()
            .and_then(|anchor| anchor.place.as_ref())
        {
            // A target with no anchor, or none naming a place, is refused for
            // every blueprint by `build_target` above; it is not the wall's
            // question.
            None => {}
            Some(location::Place::Voxel(voxel)) => {
                let within = |value: i32, from: i32, to: i32| value >= from && value <= to;
                if !(within(voxel.x, low.x, high.x)
                    && within(voxel.y, low.y, high.y)
                    && within(voxel.z, low.z, high.z))
                {
                    self.out.emit(
                        Diag::new("E0417", pointer::child(&anchor_at, "voxel"))
                            .arg("found", strings::ANCHOR_OUTSIDE_BOX)
                            .map_ref(*voxel),
                    );
                }
            }
            Some(_) => self
                .out
                .emit(Diag::new("E0417", anchor_at).arg("found", strings::ANCHOR_NOT_A_VOXEL)),
        }
    }

    /// S2's Defend settings (`con4`; S2's plan, decision 13), as the file
    /// alone can judge them.
    ///
    /// **Requiredness follows the carrier.** An empty arm writes no field, so
    /// nothing is required of it here. Whether it is legal is the sim's refusal
    /// table's, which `crate::refusals` mirrors: an empty arm in a switch is a
    /// choice of writ the sim accepts (`compile_switch_settings`), and so,
    /// since S2's `dfnd` and `atk`, is an empty arm in a deploy's `initial`
    /// (decisions-log items 145 (5) and 146 (3) (j); `E0012` and `E0013` are
    /// raised by nothing now). An arm that
    /// writes anything in a deploy or a switch starts the beacon's settings
    /// from nothing, so it must write every required field. An edit
    /// (`set_mandate_settings`) writes only what it changes, so nothing is
    /// required of it, and what it does write is still held to its range.
    fn defend(&mut self, at: &str, defend: &DefendSettings, carrier: Carrier) {
        if *defend == DefendSettings::default() {
            return;
        }
        if carrier != Carrier::Edit {
            if defend.engagement_radius_pct == 0 {
                self.out.emit(
                    Diag::new("E0101", pointer::child(at, "engagement_radius_pct"))
                        .arg("what", "`engagement_radius_pct`"),
                );
            }
            if defend.pursue == i32::from(Pursue::Unspecified) {
                self.out
                    .emit(Diag::new("E0111", pointer::child(at, "pursue")).arg("field", "pursue"));
            }
        }
        if defend.engagement_radius_pct > 100 {
            self.range(
                at,
                "engagement_radius_pct",
                defend.engagement_radius_pct,
                strings::RANGE_ONE_TO_HUNDRED,
                Some(100),
            );
        }
        let protect_at = pointer::child(at, "protect");
        // Keyed on the entry's structure, through its derived `Debug` text:
        // two entries are the same exactly when they print the same, the lookup
        // is logarithmic rather than a scan per entry, and the key cannot fail
        // to build (the crate takes no `prost` dependency of its own, so the
        // entry's wire encoding is not in reach).
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for (index, entry) in defend.protect.iter().enumerate() {
            let here = pointer::at(&protect_at, index);
            match entry.asset.as_ref() {
                None => {
                    self.out
                        .emit(Diag::new("E0111", here.clone()).arg("field", "asset"));
                }
                Some(protected_asset::Asset::Beacon(beacon)) => {
                    let beacon_at = pointer::child(&here, "beacon");
                    // The sim compiles the entry's reference and refuses an
                    // unset one (`MissingBlock("beacon.ref")`).
                    check_beacon_ref(beacon, &beacon_at, self.out);
                    if let Some((selector, filter)) = selector_filter(beacon)
                        && Side::try_from(filter_side(filter)) == Ok(Side::EnemyKnown)
                    {
                        self.out.emit(
                            Diag::new("E0415", pointer::child(&beacon_at, selector))
                                .arg("role", strings::ROLE_PROTECT)
                                .arg("found", strings::RANKS_ENEMY)
                                .arg("wanted", strings::RANKS_OWN),
                        );
                    }
                }
                Some(protected_asset::Asset::MyCommander(_)) => {}
            }
            if entry.asset.is_none() {
                continue;
            }
            // A repeated entry is harmless (the guards escort it once), so it is
            // advice, W0502, and never a refusal: no rule refuses it (AGENTS.md
            // section 12, "don't invent rules").
            let key = format!("{entry:?}");
            match seen.get(&key) {
                Some(first) => self.out.emit(
                    Diag::new("W0502", here)
                        .arg("name", asset_name(entry))
                        .related(pointer::at(&protect_at, *first)),
                ),
                None => {
                    seen.insert(key, index);
                }
            }
        }
    }

    /// S2's Attack settings (`con4`; S2's plan, decision 14), as the file
    /// alone can judge them. Requiredness follows the carrier, as
    /// [`Sites::defend`] says.
    ///
    /// Whether a target named by its handle is the seat's own, and whether and
    /// how long ago it was seen, read the view, and are the semantics stage's
    /// (`E0414`, `E0418`, `W0720`).
    fn attack(&mut self, at: &str, attack: &AttackSettings, carrier: Carrier) {
        if *attack == AttackSettings::default() {
            return;
        }
        if carrier != Carrier::Edit {
            for (present, field) in [
                (attack.target.is_some(), "target"),
                (attack.staging.is_some(), "staging"),
                (attack.launch.is_some(), "launch"),
            ] {
                if !present {
                    self.out.emit(
                        Diag::new("E0101", pointer::child(at, field))
                            .arg("what", pharmakos_proto::said!("`{}`", field)),
                    );
                }
            }
            for (value, field) in [
                (attack.retarget, "retarget"),
                (attack.after_action, "after_action"),
            ] {
                if value == 0 {
                    self.out
                        .emit(Diag::new("E0111", pointer::child(at, field)).arg("field", field));
                }
            }
            if attack.waves == 0 {
                self.range(at, "waves", 0, strings::RANGE_ONE_OR_MORE, Some(1));
            }
        }
        if let Some(target) = attack.target.as_ref() {
            let target_at = pointer::child(at, "target");
            match target.target.as_ref() {
                None => self
                    .out
                    .emit(Diag::new("E0111", target_at).arg("field", "target")),
                Some(attack_target::Target::Beacon(beacon)) => {
                    self.attack_beacon(&target_at, beacon);
                }
                Some(
                    attack_target::Target::Voxel(_) | attack_target::Target::EnemyCommander(_),
                ) => {}
            }
        }
        if let Some(launch) = attack.launch.as_ref() {
            let launch_at = pointer::child(at, "launch");
            if launch.force_size.is_none() && launch.segment_ms.is_none() {
                self.out.emit(
                    Diag::new("E0101", launch_at.clone()).arg("what", strings::A_LAUNCH_CONDITION),
                );
            }
            if let Some(ms) = launch.segment_ms
                && ms < 0
            {
                negative(self.out, &launch_at, "segment_ms", ms);
            }
        }
        if let Some(retreat) = attack.retreat.as_ref() {
            let retreat_at = pointer::child(at, "retreat");
            if let Some(pct) = retreat.force_below_pct
                && !(1..=100).contains(&pct)
            {
                self.range(
                    &retreat_at,
                    "force_below_pct",
                    pct,
                    strings::RANGE_ONE_TO_HUNDRED,
                    Some(pct.clamp(1, 100)),
                );
            }
            if let Some(ms) = retreat.after_launch_ms
                && ms < 0
            {
                negative(self.out, &retreat_at, "after_launch_ms", ms);
            }
        }
        // `I0006` (decisions-log item 151 (2) (c) (4)): RETURN_FIRE stays
        // literal for a breach, so only a mortar whose beacon's `roe` is
        // FREE_FIRE shells one (the sim's `breach_shell`), and the mortars
        // belong to the seat's Build beacons, whose omitted `roe` reads as
        // RETURN_FIRE. Which mortars stand in range is the Push's, so the note
        // says the rule and claims nothing about them. Written true only, on
        // every carrier: an edit that allows a breach is told as a deploy is.
        if attack.breach_allowed == Some(true) {
            self.out
                .emit(Diag::new("I0006", pointer::child(at, "breach_allowed")));
        }
    }

    /// An Attack target named as a beacon: a reference that names one (the
    /// sim refuses an unset one), and a selector that ranks enemy beacons.
    fn attack_beacon(&mut self, target_at: &str, beacon: &BeaconRef) {
        let beacon_at = pointer::child(target_at, "beacon");
        check_beacon_ref(beacon, &beacon_at, self.out);
        match beacon.r#ref.as_ref() {
            Some(beacon_ref::Ref::Safest(_)) => self.out.emit(
                Diag::new("E0415", pointer::child(&beacon_at, "safest"))
                    .arg("role", strings::ROLE_ATTACK_TARGET)
                    .arg("found", strings::RANKS_SAFEST)
                    .arg("wanted", strings::RANKS_ENEMY),
            ),
            _ => {
                if let Some((selector, filter)) = selector_filter(beacon) {
                    // Read raw: a number `Side` does not name is
                    // `E0018`'s, and says nothing here.
                    let side = Side::try_from(filter_side(filter));
                    if matches!(side, Ok(Side::Unspecified | Side::Own)) {
                        self.out.emit(
                            Diag::new("E0415", pointer::child(&beacon_at, selector))
                                .arg("role", strings::ROLE_ATTACK_TARGET)
                                .arg("found", strings::RANKS_OWN)
                                .arg("wanted", strings::RANKS_ENEMY),
                        );
                    }
                }
            }
        }
    }

    /// `E0510`: a setting outside its range, with a Fix to `fixed` where
    /// there is an obvious nearest value.
    fn range(
        &mut self,
        at: &str,
        field: &'static str,
        found: u32,
        range: &'static str,
        fixed: Option<u32>,
    ) {
        let here = pointer::child(at, field);
        let mut diag = Diag::new("E0510", here.clone())
            .arg("field", field)
            .arg("found", found)
            .arg("range", range);
        if let Some(value) = fixed {
            diag = diag.fix(
                pharmakos_proto::said!("Set {} to {}", field, value),
                // `add`: the out-of-range value may be the absent one.
                patch_add(&here, &number(value)),
                Applicability::MaybeIncorrect,
            );
        }
        self.out.emit(diag);
    }

    /// `E0515`: a list's `clear_*` flag where it cannot stand (decisions-log
    /// item 184 (3)), as the sim's compile refuses it
    /// (`PlanError::ClearRefused`). The flag empties a list the beacon holds,
    /// so it stands alone in a `set_mandate_settings` row: beside a non-empty
    /// list of its own the row says two things, and in a new beacon's or a
    /// switched mandate's settings there is no list to empty.
    ///
    /// Where the settings start from nothing the flag changes nothing, so its
    /// Fix takes it out, machine-applicable. Beside a list, which of the two
    /// the author meant is theirs to say: the Fix takes the flag out, and keeps
    /// the list the row names, as a suggestion only.
    fn clears(&mut self, at: &str, settings: &MandateSettings, carrier: Carrier) {
        let (arm, list, clear, named) = match settings.mandate.as_ref() {
            Some(mandate_settings::Mandate::Build(build)) => (
                "build",
                "protected_areas",
                build.clear_protected_areas,
                !build.protected_areas.is_empty(),
            ),
            Some(mandate_settings::Mandate::Defend(defend)) => (
                "defend",
                "protect",
                defend.clear_protect,
                !defend.protect.is_empty(),
            ),
            Some(mandate_settings::Mandate::Attack(attack)) => (
                "attack",
                "avoid_areas",
                attack.clear_avoid_areas,
                !attack.avoid_areas.is_empty(),
            ),
            Some(mandate_settings::Mandate::Survey(survey)) => (
                "survey",
                "probe_areas",
                survey.clear_probe_areas,
                !survey.probe_areas.is_empty(),
            ),
            Some(mandate_settings::Mandate::Mine(_)) | None => return,
        };
        if !clear {
            return;
        }
        let (place, applicability) = if carrier != Carrier::Edit {
            (
                strings::CLEAR_FROM_NOTHING,
                Applicability::MachineApplicable,
            )
        } else if named {
            (strings::CLEAR_BESIDE_A_LIST, Applicability::MaybeIncorrect)
        } else {
            return;
        };
        let here = pointer::child(&pointer::child(at, arm), &format!("clear_{list}"));
        self.out.emit(
            Diag::new("E0515", here.clone())
                .arg_word("list", list)
                .arg("place", place)
                .fix(strings::FIX_DROP_CLEAR, patch_remove(&here), applicability),
        );
    }

    /// One `FeatureRef` under an arm it may stand under.
    fn feature(&mut self, feature: &FeatureRef, at: &str, arm: Arm<'_>) {
        let Some(chosen) = feature.r#ref.as_ref() else {
            self.out.emit(Diag::new("E0111", at).arg("field", "ref"));
            return;
        };
        let pick = match chosen {
            // A name is checked for existence by the resolve stage and for its
            // kind by the semantics stage; its shape here is a string.
            feature_ref::Ref::FeatureId(_) => return,
            feature_ref::Ref::Covered(_) => {
                if !matches!(arm, Arm::On { deploy: Some(_) }) {
                    self.out
                        .emit(Diag::new("E0409", pointer::child(at, "covered")));
                }
                return;
            }
            feature_ref::Ref::Vent(pick) => (pick.rank, pick.coverage),
            feature_ref::Ref::Seam(pick) => (pick.rank, pick.coverage),
        };
        let here = pointer::child(at, arm_name(chosen));
        let (rank, coverage) = pick;
        if rank == i32::from(Rank::Unspecified) {
            self.out.emit(
                Diag::new("E0111", pointer::child(&here, "rank"))
                    .arg("field", "rank")
                    .fix(
                        strings::FIX_RANK_NEAREST,
                        // `add`: an unset enum is written by leaving it out.
                        patch_add(
                            &pointer::child(&here, "rank"),
                            &Json::String("NEAREST".to_owned()),
                        ),
                        Applicability::MaybeIncorrect,
                    ),
            );
        }
        match arm {
            Arm::Covering | Arm::Toward if coverage == i32::from(Coverage::Unspecified) => {
                self.out.emit(
                    Diag::new("E0111", pointer::child(&here, "coverage"))
                        .arg("field", "coverage")
                        .fix(
                            strings::FIX_COVERAGE_UNCOVERED,
                            patch_add(
                                &pointer::child(&here, "coverage"),
                                &Json::String("UNCOVERED".to_owned()),
                            ),
                            Applicability::MaybeIncorrect,
                        ),
                );
            }
            Arm::On { .. } if coverage != i32::from(Coverage::Unspecified) => {
                self.out
                    .emit(Diag::new("E0411", pointer::child(&here, "coverage")).fix(
                        strings::FIX_DROP_COVERAGE,
                        // The member is present by construction (it is not the
                        // default), and taking it out changes nothing the sim
                        // reads, which is what makes the fix machine-applicable.
                        patch_remove(&pointer::child(&here, "coverage")),
                        Applicability::MachineApplicable,
                    ));
            }
            Arm::Covering | Arm::Toward | Arm::On { .. } => {}
        }
    }

    /// `I0003`: an omitted setting and the named default it reads as.
    fn default_note(&mut self, at: &str, field: &'static str, value: &'static str, fixable: bool) {
        let patch = fixable.then(|| patch_add_word(&pointer::child(at, field), value));
        self.default_note_with(at, field, value, patch);
    }

    /// [`Sites::default_note`] with the Fix's patch given whole, for a
    /// default whose spelling is not the word the note says (a number).
    fn default_note_with(
        &mut self,
        at: &str,
        field: &'static str,
        value: &'static str,
        patch: Option<String>,
    ) {
        if !self.out.takes_default_note() {
            return;
        }
        let here = pointer::child(at, field);
        let mut diag = Diag::new("I0003", here)
            .arg_word("field", field)
            .arg_word("value", value);
        if let Some(patch) = patch {
            diag = diag.fix(
                strings::FIX_WRITE_DEFAULT,
                patch,
                Applicability::MachineApplicable,
            );
        }
        self.out.emit(diag);
    }
}

/// An `on_fail` written out as its absence reads (S3's plan, decision 8),
/// as compact JSON text; `tests` holds it to `Action::Skip`'s name.
const SKIP_BLOCK: &str = r#"{"action":"SKIP"}"#;

/// What an omitted `roe` reads as on a beacon of this writ, as the schema
/// names the value (`"FREE_FIRE"`): the sim's own reading of an unset `roe`
/// (`pharmakos_sim::world::Roe::of_setting` with 0; decisions-log item 148
/// (2): a Defend or an Attack beacon fires freely, and every other returns
/// fire only), so the verifier's `I0003` note and plan-core's prose read one
/// rule and keep no copy of it (S3's `zerotitle`, fix pass 1).
///
/// **Total by type** (S3's `edlists`, from `zerotitle`'s second review): it
/// answers a value for every writ and has no "no reading" to answer, so no
/// caller can drop the `I0003` note on one. The sim's reading of an unset
/// `roe` on each writ is evaluated while this crate compiles (an inline
/// `const` block per writ): were the sim ever to give a writ no reading, the
/// build would stop here, never a run.
#[must_use]
pub fn omitted_roe(mandate: &mandate_settings::Mandate) -> Roe {
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::world::Roe as Reading;
    // Evaluated at compile time only: each use below sits in a `const` block,
    // where the `None` arm is a compile error, not a run-time panic.
    macro_rules! unset_reading {
        ($kind:expr) => {
            const {
                match Reading::of_setting(0, $kind) {
                    Some(reading) => reading,
                    None => panic!("the sim reads an unset `roe` on every writ"),
                }
            }
        };
    }
    let reading = match mandate {
        mandate_settings::Mandate::Build(_) => unset_reading!(MandateKind::Build),
        mandate_settings::Mandate::Defend(_) => unset_reading!(MandateKind::Defend),
        mandate_settings::Mandate::Attack(_) => unset_reading!(MandateKind::Attack),
        mandate_settings::Mandate::Survey(_) => unset_reading!(MandateKind::Survey),
        mandate_settings::Mandate::Mine(_) => unset_reading!(MandateKind::Mine),
    };
    match reading {
        Reading::Hold => Roe::HoldFire,
        Reading::Return => Roe::ReturnFire,
        Reading::Free => Roe::FreeFire,
    }
}

/// A ranking selector's JSON name and its filter, if `beacon` is one: the
/// three selectors that take a filter. A fixed id and `safest` are not.
fn selector_filter(beacon: &BeaconRef) -> Option<(&'static str, Option<&BeaconFilter>)> {
    match beacon.r#ref.as_ref()? {
        beacon_ref::Ref::Nearest(pick) => Some(("nearest", pick.filter.as_ref())),
        beacon_ref::Ref::Weakest(pick) => Some(("weakest", pick.filter.as_ref())),
        beacon_ref::Ref::MostThreatened(pick) => Some(("most_threatened", pick.filter.as_ref())),
        beacon_ref::Ref::BeaconId(_) | beacon_ref::Ref::Safest(_) => None,
    }
}

/// A filter's side as written, raw. No filter at all writes no side, which is
/// the side a bare selector has (`BeaconFilter`'s named exception: it reads
/// as `OWN`), so it is the same number.
fn filter_side(filter: Option<&BeaconFilter>) -> i32 {
    match filter {
        Some(found) => found.side,
        None => i32::from(Side::Unspecified),
    }
}

/// How `E0105` names a repeated protect-list entry.
fn asset_name(entry: &ProtectedAsset) -> Said {
    match entry.asset.as_ref() {
        Some(protected_asset::Asset::Beacon(beacon)) => match beacon.r#ref.as_ref() {
            Some(beacon_ref::Ref::BeaconId(id)) => {
                Said::from(pharmakos_proto::json::grammar::quoted(id))
            }
            Some(beacon_ref::Ref::Safest(_)) => Said::from("safest"),
            Some(beacon_ref::Ref::Nearest(_)) => Said::from("nearest"),
            Some(beacon_ref::Ref::Weakest(_)) => Said::from("weakest"),
            Some(beacon_ref::Ref::MostThreatened(_)) => Said::from("most_threatened"),
            None => Said::from("beacon"),
        },
        Some(protected_asset::Asset::MyCommander(_)) => Said::from(strings::MY_COMMANDER),
        None => Said::from("asset"),
    }
}

/// The JSON name of a `FeatureRef`'s arm, for a pointer.
pub(crate) const fn arm_name(chosen: &feature_ref::Ref) -> &'static str {
    match chosen {
        feature_ref::Ref::FeatureId(_) => "feature_id",
        feature_ref::Ref::Vent(_) => "vent",
        feature_ref::Ref::Seam(_) => "seam",
        feature_ref::Ref::Covered(_) => "covered",
    }
}

/// A beacon reference that names a beacon: a fixed id or one of the four
/// selectors, never nothing.
///
/// The same rule as [`check_location`], one level down. Which arm is set is not
/// this stage's business — a fixed id is resolved by [`crate::resolve`] and a
/// selector is late-bound and resolves at step start — but *that* one is set is.
fn check_beacon_ref(target: &BeaconRef, at: &str, out: &mut Builder) {
    if target.r#ref.is_none() {
        out.emit(Diag::new("E0111", at.to_owned()).arg("field", "ref"));
    }
}

/// One handler: its name, its condition, its firing limits and its body.
fn walk_handler(handler: &Handler, at: &str, limits: &Limits, out: &mut Builder) {
    if handler.id.is_empty() {
        out.emit(Diag::new("E0104", at).arg("what", "the handler"));
    }
    match handler.when.as_ref() {
        None => out.emit(Diag::new("E0106", at)),
        Some(when) => walk_condition_root(when, &pointer::child(at, "when"), out),
    }
    firing_limits(handler, at, limits, out);
    if handler.resume == i32::from(Resume::Unspecified) {
        out.emit(
            Diag::new("E0111", pointer::child(at, "resume"))
                .arg("field", "resume")
                .fix(
                    "Continue the route after the body",
                    // `add`: an unset enum is written by omitting the
                    // member, so a `replace` would have nothing to land on.
                    patch_add(
                        &pointer::child(at, "resume"),
                        &pharmakos_proto::json::Json::String("CONTINUE".to_owned()),
                    ),
                    Applicability::MaybeIncorrect,
                ),
        );
    }
    let body_at = pointer::child(at, "body");
    for (index, entry) in handler.body.iter().enumerate() {
        walk_route_entry(entry, &pointer::at(&body_at, index), out);
    }
    unique_names(
        handler.body.iter().map(|entry| entry.label.as_str()),
        &body_at,
        "within a handler body",
        "label",
        out,
    );
}

/// "Each rule has a cooldown >= 5 s and fires at most 1-8 times" (spec section
/// 10), with both numbers read from the rules table.
fn firing_limits(handler: &Handler, at: &str, limits: &Limits, out: &mut Builder) {
    let ceiling = limits.max_fires_max();
    if handler.max_fires < 1 || handler.max_fires > ceiling {
        let clamped = handler.max_fires.clamp(1, ceiling.max(1));
        out.emit(
            Diag::new("E0107", pointer::child(at, "max_fires"))
                .arg("found", handler.max_fires)
                .arg("max", ceiling)
                .fix(
                    pharmakos_proto::said!("Set max_fires to {}", clamped),
                    // `add`: the out-of-range value may be the *absent* one — a
                    // handler that never wrote `max_fires` reads as zero, which
                    // is below the floor of one and is what fires this.
                    patch_add(&pointer::child(at, "max_fires"), &number(clamped)),
                    Applicability::MaybeIncorrect,
                ),
        );
    }
    let floor = limits.handler_cooldown_min_ms();
    if handler.cooldown_ms < 0 {
        negative(out, at, "cooldown_ms", handler.cooldown_ms);
    } else if handler.cooldown_ms < floor {
        out.emit(
            Diag::new("E0108", pointer::child(at, "cooldown_ms"))
                .arg("found", handler.cooldown_ms)
                .arg("min", floor)
                .fix(
                    pharmakos_proto::said!("Set the cooldown to {} ms", floor),
                    // `add`, and here it matters most: this is the one
                    // `MACHINE_APPLICABLE` fix in the stage, so the editor
                    // applies it unattended — and a handler with no
                    // `cooldown_ms` at all is the ordinary way to be below the
                    // floor.
                    patch_add(&pointer::child(at, "cooldown_ms"), &number(floor)),
                    Applicability::MachineApplicable,
                ),
        );
    }
}

/// A duration that ran backwards (item 46).
fn negative(out: &mut Builder, at: &str, field: &'static str, found: i32) {
    out.emit(
        Diag::new("E0109", pointer::child(at, field))
            .arg("field", field)
            .arg("found", found)
            .fix(
                pharmakos_proto::said!("Set {} to 0", field),
                patch_replace(&pointer::child(at, field), &number(0)),
                Applicability::MaybeIncorrect,
            ),
    );
}

/// Names must be unique in the list that addresses them.
///
/// The route's labels are what a jump and `step_reached` name; a handler body's
/// labels are what a jump inside that body names; a handler's id is what
/// `rule_fired` names. Each list is checked against itself, which is the scope
/// the references actually use — a body label may repeat a route label without
/// ambiguity, and nothing in the vocabulary can confuse the two.
fn unique_names<'a>(
    names: impl Iterator<Item = &'a str>,
    at: &str,
    scope: &'static str,
    field: &'static str,
    out: &mut Builder,
) {
    // An ordered map rather than a linear scan, and the choice is load-bearing
    // twice over. `BTreeMap` keeps iteration order a function of the keys
    // (AGENTS.md section 4.6) where a `HashMap` would not; and the lookup is
    // logarithmic where the scan it replaces was linear, which over a list this
    // walks once made the whole check quadratic in the number of steps. This is
    // the one crate that reads hand-written files and the gateway calls QUICK on
    // every edit (spec section 11 budgets it at 5 ms p99), so the cost of a
    // large playbook is not hypothetical. Diagnostics are still emitted in index
    // order, so nothing about the report moves.
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, name) in names.enumerate() {
        if name.is_empty() {
            continue;
        }
        match seen.get(name) {
            Some(first) => out.emit(
                Diag::new("E0105", pointer::child(&pointer::at(at, index), field))
                    .arg_text("name", name)
                    .arg("scope", scope)
                    .related(pointer::child(&pointer::at(at, *first), field)),
            ),
            None => {
                seen.insert(name, index);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Conditions
// ---------------------------------------------------------------------------

/// One whole condition: its two limits, then its shape.
fn walk_condition_root(condition: &Condition, at: &str, out: &mut Builder) {
    let depth = tree_depth(condition);
    if depth > CONDITION_MAX_DEPTH {
        out.emit(
            Diag::new("E0204", at)
                .arg("found", depth)
                .arg("max", CONDITION_MAX_DEPTH),
        );
    }
    let nodes = tree_nodes(condition);
    if nodes > CONDITION_MAX_NODES {
        out.emit(
            Diag::new("E0205", at)
                .arg("found", nodes)
                .arg("max", CONDITION_MAX_NODES),
        );
    }
    walk_condition(condition, &mut Here::new(at), out);
}

/// How deeply a condition nests. A bare predicate is one level.
pub(crate) fn tree_depth(condition: &Condition) -> u32 {
    let inner = match condition.node.as_ref() {
        Some(condition::Node::All(all)) => all.items.iter().map(tree_depth).max().unwrap_or(0),
        Some(condition::Node::Any(any)) => any.items.iter().map(tree_depth).max().unwrap_or(0),
        Some(condition::Node::Not(not)) => not.item.as_deref().map_or(0, tree_depth),
        _ => 0,
    };
    inner.saturating_add(1)
}

/// How many nodes a condition holds, itself included.
pub(crate) fn tree_nodes(condition: &Condition) -> u32 {
    let inner: u32 = match condition.node.as_ref() {
        Some(condition::Node::All(all)) => all
            .items
            .iter()
            .map(tree_nodes)
            .fold(0, u32::saturating_add),
        Some(condition::Node::Any(any)) => any
            .items
            .iter()
            .map(tree_nodes)
            .fold(0, u32::saturating_add),
        Some(condition::Node::Not(not)) => not.item.as_deref().map_or(0, tree_nodes),
        _ => 0,
    };
    inner.saturating_add(1)
}

/// One condition node's shape, and then its children, with `here` at the
/// node. The pointer is built in place ([`Here`]) and copied only into a
/// diagnostic, so a well-formed tree costs no allocation per node (S3's
/// `vfyq`).
fn walk_condition(condition: &Condition, here: &mut Here, out: &mut Builder) {
    let Some(node) = condition.node.as_ref() else {
        out.emit(Diag::new("E0206", here.as_str()));
        return;
    };
    match node {
        condition::Node::All(all) => walk_group("all", &all.items, here, out),
        condition::Node::Any(any) => walk_group("any", &any.items, here, out),
        condition::Node::Not(not) => {
            let at = here.push("not");
            match not.item.as_ref() {
                None => out.emit(Diag::new("E0203", here.as_str()).arg("node", "not")),
                Some(inner) => {
                    let item_at = here.push("item");
                    walk_condition(inner, here, out);
                    here.pop(item_at);
                }
            }
            here.pop(at);
        }
        other => walk_predicate(other, here.as_str(), out),
    }
}

/// An `all` or `any` group: not empty, and each of its items.
fn walk_group(node: &'static str, items: &[Condition], here: &mut Here, out: &mut Builder) {
    let at = here.push(node);
    if items.is_empty() {
        out.emit(Diag::new("E0203", here.as_str()).arg("node", node));
    }
    let item_list = here.push("items");
    for (index, item) in items.iter().enumerate() {
        let item_at = here.push_index(index);
        walk_condition(item, here, out);
        here.pop(item_at);
    }
    here.pop(item_list);
    here.pop(at);
}

/// One leaf predicate: its comparison, its ranges, its durations. Each
/// pointer is built only for a diagnostic.
fn walk_predicate(node: &condition::Node, at: &str, out: &mut Builder) {
    match node {
        condition::Node::CmdrHpPct(predicate) => {
            if predicate.cmp() == pharmakos_proto::gp::v1::cmdr_hp_pct::Cmp::Unspecified {
                out.emit(Diag::new(
                    "E0201",
                    pointer::join(at, &["cmdr_hp_pct", "cmp"]),
                ));
            }
            percent(out, at, &["cmdr_hp_pct", "pct"], i64::from(predicate.pct));
        }
        condition::Node::CmdrTookDamageWithin(predicate) => {
            negative_under(out, at, "cmdr_took_damage_within", "ms", predicate.ms);
        }
        condition::Node::SegmentElapsed(predicate) => {
            compare(
                predicate.ms.as_ref(),
                at,
                "segment_elapsed",
                "ms",
                false,
                out,
            );
        }
        condition::Node::BeaconHpPct(predicate) => {
            beacon_ref(predicate.beacon.as_ref(), at, "beacon_hp_pct", out);
            compare(
                predicate.pct.as_ref(),
                at,
                "beacon_hp_pct",
                "pct",
                true,
                out,
            );
        }
        condition::Node::BeaconUnderAttack(predicate) => {
            beacon_ref(predicate.beacon.as_ref(), at, "beacon_under_attack", out);
            negative_under(
                out,
                at,
                "beacon_under_attack",
                "within_ms",
                predicate.within_ms,
            );
        }
        condition::Node::BeaconPowered(predicate) => {
            beacon_ref(predicate.beacon.as_ref(), at, "beacon_powered", out);
        }
        condition::Node::Treasury(predicate) => {
            compare(
                predicate.dollars.as_ref(),
                at,
                "treasury",
                "dollars",
                false,
                out,
            );
        }
        condition::Node::KwHeadroom(predicate) => {
            compare(predicate.kw.as_ref(), at, "kw_headroom", "kw", false, out);
        }
        condition::Node::StepReached(predicate) => {
            if predicate.label.is_empty() {
                out.emit(
                    Diag::new("E0101", pointer::join(at, &["step_reached", "label"]))
                        .arg("what", "`label`"),
                );
            }
        }
        condition::Node::RuleFired(predicate) => {
            if predicate.handler_id.is_empty() {
                out.emit(
                    Diag::new("E0101", pointer::join(at, &["rule_fired", "handler_id"]))
                        .arg("what", "`handler_id`"),
                );
            }
        }
        condition::Node::BeaconUnitsByRole(_)
        | condition::Node::BeaconMandate(_)
        | condition::Node::BeaconHasStructure(_)
        | condition::Node::EnemyUnitsNear(_)
        | condition::Node::EnemyBeaconKnown(_)
        | condition::Node::EnemyStructureNear(_)
        | condition::Node::KwSupply(_)
        | condition::Node::KwDraw(_) => walk_s3_predicate(node, at, out),
        condition::Node::HeardNear(predicate) => {
            near(predicate.near.as_ref(), at, HEARD_NEAR, out);
            radius(predicate.radius_voxels, at, HEARD_NEAR, out);
            freshness(predicate.freshness.as_ref(), at, HEARD_NEAR, out);
            // A voice is `E0032`'s, and a number `Sound` does not name `E0018`'s.
            if predicate.sound == i32::from(heard_near::Sound::Unspecified) {
                unset(out, at, &[HEARD_NEAR, "sound"], "sound");
            }
        }
        // The groups are walked by the caller.
        condition::Node::All(_) | condition::Node::Any(_) | condition::Node::Not(_) => {}
    }
}

/// The predicate that asks after a sound (M8's `ears4`): the only one that measures
/// from the commander, and whose freshness is of what was heard, not seen.
const HEARD_NEAR: &str = "heard_near";

/// One of S3's `con6` predicates, checked here by S3's `vfy6` behind the codes
/// that refused each one whole until S3's `pred` retired them (`E0020` to
/// `E0027`), so that no playbook is called qualifying that the sim's compile
/// then refuses (S3's plan, R4 the other way round). Every other node is
/// [`walk_predicate`]'s.
fn walk_s3_predicate(node: &condition::Node, at: &str, out: &mut Builder) {
    match node {
        condition::Node::BeaconUnitsByRole(predicate) => {
            beacon_ref(predicate.beacon.as_ref(), at, "beacon_units_by_role", out);
            if predicate.role == i32::from(Role::Unspecified) {
                unset(out, at, &["beacon_units_by_role", "role"], "role");
            }
            compare(
                predicate.count.as_ref(),
                at,
                "beacon_units_by_role",
                "count",
                false,
                out,
            );
        }
        condition::Node::BeaconMandate(predicate) => {
            beacon_ref(predicate.beacon.as_ref(), at, "beacon_mandate", out);
            // `BeaconMandate.mandate`'s own comment: reading the unset value
            // as "any writ" is `BeaconFilter.mandate`'s exception alone.
            if predicate.mandate == i32::from(MandateKind::Unspecified) {
                unset(out, at, &["beacon_mandate", "mandate"], "mandate");
            }
        }
        condition::Node::BeaconHasStructure(predicate) => {
            beacon_ref(predicate.beacon.as_ref(), at, "beacon_has_structure", out);
            blueprint(
                &predicate.blueprint_id,
                at,
                &["beacon_has_structure", "blueprint_id"],
                out,
            );
        }
        condition::Node::EnemyUnitsNear(predicate) => {
            near(predicate.near.as_ref(), at, "enemy_units_near", out);
            radius(predicate.radius_voxels, at, "enemy_units_near", out);
            compare(
                predicate.count.as_ref(),
                at,
                "enemy_units_near",
                "count",
                false,
                out,
            );
            freshness(predicate.freshness.as_ref(), at, "enemy_units_near", out);
        }
        condition::Node::EnemyBeaconKnown(predicate) => {
            freshness(predicate.freshness.as_ref(), at, "enemy_beacon_known", out);
        }
        condition::Node::EnemyStructureNear(predicate) => {
            near(predicate.near.as_ref(), at, "enemy_structure_near", out);
            radius(predicate.radius_voxels, at, "enemy_structure_near", out);
            match predicate.structure.as_ref() {
                // A choice with neither arm, said at the predicate, as an
                // unset `Location` is: there is no member under it to point at.
                None => unset(out, at, &["enemy_structure_near"], "structure"),
                Some(enemy_structure_near::Structure::BlueprintId(id)) => {
                    blueprint(id, at, &["enemy_structure_near", "blueprint_id"], out);
                }
                Some(enemy_structure_near::Structure::AnyKind(_)) => {}
            }
            freshness(
                predicate.freshness.as_ref(),
                at,
                "enemy_structure_near",
                out,
            );
        }
        condition::Node::KwSupply(predicate) => {
            compare(predicate.kw.as_ref(), at, "kw_supply", "kw", false, out);
        }
        condition::Node::KwDraw(predicate) => {
            compare(predicate.kw.as_ref(), at, "kw_draw", "kw", false, out);
        }
        _ => {}
    }
}

/// `E0111`: an unset choice at `at` plus `tail`, named `field`.
fn unset(out: &mut Builder, at: &str, tail: &[&str], field: &'static str) {
    out.emit(Diag::new("E0111", pointer::join(at, tail)).arg("field", field));
}

/// A predicate's blueprint id: written (`E0101`), a blueprint this build
/// knows (`E0506`), and one a structure row can be (`E0514`; S3's `pred`, fix
/// pass 1): a wall is voxels and nothing raises a Survey post, so a predicate
/// naming either could never be true. Which beacon has which structure is the
/// Push's, so any kind that can stand may be asked about, built or not.
fn blueprint(id: &str, at: &str, tail: &[&str], out: &mut Builder) {
    if id.is_empty() {
        out.emit(Diag::new("E0101", pointer::join(at, tail)).arg("what", "`blueprint_id`"));
        return;
    }
    match crate::blueprints::slots_of(id) {
        None => out.emit(Diag::new("E0506", pointer::join(at, tail)).arg_text("id", id)),
        Some(row) if !row.stands_as_a_structure() => {
            out.emit(Diag::new("E0514", pointer::join(at, tail)).arg_text("id", id));
        }
        Some(_) => {}
    }
}

/// An enemy predicate's `near`: present (`E0101`), naming a place (`E0111`),
/// as a beacon, naming one (`E0111`), and as the commander, in [`HEARD_NEAR`]
/// only (`E0423`).
fn near(place: Option<&NearPlace>, at: &str, predicate: &'static str, out: &mut Builder) {
    let Some(place) = place else {
        out.emit(Diag::new("E0101", pointer::join(at, &[predicate, "near"])).arg("what", "`near`"));
        return;
    };
    match place.place.as_ref() {
        None => unset(out, at, &[predicate, "near"], "place"),
        Some(near_place::Place::BeaconAnchor(beacon)) if beacon.r#ref.is_none() => {
            unset(out, at, &[predicate, "near", "beacon_anchor"], "ref");
        }
        Some(near_place::Place::MyCommander(_)) if predicate != HEARD_NEAR => {
            out.emit(
                Diag::new(
                    "E0423",
                    pointer::join(at, &[predicate, "near", "my_commander"]),
                )
                .arg("predicate", pharmakos_proto::said!("`{}`", predicate)),
            );
        }
        Some(_) => {}
    }
}

/// An enemy predicate's radius, which is required: 0 is no radius, and an
/// omitted one is not one of the header's named defaults (`playbook.proto`).
fn radius(found: u32, at: &str, predicate: &str, out: &mut Builder) {
    if found == 0 {
        out.emit(
            Diag::new("E0101", pointer::join(at, &[predicate, "radius_voxels"]))
                .arg("what", "`radius_voxels`"),
        );
    }
}

/// The window `E0209`'s Fix writes for a `KNOWN_WITHIN` with none (S3's
/// `vfyq2`): the one the vocabulary's three enemy skeletons write
/// (`crates/plan-core/src/vocabulary.rs`'s `enemy_knowledge_family`), so a
/// picked predicate and a fixed one start alike.
/// `crates/plan-core/tests/fix_window.rs` holds the two homes to one number.
/// The seconds are `strings::fix_window_seconds!`, which the Fix's title is
/// written from too.
const FIX_WINDOW_MS: i32 = strings::fix_window_seconds!() * 1_000;

/// `E0209`: "enemy predicates must declare freshness (`VISIBLE_NOW` or
/// `KNOWN_WITHIN` ms)" (spec section 10). A block left out, a kind left unset
/// and a `KNOWN_WITHIN` with no window each declare none; a negative window is
/// `E0109`, as every other duration's; and a window under `VISIBLE_NOW`, which
/// reads none, is `E0210` rather than silently dropped.
fn freshness(window: Option<&Freshness>, at: &str, predicate: &str, out: &mut Builder) {
    let (said, now, within, add) = if predicate == HEARD_NEAR {
        (
            strings::NOW_HEARD,
            strings::FIX_HEARD_NOW,
            strings::FIX_HEARD_WITHIN,
            strings::FIX_ADD_HEARD_WINDOW,
        )
    } else {
        (
            strings::NOW_IN_SIGHT,
            strings::FIX_VISIBLE_NOW,
            strings::FIX_KNOWN_WITHIN,
            strings::FIX_ADD_WINDOW,
        )
    };
    let Some(window) = window else {
        let here = pointer::join(at, &[predicate, "freshness"]);
        out.emit(Diag::new("E0209", here.clone()).fix(
            now,
            // `add`: the block is absent.
            patch_add(
                &here,
                &Json::Object(vec![(
                    "kind".to_owned(),
                    Json::String(freshness::Kind::VisibleNow.as_str_name().to_owned()),
                )]),
            ),
            Applicability::MaybeIncorrect,
        ));
        return;
    };
    match freshness::Kind::try_from(window.kind) {
        Ok(freshness::Kind::FreshnessUnspecified) => {
            let here = pointer::join(at, &[predicate, "freshness", "kind"]);
            let mut diag = Diag::new("E0209", here.clone());
            if window.known_within_ms > 0 {
                // A window is written, so the kind it needs is the likely one.
                diag = diag.fix(
                    within,
                    patch_add(
                        &here,
                        &Json::String(freshness::Kind::KnownWithin.as_str_name().to_owned()),
                    ),
                    Applicability::MaybeIncorrect,
                );
            }
            out.emit(diag);
        }
        Ok(freshness::Kind::VisibleNow) => {
            if window.known_within_ms != 0 {
                let here = pointer::join(at, &[predicate, "freshness", "known_within_ms"]);
                out.emit(
                    Diag::new("E0210", here.clone())
                        .arg("found", window.known_within_ms)
                        .arg("now", said)
                        .fix(
                            strings::FIX_DROP_WINDOW,
                            patch_remove(&here),
                            // The author may have meant KNOWN_WITHIN instead.
                            Applicability::MaybeIncorrect,
                        ),
                );
            }
        }
        Ok(freshness::Kind::KnownWithin) => {
            if window.known_within_ms < 0 {
                negative(
                    out,
                    &pointer::join(at, &[predicate, "freshness"]),
                    "known_within_ms",
                    window.known_within_ms,
                );
            } else if window.known_within_ms == 0 {
                let here = pointer::join(at, &[predicate, "freshness", "known_within_ms"]);
                out.emit(Diag::new("E0209", here.clone()).fix(
                    add,
                    // `add`: a window of 0 is the member left out or written
                    // as 0, one value in proto3. RFC 6902's `add` inserts a
                    // member that is not there and replaces one that is, and
                    // plan-core's patch addresses the member the file writes
                    // under either of the field's names, so the Fix applies
                    // to every spelling (`plan-core/tests/fixes_apply.rs`).
                    patch_add(&here, &number(FIX_WINDOW_MS)),
                    // A starting window, not one the author wrote.
                    Applicability::HasPlaceholders,
                ));
            }
        }
        // A number `Kind` does not name is `E0018`'s.
        Err(_) => {}
    }
}

/// [`negative`] for a predicate's duration, with the pointer built only when
/// the duration is negative.
fn negative_under(out: &mut Builder, at: &str, predicate: &str, field: &'static str, found: i32) {
    if found < 0 {
        negative(out, &pointer::child(at, predicate), field, found);
    }
}

/// A predicate's `BeaconRef`, which is required wherever it appears, and
/// names a beacon: a `{}` is an unset choice, which the sim's compile refuses
/// (`MissingBlock("beacon.ref")`), as [`check_beacon_ref`] says of every other
/// beacon a step names (S3's `vfy6`, the rule applied to every predicate).
fn beacon_ref(beacon: Option<&BeaconRef>, at: &str, predicate: &str, out: &mut Builder) {
    match beacon {
        None => out.emit(
            Diag::new("E0101", pointer::join(at, &[predicate, "beacon"])).arg("what", "`beacon`"),
        ),
        Some(found) if found.r#ref.is_none() => {
            unset(out, at, &[predicate, "beacon"], "ref");
        }
        Some(_) => {}
    }
}

/// A predicate's comparison, at `at` under `predicate`'s `field`: present,
/// with an operator, and in range if it is a percentage.
fn compare(
    value: Option<&IntCompare>,
    at: &str,
    predicate: &str,
    field: &'static str,
    is_percent: bool,
    out: &mut Builder,
) {
    let Some(comparison) = value else {
        out.emit(
            Diag::new("E0101", pointer::join(at, &[predicate, field]))
                .arg("what", pharmakos_proto::said!("`{}`", field)),
        );
        return;
    };
    if comparison.op() == int_compare::Op::Unspecified {
        out.emit(Diag::new(
            "E0201",
            pointer::join(at, &[predicate, field, "op"]),
        ));
    }
    if is_percent {
        percent(
            out,
            at,
            &[predicate, field, "value"],
            i64::from(comparison.value),
        );
    }
}

/// `E0202` when `found` is not a percentage, at `at` plus `tail`.
fn percent(out: &mut Builder, at: &str, tail: &[&str], found: i64) {
    if (0..=100).contains(&found) {
        return;
    }
    let here = pointer::join(at, tail);
    let clamped = found.clamp(0, 100);
    out.emit(Diag::new("E0202", here.as_str()).arg("found", found).fix(
        pharmakos_proto::said!("Clamp it to {}", clamped),
        patch_replace(&here, &number(clamped)),
        Applicability::MaybeIncorrect,
    ));
}

/// The ordinal of one of the seat's own Stakes a cable's end names by `b_NN`
/// (S4's slice 3), as the sim's compile reads it, or `E0519`'s `{why}`.
fn own_stake(beacon: &pharmakos_proto::gp::v1::BeaconRef) -> Result<u32, &'static str> {
    match beacon.r#ref.as_ref() {
        Some(beacon_ref::Ref::BeaconId(id)) => match pharmakos_sim::tables::parse_beacon_name(id) {
            Some(pharmakos_sim::tables::BeaconName::Own(ordinal)) => Ok(ordinal),
            _ => Err(strings::CABLE_END_NOT_OWN),
        },
        _ => Err(strings::CABLE_END_DESCRIBED),
    }
}

#[cfg(test)]
mod tests {
    //! S3's plan, task `con5b`: I0004 still reads an omitted threshold and a
    //! written 0 alike where the beacon's settings start from nothing, and an
    //! edit row, which changes only what it writes, gets no note.

    use crate::limits::Limits;
    use crate::report::Builder;
    use pharmakos_proto::gp::v1::Playbook;
    use pharmakos_proto::json;
    use pharmakos_sim::rules::RulesTable;

    fn playbook(route: &str) -> Playbook {
        let text = format!(
            concat!(
                "{{\"schema_version\":{{\"major\":1}},",
                "\"meta\":{{\"title\":\"i0004\",\"author_kind\":\"HUMAN\"}},",
                "\"declarative\":{{\"route\":[{route}]}},",
                "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
                "\"kind\":\"PLAYBOOK\"}}"
            ),
            route = route
        );
        json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
    }

    fn i0004_paths(route: &str) -> Vec<String> {
        let rules = RulesTable::load(std::path::Path::new("../../rules/rules.v1.json"))
            .expect("the committed rules table");
        let limits = Limits::from_rules(&rules).expect("the committed limits");
        let mut out = Builder::default();
        super::run(&playbook(route), &limits, &mut out);
        out.into_diagnostics()
            .into_iter()
            .filter(|diagnostic| diagnostic.code == "I0004")
            .map(|diagnostic| diagnostic.path)
            .collect()
    }

    fn placed(build: &str) -> String {
        format!(
            concat!(
                r#"{{"label":"p","place_beacon":{{"at":{{"voxel":{{"x":96,"y":11,"z":62}}}},"#,
                r#""initial":{{"priority":"NORMAL","mandate":{{"roe":"RETURN_FIRE","build":{build}}}}}}}}}"#
            ),
            build = build
        )
    }

    const PLACED_AT: &str =
        "/declarative/route/0/place_beacon/initial/mandate/build/repair_threshold_pct";

    #[test]
    fn the_skip_block_is_skip_written_out() {
        let written = pharmakos_proto::json::read(super::SKIP_BLOCK).expect("the block is JSON");
        let action = super::Action::Skip.as_str_name().to_owned();
        assert_eq!(
            written,
            pharmakos_proto::json::Json::Object(vec![(
                "action".to_owned(),
                pharmakos_proto::json::Json::String(action),
            )])
        );
    }

    #[test]
    fn a_written_zero_in_a_new_beacons_settings_is_noted() {
        assert_eq!(
            i0004_paths(&placed(r#"{"repair_threshold_pct":0}"#)),
            vec![PLACED_AT.to_owned()]
        );
        assert_eq!(i0004_paths(&placed("{}")), vec![PLACED_AT.to_owned()]);
        assert!(i0004_paths(&placed(r#"{"repair_threshold_pct":50}"#)).is_empty());
    }

    #[test]
    fn a_written_zero_in_an_edit_row_is_not_noted() {
        let edit = concat!(
            r#"{"label":"v","interface":{"beacon":{"beacon_id":"b_00"},"rows":["#,
            r#"{"set_mandate_settings":{"build":{"repair_threshold_pct":0}}}"#,
            r#"]},"timeout_ms":120000}"#
        );
        assert!(i0004_paths(edit).is_empty());
    }

    /// Every diagnostic `route` raises with `code`, as (path, fix applicability).
    fn raised(route: &str, code: &str) -> Vec<(String, Vec<i32>)> {
        let rules = RulesTable::load(std::path::Path::new("../../rules/rules.v1.json"))
            .expect("the committed rules table");
        let limits = Limits::from_rules(&rules).expect("the committed limits");
        let mut out = Builder::default();
        super::run(&playbook(route), &limits, &mut out);
        out.into_diagnostics()
            .into_iter()
            .filter(|diagnostic| diagnostic.code == code)
            .map(|diagnostic| {
                let fixes = diagnostic
                    .suggestions
                    .iter()
                    .map(|fix| fix.applicability)
                    .collect();
                (diagnostic.path, fixes)
            })
            .collect()
    }

    fn edit(settings: &str) -> String {
        format!(
            concat!(
                r#"{{"label":"v","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":["#,
                r#"{{"set_mandate_settings":{settings}}}"#,
                r#"]}},"timeout_ms":120000}}"#
            ),
            settings = settings
        )
    }

    const AREA: &str = r#"{"min":{"x":1,"y":1,"z":1},"max":{"x":2,"y":2,"z":2}}"#;

    /// Decisions-log item 184 (3): a lone clear in an edit row is legal;
    /// beside entries of its own list it is `E0515` with a suggestion, and
    /// in a new beacon's or a switch's settings `E0515` with a
    /// machine-applicable Fix, at every one of the four lists.
    #[test]
    fn a_clear_stands_alone_in_an_edit_row_and_nowhere_else() {
        use pharmakos_proto::gp::api::v1::patch_suggestion::Applicability;
        let maybe = i32::from(Applicability::MaybeIncorrect);
        let machine = i32::from(Applicability::MachineApplicable);
        for (arm, list, entry) in [
            ("build", "protected_areas", AREA),
            ("survey", "probe_areas", AREA),
            ("defend", "protect", r#"{"my_commander":{}}"#),
            ("attack", "avoid_areas", AREA),
        ] {
            let lone = format!(r#"{{"{arm}":{{"clear_{list}":true}}}}"#);
            assert!(raised(&edit(&lone), "E0515").is_empty(), "{lone}");
            let both = format!(r#"{{"{arm}":{{"clear_{list}":true,"{list}":[{entry}]}}}}"#);
            assert_eq!(
                raised(&edit(&both), "E0515"),
                vec![(
                    format!(
                        "/declarative/route/0/interface/rows/0/set_mandate_settings/{arm}/clear_{list}"
                    ),
                    vec![maybe]
                )],
                "{both}"
            );
            let switch = format!(
                concat!(
                    r#"{{"label":"v","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":["#,
                    r#"{{"set_mandate":{lone}}}"#,
                    r#"]}},"timeout_ms":120000}}"#
                ),
                lone = lone
            );
            assert_eq!(
                raised(&switch, "E0515"),
                vec![(
                    format!("/declarative/route/0/interface/rows/0/set_mandate/{arm}/clear_{list}"),
                    vec![machine]
                )],
                "{switch}"
            );
        }
        let placed = placed(r#"{"clear_protected_areas":true}"#);
        assert_eq!(
            raised(&placed, "E0515"),
            vec![(
                "/declarative/route/0/place_beacon/initial/mandate/build/clear_protected_areas"
                    .to_owned(),
                vec![machine]
            )]
        );
    }

    /// Decisions-log item 184 (3): only an omitted `pillar_spacing` is
    /// noted as reading 0, and its Fix writes the 0 now that a written 0 is
    /// told apart from an omitted one.
    #[test]
    fn only_an_omitted_pillar_spacing_is_noted_and_its_fix_writes_zero() {
        let mine = |settings: &str| {
            format!(
                concat!(
                    r#"{{"label":"p","place_beacon":{{"at":{{"voxel":{{"x":96,"y":11,"z":62}}}},"#,
                    r#""initial":{{"mandate":{{"roe":"RETURN_FIRE","mine":{settings}}}}}}}}}"#
                ),
                settings = settings
            )
        };
        let at = "/declarative/route/0/place_beacon/initial/mandate/mine/pillar_spacing";
        let notes = |route: &str| {
            let rules = RulesTable::load(std::path::Path::new("../../rules/rules.v1.json"))
                .expect("the committed rules table");
            let limits = Limits::from_rules(&rules).expect("the committed limits");
            let mut out = Builder::default();
            super::run(&playbook(route), &limits, &mut out);
            out.into_diagnostics()
                .into_iter()
                .filter(|diagnostic| diagnostic.code == "I0003" && diagnostic.path == at)
                .map(|diagnostic| {
                    diagnostic
                        .suggestions
                        .iter()
                        .map(|fix| fix.json_patch.clone())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            notes(&mine(r#"{"seam_choice":"NEAREST"}"#)),
            vec![vec![format!(r#"[{{"op":"add","path":"{at}","value":0}}]"#)]]
        );
        assert!(notes(&mine(r#"{"seam_choice":"NEAREST","pillar_spacing":0}"#)).is_empty());
    }

    /// S3's `edlists` (from `zerotitle`'s second review): an omitted `roe`
    /// reads as a value on every writ, the sim's (decisions-log item 148
    /// (2)): free fire on Defend and Attack, return fire on the rest. The
    /// answer is a value, never "none", so the `I0003` note cannot be dropped.
    #[test]
    fn an_omitted_roe_reads_as_a_value_on_every_writ() {
        use pharmakos_proto::gp::v1::mandate_settings::{Mandate, Roe};
        use pharmakos_proto::gp::v1::{
            AttackSettings, BuildSettings, DefendSettings, MineSettings, SurveySettings,
        };
        let cases = [
            (Mandate::Build(BuildSettings::default()), Roe::ReturnFire),
            (Mandate::Defend(DefendSettings::default()), Roe::FreeFire),
            (Mandate::Attack(AttackSettings::default()), Roe::FreeFire),
            (Mandate::Survey(SurveySettings::default()), Roe::ReturnFire),
            (Mandate::Mine(MineSettings::default()), Roe::ReturnFire),
        ];
        for (mandate, reading) in cases {
            assert_eq!(super::omitted_roe(&mandate), reading, "{mandate:?}");
        }
    }
}
