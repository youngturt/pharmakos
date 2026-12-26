<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The crate map in full (AGENTS.md §3)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It holds the crate table, with what each crate does and may depend on, and the decision on internal boundaries, moved here verbatim from AGENTS.md §3 to keep short the file that every session loads. AGENTS.md §3 keeps dependency rules 1 to 5 with their headlines: rules 1 and 5 in full, the others in short form. Since its second slimming pass, rule 3 in full and AGENTS.md's former short crate table and internal-boundaries note are at the end of this file. Where a summary there and the text here seem to differ, the text here governs, and the pull request says so. "§N" and "rule N" below are AGENTS.md's. Read this before your first edit under `crates/` or to the root `Cargo.toml`. Read it as well before you review a pull request whose diff touches those paths.

| Crate | Does | May depend on |
|---|---|---|
| `crates/proto` — `pharmakos-proto` | Generated prost types for `gp.v1` (playbooks, templates) and `gp.api.v1` (gateway), the canonical JSON mapping with the one JSON grammar (`json::grammar`) that the codec, the direct reader and plan-core's JSONC reader go through, and the quoting door (`Quoted`, `Said`) through which proto, plan-core, the verifier and the gateway build every sentence that carries a player's text, and the voxel run-length codec (`chunk_rle`) the gateway's view feed encodes with and the client decodes with, and the transport's message bounds (`transport`: the largest request, `MAX_MESSAGE_BYTES`, the largest answer, `MAX_ANSWER_BYTES`, a server frame's header, `SERVER_FRAME_HEADER_BYTES`, the largest frame, `MAX_ANSWER_FRAME_BYTES`, and the longest request id, `MAX_ID_BYTES`) that the gateway holds itself to and the client sizes its buffers from, and the doctrine's one check (`doctrine`) with the names a library file may carry (`library`), which the operator, plan-core and the gateway call (decisions-log items 292 and 293). The single schema source. Licensed `MIT OR Apache-2.0`, unlike the rest. | `prost` |
| `crates/sim` — `pharmakos-sim` | The deterministic sim: 20 Hz fixed tick, integer maths, SoA tables, 32³ copy-on-write chunks, runner (Lull/Push/recap), playbook interpreter, mandates, programs, Quartermaster, power grid, combat, kill-credit counters, pathing/ETA, map generation, snapshot/restore, replay, per-tick xxh3 state hash. `fork` lives **here and nowhere else**, behind `feature = "research"`. | `pharmakos-proto`, and the determinism crates (`xxh3`, `imbl`, `postcard`/`rkyv`, pathfinding primitives) |
| `crates/plan-core` — `pharmakos-plan-core` | Playbook core: canonical form, JSONC round-trip (comments survive), JSON Patch (a dialect stricter than RFC 6902, whose inverse is an exact `undo` form), `render_plan` prose, the interface-time and `$`/`kW` arithmetic re-exported from the verifier, travel estimates through the `TravelEstimator` seam its caller binds, and `stack`, the stated stack (`PLAYER_TEXT_STACK`) of every thread of `gamectl` and the gateway that reads player text. In process with the gateway. | `pharmakos-proto`, `pharmakos-verifier`, `pharmakos-sim` *only* as `default-features = false` |
| `crates/verifier` — `pharmakos-verifier` | Seal inspection: decode → structure → resolve → semantics (QUICK) → estimate → lint (FULL). Diagnostic catalogue, `report_hash`, and the rules table's door (`read_rules`: its limits, interface rates, prices and walking rows; the bound of an interface row against the sim's `i32` is the sim loader's, `RulesError::RowPastTheSim`, decisions-log item 169). Spec §5's interface-time arithmetic (`interface.rs`) and the `$`/`kW` projection (`projection.rs`), moved down from plan-core in S1 and re-exported by it, and the walking lower bound (`walking.rs`), new in S1 (decisions-log item 133). | `pharmakos-proto`, `pharmakos-sim` *only* as `default-features = false` |
| `crates/operator` — `pharmakos-operator` | The built-in operator: templates + utility scoring, the safe playbook, the wizard's suggestions, Easy/Normal/Hard, and the Steward that reads a checked doctrine into each round's claims (`doctrine.rs`; decisions-log item 292). An ordinary gateway client with no privileged reads: from T18 it reaches the match only through a call closure over `gp.api.v1` JSON-RPC, which the gateway binds to that seat's own in-process token (`serve::InProcessSeats`) and `gamectl host` adapts to `serve::Operators` — a `BuiltInSeat` plays a seat; an `Advisor` returns a human seat's safe playbook and suggestions, which the host files — and it reads the public rules text for its tuning rows (decisions-log item 111). Filing on a miss is the gateway's (`begin_push`) and executing a sealed playbook is the sim's. | The library: `pharmakos-proto` only. Its tests may add `pharmakos-gateway` as a dev-dependency (T18 needed none); an operator test that hosts a match lives in `crates/gamectl/tests` |
| `crates/gateway` — `pharmakos-gateway` | Seat Gateway: JSON-RPC over a localhost WebSocket, tokens, scopes, fog filter, rate limits, event bus, snapshots, private match cache, saves and resume, and the private replay's inputs. Hosts the match, and refuses at its start a rules table the verifier refuses. With no socket, `serve::External` hosts a headless match for the external seat, holding that seat's token itself (decisions-log item 231). | `pharmakos-proto`, `pharmakos-plan-core`, `pharmakos-verifier`, `pharmakos-sim` *only* as `default-features = false` |
| `crates/gamectl` — `pharmakos-gamectl` (bin `gamectl`) | CLI: `verify`, `schema`, `docs`, `doctrines` (the library's shipped doctrines in words, which the lobby offers at a built-in seat, decisions-log item 295), `scenario run`, `arena` (a scenario's seats played against each other over a seed set, decisions-log item 233), `seat doctor`, `host`, and the experimental `match` commands (`new`, `call`, `submit`, `brief`, `serve`: the external seat, decisions-log item 231; and `tally`, which is not the seat's: it replays a match's folder with no fog and counts its events for the folder's keeper, decisions-log item 234), every command run on one thread of the stated player-text stack. No `connect` in v1. `scenario run` hosts a headless match and `host` serves one to the Godot client over its own stdio pipe (the config line in on stdin, the announce line with the port and the tokens out on stdout, exit when stdin ends), which is why the gateway is on the list. From T18, `host` links the built-in operator and adapts its client to the gateway's in-process seats (decisions-log item 111); from T18b, `scenario run` seats a `builtin` seat with Easy through `serve::InProcessSeats` (decisions-log item 113). | `pharmakos-proto`, `pharmakos-plan-core`, `pharmakos-verifier`, `pharmakos-gateway`, `pharmakos-operator`, and `pharmakos-sim` *only* as `default-features = false`, because the gateway's API is written in the sim's types. `gamectl` drives a match only through the gateway's `Host` and `Surface`, and the external seat's through `serve::External`, never through the sim's `Runner` (decisions-log items 109 and 231) |
| `crates/mesher` — `pharmakos-mesher` | The **walled** greedy mesher: integer chunk data and `.vox` models in, vertex and index buffers out, under the per-frame upload budget the client applies. Links without gdext, so the headless CPU proxy and the CI geometry check reuse it. | `dot_vox` later; nothing from the sim. Never depended on by `sim`, `plan-core`, `verifier`, `operator`, `gateway` or `gamectl` — `cargo xtask wall-guard` fails the build over it (`WALL_GUARDED_PACKAGES`, §4.9) |
| `crates/client-gdext` — `pharmakos-client-gdext` | **Thin** gdext bridge (`cdylib` + `rlib`): marshals gateway calls and mesh buffers between Godot 4.7 and Rust. It marshals; it does not decide, and rule 4 names the pieces that schedule or draw without deciding. | `godot` (gdext), `pharmakos-proto`, `pharmakos-mesher` |
| `crates/bench` — `pharmakos-bench` | The **walled** timing harness for P1 (decisions-log item 131): QUICK's p50 and p99 over the committed verifier cases and `budget_128`, and the wall-clock cost of a decision tick per size unit from a hosted match whose playbooks sit at the size budget; and, from S2's `g3h` and `g3r` (decisions-log items 149 and 151), G3′-real's 8-minute segment at the gate's load with its phase, repath, drift, combat, footing and support-search figures, and the power sweep run by hand with the certifying runs; and, from S3's `cert3` (decisions-log item 218), the commands S3's gates are certified on, each naming its commit and stamping every line with what it sampled: P1's certifying run (`p1_certify`, with the editor's end-to-end wait and E12's seed rule), the decision tick's cost per counted unit by kind (the covering kinds, near and far, among them), and G3′-real's watch (the view feed's bytes, each seat's peak sightings and the breach search at the gate's load). Published by `cargo xtask perf-alarms`, and the segment's tick read by `cargo xtask g3-budget`, and P1's and P3's report lines by `cargo xtask p1-budget` and `cargo xtask p3-budget`. Never shipped. It restates the verifier goldens' fixture, and `tests/harness.rs` holds the restatement to the committed reports. | `pharmakos-proto`, `pharmakos-verifier`, `pharmakos-gateway`, and `pharmakos-sim` *only* as `default-features = false`. It takes no `CLIENT_WALL` line, because it exists to drive the sim from outside; no deterministic crate may depend on it (`WALL_GUARDED_PACKAGES`, §4.9) |
| `xtask` | `cargo xtask ci` and friends. Dev-only, never shipped, std-only, no dependencies. | nothing |

> **Internal boundaries — decided (decisions-log items 56 and 70).** There is **no `math` crate**:
> the integer newtypes (`Fx` Q16.16, `Sq` Q32.32, `Angle` u16 + LUT, HP, `$`, `kW`, `Tick`, `Ms`),
> the RNG streams, the canonical encoding, the state hash, HPA\* and the map generator stay as
> modules inside `pharmakos-sim`. `plan-core`, `verifier` and `gateway` already depend on the sim
> with `default-features = false` for exactly the snapshot and knowledge types such a crate would
> split out, so it would add a crate without removing a dependency edge — and the determinism
> contract stays in one crate, which is what makes "the determinism code" a nameable contract path
> for §5 and for `cargo xtask ci`. Recorded honestly: the verifier and plan-core compile the whole
> sim crate for a handful of types, which costs build time and keeps the sim's stepping API within
> reach; the research-guard and the "no dry runs" review rule (rule 2 below) are the mitigation, not
> the type system. Revisit only if the skeleton finds the verifier's build time or its reach into
> the stepping API to be a real problem — the split is additive then (a `math` crate the sim
> re-exports) and costs nothing now. **The greedy mesher is the one piece that did move:** it is its
> own walled crate, `crates/mesher`, because the client must use it without reaching the sim and
> because it must link without gdext. Do not split the workspace further on your own initiative.

## Moved from AGENTS.md (pass 2)

The text below was in AGENTS.md until its second slimming pass and is moved here verbatim, except that its links are rewritten to resolve from this file and italic notes, which are not AGENTS.md's, say what each part was and which text governs; AGENTS.md keeps a short form of it. "§N", "rule N", "item N", "above" and "below" in it are AGENTS.md's.

### From AGENTS.md: 3. Crate map

*AGENTS.md's former short crate table and internal-boundaries note. The table and the decision at the top of this file govern.*

| Crate | May depend on (what each does: the full table in [`docs/agents/crate-map.md`](crate-map.md)) |
|---|---|
| `crates/proto` — `pharmakos-proto`, the single schema source, `MIT OR Apache-2.0` | `prost` |
| `crates/sim` — `pharmakos-sim`; `fork` lives **here and nowhere else**, behind `feature = "research"` | `pharmakos-proto`, and the determinism crates (`xxh3`, `imbl`, `postcard`/`rkyv`, pathfinding primitives) |
| `crates/plan-core` — `pharmakos-plan-core` | `pharmakos-proto`, `pharmakos-verifier`, `pharmakos-sim` *only* as `default-features = false` |
| `crates/verifier` — `pharmakos-verifier` | `pharmakos-proto`, `pharmakos-sim` *only* as `default-features = false` |
| `crates/operator` — `pharmakos-operator` | The library: `pharmakos-proto` only. Its tests may add `pharmakos-gateway` as a dev-dependency; an operator test that hosts a match lives in `crates/gamectl/tests`; filing on a miss is the gateway's (`begin_push`), executing a sealed playbook the sim's |
| `crates/gateway` — `pharmakos-gateway` | `pharmakos-proto`, `pharmakos-plan-core`, `pharmakos-verifier`, `pharmakos-sim` *only* as `default-features = false` |
| `crates/gamectl` — `pharmakos-gamectl` (bin `gamectl`) | `pharmakos-proto`, `pharmakos-plan-core`, `pharmakos-verifier`, `pharmakos-gateway`, `pharmakos-operator`, and `pharmakos-sim` *only* as `default-features = false`; it drives a match only through the gateway's `Host` and `Surface` (the external seat's through `serve::External`), never through the sim's `Runner` |
| `crates/mesher` — `pharmakos-mesher`, **walled** | `dot_vox` later; nothing from the sim, and it links without gdext. Never depended on by `sim`, `plan-core`, `verifier`, `operator`, `gateway` or `gamectl` — `cargo xtask wall-guard` fails the build over it (`WALL_GUARDED_PACKAGES`, §4.9) |
| `crates/client-gdext` — `pharmakos-client-gdext`, **thin** (rule 4) | `godot` (gdext), `pharmakos-proto`, `pharmakos-mesher` |
| `crates/bench` — `pharmakos-bench`, **walled**, never shipped | `pharmakos-proto`, `pharmakos-verifier`, `pharmakos-gateway`, and `pharmakos-sim` *only* as `default-features = false`; no `CLIENT_WALL` line; no deterministic crate may depend on it (`WALL_GUARDED_PACKAGES`, §4.9) |
| `xtask` | `cargo xtask ci` and friends. Dev-only, never shipped, std-only, no dependencies: nothing |

> **Internal boundaries — decided (decisions-log items 56 and 70; in full in [`docs/agents/crate-map.md`](crate-map.md)).**
> There is **no `math` crate**: the integer newtypes, the RNG streams, the canonical encoding, the
> state hash, HPA\* and the map generator stay as modules inside `pharmakos-sim`; revisit only if
> the skeleton finds the verifier's build time or its reach into the stepping API to be a real
> problem. The greedy mesher is the one piece that moved, into its own walled crate, because the
> client must use it without reaching the sim and it must link without gdext. Do not split the
> workspace further on your own initiative.

### From AGENTS.md: Dependency rules that CI enforces

3. **The operator is not privileged.** `operator` sees the world only through `gp.api.v1` calls —
   same snapshot, same verifier, same submit path as the human — made through a closure the gateway
   binds to that seat's own token, plus the public rules text every client pins, and the doctrine
   its seat is handed, checked by the schema's own check (decisions-log item 292). Its library names
   no sim or gateway type and depends on `pharmakos-proto` alone; its tests may use
   `pharmakos-gateway` as a dev-dependency, and an operator test that hosts a match lives in
   `crates/gamectl/tests` (decisions-log item 113). An in-process seat (a built-in seat, or the
   advisor whose safe playbook and suggestions for a human seat the host files) goes through the
   same door, audit and fog filter as a socket, with its own rate limit
   (`limit::IN_PROCESS_LIMITS`). An advisor's token is narrower than a seat's twice over: it never
   holds `plan.submit`, and `serve.rs`'s `ADVISOR_METHODS` allow-list refuses every write and every
   read of the seat's drafts, its own Steward's draft (`get_steward_draft`, which the advisor
   files and never reads back; decisions-log item 312) among them. Its `get_briefing` still carries the seat's notebook; the operator
   never reads it, and a test pins that (decisions-log item 111).
