// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's holdfast checks (S4's slice 2; `docs/design/holdfast.md`,
//! section 13; decisions-log item 260): a vouch at a Stake the Ledger has not
//! entered is refused (`E0517`); a rote whose cards need a grade its Stake may
//! not have when the row runs is warned on (`W0504`), with a Fix that vouches
//! first where the Ledger has entered the Stake; and a Sentry whose Stake
//! spares the seat's own units raises no arc warning.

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
            .install_rote(core, StructureKind::Sentry, cards)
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
        act: Act::Fire,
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
        act: Act::Fire,
    }];
    let (fires_on_friends, core) = a_core_with_a_sentry(Some(&raw_answered), true);
    assert_eq!(
        arcs(&fires_on_friends, core),
        1,
        "a card that fires on an answer fires on the seat's own"
    );
    // A row of this playbook installing a rote at the Stake may make it fire
    // on them from that row on: read as a hazard.
    let installs = playbook(&visit("v", "b_00", KIN));
    let scope = bare().with_beacon(own("b_00", (core.x, core.y, core.z), true));
    let (kin_vouched, _) = a_core_with_a_sentry(Some(&KIN_CARDS), true);
    let warned = check(&installs, &scope, &kin_vouched, Depth::Full)
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.starts_with("W071"))
        .count();
    assert_eq!(warned, 1, "an install there is read as a hazard");
    // A vouch there may wake a card that fires on an answer: read as a
    // hazard too.
    let (asleep, core) = a_core_with_a_sentry(Some(&raw_answered), false);
    assert_eq!(arcs(&asleep, core), 0, "at Unkeyed the card is skipped");
    let vouches = playbook(&visit("v", "b_00", VOUCH));
    let scope = bare().with_beacon(own("b_00", (core.x, core.y, core.z), true));
    let warned = check(&vouches, &scope, &asleep, Depth::Full)
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.starts_with("W071"))
        .count();
    assert_eq!(warned, 1, "the vouch may wake it");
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
