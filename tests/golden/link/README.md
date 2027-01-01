<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: GPL-3.0-or-later
-->

# `link/` — the link's 256 words

**Filled by M8's `link0`** (`crates/sim/src/link/words.rs`; `docs/design/m8-plan-link.md`, section 4).

`words/expected.words.txt` lists every byte of the link and what it means. It is laid out as appendix A of
`docs/design/signals.md` is, row by row, to be held beside it: a wrong byte is easy to read past in code.
`crates/sim/tests/link_words.rs` writes the fresh one from the typed words.

## How to read a line

| Column | Says |
|---|---|
| first | the byte, as two hex digits |
| `meaning` | the word in English. What a player reads is the gateway's |
| `calls for` | the byte that must follow it: a square, a count from 1, or a check number |
| `family` | its row of the say list, or *the line's own*, which no row switches |
| `said by` | which ends may say it: a forward Stake's, home's, the commander's key. Home says a *go* or a *not yet* only to pass it on |
| `age` | whether `03` and a count of beats may stand in front |
| `by Stake` | whether home may pass it on as a Stake's, with `08` and a square in front |
| `taken` | `now`; `from M9`, typed and refused by name until then; `in front`, for `03` and `08`, which are never the word itself; `never`, for a held or void byte |

A square's byte is its column from the west and then its row from the north, as on screen. The list does not show
that. `a_squares_byte_reads_as_it_is_named_on_screen` holds it.

## What a diff here means

The language changed. A byte with another meaning changes what every pairing says, and a save with that byte in flight
reads as another word. Each word is the owner's ruling (decisions-log item 396), so the pull request names the byte, the
old meaning, the new one and who ruled it.

- **`02`, `08` or `15` moves:** an answer to the plan's question 2, 1 or 3 (its section 14.1).
- **`from M9` turns to `now`:** M9 brought what causes the word.
- **Only the English moves:** nothing else in the game does.

**The format is a contract** (AGENTS.md §5): one line a byte in order, a heading and the column names over each row.
