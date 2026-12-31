// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A two-seat match against Easy, through `serve::run` and a real loopback
//! socket, as the Godot lobby plays it (T18; decisions-log items 111 and 112).
//!
//! Seat 0 is the human's, over a WebSocket with the token the announce line
//! carries; seat 1 is Easy, played by the factory `gamectl host` hands the
//! host (`EasyOperators`), which also advises seat 0. The lobby's own
//! connection holds the admin token and paces the match. The test is the
//! demo's spine: the human is shown Easy's safe playbook and its wizard
//! suggestion, seals, says ready; Easy has sealed and said ready on its own;
//! so the lobby's Ready ends the Lull (`all_ready`, T19 PR 1's finding 6), the
//! Push runs, and the match reaches its recap.
//!
//! # The private match cache
//!
//! `serve::run` keeps the audit log in the real per-user data root, which is
//! how this test sees seat 1's own calls without a seam. After T17 a match
//! id whose folder holds a save is refused, so the id here is one no folder
//! has yet, found by probing, and the folder is removed when the test ends.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pharmakos_gamectl::host::{EasyOperators, LIBRARY_PATH};
use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::frame::Opcode;
use pharmakos_gateway::host::{Host, Settings, SphereVision};
use pharmakos_gateway::limit::IN_PROCESS_LIMITS;
use pharmakos_gateway::rpc::Request;
use pharmakos_gateway::scopes::{Scope, ScopeSet};
use pharmakos_gateway::serve::{
    self, Advisor, Announce, BuiltInSeat, Config, InProcessSeats, Operators, Setup,
};
use pharmakos_gateway::surface::{InProcess, Surface};
use pharmakos_gateway::token::{Subject, Token};
use pharmakos_proto::json::{Json, read, write};
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::tables::SeatId;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crates/gamectl sits two levels below the root")
        .to_path_buf()
}

fn rules_json() -> String {
    std::fs::read_to_string(root().join("rules").join("rules.v1.json")).expect("the rules text")
}

// ---------------------------------------------------------------------------
// A control pipe and an announce sink, in process (as `host_loop.rs`)
// ---------------------------------------------------------------------------

/// The child's standard input: a read past the last message is end of file.
struct ControlPipe {
    messages: Receiver<Vec<u8>>,
    held: Vec<u8>,
    at: usize,
}

impl Read for ControlPipe {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.at >= self.held.len() {
            match self.messages.recv() {
                Ok(next) => {
                    self.held = next;
                    self.at = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let take = self.held.len().saturating_sub(self.at).min(out.len());
        let slice = self
            .held
            .get(self.at..self.at.saturating_add(take))
            .unwrap_or_default();
        out.get_mut(..take)
            .unwrap_or_default()
            .copy_from_slice(slice);
        self.at = self.at.saturating_add(take);
        Ok(take)
    }
}

/// The child's standard output.
#[derive(Clone)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Ok(mut held) = self.0.lock() {
            held.extend_from_slice(bytes);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// What each built-in seat's own calls were answered (a listening wrapper)
// ---------------------------------------------------------------------------

/// One answered call of a built-in seat: the seat, the method, and whether
/// its answer said `accepted: true` (for `submit_plan`) or answered at all.
#[derive(Clone, Debug)]
struct Heard {
    seat: u8,
    method: String,
    accepted: bool,
}

/// `gamectl host`'s own factory, [`EasyOperators`], with one thing added: a
/// built-in seat's call closure is wrapped so each call and its answer are
/// written down. The wrapper forwards every request untouched and hands every
/// answer back untouched, so the seat is played exactly as `gamectl host`
/// plays it; the test then reads what `submit_plan` answered, which the
/// audit log cannot tell it (an audit `ok` is "answered", and a submission
/// the verifier refused is answered too).
struct Listening {
    inner: EasyOperators,
    heard: Arc<Mutex<Vec<Heard>>>,
}

struct ListeningSeat {
    inner: Box<dyn BuiltInSeat>,
    heard: Arc<Mutex<Vec<Heard>>>,
}

impl BuiltInSeat for ListeningSeat {
    fn title(&self) -> pharmakos_gateway::strings::SeatTitle {
        pharmakos_gateway::strings::SeatTitle::Easy
    }

    fn plan(&mut self, seat: u8, call: &mut dyn FnMut(&Request) -> Json) {
        let heard = Arc::clone(&self.heard);
        let mut listening = |request: &Request| {
            let answer = call(request);
            let result = answer.get("result");
            let accepted = match request.method.as_str() {
                "submit_plan" => {
                    result.and_then(|result| result.get("accepted")) == Some(&Json::Bool(true))
                }
                _ => result.is_some(),
            };
            if let Ok(mut held) = heard.lock() {
                held.push(Heard {
                    seat,
                    method: request.method.clone(),
                    accepted,
                });
            }
            answer
        };
        self.inner.plan(seat, &mut listening);
    }
}

impl Operators for Listening {
    fn built_in(&mut self, seat: u8) -> Option<Box<dyn BuiltInSeat>> {
        let inner = self.inner.built_in(seat)?;
        Some(Box::new(ListeningSeat {
            inner,
            heard: Arc::clone(&self.heard),
        }))
    }

    fn advisor(&mut self, seat: u8) -> Option<Box<dyn Advisor>> {
        self.inner.advisor(seat)
    }
}

/// A running host.
struct Running {
    announce: Announce,
    control: Option<Sender<Vec<u8>>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Every call a built-in seat made, and what it was answered.
    heard: Arc<Mutex<Vec<Heard>>>,
}

impl Running {
    fn quit(&mut self) {
        drop(self.control.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.quit();
    }
}

fn start(config: &Config) -> Running {
    let (sender, messages) = channel::<Vec<u8>>();
    sender
        .send(config.render().into_bytes())
        .expect("the config line");
    let written = Arc::new(Mutex::new(Vec::new()));
    let sink = Sink(Arc::clone(&written));
    let rules = rules_json();
    let heard: Arc<Mutex<Vec<Heard>>> = Arc::new(Mutex::new(Vec::new()));
    let setup = Setup {
        operators: Box::new(Listening {
            inner: EasyOperators::new(&rules).expect("the operator reads the rules"),
            heard: Arc::clone(&heard),
        }),
        rules_json: rules,
        library: Some(root().join(LIBRARY_PATH)),
        player_library: false,
    };
    let thread = std::thread::spawn(move || {
        let pipe = ControlPipe {
            messages,
            held: Vec::new(),
            at: 0,
        };
        if let Err(error) = serve::run(setup, pipe, sink) {
            panic!("the host would not start: {error}");
        }
    });
    for _ in 0..12_000 {
        let line = written.lock().ok().and_then(|held| {
            let index = held.iter().position(|byte| *byte == b'\n')?;
            String::from_utf8(held.get(..index).unwrap_or_default().to_vec()).ok()
        });
        if let Some(line) = line {
            return Running {
                announce: Announce::parse(&line).expect("an announce line"),
                control: Some(sender),
                thread: Some(thread),
                heard,
            };
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the host never announced a port (waited two minutes)");
}

// ---------------------------------------------------------------------------
// A client (as `host_loop.rs`)
// ---------------------------------------------------------------------------

struct Client {
    stream: TcpStream,
    buffer: Vec<u8>,
    id: u32,
}

impl Client {
    fn open(port: u16, token: &str) -> Client {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("a loopback connection");
        stream
            .set_read_timeout(Some(Duration::from_secs(120)))
            .expect("a read timeout");
        let upgrade = format!(
            "GET /seat HTTP/1.1\r\n\
             Host: 127.0.0.1:{port}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Version: 13\r\n\
             Authorization: Bearer {token}\r\n\
             \r\n"
        );
        stream.write_all(upgrade.as_bytes()).expect("the upgrade");
        let mut client = Client {
            stream,
            buffer: Vec::new(),
            id: 0,
        };
        let head = client.read_until(b"\r\n\r\n");
        assert!(
            head.starts_with("HTTP/1.1 101"),
            "the upgrade was refused: {head}"
        );
        client
    }

    fn call(&mut self, method: &str, params: &Json) -> Json {
        self.id = self.id.saturating_add(1);
        let body = write(params);
        let text = format!(
            r#"{{"jsonrpc":"2.0","id":{},"method":"{method}","params":{}}}"#,
            self.id,
            body.trim_end()
        );
        let frame = masked(Opcode::Text, text.as_bytes());
        self.stream.write_all(&frame).expect("a call");
        let answer = self.read_frame();
        read(&answer).expect("JSON")
    }

    fn read_until(&mut self, needle: &[u8]) -> String {
        loop {
            if let Some(index) = self
                .buffer
                .windows(needle.len())
                .position(|window| window == needle)
            {
                let end = index.saturating_add(needle.len());
                let head = self.buffer.get(..end).unwrap_or_default().to_vec();
                self.buffer.drain(..end);
                return String::from_utf8(head).expect("UTF-8");
            }
            self.fill();
        }
    }

    fn read_frame(&mut self) -> String {
        loop {
            if let Some((payload, used)) = server_frame(&self.buffer) {
                self.buffer.drain(..used);
                return String::from_utf8(payload).expect("UTF-8");
            }
            self.fill();
        }
    }

    fn fill(&mut self) {
        let mut chunk = [0_u8; 8192];
        let read = self.stream.read(&mut chunk).expect("a readable socket");
        assert!(read > 0, "the host closed the connection");
        self.buffer
            .extend_from_slice(chunk.get(..read).unwrap_or_default());
    }
}

/// A masked client frame (RFC 6455 section 5.1).
fn masked(opcode: Opcode, payload: &[u8]) -> Vec<u8> {
    let key = [0x37_u8, 0xfa, 0x21, 0x3d];
    let mut out: Vec<u8> = Vec::new();
    out.push(0x80 | opcode.bits());
    let length = payload.len();
    if length < 126 {
        out.push(0x80 | u8::try_from(length).expect("short"));
    } else if u16::try_from(length).is_ok() {
        out.push(0x80 | 0x7e);
        out.extend_from_slice(&u16::try_from(length).expect("fits").to_be_bytes());
    } else {
        out.push(0x80 | 0x7f);
        out.extend_from_slice(&u64::try_from(length).expect("fits").to_be_bytes());
    }
    out.extend_from_slice(&key);
    for (index, byte) in payload.iter().enumerate() {
        out.push(
            byte ^ key
                .get(index.checked_rem(4).unwrap_or(0))
                .copied()
                .unwrap_or(0),
        );
    }
    out
}

/// One unmasked server frame.
fn server_frame(bytes: &[u8]) -> Option<(Vec<u8>, usize)> {
    let second = usize::from(*bytes.get(1)?);
    let (length, header) = match second {
        0..=125 => (second, 2_usize),
        126 => {
            let high = usize::from(*bytes.get(2)?);
            let low = usize::from(*bytes.get(3)?);
            ((high << 8) | low, 4)
        }
        _ => {
            let mut value = 0_usize;
            for offset in 2..10_usize {
                value = (value << 8) | usize::from(*bytes.get(offset)?);
            }
            (value, 10)
        }
    };
    let end = header.checked_add(length)?;
    let payload = bytes.get(header..end)?.to_vec();
    Some((payload, end))
}

fn result(response: &Json, what: &str) -> Json {
    response
        .get("result")
        .cloned()
        .unwrap_or_else(|| panic!("{what} was refused: {response:?}"))
}

fn params(text: &str) -> Json {
    read(text).expect("params")
}

fn text_of(value: &Json, key: &str) -> String {
    match value.get(key) {
        Some(Json::String(text)) => text.clone(),
        other => panic!("`{key}` is a string, and it is {other:?}"),
    }
}

fn phase_of(result: &Json) -> String {
    result
        .get("_status")
        .map(|footer| text_of(footer, "phase"))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// The match cache
// ---------------------------------------------------------------------------

/// The per-user matches folder `serve::run` keeps its caches in.
fn matches_folder() -> PathBuf {
    pharmakos_gateway::cache::locate()
        .expect("a per-user data root")
        .join(pharmakos_gateway::cache::MATCHES_DIR)
}

/// A match id no folder has yet: unique to this run, because after T17 a
/// match id whose folder holds a save is refused.
fn fresh_match_id() -> String {
    let folder = matches_folder();
    let pid = std::process::id();
    (0_u32..10_000)
        .map(|n| format!("t18-easy-{pid}-{n}"))
        .find(|id| !folder.join(id).exists())
        .expect("a free match id")
}

/// The match's folder, removed when the test is done with it.
struct Cache(PathBuf);

impl Drop for Cache {
    fn drop(&mut self) {
        // This test's own folder, made by the host it started.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---------------------------------------------------------------------------
// The test
// ---------------------------------------------------------------------------

/// The built-in seat's `submit_plan` was **accepted** -- not merely answered
/// -- so its seal is its own and not the gateway's fallback filed at
/// `begin_push`; its last call was `set_ready`, answered; and no other seat
/// was played.
fn easy_sealed_and_said_ready(heard: &[Heard], seat: u8) {
    let easy: Vec<&Heard> = heard.iter().filter(|call| call.seat == seat).collect();
    assert!(
        easy.iter()
            .any(|call| call.method == "submit_plan" && call.accepted),
        "Easy's submission was accepted: {easy:#?}"
    );
    assert!(
        easy.last()
            .is_some_and(|call| call.method == "set_ready" && call.accepted),
        "Easy's last call was set_ready, answered: {easy:#?}"
    );
    assert!(
        heard.iter().all(|call| call.seat == seat),
        "the human's seat is advised, never played: {heard:#?}"
    );
}

/// Item 111's acceptance: "a two-seat hosted match against Easy reaches the
/// recap with both seats sealed and ready", through `serve::run`.
#[test]
fn a_two_seat_hosted_match_against_easy_reaches_the_recap_with_both_seats_sealed_and_ready() {
    let match_id = fresh_match_id();
    let cache = Cache(matches_folder().join(&match_id));
    let config = Config {
        match_id: match_id.clone(),
        seed: pharmakos_sim::DETERMINISM_MATCH_SEED,
        seats: 2,
        human_seat: Some(0),
        segment_lengths_ms: vec![5_000],
        round_limit: 1,
        preset: pharmakos_gateway::probation::Preset::Custom,
        first_round: None,
        doctrines: Vec::new(),
    };
    let mut running = start(&config);
    let port = running.announce.port;
    let seat_token = running.announce.seat_token.clone().expect("a human seat");
    let mut human = Client::open(port, &seat_token);
    let mut lobby = Client::open(port, &running.announce.admin_token);

    // The human is shown Easy's safe playbook for its own seat, and the
    // wizard's page comes pre-filled with Easy's suggestion and its why.
    let safe = result(&human.call("get_safe_plan", &params("{}")), "get_safe_plan");
    let safe_playbook = text_of(&safe, "playbook_jsonc");
    // Its route is the template's walk to safety, then the core's dig depth
    // (decisions-log item 133 (3) (a)), as the advisor instantiated it.
    assert!(
        safe_playbook.contains("\"to_safety\"") && safe_playbook.contains("\"deepen_core\""),
        "{safe_playbook}"
    );
    let wizard = result(
        &human.call(
            "instantiate_template",
            &params(r#"{"template_id":"expand_and_mine","suggested":true}"#),
        ),
        "instantiate_template{suggested}",
    );
    assert!(!text_of(&wizard, "why").is_empty(), "Easy says why");

    // The human seals Easy's safe playbook and says ready.
    let submitted = result(
        &human.call(
            "submit_plan",
            &Json::Object(vec![(
                String::from("playbook_jsonc"),
                Json::String(safe_playbook),
            )]),
        ),
        "submit_plan",
    );
    assert_eq!(submitted.get("accepted"), Some(&Json::Bool(true)));
    let _ = result(
        &human.call("set_ready", &params(r#"{"ready":true}"#)),
        "set_ready",
    );

    // Easy planned, sealed and said ready at the Lull's start, so the
    // lobby's Ready ends the Lull.
    easy_sealed_and_said_ready(&running.heard.lock().expect("the record"), 1);
    let clock = result(
        &lobby.call(
            "report_host_clock",
            &params(r#"{"elapsed_ms":250,"remaining_ms":179750}"#),
        ),
        "report_host_clock",
    );
    assert_eq!(
        clock.get("all_ready"),
        Some(&Json::Bool(true)),
        "both seats are ready: {clock:?}"
    );
    let ended = result(&lobby.call("end_lull", &params("{}")), "end_lull");
    assert_eq!(phase_of(&ended), "push");
    let mut phase = String::from("push");
    for _ in 0..8 {
        if phase != "push" {
            break;
        }
        let advanced = result(
            &lobby.call("advance_push", &params(r#"{"ms":60000}"#)),
            "advance_push",
        );
        phase = phase_of(&advanced);
    }
    assert_eq!(phase, "recap", "the match reached its recap");
    running.quit();

    // Both seats sealed and said ready, each through its own door: the
    // audit log the host kept in the match's private cache says so.
    let audit = std::fs::read_to_string(cache.0.join("audit.log")).expect("the audit log");
    for seat in ["seat.0", "seat.1"] {
        for action in ["call submit_plan", "call set_ready"] {
            assert!(
                audit.lines().any(|line| {
                    let fields: Vec<&str> = line.split('\t').collect();
                    fields.get(2) == Some(&seat)
                        && fields.get(4) == Some(&action)
                        && fields.get(5) == Some(&"ok")
                }),
                "{seat} made `{action}` and it was answered:\n{audit}"
            );
        }
    }
    drop(cache);
}

/// The operator reads every unit and structure subtype the gateway writes
/// (`pharmakos_gateway::view`'s `unit_subtype` and `structure_subtype` over
/// the sim's whole catalogue), so the threat estimate never refuses a round over
/// a kind it was not told about.
#[test]
fn the_operator_reads_every_subtype_the_view_writes() {
    use pharmakos_sim::tables::{StructureKind, UnitKind};
    for kind in UnitKind::ALL {
        let subtype = pharmakos_gateway::view::unit_subtype(kind);
        assert!(
            pharmakos_operator::reads_view_subtype("UNIT", subtype),
            "{subtype}"
        );
    }
    for kind in StructureKind::ALL {
        let subtype = pharmakos_gateway::view::structure_subtype(kind);
        assert!(
            pharmakos_operator::reads_view_subtype("STRUCTURE", subtype),
            "{subtype}"
        );
    }
}

/// **Easy plans its round with a Sensor Spire in view** (M7's
/// `sense1d-contract`), the enemy's and its own: a casual match in its opening
/// Lull with one beside each core, which `get_view` lists to Easy's seat. The
/// operator refuses an answer it cannot read rather than guess at it, so while
/// it does not know the kind it refuses the whole Lull and seals nothing of
/// its own.
#[test]
fn easy_plans_with_a_sensor_spire_in_view() {
    easy_plans_with_one_in_view(pharmakos_sim::tables::StructureKind::SensorSpire);
}

/// **Easy plans its round with a Radio Mast in view** (M8's `mast0`), as with a
/// Sensor Spire.
#[test]
fn easy_plans_with_a_radio_mast_in_view() {
    easy_plans_with_one_in_view(pharmakos_sim::tables::StructureKind::RadioMast);
}

/// Easy plans its opening Lull with a `kind` beside each core, both of which
/// `get_view` lists to it.
fn easy_plans_with_one_in_view(kind: pharmakos_sim::tables::StructureKind) {
    use pharmakos_sim::math::fixed::Fx;
    let rules = rules_json();
    let config = pharmakos_sim::world::WorldConfig {
        match_seed: 0xca5c_aded,
        seats: 2,
        rules: RulesTable::from_canonical_json(&rules).expect("a rules table"),
        match_settings: pharmakos_sim::runner::MatchSettings {
            segment_lengths_ms: vec![180_000],
            round_limit: 3,
            first_round: None,
        },
    };
    let seats = [SeatId::new(0), SeatId::new(1)];
    let mut world = pharmakos_sim::world::World::new(&config).expect("the world generates");
    for seat in seats {
        let row = world
            .beacons()
            .row_of_ordinal(seat, 0)
            .expect("the seat's core");
        let core =
            pharmakos_sim::tables::BeaconId::new(*world.beacons().ids().get(row).expect("an id"));
        let at = *world.beacons().positions().get(row).expect("a place");
        world
            .raise_structure(
                seat,
                core,
                kind,
                [at[0].saturating_add(Fx::from_voxels(1)), at[1], at[2]],
            )
            .expect("room for the building");
    }
    let bytes = pharmakos_sim::snapshot::Snapshot::capture(&world)
        .expect("a world between ticks")
        .to_bytes()
        .expect("it encodes");
    let mut host = Host::open(&config, Some(root().join(LIBRARY_PATH))).expect("a match");
    host.resume(&bytes).expect("the world resumes");
    let mut surface = Surface::new(
        "building-in-view",
        0xca5c_aded,
        RulesTable::from_canonical_json(&rules).expect("a rules table"),
        FogPolicy::casual(),
        &seats,
    )
    .expect("a surface");
    surface.attach(host).expect("attached");
    surface.open_lull().expect("the opening Lull");
    let token = seat_token(&mut surface, 1);

    let mut cursor = String::new();
    let mut seen = Vec::new();
    loop {
        let page = answered(
            &mut surface,
            &token,
            "get_view",
            Json::Object(vec![(String::from("cursor"), Json::String(cursor.clone()))]),
        );
        if let Some(Json::Array(entities)) = page.get("entities") {
            seen.extend(
                entities
                    .iter()
                    .filter(|entity| text_of(entity, "subtype") == kind.blueprint_id())
                    .map(|entity| text_of(entity, "owner")),
            );
        }
        match page.get("next_cursor") {
            Some(Json::String(next)) if !next.is_empty() && *next != cursor && seen.len() < 2 => {
                cursor.clone_from(next);
            }
            _ => break,
        }
    }
    seen.sort();
    assert_eq!(seen, ["seat.0", "seat.1"], "both in Easy's view");

    let mut easy = pharmakos_operator::Easy::new(&rules).expect("the rules text reads");
    let memo = memo_of(&mut easy, &mut surface, &token);
    assert!(!memo.is_empty());
}

// ---------------------------------------------------------------------------
// The round Easy is first told of an enemy Stake (M7's `sense3-scouts`)
// ---------------------------------------------------------------------------

/// What one hosted match of Easy against a sealed playbook told Easy's seat.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Told {
    /// Easy's live scouts as each Lull opens, round 1's first.
    scouts: Vec<u32>,
    /// The first round whose recap lists an enemy Stake to Easy's seat, or
    /// `None` when the match ends first.
    first_stake: Option<u32>,
    /// The rounds played.
    rounds: u32,
}

/// Easy's live scouts, off the hosted world.
fn live_scouts(surface: &Surface, seat: u8) -> u32 {
    let units = surface.host().expect("hosted").world().units();
    let count = units
        .kinds()
        .iter()
        .zip(units.seats())
        .zip(units.hit_points())
        .filter(|((kind, owner), hp)| {
            **kind == pharmakos_sim::tables::UnitKind::Scout.id() && **owner == seat && hp.raw() > 0
        })
        .count();
    u32::try_from(count).expect("a count of scouts")
}

/// A seat's own token, minted as a program at that seat holds one.
fn seat_token(surface: &mut Surface, seat: u8) -> Token {
    let tick = surface.time().tick;
    let held = surface.match_id().to_owned();
    let (token, handle) = surface
        .tokens()
        .mint(
            Subject::Seat(SeatId::new(seat)),
            &held,
            ScopeSet::of(&[Scope::Observe, Scope::Plan, Scope::PlanSubmit, Scope::Docs]),
            tick,
        )
        .expect("minted");
    surface.register_in_process(
        handle,
        InProcess {
            limits: IN_PROCESS_LIMITS,
            scratch_view: false,
        },
    );
    token
}

/// One answered call through a seat's token, with the production vision.
fn answered(surface: &mut Surface, token: &Token, method: &str, asked: Json) -> Json {
    let vision = SphereVision::of(surface.host().expect("hosted").world());
    let response = surface.call(
        Some(token),
        &Request {
            id: Json::Number(String::from("1")),
            method: method.to_owned(),
            params: asked,
        },
        &vision,
    );
    result(&response, method)
}

/// Whether `list_beacons` names a Stake of another seat to `seat`: what Easy
/// itself reads.
fn lists_an_enemy_stake(surface: &mut Surface, token: &Token, seat: u8) -> bool {
    let mut cursor = String::new();
    loop {
        let page = answered(
            surface,
            token,
            "list_beacons",
            Json::Object(vec![(String::from("cursor"), Json::String(cursor))]),
        );
        let Some(Json::Array(rows)) = page.get("beacons") else {
            panic!("a page of beacons: {page:?}");
        };
        if rows
            .iter()
            .any(|row| text_of(row, "owner") != format!("seat.{seat}"))
        {
            return true;
        }
        cursor = match page.get("next_cursor") {
            Some(Json::String(next)) if !next.is_empty() => next.clone(),
            _ => return false,
        };
    }
}

/// Play `playbook`, sealed again every round on `arm_seat`, against Easy on
/// the other seat of a two-seat match on `seed`, under the rules table's own
/// 3 / 5 / 8 ladder to the default six rounds: a match as the nightly plays
/// it.
fn told_by_round(playbook: &str, seed: u64, arm_seat: u8) -> Told {
    let easy_seat = 1_u8.checked_sub(arm_seat).expect("two seats");
    let rules = rules_json();
    let host = Host::open_from(
        &rules,
        seed,
        2,
        &Settings {
            segment_lengths_ms: Vec::new(),
            round_limit: 6,
            first_round: None,
        },
        Some(root().join(LIBRARY_PATH)),
    )
    .expect("a match");
    let seats = [SeatId::new(0), SeatId::new(1)];
    let mut surface = Surface::new(
        &format!("told-{seed:x}-{arm_seat}"),
        seed,
        RulesTable::from_canonical_json(&rules).expect("a rules table"),
        FogPolicy::fogged(),
        &seats,
    )
    .expect("a surface");
    surface.attach(host).expect("attached");
    surface.open_lull().expect("the opening Lull");
    let mut factory = EasyOperators::new(&rules).expect("the operator reads the rules text");
    let mut built_in =
        InProcessSeats::open(&mut surface, &seats, Some(arm_seat), &mut factory).expect("Easy");
    let arm = seat_token(&mut surface, arm_seat);
    let easy = seat_token(&mut surface, easy_seat);
    let mut told = Told {
        scouts: Vec::new(),
        first_stake: None,
        rounds: 0,
    };
    for round in 1..=6_u32 {
        told.scouts.push(live_scouts(&surface, easy_seat));
        built_in.plan(&mut surface);
        let submitted = answered(
            &mut surface,
            &arm,
            "submit_plan",
            Json::Object(vec![(
                String::from("playbook_jsonc"),
                Json::String(playbook.to_owned()),
            )]),
        );
        assert_eq!(submitted.get("accepted"), Some(&Json::Bool(true)));
        assert!(surface.begin_push().expect("the Push opens"));
        while let Some(report) = surface.step().expect("a tick") {
            if report.segment_ended {
                break;
            }
        }
        told.rounds = round;
        if told.first_stake.is_none() && lists_an_enemy_stake(&mut surface, &easy, easy_seat) {
            told.first_stake = Some(round);
        }
        surface.end_recap().expect("the recap closes");
        if surface.host().expect("hosted").runner().outcome().is_some() {
            break;
        }
        surface.open_lull().expect("the next Lull");
    }
    told
}

/// The round in which Easy's seat is first told of an enemy Stake, pinned as
/// found on the nightly fixture's two seeds (`docs/design/m7-plan.md`, section
/// 3, `sense3-scouts`): Easy against the fixture's playbook, seated as the
/// nightly seats them, over the ladder's six rounds in place of the fixture's
/// two short ones, so there is a round to be told in. A scout's news is told
/// only when the scout is home with it, so the round is the walk's, and a
/// change to the scouts, the map or Easy's order of play moves it. A named
/// expectation, never a floor: the pull request that moves it says why.
///
/// `sense3-scouts` itself did not move these two rounds: Easy as it was, with
/// its scouts' card in its pool, was told in the same ones. What holds that
/// lane's change here is the second check, that the scouts stand as round 2
/// opens; they stood only as round 3 opened before it, on both seeds.
#[test]
fn easy_is_first_told_of_an_enemy_stake_in_the_round_pinned() {
    let playbook =
        std::fs::read_to_string(root().join("scenarios/nightly/placeholder.playbook.jsonc"))
            .expect("the fixture's playbook");
    let first = told_by_round(&playbook, 0x0102_0304_0506_0708, 0);
    let second = told_by_round(&playbook, 0xca5c_aded, 1);
    eprintln!("0x0102030405060708, Easy on seat 1: {first:?}");
    eprintln!("0x00000000ca5caded, Easy on seat 0: {second:?}");
    assert_eq!((first.first_stake, second.first_stake), TOLD);
    for told in [&first, &second] {
        assert!(
            told.scouts.get(1).is_some_and(|out| *out > 0),
            "the scouts sent in round 1 stand as round 2 opens: {told:?}"
        );
    }
}

/// [`easy_is_first_told_of_an_enemy_stake_in_the_round_pinned`]'s rounds, by
/// seed: round 3 on `0x0102030405060708` (4 until M7's `sense1c-walk`, from
/// which units walk by the ground their seat knows, and 5 until its
/// `sense1c-reads`, from which a scout scans the cell it walks to soonest), and
/// on `0x00000000ca5caded`, the fixture file's own seed, no round of the six.
/// Easy's two scouts live to the last Lull on both.
const TOLD: (Option<u32>, Option<u32>) = (Some(3), None);

/// Easy's memo ([`pharmakos_operator::easy::Played::why`]) in a Lull that
/// opens with scouts of its own still out, as a golden
/// (`tests/golden/operator/memo/scouts-out/`): a two-seat match on
/// `0x0102030405060708` under the rules table's own ladder, Easy on seat 1 and
/// nothing sealed on seat 0, in round 2. Easy raised its Survey post in round
/// 1 and no cable joins it to the core yet, so the scouts homed there have
/// told the seat nothing.
///
/// Beside the golden's bytes this holds what the sentence rests on: the memo
/// ends with the briefing's own count and time and says no other word of a
/// scout; and the same Lull asked again answers the same memo.
#[test]
fn easys_memo_names_its_scouts_still_out() {
    let rules = rules_json();
    let host = Host::open_from(
        &rules,
        0x0102_0304_0506_0708,
        2,
        &Settings {
            segment_lengths_ms: Vec::new(),
            round_limit: 6,
            first_round: None,
        },
        Some(root().join(LIBRARY_PATH)),
    )
    .expect("a match");
    let seats = [SeatId::new(0), SeatId::new(1)];
    let mut surface = Surface::new(
        "memo-scouts-out",
        0x0102_0304_0506_0708,
        RulesTable::from_canonical_json(&rules).expect("a rules table"),
        FogPolicy::fogged(),
        &seats,
    )
    .expect("a surface");
    surface.attach(host).expect("attached");
    surface.open_lull().expect("the opening Lull");
    let token = seat_token(&mut surface, 1);
    let mut easy = pharmakos_operator::Easy::new(&rules).expect("the rules text reads");
    let first = memo_of(&mut easy, &mut surface, &token);
    assert!(
        !first.contains("has not reported") && !first.contains("have not reported"),
        "nobody is out before the first Push: {first}"
    );
    assert!(surface.begin_push().expect("the Push opens"));
    while let Some(report) = surface.step().expect("a tick") {
        if report.segment_ended {
            break;
        }
    }
    surface.end_recap().expect("the recap closes");
    surface.open_lull().expect("round 2's Lull");

    let briefing = answered(&mut surface, &token, "get_briefing", params("{}"));
    let Some(Json::Array(rows)) = briefing.get("units_out") else {
        panic!("scouts out as round 2 opens: {briefing:?}");
    };
    let scouts: Vec<(u32, u32)> = rows
        .iter()
        .filter(|row| text_of(row, "subtype") == "scout")
        .map(|row| (whole(row, "count"), whole(row, "longest_out_ms")))
        .collect();
    let [(count, longest_ms)] = scouts.as_slice() else {
        panic!("one Stake's scouts out: {rows:?}");
    };
    assert_eq!(*count, live_scouts(&surface, 1), "every one it has");
    let gone = longest_ms.div_euclid(1_000);

    let memo = memo_of(&mut easy, &mut surface, &token);
    let said = format!("{count} scouts are out and have not reported, the first gone {gone} s.");
    assert!(memo.ends_with(&said), "{said}: {memo}");
    assert_eq!(
        memo.matches("scout").count(),
        1,
        "nothing more of them: {memo}"
    );
    assert_eq!(
        memo_of(&mut easy, &mut surface, &token),
        memo,
        "asked again"
    );

    let case = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .parent()
        .expect("CARGO_TARGET_TMPDIR has a parent")
        .join("golden/operator/memo/scouts-out");
    std::fs::create_dir_all(&case).expect("the golden folder");
    std::fs::write(case.join("actual.why.txt"), format!("{memo}\n")).expect("the fresh golden");
}

/// Easy plays its round with gunfire heard in its view (M8's `ears3`): it reads nothing of
/// it, seals a playbook of its own as ever, and says no word of it. Three seats, two of
/// them fighting in the middle of the map within hearing of a Stake of Easy's.
#[test]
fn easy_plans_with_patches_in_view() {
    const SEED: u64 = 0x0000_0000_ca5c_aded;
    let rules = rules_json();
    let open = || {
        let settings = Settings {
            segment_lengths_ms: vec![20_000],
            round_limit: 6,
            first_round: None,
        };
        let library = Some(root().join(LIBRARY_PATH));
        Host::open_from(&rules, SEED, 3, &settings, library).expect("a match")
    };
    let mut world = open().world().clone();
    a_fight_within_hearing(&mut world);
    let bytes = pharmakos_sim::snapshot::Snapshot::capture(&world)
        .expect("a world between ticks")
        .to_bytes()
        .expect("it encodes");
    let mut host = open();
    host.resume(&bytes).expect("the edited snapshot resumes");
    let mut surface = Surface::new(
        "easy-hears",
        SEED,
        RulesTable::from_canonical_json(&rules).expect("a rules table"),
        FogPolicy::fogged(),
        &[SeatId::new(0), SeatId::new(1), SeatId::new(2)],
    )
    .expect("a surface");
    surface.attach(host).expect("attached");
    surface.open_lull().expect("the opening Lull");
    let token = seat_token(&mut surface, 1);
    assert!(surface.begin_push().expect("the Push opens"));
    while let Some(report) = surface.step().expect("a tick") {
        if report.segment_ended {
            break;
        }
    }
    surface.end_recap().expect("the recap closes");
    surface.open_lull().expect("round 2's Lull");

    let mut cursor = String::new();
    let heard = loop {
        let asked = params(&format!(r#"{{"cursor":"{cursor}"}}"#));
        let page = answered(&mut surface, &token, "get_view", asked);
        if page.get("complete") == Some(&Json::Bool(true)) {
            break page.get("heard").cloned();
        }
        cursor = text_of(&page, "next_cursor");
    };
    assert!(
        matches!(&heard, Some(Json::Array(rows)) if !rows.is_empty()),
        "a patch is in its view: {heard:?}"
    );
    let mut easy = pharmakos_operator::Easy::new(&rules).expect("the rules text reads");
    let memo = memo_of(&mut easy, &mut surface, &token);
    assert!(!memo.to_lowercase().contains("gunfire"), "{memo}");
}

/// Seat 0's raider beside seat 2's Stake, and a Stake of seat 1's cabled to its core some
/// 40 voxels off.
fn a_fight_within_hearing(world: &mut pharmakos_sim::world::World) {
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::{BeaconId, Common, PRIORITY_NORMAL, UnitKind};
    let mut stake = |seat: u8, at: [i32; 2], writ, roe| {
        let at = world.standing_point([at[0], at[1], 0]);
        let id = world
            .place_beacon_directly(SeatId::new(seat), at, writ, PRIORITY_NORMAL)
            .expect("a Stake");
        let common = Common {
            roe,
            retreat_hp_pct: 0,
        };
        world.set_common(id, common);
        id
    };
    // `MandateSettings.Roe`: 3 fires at will, 1 holds its fire.
    let gun_home = stake(0, [189, 192], MandateKind::Defend, 3);
    stake(2, [198, 192], MandateKind::Defend, 1);
    let post = stake(1, [152, 192], MandateKind::Survey, 1);
    let at = world.standing_point([191, 192, 0]);
    world
        .field_unit(SeatId::new(0), gun_home, UnitKind::Raider, at)
        .expect("a raider");
    let row = world
        .beacons()
        .row_of_ordinal(SeatId::new(1), 0)
        .expect("a core");
    let core = BeaconId::new(*world.beacons().ids().get(row).expect("an id"));
    assert!(world.lay_cable_directly(SeatId::new(1), core, post));
    world
        .step(&mut pharmakos_sim::encoding::Enc::default())
        .expect("a tick");
}

/// Easy's round at `token`'s seat, played over the hosted Lull, and its memo.
fn memo_of(easy: &mut pharmakos_operator::Easy, surface: &mut Surface, token: &Token) -> String {
    let vision = SphereVision::of(surface.host().expect("hosted").world());
    let mut bridged = |method: &str, asked: Json| {
        surface.call(
            Some(token),
            &Request {
                id: Json::Number(String::from("1")),
                method: method.to_owned(),
                params: asked,
            },
            &vision,
        )
    };
    let played = easy.play(1, &mut bridged);
    assert_eq!(played.refused, None, "the round is read");
    assert_eq!(
        played.submitted,
        pharmakos_operator::Submitted::Own,
        "{}",
        played.why
    );
    played.why
}

/// A whole number of a row's.
fn whole(row: &Json, key: &str) -> u32 {
    match row.get(key) {
        Some(Json::Number(lexeme)) => lexeme.parse().expect("a whole number"),
        other => panic!("{key} is a whole number, not {other:?}"),
    }
}

/// The nightly's twenty seeds, each arm against Easy: Easy's scouts out as
/// each Lull opens and the round it is first told of an enemy Stake, printed
/// for a pull request that measures them. A check run by hand, development
/// evidence and never a gate: `cargo xtask checked-test --package
/// pharmakos-gamectl --test operator_host --ignored --nocapture`.
#[test]
#[ignore = "a measurement over the nightly's seeds: sixty matches, run by hand"]
fn the_nightly_seeds_told_rounds() {
    let seeds: Vec<u64> = std::fs::read_to_string(root().join("scenarios/nightly/seeds.txt"))
        .expect("the nightly's seeds")
        .lines()
        .filter_map(|line| line.trim().strip_prefix("0x"))
        .map(|hex| u64::from_str_radix(hex, 16).expect("a seed"))
        .collect();
    std::thread::scope(|scope| {
        for arm in ["rusher", "turtle", "hunter"] {
            let seeds = &seeds;
            scope.spawn(move || {
                let playbook = std::fs::read_to_string(
                    root().join(format!("scenarios/nightly/{arm}.playbook.jsonc")),
                )
                .expect("the arm's playbook");
                for (at, seed) in seeds.iter().enumerate() {
                    // The nightly's own seating: the arm on seat 0 for the
                    // first seed, on seat 1 for the next, and so on.
                    let arm_seat = u8::from(at % 2 == 1);
                    let told = told_by_round(&playbook, *seed, arm_seat);
                    eprintln!("{arm}\t{seed:#018x}\t{told:?}");
                }
            });
        }
    });
}
