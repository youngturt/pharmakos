---
paths:
  - "xtask/**"
  - ".github/**"
  - "scripts/**"
  - ".cargo/**"
  - "rust-toolchain.toml"
  - "CHANGELOG.md"
  - "packaging/**"
  - "REUSE.toml"
  - "godot/export_presets.cfg"
---

<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The suite, CI and releases: read the area doc first

AGENTS.md §9 is the rule. Its detail lives verbatim in `docs/agents/`, which is part of the same
rules and is not imported into the session. Before your first edit in this area, read (AGENTS.md's
own map, after its opening, is the one that binds):

- for any of these files: `docs/agents/xtask-ci.md` (the shards, the Status note, the docs-only
  fast path, the package, versions and tags, the PLACEHOLDER register, nightly);
- `xtask/**`, `.cargo/**` or `rust-toolchain.toml`: also `docs/agents/xtask-tests.md` (§9 item 5:
  the checked call, the runner, the linker table, the refusal at the door);
- `xtask/src/g3.rs`, `xtask/src/budget.rs`, or the alarm and budget jobs in `.github/workflows/`:
  also `docs/agents/perf-budgets.md` (§9 item 11);
- `CHANGELOG.md`, `xtask/src/package.rs`, `godot/export_presets.cfg` or
  `.github/workflows/release.yml`, or before you set a version or push a tag: "Versions and tags"
  in `docs/agents/xtask-ci.md`.

AGENTS.md and `docs/agents/` are contract files (AGENTS.md §5): do not edit them; say in your PR
what is wrong or missing.
