// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's holdfast checks (S4's slice 2; `docs/design/holdfast.md`,
//! section 13; decisions-log item 260): a vouch at a Stake the Ledger has not
//! entered is refused (`E0517`); a rote whose cards need a grade its Stake may
//! not have when the row runs is warned on (`W0504`), with a Fix that vouches
//! first where the Ledger has entered the Stake; and a Sentry whose Stake
//! spares the seat's own units raises no arc warning. Surety's Ledger (M4's
//! `sur2`; section 7; decisions-log item 317): an underwrite with no hand
//! vouch before it (`E0523`, `W0507`), and a rote's cards whose Vouched rests
//! on one guarantor (`W0508`) or on one underwrite this playbook presses
//! (`W0509`).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report."
)]

use pharmakos_proto::gp::api::v1::VerifyReport;
use pharmakos_proto::gp::api::v1::verify_plan::Depth;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_sim::holdfast::Press;
use pharmakos_sim::knowledge::SeatEconomy;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Kw, Money};
use pharmakos_sim::rote::{Act, Card, Reading};
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::snapshot::{SNAPSHOT_VERSION, Snapshot};
use pharmakos_sim::tables::{BeaconId, SeatId, StructureKind};
use pharmakos_sim::world::{World, WorldConfig};
use pharmakos_verifier::{Input, KnownBeacon, Ownership, Scope, StakeHoldfast, verify};
use std::path::PathBuf;

fn rules() -> RulesTable {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("rules")
        .join("rules.v1.json");
    RulesTable::load(&path).expect("the shipped rules table")
}

fn empty_snapshot() -> Vec<u8> {
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        ..Snapshot::default()
    }
    .to_bytes()
    .expect("the snapshot encodes")
}

fn own(id: &str, at: (i32, i32, i32), is_core: bool) -> KnownBeacon {
    KnownBeacon {
        beacon_id: id.to_owned(),
        owner: SeatId::new(0),
        side: Ownership::Own,
        mandate: MandateKind::Build,
        tags: Vec::new(),
        at: Voxel {
            x: at.0,
            y: at.1,
            z: at.2,
        },
        is_core,
    }
}

fn bare() -> Scope {
    Scope::new(
        SeatId::new(0),
        SeatEconomy {
            treasury: Money::new(200),
            supply: Kw::new(10),
            draw: Kw::new(4),
        },
    )
}

/// The seat's core `b_00` and an outpost `b_01`, neither vouched nor
/// entered.
fn scope() -> Scope {
    bare()
        .with_beacon(own("b_00", (80, 11, 55), true))
        .with_beacon(own("b_01", (120, 11, 55), false))
}

fn playbook(route: &str) -> String {
    format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"case","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{route}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
    )
}

/// A visit to `beacon` whose rows are `rows`.
fn visit(label: &str, beacon: &str, rows: &str) -> String {
    format!(
        r#"{{"label":"{label}","interface":{{"beacon":{{"beacon_id":"{beacon}"}},"rows":[{rows}]}}}}"#
    )
}

const VOUCH: &str = r#"{"press":{"kind":"VOUCH"}}"#;

/// `sentry.kin`: fire on what moves unanswered, hold fire on an answer.
const KIN: &str = r#"{"install_rote":{"rote":{"id":"sentry.kin","machine":"sentry","cards":[{"when":{"unanswered_in_arc":{}},"act":{"fire":{}}},{"when":{"answered":{}},"act":{"hold_fire":{}}}]}}}"#;

/// A raw card above a challenge: only card 2 needs Vouched.
const MIXED: &str = r#"{"install_rote":{"rote":{"id":"mixed","machine":"sentry","cards":[{"when":{"motion_in_arc":{}},"act":{"fire":{}}},{"when":{"unanswered_in_arc":{}},"act":{"fire":{}}}]}}}"#;

fn check(text: &str, scope: &Scope, snapshot: &[u8], depth: Depth) -> VerifyReport {
    let rules = rules();
    let input = Input::new(text.as_bytes(), snapshot, scope, &rules).expect("the input");
    verify(&input, depth)
}

/// Each diagnostic of `code`: its path and its Fix's patch, if any.
fn found(report: &VerifyReport, code: &str) -> Vec<(String, Option<String>)> {
    report
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == code)
        .map(|diagnostic| {
            (
                diagnostic.path.clone(),
                diagnostic
                    .suggestions
                    .first()
                    .map(|fix| fix.json_patch.clone()),
            )
        })
        .collect()
}

fn entered() -> StakeHoldfast {
    StakeHoldfast {
        vouched: false,
        entered: true,
        ..StakeHoldfast::default()
    }
}

#[test]
fn a_vouch_at_a_stake_the_ledger_has_not_entered_is_refused_at_quick() {
    let text = playbook(&visit("v", "b_01", VOUCH));
    let refused = check(&text, &scope(), &empty_snapshot(), Depth::Quick);
    assert_eq!(
        found(&refused, "E0517"),
        vec![(
            String::from("/declarative/route/0/interface/rows/0/press"),
            None
        )]
    );
    assert!(
        !refused.qualifies,
        "an error: it can never work in this Push"
    );

    let entered_scope = scope().with_holdfast("b_01", entered()).expect("own");
    let fine = check(&text, &entered_scope, &empty_snapshot(), Depth::Full);
    assert!(found(&fine, "E0517").is_empty());
    // A Stake the match setting vouched may be vouched again before the
    // Ledger has entered it: the press changes nothing and the sim accepts it.
    let already = scope()
        .with_holdfast(
            "b_01",
            StakeHoldfast {
                vouched: true,
                entered: false,
                ..StakeHoldfast::default()
            },
        )
        .expect("own");
    assert!(
        found(
            &check(&text, &already, &empty_snapshot(), Depth::Quick),
            "E0517"
        )
        .is_empty()
    );
    let warm = scope().with_enters_at_once(true);
    assert!(
        found(
            &check(&text, &warm, &empty_snapshot(), Depth::Quick),
            "E0517"
        )
        .is_empty()
    );
    // A press of no kind is the structure stage's.
    let none = playbook(&visit("v", "b_01", r#"{"press":{}}"#));
    let report = check(&none, &scope(), &empty_snapshot(), Depth::Quick);
    assert!(found(&report, "E0517").is_empty());
    assert_eq!(found(&report, "E0111").len(), 1, "{:?}", report.diagnostics);
}

#[test]
fn a_rote_above_its_stakes_grade_is_warned_on_with_a_vouch_first_where_one_can_come() {
    let rows_at = "/declarative/route/0/interface/rows";
    // Not entered: warned, and no Fix, since no vouch can come in this Push.
    let alone = playbook(&visit("v", "b_01", KIN));
    let report = check(&alone, &scope(), &empty_snapshot(), Depth::Quick);
    assert_eq!(
        found(&report, "W0504"),
        vec![(format!("{rows_at}/0/install_rote"), None)]
    );
    assert!(report.qualifies, "a warning");
    let message = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "W0504")
        .map(|diagnostic| diagnostic.message.clone())
        .expect("the warning");
    assert!(
        message.starts_with(
            "this rote's cards from card 1 on that need `b_01` to be Vouched (2 in all)"
        ),
        "{message}"
    );

    // Entered: the Fix adds the vouch before the row.
    let entered_scope = scope().with_holdfast("b_01", entered()).expect("own");
    let report = check(&alone, &entered_scope, &empty_snapshot(), Depth::Quick);
    let warned = found(&report, "W0504");
    assert_eq!(warned.len(), 1);
    let patch = warned
        .first()
        .and_then(|(_, patch)| patch.clone())
        .expect("a Fix");
    assert!(
        patch.contains(r#""op":"add""#)
            && patch.contains(&format!(r#""path":"{rows_at}/0""#))
            && patch.contains("VOUCH"),
        "{patch}"
    );
}

/// `W0504` counts a vouch that is sure to have committed before the install
/// row runs, and no other (decisions-log item 260 (3)).
#[test]
fn only_a_vouch_sure_to_come_first_silences_the_grade_warning() {
    let entered_scope = scope().with_holdfast("b_01", entered()).expect("own");
    // Vouched first in the same visit, or in an earlier step: nothing.
    let first = playbook(&visit("v", "b_01", &format!("{VOUCH},{KIN}")));
    assert!(
        found(
            &check(&first, &entered_scope, &empty_snapshot(), Depth::Quick),
            "W0504"
        )
        .is_empty()
    );
    // An earlier step's vouch is sure only when its failure ends the route:
    // under the default `on_fail`, SKIP, a failed step lets the route go on
    // to the install with no vouch.
    let aborting = format!(
        r#"{{"label":"a","on_fail":{{"action":"ABORT_ROUTE"}},"interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{VOUCH}]}}}}"#
    );
    let earlier = playbook(&format!("{aborting},{}", visit("b", "b_01", KIN)));
    assert!(
        found(
            &check(&earlier, &entered_scope, &empty_snapshot(), Depth::Quick),
            "W0504"
        )
        .is_empty()
    );
    let skipping = playbook(&format!(
        "{},{}",
        visit("a", "b_01", VOUCH),
        visit("b", "b_01", KIN)
    ));
    assert_eq!(
        found(
            &check(&skipping, &entered_scope, &empty_snapshot(), Depth::Quick),
            "W0504"
        )
        .len(),
        1,
        "a step that may fail and be skipped is no sure vouch"
    );
    // A rule's response may run before the route's vouch: warned.
    let handler = format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"case","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{aborting}],"handlers":[{{"id":"arm","when":{{"enemy_units_near":{{"near":{{"beacon_anchor":{{"beacon_id":"b_01"}}}},"radius_voxels":30,"count":{{"op":"GE","value":1}}}}}},"body":[{}],"resume":"CONTINUE","max_fires":1}}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#,
        visit("b", "b_01", KIN)
    );
    let report = check(&handler, &entered_scope, &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "W0504").len(), 1, "{:?}", report.diagnostics);
    // The Fix clears its own warning wherever it stands: a vouch earlier in
    // the same visit counts, guarded or in a response.
    let fixed_guarded = playbook(&format!(
        r#"{{"label":"a","skip_if":{{"treasury":{{"dollars":{{"op":"LT","value":50}}}}}},"interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{VOUCH},{KIN}]}}}}"#
    ));
    assert!(
        found(
            &check(
                &fixed_guarded,
                &entered_scope,
                &empty_snapshot(),
                Depth::Quick
            ),
            "W0504"
        )
        .is_empty()
    );
    // A vouch behind a `skip_if` may not come first: still warned.
    let guarded = playbook(&format!(
        r#"{{"label":"a","skip_if":{{"treasury":{{"dollars":{{"op":"LT","value":50}}}}}},"interface":{{"beacon":{{"beacon_id":"b_01"}},"rows":[{VOUCH}]}}}},{}"#,
        visit("b", "b_01", KIN)
    ));
    let report = check(&guarded, &entered_scope, &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "W0504").len(), 1, "{:?}", report.diagnostics);
}

/// The rest of `W0504`: a vouched Stake, and the count of cards above.
#[test]
fn a_vouched_stake_silences_the_grade_warning_and_the_count_is_the_cards_above() {
    let alone = playbook(&visit("v", "b_01", KIN));
    // Already vouched in the snapshot: nothing.
    let vouched = scope()
        .with_holdfast(
            "b_01",
            StakeHoldfast {
                vouched: true,
                entered: true,
                ..StakeHoldfast::default()
            },
        )
        .expect("own");
    assert!(
        found(
            &check(&alone, &vouched, &empty_snapshot(), Depth::Quick),
            "W0504"
        )
        .is_empty()
    );

    // A rote with one card above the grade says so.
    let mixed = playbook(&visit("v", "b_01", MIXED));
    let report = check(&mixed, &scope(), &empty_snapshot(), Depth::Quick);
    let message = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "W0504")
        .map(|diagnostic| diagnostic.message.clone())
        .expect("the warning");
    assert!(
        message.starts_with(
            "this rote's cards from card 2 on that need `b_01` to be Vouched (1 in all)"
        ),
        "{message}"
    );
}

/// A world whose seat 0 has a Sentry standing near its core, homed to it,
/// with `cards` installed at the core when given and the core vouched when
/// `vouched`: the snapshot and the core's place.
fn a_core_with_a_sentry(cards: Option<&[Card]>, vouched: bool) -> (Vec<u8>, Voxel) {
    let config = WorldConfig {
        match_seed: 0x00F1_2E00_C0DE_0001,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![60_000],
            round_limit: 3,
            first_round: None,
        },
    };
    let mut world = World::new(&config).expect("the world generates");
    let row = (0..world.beacons().ids().len())
        .find(|row| world.beacons().seats().get(*row) == Some(&0))
        .expect("seat 0's core");
    let core = BeaconId::new(world.beacons().ids().get(row).copied().expect("its id"));
    let [x, y, z] = world
        .beacons()
        .positions()
        .get(row)
        .copied()
        .expect("its place")
        .map(Fx::floor_voxels);
    let stand = world.standing_point([x, y.saturating_sub(8), 0]);
    world
        .raise_structure(SeatId::new(0), core, StructureKind::Sentry, stand)
        .expect("room for a Sentry");
    if let Some(cards) = cards {
        world
            .install_rote(
                core,
                pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
                cards,
            )
            .expect("the rote installs");
    }
    if vouched {
        assert!(world.press_directly(core, Press::Vouch));
    }
    let bytes = Snapshot::capture(&world)
        .expect("a world between ticks")
        .to_bytes()
        .expect("it encodes");
    (bytes, Voxel { x, y, z })
}

const KIN_CARDS: [Card; 2] = [
    Card {
        when: Reading::Answered,
        act: Act::HoldFire,
    },
    Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    },
];

#[test]
fn a_sentry_whose_stake_spares_its_own_units_raises_no_arc_warning() {
    let idle = playbook(r#"{"label":"wait","hold":{"ms":1000}}"#);
    let arcs = |snapshot: &[u8], core: Voxel| {
        let scope = bare().with_beacon(own("b_00", (core.x, core.y, core.z), true));
        check(&idle, &scope, snapshot, Depth::Full)
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code.starts_with("W071"))
            .count()
    };
    let (basic, core) = a_core_with_a_sentry(None, false);
    assert_eq!(
        arcs(&basic, core),
        1,
        "a basic Sentry fires on the seat's own"
    );
    let (kin_unkeyed, core) = a_core_with_a_sentry(Some(&KIN_CARDS), false);
    assert_eq!(
        arcs(&kin_unkeyed, core),
        0,
        "at Unkeyed the kin rote's cards are skipped and the Sentry holds its fire"
    );
    let (kin_vouched, core) = a_core_with_a_sentry(Some(&KIN_CARDS), true);
    assert_eq!(
        arcs(&kin_vouched, core),
        0,
        "at Vouched its own units answer"
    );
    let raw_answered = [Card {
        when: Reading::Answered,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    }];
    let (fires_on_friends, core) = a_core_with_a_sentry(Some(&raw_answered), true);
    assert_eq!(
        arcs(&fires_on_friends, core),
        1,
        "a card that fires on an answer fires on the seat's own"
    );
    let (asleep, core) = a_core_with_a_sentry(Some(&raw_answered), false);
    assert_eq!(arcs(&asleep, core), 0, "at Unkeyed the card is skipped");
}

/// The arc warnings, each its message and its beginner words, of `route`
/// against `snapshot`, whose seat 0 holds the core `b_00` at `core`.
fn arc_words(route: &str, snapshot: &[u8], core: Voxel) -> Vec<(String, String)> {
    let scope = bare().with_beacon(own("b_00", (core.x, core.y, core.z), true));
    check(&playbook(route), &scope, snapshot, Depth::Full)
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.starts_with("W071"))
        .map(|diagnostic| (diagnostic.message.clone(), diagnostic.beginner.clone()))
        .collect()
}

/// A rote a row installs at a Stake is read with the rote the Stake runs
/// now, at the grade a vouch row may raise it to (decisions-log item 280): the
/// Stake is spared only when every rote it may run spares the seat's own
/// units; a warning that stands on a Stake whose rote now fires, where every
/// rote installed there spares them, says which rote it may run until the
/// row.
#[test]
fn an_installed_rote_and_a_vouch_are_read_with_the_rote_the_stake_runs() {
    let idle = r#"{"label":"wait","hold":{"ms":1000}}"#;
    let raw_answered = [Card {
        when: Reading::Answered,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    }];

    let (basic, core) = a_core_with_a_sentry(None, false);
    let words = arc_words(idle, &basic, core);
    assert_eq!(words.len(), 1, "a basic Sentry fires on the seat's own");
    let (message, beginner) = words.first().expect("one");
    assert!(
        beginner.starts_with(
            "A gun whose rote fires on what moves fires on your own drones too; a kin rote \
             challenges first and spares them. "
        ),
        "{beginner}"
    );
    assert!(!message.contains(" until "), "{message}");

    // The kin rote installed at a Stake that runs the basic rote: the window
    // before the row is the warning, and it says so.
    let words = arc_words(&visit("v", "b_00", KIN), &basic, core);
    assert_eq!(words.len(), 1, "the basic rote fires until the row runs");
    let (message, _) = words.first().expect("one");
    assert!(
        message.contains(
            " (it may run the basic rote until a row of step 1 installs `sentry.kin` there), \
             and your beacon"
        ),
        "{message}"
    );

    // The kin rote again at a Stake that runs it: spared.
    let (kin_vouched, core) = a_core_with_a_sentry(Some(&KIN_CARDS), true);
    assert!(
        arc_words(&visit("v", "b_00", KIN), &kin_vouched, core).is_empty(),
        "every rote the Stake may run spares the seat's own"
    );

    // A rote that fires on what moves, installed at a Stake that runs the
    // kin rote: the installed rote is the hazard, and no `until` is said.
    let words = arc_words(&visit("v", "b_00", MIXED), &kin_vouched, core);
    assert_eq!(words.len(), 1, "the installed rote may fire on them");
    let (message, _) = words.first().expect("one");
    assert!(!message.contains(" until "), "{message}");

    // A vouch may wake a card that fires on an answer; it wakes none in the
    // kin rote.
    let (asleep, core) = a_core_with_a_sentry(Some(&raw_answered), false);
    assert_eq!(
        arc_words(&visit("v", "b_00", VOUCH), &asleep, core).len(),
        1,
        "the vouch may wake it"
    );
    let (kin_unkeyed, core) = a_core_with_a_sentry(Some(&KIN_CARDS), false);
    assert!(
        arc_words(&visit("v", "b_00", VOUCH), &kin_unkeyed, core).is_empty(),
        "at Vouched the kin rote's own units answer"
    );

    // The kin rote, installed where a vouch also wakes a card that fires on
    // an answer in the rote the Stake runs now: the window before the row is
    // the warning, said with the rote installed there.
    let both = format!("{VOUCH},{KIN}");
    let words = arc_words(&visit("v", "b_00", &both), &asleep, core);
    assert_eq!(words.len(), 1, "the rote it runs now may fire once vouched");
    let (message, _) = words.first().expect("one");
    assert!(
        message.contains(
            " (it may run the rote installed at its Stake until a row of step 1 installs \
             `sentry.kin` there), and"
        ),
        "{message}"
    );
}

/// `sentry.kin`'s rote, as an install row writes it.
const KIN_ROTE: &str = r#"{"id":"sentry.kin","machine":"sentry","cards":[{"when":{"unanswered_in_arc":{}},"act":{"fire":{}}},{"when":{"answered":{}},"act":{"hold_fire":{}}}]}"#;

/// A rote of one raw card: fire on what moves.
const RAW_ROTE: &str =
    r#"{"id":"raw","machine":"sentry","cards":[{"when":{"motion_in_arc":{}},"act":{"fire":{}}}]}"#;

/// An install row: `rote` when given, and a turn of the Sentry on `tower`'s
/// column to `turns` when given.
fn install(rote: Option<&str>, turn: Option<(Voxel, u32)>) -> String {
    let mut fields = Vec::new();
    if let Some(rote) = rote {
        fields.push(format!(r#""rote":{rote}"#));
    }
    if let Some((tower, turns)) = turn {
        fields.push(format!(
            r#""turn":{{"tower":{{"x":{},"y":{},"z":{}}},"rotation_quarter_turns":{turns}}}"#,
            tower.x, tower.y, tower.z
        ));
    }
    format!(r#"{{"install_rote":{{{}}}}}"#, fields.join(","))
}

/// A Build target raising a Sentry at `at`, facing `turns`.
fn raise(at: Voxel, turns: u32) -> String {
    format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"sentry","anchor":{{"voxel":{{"x":{},"y":{},"z":{}}}}},"rotation_quarter_turns":{turns}}}}}}}"#,
        at.x, at.y, at.z
    )
}

/// The arc warnings of a playbook of `steps` against `snapshot`, whose seat
/// 0 holds the core `b_00` at `core`: each its path and its message.
fn arcs_of(steps: &[String], snapshot: &[u8], core: Voxel) -> Vec<(String, String)> {
    let scope = bare().with_beacon(own("b_00", (core.x, core.y, core.z), true));
    check(&playbook(&steps.join(",")), &scope, snapshot, Depth::Full)
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.starts_with("W071"))
        .map(|diagnostic| (diagnostic.path.clone(), diagnostic.message.clone()))
        .collect()
}

/// Where a Stake's rote now fires on the seat's own units and a row of the
/// route installs a rote that spares them, a facing written at that row or
/// after it runs the sparing rote and is not warned on; one written before
/// it is warned on, and says which row ends the window (decisions-log item
/// 280).
#[test]
fn a_facing_written_once_a_sparing_rote_is_installed_is_not_warned_on() {
    let (basic, core) = a_core_with_a_sentry(None, false);
    // The standing Sentry's column, eight south of the core.
    let tower = Voxel {
        x: core.x,
        y: core.y.saturating_sub(8),
        z: core.z,
    };
    let turned = |rote: &str| {
        (0..4)
            .map(|turns| {
                let row = install(Some(rote), Some((tower, turns)));
                arcs_of(&[visit("v", "b_00", &row)], &basic, core).len()
            })
            .sum::<usize>()
    };
    assert!(
        turned(RAW_ROTE) >= 1,
        "a turn that installs a raw rote is warned on at a facing over the core"
    );
    assert_eq!(
        turned(KIN_ROTE),
        0,
        "a turn in the row that installs the kin rote faces the Sentry with it"
    );

    // Turned a step before the kin rote comes: warned on, with the window.
    let steps = [
        visit("t", "b_00", &install(None, Some((tower, 0)))),
        visit("k", "b_00", &install(Some(KIN_ROTE), None)),
    ];
    let arcs = arcs_of(&steps, &basic, core);
    let early = arcs
        .iter()
        .filter(|(path, _)| path.starts_with("/declarative/route/0/"))
        .collect::<Vec<_>>();
    assert_eq!(early.len(), 1, "{arcs:?}");
    let (_, message) = early.first().expect("one");
    assert!(
        message.contains(" (it may run the basic rote until a row of step 2 installs"),
        "{message}"
    );

    // A Sentry raised over the core: warned on when raised before the kin
    // rote is installed, not when raised in a later step.
    let site = Voxel {
        x: core.x,
        y: core.y.saturating_sub(4),
        z: core.z,
    };
    let raised = |steps: &[String]| {
        arcs_of(steps, &basic, core)
            .into_iter()
            .filter(|(path, _)| path.contains("/add_build_target/"))
            .count()
    };
    let raise_first = [
        visit("r", "b_00", &raise(site, 0)),
        visit("k", "b_00", &install(Some(KIN_ROTE), None)),
    ];
    assert_eq!(raised(&raise_first), 1, "raised before the kin rote comes");
    let install_first = [
        visit("k", "b_00", &install(Some(KIN_ROTE), None)),
        visit("r", "b_00", &raise(site, 0)),
    ];
    assert_eq!(raised(&install_first), 0, "raised once the kin rote runs");
}

/// The window names the first row of the route that installs a sparing
/// rote at the Stake.
#[test]
fn the_window_names_the_routes_first_install_at_the_stake() {
    let (basic, core) = a_core_with_a_sentry(None, false);
    let kin = install(Some(KIN_ROTE), None);
    let steps = [
        r#"{"label":"wait","hold":{"ms":1000}}"#.to_owned(),
        visit("a", "b_00", &kin),
        visit("b", "b_00", &kin),
    ];
    let arcs = arcs_of(&steps, &basic, core);
    let (_, message) = arcs.first().expect("the standing Sentry's warning");
    assert!(
        message.contains(" until a row of step 2 installs `sentry.kin` there)"),
        "{message}"
    );
}

/// The rotes the library ships that spare the seat's own units, installed
/// as the library writes them, raise no warning at a Stake that runs one.
#[test]
fn the_librarys_kin_and_mark_rotes_installed_raise_no_arc_warning() {
    let (kin_vouched, core) = a_core_with_a_sentry(Some(&KIN_CARDS), true);
    let library = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../library/rotes");
    for name in ["sentry.kin.jsonc", "sentry.mark.jsonc"] {
        let text = std::fs::read_to_string(library.join(name)).expect("the library's rote");
        let rote = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let arcs = arcs_of(
            &[visit("v", "b_00", &install(Some(&rote), None))],
            &kin_vouched,
            core,
        );
        assert!(arcs.is_empty(), "{name}: {arcs:?}");
    }
}

#[test]
fn every_holdfast_fact_of_the_view_moves_the_report_hash_and_the_default_is_no_fact() {
    let text = playbook(r#"{"label":"wait","hold":{"ms":1000}}"#);
    let hash = |scope: &Scope| check(&text, scope, &empty_snapshot(), Depth::Quick).report_hash;
    let plain = hash(&scope());
    let said_default = scope()
        .with_holdfast("b_01", StakeHoldfast::default())
        .expect("own");
    assert_eq!(hash(&said_default), plain, "the default facts are no fact");
    assert_ne!(
        hash(&scope().with_holdfast("b_01", entered()).expect("own")),
        plain
    );
    assert_ne!(
        hash(
            &scope()
                .with_holdfast(
                    "b_01",
                    StakeHoldfast {
                        vouched: true,
                        entered: false,
                        ..StakeHoldfast::default()
                    },
                )
                .expect("own")
        ),
        plain
    );
    assert_ne!(hash(&scope().with_enters_at_once(true)), plain);
    // M4's `sur0`: a ward is read as Vouched in force, so the same Stake
    // entered and warded is another view from the same Stake entered alone.
    // M4's `sur2`: a ward is told with its guarantors, which are in the view
    // too, so another guarantor is another view.
    let warded_under = |guarantor: &str| {
        surety_scope()
            .with_holdfast("b_02", ward())
            .and_then(|scope| scope.with_guarantors("b_02", vec![guarantor.to_owned()]))
            .expect("own")
    };
    assert_ne!(
        hash(&warded_under("b_00")),
        hash(
            &surety_scope()
                .with_holdfast("b_02", entered())
                .expect("own")
        )
    );
    assert_ne!(hash(&warded_under("b_00")), hash(&warded_under("b_03")));
    // A fact about a beacon the view does not hold as the seat's own is
    // refused.
    assert!(scope().with_holdfast("b_99", entered()).is_err());
    let enemy = scope().with_beacon(KnownBeacon {
        side: Ownership::EnemyKnown,
        owner: SeatId::new(1),
        ..own("e_01", (300, 300, 40), false)
    });
    assert!(enemy.with_holdfast("e_01", entered()).is_err());
}

/// The seat's core `b_00`, vouched by hand, and three outposts: `b_01`
/// (40 voxels from the core, outside its base holding of 24), and `b_02` and
/// `b_03` (15 and 20 voxels from it, inside), each entered.
fn surety_scope() -> Scope {
    let vouched = StakeHoldfast {
        vouched: true,
        entered: true,
        ..StakeHoldfast::default()
    };
    scope()
        .with_beacon(own("b_02", (95, 11, 55), false))
        .with_beacon(own("b_03", (100, 11, 55), false))
        .with_holdfast("b_00", vouched)
        .and_then(|scope| scope.with_holdfast("b_01", entered()))
        .and_then(|scope| scope.with_holdfast("b_02", entered()))
        .and_then(|scope| scope.with_holdfast("b_03", vouched))
        .expect("own")
}

/// An entered Stake that is a ward.
fn ward() -> StakeHoldfast {
    StakeHoldfast {
        warded: true,
        ..entered()
    }
}

const UNDERWRITE: &str = r#"{"press":{"kind":"UNDERWRITE"}}"#;

/// The message of the one diagnostic of `code`.
fn message(report: &VerifyReport, code: &str) -> String {
    let said: Vec<&str> = report
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == code)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(said.len(), 1, "one {code}: {said:?}");
    said.first()
        .map(|text| (*text).to_owned())
        .unwrap_or_default()
}

/// An underwrite needs a hand vouch at its Stake as a commission does: refused
/// where none can come first, with a Fix that vouches first where the Ledger
/// has entered the Stake, warned where the vouch is written but may come
/// after, and silent where the record holds one or the visit vouches first
/// (`holdfast.md`, section 7; the sim's `not_vouched_by_hand`).
#[test]
fn an_underwrite_needs_a_hand_vouch_first_as_a_commission_does() {
    let rows_at = "/declarative/route/0/interface/rows";
    // Not entered: no vouch can hold this round, so no Fix.
    let alone = playbook(&visit("v", "b_01", UNDERWRITE));
    let report = check(&alone, &scope(), &empty_snapshot(), Depth::Quick);
    assert_eq!(
        found(&report, "E0523"),
        vec![(format!("{rows_at}/0/press"), None)]
    );
    assert!(!report.qualifies, "a refusal");
    assert!(
        message(&report, "E0523").contains("since the Ledger has not entered it"),
        "{report:?}"
    );
    // Entered with no vouch row: refused, with the vouch as its Fix.
    let entered_scope = scope().with_holdfast("b_01", entered()).expect("own");
    let report = check(&alone, &entered_scope, &empty_snapshot(), Depth::Quick);
    let refused = found(&report, "E0523");
    assert_eq!(refused.len(), 1);
    let patch = refused
        .first()
        .and_then(|(_, patch)| patch.clone())
        .expect("a Fix");
    assert!(patch.contains("VOUCH"), "{patch}");
    assert!(
        message(&report, "E0523").contains("no row of this playbook vouches for it"),
        "{report:?}"
    );
    // A vouch written after the underwrite: warned.
    let after = playbook(&format!(
        "{},{}",
        visit("u", "b_01", UNDERWRITE),
        visit("v", "b_01", VOUCH)
    ));
    let report = check(&after, &entered_scope, &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "W0507").len(), 1, "{:?}", report.diagnostics);
    assert!(found(&report, "E0523").is_empty());
    // The vouch first in the visit, or held already: nothing to say.
    let first = playbook(&visit("v", "b_01", &format!("{VOUCH},{UNDERWRITE}")));
    let report = check(&first, &entered_scope, &empty_snapshot(), Depth::Quick);
    assert!(found(&report, "E0523").is_empty() && found(&report, "W0507").is_empty());
    let held = playbook(&visit("v", "b_00", UNDERWRITE));
    let report = check(&held, &surety_scope(), &empty_snapshot(), Depth::Quick);
    assert!(report.qualifies, "{:?}", report.diagnostics);
    assert!(found(&report, "E0523").is_empty() && found(&report, "W0507").is_empty());
}

/// A ward has Vouched in force, so a rote's cards there are not warned
/// skipped (`W0504`); where its Vouched rests on one guarantor, `W0508` names
/// it, and under two it says nothing, since one loss leaves the other
/// (`holdfast.md`, section 7).
#[test]
fn a_wards_cards_rest_on_its_guarantors_and_one_alone_is_named() {
    let at_ward = playbook(&visit("v", "b_02", KIN));
    let one = surety_scope()
        .with_holdfast("b_02", ward())
        .and_then(|scope| scope.with_guarantors("b_02", vec!["b_00".to_owned()]))
        .expect("own");
    let report = check(&at_ward, &one, &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0504").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(
        found(&report, "W0508"),
        vec![(
            "/declarative/route/0/interface/rows/0/install_rote".to_owned(),
            None
        )]
    );
    let said = message(&report, "W0508");
    assert!(
        said.starts_with(
            "`b_02` holds no hand vouch, so this rote's cards from card 1 on that need it \
             Vouched (2 in all) rest on one guarantor, `b_00`: if it falls,"
        ),
        "{said}"
    );
    // `b_03` underwritten as well: `b_01`, 20 voxels from it, is its ward.
    let two = surety_scope()
        .with_holdfast("b_02", ward())
        .and_then(|scope| scope.with_guarantors("b_02", vec!["b_03".to_owned(), "b_00".to_owned()]))
        .and_then(|scope| scope.with_holdfast("b_01", ward()))
        .and_then(|scope| scope.with_guarantors("b_01", vec!["b_03".to_owned()]))
        .expect("own");
    let report = check(&at_ward, &two, &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0504").is_empty() && found(&report, "W0508").is_empty(),
        "{:?}",
        report.diagnostics
    );
    // A vouch by hand first makes it no ward's question.
    let vouched_first = playbook(&visit("v", "b_02", &format!("{VOUCH},{KIN}")));
    let report = check(&vouched_first, &one, &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0508").is_empty(),
        "{:?}",
        report.diagnostics
    );
}

/// A ward that stands in its one guarantor's holding only by the ground a
/// Resonance Spire grows is warned with the Spire named (`holdfast.md`,
/// section 7: "the Ledger's warning names the Spire").
#[test]
fn a_ward_held_only_by_a_spire_is_warned_with_the_spire_named() {
    let at_ward = playbook(&visit("v", "b_01", KIN));
    let grown = core::num::NonZeroU32::new(45).expect("a radius");
    // `b_00` underwritten with its holding grown to 45 voxels: `b_01` (40
    // off) and `b_02` (15 off) are both its wards.
    let spire_held = surety_scope()
        .with_sphere_radius("b_00", grown)
        .and_then(|scope| scope.with_holdfast("b_01", ward()))
        .and_then(|scope| scope.with_guarantors("b_01", vec!["b_00".to_owned()]))
        .and_then(|scope| scope.with_holdfast("b_02", ward()))
        .and_then(|scope| scope.with_guarantors("b_02", vec!["b_00".to_owned()]))
        .expect("own");
    let report = check(&at_ward, &spire_held, &empty_snapshot(), Depth::Quick);
    assert!(
        message(&report, "W0508").contains(
            "rest on one guarantor, `b_00`, and on the Resonance Spire that grows its holding \
             to reach it: if either falls,"
        ),
        "{:?}",
        report.diagnostics
    );
    // Inside the base holding, the Spire is not named.
    let at_near = playbook(&visit("v", "b_02", KIN));
    let report = check(&at_near, &spire_held, &empty_snapshot(), Depth::Quick);
    assert!(
        !message(&report, "W0508").contains("Resonance Spire"),
        "{:?}",
        report.diagnostics
    );
}

/// A rote's cards at a Stake one underwrite of this playbook makes a ward are
/// warned as resting on that pledge (`W0509`) in `W0504`'s place; a pledge
/// whose holding does not take the Stake, or a Stake the Ledger has not
/// entered, leaves `W0504` as it was (`holdfast.md`, section 7).
#[test]
fn a_planned_underwrites_ward_is_warned_as_resting_on_the_pledge() {
    let pledge_then_rote = playbook(&format!(
        "{},{}",
        visit("u", "b_00", UNDERWRITE),
        visit("v", "b_02", KIN)
    ));
    let report = check(
        &pledge_then_rote,
        &surety_scope(),
        &empty_snapshot(),
        Depth::Quick,
    );
    assert!(
        found(&report, "W0504").is_empty(),
        "{:?}",
        report.diagnostics
    );
    let said = message(&report, "W0509");
    assert!(
        said.contains("rest on the underwrite this playbook presses at `b_00`: `b_02` is a ward"),
        "{said}"
    );
    // Outside the pledge's holding: no ward, so `W0504`.
    let far = playbook(&format!(
        "{},{}",
        visit("u", "b_00", UNDERWRITE),
        visit("v", "b_01", KIN)
    ));
    let report = check(&far, &surety_scope(), &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0509").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(found(&report, "W0504").len(), 1);
    // Two pledges that take it: it rests on neither alone, so `W0504`'s
    // "may" stands.
    let two = playbook(&format!(
        "{},{},{}",
        visit("u", "b_00", UNDERWRITE),
        visit("w", "b_03", UNDERWRITE),
        visit("v", "b_02", KIN)
    ));
    let report = check(&two, &surety_scope(), &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0509").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(found(&report, "W0504").len(), 1);
    // Not entered: never a ward this round.
    let unentered = surety_scope()
        .with_holdfast("b_02", StakeHoldfast::default())
        .expect("own");
    let report = check(
        &pledge_then_rote,
        &unentered,
        &empty_snapshot(),
        Depth::Quick,
    );
    assert!(
        found(&report, "W0509").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(found(&report, "W0504").len(), 1);
}

/// A ward's facts and its guarantors come from one pass in the sim, so a
/// view where they disagree, or a ward named as its own guarantor, is
/// refused (`ScopeError::WardDisagrees`, `ScopeError::GuarantorOfItself`).
#[test]
fn a_ward_and_its_guarantors_never_disagree() {
    let rules = rules();
    let text = playbook(r#"{"label":"wait","hold":{"ms":1000}}"#);
    let snapshot = empty_snapshot();
    let refused = |scope: &Scope| {
        Input::new(text.as_bytes(), &snapshot, scope, &rules)
            .err()
            .map(|error| format!("{error:?}"))
    };
    let unnamed = surety_scope().with_holdfast("b_02", ward()).expect("own");
    assert!(
        refused(&unnamed).is_some_and(|error| error.contains("WardDisagrees")),
        "a ward with no guarantor"
    );
    let no_ward = surety_scope()
        .with_guarantors("b_02", vec!["b_00".to_owned()])
        .expect("own");
    assert!(
        refused(&no_ward).is_some_and(|error| error.contains("WardDisagrees")),
        "guarantors of no ward"
    );
    assert!(
        surety_scope()
            .with_guarantors("b_02", vec!["b_02".to_owned()])
            .is_err(),
        "its own guarantor"
    );
    assert!(
        surety_scope()
            .with_guarantors("b_02", vec!["b_99".to_owned()])
            .is_err(),
        "a guarantor the view does not hold"
    );
    let named = surety_scope()
        .with_holdfast("b_02", ward())
        .and_then(|scope| scope.with_guarantors("b_02", vec!["b_00".to_owned()]))
        .expect("own");
    assert!(refused(&named).is_none(), "a ward told with its guarantor");
    // An empty list is no entry.
    assert!(
        named
            .clone()
            .with_guarantors("b_02", Vec::new())
            .expect("own")
            .guarantors_of("b_02")
            .is_empty()
    );
}

/// An underwrite at a ward is refused: a ward holds no hand vouch, so every
/// Stake is at most one step from a hand (`holdfast.md`, section 7). Under
/// Warm start a Stake the Ledger has not entered may still be vouched, so the
/// refusal carries the vouch as its Fix.
#[test]
fn an_underwrite_at_a_ward_is_refused_and_warm_start_offers_the_vouch() {
    let at_ward = playbook(&visit("v", "b_02", UNDERWRITE));
    let warded = surety_scope()
        .with_holdfast("b_02", ward())
        .and_then(|scope| scope.with_guarantors("b_02", vec!["b_00".to_owned()]))
        .expect("own");
    let report = check(&at_ward, &warded, &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "E0523").len(), 1, "{:?}", report.diagnostics);
    let unentered = playbook(&visit("v", "b_01", UNDERWRITE));
    let cold = check(&unentered, &scope(), &empty_snapshot(), Depth::Quick);
    assert_eq!(
        found(&cold, "E0523"),
        vec![(
            "/declarative/route/0/interface/rows/0/press".to_owned(),
            None
        )]
    );
    // Warm start, as the gateway tells it: every Stake entered.
    let warm_scope = scope()
        .with_enters_at_once(true)
        .with_holdfast("b_00", entered())
        .and_then(|scope| scope.with_holdfast("b_01", entered()))
        .expect("own");
    let warm = check(&unentered, &warm_scope, &empty_snapshot(), Depth::Quick);
    let refused = found(&warm, "E0523");
    assert_eq!(refused.len(), 1, "{:?}", warm.diagnostics);
    assert!(
        refused
            .first()
            .and_then(|(_, patch)| patch.as_deref())
            .is_some_and(|patch| patch.contains("VOUCH")),
        "{refused:?}"
    );
}

/// A planned guarantor whose own hand vouch is a row of the playbook counts
/// where the Ledger has entered it, and `W0509` carries `W0504`'s vouch Fix;
/// one the Ledger has not entered, or one with no vouch at all, is no
/// guarantor, so `W0504` stands.
#[test]
fn a_planned_guarantor_needs_a_vouch_that_can_hold_and_w0509_offers_the_vouch() {
    let entered_core = surety_scope()
        .with_holdfast("b_00", entered())
        .expect("own");
    let vouch_and_pledge = playbook(&format!(
        "{},{}",
        visit("u", "b_00", &format!("{VOUCH},{UNDERWRITE}")),
        visit("v", "b_02", KIN)
    ));
    let report = check(
        &vouch_and_pledge,
        &entered_core,
        &empty_snapshot(),
        Depth::Quick,
    );
    let warned = found(&report, "W0509");
    assert_eq!(warned.len(), 1, "{:?}", report.diagnostics);
    assert!(
        warned
            .first()
            .and_then(|(_, patch)| patch.as_deref())
            .is_some_and(|patch| patch.contains("VOUCH")
                && patch.contains("/declarative/route/1/interface/rows/0")),
        "{warned:?}"
    );
    assert!(found(&report, "W0504").is_empty());
    // Not entered (`b_03`, after `b_02` in entry order): its vouch cannot
    // hold, so it is no guarantor.
    let unentered_three = surety_scope()
        .with_holdfast("b_03", StakeHoldfast::default())
        .expect("own");
    let vouch_and_pledge_three = playbook(&format!(
        "{},{}",
        visit("u", "b_03", &format!("{VOUCH},{UNDERWRITE}")),
        visit("v", "b_02", KIN)
    ));
    let report = check(
        &vouch_and_pledge_three,
        &unentered_three,
        &empty_snapshot(),
        Depth::Quick,
    );
    assert!(
        found(&report, "W0509").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(found(&report, "W0504").len(), 1);
    // A gone beacon's name holds no place, so it is no guarantor.
    let gone = playbook(&format!(
        "{},{}",
        visit("u", "b_09", &format!("{VOUCH},{UNDERWRITE}")),
        visit("v", "b_02", KIN)
    ));
    let report = check(&gone, &entered_core, &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0509").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(found(&report, "W0504").len(), 1);
    // No vouch at all.
    let pledge_alone = playbook(&format!(
        "{},{}",
        visit("u", "b_00", UNDERWRITE),
        visit("v", "b_02", KIN)
    ));
    let report = check(
        &pledge_alone,
        &entered_core,
        &empty_snapshot(),
        Depth::Quick,
    );
    assert!(
        found(&report, "W0509").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(found(&report, "W0504").len(), 1);
}

/// A ward with one guarantor today whose playbook pledges a second that
/// covers it, sure to run before the row (an earlier route step whose
/// failure ends the route), rests on neither alone, so `W0508` says nothing;
/// a pledge that may not have run first leaves it.
#[test]
fn a_second_guarantor_pledged_in_the_playbook_silences_w0508() {
    let one = surety_scope()
        .with_holdfast("b_02", ward())
        .and_then(|scope| scope.with_guarantors("b_02", vec!["b_00".to_owned()]))
        .expect("own");
    let sure = format!(
        r#"{{"label":"u","on_fail":{{"action":"ABORT_ROUTE"}},"interface":{{"beacon":{{"beacon_id":"b_03"}},"rows":[{UNDERWRITE}]}}}}"#
    );
    let second = playbook(&format!("{sure},{}", visit("v", "b_02", KIN)));
    let report = check(&second, &one, &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0508").is_empty() && found(&report, "W0504").is_empty(),
        "{:?}",
        report.diagnostics
    );
    // Under the default `on_fail`, SKIP, the pledge may not have run.
    let maybe = playbook(&format!(
        "{},{}",
        visit("u", "b_03", UNDERWRITE),
        visit("v", "b_02", KIN)
    ));
    let report = check(&maybe, &one, &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "W0508").len(), 1, "{:?}", report.diagnostics);
    // After the row: not yet a guarantor when the row runs.
    let after = playbook(&format!("{},{sure}", visit("v", "b_02", KIN)));
    let report = check(&after, &one, &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "W0508").len(), 1, "{:?}", report.diagnostics);
    // A pledge again at the guarantor it has is no second one.
    let again = playbook(&format!(
        "{},{}",
        sure.replace("b_03", "b_00"),
        visit("v", "b_02", KIN)
    ));
    let report = check(&again, &one, &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "W0508").len(), 1, "{:?}", report.diagnostics);
}

/// A Proving House's Build target at `b_01`, as each row writes one.
const HOUSE_TARGET: &str = r#"{"blueprint_id":"proving_house","anchor":{"voxel":{"x":122,"y":11,"z":55}},"line":"JUDGEMENT"}"#;

fn set_house() -> String {
    format!(r#"{{"set_mandate":{{"build":{{"targets":[{HOUSE_TARGET}]}}}}}}"#)
}

fn add_house() -> String {
    format!(r#"{{"add_build_target":{{"target":{HOUSE_TARGET}}}}}"#)
}

fn settings_house() -> String {
    format!(r#"{{"set_mandate_settings":{{"build":{{"targets":[{HOUSE_TARGET}]}}}}}}"#)
}

/// `W0510` (M5's `study2`): a House planned at a Stake below Vouched is
/// warned at the target's blueprint, by each row that plans one, with a Fix
/// that vouches first in the visit where a vouch can hold; the Fix, applied,
/// leaves no warning and no refusal; and a vouch the record or the playbook
/// holds anywhere quiets it.
#[test]
fn a_proving_house_at_a_stake_below_vouched_is_warned_with_a_vouch_first_where_one_can_come() {
    let rows_at = "/declarative/route/0/interface/rows";
    let house_at = format!("{rows_at}/0/set_mandate/build/targets/0/blueprint_id");
    // Not entered: warned, and no Fix, since no vouch can hold this Push.
    let alone = playbook(&visit("v", "b_01", &set_house()));
    let report = check(&alone, &scope(), &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "W0510"), vec![(house_at.clone(), None)]);
    assert!(report.qualifies, "a warning");
    // Entered: warned, with the vouch first, in this visit.
    let entered_scope = scope().with_holdfast("b_01", entered()).expect("own");
    let report = check(&alone, &entered_scope, &empty_snapshot(), Depth::Quick);
    let vouch_first = format!(r#"[{{"op":"add","path":"{rows_at}/0","value":{VOUCH}}}]"#);
    assert_eq!(
        found(&report, "W0510"),
        vec![(house_at.clone(), Some(vouch_first))]
    );
    // The Fix, applied by hand: the vouch, then the House.
    let fixed = playbook(&visit("v", "b_01", &format!("{VOUCH},{}", set_house())));
    let report = check(&fixed, &entered_scope, &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0510").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert!(
        found(&report, "E0517").is_empty(),
        "{:?}",
        report.diagnostics
    );
    assert!(report.qualifies);
    // Under Warm start every Stake is entered at once, so the Fix comes too.
    let warm = scope().with_enters_at_once(true);
    let report = check(&alone, &warm, &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0510")
            .first()
            .is_some_and(|(_, fix)| fix.is_some())
    );

    // Each row that plans a House at a Build Stake is read.
    let add = playbook(&visit("v", "b_01", &add_house()));
    assert_eq!(
        found(
            &check(&add, &scope(), &empty_snapshot(), Depth::Quick),
            "W0510"
        ),
        vec![(
            format!("{rows_at}/0/add_build_target/target/blueprint_id"),
            None
        )]
    );
    let settings = playbook(&visit("v", "b_01", &settings_house()));
    assert_eq!(
        found(
            &check(&settings, &scope(), &empty_snapshot(), Depth::Quick),
            "W0510"
        ),
        vec![(
            format!("{rows_at}/0/set_mandate_settings/build/targets/0/blueprint_id"),
            None
        )]
    );
    // Settings only edit a mandate the Stake is not on: at a Mine Stake the
    // House is raised by nothing this Push, so nothing is warned.
    let mine = bare()
        .with_beacon(own("b_00", (80, 11, 55), true))
        .with_beacon(KnownBeacon {
            mandate: MandateKind::Mine,
            ..own("b_01", (120, 11, 55), false)
        });
    assert!(
        found(
            &check(&settings, &mine, &empty_snapshot(), Depth::Quick),
            "W0510"
        )
        .is_empty()
    );
}

/// `W0510` is quieted by a vouch the playbook writes anywhere that can name
/// the Stake (later in the visit, an earlier visit, a selector), by the
/// record's vouch, by a ward, and by an underwrite the playbook plans that
/// would make the Stake a ward (M5's `study2`).
#[test]
fn a_proving_house_is_not_warned_where_a_vouch_or_surety_will_hold() {
    let alone = playbook(&visit("v", "b_01", &set_house()));
    let entered_scope = scope().with_holdfast("b_01", entered()).expect("own");
    assert_eq!(
        found(
            &check(&alone, &entered_scope, &empty_snapshot(), Depth::Quick),
            "W0510"
        )
        .len(),
        1
    );
    // A vouch quiets it wherever the playbook writes one, and the record's.
    for quiet in [
        playbook(&visit("v", "b_01", &format!("{},{VOUCH}", set_house()))),
        playbook(&format!(
            "{},{}",
            visit("a", "b_01", VOUCH),
            visit("b", "b_01", &set_house())
        )),
        playbook(&format!(
            r#"{{"label":"a","interface":{{"beacon":{{"safest":{{}}}},"rows":[{VOUCH}]}}}},{}"#,
            visit("b", "b_01", &set_house())
        )),
    ] {
        let report = check(&quiet, &entered_scope, &empty_snapshot(), Depth::Quick);
        assert!(found(&report, "W0510").is_empty(), "{quiet}");
    }
    let vouched = scope()
        .with_holdfast(
            "b_01",
            StakeHoldfast {
                vouched: true,
                entered: true,
                ..StakeHoldfast::default()
            },
        )
        .expect("own");
    let report = check(&alone, &vouched, &empty_snapshot(), Depth::Quick);
    assert!(found(&report, "W0510").is_empty());

    // A ward is Vouched in force, so its House studies: quiet. And a Stake an
    // underwrite this playbook plans would make a ward (`b_02`, inside the
    // vouched core's holding): quiet too, and warned without the underwrite.
    let at_b02 = playbook(&visit("v", "b_02", &set_house()));
    let warded = surety_scope()
        .with_holdfast("b_02", ward())
        .and_then(|scope| scope.with_guarantors("b_02", vec!["b_00".to_owned()]))
        .expect("own");
    let report = check(&at_b02, &warded, &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0510").is_empty(),
        "{:?}",
        report.diagnostics
    );
    let report = check(&at_b02, &surety_scope(), &empty_snapshot(), Depth::Quick);
    assert_eq!(found(&report, "W0510").len(), 1, "{:?}", report.diagnostics);
    let pledged = playbook(&format!(
        "{},{}",
        visit("u", "b_00", UNDERWRITE),
        visit("v", "b_02", &set_house())
    ));
    let report = check(&pledged, &surety_scope(), &empty_snapshot(), Depth::Quick);
    assert!(
        found(&report, "W0510").is_empty(),
        "{:?}",
        report.diagnostics
    );
}

/// `W0511` (M5's `study2`): a House in a new Stake's first Build targets is
/// warned, with no Fix, since the new Stake has no name a row can vouch by.
/// A vouch at a selector may name it, but holds only where the Ledger enters
/// a placed Stake at once (Warm start): only there does it quiet the warning.
#[test]
fn a_proving_house_at_a_new_stake_is_warned_unless_a_vouch_can_reach_it() {
    let placed = format!(
        r#"{{"label":"p","place_beacon":{{"at":{{"voxel":{{"x":120,"y":11,"z":60}}}},"initial":{{"mandate":{{"build":{{"targets":[{HOUSE_TARGET}]}}}}}}}}}}"#
    );
    let house_at = "/declarative/route/0/place_beacon/initial/mandate/build/targets/0/blueprint_id";
    let selector_vouch =
        format!(r#"{{"label":"s","interface":{{"beacon":{{"safest":{{}}}},"rows":[{VOUCH}]}}}}"#);
    let alone = playbook(&placed);
    let with_selector = playbook(&format!("{placed},{selector_vouch}"));
    let cold = scope();
    let warm = scope().with_enters_at_once(true);
    for (text, scope, warned) in [
        (&alone, &cold, true),
        (&with_selector, &cold, true),
        (&alone, &warm, true),
        (&with_selector, &warm, false),
    ] {
        let report = check(text, scope, &empty_snapshot(), Depth::Quick);
        let expected = if warned {
            vec![(String::from(house_at), None)]
        } else {
            Vec::new()
        };
        assert_eq!(found(&report, "W0511"), expected, "{text}");
    }
}
