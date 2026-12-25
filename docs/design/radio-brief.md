<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The radio batch (M8): what the air is for, and how a seat keeps its word on it

*A brief for the owner (decisions-log item 359 (3); questions 2 and 9 answered in item 360; questions 4 and 5 answered, question 3 in part and question 1 left open, in item 383): drafted from the design notes and the decisions log, checked by a critic, and not yet ruled. Each question's first option is the main session's recommendation; what is marked decided is engineering the main session settles (the owner can veto). It becomes the radio batch's record once the owner answers. The AI review of this brief is not independent review.*

## What this decides

This decides how radio enters the game in M8, the close of S4 "Signals" (`s4-plan.md` section 8.10). The owner's direction is in decisions-log item 359 (2). It is direction, not yet a ruling: radio is a last resort, it suits a scout that flies, it can carry false reports, and a seat can guard against them by arrangements made beforehand, such as channels set before the Push and changed on a schedule both ends know. The brief answers `holdfast.md` section 20 item 3, and `study.md` section 6.3's two proposals, in that light. It adds the flying scout, channels, the kin tag, heard gunfire and the radar lab.

Every option keeps what is ruled:
- radio carries data, never control, and what it carries informs and never commands (AGENTS.md section 1);
- no gun fires on an unconfirmed contact alone, and a Stake in doubt speaks at radio's grade (item 290 (12));
- radio never witnesses (`study.md` section 6.3);
- the two fallen states are Lapsed and Outcast, and they come with radio (item 229, points 49 and 53);
- radio's admission is stricter than cable's and separate from it (point 69);
- the kin mark cannot be forged (item 237 (1));
- a received brevity code may wake a handler the seat itself sealed (item 138 (1); not yet built). It does so as a condition the handler waits on, under its own limits: item 138 (1) (h).

The lore anchor is the spec's: the Overwrite taught the world that a machine that obeys what it hears can be turned by the wrong words on the air. Every option is data with a closed vocabulary, checked by the Ledger, never a script (AGENTS.md sections 2 and 11). Nothing here is built, and nothing is tuned while balance is paused (item 227, point 35).

**Kept as the spec and the plan have them (no question here).**
- **The Radio Mast (the Signal spar):** its licence is earned by holding three or more beacons at a settlement. Its range grows with its height, with no line of sight, no relays and no static in this model. Destroying it silences the network (spec section 8).
- **What may be sent** is the spec's closed list: mark target, threat at, go-code and rally. Reports of contacts are added on question 1's answer. Every message carries its sender and its Mast of origin (spec section 2), as the listener hears them (decided; the owner can veto): the stamp names the Stake and the Mast the message claims, and the sim keeps each message's true origin as hashed state, for the recap and for question 12 (a). That is what lets question 4's false report speak in another's name; `radio0` amends the `BroadcastStep` comment, which today says the engine stamps the sender, to say so.
- **A beacon's common setting `accept_broadcasts`,** reserved in the proto, lets a seat stop a Stake taking anything from the air.
- **P7,** coverage for 200 Masts rebuilt within 1 ms, is the half's depth gate.

The proto's `BroadcastStep` marker leaves the message bodies, field by field, to the owner with the Radio Mast. The answers below are that resolution. `radio0` writes the fields from them: the fields that follow from answered questions are told, not asked again, and the rest wait for the questions still open, questions 1 and 3 among them.

## 1. What radio is for

**Open** (item 383 (8)): the owner is not sure yet, and it returns in a brief that shows the choices in a match.

**Why it matters.** Cable already carries news wherever it is laid (item 337). If radio does the same job, cuts lose their sting. If it does another job, using it becomes a decision.

- **(Recommended) The last resort: what cable cannot reach.** Radio carries:
  - news from a forward Stake that no cable joins to the core;
  - news from anything that moves: a flying scout, a raid in the field, the Keybearer;
  - the Keybearer's go-codes.

  This matches `sensing.md` section 1's "what radio is for". A Stake in the core's cable group does not speak its reports on the air, because its seat already has them. Every report heard by radio is unconfirmed. A fresher one is kept beside the last trusted look and never replaces it (`sensing.md` section 3.3; decided, the owner can veto). Radio carries marks as well as reports, each with the medium that brought it, so a card can trust cable and doubt radio (`holdfast.md` sections 4 and 11; `s4-plan.md` section 8.10). A mark that comes by radio, a raid's from the field among them (`sensing.md` section 4.1), is unconfirmed like every contact on the air: no gun fires on it alone, the mortar included, and it counts again when a trusted Stake marks the same contact (item 290 (12)).
  - *Why:* it does what item 355 (1) named as radio's worth (fresher news), and it leaves the cable cut as the counterplay it is (point 65).
  - *Feel:* in the Push view of item 359 (1), the map's far edge flickers with dashed, unconfirmed calls ("radio, 0:12 old, unconfirmed"), while home stays solid.
  - *Cost:* the smallest radio.
- **A second medium everywhere.** Every Stake on the air under a Mast also speaks by radio, so the air bridges a cut. It is safer, but a cut stops mattering, and a cut is the one counterplay cable has.
- **Only for what moves.** No Stake speaks by radio; only units in the field and the Keybearer do. It is clean, but a forward Stake beyond cable stays mute until a unit walks in.

## 2. Getting on the air: the key press, and the signal book

**Why it matters.** The owner's guard against false reports is channels arranged in advance. In the lore the arrangement has to reach each Stake by hand, or it would itself be words on the air.

**Answered** (item 360 (1)): the owner picked this question's first option, put to them as "Key by hand + signal book (Recommended)". It stands as written below.

- **(Recommended) Put on the air by hand, with a signal book.**
  - **The book.** A seat's **signal book** gives each Stake a page: a cycle of channels from a fixed band, stepped on a beat both ends know. The Ledger issues a default book, and the player may rewrite it in the editor, as item 138 (1) asked of the codebook. The book also holds the seat's brevity codes, as item 138 (1) (h)'s sealed code table.
  - **The key press.** A **key** press puts a Stake **on the air**. It is made at a Stake whose record holds a commission, under the seat's own Mast, and it loads the book that is in the sealed playbook. Cable is not needed. This is radio's stricter, separate admission (point 69): a vouch, then a commission, then a key, each by hand.
  - **A rewritten book** reaches a Stake only when the Keybearer keys it there. A Stake on the air with an older book cannot hear pages written after its key press, and the Ledger warns of it. Units made at a Stake on the air carry its book. The Keybearer carries the whole book and speaks on the core's page (decided; the owner can veto).
  - *Why:* this is the owner's arrangement made beforehand, carried by the only courier the lore trusts.
  - *Feel:* the Mast's tip blinks on each step, drawn as the gateway sends it. A Stake on an older book shows a broken-tooth badge.
  - *Cost:* one press kind (the press row gains it, as it gained `underwrite`), one playbook block, and one table for each seat.
- **The Ledger's book only.** Keying loads what the Ledger issued, and the player chooses only which Stakes to key. It is simpler to learn and there is less to write.
- **No channels.** Each seat has one open channel, and false reports are met only by confirmation (question 4). It is the least to build, but it sets the owner's direction aside.

*Decided; the owner can veto.*
- A book holds integers only: channels in a band, and beats from a closed list. It is bounded and checked like a rote.
- The live channel is a pure function of the book and game time, with no new random stream.
- The band and the beats are rules rows.
- A Stake is "on the air", never "keyed", so the grade Unkeyed keeps its one meaning (`terms.md`).
- "Key" keeps three senses, each said in full: the **press key** the Keybearer carries; a **key press**, the act that puts a Stake on the air (to key it); and a Stake's **key**, its place on the air, which is what Lapses.

## 3. Overhearing, and Lapsed

**Answered in part** (item 383 (9)): a listener learns roughly where a speaker is. Whether it can read or imitate it stays open.

**Why it matters.** Rule 4 of `holdfast.md` section 3 says every step up is both a remedy and a poison. Radio is the only medium that can be overheard, so this is where speaking costs something.

- **(Recommended) Always heard; read only once the page is learnt.**
  - **What a listener hears.** Every broadcast is an emission. An enemy Mast or Sensor Spire in range hears that something spoke, and roughly where: the place is coarsened by a fixed rule, with no new random stream (AGENTS.md section 4.7; decided, the owner can veto), as heard gunfire's will be. That is an unconfirmed contact nothing fires on, as with heard gunfire (item 351 (5)).
  - **Learning a page.** A listener that has heard one Stake speak on enough of its page's steps (a rules row) has learnt the page. Its seat then reads that Stake's words and can speak in step with it (question 4).
  - **Lapsed.** At the next settlement the Ledger declares that Stake's key **Lapsed**: it is off the air but keeps its cables, grade and record, until a Keybearer keys it again on site to a fresh page (`holdfast.md` section 11's direction).
  - **Listening** is never heard (section 11). The Keybearer's broadcasts are emissions too, so a go-code from the field can give away where the piece a seat cannot lose is standing (section 9). The Ledger warns of both before the Push (rule 3).
  - *Why:* a longer page and a quieter Stake last longer, so the owner's channels buy real time. The window between learning a page and the settlement is where the contest is played.
  - *Feel:* a soft crackle and a ring on the listener's map, and "B4's key lapsed: overheard by an enemy Mast" in the recap.
- **Point 59's first direction.** One overheard broadcast lapses the key. Radio is then nearly unusable near an enemy Mast, and channels buy nothing.
- **Read always, Lapsed by count.** Words are read whenever heard, and a Stake overheard a set number of times lapses. Channels then guard nothing but the count. It is simpler, and it fits "No channels" in question 2.

## 4. False reports: what they can do, and how they are told apart

**Answered** (item 383 (6)): the first option, in the lore's terms of `link-brief.md` question 6, with the link as one more way to confirm.

**Why it matters.** No gun fires on radio alone, so a false report cannot kill directly. Its teeth are elsewhere. An unconfirmed report is no bar to a mandate (`sensing.md` section 3.3), so a false one can:
- draw defenders out of their sphere;
- send a raid at an empty place;
- wake a sealed plan (question 5);
- mislead the Steward's picture in the next Lull.

**Who can send one.** Under question 3's recommendation, a seat speaks in step in another seat's name only after it has learnt that page, and only until the settlement lapses the key. Until then it can send only noise off the page. The sending act is a sealed step or card in a closed vocabulary that the Ledger checks, like any broadcast.

**What it can never carry:**
- the kin mark, which cannot be forged (item 237 (1));
- a challenge answer: a challenge uses no network and cannot be overheard (`holdfast.md` section 4), and taking one stays held (`study.md` section 9).

**Not offered:** any form in which radio alone fires a gun (AGENTS.md section 1; item 290 (12)).

- **(Recommended) Reports off the page are set aside; reports in step are confirmed only another way.**
  - A report off the sender's live channel is set aside and counted on the Stake's log ("B3 set aside 4 reports off its channel").
  - A report heard in step stays unconfirmed until the seat has it another way: by cable, by its own machines' eyes, or when the sender comes home and tells it whole (`sensing.md` sections 3.2 and 3.3). "Witness" keeps its proof sense (`terms.md`).
  - Cards and conditions gain the readings "heard by radio" and "confirmed".
  - *Why:* this gives the book its teeth, and it reuses the flag and the medium that marks and reports already carry (`holdfast.md` section 4).
  - *Feel:* "the radio tells you now; the homecoming tells you true".
- **The same, plus agreement between two senders.** Two senders on the air reporting one contact make it **heard twice** (put to the owner as "corroboration"): drawn apart from other reports, preferred by mandates, never fired on. It is one more state to read. "Witness" stays for proof (`terms.md`).
- **No channel check.** Everything on the air is unconfirmed until confirmed as above. It is simple. A false report costs only the walk it wastes, and only confirmation guards against it.

## 5. Go-codes on the air

**Answered** (item 383 (10)): the first option, rolling codes.

**Why it matters.** A go-code is the one thing on the air that wakes a sealed plan: an Attack launch (the reserved arm `broadcast_received`), a route step, or a handler the seat itself sealed. Each waits on the code as a condition, under its own cooldown and fire limits (item 138 (1) (h); spec section 10). A false go-code is the radio contest's sharpest act: a wave launched early, into a waiting line.

- **(Recommended) Rolling codes.** A go-code counts only when all three hold:
  - it is heard on the live channel;
  - it comes from a sender holding the current book;
  - it is the code word for the current beat. The code word changes with the book's beat, so a code heard a minute ago and sent again is stale.

  Rolling go-codes are the spec's own named counter (spec section 18).
  - *Why:* this answers the sharpest false report with the owner's own mechanism.
  - *Feel:* "GO heard at 3:10; rolled out at 3:00: set aside".
  - *Cost:* the book already carries the beat, so it is one check at the listener.
- **The Keybearer's own voice.** A go-code the Keybearer sends carries its kin mark, which cannot be forged, so only codes from another sender can be false. It is very strong. It also widens what the birthright covers beyond the owner's ruling (item 237 (1)), so it is the owner's to say.
- **Codes as plain reports.** A plan waiting on a go-code wakes on any copy heard in step. It is the simplest, and a false go-code keeps its full strength.

*Not recommended:* a code that fires a handler directly, rather than as a condition it waits on. That would be a new receive path, and item 138 (1) (h) left it to the owner as a risk to accept. This brief does not propose it.

## 6. Static

**Why it matters.** Static drowns a channel you cannot read. Changing channel is the classic answer to it.

- **(Recommended) Not in M8; named for later.** M8 builds overhearing, false reports and Lapsed, and the play harness measures them first. The spec's radio model has no static. The Static Mast stays a planned name (`terms.md`), and "drowned in static" stays a reserved predicate (spec section 10). The Pall's crackle is sound, not a rule.
  - *Why:* each new pressure should be measured before the next one is added.
- **A Static Mast.** It drowns one channel at a time inside a dome of grey snow. A book that changes channel walks out of the dome on the next beat, so changing channel becomes a tactic. It needs a structure, a licence trigger and a dome in the coverage pass, inside P7's budget.
- **The Pall's static.** The ash sky weakens radio unevenly across the map. It is rich in lore, but it is a hidden factor in every report, which the Ledger could only roughly warn of.

## 7. Outcast, and whether a seat may cast out its own Stake

**Why it matters.** Outcast was named to tie the trust phase to the title (point 53): the pharmakos is driven out by its own city. Point 59 first made Outcast the result of an enemy's finished tampering at a Lapsed Stake, back to raw cards until purged. Point 59 was direction, not a ruling. Tampering is now a commander's act, at any Stake, built in M6 (items 290 (10) and 309 (2)). Point 59 also offered "The seat casts out its own".

- **(Recommended) Outcast is the seat's own act.**
  - **How.** A **cast out** row in the sealed playbook, which the Ledger applies as the Push starts, as it enters Stakes at a settlement.
  - **What it changes.** An Outcast Stake leaves the roll and the air, and nothing it says counts for its seat, by cable or radio. It keeps its grade and still defends itself, as a Stake in doubt does. Only its own Keybearer, on site, **purges** it: a scan that also keys it again.
  - **What it keeps.** It changes the seat's books, not the Stake. Nothing is sent to the Stake, so touch to change stands. It lowers trust and never raises it, so rule 1 (every rise begins with a hand) stands too. This is why it does not keep point 59's "back to raw cards": doing that from afar would change what a Stake's machines do with no walk.
  - *Use:* a Stake that is Lapsed or in doubt, which the commander cannot reach, and whose name the enemy may be using on the air.
  - *Feel:* its badge turns ash-grey with a broken ring, and the recap says "B4 was cast out by your Ledger".
  - *Changes:* `holdfast.md` section 8's decided rule that striking a Stake from the roll is a press on site by its own Keybearer, for this one case: casting out takes a Stake off the roll with no walk. It lowers trust only and sends nothing to the Stake, but it is a change made without a touch, and weighing that against touch to change is the owner's.
- **Only on site.** The same state, by the Keybearer's press there. Every act stays by hand. But it is nearly the strike from the roll that the press row already names (`holdfast.md` sections 8 and 15), and it is no help where the commander cannot reach.
- **By the Ledger's own finding.** A Stake whose radio reports are found false a set number of times is cast out unasked. It teaches the contest, but a fall the player did not write breaks rule 3.

## 8. Surety's price on the air

**Why it matters.** Point 57's price, as put, was that a guarantor and its wards can never join the radio network. Item 309 (3) has since let a guarantor join the cable network, and point 69 bars only wards. The batch decides whether the air follows (`holdfast.md` sections 7 and 20).

- **(Recommended) One rule for both media.** Wards stay off the air until a hand vouches for each: under question 2 a key needs a commission on the record, and a ward has none. A guarantor may be put on the air, as it may be commissioned.
  - *Why:* one rule is easier to read than two that disagree.
  - *Feel:* a forward cluster on surety is mute beyond its cable, so one walk buys Challenge but not a voice. That is the trade.
  - *Changes:* point 57's price as it applies to the guarantor, on the owner's word.
- **As put.** Guarantor and wards both stay off the air. The trade is sharper, but the guarantor's two media then disagree.
- **No price on the air.** Surety ground may be put on the air freely. The cable bar becomes surety's only price, and question 2's commission rule has to make an exception.

## 9. The flying scout

**Why it matters.** The owner named it (item 359 (2)): radio suits a scout that flies. It would be a new kind of machine, the first that does not walk.

**In the lore.** A light drone skimming a set height under the ash ceiling, with a radio and no gun. Its working name is **Kite**; the name is the owner's to choose. What sees is seen (`sensing.md` section 2): its high eye clears ridges, and its high top shows it to every gun that looks. Walls and craters do not stop it.

**What it changes.**
- *The sim:* a second way of moving, straight over the column tops with no graph search, which is cheap. Its rows are hashed and saved, and the ground it flies over is learnt as any unit's is.
- *Sight:* its own eye and top rows.
- *Reports:* by radio inside its seat's Mast coverage, unconfirmed; whole and confirmed when it lands at a Stake.
- *The Ledger:* a straight flight is priced without a path.

**Answered** (item 360 (3)): the owner picked this question's first option, put to them as "M8, last lane, with radio (Recommended)". It stands as written below, and the flyer's name is still the owner's to choose.

- **(Recommended) In M8, as its last lane, made at a Survey Stake, beside the walking scout.** In this option, direct-fire guns, Sentries and raiders can hit it, and a mortar cannot. Picking the option rules that. Its radio reports need a Mast; without one it reports only on landing.
  - *Why:* it is radio's best user, and the owner named it.
  - *Written fallback now,* as AGENTS.md section 10 asks: if it breaks M8's tick or size budget, it moves to S5, and M8 closes with walking scouts that carry a radio.
- **In M8, with no radio.** It reports only on landing. It is simpler, but cut off from the reason the owner named it.
- **Later (S5 or after).** M8 builds radio alone and scouts walk. It is the smallest M8, and radio's best user waits.

## 10. The kin tag as something heard

**Why it matters.** The kin tag lets a friend pass a Vouched Stake's guns with no challenge wait (`study.md` section 3.1). `s4-plan.md` section 8.10 asks whether an enemy listener may hear it. A challenge itself cannot be overheard (`holdfast.md` section 4).

- **(Recommended) Heard as a presence, never read.** An enemy Mast or Sensor Spire in range hears that a tagged unit is roughly here, as an unconfirmed contact nothing fires on. It never learns the kin mark.
  - *Why:* the beacon's tag setting (`set_kin_tag`) becomes a real choice between fewer own-fire losses and silent units, which answers `holdfast.md` weak point 3, that one rote may dominate.
  - *Feel:* tagged raiders trail a faint pulse on the enemy's map.
- **Silent.** Never heard, so the tag is a pure upgrade once proved.
- **Heard and placed exactly.** The listener gets a confirmed place, which makes tagging a trap.

## 11. Heard gunfire on the air

**Why it matters.** Gunfire is heard beyond sight (item 351 (5)). Whether radio carries it was held for the radio contest (items 289 (6) and 351 (7)).

- **(Recommended) Yes, as any report.** A Stake on the air that hears a shot may pass it on by radio, as an unconfirmed report with its two times.
  - *Why:* it follows question 1's rule with no new state.
  - *Feel:* "shots heard near B6, reported by radio 0:20 ago".
- **No.** A heard shot travels by cable or on foot only. It is simpler, and the far edge stays quieter.

## 12. `study.md` section 6.3's two proposals

**(a) Is an order heard on the air and refused a challenge passed?** Machines never obey the air, so every such order is refused.

- **(Recommended) Only a stale code caught in step.** A go-code heard in step, and set aside because its code had rolled out (question 5), counts as a challenge passed at that Stake, once per sender per Push. It counts only when the message's true origin, which the sim keeps (above), is another seat's, so a seat cannot feed its own record. The settlement tells it as a challenge passed. That also tells the seat an enemy has its page, which is a reason to key it again.
  - *Why:* the enemy came close, and the record shows the Stake held. Noise off the page counts for nothing.
- **Any refused order, once per sender per Push.** This is the proposal as written: an enemy who floods the air feeds its target's record. It is simpler to read.
- **No.** Radio feeds nothing to the record, just as it witnesses nothing.

**(b) Does a Lapsed key-core take tampering acts at half time (`tamper.lapsed_percent`)?**

- **(Recommended) No.** Lapsed is about the air, and tampering about the hand. M6 built tampering on its own terms (item 309 (2)). Kept apart, each stays readable.
- **Yes.** Overhearing a Stake also opens it to a hand. It is a real combination, and one more rule to learn.

## 13. The radar lab

**Why it matters.** The owner folded the radar lab into the radio contest (item 226 (6), point 18), and `s4-plan.md` section 8.10 carries it. Item 140 settled its shape: the owner chose path 3, the lab first as a walled, float-allowed test-bed (item 140 (1)), approved the crate in principle, never to ship, starting after S2 (item 140 (3) (a) and (b)). No lab is built yet. What stays open is the owner's: the map's scale in metres per voxel (item 138 (4) (e)), which stage gets in-sim radar, and the memo's other questions (item 140 (3)).

- **(Recommended) Named, not built, in M8.** The Mast and the Spire listen as this batch rules, and no radar physics enters the sim.
  - *Why:* M8 is already the half's largest milestone, and the lab's open questions are the owner's.
- **The lab's first phases in M8.** A research tool outside the game's tick, as item 140 approved it. Its phase 0 is a contract pull request that stops for the owner (AGENTS.md section 5; item 140 (3) (a)), and the metric scale is set before the lab needs it.

## What the main session builds once this is answered

- **`radio0` (contract), in one pull request:**
  - the signal book and the key press;
  - Lapsed and Outcast, with their events;
  - the broadcast bodies under the `BroadcastStep` marker, resolved by these answers;
  - `broadcast_received` and `accept_broadcasts`;
  - the new readings, the rules rows and the save format.
- **`radio1` (the sim):** Mast coverage, the key press, channels in step, overhearing and learnt pages, Lapsed at the settlement, cast out and purge, and reports by radio with their medium and two times.
- **`radio2` (the Ledger):**
  - refusals only of what can never work;
  - warnings for a Stake on an older book, a go-code that may roll out, and a broadcast that may give the Keybearer away.
- **`radio3` (Easy's plays and readings):** raise a Mast, key, key again, purge, and "a Stake of yours is Lapsed".
- **`radio4` (the client):** dashed radio contacts in the Push view, the Mast's beat, the Lapsed and Outcast badges, and the signal book in the editor, all drawn as the gateway sends them.
- **`fly1` to `fly3`, if question 9 lands in M8:** the flyer in the sim, then the gateway and the Ledger, then the client.
- **`p7` (the bench):** coverage for 200 Masts within 1 ms, the half's depth gate.
- **Text, in the lanes that make it false:** `holdfast.md` sections 7, 11 and 20, `study.md` section 6.3, the spec's radio passages, and `terms.md` (signal book, key, on the air, purge, cast out).
