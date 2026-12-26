<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# What not to build in v1, in full (AGENTS.md §11)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It holds §11's long entries and its "Also out" rulings, moved here verbatim from AGENTS.md to keep short the file that every session loads. AGENTS.md keeps every numbered rule and item with its headline, and every *must* and *never* that binds work anywhere in short form. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "§N", "rule N", "item N", "above" and "below" in the moved text are AGENTS.md's; its links are rewritten to resolve from this file, and nothing else in it is changed. Read this before your first edit under `crates/verifier/` or `proto/`, and before you take a task §11 may rule out. Read it as well before you review a pull request whose diff touches those paths or takes one of those actions.

## From AGENTS.md: 11. What not to build in v1

- **No AI or LLM inside the game**, no `gamectl connect`, no socket attach, no agent-isolation layer,
  no heartbeat loop, no watchdog hooks. The lobby's opponents are the built-in operator. A local
  program plays a seat only through the experimental external seat (§2), a headless match the
  program starts itself, which the lobby does not offer (decisions-log items 229, point 44, and
  231). The AI play harness (the agents and the workflow under `.claude/`, decisions-log item
  234) is the owner's Claude Code session's tool, outside the game: nothing the game ships reads
  it, and it is not an agent-isolation layer of the game's (the main session's wording of a
  recommendation the owner accepted on 2026-11-28, decisions-log item 235 (7)).

- **No `set_flag`, `clear_flag`, `branch`, `repeat` or flag predicates in playbooks.** The v1
  vocabulary is exactly what the editor renders: route steps with guards, handlers, selectors,
  `fallback`, options. (The `on_death` block and the `cmdr_deaths` predicate were retired with
  the defeat rule, decisions-log item 235: nobody comes back, so Load refuses either name, and
  their numbers and names stay reserved.) The field numbers of `set_flag`, `clear_flag`, `branch`,
  `repeat` and the flag predicates are reserved; Load *rejects* an
  out-of-vocabulary construct with a code and a JSON Pointer and never silently strips it. A report
  lists at most `MAX_PER_CODE` diagnostics of one code, so past that many the rest are counted in
  the report's typed `left_out` field (`VerifyReport.left_out`, one `LeftOut` a code with its
  `code`, `count`, `max` and `severity`) and said by its closing `I0007`, rather than each given its
  own pointer; a report lists the first `max` of a code in the order the verifier raises them
  (`crates/verifier/tests/report_size.rs`'s `a_report_lists_the_first_max_of_a_code_in_raise_order`);
  the gateway sends the field as the verifier wrote it (`crates/gateway/tests/left_out.rs`), and the
  built-in operator's tap-probe budget is held to the cap at compile time
  (`crates/gamectl/tests/report_cap.rs`'s two checks of `MAX_PER_CODE` against
  `TAP_PROBE_LISTED_FLOOR` and `TAP_PROBE_VERIFIES`).
  A member name of the player's own too long for a pointer (`MAX_POINTER_BYTES`) is pointed at by
  the object that holds it (decisions-log items 183 (4), "Cap all codes", 203 and 214). The same
  vocabulary rule binds rule cards when they arrive (§2, decisions-log item 227): their vocabulary
  is closed and is what the editor renders, and Load rejects an out-of-vocabulary construct and
  never strips it.

- Also out: human-vs-human, teams (`team_id` reserved), more than 3 seats, internet play, dedicated
  servers, voting, the web spectator, the RL interface, flowing water, beacon capture (to be placed
  when S4 closes, point 37), Citations,
  grid islands, batteries, reinforced wall/gate/shield block, timed weapons, operator personalities
  other than a shipped doctrine (a built-in seat of a hosted match plays Easy or a doctrine the
  library ships, and a player's own doctrine at one waits for S5, as the owner ruled:
  decisions-log items 290 (1) and 294; scenarios and the arena seat test doctrines by path, item
  292 (6)), the expert editor view (raw JSON, command palette) —
  selectors *do* ship in v1 — translation (English, one string table), the art pass, accelerated
  player-facing AI-only matches to watch (the headless `match` and `arena` commands play fast and are not a
  spectator mode), and radio interference (overhearing, false reports, static) with
  its counters (moved into S4 "Signals" by the owner's approval of the plan's shape, decisions-log
  item 227, point 37; what of it S4 builds is S4's plan's, and nothing of it is built before that
  plan). The two clauses on beacon capture and radio interference are the main session's wording
  of the owner's point 37 (the owner can veto). The director camera left this list on the main
  session's reading of the owner's words of 2026-12-04, "entertaining camera work" (the owner can
  veto; decisions-log item 277; `docs/design/watch-plan.md`).
