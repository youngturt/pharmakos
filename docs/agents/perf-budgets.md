<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Perf budgets in full (AGENTS.md §9 item 11)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). AGENTS.md §9 keeps item 11's headline and a short form; its first line is repeated just below, and AGENTS.md's former summary of the item is in `xtask-ci.md`. The rest of the item is moved here verbatim: how G3′-real, G2 + P3 and P1 are certified, their CI alarms, `PHARMAKOS_BENCH_CERTIFY` and `cargo xtask perf-alarms`. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "item N" and "§N" below are AGENTS.md's. Read this before your first edit under `crates/bench/`, or to `xtask/src/g3.rs`, `xtask/src/budget.rs` or the alarm jobs in `.github/workflows/`. Read it as well before you review a pull request whose diff touches those paths.

11. **Perf budgets** *(added per gate, not in `cargo xtask ci`)* — G3′-real (spec §16's G3′ row:
    a tick p99 of at most 25 ms and a mean of at most 12.5 ms) is certified by recorded runs on the
    owner's machine under Windows and WSL2 Linux, the slower deciding (S2's plan, section 5; `g3r`
    #147, re-certified on `tune2`'s rules by `demo2`, decisions-log item 151, and with raids on
    `tune3`'s by the certifying runs of decisions-log item 223, and again at M7's close, item 393). Its CI alarm is
    `cargo xtask g3-budget` (`xtask/src/g3.rs`, E18), which is not a step: it plays the segment once
    on a hosted runner and fails only at the gate's numbers doubled (a p99 over 50 ms or a mean over
    25 ms) or on any missing verdict, in the `g3 budget (ubuntu-24.04)` job, which is not required
    but **can go red**, and `scripts/merge-train.sh` stops on it. G2 + P3 (a repath p99 of at most
    5 ms and a one-leg estimate p99 of at most 1 ms) and P1 (QUICK at most 5 ms and FULL at most
    50 ms p99 at the playbook size budget, and the editor's end-to-end wait at most 50 ms p99,
    decisions-log item 162 (1)) are certified only the same way, by recorded runs on the owner's machine
    under both systems (certified on 2026-11-27, decisions-log item 223, and again on 2026-12-28, item 393), and their CI alarms are `cargo xtask
    p3-budget` and `cargo xtask p1-budget` (`xtask/src/budget.rs`, E12), not steps either, in the
    `authoring budgets (ubuntu-24.04)` job, which fails only at those numbers doubled or on any
    missing verdict (a bar or a plan that is not xtask's own is one), is not required, **can go
    red**, and stops `scripts/merge-train.sh` as `g3 budget` does. Every certifying command runs
    with `PHARMAKOS_BENCH_CERTIFY=1`, read strictly (exactly `1`, or unset; any other value refuses
    the run), which no workflow sets (xtask's `no_workflow_asks_a_bench_run_to_certify`); without
    it, or when `PHARMAKOS_BENCH_CERT_CALLS` cuts a count, every line the command prints carries the
    "NOT A CERTIFYING FIGURE" banner (decisions-log item 218). Beside them,
    `cargo xtask perf-alarms [mesher|p1|p1-cap|p1-decision|p1-kinds|p3|g3|g3-watch|allocations]`,
    which is not a step, publishes the mesher p99, P1's figures from `pharmakos-bench` (QUICK's p50
    and p99 over the committed cases and at each committed at-budget case, `budget_128` and the
    five beside it (`AT_BUDGET_CASES` in `crates/bench/src/quick.rs`), the figures at the
    transport cap, ns per size unit per decision tick, and the decision tick's ns per counted unit by kind), P3's,
    G3′-real's figures and its watch (the view feed, each seat's peak sightings and the breach
    search at the gate's load), and the allocations
    per tick (the count `crates/sim/tests/allocations.rs`'s `tick::a_tick_allocates_nothing`
    asserts, which the `test` step fails without libtest reporting it passed, once) as `::notice::`
    annotations per runner, with no threshold and never compared across operating systems, in the `perf alarms (…)`
    jobs: one step per alarm, because GitHub annotates only a step's first ten notices (decisions-log
    item 149 (4)), each continuing on error, so a failed measurement is a `::warning::` and the job,
    which is not required, never goes red (decisions-log items 116 (6)(b) and 131). With no name it
    runs all nine. `pharmakos-bench` is the walled harness that drives the sim from outside
    (§4.5).
