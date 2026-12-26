---
paths:
  - "proto/**"
  - "library/**"
  - "clippy.toml"
  - "deny.toml"
  - "tests/golden/**"
  - "scenarios/**"
---

<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Schemas, the library, goldens and scenarios: read the area docs first

AGENTS.md §2, §4, §5, §7, §9 and §11 are the rule. Their detail lives verbatim in `docs/agents/`,
which is part of the same rules and is not imported into the session. Before your first edit in
this area, and before you review a pull request whose diff touches it, read (AGENTS.md's own map,
after its opening, is the one that binds):

- `proto/**`, `clippy.toml`, `deny.toml` or `tests/golden/**`: `docs/agents/contracts.md` (§5);
- `proto/**`: also `docs/agents/not-in-v1.md` (§11: the reserved seams);
- `clippy.toml`, `tests/golden/**` or `scenarios/**`: `docs/agents/determinism.md` (§4);
- `tests/golden/**`, and before you bless a golden: also `docs/agents/xtask-ci.md` (§9 item 7);
- `library/**` or `deny.toml`: `docs/agents/security.md` (§7);
- `library/**` or `proto/gp/v1/doctrine.proto`: `docs/agents/v1-rule.md` (§2).

AGENTS.md and `docs/agents/` are contract files (AGENTS.md §5): do not edit them; say in your PR
what is wrong or missing.
