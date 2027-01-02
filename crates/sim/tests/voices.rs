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
use pharmakos_sim::air::{Square, Strength};
use pharmakos_sim::ears::{Heard, SoundKind};
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::holdfast::{FirstRound, Press};
use pharmakos_sim::interpreter::{
    InterfaceTimes, Plan, PlanError, REFUSE_SAY_FROM_COVER, REFUSE_SAY_LOUD, StepFailed,
    StepFailure,
};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Damage, Tick};
use pharmakos_sim::news::NewsKind;
use pharmakos_sim::picture::{Look, Medium, Word};
use pharmakos_sim::runner::Runner;
use pharmakos_sim::say::{EntryRow, ForWhom, SayColumns, SayEntry, SayList, Says, What, When};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{BeaconId, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind};
use pharmakos_sim::voice::{BEAT_TICKS, Beat, PageLength};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::{DamageOrder, DamageTarget, FileRefused, World, WorldConfig};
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
    world_with(rules(), 2, segment_ms)
}

/// The committed rules with the supply to keep a crowd's sets lit.
fn rules_for_a_crowd() -> RulesTable {
    let mut message = rules().message().clone();
    let power = message.power.as_mut().expect("a power block");
    power.core_surplus_kw = 1_000;
    power.map_ceiling_kw = 10_000;
    RulesTable::from_message(&message).unwrap_or_else(|error| panic!("{error}"))
}

fn world_with(rules: RulesTable, seats: u32, segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats,
        rules,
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

fn entry(what: What, when: When) -> SayEntry {
    SayEntry {
        what,
        for_whom: ForWhom::Murmur,
        when,
    }
}

/// A list of these, in this order.
fn listing(entries: &[(What, When)]) -> SayList {
    let mut list = SayList::SILENT;
    for (what, when) in entries {
        assert_eq!(list.add(entry(*what, *when)), Ok(()));
    }
    list
}

const SAY: &str = concat!(
    r#"{"set_say":{"stake":[{"what":"UNDER_ATTACK","for_whom":"MURMUR","when":"AT_ONCE"},"#,
    r#"{"what":"CABLE_CUT","for_whom":"MURMUR","when":"ONLY_AT_HOME"}],"#,
    r#""units":[{"what":"ENEMY_NEAR","for_whom":"MURMUR","when":"AT_ONCE"},"#,
    r#"{"what":"TARGET_GONE","for_whom":"MURMUR","when":"AT_ONCE"},"#,
    r#"{"what":"COMMANDER_HUNTED","for_whom":"MURMUR","when":"AT_ONCE"}]}}"#
);

fn says_of(world: &World, stake: BeaconId) -> Says {
    world.beacons().says()[world.beacons().row_of(stake).expect("it stands").index()]
}

/// Nobody is told to say anything until a visit does; what the visit writes is what the
/// Stake and its units may say, whatever its writ is, and it takes the time the rules give.
#[test]
fn a_visit_writes_what_may_be_said() {
    let mut visit = Visit::of(SAY);
    for row in 0..3 {
        assert_eq!(visit.runner.world().beacons().says()[row], Says::SILENT);
    }
    assert_eq!(visit.ends(), Ok(()));
    let written = Says {
        stake: listing(&[
            (What::UnderAttack, When::AtOnce),
            (What::CableCut, When::OnlyAtHome),
        ]),
        units: listing(&[
            (What::EnemyNear, When::AtOnce),
            (What::TargetGone, When::AtOnce),
            (What::CommanderHunted, When::AtOnce),
        ]),
    };
    assert_eq!(says_of(visit.runner.world(), visit.post), written);
    let world = visit.runner.world_mut();
    let row = world.beacons().row_of(visit.post).unwrap().index();
    world.switch_mandate_directly(row, MandateKind::Mine);
    assert_eq!(says_of(world, visit.post), written, "it is the Stake's");
    let times = InterfaceTimes::from_rules(&rules()).expect("the rate card");
    let row = pharmakos_sim::interpreter::Row::Say { says: written };
    assert_eq!(row.duration_ms(&times), Ok(2_500));

    // A row with nothing in it is silence again.
    let mut silence = Visit::of(r#"{"set_say":{}}"#);
    let post = silence.post;
    let world = silence.runner.world_mut();
    assert_eq!(world.set_say_directly(post, written), Ok(()));
    assert_eq!(silence.ends(), Ok(()));
    assert_eq!(says_of(silence.runner.world(), post), Says::SILENT);
}

/// What a set cannot do yet is refused by name, and so is a list that leaves something out
/// or names a kind twice.
#[test]
fn what_no_set_can_do_is_refused() {
    let compile = |entries: &str| {
        let row = format!(r#"{{"set_say":{{"units":[{entries}]}}}}"#);
        Plan::compile(&visiting(&row), &rules()).err()
    };
    let one = |what: &str, whom: &str, when: &str| {
        format!(r#"{{"what":"{what}","for_whom":"{whom}","when":"{when}"}}"#)
    };
    let fine = one("ENEMY_NEAR", "MURMUR", "AT_ONCE");
    assert_eq!(compile(&fine), None);
    for (entry, refusal) in [
        (one("ENEMY_NEAR", "CALL", "AT_ONCE"), REFUSE_SAY_LOUD),
        (one("ENEMY_NEAR", "SHOUT", "AT_ONCE"), REFUSE_SAY_LOUD),
        (
            one("ENEMY_NEAR", "MURMUR", "FROM_COVER"),
            REFUSE_SAY_FROM_COVER,
        ),
    ] {
        assert_eq!(compile(&entry), Some(refusal.error()));
    }
    for (entry, field) in [
        (r#"{"for_whom":"MURMUR","when":"AT_ONCE"}"#, "set_say.what"),
        (
            r#"{"what":"CABLE_CUT","when":"AT_ONCE"}"#,
            "set_say.for_whom",
        ),
        (
            r#"{"what":"CABLE_CUT","for_whom":"MURMUR"}"#,
            "set_say.when",
        ),
    ] {
        assert_eq!(compile(entry), Some(PlanError::UnsetEnum(field)));
    }
    let twice = format!("{fine},{}", one("ENEMY_NEAR", "MURMUR", "ONLY_AT_HOME"));
    let what = "ENEMY_NEAR";
    assert_eq!(compile(&twice), Some(PlanError::SaidTwice { what }));
}

fn resumed(save: &Snapshot) -> Result<Runner, SnapshotError> {
    let bytes = save.to_bytes().expect("the save encodes");
    let save = Snapshot::from_bytes(&bytes).expect("the save decodes");
    let mut runner = Runner::new(world_of(600_000)).unwrap_or_else(|error| panic!("{error}"));
    runner.restore(&save)?;
    Ok(runner)
}

/// What a Stake may say is hashed and saved, and a list no run writes is refused. A Stake
/// that falls takes its lists with it.
#[test]
fn what_may_be_said_is_saved() {
    let mut visit = Visit::of(KEY);
    let quiet = visit.runner.world().state_hash();
    let lists = Says {
        stake: listing(&[(What::EnemyNear, When::AtOnce)]),
        units: listing(&[
            (What::CableCut, When::AtOnce),
            (What::EnemyNear, When::AtOnce),
        ]),
    };
    let post = visit.post;
    assert_eq!(
        visit.runner.world_mut().set_say_directly(post, lists),
        Ok(())
    );
    assert_ne!(visit.runner.world().state_hash(), quiet);
    let save = visit.runner.capture().expect("between ticks");
    let copy = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(says_of(copy.world(), post), lists);
    assert_eq!(copy.world().state_hash(), visit.runner.world().state_hash());
    let spoils: [fn(&mut SayColumns); 8] = [
        |say| say.stakes[0].0 = 9,
        |say| say.stakes[0].0 = 9_999,
        |say| say.stakes.push(say.stakes[0].clone()),
        |say| {
            say.stakes[0].1.clear();
            say.stakes[0].2.clear();
        },
        |say| say.stakes[0].2[1].0 = 3,
        |say| say.stakes[0].1[0].0 = 0,
        |say| say.stakes[0].1[0].1 = 2,
        |say| say.stakes[0].1[0].2 = 3,
    ];
    for (at, spoil) in spoils.into_iter().enumerate() {
        let mut save = save.clone();
        spoil(&mut save.say);
        let refused = resumed(&save).err();
        assert_eq!(
            refused,
            Some(SnapshotError::OutOfRange("say_stake")),
            "{at}"
        );
    }
    let row: EntryRow = (3, 1, 1);
    for change in [0, 1] {
        let mut save = save.clone();
        let (_, stake, units) = &mut save.say.stakes[0];
        if change == 0 {
            stake.push(row);
        } else {
            units.pop();
        }
        let other = resumed(&save).unwrap_or_else(|error| panic!("{error}"));
        assert_ne!(other.world().state_hash(), copy.world().state_hash());
    }
}

/// A match in its Push in which we have a Stake on the air in the middle of the map, on no
/// cable: one unit of its in its reach to listen, and one past it.
struct Air {
    runner: Runner,
    events: Vec<Event>,
    post: BeaconId,
    /// In the post's reach, towards `out`.
    near: UnitId,
    /// Out of it.
    out: UnitId,
    held: Vec<(UnitId, [i32; 2])>,
}

/// How far from the post its listener is held, and who speaks: nobody stands in its reach
/// past 32, and a murmur is clear to either at ten, whatever the ground.
const NEAR: i32 = 30;
const OUT: i32 = 40;

fn at_once(what: &[What]) -> SayList {
    let entries: Vec<_> = what.iter().map(|what| (*what, When::AtOnce)).collect();
    listing(&entries)
}

impl Air {
    /// The units may say `what`, and the Stake nothing.
    fn new(what: &[What]) -> Air {
        Air::telling(Says {
            stake: SayList::SILENT,
            units: at_once(what),
        })
    }

    fn telling(says: Says) -> Air {
        Air::telling_in(world_of(600_000), says)
    }

    /// With the power for a crowd.
    fn crowded(says: Says) -> Air {
        Air::telling_in(world_with(rules_for_a_crowd(), 2, 600_000), says)
    }

    fn telling_in(world: World, says: Says) -> Air {
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        runner.begin_push().expect("the Push begins");
        let [x, y] = middle(runner.world());
        let post = posted(&mut runner, OURS, [x, y]);
        let at = [x, y];
        let mut air = Air {
            runner,
            events: Vec::new(),
            post,
            near: UnitId::new(0),
            out: UnitId::new(0),
            held: Vec::new(),
        };
        air.near = air.unit(OURS, post, UnitKind::Scout, at);
        air.out = air.unit(OURS, post, UnitKind::Scout, at);
        let world = air.runner.world_mut();
        world
            .put_on_the_air(post, PageLength::Sixteen)
            .expect("it is on the air");
        world.set_say_directly(post, says).expect("its lists");
        air.held = vec![(air.near, at), (air.out, at)];
        air.play(8);
        air.held = vec![(air.near, [x + NEAR, y]), (air.out, [x + OUT, y])];
        air.play(6);
        air
    }

    fn world(&self) -> &World {
        self.runner.world()
    }

    fn now(&self) -> u32 {
        self.world().tick().raw()
    }

    /// A column `across` and `up` of the post.
    fn off(&self, across: i32, up: i32) -> [i32; 2] {
        let [x, y] = column(self.world(), self.post);
        [x + across, y + up]
    }

    fn play(&mut self, ticks: u32) {
        for _ in 0..ticks {
            for (unit, at) in &self.held {
                let at = stand(self.runner.world(), *at);
                assert!(self.runner.world_mut().place_unit_directly(*unit, at));
            }
            self.runner.step().expect("the tick runs").expect("a tick");
            self.events.extend_from_slice(self.runner.events());
            self.runner.clear_events();
        }
    }

    /// Play until we have called.
    fn till_a_call(&mut self) {
        for _ in 0..12 {
            if self.calls(OURS).is_empty() {
                self.play(1);
            }
        }
        assert_eq!(self.calls(OURS).len(), 1);
    }

    /// Play on to the next beat's first tick.
    fn next_beat(&mut self) {
        self.play(BEAT_TICKS - self.now() % BEAT_TICKS);
    }

    fn unit(&mut self, seat: SeatId, home: BeaconId, kind: UnitKind, at: [i32; 2]) -> UnitId {
        let at = stand(self.runner.world(), at);
        self.runner
            .world_mut()
            .field_unit(seat, home, kind, at)
            .expect("a unit")
    }

    /// A unit of theirs, held `across` voxels past the post.
    fn stranger(&mut self, kind: UnitKind, across: i32) -> u32 {
        let core = core_of(self.world(), THEIRS);
        let at = self.off(across, 0);
        let unit = self.unit(THEIRS, core, kind, at);
        self.held.push((unit, at));
        AssetId::of_unit(unit).expect("an id").raw()
    }

    fn hit(&mut self, target: DamageTarget, amount: i64) {
        let gun = AssetId::of_beacon(core_of(self.world(), THEIRS)).expect("an id");
        self.runner
            .world_mut()
            .request_damage(DamageOrder {
                target,
                amount: Damage::new(amount).expect("a positive amount"),
                by: THEIRS,
                source: Some(gun),
            })
            .expect("the order is filed");
    }

    /// `count` more scouts of ours, given the post's page and then held in the field from
    /// `across` on, four voxels apart.
    fn crowd(&mut self, count: i32, across: i32) -> Vec<UnitId> {
        let (post, at) = (self.post, self.off(0, 0));
        let first = self.held.len();
        let crowd: Vec<UnitId> = (0..count)
            .map(|_| self.unit(OURS, post, UnitKind::Scout, at))
            .collect();
        self.held.extend(crowd.iter().map(|unit| (*unit, at)));
        self.play(8);
        for n in 0..count {
            let place = self.off(across + 4 * (n % 6), 4 * n.div_euclid(6) - 8);
            self.held[first + usize::try_from(n).unwrap()].1 = place;
        }
        self.play(6);
        crowd
    }

    /// Their core on the air, its units saying what they are told to, and one scout of
    /// theirs with its page, held `across` voxels past the post.
    fn speaking_stranger(&mut self, across: i32) -> UnitId {
        let core = core_of(self.world(), THEIRS);
        let at = column(self.world(), core);
        let speaker = self.unit(THEIRS, core, UnitKind::Scout, at);
        let world = self.runner.world_mut();
        for press in [Press::Vouch, Press::Commission] {
            world.press_directly(core, press);
        }
        world
            .put_on_the_air(core, PageLength::Sixteen)
            .expect("keyed");
        let says = Says {
            stake: SayList::SILENT,
            units: at_once(&[What::UnderAttack]),
        };
        world.set_say_directly(core, says).expect("its lists");
        self.held.push((speaker, at));
        self.play(8);
        let last = self.held.len() - 1;
        self.held[last].1 = self.off(across, 0);
        self.play(7);
        speaker
    }

    /// `target` is hit by a gun of `by`'s.
    fn hit_by(&mut self, by: SeatId, target: DamageTarget) {
        let gun = AssetId::of_beacon(core_of(self.world(), by)).expect("an id");
        self.runner
            .world_mut()
            .request_damage(DamageOrder {
                target,
                amount: Damage::new(1).expect("a positive amount"),
                by,
                source: Some(gun),
            })
            .expect("the order is filed");
    }

    /// The cable across the strip `across` voxels from the post is dug away as the next tick
    /// runs: each voxel of it and what it was.
    fn cut_the_cable(&mut self, across: i32) -> Vec<([i32; 3], Material)> {
        let [x, y] = self.off(across, 0);
        let places = (x - 1..=x + 1)
            .flat_map(|x| (y - 9..=y + 9).flat_map(move |y| (0..64).map(move |z| [x, y, z])));
        let cable: Vec<_> = places
            .filter_map(|at| Some((at, self.world().voxels().get(at)?)))
            .filter(|(_, held)| held.cable_of().is_some())
            .collect();
        assert!(!cable.is_empty(), "the cable runs there");
        for (at, _) in &cable {
            self.set_voxel(*at, Material::AIR);
        }
        cable
    }

    fn set_voxel(&mut self, at: [i32; 3], material: Material) {
        let edit = VoxelEdit::Set {
            at,
            material,
            by: None,
        };
        let world = self.runner.world_mut();
        world.request_voxel_edit(edit).expect("filed");
    }

    /// How many events of `kind` we were told since the last clearing.
    fn told_of(&self, kind: EventKind) -> usize {
        let ours = |event: &&Event| event.seat == Some(OURS) && event.kind == kind;
        self.events.iter().filter(ours).count()
    }

    fn save(&self) -> Snapshot {
        Snapshot::capture(self.world()).expect("between ticks")
    }

    /// The calls `seat` made this Push, by tick and who spoke.
    fn calls(&self, seat: SeatId) -> Vec<(u32, u32)> {
        let log = self.world().voices().log_of(seat.raw());
        log.iter()
            .map(|call| (call.tick, call.claimed.asset))
            .collect()
    }

    /// What the post's group was told of `asset`, if anything.
    fn told(&self, asset: u32) -> Option<Look> {
        let looks = self.world().picture_looks(self.post);
        looks.into_iter().find(|look| look.asset == asset)
    }

    /// The voices of `rows`.
    fn voices(rows: &[Heard]) -> Vec<Heard> {
        rows.iter()
            .filter(|row| row.is_a_voice())
            .copied()
            .collect()
    }

    fn raw(unit: UnitId) -> u32 {
        AssetId::of_unit(unit).expect("an id").raw()
    }
}

/// How far along x from the post the ground of these tests runs.
const STRIP: i32 = 90;

/// The start of the levellest strip of ground along x about the middle of the map, far
/// from both cores.
fn middle(world: &World) -> [i32; 2] {
    let [ours, theirs] = [OURS, THEIRS].map(|seat| column(world, core_of(world, seat)));
    let [x, y] = [
        i32::midpoint(ours[0], theirs[0]),
        i32::midpoint(ours[1], theirs[1]),
    ];
    let rough = |[x, y]: [i32; 2]| {
        let along = (0..STRIP).step_by(2);
        let tops = along.flat_map(|along| [-6, 0, 6].map(|up| [x + along, y + up]));
        let tops: Vec<i32> = tops.map(|at| stand(world, at)[2].floor_voxels()).collect();
        tops.iter().max().unwrap() - tops.iter().min().unwrap()
    };
    let starts = (-60..=20).step_by(8);
    let places = starts.flat_map(|across| (-60..=60).step_by(6).map(move |up| (across, up)));
    let places = places.map(|(across, up)| [x + across, y + up]);
    let place = places.min_by_key(|at| rough(*at)).expect("a place");
    assert!(rough(place) <= 4, "the strip is level: {}", rough(place));
    place
}

/// A commissioned Stake of `seat` at a column.
fn posted(runner: &mut Runner, seat: SeatId, at: [i32; 2]) -> BeaconId {
    let at = stand(runner.world(), at);
    let world = runner.world_mut();
    let post = world
        .place_beacon_directly(seat, at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a Stake");
    for press in [Press::Vouch, Press::Commission] {
        assert!(world.press_directly(post, press));
    }
    post
}

/// A scout sees an enemy its Stake cannot, and the Stake is told of it without the scout
/// coming in: at once, by what one of its machines hears.
#[test]
fn a_scout_tells_a_forward_stake_without_walking_in() {
    let mut air = Air::new(&[What::EnemyNear]);
    let enemy = air.stranger(UnitKind::Scout, 62);
    air.play(2);
    let calls = air.calls(OURS);
    assert_eq!(calls.len(), 1, "at once: {calls:?}");
    assert_eq!(calls[0].1, Air::raw(air.out));
    air.play(11);
    let look = air.told(enemy).expect("it was told");
    assert!(look.is_by_radio());
    assert_eq!(
        air.world().unit_stands_at(air.out),
        None,
        "and never came in"
    );
}

/// What came by radio is unconfirmed whoever said it, until somebody sees the thing or
/// brings the look home.
#[test]
fn its_report_is_unconfirmed() {
    let mut air = Air::new(&[What::EnemyNear]);
    let enemy = air.stranger(UnitKind::Scout, 62);
    air.play(11);
    let word = Word::Unconfirmed {
        trusted: None,
        medium: Medium::Radio,
    };
    assert_eq!(air.told(enemy).expect("told").word, word);
    // The scout comes in with the same look.
    let at = air.off(0, 0);
    air.held[1].1 = at;
    air.play(8);
    let look = air.told(enemy).expect("told");
    assert!(!look.is_by_radio(), "{look:?}");
    assert!(matches!(look.word, Word::Confirmed), "{look:?}");
}

/// A Mortar whose Stake knows an enemy only by radio does not fire on it, though it stands
/// in range, nor does the raider that heard of it.
#[test]
fn nothing_fires_on_a_report() {
    let mut air = Air::new(&[What::EnemyNear]);
    let (post, home) = (air.post, air.off(0, 0));
    // Its scout is home, and sees no farther than 28. A raider in between hears for it,
    // and sees 12.
    air.held[0].1 = home;
    let ear = air.unit(OURS, post, UnitKind::Raider, home);
    air.held.push((ear, home));
    air.play(8);
    air.held[2].1 = air.off(24, 0);
    air.held[1].1 = air.off(34, 0);
    air.play(6);
    let at = stand(air.world(), air.off(3, 0));
    air.runner
        .world_mut()
        .raise_structure(OURS, post, StructureKind::Mortar, at)
        .expect("room for a Mortar");
    let enemy = air.stranger(UnitKind::Scout, 41);
    for _ in 0..240 {
        air.play(1);
        let ours = |shot: &&pharmakos_sim::world::Shot| shot.seat == OURS;
        assert_eq!(air.world().shots().iter().filter(ours).count(), 0);
    }
    assert!(air.told(enemy).expect("told").is_by_radio());
}

/// What a set told is not told again: an enemy that has gone is no news on the next beat.
#[test]
fn a_look_is_told_once() {
    let mut air = Air::new(&[What::EnemyNear]);
    air.stranger(UnitKind::Scout, 62);
    air.till_a_call();
    let far = column(air.world(), core_of(air.world(), THEIRS));
    air.held[2].1 = far;
    let calls = air.calls(OURS);
    air.next_beat();
    air.play(40);
    assert_eq!(air.calls(OURS), calls);
}

/// A Stake that heard of an enemy by radio does not say so itself, whichever tick of a
/// round it heard on.
#[test]
fn what_came_by_radio_is_not_passed_on() {
    for phase in 0..10 {
        let mut air = Air::telling(Says {
            stake: at_once(&[What::EnemyNear]),
            units: at_once(&[What::EnemyNear]),
        });
        air.next_beat();
        air.play(phase);
        let enemy = air.stranger(UnitKind::Scout, 62);
        air.till_a_call();
        let far = column(air.world(), core_of(air.world(), THEIRS));
        air.held[2].1 = far;
        air.play(11);
        assert!(air.told(enemy).expect("told").is_by_radio());
        air.next_beat();
        air.play(40);
        let who: Vec<u32> = air.calls(OURS).iter().map(|call| call.1).collect();
        assert_eq!(who, [Air::raw(air.out)], "{phase} into a round");
    }
}

/// Nor what a scout brought in on foot: a Stake says what its own machines see.
#[test]
fn what_was_brought_is_not_said() {
    let mut air = Air::telling(by_the_stake(&[What::EnemyNear]));
    let enemy = air.stranger(UnitKind::Scout, 62);
    air.play(12);
    let far = column(air.world(), core_of(air.world(), THEIRS));
    air.held[2].1 = far;
    air.play(12);
    assert_eq!(air.told(enemy), None);
    air.held[1].1 = air.off(0, 0);
    air.play(12);
    assert!(!air.told(enemy).expect("brought").is_by_radio());
    air.next_beat();
    air.play(40);
    assert_eq!(air.calls(OURS), []);
}

/// A scout sees a cable cut that no machine at home does, and says so. Home takes the
/// report: it is told that one came and that the call was its own, and not that a machine of
/// its found the cut. The scout is still out.
#[test]
fn a_cut_cable_is_told_by_radio() {
    let mut air = Air::telling(Says {
        stake: SayList::SILENT,
        units: at_once(&[What::CableCut]),
    });
    let other = another(&mut air, 90, Says::SILENT);
    let (post, core) = (air.post, core_of(air.world(), OURS));
    for (one, far) in [(core, post), (post, other)] {
        assert!(air.runner.world_mut().lay_cable_directly(OURS, one, far));
    }
    (air.held[0].1, air.held[1].1) = (air.off(24, 0), air.off(47, 0));
    air.next_beat();
    air.events.clear();
    air.cut_the_cable(54);
    air.play(40);
    let calls = air.calls(OURS);
    let seen = air.world().unit_news(air.out);
    assert_eq!(calls.len(), 1, "{calls:?}, {seen:?}, {:?}", air.events);
    assert_eq!(calls[0].1, Air::raw(air.out));
    let news = air.world().beacon_news(post);
    let cut = news.iter().find(|news| news.kind == NewsKind::CableCut);
    assert_eq!(cut.expect("told").medium, Medium::Radio);
    let told = |kind| {
        let ours = |event: &&Event| event.seat == Some(OURS) && event.kind == kind;
        air.events.iter().filter(ours).count()
    };
    assert_eq!(told(EventKind::ReportTaken), 1);
    assert_eq!(told(EventKind::OwnCallKnown), 1);
    assert_eq!(told(EventKind::CutFound), 0);
}

/// Home reads a call of a Stake of its own whose page it never had word of, and has word of
/// it from then on: what is said on that beat of it again is heard and not read.
#[test]
fn home_reads_a_call_on_a_page_it_had_no_word_of() {
    let mut air = Air::telling(Says::SILENT);
    let home = air.off(0, 0);
    // The one at 30 stands at home still, and hears for it.
    air.held[1].1 = home;
    let (core, post) = (core_of(air.world(), OURS), air.post);
    assert!(air.runner.world_mut().lay_cable_directly(OURS, core, post));
    let says = Says {
        stake: at_once(&[What::UnderAttack]),
        units: at_once(&[What::UnderAttack]),
    };
    let other = another(&mut air, 20, says);
    // In the reach of its own alone, and then past it.
    let at = air.off(40, 0);
    let scout = air.unit(OURS, other, UnitKind::Scout, at);
    air.held.push((scout, at));
    air.play(12);
    air.held.last_mut().unwrap().1 = air.off(53, 0);
    air.next_beat();
    air.play(10);
    let word = |air: &Air| {
        let row = air.world().beacons().row_of(air.post).unwrap().index();
        air.world().on_the_air().word(row, other)
    };
    assert_eq!(word(&air), None, "home was told of no page");
    air.hit(DamageTarget::Beacon(other), 1);
    air.play(14);
    assert_eq!(air.calls(OURS).len(), 1);
    assert_eq!(air.told_of(EventKind::ReportTaken), 1);
    let beat = Beat::at(air.world().tick(), rules().radio().beat).on(PageLength::Sixteen);
    assert!(word(&air).expect("it knows the page now").used.holds(beat));
    // The same page and the same beat, by another set.
    air.hit(DamageTarget::Unit(scout), 1);
    air.play(14);
    assert_eq!(air.calls(OURS).len(), 2);
    assert_eq!(air.told_of(EventKind::ReportTaken), 1);
    // And it can be saved and loaded.
    assert_eq!(air.save().restore_into(&mut world_of(600_000)), Ok(()));
}

/// A unit in the field reads a call on the page of another Stake of its side's as well, and
/// keeps its own.
#[test]
fn a_unit_reads_another_stakes_call_in_the_field() {
    let mut air = Air::telling(Says::SILENT);
    let units = Says {
        stake: SayList::SILENT,
        units: at_once(&[What::UnderAttack]),
    };
    let other = another(&mut air, 88, units);
    let at = air.off(88, 0);
    let speaker = air.unit(OURS, other, UnitKind::Scout, at);
    air.held.push((speaker, at));
    air.play(8);
    // Past the reach of either Stake, and near the other's unit.
    air.held.last_mut().unwrap().1 = air.off(54, 0);
    let out = air.out;
    let copy = |air: &Air| {
        let row = air.world().units().row_of(out).unwrap().index();
        air.world().on_the_air().copy(row)
    };
    let before = copy(&air);
    assert_eq!(before.expect("a page").stake, air.post);
    air.next_beat();
    air.hit(DamageTarget::Unit(speaker), 1);
    air.play(14);
    assert_eq!(air.calls(OURS).len(), 1);
    let news = air.world().unit_news(out);
    assert!(news.iter().any(|news| news.kind == NewsKind::UnderAttack));
    assert_eq!(copy(&air), before);
}

/// The cut that parts a Stake from home is seen on the tick it was last in touch, and is
/// told, once.
#[test]
fn the_cut_that_parts_a_stake_is_told() {
    let mut air = Air::telling(Says::SILENT);
    let other = another(&mut air, 62, by_the_stake(&[What::CableCut]));
    let (post, core) = (air.post, core_of(air.world(), OURS));
    for (one, far) in [(core, post), (post, other)] {
        assert!(air.runner.world_mut().lay_cable_directly(OURS, one, far));
    }
    air.next_beat();
    air.play(3);
    assert_eq!(air.calls(OURS), [], "in touch");
    air.cut_the_cable(52);
    air.play(700);
    let who: Vec<u32> = air.calls(OURS).iter().map(|call| call.1).collect();
    assert_eq!(who, [AssetId::of_beacon(other).unwrap().raw()]);
}

/// A hit that lands on the tick of a call, or any tick after it, is in none yet: it waits
/// for the next beat, however long that is, and is told with the tick it landed on.
#[test]
fn a_hit_after_a_call_is_told_on_the_next_beat() {
    for after in [0, 1, 40] {
        let mut air = Air::new(&[What::UnderAttack]);
        air.next_beat();
        let out = air.out;
        air.hit(DamageTarget::Unit(out), 1);
        air.play(1);
        assert_eq!(air.calls(OURS), []);
        if after == 0 {
            air.hit(DamageTarget::Unit(out), 1);
        }
        air.play(1);
        assert_eq!(air.calls(OURS).len(), 1);
        if after > 0 {
            air.play(after - 1);
            air.hit(DamageTarget::Unit(out), 1);
            air.play(1);
        }
        let landed = air.now();
        air.play(BEAT_TICKS - air.now() % BEAT_TICKS - 1);
        assert_eq!(air.calls(OURS).len(), 1, "the beat is used");
        air.play(30);
        let calls = air.calls(OURS);
        assert_eq!(calls.len(), 2, "{after}");
        assert!(calls[1].0 > landed + 200);
        let news = air.world().beacon_news(air.post);
        let hit = news.iter().find(|news| news.kind == NewsKind::UnderAttack);
        assert_eq!(hit.expect("told").seen, landed, "{after}");
        air.next_beat();
        air.play(40);
        assert_eq!(air.calls(OURS), calls, "and never again");
    }
}

/// An enemy seen on the very tick a unit leaves its Stake, and never again, is told.
#[test]
fn what_is_seen_as_it_leaves_is_told() {
    let mut told = 0;
    for phase in 0..10 {
        let mut air = Air::new(&[What::EnemyNear]);
        let home = air.off(0, 0);
        air.held[1].1 = home;
        air.next_beat();
        air.play(8 + phase);
        // It stands out there, and an enemy by it, for one decision tick and no more.
        air.held[1].1 = air.off(OUT, 0);
        let [x, y] = air.off(62, 0);
        let core = core_of(air.world(), THEIRS);
        let enemy = air.unit(THEIRS, core, UnitKind::Scout, [x, y]);
        air.held.push((enemy, [x, y]));
        air.play(1);
        let out = air.world().unit_stands_at(air.out).is_none();
        let asset = AssetId::of_unit(enemy).unwrap().raw();
        let saw = air.world().unit_knows(air.out, asset).is_some();
        let far = column(air.world(), core);
        air.held.last_mut().unwrap().1 = far;
        air.play(40);
        let calls = air.calls(OURS).len();
        assert_eq!(calls, usize::from(out && saw), "{phase}");
        told += calls;
    }
    assert!(told > 0, "one phase of them is a decision tick");
}

/// A cut that a machine took by radio and carries home is a report there, and no cut that
/// one of ours found.
#[test]
fn a_cut_heard_by_radio_comes_home_as_a_report() {
    let mut air = Air::telling(Says {
        stake: SayList::SILENT,
        units: at_once(&[What::CableCut]),
    });
    let other = another(&mut air, 90, Says::SILENT);
    let post = air.post;
    assert!(air.runner.world_mut().lay_cable_directly(OURS, post, other));
    (air.held[0].1, air.held[1].1) = (air.off(24, 0), air.off(47, 0));
    air.next_beat();
    air.cut_the_cable(54);
    air.play(30);
    assert_eq!(air.calls(OURS).len(), 1);
    let near = air.near;
    let cut = air.world().unit_news(near);
    let cut = cut.iter().find(|news| news.kind == NewsKind::CableCut);
    assert_eq!(cut.expect("it heard").medium, Medium::Radio);
    air.events.clear();
    air.held[0].1 = column(air.world(), core_of(air.world(), OURS));
    air.play(24);
    assert_eq!(air.told_of(EventKind::CutFound), 0);
    assert_eq!(air.told_of(EventKind::ReportTaken), 1);
}

/// A hit that only a machine in the field heard of is told home as it comes there.
#[test]
fn a_hit_heard_in_the_field_is_told_as_it_comes_home() {
    let mut air = Air::telling(Says {
        stake: SayList::SILENT,
        units: at_once(&[What::UnderAttack]),
    });
    (air.held[0].1, air.held[1].1) = (air.off(40, 0), air.off(60, 0));
    air.next_beat();
    let out = air.out;
    air.hit(DamageTarget::Unit(out), 1);
    air.play(14);
    let news = air.world().unit_news(air.near);
    assert!(news.iter().any(|news| news.kind == NewsKind::UnderAttack));
    assert_eq!(air.told_of(EventKind::ReportTaken), 0, "not home yet");
    air.held[0].1 = column(air.world(), core_of(air.world(), OURS));
    air.play(24);
    assert_eq!(air.told_of(EventKind::ReportTaken), 1);
}

/// Two machines out of touch that come to see the same cut: each says so once, for what it
/// saw, and neither again for what the other said.
#[test]
fn a_cut_heard_of_and_then_seen_is_seen_from_then_on() {
    let mut air = Air::telling(Says {
        stake: SayList::SILENT,
        units: at_once(&[What::CableCut]),
    });
    let other = another(&mut air, 90, Says::SILENT);
    let (post, near, out) = (air.post, air.near, air.out);
    assert!(air.runner.world_mut().lay_cable_directly(OURS, post, other));
    (air.held[0].1, air.held[1].1) = (air.off(33, 0), air.off(56, 0));
    air.next_beat();
    air.cut_the_cable(63);
    air.play(30);
    let held = |air: &Air, unit| {
        let news = air.world().unit_news(unit);
        let cut = news.iter().find(|news| news.kind == NewsKind::CableCut);
        cut.expect("it knows").medium
    };
    assert_eq!(
        [held(&air, near), held(&air, out)],
        [Medium::Radio, Medium::Told]
    );
    // Nearer, it sees for itself.
    air.held[0].1 = air.off(56, 2);
    for _ in 0..5 {
        air.next_beat();
    }
    assert_eq!([held(&air, near), held(&air, out)], [Medium::Told; 2]);
    let who: Vec<u32> = air.calls(OURS).iter().map(|call| call.1).collect();
    assert_eq!(who, [Air::raw(out), Air::raw(near)]);
    // At home it is a cut found, once, whoever brings it.
    air.events.clear();
    let home = column(air.world(), core_of(air.world(), OURS));
    for unit in 0..2 {
        air.held[unit].1 = home;
        air.play(24);
        assert_eq!(air.told_of(EventKind::CutFound), 1);
        assert_eq!(air.told_of(EventKind::ReportTaken), 0);
    }
}

/// Home told of a cut by radio is told of it once more as somebody brings that it was seen,
/// though that was seen first, and keeps what was seen.
#[test]
fn a_cut_reported_home_is_found_as_it_is_brought() {
    let mut air = Air::telling(Says {
        stake: SayList::SILENT,
        units: at_once(&[What::CableCut]),
    });
    let other = another(&mut air, 90, Says::SILENT);
    let (post, core) = (air.post, core_of(air.world(), OURS));
    for (one, far) in [(core, post), (post, other)] {
        assert!(air.runner.world_mut().lay_cable_directly(OURS, one, far));
    }
    (air.held[0].1, air.held[1].1) = (air.off(24, 0), air.off(47, 0));
    air.next_beat();
    air.events.clear();
    air.cut_the_cable(54);
    air.play(30);
    let told = [EventKind::ReportTaken, EventKind::CutFound];
    assert_eq!(told.map(|kind| air.told_of(kind)), [1, 0]);
    air.held[1].1 = air.off(24, 0);
    air.play(24);
    assert_eq!(told.map(|kind| air.told_of(kind)), [1, 1]);
    let news = air.world().beacon_news(post);
    let cut = news.iter().find(|news| news.kind == NewsKind::CableCut);
    assert_eq!(cut.expect("it knows").medium, Medium::Told);
}

/// A report says how long ago what it tells was seen, one taken by home and one brought
/// there, so a hit that waited for its beat is not told as one of now.
#[test]
fn a_report_says_how_old_it_is() {
    use pharmakos_sim::events::NewsLine;
    for brought in [false, true] {
        let mut air = Air::telling(Says {
            stake: SayList::SILENT,
            units: at_once(&[What::UnderAttack]),
        });
        if brought {
            (air.held[0].1, air.held[1].1) = (air.off(40, 0), air.off(60, 0));
        } else {
            let (core, post) = (core_of(air.world(), OURS), air.post);
            assert!(air.runner.world_mut().lay_cable_directly(OURS, core, post));
        }
        air.next_beat();
        let out = air.out;
        air.hit(DamageTarget::Unit(out), 1);
        air.play(14);
        // A second hit waits for the next beat.
        air.events.clear();
        air.hit(DamageTarget::Unit(out), 1);
        let hit = air.world().tick().raw();
        air.next_beat();
        air.play(14);
        if brought {
            air.held[0].1 = column(air.world(), core_of(air.world(), OURS));
            air.play(24);
        }
        let told: Vec<_> = (air.events.iter())
            .filter(|event| event.seat == Some(OURS) && event.kind == EventKind::ReportTaken)
            .collect();
        let [told] = told[..] else {
            panic!("one report: {told:?}");
        };
        let line = NewsLine::of_value(told.value).expect("a line's value");
        assert_eq!(line.detail, u32::from(What::UnderAttack.id()));
        let since = told.tick.raw() - hit;
        let ms = |ticks: u32| ticks * 50;
        assert!(since > 100, "it waited");
        assert!(
            (ms(since - 2)..=ms(since + 2)).contains(&line.carried_ms),
            "{line:?} {since}"
        );
    }
}

/// Home is told of no report that tells it nothing: a cut mended while the call of it was
/// on the air.
#[test]
fn a_report_of_a_cut_mended_since_is_none() {
    let mut mended_first = 0;
    for phase in 0..10 {
        let mut air = Air::telling(Says {
            stake: SayList::SILENT,
            units: at_once(&[What::CableCut]),
        });
        let other = another(&mut air, 90, Says::SILENT);
        let (post, core) = (air.post, core_of(air.world(), OURS));
        for (one, far) in [(core, post), (post, other)] {
            assert!(air.runner.world_mut().lay_cable_directly(OURS, one, far));
        }
        (air.held[0].1, air.held[1].1) = (air.off(24, 0), air.off(47, 0));
        air.next_beat();
        air.play(phase);
        air.events.clear();
        let cable = air.cut_the_cable(54);
        air.till_a_call();
        for (at, held) in cable {
            air.set_voxel(at, held);
        }
        // What is heard on the tick the ground is filled is heard before that.
        air.play(1);
        let heard = air.told_of(EventKind::ReportTaken);
        air.play(40);
        assert_eq!(air.told_of(EventKind::OwnCallKnown), 1, "it was read");
        assert_eq!(air.told_of(EventKind::ReportTaken), heard, "{phase}");
        mended_first += usize::from(heard == 0);
    }
    assert!(mended_first > 0);
}

/// A scout that sees our commander within an armed enemy's reach says so, and not where the
/// enemy's gun falls short.
#[test]
fn a_hunted_commander_is_told_by_radio() {
    for (off, hunted) in [(3, true), (9, false)] {
        let mut air = Air::new(&[What::CommanderHunted]);
        let world = air.world();
        let commander = world.commander_of(OURS).expect("a commander");
        let at = air.off(OUT + 12, 0);
        air.held.push((commander, at));
        air.play(8);
        assert_eq!(air.calls(OURS), []);
        air.stranger(UnitKind::Raider, OUT + 12 + off);
        air.play(8);
        let who: Vec<u32> = air.calls(OURS).iter().map(|call| call.1).collect();
        let says = [Air::raw(air.out)];
        assert_eq!(who, if hunted { &says[..] } else { &[] }, "{off} off");
    }
}

/// A Stake with nothing but what it tells at home takes nobody's turn.
#[test]
fn what_is_told_at_home_holds_up_no_call() {
    let mut air = Air::telling(Says {
        stake: listing(&[(What::UnderAttack, When::OnlyAtHome)]),
        units: at_once(&[What::UnderAttack]),
    });
    let (post, out) = (air.post, air.out);
    for beat in 1..=6 {
        air.next_beat();
        air.play(20);
        air.hit(DamageTarget::Beacon(post), 1);
        air.hit(DamageTarget::Unit(out), 1);
        air.play(3);
        assert_eq!(air.calls(OURS).len(), beat, "at once, on every beat");
    }
}

/// Of a cut-off group it is always the lowest id that speaks, whoever's turn a beat's
/// starting square would make it.
#[test]
fn the_lowest_id_speaks_for_its_group_on_every_beat() {
    let mut air = Air::telling(by_the_stake(&[What::UnderAttack]));
    // In a square before the post's, whose turn comes first from nearly every start.
    let other = another(&mut air, -40, by_the_stake(&[What::UnderAttack]));
    let post = air.post;
    assert!(air.runner.world_mut().lay_cable_directly(OURS, post, other));
    air.play(12);
    for _ in 0..8 {
        air.next_beat();
        air.hit(DamageTarget::Beacon(other), 1);
        air.play(12);
    }
    let who: Vec<u32> = air.calls(OURS).iter().map(|call| call.1).collect();
    assert_eq!(who, [AssetId::of_beacon(post).unwrap().raw(); 8]);
}

/// Nobody speaks until a list says so, whatever it sees.
#[test]
fn silence_is_the_default() {
    let mut air = Air::telling(Says::SILENT);
    let enemy = air.stranger(UnitKind::Scout, 62);
    air.play(700);
    assert_eq!(air.calls(OURS), []);
    assert_eq!(air.told(enemy), None);
    assert!(air.save().voices.board.is_empty());

    // Nor by what is told only at home.
    let units = listing(&[(What::EnemyNear, When::OnlyAtHome)]);
    let mut air = Air::telling(Says {
        stake: units,
        units,
    });
    air.stranger(UnitKind::Scout, 62);
    air.play(700);
    assert_eq!(air.calls(OURS), []);
}

/// A Stake in touch with its core says nothing, and cut off it does.
#[test]
fn a_cabled_stake_says_nothing() {
    let mut air = Air::telling(Says {
        stake: at_once(&[What::UnderAttack]),
        units: SayList::SILENT,
    });
    let core = core_of(air.world(), OURS);
    let post = air.post;
    assert!(air.runner.world_mut().lay_cable_directly(OURS, core, post));
    air.play(1);
    air.hit(DamageTarget::Beacon(post), 1);
    air.play(20);
    assert_eq!(air.calls(OURS), []);

    let mut alone = Air::telling(Says {
        stake: at_once(&[What::UnderAttack]),
        units: SayList::SILENT,
    });
    let post = alone.post;
    alone.hit(DamageTarget::Beacon(post), 1);
    alone.play(2);
    let asset = AssetId::of_beacon(post).unwrap().raw();
    assert_eq!(alone.calls(OURS).len(), 1);
    assert_eq!(alone.calls(OURS)[0].1, asset);
}

/// A call goes on the running beat where that is fresh, and where it is used waits for the
/// next that is.
#[test]
fn a_word_goes_on_the_running_beat_if_it_is_fresh() {
    let mut air = Air::new(&[What::UnderAttack]);
    air.next_beat();
    air.play(100);
    let out = air.out;
    air.hit(DamageTarget::Unit(out), 1);
    air.play(1);
    let said = air.now();
    // Struck again on the same beat, it has more to say, and waits.
    air.play(5);
    air.hit(DamageTarget::Unit(out), 1);
    air.play(BEAT_TICKS - 1 - air.now() % BEAT_TICKS);
    assert_eq!(air.calls(OURS).len(), 1, "once a beat");
    let first = air.calls(OURS)[0].0;
    assert!(first == said || first == said + 1, "{first}, {said}");
    air.play(2);
    let calls = air.calls(OURS);
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[1].0 % BEAT_TICKS, 0, "as the beat turns");
}

/// A beat used by the page comes round, and is waited past.
#[test]
fn a_used_beat_waits_for_the_next_fresh_one() {
    let mut air = Air::new(&[What::UnderAttack]);
    air.next_beat();
    let out = air.out;
    // Somebody it heard used this beat.
    let row = air.world().units().row_of(out).unwrap().index();
    let mut save = air.save();
    let beat = Beat::at(Tick::new(air.now() + 1), rules().radio().beat).on(PageLength::Sixteen);
    let mut marked = false;
    for copy in &mut save.on_the_air.copies {
        if usize::try_from(copy.0).unwrap() == row {
            copy.4 |= 1 << beat.raw();
            marked = true;
        }
    }
    assert!(marked);
    save.restore_into(air.runner.world_mut()).expect("it loads");
    air.hit(DamageTarget::Unit(out), 1);
    air.play(190);
    assert_eq!(air.calls(OURS), []);
    air.next_beat();
    let turn = air.now();
    air.play(3);
    let calls = air.calls(OURS);
    assert_eq!(calls.len(), 1, "the hit waited");
    assert!((turn..turn + 3).contains(&calls[0].0));
}

/// With no beat left a set is mute, and keyed again it speaks.
#[test]
fn a_spent_page_is_mute() {
    let mut air = Air::new(&[What::EnemyNear]);
    air.play(1);
    let mut save = air.save();
    for copy in &mut save.on_the_air.copies {
        copy.4 = 0xFFFF;
    }
    save.restore_into(air.runner.world_mut()).expect("it loads");
    air.stranger(UnitKind::Scout, 62);
    air.play(900);
    assert_eq!(air.calls(OURS), []);
    let post = air.post;
    air.runner
        .world_mut()
        .put_on_the_air(post, PageLength::ThirtyTwo)
        .expect("keyed");
    let (field, home) = (air.held[1].1, air.off(0, 0));
    air.held[1].1 = home;
    air.play(8);
    air.held[1].1 = field;
    air.play(12);
    assert_eq!(air.calls(OURS).len(), 1);
}

/// Every set of a seat has news on one tick: one speaks on each.
#[test]
fn one_call_a_seat_a_tick() {
    let mut air = Air::new(&[What::UnderAttack]);
    let (post, at) = (air.post, air.off(0, 0));
    let more: Vec<UnitId> = (0..3)
        .map(|_| air.unit(OURS, post, UnitKind::Scout, at))
        .collect();
    for unit in &more {
        air.held.push((*unit, at));
    }
    air.play(8);
    air.next_beat();
    for (n, unit) in more.iter().enumerate() {
        let n = i32::try_from(n).unwrap();
        let place = air.off(OUT, 4 * n - 4);
        air.held
            .iter_mut()
            .find(|(held, _)| held == unit)
            .unwrap()
            .1 = place;
    }
    air.play(6);
    for unit in &more {
        air.hit(DamageTarget::Unit(*unit), 1);
    }
    air.play(12);
    let row = air.world().beacons().row_of(post).unwrap().index();
    assert!(!air.world().beacons().dormant()[row], "the post is lit");
    let ticks: Vec<u32> = air.calls(OURS).iter().map(|call| call.0).collect();
    assert_eq!(ticks.len(), 3, "{ticks:?}");
    assert!(
        ticks.windows(2).all(|two| two[0] + 1 == two[1]),
        "{ticks:?}"
    );
}

/// A voice of our own side's that nobody knows for it is a stranger's: and one a machine
/// of ours made is known once it comes in.
#[test]
fn an_own_voice_is_dropped_by_the_marks_of_its_square_and_tick() {
    let mut air = Air::new(&[What::UnderAttack]);
    air.next_beat();
    // Thirty voxels from the listener, where it is faint.
    let far = air.off(NEAR + 30, 0);
    air.held[1].1 = far;
    air.play(1);
    let out = air.out;
    air.hit(DamageTarget::Unit(out), 1);
    air.play(14);
    let rows = Air::voices(air.world().beacon_heard(air.post));
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].strength, Strength::Faint);
    assert_eq!(rows[0].sounds_like, SoundKind::Voice, "no kind");
    // The speaker never hears itself.
    assert_eq!(Air::voices(air.world().unit_heard(out)), []);
    // It comes in, and the Stake knows that one.
    let home = air.off(0, 0);
    air.held[1].1 = home;
    air.play(10);
    assert_eq!(Air::voices(air.world().beacon_heard(air.post)), []);
}

/// A stranger's voice: a patch and, heard clearly, a kind of set. No row goes anywhere
/// gunfire's does, and a feed names one square where it is a place.
#[test]
fn a_strangers_voice_is_only_heard() {
    let mut air = Air::new(&[]);
    let core = core_of(air.world(), THEIRS);
    let at = column(air.world(), core);
    let speaker = air.unit(THEIRS, core, UnitKind::Scout, at);
    let world = air.runner.world_mut();
    for press in [Press::Vouch, Press::Commission] {
        world.press_directly(core, press);
    }
    world
        .put_on_the_air(core, PageLength::Sixteen)
        .expect("keyed");
    let says = Says {
        stake: SayList::SILENT,
        units: at_once(&[What::UnderAttack]),
    };
    world.set_say_directly(core, says).expect("its lists");
    air.held.push((speaker, at));
    air.play(8);
    air.held[2].1 = air.off(OUT, 0);
    air.play(1);
    air.play(6);
    let gun = AssetId::of_beacon(core_of(air.world(), OURS)).unwrap();
    air.runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Unit(speaker),
            amount: Damage::new(1).unwrap(),
            by: OURS,
            source: Some(gun),
        })
        .unwrap();
    air.play(14);
    let rows = Air::voices(air.world().beacon_heard(air.post));
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].strength >= Strength::Clear);
    assert_eq!(rows[0].sounds_like, SoundKind::Scout);
    assert_eq!(air.calls(OURS), []);
    let ours = |event: &&Event| event.seat == Some(OURS);
    let told: Vec<EventKind> = air.events.iter().filter(ours).map(|it| it.kind).collect();
    for kind in [EventKind::ReportTaken, EventKind::OwnCallKnown] {
        assert!(!told.contains(&kind), "{told:?}");
    }
}

/// What every tick of a busy air writes is a save that loads, and goes on the same.
#[test]
fn every_save_of_a_busy_air_loads() {
    let mut air = Air::telling(Says {
        stake: at_once(&[What::UnderAttack, What::EnemyNear]),
        units: at_once(&[What::EnemyNear, What::UnderAttack, What::CommanderHunted]),
    });
    air.stranger(UnitKind::Scout, 62);
    let mut loaded = world_of(600_000);
    let mut boards = 0;
    for tick in 0..640 {
        if tick % 37 == 0 {
            let (post, out) = (air.post, air.out);
            air.hit(DamageTarget::Beacon(post), 1);
            air.hit(DamageTarget::Unit(out), 1);
        }
        if tick % 90 == 0 {
            let at = air.off(if tick % 180 == 0 { 0 } else { OUT }, 0);
            air.held[1].1 = at;
        }
        air.play(1);
        // Every tick with a voice on the board, and each fifth of the rest.
        if air.world().voices().on_the_board() == 0 && tick % 5 != 0 {
            continue;
        }
        let save = air.save();
        boards += u32::from(!save.voices.board.is_empty());
        assert_eq!(save.restore_into(&mut loaded), Ok(()), "at {}", save.tick);
        assert_eq!(loaded.voices(), air.world().voices(), "at {}", save.tick);
        assert_eq!(loaded.state_hash(), air.world().state_hash());
    }
    assert!(boards > 20, "{boards}");
}

/// Another Stake of ours, on the air and out of touch, `across` voxels from the post.
fn another(air: &mut Air, across: i32, says: Says) -> BeaconId {
    let at = air.off(across, 0);
    let other = posted(&mut air.runner, OURS, at);
    let world = air.runner.world_mut();
    world
        .put_on_the_air(other, PageLength::Sixteen)
        .expect("keyed");
    world.set_say_directly(other, says).expect("its lists");
    other
}

fn by_the_stake(what: &[What]) -> Says {
    Says {
        stake: at_once(what),
        units: SayList::SILENT,
    }
}

/// A dark Stake's set is off, and so are its machines'.
#[test]
fn a_dark_stake_says_and_hears_nothing() {
    for dark in [false, true] {
        let mut air = Air::telling(Says {
            stake: at_once(&[What::UnderAttack]),
            units: at_once(&[What::UnderAttack]),
        });
        let speaker = air.speaking_stranger(OUT);
        let (post, out) = (air.post, air.out);
        air.hit(DamageTarget::Beacon(post), 1);
        air.hit(DamageTarget::Unit(out), 1);
        air.hit_by(OURS, DamageTarget::Unit(speaker));
        for _ in 0..14 {
            air.runner.world_mut().set_dormant(post, dark);
            air.play(1);
        }
        let heard = Air::voices(air.world().beacon_heard(post)).len();
        // The Stake's own call has used the beat its machine's is on: heard, and not read.
        assert_eq!(heard, if dark { 0 } else { 2 });
        assert_eq!(air.calls(OURS).len(), if dark { 0 } else { 2 });
        assert_eq!(air.calls(THEIRS).len(), 1, "a stranger spoke");
    }
}

/// A Stake that was dark as something was said is never asked of it, though the voice is
/// still on the air as its lights come on.
#[test]
fn a_stake_dark_and_lit_again_hears_nothing_said_meanwhile() {
    let mut air = Air::new(&[]);
    let speaker = air.speaking_stranger(OUT);
    // Nobody else of ours hears for it.
    let home = air.off(0, 0);
    air.held[0].1 = home;
    air.held[1].1 = home;
    air.play(10);
    let post = air.post;
    air.hit_by(OURS, DamageTarget::Unit(speaker));
    let mut lit_while_it_waits = false;
    for _ in 0..20 {
        let called = !air.calls(THEIRS).is_empty();
        if called && !lit_while_it_waits {
            lit_while_it_waits = air.world().voices().on_the_board() > 0;
            assert!(lit_while_it_waits, "the voice is on the board");
        }
        air.runner.world_mut().set_dormant(post, !called);
        air.play(1);
    }
    assert!(lit_while_it_waits);
    assert_eq!(Air::voices(air.world().beacon_heard(post)), []);
}

/// Two Stakes joined by cable and cut off from home speak as one: the lower id, by its own
/// list, for both.
#[test]
fn one_stake_speaks_for_a_cut_off_group() {
    let mut air = Air::telling(by_the_stake(&[What::UnderAttack]));
    let other = another(&mut air, 12, by_the_stake(&[What::UnderAttack]));
    let post = air.post;
    assert!(air.runner.world_mut().lay_cable_directly(OURS, post, other));
    air.play(12);
    assert!(post < other);
    air.hit(DamageTarget::Beacon(other), 1);
    air.play(12);
    let raw = |stake| AssetId::of_beacon(stake).unwrap().raw();
    let who: Vec<u32> = air.calls(OURS).iter().map(|call| call.1).collect();
    assert_eq!(who, [raw(post)], "hit on the other, told by the first");
    // With the first dark, the next speaks.
    air.next_beat();
    air.runner.world_mut().set_dormant(post, true);
    air.hit(DamageTarget::Beacon(other), 1);
    for _ in 0..12 {
        air.runner.world_mut().set_dormant(post, true);
        air.play(1);
    }
    let who: Vec<u32> = air.calls(OURS).iter().map(|call| call.1).collect();
    assert_eq!(who, [raw(post), raw(other)]);
}

/// Two of one Stake's machines call on one beat of its page: the first is read, and the
/// second, whose beat is used by then, is only heard.
#[test]
fn two_on_one_beat_and_the_first_is_read() {
    let mut air = Air::new(&[What::EnemyNear, What::UnderAttack]);
    let more = air.crowd(1, OUT)[0];
    air.next_beat();
    let out = air.out;
    air.hit(DamageTarget::Unit(out), 1);
    air.hit(DamageTarget::Unit(more), 1);
    air.play(14);
    let calls = air.calls(OURS);
    assert_eq!(calls.len(), 2, "{calls:?}");
    let rows = Air::voices(air.world().beacon_heard(air.post));
    assert_eq!(rows.len(), 1, "one is read: {rows:?}");
    assert_eq!(rows[0].first, calls[1].0, "and it is the first");
}

/// A Stake keyed again reads the page it gave out before.
#[test]
fn keying_a_stake_again_deafens_nobody() {
    let mut air = Air::new(&[What::EnemyNear]);
    air.next_beat();
    let post = air.post;
    air.runner
        .world_mut()
        .put_on_the_air(post, PageLength::ThirtyTwo)
        .expect("keyed again");
    let enemy = air.stranger(UnitKind::Scout, 62);
    air.play(20);
    assert_eq!(air.calls(OURS).len(), 1);
    assert!(air.told(enemy).expect("told").is_by_radio());
}

/// A set that hears its page spoken on takes that beat for used: of a crowd standing
/// together, those who have not spoken by then wait for the next.
#[test]
fn a_crowd_in_earshot_shares_a_beat() {
    let mut air = Air::crowded(Says {
        stake: SayList::SILENT,
        units: at_once(&[What::UnderAttack]),
    });
    let crowd = air.crowd(30, OUT);
    air.next_beat();
    for unit in &crowd {
        air.hit(DamageTarget::Unit(*unit), 1);
    }
    air.play(BEAT_TICKS - 1);
    let calls = air.calls(OURS);
    assert!((2..crowd.len()).contains(&calls.len()), "{calls:?}");
    let round = u32::try_from(calls.len()).unwrap();
    assert!(
        calls.last().unwrap().0 < calls[0].0 + round + 10,
        "{calls:?}"
    );
}

/// Sets out of earshot of each other, all with news on one tick, have all said it within
/// ten seconds, one a tick, and the other side's one set is not held up by them. Every
/// tick's save loads on the way, its fullest board's among them.
#[test]
fn the_whole_burst_is_said_within_ten_seconds() {
    const CROWD: i32 = 24;
    let mut air = Air::crowded(Says {
        stake: SayList::SILENT,
        units: at_once(&[What::UnderAttack]),
    });
    let crowd = air.crowd(CROWD, OUT);
    let first = air.held.len() - crowd.len();
    let [x, y] = air.off(0, 0);
    for n in 0..CROWD {
        let place = [x - 60 + 26 * (n % 8), y + 40 + 30 * n.div_euclid(8)];
        air.held[first + usize::try_from(n).unwrap()].1 = place;
    }
    let stranger = air.speaking_stranger(OUT + 8);
    air.next_beat();
    for unit in &crowd {
        air.hit(DamageTarget::Unit(*unit), 1);
    }
    air.hit_by(OURS, DamageTarget::Unit(stranger));
    let begun = air.now();
    let mut loaded = world_with(rules_for_a_crowd(), 2, 600_000);
    let mut fullest = 0;
    for _ in 0..200 {
        air.play(1);
        let board = air.world().voices().on_the_board();
        if board > fullest {
            fullest = board;
            assert_eq!(air.save().restore_into(&mut loaded), Ok(()));
            assert_eq!(loaded.state_hash(), air.world().state_hash());
        }
    }
    let ticks: Vec<u32> = air.calls(OURS).iter().map(|call| call.0).collect();
    assert_eq!(ticks.len(), crowd.len());
    assert!(
        ticks.windows(2).all(|two| two[0] + 1 == two[1]),
        "{ticks:?}"
    );
    assert!(ticks[0] <= begun + 2);
    let theirs = air.calls(THEIRS);
    assert_eq!(theirs.len(), 1);
    assert!(theirs[0].0 <= begun + 2, "ours did not delay it");
    assert!(fullest > 2);
    // And the air page has every one of them.
    let save = air.save();
    assert!(save.voices.waiting.is_empty(), "all counted");
    let ours: u32 = save
        .voices
        .counts
        .iter()
        .filter(|row| row.0 == 0)
        .map(|row| row.2)
        .sum();
    assert_eq!(ours, u32::try_from(crowd.len()).unwrap());
    assert!(
        save.voices
            .counts
            .iter()
            .all(|row| row.4 == 0 && row.5 == 0)
    );
}

/// A crowd out of earshot of each other has something to say at the end of a beat, and
/// again as the next begins: no voice makes way, and the fullest tick is a save that loads.
#[test]
fn two_bursts_that_meet_fit_the_board() {
    const CROWD: i32 = 24;
    let mut air = Air::crowded(Says {
        stake: SayList::SILENT,
        units: at_once(&[What::UnderAttack]),
    });
    let crowd = air.crowd(CROWD, OUT);
    let first = air.held.len() - crowd.len();
    let [x, y] = air.off(0, 0);
    for n in 0..CROWD {
        let place = [x - 60 + 26 * (n % 8), y + 40 + 30 * n.div_euclid(8)];
        air.held[first + usize::try_from(n).unwrap()].1 = place;
    }
    air.next_beat();
    let before = u32::try_from(CROWD).unwrap();
    air.play(BEAT_TICKS - before - 6);
    for unit in &crowd {
        air.hit(DamageTarget::Unit(*unit), 1);
    }
    let mut loaded = world_with(rules_for_a_crowd(), 2, 600_000);
    let mut fullest = 0;
    for tick in 0..3 * before {
        if tick == before + 4 {
            for unit in &crowd {
                air.hit(DamageTarget::Unit(*unit), 1);
            }
        }
        air.play(1);
        let board = air.world().voices().on_the_board();
        if board > fullest {
            fullest = board;
            assert_eq!(air.save().restore_into(&mut loaded), Ok(()));
            assert_eq!(loaded.state_hash(), air.world().state_hash());
        }
    }
    assert_eq!(air.calls(OURS).len(), 2 * crowd.len());
    assert_eq!(air.world().voices_unasked(), 0);
    assert!(fullest > 2);
}

/// Of two scouts that stand alike by a speaker, the one fielded after it spoke hears
/// nothing of it.
#[test]
fn a_new_unit_hears_nothing_said_before_it_stood() {
    let mut air = Air::new(&[]);
    let speaker = air.speaking_stranger(OUT + 30);
    let (post, place) = (air.post, air.off(OUT + 20, 0));
    let before = air.unit(OURS, post, UnitKind::Scout, place);
    air.held.push((before, place));
    air.next_beat();
    air.hit_by(OURS, DamageTarget::Unit(speaker));
    while air.calls(THEIRS).is_empty() {
        air.play(1);
    }
    assert!(air.world().voices().on_the_board() > 0, "still waited for");
    let after = air.unit(OURS, post, UnitKind::Scout, place);
    air.held.push((after, place));
    air.play(12);
    let heard = |unit| Air::voices(air.world().unit_heard(unit)).len();
    assert_eq!([heard(before), heard(after)], [1, 0]);
}

/// Home is told of its own call only once the machine that made it is in touch.
#[test]
fn an_own_voice_out_of_touch_has_no_label() {
    let mut air = Air::new(&[What::UnderAttack]);
    air.next_beat();
    let out = air.out;
    air.hit(DamageTarget::Unit(out), 1);
    air.play(30);
    let known = |air: &Air| {
        let told = air
            .events
            .iter()
            .filter(|event| event.seat == Some(OURS) && event.kind == EventKind::OwnCallKnown);
        let log = air.world().voices().log_of(OURS.raw());
        (
            told.count(),
            log.iter().filter(|call| call.told.is_some()).count(),
        )
    };
    assert_eq!(air.calls(OURS).len(), 1);
    assert_eq!(known(&air), (0, 0), "the post knows, and home does not");
    let (core, post) = (core_of(air.world(), OURS), air.post);
    assert!(air.runner.world_mut().lay_cable_directly(OURS, core, post));
    air.play(3);
    assert_eq!(known(&air), (0, 0), "who made it is still out");
    let post = air.off(0, 0);
    air.held[1].1 = post;
    air.play(8);
    assert_eq!(known(&air), (1, 1));
}

/// A listener cannot tell how loud a voice was, so its patch has no end: gunfire's stops at
/// the disc gunfire is heard in.
#[test]
fn a_voice_has_no_disc() {
    let mut air = Air::new(&[]);
    let speaker = air.speaking_stranger(NEAR + 30);
    air.hit_by(OURS, DamageTarget::Unit(speaker));
    air.play(14);
    let rows = Air::voices(air.world().beacon_heard(air.post));
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].strength, Strength::Faint);
    let grid = air.world().rules().squares();
    let [x, y] = air.off(0, 0);
    let heard_to = 2 * i32::from(rules().radio().murmur.voxels()) + NEAR;
    let patch = rows[0].patch;
    let [from_x, from_y] = air.off(NEAR + 30, 0).map(|at| i16::try_from(at).unwrap());
    let source = grid.square_at(from_x, from_y).expect("on the map");
    assert!(patch.holds(source));
    let farthest = Square::all()
        .filter(|square| patch.holds(*square))
        .map(|square| {
            let (to_x, to_y) = grid.middle(square);
            (to_x - x).abs().max((to_y - y).abs())
        })
        .max();
    assert!(farthest > Some(heard_to), "{farthest:?}, {heard_to}");
}

/// The same call by either of two enemies leaves the listener the same rows and the same
/// feed.
#[test]
fn who_spoke_changes_nothing() {
    let heard = |speaks: usize| {
        let mut runner = Runner::new(world_with(rules_for_a_crowd(), 3, 600_000)).unwrap();
        runner.begin_push().unwrap();
        let [x, y] = middle(runner.world());
        let post = posted(&mut runner, OURS, [x, y]);
        let world = runner.world_mut();
        world.put_on_the_air(post, PageLength::Sixteen).unwrap();
        let enemies = [SeatId::new(1), SeatId::new(2)];
        let cores = enemies.map(|seat| core_of(runner.world(), seat));
        let units = [0, 1].map(|n| {
            let world = runner.world_mut();
            for press in [Press::Vouch, Press::Commission] {
                world.press_directly(cores[n], press);
            }
            world.put_on_the_air(cores[n], PageLength::Sixteen).unwrap();
            world
                .set_say_directly(
                    cores[n],
                    Says {
                        stake: SayList::SILENT,
                        units: at_once(&[What::UnderAttack]),
                    },
                )
                .unwrap();
            let at = column(world, cores[n]);
            let at = stand(world, at);
            world
                .field_unit(enemies[n], cores[n], UnitKind::Scout, at)
                .unwrap()
        });
        let mut events = Vec::new();
        let mut play = |runner: &mut Runner, ticks: u32, place: Option<[i32; 2]>| {
            for _ in 0..ticks {
                for (n, unit) in units.iter().enumerate() {
                    let at = match place {
                        Some(place) if n == speaks => place,
                        _ => column(runner.world(), cores[n]),
                    };
                    let at = stand(runner.world(), at);
                    assert!(runner.world_mut().place_unit_directly(*unit, at));
                }
                runner.step().unwrap().unwrap();
                let ours = runner
                    .events()
                    .iter()
                    .filter(|event| event.seat == Some(OURS));
                events.extend(ours.copied());
                runner.clear_events();
            }
        };
        play(&mut runner, 8, None);
        play(&mut runner, 7, Some([x + OUT, y]));
        let gun = AssetId::of_beacon(core_of(runner.world(), OURS)).unwrap();
        runner
            .world_mut()
            .request_damage(DamageOrder {
                target: DamageTarget::Unit(units[speaks]),
                amount: Damage::new(1).unwrap(),
                by: OURS,
                source: Some(gun),
            })
            .unwrap();
        play(&mut runner, 14, Some([x + OUT, y]));
        assert_eq!(
            runner.world().voices().log_of(enemies[speaks].raw()).len(),
            1
        );
        let rows = Air::voices(runner.world().beacon_heard(post));
        assert_eq!(rows.len(), 1);
        (rows, events)
    };
    assert_eq!(heard(0), heard(1));
}

/// Two rivals speak on one tick, and then each from where the other did: what we hear is the
/// same, the hidden numbers their rows go by included.
#[test]
fn of_two_on_one_tick_nothing_says_whose_is_which() {
    let heard = |swapped: bool| {
        let mut runner = Runner::new(world_with(rules_for_a_crowd(), 3, 600_000)).unwrap();
        runner.begin_push().unwrap();
        let [x, y] = middle(runner.world());
        let post = posted(&mut runner, OURS, [x, y]);
        let world = runner.world_mut();
        world.put_on_the_air(post, PageLength::Sixteen).unwrap();
        let places = [[x + 4, y], [x + OUT, y]];
        let units = [1, 2].map(|seat| {
            let world = runner.world_mut();
            let seat = SeatId::new(seat);
            let core = core_of(world, seat);
            for press in [Press::Vouch, Press::Commission] {
                world.press_directly(core, press);
            }
            world.put_on_the_air(core, PageLength::Sixteen).unwrap();
            let says = Says {
                stake: SayList::SILENT,
                units: at_once(&[What::UnderAttack]),
            };
            world.set_say_directly(core, says).unwrap();
            let home = column(world, core);
            let unit = world
                .field_unit(seat, core, UnitKind::Scout, stand(world, home))
                .unwrap();
            let first = usize::from(seat.raw()) - 1;
            (unit, home, places[if swapped { 1 - first } else { first }])
        });
        let play = |runner: &mut Runner, ticks: u32, out: bool| {
            for _ in 0..ticks {
                for (unit, home, place) in units {
                    let at = stand(runner.world(), if out { place } else { home });
                    assert!(runner.world_mut().place_unit_directly(unit, at));
                }
                runner.step().unwrap().unwrap();
                runner.clear_events();
            }
        };
        play(&mut runner, 8, false);
        play(&mut runner, 7, true);
        let gun = AssetId::of_beacon(core_of(runner.world(), OURS)).unwrap();
        for (unit, _, _) in units {
            runner
                .world_mut()
                .request_damage(DamageOrder {
                    target: DamageTarget::Unit(unit),
                    amount: Damage::new(1).unwrap(),
                    by: OURS,
                    source: Some(gun),
                })
                .unwrap();
        }
        play(&mut runner, 14, true);
        let calls = [1, 2].map(|seat| runner.world().voices().log_of(seat).to_vec());
        assert_eq!([calls[0].len(), calls[1].len()], [1, 1]);
        assert_eq!(calls[0][0].tick, calls[1][0].tick, "on one tick");
        let rows = Air::voices(runner.world().beacon_heard(post));
        assert_eq!(rows.len(), 2);
        rows
    };
    assert_eq!(heard(false), heard(true));
}

/// Whose turn comes first is drawn anew for every beat: of two that always have something to
/// say, it is not always the same one.
#[test]
fn the_first_turn_is_not_always_one_sets() {
    let mut air = Air::telling(by_the_stake(&[What::UnderAttack]));
    // Half the map to the north, so a fair share of the beats begin between the two.
    let at = {
        let [x, y] = air.off(0, 0);
        let size = air.world().surface().size()[1];
        [x, if 2 * y > size { y - 90 } else { y + 90 }]
    };
    let other = posted(&mut air.runner, OURS, at);
    let world = air.runner.world_mut();
    world.put_on_the_air(other, PageLength::Sixteen).unwrap();
    let says = by_the_stake(&[What::UnderAttack]);
    world.set_say_directly(other, says).unwrap();
    let post = air.post;
    let mut first = Vec::new();
    for _ in 0..12 {
        air.next_beat();
        air.play(2);
        let before = air.calls(OURS).len();
        air.hit(DamageTarget::Beacon(post), 1);
        air.hit(DamageTarget::Beacon(other), 1);
        air.play(4);
        let calls = air.calls(OURS);
        assert_eq!(calls.len(), before + 2, "both speak, one after the other");
        first.push(calls[before].1);
    }
    for stake in [post, other] {
        assert!(first.contains(&AssetId::of_beacon(stake).unwrap().raw()));
    }
}

/// A Stake that heard of a cut by radio does not say so itself.
#[test]
fn a_cut_told_by_radio_is_not_passed_on() {
    let mut air = Air::telling(Says {
        stake: at_once(&[What::CableCut]),
        units: at_once(&[What::CableCut]),
    });
    let other = another(&mut air, 90, Says::SILENT);
    let (post, out) = (air.post, air.out);
    assert!(air.runner.world_mut().lay_cable_directly(OURS, post, other));
    (air.held[0].1, air.held[1].1) = (air.off(24, 0), air.off(47, 0));
    air.next_beat();
    air.cut_the_cable(54);
    air.play(30);
    let news = air.world().beacon_news(post);
    assert!(news.iter().any(|news| news.medium == Medium::Radio));
    air.next_beat();
    air.play(40);
    let who: Vec<u32> = air.calls(OURS).iter().map(|call| call.1).collect();
    assert_eq!(who, [Air::raw(out)]);
}

/// What a Stake may say falls with it.
#[test]
fn a_stake_that_falls_says_nothing_more() {
    let mut air = Air::telling(Says::SILENT);
    let core = core_of(air.world(), OURS);
    let world = air.runner.world_mut();
    // A core keeps its row for the whole match.
    let says = by_the_stake(&[What::UnderAttack]);
    world.set_say_directly(core, says).expect("its lists");
    let row = world.beacons().row_of(core).expect("a core").index();
    assert_eq!(world.beacons().says()[row], says);
    air.hit(DamageTarget::Beacon(core), 1_000_000);
    air.play(2);
    assert!(!air.world().beacons().hit_points()[row].is_alive());
    assert_eq!(air.world().beacons().says()[row], Says::SILENT);
}

/// No rule can ask who truly spoke: the field is the board's own file's, which keeps and
/// hashes it, and neither `Debug` shows it.
#[test]
fn the_true_sender_is_read_by_no_rule() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/voices.rs");
    let text = std::fs::read_to_string(file).expect("the board's file");
    let fields: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("sender: Speaker,"))
        .collect();
    assert_eq!(
        fields, ["    sender: Speaker,"; 2],
        "private, of a voice and of the log"
    );
    let code = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"));
    let reads: Vec<&str> = code
        .filter(|line| line.contains(".sender"))
        .map(str::trim)
        .collect();
    let hashed = "for who in [self.sender, self.claimed] {";
    assert!(reads.contains(&hashed), "{reads:?}");
    assert!(text.contains("finish_non_exhaustive"));
}

/// What came by radio is so wherever it goes: to a Stake joined by cable, and on both
/// sides of a cut; and it is confirmed once one of them sees the thing.
#[test]
fn the_medium_outlives_every_merge_cut_and_join() {
    let mut air = Air::new(&[What::EnemyNear]);
    air.next_beat();
    let enemy = air.stranger(UnitKind::Scout, 62);
    air.play(16);
    assert!(air.told(enemy).expect("told").is_by_radio());
    // It is gone home, where nobody's own eyes find it again.
    let theirs = column(air.world(), core_of(air.world(), THEIRS));
    air.held.last_mut().unwrap().1 = theirs;
    let post = air.post;
    // On the far side, so no scout that saw it comes into its reach.
    let other = another(&mut air, -12, Says::default());
    let word = |air: &Air, stake: BeaconId| {
        let looks = air.world().picture_looks(stake);
        looks.into_iter().find(|look| look.asset == enemy)
    };
    assert_eq!(word(&air, other), None);
    assert!(air.runner.world_mut().lay_cable_directly(OURS, post, other));
    air.play(12);
    let [here, there] = [post, other].map(|stake| word(&air, stake));
    assert!(there.expect("joined").is_by_radio(), "{here:?} {there:?}");
    let [a, b] = [column(air.world(), post), column(air.world(), other)];
    let between = [i32::midpoint(a[0], b[0]), a[1]];
    let top = stand(air.world(), between)[2].floor_voxels();
    for z in top - 5..=top + 1 {
        let at = [between[0], between[1], z];
        let edit = VoxelEdit::Set {
            at,
            material: Material::AIR,
            by: None,
        };
        air.runner
            .world_mut()
            .request_voxel_edit(edit)
            .expect("dug");
    }
    air.play(12);
    for stake in [post, other] {
        assert!(word(&air, stake).expect("kept").is_by_radio());
    }
}

/// A list of a save spoilt, and the refusal that names it.
type Spoil = (&'static str, fn(&mut pharmakos_sim::voices::VoicesFile));

static SPOILS: &[Spoil] = &[
    ("voice_board", |it| it.board.swap(0, 1)),
    ("voice_board", |it| {
        it.board[0].tick = it.board[1].tick + 1_000;
    }),
    ("voice_board", |it| {
        it.board[0].tick = it.board[1].tick - 300;
    }),
    ("voice_board", |it| it.board[0].tick = it.board[1].tick),
    ("voice_board", |it| it.board[1].number = it.board[0].number),
    ("voice_board", |it| it.board[1].number = u32::MAX),
    ("voice_board", |it| it.board[0].claimed.1 += 1),
    ("voice_board", |it| it.board[0].sender.0 = 1),
    ("voice_board", |it| {
        (it.board[0].sender, it.board[0].claimed) = ((7, 1), (7, 1));
    }),
    ("voice_board", |it| {
        (it.board[1].sender, it.board[1].claimed) = (it.board[0].sender, it.board[0].claimed);
    }),
    ("voice_board", |it| it.board[0].kinds = (250, 250)),
    ("voice_board", |it| {
        it.board[0].kinds = (SoundKind::Voice.id(), SoundKind::Voice.id());
    }),
    ("voice_board", |it| it.board[0].page.1 = 0),
    ("voice_board", |it| it.board[0].page.2 = 17),
    ("voice_board", |it| it.board[0].place = [-1, 0, 0]),
    ("voice_board", |it| it.board[0].loudness = 0),
    ("voice_board", |it| it.board[0].items.clear()),
    ("voice_board", |it| {
        it.board[0].items = vec![it.board[0].items[0]; 6];
    }),
    ("voice_board", |it| it.board[0].items[0].0 = 9),
    ("voice_board", |it| it.board[0].items[0].5 = u32::MAX),
    // A Stake's own set is no unit's, and no Stake of ours was raised or keyed so often.
    ("voice_board", |it| {
        it.board[0].kinds = (SoundKind::Scout.id(), SoundKind::Scout.id());
    }),
    ("voice_board", |it| it.board[0].page.0 = 9),
    ("voice_board", |it| it.board[0].page.0 = 1),
    ("voice_board", |it| it.board[0].page.1 += 1),
    ("voice_board", |it| it.board[0].page.2 = 32),
    ("voice_board", |it| it.board[0].known[1] = 1 << 63),
    ("voice_board", |it| it.board[0].said = 1 << 5),
    ("voice_listeners", |it| {
        it.listeners.pop();
    }),
    ("voice_listeners", |it| it.listeners[0].0 = u32::MAX),
    ("voice_listeners", |it| it.listeners[0].1 = Some(u32::MAX)),
    ("voice_listeners", |it| {
        it.listeners[0] = (it.board[1].tick, Some(it.board[0].number));
    }),
    ("voice_listeners", |it| it.board.clear()),
    ("voice_stake_since", |it| it.stake_since.reverse()),
    ("voice_stake_since", |it| it.stake_since[0].1 = u32::MAX),
    ("voice_stake_since", |it| it.stake_since[1].0 = 50),
    ("voice_unit_since", |it| it.unit_since.reverse()),
    ("voice_unit_since", |it| it.unit_since[0].1 = u32::MAX),
    ("voice_unit_since", |it| it.unit_since[1].0 = 500),
    ("voice_parted", |it| it.parted.reverse()),
    ("voice_parted", |it| it.parted[0].1 = 0),
    ("voice_parted", |it| it.parted[0].1 = u32::MAX),
    ("voice_parted", |it| it.parted[1].0 = 500),
    ("voice_stake_gone", |it| it.stake_gone.reverse()),
    ("voice_stake_gone", |it| it.stake_gone[0].3 = 2),
    ("voice_stake_gone", |it| it.stake_gone[0].4 = u32::MAX),
    ("voice_stake_gone", |it| it.stake_gone[0].2 = [-1, 0, 0]),
    ("voice_stake_gone", |it| it.stake_gone[1].0 = 50),
    ("voice_stake_gone", |it| it.stake_gone[0].1 = 1),
    ("voice_unit_gone", |it| it.unit_gone[0].1 = 1),
    ("voice_unit_gone", |it| it.unit_gone[0].0 = 500),
    ("voice_unit_gone", |it| it.unit_gone[0].4 = 0),
    ("voice_counts", |it| it.counts.push(it.counts[0])),
    ("voice_counts", |it| it.counts[0].0 = 9),
    ("voice_counts", |it| it.counts[0].3 = it.counts[0].2 + 1),
    ("voice_counts", |it| it.counts[0].3 = 0),
    ("voice_counts", |it| it.counts[0].4 = it.counts[0].2 + 1),
    ("voice_counts", |it| it.counts[0].6 = u32::MAX),
    ("voice_counts", |it| it.counts[0].1 = 1),
    ("voice_counts", |it| it.counts[0].1 = 9),
    ("voice_waiting", |it| it.waiting[0].5 = 1),
    ("voice_waiting", |it| it.waiting.push(it.waiting[0])),
    ("voice_waiting", |it| it.waiting[0].1 = u32::MAX),
    ("voice_waiting", |it| it.waiting[0].1 -= 300),
    ("voice_waiting", |it| it.waiting[0].2 += 40),
    ("voice_waiting", |it| it.waiting[0].3[0] = -1),
    ("voice_waiting", |it| it.waiting[0].4 = 0),
    ("voice_log", |it| it.log.swap(0, 1)),
    ("voice_log", |it| it.log[0].1 = u32::MAX),
    ("voice_log", |it| it.log[0].2.1 += 1),
    ("voice_log", |it| it.log[0].4 = 250),
    ("voice_log", |it| it.log[0].4 = SoundKind::Scout.id()),
    ("voice_log", |it| {
        it.log[0].7 = Some((it.log[0].1, Some([0; 4])));
    }),
    ("voice_log", |it| it.log[0].5 = [-1, 0, 0]),
    ("voice_log", |it| it.log[0].6 = 0),
    ("voice_log", |it| it.log[0].7 = Some((0, None))),
    ("voice_log", |it| it.log = vec![it.log[0]; 200]),
];

/// Each thing a restore refuses of the voices, spoilt one at a time in a save of a busy
/// air, and the word it is refused with.
#[test]
fn a_save_no_run_writes_is_refused() {
    let mut air = Air::telling(Says {
        stake: at_once(&[What::UnderAttack]),
        units: at_once(&[What::UnderAttack]),
    });
    // A reader that waits keeps both calls on the board.
    let (post, out) = (air.post, air.out);
    air.next_beat();
    air.hit(DamageTarget::Beacon(post), 1);
    air.hit(DamageTarget::Unit(out), 1);
    let mut save = air.save();
    for _ in 0..12 {
        air.play(1);
        let now = air.save();
        if now.voices.board.len() >= save.voices.board.len() {
            save = now;
        }
    }
    let (now, calls) = (save.tick, save.voices.log.len());
    assert_eq!(
        (save.voices.board.len(), calls),
        (2, 2),
        "both are waited for"
    );
    let mut loaded = world_of(600_000);
    assert_eq!(save.restore_into(&mut loaded), Ok(()));
    // What this air does not hold, as a run could have written it.
    save.voices.parted = vec![(8, 1), (9, 1)];
    let place = save.voices.board[0].place;
    let target = a_stake(1);
    save.voices.stake_gone = vec![(0, target, place, 1, 1), (1, target, place, 1, 1)];
    save.voices.unit_gone = vec![(8, target, place, 1, 1)];
    save.voices.stake_since = vec![(0, 1), (2, 1)];
    save.voices.unit_since = vec![(8, 1), (9, 1)];
    let stake = post.raw();
    let board = save.voices.board[0].clone();
    save.voices.waiting = vec![(0, board.tick, stake, [100, 100, 60], 48, 0)];
    assert_eq!(
        save.restore_into(&mut loaded),
        Ok(()),
        "a run could write it"
    );
    assert!(now > 300);
    for (at, (word, spoil)) in SPOILS.iter().enumerate() {
        let mut save = save.clone();
        spoil(&mut save.voices);
        let refused = save.restore_into(&mut loaded);
        assert_eq!(refused, Err(SnapshotError::OutOfRange(word)), "{at}");
    }
}

/// The raw asset id of beacon row `row`'s first Stake.
fn a_stake(row: u32) -> u32 {
    AssetId::of_beacon(BeaconId::new(row)).expect("an id").raw()
}

/// What a call may tell, and each way of it that no set says: what one is told becomes a
/// look or news, so a save of a call is held to what a save of those is. A match played on
/// from one that loads can be saved and loaded again.
#[test]
fn what_a_saved_call_tells_could_be_kept() {
    use pharmakos_sim::news::NO_ACTOR;
    let mut air = Air::telling(by_the_stake(&[What::UnderAttack]));
    let (post, out) = (air.post, air.out);
    // It is only waited for while nobody was asked of it.
    let mut save = air.save();
    air.next_beat();
    air.hit(DamageTarget::Beacon(post), 1);
    for _ in 0..12 {
        air.play(1);
        if save.voices.board.is_empty() {
            save = air.save();
        }
    }
    let [(_, _, _, _, place, seen)] = save.voices.board[0].items[..] else {
        panic!("one item");
    };
    let (unit, stake, far) = (Air::raw(out), a_stake(0), a_stake(1));
    let gun = {
        let id = pharmakos_sim::tables::StructureId::new(0);
        AssetId::of_structure(id).unwrap().raw()
    };
    let nothing = pharmakos_sim::tables::NO_BLUEPRINT;
    let (scout, sentry, wall) = (
        UnitKind::Scout.id(),
        StructureKind::Sentry.id(),
        StructureKind::Wall.id(),
    );
    // The thing seen: 1 a Keybearer, 2 another unit, 3 a Stake, 4 a building.
    let lawful = [
        (1, unit, [1, 1, nothing], 0),
        (1, unit, [1, 2, scout], 0),
        (1, far, [1, 3, nothing], 0),
        (1, gun, [1, 4, sentry], 0),
        (2, stake, [NO_ACTOR, 0, 0], 0),
        (2, unit, [NO_ACTOR, 0, 0], 0),
        (3, stake, [NO_ACTOR, 0, 0], far),
        (4, far, [NO_ACTOR, 0, 0], 0),
        (5, unit, [1, 0, 0], 0),
    ];
    let unlawful = [
        // Of no kind this build names, or not as that kind is seen.
        (1, unit, [1, 0, nothing], 0),
        (1, unit, [1, 5, nothing], 0),
        (1, unit, [1, 9, nothing], 0),
        (1, unit, [1, 2, 99], 0),
        (1, gun, [1, 4, wall], 0),
        (1, far, [1, 3, 1], 0),
        // Our own, or nobody's.
        (1, unit, [0, 2, scout], 0),
        (1, unit, [7, 2, scout], 0),
        // Its id is of another kind of thing.
        (1, far, [1, 2, scout], 0),
        (1, unit, [1, 3, nothing], 0),
        (1, far, [1, 4, sentry], 0),
        (1, unit, [1, 2, scout], 1),
        (2, gun, [NO_ACTOR, 0, 0], 0),
        (2, stake, [1, 0, 0], 0),
        (2, stake, [NO_ACTOR, 1, 0], 0),
        (2, stake, [NO_ACTOR, 0, 1], 0),
        (2, stake, [NO_ACTOR, 0, 0], 1),
        (3, unit, [NO_ACTOR, 0, 0], far),
        (3, stake, [NO_ACTOR, 0, 0], unit),
        (3, stake, [1, 0, 0], far),
        (4, unit, [NO_ACTOR, 0, 0], 0),
        (4, far, [1, 0, 0], 0),
        (5, unit, [NO_ACTOR, 0, 0], 0),
        (5, unit, [0, 0, 0], 0),
        (5, stake, [1, 0, 0], 0),
    ];
    for (rows, loads) in [(&lawful[..], true), (&unlawful[..], false)] {
        for (what, subject, of, detail) in rows {
            let mut save = save.clone();
            save.voices.board[0].items = vec![(*what, *subject, *of, *detail, place, seen)];
            let world = air.runner.world_mut();
            let refused = save.restore_into(world);
            let named = format!("{what} {subject} {of:?} {detail}");
            if loads {
                assert_eq!(refused, Ok(()), "{named}");
                // Its own machines stand by, and hear it.
                air.play(12);
                let again = air.save().restore_into(&mut world_of(600_000));
                assert_eq!(again, Ok(()), "{named}");
            } else {
                let board = Err(SnapshotError::OutOfRange("voice_board"));
                assert_eq!(refused, board, "{named}");
            }
        }
    }
    save.voices.board[0].items[0].4 = [-1, 0, 0];
    let refused = save.restore_into(&mut world_of(600_000));
    assert_eq!(refused, Err(SnapshotError::OutOfRange("voice_board")));
}

/// News a call brought is held to what it is of as well.
#[test]
fn a_save_of_news_no_call_brings_is_refused() {
    let mut air = Air::new(&[What::UnderAttack]);
    let out = air.out;
    air.hit(DamageTarget::Unit(out), 1);
    air.play(14);
    let save = air.save();
    let (stake, unit) = (a_stake(1), Air::raw(out));
    let gun = (2 << 28) | 1;
    let none = pharmakos_sim::news::NO_ACTOR;
    let mut loaded = world_of(600_000);
    for (what, subject, actor, loads) in [
        (NewsKind::UnderAttack, unit, none, true),
        (NewsKind::UnderAttack, stake, none, true),
        (NewsKind::UnderAttack, gun, none, false),
        (NewsKind::TargetGone, stake, none, true),
        (NewsKind::TargetGone, unit, none, false),
        (NewsKind::Hunted, unit, 1, true),
        (NewsKind::Hunted, stake, 1, false),
    ] {
        let mut save = save.clone();
        let rows = &mut save.pictures.news_groups.rows;
        let row = rows
            .iter_mut()
            .find(|row| row.0 == NewsKind::UnderAttack.id());
        let row = row.expect("the post was told");
        (row.0, row.1, row.2) = (what.id(), subject, actor);
        let want = if loads {
            Ok(())
        } else {
            Err(SnapshotError::OutOfRange("news_groups"))
        };
        assert_eq!(save.restore_into(&mut loaded), want, "{what:?} {subject}");
    }
}

/// What a run could as well have written, one column changed at a time.
static CHANGES: &[Spoil] = &[
    ("an item's subject", |it| it.board[0].items[0].1 += 1),
    ("an item's place", |it| it.board[0].items[0].4[0] += 1),
    ("an item's tick", |it| it.board[0].items[0].5 -= 1),
    ("how loud", |it| it.board[0].loudness += 1),
    ("who knows it", |it| it.board[0].known[0] ^= 1),
    ("how far a listener is", |it| it.listeners[0].0 -= 1),
    ("a Stake's since", |it| it.stake_since = vec![(0, 1)]),
    ("when a unit left", |it| it.parted[0].1 -= 1),
    ("a target gone", |it| {
        it.stake_gone.push((0, a_stake(1), [1 << 16; 3], 1, 1));
    }),
    ("a count's calls", |it| it.counts[0].2 += 1),
    ("a count's carried", |it| it.counts[0].4 += 1),
    ("a log's tick", |it| it.log[0].1 -= 1),
    ("a log's reach", |it| it.log[0].6 += 1),
    ("a log's telling", |it| {
        it.log[0].7 = Some((it.log[0].1, None));
    }),
];

/// Two worlds that differ in any one column of the air differ in their hash.
#[test]
fn every_column_of_the_air_is_hashed() {
    let mut air = Air::telling(Says {
        stake: at_once(&[What::UnderAttack]),
        units: at_once(&[What::UnderAttack]),
    });
    let (post, out) = (air.post, air.out);
    let speaker = air.speaking_stranger(OUT);
    air.next_beat();
    air.hit_by(OURS, DamageTarget::Unit(speaker));
    air.play(14);
    air.hit(DamageTarget::Beacon(post), 1);
    air.hit(DamageTarget::Unit(out), 1);
    while air.save().voices.board.is_empty() {
        air.play(1);
    }
    let save = air.save();
    let whole = air.world().state_hash();
    let mut loaded = world_of(600_000);
    for (named, change) in CHANGES {
        let mut other = save.clone();
        change(&mut other.voices);
        assert_eq!(other.restore_into(&mut loaded), Ok(()), "{named}");
        assert_ne!(loaded.state_hash(), whole, "{named}");
    }
    // No more beats than calls, so the beats are changed beside one more call.
    let hash_of = |beats: u32| {
        let mut other = save.clone();
        other.voices.counts[0].2 += 1;
        other.voices.counts[0].3 += beats;
        let mut loaded = world_of(600_000);
        assert_eq!(other.restore_into(&mut loaded), Ok(()));
        loaded.state_hash()
    };
    assert_ne!(hash_of(0), hash_of(1), "a count's beats");
    // And of a voice heard: what of it was looked at.
    let mut other = save.clone();
    let heard = other.ears.groups.iter_mut().flat_map(|group| &mut group.2);
    let mut voices = heard.filter(|row| row.2 != SoundKind::Gunfire.id());
    let row = voices.next().expect("a voice was heard");
    row.10 = row.4;
    assert_eq!(other.restore_into(&mut loaded), Ok(()));
    assert_ne!(loaded.state_hash(), whole, "what was looked at");
}
