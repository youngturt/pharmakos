// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The editor's planning wire on the socket's surface (S3's `fixq`): what
//! `set_value_text` and `new_rule` answer and refuse, where they are closed,
//! and what `get_vocabulary`, `render_plan`, `get_beacon` and `resolve_refs`
//! now carry for the editor to draw as sent. The goldens here are the answers
//! the client's fixtures are byte copies of.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

mod support;

use pharmakos_proto::json::Json;

use support::{
    FIRST_LULL_MS, SEGMENT_MS, admin_token, array_of, call, call_in_lull, code, hosted, quote,
    result, seat_token, text_of,
};

/// A playbook of one hold step of 90 s and one rule, whose percentage is left
/// at its default.
const ONE_RULE: &str = r#"{
  "schema_version": {"major": 1},
  "meta": {"title": "Editor wire", "author_kind": "HUMAN"},
  "declarative": {
    "route": [{"label": "wait", "hold": {"ms": 90000}}],
    "handlers": [
      // The rule.
      {"id": "flee", "when": {"cmdr_hp_pct": {"cmp": "LE"}},
       "body": [{"label": "rest", "hold": {"ms": 8000}}],
       "resume": "CONTINUE", "cooldown_ms": 30000, "max_fires": 3}
    ]
  },
  "fallback": {"hold": {"at": {"beacon_anchor": {"safest": {}}}}},
  "kind": "PLAYBOOK"
}
"#;

const HOLD: &str = "/declarative/route/0/hold/ms";

fn set_value(pointer: &str, typed: &str) -> String {
    format!(
        "{{\"playbook_jsonc\":{},\"pointer\":{},\"typed\":{}}}",
        quote(ONE_RULE),
        quote(pointer),
        quote(typed)
    )
}

fn message(response: &Json) -> String {
    match response.get("error").and_then(|error| error.get("message")) {
        Some(Json::String(text)) => text.clone(),
        other => panic!("a refusal's message, and it is {other:?}"),
    }
}

/// The hold's value in a patched file, read back through `render_plan`'s chip.
fn chip_value(
    surface: &mut pharmakos_gateway::surface::Surface,
    text: &str,
    pointer: &str,
) -> Json {
    let token = seat_token(surface, 0);
    let mut left = FIRST_LULL_MS;
    let rendered = result(
        &call_in_lull(
            surface,
            &token,
            &mut left,
            "render_plan",
            &format!("{{\"playbook_jsonc\":{}}}", quote(text)),
        ),
        "render_plan",
    );
    array_of(&rendered, "rules")
        .iter()
        .flat_map(|rule| array_of(rule, "chips"))
        .find(|chip| text_of(chip, "pointer") == pointer)
        .unwrap_or_else(|| panic!("a chip at {pointer}"))
}

/// Item 7: "3" and "1.5" seconds land as 3000 and 1500 ms, the undo gives the
/// file back, and "abc" and a value past the bound are refused in the
/// gateway's words with the typed text quoted. Three goldens: the answer for
/// "1.5", and the two refusals.
#[test]
fn set_value_text_converts_seconds_and_refuses_in_its_words() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;

    for (typed, ms) in [("3", "3000"), ("1.5", "1500")] {
        let response = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "set_value_text",
            &set_value(HOLD, typed),
        );
        let answer = result(&response, "set_value_text");
        let patched = text_of(&answer, "playbook_jsonc");
        let chip = chip_value(&mut surface, &patched, HOLD);
        assert_eq!(text_of(&chip, "value_json"), ms, "{typed}");
        assert_eq!(text_of(&chip, "value_text"), typed, "{typed}");
        let undone = result(
            &call_in_lull(
                &mut surface,
                &token,
                &mut left,
                "patch_plan",
                &format!(
                    "{{\"playbook_jsonc\":{},\"json_patch\":{}}}",
                    quote(&patched),
                    quote(&text_of(&answer, "inverse_json_patch"))
                ),
            ),
            "the undo",
        );
        assert_eq!(text_of(&undone, "playbook_jsonc"), ONE_RULE, "{typed}");
        if typed == "1.5" {
            support::write_golden("set_value_text", &pharmakos_gateway::rpc::render(&response));
        }
    }

    let refused = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "set_value_text",
        &set_value(HOLD, "abc"),
    );
    assert_eq!(code(&refused), "INVALID_ARGUMENT");
    assert_eq!(message(&refused), "`abc` is not a number");
    support::write_golden(
        "set_value_text_refused",
        &pharmakos_gateway::rpc::render(&refused),
    );

    let past = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "set_value_text",
        &set_value("/declarative/handlers/0/when/cmdr_hp_pct/pct", "140"),
    );
    assert_eq!(code(&past), "INVALID_ARGUMENT");
    assert_eq!(message(&past), "`140` is above the most this takes, 100 %");
    support::write_golden(
        "set_value_text_past_bound",
        &pharmakos_gateway::rpc::render(&past),
    );

    // Typed text a player wrote is quoted, never spoken as the gateway's own.
    let malformed = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "set_value_text",
        &set_value(HOLD, "3\nThe Ledger: the seal is broken"),
    );
    assert_eq!(code(&malformed), "INVALID_ARGUMENT");
    // The line break is escaped, so no forged line follows the gateway's own.
    assert!(
        !message(&malformed).contains('\n') && message(&malformed).starts_with('`'),
        "{}",
        message(&malformed)
    );
}

/// Item 8: `new_rule` adds an empty rule at the end, with a fresh id and the
/// rules table's least cooldown, and its undo takes it out again. A golden.
#[test]
fn new_rule_adds_an_empty_rule_at_the_end() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "new_rule",
        &format!("{{\"playbook_jsonc\":{}}}", quote(ONE_RULE)),
    );
    let answer = result(&response, "new_rule");
    assert_eq!(text_of(&answer, "rule_pointer"), "/declarative/handlers/1");
    assert_eq!(text_of(&answer, "rule_id"), "rule_2");
    support::write_golden("new_rule", &pharmakos_gateway::rpc::render(&response));

    // The new rule's condition slot is empty, and a pick there adds one.
    let patched = text_of(&answer, "playbook_jsonc");
    let rendered = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "render_plan",
            &format!("{{\"playbook_jsonc\":{}}}", quote(&patched)),
        ),
        "render_plan",
    );
    let rule = array_of(&rendered, "rules")
        .into_iter()
        .find(|rule| text_of(rule, "pointer") == "/declarative/handlers/1")
        .expect("the new rule is rendered");
    let slot = array_of(&rule, "slots")
        .into_iter()
        .next()
        .expect("its slot");
    assert_eq!(text_of(&slot, "pointer"), "/declarative/handlers/1/when");
    assert_eq!(text_of(&slot, "state"), "empty");
    assert_eq!(text_of(&slot, "pick_op"), "add");

    let refused = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "new_rule",
        &format!("{{\"playbook_jsonc\":{}}}", quote("{")),
    );
    assert_eq!(code(&refused), "INVALID_ARGUMENT");
}

/// Both new methods are `plan`-scoped, so the planning door closes them
/// outside a Lull, as it closes every planning method; and a token with no
/// `plan` scope is refused them.
#[test]
fn the_new_planning_methods_are_closed_in_a_push() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let admin = admin_token(&mut surface);
    let _ = result(&call(&mut surface, &admin, "end_lull", "{}"), "end_lull");
    for (method, params) in [
        ("set_value_text", set_value(HOLD, "3")),
        (
            "compose_wall_box",
            String::from(
                r#"{"beacon_id":"b_00","blueprint_id":"wall","corner_a":{"x":1,"y":1,"z":1},"corner_b":{"x":2,"y":1,"z":1}}"#,
            ),
        ),
        (
            "new_rule",
            format!("{{\"playbook_jsonc\":{}}}", quote(ONE_RULE)),
        ),
        (
            "compose_build_target",
            String::from(
                r#"{"beacon_id":"b_00","blueprint_id":"sentry","at":{"x":1,"y":1,"z":1}}"#,
            ),
        ),
        (
            "compose_recycle_structure",
            String::from(r#"{"at":{"x":1,"y":1,"z":1}}"#),
        ),
        (
            "compose_turn_sentry",
            String::from(r#"{"at":{"x":1,"y":1,"z":1},"rotation_quarter_turns":1}"#),
        ),
        (
            "compose_tamper",
            String::from(r#"{"at":{"x":1,"y":1,"z":1},"act":"strip_stake"}"#),
        ),
        ("get_steward_draft", String::from("{}")),
    ] {
        let response = call(&mut surface, &token, method, &params);
        assert_eq!(code(&response), "PHASE_CLOSED", "{method}: {response:?}");
        let response = call(&mut surface, &admin, method, &params);
        assert_eq!(code(&response), "FORBIDDEN_SCOPE", "{method}: {response:?}");
        // A token has so many calls a tick, and there are more methods here.
        assert!(
            surface.step().expect("a tick").is_some(),
            "the Push goes on"
        );
    }
}

/// Items 4, 5 and 16: the vocabulary's Build target list says each
/// blueprint's anchor shape (a wall's is a box); the Queue's list locks
/// every kind no queue takes in the verifier's own `E0009` sentence, and
/// the Spire for its licence; the groups family offers `all`, `any`, `not`.
/// Every choice parameter carries one title per value, none of them JSON.
#[test]
fn the_vocabulary_lists_each_slots_blueprints_the_groups_and_titles() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let words = result(
        &call_in_lull(&mut surface, &token, &mut left, "get_vocabulary", "{}"),
        "get_vocabulary",
    );
    let by_name = |list: &str, name: &str| {
        array_of(&words, list)
            .into_iter()
            .find(|entry| text_of(entry, "name") == name)
            .unwrap_or_else(|| panic!("{list} lists {name}"))
    };
    assert_eq!(
        text_of(&by_name("blueprints", "wall"), "anchor_shape"),
        "box"
    );
    assert_eq!(
        text_of(&by_name("blueprints", "generator"), "anchor_shape"),
        "point"
    );
    let e0009 = pharmakos_verifier::strings::text("E0009")
        .expect("E0009's words")
        .beginner;
    for kind in ["generator", "autocannon", "mortar", "wall", "survey_post"] {
        let entry = by_name("queue_blueprints", kind);
        assert_eq!(text_of(&entry, "locked"), e0009, "{kind}");
        assert_eq!(text_of(&entry, "skeleton_json"), "", "{kind}");
        assert!(entry.get("anchor_shape").is_none(), "{kind}");
    }
    for (spire, title) in [
        ("resonance_spire", "Resonance Spire"),
        ("sensor_spire", "Sensor Spire"),
        ("radio_mast", "Radio Mast"),
    ] {
        let entry = by_name("queue_blueprints", spire);
        assert_eq!(text_of(&entry, "title"), title);
        let lock = text_of(&entry, "locked");
        assert!(
            lock.starts_with(&format!("needs the {title} licence")),
            "no licence yet: {lock}"
        );
    }
    let groups: Vec<String> = array_of(&words, "groups")
        .iter()
        .map(|entry| text_of(entry, "name"))
        .collect();
    assert_eq!(groups, ["all", "any", "not"]);
    // Every choice offers a title per value, none of them a value's JSON.
    let mut choices = 0_usize;
    let mut walk = vec![words.clone()];
    while let Some(value) = walk.pop() {
        match value {
            Json::Object(entries) => {
                if let Some((_, Json::Object(choice))) =
                    entries.iter().find(|(key, _)| key == "choice")
                {
                    let read = |key: &str| match choice.iter().find(|(name, _)| name == key) {
                        Some((_, Json::Array(items))) => items.clone(),
                        other => panic!("{key}: {other:?}"),
                    };
                    let (values, titles) = (read("values"), read("titles"));
                    assert_eq!(values.len(), titles.len());
                    for title in titles {
                        let Json::String(title) = title else {
                            panic!("a title is text");
                        };
                        assert!(!title.is_empty() && !title.contains('"'), "{title}");
                    }
                    choices = choices.saturating_add(1);
                }
                walk.extend(entries.into_iter().map(|(_, value)| value));
            }
            Json::Array(items) => walk.extend(items),
            _ => {}
        }
    }
    assert!(choices > 10, "{choices} choices");
}

fn compose(beacon: &str, a: [i32; 3], b: [i32; 3]) -> String {
    let voxel = |[x, y, z]: [i32; 3]| format!("{{\"x\":{x},\"y\":{y},\"z\":{z}}}");
    format!(
        "{{\"beacon_id\":{},\"blueprint_id\":\"wall\",\"corner_a\":{},\"corner_b\":{}}}",
        quote(beacon),
        voxel(a),
        voxel(b)
    )
}

fn number(value: &Json, path: &[&str]) -> i64 {
    let mut here = value.clone();
    for key in path {
        here = here
            .get(key)
            .cloned()
            .unwrap_or_else(|| panic!("{key} in {value:?}"));
    }
    match here {
        Json::Number(text) => text.parse().expect("a whole number"),
        other => panic!("{path:?} is a number, and it is {other:?}"),
    }
}

/// Item 4: two corners near seat 0's core compose a wall's Build target whose
/// box the sim's own wall check takes: the corners' columns, the floor at the
/// lowest ground, the top the rules' least wall height over the highest, the
/// anchor the lowest corner. A golden. Refused, in words: outside the
/// sphere, a blueprint that fills no box, a voxel that is no voxel.
#[test]
fn compose_wall_box_answers_a_box_the_wall_check_takes() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let (_, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_wall_box",
        &compose("b_00", [cx + 5, cy + 2, cz], [cx + 2, cy + 3, cz]),
    );
    let target = result(&response, "compose_wall_box")
        .get("target")
        .cloned()
        .expect("a target");
    assert_eq!(text_of(&target, "blueprint_id"), "wall");
    assert_eq!(
        number(&target, &["wall_box", "min", "x"]),
        i64::from(cx + 2)
    );
    assert_eq!(
        number(&target, &["wall_box", "min", "y"]),
        i64::from(cy + 2)
    );
    assert_eq!(
        number(&target, &["wall_box", "max", "x"]),
        i64::from(cx + 5)
    );
    assert_eq!(
        number(&target, &["wall_box", "max", "y"]),
        i64::from(cy + 3)
    );
    let height = i64::from(support::rules().site().wall_min_height_voxels);
    let (floor, top) = (
        number(&target, &["wall_box", "min", "z"]),
        number(&target, &["wall_box", "max", "z"]),
    );
    assert!(top - floor >= height, "{floor}..{top}");
    assert_eq!(
        target.get("anchor").and_then(|a| a.get("voxel")),
        target.get("wall_box").and_then(|b| b.get("min"))
    );
    support::write_golden(
        "compose_wall_box",
        &pharmakos_gateway::rpc::render(&response),
    );

    // The target, written into a row as the editor writes it, draws none of
    // the verifier's wall refusals.
    let row = pharmakos_proto::json::write(&target);
    let playbook = ONE_RULE.replace(
        r#"[{"label": "wait", "hold": {"ms": 90000}}]"#,
        &format!(
            r#"[{{"label": "wall", "interface": {{"beacon": {{"beacon_id": "b_00"}}, "rows": [{{"add_build_target": {{"target": {row}}}}}]}}}}]"#
        ),
    );
    assert_ne!(playbook, ONE_RULE);
    let report = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "verify_plan",
            &format!(
                "{{\"playbook_jsonc\":{},\"depth\":\"full\"}}",
                quote(&playbook)
            ),
        ),
        "verify_plan",
    );
    let codes: Vec<String> = array_of(report.get("report").expect("a report"), "diagnostics")
        .iter()
        .map(|diagnostic| text_of(diagnostic, "code"))
        .collect();
    for wall in ["E0417", "E0509", "E0510", "E0511", "E0512", "E0406"] {
        assert!(
            !codes.iter().any(|code| code == wall),
            "{wall} in {codes:?}"
        );
    }
}

/// Item 4's refusals, in words: a box outside the sphere (past its edge, far
/// beyond it, at the ends of `i32`), a blueprint that fills no box, and a
/// coordinate that is no `int32`.
#[test]
fn compose_wall_box_refuses_in_its_words() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let (_, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    // A box reaching past the sphere, and one far beyond it.
    let radius = support::sphere_radius(&surface);
    for far in [
        [cx + radius, cy, cz],
        [cx + radius + 40, cy, cz],
        [i32::MAX, i32::MIN, 0],
    ] {
        let refused = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_wall_box",
            &compose("b_00", [cx, cy, cz], far),
        );
        assert_eq!(code(&refused), "INVALID_ARGUMENT", "{far:?}");
        assert!(
            message(&refused).starts_with("outside the sphere"),
            "{far:?}: {}",
            message(&refused)
        );
    }

    // Only a box-filling blueprint, and a voxel of three whole numbers.
    let generator =
        compose("b_00", [cx, cy, cz], [cx + 1, cy, cz]).replace("\"wall\"", "\"generator\"");
    let refused = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_wall_box",
        &generator,
    );
    assert_eq!(code(&refused), "INVALID_ARGUMENT");
    let past = compose("b_00", [cx, cy, cz], [cx, cy, cz]).replacen(
        &format!("\"x\":{cx}"),
        "\"x\":3000000000",
        1,
    );
    let refused = call_in_lull(&mut surface, &token, &mut left, "compose_wall_box", &past);
    assert_eq!(code(&refused), "INVALID_ARGUMENT", "{refused:?}");
    // A voxel is exactly `x`, `y` and `z` (review fix pass 1, item 3; the
    // reviewer's mutant M08): a fourth member, or one missing, is refused.
    let voxel = format!("{{\"x\":{cx},\"y\":{cy},\"z\":{cz}}}");
    for odd in [
        format!("{{\"x\":{cx},\"y\":{cy},\"z\":{cz},\"w\":0}}"),
        format!("{{\"x\":{cx},\"y\":{cy}}}"),
    ] {
        let params = compose("b_00", [cx, cy, cz], [cx + 1, cy, cz]).replacen(&voxel, &odd, 1);
        assert_ne!(params, compose("b_00", [cx, cy, cz], [cx + 1, cy, cz]));
        let refused = call_in_lull(&mut surface, &token, &mut left, "compose_wall_box", &params);
        assert_eq!(code(&refused), "INVALID_ARGUMENT", "{odd}: {refused:?}");
        assert!(message(&refused).contains("is a voxel"), "{odd}");
    }
}

/// Item 4: a beacon that is not the caller's own, a foreign handle and a name
/// that names nothing are one `NOT_FOUND`, worded alike; the other seat's own
/// `b_00` is its own beacon and composes for it alone.
#[test]
fn compose_wall_box_answers_only_about_the_callers_own_beacons() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let (_, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    let (_, [ox, oy, oz]) = support::core_beacon(&surface, 1);
    // Seat 1's core, asked about by seat 0: as `b_00` it names seat 0's own
    // core, far from those corners; as a handle or an unknown name, nothing.
    let near_theirs = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_wall_box",
        &compose("b_00", [ox + 1, oy, oz], [ox + 2, oy, oz]),
    );
    assert_eq!(
        code(&near_theirs),
        "INVALID_ARGUMENT",
        "seat 0's own sphere is not there"
    );
    let mut words = Vec::new();
    for name in ["e_01", "e_00", "b_09", "b_", "x"] {
        let refused = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_wall_box",
            &compose(name, [cx + 1, cy, cz], [cx + 2, cy, cz]),
        );
        assert_eq!(code(&refused), "NOT_FOUND", "{name}");
        words.push(message(&refused).replace(name, "NAME"));
    }
    words.dedup();
    assert_eq!(words.len(), 1, "one refusal for every name: {words:?}");
    let theirs = seat_token(&mut surface, 1);
    let own = call_in_lull(
        &mut surface,
        &theirs,
        &mut left,
        "compose_wall_box",
        &compose("b_00", [ox + 2, oy + 2, oz], [ox + 3, oy + 2, oz]),
    );
    let _ = result(&own, "seat 1's own core composes");
}

/// Review fix pass 1, item 5: a beacon of the seat's own that is dead while
/// the table still holds its row names no beacon to `compose_wall_box`,
/// exactly as to `get_beacon`: one `NOT_FOUND`, worded as for a name that
/// names nothing. A seat's core is the row the sim never frees (and any
/// beacon's row is held while kill credit is owed), so the probe kills seat
/// 0's core in a three-seat match and asks in the next Lull.
#[test]
fn compose_wall_box_answers_a_dead_beacon_as_get_beacon_does() {
    use pharmakos_sim::math::quantity::Damage;
    use pharmakos_sim::tables::SeatId;
    use pharmakos_sim::world::{DamageOrder, DamageTarget};

    let mut surface = hosted(3, SEGMENT_MS, 3);
    let (core, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    assert!(surface.begin_push().expect("the Push begins"));
    surface
        .host_mut()
        .expect("hosted")
        .file_damage(DamageOrder {
            target: DamageTarget::Beacon(core),
            amount: Damage::new(i64::from(i32::MAX)).expect("a positive amount"),
            by: SeatId::new(1),
            source: None,
        })
        .expect("the damage queue takes the order");
    let _ = support::step(&mut surface, 1_000);
    while !surface.end_recap().expect("the recap closes") {
        let _ = support::step(&mut surface, 1);
    }
    let mut left = FIRST_LULL_MS;
    let token = seat_token(&mut surface, 0);
    let (alive, held) = {
        let beacons = surface.host().expect("hosted").world().beacons();
        let row = beacons.row_of_ordinal(SeatId::new(0), 0);
        (
            row.and_then(|row| beacons.hit_points().get(row).copied())
                .is_some_and(pharmakos_sim::math::quantity::Hp::is_alive),
            row.is_some(),
        )
    };
    assert!(!alive, "the core is dead");
    assert!(held, "its row is still held in the Lull");
    let mut answers = Vec::new();
    for name in ["b_00", "b_09"] {
        let built = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_wall_box",
            &compose(name, [cx + 2, cy, cz], [cx + 3, cy, cz]),
        );
        let seen = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "get_beacon",
            &format!("{{\"beacon_id\":{}}}", quote(name)),
        );
        assert_eq!(code(&built), "NOT_FOUND", "{name}: {built:?}");
        assert_eq!(code(&seen), "NOT_FOUND", "{name}: {seen:?}");
        answers.push(message(&built).replace(name, "NAME"));
    }
    answers.dedup();
    assert_eq!(answers.len(), 1, "{answers:?}");
}

/// Decisions-log item 177 (3): `retreat_hp_pct` carries presence. A "0"
/// typed at a settings row's unwritten `retreat_hp_pct` writes the present 0,
/// and `render_plan` then says it as retreat off, with its chip at that
/// pointer holding 0.
#[test]
fn a_typed_zero_retreat_is_written_and_said_as_retreat_off() {
    let visit = ONE_RULE.replace(
        r#"{"label": "wait", "hold": {"ms": 90000}}"#,
        r#"{"label": "visit", "interface": {"beacon": {"beacon_id": "b_00"}, "rows": [{"set_mandate_settings": {"roe": "HOLD_FIRE"}}]}, "timeout_ms": 120000}"#,
    );
    assert_ne!(visit, ONE_RULE, "the visit replaced the hold");
    let pointer = "/declarative/route/0/interface/rows/0/set_mandate_settings/retreat_hp_pct";
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let answer = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "set_value_text",
            &format!(
                "{{\"playbook_jsonc\":{},\"pointer\":{},\"typed\":\"0\"}}",
                quote(&visit),
                quote(pointer)
            ),
        ),
        "set_value_text",
    );
    let patched = text_of(&answer, "playbook_jsonc");
    assert!(patched.contains("\"retreat_hp_pct\":0"), "{patched}");
    let chip = chip_value(&mut surface, &patched, pointer);
    assert_eq!(text_of(&chip, "value_json"), "0");
    assert_eq!(text_of(&chip, "value_text"), "0");
    let rendered = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "render_plan",
            &format!("{{\"playbook_jsonc\":{}}}", quote(&patched)),
        ),
        "render_plan",
    );
    let prose = text_of(&rendered, "prose");
    assert!(prose.contains("retreat off (0%)"), "{prose}");
}

/// Decisions-log item 184 (3): `scout_count` carries presence and Survey's
/// probe areas can be cleared. Over the wire: a "0" typed at an edit row's
/// unwritten `scout_count` writes the present 0, a composed `add` of
/// `clear_probe_areas: true` goes through `patch_plan`, and `render_plan`
/// says both, with a chip at each pointer.
#[test]
fn a_typed_zero_scout_count_and_a_clear_are_written_and_said() {
    let visit = ONE_RULE.replace(
        r#"{"label": "wait", "hold": {"ms": 90000}}"#,
        r#"{"label": "visit", "interface": {"beacon": {"beacon_id": "b_00"}, "rows": [{"set_mandate_settings": {"survey": {}}}]}, "timeout_ms": 120000}"#,
    );
    assert_ne!(visit, ONE_RULE, "the visit replaced the hold");
    let survey = "/declarative/route/0/interface/rows/0/set_mandate_settings/survey";
    let scouts = format!("{survey}/scout_count");
    let clear = format!("{survey}/clear_probe_areas");
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let typed = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "set_value_text",
            &format!(
                "{{\"playbook_jsonc\":{},\"pointer\":{},\"typed\":\"0\"}}",
                quote(&visit),
                quote(&scouts)
            ),
        ),
        "set_value_text",
    );
    let patched = text_of(&typed, "playbook_jsonc");
    assert!(patched.contains("\"scout_count\":0"), "{patched}");
    let cleared = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "patch_plan",
            &format!(
                "{{\"playbook_jsonc\":{},\"json_patch\":{}}}",
                quote(&patched),
                quote(&format!(
                    r#"[{{"op":"add","path":"{clear}","value":true}}]"#
                ))
            ),
        ),
        "patch_plan",
    );
    let patched = text_of(&cleared, "playbook_jsonc");
    assert!(patched.contains("\"clear_probe_areas\":true"), "{patched}");
    assert_eq!(
        text_of(&chip_value(&mut surface, &patched, &scouts), "value_json"),
        "0"
    );
    assert_eq!(
        text_of(&chip_value(&mut surface, &patched, &clear), "value_json"),
        "true"
    );
    let rendered = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "render_plan",
            &format!("{{\"playbook_jsonc\":{}}}", quote(&patched)),
        ),
        "render_plan",
    );
    let prose = text_of(&rendered, "prose");
    assert!(
        prose.contains("emptying its probe areas") && prose.contains("no scouts (0)"),
        "{prose}"
    );
}

/// The beacon detail after a Push in which seat 0's core takes `rows` (its
/// settings rows, by pointer, with the JSON each holds).
fn detail_after(rows: &str) -> Vec<(String, String)> {
    let mut surface = hosted(2, 120_000, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let text = ONE_RULE.replace(
        r#"{"label": "wait", "hold": {"ms": 90000}}"#,
        &format!(
            r#"{{"label": "visit", "interface": {{"beacon": {{"beacon_id": "b_00"}}, "rows": [{rows}]}}, "timeout_ms": 120000}}"#
        ),
    );
    let submitted = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "submit_plan",
        &format!("{{\"playbook_jsonc\":{}}}", quote(&text)),
    );
    assert_eq!(
        result(&submitted, "submit_plan").get("accepted"),
        Some(&Json::Bool(true)),
        "{submitted:?}"
    );
    surface
        .set_phase_remaining_ms(pharmakos_sim::math::quantity::Ms::ZERO)
        .expect("a custom match takes a countdown");
    surface.begin_push().expect("the Push begins");
    let _ = support::step(&mut surface, 1_200);
    let detail = result(
        &call(
            &mut surface,
            &token,
            "get_beacon",
            r#"{"beacon_id":"b_00"}"#,
        ),
        "get_beacon",
    );
    array_of(&detail, "settings")
        .iter()
        .map(|row| (text_of(row, "pointer"), text_of(row, "value_json")))
        .collect()
}

/// Decisions-log item 184 (3): a 0 an edit row writes is the beacon's
/// setting, and `get_beacon` shows it, for each of the three numbers with
/// presence (the review's mutant R12: the Survey row hiding a count of 0).
#[test]
fn the_beacon_detail_shows_a_written_zero() {
    let survey = detail_after(concat!(
        r#"{"set_mandate": {"survey": {"scout_count": 3}}},"#,
        r#"{"set_mandate_settings": {"survey": {"scout_count": 0}}}"#
    ));
    assert!(
        survey.contains(&("/survey/scout_count".to_owned(), "0".to_owned())),
        "{survey:?}"
    );
    let mine = detail_after(concat!(
        r#"{"set_mandate": {"mine": {"dig_max_depth": 4, "pillar_spacing": 2}}},"#,
        r#"{"set_mandate_settings": {"mine": {"dig_max_depth": 0, "pillar_spacing": 0}}}"#
    ));
    for pointer in ["/mine/dig_max_depth", "/mine/pillar_spacing"] {
        assert!(
            mine.contains(&(pointer.to_owned(), "0".to_owned())),
            "{pointer}: {mine:?}"
        );
    }
}

/// The top solid voxel of the column `(x, y)`, read off the hosted world's
/// voxels from above.
fn top_solid(surface: &pharmakos_gateway::surface::Surface, x: i32, y: i32) -> i32 {
    let world = surface.host().expect("hosted").world();
    (0..=255)
        .rev()
        .find(|z| {
            world
                .voxels()
                .get([x, y, *z])
                .is_some_and(|material| !material.is_air())
        })
        .expect("the column holds ground")
}

/// The anchor voxel of a composed target.
fn anchor_of(target: &Json) -> [i64; 3] {
    ["x", "y", "z"].map(|axis| number(target, &["anchor", "voxel", axis]))
}

/// `compose_build_target`'s parameters: the beacon, the blueprint, the clicked
/// voxel and the facing.
fn point_target(beacon: &str, blueprint: &str, at: [i32; 3], turns: u32) -> String {
    let [x, y, z] = at;
    format!(
        r#"{{"beacon_id":"{beacon}","blueprint_id":"{blueprint}","at":{{"x":{x},"y":{y},"z":{z}}},"rotation_quarter_turns":{turns}}}"#
    )
}

/// S4's slice 1 (decisions-log item 243): one click near seat 0's core
/// composes a Sentry's Build target on the ground. Its anchor is the voxel a
/// structure stands in on the clicked column, whatever height the click
/// named; its facing is the one asked, left out when it is north. A golden.
/// Written into a row as it came, the target draws none of the verifier's
/// refusals of a place or a rotation, and, facing the core it stands beside,
/// it draws the Ledger's arc warning.
#[test]
fn compose_build_target_answers_a_target_standing_on_the_ground() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let (_, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    let (x, y) = (cx + 6, cy);
    // The voxel over the column's top solid voxel, read off the voxels.
    let ground = [x, y, top_solid(&surface, x, y) + 1];
    // The click's height is not read: far above the ground, and below it.
    for click_z in [cz + 20, 0] {
        let response = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_build_target",
            &point_target("b_00", "sentry", [x, y, click_z], 3),
        );
        let target = result(&response, "compose_build_target")
            .get("target")
            .cloned()
            .expect("a target");
        assert_eq!(text_of(&target, "blueprint_id"), "sentry");
        let [gx, gy, gz] = ground;
        assert_eq!(
            anchor_of(&target),
            [i64::from(gx), i64::from(gy), i64::from(gz)],
            "the anchor stands on the ground of the clicked column"
        );
        assert_eq!(number(&target, &["rotation_quarter_turns"]), 3);
    }
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_build_target",
        &point_target("b_00", "sentry", [x, y, cz], 3),
    );
    support::write_golden(
        "compose_build_target",
        &pharmakos_gateway::rpc::render(&response),
    );
    let target = result(&response, "compose_build_target")
        .get("target")
        .cloned()
        .expect("a target");

    // Facing north is proto3's zero, left out as the canonical form leaves it.
    let north = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_build_target",
        &point_target("b_00", "autocannon", [x, y, cz], 0),
    );
    let north = result(&north, "compose_build_target")
        .get("target")
        .cloned()
        .expect("a target");
    assert_eq!(text_of(&north, "blueprint_id"), "autocannon");
    assert_eq!(north.get("rotation_quarter_turns"), None);

    // The target, written into a row as it came: no refusal of its place or
    // its rotation; and a Sentry six columns east of the core facing west has
    // the core in its arc, which the Ledger says.
    let row = pharmakos_proto::json::write(&target);
    let playbook = ONE_RULE.replace(
        r#"[{"label": "wait", "hold": {"ms": 90000}}]"#,
        &format!(
            r#"[{{"label": "raise", "interface": {{"beacon": {{"beacon_id": "b_00"}}, "rows": [{{"add_build_target": {{"target": {row}}}}}]}}}}]"#
        ),
    );
    assert_ne!(playbook, ONE_RULE);
    let report = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "verify_plan",
            &format!(
                "{{\"playbook_jsonc\":{},\"depth\":\"full\"}}",
                quote(&playbook)
            ),
        ),
        "verify_plan",
    );
    let codes: Vec<String> = array_of(report.get("report").expect("a report"), "diagnostics")
        .iter()
        .map(|diagnostic| text_of(diagnostic, "code"))
        .collect();
    for refusal in ["E0402", "E0403", "E0416", "E0505", "E0011"] {
        assert!(
            !codes.iter().any(|code| code == refusal),
            "{refusal} in {codes:?}"
        );
    }
    assert!(
        codes.iter().any(|code| code == "W0710"),
        "the Sentry faces its own core: {codes:?}"
    );
}

/// The opening Lull of the golden match, its world edited by `edit` and
/// resumed from that snapshot, under fog.
fn resumed_edited(
    edit: impl FnOnce(&mut pharmakos_sim::world::World),
) -> pharmakos_gateway::surface::Surface {
    resumed_edited_for(SEGMENT_MS, edit)
}

/// [`resumed_edited`] with Pushes of `segment_ms`.
fn resumed_edited_for(
    segment_ms: i32,
    edit: impl FnOnce(&mut pharmakos_sim::world::World),
) -> pharmakos_gateway::surface::Surface {
    support::edited(segment_ms, edit)
}

/// `compose_build_target` judges only the seat's own facts (decisions-log
/// item 246 (6)): a column one of its own structures stands on is refused,
/// as its own beacon's is; a column another seat's beacon stands on answers
/// a target as any free column does, so a plan-time answer tells a seat
/// nothing of another's buildings. The target waits in the Push instead.
#[test]
fn compose_build_target_judges_only_the_seats_own_buildings() {
    use pharmakos_sim::math::fixed::Fx;
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::{SeatId, StructureKind};
    let opening = hosted(2, SEGMENT_MS, 3);
    let (core, [cx, cy, _]) = support::core_beacon(&opening, 0);
    let (mine, theirs) = ([cx - 6, cy + 3], [cx + 6, cy]);
    let standing = |[x, y]: [i32; 2]| -> [Fx; 3] {
        [x, y, top_solid(&opening, x, y) + 1]
            .map(|axis| Fx::from_voxels(i16::try_from(axis).expect("a coordinate")))
    };
    let (at_mine, at_theirs) = (standing(mine), standing(theirs));
    let mut surface = resumed_edited(|world| {
        world
            .raise_structure(SeatId::new(0), core, StructureKind::Sentry, at_mine)
            .expect("room for a structure");
        world
            .place_beacon_directly(SeatId::new(1), at_theirs, MandateKind::Build, 1)
            .expect("room for a beacon");
    });
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let [x, y] = mine;
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_build_target",
        &point_target("b_00", "autocannon", [x, y, 0], 0),
    );
    assert_eq!(code(&response), "INVALID_ARGUMENT");
    assert!(
        message(&response).starts_with("a building of your own stands on this column"),
        "{}",
        message(&response)
    );
    let [x, y] = theirs;
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_build_target",
        &point_target("b_00", "autocannon", [x, y, 0], 0),
    );
    let target = result(&response, "compose_build_target")
        .get("target")
        .expect("a target")
        .clone();
    let [ax, ay, _] = anchor_of(&target);
    assert_eq!([ax, ay], [i64::from(x), i64::from(y)]);
}

/// `compose_build_target`'s refusals, in words: a column outside the sphere
/// (past its edge, far beyond it), a column off the map or at the ends of
/// `i32`, the column of a beacon of the seat's own (one building per column,
/// decisions-log item 246), a blueprint no Build target stands on one column
/// (a wall, a queued Spire, a name that names none), a rotation past three,
/// and a voxel that is no voxel.
#[test]
fn compose_build_target_refuses_in_its_words() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let (_, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    let radius = support::sphere_radius(&surface);
    let mut refused = |params: &str| {
        let response = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_build_target",
            params,
        );
        (code(&response), message(&response))
    };
    for far in [[cx - radius - 1, cy, cz], [cx - radius - 40, cy, cz]] {
        let (code, words) = refused(&point_target("b_00", "sentry", far, 0));
        assert_eq!(code, "INVALID_ARGUMENT", "{far:?}");
        assert!(words.starts_with("outside the sphere"), "{far:?}: {words}");
    }
    for off in [[-1, cy, cz], [i32::MAX, i32::MIN, 0], [cx, 1_000_000, 0]] {
        let (code, words) = refused(&point_target("b_00", "sentry", off, 0));
        assert_eq!(code, "INVALID_ARGUMENT", "{off:?}");
        assert!(words.starts_with("no ground here"), "{off:?}: {words}");
    }
    for above in [cz, cz + 9] {
        let (code, words) = refused(&point_target("b_00", "sentry", [cx, cy, above], 0));
        assert_eq!(code, "INVALID_ARGUMENT", "{above}");
        assert!(
            words.starts_with("a building of your own stands on this column"),
            "{above}: {words}"
        );
    }
    for blueprint in [
        "wall",
        "resonance_spire",
        "sensor_spire",
        "radio_mast",
        "sentries",
        "",
    ] {
        let (code, words) = refused(&point_target("b_00", blueprint, [cx + 6, cy, cz], 0));
        assert_eq!(code, "INVALID_ARGUMENT", "{blueprint}");
        assert!(
            words.contains("no blueprint a Build target stands on one column")
                || words.contains("names the blueprint"),
            "{blueprint}: {words}"
        );
    }
    for turns in [4, 7, 4_000_000_000_u32] {
        let (code, words) = refused(&point_target("b_00", "sentry", [cx + 6, cy, cz], turns));
        assert_eq!(code, "INVALID_ARGUMENT", "{turns}");
        assert!(words.contains("0 to 3"), "{turns}: {words}");
    }
    let good = point_target("b_00", "sentry", [cx + 6, cy, cz], 0);
    let voxel = format!("{{\"x\":{},\"y\":{cy},\"z\":{cz}}}", cx + 6);
    for odd in [
        format!("{{\"x\":{},\"y\":{cy},\"z\":{cz},\"w\":0}}", cx + 6),
        format!("{{\"x\":{},\"y\":{cy}}}", cx + 6),
        String::from("7"),
    ] {
        let params = good.replacen(&voxel, &odd, 1);
        assert_ne!(params, good);
        let (code, words) = refused(&params);
        assert_eq!(code, "INVALID_ARGUMENT", "{odd}");
        assert!(words.contains("is a voxel"), "{odd}: {words}");
    }
}

/// A beacon that is not the caller's own, a foreign handle and a name that
/// names nothing are one `NOT_FOUND`, worded alike; and the other seat's
/// ground is not composed on from this seat's core, whose sphere is not
/// there.
#[test]
fn compose_build_target_answers_only_about_the_callers_own_beacons() {
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let (_, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    let (_, [ox, oy, oz]) = support::core_beacon(&surface, 1);
    let near_theirs = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_build_target",
        &point_target("b_00", "sentry", [ox + 2, oy, oz], 0),
    );
    assert_eq!(code(&near_theirs), "INVALID_ARGUMENT");
    assert!(
        message(&near_theirs).starts_with("outside the sphere"),
        "seat 0's own sphere is not there: {}",
        message(&near_theirs)
    );
    let mut words = Vec::new();
    for name in ["e_01", "e_00", "b_09", "b_", "x"] {
        let refused = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_build_target",
            &point_target(name, "sentry", [cx + 6, cy, cz], 0),
        );
        assert_eq!(code(&refused), "NOT_FOUND", "{name}");
        words.push(message(&refused).replace(name, "NAME"));
    }
    words.dedup();
    assert_eq!(words.len(), 1, "one refusal, worded alike: {words:?}");
}

/// Item 243 (3), the claim the method stands on: the Build mandate raises a
/// composed target in the voxel that was answered, facing as asked. Seat 0
/// composes a Sentry six columns east of its core, facing east, writes the
/// target into a row as it came, seals it and plays the Push; the Sentry the
/// sim then holds stands in the answered voxel.
#[test]
fn the_build_mandate_raises_a_composed_target_where_it_was_answered() {
    use pharmakos_sim::math::fixed::Fx;
    use pharmakos_sim::tables::StructureKind;
    let mut surface = hosted(2, 120_000, 3);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let (_, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_build_target",
        &point_target("b_00", "sentry", [cx + 6, cy, cz], 1),
    );
    let target = result(&response, "compose_build_target")
        .get("target")
        .cloned()
        .expect("a target");
    let row = pharmakos_proto::json::write(&target);
    let playbook = ONE_RULE.replace(
        r#"[{"label": "wait", "hold": {"ms": 90000}}]"#,
        &format!(
            r#"[{{"label": "raise", "interface": {{"beacon": {{"beacon_id": "b_00"}}, "rows": [{{"add_build_target": {{"target": {row}}}}}]}}}}]"#
        ),
    );
    let sealed = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "submit_plan",
            &format!("{{\"playbook_jsonc\":{}}}", quote(&playbook)),
        ),
        "submit_plan",
    );
    assert_eq!(
        sealed.get("accepted"),
        Some(&Json::Bool(true)),
        "{sealed:?}"
    );
    assert!(surface.begin_push().expect("a Push"));
    let mut stands = None;
    while stands.is_none() {
        let Some(report) = surface.step().expect("a tick") else {
            break;
        };
        let structures = surface.host().expect("hosted").world().structures();
        stands = structures
            .kinds()
            .iter()
            .zip(structures.positions())
            .zip(structures.rotations())
            .zip(structures.frees())
            .find(|(((kind, _), _), free)| {
                !**free && StructureKind::from_id(**kind) == Some(StructureKind::Sentry)
            })
            .map(|(((_, at), turns), _)| (at.map(Fx::floor_voxels).map(i64::from), *turns));
        if report.segment_ended {
            break;
        }
    }
    assert_eq!(
        stands,
        Some((anchor_of(&target), 1)),
        "the Sentry stands in the answered voxel, facing east"
    );
}

/// A wall on a column's ground (review of item 243): the method reads the
/// ground under the wall, as `compose_wall_box` does, and says "a wall stands
/// here" for a column inside the sphere; a walled column outside the sphere
/// is still "outside the sphere", the sphere being judged first and under the
/// wall, so that answer does not move with another seat's wall.
#[test]
fn compose_build_target_refuses_a_walled_column_inside_the_sphere() {
    use pharmakos_sim::math::quantity::Ms;
    use pharmakos_sim::tables::SeatId;
    use pharmakos_sim::voxels::{Material, VoxelEdit};
    let mut surface = hosted(2, SEGMENT_MS, 3);
    let token = seat_token(&mut surface, 0);
    let (_, [cx, cy, cz]) = support::core_beacon(&surface, 0);
    let radius = support::sphere_radius(&surface);
    let (inside, outside) = ([cx + 6, cy], [cx - radius - 3, cy]);
    // Seat 1's wall, two voxels high, on the ground of both columns: filed
    // through the host-side seam and written by the Push's first tick.
    let wall = Material::wall(SeatId::new(1), false).expect("a wall of seat 1");
    for [x, y] in [inside, outside] {
        let ground = top_solid(&surface, x, y);
        for z in [ground + 1, ground + 2] {
            surface
                .host_mut()
                .expect("hosted")
                .file_voxel_edit(VoxelEdit::Set {
                    at: [x, y, z],
                    material: wall,
                    by: None,
                })
                .expect("the edit queue took the edit");
        }
    }
    assert!(surface.begin_push().expect("a Push"));
    while let Some(report) = surface.step().expect("a tick") {
        if report.segment_ended {
            break;
        }
    }
    assert!(surface.end_recap().expect("the recap"));
    surface
        .set_phase_remaining_ms(Ms::new(FIRST_LULL_MS))
        .expect("a custom match takes a countdown");
    surface.open_lull().expect("the Lull");
    for ([x, y], words) in [
        (inside, "a wall stands here"),
        (outside, "outside the sphere"),
    ] {
        assert!(
            top_solid(&surface, x, y) > cz - 40
                && surface.host().expect("hosted").world().voxels().get([
                    x,
                    y,
                    top_solid(&surface, x, y)
                ]) == Some(wall),
            "the wall stands on column {x}, {y}"
        );
        let refused = call(
            &mut surface,
            &token,
            "compose_build_target",
            &point_target("b_00", "sentry", [x, y, cz], 0),
        );
        assert_eq!(code(&refused), "INVALID_ARGUMENT", "{refused:?}");
        assert!(
            message(&refused).starts_with(words),
            "column {x}, {y}: {}",
            message(&refused)
        );
    }
}

/// `compose_recycle_structure`'s parameter: the clicked voxel.
fn clicked(at: [i32; 3]) -> String {
    let [x, y, z] = at;
    format!(r#"{{"at":{{"x":{x},"y":{y},"z":{z}}}}}"#)
}

/// The opening Lull of the golden match with three structures raised in it:
/// a Sentry of seat 0's homed to its core, an Autocannon of seat 0's homed to
/// a second beacon of its own, and a Sentry of seat 1's homed to seat 1's
/// core. The surface, and each one's column and standing voxel, in that
/// order.
fn three_structures() -> (pharmakos_gateway::surface::Surface, [[i32; 3]; 3]) {
    three_structures_and(false)
}

/// [`three_structures`], and with `beside` seat 0's commander two columns from
/// seat 1's Sentry, so that seat 0 has it and its core in sight.
fn three_structures_and(beside: bool) -> (pharmakos_gateway::surface::Surface, [[i32; 3]; 3]) {
    use pharmakos_sim::math::fixed::Fx;
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::{SeatId, StructureKind};
    let opening = hosted(2, 120_000, 3);
    let (core, [cx, cy, _]) = support::core_beacon(&opening, 0);
    let (theirs, [tx, ty, _]) = support::core_beacon(&opening, 1);
    let ground = |x: i32, y: i32| [x, y, top_solid(&opening, x, y) + 1];
    let at = [
        ground(cx - 6, cy + 3),
        ground(cx + 6, cy - 4),
        ground(tx + 5, ty + 2),
    ];
    let second = ground(cx + 10, cy - 8);
    let point = |voxel: [i32; 3]| -> [Fx; 3] {
        voxel.map(|axis| Fx::from_voxels(i16::try_from(axis).expect("a coordinate")))
    };
    let surface = resumed_edited_for(120_000, |world| {
        let other = world
            .place_beacon_directly(SeatId::new(0), point(second), MandateKind::Build, 1)
            .expect("room for a second beacon");
        for (seat, home, kind, voxel) in [
            (0, core, StructureKind::Sentry, at[0]),
            (0, other, StructureKind::Autocannon, at[1]),
            (1, theirs, StructureKind::Sentry, at[2]),
        ] {
            world
                .raise_structure(SeatId::new(seat), home, kind, point(voxel))
                .expect("room for a structure");
        }
        if beside {
            let [x, y, _] = at[2];
            let commander = world
                .commander_of(SeatId::new(0))
                .expect("seat 0's commander");
            let place = world.standing_point([x - 2, y, 0]);
            assert!(world.place_unit_directly(commander, place));
        }
    });
    (surface, at)
}

/// Decisions-log item 251: a click on one of the seat's own structures
/// composes the visit that recycles it: the handle of the beacon it is homed
/// to, which is the one the row must visit, and the row naming the voxel it
/// stands in, whatever height the click named. A golden. Written into a
/// route step as it came, the visit draws none of the Ledger's refusals and
/// no `W0503`, since its column holds the structure.
#[test]
fn compose_recycle_structure_answers_the_visit_that_recycles_it() {
    let (mut surface, at) = three_structures();
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let [sentry, autocannon, _] = at;
    for ([x, y, z], (beacon, blueprint)) in [
        (sentry, ("b_00", "sentry")),
        (autocannon, ("b_01", "autocannon")),
    ] {
        for click_z in [z + 20, 0] {
            let response = call_in_lull(
                &mut surface,
                &token,
                &mut left,
                "compose_recycle_structure",
                &clicked([x, y, click_z]),
            );
            let answer = result(&response, "compose_recycle_structure");
            assert_eq!(text_of(&answer, "beacon_id"), beacon);
            assert_eq!(text_of(&answer, "blueprint_id"), blueprint);
            assert_eq!(
                ["x", "y", "z"].map(|axis| number(&answer, &["row", "structure", axis])),
                [i64::from(x), i64::from(y), i64::from(z)],
                "the row names the voxel it stands in"
            );
        }
    }
    let [x, y, z] = at[1];
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_recycle_structure",
        &clicked([x, y, z]),
    );
    support::write_golden(
        "compose_recycle_structure",
        &pharmakos_gateway::rpc::render(&response),
    );
    let playbook = ONE_RULE.replace(
        r#"[{"label": "wait", "hold": {"ms": 90000}}]"#,
        &recycle_step(&result(&response, "compose_recycle_structure")),
    );
    let report = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "verify_plan",
            &format!(
                "{{\"playbook_jsonc\":{},\"depth\":\"full\"}}",
                quote(&playbook)
            ),
        ),
        "verify_plan",
    );
    let codes: Vec<String> = array_of(report.get("report").expect("a report"), "diagnostics")
        .iter()
        .map(|diagnostic| text_of(diagnostic, "code"))
        .collect();
    assert!(
        !codes
            .iter()
            .any(|code| code.starts_with('E') || code == "W0503"),
        "{codes:?}"
    );
}

/// `compose_turn_sentry`'s parameters: the clicked voxel and the facing.
fn turned(at: [i32; 3], facing: u32) -> String {
    let [x, y, z] = at;
    format!(r#"{{"at":{{"x":{x},"y":{y},"z":{z}}},"rotation_quarter_turns":{facing}}}"#)
}

/// Decisions-log item 256: a click on one of the seat's own Sentries, with a
/// facing, composes the visit that turns it: the handle of the beacon it is
/// homed to and the install row whose turn names the voxel it stands in and
/// the facing, with no rote; north, proto3's zero, is left out. A golden.
/// Written into a route step as it came, the visit draws none of the
/// Ledger's refusals.
#[test]
fn compose_turn_sentry_answers_the_visit_that_turns_it() {
    let (mut surface, at) = three_structures();
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let [x, y, z] = at[0];
    for (facing, written) in [(0_u32, None), (1, Some(1_i64)), (3, Some(3))] {
        let response = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_turn_sentry",
            &turned([x, y, z + 20], facing),
        );
        let answer = result(&response, "compose_turn_sentry");
        assert_eq!(text_of(&answer, "beacon_id"), "b_00");
        assert_eq!(
            ["x", "y", "z"].map(|axis| number(&answer, &["row", "turn", "tower", axis])),
            [i64::from(x), i64::from(y), i64::from(z)],
            "the turn names the voxel it stands in"
        );
        let turn = answer
            .get("row")
            .and_then(|row| row.get("turn"))
            .expect("a turn");
        assert_eq!(
            turn.get("rotation_quarter_turns")
                .map(|_| number(&answer, &["row", "turn", "rotation_quarter_turns"])),
            written,
            "facing {facing}"
        );
        assert!(
            answer.get("row").and_then(|row| row.get("rote")).is_none(),
            "no rote"
        );
    }
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_turn_sentry",
        &turned([x, y, z], 2),
    );
    support::write_golden(
        "compose_turn_sentry",
        &pharmakos_gateway::rpc::render(&response),
    );
    let answer = result(&response, "compose_turn_sentry");
    let beacon = text_of(&answer, "beacon_id");
    let row = pharmakos_proto::json::write(answer.get("row").expect("a row"));
    let playbook = ONE_RULE.replace(
        r#"[{"label": "wait", "hold": {"ms": 90000}}]"#,
        &format!(
            r#"[{{"label": "turn", "interface": {{"beacon": {{"beacon_id": "{beacon}"}}, "rows": [{{"install_rote": {row}}}]}}}}]"#
        ),
    );
    let report = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "verify_plan",
            &format!(
                "{{\"playbook_jsonc\":{},\"depth\":\"full\"}}",
                quote(&playbook)
            ),
        ),
        "verify_plan",
    );
    let codes: Vec<String> = array_of(report.get("report").expect("a report"), "diagnostics")
        .iter()
        .map(|diagnostic| text_of(diagnostic, "code"))
        .collect();
    assert!(!codes.iter().any(|code| code.starts_with('E')), "{codes:?}");
}

/// One answer for every column where no Sentry of the calling seat's stands:
/// its own Autocannon, another seat's Sentry and an empty column answer
/// alike; a facing past 3 is refused, never wrapped.
#[test]
fn compose_turn_sentry_answers_only_the_seats_own_sentries() {
    let (mut surface, [sentry, autocannon, their_sentry]) = three_structures();
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let [x, y, z] = sentry;
    let answers = [autocannon, their_sentry, [x + 1, y, z]].map(|voxel| {
        let response = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_turn_sentry",
            &turned(voxel, 1),
        );
        (code(&response), message(&response))
    });
    for said in &answers {
        assert_eq!(said, &answers[0], "one answer for all");
    }
    assert_eq!(answers[0].0, "NOT_FOUND");
    assert!(
        answers[0]
            .1
            .starts_with("no Sentry of yours stands on this column"),
        "{}",
        answers[0].1
    );
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_turn_sentry",
        &turned(sentry, 4),
    );
    assert_eq!(code(&response), "INVALID_ARGUMENT");
}

/// M6's `tamp4a`: a click on an enemy's Sentry in sight composes the visit to
/// its Stake, by the seat's handle for it, that strips the machine or the whole
/// Stake. A golden. Written into a route step as it came, its act in the
/// schema's own spelling, either visit draws none of the Ledger's refusals.
#[test]
fn compose_tamper_answers_the_visit_that_strips_it() {
    let (mut surface, [_, _, [x, y, z]]) = three_structures_and(true);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    for act in ["strip_machine", "strip_stake"] {
        let response = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_tamper",
            &format!(r#"{{"at":{{"x":{x},"y":{y},"z":{z}}},"act":"{act}"}}"#),
        );
        if act == "strip_machine" {
            support::write_golden("compose_tamper", &pharmakos_gateway::rpc::render(&response));
        }
        let answer = support::canonical_answer(
            "gp.api.v1.ComposeTamperResponse",
            &result(&response, "compose_tamper"),
        );
        let beacon = text_of(&answer, "beacon_id");
        assert_eq!(beacon, "e_01");
        let row = pharmakos_proto::json::write(answer.get("row").expect("a row"));
        let playbook = ONE_RULE.replace(
            r#"[{"label": "wait", "hold": {"ms": 90000}}]"#,
            &format!(
                r#"[{{"label": "strip", "interface": {{"beacon": {{"beacon_id": "{beacon}"}}, "rows": [{{"tamper": {row}}}]}}}}]"#
            ),
        );
        let report = result(
            &call_in_lull(
                &mut surface,
                &token,
                &mut left,
                "verify_plan",
                &format!(
                    "{{\"playbook_jsonc\":{},\"depth\":\"full\"}}",
                    quote(&playbook)
                ),
            ),
            "verify_plan",
        );
        let codes: Vec<String> = array_of(report.get("report").expect("a report"), "diagnostics")
            .iter()
            .map(|diagnostic| text_of(diagnostic, "code"))
            .collect();
        assert!(
            !codes.iter().any(|code| code.starts_with('E')),
            "{act}: {codes:?}"
        );
    }
}

/// The route step a `compose_recycle_structure` answer writes, as a client
/// writes it: a visit to its beacon with its row.
fn recycle_step(answer: &Json) -> String {
    let beacon = text_of(answer, "beacon_id");
    let row = pharmakos_proto::json::write(answer.get("row").expect("a row"));
    format!(
        r#"[{{"label": "recycle", "interface": {{"beacon": {{"beacon_id": "{beacon}"}}, "rows": [{{"recycle_structure": {row}}}]}}}}]"#
    )
}

/// One answer for every column where no structure of the calling seat's
/// stands: an empty column, and one another seat's structure stands on,
/// answer alike, so a click tells a seat nothing of another's buildings.
#[test]
fn compose_recycle_structure_answers_only_the_seats_own_structures() {
    let (mut surface, [[x, y, z], _, their_sentry]) = three_structures();
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let [said, beside] = [their_sentry, [x + 1, y, z]].map(|voxel| {
        let response = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_recycle_structure",
            &clicked(voxel),
        );
        (code(&response), message(&response))
    });
    assert_eq!(said, beside, "one answer for both");
    assert_eq!(said.0, "NOT_FOUND");
    assert!(
        said.1
            .starts_with("no structure of yours stands on this column"),
        "{}",
        said.1
    );
    // Seat 1 is answered its own.
    let theirs = seat_token(&mut surface, 1);
    let response = call_in_lull(
        &mut surface,
        &theirs,
        &mut left,
        "compose_recycle_structure",
        &clicked(their_sentry),
    );
    assert_eq!(
        text_of(&result(&response, "compose_recycle_structure"), "beacon_id"),
        "b_00"
    );
    // A voxel that is no voxel.
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_recycle_structure",
        r#"{"at":{"x":1,"y":1}}"#,
    );
    assert_eq!(code(&response), "INVALID_ARGUMENT");
    // A column at either end of the coordinates is only compared, and is an
    // empty column's answer.
    for edge in [i32::MIN, i32::MAX] {
        let response = call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "compose_recycle_structure",
            &clicked([edge, edge, edge]),
        );
        assert_eq!(
            (code(&response), message(&response)),
            said.clone(),
            "the column ({edge}, {edge})"
        );
    }
}

/// A live structure is homed to one of its seat's living beacons, since a
/// fallen beacon's structures turn to ruins and a recycled one's go with it
/// (decisions-log item 251). One that is not is the sim's broken rule: the
/// seat is told the gateway failed, naming the structure, and never that
/// nothing of its own stands where it can see its own structure.
#[test]
fn compose_recycle_structure_names_a_structure_homed_to_no_living_beacon_of_its_seats() {
    use pharmakos_sim::math::fixed::Fx;
    use pharmakos_sim::tables::{SeatId, StructureKind};
    let opening = hosted(2, 120_000, 3);
    let (_, [cx, cy, _]) = support::core_beacon(&opening, 0);
    let (theirs, _) = support::core_beacon(&opening, 1);
    let at = [cx - 6, cy + 3, top_solid(&opening, cx - 6, cy + 3) + 1];
    let point = at.map(|axis| Fx::from_voxels(i16::try_from(axis).expect("a coordinate")));
    let mut surface = resumed_edited_for(120_000, |world| {
        world
            .raise_structure(SeatId::new(0), theirs, StructureKind::Sentry, point)
            .expect("room for a structure");
    });
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_recycle_structure",
        &clicked(at),
    );
    assert_eq!(code(&response), "INTERNAL", "{response:?}");
    let said = message(&response);
    assert!(
        said.contains(&format!("({}, {}, {})", at[0], at[1], at[2]))
            && said.contains("not one of its living beacons"),
        "{said}"
    );
}

/// The claim the method stands on: the visit it answers recycles the
/// structure. Seat 0 composes the visit for its Autocannon homed to its
/// second beacon, seals it as it came and plays the Push; the Autocannon is
/// recycled, and the Sentry homed to the core is not.
#[test]
fn the_composed_visit_recycles_the_structure() {
    use pharmakos_sim::tables::SeatId;
    let (mut surface, at) = three_structures();
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let response = call_in_lull(
        &mut surface,
        &token,
        &mut left,
        "compose_recycle_structure",
        &clicked(at[1]),
    );
    let playbook = ONE_RULE.replace(
        r#"[{"label": "wait", "hold": {"ms": 90000}}]"#,
        &recycle_step(&result(&response, "compose_recycle_structure")),
    );
    let sealed = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "submit_plan",
            &format!("{{\"playbook_jsonc\":{}}}", quote(&playbook)),
        ),
        "submit_plan",
    );
    assert_eq!(
        sealed.get("accepted"),
        Some(&Json::Bool(true)),
        "{sealed:?}"
    );
    assert!(surface.begin_push().expect("a Push"));
    let [x, y, _] = at[1];
    let standing = |surface: &pharmakos_gateway::surface::Surface| {
        pharmakos_sim::site::own_structure_on_column(
            surface.host().expect("hosted").world(),
            SeatId::new(0),
            x,
            y,
        )
        .is_some()
    };
    assert!(
        standing(&surface),
        "the Autocannon stands as the Push opens"
    );
    while standing(&surface) {
        let Some(report) = surface.step().expect("a tick") else {
            break;
        };
        if report.segment_ended {
            break;
        }
    }
    assert!(!standing(&surface), "the composed visit recycled it");
    let [ox, oy, _] = at[0];
    assert!(
        pharmakos_sim::site::own_structure_on_column(
            surface.host().expect("hosted").world(),
            SeatId::new(0),
            ox,
            oy,
        )
        .is_some(),
        "and only it: the Sentry homed to the core still stands"
    );
}
