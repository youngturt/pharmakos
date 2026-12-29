<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Signals: one law for everything said and heard

*A proposal for the owner, written from their answers and words of 2026-12-28 (decisions-log item 395). It draws `radio-brief.md`, `link-brief.md` and `air-brief.md` into one design and replaces their open questions with the five in section 9. **Proposed** marks what is new here and not ruled. Every number is an example for a rules row, and nothing is tuned. The AI review of this proposal is not independent review.*

## 1. The whole of it

Your news travels four ways, and each has one job.

| | Its job | Who can hear it | Is it believed? |
|---|---|---|---|
| **Cable** | Home. Everything a cabled Stake sees | Nobody else | Yes |
| **A hand or a walk home** | The truth, late | Nobody else | Yes |
| **Radio** | What cable cannot do: what flies, what fights in the field, what is cut off, what lies | Anyone near enough for how loud it is | Rumour until confirmed |
| **The link** | A few sure words | Only your own ends | Yes, unless an end is in doubt |

**The law of the air (proposed): the louder you speak, the farther you are heard, by both sides.** Reach, being found, being overheard, lying and static all follow from that one sentence, so a player learns one thing and can work out the rest.

A cabled Stake says nothing on the air. A Stake beyond cable stays silent too, until something happens that you told it to call about. So every sound on the air means something: a flight, a fight, a cry or a trick.

**What stays ruled.** Radio and the link carry news, never orders. Only a hand changes a Stake. No gun fires on an unconfirmed contact alone. Two senders who agree prove nothing. A Stake is put on the air by a key press, and its channels come from the signal book. Go-codes roll. The link is the tally, with one piece in the commander's key.

## 2. Four voices

The owner named four uses: flight, espionage, desperation, and short-range talk between units. Each is a loudness.

| Voice | Read within | Noticed within | Who uses it, and why |
|---|---|---|---|
| **Whisper** | 24 voxels, a Stake's radius | 48 | Units in the field, to other units near by: two raids, a raid and a scout, a Keybearer and its escort |
| **Call** | 96 voxels, a quarter of the map | 192 | A scout aloft, telling as it flies; a raid with news |
| **Shout** | The whole map | The whole map | Desperation: a Stake cut off and under attack, a hunted Keybearer |
| **Silence** | – | – | Espionage. Listening is never heard |

- **You choose when each is used, and a hand sets it.** For each Stake and force you write what is worth a call and what is worth a shout, from a closed list: *enemy near*, *under attack*, *cable cut*, *commander hunted*, *target gone*. The default is quiet. A Stake takes these settings, like any other, from the Keybearer's visit; a force takes them as it leaves.
- **Whispers join what fights apart.** The units of one force already share what they see, as built (`sensing.md` section 3.2), and that stays free and silent. A whisper reaches past the force: a second raid behind the hill learns of the gun the first one found, as rumour, and an enemy listener close by learns that somebody is there.
- **A shout has two prices.** It tells every listener on the map which way you are. And it burns heat: a loud voice draws on the Stake's power as it speaks, so a Stake that shouts goes dim for a moment and a dark one cannot shout at all. So a Stake the enemy has already found still pays for each cry.
- **The Mast is the seat's great ear and mouth.** A raider's own set is small. The Mast hears a call and puts it into the seat's picture. The taller it stands, the louder it speaks and the fainter the voice it can hear. With no Mast standing, calls and shouts reach nobody at home, but a squad can still whisper. *This changes one sentence of the spec, that destroying the Mast silences the network.*

## 3. How it really works, in whole numbers

Radio strength falls with the square of distance: twice as far is a quarter as strong. The sim already compares squared distances exactly, so it can use the real law with no fractions but one, which is rounded down.

- **Strength** at a listener is loudness ÷ distance².
- **Static** is the same sum, for whoever is making noise.
- **The floor** is the quiet air's own hiss, which counts as one, plus all the static that arrives.
- **Noticed** when strength reaches the floor. **Read** when it is four times the floor. That is why you can be noticed from twice as far as you can be read.

A worked case. A Static Mast as loud as a call stands 96 voxels from your listener. Its noise arrives at four times the quiet air's hiss, so the floor is five times higher than usual. A call that read at 96 voxels now reads at 43. A shout, which reads from corner to corner of the map in quiet air, still reads at 243: you can shout through static, and be noticed.

### Containing it

Speaking is radiating, and what escapes is what you are overheard by. The skill of the air is to put just enough signal where a friend is and as little as you can anywhere else. There are four ways to contain it (proposed):

| Contain it by | How | What it costs you |
|---|---|---|
| **Loudness** | The softest voice that will reach | A friend has to be near |
| **Direction** | A **beam**: a Stake's dish, aimed at one place by the Keybearer's hand. Loud as a call along a narrow wedge, soft as a whisper everywhere else | It reaches nobody who has moved, and a listener inside the wedge hears all of it |
| **Time** | Say it once, all together, and be quiet | The news waits until there is enough of it |
| **Ground** | Speak from behind a ridge or a wall. A blocked line arrives at a quarter of the strength, so it reaches half as far | It is blocked for your friends that way too |

**And sometimes you want it to escape.** Bait is the same skill turned round: a Stake that calls too loudly, a beam that spills over an enemy Mast, a raid that whispers where it is not. A leak you meant looks just like one you did not.

The Ledger shows where each voice you have ordered will carry over the ground you know, before you seal: how far a friend can read it, and how far a stranger can notice it. It never says who is listening, because it does not know.

## 4. Being found

The owner's rule: a fix depends on how strong the signal is, how far away, and on several listeners that can compare notes.

- **One listener hears a direction,** drawn as a wedge. It cannot tell a near whisper from a far shout, because it does not know how loud you spoke. A stronger signal makes a narrower wedge.
- **Two listeners that can talk to each other cross their wedges.** The crossing is a patch: 96 voxels across if both heard you faintly, down to 24 if both heard you well. A third narrows it. Two that stand side by side hear the same direction and gain nothing.
- **"Can talk" is cable, a whisper, or a walk home.** Listeners on one cable cross at once. Two cut-off listeners each keep a wedge, and the patch appears when the second one's news arrives, by then with an age on it.
- **So there are three answers to being found:** contain what you say (section 3), kill a listener, or cut the cable between two of them.

A patch names no unit and no owner, and no gun fires on it. It is a place worth sending a scout or a raid. Listeners are Masts and Sensor Spires. Gunfire is not radio and keeps its own rule (item 351 (5)): any machine hears that a gun fired and roughly where, with no second listener, and static does not touch it.

## 5. What else a listener learns, and the tricks

Each rung needs more listening than the one below it.

| Rung | What the listener has | Real-world name | Your answer |
|---|---|---|---|
| 1 | Someone spoke, that way | Detection | Contain it: soft, aimed, brief, behind ground |
| 2 | Roughly where | Direction finding | Move after speaking |
| 3 | What sort: a squad, a scout, a Stake, a Mast, a Keybearer | Reading its signature | **A false signature** |
| 4 | The words | Breaking a hopping pattern | A longer page; a new key by hand |
| 5 | Your voice, to lie with | Imitation | Rolling go-codes; the link's tally |

**Signatures.** Every kind of set has its own sound: a scout's is thin and moving, a Mast's deep and still. A listener that hears one well enough learns what sort of thing spoke, and a Keybearer's is the one everybody is listening for.

The tricks this gives both sides (proposed):

- **False signatures.** A set can be told, by the same hand that sets its voices, to sound like something else. A Stake sounds like a Keybearer and draws the hunters. The Keybearer sounds like one more scout. Three raiders sound like a column. It is a costume and not a cloak: the loudness and the place are still true. It wears thin up close, too, so a listener that hears it very well hears the real set beneath, and one that watches for long enough sees a "Keybearer" that never walks.

- **Dummy calls.** A Stake told to chatter sounds like a busy front. It is bait at its simplest, and needs no stolen page. With a false signature, an empty Stake becomes a whole army that is not there.
- **False reports.** A listener that has learnt a Stake's page can report in its name.
- **The old code, played back.** It fails, because go-codes roll (ruled).
- **The spent page.** Every call uses up a step of a Stake's page, and a listener that caught enough steps has learnt it. You are never told that one did. The Ledger can only count what your Stake has said: *"B4 has used four steps of six. Anyone who heard them all has its page."* From then on the page is **Lapsed**: it may be known. You can send the Keybearer to key it afresh. You can go on using it and take the risk. Or, if you wrote it into the Stake at its last visit, a lapsed page **turns to lies**: it says what you planted, and your own book, which knew beforehand, ignores it. The enemy has worked to learn that page, and cannot tell which of the three you chose.
- **Static.** A **Static Mast** drowns the air around it, your own included. It never stops talking, so it is the easiest thing on the map to find: every listener that can notice it has a wedge on it. It is a structure with a licence and a price, both still to be designed. A book that changes channel slips past a mast tuned to one channel; a mast that drowns every channel is weaker on each.
- **Checksums and check-ins.** A garbled report is known to be garbled and is dropped, never half believed. A Stake told to check in on a beat makes its silence news: "B4 missed its check-in". This is also the ground the owner's idea for a captured commander stands on (item 383 (3), S5).

## 6. The link: a language in one byte

### The real thing behind it

The owner's "cubit" is a **qubit**, a quantum bit: the smallest piece of quantum information. Three facts about qubits fit the tally so well that little has to be invented.

1. **Matched pairs.** Two qubits can be made as a pair whose halves always agree when they are checked, however far apart they are. That is a tally stick.
2. **They cannot be copied, and looking at one changes it.** Nobody can listen in without leaving a mark, and nobody can record a word to play it back.
3. **With a matched pair already shared, one qubit carries two ordinary bits.** So **four pairs carry one byte**, and using a pair spends it.

One honest limit: matched pairs alone send nothing; in real physics something must still travel between the ends. In the lore that something is the thread, and how the old works drew it through ash is the part the cells no longer understand. The sim models none of this. A link is whole numbers and rules rows.

### The code

**One word is one byte, so the whole language is 256 words.** A second byte, when a word needs a place, names it: the map is 384 voxels across, which is 16 × 16 squares of 24, exactly 256 places. A square is as wide as a Stake's radius, and as wide as the best patch a listener can get.

| First half of the byte | Second half: sixteen choices | Then a place? |
|---|---|---|
| **I am** | safe, hurt, hunted, shut in, going dark, checking in … | yes |
| **I see machines** | four sorts, few or many, and which enemy: 4 × 2 × 2 | yes |
| **I see works** | eight sorts (a Stake, a gun, a Mast, a Spire …), and which enemy: 8 × 2 | yes |
| **It is gone** | the same eight sorts, and which enemy | yes |
| **Go** | go-code 1 to 16 | no |
| **Not yet** | go-code 1 to 16 | no |
| **True** | "sender 1 to 16 made this radio report" | no: its second byte is the report's check number |
| **False** | "believe nothing from sender 1 to 16" | no |
| *Eight more halves* | *kept empty: the roster, capture and coercion in S5, and what we have not thought of* | |

"I see machines: raiders, many" and "square 11-4" is a sighting in two bytes. It is sure but rough: a square, not a spot, so it sends guards and scouts and aims no gun. "True: B4, report 201" is two bytes that vouch for a call of five contacts. The check number is worked out from the report itself, so a lie slipped in while the word was crossing does not match it. No word is an order: a go-code is still a thing your own sealed plan was waiting for.

The words are the engine's, a closed list like every other vocabulary. **You write the codebook's order:** which words are worth saying, and which go first.

### How little it holds

- **One qubit a second.** A byte takes four seconds, a sighting eight.
- **A stock, spent by the word and filled by hand.** Every end is paired with home. Pairing loads it with 256 pairs: **64 bytes**, a little over four minutes of talk. In a long Push you run out of words before you run out of time. A word from B4 to the Keybearer passes through home and spends from both their stocks.
- **What waits too long is dropped,** and you see it dropped.

This keeps the owner's lean of item 383 (11), rationed words refilled only by hand, and puts bandwidth first. It rations sightings too. Your screen still shows the commander live (item 360 (4)); your *machines at home* know only what the link had room to say. As every shape in `air-brief.md` did, it lets the Keybearer's sightings reach home before it does, which changes items 337 (2) and 351 (2).

### What it costs

As `link-brief.md` and `air-brief.md` recommend (proposed): a Ledger licence earned while your Mast stands; a tall, frosted spar for each end, paired by the Keybearer's long press at a commissioned Stake; and heat for every end kept open, 3 kW at home and 2 kW forward. A browned-out end goes quiet and keeps its stock. An enemy commander can sever an end by hand. Static does not touch it.

## 7. Two minutes of it

**1:10.** Your first raid crosses the ridge and finds a gun. It whispers. The second raid, still behind the hill, turns aside.

**1:25.** An enemy Spire hears a whisper to its west. One ear, one wedge. It means little yet.

**1:40.** Your scout, high over the ash, calls: six machines moving on B4. Your Mast hears. Dashed rings.

**1:41.** Two enemy Masts hear the call too, and they share a cable. A patch, 48 across. The scout has already flown on.

**1:55.** Static rolls over the east. B4's calls stop arriving. A minute later you read *"B4 missed its check-in"*.

**2:05.** Your Keybearer sees the static's source: a tower, loud as a furnace. Two bytes, eight seconds: *I see works, Static Mast, square 12-6.*

**2:13.** B4 shouts. It gets through, and everyone on the map hears it. Its dome dims. *Raiders at the wall.* Then the thread ticks, eight seconds of it: *True: B4, report 201.* The dashed rings turn solid, and your guards move.

**2:21.** The enemy has been listening to your B7 as well, and learnt its page last round. B7 is calling for help. B7 is empty, and its page turned to lies when it lapsed.

## 8. Does it hold together?

| Checked against | Result |
|---|---|
| Touch to change | Holds. Nothing heard changes a Stake or a plan, and every voice, beam, costume and planted lie is set by a visit |
| The Overwrite's lesson, that the air lies | Stronger: radio is now a place where both sides lie on purpose |
| Cutting a cable still hurts | Holds. A cut Stake must shout to be heard, and it is found when it does |
| A commander's walk still matters | Holds. Keys, pairings, refills and the truth all need the walk |
| M7: each machine knows what it saw or was told | Holds, and whispers and shared wedges are built on it |
| S5's roster, capture and coercion | Room is kept: half the link's language, check-ins, and an end that can be severed |
| The same result on every computer | Holds. Whole numbers, one stated rounding, no new randomness |
| Speed | To be measured. Ground is asked only when somebody speaks, once for each listener; the Ledger's picture of where a voice carries is a coarse one |
| Later: relays, satellites, the radar lab | Each fits the law as a change to loudness or to who can hear. None is built now |

**What it would change, which is why it needs the owner's word:**

1. The spec's radio model ("no static", and no line of sight, which containing by ground needs) and its sentence that a lost Mast silences everything.
2. `radio-brief.md` question 6's recommendation to leave static out, on the owner's word that there should be ways to jam.
3. Items 337 (2) and 351 (2), for what the link says.
4. `holdfast.md` section 11, where a Lapsed Stake falls off the air until it is keyed again. Here it may go on speaking.
5. A go-code on the link cannot be false, which `link-brief.md` left for the owner to approve.
6. The proto comment that says the engine stamps a broadcast's true sender: the stamp becomes what the message claims, and the true sender is kept hidden for the recap.
7. The Static Mast, a planned name today, becomes a structure.
8. Stage S4 grows by one milestone (section 9, question 5).

## 9. Five questions

1. **Is this the law?** *Recommended: yes.* One rule of loudness, four voices, four ways to contain them, loud ones that cost heat, and Stakes that stay silent unless something you named happens.
2. **Do whispers work without a Mast?** *Recommended: yes, once you have earned the Mast's licence.* A squad's own small sets then survive the Mast's fall. The other way, everything dies with the Mast, is harsher and keeps the spec's sentence.
3. **May a spent page go on talking, and turn to lies?** *Recommended: yes.* It makes losing a page a choice, and the enemy can never be sure of what it stole. The other way, a lapsed Stake simply falls silent until it is keyed again.
4. **Is this the link?** *Recommended: yes.* 256 words, a byte for a place, one qubit a second, 64 bytes to a filling, go-codes on it that cannot be false. The looser way keeps sightings free and rations only the words.
5. **One milestone or two?** *Recommended: two.* **M8, Signals**: the voices and how they are contained, the Mast, being found, the signal book, go-codes, the link and the flying scout. **M9, the contest**: learnt pages, false signatures, false reports, pages that turn to lies, dummy calls and static. S4 closes after M9. In one milestone the same work would be the largest in the project, with nothing to play until late.

## 10. What it settles in the older briefs

- `air-brief.md` questions 1 to 5: replaced by sections 2, 4, 5 and 6.
- `radio-brief.md` question 6 (static): built, in M9. Question 10 (the kin tag heard): follows the law as a very soft voice, so it is noticed only close by. Question 11 (heard gunfire by radio): yes, as any report.
- Still open there, and blocking nothing in M8: question 7 (casting out a Stake), question 8 (surety on the air), question 12 (whether a refused order proves anything) and question 13 (the radar lab, recommended for later).
