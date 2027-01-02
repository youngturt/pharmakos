// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The string table's verifier section: every user-facing string this crate can
//! produce, in one place.
//!
//! Diagnostic codes are language-neutral and messages are not (spec section
//! 11). A client branches on the code; a player reads the message. So the codes
//! live in [`crate::catalogue`], which is a data table of *identity*, and the
//! words live here, which is a data table of *text*, and the two are joined by
//! the code. `tests/golden/verifier/expected.catalogue.json` pins the join, so
//! a code cannot lose its words and a set of words cannot lose its code.
//!
//! PLACEHOLDER: the one project-wide string table — owner, S6, with the editor.
//!
//! Spec section 11 says
//! every user-facing string in v1 is English and lives in *one* table: the user
//! interface, this catalogue, and `render_plan`'s plain-language rendering.
//! This module is that table's verifier section and nothing more. Who assembles
//! the single table, where it lives and what its wording is settles with the
//! editor at **S6** and is the **owner's** call; the skeleton plan already
//! carries the same PLACEHOLDER against T8. Until then a message is written
//! here, once, and read by everyone through [`text`].
//!
//! # Templates, not sentences
//!
//! A [`Text::message`] is a template: `{name}` is substituted by [`fill`] at the
//! moment the diagnostic is emitted. The template is what the catalogue golden
//! records, so the golden pins the *wording* rather than one rendering of it,
//! and there is exactly one string per code rather than one for the catalogue
//! and another at the call site that can drift away from it.
//!
//! A [`Text::beginner`] takes no substitutions. It is the plain-language
//! sentence, and it says what the rule is for rather than what this file did
//! wrong — a number in it would make it a second copy of the message.

use pharmakos_proto::json::grammar::Said;

use crate::arc::Gun;
use crate::tampering::Priced;

/// One row of the string table: a code and the two strings it shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Text {
    /// The diagnostic code these strings belong to.
    pub code: &'static str,
    /// The precise message, as a template. `{name}` is filled by [`fill`].
    pub message: &'static str,
    /// The plain-language sentence. Never templated.
    pub beginner: &'static str,
}

/// The verifier's rows of the one English string table, in code order.
///
/// Code order is the same order [`crate::catalogue::CATALOGUE`] is in, and a
/// test asserts that the two tables name exactly the same codes.
pub const VERIFIER_STRINGS: &[Text] = &[
    // --- E000x: decode and version ------------------------------------------
    Text {
        code: "E0001",
        message: "the playbook did not decode: {detail}",
        beginner: "This file is not a playbook the game can read. The message says where reading \
                   stopped.",
    },
    Text {
        code: "E0002",
        message: "`{field}` is not a field the schema declares. Unknown fields are rejected, \
                  never stripped.",
        beginner: "There is a name here that the playbook vocabulary does not have. Nothing is \
                   removed for you: correct the name or take the line out yourself.",
    },
    Text {
        code: "E0003",
        message: "`{field}` is reserved: {why}, and this build does not read it.",
        beginner: "{plain} It is refused rather than quietly ignored, so nothing you wrote \
                   disappears without you seeing it.",
    },
    Text {
        code: "E0004",
        message: "the schema version is {found}, and this build speaks {supported}.",
        beginner: "The file says it was written for a different version of the game.",
    },
    Text {
        code: "E0005",
        message: "`kind` is unset; a playbook must say whether it is a PLAYBOOK, a TEMPLATE or a \
                  SAMPLE.",
        beginner: "The file does not say what it is.",
    },
    Text {
        code: "E0006",
        message: "`author_kind` is SCRIPT, which is reserved for a later version and is rejected \
                  in v1.",
        beginner: "Scripts are not part of this version of the game.",
    },
    Text {
        code: "E0007",
        message: "`author_kind` is unset; an unset tag is an error, never a default.",
        beginner: "The file does not say who wrote it.",
    },
    Text {
        code: "E0008",
        message: "the recorded fingerprint does not match these bytes; the verifier has \
                  recomputed it.",
        beginner: "The stamp on this file was out of date. It has been worked out again for you.",
    },
    // E0009 to E0017: constructs in the v1 vocabulary that the sim refuses at
    // the seal because their effect needs a later stage (S2's plan, E8). Each
    // message says what was written and when it starts working.
    Text {
        code: "E0009",
        message: "a `queue_structure` row for any blueprint but `resonance_spire`, \
                  `sensor_spire` and `radio_mast` has no effect until S4, with the capability \
                  catalogue and its licences; it is refused rather than ignored.",
        beginner: "Only the Resonance Spire, the Sensor Spire and the Radio Mast can be queued so \
                   far, each with its licence; the other capability buildings come later in the \
                   game. Nothing you wrote is dropped: take the row out yourself.",
    },
    Text {
        code: "E0010",
        message: "a Build target names `{id}`; beside `generator` and S2's base kit, nothing can \
                  be built until S4, with the capability catalogue and its licences.",
        beginner: "This building cannot be made by a Build beacon in this build.",
    },
    Text {
        code: "E0011",
        message: "a Build target is anchored on `{arm}`; a target stands on a voxel or `on` a \
                  vent.",
        beginner: "A building is placed on a spot on the map, not on whichever beacon a selector \
                   picks. Pick the spot.",
    },
    Text {
        code: "E0012",
        message: "Defend mandate settings had no effect until S2's Defend mandate landed; this \
                  code is retired and raised by nothing.",
        beginner: "A Defend beacon takes its settings in this build.",
    },
    Text {
        code: "E0013",
        message: "Attack mandate settings had no effect until S2's Attack mandate landed; this \
                  code is retired and raised by nothing.",
        beginner: "An Attack beacon takes its settings in this build.",
    },
    Text {
        code: "E0014",
        message: "selector `most_threatened` had no effect until S2's threat estimate landed; this \
                  code is retired and raised by nothing.",
        beginner: "\"Most threatened\" picks your own beacon with the most enemy firepower seen \
                   inside its sphere.",
    },
    Text {
        code: "E0015",
        message: "selector filter `side: ENEMY_KNOWN` has no effect until S3, with the seat's \
                  knowledge store, except in `nearest` with no other filter field as an Attack \
                  target; it is refused rather than ignored.",
        beginner: "Picking among enemy beacons comes later. For now only an Attack beacon can \
                   pick one, the nearest your side knows of; any other selector picks among your \
                   own.",
    },
    Text {
        code: "E0016",
        message: "selector filter `tags` has no effect until S3: a beacon has no tag column to \
                  read yet, so writing tags is legal and filtering on them is not.",
        beginner: "Tags on a beacon are kept, but nothing can pick a beacon by its tags yet.",
    },
    Text {
        code: "E0017",
        message: "predicate `beacon_under_attack` had no effect until S2's combat gave a beacon \
                  a damage history to ask about; this code is retired and raised by nothing.",
        beginner: "Asking whether a beacon is under attack works in this build.",
    },
    Text {
        code: "E0018",
        message: "`{field}` carries {value}, which is not a value this build names; it is refused \
                  rather than read as a default.",
        beginner: "This setting holds a number the game does not know. Nothing is guessed for \
                   you: write one of the setting's names instead.",
    },
    Text {
        code: "E0019",
        message: "a Build target naming one of S2's base kit had no effect until S2's base kit \
                  landed; this code is retired and raised by nothing.",
        beginner: "Autocannons, mortars and walls can be built in this build.",
    },
    // E0020 to E0028: S3's predicates and `toward`, on the wire before they
    // had an effect, as E0009 to E0017 are. S3's `pred` retired them all when
    // it built the predicates and `toward`.
    Text {
        code: "E0020",
        message: "predicate `beacon_units_by_role` had no effect until S3's predicate catalogue landed; this code is \
                  retired and raised by nothing.",
        beginner: "How many units of a role a beacon has can be asked about in this build.",
    },
    Text {
        code: "E0021",
        message: "predicate `beacon_mandate` had no effect until S3's predicate catalogue landed; this code is \
                  retired and raised by nothing.",
        beginner: "Which job a beacon has can be asked about in this build.",
    },
    Text {
        code: "E0022",
        message: "predicate `beacon_has_structure` had no effect until S3's predicate catalogue landed; this code is \
                  retired and raised by nothing.",
        beginner: "Whether a beacon has a finished building can be asked about in this build.",
    },
    Text {
        code: "E0023",
        message: "predicate `enemy_units_near` had no effect until S3's predicate catalogue landed; this code is \
                  retired and raised by nothing.",
        beginner: "Enemy units near a place can be asked about in this build.",
    },
    Text {
        code: "E0024",
        message: "predicate `enemy_beacon_known` had no effect until S3's predicate catalogue landed; this code is \
                  retired and raised by nothing.",
        beginner: "Whether you know of an enemy beacon can be asked about in this build.",
    },
    Text {
        code: "E0025",
        message: "predicate `enemy_structure_near` had no effect until S3's predicate catalogue landed; this code is \
                  retired and raised by nothing.",
        beginner: "Enemy buildings near a place can be asked about in this build.",
    },
    Text {
        code: "E0026",
        message: "predicate `kw_supply` had no effect until S3's predicate catalogue landed; this code is \
                  retired and raised by nothing.",
        beginner: "Your power supply can be asked about in this build.",
    },
    Text {
        code: "E0027",
        message: "predicate `kw_draw` had no effect until S3's predicate catalogue landed; this code is \
                  retired and raised by nothing.",
        beginner: "Your power draw can be asked about in this build.",
    },
    Text {
        code: "E0028",
        message: "site `toward` had no effect until S3's stepping-stone site search landed; this \
                  code is retired and raised by nothing.",
        beginner: "A beacon can be placed as a stepping stone toward a feature in this build.",
    },
    Text {
        code: "E0029",
        message: "the playbook is longer than {max} characters, so none of it was read.",
        beginner: "This file is longer than a playbook may be, so nothing in it was checked. \
                   Take out what it does not need.",
    },
    Text {
        code: "E0030",
        message: "the verifier could not write this playbook's canonical form to take its plan \
                  fingerprint; this is a fault in the verifier, not in the file.",
        beginner: "Something went wrong inside the checker, not in your file, so this playbook \
                   cannot be sealed in this build. Report it.",
    },
    // S4's slice 1's contract refused the install row until the slice's sim
    // lane built it; retired, and kept so a saved report still reads.
    Text {
        code: "E0031",
        message: "an `install_rote` row had no effect in the build that wrote this report, \
                  which had no Sentry yet; it was refused rather than ignored.",
        beginner: "Installing a rote on a tower came later in the game. Nothing you wrote was \
                   dropped.",
    },
    // M8's `ears4`: `heard_near` asking after a voice, which no condition can until M8's
    // `voice5`.
    Text {
        code: "E0032",
        message: "`heard_near` asks after a VOICE, and GUNFIRE is the only sound it can ask \
                  after in this build.",
        beginner: "Your machines hear voices on the radio, but a playbook cannot wait for one \
                   yet. Ask about gunfire instead.",
    },
    // M8's `voice2a`: what `set_say` may not ask for yet.
    Text {
        code: "E0033",
        message: "`set_say` says something for a Mast or for anyone at all, which no set does \
                  in this build; MURMUR is the only loudness it may ask for.",
        beginner: "Loud calls come later in the game, with Radio Masts that listen. Murmur \
                   instead: friends close by will hear it.",
    },
    Text {
        code: "E0034",
        message: "`set_say` says something FROM_COVER, which no set does in this build; it may \
                  ask for AT_ONCE or ONLY_AT_HOME.",
        beginner: "Going to cover before speaking comes later in the game. Say it at once, or \
                   only at home.",
    },
    // --- E01xx: limits and required blocks -----------------------------------
    Text {
        code: "E0101",
        message: "{what} is required and is missing.",
        beginner: "A part that every playbook must have is not here.",
    },
    Text {
        code: "E0102",
        message: "the route has no steps.",
        beginner: "A playbook needs at least one step for the commander to walk.",
    },
    Text {
        code: "E0103",
        message: "the step names no action.",
        beginner: "This step does not say what to do.",
    },
    Text {
        code: "E0104",
        message: "{what} has no name.",
        beginner: "Give this a name, so the rest of the playbook can refer to it.",
    },
    Text {
        code: "E0105",
        message: "`{name}` is used twice; a name is unique {scope}.",
        beginner: "Two things share a name, so a reference to it would be ambiguous.",
    },
    Text {
        code: "E0106",
        message: "the handler has no condition.",
        beginner: "A rule needs something to watch for.",
    },
    Text {
        code: "E0107",
        message: "`max_fires` is {found}; it must be between 1 and {max}.",
        beginner: "A rule fires between once and a few times in a segment.",
    },
    Text {
        code: "E0108",
        message: "`cooldown_ms` is {found} ms; the minimum is {min} ms.",
        beginner: "A rule waits a while between firings, so put at least the minimum here.",
    },
    Text {
        code: "E0109",
        message: "`{field}` is {found} ms; a duration is never negative.",
        beginner: "Time does not run backwards. Use nothing, or more.",
    },
    Text {
        code: "E0110",
        message: "the playbook is {found} size units; the budget is {budget}.",
        beginner: "This playbook is larger than the seal allows. Take something out of it.",
    },
    Text {
        code: "E0111",
        message: "`{field}` is unset; an unset choice is an error, never a default.",
        beginner: "One of the choices here has been left blank.",
    },
    Text {
        code: "E0112",
        message: "the notebook is {found} characters; the maximum is {max}.",
        beginner: "The notebook is longer than a seat may keep.",
    },
    Text {
        code: "E0113",
        message: "the playbook has {found} handlers; this build compiles at most {max}.",
        beginner: "A playbook can carry only so many rules, however small each one is. Take \
                   some out.",
    },
    Text {
        code: "E0114",
        message: "the route has {found} steps; this build compiles at most {max}.",
        beginner: "A route can hold only so many steps, however small each one is. Take some \
                   out.",
    },
    Text {
        code: "E0115",
        message: "the rote has {found} cards; this build compiles at most {max}.",
        beginner: "A rote is a short list: a machine reads all of it on every beat. Take some \
                   cards out.",
    },
    // --- E02xx: conditions ---------------------------------------------------
    Text {
        code: "E0201",
        message: "the comparison names no operator.",
        beginner: "Say how to compare: at most, equal to, more than, and so on.",
    },
    Text {
        code: "E0202",
        message: "the percentage is {found}; it must be between 0 and 100.",
        beginner: "A percentage runs from none of it to all of it.",
    },
    Text {
        code: "E0203",
        message: "`{node}` has no items.",
        beginner: "This condition groups other conditions, and there are none inside it.",
    },
    Text {
        code: "E0204",
        message: "the condition is {found} levels deep; the limit is {max}.",
        beginner: "This condition is nested too deeply to be read at a glance. Flatten it.",
    },
    Text {
        code: "E0205",
        message: "the condition has {found} nodes; the limit is {max}.",
        beginner: "This condition has too many parts.",
    },
    Text {
        code: "E0206",
        message: "the condition names no predicate.",
        beginner: "This condition is empty.",
    },
    Text {
        code: "E0207",
        message: "`rule_fired` names `{id}`, which this playbook does not declare.",
        beginner: "There is no rule by that name in this playbook.",
    },
    Text {
        code: "E0208",
        message: "`step_reached` names `{label}`, which this playbook's route does not declare.",
        beginner: "There is no step by that name on the route.",
    },
    Text {
        code: "E0209",
        message: "an enemy predicate must declare its freshness.",
        beginner: "Say how recently you must have seen or heard the thing you are asking about.",
    },
    Text {
        code: "E0210",
        message: "`known_within_ms` is {found} ms, and a freshness of VISIBLE_NOW ({now}) reads \
                  no window; only KNOWN_WITHIN reads one.",
        beginner: "What is so this moment takes no time window. Leave the window out, or ask \
                   about what was seen or heard within it.",
    },
    // --- E03xx: control flow -------------------------------------------------
    Text {
        code: "E0301",
        message: "`{label}` is at or before this step; a jump only ever goes forward.",
        beginner: "A jump can send the commander onward, never back. That is part of why a \
                   playbook always finishes.",
    },
    Text {
        code: "E0302",
        message: "`wait_until` has no timeout, and every wait has one.",
        beginner: "A wait needs a time limit, or the commander could stand there all segment.",
    },
    Text {
        code: "E0303",
        message: "`hold` is {found} ms; a hold lasts a positive number of milliseconds.",
        beginner: "Say how long to hold for.",
    },
    Text {
        code: "E0304",
        message: "the jump names no target label.",
        beginner: "This says to jump, but not where to.",
    },
    Text {
        code: "E0305",
        message: "`{label}` is not a label this {scope} declares.",
        beginner: "There is no step by that name to jump to.",
    },
    // --- E04xx: references and placement -------------------------------------
    Text {
        code: "E0401",
        message: "`{id}` is not a beacon this seat's snapshot holds.",
        beginner: "The seat does not know a beacon by that name.",
    },
    Text {
        code: "E0402",
        message: "the voxel ({x}, {y}, {z}) lies outside the map, which is {sx} by {sy} by {sz}.",
        beginner: "That place is off the edge of the world.",
    },
    Text {
        code: "E0403",
        message: "the site ({x}, {y}, {z}) lies outside every one of this seat's spheres.",
        beginner: "A beacon goes up inside ground you already hold.",
    },
    Text {
        code: "E0404",
        message: "an enemy-side filter and a tag filter select nothing together: an enemy beacon \
                  carries none of your tags.",
        beginner: "Nothing can match both of these at once, so this selector never finds \
                   anything.",
    },
    Text {
        code: "E0405",
        message: "`{id}` is a beacon this seat does not own, and the one row that works there \
                  is `tamper`.",
        beginner: "Your commander gives orders at your own beacons. At an enemy's it can only \
                   tamper, in a step of its own.",
    },
    Text {
        code: "E0406",
        message: "the area is inside out: min ({minx}, {miny}, {minz}) is not at or below max \
                  ({maxx}, {maxy}, {maxz}) on every axis.",
        beginner: "The two corners of this box are the wrong way round, so the box holds nothing.",
    },
    Text {
        code: "E0407",
        message: "`covering` is legal only in a place_beacon's `at`, which is where a new beacon \
                  goes; here it names no site a beacon is placed at.",
        beginner: "\"A site covering a vent\" says where a new beacon goes, so it belongs in a \
                   place-beacon step and nowhere else.",
    },
    Text {
        code: "E0408",
        message: "`on` is legal only in a Build target's anchor, and as a `feature_id` in \
                  remove_build_target; here there is no structure for it to stand.",
        beginner: "\"On a vent\" says where a building goes, so it belongs in a Build target.",
    },
    Text {
        code: "E0409",
        message: "`covered` is legal only under `on` in a Build target inside the `initial` of a \
                  place_beacon whose `at` is `covering`: it means the feature that beacon was \
                  placed to cover.",
        beginner: "\"The vent this beacon was placed to cover\" only means something for a beacon \
                   placed to cover one, in the settings it starts with.",
    },
    Text {
        code: "E0410",
        message: "remove_build_target names the target it removes by its feature's `feature_id`; \
                  a description names no one target to remove.",
        beginner: "To take a building off the list, name the vent it stands on.",
    },
    Text {
        code: "E0411",
        message: "`coverage` must be omitted under `on`: the pick ranks the vents inside the \
                  target beacon's sphere, and coverage is not one of its filters there.",
        beginner: "Under \"on\", leave the coverage out.",
    },
    Text {
        code: "E0412",
        message: "`{id}` is not a feature this seat's snapshot holds.",
        beginner: "The seat does not know a vent or seam by that name.",
    },
    Text {
        code: "E0413",
        message: "`on` stands a structure on a heat vent, and {what} names a scrap seam.",
        beginner: "Buildings stand on vents. A seam is dug, not built on.",
    },
    Text {
        code: "E0414",
        message: "`{id}` is {side}; {role} names {wanted}.",
        beginner: "A Defend beacon protects your own beacons, and an Attack beacon attacks an \
                   enemy's.",
    },
    Text {
        code: "E0415",
        message: "{role} is a selector that ranks {found}; it must rank {wanted}.",
        beginner: "A Defend beacon protects your own beacons, and an Attack beacon attacks an \
                   enemy's, so a selector there has to look among the right side's beacons.",
    },
    Text {
        code: "E0416",
        message: "{what} column ({x}, {y}) lies outside the sphere of the beacon whose mandate \
                  holds the target.",
        beginner: "A beacon builds only inside its own sphere.",
    },
    Text {
        code: "E0417",
        message: "a wall's anchor names the wall and must be a voxel inside its box; {found}.",
        beginner: "A wall is found by its anchor, so the anchor has to be one of the wall's own \
                   voxels.",
    },
    Text {
        code: "E0418",
        message: "{what}; this Attack target must be one the seat has seen when the playbook \
                  is sealed: an enemy beacon at any time, a commander within the reach window, \
                  {max} ms.",
        beginner: "An Attack beacon attacks what the seat has seen: a beacon it has ever seen, \
                   or a commander seen recently. Look with a scout, or choose a target the seat \
                   has seen.",
    },
    Text {
        code: "E0419",
        message: "`enemy_commander` names seat {seat}, {why}; it hunts another seat's commander \
                  in this match, or, without a seat, the nearest the seat has seen.",
        beginner: "An Attack beacon hunts an enemy's commander. Name an enemy seat, or leave \
                   the seat out to hunt the nearest enemy commander seen.",
    },
    Text {
        code: "E0420",
        message: "`toward` is legal only in a place_beacon's `at`, which is where a stepping \
                  stone goes; here it names no site a beacon is placed at.",
        beginner: "\"A stepping stone toward a vent\" says where a new beacon goes, so it \
                   belongs in a place-beacon step and nowhere else.",
    },
    Text {
        code: "E0421",
        message: "`{id}` is an enemy beacon the seat has seen, and {role} names one of this \
                  seat's own beacons; an enemy beacon there resolves to nothing, and the step \
                  fails `no_target`.",
        beginner: "Only an Attack beacon's target can be an enemy beacon. Everywhere else, name \
                   one of your own beacons.",
    },
    Text {
        code: "E0422",
        message: "{what} on column {x}, {y}, and one building stands on a column: {then}.",
        beginner: "A beacon's column holds the beacon and nothing else. Choose a column beside \
                   it.",
    },
    // M8's `ears4`: only what was heard is measured from the commander.
    Text {
        code: "E0423",
        message: "`my_commander` is a place to measure from in `heard_near` only, and {predicate} \
                  is not it.",
        beginner: "Only gunfire can be asked about near your commander. Here, name one of your own \
                   beacons or a place on the map.",
    },
    // --- E05xx: settings and recycle -----------------------------------------
    Text {
        code: "E0501",
        message: "`{field}` is {found}; it must be between 0 and 100.",
        beginner: "A percentage runs from none of it to all of it.",
    },
    Text {
        code: "E0502",
        message: "the mandate settings name no mandate.",
        beginner: "Say which writ the beacon is on.",
    },
    Text {
        code: "E0503",
        message: "`{id}` is on the {mandate} writ; a build target is only added to a beacon on \
                  BUILD.",
        beginner: "Only a beacon told to build takes a build target.",
    },
    Text {
        code: "E0504",
        message: "`{id}` is the core, and the core cannot be recycled.",
        beginner: "The core is where the seat begins, and it cannot be taken apart.",
    },
    Text {
        code: "E0505",
        message: "`rotation_quarter_turns` is {found}; it must be between 0 and 3.",
        beginner: "A building turns in quarter turns: none, one, two or three.",
    },
    Text {
        code: "E0506",
        message: "`{id}` is not a blueprint the catalogue holds.",
        beginner: "There is no kind of building by that name.",
    },
    Text {
        code: "E0507",
        message: "`{id}` needs the {licence} licence, which this seat does not hold.",
        beginner: "The seat has not earned the right to build this yet. A licence is earned \
                   at a settlement and lasts the match.",
    },
    Text {
        code: "E0508",
        message: "`{field}` is {found}; a beacon holds at most {most} scouts.",
        beginner: "A beacon can field only so many scouts. Ask for fewer.",
    },
    Text {
        code: "E0509",
        message: "a `{id}` target carries a `wall_box`; only a `wall` target fills a box, and \
                  every other structure's footprint is its blueprint's.",
        beginner: "Only a wall is built as a box of voxels. Leave the box out, or make this \
                   target a wall.",
    },
    Text {
        code: "E0510",
        message: "`{field}` is {found}; it must be {range}.",
        beginner: "This setting has a range, and the value written is outside it.",
    },
    Text {
        code: "E0511",
        message: "a wall is not turned: `rotation_quarter_turns` is {found}, and a wall's is 0.",
        beginner: "A wall's box already says where every voxel goes, so it has no rotation.",
    },
    Text {
        code: "E0512",
        message: "the wall box is {found} voxels from `min.z` to `max.z`; a wall stands at least \
                  {min} voxels above the ground, and `min.z` lies at or below the ground, so \
                  this box cannot.",
        beginner: "A wall lower than this is climbable and blocks nothing. Raise the top of the \
                   box.",
    },
    Text {
        code: "E0513",
        message: "`{id}` {why}; a beacon holds one `resonance_spire`, because two interfere \
                  with each other.",
        beginner: "One Resonance Spire per beacon. Queue this one at another of your beacons, \
                   or take the row out.",
    },
    Text {
        code: "E0514",
        message: "`{id}` never stands as a structure in this build, so a predicate asking about \
                  one could never be true.",
        beginner: "Walls are built voxel by voxel, and nothing builds a Survey post yet, so \
                   neither can be asked about. Ask about a Generator, an autocannon, a mortar, \
                   a Sentry, a Proving House, a Resonance Spire, a Sensor Spire or a Radio Mast.",
    },
    Text {
        code: "E0515",
        message: "`clear_{list}` cannot stand {place}.",
        beginner: "A `clear_` setting empties a list the beacon already holds, so it goes in a \
                   Change settings row on its own: not beside entries of the same list, and \
                   not where the beacon or its new mandate starts with no list at all.",
    },
    Text {
        code: "E0516",
        message: "a rote names the machine `{id}`, which runs no rote; `sentry`, \
                  `autocannon`, `mortar` and `core` do.",
        beginner: "A rote is written for one kind of machine. In this build the guns run one: \
                   the Sentry, the autocannon, the mortar and the core's gun.",
    },
    Text {
        code: "E0517",
        message: "`{id}` has not been entered in the Ledger's books, so a vouch there fails; \
                  the Ledger enters every standing Stake at each settlement.",
        beginner: "A Stake can be vouched for only once the Ledger has entered it, at the end \
                   of a round. Vouch for this one in a later round.",
    },
    Text {
        code: "E0518",
        message: "a `{id}` target carries a `cable_to`; only a `cable` target has a far end.",
        beginner: "Only a cable joins two Stakes. Leave `cable_to` out, or make this target a \
                   cable.",
    },
    Text {
        code: "E0519",
        message: "{why}.",
        beginner: "A cable runs between two of your own Stakes, named by their names (b_00, \
                   b_01 and so on), and it is never turned.",
    },
    Text {
        code: "E0520",
        message: "the cable from `{from}` to `{to}` runs through column ({x}, {y}), outside the \
                  holding of every Build Stake that lays it, so it is never laid there and the \
                  cable is never whole.",
        beginner: "A cable is laid only inside the holding of the Build Stake that lays it. Have \
                   a Build Stake whose holding takes the whole run lay it, or drive a Stake in \
                   between and lay two shorter cables.",
    },
    Text {
        code: "E0521",
        message: "`{id}` holds no hand vouch, and {why}, so a commission there fails; a Stake \
                  goes on the roll only once the commander has vouched for it by hand.",
        beginner: "Your commander has to vouch for a Stake by hand before commissioning it, and \
                   can vouch only for a Stake the Ledger has entered, at the end of a round. Add \
                   the vouch before the commission, or commission it in a later round.",
    },
    Text {
        code: "E0522",
        message: "a rote for `{id}` reads `{reading}`, which the machine's sensor does not \
                  read: a Sentry senses its arc, and a gun with no arc its whole reach.",
        beginner: "A Sentry's sensor sees only the quarter in front of it, so its cards read \
                   its arc; a gun with no arc sees all round it, so its cards read its reach.",
    },
    Text {
        code: "E0523",
        message: "`{id}` holds no hand vouch, and {why}, so an underwrite there fails; a Stake \
                  pledges surety only once the commander has vouched for it by hand.",
        beginner: "Your commander has to vouch for a Stake by hand before underwriting it, and \
                   can vouch only for a Stake the Ledger has entered, at the end of a round. Add \
                   the vouch before the underwrite, or underwrite it in a later round.",
    },
    Text {
        code: "E0524",
        message: "{why}.",
        beginner: "A Proving House studies one line, judgement or kin, named by its target's `line` or set on site by a reline, which names the line it sets; no other building takes a line.",
    },
    Text {
        code: "E0525",
        message: "a card of a rote for `{id}` holds its shot to `{check}`, which its gun does \
                  not fit: {why}.",
        beginner: "Clear line keeps a gun that fires straight at its target from firing past a \
                   friend; clear blast keeps a gun whose shell bursts from landing it on one. \
                   Each gun takes the check that fits how it fires.",
    },
    Text {
        code: "E0526",
        message: "a card of a rote for `{id}` names {alg}, an alg your seat does not hold yet.",
        beginner: "A card may use an alg only once the Ledger has granted it to your seat, for \
                   proof a Proving House entered at a settlement. Save the rote for later, or \
                   use the raw words: it seals once your seat holds the alg.",
    },
    Text {
        code: "E0527",
        message: "this sets the kin tag on, a part your seat does not hold yet.",
        beginner: "A beacon can fit the kin tag to the units it makes only once the Ledger has \
                   granted the tag to your seat, for proof a Proving House on the kin line \
                   entered at a settlement. Leave it off until then.",
    },
    Text {
        code: "E0528",
        message: "a `tamper` row stands beside another row; it is alone in its step, because the \
                  commander walks to that row's own target.",
        beginner: "Tampering is a trip of its own: your commander walks up to one machine, or \
                   one Stake's key-core, and works there. Give each its own step.",
    },
    Text {
        code: "E0529",
        message: "a `tamper` row works at an enemy's beacon, named by its `e_` handle, and {why}.",
        beginner: "Your commander tampers with an enemy's machines, never your own. Pick a \
                   beacon of an enemy's that your side has seen.",
    },
    Text {
        code: "E0530",
        message: "this `tamper` row strips the whole Stake, at its key-core, and names one \
                  machine as well, which is never read.",
        beginner: "Strip the whole Stake, or one machine of it. To strip one machine, pick \
                   that act instead.",
    },
    Text {
        code: "E0531",
        message: "a card of a rote for `{id}` acts with `{act}` on `{reading}`; a machine marks \
                  only what its own sensor finds, and fires at nothing that only Stakes in doubt \
                  marked.",
        beginner: "A machine marks only what it found for itself, so no card marks a contact \
                   because another Stake did. A contact is unconfirmed while only Stakes in doubt \
                   have marked it, and a card may only hold its fire on one. It counts again once \
                   a Stake not in doubt marks it, or your commander scans the doubtful one.",
    },
    Text {
        code: "E0532",
        message: "a card of a rote for `{id}` acts with `{act}` on `structure_in_sight`; an enemy \
                  structure in sight may only be marked.",
        beginner: "No gun fires on an enemy building or Stake because it sees one. A machine may \
                   mark it instead, and a mortar the mark reaches by cable shells the place it \
                   names.",
    },
    Text {
        code: "E0533",
        message: "this press has `page_beats` {found}; {why}.",
        beginner: "Putting a Stake on the air gives it a page of 16, 32 or 64 beats. Each \
                   beat is used once, and a longer page takes longer to write. No other press \
                   has a page.",
    },
    Text {
        code: "E0534",
        message: "this list names `{what}` twice.",
        beginner: "Each kind of news goes once in a list: how loud it is said, and when, is \
                   decided there.",
    },
    Text {
        code: "W0501",
        message: "`seam_choice` SAFEST read as NEAREST until S2's threat estimate landed; it digs \
                  the nearest seam no known threat's weapon reaches, and this code is retired \
                  and raised by nothing.",
        beginner: "\"Safest\" digs the nearest seam that no enemy weapon your side sees can \
                   reach.",
    },
    Text {
        code: "W0502",
        message: "`{name}` is on this protect list more than once; its guards escort it once, \
                  and the repeat only adds a field to the edit.",
        beginner: "This asset is already on the list. Naming it again changes nothing.",
    },
    Text {
        code: "W0503",
        message: "this seat's snapshot shows no structure of this beacon's on column {x}, {y}, \
                  nor a Build target waiting there, and no earlier row of this playbook builds \
                  one there; unless one stands there when this row runs, it recycles nothing \
                  and the step fails `no_structure_there`.",
        beginner: "A recycle names a structure the visited beacon already has. Check the \
                   structure's column on the map.",
    },
    Text {
        code: "W0504",
        message: "this rote's cards from card {first} on that need `{id}` to be Vouched \
                  ({count} in all) are skipped by {machines} there until it is, and it may \
                  not be when this row runs; they read on down the list.",
        beginner: "Cards that challenge work only at a Stake your commander has vouched for. \
                   Add a vouch to a visit before this one, or put a card that needs no vouch \
                   where the gun reads it.",
    },
    Text {
        code: "W0505",
        message: "this rote's cards from card {first} on that need `{id}` to be Commissioned \
                  ({count} in all) are skipped by {machines} there while it is not on the \
                  roll and joined by whole cable to another Stake on the roll, and it may not \
                  be when this row runs; they read on down the list.",
        beginner: "Cards that mark, or read a mark, work only at a Stake on your roll that a \
                   whole cable joins to another. Commission the Stake and cable it, or leave \
                   those cards to Stakes that are.",
    },
    Text {
        code: "W0506",
        message: "`{id}` may hold no hand vouch when this row runs: the vouch this playbook \
                  presses there may come after it or not at all, and a commission there then \
                  fails.",
        beginner: "Put the vouch before the commission, in the same visit, so it is sure to \
                   come first.",
    },
    Text {
        code: "W0507",
        message: "`{id}` may hold no hand vouch when this row runs: the vouch this playbook \
                  presses there may come after it or not at all, and an underwrite there then \
                  fails.",
        beginner: "Put the vouch before the underwrite, in the same visit, so it is sure to \
                   come first.",
    },
    Text {
        code: "W0508",
        message: "`{id}` holds no hand vouch, so this rote's cards from card {first} on that \
                  need it Vouched ({count} in all) rest on one guarantor, `{guarantor}`{spire}: \
                  if {lost} falls, {machines} there skip them from the next tick and read on down \
                  the list.",
        beginner: "This Stake is Vouched only because one guarantor's surety covers it. Vouch \
                   for it by hand, or underwrite a second Stake whose holding covers it, so one \
                   loss does not drop its challenge cards.",
    },
    Text {
        code: "W0509",
        message: "`{id}` holds no hand vouch, so this rote's cards from card {first} on that \
                  need it Vouched ({count} in all) rest on the underwrite this playbook presses \
                  at `{guarantor}`: `{id}` is a ward only from the tick's end after that pledge, \
                  and only while `{guarantor}` stands; until then, and if it falls, {machines} \
                  there skip them and read on down the list.",
        beginner: "Surety covers this Stake once its guarantor's underwrite has been pressed. \
                   Vouch for it by hand if its cards must work from the start, whatever happens \
                   to the guarantor.",
    },
    Text {
        code: "W0510",
        message: "this Build target raises a Proving House at `{id}`, which holds no hand vouch \
                  and no surety, and no row of this playbook vouches for it or underwrites a \
                  Stake whose surety would cover it: a Stake below Vouched is offline, so the \
                  House's run waits there and it earns no proof until `{id}` is vouched by \
                  hand or covered by surety.",
        beginner: "A Proving House earns proof only at a Stake that is Vouched. Vouch for the \
                   Stake by hand, or cover it by surety, so its House can study.",
    },
    Text {
        code: "W0511",
        message: "this Build target raises a Proving House at the Stake this step places, which \
                  starts Unkeyed: a Stake below Vouched is offline, so the House earns no proof \
                  until a visit vouches for the new Stake by hand, which holds only where the \
                  Ledger has entered the Stake.",
        beginner: "A new Stake starts Unkeyed, and a Proving House earns proof only at a Stake \
                   that is Vouched. Plan a visit that vouches for it where the Ledger has \
                   entered it.",
    },
    Text {
        code: "W0512",
        message: "`{id}` is in doubt, and no row of this playbook scans it: until a scan there \
                  clears it, a Proving House there earns no proof{marks}. Once cleared, its run \
                  starts again, and this Push's book there is not clean either way.",
        beginner: "An enemy's hand was seen at this Stake, or its House found a machine running \
                   something you never installed. Send your commander to scan it: the scan mends \
                   what was stripped and clears the doubt.",
    },
    Text {
        code: "W0513",
        message: "every gun at `{id}` may hold its fire under the rote it is left with, and no \
                  gun of yours that fires covers its key-core: an enemy commander could work \
                  there unchallenged.",
        beginner: "A commander who stands at a key-core long enough can strip every gun of the \
                   Stake. Leave one gun that fires where it can reach the key-core.",
    },
    // --- E06xx and W06xx: economy, power and messaging -----------------------
    Text {
        code: "E0601",
        message: "the playbook adds {found} kW of draw beyond supply; set \
                  `allow_dormant_beacons` to accept the shortfall instead.",
        beginner: "There is not enough power for everything this playbook switches on.",
    },
    Text {
        code: "E0602",
        message: "a broadcast needs a Radio Mast, and coverage at the place it is sent from.",
        beginner: "Nothing can be sent without a mast.",
    },
    Text {
        code: "E0603",
        message: "the route orders up to {found}, past what the Ledger can price a seal at \
                  ({most}); order less in one playbook.",
        beginner: "This playbook asks for more than a seal can hold. The game would refuse it \
                   when you submit, so it is refused here first.",
    },
    Text {
        code: "W0601",
        message: "the grid is already {found} kW short.",
        beginner: "The power the seat has is already less than the power it is using.",
    },
    Text {
        code: "W0602",
        message: "committed spending of up to {found} outruns the projected treasury of \
                  {available}.",
        beginner: "This playbook may spend more than the seat has.",
    },
    Text {
        code: "W0603",
        message: "the playbook adds {found} kW of draw beyond supply; `allow_dormant_beacons` \
                  accepts it, and the beacons past the supply stay dormant.",
        beginner: "Some of what this playbook switches on will have no power and will sit idle.",
    },
    Text {
        code: "W0604",
        message: "the playbook may add up to {found} kW of draw beyond supply: an edit of a beacon \
                  that may already field what it orders is counted in full, because the view \
                  cannot see what the beacon fields.",
        beginner: "This playbook might switch on more than the seat's power can carry; it depends \
                   on what the beacons it edits already have.",
    },
    // --- W07xx: schedule, conflicts and staleness ----------------------------
    Text {
        code: "W0701",
        message: "the route needs at least {found} ms if every step runs, and the coming segment \
                  is {segment} ms.",
        beginner: "There is not time for this whole route this round.",
    },
    Text {
        code: "W0702",
        message: "`{id}` fires only while `{winner}` cannot: `{winner}` comes first, and its \
                  condition is true whenever this one's is, so this rule gets a turn only \
                  during `{winner}`'s cooldown or after its last fire.",
        beginner: "An earlier rule wins every time both are true, so this one mostly never gets \
                   a turn. Move it above the other rule, or narrow the other rule.",
    },
    Text {
        code: "W0703",
        message: "a reference to an enemy beacon rested on a sighting older than the reach \
                  window; such a reference is E0421 since S3, so this code is retired and raised \
                  by nothing.",
        beginner: "An enemy beacon is named only as an Attack target, where its age is checked.",
    },
    Text {
        code: "W0704",
        message: "{what} matches nothing you know of right now: {why}.",
        beginner: "Unless you learn of one before this step starts, it finds nothing and fails.",
    },
    Text {
        code: "W0705",
        message: "an earlier step places a beacon, so {what} may read differently when this \
                  step starts than it does now.",
        beginner: "A description is read when its step starts, and a beacon placed before then \
                   can change what it picks.",
    },
    Text {
        code: "W0706",
        message: "every vent a beacon at this fixed site could cover is already covered: {feature} \
                  by your `{beacon}`.",
        beginner: "A fixed site puts its beacon in the same place every time. A description such \
                   as \"the nearest vent you do not cover\" reads the map again each round.",
    },
    Text {
        code: "W0707",
        message: "the snapshot this report is about does not decode, so whether the route fits \
                  the coming segment was not checked.",
        beginner: "The game could not check this route's timing. That is a fault in the game, not \
                   in the playbook.",
    },
    Text {
        code: "W0708",
        message: "{what}, and the reach window is {max} ms; with no seat named, the Attack \
                  hunts, of the enemy commanders seen within it, the one its force walks to \
                  soonest from its staging point when it is ready to launch, and the force waits \
                  until there is one.",
        beginner: "This Attack beacon's raiders wait until your side has recently seen an enemy \
                   commander, then hunt the nearest one. Scouts help them find one sooner.",
    },
    Text {
        code: "W0709",
        message: "{what}; the Attack raids, of the enemy beacons the seat knows of, the one its \
                  force walks to soonest from its staging point when it is ready to launch, and \
                  the force waits until there is one.",
        beginner: "This Attack beacon's raiders wait until your side has seen an enemy beacon, \
                   then raid the nearest one it knows of. Scouts help them find one sooner.",
    },
    Text {
        code: "W0710",
        message: "{gun}{until}, and {what} may stand in {area}; {kind} fires on whatever moves \
                  {aims}, your own units included, unless its rote spares them.",
        beginner: "A gun whose rote fires on what moves fires on your own drones too; a kin \
                   rote challenges first and spares them. One of your \
                   beacons may be where this gun fires, and your drones come and go there.",
    },
    Text {
        code: "W0711",
        message: "{gun}{until}, and {what} may cross {area}; your mining drones walk it, and \
                  {kind} fires on whatever moves {aims}, unless its rote spares your units.",
        beginner: "A gun whose rote fires on what moves fires on your own drones too; a kin \
                   rote challenges first and spares them. Your mining \
                   drones walk between their beacon and the seam, and that walk may pass where \
                   this gun fires.",
    },
    Text {
        code: "W0712",
        message: "{gun}{until}, and {what} may cross {area}; under these rules {kind} fires on \
                  its own seat's Keybearer, unless its rote spares it.",
        beginner: "Under this match's rules a gun fires on its own Keybearer, unless its rote \
                   spares it. Your Keybearer's walk may pass where this gun fires.",
    },
    Text {
        code: "W0713",
        message: "{gun}{until}, and {what} may lie in {area}; your build drones walk to it and \
                  work there, and {kind} fires on whatever moves {aims}, unless its rote spares \
                  your units.",
        beginner: "A gun whose rote fires on what moves fires on your own drones too; a kin \
                   rote challenges first and spares them. Your build \
                   drones walk to each Build site and work there, and one of them may be where \
                   this gun fires.",
    },
    Text {
        code: "W0714",
        message: "this Build target names column {x}, {y}, as an earlier Build target of this \
                  step does; a seat holds one Build target other than a wall on a column, so \
                  this one is not written.",
        beginner: "Two buildings cannot share a column. Move one of them to a column of its own.",
    },
    Text {
        code: "W0715",
        message: "{gun}{until}, and {what} may lie in {area}; your build drones lay a cable \
                  along its run and mend it there, and {kind} fires on whatever moves {aims}, \
                  unless its rote spares your units.",
        beginner: "A gun whose rote fires on what moves fires on your own drones too; a kin \
                   rote challenges first and spares them. Your build \
                   drones walk the line between the two Stakes to lay the cable, and part of it \
                   may be where this gun fires.",
    },
    Text {
        code: "W0716",
        message: "`{id}` is on the roll, or a row puts it there, but no whole cable, and no cable \
                  a Build target lays, joins it to another Stake on the roll; it may be set \
                  apart, and then works as Vouched: a network needs two.",
        beginner: "Commissioned works only where whole cable joins a Stake to another Stake on \
                   your roll. Lay a cable from this Stake to another one you commission.",
    },
    Text {
        code: "W0717",
        message: "{resting} on the network by the one cable from `{from}` to `{to}`: a cut there \
                  {after} as Vouched until the cable is whole again.",
        beginner: "One cut cable takes this Stake off the network. A second cable to another \
                   Stake on the roll keeps it joined when one is cut.",
    },
    Text {
        code: "W0718",
        message: "the cable from `{from}` to `{to}` runs under {what} at column ({x}, {y}), whose \
                  footing no edit reaches, so the cable is never whole while it stands.",
        beginner: "Nothing can be dug or laid under a building. Run the cable between two Stakes \
                   whose straight line passes no building of yours.",
    },
    Text {
        code: "W0719",
        message: "this work keeps your commander standing for {time} where {guns} may fire on \
                  the commander, and a hit breaks the work. Your side sees an enemy's gun and \
                  never the rote it runs, so it may hold its fire; many rotes fire only on what \
                  moves, so the walk in is a risk too.",
        beginner: "Your commander stands still while it strips a machine or a Stake, and one hit \
                   ends the work with nothing done. Pick a target no enemy gun reaches, or send a \
                   force to take the gun down first.",
    },
    Text {
        code: "W0720",
        message: "{what}, older than the reach window, {max} ms; a beacon does not move, so the \
                  raid still goes on an old look, and decides where it arrives whether its beacon \
                  still stands.",
        beginner: "Your side's look at the enemy beacon this raid goes to is old. The raid still \
                   goes, but the beacon may have fallen or gained guns since; a scout's fresh \
                   look tells you.",
    },
    Text {
        code: "W0721",
        message: "no whole cable joins {stake} to the Stakes that report to your seat, so its \
                  raid picks {target} from what that Stake and any cabled to it have seen or \
                  been told, which may not be what your seat knows; the force waits until they \
                  {known}.",
        beginner: "A Stake with no cable home hears only what reaches it on foot or, on the air, by \
                   radio. Lay a cable to a Stake that reports to your seat, or name the target \
                   yourself: an order brings what it names.",
    },
    Text {
        code: "W0722",
        message: "{mortar} may fire on a marked place it does not see, and its reach and blast \
                  take in {places}. Without kin on the network, a gun knows of no friend it does \
                  not see but your commander, so its shells may land on your raid.",
        beginner: "A mortar on marks shells where another machine saw an enemy, and your raiders \
                   may be there. Keep the raid out of its reach, or give the mortar a rote that \
                   fires on no marks, until you hold kin on the network.",
    },
    Text {
        code: "W0723",
        message: "{wall} stands at or above the eye of {gun}, and may hide what is behind it from \
                  there{more}.",
        beginner: "A gun looks from its own eye, and a wall as high as the eye hides what lies \
                   behind it. Build the wall lower, or put the gun on higher ground or in front \
                   of the wall.",
    },
    Text {
        code: "W0724",
        message: "your seat's only word of {target} is a rumour: unconfirmed, with no confirmed \
                  look beside it. Being unconfirmed refuses nothing by itself, but the word may \
                  be wrong, and the raid may find nothing there.",
        beginner: "What a Stake below Vouched, or one in doubt, tells you is unconfirmed, and so \
                   is what comes by radio. Send a scout or your commander to look first: what a \
                   unit sees for itself is confirmed.",
    },
    // M8's `ears4`: a window longer than a sound is kept.
    Text {
        code: "W0725",
        message: "`known_within_ms` is {found} ms, and a sound is kept for {max} ms after it was \
                  last heard (`sensing.ear_memory_ms` in the rules table): this asks about the \
                  last {max} ms and no farther back.",
        beginner: "Your side forgets gunfire some time after the last shot, so a longer window \
                   finds nothing more.",
    },
    // M8's `voice2a`: what may be said, where nobody can say it.
    Text {
        code: "W0726",
        message: "{what}, and {why}.",
        beginner: "A Stake joins the air when your commander presses KEY there, and that needs \
                   the Stake commissioned and a Radio Mast of yours that hears it. Until then \
                   its news goes home on foot or by cable.",
    },
    // --- I...: information ---------------------------------------------------
    Text {
        code: "I0001",
        message: "the route is at least {found} ms of walking, between the places it names.",
        beginner: "The least time the walking can take; going round anything in the way takes \
                   longer.",
    },
    Text {
        code: "I0002",
        message: "`{selector}` would resolve to `{id}` right now.",
        beginner: "What this selector picks if the round started now.",
    },
    Text {
        code: "I0003",
        message: "`{field}` is omitted and reads as {value}.",
        beginner: "A setting left out takes its named default.",
    },
    Text {
        code: "I0004",
        message: "`repair_threshold_pct` is 0, so this Build beacon's drones never repair a \
                  structure; its units and the commander are still repaired.",
        beginner: "A repair threshold of 0 means never. Write a percentage to have damaged \
                   structures repaired.",
    },
    Text {
        code: "I0005",
        message: "`pace` is AVOID_KNOWN_THREATS, and the seat's view holds no enemy beacon in \
                  sight; unless the seat sees an armed enemy when the move starts, it goes as \
                  DIRECT does.",
        beginner: "Avoiding threats needs an enemy your side can see. None is in sight now, so \
                   unless one is when the walk starts, it goes straight.",
    },
    Text {
        code: "I0006",
        message: "`breach_allowed` is true, and only a mortar whose beacon's `roe` is FREE_FIRE \
                  shells a breach: RETURN_FIRE never fires at a wall, and a Build beacon's \
                  omitted `roe` reads as RETURN_FIRE. Without one, the demolition charge \
                  breaches alone.",
        beginner: "Mortars help a raid through a wall only when their beacon is set to \
                   FREE_FIRE. Otherwise the raiders' demolition charge does the work by itself.",
    },
    Text {
        code: "I0007",
        message: "{count} more `{code}` not listed: a report lists at most {max} of one code \
                  one by one{budget}.{verdict}",
        beginner: "Not shown: {count} more `{code}`. {next}",
    },
    Text {
        code: "I0008",
        message: "{gun} runs a rote that spares your units, but {what} may lie in {area}; its \
                  shell bursts where it lands, so a shell aimed at a stranger beside your units \
                  may hit them too.",
        beginner: "A shell that bursts hurts everything near where it lands. This gun's rote \
                   never aims at your own units, but a shell aimed at an enemy beside them can \
                   still hit them.",
    },
    Text {
        code: "I0009",
        message: "stripping `{id}` is priced at {found} ms of work: {why}.",
        beginner: "The more an enemy trusts its Stake, the longer it takes to strip. The grade \
                   in force when the work starts sets the time.",
    },
];

// --- The words of `I0007`, by the left-out code's severity -------------------
//
// `I0007` closes a report once per code it left diagnostics out of (S3's
// `vcap`); its words are true for the code it names.

/// `E0003`'s `{why}` for a word the schema holds for later.
pub const RESERVED_FOR_LATER: &str = "the schema holds it back for a later stage or version";
/// `E0003`'s `{plain}` for a word the schema holds for later.
pub const RESERVED_FOR_LATER_PLAIN: &str = "This is a word the game keeps for later.";
/// `E0003`'s `{why}` for a word whose rule was retired.
pub const RESERVED_RETIRED: &str =
    "the rule it served was retired, and the schema keeps the name so that it is never used again";
/// `E0003`'s `{plain}` for a word whose rule was retired.
pub const RESERVED_RETIRED_PLAIN: &str = "This word belonged to a rule the game no longer has.";

/// `I0007`'s `{verdict}` for an error code: the left-out ones still refuse.
pub const LEFT_OUT_STILL_REFUSE: &str =
    " Each left out still stops the playbook qualifying, as the ones listed do.";
/// `I0007`'s `{budget}` for `I0003` alone: no per-setting note is written once
/// `E0110` has fired.
pub const LEFT_OUT_PAST_THE_BUDGET: &str = ", and no `I0003` once the size budget is past";
/// `I0007`'s `{next}` for an error or a warning.
pub const LEFT_OUT_NEXT_FIX: &str = "Deal with the ones shown, then check again to see the rest.";
/// `I0007`'s `{next}` for a note.
pub const LEFT_OUT_NEXT_NOTE: &str = "They say the same kind of thing as the ones shown.";

// --- Words the templates' arguments use --------------------------------------
//
// A template's `{what}`, `{why}`, `{feature}` and `{value}` are filled at the
// call site, and the English they are filled with lives here rather than there,
// so the one table holds every word a player reads.

/// The way a Sentry faces, from its quarter turns clockwise from north, as
/// the arc warnings say it (`W0710` to `W0712`).
#[must_use]
pub const fn facing_word(quarter_turns: u8) -> &'static str {
    match quarter_turns % 4 {
        0 => "north",
        1 => "east",
        2 => "south",
        _ => "west",
    }
}

/// The arc warnings' Fix on a gun that stands: recycle it, in a visit to its
/// beacon first in the route (decisions-log item 249). `None` for a core's
/// gun, which is no structure to recycle.
#[must_use]
pub(crate) const fn fix_recycle(gun: Gun) -> Option<&'static str> {
    match gun {
        Gun::Sentry => Some("Recycle the Sentry: visit its beacon first and take it down"),
        Gun::Autocannon => Some("Recycle the autocannon: visit its beacon first and take it down"),
        Gun::Mortar => Some("Recycle the mortar: visit its beacon first and take it down"),
        Gun::Core => None,
    }
}

/// The arc warnings' Fix on a stripped gun that stands, whose Stake's rote
/// would spare the seat's own units were it mended (M6's `tamp2`).
pub(crate) const FIX_SCAN_FIRST: &str =
    "Scan its Stake first, which mends the gun: it then spares your own units";

/// The label of the route step [`FIX_SCAN_FIRST`] adds.
pub(crate) const SCAN_LABEL: &str = "scan the Stake";

/// `W0512`'s Fix.
pub(crate) const FIX_SCAN_HERE: &str = "Scan the Stake first, in this visit";

/// `W0512`'s `{marks}` at a Stake Commissioned in force (decisions-log item
/// 342).
pub(crate) const DOUBT_MARKS: &str =
    ", and a contact that only Stakes in doubt marked is unconfirmed, which no card fires at";

/// `W0719`'s `{time}`: what the work keeps the commander for; about that where
/// the grade it is priced by may change before it starts; or the most it may
/// where its price is the longest of three.
#[must_use]
pub(crate) fn work_time(ms: i128, priced: Priced) -> Said {
    match priced {
        Priced::Machine => pharmakos_proto::said!("{} ms", ms),
        Priced::Shown(_) => pharmakos_proto::said!("about {} ms", ms),
        Priced::Unseen => pharmakos_proto::said!("up to {} ms", ms),
    }
}

/// `W0719`'s `{guns}`: one enemy gun the seat has seen, and how many more may
/// fire there.
#[must_use]
pub(crate) fn enemy_guns(gun: &crate::scope::KnownGun, more: usize) -> Said {
    let first = enemy_gun(gun);
    match more {
        0 => first,
        1 => pharmakos_proto::said!("{} and one more enemy gun", first),
        more => pharmakos_proto::said!("{} and {} more enemy guns", first, more),
    }
}

/// One enemy gun the seat has seen: what it is, where, and either the way it
/// faces or how long ago it was seen.
fn enemy_gun(gun: &crate::scope::KnownGun) -> Said {
    let kind = Gun::of_machine(gun.machine);
    let what = pharmakos_proto::said!(
        "seat {}'s {} at ({}, {}, {})",
        gun.owner.raw(),
        match kind {
            Some(Gun::Core) => "core gun",
            Some(gun) => gun_noun(gun),
            None => "gun",
        },
        gun.at.x,
        gun.at.y,
        gun.at.z
    );
    let sentry = kind == Some(Gun::Sentry);
    match (gun.facing, gun.age_ms) {
        (Some(facing), _) => {
            pharmakos_proto::said!("{}, facing {},", what, facing_word(facing.raw()))
        }
        (None, age) if sentry => pharmakos_proto::said!(
            "{}, last seen {} ms ago and facing a way your side does not know,",
            what,
            age
        ),
        (None, 0) => what,
        (None, age) => pharmakos_proto::said!("{}, last seen {} ms ago,", what, age),
    }
}

/// `I0009`'s `{why}`: the grade the seat's snapshot shows the Stake at now,
/// or that it shows none, so the longest of the three is read. The note is a
/// whole Stake's; one machine's strip has one time and no note.
#[must_use]
pub(crate) const fn strip_priced_by(priced: Priced) -> &'static str {
    use pharmakos_sim::holdfast::Grade;
    match priced {
        Priced::Machine => "one machine's strip has one time",
        Priced::Shown(Grade::Unkeyed) => {
            "your snapshot shows it Unkeyed now, and the grade when the work starts sets the time"
        }
        Priced::Shown(Grade::Vouched) => {
            "your snapshot shows it Vouched now, and the grade when the work starts sets the time"
        }
        Priced::Shown(Grade::Commissioned) => {
            "your snapshot shows it Commissioned now, and the grade when the work starts sets the \
             time"
        }
        Priced::Unseen => {
            "your side does not see it now, so this is the longest of the three grades' times"
        }
    }
}

/// The label of the route step [`fix_recycle`] adds; `None` for a core's gun.
#[must_use]
pub(crate) const fn recycle_label(gun: Gun) -> Option<&'static str> {
    match gun {
        Gun::Sentry => Some("recycle the Sentry"),
        Gun::Autocannon => Some("recycle the autocannon"),
        Gun::Mortar => Some("recycle the mortar"),
        Gun::Core => None,
    }
}

/// The arc warnings' Fix on a gun a row writes, where no turn clears it:
/// install its kin rote first in that visit, so it challenges first and
/// spares the seat's own units. `None` for a core's gun, which no row
/// raises.
#[must_use]
pub(crate) const fn fix_kin(gun: Gun) -> Option<&'static str> {
    match gun {
        Gun::Sentry => Some(
            "Install `sentry.kin` first in this visit: the Sentry challenges first and spares your units",
        ),
        Gun::Autocannon => Some(
            "Install `autocannon.kin` first in this visit: the autocannon challenges first and spares your units",
        ),
        Gun::Mortar => Some(
            "Install `mortar.kin` first in this visit: the mortar challenges first and spares your units",
        ),
        Gun::Core => None,
    }
}

/// The arc warnings' Fix in the warned row's own place: its rote becomes the
/// gun's kin rote. `None` for the core's gun, whose rote no turn installs.
#[must_use]
pub(crate) const fn fix_kin_in_row(gun: Gun) -> Option<&'static str> {
    match gun {
        Gun::Sentry => Some(
            "Install `sentry.kin` in this row in place of its rote: the Sentry challenges first and spares your units",
        ),
        Gun::Autocannon => Some(
            "Install `autocannon.kin` in this row in place of its rote: the autocannon challenges first and spares your units",
        ),
        Gun::Mortar => Some(
            "Install `mortar.kin` in this row in place of its rote: the mortar challenges first and spares your units",
        ),
        Gun::Core => None,
    }
}

/// The label of a kin rote's first card, as `library/rotes/sentry.kin.jsonc`
/// writes it: it fires on what moves and has not answered.
pub const KIN_STRANGER_LABEL: &str = "a stranger moves";

/// The label of a kin rote's second card: it holds fire on one of the seat's
/// own units that has answered.
pub const KIN_FRIEND_LABEL: &str = "a friend answers";

/// The arc warnings' `area`: where the gun may fire.
#[must_use]
pub(crate) const fn gun_area(gun: Gun, bursts: bool) -> &'static str {
    match (gun, bursts) {
        (Gun::Sentry, _) => "its arc",
        (Gun::Autocannon | Gun::Mortar | Gun::Core, false) => "its reach",
        (Gun::Autocannon | Gun::Mortar | Gun::Core, true) => "its reach or its shell's blast",
    }
}

/// The arc warnings' `kind`: the gun, as a kind.
#[must_use]
pub(crate) const fn gun_kind(gun: Gun) -> &'static str {
    match gun {
        Gun::Sentry => "a Sentry",
        Gun::Autocannon => "an autocannon",
        Gun::Mortar => "a mortar",
        Gun::Core => "a core's gun",
    }
}

/// The arc warnings' `aims`: what the gun reads for what moves.
#[must_use]
pub(crate) const fn gun_aims(gun: Gun) -> &'static str {
    match gun {
        Gun::Sentry => "in the quarter in front of it",
        Gun::Autocannon | Gun::Mortar | Gun::Core => "within its reach",
    }
}

/// `W0504`'s and `W0505`'s `machines`: the guns at a Stake that run a
/// rote for one machine.
#[must_use]
pub(crate) const fn gun_crew(gun: Gun) -> &'static str {
    match gun {
        Gun::Sentry => "the Sentries",
        Gun::Autocannon => "the autocannons",
        Gun::Mortar => "the mortars",
        Gun::Core => "the core's gun",
    }
}

/// A gun's noun, after "the" or "your".
const fn gun_noun(gun: Gun) -> &'static str {
    match gun {
        Gun::Sentry => "Sentry",
        Gun::Autocannon => "autocannon",
        Gun::Mortar => "mortar",
        Gun::Core => "core's gun",
    }
}

/// A gun that stands, as the sensing warnings name it: by its voxel, or by its
/// column where its height is not known.
#[must_use]
pub(crate) fn gun_that_stands(
    gun: Gun,
    column: (i32, i32),
    at: Option<pharmakos_proto::gp::v1::Voxel>,
) -> Said {
    match at {
        Some(at) => {
            pharmakos_proto::said!("your {} at ({}, {}, {})", gun_noun(gun), at.x, at.y, at.z)
        }
        None => pharmakos_proto::said!("your {} at ({}, {})", gun_noun(gun), column.0, column.1),
    }
}

/// A gun a Build target raises, on a warning that sits on that target.
#[must_use]
pub(crate) fn gun_this_target_raises(gun: Gun) -> Said {
    pharmakos_proto::said!("the {} this target raises", gun_noun(gun))
}

/// `W0723`'s `{gun}` for a gun another Build target of the playbook raises.
#[must_use]
pub(crate) fn gun_this_playbook_raises(gun: Gun, at: pharmakos_proto::gp::v1::Voxel) -> Said {
    pharmakos_proto::said!(
        "the {} this playbook raises at ({}, {}, {})",
        gun_noun(gun),
        at.x,
        at.y,
        at.z
    )
}

/// `W0722`'s `{places}`: the first place one of the seat's raids goes to or
/// gathers at, and how many more there are.
#[must_use]
pub(crate) fn raid_places(first: crate::sensing::RaidPlace, more: usize) -> Said {
    use crate::sensing::RaidPlace;
    let (what, at) = match first {
        RaidPlace::Target(at) => ("a raid's target", at),
        RaidPlace::Staging(at) => ("a raid's staging point", at),
    };
    let first = pharmakos_proto::said!("{} at ({}, {}, {})", what, at.x, at.y, at.z);
    match more {
        0 => first,
        1 => pharmakos_proto::said!("{} and one more place your raids use", first),
        more => pharmakos_proto::said!("{} and {} more places your raids use", first, more),
    }
}

/// `W0723`'s `{wall}` for a wall the playbook writes, by its highest voxel.
#[must_use]
pub(crate) fn wall_this_target_builds(highest: i32) -> Said {
    pharmakos_proto::said!("the wall this target builds, up to z {},", highest)
}

/// `W0723`'s `{wall}` for a wall the seat's Build orders already hold, by a
/// corner of it at its highest voxel.
#[must_use]
pub(crate) fn wall_already_ordered(corner: pharmakos_proto::gp::v1::Voxel) -> Said {
    pharmakos_proto::said!(
        "your wall at ({}, {}), up to z {},",
        corner.x,
        corner.y,
        corner.z
    )
}

/// `W0723`'s `{more}` for a wall: how many more guns it may hide things from.
#[must_use]
pub(crate) fn more_guns(more: usize) -> Said {
    match more {
        0 => pharmakos_proto::said!(""),
        1 => pharmakos_proto::said!("; it may from one more of your guns too"),
        more => pharmakos_proto::said!("; it may from {} more of your guns too", more),
    }
}

/// `W0723`'s `{more}` for a gun: how many more walls may hide things from it.
#[must_use]
pub(crate) fn more_walls(more: usize) -> Said {
    match more {
        0 => pharmakos_proto::said!(""),
        1 => pharmakos_proto::said!("; one more of your walls may too"),
        more => pharmakos_proto::said!("; {} more of your walls may too", more),
    }
}

/// The arc warnings' Fix: turn the Sentry to the facing named.
#[must_use]
pub const fn fix_face(quarter_turns: u8) -> &'static str {
    match quarter_turns % 4 {
        0 => "Turn the Sentry to face north",
        1 => "Turn the Sentry to face east",
        2 => "Turn the Sentry to face south",
        _ => "Turn the Sentry to face west",
    }
}

/// The arc warnings' `gun`, for a gun a Build target raises: the row the
/// warning sits on, and for a Sentry the way it will face.
#[must_use]
pub(crate) fn arc_raised(gun: Gun, facing: u8) -> Said {
    match gun {
        Gun::Sentry => pharmakos_proto::said!(
            "the Sentry this target raises will face {}",
            facing_word(facing)
        ),
        Gun::Autocannon | Gun::Mortar | Gun::Core => {
            pharmakos_proto::said!("the {} this target raises", gun_noun(gun))
        }
    }
}

/// The arc warnings' `gun`, for a Sentry that stands and that a Build
/// settings row's target turns.
#[must_use]
pub fn arc_reset(facing: u8) -> Said {
    pharmakos_proto::said!(
        "the Sentry this target turns will face {}",
        facing_word(facing)
    )
}

/// The arc warnings' `until`, where nothing is said of a later rote.
#[must_use]
pub fn arc_no_until() -> Said {
    pharmakos_proto::said!("")
}

/// The arc warnings' `until` for a gun that is stripped (M6's `tamp2`): it
/// runs its basic rote until it is mended, by the row of the route's step
/// named, from 1, or by nothing this playbook does.
#[must_use]
pub fn arc_stripped(step: Option<usize>) -> Said {
    match step {
        Some(step) => pharmakos_proto::said!(
            " (it was stripped, so it runs the basic rote until step {} mends it)",
            step
        ),
        None => pharmakos_proto::said!(
            " (it was stripped, so it runs the basic rote until a scan or a new install mends it)"
        ),
    }
}

/// The arc warnings' `until`: the Stake's Sentries run the rote they run
/// now, which may fire on the seat's own units, until a row installs `id`
/// there, which spares them; the row's step of the route, from 1, or none
/// for a rule's response (decisions-log item 280).
#[must_use]
pub fn arc_until(id: &str, step: Option<usize>, basic: bool) -> Said {
    let now = if basic {
        "the basic rote"
    } else {
        "the rote installed at its Stake"
    };
    let id = pharmakos_proto::json::grammar::quoted(id);
    match step {
        Some(step) => pharmakos_proto::said!(
            " (it may run {} until a row of step {} installs `{}` there)",
            now,
            step,
            id
        ),
        None => pharmakos_proto::said!(
            " (it may run {} until a rule's response installs `{}` there)",
            now,
            id
        ),
    }
}

/// The arc warnings' `gun`, for a Sentry an install row turns.
#[must_use]
pub fn arc_turned(facing: u8) -> Said {
    pharmakos_proto::said!(
        "the Sentry this row turns will face {}",
        facing_word(facing)
    )
}

/// The arc warnings' `gun`, for a gun that stands and that no row of the
/// playbook touches: where it stands, by its voxel when the snapshot holds
/// one and by its column otherwise, and for a Sentry the way it faces.
#[must_use]
pub(crate) fn arc_standing(
    gun: Gun,
    column: (i32, i32),
    at: Option<pharmakos_proto::gp::v1::Voxel>,
    facing: u8,
) -> Said {
    if gun != Gun::Sentry {
        return gun_that_stands(gun, column, at);
    }
    match at {
        Some(at) => pharmakos_proto::said!(
            "your Sentry at ({}, {}, {}), which an install row's turn at a visit to its beacon re-faces, faces {}",
            at.x,
            at.y,
            at.z,
            facing_word(facing)
        ),
        None => pharmakos_proto::said!(
            "your Sentry at ({}, {}), which an install row's turn at a visit to its beacon re-faces, faces {}",
            column.0,
            column.1,
            facing_word(facing)
        ),
    }
}

/// `W0710`'s `what`: the first of the seat's own beacons in the arc, by id,
/// and how many more there are.
#[must_use]
pub fn arc_beacons(first: &str, more: usize) -> Said {
    let first = pharmakos_proto::json::grammar::quoted(first);
    match more {
        0 => pharmakos_proto::said!("your beacon {}", first),
        1 => pharmakos_proto::said!("your beacon {} and one more of your beacons", first),
        more => pharmakos_proto::said!("your beacon {} and {} more of your beacons", first, more),
    }
}

/// `W0711`'s `what`: the first haul that crosses the arc, by its mining beacon
/// and its seam's anchor, and how many more there are.
#[must_use]
pub fn arc_hauls(beacon: &str, seam: (i32, i32), more: usize) -> Said {
    let beacon = pharmakos_proto::json::grammar::quoted(beacon);
    let (x, y) = seam;
    match more {
        0 => pharmakos_proto::said!(
            "the haul between {} and the {} ({}, {})",
            beacon,
            SEAM_NAME,
            x,
            y
        ),
        1 => pharmakos_proto::said!(
            "the haul between {} and the {} ({}, {}), and one more haul,",
            beacon,
            SEAM_NAME,
            x,
            y
        ),
        more => pharmakos_proto::said!(
            "the haul between {} and the {} ({}, {}), and {} more hauls,",
            beacon,
            SEAM_NAME,
            x,
            y,
            more
        ),
    }
}

/// `W0712`'s `what`: the first leg of the route that crosses the arc, by the
/// step it walks to (numbered from 1), and how many more there are.
#[must_use]
pub fn arc_legs(step: usize, more: usize) -> Said {
    match more {
        0 => pharmakos_proto::said!("your Keybearer's walk to step {}", step),
        1 => pharmakos_proto::said!(
            "your Keybearer's walk to step {}, and one more leg of the route,",
            step
        ),
        more => pharmakos_proto::said!(
            "your Keybearer's walk to step {}, and {} more legs of the route,",
            step,
            more
        ),
    }
}

/// `I0008`'s `what` for the seat's own structures in a shell's reach and
/// blast: the first, by its column, and how many more there are.
#[must_use]
pub fn arc_structures(first: (i32, i32), more: usize) -> Said {
    let (x, y) = first;
    match more {
        0 => pharmakos_proto::said!("your structure at ({}, {})", x, y),
        1 => pharmakos_proto::said!(
            "your structure at ({}, {}) and one more of your structures",
            x,
            y
        ),
        more => pharmakos_proto::said!(
            "your structure at ({}, {}) and {} more of your structures",
            x,
            y,
            more
        ),
    }
}

/// `W0713`'s `what`: the first Build site in the arc, by its column, with
/// the way to it when the beacon that holds it is named (`way`), and how many
/// more sites there are.
#[must_use]
pub fn arc_sites(site: (i32, i32), way: bool, more: usize) -> Said {
    let (x, y) = site;
    let first = if way {
        pharmakos_proto::said!("the Build site at ({}, {}), or the way to it,", x, y)
    } else {
        pharmakos_proto::said!("the Build site at ({}, {})", x, y)
    };
    match (more, way) {
        (0, _) => first,
        (1, true) => pharmakos_proto::said!("{} and one more Build site,", first),
        (1, false) => pharmakos_proto::said!("{}, and one more Build site,", first),
        (more, true) => pharmakos_proto::said!("{} and {} more Build sites,", first, more),
        (more, false) => pharmakos_proto::said!("{}, and {} more Build sites,", first, more),
    }
}

/// `W0715`'s `what`: the first cable run that crosses the arc, by its two
/// Stakes, and how many more there are (S4's slice 3).
#[must_use]
pub fn arc_cables(from: &str, to: &str, more: usize) -> Said {
    let from = pharmakos_proto::json::grammar::quoted(from);
    let to = pharmakos_proto::json::grammar::quoted(to);
    match more {
        0 => pharmakos_proto::said!("the cable run from {} to {}", from, to),
        1 => pharmakos_proto::said!(
            "the cable run from {} to {} and one more cable run",
            from,
            to
        ),
        more => pharmakos_proto::said!(
            "the cable run from {} to {} and {} more cable runs",
            from,
            to,
            more
        ),
    }
}

/// A heat vent's display name, before its anchor: "Heat vent (120, 88)"
/// (docs/design/targeting.md, "Names").
pub const VENT_NAME: &str = "Heat vent";
/// A scrap seam's display name, before its anchor.
pub const SEAM_NAME: &str = "Scrap seam";
/// A vent pick with no coverage filter: "the nearest vent".
pub const PICK_NEAREST_VENT: &str = "the nearest vent";
/// A seam pick with no coverage filter.
pub const PICK_NEAREST_SEAM: &str = "the nearest seam";
/// A vent pick under UNCOVERED.
pub const PICK_NEAREST_UNCOVERED_VENT: &str = "the nearest vent you do not cover";
/// A seam pick under UNCOVERED.
pub const PICK_NEAREST_UNCOVERED_SEAM: &str = "the nearest seam you do not cover";
/// W0704's reason when no feature of the kind is live.
pub const WHY_NONE_LIVE: &str = "you know of none of that kind that is still open";
/// W0704's reason when every open one lies inside one of the seat's spheres.
pub const WHY_ALL_COVERED: &str = "every open one you know of is inside one of your spheres";
/// W0704's reason for a name whose feature is lost.
pub const WHY_LOST: &str = "you were told it is lost";
/// E0422's `{what}` for a column a `place_beacon` of this playbook puts a
/// beacon on, if its step runs: said as what would be, since the step may
/// fail or its handler never fire.
pub const BEACON_THIS_PLAYBOOK_PLACES: &str = "a beacon this playbook places would stand";
/// E0422's `{then}` for a Build target.
pub const TARGET_WAITS: &str = "this target waits, unbuilt, while the beacon stands";
/// E0422's `{then}` for a `place_beacon` site.
pub const SITE_FAILS: &str = "no beacon is placed here, and the step fails `illegal_site`";
/// E0413's `{what}` for a seam pick.
pub const SEAM_PICK: &str = "the `seam` pick";
/// E0413's `{what}` for `covered` under a deploy that covers a seam.
pub const COVERED_SEAM: &str = "`covered`, whose deploy covers a seam,";
/// I0003's `{value}` for an omitted `pillar_spacing`.
pub const NO_PILLARS: &str = "0, no pillars";
/// E0209's Fix for an enemy predicate with no freshness block.
pub const FIX_VISIBLE_NOW: &str = "Ask about what is visible now";
/// E0209's Fix for an unset kind beside a window.
pub const FIX_KNOWN_WITHIN: &str = "Ask about what was seen within the window";
/// The window, in whole seconds, that E0209's Fix writes for a `KNOWN_WITHIN`
/// with none: a literal token, so the Fix's title ([`FIX_ADD_WINDOW`]) and
/// the number its patch writes (`structure.rs`'s `FIX_WINDOW_MS`) are both
/// made from it and cannot say different windows (S3's `vfyq2`, fix pass 1,
/// item 13).
macro_rules! fix_window_seconds {
    () => {
        30
    };
}
pub(crate) use fix_window_seconds;

/// E0209's Fix for a `KNOWN_WITHIN` with no window (S3's `vfyq2`): the window
/// it writes, in the words plan-core's chip says a window in.
pub const FIX_ADD_WINDOW: &str = concat!(
    "Ask about what was seen in the last ",
    fix_window_seconds!(),
    " seconds"
);
/// E0210's Fix.
pub const FIX_DROP_WINDOW: &str = "Leave the window out";
/// `E0210`'s `{now}`: what `VISIBLE_NOW` asks of something seen.
pub const NOW_IN_SIGHT: &str = "\"visible now\"";
/// `E0210`'s `{now}`: what `VISIBLE_NOW` asks of a sound (`heard_near`).
pub const NOW_HEARD: &str = "\"heard just now\"";
/// `W0726`'s `{why}` where no row presses `KEY` at the Stake.
pub const NO_ROW_KEYS_IT: &str = "no row here presses KEY at it";
/// `W0726`'s `{what}` at a list of what to say.
pub const SAYS_NOTHING_AT_ONCE: &str =
    "nothing this row says AT_ONCE is sent: this Stake is not on the air";
/// `W0726`'s `{what}` at a `KEY` press.
pub const KEY_PRESS_FAILS: &str = "this KEY press fails: this Stake is not commissioned";
/// `W0726`'s `{why}` where a row presses `KEY` at a Stake off the roll.
pub const NOT_COMMISSIONED: &str =
    "no row here presses COMMISSION at it, which a KEY press needs first";
/// `W0726`'s `{why}` where one does, later than the `KEY`.
pub const COMMISSIONED_TOO_LATE: &str =
    "COMMISSION is pressed at it only after this, and a KEY press needs it first";
/// `W0726`'s `{why}` where one does, and the press will fail.
pub const NO_MAST_TO_KEY_IT: &str =
    "your seat has no Radio Mast and builds none here, so the KEY press fails";
/// `W0725`'s Fix.
pub const FIX_HEARD_AS_LONG_AS_KEPT: &str = "Ask as far back as a sound is kept";
/// [`FIX_VISIBLE_NOW`] for a sound (`heard_near`).
pub const FIX_HEARD_NOW: &str = "Ask about what was heard just now";
/// [`FIX_KNOWN_WITHIN`] for a sound.
pub const FIX_HEARD_WITHIN: &str = "Ask about what was heard within the window";
/// [`FIX_ADD_WINDOW`] for a sound.
pub const FIX_ADD_HEARD_WINDOW: &str = concat!(
    "Ask about what was heard in the last ",
    fix_window_seconds!(),
    " seconds"
);
/// W0706's Fix: swap the fixed site for the description it should have been.
pub const FIX_COVER_NEAREST_VENT: &str = "Cover the nearest vent you do not cover yet";
/// I0003's Fix: write the named default out.
pub const FIX_WRITE_DEFAULT: &str = "Write the default out";
/// E0111's Fix on a pick with no rank.
pub const FIX_RANK_NEAREST: &str = "Rank it by nearest";
/// E0111's Fix on a `covering` pick with no coverage filter.
pub const FIX_COVERAGE_UNCOVERED: &str = "Pick only what you do not cover yet";
/// E0411's Fix.
pub const FIX_DROP_COVERAGE: &str = "Leave the coverage out";
/// `E0519`'s `{why}` for an anchor that is not a `beacon_anchor` by `b_NN`.
pub(crate) const CABLE_ANCHOR_NOT_A_STAKE: &str =
    "a cable's `anchor` is a `beacon_anchor` naming one of your own Stakes by `b_NN`";

/// `E0519`'s `{why}` for an end that is not one of the seat's own Stakes by
/// `b_NN`.
pub(crate) const CABLE_END_NOT_OWN: &str = "a cable's ends are your own Stakes, named by `b_NN`";

/// `E0519`'s `{why}` for an end named by a description.
pub(crate) const CABLE_END_DESCRIBED: &str =
    "a cable's ends are Stakes named by `b_NN`, never by a description";

/// `E0519`'s `{why}` for two ends naming one Stake.
pub(crate) const CABLE_ONE_STAKE: &str = "a cable joins two different Stakes";

/// `E0519`'s `{why}` for a turned cable.
pub(crate) const CABLE_TURNED: &str = "a cable is not turned";

/// `E0509`'s Fix: a box only a `wall` target fills.
pub const FIX_DROP_WALL_BOX: &str = "Leave the box out";

/// `E0522`'s fix: the same reading on the machine's own sensor.
pub const FIX_READ_THE_TWIN: &str = "Read the same thing through this machine's sensor";

/// `E0531`'s Fix for a card that fires at an unconfirmed contact (M6's
/// `tamp1m`).
pub const FIX_HOLD_FIRE_ON_IT: &str = "Hold fire on it instead";

/// `E0531`'s Fix for a card that marks what the network marked.
pub const FIX_MARK_WHAT_ITS_SENSOR_FINDS: &str =
    "Mark a contact that did not answer this machine instead";

/// `E0532`'s Fix (M7's `sense1b2-marks`).
pub const FIX_MARK_THE_STRUCTURE: &str = "Mark it for the network instead";

/// `E0525`'s fix: the check the card's gun fits.
pub const FIX_THE_CHECK_ITS_GUN_FITS: &str = "Hold the shot to the check its gun fits";

/// `E0527`'s Fix: leave the beacon's kin tag off (M5's `study1k`).
pub const FIX_LEAVE_THE_KIN_TAG_OFF: &str = "Leave the kin tag off";

/// `E0529`'s `why` at one of the seat's own beacons (M6's `tamp0`).
pub const TAMPER_AT_YOUR_OWN: &str = "this one is the seat's own";

/// `E0529`'s `why` at a selector, which ranks the seat's own beacons.
pub const TAMPER_AT_A_SELECTOR: &str = "a description picks one of the seat's own";

/// `E0534`'s Fix (M8's `voice2a`).
pub const FIX_DROP_THE_ENTRY: &str = "Leave the second one out";

/// `E0533`'s `why` at a key press (M8's `voice2a`).
pub const PAGE_OF_NO_LENGTH: &str = "a fresh page has one of the lengths the rules list";

/// `E0533`'s `why` at any other press.
pub const PAGE_BESIDE_NO_KEY: &str = "only a `KEY` press issues a page";

/// `E0533`'s Fix at any other press.
pub const FIX_DROP_THE_PAGE: &str = "Leave the page out";

/// `E0530`'s Fix: leave the machine out, for the whole Stake.
pub const FIX_DROP_THE_MACHINE: &str = "Strip the whole Stake";

/// `E0525`'s and `E0526`'s Fix: leave the check out, for the raw shot.
pub const FIX_DROP_THE_CHECK: &str = "Fire without a check";

/// `E0526`'s Fix for target choice: leave the chooser out, for the nearest.
pub const FIX_DROP_THE_CHOOSER: &str = "Take the nearest contact";

/// `E0526`'s Fix for arming: the unanswered reading in the arming card's
/// place.
pub const FIX_THE_RAW_READING: &str = "Read an unanswered contact instead";

/// `E0525`'s reason for a gun whose shell bursts.
pub const CHECK_FITS_A_SHELL: &str = "its shell bursts, so its check is clear blast";

/// `E0525`'s reason for a gun whose shot does not burst.
pub const CHECK_FITS_A_SHOT: &str = "its shot does not burst, so its check is clear line";

/// An alg's name, as `E0526` says it (M5, `study.md` section 3.1): the
/// Ledger's grant, by the words the licence list and the feed use.
#[must_use]
pub const fn alg_name(alg: pharmakos_sim::rote::Alg) -> &'static str {
    match alg {
        pharmakos_sim::rote::Alg::Arming => "arming",
        pharmakos_sim::rote::Alg::ClearLine => "clear line",
        pharmakos_sim::rote::Alg::ClearBlast => "clear blast",
        pharmakos_sim::rote::Alg::TargetChoice => "target choice",
    }
}
/// E0601's Fix: accept the shortfall, so the beacons past the supply stay
/// dormant.
pub const FIX_ALLOW_DORMANT: &str = "Allow dormant beacons";

// S2's Defend and Attack (task `vfy2`).

/// E0414's `{side}` for one of the seat's own beacons.
pub const SIDE_OWN: &str = "one of your own beacons";
/// E0414's `{side}` for an enemy beacon.
pub const SIDE_ENEMY: &str = "an enemy beacon";
/// E0414's and E0415's `{role}` for a protect-list entry.
pub const ROLE_PROTECT: &str = "a Defend beacon's protect list";
/// E0414's and E0415's `{role}` for an Attack target.
pub const ROLE_ATTACK_TARGET: &str = "an Attack target";
/// E0414's `{wanted}` under a protect list.
pub const WANTED_OWN: &str = "your own beacons";
/// E0414's `{wanted}` under an Attack target.
pub const WANTED_ENEMY: &str = "enemy beacons";
/// E0415's `{found}` and `{wanted}`: the seat's own beacons (`OWN`, or a side
/// left unset, which reads as `OWN`).
pub const RANKS_OWN: &str = "your own beacons (`side: OWN`, or no side)";
/// E0415's `{found}` and `{wanted}`: the beacons the seat knows of an enemy.
pub const RANKS_ENEMY: &str = "known enemy beacons (`side: ENEMY_KNOWN`)";
/// E0415's `{found}` for `safest`, which ranks only the seat's own.
pub const RANKS_SAFEST: &str = "your own beacons by safety (`safest`)";
/// E0510's `{range}` for a percentage that cannot be 0.
pub const RANGE_ONE_TO_HUNDRED: &str = "from 1 to 100";
/// E0510's `{range}` for a count of at least one.
pub const RANGE_ONE_OR_MORE: &str = "1 or more";
/// E0417's `{found}` when the anchor is a voxel outside the box.
pub const ANCHOR_OUTSIDE_BOX: &str = "this anchor is a voxel outside the box";
/// E0417's `{found}` when the anchor is not a voxel at all.
pub const ANCHOR_NOT_A_VOXEL: &str = "this anchor is not a voxel";
/// E0416's `{what}` for a wall box's corner.
pub const WALL_BOX_COLUMN: &str = "the wall box's";
/// E0416's `{what}` for a Build target's anchor.
pub const ANCHOR_COLUMN: &str = "the anchor's";
/// W0708's `{what}`: no enemy commander has been sighted.
pub const NO_COMMANDER_SIGHTED: &str = "the seat has no sighting of an enemy commander";
/// E0421's `{role}` for a place's `beacon_anchor` (a move, a placement,
/// the fallback's hold and patrol).
pub const ROLE_BEACON_ANCHOR: &str = "a `beacon_anchor`";
/// E0421's `{role}` for the fallback's `shadow`.
pub const ROLE_SHADOW: &str = "the fallback's `shadow`";
/// E0421's `{role}` for an own-beacon predicate's `beacon`.
pub const ROLE_PREDICATE: &str = "a beacon predicate's `beacon`";
/// E0421's `{role}` for an enemy predicate's `near`.
pub const ROLE_NEAR: &str = "an enemy predicate's `near`";
/// E0419's `{why}` for the playbook's own seat.
pub const SEAT_IS_OWN: &str = "which is this playbook's own seat";
/// E0419's `{why}` for a seat past any match's.
pub const SEAT_PAST_ANY_MATCH: &str = "which is past any seat a match holds";

/// E0418's `{what}` for a named seat whose commander the view holds no
/// sighting of.
#[must_use]
pub fn commander_never_sighted(seat: u32) -> Said {
    pharmakos_proto::said!("the seat has no sighting of seat {}'s commander", seat)
}

/// E0418's `{what}` subject for a named seat's commander.
#[must_use]
pub fn seats_commander(seat: u32) -> Said {
    pharmakos_proto::said!("seat {}'s commander", seat)
}
/// W0502's `{name}` for a repeated `my_commander`.
pub const MY_COMMANDER: &str = "my_commander";
/// E0101's `{what}` for a launch with no condition.
pub const A_LAUNCH_CONDITION: &str = "a launch condition (`force_size` or `segment_ms`)";
/// E0511's Fix.
pub const FIX_DROP_ROTATION: &str = "Leave the rotation out";
/// E0515's `{place}` beside a non-empty list of its own.
pub const CLEAR_BESIDE_A_LIST: &str =
    "beside entries of the same list: the row would both replace the list and empty it";
/// E0515's `{place}` in a new beacon's or a switched mandate's settings.
pub const CLEAR_FROM_NOTHING: &str = "where the settings start from nothing (a new beacon's or a \
                                      switched mandate's), which hold no list to empty";
/// E0515's Fix.
pub const FIX_DROP_CLEAR: &str = "Leave the clear out";

/// E0418's `{what}` for a beacon the view holds no sighting of.
#[must_use]
pub fn never_sighted(beacon_id: &str) -> Said {
    pharmakos_proto::said!(
        "the seat has no sighting of `{}`",
        pharmakos_proto::json::grammar::quoted(beacon_id)
    )
}

/// The two ages of a look the seat holds (`docs/design/sensing.md`, section 7),
/// in game milliseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ages {
    /// Since it was taken, which is the age every check compares.
    pub seen_ms: u32,
    /// Since the seat was told of it, where that is later than it was taken.
    pub told_ms: Option<u32>,
}

/// E0418's, W0708's and W0720's `{what}` for a sighting older than the window:
/// how long ago it was seen, and how long ago the seat was told where the two
/// differ.
#[must_use]
pub fn sighted_ago(what: impl Into<Said>, ages: Ages) -> Said {
    let seen = pharmakos_proto::said!("{} was last seen {} ms ago", what.into(), ages.seen_ms);
    match ages.told_ms {
        Some(told) => pharmakos_proto::said!("{} (your seat was told {} ms ago)", seen, told),
        None => seen,
    }
}

/// W0720's `{what}` for a named beacon whose sighting is older than the
/// window: its id quoted.
#[must_use]
pub fn id_sighted_ago(id: &str, ages: Ages) -> Said {
    sighted_ago(
        pharmakos_proto::said!("`{}`", pharmakos_proto::json::grammar::quoted(id)),
        ages,
    )
}

/// W0721's `{stake}` for the Stake a `place_beacon` puts up.
pub const THE_STAKE_PLACED: &str = "the Stake this step places";

/// W0721's `{stake}` for a Stake a visit names, and W0724's `{target}` for one
/// an Attack target names: its handle, quoted.
#[must_use]
pub fn stake_named(id: &str) -> Said {
    pharmakos_proto::said!("`{}`", pharmakos_proto::json::grammar::quoted(id))
}

/// W0721's `{target}` for the nearest known enemy beacon.
pub const THE_NEAREST_ENEMY_BEACON: &str = "the nearest enemy beacon";

/// W0721's `{target}` for an enemy commander with no seat named.
pub const THE_NEAREST_ENEMY_COMMANDER: &str = "the nearest enemy commander";

/// W0721's `{known}` for an enemy beacon: any look of one sends the raid,
/// however old (decisions-log item 355 (1)).
pub const KNOWS_A_BEACON: &str = "know of one";

/// W0721's `{known}` for an enemy commander, which moves: a raid on one waits
/// for a look inside the reach window (item 356 (2)).
pub const KNOWS_A_COMMANDER_SEEN_RECENTLY: &str = "know of one seen recently";

/// W0724's `{target}` for the nearest known enemy beacon. It names none,
/// since which one is nearest is the sim's.
pub const ANY_ENEMY_BEACON: &str = "any enemy beacon";

/// W0724's `{target}` for an enemy commander with no seat named, which the sim
/// chooses from the looks inside the reach window. It names none, as
/// [`ANY_ENEMY_BEACON`] does.
pub const ANY_ENEMY_COMMANDER_SEEN_RECENTLY: &str = "any enemy commander seen recently";

/// W0709's `{what}`: no enemy beacon has been sighted.
pub const NO_BEACON_SIGHTED: &str = "the seat has no sighting of an enemy beacon";

/// W0720's subject for the most recently seen enemy beacon, whose sighting is
/// older than the window.
#[must_use]
pub fn freshest_enemy_beacon(id: &str) -> Said {
    pharmakos_proto::said!(
        "the most recently seen enemy beacon, `{}`,",
        pharmakos_proto::json::grammar::quoted(id)
    )
}

/// E0507's `{licence}` for `gp.v1.Licence.RESONANCE_SPIRE`.
pub const LICENCE_RESONANCE_SPIRE: &str = "Resonance Spire";
/// E0507's `{licence}` for `gp.v1.Licence.SENSOR_SPIRE`.
pub const LICENCE_SENSOR_SPIRE: &str = "Sensor Spire";
/// E0507's `{licence}` for `gp.v1.Licence.RADIO_MAST`.
pub const LICENCE_RADIO_MAST: &str = "Radio Mast";
/// E0513's `{why}` for a second Spire queued at one beacon in one list.
pub const SPIRE_QUEUED_EARLIER: &str = "already has a Resonance Spire queued earlier in this list";
/// E0513's `{why}` for a beacon where the frozen snapshot holds a Spire.
pub const SPIRE_STANDS: &str = "already has a Resonance Spire standing";
/// The enemy commander, as W0708's `{what}` names it.
pub const THE_ENEMY_COMMANDER: &str = "the enemy commander";

/// The row for one code, or `None` if the table does not have it.
#[must_use]
pub fn text(code: &str) -> Option<&'static Text> {
    VERIFIER_STRINGS.iter().find(|row| row.code == code)
}

/// A template with every `{name}` replaced by its argument.
///
/// A placeholder with no argument is left exactly as written rather than
/// blanked: a message that reads `{found}` is a bug report, and a message with a
/// silent hole in it is not.
#[must_use]
pub fn fill<V: AsRef<str>>(template: &str, args: &[(&str, V)]) -> String {
    // Room for every argument, so a message is one allocation.
    let room = args.iter().fold(template.len(), |total, (_, value)| {
        total.saturating_add(value.as_ref().len())
    });
    let mut out = String::with_capacity(room);
    let mut rest = template;
    // Split at the braces themselves rather than slicing by index, so there is
    // no slice that could fall outside the text and nothing to fall back on.
    while let Some((head, tail)) = rest.split_once('{') {
        out.push_str(head);
        let Some((name, after)) = tail.split_once('}') else {
            out.push('{');
            out.push_str(tail);
            return out;
        };
        if let Some((_, value)) = args.iter().find(|(key, _)| *key == name) {
            out.push_str(value.as_ref());
        } else {
            out.push('{');
            out.push_str(name);
            out.push('}');
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

// --- The words of the holdfast codes' arguments ----------------------------

/// `E0521`'s and `E0523`'s `why`, where the Ledger has entered the Stake
/// and no row of the playbook vouches there.
pub const NO_VOUCH_ROW: &str = "no row of this playbook vouches for it";

/// `E0521`'s and `E0523`'s `why`, where the Ledger has not entered the
/// Stake, so no vouch can hold there this round.
pub const NO_VOUCH_CAN_HOLD: &str =
    "no vouch can hold there this round, since the Ledger has not entered it";

/// `W0508`'s `spire`, where the ward stands in its guarantor's holding only
/// by the ground the guarantor's Resonance Spire grows (M4's `sur2`).
pub const WARD_BY_SPIRE: &str = ", and on the Resonance Spire that grows its holding to reach it";

/// `W0508`'s `lost` with no Spire named: the guarantor.
pub const WARD_LOST_IT: &str = "it";

/// `W0508`'s `lost` with its Spire named: the guarantor or the Spire.
pub const WARD_LOST_EITHER: &str = "either";

#[cfg(test)]
mod tests {
    use super::{VERIFIER_STRINGS, fill, text};

    #[test]
    fn a_template_is_filled_by_name() {
        assert_eq!(
            fill(
                "`max_fires` is {found}; the limit is {max}.",
                &[("found", "9".to_owned()), ("max", "8".to_owned()),]
            ),
            "`max_fires` is 9; the limit is 8."
        );
    }

    #[test]
    fn an_unsupplied_placeholder_is_left_visible() {
        let none: &[(&str, String)] = &[];
        assert_eq!(fill("a {missing} b", none), "a {missing} b");
    }

    #[test]
    fn every_row_is_reachable_and_no_code_appears_twice() {
        for row in VERIFIER_STRINGS {
            assert!(text(row.code).is_some(), "{} is unreachable", row.code);
            let count = VERIFIER_STRINGS
                .iter()
                .filter(|other| other.code == row.code)
                .count();
            assert_eq!(count, 1, "{} appears {count} times", row.code);
        }
    }

    /// Two beginner sentences are templated, and every other reads the same
    /// every time. `I0007`'s (S3's `vcap`): the client shows the beginner
    /// sentence, and "some findings are not shown" without which and how many
    /// would send the player looking for them. `E0003`'s (S4's defeat rule): a
    /// word held for later and a word whose rule is gone are different things
    /// to tell a player, and the row says which.
    #[test]
    fn only_two_beginner_sentences_are_templated() {
        for row in VERIFIER_STRINGS {
            assert!(
                matches!(row.code, "I0007" | "E0003") || !row.beginner.contains('{'),
                "{}'s beginner sentence is templated",
                row.code
            );
        }
    }
}
