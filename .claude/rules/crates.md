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

# Crates and the client: read the area docs first

AGENTS.md §2 to §7, §9 and §11 are the rule. Their detail lives verbatim in `docs/agents/`, which
is part of the same rules and is not imported into the session. Before your first edit in this
area, and before you review a pull request whose diff touches it, read the docs for the files you
touch (AGENTS.md's own map, after its opening, is the one that binds):

- any crate, or the root `Cargo.toml`: `docs/agents/crate-map.md` (§3: the full crate table, the
  internal boundaries, rule 3) and `docs/agents/determinism.md` (§4); the root `Cargo.toml`'s
  `[lints]` tables and `[profile.*]` blocks: also `docs/agents/contracts.md` (§5), and its
  profiles `docs/agents/xtask-ci.md` (§9 item 4);
- `crates/sim/**`, `crates/plan-core/**`, `crates/verifier/**`, `crates/gateway/**`,
  `crates/gamectl/**`, or a crate's `tests/confinement.rs`: `docs/agents/no-dry-runs.md`
  (§3 rule 2 in full, with its guard tests);
- `crates/sim/**`, `crates/gateway/**`, `crates/gamectl/**`, `crates/client-gdext/**` or
  `godot/**`: `docs/agents/contracts.md` (§5's formats and event vocabulary);
- `crates/proto/**`, `crates/plan-core/**`, `crates/verifier/**`, `crates/gateway/**` or
  `crates/gamectl/**`: `docs/agents/security.md` (§7);
- `crates/operator/**`: `docs/agents/v1-rule.md` (§2);
- `crates/verifier/**`: `docs/agents/not-in-v1.md` (§11's vocabulary rules);
- `crates/client-gdext/**` or `godot/**`: `docs/agents/client-pieces.md` (§3 rule 4 and its
  list of the named client pieces);
- `crates/bench/**`: `docs/agents/perf-budgets.md` (§9 item 11);
- `crates/sim/tests/allocations.rs`, or before you add a test target or a check run by hand:
  `docs/agents/xtask-tests.md` (§9 item 5: how the `test` step runs it, and `#[ignore]`d checks).

AGENTS.md and `docs/agents/` are contract files (AGENTS.md §5): do not edit them; say in your PR
what is wrong or missing.
