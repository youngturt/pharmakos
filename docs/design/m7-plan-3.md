<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M7's last wave: carried news, a seat's own ground, the Sensor Spire and the drawing of it

This is the plan for what is left of S4's seventh milestone, M7 (`s4-plan.md` section 8.9; the
design is `sensing.md`). It follows `m7-plan.md`, starts from `main` once `sense2a` (#425, item 369)
has merged, and is built as that plan was, through `.claude/workflows/wave-lanes.js`. It is eighteen
pull requests in ten runs of one to four agents (AGENTS.md section 6 allows four). The decisions
log calls runs 5 and 6 of `m7-plan.md` "M7's third wave" (items 368 and 369); this plan is the wave
after them, so its lanes are cited by name and not by wave number.

Rules are cited to the decisions log or a design note. The main session's own calls are marked
**decided; the owner can veto**, and every split, order and version in section 2 is one. Figures are
measured only where a source is named; an estimate is called one. Two AI reviews of the plan's first
draft, one against the code and one against the rulings, are applied in it; they are not independent
review.

## 1. Goal

When this wave has merged:

- any machine that sees an old contact's place empty strikes it off (`sense1b3-gone`);
- a hand seen, a cut and a loss travel home on foot or by cable, and a seat's private lines about a
  machine out of touch arrive with that machine's report (`sense1b3-news`);
- each seat has a ground of its own, is quoted times over it, walks by it, pays the fog price for what
  it has never seen, meets what it did not expect, and raids by it (`sense1c-ground`, `sense1c-graph`,
  `sense1c-walk`, `sense1c-raid`);
- "nearest", vents, seams, reach and travel times answer from what the seat knows (`sense1c-reads`),
  and so do the Ledger's readings of a raised gun (`sense2b`);
- losing a Stake to a raid nobody told you of earns the Sensor Spire, whose pulse shows what stands
  round it (`sense1d-contract`, `sense1d-pulse`), and a doctrine can hold it as a play
  (`sense3-spire`);
- and the player sees all of it: remembered contacts with their ages, unconfirmed ones, marked
  buildings, the seat's own things out of touch, dimmed ground, news arriving, the test switch and
  the Spire's pulse (`sense2-seen`, `sense2-ground` and the five `sense4` lanes).

**`sense5` (gunfire heard) slips to M8.** Item 351 (5) lets it. Three reasons: it is a sim lane, so it
could only follow `sense1d-pulse` here; it needs its own event, wire field and coarse-place rule, and
`radio-brief.md` says a broadcast heard by a listener is coarsened "as heard gunfire's will be", so
one rule should be designed once for both; and nothing in this wave reads it. M8's plan takes it as
its first sim lane (decided; the owner can veto).

## 2. What is settled, the runs, and the order of merging

### 2.1 What is settled

- **What a seat knows** and who speaks for it: items 337 (1) and (2), 351 (1) to (4).
- **Seen gone** (item 351 (6)): any machine; a Stake or a building at once, a unit after a minute.
- **News** (`sensing.md` sections 6 and 7): a hand seen, a cut, a thing lost. The kinds are closed.
  What was never told is not in the recap, and the recap does not say something is missing.
- **Private lines about the seat's own machines out of touch** are told with the machine's report
  (item 361 (5)), a fallen Stake's among them (item 368 (7)). `$` and `kW` stay live (items 111, 128
  and 351). In a Lull a seat knows its own state; enemies and ground stay as reported (item 351 (4)).
- **Ground** (item 337 (5); `sensing.md` section 5): terrain is known, ground never seen is dimmed,
  craters and walls show as last seen, and a unit walks by what its seat knows.
- **Rule A** (item 226 (5)): "nearest" is the soonest walk, wherever a unit will go to the place. What
  a gun, a sphere or a radius touches is a straight line.
- **The Sensor Spire**: its licence and its pulse in spec section 8 and `sensing.md` section 6; the
  pulse asks the radius alone (item 337 (4)); no count limits it (spec section 8).
- **The Push view and its test switch** (items 359 (1) and 366 (4)); **the commander is live** (item
  360 (4)).
- **No tuning** (item 227, point 35, and the owner's word of 2026-11-25): an alarm band that opens is
  recorded and acknowledged, not chased.

### 2.2 The runs

Lanes in one run share no source file. The sim's lanes follow one another, because each adds state to
the same `world.rs` and `snapshot.rs` and must explain its own chains. What can run beside them is a
gateway or Ledger lane in other files, or a client lane.

| Run | Lanes, run together | Starts once these have merged |
|---|---|---|
| 1 | `sense1b3-gone` (sim), `sense2-seen` (wire and gateway) | #425 and this plan |
| 2 | `sense1b3-news` (sim, wire and gateway), `sense4-own` (client) | run 1 |
| 3 | `sense1c-ground` (sim), `sense4-seen` (client) | run 2 |
| 4 | `sense1c-graph` (sim, with the gateway's route files), `sense2-ground` (wire and the gateway's view files), `sense2b` (verifier, with the gateway's `src/surface.rs`), `sense4-news` (client) | run 3 |
| 5 | `sense1c-walk` (sim), `sense4-ground` (client) | run 4 |
| 6 | `sense1c-raid` (sim) | run 5 |
| 7 | `sense1c-reads` (sim, gateway) | run 6 |
| 8 | `sense1d-contract` (proto, rules and every reader) | run 7 |
| 9 | `sense1d-pulse` (sim, gateway) | run 8 |
| 10 | `sense3-spire` (proto and operator), `sense4-spire` (client) | run 9 |

Why this shape:

- **No client lane runs in run 1.** Adding a field to `ViewEntity`, `KnownGun` or `KnownStake` breaks
  the struct literals in `crates/client-gdext` that name every field (`src/view.rs` and
  `src/targeting.rs`'s tests, `tests/entity_list_cost.rs`), which is why item 366 (8) had to reach
  outside its lane. `sense2-seen` ends that by closing each with `..Default::default()`, and from then
  a wire lane can run beside a client lane.
- **`sense1c` is five lanes, each a state `main` can stay in, with no interim to take out again.**
  First the ground is kept and read by nobody (`sense1c-ground`). Then a graph is built over it and
  prices what the seat is quoted, while units still walk the true ground (`sense1c-graph`): this is
  `sensing.md` section 5's written fallback, built first. Then units walk by it and learn what they
  meet, in one pull request, because neither is right without the other: a seat's graph with nobody
  learning would end every raid that blows a wall nobody else saw, since a gap refuses no step
  (`sense1c-walk`). Then the raid's own rules (`sense1c-raid`), and the reads (`sense1c-reads`).
- **What a unit learns goes to its own list from the first**, never to the seat's ground, so
  `sense2-ground` can draw the seat's ground beside these lanes and never show what is unreported.
- **`sense2b` runs in run 4**, the one sim run that adds no column to the snapshot, because its
  `verifier_scope` is in the same file as the hand-built snapshots every other sim lane edits.
- **`sense1d` is two lanes.** The contract teaches every reader the kind and the licence, with nothing
  earned; the pulse adds what they do.
- **`sense4` is five lanes**, one a run, because `editor.gd`, `vista.gd`, `strings.gd`, `view.rs`,
  `client_check.gd`, `client-pieces.md` and `SHOTS` are shared by all of them.

### 2.3 The order of merging

| Step | Pull request | Run | Waits for steps |
|---|---|---|---|
| 1 | `sense1b3-gone` | 1 | none |
| 2 | `sense2-seen` | 1 | none |
| 3 | `sense1b3-news` | 2 | 1, 2 |
| 4 | `sense4-own` | 2 | 2 |
| 5 | `sense1c-ground` | 3 | 3 |
| 6 | `sense4-seen` | 3 | 2, 4 |
| 7 | `sense1c-graph` | 4 | 5 |
| 8 | `sense2-ground` | 4 | 2, 3, 5 |
| 9 | `sense2b` | 4 | 5 |
| 10 | `sense4-news` | 4 | 3, 6 |
| 11 | `sense1c-walk` | 5 | 7 |
| 12 | `sense4-ground` | 5 | 8, 10 |
| 13 | `sense1c-raid` | 6 | 11 |
| 14 | `sense1c-reads` | 7 | 9, 13 |
| 15 | `sense1d-contract` | 8 | 14 |
| 16 | `sense1d-pulse` | 9 | 1, 5, 15 |
| 17 | `sense3-spire` | 10 | 15, 16 |
| 18 | `sense4-spire` | 10 | 12, 16 |

Inside a run any pull request may land first; a later one takes `main` by a signed merge, re-blesses
the goldens both moved and runs the full check again.

### 2.4 Shared files and numbers

| File or area | Lanes, in edit order |
|---|---|
| `crates/sim`, whole | `sense1b3-gone`, `sense1b3-news`, `sense1c-ground`, `sense1c-graph`, `sense1c-walk`, `sense1c-raid`, `sense1c-reads`, `sense1d-contract`, `sense1d-pulse` |
| `proto/gp/api/v1/gateway.proto` and its generated files | `sense2-seen`, `sense1b3-news`, `sense2-ground`, `sense1d-pulse` (if the Spire's look needs a value) |
| `proto/gp/v1/rules.proto`, `playbook.proto` | `sense1b3-gone` and `sense1c-ground` (comments), `sense1d-contract` |
| `proto/gp/v1/doctrine.proto` | `sense3-spire` only |
| `rules/README.md` | `sense1b3-gone` (one row's words), `sense1d-contract` |
| `rules/rules.v1.json` | `sense1d-contract` only |
| gateway `src/surface.rs` | `sense1b3-news` (`absorb_events`, and the hand-built snapshots in its tests), `sense1c-ground` (the snapshots), `sense2b` (`verifier_scope`), `sense1c-walk` and `sense1c-raid` (the snapshots), `sense1c-reads`, `sense1d-contract`, `sense1d-pulse` |
| gateway `src/surface/watch.rs`, `src/viewfeed.rs` | `sense2-seen`, `sense2-ground`, `sense1d-pulse` |
| gateway `src/surface/{knowledge,seen}.rs`, `src/strings.rs` | `sense2-seen`, `sense1b3-news`, `sense1c-graph` (`knowledge.rs`), `sense1c-reads`, `sense1d-contract`, `sense1d-pulse` |
| gateway `src/{host,routes,targeting}.rs`, `src/surface/planning.rs`, `tests/{targeting,push_view,planning_scratch}.rs` | `sense2-seen` (`push_view.rs`), `sense1b3-news` (one literal in `targeting.rs`'s tests), `sense1c-graph`, `sense1c-walk`, `sense1c-reads` |
| gateway `src/{own,feed,save,caption}.rs`, `src/surface/last_push.rs` | `sense1b3-news`, then `sense1d-pulse` (`feed.rs` and `caption.rs`) |
| `crates/bench` | `sense1c-ground`, `sense1c-graph`, `sense1c-walk` |
| `crates/verifier` | `sense2b`, `sense1c-reads` (`lint.rs` and `strings.rs`), `sense1d-contract` |
| `crates/operator` | `sense1d-contract` (`src/{situation,tuning}.rs`), `sense3-spire` |
| the operator-output pins (`crates/gamectl/tests/{operator,operator_host,wizard,arena,nightly,pricing}.rs`, `crates/gateway/tests/advice.rs`, `crates/client-gdext/tests/wizard.rs`, and their goldens) | the sim's lane of each run, then `sense3-spire`; one golden, `tests/golden/operator/wizard/raid_an_enemy_beacon/expected.playbook.jsonc`, holds the template's comments and is `sense2b`'s in run 4 |
| `crates/client-gdext`, `godot/scripts/`, `docs/agents/client-pieces.md`, `SHOTS` in `xtask/src/main.rs` | `sense4-own`, `sense4-seen`, `sense4-news`, `sense4-ground`, `sense4-spire` |
| goldens: scenario and determinism chains, view and save goldens with their Godot copies, `get_schema`, `gamectl docs` | every lane that moves one |
| `sensing.md` and the other notes | each lane edits the sections its work makes false |
| `decisions-log.md`, `CHANGELOG.md`, `AGENTS.md` | the main session only |

Counters, each held by one lane. On `main` after #425: snapshot 30, next hash tag 34, save format 16,
rules revision 22, verifier `0.1.0-s4.19`. Every block, and every column added to a table late, takes
a hash tag of its own, so a lane takes as many as it adds blocks, from the next free one.

| Lane | Snapshot | Hash tags | Save | Rules | Verifier |
|---|---|---|---|---|---|
| `sense1b3-news` | 31 | from 34, one a block | 17 | | |
| `sense1c-ground` | 32 | the next free | | | |
| `sense2b` | | | | | `0.1.0-s4.20` |
| `sense1c-walk` | 33 | the next free | | | |
| `sense1c-raid` | the next, only if it adds a column | the next free, only if so | | | |
| `sense1c-reads` | the next | the next free | | | `0.1.0-s4.21` |
| `sense1d-contract` | | | | 23 | `0.1.0-s4.22` |
| `sense1d-pulse` | the next | the next free | | | |

A sim lane that moves `SNAPSHOT_VERSION` ends every save made before it, as item 368 (5)'s did, and
says so. The save's reader still parses the formats it lists (AGENTS.md section 5), but a save whose
snapshot is of an older version is refused; no save made on `main` today resumes after step 3.

### 2.5 Asked of the owner

**Answered** (decisions-log item 383 (12) to (14)): 1 as built, that is, without the wind
bed; 2, 3, 4 and 6 as recommended. Question 4's change goes to `sense1c-reads`. Question 5 is not answered and stays built as recommended.

None blocks a run. Building each recommendation before its answer is **decided; the owner can veto**.
The last column says which other answer would be more than a change of drawing, and who would build it;
if that lane has merged by then, the work is a pull request of its own before run 10.

| # | Question | Recommended, and the other ways | Built meanwhile | What another answer costs |
|---|---|---|---|---|
| 1 | The fog brief's questions 1 to 8 (`fog-brief.md`), still unanswered. | The brief's own recommendations: ash veil; ash settles on old news; "Last seen"; unconfirmed drawn hollow and steady; ash on your own too; ink-in from the Stake; report, then place; two voices and a thud, with a quiet wind bed. The other ways are the brief's. | Each recommendation but the wind bed, the one piece that adds a kind of sound the bank does not hold: that waits for the answer. | Most change drawing tables, strings or recipes only. Four need more. Part 1's third way ("three states"): a "watched now" field (`sense2-ground`) and a second texture (`sense4-ground`). Part 2's fourth ("unit trails"): a heading on every look, hashed (`sense1c-ground`), a field (`sense2-ground`) and the smear (`sense4-ground`). Part 5's second ("where it was sent"): the ordered place on the wire (`sense2-ground`) and the line (`sense4-ground`). Part 6's second ("lines from the Stake"): which things each report told, on the wire (`sense1b3-news`), and the lines (`sense4-news`). |
| 2 | Does the Sensor Spire pulse by itself on a timer, and may an enemy that has the Spire in sight see it pulse? | **By itself, and yes.** Spec section 8 says "a timed reveal pulse with a cooldown", "a vertical light pulse", and "can be destroyed or baited", which reads so but does not say it. Other ways: a pulse the commander sets off by hand (a longer visit, and nothing to bait); or one only its owner sees. | The recommendation. | Seen by its owner alone: one line of the event's audience (`sense1d-pulse`). By hand: a playbook row, its interface time and a Ledger rule (`sense1d-contract`), the press itself (`sense1d-pulse`), and an editor row (`sense4-spire`). |
| 3 | Do Easy and the shipped doctrines raise a Sensor Spire? | **Not yet.** It would change how they play while tuning is paused. The other way: a card after the Resonance Spire's in each. | The play, playable by any doctrine that holds it; no shipped doctrine changes. | A card in each, with the pins (`sense3-spire`). |
| 4 | The seat's own score and rank in a Push (item 366 (7), still open): they move when a thing out of touch is lost. | **As last told, until the Lull.** The other way: live, as `$` and `kW` are. | Nothing: live, as today. | The recommendation itself is a small gateway change, in `sense1b3-news` if answered before run 2. |
| 5 | The Sensor Spire's licence is earned by a loss nobody warned of. Does word that came only once the attacker was already inside the lost thing's own sight count as a warning? | **No.** A Stake sees 24 voxels and a raider's gun reaches 4, so a Stake almost always sees its attacker before it falls. If that counted, only a dark Stake, or one blind behind ground to the end, could earn the licence, and the spec means it as catch-up. The other way: any word at all is a warning, which is the spec's sentence at its plainest. | The recommendation, with the awards over the nightly seeds counted both ways. | Less than is built: the sight test goes (`sense1d-pulse`). |
| 6 | May a direct-fire gun fire on an enemy building it sees (item 368 (2), still open)? | **No**, as built: a card that finds one may only mark, so shelling a building stays the mortar's and the raid's work. The other way: yes, which gives every gun near an enemy Stake something to shoot at. | "No", as today. | A lane of its own after `sense1c-reads`: the card's firing rule in the sim, and `E0532` in the Ledger. |

### 2.6 The fog brief, and what the built gateway sends

What the brief expected of `sense1b` and `sense2` and did not get, and who builds it:

| The brief wants | Today | Built by |
|---|---|---|
| each sighting's age step | ages only | `sense2-seen` |
| last sightings in a Push | `get_view` lists live vision only; remembered guns and Stakes come in the briefing | `sense2-seen` |
| a "late" flag on a feed row | `Event.seen_ms` is set only on a late line, so its presence is the flag; no second field (decided) | nothing to build |
| the Stake a report came in at, and one caption a homecoming | neither the sim's `report_to` nor the feed keeps it | `sense1b3-news` |
| the seen-cell texture | no such fact but the Survey scouts' explored cells | `sense1c-ground` (the fact), `sense2-ground` (the wire) |
| a "not yet reported" tag on a unit still out, in a Lull | the briefing's `units_out` counts them by kind and Stake; no row of the view says which | `sense2-seen` (the field), `sense4-own` (the tag and the count) |

## 3. The lanes

Every lane has two reviews, which are not independent review: each touches the sim, the wire, the fog
filter, a decoder of gateway answers or a contract path (AGENTS.md section 6). Each lane's line names
the riskiest path and the two lenses. `cargo xtask package` is run by the main session before a merge
that changes `godot/`, `rules/` or `library/` (AGENTS.md section 9).

### `sense1b3-gone` — `crates/sim`: any machine strikes off what it sees is gone

- **Branch:** `feat/sim-sense1b3-gone`. Run 1, step 1.
- **Reviews:** two; `crates/sim/**`. Lenses: determinism and cost; true to items 351 (6) and 343 (8).
- **The determinism chain moves:** expected in the scenarios that fight; the pull request names the
  first tick of each. No new column.
- **Owns:** `crates/sim`, whole; the scenario chains; the operator-output pins; the comment of
  `unit_strike_off_ms` in `proto/gp/v1/rules.proto`, with its generated copy, and that row's words in
  `rules/README.md`.
- **Builds:**
  - `survey.rs`'s `recheck` and `gone_from`, today for Survey scouts only, become a rule for every
    sensor the walk visits (`World::sensor_at`), striking from the sensor's own holder
    (`holder_at_walk`) through `World::strike_off`, in walk order and then asset order. The
    commander's own list is struck as any unit's.
  - **When.** A Stake or a structure at once. A unit once its look is `unit_strike_off_ticks()` old,
    which gives that row its first reader; `REFRESH_INTERVAL` stays Survey's test for what is due a
    second look. The row's words say the place must be *seen empty* for that long; what is built is the
    age of the look, as Survey's rule is now. **This is the main session's reading of the ruling** (the
    owner can veto): item 351 (6) says "a unit after a minute", and its reason, that one which steps
    behind a ridge stays on the map, is met by it. It needs no counter. The words are corrected in the
    proto's comment, `rules/README.md` and `sight/rows.rs`. The same words in `rules.v1.json`'s note wait
    for revision 23 (`sense1d-contract`), since editing the note moves the rules hash.
  - **Empty** means the contact does not stand where its look put it, as the sensor sees that place: a
    ruin, or a building that went and whose place another took, is gone. So a gun seen ruined leaves
    the sighting table, which closes item 343 (8) and what items 349 (3) and 350 (4) left.
  - `attack.rs`'s `forget_disproved` goes where the general rule gives the same strike; a force still
    tells its group what it found when it comes home (item 356).
  - A look renewed on this tick is skipped before its line is walked, the radius is asked before the
    line, and each look is read with its own two places (`Look::disproved`). "Renewed" and "empty" are
    asked of each of the two on its own: a Stake below Vouched renews only the unconfirmed one, and must
    not strike the older trusted one of a thing it sees still standing.
- **Does not build:** any carried news line; anything in the gateway, which already lists what the
  table holds.
- **Needs:** #425 merged.
- **Acceptance** (`crates/sim/tests/picture.rs`):
  - `a_raider_strikes_off_a_stake_it_sees_gone_at_once`;
  - `a_gun_strikes_off_a_unit_only_after_a_minute`;
  - `a_gun_seen_ruined_leaves_the_table`;
  - `a_place_hidden_by_a_ridge_strikes_nothing`;
  - `a_scouts_strike_reaches_its_group_only_when_it_is_home`;
  - `a_strike_ends_only_the_look_whose_place_was_seen_empty`, for a gun beside today's scout test;
  - `a_raw_stake_never_strikes_a_trusted_look_of_what_still_stands`.
- **Cost:** more lines each decision tick. The measured yardstick is 12,000 lines in 0.54 ms (item
  348). The lane prints lines asked and the `g3-budget` figures before and after, as development
  figures.
- **Re-blessed:** the chains that move, the nightly and arena results and the pins if Easy's play
  moves.
- **Contract PR:** the proto comment. **Package:** yes, for `rules/README.md`. **Bumps:** none.
  **PLACEHOLDERs:** none. **Asks:** none.
- **Risk:** a group's picture empties faster, so Easy and Survey may find less to do. That is recorded,
  not tuned.

### `sense2-seen` — `proto/gp/api/v1` and `crates/gateway`: remembered contacts, age steps and marked buildings on the view

- **Branch:** `feat/proto-sense2-seen`. Run 1, step 2.
- **Reviews:** two; the fog filter and the wire. Lenses: secrecy; the wire and its readers.
- **The determinism chain moves:** no.
- **Owns:** `gateway.proto` and its generated files; gateway `src/surface/{watch,knowledge,seen}.rs`,
  `src/{viewfeed,view,strings}.rs`, `tests/{view,told,push_view,outgoing}.rs`; the schema, docs and view
  goldens with their Godot copies; and, as named places, the struct literals of section 2.2 in
  `crates/client-gdext`, with those of `GetViewResponse` there and of `gp.api.v1.Event` in its
  `tests/fixtures.rs`.
- **Builds:**
  - **`GetViewResponse.remembered` (8)**, a list of its own message: the viewer's handle for the
    contact, its owner, kind and subtype, its place as last seen, `seen_age_ms`, `told_age_ms` where it
    differs, `age_step`, `unconfirmed`, and `marked_by`. It is a list of its own and not rows of
    `entities`, because every reader of `entities` (Easy's `situation.rs`, the external seat, the
    client) takes a row there as live (decided). It holds enemy units, Stakes and structures the
    seat's picture holds and does not have in sight, in every phase, and nothing else: no hit points,
    heading or work. It pages with the entities under the same byte cap.
  - **`age_step`**: fresh, a minute, three minutes, older; on the new message, on `KnownGun` and
    `KnownStake` (8), and beside `last_report_age_ms` on `ViewEntity`. The boundaries are named
    constants in the gateway, not rules rows: they change only a drawing, and a row would move the
    rules hash and with it every replay (decided; it departs from the brief's "rows").
  - **A marked building.** `marks_of` is asked for a structure and a Stake as it is for a unit, so
    `marked_by` and `unconfirmed` are told on those too, and a mark whose contact is out of sight is
    told on its remembered row at the mark's own place. This closes item 368 (7)'s gap.
  - **`ViewEntity.out_ms`**, on the seat's own unit in a Lull that has not yet reported: how long it has
    been out, as `units_out` counts it. It says which units the briefing's count means.
  - The literals above end in `..Default::default()`.
- **Does not build:** the ground (`sense2-ground`); remembered wrecks, which are nobody's.
- **Needs:** #425 merged.
- **Acceptance** (`crates/gateway/tests/told.rs` unless named):
  - `a_push_tells_a_remembered_contact_with_its_age`;
  - `a_contact_in_sight_is_listed_once_and_live`;
  - `a_remembered_row_carries_nothing_of_how_it_is_now`, by a key allow-list as `view.rs`'s tests do;
  - `what_only_a_field_unit_saw_is_not_remembered_by_the_seat`;
  - `a_marked_building_names_the_stakes_that_marked_it`, in and out of sight;
  - `an_age_step_turns_on_its_boundary_and_not_before`;
  - `a_raider_the_commander_walks_away_from_is_told_again_as_the_push_closes`: while the commander sees a
    thing it is live (item 360 (4)); once it does not, the seat has not been told of it, so it leaves the
    view, and comes back remembered at the Lull, or sooner if the commander stands at a Stake that speaks
    for the seat. That is intended;
  - `a_unit_still_out_in_a_lull_says_so_and_one_at_home_does_not`;
  - `outgoing.rs`'s worst answer still pages within the cap with full tables.
- **Contract PR:** yes, additive wire. **Bumps:** none.
- **PLACEHOLDERs:** the three step boundaries — owner, at S4's stage demo. **Asks:** none; the
  recommended ways of question 1 need no field but these, and section 2.5 places the others.
- **Risk:** a handle that joins two looks of one unit tells the seat they are one unit. It uses the
  handle the viewer already has for it, so it adds nothing `known_guns` and the feed do not.

### `sense1b3-news` — `crates/sim`, wire and gateway: news carried home

- **Branch:** `feat/sim-sense1b3-news`. Run 2, step 3.
- **Reviews:** two; the snapshot, the event vocabulary, the save and what a seat is told. Lenses:
  determinism and the save; secrecy and the rulings.
- **The determinism chain moves:** scenario chains that tamper, cut or lose a thing out of touch; the
  new blocks write nothing while empty (item 136), so the others should not.
- **Owns:** `crates/sim`, whole; `gateway.proto`; gateway `src/surface.rs`,
  `src/{own,feed,save,strings,caption,probation}.rs`, `src/surface/{last_push,seen,knowledge}.rs` and
  their tests, with a new `tests/news.rs`; the save goldens; the pins. As named places, the literals of
  the sim's `Event` that a new field breaks:
  `crates/gamectl/src/tally/{holdfast,network,shots,study,tampering}.rs` and gateway
  `tests/targeting.rs`. `s4-plan.md` section 8.12's row on an unseen cut, which this lane makes false.
- **Builds, in the sim:**
  - **A news table**, hashed and saved: for each unit and each group that does not speak for its seat,
    up to `sensing.news_room` rows of (kind, subject, actor's seat, place, seen tick), the oldest
    making way and each such drop counted. The kinds are three and closed: a hand seen at one of the
    seat's Stakes, a cable seen cut, and a thing of the seat's own seen lost (an enemy's loss is
    carried already, by the strike). It moves as looks do: written to the sensor's holder, told in
    `report`, merged on a join, copied on a cut (`move_pictures`), read by
    `commanders_tell_their_seats`, dropped with the unit that falls.
  - **A hand seen** (`sensing.md` section 6). `World::hand_seen` and `hand_at` stop asking
    `seen_by_metered` for the whole seat. A sensor whose holder is the Stake's own group puts a mark
    against the Stake at once; any other writes news, and the mark against it is made when that group is
    told. A new column keeps the tick of each Stake's last scan, and news of a hand from before it makes
    no mark against the Stake. What a finished piece of work leaves (`mark_finished_work`) follows the
    same rule. `seen_by` then has no reader in the sim that acts.
  - **A cut.** The seat still learns at once that a link is down (item 288). Where it is cut is told
    when a sensor that tells the seat, or news, brings it; the crew that mends it walks the run and
    looks, and the wait reason names no column until then.
  - **Telling.** New event kinds, added at the end: one for each piece of news told that no line of
    today's says, each carrying how long it was carried in the value, as `SightingLine` does.
  - **Two new fields of the bus's `Event`**, neither hashed nor saved, because no value has bits to
    spare for them (`SightingLine`'s are all used): the Stake a homecoming's line was told at, and the
    unit that knows of a line whose subject is not the one who does.
- **Builds, in the gateway:**
  - **Private lines wait for the machine that knows.** In `absorb_events`, a private line whose machine
    is out of touch (`own.rs`'s `asset_out`) is held under it, its place and names as they were, and
    published when that machine is in touch again, with `seen_ms` its own time. The machine is the
    line's subject for most kinds, and the firer for a killing shot. For `attack_ended` and
    `charge_lost` the subject is the Attack Stake, which may be in touch while its force is not: there
    it is the unit the sim names, and any living member of the force brings the line home.
  - **Each held line has two parts, and the Lull tells one of them.** *The seat's own state*: what it
    lost, what was stripped, which cards and orders stand, that an attack is over. *The enemy's part*:
    a victim, an actor, a contact, a place where an enemy was. In a Lull, or when a Stake's fall is
    told, the seat learns its own state and nothing more (item 351 (4)). The enemy's part waits until
    the group is joined, or the commander stands by the Stake and tells it. If the Stake falls first it
    goes with the Stake, and if the unit falls it goes with the unit (item 337 (2)), but for what
    another unit carried off as news.
  - **Lines nobody is left to bring.** A force that was wiped out has no member to come home, so its
    `attack_ended` (the force was lost) is told at the next Lull, without where its target last was.
    `charge_lost`, when its carrier dies, is brought by any other member of the force, or is told at
    that Lull with the force's loss when there is none.
  - A line held for a unit still out at the Lull is kept across it, as `units_out` counts that unit
    still unreported, so the queue is in the save. Its room is stated and each drop is counted
    (decided).
  - **Which kinds:** a table written out kind by kind, each with its machine and its two parts, so a new
    kind cannot miss it. `$` and `kW` never wait, nor the commander's lines, which is live.
    `kill_credited` waits with the `killing_shot` it goes with: the balance moves at once, and the line
    that says why is news of an enemy (decided). `mark_posted`, `challenge_read` and the doubt a hand
    leaves are the enemy's part whole.
  - A structure raised and ruined on one tick out of touch is counted when it is told (item 368 (7)).
  - A find by a cut-off group's Stake no longer says a Survey scout found it (item 363 (8)).
  - `Event.told_at` (18), the place of the Stake a late line was told at, and one caption for each
    homecoming rather than one a sighting.
- **Does not build:** the scouts' explored cells, which `survey.rs`'s comment gives to this lane: they
  go with the seat's seen cells in `sense1c-ground`, one store with a column for each (decided).
- **Needs:** steps 1 and 2.
- **Acceptance** (`crates/sim/tests/tamper.rs` and `picture.rs`; `crates/gateway/tests/news.rs`):
  - `a_hand_only_a_scout_saw_marks_the_stake_when_the_scout_is_home`;
  - `a_hand_from_before_the_last_scan_makes_no_mark`;
  - `a_cut_nobody_saw_names_no_column_until_the_crew_does`;
  - `news_past_its_room_drops_the_oldest_and_counts_it`;
  - `a_join_tells_what_a_cut_off_group_saw`;
  - `the_news_round_trips_and_is_hashed`, and a restore that is ragged or over its room is refused;
  - `a_killing_shot_out_of_touch_is_told_when_its_machine_is`;
  - `a_cut_off_guns_kill_is_not_told_in_the_lull`, where its losses are;
  - `a_fallen_stakes_enemy_news_falls_with_it`;
  - `an_attack_that_ended_afar_is_told_when_the_force_is_home`, its Stake cabled to the core throughout;
  - `a_force_wiped_out_is_told_at_the_lull_and_not_where_its_target_was`;
  - `a_unit_that_falls_out_of_touch_tells_none_of_its_enemy_news`;
  - `a_held_line_survives_a_save`;
  - `every_private_kind_is_placed`, which fails on an event kind the table does not name;
  - `a_homecoming_is_one_caption_and_names_its_stake`.
- **Re-blessed:** the chains named above, save goldens, feed and recap goldens with their Godot copies.
- **Contract PR:** yes: snapshot 31, tags from 34, event kinds, save format 17 (a format-16 file still
  parses, with no held line; its snapshot does not restore), wire field. The main session edits
  AGENTS.md section 5's save sentence.
- **PLACEHOLDERs:** the room for held lines a seat — owner, at S4's stage demo; `news_room` is measured
  and its marker re-dated. **Asks:** question 4, and question 1, part 6, if its second way is picked.
- **Risk:** the largest pull request of the wave. If its diff proves too big to review, it splits at
  the crate line, the sim first; the gateway half then needs the sim's merged, and run 3 waits.

### `sense4-own` — client: your own out of touch, and the test switch

- **Branch:** `feat/client-sense4-own`. Run 2, step 4. It draws what is sent today and `out_ms`.
- **Reviews:** two; the client's decoders and `client-pieces.md`. Lenses: thin client (AGENTS.md
  section 3 rule 4); true to the brief and items 359 and 366.
- **Chain:** no.
- **Owns:** `crates/client-gdext` and `godot/`, whole but for the Godot copies of goldens and
  `tests/fixtures.rs`, and but for `tests/wizard.rs`, a pin of the run's sim lane; `client-pieces.md`;
  `SHOTS` and its new goldens.
- **Builds:** `view.rs` decodes `last_report_age_ms`, its step, `unreported`, and the two switch flags,
  refusing a shape no gateway sends. The vista draws an own thing out of touch at its last report, ash
  settling by step, with its words; a cut-off Stake keeps its glow. A key asks the gateway for
  `set_unreported_view`, offered only where the view says there is a switch; the banner and the dashed
  outline follow what the next view says, never the key. A drawing table holds what each step looks
  like. In a Lull a unit still out is drawn where it stands with a "not yet reported" tag, and the
  briefing shows the gateway's sentence of how many are out. `unlock.rs`'s header names the request and
  its scan is unchanged.
- **Does not build:** other seats' contacts (`sense4-seen`).
- **Needs:** step 2.
- **Acceptance:** `client_check.gd`'s `_check_own_out_of_touch` and `_check_the_test_switch` (no key
  without the flag; banner from the view and not the click); `_check_units_still_out`; `view.rs` unit
  tests for each refused shape; `no_arithmetic.rs` and `unlock.rs` unchanged in what they scan; two
  shots; `watch_check.gd` run by hand.
- **Contract PR:** yes: `client-pieces.md` and `SHOTS`. **Package:** yes. **Bumps:** none.
- **PLACEHOLDERs:** the ash colours a step — owner, at S6. **Asks:** question 1 (parts 2, 3 and 5).

### `sense1c-ground` — `crates/sim`: a seat's own ground

- **Branch:** `feat/sim-sense1c-ground`. Run 3, step 5.
- **Reviews:** two; the state hash and the snapshot. Lenses: determinism, rooms and the fourth place
  (AGENTS.md section 4.8); true to `sensing.md` section 5, and cost.
- **The determinism chain moves:** yes, every chain with a sensor in it, from the first look, since the
  first look marks seen cells and they are hashed. Expect every scenario and the determinism chain to be
  blessed again; with the new blocks left out of the hash the old chains must hold, which is how the
  lane shows that nothing but Survey's cells changed what happens.
- **Owns:** `crates/sim`, whole, with a new `ground.rs`; the chains; the hand-built snapshots in gateway
  `src/surface.rs`'s tests; the save goldens; the pins; `crates/bench`; the comment of
  `ground_clusters_per_tick` in `rules.proto`, with its generated copy.
- **Builds:**
  - **A ground for each seat**: a column's height, its top's material, a wall's footing and owner;
    each vent's and seam's openness; for each 16-column cell, whether it was ever seen. It starts as the
    generated map and is saved as its difference from it. It is hashed by cluster, and every write
    marks its cluster, as a voxel write marks its chunk.
  - **Learning it.** The world keeps, derived and rebuilt on restore, the columns where each seat's
    ground differs from the true one, as one bit a column, so it has no room to overflow. A sensor is
    asked only about those, each seat's in its own turn. What a sensor sees goes to its holder: the
    seat's queue; a unit's list, told on its report; a group's, told on a join.
  - **The queue.** What the seat is told waits here, hashed and saved. An entry holds **the columns as
    they were seen**, with their tick, and never a cluster's name to look up later, which would tell
    the seat ground nobody saw. There is at most one entry a cluster: later news of it is laid into the
    entry, which keeps its place, so the queue's room is the map's clusters and it never overflows. A
    cluster's heights change as one.
  - **Fixed turns.** `ground_clusters_per_tick` is 2 on today's rules. Its places are dealt to the
    seats the match began with, round and round, whatever is waiting: a seat with nothing queued leaves
    its place empty, and an eliminated seat keeps its turns. So how long a seat waits tells it nothing
    of what the others were told. With three seats each gets two clusters every three ticks. **The
    worst wait** is a seat told of all 144 clusters at once, whose last is taken 216 ticks later, 10.8
    seconds; with two seats, 7.2. The rows' comment and `sensing.md` section 5 say so.
  - **Rooms, each stated in the source, and what happens past each:**

    | List | Room | Past it |
    |---|---|---|
    | the seat's queue | one entry a cluster of the map | cannot be |
    | a unit's learnt columns | `unit_ground_room` | the column is not learnt, and is counted: a unit that forgot an old one for a new one could walk between the same two walls for ever |
    | a group's learnt columns | `group_ground_room` | the oldest seen makes way, and is counted |
    | seen cells, for a seat, a unit and a group | one bit a cell of the map | cannot be |
    | explored cells, for a seat, a Survey scout and a group | one tick a cell of the map | cannot be |

  - **Seen and explored are two tests.** Any sensor marks a cell *seen* by one line to its middle.
    *Explored* stays the Survey scout's own scan, unchanged, so what Survey still has to scan does not
    shrink because a raider walked past. A unit carries both home. At a Stake cut off from the core the
    group keeps them until it is joined, so the seat is shown nothing early. `area_surveyed` follows the
    telling.
  - **Survey reads what its scout carries.** `survey.rs`'s `each_cell` and `cell_due` ask the scout's
    own cells and its Stake's group's before the seat's, or a scout would pick the cell it has just
    scanned again.
  - Reads for later lanes: `World::ground_of(seat)`, its columns, what is queued over them, its
    features, its seen cells and its digest.
- **Does not build:** any walk, estimate or drawing by it. Nothing acts on it yet but Survey's cells.
- **Needs:** step 3.
- **Acceptance** (`crates/sim/tests/ground.rs`, new):
  - `a_crater_nobody_saw_changes_no_seats_ground`;
  - `a_crater_a_scout_saw_is_told_when_it_is_home`;
  - `a_queued_cluster_tells_what_was_seen_and_not_what_stands_now`;
  - `a_seats_turns_come_whatever_the_others_have_queued`, comparing the tick each cluster is taken with
    the other seats' queues empty and full;
  - `no_more_than_the_rows_clusters_change_in_a_tick`, and `the_oldest_news_goes_first`;
  - `a_cell_is_seen_by_one_line_to_its_middle`, and `a_cell_a_raider_saw_is_still_unexplored`;
  - `a_scouts_explored_cells_reach_its_seat_with_its_report`;
  - `a_scout_does_not_scan_the_cell_it_carries_again`;
  - `cells_seen_at_a_cut_off_stake_wait_for_the_join`;
  - `what_the_commander_saw_joins_the_seats_ground_as_the_push_closes`, or sooner at a Stake that
    speaks for the seat;
  - `a_buried_vent_stays_open_to_a_seat_that_has_not_looked`;
  - `the_ground_round_trips_and_every_write_marks_its_cluster`, whose must-trip twin skips the mark;
  - each room's overflow is counted; ragged and over-room restores are refused; `allocations.rs`'s guard
    knows every new vector.
- **Cost:** `sensing.md` section 5 puts a seat's ground under a megabyte, which is the design's estimate
  and not a measurement, and the queue may hold as much again. Finding the differing columns has never
  been timed; this lane times it in `crates/bench` and records it. The heavier load since M5 read 15.4 ms
  p99 and 6.2 mean, uncertified, against bars of 25 and 12.5; that predates item 368 (8)'s 0.5 and
  0.4 ms, so the lane reads the base again first.
- **Contract PR:** yes: snapshot 32, new tags. **PLACEHOLDERs:** the two ground rooms, measured and
  re-dated. **Asks:** question 1, part 2, if its fourth way is picked.
- **Risk:** the differing set grows all match. The turns bound a tick's work, not how late news of
  ground may be; the lane prints the longest wait it saw beside the worst one above.

### `sense4-seen` — client: last sightings, unconfirmed contacts, marked buildings

- **Branch:** `feat/client-sense4-seen`. Run 3, step 6. Reviews, chain, owned area, package and
  contract as `sense4-own`.
- **Builds:** `view.rs` decodes `remembered` and `age_step`. The vista draws each in its owner's colour,
  its kind's own shape as an outline, ash filling it by step to a floor, with "Raider, seen 3:40" in a
  Push and "last seen 2 min ago" in a Lull (the words from the ages sent, by `strings.gd`), and where
  `told_age_ms` is sent, both ages: "seen 4 min ago, told 1 min ago". An unconfirmed one is hollow with
  its tag in words, in place of the shared "?". A marked building or Stake gets the mark line a unit
  has. The editor's `_draw_memories` draws the same look and keeps its clicks, which compose from
  `known_guns` and `known_stakes` as now; a contact both lists name is drawn once.
- **Needs:** steps 2 and 4.
- **Acceptance:** `client_check.gd`'s `_check_last_sightings` (a step changes the look, age alone
  removes nothing, one drawing a handle, both ages where they differ) and `_check_a_marked_building`;
  decoder unit tests; two shots.
- **PLACEHOLDERs:** none new beyond the table's. **Asks:** question 1 (parts 2 to 4).

### `sense1c-graph` — `crates/sim` and the gateway's routes: a graph of the seat's ground, and times quoted by it

- **Branch:** `feat/sim-sense1c-graph`. Run 4, step 7.
- **Reviews:** two; the tick loop and pathing. Lenses: determinism, memory and cost; no dry runs and
  the gateway's use of the lent scratch.
- **The determinism chain moves:** no. The graphs are derived, no unit walks by one yet, and nothing
  new is hashed. Easy reads `estimate_route`, so its play may move, and the nightly and arena results
  with it.
- **Owns:** `crates/sim`, whole; gateway `src/{host,routes,targeting}.rs`,
  `src/surface/{knowledge,planning}.rs`, `tests/{planning_scratch,targeting,push_view}.rs`;
  `crates/bench`; the pins, but for the template golden of section 2.4; the leg goldens and their Godot
  copies; `no-dry-runs.md`'s sentences on the hosted world's graph. Nothing in gateway
  `src/surface.rs`, which is `sense2b`'s in this run.
- **Builds:**
  - **A graph a seat.** `World` holds `Surface` and `Clusters` for each seat over its own ground, made
    once and copied, mended in `settle_graph` with the cluster the queue just told, and rebuilt on
    restore. **The graph of the true ground stays beside them in this lane.**
  - **Every caller says whose ground it asks.** `World::ground()` and `World::clusters()` take a seat
    and what the answer is for, and one function chooses the graph. In this lane an estimate gets the
    seat's, and a walk, and everything that must agree with one, gets the true one as today. The callers
    are `router.rs`, `attack.rs`, `mining.rs`, `survey.rs`, `world/site.rs`, `interpreter/exec.rs` and
    `targeting.rs` (the `Ranker` and the site searches) in the sim; `host.rs`, `routes.rs`,
    `targeting.rs`, `knowledge.rs` and `planning.rs` in the gateway; and the bench. None is left on a
    default seat.
  - **A caller with no seat** (`feature_reads(world, None)`, a spectator, an admin) gets the true
    heights and voxels and no graph: its type has none, so a question of connection without a seat does
    not compile (decided).
  - **The fog price** (`locomotion.fog_cost_*`) in the estimate, through the `Fog` mask `route.rs`
    already reads. The mask is one entry a column and what is stored is a cell, so each seat gets a
    derived mask: a room of one entry a column of the map, written when a cell is first seen, rebuilt on
    restore, never hashed.
  - **What that changes on the wire.** `is_fogged` answers for the first time, so a leg over ground never
    seen is an upper bound: "at most", drawn dashed (`plan-core`'s `Leg::render`). `RouteAdapter` lends
    the asking seat's graph and mask to `estimate_route`.
- **Does not build:** any walk by the seat's graph (`sense1c-walk`); rule A and openness
  (`sense1c-reads`).
- **Needs:** step 5.
- **Acceptance** (`crates/sim/tests/pathing.rs`; `crates/gateway/tests/planning_scratch.rs` and
  `targeting.rs`):
  - `an_estimate_does_not_know_a_wall_its_seat_never_saw`;
  - `a_leg_over_ground_never_seen_is_an_upper_bound`, and one over seen ground is not;
  - `two_seats_are_quoted_different_ways_over_the_same_ground`;
  - `a_restore_builds_each_seats_graph_again_and_the_chain_holds`;
  - `the_mask_follows_the_seen_cells`, over a restore too;
  - `every_chain_is_as_it_was`, by blessing none.
- **Cost, measured already** (item 348; `sensing.md` section 5): 33 MB a graph a seat; 0.14 s to build
  each on a restore; a mend 0.9 ms inside a cluster (p99 1.0) and 2.7 over a border (p99 4.4). The
  estimate's bar is 1 ms, certified at 0.49. While the true graph stays, a crater is mended twice, once
  when it falls and once when it is told. The lane runs `g3-budget` and `p1-budget` before review.
- **This lane is the written fallback** (`sensing.md` section 5): units walk the true ground and only
  what is quoted uses the seat's. If `sense1c-walk` breaks the tick or the repath bar, it does not merge
  and `main` stays here. The price of staying is said now: the true graph is kept for good, four graphs
  in a three-seat match, about 99 MB over today; `sense1c-raid` is not built; and `sense1c-reads` is
  planned again, since a "nearest" the gateway quotes and the sim walks must be one.
- **Contract PR:** yes: the tick loop. **Bumps:** none. **PLACEHOLDERs:** none. **Asks:** none.
- **Risk:** until step 11 a unit walks round a wall its seat was quoted a way through, so an estimate
  may be short. The fog price and the bound say so where the ground was never seen; where it was seen
  and has changed, nothing does. The two runs are not tagged between.

### `sense2-ground` — wire and the gateway's view: the ground as the seat last knew it

- **Branch:** `feat/proto-sense2-ground`. Run 4, step 8.
- **Reviews:** two; the fog filter and the wire. Lenses: that nothing unreported is sent; the wire and
  its size.
- **Chain:** no.
- **Owns:** `gateway.proto`; gateway `src/viewfeed.rs`, `src/surface/watch.rs`, `tests/view.rs`,
  `tests/outgoing.rs`; view goldens and their Godot copies.
- **Builds:**
  - **Last seen, not generated.** Today `entitled_bytes` sends a changed column's current bytes while
    the seat sees it and the **generated** ones otherwise, so a crater closes again on screen when its
    scout walks on. A column out of sight is now composed from the seat's ground: the generated column
    cut or filled to the believed height, topped with the believed material, a wall from its footing.
    What waits in the seat's queue is laid over it, since the seat has been told of it: otherwise a
    crater would close between leaving sight and its turn. `sensing.md` section 5 says that until its
    turn "a cluster is drawn and walked as it was"; it will say that it is walked so (decided). It never
    reads a current byte for a column the seat does not see now. The seat's own walls and cables stay as
    items 361 (3) and 288 have them.
  - **Told ground is sent when it is told.** `ViewFeed::refresh` composes a chunk again only when the
    viewer's sensors moved or the world wrote the chunk, and a scout's report does neither. The digest of
    the seat's ground and its queue joins `sight_key`.
  - **What only the commander saw** is drawn while it sees it, and is not the seat's until it is told: a
    crater it walks away from closes on screen and opens again at the Lull, or sooner at a Stake that
    speaks for the seat. That is intended, and is the same rule as for a contact (`sense2-seen`).
  - **`GetViewResponse.seen_cells` (9)**: the map's cells, one byte each, with its width; on the
    completing page. A viewer with no fog, or whose fog has lifted, gets every cell seen.
  - The test switch's own feed draws the ground of every sensor of the seat's own, as now, over it.
  - `viewfeed.rs`'s terrain-fog `PLACEHOLDER` is discharged.
- **Needs:** steps 2, 3 and 5.
- **Acceptance** (`crates/gateway/tests/view.rs`):
  - `a_crater_seen_and_left_stays_drawn`, which fails today;
  - `a_crater_told_by_a_scouts_report_is_sent_with_no_other_change`;
  - `a_crater_waiting_its_turn_stays_drawn`;
  - `a_crater_only_the_commander_saw_closes_until_it_tells`;
  - `what_a_unit_has_learnt_and_not_reported_is_not_drawn`;
  - `a_second_blast_nobody_saw_sends_no_chunk`;
  - `a_column_out_of_sight_is_never_read_from_the_world`, by changing the world under it and comparing
    the bytes;
  - `the_seen_cells_are_the_maps_and_no_more`, and `a_lifted_fog_is_sent_as_every_cell_seen`;
  - `a_resumed_view_draws_the_same_ground`, since the ground is the sim's and saved.
- **Contract PR:** yes, additive wire. **Bumps:** none. **PLACEHOLDERs:** none new. **Asks:**
  question 1, parts 1, 2 and 5, if the ways that need a field are picked (section 2.5).

### `sense2b` — `crates/verifier`: the ground of a raised gun

- **Branch:** `feat/verifier-sense2b`. Run 4, step 9.
- **Reviews:** two; the Ledger's report format and the gateway's scope. Lenses: false warnings; no
  ranking and no dry run.
- **Chain:** no.
- **Owns:** `crates/verifier`, whole; gateway `src/surface.rs`, for `verifier_scope` and its tests,
  which no other lane of the run touches; the template `library/raid_an_enemy_beacon.jsonc`; the report
  goldens and those that hold the template's text. One of those is a wizard golden, since the wizard
  copies the template's comments
  (`tests/golden/operator/wizard/raid_an_enemy_beacon/expected.playbook.jsonc`): it is this lane's in
  this run, and every other pin is `sense1c-graph`'s. The text changes and the playbook under it does
  not; if both lanes move that file, the later to land blesses it again.
- **Builds:** the scope carries, for each feature, the height its seat believes it stands at (from
  `World::ground_of`), so `W0723` reads a gun raised `on` a feature, the hole `sensing.rs` names (item
  369 (8)). One list of the seat's guns as the file leaves them (standing, less recycled, plus raised,
  one raised in place of a recycled one among them) is what `W0710` to `W0713`, `W0715` and `W0513` all
  read, in `arc.rs` and `tampering.rs` alike, so the six cannot differ again. The template
  `raid_an_enemy_beacon` says its raid picks from what its Stake was told.
- **Needs:** step 5.
- **Acceptance** (`crates/verifier/tests/`): a case for `W0723` on a gun raised on a vent behind a
  wall, and none where the wall is low; a case for each of the six codes with a gun raised in place of
  a recycled one; and `a_buried_vents_height_is_the_seats_not_the_worlds` in the gateway's tests.
- **Bumps:** `VERIFIER_VERSION` `0.1.0-s4.20`; the report domain only if the report's shape moves. Every
  `report_hash` moves, and a save stamped by the version before does not resume. **Package:** yes, for
  `library/`.
- **PLACEHOLDERs:** none. **Asks:** none.

### `sense4-news` — client: news arriving, the camera, the narrator, the ear

- **Branch:** `feat/client-sense4-news`. Run 4, step 10. Reviews, chain, owned area, package and
  contract as `sense4-own`.
- **Builds, under any answer:** `bridge.rs` passes `seen_ms` and `told_at`; `director.rs` stops taking
  a late line for a live scene, and `sound.rs` plays no live sound for it. **To the brief's
  recommendations:** new marks fade in over a second, a changed chunk cross-fades, one ring goes out
  from the Stake at `told_at`; the camera goes there first and then to the place, by the director's
  own rule for distance; one two-note knock is played at the Stake, a recipe pinned by its digest.
- **Does not build:** the Pall's wind bed (question 1); gunfire heard (`sense5`).
- **Needs:** steps 3 and 6.
- **Acceptance:** `director.rs` tests `a_late_line_is_never_a_live_scene` and
  `a_homecoming_goes_to_its_stake_and_then_the_place`; `sound.rs` tests `a_late_line_plays_no_live_sound`
  and the recipe's digest; `client_check.gd`'s `_check_news_arriving`.
- **PLACEHOLDERs:** the ring's and fade's times — owner, at S4's stage demo. **Asks:** question 1 (parts
  6 to 8).

### `sense1c-walk` — `crates/sim`: a seat walks by its own ground, and a unit learns what it meets

- **Branch:** `feat/sim-sense1c-walk`. Run 5, step 11.
- **Reviews:** two; the tick loop, pathing and the snapshot. Lenses: determinism and cost, and that no
  walk is asked for ever without something new; true to `sensing.md` section 5.
- **The determinism chain moves:** yes: routes change with the fog price from the first repath.
- **Owns:** `crates/sim`, whole; gateway `src/{host,routes,targeting}.rs`,
  `src/surface/{knowledge,planning}.rs` where a caller's graph changes, with their tests, and the
  hand-built snapshots in `src/surface.rs`'s tests; `crates/bench`; the chains; the pins;
  `no-dry-runs.md`'s graph sentences.
- **Builds:**
  - **The walk moves to the seat's graph**, in the one function `sense1c-graph` made, for routes, the
    repath, the resolver and every `connected`. The fog price steers a route and slows nobody. Every
    step is still held to the true heights. The estimate and the walk are then one again.
  - **What a unit learns, it learns for itself.** Each decision tick it takes into its own list every
    differing column in its sight, **refused a step or not**, so a gap blown in a wall is learnt by who
    sees it. A refused step teaches it the columns that step read. A charge teaches the force that
    planted it the columns it cut. The seat learns none of it until the unit reports.
  - **The look round.** A unit that is refused, or whose seat knows no way and who has learnt a column
    since it last asked, searches its cluster and the eight round it over its seat's ground with its own
    columns laid on it: to the farthest place there on its route, or, where its seat knows no way at
    all, to any column from which its seat's graph reaches the goal. Finding none, or with no room to
    learn more, it closes that border and asks for a route without it.
  - **Turns for the look round.** `surprise_searches_per_tick` is 1, and its place is dealt to the
    seats as the ground's queue is, so no seat's wait tells of another's. In a seat's turn its units go
    in the order repaths are served. The worst wait for the last of a seat's `n` units is three ticks
    times `n` in a three-seat match; the lane prints the longest it saw.
  - **Shut in**: it stands, tries again when it learns a column, and after `shut_in_wait_ms` opens its
    borders and forgets what it cannot now see. The commander is a unit here; its step fails with words
    that say its seat knows of no way.
  - **A raid's breach asks the same ground.** `SealedWay::of`, `breach_search`, `plant_reached` and
    `wall_stands` read one ground between them: the seat's, with what the force has learnt laid on it.
    Today they read the true one. If only some moved, a wall blown open would leave the way sealed with
    no wall to blow, and the raid would end sealed.
  - Learnt columns, closed borders and the wait are hashed and saved, in stated rooms: the list's is
    `unit_ground_room`; closed borders are one bit a border, 264 on today's map. At a Stake a unit tells
    what it learnt and forgets it.
  - **The graph of the true ground is removed**, in this pull request's last commit and only once its
    `g3-budget` figures are accepted; its heights are kept. Until that commit, going back is one
    function's choice.
- **Does not build:** what a group hands to those who leave it, and who may shell what
  (`sense1c-raid`); rule A and openness (`sense1c-reads`).
- **Needs:** step 7.
- **Acceptance** (`crates/sim/tests/ground.rs`, `pathing.rs`, `attack.rs`):
  - `a_unit_walks_to_a_wall_its_seat_never_saw`, where today it walks round it;
  - `a_unit_learns_the_wall_it_bumps_into_and_its_seat_does_not`, and
    `the_seat_learns_it_when_the_unit_is_home`;
  - `a_raid_that_blows_a_wall_out_of_touch_walks_the_gap`;
  - **these four stay green, unchanged:** `a_breach_sends_a_charge_to_the_wall_and_resumes`,
    `a_raid_breaches_a_diagonal_wall_and_gets_in`,
    `a_raid_breaches_boxes_joined_corner_to_corner_and_gets_in` and
    `a_raid_breaches_a_cratered_ring_and_gets_in`, as do what the scenarios `breach-and-raze`,
    `breach-at-a-corner` and `breach-at-a-slant` assert, their chains blessed again;
  - `two_seats_walk_the_same_ground_by_different_ways`;
  - `a_route_goes_round_ground_never_seen_where_it_is_cheaper`, and `nobody_walks_slower_over_it`;
  - `the_estimate_and_the_units_route_agree_over_unseen_ground`;
  - `a_unit_shut_in_asks_again_only_on_something_new_or_after_its_wait`, by counting searches;
  - `no_more_than_the_rows_searches_run_in_a_tick`, `no_more_than_the_rows_clusters_are_mended_in_a_tick`
    with thirty units refused at once, and `a_seats_search_turn_comes_whatever_the_others_ask`;
  - `no_step_is_taken_the_true_ground_refuses`;
  - round trip, hashing and refused restores.
- **Cost:** a search over nine clusters is 1.7 ms (p99 2.6; item 348), at most one a tick. How often
  steps are refused has never been measured; the lane measures it over the nightly seeds before it keeps
  the row at 1. The repath's bar is 5 ms, certified at 0.91. The lane runs `g3-budget` and `p1-budget`
  before review and says whether the certified runs should be made again.
- **Contract PR:** yes: the tick loop; snapshot 33, new tags. **PLACEHOLDERs:** the search row, the wait
  and `unit_ground_room`, measured and re-dated. **Asks:** none.
- **Risk:** the hardest pull request to review here, since the walk and the learning land together.
  Everything that could be taken out of it is in the lanes either side, and its commits are ordered to
  be read one by one: learning, the look round, the breach's ground, the switch, the removal. Memory
  ends two graphs over today in a three-seat match, about 66 MB from item 348's figure.

### `sense4-ground` — client: ground never seen, under the ash

- **Branch:** `feat/client-sense4-ground`. Run 5, step 12. Reviews, chain, owned area, package and
  contract as `sense4-own`.
- **Builds:** `view.rs` decodes `seen_cells` and refuses, with a typed error, a size that is not the
  map's cells. One decal carries it, drained towards ash and darker, filtered so its edges are soft;
  markers are on a layer it skips; slow motes hang over it, seeded and fixed in a shot. A cell newly
  seen clears over about a second. Nothing in the client says fog: "unseen" and "veil" (`unlock.rs`).
- **Needs:** steps 8 and 10.
- **Acceptance:** `view.rs`'s `a_seen_cell_list_of_another_size_is_refused`; `client_check.gd`'s
  `_check_the_veil` (a seen cell is clear, one never seen is not, a full list clears all); the vista
  shot re-blessed with its reason, and one of a map half seen. No mesher golden moves.
- **PLACEHOLDERs:** the veil's drain and darkening — owner, at S6. **Asks:** question 1 (part 1, and
  parts 2 and 5 if the ways that need a field are picked).

### `sense1c-raid` — `crates/sim`: a raid and its Stake by what they know

- **Branch:** `feat/sim-sense1c-raid`. Run 6, step 13. No lane runs beside it.
- **Reviews:** two; determinism and the sim. Lenses: true to `sensing.md` sections 4.1 and 5; no order
  that reaches a unit by no wire.
- **The determinism chain moves:** only where a raid meets a wall, or leaves a cut-off Stake; named per
  scenario.
- **Owns:** `crates/sim`, whole; the chains; the pins; the hand-built snapshots in gateway
  `src/surface.rs`'s tests, if a column is added.
- **Builds:**
  - **A unit leaving a cut-off group is handed the group's ground list**, so a second raid does not walk
    to the wall the first one met.
  - **Whose wall is shelled** (`sensing.md` section 4.1): a Stake's mortars shell a wall where their
    group knows it to stand, and never one it has not been told of.
  - **When a charge is carried:** a force takes one at the start **where its Stake knows the way is
    closed**. A Stake no longer buys a charge for a raider already in the field, which is an order by
    no wire.
  - **A force that meets a wall nobody knew of** looks for a way round, and where there is none, or no
    room to learn more, goes home and says so. A scout shut in goes home too.
- **Needs:** step 11.
- **Acceptance** (`crates/sim/tests/attack.rs`, `ground.rs`):
  - `a_second_raid_from_a_cut_off_stake_does_not_walk_to_the_same_wall`;
  - `a_wall_its_group_never_saw_is_not_shelled`;
  - `a_force_carries_a_charge_where_its_stake_knows_the_way_is_closed_and_not_otherwise`;
  - `no_charge_is_bought_for_a_raider_in_the_field`;
  - `a_raid_shut_in_goes_home_and_says_so`;
  - `sense1c-walk`'s four breach tests stay green; where one meets a wall its Stake was not told of, its
    fixture tells the Stake first, and the pull request says so.
- **Contract PR:** yes: goldens; the snapshot and a tag only if a column is needed. **PLACEHOLDERs:**
  `group_ground_room`, measured again and re-dated. **Asks:** none.
- **Risk:** some raids that breach today will go home instead. The design says so; Easy's band is
  recorded, not chased.

### `sense1c-reads` — `crates/sim` and `crates/gateway`: nearest, vents and reach as the seat knows them

- **Branch:** `feat/sim-sense1c-reads`. Run 7, step 14. No lane runs beside it.
- **Reviews:** two; the sim and what a seat is told. Lenses: the sim and the gateway answer alike;
  secrecy.
- **The determinism chain moves:** where a "nearest" is chosen, and by the new block; named per scenario.
- **Owns:** `crates/sim`, whole; gateway `src/{targeting,routes,strings}.rs`,
  `src/surface/{planning,knowledge}.rs`, `src/surface.rs` and their tests; verifier `src/lint.rs` and
  `strings.rs`; the report goldens; the pins; `targeting.md`, `study.md` sections 3.4 and 3.7,
  `holdfast.md` sections 8, 11 and 18, the spec's passages, the comment in `playbook.proto` that gives
  "nearest" three measures, with its generated copy, and `no-dry-runs.md`'s "unfogged" and
  `compose_wall_box` sentences.
- **Builds:**
  - **Rule A, at every site item 226 (5) moves.** One `Ranker` in `targeting.rs` prices the walk over the
    asking seat's graph, fog price included, to a place the seat knows of, ties as `targeting.md` has
    them; the sim, `resolve_refs` and `estimate_route` call it, and the verifier still never ranks.

    | Site | Today | After |
    |---|---|---|
    | the playbook's nearest own beacon (`interpreter/cond.rs`), which `resolve_refs` answers too | octile | the walk from the commander, a `move`'s surcharge applied, a beacon with no known way skipped |
    | Attack's launch and its retarget: the Stake (`attack.rs:1512`) and the commander (`:1428`) | straight line | the walk from where the force stands |
    | a hurt unit's retreat to a Stake with a repair drone (`world/combat.rs`, `retreat_beacon`) | straight line | the walk |
    | a hurt guard's fall back to the nearest repair drone (`defend.rs`, `nearest_repair_drone`) | straight line | the walk |
    | a unit whose Stake is gone, re-homed (`world.rs`, `nearest_living_beacon`) | straight line | the walk |
    | Survey's next cell (`survey.rs:777`) | straight line | the walk |
    | features, a vent for Build, a seam for Mine | the walk, over the true ground until step 11 | the same, over the seat's |
    | `toward`'s stone | the grid optimum | stays the grid optimum |
    | a commander's respawn | gone from the game (item 235) | nothing to move |

    **These stay a straight line:** every pick inside a sphere (the patient, wreck and ruin a repair
    drone takes, the ore face, a salvage), fire targets and an attack's weak point, whom guards chase and
    engage, spheres, sight and weapon ranges, a gun's threat to a place, and the power order, which has
    no distance.
  - **Openness as the seat knows it** (item 361 (6)): in a Lull, `get_map_summary`, `resolve_refs` and
    the Ledger's features read the seat's openness of a vent or seam, never the voxels. A machine
    standing at one still works by what it finds there.
  - **In a Push a playbook reads openness as its commander last heard it** (item 351 (2)), its own sight
    and what it learnt laid on top: in its conditions, and in the vents and seams its steps bind to. The
    sim keeps, a commander, one bit a feature: written from the seat's ground as the Push opens and
    whenever it stands by a Stake that speaks for the seat, from a cut-off group's where it stands by
    one of those, and by its own look at any time. Only the openness is kept, not a second ground: a
    commander walks by its seat's ground as every unit does, so its "nearest" is priced by the walk it
    will make, and there is no second exception to `sensing.md` section 5's one.
  - **Buildings nobody told of.** Traced to the wire: an enemy Generator on a vent (`vent_taken`), and
    any seat's building on a column (`building_on`, in `covering_site` and `toward`'s site search), turn
    a feature or a site away, so `resolve_refs`, `estimate_route` and a condition's bind show an unseen
    building by a skipped vent, a moved site or `illegal_site`. Each asks the buildings the seat knows
    of instead, and in a Push those the commander does. A step that arrives and finds one there fails on
    site, as any does.
  - **Heights nobody told of.** Traced to the wire: `compose_wall_box`'s floor and top (`sized_wall`,
    through `ground_under_walls` and `check_wall`); `compose_build_target`'s anchor and its "a wall
    stands here" (`standing_anchor`, through `point_anchor`); the height of a `covering` or `toward`
    waypoint's end in `estimate_route`'s `Leg.to` (`knowledge.rs:1548` and `1624`) and of the same in
    `resolve_refs`' site (`targeting.rs:602` and `675`). One reaches it only as a verdict: a placement's
    height (`targeting.rs:1163`) decides `illegal_site` and which vent an `on` finds. All read the
    seat's ground. The mandate still judges the purchase on the ground as it lies.
  - `travel_ms` and `reachable` in `get_map_summary`, and every refusal's words, say what the seat
    **knows of**: "you know of no way", never "there is no way".
  - **The seat's own score and rank in a Push are as last told** (decisions-log item 383 (14)): the
    briefing's `standing` moves when the seat is told, and settles at the Lull; `$` and `kW` stay live.
    With it go the spec's two sentences on live standings and the one in the gateway's `lib.rs`.
- **Needs:** steps 9 and 13.
- **Acceptance** (`crates/sim/tests/{nearest,targeting,attack,survey_refresh}.rs`,
  `crates/gateway/tests/targeting.rs`):
  - `nearest_is_the_soonest_walk_and_not_the_shortest_line`, once for each site the table moves, among
    them `a_raid_goes_to_the_stake_it_can_walk_to_soonest` and `a_scout_takes_the_cell_it_walks_to_soonest`;
  - `a_pick_inside_a_sphere_is_still_a_straight_line`;
  - `the_sim_and_resolve_refs_pick_the_same_over_unseen_ground`;
  - `a_vent_buried_unseen_is_still_open_to_its_seat`, in the sim, the map summary and the Ledger, and
    `a_seat_that_looked_is_told_it_is_buried`;
  - `a_commander_does_not_bind_to_a_vent_it_sees_is_buried`;
  - `a_commander_afield_does_not_know_what_its_seat_was_told_since`, and
    `a_commander_at_a_stake_hears_it`;
  - `no_planning_answer_moves_with_the_unseen_world`: for every planning method, change ground, walls and
    enemy buildings the seat has not seen, and compare the answer byte for byte;
  - `no_answer_says_there_is_no_way`, over the string table;
  - `a_loss_nobody_told_of_moves_neither_score_nor_rank`, and `the_lull_settles_them`.
- **Cost:** a walk costs more than a line: about 0.49 ms each (item 225), and Survey picks among up to 576
  cells, the cost item 226 (5) said to watch. The lane prices candidates in one search from the asker,
  and **runs `g3-budget` before it merges**, the measurement item 226 (5) owes, with `p3-budget` and
  `p1-budget`; its figures for Survey's pick, a raid's launch and a mass re-homing go in the pull
  request.
- **Bumps:** the next snapshot version and tag, for the commander's openness; `VERIFIER_VERSION`
  `0.1.0-s4.21`, since the Ledger's words and what it reads as open both change. **Contract PR:** yes,
  with the design text. **PLACEHOLDERs:** none. **Asks:** none.
- **Risk:** Easy's own choice of features reads these answers, so its play moves; named, not tuned.

### `sense1d-contract` — every layer: the Sensor Spire's kind and licence, with nothing earned

- **Branch:** `feat/proto-sense1d-contract`. Run 8, step 15. No Sensor Spire exists in the code today, so
  it is built from the contract up, not in the one sim lane `sensing.md` first gave it. This lane
  teaches every reader the kind and the licence, following the Resonance Spire's path file by file. No
  lane runs beside it.
- **Reviews:** two; `proto/**` and `rules/**`. Lenses: the contracts, additive; every reader of a
  structure kind and of a licence is found.
- **The determinism chain moves:** the rules hash moves, and with it what is stamped with it; no state
  is added, so a chain that does not hold the rules hash should not.
- **Owns:** `proto/gp/v1/{playbook,rules}.proto`, `rules/`, `crates/{proto,sim,verifier,gateway,plan-core}`,
  whole; `crates/operator/src/{situation,tuning}.rs`, to read the kind and not to play it, and
  `tests/scripted.rs`'s unknown-licence case, which uses `sensor_spire` as a name nobody knows and needs
  another; `crates/gamectl/src/tally/study.rs`; the vocabulary goldens and Godot copies; the pins.
- **Builds:**
  - `Licence` `SENSOR_SPIRE = 8`; `StructureKind::SensorSpire`, id 10; a structure row, and rows for its
    build time, its pulse's radius and its pulse's period, which nothing reads until `sense1d-pulse`.
  - It is priced, placed, fabricated, ruined and recycled as any licensed building is, for a seat that
    holds the licence, which no seat can yet earn. `spire::queued_kind` takes its blueprint id.
  - **No count limits it** (spec section 8). `spire_present` and `E0513` are held to the Resonance Spire,
    which is the spec's one exception. A Sensor Spire does not grow its Stake's sphere.
  - The verifier's blueprint, projection and licence reading (`E0507`), the gateway's names, look and
    titles, plan-core's vocabulary, the licence as a reading (`crates/proto/src/doctrine.rs` matches
    every licence, so it must answer here), and the operator's threat table.
  - Revision 23's note also corrects what revision 21's says of `unit_strike_off_ms` (`sense1b3-gone`),
    and says how the ground's turns are dealt.
- **Needs:** step 14.
- **Acceptance:** `easy_plans_with_a_sensor_spire_in_view` (`crates/gamectl/tests/operator_host.rs`),
  which fails while `situation.rs` does not know the kind; `a_playbook_without_the_licence_is_refused`
  and `two_sensor_spires_at_a_stake_are_not_refused` in the verifier; in the sim, a seat granted the
  licence by the test raises, loses and recycles one; the vocabulary goldens; `buf breaking` green.
- **Bumps:** rules revision 23, `VERIFIER_VERSION` `0.1.0-s4.22`. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's stage demo: its cost, HP, draw and build time, starting at the
  Resonance Spire's own rows; its pulse's radius, 48, twice the base sphere, and its period, 60 s. The
  last two are proposals and measured on nothing.
- **Contract PR:** yes. **Asks:** question 2, if the pulse is to be set off by hand.
- **Risk:** a reader missed is a refused view, as Easy's would have been. The acceptance loops over every
  structure kind in each reader.

### `sense1d-pulse` — `crates/sim` and the gateway: the licence earned, and the pulse

- **Branch:** `feat/sim-sense1d-pulse`. Run 9, step 16. No lane runs beside it.
- **Reviews:** two; the snapshot, the event vocabulary and what a seat is told. Lenses: determinism and
  cost; the rulings and what the pulse tells.
- **The determinism chain moves:** scenarios where a Stake falls to a unit; the new blocks write nothing
  while empty.
- **Owns:** `crates/sim`, whole; `crates/gateway`, whole, with `gateway.proto` if the look needs a value;
  the chains; the pins.
- **Builds:**
  - **The licence.** When a Stake or a licensed building of a seat falls to an enemy **unit** that
    nobody warned of, a hashed flag is set for the seat; `licence::settle` awards it at the settlement
    and clears the flag. A wall, a unit or a drone lost never counts, nor a gun's or a mortar's kill.
  - **What a warning is.** The seat, or the lost thing's own group, had been told of that unit within
    `verifier.reach_memory_ms`, **and before the unit came into the lost thing's own sight**. Word from
    a picket, a gun or another Stake that saw it first is a warning; the victim's own last sight of its
    attacker is not. Without the second half the licence could hardly be earned: a Stake sees 24 voxels
    and a raider's gun reaches 4. So the sim keeps, hashed and saved in a stated room, the tick each
    enemy unit now in a Stake's or a licensed building's own sight came into it. This is the main
    session's reading until question 5 is answered. The test is asked on the tick of the fall, before
    the pictures are parted.
  - **The pulse.** While it stands, finished, at a lit Stake, a Sensor Spire pulses by itself each period
    from the tick it was finished. A pulse asks the radius alone, no line: every enemy unit, Stake and
    structure in it is a look, and the ground in it is told, to **its own Stake's group**, with that
    Stake's word. A cut-off Spire therefore tells its seat nothing until it is joined or visited. An
    enemy with the Spire in sight sees the pulse and learns nothing else.
  - **Two at one Stake** ask nearly the same circle and tell the same group. The second adds a look
    between the first's pulses, and is there if the first falls; it shows no ground or contact the
    first would not. The editor's words say so, and nothing refuses it.
  - One new event kind, the pulse's; the licence's line is the one there is.
- **Does not build:** the operator's play; the client's drawing; radio carrying its looks (M8).
- **Needs:** steps 1, 5 and 15.
- **Acceptance** (`crates/sim/tests/{licence,sensor_spire}.rs`, the second new):
  - `a_stake_lost_to_a_raid_nobody_told_of_earns_the_spire`, its own eyes on the raider at the end;
  - `a_scout_that_saw_the_raid_and_had_not_come_home_was_no_warning`;
  - `a_picket_that_saw_it_first_was_a_warning`;
  - `a_told_raid_a_wall_and_a_gun_earn_nothing`;
  - `a_pulse_sees_over_a_ridge_and_not_past_its_radius`;
  - `a_pulse_tells_its_own_group_and_no_other`;
  - `a_raw_stakes_pulse_is_unconfirmed`;
  - `a_dark_stakes_spire_does_not_pulse`;
  - the round trip and refused restores; `a_pulse_is_seen_by_who_sees_the_spire` in the gateway.
- **Counted:** the awards over the nightly seeds, under both answers to question 5, in the pull request.
- **Bumps:** the next snapshot version and tags. **Contract PR:** yes: snapshot, event kind.
  **PLACEHOLDERs:** none new. **Asks:** questions 2 and 5.
- **Risk:** a pulse is a lump of looks and ground on one tick. The ground goes through the queue and its
  turns; the looks are bounded by the group's room; the lane times both.

### `sense3-spire` — `proto/gp/v1/doctrine.proto` and `crates/operator`: the Spire as a play

- **Branch:** `feat/operator-sense3-spire`. Run 10, step 17. A lane of its own though it is small: it is a
  wire contract with its own reviewers, and reads what the two `sense1d` lanes built.
- **Reviews:** two; `proto/**`. Lenses: the schema and its one check; no play changes.
- **Chain:** no.
- **Owns:** `doctrine.proto` and its generated files; `crates/proto/src/doctrine.rs`; `crates/operator`,
  whole; plan-core's `doctrine.rs` words; the pins.
- **Builds:** a play that raises the Sensor Spire at the core, beside `raise_spire`. The licence as a
  reading is there already (`sense1d-contract`). One card a doctrine at most, by the schema's one check.
  `compose.rs`'s `spire` and `spire_step` take which Spire, and `Situation` tells the two apart, so a
  standing Resonance Spire never stops the other. **No shipped doctrine holds it** (question 3).
- **Needs:** steps 15 and 16.
- **Acceptance:** `crates/proto/tests/doctrine.rs` round trip and a refused second card;
  `crates/operator/tests/scripted.rs`'s `a_doctrine_with_the_card_raises_the_sensor_spire` and
  `one_spire_does_not_stop_the_other`; `easy_and_the_library_play_as_before`, by the result goldens not
  moving.
- **PLACEHOLDERs:** none. **Asks:** question 3.

### `sense4-spire` — client: the Spire and its pulse

- **Branch:** `feat/client-sense4-spire`. Run 10, step 18. Reviews, chain, owned area, package and
  contract as `sense4-own`.
- **Builds:** the Spire's look from the gateway's `look`; a column of light and a ring going out on the
  pulse's line, as wide as the reach the gateway sends; its row in the editor's structure list from
  the vocabulary; its sound, one recipe. The client never says "reveal" (`unlock.rs`'s scan refuses the
  word): it says "pulse".
- **Needs:** steps 12 and 16.
- **Acceptance:** `client_check.gd`'s `_check_the_pulse` (drawn only on the line, at the Spire, and
  gone after); `geometry_paths.rs`; one shot.
- **PLACEHOLDERs:** its colours and times — owner, at S6. **Asks:** question 2: who sees the pulse
  changes what is sent and not what is drawn; a pulse set off by hand adds an editor row here.

## 4. When the wave closes

- The main session asks for certified runs of G3′-real and the authoring budgets on the owner's
  machine after `sense1c-reads`: the last certified figures predate line of sight, the pictures and
  the seats' graphs.
- No tag is cut between steps 7 and 11, while times are quoted by one ground and walked by another.
- `sensing.md` section 8's **Text that changes** list is checked line by line, and its header, which
  still says nothing is built, is rewritten to say what is.
- What M7 leaves for M8: `sense5`; radio carrying looks and news; the Spire's looks as messages under
  mast cover.
