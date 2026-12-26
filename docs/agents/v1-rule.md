<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The v1 rule in full (AGENTS.md §2)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). It holds §2's account of the three built-in levels of behaviour, the playbook, rule cards, rotes and doctrines, moved here verbatim from AGENTS.md to keep short the file that every session loads. AGENTS.md keeps every numbered rule and item with its headline, and every *must* and *never* that binds work anywhere in short form. Where AGENTS.md's short form and this text seem to differ, this text governs, and the pull request says so. "§N", "rule N", "item N", "above" and "below" in the moved text are AGENTS.md's; its links are rewritten to resolve from this file, and nothing else in it is changed. Read this before your first edit under `crates/operator/` or `library/`, or to `proto/gp/v1/doctrine.proto`, and before you design or build rule cards, rotes or doctrines. Read it as well before you review a pull request whose diff touches those paths or takes one of those actions.

## From AGENTS.md: 2. The v1 rule

Three levels of behaviour ship built-in and native: the commander's **operator** (generates a
playbook, files the safe playbook on a miss, executes whatever the seat sealed), the beacons'
**mandates**, and the units' and buildings' **programs**. Programs are built in until S4's rule
cards; from then a program is a **rote**, a short numbered list of rule cards that the player can
open, edit and write (the main session's design; the owner can veto), and each kind of machine
ships a basic rote as its built-in default (the basic tower's first; decisions-log items 227,
point 36, and 229; `docs/design/holdfast.md`). Until
S4's rule cards the player authors exactly one thing, the playbook, a JSONC file (canonical `gp.v1`
proto JSON plus comments) written in the in-game editor or by hand; from then the player authors
the playbook **and the rotes it carries** (decisions-log item 229, on the owner's points 20, 28 and
36): the commander installs a rote at a beacon by hand, as one more row of a visit, and the sealed
playbook carries the rote inside it (the main session's design; the owner can veto).

**Rule cards** are decided as the form in which a unit's or a structure's program is authored
(decisions-log item 227, the owner's points 20, 28 and 36; point 28's picked option says "AGENTS.md
is amended to say programs are authored as data"): typed data with a closed vocabulary, checked by
the verifier before the Push, bounded in size and cost, guaranteed to finish, and never text that
executes. Every ban below stands: no script engine, no script runtime, no interpreter for user
text; on the main session's reading of point 28's boundary (the owner can veto), a rule card is
data the Rust sim interprets, as a playbook is. Real code stays out until the cards are proven, and
then arrives only as another way to write the same tables. A rote is the same kind of data: a
closed vocabulary, verified before the Push, bounded, guaranteed to finish, never text that
executes. Rule cards and rotes are not yet built, and decisions-log item 229 changes no proto seam:
the `program {builtin|script}` seam below stays reserved and unread. The first build is towers
only, in the three towers, the first half of S4 (§10; the owner did not pick "Towers and units
together", point 36).

The same card grammar runs at a third clock (decisions-log item 290 (1)): the built-in operator,
the **Steward**, plays a **doctrine** (`gp.v1.Doctrine`, `proto/gp/v1/doctrine.proto`;
`library/doctrines/`), a list of cards each reading what its seat is told in a Lull and naming a
**play**, an engine word written once in Rust in `crates/operator`. A doctrine is data with a
closed vocabulary, as a rote is; it is read by the operator in a Lull, never by the sim, and never
sealed: its only output is a playbook, which the Ledger checks as it checks a player's, so a
doctrine can do nothing a playbook cannot. It holds no weight and no breadth: those are the mind's
(Easy's today). Easy is the mind Easy playing its own doctrine, which a test holds equal to
`library/doctrines/easy.jsonc`. One check holds every doctrine to the schema's rules
(`pharmakos_proto::doctrine::check`): the operator, the library's reader and the gateway, which
lists the library's doctrines in words, all call it (decisions-log items 292 and 293).
