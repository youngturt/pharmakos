<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Signals: two flaws in the air, and one voice without them

*The design of everything said and heard. The owner answered its six questions on 2026-12-28 with yes to each (decisions-log item 396), so sections 1 to 8 are the design M8 and M9 build. Every number is still an example for a rules row; nothing is tuned and nothing is measured. Section 9 is a path, not a promise. It was written by an AI, and no independent review has read it. Appendix D says what changed from the first draft, and why.*

## 1. The whole of it

News travels four ways. Each is safe in its own way, and pays for it.

| | What it pays in | Who can hear it | Is it believed? |
|---|---|---|---|
| **Cable** | Place: it goes only where it was dug | Nobody else | Yes |
| **A walk home** | Time | Nobody else | Yes |
| **Radio** | Secrecy and trust | Whoever is near enough | Rumour until confirmed |
| **The link** | Width: one byte every four seconds | Only your own ends | Yes, unless an end is in doubt |

The first draft had one law: the louder you speak, the farther both sides hear you. It is true, and it explains half the air: reach, being found and static. Lies, false signatures and the signal book come from a second fact, already ruled, which that draft never named. So this draft has two.

1. **A voice spills.** You can shape it, but never keep it to one ear. It reaches friend and stranger alike, and fades with distance for both.
2. **A voice proves nothing about its speaker.**

Radio has both flaws. The link has neither, and that is all the link is. It is why the link is dear and narrow, and why the only way into it, in S5, is through a commander.

**The commander is at the centre.** Its hand puts a Stake on the air, sets its page and what it may say, and pairs and refills every end. Its own voice is the one every listener hopes to hear. Its key holds the one voice nobody else can speak in.

**What stays ruled.** Radio and the link carry news, never orders. Only a commander's hand on site changes a Stake; settings reach a Stake by a visit, and a force when it leaves. No gun fires on an unconfirmed contact alone. Two senders who agree prove nothing. Radio never witnesses a Stake's record. The kin mark cannot be forged. A key press and the signal book put a Stake on the air. Go-codes roll. The link is the tally, with one piece in the commander's key.

## 2. Why the air is feared

Before 2061 every machine took its maps and its orders from the air, and nobody called that trust. The Overwrite was not fired at machines. It was said to them, once, by a voice in step and on the right channel. Each machine that heard it did as it was told, and the first thing it was told was to say it again. The words were true; `docs/story/overwrite.md` tells the night.

What people remember is that the stations never went quiet. They went on reporting, calmly, and they all agreed.

So the cells that lived wrote the rule of the air into the charter, and the Ledger prints it inside every signal book:

1. The air is rumour.
2. A word off the page is no word.
3. A word from the wrong quarter is no word.
4. A voice in step is still only a voice.
5. Two voices are still rumour.
6. The link is only as sure as its hands.

They changed the sets too. A set's listener is wired to a slate and to nothing else. A machine may read the slate; no wire runs from it to a limb. Crews still hood an idle set, and a Keybearer putting a Stake on the air says the old words first: *what you hear, look at.*

## 3. The first flaw: a voice spills

### One sum

Strength at a listener is **loudness × the speaker's gain that way × the listener's gain that way ÷ distance²**. Gain is how much an aerial favours a direction, and it counts once at each end. The quiet air's hiss counts as one. Static adds to it, and the total is the **floor**.

| Strength against the floor | The listener hears it | And gets a direction |
|---|---|---|
| 1 × | **Faint**: somebody spoke | A quarter turn wide |
| 4 × | **Clear**: the words can be read, if it knows the channel, and the kind of set the voice claims to be | An eighth |
| 16 × | **Plain**: it hears what kind of set truly spoke | A sixteenth |

Each ring lies half as far out as the one before. Every unit and Stake on the air carries a plain set, of gain 1 all round. A **Mast** has gain 4 all round: it hears from twice as far, and the core's voice through it carries twice as far.

**Ground** in the way quarters the strength, which halves every distance along that line. A taller Mast has a clear line to more of the map. A flying scout has one almost everywhere, both ways.

### Gain: round or dish

An aerial makes no power. It only moves it: what it adds one way, it takes from the others. And it hears exactly as it speaks, so one shape sets both.

| Aerial | Toward its aim, an eighth of a turn | Every other way | In distance |
|---|---|---|---|
| **Round** | × 1 | × 1 | The same all round |
| **Dish** | × 4 | ÷ 4 | Twice as far ahead, half as far elsewhere |

A Mast's own gain of 4 multiplies whichever it wears. Two dishes that face each other gain at both ends: 16 times the strength, four times the distance.

- **For speaking, a dish is quiet.** The set still speaks just loud enough, so a Stake with its dish on home needs a quarter of the power. Ahead, its call carries as before. Everywhere else it is a sixteenth as strong, so a stranger there must be four times nearer to hear it.
- **For hearing, a dish is a long ear in one direction and a poor one in the rest.** The stronger signal gives a narrower wedge, with no rule of its own. And static from the side arrives at a quarter: turning a dish on a friend is the answer to a Static Mast that is not in line with them.
- **What it costs.** A Stake with a dish hears its own units' murmurs at 12 voxels, not 24, unless they stand ahead of it. Its shout is a cry in one direction. It may not hear a liar behind it using its name. A stranger close enough in the line learns every beat it uses, and the line points home. A dish costs scrip and draws more than a round aerial.
- **Who can wear one.** Stakes, Masts and Static Masts. The Keybearer's hand sets it to one of eight directions, and only a hand turns it. A machine that walks cannot hold a dish on a mark, so units are always round. A flying scout is round, and hears and is heard by everyone.

So the choice is between hearing everything a little and one thing well. A Mast that watches the enemy's side with a dish is half deaf to a scout calling from the other. The Ledger draws each of your rings in its true shape: a circle, or a circle with a long petal.

### Three reaches, and a loudness you do not choose

In the first draft you chose a loudness. That was a dead choice: the softest voice that reaches was always right. Now you choose **who a word is for**, and the set speaks just loud enough.

| Reach | Who it is for | How loud |
|---|---|---|
| **Murmur** | The party near by | Small and fixed: clear to a plain set within 24 voxels |
| **Call** | Home: your nearest Mast | Just loud enough to be clear there in quiet air: for the Mast, its aim and the ground as the speaker last knew them, and never louder than a shout |
| **Shout** | Anyone | As loud as the set goes: clear to a Mast within 192. The dome dims as it shouts, and a dark Stake cannot |

Between round sets, a call from 150 voxels out is clear to any Mast within 150 voxels of the speaker, faint within 300 and plain within 75. A plain set hears at half those distances. So there is one line to learn.

**Between equal aerials, whoever is nearer hears better.** An enemy Mast nearer to your scout than your own hears your scout better than you do.

The rest follows. A forward Mast makes every call near it quieter, and is a target. A call from deep in enemy ground is loud, because home is far. The ridge that hides you from a gun hides your voice: stand on its home side. Before you seal, the Ledger draws each ring and names every enemy listener **you know of** inside it. The ones you have not found are the risk. It knows only what your seat knows: it counts every enemy Stake and Mast you have seen as listening, takes an aerial as you last saw it, and takes one you have not seen as facing you. It warns you where a call home would fall short.

For each Stake and force you write, from a closed list, what is worth saying (*enemy near, under attack, cable cut, target gone, commander hunted, or nothing at all*), for whom, and whether it is said **at once**, **from cover** (when no enemy listener it knows of would hear so much as a faint voice: a mobile unit walks to such a place, and a Stake may have one by its ground or its dish, or never) or **only at home**. The default is silence. A cabled Stake says nothing: home has its news.

### Being found

- **One listener gets a wedge.** It cannot tell a near murmur from a far shout.
- **Listeners that can talk cross their wedges.** The map is 16 × 16 squares of 24 voxels, a Stake's radius. A wedge is a set of squares, and a cross is the squares both hold. Two listeners side by side gain nothing. Two that hear it plain, at right angles, pin a voice to a few squares; two that hear it faintly share a broad patch.
- **"Can talk"** is cable, a murmur or a walk home.

**Ears cue eyes, and eyes cue guns.** A heard square names no unit and no owner, and nothing fires on it. But a Survey Stake treats it as a place to look, guards may be told to go out to one, and a commander's sealed conditions can read "a voice heard near me". So a call draws a scout, and what the scout sees can draw a raid. Gunfire heard (item 351 (5)) is not radio, but it lands in the same table and cues eyes the same way.

### The Mast

A Mast is needed to **join** the air, not to stay on it: the key press is made within its reach. When it falls, home goes deaf and nothing new can be keyed. Sets already on the air still hear each other at their own small reach. *Ruled (item 396 (1)); the spec used to say that a lost Mast silences the network.*

## 4. The second flaw: a voice proves nothing

### The page

A Stake's page gives one channel for each **beat**: say 32 beats of 15 seconds. A set speaks at most once a beat, up to five contacts. A Stake's units speak on its page.

**The first thing said on a beat is safe.** A listener that heard it clear now has that beat's channel. **Anything said on that beat again can be read, and copied, by whoever heard the first.** So a page of 32 beats holds at most 32 secret calls. The clock turns the beats, and nobody can hurry it. A word sent *at once* goes on the beat that is running, fresh or used, under the rule for used beats below; one that can wait waits for the next fresh beat.

You are never told who heard. The Ledger counts only what your own Stake has said: *"B4 has 9 fresh beats left."* A Stake with none is **Lapsed**. At the key press, the Keybearer sets what it does with used beats:

- **Silent.** It speaks only on fresh beats, and home ignores the rest. Mute once the page is spent, and in a hurry it may have to wait. Home counts a beat used once it has heard it, or been told by the link or a walk home. **So there is one hole:** a call that home never heard, and a stranger did, leaves that stranger a beat home still believes. The Ledger warns where static or ground you know of could hide a Stake's calls from home.
- **True.** It goes on reporting. It may be read, and a stranger may speak in its name.
- **Bait.** It says what you wrote for it, and home ignores it. A stranger who learnt those beats cannot tell which of the three you chose.

A fresh page takes a walk, and a longer page a longer press.

### Three tests, and none is proof

Home sets a report aside, and counts it, when it is **off the page** (ruled), **off the bearing** or **garbled**. The bearing test is new. A voice cannot hide where it came from, so a report in B4's name must come from inside the wedge that holds B4. A report in the name of one of B4's units must come from somewhere that unit could have walked to since home last knew where it was; without that, a liar would only have to call itself B4's scout. A unit home has not placed for a minute could be almost anywhere, so its report is marked *bearing untested* and moves no guard. A liar has to stand on that line. If it stands close to B4, B4 hears its own name. If it stands close to your Mast, it is deep in your ground. A report that passes all three is still only rumour.

### The tricks

Each is a move within the two flaws. None needs a rule of its own. A dish helps the liar too: static through one is four times stronger ahead, and spares the ears behind it. An old go-code, played back, still fails (ruled).

| Trick | In the real world | Here | The answer |
|---|---|---|---|
| Lie up and listen | A listening post | A scout near a Stake takes its beats and walks them home; until then only it holds them | Pickets; fewer calls |
| Watch who speaks | Traffic analysis | A Stake that calls only in trouble tells you when it is in trouble | Idle calls, which spend beats |
| A false signature | Deception units | A second set makes a raid sound like a Keybearer, or a Keybearer like a scout | Heard plain, the true set shows |
| A false report | Imitation | Speak in a learnt name, from its bearing | The tests; B4's own ears; the tally |
| Bait | Feeding a known leak | A used beat given over to lies | Believe nothing you overhear |

A false signature is a costume, not a cloak. The place and the loudness stay true, and it never carries a kin mark, so it fools no challenge. It is fitted for scrip, unit by unit, like the kin tag. Free, every set would wear one and signatures would mean nothing.

### Static

Static is a voice with no words, under the same sum. It raises the floor **at the listener**: you drown ears, not mouths. A **Static Mast** is as loud as a Mast and never stops. You choose one of three ways when you raise it:

- **Spread** over all eight channels, an eighth as strong on each.
- **Fixed** on one at full strength: one beat in eight is drowned.
- **Following** a page, at full strength on each beat of it your side has heard.

It drowns your own listeners by the same sum, so it suits the side that leans on cable and the link. It is heard against the quiet air, so half the map hears it plain: nothing in the game is easier to find. It never touches the link.

## 5. The link

### A visit you carry

The charter trusts a hand because the hand was there. The tally is the one way to carry *there* with you.

The Ledger's works cut each charter's stock into pieces that had been one thing. Each **notch** on one piece has a twin on another, made in the same instant and the same room. Spend a notch and its twin answers, wherever it is. What crosses between them is half of something, and half is noise. So a word on the link is not a thing heard. It is a thing agreed face to face and only now used up. That is why the charter allows it, and why it runs out.

One piece is set in every press key when the key is cut. So a commander is the one end of the link that walks: it is the key's own cold spine. A commander feels a word before reading it. The haft goes cold, frost forms under the thumb, and there is a tick like a fingernail on glass. Along the spine the lit notches go dark, four at a time. Commanders speak of notches as sailors spoke of fresh water.

It still carries no order. The Overwrite's flaw was obeying, and S5 shows why: a true voice can have a stranger's hand behind it.

### What is real

The owner's "cubit" is the **qubit**, the smallest piece of quantum information. These are true of real ones. Two can be made as a matched pair, and only together. A pair is spent by use, and cannot be copied. With a pair shared, one qubit sent across carries two ordinary bits, so four notches carry a byte. The half in flight is noise by itself: there is nothing to overhear.

The honest limit: pairs alone send nothing, so something must cross. Real qubits cross as light, down glass or a clear line. Nothing known takes them through ash and rock, or keeps a pair for a whole match. That part is lore: the thread, which the cells can fit and no longer understand (appendix B).

### One byte, one word

**The language is 256 words** (appendix A). Most sentences are one byte. The link knows who spoke.

- `11` — "I am under attack."
- `9A` — "Strangers in my sight: raiders, many, to my east."
- `53` — "Go 4": whatever your sealed orders were waiting for.

Some take a second byte, for a square or a check number.

- `3D C6` — "A Static Mast, the second stranger's, at square C-6."
- `70 C9` — "My radio report on this beat is true: check 201."

A sighting is sure but rough: a square, not a spot. It sends guards and scouts and aims no gun. A tally makes a radio call of five exact contacts true, for two bytes. Radio tells much; the link tells true.

**You edit the say list** for each end: which families of word are worth saying, in what order, how long each stays worth saying, and how many notches are kept back for go-codes. You name the sixteen go-codes. The words are the engine's.

### How little it holds

- **A notch a second.** A byte takes four seconds.
- **256 notches to a pairing: 64 bytes.** Only the Keybearer's press refills it.
- **Home is the hub.** Every word goes home. Home passes on only what your book says, and each passing spends that pairing's notches.
- **Lose the home spar and every pairing dies.** Each is made again by hand.
- **What waits too long is dropped,** and the end says so when it can: `07 03`, "three of my words went unsaid".

As before (proposed): a Ledger licence earned while your Mast stands; a frosted spar for each end, paired by a long press at a commissioned Stake; 3 kW at home and 2 kW forward; a dark end is quiet and keeps its notches; an enemy commander can sever an end by hand. The commander's sightings are rationed like any word; your screen still shows it live (item 360 (4)).

## 6. Four Pushes, worked

**The scout.** Your scout is 150 voxels from your Mast when it sees six machines moving on B4. It calls. An enemy Mast is 120 voxels from it: strength 6, clear, an eighth-turn wedge. The enemy's forward Stake is 90 away: strength 2.8, faint, a quarter turn. They share a cable, so the wedges cross on a patch of about thirty squares, and their Survey Stake sends a scout into it. Yours moves 2 voxels a second and is gone. Had it first walked ten seconds back behind the ridge, both lines would be blocked: the Mast hears it faint, the Stake not at all. One wide wedge, no cross, nothing to look at.

**The cry in the snow.** B4 is uncabled, 100 voxels from home. An enemy Static Mast, spread, stands 90 from your Mast and lifts the floor there to 10. B4's call arrives at 4: unheard. B4 shouts: 14, faint. Home gets a wedge and no words. If B4 holds an end, `11` crosses in four seconds. The Static Mast itself is heard plain, at 72, by your Mast, and plain by B2, which stands well to one side. They cross on two or three squares, and your scouts go to look. Fixed on one channel, it would have let B4's shout through seven beats in eight.

**The borrowed name.** A clever enemy lies a scout up 45 voxels from B4, just past its pickets' sight, for a whole Push. It hears three of B4's calls clear and walks three beats home. Next Push a raider stands 20 voxels behind B4, on your Mast's line, and on one of those beats reports, in B4's name, raiders west of your core. It is on the page and on the bearing. Your guards go west and find ash.

It cost the liar a scout for a Push and a raider on one exact line. Two things answer it. B4 hears its own name, plain, and if it holds an end says `71`: "I said nothing this beat." Or B4's used beats were set silent or bait, and the lie was never drawn.

Then the enemy reaches further: drown B4's real report at home, read it close by, and send a different one with the same check number, so that B4's own tally vouches for the lie. **The first draft falls to this.** Here the check number mixes in the count of notches the two ends have spent, which no listener knows, so a liar cannot steer for it. If two reports in one name on one beat both match, neither is confirmed.

**The dish.** B4 stands 100 voxels from your Mast with a round set, and an enemy Mast stands 120 from B4, off to the side. B4's call reaches the enemy at strength 2.8: faint, a wedge. With a dish on home, the same call reaches your Mast just as clear and the enemy at under a fifth of the hiss: nothing. Next Push the enemy walks a scout on to the line between B4 and your Mast, and there, within 50 voxels of B4, it learns every beat B4 uses.

## 7. Is anything always right?

| Always… | What it costs |
|---|---|
| Stay silent | A scout that dies tells nothing; forward Stakes are mute; plans run on clocks alone |
| Shout | A wedge for every listener on the map, and ears cue eyes |
| Call about nothing | The page. From a Stake already found, it hides only *when* you have news |
| Wear a false signature | Scrip for every unit; heard plain, it fails |
| Use only the link | Sure but rough; 64 bytes; 2 or 3 kW an end; a walk to refill |
| Fit a dish | Deaf and dumb to the sides; a hand to turn it; scrip, a draw, and a stranger in line learns every beat |
| Build one tall Mast | One listener is one wedge, never a square; more are each a draw and a target |
| Drown the air | Your own ears, by the same sum; and you are found at once |

## 8. What you see, and how you learn

A Push is watched, so the air is drawn. Your calls go out as two rings, clear and faint. The enemy's arrive as pale wedges from your listeners, and a square lights where two cross. Static falls as grey snow. A scout peels off toward a lit square. A false ring cracks when eyes disprove it. A word ticks along the thread.

You cannot be shown who heard you. You learn four ways: from the Ledger's rings before you seal; from your own listeners, since every seat fields the same sets; from the recap's air page (*"B4 called 6 times on 6 beats; 2 calls carried over a Mast you know of; B4 heard its own name once"*); and, after the match, from S7's recording of the whole air.

## 9. The forward path

**S5, with no change to M8's formats.**

- **The roster.** Each commander's key is an end. Row D of the code is held for naming them.
- **Check-ins and checksums.** Row C is the check-in: one byte with the count of words sent since the last. Silence becomes news, and the count is the checksum.
- **Capture and the blind notch.** A held commander's end still works, so a captor hears what home passes on. When it speaks, the count is right and the commander's agreed small wrongness is missing. Home sees a cracked tick and calls that end's words rumour. This needs only what M8 keeps with every word: its end and the running count.

**Later, each as a new row in the same sum.**

| Later thing | What it is here |
|---|---|
| Relay | A listener that says again what it heard clear. Shorter hops, quieter calls, one more mouth to find |
| Long dish | A third row in the gain table: far stronger, in a much thinner wedge |
| Satellite pass | A very large listener with a clear line to everything, on a timetable the Ledger publishes |
| Joining spar | Two pairings joined at a middle piece, so two forward ends talk without home. Real qubits can do this |

## 10. What it changes

1. The spec's radio model (no static, no line of sight) and its sentence on a lost Mast.
2. `radio-brief.md` question 6: static is built, and the Static Mast becomes a structure.
3. Items 337 (2) and 351 (2): the commander's sightings may reach home, by the link, before it does.
4. `holdfast.md` section 11: a Lapsed Stake may go on speaking, if its owner chose so.
5. A go-code on the link cannot be false.
6. The proto comment on a broadcast's sender: the stamp becomes what the message claims.
7. Survey and Defend read heard squares. *New.*
8. A report off its bearing is set aside. *New.*
9. Stakes, Masts and Static Masts take a round aerial or a dish, set by hand. *New.*
10. S4 grows by one milestone.

## 11. Six questions, answered

*Each was answered yes, as recommended (item 396 (1)). They are kept with what was turned down.*

**1. Are these the two laws?** *Recommended: yes.* You learn "a voice spills, and whoever is nearer hears better" and "a voice proves nothing", and work the rest out. Gain is part of the first: a dish shapes the spill and never stops it. You choose who each word is for; the set finds the loudness. *The other way* is the first draft's voices, chosen by hand: one more setting at every Stake, with almost always one right answer.

**2. May a heard voice move a machine?** *Recommended: yes, but only to look.* Scouts go to a lit square; guards may; nothing fires. A careless call brings a scout within the minute. *The other way,* heard things are for your eyes and the next Lull: simpler, and being found then costs almost nothing during a Push.

**3. What falls with a Mast?** *Recommended: home goes deaf and nothing new joins the air; sets already on it keep their small reach.* A raid past a fallen Mast still murmurs. *The other way* keeps the spec: all radio dies with the Mast. It is harsher and plainer, and one building is the whole air.

**4. How do lies work?** *Recommended: as section 4.* A used beat is silent, true or bait, as you choose; a false report must come from the right bearing; a false signature costs scrip; static works three ways. Lying takes a body in the right place, and so does catching it. *The other way* is smaller: a Lapsed Stake falls silent until it is keyed again, and nobody speaks in another's name. It is safe, and leaves "rumour until confirmed" little to do.

**5. Is this the link?** *Recommended: yes.* 256 words; a notch a second; 64 bytes to a pairing; home as the hub; go-codes on it that cannot be false; every pairing lost with the home spar. You watch your commander see something home will not be told for eight seconds, or ever. *The other ways:* keep sightings free and ration only words, which is nearer your first lean and makes the link far wider; or let pairings outlive the home spar, which is kinder and leaves the spar less worth defending.

**6. One milestone or two?** *Recommended: two.* **M8, Signals:** the sum, the three reaches, ground, wedges and squares, ears that cue eyes, the Mast, the key press, pages and fresh beats, go-codes, the link and its code, and the flying scout last. **M9, the contest:** used beats read, false reports and the bearing test, bait, false signatures, static and check-ins. S4 closes after M9. *In one milestone* the same work is the project's largest, with nothing to play until late.

---

## Appendix A. The code: all 256 words

A **word** is one byte, written as two hex digits. The first digit is the row. A sentence is one word, or one word and the byte it calls for. `03` may stand in front to give an age. No sentence is longer than four bytes. The link already knows which end spoke, so no word names its speaker.

**A square** is one byte: the first digit is the column, west to east, and the second the row, north to south. `C6` is square C-6. **The first stranger** is the other seat with the lower number; **the second** is the higher.

### Row 0: the line itself

| Word | Meaning | Calls for |
|---|---|---|
| `00` | Void. Never sent. What a spoiled notch reads as; dropped and counted | – |
| `01` | I am at… | a square |
| `02` | …at the same place as my last sentence | – |
| `03` | What follows is old by… | a count of beats |
| `04` | Strike my last sentence | – |
| `05` | And more: where I said few, read many | – |
| `06` | All told: I have nothing waiting | – |
| `07` | Some of my words waited too long and went unsaid | how many |
| `08`–`0F` | **Held** for relays: "by way of" and its kin | |

### Row 1: I am…

| Word | Meaning | Word | Meaning |
|---|---|---|---|
| `10` | quiet: nothing to tell | `18` | whole again: my cable is mended |
| `11` | under attack | `19` | drowned in static |
| `12` | breached: a wall of mine is down | `1A` | in doubt: a stranger's hand was seen at my machines |
| `13` | hurt: my core is below half | `1B` | scanned, and clean |
| `14` | failing: I expect to fall | `1C` | hunted: strangers are closing on me (a Keybearer) |
| `15` | going dark: my heat is failing | `1D` | shut in: I have no way out |
| `16` | lit again | `1E` | safe again |
| `17` | cut: my cable is cut | `1F` | nearly spent: only the notches kept back for go-codes are left |

### Rows 2, 3 and 4: what stands at a square

Each calls for a square.

**Row 2, machines at a square.** The second digit is kind, then count, then whose.

| | few, first stranger's | few, second's | many, first's | many, second's |
|---|---|---|---|---|
| Scouts, walking or flying | `20` | `21` | `22` | `23` |
| Raiders | `24` | `25` | `26` | `27` |
| Drones | `28` | `29` | `2A` | `2B` |
| A Keybearer (*few* reads alone, *many* escorted) | `2C` | `2D` | `2E` | `2F` |

*Few* is one to three; *many* is four or more.

**Row 3, works at a square. Row 4, the same works, gone from a square.**

| Works | First stranger's | Second's | Gone: first's | Gone: second's |
|---|---|---|---|---|
| A Stake | `30` | `31` | `40` | `41` |
| A gun | `32` | `33` | `42` | `43` |
| A mortar | `34` | `35` | `44` | `45` |
| A Mast | `36` | `37` | `46` | `47` |
| A Spire | `38` | `39` | `48` | `49` |
| A spar: a link's end | `3A` | `3B` | `4A` | `4B` |
| A Static Mast | `3C` | `3D` | `4C` | `4D` |
| Other works: a tap, a House, a post | `3E` | `3F` | `4E` | `4F` |

### Rows 5 and 6: go-codes

| Words | Meaning |
|---|---|
| `50`–`5F` | **Go** 1 to 16 |
| `60`–`6F` | **Not yet** 1 to 16 |

You name the sixteen in your book. Neither is an order: each is a thing your own sealed orders were waiting for, under their own limits.

### Row 7: vouching and warning

| Word | Meaning | Calls for |
|---|---|---|
| `70` | True: my last radio report | its check number |
| `71` | I said nothing by radio on the beat when I queued this | – |
| `72` | Believe nothing by radio in my name until a hand comes | – |
| `73` | Strangers' voices crossed at… | a square |
| `74` | Guns heard at… | a square |
| `75` | A voice with a Keybearer's signature crossed at… | a square |
| `76` | Static's source crossed at… | a square |
| `77` | The air is clear again | – |
| `78`–`7F` | **Held** for S5's warnings: a wrong notch, a commander in doubt | |

A check number is worked from the report and from the count of notches the two ends had spent when the report was made. Both words are bound to the beat on which they were queued, so a late one still names the right beat.

### Rows 8 to B: strangers in my sight, that way

One byte, no square: the place is the speaker's own, and the bearing does the rest. A Keybearer says `01` and a square when it has moved to a new one.

| | N | NE | E | SE | S | SW | W | NW |
|---|---|---|---|---|---|---|---|---|
| Scouts, few | `80` | `81` | `82` | `83` | `84` | `85` | `86` | `87` |
| Scouts, many | `88` | `89` | `8A` | `8B` | `8C` | `8D` | `8E` | `8F` |
| Raiders, few | `90` | `91` | `92` | `93` | `94` | `95` | `96` | `97` |
| Raiders, many | `98` | `99` | `9A` | `9B` | `9C` | `9D` | `9E` | `9F` |
| Drones, few | `A0` | `A1` | `A2` | `A3` | `A4` | `A5` | `A6` | `A7` |
| Drones, many | `A8` | `A9` | `AA` | `AB` | `AC` | `AD` | `AE` | `AF` |
| A Keybearer, alone | `B0` | `B1` | `B2` | `B3` | `B4` | `B5` | `B6` | `B7` |
| A Keybearer, escorted | `B8` | `B9` | `BA` | `BB` | `BC` | `BD` | `BE` | `BF` |

### Row C: the check-in

| Words | Meaning |
|---|---|
| `C0`–`CF` | Check-in: the last four bits of the count of words I have sent since my last one |

M9 builds it plain. S5 adds the blind notch: a free commander sends the count with its agreed small wrongness, and a held one sends it right.

### Rows D, E and F: held

| Words | Held for |
|---|---|
| `D0`–`DF` | S5: the roster and captivity. Naming a commander; taken, free, met and found true |
| `E0`–`EF` | Later: relays, satellite passes and beams |
| `F0`–`FE` | Nothing yet. Not to be filled without the owner's word |
| `FF` | Void, as `00` |

**The count.** 191 words have meanings, 63 are held and 2 are void: 256.

### Worked sentences

| Bytes | Time | Said by | Meaning |
|---|---|---|---|
| `11` | 4 s | B4 | I am under attack. |
| `9A` | 4 s | B4 | Raiders, many, to my east. |
| `11 9A 1F` | 12 s | B4 | Under attack. Raiders, many, east. I am nearly spent. |
| `70 C9` | 8 s | B4 | My radio report on this beat is true: check 201. |
| `71` | 4 s | B4 | I said nothing by radio on this beat. |
| `01 A7`, then `B5` | 12 s | the Keybearer | I am at square A-7. A Keybearer, alone, to my south-west. |
| `3D C6` | 8 s | the Keybearer | A Static Mast, the second stranger's, at square C-6. |
| `03 08 26 4B` | 16 s | a Stake, passing on a scout's news | Eight beats old: raiders, many, the first stranger's, at square 4-B. |
| `53` | 4 s | the Keybearer | Go 4. |
| `C5` | 4 s | any end | Check-in; five words sent since my last. |
| `07 03` | 8 s | any end | Three of my words went unsaid. |

### The say list

What you edit, for each end, in the Lull. It reaches a Stake's end by a visit; the Keybearer's own travels in its sealed orders.

| Order | Family | Say it? | Worth saying for | Form |
|---|---|---|---|---|
| 1 | Go and Not yet | yes | 30 s | – |
| 2 | Check-in | yes, from M9 | one beat | – |
| 3 | I am… | yes | 40 s | – |
| 4 | True, and "not mine" | yes | 20 s | – |
| 5 | Strangers in sight | yes | 20 s | one byte, by bearing |
| 6 | Works, and gone | yes | 2 min | two bytes, by square |
| 7 | Voices and guns heard | no | – | – |

*Kept back for go-codes: 8 notches.* That table is the Ledger's default. You may reorder it, switch rows off, change the times, and choose the long form for sightings.

## Appendix B. What is true physics, and what is not

| Claim in this design | True? |
|---|---|
| Strength falls with the square of distance | True in open space. Between two sets near the ground it falls faster, nearer the fourth power. We use the square everywhere |
| A ridge quarters the strength | A ridge that just touches the line costs about a quarter. A hill well above it costs far more. We take the quarter |
| Strength is power × gain out × gain in ÷ distance² | True: this is the standard radio link sum |
| A dish takes from the sides what it adds ahead | True. Real dishes also have uneven side lobes; ours are flat |
| A Mast can have gain all round | True: a tall aerial flattens its voice toward the horizon, and loses it straight up and down. We ignore the loss overhead |
| A big listener is a big mouth | True: an aerial gains the same sending as receiving |
| One listener gets a direction, not a distance | True, unless it knows how loud the speaker was |
| A stronger signal gives a narrower bearing | True |
| Two bearings that cross at right angles fix best | True |
| Static works at the listener, and spread static is weaker on each channel | True |
| A set that only listens cannot be found | Nearly true. Real receivers leak a little; we ignore it |
| A voice must be read on its channel as it is spoken | Not true of a wide enough receiver. This is the game's |
| A known hopping pattern can be followed, read and drowned | True |
| One qubit and a shared pair carry two bits | True |
| Pairs must be made together, are spent by use, and cannot be copied | True |
| The half in flight is noise by itself | True |
| Pairs alone carry a message | **False**, and we do not claim it: something must cross |
| Qubits cross ash and rock, and keep for a match | **Invented.** The thread is lore |
| One notch a second | Invented, for play |

## Appendix C. Determinism and cost

*Decided; the owner can veto. Every figure is an estimate from reading, to be measured before anything merges. The tick's bar is 25 ms at its worst, with about 13 ms used.*

| Mechanism | What is kept (hashed and saved) | What it costs, and when |
|---|---|---|
| **The sum** | Nothing | A few whole-number multiplies for each listener in reach of a call. Compared multiplied out; the one rounding, down, is on each static term |
| **Gain** | Each aerial's shape and one of eight directions | One lookup and two sign tests for each end of a pair |
| **Ground** | Nothing | One line over the column tops for each listener that could hear a call: M7's routine, at most the map's width in steps |
| **A wedge** | 256 bits for each heard row, in the holder's own room | 256 sign tests, once for each listener that hears |
| **Calls** | Each set's last beat spoken | *Stale: there is no slot, and calls are heard on the ears' round (`m8-plan-voices.md`, section 2).* A set speaks once a beat, in a slot fixed by its id, so even 300 sets make about one call a tick. A call is worked once, when it is made |
| **The floor** | One number for each listener and channel | Worked again only when a static source starts, stops, falls or changes channel |
| **Used beats** | One 64-bit word for each page, and one for each holder that has learnt any of it, passed on as looks are and never given to a seat at once | A bit test for each call |
| **A report** | Its claimed sender and signature, its true sender and kind (hidden, for the recap), its bearing, its check number | Three tests when it arrives |
| **Heard squares as places to look** | Rows in the heard table, with a room and a count of what made way | Read by Survey and Defend on their decision ticks, as probe areas are now |
| **The link** | For each pairing: notches left, the count spent, a short queue | One step a second for each pairing. What is kept is more than this: `m8-plan-link.md`, section 3 |
| **Coverage** (P7's gate) | *Stale: nothing is kept (`m8-plan-voices.md`).* A bit for each Mast and Stake pair | Worked again only for a Mast that is raised or lost, or a pair whose ground changed |
| **The Ledger's rings** | Nothing | The same sum over the ground the seat knows, for the calls the orders could make. It estimates and never runs a Push |

No new random stream is needed (*stale: voices take a fourth, for who speaks first*). No floats: wedges come from sign tests on whole-number cross products. A call's listeners are taken in id order. Together this should add well under a millisecond to a worst tick, but that is a guess until step A of `m8-plan.md` measures it.

## Appendix D. What changed from the first draft, and why

**Kept:** four ways for news; the square of distance; ground; wedges that cross; signatures; bait; static; tallies; the byte and the square; silence as the default; two milestones.

**What the attack found, and what was done.**

| Found in the first draft | What it did | Now |
|---|---|---|
| The law did not give the tricks | Pages, signatures and false reports were bolted on beside it | A second law, already ruled, is named |
| Loudness was a dead choice | The softest voice that reaches was always right; the Ledger could have chosen it | You choose who a word is for |
| A fix had no user | A patch moved no machine, so a mobile unit could shout for nothing | Ears cue eyes |
| Dummy calls and false signatures were free | Always right, so signatures and silence told nothing | Idle calls spend beats; a false signature costs scrip |
| A Static Mast at home hurt its owner most | It drowned the nearest ears, which were its own | Three ways to work it, and it is said plainly whom it suits |
| A tally could be made to vouch for a lie | Drown the true report, read it close by, send another with the same check number | The check number mixes in a count only the two ends know |
| A lie could be told from anywhere | A learnt page was enough | The bearing test: a lie needs a body on the line |
| "Four steps of six" was a threshold | A cliff the owner could only count towards | Each beat is safe once; reuse is what is read |
| You could not learn from it | Nothing showed whether you were heard | The Ledger names the listeners you know of; the recap has an air page |
| A unit's name was a way round the bearing test (found by the main session in this draft) | A Stake's units speak on its page from anywhere | A unit's report is held to where it could have walked |
| "Whisper" | The spec lists it among names to avoid | "Murmur" |
| The beam | A fourth way to contain a voice, for speaking only | Gain, at both ends, as one factor in the sum: round or dish. The owner's suggestion |
| The code | Eight rows sketched, every sighting two bytes | All 256 laid out; one-byte sightings; S5's rows held |

**What it settles in the older briefs.** `air-brief.md` questions 1 to 5 are replaced by sections 3 to 5. `radio-brief.md` question 6 (static) is built in M9. Question 10: the kin tag is heard as a murmur. Question 11: heard gunfire goes by radio as any report. Questions 7, 8, 12 and 13 stay open and block nothing in M8.
