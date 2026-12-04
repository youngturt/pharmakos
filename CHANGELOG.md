<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Changelog

Each release's notes name its tag and commit, and are the section below headed with the version
string the zips carry at that commit (`xtask/src/package.rs`'s `VERSION`;
`.github/workflows/release.yml`). Versions are stage-based before 1.0, the minor number the stage
(decisions-log item 228): `0.N.0` closes stage N, `0.N.P` is a fix to it, `0.N.0-mK` is a
milestone build inside stage N, `1.0.0` is v1, and between tags `main` carries the stage being
built with `-dev` (item 228 (9) (c)). The development tags `v0.1.0-dev.<n>` share the
`0.1.0-dev+skeleton` section.

## 0.4.0-dev

S4, Signals, in progress: builds from `main` between the `v0.3.0` tag and S4's first
milestone tag. This section collects what lands, and the milestone's own pull request renames it
to that tag's version.

- **A fallen Stake leaves the network at once.** When a Stake falls, a Stake it leaves joined to
  no other is set apart on that tick and works as Vouched, its cables are forgotten, and the
  marks it posted lapse. Before, a Stake felled by another seat's fire, and any fallen founding
  Stake, stayed joined for the rest of the match (decisions-log item 275).
- **A network's life, counted.** Your feed now says each cable voxel your drones lay, and when
  one of your Stakes joins your network or is set apart from it. `gamectl match tally` (format
  v4) adds a `network` section that counts these per seat: voxels laid with their cost and
  drone time, cuts by what cut them (another seat's edit on the run or beside it, your own
  blast or dig, or the ground falling), how long a re-lay took, Stakes commissioned, time out
  of force, and what Sentries skipped while the network was down. What cut a cable is the
  tally's alone: your feed still says only that a cable was cut (decisions-log item 274).
- **Cables cross.** Where your cable's run meets another seat's buried cable, your drones lay
  that stretch one voxel deeper, or one shallower where they cannot go deeper, and both cables
  stay whole (decisions-log item 273).
- **Easy builds a network.** Once its core is vouched for, the built-in operator commissions
  it and lays a buried cable to the nearest Stake inside the core's holding that it may vouch
  for, then vouches for and commissions that Stake, writing each round only what is still
  missing. A new test arm, `never_commission`, plays Easy without it, to measure what the
  network is worth (decisions-log item 271).
- **Your network on the map.** Your cables are drawn as lines between their Stakes, solid while
  whole and dashed with a cross where they are cut or not yet laid, and each mark your Sentries
  hold is a line from the marking Stake to the stranger. Nobody else ever sees your cables, even
  once their fog lifts. In the editor, a cable is two clicks on Stakes, and a Stake's visit menu
  offers to put it on the roll by hand where its grade shows a vouch, or to strike it where it
  shows a commission; the Ledger decides each (decisions-log item 269).
- **The Ledger checks your network.** Before the Push it refuses a cable whose run leaves the
  holding of the Build Stake that lays it, and a commission at a Stake your commander cannot
  have vouched for by hand first. It warns when a Stake on your roll is joined to nothing, when
  a Stake rests on the network by one cable, when a cable would run under one of your own
  buildings, and when a Sentry's arc covers a cable run your drones will work on. In the Push, a
  cable your drones cannot finish says why, once, where its first gap is (decisions-log item
  268).
- **Sentries share what they see.** A Sentry at a Commissioned Stake can mark a stranger it
  challenged and got no answer from, and every Sentry on the same network that runs the marking
  rote can then fire on that stranger inside its range, even outside its own arc. The library's new `sentry.mark` rote does
  this; your feed says when one of your Sentries posts a mark (decisions-log item 267).
- **Lay buried cable and put Stakes on the roll.** A Build Stake can lay a cable between two of
  your own Stakes inside its holding: name the two Stakes, and its build drones dig the run,
  lay the cable two voxels under the ground and cover it, a voxel at a time. Your Keybearer can
  commission a Stake it has vouched for by hand, putting it on your roll, and strike it off
  again. Two Stakes on the roll joined by whole cable are Commissioned. A cable is cut only by
  a blast, a charge or an enemy's dig that reaches it, and you are told once; the Stakes beyond
  the cut work as Vouched until drones lay it again, if the Build Stake rebuilds what is
  destroyed. Your own digs leave your cable alone, and no enemy sees your cables (decisions-log
  item 266). The Ledger prices each cable at the most its Stake's holding can lay, so a playbook
  that lays one can be sealed, and it may warn that you spend more than you are likely to have
  (item 270).
- **A Sentry says when it reads a challenge.** Your feed tells you when one of your Sentries'
  challenges has run its time, and whether the contact answered: "A Sentry of seat 0 challenged
  another seat's Raider, and no answer came." (decisions-log item 264).
- **Keep a rote you wrote.** Each rote in the rule list has "Save this rote to your library":
  name it, and from then on "Install a rote" offers it in every match you start from the lobby,
  beside the rotes the game ships. Your library is a folder beside your saved matches, not the
  game's own (decisions-log item 263).
- **See and press a Stake's holdfast.** Each beacon on the map carries its holdfast mark: the
  grade in force, lit (an enemy's too, where you see it), a hollow mark when its pressed grade is
  higher, and a pip on your own Stakes the Ledger has entered and no hand has vouched. A
  beacon's heading says it in words, Visit & change offers "Vouch for this Stake by hand" where
  the pip shows, and New match lets you pick the first round's setting (decisions-log item 262).
- **A Sentry that knows its own.** The library gains `sentry.kin`, a Sentry rote that fires on
  what moves and does not answer, and otherwise holds fire while one of your own units answers
  its challenge (that order since decisions-log item 265, so a friend in the arc no longer
  silences it against a stranger); install it at a vouched Stake from the editor's "Install a rote". Once its core may be
  vouched, the built-in opponent vouches for it and runs the rote there (decisions-log item 261).
- **The Ledger checks a vouch before the Push.** It refuses a vouch at a Stake it has not yet
  entered, warns when a rote's cards need a grade their Stake may not have when the rote is
  installed (with a Fix that vouches first), says in the playbook's prose what a rote does at
  each grade, and no longer warns about a Sentry whose rote spares its own seat's units
  (decisions-log item 260).
- **Vouch for a Stake, and let a Sentry challenge.** A playbook can vouch for a Stake by hand
  (the visit's new press row), once the Ledger has entered it at a settlement; a vouched Stake's
  Sentries can run cards that challenge what they see, holding fire for their own seat's units
  and firing on what does not answer. A card the Stake's grade does not allow is skipped, and the
  feed says so once. The newcomers' Probation match starts its founding Stake vouched; a
  standard match starts cold. The map's marks, the lobby's choice of the first round and the
  editor's help for all of this come in later changes (decisions-log item 259).
- **See a Sentry's arc, and turn it from the map.** A Sentry's arc, the ground it fires over,
  is drawn on the map during the Push and in the editor, where each planned Sentry's arc is
  drawn too. A click on one of your Sentries offers to turn it to face north, east, south or
  west (decisions-log item 256).
- **Install and edit a rote in the editor.** A beacon's Visit & change menu offers "Install a
  rote", listing the library's rotes. Each card of an installed rote can be relabelled, given
  another reading or action, moved up or down, copied or removed in the rule list, and a
  Sentry's facing, on its Build target or on a turn, is a choice of north, east, south or west
  (decisions-log item 255).
- **Every row of a visit counts toward the playbook's size budget.** A row that turns a
  Sentry, recycles or queues a structure, sets a priority or removes a Build target now costs
  one size unit, as rows that carry cards or targets already did, so a playbook on the budget
  holds at most 127 rows and the seal inspection stays quick (decisions-log item 254).
- **Return fire is announced at each Push.** An asset that answers fire under Return Fire says
  so again in each Push it does it, even at the same attacker it was answering when the last Push
  closed, and the announcement names the target it fired on (decisions-log item 253).
- **Easy plans its round without wasted picks.** Easy, the built-in operator, now cuts its
  shortlist again after it funds a goal, not only after a guard or Survey post, and leaves out
  any candidate it would certainly refuse (a second stepping stone, a goal of another template,
  a second post, something it can no longer pay for). Its Survey post now goes up in round 2
  beside its first stepping stone, where it used to wait for round 4 (decisions-log item 252).
- **Recycle a structure from the map.** A click on one of your own structures offers "Recycle
  this structure", which adds a visit to the beacon it is homed to with the row that recycles
  it. The gateway composes the visit through the new `compose_recycle_structure` method, since
  the view does not say which beacon a structure answers to (decisions-log item 251).
- **Turn a Sentry no Build target holds.** An install row's turn finds the visited beacon's own
  Sentry by its column, whether or not a Build target still holds it, so a Sentry left standing
  by a mandate switch can be turned too; before, the turn failed `no_such_machine` once the
  target was gone. A paused frame a Build row adopts again takes that row's facing. The Ledger
  reads a turn, a recycle or a Build settings row as reaching a standing Sentry only at a visit
  to the beacon it is homed to, as the Push does. The new scenario
  `turn-the-sentry-to-a-sighting` shows a rule that turns a Sentry toward an enemy the core
  sights (decisions-log item 250).
- **Recycle a structure on site.** A visit's new row, `recycle_structure`, recycles one of the
  visited beacon's structures, named by its column, in 2.5 s, for half its remaining value, and
  takes its Build target with it, so nothing buys it again; a Resonance Spire can be recycled and
  queued again. Recycling a beacon now recycles its structures with it, refunded, instead of
  leaving them as ruins. The Ledger warns when a recycle's column holds nothing to recycle
  (`W0503`), lets a playbook recycle its Spire and queue a new one, and offers to recycle a
  standing Sentry whose arc covers the seat's own ground (decisions-log item 249).
- **A seat whose Keybearer dies is defeated.** Nobody comes back: the respawn, its delay and
  the death counter are gone, its Stakes go dark with it, and the match ends at once when one
  seat is left. A playbook no
  longer carries an `on_death` block, and the `cmdr_deaths` condition is retired; a playbook
  that still writes either is refused (`E0003`) with a one-click fix that deletes it. Saves and
  replays from earlier builds do not load (decisions-log items 229, point 68, and 235).
  `gamectl match tally` gains `eliminated`, the seats eliminated with their ticks, and
  `gamectl scenario run` accepts a last segment cut short by the match's end and fails a
  scenario whose match ends with segments still listed.
- **The Sentry's schema and rules rows, ahead of the Sentry.** A playbook's schema gains the
  `install_rote` interface row with a rote and its cards, and the rules table (revision 9) gains
  the Sentry, the row's interface time and the rule that a Sentry never fires on its own seat's
  Keybearer. Nothing reads them yet: a playbook that writes the row is refused (`E0031`) until
  the Sentry itself lands (decisions-log item 237).
- **Easy plans around its guard post.** When Easy funds a guard or Survey post, it now picks the
  round's other goals from those that still fit the time the post leaves, where before goals
  that no longer fitted could crowd out one that did (decisions-log item 238).
- **The Sentry.** A Build row can raise a Sentry, a gun that fires only when a card of its rote
  says so: at whatever moves in the quarter it faces, its own seat's drones included, and never
  at its own seat's Keybearer. A unit that stands still in the arc is not seen. An
  `install_rote` row, on site, writes the Stake's rote and turns a standing Sentry; a Sentry
  rebuilt after it falls keeps the way it was turned. Installed rotes are saved, hashed match
  state, so the snapshot's version moves to 18 and an earlier build's save does not load. The
  verifier retires `E0031` and adds `E0115` and `E0516`. The editor and the map's arc come
  with the slice's later changes (decisions-log item 239).
- **A Build target composed on the ground.** The gateway's new `compose_build_target` answers
  the Build target for one clicked column, standing on the ground and judged against the
  beacon's sphere, for any blueprint that stands on one column. A seat that does not draw the
  map can now place one (decisions-log item 243).
- **Plain words.** The game's radio and trust rules, and the project's own process, are written in
  the plain words of a new terms guide, `docs/design/terms.md`: static, false reports and
  overhearing for radio interference, the kin mark, touch to change, skeptical review. Words
  only; no rule changed (decisions-log item 244).
- **Easy raises a Sentry.** The built-in operator raises one Sentry beside its core from what a
  round leaves over, facing where none of its own units walk, turns it when that changes, and
  recycles it when no way is left clear; the Ledger's arc warnings now read a core's own mining
  as the sim does (decisions-log item 245).
- **One building per column, and every wait told.** A Build target on a column a beacon or a
  structure stands on, of any seat, waits instead of being bought, and no target waits on its site
  silently: a new event, `build_target_blocked`, says once why a target waits, and a beacon's Build
  list says it too. A FILL target on a beacon's column no longer drains its site fund for ever,
  the editor's click on the ground asks the gateway for the target on that column, and the Ledger
  warns of a target on one of your own beacons' columns (`E0422`) and of two targets one step
  writes on one column (`W0714`) (decisions-log item 246).
- **A Build target stands on the ground.** A structure is built on the ground of its target's
  column as the ground lies when it is bought, whatever height the target names, so none floats,
  is buried or stands out of a drone's reach; the height written is the level terraform works the
  ground to first. A seat holds one target other than a wall per column, and a removal or a
  Sentry's turn finds it by its column. A beacon is not placed on a column any building stands on,
  a target waits while a wall tops its column, and your own wall passes over the column of your
  own target inside it (decisions-log item 247).
- **The rote library.** `library/rotes/sentry.basic.jsonc` is the Sentry's basic rote as a file
  you can open: one card, fire on motion in the arc. It is the rote a Sentry runs where nothing
  was installed, and an `install_rote` row takes it as written (decisions-log item 242).
- **The Ledger's arc warnings.** The verifier warns when a Sentry's arc may cover the ground
  your own units walk: one of your beacons (`W0710`), the haul between a Mine beacon and its
  seam (`W0711`) or a Build site and the way to it (`W0713`). It reads the Sentries that
  already stand as well as those the playbook raises or turns, and on a row it offers a Fix
  that turns the Sentry to a facing clear of all of them. A fourth warning, for the commander's
  route (`W0712`), is raised only under a rules table whose Sentries fire on their own
  Keybearer, which the shipped one does not (decisions-log item 241).
- **The Sentry in the recap and the view.** A seat's recap says, for each of its own Sentries,
  where it stands, the card that fired, the card's reading and how often it opened fire on the
  seat's own units and on other seats'. In a Probation match the first time a Sentry fires on
  its own seat's unit brings a Ledger memo that says why. The view feed carries the way a
  Sentry faces. A Sentry's "opened fire" is now announced each time the gun opens after
  resting and at each Push, so every round's recap tells that round's fire. The save's format
  version moves to 5; a version-4 save still loads, and its recap says the count of Sentry
  fire was not kept (decisions-log item 240).
- **Easy no longer guards after its commander's death.** A defeated seat plans no further
  round, so the built-in operator's guard post "after the commander died" could never be
  placed and is removed; it still weighs the post by the threat of the armed enemies in sight
  inside its core's sphere, and its "why" says only that (decisions-log item 236).
- **Experimental: the external seat.** `gamectl match new`, `call`, `submit`, `brief` and `serve`
  let a program outside the game play one seat of a headless match against the built-in
  operator, with a seat's rights and no token. The commands and their output may change in any
  release. The game itself is unchanged: the lobby does not offer the seat, and no AI runs
  inside the game (decisions-log item 231).
- **Experimental: a match is counted from its folder.** `gamectl match tally` replays a match
  played through the external seat from every seat's sealed playbooks, holds the replay to the
  match's own chain, and prints every event counted by round, seat and kind. It is the folder's
  keeper's command, with no fog, and not the seat's (decisions-log item 234).
- **A match replays from its sealed files.** The scenario format gains the `sealed` seat kind,
  which seals a folder of a match's per-round sealed playbooks through `submit_plan` again, and
  the optional `segment_lengths_ms` key, a match's segment length list. A match played through
  the external seat is kept as a scenario by copying its folders (decisions-log item 232).
- **`gamectl arena`.** `gamectl arena <file> --seeds <file>` plays a scenario's seats against
  each other as contestants (a playbook, the built-in operator or the safe playbook; two or
  three), every seed once from every seat, and writes who won how often and from which seat
  (`--format json`: `pharmakos.arena-result.v1`). Match-ups written for it live under
  `scenarios/arena/` (decisions-log item 233).

## 0.3.0

S3, authoring: the build S3's close carries (decisions-log items 224 to 226). Unsigned zips for
Windows x86_64 and Linux x86_64. It holds the three earlier stages as well:

- The walking skeleton: one local match end to end against the built-in operator on Easy, in the
  Godot client and headless, deterministic and replayable bit for bit on Windows, Linux and macOS.
- S1, the economy (decisions-log item 143): one power grid per seat, finite seams, the Build
  mandate's full settings, targeting by description, and the verifier's money and time checks.
- S2, destruction and combat (decisions-log item 155): walls, autocannons and mortars, raiders
  and demolition charges, the Defend and Attack mandates, craters, and repair and salvage of
  wrecks.

New in S3:

- **Probation**, the lobby's one-click match: a player against Easy on seed 20, the 3 / 5 / 8
  ladder, untimed Lulls, and a **Playtest mode** checkbox, off by default.
- The wizard's **guided first pick**: one template marked as the place to start, with the
  gateway's reason, and the other templates still listed.
- The **size meter** under the editor: the playbook's size units against the budget of 128.
- The **rule list**: each rule a sentence with chips you click and type into, the verdict on the
  row; the W0702 connector between a rule that can never fire and the rule that shadows it, and
  dragging to reorder; a condition built through the picker (family, predicate, parameters); and
  an entry the seat cannot use yet greyed with a lock and its reason.
- **Save and Load** of JSONC playbooks, comments kept; a file holding a construct outside the v1
  vocabulary (a `set_flag`, say) is refused on Load with its code and pointer.
- **The first licence**: running Generators on two vents at a settlement awards the Resonance
  Spire's licence, with a recap line and the first-licence memo. A `toward` step places a
  stepping-stone beacon toward a named vent. The Spire is queued at a beacon (one per beacon, the
  verifier refusing a second), widens the core's sphere when it is built, and the sphere returns
  to its base radius if the Spire is lost.
- The Ledger's **memos**: a power shortfall, the first licence and the commander's first death.
- The **playtest survey** and **Export playtest bundle**: the survey's three questions, the
  metrics and the client's diagnostics log in one file you send by hand, with no playbook, draft,
  notebook or cache file and no network.
- Pathing in the sim and the travel estimate the verifier and the editor show, certified within
  their gates; the verifier's FULL inspection within its time at the size budget.
- A Survey's scout count, a Mine's dig depth and its pillar spacing can be set to 0 by an edit
  row, and `clear_protected_areas`, `clear_protect`, `clear_avoid_areas` and
  `clear_probe_areas` empty a beacon's lists. **A hand-written file that wrote one of those
  three numbers as 0 in an edit row now sets it to 0** (before, the 0 did nothing), and in a new
  beacon's or a switched mandate's settings the 0 is now charged one field.

## 0.1.0-dev+skeleton

The walking skeleton: one match end to end, headless and in the client.

- A deterministic 20 Hz sim with an integer world, destructible voxel chunks and a per-tick
  state hash that replays bit for bit on Windows, Linux and macOS.
- Playbooks as typed data: the verifier's seal inspection, plan-core's canonical JSONC,
  and the Lull and Push rounds with beacons, mandates and programs.
- The Seat Gateway on localhost with per-seat tokens, the fog filter, saves and resume.
- The built-in operator on Easy as the opponent, with its templates in `library/`.
- The Godot client: the lobby, the watch rig, the playbook editor and its template wizard,
  and a Credits screen.
- `gamectl`: `verify`, `schema`, `docs`, `scenario run`, `seat doctor` and `host`.
- Unsigned zips for Windows x86_64 and Linux x86_64. No signing, no notarisation and no
  macOS build yet.

S1, the economy, added to the same development builds:

- One power grid per seat: a deficit sheds only a beacon whose shedding relieves it, and a
  priority raise on site relights a dark beacon when a lower one can be shed.
- A beacon's deploy is paid as it starts and refunded in full if it cannot finish.
- Finite seams, mined to a depth the playbook sets.
- The Build mandate's full settings, with build drones fabricated for the work in hand.
- Targeting by description: "the nearest heat vent you do not cover yet", ranked by travel when
  the step starts, with the editor's chips, the map's vent menu and the Lull's "This round"
  sentence.
- The verifier's money and time checks: the `$` and `kW` projection, the interface times, and a
  lower bound on walking against the coming segment.
- A first Lull of 10 minutes and later ones of 5, and Easy playing under the new rules.
