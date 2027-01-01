// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The verifier — seal inspection. Role from spec section 11, sitting in the
//! gateway layer of spec section 15 (Architecture). Every seat passes through
//! it: the human's playbook and the built-in operator's are checked by the same
//! code on the same snapshot.
//!
//! # Pipeline
//!
//! `decode → structure → resolve → semantics` (together **QUICK**, run on every
//! edit) `→ estimate → lint` (**FULL**, always run on submit).
//!
//! | Stage | Module | State |
//! |---|---|---|
//! | decode | [`decode`] | complete |
//! | structure | [`structure`] | complete |
//! | resolve | [`resolve`] | complete |
//! | semantics | [`semantics`] | complete |
//! | estimate | [`estimate`] | the `$` and `kW` projection and the schedule (S1); mast coverage is S4's |
//! | lint | [`lint`] | targeting's three lints (S1), `W0703` (S2, retired by S3's `vfy6`) and `W0702` (S3); `I0002` is S3's `vfy6`'s or later |
//!
//! FULL's two stages shipped present and empty, deliberately (decisions-log
//! item 82): `verify_plan{depth}` and `report_hash` were complete from day one,
//! so the API shape and the hash contract never change as S1 and S3 fill them,
//! and `submit_plan` runs FULL exactly as spec section 12 says. A FULL report
//! carries QUICK's diagnostics first, in the same order, and then whatever the
//! two FULL stages add. Of that, two codes refuse: `E0601`, spec section 11's
//! "adding draw beyond supply is an error unless 'allow dormant beacons' is
//! set", and from S2 `E0603`, a seal the Ledger cannot price, which
//! `submit_plan` refuses after the verifier (decisions-log item 135 (2) (d)) —
//! `full_finds_what_quick_finds` asserts it.
//!
//! # What the sim refuses, refused here first (S2)
//!
//! From S2 every construct the sim's compile refuses as not at this stage has
//! an error of its own, raised with the structure stage's checks
//! ([`REFUSED_CONSTRUCTS`], keyed by the sim's name for each), and so does a
//! `scout_count` past a beacon's byte (`E0508`), so the editor's verdict and
//! the seal's agree on those (S2's plan, engineering call E8).
//!
//! # S2's constructs (task `vfy2`)
//!
//! Defend's and Attack's settings are checked for what they must write and
//! the ranges of what they write (the structure stage), for the side of the
//! beacons they name (`E0414`, `E0415`) and, for an Attack target, for its
//! freshness: a target named by its handle must rest on a sighting, warned
//! when it is older than the reach window (`W0720`; M7's `reach1`,
//! decisions-log item 355 (1): a Stake stands still), and one seat's
//! commander on a sighting inside the window when the playbook is sealed
//! (`E0418`; spec section 6). The enemy commander with no seat named
//! qualifies without one, with `W0708`: the sim chooses it at launch and holds
//! the force until a fresh sighting exists (S2's `vfy4`), and so does the
//! nearest known enemy beacon, `nearest` with the filter `side: ENEMY_KNOWN`
//! and nothing else, with `W0709` (S2's `atk2`) while the seat remembers
//! none, and `W0720` while its freshest look is older than the window. At a
//! Stake that does not report to the seat the sim reads neither of those
//! looks, so there `W0721` stands in for both, and beside `W0708` (M7's
//! `sense2a`). A target the seat holds only unconfirmed looks of, or one the
//! sim chooses from such looks alone, is `W0724`, beside whatever its age
//! raises: a rumour bars nothing (M8's `rumour0`). A `wall` target's
//! box is required, unturned, anchored inside itself, tall enough and inside
//! its beacon's sphere
//! (`E0101`, `E0511`, `E0417`, `E0512`, `E0416`). The sim's handler ceiling is
//! `E0113`. Defend's and Attack's are refused today by the arm's own refusal as
//! well (`E0012`, `E0013`), until the S2 lanes that give them an effect lift
//! those; the checks stand ready for that day. A wall's checks are live: S2's
//! `site` built the base kit and retired `E0019`, and the sim makes the
//! ground-dependent halves of the box's checks when the row commits.
//!
//! # S3's licence and Spire (task `vfy5`)
//!
//! From S3 the seat's [`Scope`] carries the licences it holds, a beacon's
//! sphere grown by a finished Resonance Spire, and the beacons a Spire stands
//! at, each through a setter of its own and each a `report_hash` input. A
//! `queue_structure` row for the Spire without its licence is `E0507`, and a
//! second Spire at one beacon is `E0513`; both stood behind `E0009`, which
//! refused every `queue_structure` row until S3's `lic` gave the Spire an
//! effect, so the verdict never ran ahead of the sim's compile (S3's plan,
//! E4 and R4). Since `lic`, `E0009` refuses every blueprint but the licensed
//! structures, as the sim's compile does: the Resonance Spire, M7's Sensor Spire
//! and M8's Radio Mast, each of the two with its own licence (`E0507`), and a
//! beacon may hold any number of either. A breach allowed is noted (`I0006`), and a rule an earlier
//! rule wins every time both are true is warned of (`W0702`).
//!
//! # The arithmetic the estimate stage shares
//!
//! [`interface`] (spec section 5's rates) and [`projection`] (the `$` and `kW`
//! the route orders) moved here from `plan-core`, which re-exports both, so the
//! estimate stage could use them without a dependency cycle and the prose, the
//! editor and the verifier price one playbook one way (S1's plan, task
//! `proj`). [`walking`] is the commander's walking as a lower bound, which is
//! all the verifier can say without the pathfinder it never names.
//!
//! # Targeting (S1)
//!
//! From S1 a playbook can name or describe a vent or a seam
//! (docs/design/targeting.md). The verifier checks which arm stands where,
//! the picks' ranks and filters, that a name exists and that `on` stands on a
//! vent, and it lints a description that matches nothing, one an earlier
//! placement may change, and a fixed site beside a vent the seat already
//! covers. It **never ranks**: "nearest" is the sim's and the gateway's, and
//! `tests/confinement.rs`'s `the_verifier_never_ranks` holds this crate to
//! it.
//!
//! # Determinism
//!
//! A report is a pure function of exactly five inputs — playbook bytes,
//! snapshot, rules hash, verifier version and depth — so a pre-check and the
//! check at submit are byte-identical, which is what `report_hash` proves. Two
//! reports compare only within one depth. [`hash`] writes down the encoding and
//! why the seat's [`Scope`] rides with the snapshot.
//!
//! No wall clock, no hash map, no float, no `as` cast: the verifier is
//! deterministic in the same way the sim is, and `tests/confinement.rs` asserts
//! it against this crate's own source text rather than trusting the lints alone.
//!
//! # Diagnostics
//!
//! Modelled on rustc's JSON output: a code, a severity, a JSON Pointer path,
//! related paths, map references, a precise message, a plain-language beginner
//! sentence, and JSON Patch suggestions labelled with how safely they apply.
//! Codes are language-neutral and live in [`catalogue`]; every user-facing
//! string in v1 is English and lives in [`strings`], the verifier's section of
//! the one string table.
//!
//! An out-of-vocabulary construct is **rejected** with a code and a JSON Pointer
//! to the offending node — never silently stripped, on Load as well as on
//! submit (spec sections 10 and 11).
//!
//! # Rules this crate is held to
//!
//! * **No dry runs**, and therefore **no compile-time feature of its own**: only
//!   `crates/sim` defines one, this crate may never enable or transitively reach
//!   it, and `cargo xtask ci` enforces that. Allowed work is pathfinder travel
//!   estimates, interface-time arithmetic, `$` and `kW` projection, placement
//!   legality, selector previews and mast coverage. Forbidden is stepping the
//!   sim, running mandates, programs, combat or construction, modelling enemy
//!   behaviour, or evaluating rule conditions over a projected future.
//! * **Tuning values are data.** Not one limit is a constant here: they are rows
//!   in `rules/rules.v1.json`, read through [`Limits`], and covered by
//!   `rules_hash` (decisions-log item 89).
//!
//! # Using it
//!
//! ```no_run
//! use pharmakos_proto::gp::api::v1::verify_plan::Depth;
//! use pharmakos_sim::knowledge::SeatEconomy;
//! use pharmakos_sim::rules::RulesTable;
//! use pharmakos_sim::tables::SeatId;
//! use pharmakos_verifier::{Input, Scope, verify};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let rules = RulesTable::load(std::path::Path::new("rules/rules.v1.json"))?;
//! let scope = Scope::new(SeatId::new(0), SeatEconomy::default());
//! let playbook = std::fs::read("plan.json")?;
//! let snapshot: Vec<u8> = Vec::new();
//!
//! let input = Input::new(&playbook, &snapshot, &scope, &rules)?;
//! let report = verify(&input, Depth::Full);
//! assert!(report.qualifies || !report.diagnostics.is_empty());
//! # Ok(())
//! # }
//! ```

// A crate that reads a player's text, or a socket's, may not panic on it or
// wrap silently (S3's `vfyq2`, fix pass 1, item 4): the workspace's
// `[lints]` deny `unwrap_used` and `indexing_slicing`, and the crates that
// parse outside input deny these three as well, in the code they ship. A
// test's panic is its failure report, so the `lib` target is held to them
// and the test build is not. Each `#[allow]` of one carries its reason.
#![cfg_attr(
    not(test),
    deny(clippy::panic, clippy::arithmetic_side_effects, clippy::expect_used)
)]

mod blueprints;
pub mod catalogue;
pub mod hash;
pub mod interface;
pub mod limits;
pub mod projection;
pub mod scope;
pub mod strings;
pub mod walking;

mod arc;
mod decode;
mod enums;
mod estimate;
mod lint;
mod network;
mod pointer;
mod recycle;
mod refusals;
mod report;
mod resolve;
mod semantics;
mod sensing;
mod size;
mod structure;
mod tampering;
mod walk;

use pharmakos_proto::gp::api::v1::VerifyReport;
use pharmakos_proto::gp::api::v1::verify_plan::Depth;
use pharmakos_proto::gp::v1::Playbook;
use pharmakos_proto::json;
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::snapshot::{Snapshot, SnapshotError};

pub use arc::rote_spares;
pub use blueprints::{Anchor, BLUEPRINT_SLOTS, BlueprintSlots, slots_for, slots_of};
pub use hash::{HashError, REPORT_HASH_DOMAIN, TOO_LONG_REPORT_DOMAIN, too_long_report_hash};
pub use interface::Rates;

/// A rules table, read and checked by every rules check the verifier makes
/// (S3's `vfyq2`, fix pass 5, item L8): its limits, its interface rates, its
/// prices and its walking rows. The rates' bound against the size budget is
/// the sim loader's (`RulesError::RowPastTheSim`), which built the table.
/// [`Input`] reads its table through [`read_rules`], and a host checks its
/// table with the same call when it starts, so a table the verifier refuses
/// hosts no match.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RulesRead {
    limits: Limits,
    rates: Rates,
    prices: Prices,
    walk: Walk,
}

/// Every rules check the verifier makes, in one call.
///
/// # Errors
///
/// The first [`RulesGap`] the table has.
pub fn read_rules(rules: &RulesTable) -> Result<RulesRead, RulesGap> {
    let limits = Limits::from_rules(rules)?;
    // A table whose rows could pass the sim's `i32` never gets here: the
    // sim's loader, which built `rules`, refuses it (S3's `p3fix`).
    let rates = Rates::from_rules(rules)?;
    Ok(RulesRead {
        limits,
        rates,
        prices: Prices::from_rules(rules)?,
        walk: Walk::from_rules(rules)?,
    })
}
pub use limits::{CONDITION_MAX_DEPTH, CONDITION_MAX_NODES, Limits, RulesGap};
pub use projection::{Prices, Projection, ProjectionError};
pub use refusals::{REFUSED_CONSTRUCTS, code_for_construct};
pub use report::{
    ARGUMENT_BYTES_MAX, ARGUMENT_WORDS_BYTES_MAX, Cuts, DIAGNOSTIC_FRAMING_BYTES,
    ENGINE_ARGUMENT_BYTES_MAX, MAP_REF_BYTES, MAX_FIXES, MAX_MAP_REFS, MAX_PER_CODE,
    MAX_POINTER_BYTES, MAX_RELATED, ONCE_PER_REPORT, PATCH_BYTES_MAX, QUOTED_CHAR_JSON_BYTES_MAX,
    ReportFault, argument_bytes_max, bounded, diagnostic_bytes, diagnostic_bytes_max, json_bytes,
};
pub use scope::{
    Doubt, FeatureKind, KnownBeacon, KnownCable, KnownFeature, KnownGun, Ownership, Roll, Scope,
    ScopeError, Sighted, Sighting, StakeHoldfast,
};
pub use size::size_units;
pub use structure::omitted_roe;
pub use walking::Walk;

/// The longest playbook text a player's file may be, in characters (S3's
/// `vfy6`, follow-up D).
///
/// PLACEHOLDER: a playbook's 512 KiB of characters — owner, at hardening.
///
/// **It is a cap on the text the player wrote**, so whitespace can decide the
/// verdict: the same playbook written compactly can be within it and written
/// with indentation past it. A playbook at item 94's 128-unit size budget is
/// within it compactly (the route shape P1 is measured at is 152,522
/// characters) and past it in its canonical spelling (855,637 characters). It
/// is a bound on what is read, not a game rule, so it is not a rules-table
/// row, for the same reason the gateway's rate limits are not. It moved here
/// from the gateway's `surface::planning`, where a re-export still names it,
/// so that the boundaries a player's text enters by read one definition:
/// `plan-core`'s `verify_jsonc`, `gamectl verify` and `gamectl scenario run`,
/// and the gateway's methods.
///
/// **It is not the only bound on every boundary.** Over the gateway's socket a
/// message is at most 256 KiB (`crates/gateway/src/frame.rs`'s
/// `MAX_MESSAGE_BYTES`), which binds first: a text between the two is refused
/// by the transport before this cap is asked. In process and from a file this
/// cap is the one that binds. Reconciling the two numbers is the owner's, at
/// hardening, with the rest of the transport's.
///
/// **It bounds the text the player wrote, never the bytes handed to
/// [`Input::new`].** `plan-core` hands the verifier the canonical form, which
/// is indented a level for every message it nests and runs to several times
/// the compact text, so a cap on the canonical bytes would refuse a legal
/// file. The boundary that holds the player's text asks [`is_too_long`], and
/// reports a text past the cap through [`Input::too_long`], as `E0029`,
/// without reading it further. [`Input::new`]'s own bound is the backstop
/// [`MAX_CANONICAL_BYTES`].
pub const MAX_PLAYBOOK_CHARS: usize = 512 * 1024;

/// The most canonical text one character of a player's text can become:
/// measured 14.52 on the deepest chain the codec reads (handlers whose `when`
/// is `not` within `not` to the 64-level nesting limit, each level indented
/// two spaces more), with headroom. A string's characters grow at most six
/// times (a `\u` escape), and a structured file's about 5.7 times at the size
/// budget.
pub const CANONICAL_GROWTH: usize = 16;

/// The longest bytes [`Input::new`] takes (S3's `vfy6`, the review of PR
/// #179): the canonical text of the longest player's text
/// ([`MAX_PLAYBOOK_CHARS`] times [`CANONICAL_GROWTH`]), a backstop for a
/// caller that hands the verifier bytes no boundary has bounded. Past it
/// [`Input::new`] answers [`InputError::Oversize`].
pub const MAX_CANONICAL_BYTES: usize = MAX_PLAYBOOK_CHARS * CANONICAL_GROWTH;

/// The most bytes a boundary need read of a file to answer [`is_too_long`]:
/// four bytes is the longest UTF-8 spells a character in, so a file with more
/// is past the cap whatever it holds ([`is_too_long_in_bytes`]).
pub const MAX_PLAYBOOK_READ: usize = MAX_PLAYBOOK_CHARS * 4;

/// Whether a player's text is past [`MAX_PLAYBOOK_CHARS`].
///
/// Counts characters only when the text's bytes are past the cap, so a text
/// within it in bytes costs one comparison; a longer one is counted up to one
/// character past the cap and no further. Whitespace counts like any other
/// character: the question is about the text as written, not the playbook it
/// spells.
#[must_use]
pub fn is_too_long(text: &str) -> bool {
    text.len() > MAX_PLAYBOOK_CHARS && text.chars().nth(MAX_PLAYBOOK_CHARS).is_some()
}

/// Whether a text of `bytes` bytes is past [`MAX_PLAYBOOK_CHARS`] whatever it
/// holds, so a boundary reading a file can refuse it without reading it all.
#[must_use]
pub const fn is_too_long_in_bytes(bytes: usize) -> bool {
    bytes > MAX_PLAYBOOK_READ
}

/// This build of the verifier, opaque and hashed.
///
/// One of the five inputs to `report_hash`, so **changing it moves every report
/// hash in the project** — which is the point: a report is only comparable with
/// another report from the same verifier. It is a string rather than a number so
/// that a build can say what it is rather than only that it differs.
///
/// PLACEHOLDER: how this string is derived once there are releases — owner, the wk-35.5 v0.1 gate.
///
/// A version, a build identity, or both, decided with the rest of the
/// versioning. Until then it names the stage that produced
/// it, and the report goldens move when it moves. `0.1.0-s1` from S1's
/// estimate stage (task `proj`): a FULL report from that build found what the
/// skeleton's empty stage could not. `0.1.0-s2` from S2's first verifier lane
/// (task `vfy1`): this build refuses, by a code of its own, every construct
/// the sim refuses at the seal (`E0009` to `E0017`, the plan's E8), an
/// enum number this build does not name (`E0018`), a
/// `scout_count` past a beacon's byte (`E0508`) and a seal the Ledger cannot
/// price (`E0603`), so its reports are not comparable with S1's either.
/// `0.1.0-s2.2` from S2's second verifier lane (task `vfy2`): this build
/// checks Defend's and Attack's settings, a wall's box and an Attack target's
/// freshness, prices the new fields, refuses more handlers than the sim
/// compiles, and notes an omitted `roe` and a repair threshold of 0, so its
/// reports are not comparable with `0.1.0-s2`'s. `0.1.0-s2.3` from S2's
/// threat estimate's verifier lane (task `vfy3`): this build notes a move that
/// avoids known threats with no enemy beacon in sight (`I0005`), reads an
/// omitted `roe` by writ, and refuses a half-written area, so its reports are
/// not comparable with `0.1.0-s2.2`'s. `0.1.0-s2.4` from S2's `vfy4`: this
/// build qualifies an `enemy_commander` Attack target with no seat named and
/// no fresh sighting, with `W0708` in place of `E0418`, so its reports are not
/// comparable with `0.1.0-s2.3`'s. `0.1.0-s2.5` from S2's `atk2`: this build
/// qualifies the nearest known enemy beacon (`nearest` with the filter
/// `side: ENEMY_KNOWN` and nothing else) as an Attack target, lifting `E0015`
/// for that one selector, and warns of one with no fresh sighting (`W0709`),
/// so its reports are not comparable with `0.1.0-s2.4`'s. `0.1.0-s3.1` from
/// S3's `vfy5`: the seat's view carries its licences, its grown spheres and
/// the beacons a Spire stands at; this build refuses a licensed blueprint
/// queued without its licence (`E0507`) and a second Resonance Spire at one
/// beacon (`E0513`), both behind `E0009`, reads a grown sphere for `E0403`
/// and `E0416`, notes a breach allowed (`I0006`) and warns of a rule an
/// earlier rule wins every time both are true (`W0702`), so its reports are
/// not comparable with `0.1.0-s2.5`'s. `0.1.0-s3.2` from S3's `lic`: a
/// `queue_structure` row for the Resonance Spire is no longer refused by
/// `E0009`, which now refuses every other blueprint, as the sim's compile
/// does, so its reports are not comparable with `0.1.0-s3.1`'s.
/// `0.1.0-s3.3` from S3's `vfy6`: this build checks the parameters of S3's
/// predicates and `toward` behind `E0020` to `E0028` (`E0209`, `E0210`,
/// `E0420`, `E0506`, and the codes every predicate's parameters already
/// had), resolves `toward`'s named feature (`E0412`), refuses an unset beacon
/// reference in a predicate, a protect list or an Attack target (`E0111`),
/// and notes an absent `on_fail` and a `max_deaths_before_fallback` of 0
/// (`I0003`, S3's plan, decision 8), and refuses an enemy beacon's handle
/// anywhere but an Attack target (`E0421`, which retires `W0703`), so its
/// reports are not comparable with
/// `0.1.0-s3.2`'s. `0.1.0-s3.4` from S3's `pred`: the sim's compile gives the
/// eight predicates and `toward` their effect, so this build retires `E0020`
/// to `E0028` and qualifies each construct the checks `vfy6` built behind
/// them pass, so its reports are not comparable with `0.1.0-s3.3`'s.
/// `0.1.0-s3.5` from S3's `vfyq2`: this build offers a Fix for `E0209` on a
/// `KNOWN_WITHIN` with no window, and reads a player's text through one
/// grammar with the JSONC reader, so a block comment that never closes is
/// `E0001` where it opens, a value inside exactly 64 containers is read as
/// the codec reads it, and a key written twice is refused at its own
/// opening quote; its reports are not comparable with `0.1.0-s3.4`'s. The
/// same unreleased bump carries the rest of the lane's fix passes, one bump
/// per lane: the structure stage refuses, at QUICK, the blocks the sim's
/// compile requires and which once qualified at FULL and then failed to
/// compile (`E0101` for a fallback `patrol` with no waypoint, an
/// `add_build_target` row with no `target`, and a Build target or a
/// `remove_build_target` row with no `anchor`; `E0111` for an anchor naming
/// no place); a number written with a leading zero is refused where it is
/// written, as the codec refuses it; every piece of a player's text a report
/// shows is quoted, with the characters that reorder or hide text escaped
/// (`json::grammar::quoted`); and `E0114`, a route past the sim's own step
/// ceiling (fix pass 3b). The bound on the interface rates is not the
/// verifier's: the sim's loader refuses a table whose rates let a row run
/// past the sim's `i32` (`RulesError::RowPastTheSim`, S3's `p3fix`, which
/// retired the verifier's own `RulesGap::RowPastTheSim`), and the verifier
/// is only ever handed a table the loader took. `0.1.0-s3.6` from S3's
/// `retreat` (decisions-log item 177 (3)): `MandateSettings.retreat_hp_pct`
/// carries presence, so this build prices a written 0 (retreat off) as one
/// field of its edit, where `0.1.0-s3.5` read it as unwritten, and its reports
/// are not comparable with `0.1.0-s3.5`'s. `0.1.0-s3.7` from S3's `vcap`
/// (decisions-log item 183 (4)): a report lists at most [`MAX_PER_CODE`] of
/// one code and closes with one `I0007` per code it left diagnostics out of,
/// and a decode diagnostic's pointer is bounded ([`MAX_POINTER_BYTES`]), so
/// its reports are not comparable with `0.1.0-s3.6`'s. `0.1.0-s3.8` from S3's
/// `presence7` (decisions-log item 184 (3)): `scout_count`, `dig_max_depth`
/// and `pillar_spacing` carry presence and four lists gain a `clear_*` flag,
/// so this build prices a written 0 and a set clear as one field each, raises
/// `E0515` for a misplaced clear, and gives `pillar_spacing`'s `I0003` its
/// Fix; its reports are not comparable with `0.1.0-s3.7`'s. `0.1.0-s3.9`
/// from S3's `leftout` (decisions-log item 183 (5)): a report says what its
/// per-code cap left out as typed data, `VerifyReport.left_out`, beside the
/// closing `I0007`s, so the same five inputs give different report bytes and
/// its reports are not comparable with `0.1.0-s3.8`'s. `0.1.0-s4.0` from
/// S4's `defeat` (the defeat rule, decisions-log item 235): the `on_death`
/// block and the `cmdr_deaths` predicate are retired, so this build refuses
/// either by name (`E0003`) where `0.1.0-s3.9` read them, no longer requires
/// the block (`E0101`), and no longer raises `E0111` or `I0003` about it; its
/// reports are not comparable with `0.1.0-s3.9`'s. `0.1.0-s4.1` from the
/// build sites' first lane (one building per column, decisions-log item
/// 246): it warns of a Build target or a `place_beacon` site on the column
/// of one of the seat's own beacons (`E0422`) and of two Build targets one
/// step writes on one column (`W0714`), and the snapshot it is handed holds
/// each Build target's wait, so its reports are not comparable with
/// `0.1.0-s4.0`'s. `0.1.0-s4.2` from the build sites' second lane (a Build
/// target stands on the ground, decisions-log item 247): a seat holds one
/// point target per column, so `W0714` reads only point targets, a
/// `remove_build_target` row clears every target the step wrote on its
/// column, and a wall beside a point target on one column says nothing,
/// since the wall passes over it; its reports are not comparable with
/// `0.1.0-s4.1`'s. `0.1.0-s4.3` from the structure recycle (decisions-log
/// item 249): it reads the `recycle_structure` row, prices it at
/// `interface_times.recycle_structure_ms`, refuses one with no voxel
/// (`E0101`) or a voxel off the map (`E0402`), and warns of one whose column
/// holds no structure it can recycle (`W0503`); and the rules table its
/// reports hash holds the new row, so they are not comparable with
/// `0.1.0-s4.2`'s. `0.1.0-s4.4` from the visit-turn polish (decisions-log
/// item 250): an install row's turn, a recycle or a Build settings row
/// silences a standing Sentry's arc warning only at a visit that reaches it
/// (its home beacon, or a selector's), as the sim finds the Sentry by its
/// column and its home beacon; a turn of a Sentry the playbook raises at
/// another named beacon is not read; and the warning says the turn is at a
/// visit to its beacon. Its reports are not comparable with `0.1.0-s4.3`'s.
/// `0.1.0-s4.5` from the card-heavy case (decisions-log item 254): every
/// interface row costs at least one size unit, so a playbook of rows that
/// carry nothing now counts toward the budget, and one past it is refused
/// (`E0110`) where `0.1.0-s4.4` passed it. Its reports are not comparable with
/// `0.1.0-s4.4`'s. `0.1.0-s4.6` from slice 3's network checks (decisions-log
/// item 268): a commission no hand vouch can precede (`E0521`) and a cable
/// run that leaves every laying Stake's holding (`E0520`) are refused where
/// `0.1.0-s4.5` passed them, and the network is warned of. Its reports are
/// not comparable with `0.1.0-s4.5`'s. `0.1.0-s4.7` prices a `cable` target
/// (decisions-log item 270), which `0.1.0-s4.6` left unpriced, so a cable's
/// `$` now counts in the estimate's checks. `0.1.0-s4.8` reads the rotes a
/// Stake may run for the arc warnings (decisions-log item 280): a row that
/// installs a rote sparing the seat's own units, or a vouch under a rote that
/// spares them at Vouched, no longer raises a warning `0.1.0-s4.7` raised, and
/// a facing written once such a row has run is not warned on, and a warning
/// that stands may say which rote runs until the row; an install of another
/// machine's rote is not read, and a row at a Stake the file does not name no
/// longer makes every Stake a hazard. Its reports are not comparable with
/// `0.1.0-s4.7`'s. `0.1.0-s4.9` prices each cable a route names once, by its
/// run's columns (none for a cable the snapshot holds as whole), within its
/// holders' cap, where `0.1.0-s4.8` charged item 270's bound a target, and
/// `W0602` says "up to" (decisions-log item 291): a figure `0.1.0-s4.8` warned
/// on may now pass. Its reports are not comparable with `0.1.0-s4.8`'s.
/// `0.1.0-s4.10` reads every gun for the danger warnings (M3's `gun2`;
/// decisions-log items 299 and 301 (4)): the autocannon's and the mortar's
/// reach and the core's gun are warned on as the Sentry's arc is, a spared
/// mortar whose blast reaches the seat's own is noted (`I0008`), the Fix
/// installs the gun's kin rote, and the arc warnings' and `W0504`/`W0505`'s
/// words name the gun. Its reports are not comparable with `0.1.0-s4.9`'s.
/// `0.1.0-s4.11` reads a Stake that is a ward as Vouched in force and prices
/// the underwrite press (M4's `sur0`; decisions-log item 314 (6)): a card
/// `0.1.0-s4.10` warned would be skipped at a ward now runs. Its reports are
/// not comparable with `0.1.0-s4.10`'s. `0.1.0-s4.12` is surety's Ledger
/// (M4's `sur2`; decisions-log item 317): an underwrite with no hand vouch
/// before it is refused or warned as a commission is, a rote's cards at a
/// ward are no longer warned skipped, and the warnings `W0508` and `W0509`
/// name the one guarantor a ward's Vouched rests on. Its reports are not
/// comparable with `0.1.0-s4.11`'s. `0.1.0-s4.13` reads study (M5's
/// `study2`; decisions-log item 327): a Proving House planned at a Stake
/// below Vouched, which no row of the playbook vouches for, is warned
/// (`W0510`, with a Fix that vouches first, or `W0511` at a Stake the
/// playbook places). Its reports are not comparable with `0.1.0-s4.12`'s.
/// `0.1.0-s4.14` reads tampering (M6's `tamp0`; decisions-log item 339): a
/// `tamper` row out of its place is refused (`E0528` to `E0530`), a visit to
/// an enemy's beacon that holds one is no longer `E0405`, and that code's
/// words name the row. Its reports are not comparable with `0.1.0-s4.13`'s.
/// `0.1.0-s4.15` reads an unconfirmed contact (M6's `tamp1m`; decisions-log
/// item 342): a card that fires at one, or marks what the network marked, is
/// refused (`E0531`). Its reports are not comparable with `0.1.0-s4.14`'s.
/// `0.1.0-s4.16` warns of tampering before the Push (M6's `tamp2`;
/// decisions-log item 343): a Stake in doubt no row scans (`W0512`), a Stake
/// stood down whose key-core no gun that fires covers (`W0513`), and a
/// `tamper` row whose work keeps the commander where an enemy gun the seat
/// has seen may fire (`W0719`); it says by which grade a whole Stake's strip
/// is priced (`I0009`); and a gun the snapshot shows stripped is read on its
/// basic rote by the arc warnings. Its reports are not comparable with
/// `0.1.0-s4.15`'s. `0.1.0-s4.17` lets a raid go on an old look of a Stake
/// (M7's `reach1`; decisions-log item 355 (1)): an Attack target naming an
/// enemy beacon seen longer ago than the reach window, or the nearest known
/// one when the freshest look is that old, qualifies with a warning
/// (`W0720`), in place of `E0418` for a named one and of `W0709` for the
/// nearest known one, and `W0709` and `E0418` say so in their words. Its reports are not comparable with `0.1.0-s4.16`'s.
/// `0.1.0-s4.18` reads a structure in sight (M7's `sense1b2-marks`): a card
/// that does anything but mark one is refused (`E0532`). Its reports are not
/// comparable with `0.1.0-s4.17`'s. `0.1.0-s4.19` reads the seat's picture as
/// its machines will (M7's `sense2a`): an Attack target the sim chooses at a
/// Stake that does not report to the seat is warned of that (`W0721`), in
/// place of `W0709` and `W0720`; a mortar left to fire on marks over the
/// seat's own raid (`W0722`) and a wall as high as a gun's eye (`W0723`) are
/// warned of; and the words on an old look say when the seat was told of it
/// too, where that was later. Its reports are not comparable with
/// `0.1.0-s4.18`'s. `0.1.0-s4.20` reads one list of the seat's guns (M7's
/// `sense2b`): a gun raised in place of one the route recycles is read by
/// every gun warning, where only `W0722` and `W0723` read it, and a gun that
/// goes with a Stake the route recycles, or whose Build target the route
/// drops, is read by none; and `W0723` reads a gun raised `on` a feature, at
/// the height the seat believes the feature stands at, which the arc warnings
/// on such a gun show on the map. Its reports are not comparable with
/// `0.1.0-s4.19`'s. `0.1.0-s4.21` reads a vent or a seam as open or lost by
/// what the seat was told (M7's `sense1c-reads`), and `W0704`, `W0708` and
/// `W0709` say so: what matches is what the seat knows of, and the nearest is
/// the one walked to soonest. Its reports are not comparable with
/// `0.1.0-s4.20`'s. `0.1.0-s4.22` knows the Sensor Spire (M7's
/// `sense1d-contract`): it is queued, priced and asked about as the Resonance
/// Spire is, and refused without its own licence (`E0507`). Its reports are not
/// comparable with `0.1.0-s4.21`'s. `0.1.0-s4.23` reads which looks are only
/// rumour (M8's `rumour0`): an Attack target the seat holds nothing but
/// unconfirmed looks of is warned of (`W0724`), and still qualifies. Its
/// reports are not comparable with `0.1.0-s4.22`'s. `0.1.0-s4.24` knows the
/// Radio Mast (M8's `mast0`): queued, priced and asked about as the Sensor
/// Spire is, and refused without its own licence. Its reports are not
/// comparable with `0.1.0-s4.23`'s. `0.1.0-s4.25` knows what a rule may ask of
/// gunfire heard near a place (M8's `ears4`): `heard_near`, whose `VOICE` is refused
/// (`E0032`) and which alone measures from the commander (`E0423`), and says of a window
/// longer than a sound is kept that it reaches no farther (`W0725`). Its reports are
/// not comparable with `0.1.0-s4.24`'s. `0.1.0-s4.26` knows the key of the air (M8's
/// `voice2a`): a press that puts a Stake on the air, priced by its page, whose length is
/// one the rules list (`E0533`); and what a Stake and its units may say by radio
/// (`gp.v1.SayRow`), each kind once (`E0534`), a murmur and nothing louder (`E0033`), and
/// never from cover (`E0034`). Its reports are not comparable with `0.1.0-s4.25`'s.
pub const VERIFIER_VERSION: &str = "0.1.0-s4.26";

/// Everything one verification is a function of, apart from the depth.
///
/// Built once per call. [`Input::new`] is fallible because the rules table may
/// not carry a block the checks read, and a verifier that substituted zeroes for
/// a missing size budget would reject every playbook ever written; and because
/// an input with no encoding has no report hash ([`HashError`]), which is
/// found here rather than half-way through a report.
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    playbook: &'a [u8],
    /// What the caller handed beside `playbook`: nothing, the message decoded
    /// from exactly it, or the refusal its one decode found; so the decode
    /// stage reads it at most once.
    handed: decode::Handed<'a>,
    snapshot: &'a [u8],
    scope: &'a Scope,
    rules: &'a RulesTable,
    rules_hash: u64,
    limits: Limits,
    rates: Rates,
    prices: Prices,
    walk: Walk,
    report_hashes: hash::ReportHashes,
    /// A player's text past [`MAX_PLAYBOOK_CHARS`], from [`Input::too_long`]:
    /// the report is `E0029` alone.
    too_long: bool,
}

/// Why an [`Input`] could not be assembled.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum InputError {
    /// The rules table does not carry a block the checks read, or carries one
    /// out of range.
    Rules(RulesGap),
    /// An input has no encoding for `report_hash`: a byte string or a list
    /// past the encoding's `u32` length prefix.
    Unhashable(HashError),
    /// The seat's view holds a fact that cannot hold against the rules table
    /// ([`Scope::check`]): a radius at or below the base sphere, or a radius
    /// or Spire left behind for a beacon that is no longer the seat's own.
    View(ScopeError),
    /// The playbook bytes are past [`MAX_CANONICAL_BYTES`]: longer than the
    /// canonical text of any player's text within [`MAX_PLAYBOOK_CHARS`], so
    /// no boundary bounded them (S3's `vfy6`).
    Oversize {
        /// Their length.
        bytes: usize,
        /// [`MAX_CANONICAL_BYTES`].
        max: usize,
    },
}

/// An input refusal's words are a size, a rules gap, a hash refusal or a
/// view's refusal, each engine words (S3's `vfyq2`, fix pass 3, item M2
/// (d)); none reads the playbook's text.
impl pharmakos_proto::json::grammar::EngineWords for InputError {}
impl pharmakos_proto::json::grammar::door::EngineSeal for InputError {}

impl core::fmt::Display for InputError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            InputError::Oversize { bytes, max } => write!(
                formatter,
                "the playbook bytes are {bytes} long, past the {max} the canonical text of the \
                 longest player's text can be"
            ),
            InputError::Rules(gap) => write!(formatter, "{gap}"),
            InputError::Unhashable(error) => write!(formatter, "{error}"),
            InputError::View(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for InputError {}

impl From<RulesGap> for InputError {
    fn from(gap: RulesGap) -> InputError {
        InputError::Rules(gap)
    }
}

impl From<HashError> for InputError {
    fn from(error: HashError) -> InputError {
        InputError::Unhashable(error)
    }
}

impl<'a> Input<'a> {
    /// Assemble the inputs.
    ///
    /// `playbook` is the **exact bytes** a report is wanted about: canonical or
    /// plain `gp.v1` proto JSON as UTF-8. The verifier decodes what it hashes
    /// and hashes what it decodes. JSONC comment stripping, canonicalisation and
    /// the byte-exact round trip are `plan-core`'s and happen before this call
    /// (decisions-log item 74).
    ///
    /// `snapshot` is the seat's frozen planning snapshot as
    /// `pharmakos_sim::snapshot::Snapshot` postcard bytes. The verifier treats
    /// it as opaque — it is one of the five hashed inputs, and the seat's view
    /// of it is `scope`.
    ///
    /// # Errors
    ///
    /// [`InputError::Rules`] when the rules table does not carry a block the
    /// checks read — the verifier's limits, the interface rates, the prices
    /// and the commander's walking rows — or carries one out of range;
    /// [`InputError::Unhashable`] when the playbook, the snapshot or a list or
    /// string in the view is past `report_hash`'s `u32` length prefix;
    /// [`InputError::View`] when the view's per-beacon facts do not hold
    /// against the rules table's base sphere ([`Scope::check`]); and
    /// [`InputError::Oversize`] when the playbook is past
    /// [`MAX_CANONICAL_BYTES`], the backstop behind the boundaries'
    /// [`MAX_PLAYBOOK_CHARS`].
    pub fn new(
        playbook: &'a [u8],
        snapshot: &'a [u8],
        scope: &'a Scope,
        rules: &'a RulesTable,
    ) -> Result<Input<'a>, InputError> {
        Input::assemble(
            playbook,
            decode::Handed::Bytes,
            snapshot,
            scope,
            rules,
            false,
        )
    }

    /// [`Input::new`] for a playbook already canonicalised (S3's `vfyq2`):
    /// the bytes handed over, and `report_hash` taken over, are its canonical
    /// text, exactly as [`Input::new`] given that text; and the decode stage
    /// reads the message canonicalising decoded, rather than decoding the text
    /// a second time. A [`json::Canonicalised`] is made only by decoding, so
    /// its text and its message cannot disagree.
    ///
    /// # Errors
    ///
    /// As [`Input::new`].
    pub fn canonical(
        playbook: &'a json::Canonicalised<Playbook>,
        snapshot: &'a [u8],
        scope: &'a Scope,
        rules: &'a RulesTable,
    ) -> Result<Input<'a>, InputError> {
        Input::assemble(
            playbook.text().as_bytes(),
            decode::Handed::Decoded(playbook.decoded()),
            snapshot,
            scope,
            rules,
            false,
        )
    }

    /// [`Input::new`] for a text whose one decode refused it (S3's `vfyq2`):
    /// the bytes handed over, and `report_hash` taken over, are `playbook`,
    /// exactly as [`Input::new`] given them; and the decode stage reports the
    /// refusal it is handed, with the tree that decode kept, rather than
    /// reading the bytes again. `refused` must be the refusal of exactly
    /// `playbook`: `plan-core`'s `verify_jsonc` makes both from one decode,
    /// and its differential tests hold the report to [`Input::new`]'s.
    ///
    /// # Errors
    ///
    /// As [`Input::new`].
    pub fn refused(
        playbook: &'a [u8],
        refused: &'a json::Refused,
        snapshot: &'a [u8],
        scope: &'a Scope,
        rules: &'a RulesTable,
    ) -> Result<Input<'a>, InputError> {
        Input::assemble(
            playbook,
            decode::Handed::Refused(refused),
            snapshot,
            scope,
            rules,
            false,
        )
    }

    /// The input for a player's text past [`MAX_PLAYBOOK_CHARS`] (S3's `vfy6`):
    /// the boundary that holds the text asked [`is_too_long`] or
    /// [`is_too_long_in_bytes`], and hands over none of it. [`verify`] reports
    /// `E0029` and nothing else, at either depth, and decodes nothing.
    ///
    /// The report's hash is over the snapshot, the view, the rules table, this
    /// build and the depth, under a domain of its own
    /// ([`hash::TOO_LONG_REPORT_DOMAIN`]), so it is a pure function of its
    /// inputs and no playbook's report can share it.
    ///
    /// # Errors
    ///
    /// As [`Input::new`], for the inputs it still takes.
    pub fn too_long(
        snapshot: &'a [u8],
        scope: &'a Scope,
        rules: &'a RulesTable,
    ) -> Result<Input<'a>, InputError> {
        Input::assemble(&[], decode::Handed::Bytes, snapshot, scope, rules, true)
    }

    fn assemble(
        playbook: &'a [u8],
        handed: decode::Handed<'a>,
        snapshot: &'a [u8],
        scope: &'a Scope,
        rules: &'a RulesTable,
        too_long: bool,
    ) -> Result<Input<'a>, InputError> {
        if playbook.len() > MAX_CANONICAL_BYTES {
            return Err(InputError::Oversize {
                bytes: playbook.len(),
                max: MAX_CANONICAL_BYTES,
            });
        }
        let rules_hash = rules.rules_hash();
        let RulesRead {
            limits,
            rates,
            prices,
            walk,
        } = read_rules(rules)?;
        scope
            .check(limits.beacon_sphere_radius_voxels())
            .map_err(InputError::View)?;
        Ok(Input {
            playbook,
            handed,
            snapshot,
            scope,
            rules,
            rules_hash,
            limits,
            rates,
            prices,
            walk,
            report_hashes: hash::ReportHashes::new(
                if too_long {
                    hash::Subject::TooLong
                } else {
                    hash::Subject::Playbook(playbook)
                },
                snapshot,
                scope,
                rules_hash,
                VERIFIER_VERSION,
            )?,
            too_long,
        })
    }

    /// The playbook bytes, exactly as handed in.
    #[must_use]
    pub const fn playbook(&self) -> &'a [u8] {
        self.playbook
    }

    /// The snapshot bytes, exactly as handed in.
    #[must_use]
    pub const fn snapshot(&self) -> &'a [u8] {
        self.snapshot
    }

    /// The seat's view of that snapshot.
    #[must_use]
    pub const fn scope(&self) -> &'a Scope {
        self.scope
    }

    /// The rules table this verification is against.
    #[must_use]
    pub const fn rules(&self) -> &'a RulesTable {
        self.rules
    }

    /// The numbers the checks compare against.
    #[must_use]
    pub const fn limits(&self) -> &Limits {
        &self.limits
    }

    /// Spec section 5's interface rates, which the estimate stage prices a
    /// visit and a deploy at.
    #[must_use]
    pub const fn rates(&self) -> &Rates {
        &self.rates
    }

    /// The rules table's prices, which the estimate stage projects `$` and
    /// `kW` with.
    #[must_use]
    pub const fn prices(&self) -> &Prices {
        &self.prices
    }

    /// The commander's walking rows, which the estimate stage bounds a leg
    /// with.
    #[must_use]
    pub const fn walk(&self) -> &Walk {
        &self.walk
    }

    /// `rules_hash`, computed once when the input was assembled.
    #[must_use]
    pub const fn rules_hash(&self) -> u64 {
        self.rules_hash
    }

    /// The snapshot, decoded.
    ///
    /// The QUICK stages read the [`Scope`] rather than the snapshot and never
    /// call this. The estimate stage does, for the one fact the snapshot
    /// carries and the view does not: the coming segment's length (spec
    /// section 3). The fact that the bytes are a snapshot is checkable by the
    /// caller, and by a test, without this crate guessing.
    ///
    /// # Errors
    ///
    /// As [`Snapshot::from_bytes`]: the bytes are not a snapshot, or are one
    /// this build cannot read.
    pub fn decode_snapshot(&self) -> Result<Snapshot, SnapshotError> {
        Snapshot::from_bytes(self.snapshot)
    }
}

/// Inspect a seal.
///
/// Runs the pipeline to `depth` and returns the report the gateway hands back
/// unchanged. `DEPTH_UNSPECIFIED` is read as `FULL`, which is `verify_plan`'s
/// documented default and what `submit_plan` always runs (spec sections 11 and
/// 12); the depth the report carries and hashes is the one that actually ran,
/// never the one that was asked for.
///
/// Never fails and never panics: everything a playbook can be wrong about comes
/// back as a diagnostic, which is the difference between a verifier and a
/// parser.
#[must_use]
pub fn verify(input: &Input<'_>, depth: Depth) -> VerifyReport {
    verify_counted(input, depth).report
}

/// A report, and the builder's own facts beside it. What the per-code cap
/// ([`MAX_PER_CODE`]) left out is the report's own `left_out` field (S3's
/// `leftout`; decisions-log item 183 (5)): one `gp.api.v1.LeftOut` per code,
/// in code order, each the fact the report's closing `I0007` for that code is
/// rendered from.
#[derive(Clone, PartialEq, Debug)]
pub struct Counted {
    /// The report, exactly as [`verify`] returns it.
    pub report: VerifyReport,
    /// What was cut to keep each diagnostic within its bound.
    pub cuts: Cuts,
    /// The report builder's own failures; empty, by construction.
    pub faults: Vec<ReportFault>,
}

/// [`verify`], with the builder's cuts and faults beside the report.
#[must_use]
pub fn verify_counted(input: &Input<'_>, depth: Depth) -> Counted {
    verify_counted_at_cap(input, depth, MAX_PER_CODE)
}

/// [`verify_counted`] with a report that lists at most `cap` diagnostics of
/// one code in place of [`MAX_PER_CODE`]: for a comparison of reports with
/// the cap and without it (`NonZeroU32::MAX`), which holds the verdict and every
/// code's total equal. Every caller that answers a seat uses
/// [`verify`]; this report's `report_hash` is the same input's, so it is
/// never one to hand a seat.
#[must_use]
pub fn verify_counted_at_cap(
    input: &Input<'_>,
    depth: Depth,
    cap: core::num::NonZeroU32,
) -> Counted {
    let depth = match depth {
        Depth::Unspecified | Depth::Full => Depth::Full,
        Depth::Quick => Depth::Quick,
    };
    let limits = input.limits();
    let mut out = report::Builder::with_cap(cap);

    let mut units: u32 = 0;
    let mut fingerprint: Vec<u8> = Vec::new();

    if input.too_long {
        out.emit(report::Diag::new("E0029", pointer::ROOT).arg("max", MAX_PLAYBOOK_CHARS));
    } else if let Some(decoded) = decode::run(input.playbook, input.handed, &mut out) {
        let playbook = &decoded.playbook;
        units = size::size_units(playbook);
        // An `Err` has already been reported as `E0030`, an error, so the
        // report carries no fingerprint and does not qualify.
        if let Ok(digest) = decoded.fingerprint {
            // `to_field` rather than `to_be_bytes` here: `crates/proto`'s
            // `fingerprint` module owns "eight big-endian bytes" (item 77), and
            // a rule with one home cannot drift between its callers.
            fingerprint = pharmakos_proto::fingerprint::to_field(digest);
        }
        structure::run(playbook, limits, &mut out);
        refusals::run(playbook, &mut out);
        let symbols = resolve::run(playbook, input.scope, &mut out);
        semantics::run(playbook, input.scope, limits, &symbols, &mut out);
        if depth == Depth::Full {
            // Decoded once, for the three stages that read it: the coming
            // segment's length, the Sentries that stand, and the structures
            // and Build targets a recycle row may find.
            let snapshot = input.decode_snapshot();
            estimate::run(playbook, input, &snapshot, &mut out);
            lint::run(playbook, input.scope, limits, &symbols, &mut out);
            arc::run(playbook, input.scope, &snapshot, limits, units, &mut out);
            network::run(playbook, input.scope, &snapshot, limits, units, &mut out);
            recycle::run(playbook, input.scope, &snapshot, limits, &mut out);
            tampering::run(
                playbook,
                input.scope,
                input.rates(),
                input.walk().interface_range(),
                limits,
                units,
                &mut out,
            );
        }
    }

    let report_hash = input.report_hashes.at(depth);
    let qualifies = !out.has_errors();
    let report::Finished {
        diagnostics,
        left_out,
        cuts,
        faults,
    } = out.finish();

    let report = VerifyReport {
        qualifies,
        depth: i32::from(depth),
        diagnostics,
        report_hash: report_hash.to_be_bytes().to_vec(),
        rules_hash: input.rules_hash.to_be_bytes().to_vec(),
        plan_fingerprint: fingerprint,
        verifier_version: VERIFIER_VERSION.to_owned(),
        size_units: units,
        size_budget: limits.size_budget_units(),
        left_out,
    };
    Counted {
        report,
        cuts,
        faults,
    }
}
