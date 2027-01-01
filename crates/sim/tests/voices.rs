// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! M8's `voice2a`: a Stake is put on the air by a visit, and the sets of a seat speak and
//! hear (`docs/design/m8-plan-voices.md`, sections 2 and 3).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_sim::events::EventKind;
use pharmakos_sim::holdfast::{FirstRound, Press};
use pharmakos_sim::interpreter::{InterfaceTimes, Plan, StepFailed, StepFailure};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, StructureKind};
use pharmakos_sim::voice::PageLength;
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{FileRefused, World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_0B0E_0001;
const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn world_of(segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round: Some(FirstRound::WarmStart),
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn column(world: &World, stake: BeaconId) -> [i32; 2] {
    let row = world.beacons().row_of(stake).expect("a Stake").index();
    let [x, y, _] = world.beacons().positions()[row];
    [x.floor_voxels(), y.floor_voxels()]
}

fn core_of(world: &World, seat: SeatId) -> BeaconId {
    let row = world.beacons().row_of_ordinal(seat, 0).expect("a core");
    BeaconId::new(world.beacons().ids()[row])
}

fn stand(world: &World, [x, y]: [i32; 2]) -> [Fx; 3] {
    world.standing_point([x, y, 0])
}

/// A playbook whose one visit, to `b_01`, writes `rows`.
fn visiting(rows: &str) -> gp::v1::Playbook {
    let text = [
        r#"{"schema_version":{"major":1},"meta":{"title":"air","author_kind":"HUMAN"},"#,
        r#""declarative":{"route":[{"label":"visit","interface":{"beacon":{"beacon_id":"b_01"},"rows":["#,
        rows,
        r#"]},"timeout_ms":500000,"on_fail":{"action":"SKIP"}},{"label":"stand","hold":{"ms":60000}}]},"#,
        r#""fallback":{"hold":{"at":{"safest":{}}}},"kind":"PLAYBOOK"}"#,
    ]
    .concat();
    pharmakos_proto::json::decode(&text).expect("a playbook")
}

/// A Stake `b_01` beside our core, and a playbook of one visit to it that writes `rows`.
struct Visit {
    runner: Runner,
    post: BeaconId,
}

impl Visit {
    fn of(rows: &str) -> Visit {
        let mut world = world_of(600_000);
        let [x, y] = column(&world, core_of(&world, OURS));
        let at = stand(&world, [x - 34, y + 6]);
        let post = world
            .place_beacon_directly(OURS, at, MandateKind::Survey, PRIORITY_NORMAL)
            .expect("a Stake");
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        let plan = Plan::compile(&visiting(rows), &rules()).expect("it compiles");
        runner.seal_playbook(OURS, plan).expect("a Lull takes it");
        runner.begin_push().expect("the Push begins");
        Visit { runner, post }
    }

    fn commission(&mut self) {
        for press in [Press::Vouch, Press::Commission] {
            assert!(self.runner.world_mut().press_directly(self.post, press));
        }
    }

    /// A Mast `away` voxels from the post along the map's x, homed to `home`.
    fn mast(&mut self, seat: SeatId, home: BeaconId, away: i32) {
        let world = self.runner.world_mut();
        let [x, y] = column(world, self.post);
        let at = stand(world, [x + away, y]);
        world
            .raise_structure(seat, home, StructureKind::RadioMast, at)
            .expect("room for a Mast");
    }

    /// Play until the visit's rows have committed, or its step failed: why.
    fn ends(&mut self) -> Result<(), StepFailure> {
        for _ in 0..8_000 {
            self.runner.step().expect("the tick runs").expect("a tick");
            let ours = |event: &&pharmakos_sim::events::Event| event.seat == Some(OURS);
            let events = self.runner.events().iter().filter(ours);
            let mut found = None;
            for event in events {
                match event.kind {
                    EventKind::StepFailed => {
                        let why = StepFailed::decode(event.value).expect("a reason");
                        found = Some(Err(why.reason));
                    }
                    EventKind::StepCompleted => found = Some(Ok(())),
                    _ => {}
                }
            }
            self.runner.clear_events();
            if let Some(found) = found {
                return found;
            }
        }
        panic!("the visit ends");
    }

    fn page(&self) -> Option<PageLength> {
        let world = self.runner.world();
        let row = world.beacons().row_of(self.post).expect("it stands");
        Some(world.on_the_air().page(row.index())?.length)
    }
}

const KEY: &str = r#"{"press":{"kind":"KEY","page_beats":32}}"#;

/// A commissioned Stake a lit Mast hears is put on the air by hand, with the page the row
/// asks for.
#[test]
fn a_key_press_puts_a_stake_on_the_air() {
    let mut visit = Visit::of(KEY);
    visit.commission();
    visit.mast(OURS, visit.post, 3);
    assert_eq!(visit.ends(), Ok(()));
    assert_eq!(visit.page(), Some(PageLength::ThirtyTwo));
}

/// Pressed again, it is a fresh page, and its length is the second press's.
#[test]
fn pressed_again_it_issues_a_fresh_page() {
    let twice = [KEY, r#"{"press":{"kind":"KEY","page_beats":64}}"#].join(",");
    let mut visit = Visit::of(&twice);
    visit.commission();
    visit.mast(OURS, visit.post, 3);
    assert_eq!(visit.ends(), Ok(()));
    assert_eq!(visit.page(), Some(PageLength::SixtyFour));
    let world = visit.runner.world();
    let row = world.beacons().row_of(visit.post).unwrap().index();
    assert_eq!(world.on_the_air().key(row).unwrap().presses, 2);
}

/// Off the roll no key is pressed, and it is said before any Mast is looked for.
#[test]
fn only_a_commissioned_stake_joins_the_air() {
    for presses in [&[][..], &[Press::Vouch]] {
        let mut visit = Visit::of(KEY);
        for press in presses {
            let post = visit.post;
            assert!(visit.runner.world_mut().press_directly(post, *press));
        }
        assert_eq!(visit.ends(), Err(StepFailure::NotCommissioned));
        assert_eq!(visit.page(), None);
    }
}

/// One word for no Mast, a rival's, one at a dark Stake and one too far off.
#[test]
fn a_key_press_needs_a_lit_mast_in_reach() {
    type Put = fn(&mut Visit);
    let puts: [(&str, Put); 4] = [
        ("none", |_| {}),
        ("a rival's", |visit| {
            let theirs = core_of(visit.runner.world(), THEIRS);
            visit.mast(THEIRS, theirs, 3);
        }),
        ("dark", |visit| {
            let world = visit.runner.world_mut();
            let [x, y] = column(world, core_of(world, OURS));
            let at = stand(world, [x - 20, y + 20]);
            let dark = world
                .place_beacon_directly(OURS, at, MandateKind::Survey, PRIORITY_NORMAL)
                .expect("a Stake");
            // More of them than our grid can light again.
            for n in 0..40 {
                visit.mast(OURS, dark, 3 + n);
            }
            visit.runner.world_mut().set_dormant(dark, true);
        }),
        ("too far", |visit| {
            let core = core_of(visit.runner.world(), OURS);
            let [x, _] = column(visit.runner.world(), visit.post);
            let width = visit.runner.world().surface().size()[0];
            let away = if 2 * x > width { -193 } else { 193 };
            visit.mast(OURS, core, away);
        }),
    ];
    for (named, put) in puts {
        let mut visit = Visit::of(KEY);
        visit.commission();
        put(&mut visit);
        assert_eq!(visit.ends(), Err(StepFailure::NoMast), "{named}");
        assert_eq!(visit.page(), None, "{named}");
    }
}

/// Ground between halves how far a Mast hears: a wall of ground shuts out a Mast past 96
/// voxels, which hears the Stake over open ground, and not one within it.
#[test]
fn a_wall_shuts_out_a_far_mast_and_not_a_near_one() {
    for (away, wall, hears) in [(60, true, true), (130, false, true), (130, true, false)] {
        let mut visit = Visit::of(KEY);
        visit.commission();
        let core = core_of(visit.runner.world(), OURS);
        let [x, y] = column(visit.runner.world(), visit.post);
        let width = visit.runner.world().surface().size()[0];
        let sign = if 2 * x > width { -1 } else { 1 };
        // Flat and open between them, and the wall, where there is one, near the post.
        let near = x + sign * 8;
        let mut left = Vec::new();
        for step in 0..=away + 4 {
            for across in -1..=1 {
                for z in 1..64 {
                    let (x, y) = (x + sign * step, y + across);
                    let walled = wall && x == near && z < 60;
                    if step > 2 {
                        left.push(([x, y, z], z < 20 || walled));
                    }
                }
            }
        }
        for ([x, y, z], solid) in left {
            let material = if solid {
                Material::STONE
            } else {
                Material::AIR
            };
            if visit.runner.world().voxels().get([x, y, z]) == Some(material) {
                continue;
            }
            let edit = VoxelEdit::Set {
                at: [x, y, z],
                material,
                by: None,
            };
            while let Err(FileRefused::QueueFull { .. }) =
                visit.runner.world_mut().request_voxel_edit(edit)
            {
                visit.runner.step().expect("the tick runs");
            }
        }
        visit.runner.step().expect("the tick runs");
        visit.mast(OURS, core, sign * away);
        let ended = visit.ends();
        assert_eq!(
            ended.is_ok(),
            hears,
            "{away} voxels off, a wall: {wall}: {ended:?}"
        );
        if !hears {
            assert_eq!(ended, Err(StepFailure::NoMast));
        }
    }
}

/// "A longer page, a longer press": each beat adds its own time, and a page of no length
/// the rules list does not compile, nor one beside another press.
#[test]
fn a_longer_page_is_a_longer_press() {
    let times = InterfaceTimes::from_rules(&rules()).expect("the rate card");
    let price = |length| {
        pharmakos_sim::interpreter::Row::PressKey { page: length }
            .duration_ms(&times)
            .expect("a price")
    };
    assert_eq!(PageLength::ALL.map(price), [3_800, 4_600, 6_200]);
    for refused in [
        r#"{"press":{"kind":"KEY"}}"#,
        r#"{"press":{"kind":"KEY","page_beats":20}}"#,
        r#"{"press":{"kind":"KEY","page_beats":272}}"#,
        r#"{"press":{"kind":"VOUCH","page_beats":16}}"#,
    ] {
        assert!(
            matches!(
                Plan::compile(&visiting(refused), &rules()),
                Err(pharmakos_sim::interpreter::PlanError::PageRefused { .. })
            ),
            "{refused}"
        );
    }
}
