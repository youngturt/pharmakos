<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M7's second wave: the lanes after `sense1b` part one

This is the plan for the next wave of S4's seventh milestone, M7 (`s4-plan.md` section 8.9; the design
is `sensing.md`). It starts from `main` once `sense1b` part one has merged and the main session has
recorded it as item 357 (reserved for it by item 358 (4)), and once this plan has merged (item 360, which the lanes
cite, merged with pull request #413), so no run passes `docs_ref` and a lane may edit the
design text its section names. It is eight pull requests,
each a task of its own in section 3 with its own heading, branch, Owns, Needs and Acceptance, built
through `.claude/workflows/wave-lanes.js` in six runs of one or two agents (section 2.2; AGENTS.md
section 6 allows at most four at once). Every rule here is cited to the decisions log or a design
note; the main session's own calls are marked **decided; the owner can veto**. The AI reviews of this
plan are not independent review.

## 1. Goal

When this wave has merged:

- a seat is shown only what it has been told, with its commander and what the commander sees drawn
  live (`sense2-told`; item 360 (4));
- a report carries its word and both its times (`sense1b2-word`, `sense2-wire`);
- a Push draws the seat's own units out of touch and its cut-off Stakes at their last report, with a
  host-only test switch for the other way (`sense2-push`; item 359 (1));
- marks name places, a structure can be marked, and kin is known on the network (`sense1b2-marks`);
- the Ledger reads the seat's picture as the machines will (`sense2a`);
- and Easy plays under fog without growing stronger (`sense3-scouts`, `sense3-picture`; the owner's
  "relax on the meta gameplay" holds).

Not in this wave, and next for the sim once `sense1b2-marks` has merged: **`sense1b3`**, carried news
(the hand seen, the cut and the thing lost of `sensing.md` section 7, which `news_room` loads and
nothing yet reads) and "seen gone" for every machine (item 351 (6); today only Survey and Attack strike
off). Until it lands, a feed line whose only witness is a field unit or a group that does not speak
for the seat is never told, though `sensing.md` section 7 says such news "becomes a feed line when the
seat is told". That is a gap in the build, not the rule working: `sense1b3` closes it, and
`sense2-told`'s pull request says which lines go untold until then. `sense1b3` also carries the news of
the seat's own machines out of touch: a private line about one (`killing_shot`, `attack_ended`,
`charge_lost`, a rote's own lines and a mark's) reaches its seat at once today, and is told with its
machine's report once `sense1b3` lands (item 361 (5); decided, the owner can veto). Then `sense1c` (the seat's ground
and the fog price), `sense1d` and `sense4` (the client), as `sensing.md` section 8 lists them.
These lanes are planned in `m7-plan-3.md`.

## 2. What is settled, the runs, and the order of merging

### 2.1 What the decisions log settled

The rulings each lane builds on, in short; each lane's Implements line names the items to read whole.

- **What a seat knows** (item 337 (1) and (2)): only what its connected sensors report. Every Stake
  joined to the core by whole cable reports; one below Vouched reports too, unconfirmed. A unit in the
  field reports when it gets back, with the sighting's age; a scout that dies tells nothing.
- **The guns** (item 337 (3)): a direct-fire gun needs its own sight of the target; only the mortar may
  fire on a marked contact in range that it cannot see.
- **Who speaks for the seat** (item 351 (1)): the core's group, or, once the core has fallen, the group
  of the seat's oldest standing Stake.
- **A playbook's conditions in a Push** (item 351 (2)) read what the commander sees and what it was
  last told at a Stake.
- **In a Lull** (item 351 (3) and (4)) the seat knows what its commander has seen, and always knows its
  own: its Stakes, machines and units, where they stand and in what state.
- **Seen gone** (item 351 (6)): any machine that sees an old contact's place empty strikes it off, a
  Stake or a building at once and a unit after a minute.
- **A raid on an old look of a Stake** (items 355 (1) and 356): allowed and warned of; Easy is kept as
  built.
- **The Push view** (item 359 (1)): what has been told, with a test switch for item 337 (7)'s option A.
- **The commander in a Push** (item 360 (4), the owner's answer to the fog brief's question 9, "Live,
  with its sight"): the commander and what it sees are drawn live.
- **No tuning** (item 227, point 35, and the owner's word of 2026-11-25): Easy and the doctrines change
  only where they cannot play without it; an open band is recorded and acknowledged, not chased.

### 2.2 The runs

Two lanes in one run share no source file (AGENTS.md section 6: ownership is by file), and a builder
cannot wait for another pull request to merge, so a run starts only once everything its lanes wait for
has merged (decided; the owner can veto). Three things set the runs:

- the gateway, which six of the eight touch, so each run has one gateway lane;
- the sim, which `sense1b2`'s two parts own whole in turn;
- the operator-output pins (the `crates/gamectl/tests` files and `crates/gateway/tests/advice.rs` that
  hold Easy's play), which five lanes move, so one lane holds them at a time.

A golden that two lanes in one run both move is the one exception: the later lane takes `main` by a
signed merge and re-blesses it (section 2.4).

| Run | Lanes, run together | Starts once these have merged |
|---|---|---|
| 1 | `sense2-told` | `sense1b` part one (item 357) and this plan (item 360 merged with #413) |
| 2 | `sense1b2-word` | `sense2-told` |
| 3 | `sense2-wire`, `sense3-scouts` | `sense1b2-word` |
| 4 | `sense2-push`, `sense3-picture` | `sense2-wire` and `sense3-scouts` |
| 5 | `sense1b2-marks` | `sense2-push` and `sense3-picture` |
| 6 | `sense2a` | `sense1b2-marks` |

Why each waits where it does:

- `sense1b2-word` adds sighting columns, which the gateway's hand-built snapshots in
  `crates/gateway/src/surface.rs`'s tests must fill (as `sense1b` part one filled `sighting_told`), and
  that file is `sense2-told`'s. Both lanes also move Easy's play, and so the pins.
- `sense3-scouts` needs the told rule to measure under, and the pins after `sense1b2-word`.
- `sense2-push` needs `sense2-wire`'s `gateway.proto` and gateway files, and `sense1b2-word`'s columns.
- `sense3-picture` needs `sense2-wire`'s fields.
- `sense1b2-marks` needs the gateway's `strings.rs` after `sense2-wire`, `surface/watch.rs` after
  `sense2-push`, and the pins after `sense3-picture`.
- `sense2a` needs `sense1b2-marks`'s `KIN_NETWORK` and its verifier files, and `surface.rs` after
  `sense2-push`.

### 2.3 The order of merging

| Step | Pull request | Run | Waits for steps |
|---|---|---|---|
| 1 | `sense2-told` | 1 | none |
| 2 | `sense1b2-word` | 2 | 1 |
| 3 | `sense2-wire` | 3 | 1, 2 |
| 4 | `sense3-scouts` | 3 | 1, 2 |
| 5 | `sense2-push` | 4 | 1, 2, 3 |
| 6 | `sense3-picture` | 4 | 2, 3, 4 |
| 7 | `sense1b2-marks` | 5 | 2, 3, 5, 6 |
| 8 | `sense2a` | 6 | 1, 2, 3, 5, 7 |

Inside a run either pull request may land first. The later one then takes `main` by a signed merge,
re-blesses the goldens both moved and runs the full check again.

### 2.4 Shared files

Each is edited by a later lane only after the earlier one has merged.

| File or area | Lanes, in edit order |
|---|---|
| `crates/sim/src/sight.rs`, with its tests | `sense2-told` (the whole file), then `sense1b2-word`, then `sense1b2-marks` (each owning the sim whole) |
| the rest of `crates/sim` | `sense1b2-word`, then `sense1b2-marks` |
| gateway `src/surface.rs` | `sense2-told`, then `sense1b2-word` (the tests' hand-built snapshots), then `sense2-push` (the method's dispatch), then `sense1b2-marks` (the snapshots, if the mark columns reach them), then `sense2a` (`verifier_scope`) |
| gateway tests that build a snapshot by hand (the unit tests in `crates/gateway/src/surface.rs`) | `sense2-told`, then `sense1b2-word`, then `sense1b2-marks` |
| gateway `src/surface/watch.rs` | `sense2-told`, then `sense2-push` (`get_view`, `visible_units`), then `sense1b2-marks` (the mark lookup) |
| gateway `src/surface/knowledge.rs` | `sense2-told`, then `sense2-wire`, then `sense2a` (`verifier_sightings`) |
| gateway `src/surface/seen.rs`, `src/feed.rs` | `sense2-told`, then `sense2-wire` |
| gateway `src/strings.rs` | `sense2-wire`, then `sense2-push` (if the flip's audit line needs a word), then `sense1b2-marks` |
| `crates/gateway/tests/told.rs` (new) | `sense2-told`, then `sense2-push` (the interim test rewritten), then `sense2a` (one test) |
| `proto/gp/api/v1/gateway.proto` and its generated file | `sense2-wire`, then `sense2-push` |
| the operator-output pins: `crates/gamectl/tests/{operator,operator_host,wizard,arena,nightly,pricing}.rs`, `crates/gateway/tests/advice.rs`, `crates/client-gdext/tests/wizard.rs` | `sense2-told`, then `sense1b2-word`, then `sense3-scouts`, then `sense3-picture`, then `sense1b2-marks` |
| `crates/operator` | `sense3-scouts`, then `sense3-picture`, then `sense1b2-marks` (`price.rs`'s forced arm only; neither `sense3` part edits `price.rs`) |
| `crates/gamectl/src/{cli,lib,host}.rs` | `sense2-push` only (`sense3-picture` adds no field to a type `host.rs`'s tests build) |
| verifier `src/{catalogue,strings,arc,lib}.rs` (`lib.rs` for `VERIFIER_VERSION` and its `mod` lines), `tests/verifier.rs` (the `Carries` table), `tests/plan_error_table/mod.rs` | `sense1b2-marks` (`0.1.0-s4.18`, E0532), then `sense2a` (`0.1.0-s4.19`, W0721 to W0723, `mod sensing;`) |
| `crates/bench/src/quick.rs` | `sense1b2-marks`, then `sense2a` |
| Golden areas, re-blessed by each later lane after it takes `main`: `tests/golden/verifier/**`; `tests/golden/scenarios/**` (every scenario chain, the `against-easy*` chains among them, and `nightly-result` and `arena-result`); `tests/golden/determinism` (`sense1b2-word` and `sense1b2-marks` only); the gateway's goldens under `tests/golden/gateway/` (verify, save, `view_*`, `get_vocabulary`, `instantiate_suggested`, recap and beacon) and their Godot copies under `godot/fixtures/` (`view_*.jsonl`, `vocabulary.json`, `instantiate_suggested.json`, `beacon_*.json`, `recap_*.json`, `own_steward.json`, `feed_ledger_memo.json`, `get_status_probation.json`, `list_templates_guided.json`); `tests/golden/schema/get_schema` and `tests/golden/proto/expected.method-scopes.txt` (the methods); `tests/golden/proto/expected.rules.v1.json`; `tests/golden/docs/` (`gamectl docs`); `tests/golden/operator/` (the wizard reports) | every lane that moves one |
| `SNAPSHOT_VERSION` 29 (`sense1b2-word`) and 30 (`sense1b2-marks`), rules revision 22 (`sense1b2-marks`), `SAVE_FORMAT_VERSION` 16 (`sense2-wire`), `VERIFIER_VERSION` | each number held by one lane, so no clash |
| `docs/design/sensing.md` and the other design notes | each lane edits only the sections its own task names, landed in merge order |
| `decisions-log.md`, `CHANGELOG.md` and `AGENTS.md` | the main session only (among them AGENTS.md section 5's sentence on the save's format version, for `sense2-wire`'s version 16) |

## 3. The lanes

### `sense2-told` — `crates/gateway`: a seat is shown only what it has been told

- **Branch:** `feat/gateway-sense2-told`. Run 1, merge step 1. It is the first of `sense2`'s three pull
  requests, split as `sense1a` was (item 353; decided, the owner can veto).
- **Reviews:** two. The riskiest path is the fog filter and what a seat is shown (AGENTS.md section 7;
  `crates/gateway/src/fog.rs`). Lenses: secrecy and the fog filter; true to the rulings (items 351, 359
  (1) and 360 (4)).
- **The determinism chain moves:** no.
- **Owns:**
  - `crates/gateway`, whole: no other lane is in it in run 1. The files it is known to change are
    `src/host.rs` (`LiveVision` and `WorldSight`), `src/fog.rs`, `src/surface.rs` (`absorb_events`'
    witnesses, `private_place`, `shot_sight`), `src/surface/{seen,knowledge,watch}.rs`,
    `src/surface/planning.rs` (`compose_tamper`), `src/feed.rs` (comments), `tests/view.rs` and the new
    `tests/told.rs`.
  - `crates/sim/src/sight.rs`, whole, with its tests: no other lane is in the sim in run 1. It holds no
    new state and moves no chain.
  - The operator-output pins (AGENTS.md section 6; items 145 (7) and 233), since Easy reads what this
    lane changes: `crates/gamectl/tests/{operator,operator_host,wizard,arena,nightly,pricing}.rs` (the
    last three beyond section 6's list), `crates/client-gdext/tests/wizard.rs`, and
    `tests/golden/scenarios/{nightly-result,arena-result}/`.
  - The scenario chains and the gateway goldens it moves, and their Godot copies.
- **Builds:**
  - **One rule for "the seat sees it now"**, in the two `Vision` impls. A sensor counts where its looks
    go to `Holder::Seat` (`sensing.md` 3.1; item 351 (1)), and so does the seat's own commander,
    wherever it stands: in a Push the commander and what it sees are drawn live (item 360 (4), "Live,
    with its sight"), so the screen matches what its orders react to (item 351 (2)). The exception is
    needed because `sense1b` gives a commander in the field a holder of its own
    (`World::commander_picture` answers `Holder::Unit`), whose looks reach the seat only at a Stake. In
    a Lull the seat's own picture counts too, which the close of the Push already filled with what the
    commander saw (`sense1b` part one; item 351 (3)).
  - Sim reads, in `sight.rs`: `Sight::told_sees` and `Sight::told_ground_shown_from` (from the
    `holders` column `Sight` already keeps, plus the commander), and `World::told_by` beside `seen_by`.
  - Re-pointed to the told rule:
    - the view feed and `ground_shown_from`;
    - `sight_key`, so a cut or a join sends the ground again;
    - the feed's witnesses, a private line's place and a shot's sight (replacing items 279 and 289's
      test; `sensing.md` 7; item 347 (2));
    - `name_sightings`, `verifier_sightings`, `commanders_in_sight`, `known_guns`, `known_stakes`,
      `remembered_stakes`, `enemy_grades`, `list_beacons`, `get_beacon` and `compose_tamper`.
    - Each counts the commander as the view does, since it is one rule: the main session's reading of
      items 351 (2) and (3) and 360 (4) (decided; the owner can veto).
  - `Remembered` gains the seat's told tick, read from `SightingTable::told()`. It is used inside the
    gateway and not yet on the wire, for `sense2a`.
  - What only a field unit (other than the commander) or a group that does not speak for the seat
    sees is not drawn, named or put in the feed (`sensing.md` 3.2).
  - **An interim, until `sense2-push`.** The seat's own things stay shown live by the fog table's owner
    row, where item 359 (1) draws own units out of touch and cut-off Stakes at their last report;
    `sense2-push` builds that and rewrites `the_seats_own_field_unit_and_cut_off_stake_are_drawn` to it.
    In a Lull the seat's own things are shown with their state (item 351 (4)). No fog, an eliminated
    seat and an ended match lift as now (`sensing.md` 7).
  - Not built here: the fog price and the seat's ground (`sense1c`), and carried news lines
    (`sense1b3`).
- **Implements:** items 337 (1) and (2), 347 (2), 351 (1) to (4), 359 (1), 360 (4); `sensing.md` 1,
  3.1, 3.2 and 7.
- **Needs:** `sense1b` part one merged (item 357).
- **Acceptance** (in `crates/gateway/tests/told.rs`, a new target, unless another file is named):
  - `a_scouts_sighting_is_not_shown_until_it_reports`;
  - `a_cut_off_stakes_sighting_is_shown_once_the_cable_joins`;
  - `the_commander_and_what_it_sees_are_drawn_live_in_a_push`: a contact only the seat's commander
    sees, in the field and away from every Stake, is drawn, named and in the feed during a Push, and
    one only a scout sees is not. It must fail if the rule counts only `Holder::Seat`;
  - `the_seats_own_field_unit_and_cut_off_stake_are_drawn` (the interim above);
  - `a_lull_shows_what_the_commander_saw`;
  - `sight_key_moves_on_a_cut_and_on_a_join`;
  - the existing `the_view_uses_the_sims_own_sensor_rule` (`crates/gateway/tests/view.rs`), held to the
    told rule.
  - The confinement tests are unchanged: nothing new steps, seals or ranks (AGENTS.md section 3 rule 2).
- **Re-blessed, each move named:** the `against-easy*` chains, the nightly and arena results, the
  view keyframes (`tests/golden/gateway/view_*`) and their Godot copies (`godot/fixtures/view_*.jsonl`),
  and the wizard reports.
- **Contract PR:** no wire, save or event change. Design text only: `sensing.md` 7 and the spec's fog
  sentence.
- **`cargo xtask package`:** yes, run by the main session before the merge (AGENTS.md section 9): the
  Godot copies of the view goldens move.
- **PLACEHOLDERs:** none. **Asks:** none.

### `sense1b2-word` — `crates/sim`: a report's word, both its times, and each own thing's last report

- **Branch:** `feat/sim-sense1b2-word`. Run 2, merge step 2. It is the first of `sense1b2`'s two pull
  requests, split as `sense1a` was (item 353; decided, the owner can veto).
- **Reviews:** two. The riskiest paths are `crates/sim/**` and determinism code (the snapshot format and
  the state hash), and the event vocabulary (AGENTS.md section 5). Lenses: the sim and determinism; the
  contracts and the rulings.
- **The determinism chain moves:** yes. The new columns are hashed state that the determinism match
  fills; the pull request names the first tick it diverges at and the rule that moved it, or says it
  did not move.
- **Owns:**
  - `crates/sim`, whole, `sight.rs` included now that `sense2-told` has merged; the sim tests; the
    scenario files and chains it moves; `tests/golden/determinism`.
  - Named places in the gateway, which no lane owns in run 2: the hand-built snapshots in
    `crates/gateway/src/surface.rs`'s tests and in any `crates/gateway/tests` file that builds one
    (the unit tests in `crates/gateway/src/surface.rs`), filled for the new columns as `sense1b` part one filled `sighting_told`;
    and the gateway's save goldens, which the snapshot's version moves.
  - The operator-output pins (as `sense2-told`'s list, with `crates/gateway/tests/advice.rs`), if
    Easy's play moves.
- **Builds** (`sensing.md` 3.2, 3.3 and 7):
  - **The flag.** `picture::Look` and `SightingTable` gain `unconfirmed`. A look is unconfirmed when the
    sensor that took it stood at a Stake whose grade in force was below Vouched, or at a Stake in doubt
    (ruled, item 337 (2); `study.md` 3.7; `holdfast.md` 8). A unit's own look is always confirmed,
    whatever the grade of the Stake it reports to. A handed look keeps its word (`sensing.md` 3.2). The
    flag is no bar to a mandate, and no gun fires on an unconfirmed look alone (`sensing.md` 3.3).
  - **The trusted look kept.** The last trusted look of a contact (its place, its seen tick and its told
    tick) is kept in the same row beside a newer unconfirmed one, so no room changes and a doubtful
    word never takes away a trusted one (3.3; item 342 (4)). Merges, reports and the commander's
    telling keep both looks, each by fresher-wins.
  - **When a unit left, and its last report** (decided). A table of its own, keyed by unit, hashed and
    saved, holds for each of the seat's units:
    - the tick it left: the last tick it stood at a Stake of a group that speaks for the seat (item 351
      (1)). The briefing's "how many and since when" reads it (`sensing.md` 3.2);
    - its last report, a tick and a place: the later of the tick it left, where it stood then, and the
      Push's first tick, where it stood then, since the Lull before a Push told the seat all its own
      (item 351 (4)). `sense2-push` draws a unit out of touch there, with the age (item 359 (1));
    - a unit that dies away from such a Stake keeps its row until the next Push's first tick, so the
      Push view can draw it until its death is told (item 337 (2): a scout that dies tells nothing);
    - its room stated in the source, with a typed refusal past it (AGENTS.md section 4.8).
    - The seat's commander has no row: it is drawn live (item 360 (4)).
  - **A Stake's last report** (decided). Each Stake row keeps, hashed and saved, the last tick its group
    spoke for the seat, or the Push's first tick if that is later. A Stake raised in this Push and never
    joined reports as of the tick it was raised. A Stake whose group speaks for the seat now is in
    touch, and is drawn live.
  - **The seen tick on a homecoming line.** `EnemyBeaconFound` and `SightingRefreshed` carry the time
    from a look's seeing to its telling, in value bits that every older value holds at zero. This is
    the event vocabulary's additive rule (AGENTS.md section 5; items 135 and 248), so the recap can give
    both times (`sensing.md` 7).
  - **An order brings what it names** (`sensing.md` 3.2). `World::set_attack_settings` writes into the Stake's group
    the commander's look of a target it names: a handle, or a named commander, with its place and seen
    tick.
  - The sim exposes `SightingTable::unconfirmed()`, the trusted columns, the left and last-report
    columns, and each Stake's last report, for `sense2-wire` and `sense2-push` to read.
  - `SNAPSHOT_VERSION` 28 to 29. Each new column is hashed as a block after its table's rows (item 136).
    A ragged restore, or one over a table's room, is refused with a typed `SnapshotError`.
- **Implements:** items 337 (2), 342 (4), 351 (1) and (4), 359 (1), 360 (4); `sensing.md` 3.2, 3.3 and
  7; `study.md` 3.7; `holdfast.md` 8.
- **Needs:** `sense2-told` merged (merge order step 1).
- **Acceptance** (in `crates/sim/tests/picture.rs`, a new target):
  - `a_look_from_a_stake_below_vouched_reaches_the_seat_unconfirmed`,
    `a_look_from_a_stake_in_doubt_is_unconfirmed`, `a_units_own_look_is_confirmed_at_any_stake`,
    `a_doubtful_word_never_takes_away_a_trusted_look`, `a_handed_look_keeps_its_word`,
    `a_unit_out_keeps_the_tick_it_left`, `a_homecoming_line_carries_its_seen_age`,
    `an_attack_order_hands_its_stake_the_target_it_names`;
  - `a_units_last_report_is_its_last_stake_or_the_push_start`,
    `a_unit_that_dies_out_of_touch_keeps_its_last_report_until_the_next_push`,
    `a_cut_off_stakes_last_report_is_the_tick_its_group_stopped_speaking`,
    `a_stake_raised_and_never_joined_reports_as_of_its_raising`;
  - must-trip tests on a restore that is ragged or over its room;
  - the snapshot round-trips hash-identically.
- **Re-blessed, each move named and explained:** the determinism chain and every scenario chain that
  moves, with the note that a re-blessed sealed replay is no longer the original match's (`sensing.md`
  8); the gateway's save goldens; the nightly and arena results and the pins, if Easy's play moves.
- **Contract PR:** yes: the snapshot format, the state hash and the event vocabulary; the text of
  `sensing.md` 3.3, 7 and 8.
- **`cargo xtask package`:** not required: no file under `library/`, `rules/`, `packaging/`,
  `LICENSES/`, `REUSE.toml` or `godot/` changes. If a Godot copy moves after all, the main session runs
  it before the merge.
- **PLACEHOLDERs:** none. **Asks:** none.

### `sense2-wire` — `proto/gp/api/v1/**` and `crates/gateway`: told ages on the wire, and the recap in the order of telling

- **Branch:** `feat/proto-sense2-wire`. Run 3, merge step 3.
- **Reviews:** two. The riskiest paths are the wire format (`proto/**`) and the save container
  (AGENTS.md section 5). Lenses: the wire and the save container; true to the rulings.
- **The determinism chain moves:** no.
- **Owns:**
  - `proto/gp/api/v1/gateway.proto` and its generated file under `crates/proto/src/generated/`.
  - `crates/gateway`, whole, but for the test files `sense3-scouts` holds in run 3
    (`tests/{advice,steward,doctrine_list}.rs`). The files it is known to change are
    `src/surface/{knowledge,seen,last_push}.rs`, `src/save.rs`, `src/strings.rs`, `src/feed.rs` and
    `tests/save.rs`.
  - The `get_schema` golden (`tests/golden/schema/`), `gamectl docs`' reference
    (`tests/golden/docs/reference`), and the gateway goldens it moves with their Godot copies.
- **Builds** (additive only, so `buf breaking` passes):
  - `told_age_ms` and `unconfirmed` on `KnownGun` (6, 7), on `KnownStake` (6, 7) and on `BeaconSummary`
    (19, 20). Each is written only where it differs from the seen age, or where it is set (decided).
  - `Event.seen_ms` (17), on a line the seat was told later than it was seen.
  - `GetBriefingResponse.units_out` (20), in a Lull only. It holds one row for each home Stake and unit
    kind: the count, and the time since the earliest left, read from `sense1b2-word`'s left column
    (the row's shape decided). It leaves out the commander and never says what a unit saw (3.2; item
    351 (3)).
  - The recap is ordered by the telling, with both times where they differ, from one string-table entry
    (`sensing.md` 7).
  - Save format 16 keeps each line's seen time. A version-15 save still loads, each line read as told
    when it was seen.
- **Implements:** items 337 (2), 351 (3), 359 (1); `sensing.md` 3.2 and 7.
- **Needs:** `sense2-told` and `sense1b2-word` merged (the flag, the left column, the seen age in the
  event values).
- **Acceptance:**
  - a round-trip test for each field;
  - a version-15 load and a version-16 round trip (`crates/gateway/tests/save.rs`);
  - a recap golden that holds a late report;
  - `units_out_counts_a_scout_by_its_trip_not_its_list`;
  - no chain moves.
- **Contract PR:** yes: `proto/**` and the save container. AGENTS.md section 5's sentence on the save
  ("at format version 15", and its list of older versions that still load) is the main session's to
  change, in its record of this lane: a lane edits no AGENTS.md.
- **`cargo xtask package`:** yes, run by the main session before the merge: the beacon and recap
  goldens it may move have Godot copies (`godot/fixtures/beacon_*.json`, `recap_*.json`).
- **PLACEHOLDERs:** none. **Asks:** none.

### `sense2-push` — `crates/gateway`, `proto/gp/api/v1/**` and named places in `crates/gamectl`: the Push view, and its test switch

- **Branch:** `feat/gateway-sense2-push`. Run 4, merge step 5. A pull request of its own (decided; the
  owner can veto): it adds an admin-scoped call and shows a seat what it was not told, so it is
  reviewed for that apart from the wire's pull request.
- **Reviews:** two. The riskiest paths are AGENTS.md section 7 (`src/scopes.rs`, `src/audit.rs`, what a
  seat is shown) and `proto/**`. Lenses: security (the scopes, the audit, the switch's reach and its
  default off); the wire and the rulings (items 359 (1) and 360 (4)).
- **The determinism chain moves:** no.
- **Owns:**
  - `proto/gp/api/v1/gateway.proto` and its generated file, after `sense2-wire`.
  - `crates/gateway`, whole, but for the test files `sense3-picture` holds in run 4
    (`tests/{advice,steward,doctrine_list}.rs`). The files it is known to change are
    `src/surface/watch.rs` (`get_view`, `visible_units`), `src/viewfeed.rs`, `src/surface/control.rs`,
    `src/scopes.rs`, `src/audit.rs`, `src/surface.rs` (the method's dispatch), `src/serve.rs`,
    `src/session.rs` and `src/headless.rs` (the flag's way in), `tests/told.rs` (the interim test),
    `tests/methods.rs` and the new `tests/push_view.rs`.
  - Named places in `crates/gamectl`, which no lane owns in run 4 (AGENTS.md section 6): `src/cli.rs`
    (`host` takes no operands today), `src/lib.rs`'s dispatch to `host::run`, `src/host.rs`,
    `tests/cli.rs`, and `tests/confinement.rs`'s `SOURCES` line if a file is added.
  - The method-scope golden (`tests/golden/proto/expected.method-scopes.txt`), the `get_schema` golden,
    `gamectl docs`' reference, and the gateway's view goldens with their Godot copies.
- **Builds:**
  - **The Push view** (item 359 (1); `sensing.md` 7). In a Push the seat is sent its own picture as it
    changes, live wherever the told rule sees (`sense2-told`). Each of its own units and Stakes is drawn
    live while the told rule sees it now, and otherwise at its last report (`sense1b2-word`'s columns),
    with the age the gateway works out from that tick, its kind, and no live state: no hit points, load
    or order, since none was reported (decided).
    - The commander is drawn live wherever it stands, with what it sees (item 360 (4)).
    - A unit a told sensor saw away from a Stake and then lost is drawn at its last report from a Stake,
      which may be older than what the seat last saw of it: never more than was told (decided).
    - A unit that died out of touch stays drawn at its last report until its death is told (a feed line
      the told rule lets through) or the next Lull (items 337 (2) and 351 (4); decided).
  - **The test switch's gateway side** (item 359 (1); decided, the owner can veto):
    - a `gamectl host` flag, fixed when the match starts and never passed by the lobby, in no config
      line, save or `match.json`, makes the switch available; without the flag there is none;
    - `get_view`'s answer says whether the switch is available and whether it is on, so a client that
      connects again draws its banner right (decided);
    - each flip is one admin-scoped call the gateway audits, with no token reissued (the scope decided:
      the admin connection holds the host's control, and the call reads nothing of any seat);
    - it reaches only the Push view sent under the seat token the host minted for its own client, the
      seat played at this machine (decided). It is keyed to that token, not to the seat, so the
      advisor's narrower token for that seat, the admin token, a spectator token and every other seat's
      token are sent the told view as before. A second connection holding that same token is the same
      reader under AGENTS.md section 7's per-seat tokens;
    - while it is on, that view also carries what every sensor of the seat's own sees now, its field
      units' and its cut-off groups' sensors and ground included, each such entity marked unreported,
      and draws the seat's own things live: the main session's reading of item 337 (7)'s option A, "what
      the seat's own units see as it happens, marked as not yet reported" (decided; the owner can veto);
    - nothing else moves: what a machine knows, the seat's picture, the briefing, the recap, knowledge
      reads, a playbook's conditions, the Steward's, the advisor's and the external seat's answers, the
      next Lull, the chains and the save.
  - **On the wire**, additive (decided; each number is free on `main`):
    `GetViewResponse` fields 6 and 7 (the switch available, the switch on); `ViewEntity` field 38 (marked
    unreported) and 39 (the age of the last report, set only on an own thing drawn at it); and one
    method, number 94, with `SCOPE_ADMIN`, and its request and answer messages. The names are the
    lane's.
  - `src/scopes.rs`' list of what `admin` gates gains the one method, and
    `admin_gates_match_control_and_nothing_else` says why it belongs there.
  - `sense4` draws the ages, the marks, the toggle and the banner.
- **Implements:** items 337 (2), and (7) as answered by item 359 (1); 351 (1) and (4); 359 (1); 360 (4);
  `sensing.md` 7.
- **Needs:** `sense2-told`, `sense1b2-word` and `sense2-wire` merged.
- **Acceptance** (in `crates/gateway/tests/push_view.rs`, a new target, unless another file is named):
  - `a_push_draws_an_own_unit_out_of_touch_at_its_last_report` (its place, age and kind, and no hit
    points);
  - `a_push_draws_a_cut_off_stake_with_its_age`;
  - `a_push_draws_the_commander_live_wherever_it_stands`;
  - `a_unit_that_dies_out_of_touch_stays_drawn_until_its_death_is_told`;
  - `the_seats_own_field_unit_and_cut_off_stake_are_drawn`, rewritten in `tests/told.rs` to this rule;
  - `the_switch_is_unavailable_without_the_host_flag`;
  - `get_view_says_whether_the_switch_is_on`;
  - `the_live_switch_marks_what_was_not_reported`;
  - `the_live_switch_reaches_no_other_reader`: with the switch on, the external seat's, the Steward's
    and the advisor's answers, the views sent under the admin token, a spectator token and every other
    seat's token, the briefing, `save.json` and the replay inputs (`match.json`, the sealed playbooks
    and the chains) are byte-identical to a run with it off;
  - `a_flip_is_audited`;
  - `crates/gamectl/tests/cli.rs` holds the flag's parse, and that `host` without it makes no switch;
  - the confinement tests stay green: the new handler steps and seals nothing, and sits where they
    allow (`surface/control.rs` holds the admin handlers today; AGENTS.md section 3 rule 2).
- **Contract PR:** yes: `proto/**` and the method-scope golden. No save, config line or `match.json`
  change.
- **`cargo xtask package`:** yes, run by the main session before the merge: the view goldens' Godot
  copies may move.
- **PLACEHOLDERs:** none. **Asks:** none.

### `sense3-scouts` — `crates/operator` and `library/doctrines/`: every shipped doctrine sends scouts out

- **Branch:** `feat/operator-sense3-scouts`. Run 3, merge step 4. The first of `sense3`'s two pull
  requests (decided; the owner can veto).
- **Reviews:** two. The riskiest paths are the re-blessed result goldens and scenario chains (AGENTS.md
  section 6, the sim's data). Lenses: the operator under AGENTS.md section 3 rule 3, and the goldens;
  true to the rulings and to the relax (item 227, point 35).
- **The determinism chain moves:** no.
- **Owns:**
  - `crates/operator`, whole: no other lane is in it in run 3. It does not edit `price.rs`.
  - `library/doctrines/*.jsonc` and `scenarios/doctrines/*.jsonc`.
  - Named places (AGENTS.md section 6; items 145 (7) and 233):
    - the operator-output pins: `crates/gamectl/tests/{operator,operator_host,wizard,arena,nightly,pricing}.rs`
      (the last three beyond section 6's list), `crates/gateway/tests/advice.rs` and
      `crates/client-gdext/tests/wizard.rs`;
    - the tests that read the shipped doctrines, if a card moves them: `crates/gateway/tests/{steward,doctrine_list}.rs`,
      `crates/plan-core/tests/doctrine_library.rs` and `crates/gamectl/tests/docs.rs`;
    - the `instantiate_suggested` golden and `godot/fixtures/instantiate_suggested.json`;
    - `tests/golden/scenarios/{nightly-result,arena-result}/`;
    - the listings that show Easy's cards (item 344 (7)), regenerated and never edited by hand: the
      `get_vocabulary` golden (`tests/golden/gateway/get_vocabulary`) and `godot/fixtures/vocabulary.json`,
      and `gamectl docs`' doctrines (`tests/golden/docs/doctrines`).
- **Builds:**
  - **Every shipped doctrine holds a card that sends scouts out early** (`sensing.md` 7: "They need this
    to play at all; it is not tuning").
    - It is a lone `{"label": "send scouts", "when": {"always": {}}, "play": {"survey_post": {}}}`, after
      "the Spire" and before the pool. It keeps `survey_post`'s own conditions (`sightings_stale`, and no
      Survey post beside the core).
    - Each doctrine that pools "look again" moves that card out, and `bastion` gains one. The card's
     form and place are the main session's (decided; the owner can veto).
    - `Steward::easy()` follows `easy.jsonc`, and `scenarios/doctrines/` follows Easy's own.
    - Bringing scouts home is the sim's (`sense1b`).
  - **The core threat is kept as built** (decided, under the relax: item 227, point 35, and the owner's
    word of 2026-11-25): `core_threat` still counts every enemy the seat is shown inside the core's
    sphere (`crates/operator/src/candidates.rs`). Item 355 (1)'s split by kind is for raid targets, not
    for the threat, and nothing yet shows that Easy cannot play without one (see Asks).
  - **Easy's raid is kept as built** (items 355 (1) and 356 (4)). `candidates.rs`' module doc is
    rewritten to match.
- **Not built:** the Spire as a play, which waits for `sense1d`.
- **Implements:** items 351 (3) and (4), 355 (1), 356 (4); `sensing.md` 3.2 and 7.
- **Needs:** `sense2-told` merged (the told rule, to measure under) and `sense1b2-word` merged (the pins).
- **Acceptance:**
  - `easy_posts_a_scout_before_the_pool_on_an_empty_picture` and
    `every_shipped_doctrine_holds_a_lone_survey_post` (`crates/operator/tests/scripted.rs`);
  - Easy is held equal to `easy.jsonc`, and each arena arm to its doctrine (`crates/gamectl/tests/arena.rs`);
  - `easy_passes_the_verifier_on_every_snapshot_of_the_corpus` (`crates/gamectl/tests/operator.rs`)
    stays green;
  - a hosted test (`crates/gamectl/tests/operator_host.rs`) pins the round, as found, in which Easy's
    seat is first told of an enemy Stake on the nightly fixture's seed.
- **Re-measured and acknowledged:**
  - the nightly is forced on the lane's head;
  - each shipped-doctrine arena run is played over `scenarios/arena/hundred.seeds.txt`;
  - the pull request states each arm's wins and band, Easy's launches per round, its scouts out at each
    Lull, and the round it was first told of an enemy Stake;
  - this is development evidence. An open band is recorded and acknowledged, not chased (item 227, point
    35; AGENTS.md section 10 item 5).
- **Moves:** the `against-easy*` chains, the nightly and arena results, Easy's and the advisor's draft
  goldens, `instantiate_suggested`, the listings, and any save golden holding Easy's doctrine text.
- **Contract PR:** no `proto/**` change. If a doctrine word is missing, the lane opens a pull request and
  stops (AGENTS.md section 5).
- **`cargo xtask package`:** yes, run by the main session before the merge (AGENTS.md section 9):
  `library/` ships.
- **PLACEHOLDERs:** none.
- **Asks:**
  - Should Easy raid a remembered Stake by its handle (warned `W0720`, struck off on finding it gone,
    item 356 (2a)) instead of its last-seen place? Recommended: keep as built under the relax, and bring
    the question with the results.
  - If the measures show Easy cannot play under the told rule without counting its core threat
    differently, the figures go here, and nothing is changed in this lane.

### `sense3-picture` — `crates/operator`: Easy reads a report's word and both its times

- **Branch:** `feat/operator-sense3-picture`. Run 4, merge step 6.
- **Reviews:** two. The riskiest paths are the re-blessed result goldens and scenario chains (AGENTS.md
  section 6). Lenses: the operator under AGENTS.md section 3 rule 3, its reads of the gateway's answers
  (a wrong shape refused, never defaulted) and the goldens; true to the rulings and to the relax.
- **The determinism chain moves:** no.
- **Owns:**
  - `crates/operator`, whole: no other lane is in it in run 4. It does not edit `price.rs`.
  - The same named places as `sense3-scouts`.
  - It adds no field to `pharmakos_operator::Played`, which `crates/gamectl/src/host.rs`'s tests build
    and `sense2-push` holds in run 4 (decided). If one is needed, the lane opens its pull request and
    stops, and the main session sequences that part after `sense2-push`.
- **Builds:**
  - `situation.rs`' `Beacon`, `Enemy` and `KnownGun` read `told_age_ms` and `unconfirmed` (absent means
    as seen; a wrong shape is `MALFORMED`), and the briefing's `units_out`.
  - Windows key on the seen age (`sensing.md` 4).
  - An unconfirmed look is no bar to a play: the main session's reading of `sensing.md` 3.3, which says
    so of a mandate (decided; the owner can veto).
  - The memo names how many scouts are out and since when, never what they saw (`sensing.md` 3.2).
- **Implements:** items 337 (2), 351 (3) and (4), 356 (4); `sensing.md` 3.2, 3.3, 4 and 7.
- **Needs:** `sense2-wire` and `sense3-scouts` merged.
- **Acceptance:**
  - whole, absent and refused reads in `situation.rs`' unit tests;
  - a new golden of Easy's memo (`Played.why`) with scouts out, written by
    `crates/gamectl/tests/operator_host.rs`.
- **Re-measured and acknowledged:** as `sense3-scouts`, on this lane's head.
- **Moves:** as `sense3-scouts`, where Easy's play moves.
- **Contract PR:** none.
- **`cargo xtask package`:** yes, run by the main session before the merge: the Godot copies of the
  `instantiate_suggested` and vocabulary goldens may move.
- **PLACEHOLDERs:** none. **Asks:** none.

### `sense1b2-marks` — `crates/sim`, `proto/gp/v1/playbook.proto` and `rules/**`: marks as places, structures marked, kin on the network

- **Branch:** `feat/sim-sense1b2-marks`. Run 5, merge step 7. The second of `sense1b2`'s two pull
  requests.
- **Reviews:** two. The riskiest paths are `proto/**`, `rules/**`, `crates/sim/**` and determinism code.
  Lenses: the sim and determinism; the contracts and the rulings.
- **The determinism chain moves:** yes, for the mark columns and the friend tests; the pull request names
  the first tick it diverges at and the rule that moved it, or says it did not move.
- **Owns:**
  - `crates/sim`, whole; the sim tests; the scenario chains it moves; `tests/golden/determinism`.
  - `proto/gp/v1/playbook.proto`, `rules.proto` (comments only), the generated `gp.v1` file,
    `rules/rules.v1.json` and `rules/README.md`.
- **Named places.** No other lane runs in run 5. Each covers just the match arm or the words that the
  new `Reading`, `Licence`, refusal and event bit force:
  - `crates/verifier/src/{catalogue,strings,structure,enums,arc,lib}.rs` (`lib.rs` for
    `VERIFIER_VERSION` alone), `tests/plan_error_table/mod.rs`, `tests/plan_errors.rs`, and
    `tests/verifier.rs`'s `Carries` table (E0532's row, beside E0531's);
  - `crates/gateway/src/{strings,targeting,probation}.rs`, `src/surface/plan_words.rs`,
    `src/surface/watch.rs`'s mark lookup, and the gateway's hand-built snapshots if the mark columns
    reach them;
  - `crates/plan-core/src/{strings,vocabulary,render,shape,doctrine}.rs`, and
    `crates/proto/src/doctrine.rs`;
  - `crates/operator/src/price.rs` (its forced arm), `crates/gamectl/src/tally/study.rs`,
    `crates/bench/src/{quick,kinds}.rs`;
  - the operator-output pins, if Easy's play moves;
  - any other file the compiler names, said in the pull request.
- **Builds** (`sensing.md` 4.1):
  - **A mark names a place.** `MarkRow.unit` becomes `contact`, an `AssetId` raw, and the row gains `at`,
    `top` and the marking machine.
    - `post` and `mark_pass` move `at` with the contact while the marker's eyes see it
      (`World::sensor_sees`). Once they do not, the mark stays where the contact was last seen.
    - `lapse` no longer reads the contact's true life. A mark lapses `mark_ms` after it was last marked,
      or at once when its marker sees a marked structure's place empty (item 351 (6), applied to marks;
      decided).
    - `sees_marked` (`crates/sim/src/world/combat.rs`) drops the mortar's group gate, `holder_sees` on
      its Stake's group (item 354 (2)). A mortar takes a mark whose place lies in its reach and fires on
      that place. That it may fire on a marked contact it cannot see is ruled (item 337 (3)); that it
      aims at the mark's place is `sensing.md` 4.1's design (decided). Every other gun takes a mark only
      where its own eyes see the contact. `MARKS_PER_SEAT` is unchanged.
  - **`structure_in_sight`** (`Reading` 9).
    - It is true while a standing enemy structure or Stake is inside the machine's own eyes, all round,
      nearest first, ties to the lowest id. It needs Commissioned.
    - Its only action is `mark`. Firing on it is refused by `rote::Card::acts_on_a_structure`:
      `PlanError::ActsOnAStructure`, `E0532` at the Structure stage, with `RoteRefusal` and
      `LayoutMachine` arms as item 342 (3) did for `E0531`. Its Fix makes the card a mark card.
    - A structure's mark is the mortar's alone (decided; see Asks).
  - **A structure in the event's value** (decided). `MarkPosted`'s value is a `ChallengeRead`, which
    holds a unit's kind in bits 8-15, so a structure or a Stake cannot be told in it as it stands. A
    structure contact sets bit 1, with its `StructureKind::id` in bits 8-15; a Stake contact sets bit 2,
    with bits 8-15 zero. Every older value holds both bits zero and still reads as a unit's: the event
    vocabulary's additive rule (AGENTS.md section 5; items 135 and 248).
  - **Kin on the network** (`study.md` 3.1 and 3.9).
    - `Licence::KIN_NETWORK = 7` becomes `KIN_STEPS`' second step. `study.kin_thresholds` becomes
      `[7200, 14400]`, in rules revision 22.
    - The friend tests change. `shot_allowed`, `own_in_blast` and, decided, `rank`'s `FurthestFromOwn`
      spare the friends the gun's own eyes see and the seat's buildings, by their true places, in place
      of every friend (`sensing.md` 4.1; item 354 (5)). With `KIN_NETWORK` they also spare a tagged unit
      that a sensor of a Stake on the gun's network sees now (`holdfast.md` 8: on the roll, Vouched in
      force, whole cable).
    - The friend test is asked only inside the shot and stored nowhere (item 342 (1)).
    - The Keybearer is still spared by its true place (items 300 and 301).
  - **A cut-off Stake's loss waits to be told** (item 362 (8)). A Stake that falls while its group does
    not speak for the seat keeps its last report until the next Push opens, as a lost unit does, and the
    view draws it there until its loss is told (`a_stake_that_falls_cut_off_keeps_its_last_report`).
  - `SNAPSHOT_VERSION` 29 to 30, for the mark columns and the fallen Stakes' last reports.
- **Implements:** items 337 (3), 342 (1) and (4), 351 (6), 353 (6), 354 (2) and (5); `sensing.md` 4.1;
  `study.md` 3.1 and 3.9; `holdfast.md` 8.
- **Needs:** `sense1b2-word` (its part one), `sense2-wire` (the gateway's `strings.rs`), `sense2-push`
  (`watch.rs`) and `sense3-picture` (the pins) merged.
- **Acceptance** (in `crates/sim/tests/marks.rs`, a new target, unless another file is named):
  - `a_mortar_shells_a_marks_place_after_its_contact_steps_out_of_sight` replaces item 354's
    `a_mortar_shells_a_mark_past_its_own_sight_while_its_seat_sees_it` in `crates/sim/tests/sight.rs`;
  - `a_mark_follows_its_contact_while_its_marker_sees_it`,
    `a_commissioned_sentry_marks_a_structure_and_a_mortar_shells_it`,
    `a_marked_structure_seen_gone_lapses_at_once`,
    `a_structure_marks_value_says_a_structure_and_an_older_value_reads_as_a_unit`;
  - in `crates/sim/tests/combat.rs`: `clear_blast_spares_a_tagged_friend_a_network_stake_sees`,
    `without_kin_on_the_network_a_mortar_on_a_mark_may_hit_its_own_raider`,
    `the_kin_lines_second_step_grants_kin_on_the_network`, and a loader must-trip on the kin line's step
    count;
  - in `crates/verifier/tests/plan_errors.rs`: `a_card_that_fires_on_a_structure_in_sight_is_refused`
    (at the seal, in a layout and in a save);
  - `cargo xtask g3-budget` and `p1-budget` stay green, and the pull request states the friend test's
    cost against the room `sensing.md` 8 counts.
- **Re-blessed, with each move named and explained:** the determinism chain and every scenario chain that
  moves, with the note that a re-blessed sealed replay is no longer the original match's (`sensing.md`
  8); every golden that holds the rules hash; the verifier's `0.1.0-s4.18`, which moves every report
  golden and the catalogue (the item 342 (5) precedent); the vocabulary golden and
  `godot/fixtures/vocabulary.json`; `gamectl docs`; the nightly and arena result goldens.
- **Contract PR:** yes: `proto/**`, `rules/**`, the snapshot, the state hash and the event vocabulary;
  the text of `holdfast.md` 18, `sensing.md` 4.1 and 8, and `study.md` 3.1.
- **`cargo xtask package`:** yes, run by the main session before the merge: `rules/rules.v1.json` and
  `godot/fixtures/vocabulary.json` change.
- **PLACEHOLDERs:** the kin line's 14 400 (the owner, at S4's stage demo). No other.
- **Asks:** may a direct-fire gun fire on an enemy structure it sees? It is built as "no", which keeps
  today's behaviour.

### `sense2a` — `crates/verifier`: the Ledger reads the seat's picture as the machines will

- **Branch:** `feat/verifier-sense2a`. Run 6, merge step 8, the last.
- **Reviews:** two. The riskiest paths are the re-bless under `tests/golden/**` and the scope builder,
  which decides what a seat is shown. Lenses: rule 2 and secrecy; true to the rulings.
- **The determinism chain moves:** no.
- **Owns:**
  - `crates/verifier`, whole: no other lane is in it in run 6. Among its files: `src/sensing.rs` (new,
    with its `mod sensing;` line in `src/lib.rs`), `src/{semantics,scope,limits,network,catalogue,strings,arc,lib}.rs`,
    `tests/sensing.rs` (new), `tests/verifier.rs`' `Carries` rows, and the new cases under
    `tests/cases/`.
  - Named places in the gateway, which no lane owns in run 6: `Surface::verifier_scope` in
    `crates/gateway/src/surface.rs`, `verifier_sightings` in `src/surface/knowledge.rs`, one test in
    `crates/gateway/tests/told.rs`, and the gateway's verify and save goldens.
  - Re-blesses: `tests/golden/verifier/**`, `tests/golden/docs/reference` (it lists every
    diagnostic code), the wizard report goldens, and `crates/bench/src/quick.rs` if
    a case list moves.
- **Builds:**
  - **Ages** (`sensing.md` 4 and 7).
    - A look's age runs from its seeing. `Scope::set_told_age(what, told_age_ms)` is a setter of its own,
      so every `Sighting` literal stays valid.
    - A told age greater than the seen age is refused with `ScopeError::ToldBeforeSeen` (decided).
    - `E0418`, `W0708`, `W0709` and `W0720` keep their verdicts. Their `{what}` gives both times where they
      differ, through `strings::sighted_ago`.
    - The gateway fills the told age from the told tick on `Remembered` (`sense2-told`).
  - **`W0721`: a Stake that will not hear of its target** (`sensing.md` 4, "It adds a warning for a Stake
    that will not hear of its target"; 3.1).
    - It fires on an Attack target that is `nearest`/`ENEMY_KNOWN`, or `enemy_commander` with no seat
      named, when the Stake's `PicturesFile.group_of` row is not `HOLDER_SEAT`.
    - It does not fire when `network.rs`'s join (whole cable, or cable laid by a Build target this file
      writes) puts the Stake in the seat's group. A Stake this file places counts as a group of one.
    - A named handle is silent, since an order brings what it names (3.2; `sense1b2-word`).
    - On such a target, `W0721` replaces `W0709` and `W0720` (decided).
    - No Fix: choosing a beacon would be ranking (AGENTS.md section 3 rule 2). Its words never say what a
      forward group knows.
  - **`W0722`: a mortar's friends** (`sensing.md` 4.1, "the Ledger says so").
    - It fires for each of the seat's mortars, standing or raised in this file, whose rote holds a fire
      card on `MarkedInRange`, while the seat lacks `KIN_NETWORK`, and whose reach plus blast holds an
      Attack target place or staging point that this file or the snapshot's Attack rows write.
    - It reuses `arc.rs`' `Gun` and `Shape`, and `Limits::mortar_blast_voxels` (`limits.rs`). The words
      say "may".
  - **`W0723`: a blinded gun** (`sensing.md` 2, "a wall or a gun ordered this round"; item 352 (2)).
    - It fires where a wall's top stands at or above a gun's eye (its `eye_height_voxels` above its
      ground) within the gun's sight radius: "at or above" because a line is hidden only where a column
      stands above it, and an eye level with a wall's top is blinded toward anything lower (item 352 (2);
      the trigger decided).
    - The pairs are a wall box this file writes against any of the seat's guns (`structure_pos`, and each
      Stake's core gun at its beacon `at`), and a gun this file raises against the snapshot's
      `target_wall_top`.
    - `Limits` (`limits.rs`) reads each kind's eye height and sight radius.
    - Fix, `MAYBE_INCORRECT`: lower `wall_box.max.z` to the eye minus one, offered only where `E0512` stays
      clear (decided).
    - A raised gun whose ground the file does not state waits for `sense1c`, and the pull request says so.
  - `VERIFIER_VERSION` becomes `0.1.0-s4.19`, after `sense1b2-marks`' `s4.18`. The report hash's domain
    moves on one, for the new hashed fact (item 343 (7)'s precedent). `tests/confinement.rs` is unchanged.
- **Implements:** items 337 (3), 351 (1) and (4), 352 (2), 356 (1); `sensing.md` 2, 3.1, 3.2, 4, 4.1
  and 7.
- **Needs:** `sense2-told` (told ticks, and a scope that holds no untold look), `sense1b2-word` (an order
  brings what it names), `sense2-wire` (`knowledge.rs`), `sense2-push` (`surface.rs`) and
  `sense1b2-marks` (`KIN_NETWORK`, and the shared verifier files) merged.
- **Acceptance:**
  - cases with goldens under `tests/golden/verifier/<case>/`: `w0721_a_forward_stake_raids_the_nearest_it_knows`,
    `w0722_a_mortar_on_marks_over_its_own_raid`, `w0723_a_wall_above_a_guns_eye`;
  - in `tests/sensing.rs`, a must-trip and a must-not-trip test for each code:
    - `W0721` is silent when the Stake is cabled whole or by a cable target, and for a named handle;
    - `W0722` is silent once `KIN_NETWORK` is held, and for a rote with no mark-fire card;
    - `W0723` is silent for a two-voxel parapet on the gun's own ground;
  - `a_look_seen_long_ago_and_told_now_is_warned_by_its_seen_age` (`tests/sensing.rs`), and
    `the_scopes_told_ages_equal_the_seats_picture` (`crates/gateway/tests/told.rs`);
  - each code gets a catalogue row and an `expected.catalogue.json` line, a `strings.rs` message and
    beginner text, and a `Carries::Engine` row in `tests/verifier.rs`;
  - the cross-OS guard agrees on every report.
- **Contract PR:** nothing under AGENTS.md section 5. The pull request names every golden moved by the
  version and the domain, and each new code.
- **`cargo xtask package`:** not required: no file under `library/`, `rules/`, `packaging/`, `LICENSES/`,
  `REUSE.toml` or `godot/` changes (no Godot fixture holds a report hash).
- **PLACEHOLDERs:** none; every value is read from existing rows. **Asks:** none.
