// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's tampering warnings (`W0512`, `W0513`, `W0719`, `I0009`;
//! `crates/verifier/src/tampering.rs`) and the arc warnings on a gun that is
//! stripped: what raises each, what quiets it and what raises none. The
//! committed cases pin three reports byte for byte
//! (`w0512_a_stake_in_doubt_no_row_scans`,
//! `w0513_a_stake_whose_only_gun_is_stood_down`,
//! `w0719_a_strip_in_a_sentrys_arc`); this file holds the readings a case
//! cannot.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report."
)]

use pharmakos_proto::gp::api::v1::Diagnostic;
use pharmakos_proto::gp::api::v1::verify_plan::Depth;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_sim::holdfast::Grade;
use pharmakos_sim::knowledge::SeatEconomy;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Kw, Money};
use pharmakos_sim::rote::Machine;
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::snapshot::{SNAPSHOT_VERSION, Snapshot};
use pharmakos_sim::tables::{NOT_RUINED, QuarterTurns, SeatId, StructureKind};
use pharmakos_verifier::{
    Doubt, Input, KnownBeacon, KnownGun, Limits, Ownership, Roll, Scope, ScopeError, StakeHoldfast,
    verify,
};
use std::path::PathBuf;

/// The seat's own core's Stake, and its outpost's 40 columns east of it.
const HOME: (i32, i32, i32) = (80, 60, 40);
const POST: (i32, i32, i32) = (120, 60, 40);
/// The enemy Stake the rows strip.
const ENEMY: (i32, i32, i32) = (300, 300, 40);

fn rules() -> RulesTable {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("rules")
        .join("rules.v1.json");
    RulesTable::load(&path).expect("the shipped rules table")
}

fn voxel(at: (i32, i32, i32)) -> Voxel {
    Voxel {
        x: at.0,
        y: at.1,
        z: at.2,
    }
}

fn beacon(id: &str, side: Ownership, at: (i32, i32, i32)) -> KnownBeacon {
    let own = side == Ownership::Own;
    KnownBeacon {
        beacon_id: id.to_owned(),
        owner: SeatId::new(u8::from(!own)),
        side,
        mandate: if own {
            MandateKind::Build
        } else {
            MandateKind::Unspecified
        },
        tags: Vec::new(),
        at: voxel(at),
        is_core: id == "b_00",
    }
}

fn scope() -> Scope {
    Scope::new(
        SeatId::new(0),
        SeatEconomy {
            treasury: Money::new(200),
            supply: Kw::new(10),
            draw: Kw::new(4),
        },
    )
    .with_beacon(beacon("b_00", Ownership::Own, HOME))
    .with_beacon(beacon("b_01", Ownership::Own, POST))
    .with_beacon(beacon("e_01", Ownership::EnemyKnown, ENEMY))
}

/// `stake` joined and vouched, Commissioned in force, in doubt or not.
fn commissioned(scope: Scope, stake: &str, doubt: Doubt) -> Scope {
    scope
        .with_holdfast(
            stake,
            StakeHoldfast {
                vouched: true,
                entered: true,
                roll: Roll::Joined,
                warded: false,
                doubt,
            },
        )
        .expect("the Stake is the seat's own")
}

fn gun(kind: StructureKind, at: (i32, i32, i32), facing: Option<u32>, age_ms: u32) -> KnownGun {
    KnownGun {
        owner: SeatId::new(1),
        machine: Machine::Structure(kind),
        at: voxel(at),
        facing: facing.map(|turns| QuarterTurns::new(turns).expect("a quarter turn")),
        age_ms,
    }
}

/// One gun of seat 0's in [`snapshot`]: its kind, its place, the way it
/// faces, the Stake it is homed to, and whether it is stripped.
struct OwnGun(StructureKind, (i16, i16, i16), u8, u32, bool);

/// A rote the snapshot holds at a Stake: the Stake, the machine's kind id,
/// and its one card's reading and act.
struct Rote(u32, u8, u8, u8);

/// The frozen snapshot with the seat's two Stakes, vouched, commissioned and
/// entered, and `guns` and `rotes` on them.
fn snapshot(guns: &[OwnGun], rotes: &[Rote]) -> Vec<u8> {
    let raw = |voxels: i16| Fx::from_voxels(voxels).raw();
    let place = |at: (i16, i16, i16)| [raw(at.0), raw(at.1), raw(at.2)];
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        beacon_id: vec![1, 2],
        beacon_seat: vec![0, 0],
        beacon_hp: vec![100, 100],
        beacon_free: vec![0, 0],
        beacon_ordinal: vec![0, 1],
        beacon_pressed: vec![3, 3],
        beacon_pos: [place((80, 60, 40)), place((120, 60, 40))].concat(),
        structure_kind: guns.iter().map(|gun| gun.0.id()).collect(),
        structure_seat: vec![0; guns.len()],
        structure_free: vec![0; guns.len()],
        structure_hp: vec![100; guns.len()],
        structure_home: guns.iter().map(|gun| gun.3).collect(),
        structure_rotation: guns.iter().map(|gun| gun.2).collect(),
        structure_ruined_at: vec![NOT_RUINED; guns.len()],
        structure_pos: guns.iter().flat_map(|gun| place(gun.1)).collect(),
        structure_stripped: guns.iter().map(|gun| u8::from(gun.4)).collect(),
        rote_beacon: rotes.iter().map(|rote| rote.0).collect(),
        rote_kind: rotes.iter().map(|rote| rote.1).collect(),
        rote_reading: rotes.iter().map(|rote| rote.2).collect(),
        rote_act: rotes.iter().map(|rote| rote.3).collect(),
        ..Snapshot::default()
    }
    .to_bytes()
    .expect("the snapshot encodes")
}

fn playbook(route: &str) -> String {
    format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"case","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{route}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
    )
}

/// A visit to `stake` whose rows are `rows`. Its label tells two visits to one
/// Stake apart by the length of their rows, since a route names each step once.
fn visit(stake: &str, rows: &str) -> String {
    let length = rows.len();
    format!(
        r#"{{"label":"{stake}_{length}","interface":{{"beacon":{{"beacon_id":"{stake}"}},"rows":[{rows}]}},"on_fail":{{"action":"SKIP"}}}}"#
    )
}

const WAIT: &str = r#"{"label":"wait","hold":{"ms":1000}}"#;
const SCAN: &str = r#"{"press":{"kind":"SCAN"}}"#;
const STRIP: &str = r#"{"tamper":{"act":"STRIP_STAKE"}}"#;
/// Seat 0's Sentry told to hold its fire.
const STAND_DOWN: &str = r#"{"install_rote":{"rote":{"id":"sentry.stand_down","machine":"sentry","cards":[{"when":{"motion_in_arc":{}},"act":{"hold_fire":{}}}]}}}"#;

/// Seat 0's Sentry on its basic rote, which fires on what moves.
const BASIC: &str = r#"{"install_rote":{"rote":{"id":"sentry.basic","machine":"sentry","cards":[{"when":{"motion_in_arc":{}},"act":{"fire":{}}}]}}}"#;

/// Every diagnostic of `code`, from a playbook the Ledger would seal: one it
/// refuses may raise no warning, and would pass every check that none is.
fn of(code: &str, text: &str, scope: &Scope, snapshot: &[u8], depth: Depth) -> Vec<Diagnostic> {
    let rules = rules();
    let input = Input::new(text.as_bytes(), snapshot, scope, &rules).expect("the input");
    let found = verify(&input, depth).diagnostics;
    assert!(
        !found.iter().any(|found| found.code.starts_with('E')),
        "the Ledger refuses the playbook: {found:?}"
    );
    found
        .into_iter()
        .filter(|found| found.code == code)
        .collect()
}

fn full(code: &str, route: &str, scope: &Scope, snapshot: &[u8]) -> Vec<Diagnostic> {
    of(code, &playbook(route), scope, snapshot, Depth::Full)
}

/// A whole Stake's strip at `grade`, from the rules table.
fn strip_ms(grade: Grade) -> u32 {
    let message = rules().message().clone();
    let strip = message
        .tamper
        .and_then(|tamper| tamper.strip_core_ms)
        .expect("the tamper block");
    match grade {
        Grade::Unkeyed => strip.unkeyed,
        Grade::Vouched => strip.vouched,
        Grade::Commissioned => strip.commissioned,
    }
}

fn sentry_range() -> i32 {
    Limits::from_rules(&rules())
        .expect("the limits")
        .sentry_range_voxels()
}

/// The one diagnostic `found` holds.
fn only(found: &[Diagnostic]) -> &Diagnostic {
    assert_eq!(found.len(), 1, "{found:?}");
    found.first().expect("counted")
}

/// A strip written with no place before it is read wherever the work may keep
/// the commander round the key-core; a gun warns only where it may fire there:
/// in a Sentry's arc and never behind it, and within a gun's reach and never
/// past it. A Sentry only remembered is read every way round.
#[test]
fn a_strip_is_warned_only_where_a_known_gun_may_fire() {
    let none = snapshot(&[], &[]);
    let strip = visit("e_01", STRIP);
    let warned = |known: KnownGun| {
        let scope = scope().with_known_gun(known).expect("an enemy's gun");
        !full("W0719", &strip, &scope, &none).is_empty()
    };
    assert!(full("W0719", &strip, &scope(), &none).is_empty(), "no gun");
    // East is the way from (290, 300) to the key-core at (300, 300).
    let facing = |turns: u32| warned(gun(StructureKind::Sentry, (290, 300, 40), Some(turns), 0));
    assert!(facing(1), "in its arc");
    assert!(!facing(3), "behind it");
    assert!(
        warned(gun(StructureKind::Sentry, (290, 300, 40), None, 5_000)),
        "a facing nobody remembers is read every way round"
    );
    assert!(
        !warned(gun(StructureKind::Sentry, (200, 300, 40), None, 5_000)),
        "past its reach"
    );
    assert!(warned(gun(
        StructureKind::Autocannon,
        (300, 310, 40),
        None,
        0
    )));
    assert!(!warned(gun(
        StructureKind::Autocannon,
        (300, 400, 40),
        None,
        0
    )));
    // The core's own gun is a machine of the Stake's, where the Stake is a
    // core.
    assert!(warned(KnownGun {
        machine: Machine::Core,
        ..gun(StructureKind::Sentry, ENEMY, None, 0)
    }));
}

/// The commander stops within its reach of the key-core on the straight leg
/// from the last place the file names, so a gun just past its range of the
/// key-core itself warns on a walk that ends on the gun's side of it, and not
/// on one that ends on the other side; where the file names no place the
/// commander may stand on either side, so it warns.
#[test]
fn the_stand_is_read_on_the_leg_the_route_walks() {
    let none = snapshot(&[], &[]);
    let east = ENEMY.0 + sentry_range() + 2;
    let scope = scope()
        .with_known_gun(gun(StructureKind::Sentry, (east, ENEMY.1, 40), None, 5_000))
        .expect("an enemy's gun");
    let strip = visit("e_01", STRIP);
    let from = |x: i32| {
        let walk = format!(
            r#"{{"label":"walk","move":{{"to":{{"voxel":{{"x":{x},"y":{},"z":40}}}}}},"on_fail":{{"action":"SKIP"}}}}"#,
            ENEMY.1
        );
        full("W0719", &format!("{walk},{strip}"), &scope, &none).len()
    };
    assert_eq!(from(ENEMY.0 + 60), 1, "a walk from the gun's side");
    assert_eq!(from(ENEMY.0 - 60), 0, "a walk from the other side");
    assert_eq!(
        full("W0719", &strip, &scope, &none).len(),
        1,
        "no place named"
    );
    let seen = scope.with_commander(voxel((ENEMY.0 - 60, ENEMY.1, 40)));
    assert!(
        full("W0719", &strip, &seen, &none).is_empty(),
        "the first step walks from the commander's own place"
    );
}

/// The gun may be the very machine the row strips: with no place to walk from,
/// the commander stands somewhere round it, in its arc for some of them.
#[test]
fn a_sentry_stripped_from_an_unknown_side_is_warned_on() {
    let none = snapshot(&[], &[]);
    let strip = format!(
        r#"{{"tamper":{{"act":"STRIP_MACHINE","machine":{{"x":{},"y":{},"z":{}}}}}}}"#,
        ENEMY.0 + 6,
        ENEMY.1,
        ENEMY.2
    );
    let at = (ENEMY.0 + 6, ENEMY.1, ENEMY.2);
    let scope = scope()
        .with_known_gun(gun(StructureKind::Sentry, at, Some(2), 0))
        .expect("an enemy's gun");
    let found = full("W0719", &visit("e_01", &strip), &scope, &none);
    let message = &only(&found).message;
    assert!(
        !message.contains("about") && !message.contains("up to"),
        "one machine's strip has one time: {message}"
    );
}

/// One warning a row, at the gun first in column order, with the rest
/// counted; and the time is the handshake's and the work's.
#[test]
fn one_warning_names_one_gun_and_counts_the_rest() {
    let none = snapshot(&[], &[]);
    let scope = [
        gun(StructureKind::Autocannon, (305, 300, 40), None, 0),
        gun(StructureKind::Sentry, (295, 300, 40), Some(1), 0),
        gun(StructureKind::Mortar, (310, 300, 40), None, 60_000),
    ]
    .into_iter()
    .fold(scope(), |scope, gun| {
        scope.with_known_gun(gun).expect("an enemy's gun")
    })
    .with_enemy_grade("e_01", Grade::Unkeyed)
    .expect("an enemy's Stake");
    let found = full("W0719", &visit("e_01", STRIP), &scope, &none);
    let message = &only(&found).message;
    let handshake = rules()
        .message()
        .interface_times
        .expect("the interface times")
        .visit_handshake_ms;
    let stay = i64::from(strip_ms(Grade::Unkeyed)) + i64::from(handshake);
    assert!(
        message.contains(&format!("for about {stay} ms where"))
            && message
                .contains("seat 1's Sentry at (295, 300, 40), facing east, and 2 more enemy guns"),
        "{message}"
    );
}

/// A whole Stake's strip is priced by the grade in live sight, and by the
/// longest of the three where none is.
#[test]
fn a_whole_stakes_strip_is_priced_by_what_the_seat_sees() {
    let none = snapshot(&[], &[]);
    let said = |scope: &Scope| {
        only(&full("I0009", &visit("e_01", STRIP), scope, &none))
            .message
            .clone()
    };
    for grade in [Grade::Unkeyed, Grade::Vouched, Grade::Commissioned] {
        let seen = scope()
            .with_enemy_grade("e_01", grade)
            .expect("an enemy's Stake");
        let message = said(&seen);
        let ms = strip_ms(grade);
        assert!(
            message.contains(&format!("at {ms} ms")) && message.contains(&format!("{grade:?}")),
            "{message}"
        );
    }
    let longest = strip_ms(Grade::Commissioned);
    let unseen = said(&scope());
    assert!(
        unseen.contains(&format!("at {longest} ms")) && unseen.contains("does not see it now"),
        "{unseen}"
    );
    let machine = format!(
        r#"{{"tamper":{{"act":"STRIP_MACHINE","machine":{{"x":{},"y":{},"z":{}}}}}}}"#,
        ENEMY.0 + 4,
        ENEMY.1,
        ENEMY.2
    );
    assert!(
        full("I0009", &visit("e_01", &machine), &scope(), &none).is_empty(),
        "one machine's strip has one time"
    );
}

/// A Stake in doubt is warned on once, at its first visit of the route or at
/// the file's root; a scan written anywhere at its name, or at a visit whose
/// beacon the file does not name, quiets it, and so does its recycle. Its Fix
/// is a scan first in the visit the route makes, and it has none otherwise.
#[test]
fn a_stake_in_doubt_is_warned_until_a_row_scans_it() {
    let none = snapshot(&[], &[]);
    let doubted = commissioned(scope(), "b_01", Doubt::InDoubt);
    let found = |route: &str| full("W0512", route, &doubted, &none);

    let idle = found(WAIT);
    let idle = only(&idle);
    assert_eq!((idle.path.as_str(), idle.suggestions.len()), ("", 0));
    let empty = found(&visit("b_01", ""));
    let empty = only(&empty);
    assert_eq!(
        empty.path,
        "/declarative/route/0/interface/beacon/beacon_id"
    );
    let patch = |found: &Diagnostic| {
        found
            .suggestions
            .first()
            .expect("the scan Fix")
            .json_patch
            .clone()
    };
    assert_eq!(
        patch(empty),
        r#"[{"op":"add","path":"/declarative/route/0/interface/rows","value":[{"press":{"kind":"SCAN"}}]}]"#
    );
    let held = found(&visit("b_01", r#"{"set_priority":"HIGH"}"#));
    assert_eq!(
        patch(only(&held)),
        r#"[{"op":"add","path":"/declarative/route/0/interface/rows/0","value":{"press":{"kind":"SCAN"}}}]"#
    );

    assert!(found(&visit("b_01", SCAN)).is_empty(), "scanned");
    assert!(
        found(&visit("b_01", r#"{"recycle":{}}"#)).is_empty(),
        "recycled"
    );
    assert_eq!(found(&visit("b_00", SCAN)).len(), 1, "another Stake's scan");
    let unnamed = format!(
        r#"{{"label":"scan","interface":{{"beacon":{{"nearest":{{"filter":{{"side":"OWN"}}}}}},"rows":[{SCAN}]}},"on_fail":{{"action":"SKIP"}}}}"#
    );
    assert!(found(&unnamed).is_empty(), "it may reach the Stake");

    let calm = commissioned(scope(), "b_01", Doubt::Clear);
    assert!(full("W0512", WAIT, &calm, &none).is_empty(), "no doubt");
    // Only a Stake Commissioned in force marks for the network.
    assert!(idle.message.contains("contact"), "{}", idle.message);
    let raw = scope()
        .with_holdfast(
            "b_01",
            StakeHoldfast {
                doubt: Doubt::InDoubt,
                ..StakeHoldfast::default()
            },
        )
        .expect("the seat's own");
    let raw = full("W0512", WAIT, &raw, &none);
    assert!(
        !only(&raw).message.contains("contact"),
        "{}",
        only(&raw).message
    );
}

/// A Stake whose only gun the route stands down is warned on, and it is not
/// where another gun of the seat's that fires covers its key-core, where one
/// of its own guns still fires, or where the route recycles it.
#[test]
fn a_stake_stood_down_is_warned_unless_a_gun_that_fires_covers_it() {
    let east_of_post = OwnGun(StructureKind::Sentry, (130, 60, 40), 1, 2, false);
    let one = snapshot(&[east_of_post], &[]);
    let down = visit("b_01", STAND_DOWN);
    let found = full("W0513", &down, &scope(), &one);
    assert_eq!(
        only(&found).path,
        "/declarative/route/0/interface/rows/0/install_rote/rote"
    );
    assert!(full("W0513", WAIT, &scope(), &one).is_empty(), "it fires");

    // The core's autocannon, in reach of the outpost's key-core.
    let reach = i16::try_from(
        Limits::from_rules(&rules())
            .expect("the limits")
            .autocannon_range_voxels(),
    )
    .expect("a short range");
    let covered = |x: i16| {
        let guns = [
            OwnGun(StructureKind::Sentry, (130, 60, 40), 1, 2, false),
            OwnGun(StructureKind::Autocannon, (x, 60, 40), 0, 1, false),
        ];
        full("W0513", &down, &scope(), &snapshot(&guns, &[])).is_empty()
    };
    assert!(covered(120 - reach), "its reach takes in the key-core");
    assert!(!covered(120 - reach - 1), "one column short of it");

    let recycled = format!("{down},{}", visit("b_01", r#"{"recycle":{}}"#));
    assert!(full("W0513", &recycled, &scope(), &one).is_empty());
}

/// A stripped gun runs its basic rote, so one whose Stake's rote holds its
/// fire is warned on as a gun that fires on what moves, with a scan offered;
/// a scan in the route mends it, and the warning names the step; and one that
/// is not stripped is read on the rote installed, as ever.
#[test]
fn a_stripped_gun_is_read_on_its_basic_rote() {
    use pharmakos_sim::rote::{Act, Reading};
    let held = Rote(
        2,
        StructureKind::Sentry.id(),
        Reading::MotionInArc.id(),
        Act::HoldFire.id(),
    );
    // Facing west over its own key-core.
    let at = |stripped: bool| {
        snapshot(
            &[OwnGun(StructureKind::Sentry, (128, 60, 40), 3, 2, stripped)],
            &[Rote(held.0, held.1, held.2, held.3)],
        )
    };
    assert!(
        full("W0710", WAIT, &scope(), &at(false)).is_empty(),
        "its Stake's rote holds its fire"
    );
    let stripped = full("W0710", WAIT, &scope(), &at(true));
    let stripped = only(&stripped);
    assert!(
        stripped
            .message
            .contains("it was stripped, so it runs the basic rote until a scan"),
        "{}",
        stripped.message
    );
    assert!(
        stripped
            .suggestions
            .first()
            .is_some_and(|fix| fix.json_patch.contains(r#""kind":"SCAN""#)),
        "{stripped:?}"
    );
    let late = format!("{WAIT},{}", visit("b_01", SCAN));
    let mended = full("W0710", &late, &scope(), &at(true));
    assert!(
        only(&mended).message.contains("until step 2 mends it"),
        "{}",
        only(&mended).message
    );
    assert!(
        full("W0513", WAIT, &scope(), &at(true)).is_empty(),
        "a stripped gun fires on its basic rote, so its Stake is not stood down"
    );
    assert_eq!(
        full("W0513", WAIT, &scope(), &at(false)).len(),
        1,
        "and mended it holds its fire, where nothing else covers the key-core"
    );
}

/// A rote that fires on what moves, for the core's gun: `core.raw`'s.
const CORE_RAW: &str = r#"{"install_rote":{"rote":{"id":"core.raw","machine":"core","cards":[{"when":{"motion_in_reach":{}},"act":{"fire":{}}}]}}}"#;

/// [`snapshot`]'s bytes with each Stake's own gun stripped or not.
fn with_cores_stripped(bytes: &[u8], stripped: [u8; 2]) -> Vec<u8> {
    let mut snapshot = Snapshot::from_bytes(bytes).expect("it decodes");
    snapshot.beacon_stripped = stripped.to_vec();
    snapshot.to_bytes().expect("the snapshot encodes")
}

/// A stripped core's gun holds its fire on its basic rote, and not once a row
/// mends it: a rote that fires, installed by a row or there already and
/// brought back by a scan, is warned on as it is at a core nothing stripped.
#[test]
fn a_mend_that_leaves_a_core_firing_is_warned_on() {
    use pharmakos_sim::rote::{Act, Reading};
    let calm = snapshot(&[], &[]);
    let stripped = with_cores_stripped(&calm, [1, 0]);
    let install = visit("b_00", CORE_RAW);
    let found = |route: &str, bytes: &[u8]| full("W0710", route, &scope(), bytes).len();
    assert!(found(&install, &calm) > 0, "the hazard itself");
    assert_eq!(found(&install, &stripped), found(&install, &calm));
    assert_eq!(found(WAIT, &stripped), 0, "stripped, it holds its fire");

    let raw = snapshot(
        &[],
        &[Rote(
            1,
            Machine::Core.id(),
            Reading::MotionInReach.id(),
            Act::Fire(pharmakos_sim::rote::Shot::RAW).id(),
        )],
    );
    let raw = with_cores_stripped(&raw, [1, 0]);
    assert_eq!(found(WAIT, &raw), 0, "nothing mends it");
    assert!(found(&visit("b_00", SCAN), &raw) > 0, "a scan mends it");
    let unnamed = format!(
        r#"{{"label":"scan","interface":{{"beacon":{{"nearest":{{"filter":{{"side":"OWN"}}}}}},"rows":[{SCAN}]}},"on_fail":{{"action":"SKIP"}}}}"#
    );
    assert!(found(&unnamed, &raw) > 0, "a scan that may reach it");
}

/// The strip is blamed only where mending ends the hazard. A Sentry whose
/// Stake runs the basic rote fires on what moves once mended too: its warning
/// promises no end and its Fix is the recycle; and where a later row installs
/// the rote that spares, the warning runs to that row and not to the scan.
#[test]
fn a_mend_that_ends_nothing_is_not_said_to() {
    let bytes = snapshot(
        &[OwnGun(StructureKind::Sentry, (128, 60, 40), 3, 2, true)],
        &[],
    );
    let scan = visit("b_01", SCAN);
    let found = full("W0710", &scan, &scope(), &bytes);
    let found = only(&found);
    assert!(!found.message.contains("stripped"), "{}", found.message);
    assert!(
        found
            .suggestions
            .first()
            .is_some_and(|fix| fix.json_patch.contains("recycle_structure")),
        "{found:?}"
    );
    let later = format!("{scan},{}", visit("b_01", STAND_DOWN));
    let found = full("W0710", &later, &scope(), &bytes);
    let message = &only(&found).message;
    assert!(
        message.contains("until a row of step 2 installs") && !message.contains("stripped"),
        "{message}"
    );
}

/// What a Stake is left with is the last rote the route installs there, in
/// either order.
#[test]
fn the_last_rote_installed_is_what_a_stake_is_left_with() {
    let one = snapshot(
        &[OwnGun(StructureKind::Sentry, (130, 60, 40), 1, 2, false)],
        &[],
    );
    let route =
        |first: &str, then: &str| format!("{},{}", visit("b_01", first), visit("b_01", then));
    let down = full("W0513", &route(BASIC, STAND_DOWN), &scope(), &one);
    assert_eq!(
        only(&down).path,
        "/declarative/route/1/interface/rows/0/install_rote/rote"
    );
    assert!(full("W0513", &route(STAND_DOWN, BASIC), &scope(), &one).is_empty());
    // A row for a gun the Stake has none of is no reason its guns hold fire.
    let mortar = STAND_DOWN
        .replace("sentry", "mortar")
        .replace("motion_in_arc", "motion_in_reach");
    let held = snapshot(
        &[OwnGun(StructureKind::Sentry, (130, 60, 40), 1, 2, false)],
        &[Rote(
            2,
            StructureKind::Sentry.id(),
            pharmakos_sim::rote::Reading::MotionInArc.id(),
            pharmakos_sim::rote::Act::HoldFire.id(),
        )],
    );
    let found = full("W0513", &visit("b_01", &mortar), &scope(), &held);
    assert_eq!(only(&found).path, "", "the rote already there holds it");
}

/// Surety this playbook plans wakes the cards that need Vouched, so a Stake
/// it would cover is not stood down; without the underwrite it is.
#[test]
fn surety_a_playbook_plans_wakes_a_stakes_guns() {
    use pharmakos_sim::rote::{Act, Reading};
    let bytes = snapshot(
        &[OwnGun(StructureKind::Sentry, (130, 60, 40), 1, 2, false)],
        &[Rote(
            2,
            StructureKind::Sentry.id(),
            Reading::UnansweredInArc.id(),
            Act::Fire(pharmakos_sim::rote::Shot::RAW).id(),
        )],
    );
    let mut bytes = Snapshot::from_bytes(&bytes).expect("it decodes");
    bytes.beacon_pressed = vec![1, 0];
    let bytes = bytes.to_bytes().expect("it encodes");
    let entered = |vouched: bool| StakeHoldfast {
        vouched,
        entered: true,
        ..StakeHoldfast::default()
    };
    let near = |radius: u32| {
        scope()
            .with_holdfast("b_00", entered(true))
            .expect("the seat's own")
            .with_holdfast("b_01", entered(false))
            .expect("the seat's own")
            .with_sphere_radius("b_00", std::num::NonZeroU32::new(radius).expect("a radius"))
            .expect("the seat's own")
    };
    let pledge = visit("b_00", r#"{"press":{"kind":"UNDERWRITE"}}"#);
    let down = |route: &str, radius: u32| full("W0513", route, &near(radius), &bytes).len();
    assert_eq!(down(WAIT, 48), 1, "Unkeyed, its card sleeps");
    assert_eq!(down(&pledge, 48), 0, "covered, it fires on a stranger");
    assert_eq!(down(&pledge, 30), 1, "outside the guarantor's holding");
}

/// A gun at a Stake the route recycles goes with it, so it covers nothing.
#[test]
fn a_recycled_stakes_gun_covers_nothing() {
    let bytes = snapshot(
        &[
            OwnGun(StructureKind::Sentry, (70, 60, 40), 3, 1, false),
            OwnGun(StructureKind::Autocannon, (84, 60, 40), 0, 2, false),
        ],
        &[],
    );
    let down = visit("b_00", STAND_DOWN);
    assert!(full("W0513", &down, &scope(), &bytes).is_empty(), "covered");
    let gone = format!("{down},{}", visit("b_01", r#"{"recycle":{}}"#));
    assert_eq!(full("W0513", &gone, &scope(), &bytes).len(), 1);
}

/// A gun raised in place of a recycled one is one of its Stake's guns: a
/// Stake whose only gun the route replaces is warned on where the rote it is
/// left with holds the new gun's fire, and not where it fires; and a new gun
/// that fires covers a Stake stood down, as the old one did.
#[test]
fn a_gun_raised_in_place_of_a_recycled_one_is_its_stakes_gun() {
    let raise = |blueprint: &str, x: i32| {
        format!(
            r#"{{"recycle_structure":{{"structure":{{"x":{x},"y":60,"z":40}}}}}},{{"add_build_target":{{"target":{{"blueprint_id":"{blueprint}","anchor":{{"voxel":{{"x":{x},"y":60,"z":40}}}}}}}}}}"#
        )
    };
    let mortar = snapshot(
        &[OwnGun(StructureKind::Mortar, (130, 60, 40), 0, 2, false)],
        &[],
    );
    let rows = raise("sentry", 130);
    let found = full(
        "W0513",
        &visit("b_01", &format!("{rows},{STAND_DOWN}")),
        &scope(),
        &mortar,
    );
    assert_eq!(
        only(&found).path,
        "/declarative/route/0/interface/rows/2/install_rote/rote"
    );
    let fires = visit("b_01", &format!("{rows},{BASIC}"));
    assert!(full("W0513", &fires, &scope(), &mortar).is_empty());

    let two = snapshot(
        &[
            OwnGun(StructureKind::Sentry, (130, 60, 40), 1, 2, false),
            OwnGun(StructureKind::Mortar, (104, 60, 40), 0, 1, false),
        ],
        &[],
    );
    let down = visit("b_01", STAND_DOWN);
    let covered = |rows: &str| {
        let route = format!("{},{down}", visit("b_00", rows));
        full("W0513", &route, &scope(), &two).is_empty()
    };
    assert!(covered(&raise("autocannon", 104)), "the new one covers it");
    assert!(
        !covered(r#"{"recycle_structure":{"structure":{"x":104,"y":60,"z":40}}}"#),
        "and nothing does once the old one is gone"
    );
}

/// A rule's response runs only if the rule fires, and may start anywhere: a
/// strip there is read all round its target; a scan there quiets the doubt,
/// as one anywhere does; and of two rotes installed there, the one that fires
/// may wake a Stake's gun, so it quiets the warning, and the one that holds
/// may never run, so it raises none.
#[test]
fn a_rules_response_is_read_as_one_that_may_never_run() {
    let ruled = |route: &str, body: &str| {
        playbook(route).replace(
            "]},\"fallback\"",
            &format!(
                r#"],"handlers":[{{"id":"h","when":{{"cmdr_hp_pct":{{"cmp":"LE","pct":40}}}},"body":[{body}],"resume":"CONTINUE","cooldown_ms":5000,"max_fires":1}}]}},"fallback""#
            ),
        )
    };
    let none = snapshot(&[], &[]);
    let at_gun = scope()
        .with_commander(voxel((ENEMY.0 - 60, ENEMY.1, 40)))
        .with_known_gun(gun(
            StructureKind::Sentry,
            (ENEMY.0 + sentry_range() + 2, ENEMY.1, 40),
            None,
            5_000,
        ))
        .expect("an enemy's gun");
    let strip = ruled(WAIT, &visit("e_01", STRIP));
    assert_eq!(
        of("W0719", &strip, &at_gun, &none, Depth::Full).len(),
        1,
        "from any side"
    );

    let doubted = commissioned(scope(), "b_01", Doubt::InDoubt);
    let scan = ruled(WAIT, &visit("b_01", SCAN));
    assert!(of("W0512", &scan, &doubted, &none, Depth::Full).is_empty());

    let one = snapshot(
        &[OwnGun(StructureKind::Sentry, (130, 60, 40), 1, 2, false)],
        &[],
    );
    let wakes = ruled(&visit("b_01", STAND_DOWN), &visit("b_01", BASIC));
    assert!(of("W0513", &wakes, &scope(), &one, Depth::Full).is_empty());
    let holds = ruled(WAIT, &visit("b_01", STAND_DOWN));
    assert!(of("W0513", &holds, &scope(), &one, Depth::Full).is_empty());
}

/// Off the map is nowhere a commander stands: a Sentry at the edge that faces
/// off it covers none of the places round its neighbour.
#[test]
fn a_gun_that_covers_only_ground_off_the_map_is_no_hazard() {
    let edge = (2, 300, 40);
    let scope = |facing: u32| {
        Scope::new(
            SeatId::new(0),
            SeatEconomy {
                treasury: Money::new(200),
                supply: Kw::new(10),
                draw: Kw::new(4),
            },
        )
        .with_beacon(beacon("b_00", Ownership::Own, HOME))
        .with_beacon(beacon("e_01", Ownership::EnemyKnown, edge))
        .with_known_gun(gun(StructureKind::Sentry, (0, 300, 40), Some(facing), 0))
        .expect("an enemy's gun")
    };
    let none = snapshot(&[], &[]);
    let warned = |facing: u32| full("W0719", &visit("e_01", STRIP), &scope(facing), &none).len();
    assert_eq!((warned(1), warned(3)), (1, 0), "east and west");
}

/// The warnings are FULL's alone.
#[test]
fn a_quick_check_raises_none_of_them() {
    let none = snapshot(&[], &[]);
    let scope = commissioned(scope(), "b_01", Doubt::InDoubt)
        .with_known_gun(gun(StructureKind::Autocannon, ENEMY, None, 0))
        .expect("an enemy's gun");
    let text = playbook(&visit("e_01", STRIP));
    for code in ["W0512", "W0513", "W0719", "I0009"] {
        assert!(
            of(code, &text, &scope, &none, Depth::Quick).is_empty(),
            "{code}"
        );
    }
}

/// What the view refuses of an enemy's guns and grades, and what it keeps of
/// two sightings of one column: the freshest.
#[test]
fn the_view_refuses_a_gun_it_cannot_hold_and_keeps_the_freshest() {
    let own = KnownGun {
        owner: SeatId::new(0),
        ..gun(StructureKind::Mortar, ENEMY, None, 0)
    };
    assert_eq!(scope().with_known_gun(own).err(), Some(ScopeError::OwnGun));
    for known in [
        gun(StructureKind::Sentry, ENEMY, Some(1), 1),
        gun(StructureKind::Mortar, ENEMY, Some(1), 0),
    ] {
        assert_eq!(
            scope().with_known_gun(known).err(),
            Some(ScopeError::FacingUnknown),
            "a memory holds no facing, and a gun with no arc has none"
        );
    }
    assert_eq!(
        scope().with_enemy_grade("b_01", Grade::Vouched).err(),
        Some(ScopeError::NotEnemyBeacon("b_01".to_owned()))
    );
    let seen = gun(StructureKind::Sentry, ENEMY, Some(2), 0);
    let remembered = gun(StructureKind::Mortar, ENEMY, None, 9_000);
    for pair in [[seen, remembered], [remembered, seen]] {
        let scope = pair.into_iter().fold(scope(), |scope, gun| {
            scope.with_known_gun(gun).expect("an enemy's gun")
        });
        assert_eq!(scope.known_guns(), [seen]);
    }
}

/// Each of the three new facts is a `report_hash` input: two views that
/// differ in one alone never make one hash.
#[test]
fn every_new_fact_is_hashed() {
    let rules = rules();
    let none = snapshot(&[], &[]);
    let text = playbook(WAIT);
    let hash = |scope: &Scope| {
        let input = Input::new(text.as_bytes(), &none, scope, &rules).expect("the input");
        verify(&input, Depth::Full).report_hash
    };
    let seen = gun(StructureKind::Sentry, ENEMY, Some(1), 0);
    let with_gun = |gun| scope().with_known_gun(gun).expect("an enemy's gun");
    let with_grade = |grade| {
        scope()
            .with_enemy_grade("e_01", grade)
            .expect("an enemy's Stake")
    };
    let views = [
        scope(),
        commissioned(scope(), "b_01", Doubt::Clear),
        commissioned(scope(), "b_01", Doubt::InDoubt),
        with_gun(seen),
        with_gun(gun(StructureKind::Sentry, ENEMY, Some(2), 0)),
        with_gun(gun(StructureKind::Sentry, ENEMY, None, 1)),
        with_gun(gun(StructureKind::Sentry, ENEMY, None, 2)),
        with_gun(gun(StructureKind::Mortar, ENEMY, None, 0)),
        with_gun(KnownGun {
            owner: SeatId::new(2),
            ..seen
        }),
        with_grade(Grade::Unkeyed),
        with_grade(Grade::Vouched),
        with_grade(Grade::Commissioned),
    ];
    let mut hashes: Vec<String> = views
        .iter()
        .map(|scope| format!("{:?}", hash(scope)))
        .collect();
    let count = hashes.len();
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(hashes.len(), count);
}
