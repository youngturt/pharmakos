// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tuning rows the operator scores with, read from the public rules text.
//!
//! Decisions-log item 111, decision C17 (hole H12): no method on the wire
//! carries a cost, a `kW` rating or a yield, so `gamectl` hands the operator
//! factory the same rules text it hands the host (`Setup.rules_json`, the
//! committed `rules/rules.v1.json` every client pins), and the operator reads
//! the rows it needs through [`pharmakos_proto::json`]. It is public data, the
//! same file a v1.1 agent would read, so this is no privileged read of the
//! match.
//!
//! **No tuning value is a constant here** (AGENTS.md section 12): every
//! number below comes from a row, and a row that is missing is an error
//! rather than a default. proto3 JSON reads an absent scalar as zero, so a
//! scalar row whose zero means nothing -- the sphere radius, both costs, the
//! seam's size and the three interface times -- is refused at zero too. The
//! build drone's cost is not: a drone that costs nothing is a rule a table
//! may state. The by-richness rows are refused only when the whole row is
//! absent.
//!
//! `structures.beacon.draw_kw` is **not read**, and no goal charges a placed
//! beacon any draw: since T14b a beacon is net zero on the grid through its own
//! key-core (decisions-log items 90 and 113 (5); `crates/sim/src/power.rs`),
//! which S1's plan, decision 14 (ruled by item 128), made the reading of the
//! register's S1-14 rather than a guess.
//!
//! A fielded unit draws `power.kw_per_unit`, the row the sim's grid
//! (`PowerRules::per_unit`) and the verifier's projection charge every unit
//! at, so the scouts a guard post or a Survey post orders are charged at that
//! row (S3's `opr3`, fix pass 2, item 4). `units.scout.draw_kw` is **not
//! read**: no grid charges a scout at it.

use pharmakos_proto::doctrine::SpireKind;
use pharmakos_proto::gp::v1::rules_table::{
    Commander, Locomotion, StructureKind as StructureRow, Structures, UnitKind as UnitRow, Units,
    Weapon,
};
use pharmakos_proto::gp::v1::{ByRichness, RulesTable};

use crate::situation::{Asset, StructureKind, UnitKind};

/// A rules text the operator cannot score with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RulesError(pub String);

impl std::fmt::Display for RulesError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for RulesError {}

/// Lean, standard, rich: the grade a vent or a seam comes in, as an index
/// into a [`ByRichness`] row.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Richness {
    /// Lean.
    Lean,
    /// Standard.
    Standard,
    /// Rich.
    Rich,
}

impl Richness {
    /// The lower-case name, for the "why" note.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Richness::Lean => "lean",
            Richness::Standard => "standard",
            Richness::Rich => "rich",
        }
    }

    /// The grade a proto name (`gp.v1.ByRichness.Richness`) spells: `"LEAN"`,
    /// `"STANDARD"` or `"RICH"`.
    pub(crate) fn of(name: &str) -> Option<Richness> {
        match name {
            "LEAN" => Some(Richness::Lean),
            "STANDARD" => Some(Richness::Standard),
            "RICH" => Some(Richness::Rich),
            _ => None,
        }
    }

    fn pick(self, row: &ByRichness) -> u32 {
        match self {
            Richness::Lean => row.lean,
            Richness::Standard => row.standard,
            Richness::Rich => row.rich,
        }
    }
}

/// The rows the operator reads, as whole numbers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Tuning {
    /// `beacon.sphere_radius_voxels`.
    pub(crate) sphere_radius_voxels: i64,
    /// Spec section 5's interface rates, `interface_times` ([`Times`]).
    pub(crate) times: Times,
    /// `structures.beacon.cost_dollars`.
    pub(crate) beacon_cost_dollars: i64,
    /// What a tap goal spends, whole $: `structures.generator.cost_dollars`
    /// plus `units.build_drone.cost_dollars` ([`crate::candidates`]). The
    /// beacon may hold a build drone already, which the wire does not say, so
    /// the drone is counted: an upper bound, so a tap the treasury cannot
    /// carry is never composed.
    pub(crate) tap_cost_dollars: i64,
    /// What a Generator goal spends, whole $: the new beacon, its Generator,
    /// and the build drone it fabricates first because the Generator is its
    /// work and it has no drone -- the rules table's price for the route.
    pub(crate) vent_cost_dollars: i64,
    /// `power.generator_output_kw`, by richness.
    generator_output_kw: ByRichness,
    /// `economy.ore_yield_per_voxel_dollars`, by richness.
    ore_yield_per_voxel_dollars: ByRichness,
    /// `economy.seam_voxels`.
    pub(crate) seam_voxels: i64,
    /// What a guard goal spends, whole $: the Defend beacon and the one
    /// picket scout the Defend the Core template fields
    /// (`structures.beacon.cost_dollars` plus `units.scout.cost_dollars`).
    /// The raiders it fields as guards are bought only when a threat is seen
    /// in its sphere, which no Lull can know, so they are not counted.
    pub(crate) guard_cost_dollars: i64,
    /// What a raid goal spends, whole $: the Attack beacon and the raiders
    /// its launch waits for, the Raid template's own `force_size`
    /// ([`crate::easy::RAID_FORCE_SIZE`]; `structures.beacon.cost_dollars`
    /// plus that many `units.raider.cost_dollars`).
    pub(crate) raid_cost_dollars: i64,
    /// `verifier.reach_memory_ms`: how long a sighting stays fresh, the
    /// window a commander target's sighting must fall inside (E0418) and the
    /// one Easy names a beacon target inside (the Ledger warns past it,
    /// `W0720`; M7's `reach1`).
    pub(crate) reach_memory_ms: i64,
    /// What a Survey post spends, whole $: its beacon and the scouts it
    /// fields (`structures.beacon.cost_dollars` plus
    /// [`crate::easy::SURVEY_SCOUT_COUNT`] `units.scout.cost_dollars`).
    pub(crate) survey_cost_dollars: i64,
    /// What a Survey post's scouts draw once fielded, whole kW:
    /// [`crate::easy::SURVEY_SCOUT_COUNT`] times `power.kw_per_unit` (a placed
    /// beacon itself is net zero).
    pub(crate) survey_draw_kw: i64,
    /// What a guard post's one picket scout draws once fielded, whole kW
    /// (`power.kw_per_unit`; the Defend the Core template's
    /// `picket_scouts: 1`, as [`Tuning::guard_cost_dollars`] counts it).
    pub(crate) guard_draw_kw: i64,
    /// `structures.resonance_spire`'s price and draw ([`Tuning::spire`]).
    resonance_spire: SpireRow,
    /// `structures.sensor_spire`'s price and draw ([`Tuning::spire`]).
    sensor_spire: SpireRow,
    /// `structures.sentry.cost_dollars`: what Easy's Sentry takes from the
    /// treasury when its target is paid for ([`crate::sentry`]).
    pub(crate) sentry_cost_dollars: i64,
    /// `structures.sentry.draw_kw`: what it draws once it stands.
    pub(crate) sentry_draw_kw: i64,
    /// `structures.proving_house.cost_dollars`: what a House takes from the
    /// treasury when its target is paid for (M5's `study3`; [`crate::house`]).
    pub(crate) house_cost_dollars: i64,
    /// `structures.proving_house.draw_kw`: what it draws once it stands.
    pub(crate) house_draw_kw: i64,
    /// `commander.interface_range_voxels`: how far from a Stake the
    /// commander may work on it, which bounds what a route passes
    /// ([`crate::tamper`]).
    pub(crate) interface_range_voxels: u16,
    /// `structures.sentry.weapon.range_voxels`: how far its gun reaches,
    /// which bounds what Easy reads of its arc ([`crate::sentry`]).
    pub(crate) sentry_range_voxels: i64,
    /// The travel estimate's own allowance for the wait before a walk starts,
    /// game milliseconds ([`walk_allowance_ms`]): what a composed step's
    /// timeout adds to its priced walk (S3's `opr3`, fix pass 2, item 1).
    pub(crate) walk_allowance_ms: i64,
    /// The least cost of one step on the ground: the lower of
    /// `locomotion.step_cost_cardinal` and `step_cost_diagonal`, each step
    /// moving at most one voxel on each axis. With
    /// [`Tuning::commander_cost_per_second`], the floor under a walk
    /// ([`crate::candidates`]'s `walk_floor_ms`).
    pub(crate) step_cost_min: i64,
    /// `commander.cost_per_second`, the row the sim walks the commander at.
    pub(crate) commander_cost_per_second: i64,
    /// Each armed kind's threat (S2's plan, decision 12): its weapon's damage
    /// per second, in thousandths of a hit point per second, as the sim's own
    /// threat estimate computes it from the same row.
    threats: Threats,
}

/// The threat of every kind the rules table gives a row, in thousandths of a
/// hit point per second; zero for a row with no weapon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Threats {
    build_drone: u64,
    mining_drone: u64,
    repair_drone: u64,
    raider: u64,
    scout: u64,
    generator: u64,
    autocannon: u64,
    mortar: u64,
    survey_post: u64,
    resonance_spire: u64,
    sentry: u64,
    proving_house: u64,
    sensor_spire: u64,
    radio_mast: u64,
}

impl Threats {
    /// Every row's threat.
    ///
    /// # Errors
    ///
    /// [`RulesError`] for an absent row, and for a weapon [`threat_of`]
    /// refuses.
    fn read(units: &Units, structures: &Structures) -> Result<Threats, RulesError> {
        let missing = |row: &str| RulesError(format!("the rules text has no `{row}` row"));
        let unit = |name: &str, row: Option<UnitRow>| {
            let row = row.ok_or_else(|| missing(&format!("units.{name}")))?;
            threat_of(&format!("units.{name}"), row.weapon)
        };
        let structure = |name: &str, row: Option<StructureRow>| {
            let row = row.ok_or_else(|| missing(&format!("structures.{name}")))?;
            threat_of(&format!("structures.{name}"), row.weapon)
        };
        Ok(Threats {
            build_drone: unit("build_drone", units.build_drone)?,
            mining_drone: unit("mining_drone", units.mining_drone)?,
            repair_drone: unit("repair_drone", units.repair_drone)?,
            raider: unit("raider", units.raider)?,
            scout: unit("scout", units.scout)?,
            generator: structure("generator", structures.generator)?,
            autocannon: structure("autocannon", structures.autocannon)?,
            mortar: structure("mortar", structures.mortar)?,
            survey_post: structure("survey_post", structures.survey_post)?,
            resonance_spire: structure("resonance_spire", structures.resonance_spire)?,
            sentry: structure("sentry", structures.sentry)?,
            proving_house: structure("proving_house", structures.proving_house)?,
            sensor_spire: structure("sensor_spire", structures.sensor_spire)?,
            radio_mast: structure("radio_mast", structures.radio_mast)?,
        })
    }
}

/// One row's weapon as a threat: `damage * 1 000 000 / cooldown_ms`, rounded
/// down, the sim's own formula; zero for a row with no weapon.
///
/// # Errors
///
/// [`RulesError`] for a weapon whose cooldown is not positive, which fires no
/// shot at any rate a threat can be.
fn threat_of(row: &str, weapon: Option<Weapon>) -> Result<u64, RulesError> {
    let Some(weapon) = weapon else {
        return Ok(0);
    };
    let cooldown = u64::try_from(weapon.cooldown_ms)
        .ok()
        .filter(|cooldown| *cooldown > 0)
        .ok_or_else(|| RulesError(format!("`{row}`'s weapon has no positive cooldown")))?;
    u64::from(weapon.damage_hp)
        .checked_mul(1_000_000)
        .and_then(|scaled| scaled.checked_div(cooldown))
        .ok_or_else(|| RulesError(format!("`{row}`'s weapon's threat does not fit")))
}

/// The two rows a raid reads: its price, the Attack beacon and
/// [`crate::easy::RAID_FORCE_SIZE`] raiders, and `verifier.reach_memory_ms`,
/// refused at zero or below, where it means nothing.
///
/// # Errors
///
/// [`RulesError`] for a missing row, a window that is not positive, or a
/// price that does not fit.
fn attack_rows(
    table: &RulesTable,
    raider: Option<UnitRow>,
    beacon_cost_dollars: u32,
) -> Result<(i64, i64), RulesError> {
    let missing = |row: &str| RulesError(format!("the rules text has no `{row}` row"));
    let raider = raider.ok_or_else(|| missing("units.raider"))?;
    let reach_memory_ms = i64::from(
        table
            .verifier
            .as_ref()
            .ok_or_else(|| missing("verifier"))?
            .reach_memory_ms,
    );
    if reach_memory_ms <= 0 {
        return Err(RulesError(String::from(
            "the rules text's `verifier.reach_memory_ms` row is not positive",
        )));
    }
    let raid_cost_dollars = i64::from(raider.cost_dollars)
        .checked_mul(i64::from(crate::easy::RAID_FORCE_SIZE))
        .and_then(|raiders| raiders.checked_add(i64::from(beacon_cost_dollars)))
        .ok_or_else(|| RulesError(String::from("a raid's price does not fit a whole $ figure")))?;
    Ok((raid_cost_dollars, reach_memory_ms))
}

/// The four route prices, a tap's, a Generator's, a guard post's and a Survey
/// post's (its beacon and [`crate::easy::SURVEY_SCOUT_COUNT`] scouts), summed
/// once: rows are `u32`, so the sums fit an `i64`, and a sum that did not would
/// be a table refused rather than a price saturated.
///
/// # Errors
///
/// [`RulesError`] for a price that does not fit.
fn route_prices(
    generator: u32,
    build_drone: u32,
    beacon: u32,
    scout: u32,
) -> Result<(i64, i64, i64, i64), RulesError> {
    let too_dear = || {
        RulesError(String::from(
            "a route's price does not fit a whole $ figure",
        ))
    };
    let tap = i64::from(generator)
        .checked_add(i64::from(build_drone))
        .ok_or_else(too_dear)?;
    let vent = tap.checked_add(i64::from(beacon)).ok_or_else(too_dear)?;
    let guard = i64::from(beacon)
        .checked_add(i64::from(scout))
        .ok_or_else(too_dear)?;
    let survey = i64::from(scout)
        .checked_mul(i64::from(crate::easy::SURVEY_SCOUT_COUNT))
        .and_then(|scouts| scouts.checked_add(i64::from(beacon)))
        .ok_or_else(too_dear)?;
    Ok((tap, vent, guard, survey))
}

/// What a Survey post's [`crate::easy::SURVEY_SCOUT_COUNT`] scouts draw,
/// whole kW, at `power.kw_per_unit` each.
///
/// # Errors
///
/// [`RulesError`] for a draw that does not fit.
fn survey_draw(kw_per_unit: u32) -> Result<i64, RulesError> {
    i64::from(kw_per_unit)
        .checked_mul(i64::from(crate::easy::SURVEY_SCOUT_COUNT))
        .ok_or_else(|| RulesError(String::from("a Survey post's draw does not fit")))
}

/// Spec section 5's interface rates, read out of `interface_times` once:
/// what [`crate::price`] prices every composed step with. A rate whose zero
/// means a row costs nothing at all -- the handshake, a settings edit's base
/// and cap, a priority row, a Build target, a queued structure, an installed
/// rote, the deploy --
/// is refused at zero or below; the per-field step, the switch and the
/// recycle are refused below zero only, as the verifier's rate card reads
/// them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Times {
    /// `visit_handshake_ms`.
    pub(crate) visit_handshake: i64,
    /// `set_priority_ms`.
    pub(crate) set_priority: i64,
    /// `edit_settings_base_ms`.
    pub(crate) edit_settings_base: i64,
    /// `edit_settings_per_field_ms`.
    pub(crate) edit_settings_per_field: i64,
    /// `edit_settings_max_ms`.
    pub(crate) edit_settings_max: i64,
    /// `build_target_ms`.
    pub(crate) build_target: i64,
    /// `queue_structure_ms`.
    pub(crate) queue_structure: i64,
    /// `install_rote_ms` (S4's slice 1).
    pub(crate) install_rote: i64,
    /// `recycle_structure_ms` (decisions-log item 249).
    pub(crate) recycle_structure: i64,
    /// `press_vouch_ms` (S4's slice 2).
    pub(crate) press_vouch: i64,
    /// `set_kin_tag_ms` (M5's `study1k`).
    pub(crate) set_kin_tag: i64,
    /// `set_say_ms` (M8's `voice2a`).
    pub(crate) set_say: i64,
    /// `tamper.strip_machine_ms` (M6's `tamp0`).
    pub(crate) strip_machine: i64,
    /// The longest of `tamper.strip_core_ms`'s three (M6's `tamp0`).
    pub(crate) strip_stake: i64,
    /// `switch_mandate_ms`.
    pub(crate) switch_mandate: i64,
    /// `recycle_ms`.
    pub(crate) recycle: i64,
    /// `place_beacon_deploy_ms`.
    pub(crate) place_beacon_deploy: i64,
}

impl Times {
    /// # Errors
    ///
    /// [`RulesError`] for a rate refused as the type's docs say.
    fn read(
        times: &pharmakos_proto::gp::v1::rules_table::InterfaceTimes,
        tamper: Option<&pharmakos_proto::gp::v1::rules_table::Tamper>,
    ) -> Result<Times, RulesError> {
        let missing = |row: &str| RulesError(format!("the rules text has no `{row}` row"));
        let tamper = tamper.ok_or_else(|| missing("tamper"))?;
        let core = tamper
            .strip_core_ms
            .as_ref()
            .ok_or_else(|| missing("tamper.strip_core_ms"))?;
        let strip = |row: &str, value: u32| {
            if value > 0 {
                Ok(i64::from(value))
            } else {
                Err(missing(row))
            }
        };
        let rate = |name: &str, value: i32, positive: bool| {
            let value = i64::from(value);
            if value > 0 || (!positive && value == 0) {
                Ok(value)
            } else {
                Err(RulesError(format!(
                    "the rules text has no `interface_times.{name}` row"
                )))
            }
        };
        Ok(Times {
            visit_handshake: rate("visit_handshake_ms", times.visit_handshake_ms, true)?,
            set_priority: rate("set_priority_ms", times.set_priority_ms, true)?,
            edit_settings_base: rate("edit_settings_base_ms", times.edit_settings_base_ms, true)?,
            edit_settings_per_field: rate(
                "edit_settings_per_field_ms",
                times.edit_settings_per_field_ms,
                false,
            )?,
            edit_settings_max: rate("edit_settings_max_ms", times.edit_settings_max_ms, true)?,
            build_target: rate("build_target_ms", times.build_target_ms, true)?,
            queue_structure: rate("queue_structure_ms", times.queue_structure_ms, true)?,
            install_rote: rate("install_rote_ms", times.install_rote_ms, true)?,
            // Easy writes no such row, and the sim loads a zero one.
            recycle_structure: rate("recycle_structure_ms", times.recycle_structure_ms, false)?,
            press_vouch: rate("press_vouch_ms", times.press_vouch_ms, true)?,
            // Easy writes no such row, and the sim loads a zero one.
            set_kin_tag: rate("set_kin_tag_ms", times.set_kin_tag_ms, false)?,
            set_say: rate("set_say_ms", times.set_say_ms, false)?,
            // Easy writes no such row either; the sim refuses a zero one.
            strip_machine: strip("tamper.strip_machine_ms", tamper.strip_machine_ms)?,
            strip_stake: strip(
                "tamper.strip_core_ms",
                core.unkeyed.max(core.vouched).max(core.commissioned),
            )?,
            switch_mandate: rate("switch_mandate_ms", times.switch_mandate_ms, false)?,
            recycle: rate("recycle_ms", times.recycle_ms, false)?,
            place_beacon_deploy: rate(
                "place_beacon_deploy_ms",
                times.place_beacon_deploy_ms,
                true,
            )?,
        })
    }
}

/// The most rows any world's router holds: the sim's `ids::ROOM_LIMIT`, which
/// a world's unit ceiling never passes (`pathing::estimate::ROOM_ROWS`, the
/// bound the estimate uses for a caller that holds a rules table and no world).
/// The operator depends on `pharmakos-proto` alone, so it restates the figure;
/// `crates/gamectl/tests/ladder.rs` holds it to the sim's.
const ROUTER_ROWS_MAX: i64 = 4_095;

/// Game milliseconds a sim tick lasts: the sim's `math::quantity::MS_PER_TICK`
/// (its 20 Hz fixed tick), restated as [`ROUTER_ROWS_MAX`] is and held to the
/// sim's by the same test.
const MS_PER_TICK: i64 = 50;

/// The travel estimate's own allowance for the wait before a walk starts, game
/// milliseconds: what the estimate promises to count from (it is never
/// optimistic **from the tick that serves the route**, the owner's reading of
/// item 57, approved 2026-11-21) leaves out the first ask's wait in the repath
/// queue, and that wait is bounded by the queue's own rule: one tick of
/// rounding plus every row the router can hold served `repath_cap_per_tick` a
/// tick, `(rows - 1) / cap + 1` ticks (`pathing::estimate::link_ticks`, the
/// allowance the estimate itself adds per extra route), at [`ROUTER_ROWS_MAX`]
/// rows, the bound every world keeps. A derived bound, not a rules row and not
/// a guess: no step of Easy's times out on the wait the estimate leaves out.
///
/// # Errors
///
/// [`RulesError`] for a repath cap that is not positive (the sim refuses one).
fn walk_allowance_ms(repath_cap_per_tick: u32) -> Result<i64, RulesError> {
    let cap = i64::from(repath_cap_per_tick);
    if cap <= 0 {
        return Err(RulesError(String::from(
            "the rules text has no `locomotion.repath_cap_per_tick` row",
        )));
    }
    ROUTER_ROWS_MAX
        .checked_sub(1)
        .and_then(|rows| rows.checked_div(cap))
        .and_then(|ticks| ticks.checked_add(1))
        .and_then(|ticks| ticks.checked_mul(MS_PER_TICK))
        .ok_or_else(|| RulesError(String::from("the walk's allowance does not fit")))
}

/// What queueing a Spire costs, from its kind's row, which may state either
/// as zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SpireRow {
    /// Whole $ taken from the treasury when the row commits.
    pub(crate) cost_dollars: i64,
    /// Whole kW drawn once it stands.
    pub(crate) draw_kw: i64,
}

impl SpireRow {
    /// # Errors
    ///
    /// [`RulesError`] for a table without the row of `kind`.
    fn read(kind: SpireKind, structures: &Structures) -> Result<SpireRow, RulesError> {
        let row = match kind {
            SpireKind::Resonance => structures.resonance_spire,
            SpireKind::Sensor => structures.sensor_spire,
        }
        .ok_or_else(|| {
            RulesError(format!(
                "the rules text has no `structures.{}` row",
                kind.blueprint()
            ))
        })?;
        Ok(SpireRow {
            cost_dollars: i64::from(row.cost_dollars),
            draw_kw: i64::from(row.draw_kw),
        })
    }
}

/// How near its target a commander works, in voxels: zero means the row is
/// missing, and one past a `u16` is no reach on any map.
fn reach(commander: &Commander) -> Result<u16, RulesError> {
    let voxels = u16::try_from(commander.interface_range_voxels).map_err(|error| {
        RulesError(format!(
            "`commander.interface_range_voxels` is past a u16: {error}"
        ))
    })?;
    if voxels == 0 {
        return Err(RulesError(String::from(
            "the rules text has no `commander.interface_range_voxels` row",
        )));
    }
    Ok(voxels)
}

/// Zero (or, for a time, below it) where zero means nothing is a missing row.
fn refuse_zeros(rows: &[(&str, i64)]) -> Result<(), RulesError> {
    match rows.iter().find(|(_, value)| *value <= 0) {
        Some((row, _)) => Err(RulesError(format!("the rules text has no `{row}` row"))),
        None => Ok(()),
    }
}

impl Tuning {
    /// The least time a commander takes to walk `voxels` along one axis, game
    /// milliseconds: every step at the cheapest cost. A floor, never an
    /// estimate; `None` for a figure that does not fit.
    pub(crate) fn least_walk_ms(&self, voxels: i64) -> Option<i64> {
        voxels
            .checked_mul(self.step_cost_min)?
            .checked_mul(1_000)?
            .checked_div(self.commander_cost_per_second)
    }

    /// Read the rows from the rules text.
    ///
    /// # Errors
    ///
    /// [`RulesError`] when the text is not a `gp.v1.RulesTable` or a row the
    /// operator scores with is absent, or is zero where zero means "missing"
    /// (the rows the module docs name).
    pub(crate) fn read(rules_json: &str) -> Result<Tuning, RulesError> {
        let table: RulesTable = pharmakos_proto::json::decode(rules_json)
            .map_err(|error| RulesError(format!("the rules text does not read: {error}")))?;
        let missing = |row: &str| RulesError(format!("the rules text has no `{row}` row"));
        let beacon = table.beacon.ok_or_else(|| missing("beacon"))?;
        let structures = table.structures.ok_or_else(|| missing("structures"))?;
        let beacon_row = structures
            .beacon
            .ok_or_else(|| missing("structures.beacon"))?;
        let generator_row = structures
            .generator
            .ok_or_else(|| missing("structures.generator"))?;
        let power = table.power.ok_or_else(|| missing("power"))?;
        let economy = table.economy.ok_or_else(|| missing("economy"))?;
        let times = table
            .interface_times
            .ok_or_else(|| missing("interface_times"))?;
        let units = table.units.ok_or_else(|| missing("units"))?;
        let locomotion = table.locomotion.ok_or_else(|| missing("locomotion"))?;
        let commander = table.commander.ok_or_else(|| missing("commander"))?;
        let (step_cost_min, commander_cost_per_second) = walking(&locomotion, &commander)?;
        let interface_range_voxels = reach(&commander)?;
        let threats = Threats::read(&units, &structures)?;
        let build_drone = units
            .build_drone
            .ok_or_else(|| missing("units.build_drone"))?;
        let scout = units.scout.ok_or_else(|| missing("units.scout"))?;
        let sentry_row = structures
            .sentry
            .ok_or_else(|| missing("structures.sentry"))?;
        let sentry_range = sentry_row
            .weapon
            .ok_or_else(|| missing("structures.sentry.weapon"))?
            .range_voxels;
        let house_row = structures
            .proving_house
            .ok_or_else(|| missing("structures.proving_house"))?;
        let rates = Times::read(&times, table.tamper.as_ref())?;
        refuse_zeros(&[
            (
                "beacon.sphere_radius_voxels",
                i64::from(beacon.sphere_radius_voxels),
            ),
            (
                "structures.beacon.cost_dollars",
                i64::from(beacon_row.cost_dollars),
            ),
            (
                "structures.generator.cost_dollars",
                i64::from(generator_row.cost_dollars),
            ),
            ("economy.seam_voxels", i64::from(economy.seam_voxels)),
            (
                "structures.sentry.weapon.range_voxels",
                i64::from(sentry_range),
            ),
        ])?;
        let (tap_cost_dollars, vent_cost_dollars, guard_cost_dollars, survey_cost_dollars) =
            route_prices(
                generator_row.cost_dollars,
                build_drone.cost_dollars,
                beacon_row.cost_dollars,
                scout.cost_dollars,
            )?;
        let (raid_cost_dollars, reach_memory_ms) =
            attack_rows(&table, units.raider, beacon_row.cost_dollars)?;
        Ok(Tuning {
            tap_cost_dollars,
            raid_cost_dollars,
            reach_memory_ms,
            vent_cost_dollars,
            guard_cost_dollars,
            survey_cost_dollars,
            survey_draw_kw: survey_draw(power.kw_per_unit)?,
            guard_draw_kw: i64::from(power.kw_per_unit),
            sphere_radius_voxels: i64::from(beacon.sphere_radius_voxels),
            beacon_cost_dollars: i64::from(beacon_row.cost_dollars),
            generator_output_kw: power
                .generator_output_kw
                .ok_or_else(|| missing("power.generator_output_kw"))?,
            ore_yield_per_voxel_dollars: economy
                .ore_yield_per_voxel_dollars
                .ok_or_else(|| missing("economy.ore_yield_per_voxel_dollars"))?,
            seam_voxels: i64::from(economy.seam_voxels),
            resonance_spire: SpireRow::read(SpireKind::Resonance, &structures)?,
            sensor_spire: SpireRow::read(SpireKind::Sensor, &structures)?,
            sentry_cost_dollars: i64::from(sentry_row.cost_dollars),
            sentry_draw_kw: i64::from(sentry_row.draw_kw),
            sentry_range_voxels: i64::from(sentry_range),
            house_cost_dollars: i64::from(house_row.cost_dollars),
            house_draw_kw: i64::from(house_row.draw_kw),
            interface_range_voxels,
            walk_allowance_ms: walk_allowance_ms(locomotion.repath_cap_per_tick)?,
            step_cost_min,
            commander_cost_per_second,
            times: rates,
            threats,
        })
    }

    /// What queueing a Spire of `kind` costs, from that kind's own row.
    pub(crate) const fn spire(&self, kind: SpireKind) -> SpireRow {
        match kind {
            SpireKind::Resonance => self.resonance_spire,
            SpireKind::Sensor => self.sensor_spire,
        }
    }

    /// An asset's threat (S2's plan, decision 12), in thousandths of a hit
    /// point per second: its kind's weapon from its row, and zero for a kind
    /// with no weapon. A commander carries none (spec section 4), and a wall
    /// and a cable are ground, not guns. A beacon is read as unarmed: the core's gun is
    /// the one a beacon carries, and whether another seat's beacon is its core
    /// is on no wire (`gateway.proto`'s `BeaconSummary.core`), so the model is
    /// blind to an enemy core's gun, which stands inside that seat's own
    /// sphere.
    pub(crate) const fn threat(&self, asset: Asset) -> u64 {
        let t = &self.threats;
        match asset {
            Asset::Unit(UnitKind::Commander)
            | Asset::Structure(StructureKind::Wall | StructureKind::Cable)
            | Asset::Beacon => 0,
            Asset::Unit(UnitKind::BuildDrone) => t.build_drone,
            Asset::Unit(UnitKind::MiningDrone) => t.mining_drone,
            Asset::Unit(UnitKind::RepairDrone) => t.repair_drone,
            Asset::Unit(UnitKind::Raider) => t.raider,
            Asset::Unit(UnitKind::Scout) => t.scout,
            Asset::Structure(StructureKind::Generator) => t.generator,
            Asset::Structure(StructureKind::Autocannon) => t.autocannon,
            Asset::Structure(StructureKind::Mortar) => t.mortar,
            Asset::Structure(StructureKind::SurveyPost) => t.survey_post,
            Asset::Structure(StructureKind::ResonanceSpire) => t.resonance_spire,
            // A Sentry's gun, as the rules table gives it: it fires on what
            // moves in its arc, which a threat sum does not model and need
            // not until Easy plans around arcs.
            Asset::Structure(StructureKind::Sentry) => t.sentry,
            Asset::Structure(StructureKind::ProvingHouse) => t.proving_house,
            Asset::Structure(StructureKind::SensorSpire) => t.sensor_spire,
            Asset::Structure(StructureKind::RadioMast) => t.radio_mast,
        }
    }

    /// `power.generator_output_kw` for one grade.
    pub(crate) fn generator_kw(&self, richness: Richness) -> i64 {
        i64::from(richness.pick(&self.generator_output_kw))
    }

    /// `economy.ore_yield_per_voxel_dollars` for one grade.
    pub(crate) fn ore_yield(&self, richness: Richness) -> i64 {
        i64::from(richness.pick(&self.ore_yield_per_voxel_dollars))
    }
}

/// The least step cost and the commander's walking speed, the walk floor's
/// two rows ([`Tuning::step_cost_min`]).
///
/// # Errors
///
/// [`RulesError`] naming the row, when a step cost or the speed is zero:
/// each step cost is checked by its own row before the least is taken, so a
/// zero diagonal is named as the diagonal (fix pass 4, item 5).
fn walking(locomotion: &Locomotion, commander: &Commander) -> Result<(i64, i64), RulesError> {
    let cost_per_second = i64::from(commander.cost_per_second);
    for (row, value) in [
        (
            "locomotion.step_cost_cardinal",
            i64::from(locomotion.step_cost_cardinal),
        ),
        (
            "locomotion.step_cost_diagonal",
            i64::from(locomotion.step_cost_diagonal),
        ),
        ("commander.cost_per_second", cost_per_second),
    ] {
        if value <= 0 {
            return Err(RulesError(format!("the rules text has no `{row}` row")));
        }
    }
    let least = locomotion
        .step_cost_cardinal
        .min(locomotion.step_cost_diagonal);
    Ok((i64::from(least), cost_per_second))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn committed() -> String {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules/rules.v1.json");
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn the_committed_rules_read() {
        assert!(Tuning::read(&committed()).is_ok());
    }

    /// Each Spire's price and draw come from its own row and move with it
    /// alone, and a table without either row is refused by that row's name.
    #[test]
    fn each_spire_is_priced_from_its_own_row() {
        let mut table: RulesTable = pharmakos_proto::json::decode(&committed()).unwrap();
        let set = |table: &mut RulesTable, resonance: Option<u32>, sensor: Option<u32>| {
            let structures = table.structures.as_mut().unwrap();
            for (row, figure) in [
                (&mut structures.resonance_spire, resonance),
                (&mut structures.sensor_spire, sensor),
            ] {
                *row = row.take().zip(figure).map(|(mut row, figure)| {
                    row.cost_dollars = figure;
                    row.draw_kw = figure + 1;
                    row
                });
            }
        };
        let read =
            |table: &RulesTable| Tuning::read(&pharmakos_proto::json::encode(table).unwrap());
        let full = table.clone();
        set(&mut table, Some(70), Some(90));
        let tuning = read(&table).unwrap();
        let row = |cost_dollars, draw_kw| SpireRow {
            cost_dollars,
            draw_kw,
        };
        assert_eq!(tuning.spire(SpireKind::Resonance), row(70, 71));
        assert_eq!(tuning.spire(SpireKind::Sensor), row(90, 91));
        for (resonance, sensor, named) in [
            (None, Some(90), "structures.resonance_spire"),
            (Some(70), None, "structures.sensor_spire"),
        ] {
            let mut table = full.clone();
            set(&mut table, resonance, sensor);
            let refused = read(&table).unwrap_err();
            assert!(refused.to_string().contains(named), "{refused}");
        }
    }

    /// A Proving House (M5), a Sensor Spire (M7) and a Radio Mast (M8) carry no
    /// gun in the committed rows, so they add no threat, each read from its own row as
    /// every structure's is.
    #[test]
    fn the_unarmed_later_structures_are_no_threat() {
        let tuning = Tuning::read(&committed()).unwrap();
        for kind in [
            crate::situation::StructureKind::ProvingHouse,
            crate::situation::StructureKind::SensorSpire,
            crate::situation::StructureKind::RadioMast,
        ] {
            assert_eq!(
                tuning.threat(crate::situation::Asset::Structure(kind)),
                0,
                "{kind:?}"
            );
        }
        assert!(
            tuning.threat(crate::situation::Asset::Structure(
                crate::situation::StructureKind::Sentry
            )) > 0
        );
    }

    #[test]
    fn a_row_whose_zero_means_nothing_is_refused_at_zero() {
        for (row, from, to) in [
            (
                "economy.seam_voxels",
                "\"seam_voxels\": 150",
                "\"seam_voxels\": 0",
            ),
            (
                "interface_times.edit_settings_base",
                "\"edit_settings_base_ms\": 2000",
                "\"edit_settings_base_ms\": 0",
            ),
            (
                "verifier.reach_memory_ms",
                "\"reach_memory_ms\": 180000",
                "\"reach_memory_ms\": 0",
            ),
            // Fix pass 4, item 5: each step cost by its own row.
            (
                "locomotion.step_cost_cardinal",
                "\"step_cost_cardinal\": 10",
                "\"step_cost_cardinal\": 0",
            ),
            (
                "locomotion.step_cost_diagonal",
                "\"step_cost_diagonal\": 14",
                "\"step_cost_diagonal\": 0",
            ),
        ] {
            let text = committed();
            let zeroed = text.replacen(from, to, 1);
            assert_ne!(zeroed, text, "the rules text still carries `{from}`");
            let error = Tuning::read(&zeroed).unwrap_err();
            assert!(error.0.contains(row), "{error}");
        }
    }
}
