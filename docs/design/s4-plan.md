<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# S4 "Signals": the three towers, and the second half — plan

**Drafted under decisions-log item 229**, from the owner's answers recorded in items 227 (points
36 to 39), 228 and 229, and from the design in `holdfast.md`. It planned **the first half of S4**
first: the owner approved that each stage is detailed only when the one before it closes (item
227, point 37), so S4's second half was named here and planned once the three towers' build was
tagged. Section 8 now plans the second half, drafted under decisions-log item 290 from the owner's
answers on point 46, research and tampering, with its research and tampering design in
`study.md`. The designs it builds are `holdfast.md` and `study.md`; where this plan and either
document disagree, the design wins, and where either disagrees with the decisions log, the log
wins (`README.md`, "Precedence").

Every engineering call here is the main session's or this plan's, **decided; the owner can
veto**. Every count of pull requests and every "moves" below is an estimate of what the work will
touch, not a measurement; each pull request names what actually moved and why (AGENTS.md section
4.8 and section 5). No dates are given: dates are re-estimated per stage (item 227, point 37). The
reviews that shaped this plan are AI reviews, not independent review.

**Baseline.** `main` at `234ee0e6` (#261), tagged `v0.3.0`, S3's build (item 228; item 229 (9)).
At that commit `SNAPSHOT_VERSION` (`crates/sim/src/snapshot.rs`) is 16 and the save's
`SAVE_FORMAT_VERSION` (`crates/gateway/src/save.rs`) is 4.

## 1. Goal and end state

**The goal.** In one real match, a tower runs a rote the player can open and edit; the basic
tower shoots whatever crosses its motion sensor, the player's own drones included; a vouch by the
Keybearer's own hand unlocks a kin-mark card; a commission and buried cable unlock marking
contacts for other towers; the Ledger checks the cards; and the recap shows which card fired and
on what reading. This is item 227's point 36, "the three towers", with the licence for cards
replaced by holdfast and radio replaced by buried cable (item 229, points 56, 57, 61 to 65 and 69).

**What the owner plays at the close.** The owner's part is ruled (item 227, point 39): the
milestone closes when the owner has played the three-towers build and says whether writing a
tower's program is readable and fun. That verdict is the milestone's gate.

**The fun gate** falls at the three towers' close, and the owner's verdict at that close (item
227, point 39) is its test; this placing is the main session's reading of item 227, and the owner
can veto it. The stage's named depth task (AGENTS.md section 10 item 6) is the three towers, its
embedded gate is the fun gate, and F1 to F3 (section 9) are that gate's written fallbacks.

The close is a
milestone review inside S4, not a stage demo: the merge delegation runs through both halves of S4
to S4's stage demo, and the owner can revoke it at the three towers' close, as at any time (item
228, point 42).

**The milestone's tag** is `v0.4.0-m1` (item 228, point 41; AGENTS.md section 9, "Versions and
tags"). It goes on the merge commit of a pull request that does nothing but set `VERSION` to
`0.4.0-m1`, after the owner's word for that tag.

**The version on `main`.** Between tags, `main` carries `0.4.0-dev` throughout S4, over a
`## 0.4.0-dev` changelog section that collects what lands (AGENTS.md section 9, "Versions and
tags"); its own pull request (#262) set it and merged before any new work. As AGENTS.md
section 9 has it for a tagged commit, `main` carried `0.4.0-m1` from the version pull request's
merge commit (#311, `4e57c0ac`) until the `-dev` pull request (#312) set it back, with nothing
merged between them (item 276).

**Machine-checkable at the close** (AGENTS.md section 10, as it applies to a milestone; the stage
close at S4's demo applies all of it): `cargo xtask ci` green on the matrix; every moved chain and
golden explained in the pull request that moved it; the three towers' playbooks and rotes
round-trip, verify and render identically; scenarios with event and hash assertions for each
slice; the nightly bands recorded, not chased (item 227, point 35); and the AI play harness's
counts of section 7 recorded for each slice.

## 2. Order of work

Six steps, in this order. Each later step takes `main` as the one before it left it.

| Step | What | Why first |
|---|---|---|
| 0 | The external seat and the AI play harness | "Yes, build it first (Recommended)" (item 227, point 38); approved as the staged external seat (item 229, point 44) |
| 1 | The defeat rule | It changes how a match ends and moves every recorded match, so it lands alone, early (item 229, point 68) |
| 2 | Slice 1: the Sentry and raw cards | Everything later reads rotes |
| 3 | Slice 2: the vouch and Challenge | Needs rotes; brings the first match setting |
| 4 | Slice 3: buried cable and Mark | Needs Vouched |
| 5 | The milestone's version pull request and the owner's play | Item 227, point 39 |

**Contract pull requests inside a slice**, in merge order (decided): the proto and the rules table
first (`proto/**`, `rules/rules.v1.json`); then the sim; then the verifier and plan-core; then the
gateway; then the operator and `library/`; then the client (`crates/client-gdext`, `godot/`). A
slice may be one vertical lane whose review count is set by its riskiest file (item 227, point
30); it merges in that order either way, and two lanes share a crate only when their briefs name
disjoint files (AGENTS.md section 6). Step 1 cannot take this order and lands as one vertical
pull request (step 1, below).

**Review class.** Every step below touches `crates/sim/**`, `proto/**`, `rules/**`, a golden's
content or a section 5 contract path, so every one gets **two reviews** with different lenses
(AGENTS.md section 6, "Reviews by risk"). Each pull request's body states its count and the
riskiest path that set it.

### Step 0: the external seat and the AI play harness

**What it gives.** A local program (the main session's AI first) can take a seat headless with
exactly a seat's rights, fog-filtered, rate-limited and logged, and play many fast matches against
Easy; a headless match runs about 10 times real time, an estimate given with point 44's question,
not a measurement (item 229, point 44). Its results are recorded, not used to tune (item 227,
point 35).

**Its own plan.** It is its own contract pull request, with its own brief. It carries the rule
changes that points 44 and 47 approve: AGENTS.md sections 2, 7 and 11 and CLAUDE.md "Permissions",
including the definition of "a real seat" (item 229 (1)). This plan does not design it; it only
needs the harness to report the counts of section 7 for each slice.

**Crates.** `gamectl` (the headless match commands and the pipe-based bridge), `gateway` (the
third seat kind, its token and scopes), and `proto` if the seat kind is on the `gp.api.v1` wire;
its own plan designs each. A new seat kind with its own token is security-class (AGENTS.md
section 7), so it takes the skeptical review of a security change.

### Step 1: the defeat rule

**What the player sees when it merges.** A seat whose last Keybearer is eliminated is defeated;
with one Keybearer per seat, that is its Keybearer's death. Nobody comes back. A seat with no
Stakes left is still defeated (item 229, point 68; the second rule is the main session's
reading).

**Crates.** `proto` (the playbook's required `on_death` block, `gp.v1` field 4, with its
`on_respawn` options and its `max_deaths_before_fallback` field; the condition vocabulary's
`cmdr_deaths`; and the fallback's "out of deaths" path: all go), `sim` (the respawn, its delay and
the death counter go; the defeat condition), `verifier` and `plan-core` (the block's checks and
its prose; the retired codes), `gateway` (the recap and the match's end), `operator` and
`library/` (every library playbook carries the block), `gamectl` (the scenario files and `gamectl
docs`), and the client and `godot/` (its fixtures and the new playbook template carry the block).
Fields are never renumbered or reused, so each retired field has its number **and its name**
reserved (`buf breaking` runs in `WIRE_JSON` mode), and Load refuses a playbook that still writes
one, with a code and a JSON Pointer (AGENTS.md sections 5 and 11). Point 68's answer begins "For
now", so a later respawn rule would take new field numbers; the reserved ones are never reused.

**One vertical pull request.** Step 1 lands as one pull request carrying the proto, the sim, the
verifier, the gateway, the operator, `library/`, `examples/` and the goldens together (item 227,
point 30), not in section 2's proto-first order: a proto-first pull request would make every
committed playbook that writes `on_death` fail Load.

**Contract surface.** The event vocabulary: `commander_respawned` (`EventKind`, id 11) is retired,
and its id is never reused (AGENTS.md section 5). AGENTS.md section 11's v1 vocabulary names
`on_death`, so that line changes with this pull request. The spec's section 4 "Death" rule is
superseded by item 229 and is brought in line here.

**What moves (expected).** Every committed chain (every scenario chain, the determinism chain and
the cross-OS artefacts), because the seat row's death count and respawn tick leave the state hash;
the snapshot version and the save format version, for certain; the golden playbooks and every
verifier report golden that holds an `on_death` block; the diagnostic catalogue and the
`render_plan` prose goldens; and the generated goldens every proto change moves (the prost tree,
`get_schema`'s answer and `gamectl docs`). Each chain that moves is named, with this rule as the
reason.

**The harness counts.** None of step 1's own: nothing in the game can fire on its own seat before
slice 1's Sentry, so "commander deaths to the seat's own fire" is counted from slice 1 (section 7;
decisions-log item 235 (6) (c)). `gamectl match tally` names the seats eliminated and their ticks.

**As built (decisions-log item 235).** The rule, the retired fields and the refusal are as
planned. Two things differ from "What moves": the save container's own format version stays 4,
because its shape did not change and the save's stamp refuses an earlier build's save (on the
rules hash first, then the verifier's version, then the snapshot's version, 16 to 17; all three
moved); a Keybearer's death darkens every Stake of its seat, so that "no Stake left" is the one
rule that defeats a seat and nothing of a defeated seat stays alive; and the scenario runner gained a rule, since a match can now end inside a listed
segment (a short segment is accepted only when the match ended in the file's last listed one).

### Step 2: slice 1, the Sentry and raw cards

**What the player can do when it merges.** Place a Sentry facing north, east, south or west; open
its rote (`sentry.basic`, one card) in the editor's rule list, edit or reorder the cards and have
the commander install it at the Stake by hand; see the arc on the map in the editor and in the
Push; turn a standing Sentry by the install row again, with a facing. A raw Sentry fires on
anything that moves in its arc, the seat's own drones and units included. The recap names the
Sentry, the card and the reading; a Ledger memo explains the first friendly fire. Every Stake
behaves as Unkeyed (`holdfast.md`, sections 12 and 17). The Sentry's starter rote, which the player
can open and edit, is the start inside this milestone that point 46's direction asks for
(section 6).

**Crates.** `proto` (the rote and card messages and the install row, interface row 8, which
carries a facing, in `gp.v1`; the Sentry's rows
in the rules table; the events and the view feed's Sentry in `gp.api.v1`), `rules/`, `sim` (the
Sentry, its seat-blind fire, the card evaluator, installed rotes as match state, the new events),
`verifier` and `plan-core` (the cards' checks, a card's size counted honestly, the arc warnings
with their Fix, the rotes' JSONC round-trip and prose), `gateway` (the wire, the recap lines),
`operator` and `library/` (`library/rotes/` with `sentry.basic`; Easy places Sentries facing away
from its own holdings, recorded and not tuned), `bench` (a card-heavy case for the verifier's
timing gate), `gamectl` (the scenario files and `gamectl docs`), and the client (the rule list's
rote editing and the arc).

**What moves (expected).** The snapshot version and the save format (installed rotes are hashed,
saved state; AGENTS.md section 4.8); every verifier report golden (the rules table gains rows, the
snapshot gains facts); the diagnostic catalogue and the `render_plan` prose goldens; the generated
goldens (the prost tree, `get_schema`'s answer and `gamectl docs`); the event vocabulary,
additively. Chains move where a Sentry stands; new
tables are hashed as blocks after their rows (item 136), so a match with no Sentry keeps its chain.
Once Easy places Sentries, every scenario with a built-in seat and the nightly result move.

**Gates it must hold.** The verifier's P1 (QUICK at most 5 ms p99 and FULL at most 50 ms p99 at the
playbook size budget) with the card-heavy case added, and G3′-real's alarm (`cargo xtask
g3-budget`) with Sentries standing (AGENTS.md section 9, item 11).

### Step 3: slice 2, the vouch and Challenge

**What the player can do when it merges.** Have the Keybearer vouch for an entered Stake by hand;
install `sentry.kin` ("when something moves in the arc and has not answered, fire; when a contact
answers, hold fire", in that order since decisions-log item 265); read each Stake's holdfast mark on the map and each rote's behaviour at each
grade in the editor; see a skipped card and its reason during the Push and in the recap; choose
the first round's match setting in the lobby (the newcomers' Probation match plays Home vouched,
a standard match Cold start; item 229, point 58). The Ledger refuses what can never work, warns
about what may not, and offers Fixes (`holdfast.md`, section 13). A player's rote can be saved to
the local library and loaded in a later match.

**Crates.** `proto` (the press row, interface row 9, whose kind field names the press, vouch
first; the match setting, the new events and failure reasons,
the grade in the view feed), `rules/`, `sim` (the pressed record, the Ledger's entry at the
settlement after the licence check, the vouch, Challenge, the skipped-card rule), `verifier` and
`plan-core` (the refusals, warnings and Fixes, by the same shared function the sim uses for
grades), `gateway` (the setting in `match.json`, the config line and the save; the fog rule that
an enemy sees only a Stake's grade in force), `operator` and `library/` (`sentry.kin`; whether
Easy vouches), `gamectl` (the scenario files and `gamectl docs`), and the client (the holdfast
mark, the setting in the lobby, the editor's per-grade view).

**Contract surface.** The match setting is the first lobby option that changes the match itself,
so one contract pull request names every format it reaches: `match.json`, the config line in
`user://last_match.txt`, the save container and the event vocabulary (AGENTS.md section 5).

**What moves (expected).** Every committed match's chain, since every match reaches a settlement
and enters its Stakes (`holdfast.md`, section 17); the snapshot version and the save format; every
verifier report golden; the diagnostic catalogue, the `render_plan` prose and the generated
goldens; once Easy vouches, the nightly result and every scenario with a built-in
seat.

### Step 4: slice 3, buried cable and Mark

**What the player can do when it merges.** Order build drones at a Build Stake to lay buried cable
between two of the seat's Stakes inside its holding, which carries marks only between Stakes on
the roll; commission a Stake vouched by hand, putting it
on the seat's roll; install `sentry.mark`, which posts unanswered contacts as marks and may fire
on a marked contact inside its gun's range and outside its own arc; see a cut reported once, with
where it happened where the seat saw it and as its link going down where it did not (decisions-log
item 288), a Stake set apart work as Vouched, and drones re-lay a cut length when the
writ is set to rebuild (`holdfast.md`, section 8). Two or more cards may act on one beat, so "the
first true card wins each of fire and signal" arrives here.

**Crates.** `proto` (the cable build target, which needs a second end beside a Build target's one
anchor; the press row's commission kind; the cable's price and depth rows; the material table
and the cable events in `gp.api.v1`), `rules/`, `sim` (the cable target and material, the digs
that skip a seat's own cable, the roll, the joins and setting apart once a tick, Mark, the once-only
cut report), the verifier and plan-core (the cable refusals and warnings), `gateway` (the
material table, the events), `gamectl` (the scenario files and `gamectl docs`), and the client
(the material's palette row, the seat's own cables on its map, Mark).

**What moves (expected).** The snapshot version and the save format (cable rows and the stored
once-only bit); the material table and its client pin; every verifier report golden; the
diagnostic catalogue, the `render_plan` prose and the generated goldens; chains where
cable is laid or a Stake is commissioned; and, if Easy commissions, the nightly result and every
scenario with a built-in seat.

### Step 5: the milestone's close

The pull request that sets `VERSION` to `0.4.0-m1` (two reviews, since it touches `xtask/**`);
the tag, pushed by the main session on the owner's word; then the `-dev` pull request, which does
nothing but set `VERSION` back to `0.4.0-dev` and merges after the tag and before any new work
(AGENTS.md section 9, "Versions and tags"); the build the owner plays; and the owner's verdict
(section 1).

**Done to the owner's verdict** (item 276): the version pull request merged as #311; the tag
`v0.4.0-m1` is on its merge commit, `4e57c0ac`, pushed on the owner's word given ahead of time
(item 272 (2)); the release workflow made a draft prerelease with both zips; and #312 set `main`
back to `0.4.0-dev`. The owner's play and verdict are what remain.

## 3. Point 70's value

The owner deferred whether a raw Sentry fires on its own seat's Keybearer (item 229, point 70),
and has since answered (2026-11-28). Asked with "does not fire" recommended, the owner ruled it as
recommended, to be written into the lore: every Keybearer carries the kin mark, which everything
that came from that Keybearer knows, and the trust behind that mark is called the birthright. So
a Sentry's fire never lands on its own seat's Keybearer. Asked what the birthright is, the owner
ruled it the package of trust a Keybearer hard-codes into each new deployment as it deploys: in
practice the birthright cannot be forged or drowned out, and it is the last-line failsafe that
keeps a Keybearer's own units and deployments from turning on it directly. Decisions-log item
237 (1) keeps both rulings as given. Every deployment carries it from the moment its Keybearer
deploys it.

The build keeps the choice as **one rules-table value**,
`structures.sentry_fires_on_own_keybearer`, false, read by the sim's Sentry fire, so the other
answer is a change of data, not of code. The row landed in slice 1's proto and rules pull request
(item 237) as the owner's ruling, with no `PLACEHOLDER`. A raw Sentry fires on its own seat's
drones and units whatever the value.

## 4. What each slice moves, in one table

| Step | Snapshot and save | Verifier report goldens | Chains | Contract formats |
|---|---|---|---|---|
| 1, defeat | yes (the death count and respawn tick leave) | those with an `on_death` block | every committed chain (the seat row's death count and respawn tick leave the hash) | `gp.v1` (`on_death`, `cmdr_deaths`), the event vocabulary |
| 2, slice 1 | yes (installed rotes) | every one | where a Sentry stands; with Easy's Sentries, built-in scenarios and the nightly | `gp.v1`, `gp.api.v1`, the rules table, the event vocabulary |
| 3, slice 2 | yes (pressed records, the entered mark, the setting) | every one | every committed match | the setting in `match.json`, the config line and the save; the event vocabulary |
| 4, slice 3 | yes (cables) | every one | where cable is laid or a Stake commissioned | `gp.v1` (the cable target), the material table, the event vocabulary |

All entries are expected, not measured.

## 5. Easy in the three towers

Easy uses the same rows as a player and only the shipped rotes, places Sentries facing away from
its own holdings, and is recorded, not tuned, while balance is paused (item 227, point 35;
`holdfast.md`, section 15). Whether Easy vouches in slice 2 and commissions in slice 3 is that
slice's lane's to decide and to state, since it decides which chains move.

## 6. What the owner is asked, and when

Nothing in this plan needs the owner before step 0. The owner is asked: point 70's value, before
slice 1's pull request merges (section 3; asked and answered, item 237 (1)); the tag `v0.4.0-m1`, at step 5; the verdict on writing
a tower's program, at the close (set aside: the owner asked for no fun-gate verdict, item 287 (2)); and the questions `holdfast.md` section 20 holds, each when the
step that needs it arrives. A slice that finds a question outside the design holds that piece and
batches it (CLAUDE.md, "What is asked and what is told").

**Point 46, the form of the starter bots.** The owner's direction was: "investigate this further.
this form is important for core game mechanics.  the final solution must be comprehensive and
coherent and ambitious but should start with something reasonable and achievable within the next
milestone" (item 229, point 46). It asks for a start inside the next milestone. Slice 1's rote,
the Sentry's starter rote of cards, which the player can open and edit, is that start; this is
the main session's design, and the owner can veto it. The full form came back to the owner as an
interview before S4's second half was planned, and the owner answered it on 2026-12-05: one card
grammar at three clocks, the shipped ladder at built-in seats now and the player's own doctrine
there from S5 (decisions-log item 290 (1) to (3)). Section 8 plans it.

**In S4's second half** the owner is asked: what M7's design note finds is theirs, before `sense0`
(item 337); the radio batch, with its two
proposals, before M8 (answered: items 383, 395 and 396); and each milestone's tag (section 8.2). Answered: the sensing
batch (items 337 and 351) and the Push view (item 359 (1)); sleepers and seeding wait for S5, with the questions on them (item 336);
tampering as a milestone of its own, M6, apart from radio (decisions-log item 309 (2)); the
mortar's check against a splash that holds an own asset (item 301); a guarantor may be
commissioned (item 309 (3)); whether a built-in seat's sealed orders may be read after a match is
decided when S7 is detailed (item 309 (4)).

## 7. What the AI play harness measures before each slice closes

Taken from the design's critics and its weak points (`holdfast.md`, section 19). Each count is per
seat, recorded and not tuned on (item 227, point 35).

- **Step 1:** none of its own; the seats eliminated and their ticks are in the tally (item 235).
- **Slice 1:** commander deaths to the seat's own fire (moved here from step 1: nothing fires on
  its own seat before the Sentry, and point 70's answer, "does not fire", is slice 1's to build);
  Sentries built per seat; friendly kills by cause (repair, pursuit, mining,
  commander), per seat and per difficulty; how often a newcomer's first Sentry kills the seat's
  own drones; in three-seat matches, kill credit earned by Sentries against seats not targeting
  their owner.
- **Slice 2:** the share of Sentries that ever run a Challenge card; walk-seconds spent on vouch
  presses; the win rate of a "never vouch" arm; a dominant rote, looked for before the slice
  closes; rounds re-driven Stakes spend Unkeyed.
- **Slice 3:** cable voxels laid, with the `$` and drone-seconds they took; cuts by cause (enemy
  aimed, enemy stray, own mortar, own dig, collapse); time from a cut to its re-lay; Stake-ticks
  with Commissioned pressed but out of force; Stakes that could not be cabled; towers silent while
  an enemy is in their arc, after a fall; friendly kills in the 30 s after a fall; the share of
  Stakes commissioned; the win rate of a "never commission" arm.

## 8. S4's second half: the plan

**Drafted under decisions-log item 290**, from the owner's answers on point 46 (item 290 (1) to
(3)), the order the owner accepted for this half, with tampering proposed as a milestone of its
own (item 290 (10); ruled by the owner, item 309 (2)), and the research and tampering design in
`study.md`. It is planned now because the owner asked for no fun-gate verdict and for development
to go on (item 287 (2)), and closed the point-46 interview by asking the main session to go on
with its recommendations (item 290 (13)). The main session's working notes for it are `order.md`
and `research-final.md`, outside the repository (item 290).

Every engineering call here is the main session's, **decided; the owner can veto**. Every review
count follows AGENTS.md section 6 ("Reviews by risk"): two when a diff touches the sim, the rules,
a golden's content or a scenario's chain, the wire, a decoder of outside input, or a section 5
contract path; one otherwise. Every "moves" is expected, not measured; each pull request names
what actually moved and why (AGENTS.md sections 4.8 and 5). No dates are given (item 227, point
37). Words follow `terms.md`. The AI review that shaped it is not independent review.

### 8.1 The order in one paragraph

Lead with the grammar, then make it bite, then hand it to the player, then grow its words, then
open it to the enemy's hand, then change what machines know and how they speak. **M2** turns Easy
into a doctrine with no change to play (every chain, scenario, nightly and arena result
byte-identical: the proof that the Steward's grammar expresses the built-in opponent exactly),
renders doctrines in words, and seats the shipped ladder in the lobby. **M3** moves every gun onto
cards (item 229, point 51), with one definition of "may fire on its own" shared by the sim, the
Ledger, the editor and Easy's siting, so holdfast governs every gun and vouching starts to decide
matches. **M4** gives the player their own Steward: it drafts the round's orders with a line
naming the card behind each part, the editor opens on the draft, the player edits the Steward in
the rule list and seals; surety lands beside it. **M5** is research (`study`): the Proving House,
proof and the two lines of algs. **M6** is tampering, a milestone of its own (item 309 (2); section
8.8): a commander's hand strips a machine or a whole Stake, the Stake falls in doubt, and its own
commander scans it; sleepers and seeding wait for S5 (item 336). **M7** makes each machine sense for itself (line of sight, fog, rule A, the
scouts' routing), **M8** brings radio and the commanders' link, and **M9** the contest and the trust phase, closing S4 (item 396 (1)). The award fund and the symmetric three-way generator move to S5 (item 290
(3)).

**The labels.** The second half's milestones are numbered on from the first half's: the three
towers was M1 (`v0.4.0-m1`), so M2 to M8 follow, and each milestone's label matches its tag, as
AGENTS.md section 9 reads `-mK` ("milestone K's build"). M8 is tagged `v0.4.0-m8`; M9 closes S4 and is tagged `v0.4.0` (item 396 (1)). M0
is the carry-in, which has no tag of its own.

### 8.2 The dependency graph

**Hard edges.** Each is a reason, not a preference.

| Before | After | Why |
|---|---|---|
| The doctrine engine (`doc1`) | every operator change of this half (`gun3`, `site`, `sur3`, `draft1`, `study3`, `tamp3`, `sense3`, `radio3`) | Easy's response to each new mechanic is written once, as a doctrine card and a play word; written before the engine, it is operator Rust to port later. |
| AGENTS.md section 11's edit in `seat1` | the shipped rungs (`ladder1`) | Section 11 rules out "operator personalities beyond Balanced" until `seat1`'s edit merges (item 290 (1)); a rung merged before it would break a rule in force. |
| The doctrine engine (`doc1`) | the first chain-moving lane (`gun1`) | `doc1`'s test is that no chain moves; it is cleanest to prove against chains nothing else is moving. |
| Every gun on cards (`gun1`) | the player's draft (`draft1`) | Until every gun runs cards, holdfast governs only the Sentry (section 9, weak point 1); a draft that teaches vouching before vouching matters teaches the wrong lesson. |
| The Ledger's danger areas (`gun2`) | Easy's traffic rule (`site`) | One definition of "may fire on its own" (`may_fire_on_its_own` and `spares` in `crates/verifier/src/arc.rs`, item 280), served through the vocabulary. Easy read every arc warning as a Sentry's (`arc_warning` and `arc_checked` in `crates/operator/src/easy.rs`) until `site`, which reads a warning as the Sentry's only on the Sentry's own step, and each other warning's gun by its map reference, the gun's voxel (decisions-log items 305 (9) and 308 (4)). |
| Every gun on cards (`gun1`), the lock function's alg arm | research (M5) | Clear blast is a mortar's alg and clear line a direct-fire gun's; the alg lock has nothing to unlock until guns read cards (`study.md` section 3.1). |
| M4's plays and M5's House | tampering (M6) | A log anomaly needs a House; the scan and the tamper row are plays the Steward drafts; the attack is measured against a defence already built (item 290 (10)). Tampering is a milestone of its own, as the owner ruled (item 309 (2); section 8.8). |
| The owner's revisit of a sleeper's effects, what wakes it and what each side is told (item 290 (13)) | sleepers and seeding, in S5 | The owner moved both acts to S5 (item 336); M6 waits on neither (`study.md` section 9). |
| The sensing design batch | M7's contract (`sense0`) | What a seat knows against what a machine knows, and what the player's map shows, are owner-facing rules. Answered, the Push view last (items 337, 351 and 359 (1)); the design note is `sensing.md`. |
| Local sensing (M7) and the kin tag (M5) | radio (M8) | Radio carries marked contacts, which mean something only when machines sense for themselves (`holdfast.md` section 18); a kin tag is an emission an enemy listener could hear. |
| Surety (`sur1`) | radio (M8) | Surety's price on radio stands until the radio batch rules (`holdfast.md` section 7). |
| The radio batch (`holdfast.md` section 20, item 3) | M8's contract (`radio0`) | Lapsed, Outcast, false reports, static and casting out one's own Stake are the owner's. |

```
M0 carry-in: link (288), fired (289), price (287 (6)), playtest flag (287 (8)), deps3, tiers

M2  doc0 ─► doc1 ─┬─► doc2 (words, why)
                  └─► seat1 (the lobby seats a shipped doctrine) ─► ladder1 (four rungs)
                                                                             ─► tag v0.4.0-m2
M3  gun0 ─► gun1 ─┬─► gun2 (Ledger) ─► site (traffic rule)
           (after ├─► gun4 (client)        ▲
            doc1) └─► gun3 (gun rotes, stand_down, Easy's gun cards) ┘      ─► tag v0.4.0-m3
M4  draft0 ─► stew0 ─► sur0 (the milestone's three contract pull requests, in that order)
    draft0 ─► draft1 ─► draft2 (the editor opens on the draft)
    stew0 ─► stew1 (the Steward in the rule list, save_doctrine)
    sur0 (with sur1) ─► sur2 ─► sur3 ─► sur4;  ladder2                       ─► tag v0.4.0-m4
M5  study0 ─► study1 ─► study1k ─┬► study2 (Ledger) ──────────────────────┬► study3 (Easy, library)
                                 └► study4a (gateway) ─► study4b (client) ┘  ─► tag v0.4.0-m5
M6  tamp0 ─► tamp1 ─► tamp1m ─┬► tamp2 (Ledger) ─► tamp3 (Easy, sapper) ──┐
                              └► tamp4a (gateway) ─► tamp4b (client) ─────┴─► tag v0.4.0-m6
    relight ─► flick (the grid; on their own)
M7  [design note] ─► sight0 ─► sense0 ─► sense1a..d ─┬► sense2, 2a ┬► sense3 (Easy)
                                                     └► sense4 ────┘  ─► tag v0.4.0-m7
M8  [radio batch] ─► radio0 ─► radio1 ─┬► radio2 (Ledger) ┬► radio3 (Easy)
                                       ├► p7 (bench)      └► radio4 (client)
                                                         ─► tag v0.4.0, S4's stage demo
```

**Build ahead, merge in order.** A lane whose crates are free may be built while the milestone
before it finishes, and merges only after that milestone's last lane. The merge order is the hard
part; the build order is not.

**Parallelism.** At most four agents at once (AGENTS.md section 6). The main session builds the
ambitious lanes itself; the data lanes (`ladder1`, `ladder2`), the docs passes and every review are
what sub-agents take. Where two lanes share a crate, their briefs name disjoint files and the
shared files are sequenced (named per milestone below).

**One contract pull request opens each milestone's work, and M4 has three** (`doc0`, `gun0`,
`draft0`, `stew0` and `sur0`, `study0`, `tamp0`, `sense0`, `radio0`: nine in all), in section 2's
merge order (proto and rules first, then the sim, the Ledger, the gateway, the operator and
library, the client), because every proto change regenerates the one generated tree
(`crates/proto/src/generated/`). Every wire field a milestone needs is in its contract pull
request, never in a later lane: `doc2`'s fields are in `doc0`. M4's three merge in the order
`draft0`, `stew0`, `sur0`. M5 is sliced by item 313 (1)'s rule instead (decisions-log item
324 (1)): each of its lanes declares on the wire what it builds, so `study0` carries the
House's wire and `study1k` and `study2` their own. M6 is sliced the same way (section 8.8).

**Each milestone ends playable and is tagged on the owner's word** (AGENTS.md section 9,
"Versions and tags"), with a version pull request (two reviews, `xtask/**`) and a `-dev` pull
request after it, as step 5 did for `v0.4.0-m1`; so the owner can stop, reorder or cut at any tag.

### 8.3 M0: the carry-in

Merged, open or next; none of it is point-46 work, and none blocks M2's contract pull request.

| Lane | What | Reviews |
|---|---|---|
| `link` | a cut out of sight is told as its link going down (item 288); merged (#324) | two |
| `fired` | a shot is told to a seat that saw it (item 289) | two |
| `price` | the tightest sound bound for a warning's money figure, cables first (item 287 (6); built as item 291) | two (the sim; the verifier report goldens) |
| `price2` | the same bound for the rest of the figure: walls, structures listed again and scouts (item 291 (7)) | two (verifier report goldens) |
| `ptflag` | Playtest mode records the Director's time on, among the rest (item 287 (8)); M4's count of drafts sealed unchanged joins it then | two (the bundle's format, AGENTS.md section 5) |
| `deps3` | the dependency-update lane that goes first of the post-S3 lanes (item 227, point 32) | two (`Cargo.lock`) |
| `tiers` | fast pull-request checks and the merge queue (item 227, point 29), worth landing before M3, whose lanes each move chains | two (`.github/**`) |

### 8.4 M2: Easy is a doctrine; choose your opponent (tag `v0.4.0-m2`)

**Goal.** The Steward's grammar exists, expresses Easy exactly, is shown in words, and the lobby
seats a shipped doctrine (item 290 (1)).

| Lane | What and where | Reviews |
|---|---|---|
| `doc0` the doctrine wire | `proto/gp/v1/doctrine.proto` (new: `Doctrine`, its header, cards, situation readings, plays with machine kind and a rote per grade, choosers, pools); `gp.api.v1` (the vocabulary's list of shipped doctrines and the files it left out, with their two refusal reasons; the advice's "why", naming the card it came from), so `doc2` adds no wire field; the generated tree; `crates/proto/src/doctrine.rs` (the one check, its typed refusals, its seeded walk) and `crates/proto/src/library.rs` (the library's name grammar, which plan-core's rote names now use); `crates/verifier/src/decode.rs` (the new messages' names); `get_schema`'s and `gamectl docs`' goldens; AGENTS.md sections 2 and 3's sentences on doctrines; `terms.md`'s doctrine row (decisions-log item 292 (1) and (2)) | two (proto, AGENTS.md) |
| `doc1` the Steward engine | `crates/operator` (the Steward, made only from a checked doctrine or as Easy's own; the plays, their order and pool read from the doctrine; weights and breadth stay engine tuning with their markers; `Arm` retired); `crates/plan-core/src/library.rs` (the doctrine file's capped reader, its typed refusals and a seeded walk that only the typed refusal escapes); the gateway's audit counts of the two new refusals and the client's words for them; `library/doctrines/easy.jsonc`; `scenarios/doctrines/never_vouch.jsonc` and `never_commission.jsonc`; `crates/gamectl` (a `builtin` seat takes a doctrine by path; the arena likewise; the arena names it by its file and the doctrine as it was read, `pharmakos.arena-result.v2`, the fingerprint being `seat1`'s with the save's format: decisions-log item 292 (6)); `xtask/src/scenario.rs` (`SEAT_ARMS` becomes a path check); AGENTS.md section 3's operator row and rule 3 | two (xtask, a decoder of outside input, the scenario format) |
| `doc2` read it in words | `crates/plan-core` (`render_doctrine`); `crates/gamectl` (`docs` prints doctrines); `crates/gateway` (`get_vocabulary` fills `doc0`'s list of shipped doctrines; the advice's "why" names the card it came from); `crates/operator` (`Easy::advise` names the card); the client's wizard (the line drawn as sent) | two (a client decoder of gateway answers) |
| `seat1` the lobby seats a doctrine (built as `seat1a`, the host's half, decisions-log item 294, then `seat1b`, the lobby's chooser and "Open") | `crates/gateway` (`serve.rs`'s `ConfigLine` gains an optional field, a shipped doctrine id per built-in seat; `match.json` and the save carry the doctrine's canonical bytes and fingerprint, the save's format version moving from 8, `crates/gateway/src/save.rs`, an earlier save loading as Easy); `crates/client-gdext` and `godot/` (the lobby's opponent chooser; "Open" shows the doctrine's words); AGENTS.md sections 3 (rule 4's line), 5 (the formats) and 11 (operator personalities beyond Balanced, on item 290 (1)) | two (the save and config-line readers, section 5 formats) |
| `ladder1` four rungs | `library/doctrines/{first.watch,bastion,raider,network}.jsonc`, each with its named weakness in its note; `scenarios/arena/` files for each against Easy; results recorded, not tuned (item 227, point 35); merges after `seat1`, whose AGENTS.md section 11 edit it needs | one; two if it commits an arena golden |

Shared files sequenced: `crates/client-gdext/src/bridge.rs` and `crates/gateway/src/lib.rs`
(`doc2`, then `seat1`); `crates/operator/src/easy.rs` (`doc1`, then `doc2`).

**Decided here.** The rung the proposal called `turtle` ships as **`bastion`**: "Turtle" already
names a nightly challenge scenario (`scenarios/nightly/turtle.scenario.jsonc`). The doctrine card
cap is 16, settled by the owner at M2's close (item 297 (3)). The config line carries a shipped id only;
the bytes a match plays are those `match.json` and the save carry, never a re-read of the library.

**Playable and watchable.** The lobby offers Easy, Bastion, Raider and Network at a built-in seat;
"Open" shows the opponent's cards as numbered sentences. Each rung plays differently enough to
watch: Raider's early raid, Bastion's Sentries firing on its own drones (its weakness), Network's
set-apart Stake after one cut. The wizard's "why" names the card behind each suggestion. Nothing a
match against Easy does changes.

**Chains and goldens.** **No chain moves.** No scenario, nightly or arena result moves; if one
does, it is a bug in the move, never a re-bless. What moves: the generated tree, `get_schema`'s
answer and `gamectl docs`; the vocabulary's and the wizard's goldens (`instantiate_suggested` and
its byte copy in `godot/fixtures/`) by their words; the save goldens by the format version; the
config line's golden. Snapshot, rules hash and verifier reports are untouched.

**Contract paths.** `proto/**`, the generated tree, the save container and the config line
(AGENTS.md section 5), the scenario format and `xtask/src/scenario.rs`, AGENTS.md sections 2, 3,
5 and 11, `terms.md`.

### 8.5 M3: every gun on cards (tag `v0.4.0-m3`)

**Goal.** Point 51 as ruled: the autocannon, the mortar and the core's gun lose free
identification and run rotes; a raw gun fires on motion and may be stood down by hand (item 290
(3)); one danger-area definition drives the Ledger, the editor and Easy.

| Lane | What and where | Reviews |
|---|---|---|
| `gun0` the gun wire (built as decisions-log item 299) | `proto/gp/v1/playbook.proto` (`Rote.machine` checked against the blueprint catalogue plus a closed list of machines no Build target raises, today only `core`; the readings of a gun with no arc, `motion_in_reach` and `unanswered_in_reach`; `roe` read by no machine that runs a rote); `proto/gp/v1/rules.proto` (`StructureKind.idle_draw_kw`, an armed kind's draw while stood down, its values `gun1`'s; one challenge time for every machine, so no row); `gp.api.v1` (a gun's reach and blast on the view's entities and the vocabulary's blueprints, each rote's `spares` in the vocabulary); the sim's one rule for which readings a machine's sensor reads (`rote::unread_readings`), the compile's `OffTheSensor`, the verifier's `E0522` and the editor's reading chip. A card's aim is left to M5's contract and the doctrine's `arm_guns` play to `gun3` (item 299 (8)) | two |
| `gun1` the sim (built as decisions-log item 302) | `crates/sim/src/rote.rs` (`basic()` for each gun; the core's gun's machine id, `core`); `crates/sim/src/world/combat.rs` (every gun's firer goes through `run_rote`, the Sentry's path generalised; the core gun's free fire and the mortar's clump aim give way to cards; raiders keep their writ's targeting); the lock function (level, grade, alg), one place the sim, the verifier and the vocabulary read, its alg arm answering "held" for every shipped word; a stood-down gun's idle draw; snapshot and save where the core gun's rote needs a kind id; `crates/bench` (G3′-real's alarm with every gun on cards); the machine a rote names as a closed type (`rote::Machine`, a structure kind or the core), the two readings of a gun with no arc mapped in `rote::card_of` (the verifier's semantics follows it), every armed kind's `idle_draw_kw` and the refusal of it lifted, no gun firing on its own seat's Keybearer, the mortar's own-splash check retired for the two blast rules (no shell whose blast holds the gun itself, or the seat's Keybearer where it could walk before the shell lands: item 304) with a blast that hits the seat's own told in the recap and counted toward the friendly-fire memo, and the Attack writ's breach shell kept as the writ's order, guarded by the breach scenarios (items 299 (11) to (13), 300 (1), 301) | two |
| `gun2` the Ledger (built as decisions-log item 305) | `crates/verifier/src/arc.rs` (a danger area per gun: the Sentry's arc, a reach circle, a reach widened by blast for the mortar; `may_fire_on_its_own` per kind; W0710 to W0713 and W0715 for every gun, W0714 being `column_claimed`, not an arc warning; the Fix installs a sparing rote; a warning a step lower for a splash gun that never aims at the seat's own but whose blast may hit them, item 301 (4)); `crates/plan-core` prose; the gateway fills the vocabulary's `spares`, `reach_voxels` and `blast_voxels` (item 299 (8)), and refuses a `spares` list out of rising order, with a grade twice or the unset grade (item 299 (12)) | two (report goldens) |
| `gun3` the gun rotes and Easy (built as decisions-log item 306) | `library/rotes/{autocannon,mortar,core}.{basic,kin,mark}.jsonc` and a `stand_down` rote per gun kind, each basic rote held to the sim's default by a test as `sentry.basic` is (item 242 (2)), and each kin rote held by a test to the cards the Ledger's Fix writes (item 305 (4)); `proto/gp/v1/doctrine.proto` and `crates/proto/src/doctrine.rs` (the `arm_guns` play: per kind of gun, its rote at each grade, checked as `raise_sentry`'s rotes are; item 299 (8)); `library/doctrines/easy.jsonc` (each machine play names the rote each gun runs at each grade); the operator's play words for every kind (`crates/operator/src/sentry.rs` generalised) | two (proto, nightly and arena re-blessed) |
| `site` Easy's traffic rule | `crates/operator` (a siting module): Easy places, turns and keeps no gun that may fire on its own where its traffic walks now or will walk this round, reading the vocabulary's "spares" and the Ledger's warnings on its sealed playbook (the owner's rule, item 287 (3)); the rear guard kept as built (item 245 (12)); its card states the rule in words; its reader of `spares` refuses a list out of rising order, with a grade twice or the unset grade (item 299 (12)), through `pharmakos_proto::vocabulary::spares`, and refuses `spares` on an entry that is not a rote's (item 305 (6)) | two (nightly re-blessed) |
| `gun4` the client (built as decisions-log item 307) | the gateway fills the view's `reach_voxels` and `blast_voxels` (item 299 (8)); `crates/client-gdext/src/view.rs` and `godot/scripts/vista.gd` (every gun's danger area drawn, `_set_arc` generalised); the rule list and install rows for guns; the client's reader of `spares` refuses a list out of rising order, with a grade twice or the unset grade (item 299 (12)), through `pharmakos_proto::vocabulary::spares`, and the client refuses `spares` off a rote's entry, `reach_voxels` and `blast_voxels` off a blueprint's, a reach of zero and a blast with no reach, as it refuses `arc_reach_voxels` (item 305 (6)); AGENTS.md section 3 rule 4's line | two (a decoder of the view feed) |

Shared files sequenced: `crates/operator/src/easy.rs` and the operator's `lib.rs` (`gun3`, then
`site`); `crates/gateway`'s vocabulary module (`gun2` fills the field `gun0` declares). The sim is
`gun1`'s alone.

**Decided here.** A raw mortar aims at the nearest contact: its clump aim is identification,
which point 51 takes away. `stand_down` is a rote installed by hand at a visit, with no switch
mid-Push (item 290 (3); `study.md` section 5). Raiders and other units keep their writ's targeting
in S4: when units run cards stays held.

**Decided by the owner** (decisions-log item 301, after the study item 300 (2) asked for): the
mortar's check that it never fires a splash holding one of its own seat's assets is retired. Every
gun whose shell has a blast keeps two rules below its cards: no shell whose blast would hold the
seat's own Keybearer, and none whose blast would hold the gun itself. A raw mortar hits whatever
else stands in its blast; the kin rote at a Vouched Stake keeps it from aiming at a friend, and
clear blast (M5) keeps it from firing with a known friend in the blast.

**Decided by the owner** (decisions-log item 300 (1)): no gun fires on its own seat's Keybearer.
`gun1` builds it for the autocannon, the mortar and the core's gun as the Sentry has it.

**Playable and watchable.** Every gun's danger area is drawn on the map and in the Push; a raw gun
fires on the seat's own drones and the recap says which card did it; the player vouches the core,
installs a sparing rote or stands a gun down, and the friendly fire stops; Easy does the same by
its doctrine and sites no gun that may fire on its own over its traffic. The Director and the
narrator (items 281 and 286) already frame a shot and caption it. The harness re-runs the "never
vouch" arm: this is the milestone at which section 9's weak point 1 is tested.

**Chains and goldens.** **Every committed chain moves**, because every seat's core carries a gun
that now reads its rote (point 51). The rules hash moves (new rows), so every verifier report
golden moves; the diagnostic catalogue and the `render_plan` prose move; the snapshot and save
versions move if the core's gun needs a kind id; the nightly and arena results move with Easy's
gun cards and siting; the event vocabulary grows additively if a gun kind needs a field; the
generated goldens move. Each pull request names each chain and the rule that moved it.

**Contract paths.** `proto/**`, `rules/**`, determinism code (the snapshot, if the kind id moves
it), the event vocabulary (additive), golden contents, `library/` (the package is run), AGENTS.md
section 3 rule 4, `holdfast.md` sections 18 and 19 (weak point 1 brought to what was built).

**Gates.** G3′-real's alarm with every gun on cards, and P1 with the card-heavy case extended to
gun rotes (AGENTS.md section 9, item 11); F6 if either breaks.

### 8.6 M4: your own Steward (tag `v0.4.0-m4`)

**Goal.** The player's Steward drafts the round; the editor opens on the draft; the player reads
why, edits the Steward in the rule list and seals (item 290 (3)). Surety makes one walk vouch a
cluster.

| Lane | What and where | Reviews |
|---|---|---|
| `draft0` the draft's wire | `gp.api.v1` (advice carries a whole draft and, per part, its JSON Pointer and the card that wrote it); the human seat's chosen doctrine in `match.json` and the save, as canonical bytes | two |
| `draft1` the advisor drafts | `crates/operator` (the advisor runs the seat's doctrine, `first.watch` by default, through the full compose, within the advisor's in-process limit, item 272 (3)); `crates/gateway` (`serve.rs`'s advisor files the draft; `ADVISOR_METHODS` gains only `compose_build_target`, which writes nothing, so the advisor still never holds `plan.submit`, AGENTS.md section 3 rule 3; decisions-log item 315 (4)); each part's line also written as a JSONC comment, so a saved file keeps it | two (the advisor's allow-list) |
| `draft2` the editor opens on the draft | `crates/client-gdext/src/editor.rs` and `godot/scripts/editor.gd` (the draft opened each Lull, each line drawn as sent, Redraft, and a lobby switch to start blank); AGENTS.md section 3 rule 4's line | two (a decoder of answers) |
| `stew0` the Steward's wire | `gp.api.v1` (`get_steward`, `patch_doctrine` and `save_doctrine`, with their refusals) and `gp.v1.StewardCard.off`; the generated tree; `get_schema`'s and `gamectl docs`' goldens; and, because the gateway serves every method the schema declares (decisions-log item 313 (1)), the gateway's half: the three handlers beside `save_rote`, on `cache.rs`'s new-file-only path, the player's own doctrines under item 263's rule, the advisor following the player's edit, and AGENTS.md section 7's bullet naming doctrines; merged after `draft0` and before `sur0` | two (proto, the player's library write path) |
| `stew1` the Steward in the rule list | `crates/client-gdext/src/rule_list.rs` and `godot/scripts/rule_list.gd` (doctrine cards as chips: reorder, switch off, chooser; one JSON Patch per click, as rote cards are, item 255; save under a name); `crates/verifier` (a doctrine's check: decode, structure, levels, bounds, names; it never runs one) | two (a decoder) |
| `sur0` to `sur4` surety | `sur0`: proto (the press row's kind gains underwrite; the view's `underwritten` and `guarantors`) and the rules row, and, because a press kind on the wire is a press the sim runs (decisions-log item 314 (1)), `sur1`'s sim in the same pull request: `crates/sim/src/holdfast.rs` and `world/holdfast.rs` (the guarantor's pledge; a ward's Vouched worked out live each tick, never stored); `sur2` the Ledger: the verifier (warnings naming the guarantor, `holdfast.md` section 7); the operator (the underwrite play; whether Easy's doctrine uses it is the lane's to decide and state); the client (the underwrite row, the ward's badge) | two each |
| `ladder2` | `first.watch` and the four rungs re-written for gun cards and surety, re-recorded | one, or two with a golden |

Shared files sequenced: `crates/client-gdext/src/editor.rs` and `bridge.rs` (`draft2`, then
`stew1`'s client part); `crates/gateway/src/serve.rs` and `save.rs` (`draft0`'s save part, then
`draft1`); `crates/operator/src/lib.rs` (`draft1`, then `sur3`). The sim is `sur0`'s alone, which carries
`sur1`'s (decisions-log item 314 (1)).

**Before it.** Answered: a guarantor may be commissioned, its wards still barred until a hand
vouches each (decisions-log item 309 (3); `holdfast.md` section 7).

**Playable and watchable.** Each Lull the editor holds a draft: "Card 4 of your Steward: B2 is
entered, so vouch it and install `autocannon.kin`." The player opens their Steward, moves "raid"
above "cover a seam", and the next draft follows; the doctrine is saved to their library and loads
in the next match. One underwrite at the core vouches every entered Stake in its holding, and the
Ledger warns that they fall with it. A guarantor's death drops its wards, and the Director frames
the friendly fire that follows if the player wrote a raw card below.

**Chains and goldens.** The draft moves no chain: advice is never sealed, and replays and tallies
replay sealed files (items 232 and 234 (2)); the advice and wizard goldens move by their words.
Surety moves the rules hash (every verifier report golden), the snapshot and save (the pressed
record's new kind), the event vocabulary additively, and chains wherever a guarantor stands, which
is every built-in scenario and the nightly if Easy's doctrine underwrites.

**Contract paths.** `proto/**`, `rules/**`, the save container, the snapshot, the event
vocabulary, AGENTS.md sections 3 and 7, `holdfast.md` section 7.

**Measured.** Playtest mode counts drafts sealed unchanged (F7).

### 8.7 M5: research (tag `v0.4.0-m5`)

**Goal.** `study.md` built in these parts: sections 1 to 3.3, own fire's House and recap line from
3.4, 3.9's proof parts, 5, 6.1, 6.2 and 6.4's research plays. That is a Proving House on a line at
a vouched Stake, proof from time online and challenges passed on four witnesses, kept and loose
proof credited per Stake per line, the settlement's entry, the two lines (judgement: arming, clear
line, clear blast, target choice; kin: the kin tag, then kin on the network with M7), the alg
lock's real answer (a card naming an alg the seat does not hold is refused at the seal), and own
fire as a House and recap line with no effect on proof. Its code name is `study`, never `research`
(`crates/sim/src/research.rs`; AGENTS.md section 3 rule 1). The scan exists from here as the
countersign, with its base time; its depth arrives with M6.

| Lane | What and where | Reviews |
|---|---|---|
| `study0` the House and the record | built (decisions-log item 324): the wire and the sim together. `structures.proving_house`, the `study` and `scan` rules blocks, the new `gp.v1.Licence` values at the end, `gp.v1.BuildTarget.Line`, a Build target's `line`, the install row's `reline`, the `scan` press as the countersign with `scan.base_ms`; the House on a line, the run (kept for every Stake of a seat with a finished House, so the network can witness), the witnesses, challenges passed with the challenge-credit table, kept, loose and banked proof per Stake per line, the clean book, the settlement's entry and the Ledger's grants; the events `book_clean`, `challenge_passed`, `stake_countersigned`, `proof_entered`, `bench_lost` at the end; `E0524` | two (proto, rules, determinism code, the event vocabulary) |
| `study1` the algs | built (decisions-log item 325; merged as #371): the alg readings and choosers as card words; the alg lock's real answer (`rote::lock` reads the seat's licences); the seal's refusal of a card naming an alg the seat does not hold; own fire's line | two (the sim, report goldens) |
| `study1k` the kin tag | built (decisions-log item 326; merged as #372): a beacon's kin-tag setting, `units.kin_tag_cost_dollars`, the tag column and the challenge's answer for a tagged unit | two (proto, rules, determinism code) |
| `study2` the Ledger and vocabulary | built (decisions-log item 327; merged as #373): `gp.api.v1`'s fields it needs, declared here: lock reasons that name the lock and the "if online" estimate (ramp arithmetic over the snapshot, never a prediction, AGENTS.md section 3 rule 2); the warnings of `study.md` section 4 for this milestone; `holdfast.md` and the spec (sections 7, 8, 14 and the term table) brought to the words as built. As built: the chips' alg and kin-tag locks, the lock kinds, rotes locked behind an alg, the briefing's study with its estimate in a Lull only, and `W0510` and `W0511`; the spec's notes went where it speaks of these (sections 7, 8, 11, 12 and 13 and the term table); the snapshot already held the licence table, so it was not widened | two (proto, report goldens, the planning snapshot widening); as reviewed, two by risk (proto, the sim) |
| `study3` Easy and the library | built (decisions-log item 330; its pull request is not yet open): Easy's House card and its scans; the ladder's study cards; a starter rote per alg (`sentry.clear`, `sentry.armed`). As built: the doctrine's readings `licence_held` (any licence), `house_stands` and `own_fire`, and its plays `raise_house` (offered at a second seal, once the round's other last steps have sealed) and `scan`, with the briefing's `own_fire` and a beacon summary's `mandate` and `house_lines` to read them by; a grade listed twice, so Easy's guns stand down once vouched and arm once it holds Arming; `bastion` and `network` raise a House and `network` scans; an armed rote for every machine, and `sentry.clear`, `mortar.clear` and `sentry.choice`. The nightly and arena results' goldens did not move; `against-easy-three-rounds`' chain did (item 330 (9)) | two (planned for the nightly and arena results re-blessed with Easy's House card); as built, two by risk (proto, a scenario's chain) |
| `study4a` the wire and the gateway | built (decisions-log item 328; merged as #374): `study4` split in two, since the wire, the sim's read and the save format are a contract-class change and the client is its own lane under rule 4. The sim's read of a Stake's study (`World::stake_study`, through the study pass's own tests); `gp.api.v1`'s `ViewEntity.study` (`StakeStudy`: the run, online, witnessed, and in a Push only the countersign, the book and the challenges passed; the proof on each bench) and `ViewEntity.line` on a Proving House, told to the own seat and a spectator with no fog; the view feed's count of challenges passed at each Stake this Push, never saved; the recap's study lines, the seat's own, a sentence a kind; the save's format version 13, which keeps the recap's study record (a version-12 save loads without it) | two (proto, the sim, the save format) |
| `study4b` the client | built (decisions-log item 329; merged as #375): the decoders of `study4a`'s fields; the House panel in the editor's beacon panel (each witness its own line), the run clock, the book badge on the vista, the chips' lock reasons (item 327 (2)), the recap's study lines drawn; their entries in rule 4's list | two (a view-feed decoder) |

**Playable and watchable.** A Proving House rises at a vouched Stake; its panel shows the run, the
witnesses and the challenges passed; a mortar on a clear-blast rote stands beside a work site and
stays quiet with a friend in the blast; a saved rote that names clear blast is refused at the seal
with the alg it needs, and seals once the seat holds it. The narrator says the step ("your seat
holds clear line").

**Chains and goldens.** The rules hash (every verifier report golden); chains wherever a seat has a
House or a tag is fitted, which is every built-in scenario and the nightly once Easy's doctrine
raises one; the snapshot and save (the Ledger's grants, proof, the run, the tag column). Every new
column is hashed as a block after its table's rows, so a match with no House keeps its chain
(AGENTS.md section 4.8; item 136).

**Contract paths.** `proto/**`, `rules/**`, determinism code, the save container, the event
vocabulary, `library/**`, `holdfast.md`, `study.md`, the spec.

**Measured** (`study.md` section 7): time to the first alg under each first-round setting; how
often own fire hits a seat's own; whether proving pays against a never-prove arm; whether one alg
dominates; whether a raid's challenges make attacking pointless. Measured at M5's close by the
play harness's `study` count and eight arena match-ups over a hundred seeds (decisions-log item
332): Easy never proves on this map; proving from the start pays under Cold start, and Home
vouched shows nothing at a hundred seeds; no alg dominates, the judgement line granting all four in
a fixed order; no seat lost anything to its own fire; and a raid meets a challenge in about one
match in eight, so attacking is not made pointless. Nothing is tuned on them.

### 8.8 M6: tampering (tag `v0.4.0-m6`)

**Ruled by the owner** (decisions-log item 309 (2)): tampering is built as a milestone of its
own, M6, apart from the radio batch, with its own harness measurement (section 7). Strip, plant
and seed left the place point 37 left them (S4's close) and point 63's batch (radio); beacon
capture and turning stay placed at S4's close (item 290 (11)). The main session proposed it in
item 290 (10), and (16) held it for the owner. **Sleepers and seeding wait for S5** (the owner's
answer, item 336), and with them every row, event, refusal and reading that names one: M6 adds no
`tamper.sleeper_ms`, `tamper.seed_ms`, `scan.per_sleeper_ms` or `scan.purge_ms`, and no `sleeper`
or `seed` column.

**Sliced by item 313 (1)'s rule**, as M5 was: each lane declares on the wire what it builds and
carries the seal's refusals of what it declares, so no word loads before the sim serves it.

**Goal.** `study.md` sections 3.4, 3.5, 3.7, 3.8 and 4 built, less what they say of sleepers and
seeding: the `tamper` row, performed by a commander only, and its two acts (strip a machine, strip
the Stake); the work clock, its length fixed at the act's first tick; the log anomaly and a hand
seen at work as marks against a Stake; doubt, with its marked contacts unconfirmed; the scan's
depth (item 290 (10) to (12)). No act makes anything answer to the toucher's seat (item 290 (11)).
No Lapsed key-core is needed.

| Lane | What and where | Reviews |
|---|---|---|
| `tamp0` the strips | wire, rules, sim and seal together, as `study0` was: the `tamper` row and its two acts, carried on an interface step at an enemy Stake whose walk ends within reach of the named column or key-core (a visit may name an enemy beacon only to carry `tamper` rows, `study.md` section 3.5; whether one step may carry several is settled here and said in the proto); `tamper.strip_machine_ms`, and `tamper.strip_core_ms` as three values by grade (Unkeyed, Vouched, Commissioned), each loaded only as a positive whole number of ticks; the work clock, whose length is fixed when the act starts, where a press's is fixed today when the playbook is compiled (the lane says whether the visit's hashed end tick in `PlanState` holds it or a new column must); the events `tamper_done` and `tamper_broken`; the refusals (a `tamper` row on anything but a commander, or on the seat's own Stake; any other row on a visit to an enemy Stake; a scan at another seat's Stake); the comment on `Press.SCAN` (`proto/gp/v1/playbook.proto`) corrected, since it says a sleeper and a seeded key-core arrive with tampering | two (proto, rules, determinism code, the save format, the event vocabulary) |
| `tamp1` doubt and the scan | a hand seen at work, the log anomaly (a stripped machine, once: `study.md` section 3.4) and doubt; `scan.per_stripped_ms` and the scan's run-time length; the events `marked_against` (its two causes), which also says the Stake fell in doubt (decisions-log item 341 (3)), and `stake_scanned`, at the end; the rules table's `note` gains item 340's words | two (rules, determinism code, the save format, the event vocabulary) |
| `tamp1m` unconfirmed contacts | a contact posted only by Stakes in doubt is unconfirmed (`crates/sim/src/marks.rs`), and the card reading "an unconfirmed contact", a new arm of `Reading` | two (proto, determinism code) |
| `tamp2` the Ledger's warnings | the warnings of `study.md` section 4 for both sides, with doubt on the planning snapshot they read; the toucher's warning for a commander inside the arc or danger area of an enemy gun the seat has seen is never read from the enemy's rote, as W0712 is for a Keybearer's legs. A strip of a Stake is priced by the grade the seat's snapshot shows it now and otherwise by the longest of the three, and the Ledger says which. Built as decisions-log item 343 says: `W0512`, `W0513`, `W0719` and `I0009`, and the arc warnings read a stripped gun on its basic rote | two (report goldens) |
| `tamp3` Easy and the ladder | the doctrine's reading "a Stake of yours is in doubt" and its tamper play, on the wire here; Easy scans a Stake in doubt when its route passes and never tampers; the `sapper` rung; the harness's counts (below) | two (proto, `library/**`; nightly and arena results) |
| `tamp4a` the wire and the gateway | on the view feed: a Stake in doubt, an own machine stripped, an unconfirmed contact, a commander's stand and its clock; the recap's lines for both sides; what the editor needs to offer a `tamper` row at an enemy Stake. Built as decisions-log item 345 says: `compose_tamper`, and the save at format version 15 | two (proto, the fog filter, the save) |
| `tamp4b` the client | the editor's `tamper` row, beside the visit's other rows; the commander's stand drawn with its clock, and the Director's framing of it (item 281); the doubt badge; unconfirmed contacts drawn apart; the scan's findings. Built as decisions-log item 346 says: the strip from a click on the map, on a gun remembered too, and the scan's own row | two (a view-feed decoder) |
| `relight` the grid | a dark beacon whose relighting would cost the grid nothing, or would add supply, relights at once rather than waiting for the revive margin (the owner's answer, decisions-log item 335 (1)); spec section 5's margin sentence brought in step for it; the chains it moves named | two (the sim, the chains) |
| `flick` the grid | the revive margin and the priority swap weigh a dark beacon with its guns armed (decisions-log item 340) | two (the sim) |

**Before it.** Nothing: the owner's revisit of the sleepers (item 290 (13); `study.md` section 9)
moved to S5 with them (item 336), and strip, the log anomaly, doubt and the scan never waited on it.

**Playable and watchable.** A commander walks into an enemy holding, stands at a Sentry and strips
it; the defender's recap says a hand was seen at work and the Stake is in doubt, its marked contacts
drawn as unconfirmed, until its own commander walks there and scans it, and the scan says what it
found. A commander's stand at an enemy key-core is the most watchable moment the game has had; the
Director frames it (item 281).

**Chains and goldens.** The rules hash (every verifier report golden); chains wherever a commander
tampers or a Stake falls in doubt, and the nightly and arena results where Easy scans or the
`sapper` rung plays; the snapshot and save (per machine `stripped`, per Stake `in_doubt`, per
commander at work the act, its `length` and `spent`). Hashed as blocks after their rows, so a match with no tamper row and no doubt keeps its chain; `relight` is apart, and names its own.

**Contract paths.** `proto/**`, `rules/**`, determinism code, the save container (AGENTS.md section
5's version), the event vocabulary, `library/**`, `holdfast.md`, `study.md`, the spec.

**Measured** (`study.md` section 7): how often tampering pays and how often the commander dies doing
it; how often a Stake falls in doubt, by cause; the share of route time spent scanning. First
figures: decisions-log item 344 (6).

### 8.9 M7: each machine senses for itself (tag `v0.4.0-m7`)

**Goal.** A seat's machines stop sharing one perfect map (item 229, points 51 and 62), with a real
line-of-sight model behind the sim's sight seam (`crates/sim/src/sight.rs`, whose one model today,
`RadiusOnly`, answers "visible" for every point in a radius, item 144 (4)); fog as the seat's
knowledge of the ground, with the fog-aware leg search and its fog price (item 168 (10)); rule A
for a beacon's "nearest", built with fog (item 226 (5)), with `targeting.md`'s octile sentence
rewritten (item 228 (6)); the scouts' routing, folded into the new sensing (item 227, point 32);
the Sensor Spire's licence trigger (spec section 8); and the kin line's second step, kin on the
network (`study.md` section 3.1). Marked contacts start carrying news a gun did not see itself
(`holdfast.md` section 18). `sense1` re-points M5's and M6's "seen" (a hand seen, a challenge) at
the new sensing in the pull request that moves every chain, and says so.

**Before it.** The sensing design batch, answered in decisions-log items 337 and 351, the Push view last (item 359 (1)):

- **A seat knows what its connected sensors report.** Until radio (M8) the connection is buried
  cable: a Stake joined to the seat's core by whole cable reports, whatever its grade, and what one
  reports whose trust is below Vouched is unconfirmed, so no gun fires on it. A cut leaves that
  part of the map stale. A unit in the field acts on its own eyes and
  reports what it saw when it reaches a connected Stake, with the sighting's age; one that falls
  first reports nothing. Item 351 rules three exceptions: when the core falls, its oldest standing
  Stake and those cabled to it speak for the seat; and in a Lull, the seat knows what its commander
  has seen and all of its own.
- **A gun senses for itself, with line of sight.** Only the mortar may fire at what it cannot see,
  on a marked contact in its range.
- **Ground and walls block sight**, read over the top of each column; units and other structures do
  not.
- **The map keeps generated ground and vents known**, dims ground never seen, and shows craters,
  walls and lost contacts as last known, a contact with its age.
- **A unit plans its walk over the ground its seat knows** and plans again when it meets what it did not
  expect. The fallback, if the tick budget (G3′-real) or P3 breaks: it walks the true ground, as
  today.
- **What the screen shows during a Push** is what the seat has been told, with a host-only test
  switch that shows the other way to the client of the seat played at this machine and to nothing
  else: never the external seat, whose view feed is still what its seat has been told (item 359 (1);
  `sensing.md` section 7). Both ways are drawn from the same two facts, what a unit saw and what the
  seat was told, so the sim builds them once.

**The design note** the answers ask for is `sensing.md` (decisions-log item 347). It settles where a
seat's picture is kept, what a unit carries, what each machine and mandate reads, the seat's ground
and what Easy does without a map that fills itself, and puts six questions to the owner (its
section 9), which are answered before `sense0`: all six as recommended (decisions-log item 351).

| Lane | What and where | Reviews |
|---|---|---|
| `sight0` (built, item 348) | one sight function in place of several, the walk line of sight will ask, and the figures that set the rooms and the ground's shape; no chain moves | two |
| `sense0` | proto and rules: eye and top heights and the sensing rows (built as `sense0a`, item 352); its other pieces go to the lanes that first write or read them (item 353 (6)) | two |
| `reach1` (built, item 356) | the verifier and the sim: a raid may go on an old look of a Stake, warned (`W0720`; item 355 (1)), before `sense1b` | two |
| `sense1a` to `sense1d` | the sim, in order: line of sight and own eyes (built, items 353 and 354); groups, reports, carrying and the scouts' routing (`sense1b` part one, built, item 357), then marks as places and kin on the network; a seat's ground, walking by it and rule A; the Sensor Spire | two each |
| `sense2`, `sense2a` | the gateway (the fog filter, the briefing and recap from reports, the estimates) and the Ledger's warnings | two each |
| `sense3` | the operator (scouts sent and brought home, reads of the new picture, the Spire as a play) | two |
| `sense4` | the client (dimmed ground, last-seen marks, unconfirmed contacts, and the Push view of item 359 (1) with its test switch) | two |
| `sense5` | gunfire heard (ruled, decisions-log item 351), with its own contract piece; may slip to M8 | two |

**Chains and goldens.** Every chain (sight feeds the hashed sightings, `crates/sim/src/tables.rs`'s
sighting table), the path-hash file the cross-OS guard compares, every estimate golden, the
nightly. **Gates.** G3′-real's alarm with line of sight, P3's repath and estimate figures with
fog-aware routing (AGENTS.md section 9, item 11).

**Contract paths.** `proto/**`, `rules/**`, determinism code, the save container, `targeting.md`.

### 8.10 M8 and M9: Signals, radio and the trust phase (tags `v0.4.0-m8` and `v0.4.0`, S4's close)

*The lanes and sizes below are replaced by `m8-plan.md`, and the design is `signals.md`, ruled (decisions-log item 396).*

**Goal.** Radio with the Signal spar (the spec's Radio Mast) and its licence trigger; marked
contacts carry the medium that brought them, so a card can trust cable and doubt radio; every
contact that arrives by radio is unconfirmed by the rule a Stake in doubt already follows, and radio
never witnesses (`study.md` sections 3.7 and 6.3); Lapsed and Outcast as the batch rules them, with
two questions the batch answers, proposed by the main session and held (`study.md` section 6.3):
whether an order heard on the air and refused is a challenge passed, and whether a Lapsed key-core
takes tampering acts at half time (`tamper.lapsed_percent`); the kin tag as an emission an enemy
listener may hear, as the batch rules; the radar lab, folded into the radio contest (item 226 (6),
point 18); P7, mast coverage rebuilt for 200 masts within 1 ms (spec section 16), as the half's
depth gate; and of the radio contest (moved into S4 by item 227, point 37), what the radio batch
rules.

**Before it.** The radio batch (`holdfast.md` section 20, item 3; the owner's direction, not yet a
ruling, in decisions-log item 359 (2)): Lapsed, Outcast, false reports
beyond the unconfirmed rule, static, whether a seat may cast out its own Stake, what radio is for
when cable reaches everywhere a seat holds, surety's price on radio, and the two proposals above.
Tampering has left this batch for a milestone of its own, M6 (section 8.8; decisions-log item
309 (2)).

Lanes `radio0` (contract), `radio1` (the sim), `radio2` (the Ledger), `radio3` (Easy's plays and
readings: raise a mast, re-key, purge, "a Stake of yours is Lapsed"), `radio4` (the client) and
`p7` (the bench), each two reviews; sized when the batch is answered.

**Then the stage closes**: the version pull request for `v0.4.0` (two reviews, `xtask/**`), the
tag on the owner's word, the "major" tier's timed certifying runs, fuzz and challenge arms (item
228, point 41), the `-dev` pull request, and the owner's stage demo (AGENTS.md section 10, item
8). At the close the owner places beacon capture and the turning of a machine or Stake (item 227,
point 37; item 290 (11)) and says whether the delegation runs into S5 (item 228, point 42).

### 8.11 Sizes at a glance

| Milestone | Lanes | Lines (estimate) | Chains |
|---|---|---|---|
| M2 | 5 | 6,000–8,500 | none |
| M3 | 6 | 7,800–10,800 | every chain (point 51) |
| M4 | 4 to 6 groups | 7,400–10,000 | where a guarantor stands |
| M5 | 7 (`study1k` added, `study4` split) | sized by `study0` | where a seat has a House or a tag is fitted |
| M6 | 9 (`tamp1` and `tamp4` split; `relight`, `flick`) | sized by `tamp0` | where a commander tampers or a Stake falls in doubt; `relight`'s own |
| M7 | 11, `sense5` included, which may slip to M8 (`sensing.md`, section 8; item 351) | more than the 6,500–10,600 first planned; sized by `sight0`'s figures | every chain (sight, then reports, then walking) |
| M8 | see `m8-plan.md`, which replaces the six lanes and 8,000–12,000 lines first planned | sized step by step | where radio is used, and wherever a unit acts out of touch |
| M9 | the contest (`m8-plan.md` section 3) | sized after M8 | where an enemy is overheard, lied to or drowned out |

### 8.12 Where the carried inputs land

| Carried input (source) | Lands | Why |
|---|---|---|
| Every gun onto cards (item 229, point 51) | **M3** | Ruled for this half; the precondition for the draft and for research. |
| Surety with its price (point 57; `holdfast.md` section 7) | **M4** | Matters once every gun needs vouching; a play the Steward drafts; precedes radio, whose price it carries. |
| Research: the kin tag and smarter judgement for bolder siting (item 287 (3)) | **M5** | Item 290 (2), (7) to (12); `study.md`. |
| Tampering (`holdfast.md` section 11) | **M6** | Item 290 (10), (11), and the owner's ruling, item 309 (2), which places it apart from radio; beacon capture and turning stay placed at S4's close (item 290 (11); section 8.8). |
| Each machine sensing for itself, line of sight (points 51 and 62); fog, rule A, the fog-aware leg search and fog price, `targeting.md`'s octile sentence (items 226 (5), 168 (10), 228 (6)); the scouts' routing (point 32); the Sensor Spire's licence trigger (spec section 8) | **M7** | Fog is the seat's knowledge of the ground, which the new sensing defines; the Spire is a sensing structure. |
| Radio, the Signal spar and its licence trigger, the trust phase: Lapsed and Outcast (points 61 to 63); the radio contest (point 37); the radar lab (point 18); P7 (spec section 16) | **M8** | Ruled for this half, "when emissions matter"; what S4 builds of the contest is the radio batch's. `m8-plan.md` section 3.1 says where each part goes, and the contest is a milestone of its own, M9 (item 396 (1)). |
| The award fund (spec section 7) and the symmetric three-way generator with fairness tests (spec section 17's S4 row; point 37) | **S5** | Item 290 (3). The research design names neither, so neither comes back into M5. |
| Beacon capture, and a machine or Stake turned to the toucher's seat | **placed at S4's close** | Item 227, point 37; item 290 (11). |
| A rebuild drone heading straight for an unseen cut; a wait reason naming an unseen cut's column (item 288 (5)) | **built** (M7's `sense1b3-news`): the crew walks the run and looks, and the wait reason names no column until the cut is seen | Item 290 (4); `sensing.md`, section 6. |
| The synthesised sounds (item 282) | **kept as placeholders** until a proper audio system, which no stage has placed yet | Item 290 (5). |
| The merge queue and test tiers (point 29); the dependency-update lane (point 32) | **M0** | Ruled; they shorten every later lane. |
| Re-dating the "owner, at S3's demo" and "the v0.1 gate" markers (items 227 (6), 228 (6)); every marker dated "owner, at the three towers' close", found by `git grep` in the committed tree at `089498a7`: `crates/sim/src/rote.rs:48` (`MAX_ROTE_CARDS`), `crates/sim/src/cable.rs:40`, `crates/sim/src/holdfast.rs:336`, `crates/sim/src/marks.rs:32`, `rules/README.md`'s rows at lines 340, 341, 343 and 344, and eleven comments in `proto/gp/v1/rules.proto` (lines 299, 310, 316, 321, 932, 934, 963, 970, 977, 984 and 1138) with their copies in the generated tree | the next pull request touching each file (a proto comment is a contract change, AGENTS.md section 5) | Told items (point 33): re-dated to S4's stage demo. |

**Moved to S5 or later.** Ruled (item 290 (1)): the player's own doctrine at a built-in seat
(S5). Ruled (item 336): sleepers and seeding, with the owner's revisit of them (S5). The main
session's placements (decided; the owner can veto; item 290 (1) records none of them): Normal and Hard as minds over the same engine (S5); Sworn's Stake rotes (S5); the generic
fill that lets a player's template become a play (S6). Held for the owner: units on cards; and
reading a built-in seat's sealed orders after a match, which the owner left to be decided when S7
is detailed (decisions-log item 309 (4)): a policy question, since AGENTS.md section 7 keeps every
seat's playbooks secret from the others. Editing the Steward moved the other way, from S6 into M4
(item 290 (3)).

**Still held, carried from S3's close** (items 226, 227 and 228, as they record them): the owner's
global release rules (point 26); the decision tick's kinds' disagreement; item 217 (6)'s veto list
and its two screenshot observations; the lane limit's wording in spec section 15; `vcap`'s two
questions and PR #183's wire gaps; item 162 (8)'s stage-forecast proposal; the release branch (item
228 (9) (g)); and the questions item 229 (12) adds that item 290 has not answered. Held by item
290, and brought back when S5 is detailed (item 336): a sleeper's effects, what wakes it and what
each side is told, apart from the scan's report (the working draft, including whether the toucher is told that a machine runs no alg it
holds, which reveals something of another seat's sealed rote). Held by item 290: whether an enemy hand wipes a pressed grade; turning and capture; carry-over
between matches (`study.md` section 9). Held by item 290 (16): the radio batch's two proposals
(section 8.10); the sleeper draft is S5's (above). Of the rest of that batch, tampering as a milestone
of its own is ruled (decisions-log item 309 (2)), the mortar's check against a splash that holds
an own asset is answered (item 301), and reading a built-in seat's sealed orders after a match
waits for S7 (item 309 (4)).

### 8.13 Risks, and the fallbacks written now

The fallbacks continue F1 to F3 (section 9). They are this plan's (decided; the owner can veto);
taking one is the owner's, at the milestone's review.

- **The doctrine cannot express Easy byte for byte.** `doc1`'s test fails. **F4:** the lane stops,
  and the gap comes back as a short design note; nothing is re-blessed to pass.
- **Cold start's first round is own fire.** A raw core gun fires on motion (item 290 (3)). **F5:**
  if the harness shows a raw core gun destroying most of a seat's drones in round 1 of most Cold
  start matches, the figures come to the owner with the other two options put with the raw-gun
  question (the core's gun resting until a rote is installed; the core's gun sparing the seat's
  own); no cap is added (AGENTS.md section 12).
- **The hottest path.** Every gun reading its rote each beat, then clear line and clear blast, then
  the anomaly test, then line of sight. **F6:** if G3′-real's alarm or P1 breaks, the
  lane does not merge, and brings the figures with the cost model's options (as F3).
- **"Never vouch" still wins after M3.** Measured at M3's close: in the harness's arena it won 11
  of 40 against Easy (item 310). The arm stays in the arenas; if it wins again it is recorded and
  brought to the owner, not tuned (item 227, point 35).
- **The game plays itself.** **F7:** if Playtest mode shows most drafts sealed unchanged, the
  figures come to the owner with the draft question's other options (a button; drafts in Probation
  only).
- **A design batch is late.** **F8:** if what M7's design note puts to the owner is not answered when M6 closes, the merge
  queue, the docs passes and S5's design notes fill the time, and nothing is built ahead of a
  design. **F1′:** if radio cannot be playable by S4's close, S4 may close on M2 to M7 with radio at
  S5's head; that moves an owner ruling (points 61 to 63), so it is the owner's.
- **The sleepers waited on the owner.** **F9** is closed: the owner moved sleepers and seeding to S5
  (item 336), so M6 builds strip, the log anomaly, doubt and the scan; M6's tag waits for the
  owner's word, as every tag does.
- **Tampering or the walk dominates; algs make proving a trap (from S5, item 336); raids feed the defender;
  unconfirmed contacts confuse.** `study.md` section 10; each measured by the harness and recorded,
  not tuned.
- **Contract churn.** Nine contract pull requests, several save-format moves and two every-chain
  re-blesses (M3, M7) in one half. Each is additive where it can be, single-concern, explained and
  reviewed twice.
- **The draft reaches past the advisor's rights.** It must not: the advisor keeps
  `ADVISOR_METHODS`, which gains only the one composition that writes nothing (decisions-log item
  315 (4)), and never holds `plan.submit` (AGENTS.md section 3 rule 3); `draft1`'s second review
  reads exactly that.
- **The half is long.** Seven milestones. Each ends playable and is tagged on the owner's word.

## 9. Known weak points and fallbacks, written before the stage starts

The weak points are `holdfast.md`'s (sections 18 and 19). The fallbacks are this plan's (decided;
the owner can veto), written now as AGENTS.md section 10 item 6 asks; taking one is the owner's,
at the milestone review.

1. **Holdfast governed only the Sentry until every gun ran cards**, so "never vouch" might win
   the three towers' matches. Accepted by the owner (item 229, point 51). From M3 every gun runs a
   rote, and the "never vouch" arm, even with Easy at M1, won 11 of 40 at M3's close (item 310);
   the harness's "never vouch" and "never commission" arms keep recording it.
2. **Round 1 could be nothing but friendly fire.** The arc drawing, the Ledger's warning with its
   Fix, and the memo answer it; the harness counts it in slice 1.
3. **One rote may dominate**, making the cards an upgrade path. The reply delay is the first
   counterweight; the harness looks for it in slice 2.
4. **Buried cable has almost no counterplay** (accepted, item 229, point 65).
5. **The arc warnings are rough**: straight-line geometry between named places.

**Fallbacks.** F1 to F3 are the fun gate's written fallbacks, the gate embedded in the stage's
named depth task, the three towers (section 1). S4's second half's risks and its fallbacks F4 to
F9 and F1′ are in section 8.13.

- **F1, scope.** If slice 3 is not playable when slices 1 and 2 are, the three towers may close on
  slices 1 and 2, with cable and Mark moved to the head of S4's second half. The owner decides at
  the review.
- **F2, the verdict.** If the owner finds writing a tower's rote not readable or not fun, the
  milestone does not close: the next step is a short design batch on the cards and the editor,
  brought to the owner before more slices are built.
- **F3, timing.** If the card-heavy case breaks P1, or Sentries break G3′-real's alarm, the slice
  does not merge: the lane brings the measured figures, with the cost model's options, to the
  owner. No cap on Sentries or cards is added for balance (AGENTS.md section 12).

## 10. Deliberately left out of the first half

Rotes for units and for today's guns; commander styles, the roster, Sworn and Bound (S5); surety;
radio, the Signal spar, Lapsed, tamper, Outcast and forged marks; a line-of-sight model (a challenge
reaches what the Sentry's sensor sees through the sim's existing sight seam, which is radius-only
today, decisions-log item 144 (4); real line of sight is later work for that seam, with S4's second
half, when each machine senses for itself); the code view (S6). Everything in AGENTS.md section 11
stays out. Section 8 places what S4's second half builds of these (item 290): today's guns on cards
(M3), surety (M4), tampering by a commander's hand (M6, item 309 (2)), line of
sight (M7), and radio, the Signal spar, Lapsed, Outcast and false reports (M8).
