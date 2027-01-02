// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Save and restore (decisions log item 49).
//!
//! [`Snapshot`] is a flat projection of [`World`] whose **fields are all
//! fixed-width**: no `usize` or `isize` field, no pointer, no enum, and every
//! `Option` and every `bool` reduced to a sentinel or a byte, so the encoding
//! has no tag whose layout could differ between targets.
//!
//! The format is **postcard 1.1.x** (`default-features = false`, `use-std`)
//! with serde derives. Measured in G4 at 4 563 B for the toy world at tick
//! 4 800, 0.04 ms to save and 0.24-0.32 ms to restore, byte-identical across
//! ubuntu, windows and macOS. rkyv (7 160 B, a much heavier dependency tree)
//! and a hand-written codec were both rejected.
//!
//! # The chunk store is not in the file, and that is what copy-on-write bought
//!
//! A map is a pure function of `(match seed, rules table, occupied seats)`, so
//! the **pristine** chunks — the generator's own output — are regenerated on
//! restore rather than carried. What the file holds is the list of chunks an
//! edit has touched since generation and their 32 768 bytes each, plus the
//! per-chunk digests exactly as the hash sees them. A match that has destroyed
//! nothing therefore saves nothing of its 9.4 MB map; a match that has cratered
//! forty chunks saves 1.3 MB of them. The digests are carried deliberately:
//! they are what the hash is over, so [`Snapshot::restore_into`] checks the
//! column's length **and** every digest against the store it has just rebuilt
//! and refuses the file with [`SnapshotError::ChunkDigest`] when the two
//! disagree. A file written by another generator, another rules table or an
//! editor is caught at the door rather than by a desync three operating systems
//! later.
//!
//! # The one bend in the "never serialise `usize`" rule, stated at the encoder
//!
//! A `Vec`'s length is supplied by the format, not by us, and postcard writes
//! it as a **canonical LEB128 varint of the host's `usize`** with no width
//! padding. The bytes therefore agree between a 32-bit and a 64-bit host for
//! every length below 2^32, which covers every snapshot this game can produce
//! by many orders of magnitude. That is a *value* identity, not a type-level
//! one. It is written down here rather than waved away because the 32-bit web
//! build on the roadmap lives inside it and a future format change must know
//! the guarantee it is replacing.
//!
//! # The version is in the bytes
//!
//! [`SNAPSHOT_VERSION`] is the first field and is checked on restore. A save
//! from a different version refuses to load rather than producing a world that
//! is subtly the wrong shape. The rules hash, the verifier version and the
//! plan fingerprints are checked by the **save** that carries a snapshot -- the
//! gateway's `save.json`, whose stamp holds them beside these bytes (T17; the
//! wave-6 notes, decision C10) -- so this format did not move for them.

use crate::chunks::ChunkDigests;
use crate::encoding::digest;
use crate::knowledge::AssetId;
use crate::mapgen::{self, MapError};
use crate::math::fixed::{Angle, Fx};
use crate::math::quantity::{Hp, Kw, Money, Tick};
use crate::pathing::router::{RestoredRouter, first_route_digest_mismatch};
use crate::runner::{DEFAULT_ROUND_LIMIT, MatchParts, MatchPhase, MatchState};
use crate::study::Studied;
use crate::tables::{
    Arms, BeaconColumns, BeaconId, BeaconTable, CREDIT_SLOTS, ColumnBox, Common, CreditTable,
    QuarterTurns, SeatColumns, SeatId, SeatTable, ShellTable, SightingColumns, SightingTable,
    StructureColumns, StructureId, StructureTable, Tally, TargetColumns, TargetTable, UnitColumns,
    UnitTable, WreckTable,
};
use crate::voxels::{CHUNK_VOXELS, VoxelStore};
use crate::world::{RestoredTables, World};
use serde::{Deserialize, Serialize};

/// Snapshot format version. Part of the bytes, checked on restore.
///
/// A bump is a contract change (AGENTS.md section 5) and invalidates every
/// committed save. **Version 2 is T5's**: it adds the unit kind column, the
/// beacon, structure and wreck tables, and the modified-chunk half of the
/// voxel store. **Version 3 is T7's**: it adds the router — each unit's walk
/// state, speed accumulator, route length, route cursor, partial flag and
/// route digest, the packed route nodes, and the repath queue's round-robin
/// cursor.
///
/// The pathing *graph* is deliberately not in the file: it is a pure function
/// of the chunk store and the cost rows, so a restore rebuilds it. The routes
/// are not, because a route is a decision a unit already made.
///
/// **Version 4 is T10's**: it adds the match state — the phase, the round, the
/// round limit, the effective per-round length list, the segment's start tick
/// and length, **the coming segment's length** and the outcome — and the three
/// per-seat match columns (the elimination tick, the commander's death count
/// for this Push and any pending respawn; version 17 removes the last two).
/// The coming segment's length is the
/// number item 30 puts in this snapshot and nowhere else, and it is what
/// `plan-core`'s `context::segment_length_ms` reads.
///
/// The event bus is deliberately **not** in the file: it is derived output that
/// nothing in a tick reads, so a resumed match's bus starts empty
/// ([`crate::events`]). The feed a seat reads is the gateway's, which carries
/// the last Push's lines in its own save, beside this snapshot.
///
/// **Version 5 is T11's**: it adds the interpreter's per-seat state — the route
/// cursor, the highest step reached, the stage of the step in progress with its
/// start tick and deadline, the rule body running, the pinned selector target,
/// the visit with its row and commit tick, the reflex's armed and active flags
/// and its last-damage marker, the fallback's leg, the match-long commander
/// death count, and every handler's fire count and cooldown.
///
/// The **playbooks themselves are not in the file**, for the reason the rules
/// table is not: the sim is a pure function of `(map seed, playbooks, rules
/// hash)` and all three are inputs. A host resumes a save by re-sealing the
/// playbooks it saved beside it, each checked against the plan fingerprint the
/// save carries (T17; `crate::interpreter::state::Interpreter::restore`).
/// **Version 6 is T14's**: it adds the economy. Per unit, the home beacon, the
/// `$` it is carrying and the tick its timed work finishes at; per beacon, the
/// Quartermaster priority and the Survey scout count; per structure, the
/// under-construction flag; per seat, the Quartermaster's round-robin cursor;
/// and three new tables - every beacon's list settings (Build targets,
/// protected areas and probe areas), what each seat remembers seeing, and the
/// per-seat kill-credit counters.
///
/// The kill-credit counters are in the file although nothing fills them until
/// combat lands at S2, for the same reason they are in the hash: a field that
/// affects behaviour and is not carried is a restore that silently forgets it
/// (AGENTS.md section 4.8).
///
/// **Version 7 is S1's targeting** (decisions-log item 127 (12) and (13);
/// `docs/design/targeting.md`, contract pull requests 2 and 3). Beacon names
/// became **per seat**, so it adds each beacon's per-seat ordinal, what a
/// seat's `b_NN` names; and it adds the state the targeting design binds: per
/// Build target, the description it was written with and the feature it is
/// bound to; and per seat, the feature the step in progress is covering, the
/// binding each of its rows read when it started, and the beacon a restarted
/// placement resumes at with the row it had reached. A version-6 file is
/// refused rather than read: its `b_NN` numbers counted every seat's beacons,
/// and read as per-seat names they would point a seat's orders at other
/// beacons.
///
/// **Version 8 is S1's Mine mandate** (decisions-log items 127 (9) and 128 (3)
/// (e); S1's plan, task `mine`). It adds five per-beacon columns: the Mine
/// settings `dig_max_depth`, `pillar_spacing`, `seam_choice` and
/// `flee_on_threat`, which every beacon carries at their defaults until a
/// settings row writes them, and **the seam the beacon holds**, the Mine
/// program's choice kept until the seam is spent ([`crate::mining`]). A
/// version-7 file is refused rather than read: it carries no held seam, and a
/// world restored from it would choose afresh where the unbroken run kept its
/// choice -- a desync with nothing red in front of it. The gateway's save
/// refuses a version-7 snapshot by its stamp before it reaches this check.
///
/// **Version 9 is S1's Build settings** (S1's plan, task `build`, and its
/// decision 5). It adds each Build target's place in the build order and its
/// rotation (`BuildTarget.order` and `.rotation_quarter_turns`, which the
/// mandate now builds by), and each structure's rotation, the facing the
/// target that paid for it chose; and it keeps a protected or probe area as
/// the box the playbook wrote ([`crate::tables::ColumnBox`]) where version 8
/// kept a centre and a covering radius. A version-8 file is refused rather than
/// read: it carries no order, and a world restored from it would build its
/// targets in list order where the unbroken run builds them by `order`. The
/// gateway's save refuses a version-8 snapshot by its stamp first.
///
/// **Version 10 is S2's generational ids** (S2's plan, task `ids`, E1). Rows
/// are reused, so it adds each unit, beacon, structure and wreck row's free
/// flag, each structure's ruined-at tick (which decides the ruin the reserve
/// buries), and two per-seat counters: the placement counter a beacon's
/// `b_NN` is taken from, and the beacons lost. Every id now carries its row's
/// generation in the bits above the row, which every id a version-9 file holds
/// leaves at zero; a version-9 file is refused rather than read all the same,
/// because it carries no placement counter, and a world restored from it would
/// hand a dead beacon's name to the next one. The gateway's save refuses a
/// version-9 snapshot by its stamp first.
///
/// **Version 11 is S2's combat** (S2's plan, task `fire`; E12, E13, E15 and
/// E16). It adds every asset's combat memory -- the tick its weapon may next
/// fire on, and the last enemy that damaged it with the tick (units,
/// structures and beacons alike) -- each unit's retreat, each beacon's Common
/// settings (the rules of engagement and the retreat threshold), each seat's
/// tally (the enemy value it destroyed, its kills, its shared kills and its
/// losses), each wreck's tick, and a new table, the shells in flight: each
/// shell's aim point, landing tick, seat, firer and weapon. A version-10 file
/// is refused rather than read: it carries no cooldown, and a world restored
/// from it would fire on a tick the unbroken run held its fire. The gateway's
/// save refuses a version-10 snapshot by its stamp first.
///
/// **Version 12 is S2's Build settings and drone work** (S2's plan, task
/// `site`). It adds each beacon's Build settings -- `repair_threshold_pct`,
/// `rebuild_destroyed` and `terraform` -- and the repair and voxel work the
/// Quartermaster has paid its drones for and they have not yet done
/// ([`crate::site::BeaconSite`]), and each wall target's top (its box of
/// columns rides the target's footprint column). It also adds each shell's launch
/// point and fire tick, so a shell can be drawn in flight
/// ([`crate::tables::ShellTable::position_at`]). A version-11 file is refused
/// rather than read: it carries no settings, and a world restored from it
/// would never repair, rebuild or level where the unbroken run did. The
/// gateway's save refuses a version-11 snapshot by its stamp first.
///
/// **Version 13 is S2's Defend mandate** (S2's plan, task `dfnd`). It adds a
/// new table, every Defend beacon's settings -- the engagement radius, pursue,
/// the picket count and whether it escorts the commander -- with its guard
/// assignment and its picket leg, and the protect list's beacons; and the
/// explored table `surv` writes, each `(seat, cell)` a seat has explored. Both
/// hash nothing while empty (E29). A version-12 file is refused rather than
/// read: it carries no Defend settings, and a world restored from it would
/// field no guard where the unbroken run did. The gateway's save refuses a
/// version-12 snapshot by its stamp first.
///
/// **Version 14 is S2's Attack mandate** (S2's plan, task `atk`). It adds a
/// new table, every Attack beacon's settings and its force's state -- the
/// pinned target, the staging and launch state, the wave count, a breach
/// and its charge's carrier -- with the avoid areas and the planted charges
/// and their fuses ([`crate::attack::AttackColumns`]), which hashes nothing
/// while empty (E29). A version-13 file is refused rather than read: it
/// carries no Attack settings, and a world restored from it would launch no
/// force where the unbroken run did. The gateway's save refuses a
/// version-13 snapshot by its stamp first.
///
/// S2's `atk2` added a value, not a column: an Attack target's aim tag 5,
/// the nearest known enemy beacon ([`crate::attack::Aim::NearestKnownBeacon`]),
/// written with a zero value and a zero voxel. Every column and every older
/// tag is written as before, so the version stays 14: a version-14 file
/// written before `atk2` restores as the same world, and a build before
/// `atk2` refuses a file carrying tag 5 by its `attack_aim` column error
/// rather than misreading it.
///
/// **Version 15 is S3's Ledger licences** (S3's plan, task `lic`, E2). It adds
/// a new table, every seat's licences -- each row's seat, its `gp.v1.Licence`
/// wire value and the round whose settlement awarded it
/// ([`crate::licence::LicenceTable`]), which hashes nothing while empty, and a
/// column, each beacon's grown flag ([`crate::tables::BeaconTable::grown`]):
/// whether a finished Spire has ever grown its sphere, which a wall's owner
/// reads (decision 6). A Resonance Spire's larger sphere itself is derived
/// from the structure table, which version 14 already carries (E3). A
/// version-14 file is
/// refused rather than read: it carries no licence, and a world restored from
/// it would refuse a Spire's queue the unbroken run accepted. The gateway's
/// save refuses a version-14 snapshot by its stamp first.
///
/// **Version 16 is S3's predicates and Survey's re-scan** (S3's plan, task
/// `pred`, decision 7). It adds two columns: the tick each explored cell was
/// last explored on (`explored_at`), which decides when a Survey scout scans
/// it again, and the blueprint each remembered structure was seen as
/// (`sighting_blueprint`), which `enemy_structure_near` reads. A version-15
/// file is refused rather than read, by its version before anything else is
/// decoded ([`Snapshot::from_bytes`]): it carries no explore tick, and a
/// world restored from it would send a scout to a cell the unbroken run held
/// fresh, or none to one it held due. The gateway's save refuses a version-15
/// snapshot by its stamp first.
///
/// **Version 17 is the defeat rule** (S4's plan, step 1; decisions-log item
/// 229, point 68). It removes three columns: each seat's commander death
/// count for the Push (`seat_commander_deaths`), each seat's pending respawn
/// tick (`seat_respawn_due`) and each seat's match-long death count
/// (`plan_deaths_match`). Nobody comes back: a seat whose Keybearer dies is
/// defeated on that tick, so none of the three has anything to hold. A
/// version-16 file is refused rather than read, by its version before
/// anything else is decoded: it was written under the respawn rule, and a
/// world restored from it would defeat a seat the unbroken run brought back.
/// The gateway's save refuses a version-16 snapshot by its stamp first.
///
/// **Version 18 is the rote table** (S4's slice 1; decisions-log item 239).
/// It adds four columns, one row a stored card: the beacon a rote was
/// installed at, the kind of machine it is for, and the card's reading and
/// action (`rote_beacon`, `rote_kind`, `rote_reading`, `rote_act`). A
/// version-17 file is refused rather than read: its bytes end before the
/// four columns, and a file is read by exactly the layout its version names.
/// The gateway's save refuses a version-17 snapshot by its stamp first.
///
/// **Version 19 is the Build targets' waits** (decisions-log item 246). It
/// adds one column, one row a target: why each unbought Build target waits,
/// a [`crate::mandate::TargetBlocked::id`] or zero (`target_blocked`), after
/// `target_wall_done`. A version-18 file is refused rather than read, by the
/// same rule.
///
/// **Version 20 is holdfast's slice 2** (S4's plan, step 3; decisions-log item
/// 259). It adds each beacon's pressed record (`beacon_pressed`), the match's
/// first-round setting (`match_first_round`), each seat's entered mark
/// (`holdfast_entered`), every challenge a Sentry holds (`challenge_sentry`,
/// `challenge_unit`, `challenge_since`) and every skip a Sentry has told
/// (`skip_sentry`, `skip_place`), after `rote_act`. A version-19 file is
/// refused rather than read, by the same rule.
///
/// **Version 21 is holdfast's slice 3** (S4's plan, step 4; decisions-log item
/// 266). It adds each Build target's cable ends (`target_cable_near`,
/// `target_cable_far`, [`crate::tables::BeaconId::NONE`] on a row that is no
/// cable) and every named cable (`cable_seat`, `cable_near`, `cable_far`,
/// `cable_bits`: bit 0 whole when last reported, bit 1 ever whole), after
/// `skip_place`. A pressed record may now hold the commission. A version-20
/// file is refused rather than read, by the same rule.
///
/// **Version 22 is Mark** (S4's slice 3; decisions-log item 267). It adds
/// every mark a seat holds (`mark_seat`, `mark_unit`, `mark_poster`,
/// `mark_posted`, `mark_seen`), after `cable_bits`. A version-21 file is
/// refused rather than read, by the same rule.
///
/// **Version 23 is every gun on cards** (M3's sim lane; decisions-log items
/// 299 and 302). Every gun challenges, so a challenge and a told skip name
/// their machine by its asset id, a structure's or a core's beacon's
/// (`challenge_machine` and `skip_machine`, which replace `challenge_sentry`
/// and `skip_sentry`, each a raw structure id); and a rote's machine
/// (`rote_kind`) may be the core's gun, 0. A version-22 file is refused
/// rather than read, by the same rule.
///
/// **Version 24 is research** (M5's `study0`; decisions-log item 324). It
/// adds each Build target's line (`target_line`) and the study table: the
/// Houses' lines (`study_house`), the Stakes' runs (`study_stake`), the
/// benches (`study_bench`), the seats' lines (`study_line`) and the
/// challenges credited this Push (`study_credit`) and the shells fired on a
/// challenge, in flight (`study_pending`), after `mark_seen`. A
/// version-23 file is refused rather than read, by the same rule.
///
/// **Version 25 is the kin tag** (M5's `study1k`). It adds each beacon's
/// kin-tag setting (`beacon_kin_tag`) and each unit's tag (`unit_kin_tag`),
/// one flag a row, after `study_pending`. A version-24 file is refused
/// rather than read, by the same rule.
///
/// **Version 26 is the strip** (M6's `tamp0`). It adds whether each
/// structure's gun is stripped (`structure_stripped`) and whether each core's
/// own gun is (`beacon_stripped`), one flag a row, after `unit_kin_tag`, and
/// two stages a step in progress may be in, the handshake and the work of a
/// tampering step ([`crate::interpreter::VisitState`] 5 and 6). A version-25
/// file is refused rather than read, by the same rule.
///
/// **Version 27 is doubt** (M6's `tamp1`). It adds whether each Stake is in
/// doubt (`beacon_in_doubt`), one flag a row, after `beacon_stripped`. A
/// version-26 file is refused rather than read, by the same rule.
///
/// **Version 28 is the pictures** (M7's `sense1b`; `docs/design/sensing.md`,
/// section 3; decisions-log item 357). It adds the tick each seat was told
/// each sighting (`sighting_told`), and what a seat's machines know away
/// from its core (`pictures`): each beacon row's group and each unit row's
/// Stake as the last tick left them, the groups' pictures, the units' lists
/// and the contacts each seat's picture has struck off ([`PicturesFile`]). A
/// version-27 file is refused rather than read, by the same rule.
///
/// **Version 29 is the report's word and the last reports** (M7's `sense1b2`;
/// `docs/design/sensing.md`, sections 3.3 and 7). It adds which looks are
/// unconfirmed and the trusted look kept beside each
/// (`sighting_unconfirmed`, and [`BlocksFile::unconfirmed`] for the groups'
/// and the units'), which kind of look each strike answers and up to when
/// ([`BlocksFile::struck_kinds`]), each Stake's last report (`beacon_reported_at`), and when
/// each unit left with its last report (`last_reports`). A version-28 file is
/// refused rather than read, by the same rule.
///
/// **Version 30 is marks as places** (M7's `sense1b2-marks`;
/// `docs/design/sensing.md`, sections 4.1 and 7). A mark names its contact by
/// asset id with its seat and kind, the machine that marked it last and the
/// place it was last seen at (`mark_contact`, which replaces `mark_unit`,
/// `mark_contact_seat`, `mark_contact_kind`, `mark_marker` and `mark_at`). It
/// adds the last report of each Stake that fell out of touch
/// (`fallen_stakes`). A version-29 file is refused rather than read, by the
/// same rule.
///
/// **Version 31 is carried news** (M7's `sense1b3`; `docs/design/sensing.md`,
/// sections 6 and 7). It adds what each group and each unit knows beside its
/// looks and what each seat was told of it ([`PicturesFile::news_groups`],
/// `news_units` and `news_seats`), the tick of each Stake's last scan
/// (`beacon_scanned_at`), and how far each crew has looked along a cut cable
/// (`target_searched`). A look now names its unit's kind where it named a
/// structure's (`sighting_blueprint`, [`BlocksFile::blueprint`]). A version-30
/// file is refused rather than read, by the same rule.
///
/// **Version 32 is the ground** (M7's `sense1c-ground`;
/// `docs/design/sensing.md`, section 5). It adds what each seat was told of the
/// ground where that differs from the generated map, what of it still waits and
/// in what order, the cells each seat has seen, and what each unit and each
/// group cut off from its core learnt and explored ([`GroundFile`]). A
/// version-31 file is refused rather than read, by the same rule.
///
/// **Version 33 is the units' ways** (M7's `sense1c-walk`;
/// `docs/design/sensing.md`, section 5). It adds the borders each unit takes for
/// closed, the units shut in and since when, those that have learnt something
/// since they last asked for a way, and each seat's place in the looks round
/// ([`WaysFile`]); and a unit may wait for its look round
/// ([`crate::pathing::router::WalkState::Looking`]). A version-32 file is
/// refused rather than read, by the same rule.
///
/// **Version 34 is what a raid and its Stake know apart** (M7's `sense1c-raid`;
/// `docs/design/sensing.md`, sections 4.1 and 5). It adds the wall each Attack
/// Stake has its mortars shell, the tick it last found no wall to breach on a
/// closed way, and the orders a force in the field left with where its Stake has
/// since been told others ([`crate::attack::RaidColumns`]). A breach asks for a
/// charge while its force gathers and never after, so a file that holds one
/// otherwise is refused. A version-33 file is refused rather than read, by the
/// same rule.
///
/// **Version 35 is what a seat is told of what it does not see** (M7's
/// `sense1c-reads`; `docs/design/targeting.md`, "What a read knows"). It adds
/// the features each seat's commander holds to be open (`heard_open`,
/// [`crate::known::Heard`]), and each Stake's run and standing at its last
/// report (`beacon_told_run` and `beacon_told_standing`,
/// [`crate::study::Studied`]). A version-34 file is refused rather than read,
/// by the same rule.
///
/// **Version 36 is the Sensor Spire** (M7's `sense1d-pulse`;
/// `docs/design/sensing.md`, section 6). It adds what each Stake and licensed
/// building was told of the enemy units that came into its sight and the seats
/// that lost one unwarned (`warnings` and `unwarned`,
/// [`crate::warning::WarningTable`]), the look each group and each seat was
/// last told of a unit by that it struck off ([`BlocksFile::struck_told`]), and when
/// each Sensor Spire was finished (`spires_finished`,
/// [`crate::sensor_spire::PulseTable`]). A version-35 file is refused rather
/// than read, by the same rule.
///
/// **Version 37 is what a raid leaves with and what its Stake believes of it**
/// (M8's `orders1`; `docs/design/m8-plan.md`, section 2). It adds the rest of the
/// orders a force in the field left with, the share of hit points its raiders
/// retreat at and the avoid areas they route round, and what each Attack Stake
/// that has yet to hear where its force is takes it to be, with the raiders
/// whose fall it has not heard of ([`crate::attack::RaidColumns`]). A seat's
/// avoid-area room counts, for each Stake, the longer of the list it holds and the
/// one its force left with, and a file past it is refused
/// ([`SnapshotError::OverAvoidRoom`]), as is one past a seat's room of losses to
/// hear of ([`SnapshotError::OverLossRoom`]). A version-36 file is refused rather
/// than read, by the same rule.
///
/// **Version 38 is the forces that go on after their Stake fell or took another
/// writ** (M8's `orders2`; `docs/design/sensing.md`, section 3.4). It adds each such
/// force, who is in it, what it left with and the place it walks home to, and which
/// Stakes wait for one ([`crate::attack::ForceColumns`]). The avoid areas those
/// forces left with count towards their seat's room, and a file with a force that
/// has no living raider is refused, as every record that no run writes is. The
/// raiders a Stake has not heard are lost may now be of a Stake on another writ. A
/// version-37 file is refused rather than read, by the same rule.
///
/// **Version 39 is the orders a guard, a scout or a drone left with, and where a hurt
/// unit goes** (M8's `orders3`; `docs/design/sensing.md`, section 3.5). It adds each
/// set of orders units in the field still go by, who goes by it, its probe areas and
/// its protect list, and each unit's refuge, the Stake where it last heard of a
/// repair drone ([`crate::kept::KeptColumns`]). The probe areas count towards their
/// seat's list room, and a file past it is refused
/// ([`SnapshotError::OverListRoom`]). A version-38 file is refused rather than read,
/// by the same rule.
///
/// **Version 40 is what the machines hear of guns firing** (M8's `ears1`;
/// `docs/design/sensing.md`, section 3.6). It adds the squares that fire, each with
/// its noise's number; what each unit, group and seat heard; and the squares each
/// knows its own guns fired from ([`crate::ears::EarsFile`]). A version-39 file is
/// refused rather than read, by the same rule.
///
/// **Version 41 is where a scout has looked** (M8's `ears2`;
/// `docs/design/sensing.md`, section 3.6). Each thing heard adds the squares of it
/// that a scout has looked at since, and the file adds which scout is out to look at
/// what ([`crate::ears::EarsFile::claims`]) and which has gone to look since it last
/// scanned a cell ([`crate::ears::EarsFile::owing`]), what each was refused
/// ([`crate::ears::EarsFile::searches`]) and whose turn it is to ask the way
/// ([`crate::ears::EarsFile::turns`]). Each thing a unit heard also says
/// whether any of it was handed to it as it left a Stake out of touch with its seat.
/// And a raid adds what its Stake, or for a force out by a record of its own the group
/// that sent it, last heard it was going after
/// ([`crate::attack::RaidColumns::aim`], [`crate::attack::ForceColumns::believed`]). A
/// version-40 file is refused rather than read, by the same rule.
///
/// **Version 42 is a guard that goes to look where guns were heard** (M8's `ears4`;
/// `docs/design/sensing.md`, section 3.6). Each Defend Stake adds whether one does
/// ([`Snapshot::defend_looks`]), as does each record of orders kept
/// ([`crate::kept::KeptColumns::guard`]), and the file adds who is out to which square for
/// which noise, for which Stake, and whether it is on its way home
/// ([`crate::ears::EarsFile::legs`]), and the noises each Stake is done with
/// ([`crate::ears::EarsFile::done`]). A version-41 file is refused rather than read, by the
/// same rule.
///
/// **Version 43 is which Stakes are on the air** (M8's `voice1`;
/// `docs/design/sensing.md`, section 3.7). It adds each Stake's key, what each Stake knows
/// of each page, each unit's copy of one, the last two calls of each set, and the tick each Stake and each unit
/// was last in touch with home ([`crate::on_the_air::OnTheAirFile`]). The ticks are in
/// every save, though the hash holds them only once a key was pressed. A version-42 file
/// is refused rather than read, by the same rule.
///
/// **Version 44 is what may be said by radio** (M8's `voice2a`;
/// `docs/design/signals.md`, section 4). It adds what each Stake and its units may say, and
/// what those who left before a change go by ([`crate::say::SayColumns`]); and the voices
/// on the air, who was asked of which, what was heard of them and what each seat is told of
/// its own ([`crate::voices::VoicesFile`]). Each look, piece of news and thing heard says
/// whether it came by radio. A version-43 file is refused rather than read, by the same
/// rule.
pub const SNAPSHOT_VERSION: u32 = 44;

/// One column of the ground as the snapshot carries it: its number, the tick it
/// was seen on, its top, its footing, its top's material and whether a vent or
/// a seam lies open there ([`crate::ground::Learnt`]).
pub type GroundRow = (u32, u32, i16, i16, u8, bool);

/// `row` as the snapshot carries it.
fn ground_row(row: &crate::ground::Learnt) -> GroundRow {
    let what = row.what;
    let (top, footing) = (what.top, what.footing);
    (row.column, row.seen, top, footing, what.material, what.open)
}

/// [`ground_row`]'s inverse.
fn learnt_row(row: &GroundRow) -> crate::ground::Learnt {
    let (column, seen, top, footing, material, open) = *row;
    crate::ground::Learnt {
        column,
        seen,
        what: crate::ground::Column {
            top,
            footing,
            material,
            open,
        },
    }
}

/// What the units, or the groups, learnt of the ground, as the snapshot carries
/// it ([`crate::ground::BlockParts`]).
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct GroundBlocksFile {
    /// Each block's key, or [`crate::picture::NO_KEY`].
    pub key: Vec<u32>,
    /// How many columns each block holds.
    pub len: Vec<u32>,
    /// Every column, block by block.
    pub rows: Vec<GroundRow>,
    /// Each cell seen, `(block, cell)`.
    pub seen: Vec<(u32, u32)>,
    /// Each cell explored and the tick, `(block, cell, tick)`.
    pub explored: Vec<(u32, u32, u32)>,
}

impl GroundBlocksFile {
    fn of(parts: crate::ground::BlockParts) -> GroundBlocksFile {
        GroundBlocksFile {
            key: parts.key,
            len: parts.len,
            rows: parts.rows.iter().map(ground_row).collect(),
            seen: parts.seen,
            explored: parts.explored,
        }
    }

    /// The parts, refused where a block is kept for anyone but who holds its
    /// row: `ids` are the units' or the Stakes'.
    fn parts(
        &self,
        ids: &[u32],
        what: &'static str,
    ) -> Result<crate::ground::BlockParts, SnapshotError> {
        let kept = |(b, key): (usize, &u32)| {
            *key == crate::picture::NO_KEY || ids.get(b).is_some_and(|id| id == key)
        };
        if !self.key.iter().enumerate().all(kept) {
            return Err(SnapshotError::OutOfRange(what));
        }
        Ok(crate::ground::BlockParts {
            key: self.key.clone(),
            len: self.len.clone(),
            rows: self.rows.iter().map(learnt_row).collect(),
            seen: self.seen.clone(),
            explored: self.explored.clone(),
        })
    }
}

/// The map a restore rebuilds ([`Snapshot::restore_into`]).
struct RestoredStore {
    voxels: VoxelStore,
    chunks: ChunkDigests,
    features: crate::features::FeatureTable,
    bore: crate::bore::Bore,
    generated: crate::terrain::GeneratedSurface,
    /// The columns as they were generated.
    made: crate::ground::Made,
}

/// [`crate::ground::GroundTables`] as the snapshot carries it
/// ([`crate::ground::GroundParts`]).
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct GroundFile {
    /// What each seat was told, its turn having come: `(seat, column)`.
    pub told: Vec<(u8, GroundRow)>,
    /// What each seat was told that still waits.
    pub queued: Vec<(u8, GroundRow)>,
    /// Each seat's waiting clusters, `(seat, cluster)`, the oldest first.
    pub order: Vec<(u8, u32)>,
    /// The cells each seat has seen, `(seat, cell)`.
    pub seen: Vec<(u8, u32)>,
    /// What each unit learnt.
    pub units: GroundBlocksFile,
    /// What each group cut off from its core learnt.
    pub groups: GroundBlocksFile,
}

impl GroundFile {
    /// `tables` as the snapshot carries them.
    fn of(tables: &crate::ground::GroundTables) -> GroundFile {
        let parts = tables.parts();
        let rows = |rows: &[(u8, crate::ground::Learnt)]| {
            rows.iter()
                .map(|(seat, row)| (*seat, ground_row(row)))
                .collect()
        };
        GroundFile {
            told: rows(&parts.told),
            queued: rows(&parts.queued),
            order: parts.order,
            seen: parts.seen,
            units: GroundBlocksFile::of(parts.units),
            groups: GroundBlocksFile::of(parts.groups),
        }
    }
}

/// [`crate::pathing::ways::Ways`] as the snapshot carries it
/// ([`crate::pathing::ways::WaysParts`]).
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct WaysFile {
    /// Each border a unit takes for closed, `(unit row, border)`, ascending.
    pub closed: Vec<(u32, u32)>,
    /// Each unit shut in and the tick it came to be, ascending.
    pub shut: Vec<(u32, u32)>,
    /// Each unit that has learnt something since it last asked, ascending.
    pub news: Vec<u32>,
    /// For each seat, the unit row its next look round is looked for from.
    pub next: Vec<u32>,
}

impl WaysFile {
    /// `ways` as the snapshot carries them.
    fn of(ways: &crate::pathing::ways::Ways) -> WaysFile {
        let parts = ways.parts();
        WaysFile {
            closed: parts.closed,
            shut: parts.shut,
            news: parts.news,
            next: parts.next,
        }
    }
}

/// One piece of news as the snapshot carries it: its
/// [`crate::news::NewsKind::id`], its subject, its actor, its detail, its place
/// (three raw Q16.16 coordinates), the tick it was seen on and whether it came by radio.
pub type NewsRow = (u8, u32, u8, u32, [i32; 3], u32, bool);

/// One unconfirmed look as the snapshot carries it: its row; a byte, 1 where a trusted
/// look is kept beside it and 2 more where it came by radio; and that look's place (three raw Q16.16
/// coordinates), the tick it was seen and the tick its holder was told it, all
/// zero where none is kept.
pub type UnconfirmedRow = (u32, u8, [i32; 3], u32, u32);

/// [`BlocksFile::struck_kinds`]' bit for a strike of the trusted looks.
const STRUCK_TRUSTED: u8 = 1;
/// [`BlocksFile::struck_kinds`]' bit for a strike of the unconfirmed looks.
const STRUCK_DOUBTFUL: u8 = 2;

/// One unit's last report as the snapshot carries it: the unit, its seat, its
/// kind, the tick it left, the tick it last reported, where it stood then
/// (three raw Q16.16 coordinates), and whether it is lost, a byte
/// ([`crate::reports::LastReport`]).
pub type LastReportRow = (u32, u8, u8, u32, u32, [i32; 3], u8);

/// The last report of a Stake that fell out of touch as the snapshot carries
/// it: the Stake, its seat, the tick it last reported, and where it stood
/// (three raw Q16.16 coordinates; [`crate::reports::FallenStake`]).
pub type FallenStakeRow = (u32, u8, u32, [i32; 3]);

/// One row of the warnings as the snapshot carries it: the Stake or the
/// structure, the enemy unit, the tick it first came into sight, the tick of
/// the last word of it, the tick it was found out of sight, each of the two zero
/// where the row keeps none, and which it keeps, bit 0 the first and bit 1 the
/// second ([`crate::warning::WarningRow`]).
pub type WarningFileRow = (u32, u32, u32, u32, u32, u8);

/// A [`WarningFileRow`]'s bit for a word of the unit.
const WARNED: u8 = 1;
/// A [`WarningFileRow`]'s bit for a unit found out of sight.
const OUT_OF_SIGHT: u8 = 2;

/// The last look a holder was told of a contact by, as the snapshot carries it:
/// the tick it was told, the tick the contact was seen, and whether one is kept,
/// a byte; all zero where none is ([`crate::picture::Notice`]).
pub type NoticeRow = (u32, u32, u8);

/// The seat of the Stake or the licensed building `id` names, `None` once its
/// table has let it go.
///
/// # Errors
///
/// [`SnapshotError::OutOfRange`] of `what` for an id that names neither.
fn watched_seat(
    id: crate::knowledge::AssetId,
    (beacons, structures): (&BeaconTable, &StructureTable),
    what: &'static str,
) -> Result<Option<u8>, SnapshotError> {
    use crate::knowledge::AssetId;
    let (named, seat) = match id.tag() {
        AssetId::TAG_BEACON => {
            let row = beacons.row_of(crate::tables::BeaconId::new(id.index()));
            let seat = row.ok().and_then(|row| beacons.seats().get(row.index()));
            (given(beacons.ids(), id.index()), seat)
        }
        AssetId::TAG_STRUCTURE => {
            let row = structures.row_of(crate::tables::StructureId::new(id.index()));
            let licensed = row.is_err()
                || row
                    .ok()
                    .and_then(|row| structures.kinds().get(row.index()))
                    .and_then(|kind| crate::tables::StructureKind::from_id(*kind))
                    .and_then(crate::tables::StructureKind::licence)
                    .is_some();
            let seat = row.ok().and_then(|row| structures.seats().get(row.index()));
            (licensed && given(structures.ids(), id.index()), seat)
        }
        _ => (false, None),
    };
    named
        .then(|| seat.copied())
        .ok_or(SnapshotError::OutOfRange(what))
}

/// A row's optional tick `at` under `bit` of `kept`: `None` for a clear bit over
/// a zero, and an error for a tick under a clear bit or later than `now`.
fn kept_tick(kept: u8, bit: u8, at: u32, now: u32) -> Result<Option<u32>, ()> {
    match (kept & bit != 0, at) {
        (true, at) if at <= now => Ok(Some(at)),
        (false, 0) => Ok(None),
        _ => Err(()),
    }
}

/// Whether the table whose rows last held `ids` has given `id`: its row holds
/// that generation or a later one.
pub(crate) fn given(ids: &[u32], id: u32) -> bool {
    let Ok((row, generation)) = crate::ids::unpack(id) else {
        return false;
    };
    let latest = ids.get(row.index()).map(|held| crate::ids::unpack(*held));
    matches!(latest, Some(Ok((_, latest))) if latest >= generation)
}

/// Whether the mark `row` is one a run could have written, against the tables
/// it names things of.
///
/// * Its contact is a unit, a structure or a Stake of another seat than its
///   own, and its id is one its table has given. One that still stands is of
///   the kind and seat the mark says; a structure left a ruin is nobody's, and
///   of its kind still.
/// * Its poster is a Stake its table has given an id, and it was marked by a
///   machine of that Stake's: a gun structure, or the Stake itself, which is a
///   core's gun. A gun that has fallen since leaves its mark, which lapses; one
///   the table still holds runs a rote, is homed to the poster, and is the
///   mark's seat's or a ruin.
fn mark_agrees(
    row: &crate::marks::MarkRow,
    beacons: &crate::tables::BeaconTable,
    units: &UnitTable,
    structures: &crate::tables::StructureTable,
) -> bool {
    use crate::knowledge::AssetId;
    use crate::tables::{StructureId, UnitId};
    let contact = AssetId::new(row.contact);
    let marker = AssetId::new(row.marker);
    // The seat and kind the tables hold for `asset`, or `None` for one that
    // has gone from them.
    let held = |asset: AssetId| match asset.tag() {
        AssetId::TAG_UNIT => {
            let at = units.row_of(UnitId::new(asset.index())).ok()?.index();
            Some((*units.seats().get(at)?, *units.kinds().get(at)?))
        }
        AssetId::TAG_STRUCTURE => {
            let id = StructureId::new(asset.index());
            let at = structures.row_of(id).ok()?.index();
            Some((*structures.seats().get(at)?, *structures.kinds().get(at)?))
        }
        AssetId::TAG_BEACON => {
            let at = beacons.row_of(BeaconId::new(asset.index())).ok()?.index();
            Some((
                *beacons.seats().get(at)?,
                crate::events::ContactKind::Stake.id(),
            ))
        }
        _ => None,
    };
    let asset_given = |asset: AssetId| {
        let ids = match asset.tag() {
            AssetId::TAG_UNIT => units.ids(),
            AssetId::TAG_STRUCTURE => structures.ids(),
            AssetId::TAG_BEACON => beacons.ids(),
            _ => return false,
        };
        given(ids, asset.index())
    };
    // A structure's Stake, which a ruin keeps, and whether it runs a rote.
    let mans_poster = |asset: AssetId| {
        let id = StructureId::new(asset.index());
        // One gone from the table is checked by its id alone.
        let Ok(at) = structures.row_of(id) else {
            return true;
        };
        structures.homes().get(at.index()) == Some(&row.poster)
            && structures
                .kinds()
                .get(at.index())
                .and_then(|kind| crate::tables::StructureKind::from_id(*kind))
                .is_some_and(|kind| crate::rote::Machine::of_kind(kind).is_some())
    };
    let is_ruin = |asset: AssetId, seat: u8| {
        asset.tag() == AssetId::TAG_STRUCTURE && !SeatId::new(seat).is_some()
    };
    let contact_agrees = asset_given(contact)
        && row.contact_seat != row.seat
        && held(contact).is_none_or(|(seat, kind)| {
            kind == row.kind.id() && (seat == row.contact_seat || is_ruin(contact, seat))
        });
    let marker_agrees = match marker.tag() {
        AssetId::TAG_BEACON => marker.index() == row.poster.raw(),
        AssetId::TAG_STRUCTURE => {
            asset_given(marker)
                && mans_poster(marker)
                && held(marker).is_none_or(|(seat, _)| seat == row.seat || is_ruin(marker, seat))
        }
        _ => false,
    };
    contact_agrees && marker_agrees && given(beacons.ids(), row.poster.raw())
}

/// `words`' unconfirmed rows, ascending.
fn unconfirmed_of<'a>(
    words: impl Iterator<Item = &'a crate::picture::Word>,
) -> Vec<UnconfirmedRow> {
    (0_u32..)
        .zip(words)
        .filter_map(|(row, word)| match word {
            crate::picture::Word::Confirmed => None,
            crate::picture::Word::Unconfirmed {
                trusted: None,
                medium,
            } => Some((row, medium.bit(2), [0; 3], 0, 0)),
            crate::picture::Word::Unconfirmed {
                trusted: Some(sure),
                medium,
            } => Some((
                row,
                1 | medium.bit(2),
                sure.at.map(Fx::raw),
                sure.seen,
                sure.told,
            )),
        })
        .collect()
}

/// The word of each look, one for each of `seen`, the ticks they were seen on.
///
/// # Errors
///
/// [`SnapshotError::Ragged`] for rows not strictly ascending or past the looks,
/// or a byte that is no flag, and [`SnapshotError::OutOfRange`] for a trusted
/// look no older than the unconfirmed one it is kept beside, told before it was
/// seen, or told on a tick past `tick`, and for a row that keeps none and is
/// not zero.
fn words_of(
    rows: &[UnconfirmedRow],
    seen: &[u32],
    tick: u32,
    what: &'static str,
) -> Result<Vec<crate::picture::Word>, SnapshotError> {
    let mut words = vec![crate::picture::Word::Confirmed; seen.len()];
    let mut last: Option<u32> = None;
    for (row, kept, at, seen_at, told) in rows {
        if last.is_some_and(|last| last >= *row) {
            return Err(SnapshotError::Ragged(what));
        }
        last = Some(*row);
        let index = usize::try_from(*row).map_err(|_| SnapshotError::Ragged(what))?;
        let (Some(word), Some(newer)) = (words.get_mut(index), seen.get(index)) else {
            return Err(SnapshotError::Ragged(what));
        };
        let medium = match kept {
            0 | 1 => crate::picture::Medium::Told,
            2 | 3 => crate::picture::Medium::Radio,
            _ => return Err(SnapshotError::Ragged(what)),
        };
        let trusted = match kept & 1 {
            0 if (*at, *seen_at, *told) == ([0; 3], 0, 0) => None,
            1 if seen_at < newer && told >= seen_at && *told <= tick => {
                Some(crate::picture::Glimpse {
                    at: at.map(Fx::from_raw),
                    seen: *seen_at,
                    told: *told,
                })
            }
            _ => return Err(SnapshotError::OutOfRange(what)),
        };
        *word = crate::picture::Word::Unconfirmed { trusted, medium };
    }
    Ok(words)
}

/// One kind of [`crate::picture::Blocks`] as the snapshot carries it: each
/// block's key and its counts, then every look and every struck row, block by
/// block, column by column.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct BlocksFile {
    /// Each block's key.
    pub key: Vec<u32>,
    /// How many looks each block holds.
    pub looks: Vec<u32>,
    /// How many struck rows each block holds.
    pub struck: Vec<u32>,
    /// Each look's asset.
    pub asset: Vec<u32>,
    /// Each look's owner.
    pub owner: Vec<u8>,
    /// Each look's kind.
    pub kind: Vec<u8>,
    /// Each look's blueprint.
    pub blueprint: Vec<u8>,
    /// Three raw Q16.16 coordinates a look.
    pub at: Vec<i32>,
    /// The tick each look was seen.
    pub seen: Vec<u32>,
    /// The tick its holder was told each look.
    pub told: Vec<u32>,
    /// Each struck row's asset.
    pub struck_asset: Vec<u32>,
    /// The tick each struck row answers its contact's trusted looks up to;
    /// zero where it answers none.
    pub struck_tick: Vec<u32>,
    /// The tick each struck row answers its contact's unconfirmed looks up to;
    /// zero where it answers none (M7's `sense1b2`).
    pub struck_doubtful: Vec<u32>,
    /// Which kinds of look each struck row answers: bit 0 the trusted ones,
    /// bit 1 the unconfirmed (M7's `sense1b2`; [`crate::picture::Strike`]).
    pub struck_kinds: Vec<u8>,
    /// The look the holder was last told of each struck contact by, where it
    /// keeps one: a group and a seat do of a unit (M7's `sense1d-pulse`;
    /// [`crate::picture::Struck::told`]).
    pub struck_told: Vec<NoticeRow>,
    /// Each unconfirmed look, by its place among the looks above, ascending
    /// (M7's `sense1b2`).
    pub unconfirmed: Vec<UnconfirmedRow>,
}

impl BlocksFile {
    /// `blocks` as the snapshot carries them.
    fn of(blocks: &crate::picture::Blocks) -> BlocksFile {
        let columns = blocks.columns();
        let mut file = BlocksFile {
            key: columns.key,
            looks: columns.looks,
            struck: columns.struck,
            unconfirmed: unconfirmed_of(columns.look_rows.iter().map(|look| &look.word)),
            ..BlocksFile::default()
        };
        for look in &columns.look_rows {
            file.asset.push(look.asset);
            file.owner.push(look.owner);
            file.kind.push(look.kind);
            file.blueprint.push(look.blueprint);
            file.at.extend(look.at.iter().map(|axis| axis.raw()));
            file.seen.push(look.seen);
            file.told.push(look.told);
        }
        for row in &columns.struck_rows {
            file.struck_asset.push(row.asset);
            file.struck_told.push(match row.told {
                Some(notice) => (notice.told, notice.seen, 1),
                None => (0, 0, 0),
            });
            let (trusted, doubtful) = (row.strike.trusted(), row.strike.doubtful());
            // E7: rule: the tick of a kind the row does not answer is written as zero, and its bit says so
            file.struck_tick.push(trusted.unwrap_or(0));
            // E7: rule: as the line above
            file.struck_doubtful.push(doubtful.unwrap_or(0));
            let bit = |answers: Option<u32>, bit: u8| if answers.is_some() { bit } else { 0 };
            file.struck_kinds
                .push(bit(trusted, STRUCK_TRUSTED) | bit(doubtful, STRUCK_DOUBTFUL));
        }
        file
    }

    /// The blocks' columns, checked for their lengths and for ticks not yet
    /// played: a look is seen and told no later than `tick`, and told no
    /// sooner than seen, and a contact is struck off no later than `tick`, by a
    /// strike that answers something; for a notice kept of anything but a unit
    /// a group or a seat struck off; and for the words of the unconfirmed looks ([`words_of`]).
    fn columns(
        &self,
        tick: u32,
        what: &'static str,
    ) -> Result<crate::picture::BlockColumns, SnapshotError> {
        let n = self.asset.len();
        if self.owner.len() != n
            || self.kind.len() != n
            || self.blueprint.len() != n
            || self.seen.len() != n
            || self.told.len() != n
            || self.at.len() != n.saturating_mul(3)
            || self.struck_asset.len() != self.struck_tick.len()
            || self.struck_asset.len() != self.struck_doubtful.len()
            || self.struck_asset.len() != self.struck_kinds.len()
            || self.struck_asset.len() != self.struck_told.len()
        {
            return Err(SnapshotError::Ragged(what));
        }
        let at = points_from_axes(&self.at).ok_or(SnapshotError::Ragged(what))?;
        let words = words_of(&self.unconfirmed, &self.seen, tick, what)?;
        let mut look_rows = Vec::with_capacity(n);
        for (index, (place, word)) in at.into_iter().zip(words).enumerate() {
            let (Some(asset), Some(owner), Some(kind), Some(blueprint), Some(seen), Some(told)) = (
                self.asset.get(index),
                self.owner.get(index),
                self.kind.get(index),
                self.blueprint.get(index),
                self.seen.get(index),
                self.told.get(index),
            ) else {
                return Err(SnapshotError::Ragged(what));
            };
            if *seen > tick || *told > tick || *told < *seen || !names_its_kind(*blueprint, *kind) {
                return Err(SnapshotError::OutOfRange(what));
            }
            look_rows.push(crate::picture::Look {
                asset: *asset,
                owner: *owner,
                kind: *kind,
                blueprint: *blueprint,
                at: place,
                seen: *seen,
                told: *told,
                word,
            });
        }
        let mut struck_rows = Vec::with_capacity(self.struck_asset.len());
        let answers = self.struck_tick.iter().zip(&self.struck_doubtful);
        for (((asset, kinds), told), (trusted, doubtful)) in self
            .struck_asset
            .iter()
            .zip(&self.struck_kinds)
            .zip(&self.struck_told)
            .zip(answers)
        {
            let of_a_unit =
                crate::knowledge::AssetId::new(*asset).tag() == crate::knowledge::AssetId::TAG_UNIT;
            let told = match *told {
                (0, 0, 0) => None,
                (told, seen, 1)
                    if seen <= told && told <= tick && of_a_unit && what != "picture_units" =>
                {
                    Some(crate::picture::Notice { told, seen })
                }
                _ => return Err(SnapshotError::OutOfRange(what)),
            };
            // The tick of a kind the row answers, and zero of one it does not.
            let answered = |bit: u8, at: u32| {
                kept_tick(*kinds, bit, at, tick).map_err(|()| SnapshotError::OutOfRange(what))
            };
            let strike = crate::picture::Strike::of(
                answered(STRUCK_TRUSTED, *trusted)?,
                answered(STRUCK_DOUBTFUL, *doubtful)?,
            )
            .filter(|_| *kinds <= STRUCK_TRUSTED | STRUCK_DOUBTFUL)
            .ok_or(SnapshotError::OutOfRange(what))?;
            struck_rows.push(crate::picture::Struck {
                asset: *asset,
                strike,
                told,
            });
        }
        Ok(crate::picture::BlockColumns {
            key: self.key.clone(),
            looks: self.looks.clone(),
            struck: self.struck.clone(),
            look_rows,
            struck_rows,
        })
    }
}

/// The news blocks of one kind of holder as the snapshot carries them
/// ([`crate::news::NewsBlocks`]).
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct NewsFile {
    /// Each block's key, or [`crate::picture::NO_KEY`].
    pub key: Vec<u32>,
    /// How many rows each block holds.
    pub len: Vec<u32>,
    /// Every row, block by block.
    pub rows: Vec<NewsRow>,
}

impl NewsFile {
    /// `blocks` as the snapshot carries them.
    fn of(blocks: &crate::news::NewsBlocks) -> NewsFile {
        let columns = blocks.columns();
        let row = |news: &crate::news::News| {
            let at = news.at.map(Fx::raw);
            let (kind, seen) = (news.kind.id(), news.seen);
            let by_radio = news.medium == crate::picture::Medium::Radio;
            (
                kind,
                news.subject,
                news.actor,
                news.detail,
                at,
                seen,
                by_radio,
            )
        };
        NewsFile {
            key: columns.key,
            len: columns.len,
            rows: columns.rows.iter().map(row).collect(),
        }
    }

    /// The blocks' columns, refused where a row is one no run writes: a kind
    /// this build does not define, a tick not yet played, a hand of no seat of
    /// the match's `seats`, of the Stake's own seat (`owner_of` a Stake, by its
    /// raw id), at anything but a Stake, or marked in a block that is no group's,
    /// a cut whose ends are not Stakes, a hit on neither a Stake nor a unit, a target gone
    /// that is no Stake, a Keybearer hunted that is no unit, an actor named by news that has none, or
    /// news by radio that is never said by it, or by no radio that only is.
    fn columns(
        &self,
        (tick, seats): (u32, u32),
        owner_of: impl Fn(u32) -> Option<u8>,
        what: &'static str,
    ) -> Result<crate::news::NewsColumns, SnapshotError> {
        use crate::knowledge::AssetId;
        use crate::news::{HAND_MARKED, NO_ACTOR, News, NewsKind};
        // Only a group's own Stake is marked against (`HAND_MARKED`).
        let flags = if what == "news_groups" {
            HAND_MARKED
        } else {
            0
        };
        let stake = |asset: u32| AssetId::new(asset).tag() == AssetId::TAG_BEACON;
        let unit = |asset: u32| AssetId::new(asset).tag() == AssetId::TAG_UNIT;
        let mut rows = Vec::with_capacity(self.rows.len());
        for (kind, subject, actor, detail, at, seen, by_radio) in &self.rows {
            let kind = NewsKind::from_id(*kind).ok_or(SnapshotError::OutOfRange(what))?;
            let written = match kind {
                NewsKind::HandSeen => {
                    stake(*subject)
                        && u32::from(*actor) < seats
                        && owner_of(AssetId::new(*subject).index()) != Some(*actor)
                        && u8::try_from(*detail & !flags).is_ok_and(|id| {
                            id == 0 || crate::tables::StructureKind::from_id(id).is_some()
                        })
                }
                NewsKind::CableCut => *actor == NO_ACTOR && stake(*subject) && stake(*detail),
                NewsKind::Lost => *actor == NO_ACTOR && u8::try_from(*detail).is_ok(),
                NewsKind::UnderAttack => {
                    *actor == NO_ACTOR && *detail == 0 && (stake(*subject) || unit(*subject))
                }
                NewsKind::TargetGone => *actor == NO_ACTOR && *detail == 0 && stake(*subject),
                NewsKind::Hunted => u32::from(*actor) < seats && *detail == 0 && unit(*subject),
            };
            let can_come_so = match kind {
                NewsKind::HandSeen | NewsKind::Lost => !*by_radio,
                NewsKind::CableCut => true,
                NewsKind::UnderAttack | NewsKind::TargetGone | NewsKind::Hunted => *by_radio,
            };
            let medium = if *by_radio {
                crate::picture::Medium::Radio
            } else {
                crate::picture::Medium::Told
            };
            if !written || !can_come_so || *seen > tick {
                return Err(SnapshotError::OutOfRange(what));
            }
            rows.push(News {
                kind,
                subject: *subject,
                actor: *actor,
                detail: *detail,
                at: at.map(Fx::from_raw),
                seen: *seen,
                medium,
            });
        }
        Ok(crate::news::NewsColumns {
            key: self.key.clone(),
            len: self.len.clone(),
            rows,
        })
    }
}

/// Whether `blueprint` is what a look of a thing of kind `kind`
/// ([`crate::knowledge::AssetKind::id`]) names: a structure's its row's kind, a
/// unit's its own (M7's `sense1b3`), and any other nothing.
pub(crate) fn names_its_kind(blueprint: u8, kind: u8) -> bool {
    use crate::knowledge::AssetKind;
    use crate::tables::StructureKind;
    match AssetKind::from_id(kind) {
        Some(AssetKind::Structure) => {
            StructureKind::from_id(blueprint).is_some_and(|kind| kind != StructureKind::Wall)
        }
        Some(AssetKind::Unit) => crate::tables::UnitKind::from_id(blueprint)
            .is_some_and(|kind| kind != crate::tables::UnitKind::Commander),
        _ => blueprint == crate::tables::NO_BLUEPRINT,
    }
}

/// [`crate::picture::Pictures`] as the snapshot carries it.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct PicturesFile {
    /// Each beacon row's holder as the last tick's end left it.
    pub group_of: Vec<u32>,
    /// Each unit row's Stake as the last tick left it.
    pub at_stake: Vec<u32>,
    /// The groups' pictures.
    pub groups: BlocksFile,
    /// The units' lists.
    pub units: BlocksFile,
    /// The contacts each seat's picture struck off.
    pub seat_struck: BlocksFile,
    /// The groups' news (M7's `sense1b3`).
    pub news_groups: NewsFile,
    /// The units' news (M7's `sense1b3`).
    pub news_units: NewsFile,
    /// What each seat was told of it (M7's `sense1b3`).
    pub news_seats: NewsFile,
}

/// A flat, fixed-width projection of the world.
///
/// Column-per-field rather than struct-per-row, matching the `SoA` tables: it
/// keeps every field fixed-width and it is what makes the byte count above
/// small enough to save at a Lull boundary without the player noticing.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    /// [`SNAPSHOT_VERSION`] at the time of writing.
    pub version: u32,
    /// The match seed, which is also the map seed
    /// ([`crate::world::WorldConfig::match_seed`]) — so this one number is what
    /// the pristine chunks are regenerated from.
    pub match_seed: u64,
    /// The tick the snapshot was taken at.
    pub tick: u32,

    /// Seat ids.
    pub seat_id: Vec<u8>,
    /// Per-seat treasury, in `$`.
    pub seat_treasury: Vec<i64>,
    /// Per-seat power supply, in `kW`.
    pub seat_supply: Vec<i32>,
    /// Per-seat power draw, in `kW`.
    pub seat_draw: Vec<i32>,
    /// The tick each seat was eliminated at, or
    /// [`crate::tables::NOT_ELIMINATED`].
    pub seat_eliminated_at: Vec<u32>,
    /// The Quartermaster's round-robin cursor, per seat.
    pub seat_qm_cursor: Vec<u32>,
    /// Each seat's placement counter ([`crate::tables::SeatTable::placed`]).
    pub seat_placed: Vec<u32>,
    /// Each seat's beacons lost ([`crate::tables::SeatTable::beacons_lost`]).
    pub seat_beacons_lost: Vec<u32>,
    /// Each seat's enemy value destroyed, in `$` ([`crate::tables::Tally`]).
    pub seat_destroyed: Vec<i64>,
    /// Each seat's kills.
    pub seat_kills: Vec<u32>,
    /// Each seat's shared kills.
    pub seat_shared_kills: Vec<u32>,
    /// Each seat's losses.
    pub seat_losses: Vec<u32>,
    /// The last enemy to attack each seat's assets
    /// ([`crate::tables::SeatTable::attacks`]).
    pub seat_attacker: Vec<u32>,
    /// When.
    pub seat_attacked_at: Vec<u32>,

    /// Unit ids.
    pub unit_id: Vec<u32>,
    /// The seat each unit belongs to.
    pub unit_seat: Vec<u8>,
    /// Each unit's [`crate::tables::UnitKind::id`].
    pub unit_kind: Vec<u8>,
    /// Three raw Q16.16 coordinates per unit: x, y, z.
    pub unit_pos: Vec<i32>,
    /// Three raw Q16.16 coordinates per unit's destination.
    pub unit_dest: Vec<i32>,
    /// Raw heading units per unit.
    pub unit_heading: Vec<u16>,
    /// Hit points per unit.
    pub unit_hp: Vec<i32>,
    /// Each unit's home beacon, or [`crate::tables::BeaconId::NONE`].
    pub unit_home: Vec<u32>,
    /// Carried but undelivered `$`, per unit.
    pub unit_carrying: Vec<i64>,
    /// The tick each unit's timed work finishes at, or
    /// [`crate::tables::NO_WORK`].
    pub unit_busy_until: Vec<u32>,
    /// Whether each unit row is free, `0` or `1` (S2's plan, E1).
    pub unit_free: Vec<u8>,
    /// The tick each unit's weapon may next fire on ([`crate::tables::Arms`]).
    pub unit_ready_at: Vec<u32>,
    /// The last enemy that damaged each unit, or
    /// [`crate::tables::NO_ATTACKER`].
    pub unit_attacker: Vec<u32>,
    /// When, or [`crate::tables::NEVER_ATTACKED`].
    pub unit_attacked_at: Vec<u32>,
    /// The target each unit's last return-fire shot answered
    /// ([`crate::tables::Arms::engaged`]).
    pub unit_engaged: Vec<u32>,
    /// The beacon each unit is retreating to, or [`BeaconId::NONE`].
    pub unit_retreat: Vec<u32>,

    /// Beacon ids.
    pub beacon_id: Vec<u32>,
    /// The seat each beacon belongs to.
    pub beacon_seat: Vec<u8>,
    /// Three raw Q16.16 coordinates per beacon.
    pub beacon_pos: Vec<i32>,
    /// Each beacon's [`crate::seams::MandateKind::id`].
    pub beacon_mandate: Vec<u8>,
    /// Each beacon's `program_id` seam.
    pub beacon_program: Vec<u32>,
    /// Hit points per beacon.
    pub beacon_hp: Vec<i32>,
    /// Dormancy per beacon, `0` or `1` — a byte rather than a `bool`, so the
    /// encoding has no type whose width the format decides.
    pub beacon_dormant: Vec<u8>,
    /// The Quartermaster priority knob, per beacon.
    pub beacon_priority: Vec<u8>,
    /// The Survey mandate's scout count, per beacon.
    pub beacon_scouts: Vec<u8>,
    /// Each beacon's per-seat ordinal, what a seat's `b_NN` names
    /// ([`crate::tables::BeaconTable::ordinals`]).
    pub beacon_ordinal: Vec<u32>,
    /// The Mine mandate's `dig_max_depth`, per beacon.
    pub beacon_dig_depth: Vec<u32>,
    /// The Mine mandate's `pillar_spacing`, per beacon.
    pub beacon_pillars: Vec<u32>,
    /// The Mine mandate's `seam_choice`, per beacon, as
    /// [`crate::mining::SeamChoice::id`].
    pub beacon_seam_choice: Vec<u8>,
    /// The Mine mandate's `flee_on_threat`, per beacon, `0` or `1`.
    pub beacon_flee: Vec<u8>,
    /// The seam each beacon holds, as an index into the map's feature table,
    /// or [`crate::targeting::NO_FEATURE`].
    pub beacon_seam: Vec<u32>,
    /// Whether each beacon row is free, `0` or `1`.
    pub beacon_free: Vec<u8>,
    /// S3's `lic` (version 15): whether a finished Resonance Spire has ever
    /// grown each beacon's sphere, `0` or `1` ([`crate::tables::BeaconTable::grown`]).
    pub beacon_grown: Vec<u8>,
    /// The tick each beacon's weapon may next fire on: a core's.
    pub beacon_ready_at: Vec<u32>,
    /// The last enemy that damaged each beacon.
    pub beacon_attacker: Vec<u32>,
    /// When.
    pub beacon_attacked_at: Vec<u32>,
    /// The target each beacon's last return-fire shot answered.
    pub beacon_engaged: Vec<u32>,
    /// Each beacon's rules of engagement, `MandateSettings.roe`'s wire value.
    pub beacon_roe: Vec<u8>,
    /// Each beacon's retreat threshold, a whole percent.
    pub beacon_retreat_pct: Vec<u8>,
    /// Each beacon's `repair_threshold_pct`, a whole percent (S2's `site`).
    pub beacon_repair_threshold: Vec<u8>,
    /// Each beacon's `rebuild_destroyed`, 0 or 1.
    pub beacon_rebuild: Vec<u8>,
    /// Each beacon's `terraform`, [`crate::site::Terraform::id`].
    pub beacon_terraform: Vec<u8>,
    /// Each beacon's paid repair work, in `$`.
    pub beacon_repair_fund: Vec<i64>,
    /// Each beacon's paid voxel work, in `$`.
    pub beacon_build_fund: Vec<i64>,

    /// Structure ids.
    pub structure_id: Vec<u32>,
    /// The seat each structure belongs to.
    pub structure_seat: Vec<u8>,
    /// Each structure's [`crate::tables::StructureKind::id`].
    pub structure_kind: Vec<u8>,
    /// Three raw Q16.16 coordinates per structure.
    pub structure_pos: Vec<i32>,
    /// Hit points per structure.
    pub structure_hp: Vec<i32>,
    /// Each structure's home beacon, or [`crate::tables::BeaconId::NONE`].
    pub structure_home: Vec<u32>,
    /// Whether each structure is still going up, `0` or `1`.
    pub structure_building: Vec<u8>,
    /// Each structure's rotation in quarter turns, 0 to 3.
    pub structure_rotation: Vec<u8>,
    /// The tick each ruin was ruined at, or [`crate::tables::NOT_RUINED`].
    pub structure_ruined_at: Vec<u32>,
    /// Whether each structure row is free, `0` or `1`.
    pub structure_free: Vec<u8>,
    /// The tick each structure's weapon may next fire on.
    pub structure_ready_at: Vec<u32>,
    /// The last enemy that damaged each structure.
    pub structure_attacker: Vec<u32>,
    /// When.
    pub structure_attacked_at: Vec<u32>,
    /// The target each structure's last return-fire shot answered.
    pub structure_engaged: Vec<u32>,

    /// Wreck ids.
    pub wreck_id: Vec<u32>,
    /// Three raw Q16.16 coordinates per wreck.
    pub wreck_pos: Vec<i32>,
    /// Salvage value per wreck, in `$`.
    pub wreck_salvage: Vec<i64>,
    /// Whether each wreck row is free, `0` or `1`.
    pub wreck_free: Vec<u8>,
    /// The tick each wreck was left on.
    pub wreck_left_at: Vec<u32>,

    /// Three raw Q16.16 coordinates per shell in flight: its aim point
    /// ([`crate::tables::ShellTable`]; S2's plan, E13).
    pub shell_aim: Vec<i32>,
    /// The tick each shell lands on.
    pub shell_lands_at: Vec<u32>,
    /// The seat each shell's firer belonged to.
    pub shell_seat: Vec<u8>,
    /// Each shell's firer, an [`crate::knowledge::AssetId`] raw value.
    pub shell_firer: Vec<u32>,
    /// Each shell's weapon ([`crate::tables::Armament::id`]).
    pub shell_weapon: Vec<u8>,
    /// Three raw Q16.16 coordinates per shell: where it was fired from (S2's
    /// `site`, version 12).
    pub shell_launch: Vec<i32>,
    /// The tick each shell was fired on.
    pub shell_fired_at: Vec<u32>,

    /// The beacon each list setting belongs to.
    pub target_beacon: Vec<u32>,
    /// [`crate::tables::TargetKind::id`] per list setting.
    pub target_kind: Vec<u8>,
    /// [`crate::tables::StructureKind::id`] per list setting, or zero.
    pub target_blueprint: Vec<u8>,
    /// Three raw Q16.16 coordinates per list setting's anchor.
    pub target_at: Vec<i32>,
    /// Four whole-voxel columns per list setting, its footprint: the area's
    /// `[min x, min y, max x, max y]` ([`crate::tables::ColumnBox`]), and four
    /// zeroes on a Build target.
    pub target_area: Vec<i16>,
    /// The structure realising each Build target.
    pub target_built: Vec<u32>,
    /// The feature each Build target is bound to, or
    /// [`crate::targeting::NO_FEATURE`].
    pub target_feature: Vec<u32>,
    /// How each Build target was written ([`crate::targeting::DESCRIPTION_VOXEL`]
    /// and its two siblings).
    pub target_desc: Vec<u8>,
    /// Each Build target's place in the build order; zero on other rows.
    pub target_order: Vec<u32>,
    /// Each Build target's rotation in quarter turns, 0 to 3; zero on other
    /// rows.
    pub target_rotation: Vec<u8>,
    /// Each wall target's top, [`crate::tables::NO_WALL`] on other rows (S2's
    /// `site`).
    pub target_wall_top: Vec<i16>,
    /// Whether each wall target's box has been filled whole once, 0 or 1.
    pub target_wall_done: Vec<u8>,
    /// Why each unbought Build target waits, a
    /// [`crate::mandate::TargetBlocked::id`], or zero (snapshot version 19;
    /// decisions-log item 246).
    pub target_blocked: Vec<u8>,

    /// Whose memory each sighting is.
    pub sighting_seat: Vec<u8>,
    /// What was seen, as a [`crate::knowledge::AssetId`] raw value.
    pub sighting_asset: Vec<u32>,
    /// Who owns the thing seen.
    pub sighting_owner: Vec<u8>,
    /// [`crate::knowledge::AssetKind::id`] per sighting.
    pub sighting_kind: Vec<u8>,
    /// S3's `pred` (version 16): the [`crate::tables::StructureKind::id`] a
    /// remembered structure was seen as, or
    /// [`crate::tables::NO_BLUEPRINT`] for any other sighting.
    pub sighting_blueprint: Vec<u8>,
    /// Three raw Q16.16 coordinates per sighting.
    pub sighting_at: Vec<i32>,
    /// The tick each sighting was taken at.
    pub sighting_seen_at: Vec<u32>,

    /// The assets that carry kill credit, ascending.
    pub credit_asset: Vec<u32>,
    /// [`crate::tables::CREDIT_SLOTS`] seat ids per asset, concatenated.
    pub credit_seat: Vec<u8>,
    /// [`crate::tables::CREDIT_SLOTS`] damage figures per asset, concatenated.
    pub credit_damage: Vec<i32>,

    /// The chunks an edit has touched since generation, ascending.
    pub modified_chunk: Vec<u32>,
    /// Those chunks' material bytes, [`CHUNK_VOXELS`] per entry of
    /// [`Snapshot::modified_chunk`], concatenated in the same order.
    pub modified_chunk_bytes: Vec<u8>,

    /// One digest per chunk, in chunk-index order. Checked against the store
    /// the restore rebuilds, both in length and value: see
    /// [`SnapshotError::ChunkDigest`].
    pub chunk_digest: Vec<u64>,

    /// Each unit's [`crate::pathing::router::WalkState::id`].
    pub unit_walk_state: Vec<u8>,
    /// Each unit's speed accumulator, in twentieths of a cost unit.
    pub unit_accumulator: Vec<i32>,
    /// How many nodes each unit's route holds.
    pub unit_route_len: Vec<u32>,
    /// How far along its route each unit is.
    pub unit_route_cursor: Vec<u32>,
    /// Each unit's route digest — the form the state hash sees.
    pub unit_route_hash: Vec<u64>,
    /// Whether each route stops short of its goal, `0` or `1`.
    pub unit_route_partial: Vec<u8>,
    /// Every live route's nodes, packed: one unit's `unit_route_len` nodes
    /// after another's, in unit order. Packed rather than strided because the
    /// stride is 1 024 nodes a unit and almost all of it is empty.
    pub route_nodes: Vec<u32>,
    /// The repath queue's round-robin cursor.
    pub repath_cursor: u32,

    /// [`crate::runner::MatchPhase::id`] — where the match is.
    pub match_phase: u8,
    /// Which round is being played, from one.
    pub match_round: u32,
    /// The host-set round limit.
    pub match_round_limit: u32,
    /// The effective per-round length list, in game milliseconds (item 40).
    /// Resolved once at construction from the host's list or the rules table's
    /// ladder, and carried here because it is what decides every later
    /// segment's length.
    pub match_segment_lengths_ms: Vec<i32>,
    /// The tick the running segment opened on.
    pub match_segment_started: u32,
    /// The running segment's length in game milliseconds; zero outside a Push.
    pub match_segment_length_ms: i32,
    /// **The coming segment's length, in game milliseconds** (item 30).
    ///
    /// The number `get_status`, `get_briefing`, the editor's clock, the fits
    /// pill and `render_plan` read — and the one `plan-core`'s
    /// `context::segment_length_ms` was waiting for. Read it from here and
    /// never from `rules.match.segment_lengths_ms`: the ladder is the host's
    /// setting, the snapshot is the fact.
    pub coming_segment_ms: i32,
    /// [`crate::runner::MatchEndReason::id`], or `0` while the match runs.
    pub match_end_reason: u8,
    /// The winning seat, or [`crate::tables::SeatId::NEUTRAL`] for none.
    pub match_winner: u8,
    /// The tick the match ended on; zero while it runs.
    pub match_ended_at: u32,

    /// The route cursor, per seat, or [`crate::interpreter::state::NO_INDEX`]
    /// once the fallback has taken over.
    pub plan_cursor: Vec<u32>,
    /// The highest route index entered, per seat — what `step_reached` reads.
    pub plan_reached: Vec<u32>,
    /// [`crate::interpreter::VisitState::id`], per seat.
    pub plan_stage: Vec<u8>,
    /// The tick the step in progress started, per seat.
    pub plan_started: Vec<u32>,
    /// The tick it times out at, per seat.
    pub plan_deadline: Vec<u32>,
    /// The handler whose body is running, per seat.
    pub plan_rule: Vec<u32>,
    /// How far into that body, per seat.
    pub plan_rule_step: Vec<u32>,
    /// Whether the step in progress has a pinned target, per seat.
    pub plan_pinned: Vec<u8>,
    /// The pinned beacon, per seat.
    pub plan_pinned_beacon: Vec<u32>,
    /// The pinned place, three whole voxels per seat.
    pub plan_pinned_at: Vec<i32>,
    /// The beacon a visit or deploy is at, per seat.
    pub plan_visit_beacon: Vec<u32>,
    /// The row committing, per seat.
    pub plan_visit_row: Vec<u32>,
    /// The tick that row, handshake or deploy commits at, per seat.
    pub plan_visit_due: Vec<u32>,
    /// Whether the reflex may fire, per seat.
    pub plan_reflex_armed: Vec<u8>,
    /// Whether the reflex is walking the commander to safety, per seat.
    pub plan_reflex_active: Vec<u8>,
    /// The tick the commander last took damage, per seat.
    pub plan_last_damage: Vec<u32>,
    /// The commander's hit points at the last decision, per seat.
    pub plan_last_hp: Vec<i32>,
    /// The patrol waypoint the fallback is walking to, per seat.
    pub plan_fallback_leg: Vec<u32>,
    /// How many handlers each seat's sealed plan has.
    pub plan_rule_count: Vec<u32>,
    /// Per-handler fire counts, packed in seat order behind
    /// [`Snapshot::plan_rule_count`] — the shape the route nodes take, and for
    /// the same reason.
    pub plan_fires: Vec<u32>,
    /// Per-handler cooldown ticks, packed the same way.
    pub plan_ready: Vec<u32>,
    /// The feature a `covering` step chose, per seat.
    pub plan_bound_feature: Vec<u32>,
    /// How many bindings each seat's step in progress holds.
    pub plan_binding_count: Vec<u32>,
    /// Each binding's feature, packed in seat order behind
    /// [`Snapshot::plan_binding_count`].
    pub plan_binding_feature: Vec<u32>,
    /// Each binding's column, three whole voxels per binding, packed the same
    /// way.
    pub plan_binding_at: Vec<i32>,
    /// Whether each seat's step is a placement resumed as a visit, `0` or `1`.
    pub plan_resumed: Vec<u8>,
    /// The beacon a restarted placement resumes at, per seat.
    pub plan_restart_beacon: Vec<u32>,
    /// The rule body that placement is in, per seat.
    pub plan_restart_rule: Vec<u32>,
    /// That placement's step index, per seat.
    pub plan_restart_at: Vec<u32>,
    /// The first initial row it had not committed, per seat.
    pub plan_restart_row: Vec<u32>,
    /// S2's `dfnd` (version 13): each Defend beacon, a [`BeaconId`] raw
    /// value, ascending.
    pub defend_beacon: Vec<u32>,
    /// Each Defend beacon's engagement radius percentage, `0` unwritten.
    pub defend_engagement: Vec<u8>,
    /// Each Defend beacon's pursue setting ([`crate::tables::Pursue::id`]).
    pub defend_pursue: Vec<u8>,
    /// Each Defend beacon's picket count.
    pub defend_pickets: Vec<u8>,
    /// Whether each Defend beacon escorts its seat's commander, `0` or `1`.
    pub defend_escort: Vec<u8>,
    /// Whether each Defend beacon sends a guard to look where guns were heard, `0` or `1`
    /// (version 42).
    pub defend_looks: Vec<u8>,
    /// Each Defend beacon's guard assignment, an
    /// [`crate::knowledge::AssetId`] raw value or [`crate::tables::NO_QUARRY`].
    pub defend_quarry: Vec<u32>,
    /// Each Defend beacon's picket leg.
    pub defend_leg: Vec<u8>,
    /// The protect list's defending beacon, per entry.
    pub defend_protect_by: Vec<u32>,
    /// The protect list's protected beacon, per entry.
    pub defend_protect_of: Vec<u32>,
    /// The explored table's seat, per row (S2's `surv`, laid out by `dfnd`).
    pub explored_seat: Vec<u8>,
    /// The explored table's cell, per row.
    pub explored_cell: Vec<u32>,
    /// S3's `pred` (version 16): the tick each explored row was last explored
    /// on (decision 7's re-scan clock).
    pub explored_at: Vec<u32>,
    /// S2's `atk` (version 14): the Attack table, its avoid areas and its
    /// planted charges.
    pub attack: crate::attack::AttackColumns,
    /// What an Attack row holds beside those columns (M7's `sense1c-raid`).
    pub raid: crate::attack::RaidColumns,
    /// The forces out by a record of their own (M8's `orders2`).
    pub forces: crate::attack::ForceColumns,
    /// The orders units in the field left with, and their refuges (M8's `orders3`).
    pub kept: crate::kept::KeptColumns,
    /// What the machines heard of guns firing (M8's `ears1`).
    pub ears: crate::ears::EarsFile,
    /// The keys, the sets and the last touches (M8's `voice1`).
    pub on_the_air: crate::on_the_air::OnTheAirFile,
    /// The voices on the air, and what is kept of them (M8's `voice2a`).
    pub voices: crate::voices::VoicesFile,
    /// What may be said by radio (M8's `voice2a`).
    pub say: crate::say::SayColumns,
    /// S3's `lic` (version 15): each Ledger licence's seat, per row, ascending
    /// by seat then licence ([`crate::licence::LicenceTable`]).
    pub licence_seat: Vec<u8>,
    /// Each licence's `gp.v1.Licence` wire value, never zero.
    pub licence_kind: Vec<u8>,
    /// The round whose settlement awarded each licence, from 1.
    pub licence_round: Vec<u32>,
    /// S4's slice 1 (version 18): the beacon each stored card's rote was
    /// installed at, per row, grouped by beacon then kind in ascending order
    /// with each rote's cards in the order they are read
    /// ([`crate::rote::RoteTable`]).
    pub rote_beacon: Vec<u32>,
    /// The kind of machine each card's rote is for, by its structure kind id.
    pub rote_kind: Vec<u8>,
    /// Each card's reading, by [`crate::rote::Reading::id`].
    pub rote_reading: Vec<u8>,
    /// Each card's action, by [`crate::rote::Act::id`].
    pub rote_act: Vec<u8>,
    /// S4's slice 2 (version 20): each beacon's pressed record, per row
    /// ([`crate::tables::BeaconTable::pressed`]).
    pub beacon_pressed: Vec<u8>,
    /// The first round's match setting, by
    /// [`crate::holdfast::FirstRound::id`].
    pub match_first_round: u8,
    /// Each seat's entered mark, in seat order
    /// ([`crate::holdfast::HoldfastTable::entered`]).
    pub holdfast_entered: Vec<u32>,
    /// Each challenge's machine, by raw asset id, ascending by machine then
    /// contact ([`crate::holdfast::HoldfastTable::challenges`]).
    pub challenge_machine: Vec<u32>,
    /// Each challenge's contact, by raw unit id.
    pub challenge_unit: Vec<u32>,
    /// The tick each challenge was put.
    pub challenge_since: Vec<u32>,
    /// Each told skip's machine, by raw asset id, ascending
    /// ([`crate::holdfast::HoldfastTable::skips`]).
    pub skip_machine: Vec<u32>,
    /// Each told skip's card place, from 1.
    pub skip_place: Vec<u8>,
    /// S4's slice 3 (version 21): each Build target's near cable end, by raw
    /// beacon id, or [`crate::tables::BeaconId::NONE`]'s on a row that is no
    /// cable ([`crate::tables::TargetTable::cable_ends`]).
    pub target_cable_near: Vec<u32>,
    /// Each Build target's far cable end, as `target_cable_near`.
    pub target_cable_far: Vec<u32>,
    /// Each named cable's seat, in the table's order
    /// ([`crate::cable::CableTable`]).
    pub cable_seat: Vec<u8>,
    /// Each named cable's lower end, by raw beacon id.
    pub cable_near: Vec<u32>,
    /// Each named cable's higher end, by raw beacon id.
    pub cable_far: Vec<u32>,
    /// Each named cable's bits: 1 whole when last reported, 2 ever whole.
    pub cable_bits: Vec<u8>,
    /// S4's slice 3, Mark (version 22): each mark's seat, in the table's
    /// order ([`crate::marks::MarkTable`]).
    pub mark_seat: Vec<u8>,
    /// Each mark's contact, by raw asset id: a unit, a structure or a Stake
    /// (version 30; a raw unit id before it, which is the same number).
    pub mark_contact: Vec<u32>,
    /// The seat of each mark's contact (version 30).
    pub mark_contact_seat: Vec<u8>,
    /// What each mark's contact is, its kind's id in its own table
    /// ([`crate::events::ContactKind::id`]; version 30).
    pub mark_contact_kind: Vec<u8>,
    /// Each mark's posting Stake, by raw beacon id.
    pub mark_poster: Vec<u32>,
    /// The machine that marked each last, by raw asset id (version 30).
    pub mark_marker: Vec<u32>,
    /// Each mark's place, three raw Q16.16 coordinates (version 30).
    pub mark_at: Vec<[i32; 3]>,
    /// The beat each mark was first posted on.
    pub mark_posted: Vec<u32>,
    /// The beat each mark was last marked on.
    pub mark_seen: Vec<u32>,
    /// M5, research (version 24): each Build target's line
    /// ([`crate::study::Line::id`]), zero on every row but a Proving
    /// House's, in the target table's order.
    pub target_line: Vec<u8>,
    /// Each Proving House's structure id, ascending, and its line
    /// ([`crate::study::StudyTable::houses`]).
    pub study_house: Vec<(u32, u8)>,
    /// Each Stake's run: seat, beacon id, ticks online and flags, ascending
    /// by seat then beacon.
    pub study_stake: Vec<(u8, u32, u64, u8)>,
    /// Each bench: seat, beacon id, line, kept and loose, ascending.
    pub study_bench: Vec<(u8, u32, u8, u64, u64)>,
    /// Each seat's line: seat, line, step, banked and entered, ascending.
    pub study_line: Vec<(u8, u8, u8, u64, u64)>,
    /// Each challenge credited this Push: machine and stranger asset ids,
    /// ascending.
    pub study_credit: Vec<(u32, u32)>,
    /// Each shell fired on a challenge, in flight: landing tick, firer, fire
    /// tick, stranger and the machine's Stake, ascending.
    pub study_pending: Vec<(u32, u32, u32, u32, u32)>,
    /// Each beacon's kin-tag setting, one flag a row (M5's `study1k`).
    pub beacon_kin_tag: Vec<u8>,
    /// Whether each unit carries its seat's kin tag, one flag a row.
    pub unit_kin_tag: Vec<u8>,
    /// Whether each structure's gun is stripped, one flag a row (M6's
    /// `tamp0`).
    pub structure_stripped: Vec<u8>,
    /// Whether each core's own gun is stripped, one flag a beacon row.
    pub beacon_stripped: Vec<u8>,
    /// Whether each Stake is in doubt, one flag a beacon row (M6's `tamp1`).
    pub beacon_in_doubt: Vec<u8>,
    /// The tick each seat was told each sighting (M7's `sense1b`).
    pub sighting_told: Vec<u32>,
    /// What each seat's machines know away from its core (M7's `sense1b`).
    pub pictures: PicturesFile,
    /// What each seat knows of the ground, and what its machines learnt of it
    /// (M7's `sense1c-ground`).
    pub ground: GroundFile,
    /// The units' ways (M7's `sense1c-walk`).
    pub ways: WaysFile,
    /// Each unconfirmed sighting, by its row, ascending (M7's `sense1b2`).
    pub sighting_unconfirmed: Vec<UnconfirmedRow>,
    /// Each Stake's last report to its seat, one tick a beacon row (M7's
    /// `sense1b2`).
    pub beacon_reported_at: Vec<u32>,
    /// When each unit left and its last report, ascending by unit (M7's
    /// `sense1b2`).
    pub last_reports: Vec<LastReportRow>,
    /// The last report of each Stake that fell out of touch since the Push
    /// opened, ascending by Stake (M7's `sense1b2-marks`).
    pub fallen_stakes: Vec<FallenStakeRow>,
    /// The tick of each Stake's last scan, one a beacon row, 0 for never (M7's
    /// `sense1b3`).
    pub beacon_scanned_at: Vec<u32>,
    /// How far the crew of each cable Build target has looked along its run for
    /// a cut, one a target row (M7's `sense1b3`).
    pub target_searched: Vec<u16>,
    /// The features each seat's commander holds to be open, a row a seat (M7's
    /// `sense1c-reads`).
    pub heard_open: Vec<u32>,
    /// Each Stake's run at its last report, one a beacon row (M7's
    /// `sense1c-reads`).
    pub beacon_told_run: Vec<u64>,
    /// Each Stake's standing at its last report, one a beacon row
    /// ([`crate::study::StakeStanding::id`]; M7's `sense1c-reads`).
    pub beacon_told_standing: Vec<u8>,
    /// What each Stake and licensed building was told of each enemy unit that
    /// came into its sight, ascending by the two (M7's `sense1d-pulse`).
    pub warnings: Vec<WarningFileRow>,
    /// The seats that lost a Stake or a licensed building unwarned since the
    /// last settlement, ascending, each with what it lost
    /// ([`crate::warning::UnwarnedRow`]; M7's `sense1d-pulse`).
    pub unwarned: Vec<(u8, u32)>,
    /// Each standing Sensor Spire, by its structure id, ascending, and the tick
    /// it was finished (M7's `sense1d-pulse`).
    pub spires_finished: Vec<(u32, u32)>,
}

/// An empty snapshot in an **opening Lull**, not an empty one in no phase at
/// all.
///
/// Written by hand rather than derived because a derived `Default` would give
/// `match_phase = 0`, which is not a phase this build defines, so a
/// `Snapshot { ..Default::default() }` — the shape three crates' tests build —
/// could be encoded but never restored. The same reasoning as [`Enc`]'s
/// hand-written `Default` in [`crate::encoding`]: a default that cannot be used
/// the documented way is a trap, not a convenience.
///
/// [`Enc`]: crate::encoding::Enc
impl Default for Snapshot {
    #[allow(
        clippy::too_many_lines,
        reason = "one line per column of a flat projection, for the reason `capture` gives"
    )]
    fn default() -> Snapshot {
        Snapshot {
            version: SNAPSHOT_VERSION,
            match_seed: 0,
            tick: 0,
            seat_id: Vec::new(),
            seat_treasury: Vec::new(),
            seat_supply: Vec::new(),
            seat_draw: Vec::new(),
            seat_eliminated_at: Vec::new(),
            seat_qm_cursor: Vec::new(),
            seat_placed: Vec::new(),
            seat_beacons_lost: Vec::new(),
            seat_destroyed: Vec::new(),
            seat_kills: Vec::new(),
            seat_shared_kills: Vec::new(),
            seat_losses: Vec::new(),
            seat_attacker: Vec::new(),
            seat_attacked_at: Vec::new(),
            unit_id: Vec::new(),
            unit_seat: Vec::new(),
            unit_kind: Vec::new(),
            unit_pos: Vec::new(),
            unit_dest: Vec::new(),
            unit_heading: Vec::new(),
            unit_hp: Vec::new(),
            unit_home: Vec::new(),
            unit_carrying: Vec::new(),
            unit_busy_until: Vec::new(),
            unit_free: Vec::new(),
            unit_ready_at: Vec::new(),
            unit_attacker: Vec::new(),
            unit_attacked_at: Vec::new(),
            unit_engaged: Vec::new(),
            unit_retreat: Vec::new(),
            beacon_id: Vec::new(),
            beacon_seat: Vec::new(),
            beacon_pos: Vec::new(),
            beacon_mandate: Vec::new(),
            beacon_program: Vec::new(),
            beacon_hp: Vec::new(),
            beacon_dormant: Vec::new(),
            beacon_priority: Vec::new(),
            beacon_scouts: Vec::new(),
            beacon_ordinal: Vec::new(),
            beacon_dig_depth: Vec::new(),
            beacon_pillars: Vec::new(),
            beacon_seam_choice: Vec::new(),
            beacon_flee: Vec::new(),
            beacon_seam: Vec::new(),
            beacon_free: Vec::new(),
            beacon_grown: Vec::new(),
            beacon_ready_at: Vec::new(),
            beacon_attacker: Vec::new(),
            beacon_attacked_at: Vec::new(),
            beacon_engaged: Vec::new(),
            beacon_roe: Vec::new(),
            beacon_retreat_pct: Vec::new(),
            beacon_repair_threshold: Vec::new(),
            beacon_rebuild: Vec::new(),
            beacon_terraform: Vec::new(),
            beacon_repair_fund: Vec::new(),
            beacon_build_fund: Vec::new(),
            structure_id: Vec::new(),
            structure_seat: Vec::new(),
            structure_kind: Vec::new(),
            structure_pos: Vec::new(),
            structure_hp: Vec::new(),
            structure_home: Vec::new(),
            structure_building: Vec::new(),
            structure_rotation: Vec::new(),
            structure_ruined_at: Vec::new(),
            structure_free: Vec::new(),
            structure_ready_at: Vec::new(),
            structure_attacker: Vec::new(),
            structure_attacked_at: Vec::new(),
            structure_engaged: Vec::new(),
            wreck_id: Vec::new(),
            wreck_pos: Vec::new(),
            wreck_salvage: Vec::new(),
            wreck_free: Vec::new(),
            wreck_left_at: Vec::new(),
            shell_aim: Vec::new(),
            shell_lands_at: Vec::new(),
            shell_seat: Vec::new(),
            shell_firer: Vec::new(),
            shell_weapon: Vec::new(),
            shell_launch: Vec::new(),
            shell_fired_at: Vec::new(),
            target_beacon: Vec::new(),
            target_kind: Vec::new(),
            target_blueprint: Vec::new(),
            target_at: Vec::new(),
            target_area: Vec::new(),
            target_built: Vec::new(),
            target_feature: Vec::new(),
            target_desc: Vec::new(),
            target_order: Vec::new(),
            target_rotation: Vec::new(),
            target_wall_top: Vec::new(),
            target_wall_done: Vec::new(),
            target_blocked: Vec::new(),
            sighting_seat: Vec::new(),
            sighting_asset: Vec::new(),
            sighting_owner: Vec::new(),
            sighting_kind: Vec::new(),
            sighting_blueprint: Vec::new(),
            sighting_at: Vec::new(),
            sighting_seen_at: Vec::new(),
            credit_asset: Vec::new(),
            credit_seat: Vec::new(),
            credit_damage: Vec::new(),
            modified_chunk: Vec::new(),
            modified_chunk_bytes: Vec::new(),
            chunk_digest: Vec::new(),
            unit_walk_state: Vec::new(),
            unit_accumulator: Vec::new(),
            unit_route_len: Vec::new(),
            unit_route_cursor: Vec::new(),
            unit_route_hash: Vec::new(),
            unit_route_partial: Vec::new(),
            route_nodes: Vec::new(),
            repath_cursor: 0,
            match_phase: MatchPhase::Lull.id(),
            match_round: 1,
            match_round_limit: DEFAULT_ROUND_LIMIT,
            match_segment_lengths_ms: Vec::new(),
            match_segment_started: 0,
            match_segment_length_ms: 0,
            coming_segment_ms: 0,
            match_end_reason: 0,
            match_winner: SeatId::NEUTRAL.raw(),
            match_ended_at: 0,
            plan_cursor: Vec::new(),
            plan_reached: Vec::new(),
            plan_stage: Vec::new(),
            plan_started: Vec::new(),
            plan_deadline: Vec::new(),
            plan_rule: Vec::new(),
            plan_rule_step: Vec::new(),
            plan_pinned: Vec::new(),
            plan_pinned_beacon: Vec::new(),
            plan_pinned_at: Vec::new(),
            plan_visit_beacon: Vec::new(),
            plan_visit_row: Vec::new(),
            plan_visit_due: Vec::new(),
            plan_reflex_armed: Vec::new(),
            plan_reflex_active: Vec::new(),
            plan_last_damage: Vec::new(),
            plan_last_hp: Vec::new(),
            plan_fallback_leg: Vec::new(),
            plan_rule_count: Vec::new(),
            plan_fires: Vec::new(),
            plan_ready: Vec::new(),
            plan_bound_feature: Vec::new(),
            plan_binding_count: Vec::new(),
            plan_binding_feature: Vec::new(),
            plan_binding_at: Vec::new(),
            plan_resumed: Vec::new(),
            plan_restart_beacon: Vec::new(),
            plan_restart_rule: Vec::new(),
            plan_restart_at: Vec::new(),
            plan_restart_row: Vec::new(),
            defend_beacon: Vec::new(),
            defend_engagement: Vec::new(),
            defend_pursue: Vec::new(),
            defend_pickets: Vec::new(),
            defend_escort: Vec::new(),
            defend_looks: Vec::new(),
            defend_quarry: Vec::new(),
            defend_leg: Vec::new(),
            defend_protect_by: Vec::new(),
            defend_protect_of: Vec::new(),
            explored_seat: Vec::new(),
            explored_cell: Vec::new(),
            explored_at: Vec::new(),
            attack: crate::attack::AttackColumns::default(),
            raid: crate::attack::RaidColumns::default(),
            forces: crate::attack::ForceColumns::default(),
            kept: crate::kept::KeptColumns::default(),
            ears: crate::ears::EarsFile::default(),
            on_the_air: crate::on_the_air::OnTheAirFile::default(),
            voices: crate::voices::VoicesFile::default(),
            say: crate::say::SayColumns::default(),
            licence_seat: Vec::new(),
            licence_kind: Vec::new(),
            licence_round: Vec::new(),
            rote_beacon: Vec::new(),
            rote_kind: Vec::new(),
            rote_reading: Vec::new(),
            rote_act: Vec::new(),
            beacon_pressed: Vec::new(),
            match_first_round: crate::holdfast::FirstRound::ColdStart.id(),
            holdfast_entered: Vec::new(),
            challenge_machine: Vec::new(),
            challenge_unit: Vec::new(),
            challenge_since: Vec::new(),
            skip_machine: Vec::new(),
            skip_place: Vec::new(),
            target_cable_near: Vec::new(),
            target_cable_far: Vec::new(),
            cable_seat: Vec::new(),
            cable_near: Vec::new(),
            cable_far: Vec::new(),
            cable_bits: Vec::new(),
            mark_seat: Vec::new(),
            mark_contact: Vec::new(),
            mark_contact_seat: Vec::new(),
            mark_contact_kind: Vec::new(),
            mark_poster: Vec::new(),
            mark_marker: Vec::new(),
            mark_at: Vec::new(),
            mark_posted: Vec::new(),
            mark_seen: Vec::new(),
            target_line: Vec::new(),
            study_house: Vec::new(),
            study_stake: Vec::new(),
            study_bench: Vec::new(),
            study_line: Vec::new(),
            study_credit: Vec::new(),
            study_pending: Vec::new(),
            beacon_kin_tag: Vec::new(),
            unit_kin_tag: Vec::new(),
            structure_stripped: Vec::new(),
            beacon_stripped: Vec::new(),
            beacon_in_doubt: Vec::new(),
            sighting_told: Vec::new(),
            pictures: PicturesFile::default(),
            ground: GroundFile::default(),
            ways: WaysFile::default(),
            sighting_unconfirmed: Vec::new(),
            beacon_reported_at: Vec::new(),
            last_reports: Vec::new(),
            fallen_stakes: Vec::new(),
            beacon_scanned_at: Vec::new(),
            target_searched: Vec::new(),
            heard_open: Vec::new(),
            beacon_told_run: Vec::new(),
            beacon_told_standing: Vec::new(),
            warnings: Vec::new(),
            unwarned: Vec::new(),
            spires_finished: Vec::new(),
        }
    }
}

/// A world between ticks, with its pathing graph settled, borrowed: what
/// [`Snapshot::door`] hands back, and what a restore hands back for the world
/// it restored. [`Snapshot::through`] copies the world it holds, so every
/// snapshot names the check its world passed, and the borrow keeps the world
/// from changing between the check and the copy (lane `settle`).
#[derive(Debug)]
#[must_use = "a world that passed the door is copied with `Snapshot::through`"]
pub(crate) struct Closed<'w>(&'w World);

/// A world that passed [`Snapshot::door`] (between ticks, its graph settled),
/// held mutably for one thing: a lobby layout. The placement
/// ([`crate::layout::place`]) is handed only a [`crate::layout::Placement`],
/// a view whose world is a private field of its own module, exposing the
/// reads and the constructors placement uses (`place_beacon`, `set_attack`,
/// `fabricate`), none of which writes the open phase or the repairer. So the
/// placement cannot unsettle what the door checked, by type, and the world it
/// hands back is the closed world the door passed, with no second door.
#[derive(Debug)]
#[must_use = "a world closed for a layout is laid out with `ClosedForLayout::seed_layout`"]
pub(crate) struct ClosedForLayout<'w>(&'w mut World);

impl<'w> ClosedForLayout<'w> {
    /// Place `layout`, its `settings` and its `machines` on the closed world,
    /// and hand it back closed.
    ///
    /// # Errors
    ///
    /// The world's refusals of the layout, which leave it as it was.
    pub(crate) fn seed_layout(
        self,
        layout: &crate::runner::Layout,
        settings: &[crate::runner::LayoutSettings],
        machines: &crate::runner::LayoutMachines,
    ) -> Result<Closed<'w>, crate::runner::LayoutRefused> {
        let world = self.0;
        crate::layout::place(
            crate::layout::Placement::new(&mut *world),
            layout,
            settings,
            machines,
        )?;
        // The layout's sensors look as the match opens too.
        world.open_the_masks();
        Ok(Closed(world))
    }
}

impl<'w> Closed<'w> {
    /// The world the token holds.
    pub(crate) const fn world(&self) -> &'w World {
        self.0
    }

    /// The world the token holds, the token spent.
    const fn spend(self) -> &'w World {
        self.0
    }
}

/// Why a world did not pass [`Snapshot::door`]. Each arm becomes the caller's
/// own error: [`SnapshotError`] for a capture, a restore or a match's
/// opening, [`crate::world::TickError`] for the freeze at a segment's end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Unclosed {
    /// A tick is open between two of its phases.
    MidTick,
    /// A cluster is waiting for its repair.
    Unsettled,
}

impl From<Unclosed> for SnapshotError {
    fn from(unclosed: Unclosed) -> SnapshotError {
        match unclosed {
            Unclosed::MidTick => SnapshotError::MidTick,
            Unclosed::Unsettled => SnapshotError::Unsettled,
        }
    }
}

/// What went wrong saving or restoring.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SnapshotError {
    /// The bytes are not a snapshot this build can read.
    Version {
        /// What the bytes said.
        found: u32,
        /// What this build writes.
        expected: u32,
    },
    /// postcard could not decode the bytes.
    Decode(String),
    /// postcard could not encode the snapshot.
    Encode(String),
    /// The decoded columns disagree in length: a truncated or edited file.
    Ragged(&'static str),
    /// A column holds a value its type refuses -- a rotation past three
    /// quarter turns, an inside-out area -- which no run of this sim writes:
    /// an edited file, named by its column.
    OutOfRange(&'static str),
    /// The map could not be regenerated from the snapshot's seed under the
    /// receiving world's rules table.
    Map(MapError),
    /// The receiving world's search scratch does not serve its graph
    /// ([`crate::pathing::search::Scratch::serves`]): it was replaced through
    /// [`World::scratch_mut`] by one sized for another map or cluster edge.
    /// A restore rebuilds the graph in that scratch, so it is refused before
    /// anything is written; nothing about the file is wrong.
    MisfitScratch,
    /// The restored tables describe a world the receiving world's derived
    /// indexes cannot cover — a snapshot with more units than the broadphase
    /// grid can hold. Refused rather than restored into a world whose every
    /// later query would come back empty.
    Unindexable {
        /// How many units the snapshot holds.
        units: u32,
    },
    /// The snapshot holds more units than the receiving world's unit ceiling
    /// ([`World::unit_limit`]), which comes from the receiving world's own
    /// match configuration. The file was saved under another configuration
    /// (another seat count, say, or a hand-edited file): restoring it would either overflow
    /// the table or resume with a ceiling the unbroken run did not have.
    OverCeiling {
        /// How many units the snapshot holds.
        units: u32,
        /// The receiving world's ceiling.
        limit: u32,
    },
    /// The snapshot holds more beacon rows than a match of its own seat count
    /// can ever place (the cores plus every seat's share of the beacon room).
    /// The file describes no match this sim plays.
    OverBeaconCeiling {
        /// How many beacons the snapshot holds.
        beacons: u32,
        /// The ceiling for the snapshot's seat count.
        limit: u32,
    },
    /// A carried chunk digest is not the digest of the chunk the restore
    /// rebuilt. The file describes a store this build does not produce — a
    /// different generator, a different rules table, or edited bytes — and a
    /// world restored from it would hash something its own voxels disagree
    /// with. Refused at the door rather than three operating systems later.
    ChunkDigest {
        /// The chunk the digests disagree at, the lowest one.
        chunk: u32,
    },
    /// A carried route digest is not the digest of the route nodes beside it.
    /// The route reaches the state hash as a digest, so a world restored from
    /// such a file would walk one route and hash another until that unit's next
    /// repath — a desync with nothing red in front of it. Refused for the same
    /// reason [`SnapshotError::ChunkDigest`] is.
    RouteDigest {
        /// The unit the digests disagree at, the lowest one.
        unit: u32,
    },
    /// A tick is open between two of its phases: a restore into it would
    /// leave half a tick behind, and a capture of it would be of half a tick
    /// (S2's plan, E30).
    MidTick,
    /// A capture found a cluster waiting for its repair: the restore rebuilds
    /// the graph fresh from the surface, which the live world does not hold,
    /// so the two would play different chains (lane `settle`). The graph is
    /// settled in the phase that edits the terrain, so no closed tick of a
    /// match holds one.
    Unsettled,
    /// The match settings are ones a lobby would be refused: a zero round
    /// limit, a ladder entry under a tick, a ladder past its bound (S2's plan,
    /// E7). Refused rather than normalised.
    Settings(crate::runner::SettingsError),
    /// The match state names a phase or an end reason this build does not
    /// define. A file from another version or an edited one: refused rather
    /// than restored into a match that is in no phase at all, which is a world
    /// whose next tick would do nothing and whose hash would say so.
    MatchState {
        /// The phase byte the file carried.
        phase: u8,
        /// The end-reason byte the file carried.
        end_reason: u8,
    },
    /// One of the match's seats holds more beacon rows than its share of the
    /// beacon room allows: its core and its share, which is
    /// [`crate::world::seat_beacon_limit_of`] of the snapshot's seat count,
    /// and which play enforces at every deploy
    /// (`World::place_beacon` refuses `ShareFull`, counting the rows a seat
    /// holds, dead ones until their deaths settle). The file describes no
    /// match this sim plays, and the rooms the world derives from the share
    /// (the Defend protect list's, `world::protect_room_of`) would not hold
    /// it (lane `simroom`).
    OverBeaconShare {
        /// The seat: one of the match's, never `SeatId::NEUTRAL`, whose rows
        /// (beacons whose deaths have settled) are no seat's share.
        seat: u8,
        /// How many beacon rows the snapshot gives it.
        beacons: u32,
        /// The most one seat holds at the snapshot's seat count.
        limit: u32,
    },
    /// A planted charge fires when no run's charge would: at or before the
    /// save's own tick (a charge fires on its tick and leaves the table, so
    /// no save holds one due then), or later than one fuse after it (a plant
    /// fires its charge a fuse later, `combat.charge_fuse_ms`). A charge that
    /// never fired would hold a carrier at a full charge table for ever (lane
    /// `simroom`).
    ChargeOutOfPlay {
        /// The tick the charge fires on.
        fires_at: u32,
        /// The save's tick.
        tick: u32,
        /// The fuse, in ticks, from this world's rules.
        fuse: u32,
    },
    /// The file holds more planted charges than the charge table's room, one
    /// a beacon row of its seat count, which a plant never passes
    /// (`PlantRefused::Full`; lane `simroom`).
    ChargesOverRoom {
        /// How many charges the file holds.
        charges: u32,
        /// The room.
        room: u32,
    },
    /// One of the match's seats holds more list-settings rows (Build
    /// targets, protected areas and Survey probe areas together) than its
    /// room, [`crate::world::seat_list_room_of`] of the snapshot's seat
    /// count, which play enforces at every settings commit
    /// (`World::check_list_room` fails the step `targets_unwritten`). The
    /// file describes no match this sim plays (S3's `tune3`, E17).
    OverListRoom {
        /// The seat: one of the match's.
        seat: u8,
        /// How many list rows the snapshot gives its beacons.
        rows: u32,
        /// The most one seat's lists hold at the snapshot's seat count.
        room: u32,
    },
    /// One of the match's seats holds more Attack avoid areas than its room,
    /// [`crate::world::seat_avoid_room_of`] of the snapshot's seat count,
    /// which play enforces at every Attack commit (`World::avoid_fits`; S3's
    /// `tune3`, E17). A Stake is counted for the longer of its own list and the
    /// one its force left with (M8's `orders1`).
    OverAvoidRoom {
        /// The seat: one of the match's.
        seat: u8,
        /// How many avoid areas the snapshot gives its Attack beacons.
        areas: u32,
        /// The most one seat's Attack beacons hold at the snapshot's seat
        /// count.
        room: u32,
    },
    /// One of the match's seats has Attack Stakes that wait for word of more
    /// raiders than its room, [`crate::world::seat_loss_room_of`] of the
    /// snapshot's seat count ([`crate::attack::AttackTable::unheard`]; M8's
    /// `orders1`): no run keeps so many, since the world refuses the one past it.
    OverLossRoom {
        /// The seat: one of the match's.
        seat: u8,
        /// How many fallen raiders the snapshot gives its Attack beacons.
        rows: u32,
        /// The most a seat keeps.
        room: u32,
    },
    /// One of the match's seats holds more sightings than its room
    /// ([`crate::tables::SightingTable::per_seat`]), which play never passes:
    /// a seat at its room forgets its stalest for each new sighting
    /// (`SightingTable::see`). Restored, that seat's rows would take the
    /// room another seat's sightings are owed (S3's `tune3`, E17).
    OverSightingRoom {
        /// The seat: one of the match's.
        seat: u8,
        /// How many sightings the snapshot gives it.
        rows: u32,
        /// The most one seat remembers in this world.
        room: u32,
    },
    /// A seat holds the last reports of more lost units than its room of them
    /// ([`crate::reports::LastReports`]; M7's `sense1b2`): no run keeps so
    /// many, since the world refuses the one past it.
    OverReportRoom {
        /// The seat: one of the match's.
        seat: u8,
        /// How many lost units' last reports the snapshot gives it.
        rows: u32,
        /// The most a seat keeps.
        room: u32,
    },
    /// A seat holds the last reports of more fallen Stakes than its room of
    /// them ([`crate::reports::FallenStakes`]; M7's `sense1b2-marks`): no run
    /// keeps so many, since the world refuses the one past it.
    OverFallenRoom {
        /// The seat: one of the match's.
        seat: u8,
        /// How many fallen Stakes' last reports the snapshot gives it.
        rows: u32,
        /// The most a seat keeps.
        room: u32,
    },
    /// More warnings than there are pairs of a Stake or a building and a unit
    /// in a match ([`crate::warning::WarningTable`]; M7's `sense1d-pulse`).
    OverWarningRoom {
        /// How many the snapshot holds.
        rows: u32,
        /// The room.
        room: u32,
    },
}

impl core::fmt::Display for SnapshotError {
    #[allow(
        clippy::too_many_lines,
        reason = "one arm per refusal, each its own sentence: split, the sentences would be spread over functions that each own a few of them"
    )]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SnapshotError::Version { found, expected } => write!(
                f,
                "snapshot version {found} cannot be read by a build that writes version {expected}"
            ),
            SnapshotError::Decode(message) => write!(f, "decoding the snapshot: {message}"),
            SnapshotError::Encode(message) => write!(f, "encoding the snapshot: {message}"),
            SnapshotError::Ragged(table) => {
                write!(f, "the `{table}` columns disagree in length")
            }
            SnapshotError::OutOfRange(column) => {
                write!(f, "the `{column}` column holds a value this build refuses")
            }
            SnapshotError::Map(error) => {
                write!(f, "regenerating the map from the snapshot's seed: {error}")
            }
            SnapshotError::MisfitScratch => write!(
                f,
                "the receiving world's search scratch was replaced by one that does not serve \
                 its graph"
            ),
            SnapshotError::Unindexable { units } => write!(
                f,
                "the snapshot's {units} units cannot be indexed by a broadphase grid built from \
                 this world's rules table"
            ),
            SnapshotError::OverCeiling { units, limit } => write!(
                f,
                "the snapshot holds {units} units and this world's unit ceiling is {limit}: it was saved under another match configuration"
            ),
            SnapshotError::OverBeaconCeiling { beacons, limit } => write!(
                f,
                "the snapshot holds {beacons} beacons and a match of its seat count places at most {limit}"
            ),
            SnapshotError::ChunkDigest { chunk } => write!(
                f,
                "the snapshot's digest for chunk {chunk} is not the digest of the chunk this \
                 build rebuilt from the same seed"
            ),
            SnapshotError::RouteDigest { unit } => write!(
                f,
                "the snapshot's route digest for unit {unit} is not the digest of the route \
                 nodes it carries"
            ),
            SnapshotError::MidTick => write!(f, "a tick is open between two of its phases"),
            SnapshotError::Unsettled => write!(
                f,
                "a cluster of the pathing graph is waiting for its repair, so the restore would rebuild a graph the world does not hold"
            ),
            SnapshotError::Settings(error) => {
                write!(f, "the snapshot's match settings are refused: {error}")
            }
            SnapshotError::MatchState { phase, end_reason } => write!(
                f,
                "the snapshot's match phase {phase} or end reason {end_reason} is not one this \
                 build defines"
            ),
            SnapshotError::OverBeaconShare {
                seat,
                beacons,
                limit,
            } => write!(
                f,
                "the snapshot gives seat {seat} {beacons} beacon rows, past its share: a seat \
                 of a match of its seat count holds at most {limit}"
            ),
            SnapshotError::ChargeOutOfPlay {
                fires_at,
                tick,
                fuse,
            } => write!(
                f,
                "the snapshot holds a planted charge that fires at tick {fires_at}, but a save \
                 taken at tick {tick} only holds charges that fire after it and within the \
                 {fuse}-tick fuse"
            ),
            SnapshotError::ChargesOverRoom { charges, room } => write!(
                f,
                "the snapshot holds {charges} planted charges and a match of its seat count \
                 holds at most {room}"
            ),
            SnapshotError::OverListRoom { seat, rows, room } => write!(
                f,
                "the snapshot gives seat {seat}'s beacons {rows} list rows (build targets, \
                 protected areas and probe areas), past its room: a seat of a match of its \
                 seat count holds at most {room}"
            ),
            SnapshotError::OverAvoidRoom { seat, areas, room } => write!(
                f,
                "the snapshot gives seat {seat}'s Attack beacons {areas} avoid areas, past its \
                 room: a seat of a match of its seat count holds at most {room}"
            ),
            SnapshotError::OverLossRoom { seat, rows, room } => write!(
                f,
                "the snapshot has seat {seat}'s Attack beacons wait for word of {rows} fallen \
                 raiders, past its room: a seat of a match of its seat count waits for at most \
                 {room}"
            ),
            SnapshotError::OverSightingRoom { seat, rows, room } => write!(
                f,
                "the snapshot gives seat {seat} {rows} sightings, past its room: a seat of this \
                 world remembers at most {room}"
            ),
            SnapshotError::OverReportRoom { seat, rows, room } => write!(
                f,
                "the snapshot gives seat {seat} the last reports of {rows} lost units, past its \
                 room: a seat of a match of its seat count keeps at most {room}"
            ),
            SnapshotError::OverFallenRoom { seat, rows, room } => write!(
                f,
                "the snapshot holds the last reports of {rows} of seat {seat}'s fallen Stakes, \
                 and a seat of a match of its seat count keeps at most {room}"
            ),
            SnapshotError::OverWarningRoom { rows, room } => write!(
                f,
                "the snapshot holds {rows} warnings, and a match of its size keeps at most {room}"
            ),
        }
    }
}

impl std::error::Error for SnapshotError {}

impl Snapshot {
    /// Project a world into the flat form. Lossless over hashed state.
    ///
    /// Derived state — the broadphase, the work counter — is deliberately
    /// absent: the grid is sized from the restored tables by
    /// [`Snapshot::restore_into`] and filled at the next tick's first phase, so
    /// putting it in the file would be a second source of truth. The pristine
    /// voxels are absent for the same reason one level up: the seed is the
    /// source of truth, and the file carries only what an edit has changed.
    ///
    /// The pathing graph is derived too, and it carries no pending set: the
    /// graph is settled in the phase that edits the terrain (lane `settle`),
    /// so at a closed tick it is the one a fresh build over the restored
    /// surface makes, which is what [`Snapshot::restore_into`] builds.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::MidTick`] while a tick is open between two of its
    /// phases, which is also the state a fatal step (a `TickError::Collapse`)
    /// leaves a world in: a capture then would be of
    /// half a tick. [`SnapshotError::Unsettled`] when a cluster is waiting for
    /// its repair: the restore would rebuild a graph the live world does not
    /// hold, and the two would play different chains.
    pub fn capture(world: &World) -> Result<Snapshot, SnapshotError> {
        Ok(Snapshot::through(Snapshot::door(world)?))
    }

    /// The snapshot's door, shared by every copy of a world (lane `settle`):
    /// a world passes it only between ticks with its pathing graph settled.
    /// What it hands back, [`Closed`], is the one way to reach
    /// [`Snapshot::through`], so no copy is taken that did not pass it.
    ///
    /// # Errors
    ///
    /// [`Unclosed::MidTick`] while a tick is open between two of its phases,
    /// [`Unclosed::Unsettled`] when a cluster is waiting for its repair.
    pub(crate) fn door(world: &World) -> Result<Closed<'_>, Unclosed> {
        Snapshot::unclosed(world)?;
        Ok(Closed(world))
    }

    /// The door's two refusals, asked of `world`.
    fn unclosed(world: &World) -> Result<(), Unclosed> {
        if world.tick_is_open() {
            return Err(Unclosed::MidTick);
        }
        if !world.graph_settled() {
            return Err(Unclosed::Unsettled);
        }
        Ok(())
    }

    /// [`Snapshot::door`] for a world about to be laid out: the same two
    /// refusals, and a token that holds the world mutably, whose one use is
    /// [`ClosedForLayout::seed_layout`].
    ///
    /// # Errors
    ///
    /// As [`Snapshot::door`].
    pub(crate) fn door_for_layout(world: &mut World) -> Result<ClosedForLayout<'_>, Unclosed> {
        Snapshot::unclosed(world)?;
        Ok(ClosedForLayout(world))
    }

    /// Copy the world `closed` holds, which passed [`Snapshot::door`] or was
    /// just restored.
    #[must_use]
    #[allow(
        clippy::too_many_lines,
        reason = "one line per column of a flat projection, and the whole point of the projection is that it is one expression: a `Snapshot` cannot be built in halves, so splitting it would mean a second struct whose only job is to be moved into this one"
    )]
    pub(crate) fn through(closed: Closed<'_>) -> Snapshot {
        let world = closed.spend();
        let units = world.units();
        let seats = world.seats();
        let beacons = world.beacons();
        let structures = world.structures();
        let wrecks = world.wrecks();
        let targets = world.targets();
        let marks = world.marks().rows();
        let sightings = world.sightings();
        let credit = world.credit();
        let voxels = world.voxels();
        let shells = world.shells();
        let defend = world.defend();
        let explored = world.explored();

        let state = world.match_state().to_parts();
        let plan = world.interpreter().to_parts();
        let modified_chunk = voxels.modified_indices();
        let mut modified_chunk_bytes: Vec<u8> =
            Vec::with_capacity(modified_chunk.len().saturating_mul(CHUNK_VOXELS));
        for chunk in &modified_chunk {
            if let Some(bytes) = voxels.chunk_bytes(*chunk) {
                modified_chunk_bytes.extend_from_slice(bytes.as_slice());
            }
        }

        Snapshot {
            version: SNAPSHOT_VERSION,
            match_seed: world.match_seed(),
            tick: world.tick().raw(),

            seat_id: seats.seats().to_vec(),
            seat_treasury: seats.treasuries().iter().map(|m| m.raw()).collect(),
            seat_supply: seats.supplies().iter().map(|k| k.raw()).collect(),
            seat_draw: seats.draws().iter().map(|k| k.raw()).collect(),
            seat_eliminated_at: seats.eliminated_at().to_vec(),
            seat_qm_cursor: seats.qm_cursors().to_vec(),
            seat_placed: seats.placed().to_vec(),
            seat_beacons_lost: seats.beacons_lost().to_vec(),
            seat_destroyed: seats.tallies().iter().map(|t| t.destroyed.raw()).collect(),
            seat_kills: seats.tallies().iter().map(|t| t.kills).collect(),
            seat_shared_kills: seats.tallies().iter().map(|t| t.shared_kills).collect(),
            seat_losses: seats.tallies().iter().map(|t| t.losses).collect(),
            seat_attacker: seats.attacks().iter().map(|a| a.attacker).collect(),
            seat_attacked_at: seats.attacks().iter().map(|a| a.attacked_at).collect(),

            unit_id: units.ids().to_vec(),
            unit_seat: units.seats().to_vec(),
            unit_kind: units.kinds().to_vec(),
            unit_pos: axes_from_points(units.positions()),
            unit_dest: axes_from_points(units.destinations()),
            unit_heading: units.headings().iter().map(|a| a.raw()).collect(),
            unit_hp: units.hit_points().iter().map(|h| h.raw()).collect(),
            unit_home: units.homes().iter().map(|home| home.raw()).collect(),
            unit_carrying: units.carrying().iter().map(|m| m.raw()).collect(),
            unit_busy_until: units.busy_until().to_vec(),
            unit_free: units.frees().iter().map(|f| u8::from(*f)).collect(),
            unit_ready_at: units.arms().iter().map(|a| a.ready_at).collect(),
            unit_attacker: units.arms().iter().map(|a| a.attacker).collect(),
            unit_attacked_at: units.arms().iter().map(|a| a.attacked_at).collect(),
            unit_engaged: units.arms().iter().map(|a| a.engaged).collect(),
            unit_retreat: units.retreats().iter().map(|b| b.raw()).collect(),

            beacon_id: beacons.ids().to_vec(),
            beacon_seat: beacons.seats().to_vec(),
            beacon_pos: axes_from_points(beacons.positions()),
            beacon_mandate: beacons.mandates().to_vec(),
            beacon_program: beacons.programs().to_vec(),
            beacon_hp: beacons.hit_points().iter().map(|h| h.raw()).collect(),
            beacon_dormant: beacons.dormant().iter().map(|d| u8::from(*d)).collect(),
            beacon_priority: beacons.priorities().to_vec(),
            beacon_scouts: beacons.scout_counts().to_vec(),
            beacon_ordinal: beacons.ordinals().to_vec(),
            beacon_dig_depth: beacons.dig_depths().to_vec(),
            beacon_pillars: beacons.pillar_spacings().to_vec(),
            beacon_seam_choice: beacons.seam_choices().to_vec(),
            beacon_flee: beacons.flees().iter().map(|f| u8::from(*f)).collect(),
            beacon_seam: beacons.seams().to_vec(),
            beacon_free: beacons.frees().iter().map(|f| u8::from(*f)).collect(),
            beacon_grown: beacons.grown().iter().map(|g| u8::from(*g)).collect(),
            beacon_pressed: beacons.pressed().to_vec(),
            beacon_ready_at: beacons.arms().iter().map(|a| a.ready_at).collect(),
            beacon_attacker: beacons.arms().iter().map(|a| a.attacker).collect(),
            beacon_attacked_at: beacons.arms().iter().map(|a| a.attacked_at).collect(),
            beacon_engaged: beacons.arms().iter().map(|a| a.engaged).collect(),
            beacon_roe: beacons.commons().iter().map(|c| c.roe).collect(),
            beacon_retreat_pct: beacons.commons().iter().map(|c| c.retreat_hp_pct).collect(),
            beacon_repair_threshold: beacons
                .sites()
                .iter()
                .map(|s| s.settings.repair_threshold_pct)
                .collect(),
            beacon_rebuild: beacons
                .sites()
                .iter()
                .map(|s| u8::from(s.settings.rebuild_destroyed))
                .collect(),
            beacon_terraform: beacons
                .sites()
                .iter()
                .map(|s| s.settings.terraform.id())
                .collect(),
            beacon_repair_fund: beacons
                .sites()
                .iter()
                .map(|s| s.repair_fund.raw())
                .collect(),
            beacon_build_fund: beacons.sites().iter().map(|s| s.build_fund.raw()).collect(),

            structure_id: structures.ids().to_vec(),
            structure_seat: structures.seats().to_vec(),
            structure_kind: structures.kinds().to_vec(),
            structure_pos: axes_from_points(structures.positions()),
            structure_hp: structures.hit_points().iter().map(|h| h.raw()).collect(),
            structure_home: structures.homes().iter().map(|home| home.raw()).collect(),
            structure_building: structures.building().iter().map(|b| u8::from(*b)).collect(),
            structure_rotation: structures.rotations().to_vec(),
            structure_ruined_at: structures.ruined_at().to_vec(),
            structure_free: structures.frees().iter().map(|f| u8::from(*f)).collect(),
            structure_ready_at: structures.arms().iter().map(|a| a.ready_at).collect(),
            structure_attacker: structures.arms().iter().map(|a| a.attacker).collect(),
            structure_attacked_at: structures.arms().iter().map(|a| a.attacked_at).collect(),
            structure_engaged: structures.arms().iter().map(|a| a.engaged).collect(),

            wreck_id: wrecks.ids().to_vec(),
            wreck_pos: axes_from_points(wrecks.positions()),
            wreck_salvage: wrecks.salvages().iter().map(|m| m.raw()).collect(),
            wreck_free: wrecks.frees().iter().map(|f| u8::from(*f)).collect(),
            wreck_left_at: wrecks.left_at().to_vec(),

            shell_aim: axes_from_points(shells.aims()),
            shell_lands_at: shells.lands_at().to_vec(),
            shell_seat: shells.seats().to_vec(),
            shell_firer: shells.firers().to_vec(),
            shell_weapon: shells.weapons().to_vec(),
            shell_launch: axes_from_points(shells.launches()),
            shell_fired_at: shells.fired_at().to_vec(),

            target_beacon: targets
                .beacons()
                .iter()
                .map(|beacon| beacon.raw())
                .collect(),
            target_kind: targets.kinds().to_vec(),
            target_blueprint: targets.blueprints().to_vec(),
            target_at: axes_from_points(targets.anchors()),
            target_area: axes_from_boxes(targets.areas()),
            target_built: targets.built().iter().map(|built| built.raw()).collect(),
            target_feature: targets.features().to_vec(),
            target_desc: targets.descriptions().to_vec(),
            target_order: targets.orders().to_vec(),
            target_rotation: targets.rotations().to_vec(),
            target_wall_top: targets.wall_tops().to_vec(),
            target_wall_done: targets.walls_done().iter().map(|d| u8::from(*d)).collect(),
            target_blocked: targets.blocked().to_vec(),

            sighting_seat: sightings.seats().to_vec(),
            sighting_asset: sightings.assets().to_vec(),
            sighting_owner: sightings.owners().to_vec(),
            sighting_kind: sightings.kinds().to_vec(),
            sighting_blueprint: sightings.blueprints().to_vec(),
            sighting_at: axes_from_points(sightings.places()),
            sighting_seen_at: sightings.seen_at().to_vec(),

            credit_asset: credit.assets().to_vec(),
            credit_seat: credit.seats().iter().flatten().copied().collect(),
            credit_damage: credit.damages().iter().flatten().copied().collect(),

            modified_chunk,
            modified_chunk_bytes,
            chunk_digest: world.chunks().as_slice().to_vec(),

            unit_walk_state: world.router().states().to_vec(),
            unit_accumulator: world.router().accumulators().to_vec(),
            unit_route_len: world.router().route_lengths().to_vec(),
            unit_route_cursor: world.router().route_cursors().to_vec(),
            unit_route_hash: world.router().route_hashes().to_vec(),
            unit_route_partial: world
                .router()
                .route_partials()
                .iter()
                .map(|partial| u8::from(*partial))
                .collect(),
            route_nodes: world.router().packed_routes(),
            repath_cursor: world.router().queue_cursor(),

            match_phase: state.phase,
            match_round: state.round,
            match_round_limit: state.round_limit,
            match_segment_lengths_ms: state.segment_lengths_ms,
            match_segment_started: state.segment_started,
            match_segment_length_ms: state.segment_length_ms,
            coming_segment_ms: state.coming_segment_ms,
            match_end_reason: state.end_reason,
            match_winner: state.winner,
            match_ended_at: state.ended_at,
            match_first_round: state.first_round,

            plan_cursor: plan.cursor,
            plan_reached: plan.reached,
            plan_stage: plan.stage,
            plan_started: plan.started,
            plan_deadline: plan.deadline,
            plan_rule: plan.rule,
            plan_rule_step: plan.rule_step,
            plan_pinned: plan.pinned,
            plan_pinned_beacon: plan.pinned_beacon,
            plan_pinned_at: plan.pinned_at,
            plan_visit_beacon: plan.visit_beacon,
            plan_visit_row: plan.visit_row,
            plan_visit_due: plan.visit_due,
            plan_reflex_armed: plan.reflex_armed,
            plan_reflex_active: plan.reflex_active,
            plan_last_damage: plan.last_damage,
            plan_last_hp: plan.last_hp,
            plan_fallback_leg: plan.fallback_leg,
            plan_rule_count: plan.rule_count,
            plan_fires: plan.fires,
            plan_ready: plan.ready,
            plan_bound_feature: plan.bound_feature,
            plan_binding_count: plan.binding_count,
            plan_binding_feature: plan.binding_feature,
            plan_binding_at: plan.binding_at,
            plan_resumed: plan.resumed,
            plan_restart_beacon: plan.restart_beacon,
            plan_restart_rule: plan.restart_rule,
            plan_restart_at: plan.restart_at,
            plan_restart_row: plan.restart_row,
            defend_beacon: defend.rows().iter().map(|row| row.beacon.raw()).collect(),
            defend_engagement: defend
                .rows()
                .iter()
                .map(|row| row.settings.engagement_pct)
                .collect(),
            defend_pursue: defend
                .rows()
                .iter()
                .map(|row| row.settings.pursue.id())
                .collect(),
            defend_pickets: defend
                .rows()
                .iter()
                .map(|row| row.settings.pickets)
                .collect(),
            defend_escort: defend
                .rows()
                .iter()
                .map(|row| u8::from(row.settings.escort))
                .collect(),
            defend_looks: defend
                .rows()
                .iter()
                .map(|row| u8::from(row.settings.looks))
                .collect(),
            defend_quarry: defend.rows().iter().map(|row| row.quarry).collect(),
            defend_leg: defend.rows().iter().map(|row| row.leg).collect(),
            defend_protect_by: defend.protected().iter().map(|(by, _)| by.raw()).collect(),
            defend_protect_of: defend.protected().iter().map(|(_, of)| of.raw()).collect(),
            explored_seat: explored.rows().iter().map(|(seat, _)| *seat).collect(),
            explored_cell: explored.rows().iter().map(|(_, cell)| *cell).collect(),
            explored_at: explored.explored_at().to_vec(),
            attack: crate::attack::AttackColumns::of(world.attack()),
            raid: crate::attack::RaidColumns::of(world.attack()),
            forces: crate::attack::ForceColumns::of(world.attack()),
            kept: crate::kept::KeptColumns::of(world.kept()),
            ears: crate::ears::EarsFile::of(world.ears()),
            on_the_air: crate::on_the_air::OnTheAirFile::of(world.on_the_air()),
            voices: crate::voices::VoicesFile::of(world.voices()),
            say: crate::say::SayColumns::of(world),
            licence_seat: world.licences().rows().iter().map(|row| row.seat).collect(),
            licence_kind: world
                .licences()
                .rows()
                .iter()
                .map(|row| row.licence)
                .collect(),
            licence_round: world
                .licences()
                .rows()
                .iter()
                .map(|row| row.round)
                .collect(),
            rote_beacon: world
                .rotes()
                .rows()
                .iter()
                .map(|row| row.beacon.raw())
                .collect(),
            rote_kind: world.rotes().rows().iter().map(|row| row.kind).collect(),
            rote_reading: world
                .rotes()
                .rows()
                .iter()
                .map(|row| row.card.when.id())
                .collect(),
            rote_act: world
                .rotes()
                .rows()
                .iter()
                .map(|row| row.card.act.id())
                .collect(),
            holdfast_entered: world.holdfast().entered().to_vec(),
            challenge_machine: world
                .holdfast()
                .challenges()
                .iter()
                .map(|row| row.machine)
                .collect(),
            challenge_unit: world
                .holdfast()
                .challenges()
                .iter()
                .map(|row| row.unit)
                .collect(),
            challenge_since: world
                .holdfast()
                .challenges()
                .iter()
                .map(|row| row.since)
                .collect(),
            skip_machine: world
                .holdfast()
                .skips()
                .iter()
                .map(|row| row.machine)
                .collect(),
            skip_place: world
                .holdfast()
                .skips()
                .iter()
                .map(|row| row.place)
                .collect(),
            target_cable_near: targets.cable_ends().iter().map(|e| e[0].raw()).collect(),
            target_cable_far: targets.cable_ends().iter().map(|e| e[1].raw()).collect(),
            cable_seat: world.cables().rows().iter().map(|c| c.seat).collect(),
            cable_near: world
                .cables()
                .rows()
                .iter()
                .map(|c| c.ends[0].raw())
                .collect(),
            cable_far: world
                .cables()
                .rows()
                .iter()
                .map(|c| c.ends[1].raw())
                .collect(),
            cable_bits: world
                .cables()
                .rows()
                .iter()
                .map(|c| u8::from(c.reported_whole) | (u8::from(c.ever_whole) << 1))
                .collect(),
            mark_seat: marks.iter().map(|m| m.seat).collect(),
            mark_contact: marks.iter().map(|m| m.contact).collect(),
            mark_contact_seat: marks.iter().map(|m| m.contact_seat).collect(),
            mark_contact_kind: marks.iter().map(|m| m.kind.id()).collect(),
            mark_poster: marks.iter().map(|m| m.poster.raw()).collect(),
            mark_marker: marks.iter().map(|m| m.marker).collect(),
            mark_at: marks.iter().map(|m| m.at.map(Fx::raw)).collect(),
            mark_posted: marks.iter().map(|m| m.posted).collect(),
            mark_seen: marks.iter().map(|m| m.seen).collect(),
            target_line: targets.lines().to_vec(),
            study_house: world
                .study()
                .houses()
                .iter()
                .map(|row| (row.structure, row.line))
                .collect(),
            study_stake: world
                .study()
                .stakes()
                .iter()
                .map(|row| (row.seat, row.beacon, row.run, row.flags))
                .collect(),
            study_bench: world
                .study()
                .benches()
                .iter()
                .map(|row| (row.seat, row.beacon, row.line, row.kept, row.loose))
                .collect(),
            study_line: world
                .study()
                .lines()
                .iter()
                .map(|row| (row.seat, row.line, row.step, row.banked, row.entered))
                .collect(),
            study_credit: world
                .study()
                .credits()
                .iter()
                .map(|row| (row.machine, row.stranger))
                .collect(),
            study_pending: world
                .study()
                .pending()
                .iter()
                .map(|row| {
                    (
                        row.lands_at,
                        row.firer,
                        row.fired_at,
                        row.stranger,
                        row.beacon,
                    )
                })
                .collect(),
            beacon_kin_tag: beacons.kin_tags().iter().map(|f| u8::from(*f)).collect(),
            unit_kin_tag: units.kin_tags().iter().map(|f| u8::from(*f)).collect(),
            structure_stripped: structures.stripped().iter().map(|f| u8::from(*f)).collect(),
            beacon_stripped: beacons.stripped().iter().map(|f| u8::from(*f)).collect(),
            beacon_in_doubt: beacons.in_doubt().iter().map(|f| u8::from(*f)).collect(),
            sighting_told: sightings.told().to_vec(),
            pictures: PicturesFile {
                group_of: crate::picture::Pictures::held_part(world.pictures().group_of_column())
                    .to_vec(),
                at_stake: crate::picture::Pictures::held_part(world.pictures().at_stake_column())
                    .to_vec(),
                groups: BlocksFile::of(world.pictures().groups()),
                units: BlocksFile::of(world.pictures().units()),
                seat_struck: BlocksFile::of(world.pictures().seat_struck()),
                news_groups: NewsFile::of(world.pictures().news().groups()),
                news_units: NewsFile::of(world.pictures().news().units()),
                news_seats: NewsFile::of(world.pictures().news().seats()),
            },
            ground: GroundFile::of(world.grounds()),
            ways: WaysFile::of(world.ways()),
            beacon_scanned_at: beacons.scanned_at().to_vec(),
            target_searched: targets.searched().to_vec(),
            heard_open: world.heard().rows().to_vec(),
            beacon_told_run: beacons.studied().iter().map(|told| told.run).collect(),
            beacon_told_standing: beacons
                .studied()
                .iter()
                .map(|told| told.standing.id())
                .collect(),
            warnings: world
                .warnings()
                .rows()
                .iter()
                .map(|row| {
                    let bit = |kept: Option<u32>, bit: u8| if kept.is_some() { bit } else { 0 };
                    let kept = bit(row.told, WARNED) | bit(row.out, OUT_OF_SIGHT);
                    // E7: rule: a tick the row does not keep is written as zero, and its bit says so
                    let (told, out) = (row.told.unwrap_or(0), row.out.unwrap_or(0));
                    (row.watcher, row.unit, row.came, told, out, kept)
                })
                .collect(),
            unwarned: world
                .warnings()
                .unwarned()
                .iter()
                .map(|row| (row.seat, row.lost))
                .collect(),
            spires_finished: world
                .pulses()
                .rows()
                .iter()
                .map(|row| (row.structure, row.finished))
                .collect(),
            sighting_unconfirmed: unconfirmed_of(sightings.words().iter()),
            beacon_reported_at: beacons.reported_at().to_vec(),
            last_reports: world
                .last_reports()
                .rows()
                .iter()
                .map(|row| {
                    (
                        row.unit,
                        row.seat,
                        row.kind,
                        row.left,
                        row.reported,
                        row.at.map(Fx::raw),
                        u8::from(row.lost),
                    )
                })
                .collect(),
            fallen_stakes: world
                .fallen_stakes()
                .rows()
                .iter()
                .map(|row| (row.beacon, row.seat, row.reported, row.at.map(Fx::raw)))
                .collect(),
        }
    }

    /// Encode to postcard bytes.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError::Encode`] when postcard refuses the value,
    /// which for this shape means the process is out of memory.
    pub fn to_bytes(&self) -> Result<Vec<u8>, SnapshotError> {
        postcard::to_stdvec(self).map_err(|error| SnapshotError::Encode(error.to_string()))
    }

    /// Decode from postcard bytes and check the version.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError::Decode`] when the bytes are not a snapshot, or
    /// [`SnapshotError::Version`] when they are one this build cannot read.
    pub fn from_bytes(bytes: &[u8]) -> Result<Snapshot, SnapshotError> {
        // The version is the first field, read alone before the rest: a file
        // of another version has other columns, so decoding it whole would
        // fail with a decode error that hides which version it was.
        let (found, _) = postcard::take_from_bytes::<u32>(bytes)
            .map_err(|error| SnapshotError::Decode(error.to_string()))?;
        if found != SNAPSHOT_VERSION {
            return Err(SnapshotError::Version {
                found,
                expected: SNAPSHOT_VERSION,
            });
        }
        let snapshot: Snapshot = postcard::from_bytes(bytes)
            .map_err(|error| SnapshotError::Decode(error.to_string()))?;
        if snapshot.version != SNAPSHOT_VERSION {
            return Err(SnapshotError::Version {
                found: snapshot.version,
                expected: SNAPSHOT_VERSION,
            });
        }
        Ok(snapshot)
    }

    /// Write the snapshot back into `world`.
    ///
    /// The world keeps its rules table, so restoring into a world built under
    /// different rules is caught by the rules hash at the save's own level
    /// (T17) rather than silently half-applied here.
    ///
    /// **The receiving world must be built from the snapshot's own match
    /// configuration** (its seat count, its rules), as
    /// `Host::resume` builds it from the config line. The world keeps its
    /// unit ceiling ([`World::unit_limit`]), which construction derived from
    /// that configuration's starting count, so a resumed match has exactly the
    /// room the unbroken run had. A snapshot with more units than that ceiling
    /// is refused ([`SnapshotError::OverCeiling`]); one with fewer restores,
    /// and its derived indexes are rebuilt for the restored tables before
    /// anything is written, but a world built under another configuration
    /// resumes with that configuration's ceiling, not the saved match's. What
    /// the world keeps a seat (the decision figures, the sighting table's
    /// runs, the counts of sightings forgotten) is counted again from the
    /// snapshot's seats, while how many sightings one seat remembers stays
    /// the receiving world's, with its unit ceiling.
    ///
    /// The map is regenerated from [`Snapshot::match_seed`] under the receiving
    /// world's rules and the snapshot's own seat count, and the modified chunks
    /// are then written over it.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError::Ragged`] when the columns disagree in length,
    /// [`SnapshotError::Map`] when the map cannot be regenerated, or
    /// [`SnapshotError::OverCeiling`] when the snapshot holds more units than
    /// the receiving world's unit ceiling, [`SnapshotError::OverBeaconCeiling`]
    /// when it holds more beacons than a match of its seat count can place,
    /// or [`SnapshotError::Unindexable`]
    /// when the receiving world's rules table cannot describe a grid for its
    /// ceiling. Either way the world is left exactly as it was.
    pub fn restore_into(&self, world: &mut World) -> Result<(), SnapshotError> {
        self.restore_closed(world).map(|_| ())
    }

    /// [`Snapshot::restore_into`], handing back the restored world as a
    /// [`Closed`]: a restore lands between ticks with its graph rebuilt fresh
    /// and nothing marked (`World::restore_tables` sets no tick open and a new
    /// `Repairer` over clusters rebuilt from the restored surface), so the
    /// world it leaves is closed and settled by construction.
    ///
    /// # Errors
    ///
    /// As [`Snapshot::restore_into`].
    #[allow(
        clippy::too_many_lines,
        reason = "one block per table, and every block must run before the first assignment: a restore either applies in full or changes nothing, so the checks cannot be moved behind the writes"
    )]
    pub(crate) fn restore_closed<'w>(
        &self,
        world: &'w mut World,
    ) -> Result<Closed<'w>, SnapshotError> {
        // The graph is rebuilt at the end in the world's own scratch,
        // unchecked: a scratch a caller replaced with one that does not serve
        // it is refused here, before anything is read or written.
        if !world.scratch_serves() {
            return Err(SnapshotError::MisfitScratch);
        }
        // E7: rule: a capacity only; the seat table's restore checks the columns it is handed
        let seat_count = u32::try_from(self.seat_id.len()).unwrap_or(0);
        let mut seats = SeatTable::with_capacity(seat_count);
        if !seats.restore(SeatColumns {
            seat: self.seat_id.clone(),
            treasury: self.seat_treasury.iter().copied().map(Money::new).collect(),
            supply: self.seat_supply.iter().copied().map(Kw::new).collect(),
            draw: self.seat_draw.iter().copied().map(Kw::new).collect(),
            eliminated_at: self.seat_eliminated_at.clone(),
            qm_cursor: self.seat_qm_cursor.clone(),
            placed: self.seat_placed.clone(),
            beacons_lost: self.seat_beacons_lost.clone(),
            tally: tallies(self)?,
            attack: arms(
                &self
                    .seat_attacked_at
                    .iter()
                    .map(|_| 0)
                    .collect::<Vec<u32>>(),
                &self.seat_attacker,
                &self.seat_attacked_at,
                &self
                    .seat_attacked_at
                    .iter()
                    .map(|_| crate::tables::NO_ATTACKER)
                    .collect::<Vec<u32>>(),
                self.tick,
                "seat_attacker",
            )?,
        }) {
            return Err(SnapshotError::Ragged("seat"));
        }

        let match_state = self.restore_match()?;
        self.check_codes()?;
        self.check_kin_tags()?;
        self.check_stripped()?;
        self.check_doubt()?;
        self.check_rows()?;

        // E7: rule: a capacity only; the unit table's restore checks the columns it is handed
        let mut units = UnitTable::with_capacity(u32::try_from(self.unit_id.len()).unwrap_or(0));
        if !units.restore(UnitColumns {
            id: self.unit_id.clone(),
            seat: self.unit_seat.clone(),
            kind: self.unit_kind.clone(),
            pos: points_from_axes(&self.unit_pos).ok_or(SnapshotError::Ragged("unit_pos"))?,
            dest: points_from_axes(&self.unit_dest).ok_or(SnapshotError::Ragged("unit_dest"))?,
            heading: self
                .unit_heading
                .iter()
                .copied()
                .map(Angle::from_raw)
                .collect(),
            hp: self.unit_hp.iter().copied().map(Hp::new).collect(),
            home: self.unit_home.iter().copied().map(BeaconId::new).collect(),
            carrying: self.unit_carrying.iter().copied().map(Money::new).collect(),
            busy_until: self.unit_busy_until.clone(),
            arms: arms(
                &self.unit_ready_at,
                &self.unit_attacker,
                &self.unit_attacked_at,
                &self.unit_engaged,
                self.tick,
                "unit_ready_at",
            )?,
            retreat: self
                .unit_retreat
                .iter()
                .copied()
                .map(BeaconId::new)
                .collect(),
            kin_tag: flags(&self.unit_kin_tag, "unit_kin_tag")?,
            free: flags(&self.unit_free, "unit_free")?,
        }) {
            return Err(SnapshotError::Ragged("unit"));
        }

        // The beacon ceiling is a function of the seat count alone
        // (`beacon_limit_of`), so a file holding more rows describes no match
        // this sim plays; refused before the table is built or checked, so a
        // crafted column costs nothing to turn away.
        let beacon_limit = crate::world::beacon_limit_of(seat_count);
        // E7: rule: a column past `u32` rows is past every beacon ceiling, and is refused just below
        let beacon_count = u32::try_from(self.beacon_id.len()).unwrap_or(u32::MAX);
        if beacon_count > beacon_limit {
            return Err(SnapshotError::OverBeaconCeiling {
                beacons: beacon_count,
                limit: beacon_limit,
            });
        }
        let mut beacons = BeaconTable::with_capacity(beacon_count);
        if !beacons.restore(BeaconColumns {
            id: self.beacon_id.clone(),
            seat: self.beacon_seat.clone(),
            pos: points_from_axes(&self.beacon_pos).ok_or(SnapshotError::Ragged("beacon_pos"))?,
            mandate: self.beacon_mandate.clone(),
            program: self.beacon_program.clone(),
            hp: self.beacon_hp.iter().copied().map(Hp::new).collect(),
            dormant: flags(&self.beacon_dormant, "beacon_dormant")?,
            priority: self.beacon_priority.clone(),
            kin_tag: flags(&self.beacon_kin_tag, "beacon_kin_tag")?,
            stripped: flags(&self.beacon_stripped, "beacon_stripped")?,
            in_doubt: flags(&self.beacon_in_doubt, "beacon_in_doubt")?,
            scouts: self.beacon_scouts.clone(),
            ordinal: self.beacon_ordinal.clone(),
            dig_depth: self.beacon_dig_depth.clone(),
            pillars: self.beacon_pillars.clone(),
            seam_choice: self.beacon_seam_choice.clone(),
            flee: flags(&self.beacon_flee, "beacon_flee")?,
            seam: self.beacon_seam.clone(),
            arms: arms(
                &self.beacon_ready_at,
                &self.beacon_attacker,
                &self.beacon_attacked_at,
                &self.beacon_engaged,
                self.tick,
                "beacon_ready_at",
            )?,
            common: commons(&self.beacon_roe, &self.beacon_retreat_pct)?,
            site: self.sites()?,
            free: flags(&self.beacon_free, "beacon_free")?,
            grown: flags(&self.beacon_grown, "beacon_grown")?,
            pressed: self.pressed_records()?,
            reported_at: self.beacon_reported_at.clone(),
            scanned_at: self.beacon_scanned_at.clone(),
            studied: self.studied()?,
        }) {
            return Err(SnapshotError::Ragged("beacon"));
        }
        // A Stake is scanned (M7's `sense1b3`) and reports (`sense1b2`) on a tick
        // already played, and a free row holds no Stake to have done either.
        for (what, ticks) in [
            ("beacon_scanned_at", &self.beacon_scanned_at),
            ("beacon_reported_at", &self.beacon_reported_at),
        ] {
            let mut rows = ticks.iter().zip(&self.beacon_free);
            if rows.any(|(at, free)| *at > self.tick || (*at != 0 && *free != 0)) {
                return Err(SnapshotError::OutOfRange(what));
            }
        }
        if beacons
            .studied()
            .iter()
            .zip(&self.beacon_free)
            .any(|(told, free)| *free != 0 && *told != Studied::NOTHING)
        {
            return Err(SnapshotError::OutOfRange("beacon_told_run"));
        }
        // And each of the match's seats keeps to its share of the rows (lane
        // `simroom`), counted by the function play's deploy counts with
        // (`BeaconTable::count_of`, which `World::place_beacon` reads through
        // `count_of_metered`): the rows a seat holds, dead ones until their
        // deaths settle. A row whose death has settled is nobody's
        // (`SeatId::NEUTRAL`), no seat's share, and bounded by the total
        // ceiling checked above.
        let share = crate::world::seat_beacon_limit_of(seat_count);
        for raw in (0..=u8::MAX).take(crate::math::index::row(seat_count)) {
            let held = beacons.count_of(SeatId::new(raw));
            if held > share {
                return Err(SnapshotError::OverBeaconShare {
                    seat: raw,
                    beacons: held,
                    limit: share,
                });
            }
        }
        // Every beacon a seat holds carries an ordinal below the seat's
        // placement counter (S2's plan, E1): a name is taken from the counter
        // when the beacon is placed, so a file holding one at or past it names a
        // beacon no run of this sim placed.
        let named_past_the_counter = beacons
            .seats()
            .iter()
            .zip(beacons.ordinals())
            .zip(beacons.frees())
            .any(|((seat, ordinal), free)| {
                !*free
                    && self
                        .seat_placed
                        .get(usize::from(*seat))
                        .is_none_or(|placed| *ordinal >= *placed)
            });
        if named_past_the_counter {
            return Err(SnapshotError::OutOfRange("beacon_ordinal"));
        }

        let mut structures =
            // E7: rule: a capacity only; the structure table's restore checks the columns it is handed
            StructureTable::with_capacity(u32::try_from(self.structure_id.len()).unwrap_or(0));
        if !structures.restore(StructureColumns {
            id: self.structure_id.clone(),
            seat: self.structure_seat.clone(),
            kind: self.structure_kind.clone(),
            pos: points_from_axes(&self.structure_pos)
                .ok_or(SnapshotError::Ragged("structure_pos"))?,
            hp: self.structure_hp.iter().copied().map(Hp::new).collect(),
            home: self
                .structure_home
                .iter()
                .copied()
                .map(BeaconId::new)
                .collect(),
            building: flags(&self.structure_building, "structure_building")?,
            rotation: rotations(&self.structure_rotation, "structure_rotation")?,
            ruined_at: self.structure_ruined_at.clone(),
            arms: arms(
                &self.structure_ready_at,
                &self.structure_attacker,
                &self.structure_attacked_at,
                &self.structure_engaged,
                self.tick,
                "structure_ready_at",
            )?,
            free: flags(&self.structure_free, "structure_free")?,
            stripped: flags(&self.structure_stripped, "structure_stripped")?,
        }) {
            return Err(SnapshotError::Ragged("structure"));
        }

        // E7: rule: a capacity only; the wreck table's restore checks the columns it is handed
        let mut wrecks = WreckTable::with_capacity(u32::try_from(self.wreck_id.len()).unwrap_or(0));
        if !wrecks.restore(
            self.wreck_id.clone(),
            points_from_axes(&self.wreck_pos).ok_or(SnapshotError::Ragged("wreck_pos"))?,
            self.wreck_salvage.iter().copied().map(Money::new).collect(),
            self.wreck_left_at.clone(),
            flags(&self.wreck_free, "wreck_free")?,
        ) {
            return Err(SnapshotError::Ragged("wreck"));
        }
        if wrecks.len() > world.wreck_limit() {
            return Err(SnapshotError::OutOfRange("wreck_id"));
        }
        let shells = self.restore_shells(world)?;
        let defend = self.restore_defend(&beacons)?;
        let explored = self.restore_explored()?;
        self.check_charges(world.rules(), beacon_limit)?;
        let mut attack = self.restore_attack(&beacons, world.rules())?;
        let licences = self.restore_licences(&seats)?;
        let rotes = self.restore_rotes(&beacons, beacon_limit, world.rules())?;
        let holdfast = self.restore_holdfast(crate::math::index::row(seat_count))?;

        let targets = self.restore_targets(world)?;
        let mut kept = self
            .kept
            .restore(world.rules().map_last_voxel())
            .map_err(SnapshotError::OutOfRange)?;
        self.say
            .restore(&mut beacons, &mut kept, &mut attack)
            .map_err(SnapshotError::OutOfRange)?;
        Self::check_kept((&beacons, &units), &attack, &kept)?;
        Self::check_list_rooms(&beacons, &targets, (&attack, &kept), seat_count)?;
        Self::check_losses((&beacons, &units), &attack)?;
        Self::check_forces((&beacons, &units), &attack)?;
        let sightings = self.restore_sightings(world, seat_count)?;
        let credit = self.restore_credit(world)?;

        let RestoredStore {
            voxels,
            chunks,
            features,
            bore,
            generated,
            made,
        } = self.restore_store(world, seat_count)?;
        let cables = self.restore_cables(&beacons, seat_count, &voxels)?;
        Self::check_cable_targets(&beacons, &targets, &cables)?;
        let marks = self.restore_marks(&beacons, &units, &structures, seat_count)?;
        // A held seam names a seam of the regenerated map, or none: an index
        // past the table, or one naming a vent, describes no beacon this sim
        // builds.
        let held_ok = beacons.seams().iter().all(|seam| {
            *seam == crate::targeting::NO_FEATURE
                || usize::try_from(*seam)
                    .ok()
                    .and_then(|index| features.get(index))
                    .is_some_and(|feature| feature.kind == crate::features::FeatureKind::Seam)
        });
        if !held_ok {
            return Err(SnapshotError::Ragged("beacon_seam"));
        }

        let unit_count = units.len();
        if unit_count > world.unit_limit() {
            return Err(SnapshotError::OverCeiling {
                units: unit_count,
                limit: world.unit_limit(),
            });
        }
        let pictures = self.restore_pictures(world, seat_count, &sightings)?;
        let ears = self
            .ears
            .restore(
                crate::world::ear_rooms_of(
                    world.rules(),
                    seat_count,
                    world.beacon_limit(),
                    world.unit_limit(),
                ),
                crate::ears::EarHolders {
                    beacons: &self.beacon_id,
                    units: &self.unit_id,
                    tick: self.tick,
                    tight: world.rules().sensing().ear_tight_squares.get(),
                },
            )
            .map_err(|refused| SnapshotError::OutOfRange(refused.0))?;
        self.check_claims(&pictures, &ears, (&beacons, &kept, &defend))?;
        let on_the_air = self
            .on_the_air
            .restore(
                (world.beacon_limit(), world.unit_limit()),
                crate::on_the_air::AirHolders {
                    beacons: &beacons,
                    units: &units,
                    tick: Tick::new(self.tick),
                    beat: world.rules().radio().beat,
                },
            )
            .map_err(|refused| SnapshotError::OutOfRange(refused.0))?;
        let voices = self
            .voices
            .restore(
                crate::world::voice_rooms_of(
                    world.rules(),
                    (seat_count, world.beacon_limit(), world.unit_limit()),
                ),
                crate::voices::VoiceHolders {
                    beacons: &beacons,
                    units: &units,
                    tick: self.tick,
                    next: ears.board.next(),
                    squares: world.rules().squares(),
                    air: &on_the_air,
                },
            )
            .map_err(|refused| SnapshotError::OutOfRange(refused.0))?;
        let grounds = self.restore_grounds(world, seat_count, made)?;
        let ways = self.restore_ways(world, seat_count, &units)?;
        let last_reports = self.restore_last_reports(world, seat_count, &units)?;
        let fallen_stakes = self.restore_fallen_stakes(seat_count, &beacons)?;
        let heard = self.restore_heard(seat_count, features.features().len())?;
        let warnings =
            self.restore_warnings(world, (&seats, &licences), &units, (&beacons, &structures))?;
        let pulses = self.restore_pulses(&structures)?;
        let study = self.restore_study(seat_count, &beacons, &licences)?;
        let router = self.restore_router()?;
        let plan = self.restore_plan();
        if !plan.is_consistent(self.seat_id.len()) {
            return Err(SnapshotError::Ragged("plan"));
        }
        if !world.restore_tables(RestoredTables {
            match_seed: self.match_seed,
            tick: Tick::new(self.tick),
            seats,
            units,
            beacons,
            structures,
            wrecks,
            targets,
            sightings,
            pictures,
            grounds,
            ways,
            last_reports,
            fallen_stakes,
            heard,
            warnings,
            pulses,
            kept,
            ears,
            on_the_air,
            voices,
            credit,
            shells,
            defend,
            explored,
            attack,
            licences,
            rotes,
            holdfast,
            cables,
            marks,
            study,
            voxels,
            chunks,
            features,
            bore,
            generated,
            router,
            match_state,
            plan,
        }) {
            return Err(SnapshotError::Unindexable { units: unit_count });
        }
        Ok(Closed(world))
    }

    /// Each of the match's seats keeps to its own rooms for the lists its
    /// beacons hold (S3's `tune3`, E17), counted as play counts them
    /// (`World::check_list_room`, `World::avoid_fits`, which counts a list a
    /// force left with too): a row is its beacon's seat's. A row whose beacon the
    /// file does not hold is no seat's, and the tables' own cross-checks refuse it.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OverListRoom`], [`SnapshotError::OverAvoidRoom`] and
    /// [`SnapshotError::OverLossRoom`].
    fn check_list_rooms(
        beacons: &BeaconTable,
        targets: &TargetTable,
        (attack, kept): (&crate::attack::AttackTable, &crate::kept::KeptTable),
        seat_count: u32,
    ) -> Result<(), SnapshotError> {
        let seat_of = |beacon: BeaconId| {
            beacons
                .row_of(beacon)
                .ok()
                .and_then(|row| beacons.seats().get(row.index()).copied())
        };
        let held = |seat: u8, holders: &mut dyn Iterator<Item = BeaconId>| {
            holders.fold(0_u32, |sum, beacon| {
                if seat_of(beacon) == Some(seat) {
                    sum.saturating_add(1)
                } else {
                    sum
                }
            })
        };
        let list_room = crate::world::seat_list_room_of(seat_count);
        let avoid_room = crate::world::seat_avoid_room_of(seat_count);
        let loss_room = crate::world::seat_loss_room_of(seat_count);
        for seat in (0..=u8::MAX).take(crate::math::index::row(seat_count)) {
            // E7: rule: a count past `u32` is past every room
            let left = u32::try_from(kept.probes_held(SeatId::new(seat))).unwrap_or(u32::MAX);
            let rows = held(seat, &mut targets.beacons().iter().copied()).saturating_add(left);
            if rows > list_room {
                return Err(SnapshotError::OverListRoom {
                    seat,
                    rows,
                    room: list_room,
                });
            }
            let areas = attack
                .areas_held(|by| seat_of(by) == Some(seat))
                .saturating_add(attack.areas_left(SeatId::new(seat)));
            // E7: rule: a count past `u32` is past every room
            let areas = u32::try_from(areas).unwrap_or(u32::MAX);
            if areas > avoid_room {
                return Err(SnapshotError::OverAvoidRoom {
                    seat,
                    areas,
                    room: avoid_room,
                });
            }
            let rows = held(seat, &mut attack.unheard().iter().map(|(by, _)| *by));
            if rows > loss_room {
                return Err(SnapshotError::OverLossRoom {
                    seat,
                    rows,
                    room: loss_room,
                });
            }
        }
        Ok(())
    }

    /// Each raider an Attack Stake has not heard is lost
    /// ([`crate::attack::AttackTable::unheard`]) is one the match made, and has
    /// fallen, and the Stake stands.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`].
    fn check_losses(
        (beacons, units): (&BeaconTable, &UnitTable),
        attack: &crate::attack::AttackTable,
    ) -> Result<(), SnapshotError> {
        let fell = |raider: u32| {
            let unit = crate::knowledge::AssetId::new(raider).index();
            let stands = units
                .row_of(crate::tables::UnitId::new(unit))
                .ok()
                .and_then(|row| units.hit_points().get(row.index()))
                .is_some_and(|hp| hp.is_alive());
            given(units.ids(), unit) && !stands
        };
        let stands = |by: BeaconId| {
            let row = beacons.row_of(by).ok();
            row.and_then(|row| beacons.hit_points().get(row.index()))
                .is_some_and(|hp| hp.is_alive())
        };
        let can_be = |(by, raider): &(BeaconId, u32)| stands(*by) && fell(*raider);
        if attack.unheard().iter().all(can_be) {
            Ok(())
        } else {
            Err(SnapshotError::OutOfRange("raid_unheard"))
        }
    }

    /// Each force out by a record of its own ([`crate::attack::Force`]) was sent by a
    /// Stake the match made, walks home to another such, and is of living raiders of
    /// its seat.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`].
    fn check_forces(
        (beacons, units): (&BeaconTable, &UnitTable),
        attack: &crate::attack::AttackTable,
    ) -> Result<(), SnapshotError> {
        let made = |by: BeaconId| given(beacons.ids(), by.raw());
        let from_a_stake =
            |force: &crate::attack::Force| made(force.row.beacon) && made(force.bound);
        // A Stake the table still holds is the force's seat's own.
        let own = |force: &crate::attack::Force| {
            [force.row.beacon, force.bound].iter().all(|by| {
                beacons
                    .row_of(*by)
                    .ok()
                    .is_none_or(|row| beacons.seats().get(row.index()) == Some(&force.seat.raw()))
            })
        };
        if !attack
            .forces()
            .iter()
            .all(|force| from_a_stake(force) && own(force))
        {
            return Err(SnapshotError::OutOfRange("force_row"));
        }
        let raids = |(unit, key): &(u32, u32)| {
            let row = units
                .row_of(crate::tables::UnitId::new(*unit))
                .ok()?
                .index();
            let seat = attack.force(*key)?.seat;
            let alive = units.hit_points().get(row)?.is_alive();
            let raider = *units.kinds().get(row)? == crate::tables::UnitKind::Raider.id();
            Some(alive && raider && *units.seats().get(row)? == seat.raw())
        };
        if attack
            .members()
            .iter()
            .all(|member| raids(member) == Some(true))
        {
            Ok(())
        } else {
            Err(SnapshotError::OutOfRange("force_member"))
        }
    }

    /// Each record of the orders units left with ([`crate::kept::Kept`]) was given by a
    /// Stake the match made, names no other kind of thing, and is gone by by living
    /// units of its seat that no force has and that are no commander. Each refuge is a
    /// Stake the match made and is known by a living unit.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`].
    fn check_kept(
        (beacons, units): (&BeaconTable, &UnitTable),
        attack: &crate::attack::AttackTable,
        kept: &crate::kept::KeptTable,
    ) -> Result<(), SnapshotError> {
        // A Stake the table still holds is the seat's own.
        let own = |by: BeaconId, seat: Option<u8>| {
            given(beacons.ids(), by.raw())
                && beacons.row_of(by).ok().is_none_or(|row| {
                    seat.is_none() || beacons.seats().get(row.index()).copied() == seat
                })
        };
        let living = |unit: u32| {
            let row = units.row_of(crate::tables::UnitId::new(unit)).ok()?.index();
            let alive = units.hit_points().get(row)?.is_alive();
            let follows = *units.kinds().get(row)? != crate::tables::UnitKind::Commander.id();
            units.seats().get(row).copied().filter(|_| alive && follows)
        };
        for row in kept.records() {
            let seat = Some(row.seat.raw());
            let asset = AssetId::new(row.quarry);
            let quarry = row.quarry == crate::tables::NO_QUARRY
                || (asset.tag() == AssetId::TAG_UNIT && given(units.ids(), asset.index()));
            if !own(row.sender, seat) || !own(row.bound, seat) || !quarry {
                return Err(SnapshotError::OutOfRange("kept_row"));
            }
            let mut before: Vec<u32> = Vec::new();
            for stake in kept.protected_by(row.key) {
                if !own(stake, seat) || before.contains(&stake.raw()) {
                    return Err(SnapshotError::OutOfRange("kept_protected"));
                }
                before.push(stake.raw());
            }
        }
        let follows = |(unit, key): &(u32, u32)| {
            let seat = kept.record(*key).map(|row| row.seat.raw());
            living(*unit) == seat && seat.is_some() && attack.force_of(*unit).is_none()
        };
        if !kept.members().iter().all(follows) {
            return Err(SnapshotError::OutOfRange("kept_member"));
        }
        let knows = |(unit, refuge): &(u32, crate::kept::Refuge)| {
            let seat = living(*unit);
            seat.is_some() && own(refuge.stake, seat)
        };
        if !kept.refuges().iter().all(knows) {
            return Err(SnapshotError::OutOfRange("kept_refuge"));
        }
        Ok(())
    }

    /// Every beacon's list settings, checked before anything is written.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError::Ragged`] when the columns disagree in length,
    /// when a kind byte names no kind this build defines, or when the file
    /// holds more rows than the receiving world has room for — the same three
    /// checks every other table gets, for the same reason: a restore either
    /// applies in full or changes nothing.
    fn restore_targets(&self, world: &World) -> Result<TargetTable, SnapshotError> {
        let capacity = world.targets().capacity();
        let mut targets = TargetTable::with_capacity(capacity);
        if !targets.restore(
            capacity,
            TargetColumns {
                beacon: self
                    .target_beacon
                    .iter()
                    .copied()
                    .map(BeaconId::new)
                    .collect(),
                kind: self.target_kind.clone(),
                blueprint: self.target_blueprint.clone(),
                at: points_from_axes(&self.target_at).ok_or(SnapshotError::Ragged("target_at"))?,
                area: boxes_from_axes(&self.target_area)?,
                built: self
                    .target_built
                    .iter()
                    .copied()
                    .map(StructureId::new)
                    .collect(),
                feature: self.target_feature.clone(),
                desc: self.target_desc.clone(),
                order: self.target_order.clone(),
                rotation: rotations(&self.target_rotation, "target_rotation")?,
                line: self.target_line.clone(),
                wall_top: self.target_wall_top.clone(),
                wall_done: flags(&self.target_wall_done, "target_wall_done")?,
                blocked: self.target_blocked.clone(),
                searched: self.target_searched.clone(),
                cable: if self.target_cable_near.len() == self.target_cable_far.len() {
                    self.target_cable_near
                        .iter()
                        .zip(&self.target_cable_far)
                        .map(|(near, far)| [BeaconId::new(*near), BeaconId::new(*far)])
                        .collect()
                } else {
                    return Err(SnapshotError::Ragged("target_cable"));
                },
            },
        ) {
            return Err(SnapshotError::Ragged("target"));
        }
        Ok(targets)
    }

    /// What each seat remembers seeing.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError::Ragged`], including when the `(seat, asset)`
    /// key is not strictly ascending — which is the order the table's own
    /// search assumes, so a file that broke it would restore into a table whose
    /// lookups silently missed; [`SnapshotError::OutOfRange`] for a row of a
    /// seat the snapshot does not seat; and
    /// [`SnapshotError::OverSightingRoom`] for a seat holding more than its
    /// room. The table itself refuses each
    /// ([`SightingTable::restore`]), so no table is ever built that its own
    /// rules do not allow.
    fn restore_sightings(
        &self,
        world: &World,
        seat_count: u32,
    ) -> Result<SightingTable, SnapshotError> {
        // A sighting is taken on a tick already played (S3's `pred`, fix pass
        // 1): freshness reads its age as the snapshot's tick less it.
        if self.sighting_seen_at.iter().any(|seen| *seen > self.tick) {
            return Err(SnapshotError::OutOfRange("sighting_seen_at"));
        }
        if self.sighting_told.len() != self.sighting_seen_at.len() {
            return Err(SnapshotError::Ragged("sighting_told"));
        }
        if self
            .sighting_told
            .iter()
            .zip(&self.sighting_seen_at)
            .any(|(told, seen)| *told > self.tick || *told < *seen)
        {
            return Err(SnapshotError::OutOfRange("sighting_told"));
        }
        let mut sightings = SightingTable::with_room(seat_count, world.sightings().per_seat());
        sightings
            .restore(SightingColumns {
                seat: self.sighting_seat.clone(),
                asset: self.sighting_asset.clone(),
                owner: self.sighting_owner.clone(),
                kind: self.sighting_kind.clone(),
                blueprint: self.sighting_blueprint.clone(),
                at: points_from_axes(&self.sighting_at)
                    .ok_or(SnapshotError::Ragged("sighting_at"))?,
                seen_at: self.sighting_seen_at.clone(),
                told: self.sighting_told.clone(),
                word: words_of(
                    &self.sighting_unconfirmed,
                    &self.sighting_seen_at,
                    self.tick,
                    "sighting_unconfirmed",
                )?,
            })
            .map_err(|refused| match refused {
                crate::tables::SightingsRefused::Ragged => SnapshotError::Ragged("sighting"),
                crate::tables::SightingsRefused::Unseated { .. } => {
                    SnapshotError::OutOfRange("sighting_seat")
                }
                crate::tables::SightingsRefused::OverRoom { seat, rows, room } => {
                    SnapshotError::OverSightingRoom { seat, rows, room }
                }
            })?;
        Ok(sightings)
    }

    /// The pictures' two holder columns hold what a run writes: every named
    /// row is one the save has, of the seat that names it, and a unit's Stake
    /// stands. So does every Stake with a group: each tick's regroup writes
    /// that column whole, after the tick's falls and frees, and gives a row
    /// that does not stand none. M8's `voice1` reads it before the next one.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`].
    fn check_holders(&self) -> Result<(), SnapshotError> {
        use crate::picture::{HOLDER_SEAT, NO_HOLDER};
        let file = &self.pictures;
        // A group's naming row holds the group itself; a unit stands at one of
        // the save's beacon rows, which speaks for a group, for the seat, or,
        // placed since the last pass, for itself alone.
        let names_itself = |name: u32| {
            usize::try_from(name)
                .ok()
                .and_then(|row| file.group_of.get(row))
                == Some(&name)
        };
        if file
            .group_of
            .iter()
            .any(|holder| *holder != NO_HOLDER && *holder != HOLDER_SEAT && !names_itself(*holder))
        {
            return Err(SnapshotError::OutOfRange("picture_group_of"));
        }
        if file.at_stake.iter().any(|stake| {
            *stake != NO_HOLDER
                && usize::try_from(*stake)
                    .ok()
                    .is_none_or(|row| row >= self.beacon_id.len())
        }) {
            return Err(SnapshotError::OutOfRange("picture_at_stake"));
        }
        // A group is of one seat, and a unit stands only at a standing Stake
        // of its own (one that falls clears its units as it does): no run
        // writes a holder that mixes seats, or a unit at a fallen Stake.
        let beacon_seat = |row: usize| self.beacon_seat.get(row).copied();
        let mixed_group = file.group_of.iter().enumerate().any(|(row, holder)| {
            *holder != NO_HOLDER
                && *holder != HOLDER_SEAT
                && usize::try_from(*holder)
                    .ok()
                    .is_none_or(|name| beacon_seat(name) != beacon_seat(row))
        });
        if mixed_group {
            return Err(SnapshotError::OutOfRange("picture_group_of"));
        }
        let mixed_stake = file.at_stake.iter().enumerate().any(|(row, stake)| {
            *stake != NO_HOLDER
                && usize::try_from(*stake).ok().is_none_or(|at| {
                    beacon_seat(at) != self.unit_seat.get(row).copied()
                        || self.beacon_hp.get(at).is_none_or(|hp| *hp <= 0)
                })
        });
        if mixed_stake {
            return Err(SnapshotError::OutOfRange("picture_at_stake"));
        }
        let fallen_member = file.group_of.iter().enumerate().any(|(row, holder)| {
            *holder != NO_HOLDER
                && (self.beacon_hp.get(row).is_none_or(|hp| *hp <= 0)
                    || self.beacon_free.get(row) != Some(&0))
        });
        if fallen_member {
            return Err(SnapshotError::OutOfRange("picture_group_of"));
        }
        Ok(())
    }

    /// Whether each scout out to look at a noise is a living scout that knows of it:
    /// in the field by its own hearings, and at a Stake by its group's; and whether each
    /// that owes a cell, or was refused a way, is one. Each goes out: of a living Survey
    /// Stake that is not dark, or out by the record of one, and not retreating
    /// ([`crate::survey::goes_out`]) (M8's `ears2`).
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`].
    fn check_claims(
        &self,
        pictures: &crate::picture::Pictures,
        ears: &crate::ears::EarTables,
        (beacons, kept, defend): (
            &BeaconTable,
            &crate::kept::KeptTable,
            &crate::tables::DefendTable,
        ),
    ) -> Result<(), SnapshotError> {
        use crate::picture::{HOLDER_SEAT, NO_HOLDER};
        let survey = crate::seams::MandateKind::Survey.id();
        // The writ the unit goes by, where its home stands lit and it is not retreating.
        let writ = |row: usize| {
            let home = self.unit_home.get(row).copied().map(BeaconId::new);
            let home = home.and_then(|home| beacons.row_of(home).ok());
            let home = home.map(crate::ids::Row::index)?;
            let by = self.unit_id.get(row).and_then(|unit| kept.key_of(*unit));
            let writ = match by {
                Some(key) => kept.record(key).map(|kept| kept.mandate.id()),
                None => beacons.mandates().get(home).copied(),
            };
            let stands = beacons
                .hit_points()
                .get(home)
                .is_some_and(|hp| hp.is_alive())
                && beacons.dormant().get(home) == Some(&false)
                && self.unit_retreat.get(row) == Some(&BeaconId::NONE.raw());
            writ.filter(|_| stands)
        };
        let is_a = |row: usize, kind: crate::tables::UnitKind| {
            self.unit_kind.get(row) == Some(&kind.id())
                && self.unit_free.get(row) == Some(&0)
                && self.unit_hp.get(row).is_some_and(|hp| *hp > 0)
        };
        let scout =
            |row: usize| is_a(row, crate::tables::UnitKind::Scout) && writ(row) == Some(survey);
        let heard = |row: usize| {
            match pictures.at_stake(row) {
                NO_HOLDER => ears.units().rows(row),
                stake => {
                    let stake = crate::math::index::row(stake);
                    match pictures.group_of(stake) {
                        HOLDER_SEAT => self
                            .unit_seat
                            .get(row)
                            // E7: rule: a row past the units is no scout's, refused below
                            .map_or(&[][..], |seat| ears.seats().rows(usize::from(*seat))),
                        NO_HOLDER => ears.groups().rows(stake),
                        name => ears.groups().rows(crate::math::index::row(name)),
                    }
                }
            }
        };
        let stands = |(row, noise): &(u32, u32)| {
            let row = crate::math::index::row(*row);
            scout(row) && heard(row).iter().any(|heard| heard.noise == *noise)
        };
        if !self.ears.claims.iter().all(stands) {
            return Err(SnapshotError::OutOfRange("ears_claims"));
        }
        // A guard out to look is one its Stake's Defend settings, or those it left with,
        // send out, for a noise it knows of (M8's `ears4`).
        let guard = |row: usize| {
            let by = self.unit_id.get(row).and_then(|unit| kept.key_of(*unit));
            let looks = match by {
                Some(key) => kept.record(key).is_some_and(|kept| kept.guard.looks),
                None => self
                    .unit_home
                    .get(row)
                    .and_then(|home| defend.row_of(BeaconId::new(*home)))
                    .is_some_and(|row| row.settings.looks),
            };
            is_a(row, crate::tables::UnitKind::Raider)
                && looks
                && writ(row) == Some(crate::seams::MandateKind::Defend.id())
        };
        self.check_the_sent(beacons, |row, noise| {
            guard(row) && heard(row).iter().any(|heard| heard.noise == noise)
        })?;
        let defends = |key: &u32| defend.row_of(BeaconId::new(*key)).is_some();
        if !self.ears.done.iter().all(|(_, key, ..)| defends(key)) {
            return Err(SnapshotError::OutOfRange("ears_done"));
        }
        let owing = &self.ears.owing;
        if !owing.iter().all(|row| scout(crate::math::index::row(*row))) {
            return Err(SnapshotError::OutOfRange("ears_owing"));
        }
        let mut searches = self.ears.searches.iter();
        // The places it tells apart are of something it has heard.
        if !searches.all(|(row, _, best, left, ..)| {
            let row = crate::math::index::row(*row);
            let of_it = crate::ears::squares_of(heard(row));
            scout(row)
                && !heard(row).is_empty()
                && best.is_none_or(|(best, _)| of_it.holds(crate::air::Square::from_raw(best)))
                && crate::air::Patch::from_words(*left).less(of_it).is_empty()
        }) {
            return Err(SnapshotError::OutOfRange("ears_searches"));
        }
        Ok(())
    }

    /// Every guard sent to look is a raider that lives, its Stake one of its own seat's
    /// while that stands, and one still on its way there is one `goes` says is, by its
    /// row and its noise (M8's `ears4`). A Stake has one out at a time, and its id is
    /// nobody's after it.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`].
    fn check_the_sent(
        &self,
        beacons: &BeaconTable,
        goes: impl Fn(usize, u32) -> bool,
    ) -> Result<(), SnapshotError> {
        let is_sent = |(row, noise, _, sender, is_over): &crate::ears::LegRow| {
            let row = crate::math::index::row(*row);
            let stake = beacons.row_of(BeaconId::new(*sender)).ok();
            let stake = stake.filter(|stake| beacons.stands(stake.index()));
            let seat = stake.and_then(|stake| beacons.seats().get(stake.index()));
            self.unit_kind.get(row) == Some(&crate::tables::UnitKind::Raider.id())
                && self.unit_free.get(row) == Some(&0)
                && self.unit_hp.get(row).is_some_and(|hp| *hp > 0)
                && seat.is_none_or(|seat| self.unit_seat.get(row) == Some(seat))
                && (*is_over || goes(row, *noise))
        };
        let senders: std::collections::BTreeSet<u32> =
            self.ears.legs.iter().map(|(_, _, _, by, _)| *by).collect();
        if self.ears.legs.iter().all(is_sent) && senders.len() == self.ears.legs.len() {
            Ok(())
        } else {
            Err(SnapshotError::OutOfRange("ears_legs"))
        }
    }

    /// What each seat's machines know away from its core (M7's `sense1b`),
    /// sized as the world's own rule sizes it and refused where a column is
    /// not the length the world gives it, a holder names no row it could, or
    /// a look or a strike is of a tick not yet played.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`].
    fn restore_pictures(
        &self,
        world: &World,
        seat_count: u32,
        sightings: &SightingTable,
    ) -> Result<crate::picture::Pictures, SnapshotError> {
        use crate::picture::NO_HOLDER;
        let mut pictures = crate::picture::Pictures::new(
            sightings.per_seat(),
            world.rules().sensing().unit_room.get(),
            crate::world::news_rooms_of(
                world.rules(),
                seat_count,
                world.beacon_limit(),
                world.unit_limit(),
            ),
        );
        let file = &self.pictures;
        // A save carries each column up to its last held row
        // ([`crate::picture::Pictures::held_part`]), never past the table it
        // describes.
        if file.group_of.len() > self.beacon_id.len()
            || file.group_of.len() > pictures.group_of_column().len()
        {
            return Err(SnapshotError::Ragged("picture_group_of"));
        }
        if file.at_stake.len() > self.unit_id.len()
            || file.at_stake.len() > pictures.at_stake_column().len()
        {
            return Err(SnapshotError::Ragged("picture_at_stake"));
        }
        self.check_holders()?;
        pictures.restore_holders(&file.group_of, &file.at_stake);
        let refused = |what: &'static str| {
            move |refused: crate::picture::BlocksRefused| match refused {
                crate::picture::BlocksRefused::Ragged
                | crate::picture::BlocksRefused::TooMany { .. } => SnapshotError::Ragged(what),
                crate::picture::BlocksRefused::OverRoom { .. } => SnapshotError::OutOfRange(what),
            }
        };
        let groups = file.groups.columns(self.tick, "picture_groups")?;
        let units = file.units.columns(self.tick, "picture_units")?;
        let seat_struck = file.seat_struck.columns(self.tick, "picture_seat_struck")?;
        pictures
            .restore_blocks(&groups, &units, &seat_struck)
            .map_err(|(what, why)| refused(what)(why))?;
        let owner_of = |stake: u32| {
            let row = self.beacon_id.iter().position(|id| *id == stake)?;
            self.beacon_seat.get(row).copied()
        };
        let bounds = (self.tick, seat_count);
        let groups = file.news_groups.columns(bounds, owner_of, "news_groups")?;
        let units = file.news_units.columns(bounds, owner_of, "news_units")?;
        let seats = file.news_seats.columns(bounds, owner_of, "news_seats")?;
        // A seat's block is its own, by its id.
        let own = |(at, (key, len)): (usize, (&u32, &u32))| {
            *len == 0 || crate::math::index::row(*key) == at
        };
        if !seats.key.iter().zip(&seats.len).enumerate().all(own) {
            return Err(SnapshotError::OutOfRange("news_seats"));
        }
        pictures
            .news
            .restore(&groups, &units, &seats)
            .map_err(|(what, why)| refused(what)(why))?;
        // A group keeps at most `sensing.group_room_per_stake` looks for each
        // Stake in it, up to the seat's whole room (section 3.3).
        let per_stake = world.rules().sensing().group_room_per_stake.get();
        let whole = sightings.per_seat();
        for block in 0..pictures.groups().blocks() {
            let held = pictures.groups().looks(block).len();
            if held == 0 {
                continue;
            }
            let named =
                u32::try_from(block).map_err(|_| SnapshotError::OutOfRange("picture_groups"))?;
            let members = file
                .group_of
                .iter()
                .enumerate()
                .filter(|(row, holder)| {
                    **holder == named || (*row == block && **holder == NO_HOLDER)
                })
                .count()
                .max(1);
            let members =
                u32::try_from(members).map_err(|_| SnapshotError::OutOfRange("picture_groups"))?;
            let cap = per_stake.saturating_mul(members).min(whole);
            if held > crate::math::index::row(cap) {
                return Err(SnapshotError::OutOfRange("picture_groups"));
            }
        }
        Ok(pictures)
    }

    /// What each seat knows of the ground and what its machines learnt of it
    /// (M7's `sense1c-ground`), on a map generated as `made`, sized as the
    /// world's own rule sizes it.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`], as
    /// [`crate::ground::GroundRefused`] says.
    fn restore_grounds(
        &self,
        world: &World,
        seat_count: u32,
        made: crate::ground::Made,
    ) -> Result<crate::ground::GroundTables, SnapshotError> {
        use crate::ground::{GroundParts, GroundRefused, GroundTables, Limits};
        let grid = crate::world::ground_grid_of(world.rules())
            .ok_or(SnapshotError::OutOfRange("ground"))?;
        let rooms = crate::world::ground_rooms_of(
            world.rules(),
            seat_count,
            world.beacon_limit(),
            world.unit_limit(),
        );
        let file = &self.ground;
        let rows = |rows: &[(u8, GroundRow)]| {
            rows.iter()
                .map(|(seat, row)| (*seat, learnt_row(row)))
                .collect()
        };
        let parts = GroundParts {
            told: rows(&file.told),
            queued: rows(&file.queued),
            order: file.order.clone(),
            seen: file.seen.clone(),
            units: file.units.parts(&self.unit_id, "ground_units")?,
            groups: file.groups.parts(&self.beacon_id, "ground_groups")?,
        };
        let [_, _, height] = world.rules().map_size_voxels();
        let limits = Limits {
            tick: self.tick,
            height,
            seats: seat_count,
        };
        let mut grounds = GroundTables::new(grid, made, rooms);
        grounds
            .restore(&parts, &limits)
            .map_err(|refused| match refused {
                GroundRefused::Ragged(what) => SnapshotError::Ragged(what),
                GroundRefused::OutOfRange(what) | GroundRefused::OverRoom(what) => {
                    SnapshotError::OutOfRange(what)
                }
            })?;
        Ok(grounds)
    }

    /// The units' ways (M7's `sense1c-walk`), refused where no run writes them
    /// ([`crate::pathing::ways::Ways::restore`]), for a row no unit holds, and
    /// for a unit that is shut in with no word of since when.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`].
    fn restore_ways(
        &self,
        world: &World,
        seat_count: u32,
        units: &UnitTable,
    ) -> Result<crate::pathing::ways::Ways, SnapshotError> {
        use crate::pathing::router::WalkState;
        let file = &self.ways;
        let parts = crate::pathing::ways::WaysParts {
            closed: file.closed.clone(),
            shut: file.shut.clone(),
            news: file.news.clone(),
            next: file.next.clone(),
        };
        let held =
            |unit: u32| crate::ids::Row::new(unit).is_some_and(|row| units.id_of(row).is_some());
        let named = file.closed.iter().chain(&file.shut).map(|(unit, _)| *unit);
        let mut ways =
            crate::pathing::ways::Ways::new(world.ways().borders(), world.unit_limit(), seat_count);
        let restored = named.chain(file.news.iter().copied()).all(held)
            && ways.restore(&parts, units.len(), self.tick)
            && (0_u32..)
                .zip(&self.unit_walk_state)
                .filter(|(_, state)| **state == WalkState::Sealed.id())
                .all(|(unit, _)| ways.shut_since(unit).is_some());
        restored
            .then_some(ways)
            .ok_or(SnapshotError::OutOfRange("unit_ways"))
    }

    /// The features each commander holds to be open (M7's `sense1c-reads`),
    /// refused with another number of rows than the match has seats, and for a
    /// feature the map has not got.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`].
    fn restore_heard(
        &self,
        seat_count: u32,
        features: usize,
    ) -> Result<crate::known::Heard, SnapshotError> {
        const WHAT: &str = "heard_open";
        let mut heard = crate::known::Heard::new(seat_count);
        heard
            .restore(&self.heard_open, features)
            .map_err(|refused| match refused {
                crate::known::HeardRefused::Rows { .. } => SnapshotError::Ragged(WHAT),
                crate::known::HeardRefused::NoSuchFeature { .. } => SnapshotError::OutOfRange(WHAT),
            })?;
        Ok(heard)
    }

    /// Each Stake's run and standing at its last report (M7's `sense1c-reads`),
    /// refused for a standing this build does not define.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`].
    fn studied(&self) -> Result<Vec<Studied>, SnapshotError> {
        const WHAT: &str = "beacon_told_run";
        if self.beacon_told_run.len() != self.beacon_told_standing.len() {
            return Err(SnapshotError::Ragged(WHAT));
        }
        self.beacon_told_run
            .iter()
            .zip(&self.beacon_told_standing)
            .map(|(run, standing)| {
                crate::study::StakeStanding::from_id(*standing)
                    .map(|standing| Studied {
                        run: *run,
                        standing,
                    })
                    .ok_or(SnapshotError::OutOfRange("beacon_told_standing"))
            })
            .collect()
    }

    /// When each unit left and its last report (M7's `sense1b2`), refused
    /// where no run could have written it: rows not ascending by unit or past
    /// their room, a unit id the unit table never gave, a seat the match has not
    /// got, a kind that is no unit's or a commander's, a byte that is no flag,
    /// a tick not yet played or a last report before the unit left, a row that
    /// does not agree with the unit table, which holds every unit not lost,
    /// living, of the row's seat and kind, and no lost one living, and, in a
    /// Push whose first tick is played, a living unit other than a commander
    /// with no row. Outside a Push a unit may have none: one a host fielded
    /// since the last is given its row as the next opens.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`], [`SnapshotError::OutOfRange`] and
    /// [`SnapshotError::OverReportRoom`].
    fn restore_last_reports(
        &self,
        world: &World,
        seat_count: u32,
        units: &UnitTable,
    ) -> Result<crate::reports::LastReports, SnapshotError> {
        const WHAT: &str = "last_reports";
        let mut rows = Vec::with_capacity(self.last_reports.len());
        for (unit, seat, kind, left, reported, at, lost) in &self.last_reports {
            let lost = match lost {
                0 => false,
                1 => true,
                _ => return Err(SnapshotError::Ragged(WHAT)),
            };
            let fielded = crate::tables::UnitKind::from_id(*kind)
                .is_some_and(|kind| kind != crate::tables::UnitKind::Commander);
            let living = units
                .row_of(crate::tables::UnitId::new(*unit))
                .ok()
                .filter(|row| {
                    units
                        .hit_points()
                        .get(row.index())
                        .is_some_and(|hp| hp.is_alive())
                });
            let agrees = match living {
                Some(row) => {
                    !lost
                        && units.seats().get(row.index()) == Some(seat)
                        && units.kinds().get(row.index()) == Some(kind)
                }
                None => lost && given(units.ids(), *unit),
            };
            if !fielded || !agrees || left > reported || *reported > self.tick {
                return Err(SnapshotError::OutOfRange(WHAT));
            }
            rows.push(crate::reports::LastReport {
                unit: *unit,
                seat: *seat,
                kind: *kind,
                left: *left,
                reported: *reported,
                at: at.map(Fx::from_raw),
                lost,
            });
        }
        // The pass that ends each tick of a Push gives every living unit its
        // row, so a save that lacks one was not written by a run.
        let kept =
            self.match_phase == MatchPhase::Push.id() && self.tick > self.match_segment_started;
        let missing = |index: usize, id: &u32| {
            let living = units
                .hit_points()
                .get(index)
                .is_some_and(|hp| hp.is_alive());
            let seated = units
                .seats()
                .get(index)
                .is_some_and(|seat| SeatId::new(*seat).is_some());
            let commander =
                units.kinds().get(index) == Some(&crate::tables::UnitKind::Commander.id());
            living && seated && !commander && !rows.iter().any(|row| row.unit == *id)
        };
        if kept
            && units
                .ids()
                .iter()
                .enumerate()
                .any(|(index, id)| missing(index, id))
        {
            return Err(SnapshotError::OutOfRange(WHAT));
        }
        let mut table = crate::world::last_reports_of(seat_count, world.unit_limit());
        table.restore(rows).map_err(|refused| {
            use crate::reports::LastReportsRefused;
            match refused {
                // Every living row names a unit of the unit table, once, so
                // the rows of living units are within its ceiling.
                LastReportsRefused::Ragged | LastReportsRefused::OverRoom { .. } => {
                    SnapshotError::Ragged(WHAT)
                }
                LastReportsRefused::Unseated { .. } => SnapshotError::OutOfRange(WHAT),
                LastReportsRefused::OverLostRoom { seat, rows, room } => {
                    SnapshotError::OverReportRoom { seat, rows, room }
                }
            }
        })?;
        Ok(table)
    }

    /// The last report of each Stake that fell out of touch (M7's
    /// `sense1b2-marks`), refused where no run could have written it: rows not
    /// ascending by Stake or past their seat's room, a Stake id the beacon
    /// table never gave, one that stands, one still in the table under another
    /// seat, a seat the match has not got, or a last report not before the tick
    /// the save was made on, since the Stake fell on a later tick than it.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`], [`SnapshotError::OutOfRange`] and
    /// [`SnapshotError::OverFallenRoom`].
    fn restore_fallen_stakes(
        &self,
        seat_count: u32,
        beacons: &BeaconTable,
    ) -> Result<crate::reports::FallenStakes, SnapshotError> {
        const WHAT: &str = "fallen_stakes";
        let mut rows = Vec::with_capacity(self.fallen_stakes.len());
        for (beacon, seat, reported, at) in &self.fallen_stakes {
            let fell = match beacons.row_of(crate::tables::BeaconId::new(*beacon)) {
                // Its row is freed once its fall has settled, and until then
                // it is its seat's.
                Ok(row) => {
                    !beacons.stands(row.index()) && beacons.seats().get(row.index()) == Some(seat)
                }
                Err(_) => given(beacons.ids(), *beacon),
            };
            if !fell || *reported >= self.tick {
                return Err(SnapshotError::OutOfRange(WHAT));
            }
            rows.push(crate::reports::FallenStake {
                beacon: *beacon,
                seat: *seat,
                reported: *reported,
                at: at.map(Fx::from_raw),
            });
        }
        let mut table = crate::world::fallen_stakes_of(seat_count);
        table.restore(rows).map_err(|refused| {
            use crate::reports::FallenStakesRefused;
            match refused {
                FallenStakesRefused::Ragged => SnapshotError::Ragged(WHAT),
                FallenStakesRefused::Unseated { .. } => SnapshotError::OutOfRange(WHAT),
                FallenStakesRefused::OverRoom { seat, rows, room } => {
                    SnapshotError::OverFallenRoom { seat, rows, room }
                }
            }
        })?;
        Ok(table)
    }

    /// The seats that lost something unwarned (M7's `sense1d-pulse`), refused
    /// where no run could have written them: a seat out of the match, or one that
    /// holds the licence it would earn; and a loss of anything but a Stake or a
    /// licensed building that has fallen.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`].
    fn restore_unwarned(
        &self,
        (seats, licences): (&SeatTable, &crate::licence::LicenceTable),
        (beacons, structures): (&BeaconTable, &StructureTable),
    ) -> Result<Vec<crate::warning::UnwarnedRow>, SnapshotError> {
        use crate::knowledge::AssetId;
        const WHAT: &str = "unwarned";
        let stands = |id: AssetId| match id.tag() {
            AssetId::TAG_BEACON => beacons
                .row_of(crate::tables::BeaconId::new(id.index()))
                .is_ok_and(|row| beacons.stands(row.index())),
            _ => structures
                .row_of(crate::tables::StructureId::new(id.index()))
                .ok()
                .and_then(|row| structures.hit_points().get(row.index()))
                .is_some_and(|hp| hp.is_alive()),
        };
        let earns = |seat: u8| {
            let alive = seats
                .seats()
                .iter()
                .position(|held| *held == seat)
                .is_some_and(|index| seats.is_alive(index));
            let licence = pharmakos_proto::gp::v1::Licence::SensorSpire;
            alive && !licences.holds(SeatId::new(seat), licence)
        };
        self.unwarned
            .iter()
            .map(|&(seat, lost)| {
                let fallen = AssetId::new(lost);
                watched_seat(fallen, (beacons, structures), WHAT)?;
                if !earns(seat) || stands(fallen) {
                    return Err(SnapshotError::OutOfRange(WHAT));
                }
                Ok(crate::warning::UnwarnedRow { seat, lost })
            })
            .collect()
    }

    /// The warnings and the seats that lost something unwarned (M7's
    /// `sense1d-pulse`), refused where no run could have written them: a row of
    /// anything but a Stake or a licensed building and an enemy unit, each of an
    /// id its table has given; a tick not yet played; a unit found out of sight
    /// no later than it came, or no later than the last word before that; and
    /// what [`Self::restore_unwarned`] refuses.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`], [`SnapshotError::OutOfRange`] and
    /// [`SnapshotError::OverWarningRoom`].
    fn restore_warnings(
        &self,
        world: &World,
        (seats, licences): (&SeatTable, &crate::licence::LicenceTable),
        units: &UnitTable,
        (beacons, structures): (&BeaconTable, &StructureTable),
    ) -> Result<crate::warning::WarningTable, SnapshotError> {
        use crate::knowledge::AssetId;
        const WHAT: &str = "warnings";
        let mut rows = Vec::with_capacity(self.warnings.len());
        for (at, of, came, told, out, kept) in &self.warnings {
            let tick = |bit: u8, at: u32| {
                kept_tick(*kept, bit, at, self.tick).map_err(|()| SnapshotError::OutOfRange(WHAT))
            };
            let (told, out) = (tick(WARNED, *told)?, tick(OUT_OF_SIGHT, *out)?);
            let unit = AssetId::new(*of);
            let owner = watched_seat(AssetId::new(*at), (beacons, structures), WHAT)?;
            let raider = units
                .row_of(crate::tables::UnitId::new(unit.index()))
                .ok()
                .and_then(|row| units.seats().get(row.index()).copied());
            // It is found out of sight by a later pass than it came into it by,
            // and its last word was read no later than it last came.
            let in_order = out.is_none_or(|out| *came < out && told.is_none_or(|told| told < out));
            if unit.tag() != AssetId::TAG_UNIT
                || !given(units.ids(), unit.index())
                || (owner.is_some() && owner == raider)
                || *kept > WARNED | OUT_OF_SIGHT
                || *came > self.tick
                || !in_order
            {
                return Err(SnapshotError::OutOfRange(WHAT));
            }
            rows.push(crate::warning::WarningRow {
                watcher: *at,
                unit: *of,
                came: *came,
                told,
                out,
            });
        }
        let unwarned = self.restore_unwarned((seats, licences), (beacons, structures))?;
        let mut table = world.warnings_room();
        table.restore(rows, unwarned).map_err(|refused| {
            use crate::warning::WarningRefused;
            match refused {
                WarningRefused::Ragged => SnapshotError::Ragged(WHAT),
                WarningRefused::Unseated { .. } => SnapshotError::OutOfRange("unwarned"),
                WarningRefused::OverRoom { rows, room } => {
                    SnapshotError::OverWarningRoom { rows, room }
                }
            }
        })?;
        Ok(table)
    }

    /// When each standing Sensor Spire was finished (M7's `sense1d-pulse`),
    /// refused for a row of anything but a finished Sensor Spire that stands,
    /// for a tick not yet played, and, in a Push whose first tick is played,
    /// for a standing Spire with no row.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`].
    fn restore_pulses(
        &self,
        structures: &StructureTable,
    ) -> Result<crate::sensor_spire::PulseTable, SnapshotError> {
        use crate::sensor_spire::{PulseRow, PulseTable, stands};
        const WHAT: &str = "spires_finished";
        let timed = |id: u32| {
            structures
                .row_of(crate::tables::StructureId::new(id))
                .is_ok_and(|row| stands(structures, row.index()))
        };
        if self
            .spires_finished
            .iter()
            .any(|(id, finished)| !timed(*id) || *finished > self.tick)
        {
            return Err(SnapshotError::OutOfRange(WHAT));
        }
        let kept =
            self.match_phase == MatchPhase::Push.id() && self.tick > self.match_segment_started;
        let standing = (0..structures.ids().len())
            .filter(|at| stands(structures, *at))
            .count();
        if kept && standing != self.spires_finished.len() {
            return Err(SnapshotError::OutOfRange(WHAT));
        }
        let rows = self
            .spires_finished
            .iter()
            .map(|(structure, finished)| PulseRow {
                structure: *structure,
                finished: *finished,
            })
            .collect();
        let mut table = PulseTable::default();
        // Each row names a structure of its own, so there are no more of them
        // than the structure table has rows.
        table
            .restore(rows, crate::world::STRUCTURE_ROWS)
            .map_err(|_| SnapshotError::Ragged(WHAT))?;
        Ok(table)
    }

    /// The per-seat kill-credit counters, unpacked from their fixed stride.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError::Ragged`] when the packed columns are not
    /// exactly [`CREDIT_SLOTS`] entries per asset, or when the asset column is
    /// not strictly ascending.
    fn restore_credit(&self, world: &World) -> Result<CreditTable, SnapshotError> {
        let rows = self.credit_asset.len();
        let packed = rows.saturating_mul(CREDIT_SLOTS);
        if self.credit_seat.len() != packed || self.credit_damage.len() != packed {
            return Err(SnapshotError::Ragged("credit"));
        }
        let mut seats: Vec<[u8; CREDIT_SLOTS]> = Vec::with_capacity(rows);
        let mut damages: Vec<[i32; CREDIT_SLOTS]> = Vec::with_capacity(rows);
        for row in 0..rows {
            let from = row.saturating_mul(CREDIT_SLOTS);
            let to = from.saturating_add(CREDIT_SLOTS);
            let (Some(slot), Some(dealt)) = (
                self.credit_seat.get(from..to),
                self.credit_damage.get(from..to),
            ) else {
                return Err(SnapshotError::Ragged("credit"));
            };
            let mut seat = [SeatId::NEUTRAL.raw(); CREDIT_SLOTS];
            let mut damage = [0_i32; CREDIT_SLOTS];
            for at in 0..CREDIT_SLOTS {
                if let (Some(into), Some(value)) = (seat.get_mut(at), slot.get(at)) {
                    *into = *value;
                }
                if let (Some(into), Some(value)) = (damage.get_mut(at), dealt.get(at)) {
                    *into = *value;
                }
            }
            seats.push(seat);
            damages.push(damage);
        }
        let capacity = world.credit().capacity();
        let mut credit = CreditTable::with_capacity(capacity);
        if !credit.restore(capacity, self.credit_asset.clone(), seats, damages) {
            return Err(SnapshotError::Ragged("credit"));
        }
        Ok(credit)
    }

    /// A kin tag stands only where a run could have put one (M5's
    /// `study1k`): on a live row, since freeing a row clears its tag, and,
    /// for a unit, on a kind a fabricator makes, never on a commander. The
    /// lengths are the tables' own check, and each byte `0` or `1` is
    /// `flags`'.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`], naming the column.
    fn check_kin_tags(&self) -> Result<(), SnapshotError> {
        let commander = crate::tables::UnitKind::Commander.id();
        let units = self
            .unit_kin_tag
            .iter()
            .zip(self.unit_free.iter().zip(&self.unit_kind))
            .all(|(tag, (free, kind))| *tag == 0 || (*free == 0 && *kind != commander));
        if !units {
            return Err(SnapshotError::OutOfRange("unit_kin_tag"));
        }
        let beacons = self
            .beacon_kin_tag
            .iter()
            .zip(&self.beacon_free)
            .all(|(tag, free)| *tag == 0 || *free == 0);
        if !beacons {
            return Err(SnapshotError::OutOfRange("beacon_kin_tag"));
        }
        Ok(())
    }

    /// A strip stands only where a run could have put one (M6's `tamp0`): on
    /// a live structure row holding a finished gun that runs a rote, and, of
    /// the beacons, on a seat's core alone, whose gun is its own. The lengths
    /// are the tables' own check, and each byte `0` or `1` is `flags`'.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`], naming the column.
    fn check_stripped(&self) -> Result<(), SnapshotError> {
        let guns = self
            .structure_stripped
            .iter()
            .zip(self.structure_free.iter().zip(&self.structure_building))
            .zip(self.structure_kind.iter().zip(&self.structure_seat))
            .all(|((stripped, (free, building)), (kind, seat))| {
                *stripped == 0
                    || (*free == 0
                        && SeatId::new(*seat).is_some()
                        && *building == 0
                        && crate::tables::StructureKind::from_id(*kind)
                            .and_then(crate::rote::Machine::of_kind)
                            .is_some())
            });
        if !guns {
            return Err(SnapshotError::OutOfRange("structure_stripped"));
        }
        // A seat's core is its lowest beacon id (`crate::power::core_of`).
        let is_core = |seat: u8, id: u32| {
            self.beacon_seat
                .iter()
                .zip(&self.beacon_id)
                .all(|(other, other_id)| *other != seat || *other_id >= id)
        };
        let cores = self
            .beacon_stripped
            .iter()
            .zip(&self.beacon_free)
            .zip(self.beacon_seat.iter().zip(&self.beacon_id))
            .all(|((stripped, free), (seat, id))| {
                *stripped == 0 || (*free == 0 && is_core(*seat, *id))
            });
        if !cores {
            return Err(SnapshotError::OutOfRange("beacon_stripped"));
        }
        Ok(())
    }

    /// Doubt stands only where the sim can have put it (M6's `tamp1`): on a
    /// Stake that stands, since a fall takes its doubt with it, and no bench of a Stake in doubt holds loose proof,
    /// since the mark voids it and a Stake in doubt is offline, which gathers
    /// none. The lengths are the table's own check, and each byte `0` or `1`
    /// is `flags`'.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`], naming the column.
    fn check_doubt(&self) -> Result<(), SnapshotError> {
        let possible = self
            .beacon_in_doubt
            .iter()
            .zip(self.beacon_free.iter().zip(&self.beacon_hp))
            .zip(&self.beacon_id)
            .all(|((in_doubt, (free, hp)), id)| {
                *in_doubt == 0
                    || (*free == 0
                        && *hp > 0
                        && self
                            .study_bench
                            .iter()
                            .all(|(_, beacon, _, _, loose)| beacon != id || *loose == 0))
            });
        if possible {
            Ok(())
        } else {
            Err(SnapshotError::OutOfRange("beacon_in_doubt"))
        }
    }

    /// Every byte-coded column names a value this build defines (S2's #116
    /// reviews, C): a unit's kind and walk state, a structure's kind and a
    /// target's blueprint (a kind with a structure row, so never a wall; a
    /// blueprint may also be zero, on a row that names none), a
    /// beacon's mandate and priority, and a sighting's kind. The table
    /// restores check the columns they already know (a target's kind and
    /// description, a seam choice, a rotation, the flags, a visit's stage);
    /// these are the rest, refused here by column -- with every seat byte
    /// (a seat the file carries, or nobody where nobody is a value) and the
    /// interpreter's four flag bytes (`0` or `1`; the beacon, structure and
    /// route flags are `flags`' already). The beacon's seat is the beacon
    /// table's own check.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`], naming the column.
    fn check_codes(&self) -> Result<(), SnapshotError> {
        use crate::tables::{
            PRIORITY_HIGH, PRIORITY_LOW, PRIORITY_NORMAL, StructureKind, UnitKind,
        };
        let row_kind =
            |id: &u8| StructureKind::from_id(*id).is_some_and(|kind| kind != StructureKind::Wall);
        let checks: [(&'static str, bool); 8] = [
            (
                "unit_kind",
                self.unit_kind
                    .iter()
                    .all(|id| UnitKind::from_id(*id).is_some()),
            ),
            (
                "unit_walk_state",
                self.unit_walk_state
                    .iter()
                    .all(|id| crate::pathing::router::WalkState::from_id(*id).is_some()),
            ),
            ("structure_kind", self.structure_kind.iter().all(row_kind)),
            (
                "target_blueprint",
                // A Build target may name a wall (S2's `site`), which no
                // structure row is.
                self.target_blueprint
                    .iter()
                    .all(|id| *id == 0 || StructureKind::from_id(*id).is_some()),
            ),
            (
                "beacon_mandate",
                self.beacon_mandate
                    .iter()
                    .all(|id| crate::seams::MandateKind::from_id(*id).is_some()),
            ),
            (
                "beacon_priority",
                self.beacon_priority
                    .iter()
                    .all(|id| [PRIORITY_LOW, PRIORITY_NORMAL, PRIORITY_HIGH].contains(id)),
            ),
            (
                "sighting_kind",
                self.sighting_kind
                    .iter()
                    .all(|id| crate::knowledge::AssetKind::from_id(*id).is_some()),
            ),
            (
                // S3's `pred`: a structure's sighting names the kind of row it
                // saw, and a unit's its own kind (M7's `sense1b3`).
                "sighting_blueprint",
                self.sighting_blueprint.len() == self.sighting_kind.len()
                    && self
                        .sighting_blueprint
                        .iter()
                        .zip(&self.sighting_kind)
                        .all(|(blueprint, kind)| names_its_kind(*blueprint, *kind)),
            ),
        ];
        // A seat byte names a seat the file carries; a sighting's owner and a
        // credit slot may also name nobody (`SeatId::NEUTRAL`), and the seat
        // table's own ids are its rows' indices.
        let seats = self.seat_id.len();
        let a_seat = |id: &u8| usize::from(*id) < seats;
        let a_seat_or_nobody = |id: &u8| *id == SeatId::NEUTRAL.raw() || a_seat(id);
        let a_flag = |byte: &u8| *byte <= 1;
        let more: [(&'static str, bool); 11] = [
            (
                "seat_id",
                self.seat_id
                    .iter()
                    .enumerate()
                    .all(|(index, id)| usize::from(*id) == index),
            ),
            // A free row is nobody's (S2's plan, E1), and so is a ruin.
            ("unit_seat", self.unit_seat.iter().all(a_seat_or_nobody)),
            ("beacon_seat", self.beacon_seat.iter().all(a_seat_or_nobody)),
            (
                "structure_seat",
                self.structure_seat.iter().all(a_seat_or_nobody),
            ),
            ("sighting_seat", self.sighting_seat.iter().all(a_seat)),
            (
                "sighting_owner",
                self.sighting_owner.iter().all(a_seat_or_nobody),
            ),
            ("credit_seat", self.credit_seat.iter().all(a_seat_or_nobody)),
            ("plan_pinned", self.plan_pinned.iter().all(a_flag)),
            (
                "plan_reflex_armed",
                self.plan_reflex_armed.iter().all(a_flag),
            ),
            (
                "plan_reflex_active",
                self.plan_reflex_active.iter().all(a_flag),
            ),
            ("plan_resumed", self.plan_resumed.iter().all(a_flag)),
        ];
        match checks.into_iter().chain(more).find(|(_, ok)| !ok) {
            Some((column, _)) => Err(SnapshotError::OutOfRange(column)),
            None => Ok(()),
        }
    }

    /// Every row is a row this sim writes (S2's plan, E1), beside
    /// [`Snapshot::check_codes`], each refusal naming its column:
    ///
    /// * every id names its own row (`unit_id`, `beacon_id`, `structure_id`,
    ///   `wreck_id`), and a seat's ordinals are unique among the beacons it
    ///   holds (`beacon_ordinal`);
    /// * a free row is nobody's, with no hit points and no home, and a free
    ///   structure is no ruin (`unit_free`, `beacon_free`, `structure_free`,
    ///   `wreck_free`); a live unit or beacon belongs to a real seat
    ///   (`unit_seat`, `beacon_seat`);
    /// * a live structure is nobody's exactly when it is a ruin, exactly when
    ///   its ruined-at tick is set, and that tick is not after the snapshot's
    ///   (`structure_ruined_at`);
    /// * no commander's row is free (`unit_free`), and every seat that has
    ///   placed a beacon still holds its core, ordinal 0 (`beacon_free`);
    /// * the ruins fit the reserve, and the structure and wreck tables their
    ///   rooms (`structure_ruined_at`, `structure_id`, `wreck_id`);
    /// * each seat has lost no more beacons than it placed, and its placement
    ///   counter has a next value (`seat_beacons_lost`, `seat_placed`).
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`], naming the column.
    #[allow(
        clippy::too_many_lines,
        reason = "one check per rule of the row layout, every one before anything is written; split, the list would be spread over functions that each hold a piece of it"
    )]
    fn check_rows(&self) -> Result<(), SnapshotError> {
        use crate::tables::{NOT_RUINED, UnitKind, ids_name_their_rows};
        let refuse = |column: &'static str| Err(SnapshotError::OutOfRange(column));
        let nobody = SeatId::NEUTRAL.raw();
        let none = BeaconId::NONE.raw();
        let seats = self.seat_id.len();
        let a_seat = |seat: u8| usize::from(seat) < seats;
        for (column, ids) in [
            ("unit_id", &self.unit_id),
            ("beacon_id", &self.beacon_id),
            ("structure_id", &self.structure_id),
            ("wreck_id", &self.wreck_id),
        ] {
            if !ids_name_their_rows(ids) {
                return refuse(column);
            }
        }
        let mut held: std::collections::BTreeSet<(u8, u32)> = std::collections::BTreeSet::new();
        for ((seat, ordinal), free) in self
            .beacon_seat
            .iter()
            .zip(&self.beacon_ordinal)
            .zip(&self.beacon_free)
        {
            if *free == 0 && !held.insert((*seat, *ordinal)) {
                return refuse("beacon_ordinal");
            }
        }
        // Units: a free row is nobody's, with no hit points and no home; a
        // live one is a real seat's; a commander's row is never free.
        for ((((seat, hp), home), kind), free) in self
            .unit_seat
            .iter()
            .zip(&self.unit_hp)
            .zip(&self.unit_home)
            .zip(&self.unit_kind)
            .zip(&self.unit_free)
        {
            if *free != 0 {
                if *kind == UnitKind::Commander.id() {
                    return refuse("unit_free");
                }
                if *seat != nobody || *hp != 0 || *home != none {
                    return refuse("unit_free");
                }
            } else if !a_seat(*seat) {
                return refuse("unit_seat");
            }
        }
        for ((seat, hp), free) in self
            .beacon_seat
            .iter()
            .zip(&self.beacon_hp)
            .zip(&self.beacon_free)
        {
            if *free != 0 {
                if *seat != nobody || *hp != 0 {
                    return refuse("beacon_free");
                }
            } else if !a_seat(*seat) {
                return refuse("beacon_seat");
            }
        }
        // Every seat that has placed a beacon still holds its core.
        for (index, placed) in self.seat_placed.iter().enumerate() {
            let Ok(seat) = u8::try_from(index) else {
                return refuse("seat_placed");
            };
            if *placed > 0 && !held.contains(&(seat, 0)) {
                return refuse("beacon_free");
            }
        }
        let mut ruins: u32 = 0;
        for ((((seat, hp), home), ruined), free) in self
            .structure_seat
            .iter()
            .zip(&self.structure_hp)
            .zip(&self.structure_home)
            .zip(&self.structure_ruined_at)
            .zip(&self.structure_free)
        {
            if *free != 0 {
                if *seat != nobody || *hp != 0 || *home != none || *ruined != NOT_RUINED {
                    return refuse("structure_free");
                }
                continue;
            }
            let ruin = *seat == nobody;
            if ruin != (*ruined != NOT_RUINED) || (ruin && *ruined > self.tick) {
                return refuse("structure_ruined_at");
            }
            if ruin {
                ruins = ruins.saturating_add(1);
            } else if !a_seat(*seat) {
                return refuse("structure_seat");
            }
        }
        if ruins > crate::world::RUIN_RESERVE {
            return refuse("structure_ruined_at");
        }
        if self.structure_id.len() > crate::math::index::row(crate::world::STRUCTURE_ROWS) {
            return refuse("structure_id");
        }
        for (salvage, free) in self.wreck_salvage.iter().zip(&self.wreck_free) {
            if *free != 0 && *salvage != 0 {
                return refuse("wreck_free");
            }
        }
        for (placed, lost) in self.seat_placed.iter().zip(&self.seat_beacons_lost) {
            if *placed == u32::MAX {
                return refuse("seat_placed");
            }
            if lost > placed {
                return refuse("seat_beacons_lost");
            }
        }
        Ok(())
    }

    /// The match state, refused at the door when its phase or end reason is
    /// not one this build defines or its settings are ones a lobby refuses.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError::MatchState`] for a phase or an end reason this
    /// build does not define, and [`SnapshotError::Settings`] for settings a
    /// lobby would be refused ([`crate::runner::MatchState::from_parts`]):
    /// neither is normalised.
    fn restore_match(&self) -> Result<MatchState, SnapshotError> {
        MatchState::from_parts(MatchParts {
            phase: self.match_phase,
            round: self.match_round,
            round_limit: self.match_round_limit,
            segment_lengths_ms: self.match_segment_lengths_ms.clone(),
            segment_started: self.match_segment_started,
            segment_length_ms: self.match_segment_length_ms,
            coming_segment_ms: self.coming_segment_ms,
            end_reason: self.match_end_reason,
            winner: self.match_winner,
            ended_at: self.match_ended_at,
            first_round: self.match_first_round,
        })
        .map_err(|refused| match refused {
            crate::runner::PartsRefused::Structure => SnapshotError::MatchState {
                phase: self.match_phase,
                end_reason: self.match_end_reason,
            },
            crate::runner::PartsRefused::Settings(error) => SnapshotError::Settings(error),
        })
    }

    /// The interpreter's columns, as the state module's own shape.
    ///
    /// Checked by `PlanParts::is_consistent` at the call site above, before
    /// anything is written, so a ragged plan column is refused with
    /// [`SnapshotError::Ragged`] like every other ragged table rather than
    /// through the restore's generic failure.
    fn restore_plan(&self) -> crate::interpreter::PlanParts {
        crate::interpreter::PlanParts {
            cursor: self.plan_cursor.clone(),
            reached: self.plan_reached.clone(),
            stage: self.plan_stage.clone(),
            started: self.plan_started.clone(),
            deadline: self.plan_deadline.clone(),
            rule: self.plan_rule.clone(),
            rule_step: self.plan_rule_step.clone(),
            pinned: self.plan_pinned.clone(),
            pinned_beacon: self.plan_pinned_beacon.clone(),
            pinned_at: self.plan_pinned_at.clone(),
            visit_beacon: self.plan_visit_beacon.clone(),
            visit_row: self.plan_visit_row.clone(),
            visit_due: self.plan_visit_due.clone(),
            reflex_armed: self.plan_reflex_armed.clone(),
            reflex_active: self.plan_reflex_active.clone(),
            last_damage: self.plan_last_damage.clone(),
            last_hp: self.plan_last_hp.clone(),
            fallback_leg: self.plan_fallback_leg.clone(),
            rule_count: self.plan_rule_count.clone(),
            fires: self.plan_fires.clone(),
            ready: self.plan_ready.clone(),
            bound_feature: self.plan_bound_feature.clone(),
            binding_count: self.plan_binding_count.clone(),
            binding_feature: self.plan_binding_feature.clone(),
            binding_at: self.plan_binding_at.clone(),
            resumed: self.plan_resumed.clone(),
            restart_beacon: self.plan_restart_beacon.clone(),
            restart_rule: self.plan_restart_rule.clone(),
            restart_at: self.plan_restart_at.clone(),
            restart_row: self.plan_restart_row.clone(),
        }
    }

    /// The router's columns, checked against each other before anything is
    /// written.
    ///
    /// Split out of [`Snapshot::restore_into`] for the reason every other check
    /// there is: a restore either applies in full or changes nothing, so every
    /// raggedness check has to run before the first assignment.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError::Ragged`] when the per-unit columns disagree in
    /// length, or when the packed routes are not exactly as long as the lengths
    /// say, and [`SnapshotError::RouteDigest`] when a carried digest is not the
    /// digest of the nodes beside it — the claim in
    /// [`crate::world::World::encode`]'s docs, that a restore producing a
    /// different route shows up as a moved digest, is only true because it is
    /// checked here (the chunk store's digests get the same argument and the
    /// same check).
    fn restore_router(&self) -> Result<RestoredRouter, SnapshotError> {
        let walkers = self.unit_id.len();
        if self.unit_walk_state.len() != walkers
            || self.unit_accumulator.len() != walkers
            || self.unit_route_len.len() != walkers
            || self.unit_route_cursor.len() != walkers
            || self.unit_route_hash.len() != walkers
            || self.unit_route_partial.len() != walkers
        {
            return Err(SnapshotError::Ragged("router"));
        }
        let mut packed: usize = 0;
        for len in &self.unit_route_len {
            packed = packed.saturating_add(crate::math::index::row(*len));
        }
        if packed != self.route_nodes.len() {
            return Err(SnapshotError::Ragged("route_nodes"));
        }
        if let Some(unit) = first_route_digest_mismatch(
            &self.unit_route_len,
            &self.unit_route_hash,
            &self.route_nodes,
        ) {
            return Err(SnapshotError::RouteDigest { unit });
        }
        Ok(RestoredRouter {
            state: self.unit_walk_state.clone(),
            accumulator: self.unit_accumulator.clone(),
            route_len: self.unit_route_len.clone(),
            route_cursor: self.unit_route_cursor.clone(),
            route_hash: self.unit_route_hash.clone(),
            route_partial: flags(&self.unit_route_partial, "unit_route_partial")?,
            nodes: self.route_nodes.clone(),
            cursor: self.repath_cursor,
        })
    }

    /// Rebuild the chunk store: the pristine layer from the seed, then the
    /// chunks an edit changed, then the digest column checked against both.
    /// The map's **feature table** comes back with the pristine layer: it is a
    /// pure function of the same three inputs and is regenerated, never
    /// carried (`crate::features`); and so do the columns the seats' grounds
    /// start as (`crate::ground`), read before any edit is laid over them.
    ///
    /// Separate from [`Snapshot::restore_into`] because it is the half of a
    /// restore that is about the *map* rather than about the tables, and
    /// because a restore is the one place the digests — hashed state — are
    /// taken on a file's word unless somebody checks them.
    fn restore_store(
        &self,
        world: &World,
        seat_count: u32,
    ) -> Result<RestoredStore, SnapshotError> {
        if self.modified_chunk.len().saturating_mul(CHUNK_VOXELS) != self.modified_chunk_bytes.len()
        {
            return Err(SnapshotError::Ragged("modified_chunk"));
        }
        let generated = mapgen::generate(self.match_seed, world.rules(), seat_count)
            .map_err(SnapshotError::Map)?;
        let features = generated.features;
        let bore = generated.bore;
        let surface = generated.surface;
        let mut voxels = generated.voxels;
        let grid = crate::world::ground_grid_of(world.rules())
            .ok_or(SnapshotError::OutOfRange("ground"))?;
        let made = crate::world::made_columns(grid, &voxels, &surface, &features);
        for (slot, chunk) in self.modified_chunk.iter().enumerate() {
            let from = slot.saturating_mul(CHUNK_VOXELS);
            let to = from.saturating_add(CHUNK_VOXELS);
            let Some(bytes) = self.modified_chunk_bytes.get(from..to) else {
                return Err(SnapshotError::Ragged("modified_chunk_bytes"));
            };
            if !voxels.restore_chunk(*chunk, bytes) {
                return Err(SnapshotError::Ragged("modified_chunk"));
            }
        }

        // The digests are hashed state, so a file whose digest column does not
        // describe the store just rebuilt is refused rather than loaded (see the
        // module docs: the claim there is only true if it is checked here). The
        // cost is one pass of xxh3 over 9.4 MB at a restore, a fraction of
        // regenerating the map above, and it is never paid inside a tick.
        if self.chunk_digest.len() != crate::math::index::row(voxels.chunk_count()) {
            return Err(SnapshotError::Ragged("chunk_digest"));
        }
        let mut chunks = ChunkDigests::new(0);
        chunks.restore(self.chunk_digest.clone());
        let mut chunk: u32 = 0;
        while chunk < voxels.chunk_count() {
            let Some(bytes) = voxels.chunk_bytes(chunk) else {
                return Err(SnapshotError::Ragged("chunk_digest"));
            };
            if chunks.get(chunk) != Some(digest(bytes.as_slice())) {
                return Err(SnapshotError::ChunkDigest { chunk });
            }
            chunk = chunk.saturating_add(1);
        }
        Ok(RestoredStore {
            voxels,
            chunks,
            features,
            bore,
            generated: surface,
            made,
        })
    }

    /// Each beacon's Build settings and paid work (S2's `site`), the five
    /// columns walked together.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] when they disagree in length, or hold a
    /// threshold past 100, a flag that is not 0 or 1, a terraform id this
    /// build does not name, or a negative fund.
    fn sites(&self) -> Result<Vec<crate::site::BeaconSite>, SnapshotError> {
        let n = self.beacon_repair_threshold.len();
        if self.beacon_rebuild.len() != n
            || self.beacon_terraform.len() != n
            || self.beacon_repair_fund.len() != n
            || self.beacon_build_fund.len() != n
        {
            return Err(SnapshotError::Ragged("beacon_repair_threshold"));
        }
        let rebuild = flags(&self.beacon_rebuild, "beacon_rebuild")?;
        let mut out = Vec::with_capacity(n);
        let rows = self
            .beacon_repair_threshold
            .iter()
            .zip(rebuild)
            .zip(self.beacon_terraform.iter())
            .zip(
                self.beacon_repair_fund
                    .iter()
                    .zip(self.beacon_build_fund.iter()),
            );
        for (((threshold, rebuild_destroyed), terraform), (repair, build)) in rows {
            let terraform = crate::site::Terraform::from_id(*terraform)
                .ok_or(SnapshotError::Ragged("beacon_terraform"))?;
            if *threshold > 100 {
                return Err(SnapshotError::Ragged("beacon_repair_threshold"));
            }
            if *repair < 0 || *build < 0 {
                return Err(SnapshotError::Ragged("beacon_repair_fund"));
            }
            out.push(crate::site::BeaconSite {
                settings: crate::site::BuildSettings {
                    repair_threshold_pct: *threshold,
                    rebuild_destroyed,
                    terraform,
                },
                repair_fund: Money::new(*repair),
                build_fund: Money::new(*build),
            });
        }
        Ok(out)
    }

    /// The shells in flight (S2's plan, E13), checked before anything is
    /// written: the columns are one length, every seat byte names a seat of
    /// the file, every weapon byte one this build arms, no shell has landed
    /// already, and the table fits the receiving world's room.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] for columns of different lengths or a table
    /// past the room, and [`SnapshotError::OutOfRange`] naming a column whose
    /// value describes no shell this sim fires.
    fn restore_shells(&self, world: &World) -> Result<ShellTable, SnapshotError> {
        let aims = points_from_axes(&self.shell_aim).ok_or(SnapshotError::Ragged("shell_aim"))?;
        let seats = self.seat_id.len();
        if self
            .shell_seat
            .iter()
            .any(|seat| usize::from(*seat) >= seats)
        {
            return Err(SnapshotError::OutOfRange("shell_seat"));
        }
        // Every weapon byte names an indirect weapon this build arms, and
        // every shell lands after the snapshot's tick and no later than that
        // weapon's longest flight from it.
        for (id, lands) in self.shell_weapon.iter().zip(&self.shell_lands_at) {
            let flight = crate::tables::Armament::from_id(*id)
                .and_then(|armament| world.weapon_of(armament))
                .and_then(crate::arms::WeaponRow::longest_flight_ticks)
                .ok_or(SnapshotError::OutOfRange("shell_weapon"))?;
            if *lands <= self.tick || *lands > self.tick.saturating_add(flight) {
                return Err(SnapshotError::OutOfRange("shell_lands_at"));
            }
        }
        // Every firer is a unit, a structure or a beacon.
        if self.shell_firer.iter().any(|firer| {
            !matches!(
                crate::knowledge::AssetId::new(*firer).tag(),
                crate::knowledge::AssetId::TAG_UNIT
                    | crate::knowledge::AssetId::TAG_STRUCTURE
                    | crate::knowledge::AssetId::TAG_BEACON
            )
        }) {
            return Err(SnapshotError::OutOfRange("shell_firer"));
        }
        let mut shells = ShellTable::with_room(world.shells().room());
        let launches =
            points_from_axes(&self.shell_launch).ok_or(SnapshotError::Ragged("shell_launch"))?;
        if !shells.restore(
            aims,
            self.shell_lands_at.clone(),
            (launches, self.shell_fired_at.clone()),
            self.shell_seat.clone(),
            self.shell_firer.clone(),
            self.shell_weapon.clone(),
        ) {
            return Err(SnapshotError::Ragged("shell"));
        }
        Ok(shells)
    }
}

impl Snapshot {
    /// The Defend table (S2's `dfnd`), checked before anything is written:
    /// the columns are one length, every row names a live beacon of the file
    /// on the Defend writ, ascending, every pursue byte is one this build
    /// names, every engagement percentage is at most 100, every quarry is a
    /// unit's id, every leg is a point of the picket's ring, and the protect
    /// list is grouped by a defending beacon that has a row and names live
    /// beacons.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] for columns of different lengths or an
    /// out-of-order table, and [`SnapshotError::OutOfRange`] naming a column
    /// whose value describes no Defend beacon this sim holds.
    fn restore_defend(
        &self,
        beacons: &BeaconTable,
    ) -> Result<crate::tables::DefendTable, SnapshotError> {
        use crate::tables::{DefendRow, DefendSettings, Pursue};
        let n = self.defend_beacon.len();
        if self.defend_engagement.len() != n
            || self.defend_pursue.len() != n
            || self.defend_pickets.len() != n
            || self.defend_escort.len() != n
            || self.defend_looks.len() != n
            || self.defend_quarry.len() != n
            || self.defend_leg.len() != n
            || self.defend_protect_by.len() != self.defend_protect_of.len()
        {
            return Err(SnapshotError::Ragged("defend"));
        }
        let live_on = |raw: u32, defend: bool| -> bool {
            beacons.row_of(BeaconId::new(raw)).is_ok_and(|row| {
                let alive = beacons
                    .hit_points()
                    .get(row.index())
                    .is_some_and(|hp| hp.is_alive());
                let writ = beacons.mandates().get(row.index()).copied()
                    == Some(crate::seams::MandateKind::Defend.id());
                alive && (writ || !defend)
            })
        };
        let mut rows: Vec<DefendRow> = Vec::with_capacity(n);
        let columns = self
            .defend_beacon
            .iter()
            .zip(&self.defend_engagement)
            .zip(&self.defend_pursue)
            .zip(&self.defend_pickets)
            .zip(self.defend_escort.iter().zip(&self.defend_looks))
            .zip(&self.defend_quarry)
            .zip(&self.defend_leg);
        for ((((((beacon, engagement), pursue), pickets), (escort, looks)), quarry), leg) in columns
        {
            if !live_on(*beacon, true) {
                return Err(SnapshotError::OutOfRange("defend_beacon"));
            }
            if *engagement > 100 {
                return Err(SnapshotError::OutOfRange("defend_engagement"));
            }
            let pursue =
                Pursue::from_id(*pursue).ok_or(SnapshotError::OutOfRange("defend_pursue"))?;
            let escort = match escort {
                0 => false,
                1 => true,
                _ => return Err(SnapshotError::OutOfRange("defend_escort")),
            };
            let looks = match looks {
                0 => false,
                1 => true,
                _ => return Err(SnapshotError::OutOfRange("defend_looks")),
            };
            if *quarry != crate::tables::NO_QUARRY
                && crate::knowledge::AssetId::new(*quarry).tag()
                    != crate::knowledge::AssetId::TAG_UNIT
            {
                return Err(SnapshotError::OutOfRange("defend_quarry"));
            }
            if *leg >= crate::defend::PICKET_LEGS {
                return Err(SnapshotError::OutOfRange("defend_leg"));
            }
            rows.push(DefendRow {
                beacon: BeaconId::new(*beacon),
                settings: DefendSettings {
                    engagement_pct: *engagement,
                    pursue,
                    pickets: *pickets,
                    escort,
                    looks,
                },
                quarry: *quarry,
                leg: *leg,
            });
        }
        let protected: Vec<(BeaconId, BeaconId)> = self
            .defend_protect_by
            .iter()
            .zip(&self.defend_protect_of)
            .map(|(by, of)| (BeaconId::new(*by), BeaconId::new(*of)))
            .collect();
        defend_cross_checks(beacons, &rows, &protected)?;
        let mut table = crate::tables::DefendTable::with_room(beacons.len());
        if !table.restore(rows, protected) {
            return Err(SnapshotError::Ragged("defend"));
        }
        Ok(table)
    }

    /// The planted charges are ones a run plants (lane `simroom`): at most the
    /// charge table's room, one a beacon row (`beacon_limit`, which
    /// `World::reserve_table_rooms` gives the table and a plant never passes),
    /// each firing after the save's tick and no later than one fuse after it,
    /// as every save of a Push holds them (`tests/charge_room.rs`'s
    /// `a_save_at_every_tick_around_a_plant_and_a_firing_restores`). Checked
    /// before anything is written.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::ChargesOverRoom`] and
    /// [`SnapshotError::ChargeOutOfPlay`].
    fn check_charges(
        &self,
        rules: &crate::rules::RulesTable,
        beacon_limit: u32,
    ) -> Result<(), SnapshotError> {
        let fires = &self.attack.charge_fires;
        // E7: rule: a column past `u32` rows is past every room, and is refused just below
        let charges = u32::try_from(fires.len()).unwrap_or(u32::MAX);
        if charges > beacon_limit {
            return Err(SnapshotError::ChargesOverRoom {
                charges,
                room: beacon_limit,
            });
        }
        let fuse = rules.attack().charge_fuse.to_ticks_ceil();
        for fires_at in fires {
            // A save so late that a fuse after it passes `u32` admits every
            // later tick: no `u32` lies beyond the window.
            let too_late = self
                .tick
                .checked_add(fuse)
                .is_some_and(|latest| *fires_at > latest);
            if *fires_at <= self.tick || too_late {
                return Err(SnapshotError::ChargeOutOfPlay {
                    fires_at: *fires_at,
                    tick: self.tick,
                    fuse,
                });
            }
        }
        Ok(())
    }

    /// The Attack table (S2's `atk`), checked before anything is written
    /// ([`crate::attack::AttackColumns::restore`]): every row names a live
    /// beacon of the file on the Attack writ, and every such beacon holds one.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`] naming the column a check refuses.
    fn restore_attack(
        &self,
        beacons: &BeaconTable,
        rules: &crate::rules::RulesTable,
    ) -> Result<crate::attack::AttackTable, SnapshotError> {
        let writ = crate::seams::MandateKind::Attack.id();
        let live_on = |raw: u32| {
            beacons.row_of(BeaconId::new(raw)).is_ok_and(|row| {
                beacons
                    .hit_points()
                    .get(row.index())
                    .is_some_and(|hp| hp.is_alive())
                    && beacons.mandates().get(row.index()).copied() == Some(writ)
            })
        };
        let attack_beacons: Vec<u32> = beacons
            .ids()
            .iter()
            .zip(beacons.mandates())
            .zip(beacons.hit_points())
            .filter(|((_, mandate), hp)| **mandate == writ && hp.is_alive())
            .map(|((id, _), _)| *id)
            .collect();
        let mut ascending = attack_beacons;
        ascending.sort_unstable();
        let mut table = self
            .attack
            .restore(live_on, &ascending, self.seat_id.len())
            .map_err(SnapshotError::OutOfRange)?;
        self.raid
            .restore(&mut table, self.tick, rules.map_last_voxel())
            .map_err(SnapshotError::OutOfRange)?;
        self.forces
            .restore(&mut table, self.tick, rules.map_last_voxel())
            .map_err(SnapshotError::OutOfRange)?;
        Ok(table)
    }

    /// The rote table (S4's slice 1, version 18), checked before anything is
    /// written: the columns are one length, every row's beacon has a live
    /// row, every reading and action is one this build defines, every shot's
    /// check fits its machine's gun, and the rows are the ones a writer makes
    /// ([`crate::rote::RoteTable::restore`]).
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`].
    fn restore_rotes(
        &self,
        beacons: &BeaconTable,
        beacon_limit: u32,
        rules: &crate::rules::RulesTable,
    ) -> Result<crate::rote::RoteTable, SnapshotError> {
        let n = self.rote_beacon.len();
        if self.rote_kind.len() != n || self.rote_reading.len() != n || self.rote_act.len() != n {
            return Err(SnapshotError::Ragged("rote"));
        }
        let mut rows = Vec::with_capacity(n);
        for (((beacon, kind), reading), act) in self
            .rote_beacon
            .iter()
            .zip(&self.rote_kind)
            .zip(&self.rote_reading)
            .zip(&self.rote_act)
        {
            // A rote goes with its beacon: none is stored at a beacon with no
            // live row.
            let beacon = BeaconId::new(*beacon);
            let live = beacons.row_of(beacon).is_ok_and(|row| {
                beacons
                    .hit_points()
                    .get(row.index())
                    .is_some_and(|hp| hp.is_alive())
            });
            if !live {
                return Err(SnapshotError::OutOfRange("rote_beacon"));
            }
            let when = crate::rote::Reading::from_id(*reading)
                .ok_or(SnapshotError::OutOfRange("rote_reading"))?;
            let act =
                crate::rote::Act::from_id(*act).ok_or(SnapshotError::OutOfRange("rote_act"))?;
            // M5: a shot held to a check its gun does not fit, which no
            // install stores (`E0525`).
            if let crate::rote::Act::Fire(shot) = act {
                let fits = crate::rote::Machine::from_id(*kind)
                    .is_some_and(|machine| shot.fits(machine, rules));
                if !fits {
                    return Err(SnapshotError::OutOfRange("rote_act"));
                }
            }
            let card = crate::rote::Card { when, act };
            // M6: a card that marks what the network marked, or fires at an
            // unconfirmed contact, which no install stores (`E0531`); M7: nor
            // one that does more than mark a structure in sight (`E0532`).
            if card.misuses_a_mark() || card.acts_on_a_structure() {
                return Err(SnapshotError::OutOfRange("rote_act"));
            }
            rows.push(crate::rote::RoteRow {
                beacon,
                kind: *kind,
                card,
            });
        }
        let mut table = crate::rote::RoteTable::with_room(crate::math::index::row(beacon_limit));
        if !table.restore(&rows) {
            return Err(SnapshotError::Ragged("rote"));
        }
        Ok(table)
    }

    /// Each beacon's pressed record (S4's slice 2, version 20): one a row,
    /// and none on a freed row, which no run writes (a row is cleared when it
    /// is freed).
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`].
    fn pressed_records(&self) -> Result<Vec<u8>, SnapshotError> {
        if self.beacon_pressed.len() != self.beacon_free.len() {
            return Err(SnapshotError::Ragged("beacon_pressed"));
        }
        let on_a_free_row = self
            .beacon_pressed
            .iter()
            .zip(&self.beacon_free)
            .any(|(record, free)| *record != 0 && *free != 0);
        if on_a_free_row {
            return Err(SnapshotError::OutOfRange("beacon_pressed"));
        }
        Ok(self.beacon_pressed.clone())
    }

    /// The holdfast table (S4's slice 2, version 20), checked before anything
    /// is written: one entered mark a seat, and challenges and skips in the
    /// order and within the room a writer keeps
    /// ([`crate::holdfast::HoldfastTable::restore`]). A challenge or a skip
    /// whose Sentry or contact has gone is dropped by the next tick's
    /// challenge pass as the unbroken run's would be, so it is not refused
    /// here.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`].
    /// Every named cable (S4's slice 3).
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] for columns of unequal length, and
    /// [`SnapshotError::OutOfRange`] for what no run writes: a seat past the
    /// match's, an end that is not a live beacon of the cable's seat, two
    /// ends out of order or the same, the same cable twice, a seat over its
    /// room, or a bit this build does not define.
    fn restore_cables(
        &self,
        beacons: &crate::tables::BeaconTable,
        seat_count: u32,
        voxels: &crate::voxels::VoxelStore,
    ) -> Result<Vec<crate::cable::Cable>, SnapshotError> {
        let n = self.cable_seat.len();
        if self.cable_near.len() != n || self.cable_far.len() != n || self.cable_bits.len() != n {
            return Err(SnapshotError::Ragged("cable"));
        }
        let room = crate::world::seat_cable_room_of(seat_count);
        let mut rows: Vec<crate::cable::Cable> = Vec::with_capacity(n);
        for (((seat, near), far), bits) in self
            .cable_seat
            .iter()
            .zip(&self.cable_near)
            .zip(&self.cable_far)
            .zip(&self.cable_bits)
        {
            let ends = [BeaconId::new(*near), BeaconId::new(*far)];
            // Both ends stand: a fallen Stake's cables are forgotten on the
            // tick it falls (decisions-log item 275), so no run saves one.
            let stands = |end: BeaconId| {
                beacons.row_of(end).is_ok_and(|row| {
                    beacons.seats().get(row.index()) == Some(seat) && beacons.stands(row.index())
                })
            };
            let held = rows.iter().filter(|row| row.seat == *seat).count();
            if u32::from(*seat) >= seat_count
                || near >= far
                || !stands(ends[0])
                || !stands(ends[1])
                || *bits > 3
                // Whole when last reported, but never whole: no run writes it.
                || *bits == 1
                || rows.iter().any(|row| row.seat == *seat && row.ends == ends)
                || u32::try_from(held).ok().is_none_or(|held| held >= room)
            {
                return Err(SnapshotError::OutOfRange("cable"));
            }
            // What was last reported is what the voxels say at a tick's
            // boundary, which is where every save is taken: a file whose
            // bit disagrees with its own voxels is refused, never corrected.
            let column = |end: BeaconId| {
                let row = beacons.row_of(end).ok()?.index();
                beacons
                    .positions()
                    .get(row)
                    .map(|at| crate::targeting::column_of(*at))
            };
            let (Some(near), Some(far)) = (column(ends[0]), column(ends[1])) else {
                return Err(SnapshotError::OutOfRange("cable"));
            };
            let whole = crate::cable::first_gap(voxels, SeatId::new(*seat), near, far).is_none();
            if whole != (bits & 1 != 0) {
                return Err(SnapshotError::OutOfRange("cable"));
            }
            rows.push(crate::cable::Cable {
                seat: *seat,
                ends,
                reported_whole: bits & 1 != 0,
                ever_whole: bits & 2 != 0,
            });
        }
        Ok(rows)
    }

    /// The study table's rows (M5), each seat of the match's.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`] for what no run writes: a Stake, bench
    /// or line of a seat past the match's (`study`); a Stake or bench at a
    /// live beacon of another seat (`study_beacon`); a run longer than the
    /// file's ticks (`study_run`); a line whose steps are not exactly the
    /// licences its seat holds of it, in order (`study_step`); or a shell in
    /// flight fired after the file's tick or landed before it
    /// (`study_pending`). The table's own checks (order, lines, flags, steps,
    /// a finished line's proof and rooms) run where the world restores it.
    fn restore_study(
        &self,
        seat_count: u32,
        beacons: &crate::tables::BeaconTable,
        licences: &crate::licence::LicenceTable,
    ) -> Result<crate::study::StudyParts, SnapshotError> {
        self.check_study(seat_count, beacons, licences)?;
        Ok(crate::study::StudyParts {
            houses: self
                .study_house
                .iter()
                .map(|(structure, line)| crate::study::HouseRow {
                    structure: *structure,
                    line: *line,
                })
                .collect(),
            stakes: self
                .study_stake
                .iter()
                .map(|(seat, beacon, run, flags)| crate::study::StakeRow {
                    seat: *seat,
                    beacon: *beacon,
                    run: *run,
                    flags: *flags,
                })
                .collect(),
            benches: self
                .study_bench
                .iter()
                .map(|(seat, beacon, line, kept, loose)| crate::study::BenchRow {
                    seat: *seat,
                    beacon: *beacon,
                    line: *line,
                    kept: *kept,
                    loose: *loose,
                })
                .collect(),
            lines: self
                .study_line
                .iter()
                .map(
                    |(seat, line, step, banked, entered)| crate::study::LineRow {
                        seat: *seat,
                        line: *line,
                        step: *step,
                        banked: *banked,
                        entered: *entered,
                    },
                )
                .collect(),
            credits: self
                .study_credit
                .iter()
                .map(|(machine, stranger)| crate::study::CreditRow {
                    machine: *machine,
                    stranger: *stranger,
                })
                .collect(),
            pending: self
                .study_pending
                .iter()
                .map(
                    |(lands_at, firer, fired_at, stranger, beacon)| crate::study::PendingRow {
                        lands_at: *lands_at,
                        firer: *firer,
                        fired_at: *fired_at,
                        stranger: *stranger,
                        beacon: *beacon,
                    },
                )
                .collect(),
        })
    }

    /// The study rows' agreement with the rest of the file
    /// ([`Snapshot::restore_study`]'s errors).
    fn check_study(
        &self,
        seat_count: u32,
        beacons: &crate::tables::BeaconTable,
        licences: &crate::licence::LicenceTable,
    ) -> Result<(), SnapshotError> {
        let seat_ok = |seat: u8| u32::from(seat) < seat_count;
        if !self.study_stake.iter().all(|row| seat_ok(row.0))
            || !self.study_bench.iter().all(|row| seat_ok(row.0))
            || !self.study_line.iter().all(|row| seat_ok(row.0))
        {
            return Err(SnapshotError::OutOfRange("study"));
        }
        // A Stake keeps no run, and a bench no proof, for a beacon of another
        // seat: a live beacon never changes seat. A beacon gone since the
        // tick's pass is forgotten by the next one.
        let of_its_seat = |seat: u8, beacon: u32| {
            beacons
                .row_of(crate::tables::BeaconId::new(beacon))
                .ok()
                .and_then(|row| beacons.seats().get(row.index()).copied())
                .is_none_or(|owner| owner == seat)
        };
        if !self.study_stake.iter().all(|row| of_its_seat(row.0, row.1))
            || !self.study_bench.iter().all(|row| of_its_seat(row.0, row.1))
        {
            return Err(SnapshotError::OutOfRange("study_beacon"));
        }
        if self
            .study_stake
            .iter()
            .any(|row| row.2 > u64::from(self.tick))
        {
            return Err(SnapshotError::OutOfRange("study_run"));
        }
        // A finished line has entered everything it will: the Ledger zeroes
        // its proof as it grants the last step, so a finished line holding
        // proof is no row a run writes.
        let finished_holds_proof = self.study_line.iter().any(|row| {
            crate::study::Line::from_id(row.1)
                .is_some_and(|line| usize::from(row.2) >= line.steps().len())
                && (row.3 != 0 || row.4 != 0)
        });
        if finished_holds_proof {
            return Err(SnapshotError::OutOfRange("study_line"));
        }
        // A shell fired on a challenge is one the shell table holds in
        // flight: its gun, fire tick and landing tick name one row, and the
        // Stake credited is its seat's own. Nothing else files one.
        let in_flight = |row: &(u32, u32, u32, u32, u32)| {
            let (lands_at, firer, fired_at, _, beacon) = *row;
            lands_at >= self.tick
                && fired_at <= self.tick
                && fired_at <= lands_at
                && self
                    .shell_firer
                    .iter()
                    .zip(self.shell_fired_at.iter())
                    .zip(self.shell_lands_at.iter())
                    .zip(self.shell_seat.iter())
                    .any(|(((who, when), lands), seat)| {
                        *who == firer
                            && *when == fired_at
                            && *lands == lands_at
                            && of_its_seat(*seat, beacon)
                    })
        };
        if !self.study_pending.iter().all(in_flight) {
            return Err(SnapshotError::OutOfRange("study_pending"));
        }
        // A line's step is how many of its licences the Ledger granted, in
        // order, and the Ledger grants them nowhere else: so each seat holds
        // exactly the line's first `step` licences, and no later one.
        let mut seat: u8 = 0;
        while u32::from(seat) < seat_count {
            for line in crate::study::Line::ALL {
                // A seat with no row for the line has granted none of it.
                let step = match self
                    .study_line
                    .iter()
                    .find(|row| row.0 == seat && row.1 == line.id())
                {
                    Some(row) => usize::from(row.2),
                    None => 0,
                };
                let agrees = line.steps().iter().enumerate().all(|(index, licence)| {
                    licences
                        .held_by(crate::tables::SeatId::new(seat))
                        .any(|held| held == *licence)
                        == (index < step)
                });
                if !agrees {
                    return Err(SnapshotError::OutOfRange("study_step"));
                }
            }
            let Some(next) = seat.checked_add(1) else {
                break;
            };
            seat = next;
        }
        Ok(())
    }

    /// Every mark (S4's slice 3, Mark).
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] for columns of unequal length, and
    /// [`SnapshotError::OutOfRange`] for what no run writes: a seat past the
    /// match's, a poster that is a live beacon of another seat, a mark last
    /// seen before it was posted or after the file's tick, one Stake marking
    /// one contact twice, a seat over its room, a contact or a marking machine
    /// the tables gainsay (`mark_agrees`).
    fn restore_marks(
        &self,
        beacons: &crate::tables::BeaconTable,
        units: &UnitTable,
        structures: &crate::tables::StructureTable,
        seat_count: u32,
    ) -> Result<Vec<crate::marks::MarkRow>, SnapshotError> {
        const WHAT: &str = "mark";
        let n = self.mark_seat.len();
        let lengths = [
            self.mark_contact.len(),
            self.mark_contact_seat.len(),
            self.mark_contact_kind.len(),
            self.mark_poster.len(),
            self.mark_marker.len(),
            self.mark_at.len(),
            self.mark_posted.len(),
            self.mark_seen.len(),
        ];
        if lengths.iter().any(|length| *length != n) {
            return Err(SnapshotError::Ragged(WHAT));
        }
        let mut rows: Vec<crate::marks::MarkRow> = Vec::with_capacity(n);
        let columns = self
            .mark_seat
            .iter()
            .zip(&self.mark_contact)
            .zip(&self.mark_contact_seat)
            .zip(&self.mark_contact_kind)
            .zip(&self.mark_poster)
            .zip(&self.mark_marker)
            .zip(&self.mark_at)
            .zip(&self.mark_posted)
            .zip(&self.mark_seen);
        for ((((((((seat, contact), contact_seat), kind), poster), marker), at), posted), seen) in
            columns
        {
            let kind = crate::events::ContactKind::of_tag(
                crate::knowledge::AssetId::new(*contact).tag(),
                *kind,
            )
            .ok_or(SnapshotError::OutOfRange(WHAT))?;
            let row = crate::marks::MarkRow {
                seat: *seat,
                contact: *contact,
                contact_seat: *contact_seat,
                kind,
                poster: BeaconId::new(*poster),
                marker: *marker,
                at: at.map(Fx::from_raw),
                posted: *posted,
                seen: *seen,
            };
            // A Stake freed after the mark pass of the file's tick leaves a
            // mark the next pass drops: a poster with no live row is a mark a
            // run writes, and one that names another seat's Stake is not.
            let of_seat = beacons
                .row_of(row.poster)
                .map_or(true, |at| beacons.seats().get(at.index()) == Some(seat));
            let held = rows.iter().filter(|row| row.seat == *seat).count();
            if u32::from(*seat) >= seat_count
                || u32::from(*contact_seat) >= seat_count
                || !of_seat
                || seen < posted
                || *seen > self.tick
                || rows.iter().any(|held| {
                    (held.seat, held.contact, held.poster) == (*seat, *contact, row.poster)
                })
                || u32::try_from(held)
                    .ok()
                    .is_none_or(|held| held >= crate::marks::MARKS_PER_SEAT)
                || !mark_agrees(&row, beacons, units, structures)
            {
                return Err(SnapshotError::OutOfRange(WHAT));
            }
            rows.push(row);
        }
        Ok(rows)
    }

    /// Every cable Build target names a cable of its layer's seat between
    /// two live Stakes of that seat (S4's slice 3): the pass that forgets a
    /// cable takes its targets with it, so a file holding one that names
    /// none describes no world this sim builds.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::OutOfRange`] for a target that names no such cable.
    fn check_cable_targets(
        beacons: &crate::tables::BeaconTable,
        targets: &crate::tables::TargetTable,
        cables: &[crate::cable::Cable],
    ) -> Result<(), SnapshotError> {
        for (layer, written) in targets.beacons().iter().zip(targets.cable_ends()) {
            if *written == crate::tables::NO_CABLE {
                continue;
            }
            let seat = beacons
                .row_of(*layer)
                .ok()
                .and_then(|row| beacons.seats().get(row.index()).copied());
            let ends = crate::cable::ends_of(written[0], written[1]);
            let named = seat.is_some_and(|seat| {
                cables
                    .iter()
                    .any(|cable| cable.seat == seat && cable.ends == ends)
            });
            if !named {
                return Err(SnapshotError::OutOfRange("target_cable"));
            }
        }
        Ok(())
    }

    /// Whether the raw asset id `machine` names a machine that runs a rote in
    /// this file ([`crate::rote::Machine`]): a structure row in use whose kind
    /// is a gun, or a beacon that is its seat's core, the seat's lowest
    /// beacon id ([`crate::power::core_of`]).
    fn names_a_machine(&self, machine: u32) -> bool {
        let asset = crate::knowledge::AssetId::new(machine);
        let index = asset.index();
        match asset.tag() {
            crate::knowledge::AssetId::TAG_STRUCTURE => self
                .structure_id
                .iter()
                .zip(&self.structure_kind)
                .zip(&self.structure_free)
                .any(|((id, kind), free)| {
                    *id == index
                        && *free == 0
                        && crate::tables::StructureKind::from_id(*kind)
                            .and_then(crate::rote::Machine::of_kind)
                            .is_some()
                }),
            crate::knowledge::AssetId::TAG_BEACON => {
                let Some(seat) = self
                    .beacon_id
                    .iter()
                    .zip(&self.beacon_seat)
                    .find(|(id, _)| **id == index)
                    .map(|(_, seat)| *seat)
                else {
                    return false;
                };
                self.beacon_id
                    .iter()
                    .zip(&self.beacon_seat)
                    .filter(|(_, owner)| **owner == seat)
                    .map(|(id, _)| *id)
                    .min()
                    == Some(index)
            }
            _ => false,
        }
    }

    fn restore_holdfast(
        &self,
        seat_count: usize,
    ) -> Result<crate::holdfast::HoldfastTable, SnapshotError> {
        let n = self.challenge_machine.len();
        if self.challenge_unit.len() != n
            || self.challenge_since.len() != n
            || self.skip_place.len() != self.skip_machine.len()
        {
            return Err(SnapshotError::Ragged("holdfast"));
        }
        let challenges: Vec<crate::holdfast::ChallengeRow> = self
            .challenge_machine
            .iter()
            .zip(&self.challenge_unit)
            .zip(&self.challenge_since)
            .map(|((machine, unit), since)| crate::holdfast::ChallengeRow {
                machine: *machine,
                unit: *unit,
                since: *since,
            })
            .collect();
        let skips: Vec<crate::holdfast::SkipRow> = self
            .skip_machine
            .iter()
            .zip(&self.skip_place)
            .map(|(machine, place)| crate::holdfast::SkipRow {
                machine: *machine,
                place: *place,
            })
            .collect();
        // What no run writes: a seat entered past the Stakes it has driven
        // (a vouch would then pass on a Stake not yet driven), and a
        // challenge put after the file's own tick.
        let past_placed = self.holdfast_entered.len() != self.seat_placed.len()
            || self
                .holdfast_entered
                .iter()
                .zip(&self.seat_placed)
                .any(|(entered, placed)| entered > placed);
        if past_placed {
            return Err(SnapshotError::OutOfRange("holdfast_entered"));
        }
        if challenges.iter().any(|row| row.since > self.tick) {
            return Err(SnapshotError::OutOfRange("challenge_since"));
        }
        // Only a machine that runs a rote challenges or is told a skip: a
        // standing structure row of the file whose kind is a gun, or a
        // seat's core (its lowest beacon id). A row naming anything else is
        // no row a run writes.
        if !challenges
            .iter()
            .all(|row| self.names_a_machine(row.machine))
        {
            return Err(SnapshotError::OutOfRange("challenge_machine"));
        }
        if !skips.iter().all(|row| self.names_a_machine(row.machine)) {
            return Err(SnapshotError::OutOfRange("skip_machine"));
        }
        let mut table = crate::holdfast::HoldfastTable::with_room(
            seat_count,
            crate::world::machine_room_of(seat_count),
        );
        table
            .restore(&self.holdfast_entered, &challenges, &skips)
            .map_err(|_| SnapshotError::Ragged("holdfast"))?;
        Ok(table)
    }

    /// The licence table (S3's `lic`, version 15), checked before anything is
    /// written: the columns are one length, every seat byte names a seat of
    /// the file that was placed and is still in the match (an eliminated
    /// seat's licences are voided on the tick it falls, so no run writes one),
    /// no row is later than the round played, no more rows than the seats can
    /// hold, and the rows are the ones a writer makes
    /// ([`crate::licence::LicenceTable::restore`]).
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`].
    fn restore_licences(
        &self,
        seats: &SeatTable,
    ) -> Result<crate::licence::LicenceTable, SnapshotError> {
        let n = self.licence_seat.len();
        if self.licence_kind.len() != n || self.licence_round.len() != n {
            return Err(SnapshotError::Ragged("licence"));
        }
        for seat in &self.licence_seat {
            let index = usize::from(*seat);
            if seats.seats().get(index).copied() != Some(*seat) {
                return Err(SnapshotError::OutOfRange("licence_seat"));
            }
            // A seat the map never placed holds no beacon, and so no Generator
            // and no licence: its core's row is never freed, so a placed seat
            // always has one.
            if !self.beacon_seat.contains(seat) {
                return Err(SnapshotError::OutOfRange("licence_seat"));
            }
            if seats.eliminated_at().get(index).copied() != Some(crate::tables::NOT_ELIMINATED) {
                return Err(SnapshotError::OutOfRange("licence_seat"));
            }
        }
        // A licence is awarded at a round's settlement, so none is later than
        // the round the file says was played.
        if self
            .licence_round
            .iter()
            .any(|round| *round > self.match_round)
        {
            return Err(SnapshotError::OutOfRange("licence_round"));
        }
        let rows = self
            .licence_seat
            .iter()
            .zip(&self.licence_kind)
            .zip(&self.licence_round)
            .map(|((seat, licence), round)| crate::licence::LicenceRow {
                seat: *seat,
                licence: *licence,
                round: *round,
            })
            .collect();
        let mut table = crate::licence::LicenceTable::default();
        table
            .restore(rows, seats.len())
            .map_err(|error| match error {
                crate::licence::LicenceRowError::UnknownLicence => {
                    SnapshotError::OutOfRange("licence_kind")
                }
                crate::licence::LicenceRowError::RoundZero => {
                    SnapshotError::OutOfRange("licence_round")
                }
                crate::licence::LicenceRowError::Order => SnapshotError::Ragged("licence"),
                crate::licence::LicenceRowError::Room => SnapshotError::OutOfRange("licence_count"),
            })?;
        Ok(table)
    }

    /// The explored table (S2's `surv`, laid out by `dfnd`), checked before
    /// anything is written: the columns are one length, every seat byte names
    /// a seat of the file, and the rows are strictly ascending.
    ///
    /// # Errors
    ///
    /// [`SnapshotError::Ragged`] and [`SnapshotError::OutOfRange`].
    fn restore_explored(&self) -> Result<crate::tables::ExploredTable, SnapshotError> {
        if self.explored_seat.len() != self.explored_cell.len()
            || self.explored_at.len() != self.explored_cell.len()
        {
            return Err(SnapshotError::Ragged("explored"));
        }
        // A cell is explored on a tick already played.
        if self.explored_at.iter().any(|at| *at > self.tick) {
            return Err(SnapshotError::OutOfRange("explored_at"));
        }
        let seats = self.seat_id.len();
        if self
            .explored_seat
            .iter()
            .any(|seat| usize::from(*seat) >= seats)
        {
            return Err(SnapshotError::OutOfRange("explored_seat"));
        }
        let mut table = crate::tables::ExploredTable::default();
        let rows = self
            .explored_seat
            .iter()
            .copied()
            .zip(self.explored_cell.iter().copied())
            .collect();
        if !table.restore(rows, self.explored_at.clone()) {
            return Err(SnapshotError::Ragged("explored"));
        }
        Ok(table)
    }
}

/// The Defend table's checks across tables, for [`Snapshot::restore_defend`]:
/// every live Defend beacon holds a row, and every protected beacon is live,
/// its defender's seat's own, and named once per list, as a commit writes it.
///
/// # Errors
///
/// [`SnapshotError::OutOfRange`] naming the column a check refuses.
fn defend_cross_checks(
    beacons: &BeaconTable,
    rows: &[crate::tables::DefendRow],
    protected: &[(BeaconId, BeaconId)],
) -> Result<(), SnapshotError> {
    let live = |beacon: BeaconId| {
        beacons.row_of(beacon).is_ok_and(|row| {
            beacons
                .hit_points()
                .get(row.index())
                .is_some_and(|hp| hp.is_alive())
        })
    };
    // And the other way: every live Defend beacon holds a row, so no
    // restored Defend beacon is one whose guards and pickets nothing
    // drives.
    let defend_writ = crate::seams::MandateKind::Defend.id();
    let unrowed = beacons
        .ids()
        .iter()
        .zip(beacons.mandates())
        .zip(beacons.hit_points())
        .any(|((id, writ), hp)| {
            *writ == defend_writ
                && hp.is_alive()
                && rows
                    .binary_search_by_key(id, |row| row.beacon.raw())
                    .is_err()
        });
    if unrowed {
        return Err(SnapshotError::OutOfRange("defend_beacon"));
    }
    // A protected beacon is live, its defender's seat's own, and named
    // once per list, as a commit writes it.
    let seat_of = |beacon: BeaconId| {
        beacons
            .row_of(beacon)
            .ok()
            .and_then(|row| beacons.seats().get(row.index()).copied())
    };
    let mut seen: Vec<(u32, u32)> = protected
        .iter()
        .map(|(by, of)| (by.raw(), of.raw()))
        .collect();
    seen.sort_unstable();
    let repeated = seen.windows(2).any(|pair| matches!(pair, [a, b] if a == b));
    if repeated
        || protected
            .iter()
            .any(|(by, of)| !live(*of) || seat_of(*by) != seat_of(*of))
    {
        return Err(SnapshotError::OutOfRange("defend_protect_of"));
    }
    Ok(())
}

/// Three raw axes per point, in encoder order.
fn axes_from_points(points: &[[Fx; 3]]) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::with_capacity(points.len().saturating_mul(3));
    for point in points {
        for axis in point {
            out.push(axis.raw());
        }
    }
    out
}

/// Each footprint as its four whole-voxel columns, in
/// [`Snapshot::target_area`]'s layout.
fn axes_from_boxes(areas: &[ColumnBox]) -> Vec<i16> {
    let mut out: Vec<i16> = Vec::with_capacity(areas.len().saturating_mul(4));
    for area in areas {
        let [lx, ly] = area.min_column();
        let [hx, hy] = area.max_column();
        out.extend_from_slice(&[lx, ly, hx, hy]);
    }
    out
}

/// [`axes_from_boxes`] read back: `Ragged` for a column that is not whole
/// boxes, and `OutOfRange` for an inside-out box, which no run writes.
fn boxes_from_axes(axes: &[i16]) -> Result<Vec<ColumnBox>, SnapshotError> {
    let (whole, remainder) = axes.as_chunks::<4>();
    if !remainder.is_empty() {
        return Err(SnapshotError::Ragged("target_area"));
    }
    whole
        .iter()
        .map(|&[lx, ly, hx, hy]| {
            ColumnBox::new([lx, ly], [hx, hy]).ok_or(SnapshotError::OutOfRange("target_area"))
        })
        .collect()
}

/// A rotation column checked byte by byte: `OutOfRange(name)` for a byte past
/// three quarter turns ([`QuarterTurns::new`]), which no run writes, rather
/// than the table's own refusal, which can only say the columns were ragged.
fn rotations(column: &[u8], name: &'static str) -> Result<Vec<u8>, SnapshotError> {
    if column
        .iter()
        .all(|turns| QuarterTurns::new(u32::from(*turns)).is_some())
    {
        Ok(column.to_vec())
    } else {
        Err(SnapshotError::OutOfRange(name))
    }
}

/// A column of flags, one byte each: `0` is false and `1` is true, and any
/// other byte is refused as `Ragged(name)`. The capture writes nothing else,
/// so a byte that is neither describes no world this sim saved, and reading
/// it as `true` would re-save a different file from the one restored.
/// Each seat's tally, the four columns walked together.
///
/// # Errors
///
/// [`SnapshotError::Ragged`] when the four columns disagree in length with the
/// seat column.
fn tallies(snapshot: &Snapshot) -> Result<Vec<Tally>, SnapshotError> {
    let n = snapshot.seat_id.len();
    if snapshot.seat_destroyed.len() != n
        || snapshot.seat_kills.len() != n
        || snapshot.seat_shared_kills.len() != n
        || snapshot.seat_losses.len() != n
    {
        return Err(SnapshotError::Ragged("seat_tally"));
    }
    // A tally only ever grows from zero, and a shared kill is a kill.
    if snapshot.seat_destroyed.iter().any(|value| *value < 0) {
        return Err(SnapshotError::OutOfRange("seat_destroyed"));
    }
    if snapshot
        .seat_shared_kills
        .iter()
        .zip(&snapshot.seat_kills)
        .any(|(shared, kills)| shared > kills)
    {
        return Err(SnapshotError::OutOfRange("seat_shared_kills"));
    }
    Ok(snapshot
        .seat_destroyed
        .iter()
        .zip(&snapshot.seat_kills)
        .zip(&snapshot.seat_shared_kills)
        .zip(&snapshot.seat_losses)
        .map(|(((destroyed, kills), shared_kills), losses)| Tally {
            destroyed: Money::new(*destroyed),
            kills: *kills,
            shared_kills: *shared_kills,
            losses: *losses,
        })
        .collect())
}

/// One table's combat memory, its four columns walked together.
///
/// # Errors
///
/// [`SnapshotError::Ragged`], naming the first column, when they disagree in
/// length, and [`SnapshotError::OutOfRange`] for an attack remembered from
/// after the snapshot's own tick, which no run of this sim records.
fn arms(
    ready_at: &[u32],
    attacker: &[u32],
    attacked_at: &[u32],
    engaged: &[u32],
    tick: u32,
    name: &'static str,
) -> Result<Vec<Arms>, SnapshotError> {
    if attacker.len() != ready_at.len()
        || attacked_at.len() != ready_at.len()
        || engaged.len() != ready_at.len()
    {
        return Err(SnapshotError::Ragged(name));
    }
    if attacked_at
        .iter()
        .any(|at| *at != crate::tables::NEVER_ATTACKED && *at > tick)
    {
        return Err(SnapshotError::OutOfRange(name));
    }
    Ok(ready_at
        .iter()
        .zip(attacker)
        .zip(attacked_at)
        .zip(engaged)
        .map(|(((ready_at, attacker), attacked_at), engaged)| Arms {
            ready_at: *ready_at,
            attacker: *attacker,
            attacked_at: *attacked_at,
            engaged: *engaged,
        })
        .collect())
}

/// Each beacon's Common settings, the two columns walked together.
///
/// # Errors
///
/// [`SnapshotError::Ragged`] when they disagree in length; the beacon
/// table's restore refuses a value out of range.
fn commons(roe: &[u8], retreat: &[u8]) -> Result<Vec<Common>, SnapshotError> {
    if roe.len() != retreat.len() {
        return Err(SnapshotError::Ragged("beacon_roe"));
    }
    Ok(roe
        .iter()
        .zip(retreat)
        .map(|(roe, retreat_hp_pct)| Common {
            roe: *roe,
            retreat_hp_pct: *retreat_hp_pct,
        })
        .collect())
}

fn flags(column: &[u8], name: &'static str) -> Result<Vec<bool>, SnapshotError> {
    column
        .iter()
        .map(|byte| match byte {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(SnapshotError::Ragged(name)),
        })
        .collect()
}

/// Three raw axes per point, in encoder order.
#[allow(
    clippy::integer_division,
    reason = "the length is a multiple of three by the test above, so the division is exact"
)]
fn points_from_axes(axes: &[i32]) -> Option<Vec<[Fx; 3]>> {
    if !axes.len().is_multiple_of(3) {
        return None;
    }
    let mut out = Vec::with_capacity(axes.len() / 3);
    for chunk in axes.as_chunks::<3>().0 {
        out.push([
            Fx::from_raw(*chunk.first()?),
            Fx::from_raw(*chunk.get(1)?),
            Fx::from_raw(*chunk.get(2)?),
        ]);
    }
    Some(out)
}
