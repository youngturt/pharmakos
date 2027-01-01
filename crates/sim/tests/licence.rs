// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Ledger's licences (S3's `lic`; S3's plan, E2 and decision 6).
//!
//! * the licence is earned at a settlement when two of the seat's finished,
//!   powered Generators stand on two **different** vents, and not for two on
//!   one vent, one alone, or one still going up;
//! * the award is in the settlement tick's hash and survives a save and a
//!   restore;
//! * an eliminated seat's licences are voided on the tick it falls;
//! * a table holding no licence hashes nothing for it, so a chain whose seats
//!   earn nothing does not move (item 136's block rule; the committed goldens
//!   are the rest of that proof);
//! * the Sensor Spire's licence is earned by a Stake or a licensed building lost
//!   to an enemy unit that no word of came in time (M7's `sense1d-pulse`).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report, and that covers an out-of-bounds index in an assertion for the same reason: these are panic lints, not determinism lints."
)]

use std::path::PathBuf;

use pharmakos_proto::gp::v1::Licence;
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::events::{Event, EventKind};
use pharmakos_sim::features::FeatureKind;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::fixed::Sq;
use pharmakos_sim::math::quantity::Damage;
use pharmakos_sim::runner::Runner;
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};
use pharmakos_sim::tables::{
    BeaconId, Common, PRIORITY_NORMAL, SeatId, StructureId, StructureKind, UnitId, UnitKind,
};
use pharmakos_sim::voxels::{Material, VoxelEdit};
use pharmakos_sim::world::FileRefused;
use pharmakos_sim::{
    DamageOrder, DamageTarget, MatchSettings, RulesTable, World, WorldConfig, default_rules_path,
};

/// The golden seed every fixture plays (`scenarios/`' `0xca5caded`).
const SEED: u64 = 0x0000_0000_ca5c_aded;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).expect("the committed rules table loads")
}

fn world(seats: u32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![10_000, 10_000, 10_000],
            round_limit: 3,
            first_round: None,
        },
    })
    .expect("the world generates")
}

fn core_of(world: &World, seat: SeatId) -> BeaconId {
    let index = world
        .beacons()
        .seats()
        .iter()
        .position(|owner| *owner == seat.raw())
        .expect("every occupied seat has a core");
    BeaconId::new(world.beacons().ids()[index])
}

fn at_of(world: &World, beacon: BeaconId) -> [Fx; 3] {
    let row = world.beacons().row_of(beacon).expect("a live beacon");
    world.beacons().positions()[row.index()]
}

/// The standing points of `count` different vents, nearest `from` first, each
/// on a footprint column whose top voxel is vent material.
fn vent_stands(world: &World, from: [Fx; 3], count: usize) -> Vec<[Fx; 3]> {
    let mut vents: Vec<(Sq, usize, [Fx; 3])> = Vec::new();
    for index in 0..world.features().len() {
        let feature = world.features().get(index).expect("a feature");
        if feature.kind != FeatureKind::Vent {
            continue;
        }
        let stand = feature.footprint.iter().find_map(|column| {
            let z = world.voxels().top_solid_z(column.x, column.y)?;
            world
                .voxels()
                .get([column.x, column.y, z])
                .and_then(pharmakos_sim::Material::vent_richness)?;
            Some([
                Fx::from_voxels(i16::try_from(column.x).ok()?),
                Fx::from_voxels(i16::try_from(column.y).ok()?),
                Fx::from_voxels(i16::try_from(z + 1).ok()?),
            ])
        });
        if let Some(stand) = stand {
            // Ties to the lower feature index: the key ends in a unique id.
            vents.push((Sq::between(from, stand), index, stand));
        }
    }
    vents.sort_unstable_by_key(|(distance, index, _)| (*distance, *index));
    assert!(vents.len() >= count, "the map holds {count} vents");
    vents.into_iter().take(count).map(|(_, _, at)| at).collect()
}

/// Play the Push in progress to its end, keeping every event.
fn play_segment(runner: &mut Runner, feed: &mut Vec<Event>) {
    if runner.phase() == pharmakos_sim::MatchPhase::Recap {
        assert!(
            runner.end_recap().expect("the runner answers"),
            "the recap closes"
        );
    }
    assert!(
        runner.begin_push().expect("the runner answers"),
        "the Push begins"
    );
    feed.extend_from_slice(runner.events());
    runner.clear_events();
    while runner
        .step()
        .expect("the tick runs")
        .is_some_and(|report| !report.segment_ended)
    {
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
    feed.extend_from_slice(runner.events());
    runner.clear_events();
}

fn awards(feed: &[Event]) -> Vec<(u8, i64)> {
    feed.iter()
        .filter(|event| event.kind == EventKind::LicenceAwarded)
        .map(|event| (event.seat.map_or(u8::MAX, SeatId::raw), event.value))
        .collect()
}

/// A runner whose seat 0 has a finished Generator on each of `stands`, all
/// homed to its lit core.
fn with_generators(stands: &[[Fx; 3]]) -> Runner {
    let mut world = world(2);
    let seat = SeatId::new(0);
    let core = core_of(&world, seat);
    for at in stands {
        world
            .raise_structure(seat, core, StructureKind::Generator, *at)
            .expect("room for a Generator");
    }
    Runner::new(world).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn generators_on_two_vents_earn_the_licence_at_the_settlement() {
    let probe = world(2);
    let core = core_of(&probe, SeatId::new(0));
    let stands = vent_stands(&probe, at_of(&probe, core), 2);
    let mut runner = with_generators(&stands);
    let mut feed = Vec::new();
    play_segment(&mut runner, &mut feed);

    assert_eq!(
        awards(&feed),
        vec![(0, 1)],
        "seat 0 earns the Resonance Spire's licence, and seat 1, with no Generator, nothing"
    );
    let settled = feed
        .iter()
        .rposition(|event| event.kind == EventKind::Settled)
        .expect("the Ledger settles");
    let awarded = feed
        .iter()
        .position(|event| event.kind == EventKind::LicenceAwarded)
        .expect("the award");
    assert!(awarded > settled, "the check runs after the income");
    let world = runner.world();
    assert!(
        world
            .licences()
            .holds(SeatId::new(0), Licence::ResonanceSpire)
    );
    assert_eq!(world.licences().rows()[0].round, 1, "round 1's settlement");

    // A licence is permanent and never awarded twice.
    let mut feed = Vec::new();
    play_segment(&mut runner, &mut feed);
    assert!(awards(&feed).is_empty(), "no second award: {feed:?}");
    assert_eq!(runner.world().licences().rows().len(), 1);
}

#[test]
fn two_generators_on_one_vent_or_one_alone_earn_nothing() {
    let probe = world(2);
    let core = core_of(&probe, SeatId::new(0));
    let first = vent_stands(&probe, at_of(&probe, core), 1)[0];
    // A second column of the same vent's footprint.
    let x = first[0].floor_voxels();
    let y = first[1].floor_voxels();
    let vent = probe
        .features()
        .at_column(x, y)
        .expect("the stand is on a vent");
    let second = probe
        .features()
        .get(vent)
        .expect("the vent")
        .footprint
        .iter()
        .filter(|column| (column.x, column.y) != (x, y))
        .find_map(|column| {
            let z = probe.voxels().top_solid_z(column.x, column.y)?;
            probe
                .voxels()
                .get([column.x, column.y, z])
                .and_then(pharmakos_sim::Material::vent_richness)?;
            Some([
                Fx::from_voxels(i16::try_from(column.x).ok()?),
                Fx::from_voxels(i16::try_from(column.y).ok()?),
                Fx::from_voxels(i16::try_from(z + 1).ok()?),
            ])
        })
        .expect("a vent of more than one column");

    for stands in [vec![first], vec![first, second]] {
        let mut runner = with_generators(&stands);
        let mut feed = Vec::new();
        play_segment(&mut runner, &mut feed);
        assert!(
            awards(&feed).is_empty(),
            "{} Generator(s) on one vent earn nothing",
            stands.len()
        );
        assert!(runner.world().licences().is_empty());
    }
}

#[test]
fn a_licence_held_survives_a_save_and_a_restore() {
    let probe = world(2);
    let core = core_of(&probe, SeatId::new(0));
    let stands = vent_stands(&probe, at_of(&probe, core), 2);
    let mut runner = with_generators(&stands);
    let mut feed = Vec::new();
    play_segment(&mut runner, &mut feed);
    let saved = runner.world().clone();
    assert!(!saved.licences().is_empty(), "a licence is held");

    let bytes = Snapshot::capture(&saved)
        .expect("a world between ticks")
        .to_bytes()
        .expect("encoding");
    let decoded = Snapshot::from_bytes(&bytes).expect("decoding");
    assert_eq!(decoded.licence_seat, vec![0]);
    assert_eq!(decoded.licence_kind, vec![1]);
    assert_eq!(decoded.licence_round, vec![1]);
    let mut restored = world(2);
    decoded.restore_into(&mut restored).expect("restoring");
    assert_eq!(restored.licences(), saved.licences());
    assert_eq!(restored.state_hash(), saved.state_hash());

    // And it keeps agreeing past the restore.
    let mut enc = Enc::with_capacity(64 * 1024);
    let mut continued = saved.clone();
    assert_eq!(
        restored.step(&mut enc).expect("a tick"),
        continued.step(&mut enc).expect("a tick")
    );
}

#[test]
fn a_restore_refuses_a_licence_no_run_writes() {
    let mut world = world(2);
    world.award_licence_directly(SeatId::new(1), Licence::ResonanceSpire, 1);
    let good = Snapshot::capture(&world).expect("a world between ticks");

    let mut unknown = good.clone();
    unknown.licence_kind = vec![0];
    let mut ragged = good.clone();
    ragged.licence_round = Vec::new();
    let mut stranger = good.clone();
    stranger.licence_seat = vec![7];
    let mut twice = good.clone();
    twice.licence_seat = vec![1, 1];
    twice.licence_kind = vec![1, 1];
    twice.licence_round = vec![1, 2];
    let mut late = good.clone();
    late.licence_round = vec![good.match_round + 1];
    // A seat the map never placed: four seats on a two-zone map's world
    // would be another world, so the file's own seat 1 is unplaced by taking
    // its beacons out of the beacon columns' seat bytes.
    let mut unplaced = good.clone();
    for seat in &mut unplaced.beacon_seat {
        if *seat == 1 {
            *seat = 0;
        }
    }
    let cases: Vec<(&str, Snapshot)> = vec![
        ("an unknown licence", unknown),
        ("a ragged table", ragged),
        ("a seat the file does not hold", stranger),
        ("a licence held twice", twice),
        ("a licence later than the round played", late),
        ("a licence of a seat the map never placed", unplaced),
    ];
    for (name, snapshot) in cases {
        let mut into = self::world(2);
        assert!(
            snapshot.restore_into(&mut into).is_err(),
            "{name} is refused"
        );
        assert!(into.licences().is_empty(), "{name}: nothing written");
    }
    // The fix pass's round refusal, by name.
    let mut later = good.clone();
    later.licence_round = vec![good.match_round + 1];
    assert_eq!(
        later.restore_into(&mut self::world(2)),
        Err(pharmakos_sim::snapshot::SnapshotError::OutOfRange(
            "licence_round"
        ))
    );
    let mut into = self::world(2);
    good.restore_into(&mut into)
        .expect("the good file restores");
    assert!(
        into.licences()
            .holds(SeatId::new(1), Licence::ResonanceSpire)
    );
}

#[test]
fn an_eliminated_seats_licences_are_voided_on_the_tick_it_falls() {
    let mut world = world(3);
    world.award_licence_directly(SeatId::new(2), Licence::ResonanceSpire, 1);
    world.award_licence_directly(SeatId::new(0), Licence::ResonanceSpire, 1);
    let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
    assert!(runner.begin_push().expect("the runner answers"));
    runner.clear_events();
    let core = core_of(runner.world(), SeatId::new(2));
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(core),
            amount: Damage::new(1_000_000).expect("a damage"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .expect("the damage queue has room");
    runner.step().expect("the tick runs").expect("a tick");
    let events = runner.events();
    let eliminated = events
        .iter()
        .position(|event| event.kind == EventKind::SeatEliminated)
        .expect("seat 2 falls");
    let voided = events
        .iter()
        .position(|event| event.kind == EventKind::LicenceVoided)
        .expect("its licence is voided on the same tick");
    assert!(voided > eliminated);
    assert_eq!(events[voided].seat, Some(SeatId::new(2)));
    assert_eq!(events[voided].value, 1);
    let licences = runner.world().licences();
    assert!(!licences.holds(SeatId::new(2), Licence::ResonanceSpire));
    assert!(
        licences.holds(SeatId::new(0), Licence::ResonanceSpire),
        "a standing seat keeps its own"
    );
}

#[test]
fn an_empty_licence_table_hashes_nothing() {
    // Item 136's block rule: the block is absent while the table is empty, so
    // every chain committed before the table existed holds; a licence moves the
    // encoding by exactly the block's bytes.
    let mut world = world(2);
    let mut enc = Enc::with_capacity(64 * 1024);
    world.encode(&mut enc);
    let bare = enc.as_bytes().to_vec();
    world.award_licence_directly(SeatId::new(0), Licence::ResonanceSpire, 1);
    world.encode(&mut enc);
    let held = enc.as_bytes().to_vec();
    let block = 1 + 4 + 1 + 1 + 4;
    assert_eq!(
        held.len() - bare.len(),
        block,
        "the tag, the count and one row of seat, licence and round"
    );
    // The block goes in where the table stands in the encoding, before the
    // blocks that follow it (a founding world's holders, M7's `sense1b`),
    // so the encoding is the bare one with the block inserted whole.
    let at = held
        .iter()
        .zip(&bare)
        .position(|(a, b)| a != b)
        .unwrap_or(bare.len());
    assert_eq!(
        &held[..at],
        &bare[..at],
        "everything before the block is unchanged"
    );
    assert_eq!(
        &held[at + block..],
        &bare[at..],
        "everything after the block is unchanged"
    );
}

/// Item 17, held for damage that lands after its dealer fell: an eliminated
/// seat's kill credit is dropped, so a hit it dealt (a shell in flight, here
/// filed directly) books it nothing, while a living seat's hit on the same
/// tick books as before.
#[test]
fn an_eliminated_seats_damage_books_it_no_credit() {
    let mut runner = Runner::new(world(3)).unwrap_or_else(|error| panic!("{error}"));
    assert!(runner.begin_push().expect("the runner answers"));
    let core = core_of(runner.world(), SeatId::new(2));
    let target = runner
        .world()
        .commander_of(SeatId::new(0))
        .expect("seat 0's commander");
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Beacon(core),
            amount: Damage::new(1_000_000).expect("a damage"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .expect("room");
    runner.step().expect("the tick runs").expect("a tick");
    assert!(!runner.world().seats().is_alive(2), "seat 2 fell");
    for by in [2_u8, 1] {
        runner
            .world_mut()
            .request_damage(DamageOrder {
                target: DamageTarget::Unit(target),
                amount: Damage::new(5).expect("a damage"),
                by: SeatId::new(by),
                source: None,
            })
            .expect("room");
    }
    runner.step().expect("the tick runs").expect("a tick");
    let credit = runner.world().credit();
    let unit = pharmakos_sim::knowledge::AssetId::of_unit(target)
        .expect("an asset")
        .raw();
    let mut shares = Vec::new();
    credit.shares_of(unit, &mut shares);
    assert_eq!(shares, vec![(1, 5)], "seat 1 is credited and seat 2 is not");
}

/// Spec section 8: "A licence is permanent". Losing a Generator that earned it
/// takes nothing back: the next settlement neither voids nor awards it again.
#[test]
fn a_licence_survives_the_loss_of_a_generator() {
    let probe = world(2);
    let core = core_of(&probe, SeatId::new(0));
    let stands = vent_stands(&probe, at_of(&probe, core), 2);
    let mut runner = with_generators(&stands);
    let mut feed = Vec::new();
    play_segment(&mut runner, &mut feed);
    assert!(
        runner
            .world()
            .licences()
            .holds(SeatId::new(0), Licence::ResonanceSpire)
    );
    let structures = runner.world().structures();
    let generator = (0..structures.ids().len())
        .find(|row| {
            structures.kinds()[*row] == StructureKind::Generator.id()
                && structures.seats()[*row] == 0
        })
        .map(|row| pharmakos_sim::tables::StructureId::new(structures.ids()[row]))
        .expect("a Generator");
    if runner.phase() == pharmakos_sim::MatchPhase::Recap {
        assert!(runner.end_recap().expect("the runner answers"));
    }
    assert!(runner.begin_push().expect("the runner answers"));
    runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Structure(generator),
            amount: Damage::new(1_000_000).expect("a damage"),
            by: SeatId::NEUTRAL,
            source: None,
        })
        .expect("room");
    let mut feed = Vec::new();
    while runner
        .step()
        .expect("the tick runs")
        .is_some_and(|report| !report.segment_ended)
    {
        feed.extend_from_slice(runner.events());
        runner.clear_events();
    }
    feed.extend_from_slice(runner.events());
    assert!(
        feed.iter()
            .any(|event| event.kind == EventKind::StructureDestroyed),
        "the Generator fell"
    );
    assert!(
        !feed.iter().any(|event| matches!(
            event.kind,
            EventKind::LicenceAwarded | EventKind::LicenceVoided
        )),
        "nothing awarded or voided"
    );
    assert!(
        runner
            .world()
            .licences()
            .holds(SeatId::new(0), Licence::ResonanceSpire)
    );
}

// The Sensor Spire's licence (M7's `sense1d-pulse`; `docs/design/sensing.md`,
// section 6): earned by losing a Stake or a licensed building to an enemy unit
// that no word of came in time.

const OURS: SeatId = SeatId::new(0);
const THEIRS: SeatId = SeatId::new(1);
/// `MandateSettings.Roe`'s hold fire.
const HOLD_FIRE: u8 = 1;
/// More ticks than a decision interval, so every machine has decided, looked
/// and reported at least once.
const A_DECISION: u32 = 12;
/// A minute and a decision: longer than a contact whose place is seen empty
/// stays on the picture.
const PAST_THE_STRIKE_OFF: u32 = 1_200 + A_DECISION;
/// The whole memory and a decision.
const PAST_THE_MEMORY: u32 = 3_600 + A_DECISION;

/// Seat 0's post in the field, joined to nothing, on ground levelled west of it
/// so nothing hides, and seat 1's raider, far from both.
struct Raid {
    runner: Runner,
    post: BeaconId,
    raider: UnitId,
    /// The post's column.
    middle: [i32; 2],
}

fn pushes_of(segment_ms: i32) -> World {
    World::new(&WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![segment_ms],
            round_limit: 3,
            first_round: None,
        },
    })
    .expect("the world generates")
}

/// A Push no test here plays to its end.
const LONG: i32 = 600_000;

impl Raid {
    fn new(segment_ms: i32) -> Raid {
        let world = pushes_of(segment_ms);
        let [ax, ay, _] = at_of(&world, core_of(&world, OURS));
        let [bx, by, _] = at_of(&world, core_of(&world, THEIRS));
        let x = i32::midpoint(ax.floor_voxels(), bx.floor_voxels());
        let y = i32::midpoint(ay.floor_voxels(), by.floor_voxels());
        let level = world.voxels().top_solid_z(x, y).expect("ground");
        let mut runner = Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true));
        let mut edits = Vec::new();
        for column in (x - 74)..=(x + 6) {
            for row in (y - 1)..=(y + 1) {
                let top = runner
                    .world()
                    .voxels()
                    .top_solid_z(column, row)
                    .expect("ground");
                edits.extend(((top + 1)..=level).map(|z| ([column, row, z], Material::STONE)));
                edits.extend(((level + 1)..=top).map(|z| ([column, row, z], Material::AIR)));
            }
        }
        set_voxels(&mut runner, &edits);
        let post = stake(&mut runner, OURS, [x, y]);
        let theirs = stake(&mut runner, THEIRS, [x, y + 70]);
        let raider = field(&mut runner, THEIRS, theirs, UnitKind::Raider, [x, y + 70]);
        Raid {
            runner,
            post,
            raider,
            middle: [x, y],
        }
    }

    /// Hold the raider `west` voxels west of the post for `ticks`.
    fn at(&mut self, west: i32, ticks: u32) {
        let [x, y] = self.middle;
        self.hold(&[(self.raider, [x - west, y])], ticks);
    }

    /// Hold the raider by its own Stake, out of every eye, for `ticks`.
    fn away(&mut self, ticks: u32) {
        let [x, y] = self.middle;
        self.hold(&[(self.raider, [x, y + 70])], ticks);
    }

    /// Put each of `units` back at its column before each of `ticks`.
    fn hold(&mut self, units: &[(UnitId, [i32; 2])], ticks: u32) {
        for _ in 0..ticks {
            for (unit, [x, y]) in units {
                let world = self.runner.world_mut();
                let at = world.standing_point([*x, *y, 0]);
                assert!(world.place_unit_directly(*unit, at), "put");
            }
            self.runner.step().expect("the tick runs").expect("a tick");
        }
    }

    /// `killer` brings `target` down on the next tick, and whether seat 0 has
    /// lost something unwarned by then.
    fn falls_to(&mut self, target: DamageTarget, by: SeatId, killer: AssetId) -> bool {
        self.runner
            .world_mut()
            .request_damage(DamageOrder {
                target,
                amount: Damage::new(1_000_000).expect("a damage"),
                by,
                source: Some(killer),
            })
            .expect("the damage queue has room");
        self.runner.step().expect("the tick runs").expect("a tick");
        self.runner.world().warnings().is_unwarned(OURS)
    }

    /// The raider brings the post down.
    fn post_falls(&mut self) -> bool {
        let raider = AssetId::of_unit(self.raider).expect("a unit's id");
        self.falls_to(DamageTarget::Beacon(self.post), THEIRS, raider)
    }

    /// The raider as the post's group holds it.
    fn on_the_picture(&self) -> bool {
        let raider = AssetId::of_unit(self.raider).expect("a unit's id").raw();
        self.runner
            .world()
            .picture_looks(self.post)
            .iter()
            .any(|look| look.asset == raider)
    }
}

/// Set `edits` in the ground, over as many ticks as the edit queue asks.
fn set_voxels(runner: &mut Runner, edits: &[([i32; 3], Material)]) {
    let mut left = edits;
    while let Some((&(at, material), rest)) = left.split_first() {
        match runner.world_mut().request_voxel_edit(VoxelEdit::Set {
            at,
            material,
            by: None,
        }) {
            Ok(()) => left = rest,
            Err(FileRefused::QueueFull { .. }) => {
                runner.step().expect("the tick runs").expect("a tick");
            }
            Err(error) => panic!("an edit at {at:?}: {error:?}"),
        }
    }
    runner.step().expect("the tick runs").expect("a tick");
}

/// A Stake of `of`'s at `at` that fields nothing and fires on nobody.
fn stake(runner: &mut Runner, of: SeatId, [x, y]: [i32; 2]) -> BeaconId {
    let world = runner.world_mut();
    let at = world.standing_point([x, y, 0]);
    let id = world
        .place_beacon_directly(of, at, MandateKind::Survey, PRIORITY_NORMAL)
        .expect("a Stake");
    world.set_common(
        id,
        Common {
            roe: HOLD_FIRE,
            retreat_hp_pct: 0,
        },
    );
    id
}

fn field(
    runner: &mut Runner,
    of: SeatId,
    home: BeaconId,
    kind: UnitKind,
    [x, y]: [i32; 2],
) -> UnitId {
    let world = runner.world_mut();
    let at = world.standing_point([x, y, 0]);
    world.field_unit(of, home, kind, at).expect("a unit")
}

fn sensor_spire_id() -> i64 {
    i64::from(i32::from(Licence::SensorSpire))
}

/// What the post saw of its attacker itself is no warning, joined to its core or
/// not: the seat earns the licence at the settlement, once, and hears of it.
#[test]
fn a_stake_lost_to_a_raid_nobody_told_of_earns_the_spire() {
    for joined in [false, true] {
        let mut raid = Raid::new(30_000);
        let home = core_of(raid.runner.world(), OURS);
        if joined {
            let post = raid.post;
            assert!(raid.runner.world_mut().lay_cable_directly(OURS, home, post));
        }
        raid.at(20, A_DECISION);
        assert!(joined || raid.on_the_picture(), "its own eyes are on it");
        assert!(raid.post_falls(), "joined: {joined}");
        assert!(
            !raid
                .runner
                .world()
                .licences()
                .holds(OURS, Licence::SensorSpire),
            "awarded at the settlement, not at the fall"
        );
        raid.runner.clear_events();
        let mut feed = Vec::new();
        while raid
            .runner
            .step()
            .expect("the tick runs")
            .is_some_and(|report| !report.segment_ended)
        {
            feed.extend_from_slice(raid.runner.events());
            raid.runner.clear_events();
        }
        feed.extend_from_slice(raid.runner.events());
        raid.runner.clear_events();
        assert_eq!(awards(&feed), vec![(0, sensor_spire_id())]);
        let award = |event: &&Event| event.kind == EventKind::LicenceAwarded;
        assert_eq!(
            feed.iter().find(award).and_then(|event| event.subject),
            AssetId::of_beacon(raid.post).ok(),
            "it names the loss"
        );
        let world = raid.runner.world();
        assert!(world.licences().holds(OURS, Licence::SensorSpire));
        assert!(world.warnings().unwarned().is_empty(), "taken");
    }
}

/// A scout out in the field that saw the raid tells nobody until it is home; one
/// that is home first has warned its Stake.
#[test]
fn a_scout_that_saw_the_raid_and_had_not_come_home_was_no_warning() {
    for home in [false, true] {
        let mut raid = Raid::new(LONG);
        let [x, y] = raid.middle;
        let scout = field(&mut raid.runner, OURS, raid.post, UnitKind::Scout, [x, y]);
        let (raider, post) = (raid.raider, raid.post);
        let out = [x - 45, y];
        raid.hold(&[(scout, out)], A_DECISION);
        raid.hold(&[(scout, out), (raider, [x - 50, y])], A_DECISION);
        let asset = AssetId::of_unit(raider).expect("a unit's id").raw();
        assert!(raid.runner.world().unit_knows(scout, asset).is_some());
        assert!(!raid.on_the_picture(), "not told yet");
        if home {
            raid.hold(&[(scout, [x, y]), (raider, [x, y + 70])], A_DECISION);
            assert_eq!(raid.runner.world().unit_stands_at(scout), Some(post));
            assert!(raid.on_the_picture(), "told");
        }
        let stands = if home { [x, y] } else { out };
        raid.hold(&[(scout, stands), (raider, [x - 20, y])], A_DECISION);
        assert_eq!(raid.post_falls(), !home, "home: {home}");
    }
}

/// Another Stake of the post's group that saw the raid before it came into the
/// post's own sight warned it, even once the group has struck that look off. One
/// that saw it no sooner than the post did has not, and neither has a word past the
/// memory.
#[test]
fn a_picket_that_saw_it_first_was_a_warning() {
    // How long the raid is out of every eye between the two, and whether the
    // word still counts; or it never came past the picket first.
    let cases = [
        (Some(0), true),
        (Some(PAST_THE_STRIKE_OFF), true),
        (Some(PAST_THE_MEMORY), false),
        (None, false),
    ];
    for (hidden, warned) in cases {
        let mut raid = Raid::new(LONG);
        let [x, y] = raid.middle;
        let picket = stake(&mut raid.runner, OURS, [x - 40, y]);
        let post = raid.post;
        assert!(
            raid.runner
                .world_mut()
                .lay_cable_directly(OURS, post, picket)
        );
        raid.away(A_DECISION);
        if let Some(hidden) = hidden {
            raid.at(60, A_DECISION);
            assert!(raid.on_the_picture(), "the picket saw it");
            raid.away(hidden);
            assert_eq!(
                raid.on_the_picture(),
                hidden == 0,
                "seen gone from its old place after a minute"
            );
        }
        raid.at(20, A_DECISION);
        assert_eq!(raid.post_falls(), !warned, "hidden for {hidden:?}");
    }
}

/// The post's own sight of its attacker is no warning however often the attacker
/// leaves it and comes back; a word from anything else in between is one.
#[test]
fn its_own_earlier_sight_is_no_warning() {
    for told_between in [false, true] {
        let mut raid = Raid::new(LONG);
        let [x, y] = raid.middle;
        raid.at(20, A_DECISION);
        raid.away(A_DECISION);
        if told_between {
            let scout = field(&mut raid.runner, OURS, raid.post, UnitKind::Scout, [x, y]);
            let raider = raid.raider;
            let out = [x - 45, y];
            raid.hold(&[(scout, out), (raider, [x - 50, y])], 2 * A_DECISION);
            raid.hold(&[(scout, [x, y]), (raider, [x, y + 70])], A_DECISION);
        }
        raid.at(20, A_DECISION);
        assert_eq!(raid.post_falls(), !told_between, "told: {told_between}");
    }
}

/// What the post saw of its attacker itself is no warning either once a unit
/// that never saw the raid has carried it to the core, while the raid was out of
/// the post's sight.
#[test]
fn its_own_sight_carried_home_is_no_warning() {
    let mut raid = Raid::new(LONG);
    let raider = AssetId::of_unit(raid.raider).expect("a unit's id").raw();
    let told = |raid: &Raid| {
        let looks = raid.runner.world().sightings();
        looks.slot_of(OURS, raider).is_some()
    };
    raid.at(20, A_DECISION);
    raid.away(A_DECISION);
    let (post, middle) = (raid.post, raid.middle);
    let walker = field(&mut raid.runner, OURS, post, UnitKind::Scout, middle);
    raid.hold(&[(walker, middle)], A_DECISION);
    assert!(!told(&raid), "the post tells its seat nothing");
    let core = core_of(raid.runner.world(), OURS);
    let [x, y, _] = at_of(raid.runner.world(), core).map(Fx::floor_voxels);
    raid.hold(&[(walker, [x, y])], A_DECISION);
    assert!(told(&raid), "carried home");
    raid.at(20, A_DECISION);
    assert!(raid.post_falls());
}

/// Whether `loses`, played on a fresh [`Raid`], leaves seat 0 having lost
/// something unwarned.
fn lost(loses: &dyn Fn(&mut Raid) -> bool) -> bool {
    loses(&mut Raid::new(LONG))
}

/// A finished building of `of`'s, `west` voxels west of the post.
fn building(
    raid: &mut Raid,
    (of, home): (SeatId, BeaconId),
    kind: StructureKind,
    west: i32,
) -> StructureId {
    let [x, y] = raid.middle;
    let world = raid.runner.world_mut();
    let at = world.standing_point([x - west, y, 0]);
    world
        .raise_structure(of, home, kind, at)
        .expect("room for a building")
}

/// Plant a charge of seat 1's in `column`, two voxels into the ground, and let
/// it go off.
fn a_charge_goes_off(raid: &mut Raid, [x, y]: [i32; 2]) {
    let theirs = core_of(raid.runner.world(), THEIRS);
    let world = raid.runner.world_mut();
    let top = world.voxels().top_solid_z(x, y).expect("ground");
    world
        .plant_charge_directly(pharmakos_sim::attack::Charge {
            beacon: theirs,
            seat: THEIRS,
            centre: [x, y, top - 2],
            fires_at: world.tick().raw() + 1,
        })
        .expect("room for a charge");
    raid.runner.clear_events();
    for _ in 0..2 {
        raid.runner.step().expect("the tick runs").expect("a tick");
    }
    let went_off = |event: &Event| event.kind == EventKind::ChargeDetonated;
    assert!(raid.runner.events().iter().any(went_off), "it went off");
}

/// A raid a joined picket told of first, a wall a charge broke, and a Stake lost
/// to a gun or to a charge earn nothing.
#[test]
fn a_told_raid_a_wall_and_a_gun_earn_nothing() {
    assert!(
        !lost(&|raid| {
            let [x, y] = raid.middle;
            let picket = stake(&mut raid.runner, OURS, [x - 40, y]);
            let post = raid.post;
            let world = raid.runner.world_mut();
            assert!(world.lay_cable_directly(OURS, post, picket));
            raid.away(A_DECISION);
            raid.at(60, A_DECISION);
            raid.at(20, A_DECISION);
            raid.post_falls()
        }),
        "a raid told of"
    );
    for kind in [
        StructureKind::Sentry,
        StructureKind::Autocannon,
        StructureKind::Mortar,
    ] {
        assert!(
            !lost(&|raid| {
                let home = core_of(raid.runner.world(), THEIRS);
                let gun = building(raid, (THEIRS, home), kind, 12);
                let gun = AssetId::of_structure(gun).expect("a structure's id");
                raid.falls_to(DamageTarget::Beacon(raid.post), THEIRS, gun)
            }),
            "to a {kind:?}"
        );
    }
    assert!(
        !lost(&|raid| {
            let [x, y] = raid.middle;
            let z = raid
                .runner
                .world()
                .voxels()
                .top_solid_z(x - 20, y)
                .expect("ground");
            let wall = [x - 20, y, z + 1];
            set_voxels(&mut raid.runner, &[(wall, Material::WALL_SEAT_0)]);
            a_charge_goes_off(raid, [x - 20, y]);
            let world = raid.runner.world();
            assert_eq!(world.voxels().get(wall), Some(Material::AIR), "it broke");
            assert!(world.beacons().row_of(raid.post).is_ok(), "and no more");
            world.warnings().is_unwarned(OURS)
        }),
        "a wall broken"
    );
    assert!(
        !lost(&|raid| {
            let [x, y] = raid.middle;
            // As good as fallen, so that the charge is what brings it down.
            let world = raid.runner.world_mut();
            let row = world.beacons().row_of(raid.post).expect("it stands");
            let hp = world.beacons().hit_points()[row.index()].raw();
            world
                .request_damage(DamageOrder {
                    target: DamageTarget::Beacon(raid.post),
                    amount: Damage::new(i64::from(hp) - 1).expect("a damage"),
                    by: SeatId::NEUTRAL,
                    source: None,
                })
                .expect("the damage queue has room");
            raid.runner.step().expect("the tick runs").expect("a tick");
            assert!(raid.runner.world().beacons().row_of(raid.post).is_ok());
            a_charge_goes_off(raid, [x - 2, y]);
            let shot = raid
                .runner
                .events()
                .iter()
                .find(|event| event.kind == EventKind::KillingShot)
                .expect("the charge brought it down");
            assert_eq!(shot.seat, Some(THEIRS));
            raid.runner.world().warnings().is_unwarned(OURS)
        }),
        "to a charge"
    );
}

/// A unit or a building that needs no licence, lost to a raid nobody told of,
/// earns nothing; a licensed building counts as a Stake does.
#[test]
fn only_a_stake_or_a_licensed_building_counts() {
    let raider = |raid: &Raid| AssetId::of_unit(raid.raider).expect("a unit's id");
    for kind in [
        UnitKind::Scout,
        UnitKind::BuildDrone,
        UnitKind::MiningDrone,
        UnitKind::Raider,
    ] {
        assert!(
            !lost(&|raid| {
                let (post, middle, raider) = (raid.post, raid.middle, raider(raid));
                let unit = field(&mut raid.runner, OURS, post, kind, middle);
                raid.at(20, A_DECISION);
                raid.falls_to(DamageTarget::Unit(unit), THEIRS, raider)
            }),
            "a {kind:?} lost"
        );
    }
    for (kind, earns) in [
        (StructureKind::Generator, false),
        (StructureKind::Sentry, false),
        (StructureKind::Autocannon, false),
        (StructureKind::Mortar, false),
        (StructureKind::ProvingHouse, false),
        (StructureKind::ResonanceSpire, true),
        (StructureKind::SensorSpire, true),
        (StructureKind::RadioMast, true),
    ] {
        assert_eq!(
            lost(&|raid| {
                let (post, raider) = (raid.post, raider(raid));
                let id = building(raid, (OURS, post), kind, 4);
                raid.at(10, A_DECISION);
                raid.falls_to(DamageTarget::Structure(id), THEIRS, raider)
            }),
            earns,
            "a {kind:?} lost"
        );
    }
}

/// A Stake lost to its own side's unit, or to nobody's, earns nothing.
#[test]
fn a_stake_lost_to_no_enemy_earns_nothing() {
    assert!(
        !lost(&|raid| {
            let (post, middle) = (raid.post, raid.middle);
            let own = field(&mut raid.runner, OURS, post, UnitKind::Raider, middle);
            let own = AssetId::of_unit(own).expect("a unit's id");
            raid.falls_to(DamageTarget::Beacon(post), OURS, own)
        }),
        "to its own side"
    );
    assert!(
        !lost(&|raid| {
            let post = raid.post;
            raid.runner
                .world_mut()
                .request_damage(DamageOrder {
                    target: DamageTarget::Beacon(post),
                    amount: Damage::new(1_000_000).expect("a damage"),
                    by: SeatId::NEUTRAL,
                    source: None,
                })
                .expect("the damage queue has room");
            raid.runner.step().expect("the tick runs").expect("a tick");
            raid.runner.world().warnings().is_unwarned(OURS)
        }),
        "to a collapse"
    );
}

/// A licensed building's home Stake is another pair of eyes than its own: a
/// raider that Stake had in sight before the building did was told of.
#[test]
fn a_buildings_stake_that_saw_the_raid_first_was_a_warning() {
    for first in [false, true] {
        let mut raid = Raid::new(LONG);
        let [x, y] = raid.middle;
        let post = raid.post;
        let world = raid.runner.world_mut();
        let at = world.standing_point([x - 4, y, 0]);
        let spire = world
            .raise_structure(OURS, post, StructureKind::SensorSpire, at)
            .expect("room for a Spire");
        if first {
            raid.at(20, A_DECISION);
        }
        raid.at(10, A_DECISION);
        let raider = AssetId::of_unit(raid.raider).expect("a unit's id");
        assert_eq!(
            raid.falls_to(DamageTarget::Structure(spire), THEIRS, raider),
            !first,
            "its Stake saw it first: {first}"
        );
    }
}

/// A seat that holds the licence, or is out of the match, has nothing to earn.
#[test]
fn a_seat_with_nothing_to_earn_notes_no_loss() {
    let mut raid = Raid::new(LONG);
    assert!(
        raid.runner
            .world_mut()
            .award_licence_directly(OURS, Licence::SensorSpire, 1)
    );
    raid.at(20, A_DECISION);
    assert!(!raid.post_falls(), "it holds the licence");

    let mut raid = Raid::new(LONG);
    raid.at(20, A_DECISION);
    assert!(raid.post_falls());
    let core = core_of(raid.runner.world(), OURS);
    let raider = AssetId::of_unit(raid.raider).expect("a unit's id");
    assert!(
        !raid.falls_to(DamageTarget::Beacon(core), THEIRS, raider),
        "out of the match, it earns nothing"
    );
}

/// The save's bit of a warning that keeps a word, and of one whose unit is out
/// of sight.
const WARNED: u8 = 1;
const OUT_OF_SIGHT: u8 = 2;

/// A Push holding every kind of row the warnings keep: a unit in the post's sight, one
/// out of it that a scout told of, and a seat that lost a building unwarned. And
/// a second building the seat lost, which its row does not name.
fn a_full_save() -> (Runner, Snapshot, u32) {
    let mut raid = Raid::new(LONG);
    let [x, y] = raid.middle;
    let theirs = core_of(raid.runner.world(), THEIRS);
    let second = field(
        &mut raid.runner,
        THEIRS,
        theirs,
        UnitKind::Raider,
        [x - 10, y],
    );
    let picket = stake(&mut raid.runner, OURS, [x - 40, y]);
    let (post, raider) = (raid.post, raid.raider);
    assert!(
        raid.runner
            .world_mut()
            .lay_cable_directly(OURS, post, picket)
    );
    let at = raid.runner.world().standing_point([x - 4, y + 1, 0]);
    let spire = raid
        .runner
        .world_mut()
        .raise_structure(OURS, post, StructureKind::ResonanceSpire, at)
        .expect("room for a Spire");
    let other = building(&mut raid, (OURS, post), StructureKind::SensorSpire, -4);
    raid.hold(&[(raider, [x - 60, y]), (second, [x - 10, y])], A_DECISION);
    raid.hold(
        &[(raider, [x - 20, y]), (second, [x, y - 70])],
        PAST_THE_STRIKE_OFF,
    );
    let third = field(
        &mut raid.runner,
        THEIRS,
        theirs,
        UnitKind::Raider,
        [x - 10, y],
    );
    raid.hold(&[(raider, [x - 20, y]), (third, [x - 10, y])], A_DECISION);
    let killer = AssetId::of_unit(third).expect("a unit's id");
    raid.runner
        .world_mut()
        .request_damage(DamageOrder {
            target: DamageTarget::Structure(other),
            amount: Damage::new(1_000_000).expect("a damage"),
            by: THEIRS,
            source: Some(killer),
        })
        .expect("the damage queue has room");
    assert!(raid.falls_to(DamageTarget::Structure(spire), THEIRS, killer));
    let save = Snapshot::capture(raid.runner.world()).expect("between ticks");
    assert!(save.warnings.iter().any(|row| row.5 == WARNED && row.2 > 0));
    assert!(save.warnings.iter().any(|row| row.5 & OUT_OF_SIGHT != 0));
    let [spire, other] = [spire, other].map(|id| AssetId::of_structure(id).expect("an id"));
    assert_eq!(save.unwarned, vec![(0, spire.raw())], "the first it lost");
    assert!(
        save.pictures
            .groups
            .struck_told
            .iter()
            .any(|row| row.2 == 1),
        "a unit struck off, and when it was told of"
    );
    (raid.runner, save, other.raw())
}

fn resumed(save: &Snapshot) -> Result<Runner, SnapshotError> {
    let mut world = pushes_of(LONG);
    save.restore_into(&mut world)?;
    Ok(Runner::new(world).unwrap_or_else(|error| panic!("{error}")))
}

/// The warnings, the unwarned seats and the ticks of what was struck off are
/// saved and hashed: a match resumed from its save plays on to the same chain,
/// and each moves the hash.
#[test]
fn the_warnings_round_trip_and_are_hashed() {
    let (runner, mut save, other) = a_full_save();
    let bytes = save.to_bytes().expect("encoding");
    let decoded = Snapshot::from_bytes(&bytes).expect("decoding");
    let mut back = pushes_of(LONG);
    decoded.restore_into(&mut back).expect("restoring");
    let mut on = runner.world().clone();
    assert_eq!(back.state_hash(), on.state_hash());
    assert_eq!(back.warnings(), on.warnings());
    let mut enc = Enc::with_capacity(64 * 1024);
    for _ in 0..A_DECISION {
        assert_eq!(
            back.step(&mut enc).expect("a tick"),
            on.step(&mut enc).expect("a tick")
        );
    }
    let changes: [Change; 6] = [
        ("when it came into sight", |s| s.warnings[0].2 -= 1),
        ("a warning's word", |s| {
            s.warnings[0].3 = 1;
            s.warnings[0].5 |= WARNED;
        }),
        ("when it was found out of sight", |s| {
            s.warnings[0].4 = s.tick;
            s.warnings[0].5 |= OUT_OF_SIGHT;
        }),
        ("a warning", |s| {
            s.warnings.pop();
        }),
        ("an unwarned seat", |s| s.unwarned.clear()),
        ("a struck contact's word", |s| {
            s.pictures.groups.struck_told.fill((0, 0, 0));
        }),
    ];
    let hash = runner.world().state_hash();
    for (what, change) in changes {
        let mut other = save.clone();
        change(&mut other);
        let mut world = pushes_of(LONG);
        other
            .restore_into(&mut world)
            .unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_ne!(world.state_hash(), hash, "{what} is hashed");
    }
    save.unwarned[0].1 = other;
    let mut world = pushes_of(LONG);
    save.restore_into(&mut world).expect("it fell too");
    assert_ne!(world.state_hash(), hash, "what it lost is hashed");
}

/// A change to a save, and what it is.
type Change = (&'static str, fn(&mut Snapshot));

/// A change to a save, what it is, and whether the refusal is the one it earns.
type Broken = (&'static str, fn(&mut Snapshot), fn(&SnapshotError) -> bool);

fn ragged(error: &SnapshotError) -> bool {
    matches!(error, SnapshotError::Ragged(_))
}

fn range(error: &SnapshotError) -> bool {
    matches!(error, SnapshotError::OutOfRange(_))
}

const BROKEN: [Broken; 22] = [
    (
        "a warning twice",
        |s| s.warnings.insert(0, s.warnings[0]),
        ragged,
    ),
    ("warnings out of order", |s| s.warnings.reverse(), ragged),
    (
        "a warning of a unit's",
        |s| s.warnings[0].0 = s.warnings[0].1,
        range,
    ),
    (
        "a warning of a Stake",
        |s| s.warnings[0].1 = s.warnings[0].0,
        range,
    ),
    (
        "a warning of a Stake never placed",
        |s| s.warnings[0].0 = (1 << 28) | 0xfff,
        range,
    ),
    (
        "a warning of a unit never made",
        |s| s.warnings[0].1 = 0xfff,
        range,
    ),
    (
        "a warning of the watcher's own side",
        |s| {
            let own = s
                .unit_seat
                .iter()
                .position(|seat| *seat == 0)
                .expect("a unit");
            s.warnings[0].1 = s.unit_id[own];
        },
        range,
    ),
    (
        "a word not yet told",
        |s| {
            s.warnings[0].3 = s.tick + 1;
            s.warnings[0].5 |= WARNED;
        },
        range,
    ),
    (
        "found out of sight later than now",
        |s| {
            s.warnings[0].4 = s.tick + 1;
            s.warnings[0].5 |= OUT_OF_SIGHT;
        },
        range,
    ),
    (
        "come into sight later than now",
        |s| s.warnings[0].2 = s.tick + 1,
        range,
    ),
    (
        "found out of sight as it came",
        |s| {
            s.warnings[0].4 = s.warnings[0].2;
            s.warnings[0].5 |= OUT_OF_SIGHT;
        },
        range,
    ),
    (
        "a word told after it was found out of sight",
        |s| {
            let (_, _, came, told, out, kept) = &mut s.warnings[0];
            (*told, *out) = (s.tick, *came + 1);
            *kept = WARNED | OUT_OF_SIGHT;
        },
        range,
    ),
    (
        "a word the row says it does not keep",
        |s| {
            s.warnings[0].3 = 1;
            s.warnings[0].5 = 0;
        },
        range,
    ),
    (
        "a warning that keeps a third thing",
        |s| s.warnings[0].5 |= 4,
        range,
    ),
    (
        "an unwarned seat twice",
        |s| s.unwarned.push(s.unwarned[0]),
        ragged,
    ),
    (
        "a seat the match has not got",
        |s| s.unwarned[0].0 = 2,
        range,
    ),
    (
        "a loss of a unit",
        |s| s.unwarned[0].1 = s.warnings[0].1,
        range,
    ),
    (
        "a loss of what still stands",
        |s| s.unwarned[0].1 = s.warnings[0].0,
        range,
    ),
    (
        "an unwarned seat that holds the licence",
        |s| {
            s.licence_seat = vec![0];
            s.licence_kind = vec![u8::try_from(sensor_spire_id()).expect("a byte")];
            s.licence_round = vec![1];
        },
        range,
    ),
    (
        "a struck contact told of later than now",
        |s| {
            let tick = s.tick;
            s.pictures.groups.struck_told.fill((tick + 1, 1, 1));
        },
        range,
    ),
    (
        "a struck contact told of sooner than it was seen",
        |s| s.pictures.groups.struck_told.fill((1, 2, 1)),
        range,
    ),
    (
        "a struck contact with no column for when it was told of",
        |s| {
            s.pictures.groups.struck_told.pop();
        },
        ragged,
    ),
];

/// Every state of the warnings no run writes is refused, and nothing is written.
#[test]
fn a_restore_refuses_warnings_no_run_writes() {
    let (_, save, _) = a_full_save();
    for (what, change, earned) in BROKEN {
        let mut broken = save.clone();
        change(&mut broken);
        match resumed(&broken) {
            Err(error) => assert!(earned(&error), "{what}: {error}"),
            Ok(_) => panic!("{what} was restored"),
        }
    }
}

/// The tables hold a row for every pair a match can make and refuse one more.
#[test]
fn a_restore_refuses_more_warnings_than_a_match_can_make() {
    use pharmakos_sim::warning::{UnwarnedRow, WarningRefused, WarningRow, WarningTable};
    let row = |unit| WarningRow {
        watcher: 1 << 28,
        unit,
        came: 0,
        told: None,
        out: None,
    };
    let lost = |seat| UnwarnedRow { seat, lost: 1 };
    let mut table = WarningTable::with_room(2, 2);
    assert_eq!(table.restore(vec![row(1), row(2)], vec![lost(1)]), Ok(()));
    assert_eq!(
        table.restore(vec![row(1), row(2), row(3)], Vec::new()),
        Err(WarningRefused::OverRoom { rows: 3, room: 2 })
    );
    assert_eq!(
        table.restore(Vec::new(), vec![lost(2)]),
        Err(WarningRefused::Unseated { seat: 2 })
    );
    assert_eq!(table.rows().len(), 2, "a refused restore writes nothing");
    assert_eq!(table.unwarned(), &[lost(1)]);
}

/// Spec section 8: three standing Stakes at a settlement, the core among them, earn the
/// Radio Mast's licence, once. Two do not, nor do a rival's three; a dark one counts, and
/// one that fell does not.
#[test]
fn three_stakes_earn_the_mast() {
    let mast = i64::from(i32::from(Licence::RadioMast));
    for (stakes, dark, falls, earns) in [
        (1, false, false, false),
        (2, false, false, true),
        (2, true, false, true),
        (2, false, true, false),
    ] {
        let mut runner = Runner::new(world(2)).unwrap_or_else(|error| panic!("{error}"));
        let [x, y, _] = at_of(runner.world(), core_of(runner.world(), SeatId::new(0)));
        let (x, y) = (x.floor_voxels(), y.floor_voxels());
        let raised: Vec<BeaconId> = (0..stakes)
            .map(|n| stake(&mut runner, SeatId::new(0), [x + 30 + 12 * n, y + 30]))
            .collect();
        if dark {
            runner.world_mut().set_dormant(raised[0], true);
        }
        if falls {
            runner
                .world_mut()
                .request_damage(DamageOrder {
                    target: DamageTarget::Beacon(raised[0]),
                    amount: Damage::new(1_000_000).expect("a positive amount"),
                    by: SeatId::new(1),
                    source: None,
                })
                .expect("filed");
        }
        let mut feed = Vec::new();
        play_segment(&mut runner, &mut feed);
        play_segment(&mut runner, &mut feed);
        let expected: &[(u8, i64)] = if earns { &[(0, mast)] } else { &[] };
        let told: Vec<(u8, i64)> = awards(&feed)
            .into_iter()
            .filter(|(_, licence)| *licence == mast)
            .collect();
        assert_eq!(
            told, expected,
            "{stakes} Stakes beside the core, {dark} {falls}"
        );
        assert_eq!(
            runner
                .world()
                .licences()
                .holds(SeatId::new(0), Licence::RadioMast),
            earns
        );
    }
}
