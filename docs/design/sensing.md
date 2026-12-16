<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Sensing: what a machine sees, what a Stake knows, what a seat is told

This is the design of S4's seventh milestone, M7 (`s4-plan.md` section 8.9). It settles what the
owner's answers of 2026-12-14 (`decisions-log.md` item 337) left undefined, before M7's first lane.
Nothing here is built. The labels are `study.md`'s: **ruled** (the owner's answer, in item 337
unless another is named), **decided** (the main session's, which the owner can veto), and **asked**
(the owner's to answer; section 9). Durations, heights and rooms are `PLACEHOLDER` rows for the lane
that builds them, and none is tuned while balance is paused (item 227, point 35). The AI reviews of
this note are not independent review.

## 1. The rule in three sentences

1. **A machine acts on what it sees itself.**
2. **A Stake knows what its own ground, guns and buildings see, what the Stakes joined to it by
   whole cable know, and what a unit that comes to it tells it.**
3. **A seat knows what its core's Stakes know.**

So news moves in two ways only: along whole cable, or on foot. Radio (M8) will be the third, and
what it carries is unconfirmed. Today every sensor a seat owns fills one picture at once, through
hills and walls (`crates/sim/src/sight.rs`'s `RadiusOnly`, `World::seen_by`).

Ruled: that a gun needs its own sight, that the Stakes cabled to the core report, and that a unit
reports when it gets back. Decided, as the owner's answers read (item 337 (8)): that every other
machine and unit acts on its own sight, and that a group of Stakes cut off from the core keeps a
picture of its own.

**What radio is for after this.** Everything that is neither cabled nor home: a raid's calls from the
field, a forward Stake no cable reaches, orders heard by what moves. M7 leaves all of it to M8.

## 2. Seeing: line of sight

*Ruled: ground and walls block sight, read over the top of each column; units and other structures
do not. The form is decided.*

- **Every sensor is held to it**: a Stake's sphere, each gun, building and unit. The core's own gun
  looks from the key-core, as far as it reaches.
- **The test.** A sensor has an eye height and a target a top height, whole voxels above the column
  it stands on, one rules row a kind. The line between them is walked column by column in integers,
  and the target is hidden where a column's top stands above the line. The two end columns never
  block. The line is always walked from the same end of the pair, so what sees is seen on equal
  heights. A column is read as solid up to its top, so an overhang hides what is behind it.
- **A gun's eye clears a low wall.** Every gun's eye stands above the lowest wall the game builds (two
  voxels), so a seat can still fire over its own parapet; a higher wall blinds the gun behind it.
  The Ledger warns where a wall or a gun ordered this round would blind one of the seat's own.
- **A radius still bounds sight**, asked first, so a target out of range costs nothing more. The Sensor
  Spire's pulse asks the radius alone (ruled).
- **One function.** The walk over a seat's sensors is written out several times today (`sight.rs`,
  `combat.rs`, `tamper.rs`, `survey.rs`, the gateway's `host.rs`, the bench). They become one before
  the model changes, in a lane that moves no chain.
- **What it costs is measured first** (section 8). A still sensor's view changes only with the ground,
  so its visible columns can be kept and worked out again when a chunk in its radius is marked; that
  is the first thing to try if pairs cost too much.

## 3. Who knows what

### 3.1 The group

*Ruled: any Stake cabled to the core reports, whatever its grade. The rest is decided.*

- **A group is Stakes of one seat joined by whole cable, of any grade, dark ones included.** It is
  not the network: the network (`holdfast.md` section 8) joins only Stakes on the roll and carries
  marks and trust; a group carries what its seat is told. Both are worked out from the same cables,
  and neither is saved. Cable needs no power, as today.
- **The core's group holds the seat's picture.** Any other group holds its own.
- **A join merges two pictures. A cut leaves each side with what it knew**, and the two part from
  there. In one tick, units report to the groups as they stood at the last tick's end, then cuts copy
  and joins merge, as the tick's phases run today. A group's name in the table is its lowest Stake,
  and the rows move with it when that changes.
- **When the core falls** its group has no head. *Asked (section 9, question 1).*
- **A Stake that stands alone is a group of one.** A forward Stake often is, since cable is laid only
  inside a Build holding. Its guns and defenders work as ever; its seat hears of it when a unit
  walks in, or when a run of cabled Stakes reaches it.

### 3.2 What a unit carries

*Ruled: a unit reports when it reaches a connected Stake, with the sighting's age, and one that
falls first reports nothing. The rest is decided.*

- **Away from its seat's Stakes, a unit keeps its own list** of the contacts it has seen: what, whose,
  where and when. It keeps too which cells of ground (16 columns square) it has looked over, and
  when. On its report the group is told those cells as they then stand, a little more than it saw.
- **It reports on coming to a standing Stake of its seat**, at once and whole, to that Stake's group,
  and takes in what the group knows as it leaves: its target first, then the freshest looks, as many
  as its room holds. What it was handed keeps its word, confirmed or not.
  **Coming to a Stake** is standing in its ground or as near as its pickets walk (their ring is six
  voxels outside, and a picket stops up to two short), measured on the map whatever the heights. So
  a picket warns as it sees.
- **Units do not pass lists to each other** when they meet in the field.
- **A party moves as one and fires each for itself.** Units launched as one force, and the defenders of
  one Stake, share what any of them sees now for moving, following and fleeing. Each fires only on
  what it sees itself (ruled). Their lists stay their own, so a party that loses its scout loses the
  scout's list.
- **An order brings what it names.** When the commander sets a target at a Stake, the Stake learns that
  contact, its place and its age, so a forward Attack Stake knows what it is to attack.
- **The settlement empties nothing.** A unit still out at the Lull has not reported. The briefing says
  how many have not and since when, never what they saw.

### 3.3 The picture's form

*Decided, but for one line.* One table holds every report, in place of today's sighting table: who
holds it (a group or a unit), the contact, its owner, kind and blueprint, where, the tick it was
seen, the tick this holder was told, and whether it is unconfirmed.

- **The fresher look wins**, by the tick it was seen, so a late report never replaces a newer one.
  Today's table writes over a row without comparing, which is right only while every look is now.
- **Unconfirmed** (ruled for Stakes below Vouched; by `study.md` section 3.7 for a Stake in doubt): a
  look only such a Stake had is unconfirmed to every other Stake and to the seat. It is shown as
  such, and no gun fires on it alone. It is no bar to a mandate: defenders still go out, scouts
  still look again, a raid may still be sent, or a raw Stake could not defend itself. What a unit saw
  itself is confirmed, whatever the grade of the Stake it comes to. The last trusted look at a
  contact is kept beside a newer unconfirmed one, so a doubtful word never takes away a trusted one
  (as item 342 (4) decided for marks).
- **Seen gone.** Today only a Survey scout forgets a contact, a minute or more after it was seen (kept
  at S2's demo, item 152 (1), point 6). *Asked (question 6).* Either way, forgetting keeps the tick the
  place was seen clear, so an older look that arrives later does not bring the contact back.
- **Room.** Each holder has a room of its own, and only its own oldest rows make way in it: the core's
  group today's full room, each other group and each unit a smaller one, stated. Every room is
  hashed, saved, and counted when it makes way. One pool a seat would throw out a scout's
  unreported rows first. A seat's most today is 263 rows with one holder; section 8's first lane
  measures it with many.

## 4. What acts on what

*Decided, but for the rows marked.*

| Who | Reads |
|---|---|
| A direct-fire gun choosing what to fire on, arming, its challenges and their proof | its own eyes (ruled) |
| A mortar | its own eyes, and marked contacts in its range it cannot see (ruled) |
| A card that marks | its own eyes, as today |
| A raider, or any unit, firing or firing back | its own eyes |
| A unit fleeing, following, or choosing whom to chase | its party's eyes |
| Attack: whether to launch, at what, by which way, and whether that way is closed | its Stake's group's picture, as the force leaves |
| Attack in the field: the weak point, lost, gone, retarget, whether the way is closed and where to breach | the party's eyes and the ground it has learnt, then what it left with |
| Defend: a warning, sending guards, a picket | its Stake's group's picture; once out, the party's eyes |
| Survey: which contacts and which ground to look at again | its Stake's group's picture as it leaves; once out, what it carries, the cells it has covered included |
| Build and Mine crews: whom they flee | in their Stake's ground, its group's picture; away from it, their own eyes; seam safety, the group's picture |
| A playbook's conditions, guards, `most_threatened`, `SAFEST`, `AVOID_KNOWN_THREATS` | *asked* (question 2) |
| The commander walking to a Stake it is to work on | the Stake's place as last told; never its true place where the seat has none |
| A hand seen at a Stake | section 6 |
| The player's map, briefing, Steward, the Ledger's warnings, Easy | the seat's picture |

Consequences worth saying:

- **A Survey trip is there and back.** A scout comes home with time to spare, or when its list is
  done. "Fits before the Lull" counts the walk home, and a contact's age
  runs from when it was seen, not told.
- **A scout that falls refreshes nothing.** The owner accepted losing scouts to refresh a core's
  sighting (item 173 (2)), on a game where the look was told at once. Scouts now look from as far as
  they see, 28 voxels against the core gun's 24, where the ground allows. Told, since it touches
  that ruling's reason and not the ruling.
- **The shipped rotes that fire a direct-fire gun on a mark** lose that use, but for a target the gun
  itself sees; they are rewritten in the lane that changes the guns.
- **The Ledger still reads the seat's picture** for a target too old to launch on (`E0418`, `W0709`),
  and says how old the look is. It adds a warning for a Stake that will not hear of its target.

### 4.1 Marks, and the mortar

*Ruled: the mortar may fire on a marked contact in range that it cannot see. The rest is decided.*

- **A mark names a place.** While the machine that marked it still sees the contact, the mark moves
  with it; once it does not, the mark stays where the contact was last seen until it lapses, and the
  mortar fires on that place. Today it fires at the unit's true position.
- **A structure or a Stake may be marked too**, by a reading of its own in the cards' vocabulary. A
  mortar sees 12 voxels and reaches 40, so without it nothing that stands still could be shelled
  from afar.
- **Only a machine at a Stake on the network marks.** A raid in the field marks nothing until radio.
- **A breach stays the Attack writ's order to its own Stake's mortars** (item 302 (3)), and they shell
  the wall where their group knows it to stand. A wall the group has never seen is not shelled. A
  force carries a charge from the start where its Stake knows the way is closed; one that meets a
  wall nobody knew of goes home and says so. Today the Stake buys a charge for a raider already in
  the field, which is an order by no wire. So some breaches now wait for a second raid, or for radio.
- **The seat's own Keybearer is spared as now**, by its true place, seen or not (items 300 and 301).
- **Other friends.** Clear line and clear blast spare the friends the gun sees, and the seat's own
  buildings. The kin line's second step, **kin on the network**, adds the rest: a tagged unit's place
  is passed on by any Stake on the roll that sees it. Until a seat holds it, a mortar firing on a
  mark may hit its own raiders, and the Ledger says so.

## 5. The ground

*Ruled: terrain is known, ground never seen is dimmed, craters and walls show as last seen, and a
unit walks on what its seat knows and plans again when it meets what it did not expect. The form is
decided.*

- **A seat's ground is the generated map and what it has been told since**, kept as the difference:
  for each column that changed unseen, what the seat last knew; and one bit a column for whether the
  seat has ever seen it (18 KB a seat). A whole second copy of the walking graph would be 33 MB.
- **One ground a seat, and one exception.** A group cut off from the core walks on the seat's ground
  and on what its own machines have seen, held as a list of clusters read as they truly are, as a
  unit's is. It does not lose what the seat learns later. Holding a
  ground for every group would cost a graph each, so the exception is taken and said here.
- **The walk reads the true graph, patched where the seat is wrong**: the clusters that hold such a
  column and their neighbours, whose edges and crossings change with them. A patched walk does not
  use the true graph's shortcut for "no way at all". Before a unit takes itself for shut in, it learns
  the cluster it stands in and those around it as they truly are, and asks once more; after that it
  asks when its seat's ground changes.
- **A unit that meets what it did not expect plans again.** It learns, as they truly are, every cluster
  holding a column its refused step read, for the rest of its trip, and reports them when it comes
  in. Each refusal teaches it at least one more of the map's 144 clusters, so it cannot be turned
  back for ever. A cluster is 32 voxels square, so it learns a little more than it saw.
- **The fog price** (3/2) is put on columns the seat has never seen, in choosing a route and in the
  estimate. It steers; nobody walks slower. Today only the estimate can carry it, and nothing asks
  it to.
- **Rule A** (item 226 (5)): "nearest" is the soonest walk, over the ground the seat knows, to a place
  it knows of. The sim, `resolve_refs` and `estimate_route` answer alike.
- **Vents, seams, reach and travel times** answer from the seat's ground, not the live world, and so
  does a step that finds no path: a vent an enemy buried unseen still shows as open until somebody
  looks. A refusal says that the seat *knows of* no way, never that there is none.
- **The room** for the differences is stated. Past it, the oldest column is dimmed as never seen. A
  column never seen, or whose entry made way, is read as the generated map has it, on the walk and in
  the estimate too, so neither quietly shows the truth.
- **The fallback** if the tick or the repath budget breaks: units walk the true ground, as today, and
  only what is shown and estimated uses the seat's.

## 6. What M5 and M6 called "seen"

*Decided.* Each is re-pointed in the pull request that moves the chains, and named there.

- **A hand at work** puts a Stake in doubt when the Stake's group is told: at once where its own
  sensors see the hand, and when a unit that saw it reports. A report of a hand from before the
  Stake's last scan makes no new mark. Ground or a wall can hide the hand, so a strip can go unseen,
  which M6 was waiting for (item 341 (1)).
- **A challenge** is the gun's own, and so is the proof it pays.
- **The Proving House's log, countersigns and witnesses** do not change: a witness is a Stake on the
  network, not in the group.
- **A cut cable** is told by item 288's rule, with the seat's picture for "its seat sees the column".
  The crew that mends it walks the run and looks, and while the cut is unseen the wait reason names no
  column (left to this milestone by item 290 (4)).
- **The Sensor Spire.** Its pulse tells its own Stake's group. Its licence is earned by losing a beacon
  or a licensed building to a unit the seat had no word of within memory: neither the lost thing's
  group nor the seat had been told. A scout that saw the raid and had not come home was no warning.

## 7. What is shown and told

- **Every line keeps two times**: when a thing was seen and when the seat was told. The recap is
  ordered by the telling and says both where they differ ("reported at 5:10: a raid at B3 at 3:40").
  This replaces items 279 and 289, under which a seat is told at once what any of its sensors covered.
- **Units and groups carry news as well as contacts**: a hand seen, a cut, a thing lost. The list of
  kinds is closed and its room stated. Each becomes a feed line when the seat is told.
- **What was never told is not in the recap**, and the recap does not say that something is missing. The
  briefing does say how many units are still out, on purpose: you know whom you sent.
- **The Push view is held** (item 337 (7)): whether the screen shows, during a Push, what units see and
  have not reported, and with it what is shown then of the seat's own units and cut-off Stakes. Until
  the owner answers, the gateway sends only what has been told. That is a holding state and not the
  answer, and `v0.4.0-m7` is not tagged before it.
- **A match with no fog, a seat eliminated and a match that has ended** lift what the viewer is shown,
  as now, and change nothing a machine knows.
- **Easy and the doctrines** read the seat's picture through the same calls as a player. In the first
  rounds it may be empty, so each shipped doctrine holds a card that sends scouts out early and
  brings them home. They need this to play at all; it is not tuning.

## 8. How it is built

*Decided; it replaces the provisional lanes of `s4-plan.md` section 8.9.*

| Lane | What | Moves chains | Reviews |
|---|---|---|---|
| `sight0` | the one sight function, and benches: lines of sight at the worst load, patched walks with many units, reports with many holders. The rooms and fallbacks are set from its figures | no | two |
| `sense0` | the contract: eye and top heights, a report's two times and its unconfirmed flag, carried news, marks as places and on structures, kin on the network | the rules hash | two |
| `sense1a` | the sim: line of sight, and every machine on its own eyes or its party's | yes | two |
| `sense1b` | the sim: groups, reports, what a unit carries, marks as places, the scouts' routing (item 227, point 32) | yes | two |
| `sense1c` | the sim: a seat's ground, walking by it, and rule A | yes | two |
| `sense1d` | the sim: the Sensor Spire, its pulse and its licence | yes | two |
| `sense2` | the gateway: the fog filter, briefing, recap, estimates and names from the seat's picture | no | two |
| `sense2a` | the Ledger: ages, a Stake that will not hear of its target, a mortar's friends, a blinded gun | report goldens | two |
| `sense3` | the operator: scouts sent and brought home, reads of the new picture, the Spire as a play | nightly | two |
| `sense4` | the client: dimmed ground, last-seen marks with ages, unconfirmed contacts. Waits for the Push view | no | two |
| `sense5` | gunfire heard, if question 5 says so; may slip to M8 | yes | two |

`sense1a` to `sense1c` land in that order, each playable: until `sense1b` a machine has its own eyes
and the seat's picture still fills at once. Each explains its own chains. A sealed replay blessed
again is no longer the original match's, and the pull request says so.

**Gates.** The tick's bars are a p99 of 25 ms and a mean of 12.5 ms. Certified with raids: about 12.1
and 4.8 ms (item 225). The heavier load since M5 read 15.4 and 6.2 ms, uncertified, and the room is
counted from that: about 9 ms of p99 and 6 ms of mean. The repath's bar is 5 ms and the estimate's
1 ms, certified at 0.91 and 0.49 ms.

**Text that changes with it**, each in the lane that makes it false: `targeting.md` ("Nearest", and
what reads the live world), `study.md` sections 3.4 and 3.7, `holdfast.md` sections 8, 11 and 18, the
spec's passages on reach and on what conditions read, and the comments that state "no line of sight"
as a rule (`rules.proto`, `rules.rs`, `survey.rs`).

## 9. Asked of the owner

1. **When your core falls, which Stakes speak for your seat?** Recommended: your oldest standing Stake
   and those cabled to it. You then know what they knew, which may be little. The other way: none
   does, and you know only what your commander was last told and sees.
2. **In a Push, what does a condition in your playbook read?** Recommended: what your commander sees,
   and what it was last told at a Stake. The cost: "if an enemy nears B3, go home" stays silent until
   the commander hears of it. The other way: the seat's whole picture from anywhere, as today, which
   is simpler, and the one thing in the game that still hears everything at once.
3. **In a Lull, do you know what your commander has seen, if it is still in the field?** Recommended:
   yes, since it is the commander who writes the orders. It is an exception to "when they get back".
   The other way: its look waits like any unit's.
4. **In a Lull, do you always know your own?** Recommended: yes. The Ledger's roll shows your Stakes,
   machines and units, where they stand and in what state; only enemies and ground are as reported.
   The other way: your own distant units and cut-off Stakes are as last heard from.
5. **Is gunfire heard beyond sight?** (held since item 289 (6).) Recommended: yes, in a last lane that may
   slip to M8. A machine hears that a gun fired some way off and roughly where, never what or whose;
   it is told like any report, is unconfirmed, and nothing fires on it. The other way: what is not
   seen is not known.
6. **May any machine that sees an old contact's place empty strike it off?** (changes item 152 (1),
   point 6.) Recommended: yes: a Stake or a building at once, a unit after a minute, so that one that
   steps behind a ridge stays on the map with its age. The other way: only a Survey scout does, as
   now.

The Push view stays held beside them (section 7), to be brought back with both ways playing.
