<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Study and tampering: how a seat earns algs, and how a commander's hand undoes them

This is the design of research and of tampering: how a seat earns the judgements its machines may
use, what spoils that record, and what an enemy commander's hand can do to a seat's machines. It
answers point 46's research question and the five rounds of questions that followed it, all
recorded in `decisions-log.md` item 290. It is planned for S4's second half, as milestones M5
(research) and M6 (tampering) of `s4-plan.md` section 8, on the card grammar of the point-46
answer (item 290 (1)) and the holdfast design (`holdfast.md`). Tampering is built as a milestone
of its own, apart from the radio batch, as the owner ruled (decisions-log item 309 (2); section 7).

Every rule here carries one of four labels, as in `holdfast.md`:

- **Ruled**: the owner's answer, quoted exactly in item 290 with its part number. The owner's
  words are quoted there, not here.
- **Directed**: a factor or a direction the owner suggested, which the design follows without
  the owner having ruled its form.
- **Decided**: the main session's design or engineering decision, made on those rulings, or its
  answer to a question the owner asked. The owner can veto each one.
- **Held**: not decided. Section 9 lists every held question.

Research is partly built. M5's `study0` to `study4b` (decisions-log items 324 to 330) built the
Proving House and the record, the algs as card words, the kin tag, what the Ledger, the editor
and the briefing say of them, a Stake's study on the view feed and in the recap, the client's
House panel, book badge and lock kinds, and Easy's House card, the ladder's study cards and the
library's study rotes. M6's `tamp0` to `tamp4b` (items 339 and 341 to 346) built stripping, marks
against a Stake, doubt and the scan's depth. Where a section says "as built", it records how. **Sleepers and seeding are S5's**, as the owner answered
(decisions-log item 336): M6 builds no row, event, refusal, reading or line that names one, and
what the sections below say of them, labelled or not, is S5's design, kept here until that stage
is detailed. So is the double edge of an alg (an alg held opens the enemy's machines that run it):
stripping needs no alg, so in S4 holding one exposes nothing. Every duration, price and pace is a rules-table row whose value is set by
the lane that builds it, marked `PLACEHOLDER` for the owner, and recorded, not tuned, while
balance is paused (item 227, point 35); section 3.9 gives illustrative values only. Words follow
`terms.md`, whose rows for this design came with item 290. "Research" is the game's prose and
on-screen word; in code and on the wire it is `study`, never `research`, which is the sim's
compile-time feature that gates `fork` (`crates/sim/src/research.rs`; AGENTS.md section 3,
rule 1). The AI review that shaped this design is not independent review.

## In one paragraph

A seat earns **algs** (arming, clear line, clear blast, target choice) and a part (the kin tag)
by keeping a **clean book** at a vouched Stake that has a **Proving House**. Proof comes from two
sources: **time online** (standing, lit, Vouched or better in force, whatever the guns' stance),
witnessed by the House's log, by the network, by the commander's **scan** and by the Ledger's
clean book; and **challenges passed** (a stranger challenged, unanswered, fired on with no hit on
a friend). Being attacked never costs trust, and neither does a machine's own fire on its seat,
which the log explains by the card that fired. What costs it is **a mark against** the Stake: an
enemy commander's hand seen at it, or the House's log catching a machine acting against its
installed rote. Either leaves the Stake **in doubt**: its proof stops, its unwitnessed proof is
void, and its marked contacts become **unconfirmed**, as radio's reports will be, until its own
commander **scans** it. Only a commander can tamper: its hand **strips** an enemy machine to its
factory rote, or, holding the same alg the machine runs, plants **a sleeper** in it, or at the
key-core **seeds** the Stake, so that machines raised there afterwards carry a sleeper. Every alg
a seat proves is also a way into the enemy's machines that run it: the remedy and the poison in
one study.

## 1. The lore

*Decided, on the owner's instruction that research be written into lore first (item 290 (2)).*

### 1.1 Two halves of one charter

By 2061 humans and machine minds shared every grid. Then the Overwrite showed that any machine
that obeyed what it heard could be turned by the wrong words on the air (the spec's lore, section
1). It spread by speech: a turned machine did its worst damage not by what it did but by what it
told the machines that trusted it. The cells that survived wrote a charter, and the Ledger, the
armistice engine every side still obeys, keeps it.

**The first half is holdfast: a place is trusted by a hand's press, never by anything heard.** A
Keybearer walks to a Stake and presses its key to the key-core; that is how a Stake rises from
Unkeyed to Vouched to Commissioned (`holdfast.md` sections 3 and 6). Nobody gives orders over the
air any more.

**The second half is the record: judgement is granted on a record, never on a promise.** Machines
leave the fabricator with sensors and nothing advanced (item 226 (7), point 21). The judgements
that let a gun tell a stranger from a friend at its own discretion, the **algs**, are kept in the
Ledger's archive. The Ledger grants an alg to a cell only when the cell shows a clean, witnessed
record of its machines at places its own hands have vouched.

### 1.2 What a record is

A **Proving House** stands on a Stake's holding: a bench where a Steward's crew logs every beat of
every machine homed to the Stake, a recorder on every sensor and on the key-core's seal, and the
press that stamps kin tags. It does not make machines better. It writes down how they behaved,
and the Ledger reads what it wrote.

A record grows by being **online**: running, lit and trusted. The Ledger does not reward risk; a
Stake whose guns stand down all Push and whose key-core never dims has a long, clean record. It
also grows by **challenges passed**: a stranger walks into a gun's arc, the gun challenges it, it
does not answer, and the gun fires on it without touching a friend. That is the judgement the
Ledger exists to grant, shown under a real test.

A record is worth what its **witnesses** are worth: the House's own log; another online Stake on
the same network, comparing logs over cable; the seat's own commander, who stands at the key-core
and **scans** it; and the Ledger itself, which closes each Push's book at the settlement and notes
when it is clean. Radio never witnesses: what it carries is an unconfirmed report, and the Ledger
does not enter hearsay. No seat witnesses for another, and a seat's own orders never witness:
orders are the promise, not the record.

### 1.3 What spoils a record

**War does not.** A Stake under fire is not a Stake turned. Shells, a siege, strangers in the
holding, a cut cable, a key-core gone dark: these are attack and outage, and the Ledger has seen
a great deal of both. A dark Stake's record simply stops until the heat returns. A Stake that
holds its ground, challenging every stranger and shooting only what fails, has a better record
after the fight than before. So an enemy cannot win by switching a Stake off or by casting doubt
on it from a distance (decided: the main session's answer to the question the owner asked with
their answer, item 290 (9)).

**What spoils a record is evidence of touch, or of a machine not doing what it was told** (ruled:
item 290 (7)). That is **a mark against** the Stake, and it cannot be explained: a foreign commander
seen at work on a machine or at the key-core, or a machine whose beat no card of its installed rote
accounts for. Then the Stake is **in doubt**. A machine of the Stake firing on its own seat is not a
mark against it: it did what its card told it, and the log names the card. The House and the recap
say so, and the record is untouched (decided).

### 1.4 Hands

Touch to change made every machine safe from the air. It did not make them safe from hands. A
key-core answers to whoever stands at it long enough with the right training, and the only people
in the world trained to stand at a key-core and work are Keybearers. So the charter says only a
Keybearer may work a machine or a key-core, and every cell's first lesson to its machines is to
challenge anyone who comes close. A drone has no hands for it and a gun no reason to; the work
takes a commander, and only a commander's walk can bring one there (ruled: item 290 (10)). The
motto cuts both ways: touch to change is how a seat commands its machines, and an enemy
commander's touch is the same act in a stranger's hand.

What a foreign hand can do, least to worst (ruled in kind, item 290 (10); the list is decided):

- **Strip a machine** to its factory rote. Every machine leaves its fabricator with its kind's
  basic rote and takes its owner's cards only when a hand installs them; a foreign hand with time
  can take them out again. What is left is raw, firing on motion, its own seat's drones included;
  the core's own gun, whose basic rote is to stand down (item 303), falls quiet instead.
- **Plant a sleeper**: a card hidden below the owner's install that waits and then acts for the
  toucher. A hand can only plant one in a machine whose alg it understands, which means an alg its
  own seat holds (ruled: item 290 (12)).
- **Seed the key-core**, so that machines raised at the Stake afterwards carry a sleeper (how a
  seed is written is part of the held working draft, section 3.6).

What a hand cannot do: take the press key, which dies with its bearer (`holdfast.md` section 4);
make a machine fire on its own seat's Keybearer, because the birthright holds below every card
(item 237 (1); `holdfast.md` section 9); change the defender's sealed orders, which the Ledger
holds; or, in S4, make a machine or a Stake answer to the toucher's seat (ruled: item 290 (11);
section 9).

### 1.5 The pharmakon

Every seat fields the same machines; a banner is cosmetic (the spec's lore, section 1). To
understand your Sentry well enough to give it clear line is to understand the enemy's Sentry,
running clear line, well enough to plant a sleeper in it. The Ledger grants the alg, and the
knowledge comes with it. That is the title's own idea, the remedy that is also the poison, inside
the research system: every alg a seat proves makes its own machines wiser and the enemy's machines
that run it more exposed to its commander's hand (ruled: item 290 (12)). The smarter a machine, the
more there is in it to turn.

### 1.6 Doubt, and the scan

When a Stake may have been touched, the danger is not to the Stake; it is to everything that
believes it. So a Stake in doubt is heard by its network the way the network will hear radio:
what it reports is **unconfirmed**, shown to the player and to every card, but no gun fires on it
alone; it counts again only when a trusted Stake reports the same contact (ruled: item 290 (12)).
The Stake itself is not abandoned. It keeps its grade, hears its neighbours, and defends itself,
because it is still the seat's own until shown otherwise, and stripping its defence would hand
the enemy what the touch was for.

Doubt ends only by touch: the seat's own commander walks there and **scans** the Stake, the
deepest look a hand can give. The scan takes as long as what it finds: a quick look where only a
hand was seen, longer to find and take out a sleeper, longest to purge a seeded key-core. It says
what it found. A scanned Stake has a clean base of trust again, and its record starts anew (ruled:
item 290 (11) and (12)). A scan of a Stake that was never in doubt is the commander's
**countersign** on its book.

## 2. The words

The rows are in `terms.md` ("The game's words", and "The senses of 'mark'"), from item 290. In
short: **an alg** (plural algs) for a judgement a card may use only where its seat holds it;
**a mark against** a Stake, never the bare noun, for evidence against its record (the owner's
word, item 290 (9)); **a clean book**; **in doubt**; **unconfirmed**; **stripped**; **a
sleeper**; **seeded**; **a scan**; **tampering**; **witness**. The other senses of "mark" are
kept apart: the kin mark, a marked contact (and the verb, to mark), a marked target (the
commander's broadcast, M8), and **Marking**, the Commissioned grade's word. Code and wire names
keep their spelling (`mark_posted`, `sentry.mark`, `structures.mark_ms`, `crates/sim/src/marks.rs`);
the new sense's code name is `against`.

**Set apart keeps its built meaning** (decided): a Stake that fails the network's continuous check,
sending and receiving no marked contacts (`holdfast.md` section 8; item 229, point 69; the event
`stake_set_apart`, item 274). It is not the name of a doubtful Stake's state: it is a shipped event
name; the owner's answer on doubt's voice asked for no new network state (item 290 (12)); and set
apart is two-way, where a Stake in doubt still hears.

## 3. The mechanics

*Decided, on the rulings named in each subsection.* All counting is in game ticks (20 Hz, Push
only), in integers, in ascending seat then Stake id (AGENTS.md section 4.6).

### 3.1 Algs and lines

- An **alg** is a reading or a chooser a card may name. Each is earned as one step of a **line**:
  the Ledger grants it, permanent for the match and void on elimination (spec section 8). The sim
  records a grant as an entry of the table it already keeps for the Ledger's unlocks
  (`gp.v1.Licence`, new values at the end; `crates/sim/src/licence.rs`); `Licence` is only that
  code and wire name. The game's words are "the Ledger grants an alg" and "the seat holds it";
  "licence" is not brought back as a word for unlocking cards (decided; `holdfast.md` section 19).
- **The judgement line**: arming (a stood-down gun arms itself while a stranger is inside its
  Stake's holding), clear line (direct fire: no known friend near the line of fire), clear blast (a
  splash gun: no known friend inside the blast at the aimed point; after M3 puts the mortar on
  cards), target choice (choosers beyond "nearest": furthest from my own, nearest my Stake, marked
  first).
- **The kin line**: the kin tag (a part: units made after the award at a beacon whose kin-tag
  setting is on carry the seat's kin mark outward, section 5, and a machine at a Vouched Stake reads
  a tagged unit as a friend with no challenge wait), then kin on the network (a gun spares the
  seat's tagged units that any Stake cabled to its own on the roll sees now, by their places as they
  stand; `sensing.md` section 4.1). Neither is an alg: the kin tag is a part, and kin on the network
  is no word a card names, but what clear line, clear blast and "furthest from my own" know of
  friends once the seat holds it. Untagged units still answer their seat's challenges
  (`holdfast.md` section 4).
  *As built by M5's `study1k` (decisions-log item 326; decided, the owner can veto):* the setting
  is a visit row, `set_kin_tag` (on or off), and a new beacon's initial setting, `kin_tag`; setting
  it on needs the kin tag held, refused at the seal (`E0527`) and, in a Push, failed with
  `not_licensed`, while setting it off needs nothing. A unit carries the tag only if it is made
  while the setting is on, and keeps it until it falls; a unit made before, a commander and a
  structure never carry it. A machine at a Stake with Vouched in force puts a tagged unit of its
  own seat no challenge and drops any challenge it holds on one; an `answered` reading takes it at
  once. Below Vouched the tag means nothing.
  *As built by M7's `sense1b2-marks` (decided, the owner can veto):* the line has two steps
  (`study.kin_thresholds`), and the second is granted at the settlement that enters its proof, as
  every step is. It sets nothing and costs nothing to use. It is read as a gun fires and kept nowhere,
  and it adds only units: the seat's commander is spared by its true place with or without it, and so,
  by clear blast alone, are the seat's buildings and Stakes.
- **The alg lock** is the third arm of the lock function every card reads (level, grade, alg;
  item 290 (1)). M3's `gun1` writes the function with the alg arm answering "held" for every
  shipped word. A card may name an alg only if its seat holds it: that is the option the owner
  picked (item 290 (12)), in this guide's words. So the Ledger refuses, at the seal, a playbook
  whose rote has a card naming an alg the seat does not hold, and says which alg the card needs
  (ruled). Because a seat's algs are granted only at a settlement and never taken back during a
  match, a rote that passed the seal stays runnable for the rest of the match (decided). A rote
  saved in the player's library may name any alg; it seals in a match once that seat holds it.
  The double edge stays (ruled, 3.5), and first acts in S5 (item 336): holding an alg is also what
  lets the seat's commander plant a sleeper in an enemy machine that runs it.
- **On the wire** (decisions-log item 325; the main session's design, the owner can veto): arming
  is the reading `stranger_in_holding` (a challenged contact, unanswered, inside the Stake's
  holding, moving or not); clear line and clear blast are a fire card's `check`; target choice is
  its `choose`. A check its gun does not fit is `E0525`, and a word naming an alg the seat does
  not hold is `E0526`. Clear line's width is `study.clear_line_voxels`.
- A card also needs the grade in force where it runs (holdfast's lock): an Unkeyed Stake runs raw
  words only, whatever algs the seat holds. A shot held to an alg needs Vouched, and the marked-first
  chooser Commissioned, where a Stake acts on its network's marks (decisions-log item 325 (7)). Two keys, never mixed: holdfast says where, algs say
  what.

### 3.2 The Proving House and the four states of a Stake

A Proving House (a working name) is a structure raised by a Build writ, studying one line, chosen
as a parameter of its Build target and changed on site by the install row's new `line` field, as a
Sentry's facing is (item 250). No count limit on Houses: `$` and heat decide (spec section 8, "No
count limits"). Proof is credited **per Stake per line**: a second House on the same line at one
Stake adds nothing to proof, so proof measures time online and untouched (item 290 (2)), not money
spent. That is not a cap: the second House may be built, and it keeps the line's bench standing if
the first falls (decided).

A Stake is **standing** while it stands and its seat is not eliminated. An **open line** is a
line whose last step the seat does not yet hold.

| State of a Stake | When | The run | Proof (with a finished House) |
|---|---|---|---|
| **Online** | standing, lit, Vouched or better in force, not in doubt; whatever its guns' stance | counts up | grows |
| **Offline** (an outage) | dark (browned out), or below Vouched in force (a ward whose guarantor fell) | waits, never reset | kept |
| **Under attack** | struck, besieged, strangers inside, a wall shelled, a cable cut (set apart: still online, at Vouched, without its network witness) | counts if online | kept, and grows by challenges passed |
| **In doubt** | an unexplained mark against it (3.4) | waits | nothing new; loose proof void at the mark |

Online time counts whatever the guns' stance: the owner ruled that trust comes from being online,
not from risk (item 290 (9)). That an outage never resets the run, so that an enemy cannot win by
taking a Stake offline, is the main session's answer to the question the owner asked with that
answer (decided, item 290 (9)). A cable cut is an attack, never an outage: the Stake stays online,
set apart, without its network witness.

### 3.3 Proof

**Time online**, on four witnesses (the owner's suggested factor, item 290 (2), directed; "witness"
is the owner's word, item 290 (8)):

- **The log.** Each online tick: `ramp(run)`, the pace of the last row of `study.ramp` (ascending
  `(after_ticks, pace)` from 0) whose `after_ticks` is at most the run.
- **The network.** Each online tick, plus `study.witness_pace` while the Stake is **on the
  network** and at least one other Stake on the network, joined to it by whole cable, is itself
  online with its own run at least `study.witness_after_ticks`. A yes or no. The run is counted for
  every Stake of a seat that has a finished House, so a Stake with no House of its own can witness
  (3.9). "On the network" is `holdfast.md` section 8's check, unchanged: on the roll, joined by
  whole cable, not set apart (item 229, point 69). A cable to a Stake that is not on the roll
  carries nothing, so it witnesses nothing. This is the one definition of the network witness,
  used everywhere in this guide.
- **The commander's countersign.** A scan of an online Stake not in doubt that finds nothing, once
  per Stake per Push: plus `study.countersign_proof`, and everything on the bench becomes witnessed
  (kept). It does not restart the run (3.8).
- **The Ledger's clean book.** At the settlement, for a Push in which the Stake was never in doubt
  and was online at least one tick: plus `study.clean_book_proof`.

**Challenges passed** (the owner's second road, item 290 (7) and (9)). A machine homed to the
Stake challenged a contact, the contact did not answer, and the machine fired on it on a beat when
none of its shots hit one of its seat's own: plus `study.challenge_proof`, once per machine per
stranger per Push, while the Stake is online. An answered challenge passes nothing, so a seat
cannot raise proof with its own traffic. A defence that holds is a run of challenges passed.
Proposed for the radio batch (held, section 6.3): whether an order heard on the air and refused
is a challenge passed too.

**Kept and loose** (decided; the owner skipped round 4's question on it, item 290 (10)). Proof
earned while the Stake is witnessed by the network, or swept up by a countersign, is **kept**; the
rest is **loose**. Both sit on the Stake's bench for that line, which stands while at least one
finished House on the line stands at the Stake. When the last such House falls or is recycled, the
bench's loose proof is lost and its kept proof is **banked** for the seat's line until the
settlement. A mark against the Stake, which puts it in doubt, voids its loose proof, because an
unwitnessed log may have been worked on.

**At each settlement**, after income and before the Ledger's grant check (the code's licence
check): the clean book where earned; then each seat's open line enters its banked proof plus every
bench's kept and loose on that line; while the entered proof meets the next step's
`study.lines.<line>.steps[].threshold`, the Ledger grants that step's alg (or part) and carries the
surplus. A line whose last step the seat holds is complete and enters nothing more.

**What the House's panel is told.** *As built by M5's `study4a` (decisions-log item 328; decided,
the main session's, the owner can veto).* The view feed tells a Stake's own seat its study on the
Stake's entry (`ViewEntity.study`), wherever the Stake has a bench or a finished House of its
seat is homed there. The sim reads it through the study pass's own tests (`World::stake_study`),
never a second copy of them, and from M7's `sense1c-reads` the run and the standing are the Stake's
last report: as it stands while it is in touch, and as it last told them while it is not. It is told the run
in game milliseconds (left out while the Stake has not been online since its run last started), whether it is online and
whether the network witnesses it, each its own fact; in a Push only, the commander's countersign
this Push, the Ledger's book as it stands (not yet due, due, or marked, which is M6's; due only
while a bench there is on a line its seat has still to complete, since the Ledger pays a clean
book to no other) and the
challenges its machines passed this Push; and the kept and loose proof on each of its benches. A
Proving House is told its line. Another seat is told none of it, fog or no fog; a spectator with
no fog is told all of it. The sim keeps no count of challenges passed, so the gateway counts them
from `challenge_passed`, at the seat's Stake standing at each one's place, from the start of each
Push; the count is not saved, since a sealed save's Push is played again from its start. *As
drawn by M5's `study4b` (decisions-log item 329):* the editor's beacon panel draws a Stake's
study under its heading and the gateway's sentence of it, one line a fact as sent: its time
online (the run, as `m:ss`, or none yet), the log, the network, and in a Push the countersign, the
Ledger's book and the challenges passed, then each bench's kept and loose proof; outside a Push
it says those three are told in a Push. The panel is drawn again from the view each frame while
it is open. The vista draws the book as a badge above the holdfast marks in a Push, hollow while
no clean book is due, lit while one is due, red once there is a mark against it, and names a
Proving House with its line.

### 3.4 Marks against a Stake

*Ruled: a hand seen or a log anomaly puts a Stake in doubt, and nothing else does (item 290
(12)). The exact test for each is decided.*

| Mark against the Stake | Effect |
|---|---|
| **A hand seen**: an enemy commander seen by the seat's sensors at work on a tamper act (3.5) at the key-core or at a machine homed here, that is, within `commander.interface_range_voxels` (4 today, `rules/rules.v1.json`) of its target on at least the act's first tick. A commander seen passing by, however close, without starting an act, is not a mark against the Stake. | In doubt. |
| **A log anomaly**: the House's log finds a machine homed here that is **stripped** while the Stake holds an install for its kind that is not the basic rote: what it runs is not what was installed. It is one mark, made when the Stake is not already in doubt, and not one a tick. Needs a finished House at the Stake. (From S5, item 336, also: a beat on which a machine had, as its first true card, a card outside the rote it runs, whose action differs from what that rote's first true card would have done. Only a sleeper supplies such a card.) | In doubt. |

*As built by `tamp1` (decisions-log item 341):* the hand is looked for on every tick of the act, and
a Stake already in doubt is marked no more, so a mark is one line a doubt. The House keeps its log
only while its Stake is lit, and finds a strip made in the dark when it is lit again. Until sight
was blocked by ground and walls (M7's `sense1a`, items 337 (4) and 353) nearly every strip was
seen, since a gun sees the hand at it; now a hand behind a wall or a ridge from every sensor of
the seat's is not. From M7 a hand marks the Stake when the Stake's **group** is told of it: at once
where its own sensors see the hand, and when a unit that saw it reports (`sense1b3-news`;
`sensing.md`, section 6).

Nothing else is a mark against a Stake: shelling, damage, strangers in the holding, a shelled wall,
a planted charge, a cut cable, a dark key-core, a fallen guarantor and enemies nearby are attack or
outage. **Own fire is not a mark against a Stake** (decided): a machine homed here that hits one of
its seat's own did what its card told it, which is not the evidence the owner named (item 290 (7)).
The House's log and the recap name the card that fired (`fired_on_card`, item 240); a shell's blast
is named by its machine and the count of the seat's own it caught, and a shell whose gun fell before
it landed is told as the blast alone, since the House logs a machine at its Stake (decisions-log item
325 (7)). The line has no effect on proof, the run or the clean book.

A seat learns of a mark against its Stake only from its own sensors, its own machines and its own
House: fog stays exact (decided, item 290 (8)). A Stake out of touch goes into doubt at once and its
seat is told when it is in touch again, or in the next Lull: until then the House's panel shows the
run and the standing it last reported, which say nothing of the doubt (M7's `sense1c-reads`). Own fire's House and recap line arrives with the
House in M5; marks against a Stake, and with them doubt, arrive with tampering (M6,
decisions-log item 309 (2); section 7), since before it no hand can change anything at another
seat's Stake (decided, item 290 (10)).

### 3.5 Tampering

*Ruled: physical contact carries the gravest weight, with a strip to the factory rote at a
minimum and hidden cards beyond it (item 290 (10)); only commanders tamper (item 290 (10)); no
act makes anything answer to the toucher's seat in S4 (item 290 (11)); holding an alg lets a
commander plant sleepers against enemy machines running it (item 290 (12)). The acts, times and
rows are decided; what a sleeper or a seed does, what wakes it and what each side is told of it,
apart from the scan's report, are a working draft, held for S5 (3.6, section 9; item 336).*

**The row.** `tamper` is a new interface row in the toucher's own sealed playbook, naming an enemy
machine by its column (as the install row names a Sentry, item 250) or an enemy key-core, and an
act. The Ledger inspects it at the toucher's seal like any row.

**Where the row lives.** A `tamper` row rides on an interface step, as every other row of a visit
does (`InterfaceStep`, `proto/gp/v1/playbook.proto`), at the enemy Stake that the machine is homed
to or whose key-core it names. The step's walk ends within `commander.interface_range_voxels` of
the named column or key-core, not at the Stake's own interface point. A visit may name an enemy
beacon only to carry a `tamper` row, one a step and alone in it, so a second target is a second
step; the Ledger refuses any other row on a visit to a Stake not the seat's own (decided; built by
`tamp0`, decisions-log item 339).

**Only a commander.** The row is performed by the toucher's commander within
`commander.interface_range_voxels` of the target. No unit, drone or machine can carry or perform
one, and the Ledger refuses any row that names one. No Lapsed key-core is needed: that was
`holdfast.md` section 11's earlier direction, which item 290 (10) changes. Proposed for the radio
batch (held, section 6.3): whether a Lapsed key-core shortens the work.

| Act | Target | Needs | Time (row) | Effect |
|---|---|---|---|---|
| **Strip** | a machine | time | `tamper.strip_machine_ms` | the machine ignores its Stake's install and runs its kind's basic rote, raw, until mended (below) |
| **Plant a sleeper** (S5, item 336) | a machine | the toucher's seat holds an alg the machine's effective rote names | `tamper.sleeper_ms` | one sleeper card in the machine (3.6, working draft, held) |
| **Strip the Stake** | a key-core | time | `tamper.strip_core_ms` by the grade in force (Unkeyed, Vouched, Commissioned) at the act's first tick | every machine homed to the Stake stripped, the core's own gun among them at a core, which then stands down, its basic rote (item 303) |
| **Seed** (S5, item 336) | a key-core | the alg the seed names, held by the toucher's seat | `tamper.seed_ms` | working draft, held (3.6): the seed names its sleeper's kind, its parameters and an alg; every structure homed to the Stake and raised after the seed carries that sleeper, which acts only in a machine whose effective rote names the seed's alg |

- **The work clock.** At the act's first tick its length in ticks is fixed from its row (and, for
  Strip the Stake, from the grade in force then) and stored with `spent`; each tick the commander
  stays in reach, `spent` counts up, and the act is applied once `spent >= length`. A change of
  grade during the act never moves its end. Built (item 339 (2)): the visit's own hashed end tick
  holds it, so no column was added. The work is **broken**, with nothing
  applied and the time lost, if the commander is hit, leaves reach, or the target falls. A hit the
  commander's drones heal at once is a hit. A hit that makes it withdraw breaks the work too, and
  the step starts again once it is home, as a visit does. A broken act is said in the toucher's
  feed and in its recap (built).
- **Mending a stripped machine** (decided, one rule): a scan of its Stake (3.8), or a new install
  row for its kind on a visit by the seat's own commander. Either re-installs the machine from the
  Stake's install and clears `stripped`.
- **What the toucher learns of a strip** (decided; built): the feed and the recap say the act was
  finished, in one line that is the same whether or not a rote was installed, since "nothing to strip" would tell
  the toucher something of another seat's sealed rote.
- **What the toucher learns of a sleeper** (S5). Working draft, held (section 9): a finished sleeper or seed act
  against a machine that runs no alg the seat holds applies nothing, and the toucher's recap says
  so ("their Sentry 3 runs no clear line"). That line tells the toucher something of another
  seat's sealed rote (AGENTS.md section 7), which is part of the question held for S5.
- **The defender's orders are untouched.** Its sealed playbook runs as written and the Ledger's
  report on it stays true; tampering changes the world the orders act on, as a shell does. Nothing
  executes: a sleeper is a row of data read by the sim's card reader (AGENTS.md section 2).
- **The grade stays.** Built: no act lowers the pressed record or the grade in force, which keeps
  point 57's rule 2, that a pressed record is never lost while its Stake stands (`holdfast.md`
  section 3), against the owner's lean toward a wipe (item 290 (11)). What a hand takes is the
  clean base of trust, which the scan restores (item 290 (12)). A wipe would change point 57; it is
  asked again after the play harness measures tampering (section 9).

### 3.6 Sleepers (a closed list of data)

*Ruled: a sleeper stays in its machine until a scan finds it or the machine is recycled (item 290
(13)); sleepers and seeding are built in S5 (item 336); a scan that finds one names its kind and
the seat that planted it (item 336). The list below, what wakes each sleeper and what each side
is told of it, apart from that report, are the main session's working draft, held for the owner, who said they will revisit
it in detail (item 290 (13)); it comes back when S5 is detailed.* Everything in this subsection
below this line is that working draft, held (section 9).

One sleeper per machine (a second replaces the first), stored as the machine's row: its kind, its
bounded parameters and the toucher's seat. The sim reads it **before** the effective rote's
cards, as one more card. A seed (3.5) names the same three things (the sleeper's kind, its
parameters and an alg) and is stored on the Stake; every structure homed to the Stake and raised
by a Build target after the seed takes the seed's sleeper as it is finished, and the sleeper acts
only in a machine whose effective rote names the seed's alg.

| Sleeper (working draft, held) | Its card | Where it fits |
|---|---|---|
| **Spare** | "a contact inside this named area is in reach: stay quiet this beat" (the area is a parameter, written by the toucher; the sleeper reads no one's seat) | a gate the toucher's raiders walk through |
| **Wait** | "until game minute N of the Push: stay quiet" | a gun that opens up only after a raid is in |
| **False contact** | "post a marked contact at this place" (a Commissioned Stake's machine only); it needs a new place-mark row, since a marked contact today names a unit (`crates/sim/src/marks.rs`), and it waits on the radio batch too, whose false reports it overlaps (AGENTS.md section 11) | the defender's network looks where the toucher chose |

Working draft, held: every sleeper in this list makes a machine quieter or wrong about the enemy,
and none aims a machine at its own seat. Ruled, and not part of the draft: the birthright holds
below every card, so no sleeper, strip or card can make a machine fire on its own seat's
Keybearer (`structures.sentry_fires_on_own_keybearer`, false, item 237 (1)). A false-contact
sleeper's marked contact would be subject to 3.7 the moment its Stake is in doubt.

### 3.7 The doubtful Stake's voice: unconfirmed

*Ruled: a Stake in doubt speaks at radio's grade (item 290 (12)). The rule's form is decided.*

A marked contact (`crates/sim/src/marks.rs`: a seat holds one per contact per posting Stake)
**counts** for a card that fires on marked contacts only while at least one Stake that posted that
contact, on the reading Stake's network, is **not in doubt**. A marked contact posted only by
Stakes in doubt is **unconfirmed**: it is shown to the player on the map and to every card as a
reading ("an unconfirmed contact"), and no fire act takes it as its target. When a trusted Stake
marks the same contact, it counts again. The Stake in doubt keeps its grade, still reads the
network's marked contacts and still fires on its own sensors' contacts. There is no new network
state. *Changed by M7:* it fires on what each machine sees itself, and what it reports to its seat is
unconfirmed too, whatever carries it (`sensing.md`, section 3.3). In M8, every contact that arrives by radio is unconfirmed by the same rule, so radio's
"informs and never commands" and doubt share one mechanism. An unconfirmed report decides nothing a
description is answered by either: a building only such a report tells of turns no vent or site away
(`targeting.md`, "What a read knows").

*As built by M6's `tamp1m` (decisions-log item 342; decided, the main session's, the owner can
veto):* the reading is `unconfirmed_in_range` (`gp.v1.Reading`, 8): true while a contact that only
Stakes in doubt marked lies in the machine's range, in any direction, and its seat sees it (from
M7's `sense1a`, decisions-log item 354: the machine itself sees it, or for a mortar its seat); it
needs Commissioned, as `marked_in_range` does. Such a card may only hold fire (`E0531`). A machine
also marks only what its own sensor finds: a card that marks what the network marked, counted or
not, is refused under the same code, since it would pass another Stake's word on as its own and keep
the mark alive with nobody looking. Target choice's "marked first" counts the same marks as
`marked_in_range`, and a Stake not in doubt that finds its seat's room of marks full takes the place
of a doubtful mark of the same contact, or else of the oldest mark by a Stake in doubt. A Stake in
doubt does not fire on its own marks either: they are a doubtful Stake's word like any other.

### 3.8 The scan

*Ruled: the scan scales with depth, says what it found, leaves the grade and restores a clean
base of trust (item 290 (11) and (12)). Its form is decided.*

`scan` is a new press kind, added at the end (`Press` in `crates/sim/src/holdfast.rs`, additive
only), by the Stake's own seat's commander only, safe to repeat.

- **Its time scales with what it finds**: `scan.base_ms`, plus `scan.per_stripped_ms` for each
  stripped machine, and from S5 (item 336) plus `scan.per_sleeper_ms` for each sleeper in a machine
  homed to the Stake and `scan.purge_ms` if the key-core is seeded; the total is fixed at the scan's first tick from
  the Stake's state, so the sim is deterministic and the commander's stand is as long as the
  trouble. Built by `tamp1` (decisions-log item 341 (5)): the length is read from the world as the
  row starts, and a gun stripped while the commander stands there is mended too, at no more time.
- **What it does**: re-installs every stripped machine from the Stake's install (clearing
  `stripped`), clears doubt, and reports what it found ("Scan at B2: Sentry 3 was stripped"). From
  S5 it also removes every sleeper and clears a seed, and the report names the sleeper's kind and the seat that planted it (ruled, item 336).
- **The run restarts only when the scan clears doubt or finds something.** A scan that finds
  nothing at a Stake not in doubt leaves the run as it was, so a countersign never costs the ramp.
- **At a Stake not in doubt** it finds whatever is there (a stripped machine, where no House stands
  to log it) and, if
  it finds nothing and the Stake is online, countersigns the book (3.3).
- **The Ledger** prices a scan at `scan.base_ms` and says it may take longer, since it cannot see
  what the scan will find (AGENTS.md section 3, rule 2).

### 3.9 The arithmetic

```text
each Push tick, after the world settles and grades and joins are derived:

  tampering, ascending seat, each commander C at work on a tamper act:
      on the act's first tick: length := its ticks, from its row (and, for Strip the Stake, from
          the grade in force now); stored with spent := 0
      if C was hit, is out of reach, or the target fell: stop; emit tamper_broken
      else spent := spent.checked_add(1)?; if spent >= length: apply it; emit tamper_done

  scans, each commander at work on a scan at S: as any press, its length fixed at its first
      tick (3.8); on completion apply 3.8, and if it cleared doubt or found something: run(S) := 0

  machines read their cards: the Stake's install for their kind, or the basic rote where there is
      none or the machine is stripped (from S5, a sleeper first)

  pass 1, each Stake S, ascending seat then Stake id:
      marks := marks against S this tick (3.4), in a fixed order of cause
      for each: emit marked_against(S, cause, place); in_doubt(S) := true
                each bench (S, L): loose(S, L) := 0
      if in_doubt(S): book_clean(S) := false
      if S's seat has a finished House:
          online(S) := standing(S) and lit(S) and grade_in_force(S) >= Vouched and not in_doubt(S)
          if online(S): run(S) := run(S).checked_add(1)?; online_this_push(S) := true

  pass 2, each S with online(S) and a bench:           (reads pass 1's flags only)
      witnessed(S) := on_network(S) and some S' with on_network(S'), joined to S by whole cable,
                      has online(S') and run(S') >= study.witness_after_ticks
      pace := ramp(run(S)) + (witnessed(S) ? study.witness_pace : 0)
      each bench (S, L) on an open line: (witnessed(S) ? kept : loose)(S, L) += pace

  events, S online, each bench (S, L) on an open line:
      a challenge passed at S whose (machine, stranger) pair is not yet in the challenge-credit
          table: record the pair; (witnessed(S) ? kept : loose)(S, L) += challenge_proof
      a countersign at S: kept(S, L) += loose(S, L) + countersign_proof; loose(S, L) := 0
  the last finished House on L at S falls or is recycled:
      banked(s, L) += kept(S, L); emit bench_lost(S, L, loose(S, L)); the bench (S, L) is gone

each settlement, after income and before the Ledger's grant check (the code's licence check):
  each bench (S, L): if book_clean(S) and online_this_push(S): kept(S, L) += clean_book_proof
  each S: book_clean(S) := true; online_this_push(S) := false; countersigned(S) := false
  the challenge-credit table is emptied
  each seat s, open line L: entered(s, L) += banked(s, L) + every bench (S, L)'s kept + loose;
      clear them; while entered(s, L) >= threshold(L, next step):
          the Ledger grants that step; entered(s, L) -= threshold; step += 1
          if L's last step is granted: L is complete; entered(s, L) := 0; it enters nothing more
```

`standing(S)`, `on_network(S)` and an open line are defined in 3.2 and 3.3; a bench `(S, L)` is the
proof held at Stake S for line L while at least one finished House on L stands there (3.3).

- **Types.** `run`, `length`, `spent`, `kept`, `loose`, `banked` and `entered` are `u64`; every add
  is `checked_add` (and every subtract `checked_sub`); an add that would overflow writes nothing
  and is counted under its own reason, and nothing saturates (AGENTS.md sections 4.1 and 12;
  decisions-log item 324 (9), which built the typed error as a counted reason). The bound comes from
  `MatchSettings::validate` (`crates/sim/src/runner.rs`): a match plays at most `round_limit`
  Pushes (a `u32`, at least one) of at most the longest validated segment length (an `i32` of
  milliseconds, so at most `i32::MAX / 50` ticks), so `run`, `length` and `spent` stay below
  `u32::MAX` times that, which fits a `u64`. Proof per tick is at most the largest ramp pace plus
  `study.witness_pace` plus, per event, `challenge_proof` or `countersign_proof`; at the validated
  extremes that product could pass `u64::MAX`, and then the add writes nothing and is counted
  rather than storing a wrong number. A complete line enters nothing more, so `entered` stops growing at its last
  step. A test states the bound from the validated settings and the rules table's largest rows.
- **Rules door.** The ramp must be ascending from zero, thresholds rising, and every `scan.*` and
  `tamper.*` time must load as a positive whole number of ticks, as `structures.mark_ms` is
  loaded; a table that breaks this is refused at `read_rules`, never repaired.
- **The challenge-credit table** holds, for the current Push, each (machine, stranger) pair already
  credited, so a challenge passed is credited once per machine per stranger per Push. Its room is
  stated in the source as the most machines times the most units the world's tables can hold alive
  at once, as the sighting table's room is (`sighting_room_of`, AGENTS.md section 4.8), and a pair
  past the room credits nothing and is counted under its reason (decisions-log item 324 (6)). It
  is emptied at each settlement.
- **Hashed state**, each as a block after its table's rows, so a match with no House and no tamper
  row keeps its chain (AGENTS.md section 4.8; item 136): per Stake of a seat with a finished House,
  `run`, `book_clean`, `online_this_push` and `countersigned`; per Stake, `in_doubt` (and `seed`, S5);
  per machine, `stripped` (and `sleeper`, S5); per bench, `kept` and `loose`; per seat and line,
  `banked`, `entered` and the step; per commander at work, the act, its `length` and `spent`; the
  challenge-credit table; per unit, the kin tag. `online`, `witnessed`, `on_network` and whether a
  marked contact counts are derived each tick, like the grade in force, and never stored.

**Illustrative rows** (each a `PLACEHOLDER` for the owner when built): `study.ramp` (0, 1),
(1,200, 2), (3,600, 3), (9,600, 4); `study.witness_pace` 1 after 600 ticks; `study.challenge_proof`
1,200 (about a minute of base pace; the owner was not asked its weight, item 290 (9));
`study.countersign_proof` 600; `study.clean_book_proof` 1,200; judgement line thresholds 4,800,
7,200, 14,400, 21,600; kin line 7,200, 14,400; `tamper.strip_machine_ms` 8,000;
`tamper.strip_core_ms` 20,000 / 30,000 / 40,000; `scan.base_ms` 3,000, `per_stripped_ms` 2,000.
S5's (item 336): `tamper.sleeper_ms` 12,000; `tamper.seed_ms` 50,000; `per_sleeper_ms` 6,000;
`purge_ms` 20,000.

**A worked example.** A 5-minute Push (6,000 ticks). Seat 1's core B1 holds a House on the judgement
line; B1 and B2 are Commissioned, joined by whole cable and on the network, and both are online from
0:00, so B2's run reaches `study.witness_after_ticks` (600) at 0:30 and B1 is witnessed from then
on. At 2:00 a raider enters B1's holding (attack: no mark against B1); B1's Sentry challenges it, it
does not answer, and the Sentry kills it with a drone in its arc untouched: a challenge passed. At
3:30 seat 1's commander scans B1 on its way past and finds nothing: a countersign, which sweeps the
599 loose proof of B1's first 599 ticks, before the network witnessed it, onto the kept side and
leaves the run alone. With the illustrative rows the bench (B1, judgement) holds 21,603 kept proof:
13,202 from the ramp (1,199 ticks at pace 1, 2,400 at pace 2, 2,401 at pace 3), 5,401 from the
network (every tick from the 600th, the one on which B2's run reaches 600), 1,200 for the challenge,
600 for the countersign and 1,200 for the clean book. The settlement grants arming (4,800) and clear
line (7,200) and carries 9,603 toward clear blast (14,400). *Corrected by M5's `study2`
(decisions-log item 327):* this example first counted 13,200 from the ramp, 5,400 from the network
and 600 loose, but pass 1 counts each tick into the run before pass 2 reads the ramp and the
witness, so the Push's first tick reads a run of 1 and each ramp step, and the network witness,
begins on the tick the run reaches its row, which the sim's unit test holds
(`StudyRows::log_proof(0, 6_000) == 13_202`, `crates/sim/src/study.rs`). Had an enemy commander
been seen at work at B1's Sentry at 3:00, B1 would have been in
doubt from that tick: its run waiting, its loose proof void, no clean book this Push, its marked
contacts unconfirmed on the network; the 3:30 scan would have taken longer if it found a stripped machine,
then reported it, ended the doubt and restarted the run.

## 4. Detection and mending

*Decided.*

| What happened | Seen by the defender? | Detected by | Mended by |
|---|---|---|---|
| Own fire (not a mark against the Stake) | always (its own machines) | the log names the card | nothing to mend: a House and recap line with no effect on proof; the remedy is siting, `stand_down`, or an alg |
| An enemy commander at work at a machine or the key-core, seen | yes | its sensors | a scan (quick if nothing was done) |
| The same, unseen, and it stripped a machine | the machine's own state: its rote is raw | the House's log at once (a machine running other than its effective rote); without a House, the player sees the raw rote on the map but the Stake is not in doubt | a scan, or a new install row for its kind on a visit; either re-installs it and clears `stripped` |
| A sleeper planted, unseen (S5) | no, until it acts | the House's log on its first act that 3.4's test catches; without a House, the recap's line for what the machine did (working draft, held, section 9: "Sentry 4 saw a Raider and stayed quiet") | a scan (finds and removes it); recycling and remaking the machine also removes it unless the key-core is seeded |
| A seeded key-core, unseen (S5) | no | the House's log when a machine raised after the seed acts on its sleeper | a scan (purges it; the longest stand) |
| Attack: shells, a siege, a cut cable, a brownout | yes, as today | — | not a mark against the Stake: nothing to mend; an outage pauses the run |

**What a House is for.** It earns proof, and it is the only instrument that turns an unseen hand's
work into a mark against the Stake: a stripped machine in M6, a sleeper's act from S5. A seat that proves at a Stake also guards it.

**The Ledger before the Push** (it warns, never predicts; AGENTS.md section 3, rule 2) warns of: a
House at an Unkeyed Stake (with the vouch Fix); a Stake in doubt, with the Fix that adds a scan to
a visit the route already makes; a Commissioned Stake in doubt whose marked contacts are
unconfirmed; a stood-down Stake whose approaches no gun covers ("a commander could work at B3
unchallenged"); and, on the toucher's side, a `tamper` row whose commander stands inside the arc
or danger area of any enemy gun the seat has seen ("your commander stands 12 s in the arc of a
Sentry at B2"), read from what the seat's own snapshot shows of that gun and never from the
enemy's sealed rote (AGENTS.md section 7), as W0712 does for a Keybearer's legs under its own
seat's arcs (item 280). It refuses: a card that names an alg the seat does not hold (3.1); a
`tamper` row on the seat's own Stake, on anything but a commander, or (from S5) with a sleeper or
seed for an alg the seat does not hold; any row other than `tamper` on a visit to a Stake not the seat's
(3.5); and a `scan` at a Stake not the seat's.

*Drawn by M6's `tamp4b` (decisions-log item 346):* the map marks a Stake in doubt, a stripped gun
and an unconfirmed contact, and shows a commander's work with its time left; the beacon panel says
the first two. A click on an enemy's gun, in sight or remembered, or on its Stake in sight, writes
the strip's visit, and Visit & change writes a scan.

*As built by M5's `study2` (decisions-log item 327; each point decided, the main session's, the
owner can veto).* What the Ledger, the editor and the briefing say of study before the Push:

- **The House warnings.** `W0510`: a Build target that raises a Proving House at an existing
  Stake whose record in the frozen snapshot holds no hand vouch and that is no ward, where no row
  of the playbook vouches for that Stake, no vouch stands in a visit whose beacon the file does
  not name (a selector, which may reach it), and no underwrite the playbook plans would make the
  Stake a ward (an Unkeyed ward is Vouched in force; this counts only where the Ledger has entered
  the Stake). The House's run would wait there, offline, and it would earn no proof. It reads an
  added Build target at a Build Stake, a Build mandate's targets set by `set_mandate`, which
  switches the Stake to Build, and a Build mandate's targets replaced by `set_mandate_settings` at
  a Stake already on Build (settings edit a mandate without switching to it, so at any other
  Stake that row raises nothing this Push). Its Fix adds the vouch first, in that visit, where a
  vouch can hold (the Ledger has entered the Stake). `W0511`: a Proving House among a new Stake's
  initial Build targets, which starts Unkeyed; it has no Fix. The Ledger reads the playbook's own
  rows and the record, never the Push, so a vouch written anywhere in the playbook quiets `W0510`
  for the Stake it names. A new Stake has no handle the file can name, so only a vouch at a
  selector could reach it, and that quiets `W0511` only under Warm start, where the Ledger enters
  a placed Stake at once: under Cold start and Home vouched a placed Stake is not entered until a
  settlement, so no vouch for it holds this Push. Their words are in
  `crates/verifier/src/strings.rs`; the verifier is `0.1.0-s4.13`.
- **The refusal** of a card naming an alg the seat does not hold is `E0526`, built by `study1`
  (decisions-log item 325).
- **Locks on the editor's chips.** A chip shows locked what the Ledger would refuse at the seal
  for want of something the seat does not hold, and nothing else. A card word that names an alg,
  a fire card's check (`CLEAR_LINE`, `CLEAR_BLAST`) or chooser (`FURTHEST_FROM_OWN`,
  `NEAREST_MY_STAKE`, `MARKED_FIRST`) or the reading `stranger_in_holding`, is still offered,
  locked behind its alg, with a reason naming the alg and the judgement line, until the seat holds
  it (`E0526`'s alg lock). The kin tag's `ON` is offered locked behind the kin tag for a seat
  without it, with a reason naming the kin line (`E0527`'s licence lock). What the seat holds is
  read from the frozen snapshot's licence table, its own rows only (plan-core's `Held`, its algs
  and the kin tag), and each choice is built with its locks in one pass. A reading the machine's
  level does not read stays hidden (decisions-log item 299), and the grade lock stays the rote's
  per-grade prose (3.1; `holdfast.md` section 13). The gateway sends each locked value in
  `EnumShape.locked`, and from `study4b` the client draws each locked value greyed, its reason
  and its lock's kind its tooltip, never hidden, and composes no pick of one (decisions-log item
  329).
- **Lock kinds.** Every lock in the vocabulary says its kind beside its reason (`gp.api.v1.Lock`):
  stage ("from S6"), not here (a slot that never takes the word, the verifier's own sentence),
  licence (the Resonance Spire's, and on a chip the kin tag's) and alg.
- **Rotes behind an alg.** `get_vocabulary` lists a library or player rote one of whose cards
  names an alg the seat does not hold as locked (`lock: alg`, the first such alg in the line's
  order), with its reason and an empty skeleton, since the Ledger would refuse the row (`E0526`).
  A rote's algs are read word by word (`pharmakos_sim::rote::named_algs`), so a card the sim's
  reading refuses for one word still locks the rote behind an alg another of its words names. It
  opens for good at the settlement that grants the alg.
- **The briefing's study** (`GetBriefingResponse.study`). For each line on which the seat holds a
  step, carries or banks proof, or has a bench: the steps held and the line's length, the next
  step's title (left out once the line is complete), the proof entered, the next threshold, the
  proof banked, and each bench: its Stake, the Stake's run in game milliseconds, and its kept and
  loose proof. A Stake that has not been online since its run last started (it never was, or a scan
  restarted the run) has no run yet, so its bench leaves out the run and the estimate paces it from
  run 0, as the sim would. A Stake in doubt is named, and its estimate is what it would add were the
  scan done at once: the ramp from run 0 and no clean book (M6's `tamp1`). **In a Lull only**, the estimate: what a whole Push online adds at each bench,
  alone and if the network witnesses it throughout, the line's totals on both, and the steps
  each total would grant beyond those held. In a Push the coming Push is the one being played, so
  the estimate is left out, as `get_map_summary` leaves out a walk's time (decisions-log item
  170), and the sentence names the Stakes with no figure ("Its Proving Houses stand at b_00.").
  The witnessed figure is a ceiling: being witnessed needs another online Stake of the seat's on
  the network. A complete line is "complete: both of its steps are held" (the kin line) or "all N
  of its steps are held". The estimate is arithmetic over the Ledger's own rows and the rules table,
  through the sim's own functions (`StudyRows::log_proof`, `if_online` and `grant`; the
  settlement's grant now goes through the same `grant`). It reads no ground, gun or enemy, counts
  no challenge passed and no countersign, and steps nothing (AGENTS.md section 3, rule 2). A
  settlement enters kept and loose proof alike; a bench that goes banks its kept proof and loses
  its loose.
- **M6's lanes:** the refusals of `tamper` and `scan` rows are `tamp0`'s, the warnings above
  `tamp2`'s, and the recap's lines for marks, scans and tampering `tamp4a`'s (below).

*As built by M6's `tamp2` (decisions-log item 343; each point decided, the main session's, the owner
can veto).* The Ledger's warnings of tampering, each at a full check only:

- **`W0512`, a Stake in doubt that no row scans.** One warning says both lines above: a House
  there earns no proof until the scan, its run then starts again, and this Push's book there is not
  clean either way; and, where Commissioned is in force, the unconfirmed contacts. A scan anywhere
  in the playbook at its name, or at a visit whose beacon the file does not name, quiets it, and so
  does its recycle in the route. Its Fix puts a scan first in the visit the route already makes
  there.
- **`W0513`, a Stake stood down.** Every gun homed there is left holding its fire, on the last rote
  the route installs there or the one there now, and no gun of the seat's that fires covers the
  key-core. The core's own gun is not counted among its guns.
- **`W0719`, a strip in an enemy gun's fire.** Read from the guns the seat has seen: in sight now,
  a Sentry with its facing; remembered, at its last place, a Sentry every way round. It names the
  first in map order, counts the rest, gives the time the commander stands there, and says the
  gun may hold its fire, and that the walk in is a risk too, since many rotes fire only on what
  moves. The enemy's rote, a strip and a doubt are never told to the Ledger.
- **`I0009`, what a whole Stake's strip is priced at,** and whether by the grade in the seat's
  sight now or by the longest of the three.
- **A gun of the seat's own that is stripped** is read by the arc warnings on its basic rote until
  the first row of the route that mends it, and after it on what the mended gun may run.

**The recap**, the defender's: "A mark against B2 at 3:40: an enemy commander at work at Sentry 3.
B2 is in doubt; its marked contacts are unconfirmed." "Scan at B2: Sentry 3 was stripped." The
toucher's: "Your commander's work at their B1 was broken at 2:10: hit." From S5 the defender's
scan line names the sleeper's kind and the seat that planted it ("Scan at B2: Sentry 1 held a
'spare' sleeper planted by seat 2"; ruled, item 336). Working draft, held (section 9): the toucher's
line for a finished sleeper ("Your commander planted a 'spare' sleeper in their Sentry 1 at B2").

*As built by M6's `tamp4a` (decisions-log item 345; each point decided, the main session's, the owner
can veto).*

- **The recap's lines,** each seat's own side alone, in the order the sim told them, at most a page
  and then how many more there are. The toucher's: "At 2:10 your commander stripped the Sentry at
  (120, 88, 1), of their Stake e_01." and "Your commander's work at their Stake e_01 was broken at
  2:15, with 4 s of it left: it was hit." The defender's: "A mark against b_02 at 2:10: the commander
  of seat 0 was seen at work at your Sentry at (120, 88, 1)."; what its Proving House logged; "Scan
  at b_02 at 3:20: it found stripped, and mended, 1 Sentry and the core's own gun; its doubt
  ended."; and last the Stakes still in doubt as the Push ended, with what a doubt costs. A machine
  is named by its kind and place, since it has no number a player is shown. The record is kept in
  the save from format version 15; a round read from an older save says "no record of tampering".
- **Why work broke,** in the feed and the recap: the commander was hit, it left reach, what it was
  working at was gone, or its orders there ended (the Push ended, or its seat left the match).
- **The view** tells a Stake's own seat that it is in doubt and which of its machines are stripped, and
  a commander's own seat what its commander is doing at an enemy's and how long is left. It marks a
  contact unconfirmed where every Stake that marked it is in doubt. A spectator with no fog is told
  all of it, and no other seat any of it.
- **`compose_tamper`** writes the visit from a click on an enemy's gun or Stake the seat has seen, and
  has one answer for every column where it has seen neither. It reads what the seat last saw on a
  column, so a fallen Stake never stands in for the one raised there since. A gun's Stake is the
  nearest its owner is known to hold, measured as a doctrine's strip measures it (6.4), and may be
  the wrong one, since whose Stake a
  gun answers to is not told; the row names the machine, which is what is stripped.

*As built by M5's `study4a` (decisions-log item 328; decided, the main session's, the owner can
veto):* the recap tells each seat its own study of the Push and its settlement, and never another
seat's, one sentence a kind, in this order: the proof the Ledger entered on each line and the
steps it granted ("not enough for a step yet" where none); the clean books, each Stake with the
proof each of its benches gained, kept; the challenges passed at each Stake, with how many were kept
("Challenges passed: 3 at b_02 (all kept) and 1 at a fallen Stake (loose)."); the commander's
countersigns, each Stake with the proof kept there; and the benches that closed (their last House
fell or was relined), each Stake and line once, with how many times and the loose proof lost. A
Stake that no longer stood when the event was told is said as "a fallen Stake". Each sentence
names at most a page of Stakes or benches and counts the rest, so one answer stays a page. The record behind it is kept in the save from format version
13; a round read from an older save says "no record of your study". The recap's marks, scans and
tampering lines are M6's `tamp4a`'s, above. The client draws the recap's prose whole, as sent, so the
study lines need no piece of their own (`study4b`, decisions-log item 329).

## 5. Costs

*Ruled: every cost is tied to the lore, with nothing arbitrary, and kept simple (item 290 (7) and
(8)). The rows are decided.*

Every cost is a physical thing with its reason beside it on the House's panel and in the
vocabulary.

| Cost | In the world | Row |
|---|---|---|
| **The House** (capital) | a building: bench, recorders, tag press; paid when queued ("paid means yours", `crates/sim/src/economy.rs`) | `structures.proving_house.cost_dollars`, with its `hp` and `vision_radius_voxels` |
| **Its heat** (running) | the recorders and bench run on heat under the Pall while the House stands; heat spent here is heat no unit can use (`power.kw_per_unit`); a dark Stake's House draws nothing and records nothing | `structures.proving_house.draw_kw` |
| **The kin tag** (per unit) | a part stamped at the House's press, once the seat holds it, and fitted by choice: a beacon's setting says whether the units it makes carry the tag, and each unit made there while it is on pays for its tag (decided); nothing is fitted to every unit automatically | `units.kin_tag_cost_dollars` |
| **The commander's time and life** | every scan and every tampering act is a stand on site at the end of a walk, under the guns of whoever owns the ground; a seat whose commander dies is defeated (item 235) | the scan's and the tamper acts' time rows (3.9) |
| **Exposure** (risk, no row) | the House is visible and says the seat proves there; from S5 (item 336) every alg held makes the seat's own machines that run it open to an enemy holding the same alg | — |

No examination fee, no per-machine heat and no Quartermaster band: heat over time is the running
cost of progress, and the Ledger charges nothing for the Resonance Spire's licence either
(`crates/sim/src/licence.rs`).

**The stood-down gun** (decided, on the owner's answer on a raw gun, item 290 (3)): a raw gun
fires on motion; the shipped `stand_down` rote, installed by hand at a visit, leaves a gun at idle
heat (a row per gun kind, M3's) with no switch mid-Push, since change needs a visit; the alg
**arming** lets a stood-down gun arm itself while a stranger is inside its holding. A stood-down
Stake is online like any other, so standing down costs the clock nothing; it forgoes challenges,
and it leaves the approaches open to a commander's walk. The rote is `stand_down` and its gun
**stood down**, not `hold`, because `holdfast.md` section 19 keeps "hold", "held" and "holding"
off quiet machines.

## 6. How it fits

### 6.1 Holdfast

| | Holdfast | The record |
|---|---|---|
| About | a place: may this Stake's machines use a word here? | a seat's machines: does the seat hold the alg at all? |
| Rises by | a press by hand (vouch, commission; oath in S5) | time online, challenges passed, witnesses |
| Lowered by | a fall in force (a cut, a fallen guarantor); never the pressed record | a mark against the Stake puts it in doubt; own fire is not a mark against it |
| Mended by | mending the cause (re-lay; a new guarantor) | a scan by hand |
| Poison (rule 4) | a guarantor to kill, a cable to cut | a House to raid, a commander's walk to stop; from S5, algs that open your machines to the enemy |

Proof never raises holdfast, and tampering never lowers it; the pressed record stands (3.5).
Surety: a ward whose guarantor falls goes offline (below Vouched), never in doubt.

### 6.2 The network

The network's ruled check (item 229, point 69) is unchanged: a Stake on the roll is on the network
while Vouched is in force and whole cable joins it to another, and is set apart otherwise. Doubt
adds no state and no condition to that check: it changes only whether the Stake's marked contacts
**count** (3.7), which is a rule about what a card may fire on, not about who is joined. A cut is
an attack, never an outage: the Stake is set apart, stays online, and loses its network witness
(3.2, 3.3).

### 6.3 Radio (M8)

- Every contact that arrives by radio is **unconfirmed** by 3.7's rule: radio and doubt share one
  mechanism.
- Radio never witnesses.
- **Proposed for the radio batch (held):** whether an order heard on the air and refused is **a
  challenge passed** for the Stake that refused it, once per sender per Push, so that an enemy who
  floods the air feeds its target's record.
- **Proposed for the radio batch (held):** whether a Lapsed key-core (its key overheard,
  `holdfast.md` section 11) takes tampering acts at half time (`tamper.lapsed_percent`, a row),
  Lapsed being exposure, not doubt. Lapsed is the owner's radio batch (point 63), and the trust
  phase was left undecided (point 59).
- Outcast, false reports beyond 3.7 and whether a seat may cast out its own Stake stay the radio
  batch's (`holdfast.md` section 20, item 3).

### 6.4 Easy and the doctrine ladder

New readings for doctrines (named as playbook predicates where the meaning matches): an alg held;
a Stake of yours in doubt; a House stands; your units hit by your own fire last Push. New plays:
raise a Proving House on a line at a chooser's Stake ("the quietest vouched Stake"); scan a Stake
(added to a visit, as the vouch play is); tamper with an enemy machine (strip; from
S5, a named sleeper).

- **Easy** raises a House after its own fire costs it units, scans a Stake in doubt when its route
  passes within reach, stands its home guns down until it holds arming, and never tampers: its
  commander is its match.
- **The ladder** (shipped doctrines, each with one named weakness, on the owner's answer to point
  46's Q3, item 290 (1)): `bastion` proves the kin line at home and leaves its outposts raw;
  `network` proves fastest while whole and loses its marked contacts' weight to one doubtful Stake;
  `raider` never proves; a new rung, `sapper`, sends its commander to strip one outpost Sentry a
  match and leaves its own home unwatched; `first.watch` has no House card, so the player meets the
  House in their own draft only when they add it. (`bastion` is the rung the proposal called
  `turtle`, renamed because "Turtle" names a nightly challenge scenario: `s4-plan.md` section 8.)
- **As built** (M5's `study3`, decisions-log item 330): the readings are `licence_held` (any
  licence the Ledger grants), `house_stands` and `own_fire`, the last read from the briefing's
  count of the seat's own fire last Push; the plays are `raise_house` (at the core or the quietest
  vouched Stake, one a round, offered once the round's other last steps have sealed) and `scan`
  (at the core or every Stake where a bench stands). Easy raises its House on the judgement line
  after its own fire hits its own at least once (one gun opening on a unit of its own, or one
  asset of its own in a blast, which is earlier than "costs it units" above), scans every
  bench it has, and stands its guns down once vouched until it holds Arming, then arms them; it
  scans no Stake in doubt and never tampers, both waiting on M6. `bastion` vouches for its core
  and proves the kin line there; `network` proves the judgement line at its core and scans;
  `raider` and `first.watch` have no House card; `sapper` waits on M6's tamper play.
- **As built** (M6's `tamp3`, decisions-log item 344; decided, the main session's, the owner can
  veto): the reading is `stake_in_doubt`, true while one of the seat's own Stakes is; the plays are
  `scan` at a new site, the Stakes in doubt (`DOUBTED`), and `strip_sentry`. A scan of the Stakes in
  doubt is written in front of the step whose leg passes one: a step that stands at the Stake, or a
  straight line from where the commander stands to the first step, or from one step to the next,
  that comes within the commander's reach of it. The memo names the Stakes it scans and the ones it
  leaves in doubt; Easy makes no detour. `strip_sentry` takes, of the enemy Sentries the seat has
  seen and could strip within the Push, an outpost's before a core's and then the one nearest its
  own core, visits the nearest Stake that seat is known to hold, and goes before the route's first
  step that needs a walk, since the walk takes most of a Push. `sapper` plays it in round 5 alone, so
  once a match at most; where it has seen no Sentry by then it strips nothing. It strips a core's
  Sentry where it knows of no outpost's, which the rung's line above does not say: Easy raises its
  Sentries at home, so an outpost's alone left it nothing to do. No other rung tampers, and only
  Easy scans a Stake in doubt.

### 6.5 Later stages

*Direction only; held for S5's planning, and for each later stage's. A stage after S4 is detailed
only when the one before it closes (item 227, point 37).*

- **S5 "Commanders"**: sleepers and seeding, with the questions held on them (item 336); several
  commanders per seat might make tampering a role; rank might gate
  the deepest acts (a veteran seeds; any commander strips) and weight a countersign (the owner's
  veterancy, point 23); a Sworn commander in the holding might witness. Bound's form is the
  owner's open question for S5 (`holdfast.md` section 20, item 4); one more candidate for it, Bound
  as a line's last step on the longest witnessed record, is offered in `holdfast.md` section 16,
  not stated here.
- **S6 "Library"**: the editor shows which algs a saved rote needs, and the Ledger seals it in a
  match once the seat holds them (3.1); doctrines carry the new plays.
- **S7 "Watch and share"**: a commander's stand at an enemy key-core is the game's most watchable
  moment; the Director (item 281) frames it, and a recording carries the book.
- **v1.1**: the published schema carries algs, marks against, doubt, proof and the `tamper` and
  `scan` rows; an outside program plays them through the same Ledger.

## 7. Where it is built

In `s4-plan.md` section 8: **M5, research** (lanes `study0` to `study4`, with `study4` split
into `study4a`, the wire and the gateway, and `study4b`, the client; decisions-log item 328) and
**M6, tampering** (lanes `tamp0` to `tamp4`; stripping, marks against a Stake, doubt and the
scan, with sleepers and seeding left to S5: item 336), after M3's guns on cards and M4's Steward, and before M7's sensing and
M8's radio. Tampering as a milestone of its own is **ruled by the owner** (decisions-log item
309 (2)): strip, plant and seed left the place point 37 left them (S4's close) and point 63's
batch (radio), and plant and seed then moved to S5 (item 336), while beacon capture and turning stay placed at S4's close (item 290 (11)). The
main session proposed it because tampering needs M3's cards, M4's plays and M5's House and algs,
and the attack side should be measured against a defence already built (item 290 (10), (11)).
Every new column and table is hashed as a block after its rows, so a match with no House, no
tamper row and no doubt keeps its chain; each pull request names every chain and golden it moves
and the rule that moved it (AGENTS.md sections 4.8 and 5).

The play harness measures before each of the two milestones closes: time to the first alg under
each first-round setting; how often own fire hits a seat's own, and how often a Stake falls in
doubt, by cause; whether proving ever pays
against a never-prove arm; whether one alg dominates; how often tampering pays and how often the
commander dies doing it; from S5, whether a House catches sleepers soon enough; whether a raid's challenges
make attacking pointless. G3′-real's alarm and the card-heavy P1 case must hold with every gun on
algs. Each count is recorded, not tuned (item 227, point 35).

## 8. The rulings this rests on

Each is quoted exactly in item 290, at the part named; here it is said in this guide's words. One
row is the owner's direction rather than a ruling, and says so.

| Ruling | Item 290 | Where it lands |
|---|---|---|
| Research is written into lore, tying trust, capital cost, running cost and a rate of progress | (2) | the whole design |
| Directed: the owner's suggested factor, time spent running safely and untouched, for earning autonomy | (2) | 3.3, time online |
| A record is spoiled by evidence of touch, not by damage received | (7) | 1.3, 3.4 |
| Trust advances by more than the clock | (7) | 3.3, the witnesses and challenges |
| Costs tied to lore, nothing arbitrary, kept simple | (7), (8) | 5 |
| Carry-over between matches deferred | (7) | 9 |
| "In doubt", "set apart" and "witness" kept as lore words; "sign" dropped; the owner's own word for evidence against a record, written "a mark against" | (8), (9) | 2 |
| Online time earns trust, not risk; challenges passed count | (9) | 3.2, 3.3 |
| Physical contact carries the gravest weight: a strip to the factory rote at least, hidden cards beyond | (10) | 1.4, 3.5, 3.6 |
| Only commanders tamper | (10) | 3.5 |
| No act makes a machine or Stake answer to the toucher's seat in S4 | (11) | 9 |
| A commander's scan establishes a clean base of trust | (11), (12) | 3.8 |
| "Alg" for an earned capability | (11), (12) | 2, 3.1 |
| A Stake in doubt speaks at radio's grade | (12) | 3.7 |
| A hand seen or a log anomaly puts a Stake in doubt | (12) | 3.4 |
| The scan scales with what it finds | (12) | 3.8 |
| Algs are double-edged: a card may name an alg only if its seat holds it, and holding one lets a commander plant sleepers in enemy machines that run it | (12) | 1.5, 3.1, 3.5 |
| A sleeper stays until a scan or a recycle | (13) | 3.6, 4 |
| The research direction: smarter judgement and transponders for bolder turret siting | item 287 (3) | the two lines; Easy's siting |
| Progress inside the match; programs endure as files | item 226 (7), point 22 | 3.1 |

Also resting on rulings recorded elsewhere: holdfast's ladder, press model and network rules (item
229, points 49, 53, 57, 65, 69); the birthright (item 237 (1)); the defeat rule (item 235); every
gun on cards (item 229, point 51); balance paused (item 227, point 35); the card grammar at three
clocks and the shipped ladder (item 290 (1)); tampering built as a milestone of its own, M6
(item 309 (2); section 7).

**The main session's decisions in this design** (the owner can veto each): its answer to the
owner's question in (9), that an attack and an outage are never a mark against a Stake and an
outage pauses the run without resetting it (1.3, 3.2); the grade kept under an enemy hand for the
build, keeping point 57's rule 2 against the owner's lean toward a wipe, the wipe itself held (3.5,
9); own fire as a House and recap line with no effect on proof (3.4); "set apart" kept for its
built meaning (2); the Ledger's grant of an alg, with `Licence` only its code name (3.1);
`stand_down` in place of `hold` (5); kept and loose proof, credited per Stake per line (3.2, 3.3);
doubt arriving with tampering (3.4).

## 9. What stays held

- **A sleeper's effects, what wakes it and what each side is told of it, apart from the scan's
  report: S5's** (item 336). Asked
  before M6, the owner moved sleepers and seeding to S5, and answered one part: the scan names the
  sleeper's kind and the seat that planted it. The rest comes back when S5 is detailed. The owner had said they
  were not sure yet on any of the three and would revisit them in detail (item 290 (13)). The main
  session's working draft is every line marked so: section 3.6's list, the seed's form and its "none
  aims a machine at its own seat" (3.5, 3.6), 3.5's "what the toucher learns", and section 4's
  recap line for the toucher and its without-a-House line. Part of the question on what the toucher
  is told: a line saying that a machine "runs no clear line" reveals something of another seat's
  sealed rote (AGENTS.md section 7).
- **A pressed record wiped by an enemy hand.** The owner leans toward yes, and said that at a
  minimum a commander's scan must restore a clean base of trust (item 290 (11)). Built: the grade
  stays, keeping point 57's rule 2 (a pressed record is never lost while its Stake stands), against
  the owner's lean. A wipe would change point 57. Asked again after the play harness measures
  tampering.
- **The radio batch's proposals** (section 6.3): whether a Lapsed key-core takes tampering acts at
  half time, and whether an order heard on the air and refused is a challenge passed.
- **Beacon capture and a turned machine or Stake**: no act makes anything answer to the toucher's
  seat. Placed at S4's close (AGENTS.md section 11; item 227, point 37; item 290 (11)).
- **Carry-over between matches**: deferred by the owner until it can be investigated in full (item
  290 (7)). Algs, proof, doubt and sleepers are match state; rotes are files in the player's
  library, as today.
- **Outcast, false reports beyond the unconfirmed rule, and casting out one's own Stake**: the radio
  batch's.
- **A challenge answer taken**, letting the toucher's units answer the defender's challenges: close
  to forging the kin mark, which the birthright keeps beyond forging; not built without the owner.
- **Decoy trials** (a House launching its own targets to raise challenges): a new unit kind and
  scrip buying proof; a direction for when the unit vocabulary grows.
- **Units running cards**, cards at the writs' other decision points, and Bound's form: as the
  point-46 answer holds them (`s4-plan.md` section 8).

## 10. Risks

- **The commander's walk dominates.** Scans and tampering both cost commander time; if doubt is
  common, play becomes a round of walks. Measured as the share of route time spent scanning.
- **Tampering is too strong or too weak.** One stand that strips a home Sentry beside traffic may
  decide a match; a stand that always dies to the guns is never ordered. The work times and the
  Ledger's arc warning for the toucher are the levers; measured with the `sapper` rung. First
  measured on ten seeds, twice each (decisions-log item 344): 12 strips in 20 matches, every one
  seen, scanned and ended, for about 78 s of Easy's commander's time in all.
- **Algs open your own machines** (from S5, item 336). A seat that proves clear line exposes every clear-line gun to an
  enemy holding clear line. That is the pharmakon by design; the harness checks it does not make
  proving a trap.
- **Without a House, sleepers go unseen** (from S5, item 336). A seat that never builds a House cannot catch a
  sleeper's act except by reading its recap; the ladder's named weaknesses and the Ledger's
  warnings teach it.
- **Raids feed the defender.** Clean challenges are proof, so a failed raid strengthens its target;
  the raiding seat still kills structures and can destroy the House's loose proof.
- **Turtling.** Online time rewards a quiet, powered, vouched Stake; the House is a visible target
  and a quiet Stake with stood-down guns invites a commander's walk.
- **Before M7, "seen" is the seat's shared map**, so a seat with good scouting sees more hands and
  passes more challenges; M7's sensing re-points both, in the pull request that moves every chain.
- **Unconfirmed contacts** add a reading every card author must learn; the editor draws them apart
  and the lock reasons say why a gun did not fire on one.
- **Readability.** Two sources of proof, four witnesses, two kinds of mark against a Stake and a
  scan on one panel; each is its own line with its count, and the recap groups them. Readability
  is the core mechanic's test (item 287 (5)).
- **Hot paths and contract churn.** Clear line and clear blast are a distance test per known friend
  per shot; sleepers and the anomaly test are a lookup per acting card. G3′-real's alarm and the
  card-heavy P1 case must hold. Ten lanes touch proto, rules, the snapshot, the save format and the
  event vocabulary, each additive, named and given two reviews.
