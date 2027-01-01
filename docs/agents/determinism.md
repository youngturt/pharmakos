<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The determinism rules in full (AGENTS.md §4)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It holds §4's examples, mechanisms and lists, each under a copy of the heading it sits under in AGENTS.md, which keeps every rule's heading and its short form, moved here verbatim from AGENTS.md to keep short the file that every session loads. AGENTS.md keeps every numbered rule and item with its headline, and every *must* and *never* that binds work anywhere in short form. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "§N", "rule N", "item N", "above" and "below" in the moved text are AGENTS.md's; its links are rewritten to resolve from this file, and nothing else in it is changed. Read this before your first edit under `crates/` or `xtask/`, or to `clippy.toml`, `tests/golden/` or `scenarios/`, and before you add sim state or bless a golden. Read it as well before you review a pull request whose diff touches those paths or takes one of those actions.

## From AGENTS.md: 4.1 Integer newtypes, never bare numbers

```rust
// DO — a unit type per quantity; the compiler stops you mixing them.
/// Position along one axis, Q16.16 voxels.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Fx(i32);

impl Fx {
    pub const ONE: Fx = Fx(1 << 16);

    /// One of the sim math module's audited widening casts (§4.3): i16 → i32 cannot
    /// truncate, and a const fn cannot call `i32::from`.
    #[allow(clippy::as_conversions)]
    pub const fn from_voxels(v: i16) -> Fx { Fx((v as i32) << 16) }

    pub fn checked_add(self, rhs: Fx) -> Option<Fx> { self.0.checked_add(rhs.0).map(Fx) }
}

// DON'T — a bare i32 "in some unit" is how Q16.16 gets added to whole voxels.
pub fn move_unit(pos: i32, speed: i32) -> i32 { pos + speed }
```

## From AGENTS.md: 4.2 No floats

```rust
// DON'T — f32 rounds differently across targets, and `sqrt` is the classic offender.
let d = ((dx * dx + dy * dy) as f32).sqrt();
if d < radius { engage(); }

// DO — compare squared distances in Q32.32. Range checks use r², never a square root.
let d2: Sq = Sq::between(a, b);
if d2 <= radius.squared() { engage(); }

// DO — angles are u16 with a 4096-entry lookup table; no trigonometry at run time.
let heading = Angle::from_delta(dx, dy);          // LUT
let step = TRIG.cos_sin(heading);                 // fixed-point pair
```

## From AGENTS.md: 4.3 No `as` casts

```rust
// DON'T — silently truncates, and the bug only appears at 65 537 HP.
let hp: u16 = damage as u16;
let idx: usize = beacon_id as usize;

// DO — a conversion is a decision; make it one.
let hp: u16 = u16::try_from(damage).map_err(|_| SimError::HpOutOfRange { damage })?;
let idx: usize = beacon_id.index();   // newtype method, documented and bounded
```

## From AGENTS.md: 4.4 No `HashMap` / `HashSet` in sim, plan or gateway state

```rust
// DON'T — iteration order depends on RandomState, so the hash chain diverges per process.
use std::collections::HashMap;
let mut units_by_beacon: HashMap<BeaconId, Vec<UnitId>> = HashMap::new();
for (beacon, units) in &units_by_beacon { settle(beacon, units); }   // order is luck

// DO — a dense table indexed by id, or an ordered map.
let mut units_by_beacon: BTreeMap<BeaconId, SmallVec<[UnitId; 8]>> = BTreeMap::new();
// or, for persistent snapshot-friendly state:
let roster: imbl::OrdMap<BeaconId, Roster> = ...;
```

## From AGENTS.md: 4.5 No wall-clock time

```rust
// DON'T — anything reading the host clock makes the sim depend on how fast the machine is.
let now = std::time::Instant::now();
if now.duration_since(start) > Duration::from_secs(3) { flee(); }

// DO — game time only. Times in playbooks are game milliseconds, never ticks.
if self.tick >= self.started_at + Ms(3_000).to_ticks() { flee(); }
```

Lint: `clippy::disallowed_types` covers `Instant`, `SystemTime`, and `std::time::*` clocks, and
`clippy::disallowed_methods` covers the readers (`Instant::now`, `SystemTime::now`). Wall time is
legal in one place only: a crate on the wall's list (§4.9), where the allowance is passed on the
command line by `cargo xtask clippy`. The Lull timer is a UI/host concern the sim never reads, so it
belongs on that side of the wall like any other clock. Performance measurement in wall-clock time
goes behind the wall too: `cargo xtask clippy` lints a bench target like the crate that owns it, so a
bench inside a deterministic crate reports *counted work* — steps, nodes, components — and a
millisecond figure comes from a walled crate driving the sim from outside (see `clippy.toml`'s
reason strings). There is no `perf` feature and no per-module escape hatch — if you think you need
one, that is a contract change, and §5 says how to raise it.

The gateway reads no clock either, so the host must give it ticks in every phase the sim does not
advance — a Lull, a recap, an ended match: the client reports its clock through the admin-scoped
`report_host_clock`, and `gamectl scenario run` and `gamectl seat doctor`, which host a match with
no client and spend no host time in a Lull, pass each Lull's whole length to
`Surface::set_phase_remaining_ms`, a host-side call no seat can reach. Without that, the rate
limits, the audit log's stamps and token expiry, which count in the gateway's ticks, would stand
still for the whole phase; a reported clock that runs backwards or jumps too far is refused, never
clamped (decisions-log items 99, 103 (8) and (9), and 107 (3)).

## From AGENTS.md: 4.6 Ordered iteration, always

```rust
// DON'T — collecting intents from tasks or channels and applying them in arrival order.
let intents: Vec<Intent> = rx.try_iter().collect();
for i in intents { apply(i); }

// DO — establish a total order before anything mutates the world.
let mut intents: Vec<Intent> = gather();
intents.sort_unstable_by_key(|i| (i.seat, i.beacon, i.unit, i.kind_ord()));
for i in intents { apply(i); }
```

## From AGENTS.md: 4.7 Split seeded RNG streams

```rust
// DON'T — one global RNG, so adding a single roll anywhere shifts every later roll.
let x = rand::thread_rng().gen_range(0..10);

// DO — a stream per purpose, derived from (match seed, stream, tick, seat).
let mut rng = self.rng.stream(Stream::CombatSpread, self.tick, seat);
let spread = rng.range_i32(-SPREAD, SPREAD);
```

## From AGENTS.md: 4.8 Per-tick state hash — and hash everything you add

```rust
// Every tick, after the world settles.
let h: u64 = world.state_hash();          // xxh3 over the tables in declared order
self.hash_chain.push(h);

#[cfg(debug_assertions)]
debug_assert_eq!(h, golden[self.tick.index()], "desync at tick {}", self.tick.0);
```

**The rule that catches most desyncs:** any field you add to sim state must be added to *three*
places in the same PR — the state hash, the snapshot/restore round-trip, and the golden files. A
field that affects behaviour but is not hashed is a latent desync, and CI will only catch it once
two operating systems disagree. That includes the per-seat kill-credit counters (at most three per
asset) and their largest-remainder apportionment: they are hashed state like everything else.
Widening the snapshot has one more consequence to plan for: the fixture snapshot is one of
`report_hash`'s inputs, so every verifier report golden moves with it. Re-bless them in the same
PR and say why (decisions-log item 109). A change to how an existing hashed column is *computed*
moves the chains just as a new field does, with no field added: the PR re-blesses every chain and
golden it moves and names the rule that moved them (decisions-log item 114). A column added to a
table may be hashed as a block after the table's rows rather than inside each row, so a table that
holds no row hashes the same bytes as before and a chain that never fills it does not move; the
three places above still apply, and the PR still names every chain that moves (decisions-log item
136, the target table's order, rotation and footprint blocks).

For the chunk store there is a **fourth** place: a voxel write must *mark its chunk* so that
`settle` refreshes the chunk's digest. Miss the mark and the bytes change while the digest does
not — the hash is stale rather than missing, no golden moves, and nothing goes red until a replay
disagrees. Only `set` and `crater` may reach a chunk after generation, and both mark; a new write
path joins that pair and never bypasses it. A seat's ground (M7's `sense1c-ground`,
`crates/sim/src/ground.rs`, decisions-log item 377) is the second case: a write to it must *mark its
cluster*, and only `Sheet`'s own `set` and `take` may reach a column, and both mark.

A table **derived** from the match's inputs is the exception that proves the rule: the feature table
(vents and seams) is a pure function of the seed, the rules and the occupied seats, so it is not
hashed per tick and not carried in the snapshot. It is generated with the map, regenerated by
`Snapshot::restore_into`, and pinned by its own golden
(`tests/golden/mapgen/expected.features.txt`). What it derives from the world, a feature's liveness,
is read from voxels the chunk digests already hash. A derived table that starts to hold anything a
tick writes is state, and goes into the three places above (decisions-log item 131).

A vector the world owns that a tick fills is a `Reserved<T>` (`crates/sim/src/reserved.rs`), whose
clone keeps the original's room and which a restore gives its room again
(`World::reserve_table_rooms`); `crates/sim/tests/allocations.rs`'s source guard,
`every_vector_the_world_owns_keeps_its_room_or_says_why_not`, walks every type the world owns and
fails on a plain `Vec`, `VecDeque`, `String` or `Box<[T]>` it is not told the bound of, and on a
`Reserved` field whose room no impl of its own type states (a struct literal's `with_capacity`, a
`vec![v; n]` buffer, or `reserve` or `reserve_total` on the field;
`the_room_check_finds_every_reserved_vector_given_no_room` is its must-trip test). Capacity is never
state: nothing in the sim branches on it (decisions-log item 201). A list a commit can grow has its
room stated in the source and a typed refusal past it: the Defend protect list's `protect_room_of`;
each seat's own list-settings and Attack avoid-area rooms, `seat_list_room_of` and
`seat_avoid_room_of` (the seat's beacon rows times `TARGETS_PER_BEACON` and
`AVOID_AREAS_PER_BEACON`), so one seat's lists never fill another's, a commit past its own seat's
room writing nothing and failing `targets_unwritten`, and `crates/sim/tests/list_rooms.rs` holding
each room, and the interpreter's `MAX_ROUTE_STEPS`, to at least the committed size budget, and
`MAX_HANDLERS` to at least half the budget (the working handlers a budget can hold); and planted
charges, one a beacon row (`PlantRefused::Full`, the carrier keeping its charge). The sighting
table's room is every asset the world's tables can hold alive at once (`sighting_room_of`): a seat
forgets its stalest sighting for room, by age alone, and the world counts what each seat forgets, a
count that is never hashed or saved. The last reports' room is a row for every unit and, for each
seat, as many lost units' as its share of the unit table (`LastReports::with_room`): a loss past it
is refused (`LoseRefused::NoRoom`) and counted (decisions-log item 362). The fallen Stakes' last
reports have, for each seat, its share of the beacon table (`FallenStakes::with_room`): one past it
is refused (`FallenRefused`) and counted (decisions-log item 368). The warnings' room is a row for
every unit beside every Stake and every structure (`WarningTable::with_room`; decisions-log item
390). The avoid and probe areas that units in the field still go by count in the same rooms: a Stake
is counted for the longer of its live and its kept avoid areas, with the areas of each force that
outlived its writ beside them, and kept probe areas take room in the seat's list room. A record of
kept orders, a raid's or another unit's, has a living unit, so the records have a row for every unit,
as the units' refuges do, and a kept protect list has a room of its own (`KeptTable::reserve`;
decisions-log item 398). The keys, the sets and the last touches have a row for every Stake and every
unit, and the word of pages a row for every two Stakes, all filled from the start
(`OnTheAir::reserve`). What was heard has a fixed room for each unit, group and seat
(`sensing.unit_ear_room` and its two fellows), where the hearing last heard longest ago makes way and
is counted; the noise board and each holder's list of squares its own guns fired from have a row for
each of the map's 256 squares, which cannot be passed (`EarTables::reserve`). For each unit
there is one number for the noise a scout is out to look at, one mark for whether it owes a cell, and a
row of fixed size for what it was refused, which has a place for each of the map's 256 squares and holds
none twice; and for each seat one number for whose turn it is to ask the way. For each unit there is also one
place for where a guard is out to look, and for each Stake the numbers of the last 32 noises its guards are done with,
where the oldest makes way and it and all before it count as done with. The raiders a Stake has not heard are lost have, for each seat, its share of
the unit table (`seat_loss_room_of`): past it the Stake takes the raider for lost at once, and the
world counts it (item 398). A restore refuses a save with a seat over its beacon share, its list
room, its avoid-area room, its loss room, its sighting room, its last reports' room or its fallen
Stakes' room, with more warnings than their room, or holding a charge no run plants
(`SnapshotError::OverBeaconShare`, `OverListRoom`, `OverAvoidRoom`, `OverSightingRoom`,
`OverReportRoom`, `OverFallenRoom`, `OverWarningRoom`, `OverLossRoom`, `ChargeOutOfPlay`,
`ChargesOverRoom`; decisions-log items 209, 219, 362, 368, 390 and 398).

## From AGENTS.md: 4.9 The wall is a crate boundary

Floats and wall-clock time are permitted only in the walled presentation/solve layer — rendering,
meshing, camera, UI easing, the Lull timer, and any offline solver whose output is converted to
integers before it is used.

**The wall is a crate boundary, not an `#[allow]` sprinkled through the tree.** Clippy has no
per-path allow-list, so the mechanism is this and nothing else:

- The walled crates are named in one place: `WALLED_PACKAGES` in `xtask/src/main.rs` (today:
  `presentation`, `solve`, `client-gdext`, `mesher`, `bench`; the last three exist). `clippy.toml`'s
  header repeats the list for readers.
- `cargo xtask clippy` pass 1 lints the whole workspace *minus* those crates with the full deny set;
  pass 2 lints those crates with `-D warnings` plus the float, cast, hash-map and clock allowances,
  **passed on the command line**. Nothing in the source asks for the allowance. The wall lifts
  exactly the lints in `WALL_ALLOW` (`xtask/src/main.rs`) and nothing else: the panic lints
  (`indexing_slicing`, `unwrap_used`) and the rounding lint (`integer_division`) stay denied inside a
  walled crate too, so a walled crate still reads slices through `get` and divides through
  `checked_div`. A scoped run (`cargo xtask clippy -p <crate>`, which the versioned pre-commit hook
  makes for each crate a commit touches) lints a walled crate named outright in pass 2, with the
  wall's allowances, and any other value, a glob or a package-id URL included, in pass 1; the
  research pass runs only unscoped (decisions-log item 136).
- `cargo xtask wall-guard` then fails the build if `sim`, `plan-core`, `verifier`, `operator`,
  `gateway` or `gamectl` depends on a walled crate, transitively included. That list is
  `WALL_GUARDED_PACKAGES` in `xtask/src/main.rs` — the research guard's crates less the walled
  `bench`, plus the sim, which cannot join the research guard because the sim is the crate that
  *defines* the `research` feature. The sim is on the wall's list because it is the crate that owns
  hashed state, so it is the one the wall exists to protect. That dependency edge is what makes the
  allowance safe, and it is only visible to CI because the wall is a crate.
- `wall-guard`'s second relation keeps the client side of the wall away from the core: `CLIENT_WALL`
  in `xtask/src/main.rs` pairs a walled crate, line by line, with what it may never reach,
  transitively included (`client-gdext`: the sim, the verifier, plan-core, the gateway and the
  operator, the crate of gameplay decisions, on the owner's decision of decisions-log item 118 (5);
  `mesher`: the sim), and fails too when a crate a line names has left the workspace.
  `crates/client-gdext/tests/no_sim.rs` checks the client's line from `Cargo.lock` as well. A walled
  crate on the client side of the wall joins by adding its own line; `bench` has none, because it is
  the walled harness §4.5 sanctions and exists to drive the sim from outside. The rule is not "no
  walled crate reaches the sim", which would forbid that harness (decisions-log items 102 (3), 116
  (6)(d) and 131).
- Adding a crate to `WALLED_PACKAGES` widens the allowance for that whole crate, so it is a contract
  change (§5) and needs owner approval.

Two planks hold inside a walled crate as well:

- It never writes sim state, and nothing in the tick calls into it.
- Anything crossing back into the sim crosses as an integer newtype, converted at a named boundary
  function.

What this rules out: a float or clock module *inside* `pharmakos-sim` (or any other deterministic
crate) with a crate-local or module-local `#![allow(clippy::float_arithmetic)]`. Pass 1 lints that
crate with the deny set, but an inner `#![allow]` would win, `wall-guard` could not see it because
there is no dependency edge to see, and CI would go green over a determinism hole. A `#[allow]` on a
determinism lint outside a walled crate is exactly the workaround §5 forbids.
