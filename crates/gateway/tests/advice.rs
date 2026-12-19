// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The planning wire's seams (T18a, decisions-log item 111): the advisor, its
//! allow-list and its scratch view, the in-process rate, the seat's own safe
//! playbook, the wizard's suggestion, and the economy and beacon fields an
//! ordinary client plans with.
//!
//! The real operator is **T18**'s, in run 2. Everything here is driven by
//! **scripted** operators -- closures behind the two seams -- so what is under
//! test is the gateway's side of the door: what an advisor may call, what it
//! is told, what is filed, who is told it, and what it leaves untouched. The
//! seams are driven through [`InProcessSeats`], exactly as the host loop drives
//! them, against a surface the test holds, so the private store can be read
//! back without a socket.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

mod support;

use std::sync::{Arc, Mutex};

use pharmakos_gateway::advice::{
    Advice, Drafting, MAX_DRAFT_CARD_CHARS, MAX_DRAFT_LINE_CHARS, MAX_DRAFT_PARTS,
    MAX_DRAFT_POINTER_BYTES, SuggestedValue, Suggestion, UNDRAFTED_UNSHOWN,
};
use pharmakos_gateway::fog::{FogPolicy, Vision};
use pharmakos_gateway::host::safe_playbook;
use pharmakos_gateway::rpc::{self, Request};
use pharmakos_gateway::serve::{Advisor, BuiltInSeat, InProcessSeats, Operators};
use pharmakos_gateway::surface::Surface;
use pharmakos_gateway::token::{Subject, Token};
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::json::Json;
use pharmakos_sim::tables::SeatId;

use support::{MATCH, SEGMENT_MS, library_folder, request, result, text_of};

// ---------------------------------------------------------------------------
// Scripted operators
// ---------------------------------------------------------------------------

/// The closure every scripted seat is handed.
type Call<'a> = dyn FnMut(&Request) -> Json + 'a;

/// A scripted advisor: whatever the closure does.
struct ScriptedAdvisor<F>(F);

impl<F> Advisor for ScriptedAdvisor<F>
where
    F: FnMut(u8, &mut Call<'_>) -> Advice + Send,
{
    fn advise(&mut self, seat: u8, call: &mut dyn FnMut(&Request) -> Json) -> Advice {
        (self.0)(seat, call)
    }
}

/// A scripted built-in seat: whatever the closure does.
struct ScriptedSeat<F>(F);

impl<F> BuiltInSeat for ScriptedSeat<F>
where
    F: FnMut(u8, &mut Call<'_>) + Send,
{
    fn title(&self) -> pharmakos_gateway::strings::SeatTitle {
        pharmakos_gateway::strings::SeatTitle::Easy
    }

    fn plan(&mut self, seat: u8, call: &mut dyn FnMut(&Request) -> Json) {
        (self.0)(seat, call);
    }
}

/// A factory handing out the instances it was given, one per seat.
#[derive(Default)]
struct Given {
    played: Vec<(u8, Box<dyn BuiltInSeat>)>,
    advised: Vec<(u8, Box<dyn Advisor>)>,
}

impl Given {
    fn plays(mut self, seat: u8, operator: impl BuiltInSeat + 'static) -> Given {
        self.played.push((seat, Box::new(operator)));
        self
    }

    fn advises(mut self, seat: u8, advisor: impl Advisor + 'static) -> Given {
        self.advised.push((seat, Box::new(advisor)));
        self
    }
}

impl Operators for Given {
    fn built_in(&mut self, seat: u8) -> Option<Box<dyn BuiltInSeat>> {
        let index = self.played.iter().position(|(held, _)| *held == seat)?;
        Some(self.played.remove(index).1)
    }

    fn advisor(&mut self, seat: u8) -> Option<Box<dyn Advisor>> {
        let index = self.advised.iter().position(|(held, _)| *held == seat)?;
        Some(self.advised.remove(index).1)
    }
}

/// A two-seat match on the golden seed, in its opening Lull, reading the
/// committed library, under a fog policy.
fn match_with(policy: FogPolicy) -> Surface {
    support::hosted_with(MATCH, policy, 2, SEGMENT_MS, 3, Some(library_folder()))
}

/// The same, fogged.
fn hosted() -> Surface {
    match_with(FogPolicy::fogged())
}

/// Mint and register the in-process seats a factory answers, with seat 0 as
/// the human's, and run them for the Lull the match is in.
fn run_seats(surface: &mut Surface, factory: Given) -> InProcessSeats {
    let mut factory = factory;
    let mut seats = InProcessSeats::open(
        surface,
        &[SeatId::new(0), SeatId::new(1)],
        Some(0),
        &mut factory,
    )
    .expect("in-process seats");
    seats.plan(surface);
    seats
}

/// One request, as a scripted operator builds it.
fn ask(method: &str, params: &str) -> Request {
    request(method, params)
}

/// A JSON string literal, for building params.
fn quote(text: &str) -> String {
    pharmakos_proto::json::write(&Json::String(text.to_owned()))
        .trim_end()
        .to_owned()
}

/// The closed-set code of a refusal, or `ok`.
fn outcome(response: &Json) -> String {
    if response.get("result").is_some() {
        return String::from("ok");
    }
    support::code(response)
}

/// An answer with everything the host's clock moves taken out -- the
/// `_status` footer, which an operator must never read (T18's rule) -- and
/// the notebook, which the operator ignores (spec section 14), rendered as
/// text.
fn without_clock_or_notes(response: &Json) -> String {
    fn strip(value: &Json) -> Json {
        match value {
            Json::Object(entries) => Json::Object(
                entries
                    .iter()
                    .filter(|(key, _)| key != "_status" && key != "notes")
                    .map(|(key, item)| (key.clone(), strip(item)))
                    .collect(),
            ),
            Json::Array(items) => Json::Array(items.iter().map(strip).collect()),
            other => other.clone(),
        }
    }
    pharmakos_proto::json::write(&strip(response))
}

/// The Hold & Build pointers since the templates were rewritten with
/// descriptions (decisions-log item 127 (12); S1's plan, task `oper`): the
/// vent the new beacon covers, which a suggestion fills with a vent's name,
/// and the hold, in the template's declaration order.
const HOLD_AND_BUILD_VENT: &str = "/declarative/route/0/place_beacon/at/covering";
const HOLD_AND_BUILD_HOLD: &str = "/declarative/route/1/hold/ms";

/// The Hold & Build suggestion every reading advisor below makes: the vent
/// whose anchor column is `anchor`'s x and y, by name.
fn hold_and_build(anchor: [i32; 3], why: &str) -> Suggestion {
    Suggestion {
        template_id: String::from("hold_and_build"),
        parameters: vec![SuggestedValue {
            pointer: String::from(HOLD_AND_BUILD_VENT),
            value: format!(r#"{{"feature_id":"vent_{}_{}"}}"#, anchor[0], anchor[1]),
        }],
        why: why.to_owned(),
        why_card: String::new(),
    }
}

/// An advisor that reads everything an advisor may read, writes down every
/// answer (clock and notebook stripped), and advises from what it read.
///
/// Its suggestion is built from its own seat's first beacon, so the advice is
/// a function of the answers and nothing else -- which is what the two
/// "function of its own calls" tests compare.
fn reading_advisor(transcript: Arc<Mutex<Vec<String>>>) -> impl Advisor {
    ScriptedAdvisor(move |seat: u8, call: &mut Call<'_>| {
        let note = |label: &str, response: &Json| {
            if let Ok(mut held) = transcript.lock() {
                held.push(format!("{label}\n{}", without_clock_or_notes(response)));
            }
        };
        for (method, params) in [
            ("get_status", String::from("{}")),
            ("get_briefing", String::from("{}")),
            ("list_beacons", String::from("{}")),
            ("get_map_summary", String::from("{}")),
            ("get_economy_forecast", String::from("{}")),
            ("list_templates", String::from("{}")),
            (
                "instantiate_template",
                String::from(r#"{"template_id":"hold_and_build"}"#),
            ),
            (
                "verify_plan",
                format!(
                    r#"{{"playbook_jsonc":{}}}"#,
                    quote(safe_playbook().expect("the fallback").as_str())
                ),
            ),
            (
                "render_plan",
                format!(
                    r#"{{"playbook_jsonc":{}}}"#,
                    quote(safe_playbook().expect("the fallback").as_str())
                ),
            ),
            ("get_safe_plan", String::from("{}")),
            ("get_view", String::from("{}")),
            // Off the allow-list: refused, and the refusal is part of what it
            // was told.
            ("list_drafts", String::from("{}")),
            ("get_steward_draft", String::from("{}")),
        ] {
            let response = call(&ask(method, &params));
            note(method, &response);
        }
        let beacons = call(&ask("list_beacons", "{}"));
        let first = beacons
            .get("result")
            .and_then(|answer| match answer.get("beacons") {
                Some(Json::Array(rows)) => rows.first().cloned(),
                _ => None,
            })
            .and_then(|row| row.get("at").cloned())
            .map_or([0, 0, 0], |at| {
                let axis = |name: &str| match at.get(name) {
                    Some(Json::Number(lexeme)) => lexeme.parse::<i32>().unwrap_or(0),
                    _ => 0,
                };
                [axis("x"), axis("y"), axis("z")]
            });
        Advice {
            safe_playbook_jsonc: safe_playbook().expect("the fallback"),
            suggestions: vec![hold_and_build(
                first,
                &format!("Seat {seat}'s first beacon is where the Generator goes."),
            )],
            start_here: None,
            drafting: pharmakos_gateway::advice::Drafting::Nothing,
        }
    })
}

/// An advisor that advises a fixed thing and calls nothing.
fn fixed_advisor(advice: Advice) -> impl Advisor {
    ScriptedAdvisor(move |_seat: u8, _call: &mut Call<'_>| advice.clone())
}

/// The safe playbook with its flee rule's wait changed, so two seats' safe
/// playbooks can be told apart by one number.
fn safe_with_wait(ms: u32) -> String {
    safe_playbook()
        .expect("the fallback")
        .as_str()
        .replace("\"ms\": 8000", &format!("\"ms\": {ms}"))
}

/// What a seat's private store holds of its advice.
fn advice_of(surface: &Surface, seat: u8) -> Option<pharmakos_gateway::surface::Advised> {
    surface
        .seat_state(Subject::Seat(SeatId::new(seat)), SeatId::new(seat))
        .expect("its own")
        .advice()
        .cloned()
}

// ---------------------------------------------------------------------------
// The wizard's suggestion
// ---------------------------------------------------------------------------

/// The card a suggestion came from is sent as the advisor filed it, beside
/// its why, to the seat it was filed for (S4's plan, section 8.4).
#[test]
fn a_suggestions_card_is_sent_as_filed() {
    let mut surface = hosted();
    let human = support::seat_token(&mut surface, 0);
    let mut suggestion = hold_and_build([150, 13, 118], "Because.");
    suggestion.why_card = String::from("2.5, \"cover vents\"");
    let _seats = run_seats(
        &mut surface,
        Given::default().advises(
            0,
            fixed_advisor(Advice {
                safe_playbook_jsonc: safe_playbook().expect("the fallback"),
                suggestions: vec![suggestion],
                start_here: None,
                drafting: pharmakos_gateway::advice::Drafting::Nothing,
            }),
        ),
    );
    let answer = result(
        &support::call(
            &mut surface,
            &human,
            "instantiate_template",
            r#"{"template_id":"hold_and_build","suggested":true}"#,
        ),
        "instantiate_template",
    );
    assert_eq!(text_of(&answer, "why"), "Because.");
    assert_eq!(text_of(&answer, "why_card"), "2.5, \"cover vents\"");
}

/// Decision C2: `instantiate_template{suggested}` lists every declared
/// parameter, in the template's order, with the value applied and where it
/// came from, and carries the operator's "why".
///
/// This test also writes the `instantiate_suggested` golden: the wire answer
/// T19's wizard reads, which its run-2 pull request copies byte for byte into
/// `godot/fixtures/`.
#[test]
fn a_suggested_instantiation_reports_every_declared_parameter_in_order() {
    // The footer of the golden this writes reports the whole first Lull,
    // `first_lull_ms` (600 000 ms), as the hosted match opens it.
    // `godot/fixtures/instantiate_suggested.json` is a byte-for-byte copy of
    // it, re-copied in the same commit that dropped the 300 000 ms pin the
    // `econ` lane kept (decisions-log item 135 (2) (h)).
    let mut surface = hosted();
    let human = support::seat_token(&mut surface, 0);
    let _seats = run_seats(
        &mut surface,
        Given::default().advises(
            0,
            fixed_advisor(Advice {
                safe_playbook_jsonc: safe_playbook().expect("the fallback"),
                suggestions: vec![hold_and_build(
                    [150, 13, 118],
                    "A Build beacon at the edge of your core's sphere holds the heat vent nearest \
                     your core in its own.",
                )],
                start_here: None,
                drafting: pharmakos_gateway::advice::Drafting::Nothing,
            }),
        ),
    );

    let response = support::call(
        &mut surface,
        &human,
        "instantiate_template",
        r#"{"template_id":"hold_and_build","suggested":true}"#,
    );
    let answer = result(&response, "instantiate_template{suggested}");
    let filled = support::array_of(&answer, "parameters");
    let seen: Vec<(String, String, bool)> = filled
        .iter()
        .map(|parameter| {
            (
                text_of(parameter, "pointer"),
                text_of(parameter, "value"),
                parameter.get("suggested") == Some(&Json::Bool(true)),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (
                String::from(HOLD_AND_BUILD_VENT),
                String::from(r#"{"feature_id":"vent_150_13"}"#),
                true,
            ),
            (
                String::from(HOLD_AND_BUILD_HOLD),
                String::from("30000"),
                false,
            ),
        ],
        "every declared parameter, in the template's order: the suggestion where there is one, \
         the template's own value where there is not"
    );
    assert!(
        filled
            .iter()
            .all(|parameter| !text_of(parameter, "label").is_empty()),
        "each carries the template's label"
    );
    assert_eq!(
        text_of(&answer, "why"),
        "A Build beacon at the edge of your core's sphere holds the heat vent nearest your core \
         in its own."
    );
    assert_eq!(text_of(&answer, "why_card"), "", "no card gave this one");
    let playbook = text_of(&answer, "playbook_jsonc");
    assert!(
        playbook.contains(r#""feature_id":"vent_150_13""#),
        "{playbook}"
    );
    assert!(
        !playbook.contains("\"parameters\""),
        "a playbook carries no declaration"
    );

    // Asked without `suggested`, the same call is the template's own values
    // and no why.
    let plain = result(
        &support::call(
            &mut surface,
            &human,
            "instantiate_template",
            r#"{"template_id":"hold_and_build"}"#,
        ),
        "instantiate_template",
    );
    assert_eq!(text_of(&plain, "why"), "");
    assert_eq!(text_of(&plain, "why_card"), "");
    assert!(
        support::array_of(&plain, "parameters")
            .iter()
            .all(|parameter| parameter.get("suggested") == Some(&Json::Bool(false)))
    );

    write_golden(&rpc::render(&response));
}

/// The golden the wizard's fixture is copied from.
fn write_golden(rendered: &str) {
    let case = "instantiate_suggested";
    let file = "response.json";
    assert!(!rendered.contains('\r') && rendered.ends_with('\n'));
    let fresh = support::target_dir()
        .join("golden")
        .join("gateway")
        .join(case);
    std::fs::create_dir_all(&fresh).expect("the fresh output's folder");
    std::fs::write(fresh.join(format!("actual.{file}")), rendered).expect("the fresh output");
    let committed = support::workspace_root()
        .join("tests")
        .join("golden")
        .join("gateway")
        .join(case)
        .join(format!("expected.{file}"));
    let Ok(expected) = std::fs::read_to_string(&committed) else {
        panic!(
            "no committed golden at {}. Run `cargo xtask golden --bless` once the fresh output \
             is right.",
            committed.display()
        );
    };
    assert_eq!(
        expected,
        rendered,
        "the golden at {} moved; T19's wizard fixture is a byte-for-byte copy of it, so the pull \
         request has to say which behaviour changed.",
        committed.display()
    );
}

/// An explicit value beats a suggestion, always.
#[test]
fn an_explicit_parameter_beats_a_suggestion() {
    let mut surface = hosted();
    let human = support::seat_token(&mut surface, 0);
    let _seats = run_seats(
        &mut surface,
        Given::default().advises(
            0,
            fixed_advisor(Advice {
                safe_playbook_jsonc: safe_playbook().expect("the fallback"),
                suggestions: vec![hold_and_build([150, 13, 118], "Because.")],
                start_here: None,
                drafting: pharmakos_gateway::advice::Drafting::Nothing,
            }),
        ),
    );
    let answer = result(
        &support::call(
            &mut surface,
            &human,
            "instantiate_template",
            r#"{"template_id":"hold_and_build","suggested":true,"parameters":[
                 {"name":"/declarative/route/0/place_beacon/at/covering",
                  "value":"{\"feature_id\":\"vent_7_8\"}"}]}"#,
        ),
        "instantiate_template",
    );
    let vent = support::array_of(&answer, "parameters")
        .into_iter()
        .find(|parameter| text_of(parameter, "pointer") == HOLD_AND_BUILD_VENT)
        .expect("the vent's declaration");
    assert_eq!(text_of(&vent, "value"), r#"{"feature_id":"vent_7_8"}"#);
    assert_eq!(vent.get("suggested"), Some(&Json::Bool(false)));
    let playbook = text_of(&answer, "playbook_jsonc");
    assert!(
        !playbook.contains("vent_150_13"),
        "the suggested vent lost: {playbook}"
    );
    assert_eq!(
        text_of(&answer, "why"),
        "Because.",
        "the why is the suggestion's, still shown beside the player's own value"
    );
}

// ---------------------------------------------------------------------------
// Secrecy of the advice
// ---------------------------------------------------------------------------

/// Seat 1 asks for its safe playbook and its suggestion and is told its own,
/// never seat 0's -- and the other way round -- under both fog policies; a
/// subject that is not a seat, a nofog spectator included, is told neither.
#[test]
fn advice_for_one_seat_never_reaches_another() {
    let advice_for = |seat: u8| Advice {
        safe_playbook_jsonc: safe_with_wait(9_000_u32.saturating_add(u32::from(seat))),
        suggestions: vec![hold_and_build(
            [100_i32.saturating_add(i32::from(seat)), 12, 100],
            &format!("For seat {seat} alone."),
        )],
        start_here: None,
        drafting: pharmakos_gateway::advice::Drafting::Nothing,
    };
    for policy in [FogPolicy::fogged(), FogPolicy::casual()] {
        let mut surface = match_with(policy.clone());
        let _seats = run_seats(
            &mut surface,
            Given::default()
                .advises(0, fixed_advisor(advice_for(0)))
                .advises(1, fixed_advisor(advice_for(1))),
        );

        for seat in [0_u8, 1] {
            let token = support::seat_token(&mut surface, seat);
            let other = 1_u8.saturating_sub(seat);
            let safe = text_of(
                &result(
                    &support::call(&mut surface, &token, "get_safe_plan", "{}"),
                    "get_safe_plan",
                ),
                "playbook_jsonc",
            );
            assert_eq!(
                safe,
                advice_for(seat).safe_playbook_jsonc,
                "{policy:?}: seat {seat} is shown its own"
            );
            assert_ne!(safe, advice_for(other).safe_playbook_jsonc);

            let made = result(
                &support::call(
                    &mut surface,
                    &token,
                    "instantiate_template",
                    r#"{"template_id":"hold_and_build","suggested":true}"#,
                ),
                "instantiate_template",
            );
            assert_eq!(text_of(&made, "why"), format!("For seat {seat} alone."));
            let value = text_of(
                &support::array_of(&made, "parameters")
                    .into_iter()
                    .find(|parameter| text_of(parameter, "pointer") == HOLD_AND_BUILD_VENT)
                    .expect("the vent's parameter"),
                "value",
            );
            assert_eq!(
                value,
                format!(
                    r#"{{"feature_id":"vent_{}_12"}}"#,
                    100_u8.saturating_add(seat)
                ),
                "{policy:?}: seat {seat}'s own suggestion"
            );
        }

        // And nobody who is not a seat has a safe playbook or a suggestion:
        // the lobby's token does not even hold `plan`, and a spectator that
        // sees through the fog holds neither `plan` nor a seat.
        let lobby = support::admin_token(&mut surface);
        assert_eq!(
            outcome(&support::call(&mut surface, &lobby, "get_safe_plan", "{}")),
            "FORBIDDEN_SCOPE"
        );
        let spectator = support::spectator_token(&mut surface, true);
        assert_eq!(
            outcome(&support::call(
                &mut surface,
                &spectator,
                "get_safe_plan",
                "{}"
            )),
            "FORBIDDEN_SCOPE",
            "{policy:?}: a nofog spectator has no safe playbook"
        );
        assert_eq!(
            outcome(&support::call(
                &mut surface,
                &spectator,
                "instantiate_template",
                r#"{"template_id":"hold_and_build","suggested":true}"#,
            )),
            "FORBIDDEN_SCOPE",
            "{policy:?}: nor a suggestion"
        );
    }
}

/// The operator ignores the notebook (spec section 14) and never reads the
/// drafts (the allow-list): whatever the seat's own notebook and drafts hold,
/// the advice and everything the advisor was told are byte for byte the same.
#[test]
fn a_seats_advice_is_the_same_whatever_its_own_notebook_and_drafts_hold() {
    let run = |write: bool| -> (Vec<String>, Option<pharmakos_gateway::surface::Advised>) {
        let mut surface = hosted();
        let human = support::seat_token(&mut surface, 0);
        if write {
            let _ = result(
                &support::call(
                    &mut surface,
                    &human,
                    "save_notes",
                    r#"{"notes":"the east is a trap; do not expand"}"#,
                ),
                "save_notes",
            );
            let _ = result(
                &support::call(
                    &mut surface,
                    &human,
                    "save_draft",
                    &format!(
                        r#"{{"label":"secret plan","playbook_jsonc":{}}}"#,
                        quote(&safe_with_wait(12_000))
                    ),
                ),
                "save_draft",
            );
        }
        let transcript = Arc::new(Mutex::new(Vec::new()));
        let _seats = run_seats(
            &mut surface,
            Given::default().advises(0, reading_advisor(Arc::clone(&transcript))),
        );
        let told = transcript.lock().expect("the transcript").clone();
        (told, advice_of(&surface, 0))
    };
    let (quiet, quiet_advice) = run(false);
    let (noisy, noisy_advice) = run(true);
    assert!(quiet_advice.is_some(), "the advice was filed");
    assert_eq!(quiet.len(), 13, "every call the advisor made was answered");
    // Answered, not rate-limited: the advisor's fourteen calls land on one
    // Lull tick, past a socket's CALLS_PER_TICK, so this holds only because
    // its token counts against IN_PROCESS_LIMITS.
    // Thirteen written down, and the `list_beacons` it advises from.
    let calls = u32::try_from(quiet.len().saturating_add(1)).expect("fits");
    assert!(
        calls > pharmakos_gateway::limit::CALLS_PER_TICK,
        "the round is longer than a socket's per-tick cap, so this pins the in-process rate"
    );
    for line in &quiet {
        if line.starts_with("list_drafts") || line.starts_with("get_steward_draft") {
            continue;
        }
        assert!(
            line.contains("\"result\"") && !line.contains("RATE_LIMITED"),
            "an allowed call is answered under the in-process rate: {line}"
        );
    }
    assert!(
        quiet
            .iter()
            .any(|line| line.starts_with("list_drafts") && line.contains("FORBIDDEN_SCOPE")),
        "the drafts were refused to it: {quiet:?}"
    );
    assert!(
        quiet
            .iter()
            .any(|line| line.starts_with("get_steward_draft") && line.contains("FORBIDDEN_SCOPE")),
        "and the seat's Steward's draft: {quiet:?}"
    );
    assert_eq!(quiet, noisy, "what the advisor was told");
    assert_eq!(quiet_advice, noisy_advice, "what it advised");
}

/// The advice for seat 0 is a function of seat 0's own calls: byte for byte
/// the same whether or not seat 1 wrote drafts and a notebook first.
#[test]
fn the_advice_for_a_seat_is_a_function_of_that_seats_own_calls() {
    let run = |other_writes: bool| -> (Vec<String>, Option<pharmakos_gateway::surface::Advised>) {
        let mut surface = hosted();
        if other_writes {
            let other = support::seat_token(&mut surface, 1);
            for (method, params) in [
                ("save_notes", String::from(r#"{"notes":"seat 1's own"}"#)),
                (
                    "save_draft",
                    format!(
                        r#"{{"label":"seat 1's draft","playbook_jsonc":{}}}"#,
                        quote(&safe_with_wait(15_000))
                    ),
                ),
            ] {
                let _ = result(
                    &support::call(&mut surface, &other, method, &params),
                    method,
                );
            }
        }
        let transcript = Arc::new(Mutex::new(Vec::new()));
        let _seats = run_seats(
            &mut surface,
            Given::default().advises(0, reading_advisor(Arc::clone(&transcript))),
        );
        let told = transcript.lock().expect("the transcript").clone();
        (told, advice_of(&surface, 0))
    };
    let (alone, alone_advice) = run(false);
    let (beside, beside_advice) = run(true);
    assert!(alone_advice.is_some());
    assert_eq!(alone, beside, "what seat 0's advisor was told");
    assert_eq!(alone_advice, beside_advice, "what it advised seat 0");
}

// ---------------------------------------------------------------------------
// The built-in seat beside the advisor
// ---------------------------------------------------------------------------

/// A built-in seat's seal is the same whether or not the human's seat has an
/// advisor running beside it.
#[test]
fn a_built_in_seats_sealed_plan_is_the_same_with_and_without_an_advisor_running() {
    let player = || {
        ScriptedSeat(|_seat: u8, call: &mut Call<'_>| {
            let made = call(&ask(
                "instantiate_template",
                r#"{"template_id":"expand_and_mine"}"#,
            ));
            let playbook = made
                .get("result")
                .map(|answer| text_of(answer, "playbook_jsonc"))
                .expect("instantiated");
            let submitted = call(&ask(
                "submit_plan",
                &format!(r#"{{"playbook_jsonc":{}}}"#, quote(&playbook)),
            ));
            assert_eq!(
                submitted
                    .get("result")
                    .and_then(|answer| answer.get("accepted")),
                Some(&Json::Bool(true)),
                "{submitted:?}"
            );
            let _ = call(&ask("set_ready", r#"{"ready":true}"#));
        })
    };
    let run = |advise: bool| {
        let mut surface = hosted();
        let mut factory = Given::default().plays(1, player());
        if advise {
            factory = factory.advises(0, reading_advisor(Arc::new(Mutex::new(Vec::new()))));
        }
        let seats = run_seats(&mut surface, factory);
        assert_eq!(seats.played_seats(), [1]);
        assert_eq!(seats.advised_seats().len(), usize::from(advise));
        let sealed = surface
            .sealed_plan(Subject::Seat(SeatId::new(1)), SeatId::new(1))
            .expect("seat 1 sealed")
            .clone();
        assert!(surface.begin_push().expect("the Push opens"));
        let in_world = surface
            .host()
            .expect("hosted")
            .world()
            .interpreter()
            .plan(1)
            .cloned();
        (sealed, in_world)
    };
    let (alone, alone_world) = run(false);
    let (beside, beside_world) = run(true);
    assert!(!alone.filed_by_the_gateway(), "seat 1 sealed its own");
    assert_eq!(alone, beside, "the seal, report hash included");
    assert_eq!(alone_world, beside_world, "and what the match plays");
}

// ---------------------------------------------------------------------------
// The allow-list
// ---------------------------------------------------------------------------

/// The methods off an advisor's allow-list, with a request each.
/// `get_draft` joined the list with T17 (decisions-log item 112 (5)): the
/// advisor never reads a seat's drafts, one at a time any more than all at
/// once. S3's `fixq`: the editor's planning edits are not on the advisor's
/// allow-list either; the operator calls none of them (nor item 251's and
/// item 256's compositions but `compose_build_target`, which M4's `draft1`
/// put on the list: the advisor's draft raises the Sentry as a built-in
/// seat does, and asks it for the Sentry's target). S4's `draft0`: nor the seat's own Steward's
/// draft, which the advisor files and never reads back. M4's `stew0`: nor the
/// seat's own Steward, which the advisor never reads, changes or saves.
const REFUSED: [(&str, &str); 16] = [
    ("save_notes", r#"{"notes":"written by the operator"}"#),
    ("save_draft", r#"{"label":"x","playbook_jsonc":"{}"}"#),
    ("list_drafts", "{}"),
    ("get_draft", r#"{"draft_id":"carried"}"#),
    ("submit_plan", r#"{"playbook_jsonc":"{}"}"#),
    ("set_ready", r#"{"ready":true}"#),
    (
        "set_value_text",
        r#"{"playbook_jsonc":"{}","pointer":"/x","typed":"3"}"#,
    ),
    ("new_rule", r#"{"playbook_jsonc":"{}"}"#),
    (
        "compose_wall_box",
        r#"{"beacon_id":"b_00","blueprint_id":"wall","corner_a":{"x":1,"y":1,"z":1},"corner_b":{"x":2,"y":1,"z":1}}"#,
    ),
    ("compose_recycle_structure", r#"{"at":{"x":1,"y":1,"z":1}}"#),
    ("compose_turn_sentry", r#"{"at":{"x":1,"y":1,"z":1}}"#),
    (
        "compose_tamper",
        r#"{"at":{"x":1,"y":1,"z":1},"act":"strip_stake"}"#,
    ),
    ("get_steward_draft", "{}"),
    ("get_steward", "{}"),
    (
        "patch_doctrine",
        r#"{"json_patch":"[]","fingerprint":"0000000000000000"}"#,
    ),
    (
        "save_doctrine",
        r#"{"doctrine_id":"theirs","title":"Theirs"}"#,
    ),
];

/// The five methods the design names -- every write and the drafts -- are
/// answered `FORBIDDEN_SCOPE` to an advisor and audited, and nothing of the
/// seat's changes; a read on the list is answered.
#[test]
fn an_advisor_is_refused_every_method_off_its_allow_list() {
    let mut surface = hosted();
    let before = surface
        .seat_state(Subject::Seat(SeatId::new(0)), SeatId::new(0))
        .expect("its own")
        .clone();
    let answers = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&answers);
    let _seats = run_seats(
        &mut surface,
        Given::default().advises(
            0,
            ScriptedAdvisor(move |_seat: u8, call: &mut Call<'_>| {
                for (method, params) in REFUSED {
                    let response = call(&ask(method, params));
                    if let Ok(mut held) = kept.lock() {
                        held.push((method.to_owned(), outcome(&response)));
                    }
                }
                for method in [
                    "get_status",
                    "get_segment_feed",
                    "end_lull",
                    "query_area",
                    "get_vocabulary",
                ] {
                    let response = call(&ask(method, "{}"));
                    if let Ok(mut held) = kept.lock() {
                        held.push((method.to_owned(), outcome(&response)));
                    }
                }
                // On the list from M4's `draft1`: asked for a Sentry's
                // target, it writes nothing, so it is answered on its
                // merits; here a beacon the seat does not own.
                let response = call(&ask(
                    "compose_build_target",
                    r#"{"beacon_id":"b_99","blueprint_id":"sentry","at":{"x":1,"y":1,"z":1}}"#,
                ));
                if let Ok(mut held) = kept.lock() {
                    held.push((String::from("compose_build_target"), outcome(&response)));
                }
                Advice {
                    safe_playbook_jsonc: safe_playbook().expect("the fallback"),
                    suggestions: Vec::new(),
                    start_here: None,
                    drafting: pharmakos_gateway::advice::Drafting::Nothing,
                }
            }),
        ),
    );

    let mut answers = answers.lock().expect("the answers").clone();
    let composed = answers.pop().expect("the composition's answer");
    assert_eq!(composed.0, "compose_build_target");
    assert_eq!(
        composed.1, "NOT_FOUND",
        "the advisor's draft may ask for a Sentry's target, answered on its merits"
    );
    let expected: Vec<(String, String)> = REFUSED
        .iter()
        .map(|(method, _)| ((*method).to_owned(), String::from("FORBIDDEN_SCOPE")))
        .chain([
            (String::from("get_status"), String::from("ok")),
            // On the list although C5 did not name it: the feed keeps no
            // per-viewer state, so reading it disturbs nobody's.
            (String::from("get_segment_feed"), String::from("ok")),
            (String::from("end_lull"), String::from("FORBIDDEN_SCOPE")),
            (String::from("query_area"), String::from("FORBIDDEN_SCOPE")),
            // On the list from S3's `gwr`, which serves it: a docs read about
            // the seat alone, which disturbs nobody's state.
            (String::from("get_vocabulary"), String::from("ok")),
        ])
        .collect();
    assert_eq!(answers, expected);

    // Audited: one refusal per forbidden call, against seat 0 and the call's
    // own method, before any handler ran.
    let refusals: Vec<String> = surface
        .audit()
        .entries()
        .iter()
        .filter(|entry| entry.subject == Some(Subject::Seat(SeatId::new(0))))
        .filter(|entry| entry.outcome.render() == "FORBIDDEN_SCOPE")
        .map(|entry| entry.action.clone())
        .collect();
    let mut wanted: Vec<String> = REFUSED
        .iter()
        .map(|(method, _)| format!("call {method}"))
        .collect();
    wanted.push(String::from("call end_lull"));
    wanted.push(String::from("call query_area"));
    assert_eq!(refusals, wanted);

    // And the seat's store is exactly as it was, but for the advice itself.
    let after = surface
        .seat_state(Subject::Seat(SeatId::new(0)), SeatId::new(0))
        .expect("its own");
    assert!(after.advice().is_some());
    assert!(before.advice().is_none());
    // Every other part of the store, by its getter.
    assert_eq!(after.seat(), before.seat());
    assert_eq!(after.notebook(), before.notebook());
    assert_eq!(after.drafts(), before.drafts());
    assert_eq!(after.ready(), before.ready());
    assert_eq!(after.sealed(), before.sealed());
    assert_eq!(after.continuity(), before.continuity());
    assert_eq!(after.memos(), before.memos());
}

// ---------------------------------------------------------------------------
// The view feed (H15)
// ---------------------------------------------------------------------------

/// An advisor's `get_view` leaves the human's view feed as it found it: the
/// human's keyframe, its next delta after a Push and the handles it is given
/// are byte for byte the same with and without an advisor having looked first.
#[test]
fn the_advisor_leaves_the_humans_view_feed_as_it_found_it() {
    let run = |advise: bool| -> Vec<String> {
        let mut surface = support::hosted_with(MATCH, FogPolicy::fogged(), 2, 2_000, 3, None);
        let human = support::seat_token(&mut surface, 0);
        let pages_seen = Arc::new(Mutex::new(0_usize));
        if advise {
            let counted = Arc::clone(&pages_seen);
            let _seats = run_seats(
                &mut surface,
                Given::default().advises(
                    0,
                    ScriptedAdvisor(move |_seat: u8, call: &mut Call<'_>| {
                        // A whole keyframe, page by page, and a delta.
                        let mut cursor = String::new();
                        for _ in 0..64 {
                            let page = call(&ask(
                                "get_view",
                                &format!(r#"{{"cursor":{}}}"#, quote(&cursor)),
                            ));
                            let answer = page.get("result").cloned().expect("a view");
                            if let Ok(mut held) = counted.lock() {
                                *held = held.saturating_add(1);
                            }
                            cursor = text_of(&answer, "next_cursor");
                            if answer.get("complete") == Some(&Json::Bool(true)) {
                                break;
                            }
                        }
                        let _ = call(&ask(
                            "get_view",
                            &format!(r#"{{"cursor":{}}}"#, quote(&cursor)),
                        ));
                        Advice {
                            safe_playbook_jsonc: safe_playbook().expect("the fallback"),
                            suggestions: Vec::new(),
                            start_here: None,
                            drafting: pharmakos_gateway::advice::Drafting::Nothing,
                        }
                    }),
                ),
            );
            assert!(
                *pages_seen.lock().expect("the count") > 0,
                "the advisor read the view"
            );
        }
        let mut seen: Vec<String> = Vec::new();
        let keyframe = support::view_pages(&mut surface, &human, "");
        let mut cursor = String::new();
        for page in &keyframe {
            seen.push(pharmakos_proto::json::write(page));
            cursor = text_of(page, "next_cursor");
        }
        assert!(surface.begin_push().expect("the Push opens"));
        let _ = support::step(&mut surface, 20);
        for page in support::view_pages(&mut surface, &human, &cursor) {
            seen.push(pharmakos_proto::json::write(&page));
        }
        seen
    };
    let alone = run(false);
    let after_advice = run(true);
    assert!(alone.len() >= 2, "a keyframe and a delta");
    assert_eq!(
        alone, after_advice,
        "the human's keyframe, delta and handles"
    );
}

// ---------------------------------------------------------------------------
// The seat's own safe playbook
// ---------------------------------------------------------------------------

/// An advised safe playbook is verified FULL and compiled when it is filed.
/// One that does not qualify, or qualifies and will not compile, is replaced
/// by the gateway's fallback, and the audit log says so; one that does is what
/// `get_safe_plan` shows and what `begin_push` files.
#[test]
fn an_advised_safe_playbook_that_does_not_qualify_is_replaced_by_the_fallback_and_audited() {
    // A negative hold: the verifier's E0109.
    let refused = safe_playbook()
        .expect("the fallback")
        .as_str()
        .replace("\"ms\": 8000", "\"ms\": -1");
    // More handlers than the interpreter's ceiling. Until S2's `vfy2` the
    // verifier qualified it and the compile refused it (`INVALID_ARGUMENT`);
    // the verifier now reads the sim's own ceiling (E0113), so it is refused
    // at the first door like the negative hold. No construct is left that
    // qualifies and does not compile, so the compile door has no case of its
    // own here until one appears. (A queued capability structure was this case
    // until S2's `vfy1` gave it a verifier code, E0009.)
    let mut extra = String::new();
    for index in 0..64 {
        extra.push_str("{\"id\": \"x");
        extra.push_str(&index.to_string());
        extra.push_str(
            "\", \"when\": {\"cmdr_hp_pct\": {\"cmp\": \"LE\", \"pct\": 40}}, \"body\": [], \
             \"resume\": \"CONTINUE\", \"cooldown_ms\": 30000, \"max_fires\": 1},\n",
        );
    }
    let uncompilable = safe_playbook().expect("the fallback").as_str().replace(
        "    \"handlers\": [\n",
        &format!("    \"handlers\": [\n{extra}"),
    );
    assert_ne!(
        uncompilable,
        safe_playbook().expect("the fallback").as_str(),
        "the replacement found its step"
    );
    let good = safe_with_wait(11_000);

    for (advised, code, own) in [
        (refused, Some("NO_QUALIFYING_PLAN"), false),
        (uncompilable, Some("NO_QUALIFYING_PLAN"), false),
        (good.clone(), None, true),
    ] {
        let mut surface = hosted();
        let human = support::seat_token(&mut surface, 0);
        let _seats = run_seats(
            &mut surface,
            Given::default().advises(
                0,
                fixed_advisor(Advice {
                    safe_playbook_jsonc: advised.clone(),
                    suggestions: Vec::new(),
                    start_here: None,
                    drafting: pharmakos_gateway::advice::Drafting::Nothing,
                }),
            ),
        );
        let line = surface
            .audit()
            .entries()
            .iter()
            .rev()
            .find(|entry| entry.action == "file advice")
            .cloned()
            .expect("filing is always audited");
        assert_eq!(line.subject, Some(Subject::Seat(SeatId::new(0))));
        assert_eq!(
            line.outcome.render(),
            code.unwrap_or("ok"),
            "never replaced silently"
        );

        let expected = if own {
            advised.clone()
        } else {
            safe_playbook().expect("the fallback")
        };
        let shown = text_of(
            &result(
                &support::call(&mut surface, &human, "get_safe_plan", "{}"),
                "get_safe_plan",
            ),
            "playbook_jsonc",
        );
        assert_eq!(
            shown, expected,
            "what a timeout would file is what is shown"
        );

        assert!(surface.begin_push().expect("the Push opens"));
        let sealed = surface
            .sealed_plan(Subject::Seat(SeatId::new(0)), SeatId::new(0))
            .expect("something is always filed")
            .clone();
        assert!(sealed.filed_by_the_gateway(), "filed on the seat's behalf");
        assert_eq!(sealed.playbook_jsonc(), expected);
        // The fingerprint it carries, taken where it was qualified or filed,
        // is its own text's (S3's `fpstream`, part 2).
        let canonical =
            pharmakos_plan_core::decode_jsonc(sealed.playbook_jsonc()).expect("a canonical form");
        assert_eq!(
            sealed.plan_fingerprint(),
            {
                // The rule written out whole: the reference, test-only.
                let mut bytes = pharmakos_proto::fingerprint::PLAN_FINGERPRINT_DOMAIN.to_vec();
                bytes.extend_from_slice(
                    &pharmakos_proto::fingerprint::canonical_input(canonical.decoded().message())
                        .expect("canonical"),
                );
                pharmakos_sim::encoding::digest(&bytes)
            },
            "the carried fingerprint is the text's"
        );
        assert_eq!(
            sealed.report_hash().is_empty(),
            !own,
            "an advised one carries the report that qualified it"
        );
    }
}

/// A wizard suggestion that would not instantiate is the operator's mistake,
/// never the human's: it is dropped when it is filed, with an audit line
/// naming the code, and the human's `instantiate_template{suggested}` answers
/// the template's own values instead of failing for the rest of the round.
#[test]
fn a_suggestion_that_would_not_instantiate_is_dropped_and_audited() {
    let not_json = Suggestion {
        template_id: String::from("hold_and_build"),
        parameters: vec![SuggestedValue {
            pointer: String::from(HOLD_AND_BUILD_HOLD),
            value: String::from("30s"),
        }],
        why: String::from("Not JSON."),
        why_card: String::new(),
    };
    let nowhere = Suggestion {
        template_id: String::from("no_such_template"),
        parameters: Vec::new(),
        why: String::from("No such template."),
        why_card: String::new(),
    };
    let good = hold_and_build([7, 12, 9], "A good one.");
    for (suggestion, code) in [
        (not_json, Some("INVALID_ARGUMENT")),
        (nowhere, Some("NOT_FOUND")),
        (good, None),
    ] {
        let mut surface = hosted();
        let human = support::seat_token(&mut surface, 0);
        let _seats = run_seats(
            &mut surface,
            Given::default().advises(
                0,
                fixed_advisor(Advice {
                    safe_playbook_jsonc: safe_playbook().expect("the fallback"),
                    suggestions: vec![suggestion.clone()],
                    start_here: None,
                    drafting: pharmakos_gateway::advice::Drafting::Nothing,
                }),
            ),
        );
        let lines: Vec<(Option<Subject>, String)> = surface
            .audit()
            .entries()
            .iter()
            .filter(|entry| entry.action == "file advice suggestion")
            .map(|entry| (entry.subject, entry.outcome.render()))
            .collect();
        let filed = advice_of(&surface, 0).expect("the advice was filed");
        let made = result(
            &support::call(
                &mut surface,
                &human,
                "instantiate_template",
                r#"{"template_id":"hold_and_build","suggested":true}"#,
            ),
            "instantiate_template",
        );
        let parameters = support::array_of(&made, "parameters");
        let any_suggested = parameters
            .iter()
            .any(|parameter| parameter.get("suggested") == Some(&Json::Bool(true)));
        if let Some(code) = code {
            assert_eq!(
                lines,
                vec![(Some(Subject::Seat(SeatId::new(0))), String::from(code))],
                "{}: dropped, and never silently",
                suggestion.why
            );
            assert!(filed.advice().suggestions.is_empty(), "{}", suggestion.why);
            assert_eq!(text_of(&made, "why"), "", "{}", suggestion.why);
            assert!(
                !any_suggested,
                "{}: the template's own values",
                suggestion.why
            );
        } else {
            assert!(lines.is_empty(), "a good suggestion is filed as it is");
            assert_eq!(filed.advice().suggestions, vec![suggestion.clone()]);
            assert_eq!(text_of(&made, "why"), "A good one.");
            assert!(any_suggested, "the good suggestion is applied");
        }
    }
}

// ---------------------------------------------------------------------------
// The in-process rate (C6, H8)
// ---------------------------------------------------------------------------

/// An in-process seat finishes a round of many calls on one Lull tick under
/// its own limits -- counted, audited and capped there too -- and a socket
/// token on the same tick is still held to the default.
#[test]
fn an_in_process_seat_finishes_a_round_under_its_limits_and_a_socket_does_not_get_them() {
    let limit = pharmakos_gateway::limit::IN_PROCESS_LIMITS.per_tick;
    let default = pharmakos_gateway::limit::CALLS_PER_TICK;
    let round = usize::try_from(default.saturating_mul(6)).expect("fits");
    let over = usize::try_from(limit).expect("fits");
    let outcomes = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&outcomes);
    let mut surface = hosted();
    let tick = surface.time().tick;
    let _seats = run_seats(
        &mut surface,
        Given::default().plays(
            1,
            ScriptedSeat(move |_seat: u8, call: &mut Call<'_>| {
                // A round six times a socket's per-tick budget, then on to the
                // in-process cap and one past it.
                for _ in 0..=over {
                    let answered = outcome(&call(&ask("get_status", "{}")));
                    if let Ok(mut held) = kept.lock() {
                        held.push(answered);
                    }
                }
            }),
        ),
    );
    assert_eq!(surface.time().tick, tick, "every call landed on one tick");
    let outcomes = outcomes.lock().expect("the outcomes").clone();
    assert!(
        outcomes.iter().take(round).all(|answer| answer == "ok"),
        "a round of {round} calls finishes: {outcomes:?}"
    );
    assert_eq!(
        outcomes.iter().filter(|answer| *answer == "ok").count(),
        over,
        "counted against its own cap of {limit} per tick"
    );
    assert_eq!(outcomes.last().map(String::as_str), Some("RATE_LIMITED"));
    let audited = surface
        .audit()
        .entries()
        .iter()
        .filter(|entry| entry.subject == Some(Subject::Seat(SeatId::new(1))))
        .count();
    assert_eq!(audited, over.saturating_add(1), "every call is audited");

    // A socket's token, on the same tick, is held to the default.
    let socket = support::seat_token(&mut surface, 0);
    let answers: Vec<String> = (0..=default)
        .map(|_| outcome(&support::call(&mut surface, &socket, "get_status", "{}")))
        .collect();
    assert!(
        answers
            .iter()
            .take(usize::try_from(default).expect("fits"))
            .all(|answer| answer == "ok")
    );
    assert_eq!(answers.last().map(String::as_str), Some("RATE_LIMITED"));
}

// ---------------------------------------------------------------------------
// The operator's inputs and the meter (C7)
// ---------------------------------------------------------------------------

/// Each seat is told its own `$` and kW as the world stands, and never
/// another seat's, under both fog policies; a subject that is not a seat has
/// no economy.
#[test]
fn a_seat_is_told_its_own_economy_and_never_another_seats() {
    for policy in [FogPolicy::fogged(), FogPolicy::casual()] {
        let mut surface = support::hosted_with(MATCH, policy.clone(), 2, 2_000, 3, None);
        // Knock seat 1's beacons down and play the Push out, so that the two
        // seats' economies are not the same numbers by construction.
        support::fell(&mut surface, 1);
        assert!(surface.begin_push().expect("the Push opens"));
        let _ = support::step(&mut surface, 40);

        let mut answers: Vec<[i64; 4]> = Vec::new();
        for seat in [0_u8, 1] {
            let token = support::seat_token(&mut surface, seat);
            let answer = result(
                &support::call(&mut surface, &token, "get_economy_forecast", "{}"),
                "get_economy_forecast",
            );
            let number = |key: &str| match answer.get(key) {
                Some(Json::Number(lexeme)) => lexeme.parse::<i64>().expect("a whole number"),
                other => panic!("`{key}` is a number, and it is {other:?}"),
            };
            let told = [
                number("treasury_now"),
                number("supply_kw_now"),
                number("draw_kw_now"),
                number("headroom_kw_now"),
            ];
            let seats = surface.host().expect("hosted").world().seats();
            let row = seats
                .seats()
                .iter()
                .position(|held| *held == seat)
                .expect("a row");
            let supply = i64::from(seats.supplies().get(row).expect("supply").raw());
            let draw = i64::from(seats.draws().get(row).expect("draw").raw());
            assert_eq!(
                told,
                [
                    seats.treasuries().get(row).expect("treasury").raw(),
                    supply,
                    draw,
                    supply.saturating_sub(draw),
                ],
                "seat {seat} is told its own row, as the world stands"
            );
            answers.push(told);
        }
        assert_ne!(
            answers.first(),
            answers.get(1),
            "the two seats' economies differ, so each being told its own is a test of something"
        );

        let lobby = support::admin_token(&mut surface);
        assert_eq!(
            outcome(&support::call(
                &mut surface,
                &lobby,
                "get_economy_forecast",
                "{}"
            )),
            "FORBIDDEN_SCOPE",
            "the lobby has no economy"
        );
        let spectator = support::spectator_token(&mut surface, true);
        assert_eq!(
            outcome(&support::call(
                &mut surface,
                &spectator,
                "get_economy_forecast",
                "{}"
            )),
            "FORBIDDEN_SCOPE",
            "nor does a spectator, even one that sees through the fog"
        );
    }
}

/// A vision that sees everywhere, so a fogged match can show seat 0 another
/// seat's beacon the way a sighting will.
struct Everywhere;

impl Vision for Everywhere {
    fn sees(&self, _seat: SeatId, _at: &Voxel, _top: pharmakos_sim::sight::rows::Height) -> bool {
        true
    }

    fn ground_shown_from(&self, _seat: SeatId, _x: i32, _y: i32) -> Option<i32> {
        Some(i32::MIN)
    }
}

/// Another seat's beacon in sight carries its owner and what S2's plan's
/// decision 5 shows in live vision -- its exact hit points with their maximum,
/// and a sighting age of 0 -- and nothing more, through both methods; the
/// seat's own carries core, priority, power state and its hit points. A
/// seat's `e_NN` is minted only where a Lull opens (the main session's ruling
/// R1 on #128's reviews), so under fog, where seat 1's core is out of sight
/// then, no listing names it whatever vision the call is handed.
#[test]
fn another_seats_beacon_carries_its_owner_and_what_decision_5_shows() {
    let mut fogged = match_with(FogPolicy::fogged());
    let token: Token = support::seat_token(&mut fogged, 0);
    let listed = result(
        &fogged.call(Some(&token), &request("list_beacons", "{}"), &Everywhere),
        "list_beacons",
    );
    assert!(
        support::array_of(&listed, "beacons")
            .iter()
            .all(|row| text_of(row, "owner") == "seat.0"),
        "fogged, the other seat's core was never named: {listed:?}"
    );
    for policy in [FogPolicy::casual()] {
        let mut surface = match_with(policy.clone());
        let token: Token = support::seat_token(&mut surface, 0);
        let listed = result(
            &surface.call(Some(&token), &request("list_beacons", "{}"), &Everywhere),
            "list_beacons",
        );
        let rows = support::array_of(&listed, "beacons");
        assert!(rows.len() >= 2, "both seats' cores: {rows:?}");
        // Seat 1's core, as seat 0 is shown it: an `e_NN` minted for seat 0
        // on first sighting, and the first it was shown (item 127 (13)).
        let theirs = String::from("e_01");
        for row in &rows {
            let keys: Vec<String> = match row {
                Json::Object(entries) => entries.iter().map(|(key, _)| key.clone()).collect(),
                other => panic!("a summary is an object, and it is {other:?}"),
            };
            let owner = text_of(row, "owner");
            if owner == "seat.0" {
                assert_eq!(
                    keys,
                    [
                        "beacon_id",
                        "at",
                        "owner",
                        "core",
                        "priority",
                        "powered",
                        "hp",
                        "max_hp",
                        "sphere_radius_voxels",
                        "mandate"
                    ],
                    "{policy:?}: an own beacon"
                );
            } else {
                assert_eq!(owner, "seat.1");
                assert_eq!(
                    keys,
                    [
                        "beacon_id",
                        "at",
                        "owner",
                        "hp",
                        "max_hp",
                        "sighting_age_ms"
                    ],
                    "{policy:?}: another seat's beacon in sight carries its owner, its hit points \
                     and an age of 0, and nothing of its mandate, power or priority"
                );
                assert_eq!(
                    row.get("sighting_age_ms"),
                    Some(&Json::Number(String::from("0")))
                );
            }
        }
        let own_core = rows
            .iter()
            .find(|row| text_of(row, "owner") == "seat.0")
            .expect("an own beacon");
        assert_eq!(own_core.get("core"), Some(&Json::Bool(true)));
        assert_eq!(text_of(own_core, "priority"), "normal");
        assert_eq!(own_core.get("powered"), Some(&Json::Bool(true)));

        let one = result(
            &surface.call(
                Some(&token),
                &request("get_beacon", &format!(r#"{{"beacon_id":"{theirs}"}}"#)),
                &Everywhere,
            ),
            "get_beacon",
        );
        let summary = one.get("summary").cloned().expect("a summary");
        assert_eq!(
            Some(summary),
            rows.iter()
                .find(|row| text_of(row, "beacon_id") == theirs)
                .cloned(),
            "{policy:?}: get_beacon answers the same summary as the listing"
        );
    }
}

// ---------------------------------------------------------------------------
// The Steward's draft (M4, "your own Steward"; S4's `draft0`)
// ---------------------------------------------------------------------------

/// A Steward's draft over the fallback playbook, its two parts pointing at
/// the route's step and the flee handler.
fn steward_draft(pointers: [&str; 2]) -> pharmakos_gateway::advice::Draft {
    pharmakos_gateway::advice::Draft {
        playbook_jsonc: safe_playbook().expect("the fallback"),
        parts: vec![
            pharmakos_gateway::advice::DraftPart {
                pointer: pointers[0].to_owned(),
                card: String::from("1, \"keep safe\""),
                line: String::from("Walk to the safest beacon first."),
            },
            pharmakos_gateway::advice::DraftPart {
                pointer: pointers[1].to_owned(),
                card: String::from("2, \"flee\""),
                line: String::from("Run when hurt."),
            },
        ],
        doctrine_id: String::from("easy"),
    }
}

/// The advice that carries one draft, its safe playbook the fallback.
fn advice_with(draft: pharmakos_gateway::advice::Draft) -> Advice {
    Advice {
        safe_playbook_jsonc: safe_playbook().expect("the fallback"),
        suggestions: Vec::new(),
        start_here: None,
        drafting: pharmakos_gateway::advice::Drafting::Drafted(draft),
    }
}

/// Each part of a `get_steward_draft` answer: its pointer, card and line.
fn draft_parts(answer: &Json) -> Vec<[String; 3]> {
    let Some(Json::Array(parts)) = answer.get("parts") else {
        return Vec::new();
    };
    parts
        .iter()
        .map(|part| {
            [
                text_of(part, "pointer"),
                text_of(part, "card"),
                text_of(part, "line"),
            ]
        })
        .collect()
}

/// A filed draft is answered whole to its own seat in a Lull, and to nobody
/// else: another seat, the lobby and a spectator are not told it, and the
/// Push closes the door.
#[test]
fn a_steward_draft_is_answered_to_its_own_seat_alone_in_a_lull() {
    let mut surface = hosted();
    let human = support::seat_token(&mut surface, 0);
    let other = support::seat_token(&mut surface, 1);
    let _seats = run_seats(
        &mut surface,
        Given::default().advises(
            0,
            fixed_advisor(advice_with(steward_draft([
                "/declarative/route/0",
                "/declarative/handlers/0",
            ]))),
        ),
    );
    assert!(
        surface
            .audit()
            .entries()
            .iter()
            .all(|entry| entry.action != "file advice draft"),
        "a whole draft is filed with no refusal"
    );
    let answer = result(
        &support::call(&mut surface, &human, "get_steward_draft", "{}"),
        "get_steward_draft",
    );
    assert_eq!(
        text_of(&answer, "playbook_jsonc"),
        safe_playbook().expect("the fallback")
    );
    assert_eq!(text_of(&answer, "doctrine_id"), "easy");
    assert_eq!(
        draft_parts(&answer),
        vec![
            [
                String::from("/declarative/route/0"),
                String::from("1, \"keep safe\""),
                String::from("Walk to the safest beacon first."),
            ],
            [
                String::from("/declarative/handlers/0"),
                String::from("2, \"flee\""),
                String::from("Run when hurt."),
            ],
        ],
        "every part, in the order the Steward gave them"
    );

    assert_eq!(
        outcome(&support::call(
            &mut surface,
            &other,
            "get_steward_draft",
            "{}"
        )),
        "NOT_FOUND",
        "another seat's Steward drafted nothing, and seat 0's is not its to read"
    );
    let lobby = support::admin_token(&mut surface);
    assert_eq!(
        outcome(&support::call(
            &mut surface,
            &lobby,
            "get_steward_draft",
            "{}"
        )),
        "FORBIDDEN_SCOPE"
    );
    let spectator = support::spectator_token(&mut surface, true);
    assert_eq!(
        outcome(&support::call(
            &mut surface,
            &spectator,
            "get_steward_draft",
            "{}"
        )),
        "FORBIDDEN_SCOPE",
        "a nofog spectator holds no plan scope"
    );

    assert!(surface.begin_push().expect("the Push opens"));
    assert_eq!(
        outcome(&support::call(
            &mut surface,
            &human,
            "get_steward_draft",
            "{}"
        )),
        "PHASE_CLOSED",
        "a draft is for the round being planned"
    );
}

/// The draft `steward_draft` gives both parts, after `change`.
fn changed_draft(
    change: &dyn Fn(&mut pharmakos_gateway::advice::Draft),
) -> pharmakos_gateway::advice::Draft {
    let mut draft = steward_draft(["/declarative/route/0", "/declarative/handlers/0"]);
    change(&mut draft);
    draft
}

/// The draft `steward_draft` gives both parts, its first part changed.
fn first_part_changed(
    change: &dyn Fn(&mut pharmakos_gateway::advice::DraftPart),
) -> pharmakos_gateway::advice::Draft {
    changed_draft(&|d| d.parts.iter_mut().take(1).for_each(change))
}

/// File `draft` with an advice whose safe playbook is the seat's own, and
/// hold that the draft is dropped with a `file advice draft` line while the
/// rest of the advice stands.
fn assert_draft_dropped(label: &str, draft: pharmakos_gateway::advice::Draft) {
    let own_safe = safe_with_wait(11_000);
    let mut surface = hosted();
    let human = support::seat_token(&mut surface, 0);
    let advice = Advice {
        safe_playbook_jsonc: own_safe.clone(),
        ..advice_with(draft)
    };
    let _seats = run_seats(
        &mut surface,
        Given::default().advises(0, fixed_advisor(advice)),
    );
    let line = surface
        .audit()
        .entries()
        .iter()
        .rev()
        .find(|entry| entry.action == "file advice draft")
        .cloned()
        .unwrap_or_else(|| panic!("{label}: the drop is audited"));
    assert_eq!(line.subject, Some(Subject::Seat(SeatId::new(0))));
    assert_eq!(line.outcome.render(), "INVALID_ARGUMENT", "{label}");
    assert_eq!(
        text_of(
            &result(
                &support::call(&mut surface, &human, "get_safe_plan", "{}"),
                "get_safe_plan",
            ),
            "playbook_jsonc",
        ),
        own_safe,
        "{label}: the rest of the advice stands"
    );
    assert_eq!(
        outcome(&support::call(
            &mut surface,
            &human,
            "get_steward_draft",
            "{}"
        )),
        "NOT_FOUND",
        "{label}: never shown half-checked"
    );
}

/// A draft is filed only whole: one that names no doctrine, whose text is no
/// playbook, that gives no part, a part with no card or no reason, two parts
/// at one place, or a pointer that names no part of the draft as written, is
/// dropped with a `file advice draft` line, and the rest of the advice
/// stands: the seat is still shown its own advised safe playbook.
#[test]
fn a_steward_draft_that_is_not_whole_is_dropped_and_audited() {
    for (label, draft) in [
        (
            "no doctrine",
            changed_draft(&|d| d.doctrine_id = String::from("  ")),
        ),
        (
            "no playbook",
            changed_draft(&|d| {
                d.playbook_jsonc = String::from("{\"declarative\": {\"route\": 7}}");
            }),
        ),
        ("no part", changed_draft(&|d| d.parts.clear())),
        (
            "no card",
            changed_draft(&|d| d.parts.iter_mut().for_each(|p| p.card = String::new())),
        ),
        (
            "no reason",
            changed_draft(&|d| d.parts.iter_mut().for_each(|p| p.line = String::from(" "))),
        ),
        (
            "one place twice",
            steward_draft(["/declarative/route/0", "/declarative/route/0"]),
        ),
        (
            "a pointer past the list",
            steward_draft(["/declarative/route/0", "/declarative/handlers/1"]),
        ),
        (
            "a member the draft lacks",
            steward_draft(["/declarative/route/0", "/declarative/rotes"]),
        ),
        (
            "the spelling the file does not write",
            steward_draft(["/declarative/route/0", "/declarative/handlers/0/cooldownMs"]),
        ),
        (
            "not a pointer",
            steward_draft(["declarative", "/declarative/handlers/0"]),
        ),
    ] {
        assert_draft_dropped(label, draft);
    }
}

/// What bounds the answer that carries a draft (M4's `draft1`): a doctrine
/// named by no doctrine's id, more parts than `MAX_DRAFT_PARTS`, a pointer,
/// card or reason past its room, or a card or reason not on one line (a line
/// break, a line separator, a control character). Each is refused by its own
/// check, read from `Draft::check`'s words, and a draft past one is dropped
/// at filing as any draft not whole is.
#[test]
fn a_steward_draft_past_its_bounds_is_dropped_and_audited() {
    for (label, draft, said) in [
        (
            "a doctrine named by no id",
            changed_draft(&|d| d.doctrine_id = String::from("Not An Id")),
            "by a doctrine's id",
        ),
        (
            "more parts than its room",
            changed_draft(&|d| {
                d.parts = d
                    .parts
                    .iter()
                    .cycle()
                    .take(MAX_DRAFT_PARTS + 1)
                    .cloned()
                    .collect();
            }),
            "parts, past the",
        ),
        (
            "a pointer past its room",
            first_part_changed(&|p| p.pointer = "/x".repeat(MAX_DRAFT_POINTER_BYTES)),
            "gives a pointer past the",
        ),
        (
            "a card past its room",
            first_part_changed(&|p| p.card = "x".repeat(MAX_DRAFT_CARD_CHARS + 1)),
            "names no card on one line",
        ),
        (
            "a reason past its room",
            first_part_changed(&|p| p.line = "x".repeat(MAX_DRAFT_LINE_CHARS + 1)),
            "gives no reason on one line",
        ),
        (
            "a card on two lines",
            first_part_changed(&|p| p.card = String::from("1, \"keep\nsafe\"")),
            "names no card on one line",
        ),
        (
            "a reason holding a line separator",
            first_part_changed(&|p| p.line = String::from("Walk\u{2028}first.")),
            "gives no reason on one line",
        ),
        (
            "a reason holding a control character",
            first_part_changed(&|p| p.line = String::from("Walk\u{1}first.")),
            "gives no reason on one line",
        ),
    ] {
        let refused = draft.check().expect_err(label);
        assert!(
            refused.message().contains(said),
            "{label}: refused by its own check, not another: {}",
            refused.message()
        );
        assert_draft_dropped(label, draft);
    }
    // At each room exactly, the draft is filed.
    let at_room = first_part_changed(&|p| {
        p.card = "x".repeat(MAX_DRAFT_CARD_CHARS);
        p.line = "x".repeat(MAX_DRAFT_LINE_CHARS);
    });
    assert_eq!(at_room.check().map_err(|e| e.message().to_owned()), Ok(()));
}

/// A round the operator says it could not draft (M4's `draft1`) is audited
/// as a refused `file advice draft`, `INTERNAL`, which names no reason, and
/// the seat is told why, whole, by `get_steward_draft`'s `NOT_FOUND`: the
/// host's own sentence runs past a quote's 64 characters and is still told
/// whole. A reason not on one line within its room is not told, and the
/// seat is told that it is not shown (`UNDRAFTED_UNSHOWN`), never that
/// nothing was drafted.
#[test]
fn an_undrafted_round_is_audited_and_told_to_its_seat() {
    let why =
        "a call the draft made, verify_plan, was answered RATE_LIMITED, which no round plans for";
    assert!(why.chars().count() > 64, "longer than a quote");
    let marker = "MARKER";
    for (label, undrafted, told) in [
        ("undrafted", why.to_owned(), Some(why)),
        ("on two lines", format!("{marker}\nand more"), None),
        (
            "past its room",
            format!("{marker} {}", "x".repeat(MAX_DRAFT_LINE_CHARS)),
            None,
        ),
    ] {
        let mut surface = hosted();
        let human = support::seat_token(&mut surface, 0);
        let advice = Advice {
            drafting: Drafting::Undrafted(undrafted),
            ..advice_with(steward_draft([
                "/declarative/route/0",
                "/declarative/handlers/0",
            ]))
        };
        let _seats = run_seats(
            &mut surface,
            Given::default().advises(0, fixed_advisor(advice)),
        );
        let line = surface
            .audit()
            .entries()
            .iter()
            .rev()
            .find(|entry| entry.action == "file advice draft")
            .cloned()
            .unwrap_or_else(|| panic!("{label}: audited"));
        assert_eq!(line.subject, Some(Subject::Seat(SeatId::new(0))));
        assert_eq!(line.outcome.render(), "INTERNAL", "{label}");
        let answer = support::call(&mut surface, &human, "get_steward_draft", "{}");
        assert_eq!(outcome(&answer), "NOT_FOUND", "{label}");
        let message = answer
            .get("error")
            .and_then(|error| error.get("message"))
            .and_then(|message| match message {
                Json::String(text) => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label}: a message: {answer:?}"));
        assert!(message.contains("could not draft"), "{label}: {message}");
        if let Some(told) = told {
            assert!(message.contains(told), "{label}: told whole: {message}");
        } else {
            assert!(message.contains(UNDRAFTED_UNSHOWN), "{label}: {message}");
            assert!(!message.contains(marker), "{label}: not told: {message}");
        }
    }
}

/// An advisor that drafts the round `steward_draft` gives until it is told
/// to stop, and counts how often it was told.
struct DraftingAdvisor {
    stopped: Arc<Mutex<u32>>,
}

impl Advisor for DraftingAdvisor {
    fn advise(&mut self, _seat: u8, _call: &mut dyn FnMut(&Request) -> Json) -> Advice {
        let stopped = *self.stopped.lock().expect("the count");
        if stopped == 0 {
            advice_with(steward_draft([
                "/declarative/route/0",
                "/declarative/handlers/0",
            ]))
        } else {
            Advice {
                drafting: Drafting::Nothing,
                ..advice_with(steward_draft([
                    "/declarative/route/0",
                    "/declarative/handlers/0",
                ]))
            }
        }
    }

    fn stop_drafting(&mut self) {
        *self.stopped.lock().expect("the count") += 1;
    }
}

/// Seats opened `without_drafts` (the external seat's host, M4's `draft1`)
/// tell every advisor to stop drafting, once, so it spends no call on a
/// draft, and file no draft; the same seats opened as the lobby opens them
/// file the advisor's draft, so the stop is what keeps it out.
#[test]
fn seats_without_drafts_tell_every_advisor_to_draft_nothing() {
    for without in [false, true] {
        let stopped = [Arc::new(Mutex::new(0)), Arc::new(Mutex::new(0))];
        let mut surface = hosted();
        let human = support::seat_token(&mut surface, 0);
        let mut factory = Given::default()
            .advises(
                0,
                DraftingAdvisor {
                    stopped: Arc::clone(&stopped[0]),
                },
            )
            .advises(
                1,
                DraftingAdvisor {
                    stopped: Arc::clone(&stopped[1]),
                },
            );
        let seats = InProcessSeats::open(
            &mut surface,
            &[SeatId::new(0), SeatId::new(1)],
            Some(0),
            &mut factory,
        )
        .expect("in-process seats");
        let mut seats = if without {
            seats.without_drafts()
        } else {
            seats
        };
        seats.plan(&mut surface);
        let told: Vec<u32> = stopped
            .iter()
            .map(|count| *count.lock().expect("the count"))
            .collect();
        assert_eq!(
            told,
            if without { [1, 1] } else { [0, 0] },
            "without: {without}"
        );
        let answer = support::call(&mut surface, &human, "get_steward_draft", "{}");
        assert_eq!(
            outcome(&answer),
            if without { "NOT_FOUND" } else { "ok" },
            "without: {without}"
        );
    }
}
