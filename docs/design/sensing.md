<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Sensing: what a machine sees, what a Stake knows, what a seat is told

This is the design of S4's seventh milestone, M7 (`s4-plan.md` section 8.9), and it is **built**, but for
gunfire heard (`sense5`), which M8 takes: 3.6 is its first part. It settles what the owner's answers of 2026-12-14
(`decisions-log.md` item 337) left undefined; it was written before M7's first lane and kept true by
each lane since, and section 8's table names what built each part.
The labels are `study.md`'s: **ruled** (the owner's answer, in item 337 unless another is named),
**decided** (the main session's, which the owner can veto), and **asked** (the owner's to answer; section
9's six were all answered as recommended on 2026-12-17, item 351). Durations, heights and rooms are
`PLACEHOLDER` rows for the lane that builds them, and none is tuned while balance is paused (item 227, point
35). The AI reviews of this note are not independent review.

## 1. The rule in three sentences

1. **A machine acts on what it sees itself.**
2. **A Stake knows what its own ground, guns and buildings see, what the Stakes joined to it by
   whole cable know, and what a unit that comes to it tells it.**
3. **A seat knows what its core's Stakes know.** Three exceptions are ruled (item 351): when the
   core falls, the Stakes that speak for the seat (section 3.1); and in a Lull, what its commander
   has seen and all of its own (section 3.2).

So news moves in two ways only: along whole cable, or on foot. Radio (M8) will be the third, and
what it carries is unconfirmed. Until `sense1b` every sensor a seat owns fills one picture at once
(`World::seen_by`), each seeing only along its lines since `sense1a` (item 353); and from its part two a gun, a raider
and a challenge choose by their own eyes, and a party that has gone out follows by its own (item 354).

Ruled: that a gun needs its own sight, that the Stakes cabled to the core report, and that a unit
reports when it gets back, but for the commander, whose look the seat knows in a Lull (question
3; item 351). Decided, as the owner's answers read (item 337 (8)): that every other machine and
unit acts on its own sight, and that a group of Stakes cut off from the core keeps a picture of
its own.

**What radio is for after this.** Everything that is neither cabled nor home: a raid's calls from the
field, a forward Stake no cable reaches, orders heard by what moves. M7 leaves all of it to M8. The
owner's direction for it is in decisions-log item 359 (2), not yet a ruling.

## 2. Seeing: line of sight

*Ruled: ground and walls block sight, read over the top of each column; units and other structures
do not. The form is decided.*

- **Every sensor is held to it**: a Stake's sphere, each gun, building and unit. The core's own gun
  looks from the key-core, as far as it reaches.
- **The test.** A sensor has an eye height and a target a top height, whole voxels above the column
  it stands on, one rules row a kind. The line between them is walked column by column in integers,
  and the target is hidden where a column's top stands above the line. The two end columns never
  block. The line is worked out exactly, so it is the same from both ends: what sees is seen, on equal
  heights. A column is read as solid up to its top, so an overhang hides what is behind it.
- **A gun's eye clears a low wall.** Every gun's eye stands above the lowest wall the game builds (two
  voxels), so a seat can still fire over its own parapet; a higher wall blinds the gun behind it.
  "Every gun" is every gun structure and a Stake's core; a raider sees as a unit (decided, item
  352). A low wall still casts a shadow: over flat ground, with an eye of 3 and a top of 1, a wall
  `k` columns from a gun hides what stands `k + 1` to `2k` columns away, so a parapet beside the
  gun hides only what stands against it.
  The Ledger warns where a wall or a gun ordered this round may blind one of the seat's own (`W0723`,
  built in `sense2a`): where a wall's top stands at the gun's eye or above it, within the gun's sight.
  A wall this round orders is read with every gun of the seat's, and a gun this round raises with the
  walls it orders too and with those already ordered. A gun raised on a feature is read at the height
  the seat believes the feature stands at (built in `sense2b`).
- **A radius still bounds sight**, asked first, so a target out of range costs nothing more. The Sensor
  Spire's pulse asks the radius alone (ruled).
- **One function** asks it for a seat (`World::seen_by`, since `sight0`) and one for a sensor. Three
  places outside the tick ask the same line: the owned copy the fog filter reads, the frozen snapshot's
  threat sum, and the key by which the gateway sends changed ground again.
- **What it costs** (measured, item 348). Lines to things are walked as they are asked: on the busiest
  decision tick of the gate's heaviest load, 12,000 for sightings took 0.54 ms and 4,600 for guns 0.14.
  Lines to the ground are not: every column in every sensor's radius is 7 to 15 ms. So a sensor is
  asked only about ground that stands otherwise than its seat believes, and the seats take turns at it,
  each on its own tick between two decisions;
  and whether a seat has ever seen a cell (16 columns square) is one line, to its middle.
- **What hearing costs** (measured by M8's `ears0`, before anything hears; the sum is
  `docs/design/signals.md`'s, section 3, in `crates/sim/src/air.rs`). A sound asks a line only where
  ground between would change what is heard. At the most a match allows, 354 ears and a gun firing in
  every one of the map's 256 squares, one tick that asked for all of it would cost 6 ms, so shots are
  gathered into squares and the ears take turns over a round of ten ticks: 0.67 ms on the dearest, and 0.87
  with every line walked in full. The
  gate's heaviest round costs 0.04 ms there.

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
- **When the core falls** its group has no head, and the seat's oldest standing Stake and those
  cabled to it speak for the seat, and the seat knows what they knew. *Ruled (section 9, question
  1; item 351).*
- **A Stake that stands alone is a group of one.** A forward Stake often is, since cable is laid only
  inside a Build holding. Its guns and defenders work as ever; its seat hears of it when a unit
  walks in, or when a run of cabled Stakes reaches it. A raid of its own picks its target from what
  it has seen or been told, and the Ledger says so (`W0721`, section 4).

### 3.2 What a unit carries

*Ruled: a unit reports when it reaches a connected Stake, with the sighting's age, and one that
falls first reports nothing. The rest is decided.*

- **Away from its seat's Stakes, a unit keeps its own list** of the contacts it has seen: what, whose,
  where and when. It keeps too the cells of ground it has looked over and when, and the columns it has
  seen to stand otherwise than its seat believes, as it saw them.
- **It reports on coming to a standing Stake of its seat**, at once and whole, to that Stake's group
  and to the group of every other Stake of its seat whose ground it stands by, each once: it stands by
  them all. It counts as at its own home Stake wherever it stands by it, and otherwise at the nearest.
  It takes in what the group it is at knows as it leaves: its target first, then what stands (Stakes,
  buildings, wrecks) before what moves, the freshest first, as many as its room holds, so fresh looks
  of units never crowd a group's Stakes out of a unit's room. What it was handed keeps its word,
  confirmed or not. **When a Stake falls, the living units at it leave it as it falls**, with what
  its group knew, by the same rule.
  **Coming to a Stake** is standing in its ground or as near as its pickets walk (their ring is six
  voxels outside, and a picket stops up to two short), measured on the map whatever the heights. So
  a picket warns as it sees.
- **Units do not pass lists to each other** when they meet in the field.
- **A party moves as one and fires each for itself.** Units launched as one force, and the defenders of
  one Stake, share what any of them sees now for moving, following and fleeing. Each fires only on
  what it sees itself (ruled). Their lists stay their own, so a party that loses its scout loses the
  scout's list.
- **An order brings what it names.** When the commander sets a target at a Stake, the Stake learns that
  contact, its place and its age, so a forward Attack Stake knows what it is to attack. A commander is
  handed the contacts its sealed orders name before any other, and forgets them last (item 362).
- **Survey scouts bring their news home** (decided; built in `sense1b`). A scout out from its Stake
  walks home at once only with news that lets its Stake plan a raid at all: its group's first enemy
  Stake, while the group holds a look of none, or a contact the scout struck off itself that the
  group still holds. Anything else (another Stake, a building, a gun, a unit, a re-check) it tells on
  the walk home that only just fits before the Lull, so a scout does not walk home across the map for
  each Stake it finds and never get past its enemy's first ones. The Survey program that plans for a group's scouts
  weighs, beside the group's picture, what its scouts out carry and what they see now: a sighting a
  scout out holds a fresher look of is weighed at that look, and a gun a scout out sees is a known
  threat to all of them, so no scout is sent again for what another has just seen, or under a gun
  one of them sees. The group's picture itself is not written until the scout is home.
- **A scout's trip ends at home.** A list is priced from where the scout stands, through its
  sightings, and back to its Stake: it sets off when that walk, with its slack, no longer leaves time
  before the Lull, and a needed sighting goes into a list only where the walk home still fits and the
  span from the list's first needed look to its telling stays inside reach memory. A sighting no
  scout could walk to and home in time, or whose walk home from it alone is longer than reach memory,
  is dropped as out of reach, never silently stale. So a far contact is fresh at the Lull only through
  a Stake nearer to it whose cable runs home.
- **The settlement empties nothing.** A unit still out at the Lull has not reported. The briefing says
  how many have not and since when, never what they saw (built in `sense2-wire`: `units_out`, a row for
  each home Stake and kind of unit, by the tick the first of them left; the units that stand are
  counted, so no row tells of one that fell). Easy's memo of its round says the same of its scouts, how
  many and since when (built in `sense3-picture`); no player is shown it. In a Lull, two things are known at once,
  ruled (questions 3 and 4; item 351): what the commander has seen, still in the field or not, and
  the seat's own Stakes, machines and units, where they stand and in what state. Only enemies and
  ground are as reported. A commander standing by a Stake that no cable joins to the core also tells
  what that Stake's group knows, read on the spot (decided; built in `sense1b`), so a player brings an
  uncabled post's news home by walking the commander to it.

### 3.3 The picture's form

*Decided, but for one line.* One table holds every report, in place of the old sighting table: who
holds it (a group or a unit), the contact, its owner, kind and blueprint, where, the tick it was
seen, the tick this holder was told, and whether it is unconfirmed.

- **The fresher look wins**, by the tick it was seen, so a late report never replaces a newer one.
  The old table wrote over a row without comparing, which was right only while every look was of that tick.
- **Unconfirmed** (ruled for Stakes below Vouched; by `study.md` section 3.7 for a Stake in doubt): a
  look only such a Stake had is unconfirmed to every other Stake and to the seat. It is shown as
  such, and no gun fires on it alone. It is no bar to a mandate: defenders still go out, scouts
  still look again, a raid may still be sent, or a raw Stake could not defend itself. What a unit saw
  itself is confirmed, whatever the grade of the Stake it comes to. The last trusted look at a
  contact is kept beside a newer unconfirmed one, so a doubtful word never takes away a trusted one
  (as item 342 (4) decided for marks). Built in `sense1b2` (decided there): a look's word is set as it
  is taken, by the Stake its sensor belongs to (its grade in force and its doubt on that tick), and
  goes with it wherever it is told, reported or handed; it never changes afterwards, so a Stake vouched
  later is trusted for its later looks alone. The trusted look keeps its place and both its ticks. Each
  of the two is kept by the fresher-wins rule on its own, whatever order they come in; a trusted look
  no older than the unconfirmed one stands alone, and two of one tick are one trusted look. The Ledger
  warns of an Attack target the seat holds only unconfirmed looks of (`W0724`; M8's `rumour0`).
- **Seen gone.** *Ruled (question 6; item 351):* any machine that sees an old contact's place empty
  strikes it off, a Stake or a building at once and a unit after a minute. Built in `sense1b3-gone`
  (decided there): the minute is the age of the look, not a watch kept on the place, so a unit that has
  just stepped behind a ridge stays on the map with its age. A place is empty when the contact does not
  stand in its column as a thing a sensor notes: a ruin is nobody's, so a gun brought to ruin is gone,
  and so is a building whose place another has taken. A Stake below Vouched that sees a contact still
  standing where an older trusted look put it strikes nothing. Each machine strikes what it writes to,
  so a unit in the field strikes its own list, and its group hears of it when it reports. Machines look
  for this on decision ticks; an Attack force, which decides on every tick, strikes its Stake as it
  finds it gone (`reach1`, item 356 (2a)), each member that sees the place for itself.
  Forgetting keeps the tick it answers looks up to, so an older look that arrives later does not
  bring the contact back. A strike is always a machine's own eyes, so it is a trusted word (decided;
  built in `sense1b2`): a newer unconfirmed look stands beside it, and only a newer trusted look ends
  it. Each of a row's two looks is struck off by its own place: a scout that sees the doubtful place
  empty takes away the doubtful look and leaves the trusted one, which may still be true, and one that
  sees the trusted place empty takes away that one alone. The strike says which look it answers
  wherever it is told. A Stake or a building has one place, so its strike answers every look taken up
  to the strike, whenever that look arrives. A unit moves, and a place seen empty says nothing of where
  else it was seen since (decided; built in `sense1b3-gone`): its strike answers the look whose place
  was seen empty and any older one, and never a newer look another holder has of another place. An
  unconfirmed look of the strike's own tick is answered by it, whichever is told first.
- **Room.** Each holder has a room of its own, and only its own oldest rows make way in it: the core's
  group today's full room; any other group 160 rows for each Stake in it, up to the same; a unit 32.
  Every room is hashed, saved, and counted when it makes way. One pool a seat would throw out a
  scout's unreported rows first. `PLACEHOLDER` rows for `sense0`. Measured over one segment, with no
  Stake cabled to another (item 348), the most one Stake held was 130 and one unit 20; that leaves out
  what a unit is handed as it leaves and what is kept across rounds, and only six units were away at
  once, so `sense1b` measures them again on its own table.

### 3.4 A force whose Stake falls or takes another writ

*Decided for M8's `orders2` (the owner can veto), under the rule that an order reaches a machine by
hand or by wire and by nothing else (items 351 and 386 (7)).*

A raid used to be a part of its Stake's Attack writ, so it ended wherever it stood on the tick its Stake
fell or was given another writ. Nobody had told it. From here a raid that is out goes on.

- **The force record.** When an Attack Stake falls or is given another writ, a new Attack among them, the
  raiders of it that do not hear become a force of their own. A record holds what they left with: the raid
  as it stands, their orders, their avoid areas and the place of their Stake. The raiders that do hear are
  the Stake's as before: the ones in touch with its group, and, of a new writ, the ones at the staging point
  while the force gathers there, where a Stake gives its word (item 386 (7) keeps for the owner whether it
  can at a point out of its reach).
- **The force goes on by its record.** It fights, retreats, retargets, breaches and turns home as it
  would have, by what its own raiders see and know. Nothing new is launched from it, and no charge is
  bought for it. A raider that hears and leaves it is no loss: the share of the force whose fall sends the
  rest home is asked of the ones that go on.
- **A raider leaves the force when it hears**, one by one: where its Stake stands, when it is in touch with
  that Stake's group. It is then that Stake's unit, under the writ that holds now. A charge that a raider
  carries as it leaves is announced lost.
- **Its Stake fell.** Nobody at another Stake can tell a raider so but one that knows, and the seat knows
  what it lost. So a raider on its raid hears where it comes to a Stake that speaks for its seat, and one that
  is done with its raid hears at any standing Stake of its seat. It is that Stake's unit from there. A staging
  point tells nobody of a fall: no word comes there any more, so a force that gathers at one goes home to ask.
- **The way home.** A force on its way home, and a hurt raider of it that retreats, walks to where its Stake
  stood. Once one of the force sees that place with no Stake on it, the whole force turns to the Stake of its
  seat's that it walks to soonest, and to the next once it sees that one gone too. Here it is taken to know
  which of its seat's Stakes stand as it chooses, which is more than anybody told it. The plan said the
  nearest "that it knows of", and no machine keeps such a list.
- **What the Stake believes.** A Stake that was given another writ still takes itself to have the raiders it
  sent, as section 4.1 says: it fields nobody in their place, whether the new writ asks for raiders or for
  guards, until it hears that they fell or the Push closes.
- **A Stake sends one force at a time.** Under a new Attack it launches nothing while a force it sent is
  out, as far as it has heard. Nobody tells it that one is shut in, so it waits for that one too.
- **Until it is a Stake's again**, a raider of a fallen Stake draws its power from the nearest Stake of its
  seat's that stands, as every unit does whose Stake fell. That Stake does not count it towards the raiders
  its writ asks for, and gives it no orders. The Lull's briefing lists it under that Stake.
- **With no Stake left** the seat is out and its units disband, as before.
- **Room.** A record has a living raider, so the unit table's room bounds the records. The avoid areas a record
  holds count towards the room its seat has for them, so keeping them never fails.

### 3.5 A guard, a scout or a drone whose orders change while it is out

*Decided for M8's `orders3` (the owner can veto), under the rule of 3.4.*

Each of these goes by its Stake's settings as they stand now, wherever it is. From here it goes by the ones
it left with, until it hears.

- **One record for each set of orders.** A raid hears as one, and guards, scouts and drones hear one by one. So
  a Stake whose orders change twice may have units out by the first set and by the second. When a Stake's orders
  change, its units that do not hear, and that went by them until now, go on by a record of those orders. A unit
  that is on a record already stays on it. A record goes when its last unit has heard or fallen.
- **What opens one:** a visit that changes a setting such a unit goes by, another writ, or the Stake's fall. A
  visit that changes nothing it goes by opens none.
- **What it holds:** the writ, its rules of engagement and retreat threshold, the place of the Stake, and what
  the writ's own units read. For guards that is the engagement radius, pursue, escort and the protect list. For
  scouts it is the probe areas.
- **Guards on a record** choose their own quarry by it, from what they see themselves, and do not share the one
  that the Stake's other guards are after. They escort the commander only while one of them sees it.
- **Scouts on a record** share out its areas among themselves, by what they carry and what their Stake's group
  knows.
- **A drone on a record goes home and does nothing else.** Its work is its Stake's, and it is in touch anywhere
  in that Stake's sphere and as near as its pickets walk, so this reaches only one past that.
- **Who hears, and when.** While its Stake stands, a unit hears at any Stake of that one's group. Once the Stake
  has fallen, it hears at a Stake that speaks for its seat, which knows what the seat lost, or at the Stake it
  has turned to for home. It is that Stake's unit from there. The way home is 3.4's.
- **Where a hurt unit goes.** Each unit knows one refuge: the Stake with a repair drone, of the group it last
  stood with, that it walks to soonest. It retreats there, though the drone may have fallen since, and to its
  home where it knows of none. Where that group had no drone it keeps the refuge it knew, unless that was one of
  the same group's, which would know. It gives the refuge up once it sees no Stake there, or, for one that falls
  back to be mended, once it stands there and finds no drone. In touch, it goes by where its group's drones
  stand now.
- **The room** is one record for each unit at most, since each has one unit or more. The probe areas the records
  hold count towards their seat's room for lists: a visit that would pass it with them writes nothing and fails.

### 3.6 What is heard

*Decided for M8's `ears1` (the owner can veto), under the ruling that guns are heard and prove nothing
(`signals.md`; decisions-log item 396). The sum is `crates/sim/src/air.rs`'s. Survey reads a hearing from
`ears2`, below; what a player is shown of one is `ears3`'s, in section 7.*

- **A hearing is never confirmed, and names nobody.** It holds the squares the sound may have come from, of the
  256 the map is cut into, how well it was heard, when, and what it sounded like. It never says which gun, whose,
  or how many. Every gun sounds the same. Only guns firing sound: blasts, charges and building do not.
- **Who hears.** Every machine that is not powered down, and every standing Stake that is not dark. A dark
  Stake still sees, but listening needs power. A building has no ears. Of a holder's machines in one square, one
  listens for all of them, as the rest would hear the same.
- **A noise is a square that fires.** It is one noise until the square is silent for
  `sensing.gunfire_silence_ms`, or has fired for `sensing.gunfire_anew_ms`, after which it is a new one. So a
  long fight is news once a minute and not once a shot. Two machines that heard one noise know it for one.
- **Together they place it.** What two machines of one group heard of a noise becomes the squares that both
  allow. Nobody tells a player which noise two hearings are of; the game crosses them.
- **Each listens twice a second,** a tenth of the machines on each tick, for every sound since its last turn.
- **It moves as looks and news do** (3.2, 3.3). A Stake's group shares it. A unit in the field keeps its own,
  hands it over at a Stake, and is handed the group's as it leaves. A cut leaves both halves a copy, a join
  crosses them, and what nobody brings home is lost.
- **A holder leaves out what it can account for:** a square its own guns fired from while the noise was heard,
  or within a round of it, whoever else fired there; and one where it has a look of this round at an armed
  enemy, any enemy Stake among them. It goes only by what it knows. So a seat hears its own raid that is out of
  touch, as gunfire like any other, and drops it when the raid tells it. Its own fire at another time hides
  nothing, to a few seconds. A unit leaving a Stake takes with it where the guns there fired from, so it tells
  no other Stake of them as strangers.
- **It is kept** for `sensing.ear_memory_ms` after the last shot heard, in fixed rooms: a unit's, a group's and a
  seat's. In a full room the one last heard longest ago makes way.
- **A seat is told of a place.** When what it was told narrows a noise to `sensing.ear_tight_squares` squares or
  fewer, its feed has one line, once while that noise lasts, and one for two noises placed alike. The sim's event
  names one of the squares, and has no other place and no subject. The line names that square (section 7).
- **A scout goes to look** (M8's `ears2`; decided, the owner can veto). A hearing of at most
  `sensing.ear_tight_squares` squares is a place a Survey scout walks to: after a sighting that needs a second
  look, and before a scan; the freshest first, then the soonest walk; outside its probe areas too. A broader one
  sends nobody, and only says which of the ground due a scan is scanned first. The scout goes by what it knows
  itself: its Stake's group's hearings while it stands at one, and its own once it is out. Nothing else goes to
  look but a guard that is told to, below, and nothing fires on a hearing.
- **It looks once.** A square is done with once a scout stands on its middle or sees that ground, however
  long the guns go on; a new noise is a new reason to go. What was looked at is part of the hearing, and moves as it does.
  A scout that on its way finds a gun over the route it holds, or no way on, is done with the whole of that hearing.
- **It asks the way in turn** (decided). One scout of the match asks the way to a hearing on a decision tick; the
  seats take turns, and of a seat's scouts those out to a hearing already come first; the rest have theirs round and
  round, and a turn of one that is out takes none of them out of that round. Which of several squares it walks to
  soonest is told over as many turns as that takes; the walk home from it is priced in the next, and the walk there in
  the one after, by the guns known then. If its home, the ground its seat was told of or a gun that may reach the way
  home changed in between, the walk home is priced once more; if that changed again too, the square is refused. So no
  scout sets out by an old answer, and none asks without end. A choice under way goes on though fresher noises are heard
  meanwhile; where others have taken all it was choosing among, it begins again, behind its mates. A scout that is out
  and waits between two squares stands still, unless it stands under a gun it knows of or must start home by now. So its
  answer is exactly the soonest unless guns or ground change as it chooses. One not out yet goes on with its scans as it
  waits, and for it the soonest is the soonest as each walk was priced.
- **It goes by the ground its seat was told of** (decided). Where a scout goes, by what way, and which guns reach there,
  is read off its seat's own ground, heights too: ground dug where nobody of its seat saw changes nothing it does. What
  it looks at it sees with its own eyes.
- **What it was refused** (decided). A square under a gun it knows of, or with no way there and home that passes none
  and is in time, it is refused. It does not ask for that one again while it knows of the same guns, its seat of the same
  ground, and it stands in the same square of the map. After that the refusal is old: it asks first for what it never
  asked for, then for the one refused longest ago. All is forgotten when it sets out for another noise, when it knows of no
  noise any more, when it goes out no longer (it turns back to be mended, or its Stake is dark), and when a Push opens.
  One that is out to a noise and was refused every square left of it since it last set out lets it go, for its mates, and
  for the other noises.
- **Ground first** (decided). While its Stake has ground never explored that it could scan, a Stake's only scout scans
  a cell of it between one hearing and the next.
- **Two groups that join** may each have a scout out to one place. Once both stand where the group tells them, one
  lets it go: the one in the later row of the unit table, whichever of them is the older.
- **A rule can wait on it** (M8's `ears4`; decided). `heard_near` is a condition of a playbook: guns were heard within
  so many voxels of a Stake of the seat's, of a place, or of its commander. It is true only when every square of a
  hearing has its middle within that, on the map with heights left out: surely near, so a rough hearing overhead sets
  nothing off. It reads what the commander heard itself, and at a Stake what that Stake's group did, as the other
  conditions of what is known do. "Heard just now" is a last shot under a second ago, two rounds of listening, since a
  machine hears once a round and what it hears may be a round old. A shorter window counts as that second, and the words
  say so. A window longer than `sensing.ear_memory_ms` asks no farther back than a hearing is kept, and the Ledger warns of
  it (`W0725`). A voice cannot be asked after until there are voices, and the Ledger says so (`E0032`).
- **It is gunfire from something not in view** (decided). A square where the commander has a look of this round at an
  armed enemy is one it can account for, as above, so guns there leave the condition false. "Enemy units near" asks after
  what is seen.
- **A guard goes to look, if its Stake is told to send one** (`look_at_gunfire` of a Defend Stake; M8's `ears4`;
  decided, the owner can veto). It is off unless written. One guard, the one of the lowest id that stands at its Stake
  unhurt, walks to the middle of the nearest square of a hearing of at most `sensing.ear_tight_squares`, the last heard
  first, and comes home once it has seen that ground. It goes only while its Stake has power, no quarry and no commander to
  escort, and while another unhurt guard stays in the sphere.
  How far is `pursue`'s to say: never past the engagement radius, or the sphere's edge, or
  `defend.look_past_sphere_voxels` past it. As it leaves, its whole way there and home lies within that, passes no gun its
  group knows of, and leaves time to be home before the Lull. Once out it looks at the rest of its way there again on each
  decision tick, by the guns it knows of then, and turns back where that is no longer so, where it is late or where it is
  hurt. A gun it learns of on the way out can cover its way home, and it comes home by that way or none. It fires as any
  guard does, at what it sees inside the engagement zone.
- **One guard out at a time** (decided). A Stake sends no other until the one it sent is back in touch with it, whatever
  turned that one round, and whatever Stake is its home by then. One whose own Stake is gone is back once it is in touch
  with any Stake of its seat.
- **What calls it back** (decided). In touch, its Stake's quarry does, and a commander to escort. Out of touch it has
  heard of neither, and turns only for an enemy that it sees itself.
- **Once for that Stake** (decided). A Stake is done with a noise as it sends a guard, and as it finds that it cannot, whoever
  heard it: with one whose every square is under a gun it knows of, or that lies in the way of its own group's raid, too. So
  no two guards take turns at one, and nothing is weighed twice for it. It lists the last 32 such noises, and takes every
  older one for done with too. It forgets the list when it takes another writ. A guard out when its Stake is told to send
  none goes on, as it goes by the orders it left with (3.5).
- **What it costs** (decided). One Stake of the match asks on a decision tick; the seats take turns by the tick alone, and
  a seat's Stakes take turns at the seat's. An asking weighs one noise at most to the end: the guns the Stake's group knows of are gathered
  once, then it asks whether there is a way there and home among the clusters of the map that lie within the
  distance the guard may go, and walks no search past them where there is none. Where there is one, the two walks are served
  as any walk is. The guards that are out share one list of
  remembered guns for each picture, and of the armed enemies about them only those whose guns reach their way are looked for.
- **What a commander was handed is marked** (`ears2`; decided). A hearing any part of which a group out of touch
  with its seat handed a unit as it left stays marked while the unit holds it, however much the unit hears itself
  after. What the seat's own Stakes hand over the seat was told already, and is not marked. So the seat's player is told
  at once what the seat was told and what its commander heard itself in the field, crossed, and the rest at the
  Push's close (`World::seat_heard_with_commander`).
- **What it does not do.** One scout goes to a place for the whole group, and at most one of a Stake's while that Stake
  has ground never explored. None goes by a way, there or home, that passes a gun it knows of, where it could not be home before
  the Lull, for guns heard within a round of its last being hit itself, or to a square on or beside the
  straight way of its own group's raid, from where the raid gathers to what its Stake last heard it goes after.
- **Known gap** (left as it is; decided). A scout at its Stake knows at once when a mate that is out of touch dies or has
  looked: the place that mate was out to opens again, or closes, with nobody home to say so. It is so for a cell that a
  mate went to scan, and was before; it is so for a hearing.
- **Known gaps of guards** (left as they are; decided). A guard out of touch for another reason, one that chased past the
  sphere, still goes after its Stake's quarry inside the sphere as its group sees it, though nobody told it; it was so before.
  And a guard sent to look that dies out of touch is out no longer from that tick, so its Stake may send another before it
  could have learnt of the loss.

### 3.7 On the air: what a set knows

*Decided for M8's `voice1` (the owner can veto), under `signals.md`, sections 3 and 4. No player reaches any of
it yet: a key is pressed only by tests until `voice2a`.*

- **A Stake is on the air** once its key is pressed, and it needs its commission for that. So a ward never is. It
  goes off the air when it falls or is struck from the roll, and back on the roll it waits for a fresh key. A
  Radio Mast that falls changes no key.
- **A key press gives a fresh page** of beats, none of them used. What was used on an older page says nothing of
  the new one, and a machine still in the field with the old page does not know that there is a new one.
- **Every machine carries a copy of its Stake's page**, and marks the beats it knows are used. Copies are joined
  when it stands at a Stake of that one's group. So a scout and its Stake may use one beat, each unknown to the
  other. Its Stake off the air, it has no page once it has heard so.
- **Word of a page belongs to each Stake that learnt it.** A Stake knows its own page, and of any other Stake's the
  latest press it was told of and which of its beats are used. Stakes joined by cable share all they know: the later
  press counts, and of one press the beats are put together. Cut apart, each keeps what it knew.
- **Home's word is what the Stakes that speak for the seat know.** So where the core falls and others come to speak,
  home knows what they were told and nothing that the core alone was. A machine that reaches home tells it which
  beats it used, and is told what else home heard. Its own Stake, cut off, learns of neither.
- **A Stake keyed anew or struck out of touch takes nobody's word of its old page away.** They go by that page until
  somebody brings word of the new one.
- **How a call is taken** (from `voice2a`) goes by the reader's own word and nothing else. A beat is used where that
  word is of the call's own press and holds the beat. With no word of the page, or of another press of it, earlier or
  later, the reader takes every beat as unused, and reads the call: a fresh key deafens nobody.
  That is for M8, where nobody speaks in another's name. It is settled again before false reports are built, since a
  stranger who learnt an old page could otherwise use it after a fresh key (decisions-log item 401 (5)).
- **A machine that stands by several Stakes of its seat** tells each of them which beats it used, and hears from each
  which it knows and how lately that was in touch, as each hears its looks.
- **A machine homed anew while out of touch** keeps the page of the Stake it left until it stands with its new one.
- **Word of home is as old as the last touch.** Every Stake and every machine, the Keybearer among them, keeps the
  tick on which it was last in touch with home. In touch, that is now. Stakes joined by cable share the latest of
  theirs. A machine at a Stake, or made at one, has that Stake's if it is later.
- **A last touch says when a thing cut off last heard from home,** and is not what home itself knows. Stakes that come
  to speak for the seat are in touch with it from then on, and learn nothing by that. Of its own Radio Masts such a
  home knows those its last reports tell it of.
- **A Stake hears of home from nobody else but its Keybearer**: what that one knows when it raises the Stake, and
  when it presses the key. A scout that has been home tells it nothing of Masts.
- **A Push that opens resets none of it.** A Stake cut off knows in the next round what it knew in the last.

## 4. What acts on what

*Decided, but for the rows marked.*

| Who | Reads |
|---|---|
| A direct-fire gun choosing what to fire on, arming, its challenges and their proof | its own eyes (ruled) |
| A mortar | its own eyes, and marked contacts in its range it cannot see (ruled) |
| A card that marks | its own eyes, as today |
| A raider, or any unit, firing or firing back | its own eyes |
| A unit fleeing, following, or choosing whom to chase | its party's eyes |
| Attack: whether to launch, at what, by which way, and whether that way is closed | its Stake's group's picture and ground, as the force leaves (built in `sense1b`, item 357, and the ground in `sense1c-raid`) |
| Attack in the field: the weak point, lost, gone, retarget, whether the way is closed and where to breach | the party's eyes and the ground it has learnt, then what it left with (built for the weak point, lost, gone and arrival in `sense1a`, and for the way, an unseen quarry and a retarget in `sense1c-raid`; a Stake a member of the force has found gone is left out, and told to its group when the force comes home: items 354 (3) and 357) |
| Defend: a warning, sending guards, one of them to look at gunfire, a picket | its Stake's group's picture; once out, the party's eyes (built in `sense1a`: "once out" is past the sphere, where a quarry is chosen and kept only by what a guard or picket sees; item 354 (4)) |
| Survey: which contacts and which ground to look at again, and where guns were heard | its Stake's group's picture as it leaves; once out, what it carries, the cells it has covered included (built in `sense1b`, item 357; what was heard in M8's `ears2`, 3.6) |
| Build and Mine crews: whom they flee | in their Stake's ground, its group's picture; away from it, their own eyes; seam safety, the group's picture |
| A playbook's conditions, guards, `most_threatened`, `SAFEST`, `AVOID_KNOWN_THREATS` | in a Push: what the commander sees, and what it was last told at a Stake (ruled, question 2; item 351) |
| The commander walking to a Stake it is to work on | the Stake's place as last told; never its true place where the seat has none |
| A hand seen at a Stake | section 6 |
| The player's map, briefing, Steward, the Ledger's warnings, Easy | the seat's picture, which in a Lull holds what the commander has seen and the seat's own (ruled, questions 3 and 4; item 351) |

Consequences worth saying:

- **A Survey trip is there and back.** A scout comes home with time to spare, or when its list is
  done. "Fits before the Lull" counts the walk home, and a contact's age
  runs from when it was seen, not told.
- **A scout that falls refreshes nothing.** The owner accepted losing scouts to refresh a core's
  sighting (item 173 (2)), on a game where the look was told at once. Scouts now look from as far as
  they see, 28 voxels against the core gun's 24, where the ground allows. Told, since it touches
  that ruling's reason and not the ruling.
- **The shipped rotes that fire a direct-fire gun on a mark** lose that use, but for a target the gun
  itself sees; they are rewritten in the lane that changes the guns (`sense1a`, item 354). A
  Sentry's eyes see all round, as its sensor always has; only its challenge keeps to its arc.
- **The Ledger still reads the seat's picture** for a commander too old to hunt (`E0418`, `W0708`),
  and says how old the look is; for a Stake it warns of an old look (`W0720`) rather than refusing it
  (below). It adds a warning for a Stake that will not hear of its target (`W0721`, built in
  `sense2a`): one no whole cable, and no cable being laid, joins to the seat, told to raid the nearest
  enemy beacon or commander. The warning says nothing of what that Stake knows, and one that names its
  target is not warned, since an order brings what it names (section 3.2).
- **A raid may go on an old look of a Stake** (ruled, question 7; item 355). Cores stand at least
  one and a half early Pushes of raider walking apart, about four minutes for a scout, so a look a
  scout carries home is usually past reach memory by the Lull. A Stake or a building stands still: a
  raid may go on any remembered look of one, the Ledger warns how old it is, and the raid decides on
  arrival (built in `reach1`, item 356; a force that finds its Stake gone strikes it off, as
  question 6 rules). The window still holds for units and commanders, which move. Radio's worth later is
  fresher news (the ruling's words); whether a Stake still stands, and what guards it, are the main
  session's examples of it.

### 4.1 Marks, and the mortar

*Ruled: the mortar may fire on a marked contact in range that it cannot see. The rest is decided, and
all of it is built: the breach in `sense1c-raid`, the rest in `sense1b2-marks` (the owner can veto what
this section adds as built).*

- **A mark names a place.** While the machine that marked it still sees the contact, the mark moves
  with it; once it does not, the mark stays where the contact was last seen until it lapses, and the
  mortar fires on that place, whether or not the contact is still there. The mark is of whichever
  machine marked the contact last. A place that only Stakes in doubt give is unconfirmed, as their word
  is: a card that reads marks that count never fires on it. Every gun but the mortar takes a mark only
  where its own eyes see the contact (item 354 (2)).
- **A structure or a Stake may be marked too**, by a reading of its own in the cards' vocabulary. A
  mortar sees 12 voxels and reaches 40, so without it nothing that stands still could be shelled
  from afar. The reading is `structure_in_sight`: an enemy structure or Stake that stands, a building
  site among them, anywhere the machine's own eyes see, whatever its gun's reach or arc; the nearest,
  then the lowest id. It needs Commissioned, and its card may only mark: one that fires, or holds
  fire, is refused (`E0532`). Only a mortar fires on such a mark. The mark ends at once when the
  machine that made it sees the place empty (as item 351 (6) says of a sighting), and otherwise runs
  its time as any mark does.
- **Only a machine at a Stake on the network marks.** A raid in the field marks nothing until radio.
- **A breach stays the Attack writ's order to its own Stake's mortars** (item 302 (3)), and they shell
  the wall where their group knows it to stand. A wall the group has never seen is not shelled. A
  force carries a charge from the start where its Stake knows the way is closed; one that meets a
  wall nobody knew of looks for a way round, and where there is none, or no room to learn more, goes home
  and says so. So some breaches now wait for a second raid, or for radio. As built:
  - The Stake asks whether the way is closed from the place the force gathers at. It buys the charge while
    the force gathers and hands it to a raider in touch, and the raid waits for it. With nobody in touch to
    take it, none is bought and the raid leaves without.
  - Its mortars shell from the launch until the group knows the wall to be down or hears that the raid is
    over: the Stake is not told that the force is already through. A raider in touch once the raid is over
    tells it, and so does news that the last of the force fell; the Push's close tells it too. A mortar works for a breach, and draws for it, while the
    wall it is given is in its range.
  - While the charge is carried and burns, the raiders that carry nothing come to the wall and wait out of its
    blast.
  - Orders changed at a Stake whose force is in the field, a new target and a new `roe` among them, reach
    the force when none of it is out of touch. Until then it goes on, and fires, by the orders it left with.
  - A raider at a Stake does not speak for the ones in the field: while any of the force is out, it goes by what
    those in the field know, of contacts and of the ground, and not by what the one at the Stake has heard.
- **The seat's own Keybearer is spared as now**, by its true place, seen or not (items 300 and 301).
- **Other friends.** Clear line, clear blast and "furthest from my own" read the units of the seat's
  that the gun sees. Clear blast spares the seat's own buildings and Stakes too, by their true places;
  clear line and "furthest from my own" read units alone, as they always have. The kin line's
  second step, **kin on the network**, adds the rest: a tagged unit's place is passed on, as it is
  now, by any sensor of a Stake the gun's own Stake is cabled to on the roll. Until a seat holds it, a
  mortar firing on a mark may hit its own raiders, and the Ledger says so (`W0722`, built in
  `sense2a`): where a raid gathers or strikes inside the reach and blast of a mortar left with a card
  that fires on marks.

## 5. The ground

*Ruled: terrain is known, ground never seen is dimmed, craters and walls show as last seen, and a
unit walks on what its seat knows and plans again when it meets what it did not expect. The form is
decided.*

- **A seat's ground** is, for every column, its height, what its top is made of, and for a wall its
  footing and its owner; for every vent and seam, whether it was open; and for every cell whether the
  seat has ever seen it. It is the generated map's until the seat is told another. On today's map it
  takes 1.5 MB a seat, the tick each column was seen on among it, and the news that waits as much
  again. It is saved as its difference from the generated map, and hashed by cluster as the voxels
  are by chunk: a write marks its cluster.
- **Each seat has a graph of its own ground**, 33 MB a seat, built once with the map and copied; a
  restore builds each again, 0.14 s apiece. Built (`sense1c-graph`, `sense1c-walk`):
  what a seat is told of a way, and what its units walk by, are asked of its own graph. Every step is
  still held to the true heights, and a crater nobody saw costs nothing until somebody tells of it. A
  question of a way or of connection says whose it is; asked for no seat, it has no graph and no
  answer. The true ground has heights and no graph.
- **News waits its turn.** What a seat is told of the ground goes into a queue of its own, hashed and
  saved, as it was seen, one entry a cluster: later news of a cluster is laid into its entry, which
  keeps its place. At most two clusters a tick are taken, for all the seats together, each seat's
  oldest first. Those places are dealt in turn to the seats the match began with, whatever is waiting,
  so how long a seat waits tells it nothing of the others. The longest wait is that of a seat told of
  all 144 clusters of today's map at once: the last is taken within 216 ticks, 10.8 s, with three
  seats, and within 144, 7.2 s, with two. A cluster's heights and its part of the graph change together, so no save ever holds a graph
  that is half mended, and until its turn a cluster is walked as it was. It is drawn as the news has it
  from the tick the seat is told, or a crater its player had seen would close while the news waits
  (decided). At the gate's load,
  if every sensor told its seat at once, the seats would be told of 1.4 clusters a tick between them and
  of 20 at the most on one decision tick; homecomings and joins come in larger lumps, which is what the
  queue is for. Mending takes 0.9 ms for a crater inside a cluster (p99 1.0), and 2.7 for one over a
  border, which is wrong in two (p99 4.4): the same work a crater costs today. Finding the columns that
  differ, for every seat on each tick that changes the ground, takes 0.16 ms (p99 0.53, at most 1.8) at the
  gate's load, and a seat's sensors, asked about them once a decision interval, 1.5 ms (at most 4.3); there no
  cluster waited longer than five ticks. The two and the rest of `sense1c-ground` add about 1 ms to the tick's
  mean, 6.9 to 7.8, and raise its p99 from about 20 to 21 (release builds, development figures), which leaves the lanes
  after it some 4 ms under the 25 ms bar, and 2 in the worst run seen. Lending one graph to each walk and mending
  it twice was measured and dropped: 7 ms a walk with four clusters wrong, where the bar is 5.
- **A unit that meets what it did not expect learns what it sees.** When its step is refused it takes in
  the columns that step read, in its sight or not, since it has bumped into them, and every column in its
  own sight that stands otherwise than its seat believes. A charge teaches its Stake's raiders in the field the
  columns it cut, and one at the Stake only those it sees; a drone learns each column it digs, clears or raises. It looks for a way round over its seat's ground
  with those laid over it, in the cluster it stands in and the eight around it, to the farthest place on
  its route there. Built (`sense1c-walk`). Finding none, or with no room to learn more, it takes the border to the next cluster
  of its route for closed and asks for a route without it. It knows nothing it has not seen, met or been
  told (ruled).
- **Shut in.** With no way left, or with the place it wants walled off in its own cluster, it stands where
  it is, as today. It tries again at once when it sees a column it did not know, and otherwise after a
  stated wait: then its borders open and it forgets what it has learnt and cannot now see, so it goes to
  look again. A raid shut in goes home whatever its orders for after, and a scout shut in counts the cell as looked
  at and goes home (`sense1c-raid`): each tells its Stake of the wall it met. One that goes the long way round a border it took for closed takes it for open when it sees
  a column lower than it knew: a wall may be down. A mended graph far off does not wake it. Built (`sense1c-walk`). So no refused
  walk is asked again without something new: each refusal teaches a column or closes one of the map's 264
  borders, and after that it waits. What it has learnt, its closed borders and its wait are hashed and
  saved, in a stated room; at a Stake it tells them and forgets them.
- **At most one such search a tick**, dealt to the seats in turn as the ground's places are, and to a
  seat's units round and round. One that has to sweep all nine clusters takes 1.7 ms. Over 318 matches of
  14.8 million ticks the ground refused 7,303 steps, at most 3 in one tick; the longest wait for a search was
  5 ticks, and no unit was ever shut in (`sense1c-walk`, development evidence), so one a tick is enough.
- **One ground a seat, so one exception.** A group cut off from the core walks by its seat's ground, later
  news included: the one thing that reaches it by no wire. A graph of its own for every group would cost
  33 MB each, so the exception is taken and said here. What its own units tell it of the ground it keeps
  as a list, hashed and saved in a stated room: it hands the list to each unit that leaves, so a second
  raid does not walk to the wall the first one met, and tells it to the seat when it is joined again. A unit
  is handed the columns nearest to where it is bound, up to half its own room, so it can still learn on its way
  (built, `sense1c-raid`).
  A drone of the group picks the columns it works from by that list and its own, laid over its seat's
  ground, or it would stand inside a wall the group had just raised (built, `sense1c-walk`).
- **The fog price** (3/2) is put on columns the seat has never seen, in choosing a route and in the
  estimate. It steers; nobody walks slower. Built in the estimate (`sense1c-graph`): the way is the one
  a walk would take, each step on a column never seen costs the fog price, and a time with such a step
  in it is told as "at most". "Nearest" is ranked without it. `sense1c-walk` put it in choosing a
  route. A match's first Lull comes before any sensor has looked, so there the cells in sight of a
  seat's sensors count as seen.
- **Rule A** (item 226 (5)): "nearest" is the soonest walk, over the ground the seat knows, to a place
  it knows of. The sim, `resolve_refs` and `estimate_route` answer alike. Built in `sense1c-reads`, by
  one search from the walker whatever the number of places; what ranks by it, and what stays a straight
  line, is in `targeting.md`, "Nearest".
- **Vents, seams, reach and travel times** answer from the seat's ground, not the live world, and so
  does a step that finds no path: a vent an enemy buried unseen still shows as open until somebody
  looks. A refusal says that the seat *knows of* no way, never that there is none. So do the buildings
  that turn a vent or a site away, and the heights a wall or a target is composed at. In a Push a
  playbook reads a vent or seam as its commander last heard it, with its own look laid on top: one bit a
  feature a seat, hashed and saved. Built in `sense1c-reads` (`targeting.md`, "What a read knows").
- **The fallback** if the tick or the repath budget breaks: units walk the true ground, as today, and
  only what is shown and estimated uses the seat's. Not taken (`sense1c-walk`).

## 6. What M5 and M6 called "seen"

*Decided.* Each is re-pointed in the pull request that moves the chains, and named there. The first and
the cable's are built in `sense1b3-news`.

- **A hand at work** puts a Stake in doubt when the Stake's group is told: at once where its own
  sensors see the hand, and when a unit that saw it reports. A report of a hand from before the
  Stake's last scan makes no new mark, and neither does a hand at a Stake something else put in doubt
  already, seen or reported; the seat is told of the hand all the same (decided). The mark's
  line says how long the news was carried. Ground or a wall can hide the hand, so a strip can go unseen,
  which M6 was waiting for (item 341 (1)).
- **A challenge** is the gun's own, and so is the proof it pays.
- **The Proving House's log, countersigns and witnesses** do not change: a witness is a Stake on the
  network, not in the group.
- **A cut cable** is told by item 288's rule, with the seat's picture for "its seat sees the column".
  The crew that mends it walks the run and looks, and while the cut is unseen the wait reason names no
  column (left to this milestone by item 290 (4)). It finds what its own eyes see, and what it has
  walked right up to; what ground or a wall hides from it it walks on to (decided). A cut told late has a line of its own
  (`cable_cut_found`), so the seat learns at once that a link is down and later where.
- **The Sensor Spire** (built in `sense1d-pulse`). Finished, at a lit Stake, it **pulses by itself**
  each period, counted from the tick it was finished (ruled, item 383 (13)). A pulse asks the radius
  alone. Every enemy unit, Stake and structure in it is a look, the ground in it is told, and a
  contact whose place it finds empty is struck off as any machine's look strikes it (decided); all of
  it goes to **its own Stake's group**, with that Stake's word (section 3.3). So a cut-off Spire tells
  its seat nothing until its group is joined or visited. A pulse that comes due in the dark is missed,
  and the next keeps its time (decided). Two Spires at one Stake each keep their own time, so the
  second looks between the first one's pulses.
  An enemy with the Spire in sight sees that it pulsed (ruled), and is not told what it found, who
  heard or when the next is; how far it reaches is the rules table's, the same for every Spire.
  A doctrine may hold one card that raises it at the core, `raise_sensor_spire` (built in
  `sense3-spire`): once its seat holds the licence, and while the seat has no Sensor Spire standing or
  going up (decided). No shipped doctrine holds the card (ruled, item 383 (13)).
- **The Sensor Spire's licence** (built in `sense1d-pulse`) is earned at a settlement by losing a
  Stake, or a building that needs a licence, to a shot of an enemy **unit** when no word of that unit
  came in time. A gun's or a shell's kill earns nothing, and neither does a charge's, which is its Attack
  Stake's and names no raider (decided); nor does a wall, a unit or any other building lost, nor a
  building that falls with its Stake.
  *A word in time* is a look of that unit told to the seat, or to the lost thing's own group, within
  `verifier.reach_memory_ms` of the fall, by anything but the lost thing's own eyes: what was told
  before the unit came into its sight, or while the unit was out of it. A look dated from the first tick
  the lost thing had the unit in sight to the tick it lost it counts as its own, however late it is told
  and whoever carries it home (decided). A picket, a gun, another
  Stake or a Spire's pulse that had it first is a warning, and so, for a building, is its own Stake.
  A scout that saw the raid and had not come home was none (decided; whether the lost thing's own
  sight should count is asked, `m7-plan-3.md` question 5).

## 7. What is shown and told

- **Every line keeps two times**: when a thing was seen and when the seat was told. The recap is
  ordered by the telling and says both where they differ ("reported at 5:10: a raid at B3 at 3:40").
  Built in `sense2-wire` for what is told late today: a find, or a fresher look at an old one, that a
  scout brings home, or that a cut-off group had and the commander standing by it tells as the Push
  closes (section 3.2). The feed's line carries both times, and the recap lists those reports in the
  order they were told, both in one wording ("Reported at 5:10, seen at 3:40"). The words are in whole
  seconds, so where the two read the same the second is left out, and the line's data keeps it
  (decided). Since `sense1b3-news` the seat's private lines about its machines out of touch and the news
  below carry both times too, and a line told at one Stake says which (`Event.told_at`). A homecoming has
  one caption, however many lines come home with it (decided).
- **What the seat knows of another seat's thing has two ages** (built in `sense2-wire`): how long ago it
  was seen and, where that differs, how long ago the seat was told. A look only a Stake below Vouched or
  one in doubt had, or one that came by radio, is told as unconfirmed. Where a trusted look is kept beside it (section 3.3) the row
  tells the unconfirmed one, which is the newer, and not the other: what is told so stands still, so
  both are of one place (decided). What the seat's commander has in sight is not unconfirmed.
  The Ledger's warnings of an old look say both ages too, and it is the first that makes a look old
  (built in `sense2a`).
- **What the seat is shown now** is what a sensor that speaks for it sees (built in `sense2-told`): one
  whose looks go straight to the seat's picture (section 3.1), and the seat's own commander wherever it
  stands (item 360 (4)). One rule answers for the view, the feed, a line's place, how a killing shot
  names its victim, the names, the briefing, the lists and the recap, in a Push and in a Lull. It
  replaces items 279 and 289, under which a seat was told at once what any of its sensors covered. What
  only another field unit or a cut-off group sees is told when its report is, and shown from then as
  remembered, with its age. A
  scout's find says where in its own line, since the line is the word of the look (item 357 (3)). A world
  line that only such a sensor saw gives the seat no line then: what of it is news is told when the
  report is (below).
- **What the seat remembers has a list of its own** in every view (built in `sense2-seen`; decided, the
  owner can veto). A view's entities are what the seat sees now, and a contact is in one list or the
  other, never both. A remembered row says what the thing was, whose, where it was seen, how long ago, and
  how long ago the seat was told where that differs, and nothing of how it is now: a thing that has fallen
  since stays, as it was seen, until the seat is told (section 3.3). A Stake or a structure leaves the
  list when its place is in sight; a unit leaves it only when the unit itself is, since an empty place
  says nothing of where it went (item 351 (6)). A look keeps the unit's kind (built in `sense1b3-news`),
  so a remembered raider is told as a raider. The commander tells the
  seat what it sees only while it sees it: what it walks away from leaves the view, and comes back
  remembered in the next Lull, or as soon as the commander stands at a Stake that speaks for the seat.
- **A mark is told on whatever it marks** (built in `sense2-seen`; it closes item 368 (7)'s gap): a unit, a
  structure or a Stake in sight names the Stakes whose machines hold a mark of it, and one out of sight is
  a remembered row that names them. A mark is a report of a place as a look is, so section 3.3's rule
  says which of the two the row tells: the fresher, and of two as fresh the trusted one. So an old or
  doubtful mark never hides a look the seat has had since, which is the one the briefing tells. The row is at
  the mark's own place, the place the seat's guns read, where the mark is the fresher or is as fresh and
  as sure. In a Push and in a Lull alike, the mark of a Stake out of touch puts no row there and is named
  on nothing in sight. A mark made no later than the tick the seat struck its contact off puts no row
  there either (built in `sense1b3-news`).
- **What was heard has a list of its own** in every view (built in M8's `ears3`; decided, the owner can veto).
  A row is a patch of the map's squares, what it sounded like, how well it was heard at best, its age in
  steps and whether it was heard in the last ten seconds. It has no handle, owner, place or number.
  - **Who is told:** the seat's own rows, and in a Push what its commander hears itself in the field
    (`World::seat_heard_with_commander`). Guns that both hear are one row, as narrow as the two make it, and
    guns the seat knows for its own are none. What only another unit or a cut-off Stake heard is not there
    until it is told, unless the test switch is on, which marks it. What a cut-off Stake's group knows while
    the commander stands there, or handed it as it left or as the Stake fell, waits for the Push's close.
  - **What the list gives away is only what its rows say.** Sounds of one patch are one row, whatever
    number there are, and the order is made of what is sent. A row gives no exact age, and the ten seconds
    are the silence that ends a noise (`sensing.gunfire_silence_ms`), because the time between shots would
    tell one gun from another. So the mark does not say that a gun fires at this moment.
  - **A patch narrows only as more machines hear the guns.** Once they stop, nothing narrows it but a report
    of what was heard already.
  - **On the map** (built in `ears5`; decided, the owner can veto) it is a wash over the patch's squares,
    whole and with no mark in it, fainter the older it is. Patches that overlap share one wash, so a dark spot
    never seems to point at a gun. Under the cursor are the words of the freshest patch there, always
    "unconfirmed" and never a number. One dull thud sounds from the middle of a patch as it begins to be heard
    in a Push, and none for what was last heard over ten seconds before, or for the last Push's.
  - **With the test switch on**, what a machine out of touch heard is sent, marked unreported. It is left out
    where a row the seat was told shares a square with it and is as narrow, as fresh and as well heard: that is
    taken for the same sound, though it may be another one close by.
  - **In words**, a square is its column from the west and its row from the north, 0 to F: "Gunfire heard about
    square C6." Told half a second or more after it was heard, the line gives both times, unless they read the
    same in whole seconds. Where the seat was
    told of two patches with one middle, the line may give the later one's time. The recap has one sentence,
    with the first place the feed named: of several told at once, the first heard. Where the feed named none,
    as of guns that go on from the round before, the recap goes by what the seat holds as the round closes of
    the gunfire heard or told in it: the square of a narrow patch, with no time, and of several the first in the
    view's order; otherwise that it heard some too roughly to name a square. It never says how much there was.
    The next briefing lists what the seat still
    holds, each place once: by its square, or a broad patch by the columns and rows it spans. Nothing says
    that gunfire was missed.
- **An age is told in steps as well as in milliseconds**: fresh, from a minute, from three minutes, and
  older, from five. The gateway names the step on a remembered contact, on the briefing's known guns and
  Stakes and beside each last report, so that the client draws it and compares nothing. The three
  boundaries are the gateway's named placeholders, the owner's at S4's stage demo.
- **Units and groups carry news as well as contacts**: a hand seen, a cut, a thing lost. The list of
  kinds is closed and its room stated. Each becomes a feed line when the seat is told. Built in
  `sense1b3-news`: a unit and a group keep `sensing.news_room` pieces, the oldest making way for one
  more and counted, and a thing lost is one of the seat's own, since an enemy's loss is carried by the
  look struck off.
- **A private line about a machine out of touch waits for that machine** (item 361 (5); built in
  `sense1b3-news`; the parts below are decided, the owner can veto):
  - The machine is the line's subject for most kinds, the gun for its kill, and for an attack that ended
    or a charge that was lost any raider of the force. The line is told when that machine is in touch, or
    as the Push closes if the seat's commander stands by the Stake that knows of it.
  - A line has up to two parts. *The seat's own state* (what it lost, what was stripped, that an attack is
    over) is told in the next Lull, or once the seat is told that the Stake or the unit fell. *The enemy's
    part* (whom a gun killed, whose hand, what was marked, and where) waits across a Lull, and is never
    told once the last Stake or unit that knew of it has fallen.
  - Until such a line is told the recap counts neither the kill nor its value, in words or in figures.
    The balance moves at once, and the line that says why waits with the kill.
  - A share of a kill that no killing shot of the seat's explains (its machine had only wounded the thing)
    waits with whichever of the seat's machines saw the thing fall. Where none did it is never told, and
    the recap never counts it: a machine that hit a thing does not know that it fell later.
  - A loss that nobody saw is told in the next Lull by a line of its own, with no place.
  - The lines waiting are saved with the match. A seat has room for 256; past it the oldest that tells of
    an enemy goes first, and each one let go is counted.
- **What was never told is not in the recap**, and the recap does not say that something is missing. The
  briefing does say how many units are still out, on purpose: you know whom you sent.
- **The Push view shows what has been told** (item 359 (1), answering item 337 (7)): during a Push the
  screen shows the seat's own picture as it changes, live wherever cable reaches the Stakes that speak
  for the seat (its core, or once it has fallen its oldest standing Stake; item 351 (1)), and a scout's
  or a raid's news when it gets home. A cut-off group's own picture is not drawn until it is told home.
  The seat's own units out of touch, and its cut-off Stakes, are drawn at their last report, with its
  age; in the next Lull the seat knows all its own again (item 351 (4)). What a unit has seen and not
  reported is not shown. Raids and cut-off Stakes are the main session's reading of the owner's
  answer (the owner can veto). Built in `sense2-told` (the told rule above, so contacts and ground are
  drawn as told and the commander's sight live) and in `sense2-push` (the seat's own things), which
  decided the rest (the owner can veto):
  - A thing of the seat's own that is out of touch, and that nothing speaking for the seat sees, is sent
    with its kind, its name, where its last report left it and that report's age, and nothing of how it is
    now: no hit points, heading, work or order. One such a sensor does see is drawn as it stands. A
    structure goes by the Stake it is homed to, or by its own raising where that is later, and keeps the
    way it faces, which only the seat's commander sets, by hand. The seat's walls are always drawn, as
    item 361 (3) says.
  - A unit that fell out of touch is sent exactly as a living one until its death is told, by a feed line
    that such a sensor saw or by the next Lull, and the briefing's count of units keeps it until then
    (item 361 (5)). A structure that fell so is kept the same way, by the gateway, since the sim frees its
    row. It is told sooner where such a sensor sees its empty place, where its Stake reports again, or
    where its Stake is told to have fallen.
  - A Stake that fell so stays at its last report too (item 362 (8); built in `sense1b2-marks`), which
    the sim keeps until the next Push opens. It is told by a feed line that such a sensor saw, by such a
    sensor seeing its empty place, or by the next Lull. What went with it waits with it and is told with
    it: the structures its fall ruined, the walls and cables it had ordered, the cables that ended
    there, and its place in the lists of the seat's other Stakes (a protect list that names it, a cable
    ordered to it). So the view, the beacon list and its page, the briefing's count of beacons, what the map
    summary says the seat's beacons cover, the feed, the Ledger's memos and the recap's losses all say
    what they said before it fell.
  - What happens to a thing out of touch is a feed line only where such a sensor saw it. A gun out of
    touch is not told to have fired, nor its shells to be the seat's. The beacon list, a beacon's own page
    and the briefing's lines of study go by the last report too. The recap is still the Push's picture:
    its count of the seat's losses leaves out what the seat was not told, and the next Lull tells them.
  - Money and power stay live (items 111, 128 and 351), and so do the commander's own lines.
  - The Sensor Spire's licence is earned by a loss, so its award is told no sooner than the loss (built in
    `sense1d-pulse`; decided). Where the seat has not heard of the loss that earned it, the feed, the
    recap, the briefing's licences and the editor's locks say nothing of the award, and the next Lull
    tells the loss and then the award. Where it knows of any loss that earned it, it is told at the
    settlement.
  - The seat's score and rank are as it was last told (item 383 (14); built in `sense1c-reads`): each of
    its own things counts at the worth it last reported until its loss is told, a kill of this Push
    counts once its line is told, and the other seats' scores are those of the last Lull. The Lull
    settles them.
  - A cable cut out of sight is drawn whole along its run, and said to be cut (item 380 (7); built in
    `sense1c-reads`).
- **A last report** (item 359 (1); built in the sim in `sense1b2`; `sense2-wire` tells how long a unit has
  been out, in a Lull, `sense2-seen` says so on the unit itself, and `sense2-push` draws it in a Push). A thing is
  in touch on a tick when what it sees goes straight to the seat's picture (section 3.1), the same test
  that says which sensors speak for the seat. For each of a seat's units but its commander, which has no
  last report, the sim keeps two ticks: when the unit left, the last tick it was in touch; and its last
  report, the later of that tick and the Push's first, with where it stood then. A unit made away from
  every Stake in touch left as it was made. One that falls in touch is known to have fallen; one
  that falls out of touch keeps its row, marked lost, until the next Push opens. A Stake keeps one
  tick, the last on which its group spoke for the seat, or the Push's first if that is later; one raised
  and never joined reports as of its raising. One that falls out of touch leaves its tick and its place
  behind until the next Push opens (`sense1b2-marks`). The rooms are stated and refuse with a typed
  error: a row for every unit, and for each seat as many lost ones as its share of the unit table, and
  as many fallen Stakes as its share of the beacon table.
- **A homecoming line's value** keeps, beside the age of the look it replaced, how long the look was
  carried before the seat was told (`SightingLine`, `sense1b2`); the feed's and the recap's words say
  it (`sense2-wire`).
- **The test switch** (item 359 (1); decided, the owner can veto) shows the other way, item 337's
  option A (what the seat's own units see as it happens, marked unreported), in the same match. A
  `gamectl host` command-line flag, fixed when the match starts and never passed by the lobby, makes
  a toggle available; it is in no config line, save or `match.json`. The client shows the toggle only
  when the gateway says it is available, with a banner on screen while it shows the other way, and
  each flip is one call the gateway audits, with no token reissued. It changes only the Push view
  sent to the client of the seat played at this machine: never what a machine knows, the seat's
  picture, the briefing, the recap, knowledge reads, a playbook's conditions, the Steward's, the
  advisor's or the external seat's answers, the next Lull, or anything hashed or saved. "Never for
  a real seat" is a rule for people (AGENTS.md section 7). The gateway sends each age and each
  unreported mark and the client draws them as sent (AGENTS.md section 3 rule 4). `sense2-push` built
  the gateway's side: the flag is `gamectl host --unreported-view`, the call `set_unreported_view`, which
  only the lobby's token may make, and `get_view` tells the client's own token whether there is a switch
  and whether it is on. While it is on, a Push also carries what every sensor of the seat's own sees, and
  draws the seat's own things as they stand, each thing the seat was not told marked; a recap and a Lull
  are drawn as with it off. `sense4-own` built the drawing (item 374).
- **A match with no fog, a seat eliminated and a match that has ended** lift what the viewer is shown,
  as now, and change nothing a machine knows.
- **Easy and the doctrines** read the seat's picture through the same calls as a player. In the first
  rounds it may be empty, so each shipped doctrine holds a card that sends scouts out early and
  brings them home. They need this to play at all; it is not tuning. Built in `sense3-scouts`: the
  card is one of its own, before the pool, so the scouts go in round 1. Easy also cables its core, each
  round, to every Stake of its own inside the core's sphere that no cable joins (built in `sense1b`),
  so what those Stakes' scouts bring home reaches the seat; it is engine behaviour, not a doctrine
  card. It reads when a thing was seen, when its seat was told and whether the look is unconfirmed
  (built in `sense3-picture`): its reach window counts from when the thing was seen, and an unconfirmed
  look bars none of its plays (section 3.3).

## 8. How it is built

*Decided; it replaces the provisional lanes of `s4-plan.md` section 8.9.*

| Lane | What | Moves chains | Reviews |
|---|---|---|---|
| `sight0` (built, item 348) | the one sight function, the walk that line of sight will ask, and the figures sections 2, 3.3 and 5 are set from | no | two |
| `sense0` (built as `sense0a`, item 352) | the contract: eye and top heights and the sensing rows. The rest of it, `sense0b`, is dissolved into the lanes that first write or read each piece (item 353 (6)) | the rules hash | two |
| `sense1a` (built, items 353 and 354) | the sim: line of sight, in every place section 2 names (part one), and every machine on its own eyes or its party's (part two) | yes | two each |
| `reach1` (built, items 355 (1) and 356) | the verifier and the sim: a raid may go on an old look of a Stake, warned (`W0720`) | yes | two |
| `sense1b` (part one built, item 357) | the sim: groups, reports, what a unit carries and the scouts' routing (item 227, point 32), and Easy cabling its core to its near Stakes: part one. Then `sense1b2-marks` (built): marks as places and on structures (`structure_in_sight`), kin on the network (`KIN_NETWORK`) and a cut-off Stake's last report after it falls. A report's word, the last reports, a homecoming line's age and an order bringing its target: `sense1b2` (built; it moves the chains because the last reports are hashed, no gun reads the word and it bars no mandate) | yes | two each |
| `sense1b3` (planned in `m7-plan-3.md`, as are the rows below that name it) | seen gone for every machine (`sense1b3-gone`, the sim; built, item 371); carried news, the kind of a remembered unit, and the lines of the seat's machines out of touch (`sense1b3-news`, the sim and the gateway; built, item 375) | yes | two each |
| `sense1c` (`m7-plan-3.md`) | the sim: a seat's ground (`sense1c-ground`, built, item 377), its graph and times quoted by it (`sense1c-graph`, built, item 381: section 5's fallback), walking by it and meeting what was not expected (`sense1c-walk`, built, item 384), the raid's rules (`sense1c-raid`, built), and rule A with openness (`sense1c-reads`, built, item 388) | yes | two each |
| `sense1d` (`m7-plan-3.md`) | the Sensor Spire: its kind and licence in every reader (`sense1d-contract`, built, item 389), then the licence earned and the pulse (`sense1d-pulse`, built, item 390) | yes | two each |
| `sense2` (built; `sense2-wire`, item 363) | the gateway: the fog filter, briefing, recap, estimates and names from the seat's picture, with a report's times and flag, and `units_out`, on the wire | no | two |
| `sense2a` (built, item 369) | the Ledger: ages, a Stake that will not hear of its target, a mortar's friends, a blinded gun | report goldens | two |
| `sense3` | the operator: scouts sent and brought home, reads of the new picture, the Spire as a play (`sense3-spire`, built, item 392) | nightly | two |
| `sense4` (five lanes in `m7-plan-3.md`, all built: `sense4-own` built, item 374, and `sense4-seen` built, item 376, and `sense4-news` built, item 379, and `sense4-ground` built, item 382, and `sense4-spire` built, item 391, with the gateway's `sense2-seen` (built, item 372) and `sense2-ground` (built, item 380) sending what they draw) | the client: dimmed ground, last-seen marks with ages, unconfirmed contacts, and the Push view of item 359 (1) with its test switch's toggle, drawn as the gateway sends them; its entry in rule 4's list (`docs/agents/client-pieces.md`) | no | two |
| `sense5` | gunfire heard (ruled, question 5; item 351), with its own contract piece, a heard shot's report; slipped to M8 (`m7-plan-3.md`), whose `ears1` built the hearing (3.6) and `ears3` what a seat is told of it (7) | yes | two |

`sense1a` to `sense1c` land in that order, `sense1b3` before `sense1c`, each playable: until
`sense1b` a machine has its own eyes and the seat's picture still fills at once. Each explains its
own chains. A sealed replay blessed again is no longer the original match's, and the pull request
says so.

**Gates.** The tick's bars are a p99 of 25 ms and a mean of 12.5 ms. Certified with raids: about 12.1
and 4.8 ms (item 225). The heavier load since M5 read 15.4 and 6.2 ms, uncertified, and the room is
counted from that: about 9 ms of p99 and 6 ms of mean. The repath's bar is 5 ms and the estimate's
1 ms, certified at 0.91 and 0.49 ms. These are the figures the lanes were planned from; those certified
at M7's close are in item 393 (1).

**Text that changed with it**, each in the lane that made it false, and read once more, line by line,
when M7 closed (decisions-log item 393): `targeting.md` ("Nearest", and what reads the live world),
`study.md` sections 3.4 and 3.7, `holdfast.md` sections 8, 11 and 18, the spec's passages on reach, sight
and the Sensor Spire and on what conditions read, and the comments that stated "no line of sight" as a
rule (`rules.proto`, `rules.rs`, `survey.rs`).

## 9. Asked of the owner, and answered

Answered on 2026-12-17 (decisions-log item 351): each as recommended below. The Push view is not
among them; it was answered on 2026-12-20 (below).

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

The Push view was answered on 2026-12-20 (decisions-log item 359 (1)): what has been told, with a
test switch that shows the other way (section 7).

Asked on 2026-12-19 and answered as recommended (decisions-log item 355):

7. **How does a raid on a far Stake work, when its look comes home on foot?** (changes item 13's
   plan-time test for a Stake target, and item 150 (2)'s launch rule on the main session's reading.)
   Recommended: a Stake or a building stands still, so a raid may go on any remembered look of one;
   the Ledger warns how old the look is, and the raid decides on arrival as today. The 3-minute window
   still holds for units and commanders, which move. Radio's worth later is fresher news. The other
   ways, as asked: keep the 3-minute window, so a far raid waits until a Stake cabled home stands near
   the target, or until radio carries the look; or raise reach memory to about 15 minutes, when the
   window means little for anything, units included.