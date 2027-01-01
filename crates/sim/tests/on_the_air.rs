// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! M8's `voice1`: which Stakes are on the air, what each set knows of its page, and how
//! old each machine's word of home is (`docs/design/sensing.md`, section 3.7).
//!
//! No player reaches any of it yet, so a key is pressed and a beat is used through
//! `World::put_on_the_air` and `World::use_the_beat`, on a match that is played.
//!
//! `tests/allocations.rs`' `sets_and_keys_allocate_nothing` holds that a tick of it
//! allocates nothing.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

use pharmakos_proto::gp;
use pharmakos_sim::holdfast::{FirstRound, Press};
use pharmakos_sim::interpreter::Plan;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::on_the_air::{KeyRefused, Mute, OnTheAirFile, Page, PageCopy, Set};
use pharmakos_sim::picture::{HOLDER_SEAT, NO_HOLDER};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind};
use pharmakos_sim::voice::{BEAT_TICKS, PageLength};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, World, WorldConfig};
use pharmakos_sim::{Enc, MatchSettings, RulesTable, default_rules_path};
use std::path::PathBuf;

const SEED: u64 = 0x00F1_2E00_0B0E_0001;
const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);

/// Past a decision tick: a unit put at a Stake is counted there by then.
const ARRIVES: u32 = 6;
/// Ticks enough for a thing struck down to fall and its row to be free.
const SETTLES: u32 = 4;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn world_of(segment_ms: i32) -> World {
    seated(2, segment_ms)
}

fn seated(seats: u32, segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round: Some(FirstRound::WarmStart),
        },
    })
    .unwrap_or_else(|error| panic!("generating the world: {error}"))
}

fn at_stake(world: &World, stake: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(stake).expect("a Stake").index();
    world.beacons().positions()[row]
}

fn column(world: &World, stake: BeaconId) -> [i32; 2] {
    let [x, y, _] = at_stake(world, stake);
    [x.floor_voxels(), y.floor_voxels()]
}

/// A match in its Push, with one seat's things in it.
struct Match {
    runner: Runner,
    seat: SeatId,
}

impl Match {
    fn new() -> Match {
        Match::of(OURS, 600_000)
    }

    fn of(seat: SeatId, segment_ms: i32) -> Match {
        let mut runner =
            Runner::new(world_of(segment_ms)).unwrap_or_else(|error| panic!("{error}"));
        runner.begin_push().expect("the Push begins");
        Match { runner, seat }
    }

    fn world(&self) -> &World {
        self.runner.world()
    }

    fn world_mut(&mut self) -> &mut World {
        self.runner.world_mut()
    }

    fn now(&self) -> u32 {
        self.world().tick().raw()
    }

    fn play(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.runner
                .step()
                .unwrap_or_else(|error| panic!("the tick runs: {error}"))
                .expect("still in the Push");
            self.runner.clear_events();
        }
    }

    /// [`Match::play`], each unit of `held` put back at its column before every tick.
    fn hold(&mut self, held: &[(UnitId, [i32; 2])], ticks: u32) {
        for _ in 0..ticks {
            for (unit, [x, y]) in held {
                let at = self.world().standing_point([*x, *y, 0]);
                assert!(self.world_mut().place_unit_directly(*unit, at), "put");
            }
            self.play(1);
        }
    }

    fn core(&self) -> BeaconId {
        let row = self.world().beacons().row_of_ordinal(self.seat, 0);
        BeaconId::new(self.world().beacons().ids()[row.expect("a core")])
    }

    /// A column `away` of 0 to 2 steps from the middle of the map, far from both cores
    /// and from the others.
    fn field(&self, away: i32) -> [i32; 2] {
        let row = |of| self.world().beacons().row_of_ordinal(of, 0).expect("core");
        let [ours, theirs] = [OURS, THEIRS]
            .map(|of| BeaconId::new(self.world().beacons().ids()[row(of)]))
            .map(|core| column(self.world(), core));
        [
            i32::midpoint(ours[0], theirs[0]) + 40 * away,
            i32::midpoint(ours[1], theirs[1]),
        ]
    }

    /// A Stake at the field's place `away`, on the roll and on no cable.
    fn post(&mut self, away: i32) -> BeaconId {
        let [x, y] = self.field(away);
        let at = self.world().standing_point([x, y, 0]);
        let seat = self.seat;
        let post = self
            .world_mut()
            .place_beacon_directly(seat, at, MandateKind::Survey, PRIORITY_NORMAL)
            .expect("a Stake");
        self.commission(post);
        post
    }

    fn commission(&mut self, stake: BeaconId) {
        for press in [Press::Vouch, Press::Commission] {
            assert!(self.world_mut().press_directly(stake, press), "pressed");
        }
    }

    fn unit(&mut self, home: BeaconId, at: [i32; 2]) -> UnitId {
        let at = self.world().standing_point([at[0], at[1], 0]);
        let seat = self.seat;
        self.world_mut()
            .field_unit(seat, home, UnitKind::Scout, at)
            .expect("a unit")
    }

    fn keybearer(&self) -> UnitId {
        self.world().commander_of(self.seat).expect("a Keybearer")
    }

    fn join(&mut self, one: BeaconId, other: BeaconId) {
        let seat = self.seat;
        assert!(
            self.world_mut().lay_cable_directly(seat, one, other),
            "laid"
        );
    }

    /// File the cut of every cable voxel about `stake`.
    fn cut(&mut self, stake: BeaconId) {
        let [x, y] = column(self.world(), stake);
        let mut cut = 0;
        for at in (x - 4..=x + 4)
            .flat_map(|x| (y - 4..=y + 4).flat_map(move |y| (0..64).map(move |z| [x, y, z])))
        {
            let held = self.world().voxels().get(at);
            if held.is_some_and(|held| held.cable_of().is_some()) {
                cut += 1;
                let edit = VoxelEdit::Set {
                    at,
                    material: Material::AIR,
                    by: None,
                };
                self.world_mut().request_voxel_edit(edit).expect("an edit");
            }
        }
        assert!(cut > 0, "the cable ran there");
    }

    fn strike_down(&mut self, target: DamageTarget) {
        let by = if self.seat == OURS { THEIRS } else { OURS };
        self.world_mut()
            .request_damage(DamageOrder {
                target,
                amount: Damage::new(1_000_000).expect("a positive amount"),
                by,
                source: None,
            })
            .expect("the order is filed");
    }

    fn key(&mut self, stake: BeaconId) {
        self.world_mut()
            .put_on_the_air(stake, PageLength::Sixteen)
            .expect("it is on the air");
    }

    fn speak(&mut self, set: Set) {
        self.world_mut().use_the_beat(set).expect("it speaks");
    }

    /// Play on to the next beat's first tick, holding `held`.
    fn next_beat(&mut self, held: &[(UnitId, [i32; 2])]) {
        self.hold(held, BEAT_TICKS - self.now() % BEAT_TICKS);
    }

    fn row(&self, stake: BeaconId) -> usize {
        self.world()
            .beacons()
            .row_of(stake)
            .expect("a Stake")
            .index()
    }

    fn unit_row(&self, unit: UnitId) -> usize {
        self.world().units().row_of(unit).expect("a unit").index()
    }

    fn page(&self, stake: BeaconId) -> Option<Page> {
        self.world().on_the_air().page(self.row(stake))
    }

    fn presses(&self, stake: BeaconId) -> u32 {
        let key = self.world().on_the_air().key(self.row(stake));
        key.expect("a row").presses
    }

    /// The beats of the Stake's page it knows are used, and those the core does.
    fn beats(&self, stake: BeaconId) -> [u64; 2] {
        let page = self.page(stake).expect("on the air");
        let press = self.presses(stake);
        let home = self.word(self.core(), stake);
        let home = home.filter(|(known, _)| *known == press);
        [page.used.raw(), home.map_or(0, |(_, used)| used)]
    }

    /// The press of `of`'s that `reader` knows of, and the beats of it known used.
    fn word(&self, reader: BeaconId, of: BeaconId) -> Option<(u32, u64)> {
        let word = self.world().on_the_air().word(self.row(reader), of)?;
        Some((word.press, word.used.raw()))
    }

    fn copy(&self, unit: UnitId) -> Option<PageCopy> {
        self.world().on_the_air().copy(self.unit_row(unit))
    }

    fn used_by(&self, unit: UnitId) -> u64 {
        self.copy(unit).expect("a page").used.raw()
    }

    fn touch(&self, stake: BeaconId) -> u32 {
        let touch = self.world().on_the_air().touch_of_stake(self.row(stake));
        touch.expect("a row").raw()
    }

    fn unit_touch(&self, unit: UnitId) -> u32 {
        let touch = self.world().on_the_air().touch_of_unit(self.unit_row(unit));
        touch.expect("a row").raw()
    }

    fn save(&self) -> Snapshot {
        Snapshot::capture(self.world()).expect("between ticks")
    }

    fn resumed(&self, save: &Snapshot) -> Match {
        let mut runner = Runner::new(world_of(600_000)).unwrap_or_else(|error| panic!("{error}"));
        runner.restore(save).expect("the save restores");
        runner.clear_events();
        Match {
            runner,
            seat: self.seat,
        }
    }

    fn next_push(&mut self) {
        while self.runner.step().expect("the tick runs").is_some() {}
        assert!(self.runner.end_recap().unwrap(), "the recap closes");
        assert_eq!(self.runner.begin_push(), Ok(true), "the next Push begins");
        self.runner.clear_events();
    }
}

/// A key press stands on a commission: a strike off the roll ends it, by the fixture
/// and by a visit alike.
#[test]
fn a_strike_ends_the_key() {
    let mut game = Match::new();
    let post = game.post(0);
    game.key(post);
    game.play(2);
    assert!(game.page(post).is_some());
    assert!(game.world_mut().press_directly(post, Press::Strike));
    assert_eq!(game.page(post), None);
    assert_eq!(game.presses(post), 1, "it was pressed once all the same");
    assert_eq!(
        game.world_mut().put_on_the_air(post, PageLength::Sixteen),
        Err(KeyRefused::NotCommissioned)
    );
    // Back on the roll it is still off the air until it is keyed.
    game.commission(post);
    game.play(2);
    assert_eq!(game.page(post), None);
    game.key(post);
    assert_eq!(game.presses(post), 2);
}

#[test]
fn a_visit_that_strikes_a_stake_ends_its_key() {
    let text = concat!(
        "{\"schema_version\":{\"major\":1},",
        "\"meta\":{\"title\":\"air\",\"author_kind\":\"HUMAN\"},",
        "\"declarative\":{\"route\":[{\"label\":\"off\",",
        "\"interface\":{\"beacon\":{\"beacon_id\":\"b_01\"},",
        "\"rows\":[{\"press\":{\"kind\":\"STRIKE\"}}]},",
        "\"timeout_ms\":500000,\"on_fail\":{\"action\":\"SKIP\"}},",
        "{\"label\":\"stand\",\"hold\":{\"ms\":60000}}]},",
        "\"fallback\":{\"hold\":{\"at\":{\"safest\":{}}}},",
        "\"kind\":\"PLAYBOOK\"}"
    );
    let playbook: gp::v1::Playbook = pharmakos_proto::json::decode(text).expect("a playbook");
    let plan = Plan::compile(&playbook, &rules()).expect("it compiles");
    let mut fixture = world_of(600_000);
    let row = fixture.beacons().row_of_ordinal(OURS, 0).expect("a core");
    let [x, y] = column(&fixture, BeaconId::new(fixture.beacons().ids()[row]));
    let at = fixture.standing_point([x - 34, y + 6, 0]);
    let post = fixture
        .place_beacon_directly(OURS, at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a Stake");
    let mut runner = Runner::new(fixture).unwrap_or_else(|error| panic!("{error}"));
    runner.seal_playbook(OURS, plan).expect("a Lull takes it");
    runner.begin_push().expect("the Push begins");
    let mut game = Match { runner, seat: OURS };
    game.commission(post);
    game.key(post);
    for _ in 0..4_000 {
        game.play(1);
        if game.page(post).is_none() {
            let record = game.world().beacons().pressed()[game.row(post)];
            assert!(!pharmakos_sim::holdfast::may_join(record), "struck");
            return;
        }
    }
    panic!("the visit strikes it");
}

#[test]
fn a_ward_is_never_on_the_air() {
    let mut game = Match::new();
    let guarantor = game.post(0);
    assert!(
        game.world_mut()
            .press_directly(guarantor, Press::Underwrite)
    );
    let [x, y] = column(game.world(), guarantor);
    let at = game.world().standing_point([x + 6, y, 0]);
    let ward = game
        .world_mut()
        .place_beacon_directly(OURS, at, MandateKind::Build, PRIORITY_NORMAL)
        .expect("a Stake");
    game.play(2);
    assert!(game.world().is_warded(ward));
    let refused = game.world_mut().put_on_the_air(ward, PageLength::Sixteen);
    assert_eq!(refused, Err(KeyRefused::NotCommissioned));
    assert_eq!((game.page(ward), game.presses(ward)), (None, 0));
    assert!(
        !game.world().on_the_air().has_begun(),
        "nothing was pressed"
    );
}

#[test]
fn a_fallen_mast_leaves_every_key() {
    let mut game = Match::new();
    let post = game.post(0);
    let [x, y] = column(game.world(), post);
    let at = game.world().standing_point([x + 4, y + 4, 0]);
    let mast = game
        .world_mut()
        .raise_structure(OURS, post, StructureKind::RadioMast, at)
        .expect("a Mast");
    game.key(post);
    game.play(2);
    let page = game.page(post);
    game.strike_down(DamageTarget::Structure(mast));
    game.play(SETTLES);
    let row = game.world().structures().row_of(mast);
    let stands = row.is_ok_and(|row| {
        game.world().structures().seats()[row.index()] == OURS.raw()
            && game.world().structures().hit_points()[row.index()].is_alive()
    });
    assert!(!stands, "the Mast fell");
    assert!(page.is_some());
    assert_eq!(game.page(post), page);
}

#[test]
fn a_stake_that_falls_is_off_the_air() {
    let mut game = Match::new();
    let post = game.post(0);
    game.key(post);
    game.speak(Set::Stake(post));
    let row = game.row(post);
    game.strike_down(DamageTarget::Beacon(post));
    let mut fell = false;
    for _ in 0..SETTLES {
        game.play(1);
        fell |= !game.world().beacons().stands(row);
        if fell {
            assert_eq!(game.world().on_the_air().page(row), None);
            assert_eq!(game.world().on_the_air().calls_of_stake(row), None);
        }
    }
    assert!(fell);
    let refused = game.world_mut().put_on_the_air(post, PageLength::Sixteen);
    assert_eq!(refused, Err(KeyRefused::NoStake));
}

/// A core's row is never freed, so it is the fall itself that ends its key.
#[test]
fn a_core_that_falls_is_off_the_air() {
    let mut game = Match::new();
    let core = game.core();
    // Another Stake keeps the seat in the match.
    game.post(0);
    game.commission(core);
    game.key(core);
    game.speak(Set::Stake(core));
    game.play(1);
    game.strike_down(DamageTarget::Beacon(core));
    game.play(SETTLES);
    let row = game.row(core);
    assert!(!game.world().beacons().stands(row));
    assert_eq!(game.page(core), None);
    assert_eq!(game.world().on_the_air().calls_of_stake(row), None);
    assert_eq!(game.presses(core), 1);
    game.resumed(&game.save());
    let refused = game.world_mut().put_on_the_air(core, PageLength::Sixteen);
    assert_eq!(refused, Err(KeyRefused::NoStake));
    let mute = game.world_mut().use_the_beat(Set::Stake(core));
    assert_eq!(mute, Err(Mute::NoSet));
}

#[test]
fn a_fresh_key_clears_the_page() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    game.join(core, post);
    game.play(2);
    game.key(post);
    game.speak(Set::Stake(post));
    game.play(1);
    let beat = 1 << game.now().div_euclid(BEAT_TICKS);
    assert_eq!(game.beats(post), [beat, beat], "home is told by cable");
    game.world_mut()
        .put_on_the_air(post, PageLength::SixtyFour)
        .expect("again");
    let page = game.page(post).expect("on the air");
    assert_eq!(game.beats(post), [0, 0]);
    assert_eq!(
        (page.length, game.presses(post)),
        (PageLength::SixtyFour, 2)
    );
    // A set speaks once a beat, whatever page it has.
    let again = game.world_mut().use_the_beat(Set::Stake(post));
    assert_eq!(again, Err(Mute::BeatUsed));
    game.next_beat(&[]);
    game.speak(Set::Stake(post));
}

/// Both seats alike: a scout and its cut-off Stake use a beat each, apart, and know of
/// both once the scout is back.
#[test]
fn used_beats_join_when_a_scout_comes_home() {
    let played = [OURS, THEIRS].map(|seat| {
        let mut game = Match::of(seat, 600_000);
        let (post, out) = (game.post(0), game.field(1));
        let home = column(game.world(), post);
        game.key(post);
        let scout = game.unit(post, home);
        game.hold(&[(scout, home)], ARRIVES);
        game.hold(&[(scout, out)], ARRIVES);
        game.speak(Set::Unit(scout));
        game.next_beat(&[(scout, out)]);
        game.speak(Set::Stake(post));
        game.hold(&[(scout, out)], 5);
        assert_eq!((game.used_by(scout), game.beats(post)), (0b01, [0b10, 0]));
        game.hold(&[(scout, home)], ARRIVES);
        assert_eq!((game.used_by(scout), game.beats(post)), (0b11, [0b11, 0]));
        // A third beat, used by the scout at its Stake: one page, two hands.
        game.next_beat(&[(scout, home)]);
        game.speak(Set::Stake(post));
        game.hold(&[(scout, home)], 1);
        assert_eq!(
            game.world_mut().use_the_beat(Set::Unit(scout)),
            Err(Mute::BeatUsed),
            "its Stake used it"
        );
        (game.used_by(scout), game.beats(post))
    });
    assert_eq!(played[0], (0b111, [0b111, 0]));
    assert_eq!(played[0], played[1]);
}

/// Home hears of a used beat from a scout that walks in, and the scout's own Stake, out
/// of touch, does not. The scout hears there what else home was told.
#[test]
fn a_scout_at_home_tells_home_and_not_its_cut_off_stake() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (at_post, at_core) = (column(game.world(), post), column(game.world(), core));
    let (one_out, two_out) = (game.field(1), game.field(2));
    game.key(post);
    let [one, two] = [one_out, two_out].map(|_| game.unit(post, at_post));
    game.hold(&[(one, one_out), (two, two_out)], ARRIVES);
    game.speak(Set::Unit(one));
    game.next_beat(&[(one, one_out), (two, two_out)]);
    game.speak(Set::Unit(two));
    game.hold(&[(one, at_core), (two, two_out)], ARRIVES);
    assert_eq!(game.beats(post), [0, 0b01]);
    assert_eq!([game.used_by(one), game.used_by(two)], [0b01, 0b10]);
    game.hold(&[(one, at_core), (two, at_core)], ARRIVES);
    assert_eq!(game.beats(post), [0, 0b11], "the Stake knows of neither");
    assert_eq!([game.used_by(one), game.used_by(two)], [0b11, 0b11]);
    // Joined to home with both of them out, it knows on that tick what home does, and
    // home what it said.
    game.hold(&[(one, one_out), (two, two_out)], ARRIVES);
    game.next_beat(&[(one, one_out), (two, two_out)]);
    game.speak(Set::Stake(post));
    game.join(core, post);
    game.hold(&[(one, one_out), (two, two_out)], 1);
    assert_eq!(game.beats(post), [0b111, 0b111]);
}

#[test]
fn an_old_pages_beats_do_not_spoil_a_fresh_one() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (home, out) = (column(game.world(), post), game.field(1));
    let at_core = column(game.world(), core);
    game.key(post);
    let [scout, other] = [0, 1].map(|_| game.unit(post, home));
    game.hold(&[(scout, out), (other, out)], ARRIVES);
    for unit in [scout, other] {
        game.speak(Set::Unit(unit));
    }
    game.key(post);
    game.hold(&[(scout, out), (other, out)], ARRIVES);
    let press = |game: &Match, unit| game.copy(unit).expect("a page").press;
    assert_eq!(press(&game, scout), 1, "nobody told it of the fresh page");
    // Neither home's word of the fresh page nor the Stake's takes the old one's beat.
    game.hold(&[(scout, home), (other, at_core)], ARRIVES);
    assert_eq!(game.beats(post), [0, 0]);
    assert_eq!((press(&game, scout), game.used_by(scout)), (2, 0));
    assert_eq!((press(&game, other), game.used_by(other)), (1, 1));
}

/// A unit counted at a Stake on the very tick it is keyed, and on the ticks about it.
#[test]
fn a_unit_that_comes_as_the_stake_is_keyed_has_the_fresh_page() {
    let mut before = Match::new();
    let post = before.post(0);
    let (home, out) = (column(before.world(), post), before.field(1));
    before.key(post);
    let scout = before.unit(post, home);
    before.hold(&[(scout, out)], ARRIVES);
    before.speak(Set::Unit(scout));
    for ticks in 0..=ARRIVES {
        let mut game = before.resumed(&before.save());
        game.hold(&[(scout, home)], ticks);
        let known = game.beats(post)[0];
        assert!(known == 0 || ticks > 0);
        game.key(post);
        game.hold(&[(scout, home)], ARRIVES);
        assert_eq!(game.beats(post), [0, 0], "after {ticks} ticks");
        let copy = game.copy(scout).expect("a page");
        assert_eq!((copy.press, copy.used.raw()), (2, 0), "after {ticks} ticks");
    }
}

#[test]
fn a_unit_homed_anew_out_of_touch_carries_its_old_page() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (home, out) = (column(game.world(), post), game.field(1));
    let at_core = column(game.world(), core);
    game.commission(core);
    game.key(post);
    let scout = game.unit(post, home);
    game.hold(&[(scout, out)], ARRIVES);
    game.speak(Set::Unit(scout));
    let old = game.copy(scout);
    game.strike_down(DamageTarget::Beacon(post));
    game.hold(&[(scout, out)], SETTLES);
    let homes = |game: &Match| game.world().units().homes()[game.unit_row(scout)];
    assert_eq!(homes(&game), core, "homed anew");
    assert_eq!(game.copy(scout), old, "and nobody has told it");
    // At its new Stake it has that one's page, or none while that is off the air.
    let mut off = game.resumed(&game.save());
    off.hold(&[(scout, at_core)], ARRIVES);
    assert_eq!(off.copy(scout), None);
    let mute = off.world_mut().use_the_beat(Set::Unit(scout));
    assert_eq!(mute, Err(Mute::OffTheAir));
    game.key(core);
    game.hold(&[(scout, at_core)], ARRIVES);
    let copy = game.copy(scout).expect("a page");
    assert_eq!((copy.stake, copy.press, copy.used.raw()), (core, 1, 0));
    assert_eq!(game.beats(core), [0, 0]);
}

/// The core falls: whoever speaks for the seat then knows of each page what it was told
/// itself, and nothing the core alone was told.
#[test]
fn a_new_speaker_knows_no_word_the_core_alone_had() {
    for joined in [false, true] {
        let mut game = Match::new();
        let core = game.core();
        let [second, third] = [0, 2].map(|away| game.post(away));
        let (at_core, out) = (column(game.world(), core), game.field(1));
        for post in [second, third] {
            game.key(post);
        }
        let scouts = [second, third].map(|of| game.unit(of, out));
        let keybearer = (game.keybearer(), out);
        let [one, two] = scouts;
        game.hold(&[(one, out), (two, out), keybearer], ARRIVES);
        for scout in scouts {
            game.speak(Set::Unit(scout));
        }
        if joined {
            game.join(core, second);
        }
        game.hold(&[(one, at_core), (two, at_core), keybearer], ARRIVES);
        for post in [second, third] {
            assert_eq!(game.word(core, post), Some((1, 1)));
        }
        // Out again, so that nobody tells it anew.
        game.hold(&[(one, out), (two, out), keybearer], ARRIVES);
        game.strike_down(DamageTarget::Beacon(core));
        game.hold(&[(one, out), (two, out), keybearer], SETTLES);
        assert!(!game.world().beacons().stands(game.row(core)));
        let (own, others) = if joined { (1, Some((1, 1))) } else { (0, None) };
        assert_eq!(game.word(second, second), Some((1, own)), "{joined}");
        assert_eq!(game.word(second, third), others, "{joined}");
        // It speaks for the seat, and a save of it says no more.
        assert_eq!(game.touch(second), game.now());
        let mut again = game.resumed(&game.save());
        for side in [&mut game, &mut again] {
            side.hold(&[(one, out), (two, out), keybearer], 40);
            assert_eq!(side.word(second, third), others);
        }
        assert_eq!(game.world().state_hash(), again.world().state_hash());
    }
}

/// A Stake keyed anew or struck out of touch: home goes on by the page it was told of,
/// and a scout with that page hears of it there, until somebody brings word of the new.
#[test]
fn home_keeps_its_word_of_the_old_page_until_it_is_told() {
    for struck in [false, true] {
        let mut game = Match::new();
        let (post, core) = (game.post(0), game.core());
        let (home, at_core) = (column(game.world(), post), column(game.world(), core));
        let (one_out, two_out) = (game.field(1), game.field(2));
        game.key(post);
        let [one, two] = [0, 1].map(|_| game.unit(post, home));
        game.hold(&[(one, one_out), (two, two_out)], ARRIVES);
        game.speak(Set::Unit(one));
        game.hold(&[(one, at_core), (two, two_out)], ARRIVES);
        game.hold(&[(one, one_out), (two, two_out)], ARRIVES);
        if struck {
            assert!(game.world_mut().press_directly(post, Press::Strike));
        } else {
            game.key(post);
        }
        assert_eq!(game.word(core, post), Some((1, 1)));
        assert_eq!(game.used_by(two), 0);
        game.hold(&[(one, one_out), (two, at_core)], ARRIVES);
        assert_eq!(game.word(core, post), Some((1, 1)));
        assert_eq!((game.copy(two).unwrap().press, game.used_by(two)), (1, 1));
        if struck {
            continue;
        }
        // One comes from the Stake with the fresh page, and the old one is forgotten.
        game.hold(&[(one, home), (two, two_out)], ARRIVES);
        game.next_beat(&[(one, one_out), (two, two_out)]);
        game.speak(Set::Unit(one));
        game.hold(&[(one, at_core), (two, two_out)], ARRIVES);
        assert_eq!(game.word(core, post), Some((2, 0b10)));
        // A machine with the old page tells home nothing of the new, nor is it told.
        game.hold(&[(one, one_out), (two, at_core)], ARRIVES);
        assert_eq!(game.word(core, post), Some((2, 0b10)));
        assert_eq!((game.copy(two).unwrap().press, game.used_by(two)), (1, 1));
    }
}

/// Two posts joined to each other and to nothing else gather word of a third Stake's
/// page, and pass it on, and home hears none of it.
#[test]
fn a_forward_group_keeps_word_of_a_page_of_its_own() {
    let mut game = Match::new();
    let core = game.core();
    let [first, second, third] = [0, 1, 2].map(|away| game.post(away));
    let at = [first, second].map(|post| column(game.world(), post));
    let out = [game.field(1)[0], game.field(1)[1] + 60];
    game.join(first, second);
    game.key(third);
    let [one, two] = [0, 1].map(|_| game.unit(third, out));
    game.hold(&[(one, out), (two, out)], ARRIVES);
    game.speak(Set::Unit(one));
    game.hold(&[(one, at[0]), (two, out)], ARRIVES);
    for post in [first, second] {
        assert_eq!(game.word(post, third), Some((1, 1)));
    }
    assert_eq!((game.word(core, third), game.used_by(two)), (None, 0));
    game.hold(&[(one, out), (two, at[1])], ARRIVES);
    assert_eq!(game.used_by(two), 1, "told at the other of the two");
    assert_eq!(game.beats(third), [0, 0]);
    // Cut apart, each keeps it.
    game.cut(second);
    game.hold(&[(one, out), (two, out)], ARRIVES);
    for post in [first, second] {
        assert_eq!(game.word(post, third), Some((1, 1)));
    }
}

/// A unit where its own uncabled post's ground and the core's overlap stands by both, as
/// its looks are told to both: each hears its beats, and it hears each.
#[test]
fn a_unit_that_stands_by_two_groups_tells_and_hears_both() {
    let mut game = Match::new();
    let core = game.core();
    let [x, y] = column(game.world(), core);
    let at = game.world().standing_point([x - 34, y + 6, 0]);
    let post = game
        .world_mut()
        .place_beacon_directly(OURS, at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a Stake");
    game.commission(post);
    game.key(post);
    let (between, out) = ([x - 17, y + 3], game.field(0));
    let [one, two] = [0, 1].map(|_| game.unit(post, out));
    game.hold(&[(one, out), (two, out)], ARRIVES);
    game.speak(Set::Unit(one));
    game.next_beat(&[(one, out), (two, out)]);
    game.speak(Set::Unit(two));
    game.hold(&[(one, between), (two, out)], ARRIVES);
    assert_eq!(
        game.world().unit_stands_at(one),
        Some(post),
        "counted there"
    );
    assert_eq!(game.beats(post), [1, 1]);
    assert!(
        game.unit_touch(one) + 5 >= game.now(),
        "it has word of home"
    );
    assert!(
        game.touch(post) + 5 < game.now(),
        "and its Stake none by it"
    );
    // What the core alone hears, it hears there and tells its Stake.
    game.hold(
        &[(one, between), (two, column(game.world(), core))],
        2 * ARRIVES,
    );
    assert_eq!(game.beats(post), [0b11, 0b11]);
    assert_eq!(game.used_by(one), 0b11);
}

/// A Stake falls and another takes its row: nothing of the first is the second's, and a
/// page of the first's still in the field is nobody's.
#[test]
fn a_row_used_again_starts_from_nothing() {
    let mut game = Match::new();
    let post = game.post(0);
    let (home, out) = (column(game.world(), post), game.field(1));
    let keybearer = game.keybearer();
    let kept = game.field(2);
    game.hold(&[(keybearer, kept)], 40);
    let left = game.unit_touch(keybearer);
    game.key(post);
    game.key(post);
    game.speak(Set::Stake(post));
    let scout = game.unit(post, home);
    game.hold(&[(keybearer, kept), (scout, out)], ARRIVES);
    game.next_beat(&[(keybearer, kept), (scout, out)]);
    game.speak(Set::Unit(scout));
    game.strike_down(DamageTarget::Beacon(post));
    game.hold(&[(keybearer, kept), (scout, out)], SETTLES);
    let next = game.post(0);
    assert_eq!(next.raw() & 0xfff, post.raw() & 0xfff, "the same row");
    assert_ne!(next, post);
    let row = game.row(next);
    let air = game.world().on_the_air();
    assert_eq!(air.key(row).expect("a row").presses, 0);
    assert_eq!((air.page(row), air.calls_of_stake(row)), (None, None));
    assert_eq!(game.touch(next), left, "its Keybearer's word and no other");
    // The old page is of press 2, and the new Stake's second press is not it.
    game.key(next);
    game.key(next);
    assert_eq!(game.copy(scout).expect("a page").press, 2);
    game.hold(&[(keybearer, kept), (scout, home)], ARRIVES);
    assert_eq!(game.beats(next), [0, 0]);
    game.resumed(&game.save());
}

/// A unit counted at a cut-off post that is no home of its own, and standing by the core
/// too: its own Stake far off is keyed anew, and it has the page by the core.
#[test]
fn a_unit_has_its_fresh_page_by_whichever_group_it_stands_by() {
    let mut game = Match::new();
    let core = game.core();
    let [x, y] = column(game.world(), core);
    let at = game.world().standing_point([x - 34, y + 6, 0]);
    let cut_off = game
        .world_mut()
        .place_beacon_directly(OURS, at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a Stake");
    let far = game.post(0);
    game.join(core, far);
    game.key(far);
    let between = [x - 18, y + 3];
    let unit = game.unit(far, between);
    game.hold(&[(unit, between)], ARRIVES);
    assert_eq!(game.world().unit_stands_at(unit), Some(cut_off));
    game.key(far);
    game.hold(&[(unit, between)], ARRIVES);
    assert_eq!(game.copy(unit).expect("a page").press, 2);
}

/// A Stake falls with its machines standing at it, on each tick between two decision
/// ticks: nobody tells a fallen Stake anything, and every save of it loads.
#[test]
fn nobody_tells_a_fallen_stake_anything() {
    for wait in 0..5 {
        for core_falls in [false, true] {
            let mut game = Match::new();
            let (core, post) = (game.core(), game.post(0));
            game.commission(core);
            let fell = if core_falls { core } else { post };
            let at = column(game.world(), fell);
            game.key(fell);
            let (unit, keybearer) = (game.unit(fell, at), game.keybearer());
            let held = [(unit, at), (keybearer, game.field(2))];
            game.hold(&held, ARRIVES + wait);
            assert!(game.copy(unit).is_some());
            game.strike_down(DamageTarget::Beacon(fell));
            let mut loaded = world_of(600_000);
            for _ in 0..8 {
                game.hold(&held, 1);
                let save = game.save();
                assert_eq!(
                    save.restore_into(&mut loaded),
                    Ok(()),
                    "{core_falls} {wait}"
                );
                let fell = fell.raw() & 0xfff;
                assert!(save.on_the_air.words.iter().all(|word| word.0 != fell));
            }
        }
    }
}

/// Two groups that each have word of a third Stake's page are joined: of one press the
/// beats are put together, and of two the later counts, whichever group's row is lower.
#[test]
fn two_groups_word_of_a_third_page_is_joined_either_way_round() {
    for (keyed_anew, swapped) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut game = Match::new();
        let posts = [0, 1].map(|away| game.post(away));
        let third = game.post(2);
        let home = column(game.world(), third);
        let out = [game.field(1)[0], game.field(1)[1] + 60];
        let [one_goes, two_goes] = if swapped { [posts[1], posts[0]] } else { posts };
        let [one_at, two_at] = [one_goes, two_goes].map(|post| column(game.world(), post));
        game.key(third);
        let [one, two] = [0, 1].map(|_| game.unit(third, home));
        game.hold(&[(one, out), (two, out)], ARRIVES);
        game.speak(Set::Unit(one));
        game.hold(&[(one, one_at), (two, home)], ARRIVES);
        if keyed_anew {
            game.key(third);
            game.hold(&[(one, out), (two, home)], ARRIVES);
        }
        game.next_beat(&[(one, out), (two, out)]);
        game.speak(Set::Unit(two));
        game.hold(&[(one, out), (two, two_at)], ARRIVES);
        game.hold(&[(one, out), (two, out)], ARRIVES);
        let (older, later) = (Some((1, 0b01)), Some((1 + u32::from(keyed_anew), 0b10)));
        assert_eq!(game.word(one_goes, third), older);
        assert_eq!(game.word(two_goes, third), later);
        game.join(posts[0], posts[1]);
        game.hold(&[(one, out), (two, out)], ARRIVES);
        let both = if keyed_anew { later } else { Some((1, 0b11)) };
        for post in posts {
            assert_eq!(game.word(post, third), both, "{keyed_anew} {swapped}");
        }
        assert_eq!(game.word(game.core(), third), None);
    }
}

/// A fallen core, or the free row of a fallen post, said to speak for its seat or to be a
/// group by itself: the first pass would share word with it, so a restore refuses it.
#[test]
fn a_restore_refuses_a_group_for_a_stake_that_does_not_stand() {
    for core_falls in [false, true] {
        let mut game = Match::new();
        let (core, post) = (game.core(), game.post(0));
        game.key(post);
        let fell = if core_falls { core } else { post };
        let row = game.row(fell);
        game.play(1);
        game.strike_down(DamageTarget::Beacon(fell));
        game.play(SETTLES);
        let save = game.save();
        let mut loaded = world_of(600_000);
        assert_eq!(save.restore_into(&mut loaded), Ok(()));
        for holder in [HOLDER_SEAT, u32::try_from(row).unwrap()] {
            let mut kept = save.clone();
            let column = &mut kept.pictures.group_of;
            column.resize(column.len().max(row + 1), NO_HOLDER);
            column[row] = holder;
            let refused = kept.restore_into(&mut loaded);
            assert_eq!(refused, Err(SnapshotError::OutOfRange("picture_group_of")));
        }
    }
}

/// A machine standing at a Stake hears on the tick its Stake is keyed, or the Stake it
/// stands at is told, and not only on a decision tick.
#[test]
fn a_machine_at_a_stake_hears_on_any_tick() {
    for wait in 0..5 {
        let mut game = Match::new();
        let (core, [post, forward]) = (game.core(), [0, 1].map(|away| game.post(away)));
        let [at_core, home, at_forward] = [core, post, forward].map(|of| column(game.world(), of));
        let out = [game.field(0)[0], game.field(0)[1] + 60];
        game.key(post);
        let [one, two, near] = [0, 1, 2].map(|_| game.unit(post, home));
        game.hold(&[(one, out), (two, at_core), (near, home)], ARRIVES);
        game.speak(Set::Unit(one));
        let held = [(one, at_forward), (two, at_core), (near, home)];
        game.hold(&held, ARRIVES + wait);
        assert_eq!(game.word(core, post), Some((1, 0)), "it told its page");
        assert_eq!(game.used_by(two), 0);
        game.join(core, forward);
        game.hold(&held, 1);
        assert_eq!(game.word(core, post), Some((1, 1)));
        assert_eq!(game.used_by(two), 1, "after {wait}");
        game.key(post);
        game.hold(&held, 1);
        assert_eq!(game.copy(near).expect("a page").press, 2, "after {wait}");
    }
}

/// What home knows of a fallen Stake's page is never taken for its successor's in the
/// same row, and gives way once home has word of that.
#[test]
fn word_of_a_fallen_stakes_page_is_not_of_the_next_ones() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (at_core, out) = (column(game.world(), core), game.field(1));
    game.key(post);
    let scout = game.unit(post, out);
    game.hold(&[(scout, out)], ARRIVES);
    game.speak(Set::Unit(scout));
    game.hold(&[(scout, at_core)], ARRIVES);
    game.strike_down(DamageTarget::Beacon(post));
    game.hold(&[(scout, out)], SETTLES);
    let next = game.post(0);
    assert_eq!(next.raw() & 0xfff, post.raw() & 0xfff, "the same row");
    game.key(next);
    game.hold(&[(scout, out)], ARRIVES);
    assert_eq!(game.word(core, post), Some((1, 1)));
    assert_eq!(game.word(core, next), None);
    let mut save = game.save();
    game.resumed(&save);
    // No word is left where no key was ever pressed.
    let mut loaded = world_of(600_000);
    save.on_the_air = OnTheAirFile {
        words: vec![save.on_the_air.words[0]],
        ..OnTheAirFile::default()
    };
    let refused = save.restore_into(&mut loaded);
    assert_eq!(refused, Err(SnapshotError::OutOfRange("air_begun")));
    save.on_the_air.begun = true;
    assert_eq!(save.restore_into(&mut loaded), Ok(()));
    game.join(core, next);
    game.hold(&[(scout, out)], ARRIVES);
    assert_eq!(game.word(core, post), None);
    assert_eq!(game.word(core, next), Some((1, 0)));
}

#[test]
fn a_unit_row_used_again_starts_from_nothing() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (home, out) = (column(game.world(), post), game.field(1));
    game.key(post);
    let scout = game.unit(post, home);
    game.hold(&[(scout, out)], ARRIVES);
    game.speak(Set::Unit(scout));
    let row = game.unit_row(scout);
    let air = game.world().on_the_air();
    assert!(air.copy(row).is_some() && air.calls_of_unit(row).is_some());
    game.play(50);
    game.strike_down(DamageTarget::Unit(scout));
    game.play(SETTLES);
    assert!(game.world().units().row_of(scout).is_err(), "it is gone");
    let air = game.world().on_the_air();
    assert_eq!((air.copy(row), air.calls_of_unit(row)), (None, None));
    assert_eq!(air.touch_of_unit(row).expect("a row").raw(), 0);
    // Another made at the core, which is off the air, and then one at the post.
    let next = game.unit(core, out);
    assert_eq!(game.unit_row(next), row, "the same row");
    assert_eq!(game.copy(next), None);
    assert_eq!(game.unit_touch(next), game.touch(core));
}

/// A page used up: no word goes on it until the Stake is keyed again.
#[test]
fn a_page_used_up_is_mute_until_a_fresh_key() {
    let mut game = Match::new();
    let post = game.post(0);
    game.key(post);
    for beat in 0..16 {
        assert_eq!(game.beats(post)[0], (1 << beat) - 1);
        game.speak(Set::Stake(post));
        let twice = game.world_mut().use_the_beat(Set::Stake(post));
        let spent = if beat == 15 {
            Mute::PageSpent
        } else {
            Mute::BeatUsed
        };
        assert_eq!(twice, Err(spent));
        game.next_beat(&[]);
    }
    // The page is gone through from its first beat again, and that one is used.
    let mute = game.world_mut().use_the_beat(Set::Stake(post));
    assert_eq!(mute, Err(Mute::PageSpent));
    let calls = game.world().on_the_air().calls_of_stake(game.row(post));
    let calls = calls.expect("it spoke");
    assert_eq!(calls.last.tick.raw(), 15 * BEAT_TICKS);
    assert_eq!(calls.before.expect("twice").tick.raw(), 14 * BEAT_TICKS);
    game.resumed(&game.save());
    game.key(post);
    game.speak(Set::Stake(post));
    assert_eq!(game.beats(post)[0], 1);
}

/// A longer page's beats are past a shorter one's, and a beat comes round again.
#[test]
fn a_used_beat_is_used_when_the_page_comes_round() {
    let mut game = Match::new();
    let [short, long] = [game.post(0), game.post(1)];
    game.key(short);
    game.world_mut()
        .put_on_the_air(long, PageLength::ThirtyTwo)
        .expect("on the air");
    for post in [short, long] {
        game.speak(Set::Stake(post));
    }
    game.play(16 * BEAT_TICKS);
    let mute = game.world_mut().use_the_beat(Set::Stake(short));
    assert_eq!(mute, Err(Mute::BeatUsed));
    game.speak(Set::Stake(long));
    assert_eq!(game.beats(long)[0], 1 | 1 << 16);
}

#[test]
fn a_stake_cut_off_across_a_lull_keeps_its_last_touch() {
    let mut game = Match::of(OURS, 10_000);
    let (post, core) = (game.post(0), game.core());
    game.join(core, post);
    game.play(20);
    assert_eq!(game.touch(post), game.now(), "in touch is now");
    game.cut(post);
    game.play(1);
    let cut = game.now();
    assert_eq!(
        game.touch(post),
        cut,
        "on the tick it was cut it was in touch"
    );
    game.play(20);
    assert_eq!(game.touch(post), cut);
    game.next_push();
    game.play(5);
    assert_eq!(game.touch(post), cut, "a Push that opens resets nothing");
    assert_eq!(game.touch(core), game.now());
    let row = game.row(post);
    assert!(
        game.world().beacons().reported_at()[row] > cut,
        "as it does the last report"
    );
}

#[test]
fn the_keybearer_keeps_its_own() {
    let mut game = Match::new();
    let (keybearer, core) = (game.keybearer(), game.core());
    let (at_core, out) = (column(game.world(), core), game.field(0));
    game.hold(&[(keybearer, at_core)], ARRIVES);
    assert_eq!(game.unit_touch(keybearer), game.now());
    game.hold(&[(keybearer, out)], ARRIVES);
    let left = game.unit_touch(keybearer);
    assert!(left < game.now());
    game.hold(&[(keybearer, out)], 60);
    assert_eq!(game.unit_touch(keybearer), left);
    game.hold(&[(keybearer, at_core)], ARRIVES);
    assert_eq!(game.unit_touch(keybearer), game.now());
}

#[test]
fn joined_stakes_share_the_latest() {
    let mut game = Match::new();
    let (first, core) = (game.post(0), game.core());
    game.join(core, first);
    game.play(10);
    game.cut(first);
    game.play(20);
    // Raised later by a Keybearer that has stood at home since: it knows more.
    let at_core = column(game.world(), core);
    let keybearer = game.keybearer();
    game.hold(&[(keybearer, at_core)], ARRIVES);
    let second = game.post(1);
    let [old, new] = [first, second].map(|post| game.touch(post));
    assert!(old < new);
    game.play(5);
    assert_eq!([first, second].map(|post| game.touch(post)), [old, new]);
    game.join(first, second);
    game.play(1);
    assert_eq!([first, second].map(|post| game.touch(post)), [new, new]);
    game.play(5);
    assert_eq!([first, second].map(|post| game.touch(post)), [new, new]);
}

/// The one tick on which a Stake loses its cable home and gains one to a Stake that has
/// none: the latter hears of home as the former knew it on that tick.
#[test]
fn a_cable_cut_and_another_joined_on_one_tick() {
    let mut game = Match::new();
    let (first, core) = (game.post(0), game.core());
    let second = game.post(1);
    game.join(core, first);
    game.play(10);
    let old = game.touch(second);
    let scout = game.unit(first, column(game.world(), first));
    let home = column(game.world(), first);
    game.key(first);
    game.hold(&[(scout, home)], ARRIVES);
    game.cut(first);
    game.join(first, second);
    game.hold(&[(scout, home)], 1);
    let cut = game.now();
    assert!(old < cut);
    assert_eq!([first, second].map(|post| game.touch(post)), [cut, cut]);
    assert_eq!(game.unit_touch(scout), cut);
    game.hold(&[(scout, home)], 10);
    assert_eq!([first, second].map(|post| game.touch(post)), [cut, cut]);
    assert_eq!(game.unit_touch(scout), cut);
    // The same cable, cut and laid whole again on one tick, was never cut.
    game.join(core, first);
    game.play(3);
    assert_eq!(game.touch(first), game.now());
    game.cut(first);
    game.join(core, first);
    game.play(5);
    assert_eq!(game.touch(first), game.now());
    // And what is joined to home now has home's word on the very tick, as has a unit
    // that stands there.
    let beside = column(game.world(), second);
    let guest = game.unit(second, beside);
    game.hold(&[(guest, beside)], ARRIVES);
    assert!(game.unit_touch(guest) < game.now());
    game.join(first, second);
    game.hold(&[(guest, beside)], 1);
    assert_eq!(game.touch(second), game.now());
    assert_eq!(game.unit_touch(guest), game.now());
}

#[test]
fn a_unit_made_at_a_cut_off_stake_knows_what_the_stake_knows() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (home, out) = (column(game.world(), post), game.field(1));
    game.join(core, post);
    game.key(post);
    game.play(10);
    game.cut(post);
    game.play(30);
    let cut = game.touch(post);
    assert!(cut < game.now());
    game.speak(Set::Stake(post));
    let scout = game.unit(post, home);
    assert_eq!(game.unit_touch(scout), cut);
    assert_eq!((game.used_by(scout), game.beats(post)), (1, [1, 0]));
    // Sent out before it was ever counted at its Stake, it has both all the same.
    game.hold(&[(scout, out)], 20);
    assert_eq!((game.unit_touch(scout), game.used_by(scout)), (cut, 1));
}

#[test]
fn a_raised_stake_knows_what_its_keybearer_knew() {
    let mut game = Match::new();
    let (keybearer, out) = (game.keybearer(), game.field(0));
    game.play(20);
    game.hold(&[(keybearer, out)], 60);
    let left = game.unit_touch(keybearer);
    assert!(0 < left && left < game.now());
    let post = game.post(0);
    assert_eq!(game.touch(post), left);
    game.hold(&[(keybearer, out)], 20);
    assert_eq!(game.touch(post), left);
    // It goes home and comes back: the Stake hears of it by the key alone.
    let at_core = column(game.world(), game.core());
    game.hold(&[(keybearer, at_core)], 20);
    game.hold(&[(keybearer, out)], 20);
    let later = game.unit_touch(keybearer);
    assert_eq!((game.touch(post), left < later), (left, true));
    game.key(post);
    assert_eq!(game.touch(post), later);
    // Keyed by one that knows less than the Stake, it keeps its own.
    let core = game.core();
    game.join(core, post);
    game.hold(&[(keybearer, game.field(1))], 10);
    let now = game.touch(post);
    assert_eq!(now, game.now());
    game.key(post);
    assert_eq!(game.touch(post), now);
}

#[test]
fn a_scout_brings_a_stake_no_word_of_masts() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (home, at_core) = (column(game.world(), post), column(game.world(), core));
    let known = game.touch(post);
    let scout = game.unit(post, home);
    game.hold(&[(scout, at_core)], 30);
    let left = game.unit_touch(scout);
    assert_eq!(left, game.now());
    game.hold(&[(scout, home)], 20);
    assert_eq!(game.touch(post), known);
    assert!(
        game.unit_touch(scout) >= left,
        "nor does it unlearn its own"
    );
    assert!(game.unit_touch(scout) < game.now());
}

/// The ticks on which [`busy`]'s match has something happen.
const HAPPENS: [u32; 18] = [
    20, 30, 40, 50, 60, 70, 80, 100, 320, 340, 350, 360, 400, 420, 440, 450, 620, 640,
];

/// A match with a bit of all of it on both seats, played a while. `seen` is shown the
/// match about each tick on which something happens: just after it is done, and as each
/// of the next ticks ends. With `every_tick` it is shown each of the 700.
fn busy(every_tick: bool, mut seen: impl FnMut(&Match)) -> Match {
    let mut game = Match::new();
    let core = game.core();
    let [first, second, third] = [0, 1, 2].map(|away| game.post(away));
    let [at_core, home, out] = [
        column(game.world(), core),
        column(game.world(), first),
        [game.field(1)[0], game.field(1)[1] + 30],
    ];
    game.join(core, first);
    game.commission(core);
    let scouts = [first, first, core].map(|of| game.unit(of, home));
    let mut held = [(scouts[0], home), (scouts[1], home), (scouts[2], at_core)];
    let speak = |game: &mut Match, set| {
        // Any answer will do: the page may be gone, or the beat used.
        let _ = game.world_mut().use_the_beat(set);
    };
    for tick in 0..700_u32 {
        let shown = every_tick || HAPPENS.iter().any(|at| (*at..at + 5).contains(&tick));
        match tick {
            20 | 100 => game.key(first),
            30 => {
                game.key(core);
                held[1].1 = out;
            }
            40 => game.speak(Set::Unit(scouts[1])),
            50 => game.cut(first),
            60 => game.speak(Set::Stake(first)),
            70 => {
                game.key(second);
                game.join(first, second);
            }
            80 => held = [(scouts[0], out), (scouts[1], home), (scouts[2], home)],
            320 => game.speak(Set::Unit(scouts[0])),
            340 => game.strike_down(DamageTarget::Beacon(first)),
            350 => game.key(third),
            360 => {
                let again = game.post(0);
                game.key(again);
                game.join(again, core);
            }
            400 => game.strike_down(DamageTarget::Unit(scouts[1])),
            420 => {
                game.unit(third, out);
                held[1] = held[0];
            }
            440 => assert!(game.world_mut().press_directly(second, Press::Strike)),
            450 => {
                game.seat = THEIRS;
                let theirs = game.core();
                game.commission(theirs);
                game.key(theirs);
                game.seat = OURS;
            }
            620 => speak(&mut game, Set::Stake(third)),
            640 => game.strike_down(DamageTarget::Beacon(core)),
            _ => {}
        }
        let put = held.map(|(unit, at)| (game.world().units().row_of(unit).is_ok(), unit, at));
        let put: Vec<_> = put
            .into_iter()
            .filter(|(lives, ..)| *lives)
            .map(|(_, unit, at)| (unit, at))
            .collect();
        // The fixtures that lay a cable or field a unit leave part to the next tick,
        // and a save between the two was never one a match makes.
        let half_done = [70, 360, 420].contains(&tick);
        if HAPPENS.contains(&tick) && !half_done {
            seen(&game);
        }
        game.hold(&put, 1);
        speak(&mut game, Set::Stake(core));
        if shown {
            seen(&game);
        }
    }
    game
}

/// No save a match makes is refused, on any tick of it: about a key, a cut, a fall, a
/// strike and a row used again.
#[test]
fn every_save_of_a_busy_match_loads() {
    busy_saves_load(false, 100);
}

/// The same on every tick of it, which takes minutes.
#[test]
#[ignore = "takes minutes: run by hand"]
fn every_ticks_save_of_a_busy_match_loads() {
    busy_saves_load(true, 700);
}

fn busy_saves_load(every_tick: bool, at_least: u32) {
    let mut loaded = world_of(600_000);
    let mut saves = 0;
    let last = busy(every_tick, |game| {
        let save = game.save();
        assert_eq!(save.restore_into(&mut loaded), Ok(()), "at {}", save.tick);
        assert_eq!(loaded.on_the_air(), game.world().on_the_air());
        assert_eq!(
            loaded.state_hash(),
            game.world().state_hash(),
            "at {}",
            save.tick
        );
        saves += 1;
    });
    assert!(saves >= at_least, "{saves}");
    let save = last.save().on_the_air;
    assert!(save.keys.len() >= 3, "{save:?}");
    assert!(!save.copies.is_empty() && !save.unit_calls.is_empty());
}

/// What is cut off or falls as a tick ends was still in touch on it: the units there
/// have that tick, and a beat told at home had reached the Stake.
#[test]
fn the_tick_of_a_cut_or_a_fall_is_still_in_touch() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (home, at_core) = (column(game.world(), post), column(game.world(), core));
    game.join(core, post);
    game.key(post);
    let [there, away] = [home, at_core].map(|at| game.unit(post, at));
    let held = [(there, home), (away, at_core)];
    game.hold(&held, 10);
    let mut fell = game.resumed(&game.save());
    game.speak(Set::Unit(away));
    game.cut(post);
    game.hold(&held, 1);
    assert_eq!(game.beats(post), [1, 1]);
    assert_eq!(game.used_by(there), 1);
    game.hold(&held, 10);
    assert!(game.touch(post) < game.now(), "it was cut");
    let row = fell.row(post);
    fell.strike_down(DamageTarget::Beacon(post));
    while fell.world().beacons().stands(row) {
        fell.hold(&held, 1);
    }
    assert_eq!(fell.unit_touch(there), fell.now());
}

#[test]
fn a_fallen_keybearer_says_nothing_more() {
    let mut game = Match::new();
    let (core, keybearer) = (game.core(), game.keybearer());
    let at_core = column(game.world(), core);
    game.commission(core);
    game.key(core);
    game.hold(&[(keybearer, at_core)], ARRIVES);
    assert!(game.copy(keybearer).is_some());
    game.strike_down(DamageTarget::Unit(keybearer));
    let row = game.unit_row(keybearer);
    while game.world().units().hit_points()[row].is_alive() {
        game.play(1);
    }
    let mute = game.world_mut().use_the_beat(Set::Unit(keybearer));
    assert_eq!(mute, Err(Mute::NoSet));
}

#[test]
fn a_save_on_the_tick_a_cable_is_cut_loads() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let home = column(game.world(), post);
    game.join(core, post);
    game.key(post);
    let scout = game.unit(post, home);
    game.hold(&[(scout, home)], 10);
    game.cut(post);
    game.hold(&[(scout, home)], 1);
    assert_eq!(
        (game.touch(post), game.touch(core)),
        (game.now(), game.now())
    );
    let mut again = game.resumed(&game.save());
    for at in 0..50 {
        for side in [&mut game, &mut again] {
            side.hold(&[(scout, home)], 1);
        }
        assert_eq!(
            game.world().state_hash(),
            again.world().state_hash(),
            "{at} ticks on"
        );
        assert_eq!(game.save(), again.save());
    }
    assert!(game.touch(post) < game.touch(core), "it was cut");
}

/// Before the first press the hash holds none of this, so no chain and no golden would
/// say that a resumed match had other last touches: this does, on every tick.
#[test]
fn a_resumed_match_keeps_the_same_last_touches_before_any_key() {
    let mut game = Match::new();
    let core = game.core();
    let [first, second] = [0, 1].map(|away| game.post(away));
    let [at_core, home, out] = [column(game.world(), core), column(game.world(), first), {
        let [x, y] = game.field(1);
        [x, y + 60]
    }];
    game.join(core, first);
    let units = [first, second, core].map(|of| game.unit(of, home));
    // The fixtures leave part of it to the next tick.
    game.play(1);
    let mut again = game.resumed(&game.save());
    for tick in 0..240 {
        for side in [&mut game, &mut again] {
            match tick {
                60 => side.cut(first),
                120 => side.join(first, second),
                200 => side.strike_down(DamageTarget::Beacon(core)),
                _ => {}
            }
            let [a, b, c] = units;
            let held = if tick % 80 < 40 {
                [(a, home), (b, at_core), (c, out)]
            } else {
                [(a, out), (b, home), (c, home)]
            };
            side.hold(&held, 1);
        }
        assert_eq!(
            game.world().on_the_air(),
            again.world().on_the_air(),
            "{tick}"
        );
        if tick % 15 == 0 {
            again = game.resumed(&game.save());
        }
    }
    assert!(!game.world().on_the_air().has_begun());
}

/// A seat of three goes out, its Keybearer fallen, whose row is never freed: the rest
/// play on, and every tick about it saves and loads.
#[test]
fn a_seat_that_goes_out_saves_and_loads() {
    let mut runner = Runner::new(seated(3, 600_000)).unwrap_or_else(|error| panic!("{error}"));
    runner.begin_push().expect("the Push begins");
    let mut game = Match { runner, seat: OURS };
    let (core, keybearer) = (game.core(), game.keybearer());
    let at_core = column(game.world(), core);
    game.commission(core);
    game.key(core);
    game.hold(&[(keybearer, at_core)], ARRIVES);
    game.speak(Set::Unit(keybearer));
    game.speak(Set::Stake(core));
    let mut loaded = seated(3, 600_000);
    game.strike_down(DamageTarget::Unit(keybearer));
    for _ in 0..20 {
        game.play(1);
        let save = game.save();
        assert_eq!(save.restore_into(&mut loaded), Ok(()), "at {}", save.tick);
        assert_eq!(loaded.state_hash(), game.world().state_hash());
        assert_eq!(loaded.on_the_air(), game.world().on_the_air());
    }
    assert!(!game.world().beacons().stands(game.row(core)), "it is out");
    assert!(game.copy(keybearer).is_some(), "its row is kept");
    for set in [Set::Unit(keybearer), Set::Stake(core)] {
        assert_eq!(game.world_mut().use_the_beat(set), Err(Mute::NoSet));
    }
}

/// Saved as the Push closes and in the recap with a Stake cut off, and played on.
#[test]
fn a_save_at_a_lulls_edge_while_cut_off_goes_on_the_same() {
    let mut game = Match::of(OURS, 10_000);
    let (post, core) = (game.post(0), game.core());
    game.join(core, post);
    game.key(post);
    game.play(20);
    game.cut(post);
    game.play(20);
    game.speak(Set::Stake(post));
    let cut = game.touch(post);
    while game.runner.step().expect("the tick runs").is_some() {}
    let resume = |save: &Snapshot| {
        let mut runner = Runner::new(world_of(10_000)).unwrap_or_else(|error| panic!("{error}"));
        runner.restore(save).expect("the save restores");
        Match { runner, seat: OURS }
    };
    let mut recap = resume(&game.save());
    for side in [&mut game, &mut recap] {
        assert!(side.runner.end_recap().unwrap(), "the recap closes");
    }
    let mut lull = resume(&game.save());
    for side in [&mut game, &mut recap, &mut lull] {
        assert_eq!(side.runner.begin_push(), Ok(true), "the next Push begins");
        side.play(20);
        assert_eq!(
            (side.touch(post), side.word(core, post)),
            (cut, Some((1, 0)))
        );
    }
    for side in [&recap, &lull] {
        assert_eq!(side.world().state_hash(), game.world().state_hash());
        assert_eq!(side.world().on_the_air(), game.world().on_the_air());
    }
}

/// Nothing is hashed until a key is pressed, and a save made before that carries the
/// last touches: the first press finds them true in the match resumed as in the one
/// played through.
#[test]
fn a_match_saved_before_its_first_key_goes_on_the_same() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    // Its Keybearer is out since before the cut, so its hand brings no later word.
    let out = [(game.keybearer(), game.field(1))];
    game.join(core, post);
    game.hold(&out, 30);
    game.cut(post);
    game.hold(&out, 30);
    let left = game.touch(post);
    assert!(0 < left && left < game.now());
    let blocks = |game: &Match| {
        let mut enc = Enc::with_capacity(1 << 16);
        game.world().on_the_air().encode(&mut enc);
        enc.body().len()
    };
    assert_eq!(blocks(&game), 0);
    let save = game.save();
    assert!(!save.on_the_air.begun);
    assert!(!save.on_the_air.stake_touch.is_empty());
    let mut again = game.resumed(&save);
    for side in [&mut game, &mut again] {
        side.hold(&out, 20);
        side.key(post);
        side.hold(&out, 20);
        assert_eq!(side.touch(post), left);
        assert!(blocks(side) > 0);
    }
    assert_eq!(game.world().state_hash(), again.world().state_hash());
    // Once begun, it stays: with the last Stake off the air all is hashed still.
    assert!(game.world_mut().press_directly(post, Press::Strike));
    game.play(1);
    assert!(blocks(&game) > 0);
}

/// A save with a bit of everything: a Stake keyed twice, and a scout in the field with
/// the first page.
fn full_save() -> (Match, Snapshot) {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    let (home, out) = (column(game.world(), post), game.field(1));
    game.join(core, post);
    game.key(post);
    let scout = game.unit(post, home);
    game.hold(&[(scout, home)], ARRIVES);
    for _ in 0..2 {
        game.hold(&[(scout, out)], ARRIVES);
        game.speak(Set::Unit(scout));
        game.speak(Set::Stake(post));
        game.next_beat(&[(scout, out)]);
    }
    game.hold(&[(scout, out)], 7);
    let save = game.save();
    let air = &save.on_the_air;
    assert_eq!((air.keys.len(), air.copies.len()), (1, 1));
    // The core's word of it, and then its own.
    assert_eq!(air.words.len(), 2);
    assert_eq!((air.stake_calls.len(), air.unit_calls.len()), (1, 1));
    assert!(air.stake_calls[0].2.is_some() && air.unit_calls[0].2.is_some());
    (game, save)
}

type Edit = fn(&mut OnTheAirFile, u32);

/// The column that is refused, and the edit, which may take a row from another save.
type Kept<'a> = (&'a str, &'a dyn Fn(&mut OnTheAirFile));

/// Each thing hashed is hashed: a save changed in it alone, to what a run could write,
/// restores to another hash.
#[test]
fn every_column_is_in_the_hash_and_the_save() {
    let edits: [(&str, Edit); 20] = [
        ("presses", |air, _| {
            air.keys[0].1 += 1;
            air.words[1].2 += 1;
        }),
        ("off the air", |air, _| air.keys[0].2 = None),
        ("length", |air, _| {
            air.keys[0].2 = Some(32);
            air.copies[0].3 = 32;
            air.words[0].3 = 32;
            air.words[1].3 = 32;
        }),
        ("no word", |air, _| {
            air.words.remove(0);
        }),
        ("a word's press", |air, _| {
            air.keys[0].1 += 1;
            for word in &mut air.words {
                word.2 += 1;
            }
        }),
        ("a word's length", |air, _| {
            // Of a page before the Stake's own.
            air.keys[0].1 += 1;
            air.words[1].2 += 1;
            air.words[0].3 = 32;
            air.copies[0].3 = 32;
        }),
        ("used", |air, _| air.words[1].4 ^= 1 << 9),
        ("heard", |air, _| air.words[0].4 ^= 1 << 9),
        ("no copy", |air, _| air.copies.clear()),
        ("copy's Stake", |air, _| air.copies[0].1 = 0),
        ("copy's beats", |air, _| air.copies[0].4 ^= 1 << 9),
        ("Stake's tick", |air, _| air.stake_calls[0].1.0 += 1),
        ("Stake's square", |air, _| air.stake_calls[0].1.1 ^= 1),
        ("Stake's before", |air, _| air.stake_calls[0].2 = None),
        ("unit's tick", |air, _| air.unit_calls[0].1.0 += 1),
        ("unit's before", |air, _| {
            air.unit_calls[0].2.as_mut().unwrap().0 += 1;
        }),
        ("unit's square", |air, _| {
            air.unit_calls[0].2.as_mut().unwrap().1 ^= 1;
        }),
        ("Stake's touch", |air, _| air.stake_touch[0].1 -= 1),
        ("unit's touch", |air, _| air.unit_touch[0].1 -= 1),
        ("begun", |air, _| {
            *air = OnTheAirFile {
                stake_touch: air.stake_touch.clone(),
                unit_touch: air.unit_touch.clone(),
                ..OnTheAirFile::default()
            };
        }),
    ];
    let (game, save) = full_save();
    let mut loaded = world_of(600_000);
    let mut hashes = vec![game.world().state_hash()];
    for (what, edit) in edits {
        let mut changed = save.clone();
        edit(&mut changed.on_the_air, save.tick);
        if what == "copy's Stake" {
            // The core's, which was keyed once then.
            let core = game.core();
            let row = u32::try_from(game.row(core)).unwrap();
            changed.on_the_air.copies[0].1 = core.raw();
            changed.on_the_air.keys.insert(0, (row, 1, None));
            changed
                .on_the_air
                .words
                .insert(0, (row, core.raw(), 1, 16, 0));
        }
        assert_eq!(changed.restore_into(&mut loaded), Ok(()), "{what}");
        assert_eq!(
            Snapshot::capture(&loaded).expect("a save").on_the_air,
            changed.on_the_air,
            "{what}"
        );
        let hash = loaded.state_hash();
        assert!(!hashes.contains(&hash), "{what} is not hashed");
        hashes.push(hash);
    }
    // The copy's press, against a Stake keyed twice.
    let mut twice = save.clone();
    twice.on_the_air.keys[0].1 = 2;
    twice.on_the_air.words[1].2 = 2;
    let mut both = twice.clone();
    both.on_the_air.copies[0].2 = 2;
    let of = |save: &Snapshot, world: &mut World| {
        assert_eq!(save.restore_into(world), Ok(()));
        world.state_hash()
    };
    assert_ne!(of(&twice, &mut loaded), of(&both, &mut loaded));
}

/// A row past every table.
const FAR: u32 = 1_000_000;

/// Edits of [`full_save`]'s save to what no run writes, each with the column that is
/// refused for it and what is wrong.
const BROKEN: [(&str, &str, Edit); 44] = [
    ("air_begun", "keys in a match with none", |air, _| {
        air.begun = false;
    }),
    ("air_keys", "a length no page has", |air, _| {
        air.keys[0].2 = Some(17);
    }),
    ("air_keys", "a page of no press", |air, _| air.keys[0].1 = 0),
    ("air_keys", "a row past the table", |air, _| {
        air.keys[0].0 = FAR;
    }),
    ("air_keys", "a Stake twice", |air, _| {
        air.keys.push(air.keys[0]);
    }),
    ("air_keys", "no commission", |air, _| {
        // The core, which nobody commissioned.
        air.keys.insert(0, (0, 1, Some(16)));
    }),
    ("air_copies", "a press not yet made", |air, _| {
        air.copies[0].2 += 1;
    }),
    ("air_copies", "press 0", |air, _| air.copies[0].2 = 0),
    ("air_copies", "a Stake never keyed", |air, _| {
        air.keys.clear();
        air.words.clear();
        air.stake_calls.clear();
    }),
    (
        "air_words",
        "a Stake that does not know its page",
        |air, _| {
            air.words.remove(1);
        },
    ),
    ("air_words", "a Stake that knows an older one", |air, _| {
        air.keys[0].1 += 1;
    }),
    ("air_words", "a press not yet made", |air, _| {
        air.words[0].2 += 1;
    }),
    ("air_words", "press 0", |air, _| air.words[0].2 = 0),
    ("air_words", "another length", |air, _| air.words[0].3 = 64),
    ("air_copies", "two lengths of an older page", |air, _| {
        air.keys[0].1 += 1;
        air.words[1].2 += 1;
        air.words[0].3 = 32;
    }),
    ("air_words", "another length than the key's", |air, _| {
        air.keys[0].2 = Some(64);
    }),
    ("air_words", "a length no page has", |air, _| {
        air.words[0].3 = 1;
    }),
    ("air_words", "a beat past the page", |air, _| {
        air.words[0].4 |= 1 << 16;
    }),
    ("air_words", "a Stake never raised", |air, _| {
        air.words[0].1 += 1;
    }),
    ("air_words", "held by another seat's", |air, _| {
        air.words[0].0 = 1;
    }),
    ("air_words", "held past the table", |air, _| {
        air.words[1].0 = FAR;
    }),
    ("air_words", "one word twice", |air, _| {
        air.words.insert(0, air.words[0]);
    }),
    ("air_words", "out of order", |air, _| air.words.swap(0, 1)),
    ("air_stake_calls", "a Stake never keyed", |air, _| {
        air.stake_calls[0].0 = 0;
    }),
    ("air_copies", "another length", |air, _| {
        air.copies[0].3 = 32;
    }),
    ("air_copies", "a length no page has", |air, _| {
        air.copies[0].3 = 0;
    }),
    ("air_copies", "a beat past the page", |air, _| {
        air.copies[0].4 |= 1 << 63;
    }),
    ("air_copies", "a Stake never raised", |air, _| {
        air.copies[0].1 += 1;
    }),
    ("air_copies", "another seat's Stake", |air, _| {
        // Seat 1's core, keyed once by then.
        air.keys.insert(0, (1, 1, None));
        air.words.insert(1, (1, 1, 1, 16, 0));
        air.copies[0].1 = 1;
    }),
    ("air_copies", "a unit twice", |air, _| {
        air.copies.push(air.copies[0]);
    }),
    ("air_copies", "a row past the table", |air, _| {
        air.copies[0].0 = FAR;
    }),
    ("air_stake_calls", "a call to come", |air, now| {
        air.stake_calls[0].1.0 = now + 1;
    }),
    ("air_stake_calls", "two on one beat", |air, _| {
        let (_, last, before) = &mut air.stake_calls[0];
        last.0 = last.0.div_euclid(BEAT_TICKS) * BEAT_TICKS + 1;
        before.as_mut().unwrap().0 = last.0 - 1;
    }),
    ("air_stake_calls", "two out of order", |air, _| {
        let (_, last, before) = &mut air.stake_calls[0];
        core::mem::swap(last, before.as_mut().unwrap());
    }),
    ("air_stake_calls", "a Stake twice", |air, _| {
        air.stake_calls.push(air.stake_calls[0]);
    }),
    ("air_unit_calls", "a call to come", |air, now| {
        air.unit_calls[0].1.0 = now + 1;
    }),
    ("air_unit_calls", "two out of order", |air, _| {
        let (_, last, before) = &mut air.unit_calls[0];
        core::mem::swap(last, before.as_mut().unwrap());
    }),
    ("air_unit_calls", "a row past the table", |air, _| {
        air.unit_calls[0].0 = FAR;
    }),
    ("air_stake_touch", "a touch to come", |air, now| {
        air.stake_touch[0].1 = now + 1;
    }),
    ("air_stake_touch", "one said to be none", |air, _| {
        air.stake_touch[0].1 = 0;
    }),
    ("air_stake_touch", "a row past the table", |air, now| {
        air.stake_touch.push((FAR, now));
    }),
    ("air_unit_touch", "a touch to come", |air, now| {
        air.unit_touch[0].1 = now + 1;
    }),
    ("air_unit_touch", "a unit twice", |air, _| {
        air.unit_touch.insert(0, air.unit_touch[0]);
    }),
    ("air_unit_touch", "a row past the table", |air, now| {
        air.unit_touch.push((FAR, now));
    }),
];

#[test]
fn a_restore_refuses_what_no_run_writes() {
    let (game, save) = full_save();
    let theirs = game.world().beacons().row_of_ordinal(THEIRS, 0);
    assert_eq!(theirs, Some(1), "the table above names seat 1's core");
    let mut loaded = world_of(600_000);
    let untouched = loaded.state_hash();
    for (column, what, edit) in BROKEN {
        let mut changed = save.clone();
        edit(&mut changed.on_the_air, save.tick);
        assert_ne!(changed, save, "{what}");
        assert_eq!(
            changed.restore_into(&mut loaded),
            Err(SnapshotError::OutOfRange(column)),
            "{what}"
        );
        assert_eq!(loaded.state_hash(), untouched, "{what} changes nothing");
    }
}

/// A row that is free holds nobody, so nothing is kept for it.
#[test]
fn a_restore_refuses_what_is_kept_for_a_free_row() {
    let mut game = Match::new();
    let (post, core) = (game.post(0), game.core());
    game.key(post);
    let away = game.field(1);
    let scout = game.unit(core, away);
    let other = game.unit(post, away);
    game.speak(Set::Stake(post));
    game.speak(Set::Unit(other));
    game.play(ARRIVES);
    let full = game.save().on_the_air;
    let rows = [game.row(post), game.unit_row(scout)].map(|row| u32::try_from(row).unwrap());
    let [stake, unit] = rows;
    game.strike_down(DamageTarget::Beacon(post));
    game.strike_down(DamageTarget::Unit(scout));
    game.play(SETTLES);
    let save = game.save();
    let air = &save.on_the_air;
    for (kept, row) in [(&air.stake_touch, stake), (&air.unit_touch, unit)] {
        assert!(kept.iter().all(|(kept, _)| *kept != row), "forgotten");
    }
    assert!(air.keys.is_empty() && air.words.is_empty() && air.stake_calls.is_empty());
    let mut loaded = world_of(600_000);
    let mut refused = |what: &str, edit: &dyn Fn(&mut OnTheAirFile)| {
        let mut kept = save.clone();
        edit(&mut kept.on_the_air);
        let air = &mut kept.on_the_air;
        air.stake_touch.sort_unstable();
        air.unit_touch.sort_unstable();
        air.copies.sort_unstable();
        air.unit_calls.sort_unstable();
        let refused = kept.restore_into(&mut loaded);
        assert!(
            matches!(refused, Err(SnapshotError::OutOfRange(column)) if column == what),
            "{what}: {refused:?}"
        );
    };
    refused("air_stake_touch", &|air| air.stake_touch.push((stake, 1)));
    refused("air_unit_touch", &|air| air.unit_touch.push((unit, 1)));
    refused("air_keys", &|air| air.keys.push((stake, 1, None)));
    refused("air_words", &|air| air.words.push(full.words[0]));
    refused("air_stake_calls", &|air| {
        air.stake_calls.push(full.stake_calls[0]);
    });
    refused("air_copies", &|air| {
        air.copies.push((unit, post.raw(), 1, 16, 0));
    });
    refused("air_unit_calls", &|air| {
        let (_, last, before) = full.unit_calls[0];
        air.unit_calls.push((unit, last, before));
    });
}

/// A core's row is never freed, so a fallen one is refused by its not standing.
#[test]
fn a_restore_refuses_a_fallen_cores_page_and_calls() {
    let mut game = Match::new();
    let core = game.core();
    game.post(0);
    game.commission(core);
    game.key(core);
    game.speak(Set::Stake(core));
    let full = game.save().on_the_air;
    game.play(1);
    game.strike_down(DamageTarget::Beacon(core));
    game.play(SETTLES);
    let save = game.save();
    let mut loaded = world_of(600_000);
    assert_eq!(save.restore_into(&mut loaded), Ok(()));
    let edits: [Kept<'_>; 3] = [
        ("air_keys", &|air| air.keys[0].2 = Some(16)),
        ("air_words", &|air| air.words.insert(0, full.words[0])),
        ("air_stake_calls", &|air| {
            air.stake_calls.insert(0, full.stake_calls[0]);
        }),
    ];
    for (what, edit) in edits {
        let mut kept = save.clone();
        edit(&mut kept.on_the_air);
        let refused = kept.restore_into(&mut loaded);
        assert!(
            matches!(refused, Err(SnapshotError::OutOfRange(column)) if column == what),
            "{what}: {refused:?}"
        );
    }
}

#[test]
fn a_stake_keyed_as_often_as_is_counted_is_refused() {
    let mut game = Match::new();
    let post = game.post(0);
    game.key(post);
    let mut save = game.save();
    save.on_the_air.keys[0].1 = u32::MAX;
    save.on_the_air.words[0].2 = u32::MAX;
    let mut game = game.resumed(&save);
    let hash = game.world().state_hash();
    let refused = game.world_mut().put_on_the_air(post, PageLength::Sixteen);
    assert_eq!(refused, Err(KeyRefused::PressesSpent));
    assert_eq!(game.world().state_hash(), hash, "nothing is changed");
}

/// A Stake may know of home from before it was raised, and a copy may outlive its Stake.
#[test]
fn a_restore_takes_what_is_old() {
    let mut game = Match::new();
    let (keybearer, out) = (game.keybearer(), game.field(2));
    game.hold(&[(keybearer, out)], 60);
    let post = game.post(0);
    let raised = game.now();
    assert!(game.touch(post) < raised);
    game.key(post);
    let scout = game.unit(post, game.field(1));
    let away = game.field(1);
    game.hold(&[(keybearer, out), (scout, away)], ARRIVES);
    game.resumed(&game.save());
    game.strike_down(DamageTarget::Beacon(post));
    game.hold(&[(keybearer, out), (scout, away)], SETTLES);
    assert_eq!(game.copy(scout).expect("a page").stake, post);
    assert!(game.world().beacons().row_of(post).is_err());
    game.resumed(&game.save());
}

/// The work of a tick at the limits, counted as it is done: every unit row and every
/// Stake row full, all Stakes on the air, first all apart and then each seat's joined.
/// `--nocapture` prints it.
#[test]
fn a_tick_at_the_limits_goes_through_no_more_than_this() {
    let mut game = Match::new();
    let apart = game.key_every_row();
    let stakes = u32::try_from(game.world().beacons().ids().len()).unwrap();
    let units = u32::try_from(game.world().units().ids().len()).unwrap();
    let mut ticks = Vec::new();
    for joined in [false, true] {
        if joined {
            // Each to the nearest after it, the core first of its seat's, so that no cable
            // runs under another Stake.
            for (at, (seat, stake)) in apart.iter().enumerate() {
                let [x, y] = column(game.world(), *stake);
                let after = apart[at + 1..].iter().filter(|(of, _)| of == seat);
                let nearest = after.min_by_key(|(_, other)| {
                    let [u, v] = column(game.world(), *other);
                    (x - u).pow(2) + (y - v).pow(2)
                });
                if let Some((_, other)) = nearest {
                    game.seat = *seat;
                    game.join(*stake, *other);
                }
            }
            game.play(20);
        }
        for _ in 0..10 {
            game.play(1);
            ticks.push(game.world().air_rows());
        }
    }
    for (seat, stake) in &apart {
        let holder = game.world().pictures().group_of(game.row(*stake));
        let at = column(game.world(), *stake);
        assert_eq!(holder, HOLDER_SEAT, "{seat:?} {stake:?} {at:?}");
    }
    // Two ticks of each ten are decision ticks, which hold each unit against each Stake.
    for ten in ticks.chunks_mut(10) {
        ten.sort_unstable();
    }
    let mut enc = Enc::with_capacity(1 << 16);
    game.world().on_the_air().encode(&mut enc);
    let (hashed, words) = (enc.body().len(), game.save().on_the_air.words.len());
    println!(
        "{stakes} Stakes, {units} units, {words} words: {hashed} bytes hashed, {} rows gone \
         through on a tick and {} on a decision tick",
        ticks[17], ticks[19]
    );
    let words = u32::try_from(words).unwrap();
    // Twice a tick, each Stake and each word is gathered and handed back, and each unit
    // tells and hears; the third pass does the first again and holds each pair thrice.
    let twice = 2 * (2 * stakes + 2 * words + 2 * units);
    assert!(ticks[7].max(ticks[17]) <= twice, "{ticks:?} past {twice}");
    assert!(ticks[0] > 2 * units, "the work is counted: {ticks:?}");
    // Exactly so, but for the words of the one in each seat that gathers them: with more
    // groups than one a seat it would be less.
    let (seats, each) = (2, stakes.div_euclid(2));
    assert_eq!(words, seats * each * each, "each knows every page");
    assert_eq!(ticks[17], twice - 4 * seats * each, "{ticks:?}");
    let third = 2 * stakes + 2 * words + 3 * units * stakes;
    let most = twice + third;
    assert!(ticks[9].max(ticks[19]) <= most, "{ticks:?} past {most}");
    assert!(hashed < 80_000, "{hashed}");
}

impl Match {
    /// Fill the tables as far as the seats' shares let them, key every Stake and let
    /// every set speak on two beats.
    fn key_every_row(&mut self) -> Vec<(SeatId, BeaconId)> {
        let (mut sets, mut keyed) = (Vec::new(), Vec::new());
        for seat in [OURS, THEIRS] {
            self.seat = seat;
            let core = self.core();
            let [x, y] = column(self.world(), core);
            self.commission(core);
            let mut stakes = vec![core];
            for at in 0..100 {
                let at =
                    self.world()
                        .standing_point([x + (at % 10) - 5, y + at.div_euclid(10) - 5, 0]);
                let world = self.world_mut();
                let post = world.place_beacon_directly(seat, at, MandateKind::Build, 1);
                let Some(post) = post else { break };
                self.commission(post);
                stakes.push(post);
            }
            for stake in &stakes {
                self.key(*stake);
                sets.push(Set::Stake(*stake));
                keyed.push((seat, *stake));
            }
            let at = self.world().standing_point([x, y, 0]);
            for stake in stakes.iter().cycle() {
                let world = self.world_mut();
                let unit = world.field_unit(seat, *stake, UnitKind::Scout, at);
                let Some(unit) = unit else { break };
                sets.push(Set::Unit(unit));
            }
        }
        for _ in 0..2 {
            for set in &sets {
                // One that fell or holds no page says nothing.
                let _ = self.world_mut().use_the_beat(*set);
            }
            self.next_beat(&[]);
        }
        keyed
    }
}
