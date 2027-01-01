// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Attack mandate: raiders gathered, launched, hunting, breaching and
//! coming home (spec section 6's Attack row, section 4's hunting and section
//! 9's breach; S2's plan, task `atk`, decisions 9, 10, 12, 14, 40 and 41,
//! decisions-log items 13, 104, 148 and the owner's answer of 2026-10-26).
//!
//! # One beacon, one force, one row
//!
//! An Attack beacon's fabricator fields **raiders on the work in hand**: while
//! the force gathers, as many as its launch's `force_size`, or one when only
//! the segment time is written, and none while the beacon has no target
//! (decision 13's reading, applied to Attack as `dfnd` applied it to Defend).
//! Every tick, before the programs run, each Attack beacon's row is brought up
//! to date ([`update`]), and its raiders read that one answer:
//!
//! * **Gathering.** The raiders walk to the staging point (the beacon itself
//!   when none is written) and stand there. Where the beacon wants a charge
//!   (below), the force waits for it. Otherwise it **launches** as soon as
//!   any condition its `launch` writes holds: `force_size` raiders standing at
//!   the staging point, or `segment_ms` of the segment gone with at least one
//!   raider fielded; at most `waves` launches a segment (the first cut of
//!   section 4.5 was not taken, so `waves` is read). The broadcast go-code is
//!   S4's and is reserved in the schema.
//! * **The target is pinned at the seal** (item 13): an enemy beacon named by
//!   its `e_NN` handle is pinned to the beacon the handle named when the
//!   playbook was sealed ([`crate::interpreter::Plan::pin_foreign`]) and
//!   launch never re-tests it; a voxel is a voxel. **The enemy commander**,
//!   unset, is the nearest enemy commander the seat has a sighting of inside
//!   `verifier.reach_memory_ms` at launch -- the one a raider walks to soonest
//!   from the staging point over the ground its Stake knows, ties to the lowest
//!   seat -- or, with `seat` set, that seat's commander only (the
//!   owner's answer of 2026-10-26). It is read from the picture of the Stake's
//!   group (M7's `sense1b`; `docs/design/sensing.md`, section 4), never from
//!   ground truth. With no such sighting the force does not
//!   launch. **The nearest known enemy beacon** (`nearest` with the filter
//!   `side: ENEMY_KNOWN`, S2's `atk2`, decisions-log item 150 (2)) is chosen
//!   the same way: at launch, the nearest enemy beacon that group holds a
//!   sighting of, of any age (M7's `reach1`, decisions-log item 355 (1): a
//!   Stake stands still, so a raid goes on an old look and decides on
//!   arrival), and does not see gone, by the same walk, ties to the lowest
//!   id. With none the force does not launch either, and each such
//!   decision is counted (`launch_without_known_beacon`), never sent to a
//!   default.
//! * **Launched.** The raiders walk to the target and fight it. A beacon
//!   target is attacked at its **weak point** (decision 14): the target
//!   beacon's lowest-HP finished structure inside its sphere that the force
//!   sees, ties nearest the beacon then lowest id, else the beacon. A hunted
//!   commander is **followed live** while the force's own eyes see it (M7's
//!   `sense1a`), and otherwise sought at the freshest look the force goes by;
//!   it is lost once the force sees that place and it is not there, or once
//!   that look is older than the reach window. A target that moved or died is
//!   decided **on arrival** (item 13): `NEAREST_KNOWN` retargets the nearest
//!   enemy beacon the force holds a sighting of, of any age, by the walk from
//!   where the force stands over the ground it knows, ties to the lowest id;
//!   `NONE` ends the attack. Raiding a voxel, a raider stops to fire at any
//!   enemy the force sees in its reach, and the attack ends once the force
//!   stands at the voxel with none left. Where the force walks, whom it
//!   retargets and when it ends are decided by what its raiders know, and by
//!   the orders it left with: a beacon told something else while the force is
//!   in the field keeps those ([`AttackRow::orders`]) until none of the force is
//!   out of touch, its walk home and the way to its staging point included
//!   (`docs/design/sensing.md`, section 4.1). Its raiders' `roe`,
//!   the hit points they retreat at and the areas they route round
//!   ([`AttackTable::kept`]) are among them (M8's `orders1`). A gathering
//!   force's staging point is a place its Stake gives it the word at, for a
//!   launch and for new orders alike, wherever that point is.
//! * **What the Stake believes of its force** ([`AttackRow::believed`], M8's
//!   `orders1`). A Stake hears how its raid went as it hears anything else. It
//!   takes its force for launched from the launch on, until a raider of it is in
//!   touch, it has heard that every one of them fell, or the Push
//!   closes, since a seat knows its own in the Lull (decisions-log item 351
//!   (4)). It counts each raider it has not heard is lost among the ones it has
//!   ([`AttackTable::unheard`]), on a raid or gathering, until news of that fall
//!   reaches its group or the Push closes. The fabricator asks both and not where
//!   the force is, so a Stake fields nobody in place of raiders it has not heard
//!   are lost.
//! * **A raid outlives its Stake and its writ** (M8's `orders2`;
//!   `docs/design/sensing.md`, section 3.4). When an Attack Stake falls or is given
//!   another writ, a new Attack among them, the raiders of it that do not hear go on
//!   as a force with a record of its own ([`force`]). All that is said here of a
//!   launched force holds for it. It launches nothing and is bought no charge, and
//!   its Stake launches nothing under a new Attack while it has it out
//!   ([`AttackRow::waits`]).
//! * **Retreat** (`retreat`): fewer than `force_below_pct` of the launch force
//!   alive, or `after_launch_ms` since the launch, ends the attack, as does a
//!   force wiped out.
//! * **After-action**: `REGROUP_AT_STAGING` gathers again at once;
//!   `RETURN_HOME` walks home first and gathers once every raider is back. A
//!   force **shut in** walks home whichever is set, to say so.
//!
//! # The rules of engagement
//!
//! An unset `roe` on an Attack beacon reads as `FREE_FIRE` (item 148 (2);
//! [`crate::world::Roe::of_setting`]). Under an explicit `RETURN_FIRE` the
//! raiders start no fight: the force gathers and never launches, and answers
//! only an attacker (item 148 (2): "a raider on it never starts a fight or
//! raids"); `HOLD_FIRE` never fires and so never launches either.
//!
//! # Breach (E23, decisions 9, 40 and 41)
//!
//! A way is sealed when the connectivity oracle says its two ends are apart
//! ([`SealedWay`]). With the beacon's `breach_allowed` set, the **breach search**
//! ([`breach_search`], over the same 2.5D graph, in two layers) finds the
//! least-cost way through. Before any wall is crossed its moves are a
//! walker's ([`crate::pathing::surface::Surface::neighbour`]); the **crossing** is one
//! step, by the surface's own step rule, from a column a walker stands on that
//! is no breachable wall onto a column whose top is another seat's or a
//! neutral wall, read at its footing, at [`BREACH_COLUMN_COST`] more; after it
//! the moves go over footings and tops, each breachable column entered
//! costing that much more. The first wall that least-cost way crosses is the
//! breach ([`Breach::wall`]) and the column it is crossed from, a column a
//! walker reaches, the plant point.
//!
//! It is asked of two grounds, and neither answers for the other
//! (`docs/design/sensing.md`, section 4.1). **The beacon** asks by what its
//! group knows, from the staging point, while the force gathers and as it
//! leaves:
//!
//! * it buys a **demolition charge** at
//!   `structures.demolition_charge_cost_dollars` (a Quartermaster request in
//!   the units band) and hands it to one raider of the force, the lowest row
//!   that stands in touch. It buys none for a force in the field, and none with
//!   nobody in touch to take it. A search refused is counted, and asked again
//!   once `sensing.shut_in_wait_ms` is over;
//! * the mortars of the beacon in range of the wall shell its top voxel from the
//!   launch on ([`AttackRow::shelling`], [`breach_aim`];
//!   decision 41: an enemy wall is a target for a breach only), while the group
//!   knows it to stand and has not heard that the raid is over: from a raider in
//!   touch, by news that the last of the force fell, or as the Push closes.
//!
//! **The force** asks by what it knows, from its carrier's column, or its
//! lead's:
//!
//! * the carrier walks to the plant point and plants the charge, which detonates
//!   `combat.charge_fuse_ms` later ([`Charge`]), while the rest of the force
//!   keeps clear of the blast. A carrier killed before it plants drops a charge
//!   that never fires (decision 9);
//! * a breach is **planned again** at once, its carried charge and carrier
//!   kept, when its wall falls while the way is still sealed, or when its
//!   plant stops being a column the carrier reaches (walled in or cratered away);
//! * a carried charge whose breach is let go any other way -- the attack
//!   ending, the way opening, a retarget, a re-plan that finds no breach -- is
//!   lost with it, announced once (`charge_lost`, the event decision 9's
//!   killed carrier announces), and not refunded;
//! * a force that finds its way closed with no charge in hand is **shut in** and
//!   goes home ([`Ended::ShutIn`]), and so is one whose carrier, or every raider
//!   of which, found no way on ([`crate::pathing::ways::Ways`]). One whose way was
//!   closed as it left, with no breach allowed or none found, ends sealed where
//!   it stands ([`Ended::Sealed`]).
//!
//! The charge itself:
//!
//! * the charge **cuts flat**: every voxel inside `combat.charge_radius_voxels`
//!   of the breach column, above the wall's footing, wall or terrain, cracked
//!   or whole, stone included, is removed (decisions 10 and 40;
//!   [`crate::voxels::VoxelStore::cut`]), with the carrier's seat on the edit.
//!   The cut spares bedrock, the core's bore and every footing (item 148 (2));
//!   a wall is filled to the ground, so nothing above the cut is left
//!   unsupported and a breach drops nothing (decision 39).
//! * the blast also **damages**: every unit, structure and beacon within
//!   `combat.charge_radius_voxels` of the breach column loses
//!   `combat.charge_damage_hp`, any seat's (spec section 9's friendly fire),
//!   filed like a shell's splash for the tick's combat phase (decisions-log
//!   item 151 (2) (c) (3); S3's `lic`).
//!
//! The breach is over once the charge has fired, or once the oracle joins the
//! force to its target again, and the force walks on.
//!
//! # State, and its hash
//!
//! The Attack table ([`AttackTable`]) holds a row per Attack beacon, the
//! avoid areas, and the planted charges, hashed as one block after the
//! explored table that **writes nothing while it holds nothing** (S2's plan,
//! E29). What a row's force and its beacon know apart, the shelled wall, the
//! last refused search and the orders left with, is a block of its own
//! ([`AttackTable::MORE_HASH_TAG`]), by the same rule; so are the avoid areas
//! left with ([`AttackTable::KEPT_HASH_TAG`]), what a Stake believes of its
//! force where that is not so ([`AttackTable::BELIEF_HASH_TAG`]) and the raiders
//! it has not heard are lost ([`AttackTable::UNHEARD_HASH_TAG`]). The table is walked in
//! ascending beacon id and the units in ascending row, so every choice is a
//! total order (AGENTS.md section 4.6).

use crate::events::{Emission, EventKind};
use crate::ids::Row;
use crate::knowledge::{AssetId, AssetKind, Position};
use crate::math::fixed::{Fx, Sq};
use crate::math::quantity::{Damage, Hp, Money, Ms};
use crate::pathing::graph::Graph;
use crate::pathing::soonest::take_soonest;
use crate::pathing::surface::{Node, Surface};
use crate::picture::{Holder, Strike};
use crate::reserved::Reserved;
use crate::rules::RulesError;
use crate::seams::MandateKind;
use crate::sight::Target;
use crate::tables::{BeaconId, ColumnBox, SeatId, StructureId, UnitId, UnitKind};
use crate::voxels::{Material, VoxelEdit};
use crate::world::{Roe, World};

pub mod force;
pub use force::{Force, ForceColumns, NO_FORCE, Party};

/// No target: a row whose force has nothing to go after, or a voxel target.
pub const NO_TARGET: u32 = u32::MAX;

/// What the force of Attack beacon `home` is out to find, while it has a
/// target: what a raider leaving its Stake is handed first (M7's `sense1b`;
/// `docs/design/sensing.md`, section 3.2). `None` for no Attack beacon, or
/// one with no target.
#[must_use]
pub fn force_target_asset(world: &World, party: Party) -> Option<u32> {
    world
        .attack()
        .raid_of(party)
        .map(|row| row.target)
        .filter(|target| *target != NO_TARGET)
}

/// Never: a force that has not launched.
pub const NEVER: u32 = u32::MAX;

/// No carrier: a charge nobody carries yet.
pub const NO_CARRIER: u32 = u32::MAX;

/// What one wall column costs the breach search to pass, on top of the step
/// onto it: the demolition cost of E23's second cost mode.
///
/// PLACEHOLDER: the breach search's demolition cost per wall column, ten cardinal steps — owner, at S3's demo (item 152 (1) 2), kept by `tune3` with no balance re-run under item 213's answer 22.
pub const BREACH_COLUMN_COST: i32 = 100;

/// How many states (a column, before a wall is crossed or after) one breach
/// search may close before it gives up, counted under
/// [`AttackCounts::breach_exhausted`]: the bound that keeps a search inside a
/// tick's budget (E5's rule for every bounded queue).
///
/// PLACEHOLDER: the breach search's budget, sixteen clusters' worth of columns — owner, at S3's demo, with `cert3`'s breach-search cost at the gate load.
pub const BREACH_EXPANSIONS: u32 = 16_384;

/// The moves out of one closed state of the breach search, a slot each: a
/// walker's step and a crossing to each of the eight neighbours.
type Moves = [[Option<(u32, i32)>; 2]; 8];

/// The most entries one closed state pushes: every slot of [`Moves`].
const MOVES_PER_STATE: usize = 16;

/// The breach search's heap: [`MOVES_PER_STATE`] pushes a closed state, the
/// most a search of [`BREACH_EXPANSIONS`] states can push (each expansion
/// also pops one), so the heap never grows and its full check never fires.
/// `tests::the_breach_heap_holds_its_worst_case` pins the bound; no search a
/// map poses comes near it (the densest field of enemy stubs measured peaks
/// at under two thousand entries), so it is a proof, not a measured margin.
const BREACH_HEAP: usize = 16_384 * MOVES_PER_STATE;

/// What an Attack beacon attacks, as its row holds it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Aim {
    /// Nothing written: an empty Attack arm, legal at a deploy and a switch
    /// (decisions-log item 146 (3) (j)), which fields nothing and never
    /// launches.
    #[default]
    Unset,
    /// An enemy beacon, pinned at the seal.
    Beacon(BeaconId),
    /// A fixed voxel.
    Voxel([i16; 3]),
    /// The enemy commander: any enemy seat's, or the one seat named.
    Commander(Option<u8>),
    /// The nearest enemy beacon the seat knows of, chosen at launch (S2's
    /// `atk2`).
    NearestKnownBeacon,
}

impl Aim {
    /// The tag the hash and the snapshot write.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Aim::Unset => 0,
            Aim::Beacon(_) => 1,
            Aim::Voxel(_) => 2,
            Aim::Commander(None) => 3,
            Aim::Commander(Some(_)) => 4,
            Aim::NearestKnownBeacon => 5,
        }
    }
}

/// `AttackSettings.Retarget`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Retarget {
    /// Not written, which reads as [`Retarget::None`].
    #[default]
    Unset,
    /// Keep the pinned target: the after-action decides.
    None,
    /// Retarget the nearest enemy beacon the seat knows of.
    NearestKnown,
}

impl Retarget {
    /// The wire value, which is also the hashed byte.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Retarget::Unset => 0,
            Retarget::None => 1,
            Retarget::NearestKnown => 2,
        }
    }

    /// The setting a wire value names, or `None` for one this build does not
    /// name.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Retarget> {
        match id {
            0 => Some(Retarget::Unset),
            1 => Some(Retarget::None),
            2 => Some(Retarget::NearestKnown),
            _ => None,
        }
    }
}

/// `AttackSettings.AfterAction`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AfterAction {
    /// Not written, which reads as [`AfterAction::Regroup`].
    #[default]
    Unset,
    /// The surviving force walks back to the staging point.
    Regroup,
    /// The surviving force walks back to its home beacon.
    ReturnHome,
}

impl AfterAction {
    /// The wire value, which is also the hashed byte.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            AfterAction::Unset => 0,
            AfterAction::Regroup => 1,
            AfterAction::ReturnHome => 2,
        }
    }

    /// The setting a wire value names, or `None` for one this build does not
    /// name.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<AfterAction> {
        match id {
            0 => Some(AfterAction::Unset),
            1 => Some(AfterAction::Regroup),
            2 => Some(AfterAction::ReturnHome),
            _ => None,
        }
    }
}

/// An Attack beacon's settings as the sim holds them (spec section 6's Attack
/// row; S2's plan, decision 14).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AttackSettings {
    /// What to attack.
    pub aim: Aim,
    /// What a lost target does on arrival.
    pub retarget: Retarget,
    /// Where the force gathers, or `None` for the beacon itself.
    pub staging: Option<[i16; 3]>,
    /// Launch once this many raiders stand at the staging point.
    pub force_size: Option<u32>,
    /// Launch once this many game milliseconds of the segment have passed.
    pub launch_ms: Option<i32>,
    /// Break off below this percentage of the launch force, 1 to 100.
    pub retreat_pct: Option<u8>,
    /// Break off this many game milliseconds after the launch.
    pub retreat_ms: Option<i32>,
    /// What the surviving force does when the attack is over.
    pub after: AfterAction,
    /// Whether the force may breach a wall that seals its way.
    pub breach: bool,
    /// Launches a segment, `0` when no row has written it.
    pub waves: u32,
}

impl AttackSettings {
    /// The retarget rule the force reads: the one written, or
    /// [`Retarget::None`] when none is (an empty Attack arm).
    ///
    /// PLACEHOLDER: an empty Attack arm reads its retarget as NONE, its after-action as `REGROUP_AT_STAGING`, its staging as the beacon and its waves as one — owner, at S3's demo (item 152 (1) 2).
    #[must_use]
    pub const fn retarget_reading(self) -> Retarget {
        match self.retarget {
            Retarget::Unset => Retarget::None,
            other => other,
        }
    }

    /// The after-action the force reads: the one written, or
    /// [`AfterAction::Regroup`] (see [`AttackSettings::retarget_reading`]).
    #[must_use]
    pub const fn after_reading(self) -> AfterAction {
        match self.after {
            AfterAction::Unset => AfterAction::Regroup,
            other => other,
        }
    }

    /// The launches a segment the force reads: the number written, or one
    /// (see [`AttackSettings::retarget_reading`]).
    #[must_use]
    pub const fn waves_reading(self) -> u32 {
        if self.waves == 0 { 1 } else { self.waves }
    }

    /// How many raiders the fabricator keeps fielded while the force gathers
    /// (decision 13's work in hand): `force_size`, or one when only the
    /// segment time is written, and none without a target or a launch.
    #[must_use]
    pub fn wanted_force(self) -> u32 {
        if self.aim == Aim::Unset {
            return 0;
        }
        match (self.force_size, self.launch_ms) {
            // A force of none is one: a launch the fabricator never fields
            // for would wait for ever.
            (Some(size), _) => size.max(1),
            (None, Some(_)) => 1,
            (None, None) => 0,
        }
    }
}

/// Where an Attack beacon's force is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    /// At the staging point, waiting for its launch condition.
    #[default]
    Gathering,
    /// On its way to its target, or fighting it.
    Launched,
    /// Walking home after a `RETURN_HOME` after-action.
    Returning,
}

impl Phase {
    /// The hashed byte.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Phase::Gathering => 0,
            Phase::Launched => 1,
            Phase::Returning => 2,
        }
    }

    /// The phase a hashed byte names.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Phase> {
        match id {
            0 => Some(Phase::Gathering),
            1 => Some(Phase::Launched),
            2 => Some(Phase::Returning),
            _ => None,
        }
    }
}

/// Where a breach's demolition charge is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ChargeState {
    /// None is left: the charge has fired.
    #[default]
    None,
    /// The Stake knows the way is closed and asks the Quartermaster for a
    /// charge, while its force gathers.
    Wanted,
    /// Bought and carried by the breach's carrier to the plant point.
    Loaded,
    /// Planted: it is in [`AttackTable::charges`] until it fires.
    Planted,
}

impl ChargeState {
    /// The hashed byte.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            ChargeState::None => 0,
            ChargeState::Wanted => 1,
            ChargeState::Loaded => 2,
            ChargeState::Planted => 3,
        }
    }

    /// The state a hashed byte names.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<ChargeState> {
        match id {
            0 => Some(ChargeState::None),
            1 => Some(ChargeState::Wanted),
            2 => Some(ChargeState::Loaded),
            3 => Some(ChargeState::Planted),
            _ => None,
        }
    }
}

/// A breach in hand: where the wall is, where the charge is planted from, and
/// the charge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Breach {
    /// The breach column's top wall voxel, whole voxels: what the mortars aim
    /// at.
    pub wall: [i32; 3],
    /// The column before it on the breach search's way, as the voxel a unit
    /// stands on there: where the carrier plants.
    pub plant: [i32; 3],
    /// The `z` of the wall's footing: the top voxel under the wall that is no
    /// wall. The charge cuts everything above it.
    pub footing: i32,
    /// The charge.
    pub charge: ChargeState,
    /// The raider carrying it, a [`UnitId`] raw value, or [`NO_CARRIER`].
    pub carrier: u32,
}

/// What a force in the field goes by after its Stake was told something else
/// that has not reached it ([`AttackRow::orders`]). The avoid areas it left with
/// are beside it, in [`AttackTable::kept`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Orders {
    /// The settings it left with.
    pub settings: AttackSettings,
    /// The `roe` it left with, as the beacon's Common settings hold one.
    pub roe: u8,
    /// The `retreat_hp_pct` it left with, held as `roe` is: a raider with a
    /// smaller share of its hit points retreats.
    pub retreat_hp_pct: u8,
    /// What its raiders may say by radio (M8's `voice2a`). The snapshot carries it beside
    /// the rows ([`crate::say::SayColumns`]).
    pub say: crate::say::SayList,
}

/// One Attack beacon's settings and its force's state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttackRow {
    /// The beacon, with its generation.
    pub beacon: BeaconId,
    /// Its settings.
    pub settings: AttackSettings,
    /// Where its force is.
    pub phase: Phase,
    /// What the launched force goes after: an [`AssetId`] raw value (an enemy
    /// beacon or a hunted commander), or [`NO_TARGET`].
    pub target: u32,
    /// The weak point this tick (decision 14): an [`AssetId`] raw value, or
    /// [`NO_TARGET`].
    pub mark: u32,
    /// Where the force is going: its target where the seat last knew it.
    pub aim_at: [Fx; 3],
    /// The tick the force launched on, or [`NEVER`].
    pub launched_at: u32,
    /// How many raiders it launched with.
    pub launch_force: u32,
    /// How many times it has launched this segment.
    pub waves_used: u32,
    /// The tick the segment those launches counted in opened on.
    pub wave_segment: u32,
    /// The breach in hand, if any: where the force's charge goes.
    pub breach: Option<Breach>,
    /// The top voxel of the wall the Stake has its mortars shell, planned by
    /// what its group knows of the ground.
    pub shelling: Option<[i32; 3]>,
    /// The tick the Stake last looked for a wall to breach on a way it knows is
    /// closed and found none, or [`NEVER`].
    pub refused_at: u32,
    /// What the force left with, where its Stake has since been told something
    /// else that has not reached it, whatever the force is doing: a raid that is
    /// over goes by it still on its way home.
    pub orders: Option<Orders>,
    /// Where the Stake takes its force to be, by what it has heard: what its
    /// fabricator fields by. It is [`AttackRow::phase`] but where the force has
    /// changed since and nobody has told the Stake.
    pub believed: Phase,
    /// What the Stake takes its force to go after, by what it has heard: where it sent
    /// it, or where one of it that came into touch said it was going. It is
    /// [`AttackRow::aim_at`] but where the force has turned on something else since and
    /// nobody has told the Stake; and wherever the Stake believes nobody is out.
    pub believed_aim: [Fx; 3],
    /// Whether its Stake sent raiders under an earlier writ that, as far as it has
    /// heard, are out: it launches nothing until it has them back
    /// ([`force::Force`]).
    pub waits: bool,
    /// The force the row is of, by its key, or [`NO_FORCE`] for a Stake's own
    /// ([`force::Force::key`]).
    pub force: u32,
}

impl AttackRow {
    /// A fresh row for `beacon`: no settings, gathering.
    #[must_use]
    pub const fn fresh(beacon: BeaconId) -> AttackRow {
        AttackRow {
            beacon,
            settings: AttackSettings {
                aim: Aim::Unset,
                retarget: Retarget::Unset,
                staging: None,
                force_size: None,
                launch_ms: None,
                retreat_pct: None,
                retreat_ms: None,
                after: AfterAction::Unset,
                breach: false,
                waves: 0,
            },
            phase: Phase::Gathering,
            target: NO_TARGET,
            mark: NO_TARGET,
            aim_at: [Fx::from_raw(0); 3],
            launched_at: NEVER,
            launch_force: 0,
            waves_used: 0,
            wave_segment: 0,
            breach: None,
            shelling: None,
            refused_at: NEVER,
            orders: None,
            believed: Phase::Gathering,
            believed_aim: [Fx::from_raw(0); 3],
            waits: false,
            force: NO_FORCE,
        }
    }

    /// Whose raiders go by it.
    #[must_use]
    pub const fn party(&self) -> Party {
        if self.force == NO_FORCE {
            Party::Stake(self.beacon)
        } else {
            Party::Force(self.force)
        }
    }

    /// The settings the force goes by: its Stake's, or the ones it left with
    /// while it has not heard of a change.
    #[must_use]
    pub fn force_settings(&self) -> AttackSettings {
        self.orders.map_or(self.settings, |orders| orders.settings)
    }

    /// The `roe` the force goes by, as [`AttackRow::force_settings`]: `held` is
    /// the one its Stake holds.
    pub(crate) fn force_roe(&self, held: u8) -> u8 {
        self.orders.map_or(held, |orders| orders.roe)
    }

    /// The `retreat_hp_pct` the force goes by, as [`AttackRow::force_roe`].
    pub(crate) fn force_retreat(&self, held: u8) -> u8 {
        self.orders.map_or(held, |orders| orders.retreat_hp_pct)
    }

    /// The breach's charge, where it holds one in this state.
    fn charge_is(&self, state: ChargeState) -> bool {
        self.breach.is_some_and(|breach| breach.charge == state)
    }

    /// Whether the row holds anything of the block `sense1c-raid` added.
    fn holds_more(&self) -> bool {
        self.shelling.is_some() || self.refused_at != NEVER || self.orders.is_some()
    }

    /// Whether the Stake has yet to hear where its force is.
    fn is_out_of_date(&self) -> bool {
        self.believed != self.phase
    }

    /// Whether the Stake has yet to hear what its force goes after.
    fn aims_apart(&self) -> bool {
        self.believed_aim != self.aim_at
    }

    /// The Stake knows where its force is and what it goes after.
    fn hear(&mut self) {
        self.believed = self.phase;
        self.believed_aim = self.aim_at;
    }

    /// A Stake that believes nobody is out holds no aim of its own for them.
    fn settle_the_aim(&mut self) {
        if self.believed == Phase::Gathering {
            self.believed_aim = self.aim_at;
        }
    }
}

/// A planted demolition charge (decision 9): it fires when its fuse runs out,
/// whatever becomes of its beacon or its carrier, since it is in the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Charge {
    /// The Attack beacon whose breach planted it.
    pub beacon: BeaconId,
    /// The carrier's seat, which the cut carries.
    pub seat: SeatId,
    /// The breach column at the wall's footing: `[x, y, footing]`.
    pub centre: [i32; 3],
    /// The tick it fires on.
    pub fires_at: u32,
}

/// Every Attack beacon's row, every avoid area, and every planted charge
/// (S2's `atk`).
///
/// **Hashed as one block that writes nothing while the table holds nothing**
/// (S2's plan, E29). A row is opened when a beacon takes the Attack writ and
/// closed when it leaves it or dies (the world's `set_beacon_mandate`,
/// `place_beacon` and `end_mandate`), so a row always names a live Attack
/// beacon; a charge outlives both.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct AttackTable {
    rows: Reserved<AttackRow>,
    avoid: Reserved<(BeaconId, ColumnBox)>,
    /// The avoid areas each force with orders of its own left with, ordered as
    /// `avoid` is.
    kept: Reserved<(BeaconId, ColumnBox)>,
    /// The raiders each Stake has not heard are lost, ascending by Stake and then
    /// by raider: its beacon and the raider's [`AssetId`] raw value.
    unheard: Reserved<(BeaconId, u32)>,
    /// The forces that go on after their Stake fell or took another writ, ascending
    /// by key ([`force`]).
    forces: Reserved<Force>,
    /// Who is in one: a raider's raw unit id and its force's key, ascending.
    members: Reserved<(u32, u32)>,
    /// The avoid areas each of them left with, ascending by key.
    left: Reserved<(u32, ColumnBox)>,
    charges: Reserved<Charge>,
    /// How many avoid areas the table may hold in all: the room the world
    /// states ([`AttackTable::reserve`]), a number and never the vector's
    /// capacity. A commit that would pass it is refused
    /// by its seat's share of it (`World::avoid_fits`). Not state: derived from the
    /// world's limits, never hashed or saved.
    avoid_room: usize,
    /// How many planted charges the table may hold at once, stated as
    /// [`AttackTable::avoid_room`] is: a plant past it is refused
    /// ([`PlantRefused::Full`]). Not state.
    charge_room: usize,
    /// How many raiders each seat's Stakes may wait for word of, stated as
    /// [`AttackTable::avoid_room`] is ([`LossRefused::NoRoom`]). Not state.
    loss_room: usize,
}

/// Why a Stake does not wait for word of a raider that fell
/// ([`AttackTable::lose`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LossRefused {
    /// Its seat's Stakes wait for word of as many raiders as their room allows:
    /// the Stake takes this one for lost at once.
    NoRoom,
}

/// Why a charge could not be planted ([`AttackTable::plant`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlantRefused {
    /// The table holds as many planted charges as its stated room: the
    /// carrier keeps the charge in hand and plants it once one fires.
    Full,
}

impl AttackTable {
    /// The table's tag in the state hash (E29), after the explored table's 4.
    pub const HASH_TAG: u8 = 5;
    /// The tag of the block of what the mortars shell, the breaches refused and
    /// the orders a force left with, which hashes nothing while no row holds any.
    pub const MORE_HASH_TAG: u8 = 48;
    /// The tag of the block of the avoid areas forces left with
    /// ([`AttackTable::kept`]), after the pulses' 55
    /// ([`crate::sensor_spire::PulseTable::HASH_TAG`]). It hashes nothing while
    /// none is kept.
    pub const KEPT_HASH_TAG: u8 = 56;
    /// The tag of the block of what Stakes believe of their forces
    /// ([`AttackRow::believed`]), which hashes nothing while each has heard where
    /// its force is.
    pub const BELIEF_HASH_TAG: u8 = 57;
    /// The tag of the block of the raiders Stakes have not heard are lost
    /// ([`AttackTable::unheard`]), which hashes nothing while there are none.
    pub const UNHEARD_HASH_TAG: u8 = 58;
    /// The tag of the block of what Stakes believe their forces go after
    /// ([`AttackRow::believed_aim`]), after
    /// [`crate::ears::EarTables::OWING_HASH_TAG`]. It hashes nothing while each has
    /// heard.
    pub const AIM_HASH_TAG: u8 = 76;

    /// An empty table with room for `beacons` rows and as many charges, so a
    /// row opened or a charge planted inside a tick allocates nothing.
    #[must_use]
    pub fn with_room(beacons: u32) -> AttackTable {
        let room = crate::math::index::row(beacons);
        AttackTable {
            rows: Reserved::with_capacity(room),
            avoid: Vec::new().into(),
            kept: Vec::new().into(),
            unheard: Vec::new().into(),
            forces: Vec::new().into(),
            members: Vec::new().into(),
            left: Vec::new().into(),
            charges: Reserved::with_capacity(room),
            avoid_room: 0,
            charge_room: room,
            loss_room: 0,
        }
    }

    /// The rows, in ascending beacon id.
    #[must_use]
    pub fn rows(&self) -> &[AttackRow] {
        &self.rows
    }

    /// **State the table's rooms**: `beacons` rows, as many planted charges
    /// (one a beacon row: [`AttackTable::plant`] refuses past it), and
    /// `areas` avoid areas in all (every seat's room together: `World::avoid_fits`
    /// refuses a commit past its seat's), with the same room for the areas forces
    /// left with, and for each of `seats` seats `losses` raiders its Stakes have
    /// not heard are lost ([`AttackTable::lose`] refuses past it); and reserve
    /// each, whatever the table holds
    /// now, so opening a row, planting a charge, committing an avoid list or losing
    /// a raider inside a tick allocates nothing (a restored table holds only its own
    /// rows). What the world's one statement of its tables' rooms
    /// (`World::reserve_table_rooms`) calls at construction and at every
    /// restore.
    ///
    /// `units` is the room of the unit table, which bounds the forces out by records
    /// of their own and who is in them.
    pub fn reserve(
        &mut self,
        (beacons, units): (u32, u32),
        areas: u32,
        (seats, losses): (u32, u32),
    ) {
        let room = crate::math::index::row(beacons);
        self.loss_room = crate::math::index::row(losses);
        self.unheard
            .reserve_total(crate::math::index::row(seats.saturating_mul(losses)));
        self.charge_room = room;
        self.avoid_room = crate::math::index::row(areas);
        self.rows.reserve_total(room);
        self.charges.reserve_total(self.charge_room);
        self.avoid.reserve_total(self.avoid_room);
        self.kept.reserve_total(self.avoid_room);
        self.reserve_forces(crate::math::index::row(units), self.avoid_room);
    }

    /// The avoid areas the table may hold in all: its stated room.
    #[must_use]
    pub const fn avoid_room(&self) -> usize {
        self.avoid_room
    }

    /// The avoid areas, `(attack beacon, area)`, grouped by beacon in
    /// ascending id and in list order within a group.
    #[must_use]
    pub fn avoid(&self) -> &[(BeaconId, ColumnBox)] {
        &self.avoid
    }

    /// The avoid areas forces in the field left with, in [`AttackTable::avoid`]'s
    /// order: a copy of the list its Stake held, for each force with orders of its
    /// own ([`AttackRow::orders`]) and no other. One that has such orders and none
    /// here left with no area to avoid.
    #[must_use]
    pub fn kept(&self) -> &[(BeaconId, ColumnBox)] {
        &self.kept
    }

    /// The raiders each Stake has not heard are lost and so counts among the ones
    /// it has, `(attack beacon, raider)`, ascending: each raider as an [`AssetId`]
    /// raw value.
    #[must_use]
    pub fn unheard(&self) -> &[(BeaconId, u32)] {
        &self.unheard
    }

    /// The planted charges, in planting order.
    #[must_use]
    pub fn charges(&self) -> &[Charge] {
        &self.charges
    }

    /// Whether the table holds nothing at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
            && self.avoid.is_empty()
            && self.charges.is_empty()
            && self.unheard.is_empty()
            && self.forces.is_empty()
    }

    fn index_of(&self, beacon: BeaconId) -> Result<usize, usize> {
        self.rows
            .binary_search_by_key(&beacon.raw(), |row| row.beacon.raw())
    }

    /// The row of `beacon`, if it is an Attack beacon.
    #[must_use]
    pub fn row_of(&self, beacon: BeaconId) -> Option<&AttackRow> {
        self.index_of(beacon).ok().and_then(|at| self.rows.get(at))
    }

    /// The row of `beacon`, to write.
    pub fn row_mut(&mut self, beacon: BeaconId) -> Option<&mut AttackRow> {
        let at = self.index_of(beacon).ok()?;
        self.rows.get_mut(at)
    }

    /// The raiders of `party` that go by orders of their own may say `list`. `false`
    /// where they have none.
    pub(crate) fn set_orders_say(&mut self, party: Party, list: crate::say::SayList) -> bool {
        let row = match party {
            Party::Stake(beacon) => self.row_mut(beacon),
            Party::Force(key) => self.force_mut(key).map(|force| &mut force.row),
            Party::Kept(_) => None,
        };
        row.and_then(|row| row.orders.as_mut())
            .map(|orders| orders.say = list)
            .is_some()
    }

    /// Give `beacon` a fresh row, or leave the one it has.
    pub fn open(&mut self, beacon: BeaconId) {
        if let Err(at) = self.index_of(beacon) {
            self.rows.insert(at, AttackRow::fresh(beacon));
        }
    }

    /// Remove `beacon`'s row and its avoid areas, and the raiders it has not heard
    /// are lost: a beacon that dies. Its planted charges stay in the world, and so
    /// does a force that goes on ([`force`]).
    pub fn close(&mut self, beacon: BeaconId) {
        self.close_metered(beacon, &());
        self.unheard.retain(|(by, _)| *by != beacon);
    }

    /// Remove the row and the avoid areas of a beacon that leaves the Attack writ,
    /// which waits for word of the raiders it sent as it did. One unit to `meter` an
    /// avoid area it reads:
    /// every area ([`crate::seams::Meter`]; decisions-log item 175, dunit
    /// part 2). Finding the row is a binary search and is not counted.
    pub fn close_metered<M: crate::seams::Meter + ?Sized>(&mut self, beacon: BeaconId, meter: &M) {
        if let Ok(at) = self.index_of(beacon) {
            self.rows.remove(at);
        }
        meter.rows(self.avoid.len());
        self.avoid.retain(|(by, _)| *by != beacon);
        self.drop_kept(beacon, meter);
    }

    /// The force of `beacon` leaves with the avoid areas its Stake holds now: they
    /// are kept for it, in order. One unit to `meter` an area read and one an area
    /// written, as [`AttackTable::set_avoid_metered`].
    fn keep_avoid<M: crate::seams::Meter + ?Sized>(&mut self, beacon: BeaconId, meter: &M) {
        self.drop_kept(beacon, meter);
        meter.rows(self.avoid.len());
        let first = self.kept.partition_point(|(by, _)| by.raw() < beacon.raw());
        let mut index = first;
        for area in self.avoid.iter().filter(|(by, _)| *by == beacon) {
            self.kept.insert(index, *area);
            index = index.saturating_add(1);
        }
        meter.rows(index.saturating_sub(first));
    }

    /// Keep no avoid area for the force of `beacon`: it goes by its Stake's. One
    /// unit to `meter` an area kept.
    fn drop_kept<M: crate::seams::Meter + ?Sized>(&mut self, beacon: BeaconId, meter: &M) {
        meter.rows(self.kept.len());
        self.kept.retain(|(by, _)| *by != beacon);
    }

    /// Whether the avoid areas the force of `beacon` left with are the ones its
    /// Stake holds. One unit to `meter` an area it reads.
    fn keeps_the_same<M: crate::seams::Meter + ?Sized>(&self, beacon: BeaconId, meter: &M) -> bool {
        meter.rows(self.avoid.len());
        meter.rows(self.kept.len());
        self.avoid.get(span_of(&self.avoid, beacon)) == self.kept.get(span_of(&self.kept, beacon))
    }

    /// The avoid areas the raiders of `party` route round, as a span of the avoid
    /// areas with the ones forces left with after them ([`AttackTable::avoid`], then
    /// [`AttackTable::kept`], then [`AttackTable::left`]): the ones the force left
    /// with while it has orders of its own, and its Stake's otherwise. `None` for no
    /// Attack beacon.
    #[must_use]
    pub fn force_avoid_span(&self, party: Party) -> Option<core::ops::Range<usize>> {
        let beacon = match party {
            Party::Kept(_) => return None,
            Party::Stake(beacon) => beacon,
            Party::Force(key) => {
                let left = self.left_span(key);
                let after = self.avoid.len().saturating_add(self.kept.len());
                return Some(after.saturating_add(left.start)..after.saturating_add(left.end));
            }
        };
        let row = self.row_of(beacon)?;
        if row.orders.is_none() {
            return Some(span_of(&self.avoid, beacon));
        }
        let kept = span_of(&self.kept, beacon);
        let after = self.avoid.len();
        Some(after.saturating_add(kept.start)..after.saturating_add(kept.end))
    }

    /// Replace `beacon`'s avoid areas with `list`, in order. Does nothing for
    /// a beacon with no row.
    pub fn set_avoid(&mut self, beacon: BeaconId, list: &[ColumnBox]) {
        self.set_avoid_metered(beacon, list, &());
    }

    /// [`AttackTable::set_avoid`], one unit to `meter` an avoid area it reads
    /// (every area the table held) and one an area of `list` it writes: what
    /// an Attack commit inside a decision charges. Finding the row and the
    /// list's place are binary searches and are not counted; the inserts'
    /// moves are the standard library's.
    pub fn set_avoid_metered<M: crate::seams::Meter + ?Sized>(
        &mut self,
        beacon: BeaconId,
        list: &[ColumnBox],
        meter: &M,
    ) {
        if self.index_of(beacon).is_err() {
            return;
        }
        meter.rows(self.avoid.len());
        meter.rows(list.len());
        self.avoid.retain(|(by, _)| *by != beacon);
        let mut index = self
            .avoid
            .partition_point(|(by, _)| by.raw() < beacon.raw());
        for area in list {
            self.avoid.insert(index, (beacon, *area));
            index = index.saturating_add(1);
        }
    }

    /// The avoid areas of `beacon`, in list order.
    pub fn avoid_of(&self, beacon: BeaconId) -> impl Iterator<Item = ColumnBox> + '_ {
        self.avoid
            .iter()
            .filter(move |(by, _)| *by == beacon)
            .map(|(_, area)| *area)
    }

    /// The avoid areas the force of `beacon` left with, in list order.
    pub fn kept_of(&self, beacon: BeaconId) -> impl Iterator<Item = ColumnBox> + '_ {
        self.kept
            .iter()
            .filter(move |(by, _)| *by == beacon)
            .map(|(_, area)| *area)
    }

    /// How many avoid areas the beacons `counts` answers for hold in all, a beacon
    /// the longer of its own list and the one its force left with
    /// (`World::avoid_fits`).
    pub(crate) fn areas_held(&self, counts: impl Fn(BeaconId) -> bool) -> usize {
        self.rows
            .iter()
            .filter(|row| counts(row.beacon))
            .map(|row| {
                let live = span_of(&self.avoid, row.beacon);
                live.len().max(span_of(&self.kept, row.beacon).len())
            })
            .fold(0, usize::saturating_add)
    }

    /// The raider `fallen` of the Attack beacon `beacon` fell, and its Stake has
    /// yet to hear of it ([`AttackTable::unheard`]). `is_its_seats` says whether a
    /// beacon is of its seat, whose Stakes share one room.
    ///
    /// # Errors
    ///
    /// [`LossRefused`], and nothing is noted.
    pub(crate) fn lose(
        &mut self,
        beacon: BeaconId,
        fallen: AssetId,
        is_its_seats: impl Fn(BeaconId) -> bool,
    ) -> Result<(), LossRefused> {
        if self.losses_of(is_its_seats) >= self.loss_room {
            return Err(LossRefused::NoRoom);
        }
        let key = (beacon.raw(), fallen.raw());
        if let Err(at) = self
            .unheard
            .binary_search_by_key(&key, |(by, raider)| (by.raw(), *raider))
        {
            self.unheard.insert(at, (beacon, fallen.raw()));
        }
        Ok(())
    }

    /// How many raiders the beacons `counts` answers for have not heard are lost.
    pub(crate) fn losses_of(&self, counts: impl Fn(BeaconId) -> bool) -> usize {
        self.unheard.iter().filter(|(by, _)| counts(*by)).count()
    }

    /// Whether a Stake has yet to hear of the fall of `asset`.
    pub(crate) fn is_unheard(&self, asset: u32) -> bool {
        self.unheard.iter().any(|(_, raider)| *raider == asset)
    }

    /// Each Stake that `hears` of the fall of `asset` counts it among its raiders
    /// no longer.
    pub(crate) fn tell_the_loss(&mut self, asset: u32, hears: impl Fn(BeaconId) -> bool) {
        self.unheard
            .retain(|(by, raider)| *raider != asset || !hears(*by));
    }

    /// The Push closes: every Stake knows where its force is and whom it lost,
    /// since a seat knows its own in the Lull (decisions-log item 351 (4)).
    pub(crate) fn tell_at_the_close(&mut self) {
        for row in &mut *self.rows {
            row.hear();
        }
        for force in &mut *self.forces {
            force.row.hear();
        }
        self.unheard.clear();
    }

    /// File a planted charge.
    ///
    /// # Errors
    ///
    /// [`PlantRefused::Full`], filing nothing, when the table already holds
    /// its stated room of charges ([`AttackTable::reserve`]): the planting
    /// can never grow the column inside a tick.
    pub fn plant(&mut self, charge: Charge) -> Result<(), PlantRefused> {
        if self.charges.len() >= self.charge_room {
            return Err(PlantRefused::Full);
        }
        self.charges.push(charge);
        Ok(())
    }

    /// Take every charge whose fuse has run out by `tick`, in planting order,
    /// into `out`.
    pub fn take_fired(&mut self, tick: u32, out: &mut Vec<Charge>) {
        out.clear();
        let mut at: usize = 0;
        while let Some(charge) = self.charges.get(at).copied() {
            if charge.fires_at <= tick {
                out.push(charge);
                self.charges.remove(at);
            } else {
                at = at.saturating_add(1);
            }
        }
    }

    /// Replace the table from a restored snapshot. `false`, changing nothing,
    /// when the rows are not in strictly ascending beacon id, or the avoid
    /// list is not grouped in ascending order or names a beacon with no row.
    pub fn restore(
        &mut self,
        rows: Vec<AttackRow>,
        avoid: Vec<(BeaconId, ColumnBox)>,
        charges: Vec<Charge>,
    ) -> bool {
        let ascending = rows
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.beacon.raw() < b.beacon.raw()));
        let grouped = avoid
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.0.raw() <= b.0.raw()));
        let owned = avoid.iter().all(|(by, _)| {
            rows.binary_search_by_key(&by.raw(), |row| row.beacon.raw())
                .is_ok()
        });
        if !ascending || !grouped || !owned {
            return false;
        }
        self.rows.clear();
        self.rows.extend(rows);
        self.avoid = avoid.into();
        self.kept.clear();
        self.unheard.clear();
        self.forces.clear();
        self.members.clear();
        self.left.clear();
        self.charges.clear();
        self.charges.extend(charges);
        true
    }

    /// Append the table to the canonical encoding: nothing while it holds
    /// nothing (E29), otherwise its tag, its rows in ascending beacon id, its
    /// avoid areas and its charges, every optional field behind its presence
    /// byte.
    pub fn encode(&self, enc: &mut crate::encoding::Enc) {
        if self.is_empty() {
            return;
        }
        enc.u8(Self::HASH_TAG);
        enc.len(table_len(self.rows.len()));
        for row in &self.rows {
            encode_row(enc, row);
        }
        encode_areas(enc, &self.avoid);
        enc.len(table_len(self.charges.len()));
        for charge in &self.charges {
            enc.u32(charge.beacon.raw());
            enc.u8(charge.seat.raw());
            for axis in charge.centre {
                enc.i32(axis);
            }
            enc.u32(charge.fires_at);
        }
        self.encode_more(enc);
        self.encode_kept(enc);
        self.encode_beliefs(enc);
        self.encode_unheard(enc);
        self.encode_forces(enc);
        self.encode_aims(enc);
        self.encode_force_beliefs(enc);
    }

    /// [`AttackTable::AIM_HASH_TAG`]'s block, where a Stake has yet to hear what its
    /// force goes after.
    fn encode_aims(&self, enc: &mut crate::encoding::Enc) {
        let apart = || self.rows.iter().filter(|row| row.aims_apart());
        if apart().next().is_none() {
            return;
        }
        enc.u8(Self::AIM_HASH_TAG);
        enc.len(table_len(apart().count()));
        for row in apart() {
            enc.u32(row.beacon.raw());
            for axis in row.believed_aim {
                enc.i32(axis.raw());
            }
        }
    }

    /// [`AttackTable::MORE_HASH_TAG`]'s block, where a row holds any of it.
    fn encode_more(&self, enc: &mut crate::encoding::Enc) {
        let more = || self.rows.iter().filter(|row| row.holds_more());
        if more().next().is_none() {
            return;
        }
        enc.u8(Self::MORE_HASH_TAG);
        enc.len(table_len(more().count()));
        for row in more() {
            enc.u32(row.beacon.raw());
            enc.bool(row.shelling.is_some());
            for axis in row.shelling.into_iter().flatten() {
                enc.i32(axis);
            }
            enc.u32(row.refused_at);
            enc.bool(row.orders.is_some());
            if let Some(orders) = &row.orders {
                encode_settings(enc, &orders.settings);
                enc.u8(orders.roe);
                enc.u8(orders.retreat_hp_pct);
            }
        }
    }

    /// [`AttackTable::KEPT_HASH_TAG`]'s block, where an area is kept.
    fn encode_kept(&self, enc: &mut crate::encoding::Enc) {
        if self.kept.is_empty() {
            return;
        }
        enc.u8(Self::KEPT_HASH_TAG);
        encode_areas(enc, &self.kept);
    }

    /// [`AttackTable::BELIEF_HASH_TAG`]'s block, where a Stake has yet to hear
    /// where its force is.
    fn encode_beliefs(&self, enc: &mut crate::encoding::Enc) {
        let apart = || self.rows.iter().filter(|row| row.is_out_of_date());
        if apart().next().is_none() {
            return;
        }
        enc.u8(Self::BELIEF_HASH_TAG);
        enc.len(table_len(apart().count()));
        for row in apart() {
            enc.u32(row.beacon.raw());
            enc.u8(row.believed.id());
        }
    }

    /// [`AttackTable::UNHEARD_HASH_TAG`]'s block, where a Stake has yet to hear of
    /// a loss.
    fn encode_unheard(&self, enc: &mut crate::encoding::Enc) {
        if self.unheard.is_empty() {
            return;
        }
        enc.u8(Self::UNHEARD_HASH_TAG);
        enc.len(table_len(self.unheard.len()));
        for (by, raider) in &self.unheard {
            enc.u32(by.raw());
            enc.u32(*raider);
        }
    }
}

/// Where the areas of `beacon` are in `areas`, which are grouped by beacon in
/// ascending id.
fn span_of(areas: &[(BeaconId, ColumnBox)], beacon: BeaconId) -> core::ops::Range<usize> {
    let start = areas.partition_point(|(by, _)| by.raw() < beacon.raw());
    let end = areas.partition_point(|(by, _)| by.raw() <= beacon.raw());
    start..end
}

/// A list of avoid areas, in its order: each one's beacon and box.
fn encode_areas(enc: &mut crate::encoding::Enc, areas: &[(BeaconId, ColumnBox)]) {
    enc.len(table_len(areas.len()));
    for (by, area) in areas {
        enc.u32(by.raw());
        for axis in area.min_column().into_iter().chain(area.max_column()) {
            enc.i32(i32::from(axis));
        }
    }
}

/// One row, in declared field order, less what the blocks of
/// [`AttackTable::MORE_HASH_TAG`] and [`AttackTable::BELIEF_HASH_TAG`] hold.
fn encode_row(enc: &mut crate::encoding::Enc, row: &AttackRow) {
    enc.u32(row.beacon.raw());
    encode_settings(enc, &row.settings);
    enc.u8(row.phase.id());
    enc.u32(row.target);
    enc.u32(row.mark);
    for axis in row.aim_at {
        enc.i32(axis.raw());
    }
    enc.u32(row.launched_at);
    enc.u32(row.launch_force);
    enc.u32(row.waves_used);
    enc.u32(row.wave_segment);
    enc.bool(row.breach.is_some());
    if let Some(breach) = row.breach {
        for axis in breach.wall.into_iter().chain(breach.plant) {
            enc.i32(axis);
        }
        enc.i32(breach.footing);
        enc.u8(breach.charge.id());
        enc.u32(breach.carrier);
    }
}

/// One set of settings, in declared field order.
fn encode_settings(enc: &mut crate::encoding::Enc, settings: &AttackSettings) {
    enc.u8(settings.aim.tag());
    match settings.aim {
        Aim::Unset | Aim::Commander(None) | Aim::NearestKnownBeacon => {}
        Aim::Beacon(beacon) => enc.u32(beacon.raw()),
        Aim::Voxel(at) => {
            for axis in at {
                enc.i32(i32::from(axis));
            }
        }
        Aim::Commander(Some(seat)) => enc.u8(seat),
    }
    enc.u8(settings.retarget.id());
    enc.bool(settings.staging.is_some());
    if let Some(at) = settings.staging {
        for axis in at {
            enc.i32(i32::from(axis));
        }
    }
    enc.bool(settings.force_size.is_some());
    if let Some(size) = settings.force_size {
        enc.u32(size);
    }
    enc.bool(settings.launch_ms.is_some());
    if let Some(ms) = settings.launch_ms {
        enc.i32(ms);
    }
    enc.bool(settings.retreat_pct.is_some());
    if let Some(pct) = settings.retreat_pct {
        enc.u8(pct);
    }
    enc.bool(settings.retreat_ms.is_some());
    if let Some(ms) = settings.retreat_ms {
        enc.i32(ms);
    }
    enc.u8(settings.after.id());
    enc.bool(settings.breach);
    enc.u32(settings.waves);
}

/// A table's length as the hash's `u32` count: an Attack row per beacon, an
/// avoid area per list field and a charge per breach, all far below it.
fn table_len(len: usize) -> u32 {
    // E7: rule: no table this world holds reaches `u32::MAX` rows
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// What one committed settings row names about an Attack beacon's target
/// (S2's `atk`): an enemy beacon by its handle, pinned at the seal or not, a
/// voxel, or the enemy commander.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetSpec {
    /// An enemy beacon by its `e_NN` handle, and the beacon the seal pinned
    /// it to ([`crate::interpreter::Plan::pin_foreign`]), `None` until then
    /// or when the handle named nothing at the seal.
    Foreign {
        /// The handle's number.
        handle: u32,
        /// The beacon it was pinned to.
        pinned: Option<BeaconId>,
    },
    /// A fixed voxel.
    Voxel([i16; 3]),
    /// The enemy commander, of the seat named or any.
    Commander(Option<u8>),
    /// The nearest enemy beacon the seat knows of, chosen at launch: the
    /// selector `nearest` with the filter `side: ENEMY_KNOWN` and nothing
    /// else (S2's `atk2`).
    NearestKnownBeacon,
}

/// The Attack settings a committed settings row writes, each only when the
/// row names it: a proto3 scalar at its default is silent, a written `launch`
/// or `retreat` block replaces both of its conditions, and an avoid list
/// replaces the one the beacon has only when it holds an entry (as Build's
/// lists do).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct AttackEdit {
    /// `target`.
    pub target: Option<TargetSpec>,
    /// `retarget`.
    pub retarget: Option<Retarget>,
    /// `staging`.
    pub staging: Option<[i16; 3]>,
    /// `launch`: `force_size` and `segment_ms`.
    pub launch: Option<(Option<u32>, Option<i32>)>,
    /// `retreat`: `force_below_pct` and `after_launch_ms`.
    pub retreat: Option<(Option<u8>, Option<i32>)>,
    /// `after_action`.
    pub after: Option<AfterAction>,
    /// `breach_allowed`.
    pub breach: Option<bool>,
    /// `waves`.
    pub waves: Option<u32>,
    /// `avoid_areas`, in order.
    pub avoid: Option<Vec<ColumnBox>>,
}

/// Why an attack ended: the value of an `attack_ended` event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended {
    /// The target was destroyed or is gone, and the retarget rule found none.
    TargetGone,
    /// A retreat condition held.
    Retreat,
    /// Every raider of the force died.
    ForceLost,
    /// The way to the target was closed as the force left, and no charge could
    /// open it: the beacon may not breach, or no wall in it can be breached.
    Sealed,
    /// A voxel target: the force stands there with nothing in reach.
    Arrived,
    /// The beacon's `roe` was changed from `FREE_FIRE` after the launch.
    StoodDown,
    /// The force found its way closed and carried nothing that opens it: it goes
    /// home, whatever its after-action, and says so there.
    ShutIn,
}

impl Ended {
    /// The event's value.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Ended::TargetGone => 1,
            Ended::Retreat => 2,
            Ended::ForceLost => 3,
            Ended::Sealed => 4,
            Ended::Arrived => 5,
            Ended::StoodDown => 6,
            Ended::ShutIn => 7,
        }
    }
}

/// The Attack mandate's counters, diagnostic only and never hashed: every
/// breach the search could not give, under its reason (E4).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AttackCounts {
    /// A breach search that spent [`BREACH_EXPANSIONS`] and found no way.
    pub breach_exhausted: u64,
    /// A breach search that found no way across a wall.
    pub breach_no_way: u64,
    /// A charge's cut the edit queue could not take.
    pub cut_refused: u64,
    /// A plant the charge table had no room for ([`PlantRefused::Full`]):
    /// the carrier kept the charge in hand, to plant once one fires.
    pub plant_held: u64,
    /// A launch condition that held with nothing to launch at: a hunt with
    /// no fresh sighting of an enemy commander, counted per decision.
    pub launch_without_target: u64,
    /// A launch condition that held for a raid on the nearest known enemy
    /// beacon ([`Aim::NearestKnownBeacon`]) while the seat held no sighting
    /// of one it does not see gone, counted per decision.
    pub launch_without_known_beacon: u64,
    /// A raider that fell with its seat's room of losses to hear of full
    /// ([`LossRefused::NoRoom`]): its Stake took it for lost at once.
    pub loss_unwaited: u64,
}

/// The rows the Attack mandate reads, typed at load (S2's `atk`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttackRows {
    /// `combat.threat_step_cost_multiplier`, at least one: how many times its
    /// ordinary cost a step inside a known threat's range, or inside an
    /// Attack beacon's avoid area, costs a route that avoids it.
    pub step_multiplier: i32,
    /// `combat.charge_radius_voxels`, at least one: the charge's cut.
    pub charge_radius: i32,
    /// The same radius as a fixed-point length: the ball the charge's blast
    /// damages (S3's `lic`).
    pub charge_ball: Fx,
    /// `combat.charge_fuse_ms`, never negative.
    pub charge_fuse: Ms,
    /// `structures.demolition_charge_cost_dollars`.
    pub charge_cost: Money,
    /// `combat.charge_damage_hp`, at least one: the hit points the charge's
    /// blast takes from each unit, structure and beacon inside
    /// `charge_radius` of it (decisions-log item 151 (2) (c) (3); S3's `lic`).
    pub charge_damage: Damage,
    /// `verifier.reach_memory_ms`, never negative: how long a seat's sighting
    /// counts, the reach window an Attack target was qualified against.
    pub reach_memory: Ms,
}

impl AttackRows {
    /// Read the rows, refusing what the tick could not use.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] for an absent `combat`, `structures` or
    /// `verifier` block, and [`RulesError::OutOfRange`] for a multiplier or a
    /// radius of nought, a radius past a voxel length, or a negative fuse or
    /// window.
    pub fn read(message: &pharmakos_proto::gp::v1::RulesTable) -> Result<AttackRows, RulesError> {
        let combat = message
            .combat
            .as_ref()
            .ok_or(RulesError::MissingBlock("combat"))?;
        let structures = message
            .structures
            .as_ref()
            .ok_or(RulesError::MissingBlock("structures"))?;
        let verifier = message
            .verifier
            .as_ref()
            .ok_or(RulesError::MissingBlock("verifier"))?;
        let out_of_range = |field: &str, value: String| RulesError::OutOfRange {
            field: field.to_owned(),
            value,
        };
        let step_multiplier = i32::try_from(combat.threat_step_cost_multiplier)
            .ok()
            .filter(|multiplier| *multiplier >= 1)
            .ok_or_else(|| {
                out_of_range(
                    "combat.threat_step_cost_multiplier",
                    format!(
                        "{}; a surcharge is at least one times a step's cost",
                        combat.threat_step_cost_multiplier
                    ),
                )
            })?;
        let charge_voxels = i16::try_from(combat.charge_radius_voxels)
            .ok()
            .filter(|radius| *radius >= 1)
            .ok_or_else(|| {
                out_of_range(
                    "combat.charge_radius_voxels",
                    format!(
                        "{}; a charge cuts at least one voxel, at most a voxel length",
                        combat.charge_radius_voxels
                    ),
                )
            })?;
        let charge_damage = Damage::new(i64::from(combat.charge_damage_hp)).map_err(|_| {
            out_of_range(
                "combat.charge_damage_hp",
                format!(
                    "{}; a charge's blast takes at least one hit point, at most a signed \
                     32-bit count",
                    combat.charge_damage_hp
                ),
            )
        })?;
        if combat.charge_fuse_ms < 0 {
            return Err(out_of_range(
                "combat.charge_fuse_ms",
                format!("{}; a fuse runs forward", combat.charge_fuse_ms),
            ));
        }
        if verifier.reach_memory_ms < 0 {
            return Err(out_of_range(
                "verifier.reach_memory_ms",
                format!("{}; a window runs forward", verifier.reach_memory_ms),
            ));
        }
        Ok(AttackRows {
            step_multiplier,
            charge_radius: i32::from(charge_voxels),
            charge_ball: Fx::from_voxels(charge_voxels),
            charge_fuse: Ms::new(combat.charge_fuse_ms),
            charge_cost: Money::new(i64::from(structures.demolition_charge_cost_dollars)),
            charge_damage,
            reach_memory: Ms::new(verifier.reach_memory_ms),
        })
    }
}

/// An Attack beacon as [`update`] and the raiders read it.
#[derive(Clone, Copy, Debug)]
struct Post {
    seat: SeatId,
    /// The picture the beacon reads: its group's (M7's `sense1b`;
    /// `docs/design/sensing.md`, section 4).
    picture: Holder,
    /// Where its force gathers: the staging point, or the beacon.
    staging: [Fx; 3],
    /// The `roe` its force goes by.
    roe: Roe,
}

/// A whole-voxel triple widened to `i32`.
fn widen(at: [i16; 3]) -> [i32; 3] {
    at.map(i32::from)
}

/// The way of every raid that the group whose picture is `picture` has out, from where
/// it gathers to what it goes after, as the group last heard: those its Stakes believe
/// are out, and those out by a record of their own ([`force`]).
pub(crate) fn raids_of(
    world: &World,
    picture: Holder,
) -> impl Iterator<Item = ([Fx; 3], [Fx; 3])> + '_ {
    let attack = world.attack();
    let forces = attack.forces().iter().map(|force| &force.row);
    let raids = attack.rows().iter().chain(forces);
    let out = raids.filter(|row| row.believed != Phase::Gathering);
    out.filter_map(move |row| {
        let post = post_of(world, row)?;
        (post.picture == picture).then_some((post.staging, row.believed_aim))
    })
}

/// The Attack beacon `row` describes, or `None` when it is no live beacon of a
/// seat in the match.
fn post_of(world: &World, row: &AttackRow) -> Option<Post> {
    if let Party::Force(key) = row.party() {
        return force::post_of_a_force(world, key);
    }
    let beacons = world.beacons();
    let at = beacons.row_of(row.beacon).ok()?.index();
    if !beacons.hit_points().get(at)?.is_alive() {
        return None;
    }
    let seat = SeatId::new(beacons.seats().get(at).copied()?);
    if !seat.is_some() {
        return None;
    }
    let picture = world.holder_of_beacon_row(at)?;
    let centre = beacons.positions().get(at).copied()?;
    let held = beacons.commons().get(at)?.roe;
    let roe = Roe::of_setting(row.force_roe(held), MandateKind::Attack)?;
    let staging = row
        .force_settings()
        .staging
        .map_or(centre, |at| world.standing_point(widen(at)));
    Some(Post {
        seat,
        picture,
        staging,
        roe,
    })
}

/// Bring every Attack beacon's force up to date, then fire every charge whose
/// fuse has run out: the second thing the programs phase does, after Defend's
/// update, so every raider of a beacon reads one answer this tick.
pub(crate) fn update(world: &mut World) {
    let mut index: usize = 0;
    while let Some(mut row) = world.attack().rows().get(index).copied() {
        index = index.saturating_add(1);
        let had_orders = row.orders.is_some();
        hear_the_orders(world, &mut row);
        let Some(post) = post_of(world, &row) else {
            continue;
        };
        let mut next = advance(world, row, &post);
        hear_of_the_force(world, &mut next, &post);
        next.settle_the_aim();
        if let Some(slot) = world.attack_mut().row_mut(row.beacon) {
            // A charge planted this tick by `plant_charge` is the program's,
            // and the programs run after this; nothing else writes a row
            // between the read above and this write.
            *slot = next;
        }
        if had_orders && next.orders.is_none() {
            world.attack_mut().drop_kept(row.beacon, &());
        }
    }
    force::update(world);
    // Last, so a row reads its charge as planted on the tick it fires and
    // finds the cut done on the next: the voxel phase applies it this tick.
    fire_charges(world);
}

/// File the cut of every charge whose fuse has run out, in planting order
/// (decision 40): the edit carries the carrier's seat, and the voxel phase of
/// this tick applies it.
fn fire_charges(world: &mut World) {
    if world.attack().charges().is_empty() {
        return;
    }
    let tick = world.tick();
    let mut fired = world.take_fired_charges();
    world.attack_mut().take_fired(tick.raw(), &mut fired);
    let radius = world.rules().attack().charge_radius;
    fired.retain(|charge| {
        let edit = VoxelEdit::Cut {
            centre: charge.centre,
            radius,
            by: Some(charge.seat),
        };
        let cuts = world.file_voxel_edit(edit).is_ok();
        if !cuts {
            world.count_cut_refused();
        }
        cuts
    });
    for charge in &fired {
        let [x, y, z] = charge.centre;
        let blast = voxel_centre([x, y, z.saturating_add(1)]);
        // The blast damages what stands in its ball as well as cutting the
        // ground (decisions-log item 151 (2) (c) (3); S3's `lic`), filed for
        // this tick's combat phase like a shell's splash: the ball is sampled
        // here, in the programs phase, and the damage applied in combat, so an
        // asset that walks into or out of the ball between the two counts as
        // where it stood now. Its source is the Attack beacon that bought the
        // charge, so an asset under `RETURN_FIRE` answers that beacon (the
        // reading recorded in S3's `lic`; the owner can veto). A charge whose
        // cut was refused above is out of the list and fires nothing: no
        // damage and no `charge_detonated`, counted under its reason
        // (`count_cut_refused`).
        let damage = world.rules().attack().charge_damage;
        world.blast_damage(
            blast,
            world.rules().attack().charge_ball,
            damage,
            charge.seat,
            AssetId::of_beacon(charge.beacon).ok(),
        );
        world.emit(
            tick,
            Emission::of(EventKind::ChargeDetonated)
                .seat(charge.seat)
                .at(Position::from_array(blast))
                .value(i64::from(radius)),
        );
        world.attack_mut().spend(charge);
    }
    world.put_fired_charges(fired);
}

/// The point at the centre-bottom of a voxel, where a unit standing in it is.
fn voxel_centre(at: [i32; 3]) -> [Fx; 3] {
    // E7: rule: a voxel off the map stands at the origin; every voxel of the map is a coordinate (`RulesTable::map_last_voxel`)
    at.map(|axis| Fx::from_voxels(i16::try_from(axis).unwrap_or(0)))
}

/// One row's tick.
fn advance(world: &mut World, mut row: AttackRow, post: &Post) -> AttackRow {
    let segment = world.match_state().segment_started().raw();
    if row.wave_segment != segment {
        row.wave_segment = segment;
        row.waves_used = 0;
    }
    row.mark = NO_TARGET;
    mind_the_mortars(world, &mut row, post);
    match row.phase {
        // A force out by a record of its own is not launched again.
        Phase::Gathering if row.force != NO_FORCE => {
            lose_dead_carriers_charge(world, &mut row, post);
        }
        Phase::Gathering => gather(world, &mut row, post),
        Phase::Launched => press(world, &mut row, post),
        // A force out by a record of its own walks to where its Stake stood until
        // each of it has heard ([`force::update`]).
        Phase::Returning if row.force != NO_FORCE => {}
        Phase::Returning => {
            // One that is shut in on its way home is not waited for, or it would
            // hold up every later raid.
            let radius = world.arrive_radius();
            let back = crate::defend::live_beacon_at(world, row.beacon).is_none_or(|home| {
                raiders_of(world, row.party()).all(|unit| {
                    world.ways().shut_since(unit).is_some()
                        || position_of(world, unit)
                            .is_none_or(|here| crate::programs::within(here, home, radius))
                })
            });
            if back {
                row.phase = Phase::Gathering;
            }
        }
    }
    row
}

/// The lowest-row living raider of `party`'s that stands at a Stake of the
/// group `picture`, the beacon's own: one its Stake can hand something, and that
/// hears what its Stake is told.
fn in_touch(world: &World, party: Party, picture: Holder) -> Option<u32> {
    raiders_of(world, party)
        .find(|unit| world.unit_in_touch(crate::math::index::row(*unit), picture))
}

/// What the Stake takes its force to be, and to go after, once a raider of it in touch tells it,
/// or it has heard that every one of them fell ([`AttackTable::unheard`]). Until
/// then it goes by the last it heard. The force is walked once.
fn hear_of_the_force(world: &World, row: &mut AttackRow, post: &Post) {
    if !row.is_out_of_date() && !row.aims_apart() {
        return;
    }
    let mut nobody = true;
    let told = raiders_of(world, row.party()).any(|unit| {
        nobody = false;
        world.unit_in_touch(crate::math::index::row(unit), post.picture)
    });
    if told || (nobody && raiders_unheard(world, row.beacon) == 0) {
        row.hear();
    }
}

/// How many raiders of `beacon`'s fell that its Stake has not heard of, and so
/// takes itself to have ([`AttackTable::unheard`]).
pub(crate) fn raiders_unheard(world: &World, beacon: BeaconId) -> u32 {
    // E7: cannot miss: a count of rows of a table whose room is a `u32`
    u32::try_from(world.attack().losses_of(|by| by == beacon)).unwrap_or(u32::MAX)
}

/// Whether what the Stake `beacon` is told now reaches its force: each raider of
/// it hears ([`force::hears`]). A force goes by one set
/// of orders, so while
/// one of it is out, the ones at home go by what the force left with too: they
/// have no wire to tell the others by.
pub(crate) fn force_hears(world: &World, beacon: BeaconId) -> bool {
    let Some(picture) = world.picture_of_beacon(beacon) else {
        return true;
    };
    world.attack().row_of(beacon).is_none_or(|row| {
        raiders_of(world, Party::Stake(beacon)).all(|unit| force::hears(world, row, picture, unit))
    })
}

/// The Stake `beacon` is told something else while its force may be out: a force
/// that does not hear of it goes on by what it left with ([`AttackRow::orders`]),
/// kept as it was before the first change, its avoid areas with it
/// ([`AttackTable::kept`]). Called before the change is written;
/// [`settle_the_orders`] after it. What it reads of the areas is reported to
/// `meter`.
pub(crate) fn keep_the_orders(
    world: &mut World,
    beacon: BeaconId,
    meter: &dyn crate::seams::Meter,
) {
    if !would_keep_orders(world, beacon) {
        return;
    }
    let (Some(common), Some(say)) = (common_of(world, beacon), say_of(world, beacon)) else {
        return;
    };
    let attack = world.attack_mut();
    let Some(row) = attack.row_mut(beacon) else {
        return;
    };
    row.orders = Some(Orders {
        settings: row.settings,
        roe: common.roe,
        retreat_hp_pct: common.retreat_hp_pct,
        say,
    });
    attack.keep_avoid(beacon, meter);
}

/// Whether the force of `beacon` goes on by the orders its Stake holds if that is
/// told something else now: it does not hear, on a raid or on its way home or to
/// its staging point, and it has none of its own yet.
fn would_keep_orders(world: &World, beacon: BeaconId) -> bool {
    world
        .attack()
        .row_of(beacon)
        .is_some_and(|row| row.orders.is_none())
        && !force_hears(world, beacon)
}

/// How many avoid areas the force of `beacon` goes by apart from its Stake's, once
/// that is told something else: the ones it left with, or the ones its Stake
/// holds, which it will have left with. One unit to `meter` an area it reads.
pub(crate) fn areas_to_keep(
    world: &World,
    beacon: BeaconId,
    meter: &dyn crate::seams::Meter,
) -> usize {
    let attack = world.attack();
    if would_keep_orders(world, beacon) {
        meter.rows(attack.avoid().len());
        attack.avoid_of(beacon).count()
    } else {
        meter.rows(attack.kept().len());
        attack.kept_of(beacon).count()
    }
}

/// The raiders of `beacon` that did not hear of the writ it was just given went out
/// by records of their own, so the rest have heard all that came with it: none goes by
/// orders of its own.
pub(crate) fn all_have_heard(world: &mut World, beacon: BeaconId, meter: &dyn crate::seams::Meter) {
    let attack = world.attack_mut();
    if let Some(row) = attack.row_mut(beacon) {
        row.orders = None;
        attack.drop_kept(beacon, meter);
    }
}

/// Keep nothing where what the Stake `beacon` holds now is what its force left
/// with, or its force has no orders of its own. What it reads of the avoid areas
/// is reported to `meter`.
pub(crate) fn settle_the_orders(
    world: &mut World,
    beacon: BeaconId,
    meter: &dyn crate::seams::Meter,
) {
    let Some(row) = world.attack().row_of(beacon) else {
        return;
    };
    let same = row.orders.is_none_or(|orders| {
        orders.settings == row.settings
            && common_of(world, beacon).is_some_and(|held| {
                held.roe == orders.roe && held.retreat_hp_pct == orders.retreat_hp_pct
            })
            && say_of(world, beacon) == Some(orders.say)
            && world.attack().keeps_the_same(beacon, meter)
    });
    if !same {
        return;
    }
    let attack = world.attack_mut();
    if let Some(row) = attack.row_mut(beacon) {
        row.orders = None;
    }
    if !attack.kept.is_empty() {
        attack.drop_kept(beacon, meter);
    }
}

/// What the units of the Stake `beacon` may say by radio.
fn say_of(world: &World, beacon: BeaconId) -> Option<crate::say::SayList> {
    let row = world.beacons().row_of(beacon).ok()?.index();
    world.beacons().says().get(row).map(|says| says.units)
}

/// The Common settings the Stake `beacon` holds.
fn common_of(world: &World, beacon: BeaconId) -> Option<crate::tables::Common> {
    let row = world.beacons().row_of(beacon).ok()?.index();
    world.beacons().commons().get(row).copied()
}

/// A force that left with other orders than its Stake holds now takes them up
/// once it hears of them ([`force_hears`]): a new target recalls it. One with
/// nobody left hears nothing, and its orders go with it once its raid is over.
fn hear_the_orders(world: &World, row: &mut AttackRow) {
    let Some(orders) = row.orders else {
        return;
    };
    if lead_of(world, row.party()).is_none() {
        if row.phase != Phase::Launched {
            row.orders = None;
        }
        return;
    }
    if !force_hears(world, row.beacon) {
        return;
    }
    row.orders = None;
    if orders.settings.aim != row.settings.aim {
        row.recall();
    }
}

impl AttackRow {
    /// Send the force back to gather for another target, by its Stake's orders. A
    /// charge carried stays with its carrier, for the wall the next launch finds
    /// in its way. What the Stake takes the force to be it hears at its next look
    /// ([`AttackRow::believed`]).
    pub(crate) fn recall(&mut self) {
        self.phase = Phase::Gathering;
        self.orders = None;
        self.target = NO_TARGET;
        self.mark = NO_TARGET;
        self.launched_at = NEVER;
        if !self.charge_is(ChargeState::Loaded) {
            self.breach = None;
        }
    }
}

/// The wall the Stake's mortars shell, by what its group knows: another once it
/// knows that one is down and the way is closed still, and none once it has heard
/// that the raid is over, as its fabricator hears it ([`AttackRow::believed`]) or
/// from a raider in touch.
fn mind_the_mortars(world: &mut World, row: &mut AttackRow, post: &Post) {
    let Some(wall) = row.shelling else {
        return;
    };
    let over = row.phase != Phase::Launched;
    let told = over
        && (row.believed != Phase::Launched
            || in_touch(world, row.party(), post.picture).is_some());
    if stands_to(world, post, wall) && !told {
        return;
    }
    row.shelling = None;
    if over {
        return;
    }
    let target = launch_target(world, row, post);
    row.shelling = target
        .and_then(|(_, aim)| the_stakes_breach(world, row, post, (aim, None)))
        .map(|breach| breach.wall);
}

/// Whether a wall as high as the voxel `at` still stands in its column, as far
/// as `post`'s group knows.
fn stands_to(world: &World, post: &Post, at: [i32; 3]) -> bool {
    let [x, y, z] = at;
    world.surface().node_of(x, y).is_some_and(|column| {
        is_wall_to(world.column_to_a_group(post.seat, post.picture, column), z)
    })
}

/// Whether `column` holds a wall whose top is `z` or higher.
fn is_wall_to(column: crate::ground::Column, z: i32) -> bool {
    Material::from_raw(column.material).wall_of().is_some() && i32::from(column.top) >= z
}

/// Where a unit stands.
fn position_of(world: &World, unit: u32) -> Option<[Fx; 3]> {
    world
        .units()
        .positions()
        .get(crate::math::index::row(unit))
        .copied()
}

/// The living raiders of `party`, in ascending unit row.
fn raiders_of(world: &World, party: Party) -> impl Iterator<Item = u32> + '_ {
    Row::all()
        .take(world.units().ids().len())
        .map(Row::raw)
        .filter(move |unit| world.raids_for(crate::math::index::row(*unit), party))
}

/// How many living raiders the party has.
fn force_of(world: &World, party: Party) -> u32 {
    let count = raiders_of(world, party).count();
    // E7: cannot miss: a count of rows is below the unit ceiling, a `u32`
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Who of the force knows how its attack went, for its line's sake: its lowest-row
/// living raider in touch with the seat, and otherwise its lead. `None` for a
/// force with nobody left ([`crate::events::Event::knower`]).
pub(crate) fn knower_of(world: &World, party: Party, seat: SeatId) -> Option<UnitId> {
    let in_touch = |unit: &u32| {
        let holder = world.holder_of_unit_row(crate::math::index::row(*unit));
        crate::sight::speaks_for(holder, seat)
    };
    let unit = raiders_of(world, party)
        .find(in_touch)
        .or_else(|| lead_of(world, party))?;
    let id = world.units().ids().get(crate::math::index::row(unit))?;
    Some(UnitId::new(*id))
}

/// The force's lead: its lowest-row living raider, the one whose column the
/// oracle is asked about while none of it carries a charge.
fn lead_of(world: &World, party: Party) -> Option<u32> {
    raiders_of(world, party).next()
}

/// The gathering force's tick: fetch a charge where the Stake knows the way is
/// closed, and launch when a condition holds (see the module docs). The launch is
/// its Stake's to give, so it goes by what that holds now, its `roe` too, and the
/// force takes all of it up with the word.
fn gather(world: &mut World, row: &mut AttackRow, post: &Post) {
    lose_dead_carriers_charge(world, row, post);
    let force = force_of(world, row.party());
    let roe = common_of(world, row.beacon)
        .and_then(|held| Roe::of_setting(held.roe, MandateKind::Attack));
    let waits = force::still_waits(world, row);
    if waits
        || roe != Some(Roe::Free)
        || row.waves_used >= row.settings.waves_reading()
        || force == 0
    {
        want_no_charge(row);
        return;
    }
    let radius = world.arrive_radius();
    let staged = raiders_of(world, row.party())
        .filter(|unit| {
            position_of(world, *unit)
                .is_some_and(|here| crate::programs::within(here, post.staging, radius))
        })
        .count();
    // E7: cannot miss: a count of rows is below the unit ceiling, a `u32`
    let staged = u32::try_from(staged).unwrap_or(u32::MAX);
    let elapsed = Ms::from_ticks(world.tick().since(world.match_state().segment_started()));
    let by_size = row.settings.force_size.is_some_and(|size| staged >= size);
    let by_time = row.settings.launch_ms.is_some_and(|ms| elapsed.raw() >= ms);
    let due = by_size || by_time;
    // A charge is bought on a decision tick, so the way is looked at on those,
    // and once more by a raid that would leave with none.
    if world.is_decision_tick() || (due && row.breach.is_none()) {
        want_a_charge(world, row, post);
    }
    // The raid leaves with its charge.
    if !due || row.charge_is(ChargeState::Wanted) {
        return;
    }
    let Some((target, aim)) = launch_target(world, row, post) else {
        // Counted, never silent (E4): a hunt with no fresh sighting, or a raid
        // on the nearest known beacon with no sighting, waits, each under its
        // own reason.
        if row.settings.aim == Aim::NearestKnownBeacon {
            world.count_launch_without_known_beacon();
        } else {
            world.count_launch_without_target();
        }
        return;
    };
    // The wall in the way of this target, as the Stake knows it: its mortars'
    // to shell, and the charge's to open.
    let held = row.breach.filter(|_| row.aim_at == aim);
    let plan = the_stakes_breach(world, row, post, (aim, held));
    row.shelling = plan.map(|breach| breach.wall);
    match (plan, row.breach) {
        (Some(plan), Some(held)) => {
            row.breach = Some(Breach {
                charge: held.charge,
                carrier: held.carrier,
                ..plan
            });
        }
        (None, Some(_)) => drop_breach(world, row, post.seat),
        (_, None) => {}
    }
    let tick = world.tick();
    row.phase = Phase::Launched;
    row.believed = Phase::Launched;
    row.orders = None;
    row.target = target;
    row.aim_at = aim;
    row.believed_aim = aim;
    row.launched_at = tick.raw();
    row.launch_force = force;
    row.waves_used = row.waves_used.saturating_add(1);
    if let Ok(subject) = AssetId::of_beacon(row.beacon) {
        world.emit(
            tick,
            Emission::of(EventKind::AttackLaunched)
                .seat(post.seat)
                .subject(subject)
                .at(Position::from_array(aim))
                .value(i64::from(force)),
        );
    }
}

/// Ask for no charge: one in a carrier's hands stays there.
fn want_no_charge(row: &mut AttackRow) {
    if !row.charge_is(ChargeState::Loaded) {
        row.breach = None;
    }
}

/// Ask for a charge where the Stake knows the way from its staging point to what
/// it would launch at is closed, its settings allow a breach, and a raider
/// stands in touch to take it. With nobody there to take it none is bought, and
/// the raid leaves without.
fn want_a_charge(world: &mut World, row: &mut AttackRow, post: &Post) {
    if row.charge_is(ChargeState::Loaded) {
        return;
    }
    let ready = row.settings.breach && in_touch(world, row.party(), post.picture).is_some();
    let aim = ready.then(|| launch_target(world, row, post)).flatten();
    let Some((_, aim)) = aim else {
        row.breach = None;
        return;
    };
    // A hunted commander walks, so its wall is kept while the way to it stays
    // closed: a search would be spent on every new look of it. `aim_at`
    // stays where the wall was looked for, so the launch looks again.
    let hunts = matches!(row.settings.aim, Aim::Commander(_));
    let held = row.breach.filter(|_| hunts || row.aim_at == aim);
    row.breach = the_stakes_breach(world, row, post, (aim, held));
    if row.breach.is_some() && row.breach != held {
        row.aim_at = aim;
    }
}

/// The breach of the way from the staging point to `aim`, where the Stake knows
/// that way is closed: `held` while it still serves, and otherwise a new one that
/// wants a charge. `None` where the way is open to the Stake, where it may not
/// breach, and where it finds no wall to breach, which it looks for again only
/// after `sensing.shut_in_wait_ms`.
fn the_stakes_breach(
    world: &mut World,
    row: &mut AttackRow,
    post: &Post,
    (aim, held): ([Fx; 3], Option<Breach>),
) -> Option<Breach> {
    if !row.settings.breach {
        return None;
    }
    let from = node_of_point(world.surface(), post.staging)?;
    let to = node_of_point(world.surface(), aim)?;
    world.lay_the_group(post.seat, post.picture, false);
    let breach = ask_for_the_stake(world, row, post, ((from, to), held));
    world.take_up_the_force(post.seat);
    breach
}

/// [`the_stakes_breach`] from the column `from` to `to`, once the group's ground
/// is laid.
fn ask_for_the_stake(
    world: &mut World,
    row: &mut AttackRow,
    post: &Post,
    ((from, to), held): ((Node, Node), Option<Breach>),
) -> Option<Breach> {
    let Some(way) = SealedWay::of(world, post.seat, from, to) else {
        row.refused_at = NEVER;
        return None;
    };
    if let Some(held) = held
        && stands_to(world, post, held.wall)
        && plant_reached(world, post.seat, from, held.plant)
    {
        return Some(held);
    }
    let now = world.tick().raw();
    let wait = world.rules().sensing().shut_in_wait_ticks.get();
    if row.refused_at != NEVER && now.saturating_sub(row.refused_at) < wait {
        return None;
    }
    match search_for_a_breach(world, post.seat, way) {
        Ok(breach) => {
            row.refused_at = NEVER;
            Some(breach)
        }
        Err(refused) => {
            world.count_breach_refused(refused);
            row.refused_at = now;
            None
        }
    }
}

/// The breach search in the world's own buffers.
fn search_for_a_breach(
    world: &mut World,
    seat: SeatId,
    way: SealedWay,
) -> Result<Breach, BreachRefused> {
    let mut scratch = world.take_breach_scratch();
    let found = breach_search(world, &mut scratch, seat, way);
    world.put_breach_scratch(scratch);
    found
}

/// Where the raiders of `party` are sent: what they were launched at or have a
/// charge for, else what their Stake would launch at now. `None` for a party with
/// no raid, or nothing to launch at.
pub(crate) fn sent_at(world: &mut World, party: Party) -> Option<[Fx; 3]> {
    let row = *world.attack().raid_of(party)?;
    if row.phase == Phase::Launched || row.breach.is_some() {
        return Some(row.aim_at);
    }
    if row.force != NO_FORCE {
        return None;
    }
    let post = post_of(world, &row)?;
    launch_target(world, &row, &post).map(|(_, aim)| aim)
}

/// What a launch goes after and where: the pinned beacon where the Stake's
/// group last knew it, a voxel, the enemy commander the group holds a fresh
/// look of, or the enemy beacon it holds a look of at any age, that its force
/// walks to soonest from the staging point. `None` when there is nothing to
/// launch at.
fn launch_target(world: &mut World, row: &AttackRow, post: &Post) -> Option<(u32, [Fx; 3])> {
    match row.settings.aim {
        Aim::Unset => None,
        Aim::Voxel(at) => Some((NO_TARGET, world.standing_point(widen(at)))),
        Aim::Beacon(beacon) => {
            let asset = AssetId::of_beacon(beacon).ok()?;
            // Launch never re-tests the pinned target (item 13): the force
            // walks to where the seat last knew it, and decides on arrival.
            // A target the seat holds no sighting of and that is gone is
            // decided at once, from the staging point.
            // E7: rule: a pinned target the seat no longer remembers is sought from the staging point, where the arrival rule decides it at once; never from ground truth
            // A look the force itself has since seen disproved, which its
            // group has not yet heard, is no place to send a wave: the force
            // is sent from the staging point, where the arrival rule decides
            // it at once (decisions-log item 356 (2a)).
            let place = sighting_of(world, post.picture, asset.raw())
                .filter(|(_, seen)| !struck_by_force(world, row.party(), asset.raw(), *seen))
                .map_or(post.staging, |(at, _)| at);
            Some((asset.raw(), place))
        }
        Aim::Commander(seat) => nearest_commander(world, (post, row.party()), seat),
        // No beacon is excluded at launch.
        Aim::NearestKnownBeacon => {
            let known = Known::Stake(post.picture);
            nearest_known_beacon(world, (post, row.party()), known, None, post.staging)
        }
    }
}

/// Whose looks a choice of a raid's reads.
#[derive(Clone, Copy, Debug)]
enum Known {
    /// Its Stake's group's, as the force is sent.
    Stake(Holder),
    /// The force's own: what each of it in the field carries, or the picture of
    /// the Stakes it stands at where none of it is out
    /// ([`World::speakers_of`]).
    Force,
}

impl Known {
    /// Call `each` with every look, a member at a time in ascending unit row and
    /// each member's in asset order.
    fn for_each<F: FnMut(Seen)>(self, world: &World, party: Party, mut each: F) {
        match self {
            Known::Stake(picture) => for_each_sighting(world, picture, each),
            Known::Force => {
                for holder in holders_of(world, party) {
                    for_each_sighting(world, holder, &mut each);
                }
            }
        }
    }

    /// Whether `target` is in sight of those it reads.
    fn sees(self, world: &World, party: Party, target: Target) -> bool {
        match self {
            Known::Stake(picture) => world.holder_sees(picture, target),
            Known::Force => world.party_sees(party, target),
        }
    }

    /// Whether one of those it reads has struck `asset` off as of a look taken on
    /// `seen` or earlier: for its Stake, any of its force ([`struck_by_force`]).
    fn struck(self, world: &World, party: Party, asset: u32, seen: u32) -> bool {
        match self {
            Known::Stake(_) => struck_by_force(world, party, asset, seen),
            Known::Force => holders_of(world, party).any(|by| struck_in(world, by, asset, seen)),
        }
    }
}

/// What each raider that `party` goes by the word of writes to, in
/// ascending unit row ([`World::speakers_of`]).
fn holders_of(world: &World, party: Party) -> impl Iterator<Item = Holder> + '_ {
    world
        .speakers_of(party)
        .filter_map(|row| world.holder_of_unit_row(row))
}

/// What `picture` knows of `asset`: where it was last seen and the tick it
/// was seen on (M7's `sense1b`: a Stake's group's picture, a unit's list or
/// the seat's).
pub(crate) fn sighting_of(world: &World, picture: Holder, asset: u32) -> Option<([Fx; 3], u32)> {
    world
        .look_in(picture, asset)
        .map(|look| (look.at, look.seen))
}

/// Whether a sighting taken on `seen`, or a word told then, is inside the reach
/// window now.
pub(crate) fn fresh(world: &World, seen: u32) -> bool {
    let age = Ms::from_ticks(world.tick().raw().saturating_sub(seen));
    age.raw() <= world.rules().attack().reach_memory.raw()
}

/// One row of the seat's sighting table, as the two choices below read it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    asset: u32,
    owner: u8,
    kind: u8,
    at: [Fx; 3],
    tick: u32,
}

impl Seen {
    /// What decides between two as soon to come to: a commander's seat, which
    /// has the one, and a Stake's id.
    fn tie(&self) -> u32 {
        if self.kind == AssetKind::Commander.id() {
            u32::from(self.owner)
        } else {
            self.asset
        }
    }
}

/// Call `each` with every look `picture` holds, in asset order.
fn for_each_sighting<F: FnMut(Seen)>(world: &World, picture: Holder, mut each: F) {
    world.for_each_look(picture, |look| {
        each(Seen {
            asset: look.asset,
            owner: look.owner,
            kind: look.kind,
            at: look.at,
            tick: look.seen,
        });
    });
}

/// Of the places `known` holds a look of and `wants`, the one a raider at
/// `from` walks to soonest, over the ground those looks' holders know: what is
/// there, and where. Ties go to the lowest seat for a commander and the lowest
/// id for a Stake ([`Seen::tie`]).
///
/// One place alone costs no search. Where they know of a way to none of several,
/// the nearest by the line, whose way the raid then finds shut or blows open.
fn soonest_known(
    world: &mut World,
    (post, party): (&Post, Party),
    known: Known,
    from: [Fx; 3],
    wants: impl Fn(&World, &Seen) -> bool,
) -> Option<(u32, [Fx; 3])> {
    let mut nearest: Option<((Sq, u32), u32, [Fx; 3])> = None;
    let mut several = false;
    known.for_each(world, party, |seen| {
        if !wants(world, &seen) {
            return;
        }
        let key = (Sq::between(seen.at, from), seen.tie());
        several = several || nearest.is_some_and(|(_, asset, _)| asset != seen.asset);
        if nearest.is_none_or(|(held, ..)| key < held) {
            nearest = Some((key, seen.asset, seen.at));
        }
    });
    let (_, asset, at) = nearest?;
    if !several {
        return Some((asset, at));
    }
    match known {
        Known::Stake(picture) => world.lay_the_group(post.seat, picture, true),
        Known::Force => world.lay_the_force(post.seat, party, true),
    }
    let soonest = world.with_scratch(|world, scratch| {
        let graph = world.known_ground(post.seat)?;
        let start = node_of_point(graph.surface, from)?;
        scratch.clear_places();
        known.for_each(world, party, |seen| {
            if wants(world, &seen)
                && !scratch.holds_place(seen.asset)
                && let Some(node) = node_of_point(graph.surface, seen.at)
            {
                scratch.add_place(&graph, start, node, (u64::from(seen.tie()), seen.asset));
            }
        });
        take_soonest(&graph, scratch, start)
    });
    world.take_up_the_force(post.seat);
    let Some(soonest) = soonest else {
        return Some((asset, at));
    };
    let mut place = None;
    known.for_each(world, party, |seen| {
        if seen.asset == soonest && place.is_none() && wants(world, &seen) {
            place = Some((seen.asset, seen.at));
        }
    });
    place
}

/// The enemy commander `post`'s picture holds a fresh look of that a raider at
/// the staging point walks to soonest ([`soonest_known`]), ties to the lowest
/// seat id; only `only`'s when it names a seat (the owner's answer of
/// 2026-10-26).
fn nearest_commander(
    world: &mut World,
    (post, party): (&Post, Party),
    only: Option<u8>,
) -> Option<(u32, [Fx; 3])> {
    let seat = post.seat;
    let known = Known::Stake(post.picture);
    soonest_known(world, (post, party), known, post.staging, |world, seen| {
        seen.kind == AssetKind::Commander.id()
            && crate::defend::enemy(seat, seen.owner)
            && only.is_none_or(|only| only == seen.owner)
            && fresh(world, seen.tick)
    })
}

/// Each member of the force whose own eyes see the place `row` was sent to
/// strikes the Stake off what it writes to, now: its own list, or its Stake's
/// group's picture where it stands at one (M7's `reach1`, decisions-log item
/// 356 (2a)). Its group hears it when the member reports (section 3.2 of
/// `docs/design/sensing.md`), and until then the force's own choices skip the
/// Stake ([`struck_by_force`]). A member that does not see the place strikes
/// nothing.
///
/// Any machine strikes off what it sees gone ([`crate::survey`]'s strike, item
/// 351 (6)), which is not enough here for two reasons. It looks on decision
/// ticks, and a force decides on every tick, so a retarget or the next wave
/// would go back to the place before the strike came. And it strikes only a
/// look its holder still keeps, where a unit's room is short, an old look is
/// the first to make way in it, and a retarget reads the group's picture and
/// not the member's list.
///
/// Only the column the group's look gives counts, at whatever height, since a
/// Stake sinks with its ground: a force sent to its staging point, for want of a
/// look, has seen nothing of the Stake's. Members in ascending unit row, so the
/// strikes are a total order.
fn strike_the_stake_seen_gone(world: &mut World, row: &AttackRow, picture: Holder) {
    let sent_there = world.look_in(picture, row.target).is_some_and(|look| {
        let column = crate::targeting::column_of;
        column(look.at) == column(row.aim_at)
    });
    if !sent_there {
        return;
    }
    let now = world.tick().raw();
    let place = Target::beacon(world.rules(), row.aim_at);
    for unit in 0..crate::math::index::row(world.units().len()) {
        if !force_member(world, row.party(), unit) {
            continue;
        }
        let Some(holder) = world.holder_of_unit_row(unit) else {
            continue;
        };
        if world.unit_row_sees(unit, place) {
            world.strike_off(holder, row.target, Strike::whole(now));
            // Its list may say so by radio (M8's `voice2a`).
            world.a_target_is_gone(unit, row.target, row.aim_at);
        }
    }
}

/// Whether unit row `row` is a living unit of `party`: a member of its
/// force, which remembers what it has seen whether or not its sensor is on.
fn force_member(world: &World, party: Party, row: usize) -> bool {
    world.is_of_party(row, party)
}

/// Whether a member of the force homed to `home` has struck `asset` off as of
/// a look taken on `seen` or earlier: the force saw its place empty since.
/// A strike of the look's own tick counts here, where the pictures keep
/// such a look (`Blocks::strike`) and news reads it as no news: a wave is
/// sent only where nothing the force saw says the place is empty, so on a
/// tie the force's own eyes win.
fn struck_by_force(world: &World, party: Party, asset: u32, seen: u32) -> bool {
    (0..crate::math::index::row(world.units().len())).any(|row| {
        force_member(world, party, row)
            && world
                .holder_of_unit_row(row)
                .is_some_and(|holder| struck_in(world, holder, asset, seen))
    })
}

/// Whether `holder` has struck `asset` off as of a look taken on `seen` or earlier.
fn struck_in(world: &World, holder: Holder, asset: u32, seen: u32) -> bool {
    let mut struck = world.struck_of(holder).iter();
    struck.any(|gone| gone.asset == asset && gone.strike.latest() >= seen)
}

/// The enemy beacon `known` holds a look of, of any age, that a raider at `from`
/// walks to soonest ([`soonest_known`]), ties to the lowest id, other than `not`
/// when it names one, one those it reads see is gone, and one struck off since
/// its look ([`Known::struck`]): `NEAREST_KNOWN`'s retarget, which excludes the
/// lost target, and [`Aim::NearestKnownBeacon`]'s launch, which excludes
/// nothing. A look's age does not bar it (M7's `reach1`, decisions-log item 355
/// (1)): a Stake stands still, and the raid decides on arrival whether it still
/// stands (item 13). A commander's look still must be fresh
/// ([`nearest_commander`]), since a commander moves.
fn nearest_known_beacon(
    world: &mut World,
    (post, party): (&Post, Party),
    known: Known,
    not: Option<u32>,
    from: [Fx; 3],
) -> Option<(u32, [Fx; 3])> {
    let seat = post.seat;
    soonest_known(world, (post, party), known, from, |world, seen| {
        let seen_gone = || {
            !alive(world, seen.asset)
                && known.sees(world, party, Target::beacon(world.rules(), seen.at))
        };
        seen.kind == AssetKind::Beacon.id()
            && not != Some(seen.asset)
            && crate::defend::enemy(seat, seen.owner)
            && !seen_gone()
            && !known.struck(world, party, seen.asset, seen.tick)
    })
}

/// A hunted commander as the force homed to `home` knows it: where it stands
/// when the force's own eyes see it now (`true`; M7's `sense1a`, the party's
/// eyes), else where the freshest look the force goes by puts it, while that is
/// fresh (`false`; [`World::speakers_of`]). `None` once it is dead or the look
/// has gone stale.
fn track_commander(world: &World, party: Party, asset: u32) -> Option<([Fx; 3], bool)> {
    // Seen alive, it is followed; seen dead, it is gone. Unseen, its death is
    // nothing the seat knows (the owner's answer of 2026-10-26: the seat's
    // knowledge, never ground truth), so the hunt goes on to the sighting.
    if let Some(here) = world.asset_target(asset)
        && world.party_sees(party, here)
    {
        let here = here.at;
        return alive(world, asset).then_some((here, true));
    }
    let looks = holders_of(world, party).filter_map(|holder| sighting_of(world, holder, asset));
    // Of two looks of one tick, the lowest row's.
    let latest = looks.reduce(|best, look| if look.1 > best.1 { look } else { best });
    let (at, seen) = latest?;
    fresh(world, seen).then_some((at, false))
}

/// The weak point of the enemy beacon `beacon` (decision 14): its seat's
/// lowest-HP finished structure inside its sphere that the force homed to
/// `home` sees (M7's `sense1a`, the party's eyes), ties nearest the beacon
/// then lowest id, else the beacon.
fn weak_point(world: &World, party: Party, beacon: BeaconId) -> Option<u32> {
    let centre = crate::defend::live_beacon_at(world, beacon)?;
    let owner = world
        .beacons()
        .seats()
        .get(world.beacons().row_of(beacon).ok()?.index())
        .copied()?;
    let limit = Sq::of_radius(world.sphere_radius_of(beacon));
    let structures = world.structures();
    let rows = structures
        .seats()
        .iter()
        .zip(structures.hit_points())
        .zip(structures.building())
        .zip(structures.positions())
        .zip(Row::all());
    let mut best: Option<(i32, Sq, u32)> = None;
    for ((((by, hp), building), at), row) in rows {
        if *by != owner
            || !hp.is_alive()
            || *building
            || Sq::between(*at, centre) > limit
            || !world
                .structure_target(row.index())
                .is_some_and(|target| world.party_sees(party, target))
        {
            continue;
        }
        let Some(asset) = structures
            .id_of(row)
            .and_then(|id| AssetId::of_structure(id).ok())
        else {
            continue;
        };
        let key = (hp.raw(), Sq::between(*at, centre), asset.raw());
        if best.is_none_or(|held| key < held) {
            best = Some(key);
        }
    }
    match best {
        Some((_, _, asset)) => Some(asset),
        None => AssetId::of_beacon(beacon).ok().map(AssetId::raw),
    }
}

/// Whether an asset the force goes after is alive.
fn alive(world: &World, asset: u32) -> bool {
    if asset == NO_TARGET {
        return false;
    }
    let id = AssetId::new(asset);
    match id.tag() {
        AssetId::TAG_BEACON => {
            crate::defend::live_beacon_at(world, BeaconId::new(id.index())).is_some()
        }
        AssetId::TAG_UNIT => world
            .units()
            .row_of(UnitId::new(id.index()))
            .ok()
            .and_then(|row| world.units().hit_points().get(row.index()).copied())
            .is_some_and(Hp::is_alive),
        AssetId::TAG_STRUCTURE => world
            .structures()
            .row_of(StructureId::new(id.index()))
            .ok()
            .and_then(|row| world.structures().hit_points().get(row.index()).copied())
            .is_some_and(Hp::is_alive),
        _ => false,
    }
}

/// Where a live asset stands.
fn asset_at(world: &World, asset: u32) -> Option<[Fx; 3]> {
    if asset == NO_TARGET {
        return None;
    }
    let id = AssetId::new(asset);
    match id.tag() {
        AssetId::TAG_BEACON => crate::defend::live_beacon_at(world, BeaconId::new(id.index())),
        AssetId::TAG_UNIT => {
            let row = world.units().row_of(UnitId::new(id.index())).ok()?.index();
            world.units().positions().get(row).copied()
        }
        AssetId::TAG_STRUCTURE => {
            let row = world
                .structures()
                .row_of(StructureId::new(id.index()))
                .ok()?
                .index();
            world.structures().positions().get(row).copied()
        }
        _ => None,
    }
}

/// End the attack: announce why and apply the after-action. A charge in
/// hand goes with the breach, announced lost ([`drop_breach`]). A force out of
/// touch goes on by the orders it left with ([`AttackRow::orders`]).
fn end(world: &mut World, row: &mut AttackRow, post: &Post, why: Ended) {
    let seat = post.seat;
    row.target = NO_TARGET;
    row.mark = NO_TARGET;
    drop_breach(world, row, seat);
    row.launched_at = NEVER;
    row.phase = match row.force_settings().after_reading() {
        _ if why == Ended::ShutIn => Phase::Returning,
        AfterAction::ReturnHome => Phase::Returning,
        AfterAction::Regroup | AfterAction::Unset => Phase::Gathering,
    };
    if let Ok(subject) = AssetId::of_beacon(row.beacon) {
        world.emit(
            world.tick(),
            Emission::of(EventKind::AttackEnded)
                .seat(seat)
                .subject(subject)
                .at(Position::from_array(row.aim_at))
                .value(i64::from(why.id()))
                .knower(knower_of(world, row.party(), seat)),
        );
    }
}

/// Let the breach go. A charge bought and carried for it ([`ChargeState::Loaded`])
/// goes with it and is announced lost (`charge_lost`), once, with no refund:
/// no charge vanishes unannounced. A charge planted is in the world and fires
/// on its own; one wanted or fired was never in hand.
fn drop_breach(world: &mut World, row: &mut AttackRow, seat: SeatId) {
    let Some(breach) = row.breach.take() else {
        return;
    };
    if breach.charge != ChargeState::Loaded {
        return;
    }
    if let Ok(subject) = AssetId::of_beacon(row.beacon) {
        world.emit(
            world.tick(),
            Emission::of(EventKind::ChargeLost)
                .seat(seat)
                .subject(subject)
                .at(Position::from_array(voxel_centre(breach.plant)))
                .knower(knower_of(world, row.party(), seat)),
        );
    }
}

/// Whether a retreat condition holds for a force of `force` raiders.
fn retreats(world: &World, row: &AttackRow, force: u32) -> bool {
    let settings = row.force_settings();
    let thinned = settings.retreat_pct.is_some_and(|pct| {
        u64::from(force).saturating_mul(100)
            < u64::from(pct).saturating_mul(u64::from(row.launch_force))
    });
    let timed = settings.retreat_ms.is_some_and(|ms| {
        Ms::from_ticks(world.tick().raw().saturating_sub(row.launched_at)).raw() >= ms
    });
    thinned || timed
}

/// The launched force's tick (see the module docs).
fn press(world: &mut World, row: &mut AttackRow, post: &Post) {
    lose_dead_carriers_charge(world, row, post);
    // Off FREE_FIRE the force starts no fight (item 148 (2)), launched or
    // not: a `roe` written on site after the launch stands it down.
    if post.roe != Roe::Free {
        end(world, row, post, Ended::StoodDown);
        return;
    }
    let force = force_of(world, row.party());
    if force == 0 {
        end(world, row, post, Ended::ForceLost);
        return;
    }
    if retreats(world, row, force) {
        end(world, row, post, Ended::Retreat);
        return;
    }
    let lead = lead_of(world, row.party()).and_then(|unit| position_of(world, unit));
    let settings = row.force_settings();
    // A hunt that retargeted to a beacon is a beacon attack from then on.
    let hunting = AssetId::new(row.target).tag() == AssetId::TAG_UNIT;
    let lost = match settings.aim {
        Aim::Commander(_) if hunting => {
            match track_commander(world, row.party(), row.target) {
                Some((at, live)) => {
                    row.aim_at = at;
                    // The force sees the place it was last seen at, and it is
                    // not there: lost. These are the force's own eyes (M7's
                    // `sense1a`; `sensing.md`, section 4), so a quarry that steps
                    // behind a wall is lost only once the force has come to look.
                    !live
                        && world.party_sees(
                            row.party(),
                            Target::unit(world.rules(), UnitKind::Commander, at),
                        )
                }
                None => true,
            }
        }
        Aim::Beacon(_) | Aim::Commander(_) | Aim::NearestKnownBeacon => {
            let target = BeaconId::new(AssetId::new(row.target).index());
            let stands = crate::defend::live_beacon_at(world, target);
            let column = crate::targeting::column_of;
            let party = row.party();
            let sees =
                |world: &World, at| world.party_sees(party, Target::beacon(world.rules(), at));
            // A force sent from its staging point, for want of a look, goes for
            // the Stake once it sees it.
            if let Some(at) = stands
                && column(at) != column(row.aim_at)
                && sees(world, at)
            {
                row.aim_at = at;
            }
            if stands.is_some_and(|at| column(at) == column(row.aim_at)) {
                if let Some(mark) = weak_point(world, row.party(), target) {
                    row.mark = mark;
                }
                false
            } else {
                // Decided on arrival: the force sees the place, and the Stake is
                // not there.
                sees(world, row.aim_at)
            }
        }
        Aim::Voxel(_) => {
            let arrived = lead.is_some_and(|here| {
                crate::programs::within(here, row.aim_at, world.arrive_radius())
            });
            if arrived && !enemy_in_reach(world, post.seat, row.party(), row.aim_at) {
                end(world, row, post, Ended::Arrived);
                return;
            }
            false
        }
        Aim::Unset => true,
    };
    if lost {
        // Each member that sees the Stake's place empty strikes it off (ruled,
        // item 351 (6)), at once, so neither this force's retarget nor a later
        // launch goes back to it, now that a look of a Stake serves at any
        // age (item 356). A commander lost moved, and its look is struck by
        // the general rule alone, once it is a minute old.
        if !hunting {
            strike_the_stake_seen_gone(world, row, post.picture);
        }
        let retarget = match settings.retarget_reading() {
            Retarget::NearestKnown => nearest_known_beacon(
                world,
                (post, row.party()),
                Known::Force,
                Some(row.target),
                // E7: rule: a force with nobody left was found lost above, so
                // its lead stands somewhere
                lead.unwrap_or(row.aim_at),
            ),
            Retarget::None | Retarget::Unset => None,
        };
        let Some((target, at)) = retarget else {
            end(world, row, post, Ended::TargetGone);
            return;
        };
        row.target = target;
        row.aim_at = at;
        drop_breach(world, row, post.seat);
        if let Some(mark) = weak_point(
            world,
            row.party(),
            BeaconId::new(AssetId::new(target).index()),
        ) {
            row.mark = mark;
        }
    }
    let destination = destination_of(world, row);
    let carrier = carrier_of(world, row).and_then(|unit| position_of(world, unit));
    seal_or_breach(world, row, post, carrier.or(lead), destination);
    if row.phase == Phase::Launched && is_shut_in(world, row) {
        end(world, row, post, Ended::ShutIn);
    }
}

/// The raider that carries the breach's charge, while it is in its hands.
fn carrier_of(world: &World, row: &AttackRow) -> Option<u32> {
    let breach = row.breach.filter(|_| row.charge_is(ChargeState::Loaded))?;
    let at = world.units().row_of(UnitId::new(breach.carrier)).ok()?;
    u32::try_from(at.index()).ok()
}

/// Whether the force found no way on: its carrier is shut in
/// ([`crate::pathing::ways::Ways`]), or, with no charge in hand, every one of it.
/// Not while a charge is planted, which is about to open the way.
fn is_shut_in(world: &World, row: &AttackRow) -> bool {
    let shut = |unit: u32| world.ways().shut_since(unit).is_some();
    if row.charge_is(ChargeState::Planted) {
        return false;
    }
    match carrier_of(world, row) {
        Some(carrier) => shut(carrier),
        None => raiders_of(world, row.party()).all(shut),
    }
}

/// Whether the force homed to `home` sees an enemy of `seat`'s, a unit, a
/// structure or a beacon, within a raider's weapon range of `at` (M7's
/// `sense1a`, the party's eyes).
fn enemy_in_reach(world: &World, seat: SeatId, party: Party, at: [Fx; 3]) -> bool {
    let reach = world
        .rules()
        .unit(UnitKind::Raider)
        .weapon
        .map_or(world.arrive_radius(), crate::arms::WeaponRow::range);
    let limit = Sq::of_radius(reach);
    let near = |owner: u8, here: [Fx; 3], hp: Hp, target: Option<Target>| {
        hp.is_alive()
            && crate::defend::enemy(seat, owner)
            && Sq::between(here, at) <= limit
            && target.is_some_and(|target| world.party_sees(party, target))
    };
    let units = world.units();
    let structures = world.structures();
    let beacons = world.beacons();
    units
        .seats()
        .iter()
        .zip(units.positions())
        .zip(units.hit_points())
        .enumerate()
        .any(|(row, ((owner, here), hp))| near(*owner, *here, *hp, world.unit_target(row)))
        || structures
            .seats()
            .iter()
            .zip(structures.positions())
            .zip(structures.hit_points())
            .enumerate()
            .any(|(row, ((owner, here), hp))| near(*owner, *here, *hp, world.structure_target(row)))
        || beacons
            .seats()
            .iter()
            .zip(beacons.positions())
            .zip(beacons.hit_points())
            .enumerate()
            .any(|(row, ((owner, here), hp))| near(*owner, *here, *hp, world.beacon_target(row)))
}

/// Where the launched force walks: the weak point it sees, else its target, at
/// the place it knows it by.
fn destination_of(world: &World, row: &AttackRow) -> [Fx; 3] {
    if row.mark == row.target {
        return row.aim_at;
    }
    // E7: rule: no live weak point this tick is the target's own place
    asset_at(world, row.mark).unwrap_or(row.aim_at)
}

/// The column a point stands on.
fn node_of_point(surface: &Surface, at: [Fx; 3]) -> Option<Node> {
    let [x, y, _] = at;
    surface.node_of(x.floor_voxels(), y.floor_voxels())
}

/// The sealed way, or the breach that opens it (see the module docs), asked of
/// one ground: what the force has learnt laid over its seat's
/// ([`World::lay_the_force`]).
fn seal_or_breach(
    world: &mut World,
    row: &mut AttackRow,
    post: &Post,
    lead: Option<[Fx; 3]>,
    destination: [Fx; 3],
) {
    let (Some(from), Some(to)) = (
        lead.and_then(|at| node_of_point(world.surface(), at)),
        node_of_point(world.surface(), destination),
    ) else {
        return;
    };
    world.lay_the_force(post.seat, row.party(), false);
    ask_the_way(world, row, post, (from, to));
    world.take_up_the_force(post.seat);
}

/// [`seal_or_breach`] from the column `from` to `to`, once the ground is laid.
fn ask_the_way(world: &mut World, row: &mut AttackRow, post: &Post, (from, to): (Node, Node)) {
    let sealed = SealedWay::of(world, post.seat, from, to);
    let Some(breach) = row
        .breach
        .filter(|breach| matches!(breach.charge, ChargeState::Loaded | ChargeState::Planted))
    else {
        row.breach = None;
        if sealed.is_some() {
            find_the_way_closed(world, row, post);
        }
        return;
    };
    if breach.charge == ChargeState::Planted {
        // It is in the world and fires whatever the force does.
        if sealed.is_none() {
            row.breach = None;
        }
        return;
    }
    // The carrier has its order, to blow this wall: it does so while it knows
    // the wall to stand and can come to it.
    if wall_stands(world, (post.seat, row.party()), breach.wall)
        && plant_reached(world, post.seat, from, breach.plant)
    {
        return;
    }
    let Some(way) = sealed else {
        drop_breach(world, row, post.seat);
        return;
    };
    match search_for_a_breach(world, post.seat, way) {
        Ok(found) => {
            row.breach = Some(Breach {
                charge: breach.charge,
                carrier: breach.carrier,
                ..found
            });
        }
        // Every refusal ends the attack, counted under its reason, and the
        // charge is announced lost with it ([`drop_breach`]).
        Err(refused) => {
            world.count_breach_refused(refused);
            find_the_way_closed(world, row, post);
        }
    }
}

/// The force finds its way closed with nothing in hand to open it. Closed as it
/// left, where its Stake may not breach or found nothing to breach, the attack
/// ends sealed at the gate; otherwise the force goes home, to say so and, where a
/// charge would open the way, to fetch one.
fn find_the_way_closed(world: &mut World, row: &mut AttackRow, post: &Post) {
    let out = world.tick().raw().saturating_sub(row.launched_at);
    let hopeless = !row.force_settings().breach || row.refused_at != NEVER;
    let why = if out <= 1 && hopeless {
        Ended::Sealed
    } else {
        Ended::ShutIn
    };
    end(world, row, post, why);
}

/// Whether a walker of the force from `from` reaches the column of `plant`,
/// over the ground laid.
fn plant_reached(world: &World, seat: SeatId, from: Node, plant: [i32; 3]) -> bool {
    world
        .known_ground(seat)
        .zip(world.surface().node_of(plant[0], plant[1]))
        .is_some_and(|(graph, column)| graph.connected(from, column))
}

/// A carrier killed before it plants drops a charge that never fires
/// (decision 9): announced, and no other is bought for a force in the field. Run
/// first in a force's tick, so a carrier that was the last of its force is still
/// announced before the force is found lost.
fn lose_dead_carriers_charge(world: &mut World, row: &mut AttackRow, post: &Post) {
    let carried = row
        .breach
        .is_some_and(|breach| alive(world, breach.carrier_asset()));
    if row.charge_is(ChargeState::Loaded) && !carried {
        drop_breach(world, row, post.seat);
    }
}

impl Breach {
    /// The carrier as an [`AssetId`] raw value, or [`NO_TARGET`].
    #[must_use]
    pub fn carrier_asset(self) -> u32 {
        if self.carrier == NO_CARRIER {
            return NO_TARGET;
        }
        AssetId::of_unit(UnitId::new(self.carrier)).map_or(NO_TARGET, AssetId::raw)
    }
}

/// Whether a wall as high as the voxel `at` still stands in its column, as far
/// as the force of the Stake `beacon`, of `seat`, knows.
fn wall_stands(world: &World, (seat, party): (SeatId, Party), at: [i32; 3]) -> bool {
    let [x, y, z] = at;
    world
        .surface()
        .node_of(x, y)
        .is_some_and(|column| is_wall_to(world.column_to_the_force(seat, party, column), z))
}

/// A raider's tick on a raid, its Attack Stake's or one that goes on without its
/// Stake: `false` for one on none, so its program does what a raider does elsewhere.
pub(crate) fn run_raider(world: &mut World, unit: u32) -> bool {
    let index = crate::math::index::row(unit);
    let Some(party) = world.party_of(index) else {
        return false;
    };
    let Some(row) = world.attack().raid_of(party).copied() else {
        return false;
    };
    let Some(post) = post_of(world, &row) else {
        crate::programs::idle_at_home(world, unit);
        return true;
    };
    let Some(here) = position_of(world, unit) else {
        return true;
    };
    let radius = world.arrive_radius();
    match row.phase {
        Phase::Gathering => {
            // The one that is to carry a charge waits at its Stake for it.
            let waits = row.charge_is(ChargeState::Wanted)
                && in_touch(world, party, post.picture) == Some(unit);
            if waits || crate::programs::within(here, post.staging, radius) {
                world.park_unit(unit);
            } else {
                crate::defend::steer(world, unit, post.staging);
            }
        }
        Phase::Returning => match party {
            Party::Stake(_) | Party::Kept(_) => crate::programs::idle_at_home(world, unit),
            Party::Force(key) => match force::home_of(world, key) {
                Some(place) if !crate::programs::within(here, place, radius) => {
                    crate::defend::steer(world, unit, place);
                }
                _ => world.park_unit(unit),
            },
        },
        Phase::Launched => {
            if let Some(breach) = row.breach
                && carrier_of(world, &row) == Some(unit)
            {
                let plant = voxel_centre([
                    breach.plant[0],
                    breach.plant[1],
                    breach.plant[2].saturating_add(1),
                ]);
                if crate::programs::within(here, plant, radius) {
                    world.park_unit(unit);
                    plant_charge(world, &row, &post, breach);
                } else {
                    crate::defend::steer(world, unit, plant);
                }
                return true;
            }
            let destination = destination_of(world, &row);
            // A raider stops where it can fire: at its target or weak point in
            // range, or, raiding a voxel, at any enemy the force sees in reach.
            let at_target = (row.mark != NO_TARGET || row.target != NO_TARGET)
                && world
                    .rules()
                    .unit(UnitKind::Raider)
                    .weapon
                    .map(crate::arms::WeaponRow::range)
                    .is_some_and(|range| crate::programs::within(here, destination, range));
            let fighting = at_target
                || (matches!(row.force_settings().aim, Aim::Voxel(_))
                    && enemy_in_reach(world, post.seat, row.party(), here));
            // The way past a wall to be blown is closed, so the rest of the force
            // comes to that wall and waits out of the blast.
            let (to, stop) = match row.breach {
                Some(breach) => (
                    voxel_centre(breach.plant),
                    crate::programs::within(here, voxel_centre(breach.wall), clear_of(world)),
                ),
                None => (
                    destination,
                    crate::programs::within(here, destination, radius),
                ),
            };
            if fighting || stop {
                world.park_unit(unit);
            } else {
                crate::defend::steer(world, unit, to);
            }
        }
    }
    true
}

/// How near its breach's wall a raider that carries nothing comes: past the
/// charge's blast by what it may walk on before it stops.
fn clear_of(world: &World) -> Fx {
    let (ball, stop) = (world.rules().attack().charge_ball, world.arrive_radius());
    Fx::from_raw(
        ball.raw()
            .saturating_add(stop.raw())
            .saturating_add(Fx::ONE.raw()),
    )
}

/// Plant a breach's charge where its carrier stands (decision 9).
fn plant_charge(world: &mut World, row: &AttackRow, post: &Post, breach: Breach) {
    let [x, y, _] = breach.wall;
    let fuse = world.rules().attack().charge_fuse.to_ticks_ceil();
    let tick = world.tick();
    // E7: cannot miss: a fuse of at most `i32::MAX` ms after a tick of a segment is far below `u32::MAX` ticks
    let fires_at = tick.raw().saturating_add(fuse);
    // A table at its stated room of charges files nothing: the carrier keeps
    // the charge (still `Loaded`), parked at the wall, and plants on the
    // first tick a charge has fired and freed the room, counted here under
    // its reason meanwhile.
    if let Err(PlantRefused::Full) = world.attack_mut().plant(Charge {
        beacon: row.beacon,
        seat: post.seat,
        centre: [x, y, breach.footing],
        fires_at,
    }) {
        world.count_plant_held();
        return;
    }
    if let Some(slot) = world.attack_mut().raid_mut(row.party())
        && let Some(held) = slot.breach.as_mut()
    {
        held.charge = ChargeState::Planted;
    }
    if let Ok(subject) = AssetId::of_unit(UnitId::new(breach.carrier)) {
        world.emit(
            tick,
            Emission::of(EventKind::ChargePlanted)
                .seat(post.seat)
                .subject(subject)
                .at(Position::from_array(voxel_centre(breach.plant)))
                .value(i64::from(fires_at)),
        );
    }
}

/// Hand a bought charge to its carrier: the lowest-row raider of the beacon's
/// that stands in touch. `false` when the beacon asks for none, or nobody stands
/// there to take it, and then nothing is charged.
pub(crate) fn load_charge(world: &mut World, beacon: BeaconId) -> bool {
    if !wants_charge(world, beacon) {
        return false;
    }
    let Some(carrier) = world
        .picture_of_beacon(beacon)
        .and_then(|picture| in_touch(world, Party::Stake(beacon), picture))
        .and_then(|unit| Row::of_index(crate::math::index::row(unit)))
        .and_then(|at| world.units().id_of(at))
    else {
        return false;
    };
    let Some(row) = world.attack_mut().row_mut(beacon) else {
        return false;
    };
    let Some(breach) = row.breach.as_mut() else {
        return false;
    };
    breach.charge = ChargeState::Loaded;
    breach.carrier = carrier.raw();
    true
}

/// Whether the beacon wants a charge bought for a raid that gathers: the Attack
/// mandate's request. None is ever bought for one in the field.
#[must_use]
pub(crate) fn wants_charge(world: &World, beacon: BeaconId) -> bool {
    world
        .attack()
        .row_of(beacon)
        .is_some_and(|row| row.phase == Phase::Gathering && row.charge_is(ChargeState::Wanted))
}

/// The wall a gun homed to `home` at `from` with `range` is asked to shell
/// (decision 41; decisions-log item 302 (3)): the one the Attack writ `home`
/// itself holds has it shell ([`AttackRow::shelling`]), while that lies in range
/// and the Stake's group knows it to stand, in sight or not. Asked of a gun whose
/// shell has a blast, which is working and not stood down while there is one
/// ([`crate::power`]'s draw).
#[must_use]
pub(crate) fn breach_aim(
    world: &World,
    home: BeaconId,
    from: [Fx; 3],
    range: Fx,
) -> Option<[Fx; 3]> {
    let row = world.attack().row_of(home)?;
    let wall = row.shelling?;
    let aim = voxel_centre(wall);
    if Sq::between(from, aim) > Sq::of_radius(range) {
        return None;
    }
    let post = post_of(world, row)?;
    stands_to(world, &post, wall).then_some(aim)
}

/// The target a raider of `party` fires at first, when it is
/// in `range` of where its `eyes` stand and they see it (M7's `sense1a`: its
/// own eyes, `sensing.md`, section 4): a hunted commander, else the weak point
/// (decision 14). The combat phase's first choice for an Attack raider.
#[must_use]
pub(crate) fn raid_target(
    world: &World,
    party: Party,
    eyes: &crate::sight::Sensor,
    range: Fx,
) -> Option<(AssetId, [Fx; 3])> {
    let row = world.attack().raid_of(party)?;
    if row.phase != Phase::Launched {
        return None;
    }
    for asset in [row.target, row.mark] {
        if !alive(world, asset) {
            continue;
        }
        let Some(target) = world.asset_target(asset) else {
            continue;
        };
        let at = target.at;
        if crate::programs::within(eyes.centre, at, range) && world.sensor_sees(eyes, target) {
            return Some((AssetId::new(asset), at));
        }
    }
    None
}

/// Why a breach search gave no breach, counted under [`AttackCounts`] (E4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BreachRefused {
    /// It spent [`BREACH_EXPANSIONS`] without reaching the goal.
    Exhausted,
    /// No way that crosses a wall reaches the goal.
    NoWay,
}

/// A way the oracle calls sealed over the ground a seat knows, a force's laid on
/// it while one asks: what a breach is searched for. Only [`SealedWay::of`]
/// makes one, so the breach search is never asked of an open way, and it has no
/// "open" answer to give.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SealedWay {
    start: Node,
    goal: Node,
}

impl SealedWay {
    /// The way from `start` to `goal`, when the oracle calls it sealed;
    /// `None` when a walker of `seat` from `start` reaches `goal`.
    #[must_use]
    pub fn of(world: &World, seat: SeatId, start: Node, goal: Node) -> Option<SealedWay> {
        let known = world.known_ground(seat)?;
        (!known.connected(start, goal)).then_some(SealedWay { start, goal })
    }
}

/// The breach search's own buffers, per search state: two states a column, a
/// walker on it before any wall is crossed and after (`node * 2 + crossed`);
/// each with its mark (the search that reached it, shifted left, and whether
/// that search closed it in the low bit), its cost and the state it was
/// reached from: 12 bytes a state, 24 a column. Reserved once with the world,
/// so a search allocates nothing.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BreachScratch {
    epoch: u32,
    mark: Vec<u32>,
    g: Vec<i32>,
    came: Vec<u32>,
    heap: crate::pathing::search::Heap,
    /// The states the last search expanded ([`BreachScratch::expansions`]).
    expansions: u32,
}

impl BreachScratch {
    /// Buffers for a graph of `nodes` columns: two states each.
    #[must_use]
    pub fn new(nodes: u32) -> BreachScratch {
        // E7: rule: a capacity; a map's columns are far below half of `usize`
        let n = crate::math::index::row(nodes).saturating_mul(2);
        BreachScratch {
            epoch: 0,
            mark: vec![0; n],
            g: vec![0; n],
            came: vec![0; n],
            heap: crate::pathing::search::Heap::with_capacity(BREACH_HEAP),
            expansions: 0,
        }
    }

    /// The states the last search expanded: what [`BREACH_EXPANSIONS`]
    /// bounds, so a search that answers [`BreachRefused::Exhausted`] by the
    /// bound reads one past it. A measurement for the bench's breach figures
    /// (S3's `cert3`); nothing in the sim reads it.
    #[must_use]
    pub const fn expansions(&self) -> u32 {
        self.expansions
    }

    fn begin(&mut self) {
        self.expansions = 0;
        // The epoch lives in the mark's upper 31 bits: past them, every mark
        // is cleared and the count starts again.
        if self.epoch >= u32::MAX >> 1 {
            self.mark.fill(0);
            self.epoch = 0;
        }
        self.epoch = self.epoch.saturating_add(1);
        self.heap.clear();
    }

    /// The mark of a state this search reached and left open.
    const fn open_mark(&self) -> u32 {
        self.epoch << 1
    }

    /// The mark of a state this search closed.
    const fn closed_mark(&self) -> u32 {
        (self.epoch << 1) | 1
    }

    fn slot(state: u32) -> Option<usize> {
        usize::try_from(state).ok()
    }

    fn seen(&self, state: u32) -> bool {
        Self::slot(state)
            .and_then(|at| self.mark.get(at).copied())
            .is_some_and(|mark| mark >> 1 == self.epoch)
    }

    fn is_closed(&self, state: u32) -> bool {
        Self::slot(state)
            .and_then(|at| self.mark.get(at).copied())
            .is_some_and(|mark| mark == self.closed_mark())
    }

    fn close(&mut self, state: u32) {
        let closed = self.closed_mark();
        if let Some(slot) = Self::slot(state).and_then(|at| self.mark.get_mut(at)) {
            *slot = closed;
        }
    }

    fn cost(&self, state: u32) -> Option<i32> {
        if !self.seen(state) {
            return None;
        }
        Self::slot(state).and_then(|at| self.g.get(at).copied())
    }

    fn reach(&mut self, state: u32, cost: i32, from: u32) {
        let Some(at) = Self::slot(state) else {
            return;
        };
        let open = self.open_mark();
        if let Some(slot) = self.mark.get_mut(at) {
            *slot = open;
        }
        if let Some(slot) = self.g.get_mut(at) {
            *slot = cost;
        }
        if let Some(slot) = self.came.get_mut(at) {
            *slot = from;
        }
    }

    /// The state `state` was reached from, when this search reached it.
    fn came_from(&self, state: u32) -> Option<u32> {
        if !self.seen(state) {
            return None;
        }
        Self::slot(state).and_then(|at| self.came.get(at).copied())
    }
}

/// A search state: column `node`, before any wall is crossed or after.
fn state_of(node: Node, crossed: bool) -> Option<u32> {
    node.checked_mul(2)?.checked_add(u32::from(crossed))
}

/// A search state's column, and whether a wall is crossed in it.
const fn column_of(state: u32) -> (Node, bool) {
    (state >> 1, state & 1 == 1)
}

/// A column as the breach search reads it, over the ground laid: the top a
/// walker stands on there, and, for a breachable wall column, its footing. A
/// wall column of another seat, or a neutral one, stands on its footing; the
/// seat's own wall is no breach (spec section 9's friendly-fire avoidance) and
/// stands on its top.
fn breach_column(world: &World, seat: SeatId, node: Node) -> Option<(i32, Option<i32>)> {
    let surface = world.known_ground(seat)?.surface;
    if !surface.walkable(node) {
        return None;
    }
    let column = world.force_column(seat, node);
    let top = i32::from(column.top);
    let (x, y) = surface.coord_of(node);
    let own = |builder: SeatId| builder == seat && world.wall_is_held(builder, [x, y, top]);
    match Material::from_raw(column.material).wall_of() {
        Some((builder, _)) if !own(builder) => {
            let footing = i32::from(column.footing);
            (footing >= 0).then_some((footing, Some(footing)))
        }
        Some(_) | None => Some((top, None)),
    }
}

/// The breach search (E23's second cost mode): A\* over the 2.5D graph from a
/// way's start to its goal, in two layers.
///
/// * **Before a wall is crossed**, the moves are a walker's, exactly
///   ([`Surface::neighbour`]): along and down enemy wall tops included.
/// * **The crossing** is one step from a column a walker stands on that is no
///   breachable wall onto a breachable wall column read at its footing, by the
///   surface's own step rule ([`Surface::step_over`]; a diagonal's sides are
///   read where a walker stands, so a wall side closes it). It names the
///   breach: that wall column, and the column stepped from as the plant, a
///   column a walker from the start reaches by construction. It costs
///   [`BREACH_COLUMN_COST`] on top of the step.
/// * **After it**, the moves are the step rule with every breachable wall
///   column at its footing, each costing [`BREACH_COLUMN_COST`] more.
///
/// The goal is taken only after a crossing. The way is a [`SealedWay`], which
/// a walker from the start never reaches the goal of, so every way the search
/// finds crosses a wall, and a lead with no walker way to a column it could
/// plant from has none (`NoWay`).
///
/// Bounded by [`BREACH_EXPANSIONS`] closed states, and ordered `(f, h,
/// state)` as every search here is (item 62), the layer inside the state, so
/// the answer is a function of the world.
///
/// # Errors
///
/// [`BreachRefused`], naming why there is no breach.
pub fn breach_search(
    world: &World,
    scratch: &mut BreachScratch,
    seat: SeatId,
    way: SealedWay,
) -> Result<Breach, BreachRefused> {
    use crate::pathing::search::Item;
    let Some(Graph { surface, .. }) = world.known_ground(seat) else {
        return Err(BreachRefused::NoWay);
    };
    let after = |node: Node| breach_column(world, seat, node).map(|(z, _)| z);
    let wall_at = |node: Node| breach_column(world, seat, node).and_then(|(_, footing)| footing);
    scratch.begin();
    let (Some(start), Some(goal)) = (state_of(way.start, false), state_of(way.goal, true)) else {
        return Err(BreachRefused::NoWay);
    };
    scratch.reach(start, 0, start);
    let h0 = remaining(surface, start, way.goal);
    scratch.heap.push(Item {
        f: h0,
        h: h0,
        n: start,
    });
    let mut found = false;
    while let Some(item) = scratch.heap.pop() {
        if scratch.is_closed(item.n) {
            continue;
        }
        scratch.close(item.n);
        if item.n == goal {
            found = true;
            break;
        }
        scratch.expansions = scratch.expansions.saturating_add(1);
        if scratch.expansions > BREACH_EXPANSIONS {
            return Err(BreachRefused::Exhausted);
        }
        // E7: cannot miss: a popped state was reached when it was pushed
        let Some(here) = scratch.cost(item.n) else {
            continue;
        };
        let (node, crossed) = column_of(item.n);
        // Each move out of this state: the next state, and what it costs.
        let mut moves: Moves = [[None; 2]; 8];
        for (k, slot) in moves.iter_mut().enumerate() {
            let pair = if crossed {
                [
                    surface.step_over(node, k, after).and_then(|(next, step)| {
                        let demolish = if wall_at(next).is_some() {
                            BREACH_COLUMN_COST
                        } else {
                            0
                        };
                        Some((state_of(next, true)?, step.checked_add(demolish)?))
                    }),
                    None,
                ]
            } else {
                let walk = surface
                    .neighbour(node, k)
                    .and_then(|(next, step)| Some((state_of(next, false)?, step)));
                // The crossing: from a column a walker stands on that is no
                // breachable wall, onto one read at its footing.
                let cross = if wall_at(node).is_none() {
                    let height = |column: Node| {
                        if column == node {
                            surface.standing(column)
                        } else {
                            wall_at(column)
                        }
                    };
                    surface.step_over(node, k, height).and_then(|(next, step)| {
                        Some((state_of(next, true)?, step.checked_add(BREACH_COLUMN_COST)?))
                    })
                } else {
                    None
                };
                [walk, cross]
            };
            *slot = pair;
        }
        for (next, step) in moves.into_iter().flatten().flatten() {
            if scratch.is_closed(next) {
                continue;
            }
            let Some(cost) = here.checked_add(step) else {
                continue;
            };
            if scratch.cost(next).is_some_and(|held| held <= cost) {
                continue;
            }
            if scratch.heap.len() >= BREACH_HEAP {
                return Err(BreachRefused::Exhausted);
            }
            scratch.reach(next, cost, item.n);
            let h = remaining(surface, next, way.goal);
            scratch.heap.push(Item {
                f: cost.saturating_add(h),
                h,
                n: next,
            });
        }
    }
    if !found {
        return Err(BreachRefused::NoWay);
    }
    // E7: cannot miss: the goal's state is crossed, a crossed state is reached only from a crossed state or by the one crossing from an uncrossed state, and every reached state holds the state it was reached from
    crossing_of(world, scratch, seat, goal).ok_or(BreachRefused::NoWay)
}

/// The search's heuristic for `state`: the octile distance from its column to
/// the goal, and, before a wall is crossed, the crossing's
/// [`BREACH_COLUMN_COST`], which every way to the goal still pays. It never
/// overestimates (a way from an uncrossed state crosses once at least) and is
/// consistent (the crossing step costs that much more than the drop it makes),
/// so the answer is unchanged, and the uncrossed states within that cost of
/// the best way are no longer all expanded.
fn remaining(surface: &Surface, state: u32, goal: Node) -> i32 {
    let (node, crossed) = column_of(state);
    let octile = surface.heuristic(node, goal);
    if crossed {
        octile
    } else {
        octile.saturating_add(BREACH_COLUMN_COST)
    }
}

/// The breach a found way makes: walking its states back from `goal` to the
/// crossing, the step from the last state before any wall to the first after.
fn crossing_of(world: &World, scratch: &BreachScratch, seat: SeatId, goal: u32) -> Option<Breach> {
    let surface = world.known_ground(seat)?.surface;
    let mut current = goal;
    let mut guard: usize = 0;
    while guard <= scratch.came.len() {
        guard = guard.saturating_add(1);
        let previous = scratch.came_from(current)?;
        let (wall, crossed) = column_of(current);
        let (plant, before) = column_of(previous);
        if crossed && !before {
            let footing = breach_column(world, seat, wall).and_then(|(_, footing)| footing)?;
            let (x, y) = surface.coord_of(wall);
            let (px, py) = surface.coord_of(plant);
            return Some(Breach {
                wall: [x, y, surface.top(wall)],
                plant: [px, py, surface.standing(plant)?],
                footing,
                charge: ChargeState::Wanted,
                carrier: NO_CARRIER,
            });
        }
        current = previous;
    }
    None
}

/// The Attack table as a snapshot carries it (S2's `atk`, snapshot version
/// 14): flat columns, one entry per row, avoid area or charge, every
/// optional field behind a bit of `flags` and written as zero while unset.
#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct AttackColumns {
    /// Each Attack beacon, a [`BeaconId`] raw value, ascending.
    pub beacon: Vec<u32>,
    /// Each target's [`Aim::tag`].
    pub aim: Vec<u8>,
    /// Each target's beacon raw value, or its named seat; zero otherwise.
    pub aim_value: Vec<u32>,
    /// Each voxel target's three axes; zeroes otherwise.
    pub aim_voxel: Vec<i32>,
    /// Each retarget rule's [`Retarget::id`].
    pub retarget: Vec<u8>,
    /// Each after-action's [`AfterAction::id`].
    pub after: Vec<u8>,
    /// Each row's presence bits: 1 staging, 2 force size, 4 launch time, 8
    /// retreat percentage, 16 retreat time, 32 `breach_allowed`, 64 a breach
    /// in hand.
    pub flags: Vec<u8>,
    /// Each staging point's three axes.
    pub staging: Vec<i32>,
    /// Each launch force size.
    pub force_size: Vec<u32>,
    /// Each launch segment time.
    pub launch_ms: Vec<i32>,
    /// Each retreat percentage.
    pub retreat_pct: Vec<u8>,
    /// Each retreat time.
    pub retreat_ms: Vec<i32>,
    /// Each `waves`.
    pub waves: Vec<u32>,
    /// Each force's [`Phase::id`].
    pub phase: Vec<u8>,
    /// Each target asset.
    pub target: Vec<u32>,
    /// Each weak point.
    pub mark: Vec<u32>,
    /// Each aim point's three raw Q16.16 axes.
    pub aim_at: Vec<i32>,
    /// Each launch tick.
    pub launched_at: Vec<u32>,
    /// Each launch force.
    pub launch_force: Vec<u32>,
    /// Each launch count this segment.
    pub waves_used: Vec<u32>,
    /// Each segment those launches counted in.
    pub wave_segment: Vec<u32>,
    /// Each breach's wall voxel, plant voxel and footing: seven axes a row.
    pub breach: Vec<i32>,
    /// Each breach's [`ChargeState::id`].
    pub charge: Vec<u8>,
    /// Each breach's carrier.
    pub carrier: Vec<u32>,
    /// The avoid list's beacon, per entry.
    pub avoid_by: Vec<u32>,
    /// The avoid list's box, four axes an entry: min `x`, `y`, max `x`, `y`.
    pub avoid_box: Vec<i32>,
    /// Each planted charge's beacon.
    pub charge_beacon: Vec<u32>,
    /// Each planted charge's seat.
    pub charge_seat: Vec<u8>,
    /// Each planted charge's centre, three axes.
    pub charge_at: Vec<i32>,
    /// Each planted charge's firing tick.
    pub charge_fires: Vec<u32>,
}

/// The presence bits of [`AttackColumns::flags`].
const HAS_STAGING: u8 = 1;
const HAS_FORCE: u8 = 2;
const HAS_LAUNCH_MS: u8 = 4;
const HAS_RETREAT_PCT: u8 = 8;
const HAS_RETREAT_MS: u8 = 16;
const BREACH_ALLOWED: u8 = 32;
const HAS_BREACH: u8 = 64;

impl AttackColumns {
    /// The columns of `table`.
    #[must_use]
    pub fn of(table: &AttackTable) -> AttackColumns {
        let mut out = AttackColumns::of_rows(table.rows());
        out.list_areas(table.avoid());
        for charge in table.charges() {
            out.charge_beacon.push(charge.beacon.raw());
            out.charge_seat.push(charge.seat.raw());
            out.charge_at.extend(charge.centre);
            out.charge_fires.push(charge.fires_at);
        }
        out
    }

    /// Add `areas`, in their order.
    fn list_areas(&mut self, areas: &[(BeaconId, ColumnBox)]) {
        for (by, area) in areas {
            self.avoid_by.push(by.raw());
            let [lx, ly] = area.min_column();
            let [hx, hy] = area.max_column();
            self.avoid_box.extend([lx, ly, hx, hy].map(i32::from));
        }
    }

    /// The columns of `rows`, with no avoid area and no charge.
    fn of_rows<'a>(rows: impl IntoIterator<Item = &'a AttackRow>) -> AttackColumns {
        let mut out = AttackColumns::default();
        for row in rows {
            let settings = row.settings;
            out.beacon.push(row.beacon.raw());
            out.aim.push(settings.aim.tag());
            let (value, voxel) = match settings.aim {
                Aim::Unset | Aim::Commander(None) | Aim::NearestKnownBeacon => (0, [0; 3]),
                Aim::Beacon(beacon) => (beacon.raw(), [0; 3]),
                Aim::Voxel(at) => (0, widen(at)),
                Aim::Commander(Some(seat)) => (u32::from(seat), [0; 3]),
            };
            out.aim_value.push(value);
            out.aim_voxel.extend(voxel);
            out.retarget.push(settings.retarget.id());
            out.after.push(settings.after.id());
            let mut flags = 0_u8;
            let bit = |present: bool, flag: u8| if present { flag } else { 0 };
            flags |= bit(settings.staging.is_some(), HAS_STAGING);
            flags |= bit(settings.force_size.is_some(), HAS_FORCE);
            flags |= bit(settings.launch_ms.is_some(), HAS_LAUNCH_MS);
            flags |= bit(settings.retreat_pct.is_some(), HAS_RETREAT_PCT);
            flags |= bit(settings.retreat_ms.is_some(), HAS_RETREAT_MS);
            flags |= bit(settings.breach, BREACH_ALLOWED);
            flags |= bit(row.breach.is_some(), HAS_BREACH);
            out.flags.push(flags);
            out.staging.extend(settings.staging.map_or([0; 3], widen));
            out.force_size.push(settings.force_size.unwrap_or(0));
            out.launch_ms.push(settings.launch_ms.unwrap_or(0));
            out.retreat_pct.push(settings.retreat_pct.unwrap_or(0));
            out.retreat_ms.push(settings.retreat_ms.unwrap_or(0));
            out.waves.push(settings.waves);
            out.phase.push(row.phase.id());
            out.target.push(row.target);
            out.mark.push(row.mark);
            out.aim_at.extend(row.aim_at.map(Fx::raw));
            out.launched_at.push(row.launched_at);
            out.launch_force.push(row.launch_force);
            out.waves_used.push(row.waves_used);
            out.wave_segment.push(row.wave_segment);
            let (axes, charge, carrier) = row.breach.map_or(([0; 7], 0, 0), |breach| {
                let [wx, wy, wz] = breach.wall;
                let [px, py, pz] = breach.plant;
                (
                    [wx, wy, wz, px, py, pz, breach.footing],
                    breach.charge.id(),
                    breach.carrier,
                )
            });
            out.breach.extend(axes);
            out.charge.push(charge);
            out.carrier.push(carrier);
        }
        out
    }

    /// The table these columns describe, checked before anything is written:
    /// the columns are one length a row (three, four or seven axes where a
    /// row carries a point), every row names a live beacon on the Attack
    /// writ, ascending, and every live Attack beacon holds one; every byte is
    /// one this build names, an unset field is written as zero, a voxel is a
    /// coordinate, a percentage is 1 to 100, an avoid area is the right way
    /// out and belongs to a row, and a charge names a seat of the file.
    /// `live_on` answers whether a beacon raw value names a live beacon on
    /// the Attack writ, and `attack_beacons` every such beacon, ascending.
    ///
    /// # Errors
    ///
    /// `Err(column)`, naming the column a check refuses.
    pub fn restore(
        &self,
        live_on: impl Fn(u32) -> bool,
        attack_beacons: &[u32],
        seats: usize,
    ) -> Result<AttackTable, &'static str> {
        let n = self.beacon.len();
        let rows = self.checked_rows(&live_on)?;
        let listed: Vec<u32> = rows.iter().map(|row| row.beacon.raw()).collect();
        if listed != attack_beacons {
            return Err("attack_beacon");
        }
        let avoid = self.avoid_list()?;
        let charges = self.charge_list(seats)?;
        let mut table = AttackTable::with_room(u32::try_from(n).map_err(|_| "attack_beacon")?);
        if !table.restore(rows, avoid, charges) {
            return Err("attack_beacon");
        }
        Ok(table)
    }

    /// Every row, each checked, once the columns are one length a row.
    /// Whether any column of a planted charge holds a row.
    fn holds_a_charge(&self) -> bool {
        !self.charge_beacon.is_empty()
            || !self.charge_seat.is_empty()
            || !self.charge_at.is_empty()
            || !self.charge_fires.is_empty()
    }

    fn checked_rows(&self, live_on: &impl Fn(u32) -> bool) -> Result<Vec<AttackRow>, &'static str> {
        let n = self.beacon.len();
        let ragged = [
            (self.aim.len(), 1, "attack_aim"),
            (self.aim_value.len(), 1, "attack_aim_value"),
            (self.aim_voxel.len(), 3, "attack_aim_voxel"),
            (self.retarget.len(), 1, "attack_retarget"),
            (self.after.len(), 1, "attack_after"),
            (self.flags.len(), 1, "attack_flags"),
            (self.staging.len(), 3, "attack_staging"),
            (self.force_size.len(), 1, "attack_force_size"),
            (self.launch_ms.len(), 1, "attack_launch_ms"),
            (self.retreat_pct.len(), 1, "attack_retreat_pct"),
            (self.retreat_ms.len(), 1, "attack_retreat_ms"),
            (self.waves.len(), 1, "attack_waves"),
            (self.phase.len(), 1, "attack_phase"),
            (self.target.len(), 1, "attack_target"),
            (self.mark.len(), 1, "attack_mark"),
            (self.aim_at.len(), 3, "attack_aim_at"),
            (self.launched_at.len(), 1, "attack_launched_at"),
            (self.launch_force.len(), 1, "attack_launch_force"),
            (self.waves_used.len(), 1, "attack_waves_used"),
            (self.wave_segment.len(), 1, "attack_wave_segment"),
            (self.breach.len(), 7, "attack_breach"),
            (self.charge.len(), 1, "attack_charge"),
            (self.carrier.len(), 1, "attack_carrier"),
        ];
        for (len, per, column) in ragged {
            if Some(len) != n.checked_mul(per) {
                return Err(column);
            }
        }
        (0..n).map(|at| self.row(at, live_on)).collect()
    }

    /// Row `at`, checked.
    #[allow(
        clippy::too_many_lines,
        reason = "one check per column of the row, in declared order, so a reader can hold the restore against `AttackColumns::of` line by line"
    )]
    fn row(&self, at: usize, live_on: &impl Fn(u32) -> bool) -> Result<AttackRow, &'static str> {
        let one = |column: &[u8], name: &'static str| column.get(at).copied().ok_or(name);
        let word = |column: &[u32], name: &'static str| column.get(at).copied().ok_or(name);
        let signed = |column: &[i32], name: &'static str| column.get(at).copied().ok_or(name);
        let axes =
            |column: &[i32], per: usize, name: &'static str| -> Result<Vec<i32>, &'static str> {
                let start = at.checked_mul(per).ok_or(name)?;
                let end = start.checked_add(per).ok_or(name)?;
                column.get(start..end).map(<[i32]>::to_vec).ok_or(name)
            };
        let voxel = |values: &[i32], name: &'static str| -> Result<[i16; 3], &'static str> {
            let mut out = [0_i16; 3];
            for (slot, value) in out.iter_mut().zip(values) {
                *slot = i16::try_from(*value).map_err(|_| name)?;
            }
            Ok(out)
        };
        let beacon = word(&self.beacon, "attack_beacon")?;
        if !live_on(beacon) {
            return Err("attack_beacon");
        }
        let flags = one(&self.flags, "attack_flags")?;
        if flags
            & !(HAS_STAGING
                | HAS_FORCE
                | HAS_LAUNCH_MS
                | HAS_RETREAT_PCT
                | HAS_RETREAT_MS
                | BREACH_ALLOWED
                | HAS_BREACH)
            != 0
        {
            return Err("attack_flags");
        }
        let value = word(&self.aim_value, "attack_aim_value")?;
        let aim_voxel = axes(&self.aim_voxel, 3, "attack_aim_voxel")?;
        let zero_voxel = aim_voxel.iter().all(|axis| *axis == 0);
        let aim = match one(&self.aim, "attack_aim")? {
            0 if value == 0 && zero_voxel => Aim::Unset,
            1 if zero_voxel => Aim::Beacon(BeaconId::new(value)),
            2 if value == 0 => Aim::Voxel(voxel(&aim_voxel, "attack_aim_voxel")?),
            3 if value == 0 && zero_voxel => Aim::Commander(None),
            4 if zero_voxel => {
                Aim::Commander(Some(u8::try_from(value).map_err(|_| "attack_aim_value")?))
            }
            5 if value == 0 && zero_voxel => Aim::NearestKnownBeacon,
            _ => return Err("attack_aim"),
        };
        // An unset optional is written as zero: anything else is an edited
        // file.
        let optional =
            |present: bool, zero: bool, name: &'static str| -> Result<bool, &'static str> {
                if !present && !zero {
                    return Err(name);
                }
                Ok(present)
            };
        let staging_axes = axes(&self.staging, 3, "attack_staging")?;
        let staging = if optional(
            flags & HAS_STAGING != 0,
            staging_axes.iter().all(|axis| *axis == 0),
            "attack_staging",
        )? {
            Some(voxel(&staging_axes, "attack_staging")?)
        } else {
            None
        };
        let force = word(&self.force_size, "attack_force_size")?;
        let force_size =
            optional(flags & HAS_FORCE != 0, force == 0, "attack_force_size")?.then_some(force);
        let launch = signed(&self.launch_ms, "attack_launch_ms")?;
        let launch_ms = optional(flags & HAS_LAUNCH_MS != 0, launch == 0, "attack_launch_ms")?
            .then_some(launch);
        if launch_ms.is_some_and(|ms| ms < 0) {
            return Err("attack_launch_ms");
        }
        let pct = one(&self.retreat_pct, "attack_retreat_pct")?;
        let retreat_pct =
            optional(flags & HAS_RETREAT_PCT != 0, pct == 0, "attack_retreat_pct")?.then_some(pct);
        if retreat_pct.is_some_and(|pct| !(1..=100).contains(&pct)) {
            return Err("attack_retreat_pct");
        }
        let after_ms = signed(&self.retreat_ms, "attack_retreat_ms")?;
        let retreat_ms = optional(
            flags & HAS_RETREAT_MS != 0,
            after_ms == 0,
            "attack_retreat_ms",
        )?
        .then_some(after_ms);
        if retreat_ms.is_some_and(|ms| ms < 0) {
            return Err("attack_retreat_ms");
        }
        let settings = AttackSettings {
            aim,
            retarget: Retarget::from_id(one(&self.retarget, "attack_retarget")?)
                .ok_or("attack_retarget")?,
            staging,
            force_size,
            launch_ms,
            retreat_pct,
            retreat_ms,
            after: AfterAction::from_id(one(&self.after, "attack_after")?).ok_or("attack_after")?,
            breach: flags & BREACH_ALLOWED != 0,
            waves: word(&self.waves, "attack_waves")?,
        };
        let aim_at_axes = axes(&self.aim_at, 3, "attack_aim_at")?;
        let mut aim_at = [Fx::from_raw(0); 3];
        for (slot, value) in aim_at.iter_mut().zip(&aim_at_axes) {
            *slot = Fx::from_raw(*value);
        }
        let breach_axes = axes(&self.breach, 7, "attack_breach")?;
        let charge = one(&self.charge, "attack_charge")?;
        let carrier = word(&self.carrier, "attack_carrier")?;
        let breach = if flags & HAS_BREACH != 0 {
            let [wx, wy, wz, px, py, pz, footing] =
                <[i32; 7]>::try_from(breach_axes.as_slice()).map_err(|_| "attack_breach")?;
            let charge = ChargeState::from_id(charge).ok_or("attack_charge")?;
            if charge == ChargeState::Loaded && carrier == NO_CARRIER {
                return Err("attack_carrier");
            }
            Some(Breach {
                wall: [wx, wy, wz],
                plant: [px, py, pz],
                footing,
                charge,
                carrier,
            })
        } else {
            if breach_axes.iter().any(|axis| *axis != 0) || charge != 0 || carrier != 0 {
                return Err("attack_breach");
            }
            None
        };
        let phase = Phase::from_id(one(&self.phase, "attack_phase")?).ok_or("attack_phase")?;
        // A charge is asked for while the force gathers, planted and fired while
        // it is out, and carried in either.
        let kept = breach.is_none_or(|breach| match breach.charge {
            ChargeState::Wanted => phase == Phase::Gathering,
            ChargeState::Loaded => phase != Phase::Returning,
            ChargeState::Planted | ChargeState::None => phase == Phase::Launched,
        });
        if !kept {
            return Err("attack_charge");
        }
        Ok(AttackRow {
            beacon: BeaconId::new(beacon),
            settings,
            phase,
            target: word(&self.target, "attack_target")?,
            mark: word(&self.mark, "attack_mark")?,
            aim_at,
            launched_at: word(&self.launched_at, "attack_launched_at")?,
            launch_force: word(&self.launch_force, "attack_launch_force")?,
            waves_used: word(&self.waves_used, "attack_waves_used")?,
            wave_segment: word(&self.wave_segment, "attack_wave_segment")?,
            breach,
            // What a Stake has yet to hear is laid over it ([`RaidColumns`]).
            believed: phase,
            believed_aim: aim_at,
            ..AttackRow::fresh(BeaconId::new(beacon))
        })
    }

    /// The avoid list, checked: one box of four axes per entry, each the
    /// right way out.
    fn avoid_list(&self) -> Result<Vec<(BeaconId, ColumnBox)>, &'static str> {
        if Some(self.avoid_box.len()) != self.avoid_by.len().checked_mul(4) {
            return Err("attack_avoid_box");
        }
        let mut out = Vec::with_capacity(self.avoid_by.len());
        for (by, axes) in self.avoid_by.iter().zip(self.avoid_box.as_chunks::<4>().0) {
            let mut values = [0_i16; 4];
            for (slot, value) in values.iter_mut().zip(axes) {
                *slot = i16::try_from(*value).map_err(|_| "attack_avoid_box")?;
            }
            let [lx, ly, hx, hy] = values;
            let area = ColumnBox::new([lx, ly], [hx, hy]).ok_or("attack_avoid_box")?;
            out.push((BeaconId::new(*by), area));
        }
        Ok(out)
    }

    /// The planted charges, checked: one centre of three axes each, and a
    /// seat of the file.
    fn charge_list(&self, seats: usize) -> Result<Vec<Charge>, &'static str> {
        let n = self.charge_beacon.len();
        if self.charge_seat.len() != n
            || self.charge_fires.len() != n
            || Some(self.charge_at.len()) != n.checked_mul(3)
        {
            return Err("attack_charge_at");
        }
        let mut out = Vec::with_capacity(n);
        let rows = self
            .charge_beacon
            .iter()
            .zip(&self.charge_seat)
            .zip(&self.charge_fires)
            .zip(self.charge_at.as_chunks::<3>().0);
        for (((beacon, seat), fires), centre) in rows {
            if usize::from(*seat) >= seats {
                return Err("attack_charge_seat");
            }
            let centre = *centre;
            out.push(Charge {
                beacon: BeaconId::new(*beacon),
                seat: SeatId::new(*seat),
                centre,
                fires_at: *fires,
            });
        }
        Ok(out)
    }
}

/// What the rows of the Attack table hold beside [`AttackColumns`], as a snapshot
/// carries it (snapshot version 34, and version 37 for what M8's `orders1` added):
/// a row each for the beacons that hold any of it, ascending.
#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct RaidColumns {
    /// Each beacon, a [`BeaconId`] raw value.
    pub beacon: Vec<u32>,
    /// Whether the row's mortars have a wall to shell.
    pub shells: Vec<bool>,
    /// That wall's top voxel, three axes a row; zeroes otherwise.
    pub shelling: Vec<i32>,
    /// Each [`AttackRow::refused_at`].
    pub refused_at: Vec<u32>,
    /// The orders kept, a row a beacon that keeps any: its settings, and the rest
    /// of the row as a fresh one's; and the avoid areas its force left with
    /// ([`AttackTable::kept`]).
    pub orders: AttackColumns,
    /// Each of those rows' `roe`.
    pub orders_roe: Vec<u8>,
    /// Each of those rows' `retreat_hp_pct`.
    pub orders_retreat: Vec<u8>,
    /// Each beacon that has yet to hear where its force is, a [`BeaconId`] raw
    /// value, ascending.
    pub belief_beacon: Vec<u32>,
    /// The [`Phase::id`] each of those takes its force to be in
    /// ([`AttackRow::believed`]).
    pub believed: Vec<u8>,
    /// Each beacon that has yet to hear what its force goes after, a [`BeaconId`] raw
    /// value, ascending.
    pub aim_beacon: Vec<u32>,
    /// What each of those takes it to go after ([`AttackRow::believed_aim`]), three
    /// axes a row, raw.
    pub aim: Vec<i32>,
    /// [`AttackTable::unheard`]'s beacons, a row a raider.
    pub unheard_by: Vec<u32>,
    /// Each of those rows' raider, an [`AssetId`] raw value.
    pub unheard: Vec<u32>,
}

impl RaidColumns {
    /// The columns of `table`.
    #[must_use]
    pub fn of(table: &AttackTable) -> RaidColumns {
        let mut out = RaidColumns::default();
        let mut kept = Vec::new();
        for row in table.rows().iter().filter(|row| row.holds_more()) {
            out.beacon.push(row.beacon.raw());
            out.shells.push(row.shelling.is_some());
            out.shelling.extend(row.shelling.unwrap_or_default());
            out.refused_at.push(row.refused_at);
            if let Some(orders) = row.orders {
                kept.push(AttackRow {
                    settings: orders.settings,
                    ..AttackRow::fresh(row.beacon)
                });
                out.orders_roe.push(orders.roe);
                out.orders_retreat.push(orders.retreat_hp_pct);
            }
        }
        out.orders = AttackColumns::of_rows(&kept);
        out.orders.list_areas(table.kept());
        for row in table.rows().iter().filter(|row| row.is_out_of_date()) {
            out.belief_beacon.push(row.beacon.raw());
            out.believed.push(row.believed.id());
        }
        for row in table.rows().iter().filter(|row| row.aims_apart()) {
            out.aim_beacon.push(row.beacon.raw());
            out.aim.extend(row.believed_aim.map(Fx::raw));
        }
        for (by, raider) in table.unheard() {
            out.unheard_by.push(by.raw());
            out.unheard.push(*raider);
        }
        out
    }

    /// Lay these columns into `table`, restored from the same save, whose tick is
    /// `tick`, checked before anything is written: one length a row, every row of
    /// an Attack beacon, ascending, and holding something; a wall nobody shells
    /// written as zeroes and one they do on the map, whose last voxel is `last`, a
    /// tick that is past, and orders under a `roe` this
    /// build names and a share of hit points, with nothing beside them but avoid
    /// areas, each of a force with orders; a belief a Stake can hold of a force
    /// that stands where the file says ([`RaidColumns::beliefs`]), and an aim one can
    /// hold ([`RaidColumns::aims`]); and losses to
    /// hear of, each of a unit and a beacon, ascending.
    ///
    /// # Errors
    ///
    /// `Err(column)`, naming the column a check refuses.
    pub fn restore(
        &self,
        table: &mut AttackTable,
        tick: u32,
        last: [i16; 3],
    ) -> Result<(), &'static str> {
        let n = self.beacon.len();
        let walls = self.shelling.as_chunks::<3>();
        if self.shells.len() != n || walls.0.len() != n || !walls.1.is_empty() {
            return Err("raid_shelling");
        }
        if self.refused_at.len() != n {
            return Err("raid_refused_at");
        }
        let kept = self.orders.checked_rows(&|_| true)?;
        let areas = self.orders.avoid_list().map_err(|_| "raid_orders")?;
        let grouped = areas
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.0.raw() <= b.0.raw()));
        // Ascending first, so each area's beacon is found by a binary search.
        let ascending = |ids: &[u32]| ids.windows(2).all(|pair| matches!(pair, [a, b] if a < b));
        if !ascending(&self.beacon) || !ascending(&self.orders.beacon) {
            return Err("raid_beacon");
        }
        let owned = areas
            .iter()
            .all(|(by, _)| self.orders.beacon.binary_search(&by.raw()).is_ok());
        if self.orders_roe.len() != kept.len()
            || self.orders_retreat.len() != kept.len()
            || !grouped
            || !owned
            || !self.orders.charge_beacon.is_empty()
            || !self.orders.charge_seat.is_empty()
            || !self.orders.charge_at.is_empty()
            || !self.orders.charge_fires.is_empty()
        {
            return Err("raid_orders");
        }
        let mut rows = Vec::with_capacity(n);
        let columns = self.beacon.iter().zip(&self.shells).zip(walls.0);
        for (((beacon, shells), wall), refused_at) in columns.zip(&self.refused_at) {
            let held = table.row_of(BeaconId::new(*beacon)).ok_or("raid_beacon")?;
            let on_the_map = wall
                .iter()
                .zip(last)
                .all(|(axis, last)| (0..=i32::from(last)).contains(axis));
            if !on_the_map || (!shells && *wall != [0; 3]) {
                return Err("raid_shelling");
            }
            if *refused_at != NEVER && *refused_at > tick {
                return Err("raid_refused_at");
            }
            rows.push(AttackRow {
                shelling: shells.then_some(*wall),
                refused_at: *refused_at,
                ..*held
            });
        }
        let held = kept.iter().zip(&self.orders_roe).zip(&self.orders_retreat);
        for ((order, roe), retreat) in held {
            let fresh = AttackRow {
                settings: order.settings,
                ..AttackRow::fresh(order.beacon)
            };
            let row = rows
                .iter_mut()
                .find(|row| row.beacon == order.beacon)
                .ok_or("raid_orders")?;
            if *order != fresh
                || Roe::of_setting(*roe, MandateKind::Attack).is_none()
                || *retreat > 100
            {
                return Err("raid_orders");
            }
            row.orders = Some(Orders {
                settings: order.settings,
                roe: *roe,
                retreat_hp_pct: *retreat,
                say: crate::say::SayList::SILENT,
            });
        }
        if !rows.iter().all(AttackRow::holds_more) {
            return Err("raid_beacon");
        }
        let beliefs = self.beliefs(table)?;
        let aims = self.aims(table, &beliefs, last)?;
        let unheard = self.losses()?;
        for row in rows {
            if let Some(slot) = table.row_mut(row.beacon) {
                *slot = row;
            }
        }
        for (beacon, believed) in beliefs {
            if let Some(slot) = table.row_mut(beacon) {
                slot.believed = believed;
            }
        }
        for (beacon, aim) in aims {
            if let Some(slot) = table.row_mut(beacon) {
                slot.believed_aim = aim;
            }
        }
        table.kept.clear();
        table.kept.extend(areas);
        table.unheard.clear();
        table.unheard.extend(unheard);
        Ok(())
    }

    /// The raiders each Stake has not heard are lost, checked: one length a row,
    /// each of a unit and of a beacon, strictly ascending. That each beacon stands,
    /// that each raider has fallen, and that no seat waits for more than its room, is the
    /// snapshot's to check, which has the units and the seats.
    ///
    /// # Errors
    ///
    /// `raid_unheard`.
    fn losses(&self) -> Result<Vec<(BeaconId, u32)>, &'static str> {
        let rows: Vec<(BeaconId, u32)> = self
            .unheard_by
            .iter()
            .copied()
            .map(BeaconId::new)
            .zip(self.unheard.iter().copied())
            .collect();
        let ascending = rows
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if (a.0.raw(), a.1) < (b.0.raw(), b.1)));
        let can_be = |(by, raider): &(BeaconId, u32)| {
            by.is_some() && AssetId::new(*raider).tag() == AssetId::TAG_UNIT
        };
        if self.unheard_by.len() == self.unheard.len() && ascending && rows.iter().all(can_be) {
            Ok(rows)
        } else {
            Err("raid_unheard")
        }
    }

    /// What each Stake that has yet to hear where its force is takes it to be,
    /// checked: one length a row, every row of an Attack beacon of `table`,
    /// ascending, and none that has heard. A force launched is taken for one, since
    /// its Stake sent it, and one on its way home is not taken to gather.
    ///
    /// # Errors
    ///
    /// `raid_belief`.
    fn beliefs(&self, table: &AttackTable) -> Result<Vec<(BeaconId, Phase)>, &'static str> {
        let refused = "raid_belief";
        let n = self.belief_beacon.len();
        let ascending = self
            .belief_beacon
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a < b));
        if self.believed.len() != n || !ascending {
            return Err(refused);
        }
        let mut out = Vec::with_capacity(n);
        for (beacon, believed) in self.belief_beacon.iter().zip(&self.believed) {
            let beacon = BeaconId::new(*beacon);
            let phase = table.row_of(beacon).ok_or(refused)?.phase;
            let believed = Phase::from_id(*believed).ok_or(refused)?;
            let can_be = match phase {
                Phase::Gathering => believed != Phase::Gathering,
                Phase::Launched => false,
                Phase::Returning => believed == Phase::Launched,
            };
            if !can_be {
                return Err(refused);
            }
            out.push((beacon, believed));
        }
        Ok(out)
    }

    /// What each Stake that has yet to hear what its force goes after takes it to be,
    /// checked: three axes a row, every row of an Attack beacon of `table` that, by
    /// `beliefs`, believes its force is out, ascending; a place on the map, whose last
    /// voxel is `last`, and another than the force's own.
    ///
    /// # Errors
    ///
    /// `raid_aim`.
    fn aims(
        &self,
        table: &AttackTable,
        beliefs: &[(BeaconId, Phase)],
        last: [i16; 3],
    ) -> Result<Vec<(BeaconId, [Fx; 3])>, &'static str> {
        let refused = "raid_aim";
        let ascending = self
            .aim_beacon
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a < b));
        if Some(self.aim.len()) != self.aim_beacon.len().checked_mul(3) || !ascending {
            return Err(refused);
        }
        let mut out = Vec::with_capacity(self.aim_beacon.len());
        for (beacon, aim) in self.aim_beacon.iter().zip(self.aim.as_chunks::<3>().0) {
            let beacon = BeaconId::new(*beacon);
            let row = table.row_of(beacon).ok_or(refused)?;
            let told = beliefs.iter().find(|(by, _)| *by == beacon);
            let believed = told.map_or(row.phase, |(_, believed)| *believed);
            let aim = aim.map(Fx::from_raw);
            if believed == Phase::Gathering || aim == row.aim_at || !stands_on_the_map(aim, last) {
                return Err(refused);
            }
            out.push((beacon, aim));
        }
        Ok(out)
    }
}

/// Whether something can stand at `at` on a map whose last voxel is `last`: at most on
/// its highest voxel.
fn stands_on_the_map(at: [Fx; 3], last: [i16; 3]) -> bool {
    let [x, y, z] = at.map(Fx::floor_voxels);
    let [across, down, up] = last.map(i32::from);
    (0..=across).contains(&x) && (0..=down).contains(&y) && (0..=up.saturating_add(1)).contains(&z)
}

#[cfg(test)]
mod tests {
    use super::{BREACH_EXPANSIONS, BREACH_HEAP, MOVES_PER_STATE, Moves};
    use crate::math::fixed::Fx;
    use crate::pathing::surface::NEIGHBOURS;

    /// The breach heap's reservation is its worst case: every move slot of
    /// every expanded state pushed, plus the start. Halved, this fails.
    #[test]
    fn the_breach_heap_holds_its_worst_case() {
        let moves: Moves = [[None; 2]; 8];
        let slots = moves.iter().map(|slot| slot.len()).sum::<usize>();
        assert_eq!(slots, MOVES_PER_STATE, "a state's move slots");
        assert_eq!(
            moves.len(),
            NEIGHBOURS.len(),
            "a walk and a crossing to each neighbour"
        );
        let expansions =
            usize::try_from(BREACH_EXPANSIONS).unwrap_or_else(|error| panic!("{error}"));
        let worst = expansions
            .checked_mul(MOVES_PER_STATE)
            .and_then(|pushes| pushes.checked_add(1))
            .unwrap_or_else(|| panic!("the worst case is a usize"));
        assert!(
            BREACH_HEAP.saturating_add(expansions) >= worst,
            "the heap holds {BREACH_HEAP} entries; a search of {expansions} expansions can hold {worst} less the {expansions} it pops"
        );
    }

    /// Dunit part 2: an avoid list's write and a row's close charge one unit
    /// an area they read and one an area written, counted here.
    #[test]
    fn the_avoid_writes_charge_what_they_read() {
        use super::AttackTable;
        use crate::seams::UnitTally;
        use crate::tables::BeaconId;
        let read = |tally: &UnitTally| {
            tally
                .read()
                .unwrap_or_else(|error| panic!("a measured count: {error}"))
        };
        let area = |x: i16| {
            crate::tables::ColumnBox::new([x, 0], [x, 1]).unwrap_or_else(|| panic!("a box"))
        };
        let mut table = AttackTable::with_room(8);
        table.open(BeaconId::new(1));
        table.open(BeaconId::new(2));
        table.set_avoid(BeaconId::new(1), &[area(1), area(2)]);
        let tally = UnitTally::new();
        table.set_avoid_metered(BeaconId::new(2), &[area(3)], &tally);
        assert_eq!(read(&tally), 3, "the two areas held and the one written");
        let tally = UnitTally::new();
        table.close_metered(BeaconId::new(1), &tally);
        assert_eq!(read(&tally), 3, "every area held");
        assert_eq!(table.avoid().len(), 1);
    }

    /// The room check charges a unit an Attack row and one an area of either list, and
    /// at a switch one an area more of the list a force out of touch would leave with.
    #[test]
    fn the_avoid_room_check_charges_what_it_reads() {
        use crate::seams::UnitTally;
        let (mut world, post, _) = a_raid_out(60);
        let rows = u64::try_from(world.attack().rows().len());
        let rows = rows.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(rows, 1);
        world
            .attack_mut()
            .set_avoid(post, &[an_area(3), an_area(4)]);
        let tally = UnitTally::new();
        assert!(world.avoid_fits(post, 1, true, &tally));
        let read = tally.read();
        assert_eq!(read.unwrap_or_else(|error| panic!("{error}")), rows + 2 + 2);
    }

    /// Lane `simroom`: the planted charges' room is stated, one a beacon row,
    /// and a plant past it is refused with a typed error, filing nothing and
    /// leaving the column's room as it was, so a plant never grows the column
    /// inside a tick; a fired charge frees its place.
    #[test]
    fn a_plant_past_the_charge_room_is_refused_and_files_nothing() {
        use super::{AttackTable, Charge, PlantRefused};
        use crate::tables::{BeaconId, SeatId};
        let charge = |fires_at: u32| Charge {
            beacon: BeaconId::new(1),
            seat: SeatId::new(0),
            centre: [0, 0, 0],
            fires_at,
        };
        let mut table = AttackTable::with_room(2);
        table.reserve((2, 0), 0, (0, 0));
        let room = table.charges.capacity();
        assert_eq!(table.plant(charge(10)), Ok(()));
        assert_eq!(table.plant(charge(20)), Ok(()));
        assert_eq!(table.plant(charge(30)), Err(PlantRefused::Full));
        assert_eq!(table.charges().len(), 2, "the refused charge is not filed");
        assert_eq!(table.charges.capacity(), room, "the column never grew");
        let mut fired = Vec::with_capacity(2);
        table.take_fired(10, &mut fired);
        assert_eq!(fired.len(), 1);
        assert_eq!(
            table.plant(charge(30)),
            Ok(()),
            "a fired charge frees its place"
        );
    }

    /// The raiders one seat's Stakes wait for word of have a room of their own: the
    /// one past it is refused, and takes no other seat's place. One heard of frees
    /// its place, and a Stake that falls frees all of its own.
    #[test]
    fn a_loss_past_its_seats_room_is_refused() {
        use super::{AttackTable, LossRefused};
        use crate::knowledge::AssetId;
        use crate::tables::BeaconId;
        let [one, two, theirs] = [1, 2, 3].map(BeaconId::new);
        let ours = |by: BeaconId| by != theirs;
        let mut table = AttackTable::with_room(3);
        table.reserve((3, 0), 0, (2, 2));
        for beacon in [one, two, theirs] {
            table.open(beacon);
        }
        let room = table.unheard.capacity();
        assert_eq!(table.lose(two, AssetId::new(9), ours), Ok(()));
        assert_eq!(table.lose(one, AssetId::new(7), ours), Ok(()));
        let past = table.lose(one, AssetId::new(8), ours);
        assert_eq!(past, Err(LossRefused::NoRoom));
        assert_eq!(
            table.lose(theirs, AssetId::new(6), |by| by == theirs),
            Ok(())
        );
        assert_eq!(table.unheard(), [(one, 7), (two, 9), (theirs, 6)]);
        table.tell_the_loss(9, |by| by == one);
        assert!(table.is_unheard(9), "another Stake heard");
        table.tell_the_loss(9, |by| by == two);
        assert_eq!(table.lose(one, AssetId::new(8), ours), Ok(()));
        table.close(one);
        assert_eq!(table.unheard(), [(theirs, 6)]);
        assert_eq!(table.unheard.capacity(), room, "the column never grew");
    }

    /// A force strikes its Stake off where the column its group's look gives is
    /// the one it was sent to, at whatever height, since a Stake sinks with its
    /// ground; and nowhere else.
    #[test]
    fn a_force_strikes_the_stake_in_the_column_it_was_sent_to() {
        use super::{AttackRow, strike_the_stake_seen_gone};
        use crate::knowledge::{AssetId, AssetKind};
        use crate::math::fixed::Fx;
        use crate::picture::{Holder, Look, Strike, Word};
        use crate::runner::MatchSettings;
        use crate::tables::{BeaconId, NO_BLUEPRINT, SeatId, UnitKind};
        use crate::world::{World, WorldConfig};

        let seat = SeatId::new(0);
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        let mut world = World::new(&WorldConfig {
            match_seed: crate::DETERMINISM_MATCH_SEED,
            seats: 2,
            rules: crate::rules::RulesTable::load(&path)
                .unwrap_or_else(|error| panic!("the rules load: {error}")),
            match_settings: MatchSettings::default(),
        })
        .unwrap_or_else(|error| panic!("a world: {error}"));
        let core = crate::power::core_of(&world, seat).unwrap_or_else(|| panic!("a core"));
        let [x, y, _] =
            crate::defend::live_beacon_at(&world, core).unwrap_or_else(|| panic!("it stands"));
        let east = |world: &World, voxels: i32| {
            world.standing_point([x.floor_voxels().saturating_add(voxels), y.floor_voxels(), 0])
        };
        let member = world
            .field_unit(seat, core, UnitKind::Raider, east(&world, 90))
            .unwrap_or_else(|| panic!("a raider"));
        let mut enc = crate::encoding::Enc::with_capacity(0);
        world
            .step(&mut enc)
            .unwrap_or_else(|error| panic!("a tick: {error}"));
        world.units_report(|_, _| false);
        let unit = world
            .units()
            .row_of(member)
            .unwrap_or_else(|error| panic!("a row: {error:?}"))
            .index();
        let (own, picture) = (Holder::Unit(unit), Holder::Seat(seat));
        assert_eq!(world.holder_of_unit_row(unit), Some(own), "in the field");
        let target = AssetId::of_beacon(BeaconId::new(700))
            .unwrap_or_else(|error| panic!("an id: {error:?}"))
            .raw();
        let sent_to = east(&world, 92);
        let [cx, cy, cz] = sent_to;
        let sunk = [cx, cy, Fx::from_raw(cz.raw().saturating_sub(Fx::ONE.raw()))];
        for (looked, struck) in [(east(&world, 93), false), (sunk, true)] {
            let mut world = world.clone();
            world.tell(
                picture,
                Look {
                    asset: target,
                    owner: 1,
                    kind: AssetKind::Beacon.id(),
                    blueprint: NO_BLUEPRINT,
                    at: looked,
                    seen: 0,
                    told: 0,
                    word: Word::Confirmed,
                },
            );
            let row = AttackRow {
                target,
                aim_at: sent_to,
                ..AttackRow::fresh(core)
            };
            strike_the_stake_seen_gone(&mut world, &row, picture);
            let strikes: Vec<_> = world.struck_of(own).iter().map(|row| row.strike).collect();
            let now = Strike::whole(world.tick().raw());
            assert_eq!(strikes, if struck { vec![now] } else { vec![] });
        }
    }

    /// A world with an Attack Stake of seat 0 east of its core, one raider
    /// `out` columns from the Stake, launched at a voxel.
    pub(super) fn a_raid_out(out: i32) -> (crate::world::World, crate::tables::BeaconId, u32) {
        use super::{Aim, AttackSettings, Phase};
        use crate::tables::{PRIORITY_NORMAL, SeatId, UnitKind};
        let seat = SeatId::new(0);
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        let mut world = crate::world::World::new(&crate::world::WorldConfig {
            match_seed: crate::DETERMINISM_MATCH_SEED,
            seats: 2,
            rules: crate::rules::RulesTable::load(&path)
                .unwrap_or_else(|error| panic!("the rules load: {error}")),
            match_settings: crate::runner::MatchSettings::default(),
        })
        .unwrap_or_else(|error| panic!("a world: {error}"));
        let core = crate::power::core_of(&world, seat).unwrap_or_else(|| panic!("a core"));
        let [x, y, _] =
            crate::defend::live_beacon_at(&world, core).unwrap_or_else(|| panic!("it stands"));
        let east = |world: &crate::world::World, voxels: i32| {
            world.standing_point([x.floor_voxels().saturating_add(voxels), y.floor_voxels(), 0])
        };
        let (at, there) = (east(&world, 60), east(&world, 60_i32.saturating_add(out)));
        let post = world
            .place_beacon_directly(seat, at, crate::seams::MandateKind::Attack, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        let raider = world
            .field_unit(seat, post, UnitKind::Raider, there)
            .unwrap_or_else(|| panic!("a raider"));
        world.units_report(|_, _| false);
        let unit = world
            .units()
            .row_of(raider)
            .unwrap_or_else(|error| panic!("a row: {error:?}"));
        let row = world
            .attack_mut()
            .row_mut(post)
            .unwrap_or_else(|| panic!("an Attack row"));
        row.settings = AttackSettings {
            aim: Aim::Voxel([10, 10, 10]),
            ..AttackSettings::default()
        };
        row.phase = Phase::Launched;
        row.believed = Phase::Launched;
        row.launched_at = 0;
        (
            world,
            post,
            u32::try_from(unit.index()).unwrap_or_else(|error| panic!("{error}")),
        )
    }

    /// Decided (`docs/design/sensing.md`, sections 4 and 4.1): what a Stake is told
    /// reaches its force in the field by no wire. The force goes on by what it left
    /// with until it stands at a Stake of its group, and then takes up the new
    /// orders: a new target recalls it. One in touch is recalled at once.
    #[test]
    fn a_force_in_the_field_goes_on_by_the_orders_it_left_with() {
        use super::{Aim, AttackEdit, Orders, Phase, Post, hear_the_orders, post_of};
        let edit = AttackEdit {
            breach: Some(true),
            retreat: Some((Some(50), None)),
            ..AttackEdit::default()
        };
        let aim = Aim::Voxel([20, 20, 20]);
        let (mut world, post, unit) = a_raid_out(60);
        let row = |world: &crate::world::World| {
            *world
                .attack()
                .row_of(post)
                .unwrap_or_else(|| panic!("a row"))
        };
        let left = row(&world).settings;
        let at = world
            .beacons()
            .row_of(post)
            .unwrap_or_else(|error| panic!("{error:?}"))
            .index();
        let common = super::common_of(&world, post).unwrap_or_else(|| panic!("a Stake"));
        let (roe, retreat_hp_pct) = (common.roe, common.retreat_hp_pct);
        world.set_beacon_common(at, 1, None, &());
        world.set_attack_settings(post, &edit, Some(aim), &());
        let told = row(&world);
        assert_eq!(told.phase, Phase::Launched, "it hears nothing");
        assert_eq!(
            told.orders,
            Some(Orders {
                settings: left,
                roe,
                retreat_hp_pct,
                say: crate::say::SayList::SILENT,
            })
        );
        assert_eq!(told.force_settings(), left);
        assert_eq!((told.settings.aim, told.settings.breach), (aim, true));
        let posted = |world: &crate::world::World| -> Post {
            post_of(world, &row(world)).unwrap_or_else(|| panic!("it stands"))
        };
        assert_eq!(
            posted(&world).roe,
            crate::world::Roe::Free,
            "nor is it stood down"
        );
        let mut held = row(&world);
        hear_the_orders(&world, &mut held);
        assert_eq!(held, told, "out of touch");
        // The change taken back is no change.
        let back = AttackEdit {
            breach: Some(false),
            retreat: Some((None, None)),
            ..AttackEdit::default()
        };
        let mut other = world.clone();
        other.set_attack_settings(post, &back, Some(left.aim), &());
        other.set_beacon_common(at, 3, None, &());
        assert_eq!(super::common_of(&other, post).map(|held| held.roe), Some(3));
        assert_eq!(row(&other).orders.is_none(), roe == 3);
        bring_home(&mut world, post, unit);
        hear_the_orders(&world, &mut held);
        assert_eq!(
            (held.phase, held.orders),
            (Phase::Gathering, None),
            "recalled"
        );

        let (mut world, post, _) = a_raid_out(0);
        world.set_attack_settings(post, &edit, Some(aim), &());
        let row = world
            .attack()
            .row_of(post)
            .map(|row| (row.phase, row.orders));
        assert_eq!(row, Some((Phase::Gathering, None)), "in touch");
    }

    /// Put the unit in row `unit` at the Stake `post`.
    pub(super) fn bring_home(
        world: &mut crate::world::World,
        post: crate::tables::BeaconId,
        unit: u32,
    ) {
        let home = crate::defend::live_beacon_at(world, post).unwrap_or_else(|| panic!("stands"));
        let id = world.units().ids().get(crate::math::index::row(unit));
        let id = id.copied().unwrap_or_else(|| panic!("alive"));
        assert!(world.place_unit_directly(crate::tables::UnitId::new(id), home));
    }

    /// Set the Stake `post`'s `roe`, as a settings row does.
    pub(super) fn tell_the_roe(
        world: &mut crate::world::World,
        post: crate::tables::BeaconId,
        roe: u8,
    ) {
        let at = world.beacons().row_of(post);
        let at = at.unwrap_or_else(|error| panic!("{error:?}")).index();
        world.set_beacon_common(at, roe, None, &());
    }

    /// [`a_raid_out`] in a Push, where its programs run.
    pub(super) fn a_raid_in_a_push() -> (crate::runner::Runner, crate::tables::BeaconId, u32) {
        let (world, post, unit) = a_raid_out(60);
        let mut runner =
            crate::runner::Runner::new(world).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(runner.begin_push(), Ok(true));
        push(&mut runner);
        (runner, post, unit)
    }

    /// A tick of `runner`'s Push.
    pub(super) fn push(runner: &mut crate::runner::Runner) {
        let ran = runner
            .step()
            .unwrap_or_else(|error| panic!("a tick: {error}"));
        assert!(ran.is_some(), "still in the Push");
    }

    /// A tick of `world`, with no Push on.
    fn a_tick(world: &mut crate::world::World) {
        let mut enc = crate::encoding::Enc::with_capacity(0);
        world
            .step(&mut enc)
            .unwrap_or_else(|error| panic!("a tick: {error}"));
    }

    /// Decided (`docs/design/sensing.md`, section 4.1): a raider at its Stake has no
    /// wire to the ones in the field, so the force hears of a new target only once
    /// they are home too.
    #[test]
    fn one_raider_at_home_does_not_speak_for_the_ones_in_the_field() {
        use super::{Aim, AttackEdit, Phase};
        use crate::tables::{SeatId, UnitKind};
        let (mut runner, post, out) = a_raid_in_a_push();
        let world = runner.world_mut();
        let home = crate::defend::live_beacon_at(world, post).unwrap_or_else(|| panic!("stands"));
        let stays = world.field_unit(SeatId::new(0), post, UnitKind::Raider, home);
        assert!(stays.is_some(), "a raider at its Stake");
        let aim = Aim::Voxel([20, 20, 20]);
        world.set_attack_settings(post, &AttackEdit::default(), Some(aim), &());
        let held = |world: &crate::world::World| {
            let row = world.attack().row_of(post);
            row.map(|row| (row.phase, row.orders.is_some()))
        };
        push(&mut runner);
        let kept = held(runner.world());
        assert_eq!(kept, Some((Phase::Launched, true)), "one is out");
        bring_home(runner.world_mut(), post, out);
        push(&mut runner);
        let kept = held(runner.world());
        assert_eq!(kept, Some((Phase::Gathering, false)), "all home");
    }

    /// Decided (section 4.1): a new `roe` is an order too. A raider in the field
    /// goes on firing after its Stake is told to hold fire, and holds it once its
    /// force is home.
    #[test]
    fn a_raider_out_of_touch_fires_by_the_roe_it_left_with() {
        use crate::tables::{SeatId, UnitKind};
        let hurts = |home: bool| {
            let (mut runner, post, unit) = a_raid_in_a_push();
            let world = runner.world_mut();
            tell_the_roe(world, post, 1);
            if home {
                bring_home(world, post, unit);
            }
            let [x, y, _] = super::position_of(world, unit).unwrap_or_else(|| panic!("it stands"));
            let beside = [x.floor_voxels().saturating_add(3), y.floor_voxels(), 0];
            let beside = world.standing_point(beside);
            let theirs = SeatId::new(1);
            let core = crate::power::core_of(world, theirs).unwrap_or_else(|| panic!("a core"));
            let prey = world
                .field_unit(theirs, core, UnitKind::BuildDrone, beside)
                .unwrap_or_else(|| panic!("a drone"));
            let whole = world.rules().unit(UnitKind::BuildDrone).hp;
            (0..60).any(|_| {
                push(&mut runner);
                let world = runner.world();
                let row = world.units().row_of(prey).ok();
                let hp = row.and_then(|row| world.units().hit_points().get(row.index()).copied());
                hp != Some(whole)
            })
        };
        assert!(hurts(false), "it was told nothing");
        assert!(!hurts(true), "home, it holds its fire");
    }

    /// A force that comes home to a new target and an order to hold fire hears both
    /// at once: it launches nothing.
    #[test]
    fn a_force_home_to_a_new_target_and_hold_fire_does_not_launch() {
        use super::{Aim, AttackEdit, Phase};
        use crate::events::EventKind;
        let (mut runner, post, unit) = a_raid_in_a_push();
        let world = runner.world_mut();
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.settings.launch_ms = Some(0);
            row.settings.waves = 3;
            row.waves_used = 1;
        }
        tell_the_roe(world, post, 1);
        let aim = Aim::Voxel([20, 20, 20]);
        world.set_attack_settings(post, &AttackEdit::default(), Some(aim), &());
        bring_home(world, post, unit);
        runner.clear_events();
        for _ in 0..3 {
            push(&mut runner);
        }
        let told = runner.world().attack().row_of(post);
        let told = *told.unwrap_or_else(|| panic!("a row"));
        assert_eq!(told.phase, Phase::Gathering);
        assert_eq!((told.waves_used, told.orders), (1, None));
        let launched = |kind| matches!(kind, EventKind::AttackLaunched | EventKind::AttackEnded);
        assert!(!runner.events().iter().any(|event| launched(event.kind)));
    }

    /// A force that comes into touch between two changes is recalled by the second,
    /// and keeps none of the orders it left with: the match saves and resumes.
    #[test]
    fn a_recall_leaves_no_orders_kept() {
        use super::{Aim, AttackEdit, Phase};
        let (mut world, post, unit) = a_raid_out(60);
        a_tick(&mut world);
        tell_the_roe(&mut world, post, 1);
        let kept = |world: &crate::world::World| {
            let row = world.attack().row_of(post);
            row.map(|row| (row.phase, row.orders.is_some()))
        };
        assert_eq!(kept(&world), Some((Phase::Launched, true)));
        bring_home(&mut world, post, unit);
        let aim = Aim::Voxel([20, 20, 20]);
        world.set_attack_settings(post, &AttackEdit::default(), Some(aim), &());
        assert_eq!(kept(&world), Some((Phase::Gathering, false)));
        let save = crate::snapshot::Snapshot::capture(&world);
        let save = save.unwrap_or_else(|error| panic!("a save: {error}"));
        let copy = restored(&save).unwrap_or_else(|error| panic!("it loads: {error}"));
        assert_eq!(copy.attack(), world.attack());
    }

    /// [`a_raid_out`]'s world a tick on, between ticks, so it hashes and saves.
    fn a_raid_a_tick_out() -> (crate::world::World, crate::tables::BeaconId) {
        let (mut world, post, _) = a_raid_out(60);
        a_tick(&mut world);
        (world, post)
    }

    /// `save` restored into a world of the same match, or what refuses it.
    pub(super) fn restored(
        save: &crate::snapshot::Snapshot,
    ) -> Result<crate::world::World, String> {
        let mut copy = a_raid_out(60).0;
        save.restore_into(&mut copy)
            .map(|()| copy)
            .map_err(|error| error.to_string())
    }

    /// The wall the mortars shell, the last refusal, the orders kept, each part of
    /// them, what the Stake believes of its force and each raider it has not heard
    /// is lost are each hashed.
    #[test]
    fn what_a_raid_and_its_stake_know_apart_is_hashed() {
        use super::{Orders, Phase};
        let (world, post) = a_raid_a_tick_out();
        let base = *world
            .attack()
            .row_of(post)
            .unwrap_or_else(|| panic!("a row"));
        let mut hashes = vec![world.state_hash()];
        let orders = |retreat_hp_pct| {
            Some(Orders {
                settings: base.settings,
                roe: 3,
                retreat_hp_pct,
                say: crate::say::SayList::SILENT,
            })
        };
        for change in 0..9 {
            let mut row = base;
            match change {
                0 => row.shelling = Some([1, 2, 3]),
                1 => row.refused_at = 0,
                2 | 6 => row.orders = orders(0),
                3 => row.orders = orders(40),
                4 => row.believed = Phase::Returning,
                8 => row.believed_aim = [Fx::from_voxels(3); 3],
                _ => {}
            }
            let mut world = world.clone();
            if let Some(slot) = world.attack_mut().row_mut(post) {
                *slot = row;
            }
            if change == 6 {
                world.attack_mut().set_avoid(post, &[an_area(4)]);
                world.attack_mut().keep_avoid(post, &());
                world.attack_mut().set_avoid(post, &[]);
            }
            if let 5 | 7 = change {
                let fallen = crate::knowledge::AssetId::new(change);
                assert_eq!(world.attack_mut().lose(post, fallen, |_| true), Ok(()));
            }
            hashes.push(world.state_hash());
        }
        hashes.sort_unstable();
        hashes.dedup();
        assert_eq!(hashes.len(), 10, "each is hashed");
    }

    /// An area of one column at `x`.
    pub(super) fn an_area(x: i16) -> crate::tables::ColumnBox {
        crate::tables::ColumnBox::new([x, 5], [x, 5]).unwrap_or_else(|| panic!("a box"))
    }

    /// A way to break a save.
    type Bend = fn(&mut crate::snapshot::Snapshot);

    /// Each of `bends` makes `save` one that is refused, for the part it names.
    fn refuses(save: &crate::snapshot::Snapshot, bends: &[(&str, Bend)]) {
        for (at, (part, bend)) in bends.iter().enumerate() {
            let mut save = save.clone();
            bend(&mut save);
            let error = restored(&save).err();
            assert!(
                error.as_ref().is_some_and(|error| error.contains(part)),
                "{at}: {part}: {error:?}"
            );
        }
    }

    /// A world with a raid out whose Stake knows another thing of it in every way.
    fn a_raid_and_its_stake_apart() -> crate::world::World {
        use super::Orders;
        let (mut world, post) = a_raid_a_tick_out();
        if let Some(slot) = world.attack_mut().row_mut(post) {
            slot.phase = super::Phase::Returning;
            slot.believed = super::Phase::Launched;
            slot.believed_aim = [Fx::from_voxels(3); 3];
            slot.shelling = Some([1, 2, 3]);
            slot.refused_at = 0;
            slot.orders = Some(Orders {
                settings: slot.settings,
                roe: 3,
                retreat_hp_pct: 40,
                say: crate::say::SayList::SILENT,
            });
        }
        world
            .attack_mut()
            .set_avoid(post, &[an_area(4), an_area(3)]);
        world.attack_mut().keep_avoid(post, &());
        world.attack_mut().set_avoid(post, &[an_area(9)]);
        world
    }

    /// Where a Stake takes its raid to go is a place it can, of a raid it has out.
    #[test]
    fn a_save_refuses_an_aim_no_stake_heard() {
        let world = a_raid_and_its_stake_apart();
        let save = crate::snapshot::Snapshot::capture(&world);
        let save = save.unwrap_or_else(|error| panic!("a save: {error}"));
        let bends: [(&str, Bend); 6] = [
            ("raid_aim", |save| save.raid.aim_beacon = vec![0]),
            ("raid_aim", |save| save.raid.aim.push(0)),
            ("raid_aim", |save| save.raid.aim = vec![i32::MAX; 3]),
            ("raid_aim", |save| save.raid.aim = vec![-1, 5, 5]),
            ("raid_aim", |save| {
                // What the force goes after is no news.
                let at = save
                    .attack
                    .beacon
                    .iter()
                    .position(|id| save.raid.aim_beacon.contains(id));
                let at = at.unwrap_or_else(|| panic!("its row"));
                let aims = save.attack.aim_at.as_chunks::<3>().0;
                save.raid.aim = aims.get(at).map(|aim| aim.to_vec()).unwrap_or_default();
            }),
            ("raid_aim", |save| {
                // A Stake that believes nobody is out.
                save.raid.belief_beacon.clear();
                save.raid.believed.clear();
                save.attack.phase = vec![0];
            }),
        ];
        refuses(&save, &bends);
    }

    /// What a save holds of it is laid back as it was, and a save that no run
    /// writes is refused.
    #[test]
    fn what_a_raid_and_its_stake_know_apart_survives_a_save() {
        use crate::snapshot::Snapshot;
        let world = a_raid_and_its_stake_apart();
        let save = Snapshot::capture(&world).unwrap_or_else(|error| panic!("a save: {error}"));
        let copy = restored(&save).unwrap_or_else(|error| panic!("it loads: {error}"));
        assert_eq!(copy.attack(), world.attack());
        assert_eq!(copy.state_hash(), world.state_hash());
        assert_eq!(copy.attack().kept().len(), 2);

        let bends: [(&str, Bend); 31] = [
            ("raid_shelling", |save| {
                save.raid.shelling = vec![i32::MAX; 3];
            }),
            ("raid_shelling", |save| save.raid.shelling = vec![-1, 5, 5]),
            ("raid_orders", |save| save.raid.orders.charge_seat = vec![0]),
            ("raid_orders", |save| {
                save.raid.orders.charge_at = vec![1; 3];
            }),
            ("raid_orders", |save| {
                save.raid.orders.charge_fires = vec![1];
            }),
            ("raid_shelling", |save| save.raid.shelling.push(0)),
            ("raid_shelling", |save| save.raid.shells.clear()),
            ("raid_shelling", |save| save.raid.shells = vec![false]),
            ("raid_refused_at", |save| save.raid.refused_at.clear()),
            ("raid_refused_at", |save| save.raid.refused_at = vec![9]),
            ("raid_beacon", |save| save.raid.beacon = vec![0]),
            ("raid_beacon", |save| {
                save.raid.shells = vec![false];
                save.raid.shelling = vec![0; 3];
                save.raid.refused_at = vec![super::NEVER];
                save.raid.orders = super::AttackColumns::default();
                save.raid.orders_roe.clear();
                save.raid.orders_retreat.clear();
            }),
            ("raid_orders", |save| save.raid.orders_roe.clear()),
            ("raid_orders", |save| save.raid.orders_roe = vec![9]),
            ("raid_orders", |save| save.raid.orders.waves_used = vec![1]),
            ("raid_orders", |save| save.raid.orders.avoid_by = vec![1]),
            ("raid_orders", |save| save.raid.orders.avoid_by = vec![0, 0]),
            ("raid_orders", |save| {
                save.raid.orders.avoid_by.insert(0, u32::MAX);
                save.raid.orders.avoid_box.extend([1; 4]);
            }),
            ("raid_orders", |save| {
                save.raid.orders.avoid_box = vec![5, 5, 4, 5, 3, 5, 3, 5];
            }),
            ("raid_orders", |save| {
                save.raid.orders.avoid_box.truncate(4);
            }),
            ("raid_orders", |save| save.raid.orders_retreat.clear()),
            ("raid_orders", |save| save.raid.orders_retreat = vec![101]),
            ("raid_belief", |save| save.raid.belief_beacon = vec![0]),
            ("raid_belief", |save| save.raid.believed.clear()),
            ("raid_belief", |save| save.raid.believed = vec![9]),
            ("raid_belief", |save| save.raid.believed = vec![2]),
            ("raid_belief", |save| save.attack.phase = vec![1]),
            ("raid_unheard", |save| save.raid.unheard = vec![0]),
            ("raid_unheard", |save| {
                // A Stake of another writ.
                save.raid.unheard_by = vec![0];
                save.raid.unheard = vec![0];
            }),
            ("raid_unheard", |save| {
                // A Stake is no unit.
                save.raid.unheard_by = save.raid.belief_beacon.clone();
                save.raid.unheard = vec![0x1000_0000];
            }),
            ("attack_aim", |save| save.raid.orders.beacon.clear()),
        ];
        refuses(&save, &bends);
    }

    /// The ways of the raids the group of `post` takes itself to have out.
    fn ways_of(world: &crate::world::World, post: crate::tables::BeaconId) -> Vec<[Fx; 3]> {
        let picture = world.picture_of_beacon(post);
        let picture = picture.unwrap_or_else(|| panic!("it stands"));
        super::raids_of(world, picture).map(|(_, to)| to).collect()
    }

    /// A Stake knows its raid by the last it heard of it: what it sent it after, until
    /// one of it stands at a Stake of its group, whatever the force has turned on
    /// since; and that it is out, though it has turned for home.
    #[test]
    fn a_raid_goes_by_the_last_its_stake_heard() {
        use super::Phase;
        let (mut runner, post, unit) = a_raid_in_a_push();
        let turned = |world: &mut crate::world::World, by: i32| {
            let row = world.attack_mut().row_mut(post);
            let row = row.unwrap_or_else(|| panic!("a row"));
            let before = row.aim_at;
            row.aim_at[0] = Fx::from_raw(row.aim_at[0].raw() + by * Fx::ONE.raw());
            before
        };
        let world = runner.world_mut();
        let sent = turned(world, 9);
        assert_eq!(ways_of(world, post).len(), 1, "it is out");
        push(&mut runner);
        assert_eq!(ways_of(runner.world(), post), [sent], "nobody told it");
        let world = runner.world_mut();
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.phase = Phase::Returning;
        }
        push(&mut runner);
        assert_eq!(ways_of(runner.world(), post), [sent], "nor that it is over");
        let mut over = runner.world().clone();
        if let Some(row) = over.attack_mut().row_mut(post) {
            row.phase = Phase::Gathering;
        }
        assert_eq!(ways_of(&over, post), [sent], "nor that it gathers again");
        let world = runner.world_mut();
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.phase = Phase::Launched;
        }
        bring_home(world, post, unit);
        world.units_report(|_, _| false);
        push(&mut runner);
        let row = *runner
            .world()
            .attack()
            .row_of(post)
            .unwrap_or_else(|| panic!("a row"));
        assert_ne!(row.aim_at, sent);
        assert_eq!((row.believed, row.believed_aim), (row.phase, row.aim_at));
    }

    /// So does the group of a Stake whose raid goes on by a record of its own.
    #[test]
    fn a_raid_by_its_own_record_goes_by_the_last_its_group_heard() {
        use super::Phase;
        use crate::seams::MandateKind;
        let (mut runner, post, _) = a_raid_in_a_push();
        let world = runner.world_mut();
        let sent = ways_of(world, post);
        assert_eq!(sent.len(), 1);
        let at = world.beacons().row_of(post);
        let at = at.unwrap_or_else(|error| panic!("{error:?}")).index();
        world.set_beacon_mandate(at, MandateKind::Survey);
        assert_eq!(world.attack().forces().len(), 1, "it goes on");
        assert_eq!(ways_of(world, post), sent, "and its group knows of it");
        if let Some(force) = world.attack_mut().force_mut(0) {
            force.row.phase = Phase::Returning;
            force.row.aim_at = [Fx::from_voxels(3); 3];
        }
        push(&mut runner);
        assert_eq!(ways_of(runner.world(), post), sent, "nobody told it more");
        let save = crate::snapshot::Snapshot::capture(runner.world())
            .unwrap_or_else(|error| panic!("a save: {error}"));
        let copy = restored(&save).unwrap_or_else(|error| panic!("it loads: {error}"));
        assert_eq!(copy.attack(), runner.world().attack());
        let hash = runner.world().state_hash();
        assert_eq!(copy.state_hash(), hash);
        let told: [fn(&mut super::AttackRow); 2] = [
            |row| row.believed = Phase::Returning,
            |row| row.believed_aim = row.aim_at,
        ];
        for tell in told {
            let mut world = runner.world().clone();
            if let Some(force) = world.attack_mut().force_mut(0) {
                tell(&mut force.row);
            }
            assert_ne!(world.state_hash(), hash);
        }
    }

    /// A raider that hears its Stake's word at a staging point, out of its group's reach,
    /// leaves the force and tells the group nothing: the word goes one way there.
    #[test]
    fn a_raider_at_a_staging_point_tells_its_group_nothing() {
        use super::Phase;
        use crate::seams::MandateKind;
        use crate::tables::{SeatId, UnitKind};
        let (mut runner, post, out) = a_raid_in_a_push();
        let world = runner.world_mut();
        let home = crate::defend::live_beacon_at(world, post).unwrap_or_else(|| panic!("stands"));
        let [x, y, _] = home.map(Fx::floor_voxels);
        let staging = [x + 50, y];
        let at = world.standing_point([staging[0], staging[1], 0]);
        let there = world.field_unit(SeatId::new(0), post, UnitKind::Raider, at);
        let there = there.unwrap_or_else(|| panic!("a raider"));
        world.units_report(|_, _| false);
        let row = world.beacons().row_of(post);
        let row = row.unwrap_or_else(|error| panic!("{error:?}")).index();
        world.set_beacon_mandate(row, MandateKind::Survey);
        assert_eq!(world.attack().forces().len(), 1, "both go on");
        let unit = world.units().row_of(there);
        let unit = unit.unwrap_or_else(|error| panic!("{error:?}")).index();
        let force = world.attack_mut().force_mut(0);
        let force = force.unwrap_or_else(|| panic!("a force"));
        (force.row.phase, force.row.believed) = (Phase::Gathering, Phase::Returning);
        let side = |at: i32| i16::try_from(at).unwrap_or_else(|error| panic!("{error}"));
        if let Some(orders) = &mut force.row.orders {
            orders.settings.staging = Some([side(staging[0]), side(staging[1]), 0]);
        }
        let picture = world.picture_of_beacon(post);
        let picture = picture.unwrap_or_else(|| panic!("it stands"));
        assert!(!world.unit_in_touch(unit, picture));
        let members = |world: &crate::world::World| {
            let raids = |row: usize| world.raids_for(row, super::Party::Force(0));
            [unit, crate::math::index::row(out)].map(raids)
        };
        assert_eq!(members(world), [true, true]);
        push(&mut runner);
        assert_eq!(
            members(runner.world()),
            [false, true],
            "the one there hears"
        );
        let believed = runner.world().attack().forces().first();
        let believed = believed.map(|force| force.row.believed);
        assert_eq!(believed, Some(Phase::Returning), "and says nothing");
    }

    /// A Stake takes a force that has turned home for one that is out, or on its way
    /// home, and never one that is out for one that gathers: a save that says
    /// otherwise is refused.
    #[test]
    fn a_restore_refuses_a_belief_no_stake_holds() {
        use super::Phase;
        use crate::snapshot::Snapshot;
        let (gathering, launched, returning) =
            (Phase::Gathering, Phase::Launched, Phase::Returning);
        for (phase, believed, kept) in [
            (gathering, launched, true),
            (gathering, returning, true),
            (launched, gathering, false),
            (launched, returning, false),
            (returning, launched, true),
            (returning, gathering, false),
        ] {
            let (mut world, post, _) = a_raid_out(60);
            if let Some(slot) = world.attack_mut().row_mut(post) {
                (slot.phase, slot.believed) = (phase, believed);
            }
            let save = Snapshot::capture(&world).unwrap_or_else(|error| panic!("{error}"));
            let copy = restored(&save);
            let case = format!("{phase:?}, taken for {believed:?}");
            assert_eq!(copy.is_ok(), kept, "{case}");
            if let Ok(copy) = copy {
                assert_eq!(copy.attack(), world.attack(), "{case}");
            }
        }
    }

    /// The avoid areas and the retreat threshold are orders as the target and the
    /// `roe` are. A force out of touch keeps the ones it left with; the change taken
    /// back is no change; and one back in touch keeps neither, though the list its
    /// Stake holds is another by then.
    #[test]
    fn a_change_of_the_areas_or_the_threshold_alone_is_kept_from_a_force_out_of_touch() {
        use super::AttackEdit;
        let (mut world, post, unit) = a_raid_out(60);
        let at = world.beacons().row_of(post);
        let at = at.unwrap_or_else(|error| panic!("{error:?}")).index();
        world
            .attack_mut()
            .set_avoid(post, &[an_area(4), an_area(3)]);
        let kept = |world: &crate::world::World| {
            let row = world.attack().row_of(post);
            let orders = row.and_then(|row| row.orders);
            let areas: Vec<_> = world.attack().kept_of(post).collect();
            (orders.map(|orders| orders.retreat_hp_pct), areas)
        };
        let list = |areas: Vec<crate::tables::ColumnBox>| AttackEdit {
            avoid: Some(areas),
            ..AttackEdit::default()
        };
        let left = vec![an_area(4), an_area(3)];
        world.set_attack_settings(post, &list(vec![an_area(9)]), None, &());
        assert_eq!(kept(&world), (Some(0), left.clone()));
        world.set_attack_settings(post, &list(vec![]), None, &());
        assert_eq!(
            kept(&world),
            (Some(0), left.clone()),
            "the first it left with"
        );
        world.set_attack_settings(post, &list(left.clone()), None, &());
        assert_eq!(kept(&world), (None, vec![]), "taken back");
        world.set_beacon_common(at, 0, Some(40), &());
        assert_eq!(kept(&world), (Some(0), left.clone()));
        world.set_attack_settings(post, &list(vec![]), None, &());
        world.set_beacon_common(at, 0, Some(0), &());
        assert_eq!(kept(&world), (Some(0), left), "the list is another still");
        bring_home(&mut world, post, unit);
        super::update(&mut world);
        assert_eq!(kept(&world), (None, vec![]), "it hears");
    }

    /// A change written while a raid that is over is still out waits for it as one
    /// written while it fought does. A force that gathers hears at its staging
    /// point, wherever that is: whether that should count is the owner's
    /// (decisions-log item 386 (7)), and it is left as it was built.
    #[test]
    fn an_order_written_after_the_raid_waits_for_one_still_out() {
        use super::{AttackEdit, Phase, position_of};
        let staged = |at: [crate::math::fixed::Fx; 3], by: i16| {
            let [x, y, z] =
                at.map(|axis| i16::try_from(axis.floor_voxels()).unwrap_or_else(|_| panic!("on")));
            AttackEdit {
                staging: Some([x.saturating_add(by), y, z]),
                ..AttackEdit::default()
            }
        };
        for phase in [Phase::Returning, Phase::Gathering] {
            let (mut world, post, unit) = a_raid_out(60);
            if let Some(slot) = world.attack_mut().row_mut(post) {
                slot.phase = phase;
            }
            let row = |world: &crate::world::World| {
                let row = world.attack().row_of(post);
                *row.unwrap_or_else(|| panic!("a row"))
            };
            let out = position_of(&world, unit).unwrap_or_else(|| panic!("it stands"));
            world.set_attack_settings(post, &staged(out, 0), None, &());
            super::update(&mut world);
            let held = row(&world);
            assert!(held.settings.staging.is_some());
            assert_eq!(held.force_settings().staging, None, "{phase:?}: untold");
            bring_home(&mut world, post, unit);
            super::update(&mut world);
            assert_eq!(row(&world).orders, None, "{phase:?}: home, it hears");

            // The Stake's staging point is where it stood before.
            let id = world.units().ids().get(crate::math::index::row(unit));
            let id = crate::tables::UnitId::new(*id.unwrap_or_else(|| panic!("alive")));
            assert!(world.place_unit_directly(id, out));
            if let Some(slot) = world.attack_mut().row_mut(post) {
                slot.phase = Phase::Gathering;
            }
            world.set_attack_settings(post, &staged(out, 9), None, &());
            assert_eq!(row(&world).orders, None, "it hears where it gathers");
        }
    }

    /// The launch is the Stake's word to its force: one that goes home by the orders
    /// it left with takes up what its Stake holds as it is launched again.
    #[test]
    fn a_force_launched_again_goes_by_what_its_stake_holds() {
        use super::{AttackEdit, Phase};
        let (mut runner, post, _) = a_raid_in_a_push();
        let world = runner.world_mut();
        if let Some(row) = world.attack_mut().row_mut(post) {
            row.phase = Phase::Gathering;
            row.settings.launch_ms = Some(0);
            row.settings.waves = 3;
            row.waves_used = 1;
        }
        world.attack_mut().set_avoid(post, &[an_area(4)]);
        let edit = AttackEdit {
            avoid: Some(vec![an_area(9)]),
            waves: Some(5),
            ..AttackEdit::default()
        };
        world.set_attack_settings(post, &edit, None, &());
        let row = world.attack().row_of(post);
        assert!(row.is_some_and(|row| row.orders.is_some()), "out, untold");
        assert_eq!(world.attack().kept().len(), 1);
        push(&mut runner);
        let row = runner.world().attack().row_of(post);
        let row = row.unwrap_or_else(|| panic!("a row"));
        assert_eq!((row.phase, row.waves_used), (Phase::Launched, 2));
        assert_eq!(row.orders, None);
        assert!(runner.world().attack().kept().is_empty());
    }

    /// A list a force left with is a copy of one its Stake was counted for, and is
    /// counted for it while it is kept: another Stake's list that would pass the
    /// seat's room with it is refused, so no list is ever kept in part. A Stake
    /// that takes the writ anew keeps none: a force still out has it instead
    /// ([`super::force`]'s `the_room_counts_the_areas_a_force_left_with`).
    #[test]
    fn a_seats_room_counts_the_list_a_force_left_with() {
        use super::AttackEdit;
        use crate::tables::{PRIORITY_NORMAL, SeatId};
        let (mut world, post, _) = a_raid_out(60);
        let room = usize::try_from(crate::world::seat_avoid_room_of(2))
            .unwrap_or_else(|error| panic!("{error}"));
        let core = crate::power::core_of(&world, SeatId::new(0));
        let core = core.unwrap_or_else(|| panic!("a core"));
        let [x, y, _] =
            crate::defend::live_beacon_at(&world, core).unwrap_or_else(|| panic!("it stands"));
        let site = world.standing_point([x.floor_voxels(), y.floor_voxels() + 20, 0]);
        let mandate = crate::seams::MandateKind::Attack;
        let other = world
            .place_beacon_directly(SeatId::new(0), site, mandate, PRIORITY_NORMAL)
            .unwrap_or_else(|| panic!("a Stake"));
        world.attack_mut().set_avoid(post, &[an_area(4); 10]);
        assert!(world.avoid_fits(other, room - 10, false, &()));
        assert!(!world.avoid_fits(other, room - 9, false, &()));
        let cleared = AttackEdit {
            avoid: Some(vec![an_area(1)]),
            ..AttackEdit::default()
        };
        world.set_attack_settings(post, &cleared, None, &());
        assert_eq!(world.attack().kept().len(), 10);
        assert!(world.avoid_fits(other, room - 10, false, &()));
        assert!(
            !world.avoid_fits(other, room - 9, false, &()),
            "ten are kept"
        );
        assert!(world.avoid_fits(post, room, false, &()));
        world
            .attack_mut()
            .set_avoid(other, &vec![an_area(2); room - 10]);
        assert!(world.avoid_fits(post, 10, false, &()));
        assert!(!world.avoid_fits(post, 11, false, &()));

        // The same, before a force leaves with the list.
        let (mut world, post, _) = a_raid_out(60);
        world.attack_mut().set_avoid(post, &vec![an_area(4); room]);
        assert!(world.avoid_fits(post, room, false, &()));
        world.attack_mut().close(post);
        assert!(world.attack().kept().is_empty());
    }

    /// A charge is wanted while the force gathers, and planted while it is out: a
    /// save that says otherwise is refused.
    #[test]
    fn a_restore_refuses_a_charge_no_raid_has() {
        use super::{Breach, ChargeState, NO_CARRIER};
        use crate::snapshot::Snapshot;
        for (charge, phase, kept) in [
            (ChargeState::Wanted, super::Phase::Gathering, true),
            (ChargeState::Wanted, super::Phase::Launched, false),
            (ChargeState::Planted, super::Phase::Gathering, false),
            (ChargeState::Planted, super::Phase::Launched, true),
            (ChargeState::None, super::Phase::Returning, false),
        ] {
            let (mut world, post, _) = a_raid_out(60);
            if let Some(slot) = world.attack_mut().row_mut(post) {
                slot.phase = phase;
                slot.breach = Some(Breach {
                    wall: [1, 2, 3],
                    plant: [1, 3, 3],
                    footing: 0,
                    charge,
                    carrier: NO_CARRIER,
                });
            }
            let save = Snapshot::capture(&world).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(restored(&save).is_ok(), kept, "{charge:?} {phase:?}");
        }
    }
}
