<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M8 step C, "The link": the lanes

*Written from reading the code at `cb76eeb67`, and lane `voice2a` as it stood in flight at `0083e728b`. Nothing
here is built or measured: every size and every cost is an estimate. It was written by an AI, and no independent
review has read it. A choice marked **decided** is the main session's, and the owner can veto it. The design is
`signals.md`, section 5 and appendix A, which the owner ruled (decisions-log item 396). This file settles only how it
is built. Section 14 holds two questions it leaves, and section 15 what in `signals.md` is wrong or stale.*

## 1. The step in short

Step B gave machines voices that strangers hear and nobody can vouch for. Step C gives a seat one voice that is its
own, and very little of it.

What a seat gains: it builds a **spar**, and its commander pairs its key with home and then pairs forward Stakes, each
by hand. From then on a far Stake can tell home "I am under attack" in four seconds, and be believed. It can say that
its last radio report was true. The commander can say "Go 4" from the field. Each pairing holds 64 bytes, and only the
commander's hand fills it again.

### 1.1 The lanes

| Run | Lane | Where | Source lines without tests (estimate) | May run beside |
|---|---|---|---|---|
| 1 | `link0` | `crates/sim`, two new files: the 256 words as typed data | 400 (all sim) | any voices lane from `voice2b` on |
| 2 | `link1` | the contract and every layer: the spar, its licence, its draw | 350 (sim 120) | `voice7` |
| 3 | `link2` | the sim and the contract: pairings, notches, the press, severing, go-codes, *I am* | 1,500 (sim 950) | `voice7`, if it is still open |
| 4 | `link3` | the sim and the contract: sightings, tallies, what home passes on | 1,150 (sim 800) | nothing in the sim |
| 5 | `link4` | the sim: a commander's conditions go by what it was told (question 2) | 350 (all sim) | `link5`, `link6` |
| 5 | `link5` | `crates/gateway`, `gateway.proto`: what a seat is told | 800 | `link4`, `link6` |
| 5 | `link6` | the Ledger's sums and warnings | 300 | `link4`, `link5` |
| 6 | `link7` | `crates/operator`, `doctrine.proto`, `library/`: Easy | 300 | the flying scout's sim lane |
| 7 | `link8` | `crates/client-gdext`, `godot/` | 700 | the flying scout's sim lane |

About 2,600 lines in the sim, inside `m8-plan.md`'s 2,000 to 3,000, and 5,850 in all. At most three lanes run at once
here, under the cap of four.

**After each lane the game plays:** after `link0` as before; after `link1` a seat can build a spar that does nothing
yet; after `link2` a far Stake can cry out and a commander can say "Go 4"; after `link3` ends tell what they see and
vouch for radio; after `link4` a commander's handlers wait for news; after `link7` Easy does it too.

### 1.2 What each link lane needs from the voices lanes

| Lane | Needs | For |
|---|---|---|
| `link0` | nothing but `air.rs`'s `Square`, which is on `main` | It names squares. Its files meet no voices lane's |
| `link1` | `voice2a` (the Mast's licence can be earned); `voice5` and `voice6` merged, since it touches the verifier, the rules and the protos they own; `voice8` merged, since it touches `crates/operator`'s kind tables | The licence goes by a standing Mast |
| `link2` | `voice5`: go-codes as letters A to P, `Condition.go_code_heard`, `AttackLaunch.broadcast_received`, and the codes each Stake and commander heard | A link go-code fills the same state |
| `link3` | `voice2a`: the board, reports, `Medium`, voice rows. `voice2b`: calls and Masts | A tally vouches for a report home took |
| `link5` | `voice4` and `voice6`: the view's radio fields and the air page | The link page stands beside it |
| `link7` | `voice8` | Its plays come after the Mast's |
| `link8` | `voice7` | The same scripts |

**What can start early:** `link0`, as soon as `voice2a` has merged. It adds `crates/sim/src/link.rs`,
`crates/sim/src/link/words.rs` and `crates/sim/tests/link_words.rs`. The one line it shares is `mod link;` in
`crates/sim/src/lib.rs`, and that is sequenced: whichever lane merges second takes it in its merge of `main`
(AGENTS.md section 6). Nothing else can start before `voice6`, because every later lane adds state to the files the
voices lanes hold.

### 1.3 What is on `main`, or on its way, that this stands on

| Thing | Where | Use here |
|---|---|---|
| A licensed structure, built in every layer | `mast0` (#463): `tables.rs`, `power.rs`, `licence.rs`, `rules.rs`, `verifier/blueprints.rs`, and the rest of that commit's list | The pattern for `link1` |
| A press that puts a Stake on the air | `World::commit_key_press`, `crates/sim/src/world/on_the_air.rs`; `Row::PressKey`, `crates/sim/src/interpreter/exec.rs` | The pattern for the pairing press |
| A commander's work at an enemy machine, its clock and what breaks it | `crates/sim/src/tamper.rs`; `run_tamper`, `exec.rs` | Severing is a third act |
| A list of what may be said | `crates/sim/src/say.rs` | The pattern for the link's say list |
| Who is told | `Holder`, `World::tell`, `World::learn` (`world/picture.rs`, `world/news.rs`) | Where a word arrives |
| Patches as places to look | `heard_by`, `survey/sounds.rs`, `defend/looks.rs` | Scouts and guards read the link's sightings the same way |
| `Medium::{Told, Radio}` | `crates/sim/src/picture.rs` | Gains `Link` here. Its comment says M9 adds it; that is stale |

### 1.4 Counters, each held by one lane

Checked in `voice2a`'s tree: snapshot 44; hash tags to 97, with 94 unused; event ids to 100; step failures to 26;
rules revision 28; verifier `0.1.0-s4.26`; save format 17 on `main`. The voices lanes after it take three more
snapshots, seven more tags, two events, one step failure (`NotOnAir`) and a save format. So each entry is **the
next** when its lane starts.

| Lane | Snapshot | Hash tags | Rules | Verifier | Event ids | Step failures | Save format |
|---|---|---|---|---|---|---|---|
| `link0` | | | | | | | |
| `link1` | | | the next | the next | | | |
| `link2` | the next | 5 | the next | the next | 3 | 3 | |
| `link3` | the next | 4 | the next | the next | 1 | | |
| `link4` | the next | 1 | | | | | |
| `link5` | | | | | | | the next |
| `link6` | | | | the next | | | |

Also taken: `Licence` 10 and `StructureKind` 12 (`link1`); `Medium::Link` and news kind 7 (`link2`). No new random
stream. `voice2a` took `W0726`, so `voice6`'s three warnings become `W0727` to `W0729`, and this step's begin at
`W0730`.

## 2. The rules every lane holds to

**A word is confirmed, and never takes the radio's path.** It is not on the board, has no loudness, no patch of who
spoke and no reach, and a stranger hears nothing at all. It arrives with `Medium::Link`. It is unconfirmed only where
one of its two ends stands at a Stake in doubt.

**It is news, never an order.** No word changes a setting. A go-code is a thing that sealed orders were waiting for.

**Home is the Stake that speaks for the seat** (**decided**). That is the core, and when the core falls the seat's
oldest standing Stake (decisions-log item 351 (1)). The **home spar** is the finished spar that stands there. Nobody
chooses home, so no press can name the wrong one.

**One count for both ends.** A notch and its twin go together. So a pairing holds one number of notches left and one
number spent, and both ends know both.

**A word leaves only while both ends can take part** (**decided**). Both must stand and be lit. Otherwise the word
waits and goes stale by its own time, and no notch is spent. This is how a dark end "keeps its notches".

**Nobody is told that the other end is silent.** Not that it is dark, severed or fallen. A seat learns that from a
visit, from the next Lull (a seat knows its own in a Lull, item 351 (4)), or, in M9, from a check-in that does not
come. Telling it at once would be a free word, and the dearest one.

**No sentence is cut short** (**decided**). An end starts a sentence only if the notches left, less those the other
end has already begun to use and less those kept back, cover all of it. A sentence in flight when an end goes dark
goes on when it is lit again. One in flight when the pairing ends is lost.

**An end says only what its own side knows for sure** (**decided**). A look that came by radio, or is unconfirmed for
any reason, is never said. Otherwise the link would turn a rumour into a fact.

**In touch, an end is silent,** as a set is. A cabled Stake, and a commander standing at a Stake that speaks for the
seat, tell home by wire or by mouth, and spend nothing.

## 3. The state, and where it lives

New module `crates/sim/src/link.rs`, with `link/{words.rs,pairing.rs,list.rs,told.rs}`, and its passes in
`crates/sim/src/world/link.rs`. Every block writes nothing while no pairing was ever made, so no older chain moves.

| State | What a row holds | Room | When full | Lane |
|---|---|---|---|---|
| **Pairings** | its seat; its far end, a forward spar or the seat's commander; the home spar; its number, counted for each seat; notches left; notches spent; the tick it was made. Then for each of its two ends: the sentence in flight (at most four bytes), notches of it gone, the tick it began, the last sentence sent and when, how many words went unsaid, whether *quiet* and *nearly spent* were said | one a beacon row and one a seat: 45 at the limits | cannot be | `link2` |
| **Queues** | for each end: a sentence, its family, the tick it was queued | 8 an end, 90 ends | the last family in the player's order makes way, the oldest of it first; counted in `07` | `link2` |
| **Said lately** | for each end: what was told of (class, whose, square or bearing), how many, when | 16 an end | the oldest makes way, and may be said again | `link3` |
| **The link's say list** | for each Stake, and for each commander from its sealed orders | 7 entries each | cannot be | `link2` |
| **Codes** | `voice5`'s 16 bits for each beacon row and each seat, and 16 more: whether the last word on each letter was *Not yet* | as `voice5`'s | cannot be | `link2` |
| **A severed mark** | one bit a structure row: this spar's pairing was ended by a hand | one a row | cannot be | `link2` |
| **Link sightings** | its holder; what (class, few or many); whose, where it was said; the patch; the tick its sentence began; beats old; which end; confirmed or not; the squares looked at since | 16 a unit, 32 a group, 64 a seat (rules rows) | the oldest makes way, counted | `link3` |
| **Reports to vouch for** | for each Stake, the last two reports it made by radio: beat, check number, the items as taken and by whom; or a tally that came before its report | 2 a beacon row | the older goes | `link3` |
| **Own Stakes as last told** | for each commander and own Stake: standing, hit points in percent, dark, last attacked, and when told | 42 rows a commander | cannot be | `link4` |

**What a restore refuses.** Each has a test in `crates/sim/tests/link.rs` (`link3`'s in `link_told.rs`).

| Refusal | Test |
|---|---|
| two pairings of one far end; rows out of order; more than the room | `a_save_with_a_spar_paired_twice_is_refused` |
| a far end that is no finished spar of the seat's, nor its commander | `a_save_with_a_pairing_to_no_spar_is_refused` |
| a home spar that does not stand at the Stake that speaks for the seat | `a_save_with_a_home_that_is_not_home_is_refused` |
| more notches left than a pairing holds; a sentence in flight that the notches left do not cover | `a_save_with_notches_from_nowhere_is_refused` |
| a byte that is no word, a word that is held or void, or an operand missing | `a_save_with_a_word_outside_the_list_is_refused` |
| a sentence its end may not send; a queue over its room; a tick in the future | `a_save_with_a_word_its_end_cannot_say_is_refused` |
| a severed mark on anything but a spar, or on a paired one | `a_save_with_a_severed_end_still_paired_is_refused` |
| a family twice in a list; a time out of range | `a_save_with_a_family_twice_is_refused` |
| a *Not yet* bit on a letter that also stands as said | `a_save_with_go_and_not_yet_together_is_refused` |
| a sighting with an empty patch, a looked-at square outside it, or a class no word tells | `a_save_with_a_sighting_of_nowhere_is_refused` |
| three reports for a Stake; a report a Stake that never had an end made | `a_save_with_a_third_report_is_refused` |

Every vector is a `Reserved<T>` that `crates/sim/tests/allocations.rs` knows, and `link_allocates_nothing` stands
there. `a_match_that_never_pairs_hashes_as_before` compares the chain.

## 4. The word list as typed data

`link0` writes it once, in `crates/sim/src/link/words.rs`, and everything else reads it there: the sim, the Ledger,
the gateway's sentences. The client and the operator get words in English and never decode a byte.

- `Word` is an enum with a payload for each group: `Word::Machines { class, many, whose }`, `Word::Strangers { class,
  many, bearing }`, `Word::Go(Letter)`. `Word::of(byte)` answers `Heard(Word)`, `Held(Row)` or `Void`. There is no
  catch-all arm, so a byte nobody placed does not compile.
- `Sentence` is one to four bytes: an optional age (`03` and a count), a word, and the operand the word calls for.
  Its one constructor refuses a missing or a needless operand, and a fifth byte.
- `Family` is the seven rows of the say list. `Word::family` and `Word::speakers` are total.
- `check(report, beat, pairing number, notches spent) -> u8` is the tally's number: the low byte of an xxh3 over those
  four in the canonical encoding. It is the state hash's own function, with a tag of its own, and no second one.
- The golden `tests/golden/link/words.txt` lists all 256 with their meaning, family, speakers, operand and when they
  are accepted, so that a change to the list is read by a person.

**The count** in `signals.md` holds: 191 meanings, 63 held, 2 void. `the_list_is_191_63_and_2` checks it.

### 4.1 Who says each word, when, and what its reader does

*Forward* is a Stake's end, *home* is the home spar's, *key* is the commander's. The triggers are **decided**, since
`signals.md` gives only the meanings. Times and shares are rules rows.

| Word | Who | When it is queued | What its reader does |
|---|---|---|---|
| `00`, `FF` | nobody | never | dropped, and counted as spoiled. M8 has no way to send one |
| `01` I am at | key | before a word that needs its place, if it has changed square since it last said | keeps its square, for bearings |
| `02` same place | any | what the last sentence told of is still there after `link.again_ms`, and nothing else was sent since | the last sighting is as fresh as now |
| `03` old by | any | in front of a sentence whose news is a beat old or more when it leaves | dates the news |
| `04` strike | any | the last sentence was a sighting, and all of it is now seen gone | takes that sighting away |
| `05` and more | any | the last sentence said few, and there are now four or more | few becomes many |
| `06` all told | any | the queue runs empty after three sentences or more in a row | shown, and nothing else |
| `07` unsaid | any | words were dropped, and nothing else waits | shown, with its number; 255 reads "255 or more" |
| `10` quiet | forward, key | once a Push, after `link.quiet_ms` in which it had nothing to say | shown: this end works |
| `11` under attack | all | it was hit, and was not within `combat.under_attack_window_ms` before | news, and the Stake's last report |
| `12` breached | forward, home | a finished wall of its own Build list lost a column to an enemy | news |
| `13` hurt, `14` failing | all | hit points fall below `link.hurt_percent`, 50, and `link.failing_percent`, 20 | news, and the last report |
| `15` going dark | forward | the brownout is near, and would shed it first (below) | news, and the last report |
| `16` lit again | forward | it is lit again after the dark | the same |
| `17` cut, `18` whole | forward | its group learnt that a cable of its own was cut; it is whole again and yet the group is not in touch | `NewsKind::CableCut`'s news; the same |
| `1A` in doubt, `1B` scanned | forward, home | a mark is made against it; a scan ends the doubt | news |
| `1C` hunted | key | as `voice2a`'s *commander hunted*, by its own eyes | news |
| `1D` shut in | key | its step failed, or waits, because it knows of no way | news |
| `1E` safe again | all | `link.safe_ms` after the last of `11`, `1C` and `1D` ended | ends that news |
| `1F` nearly spent | all | once, when the next sentence would touch the notches kept back | shown. The reader sees the count itself |
| `20`–`2F` machines | all | a new look its own side is sure of, in the long form, or passed on | a link sighting (section 4.3) |
| `30`–`3F` works, less `3C`, `3D` | all | the first look at one | a link sighting |
| `40`–`4F` gone, less `4C`, `4D` | all | its own side struck one off, seen gone | section 4.3 |
| `50`–`5F` Go, `60`–`6F` Not yet | key; home passes on | a broadcast step by link | section 4.2 |
| `70` true | forward | its Stake made a radio report (section 4.4) | vouches for it |
| `73`, `74`, `75` voices, guns, a commander's voice | all | a tight patch is newly heard; the square is its middle one | a link sighting of a sound |
| `80`–`BF` strangers, that way | forward, home, key | as `20`, in the short form | a link sighting: a wedge |

**`15` must leave before the lights go** (**decided**). A brownout sheds a Stake in one tick, a word takes four
seconds, and a dark end is quiet. So `15` is a warning: it is queued when the seat's spare power is under
`link.dim_kw`, 2, and this Stake is the next the brownout order would shed. A Stake shed with no such warning says
nothing as it goes dark. Lit again, an end says `16` if it was dark, whether or not it had said `15`, and a `15` still
waiting is dropped. `a_stake_shed_at_once_says_only_lit_again` holds it.

**Refused until M9:** `19`, `3C`, `3D`, `4C`, `4D`, `76` and row C, as `m8-plan.md` lists them, **and `71`, `72` and
`77` besides** (**decided**). `71` and `72` answer a false report and a learnt page, and `77` ends static. In M8
nothing can cause any of the three. Every held byte is refused by the same typed answer.

**Form** (**decided**). The short form, one byte by bearing, is the default. A commander that has moved to a new
square must put `01` and a square in front, three bytes in all, where the long form takes two and says whose. So the
form the player picks is *shortest* or *always by square*, and under *shortest* the engine sends the square whenever
it is no longer. A Stake never moves, so its short form is one byte.

### 4.2 Go-codes on the link

- The broadcast step gains *by link* (section 6). The commander's end queues `5x` or `6x`. Where it stands by a Stake
  that speaks for the seat, the word goes straight into home's queues and the key spends nothing.
- Home's group has it at once, by wire. Home passes it on to the ends its list names.
- **A letter stands or does not.** *Go 4* sets letter D. *Not yet 4* takes it back (**decided**): `go_code_heard` and
  `AttackLaunch.broadcast_received` read false again, until a later Go. A raid that has launched goes on. *Not yet* is
  a fact sealed orders read, and no order. Radio has no *Not yet*.
- A radio code goes by the beat it was said for. A link code needs no beat, since it cannot be false.
- **A code by link counts from an end in doubt too** (**decided**). Radio's count, and they are only rumour.

### 4.3 A sighting: sure, but rough

A word names no machine, only a class in a square, so it cannot be a `Look`: that names an asset. It goes to a table
of its own (**decided**).

- **Where:** a long form is one square. A short form is a wedge, an eighth of a turn, from where the speaker stands,
  cut off at its own sight. The sim works the patch out once, with `Rose` (`crates/sim/src/air.rs`), from the
  speaker's place: a Stake's, or the commander's last `01`. No `01` yet, no patch: the end always sends one first.
- **Who reads it:** Survey and Defend, as a tight patch to go and look at, by the functions that read heard rows
  (`survey/sounds.rs`, `defend/looks.rs`). A guard goes only where its Stake is told to look, as in `ears4`. The
  condition `told_near` (section 6). The player.
- **Who does not:** no gun, mortar or mark; no Attack target, since it names nothing to attack; and not
  `enemy_units_near`, which counts machines and would count one twice.
- **Gone:** `4x` ends every link sighting of that class and seat in the square. Where the holder also remembers
  exactly one such building there, seen no later than the word, that look is struck off (**decided**). With two, it
  cannot tell which, and both stay.
- **Few and many:** one to three, and four or more. Several machines of one class in one square, or one bearing, are
  one sentence. The same thing is not said again within `link.again_ms`, 45 s, but by `02`, `04` or `05`.
- **A group cut off speaks through one end,** the lowest id that is lit and has notches, as by radio. Each Stake still
  says its own *I am*.

### 4.4 The tally

- When a Stake with an end makes a radio report, the sim works out its check number and keeps the report. `70` and the
  number are queued: two bytes, eight seconds.
- Home holds the last two reports it took in each Stake's name. It works each one's number out again **from what it
  heard**, the beat and the count of notches then spent. The beat is in the sum, so a late tally still finds the right
  one, and needs no `03`.
- **One match:** each thing the report told of becomes confirmed, if the seat's look is still the one that report
  brought. A look refreshed since is left alone. The medium stays *radio*. Five exact contacts for two bytes.
- **Two matches,** or a match in a name another report used on that beat: neither is confirmed.
- **None yet:** the tally waits a beat, since a call can be heard up to 5.7 seconds late. Then the seat is told that
  "B4 vouches for a report that home did not hear", which is worth knowing.
- From an end in doubt a tally confirms nothing.
- **What the report told, the end does not tell again** (**decided**), so a Stake with both radio and a spar spends
  two bytes and not ten.
- Only a Stake's own reports can be vouched for. A scout's call in the field cannot: its Stake never saw what it sent.
- No gun fires on a contact for being vouched for. Direct fire needs its own eyes, and mortars read marks.

### 4.5 What home passes on

Home tells an end only what its list names, and each passing spends that pairing's notches.

- **Home's own words,** its *I am* and what it sees, go to whom the list says, like any end's.
- **Another end's words** go on where the entry says *and pass on*. Only words that make sense in home's mouth can:
  *Go* and *Not yet*, and everything with a square (`20`–`4F`, `73`–`75`).
- **The rest cannot, and this is a hole in the code.** The link says which end spoke, and for a word passed on that is
  home. So `11` from B4, passed on, would say that *home* is under attack. The same goes for every *I am* and every
  bearing. Question 1 asks to fill one held word for it.
- A word is not sent back to the end it came from, nor to one in touch.

## 5. A pairing's life

### 5.1 How it is made and refilled

- **The licence, `LINK_SPAR`,** is earned at a settlement while a finished Radio Mast of the seat stands, lit or not
  (`World::has_a_mast`). As every licence, it stays when the Mast falls.
- **The spar** is a structure queued on site. Its blueprint is `link_spar`, and "Link spar" on screen (**decided**):
  the spec's lore name for the Radio Mast is "Signal spar", and the two must not be confused. It draws 3 kW where it
  stands at home and 2 elsewhere, and can be queued at any Stake.
- **The press,** `PressRow.Kind.PAIR`, by the seat's own commander, `interface_times.press_pair_ms`, 8 s. What it does
  is settled by where it is pressed:
  - **At home:** it pairs the commander's key with the home spar, with 256 notches, or refills it.
  - **At any other Stake:** it pairs that Stake's spar with home, or refills it. The key must be paired with home
    first, since the blanks are cut there and carried. The walk from home is the price.
- **It asks for** a finished, lit spar at the Stake, a pressed commission, and, away from home, a paired key. It fails
  `NoSpar` (none, unfinished or dark), `NotCommissioned` or `KeyNotPaired`.
- A refill sets the notches left to 256. Nothing is lost by refilling early but the walk. The count spent goes on, so
  no check number repeats.
- One pairing a Stake. With two spars there, the press takes the lowest id, and the other is spare: it does not take
  over when the first falls.

### 5.2 How it ends

| What happens | What ends | Who knows, and when |
|---|---|---|
| A forward spar, or its Stake, falls or is recycled | that pairing | the seat, as with any loss it is not told of: by a report, a visit or the Lull |
| A forward Stake is struck from the roll | that pairing, as with the key | the seat's own hand did it |
| **The home spar falls,** is recycled, or home is struck from the roll | every pairing of the seat, the key's among them | home at once; forward ends and the commander are not told |
| **The core falls** | its spar falls with it, so every pairing | the same. The oldest standing Stake is home now. A spar there can be paired as home's, with the key first and then each end again |
| A commander severs a forward end | that pairing and its notches. The spar stands | section 5.3 |
| A commander severs the home spar | every pairing | section 5.3 |
| The seat's last commander falls | the seat is defeated (`holdfast.md`, section 9) | |
| A brownout | nothing. The end is quiet and keeps its notches | its seat, as with any dark Stake |
| A Push ends | nothing. Words waiting are dropped, and the recap counts them. Notches carry over | |

**A commander alone in the field** whose home spar has fallen keeps a key that says nothing. Its words wait and go
stale. Its broadcast by link waits under its own time limit. It is not told why: a press at a forward Stake fails
`KeyNotPaired`, which is fair news to a hand on site, as `NoMast` is.

**When the speaker changes but the core stands:** it does not. Home moves only when the home Stake falls.

### 5.3 Severing

- `TamperRow.Act.SEVER` (3), on a spar named by its column, as `STRIP_MACHINE` names a gun. It takes
  `tamper.sever_ms`, 12 s, and is broken by the same four things (`BrokenBy`).
- The toucher is told that the act is finished, in one line that is the same whether the spar was paired or not.
- A hand seen at a spar is a mark against the Stake, as at any machine, and puts it in doubt.
- **Unseen, nothing says so.** The House's log reads rotes, and a spar runs none. The seat's own commander finds it by
  a scan: the line says "its link was severed". The scan does not mend it. Only a new press does.
- Two places in the code assume that every machine named by tampering runs a rote: `Stripped::of_value` and
  `Mark::of_value` (`crates/sim/src/tamper.rs`) answer `None` for any other kind. `link2` widens both to a spar.
  `ScanFound` takes bit 50.

### 5.4 An end in doubt

- It goes on speaking, and every word it sends, and every word home sends it, arrives unconfirmed. So does everything
  while home is in doubt.
- A word's standing is set when its sentence begins and never changes, as a look's does (`sensing.md`, section 3.3).
- It says `1A` first, if its list has *I am*. Without it the seat still sees that the words are unconfirmed.
- A scan ends the doubt for later words alone.
- The commander's own end cannot be in doubt in M8. S5's blind notch is for that.

## 6. What the player writes, and the Ledger's checks

**At a Stake**, `InterfaceRow.set_link_say` (15):

| Field | Meaning |
|---|---|
| `entries` | at most seven, in order: a family; how long it is worth saying; for sightings, *shortest* or *by square*; and, used at home only, *to* (the commander, the Stakes, both) and *pass on* |
| `kept_back` | notches held for go-codes, 0 to 256 |

A Stake never told otherwise goes by the Ledger's default: `signals.md`'s table, without check-ins until M9. Home's
default sends *Go and Not yet* to both and passes them on, and its *I am* and works to the commander. An empty list is
silence. The row outlives a change of writ, as `set_say` does.

**In the sealed orders**, `Options.link` (3): the commander's own list, in the same form, and the sixteen names
(`code_names`, a letter and a text). The names are for people: the editor, the recap and the briefing show "Go 4
(*east wall*)". They are a player's text, so they are `Quoted` wherever shown, capped at 24 characters, and told to no
other seat. They travel in the book, so a draft made from last round's orders keeps them.

**A broadcast by link:** `BroadcastStep.way` (6), `RADIO` or `LINK`, and the payload `not_yet` (7), on the link alone.
The step is done when its last notch is spent. It fails `KeyNotPaired`, or `NotchesSpent` where what is left does not
cover the word. Kept-back notches are for this, so they are free to it.

**Conditions:** `told_near` (114): the commander was told by link of strangers surely within a radius, of a class, few
or many, and within a time. As `heard_near`, it is true only where every square of the patch has its middle inside.
And `go_code_heard` reads the letter as it stands.

**The editor** lays the list out as the seven rows of `signals.md`'s table, to drag, switch off and time, and beside
it what the pairing holds: "204 notches: 51 words, 3 minutes 24 of talk." Each figure is the gateway's.

**The Ledger's checks:**

| Code | Says | Lane |
|---|---|---|
| `E0035` | a family or word that is held: check-ins wait for M9 | `link2` |
| `E0535` | a family named twice, or none named | `link2` |
| `E0536` | more notches kept back than a pairing holds; a time out of range; a tally worth saying for over two beats, past which home holds no report to match | `link2` |
| `E0537` | *Not yet* by radio, or a code name given twice or too long | `link2` |
| `E0604` | a broadcast by link where the key is not paired and no earlier row pairs it, as `E0602` for the air | `link2` |
| `W0730` | this press finds nothing to pair: no finished spar here that you know of | `link2` |
| `W0731` | a press away from home before the key is paired at home: it fails | `link2` |
| `W0732` | this family is worth saying for less time than its sentence takes, so it is never said | `link2` |
| `W0733` | a list for an end this Stake does not have | `link2` |
| `W0734` | these orders wait on a code that no broadcast here sends, or that cannot reach them | `link6` |
| `W0735` | this pairing has too few notches left for anything but go-codes, and no row refills it | `link6` |
| `W0736` | this row recycles or strikes home, and every pairing with it | `link6` |

The Ledger refuses what can never work and warns of the rest. It never guesses how many words a Push will need, which
would be running the Push.

## 7. What a seat is told, and what it must not learn

| Where | What |
|---|---|
| **The Push** | Each word home takes, as it is taken: "B4, by link at 2:14: under attack." Each word the commander takes in the field, marked as the commander's. Link sightings on the map, as rough as they are. Each of its own pairings: notches left and spent |
| **The commander's own sight** | Drawn live on the player's screen, as ruled (item 360 (4)), and known to no machine until a word brings it. So the player watches the commander see something home will not be told for eight seconds, or ever |
| **The recap** | A link page, one row an end: words said, bytes and notches spent, words that went unsaid and of which family, reports vouched for, and "quiet while its light was out, 0:40" |
| **The Lull** | All of its own: each pairing, which ended and when, which is severed only if a scan found it |

| Thing | Must not be told | How it is held |
|---|---|---|
| That a stranger has a link, is paired, or is speaking | To anybody, ever. A spar that is seen is a spar | No field; a stranger's spar carries its kind and nothing else |
| That an end does not answer | To the other end, in a Push | The view's notch count simply does not fall. No line, no state, no count of waiting words |
| That a spar was severed unseen | To its own seat, before a scan or the Lull | In the Lull the pairing is gone. "Severed" is said only if a scan found it or the hand was seen; otherwise "ended" |
| That a severed spar had been paired | To the toucher | One line for both, compared as bytes |
| How many notches a forward pairing has | Nothing is hidden: both ends know it | Section 2's one count |
| A tally's number, or the count in it | To another seat | Neither leaves the sim |
| Code names | To another seat | They are in the sealed book |
| What a machine out of touch knows | To the seat | Words arrive at home's holder, and by nothing else |

`who_has_a_link_changes_nothing` compares an enemy's view, feed, recap and briefing as bytes, with and without a
talking link. It is in `link2` for the sim's events and in `link5` for the gateway.

**One thing a seat may work out:** when it wants to send to B4 and the count does not fall, B4 is dark, severed or
gone. It is not told which. It had to try to say something to learn it.

## 8. What it may cost

Limits: 45 pairings, so 90 ends, of which at most 45 step on one tick if every press fell on the same twentieth of a
second. A pairing steps on the ticks a whole second from the one it was made on (**decided**), so no row number decides
when a word goes.

| Work | Worst count on a tick | Estimate |
|---|---|---|
| One notch at each end | 90 | under 0.01 ms |
| Finding what an end has to say, only as it is free and its holder has something new since it last looked | 90 ends, each through its holder's newest looks, 512 at most | 0.05 to 0.15 ms |
| Arrivals: a patch, a row in a full room, a tally over two reports of five things | 90 | 0.05 ms |
| Survey and Defend, reading up to 64 more rows | on decision ticks, by the meter they have | 0.05 ms |
| Hash | 45 pairings, 90 queues of 8, 90 rings of 16, 64 rows a seat: some 30 KB | 0.02 ms |

**The bar: 0.3 ms of the dearest tick, its hash included, and 0.03 ms of the mean.** Step B may take 2 and 0.5, and
M7's certified worst was 13.3 ms at p99 against 25. So room is left for the flying scout and M9.

**The bench** is `crates/bench/src/link.rs`, with `crates/bench/tests/link.rs`. It drives all 45 pairings on one tick,
each end with a full queue and a full picture, every sentence ending on that tick. It also prints the mean over the
gate's load with every forward Stake paired. The dearest of its ticks is added to `whole_ticks`
(`crates/bench/src/air.rs`). `link2` brings the load with what it builds, and `link3` fills it.

**If it is passed,** in this order: an end looks for news only once a second; then pairings made on one tick are
dealt over the second.

## 9. The lanes

Every lane has two reviews. What `m8-plan-voices.md` section 3 says that every sim lane, every contract lane and every
lane with a new row owns holds here word for word, with `crates/bench/src/link.rs` besides. Each sim lane prints the
gate's p99 and mean before and after, as development figures.

### `link0` — `crates/sim`: the 256 words

- **Branch:** `feat/sim-link0`. Run 1.
- **Lenses:** each byte against appendix A; that no state can hold a bad sentence.
- **Owns:** `crates/sim/src/link.rs`, `crates/sim/src/link/words.rs`, `crates/sim/tests/link_words.rs`,
  `tests/golden/link/`, and the one line in `lib.rs`.
- **Builds:** section 4: `Word`, `Sentence`, `Family`, `Speakers`, `Letter`, the check number, each pure.
- **Does not build:** state, a pass, a proto field. Nothing calls it, and the pull request says so.
- **Acceptance:** `the_list_is_191_63_and_2`; `every_byte_reads_back_as_itself`;
  `a_word_that_calls_for_a_square_is_refused_without_one`; `no_sentence_is_longer_than_four_bytes`;
  `m9s_words_are_refused_by_name`; `held_and_void_are_not_words`; `the_worked_sentences_read_as_written`, which
  takes `signals.md`'s eleven; `every_word_has_a_family_or_is_the_lines_own`;
  `the_check_number_moves_with_the_beat_and_the_count`.
- **The determinism chain:** does not move. **Goldens:** the new one. **Bumps:** none. **Contract PR:** yes, for the
  golden's format. **Package:** no. **PLACEHOLDERs, asks:** none.
- **Risk:** a wrong byte that two people read past. The golden is laid out as appendix A is, to be held beside it.

### `link1` — the contract and every layer: the spar

- **Branch:** `feat/proto-link1`. Run 2.
- **Lenses:** every place that matches a structure kind; the two draws.
- **Owns:** the contract list with `gateway.proto` left out; `rules/`; and the files `mast0` changed (#463), in
  `crates/{sim,verifier,plan-core,operator,gateway,gamectl}`. From `voice7`, by name: `crates/client-gdext/src/
  vocabulary.rs`.
- **Builds:** `StructureKind::LinkSpar` (12), `Licence::LINK_SPAR` (10) and its trigger in `settle`
  (`crates/sim/src/licence.rs`); the rows `structures.link_spar`, `link_spar_build_ms` and `link_spar_home_draw_kw`;
  the home draw in `structure_draw_at` (`crates/sim/src/power.rs`), which already goes by the row; "the Stake that
  speaks for the seat" as one function that the power phase can call.
- **Does not build:** a pairing. A spar stands, draws and falls.
- **Acceptance:** `a_standing_mast_earns_the_link_at_a_settlement`; `the_licence_outlives_the_mast`;
  `a_spar_without_the_licence_is_refused`; `a_spar_at_home_draws_three_and_elsewhere_two`;
  `home_moves_and_its_draw_with_it`; `easy_plans_with_a_link_spar_in_view`; `buf breaking`.
- **The determinism chain:** moves where a seat with a Mast reaches a settlement. **Goldens:** the rules hash's, the
  vocabulary's, every verifier report. **Bumps:** rules, verifier. **Contract PR:** yes. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's close: its price, 120 `$`, hit points, 500, and build time, 60 s, from the
  Mast's rows; 3 and 2 kW. **Asks:** none.
- **Risk:** the brownout weighs a Stake by its draw, and home's may change in the tick the core falls. The sum's bound
  (`PowerRules::bound_sums`) takes the dearer draw for every spar.

### `link2` — the sim and the contract: pairings, and the first words

- **Branch:** `feat/sim-link2`. Run 3.
- **Lenses:** who learns what, and when; determinism, rooms and refusals.
- **Owns:** the sim, contract (no `gateway.proto`) and new-row lists; `rules/`; the gateway's words for a failed step,
  an event and a tampering act. While `voice7` is open, `crates/client-gdext/src/vocabulary.rs` and the vocabulary's
  pins in that crate's tests are granted from it by name.
- **Builds:**
  - The pairing table, its queues and the step, last in the programs phase, after the sets have spoken. A pairing ends
    in the phase that settles the fall.
  - `PAIR`, its three failures, refilling; the strike, the recycle and the fall; `SEVER`, the severed mark, the scan's
    bit.
  - `set_link_say`, `Options.link`, the default lists, the time each thing is worth saying, kept-back notches, `07`,
    `06`, `1F`, `03`, `01`.
  - *I am*, all of it; *Go* and *Not yet*, by the broadcast step and passed on by home.
  - `Medium::Link`, with the look, news and heard blocks' medium bits widened from one bit to two in the same
    snapshot. `NewsKind::Said` (7), whose detail is the word: `11` and `17` are told as the kinds that exist.
  - Events: a pairing made or refilled; a word taken, with its bytes in bits 0 to 31, their number in 32 to 34, and
    whether it is unconfirmed in 35; a pairing ended, told only when the seat may know.
  - The codes of section 6 that it lists.
- **Does not build:** sightings, `70`, rows 2 to 4, `73` to `75`: refused by the list as *not yet said*, and the
  editor is not offered them.
- **Hashed and saved:** section 3.
- **Acceptance** (`crates/sim/tests/link.rs`, new):
  - *Made:* `pairing_at_home_pairs_the_key`; `a_forward_press_needs_a_paired_key`; `a_press_refills_and_the_count_goes_on`;
    `a_dark_spar_cannot_be_paired`; `a_second_spar_does_not_take_over`.
  - *Spent:* `a_byte_takes_four_seconds`; `a_pairing_holds_sixty_four_bytes`;
    `both_ends_talk_at_once_and_share_the_notches`; `a_sentence_never_starts_that_cannot_finish`;
    `kept_back_notches_go_to_go_codes_alone`; `a_dark_end_keeps_its_notches`;
    `a_word_begun_before_the_dark_ends_after_it`.
  - *Ended:* `the_home_spar_takes_every_pairing_with_it`; `the_core_falls_and_the_next_stake_can_be_home`;
    `a_strike_ends_the_pairing`; `an_end_is_not_told_that_home_is_gone`; `a_commander_alone_waits_and_goes_stale`.
  - *Severed:* `a_hand_severs_an_end_and_its_stock`; `severing_an_unpaired_spar_reads_the_same`;
    `a_scan_finds_a_severed_end_and_does_not_mend_it`; `a_hand_seen_at_a_spar_is_a_mark`.
  - *Said:* `b4_cries_out_and_home_knows_in_four_seconds`; `a_cabled_end_says_nothing`;
    `what_waits_too_long_is_dropped_and_said`; `quiet_is_said_once_a_push`;
    `a_stake_shed_at_once_says_only_lit_again`; `an_end_in_doubt_is_unconfirmed`;
    `a_word_keeps_the_standing_it_began_with`.
  - *Go:* `a_raid_launches_on_a_go_by_link`; `not_yet_takes_a_go_back`; `a_launched_raid_is_not_called_back`;
    `at_home_the_key_spends_nothing`; `home_passes_a_go_to_the_ends_it_names`.
  - `who_has_a_link_changes_nothing`; `a_resumed_match_sends_the_same_notch_on_the_same_tick`; every refusal of
    section 3; `a_match_that_never_pairs_hashes_as_before`; the bar.
- **The determinism chain:** none moves. **Goldens:** the snapshot's, the rules hash's, the vocabulary's, the
  catalogue, the interpreter's broadcast transcript. **Bumps:** snapshot, 5 tags (pairings, queues, lists, *Not yet* bits, severed
  marks), rules, verifier, 3 events, 3 step failures. **Contract PR:** yes. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's close: the press, 8 s; the list row, 2.5 s; severing, 12 s; 8 kept back; each
  family's time; 50 and 20 percent; 2 kW; *quiet* and *safe*, 60 s and 20 s. The notch a second and the 256 are rows too,
  and are **ruled**: their comments say so and they carry no PLACEHOLDER.
- **Asks:** question 1, and does not wait for it. **Risk:** section 10.

### `link3` — the sim and the contract: sure but rough

- **Branch:** `feat/sim-link3`. Run 4.
- **Lenses:** can a rumour leave as a fact, or a fact aim a gun; cost with every room full.
- **Owns:** as `link2`.
- **Builds:** sections 4.3, 4.4 and 4.5: what an end has to say of strangers, works and sounds; the forms; the ring of
  what was said lately, with `02`, `04` and `05`; the link's sightings, their moves with a merge, a cut, a join and a
  commander coming home, as the heard rows move (`World::gather_ears`, `World::hand_ears`); Survey and Defend reading
  them; `told_near`; the tally; passing on.
- **Does not build:** any target, mark or fire on a word.
- **Acceptance** (`crates/sim/tests/link_told.rs`, new): `raiders_to_my_east_is_one_byte`;
  `a_commander_that_moved_sends_the_square`; `few_becomes_many_for_one_byte`; `gone_strikes_the_one_it_can_only_mean`;
  `gone_with_two_there_strikes_neither`; `a_radio_look_is_never_said_by_link`;
  `a_cut_off_group_speaks_through_one_end`; `a_scout_goes_to_a_square_told_by_link`;
  `a_guard_goes_only_where_it_is_told_to_look`; `no_gun_fires_on_a_word`; `a_word_is_no_target`;
  `two_bytes_make_five_contacts_true`; `a_look_refreshed_since_is_left_alone`; `two_reports_that_match_confirm_neither`;
  `a_tally_before_its_report_waits_a_beat`; `a_tally_for_an_unheard_report_is_told`;
  `a_tally_from_an_end_in_doubt_confirms_nothing`; `a_vouched_report_is_not_told_twice`;
  `the_check_number_moves_when_a_notch_is_spent`; `home_passes_a_square_and_never_an_i_am`;
  `a_word_is_not_sent_back_where_it_came_from`; `told_near_needs_every_square_inside`;
  `link_sightings_outlive_every_merge_cut_and_join`; each refusal; the bar.
- **The determinism chain:** none moves. **Goldens:** the snapshot's, the rules hash's, the vocabulary's, the
  catalogue. **Bumps:** snapshot, 4 tags (three holders' sightings, and one for the ring and the reports), rules,
  verifier, 1 event (a report vouched for). **Contract PR:** yes. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's close: 45 s before saying again; the rooms, 16, 32 and 64; how long a sighting is
  kept, 180 s. **Asks:** question 1's word, if it is answered yes by then: one arm here and one in `link0`'s list.
- **Risk:** a busy front spends a pairing in four minutes. That is the design. The recap's link page is how the player
  learns to cut the list down.

### `link4` — the sim: a commander's handlers wait for news

Built only on a yes to question 2.

- **Branch:** `feat/sim-link4`. Run 5.
- **Lenses:** true to item 351 (2); what an old book does now.
- **Owns:** the sim lane's list; the scenario chains and operator pins that move.
- **Builds:** the table of own Stakes as last told, for each commander. It is written whole while the commander stands
  at a Stake, for all that Stake's group knows; for a Stake it can see, by its own eyes; by `NewsKind`s it learns; and
  by link, for `11`, `13`, `14`, `15`, `16` and `1E`. In a Lull it is the truth, as item 351 (4) has it. The conditions
  on own Stakes (`beacon_hp_pct`, `beacon_under_attack`, `beacon_powered`, `beacon_units_by_role`,
  `beacon_has_structure`) and the selectors `safest`, `weakest` and `most_threatened` read it in a Push
  (`crates/sim/src/interpreter/cond.rs`).
- **Acceptance** (`crates/sim/tests/told_state.rs`, new): `a_far_stake_under_attack_is_not_known_until_told`;
  `a_word_by_link_fires_the_handler`; `a_stake_in_sight_is_known`; `at_home_it_knows_what_home_knows`;
  `a_lull_tells_it_everything`; `a_fallen_stake_it_was_not_told_of_still_stands_for_it`; each refusal.
- **The determinism chain:** moves wherever a book asks after a far Stake. The pull request names each. **Bumps:**
  snapshot, 1 tag. **Contract PR:** yes. **Package:** no. **PLACEHOLDERs:** none.
- **Risk:** every shipped template with such a handler plays slower to react. Nightly results are recorded, not tuned.

### `link5` — `crates/gateway` and `gateway.proto`: what a seat is told

- **Branch:** `feat/gateway-link5`. Run 5, beside `link4` and `link6`. Of the three it lands last but one, and
  `link6` last: each blesses its goldens again.
- **Lenses:** section 7, line by line; additive, inside the answer's cap, and old saves.
- **Owns:** the contract list, for `gateway.proto` alone; `crates/gateway`, whole; the view, feed, briefing and recap
  goldens with their Godot copies; the external seat's text in `crates/gamectl`; the save format's line in
  `docs/agents/contracts.md`.
- **Builds:** the fields of section 11; one function that says a sentence in English, from `link0`'s types, for feed,
  recap, briefing and `gamectl` alike; the link page; notches as words and seconds left; the last Push's record with
  that page, which moves the save format. An older save loads without one.
- **Acceptance:** `who_has_a_link_changes_nothing`, as bytes; `a_strangers_spar_is_only_a_spar`;
  `nothing_says_an_end_does_not_answer`; `a_severed_end_is_ended_until_a_scan_says_so`;
  `every_word_has_its_english`, over all 191; `a_code_name_is_quoted_and_goes_to_no_other_seat`;
  `the_commanders_sight_is_live_and_marked_as_not_told`; `the_link_page_adds_up`;
  `an_older_save_loads_without_the_link_page`; the cap with every list full; `buf breaking`.
- **Contract PR:** yes. **Package:** no. **PLACEHOLDERs, asks:** none. **Risk:** telling by absence: a count that
  stops, a list that is short.

### `link6` — the Ledger's sums and warnings

- **Branch:** `feat/verifier-link6`. Run 5; lands last of the three.
- **Lenses:** does any sentence say what the seat does not know; no dry run.
- **Owns:** `crates/verifier`, whole, and the callers that hand it its input, as `voice6` lists them, less
  `crates/gateway`: the gateway's one line that fills `Scope` is granted from `link5`.
- **Builds:** each own pairing in `Scope`, with its notches as the seat knows them, hashed as the rest is; `W0734` to
  `W0736`.
- **Acceptance:** one case a code; `the_ledger_never_guesses_what_a_push_will_say`;
  `a_pairing_the_seat_has_not_heard_has_ended_is_taken_as_standing`; `the_verifier_never_ranks` still holds.
- **Contract PR:** yes, for the report goldens. **Bumps:** verifier. **Package:** no. **PLACEHOLDERs, asks:** none.

### `link7` — `crates/operator`, `doctrine.proto` and `library/`: Easy

- **Branch:** `feat/operator-link7`. Run 6.
- **Lenses:** does it play only through what it is told; does it get stuck.
- **Owns:** as `voice8`.
- **Builds:** two plays. `raise_link_spar` (20): one at home once it holds the licence, and then one at each
  commissioned Stake that no cable joins to home. `pair_ends` (21): the key at home first, then each of those Stakes;
  and a refill where fewer than half the notches are left. Easy plays both after `key_stakes`, with the Ledger's
  default lists. It sends no go-code. Link sightings bar none of its plays.
- **Acceptance:** `easy_pairs_its_key_and_then_a_far_stake`; `easy_refills_below_half`;
  `easy_builds_no_spar_where_a_cable_runs`; `easy_pairs_again_after_its_core_falls`; `easy_is_its_own_doctrine`; the
  nightly runs before and after, recorded.
- **Contract PR:** yes. **Package:** yes. **PLACEHOLDERs, asks:** none. **Risk:** each press is a walk, and Easy has
  one commander.

### `link8` — `crates/client-gdext` and `godot/`: the thread

- **Branch:** `feat/client-link8`. Run 7.
- **Lenses:** the decoder of the new answers; does any drawing say more than was sent.
- **Owns:** as `voice7`.
- **Builds:**
  - **The spar:** tall, narrow, frosted. A lit one of the player's has frost that creeps with its notches. A
    stranger's has one look, always.
  - **The thread:** a thin pale line between the player's own two ends, only while a word goes, lit four steps a byte.
    No line is ever drawn for a stranger, or to an end that does not answer.
  - **The word:** its English under the thread, and in the feed. From an end in doubt the tick is cracked.
  - **A link sighting:** its squares with a hard edge, where a heard patch is a wash, and its age.
  - **The commander:** what it sees and home does not know is drawn live, with the word that carries it ticking.
  - **Sound:** one tick a notch, like a fingernail on glass, for the player's own words alone, and quiet when several
    go at once. A dull one for a word that went unsaid.
  - **The editor:** the say list, the sixteen names, the press and what it will do here, notches as words and time.
    The recap's link page.
  - It counts nothing: notches, seconds and squares are fields it is sent.
- **Acceptance:** `a_word_in_doubt_has_a_cracked_tick`; `a_strangers_spar_is_drawn_one_way`; `client_check.gd`'s
  `_check_the_link` and `_check_the_link_list`; `tests/no_arithmetic.rs`; the watch check by hand; two shots.
- **Contract PR:** yes, for the shots and the client's list. **Package:** yes. **PLACEHOLDERs** — owner, at S4's
  close: colours, times and loudness. **Asks:** none. **Risk:** a tick a second for a whole Push wears. It is mixed
  under everything, and the watch check listens for it.

## 10. The riskiest lane

**`link2`.** Two of these would look like success:

1. **It tells by silence.** A count, a list or a line that differs when an end is dark rather than gone. The test
   drives the same Push three ways, dark, severed and fallen, and compares what the seat is sent up to the Lull.
2. **Home and the count part.** Home is worked out in one place, by who speaks for the seat, and the pairing names a
   spar. If the two disagree for one tick as the core falls, an end is paired with nowhere. So the fall, the change of
   speaker and the end of pairings are settled in one pass, and a restore refuses a save where they differ.
3. **The medium's second bit is lost in a merge,** and a word becomes a rumour or a rumour a word. `voice2a`'s test of
   every merge, cut and join runs again with all three media.

Next is `link3`, where a rumour must not leave as a fact.

## 11. The proto

Checked in `voice2a`'s tree, and against what `m8-plan-voices.md` section 6 still takes. All additive. Nothing held is
discharged, so no `ignore_only` block is needed: `voice6` deletes the last.

| Lane | Message | Number | State |
|---|---|---|---|
| `link1` | `Licence.LINK_SPAR` | 10 | free |
| `link1` | `Structures`: `link_spar`, `link_spar_build_ms`, `link_spar_home_draw_kw` | 27 to 29 | free after `voice3` |
| `link2` | `PressRow.Kind.PAIR` | 7 | free |
| `link2` | `InterfaceRow.set_link_say` | 15 | free after `voice3` |
| `link2` | `Options.link` | 3 | free; 2 is reserved |
| `link2` | `BroadcastStep`: `way`; the payload `not_yet` | 6; 7 | free after `voice5` |
| `link2` | `TamperRow.Act.SEVER`; `Tamper.sever_ms` | 3; 3 | free |
| `link2` | `InterfaceTimes`: `press_pair_ms`, `set_link_say_ms` | 22, 23 | free after `voice3` |
| `link2` | `RulesTable.link`: the notches, the second, the defaults, the shares and times; `link3` adds its rooms | 34 | free |
| `link3` | `Condition.told_near` | 114 | free, beside the held 110 to 112 |
| `link5` | `ViewEntity.pairing`: notches left and spent, words and seconds left, home or not | 48 | free after `voice6` |
| `link5` | `GetViewResponse`: `told`, the link's sightings; `words`, the Push's words | 12, 13 | free after `voice4` |
| `link5` | `RememberedContact.vouched` | 15 | free after `voice6` |
| `link5` | `GetRecapResponse.link` | 18 | free after `voice4` |
| `link5` | `GetBriefingResponse.pairings` | 21 | free |
| `link7` | `StewardPlay`: two plays | 20, 21 | free after `voice8` |

**Left alone:** `Condition` 110, held as `link_up`. A seat is never told whether a link is up, so that name should
never be filled (**decided**), and `link3` makes its comment say so. `Playbook` 8, for M9's book. The held rows of the code.

## 12. What goes wrong, and what then

| Case | What happens |
|---|---|
| Two seats, and so one stranger | Every word says *first stranger's*. The second's words are never sent, and a restore of a two-seat match refuses them |
| A seat is out of the match | Words about it stop. Sightings of it are struck with its looks |
| The commander presses `PAIR` and the core falls on the way | It presses at the Stake that is now home, and pairs the key there, or fails `KeyNotPaired` elsewhere. Nothing is paired with a spar that is gone |
| A spar is queued at home and is not finished when the press comes | `NoSpar`, and the step fails by its own rule. `W0730` warned |
| Two commanders sever and pair at once | Steps run in seat order, on one tick. Either way one row results |
| A forward Stake is joined home by a cable | Its end falls silent and keeps its notches. Words that waited are dropped, and not counted as unsaid: home knows |
| Every end has news when the home spar is hit | Nothing bunches: each pairing has its own pace |

## 13. What the next steps get

**Step D** (the flying scout): nothing of the link; its looks reach an end as any unit's do. Its lanes can run beside
`link7` and `link8`.

**M9:** row C, `19`, `71`, `72`, `76`, `77` and the four static words, each already typed and refused by one line; a
check number that holds against a false report; each end's count of words sent.

**S5:** with every word, its end and the running count, which is what a blind notch needs; row D; a table that takes a
second commander as one more far end.

## 14. Questions for the owner

Neither stops a lane.

**1. May one held word be filled now, so that home can pass on who spoke?** A word never names its speaker, so home
cannot tell your commander that *B4* is under attack: it would say that home is. `08` to `0F` are held for relays,
"by way of" and its kin, and home already is a relay.

- **(Recommended) Fill `08`: "from my Stake at…" and a square,** in front of an *I am* or a bearing. Three bytes, 12
  seconds. Your commander hears that B4 is under attack, and a handler can act on it. Seven words stay held.
  *Downside:* you ruled that row held until there are relays, and this spends one early.
- **Leave it held.** Home passes on only go-codes and what has a square. *Downside:* the thing you would most want
  your commander to hear cannot be said to it.

**2. Shall your commander's conditions about your own far Stakes wait for news?** You ruled that in a Push a condition
reads what the commander sees and was last told (item 351 (2)). For enemies it does. For your own Stakes the code still
reads the truth from anywhere: "if B4 is under attack, go to B4" fires at once, across the map, with no cable, radio or
link. So nothing the link says about your own Stakes can matter to it.

- **(Recommended) Yes: it goes by what it was last told.** `link4` builds it. It is what the ruling says, and it gives
  *I am under attack* its worth. *Downside:* old books react later, or never, where nothing carries the news, and most
  recorded matches with such a handler change.
- **No: your own Stakes are always known to it.** *Downside:* one thing in the game still hears everything at once, and
  half the link's words are for the player's eyes only.

If 1 is no and 2 is yes, a commander learns of a far Stake's trouble only at a Stake or by sight.

## 15. The choices made here, and what in `signals.md` is wrong or stale

| Point | Choice, and why |
|---|---|
| Home is the Stake that speaks for the seat | The design says "the home spar" and not which. This needs no choice and survives the core |
| The key is paired first | "The same instant and the same room": the blanks come from home |
| No word leaves unless both ends are lit | Otherwise a brownout at home empties every forward end for nothing |
| Nobody is told that an end is silent | It would be a free word, and would leave M9's check-in nothing to do |
| *Not yet* takes a *Go* back | The design gives the word and no use |
| A wedge or a square in a table of its own | A look names a machine, and a word does not |
| An end never says what it only heard by radio | A rumour would come out as a fact |
| A letter for a code, in both voices | `voice5` has A to P. On screen a code is its number and its name |
| Severing does not show in the House's log | The log reads rotes. A scan finds it |
| 64 bytes are shared by both ends | The design counts "a pairing", and a notch has one twin |

**Wrong or stale in `signals.md`:**

- **Home cannot pass on an *I am* or a bearing** without misnaming the speaker (question 1). Its worked sentence for
  passing a scout's news uses a square, which is the one form that works.
- **`71`, `72` and `77` have no cause before M9,** and `m8-plan.md`'s list of M9's words leaves them out.
- **The default say list has check-ins on,** and row C is M9's.
- **`02` saves nothing as an address:** with a word it costs the two bytes the square would. It is built as "still
  there", one byte for two.
- **For a commander that has moved, the one-byte form is the longer one:** three bytes with its `01`, against two.
- **`15` cannot be said as the light goes:** it goes in one tick, and a word takes four seconds. It is built as a
  warning.
- **Bearings do not say whose.** With three seats, `9A` tells home of raiders and not of which stranger.
- **Appendix C** still has a slot fixed by a set's id, a coverage bit a pair, and "one step a second for each end";
  the first two went with `voices`, and the step is a pairing's.
- **Names:** "spar" is also the spec's lore name for the Radio Mast, "link" is also `holdfast.md`'s word for trust in
  force, and "tally" the recap's. Here they are "Link spar", "the link" and "vouched for" wherever a player reads.
  `terms.md` has none of the link's words yet, and `link5` adds them.

Elsewhere: `m8-plan-voices.md` gives `voice6` `W0726`, which `voice2a` has taken; and `Medium`'s comment says that M9
adds the link.
