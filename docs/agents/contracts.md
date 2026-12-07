<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The contract files in full (AGENTS.md §5)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It holds seven of §5's entries in full (lint configuration, the cargo config, determinism code, the formats a match leaves on a player's disk, the Playtest bundle, the event vocabulary and packaging), moved here verbatim from AGENTS.md to keep short the file that every session loads. AGENTS.md keeps those seven in short form with their contract paths, and §5's other entries (the proto files, CI, licensing and the rule files), the rule for an agent and the proto rules in full; some files the seven name are named only here. AGENTS.md keeps every numbered rule and item with its headline, and every *must* and *never* that binds work anywhere in short form. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "§N", "rule N", "item N", "above" and "below" in the moved text are AGENTS.md's; its links are rewritten to resolve from this file, and nothing else in it is changed. Read this before your first edit under `crates/sim/`, `crates/gateway/`, `crates/gamectl/`, `crates/client-gdext/` or `godot/`, or to a path §5 lists. Read it as well before you review a pull request whose diff touches those paths.

## From AGENTS.md: 5. Contract files need owner approval: open a PR and stop

- Lint configuration: `clippy.toml`, workspace `[lints]` tables, `deny.toml`, `rustfmt.toml` *if one
  is ever added* (there is none today — formatting is rustfmt's defaults for edition 2024, which is
  also what `scripts/pre-commit.sh` runs), and the `[profile.*]` blocks that keep
  `overflow-checks = true` (`[profile.xtask]` among them, which the `xtask` and `ci` aliases build
  xtask in)
- The repository's cargo config, `.cargo/config.toml`: the `xtask` and `ci` aliases (each carries
  `--profile xtask`), the `[build]` wrapper keys set empty, and the per-host-triple `linker`
  tables. The tables and the wrapper keys are held equal to xtask's own (`DEFAULT_LINKERS` and
  `PINNED_TOOLS` in `xtask/src/resolved.rs`) by tests that read the file strictly, and
  `rust-toolchain.toml` is read the same way (decisions-log item 165)
- Determinism code: the state hash, the plan fingerprint (`pharmakos_sim::hash`, which a save
  stamps beside every seal; decisions-log item 136) and the doctrine fingerprint beside it (which a
  save and `match.json` record beside each built-in seat's doctrine; decisions-log item 294), the
  RNG stream enum, the fixed-point types,
  the snapshot and replay formats, the tick loop, the `research` feature and the `fork`
  implementation
- The formats a match leaves on a player's disk: the save container (`save.json`,
  `crates/gateway/src/save.rs`), at format version 9, which records the doctrine of each built-in
  seat the config line chose one for, its id, fingerprint and canonical text, and resumes it from
  that text, never the library's (decisions-log item 294): a version-8 save still loads, every
  built-in seat Easy's own, a
  version-7 save still loads, each memo it
  holds without the round that issued it (decisions-log item 285), a version-6 save still loads,
  without the place told with each private line of the last Push's feed (decisions-log item 279), a version-5
  save still loads, without the
  first round's match setting and with each Sentry fire row read as motion in the arc (decisions-log
  item 259), a version-4 save without the last
  Push's count of Sentry fire (`sentry_fire`, decisions-log item 240), a version-3 save without the last
  Push (`last_push`, decisions-log item 177 (5)), and its third boundary, `ended`, is written when a
  match ends and never resumed (item 202); the private replay's inputs — `match.json` (the seed, the settings,
  the rules hash and, from S4's `seat1`, the doctrines the built-in seats play, written by
  `crates/gateway/src/cache.rs`),
  `seats/<seat>/sealed/<round>.jsonc`, and `replay/<round>.hashes.txt` in the scenario hash-file
  format, which therefore lives on players' disks as well as under `tests/golden`; the audit log's
  leading sequence and tick fields, which a resume reads back (`MatchCache::continuation`); and,
  from T19 PR 2, the config line the lobby remembers in `user://last_match.txt`: the seven
  `serve::Config` fields that `serve::ConfigLine` reads (the seventh is the preset) and, from S4's
  slice 2, an optional eighth, the first round's match setting (decisions-log item 259), and, from
  S4's `seat1`, an optional ninth, the built-in seats' shipped doctrines as `<seat>:<doctrine id>`
  pairs (decisions-log item 294), without `resume`, and no token
  (decisions-log items 113 and 114; the file is replaced atomically from a temporary file beside it,
  `.last_match.txt.<pid>.<count>.pharmakos-write`, while it is written, and its format is
  unchanged: item 197). The external seat's own three files in a match's folder
  (`external.line`, `external.lock` and `result.json`, `crates/gamectl/src/external.rs`) are
  **not** on this list: they are experimental with the `match` commands and owed no
  compatibility until v1.1 publishes the gateway. The gateway's files in that folder (the save,
  the sealed playbooks, the chains, the audit log) are the formats above, and keep their
  standing (decisions-log item 231)
- The Playtest bundle's format (`crates/client-gdext/src/playtest.rs`: `BUNDLE_FORMAT`,
  `BUNDLE_ENTRIES`, the keys and units of `manifest.json`, `survey.json`, `metrics.json` and
  `diagnostics.log`'s line grammar), which changes additively only; a reader of a later
  `bundle_format` skips a key it does not know and refuses a format it does not know (decisions-log
  item 200)
- The event vocabulary: an event kind's id and name (`EventKind`, `crates/sim/src/events.rs`), a
  step failure's reason id and name (`StepFailure`, `crates/sim/src/interpreter/state.rs`), a
  Build target's wait reason id and name (`TargetBlocked`, `crates/sim/src/mandate.rs`, carried
  in `build_target_blocked`'s value) and an event value's bit layout (`StepFailed`, beside
  `StepFailure`, and each kind's value as `EventKind` documents it) are read by the interpreter
  transcripts, the scenario files' event assertions and event logs, and the gateway's feed, recap
  and strings, so each changes additively only: a new kind or reason takes a new id at the end and
  a new name, a shipped name never changes, a retired id is never reused (`not_own`'s 10), and a
  new field in a value takes bits every older value holds zero, so a value written before still
  decodes as itself (decisions-log items 135 and 248). A structure's, a unit's or an asset's kind
  id in a value is its table's own id, which the snapshot format already holds

- Packaging: `packaging/REUSE.toml.in`, the zips' own REUSE manifest, and the licence texts
  `packaging/LICENSE-MPL-2.0.txt` and `packaging/LICENSE-BSL-1.0.txt`, which `cargo xtask package`
  copies into each zip's `LICENSES/`; `[profile.release-client]` and
  `.github/workflows/release.yml` are contract paths already, as a `[profile.*]` block and a
  workflow (decisions-log items 117 and 121)
