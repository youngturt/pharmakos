<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Commits in full (AGENTS.md §8)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It holds §8's detail on sign-offs, licence headers and pointers, and the hooks, moved here verbatim from AGENTS.md to keep short the file that every session loads. AGENTS.md keeps every numbered rule and item with its headline, and every *must* and *never* that binds work anywhere in short form. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "§N", "rule N", "item N", "above" and "below" in the moved text are AGENTS.md's; its links are rewritten to resolve from this file, and nothing else in it is changed. Read this before your first edit under `scripts/githooks/` or `LICENSES/`, or to `REUSE.toml` or a `LICENSE` file, and before you fix an unsigned commit or add a top-level directory. Read it as well before you review a pull request whose diff touches those paths or takes one of those actions.

## From AGENTS.md: 8. Commits

- **DCO sign-off on every commit.** `git commit -s` adds
  `Signed-off-by: Name <email>`; keep it as the last line. The `dco` job in
  `.github/workflows/ci.yml` walks every commit in the pull request and fails without it. No
  sign-off, no merge. Dependabot's own commits carry its sign-off line,
  `dependabot[bot] <support@github.com>`, which is accepted for them in place of a person's
  (decisions-log items 119 (4), 120 and 122 (4)); a commit anyone else adds to its branch still
  needs its own. An unsigned commit that has not been pushed is fixed in place: `git commit --amend
  -s` for the last commit, or `git rebase --signoff <base>` for several. Once it has been pushed,
  the branch is not rewritten (§6): the commits are made again, signed, on a new branch, which
  opens a new pull request in place of the old one. The one force-push item 145 (3) records was
  the main session's, of a merge commit no review had read, and it is not a lane's remedy.
- **SPDX headers on every file**, REUSE-style, with `REUSE.toml` as the manifest and a `LICENSE`
  pointer at the root, in each top-level directory outside the game code's tier other than
  `LICENSES/` (`assets/`, `docs/`, `examples/`, `library/`, `packaging/`, `proto/`, `rules/`), and
  in `tests/`, whose pointer names its permissive golden areas; the game tier's other directories
  have none (decisions-log items 119 (6) and 121):

  <!-- REUSE-IgnoreStart: an example header, not this file's own -->
  ```rust
  // SPDX-FileCopyrightText: 2026 Pharmakos contributors
  // SPDX-License-Identifier: GPL-3.0-or-later
  ```
  <!-- REUSE-IgnoreEnd -->

  Which licence a file gets depends on where it lives:

  | Directory | Licence |
  |---|---|
  | game code — sim, client, operator, gateway, gamectl, xtask | `GPL-3.0-or-later` |
  | `proto/`, generated JSON Schema, `docs/`, `llms.txt`, example playbooks, the template library `library/`, `packaging/` (the zips' note and manifest templates; its two licence texts keep their own terms), `CHANGELOG.md` | `MIT OR Apache-2.0` |
  | art and audio assets | `CC-BY-SA-4.0` |

  A file outside `library/` that reproduces a library template's expression carries the library's
  licence beside its own; `docs/LICENSING.md` ("A file that quotes `library/`") is the standing
  statement of the rule, and the `reuse` step checks it (§9 item 9).

  Third-party assets keep their own SPDX line and their entry in the credits screen (CC-BY
  attribution is a shipping requirement, not a nicety). Audio comes from CC0/CC-BY sources only.
- **The versioned hooks.** `scripts/githooks/` holds them, wired once per clone with
  `git config core.hooksPath scripts/githooks` (README, "Setting up a clone"): `pre-commit` runs
  rustfmt on the files a commit stages and clippy on the crates it touches, and `pre-push` runs
  `cargo xtask fmt clippy` over the workspace and refuses a push of anything but HEAD's commit.
  `PHARMAKOS_SKIP_HOOKS=1` and `--no-verify` are for genuine emergencies, never a way past a failing
  check (decisions-log item 132). The pre-commit rustfmt check leaves out the generated prost tree
  (`crates/proto/src/generated/`): `crates/proto/src/lib.rs` reaches it through `include!`, so
  `cargo fmt` never formats it, and `crates/proto/tests/generated.rs` holds it byte for byte to what
  `buf generate` writes; clippy still lints its crate (decisions-log items 137 and 141).
