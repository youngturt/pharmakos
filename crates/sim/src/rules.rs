// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rules table and `rules_hash` (decisions log item 78).
//!
//! **Tuning values are data** (AGENTS.md §12): K and B, 10/14/4, the move cost
//! per tick, the repath cap, the segment ladder and the CSR cell size sit in
//! one reviewable file — `rules/rules.v1.json`, the canonical JSON of one
//! [`gp::v1::RulesTable`] — rather than as constants sprinkled through the
//! code. The sim decodes that file with `pharmakos-proto`'s canonical JSON
//! codec and hashes it with the canonical encoder of item 48, so `rules_hash`
//! is one of the verifier's five `report_hash` inputs **by construction**
//! rather than by agreement.
//!
//! The sim is a pure function of `(map seed, playbooks, rules hash)`. That
//! sentence is only true if the rules table is an *input*: nothing in this
//! module enters the state hash, and `tests/determinism.rs` asserts it twice —
//! once over the canonical encoding and once over the chain itself.
//!
//! # `rules_hash` covers the whole table, not the rows the sim reads
//!
//! [`RulesTable::encode`] hashes the **canonical JSON of the whole decoded
//! message**: every row, including the ones this crate never looks at, plus
//! `revision` and `note`.
//!
//! It is deliberately not a walk over the sim's own fields, because the rows
//! the sim does not read are exactly the ones the *verifier* and *plan-core*
//! will: `interface_times.*` is T10's and T11's interface arithmetic,
//! `locomotion.fog_cost_*` and `hpa_cluster_voxels` are T7's estimator (item
//! 61), `match.lull_ms` is the host's. A hash over nine hand-picked fields
//! would let a tuning pull request change
//! `interface_times.place_beacon_deploy_ms` — changing what the verifier
//! reports — while leaving `report_hash`, and every report cached under it,
//! exactly where it was. Hashing the message closes that by construction, and
//! it cannot be reopened by forgetting to mirror a new row here.
//!
//! Two consequences, both intended:
//!
//! * Editing `note` moves `rules_hash`. The hash identifies the *table*, and
//!   `revision` is meant to move whenever a value does, so an edit that moves
//!   neither is an edit that changed nothing.
//! * The canonical form is the codec's, so a reformatted file hashes the same
//!   as the file it was reformatted from. `crates/proto`'s
//!   `the_rules_table_is_in_canonical_form` keeps the committed file identical
//!   to that form anyway.
//!
//! # The two shapes, and why there are two
//!
//! [`gp::v1::RulesTable`] is the **contract shape**: nested blocks, every row
//! the project will need, guarded by `buf breaking` (item 78). [`RulesTable`]
//! here is the **sim's view**: the flat subset the tick actually reads, derived
//! by [`RulesTable::from_message`] and by nothing else, so a row cannot reach
//! the sim without passing through the schema. The view is read-only accessors
//! rather than public fields, because a field that could be mutated after
//! construction could disagree with the message the hash is over — which is
//! the same bug in a smaller box.
//!
//! | Accessor | `gp.v1.RulesTable` |
//! |---|---|
//! | [`mesher_drain_surfaces`](RulesTable::mesher_drain_surfaces) | `mesher.surfaces_per_frame` |
//! | [`mesher_drain_bytes`](RulesTable::mesher_drain_bytes) | `mesher.bytes_per_frame` |
//! | [`step_cardinal`](RulesTable::step_cardinal) | `locomotion.step_cost_cardinal` |
//! | [`step_diagonal`](RulesTable::step_diagonal) | `locomotion.step_cost_diagonal` |
//! | [`climb_surcharge`](RulesTable::climb_surcharge) | `locomotion.climb_surcharge` |
//! | [`move_cost_per_tick`](RulesTable::move_cost_per_tick) | `locomotion.move_cost_per_tick` (superseded by item 90's per-kind rows; unread) |
//! | [`repath_cap_per_tick`](RulesTable::repath_cap_per_tick) | `locomotion.repath_cap_per_tick` |
//! | [`csr_cell_size_voxels`](RulesTable::csr_cell_size_voxels) | `broadphase.cell_size_voxels` |
//! | [`segment_lengths_ms`](RulesTable::segment_lengths_ms) | `match.segment_lengths_ms` |
//! | [`map_size_voxels`](RulesTable::map_size_voxels) | `map.size_x` / `size_y` / `size_z` |
//! | [`commander_cost_per_second`](RulesTable::commander_cost_per_second) | `commander.cost_per_second` |
//! | [`hpa_cluster_voxels`](RulesTable::hpa_cluster_voxels) | `locomotion.hpa_cluster_voxels` |
//! | [`fog_cost_numerator`](RulesTable::fog_cost_numerator), [`fog_cost_denominator`](RulesTable::fog_cost_denominator) | `locomotion.fog_cost_numerator` / `_denominator` |
//! | [`unit_hp`](RulesTable::unit_hp), [`unit_draw_kw`](RulesTable::unit_draw_kw) | `units.<kind>.hp` / `.draw_kw` |
//! | [`cost_per_second`](RulesTable::cost_per_second) | `commander.cost_per_second`, `units.<kind>.cost_per_second` |
//! | [`mining_carry_voxels`](RulesTable::mining_carry_voxels) | `economy.mining_carry_voxels` |
//! | [`sphere_radius_voxels`](RulesTable::sphere_radius_voxels) | `beacon.sphere_radius_voxels` |
//! | [`arrive_radius_voxels`](RulesTable::arrive_radius_voxels), [`interface_range_voxels`](RulesTable::interface_range_voxels) | `commander.arrive_radius_voxels` / `.interface_range_voxels` |
//! | [`build_hp_per_tick`](RulesTable::build_hp_per_tick) | `structures.build_hp_per_second` |
//! | [`power`](RulesTable::power) | the `power` block and the `structures.*.draw_kw` rows ([`crate::power::PowerRules`]) |
//! | [`resonance_vents`](RulesTable::resonance_vents) | `licences.resonance_vents` (S3's `lic`) |
//! | [`radio_mast_beacons`](RulesTable::radio_mast_beacons) | `licences.radio_mast_beacons` (M8's `voice2a`) |
//! | [`radio`](RulesTable::radio) | `radio.*` (M8's `voice2a`) |
//! | [`cluster_shape`](RulesTable::cluster_shape) | `locomotion.hpa_cluster_voxels`, `pathing.long_run` and `pathing.smooth_lookahead` (S3's `lic`) |
//! | [`grown_sphere_radius_voxels`](RulesTable::grown_sphere_radius_voxels) | `beacon.sphere_radius_voxels` plus `structures.resonance_spire_sphere_bonus_voxels` (S3's `lic`) |
//! | [`spire_build_ticks`](RulesTable::spire_build_ticks) | `structures.resonance_spire_build_ms` (S3's `tune3`) |
//! | [`sensor_spire`](RulesTable::sensor_spire) | `structures.sensor_spire_build_ms`, `sensor_spire_pulse_radius_voxels` and `sensor_spire_pulse_period_ms` (M7's `sense1d-contract`) |
//! | [`radio_mast_build_ticks`](RulesTable::radio_mast_build_ticks) | `structures.radio_mast_build_ms` (M8's `mast0`) |
//! | [`sentry_challenge_ticks`](RulesTable::sentry_challenge_ticks) | `structures.sentry_challenge_ms` (S4's slice 2) |
//! | [`first_round`](RulesTable::first_round) | `match.first_round` (S4's slice 2) |
//! | [`cable`](RulesTable::cable) | `structures.cable_cost_per_voxel`, `structures.cable_ms_per_voxel` and `materials.cable_depth_voxels` (S4's slice 3) |
//!
//! The map generator ([`crate::mapgen`]) reads a dozen more rows — the whole of
//! `map`, `beacon`, `power`, `economy` and `units` — and reads them from
//! [`RulesTable::message`] rather than through accessors here. That is
//! deliberate: those rows are read **once, at generation**, by one module that
//! already has to report a rules-table mistake as a typed error, and mirroring
//! them into this flat view would be a second copy of numbers the view's own
//! rule (read-only accessors, derived from the message and nothing else) exists
//! to prevent. The rows the *tick* reads are the ones that earn an accessor.
//!
//! A row the sim starts reading joins that table and gains an accessor in the
//! task that first reads it. That is an ordinary change now: it does not move
//! `rules_hash`, because the hash already covered the row.

use crate::encoding::Enc;
use crate::math::quantity::{Hp, Kw, MS_PER_TICK, Money, TICK_HZ};
use crate::power::{PowerRules, PowerRulesError};
use crate::tables::{StructureKind, UnitKind};
use pharmakos_proto::gp;
use std::fmt;
use std::num::NonZeroU32;

/// The disk location of the canonical rules table, relative to the repository
/// root.
pub const RULES_PATH: &str = "rules/rules.v1.json";

/// The message the file on disk holds exactly one of.
pub const RULES_MESSAGE: &str = "gp.v1.RulesTable";

/// The rules *encoding's* version, part of the hashed bytes below.
///
/// Not the table's `revision`, which counts value changes and is the file's to
/// carry: this counts changes to [`RulesTable::encode`], and moving it is a
/// determinism change (AGENTS.md §5).
pub const RULES_VERSION: u32 = 1;

/// How many segment lengths the ladder may carry. Fixed so the table's
/// encoding has a bound; the skeleton's ladder is 3 / 5 / 8 minutes (item 68).
pub const MAX_SEGMENT_LENGTHS: usize = 8;

/// One rules table: the decoded message, its canonical bytes, and the flat
/// view the tick reads.
///
/// Built only by [`RulesTable::from_message`] and the two loaders above it, so
/// the view and the bytes can never describe two different tables.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RulesTable {
    /// The whole decoded table, kept so `rules_hash` can cover all of it.
    message: gp::v1::RulesTable,
    /// The `economy` block, which a table without one does not load, so a
    /// reader has no missing block to invent a default for (S3's plan, E22).
    economy: gp::v1::rules_table::Economy,
    /// What a voxel of ore is worth by grade. From
    /// `economy.ore_yield_per_voxel_dollars`; a table without the row does not
    /// load (S3's plan, E22: a missing row used to pay nothing for ore).
    ore_yield_per_voxel: gp::v1::ByRichness,
    /// `message` rendered back through the canonical JSON codec, once, at
    /// construction. These are the bytes [`RulesTable::encode`] hashes.
    canonical: String,
    /// Surfaces the mesher may drain per frame. `K = 4` (item 54). From
    /// `mesher.surfaces_per_frame`.
    ///
    /// PLACEHOLDER: K, the surfaces the mesher drains per frame — owner, at S6's art pass, as `rules.proto` says (item 124 (5) (m)).
    /// No measured frame-time reason separates K = 4 from K = 8 on the spike
    /// machine (item 54).
    mesher_drain_surfaces: u32,
    /// Bytes the mesher may drain per frame. `B = 512 KiB` (item 54). From
    /// `mesher.bytes_per_frame`.
    ///
    /// PLACEHOLDER: B, as above — owner, at S6's art pass.
    mesher_drain_bytes: u32,
    /// Cost of a cardinal step. `10` (item 59). From
    /// `locomotion.step_cost_cardinal`.
    step_cardinal: core::num::NonZeroI32,
    /// Cost of a diagonal step. `14` (item 59). From
    /// `locomotion.step_cost_diagonal`.
    step_diagonal: i32,
    /// Surcharge for a one-voxel climb. `4` (item 59). From
    /// `locomotion.climb_surcharge`.
    ///
    /// PLACEHOLDER: `no gameplay evidence behind it` (item 59), kept at its value by `tune3` (revision 8) — owner, at S3's demo.
    climb_surcharge: i32,
    /// Clear air a walker needs above its column, `locomotion.headroom_voxels`
    /// (E26: the sim's old `HEADROOM_VOXELS` given a row at its value).
    headroom_voxels: i32,
    /// The broadphase pad in whole voxels ([`RulesTable::query_pad_voxels`]).
    query_pad_voxels: i16,
    /// Path cost a unit covers per tick. `3` (item 59). From
    /// `locomotion.move_cost_per_tick`.
    ///
    /// **SUPERSEDED** by item 90's per-kind `locomotion.*_cost_per_second`
    /// rows, which express the same model in cost units per second: T7
    /// integrates those with an accumulator (add `cost_per_second` per tick,
    /// spend one cost unit per 20 accumulated) and estimates with
    /// `ceil(cost * 20 / cost_per_second)` ticks, which is where item 59's
    /// **ceiling** rule now lives. Nothing reads this row; it stays in the
    /// schema because deleting a field without reserving its number and name is a `buf breaking` failure in
    /// `WIRE_JSON` mode.
    move_cost_per_tick: i32,
    /// Repaths served per tick, round-robin by `(seat, beacon, unit)`. `16`
    /// (item 69). From `locomotion.repath_cap_per_tick`.
    ///
    /// PLACEHOLDER: the repath cap — owner, at S3's demo (items 152 (1) 1 and 2), once the burst frequency is a measurement (item 69).
    ///
    /// Non-zero by type: at a cap of nought no waiting walker is ever served,
    /// so the queue's wait would have no bound
    /// ([`crate::pathing::estimate::link_ticks`]).
    repath_cap_per_tick: core::num::NonZeroU32,
    /// The broadphase's cell edge, in whole voxels. From
    /// `broadphase.cell_size_voxels`.
    ///
    /// PLACEHOLDER: the cell edge, tied to unit density — owner, at S3's demo (items 152 (1) 1 and 2; item 67's caveat).
    /// A performance knob, so it must never reach hashed state; the
    /// broadphase takes its query radius in voxels and filters it exactly,
    /// precisely so that it cannot.
    csr_cell_size_voxels: i32,
    /// The per-round segment ladder, in game milliseconds (item 68: 3 / 5 / 8
    /// minutes). The runner reads the coming segment's length **from the frozen
    /// snapshot**, not from this row (T10). From `match.segment_lengths_ms`.
    segment_lengths_ms: Vec<i32>,
    /// The map extent in voxels, `[x, y, z]`. From `map.size_*`.
    ///
    /// PLACEHOLDER: the map's size — owner, at S4, with the symmetric map (item 90; the skeleton's demo kept it, and ruling 6 of S1's stage demo, decisions-log item 139 (1), kept it for S1).
    map_size_voxels: [i32; 3],
    /// The map cut into the 256 squares a sound is heard from ([`crate::air::Grid`]),
    /// refused at load for a map that does not cut into them.
    squares: crate::air::Grid,
    /// [`RulesTable::map_last_voxel`].
    map_last_voxel: [i16; 3],
    /// The commander's walking speed in cost units per second. `10` (item 90).
    /// From `commander.cost_per_second`.
    ///
    /// PLACEHOLDER: the commander's speed — owner, at S3's demo (item 152 (1) 2), kept by `tune3` with no balance re-run under item 213's answer 22; `tune3` made no report of the spawn travel distance (item 90; the skeleton's demo kept it, and ruling 6 of S1's stage demo, decisions-log item 139 (1), kept it for S1).
    commander_cost_per_second: i32,
    /// The HPA\* cluster edge in voxels. `32` — one chunk footprint, a single
    /// abstract level (item 58). From `locomotion.hpa_cluster_voxels`.
    hpa_cluster_voxels: i32,
    /// The fog multiplier's numerator. `3` (item 61). From
    /// `locomotion.fog_cost_numerator`.
    fog_cost_numerator: i32,
    /// The fog multiplier's denominator. `2` (item 61). From
    /// `locomotion.fog_cost_denominator`.
    fog_cost_denominator: i32,
    /// The voxels a mining drone digs before it carries its load home. `16`
    /// (register S1-25). From `economy.mining_carry_voxels`. Refused at zero,
    /// which would send every drone home with empty hands on every pass.
    mining_carry_voxels: NonZeroU32,
    /// A beacon's sphere of authority in whole voxels, `24` in the committed
    /// table. From `beacon.sphere_radius_voxels`. Refused at load when the
    /// `beacon` block is missing or the radius does not fit a voxel
    /// coordinate, so the resolver's sphere test reads it as it is and never
    /// substitutes a radius (decisions-log item 134, `fog`).
    sphere_radius_voxels: i16,
    /// How close a walk has to get to count as arrived, in whole voxels. From
    /// `commander.arrive_radius_voxels`; refused at load when it is not a voxel
    /// length, so every range test reads it as it is (S1's `build` lane: the
    /// interpreter's range test used to clamp it).
    arrive_radius_voxels: i16,
    /// How close the commander stands to interface or deploy, in whole voxels.
    /// From `commander.interface_range_voxels`, refused at load as above.
    interface_range_voxels: i16,
    /// Hit points a working build drone adds per tick:
    /// `structures.build_hp_per_second` over the tick rate (the register's
    /// S1-24, read from its row since S1's `build` lane). Refused at load
    /// unless the row is a positive multiple of [`TICK_HZ`], so construction
    /// needs no accumulator and no rounding rule.
    build_hp_per_tick: Hp,
    /// Every `kW` row the power phase reads, refused at load by
    /// [`PowerRules::read`] (decisions-log item 135 (2) (b)), so that no world
    /// can hold a table the phase refuses.
    power: PowerRules,
    /// Every unit kind's and structure kind's price, hit points and walking
    /// speed, read typed at load ([`KindRows::read`]), so that no reader
    /// answers zero for a missing row (decisions-log item 136 (5)): a table
    /// missing one is refused here, once.
    kinds: KindRows,
    /// Combat's rows that are not a weapon's and the materials' rows, typed
    /// at load ([`crate::arms::CombatRows`]; S2's `fire`).
    combat: crate::arms::CombatRows,
    /// Build's S2 rows: repair, terraform and the wall's height, typed at
    /// load ([`crate::site::SiteRows`]; S2's `site`).
    site: crate::site::SiteRows,
    /// The buried cable's rows (S4's slice 3; [`crate::cable::CableRows`]).
    cable: crate::cable::CableRows,
    /// Research's rows and the scan's time (M5; [`crate::study::StudyRows`]).
    study: crate::study::StudyRows,
    /// What tampering takes (M6; [`crate::tamper::TamperRows`]).
    tamper: crate::tamper::TamperRows,
    /// The `sensing` block (M7's `sense0`; [`crate::sight::rows::SensingRows`]).
    sensing: crate::sight::rows::SensingRows,
    /// The `radio` block (M8's `voice2a`; [`crate::radio::RadioRows`]).
    radio: crate::radio::RadioRows,
    /// The Attack mandate's rows, typed at load ([`crate::attack::AttackRows`];
    /// S2's `atk`).
    attack: crate::attack::AttackRows,
    /// `defend.picket_radius_voxels`, typed at load (S2's `dfnd`): how far
    /// beyond the sphere's edge a Defend beacon's pickets patrol.
    picket_radius_voxels: i16,
    /// `defend.look_past_sphere_voxels`, typed at load (M8's `ears4`): how far past the
    /// sphere's edge a guard goes to look at gunfire under `WHILE_IN_REACH`.
    look_past_sphere_voxels: i16,
    /// `licences.resonance_vents`, typed at load (S3's `lic`; decision 6): how
    /// many different vents a seat's finished, powered Generators must tap at a
    /// settlement for the Resonance Spire's licence. Refused at zero, which
    /// would award every seat the licence at its first settlement (decisions-log
    /// item 156).
    resonance_vents: NonZeroU32,
    /// `licences.radio_mast_beacons`, typed at load (M8's `voice2a`): how many standing
    /// Stakes earn a seat the Radio Mast's licence.
    radio_mast_beacons: NonZeroU32,
    /// A beacon's sphere radius while a finished Resonance Spire stands on it,
    /// in whole voxels: `beacon.sphere_radius_voxels` plus
    /// `structures.resonance_spire_sphere_bonus_voxels` (S3's `lic`; E3,
    /// decision 6), summed once at load and refused when it is not a voxel
    /// length, so the radius function ([`crate::spire::radius_voxels`]) does no
    /// arithmetic inside a tick (decisions-log item 156).
    grown_sphere_radius_voxels: i16,
    /// How many ticks a Resonance Spire takes to go up:
    /// `structures.resonance_spire_build_ms` over the tick's length (S3's
    /// `tune3`, the row of `lic`'s old `SPIRE_BUILD` constant). Refused at
    /// load unless the row is a positive whole number of ticks, so the
    /// fabricator's share of a tick ([`crate::spire`]) divides by a count that
    /// is never nought and the build time needs no rounding rule.
    spire_build_ticks: NonZeroU32,
    /// The Sensor Spire's build time and its pulse's rows, typed at load
    /// ([`crate::sensor_spire`]; M7).
    sensor_spire: crate::sensor_spire::SensorSpireRows,
    /// How many ticks a Radio Mast takes to go up:
    /// `structures.radio_mast_build_ms`, read as `spire_build_ticks` is (M8).
    radio_mast_build_ticks: NonZeroU32,
    /// How many ticks a Sentry's challenge runs before its answer is read:
    /// `structures.sentry_challenge_ms` over the tick's length (S4's slice
    /// 2), refused at load unless a positive whole number of ticks.
    sentry_challenge_ticks: NonZeroU32,
    /// The first round's match setting's default, `match.first_round` (S4's
    /// slice 2), refused at load when unset.
    first_round: crate::holdfast::FirstRound,
    /// `pathing.long_run` and `pathing.smooth_lookahead`, the HPA* decomposition's
    /// and the smoother's shape values (the register's S3-10; S3's `lic` reads
    /// them in place of the old `LONG_RUN` and `SMOOTH_LOOKAHEAD` constants),
    /// typed at load ([`crate::pathing::clusters::ClusterShape`]).
    cluster_shape: crate::pathing::clusters::ClusterShape,
}

/// One unit kind's row as the tick reads it: `units.<kind>.*`, or the
/// `commander` block for the commander.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UnitRow {
    /// The build cost, `cost_dollars`. Zero for the commander, which is never
    /// bought: it has no `units` row and no price (spec section 4).
    pub cost: Money,
    /// The build cost of one made with the kin tag: `cost` and
    /// `units.kin_tag_cost_dollars` (M5's `study1k`), summed once at load and
    /// refused there were it to overflow. Zero for the commander, which is
    /// never bought and never tagged.
    pub tagged_cost: Money,
    /// The hit points at full condition. Refused at load at zero, which would
    /// be a unit dead on the tick it was made.
    pub hp: Hp,
    /// The power it draws, `draw_kw`. Zero for the commander, whose draw is
    /// none of the power phase's (`crate::power`).
    pub draw: Kw,
    /// Its walking speed in cost units per second (item 90).
    pub cost_per_second: i32,
    /// How far it sees, in whole voxels: `vision_radius_voxels`, what stands
    /// within it and in its line of sight (items 144 (4) and 351; S1-34).
    /// Read through the one sensor interface ([`crate::sight::Sensor`]; S2's
    /// plan, E10).
    pub vision_radius_voxels: i16,
    /// The kind's gun, `units.<kind>.weapon`, or `None` for an unarmed kind
    /// (S2's `fire`; the raider's in S2). The commander has none: its block
    /// carries no weapon.
    pub weapon: Option<crate::arms::WeaponRow>,
    /// Its eye and top heights (M7's `sense0`), which a line of sight runs
    /// between; read from `sense1a`.
    pub heights: crate::sight::rows::Heights,
}

/// One structure kind's row as the tick reads it: `structures.<kind>`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StructureRow {
    /// The build cost, `cost_dollars`.
    pub cost: Money,
    /// The hit points at full condition, refused at load at zero.
    pub hp: Hp,
    /// How far a finished structure of the kind sees, in whole voxels, as a
    /// unit's row reads ([`UnitRow::vision_radius_voxels`]). A placed beacon
    /// sees by its sphere and never reads its own.
    pub vision_radius_voxels: i16,
    /// The structure's weapon, `structures.<kind>.weapon`, or `None` for an
    /// unarmed kind (S2's `fire`: the autocannon's and the mortar's). A placed
    /// beacon fires nothing: only a seat's core is armed, by
    /// `beacon.core_weapon` ([`RulesTable::core_weapon`]), so
    /// `structures.beacon.weapon` is not read.
    pub weapon: Option<crate::arms::WeaponRow>,
    /// Its eye and top heights (M7's `sense0`). A placed beacon's are its
    /// sphere's and its core gun's, which look from the key-core.
    pub heights: crate::sight::rows::Heights,
}

/// The kin tag's price, `units.kin_tag_cost_dollars`, refused at zero: a
/// free part would put the tag on every unit with no choice to make, which
/// `study.md` section 5 rules out (each part is paid for).
fn kin_tag_cost(dollars: u32) -> Result<Money, RulesError> {
    if dollars == 0 {
        return Err(RulesError::OutOfRange {
            field: "units.kin_tag_cost_dollars".to_owned(),
            value: "0; the kin tag is a part, and each one is paid for".to_owned(),
        });
    }
    Ok(Money::new(i64::from(dollars)))
}

/// Every kind row the tick reads, typed at load.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct KindRows {
    commander: UnitRow,
    build_drone: UnitRow,
    mining_drone: UnitRow,
    repair_drone: UnitRow,
    raider: UnitRow,
    scout: UnitRow,
    generator: StructureRow,
    autocannon: StructureRow,
    mortar: StructureRow,
    survey_post: StructureRow,
    resonance_spire: StructureRow,
    /// The Sentry's row, `structures.sentry` (S4's slice 1), refused at load
    /// without its weapon: a Sentry is a gun.
    sentry: StructureRow,
    /// `structures.sentry_fires_on_own_keybearer` (decisions-log item 229,
    /// point 70, ruled false by the owner; item 237).
    sentry_fires_on_own_keybearer: bool,
    /// The Proving House's row, `structures.proving_house` (M5), unarmed.
    proving_house: StructureRow,
    /// The Sensor Spire's row, `structures.sensor_spire` (M7), unarmed.
    sensor_spire: StructureRow,
    /// The Radio Mast's row, `structures.radio_mast` (M8), unarmed.
    radio_mast: StructureRow,
    /// A placed beacon's row, `structures.beacon`.
    beacon: StructureRow,
    /// A seat's core's hit points, `beacon.core_hp`; its price is the placed
    /// beacon's ([`crate::world::World::beacon_cost`]).
    core_hp: Hp,
    /// The core's own autocannon, `beacon.core_weapon` (spec section 4; item
    /// 123): required, because every core fires.
    core_weapon: crate::arms::WeaponRow,
    /// One wall voxel's price, `structures.wall_cost_per_voxel`: a wall has no
    /// structure row by design (`rules.proto`), and is priced by the voxel.
    wall_cost_per_voxel: Money,
    /// The kin tag's price per unit, `units.kin_tag_cost_dollars` (M5's
    /// `study1k`): at least one dollar, refused at load otherwise.
    kin_tag_cost: Money,
    /// Item 22's work items per drone, `economy.backlog_threshold_per_drone`.
    backlog_threshold_per_drone: u32,
    /// A mining drone's time per voxel, `economy.mining_ms_per_voxel`.
    mining_ms_per_voxel: i32,
    /// A recycled beacon's refund, `economy.recycle_refund_percent`.
    recycle_refund_percent: u32,
    /// The decision cadence, `match.decision_tick_ms`.
    decision_tick_ms: i32,
}

/// What a structure kind's row must and may hold of a gun (M3: every gun
/// runs a rote; decisions-log item 299).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Gunnery {
    /// No gun: a weapon or an idle draw would be read by nothing.
    Unarmed,
    /// A gun off the core's bore, never charged (the autocannon, spec section
    /// 5): it needs its weapon, and an idle draw would be read by nothing.
    OffTheBore {
        /// The weapon's path, as a refusal names it.
        weapon: &'static str,
    },
    /// A gun on its Stake's grid: it needs its weapon and its idle draw,
    /// which [`crate::power::PowerRules::read`] reads.
    OnTheGrid {
        /// The weapon's path.
        weapon: &'static str,
        /// The idle draw's path.
        idle: &'static str,
    },
}

/// The map cut into the squares a sound is heard from, refused where a side does not
/// cut.
fn squares_of(map: &gp::v1::rules_table::Map) -> Result<crate::air::Grid, RulesError> {
    let sides = (
        signed("map.size_x", map.size_x)?,
        signed("map.size_y", map.size_y)?,
    );
    crate::air::Grid::of(sides.0, sides.1).map_err(|uncut| RulesError::OutOfRange {
        field: if uncut.columns == sides.0 {
            "map.size_x"
        } else {
            "map.size_y"
        }
        .to_owned(),
        value: uncut.to_string(),
    })
}

impl StructureRow {
    /// Read one structure kind's row, refusing a missing row, a value past
    /// the sim's type for it, zero hit points, a gun's missing field and a
    /// field this build reads nothing from: only a kind that runs a rote is
    /// armed, so the fire pass reads every armed structure as a machine.
    fn read(
        name: &'static str,
        row: Option<gp::v1::rules_table::StructureKind>,
        gunnery: Gunnery,
        map_height: i16,
    ) -> Result<StructureRow, RulesError> {
        let row = row.ok_or(RulesError::MissingBlock(name))?;
        let weapon = crate::arms::WeaponRow::read_optional(name, row.weapon.as_ref())?;
        let unread = |field: &'static str| RulesError::Unread { block: name, field };
        match gunnery {
            Gunnery::Unarmed => {
                if weapon.is_some() {
                    return Err(unread("weapon"));
                }
                if row.idle_draw_kw.is_some() {
                    return Err(unread("idle_draw_kw"));
                }
            }
            Gunnery::OffTheBore { weapon: path } => {
                if weapon.is_none() {
                    return Err(RulesError::MissingBlock(path));
                }
                if row.idle_draw_kw.is_some() {
                    return Err(unread("idle_draw_kw"));
                }
            }
            Gunnery::OnTheGrid { weapon: path, idle } => {
                if weapon.is_none() {
                    return Err(RulesError::MissingBlock(path));
                }
                if row.idle_draw_kw.is_none() {
                    return Err(RulesError::MissingBlock(idle));
                }
            }
        }
        Ok(StructureRow {
            cost: Money::new(i64::from(row.cost_dollars)),
            hp: hit_points(name, row.hp)?,
            vision_radius_voxels: voxel_length(name, row.vision_radius_voxels)?,
            weapon,
            heights: crate::sight::rows::Heights::read(
                name,
                row.eye_height_voxels,
                row.top_height_voxels,
                map_height,
            )?,
        })
    }
}

impl UnitRow {
    /// Read one unit kind's row, with its price when it is made with a kin tag
    /// (`part` added), refusing a price the tag would take past `Money`'s type.
    fn read(
        name: &'static str,
        row: Option<gp::v1::rules_table::UnitKind>,
        part: Money,
        map_height: i16,
    ) -> Result<UnitRow, RulesError> {
        let row = row.ok_or(RulesError::MissingBlock(name))?;
        let cost = Money::new(i64::from(row.cost_dollars));
        Ok(UnitRow {
            cost,
            tagged_cost: cost
                .checked_add(part)
                .ok_or_else(|| RulesError::OutOfRange {
                    field: format!("{name}.cost_dollars"),
                    value: "too large to add units.kin_tag_cost_dollars to".to_owned(),
                })?,
            hp: hit_points(name, row.hp)?,
            draw: Kw::new(signed(name, row.draw_kw)?),
            cost_per_second: signed(name, row.cost_per_second)?,
            vision_radius_voxels: voxel_length(name, row.vision_radius_voxels)?,
            weapon: crate::arms::WeaponRow::read_optional(name, row.weapon.as_ref())?,
            heights: crate::sight::rows::Heights::read(
                name,
                row.eye_height_voxels,
                row.top_height_voxels,
                map_height,
            )?,
        })
    }
}

impl KindRows {
    /// Read every kind row, refusing a missing block or row, a value past the
    /// sim's type for it, and zero hit points.
    fn read(message: &gp::v1::RulesTable) -> Result<KindRows, RulesError> {
        let commander = message
            .commander
            .as_ref()
            .ok_or(RulesError::MissingBlock("commander"))?;
        let units = message
            .units
            .as_ref()
            .ok_or(RulesError::MissingBlock("units"))?;
        let structures = message
            .structures
            .as_ref()
            .ok_or(RulesError::MissingBlock("structures"))?;
        let beacon = message
            .beacon
            .as_ref()
            .ok_or(RulesError::MissingBlock("beacon"))?;
        let economy = message
            .economy
            .as_ref()
            .ok_or(RulesError::MissingBlock("economy"))?;
        let part = kin_tag_cost(units.kin_tag_cost_dollars)?;
        let map_height = height_room_of(message)?;
        let unit = |name, row| UnitRow::read(name, row, part, map_height);
        let structure = |name, row| StructureRow::read(name, row, Gunnery::Unarmed, map_height);
        let sentry = read_sentry(structures, map_height)?;
        let kinds = KindRows {
            commander: commander_row(commander, map_height)?,
            build_drone: unit("units.build_drone", units.build_drone)?,
            mining_drone: unit("units.mining_drone", units.mining_drone)?,
            repair_drone: unit("units.repair_drone", units.repair_drone)?,
            raider: unit("units.raider", units.raider)?,
            scout: unit("units.scout", units.scout)?,
            generator: structure("structures.generator", structures.generator)?,
            autocannon: StructureRow::read(
                "structures.autocannon",
                structures.autocannon,
                Gunnery::OffTheBore {
                    weapon: "structures.autocannon.weapon",
                },
                map_height,
            )?,
            mortar: StructureRow::read(
                "structures.mortar",
                structures.mortar,
                Gunnery::OnTheGrid {
                    weapon: "structures.mortar.weapon",
                    idle: "structures.mortar.idle_draw_kw",
                },
                map_height,
            )?,
            survey_post: structure("structures.survey_post", structures.survey_post)?,
            resonance_spire: structure("structures.resonance_spire", structures.resonance_spire)?,
            sentry,
            sentry_fires_on_own_keybearer: structures.sentry_fires_on_own_keybearer,
            proving_house: structure("structures.proving_house", structures.proving_house)?,
            sensor_spire: structure("structures.sensor_spire", structures.sensor_spire)?,
            radio_mast: structure("structures.radio_mast", structures.radio_mast)?,
            beacon: structure("structures.beacon", structures.beacon)?,
            core_hp: hit_points("beacon.core_hp", beacon.core_hp)?,
            core_weapon: crate::arms::WeaponRow::read(
                "beacon.core_weapon",
                beacon
                    .core_weapon
                    .as_ref()
                    .ok_or(RulesError::MissingBlock("beacon.core_weapon"))?,
            )?,
            wall_cost_per_voxel: Money::new(i64::from(structures.wall_cost_per_voxel)),
            kin_tag_cost: part,
            backlog_threshold_per_drone: economy.backlog_threshold_per_drone,
            mining_ms_per_voxel: economy.mining_ms_per_voxel,
            recycle_refund_percent: economy.recycle_refund_percent,
            decision_tick_ms: message
                .r#match
                .as_ref()
                .ok_or(RulesError::MissingBlock("match"))?
                .decision_tick_ms,
        };
        kinds.guns_see_over_the_lowest_wall(message)?;
        Ok(kinds)
    }

    /// Every gun's eye, and a Stake's, which its sphere and its core's gun
    /// look from, stands above the lowest wall the game builds
    /// (`materials.wall_min_height_voxels`), so a seat fires over its own
    /// parapet (`sensing.md`, section 2; M7's `sense0`). A line is hidden
    /// only where a column stands above it, so an eye level with the wall's
    /// top is blinded by it toward anything lower: the eye must be higher.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] with no `materials` block, and
    /// [`RulesError::GunBelowWall`] naming the first gun that does not clear
    /// it.
    fn guns_see_over_the_lowest_wall(
        &self,
        message: &gp::v1::RulesTable,
    ) -> Result<(), RulesError> {
        let wall = message
            .materials
            .as_ref()
            .ok_or(RulesError::MissingBlock("materials"))?
            .wall_min_height_voxels;
        for (gun, row) in [
            ("structures.beacon", self.beacon),
            ("structures.autocannon", self.autocannon),
            ("structures.mortar", self.mortar),
            ("structures.sentry", self.sentry),
        ] {
            let eye = row.heights.eye.voxels();
            if u32::try_from(eye).is_ok_and(|eye| eye <= wall) {
                return Err(RulesError::GunBelowWall { gun, eye, wall });
            }
        }
        Ok(())
    }
}

/// The tallest height a row may state (M7's `sense0`): the map's height,
/// and no more than an end of a line of sight can hold over the map's tallest
/// ground, whose surface is `map.size_z` ([`crate::sight::line::End`]'s
/// height, an `i16`, is the surface plus the height), so `sense1a` builds
/// every end without a failure path in the tick. `map.size_z` itself is read
/// by the map's own check first, so a map axis out of range is refused naming
/// it.
fn height_room_of(message: &gp::v1::RulesTable) -> Result<i16, RulesError> {
    let size_z = message
        .map
        .as_ref()
        .ok_or(RulesError::MissingBlock("map"))?
        .size_z;
    let surface = last_voxel("map.size_z", size_z)?.saturating_add(1);
    Ok(surface.min(i16::MAX.saturating_sub(surface)))
}

/// The commander's row, read as a unit kind's: it costs and draws nothing
/// and carries no gun.
fn commander_row(
    commander: &gp::v1::rules_table::Commander,
    map_height: i16,
) -> Result<UnitRow, RulesError> {
    Ok(UnitRow {
        cost: Money::ZERO,
        tagged_cost: Money::ZERO,
        hp: hit_points("commander.hp", commander.hp)?,
        draw: Kw::ZERO,
        cost_per_second: signed("commander.cost_per_second", commander.cost_per_second)?,
        vision_radius_voxels: voxel_length(
            "commander.vision_radius_voxels",
            commander.vision_radius_voxels,
        )?,
        weapon: None,
        heights: crate::sight::rows::Heights::read(
            "commander",
            commander.eye_height_voxels,
            commander.top_height_voxels,
            map_height,
        )?,
    })
}

/// The Sentry's row: a gun on the grid that fires direct, since its arc is
/// drawn as a gun's reach and its card fire lands in the tick it is dealt.
fn read_sentry(
    structures: &gp::v1::rules_table::Structures,
    map_height: i16,
) -> Result<StructureRow, RulesError> {
    let sentry = StructureRow::read(
        "structures.sentry",
        structures.sentry,
        Gunnery::OnTheGrid {
            weapon: "structures.sentry.weapon",
            idle: "structures.sentry.idle_draw_kw",
        },
        map_height,
    )?;
    if sentry
        .weapon
        .as_ref()
        .is_some_and(|weapon| weapon.projectile.is_some())
    {
        return Err(RulesError::OutOfRange {
            field: String::from("structures.sentry.weapon.projectile"),
            value: String::from("a shell, and a Sentry fires direct"),
        });
    }
    Ok(sentry)
}

/// A row's hit points as the tick reads them: a positive signed 32-bit count.
fn hit_points(field: &'static str, value: u32) -> Result<Hp, RulesError> {
    if value == 0 {
        return Err(RulesError::OutOfRange {
            field: field.to_owned(),
            value: "0; an asset with no hit points is dead on the tick it is made".to_owned(),
        });
    }
    signed(field, value).map(Hp::new)
}

impl RulesTable {
    /// Append the table to the canonical encoding: the encoding version, then
    /// the canonical JSON of the whole decoded message, length-prefixed.
    ///
    /// This is the function `rules_hash` is, and it is determinism code: a
    /// change to it moves every `report_hash` the verifier has ever produced.
    /// It covers every row of the table rather than the subset the sim reads —
    /// see this module's header for why that is the load-bearing part.
    pub fn encode(&self, enc: &mut Enc) {
        enc.u32(RULES_VERSION);
        let bytes = self.canonical.as_bytes();
        // E7: cannot miss: the canonical JSON is written by the codec from a bounded message; the encoding's length field is a `u32` by format
        enc.len(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        enc.bytes(bytes);
    }

    /// The rules hash: xxh3-64 over the canonical encoding at the project seed.
    ///
    /// One of the verifier's five `report_hash` inputs, and stamped into every
    /// save so a save made under different rules refuses to load (T17).
    #[must_use]
    pub fn rules_hash(&self) -> u64 {
        let mut enc = Enc::with_capacity(self.canonical.len().saturating_add(16));
        self.encode(&mut enc);
        enc.finish()
    }

    /// The whole decoded table, for a caller that needs a row the sim's own
    /// view does not carry.
    #[must_use]
    pub const fn message(&self) -> &gp::v1::RulesTable {
        &self.message
    }

    /// The canonical JSON `rules_hash` is taken over.
    #[must_use]
    pub fn canonical_json(&self) -> &str {
        &self.canonical
    }

    /// Surfaces the mesher may drain per frame (`mesher.surfaces_per_frame`).
    #[must_use]
    pub const fn mesher_drain_surfaces(&self) -> u32 {
        self.mesher_drain_surfaces
    }

    /// Bytes the mesher may drain per frame (`mesher.bytes_per_frame`).
    #[must_use]
    pub const fn mesher_drain_bytes(&self) -> u32 {
        self.mesher_drain_bytes
    }

    /// Cost of a cardinal step (`locomotion.step_cost_cardinal`).
    #[must_use]
    pub const fn step_cardinal(&self) -> i32 {
        self.step_cardinal.get()
    }

    /// The cardinal step's cost, never zero: the rules refuse a free step at
    /// load, and this carries it by type for the arithmetic that divides by
    /// it.
    #[must_use]
    pub const fn step_cardinal_nonzero(&self) -> core::num::NonZeroI32 {
        self.step_cardinal
    }

    /// Cost of a diagonal step (`locomotion.step_cost_diagonal`).
    #[must_use]
    pub const fn step_diagonal(&self) -> i32 {
        self.step_diagonal
    }

    /// Surcharge for a one-voxel climb (`locomotion.climb_surcharge`).
    #[must_use]
    pub const fn climb_surcharge(&self) -> i32 {
        self.climb_surcharge
    }

    /// Voxels of clear air a walker needs above the column it stands on
    /// (`locomotion.headroom_voxels`; S2's plan, E26): a column whose surface
    /// is within this of the world ceiling is not walkable.
    #[must_use]
    pub const fn headroom_voxels(&self) -> i32 {
        self.headroom_voxels
    }

    /// The most voxels any unit can move in one tick, rounded up: the
    /// broadphase query's pad (S2's plan, E11), derived at load from the
    /// locomotion rows ([`query_pad_of`]).
    #[must_use]
    pub const fn query_pad_voxels(&self) -> i16 {
        self.query_pad_voxels
    }

    /// Path cost a unit covers per tick (`locomotion.move_cost_per_tick`).
    ///
    /// **Superseded** by item 90's per-kind `locomotion.*_cost_per_second`
    /// rows; see the field's documentation. Nothing reads this, and T7 should
    /// reach for the per-kind rows instead.
    #[must_use]
    pub const fn move_cost_per_tick(&self) -> i32 {
        self.move_cost_per_tick
    }

    /// Repaths served per tick (`locomotion.repath_cap_per_tick`), never
    /// nought.
    #[must_use]
    pub const fn repath_cap_per_tick(&self) -> u32 {
        self.repath_cap_per_tick.get()
    }

    /// Repaths served per tick, as the non-zero count the queue's bound
    /// divides by ([`crate::pathing::estimate::link_ticks`]).
    #[must_use]
    pub const fn repath_cap(&self) -> core::num::NonZeroU32 {
        self.repath_cap_per_tick
    }

    /// The broadphase's cell edge in voxels (`broadphase.cell_size_voxels`).
    #[must_use]
    pub const fn csr_cell_size_voxels(&self) -> i32 {
        self.csr_cell_size_voxels
    }

    /// The `economy` block, which every loaded table holds.
    #[must_use]
    pub const fn economy(&self) -> &gp::v1::rules_table::Economy {
        &self.economy
    }

    /// What a voxel of ore is worth by grade
    /// (`economy.ore_yield_per_voxel_dollars`), which every loaded table holds.
    #[must_use]
    pub const fn ore_yield_per_voxel(&self) -> gp::v1::ByRichness {
        self.ore_yield_per_voxel
    }

    /// The voxels a mining drone digs before it carries its load home
    /// (`economy.mining_carry_voxels`), never zero.
    #[must_use]
    pub const fn mining_carry_voxels(&self) -> NonZeroU32 {
        self.mining_carry_voxels
    }

    /// A beacon's sphere of authority in whole voxels
    /// (`beacon.sphere_radius_voxels`): never negative, and always a voxel
    /// coordinate, because a table whose radius is neither does not load.
    #[must_use]
    pub const fn sphere_radius_voxels(&self) -> i16 {
        self.sphere_radius_voxels
    }

    /// How close a walk has to get to count as arrived, in whole voxels
    /// (`commander.arrive_radius_voxels`): never negative, and always a voxel
    /// length, because a table whose radius is neither does not load.
    #[must_use]
    pub const fn arrive_radius_voxels(&self) -> i16 {
        self.arrive_radius_voxels
    }

    /// How close the commander stands to interface or deploy, in whole voxels
    /// (`commander.interface_range_voxels`), read as
    /// [`RulesTable::arrive_radius_voxels`] is.
    #[must_use]
    pub const fn interface_range_voxels(&self) -> i16 {
        self.interface_range_voxels
    }

    /// Hit points one working build drone adds per tick
    /// (`structures.build_hp_per_second` over [`TICK_HZ`]): positive, and
    /// exact, because a row that is not a positive multiple of the tick rate
    /// does not load.
    #[must_use]
    pub const fn build_hp_per_tick(&self) -> Hp {
        self.build_hp_per_tick
    }

    /// Every `kW` row the power phase reads ([`PowerRules`]). Infallible: a
    /// table [`PowerRules::read`] refuses, or under which a seat's supply or
    /// draw could leave a signed 32-bit `kW`, does not load.
    #[must_use]
    pub const fn power(&self) -> PowerRules {
        self.power
    }

    /// The per-round segment ladder (`match.segment_lengths_ms`).
    #[must_use]
    pub fn segment_lengths_ms(&self) -> &[i32] {
        &self.segment_lengths_ms
    }

    /// The squares of the map a sound is heard from, by `map.size_x` and `size_y`.
    #[must_use]
    pub const fn squares(&self) -> crate::air::Grid {
        self.squares
    }

    /// The map extent in voxels, `[x, y, z]` (`map.size_x` / `size_y` /
    /// `size_z`).
    #[must_use]
    pub const fn map_size_voxels(&self) -> [i32; 3] {
        self.map_size_voxels
    }

    /// The map's last voxel on each axis, `size - 1`, as the `i16` a voxel
    /// coordinate is: refused at load when an axis is empty or wider than a
    /// coordinate holds, so every voxel of the map is a coordinate.
    #[must_use]
    pub const fn map_last_voxel(&self) -> [i16; 3] {
        self.map_last_voxel
    }

    /// The commander's walking speed in cost units per second
    /// (`commander.cost_per_second`).
    #[must_use]
    pub const fn commander_cost_per_second(&self) -> i32 {
        self.commander_cost_per_second
    }

    /// The HPA\* cluster edge in voxels (`locomotion.hpa_cluster_voxels`).
    ///
    /// Item 58: 32, one chunk footprint, so a crater's dirty chunk list is its
    /// dirty cluster list with no translation.
    #[must_use]
    pub const fn hpa_cluster_voxels(&self) -> i32 {
        self.hpa_cluster_voxels
    }

    /// The fog multiplier's numerator (`locomotion.fog_cost_numerator`).
    #[must_use]
    pub const fn fog_cost_numerator(&self) -> i32 {
        self.fog_cost_numerator
    }

    /// The fog multiplier's denominator (`locomotion.fog_cost_denominator`).
    #[must_use]
    pub const fn fog_cost_denominator(&self) -> i32 {
        self.fog_cost_denominator
    }

    /// One kind's walking speed in cost units per second (item 90).
    ///
    /// The commander is not a unit kind in the schema — it has a block of its
    /// own — so its row is `commander.cost_per_second` and every other kind's
    /// is `units.<kind>.cost_per_second`. One accessor over both, because the
    /// caller has a [`UnitKind`] and should not have to know which block the
    /// number lives in.
    ///
    /// `None` when the `units` block or that kind's row is absent.
    #[must_use]
    pub const fn cost_per_second(&self, kind: UnitKind) -> i32 {
        self.unit(kind).cost_per_second
    }

    /// One unit kind's hit points at full condition: `units.<kind>.hp`, or
    /// `commander.hp` for the commander. Every row is refused at load when it
    /// is missing or out of range, so this has an answer for every kind.
    #[must_use]
    pub const fn unit_hp(&self, kind: UnitKind) -> Hp {
        self.unit(kind).hp
    }

    /// One unit kind's power draw, `units.<kind>.draw_kw` (zero for the
    /// commander).
    #[must_use]
    pub const fn unit_draw_kw(&self, kind: UnitKind) -> Kw {
        self.unit(kind).draw
    }

    /// One unit kind's whole row ([`UnitRow`]).
    #[must_use]
    pub const fn unit(&self, kind: UnitKind) -> UnitRow {
        match kind {
            UnitKind::Commander => self.kinds.commander,
            UnitKind::BuildDrone => self.kinds.build_drone,
            UnitKind::MiningDrone => self.kinds.mining_drone,
            UnitKind::RepairDrone => self.kinds.repair_drone,
            UnitKind::Raider => self.kinds.raider,
            UnitKind::Scout => self.kinds.scout,
        }
    }

    /// One structure kind's row, `structures.<kind>`, or `None` for the
    /// wall and the cable, which have **no** structure row by design: each is
    /// priced by the voxel ([`RulesTable::wall_cost_per_voxel`]) and no structure row ever
    /// holds one (`crate::world::World::raise_structure` and the snapshot's
    /// restore refuse it, and the compile's one blueprint is the Generator).
    #[must_use]
    pub const fn structure(&self, kind: StructureKind) -> Option<StructureRow> {
        match kind {
            StructureKind::Generator => Some(self.kinds.generator),
            StructureKind::Autocannon => Some(self.kinds.autocannon),
            StructureKind::Mortar => Some(self.kinds.mortar),
            StructureKind::SurveyPost => Some(self.kinds.survey_post),
            StructureKind::ResonanceSpire => Some(self.kinds.resonance_spire),
            StructureKind::Sentry => Some(self.kinds.sentry),
            StructureKind::ProvingHouse => Some(self.kinds.proving_house),
            StructureKind::SensorSpire => Some(self.kinds.sensor_spire),
            StructureKind::RadioMast => Some(self.kinds.radio_mast),
            StructureKind::Wall | StructureKind::Cable => None,
        }
    }

    /// Whether a Sentry's fire may land on its own seat's Keybearer,
    /// `structures.sentry_fires_on_own_keybearer`. The owner ruled it false
    /// (decisions-log item 229, point 70; item 237): every deployment carries
    /// its birthright, the trust its Keybearer hard-codes into it as it
    /// deploys, and cannot turn on that Keybearer. A row, so the other answer
    /// is a change of data.
    #[must_use]
    pub const fn sentry_fires_on_own_keybearer(&self) -> bool {
        self.kinds.sentry_fires_on_own_keybearer
    }

    /// A placed beacon's row, `structures.beacon`.
    #[must_use]
    pub const fn beacon_row(&self) -> StructureRow {
        self.kinds.beacon
    }

    /// A seat's core's hit points, `beacon.core_hp`.
    #[must_use]
    pub const fn core_hp(&self) -> Hp {
        self.kinds.core_hp
    }

    /// The core's own autocannon, `beacon.core_weapon` (spec section 4).
    #[must_use]
    pub const fn core_weapon(&self) -> crate::arms::WeaponRow {
        self.kinds.core_weapon
    }

    /// Combat's and the materials' rows ([`crate::arms::CombatRows`]).
    #[must_use]
    pub const fn combat(&self) -> crate::arms::CombatRows {
        self.combat
    }

    /// Build's S2 rows ([`crate::site::SiteRows`]).
    #[must_use]
    pub const fn site(&self) -> crate::site::SiteRows {
        self.site
    }

    /// The buried cable's price and time per voxel and its depth
    /// (`structures.cable_cost_per_voxel`, `structures.cable_ms_per_voxel`,
    /// `materials.cable_depth_voxels`; S4's slice 3).
    #[must_use]
    pub const fn cable(&self) -> crate::cable::CableRows {
        self.cable
    }

    /// Research's rows and the scan's time (M5; `study.*` and `scan.*`).
    #[must_use]
    pub const fn study(&self) -> &crate::study::StudyRows {
        &self.study
    }

    /// The `sensing` block (M7's `sense0`; `sensing.*`), typed at load.
    #[must_use]
    pub const fn sensing(&self) -> &crate::sight::rows::SensingRows {
        &self.sensing
    }

    /// The `radio` block (M8's `voice2a`; `radio.*`), typed at load.
    #[must_use]
    pub const fn radio(&self) -> &crate::radio::RadioRows {
        &self.radio
    }

    /// What tampering takes (M6; `tamper.*`).
    #[must_use]
    pub const fn tamper(&self) -> &crate::tamper::TamperRows {
        &self.tamper
    }

    /// The Attack mandate's rows: the route surcharge, the charge's cut,
    /// fuse and price, and the reach window (S2's `atk`).
    #[must_use]
    pub const fn attack(&self) -> crate::attack::AttackRows {
        self.attack
    }

    /// How far past its Stake's sphere a guard goes to look where guns were heard, under
    /// `WHILE_IN_REACH`, in whole voxels (`defend.look_past_sphere_voxels`; M8's `ears4`).
    #[must_use]
    pub const fn look_past_sphere_voxels(&self) -> i16 {
        self.look_past_sphere_voxels
    }

    /// How far beyond its sphere's edge a Defend beacon's pickets patrol, in
    /// whole voxels (`defend.picket_radius_voxels`; S2's `dfnd`).
    #[must_use]
    pub const fn picket_radius_voxels(&self) -> i16 {
        self.picket_radius_voxels
    }

    /// How many different vents a seat's finished, powered Generators must tap
    /// at a settlement to earn the Resonance Spire's licence
    /// (`licences.resonance_vents`; spec section 8, decision 6). At least one.
    #[must_use]
    pub const fn resonance_vents(&self) -> NonZeroU32 {
        self.resonance_vents
    }

    /// How many standing Stakes at a settlement earn the Radio Mast's licence
    /// (`licences.radio_mast_beacons`; spec section 8). At least one.
    #[must_use]
    pub const fn radio_mast_beacons(&self) -> NonZeroU32 {
        self.radio_mast_beacons
    }

    /// A beacon's sphere radius while a finished Resonance Spire stands on it,
    /// in whole voxels (E3). Read through [`crate::spire::radius_voxels`], the
    /// one function that decides which radius a beacon has.
    #[must_use]
    pub const fn grown_sphere_radius_voxels(&self) -> i16 {
        self.grown_sphere_radius_voxels
    }

    /// How many ticks a Resonance Spire takes to go up, from its queue to its
    /// last hit point, while its beacon's fabricator works on it
    /// (`structures.resonance_spire_build_ms` over the tick's length; spec
    /// section 8's "about 60 s" is 1 200). Never nought, and exact: a row that
    /// is not a positive whole number of ticks does not load.
    #[must_use]
    pub const fn spire_build_ticks(&self) -> NonZeroU32 {
        self.spire_build_ticks
    }

    /// The Sensor Spire's build time and its pulse's radius and period
    /// ([`crate::sensor_spire::SensorSpireRows`]; M7).
    #[must_use]
    pub const fn sensor_spire(&self) -> crate::sensor_spire::SensorSpireRows {
        self.sensor_spire
    }

    /// How many ticks a Radio Mast takes to go up while its beacon's fabricator
    /// works on it (`structures.radio_mast_build_ms`; M8). Never nought.
    #[must_use]
    pub const fn radio_mast_build_ticks(&self) -> NonZeroU32 {
        self.radio_mast_build_ticks
    }

    /// How many ticks a beacon's fabricator takes to raise a structure of
    /// `kind`, or `None` for a kind no fabricator raises: every kind but the
    /// capability structures ([`StructureKind::is_capability`]), which drones
    /// build at `structures.build_hp_per_second`.
    #[must_use]
    pub const fn fabricator_ticks(&self, kind: StructureKind) -> Option<NonZeroU32> {
        match kind {
            StructureKind::ResonanceSpire => Some(self.spire_build_ticks),
            StructureKind::SensorSpire => Some(self.sensor_spire.build_ticks),
            StructureKind::RadioMast => Some(self.radio_mast_build_ticks),
            StructureKind::Generator
            | StructureKind::Autocannon
            | StructureKind::Mortar
            | StructureKind::SurveyPost
            | StructureKind::Wall
            | StructureKind::Sentry
            | StructureKind::Cable
            | StructureKind::ProvingHouse => None,
        }
    }

    /// How many ticks a Sentry's challenge runs before its answer, or its
    /// absence, is read (`structures.sentry_challenge_ms`; S4's slice 2).
    #[must_use]
    pub const fn sentry_challenge_ticks(&self) -> NonZeroU32 {
        self.sentry_challenge_ticks
    }

    /// The first round's match setting when a match names none
    /// (`match.first_round`; S4's slice 2).
    #[must_use]
    pub const fn first_round(&self) -> crate::holdfast::FirstRound {
        self.first_round
    }

    /// The HPA* decomposition's shape: the cluster edge
    /// (`locomotion.hpa_cluster_voxels`), `pathing.long_run` and
    /// `pathing.smooth_lookahead`, refused at load as
    /// [`crate::pathing::clusters::ClusterShape::read`] says.
    #[must_use]
    pub const fn cluster_shape(&self) -> crate::pathing::clusters::ClusterShape {
        self.cluster_shape
    }

    /// The bottom layers of every column generation writes as bedrock,
    /// `materials.bedrock_layers_voxels`: at least one.
    #[must_use]
    pub const fn bedrock_layers_voxels(&self) -> i16 {
        self.combat.bedrock_layers_voxels
    }

    /// One wall voxel's price, `structures.wall_cost_per_voxel`.
    #[must_use]
    pub const fn wall_cost_per_voxel(&self) -> Money {
        self.kinds.wall_cost_per_voxel
    }

    /// The kin tag's price per unit, `units.kin_tag_cost_dollars` (M5's
    /// `study1k`; `study.md` section 5): paid with each unit a beacon makes
    /// while its kin-tag setting is on. At least one dollar.
    #[must_use]
    pub const fn kin_tag_cost(&self) -> Money {
        self.kinds.kin_tag_cost
    }

    /// Item 22's threshold, `economy.backlog_threshold_per_drone`: work items
    /// per available drone above which a fabricator produces.
    #[must_use]
    pub const fn backlog_threshold_per_drone(&self) -> u32 {
        self.kinds.backlog_threshold_per_drone
    }

    /// A recycled beacon's refund in whole percent of its remaining value,
    /// `economy.recycle_refund_percent`.
    #[must_use]
    pub const fn recycle_refund_percent(&self) -> u32 {
        self.kinds.recycle_refund_percent
    }

    /// The decision cadence in game milliseconds, `match.decision_tick_ms`.
    #[must_use]
    pub const fn decision_tick_ms(&self) -> i32 {
        self.kinds.decision_tick_ms
    }

    /// A mining drone's time per voxel in game milliseconds,
    /// `economy.mining_ms_per_voxel`.
    #[must_use]
    pub const fn mining_ms_per_voxel(&self) -> i32 {
        self.kinds.mining_ms_per_voxel
    }

    /// Read a rules table from canonical proto JSON.
    ///
    /// The decode is `pharmakos-proto`'s and nobody else's (item 74): one
    /// codec, driven by the checked-in descriptor set, so the sim cannot read a
    /// file the verifier would reject. An unknown field is therefore
    /// **rejected** with a JSON Pointer, never ignored and never stripped (spec
    /// section 10, "Load never strips").
    ///
    /// # Errors
    ///
    /// Returns [`RulesError::Json`] carrying the codec's own pointer, or
    /// whatever [`RulesTable::from_message`] finds wrong with the values.
    pub fn from_canonical_json(text: &str) -> Result<RulesTable, RulesError> {
        let message: gp::v1::RulesTable =
            pharmakos_proto::json::decode(text).map_err(RulesError::Json)?;
        RulesTable::from_message(&message)
    }

    /// Take the sim's view of a decoded [`gp::v1::RulesTable`].
    ///
    /// Every block the sim reads is **required**. Proto3 cannot tell an absent
    /// message from an empty one, so a missing `locomotion` would otherwise
    /// arrive as a table of zeroes and a unit that never moves — a silent wrong
    /// answer, which is the failure mode the rules table exists to prevent.
    ///
    /// # Errors
    ///
    /// Returns [`RulesError::MissingBlock`] when a block the sim reads is
    /// absent, [`RulesError::OutOfRange`] when a value does not fit the sim's
    /// own type for it, [`RulesError::Power`] when the power phase refuses the
    /// table ([`PowerRules::read`]: a missing or oversized `kW` row, or rows
    /// under which a seat's supply or draw could leave a signed 32-bit `kW`),
    /// or [`RulesError::Json`] when the message will not render back to
    /// canonical JSON — which is what `rules_hash` is over, so a table that
    /// cannot be rendered is a table that cannot be hashed and must not become
    /// a [`RulesTable`].
    #[allow(
        clippy::too_many_lines,
        reason = "one typed read per row the tick reads, every one refused before the table exists; split, the view's fields would be handed between functions as a parameter list as long as the body"
    )]
    pub fn from_message(message: &gp::v1::RulesTable) -> Result<RulesTable, RulesError> {
        let locomotion = message
            .locomotion
            .as_ref()
            .ok_or(RulesError::MissingBlock("locomotion"))?;
        let broadphase = message
            .broadphase
            .as_ref()
            .ok_or(RulesError::MissingBlock("broadphase"))?;
        let mesher = message
            .mesher
            .as_ref()
            .ok_or(RulesError::MissingBlock("mesher"))?;
        let matched = message
            .r#match
            .as_ref()
            .ok_or(RulesError::MissingBlock("match"))?;
        let map = message
            .map
            .as_ref()
            .ok_or(RulesError::MissingBlock("map"))?;
        let commander = message
            .commander
            .as_ref()
            .ok_or(RulesError::MissingBlock("commander"))?;
        let economy = message
            .economy
            .as_ref()
            .ok_or(RulesError::MissingBlock("economy"))?;
        band_rows_of(economy)?;
        percent_rows_of(economy)?;
        let ore_yield_per_voxel =
            economy
                .ore_yield_per_voxel_dollars
                .ok_or(RulesError::MissingBlock(
                    "economy.ore_yield_per_voxel_dollars",
                ))?;
        let mining_carry_voxels =
            NonZeroU32::new(economy.mining_carry_voxels).ok_or_else(|| RulesError::OutOfRange {
                field: "economy.mining_carry_voxels".to_owned(),
                value: "0; a drone that carries nothing never delivers".to_owned(),
            })?;

        let squares = squares_of(map)?;
        let sphere_radius_voxels = sphere_radius_of(message)?;
        let typed = TypedRows::read(message, commander)?;
        let kinds = KindRows::read(message)?;
        let combat = crate::arms::CombatRows::read(message)?;
        let site = crate::site::SiteRows::read(message)?;
        let cable = crate::cable::CableRows::read(message)?;
        let study = crate::study::StudyRows::read(message)?;
        let tamper = crate::tamper::TamperRows::read(message)?;
        let sensing = crate::sight::rows::SensingRows::read(message)?;
        let radio = crate::radio::RadioRows::read(message)?;
        let attack = crate::attack::AttackRows::read(message)?;
        let grown_sphere_radius_voxels = grown_sphere_radius_of(message, sphere_radius_voxels)?;
        let picket_radius_voxels = picket_radius_of(message, grown_sphere_radius_voxels)?;
        let look_past_sphere_voxels = look_past_sphere_of(message, grown_sphere_radius_voxels)?;
        let spire_build_ticks = build_ticks_of(
            message,
            "structures.resonance_spire_build_ms",
            |structures| structures.resonance_spire_build_ms,
        )?;
        let sensor_spire = crate::sensor_spire::SensorSpireRows::read(message)?;
        let radio_mast_build_ticks =
            build_ticks_of(message, "structures.radio_mast_build_ms", |structures| {
                structures.radio_mast_build_ms
            })?;
        let sentry_challenge_ticks = sentry_challenge_ticks_of(message)?;
        let first_round = first_round_of(message)?;
        let resonance_vents = resonance_vents_of(message)?;
        let radio_mast_beacons = radio_mast_beacons_of(message)?;
        let hpa_cluster_voxels = signed(
            "locomotion.hpa_cluster_voxels",
            locomotion.hpa_cluster_voxels,
        )?;
        let cluster_shape =
            crate::pathing::clusters::ClusterShape::read(message, hpa_cluster_voxels)?;

        let segment_lengths_ms = segment_lengths_of(matched)?;

        let query_pad_voxels = query_pad_of(locomotion, &kinds)?;
        path_cost_fits(locomotion, map)?;
        let repath_cap_per_tick = core::num::NonZeroU32::new(locomotion.repath_cap_per_tick)
            .ok_or_else(|| RulesError::OutOfRange {
                field: "locomotion.repath_cap_per_tick".to_owned(),
                value: "0; at a cap of nought no waiting walker is ever served a route".to_owned(),
            })?;
        let canonical = pharmakos_proto::json::encode(message).map_err(RulesError::Json)?;

        let table = RulesTable {
            message: message.clone(),
            economy: *economy,
            ore_yield_per_voxel,
            canonical,
            mesher_drain_surfaces: mesher.surfaces_per_frame,
            mesher_drain_bytes: mesher.bytes_per_frame,
            step_cardinal: core::num::NonZeroI32::new(signed(
                "locomotion.step_cost_cardinal",
                locomotion.step_cost_cardinal,
            )?)
            .ok_or_else(|| RulesError::OutOfRange {
                field: "locomotion.step_cost_cardinal".to_owned(),
                value: "0; a step that costs nothing lets a walker cross the map in a tick"
                    .to_owned(),
            })?,
            step_diagonal: signed(
                "locomotion.step_cost_diagonal",
                locomotion.step_cost_diagonal,
            )?,
            climb_surcharge: signed("locomotion.climb_surcharge", locomotion.climb_surcharge)?,
            headroom_voxels: signed("locomotion.headroom_voxels", locomotion.headroom_voxels)?,
            query_pad_voxels,
            move_cost_per_tick: signed(
                "locomotion.move_cost_per_tick",
                locomotion.move_cost_per_tick,
            )?,
            repath_cap_per_tick,
            csr_cell_size_voxels: signed(
                "broadphase.cell_size_voxels",
                broadphase.cell_size_voxels,
            )?,
            segment_lengths_ms,
            squares,
            map_size_voxels: [
                signed("map.size_x", map.size_x)?,
                signed("map.size_y", map.size_y)?,
                signed("map.size_z", map.size_z)?,
            ],
            map_last_voxel: [
                last_voxel("map.size_x", map.size_x)?,
                last_voxel("map.size_y", map.size_y)?,
                last_voxel("map.size_z", map.size_z)?,
            ],
            commander_cost_per_second: signed(
                "commander.cost_per_second",
                commander.cost_per_second,
            )?,
            hpa_cluster_voxels,
            fog_cost_numerator: signed(
                "locomotion.fog_cost_numerator",
                locomotion.fog_cost_numerator,
            )?,
            fog_cost_denominator: signed(
                "locomotion.fog_cost_denominator",
                locomotion.fog_cost_denominator,
            )?,
            mining_carry_voxels,
            sphere_radius_voxels,
            arrive_radius_voxels: typed.arrive_radius_voxels,
            interface_range_voxels: typed.interface_range_voxels,
            build_hp_per_tick: typed.build_hp_per_tick,
            power: typed.power,
            kinds,
            combat,
            site,
            cable,
            study,
            tamper,
            sensing,
            radio,
            attack,
            picket_radius_voxels,
            look_past_sphere_voxels,
            resonance_vents,
            radio_mast_beacons,
            grown_sphere_radius_voxels,
            spire_build_ticks,
            sensor_spire,
            radio_mast_build_ticks,
            sentry_challenge_ticks,
            first_round,
            cluster_shape,
        };
        longest_row_fits(&table)?;
        Ok(table)
    }

    /// Read the rules table from a file.
    ///
    /// # Errors
    ///
    /// Returns [`RulesError::Io`] when the file cannot be read, or whatever
    /// [`RulesTable::from_canonical_json`] returns.
    pub fn load(path: &std::path::Path) -> Result<RulesTable, RulesError> {
        let text = std::fs::read_to_string(path).map_err(|error| RulesError::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        })?;
        RulesTable::from_canonical_json(&text)
    }
}

/// Refuses a table under which the longest row a playbook within the size
/// budget can write would take longer than the sim's `i32` of milliseconds
/// ([`crate::interpreter::InterfaceTimes::longest_row_ms`], the sum
/// [`crate::interpreter::Row::duration_ms`] takes), so that no such playbook
/// compiles to `PlanError::RowTooLong` on a loaded table (S3's `p3fix`, from
/// `vfyq2`'s reviews). This loader is the one door for that bound: every
/// `RulesTable` is built here, so the verifier, which once refused the same
/// tables with its own `RulesGap::RowPastTheSim` (retired by `p3fix`), is
/// only ever handed a table this check took.
///
/// # Why a table with no rate card passes this check
///
/// A table with no `interface_times` or `verifier` block, or with a negative
/// rate, has no row to bound, and this check is not where it is refused: the
/// compile refuses every playbook on such a table with its own reason
/// (`PlanError::MissingBlock`, `PlanError::NegativeRate`), and the verifier
/// refuses the table (`RulesGap::MissingBlock`, `RulesGap::Negative`), so no
/// playbook qualifies or compiles under it. The loader takes it because the
/// sim's own tests load such tables to reach those refusals
/// (`tests/build.rs`). `Ok` here is "no row to bound", never "the row fits".
///
/// # Errors
///
/// [`RulesError::RowPastTheSim`], naming the three rates and the budget.
fn longest_row_fits(table: &RulesTable) -> Result<(), RulesError> {
    let (Some(rates), Some(verifier)) = (
        table.message.interface_times.as_ref(),
        table.message.verifier.as_ref(),
    ) else {
        // No rate card or no budget: no row to bound (the docs above).
        return Ok(());
    };
    let Ok(times) = crate::interpreter::InterfaceTimes::from_rules(table) else {
        // A negative rate: no row to bound (the docs above).
        return Ok(());
    };
    let budget = verifier.size_budget_units;
    match times.longest_row_ms(budget) {
        Ok(_) => Ok(()),
        Err(_) => Err(RulesError::RowPastTheSim {
            switch_ms: rates.switch_mandate_ms,
            edit_max_ms: rates.edit_settings_max_ms,
            build_target_ms: rates.build_target_ms,
            budget,
        }),
    }
}

/// The step costs' bound by what the arithmetic needs (lane `p3fix`, fix
/// pass 4): a path's cost is an `i32`, and a simple path on the map takes at
/// most `columns − 1` steps, each costing at most the dearest step, a diagonal
/// with a climb. So the rules must hold
///
/// `(step_cost_diagonal + climb_surcharge) × (size_x × size_y − 1) ≤ i32::MAX`
///
/// and the grid optimum's bucket ring, `2 × max step + 1` buckets
/// ([`crate::pathing::reach`]), is small by consequence: on the committed
/// 384-by-384 map at most 29 127 buckets.
///
/// Exact in `u128`: the columns are a `u32` times a `u32` (under 2^64) and the
/// dearest step a `u32` plus a `u32` (under 2^33), so no product here can pass
/// it, and nothing saturates.
///
/// # Errors
///
/// [`RulesError::OutOfRange`] naming `locomotion.climb_surcharge` when the
/// dearest step times the map's steps passes `i32::MAX` (or
/// `locomotion.step_cost_diagonal` when the diagonal alone does); a map axis
/// of no voxel is refused first, in the words the axis check has always used
/// ([`last_voxel`]).
fn path_cost_fits(
    locomotion: &gp::v1::rules_table::Locomotion,
    map: &gp::v1::rules_table::Map,
) -> Result<(), RulesError> {
    // Each axis holds at least one voxel (the axis check's own refusal,
    // answered first), so the map has at least one column and `- 1` holds.
    last_voxel("map.size_x", map.size_x)?;
    last_voxel("map.size_y", map.size_y)?;
    let steps = u128::from(map.size_x) * u128::from(map.size_y) - 1;
    let diagonal = u128::from(locomotion.step_cost_diagonal);
    let dearest = diagonal + u128::from(locomotion.climb_surcharge);
    let most = u128::from(i32::MAX.unsigned_abs());
    if dearest * steps <= most {
        return Ok(());
    }
    let field = if diagonal * steps > most {
        "locomotion.step_cost_diagonal"
    } else {
        "locomotion.climb_surcharge"
    };
    Err(RulesError::OutOfRange {
        field: field.to_owned(),
        value: format!(
            "a dearest step of {dearest} over the {steps} steps a path can take on the map passes \
             i32::MAX, the most a path's cost holds"
        ),
    })
}

/// The broadphase pad (S2's plan, E11): the most any unit can move in one
/// tick, in whole voxels.
///
/// A walker adds its kind's `cost_per_second` to an accumulator every tick and
/// spends `step * TICK_HZ` of it a step; the accumulator is reset when a route
/// ends or is asked again ([`crate::pathing::router::Router::advance`]), so
/// what it carries into a tick is less than the dearest step's price. In one
/// tick it therefore takes at most `(fastest + dearest - 1) / cheapest` steps,
/// and each moves one column across or diagonally and at most one voxel up or
/// down, a distance under two voxels: the pad is twice the step count.
///
/// # Errors
///
/// [`RulesError::OutOfRange`] for a step that costs nothing, which would let a
/// walker cross the map in a tick; for a diagonal step cheaper than a cardinal
/// one or dearer than two, which no lower bound the searches use can price;
/// and for a pad past a voxel coordinate.
fn query_pad_of(
    locomotion: &gp::v1::rules_table::Locomotion,
    kinds: &KindRows,
) -> Result<i16, RulesError> {
    let refused = |field: &str, value: String| RulesError::OutOfRange {
        field: field.to_owned(),
        value,
    };
    let tick_hz = i64::from(TICK_HZ);
    let cardinal = i64::from(locomotion.step_cost_cardinal);
    let diagonal = i64::from(locomotion.step_cost_diagonal);
    let climb = i64::from(locomotion.climb_surcharge);
    if cardinal == 0 || diagonal == 0 {
        return Err(refused(
            if cardinal == 0 {
                "locomotion.step_cost_cardinal"
            } else {
                "locomotion.step_cost_diagonal"
            },
            format!(
                "{cardinal} cardinal, {diagonal} diagonal; a step that costs nothing lets a walker \
                 cross the map in a tick"
            ),
        ));
    }
    // The octile bound and every search's admissibility rest on this shape:
    // a diagonal never cheaper than a cardinal step (or a zigzag of diagonals
    // beats the straight line the bound prices) and never dearer than two (or
    // two cardinal steps beat the diagonal it prices). The climb surcharge is
    // a `uint32`, never negative, so it only adds.
    if diagonal < cardinal || diagonal > cardinal.saturating_mul(2) {
        return Err(refused(
            "locomotion.step_cost_diagonal",
            format!(
                "{diagonal}, against a cardinal step of {cardinal}; a diagonal step costs at \
                 least one cardinal step and at most two"
            ),
        ));
    }
    let fastest = [
        kinds.commander,
        kinds.build_drone,
        kinds.mining_drone,
        kinds.repair_drone,
        kinds.raider,
        kinds.scout,
    ]
    .iter()
    .map(|row| i64::from(row.cost_per_second))
    .fold(0_i64, i64::max);
    let cheapest = cardinal.min(diagonal).saturating_mul(tick_hz);
    let dearest = diagonal
        .max(cardinal)
        .saturating_add(climb)
        .saturating_mul(tick_hz);
    let steps = fastest
        .saturating_add(dearest)
        .saturating_sub(1)
        .checked_div(cheapest)
        .ok_or_else(|| refused("locomotion.step_cost_cardinal", "0".to_owned()))?;
    let voxels = steps.saturating_mul(2);
    i16::try_from(voxels).map_err(|_| {
        refused(
            "locomotion",
            format!("a tick's walk of {voxels} voxels; the pad is a voxel length"),
        )
    })
}

/// `beacon.sphere_radius_voxels` as the resolver reads it: present, and a
/// voxel length.
fn sphere_radius_of(message: &gp::v1::RulesTable) -> Result<i16, RulesError> {
    let beacon = message
        .beacon
        .as_ref()
        .ok_or(RulesError::MissingBlock("beacon"))?;
    i16::try_from(beacon.sphere_radius_voxels).map_err(|_| RulesError::OutOfRange {
        field: "beacon.sphere_radius_voxels".to_owned(),
        value: format!(
            "{}; a sphere's radius is a voxel length, at most {}",
            beacon.sphere_radius_voxels,
            i16::MAX
        ),
    })
}

/// The sphere's radius under a finished Resonance Spire (S3's `lic`; E3,
/// decision 6): `beacon.sphere_radius_voxels` plus
/// `structures.resonance_spire_sphere_bonus_voxels`, the bonus a voxel length
/// and the sum one too, checked as [`picket_radius_of`] checks its sum
/// (decisions-log item 156).
fn grown_sphere_radius_of(
    message: &gp::v1::RulesTable,
    sphere_radius_voxels: i16,
) -> Result<i16, RulesError> {
    let structures = message
        .structures
        .as_ref()
        .ok_or(RulesError::MissingBlock("structures"))?;
    i16::try_from(structures.resonance_spire_sphere_bonus_voxels)
        .ok()
        .and_then(|bonus| bonus.checked_add(sphere_radius_voxels))
        .ok_or_else(|| RulesError::OutOfRange {
            field: "structures.resonance_spire_sphere_bonus_voxels".to_owned(),
            value: format!(
                "{}; a Spire's sphere, the base radius and this, is a voxel length, at most {}",
                structures.resonance_spire_sphere_bonus_voxels,
                i16::MAX
            ),
        })
}

/// A licensed building's build time, the row `field` that `ms` reads, as the
/// ticks it takes to go up (the Resonance Spire's, S3's `tune3`; the Radio
/// Mast's, M8): present, positive, and a whole number of ticks, so the
/// fabricator spreads its hit points over a count that is never nought
/// and no rounding rule decides how long "about 60 s" is.
fn build_ticks_of(
    message: &gp::v1::RulesTable,
    field: &str,
    ms: impl Fn(&gp::v1::rules_table::Structures) -> u32,
) -> Result<NonZeroU32, RulesError> {
    let structures = message
        .structures
        .as_ref()
        .ok_or(RulesError::MissingBlock("structures"))?;
    let build_ms = ms(structures);
    let refused = |why: &str| RulesError::OutOfRange {
        field: field.to_owned(),
        value: format!("{build_ms}; {why}"),
    };
    let tick_ms = MS_PER_TICK.unsigned_abs();
    if build_ms.checked_rem(tick_ms) != Some(0) {
        return Err(refused(
            "the build time must be a whole number of ticks, or how long the building \
             takes would need a rounding rule",
        ));
    }
    build_ms
        .checked_div(tick_ms)
        .and_then(NonZeroU32::new)
        .ok_or_else(|| refused("a building that takes no time has no tick to go up in"))
}

/// `structures.sentry_challenge_ms` as the challenge reads it (S4's slice 2):
/// present, positive, and a whole number of ticks, so a challenge's answer is
/// read on a tick and no rounding rule decides which.
fn sentry_challenge_ticks_of(message: &gp::v1::RulesTable) -> Result<NonZeroU32, RulesError> {
    let structures = message
        .structures
        .as_ref()
        .ok_or(RulesError::MissingBlock("structures"))?;
    let challenge_ms = structures.sentry_challenge_ms;
    let refused = |why: &str| RulesError::OutOfRange {
        field: "structures.sentry_challenge_ms".to_owned(),
        value: format!("{challenge_ms}; {why}"),
    };
    let tick_ms = MS_PER_TICK.unsigned_abs();
    if challenge_ms.checked_rem(tick_ms) != Some(0) {
        return Err(refused(
            "the challenge's time must be a whole number of ticks, or the tick its answer is \
             read on would need a rounding rule",
        ));
    }
    challenge_ms
        .checked_div(tick_ms)
        .and_then(NonZeroU32::new)
        .ok_or_else(|| {
            refused("a challenge answered at once would read an answer on the beat it was put")
        })
}

/// `match.first_round` (S4's slice 2): one of the three settings the owner
/// ruled (decisions-log item 229, point 58); unset is refused, since a table
/// that names no default would leave the match to a guess.
fn first_round_of(message: &gp::v1::RulesTable) -> Result<crate::holdfast::FirstRound, RulesError> {
    let block = message
        .r#match
        .as_ref()
        .ok_or(RulesError::MissingBlock("match"))?;
    crate::holdfast::FirstRound::of_wire(block.first_round).ok_or_else(|| RulesError::OutOfRange {
        field: "match.first_round".to_owned(),
        value: format!(
            "{}; the first round's setting is one of cold_start, home_vouched or warm_start",
            block.first_round
        ),
    })
}

/// `defend.picket_radius_voxels` as the Defend mandate reads it (S2's
/// `dfnd`): present, and a voxel length whose sum with the sphere's largest
/// radius -- a Spire's, since S3's `lic` -- is one too, so the picket's ring
/// is a place on the map's coordinates.
fn picket_radius_of(
    message: &gp::v1::RulesTable,
    largest_sphere_voxels: i16,
) -> Result<i16, RulesError> {
    let defend = message
        .defend
        .as_ref()
        .ok_or(RulesError::MissingBlock("defend"))?;
    i16::try_from(defend.picket_radius_voxels)
        .ok()
        .filter(|radius| radius.checked_add(largest_sphere_voxels).is_some())
        .ok_or_else(|| RulesError::OutOfRange {
            field: "defend.picket_radius_voxels".to_owned(),
            value: format!(
                "{}; the picket's ring, the sphere's radius and this, is a voxel length, at most {}",
                defend.picket_radius_voxels,
                i16::MAX
            ),
        })
}

/// `defend.look_past_sphere_voxels` as a guard that goes to look reads it (M8's `ears4`):
/// present, at least 1, and a voxel length whose sum with the sphere's largest radius is one
/// too.
fn look_past_sphere_of(
    message: &gp::v1::RulesTable,
    largest_sphere_voxels: i16,
) -> Result<i16, RulesError> {
    let defend = message
        .defend
        .as_ref()
        .ok_or(RulesError::MissingBlock("defend"))?;
    i16::try_from(defend.look_past_sphere_voxels)
        .ok()
        .filter(|past| *past > 0 && past.checked_add(largest_sphere_voxels).is_some())
        .ok_or_else(|| RulesError::OutOfRange {
            field: "defend.look_past_sphere_voxels".to_owned(),
            value: format!(
                "{}; at least 1, and with the sphere's radius a voxel length, at most {}",
                defend.look_past_sphere_voxels,
                i16::MAX
            ),
        })
}

/// `licences.resonance_vents` as the Ledger's licence check reads it (S3's
/// `lic`): the block present, and at least one vent, since a trigger of none
/// would award every seat the licence at its first settlement and so license
/// nothing (decisions-log item 156).
fn resonance_vents_of(message: &gp::v1::RulesTable) -> Result<NonZeroU32, RulesError> {
    let licences = message
        .licences
        .as_ref()
        .ok_or(RulesError::MissingBlock("licences"))?;
    NonZeroU32::new(licences.resonance_vents).ok_or_else(|| RulesError::OutOfRange {
        field: "licences.resonance_vents".to_owned(),
        value: "0; a trigger of no vents awards every seat the licence at its first settlement"
            .to_owned(),
    })
}

/// `licences.radio_mast_beacons`, as [`resonance_vents_of`] reads its own: at least one.
fn radio_mast_beacons_of(message: &gp::v1::RulesTable) -> Result<NonZeroU32, RulesError> {
    let licences = message
        .licences
        .as_ref()
        .ok_or(RulesError::MissingBlock("licences"))?;
    NonZeroU32::new(licences.radio_mast_beacons).ok_or_else(|| RulesError::OutOfRange {
        field: "licences.radio_mast_beacons".to_owned(),
        value: "0; a trigger of no Stakes awards every seat the licence at its first settlement"
            .to_owned(),
    })
}

/// The rows S1's `build` lane reads typed at load, so the tick reads each as
/// it is: the commander's two radii, the build rate and the power rows.
struct TypedRows {
    arrive_radius_voxels: i16,
    interface_range_voxels: i16,
    build_hp_per_tick: Hp,
    power: PowerRules,
}

impl TypedRows {
    fn read(
        message: &gp::v1::RulesTable,
        commander: &gp::v1::rules_table::Commander,
    ) -> Result<TypedRows, RulesError> {
        Ok(TypedRows {
            arrive_radius_voxels: voxel_length(
                "commander.arrive_radius_voxels",
                commander.arrive_radius_voxels,
            )?,
            interface_range_voxels: voxel_length(
                "commander.interface_range_voxels",
                commander.interface_range_voxels,
            )?,
            build_hp_per_tick: build_hp_per_tick_of(message)?,
            power: PowerRules::read(message).map_err(RulesError::Power)?,
        })
    }
}

/// `match.segment_lengths_ms` as the runner reads it: at least one segment,
/// and no more than the encoding bounds.
fn segment_lengths_of(matched: &gp::v1::rules_table::Match) -> Result<Vec<i32>, RulesError> {
    if matched.segment_lengths_ms.is_empty() {
        return Err(RulesError::OutOfRange {
            field: "match.segment_lengths_ms".to_owned(),
            value: "an empty ladder; a match plays at least one segment".to_owned(),
        });
    }
    if matched.segment_lengths_ms.len() > MAX_SEGMENT_LENGTHS {
        return Err(RulesError::OutOfRange {
            field: "match.segment_lengths_ms".to_owned(),
            value: format!(
                "{} entries; the encoding is bounded at {MAX_SEGMENT_LENGTHS}",
                matched.segment_lengths_ms.len()
            ),
        });
    }
    Ok(matched.segment_lengths_ms.clone())
}

/// The two percents `economy::percent_of` reads from `economy` that nothing
/// else bounds (`economy.salvage_percent` is read and bounded with the combat
/// rows): a `uint32` amount times either must fit `i64`, or `percent_of` could
/// not answer.
fn percent_rows_of(economy: &gp::v1::rules_table::Economy) -> Result<(), RulesError> {
    if economy.recycle_refund_percent > 100 {
        return Err(RulesError::OutOfRange {
            field: "economy.recycle_refund_percent".to_owned(),
            value: format!(
                "{}; a refund worth more than the thing recycled would make every recycle pay",
                economy.recycle_refund_percent
            ),
        });
    }
    // Not a game rule: the bound the arithmetic needs. (2^32 - 1) x (2^31 - 1)
    // is below 2^63. A fund of many times the BMI is the owner's to tune.
    if economy.award_fund_percent_of_bmi > i32::MAX.unsigned_abs() {
        return Err(RulesError::OutOfRange {
            field: "economy.award_fund_percent_of_bmi".to_owned(),
            value: format!(
                "{}; a percent past `i32::MAX` of a 32-bit BMI does not fit the `$` type",
                economy.award_fund_percent_of_bmi
            ),
        });
    }
    Ok(())
}

/// The settlement band's two percents as `economy::band_percent` and
/// `economy::bmi_for` read them: each a signed 32-bit percent. The band's
/// percent for any place on any ladder lies between the leader's malus and the
/// last place's bonus, so a table whose two rows fit is one whose ladder is
/// always paid (S1's `build` lane, decisions-log item 134: `bmi_for`'s reads
/// made typed).
fn band_rows_of(economy: &gp::v1::rules_table::Economy) -> Result<(), RulesError> {
    for (field, value) in [
        (
            "economy.scaling_last_place_bonus_percent",
            economy.scaling_last_place_bonus_percent,
        ),
        (
            "economy.scaling_leader_malus_percent",
            economy.scaling_leader_malus_percent,
        ),
    ] {
        if i32::try_from(value).is_err() {
            return Err(RulesError::OutOfRange {
                field: field.to_owned(),
                value: format!("{value}; a band percent is a signed 32-bit percent"),
            });
        }
    }
    Ok(())
}

/// A commander radius as the range tests read it: a voxel length.
fn voxel_length(field: &'static str, value: u32) -> Result<i16, RulesError> {
    i16::try_from(value).map_err(|_| RulesError::OutOfRange {
        field: field.to_owned(),
        value: format!("{value}; a radius is a voxel length, at most {}", i16::MAX),
    })
}

/// `structures.build_hp_per_second` as hit points per tick: present, positive,
/// and a whole multiple of the tick rate, so construction needs no accumulator
/// and no rounding rule (the row's own note in `rules.proto`).
fn build_hp_per_tick_of(message: &gp::v1::RulesTable) -> Result<Hp, RulesError> {
    let structures = message
        .structures
        .as_ref()
        .ok_or(RulesError::MissingBlock("structures"))?;
    let per_second = structures.build_hp_per_second;
    let refused = |why: &str| RulesError::OutOfRange {
        field: "structures.build_hp_per_second".to_owned(),
        value: format!("{per_second}; {why}"),
    };
    if per_second == 0 {
        return Err(refused(
            "a drone that adds nothing never finishes a structure",
        ));
    }
    if per_second.checked_rem(TICK_HZ) != Some(0) {
        return Err(refused(
            "the rate must be whole hit points per tick at the tick rate, or construction would \
             need an accumulator and a rounding rule",
        ));
    }
    per_second
        .checked_div(TICK_HZ)
        .and_then(|per_tick| i32::try_from(per_tick).ok())
        .map(Hp::new)
        .ok_or_else(|| refused("past a hit-point count"))
}

/// A map axis's last voxel, `size - 1`, as a voxel coordinate: an empty axis
/// and one wider than a coordinate holds are refused.
fn last_voxel(field: &'static str, size: u32) -> Result<i16, RulesError> {
    size.checked_sub(1)
        .and_then(|last| i16::try_from(last).ok())
        .ok_or_else(|| RulesError::OutOfRange {
            field: field.to_owned(),
            value: format!(
                "{size}; a map axis holds 1 to {} voxels, each a voxel coordinate",
                i32::from(i16::MAX) + 1
            ),
        })
}

/// The schema spells the move costs `uint32`; the sim's path arithmetic is
/// signed, so the narrowing is a decision and gets one (AGENTS.md §4.3).
fn signed(field: &'static str, value: u32) -> Result<i32, RulesError> {
    i32::try_from(value).map_err(|_| RulesError::OutOfRange {
        field: field.to_owned(),
        value: value.to_string(),
    })
}

/// What went wrong reading a rules table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RulesError {
    /// The file could not be read.
    Io {
        /// The path that was tried.
        path: String,
        /// The operating system's message.
        message: String,
    },
    /// The text is not canonical `gp.v1.RulesTable` JSON, or a decoded table
    /// will not render back to it. Carries the codec's own JSON Pointer, so a
    /// diagnostic can point at the byte that caused it.
    Json(pharmakos_proto::json::Error),
    /// A block the sim reads is absent. Proto3 cannot tell that from a block of
    /// zeroes, so the sim refuses rather than guesses.
    MissingBlock(&'static str),
    /// A field this build reads nothing from is set: a value that would move
    /// the rules hash and change nothing (decisions-log item 299 (5)).
    Unread {
        /// The block that sets it.
        block: &'static str,
        /// The field.
        field: &'static str,
    },
    /// A value is out of the range the sim's own type for it allows.
    OutOfRange {
        /// The field's path in the message.
        field: String,
        /// What the table said.
        value: String,
    },
    /// The power phase refuses the table ([`PowerRules::read`]): a `kW` row
    /// is missing or out of range, or the rows would let a seat's supply or
    /// draw leave a signed 32-bit `kW`.
    Power(PowerRulesError),
    /// The longest row a playbook within the size budget can write -- a
    /// `set_mandate` row that switches, edits settings at the cap and adds a
    /// Build target per size unit -- would take longer than the sim's `i32`
    /// of milliseconds, which its compile refuses
    /// ([`crate::interpreter::InterfaceTimes::longest_row_ms`]).
    RowPastTheSim {
        /// `interface_times.switch_mandate_ms`.
        switch_ms: i32,
        /// `interface_times.edit_settings_max_ms`.
        edit_max_ms: i32,
        /// `interface_times.build_target_ms`.
        build_target_ms: i32,
        /// `verifier.size_budget_units`.
        budget: u32,
    },
    /// A gun's eye, or a Stake's, stands at or below the lowest wall the game
    /// builds, so the seat's own parapet would blind it (M7's `sense0`;
    /// `sensing.md`, section 2).
    GunBelowWall {
        /// The gun's row: `structures.sentry`.
        gun: &'static str,
        /// Its `eye_height_voxels`.
        eye: i16,
        /// `materials.wall_min_height_voxels`.
        wall: u32,
    },
}

impl fmt::Display for RulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RulesError::Io { path, message } => write!(f, "reading {path}: {message}"),
            RulesError::Json(error) => write!(f, "{RULES_MESSAGE}: {error}"),
            RulesError::MissingBlock(name) => write!(
                f,
                "the `{name}` block is missing; the sim reads it and will not \
                 substitute zeroes for it"
            ),
            RulesError::Unread { block, field } => write!(
                f,
                "`{block}` sets `{field}`, which this build reads nothing from; \
                 leave it unset"
            ),
            RulesError::OutOfRange { field, value } => {
                write!(f, "field `{field}`: `{value}` is out of range")
            }
            RulesError::Power(error) => write!(f, "{error}"),
            RulesError::RowPastTheSim {
                switch_ms,
                edit_max_ms,
                build_target_ms,
                budget,
            } => {
                // In `i128`: a `u32` budget times an `i32` rate, plus two
                // `i32`s, cannot pass it.
                let worst = i128::from(*switch_ms)
                    + i128::from(*edit_max_ms)
                    + i128::from(*build_target_ms) * i128::from(*budget);
                write!(
                    f,
                    "a `set_mandate` row a playbook within the {budget}-unit size budget can \
                     write takes up to {worst} ms (`interface_times.switch_mandate_ms` \
                     {switch_ms}, `interface_times.edit_settings_max_ms` {edit_max_ms} and \
                     {budget} Build targets at `interface_times.build_target_ms` \
                     {build_target_ms}), past {} ms, the most the sim's compile takes",
                    i32::MAX
                )
            }
            RulesError::GunBelowWall { gun, eye, wall } => write!(
                f,
                "`{gun}.eye_height_voxels` is {eye}, at or below \
                 `materials.wall_min_height_voxels` {wall}: a seat's own lowest wall would \
                 blind the gun behind it"
            ),
        }
    }
}

impl std::error::Error for RulesError {}
