<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# No dry runs in full, and how the gateway is held to it (AGENTS.md §3 rule 2)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). AGENTS.md §3 keeps rule 2's headline and a short form: `plan-core` and `verifier` may estimate and may never step or fork the sim, and the verifier never ranks. Rule 2's opening, and AGENTS.md's former summary of the paragraph below, are at the end of this file. The paragraph below, moved verbatim but for its clause on `compose_build_target`, added since, says how the gateway, which hosts the match, is held to the same rule, and it names each guard test. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "§N" and "rule N" below are AGENTS.md's. Read this before your first edit under `crates/sim/`, `crates/plan-core/`, `crates/verifier/`, `crates/gateway/` or `crates/gamectl/`, or to a confinement test. Read it as well before you review a pull request whose diff touches those paths.

2. **No dry runs.** *(The rule's opening is at the end of this file; its paragraph on the gateway follows, verbatim but for its clause on `compose_build_target`.)*
   The gateway, which hosts the match, is held to the same rule: its planning methods
   that work on a playbook's text (`verify_plan`, `render_plan`, `patch_plan`,
   `instantiate_template`, `resolve_refs`) answer from the frozen snapshot and the rules table —
   `resolve_refs` ranks "nearest" through the sim's own
   resolver (`targeting::cover`, `targeting::on_vent_counted`, the `Ranker`) in the match's one lent
   planning scratch (`routes::PlanningScratch`, kept by the `Host`, whose `lend` asks the sim's
   `Scratch::serves` on every loan), over `World::ground_known`, what the asking seat knows, whose meter counts nothing (the world holds no decision tally: `dunit`
   part 2, decisions-log item 196; `get_map_summary`'s and `estimate_route`'s reads still lend a tally
   nothing reads, which item 196 (7) carries), over the hosted world (the frozen world in a Lull; whenever the phase is not
   a Lull — a Push, a recap, the lobby, an ended match — the dispatcher's planning door answers
   `PHASE_CLOSED`, as for every `plan`-scoped method, and has since T9; from `econ` #92 the handler
   holds its own gate in a Push as well, before it parses anything, as defence in depth,
   decisions-log items 133 and 135), a preview of what a step will bind and not a dry run;
   `set_value_text` and `new_rule` answer from the caller's text and the rules table alone (text in,
   text out through `patch_plan`'s own door; `set_value_text` also reads the frozen snapshot's own
   seat row, as `render_plan` does), and `compose_wall_box` reads the ground as the seat was last told
   it (`World::column_told`) and the beacon's sphere over the hosted world, in a Lull and for the
   caller's own beacon only, through the sim's own `site::check_wall`,
   a preview and not a dry run; each of the
   three holds its own phase gate before it parses anything, beside the dispatcher's planning door
   (decisions-log item 187); `compose_build_target` reads the same told ground, through the sim's own
   `site::point_anchor`, on the same terms: in a Lull, for the caller's own beacon only, behind its
   own phase gate, stepping nothing (decisions-log item 243; held by
   `compose_build_target_reads_the_frozen_world_and_steps_nothing` in
   `crates/gateway/tests/confinement.rs`); and
   `get_map_summary`'s features read the hosted world through the same resolver, each open or lost as
   the seat was last told (`World::known_to`; decisions-log item 361 (6)), their `travel_ms` and
   `reachable` told to a seat in a Lull only and
   withheld, both absent, in every other phase and for a caller that is no seat, with no walk priced (the owner's "Omit them in a
   Push", decisions-log item 170); `estimate_route` answers `PHASE_CLOSED` in every phase but a
   Lull, before it parses anything (the owner's "Refuse in a Push", decisions-log item 169), and in a
   Lull prices each leg at the walk the router would serve over the asking seat's own graph, the one
   of the ground that seat was told of, at the fog price over ground it never saw
   (`RouteAdapter::over`: that seat's borrowed `Graph` and the match's lent planning scratch, no
   `World`), which is the graph that seat's units walk by; every way, time and connection the
   gateway answers comes from it, the world keeps no other (`tests/targeting.rs`'s
   `no_planning_read_knows_a_wall_its_seat_never_saw` is the guard),
   `estimate_route`'s `covering` legs read through the same resolver, and the gateway's knowledge and
   view reads read the frozen snapshot or the live world through the fog filter, and none of them
   steps anything; `submit_plan`
   *compiles* the playbook (the sim's `Plan::compile`, called once, from `compile_decoded` in
   `surface/planning.rs`, which `compile_canonical` and `resolve_refs` share (a `#[cfg(test)]` helper,
   `compile_playbook`, decodes a text and calls `compile_canonical` for the gateway's own tests), and
   which says a `PlanError` in the gateway's own words: the type is named in
   `surface/plan_words.rs` and on that one compile site, and `tests/confinement.rs` holds it there),
   a pure function of the playbook and the rules table that steps nothing — compiling a playbook is
   not driving a match (decisions-log items 103 (9) and 104 (6)). The match itself is stepped and
   sealed in one module, the gateway's `host.rs`, which checks its rules table at its start: in
   `serve::run_in` before anything is written, and again in `Host::open` (`Host::check_rules`, the
   verifier's `read_rules`), so a table the verifier refuses hosts no match. No handler steps or
   seals, *except* the admin-scoped control handlers in
   `crates/gateway/src/surface/control.rs`, which drive only the live match through `Surface`'s
   driving methods and may name none of `Runner`, `Host`, `World`, `host_mut`, `seal_plans`,
   `seal_playbook`, `snapshot` or `.clone()`; `crates/gateway/tests/confinement.rs` is the guard
   (decisions-log item 107; its `only_the_test_switch_reads_what_a_seat_was_not_told` holds the view
   of a seat's untold sensors to its one caller, item 366), and its
   `a_handler_may_compile_a_playbook_and_may_never_seal_or_step_one` holds the compile to one call
   in the handler modules. The in-process seats are host-side the same way:
   `Surface::register_in_process` and `Surface::file_advice` are reached only from `serve.rs`,
   through `serve::InProcessSeats`, and the same test's `no_handler_can_file_advice` is the guard
   (decisions-log item 111). So is the external seat's host: it holds no admin token, so it moves
   its match itself, through the three crossings of `crates/gateway/src/headless.rs`
   (`leave_lull`, which asks whether the outside seat is ready, `play_push` and `leave_recap`).
   That module is no handler; of the stepping list it may name the surface's three driving
   methods and nothing else, and none of the names the control handlers are barred
   (`the_match_is_stepped_in_one_module` holds it to those terms, the control handlers' own). The
   same file's `the_headless_driver_is_the_external_hosts_alone` keeps the three crossings to
   one call each in `serve.rs`, and bars the driver a host's other powers by name: a token, a
   clock, a save seam (decisions-log item 231). So is the scenario harness's door, `Surface::seal_by_harness`, which seals a
   text the verifier refused: it is reached only from `gamectl`'s scenario runner, audited as
   `seal by harness` and held to the cap every way of sealing has, and the same file's
   `no_handler_can_seal_by_the_harness` is the guard (decisions-log item 195). So is the restore: `Host::resume` is the one restore, and `.restore(`
   stays in `host.rs` (the same test's `the_match_is_stepped_in_one_module`); the save seams —
   `Save::parse`, `Surface::resume`, `Surface::take_persistence` and `Surface::lull_save` — are
   reached only from `serve.rs`; beside them stand the last Push's capture, `Surface::last_push`
   (reached only from `saved_match`), and its restore, `Surface::restore_last_push` (reached only
   from `Surface::resume`), both in `crates/gateway/src/surface/last_push.rs`, and the `ended`
   boundary (`Boundary::Ended`), written by `Surface::persist_end`. Their guard is the same test's
   `no_handler_reads_the_save_or_the_replay`, with its helper `surface_calls_no_save_seam`: it keeps
   them out of every handler module and every dispatch arm, and exempts their definers (`cache.rs`,
   `save.rs`, `surface.rs`) and `host.rs` as well as `serve.rs` (decisions-log items 113 and 202).
   An ended match is not resumed: `Save::check` and `Surface::resume` refuse an `ended` save, which
   `gamectl host` says on standard error with exit code 2. A boundary is durable before anyone is
   told it happened: the host answers the call that crossed it only once what it left is written, in
   one order: the replay inputs (the sealed playbooks, the chain), then the audit lines, then the
   save, which is the boundary's commit record and is written only when everything before it
   landed, so a failure leaves the previous save, from which a resume rebuilds what was lost; a
   write that fails answers that call and every later one with a typed `INTERNAL` saying what could
   not be written and what the disk holds, read back from the cache, and the host stops (`gamectl
   host` exits with code 4) (decisions-log item 202).

## Moved from AGENTS.md (pass 2)

The text below was in AGENTS.md until its second slimming pass and is moved here verbatim, except that its links are rewritten to resolve from this file and italic notes, which are not AGENTS.md's, say what each part was and which text governs; AGENTS.md keeps a short form of it. "§N", "rule N", "item N", "above" and "below" in it are AGENTS.md's.

### From AGENTS.md: Dependency rules that CI enforces

2. **No dry runs.** `plan-core` and `verifier` may estimate — travel over known terrain,
   interface-time arithmetic, `$`/`kW` projection, placement legality, selector previews, mast
   coverage. The verifier's travel is `walking.rs`'s lower bound (the admissible octile bound at the
   rules table's step costs, between places the view names); the pathfinder stays in the sim and the
   gateway, and plan-core reaches it only through the `TravelEstimator` seam its caller binds
   (decisions-log item 133). They may never step or fork the sim, run mandates, programs, combat or
   construction, model enemy behaviour, or evaluate rule conditions over a projected future. The
   verifier checks targeting's names and descriptions and **never ranks** them: "nearest" is the
   sim's and the gateway's, and `crates/verifier/tests/confinement.rs`'s `the_verifier_never_ranks`
   is the tripwire (decisions-log item 131). Prefer depending on the sim's snapshot and knowledge
   types only; if you find yourself wanting its stepping API, the design is wrong — stop and ask.

   *AGENTS.md's former summary of the paragraph at the top of this file, which governs.*

   The gateway, which hosts the match, is held to the same rule; how, method by method and seam by
   seam with each guard test, is in [`docs/agents/no-dry-runs.md`](no-dry-runs.md). In
   short: its planning methods that work on a playbook's text answer from the frozen snapshot and
   the rules table (a Lull's previews over the hosted world, through the sim's own resolver and the
   match's one lent planning scratch), and `set_value_text` and `new_rule` from the caller's text
   and the rules table, and step nothing; its knowledge and view reads go through the fog filter
   and step nothing; and the planning door answers `PHASE_CLOSED` outside a Lull. `resolve_refs`
   (in a Push), `set_value_text`, `new_rule` and `compose_wall_box` (the caller's own beacon only)
   also hold their own phase gate before they parse anything, `estimate_route` answers
   `PHASE_CLOSED` outside a Lull before it parses anything, and `get_map_summary`'s `travel_ms` and
   `reachable` are told to a seat in a Lull only, with no walk priced otherwise; `submit_plan` only
   *compiles*, through the sim's `Plan::compile`, called once, from `compile_decoded` in
   `surface/planning.rs`, with `PlanError` named only in `surface/plan_words.rs` and on that site
   (`confinement.rs` holds both). The match is stepped and sealed in one module, `host.rs`, which
   refuses at its start a rules table the verifier refuses; `Host::resume` is the one restore, and
   `.restore(` stays in `host.rs`. No handler steps or seals, except the admin-scoped control
   handlers in `surface/control.rs`, which drive only the live match through `Surface`'s driving
   methods, and which may name none of `Runner`, `Host`, `World`, `host_mut`, `seal_plans`,
   `seal_playbook`, `snapshot` or `.clone()`; the headless driver (`headless.rs`) may name, of the
   stepping list, the surface's three driving methods and nothing else, none of those barred names,
   and no token, clock or save seam; the in-process seats, the external seat's three crossings (one
   call each, in `serve.rs`), the harness's seal (audited as `seal by harness`, under the cap every
   way of sealing has), the save seams, the last Push's capture and restore and the `ended`
   boundary are reached only from where [`no-dry-runs.md`](no-dry-runs.md) says, and
   `crates/gateway/tests/confinement.rs` holds each. An ended match is never resumed (`gamectl
   host` exits with code 2). A boundary is durable before anyone is told it happened, written in one
   order: replay inputs, then audit lines, then the save, the commit record, written only once
   everything before it landed; a failed write answers that call and every later one with a typed
   `INTERNAL`, and the host stops (`gamectl host` exits with code 4).
