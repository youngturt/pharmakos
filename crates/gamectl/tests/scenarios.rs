// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every committed scenario, played.
//!
//! This file does two jobs, and the second is the one that is easy to miss.
//!
//! 1. **It is the acceptance test.** AGENTS.md §10 item 4: "headless scenario
//!    runs pass on assertions over events *and* hashes, not just 'it didn't
//!    crash'." Every file under `scenarios/` is played here and every assertion
//!    in it is checked, which is the same work `cargo xtask ci`'s `scenario`
//!    step does by shelling the binary — done here as well so that a developer
//!    running `cargo test` finds a broken scenario without waiting for the last
//!    step of the suite.
//!
//! 2. **It is the producer of the fresh output the `golden` step compares.**
//!    `tests/golden/README.md` rule 1: a missing fresh output is a failure, not
//!    a skip. The `golden` step runs *before* the `scenario` step, so a chain
//!    that only the binary produced would not exist yet when the comparison
//!    happens. Playing the scenarios here writes every
//!    `<target>/golden/scenarios/<name>/actual.hashes.txt` during `cargo test`,
//!    where the comparison can see it.
//!
//! `expand-east-segment`'s chain has a second producer, `crates/sim/tests/
//! scenario.rs`, which drives the sim directly. **That is the point rather than
//! a duplication**: the two write the same bytes to the same path, so the day
//! the gateway-hosted path and the direct path disagree, one of them overwrites
//! the other and the `golden` step is red. Cargo runs test binaries one after
//! another, so there is no race to worry about — and `tests/parity.rs` makes
//! the same claim on purpose rather than by side effect.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

use pharmakos_gamectl::exit::Exit;
use pharmakos_gamectl::scenario::{self, SUFFIX};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Every committed scenario, named the way the command line names them.
///
/// Written out rather than discovered: `std::fs::read_dir` is a disallowed
/// method (`clippy.toml`) because directory order differs between ext4, NTFS
/// and APFS, and a list that feeds a golden run must not be platform-dependent.
/// `cargo xtask ci`'s `scenario` step walks the tree and sorts; this list is
/// the same set, and `the_committed_list_is_the_whole_set` checks it has not
/// fallen behind.
const SCENARIOS: &[&str] = &[
    AGAINST_EASY,
    THREE_ROUNDS,
    COMPLETING,
    REFUSING,
    ROUND_LIMIT_AUDIT,
    UNAFFORDABLE_DEPLOY,
    COVER_NEAREST_VENT,
    MINE_TO_DEPTH,
    BROWNOUT_BY_RECYCLE,
    BASE_KIT_AT_THE_CORE,
    TERRAFORM_LEVELS_A_FOOTPRINT,
    GUARDS_ESCORT_THE_COMMANDER,
    SURVEY_FINDS_THE_ENEMY,
    HUNT_THE_COMMANDER,
    RAID_ON_A_MORTAR,
    MORTAR_BREAKS_WALL,
    BREACH_AND_RAZE,
    RESONANCE_SPIRE,
    SPIRE_LOST,
    "scenarios/s3/toward-stepping-stone.scenario.jsonc",
    "scenarios/s3/enemy-known-rule.scenario.jsonc",
    "scenarios/s3/breach-at-a-corner.scenario.jsonc",
    "scenarios/s3/breach-at-a-slant.scenario.jsonc",
    SURVEY_KEEPS_A_CORE_FRESH,
    SEALED_REPLAY,
    A_SENTRY_AT_THE_CORE,
    BUILD_TARGET_ON_A_BEACON_COLUMN,
    BUILD_TARGET_OFF_THE_GROUND,
    RECYCLE_A_STRUCTURE,
    TURN_THE_SENTRY_TO_A_SIGHTING,
    A_HOUSE_AT_THE_CORE,
];

/// Turn a Sentry from a rule's visit (decisions-log item 250): a Sentry a
/// mandate switch left standing, with no Build target holding it, turned
/// toward an enemy unit the seat sights.
const TURN_THE_SENTRY_TO_A_SIGHTING: &str =
    "scenarios/s4/turn-the-sentry-to-a-sighting.scenario.jsonc";

/// Recycle a structure on site (decisions-log item 249): an Autocannon
/// raised, then recycled by its column, refunded and not rebuilt.
const RECYCLE_A_STRUCTURE: &str = "scenarios/s4/recycle-a-structure.scenario.jsonc";

/// A Build target stands on the ground (decisions-log item 247): a Sentry
/// written in the air and an Autocannon written in the rock, each bought on
/// its column's ground and raised whole.
const BUILD_TARGET_OFF_THE_GROUND: &str = "scenarios/s4/build-target-off-the-ground.scenario.jsonc";

/// One building per column (decisions-log item 246): a Build target on its own
/// beacon's column waits, told once as `build_target_blocked`, and is never
/// bought, levelled or paid for.
const BUILD_TARGET_ON_A_BEACON_COLUMN: &str =
    "scenarios/s4/build-target-on-a-beacon-column.scenario.jsonc";

/// S4's slice 1: a Sentry built, its rote installed and the Sentry turned,
/// through the playbook (decisions-log item 239).
const A_SENTRY_AT_THE_CORE: &str = "scenarios/s4/a-sentry-at-the-core.scenario.jsonc";

/// M5's `study0`: a Proving House raised, its Stake vouched and scanned, and
/// the Ledger's entry of its proof, through `submit_plan` (decisions-log item
/// 324), so the cross-OS guard compares the study table's hash block.
const A_HOUSE_AT_THE_CORE: &str = "scenarios/s4/a-house-at-the-core.scenario.jsonc";

/// A match played through the external seat, replayed from both seats' sealed
/// files to the chain the match itself wrote (decisions-log item 232).
const SEALED_REPLAY: &str = "scenarios/s4/sealed-replay.scenario.jsonc";

/// The scenario against the built-in operator: seat 1 is `builtin`, played by
/// Easy, and seat 0 builds a Generator on its vent (T18b; decisions-log item
/// 113 (6) and (8)). It is also the `builtin` seat's test: every committed
/// scenario is played by the test below, so it costs no second match.
const AGAINST_EASY: &str = "scenarios/skeleton/against-easy.scenario.jsonc";

/// The demo scenario: three rounds against Easy (T20; decisions-log item
/// 116 (6)(c)).
const THREE_ROUNDS: &str = "scenarios/skeleton/against-easy-three-rounds.scenario.jsonc";

/// The scenario whose route finishes (decisions-log item 103 (3)).
const COMPLETING: &str = "scenarios/skeleton/deploy-and-visit.scenario.jsonc";

/// The scenario that pins the interpreter refusing loudly (T11's).
const REFUSING: &str = "scenarios/skeleton/expand-east-segment.scenario.jsonc";

/// A match played to its round limit, whose winner the final audit names
/// (S1's `fixs`; register X-08).
const ROUND_LIMIT_AUDIT: &str = "scenarios/s1/round-limit-audit.scenario.jsonc";

/// A deploy the treasury cannot cover fails its step, and `on_fail` takes it
/// (S1's `fixs`; register X-12, decision 7).
const UNAFFORDABLE_DEPLOY: &str = "scenarios/s1/unaffordable-deploy.scenario.jsonc";

/// A carried "cover the nearest vent" on the golden seed: round 1 covers the
/// starting vent and builds on it, rounds 2 and 3 find no vent within reach
/// (S1's `tgt`; `docs/design/targeting.md`, "What the map means for it").
const COVER_NEAREST_VENT: &str = "scenarios/s1/cover-nearest-vent.scenario.jsonc";

/// The demo's F2 cured: seat 0 switches its core to Mine with `dig_max_depth`
/// 3 every round and works its starting seam below the rim, earning in every
/// round (S1's `mine`; register S1-38).
const MINE_TO_DEPTH: &str = "scenarios/s1/mine-to-depth.scenario.jsonc";

/// The demo's deficit, made on purpose: seat 0 loads its grid past the core's
/// surplus inside a Generator's headroom, then recycles the Generator's beacon
/// on site, and the brownout order sheds the low-priority load (S1's `grid`;
/// S1's plan, decision 18).
const BROWNOUT_BY_RECYCLE: &str = "scenarios/s1/brownout-by-recycle.scenario.jsonc";

/// The base kit and Build's S2 settings through the playbook door: an
/// autocannon and a wall box at seat 0's core (S2's `site`). It asserts the
/// base kit, not repair or salvage: the plan's mortar duel is evidenced
/// headless, by `crates/sim/tests/site.rs`' `a_mortar_duel_repairs_and_salvages`,
/// played twice and through a restore with its chain pinned.
const BASE_KIT_AT_THE_CORE: &str = "scenarios/s2/base-kit-at-the-core.scenario.jsonc";

/// S2's `dfnd`: a Defend beacon deployed with an `initial` Defend arm, its
/// picket fielded and walking the ring.
const GUARDS_ESCORT_THE_COMMANDER: &str = "scenarios/s2/guards-escort-the-commander.scenario.jsonc";

/// S2's `surv`: a Survey beacon's scout scans its probe area and finds the
/// enemy outpost beside it.
const SURVEY_FINDS_THE_ENEMY: &str = "scenarios/s2/survey-finds-the-enemy.scenario.jsonc";
/// S2's `atk`: an Attack beacon hunts the enemy commander that walks into
/// its sight, and kills it.
const HUNT_THE_COMMANDER: &str = "scenarios/s2/hunt-the-commander.scenario.jsonc";

/// S2's `atk`: an Attack beacon's raiders dive the mortar the other seat's
/// Build beacon built, and its guns kill them (`fire`'s staged
/// `a_raid_on_a_mortar`, through the playbook door).
const RAID_ON_A_MORTAR: &str = "scenarios/s2/raid-on-a-mortar.scenario.jsonc";

/// S2's `atk`: a breach asks its seat's mortar to shell the wall that seals
/// its way, which cracks and then breaks (`fire`'s staged
/// `a_mortar_breaks_a_wall`, through the playbook door).
const MORTAR_BREAKS_WALL: &str = "scenarios/s2/mortar-breaks-wall.scenario.jsonc";

/// S2's `atk`: a breach whose way reopens through a demolition charge's
/// cut, and the walled beacon razed.
const BREACH_AND_RAZE: &str = "scenarios/s2/breach-and-raze.scenario.jsonc";

/// S3's `lic`: the Resonance Spire's licence earned on Probation's seed, the
/// Spire queued at the core and a target built past the old sphere.
const RESONANCE_SPIRE: &str = "scenarios/s3/resonance-spire.scenario.jsonc";

/// S3's `lic`: a Spire raised at a stepping stone and razed by the other
/// seat's raid, the sphere back at its base that tick.
const SPIRE_LOST: &str = "scenarios/s3/spire-lost.scenario.jsonc";

/// Terraform through the playbook door: `FILL` levels a mortar's footprint
/// before it is bought (S2's `site`; decisions-log item 144 (5)). The crater
/// refill is evidenced headless, by `crates/sim/tests/site.rs`'
/// `a_mortar_duel_refills_its_craters`, played twice and through a restore
/// with its chain pinned.
const TERRAFORM_LEVELS_A_FOOTPRINT: &str =
    "scenarios/s2/terraform-levels-a-footprint.scenario.jsonc";

/// **The exact set of scenarios allowed to seal through the harness door.**
///
/// The door is unscoped in the runner — anything `submit_plan` explicitly
/// refuses takes it, with a `note` line and exit 0 — and a review is right
/// that a scenario acquiring it later would be invisible in CI, because
/// `xtask`'s `scenario` step reads the child's exit status and nothing else.
/// Scoping it properly means an opt-in key in the file, which
/// `xtask/src/scenario.rs` would have to know about, and `xtask` is a contract
/// path (AGENTS.md §5) — so it rides with the owner's ruling on the door.
///
/// This list is the interim that costs nothing: the door is pinned to the one
/// file that needs it, in a test that already plays every committed scenario.
/// A scenario that starts using it, or one that stops, turns `cargo test` red
/// with the reason in the message.
///
/// `cover-nearest-vent` was on it until the verifier's targeting lane (`tgtv`)
/// landed and accepted `covering` and `on`; `submit_plan` now takes the file,
/// so its entry came off.
///
/// S2's `atk` added two, each for a reason no client could avoid in a round
/// played from the opening Lull; one is left. `mortar-breaks-wall` recycles
/// the beacon it deploys, named `b_01`, which does not exist when the seat
/// seals (E0401). `hunt-the-commander`'s entry came off with S2's `vfy4`: its
/// target, the enemy commander with no seat named, now qualifies with no
/// sighting at the seal (W0708, the owner's ruling of 2026-10-27), so
/// `submit_plan` takes the file.
///
/// S3's `lic` adds two, each carrying one playbook through four rounds whose
/// later steps the seat's verifier rightly refuses in the rounds before they
/// can run: `resonance-spire` and `spire-lost` queue the Spire before the
/// licence is held (E0507), and `resonance-spire` writes a target past the
/// base sphere before the Spire grows it (E0416) and queues a second Spire
/// where one stands (E0513). The scenario format seals one file for every
/// round, and the codes in their notes are the proof the gateway's scope
/// carries the licence, the grown sphere and the Spire round by round.
///
/// M7's `sense1b` (decisions-log item 357) adds two for `mortar-breaks-wall`'s
/// reason: news travels on foot to a Stake cabled to the core, so
/// `survey-finds-the-enemy` and `survey-keeps-a-core-fresh` lay a cable from
/// the core to the Survey post they deploy, named `b_01`, which does not
/// exist when the seat seals (E0401).
const HARNESS_DOOR: &[&str] = &[
    REFUSING,
    MORTAR_BREAKS_WALL,
    RESONANCE_SPIRE,
    SPIRE_LOST,
    SURVEY_FINDS_THE_ENEMY,
    SURVEY_KEEPS_A_CORE_FRESH,
];

/// What a doctored copy is named.
///
/// **Not** [`SUFFIX`], and that is the whole point of the constant: a scratch
/// file that ended `.scenario.jsonc` would be collected by `cargo xtask ci`'s
/// `scenario` step, so one left behind by a test that panicked between writing
/// it and removing it would turn the next build red for a reason nobody could
/// find. The runner loads whatever path it is given, so the suffix costs
/// nothing. (The tests remove the file *before* they assert, for the same
/// reason.)
const SCRATCH: &str = ".doctored.jsonc";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap_or_else(|| panic!("crates/gamectl sits two levels below the workspace root"))
        .to_path_buf()
}

/// Where a doctored copy is written: the target directory, not the repository.
///
/// A review found these three tests writing into `scenarios/skeleton/` and
/// deleting the file afterwards. [`SCRATCH`] already kept the `scenario` step
/// away from a leftover, but nothing kept `reuse` away: a run that panicked
/// between the write and the remove would leave an untracked file with no SPDX
/// header in the tree, and `cargo xtask ci` runs `reuse` after `test` — so the
/// next build would go red on licensing for a reason unrelated to the change.
/// Outside the tree there is nothing to leave behind.
///
/// The runner joins an absolute operand as an absolute path, and every path
/// *inside* a scenario file is resolved against `--root` rather than against
/// the file, so a scenario plays identically from here.
fn scratch(name: &str) -> PathBuf {
    let dir = pharmakos_gamectl::target_dir()
        .expect("an integration test runs from a cargo target directory")
        .join("scratch")
        .join("scenarios");
    std::fs::create_dir_all(&dir)
        .unwrap_or_else(|error| panic!("creating {}: {error}", dir.display()));
    dir.join(format!("{name}{SCRATCH}"))
}

/// Where a doctored `hash_chain_equals` golden points: outside `tests/golden/`.
///
/// T20's review found two hazards in the chain tests (decisions-log item
/// 118 (4), T20's items 11 and 12). The moved-chain test checked a doctored
/// chain against the committed golden, so the runner wrote the doctored chain
/// to `<target>/golden/scenarios/deploy-and-visit/actual.hashes.txt`, the path
/// `every_committed_scenario_passes_on_its_events_and_its_hashes` writes in
/// parallel and the `golden` step reads afterwards; and the missing-chain case
/// pointed its golden at `tests/golden/scenarios/doctored-missing-chain/`, so its
/// fresh chain landed among the scenario kinds the cross-OS guard uploads and
/// compares, where it alone would satisfy "at least one scenario chain".
///
/// Both now load the scenario, repoint its chain assertion here, and call
/// `scenario::run::check` directly. `actual_for` answers `None` for a path
/// outside `tests/golden/`, so nothing is written under `<target>/golden/`; the
/// loader, which refuses such a path in a file, is not asked.
fn scratch_golden(name: &str) -> PathBuf {
    let dir = pharmakos_gamectl::target_dir()
        .expect("an integration test runs from a cargo target directory")
        .join("scratch")
        .join("scenarios");
    std::fs::create_dir_all(&dir)
        .unwrap_or_else(|error| panic!("creating {}: {error}", dir.display()));
    dir.join(format!("{name}.hashes.txt"))
}

/// The scenario at `source`, loaded, with its one chain assertion pointed at
/// `golden`.
fn with_chain_golden(source: &str, golden: &Path) -> scenario::Scenario {
    let mut loaded = scenario::load(&root(), Path::new(source)).expect("a valid scenario");
    let mut repointed = 0_usize;
    for assertion in &mut loaded.assertions {
        if let scenario::Assertion::HashChainEquals { golden: path } = assertion {
            *path = golden.to_string_lossy().into_owned();
            repointed = repointed.saturating_add(1);
        }
    }
    assert_eq!(repointed, 1, "{source} has exactly one chain assertion");
    loaded
}

/// The fresh chain a committed scenario's golden is compared with.
fn committed_actual(name: &str) -> PathBuf {
    pharmakos_gamectl::target_dir()
        .expect("an integration test runs from a cargo target directory")
        .join("golden")
        .join("scenarios")
        .join(name)
        .join("actual.hashes.txt")
}

fn gamectl(args: &[&str]) -> pharmakos_gamectl::Outcome {
    pharmakos_gamectl::run(args.iter().map(|arg| (*arg).to_owned()), &root())
}

#[test]
fn every_committed_scenario_passes_on_its_events_and_its_hashes() {
    let mut kept = Vec::new();
    for source in SCENARIOS {
        // `scenario run`'s own three steps (`scenario::run::run`), in
        // process, so the played events are at hand for the named-tick check
        // below at no extra match. The binary's exit codes are
        // `a_doctored_assertion_fails_readably_and_exits_non_zero`'s.
        let loaded = scenario::load(&root(), Path::new(source))
            .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
        let played = scenario::run::play(&root(), &loaded)
            .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
        let (report, failed) = scenario::run::check(&root(), &loaded, &played)
            .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
        assert_eq!(failed, 0, "{source} did not pass:\n{report}");
        assert!(report.contains("all held"), "{source}:\n{report}");
        // And it went through the door it is allowed to go through. Checked
        // here rather than in a test of its own so that it costs no extra
        // match: every scenario is already played on this line.
        let used_the_door = report.contains("HARNESS door");
        assert_eq!(
            used_the_door,
            HARNESS_DOOR.contains(source),
            "{source} {} the harness door. That list is the exact set allowed to use it; a \
             scenario that starts using it has stopped being a claim about what a client could \
             cause, and one that stops no longer needs the door.\n{report}",
            if used_the_door { "used" } else { "did not use" },
        );
        kept.extend(named_ticks_fire(source, &loaded, &played));
    }
    for (file, tick, why) in NAMED_TICKS_KEPT {
        assert!(
            kept.contains(&(*file, *tick)),
            "NAMED_TICKS_KEPT keeps tick {tick} in {file} ({why}), which no committed scenario's \
             text names any more: an entry that matches nothing is stale"
        );
    }
}

/// The ticks a scenario's text names that no event of its match fires on,
/// each kept because its sentence says it is history: a past run's tick,
/// quoted to explain what changed. `(file name, tick, why)`.
const NAMED_TICKS_KEPT: &[(&str, u32, &str)] = &[
    (
        "against-easy.scenario.jsonc",
        1286,
        "the Generator's tick before S1's operator lane, which sized the segment",
    ),
    (
        "breach-at-a-corner.scenario.jsonc",
        3120,
        "the attack's end before lane `settle`'s second fix pass",
    ),
    (
        "survey-keeps-a-core-fresh.scenario.jsonc",
        10631,
        "the first sighting before S3's `tune3` drew the probe area in",
    ),
];

/// Every tick a scenario writes as `tick N` (or `ticks N, M and K`) -- in its
/// comments and notes, and in the playbooks and sealed files its seats seal --
/// is a tick one of its match's events lands on, unless the sentence is a
/// deadline (`by tick`, `before tick`), a range (`ticks 1 to 3 600`), or the
/// tick is one [`NAMED_TICKS_KEPT`] keeps. A chain re-blessed after a
/// behaviour change moves its events, earlier or later, and `by_tick` is only
/// a deadline, so a note quoting an old tick would otherwise go on passing:
/// `brownout-by-recycle` said 4911 long after its recycle had moved to 4296.
///
/// What it cannot see: a tick written without the word (`at 776`), which is
/// why the scenarios write `at tick 776` (scenarios/README.md); and which
/// event a tick names: any event of the match on that tick passes it. A kept
/// tick is kept wherever its file names it.
///
/// Returns the kept ticks it met, `(file name, tick)`.
fn named_ticks_fire(
    source: &str,
    loaded: &scenario::Scenario,
    played: &scenario::run::Played,
) -> Vec<(&'static str, u32)> {
    let fired: std::collections::BTreeSet<u32> =
        played.events.iter().map(|event| event.tick).collect();
    let mut files = vec![source.to_owned()];
    for seat in &loaded.seats {
        match &seat.kind {
            scenario::SeatKind::Playbook(path) => files.push(path.clone()),
            scenario::SeatKind::Sealed(folder) => files.extend(
                (1..=loaded.segments.len())
                    .map(|round| scenario::sealed_file(folder, u32::try_from(round).unwrap())),
            ),
            scenario::SeatKind::Safe | scenario::SeatKind::Builtin(_) => {}
        }
    }
    let mut met = Vec::new();
    let mut stale = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(root().join(file))
            .unwrap_or_else(|error| panic!("{file}: {error}"));
        let name = Path::new(file)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(file);
        for (line, tick) in named_ticks(&text) {
            if let Some((kept, _, _)) = NAMED_TICKS_KEPT
                .iter()
                .find(|(kept, at, _)| *kept == name && *at == tick)
            {
                met.push((*kept, tick));
            } else if !fired.contains(&tick) {
                stale.push(format!("{file}:{line}: tick {tick}"));
            }
        }
    }
    assert!(
        stale.is_empty(),
        "{source}: its text names a tick no event of its match fires on. A re-bless moved it: \
         name the tick the event fires on now, or, for a sentence that quotes a past run as \
         history, keep it in NAMED_TICKS_KEPT with the reason:\n{}",
        stale.join("\n")
    );
    met
}

/// A word, a number or a mark of a scenario's text, with its line.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Token {
    Word(String),
    Number(u32),
    Mark(char),
}

/// The text's tokens, each with its line (from 1). A number may be grouped
/// in threes by single spaces after a leading run of one to three digits, as
/// the docs write them (`9 600`). A `/` makes no token, so a sentence reads
/// on across a comment's line break (`at tick` / `// 721`); a word is read in
/// lower case, so a sentence may open with `Ticks`.
fn tokens(text: &str) -> Vec<(usize, Token)> {
    let chars: Vec<char> = text.chars().collect();
    let digit_at = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    let mut out = Vec::new();
    let (mut at, mut line) = (0_usize, 1_usize);
    while let Some(&c) = chars.get(at) {
        if c.is_ascii_digit() {
            let mut digits = String::new();
            while digit_at(at) {
                digits.extend(chars.get(at));
                at += 1;
            }
            // Groups of three after one space, each with no fourth digit,
            // after a leading run of one to three.
            if digits.len() <= 3 {
                while chars.get(at) == Some(&' ')
                    && digit_at(at + 1)
                    && digit_at(at + 2)
                    && digit_at(at + 3)
                    && !digit_at(at + 4)
                {
                    digits.extend(chars.get(at + 1..at + 4).into_iter().flatten());
                    at += 4;
                }
            }
            if let Ok(number) = digits.parse() {
                out.push((line, Token::Number(number)));
            }
        } else if c.is_alphanumeric() || c == '_' {
            let mut word = String::new();
            while let Some(&c) = chars.get(at).filter(|c| c.is_alphanumeric() || **c == '_') {
                word.extend(c.to_lowercase());
                at += 1;
            }
            out.push((line, Token::Word(word)));
        } else {
            if c == '\n' {
                line += 1;
            } else if !c.is_whitespace() && c != '/' {
                out.push((line, Token::Mark(c)));
            }
            at += 1;
        }
    }
    out
}

/// The ticks the text names as a tick something happens on, each with its
/// line: `tick N`, and a list after `ticks` (`ticks 686 and 716`, `ticks
/// 241, 526 and 811`, `ticks 241, 526, and 811`). A deadline (`by tick N`,
/// `before tick N`) and a range (`ticks 1 to 3 600`) name no event's tick,
/// and are left out.
fn named_ticks(text: &str) -> Vec<(usize, u32)> {
    let tokens = tokens(text);
    let mut found = Vec::new();
    for (index, (_, token)) in tokens.iter().enumerate() {
        if !matches!(token, Token::Word(word) if word == "tick" || word == "ticks") {
            continue;
        }
        let deadline = index.checked_sub(1).and_then(|before| tokens.get(before)).is_some_and(
            |(_, before)| matches!(before, Token::Word(word) if word == "by" || word == "before"),
        );
        if deadline {
            continue;
        }
        let mut next = index + 1;
        while let Some((line, Token::Number(tick))) = tokens.get(next) {
            let word_at = |at: usize, wanted: &str| matches!(tokens.get(at), Some((_, Token::Word(word))) if word == wanted);
            if word_at(next + 1, "to") {
                // A range, `N to M`: its ends bound a span and name no event.
                break;
            }
            found.push((*line, *tick));
            next += match tokens.get(next + 1) {
                Some((_, Token::Mark(',')))
                    if word_at(next + 2, "and") || word_at(next + 2, "or") =>
                {
                    3
                }
                Some((_, Token::Mark(','))) => 2,
                Some((_, Token::Word(word))) if word == "and" || word == "or" => 2,
                _ => break,
            };
        }
    }
    found
}

/// The scanner reads what the scenarios write.
#[test]
fn the_named_tick_scanner_reads_the_ways_a_scenario_names_a_tick() {
    let ticks =
        |text: &str| -> Vec<u32> { named_ticks(text).into_iter().map(|(_, t)| t).collect() };
    assert_eq!(ticks("lands at tick 721 and its"), [721]);
    assert_eq!(ticks("land at ticks 241, 526 and 811."), [241, 526, 811]);
    assert_eq!(ticks("land at ticks 241, 526, and 811."), [241, 526, 811]);
    assert_eq!(ticks("Tick 5 opens it"), [5]);
    assert_eq!(ticks("Ticks 1 to 3 600 are round 1"), Vec::<u32>::new());
    assert_eq!(ticks("at tick 1262 100 voxels away"), [1262]);
    assert_eq!(ticks("at tick 24 206."), [24206]);
    assert_eq!(
        ticks("(ticks 10489, 11032 and\n// 24247), and"),
        [10489, 11032, 24247]
    );
    assert_eq!(ticks("commit at ticks 686 and 716."), [686, 716]);
    assert_eq!(ticks("lands at tick\n// 721) and"), [721]);
    assert_eq!(ticks("to tick 9 600."), [9600]);
    assert_eq!(ticks("(tick 2401), its"), [2401]);
    assert_eq!(ticks("at tick 856, fails at once"), [856]);
    assert_eq!(ticks("a beacon placed by tick 2400 for"), Vec::<u32>::new());
    assert_eq!(ticks("twice, before tick 2410."), Vec::<u32>::new());
    assert_eq!(
        ticks("on the tick its Push ends; 3 600 ticks."),
        Vec::<u32>::new()
    );
    assert_eq!(named_ticks("a\nb tick 5"), [(2, 5)]);
}

#[test]
fn the_committed_list_is_the_whole_set() {
    // Every file the step would find is in SCENARIOS, checked by name rather
    // than by listing the directory. A scenario added without a line here is a
    // scenario this test does not play and whose fresh output the `golden`
    // step therefore cannot find.
    for (stage, names) in [
        (
            "skeleton",
            &[
                "against-easy",
                "against-easy-three-rounds",
                "deploy-and-visit",
                "expand-east-segment",
            ][..],
        ),
        (
            "s1",
            &[
                "brownout-by-recycle",
                "cover-nearest-vent",
                "mine-to-depth",
                "round-limit-audit",
                "unaffordable-deploy",
            ][..],
        ),
        (
            "s2",
            &[
                "base-kit-at-the-core",
                "breach-and-raze",
                "guards-escort-the-commander",
                "hunt-the-commander",
                "mortar-breaks-wall",
                "raid-on-a-mortar",
                "survey-finds-the-enemy",
                "terraform-levels-a-footprint",
            ][..],
        ),
        (
            "s3",
            &[
                "breach-at-a-corner",
                "breach-at-a-slant",
                "resonance-spire",
                "spire-lost",
                "survey-keeps-a-core-fresh",
            ][..],
        ),
        (
            "s4",
            &[
                "a-house-at-the-core",
                "a-sentry-at-the-core",
                "build-target-off-the-ground",
                "build-target-on-a-beacon-column",
                "recycle-a-structure",
                "sealed-replay",
                "turn-the-sentry-to-a-sighting",
            ][..],
        ),
    ] {
        let dir = root().join("scenarios").join(stage);
        for name in names {
            assert!(
                dir.join(format!("{name}{SUFFIX}")).is_file(),
                "{stage}/{name} is listed here and is not committed"
            );
        }
    }
    for source in SCENARIOS {
        assert!(
            root().join(source).is_file(),
            "{source} is listed here and is not committed"
        );
        assert!(source.ends_with(SUFFIX), "{source}");
    }
}

/// The acceptance line: "a deliberately doctored assertion produces a readable
/// diff and a non-zero exit".
///
/// Two doctorings of the file, one per way a scenario's events can be wrong
/// about the run: an event that never fires, and an event that fires too late.
/// Each is written to a scratch file outside the tree, so the real one is never
/// touched. The two ways its chain can be wrong, missing and moved, are the two
/// tests after this one, which doctor the loaded scenario rather than the file
/// ([`scratch_golden`] says why).
#[test]
fn a_doctored_assertion_fails_readably_and_exits_non_zero() {
    let source = root().join(COMPLETING);
    let original = std::fs::read_to_string(&source).expect("the committed scenario");

    let cases: &[(&str, &str, &str, &[&str])] = &[
        (
            "doctored-missing-event",
            "\"event\": \"beacon_placed\", \"seat\": 0, \"by_tick\": 550",
            "\"event\": \"beacon_destroyed\", \"seat\": 0, \"by_tick\": 550",
            &["never fired", "What did, in first-seen order"],
        ),
        (
            "doctored-late-event",
            "\"event\": \"beacon_placed\", \"seat\": 0, \"by_tick\": 550",
            "\"event\": \"beacon_placed\", \"seat\": 0, \"by_tick\": 10",
            &["first fired at tick", "which is after tick 10"],
        ),
    ];

    for (name, from, to, wanted) in cases {
        assert!(
            original.contains(from),
            "{name}: the committed scenario no longer contains `{from}`, so this doctoring \
             would be a no-op and the test would pass by not testing"
        );
        let doctored = original.replacen(from, to, 1).replace(
            "\"name\": \"deploy-and-visit\"",
            &format!("\"name\": \"{name}\""),
        );
        let path = scratch(name);
        std::fs::write(&path, doctored.as_bytes())
            .unwrap_or_else(|error| panic!("writing {}: {error}", path.display()));

        let named = path.to_string_lossy().into_owned();
        let outcome = gamectl(&["scenario", "run", &named]);
        let _ = std::fs::remove_file(&path);

        assert_ne!(outcome.code, Exit::Ok, "{name} passed after being doctored");
        let report = format!("{}{}", outcome.out, outcome.err);
        assert!(report.contains("FAIL"), "{name}: {report}");
        for phrase in *wanted {
            assert!(
                report.contains(phrase),
                "{name}: the diff has to be readable, and `{phrase}` is not in it:\n{report}"
            );
        }
    }
}

/// A chain assertion whose golden is missing says that nothing is committed
/// there and how to commit it, and writes no fresh chain anywhere the `golden`
/// step or the cross-OS guard reads (T20's item 12, [`scratch_golden`]).
#[test]
fn a_missing_chain_says_nothing_is_committed_and_writes_no_actual() {
    // The by-product the old version of this case left in a warm target
    // directory; it must not come back.
    let stray = committed_actual("doctored-missing-chain");
    if let Some(dir) = stray.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
    let golden = scratch_golden("doctored-missing-chain");
    let _ = std::fs::remove_file(&golden);
    let scenario = with_chain_golden(COMPLETING, &golden);
    let played = scenario::run::play(&root(), &scenario).expect("it plays");

    let (report, failed) = scenario::run::check(&root(), &scenario, &played).expect("a report");
    assert_eq!(failed, 1, "only the chain assertion fails:\n{report}");
    for phrase in ["nothing is committed", "cargo xtask golden --bless"] {
        assert!(
            report.contains(phrase),
            "the diff has to be readable, and `{phrase}` is not in it:\n{report}"
        );
    }
    assert!(
        stray.parent().is_none_or(|dir| !dir.exists()),
        "a doctored chain was written among the scenario kinds, under {}",
        stray.display()
    );
}

/// A chain that moved by one line names the line, both sides of it, and the
/// two lengths — which is the whole of "a readable diff" for a hash chain. The
/// doctored chain is checked against a copy of the committed one outside
/// `tests/golden/`, so it is never written where the committed scenario's
/// fresh chain goes (T20's item 11, [`scratch_golden`]).
#[test]
fn a_moved_chain_names_the_first_tick_that_disagrees() {
    let committed = std::fs::read(
        root()
            .join("tests")
            .join("golden")
            .join("scenarios")
            .join("deploy-and-visit")
            .join("expected.hashes.txt"),
    )
    .expect("deploy-and-visit's committed chain");
    let golden = scratch_golden("deploy-and-visit.moved");
    std::fs::write(&golden, &committed)
        .unwrap_or_else(|error| panic!("writing {}: {error}", golden.display()));
    let scenario = with_chain_golden(COMPLETING, &golden);
    let mut played = scenario::run::play(&root(), &scenario).expect("it plays");
    // One line, deliberately wrong, in the middle: a comparison that only ever
    // looked at the first or the last line would pass this.
    let lines: Vec<&str> = played.chain.lines().collect();
    let at = lines.len().checked_div(2).unwrap_or(0);
    let doctored: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            if index == at {
                String::from("601\t0000000000000000")
            } else {
                (*line).to_owned()
            }
        })
        .collect();
    played.chain = format!("{}\n", doctored.join("\n"));

    let (report, failed) = scenario::run::check(&root(), &scenario, &played).expect("a report");
    let _ = std::fs::remove_file(&golden);
    // Nothing doctored reached the fresh chain the `golden` step compares with
    // the committed one. Before, this test wrote the doctored chain there.
    let actual = committed_actual("deploy-and-visit");
    if let Ok(fresh) = std::fs::read_to_string(&actual) {
        assert!(
            !fresh.contains("601\t0000000000000000"),
            "the doctored chain was written to {}",
            actual.display()
        );
    }
    assert_eq!(failed, 1, "only the chain assertion moved:\n{report}");
    assert!(
        report.contains(&format!("line {}", at.saturating_add(1))),
        "the report has to name the first line that disagrees:\n{report}"
    );
    assert!(
        report.contains("0000000000000000"),
        "and what this run said there:\n{report}"
    );
    assert!(
        report.contains("1200 committed lines against 1200 played ticks"),
        "and both lengths, because a short chain and a moved chain are different news:\n{report}"
    );
}

/// A malformed scenario is refused with a pointer at every problem, and it is
/// an input error rather than a failed assertion: nothing was played, so
/// nothing held or did not hold.
#[test]
fn a_malformed_scenario_is_refused_with_a_pointer_at_every_problem() {
    let path = scratch("malformed");
    std::fs::write(
        &path,
        concat!(
            "{\n",
            "  \"format\": \"pharmakos.scenario.v2\",\n",
            "  \"name\": \"malformed\",\n",
            "  \"nonsense\": true,\n",
            "  \"map\": { \"seed\": \"0xCA5CADED\", \"generator\": \"skeleton\" },\n",
            "  \"seats\": [ { \"seat\": 1, \"kind\": \"wizard\" } ],\n",
            "  \"segments\": [ { \"index\": 0, \"length_ms\": -5 } ],\n",
            "  \"assertions\": [ { \"assert\": \"terminal_hash\" } ]\n",
            "}\n",
        )
        .as_bytes(),
    )
    .expect("the scratch file");
    let named = path.to_string_lossy().into_owned();
    let outcome = gamectl(&["scenario", "run", &named]);
    let _ = std::fs::remove_file(&path);

    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    for pointer in [
        "/format",
        "/nonsense",
        "/map/seed",
        "/seats/0/seat",
        "/seats/0/kind",
        "/segments/0/length_ms",
        "/assertions/0/assert",
        "/assertions",
    ] {
        assert!(
            outcome.err.contains(pointer),
            "every problem gets a pointer, and `{pointer}` is missing:\n{}",
            outcome.err
        );
    }
    assert!(
        outcome.err.contains("terminal_hash"),
        "a reserved assertion name says which decision holds it, not `unknown`:\n{}",
        outcome.err
    );
}

/// A `sealed` seat names a folder that holds a file for every round the
/// scenario plays, each kind takes only its own key, and a segment plays the
/// length its round has in `segment_lengths_ms`: every one refused with its
/// pointer, as `xtask`'s reader refuses it (decisions-log item 232).
#[test]
fn a_sealed_seat_and_a_segment_length_list_are_held_to_their_rules() {
    let path = scratch("malformed-sealed");
    std::fs::write(
        &path,
        concat!(
            "{\n",
            "  \"format\": \"pharmakos.scenario.v1\",\n",
            "  \"name\": \"malformed-sealed\",\n",
            "  \"map\": { \"seed\": \"0x0000000000000232\", \"generator\": \"skeleton\" },\n",
            "  \"round_limit\": 3,\n",
            "  \"segment_lengths_ms\": [180000, 300000],\n",
            "  \"seats\": [\n",
            "    { \"seat\": 0, \"kind\": \"sealed\", \"playbook\": \"library/safe_playbook.jsonc\" },\n",
            "    { \"seat\": 1, \"kind\": \"sealed\", \"sealed\": \"scenarios/s4/sealed-replay/seat-1\" },\n",
            "    { \"seat\": 2, \"kind\": \"safe\", \"sealed\": \"scenarios/s4/sealed-replay/seat-0\" }\n",
            "  ],\n",
            "  \"segments\": [\n",
            "    { \"index\": 0, \"length_ms\": 180000 },\n",
            "    { \"index\": 1, \"length_ms\": 300000 },\n",
            "    { \"index\": 2, \"length_ms\": 480000 }\n",
            "  ],\n",
            "  \"assertions\": [\n",
            "    { \"assert\": \"event_fired\", \"event\": \"settled\", \"by_tick\": 3600 },\n",
            "    { \"assert\": \"hash_chain_equals\",\n",
            "      \"golden\": \"tests/golden/scenarios/sealed-replay/expected.hashes.txt\" }\n",
            "  ]\n",
            "}\n",
        )
        .as_bytes(),
    )
    .expect("the scratch file");
    let named = path.to_string_lossy().into_owned();
    let outcome = gamectl(&["scenario", "run", &named]);

    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    for wanted in [
        // Seat 0 names no folder, and a `sealed` seat takes no `playbook`.
        "/seats/0/sealed",
        "/seats/0/playbook",
        // Seat 1's folder holds rounds 1 and 2, and the file plays three.
        "/seats/1/sealed",
        "scenarios/s4/sealed-replay/seat-1/3.jsonc",
        "this scenario plays round 3",
        // A `safe` seat takes no `sealed`.
        "/seats/2/sealed",
        // Round 3 takes the list's last length, five minutes, not eight.
        "/segments/2/length_ms",
        "gives this round 300000",
    ] {
        assert!(
            outcome.err.contains(wanted),
            "`{wanted}` is missing:\n{}",
            outcome.err
        );
    }

    // A list that is not one, and one past the sim's eight lengths.
    for (list, wanted) in [
        ("180000", "an array of 1 to 8 lengths"),
        ("[]", "holds 1 to 8 lengths; this one holds 0"),
        (
            "[1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000]",
            "holds 1 to 8 lengths; this one holds 9",
        ),
        ("[180000, 0]", "/segment_lengths_ms/1"),
        ("[480001]", "/segment_lengths_ms/0"),
        // Under a tick: no match opens on it, whether or not the file plays
        // that round.
        ("[180000, 300000, 49]", "at least one tick (50)"),
    ] {
        let text = std::fs::read_to_string(root().join(SEALED_REPLAY))
            .expect("the committed scenario")
            .replace("[180000, 300000, 480000]", list);
        std::fs::write(&path, text.as_bytes()).expect("the scratch file");
        let outcome = gamectl(&["scenario", "run", &named]);
        assert_eq!(outcome.code, Exit::Input, "{list}: {}", outcome.err);
        assert!(
            outcome.err.contains("/segment_lengths_ms") && outcome.err.contains(wanted),
            "{list}: `{wanted}` is missing:\n{}",
            outcome.err
        );
    }
    let _ = std::fs::remove_file(&path);
}

/// A `builtin` seat may name a doctrine file (decisions-log item 264; S4's
/// plan, section 8.4); a file that is not there is refused, and so is a
/// doctrine on a seat that is not the built-in operator.
#[test]
fn a_doctrine_is_a_builtin_seats_and_a_file_that_is_there() {
    let path = scratch("malformed-arm");
    std::fs::write(
        &path,
        concat!(
            "{
",
            "  \"format\": \"pharmakos.scenario.v1\",
",
            "  \"name\": \"malformed-arm\",
",
            "  \"map\": { \"seed\": \"0x0000000000000232\", \"generator\": \"skeleton\" },
",
            "  \"seats\": [
",
            "    { \"seat\": 0, \"kind\": \"builtin\", \"doctrine\": \"scenarios/doctrines/hard.jsonc\" },
",
            "    { \"seat\": 1, \"kind\": \"safe\", \"doctrine\": \"library/doctrines/easy.jsonc\" }
",
            "  ],
",
            "  \"segments\": [ { \"index\": 0, \"length_ms\": 60000 } ],
",
            "  \"assertions\": [
",
            "    { \"assert\": \"event_fired\", \"event\": \"push_started\", \"by_tick\": 1 }
",
            "  ]
",
            "}
",
        )
        .as_bytes(),
    )
    .expect("the scratch file");
    let named = path.to_string_lossy().into_owned();
    let outcome = gamectl(&["scenario", "run", &named]);
    assert_eq!(outcome.code, Exit::Input, "{}", outcome.err);
    for wanted in [
        "/seats/0/doctrine",
        "is not a file in this repository",
        "/seats/1/doctrine",
        "takes no `doctrine`",
    ] {
        assert!(
            outcome.err.contains(wanted),
            "`{wanted}` is missing:
{}",
            outcome.err
        );
    }
    let _ = std::fs::remove_file(&path);
}

/// A `sealed` seat's folder follows the path rule every path in the file
/// follows, a `sealed` that is no string names no folder, and a segment plays
/// at least a tick (decisions-log item 232 (7)).
#[test]
fn a_sealed_folder_follows_the_path_rule_and_a_segment_plays_a_tick() {
    let path = scratch("malformed-sealed-paths");
    let named = path.to_string_lossy().into_owned();
    for (from, to, pointer, wanted) in [
        (
            "sealed-replay/seat-0\"",
            "sealed-replay/seat-0/\"",
            "/seats/0/sealed",
            "no empty or `.` part",
        ),
        (
            "\"scenarios/s4/sealed-replay/seat-0\"",
            "\"C:/match/seat-0\"",
            "/seats/0/sealed",
            "no `:`",
        ),
        (
            "\"scenarios/s4/sealed-replay/seat-0\"",
            "\"scenarios/../scenarios/s4/sealed-replay/seat-0\"",
            "/seats/0/sealed",
            "no `..`",
        ),
        (
            "\"sealed\": \"scenarios/s4/sealed-replay/seat-0\"",
            "\"sealed\": 7",
            "/seats/0/sealed",
            "names the folder",
        ),
        (
            "\"length_ms\": 180000",
            "\"length_ms\": 49",
            "/segments/0/length_ms",
            "at least one tick, 50",
        ),
    ] {
        let committed =
            std::fs::read_to_string(root().join(SEALED_REPLAY)).expect("the committed scenario");
        let text = committed.replace(from, to);
        assert_ne!(text, committed, "`{from}` was not found");
        std::fs::write(&path, text.as_bytes()).expect("the scratch file");
        let outcome = gamectl(&["scenario", "run", &named]);
        assert_eq!(outcome.code, Exit::Input, "{to}: {}", outcome.err);
        assert!(
            outcome.err.contains(pointer) && outcome.err.contains(wanted),
            "{to}: `{pointer}` or `{wanted}` is missing:\n{}",
            outcome.err
        );
        // A path that leaves the tree is said once, and never probed for
        // its rounds.
        assert_eq!(
            outcome.err.matches(pointer).count(),
            1,
            "{to}: `{pointer}` is said more than once:\n{}",
            outcome.err
        );
    }
    let _ = std::fs::remove_file(&path);
}

/// A `builtin` seat whose rules table Easy cannot score with is an input
/// error that names the seat's pointer and the rules path, rather than
/// whatever the gateway happened to say (the review of T18b: the refusal it
/// replaced had a test, and this error had none).
///
/// The committed scenario plays from a scratch root -- its own file and its
/// playbook copied byte for byte -- whose `rules/rules.v1.json` is the
/// committed text with one row Easy reads set to zero
/// (`interface_times.edit_settings_base_ms`, the row `Tuning`'s own unit test
/// zeroes). The sim reads that table; the operator refuses it.
#[test]
fn a_builtin_seat_easy_cannot_score_for_is_an_input_error() {
    let repository = root();
    let scratch_root = pharmakos_gamectl::target_dir()
        .expect("an integration test runs from a cargo target directory")
        .join("scratch")
        .join(format!("builtin-root-{}", std::process::id()));
    let playbook = "scenarios/skeleton/against-easy.playbook.jsonc";
    // Named with SCRATCH's suffix, not SUFFIX, for the reason that constant
    // gives.
    let doctored = format!("scenarios/skeleton/against-easy{SCRATCH}");
    std::fs::create_dir_all(scratch_root.join("scenarios/skeleton")).expect("the folder");
    std::fs::create_dir_all(scratch_root.join("rules")).expect("the folder");
    std::fs::copy(repository.join(playbook), scratch_root.join(playbook)).expect("the playbook");
    std::fs::copy(repository.join(AGAINST_EASY), scratch_root.join(&doctored))
        .expect("the scenario");
    let rules = std::fs::read_to_string(repository.join("rules/rules.v1.json")).expect("rules");
    let zeroed = rules.replace(
        "\"edit_settings_base_ms\": 2000",
        "\"edit_settings_base_ms\": 0",
    );
    assert_ne!(zeroed, rules, "the rules text still carries the row");
    std::fs::write(scratch_root.join("rules/rules.v1.json"), zeroed).expect("the rules");

    let outcome = pharmakos_gamectl::run(
        ["scenario", "run", doctored.as_str()]
            .iter()
            .map(|arg| (*arg).to_owned()),
        &scratch_root,
    );
    let _ = std::fs::remove_dir_all(&scratch_root);

    assert_eq!(outcome.code, Exit::Input, "{}{}", outcome.out, outcome.err);
    for expected in [
        "/seats/1/kind",
        "rules/rules.v1.json",
        "edit_settings_base_ms",
    ] {
        assert!(
            outcome.err.contains(expected),
            "`{expected}` is missing:\n{}",
            outcome.err
        );
    }
}

/// The sim is a pure function of (map seed, playbooks, rules hash), and a
/// scenario is that sentence written down. Two runs of one file in one process
/// is the cheapest test of it there is.
#[test]
fn one_scenario_played_twice_produces_one_chain() {
    let scenario = scenario::load(&root(), Path::new(COMPLETING)).expect("a valid scenario");
    let first = scenario::run::play(&root(), &scenario).expect("it plays");
    let second = scenario::run::play(&root(), &scenario).expect("it plays again");
    assert_eq!(
        first.chain, second.chain,
        "two runs of one scenario disagreed"
    );
    assert_eq!(first.events, second.events);
}

/// `expand-east-segment` seals a playbook no seat could submit, and the run
/// says so on the page rather than in a source comment.
#[test]
fn a_scenario_sealed_behind_the_verifiers_door_says_so_in_its_report() {
    let outcome = gamectl(&["scenario", "run", REFUSING]);
    assert_eq!(outcome.code, Exit::Ok, "{}{}", outcome.out, outcome.err);
    assert!(
        outcome.out.contains("HARNESS door"),
        "the report has to say which door the orders came through:\n{}",
        outcome.out
    );
    assert!(
        outcome.out.contains("E0403"),
        "and why the real one refused them:\n{}",
        outcome.out
    );

    // That `deploy-and-visit` does *not* print the note — a note on every run
    // is a note nobody reads — is asserted by
    // `every_committed_scenario_passes_on_its_events_and_its_hashes` against
    // [`HARNESS_DOOR`], which covers every committed scenario rather than this
    // one pair and plays no extra match to do it.
}

/// One S3 scenario's beats, pinned beyond its file's `by_tick` deadlines
/// (S3's `lic`, its fix pass): the events log committed beside its chain, the
/// key events at their exact ticks, and the error codes the seat's own
/// verifier gave each round it sealed through the harness door, the gateway
/// half of decisions-log item 156's proof (the scope carries the licence, the
/// grown sphere and the Spire round by round).
struct Beats {
    name: &'static str,
    source: &'static str,
    /// `(tick, kind, seat)` that must be on the log exactly.
    exact: &'static [(u32, &'static str, Option<u8>)],
    /// Each harness note's error codes, in the order the rounds sealed.
    codes: &'static [&'static [&'static str]],
}

const S3_BEATS: &[Beats] = &[
    Beats {
        name: "resonance-spire",
        source: RESONANCE_SPIRE,
        exact: &[
            // The licence, at round 2's settlement and at no other.
            (9_600, "licence_awarded", Some(0)),
            // The Spire queued at the core, and finished 60 s later.
            (9_896, "structure_queued", Some(0)),
            (11_092, "structure_completed", Some(0)),
            // The target past the old sphere, bought and finished in round 4.
            (19_201, "structure_queued", Some(0)),
            (19_842, "structure_completed", Some(0)),
        ],
        // From round 3 the stepping stone sealed again at (196, 66) would stand on the column
        // of the seat's own beacon placed there in round 2 (E0422, decisions-log item 246).
        codes: &[
            &["E0416", "E0507", "E0403"],
            &["E0416", "E0507"],
            &["E0416", "E0422"],
            &["E0513", "E0422"],
        ],
    },
    Beats {
        name: "spire-lost",
        source: SPIRE_LOST,
        exact: &[
            (9_600, "licence_awarded", Some(0)),
            (10_511, "structure_queued", Some(0)),
            (11_709, "structure_completed", Some(0)),
            (16_000, "attack_launched", Some(1)),
            // The Spire falls, seat 0's only structure there, then its stone.
            (22_324, "structure_destroyed", Some(0)),
            (22_501, "beacon_destroyed", Some(0)),
        ],
        // Round 3 sealed through `submit_plan`, so it has no note. In round 4 the stepping stone
        // sealed again at (196, 66) would stand on the column of the seat's own beacon placed
        // there in round 2 (E0422, decisions-log item 246).
        codes: &[
            &["E0401", "E0507", "E0403"],
            &["E0401", "E0507"],
            &["E0513", "E0422"],
        ],
    },
];

/// S3's `srvy`: a Survey post keeps an enemy core's sighting fresh over three
/// Pushes, the last two longer than reach memory.
const SURVEY_KEEPS_A_CORE_FRESH: &str = "scenarios/s3/survey-keeps-a-core-fresh.scenario.jsonc";

/// The error codes a harness note lists, in the order it lists them.
fn error_codes(note: &str) -> Vec<String> {
    note.split(|c: char| !(c.is_ascii_alphanumeric()))
        .filter(|word| {
            word.len() == 5
                && word.starts_with('E')
                && word
                    .get(1..)
                    .is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(str::to_owned)
        .collect()
}

/// Play `source`, write its events log as the scenario `name`'s fresh
/// `actual.events.txt`, hold it to the committed `expected.events.txt`, and
/// hold each of `exact` to be on the log at its tick.
fn played_on_its_beats(
    name: &str,
    source: &str,
    exact: &[(u32, &str, Option<u8>)],
) -> scenario::run::Played {
    let loaded = scenario::load(&root(), Path::new(source))
        .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
    let played = scenario::run::play(&root(), &loaded)
        .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
    let mut log = String::from("# tick\tkind\tseat\n");
    for event in &played.events {
        let seat = event
            .seat
            .map_or_else(|| "-".to_owned(), |seat| seat.to_string());
        writeln!(log, "{}\t{}\t{seat}", event.tick, event.kind).expect("a String takes a line");
    }
    let dir = pharmakos_gamectl::target_dir()
        .expect("an integration test runs from a cargo target directory")
        .join("golden")
        .join("scenarios")
        .join(name);
    std::fs::create_dir_all(&dir).expect("the fresh output's directory");
    std::fs::write(dir.join("actual.events.txt"), &log).expect("the fresh events log");
    let committed = root()
        .join("tests")
        .join("golden")
        .join("scenarios")
        .join(name)
        .join("expected.events.txt");
    let expected = std::fs::read_to_string(&committed)
        .unwrap_or_else(|error| panic!("{}: {error}", committed.display()));
    assert_eq!(
        expected.replace("\r\n", "\n"),
        log,
        "{name}'s events log moved; say which rule moved it"
    );
    for (tick, kind, seat) in exact {
        assert!(
            played
                .events
                .iter()
                .any(|event| event.tick == *tick && event.kind == *kind && event.seat == *seat),
            "{name}: no `{kind}` for {seat:?} at tick {tick}"
        );
    }
    played
}

/// `build-target-off-the-ground` on its beats (decisions-log item 247): its
/// events log committed beside its chain, and both of seat 0's targets,
/// written off the ground, bought and raised whole. Before item 247 the
/// Sentry stood in the air at one hit point, beyond every drone, and was
/// never completed.
#[test]
fn targets_written_off_the_ground_are_built_on_it() {
    let played = played_on_its_beats(
        "build-target-off-the-ground",
        BUILD_TARGET_OFF_THE_GROUND,
        &[],
    );
    let count = |kind: &str| {
        played
            .events
            .iter()
            .filter(|event| event.kind == kind && event.seat == Some(0))
            .count()
    };
    assert_eq!(count("structure_queued"), 2, "both bought");
    assert_eq!(count("structure_completed"), 2, "and both raised whole");
    assert_eq!(count("build_target_blocked"), 0, "and neither waits");
}

/// `recycle-a-structure` on its beats (decisions-log item 249): its events
/// log committed beside its chain; seat 0's Autocannon bought and raised
/// once, recycled once by the row, and with `rebuild_destroyed` set never
/// bought again, and no step failed.
#[test]
fn a_structure_is_recycled_on_site() {
    let played = played_on_its_beats("recycle-a-structure", RECYCLE_A_STRUCTURE, &[]);
    let count = |kind: &str| {
        played
            .events
            .iter()
            .filter(|event| event.kind == kind && event.seat == Some(0))
            .count()
    };
    assert_eq!(count("structure_queued"), 1, "bought once");
    assert_eq!(count("structure_completed"), 1, "raised whole");
    assert_eq!(count("structure_recycled"), 1, "recycled by the row");
    assert_eq!(count("step_failed"), 0, "and no step failed");
}

/// `turn-the-sentry-to-a-sighting` on its beats (decisions-log item 250): its
/// events log committed beside its chain; seat 0's Sentry raised once, its
/// Build target cleared by the switch to Defend, and turned once, by the
/// rule's visit, with no step failed: the turn found the Sentry no target
/// held.
#[test]
fn a_rule_turns_a_sentry_no_target_holds() {
    let played = played_on_its_beats(
        "turn-the-sentry-to-a-sighting",
        TURN_THE_SENTRY_TO_A_SIGHTING,
        &[],
    );
    let count = |kind: &str| {
        played
            .events
            .iter()
            .filter(|event| event.kind == kind && event.seat == Some(0))
            .count()
    };
    assert_eq!(count("structure_completed"), 1, "the Sentry raised");
    assert_eq!(count("rule_fired"), 1, "the rule fires once");
    assert_eq!(count("sentry_turned"), 1, "and turns the Sentry once");
    assert_eq!(count("step_failed"), 0, "and no step failed");
}

#[test]
fn the_s3_scenarios_pin_their_beats() {
    for beats in S3_BEATS {
        let played = played_on_its_beats(beats.name, beats.source, beats.exact);
        let awards: Vec<u32> = played
            .events
            .iter()
            .filter(|event| event.kind == "licence_awarded")
            .map(|event| event.tick)
            .collect();
        assert_eq!(
            awards,
            vec![9_600; 2],
            "{}: two awards at round 2's settlement: the Spire's, and the Mast's for a \
             third Stake",
            beats.name
        );
        let codes: Vec<Vec<String>> = played.notes.iter().map(|note| error_codes(note)).collect();
        let wanted: Vec<Vec<String>> = beats
            .codes
            .iter()
            .map(|round| round.iter().map(|code| (*code).to_owned()).collect())
            .collect();
        assert_eq!(
            codes, wanted,
            "{}: the verifier's codes, round by round",
            beats.name
        );
    }
}

/// `survey-keeps-a-core-fresh` on its beats (S3's `tune3`): the events log
/// committed beside its chain, and every figure its header comment gives,
/// each held here, so that the comment reads a pinned log and not one traced
/// run. `event_fired` holds only an event's first occurrence (the register's
/// M-05), so what the scenario is for, a refresh in each of the two Pushes
/// longer than reach memory, is asserted here and not in the scenario file.
#[test]
fn the_survey_scenario_pins_its_beats() {
    /// Rounds 2 and 3 open on these ticks; the match ends on 25,200.
    const ROUND_2: u32 = 6_000;
    const ROUND_3: u32 = 15_600;
    let played = played_on_its_beats(
        "survey-keeps-a-core-fresh",
        SURVEY_KEEPS_A_CORE_FRESH,
        &[
            // A scout that saw seat 1's core in round 1 comes home with it
            // in round 2 (M7's `sense1b`, decisions-log item 357: news
            // travels on foot).
            (7_011, "enemy_beacon_found", Some(0)),
            // The first refresh and the last.
            (15_386, "sighting_refreshed", Some(0)),
            (25_041, "sighting_refreshed", Some(0)),
        ],
    );
    let ticks_of = |kind: &str, seat: u8| -> Vec<u32> {
        played
            .events
            .iter()
            .filter(|event| event.kind == kind && event.seat == Some(seat))
            .map(|event| event.tick)
            .collect()
    };
    assert_eq!(
        ticks_of("enemy_beacon_found", 0),
        vec![7_011],
        "the core is found once"
    );
    // Since M7's `sense1b` the scouts' walks home cost the scan its time: the
    // area was reported surveyed in round 2 before it, and in none until
    // `sense1c-reads`, from which a scout scans the cell it walks to soonest.
    assert_eq!(
        ticks_of("area_surveyed", 0),
        vec![25_041],
        "the area is reported surveyed once, in round 3"
    );
    let refreshed = ticks_of("sighting_refreshed", 0);
    let within = |from: u32, to: u32| {
        refreshed
            .iter()
            .filter(|tick| (from..to).contains(*tick))
            .count()
    };
    assert_eq!(
        (
            within(0, ROUND_2),
            within(ROUND_2, ROUND_3),
            within(ROUND_3, u32::MAX)
        ),
        (0, 1, 2),
        "no refresh is due in round 1, and each longer Push has its own: {refreshed:?}"
    );
    assert_eq!(
        ticks_of("unit_destroyed", 0),
        Vec::<u32>::new(),
        "no unit of seat 0's is destroyed: seat 1's core gun stands down"
    );
    assert_eq!(
        ticks_of("kill_credited", 1),
        Vec::<u32>::new(),
        "and seat 1 is credited with nothing"
    );
    assert_eq!(
        ticks_of("unit_destroyed", 1),
        Vec::<u32>::new(),
        "seat 1 loses no unit"
    );
}

/// A scratch scenario of two seats whose `builtin` seat names the doctrine
/// file `file` under the scratch root's `doctrines/`.
fn case_scenario(file: &str) -> String {
    format!(
        "{{\"format\": \"pharmakos.scenario.v1\", \"name\": \"case\", \
         \"map\": {{\"seed\": \"0x0000000000000232\", \"generator\": \"skeleton\"}}, \
         \"seats\": [{{\"seat\": 0, \"kind\": \"builtin\", \"doctrine\": \"doctrines/{file}\"}}, \
         {{\"seat\": 1, \"kind\": \"safe\"}}], \
         \"segments\": [{{\"index\": 0, \"length_ms\": 60000}}], \
         \"assertions\": [{{\"assert\": \"event_fired\", \"event\": \"push_started\", \"by_tick\": 1}}, \
         {{\"assert\": \"hash_chain_equals\", \"golden\": \"tests/golden/scenarios/case/expected.hashes.txt\"}}]}}\n"
    )
}

/// The rotes Easy's doctrine names in a scratch library, and not
/// `sentry.mark`, which the `marked` doctrine names.
const EASYS_ROTES: [&str; 11] = [
    "sentry.basic",
    "sentry.kin",
    "core.basic",
    "core.stand_down",
    "core.armed",
    "autocannon.basic",
    "autocannon.stand_down",
    "autocannon.armed",
    "mortar.basic",
    "mortar.stand_down",
    "mortar.armed",
];

/// A doctrine file a `builtin` seat names is read and checked when the
/// scenario is: each way it can fail is said with its own reason, a
/// doctrine the check refuses with the card it refuses, and a Sentry rote
/// the library does not ship for the Sentry by its name. The scenario is
/// read against a scratch root, so the bad files never sit in the
/// repository.
#[test]
fn a_seats_doctrine_is_read_and_checked_when_its_scenario_is() {
    let base = pharmakos_gamectl::target_dir()
        .expect("an integration test runs from a cargo target directory")
        .join("scratch")
        .join("doctrine-root");
    let _ignored = std::fs::remove_dir_all(&base);
    let rotes = base.join("library").join("rotes");
    std::fs::create_dir_all(&rotes).expect("the scratch library");
    for rote in EASYS_ROTES {
        std::fs::copy(
            root().join(format!("library/rotes/{rote}.jsonc")),
            rotes.join(format!("{rote}.jsonc")),
        )
        .expect("a shipped rote");
    }
    let rules = base.join("rules");
    std::fs::create_dir_all(&rules).expect("the scratch rules folder");
    std::fs::copy(
        root().join("rules/rules.v1.json"),
        rules.join("rules.v1.json"),
    )
    .expect("the rules table");
    let golden = base.join("tests/golden/scenarios/case");
    std::fs::create_dir_all(&golden).expect("the scratch golden folder");
    std::fs::write(golden.join("expected.hashes.txt"), "").expect("a scratch golden");
    let doctrines = base.join("doctrines");
    std::fs::create_dir_all(&doctrines).expect("the scratch doctrines");
    let easy = std::fs::read_to_string(root().join("library/doctrines/easy.jsonc"))
        .expect("Easy's doctrine");
    let files = [
        ("easy.jsonc", easy.clone()),
        ("misnamed.jsonc", easy.clone()),
        ("broken.jsonc", String::from("{ \"id\": ")),
        ("easy.json", easy.clone()),
        (
            "stray.jsonc",
            easy.replacen("\"id\": \"easy\"", "\"id\": \"stray\"", 1)
                .replacen("\"cards\": [", "\"cards\": [], \"unused\": [", 1),
        ),
        (
            "twice.jsonc",
            // Easy's last card, the scans, plays the network again: a
            // doctrine at its count of cards, so the refusal is the repeat.
            easy.replacen("\"id\": \"easy\"", "\"id\": \"twice\"", 1)
                .replacen(
                    "\"play\": {\"scan\": {\"site\": {\"kind\": \"BENCHES\"}}}",
                    "\"play\": {\"network\": {}}",
                    1,
                ),
        ),
        (
            "marked.jsonc",
            easy.replacen("\"id\": \"easy\"", "\"id\": \"marked\"", 1)
                .replacen("\"sentry.kin\"", "\"sentry.mark\"", 1),
        ),
    ];
    for (name, text) in &files {
        std::fs::write(doctrines.join(name), text).expect("a scratch doctrine");
    }
    let load = |file: &str| {
        let text = case_scenario(file);
        std::fs::write(base.join("case.scenario.jsonc"), text).expect("the scratch scenario");
        scenario::load(&base, Path::new("case.scenario.jsonc"))
    };
    let loaded = load("easy.jsonc").expect("Easy's doctrine reads");
    let Some(scenario::SeatKind::Builtin(Some(doctrine))) =
        loaded.seats.first().map(|seat| &seat.kind)
    else {
        panic!("seat 0 plays a doctrine");
    };
    assert_eq!(doctrine.path, "doctrines/easy.jsonc");
    assert_eq!(
        doctrine.steward,
        pharmakos_operator::doctrine::Steward::easy()
    );
    for (file, wanted) in [
        ("misnamed.jsonc", "whose `id` is not its file's name"),
        ("broken.jsonc", "is not one doctrine this build reads"),
        (
            "easy.json",
            "a doctrine file's name is its doctrine's id and `.jsonc`",
        ),
        ("stray.jsonc", "is not one doctrine this build reads"),
        (
            "twice.jsonc",
            "is refused: card 10 plays what an earlier card already plays",
        ),
        (
            "marked.jsonc",
            "names the rote `sentry.mark` for the machine `sentry`, which the library does not ship",
        ),
    ] {
        let refused = load(file).expect_err(file).message;
        assert!(refused.contains("/seats/0/doctrine"), "{file}: {refused}");
        assert!(refused.contains(wanted), "{file}: {refused}");
    }
}

/// The keys a seat may hold are one list in `xtask`'s scenario check and in
/// this crate's reader, so the two readers never disagree on a file
/// (decisions-log item 264; S4's plan, section 8.4, which put `doctrine` in
/// `arm`'s place).
#[test]
fn xtasks_seat_keys_are_the_readers() {
    let line_of = |path: &str| {
        std::fs::read_to_string(root().join(path))
            .expect("the scenario reader")
            .lines()
            .find(|line| line.starts_with("const SEAT_KEYS: &[&str] = &["))
            .map(str::to_owned)
            .expect("the seat keys on one line")
    };
    assert_eq!(
        line_of("xtask/src/scenario.rs"),
        line_of("crates/gamectl/src/scenario.rs"),
        "xtask's SEAT_KEYS and gamectl's"
    );
}
