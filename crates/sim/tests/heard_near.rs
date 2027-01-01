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
use pharmakos_sim::math::quantity::{Damage, Hp};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{BeaconId, Common, PRIORITY_NORMAL, SeatId, UnitId, UnitKind};
use pharmakos_sim::world::{DamageOrder, DamageTarget};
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
    /// What a rule is told that asks after gunfire within `radius` of its commander.
    fn answers(&self, radius: i32, fresh: &str) -> bool {
        self.told(&near(ME, radius, fresh)).0
    }

    /// Whether `condition` is true at the first decision after a save that holds the
    /// noise and nothing else heard, and how many ticks before it the last shot was.
    fn told(&self, condition: &str) -> (bool, u32) {
        self.told_after(condition, |_| {})
    }

    /// [`Asked::told`], with `first` done to the match as the Push begins.
    fn told_after(&self, condition: &str, first: impl Fn(&mut Runner)) -> (bool, u32) {
        self.told_of(&[], condition, first)
    }

    /// [`Asked::told_after`], where noises from `more` were heard as well as its own,
    /// each later in the list than the one before.
    fn told_of(&self, more: &[Patch], condition: &str, first: impl Fn(&mut Runner)) -> (bool, u32) {
        let mut runner = Runner::new(world()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
        first(&mut runner);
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
        let rows: Vec<HeardRow> = (7..)
            .zip(std::iter::once(&self.patch).chain(more))
            .map(|(noise, patch)| {
                let source = patch.squares().next().expect("a square").raw();
                let words = patch.words();
                (
                    noise, source, 1, 1, words, 1, last, last, last, false, [0; 4], false,
                )
            })
            .collect();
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
        file.push((at, key, rows));
        file.sort_unstable_by_key(|(held, _, _)| *held);
        runner
            .restore(&save)
            .unwrap_or_else(|error| panic!("the save restores: {error}"));
        runner.clear_events();

        let sealed = runner.world_mut().seal_playbook(OURS, plan(condition));
        assert!(sealed, "sealed");
        for _ in 0..10 {
            stand(&mut runner);
            runner.step().expect("the tick runs").expect("in the Push");
            for event in runner.events() {
                let ago = event.tick.raw() - last;
                match event.kind {
                    EventKind::StepSkipped => return (true, ago),
                    EventKind::StepStarted => return (false, ago),
                    _ => {}
                }
            }
            runner.clear_events();
        }
        panic!("no decision in ten ticks");
    }
}

const ME: &str = r#"{"my_commander": {}}"#;

/// Gunfire within `radius` of a place.
fn near(place: &str, radius: i32, fresh: &str) -> String {
    format!(
        r#"{{"heard_near": {{"near": {place}, "radius_voxels": {radius}, "freshness": {fresh}, "sound": "GUNFIRE"}}}}"#
    )
}

/// A route of one step, left out where `condition` is true.
fn plan(condition: &str) -> Plan {
    routed(&format!(
        r#"{{"label": "asks", "hold": {{"ms": 60000}}, "skip_if": {condition}}}"#
    ))
}

fn routed(steps: &str) -> Plan {
    let text = format!(
        r#"{{
  "schema_version": {{"major": 1, "minor": 0}},
  "meta": {{"title": "Gunfire near", "author_kind": "HUMAN"}},
  "kind": "PLAYBOOK",
  "declarative": {{"route": [{steps}], "handlers": []}},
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

/// The last tick of each answer: `ago` is how long before the decision the last shot was.
#[test]
fn it_is_as_fresh_as_the_rule_asks() {
    let stands = field(&world());
    let (_, square) = squares_by(&world(), stands)[4];
    let asked = |ago| Asked {
        stands,
        who: Who::Commander,
        patch: Patch::only(square),
        ago,
    };
    // The decision comes the same few ticks after every save.
    let (_, later) = asked(0).told(&near(ME, 100, NOW));
    let at = |ago: u32, fresh: &str| {
        let (answer, was) = asked(ago - later).told(&near(ME, 100, fresh));
        assert_eq!(was, ago, "the decision asked about");
        answer
    };
    // Two rounds of listening, so a lone shot never falls between two decisions: it is
    // told of up to a round after it was fired.
    assert!(at(19, NOW));
    assert!(!at(20, NOW));
    // A window's own last tick is inside it.
    assert!(at(100, &within(5_000)));
    assert!(!at(101, &within(5_000)));
    // One shorter than two rounds could miss a lone shot too, so it counts as two.
    assert!(at(19, &within(50)));
    assert!(!at(20, &within(50)));
    assert!(at(20, &within(1_000)));
    assert!(!at(21, &within(1_000)));
}

#[test]
fn a_radius_reaches_the_middle_at_its_own_length() {
    let stands = field(&world());
    let square = squares_by(&world(), stands)[4].1;
    let (x, y) = world().rules().squares().middle(square);
    let asked = Asked {
        stands,
        who: Who::Commander,
        patch: Patch::only(square),
        ago: 0,
    };
    // Three, four and five, twelve times over, wherever the map lets them lie.
    let side = |at: i32| if at > 100 { -1 } else { 1 };
    let (x, y) = (x + 36 * side(x), y + 48 * side(y));
    let place = format!(r#"{{"voxel": {{"x": {x}, "y": {y}, "z": 10}}}}"#);
    assert!(asked.told(&near(&place, 60, NOW)).0);
    assert!(!asked.told(&near(&place, 59, NOW)).0);
}

/// Every square of a patch is asked after, and not the first alone.
#[test]
fn one_square_outside_is_enough() {
    let stands = field(&world());
    let squares = squares_by(&world(), stands);
    let (off, far) = squares[40];
    let radius = reach(off) - 2;
    for (_, close) in &squares[..4] {
        let both = Asked {
            stands,
            who: Who::Commander,
            patch: patch(&[*close, far]),
            ago: 0,
        };
        assert!(!both.answers(radius, NOW), "{close:?}");
        assert!(both.answers(radius + 3, NOW), "{close:?}");
    }
}

/// A square is asked after once for every noise that may have come from it, and each
/// noise still gets its own answer.
#[test]
fn noises_from_the_same_squares_are_told_apart() {
    let stands = field(&world());
    let squares = squares_by(&world(), stands);
    let (off, far) = squares[40];
    let radius = reach(off) - 2;
    let [a, b, c] = [squares[0].1, squares[1].1, squares[2].1];
    let rough = patch(&[a, b, far]);
    let answers = |more: &[Patch]| {
        let asked = Asked {
            stands,
            who: Who::Commander,
            patch: rough,
            ago: 0,
        };
        asked.told_of(more, &near(ME, radius, NOW), |_| {}).0
    };
    // Each holds the square outside, asked after by then or not.
    assert!(!answers(&[patch(&[a, far]), patch(&[far]), rough]));
    assert!(!answers(&[patch(&[b, c, far])]));
    // One that does not is near, whether its squares were asked after before or not.
    assert!(answers(&[patch(&[b, c, far]), patch(&[a, b])]));
    assert!(answers(&[rough, patch(&[c])]));
    assert!(answers(&[patch(&[a, c])]));
}

/// Nothing is near a Stake that fell, so what asks after it is false, and `not` of that
/// is true.
#[test]
fn nothing_is_near_a_stake_that_fell() {
    let stands = field(&world());
    let square = squares_by(&world(), stands)[0].1;
    let asked = Asked {
        stands,
        who: Who::Commander,
        patch: Patch::only(square),
        ago: 0,
    };
    let second = r#"{"beacon_anchor": {"beacon_id": "b_01"}}"#;
    let anywhere = near(second, 10_000, NOW);
    let raise = |runner: &mut Runner| {
        // Too far off for the commander to stand at it.
        let at = runner
            .world()
            .standing_point([stands[0] + 40, stands[1], 0]);
        let stake = runner.world_mut().place_beacon_directly(
            OURS,
            at,
            MandateKind::Defend,
            PRIORITY_NORMAL,
        );
        stake.expect("room for a Stake")
    };
    let stood = asked.told_after(&anywhere, |runner| {
        raise(runner);
    });
    assert!(stood.0, "while it stands");
    let fell = |runner: &mut Runner| {
        let stake = raise(runner);
        runner
            .world_mut()
            .request_damage(DamageOrder {
                target: DamageTarget::Beacon(stake),
                amount: Damage::new(1_000_000).expect("a positive amount"),
                by: THEIRS,
                source: None,
            })
            .expect("the order is filed");
    };
    assert!(!asked.told_after(&anywhere, fell).0);
    let none = format!(r#"{{"not": {{"item": {anywhere}}}}}"#);
    assert!(asked.told_after(&none, fell).0);
}

/// Two guns fire at each other `off` columns from our commander, out in the field. What
/// `condition` is told three seconds on.
fn beside_a_fight(off: i32, condition: &str) -> bool {
    let mut world = World::new(&WorldConfig {
        match_seed: 0x00F1_2E00_C0DE_0001,
        seats: 3,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![600_000],
            round_limit: 1,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"));
    let stands = field(&world);
    let [x, y] = stands;
    let theirs = |world: &World, seat: u8| {
        let row = world.beacons().row_of_ordinal(SeatId::new(seat), 0);
        BeaconId::new(world.beacons().ids()[row.expect("a core")])
    };
    let free = Common {
        roe: 3,
        retreat_hp_pct: 0,
    };
    let mut fight = Vec::new();
    for (seat, kind, dx) in [(1, UnitKind::Raider, off), (2, UnitKind::Scout, off + 2)] {
        let home = theirs(&world, seat);
        world.set_common(home, free);
        let at = world.standing_point([x + dx, y, 0]);
        let unit = world
            .field_unit(SeatId::new(seat), home, kind, at)
            .expect("room for a unit");
        fight.push((unit, at));
    }
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    let steps = format!(
        r#"{{"label": "waits", "hold": {{"ms": 3000}}}},
           {{"label": "asks", "hold": {{"ms": 60000}}, "skip_if": {condition}}}"#
    );
    assert!(runner.world_mut().seal_playbook(OURS, routed(&steps)));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    let mut started = 0;
    for _ in 0..200 {
        let ours = commander(runner.world());
        let at = runner.world().standing_point([x, y, 0]);
        for (unit, at) in fight.iter().copied().chain([(ours, at)]) {
            assert!(runner.world_mut().place_unit_directly(unit, at), "put");
            let full = Hp::new(1_000);
            runner.world_mut().set_unit_hp_directly(unit, full);
        }
        runner.step().expect("the tick runs").expect("in the Push");
        for event in runner.events() {
            match event.kind {
                EventKind::StepSkipped => return true,
                EventKind::StepStarted if event.seat == Some(OURS) => started += 1,
                _ => {}
            }
        }
        if started == 2 {
            return false;
        }
        runner.clear_events();
    }
    panic!("no answer");
}

/// Gunfire is of something not in view: what the commander has a look of answers for
/// the guns there, and `enemy_units_near` is what asks after it.
#[test]
fn a_gun_in_view_is_not_heard_near() {
    let heard = near(ME, 10_000, &within(2_000));
    let seen = format!(
        r#"{{"enemy_units_near": {{"near": {{"safest": {{}}}}, "radius_voxels": 10000, "count": {{"op": "GE", "value": 1}}, "freshness": {}}}}}"#,
        within(2_000)
    );
    assert!(beside_a_fight(60, &heard), "far off, it is heard");
    assert!(!beside_a_fight(60, &seen), "and not seen");
    assert!(!beside_a_fight(6, &heard), "close by, it is in view");
    assert!(beside_a_fight(6, &seen), "and seen");
}
