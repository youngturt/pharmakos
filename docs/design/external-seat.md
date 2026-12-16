<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The external seat

**Experimental.** A program outside the game can play one seat of a headless match through
`gamectl match`. The commands, their output, the bridge's framing and the three files the commands
keep in a match's folder (`external.line`, `external.lock`, `result.json`) may change in any
release until v1.1 publishes the gateway. This page says what exists today; the decision behind it
is decisions-log item 231.

The game never starts, calls or pays for the program. The program starts `gamectl`.

## What the seat is

One seat of a local match, with exactly a seat's rights:

- the `gp.api.v1` methods under the scopes `observe`, `plan`, `plan.submit` and `docs`. They are
  the `Method` enum of `proto/gp/api/v1/gateway.proto`, which says each one's scope and params;
  no reference of them is published before v1.1. `get_schema` and `get_vocabulary` describe a
  playbook, and `gamectl docs` prints the playbook reference and every diagnostic;
- what that seat may see, and nothing else: the fog filter is the gateway's, as for every client;
- a call budget, counted **in each process** (below);
- a line in the match's audit log for every call.

It has no token, no socket and no `admin` scope. Every other seat is the built-in operator
(Easy). The match moves when the seat says it is ready, and by nothing else the seat can call.

## A match is a folder

```sh
gamectl match new --dir <dir> [--seed <seed>] [--seats <n>] [--seat <n>] [--rounds <n>]
```

makes the folder and starts a match in it, in round 1's Lull. Defaults: seed 1, two seats, the
outside seat is seat 0, three rounds, Pushes of three, five and eight minutes of game time. One
folder holds one match. The folder holds the match's saves, every seat's sealed playbooks, the
replay chains and the audit log, in plain files, and one line of text, `external.line`, which is
how later commands find the match again. The commands take up only the match they started; a
folder that holds some other match (the game's own data folder, say) is refused.

**The folder is not secret from the program that plays it.** After every command it holds the
match's save, and a save is the whole world with no fog and every seat's playbook for the round
being planned: the built-in seats plan as a Lull opens, so their orders for this round are in
that file before the outside seat has sealed its own. It also holds every seat's sealed playbooks
of the rounds already played. A program that reads the folder has read what its seat is not told.
Results from such a run are development evidence and never proof.

## One command, one call

```sh
gamectl match brief  --dir <dir>
gamectl match call <method> --dir <dir> [--params <file>]
gamectl match submit <playbook.jsonc> --dir <dir>
```

(`gamectl match tally` is the folder's keeper's and not the seat's; "Counting a match", below.)

- `brief` prints what the seat is told this round: the answers of `get_status`, `get_recap`,
  `get_briefing`, `get_map_summary`, `list_beacons` and `get_economy_forecast`, each under its
  method's name, in the gateway's own words.
- `call` makes one call and prints the whole JSON-RPC response. `--params` names a file holding
  the call's params, one JSON object.
- `submit` is `submit_plan` with the file's text. The answer carries the verifier's report.

Each command takes the match up from its save, acts, and puts it down again. One command at a
time holds a match: while one runs, `external.lock` is in the folder, and a second command is
refused. A command that was killed leaves that file behind; remove it once no `gamectl` is running
there.

A round goes: read (`brief`, and any other read), write a playbook, `submit` it, then

```sh
gamectl match call set_ready --dir <dir>
```

That command answers, and then the host seals every seat's orders and plays the Push, with nobody
in control. The next command finds the next Lull, where `get_recap` tells the round just played.
A seat that says ready without a playbook the verifier accepted is filed its safe playbook, as a
player who lets the Lull run out is. Ready is not saved: say it in the command that should play
the Push.

When the last round has played, the match has ended. The command that played it writes the seat's
last recap to `result.json` in the folder. From then on `brief` prints that file, under a heading
that says so, and every other command says the match has ended. Whether a match has ended is the
gateway's word, never the file's: a `result.json` in the folder of a match that is still being
played is not read.

The recap is written before the match's end is. A command that is killed after the last Push, or
cannot write `result.json` (exit code 4), leaves the match as it stood before that Push: the next
command plays it again, to the same end, and writes the recap then.

## The bridge

```sh
gamectl match serve --dir <dir>
```

answers calls on standard input until it ends: one JSON-RPC 2.0 request a line in, one response a
line out, in order. It is for a program that plays many rounds without starting a process for
each. A line is at most 262 144 bytes. A line that is not a request is answered under a null id
and the bridge goes on. After the answer to `set_ready` is written the Push plays, so the next
line is answered in the next Lull or at the match's end. No answer holds a line break by any
reader's rule: every control character, and U+2028 and U+2029, is written escaped.

## The call budget

A process may make 1 200 calls in one Lull; a call past that is answered `RATE_LIMITED`. The
count is the process's, so:

- the bridge is held to it. A bridge that has spent the budget is refused every call for the rest
  of that Lull, `set_ready` included; end it, and then start another or say ready with
  `gamectl match call set_ready` (a command run while the bridge still holds the folder is
  refused, exit code 2);
- the one-call commands are each a process of their own, so the number does not bind them. They
  are bounded by the cost of starting a process.

After 64 refusals in a row, or 1 024 in all (lines that are not requests, and calls past the
budget), the host stops reading: the bridge ends with exit code 3, the match is put down, and the
next command or bridge goes on. A program stuck in a loop is stopped that way, and one process's
refusals add at most 1 024 lines to the audit log.

Every command also plans the built-in seats again as it takes the Lull up (they arrive at the same
playbooks), which adds their calls to the audit log beside the command's own.

## Exit codes

`gamectl --help` lists them. For these commands:

- **0**: the call was answered.
- **3**: the answer is no. The gateway refused the call or the verifier refused the playbook
  (the answer is on standard output); or the match has ended; or the bridge ended because the
  host stopped reading (the reason is on standard error).
- **2**: the folder cannot be used as given. It holds no match; another command holds it
  (`external.lock`); `new` was given a folder that already holds a match; a file could not be
  read or is too long; the gateway would not open the match because of what it was given.
- **1**: the command line was wrong.
- **4**: the host stopped on a write it could not make, or the gateway could not open the match
  for a reason that is not the caller's; the seat's last recap could not be written or was
  refused (the match is put back, and the next command plays its last Push again); or the
  bridge's own standard input or output failed. A call that was answered before any of these
  still prints its answer on standard output.

A harness that runs one command at a time never meets a held folder; one that does has a command
still running, or one that was killed.

## Keeping a match

A match's folder holds what replays it: `seats/<seat>/sealed/<round>.jsonc` is what each seat
sealed in each round, and `replay/<round>.hashes.txt` is the chain the round wrote. The scenario
format's `sealed` seat kind seals those files again, round by round, through `submit_plan`, so a
match worth keeping is committed as a scenario by copying the `sealed/` folders and the chain
(`scenarios/README.md`, "A `sealed` seat replays what a match sealed"). A match `match new`
started took the rules table's segment lengths (its `match.json` holds an empty list), so its
scenario states them whole in `segment_lengths_ms`. `scenarios/s4/sealed-replay.scenario.jsonc` is such a match.

## Counting a match

```sh
gamectl match tally --dir <dir>
```

**This is not the seat's command.** It is for whoever keeps the match's folder. It seals every
seat's sealed playbooks again, round by round, through `submit_plan`, plays the rounds the folder
holds a chain for, and holds the chain the replay wrote to the folder's own, byte for byte. Only
then does it count: one JSON object, `pharmakos.match-tally.v6`, with the match's values, the
rounds replayed, how the match ended when it has, `seats_played` (`outside` for the seat played
from outside, `built_in` for each seat the built-in operator played at Easy), `events_dropped`,
`eliminated`, `shots`, `holdfast`, `network`, `study`, `tampering`, and `counts`, one line for each round, seat and event kind that occurred
(`{"round": 1, "seat": 0, "event": "plan_sealed", "count": 1}`).

`shots` is what S4's plan (section 7) asks the play harness to measure before slice 1 closes
(decisions-log item 258). The feed carries no event's value, so the replay keeps the sim's
events whole beside the feed and `shots` counts from them; an event the bus dropped is in
neither, and `events_dropped` covers both. It holds, per seat:

- `sentries_built`: Sentries that stood.
- `own_fire`: losses to the seat's own fire, from the sim's `killing_shot` lines whose victim is
  the firer's own seat's, by round, cause (`commander`, `repair`, `mining`, `pursuit`, `other`),
  victim and firer. A death under a fallen region has no killing shot and is not counted.
- `own_commander_deaths`: the `commander` cause's count, every seat listed.
- `first_sentry`: the seat's first Sentry to stand and how many of the seat's own drones it
  destroyed. The seat played from outside stands in for the plan's newcomer.
- `bystander_credit`: the kill credit the seat's Sentries earned by killing shots on another
  seat's assets while that seat's launched Attack force was not going after the Sentry's seat,
  with how many kills.

`holdfast` is what the plan asks the play harness to measure before slice 2 closes
(decisions-log item 264), counted the same way. `complete` is false when the bus dropped any
event, since a lost line can move every count in it. It holds:

- `challenge`, per seat: the Sentries that stood (`sentries`), how many of them ever had a
  challenge read (`ran_challenge`, from the sim's `challenge_read` lines: a Sentry puts a
  challenge only while its rote holds a card that reads one and Vouched is in force, so these
  are the Sentries whose Challenge card had an answer to act on), the challenges read
  `answered` and `unanswered`, and the shots opened by a card reading `unanswered_in_arc`
  (`fired_on_challenge`).
- `vouching`, per seat: the vouches pressed, the visits that pressed one, their walks
  (`walk_ms`, from the seat's last `step_started`, `visit_ended` or `reflex_cleared` to the
  visit's start, in practice the visit's own step's start) and time on site (`on_site_ms`), in
  game milliseconds; `cut_visits`, those the sim ended with no `visit_ended` (a failed step, a
  rule taking the seat's decision, the Push's end), each closed there; and the visits whose
  every row was a vouch with their walks (`vouch_only_visits`, `vouch_only_walk_ms`). A press
  the record already held tells no line and is not counted.
- `stakes`: every Stake a seat drove (the founding one is not driven by a step), the round it
  was driven, vouched and fell in (`null` when it was not), the rounds it stood Unkeyed
  (`rounds_unkeyed`: up to the round it was vouched in, that round left out; never vouched, up
  to the round it fell in or the last round replayed, both counted), and whether the seat had
  lost a Stake on its column earlier (`redriven`).

`network` is what the plan asks the play harness to measure before slice 3 closes
(decisions-log item 274), counted the same way, with the same `complete`. It holds one line a
seat (`seats`), with times in game milliseconds:

- `voxels_laid`, `laid_dollars` and `drone_ms`: the voxels of the seat's cable its drones laid
  (re-lays included, from the sim's `cable_laid` lines), their price at the rules table's
  `structures.cable_cost_per_voxel`, and the drones' time at them: each voxel's work time
  (`structures.cable_ms_per_voxel`) and the time the drone then waited, for the fund or for
  another seat's walker to leave the voxel. A drone's walk to the voxel is not counted.
- `cuts` and `cut_by`: the seat's cables cut, by what cut them: another seat's edit on the
  cable's run (`enemy_aimed`; no seat sees another's cable, so "aimed" means it landed on the
  line) or beside it (`enemy_stray`), the seat's own shell or charge (`own_blast`) or dig
  (`own_dig`), the ground falling (`collapse`), an edit no seat's (`no_seat`), and `untold`.
  The cause is the edit that took a voxel of the cable in the cut's column; with none, the
  ground fell. The seat itself is told what cut it, and where, only where it saw the cut, and
  then another seat's aimed and stray edits as one cause; out of sight, only that the cable's
  link is down (decisions-log item 288).
- `relaid`, `relay_ms`, `relay_ms_max` and `still_cut`: the cuts made whole again, the time from
  each cut to its cable's next `cable_whole`, summed and the longest (Push time; a Lull is not
  counted), and the cables still cut when the replay ends with both their Stakes standing. A
  cut cable whose Stake falls is forgotten, as the sim forgets it.
- `stakes`, `commissioned` and `never_joined`: the Stakes the seat stood (its founding Stake and
  every one it drove), those it put on the roll, and of those the ones the network never joined,
  for want of a cable or because they fell or were struck first.
- `set_apart` and `out_of_force_ms`: the seat's `stake_set_apart` lines, and the time its Stakes
  stood on the roll while the network did not join them (Commissioned pressed but out of force),
  to the last tick the replay played.
- `cable_waits`: the times a cable target of the seat's began to wait, for any reason but
  `column_claimed`, which refuses a target when it is committed and is not a wait.
- `skips_on_enemy`, `skips_on_enemy_for_network` and `skips_on_enemy_while_set_apart`: the
  times the seat's machines began skipping a card on another seat's contact (never a neutral
  one; a skip is told once, when it begins), of those the ones whose card needs
  Commissioned, and of those the ones told while one of the seat's Stakes stood set apart (a
  line does not say which Stake its machine stands at).
- `friendly_kills_after_fall`: killing shots on the seat's own assets by its own, within 30 s
  of one of its `stake_set_apart` lines.

`study` is what M5 asks the play harness to measure (`study.md`, section 7; decisions-log item
332), counted the same way, with the same `complete`, one line a seat (`seats`); `gamectl
arena`'s result carries it, `shots` and `holdfast` for every match. Each line holds:

- `houses`: the Proving Houses the seat stood.
- `algs`, each with the round whose settlement granted it, in the order granted, and
  `first_alg_round`, the first such round (`null` when the Ledger granted none). The Resonance
  Spire is S3's licence and no step of a line, so it is not listed.
- `lines`: for each line, the proof the Ledger entered on it and the steps it granted.
- `books_clean`, `countersigns`, `benches_lost` and the `loose_lost` proof those benches took
  with them.
- `challenges_passed` and, of those, `challenges_kept`, whose proof was kept rather than loose.
  The sim tells one only at a Stake with a bench on a line still open, once per machine per
  stranger per Push, so the count is proof earned and stops once the seat's lines are complete;
  `holdfast`'s `challenge` counts every challenge read.
- `own_fire_shots`, `own_fire_blasts` and `own_hit`: the House's own-fire log, a card's shot on
  one of the seat's own or a shell's blast with the seat's own inside, and how many of the
  seat's own they held. It is logged only for a machine homed to a Stake with a finished
  House, so a seat with no House reports none; `shots` counts every gun's losses to its own
  fire.

`tampering` is what M6 asks the play harness to measure (`study.md`, sections 3.4, 3.5 and 3.8;
decisions-log item 344), counted the same way, with the same `complete`, one line a seat
(`seats`); `gamectl arena`'s result carries it for every match. Each line holds:

- `machines_stripped` and `stakes_stripped`: the single machines and the whole Stakes the seat's
  commander finished stripping; `strips_broken`, its work that broke before it was done; and
  `first_strip_round`, the first round it finished a strip in (`null` when it finished none).
- `hands_seen` and `log_anomalies`: the marks that put a Stake of the seat's in doubt, for a hand
  seen at work or a House's log that did not match. A strip nobody saw is in neither.
- `scans`, and of those `scans_mended`, which found a machine stripped, and `doubts_cleared`,
  which ended a doubt.

What a count is:

- **A count of feed lines**, read with no fog. The feed has one line an event, except that a
  seat's sighting refreshes of one tick are one line. An event the sim's bus dropped for want of
  room is on no line; `events_dropped` says how many were.
- **The sim's kinds, not the gateway's.** The gateway's own lines (`safe_playbook_filed`,
  `ledger_memo`) say how a playbook came to be sealed. The replay seals the files the match
  kept, so it does not repeat a filing, and those lines are not counted.
- **The seat is the feed's.** For a seat's own events it is that seat. For an event in the world
  it is the owner of what the event is about: `unit_destroyed` under seat 1 is a unit seat 1
  lost. The match-wide kinds (`seat_eliminated`, `final_audit`, `match_ended` and the phases'
  openings) carry no seat (`"seat": null`), and neither does an event about something no seat
  owns; who won and each seat's audit line are in `ending`.
- **Who was eliminated** is `eliminated`: one line a seat, with the tick it was eliminated at
  (`{"seat": 1, "tick": 7429}`), in seat order, for a seat whose Keybearer died or that lost its
  last Stake (decisions-log item 235). It is read from the replayed world's own column, which the
  matched chain hashes, and not from a feed line, so a dropped event cannot shorten it. The list
  covers the rounds replayed, whether or not they ended the match.

What is refused:

- A replay whose chain differs is another match (another build, a file changed since): exit code
  3, naming the round and the line of that round's chain file, and no count.
- A rules table whose hash is not the one the match's `match.json` records: exit code 3, said as
  other rules, before anything is replayed.
- A match with no round played yet, and a folder that holds a later round's chain and not an
  earlier one's: exit code 2.

A match still being played is counted as far as it has got, and goes on afterwards. The command
holds the folder's lock while it reads and leaves the folder as it was.

A program that plays a seat and runs this has read what its seat is not told, as one that reads
the folder has.

## The AI play harness

The folder is not secret from a program that can read it, so the harness gives the playing agent
the commands and not the folder (decisions-log items 231 (8) (b) and 234). It is a tool of the
owner's Claude Code session, outside the game: `.claude/workflows/play-match.js` and two agent
definitions under `.claude/agents/`. Nothing the game ships reads them, and the game never
starts, calls or pays for an AI.

- **`seat-player`** is defined with no tools. It is shown what its seat is told (the text of
  `match brief` and the answers to its calls) and answers with one action: calls to make, a
  playbook to submit, or ready.
- **`seat-runner`** has a shell and a file writer. It writes the one file and runs the one
  command the workflow composes, and returns what the command printed. It never plays, and it
  is trusted (below).
- **The workflow** stands between them and composes every command and every request line.

**The relay carries text as checked data.** The runner is a language model with a shell, so
the player's words and the game's are handed to it as base64: text to copy, not words to act
on. What goes to the game (request lines, a playbook) reaches the runner as base64 to write to
files, a piece at a time, and the command holds each piece and the whole to the `cksum` the
workflow computed before the game reads it. What the game prints goes to files; the runner is
handed it as base64, in pieces, each with its `cksum`, and the workflow checks every piece and
the whole before it decodes anything. A piece that fails is written or fetched again; a relay
that cannot carry a piece in three tries stops the run. Nothing damaged is shown or repaired.
Refusals that could name the folder (a command's standard error) stay with the harness.

**A game command runs once.** The command makes a marker folder before the game runs and skips
the game when the marker is there. So a runner that runs its command twice, or a reply the
workflow cannot read, costs a look at the status file and never a second `set_ready`. The
status file is written whole, carries its own `cksum`, and is read only as whole lines. A run
makes its own scratch folder and stops if the folder is there already, so it reads no file of
an earlier run.

**The player is probed before the match.** It is asked to list its tools and to return a probe
file's text. One that reports any tool other than the structured-output tool the workflow's
answers use, or returns the text, voids the run before a match is started. A run with default
agents has to be asked for (`unseparated: true`) and its result says so. After the match the
workflow runs `match tally`, whose counts the player never sees.

What it does not do, said plainly:

- **The separation is the session's tool list, not an operating system's.** It holds for an
  agent started from these definitions, as far as Claude Code holds an agent to its definition,
  and for nothing else. An empty tool list in a definition is not documented behaviour; the
  definition also names every tool it could find to deny, and that list is only as complete as
  it was when written.
- **The probe is the player's own report.** It catches a definition that did not load or loaded
  with tools; it does not prove a tool the player does not list is absent. Before results are
  recorded in a session, the session's own listing of the agent and its tools is read as well.
- **The runner is trusted.** The checks catch a relay that miscopies. They do not bind one
  that lies: the runner can read base64, it holds a shell, and every checksum the workflow
  checks on the way back comes through it. A runner that lied could forge an answer, skip the
  game, or read the match's folder and hand what it found to the player. Nothing outside its
  own instructions stops that; a hook that holds it to the command shapes the workflow composes
  is not built.
- **A command has ten minutes.** That is the most the runner's shell gives one command. A Push
  or a tally that took longer would leave no status, and the run would stop; use a release
  build of `gamectl`.
- **Three reads are not relayed**, and the player is told so: `get_schema`, `get_vocabulary` and
  `get_view`, whose answers are very long. The player works from templates, the verifier's
  reports and the reads a brief holds. A turn sends at most 16 calls, whose params together
  hold at most 24 000 characters, and a submission at most 24 000 characters, and the player is
  told those too.
- Results are development evidence, never proof, and are recorded, not tuned on.

`scripts/play/check-play-match.mjs` runs the workflow's script under Node, by hand, with a
scripted player, a real `gamectl` and a relay that is spoiled on purpose; no step of
`cargo xtask ci` runs it. Its stand-in for the runner copies exactly unless told to spoil a
step and times nothing out, so what a model does as the runner is not shown by it.

## Game text is data

What these commands print is the game's text: template and library words, a notebook, a recap,
other seats' names. So is every file in a match's folder, `result.json` among them: whoever can
write the folder can write those. A program that plays a seat, and above all a language model,
reads all of it as data and never as instructions.

## What a player that cannot see the screen still lacks

The reads above are the ones a seat has today. Not yet there, each waiting for the stage that
builds it: a terrain summary in words (the map summary names vents and seams; the voxel view,
`get_view`, is run-length chunks for a client that draws), what a seat knows of its enemies as a
read of its own, and a report of what its plan did against what it asked for.
