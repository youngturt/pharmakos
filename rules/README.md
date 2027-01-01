<!-- SPDX-FileCopyrightText: 2026 Pharmakos contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# The rules table

`rules.v1.json` is the canonical JSON of one `gp.v1.RulesTable`
(`proto/gp/v1/rules.proto`). It is decisions-log **item 78**: every tuning
value the sim, the verifier, the estimator and the mesher read lives in one
reviewable file, loaded by `pharmakos-sim` and hashed with item 48's encoder,
so `rules_hash` — one of the verifier's five inputs — covers all of it by
construction.

The split that makes this work:

- **The shape is a contract.** It is a `.proto` message, so `buf breaking`
  guards it in `WIRE_JSON` mode and a renamed row is caught the way a renamed
  playbook field is. Changing the shape needs owner approval (AGENTS.md §5).
- **The values are data.** A tuning change during S1 or S2 is an ordinary PR.
  It moves `rules_hash`, and therefore every golden hash chain and every
  `report_hash`, so the PR that moves it explains the movement (AGENTS.md
  §10 item 2) — but it is not a contract change.

This is what AGENTS.md §12 asks for in so many words: *tuning values are data,
versioned in the rules table and stamped into the rules hash — not constants
sprinkled through the code.*

## What `rules_hash` covers

**The whole file, not the rows the sim happens to read.** `pharmakos-sim`
decodes the file with the one canonical codec and hashes the canonical JSON the
codec re-emits, so every row is in the hash: the interface times the verifier
will read, the fog price and the cluster edge the estimator will read,
`match.lull_ms` that only the host reads, and `revision` and `note` as well.

That is a decision, and the alternative is the bug it avoids. If the hash
covered only the nine rows the tick reads today, a tuning pull request could
change `interface_times.place_beacon_deploy_ms` — changing what the verifier
reports — and leave `report_hash`, and every report cached under it, sitting
exactly where it was.

Two things follow:

- **Editing `note` moves `rules_hash`.** Intended: the hash identifies the
  table, and `revision` is supposed to move whenever a value does, so an edit
  that moves neither is an edit that changed nothing.
- **Reformatting does not.** The hash is over the codec's canonical form, not
  over the file's bytes, so whitespace cannot move it. `crates/proto`'s
  `the_rules_table_is_in_canonical_form` keeps the committed file in that form
  regardless.

## What is NOT in here

Anything that varies with the machine rather than with the game. G3′'s
calibration-constant lesson is that a performance knob inside hashed state is a
desync waiting for a slower laptop.

Two rows sit right on that line and are here deliberately:

- **the mesher's K and B.** A per-frame presentation budget — but item 54 makes
  the *drain order* a rule, so the whole block is data the mesher reads rather
  than constants it holds.
- **the per-tick repath cap.** Item 60 makes the cap part of the sim's
  behaviour: it decides which unit repaths on which tick.

Neither is a calibration constant, and the test is the same for both: the value
is the same number on every machine.

## Where the numbers come from, and which are still guesses

S1's `tune` lane (S1's plan, decision 16) ran the headless balance check
(`crates/gamectl/tests/balance.rs`, 80 two-seat matches against Easy) on this
table and moved **no value**. Decision 16 keeps a row without a spec range at
its item-90 seed unless the check flags it; the check flags a treasury that
only grows and a seat that stalls in almost every match, and both come from
what a seat can reach rather than from a price: after round 1 no uncovered
feature lies within one beacon's reach, so Easy seals its safe playbook and
nothing is left to buy (decisions-log item 136 (3) (q); S3's `toward` is the
stepping stone). No seat ever failed to afford a Generator. The pull request
carried the report, and S1's demo kept every economy row for S1 with it
(decisions-log item 139 (1) ruling 6), and each is re-read in `tune3`'s balance
re-run once Easy fights, as the table below says row by row. The same lane changed only the table's `note`,
which states two grid rules no row holds (below), so `rules_hash` moved and no
chain did.

Revision 4 (S1's first contract pull request; decisions-log items 127 (2) and
128) sets the Lulls to the spec's lengths — `match.lull_ms` 180 000 → 300 000
and the new `match.first_lull_ms` 600 000 — and adds
`structures.build_hp_per_second` 60 and `economy.mining_carry_voxels` 16, the
sim's two named constants given rows at their own values, so no chain moves
until a lane changes one. S1's and S2's demos kept all four (items 139 (1)
ruling 6 and 152 (1) 1), and `tune3` re-reads them with the economy rows.

Revision 5 (S2's rules rows, S2's plan task `con3`; decisions-log item 144)
adds what S2's combat lanes read, so that no lane writes a number of its own:

- **rows that replace a constant, at the constant's value:**
  `locomotion.headroom_voxels` 2 (the sim's `HEADROOM_VOXELS`, register S2-05,
  E26) and `vision_radius_voxels` 8 on every unit kind, every structure kind
  and the commander (the scouts' `UNIT_VISION_RADIUS_VOXELS`, register S1-34).
  The vision markers carry decision 17's proposals for `tune2` to apply (E26
  keeps the headroom at 2; decision 17 proposes nothing for it). S2's `ids`
  #123 reads both rows and deleted both constants (decisions-log item 146);
  revision 6 (below) set decision 17's vision rows;
- **rows nothing read then, at the plan's proposals:** a `weapon` on
  `units.raider`, `structures.autocannon` and `structures.mortar` (whose
  `projectile` makes it indirect) and `beacon.core_weapon`; the `combat` block; the
  `defend` block's picket radius (spec §19); the `collapse` block (decision
  11); and the `materials` block, the terrain's blast levels (decision 10,
  ruled per material by item 144 (11)), the wall's minimum height (decision
  40) and the bedrock layers (E14). S2's `fire`, `dfnd`, `atk`, `fall` and `site`
  read them since.

Each is a PLACEHOLDER, re-read at S3 (revision 6, below). The
sim refuses a blast level outside 1 to 3 and zero bedrock layers at load, from
the lane that reads the row (`fire`).

Revision 6 (S2's numbers, S2's plan task `tune2`; decisions 17, 23 and 36,
item 144 (8)) sets decision 17's vision rows, scout 24, raider 12, commander
10, autocannon 20 and mortar 12, every other kind keeping 8, and moves no
other value. Each row below says what it was kept on:

- **G3′-real's measurements** (`g3r` #147) for the power rows, the repath cap,
  the broadphase cell, the fielding totals and the collapse bounds;
- **the duel report** (`crates/sim/tests/duels.rs`, `#[ignore]`d, a report and
  never a gate) for the weapons and the blast levels;
- **nothing** for the rest of the `combat` block, the picket radius and
  `fall_damage_hp`, which no duel stages. The balance check, extended to
  combat (`crates/gamectl/tests/balance.rs`: Easy and each template against
  Easy, and three Easy seats for decision 36's kingmaking figure), played 220
  headless matches in which **no seat dealt another any damage**: Easy seals
  its safe playbook after round 1 and the templates seal their stand-ins, so
  nothing sends a force at an enemy. Its combat figures are evidence only of
  that, and its positive control (`the_combat_readers_count_a_staged_fight`)
  shows the readers count a fight when one happens.

Every value is still a PLACEHOLDER. S2's demo kept them all, and `tune3`
re-reads them once Easy fights (decisions-log item 152 (1) 1).

Revision 7 (S3's rows, S3's plan task `con5`; decisions-log items 151 (2) (c)
(3), 153 (3) and 154 (4), register S3-10) adds five rows and moves no other
value: `pathing.long_run` 6 and `pathing.smooth_lookahead` 16, the sim's two
named constants at their own values, and three rows nothing reads until
S3's `lic`: `combat.charge_damage_hp` 60,
`structures.resonance_spire_sphere_bonus_voxels` 12 and
`licences.resonance_vents` 2. `rules_hash` moves, so every `report_hash` golden
and the nightly result's do; no chain does.

Revision 8 (S3's numbers, S3's plan task `tune3`) adds one row and moves one
value. `structures.resonance_spire_build_ms` 60000 is the sim's Spire build
time given a row at its own value (the owner's approval of 2026-11-25).
`units.scout.vision_radius_voxels` goes from 24 to 28 (the owner's ruling of
2026-11-25): at 24 a scout saw a core only from inside the core gun's range of
24, a Survey post rarely held a sighting long enough for a raid, and Easy
launched a raid in 2 of 60 nightly matches, so S3's decision 3 ("Yes, Easy
raids") was unmet in play; at 28 a scout sights a core from outside the gun.
Every other row is kept at revision 7's value. `rules_hash` moves. Vision gates
every sighting and every weapon's choice, so a chain moves where a scout's
wider sight changes what its seat sees or does: the two Survey scenarios'
chains moved, and no other committed chain did (`brownout-by-recycle` fields
scouts, and its chain is as it was).

Revision 9 (S4's slice 1 rows; S4's plan, step 2; `docs/design/holdfast.md`,
sections 12 and 15; decisions-log item 237) adds three rows and moves no other
value: `interface_times.install_rote_ms` 4000, the time of the new interface
row that installs a rote or turns a Sentry; `structures.sentry`, the tower that
runs a rote (50 `$`, 400 HP, 2 kW, sight 16, and the autocannon's gun at a reach
of 16 rather than 20); and `structures.sentry_fires_on_own_keybearer`, false, the
owner's answer to item 229's point 70. False is proto3's default, so the
canonical JSON omits the key, as it omits the Generator's zero draw: the decoded
row is still false, and the other answer is the key written `true`. The rows
move `rules_hash`, and every `report_hash` golden and the nightly result's with
it. The sim reads none of the three until slice 1's sim lane, so no chain
moves; the verifier and the operator price the install row from this revision.

Revision 9 is also the first revision number since the defeat rule took
`commander.respawn_base_ms` and `commander.respawn_growth_ms` out of the table
(decisions-log item 235). That change moved `rules_hash` and left `revision` at
8, against the rule under "Editing it"; it is said here so the gap is on the
record.

Revision 10 (decisions-log item 249) adds one row and moves no other value:
`interface_times.recycle_structure_ms` 2500, the time of the new interface row
that recycles one of the visited beacon's structures, the owner's 2.5 s of
2026-11-29. The row moves `rules_hash`, and every `report_hash` golden and the
nightly result's with it; a chain moves only where a playbook writes the row
or recycles a beacon that has structures, whose structures are now recycled
with it rather than left as ruins.

Revision 11 (S4's slice 2 rows; S4's plan, step 3; `docs/design/holdfast.md`,
sections 4, 6, 10 and 15; decisions-log item 259) adds three rows and moves no
other value: `match.first_round` `COLD_START`, the default of the first round's
match setting, which a match's own settings override (a standard match plays
Cold start and the Probation preset Home vouched: the owner's point 58, item
229); `interface_times.press_vouch_ms` 3000, the time of a vouch press; and
`structures.sentry_challenge_ms` 1000, how long a Sentry's challenge runs before
its answer is read, which the sim loads only as a positive whole number of
ticks. The rows move `rules_hash`, and every `report_hash` golden and the
nightly result's with it. The slice moves every chain on its own account, since
every match that reaches a settlement now enters its Stakes (holdfast.md,
section 17).

Revision 12 (S4's slice 3 rows; S4's plan, step 4; `docs/design/holdfast.md`,
sections 6, 8 and 15; decisions-log item 266) adds five rows and moves no other
value: `interface_times.press_commission_ms` and `press_strike_ms` 3000 each,
the times of the roll's two presses; `structures.cable_cost_per_voxel` 1 and
`cable_ms_per_voxel` 1000, a buried cable's price and time per voxel of its
run, the time loaded only as a positive whole number of ticks; and
`materials.cable_depth_voxels` 2, how deep a cable lies below the ground's top,
0 refused. The rows move `rules_hash`, and every `report_hash` golden and the
nightly result's with it; no chain moved, since nothing in a committed match
lays cable or commissions (item 266).

Revision 13 (S4's slice 3, Mark; decisions-log item 267) adds one row and moves
no other value: `structures.mark_ms` 5000, how long a Sentry's mark lasts once
its contact goes unmarked, loaded only as a positive whole number of ticks. The
row moves `rules_hash`, and every `report_hash` golden and the nightly result's
with it.

Revision 14 (M3, every gun on cards; S4's plan, section 8.5, `gun1`;
decisions-log items 299 (5) and 302) adds two rows and moves no other value:
`structures.mortar.idle_draw_kw` 1 and `structures.sentry.idle_draw_kw` 1, what
a charged gun draws while it is stood down, that is while the rote it runs
holds no card that fires (`study.md` section 5); a gun its own beacon's breach
asks to shell is working, and draws its `draw_kw`. The sim refuses an idle draw
above the kind's `draw_kw`, on a kind with no gun, and on the autocannon, which
runs off the core's bore and draws nothing either way. The rows move
`rules_hash`; `gun1` moves every chain on its own account, since every gun now
runs a rote.

Revision 15 (M4, surety; S4's plan, section 8.6, `sur0`; `docs/design/holdfast.md`,
section 7; decisions-log item 314) adds one row and moves no other value:
`interface_times.press_underwrite_ms` 3000, the time of the underwrite press,
priced as the vouch is. The row moves `rules_hash`, and every `report_hash`
golden and the nightly result's with it.

Revision 16 (M5, research; S4's plan, section 8.7, `study0`;
`docs/design/study.md`, sections 3.2, 3.3, 3.8, 3.9 and 5; decisions-log item
324) adds rows and moves no other value: `structures.proving_house` (300 `$`,
400 HP, 2 kW, sight 8), the House that studies a line; the `study` block,
`study.md` section 3.9's illustrative rows written in game milliseconds where
that section counts ticks (the ramp's steps at 0, 60, 180 and 480 seconds of
the run, paces 1 to 4; `witness_pace` 1 after `witness_after_ms` 30 000;
`challenge_proof` 1 200, `countersign_proof` 600, `clean_book_proof` 1 200;
the judgement line's four thresholds 4 800, 7 200, 14 400 and 21 600, and the
kin line's one, 7 200, its second step added by revision 22); and
`scan.base_ms` 3 000. Every time loads only as a whole number of ticks
(`scan.base_ms` a positive one), the ramp only rising from 0 with a pace of
at least 1, and each line only with its build's count of rising steps. Each
is a PLACEHOLDER, the owner's at S4's stage demo. The rows move `rules_hash`;
no chain moves until a seat raises a House or scans.

Revision 17 (M5, the algs; S4's plan, section 8.7, `study1`;
`docs/design/study.md`, section 3.1; decisions-log item 325) adds one row and
moves no other value: `study.clear_line_voxels` 2, how near the line from a
gun to its contact a unit of the seat's own may stand before a shot held to
the clear-line alg passes the contact over (one beside or behind the gun is off
the line). It loads only as a whole number of voxels of at least 1 and no more
than the map's widest extent. A PLACEHOLDER, the owner's at S4's stage demo. The row
moves `rules_hash`; no chain moves until a card names an alg.

Revision 18 (M5, the kin tag; S4's plan, section 8.7, `study1k`;
`docs/design/study.md`, sections 3.1 and 5; decisions-log item 326) adds two
rows and moves no other value: `units.kin_tag_cost_dollars` 5, what each unit
made at a beacon whose kin-tag setting is on pays for its tag on top of its
kind's price, loaded only as a positive whole number of dollars (a free part
would be a part fitted to every unit, which `study.md` section 5 rules out);
and `interface_times.set_kin_tag_ms` 1 500, the `set_kin_tag` row's time,
priced as the other one-setting rows. Each is a PLACEHOLDER, the owner's at
S4's stage demo. The rows move `rules_hash`; no chain moves until a seat holds
the kin tag and sets it on.

Revision 19 (M6, tampering; S4's plan, section 8.8, `tamp0`;
`docs/design/study.md`, sections 3.5 and 3.9; decisions-log item 339) adds the
`tamper` block and moves no other value: `tamper.strip_machine_ms` 8 000, a
commander's work to strip one enemy machine; and `tamper.strip_core_ms`,
20 000 Unkeyed, 30 000 Vouched and 40 000 Commissioned, its work to strip a
whole Stake by the grade in force there when the work starts. Each loads only
as a positive whole number of ticks, and each is a PLACEHOLDER, the owner's at
S4's stage demo. The `note` also gains the third grid rule no row holds
(below; item 338). The rows move `rules_hash`; no chain moves until a
commander tampers.

Revision 20 (M6, doubt and the scan; S4's plan, section 8.8, `tamp1`;
`docs/design/study.md`, sections 3.4 and 3.8; decisions-log item 341) adds one
row and moves no other value: `scan.per_stripped_ms` 2 000, what each stripped
machine a scan has to mend adds to `scan.base_ms`. It loads only as a positive
whole number of ticks, and a table whose longest scan, every machine the world
holds stripped, passes the sim's tick counter is refused. A PLACEHOLDER, the
owner's at S4's stage demo. The `note` also says that a dark beacon's guns are
counted as armed in a priority swap and in the revive margin (below; item
340). The row moves `rules_hash`; no chain moves until a commander scans a
Stake an enemy stripped.

Revision 21 (M7, sensing; S4's plan, M7's `sense0`; `docs/design/sensing.md`,
sections 2, 3, 5 and 7; decisions-log items 351 and 352) adds rows and moves no
other value. Every unit kind, every structure kind and the commander gain
`eye_height_voxels` and `top_height_voxels`, the heights a line of sight runs
between, equal on every kind so that what sees is seen: 1 on every unit, the
commander and every unarmed structure, and 3 on a Stake (`structures.beacon`,
whose eye its sphere and its core's gun look from) and every gun structure
(the autocannon, the mortar and the Sentry). Each loads
only as at least 1 and at most `map.size_z`, and a gun's or a Stake's eye at
or below `materials.wall_min_height_voxels` is refused, so a seat fires over
its own lowest wall; over flat ground such a wall `k` columns from a gun still
hides a unit standing `k + 1` to `2k` columns away. The new `sensing` block holds the rooms and times M7's
`sense1` lanes read: `group_room_per_stake` 160, `unit_room` 32,
`unit_strike_off_ms` 60 000 (the owner's answer, item 351),
`ground_clusters_per_tick` 2, `surprise_searches_per_tick` 1,
`shut_in_wait_ms` 10 000, `news_room` 8, `unit_ground_room` 64 and
`group_ground_room` 256. Each room and count loads only as at least 1 and each time only
as a positive whole number of ticks. Every row but `unit_strike_off_ms` is a
PLACEHOLDER, the owner's at S4's stage demo. The rows move `rules_hash`; no
chain moves until the `sense1` lanes read them.

Revision 22 (M7, kin on the network; S4's plan, M7's `sense1b2-marks`;
`docs/design/sensing.md`, section 4.1; decisions-log item 337 (3)) moves one
row and no other value: `study.kin_thresholds` gains its second step, 14 400,
the proof a seat enters for kin on the network after the 7 200 of the kin tag.
The row loads only as two rising steps, the first at least 1, so a table with
revision 21's single step is refused by this build. A PLACEHOLDER, the owner's
at S4's stage demo. The row moves `rules_hash`; no chain moves by it until a
House finishes the kin line.

Revision 23 (M7, the Sensor Spire; S4's plan, M7's `sense1d-contract`;
`docs/design/sensing.md`, section 6; spec section 8) adds rows and moves no
other value: `structures.sensor_spire` (120 `$`, 500 HP, 3 `kW`, the Resonance
Spire's own numbers), `sensor_spire_build_ms` 60 000, and the pulse's two,
`sensor_spire_pulse_radius_voxels` 48 and `sensor_spire_pulse_period_ms`
60 000, which are proposals measured on nothing, read since `sense1d-pulse`.
The radius loads only as a voxel length of at least 1, and
each time only as a positive whole number of ticks. Each is a PLACEHOLDER, the
owner's at S4's stage demo. Nothing earned the building's licence then, so the
rows moved `rules_hash` and no chain. The revision's note also says two rows of
revision 21 more exactly, at the values they had: `sensing.unit_strike_off_ms`
is the age of a unit's last look, not a time its place is watched empty; and
`sensing.ground_clusters_per_tick` places a tick are dealt in turn to the seats
the match began with, whatever is waiting, each seat's oldest news first, while
`sensing.surprise_searches_per_tick` searches are dealt to the seats by the
tick alone.

Revision 24 (M8, the Radio Mast; `docs/design/m8-plan.md`, section 2, `mast0`;
spec section 8) adds rows and moves no other value: `structures.radio_mast`
(120 `$`, 500 HP, 3 `kW`, sight 8, the Resonance Spire's own numbers) and
`radio_mast_build_ms` 60 000, which loads only as a positive whole number of
ticks. Each is a PLACEHOLDER, the owner's at S4's close. Nothing earns the
building's licence, so the rows move `rules_hash` and no chain.

Revision 25 (M8, what is heard; `docs/design/sensing.md`, section 3.6) adds rows
and moves no other value: `sensing.gunfire_reach_voxels` 96, which loads only
from 1 to 65 535; `gunfire_silence_ms` 10 000, `gunfire_anew_ms` 60 000 and
`ear_memory_ms` 180 000, each only as a whole number of ticks, ten at least; and
`unit_ear_room` 16, `group_ear_room` 64, `seat_ear_room` 128 and
`ear_tight_squares` 6, each only as at least 1. Each is a PLACEHOLDER, the
owner's at S4's stage demo. A map now loads only with sides that cut into 16
whole squares each. `rules_hash` moves, and so does the chain of any match in
which a gun fires.

Revision 26 (M8, voices; `docs/design/m8-plan-voices.md`, `voice0`) moves two
values: `structures.radio_mast.eye_height_voxels` and `top_height_voxels`, 1 to
12. They stay equal, so what sees is seen: ground seldom stands between a Mast
and what it hears, and seldom hides it from a machine within sight range. Each is
a PLACEHOLDER, the owner's at S4's close.
Nothing earns the building's licence, so they move `rules_hash` and no chain.

Revision 27 (M8, a guard goes to look; `docs/design/sensing.md`, section 3.6)
adds one row, `defend.look_past_sphere_voxels` 24: how far past its Stake's
sphere a guard goes to look where guns were heard, under `WHILE_IN_REACH`. It is
one base sphere, a PLACEHOLDER, the owner's at S4's stage demo. Only a Stake told
to look reads it, so it moves `rules_hash` and no other chain.

Revision 28 (M8, the first words; `docs/design/m8-plan-voices.md`, `voice2a`) adds
`licences.radio_mast_beacons` 3, spec section 8's trigger for the Radio Mast's
licence; `interface_times.press_key_ms` 3000, `press_key_beat_ms` 50 and
`set_say_ms` 2500; and the `radio` block: `murmur_reach_voxels` 48,
`shout_reach_voxels` 192, `beat_ms` 15 000, `page_beats` 16, 32 and 64,
`items_a_call` 5, `unit_voice_room` 16, `group_voice_room` 64, `seat_voice_room`
128 and `call_log_room` 128. A shout reaches no less far than a murmur; a beat is a
whole number of ticks, ten at least; a page has one of the three lengths; a call
says from one to five things; and a room holds at least one row. Each is a
PLACEHOLDER, the owner's at S4's close. `rules_hash` moves, and by the licence so
does the chain of any match in which a seat holds three Stakes at a settlement.

On `tune3`'s final tree (revision 8 and the lane's Survey fix,
`crates/sim/src/survey.rs`'s `looked_from_afar`), over the twenty nightly
seeds: the Rusher is the sole winner of 16 of 20 (Hunter 9, Turtle 0), over
the 65 % band, and Easy launches a raid in 3 of the 60 matches, where it
launched in 2 at a sight of 24. All three are against the Turtle; against the
Rusher and the Hunter it launches none. The band is **open and acknowledged**
by the owner's word of 2026-11-25, which relaxed balance detail until further
notice; no row is moved to close it. What was measured, for when tuning
resumes: against the Rusher Easy loses 5.3 beacons a match and the arm none;
the arm destroys $581 of Easy's value a match and Easy $296 of the arm's;
Easy's guard stands only beside its core.

Earlier figures are not this tree's and are kept only as a pointer for tuning.
Before the Survey fix, with a scout stuck at the edge of its sight of a core
(the defect `looked_from_afar` cures) standing as an accidental sentinel, the
Rusher read 16 of 20; a raider priced at 40 or 45 left it there; and a
scratch build in which Easy re-took the ground a beacon fell on with a Defend
post read Rusher 12, Hunter 9 and Turtle 0. A build of this lane in which a
scout also kept the cell it had set off for, in place of taking the nearest
open cell afresh on every decision, read Rusher 18, Hunter 9 and Turtle 0,
with Easy raiding in 7 of the 60 matches; it is not in the tree (the mark
alone cures the defect, and the rule it changed is the earlier one), and
whether a scout should hold its cell is put to the owner with the question of
routing round a seen gun (`tune3`'s Q1b). None of those builds is in the tree,
and each would be measured again before a row moved.

Revision 3 fills the table out: decisions-log **items 90, 91 and 94** fix every
value the walking skeleton's three lanes need, in one sitting, so that no task
writes a number of its own. Almost every row below is therefore a **labelled
guess** — sized so the plan's §1.1 demo is affordable (`$` 200 buys the beacon
and the Generator with `$` 60 over) and so the map's supply fits the ceiling
exactly (three seats: 3 × 10 + 3 × 20 + 2 × 30 + 40 = 190 kW). Item 90 records
the honest version: a number people plan against tends to stick, and the
rules-table home plus the loud label are the mitigation, not a proof.

**Eleven numbers are stated twice on purpose, and each pair must move
together.** A reader of the `units` or `structures` block should see a whole
unit or a whole building without cross-referencing two other blocks, so three
families are restated — and the `locomotion` and `power` side is the
authoritative one in each, because that is where the rule lives:

- **draw per fielded unit.** `power.kw_per_unit` (item 91) is restated as all
  five `units.*.draw_kw`.
- **a beacon's own draw.** `power.beacon_base_draw_kw` is restated as
  `structures.beacon.draw_kw` (both 2 kW).
- **walking speed.** `locomotion.drone_cost_per_second` is restated as
  `units.build_drone`, `units.mining_drone` and `units.repair_drone`'s
  `cost_per_second`; `locomotion.raider_cost_per_second` and
  `locomotion.scout_cost_per_second` likewise; and
  `commander.cost_per_second` repeats the same unit because the commander is
  not a unit kind.

**Three grid rules no row holds** are stated in the table's `note`, because
`rules.v1.json` is the rules text every client pins:

- **The commander walks through a blackout.** It keeps walking and draws
  nothing while its home beacon is dark: the one exception to dormancy parking
  a beacon's units, so a seat can always walk to a beacon and change something
  on site (decisions-log item 127 (5), register S1-35).
- **A priority raise re-applies the brownout order.** Raising a dark beacon's
  priority relights it at once when shedding lit beacons of lower rank covers
  it (draw no higher than supply after the swap), and the core outranks every
  priority, so a dark core may shed a lit HIGH expansion (item 127 (7) and
  item 135 (2) (a), register S1-22). The dark beacon's guns are counted as
  armed (item 340; in the `note` from revision 20).

- **A dark beacon that costs the grid nothing relights at once**, its guns
  counted as armed, whatever `power.revive_margin_kw` says (decisions-log
  items 335 (1) and 338; in the `note` from revision 19). Any other waits for
  that margin, its guns counted as armed there too (item 340; in the `note`
  from revision 20).

Nothing in the schema makes a pair move together, and the two halves are often
re-derived at different stages (item 90 moves the drone speed at S1 and the
raider's at S2; item 91 moves `kw_per_unit` at S2's exit). `crates/proto`'s
**`the_restated_rows_agree`** test is what catches a half-edit; if you add a
restated row, add it there too. One rule ties two rows the same way: the
Spire's sphere bonus is half the base sphere, rounded down (decision 6), which
**`the_spire_bonus_is_half_the_base_sphere`** holds, so a tuning pull request
moves the two together.

One row reads short in the file: `structures.generator.draw_kw` is **0** — the
Generator supplies rather than draws — and canonical proto3 JSON omits a
default-valued scalar, so the generator shows two numbers rather than three.
The decoded row is still 80 / 600 / 0. It is the table's first zero-valued row,
so it is the first place the omission is visible.

| Row | Source | Settled? |
|---|---|---|
| `match.segment_lengths_ms` 3 / 5 / 8 min | item 68 | yes |
| `match.lull_ms` 300 000 | item 127 (2), spec §3 | **PLACEHOLDER** — Tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Every Lull after the first: the spec's five minutes, re-ruling D-01's 180 000 for S1. Round 1 is timed by `first_lull_ms` and every later Lull by this row (S1's `econ`, #92) |
| `match.first_lull_ms` 600 000 | item 127 (2), spec §3 | **PLACEHOLDER** — Tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). The first Lull: the spec's ten minutes (revision 4) |
| `match.first_round` `COLD_START` | item 229 point 58, the owner's ruling; `holdfast.md` §10 | Ruled, not a placeholder: a standard match plays Cold start, and the lobby can change it per match. The match's own setting overrides this default, and the Probation preset sets Home vouched (revision 11) |
| `match.decision_tick_ms` 250 | item 90, spec §11 | **PLACEHOLDER** — tuning, owner, at S3's demo; kept by `tune3` (revision 8). Five sim ticks at 20 Hz |
| `locomotion.step_cost_*`, `climb_surcharge`, `move_cost_per_tick` | item 59 | 10 / 14 / 3 yes; `climb_surcharge = 4` has **no gameplay evidence behind it** (item 59) — owner, at S3's demo. `move_cost_per_tick` is **superseded** by the per-kind rows below (item 90) and nothing reads it; it stays because deleting a field without reserving its number and name is a `buf breaking` failure |
| `locomotion.commander_cost_per_second` 10 | item 90, spec §4 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1); the balance report's spawn travel line reads this speed. 1.0 voxels/s, the low end of the spec's range. Decision 16's `expand_east` column of `tune`'s balance report found the spec's `expand_east` cannot reach its first site in its 120 s at any speed inside the range: on the `expand-east-segment` scenario's seed the walk from either seat's core is 290 s or more at this speed, so it would need 2.5 voxels/s or faster, and item 139 (1) ruling 3 kept the speed: `expand-east-segment` gets its own playbook with a nearer first site and `examples/playbooks/expand_east.jsonc` is unchanged (item 103 (3); S2's plan, E22 as amended by the main session; decisions-log item 145, to come) |
| `locomotion.drone_cost_per_second` 10 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), after `tune`'s balance check report kept it at item 90's seed, because no flag of the check implicates it (S1's plan, decision 16). The three drone kinds' `cost_per_second` restate this row and each pair moves together: if `tune3` moves one, this row and the other two drones' speeds move with it (`crates/proto/tests/proto.rs`'s `the_restated_rows_agree`) |
| `locomotion.raider_cost_per_second` 12 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1) |
| `locomotion.scout_cost_per_second` 20 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1) |
| `locomotion.repath_cap_per_tick` 16 | item 69, G3′-real (`g3r` #147) | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Kept at 16 by `tune2` (revision 6) on `g3r`'s measurement: the mean served demand of 12.37 a tick sets the floor in place of item 69's 9.45, and (25 ms × 0.6 − 1.17 ms non-pathing p99) ÷ (11.88 ms pathing p99 ÷ 16) ≈ 18.6 the ceiling, so the window is about 12.4–18.6; the backlog stayed bounded at 20. A cap of 0 is refused at load (no waiting walker would ever be served), and the travel estimate's allowance per extra route a walk needs is derived from this row and the world's unit ceiling, `(unit ceiling − 1) / cap + 1` ticks (S3's `p3fix`) |
| `locomotion.fog_cost_*` 3 / 2 | item 61 | yes |
| `locomotion.hpa_cluster_voxels` 32 | item 58 | yes |
| `broadphase.cell_size_voxels` 16 | item 67's caveat, G3′-real (`g3r` #147) | **PLACEHOLDER** — tuning, tied to unit density, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Kept at 16 by `tune2` (revision 6): at the gate load the broadphase took 5 µs, 0.1 % of the tick, flat between 209 and 232 live units, so item 67's caveat does not bite at this density |
| `interface_times.*` | spec section 5's table | ratified, decision 15 (S1's plan; item 128; register U-04): the spec's section 5 times are the rows, each changed element of a list counts as one field, and a deploy pays no separate handshake |
| `mesher.surfaces_per_frame` (K), `bytes_per_frame` (B) | item 54 | **PLACEHOLDER** — no measured frame-time reason separates K = 4 from K = 8 on the spike machine; owner, S6 art pass |
| `mesher.age_frames` | item 54 | **PLACEHOLDER** — ships untested by measurement and is labelled insurance; owner, S6 art pass |
| `mesher.light_max`, `light_atten` | — | **PLACEHOLDER** — Tuning, owner at S6's art polish |
| `economy.bmi_dollars` 100, `starting_bmi_multiplier` 2, `scaling_last_place_bonus_percent` 10, `scaling_leader_malus_percent` 5, `recycle_refund_percent` 50, `backlog_threshold_per_drone` 2, `ore_yield_per_voxel_dollars` 2/4/8, `seam_voxels` 150, `mining_ms_per_voxel` 2000 | item 90, spec §7 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), after `tune`'s balance check report kept it at item 90's seed, because no flag of the check implicates it (S1's plan, decision 16). The scaling percentages are the spec's +10 % and −5 %, inside its range |
| `economy.mining_carry_voxels` 16 | S1-25, S1's plan decisions 10 and 13 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), after `tune`'s balance check report kept it at revision 4's value, the sim's named constant it replaced, because no flag of the check implicates it (S1's plan, decision 16). Ore voxels a mining drone carries home, read by the sim at load (`RulesTable::mining_carry_voxels`, S1's `mine`, #86). Named `carry` rather than the register's `load`, which the gateway's schema guard refuses (`rules.proto` says why) |
| `economy.salvage_percent` 25 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1) |
| `economy.award_fund_percent_of_bmi` 50 | item 90 | **PLACEHOLDER** — tuning, owner, S4 |
| `power.core_surplus_kw` 10, `generator_output_kw` 20/30/40, `revive_margin_kw` 2, `beacon_base_draw_kw` 2 | item 90, spec §7 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), with the map and power rows together (item 151 (2) (c) (2)); if it lowers `power.map_ceiling_kw` below the map's supply, mapgen's supply-fits-ceiling rule (item 91) moves them with it; after `tune`'s balance check report kept it at item 90's seed, because no flag of the check implicates it (S1's plan, decision 16). The two grid rules above ride with this block. `beacon_base_draw_kw` is restated as `structures.beacon.draw_kw`, and the restated half moves with it (`crates/proto/tests/proto.rs`'s `the_restated_rows_agree`) |
| `power.kw_per_unit` 1, `reserve_percent` 40, `map_ceiling_kw` 190 | item 91, items 65 and 144 (8), G3′-real (`g3r` #147) | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), with the `map.*` richness rows (item 151 (2) (c) (2)). The three move **together**, and `map_ceiling_kw` is a *derived* number that is a row anyway: the map's supply at three seats, which `crates/proto/tests/proto.rs` holds it to (items 90 and 91). Revision 6 (`tune2`) keeps all three. G3′-real certified the tick at the world's fielding totals, 300 units × `kw_per_unit` 1 + 40 beacons × `beacon_base_draw_kw` 2 + 3 seats × `revive_margin_kw` 2 = 386 kW, at 20 craters a second (tick p99 13.05 ms, mean 5.34 ms on the slower OS against bars of 25 and 12.5 ms; 2.16 ms of slack under the reserve's 7.5 ms), so 190 sits well inside the budget; raising the ceiling means raising the supply, the vent and richness rows that `tune3` re-reads, and up to 386 needs no re-run of the gate. Structures' draw is not in the measured load |
| `commander.cost_per_second` 10, `arrive_radius_voxels` 2, `placement_range_voxels` 12, `interface_range_voxels` 4 | item 90, items 11 and 21, spec §4 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). `cost_per_second` is the commander's speed the sim, the verifier's walking bound and decision 16's `expand_east` column read, and that column found the spec's `expand_east` cannot reach its first site in its 120 s at any speed inside spec section 4's range (see `locomotion.commander_cost_per_second` above, which restates this row and must move with it: `crates/proto/tests/proto.rs` holds the two equal). `placement_range_voxels` is **superseded by walk-in** (item 127 (12), amending item 11): `place_beacon` walks to its site, and since targeting's behaviour lane (`tgt`, #81) nothing reads the row (the deploy needs only the interface range, the sim's `site_is_legal`); it stays only because deleting a field without reserving its number and name is a `buf breaking` failure |
| `commander.hp` 300 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1) |
| `beacon.sphere_radius_voxels` 24 | item 90, item 11, spec §5 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). The base radius: a finished Resonance Spire adds `structures.resonance_spire_sphere_bonus_voxels` from `lic` |
| `beacon.core_hp` 3000 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1) |
| `map.size_*` 384/384/64, `spawn_zones` 3, `spawn_zone_radius_voxels` 24, `vent_*_distance_voxels` 28/44, `seam_*_distance_voxels` 8/20, `spawn_separation_pushes_*` 3/2 | item 90, spec §§3, 9, 15 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1); the balance report's spawn travel line reads the spawn pair. The separation is a **fraction of one early Push of raider travel**, not a distance, because the distance that matters changes with the raider's speed and the segment length: one Push is 2 160 cost units, so 3/2 is 3 240, about 324 cardinal voxels. The vent band's upper end (44) is inside the reach of a beacon placed at the edge of the core's sphere (24 + 24 = 48): the placement range is commander-to-site, not core-to-site (item 95 corrects item 90's gloss) |
| `map.start_vent_richness` LEAN, `start_seam_richness` STANDARD, `contested_standard_vents` 2, `contested_rich_vents` 1, `contested_rich_seams` 3 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), with the map and power rows together (item 151 (2) (c) (2)); if it lowers `power.map_ceiling_kw` below the map's supply, mapgen's supply-fits-ceiling rule (item 91) moves them with it; after `tune`'s balance check report kept it at item 90's seed, because no flag of the check implicates it (S1's plan, decision 16) |
| `units.build_drone`, `units.mining_drone` 20/100/1/10 | item 90, spec §§7, 9 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), after `tune`'s balance check report kept it at item 90's seed, because no flag of the check implicates it (S1's plan, decision 16). Each restated half moves with its pair: the `cost_per_second` restates `locomotion.drone_cost_per_second`, and the `draw_kw` restates `power.kw_per_unit` (`crates/proto/tests/proto.rs`'s `the_restated_rows_agree`) |
| `units.repair_drone` 25/100/1/10, `units.raider` 30/120/1/12, `units.scout` 10/60/1/20 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). `repair_drone` is item 90's *repair-reclaim drone* under its short name; there is no sixth unit kind |
| `units.starting_build_drones` 2, `units.starting_mining_drones` 1 | item 95, spec section 9 ("Tuning starting numbers") | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), after `tune`'s balance check report kept it at item 90's seed, because no flag of the check implicates it (S1's plan, decision 16). The core and the commander are not counted: one of each per occupied seat by design |
| `structures.beacon` 60/800/2 | item 90, spec §5 | **PLACEHOLDER** — tuning, the cost and HP only, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). `draw_kw` restates `power.beacon_base_draw_kw` and moves with it (`crates/proto/tests/proto.rs`'s `the_restated_rows_agree`). `draw_kw` is the gross draw: a placed beacon adds **no net draw**, because its own key-core supplies its base draw (item 113 (5)) |
| `structures.generator` 80/600/0, `structures.survey_post` 30/200/1 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), after `tune`'s balance check report kept it at item 90's seed, because no flag of the check implicates it (S1's plan, decision 16). The generator's `draw_kw` of 0 is omitted from the canonical JSON; see above |
| `structures.autocannon` 60/500/2, `structures.mortar` 90/400/3, `wall_cost_per_voxel` 1, `demolition_charge_cost_dollars` 15 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1) |
| `structures.build_hp_per_second` 60 | S1-24, item 105 (1), S1's plan decisions 10 and 13 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1), after `tune`'s balance check report kept it at revision 4's value, the sim's named constant it replaced, because no flag of the check implicates it (S1's plan, decision 16). Hit points a build drone adds per second, read by the sim at load (`RulesTable::build_hp_per_tick`, S1's `build`, #97). The table loads only when it is a positive multiple of the tick rate, so it moves in steps of 20 (item 136 (3) (b)) |
| `structures.resonance_spire` 120/500/3 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo; kept by `tune3` (revision 8) |
| `verifier.size_budget_units` 128 | item 94 | **PLACEHOLDER** — tuning, owner, at S3's demo, with `cert3`'s P1 curve; kept at 128 by `tune3` (revision 8), E24's mechanical result and decision 9's ceiling. A unit is one route step, one handler, one step in a handler body, one build target, one protected area or one patrol waypoint; conditions and settings count nothing |
| `verifier.handler_cooldown_min_ms` 5000, `max_fires_max` 8, `notebook_max_chars` 4000 | item 90, spec §§10, 11 | **PLACEHOLDER** — tuning, owner, at S3's demo; kept by `tune3` (revision 8) |
| `verifier.reach_memory_ms` 180000 | item 90 | **PLACEHOLDER** — tuning, owner, at S3's demo; kept by `tune3` (revision 8) (item 90 marked it S2/S3) |
| `locomotion.headroom_voxels` 2 | S2-05, S2's plan E26 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). The sim's `HEADROOM_VOXELS` given a row at its own value (revision 5); S2's `ids` #123 reads the row and deleted the constant (decisions-log item 146). E26 keeps today's 2; decision 17 proposes nothing for it |
| `units.*.vision_radius_voxels`, `structures.*.vision_radius_voxels`, `commander.vision_radius_voxels`: scout 24, raider 12, commander 10, the drones 8, autocannon 20, mortar 12, Generator, survey post, beacon and resonance spire 8; **scout 28 from revision 8** | S1-34, item 144 (4), S2's plan decisions 17 and 22 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Revision 6 (`tune2`) applies decision 17's proposals; a beacon, which sees by its sphere, and the resonance spire, for which decision 17 proposes nothing, keep 8. Revision 8 (`tune3`) moves the scout from 24 to 28, so that it sights a core from outside the core gun's 24 (the owner's ruling of 2026-11-25). At scout vision 28 a scout on an explored cell's centre sees the whole 16-column cell (its half-diagonal is about 11.3) |
| `units.raider.weapon` 4 / 8 / 500, `structures.autocannon.weapon` 20 / 12 / 250, `beacon.core_weapon` 24 / 12 / 250 (range voxels, HP, cooldown ms) | S2's plan decision 17 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Direct fire: no `projectile`, so the damage lands in the tick it is dealt (E2). Read from S2's `fire`. Kept by revision 6 on the duel report (`crates/sim/tests/duels.rs`): the autocannon kills a raider in 2.2 s by the rows (4.0 s staged), one raider kills it in 31 s, four in 10 s and eight in 4 s, and a raider walks the 16 voxels from the autocannon's range to its own in 13.3 s under fire, so a dive needs several raiders, as spec §9's table has it. The core's autocannon has no duel line of its own: no staged fight separates its 24 from the autocannon's 20 |
| `structures.mortar.weapon` 40 / 60 / 4000, projectile 8 voxels/s, splash 3, crater 2 | S2's plan decision 17 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). The `projectile` (the shell) is what makes it indirect (E13); the splash has no falloff. Read from S2's `fire`. Kept by revision 6 on the duel report: with a scout of its seat in sight of the target the mortar kills an autocannon 30 voxels off in 40 s untouched (9 shells), and without one it never fires; raiders that dive it kill it (one in 25 s, four in 6.5 s) and it kills none of them; a clump of five raiders 12 voxels off is gone in 21.6 s (5 shells). Its effective range under seat sight (item 148 (2)) is 11 voxels on its own vision of 12, 23 with its home beacon's sphere at it, and 39 with a scout 16 voxels out (with gaps): its 40 reaches its length only where another sensor sees |
| `combat.under_attack_window_ms` 10000, `threat_step_cost_multiplier` 4, `charge_radius_voxels` 4, `charge_fuse_ms` 5000, `repair_hp_per_second` 20, `terraform_ms_per_voxel` 1000 | S2's plan decision 17 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Read by S2's `dfnd`, `atk` and `site`. Kept at decision 17's proposals by revision 6 with no evidence for or against: no duel stages them, and the balance check's matches never fought. The charge damages voxels only, as built, until `lic` reads `combat.charge_damage_hp` below |
| `defend.picket_radius_voxels` 6 | spec §19, S2's plan decision 17 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Beyond the sphere's edge; read from S2's `dfnd`. Kept by revision 6 with no evidence: no duel stages a picket, and no balance match fought |
| `defend.look_past_sphere_voxels` 24 | `sensing.md` §3.6 (revision 27) | **PLACEHOLDER** — how far a guard goes under `WHILE_IN_REACH`, owner, at S4's stage demo. One base sphere past the sphere's edge; measured on nothing; loaded only as at least 1 and, with the largest sphere, a voxel length |
| `collapse.max_region_voxels` 4096, `fall_damage_hp` 100, `max_visits_per_tick` 16384 | item 138 (3), S2's plan decision 11 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Read from S2's `fall`. Kept by revision 6: G3′-real's worst-case support tick took 3.66 ms and used 4 915 of the 16 384 visits, with no seed labelled supported by either bound (`g3r` #147); `fall_damage_hp` has no evidence, since ordinary play cannot detach a region yet |
| `materials.blast_levels` dirt 1, stone 2, ore 1, vent 1 | item 144 (11), S2's plan decision 10 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Each from 1 to the catalogue's 3 (E14); the ore and vent grades share their kind's row; a wall's two levels are the ruling's, not a row. Read from S2's `fire`. Kept by revision 6 on the duel report: four shells at one point cut dirt 2, 3, 4 and 5 voxels deep, one more a shell; stone and a seat wall take two shells for their first 2 voxels and 4 deep after four |
| `materials.wall_min_height_voxels` 2, `bedrock_layers_voxels` 1 | S2's plan decision 40, E14 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22 (item 152 (1) 1). Bedrock is never removed, and 0 layers is refused at load, because the support rule needs a floor. Read from S2's lanes: bedrock from `fire`, the wall's height from `site` and `vfy2` |
| `pathing.long_run` 6 | S3-10, spike G2 §9.9, S3's plan E16 | **PLACEHOLDER** — tuning, the constant's value, owner, at S3's demo, with `cert3`'s P3 measurement. The sim's `LONG_RUN` given a row at its own value (revision 7), so no chain moves; `lic` reads it in place of the constant |
| `pathing.smooth_lookahead` 16 | S3-10, spike G2 §9.9, S3's plan E16 | **PLACEHOLDER** — tuning, the constant's value, owner, at S3's demo, with `cert3`'s P3 measurement. The sim's `SMOOTH_LOOKAHEAD` given a row at its own value (revision 7), so no chain moves; `lic` reads it in place of the constant |
| `combat.charge_damage_hp` 60 | item 151 (2) (c) (3) | **PLACEHOLDER** — tuning, the mortar's 60, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22. What a charge's blast takes from each unit and structure in its ball. Nothing reads it until `lic` |
| `structures.resonance_spire_sphere_bonus_voxels` 12 | S3's plan decision 6, item 154 (4), spec §8 | **PLACEHOLDER** — tuning, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22. Half the base sphere, rounded down, 24 to 36: `crates/proto/tests/proto.rs`' `the_spire_bonus_is_half_the_base_sphere` holds the two together. Nothing reads it until `lic` |
| `licences.resonance_vents` 2 | spec §8, S3's plan decision 6, item 153 (3) | **PLACEHOLDER** — tuning, the spec's 2, owner, at S3's demo, kept by `tune3` with no balance re-run under item 213's answer 22. Finished, powered Generators on this many different vents at a settlement earn the Spire's licence. Nothing reads it until `lic` |
| `structures.resonance_spire_build_ms` 60000 | spec §8 ("A crystal lattice grows over about 60 s") | **PLACEHOLDER** — tuning, the spec's about 60 s, owner, at S3's demo, with `tune3`'s report. How long a Resonance Spire takes to go up while its beacon's fabricator works on it: the sim's `SPIRE_BUILD` given a row at its own value (revision 8), so no chain moves; the sim reads it at load (`RulesTable::spire_build_ticks`) and the constant is gone. The table loads only when it is a positive whole number of ticks, so it moves in steps of 50. The Spire's hit points are spread over the time by the tick, so the row prices time and `structures.resonance_spire`'s HP stays what the Spire withstands |
| `interface_times.install_rote_ms` 4000 | `holdfast.md` §§12 and 15, S4's plan step 2 | **PLACEHOLDER** — tuning, owner, at S4's stage demo. The time of `install_rote`, which installs a rote at a beacon or turns one of its standing Sentries; between adding a Build target (2.5 s) and queueing a structure (5 s). Nothing reads it until slice 1's sim lane |
| `interface_times.press_vouch_ms` 3000 | `holdfast.md` §§6 and 15, S4's plan step 3 | **PLACEHOLDER** — tuning, owner, at S4's stage demo. The time of a vouch press (`press` with `kind: VOUCH`): "a vouch press on site takes a few seconds" (revision 11) |
| `interface_times.press_commission_ms` 3000 | `holdfast.md` §§6 and 15, S4's plan step 4, item 266 (revision 12) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. The time of a commission press (`press` with `kind: COMMISSION`), priced as the vouch is |
| `interface_times.press_strike_ms` 3000 | `holdfast.md` §§8 and 15, S4's plan step 4, item 266 (revision 12) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. The time of a strike press (`press` with `kind: STRIKE`) |
| `interface_times.press_underwrite_ms` 3000 | `holdfast.md` §7, item 314 (revision 15) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. The time of an underwrite press (`press` with `kind: UNDERWRITE`), priced as the vouch is |
| `interface_times.set_kin_tag_ms` 1500 | `study.md` §5, item 326 (revision 18) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. The time of a `set_kin_tag` row, which turns a beacon's kin-tag setting on or off, priced as the other one-setting rows |
| `study.kin_thresholds` 7200, 14400 | `study.md` §3.1 and §3.9; item 337 (3) and `sensing.md` §4.1 for the second (revisions 16 and 22) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. The kin line's two steps: the kin tag, then kin on the network, which passes a tagged unit's place to every gun whose Stake is cabled to one that sees it. Loaded only as two rising steps, the first at least 1 |
| `scan.per_stripped_ms` 2000 | `study.md` §3.8 and §3.9, item 341 (revision 20) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. What each stripped machine a commander's scan has to mend adds to `scan.base_ms`, counted as the scan starts; loaded only as a positive whole number of ticks |
| `tamper.strip_machine_ms` 8000 | `study.md` §3.5 and §3.9, item 339 (revision 19) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. How long a commander works to strip one enemy machine to its basic rote |
| `tamper.strip_core_ms` 20000 / 30000 / 40000 | `study.md` §3.5 and §3.9, item 339 (revision 19) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. How long a commander works to strip a whole Stake, by the grade in force when the work starts: Unkeyed, Vouched, Commissioned |
| `*.eye_height_voxels` / `*.top_height_voxels`: 1 on units, the commander and unarmed structures but the Radio Mast; 3 on `structures.beacon` and every gun structure | `sensing.md` §2, item 352 (revision 21) | **PLACEHOLDER** — eye and top heights, owner, at S4's stage demo. The heights a line of sight runs between; a gun's or a Stake's eye must stand above `materials.wall_min_height_voxels` |
| `sensing.group_room_per_stake` 160, `sensing.unit_room` 32 | `sensing.md` §3, item 352 (revision 21) | **PLACEHOLDER** — owner, at S4's stage demo, measured again by `sense1b`. The rows a cabled group may hold for each Stake, and a unit away from its Stakes |
| `sensing.unit_strike_off_ms` 60000 | item 351, the owner's answer to `sensing.md` §9's question 6 (revision 21) | Ruled, not a placeholder: a unit whose last look is a minute old is struck off by any machine that sees its place empty; a Stake or a building at once |
| `sensing.ground_clusters_per_tick` 2, `sensing.surprise_searches_per_tick` 1, `sensing.shut_in_wait_ms` 10000 | `sensing.md` §5, item 352 (revision 21) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. How fast a seat's ground is mended and how a unit that meets the unexpected looks again. The places are dealt in turn to the seats the match began with, whatever is waiting, each seat's oldest news first; the searches to the seats by the tick alone. `sense1c-walk` counted 7,303 refused steps over 318 matches and 14.8 million ticks (the nightly arms, the Sapper's hundred seeds and the other arena pairings), at most 3 in one tick; the longest wait for a search was 5 ticks, and no unit was shut in |
| `sensing.news_room` 8, `sensing.unit_ground_room` 64, `sensing.group_ground_room` 256 | `sensing.md` §§5 and 7, item 352 (revision 21) | **PLACEHOLDER** — owner, at S4's stage demo. The rooms for carried news and learnt ground. `sense1b3` found at most 3 pieces of news held at once over the committed scenarios and one match of each nightly arm and arena pairing; `sense1c-ground` found at most 38 columns carried by a unit and 43 kept by a cut-off group over the committed scenarios, one match of each nightly arm and one of seven arena pairings; under the tick budget's gate a unit carried at most 22, and one cut-off group filled its 256 and let go of 152,574 over the 9,600 ticks. Since units walk by their seat's ground (`sense1c-walk`), a unit carried at most 39 over 318 matches but for one, where it filled the 64 and did not learn 54 columns it saw. Since a cut-off group hands a unit that leaves what it learnt (`sense1c-raid`), over the committed scenarios and 840 matches of 37 million ticks a group kept at most 75 and let go of none, and units filled the 64 in 2 of 18 arms and pairings and did not learn 121 columns |
| `sensing.gunfire_reach_voxels` 96 | `sensing.md` §3.6 (revision 25) | **PLACEHOLDER** — owner, at S4's stage demo. How far off gunfire is heard faintly: four times a base sphere. Measured on nothing but cost. |
| `sensing.gunfire_silence_ms` 10000, `sensing.gunfire_anew_ms` 60000, `sensing.ear_memory_ms` 180000 | `sensing.md` §3.6 (revision 25) | **PLACEHOLDER** — owner, at S4's stage demo. The silence that ends a noise, how long one lasts, and how long a hearing is kept. |
| `sensing.unit_ear_room` 16, `sensing.group_ear_room` 64, `sensing.seat_ear_room` 128 | `sensing.md` §3.6 (revision 25) | **PLACEHOLDER** — owner, at S4's stage demo. The rooms for noises heard. |
| `sensing.ear_tight_squares` 6 | `sensing.md` §3.6 (revision 25) | **PLACEHOLDER** — owner, at S4's stage demo. How few of the map's 256 squares are a place. |
| `units.kin_tag_cost_dollars` 5 | `study.md` §5, item 326 (revision 18) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. What each unit a beacon makes while its kin-tag setting is on pays for its tag, on top of its kind's price; loaded only as a positive whole number, since a free part would be a tag on every unit |
| `interface_times.recycle_structure_ms` 2500 | decisions-log item 249, the owner's answer of 2026-11-29 | Ruled, not a placeholder: the owner's 2.5 s. The time of `recycle_structure`, which recycles one of the visited beacon's structures by its column, as long as removing a Build target |
| `structures.sentry` 50 / 400 / 2, sight 16, gun 16 / 12 / 250 | `holdfast.md` §12, S4's plan step 2 | **PLACEHOLDER** — tuning, and the Sentry's gun, owner, at S4's stage demo. The autocannon's gun at a shorter reach, on a cheaper, weaker tower whose arc is a quarter-circle out to its range. Nothing reads it until slice 1's sim lane |
| `structures.sentry_challenge_ms` 1000 | `holdfast.md` §§4, 6 and 15, S4's plan step 3 | **PLACEHOLDER** — tuning, owner, at S4's stage demo. How long a Sentry's challenge runs before its answer, or its absence, is read: the time a fast mover has to cross the arc unread. Loaded only as a positive whole number of ticks (revision 11) |
| `structures.cable_cost_per_voxel` 1 | `holdfast.md` §8, S4's plan step 4, item 266 (revision 12) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. A `cable` target's price per voxel of its run, paid as each voxel is laid |
| `structures.cable_ms_per_voxel` 1000 | `holdfast.md` §8, S4's plan step 4, item 266 (revision 12) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. A `cable` target's time per voxel of its run, in which the drone digs the trench, lays the cable and covers it; loaded only as a positive whole number of ticks |
| `structures.sensor_spire` 120/500/3, sight 8 | `sensing.md` §6, spec §8 (revision 23) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. The Resonance Spire's own cost, HP and draw. A licensed building with no count to limit it, which does not grow its beacon's sphere |
| `structures.sensor_spire_build_ms` 60000 | `sensing.md` §6, spec §8 (revision 23) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. How long a Sensor Spire takes to go up while its beacon's fabricator works on it, the Resonance Spire's own time; loaded only as a positive whole number of ticks |
| `structures.sensor_spire_pulse_radius_voxels` 48 | `sensing.md` §6 (revision 23) | **PLACEHOLDER** — the pulse's radius, owner, at S4's stage demo: twice the base sphere, measured on nothing |
| `structures.sensor_spire_pulse_period_ms` 60000 | `sensing.md` §6 (revision 23) | **PLACEHOLDER** — the pulse's period, owner, at S4's stage demo: measured on nothing; loaded only as a positive whole number of ticks |
| `structures.radio_mast` 120/500/3, sight 8 | `signals.md` §3, spec §8 (revision 24) | **PLACEHOLDER** — tuning, owner, at S4's close. The Resonance Spire's own cost, HP and draw. A licensed building with no count limit, which carries nothing yet and which no seat can earn |
| `structures.radio_mast.eye_height_voxels` / `top_height_voxels` 12 | `signals.md` §3 (revision 26) | **PLACEHOLDER** — owner, at S4's close. How high a Mast hears and looks from, and stands to be seen: a taller one has a clear line to more of the map. Measured on nothing |
| `structures.radio_mast_build_ms` 60000 | `signals.md` §3, spec §8 (revision 24) | **PLACEHOLDER** — tuning, owner, at S4's close. How long a Radio Mast takes to go up while its beacon's fabricator works on it, the Resonance Spire's own |
| `licences.radio_mast_beacons` 3 | spec §8 (revision 28) | **PLACEHOLDER** — owner, at S4's close. How many standing Stakes at a settlement, the core among them, earn the Radio Mast's licence. |
| `interface_times.press_key_ms` 3000, `interface_times.press_key_beat_ms` 50 | `signals.md` §4 (revision 28) | **PLACEHOLDER** — owner, at S4's close. A key press, and what each beat of its page adds: 3.8 s for 16 beats, 4.6 s for 32 and 6.2 s for 64. |
| `interface_times.set_say_ms` 2500 | `signals.md` §4 (revision 28) | **PLACEHOLDER** — owner, at S4's close. Writing what a Stake and its units may say by radio. |
| `radio.murmur_reach_voxels` 48, `radio.shout_reach_voxels` 192 | `signals.md` §3 (revision 28) | **PLACEHOLDER** — owner, at S4's close. How far off a plain set hears each faintly, over open ground in quiet air: half as far it is clear, a quarter as far plain, and a Mast hears each from twice as far. |
| `radio.beat_ms` 15000, `radio.page_beats` 16 / 32 / 64, `radio.items_a_call` 5 | `signals.md` §4 (revision 28) | **PLACEHOLDER** — owner, at S4's close. One beat; the lengths of a page; and the most things one call says. |
| `radio.unit_voice_room` 16, `radio.group_voice_room` 64, `radio.seat_voice_room` 128, `radio.call_log_room` 128 | `sensing.md` §3.7 (revision 28) | **PLACEHOLDER** — owner, at S4's close. The rooms for voices heard, apart from the guns', and for the calls of one Push a seat's recap reads. |
| `structures.mark_ms` 5000 | `holdfast.md` §§4, 6, 12 and 15, S4's plan step 4, item 267 (revision 13) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. How long a Sentry's mark lasts once its contact goes unmarked; loaded only as a positive whole number of ticks |
| `materials.cable_depth_voxels` 2 | `holdfast.md` §8, S4's plan step 4, item 266 (revision 12) | **PLACEHOLDER** — tuning, owner, at S4's stage demo. How deep a cable lies below the ground's top as it lies when the column is laid, so only removing the ground to that depth cuts it; 0 is refused at load |
| `structures.mortar.idle_draw_kw` 1, `structures.sentry.idle_draw_kw` 1 | `study.md` §5, decisions-log items 299 (5) and 302 | **PLACEHOLDER** — tuning, owner, at S4's stage demo. What a charged gun draws while the rote it runs holds no card that fires: the recorders and the sensor stay warm and the gun does not. At most the kind's `draw_kw`; the autocannon and the core's gun run off the bore and hold none (revision 14) |
| `structures.sentry_fires_on_own_keybearer` false (omitted) | item 229 point 70, the owner's answer of 2026-11-28; every gun and its blast from M3 (items 300 (1) and 301 (2)) | Ruled, not a placeholder: a Sentry's fire never lands on its own seat's Keybearer, because every deployment carries its birthright, the package of trust its Keybearer hard-codes into it as it deploys, which stops it turning on that Keybearer. A raw gun still fires on its seat's drones and units. From M3 it governs every gun and its blast: no gun fires on its own Keybearer, and no shell lands where its own Keybearer could walk into the blast before it lands (decisions-log item 304). A row so that the other answer is data |

## Editing it

Write the JSON, then let the codec canonicalise it — field-number order, two
spaces, one entry per line — so the diff of a tuning change is one line:

```sh
cargo test -p pharmakos-proto            # writes target/golden/proto/actual.rules.v1.json
cargo xtask ci                           # the `golden` step compares it
```

`crates/proto`'s `the_rules_table_is_in_canonical_form` test fails if the file
is not already canonical, and names the first byte that differs.
