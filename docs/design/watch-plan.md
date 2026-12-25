<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The watch pass: encounters, camera, sound and commentary — plan

**Drafted under decisions-log item 277**, from the owner's words of 2026-12-04, quoted there. The
main session played `v0.4.0-m1` on screen while the owner watched; the owner asked for a longer
match in which Easy reaches the player, and on hearing that no match against Easy on the lobby's
map produced a tower encounter, said to keep improving, naming camera work, sound and commentary.
This plan turns that into lanes. Every engineering call here is the main session's, **decided; the
owner can veto**. No dates are given. The reviews that shaped it are AI reviews, not independent
review.

## 1. What is wrong today, as the demo showed it

1. **No encounter.** On the lobby's map (seed 20; the player's core at (188, 28), Easy's at
   (24, 359)), Easy raids only an enemy beacon it saw within `verifier.reach_memory_ms` (180 s of
   game time) when it seals, and its scouts' sighting is always older than that by the next Lull,
   so in ten rounds it never raids. Item 154 (2) ruled "Yes, Easy raids (Recommended)", with a raid
   possible by round 2 or 3 in Probation: today's Easy falls short of that ruling.
2. **Nothing to watch.** The camera stays where the player left it or follows the commander, who
   mostly stands still. A Push is minutes of small shapes and a scrolling event list.
3. **Silence.** The client plays no sound at all.
4. **No voice.** The feed reads as a log, not as someone telling you what is happening.
5. **Three rough edges.** The round 1 "Notice of fire" memo is shown in every later recap (by
   contract: the recap lists the memos of the match so far, `gateway.proto`'s `ledger_memos`); a
   cable is drawn one pixel wide, as a straight line that hides under any rise between its
   beacons; and the arc warnings (W0710, W0711, W0713, W0715) speak of "a basic Sentry" because the
   verifier never reads the cards a Stake's rote carries, so a Sentry running `sentry.kin` is
   warned about as though it fired on its own.

## 2. The end state

The owner plays (or watches) a Probation match, with the `--rounds` launch option if an encounter
needs more than three rounds, and without being told where to look: sees Easy's raiders arrive and
the towers fight them; hears the shots, the blasts and the builds; reads one caption at a time
saying what just happened; and the camera is where the action is. The owner's verdict at that
review decides what comes next.

## 3. Lanes, in order

Each lane is a pull request, reviewed by risk (AGENTS.md section 6). W2, W3 and W4 all touch
`godot/scripts/{lobby,vista,strings}.gd` and `crates/client-gdext/src/{rig,bridge}.rs`: those are
shared files, sequenced, and the lanes run one after another. Every lane that changes `godot/`
runs `cargo xtask package` before it merges (AGENTS.md section 9).

### W1 `meet`: Easy raids where it last saw you (the operator; two reviews, for its record; decisions-log item 278)

- When Easy holds no fresh sighting of an enemy beacon but has seen one before, and its Survey
  post already stands beside its core, it raids **the place it last saw the nearest one**, as a
  voxel target: a beacon by name needed a fresh sighting at the seal (`E0418`; since M7's `reach1`,
  decisions-log item 355 (1), the Ledger warns of an old one instead, `W0720`, and Easy is kept as
  built), a voxel needs none,
  and raiders sent at a voxel fire on any enemy the seat sees in their reach on the way and on
  arrival (`crates/sim/src/attack.rs`). Its staging is already its post's own site at home. The
  ruled order stays first: the Survey post goes up, and the last-seen place is raided only when
  its scouts have not refreshed the sightings. It is not new tuning, and it moved no golden and no
  nightly band (item 227, point 35).
- **Measured** on Probation's seed with seat 0 playing a committed playbook that raises a
  `sentry.kin` Sentry at its core and a second facing Easy's approach (the demo's own): per round,
  when Easy first sights the player, when its raid is sealed, launched and arrives, and Sentry
  shots at strangers. Measured as merged: Easy's raiders launch in rounds 7 and 8, and the
  player's Sentries mark and fire on Easy's units in rounds 4, 7 and 8.
- **Not in W1, and held:** facing Easy's Sentry toward the enemy would reverse item 245 (12), the
  owner's "Keep the rear guard (Recommended)", so it is brought to the owner and not built. Nor
  does W1 change where Easy surveys: its far half already holds the player's core on this seed, and
  aiming it better would need where the cores lie, which no wire answer gives (rule 3).

### W0 `place`: where each event happened (the gateway and the client's decoder; two reviews)

- The feed's `Event.at` (`gateway.proto`) is declared and never filled: the gateway keeps an
  event's place only to filter fog. W0 sends it wherever the viewer may know the place: a world
  line's own place, which fog already shows only to a seat that owns the thing, saw the place or
  has its fog lifted; and a private line's place only where its seat saw that place as the event
  happened, or its fog is lifted. So a seat's own machine's shot, mark or challenge and its own
  cable's cut are placed where its sensors saw them, and a kill its shell's splash made out of sight, a credit for an asset
  destroyed far away and a charge lost at a wall it never reached are told without a place
  (decisions-log item 279).
- It moves the last Push's saved events (`surface/last_push.rs`; the save's format version), the
  feed and event-log goldens, and the client's `EventRow` and its decoder (security class).
- It comes before W2, W3 and W4, which place what they draw and play at `Event.at`.

### W5a `arcs`: the arc warnings read the rote (the verifier; two reviews)

- A Stake is spared when both the rote the snapshot holds there and every rote a row installs
  there spare the seat's own units (`sentry.kin` and `sentry.mark` do), read at the grade the
  row's vouch raises. A warning that stands says which rote the Sentry runs until the install row
  runs, since the window before it is a real risk. The four warnings' words stop saying "a basic
  Sentry" where the rote is another.
- Re-blesses the verifier report goldens, and may move Easy's goldens.
- Built (decisions-log item 280): a row at a Stake the file does not name is read at every
  Stake, and a rote whose cards cannot be read is read as one that may fire. The first row of
  the route that installs a sparing rote at that Stake by its name ends the window: a facing
  written at that row or after it is not warned on, and a warning on one that may come first
  names the row.

### W2 `director`: a camera that finds the action (the client; two reviews, since it adds a line
to AGENTS.md section 3 rule 4)

- A **Director** toggle beside Follow and Whole map, on by default in a Push. It reads only what
  the seat is shown, its own fogged feed and view (the decided Push camera rule: the camera shows
  only that seat's vision): the feed's events at `Event.at`, and in the view, an enemy unit coming
  into sight, a shell, a hit-point drop between two frames as sent. It picks the most interesting
  recent one under rules written as data in the client (a priority per kind, a minimum hold so it
  never cuts twice a second, a glide for near moves and a cut for far ones, a slow drift over the
  player's base when nothing happens).
- It decides nothing about the game: it reads what the gateway sends, as the view does, and rule 4
  gains its line. A click or a key by the player hands the camera back at once, and the director's
  own moves are not counted as the player's by Playtest mode (the `moved` signal).
- The director camera leaves AGENTS.md section 11's "Also out" list on the main session's reading
  of the owner's words (item 277; the owner can veto), and the spec's "Roadmap" line for the
  auto-director is superseded there.
- Built (decisions-log item 281): the choice is the bridge's `director.rs`, which gathers sights
  into scenes it holds and leaves by priority, its timing the pacer's clock and its moves the
  camera rig's. It is on at the start of each Push unless the player switched it off earlier in
  the match or chose Follow, and a click, a key, a camera move, Follow or Whole map hands the
  camera back.

### W3 `sound`: the match is heard (the client; two reviews, since rule 4 gains a line)

- Every sound is synthesised by the client from code: no sound file is fetched or shipped, so no
  licence question arises (section 2.7, item 3 allows synthesised output; recorded CC0 or CC-BY
  sounds may replace any of them later). The waves are made in `client-gdext`, where floats are
  allowed and a byte golden can pin each sound; GDScript only plays them.
- What is heard comes from what the seat is shown: shots, hits and building from the view (a new
  shell, a hit-point drop, a structure going up), blasts, kills, placements and cables from the
  feed's events, each placed in 3D. The buses, the polyphony cap and the pooled players follow item
  3; a master volume and a mute in the lobby. The checks that run with no audio device use Godot's
  dummy driver. Music is left out.
- Built (decisions-log item 282): eight sounds, each whole-number arithmetic and pinned by its
  digest, heard from the feed's placed rows and the view's changes in a Push, played in 3D from
  pools of players on the SFX bus.

### W3b `gunfire`: every shot is heard (the proto, the gateway and the client; two reviews)

*Superseded in part by decisions-log item 289: a shot is told to a seat that saw it fire, by the witness rule, in place of the half-second window below.*

- A direct-fire gun's later shots are not heard by W3, because the sim tells its opening on a
  target once and it makes no shell. A view entity gains the word that its gun fired since this
  viewer's last page, filtered by the fog as the entity is, and the client hears it as a `shot`
  (decisions-log item 282 (5)).
- Built (decisions-log item 283): the word is `ViewEntity.fired`, true when the asset's weapon
  fired between two of this viewer's listings that both showed it, told in a Push only and
  heard at the gun.

### W4 `voice`: commentary (the gateway's strings, the wire and the client; two reviews)

- A **caption**: for the kinds that matter to a watcher, the gateway's string table gains a line
  written to be read over the vista, in a new field beside `text` (which Easy reads and which stays
  as it is), with the viewer's own words filled in when the feed is read ("your Sentry", "Easy's
  raider"), since one event's caption differs by who reads it. A caption is built only from what
  that viewer was shown: "Both raiders that reached your core are down", never "Easy's raid breaks
  off", which the fog keeps from the player.
- The client shows one caption at a time in large type over the vista, held for a few seconds, and
  picks it by the Director's priorities, so the camera and the caption agree.
- This brings the one-way engine chatter of section 2.7, items 14 and 41, forward from S5 (item 154
  (2) had kept it there), and adds a narrator's voice beside the crew-talk framing those items
  ruled: the main session's reading of "commentary" (the owner can veto). Captions go to the
  lobby's human seat; a test pins that Easy reads none.
- Built, W4 (decisions-log item 286; its merge held for the owner's word on the commentary form):
  `Event.caption`, written per reader at read time from facts kept at publish, to the human
  seat's own client alone; the narrator shows one at a time, ranked by the director's
  priorities.

### W5b `memos` and W5c `cables` (W5b two reviews, the save and the wire; W5c one)

- **W5b:** the recap marks the memos issued at this settlement and folds the earlier ones under
  "Earlier notes"; `LedgerMemo` gains the round it was issued in, and the save carries it.
- Built, W5b (decisions-log item 285): this settlement's memos stay under the memos' heading and
  the earlier ones are listed apart under "Earlier notes:" (the split is the mark); a memo an
  older save restored with no round is listed as such; the recap names the round it settles; saves
  move to format version 8.
- **W5c:** a cable is drawn as a ribbon draped over the ground of each column it crosses, read from
  the view model; the line from a marking Stake to the unit it marked, already drawn, pulses. A
  pulse along the cable itself waits for the view to say which cable carried a mark, since working
  that out would put a network rule in the client.
- Built, W5c (decisions-log item 284): the ribbon lies over each column of the cable's run,
  walked as the sim walks it, where the client holds its ground, and a mark's dashes run to the
  unit.

### The replay of the demo

Once W1 has merged, the main session plays the demo on screen again on that build, so the owner
sees an encounter without waiting for the rest; and again after the other lanes, for the verdict.

## 4. Left out of this pass

Music; recorded sound; spoken commentary; a cinematic replay; any change to the rules table's
values; Easy's Sentry facing the enemy (held, W1). Each is a later lane if the owner asks for it.
