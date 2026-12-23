<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M7's last wave: carried news, a seat's own ground, the Sensor Spire and the drawing of it

This is the plan for what is left of S4's seventh milestone, M7 (`s4-plan.md` section 8.9; the
design is `sensing.md`). It follows `m7-plan.md`, starts from `main` once `sense2a` (#425, item 369)
has merged, and is built as that plan was, through `.claude/workflows/wave-lanes.js`. It is sixteen
pull requests in eight runs of one to three agents (AGENTS.md section 6 allows four). The decisions
log calls runs 5 and 6 of `m7-plan.md` "M7's third wave" (items 368 and 369); this plan is the wave
after them, so its lanes are cited by name and not by wave number.

Rules are cited to the decisions log or a design note. The main session's own calls are marked
**decided; the owner can veto**, and every split, order and version in section 2 is one. Figures are
measured only where a source is named; an estimate is called one. The AI reviews of this plan are not
independent review.

## 1. Goal

When this wave has merged:

- any machine that sees an old contact's place empty strikes it off (`sense1b3-gone`);
- a hand seen, a cut and a loss travel home on foot or by cable, and a seat's private lines about a
  machine out of touch arrive with that machine's report (`sense1b3-news`);
- each seat has a ground of its own, walks by it, pays the fog price for what it has never seen, and
  meets what it did not expect (`sense1c-ground`, `sense1c-walk`, `sense1c-met`);
- "nearest", vents, seams, reach and travel times answer from what the seat knows (`sense1c-reads`),
  and so do the Ledger's readings of a raised gun (`sense2b`);
- losing a Stake to a raid nobody told you of earns the Sensor Spire, whose pulse shows what stands
  round it (`sense1d`), and a doctrine can hold it as a play (`sense3-spire`);
- and the player sees all of it: remembered contacts with their ages, unconfirmed ones, marked
  buildings, the seat's own things out of touch, dimmed ground, news arriving, the test switch and
  the Spire's pulse (`sense2-seen`, `sense2-ground` and the five `sense4` lanes).

**`sense5` (gunfire heard) slips to M8.** Item 351 (5) lets it. Three reasons: it is a sim lane, so it
could only follow `sense1d` here; it needs its own event, wire field and coarse-place rule, and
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
  and 351).
- **Ground** (item 337 (5); `sensing.md` section 5): terrain is known, ground never seen is dimmed,
  craters and walls show as last seen, and a unit walks by what its seat knows.
- **Rule A** (item 226 (5)): "nearest" is the soonest walk.
- **The Sensor Spire**: its licence and its pulse in spec section 8 and `sensing.md` section 6; the
  pulse asks the radius alone (item 337 (4)).
- **The Push view and its test switch** (items 359 (1) and 366 (4)); **the commander is live** (item
  360 (4)).
- **No tuning** (item 227, point 35, and the owner's word of 2026-11-25): an alarm band that opens is
  recorded and acknowledged, not chased.

### 2.2 The runs

Lanes in one run share no source file. The sim's lanes follow one another, because each adds hashed
state to the same `world.rs` and `snapshot.rs` and must explain its own chains. What can run beside
them is a gateway lane in other files, or a client lane.

| Run | Lanes, run together | Starts once these have merged |
|---|---|---|
| 1 | `sense1b3-gone` (sim), `sense2-seen` (wire and gateway) | #425 and this plan |
| 2 | `sense1b3-news` (sim, wire and gateway), `sense4-own` (client) | run 1 |
| 3 | `sense1c-ground` (sim), `sense4-seen` (client) | run 2 |
| 4 | `sense1c-walk` (sim, with the gateway's route files), `sense2-ground` (wire and the gateway's view files), `sense4-news` (client) | run 3 |
| 5 | `sense1c-met` (sim), `sense2b` (verifier), `sense4-ground` (client) | run 4 |
| 6 | `sense1c-reads` (sim, gateway) | run 5 |
| 7 | `sense1d` (contract, sim and every layer) | run 6 |
| 8 | `sense3-spire` (proto and operator), `sense4-spire` (client) | run 7 |

Why this shape:

- **No client lane runs in run 1.** Adding a field to `ViewEntity`, `KnownGun` or `KnownStake` breaks
  the struct literals in `crates/client-gdext` that name every field (`src/view.rs` and
  `src/targeting.rs`'s tests, `tests/entity_list_cost.rs`), which is why item 366 (8) had to reach
  outside its lane. `sense2-seen` ends that by closing each with `..Default::default()`, and from then
  a wire lane can run beside a client lane.
- **`sense1c` is four lanes, with `sense2b` and `sense2-ground` taken out of it.** The ground, the walk
  by it, the meeting of what is not expected, and the reads are each reviewable alone; together they
  touch the sim's pathing, mandates, interpreter and snapshot, the gateway and the Ledger.
- **`sense1c-walk` ports what will not compile otherwise.** Once no graph of the true ground is kept,
  `World::clusters()` as the gateway's `host.rs` and `routes.rs` and the bench call it is gone.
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
| 7 | `sense1c-walk` | 4 | 5 |
| 8 | `sense2-ground` | 4 | 2, 3, 5 |
| 9 | `sense4-news` | 4 | 3, 6 |
| 10 | `sense1c-met` | 5 | 7 |
| 11 | `sense2b` | 5 | 5, 7 |
| 12 | `sense4-ground` | 5 | 8, 9 |
| 13 | `sense1c-reads` | 6 | 7, 10, 11 |
| 14 | `sense1d` | 7 | 1, 5, 13 |
| 15 | `sense3-spire` | 8 | 14 |
| 16 | `sense4-spire` | 8 | 12, 14 |

Inside a run any pull request may land first; a later one takes `main` by a signed merge, re-blesses
the goldens both moved and runs the full check again.

### 2.4 Shared files and numbers

| File or area | Lanes, in edit order |
|---|---|
| `crates/sim`, whole | `sense1b3-gone`, `sense1b3-news`, `sense1c-ground`, `sense1c-walk`, `sense1c-met`, `sense1c-reads`, `sense1d` |
| `proto/gp/api/v1/gateway.proto` and its generated files | `sense2-seen`, `sense1b3-news`, `sense2-ground`, `sense1d` (if the Spire's look needs a value) |
| `proto/gp/v1/{playbook,rules}.proto` | `sense1b3-gone` and `sense1c-walk` (comments), `sense1d` |
| `proto/gp/v1/doctrine.proto` | `sense3-spire` only |
| gateway `src/surface.rs` | `sense2-seen` (none expected), `sense1b3-news` (`absorb_events` and what it calls), `sense1c-walk` (tests' hand-built snapshots), `sense2b` (`verifier_scope`), `sense1c-reads`, `sense1d` |
| gateway `src/surface/watch.rs` | `sense2-seen`, `sense1b3-news` (only if a held line needs it), `sense2-ground`, `sense1d` |
| gateway `src/viewfeed.rs` | `sense2-seen` (paging), `sense2-ground` |
| gateway `src/surface/knowledge.rs`, `src/strings.rs` | `sense2-seen`, `sense1b3-news`, `sense1c-reads`, `sense1d` |
| gateway `src/{host,routes}.rs`; `crates/bench` | `sense1c-walk`, then `sense1c-reads` |
| gateway `src/{own,feed,save,caption}.rs`, `src/surface/last_push.rs` | `sense1b3-news` only |
| `crates/verifier` | `sense2b`, `sense1c-reads` (`lint.rs`'s words), `sense1d` |
| the operator-output pins (`crates/gamectl/tests/{operator,operator_host,wizard,arena,nightly,pricing}.rs`, `crates/gateway/tests/advice.rs`, `crates/client-gdext/tests/wizard.rs`) | the sim's lane of each run, then `sense3-spire` |
| `crates/client-gdext`, `godot/scripts/`, `docs/agents/client-pieces.md`, `SHOTS` in `xtask/src/main.rs` | `sense4-own`, `sense4-seen`, `sense4-news`, `sense4-ground`, `sense4-spire` |
| goldens: scenario and determinism chains, view and save goldens with their Godot copies, `get_schema`, `gamectl docs` | every lane that moves one |
| `sensing.md` and the other notes | each lane edits the sections its work makes false |
| `decisions-log.md`, `CHANGELOG.md`, `AGENTS.md` | the main session only |

Counters, each held by one lane. On `main` after #425: snapshot 30, next hash tag 34, save format 16,
rules revision 22, verifier `0.1.0-s4.19`.

| Lane | Snapshot | Hash tag | Save | Rules | Verifier |
|---|---|---|---|---|---|
| `sense1b3-news` | 31 | 34 | 17 | | |
| `sense1c-ground` | 32 | 35 | | | |
| `sense1c-walk` | 33 only if it adds a column | 36 only if so | | | |
| `sense1c-met` | the next | the next | | | |
| `sense2b` | | | | | `0.1.0-s4.20` |
| `sense1d` | the next | the next | | 23 | `0.1.0-s4.21` |

A sim lane that moves `SNAPSHOT_VERSION` ends saves of the version before, as item 368 (5)'s did, and
says so. `sense1c-reads` bumps nothing unless it changes what the Ledger decides; then it takes the
next verifier version and `sense1d` the one after.

### 2.5 Asked of the owner

None blocks a run. Each is built meanwhile as its last column says.

| # | Question | Recommended, and the other ways | Built meanwhile |
|---|---|---|---|
| 1 | The fog brief's questions 1 to 8 (`fog-brief.md`), still unanswered. | The brief's own recommendations: ash veil; ash settles on old news; "Last seen"; unconfirmed drawn hollow and steady; ash on your own too; ink-in from the Stake; report, then place; two voices and a thud, with a quiet wind bed. The other ways are the brief's. | Each recommendation, in lanes whose fields and data serve every option; only drawing tables, strings or recipes change with the answer (section 2.6). The wind bed is **not** built until it is answered: it is the one piece that adds a kind of sound the bank does not hold. |
| 2 | Does the Sensor Spire pulse by itself on a timer, and may an enemy that has the Spire in sight see it pulse? | **By itself, and yes.** Spec section 8 says "a timed reveal pulse with a cooldown", "a vertical light pulse", and "can be destroyed or baited", which reads so but does not say it. Other ways: a pulse the commander sets off by hand (a longer visit, and nothing to bait); or one only its owner sees. | The recommendation. The visibility is one line of the event's audience, cheap to change. |
| 3 | Do Easy and the shipped doctrines raise a Sensor Spire? | **Not yet.** It would change how they play while tuning is paused. The other way: a card after the Resonance Spire's in each. | The play, playable by any doctrine that holds it; no shipped doctrine changes. |
| 4 | The seat's own score and rank in a Push (item 366 (7), still open): they move when a thing out of touch is lost. | **As last told, until the Lull.** The other way: live, as `$` and `kW` are. | Nothing: live, as today. |

### 2.6 The fog brief, and what the built gateway sends

The brief expected five things of `sense1b` and `sense2` that were not built. Where each comes from:

| The brief wants | Today | Built by |
|---|---|---|
| each sighting's age step | ages only | `sense2-seen` |
| last sightings in a Push | `get_view` lists live vision only; remembered guns and Stakes come in the briefing | `sense2-seen` |
| a "late" flag on a feed row | `Event.seen_ms` is set only on a late line, so its presence is the flag; no second field (decided) | nothing to build |
| the Stake a report came in at, and one caption a homecoming | neither the sim's `report_to` nor the feed keeps it | `sense1b3-news` |
| the seen-cell texture | no such fact but the Survey scouts' explored cells | `sense1c-ground` (the fact), `sense2-ground` (the wire) |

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
  `unit_strike_off_ms` in `proto/gp/v1/rules.proto`, with its generated copy.
- **Builds:**
  - `survey.rs`'s `recheck` and `gone_from`, today for Survey scouts only, become a rule for every
    sensor the walk visits (`World::sensor_at`), striking from the sensor's own holder
    (`holder_at_walk`) through `World::strike_off`, in walk order and then asset order. The
    commander's own list is struck as any unit's.
  - **When.** A Stake or a structure at once. A unit once its look is `unit_strike_off_ticks()` old,
    which gives that row its first reader; `REFRESH_INTERVAL` stays Survey's test for what is due a
    second look. The row's comment says the place must be *seen empty* for that long; what is built is
    the age of the look, as Survey's rule is now and as item 351 (6)'s reason asks (one that steps
    behind a ridge stays on the map). It needs no counter. The comment is corrected (decided).
  - **Empty** means the contact does not stand where its look put it, as the sensor sees that place: a
    ruin, or a building that went and whose place another took, is gone. So a gun seen ruined leaves
    the sighting table, which closes item 343 (8) and what items 349 (3) and 350 (4) left.
  - `attack.rs`'s `forget_disproved` goes where the general rule gives the same strike; a force still
    tells its group what it found when it comes home (item 356).
  - A look renewed on this tick is skipped before its line is walked, the radius is asked before the
    line, and each look is read with its own two places (`Look::disproved`).
- **Does not build:** any carried news line; anything in the gateway, which already lists what the
  table holds.
- **Needs:** #425 merged.
- **Acceptance** (`crates/sim/tests/picture.rs`):
  - `a_raider_strikes_off_a_stake_it_sees_gone_at_once`;
  - `a_gun_strikes_off_a_unit_only_after_a_minute`;
  - `a_gun_seen_ruined_leaves_the_table`;
  - `a_place_hidden_by_a_ridge_strikes_nothing`;
  - `a_scouts_strike_reaches_its_group_only_when_it_is_home`;
  - `a_strike_ends_only_the_look_whose_place_was_seen_empty`, for a gun beside today's scout test.
- **Cost:** more lines each decision tick. The measured yardstick is 12,000 lines in 0.54 ms (item
  348). The lane prints lines asked and the `g3-budget` figures before and after, as development
  figures.
- **Re-blessed:** the chains that move, the nightly and arena results and the pins if Easy's play
  moves.
- **Contract PR:** the proto comment. **Bumps:** none. **PLACEHOLDERs:** none. **Asks:** none.
- **Risk:** a group's picture empties faster, so Easy and Survey may find less to do. That is recorded,
  not tuned.

### `sense2-seen` — `proto/gp/api/v1` and `crates/gateway`: remembered contacts, age steps and marked buildings on the view

- **Branch:** `feat/proto-sense2-seen`. Run 1, step 2.
- **Reviews:** two; the fog filter and the wire. Lenses: secrecy; the wire and its readers.
- **The determinism chain moves:** no.
- **Owns:** `gateway.proto` and its generated files; gateway `src/surface/{watch,knowledge}.rs`,
  `src/{viewfeed,view,strings}.rs`, `tests/{view,told,push_view,outgoing}.rs`; the schema, docs and
  view goldens with their Godot copies; and, as named places, the struct literals of section 2.2 in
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
  - `outgoing.rs`'s worst answer still pages within the cap with full tables.
- **Contract PR:** yes, additive wire. **Bumps:** none.
- **PLACEHOLDERs:** the three step boundaries — owner, at S4's stage demo. **Asks:** none; question 1's
  first three parts change only drawing.
- **Risk:** a handle that joins two looks of one unit tells the seat they are one unit. It uses the
  handle the viewer already has for it, so it adds nothing `known_guns` and the feed do not.

### `sense1b3-news` — `crates/sim`, wire and gateway: news carried home

- **Branch:** `feat/sim-sense1b3-news`. Run 2, step 3.
- **Reviews:** two; the snapshot, the event vocabulary, the save and what a seat is told. Lenses:
  determinism and the save; secrecy and the rulings.
- **The determinism chain moves:** scenario chains that tamper, cut or lose a thing out of touch; the
  new block writes nothing while empty (item 136), so the others should not.
- **Owns:** `crates/sim`, whole; `gateway.proto`; gateway `src/surface.rs`, `src/{own,feed,save,strings,caption}.rs`,
  `src/surface/{last_push,seen,knowledge}.rs` and their tests, with a new `tests/news.rs`; the save
  goldens; the pins. `sense4-own` runs beside it and shares nothing.
- **Builds, in the sim:**
  - **A news table**, hashed and saved: for each unit and each group that does not speak for its seat,
    up to `sensing.news_room` rows of (kind, subject, actor's seat, place, seen tick), the oldest
    making way and each such drop counted. The kinds are three and closed: a hand seen at one of the
    seat's Stakes, a cable seen cut, and a thing of the seat's own seen lost (an enemy's loss is
    carried already, by the strike). It moves as looks do: written to the sensor's holder, told in
    `report`, merged on a join, copied on a cut (`move_pictures`), read by
    `commanders_tell_their_seats`, dropped with the unit that falls.
  - **A hand seen** (`sensing.md` section 6). `World::hand_seen` and `hand_at` stop asking
    `seen_by_metered` for the whole seat. A sensor whose holder is the Stake's own group marks it at
    once; any other writes news, and the mark is made when that group is told. A new column keeps the
    tick of each Stake's last scan, and news of a hand from before it makes no mark. The mark a finished
    piece of work leaves (`mark_finished_work`) follows the same rule. `seen_by` then has no reader in
    the sim that acts.
  - **A cut.** The seat still learns at once that a link is down (item 288). Where it is cut is told
    when a sensor that tells the seat, or news, brings it; the crew that mends it walks the run and
    looks, and the wait reason names no column until then.
  - **Telling.** New event kinds, added at the end: one for each piece of news told that no line of
    today's says, each carrying how long it was carried in the value, as `SightingLine` does. A
    homecoming's lines are stamped with the Stake it reported at.
- **Builds, in the gateway:**
  - **Private lines wait for the machine that knows.** In `absorb_events`, a private line whose machine
    is out of touch (`own.rs`'s `asset_out`) is held under it, its place and names as they were, and
    published when that machine is in touch again, with `seen_ms` its own time. The machine is the
    line's subject for most kinds (a killing shot's is the firer). It is **not** for `attack_ended` and
    `charge_lost`, whose subject is the Attack Stake, which may be in touch while its force is not: for
    those the sim names the unit that knows in a new field of the bus's `Event`, which is neither
    hashed nor saved, and any living member of the force brings the line home. A unit that falls out of
    touch takes its lines with it: a scout that dies tells nothing (item 337 (2)). A held line of a unit still out at the Lull is kept across it, as `units_out`
    counts that unit still unreported, so the queue is in the save. A cut-off or fallen Stake's lines
    are told when it reports or its fall is told, and at the latest in the Lull, when the seat knows
    its own. Room is stated and drops are counted (decided).
  - Which kinds: every private kind that names a machine or a Stake of the seat's; not `$` and `kW`,
    and not the commander's lines, which is live. The table is written out kind by kind, so a new kind
    cannot miss it.
  - A structure raised and ruined on one tick out of touch is counted when it is told (item 368 (7)).
  - A find by a cut-off group's Stake no longer says a Survey scout found it (item 363 (8)).
  - `Event.told_at` (18), the place of the Stake a late line was told at, and one caption for each
    homecoming rather than one a sighting.
- **Does not build:** the scouts' explored cells, which `survey.rs`'s comment gives to this lane: they
  go with the seat's seen cells in `sense1c-ground`, one store and not two (decided).
- **Needs:** steps 1 and 2.
- **Acceptance** (`crates/sim/tests/tamper.rs` and `picture.rs`; `crates/gateway/tests/news.rs`):
  - `a_hand_only_a_scout_saw_marks_the_stake_when_the_scout_is_home`;
  - `a_hand_from_before_the_last_scan_makes_no_mark`;
  - `a_cut_nobody_saw_names_no_column_until_the_crew_does`;
  - `news_past_its_room_drops_the_oldest_and_counts_it`;
  - `a_join_tells_what_a_cut_off_group_saw`;
  - `the_news_round_trips_and_is_hashed`, and a restore that is ragged or over its room is refused;
  - `a_killing_shot_out_of_touch_is_told_when_its_machine_is`;
  - `an_attack_that_ended_afar_is_told_when_the_force_is_home`, its Stake cabled to the core throughout;
  - `a_unit_that_falls_out_of_touch_tells_none_of_its_lines`;
  - `a_held_line_survives_a_save`;
  - `every_private_kind_is_placed`, which fails on an event kind the table does not name;
  - `a_homecoming_is_one_caption_and_names_its_stake`.
- **Re-blessed:** the chains named above, save goldens, feed and recap goldens with their Godot copies.
- **Contract PR:** yes: snapshot 31, tag 34, event kinds, save format 17 (16 still loads, with no held
  line), wire field. The main session edits AGENTS.md section 5's save sentence.
- **PLACEHOLDERs:** the room for held lines a seat — owner, at S4's stage demo; `news_room` is measured
  and its marker re-dated. **Asks:** none.
- **Risk:** the largest pull request of the wave. If its diff proves too big to review, it splits at
  the crate line, the sim first; the gateway half then needs the sim's merged, and run 3 waits.

### `sense4-own` — client: your own out of touch, and the test switch

- **Branch:** `feat/client-sense4-own`. Run 2, step 4. Everything it draws is sent today.
- **Reviews:** two; the client's decoders and `client-pieces.md`. Lenses: thin client (AGENTS.md
  section 3 rule 4); true to the brief and items 359 and 366.
- **Chain:** no.
- **Owns:** `crates/client-gdext` and `godot/`, whole but for the Godot copies of goldens and
  `tests/fixtures.rs`; `client-pieces.md`; `SHOTS` and its new goldens.
- **Builds:** `view.rs` decodes `last_report_age_ms`, its step, `unreported`, and the two switch
  flags, refusing a shape no gateway sends. The vista draws an own thing out of touch at its last
  report, ash settling by step, with its words; a cut-off Stake keeps its glow. A key asks the
  gateway for `set_unreported_view`, offered only where the view says there is a switch; the banner
  and the dashed outline follow what the next view says, never the key. A drawing table holds what
  each step looks like. `unlock.rs`'s header names the request and its scan is unchanged.
- **Does not build:** other seats' contacts (`sense4-seen`).
- **Needs:** step 2.
- **Acceptance:** `client_check.gd`'s `_check_own_out_of_touch` and `_check_the_test_switch` (no key
  without the flag; banner from the view and not the click); `view.rs` unit tests for each refused
  shape; `no_arithmetic.rs` and `unlock.rs` unchanged in what they scan; two shots; `watch_check.gd`
  run by hand.
- **Contract PR:** yes: `client-pieces.md` and `SHOTS`. **Package:** yes. **Bumps:** none.
- **PLACEHOLDERs:** the ash colours a step — owner, at S6. **Asks:** question 1 (parts 2, 3 and 5).

### `sense1c-ground` — `crates/sim`: a seat's own ground

- **Branch:** `feat/sim-sense1c-ground`. Run 3, step 5.
- **Reviews:** two; the state hash and the snapshot. Lenses: determinism, rooms and the fourth place
  (AGENTS.md section 4.8); true to `sensing.md` section 5, and cost.
- **The determinism chain moves:** yes, from the first tick the ground differs from the generated map.
- **Owns:** `crates/sim`, whole, with a new `ground.rs`; the chains; the hand-built snapshots in the
  gateway's tests; the save goldens.
- **Builds:**
  - **A ground for each seat**: a column's height, its top's material, a wall's footing and owner;
    each vent's and seam's openness; each 16-column cell, whether ever seen. It starts as the
    generated map and is saved as its difference from it. It is hashed by cluster, and every write
    marks its cluster, as a voxel write marks its chunk.
  - **Learning it.** The world keeps, derived and rebuilt on restore, the columns where each seat's
    ground differs from the true one. A sensor is asked only about those, the seats taking turns. What
    a sensor sees goes to its holder: the seat's queue; a unit's list (`unit_ground_room`), told on
    its report; a group's (`group_ground_room`), told on a join.
  - **The queue**, hashed and saved, oldest first and seats in turn, `ground_clusters_per_tick` a tick
    for all seats together. A cluster's heights change as one.
  - **Seen cells.** Any sensor marks a cell by one line to its middle. A unit carries the cells it
    saw, and a scout those it explored, so `ExploredTable` is written when the scout reports and not
    where it stands; `area_surveyed` follows.
  - Reads for later lanes: `World::ground_of(seat)`, its columns, features and seen cells.
- **Does not build:** any walk, estimate or drawing by it. Nothing acts on it yet but Survey's cells.
- **Needs:** step 3.
- **Acceptance** (`crates/sim/tests/ground.rs`, new):
  - `a_crater_nobody_saw_changes_no_seats_ground`;
  - `a_crater_a_scout_saw_is_told_when_it_is_home`;
  - `no_more_than_the_rows_clusters_change_in_a_tick`, and `the_oldest_news_goes_first_and_the_seats_take_turns`;
  - `a_cell_is_seen_by_one_line_to_its_middle`;
  - `a_scouts_explored_cells_reach_its_seat_with_its_report`;
  - `a_buried_vent_stays_open_to_a_seat_that_has_not_looked`;
  - `the_ground_round_trips_and_every_write_marks_its_cluster`, whose must-trip twin skips the mark;
  - ragged and over-room restores are refused; `allocations.rs`'s guard knows every new vector.
- **Cost:** under a megabyte a seat (`sensing.md` section 5). Finding the differing columns has never
  been timed; this lane times it in `crates/bench` and records it. Heavier load since M5: 15.4 ms p99
  and 6.2 mean, uncertified, against bars of 25 and 12.5.
- **Contract PR:** yes: snapshot 32, tag 35. **PLACEHOLDERs:** the two ground rooms, measured and
  re-dated. **Asks:** none.
- **Risk:** the differing set grows all match. The turns bound a tick's work, not how late news of
  ground may be; the lane prints the longest wait it saw.

### `sense4-seen` — client: last sightings, unconfirmed contacts, marked buildings

- **Branch:** `feat/client-sense4-seen`. Run 3, step 6. Reviews, chain, owned area, package and
  contract as `sense4-own`.
- **Builds:** `view.rs` decodes `remembered` and `age_step`. The vista draws each in its owner's
  colour, its kind's own shape as an outline, ash filling it by step to a floor, with "Raider, seen
  3:40" in a Push and "last seen 2 min ago" in a Lull (the words from the ages sent, by `strings.gd`).
  An unconfirmed one is hollow with its tag in words, in place of the shared "?". A marked building or
  Stake gets the mark line a unit has. The editor's `_draw_memories` draws the same look and keeps its
  clicks, which compose from `known_guns` and `known_stakes` as now; a contact both lists name is
  drawn once.
- **Needs:** steps 2 and 4.
- **Acceptance:** `client_check.gd`'s `_check_last_sightings` (a step changes the look, age alone
  removes nothing, one drawing a handle) and `_check_a_marked_building`; decoder unit tests; two shots.
- **PLACEHOLDERs:** none new beyond the table's. **Asks:** question 1 (parts 2 to 4).

### `sense1c-walk` — `crates/sim` and the gateway's routes: a seat walks by its own ground

- **Branch:** `feat/sim-sense1c-walk`. Run 4, step 7.
- **Reviews:** two; the tick loop and pathing. Lenses: determinism and cost; no dry runs and the
  gateway's use of the lent scratch.
- **The determinism chain moves:** yes: routes change with the fog price from the first repath.
- **Owns:** `crates/sim`, whole; gateway `src/{host,routes}.rs`, `tests/planning_scratch.rs`, and the
  hand-built snapshots if a column is added; `crates/bench`; the pins; `no-dry-runs.md`'s sentences
  on the hosted world's graph.
- **Builds:**
  - **A graph a seat.** `World` holds `Surface` and `Clusters` for each seat over its own ground, made
    once and copied, mended in `settle_graph` with the cluster the queue just told, and rebuilt on
    restore. No graph of the true ground is kept; its heights are, and every step is held to them.
  - Every caller of `clusters().connected` and of a route takes the graph of the seat that asks:
    `router.rs`, `attack.rs`, `mining.rs`, `survey.rs`, `world/site.rs`, `interpreter/exec.rs`. None
    is left on a default seat: the read takes a seat as an argument.
  - **The fog price** (`locomotion.fog_cost_*`) on columns in cells never seen, in route search and in
    the estimate, through the `Fog` mask `route.rs` already reads. It steers and slows nobody.
    `RouteAdapter` lends the asking seat's graph and mask, so `estimate_route` and the units agree.
  - **An interim until `sense1c-met`:** a step the true heights refuse writes the columns it read into
    the seat's ground at once, and the unit repaths. It tells the seat by no wire, is named so in the
    code, and that lane removes it. It keeps `main` playable between the two.
- **Does not build:** learning by unit, shut-in, the breach (`sense1c-met`); rule A and liveness
  (`sense1c-reads`).
- **Needs:** step 5.
- **Acceptance** (`crates/sim/tests/ground.rs`, `pathing.rs`; `crates/gateway/tests/planning_scratch.rs`):
  - `a_unit_walks_to_a_wall_its_seat_never_saw`, where today it walks round it;
  - `two_seats_walk_the_same_ground_by_different_ways`;
  - `a_route_goes_round_ground_never_seen_where_it_is_cheaper`, and `nobody_walks_slower_over_it`;
  - `the_estimate_and_the_units_route_agree_over_unseen_ground`;
  - `a_restore_builds_each_seats_graph_again_and_the_chain_holds`;
  - `no_step_is_taken_the_true_ground_refuses`.
- **Cost, measured already** (item 348; `sensing.md` section 5): 33 MB a graph a seat; 0.14 s to build
  each on a restore; a mend 0.9 ms inside a cluster (p99 1.0) and 2.7 over a border (p99 4.4). Repath
  bar 5 ms, estimate bar 1 ms, certified at 0.91 and 0.49. The lane runs `g3-budget` and `p1-budget`
  before review and says whether the certified runs should be made again.
- **Written fallback** (`sensing.md` section 5): if the tick or the repath bar breaks, units walk the
  true ground and only what is shown and estimated uses the seat's. The graphs stay; the caller's
  choice of graph is one function, so taking it is one change. Then `sense1c-met` is not built.
- **Contract PR:** yes: the tick loop; the snapshot only if a column is needed. **PLACEHOLDERs:**
  none. **Asks:** none.
- **Risk:** memory in a three-seat match rises by two graphs, about 66 MB from the figure above.

### `sense2-ground` — wire and the gateway's view: the ground as the seat last knew it

- **Branch:** `feat/proto-sense2-ground`. Run 4, step 8.
- **Reviews:** two; the fog filter and the wire. Lenses: secrecy by inclusion; the wire and its size.
- **Chain:** no.
- **Owns:** `gateway.proto`; gateway `src/viewfeed.rs`, `src/surface/watch.rs`, `tests/view.rs`,
  `tests/outgoing.rs`; view goldens and their Godot copies.
- **Builds:**
  - **Last seen, not generated.** Today `entitled_bytes` sends a changed column's current bytes while
    the seat sees it and the **generated** ones otherwise, so a crater closes again on screen when its
    scout walks on. A column out of sight is now composed from the seat's ground: the generated column
    cut or filled to the believed height, topped with the believed material, a wall from its footing.
    It never reads a current byte for a column the seat does not see now. The seat's own walls and
    cables stay as items 361 (3) and 288 have them.
  - **`GetViewResponse.seen_cells` (9)**: the map's cells, one byte each, with its width; on the
    completing page. A viewer with no fog, or whose fog has lifted, gets every cell seen.
  - The test switch's own feed draws the ground of every sensor of the seat's own, as now, over it.
  - `viewfeed.rs`'s terrain-fog `PLACEHOLDER` is discharged.
- **Needs:** steps 2, 3 and 5.
- **Acceptance** (`crates/gateway/tests/view.rs`):
  - `a_crater_seen_and_left_stays_drawn`, which fails today;
  - `a_second_blast_nobody_saw_sends_no_chunk`;
  - `a_column_out_of_sight_is_never_read_from_the_world`, by changing the world under it and comparing
    the bytes;
  - `the_seen_cells_are_the_maps_and_no_more`, and `a_lifted_fog_is_sent_as_every_cell_seen`;
  - `a_resumed_view_draws_the_same_ground`, since the ground is the sim's and saved.
- **Contract PR:** yes, additive wire. **Bumps:** none. **PLACEHOLDERs:** none new. **Asks:** none.
  The brief's option 3 for question 1 ("watched now") would need a second field; it is not built.

### `sense4-news` — client: news arriving, the camera, the narrator, the ear

- **Branch:** `feat/client-sense4-news`. Run 4, step 9. Reviews, chain, owned area, package and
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

### `sense1c-met` — `crates/sim`: a unit meets what it did not expect

- **Branch:** `feat/sim-sense1c-met`. Run 5, step 10.
- **Reviews:** two; determinism and the snapshot. Lenses: no walk is asked for ever without something
  new; true to `sensing.md` sections 4.1 and 5.
- **The determinism chain moves:** only where a unit meets unseen ground; named per scenario.
- **Owns:** `crates/sim`, whole; the chains; the pins; the hand-built snapshots in the gateway's tests.
- **Builds:**
  - The interim of `sense1c-walk` goes. A refused step teaches **the unit**, in its own list, the
    columns the step read and every differing column in its sight. It searches its cluster and the
    eight round it, over its seat's ground with those laid on it, `surprise_searches_per_tick` a tick
    in repath order. Finding none, it closes that border and asks for a route without it.
  - **Shut in**: it stands, tries again when it learns a column, and after `shut_in_wait_ms` opens its
    borders and forgets what it cannot now see. A raid or a scout shut in goes home. The commander is a
    unit here; its step fails with words that say its seat knows of no way.
  - A unit leaving a cut-off group is handed the group's ground list. At a Stake it tells what it
    learnt, and forgets it.
  - **The breach** (`sensing.md` section 4.1): a Stake's mortars shell a wall where their group knows it
    to stand, and never one it has not been told of; a force takes its charge at the start; one that
    meets a wall nobody knew looks for a way round and otherwise goes home and says so.
  - Learnt columns, closed borders and the wait are hashed and saved, in stated rooms.
- **Needs:** step 7.
- **Acceptance** (`crates/sim/tests/ground.rs`, `attack.rs`):
  - `a_unit_learns_the_wall_it_bumps_into_and_its_seat_does_not`;
  - `the_seat_learns_it_when_the_unit_is_home`;
  - `a_second_raid_from_a_cut_off_stake_does_not_walk_to_the_same_wall`;
  - `a_unit_shut_in_asks_again_only_on_something_new_or_after_its_wait`, by counting searches;
  - `no_more_than_the_rows_searches_run_in_a_tick`;
  - `a_wall_its_group_never_saw_is_not_shelled`;
  - `a_raid_shut_in_goes_home_and_says_so`;
  - round trip, hashing and refused restores.
- **Cost:** a search over nine clusters is 1.7 ms (p99 2.6; item 348), at most one a tick. How often
  steps are refused has never been measured; the lane measures it over the nightly seeds before it
  keeps the row at 1.
- **Contract PR:** yes: the next snapshot version and tag. **PLACEHOLDERs:** the search row, the wait
  and `unit_ground_room`, measured and re-dated. **Asks:** none.
- **Risk:** some raids that breach today will go home instead. The design says so; Easy's band is
  recorded, not chased.

### `sense2b` — `crates/verifier`: the ground of a raised gun

- **Branch:** `feat/verifier-sense2b`. Run 5, step 11.
- **Reviews:** two; the Ledger's report format and the gateway's scope. Lenses: false warnings; no
  ranking and no dry run.
- **Chain:** no.
- **Owns:** `crates/verifier`, whole; gateway `src/surface.rs`'s `verifier_scope`; the template
  `library/raid_an_enemy_beacon.jsonc`; the report goldens and those that hold the template's text,
  but no operator-output pin, which `sense1c-met` holds in this run: the text changes and the playbook
  under it does not.
- **Builds:** the scope carries, for each feature, the height its seat believes it stands at (from
  `World::ground_of`), so `W0723` reads a gun raised `on` a feature, the hole `sensing.rs` names
  (item 369 (8)). In `arc.rs`, one list of the seat's guns as the file leaves them (standing, less
  recycled, plus raised, one raised in place of a recycled one among them) is what `W0710` to `W0713`,
  `W0715` and `W0513` all read, so the five cannot differ again. The template
  `raid_an_enemy_beacon` says its raid picks from what its Stake was told.
- **Needs:** steps 5 and 7.
- **Acceptance** (`crates/verifier/tests/`): a case for `W0723` on a gun raised on a vent behind a
  wall, and none where the wall is low; a case for each of the six codes with a gun raised in place of
  a recycled one; and `a_buried_vents_height_is_the_seats_not_the_worlds` in the gateway's tests.
- **Bumps:** `VERIFIER_VERSION` `0.1.0-s4.20`; the report domain only if the report's shape moves. Every
  `report_hash` moves, and a save stamped by the version before does not resume. **Package:** yes, for
  `library/`.
- **PLACEHOLDERs:** none. **Asks:** none.

### `sense4-ground` — client: ground never seen, under the ash

- **Branch:** `feat/client-sense4-ground`. Run 5, step 12. Reviews, chain, owned area, package and
  contract as `sense4-own`.
- **Builds:** `view.rs` decodes `seen_cells` and refuses, with a typed error, a size that is not the
  map's cells. One decal carries it, drained towards ash and darker, filtered so its edges are soft;
  markers are on a layer it skips; slow motes hang over it, seeded and fixed in a shot. A cell newly
  seen clears over about a second. Nothing in the client says fog: "unseen" and "veil" (`unlock.rs`).
- **Needs:** steps 8 and 9.
- **Acceptance:** `view.rs`'s `a_seen_cell_list_of_another_size_is_refused`; `client_check.gd`'s
  `_check_the_veil` (a seen cell is clear, one never seen is not, a full list clears all); the vista
  shot re-blessed with its reason, and one of a map half seen. No mesher golden moves.
- **PLACEHOLDERs:** the veil's drain and darkening — owner, at S6. **Asks:** question 1 (part 1).

### `sense1c-reads` — `crates/sim` and `crates/gateway`: nearest, vents and reach as the seat knows them

- **Branch:** `feat/sim-sense1c-reads`. Run 6, step 13.
- **Reviews:** two; the sim and what a seat is told. Lenses: the sim and the gateway answer alike;
  secrecy.
- **The determinism chain moves:** where a "nearest" is chosen; named per scenario.
- **Owns:** `crates/sim`, whole; gateway `src/{targeting,routes,strings}.rs`,
  `src/surface/{planning,knowledge}.rs`, `src/surface.rs`; verifier `src/lint.rs` and `strings.rs`;
  the pins; `targeting.md`, `study.md` sections 3.4 and 3.7, `holdfast.md` sections 8, 11 and 18, the
  spec's passages, and `no-dry-runs.md`'s "unfogged" sentence.
- **Builds:**
  - **Rule A.** `targeting.rs`'s `Ranker` ranks by the soonest walk over the asking seat's graph, fog
    price included, to a place the seat knows of, ties as `targeting.md` has them. The interpreter,
    `resolve_refs` and `estimate_route` call the one ranker. The verifier still never ranks.
  - **Liveness from the seat's ground** (item 361 (6)): the interpreter's bindings, `get_map_summary`,
    `resolve_refs` and the Ledger's features read the seat's openness of a vent or seam, never the
    voxels. A machine standing at one still works by what it finds there.
  - `travel_ms` and `reachable` in `get_map_summary`, and every refusal's words, say what the seat
    **knows of**: "you know of no way", never "there is no way".
- **Needs:** steps 7, 10 and 11.
- **Acceptance** (`crates/sim/tests/{nearest,targeting}.rs`, `crates/gateway/tests/targeting.rs`):
  - `nearest_is_the_soonest_walk_and_not_the_shortest_line`;
  - `the_sim_and_resolve_refs_pick_the_same_over_unseen_ground`;
  - `a_vent_buried_unseen_is_still_open_to_its_seat`, in the sim, the map summary and the Ledger;
  - `a_seat_that_looked_is_told_it_is_buried`;
  - `no_answer_says_there_is_no_way`, over the string table.
- **Cost:** a ranking prices more walks than a line does. The estimate's bar is 1 ms, certified at 0.49;
  the lane runs `p3-budget` and `p1-budget` and prices candidates in one search from the asker where it
  can.
- **Contract PR:** the design text. **Bumps:** none expected. **PLACEHOLDERs:** none. **Asks:** none.
- **Risk:** Easy's own choice of features reads these answers, so its play moves; named, not tuned.

### `sense1d` — every layer: the Sensor Spire

- **Branch:** `feat/sim-sense1d`. Run 7, step 14. No Sensor Spire exists in the code today, so this is a
  contract lane through every layer, not the sim lane `sensing.md` called it. It follows the
  Resonance Spire's path, file by file. No lane runs beside it.
- **Reviews:** two; `proto/**`, `rules/**` and the snapshot. Lenses: the contracts; the rulings and what
  the pulse tells.
- **The determinism chain moves:** the rules hash moves; a chain without a Spire should not, since the
  new blocks write nothing while empty.
- **Owns:** `proto/gp/v1/{playbook,rules}.proto`, `rules/`, `crates/{proto,sim,verifier,gateway,plan-core}`,
  whole; `crates/operator/tests/scripted.rs`'s unknown-licence case, which uses `sensor_spire` as a
  name nobody knows and needs another; `crates/gamectl/src/tally/study.rs`; the vocabulary goldens and
  Godot copies; the pins.
- **Builds:**
  - **Contract.** `Licence` `SENSOR_SPIRE = 8`; `StructureKind::SensorSpire`, id 10; a structure row and
    rows for its build time, its pulse's radius and its pulse's period; two event kinds, the licence's
    being the one there is and the pulse's new.
  - **The licence.** When a Stake or a licensed building of a seat falls to an enemy **unit**, and
    neither the seat nor the fallen thing's group had been told of that unit within
    `verifier.reach_memory_ms`, a hashed flag is set for the seat; `licence::settle` awards it at the
    settlement and clears the flag. A wall, a unit or a drone lost never counts, nor a gun's or a
    mortar's kill. The test is asked on the tick of the fall, before the pictures are parted.
  - **The Spire.** `spire::queued_kind` takes its blueprint id; it is priced, placed, fabricated,
    ruined and recycled as the Resonance Spire is. One a Stake, refused as `spire_present` for its own
    kind, so a Stake may hold one of each.
  - **The pulse.** While it stands, finished, at a lit Stake, it pulses each period by itself. A pulse
    asks the radius alone, no line: every enemy unit, Stake and structure in it is a look, and the
    ground in it is told, to **its own Stake's group**, with that Stake's word. A cut-off Spire
    therefore tells its seat nothing until it is joined or visited. An enemy with the Spire in sight
    sees the pulse and learns nothing else.
  - The verifier's blueprint, arc, projection and licence readings (`E0507`), the gateway's names,
    look, titles and lines, plan-core's vocabulary.
- **Does not build:** the operator's play; the client's drawing; radio carrying its looks (M8).
- **Needs:** steps 1, 5 and 13.
- **Acceptance** (`crates/sim/tests/{licence,sensor_spire}.rs`, the second new):
  - `a_stake_lost_to_a_raid_nobody_told_of_earns_the_spire`;
  - `a_scout_that_saw_the_raid_and_had_not_come_home_was_no_warning`;
  - `a_told_raid_a_wall_and_a_gun_earn_nothing`;
  - `a_pulse_sees_over_a_ridge_and_not_past_its_radius`;
  - `a_pulse_tells_its_own_group_and_no_other`;
  - `a_raw_stakes_pulse_is_unconfirmed`;
  - `a_dark_stakes_spire_does_not_pulse`;
  - the round trip; a verifier case without its licence; `a_pulse_is_seen_by_who_sees_the_spire` in the
    gateway.
- **Bumps:** rules revision 23, the next snapshot version and tag, `VERIFIER_VERSION` `0.1.0-s4.21`.
  **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's stage demo: its cost, HP, draw and build time, starting at the
  Resonance Spire's own rows; its radius, 48, twice the base sphere; its period, 60 s. The last two are
  proposals and measured on nothing.
- **Asks:** question 2.
- **Risk:** a pulse is a lump of looks and ground on one tick. The ground goes through the queue; the
  looks are bounded by the group's room; the lane times both.

### `sense3-spire` — `proto/gp/v1/doctrine.proto` and `crates/operator`: the Spire as a play

- **Branch:** `feat/operator-sense3-spire`. Run 8, step 15. A lane of its own though it is small: it is a
  wire contract with its own reviewers, and `sense1d` is big enough.
- **Reviews:** two; `proto/**`. Lenses: the schema and its one check; no play changes.
- **Chain:** no.
- **Owns:** `doctrine.proto` and its generated files; `crates/proto/src/doctrine.rs`; `crates/operator`,
  whole; plan-core's `doctrine.rs` words; the pins.
- **Builds:** a play that raises the Sensor Spire at the core, beside `raise_spire`, and the licence as a
  reading; one card a doctrine at most, by the schema's one check. `compose.rs`'s `spire` and
  `spire_step` take which Spire, and `Situation` tells the two apart, so a standing Resonance Spire
  never stops the other. **No shipped doctrine holds it** (question 3).
- **Needs:** step 14.
- **Acceptance:** `crates/proto/tests/doctrine.rs` round trip and a refused second card;
  `crates/operator/tests/scripted.rs`'s `a_doctrine_with_the_card_raises_the_sensor_spire` and
  `one_spire_does_not_stop_the_other`; `easy_and_the_library_play_as_before`, by the result goldens not
  moving.
- **PLACEHOLDERs:** none. **Asks:** question 3.

### `sense4-spire` — client: the Spire and its pulse

- **Branch:** `feat/client-sense4-spire`. Run 8, step 16. Reviews, chain, owned area, package and
  contract as `sense4-own`.
- **Builds:** the Spire's look from the gateway's `look`; a column of light and a ring going out on the
  pulse's line, as wide as the reach the gateway sends; its row in the editor's structure list from
  the vocabulary; its sound, one recipe. The client never says "reveal" (`unlock.rs`'s scan refuses the
  word): it says "pulse".
- **Needs:** steps 12 and 14.
- **Acceptance:** `client_check.gd`'s `_check_the_pulse` (drawn only on the line, at the Spire, and
  gone after); `geometry_paths.rs`; one shot.
- **PLACEHOLDERs:** its colours and times — owner, at S6. **Asks:** question 2, whose answer changes
  what is sent and not what is drawn.

## 4. When the wave closes

- The main session asks for certified runs of G3′-real and the authoring budgets on the owner's
  machine after `sense1c-reads`: the last certified figures predate line of sight, the pictures and
  the seats' graphs.
- `sensing.md` section 8's **Text that changes** list is checked line by line, and its header, which
  still says nothing is built, is rewritten to say what is.
- What M7 leaves for M8: `sense5`; radio carrying looks and news; the Spire's looks as messages under
  mast cover.
