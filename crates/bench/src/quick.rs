// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! QUICK's wall-clock time over the committed verifier cases (P1, S1's half).
//!
//! Spec section 16's P1 row asks for "QUICK <=5 ms p99"; S1's plan section 5
//! item 1 says over what: "the committed verifier cases and `budget_128`". So
//! the inputs here are exactly the verifier goldens' inputs -- every playbook
//! under `crates/verifier/tests/cases/`, each against the **one** fixture
//! `crates/verifier/tests/verifier.rs` writes out (`fixture_scope`,
//! `fixture_snapshot`, and for the cases its `MAP_CASES`, `SHORT_CASES` and
//! `SEGMENT_CASES` name, `map_scope`, `short_scope` and `segment_snapshot`)
//! and `tests/golden/verifier/README.md` tabulates. That fixture lives in an
//! integration test, which no other crate can import, so [`fixture_scope`],
//! [`map_scope`], [`MAP_CASES`], [`fixture_snapshot`], [`short_scope`],
//! [`SHORT_CASES`], [`segment_snapshot`], [`SEGMENT_CASES`], [`sight_scope`] and
//! [`SIGHT_CASES`] (with the net, cable and Stake cases' own) restate it, and
//! `tests/harness.rs` (`every_case_under_the_bench_fixture_is_its_committed_report`)
//! holds the restatement to the committed reports: every
//! case's report under this fixture must equal its `expected.report.json` byte
//! for byte. A fixture that drifted from the verifier's would time inputs no
//! golden describes, and that test is what turns the drift red.
//!
//! # What one timed call is
//!
//! [`Input::new`] then [`verify`] at [`Depth::Quick`], which is what every
//! QUICK call in the gateway runs (`plan-core`'s `verify_jsonc` builds a fresh
//! `Input` each time, and `Input::new` computes `rules_hash` and reads the
//! limits, the interface rates, the prices and the walking rows). `plan-core`'s canonicalisation in front of it and the JSON-RPC
//! framing around it are not timed: the figure is the verifier's.
//!
//! Each call is timed **once**, never best-of-N: P1's bar is a p99 over calls,
//! and a player waiting on the editor waits on a single call, preemption
//! included. That makes the figure noisier on a shared runner, which is one
//! reason it is a notice and never a gate (decisions-log item 128 (3) (b)).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use pharmakos_proto::gp::api::v1::VerifyReport;
use pharmakos_proto::gp::api::v1::verify_plan::Depth;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_proto::gp::v1::by_richness::Richness;
use pharmakos_sim::holdfast::Grade;
use pharmakos_sim::knowledge::SeatEconomy;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Kw, Money};
use pharmakos_sim::rote::Machine;
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::snapshot::{SNAPSHOT_VERSION, Snapshot};
use pharmakos_sim::tables::{NOT_RUINED, QuarterTurns, SeatId, StructureKind};
use pharmakos_verifier::{
    Doubt, FeatureKind, Input, KnownBeacon, KnownCable, KnownFeature, KnownGun, Ownership, Roll,
    Scope, Sighted, Sighting, StakeHoldfast, verify,
};

use crate::error::Error;
use crate::stats::{Summary, micros};

/// A read that failed, as the bench reports it.
fn read_error(path: &Path, error: &std::io::Error) -> Error {
    Error::Read {
        path: path.to_path_buf(),
        reason: error.to_string(),
    }
}

/// The case that sits exactly on the size budget, published on its own as well
/// as in the pool (S1's plan section 5 item 1).
pub const BUDGET_CASE: &str = "budget_128";

/// Slice 1's card-heavy case, also exactly on the size budget and nearly all
/// of it rote cards, one Sentry turned round its four facings (S4's plan,
/// step 2: "the verifier's P1 ... with the card-heavy case added";
/// decisions-log item 254). Published on its own beside [`BUDGET_CASE`], and
/// in the pool.
pub const BUDGET_CARDS_CASE: &str = "budget_128_cards";

/// Slice 1's many-Sentries case, exactly on the size budget: one visit adding
/// 127 Sentries at every facing round the core, the arc warnings' heaviest
/// read inside the budget (item 241 (7) left it to this lane; item 254).
/// Published on its own beside [`BUDGET_CASE`], and in the pool.
pub const BUDGET_SENTRIES_CASE: &str = "budget_128_sentries";

/// M3's gun card-heavy case, exactly on the size budget and nearly all of it
/// gun rote cards: an autocannon and a mortar raised, then fourteen rotes of
/// eight cards installed for the two kinds in turn (S4's plan, section 8.5:
/// "P1 with the card-heavy case extended to gun rotes"; decisions-log item
/// 310). Published on its own beside [`BUDGET_CASE`], and in the pool.
pub const BUDGET_GUN_CARDS_CASE: &str = "budget_128_gun_cards";

/// M3's many-guns case, exactly on the size budget: one visit adding 127
/// autocannons and mortars in turn on the many-Sentries case's grid, so the
/// Ledger reads 127 danger areas (a reach circle, a mortar's widened by its
/// blast) against the route, the gun warnings' heaviest read inside the
/// budget (decisions-log item 310). Published on its own beside
/// [`BUDGET_CASE`], and in the pool.
pub const BUDGET_GUNS_CASE: &str = "budget_128_guns";

/// M5's alg card-heavy case: [`BUDGET_GUN_CARDS_CASE`] with every card an
/// alg card, `stranger_in_holding` and `unanswered_in_reach` by turns, each
/// shot held to its gun's check and taken furthest from the seat's own, read
/// against [`alg_scope`], where the seat holds every alg (`study.md` section
/// 7: "the card-heavy P1 case must hold with every gun on algs";
/// decisions-log item 334). Published on its own beside [`BUDGET_CASE`], and
/// in the pool.
pub const BUDGET_ALG_CARDS_CASE: &str = "budget_128_alg_cards";

/// The committed cases that sit exactly on the size budget beside
/// [`BUDGET_CASE`], in the order every notice names them.
pub const BESIDE_BUDGET_CASES: [&str; 5] = [
    BUDGET_ALG_CARDS_CASE,
    BUDGET_CARDS_CASE,
    BUDGET_GUN_CARDS_CASE,
    BUDGET_GUNS_CASE,
    BUDGET_SENTRIES_CASE,
];

/// Every committed case that sits exactly on the size budget: [`BUDGET_CASE`],
/// then [`BESIDE_BUDGET_CASES`]. The budget line measures each with the
/// shapes.
pub const AT_BUDGET_CASES: [&str; 6] = [
    BUDGET_CASE,
    BUDGET_ALG_CARDS_CASE,
    BUDGET_CARDS_CASE,
    BUDGET_GUN_CARDS_CASE,
    BUDGET_GUNS_CASE,
    BUDGET_SENTRIES_CASE,
];

/// One committed verifier case: its name and its exact bytes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Case {
    /// The file stem, which is also its golden directory's name.
    pub name: String,
    /// The playbook bytes, exactly as committed.
    pub bytes: Vec<u8>,
}

/// Where the committed cases live, under the workspace root.
#[must_use]
pub fn cases_dir(root: &Path) -> PathBuf {
    root.join("crates")
        .join("verifier")
        .join("tests")
        .join("cases")
}

/// Every committed case, in name order.
///
/// # Errors
///
/// When the directory cannot be read, holds no case, or lacks one of
/// [`AT_BUDGET_CASES`]: a measurement over fewer inputs than it names is not
/// one.
pub fn committed_cases(root: &Path) -> Result<Vec<Case>, Error> {
    let dir = cases_dir(root);
    let entries = fs::read_dir(&dir).map_err(|error| read_error(&dir, &error))?;
    let mut cases: Vec<Case> = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| read_error(&dir, &error))?.path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| {
                Error::Drift(format!(
                    "a case file's name is not UTF-8: {}",
                    path.display()
                ))
            })?;
        let bytes = fs::read(&path).map_err(|error| read_error(&path, &error))?;
        cases.push(Case {
            name: name.to_owned(),
            bytes,
        });
    }
    cases.sort_by(|left, right| left.name.cmp(&right.name));
    if cases.is_empty() {
        return Err(Error::Empty(format!("{} holds no case", dir.display())));
    }
    for named in AT_BUDGET_CASES {
        if !cases.iter().any(|case| case.name == named) {
            return Err(Error::Empty(format!(
                "{} holds no {named}.json",
                dir.display()
            )));
        }
    }
    Ok(cases)
}

/// The rules table every case is verified against: the committed one.
///
/// # Errors
///
/// When `rules/rules.v1.json` cannot be read or decoded.
pub fn committed_rules(root: &Path) -> Result<RulesTable, Error> {
    let path = root.join("rules").join("rules.v1.json");
    RulesTable::load(&path).map_err(|error| Error::Rules(format!("{}: {error}", path.display())))
}

/// The seat's frozen planning snapshot, as `crates/verifier/tests/verifier.rs`
/// writes it in `fixture_snapshot`.
///
/// # Errors
///
/// When the snapshot will not encode.
pub fn fixture_snapshot() -> Result<Vec<u8>, Error> {
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        ..Snapshot::default()
    }
    .to_bytes()
    .map_err(|error| Error::Codec {
        what: "encoding the fixture snapshot".to_owned(),
        reason: error.to_string(),
    })
}

/// The seat's frozen snapshot with a coming segment in it, as
/// `crates/verifier/tests/verifier.rs` writes it in `segment_snapshot`.
///
/// # Errors
///
/// When the snapshot will not encode.
pub fn segment_snapshot() -> Result<Vec<u8>, Error> {
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        coming_segment_ms: 180_000,
        ..Snapshot::default()
    }
    .to_bytes()
    .map_err(|error| Error::Codec {
        what: "encoding the segment snapshot".to_owned(),
        reason: error.to_string(),
    })
}

/// The cases checked against [`segment_snapshot`], as
/// `crates/verifier/tests/verifier.rs` lists them in `SEGMENT_CASES`.
pub const SEGMENT_CASES: &[&str] = &["w0701_a_route_longer_than_the_segment"];

fn beacon(
    id: &str,
    side: Ownership,
    mandate: MandateKind,
    at: (i32, i32, i32),
    is_core: bool,
    tags: &[&str],
) -> KnownBeacon {
    KnownBeacon {
        beacon_id: id.to_owned(),
        owner: if side == Ownership::EnemyKnown {
            SeatId::new(1)
        } else {
            SeatId::new(0)
        },
        side,
        mandate,
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        at: Voxel {
            x: at.0,
            y: at.1,
            z: at.2,
        },
        is_core,
    }
}

/// The fixture's core, `b_01`: its column and height in [`fixture_scope`],
/// as `crates/verifier/tests/verifier.rs` writes it. The generated shapes'
/// anchors stand round it (`crate::shapes::Core::fixture`).
pub const FIXTURE_CORE_AT: [i32; 3] = [80, 11, 55];

/// The seat's view every case is checked against, as
/// `crates/verifier/tests/verifier.rs` writes it in `fixture_scope`.
#[must_use]
pub fn fixture_scope() -> Scope {
    Scope::new(
        SeatId::new(0),
        SeatEconomy {
            treasury: Money::new(200),
            supply: Kw::new(10),
            draw: Kw::new(4),
        },
    )
    .with_beacon(beacon(
        "b_01",
        Ownership::Own,
        MandateKind::Build,
        (FIXTURE_CORE_AT[0], FIXTURE_CORE_AT[1], FIXTURE_CORE_AT[2]),
        true,
        &[],
    ))
    .with_beacon(beacon(
        "b_02",
        Ownership::Own,
        MandateKind::Mine,
        (100, 20, 58),
        false,
        &["east"],
    ))
    .with_beacon(beacon(
        "e_01",
        Ownership::EnemyKnown,
        MandateKind::Unspecified,
        (300, 300, 40),
        false,
        &[],
    ))
}

/// [`fixture_scope`] with a grid that is already short, as
/// `crates/verifier/tests/verifier.rs` writes it in `short_scope`.
#[must_use]
pub fn short_scope() -> Scope {
    let plain = fixture_scope();
    let mut short = Scope::new(
        plain.seat(),
        SeatEconomy {
            treasury: plain.economy().treasury,
            supply: Kw::new(4),
            draw: Kw::new(10),
        },
    );
    for known in plain.beacons() {
        short.push_beacon(known.clone());
    }
    short
}

/// The cases checked against [`short_scope`], as
/// `crates/verifier/tests/verifier.rs` lists them in `SHORT_CASES`.
pub const SHORT_CASES: &[&str] = &["w0601_an_existing_shortfall"];

/// The cases checked against [`map_scope`], as
/// `crates/verifier/tests/verifier.rs` lists them in `MAP_CASES`: every case
/// that names or describes a feature, and the one whose lint reads the map
/// around a fixed site.
pub const MAP_CASES: &[&str] = &[
    "budget_128_cards",
    "budget_128_gun_cards",
    "budget_128_guns",
    "budget_128_sentries",
    "cover_the_nearest_vent",
    "e0111_covering_without_coverage",
    "e0111_pick_without_a_rank",
    "e0407_covering_outside_a_place_step",
    "e0408_on_outside_a_build_target",
    "e0409_covered_outside_a_covering_deploy",
    "e0410_removing_by_a_description",
    "e0411_coverage_under_on",
    "e0412_unknown_feature",
    "e0413_a_seam_under_on",
    "w0704_a_lost_feature",
    "w0705_an_earlier_step_places_a_beacon",
    "w0706_a_fixed_site_by_a_covered_vent",
    "w0711_a_sentrys_arc_over_a_haul",
];

fn feature(
    id: &str,
    kind: FeatureKind,
    grade: Richness,
    at: (i32, i32),
    live: bool,
    covered_by: Option<&str>,
) -> KnownFeature {
    KnownFeature {
        feature_id: id.to_owned(),
        kind,
        grade,
        x: at.0,
        y: at.1,
        live,
        covered_by: covered_by.map(str::to_owned),
    }
}

/// [`fixture_scope`] with the map's features and the commander's position, as
/// `crates/verifier/tests/verifier.rs` writes it in `map_scope`.
#[must_use]
pub fn map_scope() -> Scope {
    fixture_scope()
        .with_feature(feature(
            "seam_104_24",
            FeatureKind::Seam,
            Richness::Standard,
            (104, 24),
            true,
            Some("b_02"),
        ))
        .with_feature(feature(
            "seam_200_60",
            FeatureKind::Seam,
            Richness::Rich,
            (200, 60),
            true,
            None,
        ))
        .with_feature(feature(
            "vent_150_25",
            FeatureKind::Vent,
            Richness::Standard,
            (150, 25),
            true,
            None,
        ))
        .with_feature(feature(
            "vent_40_40",
            FeatureKind::Vent,
            Richness::Lean,
            (40, 40),
            false,
            None,
        ))
        .with_feature(feature(
            "vent_90_20",
            FeatureKind::Vent,
            Richness::Lean,
            (90, 20),
            true,
            Some("b_01"),
        ))
        .with_commander(Voxel {
            x: 82,
            y: 13,
            z: 55,
        })
}

/// The cases checked against [`sight_scope`], as
/// `crates/verifier/tests/verifier.rs` lists them in `SIGHT_CASES` (S2's `vfy2`).
pub const SIGHT_CASES: &[&str] = &[
    "w0720_a_raid_on_an_old_look_of_a_beacon",
    "w0703_a_reference_resting_on_an_old_sighting",
];

/// [`fixture_scope`] with the seat's sightings, as
/// `crates/verifier/tests/verifier.rs` writes it in `sight_scope`.
#[must_use]
pub fn sight_scope() -> Scope {
    fixture_scope()
        .with_sighting(Sighting {
            what: Sighted::Beacon("e_01".to_owned()),
            at: Voxel {
                x: 300,
                y: 300,
                z: 40,
            },
            age_ms: 240_000,
        })
        .with_sighting(Sighting {
            what: Sighted::Commander(SeatId::new(1)),
            at: Voxel {
                x: 290,
                y: 295,
                z: 40,
            },
            age_ms: 30_000,
        })
}

/// [`fixture_scope`], as `crates/verifier/tests/verifier.rs` writes it in
/// `cable_scope`, with three more Build Stakes of the seat's own on
/// `b_01`'s row and two Stakes' holdfast, for S4's slice 3's cable and
/// roll cases:
///
/// | Stake | At | Holdfast |
/// | --- | --- | --- |
/// | `b_01` | 80, 11, 55 | entered |
/// | `b_02` | 100, 20, 58 | vouched by hand, entered |
/// | `b_03` | 100, 11, 55 | none |
/// | `b_04` | 90, 11, 55, on the run from `b_01` to `b_03` | none |
/// | `b_05` | 140, 11, 55, past `b_01`'s holding | none |
///
/// # Errors
///
/// [`Error::Drift`] when the view refuses a Stake's holdfast, which it does
/// only if [`fixture_scope`] no longer holds `b_01` or `b_02` as the seat's
/// own.
pub fn cable_scope() -> Result<Scope, Error> {
    let entered = StakeHoldfast {
        entered: true,
        ..StakeHoldfast::default()
    };
    let vouched = StakeHoldfast {
        vouched: true,
        entered: true,
        ..StakeHoldfast::default()
    };
    fixture_scope()
        .with_beacon(beacon(
            "b_03",
            Ownership::Own,
            MandateKind::Build,
            (100, 11, 55),
            false,
            &[],
        ))
        .with_beacon(beacon(
            "b_04",
            Ownership::Own,
            MandateKind::Build,
            (90, 11, 55),
            false,
            &[],
        ))
        .with_beacon(beacon(
            "b_05",
            Ownership::Own,
            MandateKind::Build,
            (140, 11, 55),
            false,
            &[],
        ))
        .with_holdfast("b_01", entered)
        .and_then(|scope| scope.with_holdfast("b_02", vouched))
        .map_err(|error| Error::Drift(format!("the cable fixture's holdfast: {error}")))
}

/// [`map_scope`] with every alg and part held, as `crates/verifier/tests/verifier.rs`
/// writes it in `alg_scope` (decisions-log item 334).
///
/// # Errors
///
/// [`Error::Drift`] when a licence does not join the view.
pub fn alg_scope() -> Result<Scope, Error> {
    use pharmakos_proto::gp::v1::Licence;
    [
        Licence::Arming,
        Licence::ClearLine,
        Licence::ClearBlast,
        Licence::TargetChoice,
        Licence::KinTag,
        Licence::KinNetwork,
    ]
    .into_iter()
    .try_fold(map_scope(), Scope::with_licence)
    .map_err(|error| Error::Drift(format!("the alg fixture's licences: {error}")))
}

/// The cases checked against [`alg_scope`], as
/// `crates/verifier/tests/verifier.rs` lists them in `ALG_CASES`.
pub const ALG_CASES: &[&str] = &["budget_128_alg_cards"];

/// The cases checked against [`cable_scope`], as
/// `crates/verifier/tests/verifier.rs` lists them in `CABLE_CASES`.
pub const CABLE_CASES: &[&str] = &[
    "e0520_a_cable_run_leaving_the_holding",
    "e0521_a_commission_with_no_vouch",
    "w0506_a_commission_before_its_vouch",
    "w0715_a_sentrys_arc_over_a_cable_run",
    "w0716_a_commissioned_stake_joined_to_nothing",
    "w0717_two_stakes_resting_on_one_cable",
    "w0718_a_cable_run_under_a_stake",
    "w0506_a_vouch_at_a_selector",
    "e0521_a_commission_at_an_entered_stake_with_no_vouch",
    "i0008_a_mortar_that_spares_its_own",
    "e0523_an_underwrite_with_no_vouch",
    "w0507_an_underwrite_before_its_vouch",
    "w0509_a_rote_resting_on_a_planned_underwrite",
    "w0510_a_house_at_an_unkeyed_stake",
];

/// [`cable_scope`] with surety (M4's `sur2`), as
/// `crates/verifier/tests/verifier.rs` writes it in `surety_scope`: `b_02`
/// underwritten, and `b_01`, `b_03` and `b_04`, each entered, its wards.
///
/// # Errors
///
/// As [`cable_scope`].
pub fn surety_scope() -> Result<Scope, Error> {
    let ward = StakeHoldfast {
        entered: true,
        warded: true,
        ..StakeHoldfast::default()
    };
    let mut scope = cable_scope()?;
    for stake in ["b_01", "b_03", "b_04"] {
        scope = scope
            .with_holdfast(stake, ward)
            .and_then(|scope| scope.with_guarantors(stake, vec!["b_02".to_owned()]))
            .map_err(|error| Error::Drift(format!("the surety fixture's holdfast: {error}")))?;
    }
    Ok(scope)
}

/// The cases checked against [`surety_scope`], as
/// `crates/verifier/tests/verifier.rs` lists them in `SURETY_CASES`.
pub const SURETY_CASES: &[&str] = &["w0508_a_rote_at_a_ward_with_one_guarantor"];

/// [`cable_scope`] with `b_01`, `b_02` and `b_03` vouched by hand, entered
/// and joined on the roll, and the seat's cables as [`net_snapshot`] holds
/// them, as `crates/verifier/tests/verifier.rs` writes it in `net_scope`.
///
/// # Errors
///
/// As [`cable_scope`].
pub fn net_scope() -> Result<Scope, Error> {
    let joined = StakeHoldfast {
        vouched: true,
        entered: true,
        roll: Roll::Joined,
        warded: false,
        doubt: Doubt::Clear,
    };
    cable_scope()?
        .with_holdfast("b_01", joined)
        .and_then(|scope| scope.with_holdfast("b_02", joined))
        .and_then(|scope| scope.with_holdfast("b_03", joined))
        .and_then(|scope| scope.with_cable(known_cable("b_02", "b_01", true, &[])))
        .and_then(|scope| scope.with_cable(known_cable("b_05", "b_01", true, &[])))
        .and_then(|scope| scope.with_cable(known_cable("b_01", "b_03", false, &["b_01"])))
        .map_err(|error| Error::Drift(format!("the network fixture's holdfast: {error}")))
}

/// One of the seat's own cables as the view holds it, its run walked from
/// `from`.
fn known_cable(from: &str, to: &str, whole: bool, laid_by: &[&str]) -> KnownCable {
    KnownCable {
        from: from.to_owned(),
        to: to.to_owned(),
        whole,
        laid_by: laid_by.iter().map(|stake| (*stake).to_owned()).collect(),
    }
}

/// The seat's frozen snapshot with its network in it, as
/// `crates/verifier/tests/verifier.rs` writes it in `net_snapshot`: five
/// Stakes of the seat's own and two of another seat's, three cables, one
/// cable target and two structures.
///
/// # Errors
///
/// [`Error::Codec`] when the snapshot does not encode.
pub fn net_snapshot() -> Result<Vec<u8>, Error> {
    let at = |x: i16, y: i16, z: i16| {
        [
            Fx::from_voxels(x).raw(),
            Fx::from_voxels(y).raw(),
            Fx::from_voxels(z).raw(),
        ]
    };
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        beacon_id: vec![7, 3, 9, 4, 5, 11, 12],
        beacon_seat: vec![0, 0, 0, 0, 0, 1, 1],
        beacon_hp: vec![100; 7],
        beacon_free: vec![0; 7],
        beacon_ordinal: vec![1, 2, 3, 4, 5, 1, 2],
        cable_seat: vec![0, 0, 1],
        cable_near: vec![3, 5, 11],
        cable_far: vec![7, 7, 12],
        cable_bits: vec![3, 3, 3],
        target_beacon: vec![7],
        target_cable_near: vec![7],
        target_cable_far: vec![9],
        structure_seat: vec![0, 1],
        structure_free: vec![0, 0],
        structure_hp: vec![100, 100],
        structure_ruined_at: vec![NOT_RUINED, NOT_RUINED],
        structure_pos: [at(100, 15, 58), at(100, 17, 58)].concat(),
        ..Snapshot::default()
    }
    .to_bytes()
    .map_err(|error| Error::Codec {
        what: "encoding the network snapshot".to_owned(),
        reason: error.to_string(),
    })
}

/// The cases checked against [`net_scope`] and [`net_snapshot`], as
/// `crates/verifier/tests/verifier.rs` lists them in `NET_CASES`.
pub const NET_CASES: &[&str] = &[
    "a_cable_whole_in_the_snapshot_written_again",
    "two_build_stakes_lay_one_cable",
    "w0718_a_cable_run_under_a_structure",
    "w0717_a_strike_leaves_two_stakes_on_one_cable",
    "a_commission_at_a_selector_turns_the_roll_warnings_off",
];

/// The snapshot the cases [`STAKE_CASES`] name are checked against, as
/// `crates/verifier/tests/verifier.rs` writes it in `stake_snapshot`: one
/// Stake of the seat's own, unkeyed, at a known place, so that a gun homed
/// there has a column to read from (M3's `gun2`).
///
/// # Errors
///
/// [`Error::Codec`] when the snapshot does not encode.
pub fn stake_snapshot() -> Result<Vec<u8>, Error> {
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        beacon_id: vec![7],
        beacon_seat: vec![0],
        beacon_hp: vec![100],
        beacon_free: vec![0],
        beacon_ordinal: vec![1],
        beacon_pressed: vec![0],
        beacon_pos: vec![
            Fx::from_voxels(80).raw(),
            Fx::from_voxels(11).raw(),
            Fx::from_voxels(55).raw(),
        ],
        ..Snapshot::default()
    }
    .to_bytes()
    .map_err(|error| Error::Codec {
        what: "encoding the Stake snapshot".to_owned(),
        reason: error.to_string(),
    })
}

/// The cases checked against [`stake_snapshot`], as
/// `crates/verifier/tests/verifier.rs` lists them in `STAKE_CASES`.
pub const STAKE_CASES: &[&str] = &[
    "i0008_a_mortar_that_spares_its_own",
    "w0723_a_wall_above_a_guns_eye",
];

/// [`fixture_scope`] as a seat that has seen its enemy sees it, for M6's
/// tampering cases, as
/// `crates/verifier/tests/verifier.rs` writes it in `tamper_scope`:
///
/// | What | Where | Told |
/// | --- | --- | --- |
/// | `e_01`, seat 1's | 300, 300, 40 | in live vision, Vouched |
/// | seat 1's Sentry | 290, 300, 40 | in live vision, facing east |
/// | seat 1's autocannon | 310, 305, 40 | last seen 60 000 ms ago |
/// | `b_01`, the seat's own | 80, 11, 55 | Commissioned in force, in doubt |
/// | `b_02`, the seat's own | 100, 20, 58 | Commissioned in force |
///
/// # Errors
///
/// [`Error::Drift`] when the view refuses a fact, which it does only if
/// [`fixture_scope`] no longer holds the Stakes it names.
pub fn tamper_scope() -> Result<Scope, Error> {
    let joined = StakeHoldfast {
        vouched: true,
        entered: true,
        roll: Roll::Joined,
        ..StakeHoldfast::default()
    };
    let gun =
        |kind: StructureKind, at: (i32, i32, i32), facing: Option<u32>, age_ms: u32| KnownGun {
            owner: SeatId::new(1),
            machine: Machine::Structure(kind),
            at: Voxel {
                x: at.0,
                y: at.1,
                z: at.2,
            },
            facing: facing.and_then(QuarterTurns::new),
            age_ms,
        };
    fixture_scope()
        .with_sighting(Sighting {
            what: Sighted::Beacon("e_01".to_owned()),
            at: Voxel {
                x: 300,
                y: 300,
                z: 40,
            },
            age_ms: 0,
        })
        .with_enemy_grade("e_01", Grade::Vouched)
        .and_then(|scope| {
            scope.with_known_gun(gun(StructureKind::Sentry, (290, 300, 40), Some(1), 0))
        })
        .and_then(|scope| {
            scope.with_known_gun(gun(StructureKind::Autocannon, (310, 305, 40), None, 60_000))
        })
        .and_then(|scope| {
            scope.with_holdfast(
                "b_01",
                StakeHoldfast {
                    doubt: Doubt::InDoubt,
                    ..joined
                },
            )
        })
        .and_then(|scope| scope.with_holdfast("b_02", joined))
        .map_err(|error| Error::Drift(format!("the tampering fixture's facts: {error}")))
}

/// The seat's frozen snapshot with `b_01`, `b_02` and the one gun the seat
/// has, a Sentry of `b_02`'s beside its key-core, facing east, as
/// `crates/verifier/tests/verifier.rs` writes it in `tamper_snapshot`.
///
/// # Errors
///
/// [`Error::Codec`] when the snapshot does not encode.
pub fn tamper_snapshot() -> Result<Vec<u8>, Error> {
    let raw = |voxels: i16| Fx::from_voxels(voxels).raw();
    Snapshot {
        version: SNAPSHOT_VERSION,
        match_seed: 0x0102_0304_0506_0708,
        tick: 3_600,
        beacon_id: vec![7, 3],
        beacon_seat: vec![0, 0],
        beacon_hp: vec![100, 100],
        beacon_free: vec![0, 0],
        beacon_ordinal: vec![1, 2],
        beacon_pressed: vec![3, 3],
        beacon_pos: vec![raw(80), raw(11), raw(55), raw(100), raw(20), raw(58)],
        beacon_in_doubt: vec![1, 0],
        structure_kind: vec![StructureKind::Sentry.id()],
        structure_seat: vec![0],
        structure_free: vec![0],
        structure_hp: vec![100],
        structure_home: vec![3],
        structure_rotation: vec![1],
        structure_ruined_at: vec![NOT_RUINED],
        structure_pos: vec![raw(98), raw(20), raw(58)],
        ..Snapshot::default()
    }
    .to_bytes()
    .map_err(|error| Error::Codec {
        what: "encoding the tampering snapshot".to_owned(),
        reason: error.to_string(),
    })
}

/// The cases checked against [`tamper_scope`] and [`tamper_snapshot`], as
/// `crates/verifier/tests/verifier.rs` lists them in `TAMPER_CASES`.
pub const TAMPER_CASES: &[&str] = &[
    "w0512_a_stake_in_doubt_no_row_scans",
    "w0513_a_stake_whose_only_gun_is_stood_down",
    "w0719_a_strip_in_a_sentrys_arc",
    "w0722_a_mortar_on_marks_over_its_own_raid",
];

/// Everything one QUICK call is a function of, apart from the playbook.
#[derive(Debug)]
pub struct Fixture {
    rules: RulesTable,
    scope: Scope,
    map_scope: Scope,
    alg_scope: Scope,
    short_scope: Scope,
    sight_scope: Scope,
    cable_scope: Scope,
    net_scope: Scope,
    surety_scope: Scope,
    snapshot: Vec<u8>,
    segment_snapshot: Vec<u8>,
    net_snapshot: Vec<u8>,
    stake_snapshot: Vec<u8>,
    tamper_scope: Scope,
    tamper_snapshot: Vec<u8>,
}

impl Fixture {
    /// The committed rules table, [`fixture_scope`], [`map_scope`],
    /// [`alg_scope`], [`short_scope`], [`sight_scope`], [`cable_scope`], [`net_scope`],
    /// [`surety_scope`], [`tamper_scope`], [`fixture_snapshot`],
    /// [`segment_snapshot`], [`net_snapshot`], [`stake_snapshot`] and
    /// [`tamper_snapshot`].
    ///
    /// # Errors
    ///
    /// As [`committed_rules`], [`alg_scope`], [`cable_scope`], [`net_scope`],
    /// [`surety_scope`], [`tamper_scope`],
    /// [`fixture_snapshot`], [`segment_snapshot`], [`net_snapshot`],
    /// [`stake_snapshot`] and [`tamper_snapshot`].
    pub fn committed(root: &Path) -> Result<Fixture, Error> {
        Ok(Fixture {
            rules: committed_rules(root)?,
            scope: fixture_scope(),
            map_scope: map_scope(),
            alg_scope: alg_scope()?,
            short_scope: short_scope(),
            sight_scope: sight_scope(),
            cable_scope: cable_scope()?,
            net_scope: net_scope()?,
            surety_scope: surety_scope()?,
            snapshot: fixture_snapshot()?,
            segment_snapshot: segment_snapshot()?,
            net_snapshot: net_snapshot()?,
            stake_snapshot: stake_snapshot()?,
            tamper_scope: tamper_scope()?,
            tamper_snapshot: tamper_snapshot()?,
        })
    }

    /// The view a case is checked against: [`map_scope`] for the cases
    /// [`MAP_CASES`] names, [`alg_scope`] for [`ALG_CASES`], [`net_scope`]
    /// for [`NET_CASES`], [`tamper_scope`] for [`TAMPER_CASES`], [`sight_scope`]
    /// for [`SIGHT_CASES`], [`surety_scope`] for [`SURETY_CASES`],
    /// [`cable_scope`] for [`CABLE_CASES`],
    /// [`short_scope`] for [`SHORT_CASES`], [`fixture_scope`] for every other.
    #[must_use]
    pub fn scope_for(&self, case: &Case) -> &Scope {
        if MAP_CASES.contains(&case.name.as_str()) {
            &self.map_scope
        } else if TAMPER_CASES.contains(&case.name.as_str()) {
            &self.tamper_scope
        } else if ALG_CASES.contains(&case.name.as_str()) {
            &self.alg_scope
        } else if NET_CASES.contains(&case.name.as_str()) {
            &self.net_scope
        } else if SIGHT_CASES.contains(&case.name.as_str()) {
            &self.sight_scope
        } else if SURETY_CASES.contains(&case.name.as_str()) {
            &self.surety_scope
        } else if CABLE_CASES.contains(&case.name.as_str()) {
            &self.cable_scope
        } else if SHORT_CASES.contains(&case.name.as_str()) {
            &self.short_scope
        } else {
            &self.scope
        }
    }

    /// The snapshot a case is checked against: [`segment_snapshot`] for the
    /// cases [`SEGMENT_CASES`] names, [`net_snapshot`] for [`NET_CASES`],
    /// [`stake_snapshot`] for [`STAKE_CASES`], [`tamper_snapshot`] for
    /// [`TAMPER_CASES`], [`fixture_snapshot`] for every other.
    #[must_use]
    pub fn snapshot_for(&self, case: &Case) -> &[u8] {
        if SEGMENT_CASES.contains(&case.name.as_str()) {
            &self.segment_snapshot
        } else if NET_CASES.contains(&case.name.as_str()) {
            &self.net_snapshot
        } else if TAMPER_CASES.contains(&case.name.as_str()) {
            &self.tamper_snapshot
        } else if STAKE_CASES.contains(&case.name.as_str()) {
            &self.stake_snapshot
        } else {
            &self.snapshot
        }
    }

    /// One report, as the verifier goldens are made: `Input::new` then
    /// `verify` at `depth`, against the case's view.
    ///
    /// # Errors
    ///
    /// When the rules table lacks a block the checks read.
    pub fn report(&self, case: &Case, depth: Depth) -> Result<VerifyReport, Error> {
        let scope = self.scope_for(case);
        let input = Input::new(&case.bytes, self.snapshot_for(case), scope, &self.rules)
            .map_err(|gap| Error::Rules(format!("assembling the verifier's input: {gap}")))?;
        Ok(verify(&input, depth))
    }

    /// One timed QUICK call, in nanoseconds.
    ///
    /// # Errors
    ///
    /// As [`Fixture::report`]; the error is checked after the clock stops.
    pub fn time_quick(&self, case: &Case) -> Result<u128, Error> {
        self.time(case, Depth::Quick)
    }

    /// One timed call at `depth`, in nanoseconds: the timed region is
    /// [`Fixture::report`], `Input::new` then `verify`, and nothing else.
    ///
    /// # Errors
    ///
    /// As [`Fixture::report`]; the error is checked after the clock stops.
    pub fn time(&self, case: &Case, depth: Depth) -> Result<u128, Error> {
        let started = Instant::now();
        let report = self.report(case, depth);
        let elapsed = started.elapsed().as_nanos();
        let report = report?;
        // Read after the clock stops, so the optimiser cannot drop the call.
        std::hint::black_box(&report);
        Ok(elapsed)
    }

    /// The same fixture under another rules table: P1 FULL's sized tables
    /// ([`crate::full::sized_rules`]), every view and snapshot unchanged.
    #[must_use]
    pub fn with_rules(self, rules: RulesTable) -> Fixture {
        Fixture { rules, ..self }
    }

    /// The rules table every call is verified against.
    #[must_use]
    pub const fn rules(&self) -> &RulesTable {
        &self.rules
    }
}

/// How many calls of each case are timed, and how many are thrown away first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct QuickPlan {
    /// Untimed calls per case before the sample, so the sample measures the
    /// verifier rather than the first touch of its code and data.
    pub warmup: usize,
    /// Timed calls per case.
    pub calls: usize,
}

/// What [`measure`] found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QuickTiming {
    /// How many committed cases were timed.
    pub cases: usize,
    /// Timed calls per case, as taken: the fewest any case's own sample holds.
    pub calls_per_case: usize,
    /// Every timed call of every case, pooled.
    pub pooled: Summary,
    /// [`BUDGET_CASE`]'s calls alone.
    pub budget: Summary,
    /// Each case of [`BESIDE_BUDGET_CASES`], its calls alone, in that order.
    pub beside: Vec<AtBudget>,
    /// The case whose own p99 was the highest, and that p99.
    pub slowest: (String, u128),
}

/// One committed case beside [`BUDGET_CASE`] on the size budget, timed alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AtBudget {
    /// The case's name, one of [`BESIDE_BUDGET_CASES`].
    pub name: &'static str,
    /// Its calls alone.
    pub summary: Summary,
}

/// Time QUICK over `cases`, each `plan.calls` times after `plan.warmup`
/// untimed calls, case after case in name order.
///
/// # Errors
///
/// When `cases` lacks one of [`AT_BUDGET_CASES`], `plan.calls` is zero, or a
/// call cannot assemble its input.
pub fn measure(fixture: &Fixture, cases: &[Case], plan: QuickPlan) -> Result<QuickTiming, Error> {
    measure_at(fixture, cases, plan, Depth::Quick)
}

/// [`measure`] at `depth`: FULL's figures over the same cases are P1 FULL's
/// (S3's plan, section 5.2 item 1).
///
/// # Errors
///
/// As [`measure`].
pub fn measure_at(
    fixture: &Fixture,
    cases: &[Case],
    plan: QuickPlan,
    depth: Depth,
) -> Result<QuickTiming, Error> {
    if plan.calls == 0 {
        return Err(Error::Empty(format!(
            "a {depth:?} measurement of zero calls measures nothing"
        )));
    }
    let room = cases
        .len()
        .checked_mul(plan.calls)
        .ok_or(Error::Overflow("the pooled calls"))?;
    let mut pooled: Vec<u128> = Vec::with_capacity(room);
    let mut taken: Option<usize> = None;
    let mut budget: Option<Summary> = None;
    let mut beside: [Option<Summary>; BESIDE_BUDGET_CASES.len()] =
        [None; BESIDE_BUDGET_CASES.len()];
    let mut slowest: (String, u128) = (String::new(), 0);
    for case in cases {
        for _ in 0..plan.warmup {
            fixture.time(case, depth)?;
        }
        let mut own: Vec<u128> = Vec::with_capacity(plan.calls);
        for _ in 0..plan.calls {
            own.push(fixture.time(case, depth)?);
        }
        taken = Some(match taken {
            Some(fewest) => fewest.min(own.len()),
            None => own.len(),
        });
        pooled.extend_from_slice(&own);
        let summary = Summary::of(own)?;
        if summary.p99_ns > slowest.1 || slowest.0.is_empty() {
            slowest = (case.name.clone(), summary.p99_ns);
        }
        if case.name == BUDGET_CASE {
            budget = Some(summary);
        } else if let Some(slot) = BESIDE_BUDGET_CASES
            .iter()
            .position(|named| *named == case.name)
            .and_then(|index| beside.get_mut(index))
        {
            *slot = Some(summary);
        }
    }
    let budget = budget.ok_or_else(|| Error::Empty(format!("the cases hold no {BUDGET_CASE}")))?;
    let beside = BESIDE_BUDGET_CASES
        .into_iter()
        .zip(beside)
        .map(|(name, summary)| {
            summary
                .map(|summary| AtBudget { name, summary })
                .ok_or_else(|| Error::Empty(format!("the cases hold no {name}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let calls_per_case = taken.ok_or_else(|| Error::Empty("no case was timed".to_owned()))?;
    Ok(QuickTiming {
        cases: cases.len(),
        calls_per_case,
        pooled: Summary::of(pooled)?,
        budget,
        beside,
        slowest,
    })
}

/// The notices for one QUICK measurement, word for word. Pure, so the text is
/// pinned by a unit test.
#[must_use]
pub fn notices(timing: &QuickTiming, role: crate::provenance::Role, os: &str) -> Vec<String> {
    vec![
        format!(
            "::notice title=QUICK p99::{} p99, {} p50 on {os}, over {} committed verifier cases \
             x {} calls each, timed singly (Input::new then verify at QUICK); spec section 16's \
             P1 bar is 5 ms p99; {}",
            micros(timing.pooled.p99_ns),
            micros(timing.pooled.p50_ns),
            timing.cases,
            timing.calls_per_case,
            role.words("P1's QUICK bar"),
        ),
        format!(
            "::notice title=QUICK p99 at the size budget::{BUDGET_CASE}: {} p99, {} p50 on {os} \
             over {} calls; {}slowest case by p99: {} at {}",
            micros(timing.budget.p99_ns),
            micros(timing.budget.p50_ns),
            timing.budget.samples,
            timing
                .beside
                .iter()
                .map(|at| format!(
                    "{}: {} p99, {} p50 over {} calls; ",
                    at.name,
                    micros(at.summary.p99_ns),
                    micros(at.summary.p50_ns),
                    at.summary.samples,
                ))
                .collect::<Vec<_>>()
                .concat(),
            timing.slowest.0,
            micros(timing.slowest.1),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notices_are_word_for_word() {
        let timing = QuickTiming {
            cases: 48,
            calls_per_case: 200,
            pooled: Summary {
                p50_ns: 41_000,
                p99_ns: 1_250_500,
                mean_ns: 60_000,
                max_ns: 2_000_000,
                samples: 9_600,
            },
            budget: Summary {
                p50_ns: 300_000,
                p99_ns: 400_001,
                mean_ns: 310_000,
                max_ns: 500_000,
                samples: 200,
            },
            beside: vec![
                AtBudget {
                    name: BUDGET_CARDS_CASE,
                    summary: Summary {
                        p50_ns: 350_000,
                        p99_ns: 380_000,
                        mean_ns: 355_000,
                        max_ns: 390_000,
                        samples: 200,
                    },
                },
                AtBudget {
                    name: BUDGET_GUN_CARDS_CASE,
                    summary: Summary {
                        p50_ns: 360_000,
                        p99_ns: 385_000,
                        mean_ns: 365_000,
                        max_ns: 395_000,
                        samples: 200,
                    },
                },
                AtBudget {
                    name: BUDGET_GUNS_CASE,
                    summary: Summary {
                        p50_ns: 1_500_000,
                        p99_ns: 1_800_000,
                        mean_ns: 1_600_000,
                        max_ns: 1_900_000,
                        samples: 200,
                    },
                },
                AtBudget {
                    name: BUDGET_SENTRIES_CASE,
                    summary: Summary {
                        p50_ns: 2_000_000,
                        p99_ns: 2_500_000,
                        mean_ns: 2_100_000,
                        max_ns: 2_600_000,
                        samples: 200,
                    },
                },
            ],
            slowest: ("budget_128".to_owned(), 400_001),
        };
        assert_eq!(
            notices(&timing, crate::provenance::Role::Published, "windows"),
            vec![
                "::notice title=QUICK p99::1250.500 us p99, 41.000 us p50 on windows, over 48 \
                 committed verifier cases x 200 calls each, timed singly (Input::new then verify \
                 at QUICK); spec section 16's P1 bar is 5 ms p99; published here and gated \
                 nowhere (the gate, P1's QUICK bar, is certified on the owner's machine)"
                    .to_owned(),
                "::notice title=QUICK p99 at the size budget::budget_128: 400.001 us p99, \
                 300.000 us p50 on windows over 200 calls; budget_128_cards: 380.000 us p99, \
                 350.000 us p50 over 200 calls; budget_128_gun_cards: 385.000 us p99, 360.000 us \
                 p50 over 200 calls; budget_128_guns: 1800.000 us p99, 1500.000 us p50 over 200 \
                 calls; budget_128_sentries: 2500.000 us p99, 2000.000 us p50 over 200 calls; \
                 slowest case by p99: budget_128 at 400.001 us"
                    .to_owned(),
            ]
        );
    }

    /// The at-budget list is the budget case and then the cases beside it, so
    /// the notices and the budget line name the same cases.
    #[test]
    fn the_at_budget_cases_are_the_budget_case_and_those_beside_it() {
        assert!(
            std::iter::once(BUDGET_CASE)
                .chain(BESIDE_BUDGET_CASES)
                .eq(AT_BUDGET_CASES)
        );
    }

    #[test]
    fn zero_calls_is_refused() {
        let root = crate::workspace_root();
        let fixture = Fixture::committed(&root).expect("the committed fixture");
        let cases = committed_cases(&root).expect("the committed cases");
        assert!(
            measure(
                &fixture,
                &cases,
                QuickPlan {
                    warmup: 0,
                    calls: 0
                }
            )
            .is_err()
        );
    }
}
