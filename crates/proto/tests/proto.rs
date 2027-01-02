// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the schema and the codec promise, asserted.
//!
//! Four of these tests write a golden `actual.*` file into
//! `<target>/golden/proto/`, where `cargo xtask ci`'s `golden` step compares it
//! byte for byte with `tests/golden/proto/expected.*` at the workspace root.
//! `cargo xtask golden --bless` accepts a move, and a blessed golden has to be
//! explained in the PR that moved it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use pharmakos_proto::descriptor::{Message, ScalarKind, schema};
use pharmakos_proto::gp::api::v1 as gp_api;
use pharmakos_proto::gp::api::v1::{Method, Scope};
use pharmakos_proto::gp::v1 as gp_v1;
use pharmakos_proto::gp::v1::by_richness::Richness;
use pharmakos_proto::gp::v1::{ByRichness, Playbook, RulesTable, playbook, rules_table};
use pharmakos_proto::json::{self, Json};
use pharmakos_proto::{fingerprint, scope};

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// The workspace root: this crate is `<root>/crates/proto`.
fn workspace_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(2)
        .unwrap_or_else(|| panic!("crates/proto sits two levels below the workspace root"))
        .to_path_buf()
}

/// The cargo target directory. `CARGO_TARGET_TMPDIR` is `<target>/tmp`, and it
/// is the only way a test can find the target directory that also honours
/// `CARGO_TARGET_DIR` — which every agent worktree sets to its own lane.
fn target_dir() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .parent()
        .unwrap_or_else(|| panic!("CARGO_TARGET_TMPDIR always has a parent"))
        .to_path_buf()
}

/// Writes one `actual.*` file where `cargo xtask ci`'s golden step looks.
fn write_actual(name: &str, contents: &str) {
    let directory = target_dir().join("golden").join("proto");
    fs::create_dir_all(&directory)
        .unwrap_or_else(|error| panic!("creating {}: {error}", directory.display()));
    fs::write(directory.join(format!("actual.{name}")), contents)
        .unwrap_or_else(|error| panic!("writing actual.{name}: {error}"));
}

/// Reads `tests/golden/proto/expected.*` from the workspace root.
fn read_expected(name: &str) -> String {
    let path = workspace_root()
        .join("tests")
        .join("golden")
        .join("proto")
        .join(format!("expected.{name}"));
    fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("reading {}: {error}", path.display());
    })
}

/// A readable first difference, so a failure names a byte rather than dumping
/// two files at the reader.
fn assert_same(name: &str, expected: &str, actual: &str) {
    if expected == actual {
        return;
    }
    let mut index = 0_usize;
    let expected_bytes = expected.as_bytes();
    let actual_bytes = actual.as_bytes();
    while expected_bytes.get(index) == actual_bytes.get(index)
        && expected_bytes.get(index).is_some()
    {
        index = index.saturating_add(1);
    }
    let line = expected
        .get(..index)
        .map_or(1, |head| head.lines().count().max(1));
    panic!(
        "{name} differs from the committed golden at byte {index} (line {line}).\n\
         expected: {:?}\n  actual: {:?}\n\
         Run `cargo xtask golden --bless` only if the move is intended, and explain it in the PR.",
        expected.get(index..index.saturating_add(60)),
        actual.get(index..index.saturating_add(60)),
    );
}

// ---------------------------------------------------------------------------
// A minimal JSONC comment stripper, for this test only
// ---------------------------------------------------------------------------

/// Strips `//` line comments. The real JSONC layer — comments in every
/// position, preserved byte for byte through a round trip — is `plan-core`'s
/// (decisions-log item 74, skeleton-plan T8). This is only enough to feed the
/// committed example to the codec.
fn strip_line_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let mut in_string = false;
        let mut escaped = false;
        let mut cut = line.len();
        let bytes = line.as_bytes();
        let mut index = 0_usize;
        while index < bytes.len() {
            let byte = bytes.get(index).copied().unwrap_or(0);
            if escaped {
                escaped = false;
            } else if byte == b'\\' && in_string {
                escaped = true;
            } else if byte == b'"' {
                in_string = !in_string;
            } else if !in_string
                && byte == b'/'
                && bytes.get(index.saturating_add(1)) == Some(&b'/')
            {
                cut = index;
                break;
            }
            index = index.saturating_add(1);
        }
        out.push_str(line.get(..cut).unwrap_or(""));
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------------
// Round-trip: every message
// ---------------------------------------------------------------------------

/// Builds a JSON value that sets every field of a message to a non-default
/// value, so nothing can round-trip by being dropped.
///
/// A message type already on the stack — `Condition` contains `All` contains
/// `Condition` — becomes an empty object, which still round-trips and keeps
/// the walk finite.
fn populate(message: &Message, visiting: &mut BTreeSet<String>) -> Json {
    if !visiting.insert(message.full_name.clone()) {
        return Json::Object(Vec::new());
    }
    let schema = schema();
    let mut entries: Vec<(String, Json)> = Vec::new();
    let mut oneofs_filled: BTreeSet<i32> = BTreeSet::new();

    for field in &message.fields {
        if let Some(index) = field.oneof_index
            && !oneofs_filled.insert(index)
        {
            continue;
        }
        let value = match field.kind {
            ScalarKind::Double | ScalarKind::Float => {
                panic!(
                    "{} is floating point, which this schema forbids",
                    field.name
                )
            }
            ScalarKind::Bool => Json::Bool(true),
            ScalarKind::Int32 | ScalarKind::Sint32 | ScalarKind::Sfixed32 => {
                Json::Number("-7".to_owned())
            }
            ScalarKind::Uint32 | ScalarKind::Fixed32 => Json::Number("7".to_owned()),
            ScalarKind::Int64 | ScalarKind::Sint64 | ScalarKind::Sfixed64 => {
                Json::String("-7".to_owned())
            }
            ScalarKind::Uint64 | ScalarKind::Fixed64 => Json::String("7".to_owned()),
            ScalarKind::String => Json::String("x".to_owned()),
            ScalarKind::Bytes => Json::String("AQID".to_owned()),
            ScalarKind::Enum => {
                let declared = schema
                    .enumeration(&field.type_name)
                    .unwrap_or_else(|| panic!("{} is not in the schema", field.type_name));
                // The zero value is the proto3 default and would not survive a
                // round trip through the wire, so a non-zero one is chosen.
                match declared.values.iter().find(|value| value.number != 0) {
                    Some(value) => Json::String(value.name.clone()),
                    None => continue,
                }
            }
            ScalarKind::Message => {
                let nested = schema
                    .message(&field.type_name)
                    .unwrap_or_else(|| panic!("{} is not in the schema", field.type_name));
                populate(nested, visiting)
            }
        };
        let value = if field.repeated {
            Json::Array(vec![value])
        } else {
            value
        };
        entries.push((field.name.clone(), value));
    }

    visiting.remove(&message.full_name);
    Json::Object(entries)
}

#[test]
fn every_message_round_trips_through_canonical_json() {
    let schema = schema();
    let mut checked = 0_usize;
    for message in schema.messages() {
        // Only our own packages: the descriptor set also carries
        // google/protobuf/descriptor.proto, which the gateway imports for its
        // scope annotation and which nothing here encodes.
        if !message.full_name.starts_with("gp.") {
            continue;
        }
        let populated = populate(message, &mut BTreeSet::new());
        let bytes = json::json_to_wire(&message.full_name, &populated)
            .unwrap_or_else(|error| panic!("{}: {error}", message.full_name));
        let back = json::wire_to_json(&message.full_name, &bytes)
            .unwrap_or_else(|error| panic!("{}: {error}", message.full_name));
        assert_eq!(
            populated, back,
            "{} did not survive JSON -> wire -> JSON",
            message.full_name
        );

        // And the text form round-trips too, which is what a golden file and a
        // hand-edited playbook actually exercise.
        let text = json::write(&back);
        let reread =
            json::read(&text).unwrap_or_else(|error| panic!("{}: {error}", message.full_name));
        assert_eq!(back, reread, "{} did not survive text", message.full_name);
        checked = checked.saturating_add(1);
    }
    assert!(
        checked > 60,
        "only {checked} messages were checked; the schema should carry far more"
    );
}

#[test]
fn the_typed_round_trip_goes_through_prost() {
    // The descriptor-driven test above covers every message but never names a
    // Rust type. This one closes the loop for the two that matter most: the
    // playbook envelope and the rules table.
    let text = strip_line_comments(
        &fs::read_to_string(
            workspace_root()
                .join("examples")
                .join("playbooks")
                .join("expand_east.jsonc"),
        )
        .expect("reading the example playbook"),
    );
    let playbook: Playbook = json::decode(&text).expect("the example decodes");
    let encoded = json::encode(&playbook).expect("and re-encodes");
    let again: Playbook = json::decode(&encoded).expect("and decodes again");
    assert_eq!(playbook, again);

    let rules_text = fs::read_to_string(workspace_root().join("rules").join("rules.v1.json"))
        .expect("reading the rules table");
    let rules: RulesTable = json::decode(&rules_text).expect("the rules table decodes");
    let again: RulesTable =
        json::decode(&json::encode(&rules).expect("re-encodes")).expect("and decodes again");
    assert_eq!(rules, again);
}

// ---------------------------------------------------------------------------
// The worked example
// ---------------------------------------------------------------------------

#[test]
fn the_example_playbook_decodes_with_zero_unknown_fields() {
    let raw = fs::read_to_string(
        workspace_root()
            .join("examples")
            .join("playbooks")
            .join("expand_east.jsonc"),
    )
    .expect("reading the example playbook");
    let text = strip_line_comments(&raw);

    // Decoding is the assertion: an unknown field is an error, never ignored.
    let playbook: Playbook = json::decode(&text)
        .unwrap_or_else(|error| panic!("the spec's own worked example did not load: {error}"));

    assert_eq!(playbook.kind(), playbook::Kind::Playbook);
    let canonical = json::encode(&playbook).expect("re-encoding the example");
    write_actual("expand_east.json", &canonical);
    assert_same(
        "expand_east.json",
        &read_expected("expand_east.json"),
        &canonical,
    );
}

#[test]
fn durations_are_bare_numbers_in_the_canonical_form() {
    let raw = fs::read_to_string(
        workspace_root()
            .join("examples")
            .join("playbooks")
            .join("expand_east.jsonc"),
    )
    .expect("reading the example playbook");
    let playbook: Playbook = json::decode(&strip_line_comments(&raw)).expect("the example decodes");
    let canonical = json::encode(&playbook).expect("re-encoding the example");

    // Decisions-log item 46: int32, so the mapping emits a bare number and the
    // spec's example loads as written. A quoted duration means somebody
    // widened a field to int64.
    assert!(
        canonical.contains("\"timeout_ms\": 120000"),
        "timeout_ms should be a bare number:\n{canonical}"
    );
    assert!(
        !canonical.contains("\"timeout_ms\": \""),
        "timeout_ms is quoted, so some duration field is 64-bit"
    );
    assert!(canonical.contains("\"cooldown_ms\": 30000"));
}

// ---------------------------------------------------------------------------
// One canonical form, one spelling
// ---------------------------------------------------------------------------

/// Decisions-log item 100 (10): `canonicalise` answers exactly what `decode`
/// then `encode` answers.
///
/// The two are different code paths over the same document -- `encode` goes
/// through prost, whose encoder drops a scalar at its proto3 default, and
/// `canonicalise` goes JSON -> wire -> JSON with no typed message in between.
/// Before the rule at `codec::is_proto3_default` the second wrote the zero out
/// again, so one document had two canonical spellings and which one a caller
/// got depended on which function it happened to call. The goldens did not
/// move when the rule landed, which says the committed files were all written
/// by the first path; this says the second path agrees, which is the actual
/// claim.
#[test]
fn canonicalise_agrees_with_decode_then_encode() {
    // Documents that spell fields out at their proto3 default: `minor: 0`, an
    // empty `note`, a `0` count. All three are what an editor or a hand author
    // writes and none of them survives prost's encoder.
    let playbook_text = concat!(
        "{\"schema_version\": {\"major\": 1, \"minor\": 0},\n",
        " \"meta\": {\"title\": \"Defaults\", \"author_kind\": \"HUMAN\", \"note\": \"\"},\n",
        " \"declarative\": {\"route\": [{\"label\": \"first\", \"hold\": {\"ms\": 1000}}]},\n",
        " \"fallback\": {\"hold\": {\"at\": {\"beacon_anchor\": {\"safest\": {}}}}},\n",
        " \"kind\": \"PLAYBOOK\"}\n"
    );
    let typed: Playbook = json::decode(playbook_text).expect("the document decodes");
    let through_prost = json::encode(&typed).expect("and re-encodes");
    let canonical = json::canonicalise("gp.v1.Playbook", playbook_text).expect("and canonicalises");
    assert_eq!(
        canonical, through_prost,
        "two paths over one document must produce one spelling"
    );
    assert!(
        !canonical.contains("\"minor\""),
        "a scalar written out at its default is dropped:\n{canonical}"
    );
    assert!(
        !canonical.contains("\"note\""),
        "an empty string is a default too:\n{canonical}"
    );

    // And over the largest real document either package has, which is full of
    // rows a tuning pass left at zero.
    let rules_text = fs::read_to_string(workspace_root().join("rules").join("rules.v1.json"))
        .expect("reading the rules table");
    let rules: RulesTable = json::decode(&rules_text).expect("the rules table decodes");
    assert_eq!(
        json::canonicalise("gp.v1.RulesTable", &rules_text).expect("canonicalises"),
        json::encode(&rules).expect("re-encodes"),
        "the shipped rules table canonicalises to one spelling"
    );
}

/// Where the rule stops: the cases that **have presence** in proto3 survive
/// canonicalisation even when they hold their own zero.
///
/// All three of `codec::is_proto3_default`'s cases. The third, a proto3
/// `optional` field, compiles to a synthetic one-field oneof and is covered by
/// the same arm as the first; `gp.v1` declares one from S2 (`AttackLaunch`,
/// `con4`), where a written 0 is a condition and an absent one is none.
#[test]
fn a_value_with_presence_survives_canonicalisation() {
    // An `optional` scalar holding its own zero.
    let launch_at_once = r#"{"force_size": 0}"#;
    let canonical =
        json::canonicalise("gp.v1.AttackLaunch", launch_at_once).expect("canonicalises");
    assert!(
        canonical.contains("\"force_size\""),
        "an optional field's written 0 disappeared:\n{canonical}"
    );
    // The same for the two edit-row settings that must be able to write
    // their zero (S2's wire, the reviews of con4).
    for (message, member, spelled) in [
        (
            "gp.v1.DefendSettings",
            "picket_scouts",
            r#"{"picket_scouts": 0}"#,
        ),
        (
            "gp.v1.DefendSettings",
            "look_at_gunfire",
            r#"{"look_at_gunfire": false}"#,
        ),
        (
            "gp.v1.AttackSettings",
            "breach_allowed",
            r#"{"breach_allowed": false}"#,
        ),
        // A written 0 is retreat off, and a field of the edit (decisions-log
        // item 177 (3)).
        (
            "gp.v1.MandateSettings",
            "retreat_hp_pct",
            r#"{"retreat_hp_pct": 0}"#,
        ),
    ] {
        let canonical = json::canonicalise(message, spelled).expect("canonicalises");
        assert!(
            canonical.contains(&format!("\"{member}\"")),
            "{message}.{member}'s written zero disappeared:\n{canonical}"
        );
    }

    // A oneof arm holding its own zero. `BeaconRef.beacon_id` set to the empty
    // string is not the same message as a `BeaconRef` with no arm set at all:
    // dropping it would delete the arm, not a value.
    let arm = r#"{"beacon_id": ""}"#;
    let canonical = json::canonicalise("gp.v1.BeaconRef", arm).expect("canonicalises");
    assert!(
        canonical.contains("\"beacon_id\""),
        "the oneof arm disappeared:\n{canonical}"
    );

    // A present but empty submessage, which is a different message from an
    // absent one.
    let empty = r#"{"beacon_anchor": {"safest": {}}}"#;
    let canonical = json::canonicalise("gp.v1.Location", empty).expect("canonicalises");
    assert!(
        canonical.contains("\"safest\""),
        "an empty submessage is presence, not a default:\n{canonical}"
    );

    // A repeated field's empty array already writes nothing, and writing it
    // out is not an error either way.
    let empty_route = r#"{"route": []}"#;
    let canonical = json::canonicalise("gp.v1.Declarative", empty_route).expect("canonicalises");
    assert!(!canonical.contains("\"route\""), "{canonical}");
}

// ---------------------------------------------------------------------------
// Strictness
// ---------------------------------------------------------------------------

#[test]
fn an_unknown_field_is_rejected_not_ignored() {
    let text = r#"{"schema_version":{"major":1,"minor":0},"pace_of_advance":"BRISK"}"#;
    let error = json::decode::<Playbook>(text).expect_err("an unknown field must be rejected");
    assert_eq!(error.pointer(), "/pace_of_advance");
    assert!(
        error.message().contains("not a field"),
        "the message should say what is wrong: {}",
        error.message()
    );

    // And nested, with a pointer that names the place.
    let nested = r#"{"declarative":{"route":[{"label":"a","dash":{}}]}}"#;
    let error = json::decode::<Playbook>(nested).expect_err("rejected");
    assert_eq!(error.pointer(), "/declarative/route/0/dash");
}

#[test]
fn two_members_of_one_oneof_are_rejected() {
    let text = r#"{"declarative":{"route":[{"label":"a","hold":{"ms":1},"move":{}}]}}"#;
    let error = json::decode::<Playbook>(text).expect_err("a double-set oneof must be rejected");
    assert!(
        error.message().contains("oneof"),
        "the message should say so: {}",
        error.message()
    );
}

#[test]
fn an_unknown_enum_value_is_rejected() {
    let text = r#"{"meta":{"author_kind":"ROBOT"}}"#;
    let error = json::decode::<Playbook>(text).expect_err("an unknown enum value is rejected");
    assert_eq!(error.pointer(), "/meta/author_kind");
}

#[test]
fn a_fractional_number_is_rejected() {
    // There is no floating-point field in this schema, so there is nothing a
    // fractional literal could mean.
    let text = r#"{"declarative":{"route":[{"label":"a","timeout_ms":1.5}]}}"#;
    let error = json::decode::<Playbook>(text).expect_err("a fractional duration is rejected");
    assert_eq!(error.pointer(), "/declarative/route/0/timeout_ms");
}

// ---------------------------------------------------------------------------
// Schema shape
// ---------------------------------------------------------------------------

#[test]
fn no_duration_field_in_gp_v1_is_int64() {
    // Decisions-log item 46. A 64-bit field is a QUOTED STRING in proto3 JSON,
    // and the spec's worked example writes bare numbers.
    let mut offenders: Vec<String> = Vec::new();
    for message in schema().messages() {
        if !message.full_name.starts_with("gp.") {
            continue;
        }
        for field in &message.fields {
            let is_duration = field.name.ends_with("_ms")
                || field.name.ends_with("_ms_list")
                || field.name.contains("_ms_");
            let is_64_bit = matches!(
                field.kind,
                ScalarKind::Int64
                    | ScalarKind::Uint64
                    | ScalarKind::Fixed64
                    | ScalarKind::Sfixed64
                    | ScalarKind::Sint64
            );
            if is_duration && is_64_bit {
                offenders.push(format!("{}.{}", message.full_name, field.name));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these duration fields are 64-bit and would be quoted in JSON: {offenders:?}"
    );
}

#[test]
fn no_field_in_either_package_is_floating_point() {
    let mut offenders: Vec<String> = Vec::new();
    for message in schema().messages() {
        if !message.full_name.starts_with("gp.") {
            continue;
        }
        for field in &message.fields {
            if matches!(field.kind, ScalarKind::Double | ScalarKind::Float) {
                offenders.push(format!("{}.{}", message.full_name, field.name));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "the sim is integer-only (AGENTS.md section 4.2); these fields are not: {offenders:?}"
    );
}

#[test]
fn the_envelope_kind_tag_is_field_seven() {
    // Item 47 held the number; item 76 defines the enum. If this ever moves,
    // every hand-edited playbook on disk is wrong.
    let playbook_message = schema()
        .message("gp.v1.Playbook")
        .expect("gp.v1.Playbook is in the schema");
    let kind = playbook_message
        .field_by_name("kind")
        .expect("Playbook.kind exists");
    assert_eq!(kind.number, 7);
    assert_eq!(kind.kind, ScalarKind::Enum);

    let declared = schema()
        .enumeration("gp.v1.Playbook.Kind")
        .expect("the Kind enum is nested in Playbook");
    let spelled: Vec<(&str, i32)> = declared
        .values
        .iter()
        .map(|value| (value.name.as_str(), value.number))
        .collect();
    assert_eq!(
        spelled,
        vec![
            ("KIND_UNSPECIFIED", 0),
            ("PLAYBOOK", 1),
            ("TEMPLATE", 2),
            ("SAMPLE", 3),
        ]
    );
}

#[test]
fn every_reserved_number_is_still_reserved() {
    // A table test, as the acceptance asks: the whole reservation set, written
    // out as a golden, so a reservation cannot be dropped without the diff
    // saying so. Un-reserving is how a held field number turns into a silent
    // format break.
    let mut out = String::new();
    out.push_str("# Reserved field numbers and names in gp.v1 and gp.api.v1.\n");
    out.push_str("# Generated from crates/proto/src/generated/descriptor.binpb.\n");
    out.push_str("# Ranges are inclusive at both ends. A reservation is a promise:\n");
    out.push_str("# dropping one from this file is a WIRE_JSON break (AGENTS.md section 5).\n");

    let mut render = |full_name: &str, ranges: &[(i32, i32)], names: &[String]| {
        if ranges.is_empty() && names.is_empty() {
            return;
        }
        let _ignored = writeln!(out, "\n{full_name}");
        if !ranges.is_empty() {
            let spelled: Vec<String> = ranges
                .iter()
                .map(|(start, end)| {
                    if start == end {
                        start.to_string()
                    } else {
                        format!("{start}-{end}")
                    }
                })
                .collect();
            let _ignored = writeln!(out, "  numbers: {}", spelled.join(", "));
        }
        if !names.is_empty() {
            let _ignored = writeln!(out, "  names:   {}", names.join(", "));
        }
    };

    for message in schema().messages() {
        if message.full_name.starts_with("gp.") {
            render(
                &message.full_name,
                &message.reserved_ranges,
                &message.reserved_names,
            );
        }
    }
    for declared in schema().enums() {
        if declared.full_name.starts_with("gp.") {
            render(
                &declared.full_name,
                &declared.reserved_ranges,
                &declared.reserved_names,
            );
        }
    }

    write_actual("reserved.txt", &out);
    assert_same("reserved.txt", &read_expected("reserved.txt"), &out);
}

// ---------------------------------------------------------------------------
// The gateway's scope table and wire casing
// ---------------------------------------------------------------------------

#[test]
fn every_method_declares_a_scope() {
    let declared = schema()
        .enumeration("gp.api.v1.Method")
        .expect("the Method enum is in the schema");
    let mut rows: Vec<(String, String)> = Vec::new();
    for value in &declared.values {
        if value.number == 0 {
            continue;
        }
        let method = Method::try_from(value.number).expect("a generated Method value");
        let found = scope::required_scope(method).unwrap_or_else(|| {
            panic!(
                "{} carries no [(required_scope)] annotation in gateway.proto",
                value.name
            )
        });
        rows.push((
            scope::wire_name("gp.api.v1.Method", &value.name),
            scope::wire_name("gp.api.v1.Scope", found.as_str_name()),
        ));
    }

    let mut out = String::new();
    out.push_str("# Seat Gateway methods and the scope each one needs.\n");
    out.push_str("# Generated from the [(required_scope)] annotations in\n");
    out.push_str("# proto/gp/api/v1/gateway.proto: this file is a view of the schema,\n");
    out.push_str("# never a second table to keep in step.\n");
    out.push_str("# Both columns are the JSON-RPC wire spelling (decisions-log item 80).\n\n");
    for (method, needed) in &rows {
        let _ignored = writeln!(out, "{method:<24} {needed}");
    }

    write_actual("method-scopes.txt", &out);
    assert_same(
        "method-scopes.txt",
        &read_expected("method-scopes.txt"),
        &out,
    );
}

#[test]
fn a_seat_scope_is_never_spectate_nofog() {
    // Spec section 12's token invariant, as far as the schema can carry it: no
    // method is gated on spectate.nofog, because fog is a per-match
    // server-side policy and not something a seat asks for.
    let declared = schema()
        .enumeration("gp.api.v1.Method")
        .expect("the Method enum is in the schema");
    for value in &declared.values {
        if value.number == 0 {
            continue;
        }
        let method = Method::try_from(value.number).expect("a generated Method value");
        assert_ne!(
            scope::required_scope(method),
            Some(Scope::SpectateNofog),
            "{} is gated on spectate.nofog, which no seat token can ever hold",
            value.name
        );
    }
}

#[test]
fn enum_params_travel_as_lower_case_strings() {
    // Decisions-log item 80, and spec section 12's own worked example:
    // verify_plan{depth:"quick"}.
    assert_eq!(
        scope::wire_name("gp.api.v1.VerifyPlan.Depth", "QUICK"),
        "quick"
    );
    assert_eq!(
        scope::wire_name("gp.api.v1.VerifyPlan.Depth", "FULL"),
        "full"
    );
    assert_eq!(
        scope::wire_name("gp.api.v1.ReadOptions.Detail", "STANDARD"),
        "standard"
    );
    // The scope names are the one place a `_` becomes a `.`, because spec
    // section 12 spells them plan.submit and spectate.nofog.
    assert_eq!(
        scope::wire_name("gp.api.v1.Scope", "SCOPE_PLAN_SUBMIT"),
        "plan.submit"
    );
    assert_eq!(
        scope::wire_name("gp.api.v1.Scope", "SCOPE_SPECTATE_NOFOG"),
        "spectate.nofog"
    );

    // And back again, for every value of every enum the gateway exposes.
    for name in [
        "gp.api.v1.Scope",
        "gp.api.v1.VerifyPlan.Depth",
        "gp.api.v1.ReadOptions.Detail",
        "gp.api.v1.Method",
    ] {
        let declared = schema().enumeration(name).expect("in the schema");
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for value in &declared.values {
            let wire = scope::wire_name(name, &value.name);
            assert_eq!(
                scope::from_wire_name(name, &wire).as_deref(),
                Some(value.name.as_str()),
                "{name}: `{wire}` did not translate back"
            );
            assert!(
                seen.insert(wire.clone(), value.name.clone()).is_none(),
                "{name}: two values share the wire spelling `{wire}`"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The rules table
// ---------------------------------------------------------------------------

#[test]
fn the_rules_table_is_in_canonical_form() {
    let path = workspace_root().join("rules").join("rules.v1.json");
    let text = fs::read_to_string(&path).expect("reading rules/rules.v1.json");
    let canonical = json::canonicalise("gp.v1.RulesTable", &text).expect("the rules table decodes");
    write_actual("rules.v1.json", &canonical);
    assert_same("rules.v1.json", &read_expected("rules.v1.json"), &canonical);
    assert_same("rules/rules.v1.json on disk", &text, &canonical);
}

/// The committed table, decoded. A plain helper rather than an inline read in
/// each test, because six tests below read the same file.
fn committed_rules_table() -> RulesTable {
    let path = workspace_root().join("rules").join("rules.v1.json");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    json::decode(&text).unwrap_or_else(|error| panic!("the rules table decodes: {error:?}"))
}

#[test]
fn the_rules_table_carries_the_numbers_the_decisions_log_fixed() {
    let table = committed_rules_table();

    let locomotion = table.locomotion.expect("the locomotion block");
    assert_eq!(locomotion.step_cost_cardinal, 10, "item 59");
    assert_eq!(locomotion.step_cost_diagonal, 14, "item 59");
    assert_eq!(locomotion.climb_surcharge, 4, "item 59");
    assert_eq!(locomotion.move_cost_per_tick, 3, "item 59");
    assert_eq!(locomotion.repath_cap_per_tick, 16, "item 69");
    assert_eq!(locomotion.hpa_cluster_voxels, 32, "item 58");
    assert_eq!(
        (
            locomotion.fog_cost_numerator,
            locomotion.fog_cost_denominator
        ),
        (3, 2),
        "item 61"
    );

    let matched = table.r#match.expect("the match block");
    assert_eq!(
        matched.segment_lengths_ms,
        vec![180_000, 300_000, 480_000],
        "item 68: the 3 / 5 / 8 ladder"
    );

    let mesher = table.mesher.expect("the mesher block");
    assert_eq!(mesher.surfaces_per_frame, 4, "item 54: K");
    assert_eq!(mesher.bytes_per_frame, 512 * 1024, "item 54: B");

    let interface = table.interface_times.expect("the interface times");
    assert_eq!(interface.visit_handshake_ms, 1_500, "spec section 5");
    assert_eq!(interface.switch_mandate_ms, 8_000, "spec section 5");
    assert_eq!(interface.recycle_ms, 10_000, "spec section 5");
    assert_eq!(interface.place_beacon_deploy_ms, 12_000, "spec section 5");
}

/// One unit kind's four numbers, in the order item 90 writes them:
/// `$` cost / HP / draw kW / cost per second.
fn unit(kind: Option<rules_table::UnitKind>, name: &str) -> (u32, u32, u32, u32) {
    let kind = kind.unwrap_or_else(|| panic!("the {name} row"));
    (
        kind.cost_dollars,
        kind.hp,
        kind.draw_kw,
        kind.cost_per_second,
    )
}

/// One structure kind's three numbers: `$` cost / HP / draw kW.
fn structure(kind: Option<rules_table::StructureKind>, name: &str) -> (u32, u32, u32) {
    let kind = kind.unwrap_or_else(|| panic!("the {name} row"));
    (kind.cost_dollars, kind.hp, kind.draw_kw)
}

/// A `ByRichness` row as lean / standard / rich.
fn by_richness(row: Option<ByRichness>, name: &str) -> (u32, u32, u32) {
    let row = row.unwrap_or_else(|| panic!("the {name} row"));
    (row.lean, row.standard, row.rich)
}

// Item 90's whole point is that "the numbers below are the numbers, so no task
// writes its own". Neither of the other two guards can tell a typo from a
// decision: `tests/golden/proto/expected.rules.v1.json` is blessed FROM
// `rules/rules.v1.json`, and `rules_hash` re-pins whatever that file says. The
// three tests below are what tie revision 3's rows to the log entries that
// fixed them, so a value that moves without a decision behind it goes red here
// first. They are split by block only to stay under clippy's line limit.

#[test]
fn the_rules_table_carries_item_90s_timing_and_economy_numbers() {
    let table = committed_rules_table();

    let matched = table.r#match.expect("the match block");
    assert_eq!(
        matched.decision_tick_ms, 250,
        "item 90: five sim ticks at 20 Hz"
    );

    let locomotion = table.locomotion.expect("the locomotion block");
    assert_eq!(locomotion.commander_cost_per_second, 10, "item 90");
    assert_eq!(locomotion.drone_cost_per_second, 10, "item 90");
    assert_eq!(locomotion.raider_cost_per_second, 12, "item 90");
    assert_eq!(locomotion.scout_cost_per_second, 20, "item 90");

    let economy = table.economy.expect("the economy block");
    assert_eq!(economy.bmi_dollars, 100, "item 90");
    assert_eq!(economy.starting_bmi_multiplier, 2, "item 90");
    assert_eq!(economy.scaling_last_place_bonus_percent, 10, "item 90");
    assert_eq!(economy.scaling_leader_malus_percent, 5, "item 90");
    assert_eq!(economy.award_fund_percent_of_bmi, 50, "item 90");
    assert_eq!(economy.recycle_refund_percent, 50, "item 90");
    assert_eq!(economy.salvage_percent, 25, "item 90");
    assert_eq!(economy.backlog_threshold_per_drone, 2, "item 90");
    assert_eq!(
        by_richness(economy.ore_yield_per_voxel_dollars, "ore yield"),
        (2, 4, 8),
        "item 90"
    );
    assert_eq!(economy.seam_voxels, 150, "item 90");
    assert_eq!(economy.mining_ms_per_voxel, 2_000, "item 90");

    let power = table.power.expect("the power block");
    assert_eq!(power.core_surplus_kw, 10, "item 90");
    assert_eq!(
        by_richness(power.generator_output_kw, "generator output"),
        (20, 30, 40),
        "item 90"
    );
    assert_eq!(power.kw_per_unit, 1, "item 91");
    assert_eq!(power.reserve_percent, 40, "item 91");
    assert_eq!(power.map_ceiling_kw, 190, "item 91");
    assert_eq!(power.revive_margin_kw, 2, "item 90");
    assert_eq!(power.beacon_base_draw_kw, 2, "item 90");
}

#[test]
fn the_rules_table_carries_item_90s_commander_beacon_and_map_numbers() {
    let table = committed_rules_table();

    let commander = table.commander.expect("the commander block");
    assert_eq!(commander.hp, 300, "item 90");
    assert_eq!(commander.cost_per_second, 10, "item 90: 1.0 voxels/s");
    assert_eq!(commander.arrive_radius_voxels, 2, "item 90");
    assert_eq!(commander.placement_range_voxels, 12, "item 90");
    assert_eq!(commander.interface_range_voxels, 4, "item 90, item 11");

    let beacon = table.beacon.expect("the beacon block");
    assert_eq!(beacon.sphere_radius_voxels, 24, "item 90, item 11");
    assert_eq!(beacon.core_hp, 3_000, "item 90");

    let map = table.map.expect("the map block");
    assert_eq!(
        (map.size_x, map.size_y, map.size_z),
        (384, 384, 64),
        "item 90: twelve chunks square, two high"
    );
    assert_eq!(map.spawn_zones, 3, "item 90");
    assert_eq!(map.spawn_zone_radius_voxels, 24, "item 90");
    assert_eq!(
        map.start_vent_richness,
        i32::from(Richness::Lean),
        "item 90"
    );
    assert_eq!(
        (map.vent_min_distance_voxels, map.vent_max_distance_voxels),
        (28, 44),
        "item 90"
    );
    assert_eq!(
        map.start_seam_richness,
        i32::from(Richness::Standard),
        "item 90"
    );
    assert_eq!(
        (map.seam_min_distance_voxels, map.seam_max_distance_voxels),
        (8, 20),
        "item 90"
    );
    assert_eq!(map.contested_standard_vents, 2, "item 90");
    assert_eq!(map.contested_rich_vents, 1, "item 90");
    assert_eq!(map.contested_rich_seams, 3, "item 90");
    assert_eq!(
        (
            map.spawn_separation_pushes_numerator,
            map.spawn_separation_pushes_denominator
        ),
        (3, 2),
        "item 90: 3/2 early Pushes of raider travel"
    );
}

#[test]
fn the_rules_table_carries_item_90s_unit_structure_and_verifier_numbers() {
    let table = committed_rules_table();

    let units = table.units.expect("the units block");
    assert_eq!(
        unit(units.build_drone, "build drone"),
        (20, 100, 1, 10),
        "item 90"
    );
    assert_eq!(
        unit(units.mining_drone, "mining drone"),
        (20, 100, 1, 10),
        "item 90"
    );
    assert_eq!(
        unit(units.repair_drone, "repair-reclaim drone"),
        (25, 100, 1, 10),
        "item 90"
    );
    assert_eq!(unit(units.raider, "raider"), (30, 120, 1, 12), "item 90");
    assert_eq!(unit(units.scout, "scout"), (10, 60, 1, 20), "item 90");
    assert_eq!(
        units.starting_build_drones, 2,
        "item 95: two starting build drones"
    );
    assert_eq!(
        units.starting_mining_drones, 1,
        "item 95: one starting mining drone"
    );

    let structures = table.structures.expect("the structures block");
    assert_eq!(
        structure(structures.beacon, "beacon"),
        (60, 800, 2),
        "item 90"
    );
    assert_eq!(
        structure(structures.generator, "generator"),
        (80, 600, 0),
        "item 90: the Generator supplies, so it draws nothing"
    );
    assert_eq!(
        structure(structures.autocannon, "autocannon"),
        (60, 500, 2),
        "item 90"
    );
    assert_eq!(
        structure(structures.mortar, "mortar"),
        (90, 400, 3),
        "item 90"
    );
    assert_eq!(
        structure(structures.survey_post, "survey post"),
        (30, 200, 1),
        "item 90"
    );
    assert_eq!(
        structure(structures.resonance_spire, "Resonance Spire"),
        (120, 500, 3),
        "item 90"
    );
    assert_eq!(structures.wall_cost_per_voxel, 1, "item 90: per voxel");
    assert_eq!(structures.demolition_charge_cost_dollars, 15, "item 90");

    let verifier = table.verifier.expect("the verifier block");
    assert_eq!(verifier.size_budget_units, 128, "item 94");
    assert_eq!(verifier.handler_cooldown_min_ms, 5_000, "item 90");
    assert_eq!(verifier.max_fires_max, 8, "item 90");
    assert_eq!(verifier.notebook_max_chars, 4_000, "item 90");
    assert_eq!(verifier.reach_memory_ms, 180_000, "item 90: S2/S3");
}

/// Revision 4's rows (S1's first contract pull request): the Lull lengths item
/// 127 (2) ruled, and the two rows S1's plan's decisions 10 and 13 made of the
/// sim's named constants, at those constants' values, so that the table can
/// carry them without moving a chain.
#[test]
fn the_rules_table_carries_s1s_first_contract_rows() {
    // Revision 4's rows. The revision itself is the newest revision's test's
    // to assert (`the_rules_table_carries_s2s_rows`).
    let table = committed_rules_table();

    let matched = table.r#match.expect("the match block");
    assert_eq!(
        matched.first_lull_ms, 600_000,
        "item 127 (2): the spec's ten-minute first Lull"
    );
    assert_eq!(
        matched.lull_ms, 300_000,
        "item 127 (2): the spec's five-minute later Lulls, re-ruling D-01's 180 000"
    );

    let structures = table.structures.expect("the structures block");
    assert_eq!(
        structures.build_hp_per_second, 60,
        "S1-24: the row the sim reads at load (`RulesTable::build_hp_per_tick`), at the \
         value of the constant it replaced"
    );

    let economy = table.economy.expect("the economy block");
    assert_eq!(
        economy.mining_carry_voxels, 16,
        "S1-25: the row the sim reads at load (`RulesTable::mining_carry_voxels`), at the \
         value of the constant it replaced"
    );
}

/// A weapon's numbers as (range, damage, cooldown).
fn gun(weapon: Option<rules_table::Weapon>, name: &str) -> (u32, u32, i32) {
    let weapon = weapon.unwrap_or_else(|| panic!("the {name} weapon"));
    (weapon.range_voxels, weapon.damage_hp, weapon.cooldown_ms)
}

/// Revision 5: S2's rows (S2's plan, task `con3`). The rows that replace a
/// constant hold the constant's value, and nothing read the others then, so
/// no chain moved for them. Revision 6 (`tune2`) set decision 17's vision
/// proposals.
#[test]
fn the_rules_table_carries_s2s_rows() {
    let table = committed_rules_table();
    let locomotion = table.locomotion.expect("the locomotion block");
    assert_eq!(
        locomotion.headroom_voxels, 2,
        "S2-05: the sim's HEADROOM_VOXELS"
    );

    let units = table.units.expect("the units block");
    let structures = table.structures.expect("the structures block");
    // Decision 17's vision proposals (revision 6), with the scout's moved
    // from 24 to 28 by revision 8 so that it sights a core from outside the
    // core gun's range; a beacon, which sees by its sphere, and the resonance
    // spire, for which decision 17 proposes nothing, keep the scouts' old
    // constant of 8 (S1-34).
    let unit_kinds = [
        ("build_drone", units.build_drone, 8),
        ("mining_drone", units.mining_drone, 8),
        ("repair_drone", units.repair_drone, 8),
        ("raider", units.raider, 12),
        ("scout", units.scout, 28),
    ];
    let structure_kinds = [
        ("beacon", structures.beacon, 8),
        ("generator", structures.generator, 8),
        ("autocannon", structures.autocannon, 20),
        ("mortar", structures.mortar, 12),
        ("survey_post", structures.survey_post, 8),
        ("resonance_spire", structures.resonance_spire, 8),
    ];

    for (name, kind, vision) in unit_kinds {
        let kind = kind.unwrap_or_else(|| panic!("the {name} row"));
        assert_eq!(
            kind.vision_radius_voxels, vision,
            "decision 17: units.{name}"
        );
        assert_eq!(
            kind.weapon.is_some(),
            name == "raider",
            "units.{name}: only the raider is armed"
        );
    }
    for (name, kind, vision) in structure_kinds {
        let kind = kind.unwrap_or_else(|| panic!("the {name} row"));
        assert_eq!(
            kind.vision_radius_voxels, vision,
            "decision 17: structures.{name}"
        );
        assert_eq!(
            kind.weapon.is_some(),
            name == "autocannon" || name == "mortar",
            "structures.{name}: only the autocannon and the mortar are armed"
        );
    }
    let commander = table.commander.expect("the commander block");
    assert_eq!(
        commander.vision_radius_voxels, 10,
        "decision 17: the commander"
    );

    // The weapons, at decision 17's proposals. Only the mortar fires a shell;
    // the rest fire directly, landing in the tick they are dealt (E2).
    let raider = units.raider.and_then(|kind| kind.weapon);
    let autocannon = structures.autocannon.and_then(|kind| kind.weapon);
    let core = table.beacon.and_then(|beacon| beacon.core_weapon);
    assert_eq!(gun(raider, "raider"), (4, 8, 500));
    assert_eq!(gun(autocannon, "autocannon"), (20, 12, 250));
    assert_eq!(gun(core, "core"), (24, 12, 250));
    for (name, weapon) in [
        ("raider", raider),
        ("autocannon", autocannon),
        ("core", core),
    ] {
        assert_eq!(
            weapon.and_then(|weapon| weapon.projectile),
            None,
            "the {name} fires directly"
        );
    }
    let mortar = structures.mortar.and_then(|kind| kind.weapon);
    assert_eq!(gun(mortar, "mortar"), (40, 60, 4_000));
    let shell = mortar
        .and_then(|weapon| weapon.projectile)
        .expect("the mortar fires a shell");
    assert_eq!(
        (
            shell.speed_voxels_per_second,
            shell.splash_radius_voxels,
            shell.crater_radius_voxels
        ),
        (8, 3, 2)
    );
}

/// Revision 5's new blocks, none of which anything reads yet.
#[test]
fn the_rules_table_carries_s2s_new_blocks() {
    let table = committed_rules_table();
    let combat = table.combat.expect("the combat block");
    assert_eq!(
        (
            combat.under_attack_window_ms,
            combat.threat_step_cost_multiplier,
            combat.charge_radius_voxels,
            combat.charge_fuse_ms,
            combat.repair_hp_per_second,
            combat.terraform_ms_per_voxel,
        ),
        (10_000, 4, 4, 5_000, 20, 1_000),
        "decision 17's proposals"
    );
    assert_eq!(
        table.defend.expect("the defend block").picket_radius_voxels,
        6,
        "spec section 19's picket radius, at decision 17's proposal"
    );
    let collapse = table.collapse.expect("the collapse block");
    assert_eq!(
        (
            collapse.max_region_voxels,
            collapse.fall_damage_hp,
            collapse.max_visits_per_tick
        ),
        (4_096, 100, 16_384),
        "decision 11's proposals"
    );

    let materials = table.materials.expect("the materials block");
    let blast = materials.blast_levels.expect("the blast levels");
    assert_eq!(
        (blast.dirt, blast.stone, blast.ore, blast.vent),
        (1, 2, 1, 1),
        "decision 10's proposal"
    );
    for (name, levels) in [
        ("dirt", blast.dirt),
        ("stone", blast.stone),
        ("ore", blast.ore),
        ("vent", blast.vent),
    ] {
        assert!(
            (1..=3).contains(&levels),
            "materials.blast_levels.{name} is outside the catalogue's 1 to 3 (E14)"
        );
    }
    assert_eq!(materials.wall_min_height_voxels, 2, "decision 40");
    assert_eq!(
        materials.bedrock_layers_voxels, 1,
        "E14's proposal: never 0, because the support rule needs a floor"
    );
}

#[test]
fn the_rules_table_carries_s3s_rows() {
    let table = committed_rules_table();
    assert_eq!(
        table.revision, 28,
        "rules.proto: `revision` is bumped whenever a value changes; revision 7 added S3's rows, revision 8 the Spire's build time (and moved the scout's vision), revision 9 S4's slice 1 rows, revision 10 the structure recycle's time, revision 11 S4's slice 2 rows, revision 12 S4's slice 3 rows, revision 13 the mark's time, revision 14 the stood-down guns' draw, revision 15 the underwrite's time, revision 16 M5's study rows, revision 17 the clear line's width, revision 18 the kin tag's price and time, revision 19 the strips' times, revision 20 what a stripped machine adds to a scan, revision 21 M7's heights and sensing rows, revision 22 the kin line's second step, revision 23 the Sensor Spire's rows, revision 24 the Radio Mast's rows, revision 25 M8's hearing rows, revision 26 the Radio Mast's height, revision 27 how far a guard goes to look, and revision 28 the air's rows"
    );
    // Revision 23 (M7's `sense1d-contract`; `sensing.md`, section 6): the
    // Sensor Spire starts at the Resonance Spire's own row and build time, and
    // its pulse at 48 voxels and 60 s.
    let built = table.structures.as_ref().expect("the structures block");
    let spire = built.sensor_spire.as_ref().expect("the Sensor Spire's row");
    assert_eq!((spire.cost_dollars, spire.hp, spire.draw_kw), (120, 500, 3));
    assert_eq!(built.sensor_spire.as_ref(), built.resonance_spire.as_ref());
    assert_eq!(built.sensor_spire_build_ms, built.resonance_spire_build_ms);
    assert_eq!(built.sensor_spire_pulse_radius_voxels, 48);
    assert_eq!(built.sensor_spire_pulse_period_ms, 60_000);
    // Revision 24 (M8's `mast0`): the Radio Mast starts there too.
    let mut mast = built.radio_mast.expect("the Radio Mast's row");
    // All but its height, which is its own from revision 26.
    (mast.eye_height_voxels, mast.top_height_voxels) = (1, 1);
    assert_eq!(Some(&mast), built.resonance_spire.as_ref());
    assert_eq!(built.radio_mast_build_ms, built.resonance_spire_build_ms);
    // Revision 20 (M6's `tamp1`; decisions-log item 341): what each stripped
    // machine a scan has to mend adds to it.
    let scan = table.scan.as_ref().expect("the scan block");
    assert_eq!((scan.base_ms, scan.per_stripped_ms), (3_000, 2_000));
    // Revision 19 (M6's `tamp0`; decisions-log item 339): how long a
    // commander works to strip an enemy's machine, and its whole Stake by
    // grade.
    let tamper = table.tamper.as_ref().expect("the tamper block");
    assert_eq!(tamper.strip_machine_ms, 8_000);
    assert_eq!(
        tamper
            .strip_core_ms
            .as_ref()
            .map(|core| (core.unkeyed, core.vouched, core.commissioned)),
        Some((20_000, 30_000, 40_000))
    );
    // Revision 18 (M5's `study1k`; decisions-log item 326): the kin tag's
    // part price and its row's time.
    assert_eq!(
        table.units.as_ref().map(|units| units.kin_tag_cost_dollars),
        Some(5)
    );
    assert_eq!(
        table
            .interface_times
            .as_ref()
            .map(|times| times.set_kin_tag_ms),
        Some(1_500)
    );
    // Revision 17 (M5's `study1`; decisions-log item 325): the clear line.
    assert_eq!(
        table.study.as_ref().map(|study| study.clear_line_voxels),
        Some(2)
    );
    // Revision 16 (M5's `study0`; decisions-log item 324 (3)): the Proving
    // House, the study block in milliseconds and the scan's time.
    let house = table
        .structures
        .as_ref()
        .expect("structures")
        .proving_house
        .expect("the Proving House's row");
    assert_eq!(house.cost_dollars, 300);
    let study = table.study.as_ref().expect("the study block");
    assert_eq!(study.ramp_after_ms, [0, 60_000, 180_000, 480_000]);
    assert_eq!(study.ramp_pace, [1, 2, 3, 4]);
    assert_eq!(study.judgement_thresholds, [4800, 7200, 14_400, 21_600]);
    // Revision 22 (M7's `sense1b2-marks`): the line's second step.
    assert_eq!(study.kin_thresholds, [7200, 14_400]);
    assert_eq!(table.scan.as_ref().expect("the scan block").base_ms, 3000);
    // Revision 15 (M4's `sur0`; decisions-log item 314 (2)): the underwrite
    // press, priced as the vouch is.
    assert_eq!(
        table
            .interface_times
            .as_ref()
            .expect("interface times")
            .press_underwrite_ms,
        3000
    );
    // Revision 14 (M3; decisions-log item 302 (9)): a stood-down gun's draw,
    // on the two guns that draw from the grid, and on no other kind.
    let structures = table.structures.as_ref().expect("the structures block");
    let idle = |row: Option<&rules_table::StructureKind>| row.expect("the kind's row").idle_draw_kw;
    assert_eq!(idle(structures.mortar.as_ref()), Some(1));
    assert_eq!(idle(structures.sentry.as_ref()), Some(1));
    assert_eq!(idle(structures.autocannon.as_ref()), None);

    let pathing = table.pathing.expect("the pathing block");
    assert_eq!(
        (pathing.long_run, pathing.smooth_lookahead),
        (6, 16),
        "S3-10: the sim's LONG_RUN and SMOOTH_LOOKAHEAD, at their own values"
    );
    assert_eq!(
        table.combat.expect("the combat block").charge_damage_hp,
        60,
        "item 151 (2) (c) (3): proposed at the mortar's splash damage"
    );
    let structures = table.structures.expect("the structures block");
    assert_eq!(
        structures.resonance_spire_sphere_bonus_voxels, 12,
        "S3's plan, decision 6: 24 to 36"
    );
    assert_eq!(
        structures.resonance_spire_build_ms, 60_000,
        "spec section 8's about 60 s: the sim's old SPIRE_BUILD, at its own value (S3's `tune3`)"
    );
    assert_eq!(
        table.licences.expect("the licences block").resonance_vents,
        2,
        "spec section 8: Generators on 2 vents"
    );
}

#[test]
fn the_rules_table_carries_slice_ones_rows() {
    // S4's plan, step 2 (decisions-log item 237): the install row's time, the
    // Sentry, and the owner's answer to item 229's point 70.
    let table = committed_rules_table();
    assert_eq!(
        table
            .interface_times
            .expect("the interface times block")
            .install_rote_ms,
        4_000,
        "between adding a Build target (2.5 s) and queueing a structure (5 s)"
    );
    let structures = table.structures.expect("the structures block");
    let sentry = structures.sentry.expect("the Sentry's row");
    let autocannon = structures.autocannon.expect("the autocannon's row");
    assert_eq!(
        (
            sentry.cost_dollars,
            sentry.hp,
            sentry.draw_kw,
            sentry.vision_radius_voxels
        ),
        (50, 400, 2, 16),
        "holdfast.md, section 12: the cheap tower"
    );
    let gun = sentry.weapon.expect("the Sentry's gun");
    let cannon = autocannon.weapon.expect("the autocannon's gun");
    assert_eq!(
        (gun.range_voxels, gun.damage_hp, gun.cooldown_ms),
        (16, cannon.damage_hp, cannon.cooldown_ms),
        "the autocannon's gun at a shorter reach"
    );
    assert!(
        gun.range_voxels < cannon.range_voxels,
        "a shorter reach than the autocannon's {}",
        cannon.range_voxels
    );
    assert_eq!(
        sentry.vision_radius_voxels, gun.range_voxels,
        "the arc is a quarter-circle out to the gun's range, so the tower sees what it can hit"
    );
    assert!(
        !structures.sentry_fires_on_own_keybearer,
        "item 229, point 70, the owner's answer: a Sentry never fires on its own seat's Keybearer"
    );
}

#[test]
fn the_rules_table_carries_slice_twos_rows() {
    // S4's plan, step 3 (decisions-log item 259): the vouch press's time, the
    // Sentry's challenge, and the first round's default match setting, which
    // the owner ruled for a standard match (item 229, point 58).
    let table = committed_rules_table();
    let times = table.interface_times.expect("the interface times block");
    assert_eq!(times.press_vouch_ms, 3_000, "holdfast.md: a few seconds");
    assert!(
        times.press_vouch_ms < times.install_rote_ms,
        "a press is quicker than handing over a rote"
    );
    let structures = table.structures.expect("the structures block");
    assert_eq!(structures.sentry_challenge_ms, 1_000);
    assert_eq!(
        structures.sentry_challenge_ms % 50,
        0,
        "a whole number of ticks, as the sim loads it"
    );
    let first_round = table.r#match.expect("the match block").first_round;
    assert_eq!(
        first_round,
        i32::from(pharmakos_proto::gp::v1::rules_table::r#match::FirstRound::ColdStart),
        "point 58: a standard match plays Cold start"
    );
}

#[test]
fn point_seventys_row_is_omitted_from_the_table_and_ruled_in_the_readme() {
    // False is proto3's default, so canonical JSON leaves the key out; the
    // other answer is the key written `true`. The README's line says the row
    // is ruled, where the two tuning rows beside it are marked PLACEHOLDERs.
    let text = fs::read_to_string(workspace_root().join("rules").join("rules.v1.json"))
        .expect("reading rules/rules.v1.json");
    assert!(
        !text.contains("\"sentry_fires_on_own_keybearer\""),
        "canonical JSON omits a false bool"
    );
    let readme = fs::read_to_string(workspace_root().join("rules").join("README.md"))
        .expect("reading rules/README.md");
    let line = |opening: &str| {
        readme
            .lines()
            .find(|line| line.starts_with(opening))
            .unwrap_or_else(|| panic!("rules/README.md has no table row opening {opening}"))
            .to_owned()
    };
    for opening in [
        "| `interface_times.install_rote_ms` 4000 |",
        "| `structures.sentry` 50 / 400 / 2, sight 16, gun 16 / 12 / 250 |",
    ] {
        assert!(
            line(opening).contains("**PLACEHOLDER**"),
            "rules/README.md's line opening {opening} is not marked a PLACEHOLDER"
        );
    }
    let ruled = line("| `structures.sentry_fires_on_own_keybearer` false (omitted) |");
    assert!(
        ruled.contains("Ruled, not a placeholder") && !ruled.contains("**PLACEHOLDER**"),
        "point 70 is the owner's ruling, not a guess"
    );
}

/// The structure recycle's time, the owner's 2.5 s of 2026-11-29
/// (decisions-log item 249), in the table and ruled in the README.
#[test]
fn the_structure_recycles_row_is_the_owners_and_ruled_in_the_readme() {
    let times = committed_rules_table()
        .interface_times
        .expect("the interface_times block");
    assert_eq!(
        times.recycle_structure_ms, 2_500,
        "decisions-log item 249: the owner's 2.5 s"
    );
    let readme = fs::read_to_string(workspace_root().join("rules").join("README.md"))
        .expect("reading rules/README.md");
    let opening = "| `interface_times.recycle_structure_ms` 2500 |";
    let line = readme
        .lines()
        .find(|line| line.starts_with(opening))
        .unwrap_or_else(|| panic!("rules/README.md has no table row opening {opening}"));
    assert!(
        line.contains("Ruled, not a placeholder") && !line.contains("**PLACEHOLDER**"),
        "the 2.5 s is the owner's answer, not a guess"
    );
}

#[test]
fn the_rules_table_carries_m7s_rows() {
    // Revision 21 (M7's `sense0`; decisions-log item 352): each kind's eye
    // and top heights, and the sensing block.
    let table = committed_rules_table();
    let units = table.units.as_ref().expect("the units block");
    let scout = units.scout.as_ref().expect("the scout's row");
    assert_eq!((scout.eye_height_voxels, scout.top_height_voxels), (1, 1));
    let structures = table.structures.as_ref().expect("the structures block");
    let sentry = structures.sentry.as_ref().expect("the Sentry's row");
    assert_eq!((sentry.eye_height_voxels, sentry.top_height_voxels), (3, 3));
    let commander = table.commander.as_ref().expect("the commander block");
    assert_eq!(
        (commander.eye_height_voxels, commander.top_height_voxels),
        (1, 1)
    );
    let sensing = table.sensing.as_ref().expect("the sensing block");
    assert_eq!(
        (
            sensing.group_room_per_stake,
            sensing.unit_room,
            sensing.unit_strike_off_ms,
            sensing.ground_clusters_per_tick,
            sensing.surprise_searches_per_tick,
            sensing.shut_in_wait_ms,
            sensing.news_room,
            sensing.unit_ground_room,
            sensing.group_ground_room,
        ),
        (160, 32, 60_000, 2, 1, 10_000, 8, 64, 256)
    );
}

#[test]
fn a_mast_stands_twelve_high_to_see_and_to_be_seen() {
    // Revision 26 (M8's `voice0`).
    let structures = committed_rules_table()
        .structures
        .expect("the structures block");
    let mast = structures.radio_mast.expect("the Mast's row");
    assert_eq!((mast.eye_height_voxels, mast.top_height_voxels), (12, 12));
}

#[test]
fn a_guard_goes_a_base_sphere_past_its_own_to_look() {
    // Revision 27 (M8's `ears4`; `sensing.md`, section 3.6).
    let defend = committed_rules_table().defend.expect("the defend block");
    assert_eq!(defend.look_past_sphere_voxels, 24);
}

#[test]
fn the_rules_table_carries_the_airs_rows() {
    // Revision 28 (M8's `voice2a`; `m8-plan-voices.md`, section 3).
    let table = committed_rules_table();
    let licences = table.licences.expect("the licences block");
    assert_eq!(licences.radio_mast_beacons, 3, "spec section 8");
    let times = table.interface_times.expect("the interface times");
    assert_eq!(
        (
            times.press_key_ms,
            times.press_key_beat_ms,
            times.set_say_ms
        ),
        (3000, 50, 2500)
    );
    let radio = table.radio.expect("the radio block");
    assert_eq!(
        (
            radio.murmur_reach_voxels,
            radio.shout_reach_voxels,
            radio.beat_ms,
            radio.page_beats,
            radio.items_a_call,
        ),
        (48, 192, 15_000, vec![16, 32, 64], 5)
    );
    assert_eq!(
        (
            radio.unit_voice_room,
            radio.group_voice_room,
            radio.seat_voice_room,
            radio.call_log_room,
        ),
        (16, 64, 128, 128)
    );
}

#[test]
fn the_rules_table_carries_the_hearing_rows() {
    // Revision 25 (M8's `ears1`; `sensing.md`, section 3.6).
    let sensing = committed_rules_table().sensing.expect("the sensing block");
    assert_eq!(
        (
            sensing.gunfire_reach_voxels,
            sensing.gunfire_silence_ms,
            sensing.gunfire_anew_ms,
            sensing.ear_memory_ms,
            sensing.unit_ear_room,
            sensing.group_ear_room,
            sensing.seat_ear_room,
            sensing.ear_tight_squares,
        ),
        (96, 10_000, 60_000, 180_000, 16, 64, 128, 6)
    );
}

#[test]
fn the_unit_strike_off_row_is_the_owners_and_ruled_in_the_readme() {
    let sensing = committed_rules_table().sensing.expect("the sensing block");
    assert_eq!(
        sensing.unit_strike_off_ms, 60_000,
        "decisions-log item 351: the owner's minute"
    );
    let readme = fs::read_to_string(workspace_root().join("rules").join("README.md"))
        .expect("reading rules/README.md");
    let opening = "| `sensing.unit_strike_off_ms` 60000 |";
    let line = readme
        .lines()
        .find(|line| line.starts_with(opening))
        .unwrap_or_else(|| panic!("rules/README.md has no table row opening {opening}"));
    assert!(
        line.contains("Ruled, not a placeholder") && !line.contains("**PLACEHOLDER**"),
        "the minute is the owner's answer, not a guess"
    );
}

#[test]
fn the_spire_bonus_is_half_the_base_sphere() {
    // S3's plan, decision 6, ruled by decisions-log item 154 (4): "the sphere
    // grows by half its base radius", rounded down, because the row is whole
    // voxels. Nothing else keeps the ruling true when the base sphere is tuned.
    let table = committed_rules_table();
    let base = table.beacon.expect("the beacon block").sphere_radius_voxels;
    let bonus = table
        .structures
        .expect("the structures block")
        .resonance_spire_sphere_bonus_voxels;
    assert_eq!(
        base.checked_div(2),
        Some(bonus),
        "S3's plan, decision 6: structures.resonance_spire_sphere_bonus_voxels is half of \
         beacon.sphere_radius_voxels, rounded down. The base is {base} and the bonus is {bonus}: \
         set both in rules/rules.v1.json, or say in the pull request why the ruling changed"
    );
}

#[test]
fn every_s3_row_has_its_readme_line() {
    // S3's plan, `con5`'s acceptance: a row nobody can look up is a number
    // nobody can question. Each new row opens a line of the table in
    // rules/README.md under its full name, with its value, and is a marked
    // PLACEHOLDER there as it is in rules.proto.
    let readme = fs::read_to_string(workspace_root().join("rules").join("README.md"))
        .expect("reading rules/README.md");
    for row in [
        "pathing.long_run` 6",
        "pathing.smooth_lookahead` 16",
        "combat.charge_damage_hp` 60",
        "structures.resonance_spire_sphere_bonus_voxels` 12",
        "licences.resonance_vents` 2",
        "structures.resonance_spire_build_ms` 60000",
        // M7's Sensor Spire (revision 23).
        "structures.sensor_spire_build_ms` 60000",
        "structures.sensor_spire_pulse_radius_voxels` 48",
        "structures.sensor_spire_pulse_period_ms` 60000",
        // M8's Radio Mast (revision 24).
        "structures.radio_mast_build_ms` 60000",
    ] {
        let opening = format!("| `{row} |");
        let line = readme
            .lines()
            .find(|line| line.starts_with(&opening))
            .unwrap_or_else(|| panic!("rules/README.md has no table row opening {opening}"));
        assert!(
            line.contains("**PLACEHOLDER**"),
            "rules/README.md's line for `{row} is not marked a PLACEHOLDER"
        );
    }
}

#[test]
fn the_map_supply_adds_up_to_the_ceiling() {
    // Item 90 and item 91 state the sum out loud — three seats supply
    // 3 x 10 + 3 x 20 + 2 x 30 + 40 = 190 kW, exactly `map_ceiling_kw` — and
    // the map generator is sized against it. The sum is a PROPERTY of six
    // rows fixed in two different log entries, so a tuning PR that moves one
    // of them without the others goes red here with the arithmetic in hand.
    let table = committed_rules_table();
    let power = table.power.expect("the power block");
    let map = table.map.expect("the map block");
    let generator = power.generator_output_kw.expect("the generator output row");

    let cores = map.spawn_zones * power.core_surplus_kw;
    let start_vents = map.spawn_zones * generator.lean;
    let contested = map.contested_standard_vents * generator.standard
        + map.contested_rich_vents * generator.rich;

    assert_eq!(
        cores + start_vents + contested,
        power.map_ceiling_kw,
        "items 90 and 91: total supply at three seats is exactly the ceiling"
    );
}

#[test]
fn the_restated_rows_agree() {
    // Eleven numbers are stated in two places on purpose, because a reader of
    // the `units` or `structures` block should see a whole unit or a whole
    // building without cross-referencing `power` and `locomotion`. Nothing in
    // the schema makes a pair move together, and the two halves of a pair are
    // re-derived at DIFFERENT stages (item 90 moves the drone speed at S1 and
    // the raider's at S2; item 91 moves `kw_per_unit` at S2's exit), so a
    // tuner editing one side at its own stage is the expected case rather
    // than a hypothetical. This test is the only thing that catches it.
    //
    // rules/README.md names the same three families under "Where the numbers
    // come from"; keep the two in step.
    let table = committed_rules_table();
    let locomotion = table.locomotion.expect("the locomotion block");
    let power = table.power.expect("the power block");
    let commander = table.commander.expect("the commander block");
    let units = table.units.expect("the units block");
    let structures = table.structures.expect("the structures block");

    // 1. Draw per fielded unit: `power.kw_per_unit` is every kind's `draw_kw`.
    for (name, kind) in [
        ("build_drone", units.build_drone),
        ("mining_drone", units.mining_drone),
        ("repair_drone", units.repair_drone),
        ("raider", units.raider),
        ("scout", units.scout),
    ] {
        let kind = kind.unwrap_or_else(|| panic!("the {name} row"));
        assert_eq!(
            kind.draw_kw, power.kw_per_unit,
            "units.{name}.draw_kw restates power.kw_per_unit (item 91): move both or neither"
        );
    }

    // 2. A beacon's own draw, in `power` and in `structures`.
    let beacon = structures.beacon.expect("the beacon structure row");
    assert_eq!(
        beacon.draw_kw, power.beacon_base_draw_kw,
        "structures.beacon.draw_kw restates power.beacon_base_draw_kw (item 90)"
    );

    // 3. Walking speed, in `locomotion` and per kind. The three drone kinds
    //    share `drone_cost_per_second`; the commander is not a unit kind, so
    //    its row is in `commander` rather than in `units`.
    for (name, kind) in [
        ("build_drone", units.build_drone),
        ("mining_drone", units.mining_drone),
        ("repair_drone", units.repair_drone),
    ] {
        let kind = kind.unwrap_or_else(|| panic!("the {name} row"));
        assert_eq!(
            kind.cost_per_second, locomotion.drone_cost_per_second,
            "units.{name}.cost_per_second restates locomotion.drone_cost_per_second (item 90)"
        );
    }
    assert_eq!(
        units.raider.expect("the raider row").cost_per_second,
        locomotion.raider_cost_per_second,
        "units.raider.cost_per_second restates locomotion.raider_cost_per_second (item 90)"
    );
    assert_eq!(
        units.scout.expect("the scout row").cost_per_second,
        locomotion.scout_cost_per_second,
        "units.scout.cost_per_second restates locomotion.scout_cost_per_second (item 90)"
    );
    assert_eq!(
        commander.cost_per_second, locomotion.commander_cost_per_second,
        "commander.cost_per_second restates locomotion.commander_cost_per_second (item 90)"
    );
}

// ---------------------------------------------------------------------------
// The plan fingerprint
// ---------------------------------------------------------------------------

#[test]
fn the_fingerprint_is_taken_over_the_playbook_without_its_own_fingerprint() {
    let raw = fs::read_to_string(
        workspace_root()
            .join("examples")
            .join("playbooks")
            .join("expand_east.jsonc"),
    )
    .expect("reading the example playbook");
    let mut playbook: Playbook =
        json::decode(&strip_line_comments(&raw)).expect("the example decodes");

    let before = fingerprint::canonical_input(&playbook).expect("canonical input");
    if let Some(meta) = playbook.meta.as_mut() {
        meta.fingerprint = fingerprint::to_field(0x0123_4567_89ab_cdef);
    }
    let after = fingerprint::canonical_input(&playbook).expect("canonical input");
    assert_eq!(
        before, after,
        "a fingerprint already in the file must not change the bytes the next one is taken over"
    );

    // Eight bytes, big-endian, both ways.
    let field = fingerprint::to_field(0x0123_4567_89ab_cdef);
    assert_eq!(field.len(), 8);
    assert_eq!(field.first(), Some(&0x01));
    assert_eq!(fingerprint::from_field(&field), Some(0x0123_4567_89ab_cdef));
    assert_eq!(fingerprint::from_field(&[]), None);
    assert_eq!(fingerprint::from_field(&[0, 1, 2]), None);
}

// ---------------------------------------------------------------------------
// The generated tree, as source text
// ---------------------------------------------------------------------------

#[test]
fn the_generated_source_names_no_determinism_hazard() {
    // AGENTS.md section 4.9: an `#[allow]` on a determinism lint outside a
    // walled crate is a workaround wearing a disguise. crates/proto allows
    // `missing_docs` and `clippy::pedantic` over the generated tree; this test
    // is what makes that safe, because it checks the source text rather than
    // trusting the lint that was switched off.
    //
    // The spike lesson G2 and G3' both wrote down: copy the source-text test,
    // do not rely on the lint alone.
    let generated = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("generated");
    let files = [
        generated.join("gp").join("v1").join("gp.v1.rs"),
        generated
            .join("gp")
            .join("api")
            .join("v1")
            .join("gp.api.v1.rs"),
    ];
    let hazards = [
        "f32",
        "f64",
        "HashMap",
        "HashSet",
        "Instant",
        "SystemTime",
        "RandomState",
    ];
    for path in &files {
        let source = fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
        for line in source.lines() {
            let code = line.trim_start();
            // Doc comments carry the .proto prose, which is allowed to contain
            // the word "as" and anything else.
            if code.starts_with("//") {
                continue;
            }
            for hazard in hazards {
                assert!(
                    !names_token(code, hazard),
                    "{} names `{hazard}`: {code}",
                    path.display()
                );
            }
            assert!(
                !code.contains(" as "),
                "{} contains an `as` cast: {code}",
                path.display()
            );
        }
    }
}

/// Whether a line names an identifier, rather than merely containing its
/// letters. `InstantiateTemplateRequest` contains "Instant" and is not a
/// wall-clock read; a test that cannot tell the difference is a test nobody
/// will trust the second time it fires.
fn names_token(line: &str, token: &str) -> bool {
    let mut from = 0_usize;
    while let Some(offset) = line.get(from..).and_then(|rest| rest.find(token)) {
        let start = from.saturating_add(offset);
        let end = start.saturating_add(token.len());
        let before = line.get(..start).and_then(|head| head.chars().next_back());
        let after = line.get(end..).and_then(|tail| tail.chars().next());
        let boundary = |character: Option<char>| {
            character.is_none_or(|found| !found.is_alphanumeric() && found != '_')
        };
        if boundary(before) && boundary(after) {
            return true;
        }
        from = end;
    }
    false
}

// ---------------------------------------------------------------------------
// S1's targeting proto and the S1 wire (S1's plan, task con2)
// ---------------------------------------------------------------------------

/// One value of a new message: typed, encoded to canonical text, decoded back,
/// and canonicalised from a compact hand-written spelling, which must all agree.
///
/// `every_message_round_trips_through_canonical_json` already walks every
/// message generically; this names each new one, in the spelling its comment
/// documents, so a mapping change that the generic walk would accept (a field
/// that encodes but under another name) still fails here.
fn round_trips<M>(message: &M, spelled: &str, keys: &[&str])
where
    M: prost::Message + prost::Name + Default + PartialEq + core::fmt::Debug,
{
    let text = json::encode(message).unwrap_or_else(|error| panic!("{}: {error}", M::NAME));
    let back: M = json::decode(&text).unwrap_or_else(|error| panic!("{}: {error}", M::NAME));
    assert_eq!(&back, message, "{} did not survive canonical JSON", M::NAME);
    let canonical = json::canonicalise(&M::full_name(), spelled)
        .unwrap_or_else(|error| panic!("{}: {error}\n{spelled}", M::NAME));
    assert_eq!(
        canonical,
        text,
        "{}: the documented spelling is not the canonical one",
        M::NAME
    );
    for key in keys {
        assert!(
            text.contains(&format!("\"{key}\"")),
            "{}: `{key}` is not spelt as documented:\n{text}",
            M::NAME
        );
    }
}

fn vent_pick(coverage: gp_v1::feature_ref::Coverage) -> gp_v1::FeatureRef {
    gp_v1::FeatureRef {
        r#ref: Some(gp_v1::feature_ref::Ref::Vent(gp_v1::VentPick {
            rank: gp_v1::feature_ref::Rank::Nearest.into(),
            coverage: coverage.into(),
        })),
    }
}

#[test]
fn targetings_sites_round_trip_in_their_documented_spellings() {
    use gp_v1::feature_ref::{Coverage, Rank, Ref};
    use gp_v1::location::Place;
    use gp_v1::{Covered, FeatureRef, Location, SeamPick};

    // place_beacon { at: { covering: { vent: { rank: NEAREST, coverage: UNCOVERED } } } }
    round_trips(
        &Location {
            place: Some(Place::Covering(vent_pick(Coverage::Uncovered))),
        },
        r#"{"covering":{"vent":{"rank":"NEAREST","coverage":"UNCOVERED"}}}"#,
        &["covering", "vent", "rank", "coverage"],
    );
    // A seam, and ANY.
    round_trips(
        &Location {
            place: Some(Place::Covering(FeatureRef {
                r#ref: Some(Ref::Seam(SeamPick {
                    rank: Rank::Nearest.into(),
                    coverage: Coverage::Any.into(),
                })),
            })),
        },
        r#"{"covering":{"seam":{"rank":"NEAREST","coverage":"ANY"}}}"#,
        &["covering", "seam"],
    );
    // BuildTarget { anchor: { on: { vent: { rank: NEAREST } } } }: `coverage`
    // is omitted under `on`, and an omitted enum stays omitted.
    round_trips(
        &Location {
            place: Some(Place::On(vent_pick(Coverage::Unspecified))),
        },
        r#"{"on":{"vent":{"rank":"NEAREST"}}}"#,
        &["on", "vent", "rank"],
    );
    // A name: what RemoveBuildTargetRow accepts under `on`.
    round_trips(
        &Location {
            place: Some(Place::On(FeatureRef {
                r#ref: Some(Ref::FeatureId("vent_120_88".to_owned())),
            })),
        },
        r#"{"on":{"feature_id":"vent_120_88"}}"#,
        &["on", "feature_id"],
    );
    // `covered {}` is an empty message in a oneof, so it has presence and must
    // survive as `{}` rather than vanish as a default.
    round_trips(
        &Location {
            place: Some(Place::On(FeatureRef {
                r#ref: Some(Ref::Covered(Covered {})),
            })),
        },
        r#"{"on":{"covered":{}}}"#,
        &["on", "covered"],
    );
}

#[test]
fn targetings_unspecified_values_keep_their_full_prefix() {
    // playbook.proto's header: zero values are sentinels, and targeting's stay
    // errors (they are not among decision 11's four named defaults). The bare
    // spellings a player types are NEAREST, ANY and UNCOVERED.
    let rank = schema()
        .enumeration("gp.v1.FeatureRef.Rank")
        .expect("FeatureRef.Rank is in the schema");
    let names: Vec<(&str, i32)> = rank
        .values
        .iter()
        .map(|value| (value.name.as_str(), value.number))
        .collect();
    assert_eq!(names, [("RANK_UNSPECIFIED", 0), ("NEAREST", 1)]);
    let coverage = schema()
        .enumeration("gp.v1.FeatureRef.Coverage")
        .expect("FeatureRef.Coverage is in the schema");
    let names: Vec<(&str, i32)> = coverage
        .values
        .iter()
        .map(|value| (value.name.as_str(), value.number))
        .collect();
    assert_eq!(
        names,
        [("COVERAGE_UNSPECIFIED", 0), ("ANY", 1), ("UNCOVERED", 2)]
    );

    // And the three sites sit on the numbers targeting.md fixed (`toward`, 12,
    // deferred to S3 and on the wire from S3's `con6`), with 13 to 49 still held.
    let location = schema()
        .message("gp.v1.Location")
        .expect("Location is in the schema");
    let numbers: Vec<(&str, i32)> = location
        .fields
        .iter()
        .map(|field| (field.name.as_str(), field.number))
        .collect();
    assert_eq!(
        numbers,
        [
            ("voxel", 1),
            ("beacon_anchor", 2),
            ("safest", 3),
            ("on", 10),
            ("covering", 11),
            ("toward", 12)
        ]
    );
    // 4 is `NearPlace`'s `my_commander`, held here (M8's `ears4`).
    assert_eq!(location.reserved_ranges, [(4, 4), (13, 49)]);
}

/// S3's `con6`: each predicate and `toward` on the numbers the register holds,
/// in the spellings a hand-written file uses, and what stays held.
#[test]
fn the_s3_predicates_and_toward_round_trip_on_their_numbers() {
    let condition = schema()
        .message("gp.v1.Condition")
        .expect("Condition is in the schema");
    for (name, number) in [
        ("beacon_units_by_role", 43),
        ("beacon_mandate", 44),
        ("beacon_has_structure", 45),
        ("enemy_units_near", 60),
        ("enemy_beacon_known", 61),
        ("enemy_structure_near", 62),
        ("kw_supply", 72),
        ("kw_draw", 73),
    ] {
        assert!(
            condition
                .fields
                .iter()
                .any(|field| field.name == name && field.number == number),
            "{name} is {number}"
        );
    }
    for held in [(46, 49), (64, 69), (74, 79)] {
        assert!(
            condition.reserved_ranges.contains(&held),
            "{held:?} is still held: {:?}",
            condition.reserved_ranges
        );
    }
    for text in [
        r#"{"beacon_units_by_role":{"beacon":{"beacon_id":"b_00"},"role":"SCOUT","count":{"op":"GE","value":2}}}"#,
        r#"{"beacon_mandate":{"beacon":{"safest":{}},"mandate":"BUILD"}}"#,
        r#"{"beacon_has_structure":{"beacon":{"safest":{}},"blueprint_id":"generator"}}"#,
        r#"{"enemy_units_near":{"near":{"voxel":{"x":1,"y":2,"z":3}},"radius_voxels":24,"count":{"op":"GE","value":1},"freshness":{"kind":"VISIBLE_NOW"}}}"#,
        r#"{"enemy_beacon_known":{"freshness":{"kind":"KNOWN_WITHIN","known_within_ms":30000}}}"#,
        r#"{"enemy_structure_near":{"near":{"beacon_anchor":{"beacon_id":"b_00"}},"radius_voxels":16,"blueprint_id":"mortar","freshness":{"kind":"VISIBLE_NOW"}}}"#,
        r#"{"kw_supply":{"kw":{"op":"GE","value":40}}}"#,
        r#"{"kw_draw":{"kw":{"op":"LT","value":30}}}"#,
    ] {
        let decoded: gp_v1::Condition = json::decode(text).expect(text);
        let encoded = json::encode(&decoded).expect(text);
        let again: gp_v1::Condition = json::decode(&encoded).expect(text);
        assert_eq!(decoded, again, "{text}");
        assert!(decoded.node.is_some(), "{text}");
    }
    let toward = r#"{"toward":{"feature":{"feature_id":"vent_120_88"}}}"#;
    let decoded: gp_v1::Location = json::decode(toward).expect("toward decodes");
    assert!(matches!(
        decoded.place,
        Some(gp_v1::location::Place::Toward(_))
    ));
    // A site is no place to measure from, so the type cannot hold one.
    let site = r#"{"toward":{"feature":{"feature_id":"vent_120_88"}}}"#;
    assert!(json::decode::<gp_v1::NearPlace>(site).is_err());
}

/// M8's `ears4`: `heard_near` on the first number held for enemy knowledge, and the
/// commander as a place to measure from, on a number `Location` holds, so no file can
/// write it as a place to go.
#[test]
fn heard_near_round_trips_and_only_near_takes_the_commander() {
    let numbers = |message: &str| -> Vec<(String, i32)> {
        schema()
            .message(message)
            .expect("in the schema")
            .fields
            .iter()
            .map(|field| (field.name.clone(), field.number))
            .collect()
    };
    let named = |name: &str, number: i32| (name.to_owned(), number);
    assert!(numbers("gp.v1.Condition").contains(&named("heard_near", 63)));
    assert!(numbers("gp.v1.NearPlace").contains(&named("my_commander", 4)));
    assert!(
        numbers("gp.v1.Location")
            .iter()
            .all(|(_, number)| *number != 4)
    );
    for sound in ["GUNFIRE", "VOICE"] {
        let text = format!(
            r#"{{"heard_near":{{"near":{{"my_commander":{{}}}},"radius_voxels":48,"freshness":{{"kind":"VISIBLE_NOW"}},"sound":"{sound}"}}}}"#
        );
        let decoded: gp_v1::Condition = json::decode(&text).expect(&text);
        assert!(matches!(
            decoded.node,
            Some(gp_v1::condition::Node::HeardNear(_))
        ));
        let encoded = json::encode(&decoded).expect(&text);
        assert_eq!(
            json::decode::<gp_v1::Condition>(&encoded).expect(&text),
            decoded
        );
    }
    assert!(json::decode::<gp_v1::Location>(r#"{"my_commander":{}}"#).is_err());
}

/// S3's `con6`: the rule list's reads, in their documented spellings, and the
/// per-beacon detail on the numbers the register held.
#[test]
fn the_s3_rule_list_wire_round_trips_in_its_documented_spellings() {
    use gp_api::{
        EstimateRouteResponse, GetBeaconResponse, GetVocabularyResponse, ListTemplatesResponse,
        RenderPlanResponse,
    };
    let render = r#"{"prose":"Rules\n","rules":[{"pointer":"/declarative/handlers/0","line":1,"line_count":2,"chips":[{"pointer":"/declarative/handlers/0/when/treasury/dollars/value","line":1,"start":4,"end":7,"shape":{"integer":{"min":0,"max":100}}},{"pointer":"/declarative/handlers/0/when/treasury/dollars/op","line":1,"start":8,"end":9,"shape":{"choice":{"values":["\"LE\"","\"GE\""]}}},{"pointer":"/declarative/handlers/0/when/step_reached/label","line":1,"start":10,"end":12,"shape":{"reference":{"kind":"STEP_LABEL"}}}]}]}"#;
    let decoded: RenderPlanResponse = json::decode(render).expect("the chips decode");
    assert_eq!(
        json::decode::<RenderPlanResponse>(&json::encode(&decoded).expect("encodes"))
            .expect("decodes"),
        decoded
    );
    let chips = &decoded.rules.first().expect("a rule").chips;
    assert_eq!(chips.len(), 3);

    // A bound of zero is a bound, so it is present.
    let zero = r#"{"min":0}"#;
    let shape: gp_api::IntegerShape = json::decode(zero).expect("a bound");
    assert_eq!((shape.min, shape.max), (Some(0), None));

    let vocabulary = r#"{"families":[{"family":"own_beacon","title":"Own beacon","predicates":[{"name":"beacon_mandate","title":"Mandate","parameters":[{"pointer":"/mandate","title":"Writ","shape":{"choice":{"values":["\"BUILD\""]}}}],"skeleton_json":"{}"}]},{"family":"aggregates","title":"Aggregates","locked":"from S6"}],"blueprints":[{"name":"resonance_spire","title":"Resonance Spire","locked":"needs its licence"}]}"#;
    let decoded: GetVocabularyResponse = json::decode(vocabulary).expect("the vocabulary decodes");
    assert_eq!(
        decoded
            .families
            .get(1)
            .and_then(|family| family.locked.as_deref()),
        Some("from S6")
    );
    assert!(
        decoded
            .families
            .first()
            .is_some_and(|family| family.locked.is_none())
    );

    let beacon = r#"{"prose":"b","mandate":"BUILD","settings":[{"pointer":"/build/rebuild_destroyed","title":"Rebuild","value_json":"true","shape":{"choice":{"values":["true","false"]}}}],"build_targets":[{"blueprint_id":"generator"}]}"#;
    let decoded: GetBeaconResponse = json::decode(beacon).expect("the detail decodes");
    assert_eq!(decoded.settings.len(), 1);
    assert_eq!(decoded.build_targets.len(), 1);
    let message = schema()
        .message("gp.api.v1.GetBeaconResponse")
        .expect("GetBeaconResponse is in the schema");
    // S3's `fixq` discharged 6 for `build_target_lines`.
    assert_eq!(message.reserved_ranges, [(7, 15)]);

    let route = r#"{"reachable":true,"ms":84000,"legs":[{"ms":84000,"travel_text":"1:24"}],"travel_text":"1:24"}"#;
    let decoded: EstimateRouteResponse = json::decode(route).expect("the route decodes");
    assert_eq!(decoded.travel_text, "1:24");

    let templates = r#"{"templates":[{"template_id":"t","guided_pick":true,"guided_pick_reason":"Start here."}]}"#;
    let decoded: ListTemplatesResponse = json::decode(templates).expect("the list decodes");
    assert!(
        decoded
            .templates
            .first()
            .is_some_and(|template| template.guided_pick)
    );
}

/// S3's `gwu`: a rendered rule's condition slots, in their documented
/// spellings, each state spelt by its bare name, and on a number no
/// `reserved` statement held.
#[test]
fn the_condition_slots_round_trip_in_their_documented_spellings() {
    use gp_api::condition_slot::{PickOp, State};
    use gp_api::{ConditionSlot, RenderedRule};
    let rule = RenderedRule {
        pointer: String::from("/declarative/handlers/0"),
        line: 3,
        line_count: 4,
        chips: Vec::new(),
        slots: vec![
            ConditionSlot {
                pointer: String::from("/declarative/handlers/0/when"),
                title: String::from("when"),
                line: 3,
                state: State::Group.into(),
                predicate: String::from("all"),
                pick_op: PickOp::Unspecified.into(),
            },
            ConditionSlot {
                pointer: String::from("/declarative/handlers/0/when/all/items/0"),
                title: String::from("when, item 1 of all"),
                line: 3,
                state: State::Leaf.into(),
                predicate: String::from("cmdr_hp_pct"),
                pick_op: PickOp::Replace.into(),
            },
            ConditionSlot {
                pointer: String::from("/declarative/handlers/0/body/0/skip_if"),
                title: String::from("step 1, skip if"),
                line: 3,
                state: State::Empty.into(),
                predicate: String::new(),
                pick_op: PickOp::Add.into(),
            },
        ],
        members: Vec::new(),
    };
    round_trips(
        &rule,
        r#"{"pointer":"/declarative/handlers/0","line":3,"line_count":4,"slots":[{"pointer":"/declarative/handlers/0/when","title":"when","line":3,"state":"GROUP","predicate":"all"},{"pointer":"/declarative/handlers/0/when/all/items/0","title":"when, item 1 of all","line":3,"state":"LEAF","predicate":"cmdr_hp_pct","pick_op":"REPLACE"},{"pointer":"/declarative/handlers/0/body/0/skip_if","title":"step 1, skip if","line":3,"state":"EMPTY","pick_op":"ADD"}]}"#,
        &["slots", "state", "predicate", "pick_op"],
    );
    let message = schema()
        .message("gp.api.v1.RenderedRule")
        .expect("RenderedRule is in the schema");
    assert!(
        message.reserved_ranges.is_empty(),
        "slots discharged nothing"
    );
}

/// Decisions-log item 255: a rendered rule's list members, a free-text
/// shape and the vocabulary's rotes, in their documented spellings.
#[test]
fn the_rote_editing_fields_round_trip_in_their_documented_spellings() {
    use gp_api::{
        GetVocabularyResponse, ListMember, RenderedRule, TextShape, ValueShape, VocabularyEntry,
        value_shape,
    };
    let cards = "/declarative/route/0/interface/rows/0/install_rote/rote/cards";
    round_trips(
        &RenderedRule {
            pointer: String::from("/declarative/route/0"),
            line: 2,
            line_count: 1,
            chips: Vec::new(),
            slots: Vec::new(),
            members: vec![ListMember {
                pointer: format!("{cards}/0"),
                list: String::from(cards),
                line: 2,
                place: 1,
                before: String::new(),
                after: format!("{cards}/1"),
                title: String::from("card 1 of the rote r"),
            }],
        },
        &format!(
            r#"{{"pointer":"/declarative/route/0","line":2,"line_count":1,"members":[{{"pointer":"{cards}/0","list":"{cards}","line":2,"place":1,"after":"{cards}/1","title":"card 1 of the rote r"}}]}}"#
        ),
        &["members", "list", "place", "after", "title"],
    );
    round_trips(
        &ValueShape {
            shape: Some(value_shape::Shape::Text(TextShape {})),
        },
        r#"{"text":{}}"#,
        &["text"],
    );
    round_trips(
        &GetVocabularyResponse {
            rotes: vec![VocabularyEntry {
                name: String::from("sentry.basic"),
                title: String::from("install the rote sentry.basic"),
                skeleton_json: String::from(r#"{"install_rote":{"rote":{}}}"#),
                ..VocabularyEntry::default()
            }],
            ..GetVocabularyResponse::default()
        },
        r#"{"rotes":[{"name":"sentry.basic","title":"install the rote sentry.basic","skeleton_json":"{\"install_rote\":{\"rote\":{}}}"}]}"#,
        &["rotes"],
    );
}

#[test]
fn the_s1_status_round_trips_in_its_documented_spellings() {
    use gp_api::{Status, status};

    // S1-11: a recap has no countdown, and says so in its own field.
    round_trips(
        &Status {
            phase: status::Phase::Recap.into(),
            phase_remaining_ms: 0,
            segment_length_ms: 300_000,
            round: 2,
            untimed: true,
            untimed_by_rule: false,
        },
        r#"{"phase":"RECAP","segment_length_ms":300000,"round":2,"untimed":true}"#,
        &["untimed"],
    );

    // S3's `gwu`: a Probation Lull has no countdown by rule, and says so in a
    // field of its own beside `untimed`.
    round_trips(
        &Status {
            phase: status::Phase::Lull.into(),
            phase_remaining_ms: 0,
            segment_length_ms: 300_000,
            round: 1,
            untimed: true,
            untimed_by_rule: true,
        },
        r#"{"phase":"LULL","segment_length_ms":300000,"round":1,"untimed":true,"untimed_by_rule":true}"#,
        &["untimed", "untimed_by_rule"],
    );
}

/// `resolve_refs`' pair, split from the S1 status test it was written in
/// when S3's `fixq` added `travel_text`.
#[test]
fn the_s1_resolve_refs_pair_round_trips_in_its_documented_spellings() {
    use gp_api::{FeatureCandidate, ResolveRefsRequest, ResolveRefsResponse, ResolvedRef};

    round_trips(
        &ResolveRefsRequest {
            playbook_jsonc: "{}".to_owned(),
        },
        r#"{"playbook_jsonc":"{}"}"#,
        &["playbook_jsonc"],
    );
    round_trips(
        &ResolveRefsResponse {
            refs: vec![
                ResolvedRef {
                    pointer: "/declarative/route/0/place_beacon/at/covering".to_owned(),
                    feature_id: "vent_120_88".to_owned(),
                    travel_ms: 14_000,
                    candidates: vec![
                        FeatureCandidate {
                            feature_id: "vent_120_88".to_owned(),
                            travel_ms: 14_000,
                            travel_text: "14 s".to_owned(),
                        },
                        FeatureCandidate {
                            feature_id: "vent_150_20".to_owned(),
                            travel_ms: 16_000,
                            travel_text: "16 s".to_owned(),
                        },
                    ],
                    matched: 2,
                    failure: String::new(),
                    reachable: true,
                    travel_text: "14 s".to_owned(),
                },
                ResolvedRef {
                    pointer: "/declarative/route/3/place_beacon/at/covering".to_owned(),
                    feature_id: String::new(),
                    travel_ms: 0,
                    candidates: Vec::new(),
                    matched: 3,
                    failure: "no_target".to_owned(),
                    reachable: false,
                    travel_text: String::new(),
                },
                // A named pick the origin cannot reach (item 133 (3) (i)): it
                // reads its feature, and `reachable` false says that its
                // `travel_ms` means nothing, where a 0 used to stand for it.
                ResolvedRef {
                    pointer: "/declarative/route/4/place_beacon/at/covering".to_owned(),
                    feature_id: "vent_300_40".to_owned(),
                    travel_ms: 0,
                    candidates: Vec::new(),
                    matched: 1,
                    failure: String::new(),
                    reachable: false,
                    travel_text: String::new(),
                },
            ],
        },
        concat!(
            r#"{"refs":[{"pointer":"/declarative/route/0/place_beacon/at/covering","#,
            r#""feature_id":"vent_120_88","travel_ms":14000,"candidates":["#,
            r#"{"feature_id":"vent_120_88","travel_ms":14000,"travel_text":"14 s"},"#,
            r#"{"feature_id":"vent_150_20","travel_ms":16000,"travel_text":"16 s"}],"#,
            r#""matched":2,"reachable":true,"travel_text":"14 s"},"#,
            r#"{"pointer":"/declarative/route/3/place_beacon/at/covering","matched":3,"#,
            r#""failure":"no_target"},"#,
            r#"{"pointer":"/declarative/route/4/place_beacon/at/covering","#,
            r#""feature_id":"vent_300_40","matched":1}]}"#
        ),
        &[
            "refs",
            "pointer",
            "candidates",
            "matched",
            "failure",
            "reachable",
            "travel_text",
        ],
    );
}

#[test]
fn the_s1_economy_wire_round_trips_in_its_documented_spellings() {
    use gp_api::map_feature::Kind;
    use gp_api::{
        GetEconomyForecastResponse, GetMapSummaryResponse, GetRecapResponse, MapFeature,
        Settlement, Shortfall,
    };

    // S1-48: get_map_summary's features.
    round_trips(
        &GetMapSummaryResponse {
            match_seed: "0x00000000ca5caded".to_owned(),
            features: vec![MapFeature {
                feature_id: "vent_120_88".to_owned(),
                kind: Kind::Vent.into(),
                grade: Richness::Rich.into(),
                x: 120,
                y: 88,
                live: true,
                covered: false,
                travel_ms: Some(14_000),
                reachable: Some(true),
            }],
            ..GetMapSummaryResponse::default()
        },
        concat!(
            r#"{"match_seed":"0x00000000ca5caded","features":[{"feature_id":"vent_120_88","#,
            r#""kind":"VENT","grade":"RICH","x":120,"y":88,"live":true,"travel_ms":14000,"#,
            r#""reachable":true}]}"#
        ),
        &["features", "grade", "live", "reachable"],
    );

    // X-16: the recap's settlement and shortfall.
    round_trips(
        &GetRecapResponse {
            prose: "Round 1 settled.".to_owned(),
            settlement: Some(Settlement {
                bmi_dollars: 105,
                band_rank: 2,
                band_percent: 5,
                award_dollars: 0,
            }),
            shortfall: Some(Shortfall {
                kw: 6,
                beacon_ids: vec!["b_03".to_owned()],
            }),
            tally: None,
            seat_tallies: Vec::new(),
            licences_awarded: Vec::new(),
            ledger_memos: Vec::new(),
            round: Some(1),
        },
        concat!(
            r#"{"prose":"Round 1 settled.","settlement":{"bmi_dollars":105,"band_rank":2,"#,
            r#""band_percent":5},"shortfall":{"kw":6,"beacon_ids":["b_03"]},"round":1}"#
        ),
        &[
            "settlement",
            "bmi_dollars",
            "band_percent",
            "shortfall",
            "round",
        ],
    );

    // S1-46: the forecast's next BMI and committed spend, beside the four
    // present-state values they never redefine.
    round_trips(
        &GetEconomyForecastResponse {
            treasury_now: 140,
            supply_kw_now: 30,
            draw_kw_now: 22,
            headroom_kw_now: 8,
            bmi_next_dollars: Some(95),
            committed_dollars: Some(60),
        },
        concat!(
            r#"{"treasury_now":140,"supply_kw_now":30,"draw_kw_now":22,"headroom_kw_now":8,"#,
            r#""bmi_next_dollars":95,"committed_dollars":60}"#
        ),
        &["bmi_next_dollars", "committed_dollars"],
    );
}

#[test]
fn the_forecasts_next_bmi_and_committed_spend_carry_presence() {
    // Item 135 (2) (f) and (g): both fields are absent where there is no
    // figure (the next BMI for a seat off the ladder or after the match ends,
    // the committed spend outside a Lull), and `optional` makes absent and 0
    // two spellings on the wire as they are two answers in the game. A Lull
    // seal that orders nothing commits `$` 0, and says so.
    use gp_api::GetEconomyForecastResponse;

    let sealed_nothing = GetEconomyForecastResponse {
        treasury_now: 200,
        bmi_next_dollars: Some(95),
        committed_dollars: Some(0),
        ..GetEconomyForecastResponse::default()
    };
    // A present 0 is written out, and survives the round trip as itself.
    round_trips(
        &sealed_nothing,
        r#"{"treasury_now":200,"bmi_next_dollars":95,"committed_dollars":0}"#,
        &["committed_dollars"],
    );

    let in_a_push: GetEconomyForecastResponse =
        json::decode(r#"{"treasury_now":200,"bmi_next_dollars":95}"#).expect("it decodes");
    assert_eq!(in_a_push.committed_dollars, None, "absent is not 0");
    assert_eq!(in_a_push.bmi_next_dollars, Some(95));
}

#[test]
fn s2s_defend_settings_round_trip_in_their_documented_spellings() {
    // S2-13 (S2's plan, task con4): Defend's and Attack's settings, each field
    // spelt as `playbook.proto` documents it, inside the mandate arm a player
    // writes them in.
    use gp_v1::defend_settings::Pursue;
    use gp_v1::{
        BeaconRef, DefendSettings, MandateSettings, MyCommander, ProtectedAsset, beacon_ref,
        mandate_settings, protected_asset,
    };

    round_trips(
        &MandateSettings {
            roe: mandate_settings::Roe::ReturnFire.into(),
            retreat_hp_pct: Some(30),
            mandate: Some(mandate_settings::Mandate::Defend(DefendSettings {
                protect: vec![
                    ProtectedAsset {
                        asset: Some(protected_asset::Asset::MyCommander(MyCommander {})),
                    },
                    ProtectedAsset {
                        asset: Some(protected_asset::Asset::Beacon(BeaconRef {
                            r#ref: Some(beacon_ref::Ref::BeaconId("b_00".to_owned())),
                        })),
                    },
                ],
                engagement_radius_pct: 80,
                pursue: Pursue::SphereEdge.into(),
                picket_scouts: Some(2),
                clear_protect: false,
                look_at_gunfire: Some(true),
            })),
        },
        concat!(
            r#"{"roe":"RETURN_FIRE","retreat_hp_pct":30,"defend":{"protect":["#,
            r#"{"my_commander":{}},{"beacon":{"beacon_id":"b_00"}}],"#,
            r#""engagement_radius_pct":80,"pursue":"SPHERE_EDGE","picket_scouts":2,"look_at_gunfire":true}}"#
        ),
        &[
            "defend",
            "protect",
            "my_commander",
            "engagement_radius_pct",
            "pursue",
            "picket_scouts",
            "look_at_gunfire",
        ],
    );
    for (pursue, name) in [
        (Pursue::Never, "NEVER"),
        (Pursue::WhileInReach, "WHILE_IN_REACH"),
    ] {
        round_trips(
            &DefendSettings {
                pursue: pursue.into(),
                ..DefendSettings::default()
            },
            &format!(r#"{{"pursue":"{name}"}}"#),
            &["pursue"],
        );
    }
}

#[test]
fn s2s_attack_settings_round_trip_in_their_documented_spellings() {
    use gp_v1::attack_settings::{AfterAction, Retarget};
    use gp_v1::{
        Area, AttackLaunch, AttackRetreat, AttackSettings, AttackTarget, BeaconRef, EnemyCommander,
        MandateSettings, Voxel, attack_target, beacon_ref, mandate_settings,
    };

    let voxel = |x, y, z| Some(Voxel { x, y, z });
    round_trips(
        &MandateSettings {
            roe: mandate_settings::Roe::FreeFire.into(),
            retreat_hp_pct: None,
            mandate: Some(mandate_settings::Mandate::Attack(AttackSettings {
                target: Some(AttackTarget {
                    target: Some(attack_target::Target::Beacon(BeaconRef {
                        r#ref: Some(beacon_ref::Ref::BeaconId("e_01".to_owned())),
                    })),
                }),
                retarget: Retarget::NearestKnown.into(),
                staging: voxel(40, 12, 3),
                launch: Some(AttackLaunch {
                    force_size: Some(6),
                    segment_ms: Some(240_000),
                }),
                retreat: Some(AttackRetreat {
                    force_below_pct: Some(25),
                    after_launch_ms: None,
                }),
                after_action: AfterAction::RegroupAtStaging.into(),
                avoid_areas: vec![Area {
                    min: voxel(50, 50, 0),
                    max: voxel(60, 60, 9),
                }],
                breach_allowed: Some(true),
                waves: 1,
                clear_avoid_areas: false,
            })),
        },
        concat!(
            r#"{"roe":"FREE_FIRE","attack":{"target":{"beacon":{"beacon_id":"e_01"}},"#,
            r#""retarget":"NEAREST_KNOWN","staging":{"x":40,"y":12,"z":3},"#,
            r#""launch":{"force_size":6,"segment_ms":240000},"#,
            r#""retreat":{"force_below_pct":25},"after_action":"REGROUP_AT_STAGING","#,
            r#""avoid_areas":[{"min":{"x":50,"y":50},"max":{"x":60,"y":60,"z":9}}],"#,
            r#""breach_allowed":true,"waves":1}}"#
        ),
        &[
            "attack",
            "target",
            "retarget",
            "staging",
            "launch",
            "force_size",
            "segment_ms",
            "retreat",
            "force_below_pct",
            "after_action",
            "avoid_areas",
            "breach_allowed",
            "waves",
        ],
    );

    // The two other target arms, and the other enum values.
    round_trips(
        &AttackSettings {
            target: Some(AttackTarget {
                target: Some(attack_target::Target::EnemyCommander(EnemyCommander {
                    seat: None,
                })),
            }),
            retarget: Retarget::None.into(),
            retreat: Some(AttackRetreat {
                force_below_pct: None,
                after_launch_ms: Some(60_000),
            }),
            after_action: AfterAction::ReturnHome.into(),
            ..AttackSettings::default()
        },
        concat!(
            r#"{"target":{"enemy_commander":{}},"retarget":"NONE","#,
            r#""retreat":{"after_launch_ms":60000},"after_action":"RETURN_HOME"}"#
        ),
        &["enemy_commander", "after_launch_ms"],
    );
    round_trips(
        &AttackTarget {
            target: Some(attack_target::Target::Voxel(Voxel { x: 7, y: 8, z: 1 })),
        },
        r#"{"voxel":{"x":7,"y":8,"z":1}}"#,
        &["voxel"],
    );
}

#[test]
fn s2s_unspecified_values_keep_their_full_prefix() {
    // The zero of every new enum is a sentinel, spelt in full, so that a file
    // writing it reads as the error it is rather than as a word a player meant
    // (the header's rule; only `roe` among S2's reads as a default).
    for (enum_name, zero) in [
        ("gp.v1.DefendSettings.Pursue", "PURSUE_UNSPECIFIED"),
        ("gp.v1.AttackSettings.Retarget", "RETARGET_UNSPECIFIED"),
        (
            "gp.v1.AttackSettings.AfterAction",
            "AFTER_ACTION_UNSPECIFIED",
        ),
    ] {
        let declared = schema()
            .enumeration(enum_name)
            .unwrap_or_else(|| panic!("{enum_name} is in the schema"));
        assert_eq!(
            declared.value_by_name(zero).map(|value| value.number),
            Some(0),
            "{enum_name}'s zero is {zero}"
        );
    }
    // And a field holding its zero is the default, so it is not written.
    let canonical =
        json::canonicalise("gp.v1.DefendSettings", r#"{"pursue":"PURSUE_UNSPECIFIED"}"#)
            .expect("canonicalises");
    assert_eq!(canonical.trim_end(), "{}");
}

#[test]
fn a_wall_target_round_trips_with_its_box() {
    // S2's base kit (S2's plan, task con4; decisions 10 and 40): a `wall`
    // target carries the box it fills.
    use gp_v1::{Area, BuildTarget, Location, Voxel, location};

    round_trips(
        &BuildTarget {
            blueprint_id: "wall".to_owned(),
            anchor: Some(Location {
                place: Some(location::Place::Voxel(Voxel { x: 30, y: 40, z: 5 })),
            }),
            rotation_quarter_turns: 0,
            order: 2,
            cable_to: None,
            wall_box: Some(Area {
                min: Some(Voxel { x: 30, y: 40, z: 5 }),
                max: Some(Voxel { x: 38, y: 40, z: 7 }),
            }),
            line: 0,
        },
        concat!(
            r#"{"blueprint_id":"wall","anchor":{"voxel":{"x":30,"y":40,"z":5}},"order":2,"#,
            r#""wall_box":{"min":{"x":30,"y":40,"z":5},"max":{"x":38,"y":40,"z":7}}}"#
        ),
        &["wall_box"],
    );
}

#[test]
fn the_s2_gateway_wire_round_trips_in_its_documented_spellings() {
    // S2-11 (decision 5): what a seat sees of its own and another seat's
    // assets.
    use gp_api::view_entity::Kind;
    use gp_api::{BeaconSummary, ViewEntity};
    use gp_v1::Voxel;

    // An enemy beacon from memory: its position and the sighting's age, and
    // no HP.
    round_trips(
        &BeaconSummary {
            beacon_id: "e_01".to_owned(),
            at: Some(Voxel {
                x: 200,
                y: 90,
                z: 6,
            }),
            owner: "seat.1".to_owned(),
            sighting_age_ms: Some(45_000),
            ..BeaconSummary::default()
        },
        concat!(
            r#"{"beacon_id":"e_01","at":{"x":200,"y":90,"z":6},"owner":"seat.1","#,
            r#""sighting_age_ms":45000}"#
        ),
        &["sighting_age_ms"],
    );
    // In live vision: its HP, and an age of 0, which is written out because
    // the field has presence.
    round_trips(
        &BeaconSummary {
            beacon_id: "e_01".to_owned(),
            owner: "seat.1".to_owned(),
            hp: Some(310),
            max_hp: Some(400),
            sighting_age_ms: Some(0),
            ..BeaconSummary::default()
        },
        r#"{"beacon_id":"e_01","owner":"seat.1","hp":310,"max_hp":400,"sighting_age_ms":0}"#,
        &["hp", "max_hp", "sighting_age_ms"],
    );

    // A unit with its HP and heading, and the three new kinds.
    round_trips(
        &ViewEntity {
            id: "u_3".to_owned(),
            kind: Kind::Unit.into(),
            subtype: "raider".to_owned(),
            owner: "seat.0".to_owned(),
            at: Some(Voxel { x: 10, y: 11, z: 4 }),
            hp: Some(0),
            max_hp: Some(60),
            heading: Some(16_384),
            ..ViewEntity::default()
        },
        concat!(
            r#"{"id":"u_3","kind":"UNIT","subtype":"raider","owner":"seat.0","#,
            r#""at":{"x":10,"y":11,"z":4},"hp":0,"max_hp":60,"heading":16384}"#
        ),
        &["hp", "max_hp", "heading"],
    );
    for (kind, name) in [
        (Kind::Shell, "SHELL"),
        (Kind::Wreck, "WRECK"),
        (Kind::Ruin, "RUIN"),
    ] {
        round_trips(
            &ViewEntity {
                id: "s_1".to_owned(),
                kind: kind.into(),
                ..ViewEntity::default()
            },
            &format!(r#"{{"id":"s_1","kind":"{name}"}}"#),
            &["kind"],
        );
    }
}

#[test]
fn the_s2_recap_tallies_round_trip_in_their_documented_spellings() {
    // E15: the calling seat's tally at every recap; decisions-log item 145:
    // every seat's once the match has ended.
    use gp_api::{GetRecapResponse, SeatTally, Tally};

    round_trips(
        &GetRecapResponse {
            prose: "Round 2 settled.".to_owned(),
            tally: Some(Tally {
                kills: 4,
                shared_kills: 1,
                losses: 2,
                value_destroyed_dollars: 185,
            }),
            ..GetRecapResponse::default()
        },
        concat!(
            r#"{"prose":"Round 2 settled.","tally":{"kills":4,"shared_kills":1,"losses":2,"#,
            r#""value_destroyed_dollars":185}}"#
        ),
        &[
            "tally",
            "kills",
            "shared_kills",
            "losses",
            "value_destroyed_dollars",
        ],
    );

    // Once the match has ended, every seat's tally (decisions-log item 145).
    let tally = |kills| {
        Some(Tally {
            kills,
            ..Tally::default()
        })
    };
    round_trips(
        &GetRecapResponse {
            tally: tally(4),
            seat_tallies: vec![
                SeatTally {
                    seat: "seat.0".to_owned(),
                    tally: tally(4),
                },
                SeatTally {
                    seat: "seat.1".to_owned(),
                    tally: tally(0),
                },
            ],
            ..GetRecapResponse::default()
        },
        concat!(
            r#"{"tally":{"kills":4},"seat_tallies":[{"seat":"seat.0","tally":{"kills":4}},"#,
            r#"{"seat":"seat.1","tally":{}}]}"#
        ),
        &["seat_tallies", "seat"],
    );
}

#[test]
fn the_s3_licence_wire_round_trips_in_its_documented_spellings() {
    // S3's plan, E2 and E3; decisions-log item 153 (3).
    use gp_api::{BeaconSummary, GetBriefingResponse, GetRecapResponse, LicenceAward};
    use gp_v1::Licence;

    round_trips(
        &GetBriefingResponse {
            licences_held: vec![Licence::ResonanceSpire.into()],
            ..GetBriefingResponse::default()
        },
        r#"{"licences_held":["RESONANCE_SPIRE"]}"#,
        &["licences_held"],
    );

    // Each row names its seat, because the list at match end is every seat's.
    round_trips(
        &GetRecapResponse {
            licences_awarded: vec![
                LicenceAward {
                    seat: "seat.0".to_owned(),
                    licence: Licence::ResonanceSpire.into(),
                    round_awarded: 2,
                },
                LicenceAward {
                    seat: "seat.1".to_owned(),
                    licence: Licence::ResonanceSpire.into(),
                    round_awarded: 3,
                },
            ],
            ..GetRecapResponse::default()
        },
        concat!(
            r#"{"licences_awarded":["#,
            r#"{"seat":"seat.0","licence":"RESONANCE_SPIRE","round_awarded":2},"#,
            r#"{"seat":"seat.1","licence":"RESONANCE_SPIRE","round_awarded":3}]}"#
        ),
        &["licences_awarded", "seat", "licence", "round_awarded"],
    );

    // The radius has presence: another seat's beacon leaves it unset, which is
    // not a radius of 0.
    round_trips(
        &BeaconSummary {
            beacon_id: "b_00".to_owned(),
            sphere_radius_voxels: Some(36),
            ..BeaconSummary::default()
        },
        r#"{"beacon_id":"b_00","sphere_radius_voxels":36}"#,
        &["sphere_radius_voxels"],
    );

    // The wire drops the prefix, as it does for every enum (item 80), and the
    // spelling it answers is the blueprint's own id.
    assert_eq!(
        scope::wire_name("gp.v1.Licence", "RESONANCE_SPIRE"),
        "resonance_spire"
    );
    assert_eq!(
        scope::from_wire_name("gp.v1.Licence", "resonance_spire").as_deref(),
        Some("RESONANCE_SPIRE")
    );
}

/// **Every licence the schema names is one this build reads**, and each
/// round-trips on the wire, so a value the schema adds cannot be left out of
/// the doctrine's list, which the operator reads a held licence by.
#[test]
fn every_licence_the_schema_names_is_read_and_spelt_one_way() {
    use pharmakos_proto::doctrine::Licence;
    let named = pharmakos_proto::descriptor::schema()
        .enumeration("gp.v1.Licence")
        .expect("the licence enum");
    let mut read = Vec::new();
    for value in &named.values {
        let licence = gp_v1::Licence::try_from(value.number).expect("a value the build names");
        assert_eq!(licence.as_str_name(), value.name);
        let wire = scope::wire_name("gp.v1.Licence", &value.name);
        assert_eq!(
            scope::from_wire_name("gp.v1.Licence", &wire).as_deref(),
            Some(value.name.as_str())
        );
        if let Some(known) = Licence::of_wire(licence) {
            assert_eq!(known.wire(), licence);
            read.push(known);
        } else {
            assert_eq!(licence, gp_v1::Licence::Unspecified);
        }
    }
    assert_eq!(read, Licence::ALL);
    assert_eq!(
        scope::wire_name("gp.v1.Licence", "SENSOR_SPIRE"),
        "sensor_spire"
    );
    assert_eq!(
        scope::wire_name("gp.v1.Licence", "RADIO_MAST"),
        "radio_mast"
    );
}

/// M7's `sense1b3`: a line told late says when what it tells was seen and where
/// the Stake stands that it was brought to.
#[test]
fn a_line_told_late_round_trips_with_its_two_times_and_its_stake() {
    round_trips(
        &gp_api::Event {
            at_ms: 9_000,
            kind: "killing_shot".to_owned(),
            text: "Fire.".to_owned(),
            seen_ms: Some(4_000),
            told_at: Some(gp_v1::Voxel { x: 1, y: 2, z: 3 }),
            ..gp_api::Event::default()
        },
        concat!(
            r#"{"at_ms":9000,"kind":"killing_shot","text":"Fire.","seen_ms":4000,"#,
            r#""told_at":{"x":1,"y":2,"z":3}}"#
        ),
        &["seen_ms", "told_at"],
    );
}

#[test]
fn the_s3_ledger_memos_round_trip_in_their_documented_spellings() {
    // S3's plan, E5: on the feed as a kind of its own, and listed on the recap.
    // `Payload` is the oneof later kinds join, so an event carries one payload,
    // and the JSON key is still the arm's own name.
    use gp_api::event::Payload;
    use gp_api::ledger_memo::Id;
    use gp_api::{Event, GetRecapResponse, LedgerMemo};

    let memo = LedgerMemo {
        id: Id::PowerShortfall.into(),
        text: "Notice of shortfall.".to_owned(),
        round: None,
    };
    round_trips(
        &Event {
            at_ms: 42_000,
            kind: "ledger_memo".to_owned(),
            text: "Notice of shortfall.".to_owned(),
            at: None,
            payload: Some(Payload::LedgerMemo(memo.clone())),
            caption: None,
            seen_ms: None,
            told_at: None,
        },
        concat!(
            r#"{"at_ms":42000,"kind":"ledger_memo","text":"Notice of shortfall.","#,
            r#""ledger_memo":{"id":"POWER_SHORTFALL","text":"Notice of shortfall."}}"#
        ),
        &["ledger_memo", "id"],
    );
    // The watch pass's W4: a caption, in the reading seat's own words.
    round_trips(
        &Event {
            at_ms: 9_000,
            kind: "unit_destroyed".to_owned(),
            text: "A unit of seat 1 was destroyed.".to_owned(),
            at: None,
            payload: None,
            caption: Some("Easy's Raider is down.".to_owned()),
            seen_ms: None,
            told_at: None,
        },
        concat!(
            r#"{"at_ms":9000,"kind":"unit_destroyed","text":"A unit of seat 1 was destroyed.","#,
            r#""caption":"Easy's Raider is down."}"#
        ),
        &["caption"],
    );
    round_trips(
        &GetRecapResponse {
            ledger_memos: vec![memo.clone()],
            ..GetRecapResponse::default()
        },
        concat!(
            r#"{"ledger_memos":[{"id":"POWER_SHORTFALL","#,
            r#""text":"Notice of shortfall."}]}"#
        ),
        &["ledger_memos"],
    );
    // In a recap, the round whose Push issued it (the watch pass's W5b).
    round_trips(
        &LedgerMemo {
            round: Some(2),
            ..memo
        },
        r#"{"id":"POWER_SHORTFALL","text":"Notice of shortfall.","round":2}"#,
        &["round"],
    );

    // Decision 4's four triggers, each with its wire spelling, and a sentinel.
    for (value, wire) in [
        ("POWER_SHORTFALL", "power_shortfall"),
        ("DARK_STAKE", "dark_stake"),
        ("FIRST_DEATH", "first_death"),
        ("FIRST_LICENCE", "first_licence"),
    ] {
        assert_eq!(scope::wire_name("gp.api.v1.LedgerMemo.Id", value), wire);
    }
}

#[test]
fn m7s_sensing_fields_round_trip_in_their_documented_spellings() {
    // M7's `sense2`: when a seat was told what it knows, whether the look is
    // unconfirmed, and what of its own is out. Each age has presence, so an age
    // of 0 is not one left out.
    use gp_api::{BeaconSummary, Event, GetBriefingResponse, KnownGun, KnownStake, UnitsOut};

    round_trips(
        &KnownGun {
            told_age_ms: Some(0),
            unconfirmed: true,
            ..KnownGun::default()
        },
        r#"{"told_age_ms":0,"unconfirmed":true}"#,
        &["told_age_ms", "unconfirmed"],
    );
    round_trips(
        &KnownStake {
            told_age_ms: Some(0),
            unconfirmed: true,
            ..KnownStake::default()
        },
        r#"{"told_age_ms":0,"unconfirmed":true}"#,
        &["told_age_ms", "unconfirmed"],
    );
    round_trips(
        &BeaconSummary {
            told_age_ms: Some(0),
            unconfirmed: true,
            ..BeaconSummary::default()
        },
        r#"{"told_age_ms":0,"unconfirmed":true}"#,
        &["told_age_ms", "unconfirmed"],
    );
    // A look taken before the segment began is told a time below zero.
    round_trips(
        &Event {
            at_ms: 42_000,
            kind: "enemy_beacon_found".to_owned(),
            seen_ms: Some(-1_500),
            ..Event::default()
        },
        r#"{"at_ms":42000,"kind":"enemy_beacon_found","seen_ms":-1500}"#,
        &["seen_ms"],
    );
    round_trips(
        &GetBriefingResponse {
            units_out: vec![UnitsOut {
                beacon_id: "b_00".to_owned(),
                subtype: "scout".to_owned(),
                count: 2,
                longest_out_ms: 90_000,
            }],
            ..GetBriefingResponse::default()
        },
        concat!(
            r#"{"units_out":[{"beacon_id":"b_00","subtype":"scout","count":2,"#,
            r#""longest_out_ms":90000}]}"#
        ),
        &[
            "units_out",
            "beacon_id",
            "subtype",
            "count",
            "longest_out_ms",
        ],
    );
}

#[test]
fn m7s_remembered_contacts_round_trip_in_their_documented_spellings() {
    // M7's `sense2-seen`: what the view tells from memory, and the age steps.
    use gp_api::remembered_contact::AgeStep;
    use gp_api::{GetViewResponse, KnownGun, KnownStake, RememberedContact, ViewEntity};
    use pharmakos_proto::gp::v1::Voxel;

    round_trips(
        &GetViewResponse {
            remembered: vec![RememberedContact {
                id: "u_3".to_owned(),
                kind: gp_api::view_entity::Kind::Unit.into(),
                subtype: "raider".to_owned(),
                owner: "seat.1".to_owned(),
                at: Some(Voxel { x: 1, y: 2, z: 3 }),
                title: "Raider".to_owned(),
                seen_age_ms: 220_000,
                told_age_ms: Some(0),
                age_step: AgeStep::ThreeMinutes.into(),
                unconfirmed: true,
                marked_by: vec!["b_01".to_owned()],
                ..RememberedContact::default()
            }],
            ..GetViewResponse::default()
        },
        concat!(
            r#"{"remembered":[{"id":"u_3","kind":"UNIT","subtype":"raider","#,
            r#""owner":"seat.1","at":{"x":1,"y":2,"z":3},"title":"Raider","#,
            r#""seen_age_ms":220000,"told_age_ms":0,"age_step":"THREE_MINUTES","#,
            r#""unconfirmed":true,"marked_by":["b_01"]}]}"#
        ),
        &[
            "remembered",
            "seen_age_ms",
            "told_age_ms",
            "age_step",
            "unconfirmed",
            "marked_by",
        ],
    );
    round_trips(
        &KnownGun {
            age_step: AgeStep::Fresh.into(),
            ..KnownGun::default()
        },
        r#"{"age_step":"FRESH"}"#,
        &["age_step"],
    );
    round_trips(
        &KnownStake {
            age_step: AgeStep::Older.into(),
            ..KnownStake::default()
        },
        r#"{"age_step":"OLDER"}"#,
        &["age_step"],
    );
    round_trips(
        &ViewEntity {
            age_step: AgeStep::AMinute.into(),
            out_ms: Some(0),
            ..ViewEntity::default()
        },
        r#"{"age_step":"A_MINUTE","out_ms":0}"#,
        &["age_step", "out_ms"],
    );
}

#[test]
fn s3s_unspecified_values_keep_their_full_prefix() {
    for (enum_name, zero) in [
        ("gp.v1.Licence", "LICENCE_UNSPECIFIED"),
        ("gp.api.v1.LedgerMemo.Id", "ID_UNSPECIFIED"),
    ] {
        let declared = schema()
            .enumeration(enum_name)
            .unwrap_or_else(|| panic!("{enum_name} is in the schema"));
        assert_eq!(
            declared.value_by_name(zero).map(|value| value.number),
            Some(0),
            "{enum_name}'s zero is {zero}"
        );
    }
}

#[test]
fn resolve_refs_is_a_planning_method() {
    // A preview over the frozen world, taken with the playbook it previews:
    // the `plan` scope verify_plan and render_plan sit under, which an
    // advisor's token holds and a spectator's does not.
    assert_eq!(
        scope::required_scope(Method::ResolveRefs),
        Some(Scope::Plan)
    );
    assert_eq!(
        scope::wire_name("gp.api.v1.Method", Method::ResolveRefs.as_str_name()),
        "resolve_refs"
    );
}

/// The path `fingerprint::FINGERPRINT_FIELD` names is the field
/// `canonical_input` clears: the canonical text written from a stamped
/// playbook's bytes with it left out is `canonical_input`'s text (S3's
/// `vfyq`; PR #177's review asked for the path to have one home).
#[test]
fn the_fingerprint_field_is_the_one_canonical_input_clears() {
    let text = r#"{"meta":{"title":"t","fingerprint":"AAAAAAAAAAE=","author_kind":"HUMAN"},"kind":"PLAYBOOK"}"#;
    let playbook: Playbook = json::decode(text).expect("a playbook");
    let bytes = prost::Message::encode_to_vec(&playbook);
    let mut ours = String::new();
    json::write_wire_into(
        "gp.v1.Playbook",
        &bytes,
        fingerprint::FINGERPRINT_FIELD,
        &mut ours,
    )
    .expect("the path names a field");
    let theirs = fingerprint::canonical_input(&playbook).expect("the playbook writes");
    assert_eq!(ours.as_bytes(), theirs.as_slice());
    assert!(!ours.contains("fingerprint"), "{ours}");
}

/// A path that does not name a singular field by its `.proto` names is
/// refused with the codec's error, never read as "leave nothing out": a
/// misspelt fingerprint path would otherwise hash the fingerprint into
/// itself without a word.
#[test]
fn an_omit_path_that_names_no_singular_field_is_refused() {
    let playbook: Playbook =
        json::decode(r#"{"meta":{"title":"t"},"declarative":{"route":[{"label":"a"}]}}"#)
            .expect("a playbook");
    let bytes = prost::Message::encode_to_vec(&playbook);
    for path in [
        &["meta", "fingerprnt"][..],
        &["meat", "fingerprint"][..],
        &["meta", "title", "more"][..],
        &["declarative", "route", "label"][..],
        &["declarative", "route"][..],
        &["schemaVersion"][..],
        &[""][..],
    ] {
        let mut out = String::new();
        let refused = json::write_wire_into("gp.v1.Playbook", &bytes, path, &mut out);
        assert!(refused.is_err(), "{path:?} names no singular field");
    }
    // A singular field the bytes do not carry is still a field: nothing is
    // left out, and the text is the whole message's.
    for path in [
        &["schema_version"][..],
        &["meta", "fingerprint"][..],
        &[][..],
    ] {
        let mut out = String::new();
        json::write_wire_into("gp.v1.Playbook", &bytes, path, &mut out).expect("a field");
        assert_eq!(out, json::encode(&playbook).expect("it writes"), "{path:?}");
    }
}

/// S3's `mapw`: `gp.api.v1.MapFeature`'s two travel members' other states.
/// Unreachable writes `reachable: false` (explicit presence) and no time;
/// withheld, which is every feature outside a Lull, writes neither, so it
/// never reads as "unreachable".
#[test]
fn a_map_features_travel_states_round_trip() {
    use gp_api::map_feature::Kind;
    use gp_api::{GetMapSummaryResponse, MapFeature};

    let feature = |travel_ms: Option<i32>, reachable: Option<bool>| MapFeature {
        feature_id: "seam_3_4".to_owned(),
        kind: Kind::Seam.into(),
        grade: Richness::Rich.into(),
        x: 3,
        y: 4,
        live: true,
        covered: true,
        travel_ms,
        reachable,
    };
    round_trips(
        &GetMapSummaryResponse {
            features: vec![feature(None, Some(false))],
            ..GetMapSummaryResponse::default()
        },
        concat!(
            r#"{"features":[{"feature_id":"seam_3_4","kind":"SEAM","grade":"RICH","x":3,"y":4,"#,
            r#""live":true,"covered":true,"reachable":false}]}"#
        ),
        &["reachable"],
    );
    let withheld = GetMapSummaryResponse {
        features: vec![feature(None, None)],
        ..GetMapSummaryResponse::default()
    };
    round_trips(
        &withheld,
        concat!(
            r#"{"features":[{"feature_id":"seam_3_4","kind":"SEAM","grade":"RICH","x":3,"y":4,"#,
            r#""live":true,"covered":true}]}"#
        ),
        &["covered"],
    );
    let text = json::encode(&withheld).expect("encodes");
    assert!(
        !text.contains("reachable") && !text.contains("travel_ms"),
        "a withheld feature writes neither travel member: {text}"
    );
}

#[test]
fn the_probw_view_and_status_fields_round_trip_in_their_documented_spellings() {
    // S3's `probw`: `ViewEntity.building` (the discharged 9), the sphere, the
    // look and the title; `GetStatusResponse.preset` and `sealed_this_round`.
    use gp_api::view_entity::{Kind, Look, look::Shape};
    use gp_api::{GetStatusResponse, Preset, ViewEntity};

    round_trips(
        &ViewEntity {
            id: "s_2".to_owned(),
            kind: Kind::Structure.into(),
            subtype: "mortar".to_owned(),
            owner: "seat.0".to_owned(),
            hp: Some(40),
            max_hp: Some(500),
            building: Some(true),
            look: Some(Look {
                shape: Shape::Dish.into(),
                x: 1,
                y: 1,
                z: 1,
            }),
            title: "Mortar, going up".to_owned(),
            ..ViewEntity::default()
        },
        concat!(
            r#"{"id":"s_2","kind":"STRUCTURE","subtype":"mortar","owner":"seat.0","hp":40,"#,
            r#""max_hp":500,"building":true,"look":{"shape":"DISH","x":1,"y":1,"z":1},"#,
            r#""title":"Mortar, going up"}"#
        ),
        &["building", "look", "shape", "title"],
    );
    round_trips(
        &ViewEntity {
            id: "b_00".to_owned(),
            kind: Kind::Beacon.into(),
            sphere_radius_voxels: Some(24),
            title: "Beacon".to_owned(),
            ..ViewEntity::default()
        },
        r#"{"id":"b_00","kind":"BEACON","sphere_radius_voxels":24,"title":"Beacon"}"#,
        &["sphere_radius_voxels"],
    );
    round_trips(
        &GetStatusResponse {
            preset: Preset::Probation.into(),
            sealed_this_round: Some(true),
            ..GetStatusResponse::default()
        },
        r#"{"preset":"PROBATION","sealed_this_round":true}"#,
        &["preset", "sealed_this_round"],
    );
}
