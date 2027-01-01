<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M8 step C, "The link": the lanes

*Written from reading the code at `cb76eeb67`, and lane `voice2a` as it stood in flight at `0083e728b`, and revised
after two AI reviews, which are not independent review. Nothing here is built or measured: every size and every cost
is an estimate. A choice marked **decided** is the main session's, and the owner can veto it. The design is
`signals.md`, section 5 and appendix A, which the owner ruled (decisions-log item 396). This file settles only how it
is built. Section 14 holds three questions it leaves and what the owner is told, and section 15 what in `signals.md`
is wrong or stale.*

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
| 1 | `link0` | `crates/sim`, two new files: the 256 words as typed data | 900 (all sim) | any voices lane from `voice2b` on |
| 2 | `link1` | the contract and every layer: the spar, its licence, its draw | 400 (sim 150) | `voice7` |
| 3 | `link2a` | the sim and the contract: pairings, the press, how they end, severing | 3,300 (sim 2,500) | `voice7`, if it is still open |
| 4 | `link2b` | the sim and the contract: notches spent, the say list, *I am*, go-codes | 3,700 (sim 2,700) | nothing in the sim |
| 5 | `link3` | the sim and the contract: sightings, tallies, what home passes on | 4,200 (sim 3,300) | nothing in the sim |
| 6 | `link4` | the sim: a commander's conditions go by what it was told | 1,600 (all sim) | `link5`, `link6` |
| 6 | `link5` | `crates/gateway`, `gateway.proto`: what a seat is told | 2,200 | `link4`, `link6` |
| 6 | `link6` | the Ledger's sums and warnings | 600 | `link4`, `link5` |
| 7 | `link7` | `crates/operator`, `doctrine.proto`, `library/`: Easy | 500 | the flying scout's sim lane |
| 8 | `link8` | `crates/client-gdext`, `godot/` | 1,700 | the flying scout's sim lane |

About 11,000 lines in the sim and 19,000 in all. At most three lanes run at once here, under the cap of four.

**Where the sizes come from.** The first draft said 2,600 in the sim, and it was far too low. These go by what like
lanes really added, comments included, tests and generated code left out:

| Lane | Planned | Added | For |
|---|---|---|---|
| `voice2a`, in flight | 1,300 (sim 850) | 6,000 (sim 5,100) | `link2a`, `link2b`, `link3`, with its list, its state and its pass counted apart |
| `voice1` | 350 | 1,470, all sim | `link4` |
| `mast0` | | 260 (sim 90) | `link1`, which has a second draw besides |
| `tamp4a` | | 2,500 (gateway 2,160) | `link5` |
| `tamp4b`, `ears5` | | 1,340 and 1,830 | `link8` |
| `sense3`'s three in the operator | | 170 to 440 | `link7` |

So step C is about four times what `m8-plan.md` gave it, and that file now says so. `link2` was one lane and is two.
**If `link3`'s sim part passes 3,500 lines,** the tally and the passing on (sections 4.4 and 4.5) leave it as a lane of
their own, `link3b`, before its reviews and not after.

**After each lane the game plays:** after `link0` as before; after `link1` a seat can build a spar that does nothing
yet; after `link2a` it can pair, and an enemy can sever, though nothing speaks; after `link2b` a far Stake can cry out
and a commander can say "Go 4"; after `link3` ends tell what they see and vouch for radio; after `link4` a commander's
handlers wait for news; after `link7` Easy does it too.

### 1.2 What each link lane needs from the voices lanes

| Lane | Needs | For |
|---|---|---|
| `link0` | nothing but `air.rs`'s `Square`, which is on `main` | It names squares. Its files meet no voices lane's |
| `link1` | `voice2a` (the Mast's licence can be earned); `voice5` and `voice6` merged, since it touches the verifier, the rules and the protos they own; `voice8` merged, since it touches `crates/operator`'s kind tables | The licence goes by a standing Mast |
| `link2a` | `link1`; `voice6` merged, whose `Scope` it adds to | The Ledger knows the seat's own spars and pairings |
| `link2b` | `voice5`: go-codes as letters A to P, `Condition.go_code_heard`, `AttackLaunch.broadcast_received`, and the codes each Stake and commander heard | A link go-code fills the same state |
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
| `Medium::{Told, Radio}` | `crates/sim/src/picture.rs` | A piece of news gains *by link* and *by link, in doubt*. No look comes by link, so looks gain nothing |

### 1.4 Counters, each held by one lane

Checked in `voice2a`'s tree: snapshot 44; hash tags to 97, with 94 unused; event ids to 100; step failures to 26;
rules revision 28; verifier `0.1.0-s4.26`; save format 17 on `main`. The voices lanes after it take three more
snapshots, seven more tags, two events, one step failure (`NotOnAir`) and a save format. So each entry is **the
next** when its lane starts.

| Lane | Snapshot | Hash tags | Rules | Verifier | Event ids | Step failures | Save format |
|---|---|---|---|---|---|---|---|
| `link0` | | | | | | | |
| `link1` | | | the next | the next | | | |
| `link2a` | the next | 3 | the next | the next | 2 | 2 | |
| `link2b` | the next | 6 | the next | the next | 1 | 1 | |
| `link3` | the next | 6 | the next | the next | 1 | | |
| `link4` | the next | 1 | | | | | |
| `link5` | | | | | | | the next |
| `link6` | | | | the next | | | |

Also taken: `Licence` 10 and `StructureKind` 12 (`link1`); news kind 7 (`link2b`). No new random stream. The check
number's own first byte (section 4) is a constant in `link/words.rs` and no tag of the state hash. `voice2a` took
`W0726`, so `voice6`'s three warnings are `W0727` to `W0729`, and this step's begin at `W0730`.

## 2. The rules every lane holds to

**A word is sure, and never takes the radio's path.** It is not on the board, has no loudness, no patch of who spoke
and no reach, and a stranger hears nothing at all. It arrives *by link*. It is unconfirmed only where one of its two
ends stood at a Stake in doubt as its sentence began.

**It is news, never an order.** No word changes a setting. A go-code is a thing that sealed orders were waiting for.

**Home is the Stake that speaks for the seat** (**decided**). That is the core, and when the core falls the seat's
oldest standing Stake (decisions-log item 351 (1)). The **home spar** is the finished spar that stands there. Nobody
chooses home, so no press can name the wrong one.

**One count for both ends.** A notch and its twin go together. So a pairing holds one number of notches left and one
number spent, and both ends know both. A refill shows at home as it is made, for the same reason.

**A word leaves only while both ends can take part** (**decided**). Both must stand and be lit. Otherwise the word
waits and goes stale by its own time, and no notch is spent. This is how a dark end "keeps its notches".

**Nobody is told that the other end is silent.** Not that it is dark, severed or fallen. A seat learns that from a
visit, from the next Lull (a seat knows its own in a Lull, item 351 (4)), or, in M9, from a check-in that does not
come. Telling it at once would be a free word, and the dearest one. So everything that tells anybody anything reads
**what a side believes of its pairing**, and never the pairing: the view, the Ledger and the broadcast step (section 3).

**No sentence is cut short** (**decided**). An end starts a sentence only if the notches left, less those the other
end has already begun to use and less those kept back, cover all of it. A sentence in flight when an end goes dark
goes on when it is lit again, and one in flight at a refill goes on from the new stock. One in flight when the pairing
ends never arrives, and its speaker sees what it would see in the dark: nothing moves.

**The notches kept back are the larger of the two ends' figures, for both** (**decided**). They share one stock, so B4
set to 0 could otherwise spend what home kept for a *Go* to B4. The editor says so.

**An end says what its own machines see, and nothing it only heard** (**decided**). It never says what came by radio.
It says an unconfirmed look only where it has the thing in its own sight as the sentence begins. So an end in doubt
still speaks, and its words arrive unconfirmed; and what another Stake in doubt saw is not said for it.

**Nothing unconfirmed is made sure by being passed on** (**decided**). Home does not pass on an unconfirmed sighting,
sound or *I am*. It does pass on an unconfirmed go-code, and it arrives unconfirmed.

**In touch, an end is silent,** as a set is. A cabled Stake, and a commander standing at a Stake that speaks for the
seat, tell home by wire or by mouth, and spend nothing. **At any other Stake with an end, the Stake speaks for both**
(**decided**): the commander shares its group's picture there, so the key says only its own *I am* and its go-codes.
The group hears those codes at once. Home does not know where the commander stands, so it passes the code to B4 as to
any other end, and the notches are spent.

## 3. The state, and where it lives

New module `crates/sim/src/link.rs`, with `link/{words.rs,pairing.rs,list.rs,told.rs}`, and its passes in
`crates/sim/src/world/link.rs`. Every block writes nothing while no pairing was ever made, so no older chain moves.

| State | What a row holds | Room | When full | Lane |
|---|---|---|---|---|
| **Pairings**, the truth | its seat; its far end, a forward spar or the seat's commander; the home spar; its number, counted for each seat; notches left; notches spent; the tick it was made | one a beacon row and one a seat: 45 at the limits | cannot be | `link2a` |
| **Pairings as each side believes them** | for each end: its Stake's whole id, or the commander; the pairing's number; notches left and spent, as last known; standing or ended; and, once that side may know, why it ended and, for a fall it was told of, when | The home side is held by seat and beacon row, and the far side by beacon row, each with the Stake's whole id. That is 3 × 42 + 3 home sides and 42 + 3 far sides, 174 in all. A far side goes when its Stake falls | cannot be | `link2a` |
| **A spar's mark** | none, *severed*, or *severed and found*. Set on the spar a hand worked at, and only where that ended a pairing | one a structure row | cannot be | `link2a` |
| **What an end remembers** | the sentence in flight (at most four bytes) with its standing, the notches of it gone and the tick it began; the last sentence sent, and when; words sent since the pairing was made; words gone unsaid; how many sentences ran on without a pause; the key's last `01` square; whether it was dark; which of `13`, `14`, `15`, `10` and `1F` it has said; the last tick of each trouble, for `1E`; the last tick it had news; the tick it last looked at its holder | as the beliefs, 174 | cannot be | `link2b` |
| **Queues** | for each end: a sentence, its family, the tick it was queued, which end it came from, and whether it is sure | 8 a side, 174 sides | the last family in the player's order makes way, the oldest of it first; counted in `07` | `link2b` |
| **The link's say list** | for each Stake, and for each commander from its sealed orders | 7 entries each | cannot be | `link2b` |
| **Codes** | `voice5`'s 16 bits for each beacon row and each seat; 16 more, whether the last word on each letter was *Not yet*; and two a letter for how it came: by radio, by link, by link in doubt | as `voice5`'s | cannot be | `link2b` |
| **Link counts** | for each end, for one Push: words, notches spent, words unsaid by family, ticks dark; `link3` adds reports vouched for | as the beliefs, 174 | cannot be | `link2b` |
| **How news came** | a second bit beside each piece of news, with `voice2a`'s one: told, by radio, by link, by link in doubt | one a row of news | cannot be | `link2b` |
| **Said lately** | for each end: what was told of (the word and its square), how many, when | 16 a side, 174 sides | the oldest makes way, and may be said again | `link3` |
| **Link sightings** | its holder; the word as it was said; one square; which end; sure or not; the tick its sentence began; beats old; the squares looked at since, 16 bits. Some 16 bytes | 16 a unit, 32 a group, 64 a seat (rules rows) | the oldest makes way, counted | `link3` |
| **Reports to vouch for** | for each Stake, the last two reports it made by radio: beat, the notches then spent, check number, the items as taken and by whom; or a tally that came before its report | 2 a beacon row | the older goes | `link3` |
| **Vouched looks** | one bit beside a look: a tally vouched for it. It moves with the look through every merge, and ends when a fresher look replaces it | one a look | cannot be | `link3` |
| **Own Stakes as last told** | for each commander and own Stake: standing, hit points in percent, lit, last attacked, its units by role, its finished structures by kind, whether a repair drone stands in its sphere, its writ; and when told | 42 rows a commander | the one told of longest ago as fallen makes way | `link4` |

**A beacon row is reused when its Stake falls, and a belief outlives the fall.** Home's side of the old pairing stands
until home is told, whoever holds the row now. If the same seat pairs a new Stake in that row, home learns at that press
that the old one ended. What an end remembers, its queue, its ring and its counts are keyed and roomed the same way.

**When a side learns that its pairing ended** (**decided**). Until then its row stays, believed standing. It holds the
count as last known, queues and drops words as before, and is shown as before.

| Side | Learns |
|---|---|
| Home | at once when its own spar falls or is recycled, or home is struck; when it is told that the far Stake or spar fell; when a scan's finding reaches it; when its seat pairs a new Stake in the fallen one's row; at a press there that finds the spar severed, and pairs anew; in the Lull |
| A forward end | when its group is in touch with home, or its commander stands there and knows; by a scan there; in the Lull |
| The commander | at a Stake that speaks for the seat; at a press that fails for it; by a scan it makes; when it sees the spar fall; in the Lull |

Home does **not** learn that its own spar was severed: it goes on believing in every pairing until a scan or the
Lull, as a forward end does. As a Push opens, each belief is the truth again, since the Lull told all of it; and every
end forgets what it remembers of the last Push, but for its words sent and the key's square.

**A link sighting holds no patch.** A long form is its square. A short form is the speaker's square and the bearing in
the word, and the wedge is worked out from them when it is read (section 4.3).

**What a restore refuses.** Each has a test in `crates/sim/tests/link.rs` (`link2b`'s in `link_words_sent.rs`,
`link3`'s in `link_told.rs`).

| Refusal | Test |
|---|---|
| two pairings of one far end; rows out of order; more than the room | `a_save_with_a_spar_paired_twice_is_refused` |
| a pairing whose far end is no finished spar of the seat's, nor its commander | `a_save_with_a_pairing_to_no_spar_is_refused` |
| a home spar that does not stand at the Stake that speaks for the seat | `a_save_with_a_home_that_is_not_home_is_refused` |
| more notches left than a pairing holds | `a_save_with_notches_from_nowhere_is_refused` |
| a standing pairing that a side believes otherwise of, its counts among it; in a Lull, a side that believes in one that is gone; one believed ended by a fall with no tick, or one severed and not found with a tick | `a_save_with_a_belief_nothing_gave_is_refused` |
| a mark on anything but a spar, or on a paired one | `a_save_with_a_severed_end_still_paired_is_refused` |
| a byte that is no word, a word that is held or void, or an operand missing; or, in a match of two seats, a word of the second stranger's | `a_save_with_a_word_outside_the_list_is_refused` |
| a sentence its end may not send; one in flight that the notches left do not cover; a queue over its room; a tick in the future; an end that remembers what it cannot have said | `a_save_with_a_word_its_end_cannot_say_is_refused` |
| a family twice in a list; a time out of range | `a_save_with_a_family_twice_is_refused` |
| a letter that stands as *Go* and *Not yet*; a way it came on a letter never heard; *Not yet* by radio | `a_save_with_go_and_not_yet_together_is_refused` |
| counts that do not add up to the notches spent in the Push | `a_save_whose_link_counts_do_not_add_up_is_refused` |
| news by link of a kind no word tells; the word of a `Said` that is not one | `a_save_with_news_no_word_tells_is_refused` |
| a sighting whose word is no sighting, or whose squares looked at are not in its wedge | `a_save_with_a_sighting_of_nowhere_is_refused` |
| three reports for a Stake; a report of a Stake that never had an end | `a_save_with_a_third_report_is_refused` |
| a vouched look that is unconfirmed | `a_save_with_a_vouched_rumour_is_refused` |

**Two refusals of the voices lanes give way.** `voice5` refuses a code at a Stake that is off the air. A spar needs a
commission and no key, so a link code can stand there: `link2b` refuses only a code *by radio* there. And news of an
attack must now be by radio (`crates/sim/src/snapshot.rs`); `link2b` lets it come by link.

Every vector is a `Reserved<T>` that `crates/sim/tests/allocations.rs` knows, and `link_allocates_nothing` stands
there. `a_match_that_never_pairs_hashes_as_before` compares the chain.

## 4. The word list as typed data

`link0` writes it once, in `crates/sim/src/link/words.rs`, and everything else reads it there: the sim, the Ledger,
the gateway's sentences. The client and the operator get words in English and never decode a byte.

- `Word` is an enum with a payload for each group: `Word::Machines { class, many, whose }`, `Word::Strangers { class,
  many, bearing }`, `Word::Go(Letter)`. `Word::of(byte)` answers `Heard(Word)`, `Held(Row)` or `Void`. There is no
  catch-all arm, so a byte nobody placed does not compile.
- `Sentence` is one to four bytes: at most one thing in front, an age (`03` and a count) or *from my Stake at* (`08`
  and a square); a word; and the operand the word calls for. Its one constructor refuses a missing or a needless
  operand, a word that may not stand behind its front, and a fifth byte.
- `Family` is the seven rows of the say list. `Word::family` and `Word::speakers` are total.
- `check(report, beat, pairing number, notches spent) -> u8` is the tally's number: the low byte of an xxh3 over those
  four in the canonical encoding. It is the state hash's own function, behind a first byte of its own so that it is no
  other sum, and no second function.
- The golden `tests/golden/link/words/expected.words.txt` lists all 256 with their meaning, family, speakers, operand
  and when they are accepted, so that a change to the list is read by a person. `tests/golden/link/README.md` says how.

**The count** in `signals.md` is 191 meanings, 63 held, 2 void. With `08` filled (question 1) it is 192, 62 and 2, and
`the_list_is_192_62_and_2` checks it. `02`, `08` and `15` are built as section 14 recommends. Each is one arm in
`words.rs` and its uses, so a no takes little out.

### 4.1 Who says each word, when, and what its reader does

*Forward* is a Stake's end, *home* is the home spar's, *key* is the commander's. The triggers are **decided**, since
`signals.md` gives only the meanings. Times and shares are rules rows.

| Word | Who | When it is queued | What its reader does |
|---|---|---|---|
| `00`, `FF` | nobody | never | dropped, and counted as spoiled. M8 has no way to send one |
| `01` I am at | key | before a word that needs its place, if it has changed square since it last said | keeps its square, for bearings |
| `02` still there (question 2) | any | what the last sentence told of is still there after `link.again_ms`, and nothing else was sent since | the last sighting is as fresh as now |
| `03` old by | any | in front of a sentence whose news is a beat old or more when it leaves | dates the news |
| `04` strike | any | the last sentence was a sighting, and all of it is now seen gone | takes that sighting away |
| `05` and more | any | the last sentence said few, and there are now four or more | few becomes many |
| `06` all told | any | only if the list asks, and it is off by default: the queue runs empty after three sentences or more in a row | shown, and nothing else |
| `07` unsaid | any | words were dropped, and nothing else waits | shown, with its number; 255 reads "255 or more" |
| `08` from my Stake at (question 1) | home | in front of an *I am* or a bearing that it passes on | section 4.5 |
| `10` quiet | forward, key | once a Push, after `link.quiet_ms` in which it had nothing to say | shown: this end works |
| `11` under attack | all | it was hit, and was not within `combat.under_attack_window_ms` before | news, and the Stake's last report |
| `12` breached | forward, home | a finished wall of its own Build list lost a column to an enemy | news |
| `13` hurt, `14` failing | all | hit points fall below `link.hurt_percent`, 50, and `link.failing_percent`, 20 | news, and the last report |
| `15` may go dark (question 3) | forward | the brownout is near, and would shed it first (below) | shown, and nothing else: it may never happen |
| `16` lit again | forward | it is lit again after the dark | news, and the last report |
| `17` cut, `18` whole | forward | its group learnt that a cable of its own was cut; it is whole again and yet the group is not in touch | news that B4 was cut, and never where: the byte does not say, so no crew goes by it |
| `1A` in doubt, `1B` scanned | forward, home | a mark is made against it; a scan ends the doubt | news |
| `1C` hunted | key | as `voice2a`'s *commander hunted*, by its own eyes | news |
| `1D` shut in | key | its step failed, or waits, because it knows of no way | news |
| `1E` safe again | all | `link.safe_ms` after the last of `11`, `1C` and `1D` ended | ends that news |
| `1F` nearly spent | all | only if the list asks, and it is off by default: once, in front of the sentence that would leave too little for `1F` itself | shown. Both ends see the count anyhow |
| `20`–`2F` machines | all | a new look it may say (section 2), in the long form, or passed on | a link sighting (section 4.3) |
| `30`–`3F` works, less `3C`, `3D` | all | the first look at one | a link sighting |
| `40`–`4F` gone, less `4C`, `4D` | all | its own side struck one off, seen gone | section 4.3 |
| `50`–`5F` Go, `60`–`6F` Not yet | key; home passes on | a broadcast step by link | section 4.2 |
| `70` true | forward | its Stake made a radio report (section 4.4) | vouches for it |
| `73`, `74`, `75` voices, guns, a commander's voice | all | a tight patch is newly heard; the square is its middle one | a link sighting of a sound: that square and its neighbours |
| `80`–`BF` strangers, that way | forward, home, key | as `20`, in the short form | a link sighting: a wedge |

**`15` must leave before the lights go** (question 3). A brownout sheds a Stake in one tick, a word takes four
seconds, and a dark end is quiet. So it says "I may go dark soon". It is queued when the seat's spare power is under
`link.dim_kw`, 2, and this Stake is the next the brownout order would shed, and once only until the spare power has
been above that again. A Stake shed with no such warning says nothing as it goes dark. Lit again, an end says `16` if
it was dark, whether or not it had said `15`, and a `15` still waiting is dropped.
`a_stake_shed_at_once_says_only_lit_again` holds it.

**Sounds are not exact.** A patch of up to six squares goes as its middle one. So the reader holds that square and the
eight round it, and the word confirms that something was heard, never whose: an own voice nobody could place is an
unlabelled voice (`m8-plan-voices.md`, section 5). On screen `73` reads "voices", and not "strangers' voices".

**Refused until M9:** `19`, `3C`, `3D`, `4C`, `4D`, `76` and row C, as `m8-plan.md` lists them, **and `71`, `72` and
`77` besides** (**decided**). `71` and `72` answer a false report and a learnt page, and `77` ends static. In M8
nothing can cause any of the three. Every held byte is refused by the same typed answer.

**Form.** The short form is one byte, by bearing. **It is sent only where every machine the sentence tells of stands
in the speaker's own sight as the sentence begins** (**decided**). An end speaks for its whole group's picture, and a
raider that another Stake or a scout saw a hundred voxels off is not "to my east". Anything else goes by its square,
whatever the player picked. A commander that has moved to a new square must put `01` and a square in front, three
bytes in all, where the long form takes two and says whose. So the form the player picks is *shortest* or *always by
square*, and under *shortest* the engine sends the square whenever it is no longer. A Stake never moves, so its short
form is one byte.

### 4.2 Go-codes on the link

- The broadcast step gains *by link* (section 6). The commander's end queues `5x` or `6x`. Where it stands by a Stake
  that speaks for the seat, the word goes straight into home's queues and the key spends nothing.
- Home's group has it at once, by wire. Home passes it on to the ends its list names.
- **A letter stands or does not.** *Go 4* sets letter D. *Not yet 4* takes it back (**decided**), until a later *Go*.
  A raid that has launched goes on. *Not yet* is a fact sealed orders read, and no order. Radio has no *Not yet*.
- **A rule can wait for either.** `go_code_heard` names the letter and *Go* or *Not yet*, and is true while that is the
  last word on it. `AttackLaunch.broadcast_received` waits for a *Go*.
- **Not yet does not hold a raid that has another way to launch.** Any one of a raid's launch conditions sends it, so
  one on a clock goes when the clock says. The Ledger warns of it (`W0737`).
- A radio code goes by the beat it was said for. A link code needs no beat, since it cannot be false.
- **A code by link counts from an end in doubt too** (**decided**), and is shown as unconfirmed. Radio's count, and
  they are only rumour. Passed on, it stays unconfirmed. **A code that came by radio is not passed on by link.**

### 4.3 A sighting: sure, but rough

A word names no machine, only a class in a square, so it cannot be a `Look`: that names an asset. It goes to a table
of its own (**decided**).

- **Where:** a long form is one square. A short form is a wedge, an eighth of a turn centred on the compass point, from
  the middle of the square the speaker stands in: a Stake's, or the commander's last `01`. No `01` yet, no wedge: the
  end always sends one first. The wedge holds the squares whose middles lie that way, the speaker's own always among
  them. The speaker takes its bearing between the same two middles, so the wedge always holds what it saw. It is cut
  off at the farthest a speaker of its kind can see, by the rules, and a square's diagonal more. A thing in the
  speaker's own square goes by its square. `Rose` (`crates/sim/src/air.rs`) gains the eighth centred so.
- **A wedge is at most 16 squares,** so what was looked at is 16 bits, by the wedge's squares in order. On today's map
  it is at most five, worked out by hand for the largest sphere. A rules table in which one could pass 16 is refused
  as it loads.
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

- When a Stake with an end makes a radio report, the sim keeps the report with the notches spent **when it was made**,
  and works out its check number from that. `70` and the number are queued: two bytes, eight seconds. Notches spent
  between the making and the hearing, up to 5.7 seconds, change nothing.
- Home holds the last two reports it took in each Stake's name. It works each one's number out again **from what it
  heard**, the beat and that count. The beat is in the sum, so a late tally still finds the right one, and needs no
  `03`.
- **One match:** each thing the report told of becomes confirmed, if the seat's look is still the one that report
  brought. A look refreshed since is left alone. A confirmed look has no medium, so a bit beside it says that a tally
  vouched for it. Five exact contacts for two bytes. No end says a vouched look by link, since it came by radio. The bit
  is how the end knows.
- **Two matches,** or a match in a name another report used on that beat: neither is confirmed.
- **None yet:** the tally waits a beat, since a call can be heard up to 5.7 seconds late. Then the seat is told that
  "B4 vouches for a report that home did not hear", which is worth knowing. **And home marks that beat used** in its
  copy of B4's page, as `signals.md` section 4 has it: a beat home was told of by the link.
- From an end in doubt a tally confirms nothing. It does mark the beat.
- **The sightings still follow,** under their own row of the list, after the tally and by the list's order. The end
  never learns whether home heard the call, and if it did not, they are the news. A player who trusts the radio
  switches that row off.
- Only a Stake's own reports can be vouched for. A scout's call in the field cannot: its Stake never saw what it sent.
- No gun fires on a contact for being vouched for. Direct fire needs its own eyes, and mortars read marks.

### 4.5 What home passes on

Home tells an end only what its list names, and each passing spends that pairing's notches. Each word in a queue keeps
where it came from and whether it is sure.

- **Home's own words,** its *I am* and what it sees, go to whom the list says, like any end's.
- **Another end's words** go on where the entry says *and pass on*. *Go*, *Not yet* and everything with a square
  (`20`–`4F`, `73`–`75`) make sense in home's mouth as they are. The form with a square is the one that is passed.
- **The rest need `08`, and without it there is a gap in the word list.** The link says which end spoke, and for a word
  passed on that is home. So `11` from B4, passed on, would say that *home* is under attack. `08` and B4's square in
  front say whose it is: `08 C6 11`, three bytes, 12 seconds. So go an *I am* of a Stake's, `11` to `18`, `1B` and
  `1E`, and a bearing, which is then read from that square. `1A` never does: it always comes from an end in doubt.
- **Such a sentence carries no age,** since a fifth byte is refused. Home passes it on only while it is under a beat
  old.
- **Two own Stakes with ends in one square:** the reader cannot tell which. It is shown as "a Stake of yours at C-6",
  and it is the last report of neither.
- The commander's own *I am* and its bearings are not passed on, as `08` names a Stake. What it told by square is.
- **Nothing unconfirmed goes on but a go-code,** which stays unconfirmed (section 2).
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
    first, since the matched stock is cut there and the key carries it. So the first pairing starts with a walk from
    home. After that the key refills any end where it stands, without going home.
- **It asks for** a finished, lit spar at the Stake, a pressed commission, and, away from home, a paired key. It fails
  `NoSpar` (none, unfinished or dark), `NotCommissioned` or `KeyNotPaired`. Home needs its commission as any Stake
  does, a Stake that has just become home among them.
- A refill sets the notches left to 256. Nothing is lost by refilling early but the walk. The count spent goes on, so
  no check number repeats.
- One pairing a Stake. With two spars there, the press takes the lowest id, and the other is spare: it does not take
  over when the first falls.

### 5.2 How it ends

What ends is the pairing itself. Who knows of it, and when, is section 3's table.

| What happens | What ends |
|---|---|
| A forward spar, or its Stake, falls or is recycled | that pairing |
| A forward Stake is struck from the roll | that pairing, as with the key. The seat's own hand did it |
| **The home spar falls,** is recycled, or home is struck from the roll | every pairing of the seat, the key's among them |
| **The core falls** | its spar falls with it, so every pairing. The oldest standing Stake is home now. Once it is commissioned, a spar there can be paired as home's, with the key first and then each end again |
| A commander severs a forward end | that pairing and its notches. The spar stands (section 5.3) |
| A commander severs the home spar | every pairing (section 5.3) |
| The seat's last commander falls | the seat is defeated (`holdfast.md`, section 9): its pairings, its queues and what it believed are cleared, and nobody is told that it had any |
| A brownout | nothing. The end is quiet and keeps its notches |
| A Push ends | nothing. Words waiting are dropped, and so is the rest of one in flight: the notches it had used stay used. The recap counts both. Notches carry over |

**A commander alone in the field** whose home spar has fallen keeps a key that says nothing. Its words wait and go
stale, and its count stands still. Its broadcast by link waits under its own time limit and then fails as any step that
ran out of time. It fails `KeyNotPaired` only where the key was never paired or the commander has learnt that it no
longer is. A press at a forward Stake fails `KeyNotPaired`, which is fair news to a hand on site, as `NoMast` is.

**When the speaker changes but the core stands:** it does not. Home moves only when the home Stake falls.

### 5.3 Severing

- `TamperRow.Act.SEVER` (3), on a spar named by its column, as `STRIP_MACHINE` names a gun. It takes
  `tamper.sever_ms`, 12 s, and is broken by the same four things (`BrokenBy`).
- The toucher is told that the act is finished, in one line that is the same whether the spar was paired or not.
- A hand seen at a spar is a mark against the Stake, as at any machine, and puts it in doubt.
- **Unseen, nothing says so.** The House's log reads rotes, and a spar runs none. The seat's own commander finds it by
  a scan: the line says "its link was severed".
- **A severed spar makes a scan unclean once** (**decided**). That scan takes as much longer as one stripped machine
  does, restarts the Stake's run, and turns the mark to *severed and found*. The next scan passes over it. The scan does
  not mend it. Only a new press does, and that clears the mark.
- `STRIP_STAKE` does not sever, and `STRIP_MACHINE` on a spar or `SEVER` on a gun finds `NoSuchMachine`.
- **Tampering takes every machine to be one that runs a rote,** and that is in many places. `link2a` gives
  `crates/sim/src/tamper.rs` one type for what a hand can work at, a machine with a rote or a spar, and goes through:
  - in `tamper.rs`: `Act` and `TamperRows::work`; `Found`; `Stripped::{encode,of_value}` and `Mark::{encode,of_value}`,
    which now answer `None` for any other kind; `ScanFound`, which takes bit 50, with its `of_value`, `stripped` and
    `is_clean`; `HandAtWork`;
  - in `world/tamper.rs`: `tamper_target`, `machine_on`, `worked_at`, `hand_at_work`, `hand_seen_at`, `scan_finds`,
    `scan_length` and `scan`. `finished_machine` keeps its meaning, since `set_stripped` and `log_anomaly` read it and a
    spar has nothing to strip;
  - `run_tamper` in `interpreter/exec.rs`, and the gateway's words for each.

### 5.4 An end in doubt

- It goes on speaking, and every word it sends, and every word home sends it, arrives unconfirmed. So does everything
  while home is in doubt. What it may say is section 2's.
- A word's standing is set when its sentence begins and never changes, as a look's does (`sensing.md`, section 3.3).
- It says `1A` first, if its list has *I am*. Without it the seat still sees that the words are unconfirmed.
- A scan ends the doubt for later words alone.
- The commander's own end cannot be in doubt in M8. S5's blind notch is for that.

## 6. What the player writes, and the Ledger's checks

**At a Stake**, `InterfaceRow.set_link_say` (15):

| Field | Meaning |
|---|---|
| `entries` | at most seven, in order: a family; how long it is worth saying; for sightings, *shortest* or *by square*; and, used at home only, *to* (the commander, the Stakes, both) and *pass on* |
| `kept_back` | notches held for go-codes, 0 to 256. The larger of the two ends' figures holds for both |
| `all_told`, `nearly_spent` | whether `06` and `1F` are said. Both off unless set |

A Stake never told otherwise goes by the Ledger's default: `signals.md`'s table, without check-ins until M9. Home's
default sends *Go and Not yet* to both and passes them on, and its *I am* and works to the commander, and passes on
every *I am* to it. An empty list is silence. The row outlives a change of writ, as `set_say` does.

**In the sealed orders**, `Options.link` (3): the commander's own list, in the same form, and the sixteen names
(`code_names`, a letter and a text). The names are for people: the editor, the recap and the briefing show "Go 4
(*east wall*)". They are a player's text, so they are `Quoted` wherever shown, capped at 24 characters, and told to no
other seat. They travel in the book, so a draft made from last round's orders keeps them.

**A broadcast by link:** `BroadcastStep.way` (6), `RADIO` or `LINK`, and the payload `not_yet` (7), on the link alone.
The step is done when its last notch is spent. It fails `KeyNotPaired` by what the commander believes (section 5.2), or
`NotchesSpent` where what is left does not cover the word. Kept-back notches are for this, so they are free to it.

**Conditions:** `told_near` (114): the commander was told by link of strangers surely within a radius, of a class, few
or many, and within a time. As `heard_near`, it is true only where every square of the sighting has its middle inside.
And `go_code_heard` takes *Go* or *Not yet*.

**The editor** lays the list out as the seven rows of `signals.md`'s table, to drag, switch off and time, with two
switches for `06` and `1F`, and beside it what the pairing holds: "204 notches: 51 words, 3 minutes 24 of talk." Each
figure is the gateway's.

**The Ledger's checks:**

| Code | Says | Lane |
|---|---|---|
| `E0035` | a family or word that is held or not yet said: check-ins wait for M9 | `link2b` |
| `E0535` | a family named twice, or an entry that names no family | `link2b` |
| `E0536` | more notches kept back than a pairing holds; a time out of range; a tally worth saying for over two beats, past which home holds no report to match | `link2b` |
| `E0537` | *Not yet* by radio, or a code name given twice or too long | `link2b` |
| `E0604` | a broadcast by link where the key is not paired and no earlier row pairs it, as `E0602` for the air, which is now for `RADIO` alone | `link2b` |
| `W0730` | this press finds nothing to pair: no finished spar here that you know of | `link2a` |
| `W0731` | a press away from home before the key is paired at home: it fails | `link2a` |
| `W0732` | this family is worth saying for less time than its sentence takes, so it is never said | `link2b` |
| `W0733` | a list for an end this Stake does not have | `link2b` |
| `W0734` | these orders wait on a code that no broadcast here sends, or that cannot reach them | `link6` |
| `W0735` | this pairing has too few notches left for anything but go-codes, and no row refills it | `link6` |
| `W0736` | this row recycles or strikes home, and every pairing with it | `link6` |
| `W0737` | this raid also launches by another condition, so *Not yet* will not hold it | `link6` |

The Ledger refuses what can never work and warns of the rest. It never guesses how many words a Push will need, which
would be running the Push. It checks in a Lull, when the seat knows its own, so its pairings are the true ones.

## 7. What a seat is told, and what it must not learn

| Where | What |
|---|---|
| **The Push** | Each word home takes, as it is taken: "B4, by link at 2:14: under attack." Each word the commander takes in the field, marked as the commander's. Link sightings on the map, as rough as they are. Each of its own pairings, as home believes it: notches left and spent |
| **The commander's own sight** | Drawn live on the player's screen, as ruled (item 360 (4)), and known to no machine until a word brings it. So the player watches the commander see something home will not be told for eight seconds, or ever |
| **The recap** | A link page, one row an end: words said, bytes and notches spent, words that went unsaid and of which family, reports vouched for, and "quiet while its light was out, 0:40" |
| **The Lull** | All of its own: each pairing that stands, and each that ended. One whose spar or Stake fell says so and when, as for any loss. One severed says so if a scan found it. **Any other severing reads "not paired", with no cause and no time;** a hand that was seen at the spar is told as a hand seen, and nothing more. The player may work out why |

| Thing | Must not be told | How it is held |
|---|---|---|
| That a stranger has a link, is paired, or is speaking | To anybody, ever. A spar that is seen is a spar | No field; a stranger's spar carries its kind and nothing else |
| That an end does not answer, or that its pairing ended | To the other end, in a Push | The view, the Ledger and the broadcast step read what that side believes (section 3). The count stands still, whatever the reason. No line, no state, no count of waiting words |
| When a spar was severed that no scan found | To its own seat | The Lull says "not paired". The time would be the visitor's |
| That a severed spar had been paired | To the toucher | One line for both, compared as bytes |
| How many notches a forward pairing has | Nothing is hidden: both ends know it | Section 2's one count |
| A tally's number, or the count in it | To another seat | Neither leaves the sim |
| Code names | To another seat | They are in the sealed book |
| What a machine out of touch knows | To the seat | Words arrive at home's holder, and by nothing else |

`who_has_a_link_changes_nothing` compares an enemy's view, feed, recap and briefing as bytes, with and without a
talking link. It is in `link2a` and `link2b` for the sim's events and in `link5` for the gateway.

**Two things a seat may work out.** When it wants to send to B4 and the count does not fall, B4 is dark, severed or
gone. It is not told which, and it had to try to say something to learn it. And **a broadcast by link that runs out of
time tells its seat that the other end did not take part**, and never why. By radio a broadcast succeeds whether it
is heard or not.

## 8. What it may cost

Limits: 42 Stakes, three of them home, so 39 forward pairings and three keys: 42 that can stand, with 84
ends. A pairing steps on the ticks a whole second from the one it was made on (**decided**), so no row number
decides when a word goes. At worst all 42 were made on the same twentieth of a second. An end looks
for something to say on its step alone, so once a second.

| Work | Worst count on a tick | Estimate |
|---|---|---|
| One notch at each end | 84 | under 0.01 ms |
| Finding what an end has to say, where it is free and its holder has something new since it last looked | 84 ends, and home's sides of pairings that ended, 174 sides at most. Each goes through its holder's newest looks, 512 at most, and the sides of one home read them once together | 0.05 to 0.15 ms |
| Arrivals: a row in a full room, a tally over two reports of five things | 84 | 0.05 ms |
| Survey and Defend, working out the wedges of up to 64 more rows | on decision ticks, by the meter they have | 0.05 ms |
| Whom a brownout would shed first, for `15`: `shed_order` (`crates/sim/src/power.rs`) is private and sorts, so the power phase keeps its first answer for the tick | one a seat whose spare power is under 2 kW | 0.01 ms |
| Hash: link sightings | 312 units × 16, 42 groups × 32 and 3 seats × 64: 6,528 rows of 16 bytes, 104 KB | 0.04 ms |
| Hash: all the rest | 174 rings of 16, 33 KB; 174 queues of 8, 17 KB; what 174 sides believe, remember and count, 19 KB; reports, lists and Stakes as told, 18 KB: 87 KB | 0.04 ms |

**The sum is 0.25 to 0.35 ms.** The first draft counted only the seats' 64 rows and gave the hash 0.02. With a wedge
and the squares looked at kept as 256 bits each, those rows would be 520 KB and take 0.21 ms, going by step B's 8,064
rows of some 53 bytes in at most 0.17. That is why a row holds a square and not a patch.

**The bar: 0.3 ms of the dearest tick, its hash included, and 0.03 ms of the mean.** The high end of the sum passes it
by 0.05, so `link3` is measured with every room full before its reviews. Step B may take 2 and 0.5, and M7's
certified worst was 13.3 ms at p99 against 25. So room is left for the flying scout and M9.

**The bench** is `crates/bench/src/link.rs`, with `crates/bench/tests/link.rs`. It drives all 42 that can stand on one
tick, each end with a full queue and a full picture, every sentence ending on that tick. It also prints the mean over the
gate's load with every forward Stake paired. The dearest of its ticks is added to `whole_ticks`
(`crates/bench/src/air.rs`). `link2b` brings the load with what it builds, and `link3` fills it.

**If it is passed,** in this order: the looking is dealt over the second by the pairing's number, while the notches
keep their pace; then a unit's room goes from 16 rows to 8; then the seat's from 64 to 32.

## 9. The lanes

Every lane has two reviews. What `m8-plan-voices.md` section 3 says that every sim lane, every contract lane and every
lane with a new row owns holds here word for word, with `crates/bench/src/link.rs` besides. Each sim lane prints the
gate's p99 and mean before and after, as development figures.

### `link0` — `crates/sim`: the 256 words

- **Branch:** `feat/sim-link0`. Run 1.
- **Lenses:** each byte against appendix A; that no state can hold a bad sentence.
- **Owns:** `crates/sim/src/link.rs`, `crates/sim/src/link/words.rs`, `crates/sim/tests/link_words.rs`,
  `tests/golden/link/` with its `README.md`, and the one line in `lib.rs`.
- **Builds:** section 4: `Word`, `Sentence`, `Family`, `Speakers`, `Letter`, the check number, each pure. The line is
  `pub mod link;`, as `air`, `say` and `voice` are, since a private module that nothing calls fails the dead-code lint.
- **Does not build:** state, a pass, a proto field. Nothing calls it, and the pull request says so.
- **Acceptance:** `the_list_is_192_62_and_2`; `every_byte_reads_back_as_itself`;
  `a_word_that_calls_for_a_square_is_refused_without_one`; `no_sentence_is_longer_than_four_bytes`;
  `from_my_stake_takes_no_age`; `m9s_words_are_refused_by_name`; `held_and_void_are_not_words`;
  `the_worked_sentences_read_as_written`, which takes `signals.md`'s eleven, M9's among them as refused;
  `every_word_has_a_family_or_is_the_lines_own`; `the_check_number_moves_with_the_beat_and_the_count`.
- **The determinism chain:** does not move. **Goldens:** the new one. **Bumps:** none. **Contract PR:** yes, for the
  golden's format. **Package:** no. **PLACEHOLDERs:** none. **Asks:** questions 1 to 3, and does not wait for them.
- **Risk:** a wrong byte that two people read past. The golden is laid out as appendix A is, to be held beside it.

### `link1` — the contract and every layer: the spar

- **Branch:** `feat/proto-link1`. Run 2.
- **Lenses:** every place that matches a structure kind; the two draws.
- **Owns:** the contract list with `gateway.proto` left out; `rules/`; and the files `mast0` changed (#463), in
  `crates/{sim,verifier,plan-core,operator,gateway,gamectl}`, with `crates/proto/src/doctrine.rs`. From `voice7`, by
  name: `crates/client-gdext/src/{vocabulary,editor}.rs` and `godot/fixtures/vocabulary.json`.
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

### `link2a` — the sim and the contract: pairings

- **Branch:** `feat/sim-link2a`. Run 3.
- **Lenses:** who learns that a pairing ended, and when; determinism, rooms and refusals.
- **Owns:** the sim, contract (no `gateway.proto`) and new-row lists; `rules/`; `docs/design/terms.md`; the gateway's
  words for a failed step, an event and a tampering act, and its lines that fill `Scope` (`crates/gateway/src/
  surface.rs`). While `voice7` is open, `crates/client-gdext/src/vocabulary.rs` and the vocabulary's pins in that
  crate's tests are granted from it by name.
- **Builds:**
  - The pairing table, and what each side believes of each (section 3). A pairing ends in the phase that settles the
    fall. Every reader but the pass itself goes by belief, through one function.
  - `PAIR`, `NoSpar` and `KeyNotPaired`, refilling; the strike, the recycle and the fall.
  - `SEVER`, the spar's mark and the scan, through every path section 5.3 names.
  - In `Scope`, the seat's own finished spars and its pairings with their notches, hashed as the rest is, with the
    gateway lines that fill them, as `voice2a` did for `has_a_mast`. `W0730` and `W0731`.
  - Events: a pairing made or refilled; a pairing ended, told to a side only when it learns it.
  - The words *pairing*, *notch*, *end*, *severed* and *kept back* in `terms.md`, since its Ledger text uses them.
- **Does not build:** a word, a queue, a list. No notch is spent, and the pull request says so.
- **Acceptance** (`crates/sim/tests/link.rs`, new):
  - *Made:* `pairing_at_home_pairs_the_key`; `a_forward_press_needs_a_paired_key`;
    `a_press_refills_and_the_count_goes_on`; `a_dark_spar_cannot_be_paired`; `a_second_spar_does_not_take_over`;
    `the_key_refills_an_end_without_going_home`.
  - *Ended:* `the_home_spar_takes_every_pairing_with_it`; `the_core_falls_and_the_next_stake_can_be_home`;
    `the_new_home_must_be_commissioned_first`; `a_strike_ends_the_pairing`;
    `the_last_commander_falls_and_its_pairings_are_cleared`.
  - *Believed:* `an_end_believes_in_its_pairing_until_it_is_told`; `home_does_not_know_its_own_spar_was_severed`;
    `a_reused_row_does_not_tell_that_the_old_stake_fell`; `the_commander_learns_it_at_a_failed_press`;
    `the_lull_tells_each_side_the_truth`.
  - *Severed:* `a_hand_severs_an_end_and_its_stock`; `severing_an_unpaired_spar_reads_the_same`;
    `a_scan_finds_a_severed_end_and_does_not_mend_it`; `a_severed_end_makes_a_scan_unclean_once`;
    `a_new_press_clears_the_mark`; `a_hand_seen_at_a_spar_is_a_mark`; `strip_finds_no_spar_and_sever_no_gun`.
  - `who_has_a_link_changes_nothing`; its refusals of section 3; `a_match_that_never_pairs_hashes_as_before`.
- **The determinism chain:** none moves. **Goldens:** the snapshot's, the rules hash's, the vocabulary's, the
  catalogue, every verifier report. **Bumps:** snapshot, 3 tags (pairings, beliefs, marks), rules, verifier, 2 events,
  2 step failures. **Contract PR:** yes. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's close: the press, 8 s; severing, 12 s. The notch a second and the 256 are rows too,
  and are **ruled**: their comments say so and they carry no PLACEHOLDER.
- **Asks:** none. **Risk:** section 10.

### `link2b` — the sim and the contract: the first words

- **Branch:** `feat/sim-link2b`. Run 4.
- **Lenses:** each trigger against section 4.1, and what it must remember; determinism, rooms, cost.
- **Owns:** as `link2a`, and the operator's pins on a broadcast.
- **Builds:**
  - What an end remembers, the queues and the step, last in the programs phase, after the sets have spoken.
  - `set_link_say`, `Options.link`, the default lists, the time each thing is worth saying, kept-back notches as the
    larger of two, `07`, `03`, `01`, and `06` and `1F` where the list asks.
  - *I am*, all of it; *Go* and *Not yet*, by the broadcast step and passed on by home; `go_code_heard` for either;
    `NotchesSpent`.
  - How news came, as two bits. `NewsKind::Said` (7), whose detail is the word, **and whose word is in `News::key`**, so
    that `13` and then `16` from one Stake are two rows. `11` is told as `UnderAttack`, by link. `17` is a `Said` and no
    `CableCut`, since that row names a place. `1C` is a `Said` and no `Hunted`, since that row names whose machines they
    are and the byte does not.
  - The link counts. The two refusals of `voice5` and `voice2a` that give way (section 3).
  - One event: a word taken, with its bytes in bits 0 to 31, their number in 32 to 34, and whether it is unconfirmed in
    35.
  - The codes of section 6 that it lists, and `E0602` for `RADIO` alone.
- **Does not build:** sightings, `70`, rows 2 to 4 and 8 to B, `73` to `75`, and `08`: refused by the list as *not yet
  said*, and the editor is not offered them. Until `link3`, the default lists leave these families out, and a list that
  names one is refused with `E0035`. `link3` puts them in the defaults and lifts the refusal.
- **Acceptance** (`crates/sim/tests/link_words_sent.rs`, new):
  - *Spent:* `a_byte_takes_four_seconds`; `a_pairing_holds_sixty_four_bytes`;
    `both_ends_talk_at_once_and_share_the_notches`; `a_sentence_never_starts_that_cannot_finish`;
    `the_larger_kept_back_holds_for_both_ends`; `a_dark_end_keeps_its_notches`;
    `a_word_begun_before_the_dark_ends_after_it`; `a_refill_in_mid_sentence_goes_on`;
    `a_push_ends_a_sentence_and_its_used_notches_stay_used`.
  - *Ended:* `a_severed_pairings_count_stands_still`; `dark_severed_and_fallen_read_the_same_until_the_lull`;
    `a_commander_alone_waits_and_goes_stale`; `a_broadcast_fails_key_not_paired_only_where_it_is_known`.
  - *Said:* `b4_cries_out_and_home_knows_in_four_seconds`; `a_cabled_end_says_nothing`;
    `what_waits_too_long_is_dropped_and_said`; `quiet_is_said_once_a_push`;
    `a_stake_shed_at_once_says_only_lit_again`; `may_go_dark_is_said_once_until_power_recovers`;
    `all_told_and_nearly_spent_are_off_until_asked_for`; `nearly_spent_is_said_while_it_still_fits`;
    `hurt_and_then_lit_again_are_two_rows`; `cut_by_link_sends_no_crew`; `an_end_in_doubt_is_unconfirmed`;
    `a_word_keeps_the_standing_it_began_with`.
  - *Go:* `a_raid_launches_on_a_go_by_link`; `not_yet_takes_a_go_back`; `a_rule_can_wait_for_not_yet`;
    `a_raid_on_a_clock_goes_in_spite_of_not_yet`; `a_launched_raid_is_not_called_back`;
    `at_home_the_key_spends_nothing`; `at_a_far_stake_its_group_hears_the_code_at_once`;
    `home_passes_a_go_to_the_ends_it_names`; `a_go_from_an_end_in_doubt_stays_unconfirmed_when_passed_on`;
    `a_go_by_radio_is_not_passed_on_by_link`; `a_go_by_link_reaches_a_stake_off_the_air`.
  - `a_resumed_match_sends_the_same_notch_on_the_same_tick`; `the_link_counts_add_up`;
    `who_has_a_link_changes_nothing`, now with a talking link; its refusals of section 3; the bar.
- **The determinism chain:** none moves. **Goldens:** the snapshot's, the rules hash's, the vocabulary's, the
  catalogue, the interpreter's broadcast transcript. **Bumps:** snapshot, 6 tags (ends, queues, lists, codes, counts, how
  news came), rules, verifier, 1 event, 1 step failure. **Contract PR:** yes. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's close: the list row, 2.5 s; 8 kept back; each family's time; 50 and 20 percent;
  2 kW; *quiet* and *safe*, 60 s and 20 s.
- **Asks:** question 3, and does not wait for it. **Risk:** section 10.

### `link3` — the sim and the contract: sure but rough

- **Branch:** `feat/sim-link3`. Run 5.
- **Lenses:** can a rumour leave as a fact, or a fact aim a gun; cost with every room full.
- **Owns:** as `link2b`.
- **Builds:** sections 4.3, 4.4 and 4.5: what an end has to say of strangers, works and sounds; the forms; the ring of
  what was said lately, with `02`, `04` and `05`; the link's sightings, their moves with a merge, a cut, a join and a
  commander coming home, as the heard rows move (`World::gather_ears`, `World::hand_ears`); the wedge from a square and
  a bearing; Survey and Defend reading them; `told_near`; the tally, its vouched bit and the beat it marks; passing on,
  with `08`; these families in the default lists, and `E0035` lifted from them.
- **Does not build:** any target, mark or fire on a word.
- **Acceptance** (`crates/sim/tests/link_told.rs`, new):
  - *Said:* `raiders_to_my_east_is_one_byte`; `a_look_from_another_stake_is_sent_by_its_square`;
    `the_wedge_always_holds_what_was_seen`, over every square and every place in sight;
    `no_wedge_passes_sixteen_squares`; `a_commander_that_moved_sends_the_square`; `few_becomes_many_for_one_byte`;
    `still_there_is_one_byte`;
    `a_radio_look_is_never_said_by_link`; `a_vouched_look_is_never_said_by_link`;
    `an_end_in_doubt_still_tells_what_it_sees`;
    `what_another_stake_in_doubt_saw_is_not_said`; `a_cut_off_group_speaks_through_one_end`;
    `a_far_stake_speaks_for_the_commander_that_stands_there`.
  - *Read:* `gone_strikes_the_one_it_can_only_mean`; `gone_with_two_there_strikes_neither`;
    `a_scout_goes_to_a_square_told_by_link`; `a_guard_goes_only_where_it_is_told_to_look`; `no_gun_fires_on_a_word`;
    `a_word_is_no_target`; `told_near_needs_every_square_inside`; `a_sound_is_its_square_and_those_round_it`;
    `link_sightings_outlive_every_merge_cut_and_join`.
  - *Vouched:* `two_bytes_make_five_contacts_true`; `a_look_refreshed_since_is_left_alone`;
    `the_vouched_bit_outlives_every_merge_and_ends_with_a_fresher_look`; `two_reports_that_match_confirm_neither`;
    `a_tally_before_its_report_waits_a_beat`; `a_tally_for_an_unheard_report_is_told_and_marks_the_beat`;
    `a_tally_from_an_end_in_doubt_confirms_nothing`; `the_sightings_follow_the_tally`;
    `the_check_number_goes_by_the_count_when_the_report_was_made`.
  - *Passed on:* `from_my_stake_says_who_is_under_attack`; `a_bearing_passed_on_is_read_from_its_stake`;
    `a_commanders_bearing_is_not_passed_on`;
    `a_passed_i_am_over_a_beat_old_is_dropped`; `two_stakes_in_one_square_are_neither`;
    `a_doubtful_word_is_not_made_true_by_home`; `a_word_is_not_sent_back_where_it_came_from`.
  - Each refusal; the bar.
- **The determinism chain:** none moves. **Goldens:** the snapshot's, the rules hash's, the vocabulary's, the
  catalogue. **Bumps:** snapshot, 6 tags (three holders' sightings, the ring, the reports, the vouched bits), rules,
  verifier, 1 event (a tally settled: its value says whether it vouched, matched two, or named a report home did not
  hear). **Contract PR:** yes. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's close: 45 s before saying again; the rooms, 16, 32 and 64; how long a sighting is
  kept, 180 s. **Asks:** questions 1 and 2, and does not wait for them.
- **Risk:** a busy front spends a pairing in four minutes. That is the design. The recap's link page is how the player
  learns to cut the list down.

### `link4` — the sim: a commander's handlers wait for news

**Ruled already, and built whole.** In a Push a condition goes by what the commander sees and was last told (item 351
(2)). For enemies it does. For the seat's own Stakes the code still reads the world (`crates/sim/src/interpreter/
cond.rs`), which is the part of that ruling nobody has built.

- **Branch:** `feat/sim-link4`. Run 6.
- **Lenses:** true to item 351 (2), and nothing of a far Stake read from the world; what an old book does now.
- **Owns:** the sim lane's list; the scenario chains and operator pins that move.
- **Builds:**
  - **The table** of own Stakes as last told, for each commander (section 3). In a Lull it is the truth (item 351 (4)).
    In a Push a row is written whole while the commander stands at a Stake, for each Stake that group is in touch with;
    and for a Stake in its own sight, by its own eyes.
  - **By news it learns,** by link, by radio or on foot: `11` and its kin set *last attacked*; `1E` ends it; `13` and
    `14` set the hit points to the two shares the rules name; `16` sets lit; a loss it is told of sets it fallen. `15`
    changes nothing, for it is only a warning. Nor do `12`, `17`, `18`, `1A` and `1B`, since no condition asks after
    those. A word behind `08` is the last report of the Stake it names.
  - **Every condition on an own Stake reads it:** `beacon_hp_pct`, `beacon_under_attack`, `beacon_powered`,
    `beacon_mandate`, `beacon_units_by_role` and `beacon_has_structure`.
  - **Every selector does:** a fixed `b_NN`, `nearest`, `safest`, `weakest` and `most_threatened`, and the fixed reflex
    that walks to `safest`. Threat is ranked from the commander's own looks, and the repair drone as last told. So
    `View`'s half of `Board` answers from the table, and the planning snapshot's half stands.
  - **A step to a Stake that has fallen, unknown to the commander,** walks to where it stood and fails `BeaconGone` once
    the commander can see that it is gone. Otherwise the failure would tell what the condition does not.
  - `$` and `kW` stay live (item 383 (14)).
- **Acceptance** (`crates/sim/tests/told_state.rs`, new): `a_far_stake_under_attack_is_not_known_until_told`;
  `a_word_by_link_fires_the_handler`; `a_stake_in_sight_is_known`; `at_home_it_knows_what_home_knows`;
  `a_lull_tells_it_everything`; `a_fallen_stake_it_was_not_told_of_still_stands_for_it`, once for each selector and the
  reflex; `a_walk_to_a_fallen_stake_ends_where_it_stood`; `units_by_role_and_structures_are_as_last_told`;
  `threat_is_what_the_commander_has_seen`; `hurt_and_failing_set_their_shares`;
  `a_warning_of_the_dark_is_not_the_dark`; each refusal.
- **The determinism chain:** moves wherever a book asks after a far Stake. The pull request names each. **Bumps:**
  snapshot, 1 tag. **Contract PR:** yes. **Package:** no. **PLACEHOLDERs, asks:** none.
- **Risk:** every shipped template with such a handler is slower to react. Nightly results are recorded, not tuned.

### `link5` — `crates/gateway` and `gateway.proto`: what a seat is told

- **Branch:** `feat/gateway-link5`. Run 6, beside `link4` and `link6`. Of the three it lands last but one, and
  `link6` last: each blesses its goldens again.
- **Lenses:** section 7, line by line; additive, inside the answer's cap, and old saves.
- **Owns:** the contract list, for `gateway.proto` alone; `crates/gateway`, whole; the view, feed, briefing and recap
  goldens with their Godot copies; the external seat's text in `crates/gamectl`; the save format's line in
  `docs/agents/contracts.md`.
- **Builds:** the fields of section 11; one function that says a sentence in English, from `link0`'s types, for feed,
  recap, briefing and `gamectl` alike; the link page; notches as words and seconds left; the last Push's record with
  that page, from the sim's link counts, which moves the save format. An older save loads without one. `square_name`
  (`crates/gateway/src/strings.rs`) reads `link0`'s `square_byte`, so a square's row is turned to count from the north
  in one place.
- **Acceptance:** `who_has_a_link_changes_nothing`, as bytes; `a_strangers_spar_is_only_a_spar`;
  `nothing_says_an_end_does_not_answer`; `a_severed_pairings_count_stands_still_in_the_view`;
  `a_severing_no_scan_found_reads_not_paired_with_no_time`; `a_broadcast_out_of_time_does_not_say_why`;
  `every_word_has_its_english`, over all 192; `a_code_name_is_quoted_and_goes_to_no_other_seat`;
  `the_commanders_sight_is_live_and_marked_as_not_told`; `the_link_page_adds_up`;
  `an_older_save_loads_without_the_link_page`; the cap with every list full; `buf breaking`.
- **Contract PR:** yes. **Package:** no. **PLACEHOLDERs, asks:** none. **Risk:** telling by absence: a count that
  stops, a list that is short.

### `link6` — the Ledger's sums and warnings

- **Branch:** `feat/verifier-link6`. Run 6; lands last of the three.
- **Lenses:** does any sentence say what the seat does not know; no dry run.
- **Owns:** `crates/verifier`, whole, and the callers that hand it its input, as `voice6` lists them, less
  `crates/gateway`.
- **Builds:** `W0734` to `W0737`, over the spars and pairings `link2a` put in `Scope`: what each pairing can still
  carry, whom home reaches, what a row ends.
- **Acceptance:** one case a code; `the_ledger_never_guesses_what_a_push_will_say`;
  `a_pairing_that_ended_is_known_in_the_lull`; `the_verifier_never_ranks` still holds.
- **Contract PR:** yes, for the report goldens. **Bumps:** verifier. **Package:** no. **PLACEHOLDERs, asks:** none.

### `link7` — `crates/operator`, `doctrine.proto` and `library/`: Easy

- **Branch:** `feat/operator-link7`. Run 7.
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

- **Branch:** `feat/client-link8`. Run 8.
- **Lenses:** the decoder of the new answers; does any drawing say more than was sent.
- **Owns:** as `voice7`.
- **Builds:**
  - **The spar:** tall, narrow, frosted. A lit one of the player's has frost that creeps with its notches. A
    stranger's has one look, always.
  - **The thread:** a thin pale line between the player's own two ends, only while a word goes, lit four steps a byte.
    No line is ever drawn for a stranger. To an end that does not answer it stands still, whatever the reason.
  - **The word:** its English under the thread, and in the feed. From an end in doubt the tick is cracked.
  - **A link sighting:** its squares with a hard edge, where a heard patch is a wash, and its age.
  - **The commander:** what it sees and home does not know is drawn live, with the word that carries it ticking.
  - **Sound:** one tick a notch, like a fingernail on glass, for the player's own words alone, and quiet when several
    go at once. A dull one for a word that went unsaid.
  - **The editor:** the say list with its two switches, the sixteen names, the press and what it will do here, notches
    as words and time, and that the larger kept-back figure holds for both ends. The recap's link page.
  - It counts nothing: notches, seconds and squares are fields it is sent.
- **Acceptance:** `a_word_in_doubt_has_a_cracked_tick`; `a_strangers_spar_is_drawn_one_way`; `client_check.gd`'s
  `_check_the_link` and `_check_the_link_list`; `tests/no_arithmetic.rs`; the watch check by hand; two shots.
- **Contract PR:** yes, for the shots and the client's list. **Package:** yes. **PLACEHOLDERs** — owner, at S4's
  close: colours, times and loudness. **Asks:** none. **Risk:** a tick a second for a whole Push wears. It is mixed
  under everything, and the watch check listens for it.

## 10. The riskiest lanes

**`link2a` and `link2b`.** Two of these would look like success:

1. **It tells by silence.** A count, a list or a line that differs when an end is dark rather than gone. That is why
   each side's belief is a row of its own and everything reads it. The test drives the same Push three ways, dark,
   severed and fallen, and compares what the seat is sent up to the Lull: the sim's half in `link2b`, as bytes in
   `link5`.
2. **Home and the count part.** Home is worked out in one place, by who speaks for the seat, and the pairing names a
   spar. If the two disagree for one tick as the core falls, an end is paired with nowhere. So the fall, the change of
   speaker and the end of pairings are settled in one pass, and a restore refuses a save where they differ.
3. **How news came is lost in a merge,** and a word becomes a rumour or a rumour a word. `voice2a`'s test of every
   merge, cut and join runs again with all four ways.

Next is `link3`, where a rumour must not leave as a fact, and which is the largest.

## 11. The proto

Checked in `voice2a`'s tree, and against what `m8-plan-voices.md` section 6 still takes. All additive. Nothing held is
discharged, so no `ignore_only` block is needed: `voice6` deletes the last.

| Lane | Message | Number | State |
|---|---|---|---|
| `link1` | `Licence.LINK_SPAR` | 10 | free |
| `link1` | `Structures`: `link_spar`, `link_spar_build_ms`, `link_spar_home_draw_kw` | 27 to 29 | free after `voice3` |
| `link2a` | `PressRow.Kind.PAIR` | 7 | free |
| `link2a` | `TamperRow.Act.SEVER`; `Tamper.sever_ms` | 3; 3 | free |
| `link2a` | `InterfaceTimes.press_pair_ms` | 22 | free after `voice3` |
| `link2a` | `RulesTable.link`: the notches and the second; `link2b` adds the defaults, the shares and times, and `link3` its rooms | 34 | free |
| `link2b` | `InterfaceRow.set_link_say` | 15 | free after `voice3` |
| `link2b` | `InterfaceTimes.set_link_say_ms` | 23 | free after `voice3` |
| `link2b` | `Options.link` | 3 | free; 2 is reserved |
| `link2b` | `BroadcastStep`: `way`; the payload `not_yet` | 6; 7 | free after `voice5` |
| `link2b` | `go_code_heard`'s message: *Go* or *Not yet*, unset reading *Go* | the next in `voice5`'s message | |
| `link3` | `Condition.told_near` | 114 | free, beside the held 110 to 112 |
| `link5` | `ViewEntity.pairing`: notches left and spent, words and seconds left, home or not | 48 | free after `voice6` |
| `link5` | `GetViewResponse`: `told`, the link's sightings; `words`, the Push's words | 12, 13 | free after `voice4` |
| `link5` | `RememberedContact.vouched` | 15 | free after `voice6` |
| `link5` | `GetRecapResponse.link` | 18 | free after `voice4` |
| `link5` | `GetBriefingResponse.pairings` | 21 | free |
| `link7` | `StewardPlay`: two plays | 20, 21 | free after `voice8` |

**Left alone:** `Condition` 110, held as `link_up`. A seat is never told whether a link is up, so that name should
never be filled (**decided**), and `link3` makes its comment say so. `Playbook` 8, for M9's book. The held rows of the
code, but for `08`.

## 12. What goes wrong, and what then

| Case | What happens |
|---|---|
| Two seats, and so one stranger | Every word says *first stranger's*. The second's words are never sent, and a restore of a two-seat match refuses them |
| A seat is out of the match | Words about it stop. Sightings of it are struck with its looks |
| The commander presses `PAIR` and the core falls on the way | It presses at the Stake that is now home, and pairs the key there if it is commissioned and has a spar, or fails `KeyNotPaired` elsewhere. Nothing is paired with a spar that is gone |
| A spar is queued at home and is not finished when the press comes | `NoSpar`, and the step fails by its own rule. `W0730` warned |
| Two commanders sever and pair at once | Steps run in seat order, on one tick. Either way one row results |
| A forward Stake is joined home by a cable | Its end falls silent and keeps its notches. Words that waited are dropped, and not counted as unsaid: home knows |
| Every end has news when the home spar is hit | Nothing bunches: each pairing has its own pace |

## 13. What the next steps get

**Step D** (the flying scout): nothing of the link; its looks reach an end as any unit's do. Its lanes can run beside
`link7` and `link8`.

**M9:** row C, `19`, `71`, `72`, `76`, `77` and the four static words, each already typed and refused by one line; a
check number that holds against a false report; each end's count of words sent, which `link2b` already keeps.

**S5:** with every word, its end and the running count, which is what a blind notch needs; row D; a table that takes a
second commander as one more far end.

## 14. The owner's part

### 14.1 Three questions

The lanes are built on each recommendation, and none waits. A no takes out one arm in `link0` and its uses.

**1. May one held word be filled now, so that home can pass on who spoke?** A word never names its speaker, so home
cannot tell your commander that *B4* is under attack: it would say that home is. `08` to `0F` are held for relays,
"by way of" and its kin, and home already is a relay.

- **(Recommended) Fill `08`: "from my Stake at…" and a square,** in front of an *I am* or a bearing. Three bytes, 12
  seconds. Your commander hears that B4 is under attack, and a handler can act on it. Such a sentence has no room for
  an age, so home passes it on only while it is under a beat old. Seven words stay held. *Downside:* you ruled that row
  held until there are relays, and this spends one early.
- **Leave it held.** Home passes on only go-codes and what has a square. *Downside:* the thing you would most want
  your commander to hear cannot be said to it. It learns of a far Stake's trouble only at a Stake or by sight.

**2. May `02` mean "still there"?** You ruled it as "…at the same place as my last sentence". Used so, it saves nothing:
with its word it costs two bytes, as the square would.

- **(Recommended) Yes: what I last told of is still there.** One byte for two, and the map shows it fresh again.
  *Downside:* it is not quite what you ruled.
- **No.** `02` stays in the list as written and no end sends it in M8. *Downside:* a raid that stays put costs its full
  sentence each time.

**3. May `15` be a warning, "I may go dark soon"?** You ruled it as "going dark: my heat is failing". The light goes in
one tick, a word takes four seconds, and a dark end is quiet. So it cannot be said as it happens.

- **(Recommended) Yes:** said once when power runs short and this Stake would be the first to go, until power
  recovers. *Downside:* it may be said and nothing goes dark.
- **No.** It stays in the list and is never sent in M8. *Downside:* a Stake never says why it fell silent, until it is
  lit again.

### 14.2 Told, not asked

The owner can veto each.

- **Your commander's conditions on your own far Stakes will wait for news.** Item 351 (2) already rules it: in a Push a
  condition reads what the commander sees and was last told. Those on your own Stakes were missed and still read the
  truth from anywhere. `link4` mends it. Old books will react later, or not at all where nothing carries the news, and
  the pull request names each recorded match that changes. `$` and `kW` stay live (item 383 (14)).
- ***Not yet 4* takes back *Go 4*,** and a rule can wait for either. It does not hold a raid that also launches on a
  clock, and the Ledger says so.
- **The key is paired at home before any Stake is.** That is one press more than the design names. After it, the key
  refills any Stake without going home.
- **After a tally the sightings still follow,** so a Stake with both voices may say a thing twice. Only the player can
  know whether the radio is to be trusted, and can switch the row off.
- **A severing that no scan found shows in the Lull as "not paired",** with no cause and no time. You may work out why.
- **Step C is some 11,000 lines in the sim,** and not the 2,000 to 3,000 the milestone's plan guessed (section 1.1).

## 15. The choices made here, and what in `signals.md` is wrong or stale

| Point | Choice, and why |
|---|---|
| Home is the Stake that speaks for the seat | The design says "the home spar" and not which. This needs no choice and survives the core |
| The key is paired first | "The same instant and the same room": the matched stock is cut at home |
| No word leaves unless both ends are lit | Otherwise a brownout at home empties every forward end for nothing |
| Nobody is told that an end is silent | It would be a free word, and would leave M9's check-in nothing to do |
| Each side's belief is kept apart from the pairing | Otherwise a row that is gone tells, at once, what nobody was told |
| *Not yet* takes a *Go* back | The design gives the word and no use |
| A sighting in a table of its own, as a square and a bearing | A look names a machine, and a word does not. The square costs a byte and a patch 32 |
| A bearing only for what the speaker itself sees | It is measured from the speaker, and its group sees farther |
| An end never says what it only heard by radio, and home never passes on a doubt | A rumour would come out as a fact |
| A letter for a code, in both voices | `voice5` has A to P. On screen a code is its number and its name |
| Severing does not show in the House's log | The log reads rotes. A scan finds it |
| 64 bytes are shared by both ends | The design counts "a pairing", and a notch has one twin |

**Wrong or stale in `signals.md`:**

- **Home cannot pass on an *I am* or a bearing** without misnaming the speaker (question 1). Its worked sentence for
  passing a scout's news uses a square, which is the one form that works.
- **`71`, `72` and `77` have no cause before M9.**
- **`02` saves nothing as an address** (question 2), and **`15` cannot be said as the light goes** (question 3).
- **`1F` helps nobody much:** both ends see the count. And said as written, when only the kept-back notches are left, it
  would have to spend them. It is off by default and goes while it still fits.
- **`73` says "strangers' voices",** and a set cannot always tell its own from a stranger's.
- **For a commander that has moved, the one-byte form is the longer one:** three bytes with its `01`, against two.
- **Bearings do not say whose.** With three seats, `9A` tells home of raiders and not of which stranger.
- **Names:** "spar" is also the spec's lore name for the Radio Mast, "link" is also `holdfast.md`'s word for trust in
  force, and "tally" the recap's. Here they are "Link spar", "the link" and "vouched for" wherever a player reads.

Put right with this plan: `signals.md`'s appendix C, where a slot fixed by a set's id, a coverage bit a pair and a step
for each end were stale, and its note that check-ins wait for M9; `m8-plan.md`'s list of M9's words and its sizes; and
the warnings' numbers in `m8-plan-voices.md`. `Medium`'s comment in `picture.rs` says that M9 adds the link, and
`link2b` mends it.
