// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the hearing of voices does when its share of a tick is spent, which no small scene
//! reaches with a match's own share: so these set a smaller one. The rest is in
//! `tests/voices.rs`.

#![allow(
    clippy::indexing_slicing,
    reason = "a test reads the rows it has just made; one that is not there is a failure"
)]

use super::{DamageOrder, DamageTarget, World};
use crate::air::{Patch, Square, Strength};
use crate::ears::{Heard, SoundKind};
use crate::holdfast::Press;
use crate::knowledge::AssetId;
use crate::math::quantity::Damage;
use crate::picture::Holder;
use crate::say::{ForWhom, SayEntry, SayList, Says, What, When};
use crate::seams::MandateKind;
use crate::snapshot::Snapshot;
use crate::tables::{BeaconId, PRIORITY_NORMAL, SeatId, StructureKind, UnitId, UnitKind};
use crate::voice::{BEAT_TICKS, PAIR_WORK, PageLength, Share};
use crate::voices::{Listener, VoicesFile};
use crate::{MatchSettings, RulesTable, Runner, WorldConfig};
use core::cell::Cell;

thread_local! {
    static SHARE: Cell<Option<u32>> = const { Cell::new(None) };
}

/// The share this thread's test set.
pub(super) fn share() -> Option<Share> {
    SHARE.get().map(Share::holding)
}

/// So small that a turn takes many ticks.
const SMALL: u32 = 700;

const SEATS: [SeatId; 2] = [SeatId::new(0), SeatId::new(1)];

fn some<T>(it: Option<T>) -> T {
    it.unwrap_or_else(|| panic!("nothing"))
}

fn world() -> World {
    let path = some(crate::default_rules_path());
    let rules = RulesTable::load(&path).unwrap_or_else(|error| panic!("{error}"));
    let mut message = rules.message().clone();
    if let Some(power) = message.power.as_mut() {
        power.core_surplus_kw = 1_000;
        power.map_ceiling_kw = 10_000;
    }
    if let Some(radio) = message.radio.as_mut() {
        radio.unit_voice_room = 20;
    }
    World::new(&WorldConfig {
        match_seed: 0x00F1_2E00_0B0E_0001,
        seats: 2,
        rules: RulesTable::from_message(&message).unwrap_or_else(|error| panic!("{error}")),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![600_000],
            round_limit: 1,
            first_round: None,
        },
    })
    .unwrap_or_else(|error| panic!("{error}"))
}

/// Two seats' posts in the middle of the map, each with a crowd of scouts in the field
/// that hear the other's.
struct Scene {
    runner: Runner,
    posts: [BeaconId; 2],
    crowds: [Vec<UnitId>; 2],
    held: Vec<(UnitId, [i32; 2])>,
}

const CROWD: i32 = 8;

impl Scene {
    fn new() -> Scene {
        SHARE.set(None);
        let mut runner = Runner::new(world()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true));
        let world = runner.world_mut();
        let cores = SEATS.map(|seat| {
            let core = some(crate::power::core_of(world, seat));
            let [x, y, _] = some(crate::defend::live_beacon_at(world, core));
            [x.floor_voxels(), y.floor_voxels()]
        });
        let [[ax, ay], [bx, by]] = cores;
        let [x, y] = [i32::midpoint(ax, bx), i32::midpoint(ay, by)];
        let mut scene_held = Vec::new();
        let entry = SayEntry {
            what: What::UnderAttack,
            for_whom: ForWhom::Murmur,
            when: When::AtOnce,
        };
        let mut units = SayList::SILENT;
        assert_eq!(units.add(entry), Ok(()));
        let says = Says {
            stake: SayList::SILENT,
            units,
        };
        let mut raise = |seat: SeatId, across: i32, into: i32| {
            let at = world.standing_point([x + across, y, 0]);
            let post =
                some(world.place_beacon_directly(seat, at, MandateKind::Survey, PRIORITY_NORMAL));
            for press in [Press::Vouch, Press::Commission] {
                assert!(world.press_directly(post, press));
            }
            assert_eq!(world.put_on_the_air(post, PageLength::Sixteen), Ok(()));
            assert_eq!(world.set_say_directly(post, says), Ok(()));
            let crowd: Vec<UnitId> = (0..CROWD)
                .map(|n| {
                    let unit = some(world.field_unit(seat, post, UnitKind::Scout, at));
                    let place = [x + across + into + 4 * (n % 2), y + 5 * n - 18];
                    scene_held.push((unit, [x + across, y], place));
                    unit
                })
                .collect();
            (post, crowd)
        };
        let (ours, theirs) = (raise(SEATS[0], -50, 42), raise(SEATS[1], 50, -46));
        let mut scene = Scene {
            runner,
            posts: [ours.0, theirs.0],
            crowds: [ours.1, theirs.1],
            held: scene_held.iter().map(|it| (it.0, it.1)).collect(),
        };
        scene.play(8);
        scene.held = scene_held.iter().map(|it| (it.0, it.2)).collect();
        scene.play(8);
        let now = scene.now();
        scene.play(BEAT_TICKS - now % BEAT_TICKS);
        scene
    }

    fn world(&self) -> &World {
        self.runner.world()
    }

    fn now(&self) -> u32 {
        self.world().tick().raw()
    }

    fn hold(&mut self) {
        for (unit, [x, y]) in &self.held {
            let at = self.runner.world().standing_point([*x, *y, 0]);
            self.runner.world_mut().place_unit_directly(*unit, at);
        }
    }

    fn play(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.hold();
            assert!(matches!(self.runner.step(), Ok(Some(_))));
            self.runner.clear_events();
        }
    }

    /// Every unit of `seat` is hit at once.
    fn burst(&mut self, seat: usize) {
        let gun = AssetId::of_beacon(self.posts[1 - seat]);
        for unit in self.crowds[seat].clone() {
            let order = DamageOrder {
                target: DamageTarget::Unit(unit),
                amount: Damage::new(1).unwrap_or_else(|_| panic!("damage")),
                by: SEATS[1 - seat],
                source: gun.ok(),
            };
            assert!(self.runner.world_mut().request_damage(order).is_ok());
        }
    }

    fn save(&self) -> Snapshot {
        Snapshot::capture(self.world()).unwrap_or_else(|error| panic!("{error}"))
    }

    fn voices(&self) -> VoicesFile {
        VoicesFile::of(self.world().voices())
    }

    /// Every voice row every one of both crowds and posts holds, without when it was told.
    fn rows(&self) -> Vec<(u32, Patch, Strength, SoundKind)> {
        let world = self.world();
        let units = self
            .crowds
            .iter()
            .flatten()
            .map(|unit| world.unit_heard(*unit));
        let posts = self.posts.iter().map(|post| world.beacon_heard(*post));
        let rows = units.chain(posts).flatten().filter(|row| row.is_a_voice());
        rows.map(|row| (row.noise, row.patch, row.strength, row.sounds_like))
            .collect()
    }

    fn waits(&self) -> bool {
        let board = self.world().voices().on_the_board();
        board > 0 && self.world().asked_by_all() < board
    }
}

/// What a burst leaves everybody with is the same on a small share as on a whole one: the
/// rest waits its turn and loses nothing.
#[test]
fn nothing_unheard_is_lost_by_waiting() {
    let run = |share: Option<u32>| {
        let mut scene = Scene::new();
        scene.burst(0);
        scene.burst(1);
        // Everybody has spoken before anybody hears, so both runs have the same calls.
        SHARE.set(Some(0));
        scene.play(30);
        SHARE.set(share);
        let mut waited = 0;
        for _ in 0..200 {
            scene.play(1);
            waited += u32::from(scene.waits());
        }
        assert!(!scene.waits(), "the backlog is done");
        assert_eq!(scene.world().voices_unasked(), 0);
        (scene.rows(), waited)
    };
    let (whole, a_little) = run(None);
    let (small, longer) = run(Some(SMALL));
    assert!(whole.len() > 20, "{}", whole.len());
    assert!(longer > a_little + 10, "{longer}, {a_little}");
    assert_eq!(whole, small);
}

/// No seat goes past its share of a tick by more than one listener's rooms and one line.
#[test]
fn a_tick_spends_no_more_than_its_share() {
    let mut scene = Scene::new();
    scene.burst(0);
    scene.burst(1);
    SHARE.set(Some(SMALL));
    let mut most = 0;
    for _ in 0..200 {
        let before = scene.voices();
        scene.play(1);
        let after = scene.voices();
        // Of each seat, how many voices its units were asked of this tick.
        for seat in 0..2 {
            let rows = scene.crowds[seat].iter().map(|unit| {
                let row = scene.world().units().row_of(*unit);
                row.unwrap_or_else(|_| panic!("a row")).index()
            });
            let stakes = scene.world().beacons().frees().len();
            let asked: usize = rows
                .filter_map(|row| {
                    let of = |file: &VoicesFile| file.listeners.get(stakes + row).copied();
                    let (from, to) = (of(&before)?, of(&after)?);
                    let place = |at: (u32, Option<u32>)| {
                        let at = Listener {
                            through: at.0,
                            past: at.1,
                        };
                        crate::voices::place_on(&scene.world().voices().board, at)
                    };
                    Some(place(to).saturating_sub(place(from)))
                })
                .sum();
            most = most.max(asked);
            let pairs = crate::math::index::count(asked);
            assert!(pairs * PAIR_WORK <= SMALL + PAIR_WORK, "{asked}");
        }
    }
    assert!(most > 0);
    // And a line is charged what it reads.
    let mut share = Share::holding(10_000);
    let ends = SEATS.map(|seat| {
        let post = scene.posts[usize::from(seat.raw())];
        let at = some(crate::defend::live_beacon_at(scene.world(), post));
        some(crate::sight::end(
            at,
            scene.world().rules().beacon_row().heights.eye,
        ))
    });
    let sound = crate::air::Sound::new(
        crate::voice::SHOUT,
        (ends[0], crate::air::Aerial::SET),
        (ends[1], crate::air::Aerial::SET),
        crate::air::Floor::QUIET,
    );
    let read = scene.world().land().heights.walk(ends[0], ends[1]).read;
    assert!(read > 0);
    super::voices::over_the_ground(
        &sound,
        (ends[0], ends[1]),
        scene.world().land().heights,
        Some(&mut share),
    );
    assert_eq!(share.left(), 10_000 - crate::voice::LINE_WORK - read);
}

/// One seat's listeners are each asked on their own turn, however far behind the other's
/// are.
#[test]
fn one_seats_traffic_delays_no_other_seats_hearing() {
    let places = |crowd: bool| {
        let mut scene = Scene::new();
        if crowd {
            scene.play(BEAT_TICKS);
        } else {
            // The other seat's crowd goes home and has nothing to hear.
            for (unit, at) in &mut scene.held {
                if scene.crowds[0].contains(unit) {
                    at[0] -= 42;
                }
            }
            scene.play(12);
            let now = scene.now();
            scene.play(BEAT_TICKS - now % BEAT_TICKS);
        }
        // One of theirs speaks, and only the one post of theirs is watched.
        scene.burst(1);
        SHARE.set(Some(SMALL));
        let mut behind = 0;
        for _ in 0..60 {
            scene.play(1);
            behind += u32::from(scene.waits());
        }
        // Each row with the tick it was heard on.
        let world = scene.world();
        let units = scene.crowds[1].iter().map(|unit| world.unit_heard(*unit));
        let rows = units.chain([world.beacon_heard(scene.posts[1])]).flatten();
        let rows: Vec<Heard> = rows.filter(|row| row.is_a_voice()).copied().collect();
        (rows, behind)
    };
    let ((with, longer), (without, a_little)) = (places(true), places(false));
    assert!(!with.is_empty());
    assert!(
        longer > a_little,
        "the other seat's are behind: {longer}, {a_little}"
    );
    assert_eq!(with, without);
}

/// A match saved on any tick of a backlog, and resumed, asks the same of the same in the
/// same order; and a crater on the way changes the ground for both alike.
#[test]
fn a_save_in_mid_backlog_asks_the_same_lines_in_the_same_order() {
    let mut scene = Scene::new();
    scene.burst(0);
    scene.burst(1);
    SHARE.set(Some(SMALL));
    let mut saved_while_it_waited = 0;
    for tick in 0..120 {
        if tick == 20 {
            let [x, y] = scene.held[0].1;
            let top = scene.world().standing_point([x + 3, y, 0])[2].floor_voxels();
            for z in top - 4..top {
                let edit = crate::voxels::VoxelEdit::Set {
                    at: [x + 3, y, z],
                    material: crate::voxels::Material::AIR,
                    by: None,
                };
                assert!(scene.runner.world_mut().request_voxel_edit(edit).is_ok());
            }
        }
        if !scene.waits() || tick % 4 != 1 {
            scene.play(1);
            continue;
        }
        saved_while_it_waited += 1;
        scene.hold();
        let save = scene.save();
        let mut other = world();
        assert_eq!(save.restore_into(&mut other), Ok(()));
        let other = Runner::new(other);
        let mut other = other.unwrap_or_else(|error| panic!("{error}"));
        for _ in 0..3 {
            scene.hold();
            for (unit, [x, y]) in &scene.held {
                let at = other.world().standing_point([*x, *y, 0]);
                other.world_mut().place_unit_directly(*unit, at);
            }
            assert!(matches!(scene.runner.step(), Ok(Some(_))));
            assert!(matches!(other.step(), Ok(Some(_))));
            let (here, there) = (scene.world(), other.world());
            assert_eq!(here.voices(), there.voices(), "{tick}");
            assert_eq!(here.state_hash(), there.state_hash(), "{tick}");
        }
    }
    assert!(saved_while_it_waited > 5, "{saved_while_it_waited}");
}

/// Whoever's turn came first goes first, however late it is: one due on 101 and not asked
/// by 110 goes before one due on 103, whose row is lower.
#[test]
fn the_longest_wait_goes_first() {
    let mut scene = Scene::new();
    scene.burst(1);
    scene.play(3);
    let world = scene.runner.world_mut();
    let now = world.tick.raw();
    assert!(world.voices.on_the_board() > 0);
    let rows: Vec<usize> = scene.crowds[0]
        .iter()
        .map(|unit| {
            world
                .units
                .row_of(*unit)
                .unwrap_or_else(|_| panic!("a row"))
                .index()
        })
        .collect();
    // All done but two, and of those the higher row's turn came before the lower's.
    let done = Listener {
        through: now,
        past: None,
    };
    for slot in world
        .voices
        .stakes
        .iter_mut()
        .chain(world.voices.units.iter_mut())
    {
        *slot = done;
    }
    let round = crate::ears::ROUND_TICKS;
    let turn = |row: usize| crate::math::index::count(row) % round;
    let (low, high) = (rows[0], rows[1]);
    let due = |row: usize, late: u32| Listener {
        through: some((1..=round).map(|back| now - late - back).find(|through| {
            let at = Listener {
                through: *through,
                past: None,
            };
            at.due(turn(row)) == at.through + 1
        })),
        past: None,
    };
    world.voices.units[low] = due(low, 0);
    world.voices.units[high] = due(high, 20);
    SHARE.set(Some(1));
    world.hear_the_voices();
    assert_ne!(world.voices.units[high], due(high, 20), "it was asked");
    assert_eq!(world.voices.units[low], due(low, 0), "it waits");
}

/// A call nobody had the time to ask about makes way a beat after it was made, and so does
/// its place on the air page: both are counted.
#[test]
fn a_call_a_beat_old_makes_way_and_is_counted() {
    let mut scene = Scene::new();
    scene.burst(0);
    scene.burst(1);
    SHARE.set(Some(0));
    scene.play(BEAT_TICKS - 20);
    let calls = scene.voices().board.len();
    assert!(calls > 2);
    assert_eq!(scene.world().voices_unasked(), 0);
    let every_waits = scene.voices();
    assert_eq!(every_waits.waiting.len(), calls);
    for _ in 0..60 {
        scene.play(1);
        let now = scene.now();
        assert!(
            scene
                .voices()
                .board
                .iter()
                .all(|row| now - row.tick < BEAT_TICKS)
        );
        // And what this writes loads.
        assert_eq!(scene.save().restore_into(&mut world()), Ok(()));
        if !scene.now().is_multiple_of(10) {
            scene.play(4);
        }
    }
    let gone = scene.world().voices_unasked();
    assert!(
        gone >= u64::from(crate::math::index::count(calls)),
        "{gone}, {calls}"
    );
    let uncounted: u32 = scene.voices().counts.iter().map(|row| row.5).sum();
    assert!(uncounted >= crate::math::index::count(calls));
}

/// A Mast of seat 1's stands `across` of seat 0's post.
fn a_mast(scene: &mut Scene, across: i32, up: i32) -> u32 {
    let post = scene.posts[1];
    let world = scene.runner.world_mut();
    let at = some(crate::defend::live_beacon_at(world, scene.posts[0]));
    let [x, y] = [at[0].floor_voxels() + across, at[1].floor_voxels() + up];
    let at = world.standing_point([x, y, 0]);
    let mast = some(world.raise_structure(SEATS[1], post, StructureKind::RadioMast, at));
    AssetId::of_structure(mast).map_or_else(|_| panic!("an id"), AssetId::raw)
}

fn carried(scene: &Scene) -> u32 {
    let counts = scene.world().voices().counts_of(0);
    counts.iter().map(|row| row.carried).sum()
}

/// A call that waits to be counted is counted by what is known then; and as a Push ends,
/// all that still wait are.
#[test]
fn a_mast_found_while_a_call_waits_is_counted_as_then_known() {
    let mut scene = Scene::new();
    SHARE.set(Some(0));
    scene.burst(0);
    scene.play(20);
    let calls = scene.world().voices().waiting_of(0).len();
    assert!(calls > 1);
    a_mast(&mut scene, 60, 10);
    assert_eq!(carried(&scene), 0);
    scene.runner.world_mut().know_buildings_directly(SEATS[0]);
    scene.runner.world_mut().finish_the_air_page();
    assert_eq!(scene.world().voices().waiting_of(0), []);
    assert_eq!(usize::try_from(carried(&scene)), Ok(calls));
}

/// A Mast out of a call's reach is no answer for the next.
#[test]
fn a_mast_out_of_reach_does_not_end_the_count() {
    for near in [false, true] {
        let mut scene = Scene::new();
        SHARE.set(Some(0));
        scene.burst(0);
        scene.play(20);
        let calls = scene.world().voices().waiting_of(0).len();
        a_mast(&mut scene, 190, 0);
        if near {
            a_mast(&mut scene, 60, 10);
        }
        let world = scene.runner.world_mut();
        world.know_buildings_directly(SEATS[0]);
        world.finish_the_air_page();
        let counted = if near { calls } else { 0 };
        assert_eq!(usize::try_from(carried(&scene)), Ok(counted));
    }
}

/// The Mast a count goes on from may be struck off the list meanwhile: the next is asked
/// about all the same.
#[test]
fn an_enemy_mast_struck_from_the_list_skips_no_other() {
    let mut scene = Scene::new();
    SHARE.set(Some(0));
    scene.burst(0);
    scene.play(20);
    let calls = scene.world().voices().waiting_of(0).len();
    let first = a_mast(&mut scene, 60, 10);
    let second = a_mast(&mut scene, 60, 20);
    assert!(first < second);
    scene.runner.world_mut().know_buildings_directly(SEATS[0]);
    let world = scene.runner.world_mut();
    world.voices.asked_up_to(0, first);
    // The first goes from what the seat knows, and every row after it moves up.
    assert!(
        world
            .enemy_mast_after(SEATS[0], 0)
            .is_some_and(|(mast, _)| mast == first)
    );
    assert!(
        world
            .enemy_mast_after(SEATS[0], first)
            .is_some_and(|(mast, _)| mast == second)
    );
    assert!(world.enemy_mast_after(SEATS[0], second).is_none());
    world.finish_the_air_page();
    assert_eq!(usize::try_from(carried(&scene)), Ok(calls));
}

/// Of a holder's machines in one square one asks, and the others go on from where it is:
/// so whichever of them asks next, as the first falls, goes dark or walks off, misses
/// nothing and is asked nothing twice.
#[test]
fn a_second_ear_that_becomes_the_first_goes_on_from_its_place() {
    let mut scene = Scene::new();
    // Two of a crowd back at their post, in its square.
    let home = scene.held[0].0;
    let post = scene.posts[0];
    let at = some(crate::defend::live_beacon_at(scene.world(), post));
    let [x, y] = [at[0].floor_voxels(), at[1].floor_voxels()];
    for (_, place) in scene.held.iter_mut().take(2) {
        *place = [x, y];
    }
    scene.play(12);
    let world = scene.runner.world_mut();
    let (stake, unit) = (
        world
            .beacons
            .row_of(post)
            .unwrap_or_else(|_| panic!("a row"))
            .index(),
        world
            .units
            .row_of(home)
            .unwrap_or_else(|_| panic!("a row"))
            .index(),
    );
    let place = Listener {
        through: world.tick.raw(),
        past: Some(3),
    };
    world.voices.stakes[stake] = place;
    let mut ears = crate::reserved::Reserved::default();
    world.find_ears(&mut ears);
    world.second_ears_follow(&ears);
    assert_eq!(
        world.voices.units[unit], place,
        "the unit follows the Stake"
    );
    // The Stake is no ear any more, and the unit asks next: from where the two were.
    let first = ears.iter().position(|ear| ear.3 == stake && ear.2.0 == 0);
    let back = ears.remove(some(first));
    world.second_ears_follow(&ears);
    assert_eq!(world.voices.units[unit], place);
    // It goes on alone, and the Stake comes back: that begins from now, and the unit never
    // goes back to what it was asked of.
    let further = Listener {
        through: place.through + 1,
        past: None,
    };
    world.voices.units[unit] = further;
    ears.insert(0, back);
    ears.sort_unstable();
    world.second_ears_follow(&ears);
    assert_eq!(world.voices.units[unit], further);
}

/// Whatever is said and heard, late or not, no machine takes its own call for a
/// stranger's, nor one of its group's that it was told of.
#[test]
fn an_own_call_is_never_a_strangers_after_a_wait() {
    let mut scene = Scene::new();
    SHARE.set(Some(SMALL));
    let now = scene.now();
    // Late in one beat, and early in the next.
    scene.play(BEAT_TICKS - 20 - now % BEAT_TICKS);
    let away = scene.held.clone();
    for tick in 0..120 {
        if tick == 0 || tick == 24 {
            scene.burst(0);
            scene.burst(1);
        }
        // Two walk home in the middle of it, and out again.
        if tick == 30 || tick == 60 {
            let post = some(crate::defend::live_beacon_at(scene.world(), scene.posts[0]));
            let home = [post[0].floor_voxels(), post[1].floor_voxels()];
            for (at, held) in scene.held.iter_mut().enumerate().take(2) {
                held.1 = if tick == 30 { home } else { away[at].1 };
            }
        }
        scene.play(1);
        let world = scene.world();
        for unit in scene.crowds.iter().flatten() {
            let row = world
                .units
                .row_of(*unit)
                .unwrap_or_else(|_| panic!("a row"))
                .index();
            let Some(calls) = world.on_the_air.calls_of_unit(row) else {
                continue;
            };
            let holder = some(world.holder_of_unit_row(row));
            let rows = world.heard_by(holder).iter().filter(|row| row.is_a_voice());
            for heard in rows {
                let its_own = calls.holds(heard.first, heard.source);
                assert!(!its_own, "{tick}: {unit:?} took itself for a stranger");
            }
        }
    }
    let twice = scene.world().voices().log_of(0);
    assert!(twice.len() > scene.crowds[0].len(), "both bursts were said");
}

/// Voices fill rooms of their own: no number of them pushes gunfire out.
#[test]
fn a_busy_air_pushes_no_gunfire_out() {
    let mut scene = Scene::new();
    let unit = scene.crowds[0][0];
    let world = scene.runner.world_mut();
    let row = world
        .units
        .row_of(unit)
        .unwrap_or_else(|_| panic!("a row"))
        .index();
    let holder = some(world.holder_of_unit_row(row));
    assert!(matches!(holder, Holder::Unit(_)));
    let square = some(Square::all().next());
    let now = world.tick.raw();
    let heard = |noise: u32, kind: SoundKind| Heard {
        noise,
        source: square,
        made_by: kind,
        sounds_like: kind,
        patch: Patch::only(square),
        strength: Strength::Clear,
        first: now,
        last: now,
        told: now,
        looked: Patch::EMPTY,
        handed: false,
        announced: false,
    };
    // Two rooms of two lengths.
    assert_ne!(
        world.rules.radio().unit_room,
        world.rules.sensing().unit_ear_room
    );
    world.write_heard(holder, heard(1, SoundKind::Gunfire), true);
    for noise in 2..200 {
        world.write_heard(holder, heard(noise, SoundKind::Scout), true);
    }
    let rows = world.heard_by(holder);
    assert!(rows.iter().any(|row| row.noise == 1 && !row.is_a_voice()));
    let voices = rows.iter().filter(|row| row.is_a_voice()).count();
    assert_eq!(
        voices,
        crate::math::index::row(world.rules.radio().unit_room.get())
    );
}

/// A unit tells its Stake which target it saw go, as it comes to it, and the Stake tells
/// its own group by its list.
#[test]
fn a_target_seen_gone_is_handed_to_the_stake() {
    let mut scene = Scene::new();
    let unit = scene.crowds[0][0];
    let post = scene.posts[0];
    let target = some(AssetId::of_beacon(scene.posts[1]).ok()).raw();
    let world = scene.runner.world_mut();
    let row = some(world.units.row_of(unit).ok()).index();
    let stake = some(world.beacons.row_of(post).ok());
    let at = world.beacons.positions()[stake.index()];
    let place = world.standing_point([40, 40, 0]);
    world.a_target_is_gone(row, target, place);
    assert!(scene.voices().stake_gone.is_empty());
    let home = [at[0].floor_voxels(), at[1].floor_voxels()];
    some(scene.held.iter_mut().find(|held| held.0 == unit)).1 = home;
    scene.play(12);
    let held = scene.voices();
    let told: Vec<(usize, u32)> = held
        .stake_gone
        .iter()
        .map(|row| (crate::math::index::row(row.0), row.1))
        .collect();
    assert_eq!(told, [(stake.index(), target)]);
    assert!(held.unit_gone.is_empty(), "and keeps it no more");
}

/// A unit in the field knows a voice for its own side's that its Stake knew as it left, and
/// none said since.
#[test]
fn a_unit_knows_the_voices_its_stake_knew_as_it_left() {
    let mut scene = Scene::new();
    scene.burst(0);
    SHARE.set(Some(0));
    scene.play(3);
    let world = scene.runner.world_mut();
    let mut voice = world.voices.board[0];
    let row = some(world.units.row_of(scene.crowds[0][1]).ok()).index();
    let post = some(world.beacons.row_of(scene.posts[0]).ok()).index();
    let holder = some(world.holder_of_unit_row(row));
    assert!(matches!(holder, Holder::Unit(_)));
    for (parted, known, knows) in [
        (voice.tick, crate::voices::mark_of(post), true),
        (voice.tick - 1, crate::voices::mark_of(post), false),
        (voice.tick, crate::voices::mark_of(post + 1), false),
        (voice.tick, 0, false),
    ] {
        voice.known = known;
        world.voices.parted[row] = parted;
        assert_eq!(world.is_known_to(&voice, (holder, 0)), knows, "{parted}");
    }
}

/// A raider that finds its target gone on tick after tick was told so once, on the first.
#[test]
fn a_target_is_told_gone_once() {
    let mut scene = Scene::new();
    let unit = scene.crowds[0][0];
    let gone = |scene: &mut Scene| {
        let world = scene.runner.world_mut();
        let row = world.units.row_of(unit);
        let row = row.unwrap_or_else(|_| panic!("a row")).index();
        let at = world.standing_point([40, 40, 0]);
        world.a_target_is_gone(row, 5, at);
        scene.voices().unit_gone
    };
    let first = gone(&mut scene);
    assert_eq!(first.len(), 1);
    scene.play(3);
    assert_eq!(gone(&mut scene), first);
}
