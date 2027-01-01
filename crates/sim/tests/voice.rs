// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How loud a set speaks, on which beat and in what order (M8's `voice0`;
//! `docs/design/m8-plan-voices.md`, sections 2 and 3).

#![allow(
    clippy::expect_used,
    reason = "clippy.toml sets allow-expect-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: a panic lint, not a determinism lint (AGENTS.md section 5)."
)]

use core::num::NonZeroU32;

use pharmakos_sim::air::{Aerial, Aim, Floor, Gain, Loudness, Shape, Sound, Square, Strength};
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Tick;
use pharmakos_sim::sight::line::{self, End};
use pharmakos_sim::voice::{
    BEAT_TICKS, Beat, BeatTicks, COVER_PART, Call, LINE_WORK, MURMUR, PAIR_WORK, PageLength, SHOUT,
    Share, TICK_WORK, Turn, Waiting, held_over,
};

/// A shout, in the voxels a [`Loudness`] is made from.
const LOUDEST: u16 = 192;

/// Every aim there is. Which way each points is found, not named ([`points`]).
const AIMS: [Aim; 8] = [
    Aim::East,
    Aim::SouthEast,
    Aim::South,
    Aim::SouthWest,
    Aim::West,
    Aim::NorthWest,
    Aim::North,
    Aim::NorthEast,
];

const fn end(x: i16, y: i16) -> End {
    End { x, y, height: 1 }
}

fn flat(_: i32, _: i32) -> i32 {
    0
}

fn wall(_: i32, _: i32) -> i32 {
    9
}

/// Lines over the ground `surface` answers.
fn over(surface: impl Fn(i32, i32) -> i32) -> impl Fn(End, End) -> bool {
    move |from, to| line::clear(&surface, from, to)
}

/// The two grounds as one type.
const FLAT: fn(i32, i32) -> i32 = flat;
const WALL: fn(i32, i32) -> i32 = wall;

/// The number a loudness was made from, none past a shout.
fn voxels(loudness: Loudness) -> u16 {
    (0..=LOUDEST)
        .find(|voxels| Loudness::reaching(*voxels) == loudness)
        .expect("no call is louder than a shout")
}

/// The one of the eight whole steps `aim` points along.
fn points(aim: Aim) -> (i32, i32) {
    let dish = Aerial::Plain(Shape::Dish(aim));
    let ahead: Vec<(i32, i32)> = (-1..=1)
        .flat_map(|x| (-1..=1).map(move |y| (x, y)))
        .filter(|step| *step != (0, 0) && dish.gain(step.0, step.1) > Gain::SET)
        .collect();
    assert_eq!(ahead.len(), 1, "{aim:?} points one way");
    ahead.first().copied().expect("one")
}

/// An aerial as the second working has it.
#[derive(Clone, Copy, Debug)]
struct ByHand {
    aerial: Aerial,
    /// Sixteen times its gain where nothing is turned.
    plain: i64,
    /// The way it is turned.
    way: Option<(i32, i32)>,
}

/// Every aerial.
fn aerials() -> Vec<ByHand> {
    let shapes = AIMS
        .map(|aim| (Shape::Dish(aim), Some(points(aim))))
        .into_iter()
        .chain([(Shape::Round, None)]);
    shapes
        .flat_map(|(shape, way)| {
            [(Aerial::Plain(shape), 16), (Aerial::Mast(shape), 64)].map(|(aerial, plain)| ByHand {
                aerial,
                plain,
                way,
            })
        })
        .collect()
}

/// Sixteen times the gain, worked a second way: by how far ahead of the dish and how far
/// to the side of it the column lies, with no sixteenth of a turn in it.
fn gain_by_hand(aerial: &ByHand, to: (i64, i64)) -> i64 {
    let Some((right, up)) = aerial.way else {
        return aerial.plain;
    };
    let (right, up) = (i64::from(right), i64::from(up));
    // The way ahead and the way across it. Along a corner of the compass both are
    // longer by the square root of two, which no comparison of the two feels.
    let ahead = to.0 * right + to.1 * up;
    let aside = (to.0 * up - to.1 * right).abs();
    // The edges are where the directions (12, 5) and (5, 12) lie: 5 aside in 12 from
    // a straight aim, and 7 aside in 17 from a corner one.
    let within = if right == 0 || up == 0 {
        ahead * 5 >= aside * 12
    } else {
        ahead * 7 >= aside * 17
    };
    if within {
        aerial.plain * 4
    } else {
        aerial.plain >> 2
    }
}

/// The least whole loudness by the rule's own words: tried from nothing up, with the
/// strength as `loudness squared times both gains` over `distance squared`, 4 of it
/// needed, and 16 where ground stands between. `None` past a shout.
fn least_by_hand(speaker: &ByHand, mast: &ByHand, away: (i64, i64), ground: bool) -> Option<u16> {
    let gains = gain_by_hand(speaker, away) * gain_by_hand(mast, (-away.0, -away.1));
    let far = (away.0 * away.0 + away.1 * away.1) * if ground { 16 } else { 4 };
    (0..=LOUDEST).find(|loud| i64::from(*loud).pow(2) * gains >= far * 256)
}

/// Columns on, just inside and just outside every edge of every aim, from near to
/// farther than a shout carries, and some between.
fn columns() -> Vec<(i16, i16)> {
    let mut all = Vec::new();
    for far in [1_i16, 2, 3, 8, 15] {
        for (x, y) in [(12, 5), (5, 12), (12, 0), (0, 12), (12, 12)] {
            for (x, y) in [(x, y), (-x, y), (x, -y), (-x, -y)] {
                for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    all.push((x * far + dx, y * far + dy));
                }
            }
        }
    }
    all.extend((-200..=200).step_by(37).flat_map(|x| [(x, 91), (x, -3)]));
    all.extend([(1, 0), (0, -1), (192, 0), (193, 0), (0, 96), (0, 97)]);
    all
}

/// Every aerial at both ends, over open ground and behind a wall: the call is what a
/// second working says it is, the Mast hears it clearly, and one less it does not.
#[test]
fn a_call_is_clear_at_its_mast_and_one_less_is_not() {
    let aerials = aerials();
    let (mut carried, mut short, mut turned) = (0, 0, 0);
    for (x, y) in columns() {
        let away = (i64::from(x), i64::from(y));
        for speaker in &aerials {
            for mast in &aerials {
                for (ground, surface) in [(false, FLAT), (true, WALL)] {
                    let from = (end(100, 100), speaker.aerial);
                    let to = (end(100 + x, 100 + y), mast.aerial);
                    let call = Call::home(from, to, over(surface));
                    let hears = |loud: u16| {
                        Sound::new(Loudness::reaching(loud), from, to, Floor::QUIET).heard(surface)
                            >= Some(Strength::Clear)
                    };
                    // No ground stands between two columns side by side.
                    let ground = ground && x.abs().max(y.abs()) > 1;
                    let least = least_by_hand(speaker, mast, away, ground);
                    let loud = voxels(call.loudness);
                    assert_eq!(
                        call.carries,
                        least.is_some(),
                        "{away:?} {speaker:?} {mast:?} {ground}"
                    );
                    assert_eq!(call.carries, hears(loud));
                    if let Some(least) = least {
                        assert_eq!(loud, least, "{away:?} {speaker:?} {mast:?} {ground}");
                        assert!(loud == 0 || !hears(loud - 1), "one less is not");
                        carried += 1;
                    } else {
                        assert_eq!(call.loudness, SHOUT);
                        short += 1;
                    }
                    turned += i32::from(mast.way.is_some() && speaker.way.is_some());
                }
            }
        }
    }
    assert!(carried > 100_000 && short > 10_000 && turned > 100_000);
}

/// At any distance, and where it falls short it says so.
#[test]
fn a_call_is_never_louder_than_a_shout() {
    for (far, carries) in [(191, true), (192, true), (193, false), (20_000, false)] {
        let call = Call::home(
            (end(0, 0), Aerial::SET),
            (end(far, 0), Aerial::Mast(Shape::Round)),
            over(flat),
        );
        assert!(call.loudness <= SHOUT, "{far}");
        assert_eq!(call.carries, carries, "{far}");
        assert_eq!(call.loudness == SHOUT, far >= 192, "{far}");
    }
    // Behind the ground it falls short from half as far.
    for (far, carries) in [(96, true), (97, false)] {
        let mast = (end(far, 0), Aerial::Mast(Shape::Round));
        let call = Call::home((end(0, 0), Aerial::SET), mast, over(wall));
        assert_eq!(
            call,
            Call {
                loudness: SHOUT,
                carries
            }
        );
    }
}

/// Loudness counts by its square, so four times as loud is twice the reach. The line
/// is asked for once, and only where it can change the answer.
#[test]
fn ground_makes_a_call_four_times_louder() {
    let mast = |far| (end(far, 0), Aerial::Mast(Shape::Round));
    let from = (end(0, 0), Aerial::SET);
    for far in 2..=96 {
        let open = voxels(Call::home(from, mast(far), over(flat)).loudness);
        let behind = voxels(Call::home(from, mast(far), over(wall)).loudness);
        assert_eq!(behind, open * 2, "{far}");
    }
    // Between two sets of one gain the least is even; between others it is rounded up
    // once, after the ground has counted.
    let plain = (end(17, 5), Aerial::Mast(Shape::Round));
    let [open, behind] =
        [FLAT, WALL].map(|surface| voxels(Call::home(from, plain, over(surface)).loudness));
    assert_eq!((open, behind), (18, 36), "17.7 and 35.4, rounded up");

    let never = |x: i32, y: i32| -> i32 { panic!("asked about ({x}, {y})") };
    assert!(!Call::home(from, mast(193), over(never)).carries);
    let asked = std::cell::Cell::new(0);
    let once = |_: i32, _: i32| {
        asked.set(asked.get() + 1);
        0
    };
    assert!(Call::home(from, mast(40), over(once)).carries);
    assert_eq!(asked.get(), 39, "the columns between, once each");
}

/// The dish that faces home, at either end, and at both; and turned away it needs
/// four times as much.
#[test]
fn a_dish_on_home_needs_a_quarter() {
    let east = Shape::Dish(Aim::East);
    let west = Shape::Dish(Aim::West);
    let loud = |speaker: Shape, mast: Shape| {
        voxels(
            Call::home(
                (end(0, 0), Aerial::Plain(speaker)),
                (end(80, 0), Aerial::Mast(mast)),
                over(flat),
            )
            .loudness,
        )
    };
    assert_eq!(loud(Shape::Round, Shape::Round), 80);
    // A quarter of the loudness is half the reach.
    assert_eq!(loud(east, Shape::Round), 40);
    assert_eq!(loud(Shape::Round, west), 40);
    assert_eq!(loud(east, west), 20);
    assert_eq!(loud(west, Shape::Round), 160);
    assert_eq!(loud(west, west), 80);
}

/// The three reaches `signals.md` states, to the voxel.
#[test]
fn a_murmur_and_a_shout_carry_as_far_as_ruled() {
    let heard = |loudness, far, to| {
        Sound::new(
            loudness,
            (end(0, 0), Aerial::SET),
            (end(far, 0), to),
            Floor::QUIET,
        )
        .strength(false)
    };
    let mast = Aerial::Mast(Shape::Round);
    for (loudness, to, clear_to) in [
        (MURMUR, Aerial::SET, 24),
        (MURMUR, mast, 48),
        (SHOUT, Aerial::SET, 96),
        (SHOUT, mast, 192),
    ] {
        assert_eq!(heard(loudness, clear_to, to), Some(Strength::Clear));
        assert_eq!(heard(loudness, clear_to + 1, to), Some(Strength::Faint));
    }
}

#[test]
fn a_page_is_gone_through_from_its_start_again() {
    assert_eq!(BEAT_TICKS, 300, "15 seconds at 20 ticks each");
    for (page, beats) in [
        (PageLength::Sixteen, 16),
        (PageLength::ThirtyTwo, 32),
        (PageLength::SixtyFour, 64),
    ] {
        assert_eq!(u32::from(page.beats()), beats);
        for beat in (0..200).chain([u32::MAX.div_euclid(300)]) {
            for tick in [beat * 300, (beat * 300).saturating_add(299)] {
                let running = Beat::at(Tick::new(tick), BeatTicks::MEASURED);
                assert_eq!(running.raw(), beat);
                assert_eq!(u32::from(running.on(page).raw()), beat % beats);
            }
        }
    }
    // The longest Push, eight minutes, is one page of 32.
    assert_eq!(
        Beat::at(Tick::new(8 * 60 * 20), BeatTicks::MEASURED).raw(),
        32
    );
}

/// A small counter-based generator (`SplitMix64`), the same on every machine.
fn draw(n: u64, limit: u64) -> u64 {
    let mut z = n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)).rem_euclid(limit)
}

/// `count` sets, several to a square, no two on one place.
fn sets(seed: u64, count: u64) -> Vec<Waiting> {
    (0..count)
        .map(|n| {
            let at = |k: u64, limit: u64| draw(seed * 100_000 + n * 4 + k, limit);
            let small = |value: u64| i32::try_from(value).expect("small");
            Waiting {
                held_over: at(0, 3) == 0,
                square: Square::from_raw(u8::try_from(at(1, 40) * 6).expect("a square")),
                place: [
                    Fx::from_raw(small(at(2, 5))),
                    Fx::from_raw(small(at(3, 5))),
                    Fx::from_raw(small(n)),
                ],
            }
        })
        .collect()
}

/// The set that speaks next, as a seat's row-by-row look for it finds it.
fn next(waiting: &[Waiting], start: Square) -> Option<usize> {
    (0..waiting.len()).min_by_key(|n| waiting.get(*n).map(|set| set.turn(start)))
}

/// Every set of a seat has news on one tick, and the first hundred have more at once.
/// Then the beat turns, and those who have not spoken still go first: the last of them
/// speaks on tick 176. Were the hundred held over with them, it could be 276.
#[test]
fn who_has_spoken_waits_for_who_has_not() {
    let count = 177;
    let turns_after = 100;
    // The beat turns on a tick that is a whole number of them.
    let first_tick = 2 * BEAT_TICKS - turns_after;
    let running = |tick: u32| Beat::at(Tick::new(first_tick + tick), BeatTicks::MEASURED);
    for seed in 0..8 {
        let mut waiting = sets(seed, 177);
        let mut since = vec![Tick::new(first_tick); waiting.len()];
        let mut spoke: Vec<Option<Beat>> = vec![None; waiting.len()];
        let mut last_first = 0;
        for tick in 0..count + turns_after {
            let beat = running(tick);
            for ((set, since), spoke) in waiting.iter_mut().zip(&since).zip(&spoke) {
                set.held_over = held_over(Beat::at(*since, BeatTicks::MEASURED), *spoke, beat);
            }
            let may: Vec<usize> = (0..waiting.len())
                .filter(|n| spoke.get(*n) != Some(&Some(beat)))
                .collect();
            let asked: Vec<Waiting> = may
                .iter()
                .filter_map(|n| waiting.get(*n).copied())
                .collect();
            // The new beat's order starts anew.
            let start = u8::try_from(draw(seed * 7 + u64::from(beat.raw()), 256)).expect("one");
            let at = next(&asked, Square::from_raw(start)).and_then(|at| may.get(at).copied());
            let at = at.expect("one speaks each tick");
            let spoke = spoke.get_mut(at).expect("a set");
            if spoke.replace(beat).is_none() {
                last_first = tick;
            }
            *since.get_mut(at).expect("a set") = Tick::new(first_tick + tick);
        }
        assert_eq!(last_first, 176, "seed {seed}");
    }
}

/// Held over is having waited since before the beat, and not having had a turn in the
/// one before it.
#[test]
fn held_over_is_what_the_burst_passed_over() {
    let beat = |n: u32| Beat::at(Tick::new(n * BEAT_TICKS), BeatTicks::MEASURED);
    let since = |tick: u32| Beat::at(Tick::new(tick), BeatTicks::MEASURED);
    let running = beat(4);
    let begins = 4 * BEAT_TICKS;
    for (from, spoke, is) in [
        (begins - 1, None, true),
        (begins, None, false),
        (begins + 1, None, false),
        (begins - 1, Some(beat(3)), false),
        (begins - 1, Some(beat(2)), true),
        (begins, Some(beat(2)), false),
    ] {
        assert_eq!(
            held_over(since(from), spoke, running),
            is,
            "{from} {spoke:?}"
        );
    }
    assert!(
        !held_over(since(0), None, beat(0)),
        "no beat before the first"
    );
}

/// The shares of all seats are the whole at most, one is spent when it is, and what is
/// charged past its end is owed by nobody.
#[test]
fn a_share_is_a_seats_own_part_of_the_tick() {
    for seats in 1..=3 {
        let mut share = Share::of(NonZeroU32::new(seats).expect("a seat"));
        let whole = TICK_WORK.div_euclid(seats);
        assert!(whole * seats <= TICK_WORK && !share.is_spent());
        let mut part = share.part(COVER_PART);
        part.spend(whole.div_euclid(COVER_PART.get()) - 1);
        assert!(!part.is_spent());
        part.spend(1);
        assert!(part.is_spent() && !share.is_spent());
        share.spend(whole - 1);
        assert!(!share.is_spent());
        share.spend(1);
        assert!(share.is_spent());
        share.spend(PAIR_WORK + LINE_WORK);
        assert!(share.is_spent());
    }
}

/// Every set of a seat has news on one tick, and each has more as soon as it has
/// spoken. One speaks a tick, each once a beat. Whenever the beat turns, and wherever
/// each beat's order starts, the last of the burst waits no longer than the burst.
#[test]
fn nobody_waits_past_the_burst_when_the_beat_turns() {
    let count = 177;
    for turns_after in [0, 1, 40, 100, 176] {
        for seed in 0..8 {
            let mut waiting = sets(seed, count);
            for set in &mut waiting {
                set.held_over = false;
            }
            let mut start = Square::from_raw(u8::try_from(draw(seed, 256)).expect("a square"));
            // When each spoke first, and whether it has spoken this beat.
            let mut first: Vec<Option<u64>> = waiting.iter().map(|_| None).collect();
            let mut spoken: Vec<bool> = waiting.iter().map(|_| false).collect();
            for tick in 0..count {
                if tick == turns_after {
                    start = Square::from_raw(u8::try_from(draw(seed + 99, 256)).expect("one"));
                    for (set, spoken) in waiting.iter_mut().zip(&mut spoken) {
                        set.held_over = !*spoken;
                        *spoken = false;
                    }
                }
                let may: Vec<usize> = (0..waiting.len())
                    .filter(|n| spoken.get(*n) == Some(&false))
                    .collect();
                let asked: Vec<Waiting> = may
                    .iter()
                    .filter_map(|n| waiting.get(*n).copied())
                    .collect();
                let speaks = next(&asked, start).and_then(|at| may.get(at).copied());
                let speaks = speaks.expect("one speaks each tick");
                *spoken.get_mut(speaks).expect("a set") = true;
                first.get_mut(speaks).expect("a set").get_or_insert(tick);
            }
            assert!(
                first.iter().all(Option::is_some),
                "a set waited past the burst: the beat turned after {turns_after}, seed {seed}"
            );
        }
    }
}

/// The same sets in any rows speak in one order, by place; and that order goes round
/// from the starting square, those held over first.
#[test]
fn rows_do_not_change_who_goes_first() {
    let speak = |mut waiting: Vec<Waiting>, start: Square| {
        let mut said = Vec::new();
        while let Some(at) = next(&waiting, start) {
            said.push(waiting.remove(at));
        }
        said
    };
    for seed in 0..20 {
        let start = Square::from_raw(u8::try_from(draw(seed + 7, 256)).expect("a square"));
        let rows = sets(seed, 60);
        let said = speak(rows.clone(), start);
        for shuffle in 1..5 {
            let mut moved: Vec<(u64, Waiting)> = (0..)
                .zip(&rows)
                .map(|(n, set)| (draw(seed * 1_000 + shuffle * 100 + n, u64::MAX), *set))
                .collect();
            moved.sort_by_key(|(at, _)| *at);
            let moved: Vec<Waiting> = moved.into_iter().map(|(_, set)| set).collect();
            assert_ne!(moved, rows);
            assert_eq!(speak(moved, start), said, "{seed}, {shuffle}");
        }
        // By the rule's own words, a square's distance on counted a step at a time.
        let on = |square: Square| {
            (0..256_u32)
                .find(|steps| {
                    (u32::from(start.raw()) + steps).rem_euclid(256) == u32::from(square.raw())
                })
                .expect("round the map once")
        };
        let mut by_hand = rows;
        by_hand.sort_by_key(|set| (u8::from(!set.held_over), on(set.square), set.place));
        assert_eq!(said, by_hand, "{seed}");
    }
    // Two on one place tie: only their caller can part them.
    let one = sets(1, 1).first().copied().expect("one");
    let turn: [Turn; 2] = [one, one].map(|set| set.turn(Square::FIRST));
    assert_eq!(turn[0], turn[1]);
}
