// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a rule may ask of the gunfire its commander heard (`heard_near`, M8's `ears4`;
//! `docs/design/sensing.md`, section 3.6): only what surely came from near counts, only
//! what the commander itself was told, and only as fresh as the rule says.
//!
//! What was heard is written into a save ([`Asked::answers`]), so each test says which
//! squares and when; `tests/ears.rs` holds how a gun gets there, and the `heard_near`
//! transcript of `tests/interpreter.rs` plays one that does.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp::v1::Playbook;
use pharmakos_proto::json;
use pharmakos_sim::air::{Patch, Square};
use pharmakos_sim::ears::HeardRow;
use pharmakos_sim::events::EventKind;
use pharmakos_sim::interpreter::Plan;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{SeatId, UnitId};
use pharmakos_sim::world::{World, WorldConfig};
use pharmakos_sim::{MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;
use std::sync::OnceLock;

const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("the rules: {error}"))
}

fn world() -> World {
    static BASE: OnceLock<World> = OnceLock::new();
    BASE.get_or_init(|| {
        World::new(&WorldConfig {
            match_seed: 0x00F1_2E00_C0DE_0001,
            seats: 2,
            rules: rules(),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![600_000],
                round_limit: 1,
                first_round: None,
            },
        })
        .unwrap_or_else(|error| panic!("generating the world: {error}"))
    })
    .clone()
}

fn column(at: [Fx; 3]) -> [i32; 2] {
    [at[0].floor_voxels(), at[1].floor_voxels()]
}

fn core_at(world: &World, of: SeatId) -> [i32; 2] {
    let row = world.beacons().row_of_ordinal(of, 0).expect("a core");
    column(world.beacons().positions()[row])
}

/// The middle of the two cores, at nobody's Stake.
fn field(world: &World) -> [i32; 2] {
    let ([ax, ay], [bx, by]) = (core_at(world, OURS), core_at(world, THEIRS));
    [i32::midpoint(ax, bx), i32::midpoint(ay, by)]
}

fn commander(world: &World) -> UnitId {
    world.commander_of(OURS).expect("a commander")
}

/// The squares whose middles are on the map, nearest `from` first, with how far off each
/// is, squared.
fn squares_by(world: &World, from: [i32; 2]) -> Vec<(i32, Square)> {
    let mut squares: Vec<(i32, u8)> = (0..=255)
        .map(|raw| {
            let (x, y) = world.rules().squares().middle(Square::from_raw(raw));
            ((x - from[0]).pow(2) + (y - from[1]).pow(2), raw)
        })
        .collect();
    squares.sort_unstable();
    squares
        .into_iter()
        .map(|(off, raw)| (off, Square::from_raw(raw)))
        .collect()
}

/// The least whole radius that reaches a point `off` away, squared.
fn reach(off: i32) -> i32 {
    (0..1_000)
        .find(|radius| radius * radius >= off)
        .expect("one")
}

fn patch(squares: &[Square]) -> Patch {
    squares.iter().fold(Patch::EMPTY, |patch, square| {
        patch.joined(Patch::only(*square))
    })
}

const NOW: &str = r#"{"kind": "VISIBLE_NOW"}"#;

fn within(ms: i32) -> String {
    format!(r#"{{"kind": "KNOWN_WITHIN", "known_within_ms": {ms}}}"#)
}

/// Who heard.
#[derive(Clone, Copy)]
enum Who {
    /// The commander itself, in the field.
    Commander,
    /// The seat, at whose core the word is.
    Seat,
}

/// A commander, and a noise somebody heard.
struct Asked {
    /// Where the commander stands.
    stands: [i32; 2],
    who: Who,
    patch: Patch,
    /// How many ticks ago the last shot was.
    ago: u32,
}

impl Asked {
    /// What a rule is told that asks after gunfire within `radius` of its commander, at
    /// the first decision after a save that holds the noise and nothing else heard.
    fn answers(&self, radius: i32, fresh: &str) -> bool {
        let mut runner = Runner::new(world()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
        let stand = |runner: &mut Runner| {
            let at = runner
                .world()
                .standing_point([self.stands[0], self.stands[1], 0]);
            let unit = commander(runner.world());
            assert!(runner.world_mut().place_unit_directly(unit, at), "put");
        };
        for _ in 0..100 {
            stand(&mut runner);
            runner.step().expect("the tick runs").expect("in the Push");
        }

        let mut save = Snapshot::capture(runner.world()).expect("between ticks");
        let last = save.tick - self.ago;
        let source = self.patch.squares().next().expect("a square").raw();
        let words = self.patch.words();
        let row: HeardRow = (
            7, source, 1, 1, words, 1, last, last, last, false, [0; 4], false,
        );
        save.ears.next = 100;
        let world = runner.world();
        let seat = u32::from(OURS.raw());
        let unit = commander(world);
        let (file, at, key) = match self.who {
            Who::Seat => (&mut save.ears.seats, seat, seat),
            Who::Commander => {
                let at = world.units().row_of(unit).expect("alive").index();
                let at = u32::try_from(at).expect("a row");
                (&mut save.ears.units, at, unit.raw())
            }
        };
        file.retain(|(held, _, _)| *held != at);
        file.push((at, key, vec![row]));
        file.sort_unstable_by_key(|(held, _, _)| *held);
        runner
            .restore(&save)
            .unwrap_or_else(|error| panic!("the save restores: {error}"));
        runner.clear_events();

        let sealed = runner.world_mut().seal_playbook(OURS, plan(radius, fresh));
        assert!(sealed, "sealed");
        for _ in 0..10 {
            stand(&mut runner);
            runner.step().expect("the tick runs").expect("in the Push");
            for event in runner.events() {
                match event.kind {
                    EventKind::StepSkipped => return true,
                    EventKind::StepStarted => return false,
                    _ => {}
                }
            }
            runner.clear_events();
        }
        panic!("no decision in ten ticks");
    }
}

/// A route of one step, left out where gunfire was near.
fn plan(radius: i32, fresh: &str) -> Plan {
    let text = format!(
        r#"{{
  "schema_version": {{"major": 1, "minor": 0}},
  "meta": {{"title": "Gunfire near", "author_kind": "HUMAN"}},
  "kind": "PLAYBOOK",
  "declarative": {{"route": [{{"label": "asks", "hold": {{"ms": 60000}}, "skip_if": {{"heard_near": {{
    "near": {{"my_commander": {{}}}}, "radius_voxels": {radius}, "freshness": {fresh}, "sound": "GUNFIRE"}}}}}}], "handlers": []}},
  "fallback": {{"hold": {{"at": {{"safest": {{}}}}}}}}
}}"#
    );
    let playbook: Playbook = json::decode(&text).unwrap_or_else(|error| panic!("{error:?}"));
    Plan::compile(&playbook, &rules()).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn gunfire_surely_near_sets_it_off() {
    let stands = field(&world());
    let (off, square) = squares_by(&world(), stands)[12];
    let asked = Asked {
        stands,
        who: Who::Commander,
        patch: Patch::only(square),
        ago: 0,
    };
    // The middle of the square is what the radius must reach, to the voxel. The
    // commander stands at the middle of its column, as a square's does not, so the
    // last voxel is left to either side.
    assert!(asked.answers(reach(off) + 1, NOW));
    assert!(!asked.answers(reach(off) - 2, NOW));
}

#[test]
fn a_broad_patch_overhead_does_not() {
    let stands = field(&world());
    let squares = squares_by(&world(), stands);
    let around: Vec<Square> = squares[..9].iter().map(|(_, square)| *square).collect();
    let (far_off, far) = squares[40];
    let radius = reach(squares[8].0) + 1;
    assert!(radius < reach(far_off) - 2, "the last square is outside");
    let asked = |patch| Asked {
        stands,
        who: Who::Commander,
        patch,
        ago: 0,
    };
    // Every square it may have come from is near.
    assert!(asked(patch(&around)).answers(radius, NOW));
    // It is as likely overhead as before, and may have come from one square farther.
    let broad = asked(patch(&around).joined(Patch::only(far)));
    assert!(!broad.answers(radius, NOW));
    assert!(broad.answers(reach(far_off) + 1, NOW));
}

#[test]
fn it_does_not_know_what_a_far_stake_heard() {
    let core = core_at(&world(), OURS);
    let (off, square) = squares_by(&world(), core)[30];
    let radius = reach(off) + 1;
    let anywhere = 10_000;
    let asked = |stands, who| Asked {
        stands,
        who,
        patch: Patch::only(square),
        ago: 0,
    };
    // The core's word, asked for in the field and then at the core.
    let out = field(&world());
    assert!(!asked(out, Who::Seat).answers(anywhere, NOW));
    assert!(asked(core, Who::Seat).answers(radius, NOW));
    // What it heard in the field it knows itself.
    assert!(asked(out, Who::Commander).answers(anywhere, NOW));
}

#[test]
fn it_is_as_fresh_as_the_rule_asks() {
    let stands = field(&world());
    let (_, square) = squares_by(&world(), stands)[4];
    let ago = |ago| Asked {
        stands,
        who: Who::Commander,
        patch: Patch::only(square),
        ago,
    };
    // Two rounds of listening, so a lone shot never falls between two decisions: it is
    // told of up to a round after it was fired.
    assert!(ago(13).answers(100, NOW));
    assert!(!ago(21).answers(100, NOW));
    assert!(ago(60).answers(100, &within(5_000)));
    assert!(!ago(60).answers(100, &within(2_000)));
}
