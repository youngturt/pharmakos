<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# M8 step A, "Ears": the lanes

The lane sections for step A of `m8-plan.md` section 3, which that plan asks for before the step starts.
The design is `signals.md`, ruled (decisions-log item 396). Written from reading; nothing was built or
run. Code is cited as it stood at `755ae1b2`, **before** `orders1` to `orders3`, `rumour0` and `mast0`,
so line numbers will move and counters are "the next free". Every size, time and count marked *estimate*
is one. The main session's own calls are marked **decided; the owner can veto**. AI reviews of this plan
are not independent review, and each lane's pull request says so.

## 1. The step in short

Nobody has a radio in step A, so there is one thing to hear: **guns firing**. Step A builds the ear, the
rough place and everything that reads one, and proves them on gunfire. Step B then adds speakers to
machinery that already works.

What a seat gains: a gun fired out of sight is heard by its machines, as a patch of the map's 256
squares. It is unconfirmed, it never says what fired or whose it was, and nothing fires on it. A scout
goes to look. A guard may, if told to. An order can wait on it.

### 1.1 The lanes

| Run | Lane | Where | Size, source lines without tests (estimate) | May run beside |
|---|---|---|---|---|
| 1 | `ears0` | `crates/sim`, `crates/bench` | 700 (sim 400) | nothing in the sim |
| 2 | `ears1` | `crates/sim`, `rules/`, `rules.proto` | 1,300 | nothing |
| 3 | `ears2` | `crates/sim`: Survey | 350 | `ears3` |
| 3 | `ears3` | `crates/gateway`, `gateway.proto` | 600 | `ears2` |
| 4 | `ears4` | every layer but the drawing: two written orders | 900 (sim 300) | `ears5` |
| 4 | `ears5` | `crates/client-gdext`, `godot/` | 500 | `ears4` |

About 2,350 lines in the sim, inside the plan's 2,000 to 3,000, and 4,350 in all. The gateway, the editor
and the drawing were not in that figure.

**Why six.** `ears0` stands alone so its figures can stop the step. `ears1` is one lane because a table
that nothing fills cannot be tested, and gunfire is the only thing that fills it. Survey changes how
every match plays, so its chain movement gets a review of its own. The two written orders share one lane:
they touch the same ten files, and two lanes would only queue.

### 1.2 What it builds on

| Lane before it | What step A takes from it |
|---|---|
| `orders1` | Orders keep what a Stake believes; nothing is read from them here. The snapshot number after its own |
| `orders2` | The **force record**, for a force cut off by a change of orders. `ears2` reads it beside the launched `AttackRow`, so it sends no scout to a raid its group started |
| `orders3` | The kept settings of guards and scouts out of touch. `ears4`'s new Defend setting is one more value in that table, so a guard out acts on the setting it left with |
| `rumour0` | The Ledger's warning for a look that is only unconfirmed. `ears4` adds one, for a window longer than a sound is kept (`W0725`) |
| `mast0` | Every reader knows the Mast. Nothing in step A uses one but the P7 bench, which builds its own table |

`ears0` starts when `mast0` merges, because `mast0` owns the sim whole.

### 1.3 Counters, each held by one lane

| Lane | Snapshot (36 today, `crates/sim/src/snapshot.rs:399`) | Hash tags (55 the last used, `sensor_spire.rs:144`) | Rules (23) | Verifier (`0.1.0-s4.22`) | Event id (95 the last, `events.rs:1079`) |
|---|---|---|---|---|---|
| `ears0` | | | | | |
| `ears1` | the next | the next free, one a block | the next | | 96 |
| `ears2` | the next | the next free | | | |
| `ears3` | | | | | |
| `ears4` | the next | the next free | the next, for one row | the next | |
| `ears5` | | | | | |

`ears1`, `ears2` and `ears4` end every save made before them, as each snapshot move
does, and say so.

## 2. The rules every lane holds to

**The sum.** A sound is heard when `loudness × gain × gain`, quartered if ground stands between, is at
least `floor × distance squared`. The floor is 1 plus each static term, and step A has none. It is
compared multiplied out in `i128`, so nothing is divided and nothing overflows at the map's largest
distance. Loudness is written as a reach squared, so "96" in the rules reads as voxels.

| Strength | Needs | Rough place, one listener |
|---|---|---|
| Faint | 1 time the floor | a quarter turn |
| Clear | 4 times | an eighth |
| Plain | 16 times | a sixteenth |

**A noise is a square, never a gun.** Shots are gathered into the square they came from, and heard from
that square's middle column. So the exact place never enters the sum, a hundred guns in one square cost
one line for each listener, and the patch a listener gets always holds the true square, because the
direction it is cut from is the direction to that square's middle.

**One loudness for every gun.** Otherwise strength would tell a mortar from a Sentry, and item 351 (5)
says a machine hears roughly where, "never what or whose". One loudness also means strength bounds the
distance, and **that is not used**: every gunfire patch is its wedge and the disc of the *faint* ring,
whatever the strength. So one machine gets a direction and not a range, and it takes two to pin a gun, as
`signals.md` section 3 has it. A faint patch is then about 13 squares, a clear one about 6 and a plain
one about 3, fewer at the map's edge (*estimate*; `ears0` prints the real spread). A voice, whose speakers
differ in loudness, gets its wedge alone. The two differ in one argument of one function.

The disc is sound when ground is between: ground makes a sound weaker, so what is heard at all is never
outside the faint ring.

**The wedge.** Sixteen fixed directions, bounded by the whole-number vectors (1,0), (12,5), (1,1), (5,12)
and their turns, 22.6 degrees where an exact sixteenth is 22.5. A square is in when its middle passes two
cross-product signs, both edges counting as in. The listener's own square is always in. An eighth is two
of them and a quarter four, always on the same grid, so a stronger hearing from one place lies inside a
weaker one.

**A heard row** holds: its kind (gunfire; "a voice" waits for step B); the noise it came from, a hidden
number that is hashed and never sent; the signature heard; the true kind, hidden and kept apart from the
signature from the start, as the plan decided; the patch, four 64-bit words; the strength; the ticks it
was first heard, last heard and told. It is always unconfirmed. It has no asset id and cannot become a
`Look` (`crates/sim/src/world/picture.rs`), so nothing that aims can read one.

**Crossing.** Two rows of one noise that meet in one holder become one row whose patch is what both hold.
They meet only where rows already meet: machines in touch by cable, or one that walked home. Both patches
hold the true square, so a cross is never empty. If one is ever found empty the tick ends in a typed
`TickError`, in every build. A restore refuses a save in which the rows of one noise, in whatever
holders, share no square, so no saved file can bring that about later.

**What a merged row says.** Its patch is the cross; its strength the greater; first heard the earliest;
last heard the latest; told the earliest that holder was told. Each of these gives the same answer in any
order, and a test merges in every order of three. A walking machine crosses its own earlier hearings, so
one scout that keeps moving can pin a gun that keeps firing. That is meant: it is what walking is for. A
patch that tightens raises the event once, when it first becomes tight.

**Who holds one, and how it moves.** Exactly as news does (`crates/sim/src/news.rs`,
`crates/sim/src/world/news.rs`): one block for each unit out, each group of cabled Stakes and each seat.
A unit's rows are its own until it reports. Then its group has them, and the seat has them when the
commander stands by or the group speaks for it. A cut copies, a join merges and crosses, and a unit that
dies takes its rows with it. **So a seat is never told what only a unit has heard.**

**Nothing says who fired.** This is the review's hardest question, so the rule is stated whole:

1. A seat hears its own guns as it hears any others, with no label. If they were left out by looking at
   who truly fired, a silent row would say "that was you", and a row would say "that was not".
2. A holder leaves a square out only for what **it already knows**: one of its own machines in touch
   fired from there in the same window, or an armed enemy it sees there now. The test never reads who
   made the noise. The price is that an enemy firing from a square you are firing from is not reported,
   which is true of ears. Each holder keeps **the squares its own guns in touch fired from**, with the
   last tick for each, written from the shots themselves and not worked out from a gun's cooldown, which
   is wrong for a gun just built, just dead or just moved. The same list is used when a row is told, so a
   scout that walks home does not report your own guns to you as strangers.
3. So a raid of yours that is out of touch is heard at home as somebody's gunfire. That is honest, and
   `ears2` and the words both allow for it.
4. The wire's order is freshest first, then the patch's own bytes. Two rows with the same patch, kind,
   strength and age are sent as one. No number, handle, owner or kind of gun goes out, and no count of
   shots.
5. What makes way when a room is full goes by age, then by patch, never by the hidden number.
6. The hidden number itself is given in rising order of square, after all of a tick's shots are in, and
   never in the order guns fire, which is by seat. Events of one tick are raised in the order of the
   patch's bytes.

## 3. The lanes

### `ears0` — `crates/sim` and `crates/bench`: the one sum, measured

- **Branch:** `feat/sim-ears0`. Run 1, first sim lane after `mast0`.
- **Reviews:** two; the sim. **Lenses:** the whole-number arithmetic, at its edges and against a second
  working; whether the bench's load is truly the worst.
- **Owns:** `crates/sim/src/{air.rs,lib.rs}` (`air.rs` new), `crates/sim/tests/air.rs` (new);
  `crates/bench/src/{air.rs,lib.rs}` and `crates/bench/tests/air.rs` (new); `sensing.md` section 2, one
  paragraph of figures.
- **Builds:**
  - `air`: strength from loudness, the two gains, distance squared, ground between and the floor; the
    three strengths; the sixteen directions; a patch and its cross; square to voxel and back. Pure
    functions, one public type for each quantity (AGENTS.md section 4.1). It takes the map's size as an
    argument and refuses, typed, a map it cannot cut into 16 by 16 whole squares. Gain takes the
    aerial's shape and direction; step A passes 1.
  - The line is `sight::line::clear` (`crates/sim/src/sight/line.rs`), its answers unchanged (built: it
    no longer works out the line's height over ground that no height of it could change, which took a
    third off the longest lines). It is asked **last**,
    and only where the answer can change: not when the sound would go unheard even over open
    ground, nor when it is so near that it is plain even with ground between. Every other pair needs
    its line.
  - The bench, a hand-run ignored test on the pattern of `crates/bench/src/sensing.rs`, prints counted
    pairs, lines and columns, then time.
- **Does not build:** a table, a rule row, a caller in the tick.
- **Measures**, each as counts first and a development figure second:

| Case | Load | Expected (estimate) |
|---|---|---|
| The gate's load | M7's heaviest segment, its real shots gathered into squares, 30 or so firing | 2,000 lines a round, 0.3 ms if all on one tick |
| The ceiling | 342 ears (42 Stakes and 300 units; the bench reads both from the limits) and all 256 squares firing | 88,000 pairs, 17,600 lines of 80 columns: 2.6 ms on one tick, 0.5 ms a tick over five |
| Without gathering | One sound for each shot, 590 in a tick (`shot_room_of`, `crates/sim/src/world.rs:492`) | over 5 ms: why shots are gathered |
| P7, whole | 200 Masts and 42 Stakes on the P3 seeds' ground | 8,600 pairs, 5,000 lines of 150 columns: **1.4 ms, over the 1 ms bar** |
| P7, one Mast | Raised, or lost | 42 lines raised; no line at all to clear a lost one |

- **Stop rule, written first:** the figure is **the dearest single tick**, with the ears split among
  holders as a real two-seat match splits them, since a tick's p99 is set by its worst ticks and not by an
  average. A holder's ears are therefore spread over the five ticks of its round by their row, and its
  rows are crossed when the round closes. If that tick costs above **1 ms**, nothing
  is built on it. The lane then tries, in order: fewer ears (one for each holder in every four squares),
  a longer round, and a shorter reach, the last of which is the owner's row. P7 is reported, not gated;
  the gate is step B's, when a Mast covers something, with its written fallback.
- **Measured** (built; development figures on the owner's machine, each the fastest of five warm runs, on
  P3's three seeds). The limits allow more units than the table above says: 312 in a match of three seats,
  so 354 ears. At that ceiling, 17,500 lines of 1.1 million columns: 6.2 to 6.3 ms on one tick, and the
  dearest tick 1.23 to 1.31 ms in a round of five, over the bar. Fewer ears could not bring it under: one
  ear for each holder in every four squares thins only a holder's own, and at the ceiling 312 of the 354
  are units, each a holder. **So the round is ten ticks**, half a second: 0.64 to 0.67 ms (**decided**, by
  the rule above), and 0.86 to 0.87 with every line walked in full, dearer than any map makes it. That is
  hearing, cutting the patches and crossing them; `ears1` adds to it and times the whole. The gate's
  heaviest round found 6 squares firing and 325 ears: 352 lines, 0.35 ms on one tick and 0.04 ms on the
  dearest of ten. Without gathering, 12.9 ms on one tick. A patch from one listener is 13.5 squares when
  faint, 7.5 when clear and 5.3 when plain, its own among them. P7 whole, a Mast's eye at its row's 1
  voxel, is 1.14 to 1.25 ms, over its bar, and one Mast raised at most 0.012 ms: step B rebuilds one Mast
  at a time, or takes its written fallback, and measures again once a Mast has its height.
- **Acceptance:** `strength_is_exact_at_each_ring` (one raw unit either side);
  `ground_between_halves_the_reach`; `the_sum_is_the_same_from_both_ends`;
  `the_true_square_is_always_in_the_patch` (every square, every strength, a grid of listeners);
  `a_stronger_patch_lies_inside_a_weaker_one`; `a_cross_is_never_empty`;
  `a_wedge_matches_a_second_working` (a different method, in the test);
  `a_map_that_does_not_cut_into_squares_is_refused`; `nothing_overflows_at_the_far_corner`.
- **Hashed and saved:** nothing. **The determinism chain:** does not move; a moved chain is a fault.
- **Cost a tick:** none, nothing calls it.
- **Bumps:** none. **Package:** no. **Contract PR:** yes, for `sensing.md`. **PLACEHOLDERs:** the three rings, as bench
  constants: 96, 48 and 24 voxels — owner, at S4's stage demo. **Asks:** none.
- **Risk:** a soft load gives a good figure. The ceiling case is built by hand, not found in play.

### `ears1` — `crates/sim` and the rules: guns are heard

- **Branch:** `feat/sim-ears1`. Run 2. The main session builds it itself, and opens with a short section
  in `sensing.md`, because it adds a table that every later step stands on.
- **Reviews:** two; the sim, `rules/**`, the snapshot, an event id. **Lenses:** determinism, rooms and
  cost; what each holder can learn, and whether anything says who fired.
- **Owns:** `crates/sim`, whole; `proto/gp/v1/rules.proto`, `rules/`, `crates/proto`'s generated files;
  in the gateway, the three places that match every event kind (`held.rs`, `strings.rs`, `surface.rs`),
  with plain words that `ears3` finishes; the chains and pins that move.
- **Builds:**
  - **The noise board.** One row for each square firing now: a hidden number, first tick, last tick. The
    combat phase marks it from the shots it already lists (`tell_shot`,
    `crates/sim/src/world/combat.rs:2164`). A square silent for ten seconds closes its row. One that
    fires for a minute gets a new number, so a long fight is news once a minute and not once a shot.
    Only guns firing make a noise: blasts, charges and building do not (**decided**; the ruling says
    gunfire).
  - **Ears.** Every living machine that is not powered down, and every lit standing Stake, at gain 1.
    That is `sensor_of`'s rule for dark units (`crates/sim/src/sight.rs:638`), but not for dark Stakes:
    a dark Stake's sphere still sees (`sight.rs:734`), and it does **not** hear, since hearing is a set
    with power. A structure has no ear. One ear for each holder in each square: its Stake first, else
    its lowest unit id. The rest would hear the same thing.
  - **The round.** Each holder listens over a round of ten ticks, half a second (`ears0` measured five and
    was over its bar): each ear on the tick its row gives, hearing every sound of the ten ticks before it,
    so each is heard exactly once.
    What an ear hears is crossed into its holder's rows on that tick, in the order of the ears' rows.
    Nothing waits for the round to close (**decided**, from `ears0`'s review: at the ceiling the bench's
    half-gathered round came to 16,000 rows, more state than everything kept). A reader part-way through a
    round sees a patch that is true and may yet tighten.
  - **The heard table**, named `ears`, since `World::heard` is taken (`crates/sim/src/known.rs`).
    Section 2 has its row and its moves; it is `NewsBlocks` again, moved at the same calls.
  - **Leaving out** what the holder knows (section 2), from each holder's own list of squares fired from:
    one tick a square, filled from the shot list, for each group and seat. Hashed, saved, and dropped
    with the rows' memory. A unit out of touch keeps its own firing the same way.
  - **One event**, `gunfire_heard`, id 96, private to a seat, when that seat is **told** a patch of at most
    `ear_tight_squares` that it did not hold. Its value is one square of the patch: the one nearest the
    patch's middle, ties to the lowest number. Never raised for a unit's own rows.
  - **Rows**, in `Rules.sensing` from field 10: loudness as a reach, the round's memory, the three
    rooms, how many squares count as tight.
- **Does not build:** anything that reads a row; voices, static, dishes. The kind "voice" is refused by a
  restore until step B, so no saved value means nothing.
- **Hashed and saved, with rooms and refusals:**

| State | Room | Full | A restore refuses |
|---|---|---|---|
| Noise board | 256, one a square | cannot be | over room; a square twice; a first tick after the last; a tick in the future; a number not yet given |
| The next number | one word | at `u32::MAX` the match ends with a typed tick error; unreachable at 256 a tick | |
| A unit's rows | 16 | the oldest makes way, counted under a reason | over room; an empty patch; an unknown kind or strength; one noise twice in a holder; a block for no holder; a first tick after the last; a tick in the future; a number not yet given; rows of one noise that share no square |
| The squares a holder's own guns fired from | 256, one a square | cannot be | a square twice or past 255; a tick in the future; a block for no holder |
| A group's rows | 64 | the same | the same |
| A seat's rows | 128 | the same | the same |

  Rows last heard more than three minutes ago are dropped. The counts of what made way are not hashed, as
  `sighting_room_of`'s are not. Every vector is a `Reserved<T>` that `crates/sim/tests/allocations.rs`
  knows. Capacity is never read.
- **Cost a tick, worst case (estimate):** the listening 0.7 ms, by `ears0`'s measured ceiling, which
  crosses and counts patches and does **not** time what this lane adds to it: finding a noise's kept row,
  leaving out what the holder fired, making way in a full room (usual at the ceiling, where a unit hears
  some 50 squares and holds 16), telling the seat and raising the event. The lane times the whole of it
  against `ears0`'s bar. Gathering 594 shots into 256 marks, small; hashing at most
  312 × 16 + 42 × 64 + 3 × 128 = 8,064 rows of about 52 bytes, 420 KB, some 0.05 ms. The merge at a join is bounded by 42 × 64 rows. The lane prints the gate's
  p99 and mean before and after; the bar is 25 ms and M7 was certified at 13.3 (item 393).
- **Acceptance** (`crates/sim/tests/ears.rs`, new):
  - `a_gun_out_of_sight_is_heard_as_a_patch_that_holds_it`;
  - `a_seat_is_not_told_what_only_a_scout_heard`, then `it_is_told_when_the_scout_reports`;
  - `a_dead_scouts_ears_tell_nobody`;
  - `two_cabled_stakes_cross_to_a_smaller_patch`, and `two_stakes_not_joined_do_not`;
  - `a_cut_keeps_both_copies_and_a_join_crosses_them`;
  - `who_fired_changes_nothing`: the same guns, places and sight, with the firing seat swapped between
    two enemies, several squares at once, and the listener's rows and its feed are byte-identical;
  - `every_gun_sounds_the_same`: Sentry, mortar and raider in one square, one row;
  - `a_seat_out_of_touch_hears_its_own_raid`, and `a_gun_in_touch_is_left_out`, the second with a gun on
    a ten-tick cooldown on each of the round's ten ticks;
  - `a_scout_home_does_not_report_our_own_guns`, one with a gun that has since died;
  - `merging_is_the_same_in_every_order`; `rows_that_share_no_square_are_refused`;
  - `the_dearest_tick_is_within_the_bar`, as counted work;
  - `a_dark_stake_hears_nothing`; `a_minute_of_fire_is_heard_anew_once`;
  - `nothing_fires_on_a_heard_square`; `what_makes_way_is_the_oldest_and_is_counted`;
  - the save and restore with rows in all three holders and a holder mid-round; each refusal;
  - `a_tick_allocates_nothing` with the ceiling's load.
- **The determinism chain:** moves in every scenario where a gun fires in earshot. No behaviour changes,
  and the pull request shows it: the positions, hits and treasuries of each moved scenario are the same.
- **Built** (**decided** where it differs): a holder keeps, for each square its guns fired from, which stretches of
  some four seconds it was fired from in, not one tick, or its later fire would hide a stranger heard there
  before. A unit leaving a Stake is handed them with the rows. The board remembers which seats were told of a
  noise, so a row dropped and heard again is not told twice while the noise lasts. Two noises placed alike, told on one
  tick, are one line. Rows that share no square cannot arise in play, and a save that holds a row without its
  noise's square is refused, so there is no tick error for them. `the_dearest_tick_is_within_the_bar` is the
  bench's timing (`whole_ticks`), not a test of counted work: 300 units in pairs, 150 squares firing, 0.64 to
  0.74 ms on the dearest tick of P3's three seeds, the fastest of three runs, and up to 1.06 in a run the machine was
  slower in throughout; with 42 Stakes and most units at them, 0.32 to 0.35. Hashing it is at most 0.17 more.
- **Bumps:** the snapshot, new tags, the rules revision, event 96. **Contract PR:** yes. **Package:** yes.
- **PLACEHOLDERs** — owner, at S4's stage demo: the loudness (a reach of 96 voxels, four times a base
  sphere); ten seconds of silence; a minute; the memory, three minutes; 16, 64 and 128; tight at 6 squares. None is
  measured on anything but cost. **Asks:** none.
- **Risk:** the riskiest lane. Section 4 says why.

### `ears2` — `crates/sim`: a scout goes to look

- **Branch:** `feat/sim-ears2`. Run 3, beside `ears3`.
- **Reviews:** two; the sim. **Lenses:** no scout does worse than today; no scout goes back and forth.
- **Owns:** `crates/sim/src/survey.rs`, `crates/sim/src/world/ears.rs` for its readers,
  `crates/sim/tests/`; the chains; the operator-output pins.
- **Builds:** a heard square as a place to look, in `depart_or_scan` (`survey.rs:2801`), read from what
  the scout itself knows, its Stake's group while in touch and its own rows once out:

| Order | Place | Change |
|---|---|---|
| 1 | Shut in, or time to go home | none |
| 2 | An old look on the list that needs a second look | none |
| 3 | **A tight patch, freshest first, then the soonest walk** | new |
| 4 | Ground never explored | none |
| 5 | Ground due again: **cells inside a broad patch first** | order only |

  A **tight** patch (at most `ear_tight_squares`) is worth a walk of its own. A **broad** one is not
  a place: it sends nobody, and only says which of the cells a scout would visit
  anyway to take first.
- **What keeps it no worse than today:** with nothing heard, every choice is the same one, and a test
  holds that. One scout for each patch across the whole group: `claimed` (`survey.rs:3217`)
  compares exact squares for one Stake, so the claim here is a new one, on the patch. And while a Stake
  still has ground never explored, at most one of its scouts is on a patch, so a long fight cannot stop a
  seat finding the enemy. A scout does not go to a patch it heard while it was itself being hit. Never where the walk
  passes a known gun, never if it could not be home before the Lull, both by the tests that guard every
  leg now. No patch that holds, or lies on
  the way to, the target of the group's own raid: read from the launched `AttackRow`, from what `orders1`
  says the Stake believes, and from `orders2`'s record. A fight away from that way still draws a scout,
  and the pull request says how often. A scout with probe areas is not held to them for a tight patch: the writ says
  where to patrol, and a gun is a reason to leave the patrol (**decided**; the owner can veto).
- **What stops going back and forth:** a scout on a leg keeps it. A patch is done for a holder once
  a scout has **looked** at each of its squares it can reach. The explored ticks cannot say so: `explore`
  (`survey.rs:714`) marks a cell only for a scout beside its scan column, which a square's middle is not.
  So each row gains a mask of squares looked at since it was first heard, set when a scout stands within
  its own sight of a square's middle with a clear line, and carried home and merged as the row is. More shots do not
  undo that; only a new row can, at most once a minute. A patch whose squares cannot be reached is
  passed over by the same rule as an unreachable cell.
- **Hashed and saved:** the looked-at mask, four words a heard row, and the claim, one row number for each
  scout. It takes the next snapshot number. A restore refuses a mask outside its patch and a claim on no
  row.
- **Cost, worst case (estimate):** on a decision tick, scouts × rows in one group, 64, with one priced
  walk for each scout, as now. It asks for no more walks than today: a tight patch takes the place of a
  cell. Counted by the existing meter.
- **Acceptance** (`crates/sim/tests/survey_ears.rs`, new): `a_scout_goes_to_a_tight_patch`;
  `a_broad_patch_sends_nobody_and_orders_the_due_cells`; `with_nothing_heard_every_leg_is_the_same`;
  `one_scout_for_one_patch_across_the_group`; `unexplored_ground_keeps_its_scouts`; `a_scout_outside_its_probe_areas_finishes_a_patch`; `a_scout_does_not_go_back_while_the_guns_go_on`;
  `it_goes_again_for_a_new_minute`; `it_never_walks_under_a_known_gun_to_look`; `it_is_home_by_the_lull`;
  `a_group_does_not_look_at_its_own_raid`; `a_scout_out_of_touch_does_not_know_what_its_stake_heard`.
- **The determinism chain:** moves wherever a Survey Stake hears a gun. This is the lane that changes
  play. Easy's Survey Stakes do it with no order, so the arena and nightly results may move: recorded,
  not tuned, while balance is paused.
- **Built** (**decided** where it differs): a scout looks at every square it sees or stands on, of a broad patch too.
  Two noises in one patch draw one scout. A scout that meets a gun over its way, or is shut in, is done with the whole
  patch, or it would turn round each time the gun left its sight. "While it was being hit" is within a round of the hearing.
  The way of a raid is the straight line from where it gathers to what it goes after, a square's side to each
  side. While there is a broad patch a scout on its way to a due cell goes on to it. That it
  looked is news it must be home with before the Lull, and does not bring it home early. The cost is not what this
  section planned: one scout of the match a decision tick asks the way to a hearing, the seats and their scouts by
  turns, first which of several squares it walks to soonest, over some turns, then the walk home, then the walk there,
  neither past a gun it knows of. The walk home is priced once more if home, the ground told of or a gun that may reach it
  changed before the scout sets out, and the square is refused if that changed again. One out already asks first, without
  taking the rest out of their round, and stands still while it waits; one on its leg prices none, and checks the route it
  holds against the guns it knows of. A square refused is not asked for again by the same guns and ground from the same
  square, and after that only once there is nothing it never asked for, the one refused longest ago first; a new Push
  forgets them all. A Stake's only scout scans a cell of unexplored ground between two patches. Of two scouts out to one
  patch when their groups join, the one in the later row of the unit table lets it go.
- **Bumps:** the snapshot. **Contract PR:** yes, for the snapshot and the chains. **Package:** yes.
  **PLACEHOLDERs:** none new if the tight figure is `ears1`'s. **Asks:** none.
- **Risk:** gunfire is where the enemy is, so more scouts die. The guard is the known-gun rule, which
  cannot help against a gun nobody knows of. The pull request prints scouts lost before and after.

### `ears3` — `crates/gateway` and `gateway.proto`: what a seat is told

- **Branch:** `feat/gateway-ears3`. Run 3, beside `ears2`; the second to land takes `main` and blesses
  the view goldens again.
- **Reviews:** two; the wire and the fog filter. **Lenses:** what a seat can learn, from order, count,
  timing and absence too; additive, and inside the answer's cap.
- **Owns:** `proto/gp/api/v1/gateway.proto` and its generated files; `crates/gateway`, whole; the view,
  briefing, feed and schema goldens with their Godot copies; `crates/client-gdext/src/view.rs` only if a
  literal there must name the field.
- **Builds:**
  - `GetViewResponse.heard`, field 10: a new message with the kind (gunfire), the patch as 32 bytes, the
    strength, the age as `RememberedContact`'s `AgeStep`, and whether it is heard **now**. No handle, no
    owner, no number. It is a list of its own, never entities, as `remembered` is. At most 128 rows of
    about 50 bytes, on the first page.
  - What is sent: the seat's own rows, and what the commander hears itself. With the owner's test switch
    on in a Push, also what units hold and have not reported, marked as the switch marks the rest
    (`crates/gateway/src/unreported.rs`). Never in a Lull.
  - **The feed:** one line when event 96 comes, "Gunfire heard about square C6.", naming the square the
    event names. Told late, it says so, as other late news does.
  - **The recap:** one line of only what was told: "Your machines heard gunfire, first about square C6 at
    2:10." No number of guns, and nothing about who. If none was told, no line; the recap never says
    "you missed gunfire".
  - **The briefing and `gamectl`'s text:** the patches of the last Push that are still held, by square
    names, since a program outside reads words and not masks. A broad patch is told as
    the span of rows and columns it covers. The row does not keep who heard it, so the words do not say.
  - Square names from one function: column 0 to F west to east, then row 0 to F north to south, as the
    link's page will use.
- **Hashed and saved:** nothing in the sim. The feed's private lines are saved as the others are; no save
  format moves.
- **Cost:** 128 rows sorted when a view is built. Nothing in the tick.
- **Acceptance:** `a_patch_goes_out_with_no_name_owner_or_number` (reads the raw answer, and fails on any
  key not on a list); `the_order_is_the_same_whoever_fired`; `two_equal_patches_are_one_row`;
  `what_only_a_unit_heard_is_not_sent`, and `it_is_with_the_test_switch`, in a Push only;
  `the_recap_does_not_count_guns`; `an_unheard_gun_is_not_mentioned`; the answer's cap with all rows;
  `easy_plans_with_patches_in_view` (`crates/gamectl/tests/operator_host.rs`); `buf breaking`.
- **Easy** reads nothing new here. It plays from sightings, and a patch is not one.
- **Bumps:** none. **Contract PR:** yes. **Package:** no. **PLACEHOLDERs:** none. **Asks:** none.
- **Risk:** a leak by arrangement, not by a field. The swapped-firer test runs over the whole answer.
- **Built** (**decided** where it differs): one row for each patch and kind, at its freshest and best, since
  two rows of one patch would count noises. The rows are paged after `remembered`, under the same byte cap,
  and not held to the first page or to 128: a seat's room and its commander's make 144, and more with the
  test switch on, so `ears5` joins pages. "Now" is the last ten seconds (`sensing.gunfire_silence_ms`), not a
  round, so that it does not follow single shots. What the commander heard itself in the field is
  crossed with the seat's rows before the Push closes, by a reader `ears2` built (`World::seat_heard_with_commander`):
  guns both hear are one row, and the seat's own guns none. What a cut-off Stake handed the commander waits.
  The recap goes by the feed's first line, and where the feed named no square in the round, by what the seat
  holds of the round as it closes ("Your machines heard gunfire about square C6."), since a noise that lasts
  over a Lull is said once.

### `ears4` — two things a player can write

- **Branch:** `feat/proto-ears4`. Run 4. Nothing else in the sim, the verifier or plan-core beside it.
- **Reviews:** two; `proto/**` and the sim. **Lenses:** the contracts, additive, with every reader of a
  predicate found; the two orders do only what their words say.
- **Owns:** `proto/gp/v1/playbook.proto` and its generated files; `crates/{verifier,plan-core,sim}`,
  whole; `rules/` and `rules.proto` for one row; the gateway's vocabulary and beacon-panel answers;
  `crates/client-gdext/src/{vocabulary,editor}.rs`, `godot/scripts/{condition_picker,editor}.gd`;
  `crates/gamectl`'s docs golden; the vocabulary and schema goldens.
- **Builds:**
  - **The sealed condition**, `Condition` field 63, `heard_near`, from the range held for enemy knowledge
    (`playbook.proto:1624`). In words: "gunfire heard near me", or near a Stake of mine.

    ```proto
    message HeardNear {
      NearPlace near = 1;          // as EnemyUnitsNear, with one more arm: the commander
      uint32 radius_voxels = 2;    // required; 0 is refused
      Freshness freshness = 3;     // required, E0209
      Sound sound = 4;             // required; GUNFIRE = 1. VOICE = 2 is reserved for step B
    }
    ```

    `NearPlace` has no arm for the commander today, so `near me` needs one; it takes a number free in
    both `NearPlace` and `Location`. The verifier refuses that arm in the other predicates until they are
    asked for it. The plan's "a voice heard near me" is this predicate with `VOICE`, which step B
    turns on. **Until then a file that says `VOICE` is refused with a code**, so nothing is accepted that
    does nothing.

    It is true only when **every** square of a patch the commander holds has its middle within the
    radius: surely near, not perhaps near. A broad patch over the commander's head does not set it off.
    "Now" means heard within the last round of ten ticks, since a holder listens once a round.
    It reads the commander's own picture, and at a Stake that Stake's too, as the other knowledge
    predicates do (`crates/sim/src/interpreter/cond.rs:506`).
  - **The Defend setting**, `DefendSettings` field 7 (held, `playbook.proto:2482`): "a guard goes to look
    at gunfire". Off unless written. When on, one guard, the lowest id, walks to the nearest square of a
    tight patch and home again. Only when the Stake has no quarry, never the last guard at home, never
    one that is hurt or escorting. How far it goes follows
    `pursue` (`defend.rs:611`): `NEVER`, no farther than the engagement radius; `SPHERE_EDGE`, the sphere;
    `WHILE_IN_REACH` has no distance today, only what the party sees, which a sound is not, so it takes a
    rules row, one base sphere past the sphere's edge. It goes
    once for each row, by `ears2`'s "done" rule. It is a leg between `fall_back` and the escort in
    `run_guard` (`crates/sim/src/defend.rs:871`), and gives way to a quarry at once. It fires only at
    what it sees inside the engagement zone, as today (`defend.rs:663`).
  - The verifier's shape checks, the size and cost of one more predicate, plan-core's chips and prose,
    the editor's rows.
- **Hashed and saved:** the setting, with the Stake's settings and in `orders3`'s kept table; the guard's
  leg, one square number for each Defend row, or none. Rooms are those tables' own. A restore refuses a
  leg on a Stake without the Defend writ, a square past 255 and a guard that is not that Stake's. The
  predicate keeps no state.
- **Cost, worst case (estimate):** a predicate reads at most 128 rows of 256 bits. The bits inside the
  radius are worked once for each evaluation, and each row is then four words compared. Defend reads 64
  rows for each Defend Stake on a decision tick, and prices at most one walk.
- **Acceptance:** `gunfire_surely_near_sets_it_off`; `a_broad_patch_overhead_does_not`;
  `it_does_not_know_what_a_far_stake_heard`; `a_voice_is_refused_until_there_are_voices`;
  `no_radius_and_no_freshness_are_refused`; `a_guard_goes_once_and_comes_home`; `off_by_default`;
  `the_last_guard_stays`; `a_quarry_calls_it_back`; `it_goes_no_farther_than_pursue`;
  `it_fires_on_nothing_it_does_not_see`; `a_guard_out_keeps_the_setting_it_left_with`; round trip,
  report and vocabulary goldens; the restore refusals; `buf breaking`.
- **The determinism chain:** the new blocks write nothing while empty, so only a chain whose playbook
  uses them should move. Report goldens move with the snapshot and the verifier's version.
- **Bumps:** the snapshot and tags, `VERIFIER_VERSION`, the rules revision (one row). **Contract PR:** yes. **Package:** yes, `godot/`.
- **PLACEHOLDERs:** how far a guard goes under `WHILE_IN_REACH`, 24 voxels past the sphere — owner, at
  S4's stage demo. **Asks:** none.
- **Risk:** a missed reader of a predicate, as with any new one; the acceptance loops over them all.
- **If it proves too big:** the Defend setting splits off cleanly as a second pull request.
- **Built, the condition** (**decided** where it differs): `my_commander` is arm 4 of `NearPlace`, held in
  `Location`, and any other predicate that names it is refused (`E0423`). `VOICE` is a value of `Sound`, so a file that says it decodes, and is
  refused by name (`E0032`); the editor never offers it. "Now" is a last shot under two rounds ago, not one: a holder
  listens once a round to what the round before held, so one round would miss half of what it hears. A shorter window counts as
  two rounds, and one longer than a sound is kept is warned of (`W0725`). Each square of a row is asked after, and each is counted, up to
  the first outside. Distance is on the map.
- **Built, the setting** (**decided** where it differs): `look_at_gunfire`, which can be written false. The guard's leg is kept
  by its unit row, with its noise's number, and not one for each Defend row, so a guard on orders its Stake has changed
  since has one too. "Done" is kept for each Stake, by the noise's number, 32 of them. A walk is refused for good for that noise.
  Every column of the way, not the square alone, lies within the distance. One Stake of the match asks a tick, by the seats'
  turns, beside the scouts' one. The leg is looked at again on each decision tick, by the guns known then. It holds the Stake
  that sent the guard, and stands until the guard is back in touch, so no other goes meanwhile. A quarry, or a commander to
  escort, calls back a guard in touch, and one out of touch only by what it sees.

### `ears5` — `crates/client-gdext` and `godot/`: heard, and seen to be rough

- **Branch:** `feat/client-ears5`. Run 4, beside `ears4`, which has the editor's files; `strings.gd` and
  `client_check.gd` are taken in turn.
- **Reviews:** two; the decoder of an answer. **Lenses:** malformed input; the client decides nothing.
- **Owns:** `crates/client-gdext/src/{view,variant,sound,synth,strings}.rs`,
  `godot/scripts/{vista,sound,strings,client_check,watch_check}.gd`, one shot in `SHOTS`
  (`xtask/src/main.rs:531`), one entry in `docs/agents/client-pieces.md`.
- **Builds:** each patch as its squares shaded on the ground, drawn as sent: one wash over the whole
  patch, no mark in its middle, fainter with age by the step sent, and a different look from a remembered
  contact. The strength in words on hover: "Gunfire, faint, unconfirmed." A distant thud, from the
  patch's middle and muffled, once, when a row is heard now; words only when it was told late
  (`fog-brief.md:212`). The client never spreads, narrows or moves a patch.
- The decoder refuses a patch that is not 32 bytes, an empty one, an unknown kind, strength or age step,
  and a list past the cap, each with its own error.
- **Acceptance:** each refusal; `a_patch_is_drawn_whole_and_unmarked`; `late_gunfire_makes_no_sound`;
  the check on a real host; the new shot's golden. The watch check is run by hand, since it is outside
  `cargo xtask ci`.
- **Hashed and saved:** nothing. **Cost:** at most 128 patches laid over one 16 by 16 texture for each
  age step. **Bumps:** none. **Contract PR:** yes, for `xtask` and `client-pieces.md`. **Package:** yes. **PLACEHOLDERs:** the wash and the thud's level — owner,
  at S4's stage demo. **Asks:** none.
- **Risk:** many overlapping patches look like fog. They share one wash, so overlap does not darken.
- **Built** (**decided** where it differs): in files of its own, `crates/client-gdext/src/heard.rs` and
  `godot/scripts/heard.gd`; no word needed `variant.rs`, and there is no `strings.rs` in the client. One
  picture of the whole map and not one for each age step: a square takes the look of the freshest patch
  over it, with a line along the edge where the look changes. What was not told, which only the test switch
  sends, is a second picture, in white stripes. The decoder also refuses a "now" outside a Push, an
  unreported row with no switch on, and one patch twice; the cap is 144 told rows, the seat's room and its
  commander's, and 16,000 unreported. The words are of one patch, the freshest under the cursor and the
  better heard of two alike, with its age: "Gunfire, faint, unconfirmed. Heard in the last ten seconds." The
  line along a wash's edge does not fade, so the oldest is seen on bright ground. The thud is for a patch
  that was not heard "now" in the view before, and not for one that only narrowed, or that shifted as the
  commander walked; nor is there one in a Push's first view, which still marks the last Push's gunfire as
  "now", since no time passes in a Lull. What is told within ten seconds of being heard thuds, whoever
  brought it. A held listing is read by the phase it began in. The lane also mended the ear itself, which
  had played nothing the view alone tells in a hosted match since it was built. The shot is drawn from the
  gateway's own pages.

## 4. The riskiest lane

**`ears1`.** Three things can go wrong in it, and two would look like success:

1. **It tells on somebody.** A row left out for the wrong reason, or an order set by the hidden number,
   says who fired, and no crash shows it. The swapped-firer test compares bytes, in the sim and again in
   the gateway's answer.
2. **It tells too early.** The table moves at every place news moves, in `world/picture.rs` and `world/news.rs`, and one missed
   place loses rows or gives a seat a unit's rows. It uses the news' own calls rather than a second list
   of them.
3. **It costs too much.** `ears0` settles this first.

Next is `ears2`, because it changes how every match with a Survey Stake plays.

## 5. The open points

| Point | Class | Choice, and why |
|---|---|---|
| Where a heard row lives | engineering: decide | A table of its own, in news-shaped blocks. A `Look` needs an asset, and everything that aims reads looks |
| How it moves | engineering: decide | With news, at the same calls. That is the rule "a seat never knows what only a unit has heard" already built and tested |
| Rooms when full | engineering: decide | The oldest makes way and is counted, as sightings do. Refusing new rows would make a long fight deafen a Stake |
| What is audible in step A | engineering: decide | Guns only, as ruled. Blasts, charges and building can join as rows later, each with its own word |
| One loudness for all guns | engineering: decide | Follows from "never what or whose" |
| Gunfire's disc | engineering: decide | The faint ring's, at every strength, so that one machine tells a direction and it takes two to pin a gun |
| Own guns heard unlabelled | engineering: decide | The only rule under which a silence says nothing. Told, not asked; the owner can veto |
| Crossing by the hidden number | engineering: decide | Two ears that hear one burst at one moment know it is one burst. The number never leaves the sim |
| Tight and broad | engineering: decide | One figure, 6 squares, for Survey, Defend and the event, so the three never disagree |
| A dark Stake sees and does not hear | engineering: decide | Its sphere runs off its key-core; an ear is a set, and needs power |
| The condition's `VOICE` | engineering: decide | Reserved now, refused by name, and turned on by step B |
| "Near" means surely near | engineering: decide | A commander that flees at every quarter-map wedge would never finish a route |
| Easy | engineering: decide | Reads nothing new in A. Its scouts gain by themselves. Playing on what it hears belongs with step B's voices |
| P7 likely misses 1 ms whole | engineering: decide | Measured in `ears0`, gated in B. The fallback in the plan's section 4 covers it, and a lost Mast costs no line |
| Do guards go to look unless told? | decided, and told to the owner on 2026-12-28, who can veto | No. Off unless written. `signals.md` says guards "may be told to go out to one", and a guard drawn off by a burst is a feint anyone can play. The other answer is one default and moves every Defend chain |

## 6. What step B gets

The sum with a real gain, loudness and floor; a table with a kind, a signature and a hidden true kind; a
crossing rule already moving by cable and on foot, to which B adds the murmur; a view, a feed and a
drawing that take a second kind; `VOICE` waiting in the condition; and P7's figures. Two things do
**not** carry over, and are said here so nobody assumes them: the disc, which is gunfire's alone, and
gathering by square, since each call is its own.
