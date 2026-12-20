<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M7's second wave: the lanes after `sense1b` part one

This is the plan for the next wave of S4's seventh milestone, M7 (`s4-plan.md` section 8.9; the design
is `sensing.md`). It starts from `main` once `sense1b` part one (decisions-log item 357) has merged, and
runs as four agents at once (AGENTS.md section 6), each in its own worktree, through
`.claude/workflows/wave-lanes.js`. Every rule here is cited to the decisions log or a design note; the
main session's own calls are marked **decided; the owner can veto**. The AI reviews of this plan are
not independent review.

## 1. Goal

When this wave has merged, a seat is shown only what it has been told (`sense2`), a report carries its
word and both its times (`sense1b2` part one, `sense2` part two), marks name places and kin is known on
the network (`sense1b2` part two), the Ledger reads the seat's picture as the machines will (`sense2a`),
and Easy plays under fog without growing stronger (`sense3`; the owner's "relax on the meta gameplay"
holds). The Push view is the owner's answer of item 359 (1): what has been told, with a host-only test
switch for the other way.

Not in this wave, and next for the sim once `sense1b2` part two has merged: **`sense1b3`**, carried news
(the hand seen, the cut and the thing lost of `sensing.md` section 7, which `news_room` loads and nothing
yet reads) and "seen gone" for every machine (item 351 (6); today only Survey and Attack strike off).
Until it lands, a recap line whose only witness is a field unit or a cut-off group is not told: correct
by the rules, and said in `sense2` part one's pull request. Then `sense1c` (the seat's ground and the fog
price), `sense1d` and `sense4` (the client), as `sensing.md` section 8 lists them.

## 2. Order of merging, and the shared files

The four lanes can run as four agents at once, but they cannot all merge at once. Each lane except `sense2a` is now two pull requests from the same agent, and the seven merges must land in this order:

| Step | Pull request | Waits for |
|---|---|---|
| 1 | `sense2` part one | nothing |
| 2 | `sense1b2` part one (a report's word) | nothing |
| 3 | `sense3` part one (scouts card) | step 1 |
| 4 | `sense2` part two (wire) | step 2 |
| 5 | `sense1b2` part two (marks and kin) | step 4, for the gateway's `strings.rs` |
| 6 | `sense2a` | steps 1, 2, 4 and 5 |
| 7 | `sense3` part two | step 4 |

A lane whose Needs have merged may land ahead of plan. The later lane then takes `main` by a signed merge and re-blesses.

**Shared files.** Each is edited by its later lane only after the earlier one has merged.

| File or area | Lanes, in edit order |
|---|---|
| `crates/sim/src/sight.rs` | `sense2` part one, then `sense1b2` (which needs only reads from it) |
| gateway `surface/watch.rs` | `sense2` part one, then `sense1b2` part two (mark lookup) |
| gateway `surface/knowledge.rs` | `sense2` part one, then part two, then `sense2a` (`verifier_sightings`) |
| gateway `surface.rs` | `sense2` part one, then `sense2a` (`verifier_scope`) |
| gateway `strings.rs` | `sense2` part two, then `sense1b2` part two |
| verifier `catalogue.rs`, `strings.rs`, `arc.rs`, `lib.rs` (`VERIFIER_VERSION`) | `sense1b2` part two (`s4.18`), then `sense2a` (`s4.19`) |
| operator `price.rs` | `sense1b2` part two's forced arm, then `sense3` |
| `bench/src/quick.rs` | `sense1b2` part two, then `sense2a` |
| Golden areas: `tests/golden/verifier/**`, `scenarios/{nightly,arena}-result`, the gateway's verify and save goldens, wizard reports, vocabulary and its Godot copy, `gamectl docs` | every lane, re-blessed by each later lane after taking `main` |
| `SNAPSHOT_VERSION` (29, 30), rules revision 22, `SAVE_FORMAT_VERSION` 16 | each held by only one lane, so no clash |
| `docs/design/sensing.md` | each lane edits only its own sections, landed in merge order |
| `decisions-log.md` and `CHANGELOG.md` | the main session only |

## 3. The lanes

### `sense1b2`: `crates/sim` + `proto/gp/v1/playbook.proto` + `rules/**`: a report's word, then marks as places and kin on the network

- **Two pull requests from one agent, landed one after the other.** Part one carries a report's word and the extra facts `sense2` part two and `sense2a` need. Part two carries marks and kin. The split follows `sense1a`'s two parts (item 353) (decided; the owner can veto). **Branches:** `feat/sim-sense1b2-word`, then `feat/sim-sense1b2-marks`. **Reviews:** two each, set by `crates/sim/**` and determinism code, and in part two also `proto/**` and `rules/**`. Lenses: the sim and determinism; the contracts and the rulings.
- **Owns:** all of `crates/sim`. The one exception is `src/sight.rs`'s `Sight` impl and `World::sight`, which belong to `sense2` part one until it merges (merge order step 1). It also owns the sim tests and the scenario chains it moves. Part two adds `proto/gp/v1/playbook.proto`, `rules.proto` (comments only), the generated prost tree, `rules/rules.v1.json` and `rules/README.md`.
- **Named places, part two only.** Each covers just the match arm, or the words, that the new `Reading`, `Licence` and refusal force:
  - `crates/verifier/src/{catalogue,strings,structure,enums,arc,lib}.rs` (`lib.rs` for `VERIFIER_VERSION` alone) and `tests/plan_error_table/mod.rs`;
  - `crates/gateway/src/{strings,targeting,probation}.rs`, `surface/plan_words.rs`, and `surface/watch.rs`'s mark lookup (line 1103);
  - `crates/plan-core/src/{strings,vocabulary,render,shape,doctrine}.rs`, and `crates/proto/src/doctrine.rs`;
  - `crates/operator/src/price.rs`, `crates/gamectl/src/tally/study.rs`, `crates/bench/src/{quick,kinds}.rs`;
  - any other file the compiler names, said in the PR.
  - Part two edits none of these files before the lane that owns it has merged (see the merge order in NOTES).
- **Builds, part one: a report's word** (`sensing.md` 3.2, 3.3 and 7):
  - **The flag.** `picture::Look` and `SightingTable` gain `unconfirmed`. A look is unconfirmed when the sensor that took it stood at a Stake whose grade in force was below Vouched, or at a Stake in doubt (ruled, item 337 (2); `study.md` 3.7; `holdfast.md` 8). A unit's own look is always confirmed, whatever the grade of the Stake it reports to. A handed look keeps its word (`sensing.md` 3.2). The flag is no bar to a mandate, and no gun reads the picture (3.3).
  - **The trusted look kept.** The last trusted look of a contact (its place, its seen tick and its told tick) is kept in the same row beside a newer unconfirmed one, so no room changes and a doubtful word never takes away a trusted one (3.3; item 342 (4)). Merges, reports and the commander's telling keep both looks, each by fresher-wins.
  - **When a unit went out, and where it was last heard of.** `Pictures` gains, for each unit row, the tick it last stood at a standing Stake of its seat and the place it stood at then. They are hashed and saved. The briefing's "how many and since when" reads the tick (3.2), and the Push view draws a unit out of touch at that place with that age (item 359 (1)) (decided).
  - **A cut-off Stake's last report.** Each group not joined to the core keeps the tick it was cut off, hashed and saved, so the Push view can draw a cut-off Stake with the age of its last report (item 359 (1)) (decided).
  - **The seen tick on a homecoming line.** `EnemyBeaconFound` and `SightingRefreshed` carry the time from a look's seeing to its telling, in value bits that every older value holds at zero. This is the event vocabulary's additive rule (AGENTS.md §5; items 135 and 248), so the recap can give both times (section 7).
  - **An order brings what it names** (3.2). `World::set_attack_settings` writes into the Stake's group the commander's look of a target it names: a handle, or a named commander, with its place and seen tick.
  - The sim exposes `SightingTable::unconfirmed()`, the trusted columns and the out-since column, for `sense2` part two to read.
  - `SNAPSHOT_VERSION` 28 to 29. Each new column is hashed as a block after its table's rows (item 136). A ragged restore is refused with a typed `SnapshotError`.
- **Builds, part two: marks and kin** (`sensing.md` 4.1):
  - **A mark names a place.** `MarkRow.unit` becomes `contact`, an `AssetId` raw, and the row gains `at`, `top` and the marking machine.
    - `post` and `mark_pass` move `at` with the contact while the marker's eyes see it (`World::sensor_sees`). Once they don't, the mark stays where the contact was last seen.
    - `lapse` no longer reads the contact's true life. A mark lapses `mark_ms` after it was last marked, or at once when its marker sees a marked structure's place empty (item 351 (6), applied to marks; decided).
    - `sees_marked` drops the mortar's seat gate (item 354 (2); `combat.rs` line 873). A mortar takes a mark whose place lies in its reach and aims at that place (ruled, item 337 (3)). Every other gun takes a mark only where its own eyes see the contact. `MARKS_PER_SEAT` is unchanged.
  - **`structure_in_sight`** (`Reading` 9).
    - It is true while a standing enemy structure or Stake is inside the machine's own eyes, all round, nearest first, ties to the lowest id. It needs Commissioned.
    - Its only action is `mark`. Firing on it is refused by `rote::Card::acts_on_a_structure`: `PlanError::ActsOnAStructure`, `E0532` at the Structure stage, with `RoteRefusal` and `LayoutMachine` arms as item 342 (3) did for `E0531`. Its Fix makes the card a mark card.
    - A structure's mark is the mortar's alone (decided; see Asks).
  - **Kin on the network** (`study.md` 3.1 and 3.9).
    - `Licence::KIN_NETWORK = 7` becomes `KIN_STEPS`' second step. `study.kin_thresholds` becomes `[7200, 14400]`, in rules revision 22.
    - The friend tests change. `shot_allowed`, `own_in_blast` and, decided, `rank`'s `FurthestFromOwn` spare the friends the gun's own eyes see and the seat's buildings, by their true places, in place of every friend (`sensing.md` 4.1; item 354 (5)). With `KIN_NETWORK` they also spare a tagged unit that a sensor of a Stake on the gun's network sees now (`holdfast.md` 8: on the roll, Vouched in force, whole cable).
    - The friend test is asked only inside the shot and stored nowhere (item 342 (1)).
    - The Keybearer is still spared by its true place (items 300 and 301).
  - `SNAPSHOT_VERSION` 29 to 30, for the mark columns.
- **Implements:** items 337 (2) and (3), 342 (4), 351 (6), 353 (6), 354 (2) and (5); `sensing.md` 3.2, 3.3, 4.1 and 7; `study.md` 3.1, 3.7 and 3.9. **Needs:** `sense1b` part one merged (item 357). Part two needs part one merged.
- **Acceptance, part one** (`crates/sim/tests/picture.rs`):
  - New tests: `a_look_from_a_stake_below_vouched_reaches_the_seat_unconfirmed`, `a_look_from_a_stake_in_doubt_is_unconfirmed`, `a_units_own_look_is_confirmed_at_any_stake`, `a_doubtful_word_never_takes_away_a_trusted_look`, `a_handed_look_keeps_its_word`, `a_unit_out_keeps_the_tick_it_left`, `a_homecoming_line_carries_its_seen_age`, `an_attack_order_hands_its_stake_the_target_it_names`.
  - Must-trip tests on a restore that is ragged or over its room.
  - The snapshot round-trips hash-identically.
- **Acceptance, part two** (`crates/sim/tests/{marks,combat}.rs`; `crates/verifier/tests/plan_errors.rs`):
  - `a_mortar_shells_a_marks_place_after_its_contact_steps_out_of_sight` replaces item 354's seat-gated test.
  - New tests: `a_mark_follows_its_contact_while_its_marker_sees_it`, `a_commissioned_sentry_marks_a_structure_and_a_mortar_shells_it`, `a_marked_structure_seen_gone_lapses_at_once`, `a_card_that_fires_on_a_structure_in_sight_is_refused` (at the seal, in a layout and in a save), `clear_blast_spares_a_tagged_friend_a_network_stake_sees`, `without_kin_on_the_network_a_mortar_on_a_mark_may_hit_its_own_raider`, `the_kin_lines_second_step_grants_kin_on_the_network`, and a loader must-trip on the kin line's step count.
  - `cargo xtask g3-budget` and `p1-budget` stay green, and the PR states the friend test's cost against the room `sensing.md` 8 counts.
- **Re-blessed, with each move named and explained:**
  - Both parts: every chain that moves, and the note that a re-blessed sealed replay is no longer the original match's (`sensing.md` 8).
  - Part two also: every golden that holds the rules hash; the verifier's `0.1.0-s4.18`, which moves every report golden and the catalogue (the item 342 (5) precedent); the vocabulary golden and `godot/fixtures/vocabulary.json`; `gamectl docs`; the nightly and arena result goldens.
- **Contract PR:** yes, both parts.
  - Part one: the snapshot format, the state hash, the event vocabulary, and `sensing.md` 3.3, 7 and 8 text.
  - Part two: `proto/**`, `rules/**`, the snapshot, the state hash, and the text of `holdfast.md` 18, `sensing.md` 4.1 and 8, and `study.md` 3.1.
- **PLACEHOLDERs:** the kin line's 14 400 (owner, at S4's stage demo). No other.
- **Asks:** may a direct-fire gun fire on an enemy structure it sees? It is built as "no", which keeps today's behaviour.

### `sense2`: `crates/gateway`, plus `proto/gp/api/v1/**` in part two: a seat is shown only what it has been told

- **Two pull requests, as `sense1a` was split (item 353)** (decided; the owner can veto). **Reviews:** two each. Part one is set by security (the fog filter and secrecy, AGENTS.md §7). Part two is set by the wire format and the save container.

**Part one: `feat/gateway-sense2-told`** (merge order step 1)

- **Owns:**
  - In `crates/gateway`: `src/host.rs` (`LiveVision` and `WorldSight`), `src/fog.rs`, `src/surface.rs` (`absorb_events`' witnesses, `private_place`, `shot_sight`), `src/surface/{seen,knowledge,watch}.rs`, `src/surface/planning.rs` (`compose_tamper` only) and `src/feed.rs` (comments). It also owns the gateway tests and goldens that its change moves.
  - A named place in `crates/sim/src/sight.rs`: the `Sight` impl and `World::sight`. They hold no state and move no chain.
  - The operator-output pins of AGENTS.md §6: `crates/gamectl/tests/{operator,operator_host,wizard}.rs`, `crates/gateway/tests/advice.rs`, and `tests/golden/scenarios/{nightly-result,arena-result}/`. Easy reads what this part changes.
- **Builds:**
  - One rule for "the seat sees it now", in the two `Vision` impls. A sensor counts only where its looks go to `Holder::Seat` (`sensing.md` 3.1; item 351 (1)). In a Lull the seat's own picture counts too, which the close of the Push already filled with what the commander saw (`sense1b` part one; item 351 (3)).
  - Sim reads: `Sight::told_sees` and `Sight::told_ground_shown_from` (the `holders` column `Sight` already keeps), and `World::told_by` beside `seen_by`.
  - Re-pointed to the told rule:
    - the view feed and `ground_shown_from`;
    - `sight_key`, so a cut or a join sends the ground again;
    - the feed's witnesses, a private line's place and a shot's sight (replacing items 279 and 289's test; `sensing.md` 7; item 347 (2));
    - `name_sightings`, `verifier_sightings`, `commanders_in_sight`, `known_guns`, `known_stakes`, `remembered_stakes`, `enemy_grades`, `list_beacons`, `get_beacon` and `compose_tamper`.
  - `Remembered` gains the seat's told tick, read from `SightingTable::told()`. It is used inside the gateway and not yet on the wire, for `sense2a`.
  - What only a field unit or a cut-off group sees is not drawn, named or put in the feed (3.2). The seat's own things stay shown by the fog table's owner row; in a Lull they are shown with their state (item 351 (4)). No fog, an eliminated seat and an ended match lift as now (section 7).
  - Not built here: the fog price and the seat's ground (`sense1c`), and carried news lines (`sense1b3`).
- **Implements:** items 337 (1) and (7), 347 (2), 351 (1), (3) and (4); `sensing.md` 1, 3.1, 3.2 and 7. **Needs:** `sense1b` part one only.
- **Acceptance** (`crates/gateway/tests/told.rs`, new):
  - `a_scouts_sighting_is_not_shown_until_it_reports`;
  - `a_cut_off_stakes_sighting_is_shown_once_the_cable_joins`;
  - `the_seats_own_field_unit_and_cut_off_stake_are_drawn`;
  - `a_lull_shows_what_the_commander_saw`;
  - `sight_key_moves_on_a_cut_and_on_a_join`;
  - `the_view_uses_the_sims_own_sensor_rule`, held to the told rule.
  - The confinement tests are unchanged: nothing new steps, seals or ranks (AGENTS.md §3 rule 2).
  - Re-blessed, each move named: the `against-easy*` chains, the nightly and arena results, the view keyframes and their Godot copies, and the wizard reports.
- **Contract PR:** no wire, save or event change. Design-doc text only: `sensing.md` 7 and the spec's fog sentence. **PLACEHOLDERs:** none.

**Part two: `feat/proto-sense2-wire`** (merge order step 4)

- **Owns:** `proto/gp/api/v1/gateway.proto` and the generated tree; in `crates/gateway`, `src/surface/{knowledge,seen,last_push}.rs`, `src/save.rs`, `src/strings.rs`, `src/feed.rs`; the `get_schema` and `gamectl docs` goldens and their Godot copies.
- **Builds** (additive only, so `buf breaking` passes):
  - `told_age_ms` and `unconfirmed` on `KnownGun` (6, 7), on `KnownStake` (6, 7) and on `BeaconSummary` (19, 20). Each is written only where it differs from the seen age, or where it is set (decided).
  - `Event.seen_ms` (17), on a line the seat was told later than it was seen.
  - `GetBriefingResponse.units_out` (20), in a Lull only. It holds one row for each home Stake and unit kind: the count, and the time since the earliest left, read from `sense1b2`'s out-since column. It leaves out the commander and never says what a unit saw (3.2; item 351 (3)).
  - The recap is ordered by the telling, with both times where they differ, from one string-table entry (section 7).
  - Save format 16 keeps each line's seen time. A version-15 save still loads, each line read as told when it was seen.
- **Needs:** `sense1b2` part one merged (the flag, the out-since column, the seen age in the event values), and this lane's part one.
- **Acceptance:**
  - A round-trip test for each field.
  - A version-15 load and a version-16 round trip (`crates/gateway/tests/save.rs`).
  - A recap golden that holds a late report.
  - `units_out_counts_a_scout_by_its_trip_not_its_list`.
  - No chain moves.
- **Contract PR:** yes: `proto/**` and the save container. **PLACEHOLDERs:** none.
- **The Push view** (item 359 (1); `sensing.md` section 7), built in part two, since it reads `sense1b2` part one's columns: in a Push the seat is sent its own picture as it changes, and its own units out of touch and cut-off Stakes at their last report, with the age the gateway works out, never live. The test switch's gateway side: a `gamectl host` flag, fixed at the start and never passed by the lobby (in no config line, save or `match.json`), makes a toggle available; `get_view`'s answer says whether it is; each flip is one admin-scoped call the gateway audits, with no token reissued; while it is on, the Push view feed of the seat played at this machine also carries what the seat's own units see now, each such entity marked unreported. Nothing else moves: the seat's picture, the briefing, the recap, knowledge reads, a playbook's conditions, the Steward's, the advisor's and the external seat's answers, the next Lull, the chains and the save. The proto fields are additive (decided; the owner can veto). Acceptance: `a_push_draws_an_own_unit_out_of_touch_at_its_last_report`, `a_push_draws_a_cut_off_stake_with_its_age`, `the_switch_is_unavailable_without_the_host_flag`, `the_live_switch_marks_what_was_not_reported`, `the_live_switch_reaches_no_other_reader` (the external seat, the Steward, the advisor, the briefing and the save, each compared with the switch off), `a_flip_is_audited`. `sense4` draws both and the toggle.
- **Asks:** none.

### `sense2a`: `crates/verifier`: the Ledger reads the seat's picture as the machines will

- **Owns:** `crates/verifier`, in two kinds of file.
  - Its own from the start: `src/sensing.rs` (new), `src/semantics.rs`, `src/scope.rs`, `tests/sensing.rs`, and the new cases under `tests/cases/`.
  - Sequenced, edited only after `sense1b2` part two merges: `src/{catalogue,strings,arc,lib}.rs`.
  - Named places, edited only after `sense2` part two merges: `Surface::verifier_scope` in `crates/gateway/src/surface.rs`, `verifier_sightings` in `src/surface/knowledge.rs`, and the gateway's verify and save goldens.
  - Re-blesses: `tests/golden/verifier/**`, the wizard report goldens, and `crates/bench/src/quick.rs` if a case list moves.
  - **Branch:** `feat/verifier-sense2a` (merge order step 6, last but one). **Reviews:** two, set by the re-bless under `tests/golden/**` and by the scope builder, which decides what a seat is shown. Lenses: rule 2 and secrecy; true to the rulings.
- **Builds:**
  - **Ages** (`sensing.md` 4 and 7).
    - A look's age runs from its seeing. `Scope::set_told_age(what, told_age_ms)` is a setter of its own, so every `Sighting` literal stays valid.
    - A told age greater than the seen age is refused with `ScopeError::ToldBeforeSeen` (decided).
    - `E0418`, `W0708`, `W0709` and `W0720` keep their verdicts. Their `{what}` gives both times where they differ, through `strings::sighted_ago`.
    - The gateway fills the told age from the told tick on `Remembered` (`sense2` part one).
  - **`W0721`: a Stake that will not hear of its target** (`sensing.md` 4, "It adds a warning for a Stake that will not hear of its target"; 3.1).
    - It fires on an Attack target that is `nearest`/`ENEMY_KNOWN`, or `enemy_commander` with no seat named, when the Stake's `PicturesFile.group_of` row is not `HOLDER_SEAT`.
    - It does not fire when `network.rs`'s join (whole cable, or cable laid by a Build target this file writes) puts the Stake in the seat's group. A Stake this file places counts as a group of one.
    - A named handle is silent, since an order brings what it names (3.2; `sense1b2` part one).
    - On such a target, `W0721` replaces `W0709` and `W0720` (decided).
    - No Fix: choosing a beacon would be ranking (AGENTS.md §3 rule 2). Its words never say what a forward group knows.
  - **`W0722`: a mortar's friends** (4.1, "the Ledger says so").
    - It fires for each of the seat's mortars, standing or raised in this file, whose rote holds a fire card on `MarkedInRange`, while the seat lacks `KIN_NETWORK`, and whose reach plus blast holds an Attack target place or staging point that this file or the snapshot's Attack rows write.
    - It reuses `arc.rs`'s `Gun`, `Shape` and `mortar_blast_voxels`. The words say "may".
  - **`W0723`: a blinded gun** (`sensing.md` 2, "a wall or a gun ordered this round"; item 352 (2)).
    - It fires where a wall's top stands at or above a gun's eye (its `eye_height_voxels` above its ground) within the gun's sight radius.
    - The pairs are a wall box this file writes against any of the seat's guns (`structure_pos`, and each Stake's core gun at its beacon `at`), and a gun this file raises against the snapshot's `target_wall_top`.
    - `Limits` reads each kind's eye height and sight radius.
    - Fix, `MAYBE_INCORRECT`: lower `wall_box.max.z` to the eye minus one, offered only where `E0512` stays clear.
    - A raised gun whose ground the file does not state waits for `sense1c`, and the PR says so.
  - `VERIFIER_VERSION` becomes `0.1.0-s4.19`, after `sense1b2`'s `s4.18`. The report hash's domain moves on one, for the new hashed fact (item 343 (7)'s precedent). `tests/confinement.rs` is unchanged.
- **Implements:** items 337 (3), 351 (1) and (4), 352 (2); `sensing.md` 2, 3.1, 3.2, 4, 4.1 and 7.
- **Needs:**
  - `sense2` part one: told ticks, and a scope that holds no untold look.
  - `sense1b2` part one: an order brings what it names.
  - `sense1b2` part two: `KIN_NETWORK`, and the shared verifier files.
  - `sense2` part two: the gateway files, sequenced.
  - It may build in parallel from day one on its own files.
- **Acceptance:**
  - Cases with goldens under `tests/golden/verifier/<case>/`: `w0721_a_forward_stake_raids_the_nearest_it_knows`, `w0722_a_mortar_on_marks_over_its_own_raid`, `w0723_a_wall_above_a_guns_eye`.
  - In `tests/sensing.rs`, a must-trip and a must-not-trip test for each code:
    - `W0721` is silent when the Stake is cabled whole or by a cable target, and for a named handle;
    - `W0722` is silent once `KIN_NETWORK` is held, and for a rote with no mark-fire card;
    - `W0723` is silent for a two-voxel parapet on the gun's own ground.
  - `a_look_seen_long_ago_and_told_now_is_warned_by_its_seen_age`, and a gateway test that the scope's told ages equal the seat's picture.
  - Each code gets a catalogue row and an `expected.catalogue.json` line, a `strings.rs` message and beginner text, and a `Carries::Engine` row.
  - The cross-OS guard agrees on every report.
- **Contract PR:** nothing under §5. The PR names every golden moved by the version and the domain, and each new code. **PLACEHOLDERs:** none; every value is read from existing rows.
- **Asks:** none.

### `sense3`: `crates/operator` and `library/doctrines/`: Easy and the shipped doctrines under fog

- **Two pull requests** (decided; the owner can veto). **Branches:** `feat/operator-sense3-scouts` (merge order step 3) and `feat/operator-sense3-picture` (step 7). **Reviews:** two each, set by the re-blessed result goldens and scenario chains (§6, the sim's data).
- **Owns:** `crates/operator` (but `price.rs`, which is `sense1b2` part two's forced arm until it merges), `library/doctrines/*.jsonc` and `scenarios/doctrines/*.jsonc`.
- **Named places** (AGENTS.md §6; items 145 (7) and 233), edited only after `sense2` part one merges:
  - `crates/gamectl/tests/{operator,operator_host,wizard}.rs`, plus `arena.rs` and `nightly.rs`, which this grant names beyond §6's list;
  - `crates/gateway/tests/advice.rs` and `crates/client-gdext/tests/wizard.rs`;
  - the `instantiate_suggested` golden and `godot/fixtures/instantiate_suggested.json`;
  - `tests/golden/scenarios/{nightly-result,arena-result}/`;
  - the listings that show Easy's cards, regenerated and never edited by hand (item 344 (7)).
- **Builds, part one:**
  - **Every shipped doctrine holds a card that sends scouts out early** (`sensing.md` 7: "They need this to play at all; it is not tuning").
    - It is a lone `{"label": "send scouts", "when": {"always": {}}, "play": {"survey_post": {}}}`, after "the Spire" and before the pool. It keeps `survey_post`'s own conditions (`sightings_stale`, and no Survey post beside the core).
    - Each doctrine that pools "look again" moves that card out, and `bastion` gains one.
    - `Steward::easy()` follows `easy.jsonc`, and `scenarios/doctrines/` follows Easy's own.
    - Bringing scouts home is the sim's (`sense1b`).
  - **The core threat by kind:** a unit's look counts inside `verifier.reach_memory_ms`, and a structure's at any age, the split item 355 (1) draws for raids (decided).
  - **Easy's raid is kept as built** (items 355 (1) and 356 (4)). `candidates.rs`' module doc is rewritten to match.
- **Builds, part two:**
  - `situation.rs`' `Beacon`, `Enemy` and `KnownGun` read `told_age_ms` and `unconfirmed` (absent means as seen; a wrong shape is `MALFORMED`), and the briefing's `units_out`.
  - Windows key on the seen age (4).
  - An unconfirmed look is no bar to a play (3.3).
  - The memo names how many scouts are out and since when, never what they saw (3.2).
- **Not built:** the Spire as a play, which waits for `sense1d`.
- **Implements:** items 351 (3) and (4), 355 (1), 356 (4); `sensing.md` 3.2, 3.3, 4 and 7.
- **Needs:** part one, `sense2` part one merged (for the pins, and to measure under the told rule). Part two, `sense2` part two merged.
- **Acceptance:**
  - Part one:
    - `easy_posts_a_scout_before_the_pool_on_an_empty_picture` (`crates/operator/tests/scripted.rs`).
    - `every_shipped_doctrine_holds_a_lone_survey_post`.
    - Easy is held equal to `easy.jsonc`, and each arena arm to its doctrine (`arena.rs`).
    - `the_core_threat_drops_an_old_unit_and_keeps_an_old_structure`.
    - `easy_passes_the_verifier_on_every_snapshot_of_the_corpus` stays green.
    - A hosted test pins the round, as found, in which Easy's seat is first told of an enemy Stake on the nightly fixture's seed.
  - Part two: whole, absent and refused reads in `situation.rs`' unit tests, and a memo golden with scouts out.
  - Both parts: the main session runs `cargo xtask package` before each merge (AGENTS.md §9, since `library/` ships).
- **Re-measured and acknowledged, both parts:**
  - The nightly is forced on the lane's head.
  - Each shipped-doctrine arena run is played over `scenarios/arena/hundred.seeds.txt`.
  - The PR states each arm's wins and band, Easy's launches per round, its scouts out at each Lull, and the round it was first told of an enemy Stake.
  - This is development evidence. An open band is recorded and acknowledged, not chased (item 227, point 35; AGENTS.md §10 item 5).
- **Moves:** the `against-easy*` chains, the nightly and arena results, Easy's and the advisor's draft goldens, `instantiate_suggested`, the listings, and any save golden holding Easy's doctrine text.
- **Contract PR:** no `proto/**` change. If a doctrine word is missing, the lane opens a PR and stops (§5). **PLACEHOLDERs:** none.
- **Asks:** should Easy raid a remembered Stake by its handle (warned `W0720`, struck off on finding it gone, item 356 (2a)) instead of its last-seen place? Recommended: keep as built under the relax, and bring the question with the results.
