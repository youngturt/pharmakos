<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M8 step B, "Voices": the lanes

*Written from reading the code at `d678c0ce9` (`ears1` merged), with `ears2` and `ears3` read as they stood in
flight, and revised after AI reviews, which are not independent review. `voice0` is built, and its figures are
measured; nothing after it is. Every size and cost marked "estimate" is one. A choice marked **decided** is the main session's, and
the owner can veto it. The design is `signals.md`, which the owner ruled (decisions-log item 396). This file
settles only how it is built. Section 7 holds three questions it leaves.*

## 1. The step in short

Step A gave every machine ears, with only guns to hear. Step B gives them voices.

What a seat gains: it earns a Radio Mast, and its Keybearer puts Stakes on the air by hand. A scout far from
home can then tell home what it sees, now, as an unconfirmed report. A stranger near enough hears that somebody
spoke, and roughly where. A sealed raid can wait for a go-code.

### 1.1 The lanes

| Run | Lane | Where | Size, source lines without tests (estimate) | May run beside |
|---|---|---|---|---|
| 1 | `voice0` | `crates/sim` (pure functions), `crates/bench`, the Mast's height row | 450 (sim 200) | `ears5`, if it is still open |
| 2 | `voice1` | `crates/sim`: on the air, pages, last touch. Nothing a player can write yet | 350 | nothing in the sim |
| 3 | `voice2a` | the sim and the contract: the award, the key press, what may be said, murmurs, reports | 1,300 (sim 850) | nothing |
| 4 | `voice2b` | the sim and the contract: calls, shouts, Masts that listen | 800 (sim 600) | nothing |
| 5 | `voice3` | the sim and the contract: dishes, and *from cover* | 950 (sim 700) | `voice4` |
| 5 | `voice4` | `crates/gateway`, `gateway.proto`: what a seat is told | 800 | `voice3` |
| 6 | `voice5` | the sim and the contract: go-codes, `VOICE`, the kin tag | 800 (sim 500) | `voice6` |
| 6 | `voice6` | the Ledger's rings and warnings, and what a seat is told of aerials | 800 | `voice5` |
| 7 | `voice8` | `crates/operator`, `doctrine.proto`, `library/`: Easy | 400 | nothing |
| 8 | `voice7` | `crates/client-gdext`, `godot/` | 700 | nothing |

About 3,200 lines in the sim, inside `m8-plan.md`'s 3,000 to 4,000, and 7,350 in all.

The lanes that change hashed state queue. In runs 5 and 6 the sim lane lands first, and the other takes `main`
and blesses its goldens again. Easy goes before the drawing: both touch the pins on Easy's output and its cards,
and the client then draws a match in which somebody speaks.

**Why ten.** `voice0`'s figures can stop the step. `voice1` holds state with nothing to play on it, so that
`voice2a` is only about who says what to whom. `voice2a` and `voice2b` were one lane, too big to review: murmurs
prove the report, the medium and the heard voice at short range, and calls then add distance and the Mast's ear.

**After each lane the game plays:** after `voice0` and `voice1` as before; after `voice2a` a scout can murmur to
a forward Stake; after `voice2b` it can call home; after `voice3` with dishes and *from cover*; after `voice5`
with go-codes.

### 1.2 What it builds on

| Lane before it | What step B takes from it |
|---|---|
| `mast0` | `StructureKind::RadioMast` (11), `Licence::RadioMast` (9), the rows, the build queue. Nothing awards the licence (`crates/sim/src/licence.rs`, "The Radio Mast's trigger") |
| `ears0` | `crates/sim/src/air.rs`: `Loudness`, `Gain`, `Aim`, `Shape::{Round,Dish}`, `Aerial::{Plain,Mast}`, `Sound`, `Strength`, `Rose`. A dish and a Mast's gain are in the sum and nothing passes them. The P7 bench |
| `ears1` | `crates/sim/src/ears.rs` and `world/ears.rs`: the ten-tick round, the heard blocks and all their moves. `SoundKind` has one value, `Gunfire`, and a restore refuses any other |
| `ears2`, `ears3` | In flight. A scout goes to a tight patch, and `Aim`'s north becomes `+y`; `GetViewResponse.heard` (10) and `HeardPatch`, with a coarse age only |
| `ears4`, `ears5` | Not begun when this was read. A guard's setting to go and look; `heard_near` with `VOICE` refused by name; the drawing of a patch |
| `orders1` to `orders3` | The kept records (`crates/sim/src/kept.rs`, `attack/force.rs`): a unit out goes by what it left with |

### 1.3 Counters, each held by one lane

After `voice2a`: snapshot 44 (`SNAPSHOT_VERSION`), hash tags to 97, event ids to 100, rules revision 28, save
format 17, verifier `0.1.0-s4.26`, report domain 13, step failures to 26, and the Ledger's codes to `E0534` and
`W0726`. Each entry is **the next** when its lane starts.

| Lane | Snapshot | Hash tags | Rules | Verifier | Event ids | Step failures | Save format |
|---|---|---|---|---|---|---|---|
| `voice0` | | | the next | | | | |
| `voice1` | the next | 3 | | | | | |
| `voice2a` | 44 | 10: 87 to 93 and 95 to 97 | the next | the next | 4 | `NotCommissioned` | |
| `voice2b` | the next | 2 | the next | the next | | | |
| `voice3` | the next | 3 | the next | the next | 1 | | |
| `voice4` | | | | | | | the next |
| `voice5` | the next | 2 | | the next | 1 | `NotOnAir` | |
| `voice6` | | | | the next | | | |

`voice2a`'s ten: the board (87); what is kept for each listener (88); since when a set has had something to say,
with when each unit last left a Stake and what target each was told is gone (89); the calls that wait for the air
page (90); the voice rows of units, groups and seats, one each, as `ears1`'s (91 to 93); the air counts (95); the
call log (96); what may be said (97). The medium needs none, and 94 stays unused: it is a bit of a byte each look
and each piece of news already writes, zero where nothing came by radio. A thing heard has no such bit, since a
voice has rows of its own.

`voice7` and `voice8` hold none. Each lane that moves the snapshot ends every save made before it, and says so.

## 2. The rules every lane holds to

**One sum.** Every question of who hears whom goes through `Sound::new` and `Sound::heard`
(`crates/sim/src/air.rs`), in the sim, the gateway and the Ledger alike.

| Reach | Loudness |
|---|---|
| Murmur | `Loudness::reaching(48)`: clear to a plain set at 24 voxels |
| Shout | `Loudness::reaching(192)`: clear to a round Mast at 192 |
| Call | The least that is clear at the Mast it is for: 4 × distance², over the two gains, times 4 if ground stands between; rounded up, and never above a shout |

A **call** is for the nearest own Mast the speaker knows of, with its aim and the ground as the speaker last
knew them ("Word of home", below). If that Mast has since fallen, been turned or been walled off, the call is
wrong and nobody says so.

**Who has a set.** A Stake on the air, a unit homed to one, the seat's Keybearer once its core is on the air,
and every lit Mast. Only a set speaks, and only a set hears a voice (**decided**, from `signals.md` section 3:
"Every unit and Stake on the air carries a plain set"). Every machine still hears guns as today. A dark Stake, a
dark Mast and a unit that is powered down neither speak nor hear.

**An aerial shapes voices only** (**decided**). Gunfire is not radio: every ear hears it at gain 1, whatever
aerial stands beside it. So gunfire's disc stays sound and `ears1`'s chains stay put.

**Word of home.** Which Masts a speaker knows of is as old as its **last touch**: a tick, kept for each Stake
and each unit, the Keybearer among them. It knows the Masts of its seat as they stood on that tick, and those of
its own group as they stand.

- In touch with home, it is this tick.
- Stakes joined by cable share the latest of theirs.
- A unit at a Stake, or made at one, takes that Stake's if later. A Stake takes its Keybearer's when raised, and
  when keyed if later.
- A key press also gives the Stake the last touch of the Stake whose Mast answered it, if later (**decided**).
  The Keybearer may have set out before that Mast was built, and the set has just heard it.
- Nothing else brings a Stake word of Masts: not a scout's visit, and not a report by radio (**decided**).

**A page and its beats.** A **beat** is 15 seconds, 300 ticks. A page is 16, 32 or 64 beats, and the live beat
is the match's tick over 300, modulo the page's length. The longest Push, eight minutes, is 32 beats.

- **Every page is silent in M8** (**decided**; question 3). A set speaks only on a beat its own copy of the page
  says is fresh. If the running beat is used, the word waits for the next fresh one. With none left, the set is
  mute until its Stake is keyed again.
- A set speaks at most once a beat. A Stake and its units share a page, each with its own copy of what is used.
  A set that hears its own page spoken on marks that beat used, and copies are joined when a unit is in touch
  with its Stake.
- **Two sets that cannot hear each other may use one beat.** Home reads the first it hears and ignores the
  second, as `signals.md` section 4 says of a used beat. The second is then only a voice, and its news goes home
  on foot. Home keeps its own word of the beats it has heard on each page, or been told of by a unit come home.
- **Any set of the seat reads any of its seat's pages** (**decided**). The Ledger issues them all, and none can
  be rewritten before M9, so there is no older book to compare. Keying the core again, or any Stake, deafens
  nobody. Before M9 builds false reports this is settled again (decisions-log item 401 (5)).

**When a set speaks.** On the first tick it has news its list names, if the beat is fresh to it. There is no
slot.

- **The cap: one call a seat a tick.** Each seat has its own, so no seat delays another. A Keybearer's broadcast
  takes its seat's turn first.
- **Who goes first,** when several sets of one seat wait: sets still waiting from an earlier beat go first, then
  the rest. Each part goes by the square a set stands in, round from a starting square, and by exact place
  within one. The starting square is drawn afresh for each seat and beat, from a random stream of its own. Never
  by row, so where a set sits in the tables changes nothing. **A set is still waiting from an earlier beat when
  it was waiting as the running beat began and did not speak in the beat before** (`voice::held_over`). Without
  the second half, a set that spoke and at once had more to say would go before one that has not spoken at all,
  and the last of 177 could wait 276 ticks. With it nobody waits past the burst, 177, even when the beat turns in
  the middle of one.
- **The worst burst** is every set of a seat with news on one tick: some 118 sets at three seats and 177 at two,
  so the last waits 6 or 9 seconds. A word said *at once* therefore goes on the running beat, except in such a
  burst near the beat's end, when the last few go on the next.

**Calls are heard on the ears' round** (**decided**; `signals.md` appendix C says "once, when it is made"). A
call goes on a board, and each set hears it on its next turn, by the code that already runs: within ten ticks, or
later when the budget below is spent (`World::listen`, `crates/sim/src/world/ears.rs:248`).

| Strength | An own set, on a beat not yet used | Anyone else, and an own set on a used beat |
|---|---|---|
| Faint | "Somebody spoke", and a quarter-turn wedge | The same |
| Clear | The report | The kind of set it sounds like, and an eighth |
| Plain | The report | The kind of set it truly is, and a sixteenth |

A voice's patch is its wedge alone. Each call is its own row, never gathered by square, and rows of one call
cross wherever rows already meet.

**A tick asks only so much, and the rest waits** (**decided**). What a line costs depends on the ground, and a
wall one column thick can make every line of a burst dear. So the work is counted: every block and column a line
reads, every room gone through, every row written. A tick has 275,000 of these (`voice::TICK_WORK`), and each
seat an equal share that no other seat can touch (`voice::Share`). In a tick a seat does, in this order:

1. asks the line to its Mast of the one call it makes;
2. looks on for cover (`voice3`), with at most a quarter of its share;
3. asks its listeners. The one whose turn came first goes first; of one turn, Masts, then Stakes, then units,
   each by row. Each is asked of everything it has not been asked of yet, by the tick it was said and then its
   hidden number;
4. counts the enemy Masts its calls carry to, for the air page, with what is left. These calls wait in a room of
   their own. When a Push ends, what still waits is counted before the recap is made, outside any tick.

A line that is begun is finished. A listener that is not done goes on from the same voice on the next tick. So
the true ceiling is 275,000, and for each seat the beginning of one turn, and one voice taken in, more.

- **Nothing is lost by waiting.** A call stays on the board until every listener has been asked, for up to a whole
  beat. Past that it makes way, and how many had not been asked is counted. The longest wait measured is
  113 ticks of a beat's 300 (section 2.1).
- **What is kept for each listener** (**decided**): the tick its last turn was done on, and the last voice it was
  asked of since, by tick and hidden number. Its turn comes on the first tick that is its own after the last one
  was done, so both are needed: with the voice alone, a listener due on tick 101 that is still asked on 109 would
  count as due on 111 and lose its place in the queue, and a match resumed there would go another way.
- **A machine that is no listener has no backlog** (**decided**). On every tick on which a machine is dark, powered
  down, off the air or not in play, its last turn counts as done on that tick. So one that is lit again, or new,
  begins from that tick: it never hears a voice made before it could listen, and what it had not been asked of
  when it went dark is gone, as with one that has fallen.
- **Two machines of one holder in one square have one ear,** the first's (`is_a_second_ear`,
  `crates/sim/src/world/ears.rs`). After each tick's asking the others take the first's place on the board, unless
  their own is already further on. So when the first falls, goes dark or walks off, the next goes on from where
  the square's ear had come to: the holder misses nothing, and no machine is asked of one voice twice.
- **What decides the answer:** the call as it was made, its place, loudness and aerial among it; and, **at the
  asking**, the ground as it then stands and the listener where it then stands, with the aerial it then has. The
  ground at the making would mean keeping old ground, a copy for each tick with a crater. This is the rule of
  `ears1`, where up to ten ticks pass between the two. Here it can be a hundred, so **a crater or a walk during
  the wait can change the answer**: a listener that steps from behind a ridge hears a call made while it was
  hidden, and one that walks away may miss a call it stood close to. A listener that has fallen is not asked. A
  save holds the ground, the board and what is kept for each listener, so a match resumed in the middle of a burst
  asks the same lines on the same ticks.
- **What it tells a seat.** A call out of reach asks no line and costs next to nothing. One in reach that the
  ground hides costs its line, so a seat that hears its calls late can tell that the air within reach is busy,
  though not with what, or whose. It takes a program that reads the view on every tick, since a row's tick is
  when the call was made. No order avoids it: whether a call is heard is what the line finds out. A seat's
  delay never tells it of another seat's hearing.

**A holder drops its own voice by what it knows** (**decided**). Each voice on the board carries a mark for each
Stake that knows it for its own side's, one bit a beacon row, 42 at most. A holder leaves out a voice that one of
its Stakes is marked on.

- **When marks are set.** As a voice is made, for every Stake then in touch with its speaker. And as a unit that
  spoke in the field comes back in touch, for the Stakes it comes to: each set keeps the square and tick of its
  last two calls, and from `voice5` of its last two murmurs, for this. Two are enough for any wait. A set speaks
  once a beat, a voice leaves the board at a beat old, and a stretch as long as a beat touches two beats at most.
- **By square and tick, never by who spoke.** A mark goes on every voice of that square and tick. So a stranger
  speaking from the same square on the same tick is dropped too, and an own set that is out of touch is heard as a
  stranger would be. A broadcast that goes out through a Mast is known by the Mast's square.
- **It holds through the wait,** since the mark is on the voice and not on the speaker: the speaker may fall, walk
  off or speak again, and the group may be cut or joined, and each Stake still knows. A Stake that falls or is
  struck loses its marks, as its row may be used again.
- **A unit in the field** leaves out its own last two of each kind, and what its Stake is marked on, if it was in
  touch at that voice's tick or later. If the mark came after they parted, it leaves out a voice of its own side
  it had not been told of, which is the safe way to be wrong.
- **What it costs.** Two words a voice on the board and up to six more a set, 22 KB hashed at the fullest. Hearing
  tests one bit where it went through a list.

**The hidden number of a call** is given by the speaker's square, then its exact place, then loudness and kind
of set. It never goes by row or seat, and two calls alike in all four are the same to any listener. What makes
way in a full room, and the order of events, go by age and then by the patch's bytes.

**What time tells.** A voice is made when its speaker has news, so when it was heard says something, and is
meant to: watching who speaks is a trick `signals.md` section 4 names. What is sent about a stranger's voice is
rounded down to the beat, in every line and field. A program that reads the view each tick can still see on
which tick a row appears. **So it may learn two things more:** that two calls on one tick came from two seats,
since a seat makes one, and roughly which way a burst ran across the map. Neither is ever a field or a line, and
this plan does not claim they are hidden.

**A report is news, never an order.** It enters its holder as an unconfirmed look or a piece of news, by the
calls looks and news already use (`World::tell`, `World::learn`). `Word::Unconfirmed`
(`crates/sim/src/picture.rs`) keeps the last trusted look beside it. No gun fires on it.

**Three fields from the first call:** the claimed sender, the true sender and the bearing. The true sender and
the true kind of set are hashed and never sent, and no rule reads them. In M8 claimed and true are always equal,
and a restore refuses a save where they differ.

**A speaker is never told whether a stranger heard.** Section 5 has the whole list.

### 2.1 What it may cost

Limits: 3 seats, 312 units, 42 Stakes, 120 standing structures, any of them Masts. So at most 354 machines with
sets and 120 Masts: **474 listeners, 49 on the dearest tick**.

| Work | Worst count on a tick | Estimate |
|---|---|---|
| Hearing calls | 30 calls in a round (3 a tick), × 49 listeners = 1,470 pairs, and a `Rose` for each listener that hears | 0.4 to 0.6 ms |
| Hearing the tag's murmurs (`voice5`) | 30 in a round, × 17 of the listeners that can (Masts, and Stakes with a Spire) = 510 pairs | 0.1 ms |
| Writing rows | one a pair, 1,980, each into a full room of 16, 64 or 128 | not known; `voice0` times it |
| Making calls | 3 × one line to a Mast, and 3 × at most 80 enemy Masts for the air page | 0.1 ms |
| *From cover* (`voice3`) | one place a seat, × at most 162 known listeners = 486 pairs, over the ground each seat has learnt | up to 0.2 ms; `voice0`: up to 0.34, which is its quarter |
| Finding which of 354 sets have news | each holder's looks and rows gone through for each of its sets | left out at first; `voice0`: 0.05 ms, and next to nothing if a holder keeps its newest tick |
| Hashing the voice rows | 8,064 rows at the ceiling, as `ears1`'s | at most 0.17 ms, measured there |
| Hashing the rest | the board, 1,800 rows; 900 calls waiting for the air page; the call log, 384; the Mast roll, 240; 42 keys; 354 sets' last two calls and 312 units' last two murmurs; 474 places on the board; the medium bits | left out at first; `voice0`: with the voice rows, 0.2 ms |
| Taking in the reports calls bring | the round's calls of its own seat, for each of the 49 | left out at first; `voice0`: 0.15 ms, or 1.2 look by look |
| Announcing voices newly placed | each seat's room, once | left out at first; `voice0`: 0.01 ms |

**The bar, from what the tick can spare.** M7's certified worst is 13.3 ms at p99 and 5.9 ms mean, against 25
and 12.5 (item 393 (1)). Hearing guns adds at most some 1.2 ms to a tick. About 10 ms is left at p99 and 6 in
the mean, for step B, the link, the flying scout and M9. So step B may take **2 ms of the dearest tick, all of
it, its hash included, and 0.5 ms of the mean**. The figure held to it is the median of three runs, each the
fastest of its repeats, on an idle machine.

**It is held by counting, not by a worst load** (**decided**). No load found by searching is a ceiling: section
3's `voice0` says how one was broken by a wall. The counted work of a tick is bounded on any map (section 2), and
the budget is set so that the dearest tick of every load tried is at most about 1.7 ms. It reads 1.59 at most,
and 1.72 in the slowest of the runs.

**How long the last listener waits.** A set speaks once a beat, so at three seats a burst is 354 calls and 312
murmurs at most, one of each a seat a tick, and its work is a fixed sum: 30 to 34 million counts on the walled
maps tried, 23 to 27 on generated ground. A beat has 300 ticks' worth of budget, 82 million. That is for sets out of
earshot of each other. Sets of one page that hear each other share the beat, and the first to speak says it: a
crowd of 288 machines three voxels apart makes 134 calls in `voice2a`'s bench, and one 26 apart 318.

**Two bursts can meet.** One at the end of a beat and one at the start of the next make 236 ticks in a row with
calls, and the second begins while the first still waits. On the walled maps the two asked 60 to 67 million counts
and were done 247 to 269 ticks after the first call, 12 to 34 after the last. The next beat turns 182 ticks after
the last call, so a third burst finds nothing waiting on any load tried. The wait is what the work runs ahead of
the budget while the calls last:

| At three seats | Longest wait | Mean | Most voices waiting |
|---|---|---|---|
| One burst, generated ground | 9 to 14 ticks, 0.7 s | 4.5 ticks | 84 |
| Two that meet, generated ground | the same | the same | 84 |
| One, a wall one column thick, 6 high, beside the lines | 44 to 65 ticks, 2.2 to 3.3 s | 14 to 23 ticks | 390 |
| **Two that meet, the same walls** | **77 to 113 ticks, 3.9 to 5.7 s** | 21 to 34 ticks | 648 |
| One, the same walls, were nobody who speaks also a listener, which no match can do | 121 to 153 ticks, 6 to 7.7 s | 49 to 65 ticks | 570 |

With no backlog the longest is 9 ticks, a listener's turn. So **the longest wait a match was found to reach is
5.7 seconds**, and it is accepted as it is (**decided**).

**This proves no longest wait for every map.** A line reads at most some 1,400, and a map on which every line
did would outrun the budget. Then the board, which holds a whole beat, lets the oldest call go and counts it. The
dearest line found anywhere read 317.

**A wait past a second is reached only behind walls built beside the lines.** The choices, the first of them
taken:

- **As it is.** A row's tick is when the call was made, so what a seat reads is right, only late.
- **Homeward first:** every Mast and Stake before any unit, whoever's turn came first. Reports then reach home
  sooner and units wait longer. First come is no longer first heard.
- **A larger budget.** Each 0.1 ms more of the dearest tick buys some 20,000 counts more, and shortens the
  wait behind a wall by a few tenths of a second.

**What that margin does not say.** The certified loads hold no Sensor Spire (item 393 (2)), whose pulse took
0.93 ms in a development run. The development runs of item 390 (7) sat near the limit, at a p99 of 24.7 and 25.1
ms and means near 11, and item 393 does not explain them. So each sim lane prints its own figures beside its
base's, taken in one sitting.

**The mean is taken on a played load:** the gate's match with raids (`GateLoad`,
`crates/bench/src/g3/segment.rs`), with a lit Mast at every core and every commissioned Stake keyed, its units
told to say *enemy near, call, at once*. `voice2b` adds it, since nothing can play it sooner.

If the mean's figure is passed, or the wait proves too long in play, these cut the pairs, in order:

1. One reach test for each call against the map's 256 squares, kept with the call, so a listener in a square out
   of reach is never paired with it.
2. One ear for all of a group's Masts that stand in one square with the same aerial.
3. The tag's murmur every other beat.

### 2.2 P7, without a table

Appendix C of `signals.md` keeps a bit for each Mast and Stake pair. **Step B keeps none** (**decided**). The
sim asks one thing of coverage: does this Stake stand within reach of one of my lit Masts, once, as a key press
commits. A Mast covers a Stake when it would hear the Stake's shout clearly, as the bench already asks
(`covers`, `crates/bench/src/air.rs:876`). There is nothing to rebuild or to hash, and a dead Mast is silent on
the tick it falls.

**The gate stays as worded:** 200 Masts and what they cover, rebuilt within 1 ms. `ears0` measured 1.14 to 1.25
ms. With lines that skip ground by blocks (`voice0`) it reads 0.34 to 0.47 ms, so it is met. `voice0` prints it, and
what the game does ask, one key press against 120 Masts.

## 3. The lanes

Every lane has two reviews. Every sim lane adds its own work to `whole_ticks` (`crates/bench/src/air.rs`) and
prints the dearest tick of hearing and of its hash, and the gate's p99 and mean before and after, as development
figures. Every new vector is a `Reserved<T>` that `crates/sim/tests/allocations.rs` knows. Counts of what made
way are not hashed.

**Every contract lane owns, beside what it lists:** its `.proto` files, `crates/proto`'s generated tree,
`proto/buf.yaml`, and the goldens they move: `tests/golden/{proto,schema,docs}`,
`tests/golden/gateway/get_vocabulary` and the verifier's reports and catalogue. **Every sim lane** owns
`crates/sim` whole, `crates/bench/src/air.rs` with `crates/bench/tests/air.rs`, `sensing.md`,
`docs/agents/determinism.md`, and in the gateway the places that match every event kind (`held.rs`,
`strings.rs`, `surface.rs`), granted by name where another lane owns the rest. **A lane that adds a row, a press
or a condition** also owns `crates/plan-core/src/{vocabulary.rs,shape.rs,render.rs,strings.rs}`,
`crates/verifier`'s readers of it with `{strings.rs,catalogue.rs,lib.rs}`,
`crates/client-gdext/src/vocabulary.rs`, and the tests in `crates/gamectl/tests` and `crates/client-gdext/tests`
that pin the vocabulary. `voice6` leaves the shared three of the verifier to `voice5` until that lands.

### `voice0` — `crates/sim` and `crates/bench`: how loud, and what it costs

- **Branch:** `feat/sim-voice0`. Run 1, after `ears4`.
- **Lenses:** the turned sum at its edges, against a second working; whether the bench's load is truly the
  worst.
- **Owns:** `crates/sim/src/{air.rs,voice.rs,lib.rs}` (`voice.rs` new), `crates/sim/tests/voice.rs` (new),
  `crates/bench/src/{air.rs,lib.rs}`, `crates/bench/tests/air.rs`, `rules/`, the goldens the rules hash moves.
- **Builds:**
  - `voice`: the three reaches; the least loudness that is clear at a given Mast; the live beat; the order in
    which a seat's waiting sets speak, given its starting square. Pure functions, one type for each quantity.
  - **The Mast's height**: `structures.radio_mast.eye_height_voxels` and `top_height_voxels` go from 1 to 12.
    They stay equal, so what sees is seen: ground seldom stands between a Mast and what it hears, and seldom hides
    it from a machine within sight range.
  - The bench, on top of `ears1`'s ceiling of guns: the worst burst, 30 shouts in every round, so nothing falls
    out of reach early; 120 Masts, once round and once all dished toward the speakers; **a mock of the row
    writes** into rooms already full; the 510 murmur pairs; the *from cover* search; P7 as worded, and one key
    press against 120 Masts, with the new height in place of the marker at `crates/bench/src/air.rs:916`.
- **Does not build:** a table, or a caller in the tick.
- **Stop rule, written first:** section 2.1's bar. Over it, its three levers, before `voice2a` starts.
- **Acceptance:** `a_call_is_clear_at_its_mast_and_one_less_is_not`; `a_call_is_never_louder_than_a_shout`;
  `ground_makes_a_call_four_times_louder`; `a_dish_on_home_needs_a_quarter`;
  `nobody_waits_past_the_burst_when_the_beat_turns`; `rows_do_not_change_who_goes_first`.
- **The determinism chain:** a height moves a chain only where a Mast stands. One that moves is named.
  **Bumps:** the rules revision. **Contract PR:** yes. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's close: the height, 12; 24 and 192 voxels; the beat, 15 seconds. **Asks:**
  none.
- **Risk:** a soft load gives a good figure, as it did once: see below.
- **Built** (**decided** where it differs). Development figures on the owner's machine, Windows, idle: the median
  of three runs, each the fastest of its repeats (`the_burst_figures`, `crates/bench/tests/air.rs`).

  | A whole burst, everybody on everybody, its dearest tick | Whole tick |
  |---|---|
  | Generated ground, four seeds, 24 Masts or the dearest of every kind on one turn among them | 1.32 to 1.59 ms |
  | Walls of one column, 6 high, beside the lines, on three seeds, with the same | 1.46 to 1.54 ms |
  | Level ground | 0.68 to 0.73 ms |

  - **What was found.** The bar was first a sum of parts, then the worst joint load a search could find, which
    read 1.93 ms and was called the ceiling. A wall one column thick beside the lines made it 3.0 to 3.1, Masts
    whose rows put 24 of them on one turn 2.5 to 2.6, and two seeds not tried 2.05 to 2.2. A dearer placement
    can always be found, so the search is gone and the work is counted instead (section 2).
  - **Ground is skipped by blocks** (`crates/sim/src/sight/peaks.rs`): the highest top of each block of 8 and of
    32 columns, and a line steps over a block it passes clear above. The answer is exactly the walk's by columns
    (`crates/sim/tests/peaks.rs`). It is derived, never hashed or saved, and kept in `Surface`, which also says
    what a walk read (`Surface::walk`). Where little can be skipped it is dearer than the walk by columns.
  - **Its upkeep:** a chunk that changes has its blocks read again, so a top that falls falls. 64 craters in one
    tick add 0.14 to 0.17 ms to the 7 to 8 their chunks cost already.
  - **What a count is worth.** The weights beside a read (`LISTENER_WORK`, `PAIR_WORK`, `LINE_WORK`, `ROW_WORK`)
    were fitted to timed ticks of all the loads, until one count cost much the same on each: some 5 ns.
  - **What is counted that the first table left out:** which sets have news, the hash of the board, the call log,
    the Mast roll and the keys, cover over each seat's own learnt ground, and a call sent through a Mast.
  - **Rows and reports of one listener are written together,** in one pass over the room. This is the bench's mock:
    **the figures hold only if `voice2a` writes the real rows so.** One at a time costs some 0.6 ms more for rows
    and 1.1 for reports.
  - **The mean** is not answered. A budget that is spent on every tick would be over it, so how often a match is
    in a burst is `voice2b`'s to measure.
  - **P7:** 200 Masts 0.34 to 0.47 ms, under its 1 ms; it was 1.7 to 1.9. One key press against 120 Masts: under 0.01 ms.
  - The mock and its loads are in `crates/bench/src/voices.rs`, and the three figures and the budget are constants
    in `voice.rs`, not rows. Two sets of one seat on one exact place tie, and an id holds a row: `voice2a` parts
    them by what they are and what they say.

### `voice1` — `crates/sim`: on the air

- **Branch:** `feat/sim-voice1`. Run 2. It opens with a short section in `sensing.md`, beside 3.6.
- **Lenses:** determinism, rooms and refusals; what a set in the field knows, against what is true.
- **Owns:** the sim lane's list, and the goldens the snapshot's version moves.
- **Builds:**
  - **The key**, on each Stake's row: on the air or not, how many key presses it has had, and the page's length.
    Beside it, for each Stake of its seat whose page it has word of, the latest press it knows and the beats it knows
    used, a 64-bit word. A fresh press gives the Stake itself a fresh word. What others know of the older page stays
    until they are told of the new one.
  - **The set**, on each unit's row: which press of its Stake's its page is from, its copy of the used beats,
    and the beat, tick and square of each of its last two calls (section 2). A Stake keeps those too. A unit takes its page
    when in touch with its Stake, and their used beats are joined only when both are of the same press.
  - **Last touch.** What a speaker knows of home is as old as its last touch, and `BeaconTable::reported_at`
    cannot say: `open_reports` (`crates/sim/src/world/reports.rs`) sets it anew as each Push opens. Nor can a
    unit's `LastReport.left`: `LastReport::now` gives a unit built at a cut-off Stake the tick it was built, and
    the Keybearer has no last report. So this lane adds one tick of its own for each Stake and each unit, by
    section 2's rules, and leaves both of those as they are. `keep_reports` writes it for all that is in touch.
    The cable pass, which runs after it, shares it across each group as the joins then stand. Nothing resets it.
  - `World::put_on_the_air`, which only tests call until `voice2a`.
  - A Stake goes off the air when it falls or is struck from the roll, since its key stands on its commission
    (**decided**). A Mast's fall changes no key. A strip leaves the key: that Stake is in doubt already.
- **Does not build:** a sound, a report, a proto field, an award. No player can reach any of it, and the pull
  request says so.
- **Hashed and saved,** in blocks after the tables' rows that write nothing while no key was ever pressed:

| State | Room | A restore refuses |
|---|---|---|
| Keys | one a beacon row | a page of another length; a beat past it; a key on a Stake with no commission |
| Sets | one a unit row, one a beacon row | a page from a press its Stake has not had; a call in the future; the two out of order or on one beat |
| Last touch | one a beacon row, one a unit row | a tick in the future, and nothing else: a Stake's may be older than the Stake |

- **Cost a tick:** one row's work for each unit and Stake, and some 13 KB hashed at most. Printed.
- **Acceptance** (`crates/sim/tests/on_the_air.rs`, new): `a_strike_ends_the_key`; `a_ward_is_never_on_the_air`;
  `a_fallen_mast_leaves_every_key`; `a_fresh_key_clears_the_page`; `used_beats_join_when_a_scout_comes_home`;
  `an_old_pages_beats_do_not_spoil_a_fresh_one`; `a_stake_cut_off_across_a_lull_keeps_its_last_touch`;
  `the_keybearer_keeps_its_own`; `joined_stakes_share_the_latest`;
  `a_unit_made_at_a_cut_off_stake_knows_what_the_stake_knows`; `a_raised_stake_knows_what_its_keybearer_knew`;
  `a_scout_brings_a_stake_no_word_of_masts`; `a_save_on_the_tick_a_cable_is_cut_loads`; save and restore; each
  refusal; `a_tick_allocates_nothing`.
- **The determinism chain:** does not move. A moved chain is a fault. **Bumps:** the snapshot, three tags.
  **Contract PR:** yes. **Package:** no. **PLACEHOLDERs, asks:** none.
- **Risk:** state with no player on it can be wrong quietly. Its tests are written from `voice2a`'s worked
  cases.
- **Built** (**decided** where it differs): snapshot 43, tags 84 to 86; `crates/sim/src/on_the_air.rs`, and its
  passes in `crates/sim/src/world/on_the_air.rs`.
  - **One table of its own**, not columns of the Stakes' and units' tables, so those tables' blocks stay as they are.
  - **A match that never presses a key** hashes none of it, and yet every save carries last touch, since the first
    press must find it true. A flag, saved too, says whether any key was ever pressed. From then on all of it is
    hashed on every tick, though no Stake be on the air any more.
  - **A unit's copy names its Stake** beside the press: a unit homed anew out of touch still has the old Stake's page.
  - **The count of presses outlives the page** until the row is free, so an old page is known for one after a strike.
  - **A call keeps its tick and square.** The beat follows from the tick.
  - **In touch** is `speaks_for` on the holder, as the last reports have it. A unit counts at a Stake from the next
    decision tick, so its copy is up to that much behind.
  - **Two passes.** With `keep_reports`, before the tick's falls: what is in touch has this tick. After the cable
    pass: groups share as the joins then stand. A group that comes to speak for its seat only now has this tick
    from the next one, and through a join to home at once.
  - **Word of a page is each Stake's own.** The key keeps the presses and the length. What is known of a page, its
    latest press and the beats used, is a row for each Stake that knows it and each Stake it is of, 42 by 42 at the
    most, hashed and saved only where it is held. Home's word is what its Stakes know, so nothing is done when others
    come to speak for the seat.
  - **Word is gathered, then handed on:** units tell the Stake they are counted at, each group's Stakes share what they
    know through one of them, and then each unit hears. So no row's place changes anything.
  - **On a decision tick** the same is done for each unit at every Stake of its seat it stands by, by the rule its
    report goes by. What one group tells it there it tells the others on the next decision tick.
  - **A restore refuses more than the table says:** anything kept for a free row; rows out of order; a last touch of
    0, which is left out of a save; a page of no press, or at a Stake that does not stand; one page of two lengths; a
    copy or a word of another seat's Stake or of one never raised; a word held by a Stake that does not stand; a Stake
    that was keyed and does not know its own page; a Stake's calls where it does not stand or was never keyed; and any
    key, word, copy or call where no key was ever pressed. A copy or a word of a Stake that is gone is taken.
  - **Before the first press no chain and no golden can catch a wrong last touch,** since it is history that the hash
    does not hold. `a_resumed_match_keeps_the_same_last_touches_before_any_key` compares the table itself, a match
    played against one resumed, on every tick.
  - **`a_tick_allocates_nothing`** is `sets_and_keys_allocate_nothing`, in `tests/allocations.rs`, where the allocator
    that counts is.
  - **Cost, counted as it is done** (`World::air_rows`; `a_tick_at_the_limits_goes_through_no_more_than_this` holds it
    to a bound): at 42 Stakes on the air, each seat's all joined, and 308 units, each set with two calls behind it,
    29,803 bytes hashed, 4,760 rows gone through on a tick and 43,568 on a decision tick, most of those
    a unit held against a Stake, as its report already is.
  - **Left to `voice2b`:** the last touch a Stake takes from the one whose Mast answered its key.
  - **A machine that falls** hears and tells nothing from then on. What it told while in touch is known.
  - **For `voice2a` to know:**
    - Whether a beat is used is judged by the reader's own word: `OnTheAir::word(reader, stake)`, for any Stake of the
      seat as the reader and any as the page's. It is used only where that word is of the call's press and holds the
      beat. With no word, or word of another press, the call is read and every beat is taken as unused.
    - A call read teaches its reader what a machine standing there would: `OnTheAir::learn`. A later press than it knew
      takes the place of the earlier. A call from an earlier press is read and changes no word, since one word is kept
      for each page's Stake, so a second call on the same beat of that old page is read too.
    - A unit that heard a beat and comes home marks it heard there, though home's own ear has not had its turn.
    - A Stake struck or keyed anew out of touch takes no word from anybody.
    - A set keyed anew may not speak again on a beat it spoke on.
    - A unit as a reader has a copy of its own Stake's page only, and no word of any other.

### `voice2a` — the sim and the contract: the first words

- **Branch:** `feat/sim-voice2a`. Run 3, alone.
- **Lenses:** who learns what, and when; determinism, rooms and cost.
- **Owns:** the sim, contract and new-row lists; `rules/`; `surface/heard.rs` in the gateway; the chains and
  pins that move.
- **Builds:**
  - **The award.** At a settlement, a seat that holds `licences.radio_mast_beacons` standing Stakes, 3, its core
    among them, earns the licence: the spec's trigger, in `settle` (`crates/sim/src/licence.rs:267`).
  - **The key press**, `PressRow.KEY` (6), with the page's length. It takes `press_key_ms`, and
    `press_key_beat_ms` more for each beat. It fails `NotCommissioned` (new), or `NoMast` where no lit Mast of
    the seat's covers the Stake. That is one word for a Mast fallen, turned or walled off, and it is fair news:
    a hand is on site. Pressed again, it gives a fresh page. It hands the Stake word of home, by section 2.
  - **What may be said**, `InterfaceRow.set_say` (13), a setting of the Stake that outlives a change of writ:
    one list for the Stake, one for its units. An entry has *what*, *for whom* and *when*. This lane accepts
    `MURMUR`, and `AT_ONCE` or `ONLY_AT_HOME`. An empty list is silence, and is the default. A unit goes by the
    list it left with, in the kept records.
  - **The five kinds** (**decided**, where `signals.md` gives only the name):

| Kind | Said when, since this set last spoke |
|---|---|
| Enemy near | its holder has a new look at an enemy, by its own machines' eyes or a Sensor Spire's pulse |
| Under attack | it was hit. There is no window: a hit waits for the set's next fresh beat, and is told with the tick it was seen (**decided**; the window of `combat.under_attack_window_ms` is 10 s and a beat 15, so a hit soon after a call was never told) |
| Cable cut | its holder learnt of a cut (`NewsKind::CableCut`), the cut that parts it from home among them. A cut comes late in a tick, so it is said from the tick after |
| Target gone | a raider of its saw that its Attack's target Stake is gone, and struck it off. A raider in the field keeps the one it saw, and hands it to the Stake it reports at, until a Push opens |
| Commander hunted | it sees its own Keybearer, and an armed enemy unit or building within that enemy's weapon range of it. An enemy Stake is none: nobody knows which carries a gun |

  - **Speaking**, last in the programs phase, by section 2's rule, once the board is pruned. The combat phase
    then listens. The starting squares come from a new random stream, the fourth (`Stream`,
    `crates/sim/src/math/random.rs`). A set speaks if it is out of touch with its seat and its list names
    something new. A group cut off speaks through one Stake, the lowest id that is on the air, lit and has
    something to say, **by that Stake's list alone**. A call carries at most five items, in the list's order and
    then the freshest. What does not fit goes home on foot as today.
  - **Hearing**, on the ears' round, at gain 1. Machines share one ear a holder and square as now.
  - **The budget** of section 2: a `voice::Share` a seat, `Surface::walk`'s count and the four weights charged
    against it, and the order there. What is kept for each listener is kept beside its row, and by section 2's
    rules for one that is no listener and for a second ear. This lane has no cover, and gives that quarter to its
    listeners. A seat may pass its share by the beginning of one turn and one voice: its line, and then the row it
    is written in or the report it is taken in as, with the rows that goes through. Who has news is asked
    outside the share, once a tick, within each set's own rooms.
  - **A reader with no word of a page reads the call**, as section 2 says, and learns the page from it with that
    beat used, so a second call on it is not read. A Stake learns the page of any Stake of its seat; a unit in the
    field keeps only the page it left with.
  - **One listener's rows, and the looks and news its calls bring, are written one by one** (**decided**, by what
    was measured). `voice0`'s bench read 1.7 ms more that way than in one pass over each room. Built, all of step
    B stays under its bar without that pass (1.08 ms of the dearest
    tick and 0.26 of the mean at the most, below), so a second way to write a room is not kept beside the first.
  - **Voices heard**: `SoundKind` gains the kinds of set (a Stake, a Mast, a Keybearer, a scout, a raider, a
    drone) and "a voice, kind not known" for a faint one. They have blocks of their own, of `ears1`'s type and
    rooms, so a busy air never pushes gunfire out (**decided**). `ears2`'s scouts and `ears4`'s guards read
    both.
  - **The medium**: `Medium::{Told, Radio}`, one bit in each look and piece of news, zero while nothing came by
    radio. Step C adds the link. A look by radio is unconfirmed whoever said
    it, and becomes confirmed when the thing is seen or a unit brings the same look home. A cut heard by radio is
    told as a report and not as a cut found, and stays one when a unit carries it home. Once a machine of the
    seat's sees that cut, or brings word that one did, it is a cut found, told once, whichever was seen first; and
    no report replaces what was seen. A report's line says when what it tells was seen, as a find's does.
  - **What an unconfirmed word still sets off**, which `M9` must settle before a report can be false: a cut known
    by radio alone can send a build crew (`known_cut` does not ask how the cut is known), and a playbook's
    conditions count a look by radio as they count any other unconfirmed look. Nothing fires on either.
  - **Two small limits**: a cut a drone finds on the very tick its Stake is parted from home is told once more;
    and a Stake joined by cable to one parted later takes that one's last touch, so older news it had not said counts
    as told.
  - **The air page's counts**, hashed, for each Stake with its units: calls made, beats used, and calls that
    carried, at least faintly, to an enemy Mast its seat knew of, as it knew it **when the call was counted**. That
    is in the same tick, or later while the budget is spent. A Mast found or lost in between counts as it is then
    known, and so does the ground. A call is counted once and never worked again. Each waits in a room of its own,
    not in the call log, which holds 128 rows and could push it out. It goes on from the last enemy Mast it was
    asked about by that Mast's asset id, since a seat's list of them changes. As a Push ends, the waiting calls
    are finished before the recap is made, outside a tick: 900 calls of 80 Masts at the very most.
  - **The call log**, for the drawing and the recap's detail only: claimed and true sender, true kind, place,
    loudness, ticks said and told, and home's bearing where it took the call.
  - Events, private to a seat: a Stake put on the air; an own call the seat knows of; a report taken; a voice
    placed, by `ear_tight_squares`, as event 96 is for guns.
  - **The Ledger's words:** `W0726`, nothing is sent: this Stake is off the air, and no row here keys it, or one
    does and the press fails, since the seat has no Mast and queues none or nobody commissions the Stake before the press. A `KEY`
    at a Stake the snapshot shows off the roll, and that no row commissions first, is warned of by itself; a row
    of another list, a handler's say, may come first and is taken to. A Stake
    already on the air murmurs with no Mast, and is not warned of. And `W0721`'s beginner text says that a Stake with no cable home hears
    only what reaches it on foot **or, on the air, by radio**. Both are FULL's.
- **Does not build:** `CALL`, `SHOUT` and `FROM_COVER`, refused by name; a Mast's ear; a used beat that is
  anything but silent. `HeardPatch` has no voice yet, so the gateway leaves voice rows out and never calls one
  gunfire.
- **Hashed and saved, with rooms and refusals:**

| State | Room | Full | A restore refuses |
|---|---|---|---|
| The board, each row a call or, from `voice5`, a tag's murmur, with the aerial left out while every set speaks through a plain one, in the order of tick and hidden number, with the marks of the Stakes that know it for their own | 1,800: a beat of ticks, at 3 calls and 3 murmurs each. The fullest seen is 648. A row goes when every listener is past it, and at 300 ticks old, before anybody speaks, whatever is left to ask, which is counted | cannot be | over room; six items; a row 300 ticks old or in the future; rows out of order; a claimed sender that is not the true one; a mark for a beacon row with no Stake; an item that could not be kept as the look or news it becomes; a page no Stake of its seat had, or of another length than somebody knows it to be; and, among rows of one kind, two of a seat on a tick, or two of a set on one beat. Two of a set on two beats are right: a burst can cross the turn |
| For each listener, the tick its last turn was done on | one a beacon row, one a unit row, and from `voice2b` one a structure row | cannot be | a tick in the future |
| For each listener, the last voice asked since, by tick and hidden number, or none | the same | cannot be | one in the future, or not after the tick above. That it is not on the board is no fault: a voice goes once everybody is past it |
| Since when a set has had something to say; whether it is held over follows from that and its last call's beat | one a beacon row, one a unit row | cannot be | a tick in the future; one in a row where no Stake stands or no unit lives. That the set has nothing to say is no fault: a save is made after the tick, and what it had to say may have been struck off since |
| When each unit last left a Stake, and the target each Stake or unit was told is gone | one a unit row; one a beacon row and a unit row | cannot be | a tick in the future; one in a free row; a place off the map; a target that is no Stake |
| Calls waiting to be counted for the air page: tick, Stake, place, loudness and aerial, and the asset id of the last enemy Mast asked about | 300 a seat, a beat of calls | at a beat old a call makes way, and the page says how many were not counted | over room; a tick in the future or a beat old; out of order; two on a tick; a place off the map; a Stake with no air counts |
| Voice rows | 16 a unit, 64 a group, 128 a seat | the oldest makes way, counted | as `ears1`'s, and a kind of set on a faint row |
| The medium bits | one a row of what they mark | cannot be | a look by radio that is confirmed |
| The air counts | for each seat, twice its share of the beacon table, for one Push | a Stake with no row is not counted, and that is counted | over room; a Stake twice, or one that is not and was not the seat's; more beats than calls |
| The call log | 128 a seat, for one Push | the oldest makes way, counted | over room; a place off the map; a kind of set its sender does not carry; home's bearing that misses the place |
| What may be said | two lists of five on a Stake, one on a kept record | cannot be | a kind twice; an unknown value |

- **Acceptance** (`crates/sim/tests/voices.rs`, new; `licence.rs`, `list_rooms.rs`):
  - `a_scout_tells_a_forward_stake_without_walking_in`; `its_report_is_unconfirmed`;
    `nothing_fires_on_a_report`; `the_medium_outlives_every_merge_cut_and_join`;
  - `a_cut_cable_is_told_by_radio`, `a_hunted_commander_is_told_by_radio`, and a target gone in
    `a_force_that_finds_its_stake_gone_strikes_it_off` (`attack.rs`); `a_look_is_told_once`;
    `what_came_by_radio_is_not_passed_on`; `what_was_brought_is_not_said`; `what_is_told_at_home_holds_up_no_call`;
  - `home_reads_a_call_on_a_page_it_had_no_word_of`; `a_unit_reads_another_stakes_call_in_the_field`;
    `the_cut_that_parts_a_stake_is_told`; `a_hit_after_a_call_is_told_on_the_next_beat`;
    `what_is_seen_as_it_leaves_is_told`; `a_cut_heard_by_radio_comes_home_as_a_report`;
    `a_report_of_a_cut_mended_since_is_none`; `a_cut_told_by_radio_is_not_passed_on`;
    `a_cut_heard_of_and_then_seen_is_seen_from_then_on`; `a_cut_reported_home_is_found_as_it_is_brought`;
    `a_report_says_how_old_it_is`;
    `a_target_seen_gone_is_handed_to_the_stake`; `a_stake_that_falls_says_nothing_more`;
  - `silence_is_the_default`; `a_cabled_stake_says_nothing`; `a_dark_stake_says_and_hears_nothing`;
    `one_stake_speaks_for_a_cut_off_group`;
    `the_lowest_id_speaks_for_its_group_on_every_beat`;
  - `a_word_goes_on_the_running_beat_if_it_is_fresh`; `a_used_beat_waits_for_the_next_fresh_one`;
    `a_spent_page_is_mute`; `two_on_one_beat_and_the_first_is_read`; `keying_a_stake_again_deafens_nobody`;
  - `one_call_a_seat_a_tick`; `the_whole_burst_is_said_within_ten_seconds`, where no seat's burst delays another's
    and the air page counts every call; `a_crowd_in_earshot_shares_a_beat`; `two_bursts_that_meet_fit_the_board`, which
    saves and restores on its fullest tick;
  - `a_tick_spends_no_more_than_its_share`, behind a wall; `nothing_unheard_is_lost_by_waiting`:
    the rows a burst leaves with the budget are those it leaves with none, where no room is full;
    `one_seats_traffic_delays_no_other_seats_hearing`; `a_save_in_mid_backlog_asks_the_same_lines_in_the_same_order`:
    saved and resumed on every tick of the backlog, a crater among them, and the order in which listeners are asked
    compared as well as the chain, with one that was due on 101 and is still asked on 110 going before those due
    later; `a_call_a_beat_old_makes_way_and_is_counted`;
  - `a_stake_dark_and_lit_again_hears_nothing_said_meanwhile`, nor what it had not been asked of before;
    `a_new_unit_hears_nothing_said_before_it_stood`; `a_second_ear_that_becomes_the_first_goes_on_from_its_place`,
    the first having fallen, gone dark and walked off, in mid-backlog, with nothing missed or asked twice;
  - `an_own_call_is_never_a_strangers_after_a_wait`: two bursts that meet where the beat turns, behind a wall, each
    set calling late in one beat and early in the next, with speakers that fall, walk off and come back, and a
    cable cut and joined during the wait;
  - `a_mast_found_while_a_call_waits_is_counted_as_then_known`;
    which also holds that waiting counts are finished before the recap;
    `an_enemy_mast_struck_from_the_list_skips_no_other`; `a_mast_out_of_reach_does_not_end_the_count`;
  - `who_spoke_changes_nothing`: the speakers' seats swapped between two enemies, and then the speakers' rows,
    and the listener's rows and feed are byte-identical;
  - `of_two_on_one_tick_nothing_says_whose_is_which`; `the_first_turn_is_not_always_one_sets`;
    `what_a_saved_call_tells_could_be_kept`; `a_save_of_news_no_call_brings_is_refused`;
    `a_unit_knows_the_voices_its_stake_knew_as_it_left`;
  - `the_true_sender_is_read_by_no_rule`; `an_own_voice_is_dropped_by_the_marks_of_its_square_and_tick`;
    `an_own_voice_out_of_touch_has_no_label`;
  - `a_strangers_voice_is_only_heard`, with no kind where it is faint; `a_voice_has_no_disc`; `a_busy_air_pushes_no_gunfire_out`;
    `three_stakes_earn_the_mast`; `a_save_no_run_writes_is_refused`, each refusal; `every_save_of_a_busy_air_loads`;
    `every_column_of_the_air_is_hashed`;
    `voices_allocate_nothing`; the bar.
- **Measured** (`tests/air.rs`, `the_real_voice_figures`, by hand): three seats with 96 raiders and 12 Stakes each, all
  keyed, all hit on one tick, on generated ground. The same match with the lists empty is taken away, so the board,
  the hearing, the reports, the counts and the hash are all in it. Each is the median of seven runs,
  each the fastest of nine, and beside it the silent match less itself, which is the clock's alone:

| Machines held | Calls | Dearest tick | Mean | Silent less itself, dearest | Before the reviews' fixes: dearest, mean |
|---|---|---|---|---|---|
| 3 voxels apart | 130 | 1.08 ms | 0.26 ms | 0.81 ms | 0.85, 0.16 ms |
| 9 apart | 149 | 0.72 ms | 0.21 ms | 0.28 ms | 0.69, 0.17 ms |
| 26 apart | 318 | 0.58 ms | 0.16 ms | 0.37 ms | 0.67, 0.17 ms |

  The two codes took turns, with another program's work on part of the machine. The dearest tick is mostly the clock's:
  a tick here takes some 40 ms with nobody speaking, and a silent match less itself reads up to 2.0 ms in the six pairs
  of runs nothing heavy crossed. Three apart, two of the seven runs read over the bar, 2.5 and 2.7 ms, one of them with 0.55 ms in the mean, and there the
  silent match less itself read 1.8 and 2.0. The seventh pair was crossed by other work and read 2 to 15 ms, its silent
  match 2 to 16. The fixes do cost something: a reader with no word of a page now reads the call, so 7,920 calls are
  read and not 875 at 3 apart, and 1,464 and not 470 at 9. That is some 0.2 ms of the combat phase on the dearest
  ticks at 3 apart, less at 9, and 0.04 to 0.1 of the mean. It is what the rule asks for, and stays.

  The bar is 2 ms and 0.5. No Mast listens before `voice2b`, and no wall stands beside the lines here. With scouts in
  the raiders' place, and put back in their places every tick, the two matches differ by up to 1.4, 4.0 and 12.3 ms on
  ticks when scouts decide, in the programs phase. That is not the voices' own work: it is the pricing of scouts'
  walks. Every 40 ticks (`REPRICE_DECISIONS`) `survey::list_leaves_time` has `served_walk_ticks` price each scout's
  whole list, every scout on one shared decision. `main` has those ticks already; radio lengthens the lists. Nodes
  searched at the dearest tick, silent to said: 578,054 to 642,235 with 96 scouts a seat at 9 apart, 464,202 to
  751,157 at 26, and 82,203 to 155,402 with 24 scouts a seat at 26. Putting the scouts back does not cause it, and a
  real match can reach it. Its own lane, `survey-turns`, mends it right after this one: each scout has a pricing turn
  of its own, and a tick a cap of nodes, with the rest waiting in order.
- **The determinism chain:** the award moves every scenario in which a seat holds three Stakes at a settlement.
  No behaviour moves until a playbook names a key press, and the pull request shows it.
- **Contract PR:** yes. **Package:** yes. **PLACEHOLDERs** — owner, at S4's close: 3 Stakes; the press, 3 s and
  50 ms a beat; five items; the rooms; the page lengths. **Asks:** none. **Risk:** section 4.

### `voice2b` — the sim and the contract: calls home

- **Branch:** `feat/sim-voice2b`. Run 4, alone.
- **Lenses:** what a speaker far out knows, against what is true; cost at the ceiling.
- **Owns:** as `voice2a`, and `crates/bench/src/g3.rs` with `g3/`.
- **Builds:**
  - **`CALL` and `SHOUT`** in the say list.
  - **The Mast roll**: a row for each time a Mast of the seat's was finished, turned or lost: which, where, its
    aerial, from which tick and until which. A speaker cut off reads it **as of its last touch** (`voice1`), so "as
    last known" needs no copy in each unit. **A group that speaks for its seat does not read it as of now**
    (**decided**): a last touch says when a thing cut off last heard from home, and one that comes to speak for the
    seat, the core having fallen, has heard nothing by that. Such a group knows the Masts its seat's last reports tell
    it of.
    - **Not yet in the sim, and this lane's to settle first.** A structure has no last report of its own; the nearest is
      that of the Stake it is homed to (`BeaconTable::reported_at`). That tick is one for the whole seat: it is not
      made anew when others come to speak, so it still says what the fallen core had heard, and each Push that opens
      sets it to now. By it, B would know a Mast of C's that only the core was told of. What would say it rightly is,
      for each Stake, how lately it has word of each other Stake, shared as `voice1`'s words are, in the same pass
      (`World::groups_share`) and the same room, 42 by 42 ticks. A press now also gives the Stake the last touch of the one whose Mast
    answered.
  - **Lit Masts are dealt their turns by rank among their seat's lit Masts**, not by row in the structure table:
    ruins between them could put 24 of 120 on one turn. When a Mast falls or is lit the ranks move, and nothing is
    missed or heard twice, since each Mast goes on from its own place on the board. Its turn is then the first of its new ones after
    the tick its last was done on.
  - **Masts are listeners**, with gain 4, each for its own Stake's group. Home hears by a Mast only while that
    Mast's Stake speaks for the seat. When none stands, home has its Stakes' own small sets. A Mast always
    listens for itself.
  - **Heard gunfire by radio.** A noise its holder has not told goes as an item under *enemy near*, and arrives
    as a heard row with the medium radio.
- **Hashed and saved:** what is kept for each listener, for the structure rows, as `voice2a` has it for the others; and
  the Mast roll, for each seat twice its share of the structure table, 80 rows at three
  seats and 120 at two. Standing Masts always fit. Past it, the row ended longest ago makes way and is counted.
  A restore refuses a row over room, one that ends before it begins, two standing rows of one Mast, and a
  standing row with no Mast.
- **Acceptance:** `a_scout_far_out_tells_home_what_it_sees`; `home_is_deaf_without_a_mast`;
  `two_sets_still_murmur_when_the_mast_is_gone`; `a_call_to_a_fallen_mast_is_unheard_and_nobody_is_told`;
  `a_stake_cut_off_across_a_lull_calls_the_mast_it_knew`; `a_stake_keyed_under_a_new_mast_can_call_it`, with a
  Keybearer that set out before the Mast stood; `a_unit_made_at_a_cut_off_stake_does_not_know_a_newer_mast`;
  `a_stake_raised_out_of_touch_calls_the_mast_its_keybearer_knew`;
  `a_mast_cut_off_from_home_tells_home_nothing`; `a_stranger_nearer_than_home_hears_it_better`;
  `ruins_put_no_more_than_their_share_of_masts_on_one_turn`; `a_mast_that_changes_its_turn_misses_no_call`;
  `a_spires_find_goes_home_by_radio`; `shots_heard_go_home_by_radio`; `who_spoke_changes_nothing` again at every
  reach; each refusal; the bar.
- **The determinism chain:** none moves. **Contract PR:** yes. **Package:** yes. **PLACEHOLDERs, asks:** none.
- **Prints:** the mean on section 2.1's played load, added here, and the longest wait on it and on `voice0`'s
  bursts.
- **Risk:** the dearest tick is this lane's. `voice0` has it first.

### `voice3` — the sim and the contract: dishes, and from cover

- **Branch:** `feat/sim-voice3`. Run 5, beside `voice4`.
- **Lenses:** the walk to cover, against what a unit was sent to do; what an aerial tells a stranger who sees
  it.
- **Owns:** the sim, contract (no `gateway.proto`) and new-row lists; `rules/`.
- **Builds:**
  - **The aerial**, `InterfaceRow.set_aerial` (14): at the visited Stake, on itself or on one Mast of its own by
    its voxel, as `Turn` names a Sentry; round, or a dish and one of eight directions. It costs
    `structures.dish_cost_dollars`, draws `structures.dish_draw_kw` more, and takes
    `interface_times.set_aerial_ms`. Back to round is free.
  - The shape in every sum, both ways. A dished Stake listens for itself, and another machine in its square
    listens round. Turning a Mast adds a row to the roll.
  - **A look at a Stake or a Mast keeps its aerial** as it was seen, for *from cover* here and the Ledger in
    `voice6`.
  - **From cover**, the third *when*. The test: no enemy Stake or Mast this set's holder knows of would hear the
    call even faintly, each as last seen, and one whose aerial was never seen taken as facing it. This is the
    Ledger's own rule in `signals.md` section 3, enemy units left out as there.
    - A Stake speaks when the test holds on a fresh beat, and otherwise stays silent.
    - A mobile unit tries where it stands, then the middles of the eight squares about its own, nearest first,
      ties to the lowest square. It walks to the first that passes and that `Graph::connected` joins to it,
      speaks there, and goes back to its work. With no such place it carries the news home. A raider on its way
      in never breaks off for cover (**decided**).
    - **Which ground:** for a unit in touch or out of it, its seat's known graph (`World::graph`), as its walks
      use today, and the line over that ground with what the unit has learnt itself laid on it. If the way
      proves shut, it gives up and carries the news home.
    - Each seat tries at most one place a tick, for its waiting units in the order of section 2, with at most a
      quarter of its share: a place not settled in a tick is gone on with in the next, from the listener after the
      last asked, in order of asset. So a search takes nine ticks or somewhat more when one looks, and no seat's
      search delays another's.
  - **For `voice6`, which cannot touch the sim:** a read of one seat's ground from a decoded snapshot's `ground`
    rows (`GroundFile`) laid over the generated map (`Made`, `crates/sim/src/ground.rs`). It builds no world. A
    test holds it equal to `World::ground_of`.
- **Does not build:** a dish for a unit; any loudness a player picks.
- **Hashed and saved:** an aerial for each beacon and structure row, in a block of those not round, and one
  beside each look; for each unit, the places tried, the listener last asked about the one in hand, and the square
  it walks to. A restore refuses a dish on
  anything but a Stake or a Mast, a direction past eight, and a walk to cover by a unit with nothing to say.
- **Acceptance** (`crates/sim/tests/aerials.rs`, new): `a_dish_on_home_is_unheard_from_the_side`;
  `a_dish_hears_its_own_units_at_half`; `two_dishes_face_to_face_reach_four_times`;
  `a_dish_does_not_change_what_guns_are_heard`; `only_a_hand_turns_it`; `a_scout_calls_from_behind_the_ridge`
  (`signals.md` section 6); `cover_counts_only_listeners_it_knows_of`; `an_aerial_never_seen_faces_you`;
  `no_cover_across_a_wall_it_cannot_pass`; `a_scout_with_no_cover_walks_home`;
  `a_raider_does_not_turn_back_for_cover`; `each_seat_searches_on_its_own_share`;
  `a_snapshots_ground_is_the_worlds`; each refusal.
- **The determinism chain:** none moves. **Contract PR:** yes. **Package:** yes. **PLACEHOLDERs** — owner, at
  S4's close: the dish's price, draw and time. **Asks:** none.
- **Risk:** a scout that keeps walking to cover scouts nothing. It moves only with something new to say, at most
  once a beat. The nightly runs are printed before and after, recorded and not tuned.

### `voice4` — `crates/gateway` and `gateway.proto`: what a seat is told

- **Branch:** `feat/gateway-voice4`. Run 5, beside `voice3`.
- **Lenses:** what a seat can learn, from order, count, timing and absence too; additive, inside the answer's
  cap, and old saves.
- **Owns:** the contract list, for `gateway.proto` alone; `crates/gateway`, whole but for `voice3`'s grant; the
  view, feed and recap goldens with their Godot copies; the external seat's text in `crates/gamectl` and its
  tests; `docs/agents/contracts.md`'s line on the save format.
- **Builds:**
  - **The view.** `HeardPatch.Kind.VOICE` (2), and the kind of set, absent on a faint one.
    `RememberedContact.medium` (13). On the seat's own Stakes only: on the air or not, the page's length and the
    fresh beats left. `GetViewResponse.calls` (11): the seat's own calls **that the seat knows of**, each with
    who spoke, its place, its reach, and the radii at which it is clear and faint to a plain set.
  - **When an own call is known** (**decided**): as it is made, if the speaker is in touch; when its report is
    taken; otherwise in the next Lull, with the rest of the seat's own things (item 351 (4)).
  - **The feed:** "Reported by radio at 3:40, seen at 3:31: raiders near B4", in the wording late news has; "A
    voice heard about square C6", its time rounded down to the beat; "B4 is on the air, 32 beats."
  - **The recap's air page** (`GetRecapResponse`, 17), one row a Stake, from the sim's own counts: "B4 called 6
    times on 6 beats; 2 calls carried over a Mast you know of", and "1 call was not counted" where one made way.
  - The briefing and `gamectl`'s text say all of it in words. The last Push's record keeps the air page, so the
    save format moves, and an older save loads without one.
- **Does not build:** anything about an aerial. Every ring is round until `voice6`, which stands on `voice3`;
  between the two, a dish's rings are left out and not drawn wrong.
- **Acceptance:** `a_voice_goes_out_with_no_name_owner_or_number`;
  `the_answer_is_the_same_whichever_enemy_spoke`; `a_voices_time_is_its_beat`;
  `a_call_not_known_at_home_is_not_in_the_view`; `nothing_says_a_stranger_heard`;
  `the_air_page_counts_only_masts_the_seat_knew_of`; `the_air_page_is_whole_though_the_log_let_calls_go`;
  `an_enemy_stake_is_not_said_to_be_on_the_air`; `a_faint_voice_names_no_kind`;
  `an_older_save_loads_without_the_air_page`; the cap with every list full; `buf breaking`.
- **Contract PR:** yes. **Package:** no. **PLACEHOLDERs, asks:** none. **Risk:** a leak by arrangement. Section
  5 is this lane's checklist.

### `voice5` — the sim and the contract: go-codes, a voice near me, and the kin tag

- **Branch:** `feat/sim-voice5`. Run 6, beside `voice6`.
- **Lenses:** a code that counts when it should not, or that commands; the bounds on conditions.
- **Owns:** the sim, contract (no `gateway.proto`) and new-row lists; the gateway's words for a failed step;
  `tests/golden/interpreter/guards`, whose broadcast now fails for another reason, and that folder's README.
- **Builds:**
  - **The `go_code` broadcast works.** `Action::Broadcast` compiles today and always fails `NoMast`
    (`crates/sim/src/interpreter/exec.rs:1015`). It now speaks, on the core's page, with a new field for its
    reach (`BroadcastStep`, 5). It fails `NotOnAir` while the core is off the air. On a used beat the step waits
    for a fresh one, under its own time limit.
  - **From where.** A Keybearer that stands by a Stake which speaks for the seat, and whose group has a lit
    Mast, speaks **as that Mast**: from the Mast's place, with its gain, its aim and its kind of set. So a
    listener's wedge points at the Mast. That is how "the core's voice" goes out. Anywhere else it is a plain
    set, a Keybearer's.
  - **A code is a letter, A to P**, sixteen, as the link's words will have (**decided**).
  - **Rolling**, item 383 (10): it counts only heard clear, from a set of its own seat, on the beat it was said
    for.
  - **What waits on one:** `AttackLaunch.broadcast_received` (3), any one of whose three conditions launches;
    and `Condition.go_code_heard` (113) for the Keybearer's own route and handlers. A Stake remembers the codes
    its group heard since the Push opened, and the Keybearer its own. A code fires nothing by itself.
  - **`VOICE` in `heard_near`**, with `ears4`'s meaning of "near", surely near.
  - **The kin tag's murmur.** A unit that carries the tag gives one murmur a beat, on the air or not: the tag is
    its own small voice and needs no set. One a seat a tick, in section 2's order. Only a Mast hears it, or a
    Stake with a lit Sensor Spire (`radio-brief.md` question 10). It is a heard row of its own kind, with a
    patch and no owner. A unit's row keeps the square and tick of its last two murmurs, and the board marks
    them as it marks calls (section 2), so a holder can leave out its own.
  - **`E0602`** is raised at last: a broadcast, where the core is off the air and no row of the playbook keys
    it. Its words lose "and coverage at the place it is sent from" (`crates/verifier/src/strings.rs:900`), which
    a set on the air no longer needs.
- **Does not build:** `mark_target`, `threat_at` and `rally`, still refused (question 1); `accept_broadcasts`,
  which stays held. The gateway leaves the murmur's rows out until `voice6` gives them a name.
- **Hashed and saved:** each unit's last two murmurs, whose ticks a restore refuses in the future, out of order or on one beat; and codes heard, 16
  bits for each beacon row and each seat, cleared as a Push opens. A restore refuses a code at a Stake that is
  off the air.
- **Acceptance:** `a_raid_launches_on_its_go_code`; `a_stake_that_cannot_hear_it_waits_on`;
  `a_code_said_last_beat_is_stale`; `a_go_code_fires_no_handler_by_itself`;
  `a_go_code_through_a_mast_is_heard_from_the_mast`; `a_broadcast_with_the_core_off_the_air_fails_loudly` (in
  place of `crates/sim/tests/interpreter.rs:673`); `flee_from_a_voice_near_me`;
  `a_tagged_raider_is_heard_by_a_mast_and_not_by_a_scout`; `a_tag_murmurs_with_no_set`;
  `the_murmur_names_nobody`; `an_own_murmur_in_touch_is_left_out`;
  `an_own_broadcast_through_a_mast_is_left_out`; `murmurs_and_calls_together_fit_the_board`; the other payloads
  refused by name.
- **The determinism chain:** moves where tagged units stand within a Mast's hearing. **Contract PR:** yes, with
  one `ignore_only` block for two discharges (section 6). **Package:** yes. **PLACEHOLDERs:** none. **Asks:**
  question 1; it does not wait.
- **Risk:** the murmur makes a tagged raid easier to find, as ruled. The nightly runs are recorded.

### `voice6` — the Ledger's rings and warnings, and aerials told

- **Branch:** `feat/verifier-voice6`. Run 6, beside `voice5`; it lands second.
- **Lenses:** does any sentence or ring say what the seat does not know; what the worst playbook costs.
- **Owns:** `crates/verifier/src/{air.rs,estimate.rs,scope.rs,hash.rs}` (`air.rs` new), then
  `{strings.rs,catalogue.rs,lib.rs}` once `voice5` has landed, and `crates/verifier/tests`; the contract list,
  for `gateway.proto`; `crates/gateway`, whole but for `voice5`'s grant, with `tests/confinement.rs`;
  `docs/agents/no-dry-runs.md`; and every caller that hands the verifier its input:
  `crates/plan-core/src/verify.rs` with `verify/`, `crates/gamectl/src/{verify.rs,seat.rs}`,
  `crates/bench/src/{full.rs,quick.rs,shapes.rs}`, and their tests.
- **Builds:**
  - **Aerials, told:** the seat's own on `ViewEntity`; a remembered Stake's or Mast's as last seen, on
    `RememberedContact`, absent where none was seen; on each of the seat's own Stakes, that a Mast covers it, by
    the Masts and the ground the seat knows; a call's rings ahead and to the sides, with its aim. And the tag's
    murmur, `HeardPatch.Kind` 3, "a tagged machine".
  - **What the Ledger knows:** `Scope` gains the seat's Masts and aerials, its pages and fresh beats, and each
    enemy Stake and Mast it has seen, with its aerial. These are hashed as the rest of `Scope` is, so the report
    domain moves.
  - **The ground** is the seat's own, read at FULL from the snapshot `Input::decode_snapshot` already decodes
    once, by `voice3`'s read. A snapshot carries only the columns that differ from the generated map, so the
    caller also hands over that map (`Made`), once a match. It is a pure function of the seed, the seats and the
    rules, all of them in `report_hash`'s inputs already, so the hash still covers all that a report reads and
    `Scope`'s bytes do not grow by a map.
  - **With no ground,** `W0727` and `W0728` are not raised, and nothing is worked out over a flat map in its
    place. Bytes that are no snapshot already draw `W0707`. A caller with no match, `gamectl verify` among them,
    hands over no map and says in its own output that radio reach was not checked. The gateway always has one.
  - **The rings:** `METHOD_ESTIMATE_CALL` (73), open in a Lull only, with its phase gate before it parses. A
    place, a reach and an aerial go in. Out come the radii, ahead and to the sides; each known listener inside,
    with its strength; and whether home would hear it clear. It estimates one call and runs nothing.
  - **Three warnings, FULL's alone**, as `W0726` is:

| Code | Says |
|---|---|
| `W0727` | a call home from here falls short, by the Mast and the ground you know |
| `W0728` | enemy listeners you know of are inside this call's ring, named, with the strength each would hear |
| `W0729` | this page has fewer fresh beats left than the Push has beats, and is mute when they are gone |

  - "Lapsed" waits for M9, which gives it its rule (`m8-plan.md` section 3.1).
- **Cost:** 21 own Stakes at two seats, at most 162 known listeners: some 3,400 lines a FULL verify, 1 ms or so
  (estimate), against P1 FULL's 8.3 of 50 ms (item 393 (1)). QUICK does none of it.
- **Acceptance:** `an_unseen_dish_and_an_unseen_round_give_one_answer`, compared as bytes;
  `an_aerial_never_seen_is_taken_as_facing_you`; `a_listener_the_seat_has_not_seen_is_not_named`;
  `the_ring_is_the_sims_own_sum`; `the_ledger_asks_only_known_ground`; `quick_never_reads_the_air`;
  `another_ground_is_another_report_hash`; `with_no_ground_no_reach_is_claimed`;
  `the_estimate_answers_only_in_a_lull`; one case a code; `the_verifier_never_ranks` still holds.
- **Contract PR:** yes; it deletes `voice5`'s `ignore_only` block. **Package:** no. **PLACEHOLDERs, asks:**
  none. **Risk:** a warning that names what only the sim knows. The byte tests are for that.

### `voice8` — `crates/operator`, `doctrine.proto` and `library/`: Easy speaks

- **Branch:** `feat/operator-voice8`. Run 7.
- **Lenses:** does it play only through what it is told; does it get stuck.
- **Owns:** `crates/operator` with `tests/confinement.rs`, the contract list for `doctrine.proto`,
  `crates/proto/src/doctrine.rs`, `crates/plan-core/src/{doctrine.rs,strings.rs}`, `library/`, and the pins
  AGENTS.md section 6 names for a lane that changes the operator's output, the client's wizard pins among them.
- **Builds:** two plays: `raise_radio_mast` (18), at the core, when the seat holds the licence and has no Mast;
  and `key_stakes` (19), which keys each commissioned Stake the view says a Mast covers (`voice6`) that is off
  the air, or whose fresh beats are fewer than the longest Push's 32. It takes a page of 32 beats, and sets the
  units' list to *enemy near, call, at once*. Easy plays both, after its cables. It fits no dish, sends no
  go-code and reads no voice. A report by radio bars none of its plays, as any unconfirmed look does not.
- **Does not build:** any tuning, by the owner's word on balance; cards in the other shipped doctrines.
- **Acceptance:** `easy_raises_a_mast_and_keys_a_stake`; `easy_keys_again_before_a_page_runs_out`;
  `easy_still_plays_with_no_licence`; `easys_scout_reports_before_it_is_home`; `easy_is_its_own_doctrine`; the
  nightly runs before and after, recorded.
- **Contract PR:** yes. **Package:** yes. **PLACEHOLDERs, asks:** none. **Risk:** a commission, a key and a
  cable compete for one Keybearer's time. The play goes after the ones that win ground.

### `voice7` — `crates/client-gdext` and `godot/`: the air, drawn

- **Branch:** `feat/client-voice7`. Run 8.
- **Lenses:** the decoder of the new answers; does any drawing say more than was sent.
- **Owns:** `crates/client-gdext`, whole, `godot/`, `docs/agents/client-pieces.md`, and two more shots in
  `xtask/src/main.rs`'s `SHOTS` with their goldens.
- **Builds:**
  - **In a Push:** an own call as two rings going out, with a petal where one was sent; a stranger's voice as a
    pale wedge, and a lit square where the row is tight, in `ears5`'s drawing with a second colour and the kind
    of set's mark; a radio contact dashed. The dome of an own Stake dims while a call sent as that Stake's shout
    is on screen: **drawing only** (**decided**).
  - **In the editor:** the key press, the say list as three choices a line, the aerial as a compass of eight,
    the rings from `METHOD_ESTIMATE_CALL`, the fresh beats, the go-code letter, and the air page in the recap.
  - It works out no beat, radius, reach or speaker: each is a field it is sent. **So two things in the briefs
    are cut:** the Mast's tip does not blink on the beat, and a stranger's dome does not dim, which would say
    who spoke.
- **Acceptance:** `a_voice_with_no_kind_is_drawn_with_none`; `a_ring_is_drawn_as_sent`; `client_check.gd`'s
  `_check_the_air` and `_check_the_say_list`; `tests/no_arithmetic.rs`; the watch check by hand; two shots.
- **Contract PR:** yes. **Package:** yes. **PLACEHOLDERs:** colours and times, owner, at S4's close. **Asks:**
  none. **Risk:** clutter; one ring a call, gone in two seconds.

## 4. The riskiest lane

**`voice2a`.** Three things can go wrong, and two would look like success:

1. **It tells on a speaker.** By a row number in an order or a tie, a row left out because the sim knows whose
   voice it was, or a word that reaches a holder whose ears heard only a faint one. The swapped-speaker test
   compares bytes, here, in `voice2b` and in `voice4`.
2. **A report becomes trusted.** A radio look that loses its medium bit in a merge would be confirmed, and guns
   would fire on it. The bit moves in the same call as the look, in `world/picture.rs`, and a test drives every
   merge, cut and join.
3. **It costs too much.** The budget of section 2 bounds the asking, on any map. What it does not count, a second
   pass over a room or a second hash, still adds up, so the bar is printed again.

Next is `voice3`, because a machine that walks to be unheard is a new reason to move.

## 5. What a seat may be told, and what it may not

| New message, count, order or time | May be told | Must not be told | How it is held |
|---|---|---|---|
| A stranger's voice | That one was heard, its patch, its strength, and from *clear* the kind of set | Its seat, its name, its place, how loud it was, which reach it used, what it said | No such field. A faint row holds no kind at all |
| When it was heard | The coarse age `ears3` sends, and in the feed the beat | The tick, in any field or line | Rounded where it is sent. The view changes when the row arrives, and section 2 says so |
| Two voices | Two rows, in `ears3`'s order | That they were one speaker, or two | No number goes out. Order and ties go by square and patch. Rows alike in patch, kind and strength are one row |
| The order and ticks of a burst | To a program that reads every tick: that two calls on one tick came from two seats, and roughly which way a burst ran | Rows in the tables; either of those as a field or a line | Waiting sets go by square and place, from a square drawn afresh each beat |
| An own voice not read: faint, or on a used beat | An unlabelled voice, as a stranger's | "That was yours" | Dropped only by the marks of its own Stakes, set by square and tick (section 2) |
| An own call | That it was made, once the seat knows; that home read it | Whether a stranger heard, or how many | Never in the view, feed, recap, briefing or a refusal |
| A call to a Mast that has since fallen | Nothing during the Push | That it was wasted | The call is absent, like any the seat does not know of. In the Lull the seat may work it out from its own things |
| "Carried over a Mast you know of" | The count, by the Masts as the seat knows them when the call is counted, and how many calls were not counted | That a Mast not yet found, or a dish not yet seen, was there | Counted once, from what the seat knows at that moment, and never worked again |
| Fresh beats | What the seat knows its own sets have said | What a stranger has learnt | During a Push, a set out of touch shows its last report's count |
| A ring, and `W0728` | Enemy Stakes and Masts the seat has seen, as last seen | That there are others; which way an unseen dish faces; whether a Stake is truly on the air | Unseen aerials all count as facing you, and every seen Stake as listening. The answers are byte-identical |
| *From cover* | Where the seat's own unit stands, once it is told | That a listener its seat does not know of is near | The test reads the holder's looks alone |
| A press that failed | `NoMast`, one word for fallen, turned or walled off | Which of the three | The Keybearer is there, so that it cannot join is fair news |
| A Mast's voice, heard by a stranger | That a Mast spoke. Only a broadcast goes out through one, so a listener can work out that a Keybearer spoke through it | Which seat's, or where the Keybearer stands | The kind of set is the Mast's, and so is the place |
| A Mast covers an own Stake | By the Masts and ground the seat knows | That a Mast out of touch has fallen | Worked out from what the seat knows, as the rings are |
| A broadcast | That it was said, or `NotOnAir` | Whether anybody heard it | It succeeds, heard or not |
| A go-code | That a Stake in touch took it | Which Stakes out of touch did | Told with that Stake's next report |
| The Mast's licence | Its own award | Another seat's, or its count of Stakes | As the other licences |
| No Mast at a settlement, to a seat that believes it holds three Stakes | That one of them has fallen, which it can work out | Which, where, or by whom | Nothing is sent: the licence is simply not there. Not new in kind: every award already tells its seat what was counted |
| A Mast, seen | That it stands, and its aerial | Its page, whom it hears, or that home is deaf | No such field |
| The tag's murmur | "A tagged machine", with a patch | Its owner, or that it answered a challenge | Its own kind, once a beat whatever the unit is doing |

## 6. The proto

Checked in the `.proto` files at `d678c0ce9`, and against `ears3`'s branch. All additive.

| Lane | Message | Number | State today |
|---|---|---|---|
| `voice2a` | `PressRow.Kind.KEY`; `PressRow`: page beats | 6; 2 | free. 3 is left for M9's used beats |
| `voice2a` | `InterfaceRow.set_say` | 13 | free |
| `voice2a` | `InterfaceTimes`: `press_key_ms`, `press_key_beat_ms`, `set_say_ms` | 18 to 20 | free |
| `voice2a` | `Licences.radio_mast_beacons` | 2 | free |
| `voice2a` | `RulesTable.radio` (the reaches, the beat, the page lengths, items a call, the rooms) | 33 | free |
| `voice2b` | *for whom*: `CALL`, `SHOUT` | the next in `voice2a`'s enum | |
| `voice3` | `InterfaceRow.set_aerial`; *when*: `FROM_COVER` | 14; the next in its enum | free |
| `voice3` | `Structures`: the dish's price and draw; `InterfaceTimes.set_aerial_ms` | 25, 26; 21 | free |
| `voice4` | `HeardPatch.Kind.VOICE`, and a field for the kind of set | 2; 7 | free after `ears3` |
| `voice4` | `GetViewResponse.calls` | 11 | free after `ears3` takes 10 |
| `voice4` | `RememberedContact.medium` | 13 | free |
| `voice4` | `ViewEntity`: on the air, page, fresh beats | 43 to 45 | free |
| `voice4` | `GetRecapResponse.air` | 17 | free; 8 to 15 held |
| `voice5` | `AttackLaunch.broadcast_received` | 3 | **held: a discharge** |
| `voice5` | `HeardNear.Sound.VOICE` | 2 | **held by `ears4`: a discharge** |
| `voice5` | `Condition.go_code_heard` | 113 | free, beside the held 110 to 112 |
| `voice5` | `BroadcastStep`: its reach | 5 | free |
| `voice6` | `HeardPatch.Kind`: a tagged machine | 3 | free after `voice4` |
| `voice6` | `ViewEntity`, `RememberedContact`: the aerial | 46; 14 | free after `voice4` |
| `voice6` | `ViewEntity`: a Mast covers it | 47 | free after `voice4` |
| `voice6` | `METHOD_ESTIMATE_CALL` | 73 | free, after 72 |
| `voice8` | `StewardPlay`: two plays | 18, 19 | free |

**The `ignore_only` blocks.** `ears4` leaves one, for the numbers it discharges, and `voice2a` deletes it.
`voice5` adds one for its two, and `voice6` deletes that.

**Left alone:** `MandateSettings` 3 and 4 (`report_kinds`, `accept_broadcasts`), `Condition` 80 to 89 and 110 to
112, and `Playbook` 8, where M9's book would go. `BroadcastStep`'s comment, which says the engine stamps a
sender and a Mast, is corrected by `voice5`: the stamp is what the message claims.

## 7. Questions for the owner

None stops a lane.

**1. What do the other three broadcasts do?** The spec lets a Keybearer send *mark target*, *threat at*,
*go-code* and *rally*, and no document says what the first, second and fourth do. Radio carries news and never
orders, which leaves them little.

- **(Recommended) *Threat at* becomes a place to look; the other two are retired.** A Stake that takes one
  treats that square as a tight patch it heard: a scout goes, and a guard may. No gun fires on it. From M9 an
  enemy may say it falsely. *Mark target* would be a second way to say it, since nothing may fire on an
  unconfirmed mark. *Rally* tells machines where to go, and that is an order. *Downside:* two names in the spec
  go unused.
- **Go-code alone.** The smallest. *Downside:* the Keybearer's voice does one thing in M8.
- **All three.** *Mark target* as an unconfirmed mark, which a card can only hold its fire on, and *rally* as a
  new staging point. *Downside:* rally breaks "news, never orders", and needs a ruling of its own.

**2. When may a player write their own page of channels?** You picked a book the Ledger issues and the player
may rewrite (item 360 (1)). In M8 nobody can tell one channel from another: reading a used beat and static on a
channel are both M9's.

- **(Recommended) With M9.** In M8 the player sets how long a page is, and the Ledger issues the rest.
  *Downside:* the editor has no channels to arrange for one milestone.
- **In M8.** *Downside:* up to 64 channels a Stake to fill in that change nothing, and a form that may prove
  wrong once M9 is played.

**3. May a used beat be anything but silent before M9?** `m8-plan.md` has M8 offer *silent* or *true*, with
*bait* in M9. *True* means going on speaking when a stranger may read it, and in M8 no stranger can.

- **(Recommended) Silent alone in M8, and all three in M9.** In M8 *true* would cost nothing, so it would always
  be right, and the player would learn a habit M9 punishes. *Downside:* a spent page is mute, with no way round
  it but another visit.
- **Silent or true in M8, as the plan has it.** Forward Stakes never fall mute. *Downside:* a choice with one
  right answer, and pages that mean nothing until M9. If you pick this, `voice2b` adds it.

## 8. The choices made here

| Point | Choice, and why |
|---|---|
| One call a seat a tick, and no slot | A word goes when there is news. The cap bounds the tick, and one seat's talk never delays another's |
| Calls heard on the ears' round | The same work spread over ten ticks, by built code; half a second later, and more only when the budget is spent |
| The tick's asking has a budget, and the rest waits | It holds on any map. A searched worst load does not |
| The ground at the asking, not at the making | The other needs a copy of old ground. The gap is ten ticks, or a hundred while the budget is spent, and a crater or a walk in it can change the answer |
| Only sets on the air hear voices | The design's words. A seat with no Mast has never joined the air |
| Home ignores a second use of a beat | The design's rule. It costs a report when a scout and its Stake speak unheard by each other |
| Every own set reads every own page | The Ledger issues them all until M9 |
| Voice rows have rooms of their own | A burst could fill a seat's 128 rows at once |
| Home's Masts from a roll, read as of the last touch | "As last known" with nothing copied into 312 units |
| A dark Stake is silent altogether | `signals.md` says a dark Stake cannot shout; a set needs power (`ears1`) |
| A shout costs no power | The dome's dimming is something to see. A price would be a new rule |
| A raid's walls are not told by radio | A call carries contacts. Ground goes home on foot |
| The core counts among the three Stakes | The spec says beacons held, and the core is one |

**Where this leaves `m8-plan.md` and `signals.md`:**

- No coverage bits. P7's gate stays as worded, and is met (section 2.2).
- Channels, *true* and "Lapsed" wait for M9 (questions 2 and 3).
- Appendix C's slot fixed by a set's id is gone. A set speaks when it has news.

- `signals.md` has a list for each Stake. A group cut off speaks by one Stake's list, the lowest id that can
  speak, since the rest would say the same.
- **The Keybearer reports no sightings by radio.** It has no say list, and its broadcasts are its only voice.
  What it sees goes home by its walk, and in step C by the link.
- The kin tag's murmur comes from units with no set, and with go-codes rather than with the first calls.

## 9. What step C gets

A medium with room for a third value; sixteen go-codes and what waits on them; reports with a claimed sender, a
true one and a beat, which a tally vouches for; a count of calls for each Stake; and each Stake's and unit's
last touch, which says what an end knows. Two things do **not** carry over: a link word is confirmed, so it
never takes the radio's path into the picture, and a pairing has no reach, so nothing of the sum applies to it.

M9 gets the used beats of both ends, a true sender kept from the first call, and a page whose channels it can
add. It also takes the off-the-page test, with the count of reports set aside.
