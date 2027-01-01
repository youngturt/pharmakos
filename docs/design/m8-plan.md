<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M8, Signals: the plan

This is the plan for S4's eighth milestone (`s4-plan.md` section 8.10), begun on the owner's word of
2026-12-28 (decisions-log item 395). It comes from three surveys of `main` at `07f85c5f`: the sim, the
layers outside it, and what every document says M8 owes. The design is `signals.md`, which the owner has
ruled (item 396). Section 2 is the lanes that start first. Section 3 is the shape of the rest; each step
gets its lane sections, and their review, before it starts.

The main session's own calls are marked **decided; the owner can veto**. Every size is an estimate from
reading, not a measurement. AI reviews of this plan are not independent review.

## 1. What the surveys found

- **M7 built most of what a rumour needs.** A look already carries when it was seen, when it was told
  and whether it is unconfirmed, and moves between holders by one path (`World::tell`,
  `crates/sim/src/world/picture.rs`). Radio and the link are two more ways along it.
- **Four things have no home yet:** the medium a report came by; a contact that names nothing (a wedge,
  a patch, a heard shot); the signal book; and the link.
- **A heard thing can never be a `Look`,** which names an asset, an owner and a kind and would tell a
  listener too much. Heard gunfire and the listener's fix share one new table (decided).
- **Nothing of the Radio Mast is built:** no kind, licence, row or coverage, and no P7 bench. The
  Sensor Spire is the pattern (#446 for the contract, #447 for what it does).
- **A gap today:** the gateway drops "unconfirmed" when it hands a remembered Stake to the Ledger
  (`VerifierLook`, `crates/gateway/src/surface/knowledge.rs`), so a rumoured Stake satisfies `E0418`
  as a trusted one does. The attack mandate ignores the word too, which is right: an unconfirmed look
  bars no mandate (`sensing.md` section 3.3). So the Ledger should warn, never refuse (decided).
- **Orders still reach units by no wire** (item 386 (7)) at eight sites, and at a ninth the survey found:
  `retreat_beacon` picks a refuge by where repair drones truly stand.
- **`s4-plan.md` section 8.10 is out of date.** Its six lanes and 8,000 to 12,000 lines leave out the
  link, the flying scout and `sense5`.

## 2. What starts now

Five lanes in four runs. None depends on an open question. The sim's lanes follow one another, as in
M7, because each adds hashed state to the same files.

| Run | Lanes | Starts once |
|---|---|---|
| 1 | `orders1` (sim), then `rumour0` (gateway and Ledger) beside it | this plan has merged |
| 2 | `orders2` (sim) | run 1 has merged |
| 3 | `orders3` (sim) | run 2 has merged |
| 4 | `mast0` (contract) | run 3 has merged |

**Run 1's order of merging.** The two lanes share no source file, but both move every verifier report,
the gateway's verify and save goldens and the wizard's reports: `orders1` by the snapshot's version,
`rumour0` by the verifier's. `orders1` merges first. `rumour0` then takes `main` by a signed merge,
makes those goldens again and re-runs the full check.

Every lane has two reviews (AGENTS.md section 6), which are not independent review. The three `orders`
lanes are `crates/sim/**` and get determinism and cost, and true to items 337, 351 and 386.

### `orders1` — `crates/sim`: a raid fights by everything it left with

- **Branch:** `feat/sim-orders1`. Run 1, merges first.
- **Owns:** `crates/sim`, whole; the scenario chains; every golden the snapshot's version moves; the
  operator-output pins.
- **Builds:**
  - `Orders` (`attack.rs`) holds the retreat threshold too, and `below_retreat` reads it for a raider
    whose force has orders of its own.
  - **The avoid areas it left with** go in a second list beside the live one, keyed by Stake in the same
    order. Its room is the live list's own (`seat_avoid_room_of`): a Stake is counted for the longer of
    the two, so that keeping one never fails (item 398 (1)), and a save past it is refused as
    `OverAvoidRoom`. The restore that today refuses any avoid area under `orders` checks the list instead.
    A raider's route zones come from the kept list while there is one.
  - **What the Stake believes of its force.** The fabricator asks a phase of its own: set at launch, and
    changed when a raider of the force is in touch, when news of its loss reaches the group, or as the
    Push closes, since a seat knows its own in the Lull (item 351 (4)). Until then the Stake fields
    nobody in place of raiders it has not heard are lost.
  - The stale comment at the head of `attack.rs` is put right (item 393 (4)).
- **Does not build:** a switched writ or a fallen Stake (`orders2`); guards, scouts and drones
  (`orders3`); whether a staging point out of its Stake's reach is a place to give the word, which is
  the owner's (item 386 (7)).
- **Needs:** this plan merged.
- **Acceptance** (`crates/sim/tests/`): `a_raid_out_of_touch_keeps_the_avoid_areas_it_left_with`;
  `a_raid_out_of_touch_keeps_its_retreat_threshold`; `a_raid_that_hears_takes_up_both`;
  `a_stake_fields_nobody_for_a_force_it_has_not_heard_is_lost`; `news_of_the_loss_frees_the_fabricator`;
  a save in mid-raid restores the same; a save over the room is refused.
- **Bumps:** the snapshot's version and new hash tags. The pull request names the first tick of every
  chain that moves. **Package:** no. **PLACEHOLDERs:** none. **Asks:** none.

### `rumour0` — `crates/verifier`, `crates/gateway`: the Ledger is told what is only rumour

- **Branch:** `feat/verifier-rumour0`. Run 1, merges second. **Lenses:** true to `sensing.md` section
  3.3 and to what a seat may be told; every reader and every golden.
- **Owns:** `crates/verifier`, whole; in the gateway, `src/surface.rs`'s `verifier_scope` and its tests,
  and `VerifierLook`, `verifier_sightings` and `sightings_of` in `src/surface/knowledge.rs`; both
  crates' goldens and `tests/golden/operator/wizard`.
- **Builds:** the word reaches the Ledger by a setter on the scope, as the told age does, so that
  `Sighting` gains no field and no literal elsewhere breaks. One new `W` code. An unconfirmed look bars
  no mandate, so nothing is refused.

| What the seat holds of the target | The Ledger says |
|---|---|
| A trusted look, alone or beside an unconfirmed one | Nothing new |
| Only an unconfirmed look | The new warning, once for the target |
| Sight of it now, but only by a Stake in doubt or below Vouched | The new warning |
| "Nearest known", with a trusted look of any candidate | Nothing new |
| "Nearest known", with only unconfirmed looks | The new warning, naming no Stake, since the Ledger never ranks |
| A named commander | By the same rows |

- **Acceptance:** a case and a test for each row; the report never says why a look is unconfirmed
  beyond what the seat was told.
- **Needs:** `orders1` merged, to land. **Bumps:** `VERIFIER_VERSION`. **Package:** no.
  **PLACEHOLDERs:** none. **Asks:** none.

### `orders2` — `crates/sim`: a force outlives its writ and its Stake

- **Branch:** `feat/sim-orders2`. Run 2. The main session builds it itself, and starts with a short
  section in `sensing.md`, because this one changes how a force is held.
- **Owns:** as `orders1`, with `docs/design/sensing.md` section 3.
- **Builds:** a **force record**, apart from the Stake's writ. Today the row that holds a raid closes
  with the writ (`set_beacon_mandate_metered`) or the Stake, and a restore refuses an Attack row on a
  Stake without the Attack writ. A record opens when either happens while the force is out of touch. It
  holds the row, its orders and its kept avoid areas, and lives while one raider of it does.

| Case | What happens |
|---|---|
| Attack switched to another writ | The force fights on. Each raider that comes in touch hears, and is then the Stake's unit under its new writ |
| Attack switched to a new Attack | The same. The Stake launches no second force while the first is out |
| Switched twice | The record is the one the force left with |
| The Stake falls | The force fights on, then walks to the Stake it was homed to, sees it gone, and goes to the nearest of its seat's Stakes that stand (as built: item 398 (3)) |
| No Stake left | As built: the seat is out, and its units disband |

  Every record has a living raider, so the unit table's room bounds the list. A restore refuses a record
  with none, and one past its room. While a record stands, its raiders run it before `run_guard`.
- **Acceptance:** one test for each row, one save and restore with a record open, and one for each
  refusal.
- **Bumps:** the snapshot's version and new hash tags. **Package:** no. **PLACEHOLDERs:** none.
  **Asks:** none.

### `orders3` — `crates/sim`: guards, scouts and drones do the same

- **Branch:** `feat/sim-orders3`. Run 3. **Owns:** as `orders1`.
- **Builds:** each site below. What a unit left with is kept in one table, a record for each set of orders
  (as built: item 398 (4)), opened by the first change made while a unit of it is out, as
  `keep_the_orders` does for a raid.

| Site | Today | After |
|---|---|---|
| Guards: `roe`, radius (`defend.rs`, `post_of`), pursue, escort | Read live | As they left, until in touch |
| Scouts: probe areas (`survey.rs`, `probe_areas`) | Read live | As they left; they take room in the seat's list room (as built: item 398 (4)) |
| Drones: Mine and Build settings | Read live | As they left. A drone inside its Stake's sphere is in touch, so this bites only outside it |
| Any of them, when the writ is switched or the Stake falls | Sent home, or homed again, at once | By `orders2`'s rows |
| `retreat_beacon` (`world/combat.rs`) | Picks by where repair drones truly stand | Picks by where the unit's own picture last had one, else its home |

- **Acceptance:** one test for each row, in touch and out of touch; save and restore; the refusals.
- **Bumps:** the snapshot's version and new hash tags. **Package:** no. **Asks:** none.
- **Risk:** machines act on old news more often, so Easy may play differently. That is recorded, not
  tuned.

### `mast0` — every layer: the Radio Mast's kind and licence, with nothing earned

- **Branch:** `feat/proto-mast0`. Run 4. It follows `sense1d-contract` (`m7-plan-3.md` section 3) file by
  file. No lane runs beside it. **Lenses:** the contracts, additive; every reader of a structure kind
  and of a licence is found.
- **Owns:** `proto/gp/v1/{playbook,rules}.proto`, `rules/`, `crates/{proto,sim,verifier,gateway,plan-core}`,
  whole; `crates/operator/src/{situation,tuning}.rs`, to read the kind and not to play it;
  `crates/gamectl/src/tally`; the vocabulary goldens and Godot copies; the pins. It also owns the tests
  that use `radio_mast` as a name nobody knows, which need another: `crates/verifier/tests/refusals.rs`,
  `crates/sim/tests/interpreter.rs`, `crates/gateway/tests/methods.rs` and the case
  `e0009_a_queued_structure`.
- **Builds:** `Licence` 9 and `StructureKind` 11; a structure row and its build time. It is priced,
  placed, fabricated, ruined and recycled as any licensed building is, for a seat that holds the
  licence, **which no seat can yet earn**. So no player can pay for a Mast that does nothing.
- **Does not build:** the award, the height, any radio. Step A or B of section 3 adds each with its use.
- **Acceptance:** `easy_plans_with_a_radio_mast_in_view`; `a_mast_without_the_licence_is_refused`; in the
  sim, a seat granted the licence by the test raises, loses and recycles one; the vocabulary goldens;
  `buf breaking` green.
- **The determinism chain:** the rules hash moves, and what is stamped with it. No state is added.
- **Bumps:** the rules revision and `VERIFIER_VERSION`. **Package:** yes. **PLACEHOLDERs** — owner, at
  S4's close: its cost, HP, draw and build time, from the Resonance Spire's rows.
- **Why it may come before the answers** (decided; the owner can veto): the spec settles the kind and
  its licence, and nothing in `signals.md` changes them.

## 3. The rest of M8, and M9

The owner answered `signals.md`'s six questions with yes to each (item 396). Each step is playable.
Sizes are estimated lines in the sim alone. **They were guessed before any of it was built, and are far too low:**
`voice2a`, one of step B's lanes, already adds some 5,100 lines there. Step C's is estimated again from that. Step A's
lanes are in `m8-plan-ears.md`, step B's in `m8-plan-voices.md` and step C's in `m8-plan-link.md`.

| Step | What it adds | Size |
|---|---|---|
| **A. Ears** | The one sum: loudness, gain at both ends, distance, ground and static, measured before anything is built on it. The three strengths. Wedges as sets of the map's 256 squares, and their crosses. The heard table, held by units as looks are. Gunfire heard (`sense5`). Survey and Defend go to look at a heard square, the sealed condition "a voice heard near me", and nothing fires. P7's bench | 2,000–3,000 |
| **B. Voices** | The Mast's award and height; round aerials and dishes, set by hand; the key press; pages, with a bit for each beat used; murmur, call and shout; *at once*, *from cover* and *only at home*; rolling go-codes; the medium on every report; what falls with a Mast. In M8 a used beat may be silent or true; bait waits for M9. Then the gateway, the Ledger's rings, the recap's air page, `W` texts that say nothing is sent without a Mast, Easy and the drawing | 3,000–4,000 |
| **C. The link** | Ends and pairings, with home as the hub; notches, one a second; the spar as a structure, with its licence and its draw; the 256 words as a closed list, with the held rows refused, and M9's words refused until M9 (`19`, `3C`, `3D`, `4C`, `4D`, `71`, `72`, `76`, `77` and row C); the say list; tallies, whose check number mixes in the notches spent; sure but rough sightings; severing. Then the same layers | some 11,000 |
| **D. The flying scout** | Last, as ruled, with its written fallback to S5 (item 360 (3)). Always round | sized after B |

**M9, the contest,** holds used beats read and copied, false reports and the bearing test, bait, false
signatures at a price, static in its three ways, idle calls, and plain check-ins. S4 closes after it as `v0.4.0`.

**Decided for all of it (the owner can veto):**

- The sum is one pure function in the sim, of loudness, the gain at each end, squared distance, the
  ground between and static. The sim, the gateway and the Ledger call the same one, and the Ledger asks it only of
  ground the seat knows.
- Held proto numbers are filled by the step that builds them, not all at once, so no field is accepted
  that does nothing.
- A broadcast's true sender is hashed state from the first step that sends one, so that false reports
  need no change of format later.
- A speaker's true kind is kept apart from the signature it gives, from step A on, for the same reason.
- A report's claimed sender, its true sender and its bearing are three fields from step B on.
- A crossed square reaches the client as a message of its own, with no handle or owner. Its only kind is the
  signature heard, and neither its order nor its count says more than the listener heard.
- The gateway gets lanes of its own in B and C; section 8.10 names none.

### 3.1 Everything M8 owes, and where it goes

| Owed | Goes to | Waits for |
|---|---|---|
| Orders by no wire (item 386 (7)); `attack.rs`'s comment (item 393 (4)) | `orders1` to `orders3` | nothing |
| Gunfire heard (`sense5`) | A | nothing; it shares A's table |
| The Mast; P7 | `mast0`, A, B | nothing |
| Looks and news by radio, the Spire's among them (item 393 (5)) | B | A |
| Key press, signal book, rolling go-codes (ruled) | B | A |
| The kin tag as something heard; heard gunfire by radio | B | A |
| The link, tallies, severing | C | B |
| The flying scout | D | its name |
| Overheard pages and Lapsed; false reports; static | M9 | C |
| Outcast and casting out; surety on the air; refused orders as proof; `tamper.lapsed_percent` | M9 | `radio-brief.md` questions 7, 8 and 12, put again before M9 |
| The radar lab | after S4 (proposed) | `radio-brief.md` question 13 |
| Beacon capture and turning; the delegation into S5 | S4's close | the owner, as `s4-plan.md` has it |

The owner agreed to moving the contest to M9 (item 396 (1)).

## 4. The gates

- **P7:** 200 Masts and what they cover, rebuilt within 1 ms (spec section 16). It is M8's depth gate.
  The written fallback is to rebuild at segment boundaries, but a dead Mast must fall silent at once, so
  only additions may wait (decided; the owner can veto). The structure table holds 120 rows, so the
  bench builds a table of its own.
- **The tick:** M7's certified worst was 13.3 ms at p99 against 25. Each sim lane prints its figures
  before and after, as development figures, and the certified runs are made at the milestone's close.
- **S4's close** adds what `s4-plan.md` section 8.10 lists, whichever milestone closes it.

Dozens of `PLACEHOLDER` markers in the code name "S4's stage demo". They fall due when S4 closes, and
one small lane before then settles or re-dates them.
