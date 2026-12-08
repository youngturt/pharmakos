<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Parallel agents in full (AGENTS.md §6)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It holds §6's detail: lanes and their caps, named-place grants, the comment-only sweep and taking `main`, moved here verbatim from AGENTS.md to keep short the file that every session loads. AGENTS.md keeps every numbered rule and item with its headline, and every *must* and *never* that binds work anywhere in short form. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "§N", "rule N", "item N", "above" and "below" in the moved text are AGENTS.md's; its links are rewritten to resolve from this file, and nothing else in it is changed. Read this before you brief, start, review or merge a lane, edit a file your brief does not name, or take `main`.

## From AGENTS.md: 6. Parallel agents

- **At most four agents at once** (the owner's word of 2026-11-25, "lower the max lane count to 4",
  the seventh since 2026-11-24, after "lower the max lane count to 6", "lower the max lane count to
  4", "add a 5th available lane", "add a 6th lane", "reduce max lanes to 5" and "add a 6th lane"; it
  supersedes 2026-11-23's seven, "raise the lane count to 7", through them; decisions-log items 183,
  184, 191 and 199). If you were spawned as a fifth, say so and wait.

- **Reviews by risk** (decisions-log item 227, the owner's point 30: two reviews for the sim,
  determinism code, the wire format, security or a contract file, otherwise one). The classes'
  definitions below, and "with different lenses", are the main session's (**decided; the owner can
  veto**). A pull request gets two skeptical reviews with different lenses when its diff touches
  any of:
  - the sim and its data: `crates/sim/**`, `rules/**`, a golden's content under `tests/golden/**`
    (a re-bless) or a scenario's expected chain;
  - the wire format: `proto/**` and `crates/proto/**`;
  - security, which is all of §7 (the secrecy of playbooks, drafts and the cache; no filesystem or
    network access through playbooks; no telemetry; keys and tokens; the gateway's tokens, scopes,
    fog filter, limits, bind and upgrade checks: among them `crates/gateway/src/{token,scopes,fog,
    limit,net,handshake,frame,rpc,cache,audit}.rs`), and every decoder of outside input: the
    playbook load and JSONC read in plan-core (`crates/plan-core/src/jsonc.rs`) and the verifier's
    decode (`crates/verifier/src/decode.rs`), `chunk_rle`, the client's decoders of gateway answers
    (among them `crates/client-gdext/src/{api,transport,view,variant}.rs`), and the save and
    config-line readers (`crates/gateway/src/save.rs`, `serve.rs`'s `ConfigLine`);
  - any contract path of §5, with `xtask/**` whole, `.github/**`, and the root `Cargo.toml` and
    `Cargo.lock` (a dependency change is supply chain).

  Any other pull request gets one. Dependabot's pull requests keep the two reviews CLAUDE.md gives
  them (decisions-log item 120). A lane may be a whole vertical slice across crates, and its review
  count is set by its riskiest path. The pull request's body states its review count and the
  riskiest path that set it, and the main session checks that at the merge; a fix pass that touches
  a higher class than the pull request had gets the second review before it merges.
- **One crate, one agent, unless their files are disjoint.** Two agents never edit the same crate
  at the same time, except that two lanes may work in one crate at the same time when their briefs
  name disjoint files (decisions-log item 227, which makes item 183's word for S3 a standing rule).
  Under that rule, each lane's brief lists its files, a file both need is sequenced as below, merges
  stay one at a time, and the later lane takes `main` by a signed merge and re-runs the full check.
  **Ownership is by file:** a lane owns the files its brief names, and a crate with one lane in it
  is owned whole, as before; wherever this section says a lane or an agent owns a crate, read it so.
  The files most lanes need — the crate's `src/lib.rs`, its `Cargo.toml`, a confinement test's
  `SOURCES` line — are shared files and are sequenced.
  If your task needs a file another agent owns right now, stop and ask for the change to be
  sequenced — do not "just add a small helper" over there. A task granted a *named place* in a
  crate it does not own (a module, or a few named lines) is granted that crate's confinement-test
  line with it wherever the test lists the crate's sources by name, and the grant says so:
  `every_module_is_checked` in `crates/gamectl/tests/confinement.rs` fails on any `mod name;` that a
  listed file declares, `pub` or not, at any depth, when its file is missing from `SOURCES`; on a
  `.rs` file under `src/` that is missing from `SOURCES`; and on a listed file, `lib.rs` and
  `main.rs` apart, that no listed file declares; its twin in
  `crates/operator/tests/confinement.rs` still reads only the `mod` lines of `src/lib.rs`
  (decisions-log items 110 (4) and 185). A sweep (the no-silent-fallback rule, say) that
  reaches callers outside the lane's own crate or named place stops at that edge and says so in
  the PR; the next owner of the callers' crate carries the rest, written into that lane's section
  of the stage plan (decisions-log item 135). The one exception is a comment-only sweep: a sweep the
  stage plan needs finished across crates at once, so that a check can then hold every file to it
  (S1's PLACEHOLDER grammar, which the `placeholders` step parses, raised this), may be granted in
  that lane's section of the plan. The lane may then edit comments, and nothing else, in the crates
  and paths the grant lists. A comment in a contract path (§5) is still a contract change that the
  PR names; a `.proto` comment edit regenerates the prost tree with `buf generate`, and only its doc
  comments may move. The grant never covers SPDX or REUSE lines, the reason on an `#[allow]`, or a
  JSONC file (its comments are data). A marker sweep keeps each marker's what, who and when, and
  adds or removes none unless the grant names the change, and the PR shows `cargo xtask
  placeholders` before and after. A crate a running lane owns (one whose PR has not merged) is left
  out, and that lane's brief carries the sweep for it; the check that holds every file to the sweep
  turns strict only once both have merged. The PR lists every file it touched outside its own crate,
  and the main session checks at the merge that only comments changed there, reading by hand any
  line that `git diff -U0` shows outside a whole-line comment (decisions-log items 137 and 141).
  Tests that pin another crate's output are granted as
  named places, like a confinement-test line, in a crate no running lane owns: a lane that changes
  the operator's behaviour or `library/` is granted, in its section of the stage plan, the tests and
  goldens that pin that output — the operator's hosted tests in `crates/gamectl/tests`
  (`operator.rs`, `operator_host.rs`, `wizard.rs`; §3 rule 3), `crates/gateway/tests/advice.rs`, the
  client's wizard pins in `crates/client-gdext/tests/wizard.rs`, the gateway's
  `instantiate_suggested` golden with its byte copy `godot/fixtures/instantiate_suggested.json`,
  and the nightly result golden `tests/golden/scenarios/nightly-result/` and the arena result
  golden `tests/golden/scenarios/arena-result/`, which Easy's output and
  the rules hash both move (decisions-log items 145 (7) and 233). A
  crate another running lane owns is not granted this way: the change is sequenced, as this item's
  first rule says. An edit to an unowned crate that a lane finds it needs and was not granted is
  disclosed in its PR, and the main session rules on it at the merge (decisions-log item 136).
- **Take `main` only by a signed merge, never by a rebase.** A branch brings in `main` with
  `git fetch origin main`, then `git merge --no-ff --no-commit FETCH_HEAD`, then `git commit -s`
  (a `Co-Authored-By:` trailer, where there is one, above the sign-off, §8), and pushes the merge
  commit with a plain push. A pushed branch is never rebased and never force-pushed, and a merge
  conflict is resolved inside that signed merge commit. The desktop app's Auto-fix needs a
  branch whose pushed history is never rewritten, and the DCO walk checks merge commits as it
  checks every other. A pull request merges into `main` by a merge commit, pinned to the head
  whose checks passed, never by a rebase or a squash; `scripts/merge-train.sh` does both halves
  (decisions-log item 145 (3)). Never force-push `main`. The remedy for an unsigned commit, which
  never rewrites a pushed branch, is in §8.
