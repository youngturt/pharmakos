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
  - "LICENSES/**"
  - "**/LICENSE"
---

<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The suite, CI, commits and releases: read the area docs first

AGENTS.md §4, §5, §8 and §9 are the rule. Their detail lives verbatim in `docs/agents/`, which is
part of the same rules and is not imported into the session. Before your first edit in this area,
and before you review a pull request whose diff touches it, read (AGENTS.md's own map, after its
opening, is the one that binds):

- for `xtask/**`, `.github/**`, `scripts/**`, `.cargo/**`, `rust-toolchain.toml`, `CHANGELOG.md`,
  `packaging/**`, `REUSE.toml` or `godot/export_presets.cfg`: `docs/agents/xtask-ci.md` (items 2,
  4 and 6-10 in full, the shards, the Status note, the docs-only fast path, the package, versions
  and tags, the PLACEHOLDER register, nightly);
- `.cargo/**`, `rust-toolchain.toml`, `.github/workflows/**`, `xtask/**`, `packaging/**`,
  `LICENSES/**`, a `LICENSE` file or `REUSE.toml` (paths AGENTS.md §5 lists): also
  `docs/agents/contracts.md` (§5: the cargo config's aliases, wrapper keys and linker tables,
  `rust-toolchain.toml`, and Packaging, in full);
- `xtask/**`: also `docs/agents/determinism.md` (§4.9's `WALLED_PACKAGES`, `WALL_ALLOW` and
  `CLIENT_WALL`);
- `xtask/**`, `.cargo/**` or `rust-toolchain.toml`: also `docs/agents/xtask-tests.md` (§9 item 5:
  the checked call, the runner, the linker table, the refusal at the door);
- `xtask/src/g3.rs`, `xtask/src/budget.rs`, or the alarm and budget jobs in `.github/workflows/`:
  also `docs/agents/perf-budgets.md` (§9 item 11);
- `scripts/githooks/**`, `REUSE.toml`, `LICENSES/**` or a `LICENSE` file, and before you fix an
  unsigned commit or add a top-level directory: `docs/agents/commits.md` (§8);
- `CHANGELOG.md`, `xtask/src/package.rs`, `godot/export_presets.cfg` or
  `.github/workflows/release.yml`, or before you set a version or push a tag: "Versions and tags"
  in `docs/agents/xtask-ci.md`.

AGENTS.md and `docs/agents/` are contract files (AGENTS.md §5): do not edit them; say in your PR
what is wrong or missing.
