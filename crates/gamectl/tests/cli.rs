// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The command line itself: what it accepts, what it refuses, and what it
//! exits with.
//!
//! The skeleton plan's T15 acceptance line ends "exit codes documented", and a
//! documented exit code that nothing asserts is a promise. Every code in
//! [`Exit::ALL`] is produced by a case below, so the table, the help text, the
//! generated reference and the behaviour are one thing rather than four.
//!
//! Everything but one test runs **in process**: `pharmakos_gamectl::run` takes
//! an argument list and gives back what would have been printed and what would
//! have been exited with. No subprocess, no captured pipe, and therefore
//! nothing to be flaky about. The one is
//! `only_a_host_started_with_the_flag_has_the_test_switch`: what it asks is what
//! the process it starts will serve.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

use pharmakos_gamectl::cli::{COMMANDS, OPTIONS};
use pharmakos_gamectl::exit::Exit;
use pharmakos_gamectl::{Outcome, run};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap_or_else(|| panic!("crates/gamectl sits two levels below the workspace root"))
        .to_path_buf()
}

fn gamectl(args: &[&str]) -> Outcome {
    run(args.iter().map(|arg| (*arg).to_owned()), &root())
}

#[test]
fn the_help_lists_every_command_the_parser_accepts() {
    // `lexopt` generates no help (item 105 (3)), so nothing but this test
    // would notice the hand-written one going stale.
    let help = gamectl(&["--help"]);
    assert_eq!(help.code, Exit::Ok);
    for command in COMMANDS {
        assert!(
            help.out.contains(command.usage),
            "`{}` is a command and the help does not mention it",
            command.usage
        );
    }
    for (code, meaning) in Exit::ALL {
        assert!(
            help.out.contains(meaning),
            "exit code {} is documented in Exit::ALL and not in the help",
            code.code()
        );
    }
}

/// Every flag the parser accepts appears in the help **and** in the generated
/// reference.
///
/// A review found `--depth` in neither: parsed at `src/cli.rs`, exercised by
/// `tests/verify.rs`, and documented nowhere — so somebody reading `--help`
/// could not learn that a QUICK pass exists. The options are a table now, and
/// the check runs over the table rather than over a list written here, so a
/// flag added without a row fails `the_parser_accepts_exactly_the_flags_in_the_table`
/// below instead of passing quietly.
#[test]
fn the_help_and_the_reference_list_every_option() {
    let help = gamectl(&["--help"]);
    assert_eq!(help.code, Exit::Ok);
    let docs = gamectl(&["docs"]);
    assert_eq!(docs.code, Exit::Ok, "{}", docs.err);
    for option in OPTIONS {
        assert!(
            help.out.contains(option.flag),
            "`{}` is an option and the help does not mention it",
            option.flag
        );
        assert!(
            docs.out.contains(option.flag),
            "`{}` is an option and `gamectl docs` does not mention it",
            option.flag
        );
    }
    assert!(
        help.out.contains("--depth"),
        "the flag the review found missing, named on purpose so that removing the table's row \
         does not quietly remove the check with it"
    );
}

/// The table is the whole of what the parser accepts.
///
/// Read off the parser's own source text, which is the only way to catch the
/// failure this is for: a `Long("…")` arm added without a row in [`OPTIONS`]
/// is a flag the help cannot know about. `tests/confinement.rs` checks this
/// crate the same way and for the same reason.
#[test]
fn the_parser_accepts_exactly_the_flags_in_the_table() {
    let source = std::fs::read_to_string(
        root()
            .join("crates")
            .join("gamectl")
            .join("src")
            .join("cli.rs"),
    )
    .expect("the parser's source");
    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        let Some(rest) = trimmed.split("Long(\"").nth(1) else {
            continue;
        };
        let Some(name) = rest.split('"').next() else {
            continue;
        };
        let flag = format!("--{name}");
        assert!(
            OPTIONS.iter().any(|option| option.flag == flag),
            "the parser matches `{flag}` and the options table has no row for it, so neither the \
             help nor `gamectl docs` says it exists"
        );
    }
}

/// A flag is refused by a command that does not read it, rather than ignored.
#[test]
fn an_option_given_to_the_wrong_command_is_a_usage_error() {
    // Measured before the fix, all exiting 0 having done nothing: the flag was
    // parsed globally and read by one command each.
    for args in [
        &["docs", "--depth", "quick"][..],
        &[
            "verify",
            "--part",
            "step",
            "examples/playbooks/expand_east.jsonc",
        ],
        &["seat", "--depth", "quick", "doctor"],
        &["scenario", "--part", "step", "run", "a.scenario.jsonc"],
        // The nightly harness's four (S2's `night`) are `scenario run`'s alone.
        &[
            "verify",
            "--seeds",
            "s.txt",
            "examples/playbooks/expand_east.jsonc",
        ],
        &["docs", "--operator", "easy"],
        &["schema", "--format", "json"],
        &["seat", "--out", "r.json", "doctor"],
        // The Push view's test switch is the lobby's host's alone.
        &["docs", "--unreported-view"],
        &["match", "--unreported-view", "serve"],
    ] {
        let outcome = gamectl(args);
        assert_eq!(outcome.code, Exit::Usage, "{args:?}: {}", outcome.out);
        assert!(
            outcome.err.contains("does nothing here"),
            "{args:?}: the refusal has to say why: {}",
            outcome.err
        );
    }
    // And each still reaches the command that does read it.
    assert_eq!(gamectl(&["schema", "--part", "step"]).code, Exit::Ok);
    assert_eq!(
        gamectl(&[
            "verify",
            "--depth",
            "quick",
            "examples/playbooks/expand_east.jsonc"
        ])
        .code,
        Exit::Ok
    );
}

/// `gamectl host` has the Push view's test switch only when it is started with
/// `--unreported-view` (M7's `sense2-push`), asked of the process itself: the
/// lobby's call that turns it is served by one started with the flag, and
/// refused `NOT_FOUND` by one started without. Neither writes a token to its
/// standard error.
#[test]
fn only_a_host_started_with_the_flag_has_the_test_switch() {
    use pharmakos_gateway::serve::{Announce, Config, ConfigLine};
    use std::io::{BufRead as _, Read as _, Write as _};
    let home = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("cli-test-switch-{}", std::process::id()));
    let variable = if cfg!(target_os = "windows") {
        "LOCALAPPDATA"
    } else if cfg!(target_os = "macos") {
        "HOME"
    } else {
        "XDG_DATA_HOME"
    };
    std::fs::create_dir_all(&home).expect("a scratch folder");
    for flag in [None, Some("--unreported-view")] {
        let line = ConfigLine {
            config: Config {
                match_id: format!("m-sense2-switch-{}", u8::from(flag.is_some())),
                seed: 7,
                seats: 2,
                human_seat: Some(0),
                segment_lengths_ms: vec![1_000],
                round_limit: 1,
                preset: pharmakos_gateway::probation::Preset::Custom,
                first_round: None,
                doctrines: Vec::new(),
            },
            resume: false,
        }
        .render();
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_gamectl"))
            .arg("host")
            .args(flag)
            .current_dir(root())
            .env(variable, &home)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("gamectl starts");
        let mut stdin = child.stdin.take().expect("its standard input");
        stdin.write_all(line.as_bytes()).expect("the config line");
        stdin.flush().expect("sent");
        let mut announced = String::new();
        std::io::BufReader::new(child.stdout.take().expect("its standard output"))
            .read_line(&mut announced)
            .expect("an announce line");
        let announce = Announce::parse(&announced).expect("an announce line");

        // One call as the lobby, by hand: the upgrade, then one masked frame
        // (a mask of zeros is one) short enough for a one-byte length.
        let mut stream =
            std::net::TcpStream::connect(("127.0.0.1", announce.port)).expect("a connection");
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(20)))
            .expect("a read timeout");
        let upgrade = format!(
            "GET /seat HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\n\
             Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Version: 13\r\nAuthorization: Bearer {}\r\n\r\n",
            announce.port, announce.admin_token
        );
        stream.write_all(upgrade.as_bytes()).expect("the upgrade");
        let call =
            r#"{"jsonrpc":"2.0","id":1,"method":"set_unreported_view","params":{"on":true}}"#;
        let mut frame = vec![0x81, 0x80 | u8::try_from(call.len()).expect("a short call")];
        assert!(call.len() < 126);
        frame.extend_from_slice(&[0; 4]);
        frame.extend_from_slice(call.as_bytes());
        stream.write_all(&frame).expect("the call");
        // Read until the answer says which of the two it is.
        let mut read = Vec::new();
        let answer = loop {
            let mut chunk = [0_u8; 4096];
            let got = stream.read(&mut chunk).expect("an answer");
            assert!(got > 0, "the host closed the connection");
            read.extend_from_slice(chunk.get(..got).expect("what was read"));
            let text = String::from_utf8_lossy(&read).into_owned();
            if text.contains("\"result\"") || text.contains("\"data\"") {
                break text;
            }
        };
        drop(stream);
        drop(stdin);
        let output = child.wait_with_output().expect("gamectl ends");
        let stderr = String::from_utf8_lossy(&output.stderr);
        if flag.is_some() {
            assert!(answer.contains("\"result\""), "{answer}");
        } else {
            assert!(answer.contains("NOT_FOUND"), "{answer}");
        }
        for token in [Some(&announce.admin_token), announce.seat_token.as_ref()] {
            let token = token.expect("both tokens are announced");
            assert!(!stderr.contains(token.as_str()), "a token on the console");
            assert!(!answer.contains(token.as_str()), "a token in an answer");
        }
    }
    std::fs::remove_dir_all(&home).expect("the scratch folder is removed");
}

#[test]
fn there_is_no_connect_and_the_refusal_says_which_version_it_belongs_to() {
    // AGENTS.md section 11. A flag that looked like one would be a promise
    // this build does not keep.
    let outcome = gamectl(&["connect"]);
    assert_eq!(outcome.code, Exit::Usage);
    assert!(outcome.err.contains("v1.1"), "{}", outcome.err);
    // The help says there is no `connect` — which is not the same as listing
    // one. The commands section must not carry a row for it.
    let help = gamectl(&["--help"]).out;
    assert!(
        help.contains("There is no `connect`"),
        "the help says so out loud, because somebody looking for it should be told rather than \
         left to infer it from an absence"
    );
    assert!(
        !COMMANDS.iter().any(|command| command.name == "connect"),
        "and the command table has no row for it"
    );
}

/// Every documented exit code, produced by something.
#[test]
fn every_documented_exit_code_is_reachable() {
    let cases: &[(Exit, &[&str])] = &[
        (Exit::Ok, &["--version"]),
        (Exit::Usage, &["fly"]),
        (Exit::Input, &["verify", "no/such/playbook.jsonc"]),
        (
            Exit::Failed,
            &[
                "verify",
                "crates/verifier/tests/cases/e0102_empty_route.json",
            ],
        ),
    ];
    for (expected, args) in cases {
        let outcome = gamectl(args);
        assert_eq!(outcome.code, *expected, "{args:?}: {}", outcome.err);
    }
    // `Exit::Internal` has no case here on purpose: every way to reach it is a
    // build that disagrees with its own generated tree, which cannot be
    // arranged from a command line without breaking the build first. It is
    // covered by `every_code_is_listed_once_and_in_order` in `exit.rs` and by
    // the error paths that return it being the only ones that can.
    assert!(
        Exit::ALL.iter().any(|(code, _)| *code == Exit::Internal),
        "and it is still documented"
    );
}

#[test]
fn a_refusal_goes_to_standard_error_and_leaves_standard_output_empty() {
    // So that `gamectl schema > file` never writes half a schema and an error
    // message into the same file.
    for args in [&["fly"][..], &["verify"], &["scenario", "run"]] {
        let outcome = gamectl(args);
        assert_ne!(outcome.code, Exit::Ok, "{args:?}");
        assert!(outcome.out.is_empty(), "{args:?} wrote to stdout");
        assert!(outcome.err.ends_with('\n'), "{args:?}");
    }
}

#[test]
fn the_scenario_help_probe_xtask_uses_exits_zero() {
    // `xtask/src/main.rs`'s `step_scenario` decides whether the runner exists
    // by running exactly this and taking a zero status as yes. If it stops
    // exiting zero the step turns itself off in silence, which is the one
    // failure mode the whole harness is built against.
    let outcome = gamectl(&["scenario", "--help"]);
    assert_eq!(
        outcome.code,
        Exit::Ok,
        "xtask's scenario step probes `gamectl scenario --help` and reads a non-zero status as \
         `no runner yet`"
    );
}

#[test]
fn schema_prints_the_same_document_get_schema_serves() {
    // Spec section 12: "get_schema and the gamectl docs output are generated
    // from the schema so they can't drift". This is the `gamectl` half of that
    // sentence, against the golden T13 committed for the gateway's half.
    let outcome = gamectl(&["schema"]);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.err);
    let committed =
        std::fs::read_to_string(root().join("tests/golden/schema/get_schema/expected.json"))
            .expect("T13 committed get_schema's golden");
    assert_eq!(
        outcome.out,
        committed.replace("\r\n", "\n"),
        "`gamectl schema` and `get_schema` have drifted apart, which means one of them is \
         building its answer rather than serving the generated artefact"
    );
    // And a part that does not exist is the operand's fault, not the build's —
    // in **both** of the ways the gateway says so. A review measured
    // `--part Step` exiting 4, which `exit.rs` documents as "this build is
    // inconsistent with itself; nothing the caller did caused it": the
    // gateway answers `NOT_FOUND` for a well-formed unknown name and
    // `INVALID_ARGUMENT` for one that is not a lower_snake_case name at all,
    // and only the first was mapped.
    for wrong in ["nonesuch", "Step", "gp.v1.Playbook", "../../etc", "step "] {
        let outcome = gamectl(&["schema", "--part", wrong]);
        assert_eq!(
            outcome.code,
            Exit::Usage,
            "`--part {wrong}` is a misspelled operand, not a broken build: {}",
            outcome.err
        );
    }
    assert_eq!(gamectl(&["schema", "--part", "step"]).code, Exit::Ok);
}

#[test]
fn seat_doctor_passes_in_a_checkout() {
    // T21's acceptance line is "gamectl seat doctor passes from inside the
    // extracted zip"; CI's `clean launch (<os>)` jobs run it there
    // (decisions-log item 117 (8)), and this is the checkout's side of it: a
    // doctor that could not pass here could not pass there either.
    let outcome = gamectl(&["seat", "doctor"]);
    assert_eq!(outcome.code, Exit::Ok, "{}", outcome.out);
    for check in [
        "rules table",
        "schema",
        "verifier",
        "plan-core",
        "loopback",
        "host a match",
    ] {
        assert!(
            outcome.out.contains(check),
            "no `{check}` line:\n{}",
            outcome.out
        );
    }
    assert!(!outcome.out.contains("FAIL"), "{}", outcome.out);
}

#[test]
fn seat_doctor_fails_loudly_when_the_installation_is_not_one() {
    // The check that matters: a doctor that passed outside a checkout would be
    // a doctor that checks nothing. `--root` pointed at a directory with no
    // rules table is the cheapest way to be somewhere that is not an
    // installation.
    let outcome = run(["--root", "crates", "seat", "doctor"], &root());
    assert_eq!(outcome.code, Exit::Failed);
    assert!(outcome.err.contains("FAIL"), "{}", outcome.err);
    assert!(
        outcome.err.contains("rules/rules.v1.json"),
        "the line has to name what is missing: {}",
        outcome.err
    );
}
