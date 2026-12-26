<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The repository's status and the stage ladder in full (AGENTS.md's status paragraph and §10)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It holds the status paragraph that follows AGENTS.md's map (the toolchain, the spikes, the closed stages) and §10's ladder for orientation, moved here verbatim from AGENTS.md to keep short the file that every session loads. AGENTS.md keeps every numbered rule and item with its headline, and every *must* and *never* that binds work anywhere in short form. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "§N", "rule N", "item N", "above" and "below" in the moved text are AGENTS.md's; its links are rewritten to resolve from this file, the count of `cargo xtask ci`'s steps was brought up to date when the `rule-files` step was added, and nothing else in it is changed. Read this before you plan, brief or close a stage.

## From AGENTS.md: the status paragraph

**Status of this repository:** the toolchain is installed — rustc 1.98.1 (MSVC host on Windows),
`protoc` 36, `buf` 1.73, `cargo-deny`, `reuse`, Godot 4.7.2 and its export templates — and
`cargo xtask ci` is green: seventeen steps, every one required. A missing input is a failure, and
only three skips remain, each
a statement about the platform or the caller (`screenshot` off Linux, `stage-client` on macOS,
`test-research` when `--package` leaves the sim out); a missing tool skips locally and fails under
`PHARMAKOS_REQUIRE_TOOLS=1`, which CI and the merge train's local check set (decisions-log item
116 (6)(g)); the `--require-tools` flag alone covers the steps' own tools, not a test's. The three-OS matrix runs on every pull request, and the `cross-OS determinism guard`
job byte-compares every leg's determinism chain, scenario chains, path hashes, mesher, mapgen
and vista geometry digests and verifier reports (every report required on all three, the at-budget
`budget_128` report by name; decisions-log item 218), so §10's "all three operating systems agree on the hash chains" is
checked on every pull request that changes more than prose and on `main`'s push (item
116 (6)(n); a prose-only pull request takes the fast path of §9, item 115 (4)). The four stack
spikes are closed, frozen at the `spike-end` tag and deleted from `main`;
their measured results and their lessons for the skeleton live under `docs/spikes/`, and reading the
spike code means `git worktree add ../pharmakos-spikes spike-end`. The walking skeleton is closed
(decisions-log item 126, 2026-09-29), S1 is closed (decisions-log items 139 and 143, 2026-10-16), S2 is
closed (decisions-log item 155, 2026-10-28), S3 is closed (decisions-log item 226, 2026-11-27), the stage that follows S3 is S4 "Signals", whose first half is "the three towers" (decisions-log item 227) and is planned in `docs/design/s4-plan.md` (decisions-log item 229), `main` carries `0.4.0-dev` throughout S4 (§9, "Versions and tags"), and every crate in §3 has code; mark any value
you had to guess with a `PLACEHOLDER` comment naming who fixes it and when.

## From AGENTS.md: 10. Definition of done for a stage

The ladder, for orientation: spikes (wk 3) → walking skeleton (18.5) → S1 economy (23.5) →
S2 destruction & combat (29.5) → S3 authoring (34.5; closed, decisions-log item 226) →
**S4 "Signals"** (sensing, the kin mark, radio marks, fog, then the radio contest; was radio and
licences), whose first half is "the three towers", the first build of rule cards (§2), planned in
`docs/design/s4-plan.md` with its design in `docs/design/holdfast.md` (decisions-log item 229) → S5
"Commanders" → S6 "Library" → S7 "Watch and share" → hardening → **v1** (decisions-log item 227).
The AI play harness (the owner's point 38) is built before the towers slice; it is a lane, not a
milestone. Each stage after S4 is named only, and is detailed when the one before it closes. The
stages keep their slots (point 37) and the previous ladder is not thrown away (point 12): each
stage's earlier contents, such as S4's symmetric three-way generator, the award fund and P7, S5's
P2 and Normal and Hard, S6's full editor and S7's scrub and casual mode, are **carried inputs,
re-placed when that stage is detailed**. **The fun gate** moves to after the first new-core
milestone (decisions-log items 226 (5) and 227). *Decided* (decisions-log item 228, the owner's
answer to point 41): **the public v0.1 is retired**, and the public preview is whichever version
passes the fun gate; S3's build is `v0.3.0` in place of item 154 (3)'s private `v0.1.0-rc.1`,
which is retired with it; versions follow §9's "Versions and tags". Only the week numbers after S3
are history: they are dropped, and dates are re-estimated per stage; the week numbers up to S3
stand as the record.
