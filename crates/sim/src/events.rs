// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The event bus: what a tick reports, in a total order, under a name a
//! scenario file can assert on.
//!
//! The gateway's `get_segment_feed` and the watch rig's live event list both
//! read this bus; `crates/gateway/src/feed.rs` fog-filters it, pages it behind
//! opaque cursors and counts it per kind in each 60 s digest. That module's
//! own doc says the catalogue of kinds "belongs to the sim's event bus (T10)",
//! and this module is it.
//!
//! # A kind is a name, and the name is the contract
//!
//! Decisions log item 97: a scenario file asserts `"event": "beacon_placed"`,
//! and T15's extension counts the same names. So a kind is **not a free
//! string** — it is an [`EventKind`] whose [`EventKind::name`] is lower-case
//! ASCII letters, digits and underscores, starting with a letter, exactly what
//! the gateway's `Kind::new` accepts. `every_kind_is_assertable` asserts the
//! spelling of every variant rather than trusting it, and
//! [`EventKind::id`] is written out so that reordering the enum cannot change a
//! wire value by accident (the same rule the unit kinds and the RNG streams
//! follow).
//!
//! Adding a kind is additive: a new variant, a new id at the end, a new name.
//! Renaming one breaks every scenario file that asserts on it, so a name is
//! treated as append-only from the day it ships.
//!
//! # The bus is derived output, not hashed state — and why that is safe
//!
//! Nothing in a tick reads an event. Events are produced by the phases, drained
//! by the host, and never consulted again by the sim, so dropping one cannot
//! change what the world does next. That is the whole test AGENTS.md §4.8 sets:
//! *a field that affects behaviour must be hashed*. This one affects nothing,
//! so it is deliberately **outside** the state hash, outside the snapshot and
//! outside the golden files, and `the_event_bus_is_not_in_the_state_encoding`
//! asserts it rather than leaving it as a claim.
//!
//! That is a decision with a price, and the price is written down: a resumed
//! match starts with an empty bus. It costs nothing in practice because the
//! host drains the bus every tick and a segment-end freeze happens with the bus
//! already emptied, but a stage that wants the feed to survive a save has to
//! make it state rather than assume it already is.
//!
//! What the bus *is* is **deterministic**: the same seed and the same playbooks
//! produce the same events in the same order on every platform, because every
//! emitter walks its table in id order and the order below is a total one.
//! `the_same_seed_produces_the_same_events` asserts that.
//!
//! # The total order
//!
//! An event is ordered by `(tick, seq)`. `seq` counts from zero within a tick
//! and is assigned in emission order; emission order is fixed because the tick
//! phases run in [`crate::world::PHASE_ORDER`] and every phase walks its table
//! in ascending id. **Never arrival order**: nothing here is fed by a channel,
//! a task or a thread, and nothing may be (AGENTS.md §4.6).
//!
//! # A full bus drops and says so
//!
//! [`EVENT_BUS_CAPACITY`] is fixed at construction, because nothing in a tick
//! allocates (G3′ §9.17). A bus with no room **drops the event and counts the
//! drop** ([`EventBus::dropped`]); it never grows and never blocks. A drop is
//! deterministic — it depends only on how many events the tick produced — so it
//! cannot desync a match, but it can silence an assertion, which is why the
//! count is part of the public surface rather than an internal detail.

use core::num::NonZeroU8;

use crate::knowledge::{AssetId, Position};
use crate::math::quantity::Tick;
use crate::tables::{BeaconId, SeatId, UnitId};

/// How many events one bus holds between drains.
///
/// Sized above the gateway's `MAX_PAGE_EVENTS` (256), so a host draining once
/// per tick and paging at the gateway's ceiling never meets a full bus at the
/// skeleton's event rate. The tick that produces the most events is a seat's
/// elimination, which emits one line per beacon of that seat plus one per
/// structure homed to it, unless many guns read their challenges at once:
/// from S4's slice 2 each Sentry, and from M3 each gun, can tell up to
/// [`crate::holdfast::MAX_CHALLENGES`] `challenge_read` lines on one tick,
/// so a world of guns facing a crowd can pass the bus's room on that
/// tick (decisions-log item 264). The sim is unaffected; the lines past the
/// room are dropped and counted, as every drop is.
///
/// PLACEHOLDER: the event bus's 512 slots — owner, at hardening, with the read-method detail budgets.
/// 512 is a working number against a world total of 300 units and
/// 40 beacons (item 63). The owner settles it with the read-method detail
/// budgets at hardening, alongside `MAX_PAGE_EVENTS`.
pub const EVENT_BUS_CAPACITY: usize = 512;

/// What happened. The name is what a scenario file asserts on (item 97).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum EventKind {
    /// The match opened. Emitted once, at tick zero, before the first Lull.
    MatchStarted,
    /// A Lull opened: seats may plan against the frozen snapshot.
    LullOpened,
    /// A Push began. `value` carries the segment's length in game
    /// milliseconds.
    PushStarted,
    /// A Push ended, either by running its length or by the one-tick rule.
    /// `value` carries the ticks the segment actually ran.
    SegmentEnded,
    /// The recap opened: the Ledger settles and the frozen snapshot is taken.
    RecapOpened,
    /// The match ended. `seat` is the winner when there is one.
    MatchEnded,
    /// A beacon reached zero hit points. Its structures become neutral ruins
    /// in the same tick (item 20, local elimination).
    BeaconDestroyed,
    /// A structure became a neutral ruin: inert, no supply, no draw, no
    /// capability, unrepairable, zero audit value (item 20).
    StructureRuined,
    /// A seat is defeated: it lost its last beacon, or its Keybearer died
    /// (the defeat rule). Its units disband and its structures become ruins
    /// (spec section 3, Elimination).
    SeatEliminated,
    /// A commander died, and its seat is defeated in the same tick: the
    /// `seat_eliminated` line follows. `value` is 1 (it was the commander's
    /// death count for the Push while a commander came back).
    CommanderDied,
    /// A unit was parked as sealed in: it knows of no way to its destination
    /// (item 60, "park and report").
    UnitSealedIn,
    /// A seat sealed a playbook. `value` carries the route's length in steps.
    PlanSealed,
    /// A route or rule-body step started. `value` carries its index, and `at`
    /// the target its late-bound selector pinned, when it has one.
    ///
    /// **The index is a route index or a body index and the line does not say
    /// which** — a body's step 0 and route step 0 write the same four fields.
    /// A reader tells them apart by the `rule_fired` / `rule_ended` pair a body
    /// runs between, which is enough for a transcript and for item 97's "event
    /// count in range". It is not enough for an assertion that wants to name
    /// one step, so a second field, or a `rule_step_started` kind beside this
    /// one, is the additive answer when a scenario assertion asks for it. T15's
    /// did not; the owner decides with the assertion vocabulary (register M-05,
    /// which went to S1 with S1-41). The same holds of `step_completed`,
    /// `step_skipped` and `step_failed`.
    StepStarted,
    /// A step completed. `value` carries its index.
    StepCompleted,
    /// A step's `skip_if` guard was true as it would have started, so it was
    /// skipped. `value` carries its index.
    StepSkipped,
    /// A step failed and `on_fail` decided what happened next. `value` carries
    /// [`crate::interpreter::state::StepFailed`]: the reason's
    /// [`crate::interpreter::state::StepFailure::id`], and for a step that
    /// read a feature how many candidates matched, in the layout that type
    /// writes and decodes — never a silent skip.
    StepFailed,
    /// A handler's body started. `value` carries the handler's index.
    RuleFired,
    /// A handler's body ended. `value` carries
    /// [`crate::interpreter::Resume::id`].
    RuleEnded,
    /// The fixed 20 % self-preservation reflex fired: it aborted any visit and
    /// walked the commander to the safest own beacon. `value` carries the
    /// commander's hit points as a whole percentage.
    ReflexFired,
    /// The reflex stopped holding the seat's decision, and the route continues
    /// from the step it was on. `value` carries the commander's hit points as a
    /// whole percentage, exactly as `reflex_fired` does.
    ///
    /// One kind covers **all four** of its exits, because what a reader wants
    /// from it is "the playbook is running again" and the interpreter's state
    /// carries which exit it was: the commander reached the safest own beacon;
    /// there was no living own beacon to walk to (the line then lands on the
    /// same tick as its `reflex_fired`); the beacon it was walking to died on
    /// the way; or no way to it is known and the walker was parked (item 60,
    /// with its own `unit_sealed_in` beside this line). Splitting them is
    /// additive and costs a wire id, so it waits for a reader that needs it.
    ReflexCleared,
    /// A visit began: the commander is on site and the handshake is being paid.
    /// `value` carries how many rows the visit will commit.
    VisitStarted,
    /// One interface row committed, at the end of its own duration. `value`
    /// carries the row's index within the visit.
    RowCommitted,
    /// A visit ended. `value` carries how many rows committed — which is how a
    /// transcript shows that an aborted visit kept the rows it had already
    /// committed and pays the handshake again when it resumes.
    VisitEnded,
    /// A beacon was deployed. `value` carries
    /// [`crate::seams::MandateKind::id`].
    BeaconPlaced,
    /// The route ended and the fallback posture took over. `value` carries
    /// [`crate::interpreter::Posture::id`].
    FallbackEngaged,
    /// A beacon went dormant: the brownout order shed it, because draw outran
    /// supply or to make room for a dark beacon of a higher rank, its guns
    /// armed (item 340). Everything homed to it powers down and parks (item 10).
    /// `value` is unused.
    BeaconBrownedOut,
    /// A dormant beacon came back: supply exceeded draw by
    /// `power.revive_margin_kw` with this beacon's own load added back, its
    /// guns armed; or relighting it so cost the grid nothing; or shedding lit
    /// beacons of a lower rank covered it (decisions-log items 127 (7), 335
    /// (1), 338 (1) and 340).
    BeaconRevived,
    /// A beacon's fabricator produced a unit. `value` carries
    /// [`crate::tables::UnitKind::id`] in bits 0-7 and, from M5's `study1k`,
    /// whether the unit carries the kin tag in bit 8 ([`Fabricated`]).
    UnitFabricated,
    /// The Quartermaster paid for a Build target and the structure went into
    /// the ground at one hit point. `value` carries
    /// [`crate::tables::StructureKind::id`]. "Paid means yours": the `$` has
    /// already left the treasury (item 23).
    StructureQueued,
    /// A structure reached full hit points and started supplying or drawing.
    /// `value` carries [`crate::tables::StructureKind::id`].
    StructureCompleted,
    /// A mining drone delivered its load to its home beacon and the `$` were
    /// credited. `value` carries the amount (spec section 6: "delivered ore is
    /// credited to the seat treasury immediately").
    OreDelivered,
    /// A reclaim drone delivered salvage. `value` carries the amount.
    SalvageDelivered,
    /// A beacon was recycled on site. `value` carries the refund, which is
    /// `economy.recycle_refund_percent` of its remaining value (item 18). The
    /// beacon then dies down the ordinary path, so a `beacon_destroyed` line
    /// follows it on the same tick.
    BeaconRecycled,
    /// The Ledger settled at a recap and credited a seat. `value` carries the
    /// Basic Minimum Income it was paid, after the standing adjustment
    /// (item 19).
    Settled,
    /// One seat's share of a destruction, apportioned by largest remainder
    /// with ties to the lowest seat id (item 17). `value` carries the share, in
    /// `$` of the destroyed thing's full build cost.
    KillCredited,
    /// One seat's line of the final audit (spec section 3; `crate::audit`).
    /// `seat` is the audited seat and `value` its audit score in whole `$`.
    /// Emitted when the audit decides a match, a round-limit end or a
    /// no-survivor end, once per audited seat in seat order, just before
    /// `match_ended`.
    FinalAudit,
    /// A ruin was buried: a structure turned to ruin while the ruin reserve was
    /// full, so the oldest ruin's row was freed for it (S2's plan, E1; decision
    /// 25's rule for wrecks, applied to ruins: the ash buries them). `subject`
    /// is the buried ruin and `at` where it stood; a ruin is nobody's, so the
    /// event names no seat.
    RuinBuried,
    /// A unit was destroyed (S2's `fire`). `seat` is its owner, `subject` the
    /// unit, `at` where it fell, and `value` carries its
    /// [`crate::tables::UnitKind::id`]. The commander's death is
    /// `commander_died`, not this: the commander is no asset (spec section 4).
    UnitDestroyed,
    /// A structure was destroyed (S2's `fire`): its hit points reached zero,
    /// which a ruin's may too. `seat` is its owner (none for a ruin),
    /// `subject` the structure, and `value` its
    /// [`crate::tables::StructureKind::id`]. A beacon's is `beacon_destroyed`.
    StructureDestroyed,
    /// A mortar shell landed (S2's plan, E13). `seat` is its firer's seat,
    /// `subject` the firer, `at` the point it was aimed at, and `value` its
    /// weapon's [`crate::tables::Armament::id`].
    ShellLanded,
    /// A destroyed unit or structure left a wreck (E16). `subject` is the
    /// wreck, `at` where it lies, and `value` its salvage in `$`; a wreck is
    /// nobody's, so the event names no seat.
    WreckLeft,
    /// An armed asset opened fire under `RETURN_FIRE` at an asset that had
    /// damaged its seat's own (decision 4; spec section 6: return fire is
    /// always announced). `seat` is the firer's seat, `subject` the firer,
    /// `at` its target's place and `value` the target's
    /// [`crate::knowledge::AssetId`] raw value. Once per engagement: the shot
    /// that opens it, never one per shot (E15); a Push opens every engagement
    /// anew, so one that runs on into the next Push is announced there again
    /// (decisions-log item 253).
    ReturnedFire,
    /// A unit fell below its home beacon's `retreat_hp_pct` and is retreating
    /// (decision 4; spec section 6: retreat is always announced). `seat` is
    /// its seat, `subject` the unit, `at` the beacon it retreats to and
    /// `value` that beacon's [`crate::tables::BeaconId`] raw value.
    RetreatAnnounced,
    /// A wreck was buried: a destroyed asset left a wreck while the table was
    /// full, so the oldest wreck's row was freed for it (S2's plan, decision
    /// 25: the ash buries old wrecks). `subject` is the buried wreck and `at`
    /// where it lay; a wreck is nobody's, so the event names no seat.
    WreckBuried,
    /// A detached region of voxels fell (S2's plan, `fall`; decisions-log item
    /// 144 (1)): no face-connected path of solid voxels joined it to the
    /// bedrock layer or a core's bore, so it dropped rigidly until it came to
    /// rest. `at` is where its identifying voxel, the region's lowest voxel
    /// index, came to rest, and `value` carries how many voxels it holds. A
    /// region is terrain and nobody's, so the event names no seat.
    RegionCollapsed,
    /// Something on the map fell with a detached region it stood on, or was
    /// under where one came to rest (S2's plan, `fall`; decision 11): an asset,
    /// or a seat's commander, which spec section 4 says is not one. `seat` is
    /// its owner (none for a ruin or a wreck), `subject` what fell, `at` where
    /// it came to rest, and `value` the flat fall damage **filed** against it
    /// in hit points, the rules table's `collapse.fall_damage_hp` (zero for a
    /// wreck, which has no hit points). What it lost is the damage phase's,
    /// clamped to what it had.
    AssetFell,
    /// A repair drone brought an own unit, structure or beacon back to full
    /// hit points (S2's `site`; decision 43, and the owner's ruling of
    /// 2026-10-20 that every own structure, beacons included, is repairable).
    /// `subject` is the asset, `seat` its owner, `value` its full hit points.
    AssetRepaired,
    /// A structure standing for a Build target a settings edit dropped was
    /// recycled (S2's `site`; register S2-10, decision 26). `subject` is the
    /// structure, `seat` its owner, `value` the refund in `$`.
    StructureRecycled,
    /// A Build beacon's refill brought a column back to the generated surface
    /// (S2's `site`; decisions-log item 144 (5)). `at` is the voxel filled,
    /// `seat` the refilling seat.
    GroundRefilled,
    /// Every scannable cell of a Survey beacon's probe areas is explored for
    /// its seat (S2's `surv`): the scan is done, and its scouts turn to the
    /// refresh pass. `subject` is the beacon, `seat` its owner.
    AreaSurveyed,
    /// A Survey scout saw an enemy beacon its seat had no sighting of (S2's
    /// `surv`). `subject` is the enemy beacon, `seat` the seeing seat, `at`
    /// where it stands, and `value` a [`SightingLine`], whose replaced memory
    /// is always 0.
    EnemyBeaconFound,
    /// A Survey scout renewed a sighting older than Survey's refresh
    /// interval (S2's `surv`; item 13). `subject` is the
    /// asset seen, `seat` the seeing seat, `at` where it was seen, `value` a
    /// [`SightingLine`]: the age in game milliseconds of the memory it
    /// replaced, and how long the look was carried before the seat was told.
    SightingRefreshed,
    /// An Attack beacon's force launched (S2's `atk`). `seat` is its owner,
    /// `subject` the beacon, `at` where the force is going, and `value` how
    /// many raiders launched.
    AttackLaunched,
    /// An Attack beacon's attack ended and its after-action applies (S2's
    /// `atk`). `seat` is its owner, `subject` the beacon, `at` where its
    /// target was last known, and `value` why ([`crate::attack::Ended::id`]):
    /// 1 the target is gone, 2 a retreat condition held, 3 the force was lost,
    /// 4 the way is sealed, 5 a voxel target reached, 6 stood down off
    /// `FREE_FIRE`, 7 shut in, and on its way home.
    AttackEnded,
    /// A raider planted a demolition charge at a breach (S2's `atk`;
    /// decision 9). `seat` is its owner, `subject` the carrier, `at` where it
    /// was planted, and `value` the tick its fuse runs out on.
    ChargePlanted,
    /// A demolition charge detonated and cut its breach flat to the wall's
    /// footing (S2's `atk`; decision 40). `seat` is the carrier's, `at` the
    /// breach column just above the footing, and `value` the cut's radius in
    /// whole voxels.
    ChargeDetonated,
    /// A breach's demolition charge, bought and carried, was lost before it
    /// was planted: it never fires, and is not refunded (S2's `atk`; decision
    /// 9). Its carrier was killed, or (lane `settle`) the breach it was
    /// carried for was let go: the attack ended, the way opened, the force
    /// retargeted, or a re-plan found no breach. The event does not say
    /// which. `seat` is its owner, `subject` the Attack beacon, `at` the plant
    /// point it was carried to.
    ChargeLost,
    /// A seat earned a Ledger licence at the settlement (S3's `lic`; spec
    /// section 8, decision 6). `seat` is the seat, `value` the licence's
    /// `gp.v1.Licence` wire value, and `subject` the Stake or the building whose
    /// loss earned it, for the Sensor Spire's (M7's `sense1d-pulse`). Emitted in
    /// the tick that opens the recap, after the settlement's `settled` lines.
    LicenceAwarded,
    /// A seat's licence was voided because the seat was eliminated (S3's
    /// `lic`; spec section 8: "An eliminated seat's licences are voided").
    /// `seat` is the eliminated seat, `value` the licence's `gp.v1.Licence`
    /// wire value. Emitted in the tick the seat is eliminated, after its
    /// `seat_eliminated` line.
    LicenceVoided,
    /// A rote was installed at a beacon by hand (S4's slice 1;
    /// `docs/design/holdfast.md`, sections 12 and 15). `seat` is the beacon's
    /// seat, `subject` the beacon, and `value` the rote's card count in bits
    /// 0-7 and the machine it is for ([`crate::rote::Machine::id`]: a
    /// structure's kind id, or 0 for the core's gun, which no line written
    /// before M3 holds) in bits 8-15. Emitted when the install row commits,
    /// before its `row_committed` line; a row that only turns a Sentry emits
    /// none.
    RoteInstalled,
    /// A standing Sentry was turned by an install row. `seat` is its seat,
    /// `subject` the Sentry, and `value` its new facing in quarter turns
    /// clockwise from north (0 to 3). Emitted when the row commits, after any
    /// `rote_installed` line of the same row.
    SentryTurned,
    /// A machine's card fired on a contact it was not already firing on: the
    /// shot that opens on a new target, once a target, as `returned_fire` is
    /// once an engagement. `seat` is the machine's seat, `subject` the
    /// machine, and `value` the card's place in its rote from 1 in bits 0-7,
    /// the target unit's kind ([`crate::tables::UnitKind::id`]) in bits 8-15,
    /// the target's seat in bits 16-23, which may be the machine's own: a
    /// raw sensor cannot tell friend from foe, and, from S4's slice 2, the
    /// card's reading ([`crate::rote::Reading::id`], never 0) in bits 24-31,
    /// which no line written before slice 2 holds, since a line is not
    /// stored: a save keeps the recap's counts, by reading from its format
    /// version 6. From M3 (decisions-log item 299) every gun runs a rote,
    /// and the machine is written at bit 32 ([`machine_bits`],
    /// [`FIRED_ON_CARD_MACHINE_SHIFT`]): a value without it is a Sentry's,
    /// as every line before M3 was. From M7 a mortar may fire on a marked
    /// structure or Stake: bit 41 or 42 then says which
    /// ([`FIRED_ON_CARD_CLASS_SHIFT`]), and the kind in bits 8-15 is read as
    /// [`ContactKind::at`] reads it. A value with neither bit is a unit's, as
    /// every line before M7 was.
    FiredOnCard,
    /// A Build target began to wait, or was not written, for a reason
    /// ([`crate::mandate::TargetBlocked`]; decisions-log item 246: nothing
    /// waits silently). `seat` is its beacon's seat, `subject` the beacon,
    /// `at` the target's anchor, and `value` the reason's id
    /// ([`crate::mandate::TargetBlocked::id`]) in bits 0-7 and the target's
    /// blueprint ([`crate::tables::StructureKind::id`]) in bits 8-15.
    /// Emitted on a decision tick when an unbought target's reason changes
    /// to one, and so once a wait, not each tick it lasts (a wait that
    /// clears and begins again is told again); and when a row or a settings
    /// edit commits a target on a column the seat already claims with a
    /// different one, in any of its beacons' lists (`column_claimed`;
    /// decisions-log item 247), which is not written. A
    /// target's purchase is `structure_queued`.
    BuildTargetBlocked,
    /// An asset's shot destroyed an asset or killed a commander (S4's slice
    /// 1, the AI play harness's measures; decisions-log item 258). `seat` is
    /// the firer's seat, `subject` the firer, `at` where the victim fell, and
    /// `value` a [`KillingShot`]: the victim, its seat and kind, whether it
    /// was pursuing and whether its seat was attacking the firer's, and the
    /// firer's kind. The victim's seat may be the firer's own: this is how a
    /// friendly kill is told.
    ///
    /// **The killing shot** is the order of the largest amount among the
    /// damage that landed on the victim on the tick it died, dealt by a seat's
    /// asset, with ties to the lowest seat and then the earliest filed (the
    /// rule the attacker memory uses, E12). A death to damage no asset dealt
    /// (a host's, terrain's, a collapse's: a region's fall carries no source,
    /// though it is credited to the seats that cut it) has no killing shot
    /// and no line, so a count of these lines leaves out deaths under a
    /// fallen region.
    KillingShot,
    /// The Ledger entered a Stake at the settlement (S4's slice 2;
    /// `docs/design/holdfast.md`, sections 5 and 6): it may be vouched from
    /// now on. `seat` is the beacon's seat, `subject` the beacon, `at` its
    /// place. Emitted in the tick that opens the recap, after the licence
    /// check's lines, once a Stake, in the beacon table's order, and only for
    /// a Stake no hand has vouched yet (a founding Stake the match setting
    /// vouched is entered and not told). Under the
    /// Warm start match setting every Stake is entered the moment it is
    /// driven, and none is told.
    StakeEntered,
    /// A vouch came onto a Stake's pressed record (S4's slice 2;
    /// `holdfast.md`, section 3, rule 5: every rise is on the record).
    /// `seat` is the beacon's seat, `subject` the beacon, `at` its place, and
    /// `value` how it came ([`crate::holdfast::VouchedBy::id`]: 1 a
    /// Keybearer's press). Emitted when the press row commits, before its
    /// `row_committed` line; a press the record already holds emits none.
    /// The match setting's vouch on a founding Stake is written before the
    /// first tick and told by no line.
    StakeVouched,
    /// A machine skipped a card that would otherwise have acted, because the
    /// card needs a grade above the one in force at its Stake (S4's slice 2;
    /// `holdfast.md`, section 3, rule 3, and section 13). `seat` is the
    /// machine's seat, `subject` the machine, `at` its place, and `value` a
    /// [`CardSkipped`]. Told once when the skipping begins: again only once
    /// the machine has run a beat with no such skip, or skips another card
    /// first.
    CardSkipped,
    /// A machine's challenge ran its time, so a card may read its answer from
    /// now on (S4's slice 2, the AI play harness's measures; decisions-log
    /// item 264; `holdfast.md`, section 4; every gun from M3). `seat` is the
    /// machine's seat, `subject` the machine, `at` its place, and `value` a
    /// [`ChallengeRead`]:
    /// whether the contact answered, and its kind and seat. Told once a
    /// challenge, on the tick it has run the rules table's
    /// `structures.sentry_challenge_ms` and still stands, which is the first
    /// beat any card can read it. A machine puts a challenge only while its
    /// rote holds a card that reads one and Vouched is in force at its
    /// Stake, so this is how a Challenge card is seen to run, whether it then
    /// fires (`fired_on_card`) or stays quiet (which no other line tells).
    ChallengeRead,
    /// A Keybearer put a Stake on its seat's roll by a commission press (S4's
    /// slice 3; `holdfast.md`, sections 6 and 8). `seat` is the beacon's
    /// seat, `subject` the beacon, `at` its place; `value` is 0. Emitted when
    /// the press row commits, before its `row_committed` line; a commission
    /// the record already holds emits none. Private to the seat.
    StakeCommissioned,
    /// A Keybearer took a Stake off its seat's roll by a strike press (S4's
    /// slice 3; `holdfast.md`, section 8). `seat`, `subject`, `at` and
    /// `value` as `stake_commissioned`'s; a strike at a Stake not on the roll
    /// emits none. Private to the seat.
    StakeStruck,
    /// A whole cable was cut (S4's slice 3; `holdfast.md`, section 8: a cut
    /// is a named event; the gateway tells its seat where and what cut it
    /// only where the seat saw it, decisions-log item 288). Told once, on the tick the sim
    /// first finds a column of the run that holds none of the seat's cable;
    /// the Stakes beyond the cut leave that part of the network from the
    /// next tick. `seat` is the cable's seat, `subject` its near end (the
    /// lower beacon id), `at` the first such column from that end, at the
    /// ground's top, and `value` a [`CableCutValue`]: the far end's asset id
    /// ([`crate::knowledge::AssetId::raw`]) in bits 0-31 and, from
    /// decisions-log item 274, what cut it ([`CutCause`]) in bits 32-39, which
    /// a line written before that holds as 0. Private to the seat.
    CableCut,
    /// A cable became whole (S4's slice 3): every column of its run holds the
    /// seat's cable. Told once when it is first laid whole, and again each
    /// time a cut length is re-laid. `seat`, `subject` and `value` as
    /// `cable_cut`'s, and `at` the near end's place. Private to the seat.
    CableWhole,
    /// A gun posted a new mark on its seat's network (S4's slice 3, every gun
    /// from M3; `holdfast.md`, sections 4 and 12): `seat` is the gun's seat,
    /// `subject` the gun (a structure, or the core's beacon), `at` its place,
    /// and `value` a [`ChallengeRead`]: the contact's kind and seat, and the
    /// machine. From M7 the contact may be a structure or a Stake
    /// ([`ContactKind`]). Its first bit is never set: no gun marks one of its
    /// own seat's. Told once a
    /// mark, when the seat first marks the contact; marking it again while
    /// the mark stands tells nothing. Private to the seat.
    MarkPosted,
    /// A build drone laid one voxel of its seat's cable (S4's slice 3, the AI
    /// play harness's measures; decisions-log item 274): the voxel's edit was
    /// filed and its price drawn. `seat` is the drone's seat, `subject` its
    /// home beacon, `at` the voxel, and `value` the ticks the drone waited
    /// at the voxel past its work's end before it filed the edit: 0 when it
    /// filed on the tick its work ended, more when the fund could not yet
    /// cover the price or another seat's walker stood in the voxel. The
    /// work's own time is the rules table's (`structures.cable_ms_per_voxel`).
    /// A voxel laid again after a cut is told again. Private to the seat.
    CableLaid,
    /// A Stake on its seat's roll was set apart (S4's slice 3; `holdfast.md`,
    /// section 8, the speaking rules, and section 3, rule 5; decisions-log
    /// item 274): at the last tick's end its seat's network joined it to
    /// another Stake on the roll, and at this tick's end it does not, while
    /// it stands on the roll with Vouched in force. Its grade in force has
    /// fallen from Commissioned to Vouched. `seat` is the beacon's seat,
    /// `subject` the beacon, `at` its place; `value` is 0. Told in the
    /// tick's cable pass, after the lines that say what changed (a
    /// `cable_cut`, a fall, a strike of the Stake it was joined to); a Stake
    /// struck itself, or fallen, is told by its own line and not by this
    /// one. Private to the seat.
    StakeSetApart,
    /// A Stake on its seat's roll joined its seat's network (S4's slice 3;
    /// decisions-log item 274): at this tick's end the network joins it to
    /// another Stake on the roll, and at the last tick's end it did not. Its
    /// grade in force has risen to Commissioned. `seat`, `subject`, `at` and
    /// `value` as `stake_set_apart`'s. Private to the seat.
    StakeJoined,
    /// A gun's shell landed with its own seat's assets in its blast (M3;
    /// decisions-log item 301: a blast hits everything in it, the seat's own
    /// included, and is told when it does). `seat` is the gun's seat,
    /// `subject` the gun, `at` where the shell landed, and `value` how many of
    /// the seat's own units, structures and beacons the blast held, alive, in
    /// bits 0-15, and the firing weapon ([`crate::tables::Armament::id`]) in
    /// bits 16-23. Told once a shell, on the tick it lands, after its damage
    /// is filed and before `shell_landed`. A demolition charge's blast is
    /// told by its own line and not by this one. Private to the seat.
    BlastHitOwn,
    /// A Keybearer pledged a Stake as a guarantor by an underwrite press (M4,
    /// surety; `holdfast.md`, section 7). `seat` is the beacon's seat,
    /// `subject` the beacon, `at` its place; `value` is 0. Emitted when the
    /// press row commits, before its `row_committed` line; an underwrite the
    /// record already holds emits none. The wards it covers are told from
    /// the tick's end, each by its own `ward_covered`. Private to the seat.
    StakeUnderwritten,
    /// A Stake became a ward (M4, surety): at this tick's end a guarantor's
    /// holding covers it, while it is entered and holds no hand vouch, and
    /// at the last tick's end none did. Its grade in force has risen from
    /// Unkeyed to Vouched. `seat` is the beacon's seat, `subject` the
    /// beacon, `at` its place, and `value` the raw asset id
    /// ([`crate::knowledge::AssetId::raw`]) of the lowest-id guarantor that
    /// covers it. Told in the tick's surety pass, after the cable pass's
    /// lines. A ward that stays covered under another guarantor is told
    /// nothing. Private to the seat.
    WardCovered,
    /// A ward lost its cover (M4, surety; `holdfast.md`, section 7): at the
    /// last tick's end a guarantor's holding covered it, and at this tick's
    /// end none does, while it stands with no hand vouch. Its grade in force
    /// has fallen from Vouched to Unkeyed, so its Challenge cards are skipped
    /// from this tick's end. `seat`, `subject` and `at` as `ward_covered`'s,
    /// and `value` the raw asset id of the guarantor that covered it at the
    /// last tick's end (the lowest-id one, where there were several). A ward
    /// that fell is told by its own line, and one vouched by hand stops being
    /// a ward by the `stake_vouched` line, and neither by this one. Private
    /// to the seat.
    WardDropped,
    /// The Ledger's clean book (M5; `docs/design/study.md`, section 3.3): at
    /// the settlement, a Stake that was online at least one tick of the Push
    /// and never in doubt added `study.clean_book_proof` kept proof to each
    /// of its benches. `seat` the Stake's seat, `subject` the beacon, `at`
    /// its place, and `value` the proof each bench gained. A Stake with no
    /// bench is told nothing. Emitted at the settlement, before the seat's
    /// `proof_entered` lines. Private to the seat.
    BookClean,
    /// A challenge passed (M5; `study.md`, section 3.3): a machine homed to
    /// an online Stake with a bench fired on a contact that had not
    /// answered its challenge, on a beat when none of its shots hit one of
    /// its seat's own; once per machine per stranger per Push. `seat` the
    /// machine's seat, `subject` the machine, `at` the Stake's place, and
    /// `value` the stranger's raw asset id ([`crate::knowledge::AssetId`]) in
    /// bits 0-31, and in bit 32 whether the proof was kept (the Stake was
    /// witnessed) rather than loose. Each of the Stake's benches gained
    /// `study.challenge_proof`. Private to the seat.
    ChallengePassed,
    /// The commander's countersign (M5; `study.md`, sections 3.3 and 3.8):
    /// a scan of an online Stake not yet countersigned this Push. Each
    /// bench moved its loose proof to kept and gained
    /// `study.countersign_proof` kept. `seat`, `subject` and `at` as
    /// `book_clean`'s, and `value` the proof moved and gained over every
    /// bench together, in bits 0-62. A Stake with no bench on an open line
    /// is not countersigned, and nothing is told. Private to the seat.
    StakeCountersigned,
    /// The Ledger entered a seat's proof on a line at the settlement (M5;
    /// `study.md`, section 3.3): its banked proof and every bench's kept and
    /// loose. `seat` the seat; `value` the line's id
    /// ([`crate::study::Line::id`]) in bits 0-7, how many steps the Ledger
    /// granted by it in bits 8-15 (each also told by its own
    /// `licence_awarded`), and the proof entered in bits 16-62. A line that
    /// entered nothing is told nothing. Private to the seat.
    ProofEntered,
    /// A bench went (M5; `study.md`, section 3.3): the last finished House
    /// on its line at its Stake fell, was recycled or was set to another
    /// line. Its kept proof is banked for the seat's line until the
    /// settlement and its loose proof is lost. `seat`, `subject` and `at` as
    /// `book_clean`'s; `value` the line's id in bits 0-7 and the loose proof
    /// lost in bits 8-62. Private to the seat.
    BenchLost,
    /// A machine homed to a Stake with a finished Proving House hit one of
    /// its seat's own (M5; `study.md` sections 3.4 and 4): own fire, which
    /// is no mark against the Stake and changes nothing of its proof, its run
    /// or its clean book, logged by the House and told in the recap. Told
    /// when a card opens fire on a unit of the machine's own seat (beside its
    /// `fired_on_card`), and when a shell of the machine's lands with the
    /// seat's own in its blast (beside its `blast_hit_own`). `seat` is the
    /// machine's seat, `subject` the Stake's beacon, `at` the target's or the
    /// blast's place, and `value` an [`OwnFire`]: the card's place from 1 in
    /// bits 0-7 and its reading ([`crate::rote::Reading::id`]) in bits 8-15,
    /// both 0 for a blast, whose shell does not carry its card; the unit kind
    /// fired on in bits 16-23, 0 for a blast; how many of the seat's own the
    /// hit held in bits 24-39, 1 for a shot; and the machine
    /// ([`machine_bits`]) at bit 40 ([`OWN_FIRE_MACHINE_SHIFT`]). Private to
    /// the seat.
    OwnFire,
    /// A commander finished its work at another seat's machine or key-core
    /// (M6's `tamp0`; `study.md`, section 3.5; [`crate::tamper`]). `seat` is
    /// the commander's, `subject` the machine or the Stake's beacon, `at` its
    /// place and `value` a [`crate::tamper::Stripped`]. It says what was
    /// stripped and never whether a rote was installed there. Private to the
    /// commander's seat: the Stake's own seat learns of a hand by seeing it, or
    /// from its House's log ([`EventKind::MarkedAgainst`]).
    TamperDone,
    /// A commander's work at another seat's machine or key-core broke before
    /// it was done (M6's `tamp0`): it was hit, left reach, withdrew, or the
    /// target fell, or the Push ended. Nothing is applied. `seat` is the
    /// commander's, `subject` the Stake's beacon, `at` the target's place and
    /// `value` a [`crate::tamper::Broken`]: how many ticks of the work were
    /// left and, from `tamp4a`, what broke it. Private to the commander's
    /// seat.
    TamperBroken,
    /// A mark was made against a Stake, which puts it in doubt (M6's `tamp1`;
    /// `study.md`, section 3.4): an enemy commander seen by the seat's sensors
    /// at work on a tampering act there, or its House's log finding a machine
    /// that runs other than the rote installed for it. Made only against a
    /// Stake not already in doubt, so this one line is also the line that says
    /// it fell in doubt. `seat` is the Stake's, `subject` the Stake's beacon,
    /// `at` the machine's or the key-core's place and `value` a
    /// [`crate::tamper::Mark`]. Private to the Stake's seat.
    MarkedAgainst,
    /// A seat's commander scanned its own Stake (M6's `tamp1`; `study.md`,
    /// section 3.8): what it found, which it mended, and whether it ended a
    /// doubt. Told of every scan, one that found nothing among them. `seat` is
    /// the Stake's, `subject` its beacon, `at` its place and `value` a
    /// [`crate::tamper::ScanFound`]. Private to the seat.
    StakeScanned,
    /// News reached a seat of a hand at one of its Stakes (M7's `sense1b3`;
    /// `docs/design/sensing.md`, section 6): an enemy commander at work on a
    /// tampering act there, which a unit or a group out of touch saw and the
    /// seat was told of only now, or which the seat saw at a Stake out of
    /// touch. It is no mark against the Stake: [`EventKind::MarkedAgainst`] says
    /// one was made, and where the news makes one it says it alone. `seat` is the
    /// Stake's, `subject` the Stake's beacon, `at` the machine's or the
    /// key-core's place and `value` a [`NewsLine`] whose detail is a
    /// [`HandReport`]. Private to the seat.
    HandReported,
    /// A seat learned where a cable of its own is cut (M7's `sense1b3`), after
    /// [`EventKind::CableCut`] told it at the cut that the link is down: a
    /// machine of its own saw the bare ground, or brought word of it. `seat` is
    /// the cable's, `subject` its near end, `at` the first column seen bare and
    /// `value` a [`NewsLine`] whose detail is its far end's [`AssetId`], raw.
    /// It says nothing of what cut it, which nobody saw. Private to the seat.
    CutFound,
    /// News reached a seat of a thing of its own that fell out of its sight (M7's
    /// `sense1b3`): a unit or a group out of touch saw it lost. `seat` is
    /// whose it was, `subject` the unit, the structure or the Stake's beacon,
    /// `at` where it fell and `value` a [`NewsLine`] whose detail is its kind's
    /// id in its own table, 0 for a Stake. Private to the seat.
    LossReported,
    /// A Sensor Spire pulsed (M7's `sense1d-pulse`; `docs/design/sensing.md`,
    /// section 6). `seat` is its owner, `subject` the structure, `at` where it
    /// stands and `value` how far the pulse reaches, in whole voxels, which is
    /// the rules table's and the same for every one. It says nothing of what
    /// the pulse found, of who was told, or of when the next is.
    SensorSpirePulsed,
    /// A seat was told of gunfire from roughly one place (M8's `ears1`;
    /// `docs/design/sensing.md`, section 3.6): a machine of its own heard it, or
    /// several did and what they heard was put together, and the squares it may have
    /// come from are few (`sensing.ear_tight_squares`). `seat` is the seat's and
    /// `value` one square of them, the one nearest their middle
    /// ([`crate::air::Square::raw`]). It has no place and no subject: nobody knows
    /// where in the squares, what fired, or whose it was. Private to the seat.
    GunfireHeard,
    /// A seat's Keybearer put a Stake on the air (M8's `voice2a`). `seat` is its owner,
    /// `subject` the Stake, `at` where it stands and `value` how many beats its page has.
    /// Private to the seat.
    StakeOnTheAir,
    /// A seat knows of a call one of its own sets made: the set came back in touch, or home
    /// took the call by radio (M8's `voice2a`). `subject` is the set that says it spoke,
    /// `at` where it spoke and `value` the tick. It never says whether a stranger heard.
    /// Private to the seat.
    OwnCallKnown,
    /// A seat was told one thing by radio, unconfirmed (M8's `voice2a`): at once as home
    /// took the call, or as somebody brought word of one taken elsewhere. `subject` is what
    /// it is about, `at` where that was and `value` a [`NewsLine`] whose detail is what is
    /// said of it ([`crate::say::What::id`]): its other field is how long ago that was seen,
    /// and a time past its 31 bits of milliseconds, longer than any match, is written as the
    /// most it holds. Private to the seat.
    ReportTaken,
    /// A seat was told of a voice on the air from roughly one place (M8's `voice2a`), as
    /// [`EventKind::GunfireHeard`] tells of guns, and by the same rule: `value` is one
    /// square of the few it may have come from. It has no place and no subject: nobody
    /// knows where in the squares, or whose it was. Private to the seat.
    VoicePlaced,
}

/// Where an `own_fire` value writes its machine ([`machine_bits`]).
pub const OWN_FIRE_MACHINE_SHIFT: u32 = 40;

/// What an `own_fire` value holds ([`EventKind::OwnFire`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OwnFire {
    /// The card's place from 1, or 0 for a blast.
    pub card: u8,
    /// The card's reading, or `None` for a blast.
    pub reading: Option<crate::rote::Reading>,
    /// The unit kind fired on, or 0 for a blast.
    pub target_kind: u8,
    /// How many of the seat's own the hit held: 1 for a shot.
    pub own: u16,
    /// The machine that fired.
    pub machine: crate::rote::Machine,
}

impl OwnFire {
    /// The event's value.
    #[must_use]
    pub fn value(self) -> i64 {
        let reading = match self.reading {
            Some(reading) => reading.id(),
            None => 0,
        };
        i64::from(self.card)
            | (i64::from(reading) << 8)
            | (i64::from(self.target_kind) << 16)
            | (i64::from(self.own) << 24)
            | machine_bits(self.machine, OWN_FIRE_MACHINE_SHIFT)
    }

    /// The fields of `value`, or `None` for a value no `own_fire` writes.
    #[must_use]
    pub fn of(value: i64) -> Option<OwnFire> {
        let byte = |shift: u32| u8::try_from((value >> shift) & 0xFF).ok();
        let reading = match byte(8)? {
            0 => None,
            id => Some(crate::rote::Reading::from_id(id)?),
        };
        Some(OwnFire {
            card: byte(0)?,
            reading,
            target_kind: byte(16)?,
            own: u16::try_from((value >> 24) & 0xFFFF).ok()?,
            machine: machine_at(value, OWN_FIRE_MACHINE_SHIFT)?,
        })
    }
}

/// Where a `fired_on_card` value writes its machine ([`machine_bits`]).
pub const FIRED_ON_CARD_MACHINE_SHIFT: u32 = 32;

/// Where a `fired_on_card` value writes its target's kind
/// ([`ContactKind::at`]).
pub const FIRED_ON_CARD_KIND_SHIFT: u32 = 8;

/// Where a `fired_on_card` value writes which class its target is
/// ([`ContactKind::at`]): above the machine and its written bit, in bits every
/// line before M7 holds zero.
pub const FIRED_ON_CARD_CLASS_SHIFT: u32 = 41;

/// What a contact is (M7's `sense1b2`): a unit, a structure or a Stake. The
/// three are told apart by type, so a structure's kind id is never read as a
/// unit's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContactKind {
    /// A unit of this kind.
    Unit(crate::tables::UnitKind),
    /// A structure of this kind.
    Structure(crate::tables::StructureKind),
    /// A Stake: a beacon, which has one kind.
    Stake,
}

impl ContactKind {
    /// The kind's id in its own table: [`crate::tables::UnitKind::id`],
    /// [`crate::tables::StructureKind::id`], and 0 for a Stake.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            ContactKind::Unit(kind) => kind.id(),
            ContactKind::Structure(kind) => kind.id(),
            ContactKind::Stake => 0,
        }
    }

    /// The tag of an asset of this kind
    /// ([`crate::knowledge::AssetId::tag`]).
    #[must_use]
    pub const fn tag(self) -> u8 {
        use crate::knowledge::AssetId;
        match self {
            ContactKind::Unit(_) => AssetId::TAG_UNIT,
            ContactKind::Structure(_) => AssetId::TAG_STRUCTURE,
            ContactKind::Stake => AssetId::TAG_BEACON,
        }
    }

    /// The kind an asset of `tag` and the kind id `id` are, or `None` for a
    /// tag that is no contact's (a wreck's) or an id this build does not name.
    #[must_use]
    pub fn of_tag(tag: u8, id: u8) -> Option<ContactKind> {
        use crate::knowledge::AssetId;
        match tag {
            AssetId::TAG_UNIT => crate::tables::UnitKind::from_id(id).map(ContactKind::Unit),
            AssetId::TAG_STRUCTURE => {
                crate::tables::StructureKind::from_id(id).map(ContactKind::Structure)
            }
            AssetId::TAG_BEACON => (id == 0).then_some(ContactKind::Stake),
            _ => None,
        }
    }

    /// What a line of sight to one standing at `at` is drawn to.
    #[must_use]
    pub const fn target(
        self,
        rules: &crate::rules::RulesTable,
        at: [crate::math::fixed::Fx; 3],
    ) -> crate::sight::Target {
        match self {
            ContactKind::Unit(kind) => crate::sight::Target::unit(rules, kind, at),
            ContactKind::Structure(kind) => crate::sight::Target::structure(rules, kind, at),
            ContactKind::Stake => crate::sight::Target::beacon(rules, at),
        }
    }

    /// The kind as a line's value holds it: its id in the byte at `kind`, and
    /// which of the three it is in the two bits at `class`. Neither bit is a
    /// unit's, so a value written before M7, which holds both zero, still
    /// reads as the unit's it was; the lower is a structure's and the higher a
    /// Stake's.
    #[must_use]
    pub fn bits(self, kind: u32, class: u32) -> i64 {
        let told = match self {
            ContactKind::Unit(_) => 0,
            ContactKind::Structure(_) => 1,
            ContactKind::Stake => 2,
        };
        (i64::from(self.id()) << kind) | (told << class)
    }

    /// The kind a line's `value` holds at `kind` and `class`
    /// ([`ContactKind::bits`]); `None` for both class bits at once, a Stake
    /// with a kind id, or an id this build does not name.
    #[must_use]
    pub fn at(value: i64, kind: u32, class: u32) -> Option<ContactKind> {
        use crate::knowledge::AssetId;
        let id = u8::try_from((value >> kind) & 0xFF).ok()?;
        let tag = match (value >> class) & 3 {
            0 => AssetId::TAG_UNIT,
            1 => AssetId::TAG_STRUCTURE,
            2 => AssetId::TAG_BEACON,
            _ => return None,
        };
        ContactKind::of_tag(tag, id)
    }
}

/// A machine written into a line's value at `shift` (M3; decisions-log item
/// 299): its id ([`crate::rote::Machine::id`], 0 for the core's gun) in the
/// byte at `shift`, and the bit above that byte set to say it is written. A
/// line written before M3 holds neither, and was a Sentry's
/// ([`machine_at`]). `shift` is at most 54, so the value is never negative.
#[must_use]
pub const fn machine_bits(machine: crate::rote::Machine, shift: u32) -> i64 {
    let [id] = machine.id().to_le_bytes();
    let id = i64::from_le_bytes([id, 0, 0, 0, 0, 0, 0, 0]);
    (id << shift) | (1 << (shift + 8))
}

/// The machine a line's value names at `shift` ([`machine_bits`]): a Sentry
/// when the written bit and the byte are both clear, as on every line before
/// M3, and `None` for a byte without its written bit or an id this build
/// does not name.
#[must_use]
pub fn machine_at(value: i64, shift: u32) -> Option<crate::rote::Machine> {
    let id = u8::try_from((value >> shift) & 0xFF).ok()?;
    if (value >> (shift + 8)) & 1 == 0 {
        return (id == 0).then_some(crate::rote::Machine::Structure(
            crate::tables::StructureKind::Sentry,
        ));
    }
    crate::rote::Machine::from_id(id)
}

impl EventKind {
    /// Every kind, in ascending [`EventKind::id`] order.
    pub const ALL: [EventKind; 99] = [
        EventKind::MatchStarted,
        EventKind::LullOpened,
        EventKind::PushStarted,
        EventKind::SegmentEnded,
        EventKind::RecapOpened,
        EventKind::MatchEnded,
        EventKind::BeaconDestroyed,
        EventKind::StructureRuined,
        EventKind::SeatEliminated,
        EventKind::CommanderDied,
        EventKind::UnitSealedIn,
        EventKind::PlanSealed,
        EventKind::StepStarted,
        EventKind::StepCompleted,
        EventKind::StepSkipped,
        EventKind::StepFailed,
        EventKind::RuleFired,
        EventKind::RuleEnded,
        EventKind::ReflexFired,
        EventKind::ReflexCleared,
        EventKind::VisitStarted,
        EventKind::RowCommitted,
        EventKind::VisitEnded,
        EventKind::BeaconPlaced,
        EventKind::FallbackEngaged,
        EventKind::BeaconBrownedOut,
        EventKind::BeaconRevived,
        EventKind::UnitFabricated,
        EventKind::StructureQueued,
        EventKind::StructureCompleted,
        EventKind::OreDelivered,
        EventKind::SalvageDelivered,
        EventKind::BeaconRecycled,
        EventKind::Settled,
        EventKind::KillCredited,
        EventKind::FinalAudit,
        EventKind::RuinBuried,
        EventKind::UnitDestroyed,
        EventKind::StructureDestroyed,
        EventKind::ShellLanded,
        EventKind::WreckLeft,
        EventKind::ReturnedFire,
        EventKind::RetreatAnnounced,
        EventKind::WreckBuried,
        EventKind::RegionCollapsed,
        EventKind::AssetFell,
        EventKind::AssetRepaired,
        EventKind::StructureRecycled,
        EventKind::GroundRefilled,
        EventKind::AreaSurveyed,
        EventKind::EnemyBeaconFound,
        EventKind::SightingRefreshed,
        EventKind::AttackLaunched,
        EventKind::AttackEnded,
        EventKind::ChargePlanted,
        EventKind::ChargeDetonated,
        EventKind::ChargeLost,
        EventKind::LicenceAwarded,
        EventKind::LicenceVoided,
        EventKind::RoteInstalled,
        EventKind::SentryTurned,
        EventKind::FiredOnCard,
        EventKind::BuildTargetBlocked,
        EventKind::KillingShot,
        EventKind::StakeEntered,
        EventKind::StakeVouched,
        EventKind::CardSkipped,
        EventKind::ChallengeRead,
        EventKind::StakeCommissioned,
        EventKind::StakeStruck,
        EventKind::CableCut,
        EventKind::CableWhole,
        EventKind::MarkPosted,
        EventKind::CableLaid,
        EventKind::StakeSetApart,
        EventKind::StakeJoined,
        EventKind::BlastHitOwn,
        EventKind::StakeUnderwritten,
        EventKind::WardCovered,
        EventKind::WardDropped,
        EventKind::BookClean,
        EventKind::ChallengePassed,
        EventKind::StakeCountersigned,
        EventKind::ProofEntered,
        EventKind::BenchLost,
        EventKind::OwnFire,
        EventKind::TamperDone,
        EventKind::TamperBroken,
        EventKind::MarkedAgainst,
        EventKind::StakeScanned,
        EventKind::HandReported,
        EventKind::CutFound,
        EventKind::LossReported,
        EventKind::SensorSpirePulsed,
        EventKind::GunfireHeard,
        EventKind::StakeOnTheAir,
        EventKind::OwnCallKnown,
        EventKind::ReportTaken,
        EventKind::VoicePlaced,
    ];

    /// The wire id. Additive only: never reuse, never renumber.
    #[must_use]
    #[allow(clippy::too_many_lines, reason = "a table: one line a kind of event")]
    pub const fn id(self) -> u8 {
        match self {
            EventKind::MatchStarted => 1,
            EventKind::LullOpened => 2,
            EventKind::PushStarted => 3,
            EventKind::SegmentEnded => 4,
            EventKind::RecapOpened => 5,
            EventKind::MatchEnded => 6,
            EventKind::BeaconDestroyed => 7,
            EventKind::StructureRuined => 8,
            EventKind::SeatEliminated => 9,
            EventKind::CommanderDied => 10,
            // 11 was `commander_respawned`: retired with the defeat rule
            // (nobody comes back), and never reused (AGENTS.md section 5).
            EventKind::UnitSealedIn => 12,
            EventKind::PlanSealed => 13,
            EventKind::StepStarted => 14,
            EventKind::StepCompleted => 15,
            EventKind::StepSkipped => 16,
            EventKind::StepFailed => 17,
            EventKind::RuleFired => 18,
            EventKind::RuleEnded => 19,
            EventKind::ReflexFired => 20,
            EventKind::ReflexCleared => 21,
            EventKind::VisitStarted => 22,
            EventKind::RowCommitted => 23,
            EventKind::VisitEnded => 24,
            EventKind::BeaconPlaced => 25,
            EventKind::FallbackEngaged => 26,
            EventKind::BeaconBrownedOut => 27,
            EventKind::BeaconRevived => 28,
            EventKind::UnitFabricated => 29,
            EventKind::StructureQueued => 30,
            EventKind::StructureCompleted => 31,
            EventKind::OreDelivered => 32,
            EventKind::SalvageDelivered => 33,
            EventKind::BeaconRecycled => 34,
            EventKind::Settled => 35,
            EventKind::KillCredited => 36,
            EventKind::FinalAudit => 37,
            EventKind::RuinBuried => 38,
            EventKind::UnitDestroyed => 39,
            EventKind::StructureDestroyed => 40,
            EventKind::ShellLanded => 41,
            EventKind::WreckLeft => 42,
            EventKind::ReturnedFire => 43,
            EventKind::RetreatAnnounced => 44,
            EventKind::WreckBuried => 45,
            EventKind::RegionCollapsed => 46,
            EventKind::AssetFell => 47,
            EventKind::AssetRepaired => 48,
            EventKind::StructureRecycled => 49,
            EventKind::GroundRefilled => 50,
            EventKind::AreaSurveyed => 51,
            EventKind::EnemyBeaconFound => 52,
            EventKind::SightingRefreshed => 53,
            EventKind::AttackLaunched => 54,
            EventKind::AttackEnded => 55,
            EventKind::ChargePlanted => 56,
            EventKind::ChargeDetonated => 57,
            EventKind::ChargeLost => 58,
            EventKind::LicenceAwarded => 59,
            EventKind::LicenceVoided => 60,
            EventKind::RoteInstalled => 61,
            EventKind::SentryTurned => 62,
            EventKind::FiredOnCard => 63,
            EventKind::BuildTargetBlocked => 64,
            EventKind::KillingShot => 65,
            EventKind::StakeEntered => 66,
            EventKind::StakeVouched => 67,
            EventKind::CardSkipped => 68,
            EventKind::ChallengeRead => 69,
            EventKind::StakeCommissioned => 70,
            EventKind::StakeStruck => 71,
            EventKind::CableCut => 72,
            EventKind::CableWhole => 73,
            EventKind::MarkPosted => 74,
            EventKind::CableLaid => 75,
            EventKind::StakeSetApart => 76,
            EventKind::StakeJoined => 77,
            EventKind::BlastHitOwn => 78,
            EventKind::StakeUnderwritten => 79,
            EventKind::WardCovered => 80,
            EventKind::WardDropped => 81,
            EventKind::BookClean => 82,
            EventKind::ChallengePassed => 83,
            EventKind::StakeCountersigned => 84,
            EventKind::ProofEntered => 85,
            EventKind::BenchLost => 86,
            EventKind::OwnFire => 87,
            EventKind::TamperDone => 88,
            EventKind::TamperBroken => 89,
            EventKind::MarkedAgainst => 90,
            EventKind::StakeScanned => 91,
            EventKind::HandReported => 92,
            EventKind::CutFound => 93,
            EventKind::LossReported => 94,
            EventKind::SensorSpirePulsed => 95,
            EventKind::GunfireHeard => 96,
            EventKind::StakeOnTheAir => 97,
            EventKind::OwnCallKnown => 98,
            EventKind::ReportTaken => 99,
            EventKind::VoicePlaced => 100,
        }
    }

    /// The kind an id names, or `None` for an id this build does not define.
    #[must_use]
    #[allow(clippy::too_many_lines, reason = "a table: one line a kind of event")]
    pub const fn from_id(id: u8) -> Option<EventKind> {
        match id {
            1 => Some(EventKind::MatchStarted),
            2 => Some(EventKind::LullOpened),
            3 => Some(EventKind::PushStarted),
            4 => Some(EventKind::SegmentEnded),
            5 => Some(EventKind::RecapOpened),
            6 => Some(EventKind::MatchEnded),
            7 => Some(EventKind::BeaconDestroyed),
            8 => Some(EventKind::StructureRuined),
            9 => Some(EventKind::SeatEliminated),
            10 => Some(EventKind::CommanderDied),
            12 => Some(EventKind::UnitSealedIn),
            13 => Some(EventKind::PlanSealed),
            14 => Some(EventKind::StepStarted),
            15 => Some(EventKind::StepCompleted),
            16 => Some(EventKind::StepSkipped),
            17 => Some(EventKind::StepFailed),
            18 => Some(EventKind::RuleFired),
            19 => Some(EventKind::RuleEnded),
            20 => Some(EventKind::ReflexFired),
            21 => Some(EventKind::ReflexCleared),
            22 => Some(EventKind::VisitStarted),
            23 => Some(EventKind::RowCommitted),
            24 => Some(EventKind::VisitEnded),
            25 => Some(EventKind::BeaconPlaced),
            26 => Some(EventKind::FallbackEngaged),
            27 => Some(EventKind::BeaconBrownedOut),
            28 => Some(EventKind::BeaconRevived),
            29 => Some(EventKind::UnitFabricated),
            30 => Some(EventKind::StructureQueued),
            31 => Some(EventKind::StructureCompleted),
            32 => Some(EventKind::OreDelivered),
            33 => Some(EventKind::SalvageDelivered),
            34 => Some(EventKind::BeaconRecycled),
            35 => Some(EventKind::Settled),
            36 => Some(EventKind::KillCredited),
            37 => Some(EventKind::FinalAudit),
            38 => Some(EventKind::RuinBuried),
            39 => Some(EventKind::UnitDestroyed),
            40 => Some(EventKind::StructureDestroyed),
            41 => Some(EventKind::ShellLanded),
            42 => Some(EventKind::WreckLeft),
            43 => Some(EventKind::ReturnedFire),
            44 => Some(EventKind::RetreatAnnounced),
            45 => Some(EventKind::WreckBuried),
            46 => Some(EventKind::RegionCollapsed),
            47 => Some(EventKind::AssetFell),
            48 => Some(EventKind::AssetRepaired),
            49 => Some(EventKind::StructureRecycled),
            50 => Some(EventKind::GroundRefilled),
            51 => Some(EventKind::AreaSurveyed),
            52 => Some(EventKind::EnemyBeaconFound),
            53 => Some(EventKind::SightingRefreshed),
            54 => Some(EventKind::AttackLaunched),
            55 => Some(EventKind::AttackEnded),
            56 => Some(EventKind::ChargePlanted),
            57 => Some(EventKind::ChargeDetonated),
            58 => Some(EventKind::ChargeLost),
            59 => Some(EventKind::LicenceAwarded),
            60 => Some(EventKind::LicenceVoided),
            61 => Some(EventKind::RoteInstalled),
            62 => Some(EventKind::SentryTurned),
            63 => Some(EventKind::FiredOnCard),
            64 => Some(EventKind::BuildTargetBlocked),
            65 => Some(EventKind::KillingShot),
            66 => Some(EventKind::StakeEntered),
            67 => Some(EventKind::StakeVouched),
            68 => Some(EventKind::CardSkipped),
            69 => Some(EventKind::ChallengeRead),
            70 => Some(EventKind::StakeCommissioned),
            71 => Some(EventKind::StakeStruck),
            72 => Some(EventKind::CableCut),
            73 => Some(EventKind::CableWhole),
            74 => Some(EventKind::MarkPosted),
            75 => Some(EventKind::CableLaid),
            76 => Some(EventKind::StakeSetApart),
            77 => Some(EventKind::StakeJoined),
            78 => Some(EventKind::BlastHitOwn),
            79 => Some(EventKind::StakeUnderwritten),
            80 => Some(EventKind::WardCovered),
            81 => Some(EventKind::WardDropped),
            82 => Some(EventKind::BookClean),
            83 => Some(EventKind::ChallengePassed),
            84 => Some(EventKind::StakeCountersigned),
            85 => Some(EventKind::ProofEntered),
            86 => Some(EventKind::BenchLost),
            87 => Some(EventKind::OwnFire),
            88 => Some(EventKind::TamperDone),
            89 => Some(EventKind::TamperBroken),
            90 => Some(EventKind::MarkedAgainst),
            91 => Some(EventKind::StakeScanned),
            92 => Some(EventKind::HandReported),
            93 => Some(EventKind::CutFound),
            94 => Some(EventKind::LossReported),
            95 => Some(EventKind::SensorSpirePulsed),
            96 => Some(EventKind::GunfireHeard),
            97 => Some(EventKind::StakeOnTheAir),
            98 => Some(EventKind::OwnCallKnown),
            99 => Some(EventKind::ReportTaken),
            100 => Some(EventKind::VoicePlaced),
            _ => None,
        }
    }

    /// The name a scenario file asserts on: `lower_snake_case`, ASCII, starting
    /// with a letter (item 97; the gateway's `Kind::new` enforces the same
    /// shape on the way out).
    #[must_use]
    #[allow(clippy::too_many_lines, reason = "a table: one line a kind of event")]
    pub const fn name(self) -> &'static str {
        match self {
            EventKind::MatchStarted => "match_started",
            EventKind::LullOpened => "lull_opened",
            EventKind::PushStarted => "push_started",
            EventKind::SegmentEnded => "segment_ended",
            EventKind::RecapOpened => "recap_opened",
            EventKind::MatchEnded => "match_ended",
            EventKind::BeaconDestroyed => "beacon_destroyed",
            EventKind::StructureRuined => "structure_ruined",
            EventKind::SeatEliminated => "seat_eliminated",
            EventKind::CommanderDied => "commander_died",
            EventKind::UnitSealedIn => "unit_sealed_in",
            EventKind::PlanSealed => "plan_sealed",
            EventKind::StepStarted => "step_started",
            EventKind::StepCompleted => "step_completed",
            EventKind::StepSkipped => "step_skipped",
            EventKind::StepFailed => "step_failed",
            EventKind::RuleFired => "rule_fired",
            EventKind::RuleEnded => "rule_ended",
            EventKind::ReflexFired => "reflex_fired",
            EventKind::ReflexCleared => "reflex_cleared",
            EventKind::VisitStarted => "visit_started",
            EventKind::RowCommitted => "row_committed",
            EventKind::VisitEnded => "visit_ended",
            EventKind::BeaconPlaced => "beacon_placed",
            EventKind::FallbackEngaged => "fallback_engaged",
            EventKind::BeaconBrownedOut => "beacon_browned_out",
            EventKind::BeaconRevived => "beacon_revived",
            EventKind::UnitFabricated => "unit_fabricated",
            EventKind::StructureQueued => "structure_queued",
            EventKind::StructureCompleted => "structure_completed",
            EventKind::OreDelivered => "ore_delivered",
            EventKind::SalvageDelivered => "salvage_delivered",
            EventKind::BeaconRecycled => "beacon_recycled",
            EventKind::Settled => "settled",
            EventKind::KillCredited => "kill_credited",
            EventKind::FinalAudit => "final_audit",
            EventKind::RuinBuried => "ruin_buried",
            EventKind::UnitDestroyed => "unit_destroyed",
            EventKind::StructureDestroyed => "structure_destroyed",
            EventKind::ShellLanded => "shell_landed",
            EventKind::WreckLeft => "wreck_left",
            EventKind::ReturnedFire => "returned_fire",
            EventKind::RetreatAnnounced => "retreat_announced",
            EventKind::WreckBuried => "wreck_buried",
            EventKind::RegionCollapsed => "region_collapsed",
            EventKind::AssetFell => "asset_fell",
            EventKind::AssetRepaired => "asset_repaired",
            EventKind::StructureRecycled => "structure_recycled",
            EventKind::GroundRefilled => "ground_refilled",
            EventKind::AreaSurveyed => "area_surveyed",
            EventKind::EnemyBeaconFound => "enemy_beacon_found",
            EventKind::SightingRefreshed => "sighting_refreshed",
            EventKind::AttackLaunched => "attack_launched",
            EventKind::AttackEnded => "attack_ended",
            EventKind::ChargePlanted => "charge_planted",
            EventKind::ChargeDetonated => "charge_detonated",
            EventKind::ChargeLost => "charge_lost",
            EventKind::LicenceAwarded => "licence_awarded",
            EventKind::LicenceVoided => "licence_voided",
            EventKind::RoteInstalled => "rote_installed",
            EventKind::SentryTurned => "sentry_turned",
            EventKind::FiredOnCard => "fired_on_card",
            EventKind::BuildTargetBlocked => "build_target_blocked",
            EventKind::KillingShot => "killing_shot",
            EventKind::StakeEntered => "stake_entered",
            EventKind::StakeVouched => "stake_vouched",
            EventKind::CardSkipped => "card_skipped",
            EventKind::ChallengeRead => "challenge_read",
            EventKind::StakeCommissioned => "stake_commissioned",
            EventKind::StakeStruck => "stake_struck",
            EventKind::CableCut => "cable_cut",
            EventKind::CableWhole => "cable_whole",
            EventKind::MarkPosted => "mark_posted",
            EventKind::CableLaid => "cable_laid",
            EventKind::StakeSetApart => "stake_set_apart",
            EventKind::StakeJoined => "stake_joined",
            EventKind::BlastHitOwn => "blast_hit_own",
            EventKind::StakeUnderwritten => "stake_underwritten",
            EventKind::WardCovered => "ward_covered",
            EventKind::WardDropped => "ward_dropped",
            EventKind::BookClean => "book_clean",
            EventKind::ChallengePassed => "challenge_passed",
            EventKind::StakeCountersigned => "stake_countersigned",
            EventKind::ProofEntered => "proof_entered",
            EventKind::BenchLost => "bench_lost",
            EventKind::OwnFire => "own_fire",
            EventKind::TamperDone => "tamper_done",
            EventKind::TamperBroken => "tamper_broken",
            EventKind::MarkedAgainst => "marked_against",
            EventKind::StakeScanned => "stake_scanned",
            EventKind::HandReported => "hand_reported",
            EventKind::CutFound => "cable_cut_found",
            EventKind::LossReported => "loss_reported",
            EventKind::SensorSpirePulsed => "sensor_spire_pulsed",
            EventKind::GunfireHeard => "gunfire_heard",
            EventKind::StakeOnTheAir => "stake_on_the_air",
            EventKind::OwnCallKnown => "own_call_known",
            EventKind::ReportTaken => "report_taken",
            EventKind::VoicePlaced => "voice_placed",
        }
    }

    /// The kind a name spells, or `None` when nothing does.
    ///
    /// The other half of [`EventKind::name`], so a scenario file's string can
    /// be resolved once, at load, rather than compared per event.
    #[must_use]
    pub fn from_name(name: &str) -> Option<EventKind> {
        EventKind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// What a `killing_shot` line's value holds ([`EventKind::KillingShot`];
/// decisions-log item 258).
///
/// The layout: the victim's [`AssetId`] raw value in bits 0-31, its seat in
/// bits 32-39, its kind in bits 40-47 (a unit's [`crate::tables::UnitKind`]
/// id, a structure's [`crate::tables::StructureKind`] id, 0 for a beacon;
/// the victim's id says which table; no kind id is 0), the firer's kind in
/// bits 48-55 (read the same way from the line's `subject`, 0 for a beacon
/// or a firer gone before its shot landed), whether the victim was pursuing in bit 56, and
/// whether the victim's seat was attacking the firer's in bit 57. Bits 58-63
/// are zero, so the value is never negative.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KillingShot {
    /// What was destroyed, or the commander killed.
    pub victim: AssetId,
    /// Its seat.
    pub victim_seat: SeatId,
    /// Its kind, read by its id's table, or `None` for a beacon, which has
    /// none.
    pub victim_kind: Option<NonZeroU8>,
    /// The firer's kind, read by the firer's id's table, or `None` for a
    /// beacon and for a firer whose row had gone when its shot landed.
    pub firer_kind: Option<NonZeroU8>,
    /// Whether the victim was pursuing: a unit out with its Attack beacon's
    /// launched force, or a guard (any unit but a picket's scout) of a Defend
    /// beacon whose guards had a quarry. A unit answering fire from where it
    /// stands is not pursuing.
    pub victim_pursuing: bool,
    /// Whether the victim's seat had an Attack beacon whose launched force
    /// was going after the firer's seat: one of its beacons or its commander,
    /// or a voxel inside the sphere of one of its live beacons. A force still
    /// gathering is not attacking.
    pub victim_attacking: bool,
}

impl KillingShot {
    const SEAT_SHIFT: u32 = 32;
    const VICTIM_KIND_SHIFT: u32 = 40;
    const FIRER_KIND_SHIFT: u32 = 48;
    const PURSUING_BIT: i64 = 1 << 56;
    const ATTACKING_BIT: i64 = 1 << 57;
    /// The bits a value may hold.
    const USED: i64 = (1 << 58) - 1;

    /// The line's value.
    #[must_use]
    pub fn value(self) -> i64 {
        let mut value = i64::from(self.victim.raw())
            | (i64::from(self.victim_seat.raw()) << Self::SEAT_SHIFT)
            | (Self::kind_byte(self.victim_kind) << Self::VICTIM_KIND_SHIFT)
            | (Self::kind_byte(self.firer_kind) << Self::FIRER_KIND_SHIFT);
        if self.victim_pursuing {
            value |= Self::PURSUING_BIT;
        }
        if self.victim_attacking {
            value |= Self::ATTACKING_BIT;
        }
        value
    }

    /// A kind's byte in the layout: its id, or 0 for none, which no kind id
    /// is.
    fn kind_byte(kind: Option<NonZeroU8>) -> i64 {
        match kind {
            Some(kind) => i64::from(kind.get()),
            None => 0,
        }
    }

    /// The fields a line's value holds, or `None` for a value with a bit set
    /// that no field uses (a negative one among them).
    #[must_use]
    pub fn of_value(value: i64) -> Option<KillingShot> {
        if value & !Self::USED != 0 {
            return None;
        }
        let byte = |shift: u32| u8::try_from((value >> shift) & 0xff).ok();
        Some(KillingShot {
            victim: AssetId::new(u32::try_from(value & 0xffff_ffff).ok()?),
            victim_seat: SeatId::new(byte(Self::SEAT_SHIFT)?),
            victim_kind: NonZeroU8::new(byte(Self::VICTIM_KIND_SHIFT)?),
            firer_kind: NonZeroU8::new(byte(Self::FIRER_KIND_SHIFT)?),
            victim_pursuing: value & Self::PURSUING_BIT != 0,
            victim_attacking: value & Self::ATTACKING_BIT != 0,
        })
    }
}

/// What an `enemy_beacon_found` or a `sighting_refreshed` line's value holds
/// ([`EventKind::EnemyBeaconFound`], [`EventKind::SightingRefreshed`]; M7's
/// `sense1b2`; `docs/design/sensing.md`, section 7: a line keeps when a thing
/// was seen and when the seat was told).
///
/// The layout: the age of the memory the look replaced in bits 0-31, and the
/// time from the look's seeing to its telling in bits 32-62, both in game
/// milliseconds. A line written before this one holds the first alone, so it
/// reads as told as it was seen. Bit 63 is zero, so the value is never
/// negative.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SightingLine {
    /// How old the memory the look replaced was when the look was taken; 0
    /// for an enemy beacon found, which replaced none.
    pub replaced_ms: u32,
    /// How long after the look was taken the seat was told it: 0 for a look a
    /// sensor in touch took, and the walk home for one a unit carried.
    pub carried_ms: u32,
}

impl SightingLine {
    const CARRIED_SHIFT: u32 = 32;
    /// The most a carried time writes: 31 bits, so the value is never
    /// negative. No match lasts so long (`Ms` is an `i32`).
    const CARRIED_MAX: i64 = 0x7fff_ffff;

    /// The line of a look taken `replaced` ticks after the memory it replaced
    /// and told `carried` ticks after it was taken.
    #[must_use]
    pub fn of_ticks(replaced: u32, carried: u32) -> SightingLine {
        SightingLine {
            replaced_ms: whole_ms(replaced),
            carried_ms: whole_ms(carried),
        }
    }

    /// The line's value.
    #[must_use]
    pub fn value(self) -> i64 {
        // E7: rule: a carried time past 31 bits of milliseconds is written as the most the layout holds, longer than any match
        let carried = i64::from(self.carried_ms).min(Self::CARRIED_MAX);
        i64::from(self.replaced_ms) | (carried << Self::CARRIED_SHIFT)
    }

    /// The fields a line's value holds, or `None` for a negative value, which
    /// no line writes.
    #[must_use]
    pub fn of_value(value: i64) -> Option<SightingLine> {
        if value < 0 {
            return None;
        }
        Some(SightingLine {
            replaced_ms: u32::try_from(value & 0xffff_ffff).ok()?,
            carried_ms: u32::try_from(value >> Self::CARRIED_SHIFT).ok()?,
        })
    }
}

/// `ticks` of game time in whole milliseconds.
fn whole_ms(ticks: u32) -> u32 {
    let ms = crate::math::quantity::Ms::from_ticks(ticks).raw();
    // E7: cannot miss: `Ms::from_ticks` is of a tick count, so it is never negative; past `i32::MAX` ms, longer than any match, it saturates
    u32::try_from(ms).unwrap_or(0)
}

/// `ticks` of game time as a value's bits 32-62 carry it, in milliseconds: how
/// long a line was carried before its seat was told.
pub(crate) fn carried_bits(ticks: u32) -> i64 {
    SightingLine::of_ticks(0, ticks).value()
}

/// What a line of news told holds ([`EventKind::HandReported`],
/// [`EventKind::CutFound`], [`EventKind::LossReported`]; M7's `sense1b3`; and M8's
/// [`EventKind::ReportTaken`]).
///
/// The layout is a [`SightingLine`]'s: the kind's own detail in bits 0-31, and
/// the time from the news's seeing to its telling in bits 32-62, in game
/// milliseconds. Bit 63 is zero, so the value is never negative.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NewsLine {
    /// The kind's own detail, as the kind documents it.
    pub detail: u32,
    /// How long after it was seen the seat was told: 0 for what a machine in
    /// touch saw, and the walk home for what one out of touch carried.
    pub carried_ms: u32,
}

impl NewsLine {
    /// The line of news of `detail`, told `carried` ticks after it was seen.
    #[must_use]
    pub fn of_ticks(detail: u32, carried: u32) -> NewsLine {
        NewsLine {
            detail,
            carried_ms: whole_ms(carried),
        }
    }

    /// The line's value.
    #[must_use]
    pub fn value(self) -> i64 {
        SightingLine {
            replaced_ms: self.detail,
            carried_ms: self.carried_ms,
        }
        .value()
    }

    /// The fields a line's value holds, or `None` for a negative value, which
    /// no line writes.
    #[must_use]
    pub fn of_value(value: i64) -> Option<NewsLine> {
        let line = SightingLine::of_value(value)?;
        Some(NewsLine {
            detail: line.replaced_ms,
            carried_ms: line.carried_ms,
        })
    }
}

/// Whose hand was seen, and at which machine: a `hand_reported` line's detail
/// ([`EventKind::HandReported`]), the machine's kind id in bits 0-7, zero for the
/// key-core, and the commander's seat plus one in bits 8-15. The rest is zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HandReport {
    /// Whose commander.
    pub by: SeatId,
    /// The machine it worked at, or `None` for the key-core.
    pub machine: Option<crate::tables::StructureKind>,
}

impl HandReport {
    /// The detail's bits.
    #[must_use]
    pub fn detail(self) -> u32 {
        let machine = self.machine.map_or(0, |machine| u32::from(machine.id()));
        machine | ((u32::from(self.by.raw()) + 1) << 8)
    }

    /// The detail read back; `None` when it names no seat, a kind that runs no
    /// rote, or holds bits the layout does not use.
    #[must_use]
    pub fn of_detail(detail: u32) -> Option<HandReport> {
        let [kind, seat, 0, 0] = detail.to_le_bytes() else {
            return None;
        };
        let machine = match kind {
            0 => None,
            id => {
                let kind = crate::tables::StructureKind::from_id(id)?;
                Some(crate::rote::Machine::of_kind(kind).map(|_| kind)?)
            }
        };
        let by = SeatId::new(seat.checked_sub(1)?);
        by.is_some().then_some(HandReport { by, machine })
    }
}

/// One thing that happened, at one tick.
///
/// Ordered by `(tick, seq)`, which is a total order because `seq` is unique
/// within a tick (item 62's convention: every ordering key ends in something
/// unique).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Event {
    /// The tick it happened on.
    pub tick: Tick,
    /// Where it sits within that tick, from zero, in emission order.
    pub seq: u32,
    /// What happened.
    pub kind: EventKind,
    /// Whose it is, when it belongs to a seat. `None` for a match-wide event
    /// and for anything that has become neutral.
    pub seat: Option<SeatId>,
    /// What it is about, when it is about one thing.
    pub subject: Option<AssetId>,
    /// Where it happened, when it happened somewhere. The gateway's fog filter
    /// decides visibility from this, so an event about a place carries one.
    pub at: Option<Position>,
    /// A kind-specific number; each variant of [`EventKind`] documents its own.
    /// Zero when the kind carries none.
    pub value: i64,
    /// The Stake a late line was told at (M7's `sense1b3`): the one a unit came
    /// home to, or a commander stood by, with it. `None` for a line told as it
    /// happened, by a cable that joined, or by a commander in the field.
    /// Neither hashed nor saved, as nothing of an event is.
    pub told_at: Option<BeaconId>,
    /// The unit that knows of it, where that is not its subject (M7's
    /// `sense1b3`): the scout that took an area's last cell, or that took or
    /// carried a find; a living member of the force an attack was. `None` for
    /// every other line, for one of those that no unit is left to bring, and for
    /// a find of a cut-off group's, which any of its sensors may have made.
    /// Neither hashed nor saved.
    pub knower: Option<UnitId>,
}

/// One event under construction.
///
/// A builder rather than a seven-argument `emit`, because five of those seven
/// arguments are optional and adjacent, and a positional list that long is how
/// a seat id ends up in the subject slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Emission {
    kind: EventKind,
    seat: Option<SeatId>,
    subject: Option<AssetId>,
    at: Option<Position>,
    value: i64,
    told_at: Option<BeaconId>,
    knower: Option<UnitId>,
    /// Whether [`Emission::subject_of`] was handed an id that names nothing.
    subject_refused: bool,
}

impl Emission {
    /// An event of `kind`, about nothing in particular.
    pub(crate) const fn of(kind: EventKind) -> Emission {
        Emission {
            kind,
            seat: None,
            subject: None,
            at: None,
            value: 0,
            told_at: None,
            knower: None,
            subject_refused: false,
        }
    }

    /// The Stake a late line was told at ([`Event::told_at`]).
    pub(crate) const fn told_at(mut self, stake: Option<BeaconId>) -> Emission {
        self.told_at = stake;
        self
    }

    /// The unit that knows of it ([`Event::knower`]).
    pub(crate) const fn knower(mut self, unit: Option<UnitId>) -> Emission {
        self.knower = unit;
        self
    }

    /// Whether the event was meant to name an asset and was handed an id that
    /// names none ([`Emission::subject_of`]).
    pub(crate) const fn subject_refused(&self) -> bool {
        self.subject_refused
    }

    /// Whose it is.
    pub(crate) const fn seat(mut self, seat: SeatId) -> Emission {
        self.seat = Some(seat);
        self
    }

    /// What it is about.
    pub(crate) const fn subject(mut self, subject: AssetId) -> Emission {
        self.subject = Some(subject);
        self
    }

    /// The asset the event is about, from an id that may name nothing: a
    /// sentinel or an id outside the layout leaves the event with no subject
    /// (S2's plan, E1: `AssetId::of_*` refuses a sentinel rather than masking
    /// it). Events are derived output, never hashed, and every emitter hands
    /// over the id of an asset it has just read from its row, so the refusal
    /// is not reached in a legal world.
    pub(crate) const fn subject_of(
        mut self,
        subject: Result<AssetId, crate::ids::IdError>,
    ) -> Emission {
        match subject {
            Ok(subject) => self.subject = Some(subject),
            // Counted when the world emits it (`World::emit`), never silent.
            Err(_) => self.subject_refused = true,
        }
        self
    }

    /// Where it happened.
    pub(crate) const fn at(mut self, at: Position) -> Emission {
        self.at = Some(at);
        self
    }

    /// The kind's own number.
    pub(crate) const fn value(mut self, value: i64) -> Emission {
        self.value = value;
        self
    }
}

/// A fixed-capacity, ordered sink for one tick's events.
///
/// Derived output: see the module docs for why it is not hashed, not
/// snapshotted and not in the goldens.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EventBus {
    events: crate::reserved::Reserved<Event>,
    capacity: usize,
    /// The tick `seq` is currently counting within.
    tick: Tick,
    /// The next sequence number for [`EventBus::tick`].
    seq: u32,
    emitted: u64,
    dropped: u64,
}

impl EventBus {
    /// A bus holding `capacity` events between drains, allocated once.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> EventBus {
        EventBus {
            events: crate::reserved::Reserved::with_capacity(capacity),
            capacity,
            tick: Tick::ZERO,
            seq: 0,
            emitted: 0,
            dropped: 0,
        }
    }

    /// Everything emitted since the last drain, in `(tick, seq)` order.
    #[must_use]
    pub fn as_slice(&self) -> &[Event] {
        &self.events
    }

    /// How many events are waiting.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether none are waiting.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// How many the bus will hold before it starts dropping.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Take the waiting events out, keeping the allocation.
    ///
    /// The sequence counter is **not** reset: it belongs to the tick, not to
    /// the drain, so a host that drains twice within one tick still gets a
    /// strictly increasing `seq`.
    pub fn clear(&mut self) {
        self.events.clear();
    }

    /// Empty the bus and re-anchor it on `tick`, with `seq` back at zero.
    ///
    /// What a **restore** does, as against a drain. A drain leaves the anchor
    /// alone because the tick has not changed; a restore replaces the world, so
    /// leaving the anchor alone would carry the *receiving* world's history into
    /// the resumed feed — the same snapshot resumed in two runners would emit
    /// the same event under two different `seq` values whenever the receiving
    /// bus happened to be anchored on the restored tick. The feed after a
    /// restore is then a function of the restored state and of nothing else,
    /// which is what `a_restore_re_anchors_the_feed_so_two_resumes_agree`
    /// asserts.
    ///
    /// It does not make the bus survive a save — see the module docs: a
    /// resumed match's bus starts empty, by decision. The feed a seat reads is
    /// the gateway's, and its save carries the last Push's lines.
    pub(crate) fn reset(&mut self, tick: Tick) {
        self.events.clear();
        self.tick = tick;
        self.seq = 0;
    }

    /// How many events have ever been emitted, drops included.
    #[must_use]
    pub const fn emitted(&self) -> u64 {
        self.emitted
    }

    /// How many events have ever been dropped for want of room.
    ///
    /// Non-zero means a scenario assertion may be looking at an incomplete
    /// feed. It never means the sim diverged.
    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Record `emission` as having happened at `tick`. `false` when the bus was
    /// full and the event was dropped.
    ///
    /// Crate-internal: the sim's phases and its runner are the only emitters,
    /// so nothing outside can put a line in a seat's feed.
    pub(crate) fn emit(&mut self, tick: Tick, emission: Emission) -> bool {
        if tick != self.tick {
            self.tick = tick;
            self.seq = 0;
        }
        self.emitted = self.emitted.saturating_add(1);
        if self.events.len() >= self.capacity {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }
        self.events.push(Event {
            tick,
            seq: self.seq,
            kind: emission.kind,
            seat: emission.seat,
            subject: emission.subject,
            at: emission.at,
            value: emission.value,
            told_at: emission.told_at,
            knower: emission.knower,
        });
        self.seq = self.seq.saturating_add(1);
        true
    }

    /// The raider `fallen` fell on `tick`, and `next` of its party, or nobody, is the
    /// one left who knows how the raid went: each line of this tick that `fallen` was
    /// to bring ([`Event::knower`]) is `next`'s.
    pub(crate) fn hand_on(&mut self, tick: Tick, fallen: UnitId, next: Option<UnitId>) {
        let lines = self.events.iter_mut().rev();
        for event in lines.take_while(|event| event.tick == tick) {
            let of_the_raid = matches!(event.kind, EventKind::AttackEnded | EventKind::ChargeLost);
            if of_the_raid && event.knower == Some(fallen) {
                event.knower = next;
            }
        }
    }
}

/// What a `card_skipped` line's value holds ([`EventKind::CardSkipped`];
/// S4's slice 2, decisions-log item 259).
///
/// The layout: the card's place in its rote from 1 in bits 0-7, the grade the
/// card needs ([`crate::holdfast::Grade::id`]) in bits 8-15, the grade in
/// force at the machine's Stake in bits 16-23, the kind of the contact the
/// card would have acted on ([`crate::tables::UnitKind::id`]) in bits 24-31,
/// that contact's seat in bits 32-39 and, from M3, the machine in bits 40-48
/// ([`machine_bits`]; a line without them is a Sentry's). Bits 49-63 are
/// zero, so the value is never negative.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CardSkipped {
    /// The card's place in its rote, from 1.
    pub place: u8,
    /// The grade the card needs.
    pub needs: crate::holdfast::Grade,
    /// The grade in force at the machine's Stake.
    pub in_force: crate::holdfast::Grade,
    /// The kind of the contact the card would have acted on.
    pub contact_kind: u8,
    /// That contact's seat.
    pub contact_seat: SeatId,
    /// The machine that skipped it (M3).
    pub machine: crate::rote::Machine,
}

impl CardSkipped {
    /// Where the value writes its machine ([`machine_bits`]).
    const MACHINE_SHIFT: u32 = 40;

    /// The bits a value may hold.
    const USED: i64 = (1 << 49) - 1;

    /// The line's value.
    #[must_use]
    pub fn value(self) -> i64 {
        i64::from(self.place)
            | (i64::from(self.needs.id()) << 8)
            | (i64::from(self.in_force.id()) << 16)
            | (i64::from(self.contact_kind) << 24)
            | (i64::from(self.contact_seat.raw()) << 32)
            | machine_bits(self.machine, Self::MACHINE_SHIFT)
    }

    /// The value a line carries, read back; `None` when it holds bits the
    /// layout does not use, place 0 or a grade this build does not define.
    #[must_use]
    pub fn of_value(value: i64) -> Option<CardSkipped> {
        if value & !Self::USED != 0 {
            return None;
        }
        let byte = |shift: u32| u8::try_from((value >> shift) & 0xFF).ok();
        let place = byte(0).filter(|place| *place != 0)?;
        Some(CardSkipped {
            place,
            needs: crate::holdfast::Grade::from_id(byte(8)?)?,
            in_force: crate::holdfast::Grade::from_id(byte(16)?)?,
            contact_kind: byte(24)?,
            contact_seat: SeatId::new(byte(32)?),
            machine: machine_at(value, Self::MACHINE_SHIFT)?,
        })
    }
}

/// What a `unit_fabricated` line's value says (M5's `study1k`): the unit's
/// kind ([`crate::tables::UnitKind::id`]) in bits 0-7, as every line before
/// it, and whether it carries the kin tag in bit 8, which an older line
/// holds zero, so a line written before the tag decodes as an untagged unit
/// of its kind. Bits 9-63 are zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fabricated {
    /// The unit's kind.
    pub kind: crate::tables::UnitKind,
    /// Whether it carries its seat's kin tag.
    pub tagged: bool,
}

impl Fabricated {
    /// The bit that says the unit is tagged.
    const TAGGED: i64 = 1 << 8;

    /// The line's value.
    #[must_use]
    pub fn encode(self) -> i64 {
        let tagged = if self.tagged { Self::TAGGED } else { 0 };
        i64::from(self.kind.id()) | tagged
    }

    /// The value a line carries, read back; `None` when it holds bits the
    /// layout does not use or names no kind.
    #[must_use]
    pub fn of_value(value: i64) -> Option<Fabricated> {
        if value & !(0xFF | Self::TAGGED) != 0 {
            return None;
        }
        let kind = u8::try_from(value & 0xFF).ok()?;
        Some(Fabricated {
            kind: crate::tables::UnitKind::from_id(kind)?,
            tagged: value & Self::TAGGED != 0,
        })
    }
}

/// What a `challenge_read` line's value holds ([`EventKind::ChallengeRead`];
/// decisions-log item 264), and a `mark_posted` line's
/// ([`EventKind::MarkPosted`]).
///
/// The layout: 1 in bit 0 when the contact answered (it is of the machine's
/// own seat) and 0 when it did not, the contact's kind in bits 8-15 with, from
/// M7, which of a unit, a structure (bit 1) and a Stake (bit 2) it is
/// ([`ContactKind::bits`]), its seat in bits 16-23 and, from M3, the machine
/// in bits 24-32 ([`machine_bits`]; a line without them is a Sentry's). A line
/// written before M7 holds bits 1 and 2 zero and is a unit's. Bits 3-7 and
/// 33-63 are zero, so the value is never negative.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChallengeRead {
    /// Whether the contact answered.
    pub answered: bool,
    /// What the contact is: always a unit on a `challenge_read` line, since
    /// only a unit is challenged.
    pub contact: ContactKind,
    /// The contact's seat.
    pub contact_seat: SeatId,
    /// The machine that read it (M3).
    pub machine: crate::rote::Machine,
}

impl ChallengeRead {
    /// Where the value writes its machine ([`machine_bits`]).
    const MACHINE_SHIFT: u32 = 24;

    /// Where the value writes the contact's kind and which class it is
    /// ([`ContactKind::bits`]).
    const KIND_SHIFT: u32 = 8;
    /// See [`ChallengeRead::KIND_SHIFT`].
    const CLASS_SHIFT: u32 = 1;

    /// The bits a value may hold.
    const USED: i64 = 0b111 | (0xFFFF << 8) | (0x1FF << 24);

    /// The line's value.
    #[must_use]
    pub fn value(self) -> i64 {
        i64::from(self.answered)
            | self.contact.bits(Self::KIND_SHIFT, Self::CLASS_SHIFT)
            | (i64::from(self.contact_seat.raw()) << 16)
            | machine_bits(self.machine, Self::MACHINE_SHIFT)
    }

    /// The value a line carries, read back; `None` when it holds bits the
    /// layout does not use or a contact this build does not name.
    #[must_use]
    pub fn of_value(value: i64) -> Option<ChallengeRead> {
        if value & !Self::USED != 0 {
            return None;
        }
        let byte = |shift: u32| u8::try_from((value >> shift) & 0xFF).ok();
        Some(ChallengeRead {
            answered: value & 1 == 1,
            contact: ContactKind::at(value, Self::KIND_SHIFT, Self::CLASS_SHIFT)?,
            contact_seat: SeatId::new(byte(16)?),
            machine: machine_at(value, Self::MACHINE_SHIFT)?,
        })
    }
}

/// What cut a cable ([`EventKind::CableCut`]; decisions-log item 274; S4's
/// plan, section 7: "cuts by cause"). Read from the voxel edits the tick
/// applied: the first that reached the cut's column, by its kind and its
/// seat, an edit whose centre lies on the cable's run coming before one that
/// reached the column from off it. No seat can see another's cable
/// (`holdfast.md`, section 8), so **aimed** means the edit landed on the
/// cable's line, not that its seat knew the cable was there.
///
/// The id is a line's value's bits 32-39 and is additive only: a new cause
/// takes a new id, and 0 is a line written before causes were told.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CutCause {
    /// Another seat's edit centred on the cable's run: its drones' dig in
    /// that column, its shell landing on the run, or its charge set there.
    EnemyAimed,
    /// Another seat's shell or charge whose blast reached the cut's column
    /// from off the run.
    EnemyStray,
    /// The cable's own seat's shell or charge.
    OwnBlast,
    /// The cable's own seat's drones' dig in that column.
    OwnDig,
    /// No edit of the tick reached the column: the ground under it fell
    /// (a region's collapse).
    Collapse,
    /// An edit that is no seat's.
    NoSeat,
}

impl CutCause {
    /// Every cause, in ascending [`CutCause::id`] order.
    pub const ALL: [CutCause; 6] = [
        CutCause::EnemyAimed,
        CutCause::EnemyStray,
        CutCause::OwnBlast,
        CutCause::OwnDig,
        CutCause::Collapse,
        CutCause::NoSeat,
    ];

    /// The id a line carries. Additive only: never reuse, never renumber.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            CutCause::EnemyAimed => 1,
            CutCause::EnemyStray => 2,
            CutCause::OwnBlast => 3,
            CutCause::OwnDig => 4,
            CutCause::Collapse => 5,
            CutCause::NoSeat => 6,
        }
    }

    /// The cause an id names, or `None` for 0 and for an id this build does
    /// not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<CutCause> {
        match id {
            1 => Some(CutCause::EnemyAimed),
            2 => Some(CutCause::EnemyStray),
            3 => Some(CutCause::OwnBlast),
            4 => Some(CutCause::OwnDig),
            5 => Some(CutCause::Collapse),
            6 => Some(CutCause::NoSeat),
            _ => None,
        }
    }

    /// The cause's name in the tally and the words: `lower_snake_case`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CutCause::EnemyAimed => "enemy_aimed",
            CutCause::EnemyStray => "enemy_stray",
            CutCause::OwnBlast => "own_blast",
            CutCause::OwnDig => "own_dig",
            CutCause::Collapse => "collapse",
            CutCause::NoSeat => "no_seat",
        }
    }
}

/// What a `cable_cut` line's value holds ([`EventKind::CableCut`]).
///
/// The layout: the far end's [`AssetId`] raw value in bits 0-31 and the
/// cause's id ([`CutCause::id`]) in bits 32-39, 0 in a line written before
/// decisions-log item 274. Bits 40-63 are zero, so the value is never
/// negative.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CableCutValue {
    /// The cable's far end.
    pub far: AssetId,
    /// What cut it, or `None` in a line that does not say.
    pub cause: Option<CutCause>,
}

impl CableCutValue {
    /// The bits a value may hold.
    const USED: i64 = (1 << 40) - 1;

    /// The line's value.
    #[must_use]
    pub fn value(self) -> i64 {
        let cause = self.cause.map_or(0, CutCause::id);
        i64::from(self.far.raw()) | (i64::from(cause) << 32)
    }

    /// The value a line carries, read back; `None` when it holds bits the
    /// layout does not use, or a cause id this build does not define.
    #[must_use]
    pub fn of_value(value: i64) -> Option<CableCutValue> {
        if value & !Self::USED != 0 {
            return None;
        }
        let far = AssetId::new(u32::try_from(value & 0xFFFF_FFFF).ok()?);
        let id = u8::try_from((value >> 32) & 0xFF).ok()?;
        let cause = match id {
            0 => None,
            id => Some(CutCause::from_id(id)?),
        };
        Some(CableCutValue { far, cause })
    }
}

#[cfg(test)]
mod tests {
    use super::{Emission, EventBus, EventKind};
    use crate::math::quantity::Tick;

    #[test]
    fn a_sequence_counts_within_a_tick_and_restarts_at_the_next() {
        let mut bus = EventBus::with_capacity(8);
        bus.emit(Tick::new(3), Emission::of(EventKind::PushStarted));
        bus.emit(Tick::new(3), Emission::of(EventKind::UnitSealedIn));
        bus.emit(Tick::new(4), Emission::of(EventKind::UnitSealedIn));

        let seen: Vec<(u32, u32)> = bus
            .as_slice()
            .iter()
            .map(|event| (event.tick.raw(), event.seq))
            .collect();
        assert_eq!(seen, [(3, 0), (3, 1), (4, 0)]);
        for pair in seen.windows(2) {
            let (Some(first), Some(second)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            assert!(first < second, "(tick, seq) is a total order");
        }
    }

    #[test]
    fn a_drain_does_not_restart_the_sequence_within_a_tick() {
        // A host may drain twice in one tick; `seq` belongs to the tick, not to
        // the drain, so the second page continues where the first left off.
        let mut bus = EventBus::with_capacity(8);
        bus.emit(Tick::new(1), Emission::of(EventKind::LullOpened));
        bus.clear();
        bus.emit(Tick::new(1), Emission::of(EventKind::PushStarted));
        assert_eq!(bus.as_slice().first().map(|event| event.seq), Some(1));
    }

    #[test]
    fn a_full_bus_drops_and_counts_rather_than_growing() {
        let mut bus = EventBus::with_capacity(2);
        assert!(bus.emit(Tick::new(1), Emission::of(EventKind::LullOpened)));
        assert!(bus.emit(Tick::new(1), Emission::of(EventKind::PushStarted)));
        assert!(
            !bus.emit(Tick::new(1), Emission::of(EventKind::UnitSealedIn)),
            "the third does not fit"
        );

        assert_eq!(bus.len(), 2, "and the bus did not grow to hold it");
        assert_eq!(bus.capacity(), 2);
        assert_eq!(bus.dropped(), 1, "the drop is counted, never silent");
        assert_eq!(bus.emitted(), 3, "drops included");

        // Draining makes room again, and the counters keep the history.
        bus.clear();
        assert!(bus.is_empty());
        assert!(bus.emit(Tick::new(2), Emission::of(EventKind::SegmentEnded)));
        assert_eq!(bus.dropped(), 1);
        assert_eq!(bus.emitted(), 4);
    }

    #[test]
    fn an_emission_carries_what_it_was_given_and_nothing_else() {
        use crate::knowledge::AssetId;
        use crate::tables::{SeatId, UnitId};

        let mut bus = EventBus::with_capacity(4);
        bus.emit(
            Tick::new(7),
            Emission::of(EventKind::CommanderDied)
                .seat(SeatId::new(2))
                .subject_of(AssetId::of_unit(UnitId::new(5)))
                .value(3),
        );
        // `.expect()` is banned in this crate's source text by
        // `tests/confinement.rs`, unit-test modules included, so a test in
        // `src/` reads its subject the way the sim does.
        let Some(event) = bus.as_slice().first().copied() else {
            panic!("the bus holds the event it was given");
        };
        assert_eq!(event.kind, EventKind::CommanderDied);
        assert_eq!(event.seat, Some(SeatId::new(2)));
        assert_eq!(event.subject, AssetId::of_unit(UnitId::new(5)).ok());
        assert_eq!(event.at, None, "no place was given, so none is claimed");
        assert_eq!(event.value, 3);
    }

    #[test]
    fn a_challenge_read_value_reads_back_and_refuses_bits_it_does_not_use() {
        use crate::tables::{StructureKind, UnitKind};
        let contacts = [
            super::ContactKind::Unit(UnitKind::MiningDrone),
            super::ContactKind::Structure(StructureKind::Mortar),
            super::ContactKind::Stake,
        ];
        for answered in [false, true] {
            for (machine, contact) in crate::rote::MACHINES
                .into_iter()
                .flat_map(|machine| contacts.map(|contact| (machine, contact)))
            {
                let read = super::ChallengeRead {
                    answered,
                    contact,
                    contact_seat: crate::tables::SeatId::new(2),
                    machine,
                };
                assert_eq!(super::ChallengeRead::of_value(read.value()), Some(read));
                for unused in [1 << 3, 1 << 33] {
                    assert_eq!(super::ChallengeRead::of_value(read.value() | unused), None);
                }
                assert!(read.value() >= 0);
            }
            // Both class bits name no contact, nor does a Stake with a kind.
            let unit = i64::from(answered) | (3 << 8) | (2 << 16);
            assert_eq!(super::ChallengeRead::of_value(unit | 0b110), None);
            assert_eq!(super::ChallengeRead::of_value(unit | 0b100), None);
            // A line written before M3 names no machine, and was a Sentry's;
            // a machine byte without its written bit is no line this build
            // or an older one wrote.
            assert_eq!(
                super::ChallengeRead::of_value(unit).map(|read| (read.machine, read.contact)),
                Some((
                    crate::rote::Machine::Structure(StructureKind::Sentry),
                    super::ContactKind::Unit(UnitKind::MiningDrone)
                ))
            );
            assert_eq!(super::ChallengeRead::of_value(unit | (3 << 24)), None);
        }
    }

    #[test]
    fn a_card_skipped_value_reads_back_and_refuses_bits_it_does_not_use() {
        let skipped = super::CardSkipped {
            place: 2,
            needs: crate::holdfast::Grade::Vouched,
            in_force: crate::holdfast::Grade::Unkeyed,
            contact_kind: 3,
            contact_seat: crate::tables::SeatId::new(1),
            machine: crate::rote::Machine::Core,
        };
        assert_eq!(super::CardSkipped::of_value(skipped.value()), Some(skipped));
        assert!(skipped.value() > 0);
        assert_eq!(
            super::CardSkipped::of_value(skipped.value() | (1 << 49)),
            None
        );
        // Bits 40-48 clear: a line written before M3, a Sentry's.
        let old = skipped.value() & ((1 << 40) - 1);
        assert_eq!(
            super::CardSkipped::of_value(old).map(|line| line.machine),
            Some(crate::rote::Machine::Structure(
                crate::tables::StructureKind::Sentry
            ))
        );
        assert_eq!(super::CardSkipped::of_value(old | (2 << 40)), None);
        assert_eq!(super::CardSkipped::of_value(skipped.value() & !0xFF), None);
        assert_eq!(
            super::CardSkipped::of_value(skipped.value() | (7 << 8)),
            None
        );
    }
}
