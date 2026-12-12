// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What `get_briefing` tells a seat of its study (M5's `study2`;
//! `study.md` section 3): each line it has proof on, the proof entered and
//! banked, each bench with its Stake's run, and what a whole Push online
//! would bring, alone and witnessed, by the sim's own arithmetic
//! (`StudyRows::if_online` and `StudyRows::grant`), never a dry run; and
//! nothing of another seat's study.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

mod support;

use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::host::Host;
use pharmakos_gateway::surface::Surface;
use pharmakos_proto::gp::api::v1::GetBriefingResponse;
use pharmakos_proto::gp::v1::build_target::Line as WireLine;
use pharmakos_sim::math::quantity::Ms;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::study::Line;
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::world::WorldConfig;
use support::{FIRST_LULL_MS, SEED, SEGMENT_MS, call, canonical_answer, result, rules, seat_token};

const MATCH: &str = "m-study-briefing";

/// The proof seat 0 has entered on the judgement line.
const ENTERED: u64 = 1_000;
/// The proof seat 0 has banked on it.
const BANKED: u64 = 40;
/// The proof its core's bench keeps.
const KEPT: u64 = 300;
/// The proof its core's bench holds loose: a settlement enters it with the
/// kept, and only a bench that goes loses it (`bench_lost`).
const LOOSE: u64 = 25;

/// Seat 0's core beacon id in the opening world.
fn core_id(snapshot: &Snapshot) -> u32 {
    snapshot
        .beacon_id
        .iter()
        .zip(&snapshot.beacon_seat)
        .find(|(_, seat)| **seat == 0)
        .map(|(id, _)| *id)
        .expect("seat 0's core")
}

/// A two-seat match in its opening Lull, resumed from its own frozen
/// snapshot with `edit` applied: how a test gives a seat study only a played
/// Push would, through the save's one restore.
fn resumed(edit: impl FnOnce(&mut Snapshot)) -> Surface {
    let opening = support::hosted_as(MATCH, FogPolicy::fogged(), 2, SEGMENT_MS, 3);
    let mut snapshot =
        Snapshot::capture(opening.host().expect("hosted").world()).expect("a world between ticks");
    edit(&mut snapshot);
    let bytes = snapshot.to_bytes().expect("it encodes");
    let mut surface = Surface::new(
        MATCH,
        SEED,
        rules(),
        FogPolicy::fogged(),
        &[SeatId::new(0), SeatId::new(1)],
    )
    .expect("a match id");
    let mut host = Host::open(
        &WorldConfig {
            match_seed: SEED,
            seats: 2,
            rules: rules(),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![SEGMENT_MS],
                round_limit: 3,
                first_round: None,
            },
        },
        None,
    )
    .expect("a match");
    host.resume(&bytes).expect("the edited snapshot resumes");
    surface.attach(host).expect("attached");
    surface
        .set_phase_remaining_ms(Ms::new(FIRST_LULL_MS))
        .expect("a custom match takes a countdown");
    surface.open_lull().expect("the Lull");
    surface
}

/// `seat`'s briefing, typed.
fn briefing(surface: &mut Surface, seat: u8) -> GetBriefingResponse {
    let token = seat_token(surface, seat);
    let words = result(&call(surface, &token, "get_briefing", "{}"), "get_briefing");
    pharmakos_proto::json::decode_json(&canonical_answer("gp.api.v1.GetBriefingResponse", &words))
        .expect("the briefing decodes as the schema's")
}

/// A seat with no study is told none.
#[test]
fn a_seat_with_no_study_is_told_none() {
    let mut surface = resumed(|_| {});
    assert!(briefing(&mut surface, 0).study.is_empty());
    assert!(briefing(&mut surface, 1).study.is_empty());
}

/// Seat 0 holds proof on the judgement line and a bench at its core: its
/// briefing says the line, its proof, the bench and what a whole Push would
/// bring, each figure the sim's own arithmetic; seat 1 is told nothing of it.
#[test]
fn a_seats_study_is_told_to_it_by_the_sims_own_arithmetic() {
    let mut core = 0;
    let mut surface = resumed(|snapshot| {
        core = core_id(snapshot);
        snapshot.study_stake = vec![(0, core, 0, 0)];
        snapshot.study_bench = vec![(0, core, Line::Judgement.id(), KEPT, LOOSE)];
        snapshot.study_line = vec![(0, Line::Judgement.id(), 0, BANKED, ENTERED)];
    });
    let study = briefing(&mut surface, 0).study;
    assert_eq!(study.len(), 1, "{study:?}");
    let line = &study[0];
    assert_eq!(line.line(), WireLine::Judgement);
    assert_eq!(line.steps_held, 0);
    assert_eq!(line.steps, 4);
    assert_eq!(line.next, "Arming");
    assert_eq!(line.entered, ENTERED);
    assert_eq!(line.banked, BANKED);
    let rows = *rules().study();
    assert_eq!(line.threshold, rows.thresholds(Line::Judgement)[0]);
    let ticks = u64::from(Ms::new(SEGMENT_MS).to_ticks_ceil());
    let push = rows.if_online(0, ticks).expect("a Push's proof");
    let carried = ENTERED + BANKED + KEPT + LOOSE;
    assert_eq!(line.if_online, carried + push.alone);
    assert_eq!(line.if_witnessed, carried + push.witnessed);
    assert!(push.witnessed > push.alone, "a witness adds proof");
    assert_eq!(
        line.steps_if_online,
        u32::from(rows.grant(Line::Judgement, 0, line.if_online).step)
    );
    assert_eq!(
        line.steps_if_witnessed,
        u32::from(rows.grant(Line::Judgement, 0, line.if_witnessed).step)
    );
    assert_eq!(line.benches.len(), 1);
    let bench = &line.benches[0];
    assert_eq!(bench.beacon_id, "b_00");
    assert_eq!(bench.run_ms, Some(0));
    assert_eq!(bench.kept, KEPT);
    assert_eq!(bench.loose, LOOSE);
    assert_eq!(bench.if_online, push.alone);
    assert_eq!(bench.if_witnessed, push.witnessed);
    assert!(line.prose.contains("b_00"), "{}", line.prose);
    assert!(line.prose.contains("Arming"), "{}", line.prose);
    assert!(
        briefing(&mut surface, 1).study.is_empty(),
        "seat 0's study is not seat 1's to know"
    );
}

/// A finished line is told as finished: no next step, nothing carried and no
/// estimate, and its bench earns nothing more.
#[test]
fn a_finished_line_is_told_as_finished() {
    let mut surface = resumed(|snapshot| {
        let core = core_id(snapshot);
        snapshot.study_stake = vec![(0, core, 0, 0)];
        snapshot.study_line = vec![(0, Line::Kin.id(), 1, 0, 0)];
        snapshot.licence_seat.push(0);
        snapshot.licence_kind.push(
            u8::try_from(i32::from(pharmakos_proto::gp::v1::Licence::KinTag)).expect("a byte"),
        );
        snapshot.licence_round.push(1);
    });
    let study = briefing(&mut surface, 0).study;
    assert_eq!(study.len(), 1, "{study:?}");
    let line = &study[0];
    assert_eq!(line.line(), WireLine::Kin);
    assert_eq!((line.steps_held, line.steps), (1, 1));
    assert_eq!(line.next, "");
    assert_eq!(
        (
            line.entered,
            line.threshold,
            line.if_online,
            line.if_witnessed
        ),
        (0, 0, 0, 0)
    );
    assert_eq!((line.steps_if_online, line.steps_if_witnessed), (0, 0));
}
