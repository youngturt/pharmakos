// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Holdfast's slice 2 (S4's plan, step 3; `docs/design/holdfast.md`;
//! decisions-log item 259): the Ledger's entry at the settlement, the vouch
//! press through the playbook's own door, the first round's match setting,
//! the challenge and the skipped card.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report, an out-of-bounds index in an assertion among them: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_proto::json;
use pharmakos_sim::events::{CardSkipped, ChallengeRead, Event, EventKind};
use pharmakos_sim::holdfast::{FirstRound, Grade, Press};
use pharmakos_sim::interpreter::{Plan, StepFailed, StepFailure};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::rote::{Act, Card, Reading};
use pharmakos_sim::runner::{MatchSettings, Runner};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::{RulesTable, World, WorldConfig};
use std::path::PathBuf;

/// The Sentry tests' seed (`tests/sentry.rs`).
const SEED: u64 = 0x00F1_2E00_C0DE_0001;

/// A beacon's rules of engagement that holds its fire, as `tests/sentry.rs`
/// writes it: a Sentry homed to it fires all the same.
const HOLD_FIRE: u8 = 1;

const SEAT: SeatId = SeatId::new(0);

fn rules() -> RulesTable {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    RulesTable::load(&root.join("rules").join("rules.v1.json"))
        .expect("the committed rules table loads")
}

fn world_with(first_round: Option<FirstRound>, segment_ms: i32) -> World {
    world_of(rules(), first_round, segment_ms)
}

fn world_of(rules: RulesTable, first_round: Option<FirstRound>, segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules,
        match_settings: MatchSettings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round,
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn core(world: &World, of: SeatId) -> BeaconId {
    let row = world
        .beacons()
        .row_of_ordinal(of, 0)
        .unwrap_or_else(|| panic!("seat {} has a core", of.raw()));
    BeaconId::new(u32::try_from(row).expect("a beacon row"))
}

fn playbook(route: &str) -> gp::v1::Playbook {
    let text = format!(
        concat!(
            "{{\"schema_version\":{{\"major\":1}},",
            "\"meta\":{{\"title\":\"vouch\",\"author_kind\":\"HUMAN\"}},",
            "\"declarative\":{{\"route\":[{route}]}},",
            "\"fallback\":{{\"hold\":{{\"at\":{{\"safest\":{{}}}}}}}},",
            "\"kind\":\"PLAYBOOK\"}}"
        ),
        route = route
    );
    json::decode(&text).unwrap_or_else(|error| panic!("the case decodes: {error}\n{text}"))
}

/// A visit to `b_00` pressing a vouch `times` times.
fn vouch_visit(times: usize) -> String {
    let rows = vec![r#"{"press":{"kind":"VOUCH"}}"#; times].join(",");
    format!(
        r#"{{"label":"vouch","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":[{rows}]}},"timeout_ms":120000,"on_fail":{{"action":"SKIP"}}}}"#
    )
}

fn seal(runner: &mut Runner, route: &str) {
    let plan = Plan::compile(&playbook(route), &rules()).expect("compiles");
    runner
        .seal_playbook(SEAT, plan)
        .expect("a Lull takes a seal");
    assert!(runner.begin_push().unwrap());
}

/// Step until the Push ends, keeping every event.
fn play_out(runner: &mut Runner) -> Vec<Event> {
    let mut seen = Vec::new();
    while runner.step().unwrap().is_some() {
        seen.extend_from_slice(runner.events());
        runner.clear_events();
    }
    seen.extend_from_slice(runner.events());
    runner.clear_events();
    seen
}

fn of_kind(events: &[Event], kind: EventKind) -> Vec<Event> {
    events
        .iter()
        .filter(|event| event.kind == kind)
        .copied()
        .collect()
}

fn failures(events: &[Event]) -> Vec<StepFailure> {
    of_kind(events, EventKind::StepFailed)
        .iter()
        .filter(|event| event.seat == Some(SEAT))
        .map(|event| StepFailed::decode(event.value).expect("decodes").reason)
        .collect()
}

#[test]
fn a_vouch_waits_for_the_ledgers_entry_and_then_holds() {
    let world = world_with(None, 60_000);
    let home = core(&world, SEAT);
    assert_eq!(world.grade_in_force(home), Some(Grade::Unkeyed));
    assert_eq!(
        world.is_entered(home),
        Some(false),
        "Cold start enters nothing"
    );
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));

    // Round 1: the core was driven this match and the Ledger has not met it.
    seal(&mut runner, &vouch_visit(1));
    let first = play_out(&mut runner);
    assert_eq!(
        failures(&first),
        vec![StepFailure::NotEntered],
        "a vouch before the first settlement fails: {first:?}"
    );
    assert!(of_kind(&first, EventKind::StakeVouched).is_empty());
    assert_eq!(
        runner.world().grade_in_force(home),
        Some(Grade::Unkeyed),
        "the press presses nothing"
    );
    // The settlement that closed round 1 entered every standing Stake.
    let entered = of_kind(&first, EventKind::StakeEntered);
    assert_eq!(entered.len(), 2, "each seat's core, once: {entered:?}");
    assert!(entered.iter().any(|event| event.seat == Some(SEAT)));
    assert_eq!(runner.world().is_entered(home), Some(true));
    assert_eq!(runner.world().holdfast().entered(), &[1, 1]);

    // Round 2: the vouch holds, and the second press of the same visit
    // presses nothing twice.
    assert!(runner.end_recap().unwrap(), "the recap closes");
    seal(&mut runner, &vouch_visit(2));
    let second = play_out(&mut runner);
    assert!(failures(&second).is_empty(), "both rows commit: {second:?}");
    let vouched = of_kind(&second, EventKind::StakeVouched);
    assert_eq!(vouched.len(), 1, "told once: {vouched:?}");
    assert_eq!(vouched[0].value, 1, "by a press");
    assert_eq!(vouched[0].seat, Some(SEAT));
    assert_eq!(runner.world().grade_in_force(home), Some(Grade::Vouched));
    assert!(
        of_kind(&second, EventKind::StakeEntered).is_empty(),
        "nothing new to enter at round 2's settlement"
    );
}

#[test]
fn home_vouched_starts_every_founding_stake_vouched_and_warm_start_enters_at_once() {
    let cold = world_with(Some(FirstRound::ColdStart), 60_000);
    let home = world_with(Some(FirstRound::HomeVouched), 60_000);
    let warm = world_with(Some(FirstRound::WarmStart), 60_000);
    for seat in [SeatId::new(0), SeatId::new(1)] {
        assert_eq!(cold.grade_in_force(core(&cold, seat)), Some(Grade::Unkeyed));
        assert_eq!(home.grade_in_force(core(&home, seat)), Some(Grade::Vouched));
        assert_eq!(warm.grade_in_force(core(&warm, seat)), Some(Grade::Vouched));
        assert_eq!(home.is_entered(core(&home, seat)), Some(false));
        assert_eq!(warm.is_entered(core(&warm, seat)), Some(true));
    }
    assert_eq!(home.match_state().first_round(), FirstRound::HomeVouched);
    // The setting is the match's: it is hashed, so two settings play two
    // chains from the first tick.
    assert_ne!(cold.state_hash(), home.state_hash());
    assert_ne!(home.state_hash(), warm.state_hash());
    // No setting names the default, the rules table's Cold start.
    let unset = world_with(None, 60_000);
    assert_eq!(unset.match_state().first_round(), FirstRound::ColdStart);
    assert_eq!(unset.state_hash(), cold.state_hash());

    // Under Warm start the settlement enters nothing and tells nothing.
    let mut runner = Runner::new(warm).unwrap_or_else(|error| panic!("{error}"));
    seal(&mut runner, &vouch_visit(1));
    let first = play_out(&mut runner);
    assert!(
        failures(&first).is_empty(),
        "a vouch on an entered Stake commits"
    );
    assert!(
        of_kind(&first, EventKind::StakeVouched).is_empty(),
        "the founding Stake's record already held the vouch"
    );
    assert!(of_kind(&first, EventKind::StakeEntered).is_empty());
}

#[test]
fn a_vouch_the_record_already_holds_commits_before_the_ledger_has_entered_the_stake() {
    // Home vouched: the founding Stake starts vouched and is not entered
    // until the first settlement. A vouch there in round 1 changes nothing,
    // so it commits rather than failing `not_entered`, and tells no line.
    let world = world_with(Some(FirstRound::HomeVouched), 60_000);
    assert_eq!(world.is_entered(core(&world, SEAT)), Some(false));
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    seal(&mut runner, &vouch_visit(1));
    let first = play_out(&mut runner);
    assert!(failures(&first).is_empty(), "the press commits: {first:?}");
    assert!(of_kind(&first, EventKind::StakeVouched).is_empty());
}

fn column(point: [Fx; 3]) -> [i32; 2] {
    [point[0].floor_voxels(), point[1].floor_voxels()]
}

fn ground(world: &World, from: [Fx; 3], dx: i32, dy: i32) -> [Fx; 3] {
    let [x, y] = column(from);
    world.standing_point([x + dx, y + dy, 0])
}

/// The midpoint of the two cores: far from both.
fn field(world: &World) -> [Fx; 3] {
    let at = |of: SeatId| {
        let row = world.beacons().row_of(core(world, of)).expect("a core");
        world.beacons().positions()[row.index()]
    };
    let [ax, ay] = column(at(SeatId::new(0)));
    let [bx, by] = column(at(SeatId::new(1)));
    world.standing_point([i32::midpoint(ax, bx), i32::midpoint(ay, by), 0])
}

fn beacon(world: &mut World, of: SeatId, at: [Fx; 3]) -> BeaconId {
    let id = world
        .place_beacon_directly(of, at, MandateKind::Build, PRIORITY_NORMAL)
        .unwrap_or_else(|| panic!("a beacon for seat {}", of.raw()));
    world.set_common(
        id,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 0,
        },
    );
    id
}

fn unit(world: &mut World, of: SeatId, home: BeaconId, kind: UnitKind, at: [Fx; 3]) -> UnitId {
    world
        .field_unit(of, home, kind, at)
        .unwrap_or_else(|| panic!("a {kind:?} for seat {}", of.raw()))
}

fn unit_hp(world: &World, id: UnitId) -> i32 {
    match world.units().row_of(id) {
        Ok(row) => world.units().hit_points()[row.index()].raw(),
        Err(_) => 0,
    }
}

/// `sentry.kin`: "when something moves in the arc and has not answered,
/// fire; when a contact answers, hold fire" (`holdfast.md`, section 12;
/// that order since decisions-log item 265).
const KIN: [Card; 2] = [
    Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    },
    Card {
        when: Reading::Answered,
        act: Act::HoldFire,
    },
];

/// Seat 0's Sentry in the field, facing north, homed to a beacon six columns
/// west of it, running `sentry.kin`, its Stake vouched when `vouched`: the
/// world, where the Sentry stands, its home and its id.
fn kin_sentry(vouched: bool) -> (World, [Fx; 3], BeaconId, StructureId) {
    kin_sentry_in(world_with(None, 600_000), vouched)
}

/// [`kin_sentry`] in `world`.
fn kin_sentry_in(mut world: World, vouched: bool) -> (World, [Fx; 3], BeaconId, StructureId) {
    let here = field(&world);
    let spot = ground(&world, here, -6, 0);
    let home = beacon(&mut world, SEAT, spot);
    let sentry = world
        .raise_structure(SEAT, home, StructureKind::Sentry, here)
        .expect("a Sentry");
    world
        .install_rote(
            home,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            &KIN,
        )
        .expect("the kin rote installs");
    if vouched {
        assert!(world.press_directly(home, Press::Vouch));
    }
    (world, here, home, sentry)
}

fn pushing(world: World) -> Runner {
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(runner.begin_push(), Ok(true), "the Push begins");
    runner
}

fn play(runner: &mut Runner, ticks: u32, feed: &mut Vec<Event>) {
    for _ in 0..ticks {
        let report = runner
            .step()
            .unwrap_or_else(|error| panic!("the tick runs: {error}"));
        assert!(report.is_some(), "still in the Push");
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
}

/// An enemy raider of seat 1 walking across the Sentry's arc.
fn enemy_walker(world: &mut World, here: [Fx; 3]) -> UnitId {
    let far = ground(world, here, 0, 40);
    let home = beacon(world, SeatId::new(1), far);
    let at = ground(world, here, -4, 9);
    let raider = unit(world, SeatId::new(1), home, UnitKind::Raider, at);
    let to = ground(world, here, 4, 12);
    world.send_unit_directly(raider.raw(), to);
    raider
}

#[test]
fn an_unkeyed_kin_sentry_skips_its_cards_holds_its_fire_and_says_so_once() {
    let (mut world, here, home, _) = kin_sentry(false);
    assert_eq!(world.grade_in_force(home), Some(Grade::Unkeyed));
    let raider = enemy_walker(&mut world, here);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 80, &mut feed);
    let world = runner.world();
    assert_eq!(
        unit_hp(world, raider),
        world.unit_max_hp(UnitKind::Raider).raw(),
        "both cards need Vouched: the Sentry stays quiet"
    );
    assert!(of_kind(&feed, EventKind::FiredOnCard).is_empty());
    let skipped = of_kind(&feed, EventKind::CardSkipped);
    assert_eq!(
        skipped.len(),
        1,
        "told once while the skipping lasts: {skipped:?}"
    );
    let told = CardSkipped::of_value(skipped[0].value).expect("a value the layout reads");
    assert_eq!(told.place, 1, "the first card that would have acted");
    assert_eq!(told.needs, Grade::Vouched);
    assert_eq!(told.in_force, Grade::Unkeyed);
    assert_eq!(told.contact_kind, UnitKind::Raider.id());
    assert_eq!(told.contact_seat, SeatId::new(1));
    assert_eq!(skipped[0].seat, Some(SEAT));
    assert!(
        world.holdfast().challenges().is_empty(),
        "no challenge below Vouched"
    );
}

#[test]
fn a_vouched_kin_sentry_spares_its_own_and_fires_on_the_unanswered_after_the_challenge() {
    let (mut world, here, home, _) = kin_sentry(true);
    assert_eq!(world.grade_in_force(home), Some(Grade::Vouched));
    // Its own seat's scout walks through the arc: it answers.
    let scout_at = ground(&world, here, -3, 7);
    let scout = unit(&mut world, SEAT, home, UnitKind::Scout, scout_at);
    let scout_to = ground(&world, here, 3, 10);
    world.send_unit_directly(scout.raw(), scout_to);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 60, &mut feed);
    assert_eq!(
        unit_hp(runner.world(), scout),
        runner.world().unit_max_hp(UnitKind::Scout).raw(),
        "a unit of its own seat answers and is spared"
    );
    assert!(of_kind(&feed, EventKind::FiredOnCard).is_empty());
    assert!(
        of_kind(&feed, EventKind::CardSkipped).is_empty(),
        "nothing is skipped at Vouched"
    );

    // An enemy raider: neither answered nor unanswered until its challenge
    // has run, then fired on, by card 1's reading.
    let (mut world, here, _, sentry_b) = kin_sentry(true);
    let raider = enemy_walker(&mut world, here);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let wait = rules().sentry_challenge_ticks().get();
    let mut first_challenge: Option<u32> = None;
    let mut first_fire: Option<u32> = None;
    for _ in 0..80 {
        play(&mut runner, 1, &mut feed);
        let tick = runner.world().tick().raw();
        if first_challenge.is_none()
            && runner.world().holdfast().challenges().iter().any(|row| {
                row.machine == AssetId::of_structure(sentry_b).expect("an asset").raw()
                    && row.unit == raider.raw()
            })
        {
            first_challenge = Some(tick);
        }
        if first_fire.is_none() && !of_kind(&feed, EventKind::FiredOnCard).is_empty() {
            first_fire = Some(tick);
        }
    }
    let challenged = first_challenge.expect("the raider is challenged");
    let fired = first_fire.expect("the raider is fired on");
    assert!(
        fired >= challenged + wait,
        "no shot before the challenge has run: put {challenged}, fired {fired}, wait {wait}"
    );
    let opened = of_kind(&feed, EventKind::FiredOnCard);
    assert_eq!(opened[0].value & 0xFF, 1, "card 1");
    assert_eq!((opened[0].value >> 16) & 0xFF, 1, "the raider's seat");
    assert_eq!(
        (opened[0].value >> 24) & 0xFF,
        i64::from(Reading::UnansweredInArc.id()),
        "the card's reading is told"
    );
    assert!(unit_hp(runner.world(), raider) < runner.world().unit_max_hp(UnitKind::Raider).raw());
}

#[test]
fn a_world_saved_mid_challenge_restores_to_the_same_chain() {
    let (mut world, here, _, _) = kin_sentry(true);
    let _ = enemy_walker(&mut world, here);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 12, &mut feed);
    assert!(
        !runner.world().holdfast().challenges().is_empty(),
        "a challenge is held when the world is saved"
    );
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut resumed =
        Runner::new(world_with(None, 600_000)).unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&saved).expect("the save restores");
    assert_eq!(resumed.world().holdfast(), runner.world().holdfast());
    for tick in 0..40 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a.is_some(), b.is_some());
        assert_eq!(
            runner.world().state_hash(),
            resumed.world().state_hash(),
            "tick {tick} after the restore"
        );
    }
}

#[test]
fn a_crowd_of_its_own_seats_units_does_not_blind_a_vouched_sentry() {
    // Nine of its own scouts walk across the far side of the arc, more than
    // a Sentry challenges at once; a raider walks across near it. The Sentry
    // holds the nearest contacts, so the raider is challenged all the same.
    // (`sentry.kin`'s first card then fires on the raider, scouts of its own
    // answering or not: decisions-log item 265's order.)
    // A core with the supply to carry nine more units, so the Sentry's own
    // Stake stays lit.
    let mut message = rules().message().clone();
    if let Some(power) = message.power.as_mut() {
        power.core_surplus_kw = 30;
        power.map_ceiling_kw = 400;
    }
    let rich = RulesTable::from_message(&message).expect("the edited table loads");
    let (mut world, here, _, sentry) = kin_sentry_in(world_of(rich, None, 600_000), true);
    let base = core(&world, SEAT);
    for step in 0..9 {
        let from = ground(&world, here, -6 + step, 13);
        let scout = unit(&mut world, SEAT, base, UnitKind::Scout, from);
        let to = ground(&world, here, 6 - step, 15);
        world.send_unit_directly(scout.raw(), to);
    }
    let raider = enemy_walker(&mut world, here);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let mut raider_challenged = false;
    let mut most = 0_usize;
    for _ in 0..80 {
        play(&mut runner, 1, &mut feed);
        let held: Vec<_> = runner
            .world()
            .holdfast()
            .challenges()
            .iter()
            .filter(|row| row.machine == AssetId::of_structure(sentry).expect("an asset").raw())
            .copied()
            .collect();
        most = most.max(held.len());
        raider_challenged |= held.iter().any(|row| row.unit == raider.raw());
    }
    assert!(most <= pharmakos_sim::holdfast::MAX_CHALLENGES);
    assert_eq!(
        most,
        pharmakos_sim::holdfast::MAX_CHALLENGES,
        "the crowd fills the Sentry's room"
    );
    assert!(
        raider_challenged,
        "the near raider takes a slot from a far scout"
    );
    assert!(
        of_kind(&feed, EventKind::FiredOnCard)
            .iter()
            .all(|event| (event.value >> 16) & 0xFF == 1),
        "nothing of its own seat's is fired on"
    );
}

#[test]
fn a_skip_that_goes_on_is_told_again_in_the_next_push() {
    let mut world = world_with(None, 5_000);
    let here = field(&world);
    let spot = ground(&world, here, -6, 0);
    let home = beacon(&mut world, SEAT, spot);
    world
        .raise_structure(SEAT, home, StructureKind::Sentry, here)
        .expect("a Sentry");
    world
        .install_rote(
            home,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            &KIN,
        )
        .expect("the kin rote installs");
    let far = ground(&world, here, 0, 40);
    let enemy = beacon(&mut world, SeatId::new(1), far);
    let at = ground(&world, here, -5, 9);
    let raider = unit(&mut world, SeatId::new(1), enemy, UnitKind::Raider, at);
    let to = ground(&world, here, 5, 11);
    world.send_unit_directly(raider.raw(), to);
    let mut runner = pushing(world);
    let first = play_out(&mut runner);
    assert_eq!(
        of_kind(&first, EventKind::CardSkipped).len(),
        1,
        "told once in the first Push"
    );
    assert!(runner.end_recap().unwrap(), "the recap closes");
    let back = ground(runner.world(), here, -5, 10);
    runner.world_mut().send_unit_directly(raider.raw(), back);
    assert_eq!(runner.begin_push(), Ok(true), "the next Push begins");
    assert!(
        runner.world().holdfast().skips().is_empty(),
        "no told skip carries over a Lull"
    );
    let second = play_out(&mut runner);
    assert_eq!(
        of_kind(&second, EventKind::CardSkipped).len(),
        1,
        "the skip that goes on is told in the round it goes on in"
    );
}

#[test]
fn a_restore_refuses_holdfast_values_no_run_writes() {
    let (mut world, here, home, _) = kin_sentry(true);
    let _ = enemy_walker(&mut world, here);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 12, &mut feed);
    let good = Snapshot::capture(runner.world()).expect("between ticks");
    assert!(!good.challenge_since.is_empty(), "a challenge is held");
    let restores = |snapshot: &Snapshot| {
        let mut fresh =
            Runner::new(world_with(None, 600_000)).unwrap_or_else(|error| panic!("{error}"));
        fresh.restore(snapshot).is_ok()
    };
    assert!(restores(&good), "the file as written restores");
    let mut entered_past = good.clone();
    entered_past.holdfast_entered[0] = entered_past.seat_placed[0] + 1;
    assert!(
        !restores(&entered_past),
        "a seat entered past what it drove"
    );
    let mut from_the_future = good.clone();
    from_the_future.challenge_since[0] = good.tick + 1;
    assert!(
        !restores(&from_the_future),
        "a challenge put after the file's tick"
    );
    let mut pressed_free = good.clone();
    if let Some(row) = pressed_free.beacon_free.iter().position(|free| *free != 0) {
        pressed_free.beacon_pressed[row] = 1;
        assert!(!restores(&pressed_free), "a record on a freed row");
    }
    // Only a machine that runs a rote challenges (decisions-log item 302
    // (8)): a challenge row naming the Sentry's Stake, a beacon that is no
    // core, or a structure the file does not hold is no row a run writes.
    let one_row = |machine: u32| {
        let mut file = good.clone();
        file.challenge_machine.truncate(1);
        file.challenge_unit.truncate(1);
        file.challenge_since.truncate(1);
        file.challenge_machine[0] = machine;
        file
    };
    assert!(
        restores(&one_row(good.challenge_machine[0])),
        "one of the file's own rows restores"
    );
    let stake = AssetId::of_beacon(home).expect("an id").raw();
    assert!(!restores(&one_row(stake)), "a Stake that is no core");
    let missing = AssetId::of_structure(StructureId::new(4_000))
        .expect("an id")
        .raw();
    assert!(
        !restores(&one_row(missing)),
        "a structure the file does not hold"
    );
}

/// A mortar's rote that only marks (S4's slice 3 on a gun of M3).
const MORTAR_MARKS: [Card; 1] = [Card {
    when: Reading::MotionInReach,
    act: Act::Mark,
}];

/// The blast rules govern where a shell lands, and a mark is no shot
/// (decisions-log item 302 (4)): a mortar's mark card marks a raider whose
/// blast would hold the mortar's own Keybearer, walking at its side, where a
/// fire card would pass it over.
#[test]
fn a_mortars_mark_card_marks_a_contact_its_blast_rules_would_pass_over() {
    let mut world = world_with(None, 600_000);
    let here = field(&world);
    let spot_a = ground(&world, here, -6, -6);
    let home_a = beacon(&mut world, SEAT, spot_a);
    let mortar = world
        .raise_structure(SEAT, home_a, StructureKind::Mortar, here)
        .expect("a mortar");
    let spot_b = ground(&world, here, 16, -6);
    let home_b = beacon(&mut world, SEAT, spot_b);
    world
        .install_rote(
            home_a,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Mortar),
            &MORTAR_MARKS,
        )
        .expect("the marking rote installs");
    for home in [home_a, home_b] {
        assert!(world.press_directly(home, Press::Vouch));
        assert!(world.press_directly(home, Press::Commission));
    }
    assert!(world.lay_cable_directly(SEAT, home_a, home_b));
    let raider = enemy_walker(&mut world, here);
    let keybearer = world.commander_of(SEAT).expect("seat 0's Keybearer");
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    for _ in 0..120 {
        // The Keybearer walks at the raider's side, inside any blast on it.
        let world = runner.world_mut();
        let row = world.units().row_of(raider).expect("the raider walks");
        let at = world.units().positions()[row.index()];
        assert!(world.place_unit_directly(keybearer, at));
        play(&mut runner, 1, &mut feed);
    }
    assert_eq!(
        runner.world().grade_in_force(home_a),
        Some(Grade::Commissioned),
        "the mortar's Stake is joined"
    );
    let posted = of_kind(&feed, EventKind::MarkPosted);
    assert_eq!(posted.len(), 1, "the raider is marked: {posted:?}");
    assert_eq!(posted[0].subject, AssetId::of_structure(mortar).ok());
}

/// Seat 0's vouched Sentry as [`kin_sentry_in`] stands it, running `rote`,
/// with one of its own raiders walked a little way into its arc to stand
/// there, and an enemy raider walking into it from outside its reach, so
/// its own has answered before the raider is read: the world and the ids.
fn own_and_enemy(rote: &[Card]) -> (World, StructureId, UnitId, UnitId) {
    let mut world = world_with(None, 600_000);
    let here = field(&world);
    let spot = ground(&world, here, -6, 0);
    let home = beacon(&mut world, SEAT, spot);
    let sentry = world
        .raise_structure(SEAT, home, StructureKind::Sentry, here)
        .expect("a Sentry");
    world
        .install_rote(
            home,
            pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
            rote,
        )
        .expect("the rote installs");
    assert!(world.press_directly(home, Press::Vouch));
    let own_at = ground(&world, here, -2, 5);
    let own = unit(&mut world, SEAT, home, UnitKind::Raider, own_at);
    let own_to = ground(&world, here, 0, 6);
    world.send_unit_directly(own.raw(), own_to);
    let far = ground(&world, here, 0, 40);
    let enemy_home = beacon(&mut world, SeatId::new(1), far);
    let raider_at = ground(&world, here, -8, 6);
    let raider = unit(
        &mut world,
        SeatId::new(1),
        enemy_home,
        UnitKind::Raider,
        raider_at,
    );
    let raider_to = ground(&world, here, 6, 12);
    world.send_unit_directly(raider.raw(), raider_to);
    (world, sentry, own, raider)
}

/// Decisions-log item 264: a challenge is told read once, on the tick it has
/// run the rules table's time, whether its contact answered or not.
#[test]
fn a_challenge_is_told_read_once_on_the_tick_it_has_run_its_time() {
    let (world, sentry, own, raider) = own_and_enemy(&KIN);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    let wait = rules().sentry_challenge_ticks().get();
    let mut put: Vec<(u32, u32)> = Vec::new();
    for _ in 0..160 {
        play(&mut runner, 1, &mut feed);
        let tick = runner.world().tick().raw();
        for row in runner.world().holdfast().challenges() {
            if row.machine == AssetId::of_structure(sentry).expect("an asset").raw()
                && !put.iter().any(|(unit, _)| *unit == row.unit)
            {
                assert_eq!(
                    row.since, tick,
                    "a challenge is put on the tick it is first held"
                );
                put.push((row.unit, tick));
            }
        }
    }
    let reads = of_kind(&feed, EventKind::ChallengeRead);
    assert_eq!(reads.len(), 2, "one read a challenge: {reads:?}");
    for (unit, answered, kind, seat) in [
        (own, true, UnitKind::Raider, SEAT),
        (raider, false, UnitKind::Raider, SeatId::new(1)),
    ] {
        let since = put
            .iter()
            .find(|(held, _)| *held == unit.raw())
            .map(|(_, since)| *since)
            .expect("the contact was challenged");
        let wanted = ChallengeRead {
            answered,
            contact: pharmakos_sim::events::ContactKind::Unit(kind),
            contact_seat: seat,
            machine: pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
        };
        let told: Vec<&Event> = reads
            .iter()
            .filter(|event| ChallengeRead::of_value(event.value) == Some(wanted))
            .collect();
        assert_eq!(told.len(), 1, "{kind:?}'s challenge is told read once");
        assert_eq!(
            told[0].tick.raw(),
            since + wait,
            "on the tick it has run its time"
        );
        assert_eq!(told[0].seat, Some(SEAT), "the Sentry's seat's line");
        assert_eq!(
            told[0].subject.map(AssetId::raw),
            AssetId::of_structure(sentry).ok().map(AssetId::raw),
            "about the Sentry"
        );
    }
}

/// The dominant rote, looked for before slice 2 closes (S4's plan, section
/// 7; `holdfast.md`, section 19, weak point 3; decisions-log item 264). A
/// rote that reads its answered card first stays quiet on an enemy walking
/// across the arc while one of its own stands answered there, as
/// `sentry.kin` did until item 265 put its unanswered card first; that
/// order, as shipped now, or the unanswered card alone, fires on the enemy
/// then and spares its own. Each is read only on the ticks the Sentry's own
/// raider's challenge stands read.
#[test]
fn a_rote_reading_its_answered_card_first_stays_quiet_and_kin_now_fires() {
    let answer_first = [
        Card {
            when: Reading::Answered,
            act: Act::HoldFire,
        },
        Card {
            when: Reading::UnansweredInArc,
            act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
        },
    ];
    let alone = [Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    }];
    let wait = rules().sentry_challenge_ticks().get();
    for (rote, fires) in [
        (&answer_first[..], false),
        (&KIN[..], true),
        (&alone[..], true),
    ] {
        let (world, sentry, own, raider) = own_and_enemy(rote);
        let mut runner = pushing(world);
        let mut answered_ticks = 0_u32;
        let mut fired_while_answered = false;
        let mut enemy_read_while_answered = false;
        for _ in 0..160 {
            let mut feed = Vec::new();
            play(&mut runner, 1, &mut feed);
            let tick = runner.world().tick().raw();
            let answered = runner.world().holdfast().challenges().iter().any(|row| {
                row.machine == AssetId::of_structure(sentry).expect("an asset").raw()
                    && row.unit == own.raw()
                    && row.since + wait <= tick
            });
            if answered {
                answered_ticks += 1;
                fired_while_answered |= feed.iter().any(|event| {
                    event.kind == EventKind::FiredOnCard && (event.value >> 16) & 0xFF == 1
                });
                enemy_read_while_answered |= feed.iter().any(|event| {
                    event.kind == EventKind::ChallengeRead
                        && ChallengeRead::of_value(event.value).is_some_and(|read| !read.answered)
                });
            }
        }
        assert!(
            answered_ticks > 0,
            "{rote:?}: its own raider stands answered a while"
        );
        assert!(
            enemy_read_while_answered,
            "{rote:?}: the enemy's challenge is read while its own stands answered"
        );
        assert_eq!(
            fired_while_answered, fires,
            "{rote:?}: fires on the enemy while its own stands answered: {fires}"
        );
        let world = runner.world();
        // A sanity check, not the finding: none of the three can fire on its
        // own, whose contacts answer.
        assert_eq!(
            unit_hp(world, own),
            world.unit_max_hp(UnitKind::Raider).raw(),
            "{rote:?}: its own raider is spared"
        );
        if fires {
            assert!(unit_hp(world, raider) < world.unit_max_hp(UnitKind::Raider).raw());
        }
    }
}

/// `sentry.mark` (S4's slice 3; decisions-log item 267): a mark card and a
/// fire card read the same contact, a marked one, and the hold.
const MARK: [Card; 4] = [
    Card {
        when: Reading::UnansweredInArc,
        act: Act::Mark,
    },
    Card {
        when: Reading::UnansweredInArc,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    },
    Card {
        when: Reading::MarkedInRange,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    },
    Card {
        when: Reading::Answered,
        act: Act::HoldFire,
    },
];

/// Two Sentries of seat 0 running [`MARK`], each at its own Stake, both
/// vouched and commissioned: `a` faces north across the raider's walk, and
/// `b` stands east of it, facing north, so the raider walks outside `b`'s
/// arc but inside its reach. When `cabled`, a whole cable joins the two
/// Stakes. Answers the runner, the raider and the two Sentries.
fn marking_pair(cabled: bool) -> (Runner, UnitId, StructureId, StructureId) {
    let mut world = world_with(None, 600_000);
    let here = field(&world);
    // The run between the two Stakes passes south of both Sentries: a
    // footing holds no cable.
    let spot_a = ground(&world, here, -6, -6);
    let home_a = beacon(&mut world, SEAT, spot_a);
    let a = world
        .raise_structure(SEAT, home_a, StructureKind::Sentry, here)
        .expect("Sentry a");
    let b_at = ground(&world, here, 10, 6);
    let spot_b = ground(&world, here, 16, -6);
    let home_b = beacon(&mut world, SEAT, spot_b);
    let b = world
        .raise_structure(SEAT, home_b, StructureKind::Sentry, b_at)
        .expect("Sentry b");
    for home in [home_a, home_b] {
        world
            .install_rote(
                home,
                pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
                &MARK,
            )
            .expect("the marking rote installs");
        assert!(world.press_directly(home, Press::Vouch));
        assert!(world.press_directly(home, Press::Commission));
    }
    if cabled {
        assert!(world.lay_cable_directly(SEAT, home_a, home_b));
    }
    let raider = enemy_walker(&mut world, here);
    let mut runner = pushing(world);
    let mut feed = Vec::new();
    play(&mut runner, 2, &mut feed);
    let joined = if cabled {
        Some(Grade::Commissioned)
    } else {
        Some(Grade::Vouched)
    };
    assert_eq!(runner.world().grade_in_force(home_a), joined, "a's Stake");
    assert_eq!(runner.world().grade_in_force(home_b), joined, "b's Stake");
    (runner, raider, a, b)
}

#[test]
fn a_marked_raider_is_fired_on_outside_the_arc_by_a_sentry_on_the_network() {
    let (mut runner, raider, a, b) = marking_pair(true);
    let mut feed = Vec::new();
    play(&mut runner, 120, &mut feed);
    let world = runner.world();
    let posted = of_kind(&feed, EventKind::MarkPosted);
    assert_eq!(posted.len(), 1, "the raider is marked once: {posted:?}");
    assert_eq!(posted[0].subject, AssetId::of_structure(a).ok());
    let from_b: Vec<Event> = of_kind(&feed, EventKind::FiredOnCard)
        .into_iter()
        .filter(|event| event.subject == AssetId::of_structure(b).ok())
        .collect();
    assert!(!from_b.is_empty(), "b fires outside its arc: {feed:?}");
    assert_eq!(from_b[0].value & 0xFF, 3, "card 3");
    assert_eq!(
        (from_b[0].value >> 24) & 0xFF,
        i64::from(Reading::MarkedInRange.id()),
        "the card's reading is told"
    );
    let first_mark = posted[0].tick;
    assert!(
        from_b[0].tick > first_mark,
        "a mark is read only from a later beat"
    );
    assert!(unit_hp(world, raider) < world.unit_max_hp(UnitKind::Raider).raw());
}

#[test]
fn with_no_cable_a_mark_reaches_no_other_stake() {
    let (mut runner, _, _, b) = marking_pair(false);
    let mut feed = Vec::new();
    play(&mut runner, 120, &mut feed);
    assert!(
        of_kind(&feed, EventKind::MarkPosted).is_empty(),
        "a Stake set apart works as Vouched: its mark card is skipped"
    );
    assert!(
        of_kind(&feed, EventKind::FiredOnCard)
            .iter()
            .all(|event| event.subject != AssetId::of_structure(b).ok()),
        "b never fires outside its arc"
    );
}

#[test]
fn a_world_saved_with_marks_restores_to_the_same_chain() {
    let (mut runner, _, _, _) = marking_pair(true);
    let mut feed = Vec::new();
    play(&mut runner, 40, &mut feed);
    assert!(
        !runner.world().marks().is_empty(),
        "a mark is held when saved"
    );
    let bytes = Snapshot::capture(runner.world())
        .expect("between ticks")
        .to_bytes()
        .expect("the save encodes");
    let saved = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut resumed =
        Runner::new(world_with(None, 600_000)).unwrap_or_else(|error| panic!("{error}"));
    resumed.restore(&saved).expect("the save restores");
    assert_eq!(resumed.world().marks(), runner.world().marks());
    for tick in 0..40 {
        let a = runner.step().expect("the tick runs");
        let b = resumed.step().expect("the tick runs");
        assert_eq!(a, b, "tick {tick} after the restore");
    }
}

// --- Unconfirmed contacts (M6's `tamp1m`; `study.md`, section 3.7). -----------

/// The Stake a structure is homed to.
fn home_of(world: &World, id: StructureId) -> BeaconId {
    let row = world.structures().row_of(id).expect("a structure").index();
    world.structures().homes()[row]
}

/// The match as it stands, with `stake` put in doubt or out of it: the column
/// a mark against a Stake writes, set in a save. Nothing else changes.
fn with_doubt(runner: &Runner, stake: BeaconId, doubt: bool) -> Runner {
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let row = runner
        .world()
        .beacons()
        .row_of(stake)
        .expect("a beacon")
        .index();
    save.beacon_in_doubt[row] = u8::from(doubt);
    resumed(&save).unwrap_or_else(|error| panic!("{error}"))
}

/// The match `save` holds, resumed, or why it is refused.
fn resumed(save: &Snapshot) -> Result<Runner, String> {
    let mut runner =
        Runner::new(world_with(None, 600_000)).unwrap_or_else(|error| panic!("{error}"));
    runner.restore(save).map_err(|error| error.to_string())?;
    runner.clear_events();
    Ok(runner)
}

fn fired_by(feed: &[Event], gun: StructureId) -> Vec<Event> {
    of_kind(feed, EventKind::FiredOnCard)
        .into_iter()
        .filter(|event| event.subject == AssetId::of_structure(gun).ok())
        .collect()
}

/// The marking pair, its first Stake in doubt before anything is marked.
fn doubtful_pair() -> (Runner, UnitId, StructureId, StructureId) {
    let (runner, raider, a, b) = marking_pair(true);
    assert!(runner.world().marks().is_empty(), "nothing is marked yet");
    let home = home_of(runner.world(), a);
    (with_doubt(&runner, home, true), raider, a, b)
}

#[test]
fn no_gun_fires_on_a_contact_only_a_stake_in_doubt_marked() {
    let (mut runner, _, a, b) = doubtful_pair();
    let mut feed = Vec::new();
    play(&mut runner, 120, &mut feed);
    let posted = of_kind(&feed, EventKind::MarkPosted);
    assert_eq!(posted.len(), 1, "a Stake in doubt still marks: {posted:?}");
    assert_eq!(posted[0].subject, AssetId::of_structure(a).ok());
    assert!(
        fired_by(&feed, b).is_empty(),
        "its mark commands no gun on the network: {feed:?}"
    );
    let own = fired_by(&feed, a);
    assert!(
        !own.is_empty(),
        "it still fires on its own sensor's contact"
    );
    assert!(
        own.iter()
            .all(|event| (event.value >> 24) & 0xFF != i64::from(Reading::MarkedInRange.id())),
        "and never on its own mark: {own:?}"
    );
    let home = home_of(runner.world(), a);
    assert_eq!(
        runner.world().grade_in_force(home),
        Some(Grade::Commissioned),
        "doubt takes no grade"
    );
}

#[test]
fn a_mark_counts_again_at_once_when_the_doubt_ends() {
    let (mut runner, _, a, b) = doubtful_pair();
    let mut feed = Vec::new();
    play(&mut runner, 40, &mut feed);
    assert!(!runner.world().marks().is_empty());
    assert!(fired_by(&feed, b).is_empty());
    let home = home_of(runner.world(), a);
    let mut cleared = with_doubt(&runner, home, false);
    feed.clear();
    play(&mut cleared, 2, &mut feed);
    let first = fired_by(&feed, b);
    assert_eq!(first.len(), 1, "the mark it already held counts: {feed:?}");
    assert_eq!(
        (first[0].value >> 24) & 0xFF,
        i64::from(Reading::MarkedInRange.id())
    );
    // And the other way: a doubt rests the gun on the marks its Stake posted
    // before it. The line is told when a gun opens fire, so a gun that had
    // fired on through the doubt would tell none after it.
    let mut doubted = with_doubt(&cleared, home, true);
    feed.clear();
    play(&mut doubted, 4, &mut feed);
    assert!(fired_by(&feed, b).is_empty(), "{feed:?}");
    let mut cleared = with_doubt(&doubted, home, false);
    play(&mut cleared, 30, &mut feed);
    assert_eq!(fired_by(&feed, b).len(), 1, "it opens fire anew: {feed:?}");
}

#[test]
fn a_mark_by_a_stake_not_in_doubt_confirms_the_contact() {
    let (mut runner, raider, _, b) = doubtful_pair();
    let mut feed = Vec::new();
    play(&mut runner, 40, &mut feed);
    assert!(fired_by(&feed, b).is_empty());
    // The second Stake marks the same contact itself, a beat before now.
    let mut save = Snapshot::capture(runner.world()).expect("between ticks");
    let beat = save.mark_posted[0];
    save.mark_seat.push(SEAT.raw());
    save.mark_contact.push(raider.raw());
    save.mark_contact_seat.push(save.mark_contact_seat[0]);
    save.mark_contact_kind.push(save.mark_contact_kind[0]);
    save.mark_poster.push(home_of(runner.world(), b).raw());
    save.mark_marker
        .push(AssetId::of_structure(b).expect("an asset").raw());
    save.mark_at.push(save.mark_at[0]);
    save.mark_posted.push(beat);
    save.mark_seen.push(save.mark_seen[0]);
    let mut runner = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
    feed.clear();
    play(&mut runner, 2, &mut feed);
    assert_eq!(fired_by(&feed, b).len(), 1, "it counts again: {feed:?}");
    assert!(
        runner.world().beacons().in_doubt().contains(&true),
        "the first Stake is in doubt still"
    );
}

/// The seat's room of marks, filled by the second Stake with contacts that
/// never move: the first Sentry's mark of the raider is held once that Stake
/// is in doubt, in place of its oldest, and refused while it is not.
#[test]
fn a_trusted_mark_is_held_though_a_stake_in_doubt_filled_the_room() {
    for doubt in [true, false] {
        let (runner, raider, a, b) = marking_pair(true);
        let (trusted, other) = (home_of(runner.world(), a), home_of(runner.world(), b));
        let save = Snapshot::capture(runner.world()).expect("between ticks");
        let mut runner = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
        let world = runner.world_mut();
        let here = field(world);
        // A Stake of their own, so what they draw darkens no Stake the
        // raider is homed to.
        let far = ground(world, here, 14, 40);
        let theirs = beacon(world, SeatId::new(1), far);
        let contacts: Vec<u32> = (0..4)
            .flat_map(|north| (0..4).map(move |east| (14 + east, -14 - north)))
            .map(|(dx, dy)| {
                let spot = ground(world, here, dx, dy);
                world
                    .field_unit(SeatId::new(1), theirs, UnitKind::Scout, spot)
                    .expect("a unit that stands")
                    .raw()
            })
            .collect();
        assert_eq!(
            u32::try_from(contacts.len()),
            Ok(pharmakos_sim::marks::MARKS_PER_SEAT),
            "as many contacts as a seat holds marks"
        );
        if doubt {
            assert!(world.doubt_directly(other));
        }
        let mut feed = Vec::new();
        for _ in 0..120 {
            let held = runner.world().marks().rows().to_vec();
            if held.iter().any(|row| row.poster == trusted) {
                break;
            }
            for contact in &contacts {
                assert!(runner.world_mut().post_mark_directly(SEAT, *contact, other));
            }
            play(&mut runner, 1, &mut feed);
        }
        let held = runner.world().marks().rows();
        assert_eq!(held.len(), contacts.len(), "the room is full");
        assert_eq!(
            held.iter()
                .any(|row| row.poster == trusted && row.contact == raider.raw()),
            doubt,
            "in doubt: {doubt}: {feed:?}"
        );
        assert_eq!(
            held.iter().any(|row| row.contact == contacts[0]),
            !doubt,
            "the oldest gives its room"
        );
        assert!(
            runner.world().marks().refused() > 0,
            "the room was asked for"
        );
    }
}

/// A Stake's gun does not fire on its own mark while the Stake is in doubt:
/// read by the raider's hit points, since a gun tells a fire line only as it
/// opens fire, and from a rote whose only fire card reads the marks.
#[test]
fn a_stake_in_doubt_never_fires_on_its_own_mark() {
    let sentry = pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry);
    for (doubt, unharmed) in [(true, true), (false, false)] {
        let (runner, raider, a, b) = marking_pair(true);
        let home = home_of(runner.world(), a);
        let mut world = runner.world().clone();
        world
            .install_rote(home, sentry, &[MARK[0], MARK[2]])
            .expect("the rote installs");
        // The other Stake's Sentry rests, so every hit is the first one's.
        world
            .install_rote(home_of(&world, b), sentry, &[MARK[3]])
            .expect("the rote installs");
        let save = Snapshot::capture(&world).expect("between ticks");
        let only_marks = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
        let mut runner = with_doubt(&only_marks, home, doubt);
        let mut feed = Vec::new();
        play(&mut runner, 60, &mut feed);
        assert_eq!(of_kind(&feed, EventKind::MarkPosted).len(), 1, "{feed:?}");
        let full = runner.world().unit_max_hp(UnitKind::Raider).raw();
        let held = runner.world().units().row_of(raider).is_ok()
            && unit_hp(runner.world(), raider) == full;
        assert_eq!(held, unharmed, "in doubt: {doubt}");
    }
}

/// A hold on an unconfirmed contact, above a card that fires on anything
/// moving in the arc.
const WARY: [Card; 2] = [
    Card {
        when: Reading::UnconfirmedInRange,
        act: Act::HoldFire,
    },
    Card {
        when: Reading::MotionInArc,
        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
    },
];

#[test]
fn a_hold_on_an_unconfirmed_contact_holds_only_while_it_is_one() {
    // The first Sentry's own Stake marks the raider and the same Sentry reads
    // the hold; the second, whose arc the raider never enters, reads its arc
    // alone, so every hit is the first one's.
    let rote = [MARK[0], WARY[0], WARY[1]];
    let sentry = pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry);
    for (doubt, holds) in [(true, true), (false, false)] {
        let (runner, raider, a, b) = marking_pair(true);
        let home = home_of(runner.world(), a);
        let mut world = runner.world().clone();
        let other = home_of(&world, b);
        for (stake, cards) in [(home, &rote[..]), (other, &WARY[1..])] {
            world
                .install_rote(stake, sentry, cards)
                .expect("the rote installs");
        }
        let save = Snapshot::capture(&world).expect("between ticks");
        let wary = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
        let mut runner = with_doubt(&wary, home, doubt);
        let mut feed = Vec::new();
        while runner.world().marks().is_empty() {
            play(&mut runner, 1, &mut feed);
        }
        // The mark is read from the next beat, and a direct shot lands on the
        // beat it is fired.
        play(&mut runner, 1, &mut feed);
        let marked = unit_hp(runner.world(), raider);
        play(&mut runner, 60, &mut feed);
        let alive = runner.world().units().row_of(raider).is_ok();
        let unharmed = alive && unit_hp(runner.world(), raider) == marked;
        assert_eq!(unharmed, holds, "in doubt: {doubt}: {feed:?}");
        assert!(
            fired_by(&feed, b).is_empty(),
            "the second Sentry never fires: {feed:?}"
        );
    }
}

#[test]
fn a_card_that_misuses_a_mark_or_acts_on_a_structure_is_never_stored() {
    use pharmakos_sim::rote::RoteRefusal::{ActsOnAStructure, MisusesAMark};
    let (runner, _, a, _) = marking_pair(true);
    let home = home_of(runner.world(), a);
    let machine = pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry);
    let raw = Act::Fire(pharmakos_sim::rote::Shot::RAW);
    for (when, act, refusal) in [
        (Reading::UnconfirmedInRange, raw, MisusesAMark),
        (Reading::UnconfirmedInRange, Act::Mark, MisusesAMark),
        (Reading::MarkedInRange, Act::Mark, MisusesAMark),
        (Reading::StructureInSight, raw, ActsOnAStructure),
        (Reading::StructureInSight, Act::HoldFire, ActsOnAStructure),
    ] {
        let card = Card { when, act };
        let mut world = runner.world().clone();
        assert_eq!(world.install_rote(home, machine, &[card]), Err(refusal));
        assert_eq!(
            world.state_hash(),
            runner.world().state_hash(),
            "a refused install writes nothing"
        );
        // A save that holds one is refused too.
        let mut save = Snapshot::capture(runner.world()).expect("between ticks");
        save.rote_reading[0] = when.id();
        save.rote_act[0] = act.id();
        assert!(resumed(&save).is_err(), "{when:?} {act:?}");
        let allowed = match refusal {
            ActsOnAStructure => Act::Mark,
            _ => Act::HoldFire,
        };
        save.rote_act[0] = allowed.id();
        assert!(resumed(&save).is_ok());
    }
}
