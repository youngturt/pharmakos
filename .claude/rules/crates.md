---
paths:
  - "crates/**"
  - "godot/**"
  - "Cargo.toml"
---

<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Crates and the client: read the area doc first

AGENTS.md §3 is the rule. Its detail lives verbatim in `docs/agents/`, which is part of the same
rules and is not imported into the session. Before your first edit in this area, read the doc for
the files you touch (AGENTS.md's own map, after its opening, is the one that binds):

- any crate, or the root `Cargo.toml`: `docs/agents/crate-map.md` (the full crate table and the
  internal boundaries);
- `crates/gateway/**`, `crates/gamectl/**`, `crates/sim/**`, or a crate's `tests/confinement.rs`:
  `docs/agents/no-dry-runs.md` (§3 rule 2's paragraph on the gateway, with its guard tests);
- `crates/client-gdext/**` or `godot/**`: `docs/agents/client-pieces.md` (§3 rule 4's list of
  the named client pieces);
- `crates/bench/**`: `docs/agents/perf-budgets.md` (§9 item 11);
- `crates/sim/tests/allocations.rs`, or before you add a test target or a check run by hand:
  `docs/agents/xtask-tests.md` (§9 item 5: how the `test` step runs it, and `#[ignore]`d checks).

AGENTS.md and `docs/agents/` are contract files (AGENTS.md §5): do not edit them; say in your PR
what is wrong or missing.
