<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Terms guide — plain words for the game and for the work

Pharmakos is a strategy game about orders you cannot take back. Its radio, its Stakes and their
grades are game fiction: rules about which units obey whom, and how far a report can be believed.
They are not security engineering, and the words for them should not read as security engineering.
Neither should the words we use about our own process. This guide sets the words. It was written
on the owner's instruction of 2026-11-29, which also decided its scope (decisions-log item 244).

**Where it applies.** Everything written from now on: the spec, the design docs that are current,
`AGENTS.md` and `CLAUDE.md`, proto and code comments, player-facing strings, rules text, the
library's notes, commit messages, pull request bodies, review briefs, and questions to the owner.

**Where it does not.**
- Records of the past: the decisions log's items before 244, the closed stage plans (the skeleton
  plan and its notes, S1, S2 and S3), the handoff record, the review agendas, the demo records, the
  spike reports and the v0.5 spec. They keep their words, and item 244 points from there to here.
- Names in code and on the wire: Rust identifiers, proto field and enum names, file names, CI job
  names and git history. A rename there is a contract change with no gain in meaning. Local names
  in tests may follow this guide.
- A quotation keeps its words, or is not quoted. Where an owner's ruling was quoted in a current
  doc, the doc says what was ruled, in this guide's words, and points to the decisions-log item that
  records the ruling as given.

## The game's words

| Instead of | Write | Notes |
|---|---|---|
| jamming, a jammed channel | static, a channel drowned in static | Radio interference is not in v1 (`AGENTS.md` section 11). |
| spoofing, a spoofed message | a false report | |
| interception, intercepting | overhearing, overhearing a broadcast | The Holdfast design already says "overheard"; keep it. |
| over-the-air attacks (interception, spoofing, jamming) | radio interference (overhearing, false reports, static) | |
| radio is treated as untrusted input | what radio carries is an unconfirmed report: it informs and never commands | The rule itself is unchanged. |
| IFF, friend-or-foe, an IFF transponder | the kin mark | A Keybearer carries it, and everything that came from that Keybearer knows it. |
| `sentry.iff` (a planned rote) | `sentry.kin` | Not shipped yet, so its name can still change. |
| the operator's script, a bot's AI, a strategy file | the Steward's **doctrine**: its cards, each a reading and a **play** | A doctrine is data the operator reads in a Lull, never code (`AGENTS.md` section 2; item 290 (1)). "The Steward" is the operator in the game's words. |
| the birthright is unhackable and unjammable, and prevents betrayal | in practice the birthright cannot be forged or drowned out, and it is the last-line failsafe that keeps a Keybearer's own units and deployments from turning on it directly | Item 237 (1) records the ruling. |
| a deployment betraying its master | a deployment turning on its Keybearer | |
| the security phase | the trust phase | The radio batch in S4's second half. |
| exploits (in play: taking over an enemy's machines) | tampering | The Holdfast word; "Exploits and capture" was the owner's pick of a direction (decisions-log item 226 (7)), and keeps its words there. Only a commander tampers, by hand (item 290 (10); `study.md` section 3.5). |
| hacking a Stake | tampering with a Stake | "Tamper" is already the Holdfast word. |
| AirGap (the codename) | Pharmakos | The codename is retired from current prose. The v0.5 spec keeps its file name. |
| the air gap (the in-world name for the rule that change needs a visit) | touch to change | The rule is the game's motto already. |
| an air-gapped key | a hand-carried key | |
| the air gap is the commander's legs | the distance is the commander's legs | |
| an air gap (in the voxel world) | a gap, an air pocket | Only the physical sense remains, and it is said plainly. |
| the theme's references to real security tools, penetration testing, break-ins and security tooling | the premise in the game's own words: orders you cannot take back, trust that is earned by a visit | Name no real product. |
| network access control, default deny, allow-lists (in the fiction) | the speaking rules, silent unless named, named lists | Who may speak to whom on the Holdfast network. |
| quarantined | set apart | |
| a compromised node, a compromised Stake | a Stake in doubt (it may have been touched); a turned Stake (one made to answer another seat) | Item 290 sorted the two: "in doubt" until its own commander scans it; "turned" only for a Stake or machine made to answer the toucher's seat, which is not in S4 (item 290 (11)). |
| Firewall Vault | Strongroom | A planned capability's name. |
| a Jammer, a jammer dome | a Static Mast, a static dome | Planned structures; not in v1. |
| radio warfare | the radio contest | |
| encrypted notes, encrypted Dispatches | sealed notes, sealed Dispatches | Roadmap items. |
| smarter words, smarter card words, advanced logic, an earned word | an alg | The owner's word (item 290 (11) and (12)). A judgement a card may use only where its seat holds it: arming, clear line, clear blast, target choice. Plural "algs". |
| research (in code and on the wire) | `study` | "Research" stays the prose and on-screen word; `research` is the sim's compile-time feature (AGENTS.md section 3, rule 1). |
| an indicator of compromise, a sign, a blot | a mark against (a Stake) | The owner's own word (item 290 (9)). Always "a mark against B1", "marks against B1" or "a mark on B1's book"; never the bare noun. See "The senses of 'mark'" below. |
| a clean audit | a clean book | A Push with no mark against the Stake. |
| suspected, possibly compromised | in doubt | A Stake with an unexplained mark against it, until its own commander scans it (item 290 (12)). Not "set apart", which keeps its built meaning (the quarantined row, above). |
| a mark (a contact passed over cable) | a marked contact; the verb, to mark | Keeps the owner's verb from point 17 (item 226 (7)). |
| Mark (the Commissioned grade's word) | Marking | The act, so the noun stays free. |
| a forged mark | a false report | As spoofing is (above). |
| an unverified report, hearsay | unconfirmed (a contact, a report) | What radio carries and what a Stake in doubt passes on: it informs, never commands, and no gun fires on it alone (item 290 (12)). |
| a factory reset, a factory-default takeover | stripped (a machine stripped to its factory rote) | The owner's factory-default idea in plain words (item 290 (10)). |
| a rootkit, an implant, a backdoor | a sleeper | A hidden card in a machine that waits, then acts for the toucher. Names no real tool. |
| seeding, a supply-chain implant | seeded (a key-core) | A sleeper that every machine raised at the Stake afterwards carries (the sleepers are a working draft, held: item 290 (13)). |
| inspection, forensics, an audit of a Stake | a scan | The commander's press that ends doubt and, at a clean Stake, countersigns its book (the owner's word, item 290 (11)). |
| a takeover, a turned machine | turned | Held: not in S4 (item 290 (11)). |
| a corroborating source, an attestation | a witness; to witness | The owner's word (item 290 (8)): the House's log, the network, the commander's scan and the Ledger's clean book witness proof; radio never does. |

Game words that stay as they are, because they are the game's own: the Sandbox (a game mode and
its kit), Attack (a mandate), threat (a
built-in seat's reading of enemy units near its core, written "threat estimate", not "threat
model"), breach (a hole in a wall), trust (the Holdfast ladder), tamper, Lapsed, Outcast,
listener, sealed, verifier, the Ledger. From item 290, research and tampering add these, which also
stay as they are (`study.md`): the Proving House (a working name), proof, the run, online and
offline, a challenge passed, countersign, the kin tag, stood down and armed, the holdfast badge
(the grade in force on the map, in place of "the holdfast mark") and the lit badge (the grade in
force an enemy sees through fog, in place of "the lit mark"; not "the seal", which already names
the power seal and sealed orders). "Beacon capture" keeps its words (AGENTS.md section 11).

### The senses of "mark"

Five things share the word. Each is written its own way (item 290 (9) and (10)):

| Sense | Written | Example in the recap |
|---|---|---|
| Evidence against a Stake's record (the owner's) | a mark against B1 | "A mark against B1 at 2:10: an enemy commander at work at Sentry 3." |
| The Keybearer's identity | the kin mark | "The drone answered with its kin mark." |
| A contact passed over cable | a marked contact; to mark | "Sentry 2 at B3 marked a Raider; Sentry 4 at B1 fired on the marked contact." |
| The commander's broadcast of a target (radio, S4's M8) | a marked target | — |
| The Commissioned grade's word | Marking | "Marking: needs Commissioned." |

Code and wire names keep their spelling (`mark_posted`, `sentry.mark`, `structures.mark_ms`,
`crates/sim/src/marks.rs`); the new sense's code name is `against`. `holdfast.md` and the spec are
brought to these words by the research milestone's contract lane, `study0` (`s4-plan.md` section
8.7); until then they keep "Mark" for the grade's word, "a mark" for a marked contact, "forged
marks" for false reports, and "the holdfast mark" and "the lit mark" for the two badges.

## The work's words

| Instead of | Write |
|---|---|
| adversarial review, an adversarial reviewer | skeptical review, a skeptical reviewer |
| the adversarial scenarios (Rusher, Turtle, Hunter) | the challenge scenarios |
| an adversarial tick (the support search's worst case) | the worst-case tick |
| hostile input, a hostile id, a hostile file | malformed input, a malformed id, a malformed file |
| untrusted input (a decoder's) | outside input |
| threat model (of the engineering) | trust model |
| an attacker (of the gateway) | a misbehaving client |
| sandbox, an agent sandbox (of the engineering) | an isolated run, agent isolation |
| firewall (the operating system's prompt) | the operating system's network prompt |
| exploit (of the code) | misuse |
| a hack (a workaround in code) | a workaround |

The engineering rules these words describe do not change: decoders of outside input cap every
length and count, every refusal is a typed error, and every security-class change still gets its
reviews. Only the words change.

A word that is plain English in its own sense stays: the intercept of a fitted line, a payload's
bytes, a token's scopes.
