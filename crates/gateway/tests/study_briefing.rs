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
use pharmakos_sim::study::{Line, StakeStanding};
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

/// Seat 0's core has run `ticks` ticks online, and has told its seat so.
fn runs(snapshot: &mut Snapshot, core: u32, ticks: u64, standing: StakeStanding) {
    let row = snapshot.beacon_id.iter().position(|id| *id == core);
    let row = row.expect("the core's row");
    snapshot.study_stake = vec![(0, core, ticks, 0)];
    snapshot.beacon_told_run[row] = ticks;
    snapshot.beacon_told_standing[row] = standing.id();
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
        // A run is no longer than the match has been.
        snapshot.tick = 12_000;
        runs(snapshot, core, 1_200, StakeStanding::Online);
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
    let push = rows.if_online(1_200, ticks).expect("a Push's proof");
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
    assert_eq!(bench.run_ms, Some(60_000));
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
        snapshot.study_line = vec![(0, Line::Kin.id(), 2, 0, 0)];
        for step in Line::Kin.steps() {
            snapshot.licence_seat.push(0);
            let kind = u8::try_from(i32::from(*step)).expect("a byte");
            snapshot.licence_kind.push(kind);
            snapshot.licence_round.push(1);
        }
    });
    let study = briefing(&mut surface, 0).study;
    assert_eq!(study.len(), 1, "{study:?}");
    let line = &study[0];
    assert_eq!(line.line(), WireLine::Kin);
    assert_eq!((line.steps_held, line.steps), (2, 2));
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
    assert_eq!(
        line.prose,
        "The kin line is complete: both of its steps are held."
    );
}

/// Seat 0 holding the judgement line's first `step` steps: the line's row
/// and the licences the Ledger granted with them, as a restore requires.
fn judgement_at(snapshot: &mut Snapshot, step: u8, entered: u64) {
    snapshot.study_line = vec![(0, Line::Judgement.id(), step, 0, entered)];
    for licence in Line::Judgement.steps().iter().take(usize::from(step)) {
        snapshot.licence_seat.push(0);
        snapshot
            .licence_kind
            .push(u8::try_from(i32::from(*licence)).expect("a byte"));
        snapshot.licence_round.push(1);
    }
}

/// A seat that already holds a step is told the steps a Push would grant
/// beyond it, not the step it would stand at.
#[test]
fn the_steps_a_push_would_grant_are_counted_beyond_those_held() {
    let rows = *rules().study();
    let second = rows.thresholds(Line::Judgement)[1];
    let mut surface = resumed(|snapshot| {
        let core = core_id(snapshot);
        snapshot.study_stake = vec![(0, core, 0, 0)];
        snapshot.study_bench = vec![(0, core, Line::Judgement.id(), 0, 0)];
        judgement_at(snapshot, 1, second);
    });
    let study = briefing(&mut surface, 0).study;
    let line = &study[0];
    assert_eq!(line.steps_held, 1);
    assert_eq!(line.next, "Clear line");
    assert_eq!(line.threshold, second);
    let granted = u32::from(rows.grant(Line::Judgement, 1, line.if_online).step);
    assert!(granted >= 2, "the entered proof meets the next threshold");
    assert_eq!(line.steps_if_online, granted - 1);
}

/// A Stake that has never been online keeps no run row: its bench says no
/// run, and the estimate paces it from 0, as the sim would the first tick it
/// is online.
#[test]
fn a_stake_never_online_is_paced_from_the_start() {
    let mut surface = resumed(|snapshot| {
        let core = core_id(snapshot);
        snapshot.study_bench = vec![(0, core, Line::Judgement.id(), 0, 0)];
    });
    let study = briefing(&mut surface, 0).study;
    let bench = &study[0].benches[0];
    assert_eq!(bench.run_ms, None);
    let ticks = u64::from(Ms::new(SEGMENT_MS).to_ticks_ceil());
    let push = rules().study().if_online(0, ticks).expect("a Push's proof");
    assert_eq!(bench.if_online, push.alone);
    assert!(bench.if_online > 0);
}

/// A Stake whose run has not started again keeps a row at 0, as a scan or a
/// marked book leaves one: it is told no run, as the view feed tells none.
#[test]
fn a_run_not_started_again_is_told_as_none() {
    let mut surface = resumed(|snapshot| {
        let core = core_id(snapshot);
        snapshot.study_stake = vec![(0, core, 0, 0)];
        snapshot.study_bench = vec![(0, core, Line::Judgement.id(), 0, 0)];
    });
    let study = briefing(&mut surface, 0).study;
    assert_eq!(study[0].benches[0].run_ms, None);
    assert!(!study[0].prose.contains("doubt"), "{}", study[0].prose);
}

/// A Stake in doubt studies nothing until a scan, which restarts its run, and
/// the Push it opens in doubt pays it no clean book: the estimate is the most
/// a scan done at once would leave it, and the sentence names the Stake.
#[test]
fn a_stake_in_doubt_is_paced_from_a_scan_and_named() {
    let mut surface = resumed(|snapshot| {
        let core = core_id(snapshot);
        let row = snapshot.beacon_id.iter().position(|id| *id == core);
        snapshot.beacon_in_doubt[row.expect("the core's row")] = 1;
        // A run is no longer than the match has been.
        snapshot.tick = 12_000;
        runs(snapshot, core, 9_600, StakeStanding::Offline);
        snapshot.study_bench = vec![(0, core, Line::Judgement.id(), KEPT, 0)];
    });
    let study = briefing(&mut surface, 0).study;
    let (line, bench) = (&study[0], &study[0].benches[0]);
    assert_eq!(bench.run_ms, Some(480_000), "the run waits");
    let rows = *rules().study();
    let ticks = u64::from(Ms::new(SEGMENT_MS).to_ticks_ceil());
    let scanned = rows.if_scanned(ticks).expect("a Push's proof");
    let fresh = rows.if_online(0, ticks).expect("a Push's proof");
    let standing = rows.if_online(9_600, ticks).expect("a Push's proof");
    assert_eq!(bench.if_online, scanned.alone);
    assert_eq!(bench.if_witnessed, scanned.witnessed);
    assert!(scanned.alone < fresh.alone, "no clean book");
    assert!(fresh.alone < standing.alone, "and the ramp from the start");
    assert_eq!(line.if_online, KEPT + scanned.alone);
    assert!(line.prose.contains("In doubt: b_00."), "{}", line.prose);
}

/// A Stake in doubt is told on its own seat's beacon list, for that Stake
/// alone, and on nobody else's (M6's `tamp3`).
#[test]
fn doubt_is_told_on_its_own_seats_beacon_list_alone() {
    let listed = |surface: &mut Surface, seat: u8| {
        let token = seat_token(surface, seat);
        let words = result(&call(surface, &token, "list_beacons", "{}"), "list_beacons");
        let typed: pharmakos_proto::gp::api::v1::ListBeaconsResponse =
            pharmakos_proto::json::decode_json(&canonical_answer(
                "gp.api.v1.ListBeaconsResponse",
                &words,
            ))
            .expect("the list decodes as the schema's");
        typed
            .beacons
            .iter()
            .filter(|beacon| beacon.in_doubt)
            .map(|beacon| beacon.beacon_id.clone())
            .collect::<Vec<_>>()
    };
    let mut surface = resumed(|snapshot| {
        let core = core_id(snapshot);
        let row = snapshot.beacon_id.iter().position(|id| *id == core);
        snapshot.beacon_in_doubt[row.expect("the core's row")] = 1;
    });
    assert_eq!(listed(&mut surface, 0), ["b_00"]);
    assert!(listed(&mut surface, 1).is_empty());
    let mut calm = resumed(|_| {});
    assert!(listed(&mut calm, 0).is_empty());
}

/// In a Push the coming Push is the one being played: the estimate is left
/// out, of the line and of each bench, and the sentence names the Stakes
/// with no figure (as `travel_ms`, decisions-log item 170).
#[test]
fn the_estimate_is_told_in_a_lull_only() {
    let mut surface = resumed(|snapshot| {
        let core = core_id(snapshot);
        snapshot.study_stake = vec![(0, core, 0, 0)];
        snapshot.study_bench = vec![(0, core, Line::Judgement.id(), KEPT, 0)];
        snapshot.study_line = vec![(0, Line::Judgement.id(), 0, 0, ENTERED)];
    });
    assert!(briefing(&mut surface, 0).study[0].if_online > 0);
    assert!(surface.begin_push().expect("the Push opens"));
    let token = seat_token(&mut surface, 0);
    let words = result(
        &call(&mut surface, &token, "get_briefing", "{}"),
        "get_briefing",
    );
    let line = words
        .get("study")
        .and_then(|study| match study {
            pharmakos_proto::json::Json::Array(lines) => lines.first().cloned(),
            _ => None,
        })
        .expect("a line");
    for key in [
        "if_online",
        "if_witnessed",
        "steps_if_online",
        "steps_if_witnessed",
    ] {
        assert_eq!(line.get(key), None, "{key} in a Push: {line:?}");
    }
    let bench = match line.get("benches") {
        Some(pharmakos_proto::json::Json::Array(benches)) => benches[0].clone(),
        other => panic!("benches: {other:?}"),
    };
    assert_eq!(bench.get("if_online"), None, "{bench:?}");
    let prose = support::text_of(&line, "prose");
    assert!(
        prose.ends_with("Its Proving Houses stand at b_00."),
        "{prose}"
    );
}

/// A chip's shape with each lock's lower-case wire name translated back
/// (decisions-log item 80), ready to decode as the schema's.
fn canonical(
    value: &pharmakos_proto::json::Json,
    key: Option<&str>,
) -> pharmakos_proto::json::Json {
    use pharmakos_proto::json::Json;
    match (value, key) {
        (Json::String(wire), Some("lock")) => Json::String(
            pharmakos_proto::scope::from_wire_name("gp.api.v1.Lock", wire)
                .unwrap_or_else(|| panic!("`{wire}` is a lock the schema names")),
        ),
        (Json::Object(entries), _) => Json::Object(
            entries
                .iter()
                .map(|(name, inner)| (name.clone(), canonical(inner, Some(name))))
                .collect(),
        ),
        (Json::Array(items), _) => {
            Json::Array(items.iter().map(|item| canonical(item, None)).collect())
        }
        (other, _) => other.clone(),
    }
}

/// A fire card's check on the wire, as `render_plan` sends its chip: the
/// values the seat cannot pick yet listed under `locked`, each with the alg
/// lock, as the schema's `gp.api.v1.ValueShape` decodes it; and open once the
/// seat holds the alg.
#[test]
fn a_locked_choice_reaches_the_wire_as_the_schema_spells_it() {
    use pharmakos_proto::gp::api::v1::{Lock, ValueShape, value_shape::Shape as Arm};
    const ROTE: &str = r#"{"declarative": {"route": [{"interface": {"beacon": {"beacon_id": "b_00"}, "rows": [
  {"install_rote": {"rote": {"id": "mine", "machine": "sentry", "cards": [
    {"when": {"motion_in_arc": {}}, "act": {"fire": {}}}
  ]}}}
]}}]}}"#;
    let pointer = "/declarative/route/0/interface/rows/0/install_rote/rote/cards/0/act/fire/check";
    let locked_values = |surface: &mut Surface| -> Vec<(String, Lock)> {
        let token = seat_token(surface, 0);
        let rendered = result(
            &call(
                surface,
                &token,
                "render_plan",
                &format!(r#"{{"playbook_jsonc":{}}}"#, support::quote(ROTE)),
            ),
            "render_plan",
        );
        let chip = support::array_of(&rendered, "rules")
            .iter()
            .flat_map(|rule| support::array_of(rule, "chips"))
            .find(|chip| support::text_of(chip, "pointer") == pointer)
            .expect("the check's chip");
        let shape: ValueShape = pharmakos_proto::json::decode_json(&canonical(
            chip.get("shape").expect("a shape"),
            None,
        ))
        .expect("the shape decodes as the schema's");
        let Some(Arm::Choice(choice)) = shape.shape else {
            panic!("the check is a choice: {shape:?}");
        };
        for locked in &choice.locked {
            assert!(choice.values.contains(&locked.value), "{choice:?}");
            assert!(locked.reason.contains("needs the alg"), "{choice:?}");
        }
        choice
            .locked
            .iter()
            .map(|locked| (locked.value.clone(), locked.lock()))
            .collect()
    };
    let mut none = resumed(|_| {});
    assert_eq!(
        locked_values(&mut none),
        vec![
            (String::from(r#""CLEAR_LINE""#), Lock::Alg),
            (String::from(r#""CLEAR_BLAST""#), Lock::Alg),
        ]
    );
    let mut two = resumed(|snapshot| judgement_at(snapshot, 2, 0));
    assert_eq!(
        locked_values(&mut two),
        vec![(String::from(r#""CLEAR_BLAST""#), Lock::Alg)]
    );
}
