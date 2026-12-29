// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger reads the seat's picture as its machines will (M7's `sense2a`;
//! `docs/design/sensing.md`, sections 2, 3.1, 4, 4.1 and 7): `W0721`, `W0722`
//! and `W0723`, what raises each, what quiets it and what raises none, and the
//! two ages of an old look. The committed cases pin three reports byte for
//! byte (`w0721_a_forward_stake_raids_the_nearest_it_knows`,
//! `w0722_a_mortar_on_marks_over_its_own_raid` and
//! `w0723_a_wall_above_a_guns_eye`); this file holds the readings a case
//! cannot.
//!
//! And which looks are only rumour (M8's `rumour0`; the same, section 3.3):
//! `W0724`, whose own cases are here ([`RUMOURS`]), because no fixture of
//! `tests/verifier.rs`'s holds an unconfirmed look.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report."
)]

use pharmakos_proto::gp::api::v1::Diagnostic;
use pharmakos_proto::gp::api::v1::diagnostic::Severity;
use pharmakos_proto::gp::api::v1::verify_plan::Depth;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_proto::gp::v1::by_richness::Richness;
use pharmakos_proto::gp::v1::{Licence, Voxel};
use pharmakos_sim::attack::{Aim, AttackColumns, AttackTable};
use pharmakos_sim::knowledge::{AssetId, SeatEconomy};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Kw, Money};
use pharmakos_sim::rote::{Act, Reading, Shot};
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::snapshot::{SNAPSHOT_VERSION, Snapshot};
use pharmakos_sim::tables::{BeaconId, NO_WALL, NOT_RUINED, SeatId, StructureKind};
use pharmakos_verifier::{
    FeatureKind, Input, KnownBeacon, KnownCable, KnownFeature, Limits, Ownership, Roll, Scope,
    ScopeError, Sighted, Sighting, StakeHoldfast, verify,
};
use std::fs;
use std::path::{Path, PathBuf};

type At = (i16, i16, i16);

/// The seat's core, its outpost 40 columns east of it, and a third Stake.
const CORE: At = (80, 60, 40);
const POST: At = (120, 60, 40);
const THIRD: At = (120, 100, 40);
/// The enemy Stake, where the seat last saw it.
const ENEMY: At = (300, 300, 40);

fn rules() -> RulesTable {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("rules")
        .join("rules.v1.json");
    RulesTable::load(&path).expect("the shipped rules table")
}

fn limits() -> Limits {
    Limits::from_rules(&rules()).expect("the limits")
}

/// The reach window, as an age.
fn window() -> u32 {
    u32::try_from(limits().reach_memory_ms()).expect("a window above zero")
}

fn voxel(at: At) -> Voxel {
    Voxel {
        x: i32::from(at.0),
        y: i32::from(at.1),
        z: i32::from(at.2),
    }
}

fn stake(id: &str, at: At) -> KnownBeacon {
    let own = id.starts_with('b');
    KnownBeacon {
        beacon_id: id.to_owned(),
        owner: SeatId::new(u8::from(!own)),
        side: if own {
            Ownership::Own
        } else {
            Ownership::EnemyKnown
        },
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

fn bare() -> Scope {
    Scope::new(
        SeatId::new(0),
        SeatEconomy {
            treasury: Money::new(200_000),
            supply: Kw::new(200),
            draw: Kw::new(4),
        },
    )
}

/// The seat's three Stakes, each Commissioned in force, and the enemy's.
fn scope() -> Scope {
    let mut scope = bare()
        .with_beacon(stake("b_00", CORE))
        .with_beacon(stake("b_01", POST))
        .with_beacon(stake("b_02", THIRD))
        .with_beacon(stake("e_01", ENEMY));
    for id in ["b_00", "b_01", "b_02"] {
        scope = scope
            .with_holdfast(
                id,
                StakeHoldfast {
                    vouched: true,
                    entered: true,
                    roll: Roll::Joined,
                    ..StakeHoldfast::default()
                },
            )
            .expect("the Stake is the seat's own");
    }
    scope
}

fn cable(from: &str, to: &str, whole: bool, laid_by: &[&str]) -> KnownCable {
    KnownCable {
        from: from.to_owned(),
        to: to.to_owned(),
        whole,
        laid_by: laid_by.iter().map(|id| (*id).to_owned()).collect(),
    }
}

fn enemy_seen(age_ms: u32) -> Sighting {
    Sighting {
        what: Sighted::Beacon("e_01".to_owned()),
        at: voxel(ENEMY),
        age_ms,
    }
}

/// One gun of a seat's in [`Frozen`]: its seat, its kind, its place, the Stake
/// it is homed to, and whether it is stripped.
#[derive(Clone, Copy)]
struct Own(u8, StructureKind, At, u32, bool);

/// A wall a Build order holds: the Stake that holds it, its columns
/// `[min x, min y, max x, max y]` and its highest voxel.
#[derive(Clone, Copy)]
struct Walled(u32, [i16; 4], i16);

/// What the frozen snapshot holds beside the four Stakes, by raw id: 1, 2 and
/// 3 are the seat's and 9 the enemy's, which stands elsewhere than the seat
/// last saw it.
#[derive(Clone, Default)]
struct Frozen {
    guns: Vec<Own>,
    walls: Vec<Walled>,
    /// The Stakes whose mortars run a rote that fires on marks.
    on_marks: Vec<u32>,
    /// Each standing Attack order: its Stake, its target and its staging.
    raids: Vec<(u32, Aim, Option<[i16; 3]>)>,
    /// Where the seat's own sighting table has the enemy Stake.
    looks: Vec<At>,
}

/// Where the enemy's Stake truly stands in [`Frozen`].
const TRULY: At = (100, 60, 40);

impl Frozen {
    fn bytes(&self) -> Vec<u8> {
        let raw = |voxels: i16| Fx::from_voxels(voxels).raw();
        let place = |at: At| [raw(at.0), raw(at.1), raw(at.2)];
        let mut raids = AttackTable::with_room(8);
        for (stake, aim, staging) in &self.raids {
            let stake = BeaconId::new(*stake);
            raids.open(stake);
            let row = raids.row_mut(stake).expect("an open row");
            row.settings.aim = *aim;
            row.settings.staging = *staging;
        }
        let guns = &self.guns;
        let walls = &self.walls;
        Snapshot {
            version: SNAPSHOT_VERSION,
            match_seed: 0x0102_0304_0506_0708,
            tick: 3_600,
            beacon_id: vec![1, 2, 3, 9],
            beacon_seat: vec![0, 0, 0, 1],
            beacon_hp: vec![100; 4],
            beacon_free: vec![0; 4],
            beacon_ordinal: vec![0, 1, 2, 0],
            beacon_pressed: vec![3; 4],
            beacon_pos: [place(CORE), place(POST), place(THIRD), place(TRULY)].concat(),
            structure_kind: guns.iter().map(|gun| gun.1.id()).collect(),
            structure_seat: guns.iter().map(|gun| gun.0).collect(),
            structure_free: vec![0; guns.len()],
            structure_hp: vec![100; guns.len()],
            structure_home: guns.iter().map(|gun| gun.3).collect(),
            structure_rotation: vec![0; guns.len()],
            structure_ruined_at: vec![NOT_RUINED; guns.len()],
            structure_pos: guns.iter().flat_map(|gun| place(gun.2)).collect(),
            structure_stripped: guns.iter().map(|gun| u8::from(gun.4)).collect(),
            rote_beacon: self.on_marks.clone(),
            rote_kind: vec![mortar_machine(); self.on_marks.len()],
            rote_reading: vec![Reading::MarkedInRange.id(); self.on_marks.len()],
            rote_act: vec![Act::Fire(Shot::RAW).id(); self.on_marks.len()],
            // One row that is no wall before the walls, so a wall's columns
            // are read off its own row.
            target_beacon: std::iter::once(1)
                .chain(walls.iter().map(|wall| wall.0))
                .collect(),
            target_wall_top: std::iter::once(NO_WALL)
                .chain(walls.iter().map(|wall| wall.2))
                .collect(),
            target_area: std::iter::once([0; 4])
                .chain(walls.iter().map(|wall| wall.1))
                .flatten()
                .collect(),
            attack: AttackColumns::of(&raids),
            // Another seat's look first, at another place.
            sighting_seat: std::iter::once(2)
                .chain(self.looks.iter().map(|_| 0))
                .collect(),
            sighting_asset: vec![
                AssetId::of_beacon(BeaconId::new(9))
                    .expect("a beacon's id")
                    .raw();
                self.looks.len().saturating_add(1)
            ],
            sighting_at: std::iter::once(place(TRULY))
                .chain(self.looks.iter().map(|at| place(*at)))
                .flatten()
                .collect(),
            ..Snapshot::default()
        }
        .to_bytes()
        .expect("the snapshot encodes")
    }
}

/// A mortar's kind id among the machines a rote may name.
fn mortar_machine() -> u8 {
    pharmakos_sim::rote::Machine::Structure(StructureKind::Mortar).id()
}

fn playbook(route: &str) -> String {
    format!(
        r#"{{"schema_version":{{"major":1}},"meta":{{"title":"case","author_kind":"HUMAN"}},"kind":"PLAYBOOK","declarative":{{"route":[{route}]}},"fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
    )
}

/// A visit to `stake` whose rows are `rows`, its label telling two apart by
/// the length of their rows.
fn visit(stake: &str, rows: &str) -> String {
    visit_to(&format!(r#""beacon_id":"{stake}""#), stake, rows)
}

fn visit_to(reference: &str, name: &str, rows: &str) -> String {
    let length = rows.len();
    format!(
        r#"{{"label":"{name}_{length}","interface":{{"beacon":{{{reference}}},"rows":[{rows}]}},"on_fail":{{"action":"SKIP"}}}}"#
    )
}

/// An Attack mandate's settings: its target, and its staging point.
fn attack(target: &str, staging: At) -> String {
    let (x, y, z) = staging;
    format!(
        r#"{{"roe":"FREE_FIRE","attack":{{"target":{target},"retarget":"NONE","staging":{{"x":{x},"y":{y},"z":{z}}},"launch":{{"segment_ms":0}},"after_action":"RETURN_HOME","waves":1}}}}"#
    )
}

fn raid(target: &str, staging: At) -> String {
    format!(r#"{{"set_mandate":{}}}"#, attack(target, staging))
}

/// A Stake put up at (130, 70) with that raid as its first orders.
fn placed(target: &str) -> String {
    format!(
        r#"{{"label":"place","place_beacon":{{"at":{{"voxel":{{"x":130,"y":70,"z":40}}}},"initial":{{"mandate":{}}}}},"on_fail":{{"action":"SKIP"}}}}"#,
        attack(target, (132, 72, 40))
    )
}

const NEAREST: &str = r#"{"beacon":{"nearest":{"filter":{"side":"ENEMY_KNOWN"}}}}"#;
const NAMED: &str = r#"{"beacon":{"beacon_id":"e_01"}}"#;
const ANY_COMMANDER: &str = r#"{"enemy_commander":{}}"#;
const ONE_COMMANDER: &str = r#"{"enemy_commander":{"seat":1}}"#;
/// A place far from everything, as an Attack target.
const FAR_VOXEL: &str = r#"{"voxel":{"x":330,"y":330,"z":40}}"#;

/// Far from every gun here.
const FAR: At = (330, 330, 40);

/// A Build target that lays a cable from `from` to `to`.
fn lay(from: &str, to: &str) -> String {
    format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"cable","anchor":{{"beacon_anchor":{{"beacon_id":"{from}"}}}},"cable_to":{{"beacon_id":"{to}"}}}}}}}}"#
    )
}

fn raise(blueprint: &str, at: At) -> String {
    let (x, y, z) = at;
    format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"{blueprint}","anchor":{{"voxel":{{"x":{x},"y":{y},"z":{z}}}}}}}}}}}"#
    )
}

/// A wall from `min` to `max`, anchored at `anchor`.
fn wall(min: At, max: At, anchor: At) -> String {
    let corner = |at: At| format!(r#"{{"x":{},"y":{},"z":{}}}"#, at.0, at.1, at.2);
    format!(
        r#"{{"add_build_target":{{"target":{{"blueprint_id":"wall","anchor":{{"voxel":{}}},"wall_box":{{"min":{},"max":{}}}}}}}}}"#,
        corner(anchor),
        corner(min),
        corner(max)
    )
}

/// A rote for the mortars of a visited Stake, with one card.
fn mortar_rote(name: &str, when: &str, act: &str) -> String {
    format!(
        r#"{{"install_rote":{{"rote":{{"id":"{name}","machine":"mortar","cards":[{{"when":{{"{when}":{{}}}},"act":{{"{act}":{{}}}}}}]}}}}}}"#
    )
}

fn shells_marks() -> String {
    mortar_rote("mortar.far", "marked_in_range", "fire")
}

/// Every diagnostic of a playbook the Ledger would seal: one it refuses may
/// raise no warning, and would pass every check that none is.
fn all(route: &str, scope: &Scope, snapshot: &[u8], depth: Depth) -> Vec<Diagnostic> {
    let rules = rules();
    let text = playbook(route);
    let input = Input::new(text.as_bytes(), snapshot, scope, &rules).expect("the input");
    let found = verify(&input, depth).diagnostics;
    assert!(
        !found.iter().any(|found| found.code.starts_with('E')),
        "the Ledger refuses the playbook: {found:?}"
    );
    found
}

fn coded(code: &str, found: Vec<Diagnostic>) -> Vec<Diagnostic> {
    found
        .into_iter()
        .filter(|found| found.code == code)
        .collect()
}

fn full(code: &str, route: &str, scope: &Scope, frozen: &Frozen) -> Vec<Diagnostic> {
    coded(code, all(route, scope, &frozen.bytes(), Depth::Full))
}

fn only(found: &[Diagnostic]) -> &Diagnostic {
    let [one] = found else {
        panic!("one diagnostic, not {}: {found:?}", found.len());
    };
    assert_eq!(one.severity(), Severity::Warning);
    one
}

/// The freshness family's codes a playbook meets, in the order raised.
fn freshness(route: &str, scope: &Scope) -> Vec<String> {
    let quick = all(route, scope, &Frozen::default().bytes(), Depth::Quick);
    quick
        .into_iter()
        .filter(|found| {
            ["W0708", "W0709", "W0720", "W0721", "W0724"].contains(&found.code.as_str())
        })
        .map(|found| found.code)
        .collect()
}

// ---------------------------------------------------------------------------
// W0721: a Stake that will not hear of its target
// ---------------------------------------------------------------------------

/// A target the sim chooses, at a Stake that does not report to the seat, is
/// chosen from what that Stake's own group knows, so the seat's own looks are
/// not what the warning is about: `W0721` stands in for `W0709` and `W0720`,
/// whatever the seat has seen, and in QUICK as in FULL.
#[test]
fn a_target_the_sim_chooses_at_a_stake_out_of_touch_is_warned() {
    for (scope, why) in [
        (scope(), "never seen"),
        (scope().with_sighting(enemy_seen(0)), "in sight"),
        (
            scope().with_sighting(enemy_seen(window().saturating_add(1))),
            "seen long ago",
        ),
    ] {
        for route in [visit("b_01", &raid(NEAREST, FAR)), placed(NEAREST)] {
            assert_eq!(freshness(&route, &scope), ["W0721"], "{why}: {route}");
        }
    }

    let frozen = Frozen::default();
    let found = full(
        "W0721",
        &visit("b_01", &raid(NEAREST, FAR)),
        &scope(),
        &frozen,
    );
    let found = only(&found);
    assert_eq!(
        found.path,
        "/declarative/route/0/interface/rows/0/set_mandate/attack/target/beacon/nearest"
    );
    assert!(
        found
            .message
            .starts_with("no whole cable joins `b_01` to the Stakes that report to your seat"),
        "{}",
        found.message
    );
    // What the Stake sees for itself counts too, and any look sends a raid on
    // a beacon, which stands still.
    assert!(
        found.message.ends_with(
            "from what that Stake and any cabled to it have seen or been told, which may not be \
             what your seat knows; the force waits until they know of one."
        ),
        "{}",
        found.message
    );
    assert!(
        found.suggestions.is_empty(),
        "choosing a beacon would be ranking"
    );

    let found = full("W0721", &placed(NEAREST), &scope(), &frozen);
    assert!(
        only(&found).message.contains("the Stake this step places"),
        "{found:?}"
    );
}

/// The enemy commander with no seat named is chosen the same way. `W0708`,
/// about the seat's own looks, stands beside it as before.
#[test]
fn the_nearest_commander_at_a_stake_out_of_touch_is_warned_beside_w0708() {
    let hunt = visit("b_01", &raid(ANY_COMMANDER, FAR));
    assert_eq!(freshness(&hunt, &scope()), ["W0708", "W0721"]);
    let seen = scope().with_sighting(Sighting {
        what: Sighted::Commander(SeatId::new(1)),
        at: voxel(ENEMY),
        age_ms: 0,
    });
    assert_eq!(freshness(&hunt, &seen), ["W0721"]);
    let found = full("W0721", &hunt, &seen, &Frozen::default());
    // A commander moves, so the force waits for a recent look of one.
    let message = &only(&found).message;
    assert!(
        message.contains("the nearest enemy commander")
            && message.ends_with("the force waits until they know of one seen recently."),
        "{message}"
    );
    // One seat's commander is named, not chosen.
    assert!(freshness(&visit("b_01", &raid(ONE_COMMANDER, FAR)), &seen).is_empty());
}

/// A Stake that reports to the seat chooses from what the seat knows, so the
/// seat's own looks are warned of as before: the core, a Stake cabled to it
/// whole, through another or not, and one a cable being laid will join.
#[test]
fn a_stake_joined_to_the_seat_is_not_warned() {
    let at_the_post = visit("b_01", &raid(NEAREST, FAR));
    let with = |cables: &[KnownCable]| {
        cables.iter().cloned().fold(scope(), |scope, cable| {
            scope.with_cable(cable).expect("both ends are the seat's")
        })
    };
    for (scope, route, why) in [
        (scope(), visit("b_00", &raid(NEAREST, FAR)), "the core"),
        (
            with(&[cable("b_00", "b_01", true, &[])]),
            at_the_post.clone(),
            "cabled whole",
        ),
        (
            with(&[
                cable("b_00", "b_02", true, &[]),
                cable("b_01", "b_02", true, &[]),
            ]),
            at_the_post.clone(),
            "cabled whole through another",
        ),
        (
            with(&[cable("b_00", "b_01", false, &["b_00"])]),
            at_the_post.clone(),
            "a standing order lays the cable",
        ),
        (
            scope(),
            // Each lays the half inside its own sphere.
            [
                visit("b_00", &lay("b_00", "b_01")),
                visit("b_01", &lay("b_01", "b_00")),
                at_the_post.clone(),
            ]
            .join(","),
            "this file lays the cable",
        ),
    ] {
        assert_eq!(freshness(&route, &scope), ["W0709"], "{why}");
        let seen = scope.with_sighting(enemy_seen(window().saturating_add(1)));
        assert_eq!(freshness(&route, &seen), ["W0720"], "{why}");
    }

    // A cable cut, and one between two Stakes that are both out of touch,
    // join nothing to the seat.
    for (scope, why) in [
        (with(&[cable("b_00", "b_01", false, &[])]), "cut"),
        (with(&[cable("b_01", "b_02", true, &[])]), "to another"),
    ] {
        assert_eq!(freshness(&at_the_post, &scope), ["W0721"], "{why}");
    }
}

/// An order brings what it names (`sensing.md`, section 3.2), so a target
/// named by its handle or its voxel is not warned of at any Stake; and a Stake
/// the file does not name is not one the Ledger can place.
#[test]
fn a_named_target_and_an_unnamed_stake_are_silent() {
    let seen = scope().with_sighting(enemy_seen(0));
    for route in [
        visit("b_01", &raid(NAMED, FAR)),
        placed(NAMED),
        visit("b_01", &raid(r#"{"voxel":{"x":300,"y":300,"z":40}}"#, FAR)),
        visit_to(r#""safest":{}"#, "safest", &raid(NEAREST, FAR)),
    ] {
        assert!(freshness(&route, &seen).is_empty(), "{route}");
    }
    // At a Stake the file does not name, the seat's own looks are what the
    // Ledger can still speak of.
    assert_eq!(
        freshness(
            &visit_to(r#""safest":{}"#, "safest", &raid(NEAREST, FAR)),
            &scope()
        ),
        ["W0709"]
    );
}

/// With its core fallen the seat hears through its lowest-numbered Stake, by
/// number and not by how the handle is spelt.
#[test]
fn the_lowest_numbered_stake_speaks_for_the_seat() {
    for (speaks, other) in [("b_01", "b_02"), ("b_09", "b_10"), ("b_99", "b_100")] {
        // The fallen core stays a name in the view, as the gateway lists it:
        // at the place of a Stake that stands, and marked as gone.
        let mut fallen = stake("b_00", CORE);
        fallen.is_core = false;
        let scope = bare()
            .with_beacon(stake(other, POST))
            .with_beacon(stake(speaks, CORE))
            .with_beacon(fallen)
            .with_gone("b_00")
            .expect("the name is the seat's own");
        assert_eq!(
            freshness(&visit(speaks, &raid(NEAREST, FAR)), &scope),
            ["W0709"],
            "{speaks} speaks"
        );
        assert_eq!(
            freshness(&visit(other, &raid(NEAREST, FAR)), &scope),
            ["W0721"],
            "{other} does not"
        );
        let joined = scope
            .clone()
            .with_cable(cable(speaks, other, true, &[]))
            .expect("both ends are the seat's");
        assert_eq!(
            freshness(&visit(other, &raid(NEAREST, FAR)), &joined),
            ["W0709"],
            "{other} is cabled to {speaks}"
        );
        // A gone Stake carries nothing between two that stand.
        let through = scope
            .clone()
            .with_cable(cable("b_00", speaks, true, &[]))
            .and_then(|scope| scope.with_cable(cable("b_00", other, true, &[])))
            .expect("the ends are the seat's");
        assert_eq!(
            freshness(&visit(other, &raid(NEAREST, FAR)), &through),
            ["W0721"],
            "through a gone Stake"
        );
        // A raid set at the gone Stake's name is set nowhere, so the Ledger
        // speaks of the seat's own looks, as at a Stake it cannot place.
        assert_eq!(
            freshness(&visit("b_00", &raid(NEAREST, FAR)), &scope),
            ["W0709"],
            "a gone name"
        );
    }
}

/// The mark is of one of the seat's own names, and a report is a function of
/// it: two views that differ in it alone have two hashes, and marking a name
/// twice changes nothing.
#[test]
fn a_gone_mark_is_of_the_seats_own_name_and_is_hashed() {
    assert_eq!(
        scope().with_gone("b_07"),
        Err(ScopeError::UnknownBeacon("b_07".to_owned()))
    );
    assert_eq!(
        scope().with_gone("e_01"),
        Err(ScopeError::NotOwnBeacon("e_01".to_owned()))
    );
    let once = scope().with_gone("b_02").expect("the seat's own");
    assert!(once.gone("b_02") && !once.gone("b_01"));
    assert_eq!(once.clone().with_gone("b_02"), Ok(once.clone()));
    let rules = rules();
    let text = playbook(r#"{"label":"wait","hold":{"ms":1000}}"#);
    let bytes = Frozen::default().bytes();
    let hash = |scope: &Scope| {
        let input = Input::new(text.as_bytes(), &bytes, scope, &rules).expect("the input");
        verify(&input, Depth::Quick).report_hash
    };
    assert_ne!(hash(&once), hash(&scope()));
}

// ---------------------------------------------------------------------------
// W0722: a mortar's friends
// ---------------------------------------------------------------------------

/// A mortar of the core's, standing, whose rote fires on marks.
const MORTAR: At = (84, 60, 40);

fn on_marks() -> Frozen {
    Frozen {
        guns: vec![Own(0, StructureKind::Mortar, MORTAR, 1, false)],
        on_marks: vec![1],
        ..Frozen::default()
    }
}

/// How far a mortar's shell may land and hurt, in columns.
fn reach() -> i16 {
    let limits = limits();
    let reach = limits.mortar_range_voxels() + limits.mortar_blast_voxels().expect("a shell");
    i16::try_from(reach).expect("a reach on the map")
}

/// A raid's staging point inside a mortar's reach and blast is warned of, to
/// the column, and so is its target; a mortar that stands is warned at the
/// file's root, and one the file raises on its target.
#[test]
fn a_mortar_on_marks_over_its_own_raid_is_warned() {
    let raid_at = |staging: At| visit("b_01", &raid(NAMED, staging));
    let edge = (MORTAR.0 + reach(), 60, 40);
    let past = (edge.0 + 1, 60, 40);
    let found = full("W0722", &raid_at(edge), &scope_seen(), &on_marks());
    let found = only(&found);
    assert_eq!(found.path, "");
    assert!(
        found
            .message
            .starts_with("your mortar at (84, 60, 40) may fire on a marked place"),
        "{}",
        found.message
    );
    assert!(
        found.message.contains(&format!(
            "take in a raid's staging point at ({}, 60, 40).",
            edge.0
        )),
        "{}",
        found.message
    );
    assert_eq!(found.map_refs, [voxel(MORTAR), voxel(edge)]);
    assert!(full("W0722", &raid_at(past), &scope_seen(), &on_marks()).is_empty());

    // Both of a raid's places, counted; and a voxel for a target.
    let close = visit(
        "b_01",
        &raid(r#"{"voxel":{"x":90,"y":60,"z":40}}"#, (92, 60, 40)),
    );
    let found = full("W0722", &close, &scope(), &on_marks());
    assert!(
        only(&found)
            .message
            .contains("a raid's target at (90, 60, 40) and one more place your raids use."),
        "{found:?}"
    );

    // Raised by this file, on a rote this file installs.
    let route = format!(
        "{},{}",
        visit(
            "b_00",
            &format!("{},{}", shells_marks(), raise("mortar", (84, 62, 40)))
        ),
        raid_at((90, 60, 40))
    );
    let found = full("W0722", &route, &scope_seen(), &Frozen::default());
    let found = only(&found);
    assert_eq!(
        found.path,
        "/declarative/route/0/interface/rows/1/add_build_target/target"
    );
    assert!(
        found.message.starts_with("the mortar this target raises"),
        "{}",
        found.message
    );
}

/// [`scope`] with the enemy's Stake in sight, so a raid may name it.
fn scope_seen() -> Scope {
    scope().with_sighting(enemy_seen(0))
}

/// The Attack orders that stand are read too: a staging point, a voxel, and a
/// beacon where the **seat** last saw it, never where it stands.
#[test]
fn the_raids_that_stand_are_read_by_the_seats_own_looks() {
    let wait = r#"{"label":"wait","hold":{"ms":1000}}"#;
    let with = |aim: Aim, staging: Option<[i16; 3]>, looks: &[At]| Frozen {
        raids: vec![(2, aim, staging)],
        looks: looks.to_vec(),
        ..on_marks()
    };
    let enemy = Aim::Beacon(BeaconId::new(9));
    let words = |frozen: &Frozen| {
        full("W0722", wait, &scope(), frozen)
            .into_iter()
            .map(|found| found.message)
            .collect::<Vec<String>>()
    };
    for (frozen, place) in [
        (
            with(Aim::Unset, Some([90, 60, 40]), &[]),
            "a raid's staging point at (90, 60, 40)",
        ),
        (
            with(Aim::Voxel([91, 60, 40]), None, &[]),
            "a raid's target at (91, 60, 40)",
        ),
        (
            with(enemy, None, &[(92, 61, 40)]),
            "a raid's target at (92, 61, 40)",
        ),
    ] {
        let found = words(&frozen);
        let [message] = found.as_slice() else {
            panic!("one warning, not {found:?}");
        };
        assert!(message.contains(place), "{message}");
    }
    // The enemy's Stake truly stands inside the mortar's reach: the seat that
    // last saw it far away, or holds no look of it, is told nothing; nor of a
    // target the sim chooses, nor of another seat's orders.
    for frozen in [
        with(enemy, None, &[ENEMY]),
        with(enemy, None, &[]),
        with(Aim::NearestKnownBeacon, None, &[TRULY]),
        with(Aim::Commander(None), None, &[TRULY]),
        Frozen {
            raids: vec![(9, Aim::Voxel([91, 60, 40]), Some([90, 60, 40]))],
            ..on_marks()
        },
    ] {
        assert!(words(&frozen).is_empty(), "{:?}", frozen.raids);
    }
}

/// Kin on the network tells a gun of friends it does not see, and a mortar
/// left with no card that fires on a marked place shells only what it sees.
#[test]
fn a_mortar_that_knows_its_friends_or_fires_on_no_marks_is_silent() {
    let close = visit("b_01", &raid(NAMED, (92, 60, 40)));
    let warned = |route: &str, scope: &Scope, frozen: &Frozen| {
        !full("W0722", route, scope, frozen).is_empty()
    };
    assert!(warned(&close, &scope_seen(), &on_marks()));

    let kin_tag = scope_seen()
        .with_licence(Licence::KinTag)
        .expect("a licence");
    assert!(
        warned(&close, &kin_tag, &on_marks()),
        "the first step is not the network"
    );
    let kin = kin_tag
        .with_licence(Licence::KinNetwork)
        .expect("a licence");
    assert!(!warned(&close, &kin, &on_marks()));

    // Its basic rote, which fires on what moves in its reach.
    let basic = Frozen {
        on_marks: Vec::new(),
        ..on_marks()
    };
    assert!(!warned(&close, &scope_seen(), &basic));
    // Stripped, it runs its basic rote.
    let mut stripped = on_marks();
    stripped.guns = vec![Own(0, StructureKind::Mortar, MORTAR, 1, true)];
    assert!(!warned(&close, &scope_seen(), &stripped));
    // Another Stake's rote is not this mortar's.
    let elsewhere = Frozen {
        on_marks: vec![2],
        ..on_marks()
    };
    assert!(!warned(&close, &scope_seen(), &elsewhere));
    // Another seat's mortar is that seat's to worry about.
    let mut theirs = on_marks();
    theirs.guns = vec![Own(1, StructureKind::Mortar, MORTAR, 1, false)];
    assert!(!warned(&close, &scope_seen(), &theirs));

    // What the route leaves it with is what counts.
    let first = |rows: &str| format!("{},{close}", visit("b_00", rows));
    for (rows, warns, why) in [
        (
            mortar_rote("mortar.hold", "marked_in_range", "hold_fire"),
            false,
            "a rote that holds fire on marks",
        ),
        (
            mortar_rote("mortar.near", "unanswered_in_reach", "fire"),
            false,
            "a rote with no card on marks",
        ),
        (shells_marks(), true, "a rote on marks installed"),
        (
            r#"{"recycle_structure":{"structure":{"x":84,"y":60,"z":40}}}"#.to_owned(),
            false,
            "the mortar recycled",
        ),
    ] {
        assert_eq!(
            warned(&first(&rows), &scope_seen(), &on_marks()),
            warns,
            "{why}"
        );
    }

    // A card on marks waits for Commissioned.
    let vouched = scope_seen()
        .with_holdfast(
            "b_00",
            StakeHoldfast {
                vouched: true,
                entered: true,
                roll: Roll::Off,
                ..StakeHoldfast::default()
            },
        )
        .expect("the Stake is the seat's own");
    assert!(!warned(&close, &vouched, &on_marks()));
}

// ---------------------------------------------------------------------------
// W0723: a blinded gun
// ---------------------------------------------------------------------------

/// The highest voxel of a wall that hides nothing from an eye of 3 on ground
/// of 40: two voxels up, the lowest wall the game builds.
const PARAPET: i16 = 41;

/// One gun of each kind, alone, on its own ground, with how far it sees.
fn each_gun() -> [(Frozen, At, i32, &'static str); 4] {
    let limits = limits();
    let alone = |kind| Frozen {
        guns: vec![Own(0, kind, (112, 60, 40), 2, false)],
        ..Frozen::default()
    };
    [
        (
            Frozen::default(),
            CORE,
            limits.core_range_voxels(),
            "your core's gun at (80, 60, 40)",
        ),
        (
            alone(StructureKind::Sentry),
            (112, 60, 40),
            limits.sentry_vision_voxels(),
            "your Sentry at (112, 60, 40)",
        ),
        (
            alone(StructureKind::Autocannon),
            (112, 60, 40),
            limits.autocannon_vision_voxels(),
            "your autocannon at (112, 60, 40)",
        ),
        (
            alone(StructureKind::Mortar),
            (112, 60, 40),
            limits.mortar_vision_voxels(),
            "your mortar at (112, 60, 40)",
        ),
    ]
}

/// A wall one column wide and three rows deep, ordered at whichever of the
/// core and the outpost has it inside its sphere.
fn wall_at(x: i16, top: i16) -> String {
    let holder = if x <= 100 { "b_00" } else { "b_01" };
    visit(holder, &wall((x, 60, 39), (x, 62, top), (x, 60, 40)))
}

/// A wall whose top stands at a gun's eye, or above it, within the gun's
/// sight, is warned of, to the voxel and to the column, for each kind of gun;
/// the lowest wall the game builds is not.
#[test]
fn a_wall_as_high_as_a_guns_eye_is_warned_within_its_sight() {
    for (frozen, at, sight, words) in each_gun() {
        let sight = i16::try_from(sight).expect("a sight on the map");
        let warned = |x: i16, top: i16| {
            full("W0723", &wall_at(x, top), &scope(), &frozen)
                .into_iter()
                .filter(|found| found.message.contains(words))
                .count()
        };
        let edge = at.0 + sight;
        assert_eq!(warned(at.0 + 4, PARAPET), 0, "{words}: a parapet");
        assert_eq!(warned(at.0 + 4, PARAPET + 1), 1, "{words}: at its eye");
        assert_eq!(warned(at.0 + 4, PARAPET + 5), 1, "{words}: above its eye");
        assert_eq!(warned(edge, PARAPET + 1), 1, "{words}: at its sight's edge");
        assert_eq!(warned(edge + 1, PARAPET + 1), 0, "{words}: out of sight");
    }
}

/// Each kind's eye is its own row of the rules table: on a table that gives
/// the four guns four heights, each gun is blinded from its own.
#[test]
fn each_guns_eye_is_its_own_row() {
    let mut message = rules().message().clone();
    let structures = message.structures.as_mut().expect("the structures");
    let eyes = [
        &mut structures.beacon,
        &mut structures.sentry,
        &mut structures.autocannon,
        &mut structures.mortar,
    ];
    for (row, eye) in eyes.into_iter().zip([6, 3, 4, 5]) {
        row.as_mut().expect("the row").eye_height_voxels = eye;
    }
    let rules = RulesTable::from_message(&message).expect("the edited table loads");
    for ((frozen, at, _, words), eye) in each_gun().into_iter().zip([6_i16, 3, 4, 5]) {
        let warned = |top: i16| {
            let text = playbook(&wall_at(at.0 + 4, top));
            let (bytes, scope) = (frozen.bytes(), scope());
            let input = Input::new(text.as_bytes(), &bytes, &scope, &rules).expect("the input");
            verify(&input, Depth::Full)
                .diagnostics
                .iter()
                .any(|found| found.code == "W0723" && found.message.contains(words))
        };
        // A wall whose highest voxel is one below the eye's height has its
        // top there.
        let level = at.2 + eye - 1;
        assert!(warned(level), "{words}: level with an eye of {eye}");
        assert!(!warned(level - 1), "{words}: below an eye of {eye}");
    }
}

/// The Fix lowers the wall below the lowest eye it was warned for, so it
/// clears every gun of the warning, and it is offered only where the lowered
/// box is still one the Ledger takes.
#[test]
fn the_fix_clears_the_warning_and_leaves_a_wall_the_ledger_takes() {
    // The core at ground 40, and a mortar of its own on a rise at 42.
    let frozen = Frozen {
        guns: vec![Own(0, StructureKind::Mortar, (84, 66, 42), 1, false)],
        ..Frozen::default()
    };
    let high = |base: i16, anchor: i16| {
        visit(
            "b_00",
            &wall((86, 60, base), (86, 62, 46), (86, 60, anchor)),
        )
    };
    let found = full("W0723", &high(39, 40), &scope(), &frozen);
    let found = only(&found);
    assert!(
        found
            .message
            .ends_with("from there; it may from one more of your guns too."),
        "{}",
        found.message
    );
    let [fix] = found.suggestions.as_slice() else {
        panic!("one Fix: {found:?}");
    };
    let path = "/declarative/route/0/interface/rows/0/add_build_target/target/wall_box";
    assert_eq!(found.path, path);
    assert_eq!(
        fix.json_patch,
        format!(r#"[{{"op":"add","path":"{path}/max/z","value":{PARAPET}}}]"#)
    );
    // The patched file: sealed still, and warned of no longer.
    let patched = visit("b_00", &wall((86, 60, 39), (86, 62, PARAPET), (86, 60, 40)));
    assert!(full("W0723", &patched, &scope(), &frozen).is_empty());

    // One voxel less to stand on would leave a wall too low (`E0512`), and an
    // anchor above the lowered top would stand outside the box (`E0417`).
    for (base, anchor, offered) in [(39, 41, true), (40, 41, false), (39, 42, false)] {
        let found = full("W0723", &high(base, anchor), &scope(), &frozen);
        assert_eq!(
            !only(&found).suggestions.is_empty(),
            offered,
            "from {base}, anchored at {anchor}"
        );
    }
}

/// A gun the file raises is read against the walls the seat has already
/// ordered, and against the walls the same file writes; one raised on ground
/// the file does not state is not read, nor is another seat's wall.
#[test]
fn a_gun_raised_behind_a_wall_is_warned() {
    // Out of the core's gun's sight, so only the new gun is behind anything.
    let ordered = |stake: u32, top: i16| Frozen {
        walls: vec![Walled(stake, [124, 60, 124, 62], top)],
        ..Frozen::default()
    };
    let sentry = |z: i16| visit("b_01", &raise("sentry", (128, 60, z)));
    let found = full("W0723", &sentry(40), &scope(), &ordered(2, PARAPET + 1));
    let found = only(&found);
    assert_eq!(
        found.path,
        "/declarative/route/0/interface/rows/0/add_build_target/target"
    );
    assert!(found.suggestions.is_empty());
    assert_eq!(
        found.message,
        "your wall at (124, 60), up to z 42, stands at or above the eye of the Sentry this \
         target raises, and may hide what is behind it from there."
    );
    for (route, frozen, why) in [
        (sentry(40), ordered(2, PARAPET), "a parapet"),
        (sentry(41), ordered(2, PARAPET + 1), "higher ground"),
        (sentry(40), ordered(9, PARAPET + 1), "another seat's wall"),
        (
            visit("b_01", &raise("generator", (128, 60, 40))),
            ordered(2, PARAPET + 1),
            "no gun",
        ),
        (
            r#"{"label":"wait","hold":{"ms":1000}}"#.to_owned(),
            Frozen {
                guns: vec![Own(0, StructureKind::Sentry, (128, 60, 40), 2, false)],
                ..ordered(2, PARAPET + 1)
            },
            "both already stand",
        ),
    ] {
        assert!(full("W0723", &route, &scope(), &frozen).is_empty(), "{why}");
    }
    let two = Frozen {
        walls: vec![
            Walled(2, [124, 60, 124, 62], PARAPET + 1),
            Walled(1, [132, 60, 132, 62], PARAPET + 3),
        ],
        ..Frozen::default()
    };
    let found = full("W0723", &sentry(40), &scope(), &two);
    assert!(
        only(&found)
            .message
            .ends_with("from there; one more of your walls may too."),
        "{found:?}"
    );

    // Both written by this file: one warning, on the wall.
    let both = visit(
        "b_01",
        &format!(
            "{},{}",
            raise("sentry", (128, 60, 40)),
            wall((124, 60, 39), (124, 62, 42), (124, 60, 40))
        ),
    );
    let found = full("W0723", &both, &scope(), &Frozen::default());
    assert!(
        only(&found)
            .message
            .contains("the Sentry this playbook raises at (128, 60, 40)"),
        "{found:?}"
    );
}

/// A gun raised `on` a vent is read at the height the seat believes the vent
/// stands at, against a wall already ordered and one the same file writes: a
/// wall at its eye is warned of, a lower one is not, and nor is one below the
/// eye of a gun on a vent the seat believes stands higher. A vent the
/// snapshot holds no height for is not read.
#[test]
fn a_gun_raised_on_a_vent_is_read_at_the_height_its_seat_believes() {
    let vent = scope().with_feature(KnownFeature {
        feature_id: "vent_128_60".to_owned(),
        kind: FeatureKind::Vent,
        grade: Richness::Rich,
        x: 128,
        y: 60,
        live: true,
        covered_by: None,
    });
    let on_the_vent = visit(
        "b_01",
        r#"{"add_build_target":{"target":{"blueprint_id":"sentry","anchor":{"on":{"feature_id":"vent_128_60"}}}}}"#,
    );
    let at = |z: i32| {
        vent.clone()
            .with_feature_height("vent_128_60", z)
            .expect("the vent is in the view")
    };
    let ordered = |top: i16| Frozen {
        walls: vec![Walled(2, [124, 60, 124, 62], top)],
        ..Frozen::default()
    };
    let found = full("W0723", &on_the_vent, &at(40), &ordered(PARAPET + 1));
    let found = only(&found);
    assert_eq!(
        found.path,
        "/declarative/route/0/interface/rows/0/add_build_target/target"
    );
    assert_eq!(
        found.message,
        "your wall at (124, 60), up to z 42, stands at or above the eye of the Sentry this \
         target raises, and may hide what is behind it from there."
    );
    let with_a_wall = |top: i16| {
        let wall = visit("b_01", &wall((124, 60, 39), (124, 62, top), (124, 60, 40)));
        format!("{on_the_vent},{wall}")
    };
    let both = full(
        "W0723",
        &with_a_wall(PARAPET + 1),
        &at(40),
        &Frozen::default(),
    );
    assert!(
        only(&both)
            .message
            .contains("the Sentry this playbook raises at (128, 60, 40)"),
        "{both:?}"
    );

    for (scope, top, why) in [
        (at(40), PARAPET, "a low wall"),
        (at(41), PARAPET + 1, "a vent on higher ground"),
        (vent.clone(), PARAPET + 1, "no height is known"),
    ] {
        let found = full("W0723", &on_the_vent, &scope, &ordered(top));
        assert!(found.is_empty(), "{why}: {found:?}");
        let found = full("W0723", &with_a_wall(top), &scope, &Frozen::default());
        assert!(found.is_empty(), "{why}: {found:?}");
    }
}

/// A line's two ends hide nothing, so a wall on the gun's own column alone is
/// none; one that runs on to the next column is read from there. A gun the
/// route recycles looks at nothing.
#[test]
fn a_wall_on_the_guns_own_column_and_a_recycled_gun_are_silent() {
    let frozen = Frozen {
        guns: vec![Own(0, StructureKind::Autocannon, (128, 60, 40), 2, false)],
        ..Frozen::default()
    };
    let over = |to: i16| visit("b_01", &wall((128, 60, 39), (to, 60, 43), (128, 60, 40)));
    assert!(full("W0723", &over(128), &scope(), &frozen).is_empty());
    assert_eq!(full("W0723", &over(129), &scope(), &frozen).len(), 1);

    let recycled = visit(
        "b_01",
        &format!(
            "{},{}",
            r#"{"recycle_structure":{"structure":{"x":128,"y":60,"z":40}}}"#,
            wall((131, 60, 39), (131, 62, 43), (131, 60, 40))
        ),
    );
    assert!(full("W0723", &recycled, &scope(), &frozen).is_empty());
}

const RECYCLE: &str = r#"{"recycle_structure":{"structure":{"x":128,"y":60,"z":40}}}"#;

/// A Sentry the route turns, or sets again, and then recycles is gone too.
#[test]
fn a_gun_turned_and_then_recycled_is_silent() {
    let frozen = Frozen {
        guns: vec![Own(0, StructureKind::Sentry, (128, 60, 40), 2, false)],
        ..Frozen::default()
    };
    let turn = r#"{"install_rote":{"rote":{"id":"sentry.hold","machine":"sentry","cards":[{"when":{"motion_in_arc":{}},"act":{"hold_fire":{}}}]},"turn":{"tower":{"x":128,"y":60,"z":40},"rotation_quarter_turns":1}}}"#;
    let wall = wall((131, 60, 39), (131, 62, 43), (131, 60, 40));
    let turned = visit("b_01", &format!("{turn},{wall}"));
    assert_eq!(full("W0723", &turned, &scope(), &frozen).len(), 1);
    let gone = visit("b_01", &format!("{turn},{RECYCLE},{wall}"));
    assert!(full("W0723", &gone, &scope(), &frozen).is_empty());
}

/// A gun raised where the route recycles one is read as any gun the file
/// raises, by its own kind and its own ground: its row stands after the
/// recycle, which takes the old target with the old gun. One written before
/// the recycle waits on a claimed column and goes with it.
#[test]
fn a_gun_raised_in_place_of_a_recycled_one_is_read() {
    let frozen = |kind| Frozen {
        guns: vec![Own(0, kind, (128, 60, 40), 2, false)],
        ..Frozen::default()
    };
    let wall = wall((131, 60, 39), (131, 62, 43), (131, 60, 40));
    let new = raise("autocannon", (128, 60, 40));
    for (route, warns, why) in [
        (
            visit("b_01", &format!("{RECYCLE},{new},{wall}")),
            true,
            "in one visit",
        ),
        (
            format!(
                "{},{}",
                visit("b_01", RECYCLE),
                visit("b_01", &format!("{new},{wall}"))
            ),
            true,
            "in a later step",
        ),
        (
            visit("b_01", &format!("{new},{RECYCLE},{wall}")),
            false,
            "written before the recycle",
        ),
    ] {
        let found = full("W0723", &route, &scope(), &frozen(StructureKind::Sentry));
        assert_eq!(found.len(), usize::from(warns), "{why}: {found:?}");
        assert!(
            found.iter().all(|found| found
                .message
                .contains("the autocannon this playbook raises at (128, 60, 40)")),
            "{why}: {found:?}"
        );
    }

    // A mortar on marks, raised anew at the same Stake, runs that Stake's
    // rote, and fires on marks as the old one did.
    let marks = Frozen {
        on_marks: vec![2],
        ..frozen(StructureKind::Mortar)
    };
    let close = visit("b_00", &raid(NAMED, (132, 60, 40)));
    let again = visit(
        "b_01",
        &format!("{RECYCLE},{}", raise("mortar", (128, 60, 40))),
    );
    let route = format!("{again},{close}");
    let found = full("W0722", &route, &scope_seen(), &marks);
    assert!(
        only(&found)
            .message
            .starts_with("the mortar this target raises"),
        "{found:?}"
    );
    let gone = format!("{},{close}", visit("b_01", RECYCLE));
    assert!(full("W0722", &gone, &scope_seen(), &marks).is_empty());
}

/// Neither of the two that read the guns is a QUICK check, and neither reads a
/// snapshot that does not decode.
#[test]
fn a_quick_check_raises_neither_gun_warning() {
    let route = format!(
        "{},{}",
        visit("b_00", &wall((86, 60, 39), (86, 62, 46), (86, 60, 40))),
        visit("b_01", &raid(NAMED, (92, 60, 40)))
    );
    let bytes = on_marks().bytes();
    let codes = |snapshot: &[u8], depth: Depth| {
        all(&route, &scope_seen(), snapshot, depth)
            .into_iter()
            .map(|found| found.code)
            .filter(|code| code == "W0722" || code == "W0723")
            .collect::<Vec<String>>()
    };
    assert_eq!(codes(&bytes, Depth::Full), ["W0722", "W0723"]);
    assert!(codes(&bytes, Depth::Quick).is_empty());
    assert!(codes(b"no snapshot", Depth::Full).is_empty());
}

// ---------------------------------------------------------------------------
// The two ages of a look
// ---------------------------------------------------------------------------

/// A look's age runs from when it was taken: a scout that came home a moment
/// ago with an old look still tells an old look. The words say both.
#[test]
fn a_look_seen_long_ago_and_told_now_is_warned_by_its_seen_age() {
    let what = Sighted::Beacon("e_01".to_owned());
    let old = window().saturating_add(1);
    let route = visit("b_00", &raid(NAMED, FAR));
    let message = |scope: &Scope| {
        let found = full("W0720", &route, scope, &Frozen::default());
        only(&found).message.clone()
    };
    let seen = scope().with_sighting(enemy_seen(old));
    assert!(
        message(&seen).starts_with(&format!(
            "`e_01` was last seen {old} ms ago, older than the reach window"
        )),
        "{}",
        message(&seen)
    );
    let told = seen.clone().with_told_age(&what, 0).expect("told later");
    assert!(
        message(&told).starts_with(&format!(
            "`e_01` was last seen {old} ms ago (your seat was told 0 ms ago), older than the \
             reach window"
        )),
        "{}",
        message(&told)
    );
    // The nearest known one says the same.
    let nearest = visit("b_00", &raid(NEAREST, FAR));
    let found = full("W0720", &nearest, &told, &Frozen::default());
    assert!(
        only(&found)
            .message
            .contains("ago (your seat was told 0 ms ago),"),
        "{found:?}"
    );
    // At the window's edge neither is old, however late it was told.
    let edge = scope()
        .with_sighting(enemy_seen(window()))
        .with_told_age(&what, 0)
        .expect("told later");
    assert!(full("W0720", &route, &edge, &Frozen::default()).is_empty());

    // A commander moves, so an old look of a named one is still refused, and
    // of any one warned.
    let commander = Sighted::Commander(SeatId::new(1));
    let hunted = scope()
        .with_sighting(Sighting {
            what: commander.clone(),
            at: voxel(ENEMY),
            age_ms: old,
        })
        .with_told_age(&commander, 10)
        .expect("told later");
    let rules = rules();
    let bytes = Frozen::default().bytes();
    for (target, code, qualifies) in [
        (ONE_COMMANDER, "E0418", false),
        (ANY_COMMANDER, "W0708", true),
    ] {
        let text = playbook(&visit("b_00", &raid(target, FAR)));
        let input = Input::new(text.as_bytes(), &bytes, &hunted, &rules).expect("the input");
        let report = verify(&input, Depth::Quick);
        assert_eq!(report.qualifies, qualifies, "{code}");
        let found = coded(code, report.diagnostics);
        assert!(
            found.iter().any(|found| found.message.contains(&format!(
                "was last seen {old} ms ago (your seat was told 10 ms ago)"
            ))),
            "{code}: {found:?}"
        );
    }
}

/// The view refuses a told age no look can have, keeps one encoding for one
/// view, and forgets what was told of a look a fresher one replaced.
#[test]
fn a_told_age_is_of_the_look_the_view_holds() {
    let what = Sighted::Beacon("e_01".to_owned());
    let seen = scope().with_sighting(enemy_seen(900));
    assert_eq!(
        scope().with_told_age(&what, 0),
        Err(ScopeError::NotSighted(what.clone()))
    );
    assert_eq!(
        seen.clone().with_told_age(&what, 901),
        Err(ScopeError::ToldBeforeSeen {
            what: what.clone(),
            seen_age_ms: 900,
            told_age_ms: 901,
        })
    );
    for error in [
        ScopeError::NotSighted(Sighted::Commander(SeatId::new(1))),
        ScopeError::ToldBeforeSeen {
            what: what.clone(),
            seen_age_ms: 900,
            told_age_ms: 901,
        },
    ] {
        assert!(!error.to_string().is_empty());
    }

    let hash = |scope: &Scope| {
        let rules = rules();
        let text = playbook(&visit("b_00", &raid(NAMED, FAR)));
        let bytes = Frozen::default().bytes();
        let input = Input::new(text.as_bytes(), &bytes, scope, &rules).expect("the input");
        verify(&input, Depth::Quick).report_hash
    };
    let told = seen.clone().with_told_age(&what, 40).expect("told later");
    let later = told.clone().with_told_age(&what, 30).expect("told later");
    assert_ne!(hash(&told), hash(&seen));
    assert_ne!(hash(&later), hash(&told));

    // Told as it was taken is what a look nothing is said of was.
    let as_seen = told.clone().with_told_age(&what, 900).expect("as taken");
    assert_eq!(as_seen, seen);

    // An older look changes nothing, and a fresher one is told anew.
    assert_eq!(told.clone().with_sighting(enemy_seen(901)), told);
    let fresher = told.with_sighting(enemy_seen(899));
    assert_eq!(fresher, scope().with_sighting(enemy_seen(899)));
}

// ---------------------------------------------------------------------------
// W0724: a target the seat holds only unconfirmed looks of
// ---------------------------------------------------------------------------

/// `W0724`'s cases, each with its report committed at
/// `tests/golden/verifier/<name>/expected.report.json`: its name and the
/// target its raid names, against [`rumoured_scope`] and [`Frozen`]'s snapshot.
const RUMOURS: [(&str, &str); 3] = [
    ("w0724_a_raid_on_a_beacon_only_rumoured", NAMED),
    ("w0724_a_raid_on_the_nearest_beacon_only_rumoured", NEAREST),
    ("w0724_a_raid_on_a_commander_only_rumoured", ONE_COMMANDER),
];

fn beacon(id: &str) -> Sighted {
    Sighted::Beacon(id.to_owned())
}

fn commander(seat: u8) -> Sighted {
    Sighted::Commander(SeatId::new(seat))
}

/// [`scope`] with one look of each thing: what, how long ago, and whether the
/// seat holds only unconfirmed looks of it.
fn looked(looks: &[(Sighted, u32, bool)]) -> Scope {
    looks.iter().fold(
        scope().with_beacon(stake("e_02", FAR)),
        |scope, (what, age_ms, rumour)| {
            let scope = scope.with_sighting(Sighting {
                what: what.clone(),
                at: voxel(ENEMY),
                age_ms: *age_ms,
            });
            if *rumour {
                scope.with_unconfirmed(what).expect("it is sighted")
            } else {
                scope
            }
        },
    )
}

/// The view [`RUMOURS`] are checked against: one enemy beacon in sight now and
/// one enemy commander seen half a minute ago, each only by rumour.
fn rumoured_scope() -> Scope {
    looked(&[(beacon("e_01"), 0, true), (commander(1), 30_000, true)])
}

/// Each row of M8's plan (`docs/design/m8-plan.md`, `rumour0`), at the core:
/// what the seat holds of the target, and what the Ledger says. A look's word
/// and its age are two facts, so the warning stands beside whatever the age
/// raises. A confirmed look kept beside a newer unconfirmed one reaches the
/// view as a thing nothing is said of (the gateway's `tests/told.rs`).
#[test]
fn a_target_only_a_rumour_tells_of_is_warned() {
    let old = window().saturating_add(1);
    for (target, looks, expected, why) in [
        // Named by its handle.
        (
            NAMED,
            vec![(beacon("e_01"), 10, false)],
            vec![],
            "confirmed",
        ),
        (
            NAMED,
            vec![(beacon("e_01"), 10, true)],
            vec!["W0724"],
            "a rumour",
        ),
        (
            NAMED,
            vec![(beacon("e_01"), 0, true)],
            vec!["W0724"],
            "in sight, by a Stake whose word is unconfirmed",
        ),
        (
            NAMED,
            vec![(beacon("e_01"), old, true)],
            vec!["W0720", "W0724"],
            "an old rumour",
        ),
        (
            NAMED,
            vec![(beacon("e_01"), 10, false), (beacon("e_02"), 10, true)],
            vec![],
            "another beacon's rumour",
        ),
        // The nearest known.
        (
            NEAREST,
            vec![(beacon("e_01"), 10, true), (beacon("e_02"), 10, true)],
            vec!["W0724"],
            "rumours alone",
        ),
        (
            NEAREST,
            vec![(beacon("e_01"), 10, true), (beacon("e_02"), old, false)],
            vec![],
            "one candidate confirmed, however old",
        ),
        (
            NEAREST,
            vec![(beacon("e_01"), old, true)],
            vec!["W0720", "W0724"],
            "an old rumour alone",
        ),
        (
            NEAREST,
            vec![(commander(1), 10, true)],
            vec!["W0709"],
            "a commander is no candidate",
        ),
        // One seat's commander.
        (
            ONE_COMMANDER,
            vec![(commander(1), 10, false), (commander(2), 10, true)],
            vec![],
            "confirmed",
        ),
        (
            ONE_COMMANDER,
            vec![(commander(1), 10, true), (commander(2), 10, false)],
            vec!["W0724"],
            "a rumour",
        ),
        // The nearest commander, chosen from the looks inside the window.
        (
            ANY_COMMANDER,
            vec![(commander(1), 10, true), (commander(2), 10, false)],
            vec![],
            "one candidate confirmed",
        ),
        (
            ANY_COMMANDER,
            vec![(commander(1), 10, true), (commander(2), old, false)],
            vec!["W0724"],
            "the confirmed one is too old to be chosen",
        ),
        (
            ANY_COMMANDER,
            vec![(commander(1), old, true)],
            vec!["W0708"],
            "none to choose, so the force waits for a later look",
        ),
        // A place rests on no look.
        (
            FAR_VOXEL,
            vec![(beacon("e_01"), 10, true)],
            vec![],
            "a place",
        ),
    ] {
        let scope = looked(&looks);
        assert_eq!(
            freshness(&visit("b_00", &raid(target, FAR)), &scope),
            expected,
            "{target}: {why}"
        );
    }
}

/// The words say what the seat was told, that the look is unconfirmed, and
/// nothing of which Stake told it or why its word is not taken. The nearest
/// known names no Stake and shows no place, since choosing one is the sim's.
#[test]
fn a_rumours_warning_says_no_more_than_the_seat_was_told() {
    let scope = rumoured_scope();
    for (target, named, member, placed) in [
        (NAMED, "`e_01`", "beacon/beacon_id", true),
        (NEAREST, "any enemy beacon", "beacon/nearest", false),
        (ONE_COMMANDER, "seat 1's commander", "enemy_commander", true),
        (
            ANY_COMMANDER,
            "any enemy commander seen recently",
            "enemy_commander",
            false,
        ),
    ] {
        let route = visit("b_00", &raid(target, FAR));
        let found = full("W0724", &route, &scope, &Frozen::default());
        let found = only(&found);
        assert_eq!(
            found.message,
            format!(
                "your seat's only word of {named} is a rumour: unconfirmed, with no confirmed \
                 look beside it. Being unconfirmed refuses nothing by itself, but the word \
                 may be wrong, and the raid may find nothing there."
            )
        );
        assert_eq!(
            found.path,
            format!("/declarative/route/0/interface/rows/0/set_mandate/attack/target/{member}")
        );
        let shown = if placed { vec![voxel(ENEMY)] } else { vec![] };
        assert_eq!(found.map_refs, shown, "{target}");
        assert!(found.suggestions.is_empty(), "whom to raid is the player's");
    }
}

/// Once for one target, at the first row that names it; another target has a
/// warning of its own.
#[test]
fn a_rumour_is_said_once_for_each_target() {
    let route = [
        visit("b_00", &raid(NAMED, FAR)),
        visit("b_01", &raid(NAMED, FAR)),
        visit("b_00", &raid(ONE_COMMANDER, FAR)),
        placed(NAMED),
    ]
    .join(",");
    let found = full("W0724", &route, &rumoured_scope(), &Frozen::default());
    let steps: Vec<&str> = found
        .iter()
        .filter_map(|found| found.path.strip_prefix("/declarative/route/"))
        .filter_map(|rest| rest.split('/').next())
        .collect();
    assert_eq!(steps, ["0", "2"], "{found:?}");
}

/// A target the sim chooses at a Stake that does not report to the seat is
/// chosen from other looks than the seat's, so the seat's rumours say nothing
/// of it; one the file names is brought by the order, rumour and all.
#[test]
fn at_a_stake_out_of_touch_only_a_named_target_is_a_rumour() {
    for (target, expected) in [
        (NEAREST, "W0721"),
        (ANY_COMMANDER, "W0721"),
        (NAMED, "W0724"),
        (ONE_COMMANDER, "W0724"),
    ] {
        assert_eq!(
            freshness(&visit("b_01", &raid(target, FAR)), &rumoured_scope()),
            [expected],
            "{target}"
        );
    }
}

/// A rumour refuses nothing. What is refused is a named commander last seen
/// too long ago (`E0418`), as it is on a confirmed look, and the warning
/// stands beside it.
#[test]
fn a_rumour_bars_no_raid_and_lets_none_through() {
    let rules = rules();
    let bytes = Frozen::default().bytes();
    let old = window().saturating_add(1);
    for rumour in [false, true] {
        let scope = looked(&[(commander(1), old, rumour)]);
        let text = playbook(&visit("b_00", &raid(ONE_COMMANDER, FAR)));
        let input = Input::new(text.as_bytes(), &bytes, &scope, &rules).expect("the input");
        let report = verify(&input, Depth::Quick);
        assert!(!report.qualifies);
        assert_eq!(coded("E0418", report.diagnostics.clone()).len(), 1);
        assert_eq!(
            coded("W0724", report.diagnostics).len(),
            usize::from(rumour)
        );
    }
}

/// The word is of the look the view holds: it needs one, is hashed, says the
/// same said twice, and goes when a fresher look takes that one's place.
#[test]
fn an_unconfirmed_word_is_of_the_look_the_view_holds() {
    let what = beacon("e_01");
    assert_eq!(
        scope().with_unconfirmed(&what),
        Err(ScopeError::NotSighted(what.clone()))
    );
    let seen = looked(&[(what.clone(), 900, false)]);
    let rumour = seen.clone().with_unconfirmed(&what).expect("it is sighted");
    assert!(rumour.only_unconfirmed(&what) && !seen.only_unconfirmed(&what));
    assert!(!rumour.only_unconfirmed(&commander(1)), "never sighted");
    assert_eq!(
        rumour.clone().with_unconfirmed(&what),
        Ok(rumour.clone()),
        "one view has one encoding"
    );

    // No order the gateway may say them in reaches the view.
    let both = [(what.clone(), 900, true), (commander(1), 40, true)];
    let mut turned = both.clone();
    turned.reverse();
    assert_eq!(looked(&both), looked(&turned));

    let hash = |scope: &Scope| {
        let rules = rules();
        let text = playbook(&visit("b_00", &raid(FAR_VOXEL, FAR)));
        let bytes = Frozen::default().bytes();
        let input = Input::new(text.as_bytes(), &bytes, scope, &rules).expect("the input");
        verify(&input, Depth::Quick).report_hash
    };
    assert_ne!(hash(&rumour), hash(&seen), "the view is hashed");

    // An older look changes nothing, and a fresher one has its own word.
    assert_eq!(rumour.clone().with_sighting(enemy_seen(901)), rumour);
    assert_eq!(
        rumour.with_sighting(enemy_seen(899)),
        looked(&[(what, 899, false)])
    );
}

/// The committed reports of [`RUMOURS`], byte for byte, as `tests/verifier.rs`
/// holds its cases' (`tests/golden/verifier/README.md`).
#[test]
fn every_rumour_case_has_its_committed_report() {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .parent()
        .expect("CARGO_TARGET_TMPDIR always has a parent")
        .join("golden")
        .join("verifier");
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/verifier");
    let (rules, scope, bytes) = (rules(), rumoured_scope(), Frozen::default().bytes());
    let mut moved = Vec::new();
    for (case, raided) in RUMOURS {
        let text = playbook(&visit("b_00", &raid(raided, FAR)));
        let input = Input::new(text.as_bytes(), &bytes, &scope, &rules).expect("the input");
        let report = verify(&input, Depth::Full);
        assert!(report.qualifies, "{case}: {:?}", report.diagnostics);
        assert_eq!(coded("W0724", report.diagnostics.clone()).len(), 1);
        let mut actual = pharmakos_proto::json::encode(&report).expect("a report encodes");
        actual.push('\n');
        let fresh = target.join(case);
        fs::create_dir_all(&fresh).expect("the target directory");
        fs::write(fresh.join("actual.report.json"), &actual).expect("the fresh report");
        let expected = fs::read_to_string(committed.join(case).join("expected.report.json"));
        if expected.ok().as_ref() != Some(&actual) {
            moved.push(case);
        }
    }
    assert!(
        moved.is_empty(),
        "reports moved, or are not committed: {moved:?}. A report that moved is a behaviour \
         change; say which in the pull request, and see tests/golden/verifier/README.md."
    );
}
