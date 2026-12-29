<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M8, Signals: the plan

This is the plan for S4's eighth milestone (`s4-plan.md` section 8.10), begun on the owner's word of
2026-12-28 (decisions-log item 395). It comes from three surveys of `main` at `07f85c5f`: the sim, the
layers outside it, and what every document says M8 owes. The design is `signals.md`, which is a
**proposal awaiting the owner**. So the plan has two halves. Section 2 needs no answer and can start.
Section 3 is the shape of the rest, and gets its lane sections once the owner has answered.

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
- **Orders still reach units by no wire** (item 386 (7)) at eight sites, and a ninth the survey found:
  `retreat_beacon` picks a refuge by where repair drones truly stand.
- **`s4-plan.md` section 8.10 is out of date.** Its six lanes and 8,000 to 12,000 lines leave out the
  link, the flying scout and `sense5`.

## 2. What starts now

Four lanes in three runs. None depends on an open question. The sim's lanes follow one another, as in
M7, because each adds hashed state to the same files.

| Run | Lanes, run together | Starts once |
|---|---|---|
| 1 | `orders1` (sim), `rumour0` (gateway and Ledger) | this plan has merged |
| 2 | `orders2` (sim) | run 1 has merged |
| 3 | `mast0` (contract) | run 2 has merged |

### `orders1` — `crates/sim`: a raid keeps the orders it left with

- **Branch:** `feat/sim-orders1`. **Reviews:** two (`crates/sim/**`): determinism and cost; true to
  items 337 and 386.
- **Owns:** `crates/sim`, whole; the scenario chains and the operator-output pins.
- **Builds:** `AttackRow.orders` (`keep_the_orders`, `force_hears`) grows to hold the raiders' avoid
  areas and retreat threshold, both read live today. A writ switched while its force is out of touch
  keeps the force's row until the force hears. A Stake's fabricator follows a phase the Stake has been
  told, not the one the force has truly reached. The stale comment at the head of `attack.rs` is put
  right (item 393 (4)).
- **Does not build:** guards, scouts, drones or a fallen Stake's units (`orders2`); any rule about a
  staging point out of its Stake's reach, which is the owner's (item 386 (7)).
- **Acceptance:** a raid out of touch keeps its old avoid areas and retreat threshold; it fights on
  when its writ is switched, and comes home when it hears; a fabricator does not replace raiders its
  Stake has not heard are lost; a save mid-raid restores the same.
- **State:** new columns, in the hash, the snapshot and the goldens; the pull request names the first
  tick of every chain that moves.

### `rumour0` — `crates/gateway`, `crates/verifier`: the Ledger is told what is only rumour

- **Branch:** `feat/verifier-rumour0`. **Reviews:** two (`fog` and the report goldens): true to
  `sensing.md` section 3.3; the wire and the goldens.
- **Owns:** `crates/verifier`, whole; `VerifierLook` and what feeds it in
  `crates/gateway/src/surface/knowledge.rs`; both crates' goldens.
- **Builds:** the word travels to the Ledger, and an Attack whose named target the seat knows only by
  unconfirmed news is warned of in a new `W` code. It is never refused.
- **Acceptance:** a trusted look raises nothing; an unconfirmed one warns once and still seals; a
  report never says why a look is unconfirmed beyond what the seat was told.
- **Bumps:** the verifier's version, so every report golden moves.

### `orders2` — `crates/sim`: every other machine does the same

- **Branch:** `feat/sim-orders2`. **Reviews:** two, as `orders1`.
- **Builds:** guards, scouts and drones out of touch act on the settings they left with; the units of a
  fallen Stake keep their last orders until they learn of the fall, and look for a new home among the
  Stakes they know; a hurt unit retreats to a refuge it knows of, not to where repair drones truly are.
- **Acceptance:** one test for each site in item 386 (7), and one for `retreat_beacon`.
- **Risk:** machines act on old news more often, so Easy may play differently. That is recorded, not
  tuned.

### `mast0` — `proto`, `rules` and every reader: the Radio Mast exists

- **Branch:** `feat/proto-mast0`. **Reviews:** two (`proto/**`, `rules/**`): the contract; every reader.
- **Builds:** the structure kind, its rows, its licence (three or more Stakes held at a settlement, spec
  section 8) and the readers that match on a kind, as `sense1d-contract` did for the Spire. A Mast can
  be earned, raised, powered, seen and destroyed.
- **Does not build:** any radio. The Ledger's words say that a Mast does nothing yet, and no shipped
  doctrine raises one.
- **Why it may come before the answers** (decided; the owner can veto): the spec settles the kind and
  its licence, and no option in `signals.md` changes them. `s4-plan.md`'s rule that nothing is built
  ahead of its design is kept, because what the Mast does waits.

## 3. What waits for the owner

`signals.md` section 9 holds five questions. If they are answered as recommended, the rest of M8 is
this, each a playable step (sizes are estimated lines in the sim alone):

| Step | What it adds | Size |
|---|---|---|
| **A. Ears** | The law of the air as one function; the heard table; gunfire heard (`sense5`); wedges and patches, and the speaker's signature; P7's bench | 1,500–2,500 |
| **B. Voices** | The key press, the signal book, whisper, call and shout, beams, the medium on every report, rolling go-codes; then the gateway, the Ledger, Easy and the drawing | 2,500–3,500 |
| **C. The link** | Ends, pairing, the byte code, the stock and the thread, tallies, severing; then the same layers | 2,000–3,000 |
| **D. The flying scout** | Last, as ruled, with its written fallback to S5 (item 360 (3)) | sized after B |

**M9, the contest,** would then hold learnt pages, false signatures, false reports, the burnt page, dummy calls and
static, and S4 would close after it as `v0.4.0`. If the owner keeps one milestone, those join M8 after
C.

Which answer blocks what: question 1 blocks A and B, question 2 blocks B, question 4 blocks C, question
3 blocks only the contest, and question 5 only the order.

**Decided for all of it (the owner can veto):**

- The law of the air is one pure function in the sim, of loudness, squared distance, the ground between
  and static. The sim, the gateway and the Ledger call the same one, and the Ledger asks it only of
  ground the seat knows.
- Held proto numbers are filled by the step that builds them, not all at once, so no field is accepted
  that does nothing.
- A broadcast's true sender is hashed state from the first step that sends one, so that false reports
  need no change of format later.
- A speaker's true kind is kept apart from the signature it gives, from step A on, for the same reason.
- A patch reaches the client as a message of its own, with no handle or owner. Its only kind is the
  signature heard, and neither its order nor its count says more than the listener heard.
- The gateway gets lanes of its own in B and C; section 8.10 names none.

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
