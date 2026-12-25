// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Save and resume, in process (T17; decisions-log item 84; the wave-6 notes,
//! section A2).
//!
//! The surface builds a save at the two Lull boundaries -- a `sealed` one as a
//! Push begins, a `lull` one when the host asks -- and a new surface is built
//! over it by `Surface::resume`. Every save here goes through the file's own
//! text (`Save::render`, then `Save::parse` and `Save::check`), so what is
//! tested is what a resume reads off the disk. The host loop's half -- the
//! pipe, the file, the resume line -- is `tests/host_loop.rs`'s.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

mod support;

use pharmakos_gateway::error::Code;
use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::host::{Host, Settings};
use pharmakos_gateway::save::{
    Boundary, Continuation, SAVE_FORMAT_VERSION, Save, SavedMatch, Stamp,
};
use pharmakos_gateway::serve::Config;
use pharmakos_gateway::surface::Surface;
use pharmakos_gateway::token::{Subject, Token};
use pharmakos_proto::gp::api::v1::status::Phase;
use pharmakos_proto::json::Json;
use pharmakos_sim::math::quantity::Tick;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::world::WorldConfig;

use support::{
    FIRST_LULL_MS, SEED, admin_token, call, call_in_lull, code, hosted_with, quote, result, rules,
    rules_json, seat_token, text_of, walk_east,
};

/// A segment long enough for a commander to walk: 60 ticks.
const SEGMENT_MS: i32 = 3_000;

/// Three rounds, so that there are three `sealed` boundaries and three `lull`
/// ones, and the last is the match's end.
const ROUNDS: u32 = 3;

/// Both seats of a two-seat match.
const SEATS: [SeatId; 2] = [SeatId::new(0), SeatId::new(1)];

/// The config line the match was hosted with, as a save carries it.
fn config_of(match_id: &str) -> Config {
    Config {
        match_id: match_id.to_owned(),
        seed: SEED,
        seats: 2,
        human_seat: None,
        segment_lengths_ms: vec![SEGMENT_MS],
        round_limit: ROUNDS,
        preset: pharmakos_gateway::probation::Preset::Custom,
        first_round: None,
        doctrines: Vec::new(),
    }
}

/// A new two-seat match in its opening Lull.
fn new_match(match_id: &str) -> Surface {
    hosted_with(match_id, FogPolicy::fogged(), 2, SEGMENT_MS, ROUNDS, None)
}

/// A saved match as its file would carry it: rendered, read back and checked
/// against the config line a resume would repeat.
fn through_the_file(match_id: &str, saved: &SavedMatch) -> SavedMatch {
    let config = config_of(match_id);
    let hash = rules().rules_hash();
    let text = Save {
        stamp: Stamp::current(hash),
        config: config.clone(),
        doctrines: Vec::new(),
        state: saved.clone(),
    }
    .render();
    let save = Save::parse(&text).expect("a save reads back");
    save.check(&config, hash)
        .expect("the same rules, the same verifier, the same match");
    assert_eq!(&save.state, saved, "the file carries all of it");
    save.state
}

/// A fresh host from the saved config line: the pristine world a resume
/// regenerates.
fn pristine() -> Host {
    Host::open_from(
        &rules_json(),
        SEED,
        2,
        &Settings {
            segment_lengths_ms: vec![SEGMENT_MS],
            round_limit: ROUNDS,
            first_round: None,
        },
        None,
    )
    .expect("a match")
}

/// What these tests resume with: a generation the host loop could pass (the
/// audit log's last sequence number), and no tick floor, so the saved offset
/// alone sets the resumed tick.
const CONTINUATION: Continuation = Continuation {
    generation: 1,
    last_tick: 0,
};

/// Resume a saved match on a new surface.
fn resume(match_id: &str, saved: &SavedMatch) -> Result<Surface, pharmakos_gateway::Error> {
    let state = through_the_file(match_id, saved);
    {
        let host = pristine();
        Surface::new(
            match_id,
            SEED,
            host.rules().clone(),
            FogPolicy::fogged(),
            &SEATS,
        )
        .expect("a surface")
        .resume(host, &state, CONTINUATION)
    }
}

/// What each seat submits in a round: seat 0 walks east a little further every
/// round; seat 1 walks in rounds 1 and 3 and submits nothing in round 2, so
/// round 2 plays the gateway's safe playbook for it.
fn orders(surface: &Surface, round: u32) -> Vec<(u8, String)> {
    let east = i32::try_from(round).unwrap_or(1).saturating_add(3);
    let mut out = vec![(0_u8, walk_east(surface, 0, east, 0))];
    if round != 2 {
        out.push((1, walk_east(surface, 1, 3, 1)));
    }
    out
}

/// Submit this round's orders through `submit_plan`, like a client.
fn plan_round(surface: &mut Surface) {
    let round = surface.time().round;
    let mut left = FIRST_LULL_MS;
    for (seat, playbook) in orders(surface, round) {
        let token = seat_token(surface, seat);
        let answer = result(
            &call_in_lull(
                surface,
                &token,
                &mut left,
                "submit_plan",
                &format!("{{\"playbook_jsonc\":{}}}", quote(&playbook)),
            ),
            "submit_plan",
        );
        assert_eq!(
            answer.get("accepted"),
            Some(&Json::Bool(true)),
            "{answer:?}"
        );
    }
}

/// Play the Push to its end and return its chain.
fn play_push(surface: &mut Surface) -> Vec<(Tick, u64)> {
    let mut chain: Vec<(Tick, u64)> = Vec::new();
    while let Some(report) = surface.step().expect("a tick") {
        chain.push((report.tick, report.hash));
        if report.segment_ended {
            break;
        }
    }
    assert!(!chain.is_empty(), "a Push that played nothing");
    chain
}

/// Close the recap, and open the next Lull if there is one.
fn close_round(surface: &mut Surface) {
    assert!(surface.end_recap().expect("the recap ends"));
    if surface.time().phase == Phase::Lull {
        surface.open_lull().expect("the next Lull");
    }
}

/// Play from where the match stands to its end, with the same orders every
/// run gives, and return every segment's chain from here on.
fn play_on(surface: &mut Surface) -> Vec<(Tick, u64)> {
    let mut chain: Vec<(Tick, u64)> = Vec::new();
    loop {
        match surface.time().phase {
            Phase::Lull => {
                plan_round(surface);
                assert!(surface.begin_push().expect("the Push begins"));
            }
            Phase::Push => {
                chain.extend(play_push(surface));
                close_round(surface);
            }
            Phase::Ended => return chain,
            other => panic!("the match stopped in {other:?}"),
        }
    }
}

/// The acceptance line that carries the most weight: a save at **every** Lull
/// boundary of a three-round match, resumed and played on with the same
/// submissions, gives the uninterrupted run's chain tick for tick.
///
/// Nine saves, three a round: the `lull` save taken as the Lull opens --
/// before the seats submit, so the resumed match has to be planned again, as
/// it is after a quit; a second `lull` save taken once every seat's submission
/// is verified and before the Push begins, which resumes into a Lull that
/// already holds them and begins its Push without a single new submission;
/// and the `sealed` save taken as the Push begins, which resumes straight into
/// that Push with the saved seals.
#[test]
fn a_save_at_every_lull_boundary_of_a_three_round_match_resumes_to_the_same_chain() {
    const MATCH_ID: &str = "m-t17-chain";
    let mut surface = new_match(MATCH_ID);
    let mut lulls: Vec<SavedMatch> = Vec::new();
    let mut planned: Vec<SavedMatch> = Vec::new();
    let mut sealed: Vec<SavedMatch> = Vec::new();
    let mut segments: Vec<Vec<(Tick, u64)>> = Vec::new();
    while surface.time().phase == Phase::Lull {
        lulls.push(surface.lull_save().expect("a Lull saves"));
        plan_round(&mut surface);
        planned.push(surface.lull_save().expect("a planned Lull saves"));
        assert!(surface.begin_push().expect("the Push begins"));
        let pending = surface.take_persistence();
        let save = pending.save.expect("a Push's beginning is saved");
        assert_eq!(save.boundary, Boundary::Sealed);
        assert_eq!(pending.sealed.len(), 2, "both seats' seals, for the replay");
        sealed.push(save);
        segments.push(play_push(&mut surface));
        let chains = surface.take_persistence().chains;
        assert_eq!(
            chains.len(),
            1,
            "the segment's chain is handed to the host loop at its end"
        );
        assert_eq!(
            chains.first().map(|chain| chain.ticks.clone()),
            segments.last().cloned(),
            "and it is the chain the Push played"
        );
        close_round(&mut surface);
    }
    assert_eq!(surface.time().phase, Phase::Ended);
    assert_eq!(segments.len(), 3, "three rounds, three segments");
    assert_eq!(lulls.len(), 3);

    for round in 0..3_usize {
        let expected: Vec<(Tick, u64)> = segments.iter().skip(round).flatten().copied().collect();

        let lull = lulls.get(round).expect("a lull save");
        assert_eq!(lull.boundary, Boundary::Lull);
        let mut resumed = resume(MATCH_ID, lull).expect("a Lull resumes");
        assert_eq!(resumed.time().phase, Phase::Lull, "round {}", round + 1);
        assert_eq!(
            resumed.snapshot_bytes().expect("a snapshot"),
            lull.snapshot,
            "the planning snapshot every report is taken over is the saved one, byte for byte"
        );
        assert_eq!(
            play_on(&mut resumed),
            expected,
            "resumed from round {}'s Lull",
            round + 1
        );

        // The Lull quit after every seat had submitted: the saved submissions
        // are what its Push seals, with nothing submitted again.
        let lull = planned.get(round).expect("a planned lull save");
        assert_eq!(lull.boundary, Boundary::Lull);
        let mut resumed = resume(MATCH_ID, lull).expect("a planned Lull resumes");
        assert_eq!(resumed.time().phase, Phase::Lull, "round {}", round + 1);
        assert!(
            resumed.begin_push().expect("the Push begins"),
            "the saved submissions carry the resumed Lull into its Push"
        );
        let mut chain = play_push(&mut resumed);
        close_round(&mut resumed);
        chain.extend(play_on(&mut resumed));
        assert_eq!(
            chain,
            expected,
            "resumed from round {}'s planned Lull, with its saved submissions",
            round + 1
        );

        let save = sealed.get(round).expect("a sealed save");
        let mut resumed = resume(MATCH_ID, save).expect("a Push resumes");
        assert_eq!(resumed.time().phase, Phase::Push, "round {}", round + 1);
        assert_eq!(
            play_on(&mut resumed),
            expected,
            "resumed from round {}'s Push",
            round + 1
        );
    }
}

/// A `lull` save carries every seat's notebook, drafts and verified
/// submission, and a resumed Lull hands each seat its own back -- the carried
/// draft included, re-verified, and readable over the wire by `get_draft`,
/// which is how a restarted client opens it.
#[test]
fn a_resumed_lull_has_the_seats_notebooks_drafts_and_seals() {
    const MATCH_ID: &str = "m-t17-stores";
    let mut surface = new_match(MATCH_ID);
    // Round 1: seat 0 seals its own playbook, so round 2 opens with it
    // carried.
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let _ = play_push(&mut surface);
    close_round(&mut surface);
    assert_eq!(surface.time().round, 2);

    fill_the_stores(&mut surface);

    let saved = surface.lull_save().expect("a Lull saves");
    let mut resumed = resume(MATCH_ID, &saved).expect("resumed");
    assert_eq!(resumed.time().phase, Phase::Lull);
    assert_eq!(resumed.time().round, 2);

    for seat in SEATS {
        let before = surface
            .seat_state(Subject::Seat(seat), seat)
            .expect("its own");
        let after = resumed
            .seat_state(Subject::Seat(seat), seat)
            .expect("its own");
        assert_eq!(after.notebook(), before.notebook(), "seat {}", seat.raw());
        assert_eq!(after.drafts(), before.drafts(), "seat {}", seat.raw());
        assert_eq!(
            after.sealed(),
            before.sealed(),
            "seat {}: the seal, recompiled to the same plan",
            seat.raw()
        );
        assert_eq!(
            after.continuity(),
            before.continuity(),
            "seat {}",
            seat.raw()
        );
        assert!(!after.ready(), "ready is the new process's to say");
    }
    let zero_after = resumed
        .seat_state(Subject::Seat(SeatId::new(0)), SeatId::new(0))
        .expect("its own");
    assert_eq!(zero_after.notebook(), "hold the east vent");
    assert_eq!(
        zero_after
            .sealed()
            .map(pharmakos_gateway::surface::Sealed::round),
        Some(2),
        "this round's verified submission, which the seat may still replace"
    );
    assert!(zero_after.draft("carried").is_some());
    assert!(zero_after.draft("plan-b").is_some());

    // Over the wire, with a token the new process minted.
    let token = seat_token(&mut resumed, 0);
    let mut left = FIRST_LULL_MS;
    let carried = result(
        &call_in_lull(
            &mut resumed,
            &token,
            &mut left,
            "get_draft",
            r#"{"draft_id":"carried"}"#,
        ),
        "get_draft",
    );
    let original = surface
        .seat_state(Subject::Seat(SeatId::new(0)), SeatId::new(0))
        .expect("its own")
        .draft("carried")
        .expect("carried")
        .playbook_jsonc
        .clone();
    assert_eq!(text_of(&carried, "playbook_jsonc"), original);
    let listed = result(
        &call_in_lull(&mut resumed, &token, &mut left, "list_drafts", "{}"),
        "list_drafts",
    );
    assert_eq!(support::array_of(&listed, "drafts").len(), 2);

    // And the submission is what the Push seals.
    assert!(resumed.begin_push().expect("the Push begins"));
    let playing = resumed
        .host()
        .expect("a match")
        .world()
        .interpreter()
        .plan(0)
        .cloned();
    assert_eq!(
        playing.as_ref(),
        zero_after_sealed_plan(&surface).as_ref(),
        "the saved submission is what the resumed match plays"
    );
}

/// Round 2's Lull, filled: both seats write their notebooks, seat 0 saves a
/// draft of its own beside the carried one and submits a playbook.
fn fill_the_stores(surface: &mut Surface) {
    let zero = seat_token(surface, 0);
    let one = seat_token(surface, 1);
    let mut left = FIRST_LULL_MS;
    let _ = result(
        &call_in_lull(
            surface,
            &zero,
            &mut left,
            "save_notes",
            r#"{"notes":"hold the east vent"}"#,
        ),
        "save_notes",
    );
    let _ = result(
        &call_in_lull(
            surface,
            &one,
            &mut left,
            "save_notes",
            r#"{"notes":"seat one's own"}"#,
        ),
        "save_notes",
    );
    let later = walk_east(surface, 0, 2, 2);
    let _ = result(
        &call_in_lull(
            surface,
            &zero,
            &mut left,
            "save_draft",
            &format!(
                r#"{{"playbook_jsonc":{},"label":"plan b","draft_id":"plan-b"}}"#,
                quote(&later)
            ),
        ),
        "save_draft",
    );
    let submitted = walk_east(surface, 0, 5, 1);
    let answer = result(
        &call_in_lull(
            surface,
            &zero,
            &mut left,
            "submit_plan",
            &format!(r#"{{"playbook_jsonc":{}}}"#, quote(&submitted)),
        ),
        "submit_plan",
    );
    assert_eq!(answer.get("accepted"), Some(&Json::Bool(true)));
}

/// Seat 0's sealed plan in a surface, as the match would be handed it.
fn zero_after_sealed_plan(surface: &Surface) -> Option<pharmakos_sim::interpreter::Plan> {
    surface
        .seat_state(Subject::Seat(SeatId::new(0)), SeatId::new(0))
        .ok()?
        .sealed()
        .map(|sealed| sealed.plan().clone())
}

/// A `sealed` save lands in its Push with its seals, and no Lull is offered:
/// planning is closed, the lobby cannot end a Lull that is not there, and the
/// match plays the orders that were sealed.
#[test]
fn a_sealed_save_resumes_into_its_push_and_offers_no_lull() {
    const MATCH_ID: &str = "m-t17-sealed";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let saved = surface
        .take_persistence()
        .save
        .expect("a Push's beginning is saved");
    assert_eq!(saved.boundary, Boundary::Sealed);

    let mut resumed = resume(MATCH_ID, &saved).expect("resumed");
    assert_eq!(resumed.time().phase, Phase::Push);
    assert_eq!(resumed.time().round, 1);
    for seat in [0_u8, 1] {
        assert_eq!(
            resumed
                .host()
                .expect("a match")
                .world()
                .interpreter()
                .plan(usize::from(seat)),
            surface
                .host()
                .expect("a match")
                .world()
                .interpreter()
                .plan(usize::from(seat)),
            "seat {seat} plays what it sealed"
        );
    }

    let token = seat_token(&mut resumed, 0);
    let refused = call(
        &mut resumed,
        &token,
        "submit_plan",
        &format!(
            r#"{{"playbook_jsonc":{}}}"#,
            quote(
                pharmakos_gateway::host::safe_playbook()
                    .expect("the fallback")
                    .as_str()
            )
        ),
    );
    assert_eq!(
        code(&refused),
        "PHASE_CLOSED",
        "nothing sealed can be re-planned"
    );
    let lobby = admin_token(&mut resumed);
    let refused = call(&mut resumed, &lobby, "end_lull", "{}");
    assert_eq!(code(&refused), "PHASE_CLOSED", "there is no Lull to end");
    let status = result(
        &call(&mut resumed, &token, "get_status", "{}"),
        "get_status",
    );
    assert_eq!(
        status
            .get("status")
            .and_then(|footer| footer.get("phase"))
            .cloned(),
        Some(Json::String(String::from("push")))
    );
    // The Push plays the same first tick it played before the restart.
    let before = surface.step().expect("a tick").expect("a Push tick");
    let after = resumed.step().expect("a tick").expect("a Push tick");
    assert_eq!((after.tick, after.hash), (before.tick, before.hash));
}

/// The fingerprint check, named for what it catches: a seal whose text no
/// longer matches the fingerprint saved beside it -- a damaged file, or a
/// canonical form that changed between builds -- is refused, and so is a
/// fingerprint that was damaged instead. Both come from the same file, so this
/// is not tamper-evidence, and the test does not pretend it is.
/// A seat names only other seats' beacons by `e_NN`: a saved handle table
/// that names one of the seat's own is not one this gateway wrote, and the
/// resume is refused with a typed error (S3's plan, E1).
#[test]
fn a_handle_table_naming_the_seats_own_beacon_is_refused() {
    const MATCH_ID: &str = "m-gwp-own-handle";
    let surface = new_match(MATCH_ID);
    let saved = surface.lull_save().expect("a Lull saves");
    let (core, _) = support::core_beacon(&surface, 0);
    let mut damaged = saved.clone();
    if let Some(seat) = damaged.seats.first_mut() {
        seat.handles = vec![(core.raw(), String::from("e_01"))];
    }
    let error = resume(MATCH_ID, &damaged).expect_err("its own beacon");
    assert_eq!(error.code(), Code::InvalidArgument);
    assert!(
        error.message().contains("its own beacon"),
        "{}",
        error.message()
    );
    assert!(
        resume(MATCH_ID, &saved).is_ok(),
        "the save as written resumes"
    );
}

#[test]
fn a_damaged_seal_in_a_save_is_refused() {
    const MATCH_ID: &str = "m-t17-damaged";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let saved = surface
        .take_persistence()
        .save
        .expect("a Push's beginning is saved");
    assert!(
        resume(MATCH_ID, &saved).is_ok(),
        "the undamaged save resumes"
    );

    // The seal's text damaged: still a playbook, still compiles, not the one
    // that was sealed.
    let mut damaged = saved.clone();
    let seal = damaged
        .seats
        .first_mut()
        .and_then(|seat| seat.seal.as_mut())
        .expect("seat 0 sealed");
    let text = seal
        .playbook_jsonc
        .replace("\"timeout_ms\": 60000", "\"timeout_ms\": 59000");
    assert_ne!(text, seal.playbook_jsonc, "the text was damaged");
    seal.playbook_jsonc = text;
    let error = resume(MATCH_ID, &damaged).expect_err("a damaged seal");
    assert_eq!(error.code(), Code::InvalidArgument);
    assert!(
        error.message().contains("fingerprint"),
        "{}",
        error.message()
    );

    // The fingerprint damaged instead.
    let mut damaged = saved.clone();
    let seal = damaged
        .seats
        .get_mut(1)
        .and_then(|seat| seat.seal.as_mut())
        .expect("seat 1 sealed");
    seal.plan_fingerprint ^= 1;
    let error = resume(MATCH_ID, &damaged).expect_err("a damaged fingerprint");
    assert_eq!(error.code(), Code::InvalidArgument);
    assert!(error.message().contains("seat 1"), "{}", error.message());

    // And a planning snapshot that is not the saved one does not resume.
    let mut damaged = saved;
    if let Some(byte) = damaged.snapshot.last_mut() {
        *byte ^= 0xff;
    }
    let error = resume(MATCH_ID, &damaged).expect_err("a damaged snapshot");
    assert_eq!(error.code(), Code::InvalidArgument, "{}", error.message());
}

/// A restored seal is decoded once (S3's `vfyq2`, fix pass 2, item F), and
/// each of its three refusals keeps the code and the words it had when the
/// text was decoded twice: no canonical form, a fingerprint that does not
/// match, a text that will not compile.
#[test]
fn every_refusal_of_a_restored_seal_keeps_its_code_and_words() {
    const MATCH_ID: &str = "m-vfyq2-seal-words";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let saved = surface
        .take_persistence()
        .save
        .expect("a Push's beginning is saved");
    let with_seat_zero = |text: &str, fingerprint: Option<u64>| {
        let mut damaged = saved.clone();
        let seal = damaged
            .seats
            .first_mut()
            .and_then(|seat| seat.seal.as_mut())
            .expect("seat 0 sealed");
        seal.playbook_jsonc = text.to_owned();
        if let Some(fingerprint) = fingerprint {
            seal.plan_fingerprint = fingerprint;
        }
        resume(MATCH_ID, &damaged).expect_err("refused")
    };

    // No canonical form: the decode's own words, inside the save's.
    let error = with_seat_zero("{\"meta\": ", None);
    assert_eq!(error.code(), Code::InvalidArgument);
    let decoded = pharmakos_plan_core::decode_jsonc("{\"meta\": ")
        .expect_err("no canonical form")
        .message()
        .to_owned();
    assert_eq!(
        error.message(),
        format!(
            "seat 0's sealed playbook in this save has no canonical form (a sealed playbook has \
             no canonical form: {decoded}): the file is damaged"
        )
    );

    // A fingerprint that does not match the text beside it.
    let text = std::fs::read_to_string(
        support::workspace_root().join("crates/verifier/tests/cases/e0208_unknown_step_label.json"),
    )
    .expect("the committed case")
    .replace("\r\n", "\n");
    let canonical = pharmakos_plan_core::decode_jsonc(&text).expect("a canonical form");
    let fingerprint =
        pharmakos_sim::hash::plan_fingerprint_of(canonical.decoded()).expect("a fingerprint");
    let error = with_seat_zero(&text, Some(fingerprint ^ 1));
    assert_eq!(error.code(), Code::InvalidArgument);
    assert_eq!(
        error.message(),
        format!(
            "seat 0's sealed playbook in this save does not match the plan fingerprint saved \
             beside it ({} against {}): the file is damaged, or this build writes a different \
             canonical form than the one that saved it",
            pharmakos_sim::hex(fingerprint),
            pharmakos_sim::hex(fingerprint ^ 1)
        )
    );

    // A text whose fingerprint matches and which will not compile: a
    // condition on a step label the route does not have.
    let error = with_seat_zero(&text, Some(fingerprint));
    assert_eq!(error.code(), Code::InvalidArgument);
    let compiled =
        pharmakos_sim::interpreter::Plan::compile(canonical.decoded().message(), &support::rules())
            .expect_err("an unknown label");
    assert_eq!(
        error.message(),
        format!(
            "seat 0's sealed playbook in this save will not compile in this build: this \
             playbook qualifies and this build cannot execute it: {compiled}"
        )
    );
}

/// A restored seal's compile refusal names the label the text wrote quoted
/// (S3's `vfyq2`, fix pass 3, item M2 (a)): ESC, BEL and a right-to-left
/// override in a label come back escaped, never raw.
#[test]
fn a_restored_seals_compile_refusal_quotes_the_label() {
    const MATCH_ID: &str = "m-vfyq2-seal-quoted";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let saved = surface
        .take_persistence()
        .save
        .expect("a Push's beginning is saved");
    let label = "\u{1b}]0;owned\u{7}\u{202e}zz";
    let text = std::fs::read_to_string(
        support::workspace_root().join("crates/verifier/tests/cases/e0208_unknown_step_label.json"),
    )
    .expect("the committed case")
    .replace("\r\n", "\n")
    .replace(
        "\"nowhere\"",
        &pharmakos_proto::json::write(&Json::String(label.to_owned())),
    );
    let canonical = pharmakos_plan_core::decode_jsonc(&text).expect("a canonical form");
    let fingerprint =
        pharmakos_sim::hash::plan_fingerprint_of(canonical.decoded()).expect("a fingerprint");
    let mut damaged = saved;
    let seal = damaged
        .seats
        .first_mut()
        .and_then(|seat| seat.seal.as_mut())
        .expect("seat 0 sealed");
    seal.playbook_jsonc = text;
    seal.plan_fingerprint = fingerprint;
    let error = resume(MATCH_ID, &damaged).expect_err("refused");
    assert_eq!(error.code(), Code::InvalidArgument);
    for raw in ['\u{1b}', '\u{7}', '\u{202e}'] {
        assert!(!error.message().contains(raw), "{:?}", error.message());
    }
    assert!(error.message().contains("\\u001b"), "{:?}", error.message());
}

/// The notes' A2 classifies `views` as derived, with "every cursor and handle
/// from the dead process stale". A resumed process builds a fresh feed and
/// attaches it once, over the same match id, seed and map as the dead
/// process's first attach, so without the resume's generation in the view's
/// identity the two views would share an id and the old cursor would be read
/// as a place in the new view. It is `STALE_SNAPSHOT`, and a keyframe is the
/// client's way back.
#[test]
fn a_cursor_from_the_dead_process_is_stale_on_the_resumed_surface() {
    const MATCH_ID: &str = "m-t17-stale";
    let mut surface = new_match(MATCH_ID);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let page = result(
        &call_in_lull(
            &mut surface,
            &token,
            &mut left,
            "get_view",
            r#"{"cursor":""}"#,
        ),
        "get_view",
    );
    let cursor = text_of(&page, "next_cursor");
    let saved = surface.lull_save().expect("a Lull saves");

    let mut resumed = resume(MATCH_ID, &saved).expect("resumed");
    let token = seat_token(&mut resumed, 0);
    let mut left = FIRST_LULL_MS;
    let response = call_in_lull(
        &mut resumed,
        &token,
        &mut left,
        "get_view",
        &format!(r#"{{"cursor":"{cursor}"}}"#),
    );
    assert_eq!(
        code(&response),
        "STALE_SNAPSHOT",
        "a cursor the dead process issued is not a place in the resumed view"
    );
    let keyframe = call_in_lull(
        &mut resumed,
        &token,
        &mut left,
        "get_view",
        r#"{"cursor":""}"#,
    );
    let fresh = text_of(&result(&keyframe, "get_view"), "next_cursor");
    assert_ne!(fresh, cursor, "the resumed view is another view");
}

/// Decisions-log item 110 (5): v1 has one to three seats, and a lobby that asks
/// for a fourth -- or none -- is refused before a map is generated.
#[test]
fn a_fourth_seat_is_refused() {
    for seats in [0_u32, 4, 99] {
        let line = format!("m-t17-seats\t0x1\t{seats}\t-\t-\t2\tcustom\n");
        let error = Config::parse(&line).expect_err("refused");
        assert_eq!(error.code(), Code::InvalidArgument, "{seats} seats");
        let error = Host::open_from(
            &rules_json(),
            SEED,
            seats,
            &Settings {
                segment_lengths_ms: vec![SEGMENT_MS],
                round_limit: 2,
                first_round: None,
            },
            None,
        )
        .expect_err("refused");
        assert_eq!(error.code(), Code::InvalidArgument, "{seats} seats");
        assert!(
            error.message().contains("between 1 and 3"),
            "{}",
            error.message()
        );
        // And the door `gamectl scenario run` and `seat doctor` take, which
        // is handed a world config rather than a lobby's numbers.
        let world = WorldConfig {
            match_seed: SEED,
            seats,
            rules: rules(),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![SEGMENT_MS],
                round_limit: 2,
                first_round: None,
            },
        };
        let error = Host::open(&world, None).expect_err("refused by Host::open too");
        assert_eq!(error.code(), Code::InvalidArgument, "{seats} seats");
        assert!(
            error.message().contains("between 1 and 3"),
            "{}",
            error.message()
        );
    }
    let three =
        Config::parse("m-t17-seats\t0x1\t3\t-\t-\t2\tcustom\n").expect("three is v1's most");
    assert_eq!(three.seats, 3);
    assert!(
        Host::open_from(
            &rules_json(),
            SEED,
            3,
            &Settings {
                segment_lengths_ms: vec![SEGMENT_MS],
                round_limit: 2,
                first_round: None,
            },
            None,
        )
        .is_ok()
    );
}

/// A `sealed` save's Push is played again from its first tick, and the dead
/// process may have stamped the audit log well into it. The resumed gateway
/// tick starts no lower than the log's last, so the stamps do not go back.
#[test]
fn a_sealed_resume_starts_no_lower_than_the_audit_logs_last_tick() {
    const MATCH_ID: &str = "m-t17-tick-sealed";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let save = surface
        .take_persistence()
        .save
        .expect("a Push's beginning is saved");
    let at_the_push = surface.time().tick;
    // The dead process played part of that Push and audited as it went.
    for _ in 0..10 {
        let _ = surface.step().expect("a tick");
    }
    let dead = surface.time().tick;
    assert!(dead > at_the_push, "the Push moved the gateway's tick");

    let state = through_the_file(MATCH_ID, &save);
    let floor = Continuation {
        generation: 7,
        last_tick: dead.raw(),
    };
    let resumed = {
        let host = pristine();
        Surface::new(
            MATCH_ID,
            SEED,
            host.rules().clone(),
            FogPolicy::fogged(),
            &SEATS,
        )
        .expect("a surface")
        .resume(host, &state, floor)
    }
    .expect("a Push resumes");
    assert_eq!(resumed.time().phase, Phase::Push);
    assert_eq!(
        resumed.time().tick,
        dead,
        "the resumed Push stamps from where the dead process's log stopped"
    );
    // Without a floor, the saved offset alone puts it back at the Push's
    // first tick -- which is what the floor is for.
    let unfloored = resume(MATCH_ID, &save).expect("a Push resumes");
    assert_eq!(unfloored.time().tick, at_the_push);
}

/// A Lull's save carries what the Lull has spent, so the gateway's tick -- and
/// with it the audit log's stamps and every rate budget -- does not go back on
/// a resume.
#[test]
fn a_resumed_match_keeps_its_tick_monotonic() {
    const MATCH_ID: &str = "m-t17-tick";
    let mut surface = new_match(MATCH_ID);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    for _ in 0..20 {
        let _ = call_in_lull(&mut surface, &token, &mut left, "get_status", "{}");
    }
    let before = surface.time().tick;
    assert!(before.raw() > 0, "the Lull has spent something");
    let saved = surface.lull_save().expect("a Lull saves");
    let resumed = resume(MATCH_ID, &saved).expect("resumed");
    assert_eq!(resumed.time().tick, before);
}

/// The golden case the save's bytes are pinned by: one match's round-1 saves,
/// a `lull` one with both seats' seals and the `sealed` one its Push begins
/// with (S3's `fpstream`, part 2).
const SAVE_GOLDEN: &str = "save_round_one";

/// The committed save of `SAVE_GOLDEN`, `file` being `lull` or `sealed`.
fn committed_save(file: &str) -> std::path::PathBuf {
    support::workspace_root()
        .join("tests")
        .join("golden")
        .join("gateway")
        .join(SAVE_GOLDEN)
        .join(format!("expected.{file}.json"))
}

/// A save's file text as the golden holds it: the render and the one newline
/// every golden ends with (`tests/golden/README.md`, rule 3).
fn save_text(match_id: &str, state: &SavedMatch) -> String {
    let mut text = Save {
        stamp: Stamp::current(rules().rules_hash()),
        config: config_of(match_id),
        doctrines: Vec::new(),
        state: state.clone(),
    }
    .render();
    text.push('\n');
    text
}

/// Write the fresh save and compare it with the committed one, byte for byte.
fn save_golden(file: &str, text: &str) {
    assert!(!text.contains('\r'), "a save is written with LF endings");
    let fresh = support::target_dir()
        .join("golden")
        .join("gateway")
        .join(SAVE_GOLDEN);
    std::fs::create_dir_all(&fresh).expect("the fresh output's folder");
    std::fs::write(fresh.join(format!("actual.{file}.json")), text).expect("the fresh output");
    let committed = committed_save(file);
    let Ok(expected) = std::fs::read_to_string(&committed) else {
        panic!(
            "no committed golden at {}. A new case is committed by copying the fresh output \
             beside it, byte for byte, once it is right; `cargo xtask golden --bless` rewrites \
             only goldens that exist.",
            committed.display()
        );
    };
    assert!(
        expected == text,
        "the save at {} moved. tests/golden/gateway/README.md says what a diff means; the pull \
         request has to say which input moved it.",
        committed.display()
    );
}

/// A save is a format on players' disks (AGENTS.md section 5): this build
/// writes the same bytes for the same match as the build that committed the
/// golden, and a save that build wrote resumes here, its seals carrying the
/// fingerprints stamped beside them, and is written again byte for byte.
///
/// The golden was written by `main` at `bbddd094`, before the seal carried
/// its fingerprint (S3's `fpstream`, part 2), so the `plan_fingerprint` lines
/// it holds are the ones the save writer used to recompute from each seal's
/// text: this test failing is a fingerprint value, or the save's format,
/// moving. It was re-blessed once, when lane `retreat` (#230) moved
/// `VERIFIER_VERSION` from `0.1.0-s3.5` to `0.1.0-s3.6`: the stamp's
/// `verifier_version` and the two `report_hash` lines moved with it, which
/// hashes the version, and no `plan_fingerprint` line moved. Re-blessed again
/// by lane `opsave`, which made the save format version 4: the stamp's
/// `format_version` moved from 3 to 4 and each file gained its `last_push`
/// member (the `lull` file the Lull's feed, the `sealed` file none, both no
/// recap in round 1); no other line moved. Re-blessed a third time by lane
/// `vcap`, which moved `VERIFIER_VERSION` from `0.1.0-s3.6` to `0.1.0-s3.7`:
/// the stamp's `verifier_version` and the two `report_hash` lines again, and
/// nothing else. Main's version-3 file is kept as
/// `tests/fixtures/save-v3-round-one-lull.json`
/// (`a_save_written_before_the_defeat_rule_is_refused_by_its_snapshot_version`).
/// Re-blessed a fourth
/// time by lane `presence7`, which moved `VERIFIER_VERSION` from `0.1.0-s3.7`
/// to `0.1.0-s3.8` (decisions-log item 184 (3)): the stamp's
/// `verifier_version` and the `report_hash` lines, and no other line.
/// Re-blessed a fifth time by lane `leftout`, which moved `VERIFIER_VERSION`
/// from `0.1.0-s3.8` to `0.1.0-s3.9` (decisions-log item 183 (5)): the
/// stamp's `verifier_version` and the two `report_hash` lines, and no other
/// line. Re-blessed a sixth time by lane `defeat` (the defeat rule,
/// decisions-log item 235): the stamp's `rules_hash` (the respawn rows left
/// the table), `verifier_version` (`0.1.0-s3.9` to `0.1.0-s4.0`) and
/// `snapshot_version` (16 to 17), the `snapshot` itself (no
/// respawn columns), and every playbook text, `plan_fingerprint` and
/// `report_hash`, because the committed playbooks lost their `on_death`
/// block. Later format versions moved the stamp's `format_version` alone, as
/// `tests/golden/gateway/README.md` records, until M7's `sense2-wire` (16),
/// which gave each saved feed line its `seen_ms` too.
#[test]
fn a_save_is_written_byte_for_byte_and_a_committed_save_resumes() {
    const MATCH_ID: &str = "m-fpstream2-save";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    let lull = surface.lull_save().expect("a Lull saves");
    assert!(lull.seats.iter().all(|seat| seat.seal.is_some()));
    save_golden("lull", &save_text(MATCH_ID, &lull));
    assert!(surface.begin_push().expect("the Push begins"));
    let sealed = surface
        .take_persistence()
        .save
        .expect("a Push's beginning is saved");
    assert_eq!(sealed.boundary, Boundary::Sealed);
    save_golden("sealed", &save_text(MATCH_ID, &sealed));

    // The committed files, read as a resume reads them.
    for file in ["lull", "sealed"] {
        let text = std::fs::read_to_string(committed_save(file)).expect("the committed save");
        let save = Save::parse(text.trim_end_matches('\n')).expect("the committed save reads");
        save.check(&config_of(MATCH_ID), rules().rules_hash())
            .expect("the same rules, the same verifier, the same match");
        let resumed = {
            let host = pristine();
            Surface::new(
                MATCH_ID,
                SEED,
                host.rules().clone(),
                FogPolicy::fogged(),
                &SEATS,
            )
            .expect("a surface")
            .resume(host, &save.state, CONTINUATION)
        }
        .expect("the committed save resumes");
        for (seat, saved) in SEATS.iter().zip(&save.state.seats) {
            let held = resumed
                .seat_state(Subject::Seat(*seat), *seat)
                .expect("its own")
                .sealed()
                .expect("the seal is back");
            let stamped = saved.seal.as_ref().expect("a saved seal");
            assert_eq!(held.playbook_jsonc(), stamped.playbook_jsonc);
            assert_eq!(held.report_hash(), stamped.report_hash.as_slice());
        }
        // A Lull resumed from main's file is saved again as main saved it.
        if file == "lull" {
            let again = resumed.lull_save().expect("a resumed Lull saves");
            assert!(
                save_text(MATCH_ID, &again) == text,
                "a resumed Lull's save is not the save it was resumed from"
            );
        }
    }
}

/// A saved notebook is held to the rules' bound by its count, never through a
/// cast that saturates (S3's `fpstream`, part 2, fix pass 3): a notebook at the
/// bound resumes, and one a character past it is refused as a damaged file,
/// with the words a save past a bound has always had.
#[test]
fn a_saved_notebook_past_its_bound_is_refused() {
    const MATCH_ID: &str = "m-fpstream2-notebook-bound";
    let bound = rules()
        .message()
        .verifier
        .as_ref()
        .map(|verifier| verifier.notebook_max_chars)
        .expect("a verifier block");
    let bound = usize::try_from(bound).expect("a size");
    let surface = new_match(MATCH_ID);
    let saved = surface.lull_save().expect("a Lull saves");
    let with_notebook = |characters: usize| {
        let mut held = saved.clone();
        let seat = held.seats.first_mut().expect("seat 0");
        // A two-byte character, so a count of bytes would not pass for one of
        // characters.
        seat.notebook = "é".repeat(characters);
        held
    };
    assert!(
        resume(MATCH_ID, &with_notebook(bound)).is_ok(),
        "at the bound"
    );
    let refused = resume(MATCH_ID, &with_notebook(bound.saturating_add(1)))
        .expect_err("a character past the bound");
    assert_eq!(refused.code(), Code::InvalidArgument);
    assert_eq!(
        refused.message(),
        format!(
            "seat 0's notebook in this save is {} characters, past the {bound} a seat's \
             notebook may hold: the file is damaged",
            bound.saturating_add(1)
        )
    );
}

/// The committed save main wrote before the defeat rule (format version 3,
/// `bbddd094`'s round-1 `lull` file), its stamp's `verifier_version` and
/// `rules_hash` written as this build's
/// (`pharmakos_verifier::VERIFIER_VERSION` and the committed table's hash),
/// so that the one thing left for `Save::check` to refuse it by is the
/// snapshot's version, which this leaves as main wrote it. Each member must
/// stand exactly once, or the fixture is not the file this reads, and the
/// test fails saying so.
fn earlier_build_fixture(name: &str) -> String {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name),
    )
    .unwrap_or_else(|error| panic!("the fixture {name}: {error}"));
    let text = restamped(
        name,
        &text,
        "verifier_version",
        pharmakos_verifier::VERIFIER_VERSION,
    );
    restamped(
        name,
        &text,
        "rules_hash",
        &pharmakos_sim::hex(rules().rules_hash()),
    )
}

/// `text` with the string value of its one `member` replaced by `value`.
fn restamped(name: &str, text: &str, member: &str, value: &str) -> String {
    let lead = format!("\"{member}\": \"");
    assert_eq!(
        text.matches(&lead).count(),
        1,
        "{name} carries its stamp's `{member}` exactly once"
    );
    let (before, after) = text.split_once(&lead).expect("counted once above");
    let (_, rest) = after
        .split_once('"')
        .unwrap_or_else(|| panic!("{name}: the `{member}` value is unterminated"));
    format!("{before}{lead}{value}\"{rest}")
}

/// A save an earlier build wrote does not load (the defeat rule,
/// decisions-log item 235): the rule changed what a snapshot holds (no
/// respawn columns), so the snapshot's version moved from 16 to 17, and the
/// save main wrote before it, committed as a fixture, still reads as a file
/// and is refused by `check` on its snapshot's version, in words that name
/// both, with no converter. Its verifier stamp and rules hash are written as
/// this build's ([`earlier_build_fixture`]), so the snapshot's version is
/// what refuses it.
#[test]
fn a_save_written_before_the_defeat_rule_is_refused_by_its_snapshot_version() {
    const MATCH_ID: &str = "m-fpstream2-save";
    let text = earlier_build_fixture("save-v3-round-one-lull.json");
    let save = Save::parse(text.trim_end_matches('\n')).expect("the file itself still reads");
    assert_eq!(save.stamp.snapshot_version, 16, "written before the rule");
    const { assert!(pharmakos_sim::snapshot::SNAPSHOT_VERSION > 16) };
    let refused = save
        .check(&config_of(MATCH_ID), rules().rules_hash())
        .expect_err("a snapshot of another version");
    assert_eq!(refused.code(), Code::InvalidArgument);
    assert_eq!(
        refused.message(),
        format!(
            "this save's snapshot is version 16 and this build reads version {}",
            pharmakos_sim::snapshot::SNAPSHOT_VERSION
        )
    );
}

/// `state` as a format-version-3 save holds it, written and read back: no
/// last Push, under version 3's stamp. No file an earlier build wrote loads
/// any more (the test above), so the format's additive rule is held on a
/// save this build makes, written as version 3 wrote it.
fn as_version_3(match_id: &str, state: &SavedMatch) -> Save {
    let mut state = state.clone();
    state.last_push = None;
    let text = Save {
        stamp: Stamp {
            format_version: pharmakos_gateway::save::LAST_PUSH_ABSENT,
            ..Stamp::current(rules().rules_hash())
        },
        config: config_of(match_id),
        doctrines: Vec::new(),
        state,
    }
    .render();
    assert!(
        text.contains("\"format_version\": 3") && !text.contains("\"last_push\""),
        "version 3's text: its stamp, and no last Push"
    );
    Save::parse(&text).expect("a version-3 save reads")
}

/// A save without the last Push (format version 3, lane `opsave`) still
/// loads and resumes into its Lull, with no last Push: the format's
/// version-4 member is additive.
#[test]
fn a_version_3_save_still_resumes() {
    const MATCH_ID: &str = "m-fpstream2-save";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    let lull = surface.lull_save().expect("a Lull saves");
    let save = as_version_3(MATCH_ID, &lull);
    assert_eq!(
        save.stamp.format_version,
        pharmakos_gateway::save::LAST_PUSH_ABSENT
    );
    assert_eq!(save.state.last_push, None);
    save.check(&config_of(MATCH_ID), rules().rules_hash())
        .expect("the same rules, the same verifier, the same match");
    let host = pristine();
    let resumed = Surface::new(
        MATCH_ID,
        SEED,
        host.rules().clone(),
        FogPolicy::fogged(),
        &SEATS,
    )
    .expect("a surface")
    .resume(host, &save.state, CONTINUATION)
    .expect("a version-3 save resumes");
    assert_eq!(resumed.time().phase, Phase::Lull);
    let again = resumed.lull_save().expect("its Lull saves");
    assert!(again.last_push.is_some(), "and is saved again as version 4");
}

/// The member `key` of the object `value`.
fn member_mut<'a>(value: &'a mut Json, key: &str) -> &'a mut Json {
    let Json::Object(members) = value else {
        panic!("`{key}` is asked of an object");
    };
    match members.iter_mut().find(|(held, _)| held == key) {
        Some((_, value)) => value,
        None => panic!("no `{key}`"),
    }
}

/// A save this build wrote, whose last Push holds a round's record, as format
/// version 4 wrote it: the stamp's version, and the record without its count
/// of Sentry fire. This build writes version 8's shape only, so the older
/// text is made from its own, member by member.
fn as_version_4(text: &str) -> String {
    let mut root = pharmakos_proto::json::read(&older_than_6(
        text,
        pharmakos_gateway::save::SENTRY_FIRE_ABSENT,
    ))
    .expect("the save is JSON");
    let facts = member_mut(
        member_mut(member_mut(&mut root, "last_push"), "recap"),
        "facts",
    );
    let Json::Object(members) = facts else {
        panic!("the record is an object");
    };
    let before = members.len();
    members.retain(|(key, _)| key != "sentry_fire");
    assert_eq!(
        members.len().saturating_add(1),
        before,
        "the count was there to leave out"
    );
    pharmakos_proto::json::write(&root)
}

/// `text` stamped `version`.
fn stamped(text: &str, version: u32) -> String {
    let mut root = pharmakos_proto::json::read(text).expect("the save is JSON");
    *member_mut(member_mut(&mut root, "stamp"), "format_version") =
        Json::Number(version.to_string());
    pharmakos_proto::json::write(&root)
}

/// `text` without version 7's place on each line of the last Push's feed
/// (decisions-log item 279), which no older version wrote.
fn without_places(text: &str) -> String {
    let mut root = pharmakos_proto::json::read(text).expect("the save is JSON");
    let Json::Object(last_push) = member_mut(&mut root, "last_push") else {
        panic!("the save holds a last Push");
    };
    let Some((_, Json::Object(feed))) = last_push.iter_mut().find(|(key, _)| key == "feed") else {
        panic!("a Lull save's last Push holds its feed");
    };
    let Some((_, Json::Array(lines))) = feed.iter_mut().find(|(key, _)| key == "lines") else {
        panic!("the feed holds its lines");
    };
    for line in lines {
        let Json::Object(members) = line else {
            panic!("a line is an object");
        };
        let had = members.len();
        members.retain(|(key, _)| key != "place");
        assert_eq!(
            members.len().saturating_add(1),
            had,
            "each line's place was there to leave out"
        );
    }
    pharmakos_proto::json::write(&root)
}

/// `text` without version 6's config member (S4's slice 2), which no older
/// version wrote.
fn without_first_round(text: &str) -> String {
    let mut root = pharmakos_proto::json::read(text).expect("the save is JSON");
    let Json::Object(config) = member_mut(&mut root, "config") else {
        panic!("the config is an object");
    };
    let had = config.len();
    config.retain(|(key, _)| key != "first_round");
    assert_eq!(
        config.len().saturating_add(1),
        had,
        "the first-round setting was there to leave out"
    );
    pharmakos_proto::json::write(&root)
}

/// `text` with each memo written by its name alone, as every version before
/// 8 wrote it (decisions-log item 285): the round each memo carries is left
/// out.
fn without_memo_rounds(text: &str) -> String {
    let mut root = pharmakos_proto::json::read(text).expect("the save is JSON");
    let Json::Array(seats) = member_mut(&mut root, "seats") else {
        panic!("the seats are a list");
    };
    for seat in seats {
        let Json::Array(memos) = member_mut(seat, "memos") else {
            panic!("a seat's memos are a list");
        };
        for memo in memos {
            let name = match memo.get("memo") {
                Some(Json::String(name)) => name.clone(),
                other => panic!("a version-8 memo names its memo: {other:?}"),
            };
            *memo = Json::String(name);
        }
    }
    pharmakos_proto::json::write(&root)
}

/// `text` without version 9's record of the seats' doctrines (S4's `seat1`),
/// which no older version wrote.
fn without_doctrines(text: &str) -> String {
    let mut root = pharmakos_proto::json::read(text).expect("a save is JSON");
    if let Json::Object(members) = &mut root {
        members.retain(|(key, _)| key != "doctrines");
    }
    pharmakos_proto::json::write(&root)
}

/// `text`, a save this build wrote, stamped `version` and without version 8's
/// memo rounds, version 9's doctrines or version 10's gun fire members, which
/// no older version wrote.
fn older_than_8(text: &str, version: u32) -> String {
    stamped(
        &without_memo_rounds(&without_doctrines(&without_gun_names(&without_seen(text)))),
        version,
    )
}

/// `text` without version 17's members (M7's `sense1b3`), which no older version
/// wrote: the lines a seat has not been told, and where the Stake stands that a
/// line of the last Push's feed was brought to.
fn without_held(text: &str) -> String {
    let mut root = pharmakos_proto::json::read(text).expect("the save is JSON");
    let last_push = member_mut(&mut root, "last_push");
    let _ = member_mut(last_push, "held");
    if let Json::Object(members) = last_push {
        members.retain(|(key, _)| key != "held");
    }
    let feed = member_mut(last_push, "feed");
    if *feed != Json::Null {
        let Json::Array(lines) = member_mut(feed, "lines") else {
            panic!("the feed holds its lines");
        };
        for line in lines {
            let _ = member_mut(line, "told_at");
            if let Json::Object(members) = line {
                members.retain(|(key, _)| key != "told_at");
            }
        }
    }
    pharmakos_proto::json::write(&root)
}

/// `text` without version 16's members (M7's `sense2`), which no older version
/// wrote: when what each line of the last Push's feed tells was seen, and the
/// record's reports told late.
fn without_seen(text: &str) -> String {
    let text = without_held(text);
    let mut root = pharmakos_proto::json::read(&text).expect("the save is JSON");
    let last_push = member_mut(&mut root, "last_push");
    // A `sealed` save holds no feed: its Push replays its own.
    let feed = member_mut(last_push, "feed");
    if *feed != Json::Null {
        let Json::Array(lines) = member_mut(feed, "lines") else {
            panic!("the feed holds its lines");
        };
        for line in lines {
            let _ = member_mut(line, "seen_ms");
            if let Json::Object(members) = line {
                members.retain(|(key, _)| key != "seen_ms");
            }
        }
    }
    let facts = member_mut(member_mut(last_push, "recap"), "facts");
    let _ = member_mut(facts, "reports");
    if let Json::Object(members) = facts {
        members.retain(|(key, _)| key != "reports");
    }
    pharmakos_proto::json::write(&root)
}

/// `text` without version 10's gun fire members (M3), which no older
/// version wrote: the record's own blasts (`blast_own`), and each Sentry
/// fire row's machine, since every row an older version wrote was a
/// Sentry's.
fn without_gun_names(text: &str) -> String {
    let mut root = pharmakos_proto::json::read(text).expect("the save is JSON");
    if let Json::Object(save) = &mut root
        && let Some((_, Json::Object(last_push))) =
            save.iter_mut().find(|(key, _)| key == "last_push")
        && let Some((_, Json::Object(recap))) = last_push.iter_mut().find(|(key, _)| key == "recap")
        && let Some((_, Json::Object(facts))) = recap.iter_mut().find(|(key, _)| key == "facts")
    {
        let had = facts.len();
        facts.retain(|(key, _)| {
            !matches!(
                key.as_str(),
                "blast_own" | "ward_drops" | "study" | "tampering"
            )
        });
        assert_eq!(
            facts.len().saturating_add(4),
            had,
            "the record's own blasts, dropped wards, study and tampering were there to leave out"
        );
        if let Some((_, Json::Array(rows))) = facts.iter_mut().find(|(key, _)| key == "sentry_fire")
        {
            for row in rows {
                let Json::Object(members) = row else {
                    panic!("a fire row is an object");
                };
                let machine = members
                    .iter()
                    .find(|(key, _)| key == "machine")
                    .map(|(_, value)| value.clone());
                assert_eq!(
                    machine,
                    Some(Json::Number(String::from("7"))),
                    "a row an older version can hold is a Sentry's"
                );
                members.retain(|(key, _)| key != "machine");
            }
        }
    }
    pharmakos_proto::json::write(&root)
}

/// `text`, a save this build wrote, stamped `version` and without version 8's
/// memo rounds or version 7's places, which no older version wrote.
fn older_than_7(text: &str, version: u32) -> String {
    older_than_8(&without_places(text), version)
}

/// `text`, a save this build wrote, stamped `version` and without version 6's
/// config member or version 7's places, which no older version wrote.
fn older_than_6(text: &str, version: u32) -> String {
    without_first_round(&older_than_7(text, version))
}

/// How many of the lines `token`'s feed tells, page by page, carry a place
/// (`at`).
fn told_places(surface: &mut Surface, token: &Token) -> usize {
    let mut told = 0_usize;
    let mut cursor = String::new();
    for _ in 0..64 {
        let answer = call(
            surface,
            token,
            "get_segment_feed",
            &format!(
                "{{\"detail\":\"full\",\"limit\":256,\"cursor\":{}}}",
                quote(&cursor)
            ),
        );
        let page = result(&answer, "get_segment_feed");
        cursor = match page.get("next_cursor") {
            Some(Json::String(next)) => next.clone(),
            other => panic!("a cursor: {other:?}"),
        };
        let Some(Json::Array(events)) = page.get("events") else {
            panic!("a page's events");
        };
        if events.is_empty() {
            return told;
        }
        told = told.saturating_add(
            events
                .iter()
                .filter(|event| event.get("at").is_some())
                .count(),
        );
    }
    panic!("the feed ends within 64 pages");
}

/// Every place `surface`'s seats are told by their feeds, summed.
fn places_told_to_the_seats(surface: &mut Surface) -> usize {
    surface.set_limits(pharmakos_gateway::limit::Limits {
        per_tick: 100_000,
        per_window: 1_000_000,
        window_ticks: 200,
    });
    SEATS
        .iter()
        .map(|seat| {
            let token = seat_token(surface, seat.raw());
            told_places(surface, &token)
        })
        .sum()
}

/// A save item 239's build wrote (format version 4, snapshot version 18),
/// committed as a fixture: main's own round-one Lull save, as it stood when
/// that lane began. The Build target's wait column (decisions-log item 246)
/// changed what a snapshot holds, so the snapshot's version moved from 18 to
/// 19, and this file still reads as a file and is refused by `check` on its
/// snapshot's version, in words that name both, with no converter, as the
/// version-3 fixture is. Its verifier stamp and rules hash are written as this
/// build's ([`earlier_build_fixture`]), so the snapshot's version is what
/// refuses it. Format version 4's additive rule is held on a save this build
/// writes, by the test below.
#[test]
fn a_version_4_save_written_before_the_wait_column_is_refused_by_its_snapshot_version() {
    const MATCH_ID: &str = "m-fpstream2-save";
    let text = earlier_build_fixture("save-v4-round-one-lull.json");
    let save = Save::parse(text.trim_end_matches('\n')).expect("the file itself still reads");
    assert_eq!(
        save.stamp.format_version,
        pharmakos_gateway::save::SENTRY_FIRE_ABSENT
    );
    assert_eq!(
        save.stamp.snapshot_version, 18,
        "written before the wait column"
    );
    const { assert!(pharmakos_sim::snapshot::SNAPSHOT_VERSION > 18) };
    let refused = save
        .check(&config_of(MATCH_ID), rules().rules_hash())
        .expect_err("a snapshot of another version");
    assert_eq!(refused.code(), Code::InvalidArgument);
    assert_eq!(
        refused.message(),
        format!(
            "this save's snapshot is version 18 and this build reads version {}",
            pharmakos_sim::snapshot::SNAPSHOT_VERSION
        )
    );
}

/// A save whose last Push holds no count of Sentry fire (format version 4,
/// before S4's slice 1) still loads and resumes into its Lull: the format's
/// version-5 member is additive. Its recap says the count was not kept, which
/// the live Lull's never says; and saved again it is a version-10 file whose
/// count is written as not kept, never as an empty one.
#[test]
fn a_version_4_save_still_resumes_and_its_recap_says_the_count_was_not_kept() {
    const MATCH_ID: &str = "m-sen3-save";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let _ = play_push(&mut surface);
    close_round(&mut surface);
    let lull = surface.lull_save().expect("round 2's Lull saves");
    let recap_of = |surface: &mut Surface| {
        let token = seat_token(surface, 0);
        text_of(
            &result(&call(surface, &token, "get_recap", "{}"), "get_recap"),
            "prose",
        )
    };
    let live = recap_of(&mut surface);
    assert!(!live.contains("Sentry"), "no Sentry stood: {live}");

    let hash = rules().rules_hash();
    let current = Save {
        stamp: Stamp::current(hash),
        config: config_of(MATCH_ID),
        doctrines: Vec::new(),
        state: lull,
    }
    .render();
    assert!(
        current.contains("\"sentry_fire\": []"),
        "the live count, empty"
    );
    let text = as_version_4(&current);
    assert!(
        text.contains("\"format_version\": 4")
            && text.contains("\"last_push\"")
            && text.contains("\"facts\"")
            && !text.contains("\"sentry_fire\""),
        "version 4's text: its stamp, the round's record, and no count"
    );
    let save = Save::parse(&text).expect("a version-4 save reads");
    assert_eq!(
        Save::parse(&save.render()).expect("written back, it reads"),
        save,
        "a version-4 save is written back as it was read"
    );
    save.check(&config_of(MATCH_ID), hash)
        .expect("the same rules, the same verifier, the same match");
    let host = pristine();
    let mut resumed = Surface::new(
        MATCH_ID,
        SEED,
        host.rules().clone(),
        FogPolicy::fogged(),
        &SEATS,
    )
    .expect("a surface")
    .resume(host, &save.state, CONTINUATION)
    .expect("a version-4 save resumes");
    assert_eq!(resumed.time().phase, Phase::Lull);
    let told = recap_of(&mut resumed);
    assert_eq!(
        told,
        format!(
            "{live} This match was resumed from a save an earlier build wrote, which kept no \
             record of the wards that lost their cover, no count of Sentry fire, no count of the \
             blasts that hit your own, no record of your study, no record of tampering and no \
             record of the reports that came late for this round."
        ),
        "the live recap, and the one sentence for the records that were not kept"
    );

    let again = Save {
        stamp: Stamp::current(hash),
        config: config_of(MATCH_ID),
        doctrines: Vec::new(),
        state: resumed.lull_save().expect("its Lull saves"),
    }
    .render();
    assert!(
        again.contains(&format!("\"format_version\": {SAVE_FORMAT_VERSION}"))
            && again.contains("\"sentry_fire\": null"),
        "saved again at this build's version, the count still not kept"
    );
    let reread = Save::parse(&again).expect("its own file");
    assert_eq!(reread.stamp.format_version, SAVE_FORMAT_VERSION);

    // A version-4 text that carries a count is not one version 4 wrote, and a
    // version-5 text without one is not one this build wrote.
    for (damaged, why) in [
        (
            older_than_6(&current, pharmakos_gateway::save::SENTRY_FIRE_ABSENT),
            "version 4 with a count",
        ),
        (
            text.replacen("\"format_version\": 4", "\"format_version\": 5", 1),
            "version 5 without one",
        ),
    ] {
        assert_eq!(
            Save::parse(&damaged).expect_err(why).code(),
            Code::InvalidArgument,
            "{why}"
        );
    }
}

/// A save whose last Push's feed names no line's place (format version 6,
/// before decisions-log item 279) still loads, is written back as it was read,
/// and resumes into its Lull; saved again it is a version-10 file whose every
/// line's place is `null`, never one guessed. A version-6 text that names a
/// place, and a version-7 text that leaves one out, are each refused.
#[test]
fn a_version_6_save_still_resumes_and_its_lines_are_told_no_place() {
    const MATCH_ID: &str = "m-place-save";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let _ = play_push(&mut surface);
    close_round(&mut surface);
    let lull = surface.lull_save().expect("round 2's Lull saves");
    let live_places = places_told_to_the_seats(&mut surface);
    let hash = rules().rules_hash();
    let current = Save {
        stamp: Stamp::current(hash),
        config: config_of(MATCH_ID),
        doctrines: Vec::new(),
        state: lull,
    }
    .render();
    let private_places = current.matches("\"place\": [").count();
    assert!(
        private_places > 0,
        "the round told some private line its place, so leaving them out is seen"
    );
    let text = older_than_7(&current, pharmakos_gateway::save::PLACE_ABSENT);
    assert!(
        text.contains("\"format_version\": 6") && !text.contains("\"place\""),
        "version 6's text: its stamp, and no place"
    );
    let save = Save::parse(&text).expect("a version-6 save reads");
    assert_eq!(
        Save::parse(&save.render()).expect("written back, it reads"),
        save,
        "a version-6 save is written back as it was read"
    );
    assert!(
        !save.render().contains("\"place\""),
        "written back, it names no place"
    );
    save.check(&config_of(MATCH_ID), hash)
        .expect("the same rules, the same verifier, the same match");
    let host = pristine();
    let mut resumed = Surface::new(
        MATCH_ID,
        SEED,
        host.rules().clone(),
        FogPolicy::fogged(),
        &SEATS,
    )
    .expect("a surface")
    .resume(host, &save.state, CONTINUATION)
    .expect("a version-6 save resumes");
    assert_eq!(resumed.time().phase, Phase::Lull);
    let resumed_places = places_told_to_the_seats(&mut resumed);
    assert_eq!(
        live_places.checked_sub(private_places),
        Some(resumed_places),
        "the resumed feeds tell every place the live ones did but the private lines' own \
         (this match's seats are told no world line; `feed.rs`'s \
         `a_line_is_told_its_place_by_its_audience` holds a world line's place, which a save \
         never holds apart from its audience)"
    );
    let again = Save {
        stamp: Stamp::current(hash),
        config: config_of(MATCH_ID),
        doctrines: Vec::new(),
        state: resumed.lull_save().expect("its Lull saves"),
    }
    .render();
    assert!(
        again.contains(&format!("\"format_version\": {SAVE_FORMAT_VERSION}"))
            && again.contains("\"place\": null")
            && !again.contains("\"place\": ["),
        "saved again at this build's version, every line told no place"
    );

    for (damaged, why) in [
        (
            current
                .replacen("\"format_version\": 9", "\"format_version\": 6", 1)
                .replacen(
                    ",
  \"doctrines\": []",
                    "",
                    1,
                ),
            "version 6 with places",
        ),
        (
            text.replacen("\"format_version\": 6", "\"format_version\": 7", 1),
            "version 7 without them",
        ),
    ] {
        assert_eq!(
            Save::parse(&damaged).expect_err(why).code(),
            Code::InvalidArgument,
            "{why}"
        );
    }
}

/// A save written before the first round's match setting (format version 5,
/// before S4's slice 2) still loads, is written back as it was read, and
/// resumes into its Lull; saved again it is a version-10 file. A version-5 text
/// that holds the setting, or a line's place, is refused.
#[test]
fn a_version_5_save_still_resumes() {
    const MATCH_ID: &str = "m-place-save-5";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let _ = play_push(&mut surface);
    close_round(&mut surface);
    let lull = surface.lull_save().expect("round 2's Lull saves");
    let hash = rules().rules_hash();
    let current = Save {
        stamp: Stamp::current(hash),
        config: config_of(MATCH_ID),
        doctrines: Vec::new(),
        state: lull,
    }
    .render();
    assert!(
        current.contains("\"sentry_fire\": []"),
        "no Sentry fired, so the record's rows read the same in version 5"
    );
    let text = older_than_6(&current, pharmakos_gateway::save::FIRST_ROUND_ABSENT);
    assert!(
        text.contains("\"format_version\": 5")
            && !text.contains("\"first_round\"")
            && !text.contains("\"place\""),
        "version 5's text: its stamp, and neither the setting nor a place"
    );
    let save = Save::parse(&text).expect("a version-5 save reads");
    assert_eq!(
        Save::parse(&save.render()).expect("written back, it reads"),
        save,
        "a version-5 save is written back as it was read"
    );
    save.check(&config_of(MATCH_ID), hash)
        .expect("the same rules, the same verifier, the same match");
    let host = pristine();
    let resumed = Surface::new(
        MATCH_ID,
        SEED,
        host.rules().clone(),
        FogPolicy::fogged(),
        &SEATS,
    )
    .expect("a surface")
    .resume(host, &save.state, CONTINUATION)
    .expect("a version-5 save resumes");
    assert_eq!(resumed.time().phase, Phase::Lull);
    let again = Save {
        stamp: Stamp::current(hash),
        config: config_of(MATCH_ID),
        doctrines: Vec::new(),
        state: resumed.lull_save().expect("its Lull saves"),
    }
    .render();
    assert!(
        again.contains(&format!("\"format_version\": {SAVE_FORMAT_VERSION}"))
            && again.contains("\"first_round\": null"),
        "saved again as this build's version, with no setting"
    );

    for (damaged, why) in [
        (
            older_than_7(&current, pharmakos_gateway::save::FIRST_ROUND_ABSENT),
            "version 5 with the setting",
        ),
        (
            without_first_round(&older_than_8(
                &current,
                pharmakos_gateway::save::FIRST_ROUND_ABSENT,
            )),
            "version 5 with places",
        ),
    ] {
        assert_eq!(
            Save::parse(&damaged).expect_err(why).code(),
            Code::InvalidArgument,
            "{why}"
        );
    }
}

/// One damage of a seat's saved drafts.
type DraftsDamage = Box<dyn Fn(&mut Vec<pharmakos_gateway::surface::Draft>)>;

/// The draft rule across a resume (lane `opsave`, fix passes 1 and 2; the
/// reviews' hosted probes): a seat that keeps 31 drafts of its own and seals
/// carries its seal into the next Lull as the gateway's `carried` draft; that
/// Lull saves and resumes and lists 32, and the carried draft is not counted
/// against the 32 a seat may keep: a 32nd of its own is taken, a 33rd is
/// refused in words that say what the player can do, and so is a save under
/// the carried id. The Lull holding 32 of its own and the carried one saves
/// and resumes and lists all 33; a save holding 33 of its own, or the carried
/// draft twice, is refused typed.
#[test]
fn a_seat_with_every_draft_and_a_seal_resumes_its_next_lull() {
    const MATCH_ID: &str = "m-opsave-drafts";
    let max = pharmakos_gateway::surface::planning::MAX_DRAFTS;
    let mut surface = new_match(MATCH_ID);
    let token = seat_token(&mut surface, 0);
    let mut left = FIRST_LULL_MS;
    let body = walk_east(&surface, 0, 3, 0);
    let save_draft = |surface: &mut Surface, token: &Token, left: &mut i32, id: &str| {
        call_in_lull(
            surface,
            token,
            left,
            "save_draft",
            &format!(
                "{{\"draft_id\":\"{id}\",\"playbook_jsonc\":{}}}",
                quote(&body)
            ),
        )
    };
    for index in 0..max.saturating_sub(1) {
        let answer = save_draft(&mut surface, &token, &mut left, &format!("own-{index}"));
        let _ = result(&answer, "save_draft");
    }
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let _ = play_push(&mut surface);
    close_round(&mut surface);
    let saved = surface.lull_save().expect("round 2's Lull saves");
    let held = saved.seats.first().expect("seat 0").drafts.len();
    assert_eq!(held, 32, "31 of its own and the carried one");

    let mut resumed = resume(MATCH_ID, &saved).expect("the Lull resumes");
    let token = seat_token(&mut resumed, 0);
    let mut left = FIRST_LULL_MS;
    let listed = result(
        &call_in_lull(&mut resumed, &token, &mut left, "list_drafts", "{}"),
        "list_drafts",
    );
    assert_eq!(support::array_of(&listed, "drafts").len(), 32);
    // At 31 of its own beside the carried one, the 32nd of its own is taken:
    // the carried draft is the gateway's and is not counted against the 32.
    let last = format!("own-{}", max.saturating_sub(1));
    let _ = result(
        &save_draft(&mut resumed, &token, &mut left, &last),
        "the 32nd draft of its own beside the carried one",
    );
    let refused = save_draft(&mut resumed, &token, &mut left, &format!("own-{max}"));
    assert_eq!(code(&refused), "INVALID_ARGUMENT", "{refused:?}");
    assert_eq!(
        text_of(refused.get("error").expect("an error"), "message"),
        format!(
            "this seat holds {max} drafts of its own, as many as it may, and a draft is never \
             deleted: save under one of their ids to replace that draft"
        )
    );
    let carried = save_draft(&mut resumed, &token, &mut left, "carried");
    assert_eq!(
        code(&carried),
        "INVALID_ARGUMENT",
        "the carried id: {carried:?}"
    );
    let _ = result(
        &save_draft(&mut resumed, &token, &mut left, "own-0"),
        "a save over one of its own ids replaces that draft",
    );

    let saved = resumed.lull_save().expect("the full Lull saves");
    let held = saved.seats.first().expect("seat 0").drafts.len();
    assert_eq!(held, 33, "32 of its own and the carried one");
    let mut again = resume(MATCH_ID, &saved).expect("the full Lull resumes");
    let token = seat_token(&mut again, 0);
    let mut left = FIRST_LULL_MS;
    let listed = result(
        &call_in_lull(&mut again, &token, &mut left, "list_drafts", "{}"),
        "list_drafts",
    );
    assert_eq!(support::array_of(&listed, "drafts").len(), 33);
    each_damage_of_the_draft_rule_is_refused(MATCH_ID, &saved);
}

/// A save holding 33 drafts of its own, or the carried draft twice, is
/// refused typed at its read, whatever else it holds.
fn each_damage_of_the_draft_rule_is_refused(match_id: &str, saved: &SavedMatch) {
    let cases: [(&str, DraftsDamage); 2] = [
        (
            "33 drafts of its own",
            Box::new(|drafts: &mut Vec<pharmakos_gateway::surface::Draft>| {
                for draft in drafts.iter_mut() {
                    if draft.draft_id == "carried" {
                        draft.draft_id = String::from("own-extra");
                    }
                }
            }),
        ),
        (
            "the carried draft twice",
            Box::new(|drafts: &mut Vec<pharmakos_gateway::surface::Draft>| {
                if let Some(own) = drafts.first_mut() {
                    own.draft_id = String::from("carried");
                }
            }),
        ),
    ];
    for (what, mutate) in cases {
        let mut damaged = saved.clone();
        if let Some(seat) = damaged.seats.first_mut() {
            mutate(&mut seat.drafts);
        }
        let text = Save {
            stamp: Stamp::current(rules().rules_hash()),
            config: config_of(match_id),
            doctrines: Vec::new(),
            state: damaged,
        }
        .render();
        let error = Save::parse(&text).expect_err(what);
        assert_eq!(error.code(), Code::InvalidArgument, "{what}");
        assert!(
            error.message().contains("draft"),
            "{what}: {}",
            error.message()
        );
    }
}

/// A `sealed` save without the last Push (format version 3) resumes into its
/// Push, as it always did: the Push was sealed, not played, so replaying it
/// is the Push itself. Its next Lull's feed is that replayed Push's own,
/// `segment_ended` and all, so the Lull reads the Push it follows (the
/// operator does not read it as `PushUnread::Resumed`). As the `lull` test,
/// it is a save this build makes, written as version 3 wrote it
/// ([`as_version_3`]).
#[test]
fn a_version_3_sealed_save_resumes_into_its_push_and_its_next_lull_shows_it() {
    const MATCH_ID: &str = "m-fpstream2-save";
    let mut surface = new_match(MATCH_ID);
    plan_round(&mut surface);
    assert!(surface.begin_push().expect("the Push begins"));
    let sealed = surface
        .take_persistence()
        .save
        .expect("a Push's beginning is saved");
    let save = as_version_3(MATCH_ID, &sealed);
    let text = save.render();
    assert_eq!(save.stamp.format_version, 3);
    assert_eq!(save.state.boundary, Boundary::Sealed);
    assert!(
        u64::try_from(text.len()).expect("small")
            <= Save::max_bytes(&config_of(MATCH_ID), &rules()).expect("a bound"),
        "a save this size is within the bound a resume reads to"
    );
    save.check(&config_of(MATCH_ID), rules().rules_hash())
        .expect("the same rules, the same verifier, the same match");
    let host = pristine();
    let mut resumed = Surface::new(
        MATCH_ID,
        SEED,
        host.rules().clone(),
        FogPolicy::fogged(),
        &SEATS,
    )
    .expect("a surface")
    .resume(host, &save.state, CONTINUATION)
    .expect("a version-3 sealed save resumes");
    assert_eq!(resumed.time().phase, Phase::Push, "into its Push");
    let _ = play_push(&mut resumed);
    close_round(&mut resumed);
    assert_eq!(resumed.time().phase, Phase::Lull);
    let token = seat_token(&mut resumed, 0);
    let mut left = FIRST_LULL_MS;
    let feed = call_in_lull(
        &mut resumed,
        &token,
        &mut left,
        "get_segment_feed",
        "{\"detail\":\"full\"}",
    );
    assert!(
        pharmakos_proto::json::write(&feed).contains("segment_ended"),
        "the next Lull's feed shows the replayed Push"
    );
}

/// `Save::max_bytes` bounds a match by its own ladder (lane `opsave`, fix
/// pass 2, item 7): the feed's term is the live feed's retention over the
/// longest Push **this** match plays, never the rules' ladder chained in. A
/// match of 1-second Pushes is bounded below one of the rules' own ladder,
/// rounds past the round limit do not count, and the bound is printed
/// beside every committed save and the largest save of a played match.
#[test]
fn the_save_bound_is_the_matchs_own_and_is_printed_beside_its_saves() {
    const MATCH_ID: &str = "m-opsave-bound-played";
    let rules = rules();
    let with = |segment_lengths_ms: Vec<i32>, round_limit: u32| {
        let config = Config {
            segment_lengths_ms,
            round_limit,
            ..config_of("m-opsave-bound")
        };
        Save::max_bytes(&config, &rules).expect("a bound")
    };
    let short = with(vec![1_000], 2);
    let ladder = with(Vec::new(), 2);
    assert!(
        short < ladder,
        "a 1-second match is bounded by its own Pushes ({short}), not the rules' ladder ({ladder})"
    );
    assert_eq!(
        with(vec![1_000, 480_000], 1),
        short,
        "a round the limit never plays does not count"
    );
    assert!(
        with(vec![1_000, 480_000], 2) > short,
        "a round it plays does"
    );

    // The committed saves, each beside the bound of its own match.
    let root = support::workspace_root();
    for path in [
        "crates/gateway/tests/fixtures/save-v3-round-one-lull.json",
        "tests/golden/gateway/save_round_one/expected.lull.json",
        "tests/golden/gateway/save_round_one/expected.sealed.json",
    ] {
        let text = std::fs::read_to_string(root.join(path)).expect("a committed save");
        let save = Save::parse(text.trim_end_matches('\n')).expect("it reads");
        let bound = Save::max_bytes(&save.config, &rules).expect("a bound");
        let size = u64::try_from(text.len()).expect("small");
        println!("{path}: {size} bytes, bound {bound} bytes");
        assert!(size <= bound, "{path}");
    }

    // A played match's largest save, at every boundary it saves.
    let mut surface = new_match(MATCH_ID);
    let mut largest = 0_usize;
    let mut measure = |saved: SavedMatch| {
        let text = Save {
            stamp: Stamp::current(rules.rules_hash()),
            config: config_of(MATCH_ID),
            doctrines: Vec::new(),
            state: saved,
        }
        .render();
        largest = largest.max(text.len());
    };
    for _ in 0..ROUNDS {
        measure(surface.lull_save().expect("a Lull saves"));
        plan_round(&mut surface);
        assert!(surface.begin_push().expect("the Push begins"));
        if let Some(saved) = surface.take_persistence().save {
            measure(saved);
        }
        let _ = play_push(&mut surface);
        if let Some(saved) = surface.take_persistence().save {
            measure(saved);
        }
        close_round(&mut surface);
        if surface.time().phase != Phase::Lull {
            break;
        }
    }
    let bound = Save::max_bytes(&config_of(MATCH_ID), &rules).expect("a bound");
    println!("{MATCH_ID}: largest save {largest} bytes, bound {bound} bytes");
    assert!(u64::try_from(largest).expect("small") <= bound);
}

/// The widest doctrine the check takes, in each shape its bound allows,
/// written canonically and recorded as a save and `match.json` record it, fits
/// `DOCTRINE_RECORD_BYTES` (S4's `seat1`): every label, the title and the note
/// at their longest, of four-byte characters, which escape no smaller; and of
/// quote marks, which a record escapes twice; the longest reading (the
/// treasury's), and the one Sentry card and the one guns card a doctrine may
/// hold, each machine with `MAX_GRADE_ROTES` rotes of the longest id.
#[test]
fn a_doctrine_record_fits_its_room() {
    use pharmakos_proto::doctrine::{
        MAX_LABEL_CHARS, MAX_NOTE_CHARS, MAX_STEWARD_CARDS, MAX_TITLE_CHARS,
    };
    for wide in ["\u{1f702}", "\\\""] {
        let text = |chars: usize| wide.repeat(chars);
        let label = text(MAX_LABEL_CHARS);
        let when =
            "\"when\": {\"treasury\": {\"dollars\": {\"op\": \"LT\", \"value\": -2147483648}}}";
        // A machine's rotes at their widest: `MAX_GRADE_ROTES` rotes of the
        // longest id, five at each grade, none twice.
        let widest_rotes = || {
            let mut listed = Vec::new();
            for (grade, letters) in [
                ("UNKEYED", "abcde"),
                ("VOUCHED", "fghij"),
                ("COMMISSIONED", "klmno"),
            ] {
                for letter in letters.chars() {
                    listed.push(format!(
                        "{{\"grade\": \"{grade}\", \"rote\": \"{}\"}}",
                        letter
                            .to_string()
                            .repeat(pharmakos_proto::library::MAX_ID_BYTES)
                    ));
                }
            }
            assert_eq!(listed.len(), pharmakos_proto::doctrine::MAX_GRADE_ROTES);
            listed.join(", ")
        };
        let rotes = widest_rotes();
        // The one Sentry card and the one guns card a doctrine may hold, each at
        // its widest: every gun, each with its rotes at their widest.
        let sentry = format!(
            "{{\"label\": \"{label}\", {when}, \"play\": {{\"raise_sentry\": {{\"site\": \
             {{\"kind\": \"CORE\"}}, \"rotes\": [{rotes}]}}}}}}"
        );
        let guns = format!(
            "{{\"label\": \"{label}\", {when}, \"play\": {{\"arm_guns\": {{\"site\": \
             {{\"kind\": \"CORE\"}}, \"guns\": [{{\"machine\": \"autocannon\", \"rotes\": \
             [{rotes}]}}, {{\"machine\": \"mortar\", \"rotes\": [{rotes}]}}, {{\"machine\": \
             \"core\", \"rotes\": [{rotes}]}}]}}}}}}"
        );
        let mut cards = vec![sentry, guns];
        cards.extend(vec![
            format!(
                "{{\"label\": \"{label}\", {when}, \"play\": {{\"cover_vent\": {{\"choose\": \
                 {{\"kind\": \"BEST_WORTH_FOR_TIME\"}}}}}}}}"
            );
            MAX_STEWARD_CARDS - 2
        ]);
        let doctrine: pharmakos_proto::gp::v1::Doctrine = pharmakos_proto::json::decode(&format!(
            "{{\"schema_version\": {{\"major\": 1}}, \"id\": \"widest\", \"title\": \"{}\", \
             \"note\": \"{}\", \"cards\": [{}]}}",
            text(MAX_TITLE_CHARS),
            text(MAX_NOTE_CHARS),
            cards.join(", ")
        ))
        .expect("the widest doctrine decodes");
        pharmakos_proto::doctrine::check(&doctrine).expect("the check takes it");
        let canonical = String::from_utf8(
            pharmakos_proto::fingerprint::doctrine_canonical_input(&doctrine).expect("canonical"),
        )
        .expect("UTF-8");
        let record = format!(
            "{{\"seat\": 2, \"id\": \"widest\", \"fingerprint\": \"0123456789abcdef\", \
             \"doctrine\": {}}}",
            pharmakos_proto::json::write(&Json::String(canonical)).trim_end()
        );
        assert!(
            record.len() <= pharmakos_gateway::save::DOCTRINE_RECORD_BYTES,
            "{wide:?}: a record of {} bytes, past {}",
            record.len(),
            pharmakos_gateway::save::DOCTRINE_RECORD_BYTES
        );
    }
}

/// A match whose opening Push had a Survey scout carry an enemy beacon's
/// sighting home, in round 2's Lull: a feed line and a record of the recap's
/// told later than what they tell was seen.
fn a_late_report() -> Surface {
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::{PRIORITY_NORMAL, UnitKind};
    let mut surface = support::edited(LATE_PUSH_MS, |world| {
        let core = |seat: u8| {
            let beacons = world.beacons();
            let row = beacons.seats().iter().position(|owner| *owner == seat);
            let row = row.expect("a core");
            let [x, y, _] = beacons.positions().get(row).expect("its place");
            (
                row,
                *beacons.ids().get(row).expect("its id"),
                [x.floor_voxels(), y.floor_voxels()],
            )
        };
        let ((row, home, [x, y]), (_, _, [enemy_x, enemy_y])) = (core(0), core(1));
        // Out along the longer axis towards the enemy's core.
        let towards = |by: i32| {
            if (enemy_x - x).abs() >= (enemy_y - y).abs() {
                [x + by * (enemy_x - x).signum(), y, 0]
            } else {
                [x, y + by * (enemy_y - y).signum(), 0]
            }
        };
        let (stake, scout) = (
            world.standing_point(towards(60)),
            world.standing_point(towards(57)),
        );
        world.switch_mandate_directly(row, MandateKind::Survey);
        world
            .place_beacon_directly(SeatId::new(1), stake, MandateKind::Build, PRIORITY_NORMAL)
            .expect("room for a Stake");
        world
            .field_unit(
                SeatId::new(0),
                pharmakos_sim::tables::BeaconId::new(home),
                UnitKind::Scout,
                scout,
            )
            .expect("room for a scout");
        let mut enc = pharmakos_sim::encoding::Enc::default();
        world.step(&mut enc).expect("a tick");
    });
    assert!(surface.begin_push().expect("the Push begins"));
    let _ = play_push(&mut surface);
    close_round(&mut surface);
    surface
}

/// A Push long enough for the scout of [`a_late_report`] to walk home.
const LATE_PUSH_MS: i32 = 60_000;

/// The config line of [`a_late_report`]'s match.
fn late_config() -> Config {
    Config {
        segment_lengths_ms: vec![LATE_PUSH_MS],
        round_limit: 3,
        ..config_of(support::MATCH)
    }
}

/// The text of a save of [`a_late_report`]'s match in the Lull it stands in.
fn late_text(surface: &Surface) -> String {
    late_save_text(surface.lull_save().expect("its Lull saves"))
}

/// The text of a save of [`a_late_report`]'s match.
fn late_save_text(state: SavedMatch) -> String {
    Save {
        stamp: Stamp::current(rules().rules_hash()),
        config: late_config(),
        doctrines: Vec::new(),
        state,
    }
    .render()
}

/// A save's text read as a resume reads it, and resumed.
fn resume_late(text: &str) -> Result<Surface, pharmakos_gateway::Error> {
    let save = Save::parse(text)?;
    save.check(&late_config(), rules().rules_hash())?;
    let host = Host::open_from(
        &rules_json(),
        SEED,
        2,
        &Settings {
            segment_lengths_ms: vec![LATE_PUSH_MS],
            round_limit: 3,
            first_round: None,
        },
        None,
    )?;
    Surface::new(
        support::MATCH,
        SEED,
        host.rules().clone(),
        FogPolicy::fogged(),
        &SEATS,
    )?
    .resume(host, &save.state, CONTINUATION)
}

/// What seat 0's feed says of the one enemy beacon it was told of, as its page
/// holds the line, and its recap's prose.
fn late_reads(surface: &mut Surface) -> (Json, String) {
    let token = seat_token(surface, 0);
    let page = result(
        &call(
            surface,
            &token,
            "get_segment_feed",
            r#"{"detail":"full","limit":256}"#,
        ),
        "get_segment_feed",
    );
    let Some(Json::Array(events)) = page.get("events") else {
        panic!("the feed's events");
    };
    let line = events
        .iter()
        .find(|event| text_of(event, "kind") == "enemy_beacon_found")
        .expect("the find's line")
        .clone();
    let recap = result(&call(surface, &token, "get_recap", "{}"), "get_recap");
    (line, text_of(&recap, "prose"))
}

/// M7's `sense2` (format version 16): a line told later than what it tells was
/// seen, and the recap's record of it, are saved and come back as they were:
/// the resumed Lull tells both as the live one does, and is saved again byte
/// for byte.
#[test]
fn a_version_16_save_keeps_when_a_late_report_was_seen() {
    let mut live = a_late_report();
    let text = late_text(&live);
    let mut root = pharmakos_proto::json::read(&text).expect("the save is JSON");
    let Json::Array(rows) = member_mut(
        member_mut(
            member_mut(member_mut(&mut root, "last_push"), "recap"),
            "facts",
        ),
        "reports",
    ) else {
        panic!("the record's late reports");
    };
    assert_eq!(rows.len(), 1, "one report was told late: {rows:?}");
    let told = late_reads(&mut live);
    assert!(told.0.get("seen_ms").is_some(), "{:?}", told.0);
    assert!(told.1.contains("Reported at "), "{}", told.1);
    let mut resumed = resume_late(&text).expect("a save of this build's resumes");
    assert_eq!(late_text(&resumed), text, "saved again byte for byte");
    assert_eq!(late_reads(&mut resumed), told);
}

/// A save written before the seen times were kept (format version 15) still
/// loads, is written back as it was read, and resumes into its Lull, each line
/// read as told when it was seen and the recap saying that the late reports
/// were not kept. A version-15 text that holds a seen time or the list, and a
/// text of this build's that leaves one out, are each refused.
#[test]
fn a_version_15_save_still_resumes_with_each_line_told_as_it_was_seen() {
    let mut live = a_late_report();
    let current = late_text(&live);
    let (_, live_recap) = late_reads(&mut live);
    let version = pharmakos_gateway::save::SEEN_ABSENT;
    let text = stamped(&without_seen(&current), version);
    assert!(
        text.contains("\"format_version\": 15")
            && !text.contains("\"seen_ms\"")
            && !text.contains("\"reports\""),
        "version 15's text"
    );
    let save = Save::parse(&text).expect("a version-15 save reads");
    assert_eq!(
        Save::parse(&save.render()).expect("written back, it reads"),
        save,
        "written back as it was read"
    );
    assert!(!save.render().contains("\"seen_ms\""));
    let mut resumed = resume_late(&text).expect("a version-15 save resumes");
    let (told, recap) = late_reads(&mut resumed);
    assert_eq!(told.get("seen_ms"), None, "{told:?}");
    assert!(
        live_recap.contains("Reported at ") && !recap.contains("Reported at "),
        "{recap}"
    );
    assert!(
        recap.contains("which kept no record of the reports that came late for this round."),
        "{recap}"
    );
    let again = late_text(&resumed);
    assert!(
        again.contains(&format!("\"format_version\": {SAVE_FORMAT_VERSION}"))
            && again.contains("\"seen_ms\": null")
            && again.contains("\"reports\": null"),
        "saved again at this build's version, still not kept"
    );
    for (damaged, why) in [
        (stamped(&current, version), "version 15 with both"),
        (
            stamped(&text, SAVE_FORMAT_VERSION),
            "this version with neither",
        ),
    ] {
        assert_eq!(
            Save::parse(&damaged).expect_err(why).code(),
            Code::InvalidArgument,
            "{why}"
        );
    }
}

/// A `sealed` save, made as the next Push begins, holds the record and no feed,
/// so its late reports are held to the segment the record says ran: it resumes
/// with them, a version-15 one without them, and a report the record's segment
/// or the match cannot hold is refused as a damaged file.
#[test]
fn a_sealed_save_keeps_the_late_reports_and_holds_them_to_the_match() {
    let mut live = a_late_report();
    let _ = live.take_persistence();
    assert!(live.begin_push().expect("the next Push begins"));
    let state = live
        .take_persistence()
        .save
        .expect("a Push's beginning is saved");
    assert_eq!(state.boundary, Boundary::Sealed);
    let text = late_save_text(state);
    let record = |surface: &Surface| {
        pharmakos_proto::json::write(
            &surface
                .last_push(Boundary::Sealed)
                .expect("the record")
                .render(),
        )
    };
    let kept = record(&live);
    assert!(kept.contains("\"told_ms\""), "one report: {kept}");
    let resumed = resume_late(&text).expect("a sealed save resumes");
    assert_eq!(resumed.time().phase, Phase::Push);
    assert_eq!(record(&resumed), kept, "with the record as it was");

    let old = stamped(&without_seen(&text), pharmakos_gateway::save::SEEN_ABSENT);
    let resumed = resume_late(&old).expect("a version-15 sealed save resumes");
    assert!(record(&resumed).contains("\"reports\": null"));

    // The Push ran its whole length, so the record's own count of ticks is the
    // only bound a telling has here.
    let ticks = i64::from(LATE_PUSH_MS.div_euclid(50));
    let edit = |path: &str, value: i64| -> String {
        let mut root = pharmakos_proto::json::read(&text).expect("the save is JSON");
        let recap = member_mut(member_mut(&mut root, "last_push"), "recap");
        let facts = member_mut(recap, "facts");
        let held = if path == "ticks" {
            facts
        } else {
            let Json::Array(rows) = member_mut(facts, "reports") else {
                panic!("the late reports");
            };
            rows.first_mut().expect("one report")
        };
        *member_mut(held, path) = Json::Number(value.to_string());
        pharmakos_proto::json::write(&root)
    };
    for (path, value, words) in [
        (
            "told_ms",
            i64::from(LATE_PUSH_MS) + 50,
            "late reports are not rows",
        ),
        (
            "seen_ms",
            i64::from(LATE_PUSH_MS),
            "is not a tick of the match before its telling",
        ),
        (
            "seen_ms",
            -1_000_000,
            "is not a tick of the match before its telling",
        ),
        ("ticks", 1, "late reports are not rows"),
        ("ticks", ticks + 1, "its round's length allows"),
        ("ticks", i64::from(u32::MAX), "its round's length allows"),
    ] {
        let refused = resume_late(&edit(path, value))
            .err()
            .unwrap_or_else(|| panic!("`{path}` at {value}"));
        assert_eq!(refused.code(), Code::InvalidArgument, "`{path}` at {value}");
        assert!(
            refused.message().contains(words),
            "`{path}` at {value}: {}",
            refused.message()
        );
    }
}

/// A seen time is outside input, held before anything reads it: one after its
/// telling, at it, past the save's tick, before the match began or off the
/// tick is refused as a damaged file, on the feed's line and in the recap's
/// record alike, never clamped; and so is one past an `i32`.
#[test]
fn a_seen_time_no_match_wrote_is_refused() {
    let live = a_late_report();
    let text = late_text(&live);
    let late_line = |root: &mut Json| -> usize {
        let lines = member_mut(member_mut(member_mut(root, "last_push"), "feed"), "lines");
        let Json::Array(lines) = lines else {
            panic!("the feed's lines");
        };
        lines
            .iter()
            .position(|line| line.get("seen_ms").is_some_and(|seen| *seen != Json::Null))
            .expect("the line told late")
    };
    let mut root = pharmakos_proto::json::read(&text).expect("the save is JSON");
    let at = late_line(&mut root);
    let edit = |on_the_feed: bool, seen: i64| -> String {
        let mut root = pharmakos_proto::json::read(&text).expect("the save is JSON");
        let last_push = member_mut(&mut root, "last_push");
        let (list, row) = if on_the_feed {
            (member_mut(member_mut(last_push, "feed"), "lines"), at)
        } else {
            let facts = member_mut(member_mut(last_push, "recap"), "facts");
            (member_mut(facts, "reports"), 0)
        };
        let Json::Array(rows) = list else {
            panic!("a list");
        };
        let row = rows.get_mut(row).expect("the report's row");
        *member_mut(row, "seen_ms") = Json::Number(seen.to_string());
        pharmakos_proto::json::write(&root)
    };
    let told = {
        let mut root = pharmakos_proto::json::read(&text).expect("the save is JSON");
        let facts = member_mut(
            member_mut(member_mut(&mut root, "last_push"), "recap"),
            "facts",
        );
        let Json::Array(rows) = member_mut(facts, "reports") else {
            panic!("the late reports");
        };
        match rows.first().and_then(|row| row.get("told_ms")) {
            Some(Json::Number(told)) => told.parse::<i64>().expect("a time"),
            other => panic!("a telling: {other:?}"),
        }
    };
    for on_the_feed in [true, false] {
        for (seen, why) in [
            (told + 50, "after its telling"),
            (told, "at its telling"),
            (i64::from(LATE_PUSH_MS) + 50, "past the save's tick"),
            (told - 75, "off the tick"),
            (-10_000, "before the match began"),
            (i64::from(i32::MIN), "the least an i32 holds"),
            (i64::from(i32::MAX) + 1, "past an i32"),
            (i64::MIN, "far past an i32"),
        ] {
            let refused = resume_late(&edit(on_the_feed, seen))
                .err()
                .unwrap_or_else(|| panic!("{why}, on the feed: {on_the_feed}"));
            assert_eq!(refused.code(), Code::InvalidArgument, "{why}");
        }
        let earlier = edit(on_the_feed, told - 50);
        resume_late(&earlier).expect("a tick before its telling is one a match writes");
    }
}
