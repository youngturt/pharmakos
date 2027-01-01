// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The string table's `plan-core` section: every English word `render_plan`
//! can put in front of a player, in one place.
//!
//! PLACEHOLDER: the one project-wide string table — owner, S6, with the editor.
//!
//! Spec section 11 says
//! every user-facing string in v1 is English and lives in *one* table: the
//! user interface, the diagnostic catalogue, and "the plain-language playbook
//! rendering", which is this crate's. `pharmakos-verifier`'s `strings` module
//! carries the same note and the same PLACEHOLDER. Who assembles the single
//! table, where it lives and what its wording is settles with the editor at
//! **S6** and is the **owner's** call; the skeleton plan carries this
//! PLACEHOLDER against T8 by name. Until then a phrase is written here once
//! and read by everyone from here, so there is one wording to move rather than
//! forty call sites to find.
//!
//! # Why the wording is a golden
//!
//! `tests/golden/plan-core/expand_east/expected.prose.txt` byte-compares the
//! rendering. Its README says what a diff means: "Either a template string
//! changed (say so; it is the one the player reads) or the plan itself renders
//! differently, which is a semantic change wearing a typographic disguise."
//! Changing a constant in this file is the first of those, and it is a
//! one-line explanation in the pull request rather than a mystery.
//!
//! # What these sentences may claim
//!
//! Only what the file and the rules table say. Decisions-log item 97 is
//! explicit that T8 "claims nothing in `render_plan` that a scenario would
//! have to assert differently later", so the prose states the playbook's own
//! content, the interface-time arithmetic, and the size meter — and says
//! nothing about travel, arrival, outcomes, or the segment's length, none of
//! which is arithmetic over the file.

// --- Headings ---------------------------------------------------------------

/// The route section.
pub const HEADING_ROUTE: &str = "Route";
/// The handlers section. "Rules" is the player-facing word (spec section 13's
/// rule list); `handlers` is the schema's.
pub const HEADING_RULES: &str = "Rules";
/// The `fallback` block.
pub const HEADING_FALLBACK: &str = "Fallback";
/// The per-playbook switches.
pub const HEADING_OPTIONS: &str = "Options";
/// The size meter and the interface-time total.
pub const HEADING_BUDGET: &str = "Budget";

// --- The envelope -----------------------------------------------------------

/// Shown when a playbook has no title.
pub const UNTITLED: &str = "Untitled playbook";
/// `meta.author_kind` = HUMAN.
pub const AUTHOR_HUMAN: &str = "Written by hand.";
/// `meta.author_kind` = BUILTIN: every playbook instantiated from the
/// library, the player's included, and the safe playbook the gateway files.
/// It used to read "Filed by the built-in operator.", which showed on a
/// playbook the player chose and edited (the demo's F5); decision 8 of S1's
/// plan, ruled by item 128, is this sentence, true of Easy's too.
pub const AUTHOR_BUILTIN: &str = "Written from a built-in template.";
/// `meta.author_kind` = SCRIPT, which the verifier rejects in v1.
pub const AUTHOR_SCRIPT: &str = "Written by a script, which v1 does not accept.";
/// `meta.author_kind` unset, which the verifier rejects.
pub const AUTHOR_UNKNOWN: &str = "Written by nobody the file names.";
/// `kind` = TEMPLATE.
pub const KIND_TEMPLATE: &str = "A template, not a playbook: instantiate it before sealing it.";
/// `kind` = SAMPLE.
pub const KIND_SAMPLE: &str = "A sample, shipped to be read and copied.";

// --- Steps ------------------------------------------------------------------

/// A step whose `kind` oneof is unset.
pub const STEP_NOTHING: &str = "do nothing, which is not a step the verifier accepts";
/// `move`.
pub const STEP_MOVE: &str = "walk to";
/// `move` with `pace` = DIRECT.
pub const PACE_DIRECT: &str = ", directly";
/// `move` with `pace` = `AVOID_KNOWN_THREATS`.
pub const PACE_AVOID: &str = ", avoiding known threats";
/// `interface`.
pub const STEP_INTERFACE: &str = "interface with";
/// `place_beacon`.
pub const STEP_PLACE_BEACON: &str = "place a beacon at";
/// `wait_until`.
pub const STEP_WAIT_UNTIL: &str = "wait until";
/// `hold`.
pub const STEP_HOLD: &str = "hold for";
/// `broadcast`, which needs a Radio Mast and arrives at S4.
pub const STEP_BROADCAST: &str = "broadcast over the radio";

// --- Guards -----------------------------------------------------------------

/// `skip_if`.
pub const GUARD_SKIP_IF: &str = "Skip this step if";
/// `timeout_ms`.
pub const GUARD_TIMEOUT: &str = "Give up after";
/// `on_fail` = SKIP.
pub const ON_FAIL_SKIP: &str = "On failure, move on to the next step.";
/// `on_fail` = `ABORT_ROUTE`.
pub const ON_FAIL_ABORT: &str = "On failure, abandon the route.";
/// `on_fail` = `JUMP_FORWARD`.
pub const ON_FAIL_JUMP: &str = "On failure, jump forward to";

// --- Interface rows ---------------------------------------------------------

/// `set_mandate`.
pub const ROW_SET_MANDATE: &str = "switch it to";
/// `set_mandate_settings`.
pub const ROW_SET_SETTINGS: &str = "change its mandate settings";
/// `set_priority`.
pub const ROW_SET_PRIORITY: &str = "set its Quartermaster priority to";
/// `set_kin_tag` (M5's `study1k`), before the setting's chip.
pub const ROW_SET_KIN_TAG: &str = "set its kin tag";
/// `set_say` (M8's `voice2a`), before the Stake's own list.
pub const ROW_SAY_STAKE: &str = "let it say by radio";
/// Before its units' list.
pub const ROW_SAY_UNITS: &str = "and its units";
/// An empty list of a `set_say` row.
pub const SAY_NOTHING: &str = "nothing";
/// Between two entries of a list, the first of which is said first.
pub const SAY_THEN: &str = ", then ";
/// `recycle`.
pub const ROW_RECYCLE: &str = "recycle it and its structures";
/// `recycle_structure`, before the structure's column (decisions-log item
/// 249).
pub const ROW_RECYCLE_STRUCTURE: &str = "recycle its structure on column";
/// A `recycle_structure` row with no voxel, which the verifier refuses.
pub const ROW_RECYCLE_NO_STRUCTURE: &str = "recycle a structure the row does not name";
/// `press` with `kind: VOUCH` (S4's slice 2): the Keybearer vouches for the
/// Stake by hand.
pub const ROW_PRESS_VOUCH: &str = "vouch for it by hand";
/// `press` with `kind: COMMISSION` (S4's slice 3): the Keybearer puts the
/// Stake on the seat's roll.
pub const ROW_PRESS_COMMISSION: &str = "put it on the roll by hand";
/// `press` with `kind: STRIKE` (S4's slice 3): the Keybearer takes the Stake
/// off the seat's roll.
pub const ROW_PRESS_STRIKE: &str = "strike it from the roll by hand";
/// `press` with `kind: UNDERWRITE` (M4, surety; holdfast.md, section 7).
pub const ROW_PRESS_UNDERWRITE: &str =
    "underwrite it by hand, so it vouches for every entered Stake of yours in its holding";
/// `press` with `kind: SCAN` (M5, research; study.md, section 3.3).
pub const ROW_PRESS_SCAN: &str = "scan it by hand, which takes longer for each machine stripped there: what was stripped is \
     mended and a doubt ends, and where nothing is found its benches keep their loose proof and \
     gain a countersign";
/// `press` with `kind: KEY` (M8's `voice2a`; signals.md, section 4), before its page's beats.
pub const ROW_PRESS_KEY: &str = "put it on the air by hand, with a fresh page of";
/// What follows the page's beats.
pub const ROW_PRESS_KEY_BEATS: &str = "beats, so it and its units have a set to speak with";
/// A `press` row of no kind, which the verifier refuses.
pub const ROW_PRESS_NOTHING: &str = "press its key-core for no kind the row names";
/// `tamper` with `act: STRIP_MACHINE` (M6; study.md, section 3.5), before the
/// machine's column.
pub const ROW_STRIP_MACHINE: &str = "strip its machine on column";
/// `tamper` with `act: STRIP_MACHINE` and no machine, which the verifier
/// refuses.
pub const ROW_STRIP_NO_MACHINE: &str = "strip a machine the row does not name";
/// `tamper` with `act: STRIP_STAKE` (M6).
pub const ROW_STRIP_STAKE: &str = "strip the whole Stake at its key-core";
/// A `tamper` row of no act, which the verifier refuses.
pub const ROW_TAMPER_NOTHING: &str = "tamper with it by no act the row names";
/// Before a visit's time where what the commander finds there decides it: the
/// longest it can take.
pub const UP_TO: &str = "up to ";
/// `add_build_target`.
pub const ROW_ADD_TARGET: &str = "add a build target:";
/// A `wall` target's box, before its first corner (`BuildTarget.wall_box`).
pub const WALL_BOX_FROM: &str = "filling the box from";
/// A point Build target written at a voxel, after its anchor, in a row and in
/// `get_beacon`'s line alike: its structure stands on the ground of that
/// column as the ground lies when it is bought (decisions-log item 247).
pub const TARGET_STANDS_ON_THE_GROUND: &str = "standing on that column's ground";
/// After [`TARGET_STANDS_ON_THE_GROUND`], for a blueprint terraform levels
/// for (any but a wall and a Generator): the height written is the level
/// terraform works the ground toward first (decisions-log item 247).
pub const TARGET_HEIGHT_IS_THE_LEVEL: &str = "its height the level terraform works toward";
/// A `wall` target's box, before its second corner.
pub const WALL_BOX_TO: &str = "to";
/// `remove_build_target`.
pub const ROW_REMOVE_TARGET: &str = "remove the build target at";
/// `queue_structure`.
pub const ROW_QUEUE: &str = "queue a";
/// `install_rote`, before the rote's name.
pub const ROW_INSTALL_ROTE: &str = "install the rote";
/// An `install_rote` row with neither a rote nor a turn.
pub const ROW_INSTALL_NOTHING: &str = "install nothing, which is not a row the verifier accepts";
/// A rote the file gives no name.
pub const ROTE_NO_NAME: &str = "with no name";
/// Between a rote's name and the machine it is written for.
pub const ROTE_FOR: &str = "for the machine";
/// A rote that names no machine.
pub const ROTE_NO_MACHINE: &str = "for no machine";
/// A rote with no cards.
pub const ROTE_NO_CARDS: &str = "with no cards";
/// Before a card's place in its rote, from 1.
pub const ROTE_CARD: &str = "card";
/// Before a card's reading.
pub const ROTE_WHEN: &str = "when";
/// Between a card's place and its rote's id, in a list member's title: "card
/// 2 of the rote twice" (decisions-log item 255).
pub const MEMBER_OF_ROTE: &str = "of the rote";
/// A card the file gives no label, where its label would stand: the label's
/// chip (decisions-log item 255).
pub const CARD_NO_LABEL: &str = "no label";
/// Before a Sentry's facing on an `add_build_target` row (decisions-log item
/// 255).
pub const TARGET_FACING: &str = "facing";
/// `gp.v1.Reading.motion_in_arc`.
pub const READING_MOTION_IN_ARC: &str = "something moves in its arc";
/// `gp.v1.Reading.answered` (S4's slice 2).
pub const READING_ANSWERED: &str = "a contact it challenged has answered";
/// `gp.v1.Reading.unanswered_in_arc` (S4's slice 2).
pub const READING_UNANSWERED_IN_ARC: &str =
    "something moves in its arc that has not answered its challenge";
/// `gp.v1.Reading.marked_in_range` (S4's slice 3; from M7 the machine's own
/// sight, decisions-log item 354, and for a mortar the place the mark names,
/// `sense1b2-marks`).
pub const READING_MARKED_IN_RANGE: &str = "a contact a Stake not in doubt marked is within its \
     reach and its own sight, or was marked within a mortar's reach, in any direction";
/// `gp.v1.Reading.motion_in_reach` (M3; decisions-log item 299).
pub const READING_MOTION_IN_REACH: &str = "something moves within its reach";
/// `gp.v1.Reading.unanswered_in_reach` (M3; decisions-log item 299).
pub const READING_UNANSWERED_IN_REACH: &str =
    "something moves within its reach that has not answered its challenge";
/// `gp.v1.Reading.stranger_in_holding` (M5, the arming alg).
pub const READING_STRANGER_IN_HOLDING: &str =
    "a contact that has not answered its challenge stands in its Stake's holding";
/// `gp.v1.Reading.unconfirmed_in_range` (M6; read as [`READING_MARKED_IN_RANGE`]
/// is from M7).
pub const READING_UNCONFIRMED_IN_RANGE: &str = "a contact only Stakes in doubt marked is within \
     its reach and its own sight, or was marked within a mortar's reach, in any direction";
/// `gp.v1.Reading.structure_in_sight` (M7's `sense1b2-marks`).
pub const READING_STRUCTURE_IN_SIGHT: &str =
    "an enemy building or Stake stands within its own sight, in any direction";
/// A card whose reading is absent or unset.
pub const READING_NOTHING: &str = "nothing the file names happens";
/// Before the cards a rote may act on at a Commissioned Stake (S4's slice 3).
pub const GRADE_AT_COMMISSIONED: &str = "at a Commissioned Stake";
/// Before the cards a rote may act on at a Vouched Stake (S4's slice 2).
pub const GRADE_AT_VOUCHED: &str = "at a Vouched Stake";
/// Before the cards a rote may act on at an Unkeyed Stake (S4's slice 2).
pub const GRADE_AT_UNKEYED: &str = "at an Unkeyed Stake";
/// Where no card of a rote may act at a grade (S4's slice 2): the machine
/// holds its fire there.
pub const GRADE_NO_CARD: &str = "no card, so it holds its fire";
/// `gp.v1.CardAction.fire`.
pub const ACT_FIRE: &str = "fire";
/// `gp.v1.Fire.Check.CHECK_UNSPECIFIED`: a raw shot (M5).
pub const CHECK_NONE: &str = "with no check";
/// `gp.v1.Fire.Check.CLEAR_LINE` (M5, the clear-line alg).
pub const CHECK_CLEAR_LINE: &str = "only with a clear line";
/// `gp.v1.Fire.Check.CLEAR_BLAST` (M5, the clear-blast alg).
pub const CHECK_CLEAR_BLAST: &str = "only with a clear blast";
/// `gp.v1.Fire.Chooser.CHOOSER_UNSPECIFIED`: the nearest (M5).
pub const CHOOSE_NEAREST: &str = "at the nearest";
/// `gp.v1.Fire.Chooser.FURTHEST_FROM_OWN` (M5, the target-choice alg).
pub const CHOOSE_FURTHEST_FROM_OWN: &str = "at the one furthest from its own";
/// `gp.v1.Fire.Chooser.NEAREST_MY_STAKE` (M5, the target-choice alg).
pub const CHOOSE_NEAREST_MY_STAKE: &str = "at the one nearest its Stake";
/// `gp.v1.Fire.Chooser.MARKED_FIRST` (M5, the target-choice alg).
pub const CHOOSE_MARKED_FIRST: &str = "at a marked one first";
/// `gp.v1.CardAction.hold_fire` (S4's slice 2).
pub const ACT_HOLD_FIRE: &str = "hold fire";
/// `gp.v1.CardAction.mark` (S4's slice 3).
pub const ACT_MARK: &str = "mark it for the network";
/// A card whose action is absent or unset.
pub const ACT_NOTHING: &str = "do nothing the file names";
/// An `install_rote` row's reline (M5), before the House's voxel.
pub const ROW_RELINE: &str = "set the Proving House at";
/// A reline, before the line the House is to study; and a Proving House
/// target, before its line.
pub const RELINE_TO_STUDY: &str = "to study";
/// A Proving House target's line, before the line (M5).
pub const TARGET_STUDIES: &str = "studying";
/// `gp.v1.BuildTarget.Line.JUDGEMENT` (M5).
pub const LINE_JUDGEMENT: &str = "judgement";
/// `gp.v1.BuildTarget.Line.KIN` (M5).
pub const LINE_KIN: &str = "kin";
/// A line the file leaves unset, which the verifier refuses (`E0524`).
pub const LINE_NONE: &str = "no line";
/// An `install_rote` row's turn, before the tower's voxel.
pub const ROW_TURN: &str = "turn the Sentry at";
/// A turn, before the way the Sentry is to face.
pub const TURN_TO_FACE: &str = "to face";
/// `rotation_quarter_turns` 0.
pub const FACING_NORTH: &str = "north";
/// `rotation_quarter_turns` 1.
pub const FACING_EAST: &str = "east";
/// `rotation_quarter_turns` 2.
pub const FACING_SOUTH: &str = "south";
/// `rotation_quarter_turns` 3.
pub const FACING_WEST: &str = "west";
/// A `rotation_quarter_turns` past 3, before the number.
pub const FACING_NONE: &str = "a way nothing faces: quarter turns";
/// A row whose oneof is unset.
pub const ROW_NOTHING: &str = "change nothing, which is not a row the verifier accepts";

// --- Places and selectors ---------------------------------------------------

/// A fixed voxel.
pub const PLACE_VOXEL: &str = "voxel";
/// `Location` with no `place` set.
pub const PLACE_NOWHERE: &str = "nowhere the file names";
/// `BeaconRef.safest`, and `Location.safest`.
pub const BEACON_SAFEST: &str = "the safest own beacon";
/// `BeaconRef.nearest`.
pub const BEACON_NEAREST: &str = "the nearest";
/// `BeaconRef.weakest`.
pub const BEACON_WEAKEST: &str = "the weakest";
/// `BeaconRef.most_threatened`.
pub const BEACON_MOST_THREATENED: &str = "the most threatened";
/// A selector's own beacons.
pub const SIDE_OWN: &str = "own";
/// A selector's known enemy beacons.
pub const SIDE_ENEMY: &str = "known enemy";
/// The noun a selector ends on.
pub const BEACON_NOUN: &str = "beacon";
/// A selector that filters on tags.
pub const TAGGED: &str = "tagged";
/// `BeaconRef` with no `ref` set.
pub const BEACON_NONE: &str = "no beacon the file names";
/// Reminds the reader when a selector resolves (spec section 13's chip text).
pub const SELECTOR_NOTE: &str = "resolves when the step starts";
/// The same for an Attack target's selector, which the sim reads when the
/// force is ready to launch (S2's `atk2`).
pub const ATTACK_SELECTOR_NOTE: &str = "chosen when the force launches";

// --- Targeting's sites and features -----------------------------------------
//
// docs/design/targeting.md, "Names", "Descriptions (S1)" and "Sites". These
// replace the two placeholder phrases S1's targeting proto rendered the arms
// with ("... (not in this build yet)"), which lived at the call site until S1's
// targeting verifier (task `tgtv`) moved them here.

/// `Location.covering`: "a site covering the nearest heat vent ...".
pub const SITE_COVERING: &str = "a site covering";
/// `Location.toward`: "a site toward the nearest heat vent ...".
pub const SITE_TOWARD: &str = "a site toward";
/// `Location.on`: "a spot on Heat vent (120, 88)".
pub const SITE_ON: &str = "a spot on";
/// A vent's display name, before its anchor: "Heat vent (120, 88)".
pub const VENT_NAME: &str = "Heat vent";
/// A seam's display name, before its anchor.
pub const SEAM_NAME: &str = "Scrap seam";
/// A vent in a pick: "the nearest heat vent".
pub const VENT_NOUN: &str = "heat vent";
/// A seam in a pick.
pub const SEAM_NOUN: &str = "scrap seam";
/// A `feature_id` that is not `vent_<x>_<y>` or `seam_<x>_<y>`, quoted after.
pub const FEATURE_NOUN: &str = "feature";
/// `FeatureRef.covered`.
pub const FEATURE_COVERED: &str = "the feature this beacon was placed to cover";
/// A `FeatureRef` with no arm set, which the verifier rejects.
pub const FEATURE_NONE: &str = "no feature the file names";
/// A pick whose rank is unset, which the verifier rejects.
pub const RANK_UNSET: &str = "an unranked";
/// `FeatureRef.Coverage.UNCOVERED`: outside every sphere of the seat's own
/// living beacons.
pub const NOT_COVERED: &str = " you do not cover yet";
/// Reminds the reader how and when a pick reads (targeting.md's chip:
/// "nearest by travel ..., read when the step starts").
pub const PICK_NOTE: &str = "nearest by travel, read when the step starts";

// --- Conditions -------------------------------------------------------------

/// `all`.
pub const AND: &str = " and ";
/// `any`.
pub const OR: &str = " or ";
/// `not`.
pub const NOT: &str = "it is not the case that";
/// An empty `all`/`any` group, which the verifier rejects.
pub const EMPTY_GROUP: &str = "nothing";
/// A `Condition` with no node set.
pub const CONDITION_NOTHING: &str = "nothing the file names";

// --- Condition slots (S3's `gwu`) ---------------------------------------------

// PLACEHOLDER: the condition slots' titles — owner, at S6's copy pass
// The words a `gp.api.v1.ConditionSlot.title` is made of, the renderer's own
// for each place a condition stands, so a slot's title and its sentence agree:
// "when", "skip if", "wait until", "step 2, skip if", "when, item 1 of all",
// "when, item 2 of all, under not". The client composes none.

/// A rule's `when`.
pub const SLOT_WHEN: &str = "when";
/// A step's `skip_if`.
pub const SLOT_SKIP_IF: &str = "skip if";
/// A `wait_until` step's `condition`: the step's own words.
pub const SLOT_WAIT_UNTIL: &str = STEP_WAIT_UNTIL;
/// A rule's body step, before its number: "step 2".
pub const SLOT_STEP: &str = "step";
/// An item of a group, before its number: "item 1".
pub const SLOT_ITEM: &str = "item";
/// After an `all` item's number: "item 1 of all".
pub const SLOT_OF_ALL: &str = "of all";
/// After an `any` item's number: "item 1 of any".
pub const SLOT_OF_ANY: &str = "of any";
/// The item of a `not`.
pub const SLOT_UNDER_NOT: &str = "under not";
/// Between a slot's title and the title of a slot inside it.
pub const SLOT_JOIN: &str = ", ";
/// `LT`.
pub const CMP_LT: &str = "below";
/// `LE`.
pub const CMP_LE: &str = "at or below";
/// `EQ`.
pub const CMP_EQ: &str = "exactly";
/// `NE`.
pub const CMP_NE: &str = "anything but";
/// `GE`.
pub const CMP_GE: &str = "at or above";
/// `GT`.
pub const CMP_GT: &str = "above";
/// An unset comparison operator, which the verifier rejects.
pub const CMP_NONE: &str = "compared somehow to";

// --- fallback, options ------------------------------------------------------

/// `fallback.hold`.
pub const FALLBACK_HOLD: &str = "Hold at";
/// `fallback.shadow`.
pub const FALLBACK_SHADOW: &str = "Stay with";
/// `fallback.patrol`.
pub const FALLBACK_PATROL: &str = "Patrol";
/// `fallback` with no posture, which the verifier rejects.
pub const FALLBACK_NONE: &str = "No fallback, which the verifier rejects.";
/// `options.allow_dormant_beacons`.
pub const ALLOW_DORMANT: &str =
    "Beacons may go dormant: a power shortfall is a warning, not an error.";

// --- Travel -----------------------------------------------------------------

/// A fogged leg, and any total that contains one. Item 61: never an ETA.
pub const AT_MOST: &str = "at most";
/// The connectivity oracle's answer.
pub const NO_ROUTE: &str = "no route the seat knows of";

// --- Mandates ---------------------------------------------------------------
//
// The five mandate names, written once. They are proper nouns in the design
// docs and in the spec's section 6, so they are capitalised here and nowhere
// else, and the beacon selector and the mandate-settings row read the same
// five words rather than spelling their own.

/// `gp.v1.MandateSettings.build` and `gp.v1.BeaconFilter.mandate = BUILD`.
pub const MANDATE_BUILD: &str = "Build";
/// `DEFEND`.
pub const MANDATE_DEFEND: &str = "Defend";
/// `ATTACK`.
pub const MANDATE_ATTACK: &str = "Attack";
/// `SURVEY`.
pub const MANDATE_SURVEY: &str = "Survey";
/// `MINE`.
pub const MANDATE_MINE: &str = "Mine";
/// A `mandate_settings` with no arm set, which the verifier rejects.
pub const MANDATE_NONE: &str = "no mandate the file names";

// --- Quartermaster priority -------------------------------------------------

/// `QUARTERMASTER_PRIORITY_LOW`.
pub const PRIORITY_LOW: &str = "low";
/// `QUARTERMASTER_PRIORITY_NORMAL`.
pub const PRIORITY_NORMAL: &str = "normal";
/// `QUARTERMASTER_PRIORITY_HIGH`.
pub const PRIORITY_HIGH: &str = "high";
/// The priority left unspecified, which the verifier rejects.
pub const PRIORITY_UNSET: &str = "unset";
/// `SayRow.What.ENEMY_NEAR`.
pub const SAY_ENEMY_NEAR: &str = "an enemy near";
/// `SayRow.What.UNDER_ATTACK`.
pub const SAY_UNDER_ATTACK: &str = "an attack on itself";
/// `SayRow.What.CABLE_CUT`.
pub const SAY_CABLE_CUT: &str = "a cable cut";
/// `SayRow.What.TARGET_GONE`.
pub const SAY_TARGET_GONE: &str = "its target gone";
/// `SayRow.What.COMMANDER_HUNTED`.
pub const SAY_COMMANDER_HUNTED: &str = "the commander hunted";
/// A `SayRow` entry's news left unspecified, which the verifier rejects.
pub const SAY_WHAT_UNSET: &str = "news the row does not name";
/// `SayRow.ForWhom.MURMUR`.
pub const SAY_MURMUR: &str = "in a murmur";
/// `SayRow.ForWhom.CALL`, which the verifier refuses until M8's `voice2b`.
pub const SAY_CALL: &str = "to the nearest Mast";
/// `SayRow.ForWhom.SHOUT`, as [`SAY_CALL`].
pub const SAY_SHOUT: &str = "to anyone";
/// The loudness left unspecified, which the verifier rejects.
pub const SAY_LOUDNESS_UNSET: &str = "to nobody named";
/// `SayRow.When.AT_ONCE`.
pub const SAY_AT_ONCE: &str = "at once";
/// `SayRow.When.ONLY_AT_HOME`.
pub const SAY_ONLY_AT_HOME: &str = "only at home";
/// `SayRow.When.FROM_COVER`, which the verifier refuses until M8's `voice3`.
pub const SAY_FROM_COVER: &str = "from cover";
/// The moment left unspecified, which the verifier rejects.
pub const SAY_WHEN_UNSET: &str = "at no moment named";
/// `KinTagRow.Tagging.ON`.
pub const KIN_TAG_ON: &str = "on";
/// `KinTagRow.Tagging.OFF`.
pub const KIN_TAG_OFF: &str = "off";
/// `KinTagRow.Tagging.TAGGING_UNSPECIFIED`, or a value the schema does not
/// name.
pub const KIN_TAG_UNSET: &str = "unset";
/// A new beacon's initial kin-tag setting, before its chip: "…, with its
/// kin tag on".
pub const INITIAL_KIN_TAG: &str = "with its kin tag ";

// --- Conditions -------------------------------------------------------------

/// `beacon_powered` true.
pub const POWERED: &str = "powered";
/// `beacon_powered` false.
pub const DORMANT: &str = "dormant";
/// The unit `enemy_units_near` counts in.
pub const ENEMY_UNITS_UNIT: &str = "enemy units";
/// `enemy_structure_near`'s `any_kind`.
pub const ANY_STRUCTURE: &str = "structure";
/// `enemy_structure_near` with neither a blueprint nor `any_kind`, which is
/// refused.
pub const STRUCTURE_NONE: &str = "structure of no kind the file names";
/// `beacon_units_by_role`'s `BUILD_DRONE`.
pub const ROLE_BUILD_DRONE: &str = "build drones";
/// `beacon_units_by_role`'s `MINING_DRONE`.
pub const ROLE_MINING_DRONE: &str = "mining drones";
/// `beacon_units_by_role`'s `REPAIR_DRONE`.
pub const ROLE_REPAIR_DRONE: &str = "repair drones";
/// `beacon_units_by_role`'s `RAIDER`.
pub const ROLE_RAIDER: &str = "raiders";
/// `beacon_units_by_role`'s `SCOUT`.
pub const ROLE_SCOUT: &str = "scouts";
/// A role left unspecified, which S3's verifier rejects.
pub const ROLE_NONE: &str = "units of no role the file names";
/// `Freshness.VISIBLE_NOW`.
pub const FRESH_NOW: &str = "in sight now";
/// `Freshness.KNOWN_WITHIN`, before its window: "seen in the last 30 s".
pub const FRESH_WITHIN: &str = "seen in the last";
/// [`FRESH_NOW`] of a sound (`heard_near`).
pub const FRESH_HEARD_NOW: &str = "heard just now";
/// [`FRESH_WITHIN`] of a sound.
pub const FRESH_HEARD_WITHIN: &str = "heard in the last";
/// After a window too short to be sure of a lone shot: what it counts as.
pub const HEARD_COUNTS: &str = " (which counts as 1 s)";
/// A freshness left out, which `E0209` rejects.
pub const FRESH_NONE: &str = "at no freshness the file names";

/// `HeardNear.Sound.GUNFIRE`.
pub const SOUND_GUNFIRE: &str = "gunfire";
/// `HeardNear.Sound.VOICE`, which the verifier refuses until M8's `voice5`.
pub const SOUND_VOICE: &str = "a voice";
/// A sound left out, which the verifier refuses.
pub const SOUND_NONE: &str = "a sound the file does not name";
/// Between `heard_near`'s sound and its radius: every place it may have come from is
/// inside.
pub const SURELY_WITHIN: &str = " was surely within ";

// --- The Common row's `retreat_hp_pct` (decisions-log item 177 (3)) ----------

/// Before a written retreat threshold.
pub const RETREAT_BELOW: &str = "units retreating below";
/// After a written retreat threshold's percentage.
pub const RETREAT_BELOW_UNIT: &str = "of their hit points";
/// A written `retreat_hp_pct` of 0, before its chip; and the setting's
/// `IntegerShape.zero_title` (S3's `zerotitle`: one entry, two readers).
pub const RETREAT_OFF: &str = "retreat off";

// --- A written 0 and a list's clear (decisions-log item 184 (3)) ------------

/// A written `scout_count` of 0, before its chip.
pub const SCOUTS_NONE: &str = "no scouts";
/// A written `dig_max_depth` of 0, before its chip.
pub const DIG_RIM_ONLY: &str = "digging the exposed rim only";
/// A written `pillar_spacing` of 0, before its chip.
pub const PILLARS_NONE: &str = "leaving no pillars";
/// A written `scout_count` past 0, before its chip.
pub const SCOUTS_FIELDING: &str = "fielding";
/// After a written `scout_count`'s chip.
pub const SCOUTS_UNIT: &str = "scouts";
/// A written `dig_max_depth` past 0, before its chip.
pub const DIG_DOWN_TO: &str = "digging down to";
/// After a written `dig_max_depth`'s chip.
pub const DIG_DOWN_TO_UNIT: &str = "voxels below the seam's top";
/// A written `pillar_spacing` past 0, before its chip.
pub const PILLARS_EVERY: &str = "leaving a pillar every";
/// After a written `pillar_spacing`'s chip.
pub const PILLARS_EVERY_UNIT: &str = "columns";
/// A written `flee_on_threat` of true.
pub const FLEE_ON: &str = "fleeing known threats";
/// A written `flee_on_threat` of false.
pub const FLEE_OFF: &str = "not fleeing threats";
/// A written `seam_choice` of RICHEST.
pub const SEAM_RICHEST: &str = "choosing the richest seam";
/// A written `seam_choice` of NEAREST.
pub const SEAM_NEAREST: &str = "choosing the nearest seam";
/// A written `seam_choice` of SAFEST.
pub const SEAM_SAFEST: &str = "choosing the safest seam";
/// A `seam_choice` this build does not name (`E0018`).
pub const SEAM_UNSET: &str = "choosing a seam as the file does not say";
/// Before a Survey arm's probe-area count.
pub const SURVEY_PROBING: &str = "probing";
/// Before a Build arm's target count.
pub const BUILD_TARGETS: &str = "building toward";
/// One Build target.
pub const TARGET_ONE: &str = "target";
/// Several Build targets.
pub const TARGET_MANY: &str = "targets";
/// Before a Build arm's protected-area count.
pub const BUILD_PROTECTING: &str = "keeping clear of";
/// A written `repair_threshold_pct` past 0, before its chip.
pub const REPAIR_BELOW: &str = "repairing structures below";
/// After a written `repair_threshold_pct`'s percentage.
pub const REPAIR_BELOW_UNIT: &str = "of their hit points";
/// A written `repair_threshold_pct` of 0, before its chip; and the setting's
/// `IntegerShape.zero_title` (S3's `zerotitle`: one entry, two readers). At 0
/// the sim repairs no structure, no beacon and no cracked wall, while the
/// beacon's units and the commander are still repaired (decision 38;
/// `site::repair_work`), so the words name what is not repaired.
pub const REPAIR_NEVER: &str = "never repairing structures, beacons or walls";
/// A written `rebuild_destroyed` of true.
pub const REBUILD_ON: &str = "rebuilding destroyed targets";
/// A written `rebuild_destroyed` of false.
pub const REBUILD_OFF: &str = "not rebuilding destroyed targets";
/// A written `terraform` of NONE.
pub const TERRAFORM_NONE: &str = "reshaping no ground";
/// A written `terraform` of FILL.
pub const TERRAFORM_FILL: &str = "filling ground to build";
/// A written `terraform` of DIG.
pub const TERRAFORM_DIG: &str = "digging ground to build";
/// A written `terraform` of BOTH.
pub const TERRAFORM_BOTH: &str = "filling and digging ground to build";
/// A `terraform` this build does not name (`E0018`).
pub const TERRAFORM_UNSET: &str = "reshaping ground as the file does not say";
/// A set `clear_protected_areas`.
pub const CLEAR_PROTECTED: &str = "emptying its protected areas";
/// A set `clear_probe_areas`.
pub const CLEAR_PROBES: &str = "emptying its probe areas";
/// A set `clear_protect`.
pub const CLEAR_PROTECT: &str = "emptying its protect list";
/// A set `clear_avoid_areas`.
pub const CLEAR_AVOID: &str = "emptying its avoid areas";

// --- A beacon's lists, as `get_beacon` sends them (S3's `edlists`) -----------

/// `gp.api.v1.BeaconListRow.title` of a Build beacon's protected areas.
pub const LIST_PROTECTED_AREAS: &str = "Protected areas";
/// `BeaconListRow.title` of a Defend beacon's protect list.
pub const LIST_PROTECT: &str = "Protect list";
/// `BeaconListRow.title` of an Attack beacon's avoid areas.
pub const LIST_AVOID_AREAS: &str = "Avoid areas";
/// `BeaconListRow.title` of a Survey beacon's probe areas.
pub const LIST_PROBE_AREAS: &str = "Probe areas";
/// `BeaconListRow.clear_title` of the protected areas: the action that
/// writes `clear_protected_areas`.
pub const LIST_CLEAR_PROTECTED_AREAS: &str = "Empty the protected areas";
/// `BeaconListRow.clear_title` of the protect list.
pub const LIST_CLEAR_PROTECT: &str = "Empty the protect list";
/// `BeaconListRow.clear_title` of the avoid areas.
pub const LIST_CLEAR_AVOID_AREAS: &str = "Empty the avoid areas";
/// `BeaconListRow.clear_title` of the probe areas.
pub const LIST_CLEAR_PROBE_AREAS: &str = "Empty the probe areas";
/// `BeaconListRow.empty_title`: what a list with no entry is.
pub const LIST_EMPTY: &str = "none";
/// An area entry's line, before its lowest column.
pub const LIST_AREA_FROM: &str = "the ground from";
/// An area entry's line, between its two columns.
pub const LIST_AREA_TO: &str = "to";
/// A column, before its `x, y`.
pub const COLUMN_NOUN: &str = "column";

// --- What a 0 does in a setting (S3's `zerotitle`) ---------------------------

/// A `picket_scouts` of 0: its `IntegerShape.zero_title`, and the prose's
/// words for a written 0, before its chip.
pub const PICKET_NONE: &str = "no picket";

// --- The Common row's `roe` (S3's `zerotitle`, carried from `retreat`) -------

/// A `roe` value this build does not name, as written.
pub const ROE_UNSET: &str = "firing as the file does not say";
/// `MandateSettings.Roe.HOLD_FIRE` in the prose. A settings clause lists what
/// the beacon is doing, each an "-ing" phrase, so a value is said as a
/// participle here, while a menu offers it as the order a player gives
/// ([`CHOICE_HOLD_FIRE`]): two facts, because both are read (S3's `edlists`,
/// from `zerotitle`'s second review), as Terraform's are
/// ([`TERRAFORM_FILL`] and [`CHOICE_TERRAFORM_FILL`]).
pub const ROE_HOLD_FIRE: &str = "holding fire";
/// `MandateSettings.Roe.RETURN_FIRE` in the prose, as [`ROE_HOLD_FIRE`].
pub const ROE_RETURN_FIRE: &str = "returning fire";
/// `MandateSettings.Roe.FREE_FIRE` in the prose, as [`ROE_HOLD_FIRE`].
pub const ROE_FREE_FIRE: &str = "firing freely";
/// After an omitted `roe`'s words in a new beacon's or a switched mandate's
/// settings: the value is its writ's default, not the player's choice
/// (decisions-log items 144 (11) and 148 (2); the verifier's `I0003`).
pub const ROE_BY_DEFAULT: &str = "by default for its writ";

// --- S2's Defend and Attack settings (task `vfy2`) ---------------------------

/// Before a Defend arm's protect list.
pub const DEFEND_PROTECTING: &str = "protecting";
/// A protect-list entry naming the seat's own commander.
pub const DEFEND_MY_COMMANDER: &str = "your commander";
/// A protect-list entry with no asset.
pub const DEFEND_NOTHING: &str = "nothing the file names";
/// Before the engagement radius.
pub const DEFEND_ENGAGING: &str = "engaging within";
/// After the engagement radius's percentage.
pub const DEFEND_OF_SPHERE: &str = "of the sphere";
/// `pursue: NEVER`.
pub const PURSUE_NEVER: &str = "never pursuing";
/// `pursue: SPHERE_EDGE`.
pub const PURSUE_SPHERE_EDGE: &str = "pursuing to the sphere edge";
/// `pursue: WHILE_IN_REACH`.
pub const PURSUE_WHILE_IN_REACH: &str = "pursuing while in reach";
/// A pursue value the file does not set.
pub const PURSUE_UNSET: &str = "pursuing as the file does not say";
/// Before a picket's scout count.
pub const DEFEND_PICKET: &str = "with a picket of";
/// After a picket's scout count.
pub const DEFEND_PICKET_UNIT: &str = "scouts";
/// Before an Attack target.
pub const ATTACK_TARGETING: &str = "attacking";
/// `enemy_commander`.
pub const ATTACK_ENEMY_COMMANDER: &str = "the enemy commander";
/// An Attack target with no arm.
pub const ATTACK_NOTHING: &str = "nothing the file names";
/// `retarget: NEAREST_KNOWN`.
pub const RETARGET_NEAREST: &str = "retargeting the nearest known enemy beacon";
/// `retarget: NONE`.
pub const RETARGET_NONE: &str = "keeping its target";
/// A retarget value the file does not set.
pub const RETARGET_UNSET: &str = "retargeting as the file does not say";
/// Before the staging point.
pub const ATTACK_STAGING: &str = "gathering at";
/// Before the launch conditions.
pub const ATTACK_LAUNCH: &str = "launching once";
/// A launch's force size, before the count.
pub const LAUNCH_FORCE: &str = "raiders stand there";
/// A launch's segment time, after the duration.
pub const LAUNCH_SEGMENT: &str = "of the segment have passed";
/// A launch with no condition.
pub const LAUNCH_NEVER: &str = "never, for no launch condition is written";
/// A written `force_size` of 0, before its chip; and the setting's
/// `IntegerShape.zero_title` (S3's `zerotitle`). At 0 the sim fields one
/// raider and launches it as soon as it stands, without gathering at the
/// staging point (`attack.rs`: `wanted_force` is at least 1, and `staged >= 0`
/// always holds).
pub const LAUNCH_FIRST_RAIDER: &str = "launching at once with its first raider, ungathered";
/// After [`LAUNCH_FIRST_RAIDER`], before a written `segment_ms`'s chip, which
/// the sim then never reads: the first raider launches before any time does.
pub const LAUNCH_TIME_UNREAD: &str = "its launch time unread";
/// Before the retreat conditions.
pub const ATTACK_RETREAT: &str = "breaking off once";
/// A retreat's force threshold, before the percentage.
pub const RETREAT_FORCE: &str = "fewer than";
/// A retreat's force threshold, after the percentage.
pub const RETREAT_FORCE_UNIT: &str = "of the force remain";
/// A retreat's time, after the duration.
pub const RETREAT_TIME: &str = "after launch";
/// `after_action: REGROUP_AT_STAGING`.
pub const AFTER_REGROUP: &str = "then regrouping at the staging point";
/// `after_action: RETURN_HOME`.
pub const AFTER_HOME: &str = "then returning home";
/// An after-action the file does not set.
pub const AFTER_UNSET: &str = "then doing what the file does not say";
/// Before the count of avoid areas.
pub const ATTACK_AVOIDING: &str = "avoiding";
/// One avoid area.
pub const AREA_ONE: &str = "area";
/// More than one avoid area.
pub const AREA_MANY: &str = "areas";
/// `look_at_gunfire: true`.
pub const DEFEND_LOOKS: &str = "sending a guard to look at gunfire";
/// `look_at_gunfire: false`.
pub const DEFEND_LOOKS_NOT: &str = "sending no guard to look at gunfire";
/// `breach_allowed: true`.
pub const BREACH_ALLOWED: &str = "breaching walls if it must";
/// `breach_allowed: false`.
pub const BREACH_REFUSED: &str = "never breaching walls";
/// One wave.
pub const WAVE_ONE: &str = "wave";
/// More than one wave.
pub const WAVE_MANY: &str = "waves";
/// Before the count of waves.
pub const WAVES_IN: &str = "in";
/// The article before a writ's name that begins with a consonant sound.
pub const ARTICLE_A: &str = "a";
/// The article before "Attack".
pub const ARTICLE_AN: &str = "an";

// ---------------------------------------------------------------------------
// The vocabulary (`get_vocabulary`; S3's plan, E8)
// ---------------------------------------------------------------------------

/// A lock's lead before the stage: "from S6".
pub const VOCABULARY_FROM: &str = "from";
/// An alg's lock (M5's `study2`), before the alg's name: "needs the alg
/// Clear blast, which the Ledger grants ...".
pub const VOCABULARY_NEEDS_ALG: &str = "needs the alg";
/// An alg's lock, after the alg's name.
pub const VOCABULARY_ALG_GRANTED: &str = "which the Ledger grants on the judgement line at a settlement, from the proof your Proving Houses earn";
/// The kin tag's `ON` while the seat does not hold the kin tag (M5's
/// `study2`; the Ledger's `E0527`).
pub const KIN_TAG_LOCKED: &str = "needs the kin tag, which the Ledger grants on the kin line at a settlement, from the proof your Proving Houses earn";
/// The Resonance Spire's lock while the seat holds no licence.
pub const VOCABULARY_NEEDS_SPIRE_LICENCE: &str = "needs the Resonance Spire licence, which the Ledger awards at a settlement where your \
     Generators run on two vents";
/// The Sensor Spire's lock while the seat holds no licence: how it is earned,
/// what the Spire does, and what a second at one Stake adds (M7's
/// `sense1d-pulse`).
pub const VOCABULARY_NEEDS_SENSOR_SPIRE_LICENCE: &str = "needs the Sensor Spire licence, which the Ledger awards at a settlement once an enemy unit \
     has taken a Stake or a licensed building of yours with no word of it in time; a second at one \
     Stake pulses between the first one's pulses";
/// The Radio Mast's lock while the seat holds no licence (M8). Nothing awards
/// it yet, and the words say so.
pub const VOCABULARY_NEEDS_RADIO_MAST_LICENCE: &str =
    "needs the Radio Mast licence, which the Ledger does not award yet";

/// The clock family.
pub const FAMILY_CLOCK: &str = "Clock";
/// The commander family.
pub const FAMILY_COMMANDER: &str = "Commander";
/// The own-beacon family.
pub const FAMILY_OWN_BEACON: &str = "Own beacon";
/// The aggregates family.
pub const FAMILY_AGGREGATES: &str = "Aggregates";
/// The enemy-knowledge family.
pub const FAMILY_ENEMY_KNOWLEDGE: &str = "Enemy knowledge";
/// The economy family.
pub const FAMILY_ECONOMY: &str = "Economy";
/// The capability family.
pub const FAMILY_CAPABILITY: &str = "Capability licence and structure state";
/// The mast-coverage family.
pub const FAMILY_MAST_COVERAGE: &str = "Mast coverage";
/// The playbook-state family.
pub const FAMILY_PLAYBOOK_STATE: &str = "Playbook state";

/// `segment_elapsed`.
pub const PREDICATE_SEGMENT_ELAPSED: &str = "Time into the segment";
/// `cmdr_hp_pct`.
pub const PREDICATE_CMDR_HP_PCT: &str = "Commander's HP";
/// `cmdr_took_damage_within`.
pub const PREDICATE_CMDR_TOOK_DAMAGE: &str = "Commander took damage recently";
/// `beacon_hp_pct`.
pub const PREDICATE_BEACON_HP_PCT: &str = "A beacon's HP";
/// `beacon_under_attack`.
pub const PREDICATE_BEACON_UNDER_ATTACK: &str = "A beacon under attack";
/// `beacon_powered`.
pub const PREDICATE_BEACON_POWERED: &str = "A beacon powered or dormant";
/// `beacon_units_by_role`.
pub const PREDICATE_BEACON_UNITS_BY_ROLE: &str = "A beacon's units by role";
/// `beacon_mandate`.
pub const PREDICATE_BEACON_MANDATE: &str = "A beacon's mandate";
/// `beacon_has_structure`.
pub const PREDICATE_BEACON_HAS_STRUCTURE: &str = "A beacon's finished structure";
/// `enemy_units_near`.
pub const PREDICATE_ENEMY_UNITS_NEAR: &str = "Enemy units near";
/// `enemy_beacon_known`.
pub const PREDICATE_ENEMY_BEACON_KNOWN: &str = "An enemy beacon known";
/// `enemy_structure_near`.
pub const PREDICATE_ENEMY_STRUCTURE_NEAR: &str = "An enemy structure near";
/// `heard_near`.
pub const PREDICATE_HEARD_NEAR: &str = "Gunfire heard near";
/// `treasury`.
pub const PREDICATE_TREASURY: &str = "Treasury";
/// `kw_headroom`.
pub const PREDICATE_KW_HEADROOM: &str = "Grid headroom";
/// `kw_supply`.
pub const PREDICATE_KW_SUPPLY: &str = "Grid supply";
/// `kw_draw`.
pub const PREDICATE_KW_DRAW: &str = "Grid draw";
/// `step_reached`.
pub const PREDICATE_STEP_REACHED: &str = "The route reached a step";
/// `rule_fired`.
pub const PREDICATE_RULE_FIRED: &str = "A rule fired";

/// The clock family's reserved rest.
pub const RESERVED_CLOCK: &str = "The rest of the clock";
/// The commander family's reserved rest.
pub const RESERVED_COMMANDER: &str = "Commander's position";
/// The own-beacon family's reserved rest.
pub const RESERVED_OWN_BEACON: &str = "A beacon's reports since";
/// The enemy-knowledge family's reserved rest.
pub const RESERVED_ENEMY_KNOWLEDGE: &str = "The rest of enemy knowledge";
/// The economy family's reserved rest.
pub const RESERVED_ECONOMY: &str = "Income forecast";
/// The playbook-state family's reserved rest.
pub const RESERVED_PLAYBOOK_STATE: &str = "Posture";

/// A comparison's operator.
pub const VOCABULARY_COMPARED: &str = "Compared";
/// A duration.
pub const VOCABULARY_TIME: &str = "Time";
/// A recent window.
pub const VOCABULARY_WITHIN: &str = "Within";
/// A percentage.
pub const VOCABULARY_PERCENT: &str = "Percent";
/// A count.
pub const VOCABULARY_COUNT: &str = "Count";
/// A beacon.
pub const VOCABULARY_BEACON: &str = "Beacon";
/// Powered or dormant.
pub const VOCABULARY_POWERED: &str = "Powered";
/// A unit role.
pub const VOCABULARY_ROLE: &str = "Role";
/// A mandate.
pub const VOCABULARY_MANDATE: &str = "Mandate";
/// The place an enemy predicate measures from.
pub const VOCABULARY_NEAR: &str = "Near";
/// A radius.
pub const VOCABULARY_RADIUS: &str = "Radius";
/// A freshness kind.
pub const VOCABULARY_FRESHNESS: &str = "Freshness";
/// A freshness window.
pub const VOCABULARY_WINDOW: &str = "Seen within";
/// A freshness window, of a sound.
pub const VOCABULARY_HEARD_WINDOW: &str = "Heard within";
/// What was heard.
pub const VOCABULARY_SOUND: &str = "Sound";
/// An amount of money.
pub const VOCABULARY_AMOUNT: &str = "Amount";
/// An amount of power.
pub const VOCABULARY_POWER: &str = "Power";
/// A step label.
pub const VOCABULARY_STEP: &str = "Step";
/// A rule id.
pub const VOCABULARY_RULE: &str = "Rule";
/// The rules of engagement every writ shares.
pub const VOCABULARY_ROE: &str = "Rules of engagement";
/// The retreat threshold every writ shares.
pub const VOCABULARY_RETREAT_HP: &str = "Retreat below HP";
/// Build's repair threshold.
pub const VOCABULARY_REPAIR: &str = "Repair below";
/// Build's rebuild flag.
pub const VOCABULARY_REBUILD: &str = "Rebuild destroyed";
/// Build's terraform setting.
pub const VOCABULARY_TERRAFORM: &str = "Terraform";
/// Defend's engagement radius.
pub const VOCABULARY_ENGAGEMENT: &str = "Engagement radius";
/// Defend's pursue setting.
pub const VOCABULARY_PURSUE: &str = "Pursue";
/// Defend's picket.
pub const VOCABULARY_PICKET: &str = "Picket scouts";
/// Defend's look at gunfire.
pub const VOCABULARY_LOOKS: &str = "Look at gunfire";
/// Attack's target.
pub const VOCABULARY_TARGET: &str = "Target";
/// Attack's retarget rule.
pub const VOCABULARY_RETARGET: &str = "Retarget";
/// Attack's launch force.
pub const VOCABULARY_FORCE: &str = "Launch at force";
/// Attack's launch time.
pub const VOCABULARY_LAUNCH: &str = "Launch at time";
/// Attack's retreat force.
pub const VOCABULARY_RETREAT_FORCE: &str = "Break off below";
/// Attack's retreat time.
pub const VOCABULARY_RETREAT_TIME: &str = "Break off after";
/// Attack's after-action.
pub const VOCABULARY_AFTER: &str = "After the attack";
/// Attack's breach permission.
pub const VOCABULARY_BREACH: &str = "Breach walls";
/// Attack's waves.
pub const VOCABULARY_WAVES: &str = "Waves";
/// Survey's scouts.
pub const VOCABULARY_SCOUTS: &str = "Scouts";
/// Mine's dig depth.
pub const VOCABULARY_DIG: &str = "Dig depth";
/// Mine's flight.
pub const VOCABULARY_FLEE: &str = "Flee on threat";
/// Mine's seam choice.
pub const VOCABULARY_SEAM: &str = "Seam";
/// Mine's pillars.
pub const VOCABULARY_PILLARS: &str = "Pillar spacing";
/// A move's destination.
pub const VOCABULARY_TO: &str = "To";
/// A move's pace.
pub const VOCABULARY_PACE: &str = "Pace";
/// A placement's site.
pub const VOCABULARY_AT: &str = "At";

/// The `move` step.
pub const STEP_TITLE_MOVE: &str = "Walk";
/// The `interface` step.
pub const STEP_TITLE_INTERFACE: &str = "Interface with a beacon";
/// The `place_beacon` step.
pub const STEP_TITLE_PLACE_BEACON: &str = "Place a beacon";
/// The `wait_until` step.
pub const STEP_TITLE_WAIT_UNTIL: &str = "Wait until";
/// The `hold` step.
pub const STEP_TITLE_HOLD: &str = "Hold";
/// The `broadcast` step.
pub const STEP_TITLE_BROADCAST: &str = "Broadcast";

/// A blueprint id this build does not know, before the id as written.
pub const FEATURE_NOUN_BLUEPRINT: &str = "blueprint";

/// The `all` group.
pub const GROUP_ALL: &str = "All of these";
/// The `any` group.
pub const GROUP_ANY: &str = "Any of these";
/// The `not` group.
pub const GROUP_NOT: &str = "Not this";

/// A blueprint parameter.
pub const VOCABULARY_STRUCTURE: &str = "Structure";

/// The Generator.
pub const BLUEPRINT_GENERATOR: &str = "Generator";
/// The autocannon.
pub const BLUEPRINT_AUTOCANNON: &str = "Autocannon";
/// The mortar.
pub const BLUEPRINT_MORTAR: &str = "Mortar";
/// The Survey post.
pub const BLUEPRINT_SURVEY_POST: &str = "Survey post";
/// The Resonance Spire.
pub const BLUEPRINT_RESONANCE_SPIRE: &str = "Resonance Spire";
/// A wall.
pub const BLUEPRINT_WALL: &str = "Wall";
/// The Sentry (S4's slice 1).
pub const BLUEPRINT_SENTRY: &str = "Sentry";
/// A buried cable (S4's slice 3).
pub const BLUEPRINT_CABLE: &str = "Cable";
/// `gp.v1.Licence.ARMING` (M5, the judgement line's first alg).
pub const LICENCE_ARMING: &str = "Arming";
/// `gp.v1.Licence.CLEAR_LINE` (M5).
pub const LICENCE_CLEAR_LINE: &str = "Clear line";
/// `gp.v1.Licence.CLEAR_BLAST` (M5).
pub const LICENCE_CLEAR_BLAST: &str = "Clear blast";
/// `gp.v1.Licence.TARGET_CHOICE` (M5).
pub const LICENCE_TARGET_CHOICE: &str = "Target choice";
/// `gp.v1.Licence.KIN_TAG` (M5, the kin line's part).
pub const LICENCE_KIN_TAG: &str = "Kin tag";
/// `gp.v1.Licence.KIN_NETWORK` (M7, the kin line's second part).
pub const LICENCE_KIN_NETWORK: &str = "Kin on the network";
/// `proving_house` (M5): the House that studies a line.
pub const BLUEPRINT_PROVING_HOUSE: &str = "Proving House";
/// The Sensor Spire (M7).
pub const BLUEPRINT_SENSOR_SPIRE: &str = "Sensor Spire";
/// The Radio Mast (M8).
pub const BLUEPRINT_RADIO_MAST: &str = "Radio Mast";
/// Before a cable target's far end: "add a build target: Cable at `b_00`, to
/// `b_01`".
pub const CABLE_TO: &str = "to";

/// A rendering whose line, character or chip count passed what it is
/// counted in (E22): refused rather than saturated.
pub const RENDER_COUNT_PAST_RANGE: &str =
    "the rendering's line, character or chip count passed what it is counted in";
/// A rules-table bound past what a chip's `int32` bound holds (E22).
pub const RENDER_BOUND_PAST_RANGE: &str =
    "the rules table bounds a value past what a chip's bound holds";

/// A chip of a text shape whose value this crate wrote as something other
/// than a JSON string: this crate disagreeing with itself.
pub const RENDER_CHIP_NOT_TEXT: &str =
    "the rendering wrote a text chip whose value is not a string";

/// A chip of an integer shape whose value this crate wrote as something
/// other than a whole number: this crate disagreeing with itself.
pub const RENDER_CHIP_NOT_A_NUMBER: &str =
    "the rendering wrote a number chip whose value is not a whole number";

/// `set_value_text` at a pointer where no number is typed.
pub const TYPED_NO_NUMBER_HERE: &str = "nothing at this place in the playbook takes a typed number";
/// `set_value_text` with nothing typed.
pub const TYPED_EMPTY: &str = "nothing was typed";
/// `new_rule` unable to write its rule in the file's style with an exact undo,
/// which never happens.
pub const NEW_RULE_UNDO_INEXACT: &str =
    "the new rule could not be written with an undo that gives the file back";
/// `new_rule` finding no free id, which one past the count always gives.
pub const NEW_RULE_NO_ID: &str = "no free rule id was found, which never happens";

// --- A choice's values in words (`gp.api.v1.EnumShape.titles`) -------------
//
// Where the prose already has the word for a value (a comparison, a role, a
// writ, a pursuit, a priority), the title is that word, so a chip's words and
// the title a menu offers for its value are one string. The rest are written
// here, once.

/// `true`, in a choice between two.
pub const CHOICE_TRUE: &str = "yes";
/// `false`, in a choice between two.
pub const CHOICE_FALSE: &str = "no";
/// `Freshness.Kind.KNOWN_WITHIN`.
pub const CHOICE_KNOWN_WITHIN: &str = "seen within a window";
/// `Freshness.Kind.KNOWN_WITHIN`, of a sound.
pub const CHOICE_HEARD_WITHIN: &str = "heard within a window";
/// `MandateSettings.Roe.HOLD_FIRE`.
pub const CHOICE_HOLD_FIRE: &str = "hold fire";
/// `MandateSettings.Roe.RETURN_FIRE`.
pub const CHOICE_RETURN_FIRE: &str = "return fire";
/// `MandateSettings.Roe.FREE_FIRE`.
pub const CHOICE_FREE_FIRE: &str = "fire freely";
/// `BuildSettings.Terraform.NONE`.
pub const CHOICE_TERRAFORM_NONE: &str = "leave the ground as it is";
/// `BuildSettings.Terraform.FILL`.
pub const CHOICE_TERRAFORM_FILL: &str = "fill hollows";
/// `BuildSettings.Terraform.DIG`.
pub const CHOICE_TERRAFORM_DIG: &str = "dig out rises";
/// `BuildSettings.Terraform.BOTH`.
pub const CHOICE_TERRAFORM_BOTH: &str = "fill and dig";
/// `AttackSettings.AfterAction.REGROUP_AT_STAGING`.
pub const CHOICE_AFTER_REGROUP: &str = "regroup at the staging point";
/// `AttackSettings.AfterAction.RETURN_HOME`.
pub const CHOICE_AFTER_HOME: &str = "return home";
/// `MineSettings.SeamChoice.RICHEST`.
pub const CHOICE_SEAM_RICHEST: &str = "the richest seam";
/// `MineSettings.SeamChoice.NEAREST`.
pub const CHOICE_SEAM_NEAREST: &str = "the nearest seam";
/// `MineSettings.SeamChoice.SAFEST`.
pub const CHOICE_SEAM_SAFEST: &str = "the safest seam";
/// `MoveStep.Pace.DIRECT`.
pub const CHOICE_PACE_DIRECT: &str = "directly";
/// `MoveStep.Pace.AVOID_KNOWN_THREATS`.
pub const CHOICE_PACE_AVOID: &str = "avoiding known threats";

/// A doctrine's cards in words ([`crate::doctrine::render_doctrine`]; S4's
/// plan, section 8.4): what each play does and when a card waits, in the
/// words of `docs/design/terms.md`.
pub mod doctrine {
    /// A pool's own card.
    pub const POOL_BY_WORTH: &str =
        "fund the cards below together, the one worth most for its time first";
    /// `raise_spire`.
    pub const SPIRE: &str = "queue the Resonance Spire at the core";
    /// `raise_sensor_spire` (M7).
    pub const SENSOR_SPIRE: &str = "queue the Sensor Spire at the core";
    /// `raise_sentry`, before its rotes.
    pub const SENTRY: &str = "raise a Sentry at the core";
    /// Between the Sentry and its rotes.
    pub const RUNNING: &str = ", running ";
    /// A rote at the Unkeyed grade: it runs from the start.
    pub const FROM_THE_START: &str = "from the start";
    /// A rote at the Vouched grade.
    pub const ONCE_VOUCHED: &str = "once vouched";
    /// A rote at the Commissioned grade.
    pub const ONCE_COMMISSIONED: &str = "once commissioned";
    /// Between a rote and the next, which takes over at its grade.
    pub const THEN: &str = ", then ";
    /// `vouch`: written at each visit to the core that installs a rote,
    /// the Sentry's and the guns' (decisions-log item 306).
    pub const VOUCH: &str = "vouch for the core by hand, at the visits that install rotes there";
    /// `arm_guns`, before its guns.
    pub const ARM_GUNS: &str = "arm the guns at the core: ";
    /// `arm_guns` with no gun listed.
    pub const ARM_NO_GUNS: &str = "arm no gun at the core";
    /// Between one kind of gun and the next in `arm_guns`.
    pub const NEXT_GUN: &str = "; ";
    /// After the guns of `arm_guns`: Easy's traffic rule (M3's `site`,
    /// decisions-log item 308), which the play keeps whatever the card lists.
    pub const STAND_DOWN_OVER_TRAFFIC: &str = ". A kind whose rote may fire on your own units \
        stands down while a way of yours runs inside one of its guns' danger area, the view tells \
        no reach for one, or the Ledger warns that one fires on them";
    /// The core's own gun, in `arm_guns`.
    pub const CORE_GUN: &str = "the core's gun";
    /// The core's autocannons, in `arm_guns`.
    pub const AUTOCANNONS: &str = "its autocannons";
    /// The core's mortars, in `arm_guns`.
    pub const MORTARS: &str = "its mortars";
    /// `network`.
    pub const NETWORK: &str =
        "put the core and the Stake nearest it on your roll, joined by buried cable";
    /// `underwrite` (M4, surety).
    pub const UNDERWRITE: &str = "underwrite the core once your hand has vouched it, so the \
        entered Stakes in its holding are vouched with no walk";
    /// `guard_core`.
    pub const GUARD: &str = "place a Defend post beside the core";
    /// `survey_post`.
    pub const SURVEY: &str = "place a Survey post beside the core";
    /// `raid`.
    pub const RAID: &str = "place an Attack post beside the core to raid an enemy beacon you \
                            know of, or an enemy commander you see";
    /// `cover_seam`.
    pub const COVER_SEAM: &str = "place a Mine beacon on a seam no beacon of yours covers";
    /// `cover_vent`.
    pub const COVER_VENT: &str =
        "place a Build beacon on a vent no beacon of yours covers, a Generator first";
    /// `tap_vent`.
    pub const TAP: &str = "tap a vent a beacon of yours covers";
    /// `stepping_stone`.
    pub const STONE: &str = "place a stepping stone toward ground further out";
    /// The chooser `NEAREST`.
    pub const CHOSEN_NEAREST: &str = "the nearest";
    /// The chooser `RICHEST`.
    pub const CHOSEN_RICHEST: &str = "the richest";
    /// The chooser `BEST_WORTH_FOR_TIME`, and a lone guard, survey or raid.
    pub const CHOSEN_BY_WORTH: &str = "the one worth most for its time";
    /// After a switched-off card's sentence (M4's `stew0`).
    pub const SWITCHED_OFF: &str = "Switched off.";
    /// The switch's value `false`, a card that plays, as the rule list's
    /// chip names it.
    pub const SWITCH_PLAYS: &str = "plays";
    /// The switch's value `true`, as the rule list's chip names it.
    pub const SWITCH_OFF: &str = "switched off";
    /// A card as a member of its list, before its place: "card 4 of your
    /// Steward".
    pub const CARD: &str = "card ";
    /// After a card's place in a member's title.
    pub const OF_YOUR_STEWARD: &str = " of your Steward";
    /// `threat_at_core`.
    pub const THREAT_AT_CORE: &str = "while an enemy you see threatens your core";
    /// `sightings_stale`.
    pub const SIGHTINGS_STALE: &str =
        "while what you know of your enemies' beacons is stale or missing";
    /// `licence_held` of the Resonance Spire.
    pub const SPIRE_LICENCE: &str = "while you hold the Resonance Spire's licence";
    /// `licence_held` of arming (M5's `study3`).
    pub const HOLDS_ARMING: &str = "while you hold arming";
    /// `licence_held` of clear line.
    pub const HOLDS_CLEAR_LINE: &str = "while you hold clear line";
    /// `licence_held` of clear blast.
    pub const HOLDS_CLEAR_BLAST: &str = "while you hold clear blast";
    /// `licence_held` of target choice.
    pub const HOLDS_TARGET_CHOICE: &str = "while you hold target choice";
    /// `licence_held` of the kin tag.
    pub const HOLDS_KIN_TAG: &str = "while you hold the kin tag";
    /// `licence_held` of kin on the network (M7).
    pub const HOLDS_KIN_NETWORK: &str = "while you hold kin on the network";
    /// `licence_held` of the Sensor Spire (M7).
    pub const SENSOR_SPIRE_LICENCE: &str = "while you hold the Sensor Spire's licence";
    /// `licence_held` of the Radio Mast (M8).
    pub const RADIO_MAST_LICENCE: &str = "while you hold the Radio Mast's licence";
    /// `house_stands` of the judgement line (M5's `study3`).
    pub const HOUSE_STANDS_JUDGEMENT: &str =
        "while a Proving House of yours on the judgement line stands or is going up";
    /// `house_stands` of the kin line.
    pub const HOUSE_STANDS_KIN: &str =
        "while a Proving House of yours on the kin line stands or is going up";
    /// `own_fire`, before its comparison (M5's `study3`).
    pub const OWN_FIRE: &str = "while the times your own fire hit your own last Push are ";
    /// `raise_house` on the judgement line, before its site.
    pub const HOUSE_JUDGEMENT: &str = "raise a Proving House on the judgement line ";
    /// `raise_house` on the kin line, before its site.
    pub const HOUSE_KIN: &str = "raise a Proving House on the kin line ";
    /// `raise_house` at the core.
    pub const AT_THE_CORE: &str = "at the core";
    /// `raise_house` at the quietest vouched Stake.
    pub const AT_THE_QUIETEST: &str =
        "at your quietest vouched Stake, the one enemies you see threaten least";
    /// `scan` at the core.
    pub const SCAN_CORE: &str =
        "scan the core while a bench stands there: the commander's countersign";
    /// `scan` at every bench.
    pub const SCAN_BENCHES: &str =
        "scan every Stake of yours where a bench stands: the commander's countersign";
    /// `scan` at the Stakes in doubt (M6's `tamp3`).
    pub const SCAN_DOUBTED: &str =
        "scan each Stake of yours in doubt that the route passes, which clears it";
    /// `strip_sentry` (M6's `tamp3`).
    pub const STRIP_SENTRY: &str = "strip an enemy Sentry you have seen, an outpost's before a core's: it \
         runs its basic rote until its own commander mends it";
    /// `stake_in_doubt` (M6's `tamp3`).
    pub const STAKE_IN_DOUBT: &str = "while a Stake of yours is in doubt";
    /// A machine's rote listed again at the grade before it, which waits on
    /// an alg (M5's `study3`): after the rote's name.
    pub const ONCE_HELD: &str = "in its place once you hold the alg it names";
    /// `treasury`, before its comparison.
    pub const TREASURY: &str = "while your treasury is ";
    /// `kw_headroom`, before its comparison.
    pub const KW_HEADROOM: &str = "while your supply less your draw is ";
    /// Before a treasury's figure, as `render_plan` writes money.
    pub const DOLLARS: &str = "$";
    /// After a headroom's figure.
    pub const KW: &str = " kW";
    /// `round`, before its comparison.
    pub const ROUND: &str = "while the round is ";
    /// `LT`.
    pub const BELOW: &str = "below";
    /// `LE`.
    pub const AT_MOST: &str = "at most";
    /// `EQ`.
    pub const EXACTLY: &str = "exactly";
    /// `NE`.
    pub const NOT: &str = "not";
    /// `GE`.
    pub const AT_LEAST: &str = "at least";
    /// `GT`.
    pub const ABOVE: &str = "above";
}
