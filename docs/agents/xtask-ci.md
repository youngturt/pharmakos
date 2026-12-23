<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# `cargo xtask ci` in full: the shards, the Status note, the fast path, the package, versions and tags, the register and nightly (AGENTS.md §9)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It is moved verbatim from AGENTS.md §9, whose summary keeps each paragraph's label and its *must* and *never* rules. Where that summary and this text seem to differ, this text governs, and the pull request says so. The numbered steps 1 to 11 stay in AGENTS.md §9. Item 5's detail is in `xtask-tests.md` beside this file, and item 11's is in `perf-budgets.md`. So "items 1–10 below", "(below)", "item N" and "§N" in the text all refer to AGENTS.md. Read this before your first edit under `xtask/`, `.github/`, `scripts/` or `.cargo/`, or to `rust-toolchain.toml`, `CHANGELOG.md`, `packaging/`, `REUSE.toml` or `godot/export_presets.cfg`. Read it as well before you set a version or push a tag, and before you count on the fast path.

**The shards.** In CI each operating system's leg runs as `CI_SHARDS` (three) parallel jobs, `cargo
xtask ci shard <n> (<os>)`, each running `cargo xtask ci --shard <n>/3`, so that a leg stays inside
the owner's 75-minute budget (decisions-log items 119 (5) and 148 (2)). A shard runs its part of the
three slow steps, `test`, `test-research` and `scenario`, and shard 1 runs every other step as well,
except `golden`, which reads every shard's fresh outputs. The split is by name and reads no timing
table (xtask's tests hold the CI timings `HEAVY_UNITS` was derived from in a test-only record,
`MEASURED`): each test target (`--lib`, `--bin <name>`, `--test <name>`, `--doc`, selected over
`--workspace`, so the build and its features are the unsharded run's) and each played scenario falls
to the shard a salted hash of its name picks (`xtask/src/shard.rs`). Timing enters in one place
only: `HEAVY_UNITS`, the units that each take more than a tenth of a leg's test time on some leg in
some recorded run (a rule xtask's tests hold), and through it the salt, the smallest one that sets
those units on shards of their own, the heaviest not on shard 1 (decisions-log item 194). xtask's tests check that the split
is a partition, every unit on exactly one shard, over this workspace's own metadata, and that the
units mirror `cargo test`'s default selection, and that the leg job counts a shard with no report,
or one that did not run and pass its suite, as failed; the pull request that introduced it compared the test executables
cargo builds both ways. A target the split cannot select the same way (an example, a bench `cargo
test` would build, a target whose `test` or `doctest` flag is off) is a failure, never a target the
shards stop testing. The leg's own job, `cargo xtask ci (<os>)`, is the required check under the
name it always had, needing only its own operating system's shards: it fails unless every shard of
its leg reported running and passing its suite, merges their fresh outputs (a file two shards wrote
must be byte-identical), runs `cargo xtask golden` over them and uploads the `cross-os-<os>`
artefact the cross-OS guard compares. Each artefact's name ends with its attempt, and the leg job
and the guard take the highest, so what a failed attempt left is never read in place of a re-run's.
The macOS leg's job runs on a Linux runner, since it only reads, merges and compares the files its
shards wrote on macOS (decisions-log item 365). A leg's time, for the budget, is its slowest shard
plus its leg job (decisions-log item 148). `--shard` goes with `ci` alone and refuses `--quick`, `--package`,
`--fix` and `--bless`; without it, `cargo xtask ci` runs every step, as it does locally and in the
merge train's local check.

> **Status.** `xtask/src/main.rs` is green, and its sixteen steps cover items 1–10 below. Every step
> is required: a step whose input is missing fails rather than skips (decisions-log item
> 116 (6)(g)). A test that needs a tool (`crates/proto/tests/generated.rs` needs buf and
> `protoc-gen-prost`) still skips, and lets its step report `ok`, unless
> `PHARMAKOS_REQUIRE_TOOLS=1` is set, as it is in CI and in the merge train's local check. Item 11's budgets arrive with the gates that
> set them: S1's P1, S2's G3′-real, and S3's G2 + P3 and P1's end-to-end bar. Each gate is certified
> only by recorded runs on the owner's machine (S3's timed figures were certified on 2026-11-27: decisions-log item 223),
> and their CI alarms, `cargo xtask g3-budget`, `cargo xtask
> p3-budget` and `cargo xtask p1-budget`, sit outside the step table and can go red (item 11);
> every `perf-alarms` figure is published, never gated. The owner
> signs off the final step list, and the numeric budgets are Tuning values that the gates in spec
> section 16 set.

**The docs-only fast path.** A pull request whose merge commit changes only `docs/**`, `AGENTS.md`,
`CLAUDE.md`, `.claude/**` and top-level `*.md` runs the DCO walk and the `reuse` step in place of the
suite; either can still fail it. A file a test reads is never prose, wherever it lies
(decisions-log item 230): `CHANGELOG.md` (the version test), `docs/design/s3-plan.md` (the bench's
certifying test) and the `.jsonc` and `.json` files under `docs/demo` (the reader corpus walks
that folder). A test that starts to read a file on the allow-list adds it to the lists in
`xtask/src/scope.rs` (`READ_BY_THE_SUITE`, `CORPUS_UNDER_PROSE`) in the same pull request. Every other required job skips its remaining steps and reports
success; each job that builds, and the cross-OS guard, says so in a `::notice::`. Each building
job's scope step decides (each shard, not the leg's `cargo xtask ci (<os>)` job, which takes prose
only when every one of its shards' reports says so): it answers `full` in bash,
before it builds `xtask`, for a merge commit that changes `xtask/`, `.github/` or `.cargo/`, so the
decider never judges its own change; otherwise `cargo xtask ci-scope` decides, and answers `full` on
any event but `pull_request` and on any error. Nothing can force it. The `perf alarms (…)` jobs, the
`g3 budget (ubuntu-24.04)` job and the `authoring budgets (ubuntu-24.04)` job, which are not
required, follow the same pattern. The full suite runs on `main`'s push
(decisions-log items 115 (4) and 116).

**The package.** `cargo xtask package` is not a step either: `cargo xtask ci` never runs it, and it
runs alone (decisions-log item 117). It builds this platform's unsigned zip: the client library
with `[profile.release-client]` and `gamectl` with `--release`, both for the host triple (on Windows
with `+crt-static`, and a byte scan of both for the C runtime's names); a copy of `godot/` with the
library staged into it, imported; the shipped smoke check, run once in that copy under the editor;
the export; a byte scan of the `.pck` for test files; the zip, whose entry list it compares with
`tests/golden/package/` (`--bless` rewrites the list); `reuse lint` over the extracted zip; and every
committed scenario, replayed by the packaged `gamectl` against its golden chain. It fails rather
than skips when Godot, the export templates, `reuse` or (on Linux) `objdump` is missing, and it
refuses on macOS, which has no package. CI's `package (windows-latest)` and `package (ubuntu-24.04)`
jobs run it and upload the zip; `clean launch (windows-latest)` and `clean launch (ubuntu-24.04)`
extract that zip on a runner with no checkout and no toolchain, and run `gamectl seat doctor`
inside it and the smoke check from the parent folder. The four have been required checks since T21
merged (items 119 (1) and 121), and they take the fast path: the package jobs decide as the
building jobs do, and each clean-launch job reads its package job's answer. A lane that changes
`library/`, `rules/`, `packaging/`, `LICENSES/`, `REUSE.toml` or `godot/` changes what ships, so the
main session runs `cargo xtask package` on it locally before it merges (S1's plan, decision 9,
ruled by decisions-log item 128). The command keeps the smoke run's user folders under
`<target>/package/data/` itself, and reads the export templates from Godot's own folder, where they
must be installed.

**Versions and tags** (decisions-log item 228, the owner's answer to point 41). Versions are
stage-based before 1.0, the minor number the stage: `v0.N.0` closes stage N (S3's build is
`v0.3.0`, S4's close `v0.4.0`), `v0.N.P` is a fix to it (`v0.3.1` and on), `v0.N.0-mK` is
milestone K's build inside stage N (the three towers' build is `v0.4.0-m1`), and `v1.0.0` is v1.
The skeleton's `v0.1.0-dev.<n>` tags are history. There is no "public v0.1": the public preview
is whichever version passes the fun gate. `xtask/src/package.rs`'s `VERSION` is the one source of
the version string (decisions-log item 142): the zips' note, notices and changelog carry it, the
Windows preset in `godot/export_presets.cfg` repeats it, and `package.rs`'s tests hold the preset
and `CHANGELOG.md`'s `## <VERSION>` heading to it. **Setting a new version** is three edits in one
commit: `VERSION` (three numbers, then nothing, `-m<K>` or `-dev`); a `## <VERSION>` section as
the first section of `CHANGELOG.md`, which for a tagged version must stand on its own, because
the release's notes are that section alone; and the Windows preset's
`application/product_version` (the whole string) and `application/file_version` (its numeric core
plus `.0`, so `0.4.0.0` for `0.4.0-m1`: Windows' file version is four numbers, and the product
string is what tells a milestone build from its stage's close). `package.rs`'s test
`the_version_string_is_one_source_and_its_copies_follow_it` fails until all three agree.
`[workspace.package] version` stays `0.0.0` (item 117 (2)), so `gamectl --version` prints `0.0.0`
and the note's build line names the build. **A version's life** (the main session's reading of
point 41; the owner can veto): the commit a tag goes on carries `VERSION` equal to the tag's
version. It is the merge commit of a pull request that does nothing but set the version, for
every kind of tag, a fix's included: it sets `VERSION` and the preset, and renames
`CHANGELOG.md`'s `-dev` section to the tag's version (or adds the section) and makes it stand on
its own. That pull request touches `xtask/**`, so it gets two reviews (§6). Between tags, `main`'s `VERSION` names the stage being built, with `-dev`
(`0.4.0-dev` throughout S4), over a `## 0.4.0-dev` section that collects what has landed. A
pull request that does nothing but set it merges after the tag and before any new work, so a
build of new work never claims a released version. **A tag is pushed by the main session, never by a
lane, and each tag needs the owner's word** (the owner approved `v0.3.0` in point 41; that every
later tag is asked for is the main session's reading, which the owner can veto); the tag rulesets
make a `v*` tag immutable and let only a repository admin create one (decisions-log items 119 (2)
and 121). **A pushed tag cannot be moved or deleted while those rulesets stand, so a wrong one
spends its version number:** before pushing a tag, the main session runs the workflow's dry run
(`workflow_dispatch` with the tag and the commit's `sha`) and pushes only after it passes. If a
release run is refused only because the commit's push run was unfinished, or failed on something
a re-run of its failed jobs cures, the remedy is to re-run the release run once that run is
green; if the fault is in the tag's name or in the commit, the tag is spent and the next number
needs the owner's word. Tagging again is never the remedy. A tag is pushed from a checkout whose
HEAD is the tagged commit, because the pre-push hook refuses to push any ref but HEAD. On a
pushed `v*` tag, `.github/workflows/release.yml` checks the tag's shape
(`v<major>.<minor>.<patch>`, or the same with `-m<K>`, and no other suffix, so a `-dev` version
can never be tagged), that its commit is on `main`, and that `ci.yml`'s push run for that exact
commit succeeded; takes that run's two zips, with no rebuild; requires `VERSION` at that commit to
be the tag's own version, for every tag; takes the notes from `CHANGELOG.md`'s section headed with
it; and creates a draft release, a prerelease when the tag is a milestone's. The workflow publishes nothing: a draft stays unpublished
until the owner publishes it or says otherwise, and the main session asks when it pushes the tag
(`v0.3.0`'s draft included: the public preview is whichever version passes the fun gate). **A fix
tag (`v0.N.P`)** is possible only while `main` holds nothing but fixes and version changes since
`v0.N.0`, because the workflow accepts only a commit on `main`. The fix merges as its own pull
request; a version pull request then sets `VERSION` to `0.N.P` and replaces the `-dev` section,
if there is one, with a `## 0.N.P` section that stands on its own, and is tagged on its merge
commit; a `-dev` pull request follows the tag. Once new work has merged, a fix ships in the next
milestone build. (This replaces item 228 (9) (g)'s "until the `-dev` pull request merges", which
assumed that pull request carried new work: decisions-log item 230 (3); the main session's
reading, which the owner can veto.) A release branch would change `release.yml` and is the owner's to rule
(held). **The test tiers by tag kind**, as the owner ruled them (points 29 and 41; decisions-log
items 227 and 228), are the rule the merge queue's pull request will implement: a stage close
(`v0.N.0`) or a public release is "major" and gets the timed certifying runs, the fuzz and the
challenge arms; a milestone or patch tag gets the merge queue's full matrix only; a public
release is major whatever its tag's form (the main session's reading; the owner can veto). **CI is
not changed by this rule yet**: until that pull request, the suite, the nightly and the certifying
runs stand as this section describes them.

**The PLACEHOLDER register.** `cargo xtask placeholders` collects every
`PLACEHOLDER` marker in the tracked tree, parses each against the one-line grammar
`<what> — <who>, <when>`, prints the register grouped by when and by who, and with `--check` fails
while any marker is off the grammar; without `--check` it lists the register and never fails.
Since S1's `tune`, `cargo xtask placeholders --check` is one of the sixteen steps, `placeholders`,
run after `reuse`, and it fails on any marker off the grammar (decisions-log items 128, 129 and
137).

Nightly, additionally: the three challenge scenarios (§10) on a fixed seed set, and the fuzzer
(10 000 generated playbooks, no panic). Both are jobs in `.github/workflows/nightly-scenarios.yml`
behind its `NIGHTLY_SCENARIOS_ENABLED` variable, which stays unset until S2 (decisions-log item
116 (6)(j)); a manual run's `force` input runs them regardless.
