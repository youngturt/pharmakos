<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The `test` step in full (AGENTS.md §9 item 5)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). AGENTS.md §9 keeps item 5's headline and a short form; its first line is repeated just below, and AGENTS.md's former summary of the item is in `xtask-ci.md`. The rest of the item is moved here verbatim: the checked call and the runner, the linker pin and the refusal at the door, the opt-levels, the allocation tests, `#[ignore]`d checks and the hooks test. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "item N" and "§N" below are AGENTS.md's. Read this before your first edit under `xtask/` or `.cargo/`, or to `rust-toolchain.toml` or `crates/sim/tests/allocations.rs`, and before you add a test target or a check run by hand. Read it as well before you review a pull request whose diff touches those paths or takes one of those actions.

5. **Tests** — `cargo test --workspace` without `research`, and `pharmakos-sim`'s own tests with it
   (`cargo test --package pharmakos-sim --features pharmakos-sim/research`), each run through the
   checked call: xtask hands cargo the command and reads the profile cargo resolved for every unit
   back from cargo's own report, which the test, `determinism` and `package` builds all take. Every
   test executable and every doctest is started through xtask's own runner (`xtask/src/runner.rs`),
   which records each start; a step fails when a test target the build reported did not run, or
   ran from a file the build did not report, and a doctest run is one process per doctest. The
   linker is pinned per host triple and the rustc wrappers are off, on xtask's command line and in
   `.cargo/config.toml`, so inside this repository a user-level linker or wrapper setting does not
   apply; `cargo xtask` runs its builds, lints and tests on the three CI host triples and refuses
   another host when it builds, lints or runs tests, naming the row to add to its linker table and
   to `.cargo/config.toml` (a plain `cargo` works on any host). Every command except the hidden
   runner `__run-test`, which cargo starts and which is dispatched first, checks at the door that
   the pinned `rustc` and `$CARGO` report `rust-toolchain.toml`'s release, so `cargo +other xtask`
   is refused. A plan that runs tests is refused when xtask's own path (`<target>/xtask/xtask`)
   holds whitespace or a quote in both its checkout-relative and its absolute spelling, which is the
   case for a target folder outside the checkout whose path holds one. `cargo xtask checked-test
   --package <name> --test <target> [--ignored] [--nocapture]` runs one test target through the same
   call (the nightly fuzz job's), and `cargo xtask determinism-run` and `cargo xtask build-gamectl
   [--release]` are the nightly and watch jobs' checked builds; none is a step. The suite builds the
   sim and the third-party crates it runs at opt-level 2, checks on, except the allocation test,
   which runs as an invocation of its own with the sim at opt-level 0 (decisions-log item 165). The
   sim is the one crate
   whose code the feature changes, and clippy's research pass (item 2) still compiles every
   non-walled crate against a research sim (decisions-log items 113 (9) and 115 (5)). The
   allocation test's tick tests (`crates/sim/tests/allocations.rs`, module `tick`) are built only
   without `research`, since the feature gates `pub mod research;` alone and enables nothing; that
   file's `the_research_feature_gates_the_fork_module_and_nothing_else` runs in both builds and
   fails if that stops being true. A fork's tick and a restored world's tick are
   allocation-tested too: that file's `tick::a_restored_worlds_tick_allocates_nothing` runs a world
   restored from a save through a growth window and a fight at zero allocations, its chain equal to
   the unbroken run's, the two runs stepped side by side on two scoped threads (the counter is
   thread-local, which `the_counter_counts_each_thread_alone` tests), and its `fork` module, in the research build, holds a forked world's tick, its
   parent's while the fork lives and a fork of a restored world's to exactly the chunks each
   re-points, tick by tick, counted by the chunks' addresses (decisions-log items 189, 201 and 209). The
   file's `the_counting_allocator_counts_every_hook_it_says_it_counts` tests its own counter, in both
   builds. An unscoped
   run first empties `<target>/golden/`, so every `actual.*` the `golden` step reads was written by
   this run; a `--package` run empties nothing (decisions-log item 131). A check run by hand, such
   as `crates/gamectl/tests/balance.rs`'s 80-match balance report, is an `#[ignore]`d test: never a
   step, and never compared across operating systems (decisions-log item 130). The tests include
   xtask's `the_clone_runs_the_versioned_hooks`, which fails a clone whose `core.hooksPath` is not
   `scripts/githooks`, except where `CI` or `GITHUB_ACTIONS` is set (decisions-log item 132).
