// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Combat: who fires, at what, the shells in flight, the damage that lands and
//! the deaths that follow (S2's plan, task `fire`).
//!
//! # The combat phase, in three steps (E2)
//!
//! 1. **Fire.** Every armed asset chooses its target from the post-Movement
//!    state and fires, in `(seat, kind, id)` order (E12), where the kind is the
//!    asset's id tag (a unit, a beacon, a structure). A target is found over
//!    the padded broadphase, tested at the units' current positions (E11), and
//!    every range test compares squared distances (AGENTS.md section 4.2). A
//!    direct shot files its damage order; a mortar files a shell (E13).
//!    Nothing fired is applied before step 3, so **fire is simultaneous**: no
//!    seat's shot lands before another's choice (decision 3).
//! 2. **Land.** Every shell whose flight ends this tick lands where it was
//!    aimed, with no lead, so a unit that kept walking is missed (decision 3):
//!    it damages every asset inside its splash radius, the firer's own
//!    included (spec section 9's friendly fire), and files a blast carrying its
//!    seat (decision 10; item 144 (2)).
//! 3. **Apply.** Every order filed so far is applied target by target (E32):
//!    the hit points the tick removed from a target -- the orders' sum,
//!    clamped to what was there -- are split among the dealing seats in
//!    proportion to their orders' amounts, as integers by largest remainder
//!    with ties to the lowest seat, the owner's own and seat-less damage
//!    crediting nobody (item 17). The orders are walked through an index
//!    sorted in place by `(target, filing index)`, so nothing allocates.
//!
//! # The rules of engagement (decision 4)
//!
//! The rules of engagement govern a beacon's armed units alone: every gun
//! runs a rote and reads no `roe` (decisions-log item 299 (6)). `HOLD_FIRE`
//! never fires. `RETURN_FIRE` fires only at an enemy asset that
//! damaged one of the seat's own assets within the rules table's under-attack
//! window, read from the attacker memory every applied order fills
//! ([`crate::tables::Arms`]), and an asset in range of the firer. `FREE_FIRE`
//! fires at any enemy in range, by the asset's targeting rule. An unset `roe`
//! reads as `RETURN_FIRE`, except on a Defend or an Attack beacon, where it
//! reads as `FREE_FIRE` (item 148 (2); S2's `dfnd` and `atk`); a unit follows
//! its home beacon's Common settings. Return fire is announced
//! (`returned_fire`), once per engagement rather than once per shot: the shot
//! that opens it, fired after the weapon stood ready for at least a tick. A
//! Push opens every engagement anew, so return fire that runs on into the
//! next Push is announced there again (decisions-log item 253).
//!
//! # Targeting (decisions 8, 21 and 41; M3)
//!
//! * **Every gun** (the Sentry, the autocannon, the mortar and the core's
//!   gun) runs a rote ([`crate::rote`]; decisions-log item 299): its cards
//!   say what it fires on, and a raw gun fires on motion, the seat's own
//!   units included. No gun's card reads its own seat's Keybearer while
//!   `structures.sentry_fires_on_own_keybearer` is false (the birthright,
//!   decisions-log item 300 (1)).
//! * **A gun whose shell has a blast** (the mortar) lands it where it aims,
//!   and the blast hits everything in it, the seat's own included (spec
//!   section 9's friendly fire). Two rules sit below every card, as the
//!   birthright does (decisions-log item 301): no shell whose blast would
//!   hold the seat's own Keybearer while the birthright stands, and none
//!   whose blast would hold the gun itself. A contact either rule blocks is
//!   passed over, and the card reads on to the next nearest. A blast that
//!   hits the seat's own is told (`blast_hit_own`).
//! * **The raider**: under `FREE_FIRE`, the nearest enemy structure or
//!   beacon, then any enemy unit; under `RETURN_FIRE`, only the asset that hit
//!   its seat, so it starts no fight (the owner's answer of 2026-10-20).
//! * **A raider guarding under Defend** (S2's `dfnd`): its beacon's quarry
//!   when it is in range, else the enemy unit in range with the highest
//!   threat, ties nearest then lowest id (decisions 12 and 21); under
//!   `RETURN_FIRE`, only an attacker.
//! * **A raider of an Attack beacon's force** (S2's `atk`): its hunted
//!   commander, else its weak point (decision 14), when in range and seen,
//!   then the raider's own rule.
//! * **A breach** (S2's `atk`; decision 41): the Attack writ's order, kept
//!   through S4 as raiders keep their writ's targeting (decisions-log item
//!   299 (13)). A mortar shells the top wall voxel of its seat's first breach
//!   in range and in sight ([`crate::attack::breach_aim`]) before it reads
//!   its rote, under the two blast rules.
//!
//! Every weapon chooses only a target its own eyes see this tick (M7's
//! `sense1a`; `sensing.md`, section 4): its own sensor, by radius and line of
//! sight ([`World::sensor_of`]), never its seat's whole picture. Two orders
//! are the exception, both of them a shell's, which flies over what hides its
//! target. A mortar told of a mark shells the **mark's place**, whatever
//! stands there now and whether or not it sees it ([`crate::marks`]; ruled,
//! `sensing.md`, section 4.1). A breach is the Attack writ's order, and is
//! asked of the picture its Stake's group holds
//! ([`crate::attack::breach_aim`]).
//!
//! Ties everywhere are the squared distance, then the lowest id (E12). Wall
//! voxels are no asset and no target: only a breach shells them (decision
//! 41).
//!
//! # Deaths (E2, E15, E16)
//!
//! The settle function runs in the kill-credit phase, after combat, and is the
//! one `fall` runs again after the voxel phase: kill credit is booked (and the
//! destroyed value and the kill counters with it, [`crate::credit::settle`]),
//! and every unit and structure the tick killed is counted among its seat's
//! losses and leaves a wreck worth `economy.salvage_percent` of its build cost
//! in a table as large as the unit and structure rooms together (decision
//! 25). A wreck that finds the table full buries the oldest wreck first,
//! counted and announced (`wreck_buried`; the ash buries old wrecks). A
//! commander is no asset and leaves none of this (its death defeats its
//! seat, the Match phase's rule); a
//! destroyed beacon is the Match phase's (`beacon_destroyed`, its structures
//! ruined), and a ruin destroyed leaves nothing, being nobody's.
//!
//! # `Stream::Combat`
//!
//! Spread, where a weapon has any, is drawn from `Stream::Combat` keyed by
//! `(tick, seat, asset)` and from nowhere else (AGENTS.md section 4.7, E12).
//! No weapon row carries a spread in S2, so nothing draws from it yet; the
//! stream stays reserved for this module, and `tests/combat.rs`'
//! `the_combat_stream_is_drawn_from_nowhere_else` holds every other module
//! away from it.

use core::num::NonZeroU8;

use super::{DamageDrop, DamageOrder, DamageTarget, World};
use crate::arms::{Threat, WeaponRow};
use crate::attack::Party;
use crate::events::{ContactKind, Emission, EventKind};
use crate::ids::Row;
use crate::knowledge::{AssetId, Position};
use crate::math::fixed::{Fx, Sq};
use crate::math::quantity::{Damage, Hp, Money, TICK_HZ};
use crate::runner::MatchPhase;
use crate::sight::Target;
use crate::tables::{
    Armament, Arms, BeaconId, SeatId, StructureId, StructureKind, Tally, UnitId, UnitKind,
};
use crate::voxels::VoxelEdit;

/// The rules of engagement as the combat phase reads them (decision 4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Roe {
    /// `HOLD_FIRE`: never fires.
    Hold,
    /// `RETURN_FIRE`: fires only at an enemy asset that damaged one of the
    /// seat's own assets within the under-attack window.
    Return,
    /// `FREE_FIRE`: fires at any enemy in range.
    Free,
}

impl Roe {
    /// The rules of engagement a beacon's Common `roe` byte reads as, on a
    /// beacon whose writ is `mandate`: a byte this build does not name is
    /// `None` (the beacon table's restore refuses one, and a compiled playbook
    /// cannot write one).
    ///
    /// **The unset default is the mandate's** (the owner's answer of
    /// 2026-10-20): an unset `0` reads as `RETURN_FIRE` (decision 4, the fifth
    /// omitted-setting default) on Build, Mine and Survey, and as `FREE_FIRE`
    /// on Defend and Attack (the owner's rulings of 2026-10-20). S2's `dfnd`
    /// added the Defend arm with the Defend mandate, and S2's `atk` the Attack
    /// arm with the Attack mandate.
    #[must_use]
    pub const fn of_setting(roe: u8, mandate: crate::seams::MandateKind) -> Option<Roe> {
        match (roe, mandate) {
            (0, crate::seams::MandateKind::Defend | crate::seams::MandateKind::Attack) | (3, _) => {
                Some(Roe::Free)
            }
            (0 | 2, _) => Some(Roe::Return),
            (1, _) => Some(Roe::Hold),
            _ => None,
        }
    }
}

/// Why combat could not file what it chose (an unhashed diagnostic, counted
/// under its reason, never silent). Every room is sized so that a legal world
/// cannot fill it (E5, E13), so each count stays at zero; the tests hold it
/// there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CombatDrop {
    /// A shot found the damage queue full.
    DamageQueueFull,
    /// A shell found the shell table full.
    ShellsFull,
    /// A landing's blast found the edit queue full.
    EditQueueFull,
    /// A kill-credit share found its asset's three slots taken, or the
    /// counter table full.
    CreditUnbooked,
    /// A wreck found its table full with no wreck in it to bury.
    NoWreckRoom,
    /// A shell named a weapon this build does not arm, or one with no shell.
    UnknownWeapon,
    /// A landing's blast named no voxel of the map.
    BlastOffTheMap,
    /// A death's `killing_shot` line could not be written, because the
    /// world's own tables disagreed about its order, its victim or an Attack
    /// row (decisions-log item 258). The death stands; only the line is lost.
    KillingShotUntold,
    /// A shot found the tick's shot list full ([`World::shots`]), so a host
    /// is not told it was fired. The shot stands; only its telling is lost.
    ShotUntold,
    /// A rote's card was locked to its machine on a ready beat other than by
    /// the grade ([`crate::rote::lock`]): its sensor does not read its
    /// reading, which the Ledger refuses at the seal (`E0522`) and only a
    /// fixture can install, or it names a word the seat does not hold. The
    /// card is skipped and the machine reads on (decisions-log item 290 (1)).
    CardLocked,
}

impl CombatDrop {
    /// Every reason.
    pub const ALL: [CombatDrop; 10] = [
        CombatDrop::DamageQueueFull,
        CombatDrop::ShellsFull,
        CombatDrop::EditQueueFull,
        CombatDrop::CreditUnbooked,
        CombatDrop::NoWreckRoom,
        CombatDrop::UnknownWeapon,
        CombatDrop::BlastOffTheMap,
        CombatDrop::KillingShotUntold,
        CombatDrop::ShotUntold,
        CombatDrop::CardLocked,
    ];

    /// The reason's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CombatDrop::DamageQueueFull => "damage_queue_full",
            CombatDrop::ShellsFull => "shells_full",
            CombatDrop::EditQueueFull => "edit_queue_full",
            CombatDrop::CreditUnbooked => "credit_unbooked",
            CombatDrop::NoWreckRoom => "no_wreck_room",
            CombatDrop::UnknownWeapon => "unknown_weapon",
            CombatDrop::BlastOffTheMap => "blast_off_the_map",
            CombatDrop::KillingShotUntold => "killing_shot_untold",
            CombatDrop::ShotUntold => "shot_untold",
            CombatDrop::CardLocked => "card_locked",
        }
    }

    const fn slot(self) -> usize {
        match self {
            CombatDrop::DamageQueueFull => 0,
            CombatDrop::ShellsFull => 1,
            CombatDrop::EditQueueFull => 2,
            CombatDrop::CreditUnbooked => 3,
            CombatDrop::NoWreckRoom => 4,
            CombatDrop::UnknownWeapon => 5,
            CombatDrop::BlastOffTheMap => 6,
            CombatDrop::KillingShotUntold => 7,
            CombatDrop::ShotUntold => 8,
            CombatDrop::CardLocked => 9,
        }
    }
}

/// What the combat phase did, counted since the world was built: the unhashed
/// work counter beside [`crate::seams::WorkCounter`] that shots are counted in
/// instead of an event per shot (E15), and every [`CombatDrop`]. Diagnostic,
/// never hashed, never snapshotted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CombatCounts {
    shots: u64,
    shells_fired: u64,
    shells_landed: u64,
    drops: [u64; 10],
}

/// One shot fired on the tick just run (decisions-log item 289): the asset
/// whose weapon fired, its seat and where the weapon stood. **Derived output,
/// never hashed and never snapshotted**, as the event bus is: nothing in a
/// tick reads it, so a host reads it after the tick to say who saw a gun fire
/// ([`World::shots`]), by the same sight that stamps a world event's
/// witnesses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shot {
    /// The asset whose weapon fired (a unit, a structure or a core).
    pub asset: AssetId,
    /// Its seat.
    pub seat: SeatId,
    /// Where it stood as it fired.
    pub at: [Fx; 3],
}

impl CombatCounts {
    /// Shots fired, direct and indirect.
    #[must_use]
    pub const fn shots(&self) -> u64 {
        self.shots
    }

    /// Shells fired.
    #[must_use]
    pub const fn shells_fired(&self) -> u64 {
        self.shells_fired
    }

    /// Shells landed.
    #[must_use]
    pub const fn shells_landed(&self) -> u64 {
        self.shells_landed
    }

    /// How many were dropped for `reason`.
    #[must_use]
    pub fn dropped(&self, reason: CombatDrop) -> u64 {
        let Some(count) = self.drops.get(reason.slot()) else {
            return 0;
        };
        *count
    }

    /// How many were dropped in all.
    #[must_use]
    pub fn dropped_total(&self) -> u64 {
        self.drops.iter().fold(0, |sum, n| sum.saturating_add(*n))
    }

    /// Count one drop. A `u64` of drops is never reached, so the add
    /// saturates by rule rather than failing a tick over a diagnostic.
    fn drop(&mut self, reason: CombatDrop) {
        if let Some(count) = self.drops.get_mut(reason.slot()) {
            *count = count.saturating_add(1);
        }
    }
}

/// One armed asset in the firing order: `(seat, tag, id)`, its row beside.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) struct Firer {
    seat: u8,
    tag: u8,
    id: u32,
    row: Row,
}

/// A candidate target: what an order names, its id, where it stands and its
/// squared distance from the firer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Mark {
    target: DamageTarget,
    asset: AssetId,
    at: [Fx; 3],
    d2: Sq,
}

impl Mark {
    /// The tie-break key: nearest, then lowest id (E12).
    fn key(&self) -> (Sq, u32) {
        (self.d2, self.asset.raw())
    }
}

/// The one of two found contacts a gun takes: the lower rank
/// ([`World::rank`]), then the nearer ([`Mark::key`]), and the one held where
/// both are equal.
fn first(held: Option<(i64, Found)>, found: (i64, Found)) -> (i64, Found) {
    let key = |of: &(i64, Found)| (of.0, of.1.0.key());
    match held {
        Some(held) if key(&held) <= key(&found) => held,
        _ => found,
    }
}

/// The nearer of two marks by [`Mark::key`].
fn nearer(held: Option<Mark>, found: Mark) -> Mark {
    match held {
        Some(held) if held.key() <= found.key() => held,
        _ => found,
    }
}

/// What an order names to hit `asset`, or `None` for a wreck, which nothing
/// fires on.
fn target_of(asset: AssetId) -> Option<DamageTarget> {
    Some(match asset.tag() {
        AssetId::TAG_UNIT => DamageTarget::Unit(UnitId::new(asset.index())),
        AssetId::TAG_STRUCTURE => DamageTarget::Structure(StructureId::new(asset.index())),
        AssetId::TAG_BEACON => DamageTarget::Beacon(BeaconId::new(asset.index())),
        _ => return None,
    })
}

/// What one firer is, read once.
#[derive(Clone, Copy, Debug)]
struct Gun {
    seat: u8,
    asset: AssetId,
    at: [Fx; 3],
    weapon: WeaponRow,
    armament: Armament,
    roe: Roe,
    /// Whose guard it is, when it is one: its Stake's, on the Defend writ (S2's
    /// `dfnd`), or a record's of such a writ (M8's `orders3`).
    guarding: Option<Party>,
    /// Whose raid it is on, when it is a raider on one: its Attack Stake's (S2's
    /// `atk`), or a force's that goes on without its Stake (M8's `orders2`).
    raiding: Option<Party>,
    /// What a gun is as a machine that runs a rote (S4's slice 1; every gun
    /// from M3): the beacon whose rote it runs, which machine it is and the
    /// way its arc faces. `None` for a unit, which has a rule of its own.
    machine: Option<Mount>,
    /// Its own eyes: the sensor it chooses through ([`World::sensor_of`]), or
    /// `None` when it has none, and then it sees nothing.
    eyes: Option<crate::sight::Sensor>,
}

/// A gun as a machine that runs a rote ([`crate::rote`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Mount {
    /// The beacon whose rote it runs: the beacon whose Build target raised a
    /// structure, and a core's own beacon.
    pub(super) home: BeaconId,
    /// Which machine it is.
    pub(super) machine: crate::rote::Machine,
    /// Which rote it runs: the installed one, or its basic one while it is
    /// stripped (M6's `tamp0`).
    pub(super) runs: crate::rote::Runs,
    /// The way its arc faces, quarter turns clockwise from north, for a
    /// machine with an arc; `None` for a gun that senses its whole reach.
    pub(super) facing: Option<crate::tables::QuarterTurns>,
}

impl Mount {
    /// Whether the machine's sensor covers `to` from `from`, the gun's range
    /// apart: its arc's quarter, or every direction for a gun with no arc.
    pub(super) fn covers(self, from: [Fx; 3], to: [Fx; 3]) -> bool {
        self.facing
            .is_none_or(|facing| crate::rote::in_quarter(facing, from, to))
    }
}

/// A fire card's shot as the fire pass reads it: the shot, and the seat's own
/// units its judgement or its chooser reads ([`World::own_units_near`]).
#[derive(Clone, Copy, Debug)]
struct Aim<'a> {
    shot: crate::rote::Shot,
    own: &'a [Row],
}

/// Which of a machine's challenges a card reads ([`World::nearest_challenged`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Challenged {
    /// One that answered: `answered`.
    Answered,
    /// One that moved on this beat and did not answer: `unanswered_in_*`.
    Unanswered,
    /// One that did not answer, inside the holding of the machine's Stake,
    /// moving or not: `stranger_in_holding` (M5, the arming alg).
    Stranger,
}

/// A contact a card's reading found: the mark, what it is and its seat.
type Found = (Mark, ContactKind, u8);

/// What a seat's network says of a marked contact ([`World::word_of`]; M6,
/// `study.md` section 3.7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Word {
    /// A Stake not in doubt marked it: `marked_in_range`, and the chooser
    /// that puts a marked contact first.
    Counts,
    /// Only Stakes in doubt marked it: `unconfirmed_in_range`.
    Unconfirmed,
}

/// Whether `point` lies within `width` of the segment from `from` to `to`
/// and ahead of `from`, all in Q16.16 voxels (the clear line's test; M5,
/// `study.md` section 3.1): a point behind or level with the gun is off the
/// line of fire.
/// No square root and no division: the squared distance to the segment is
/// compared through its products. Each delta is first cut to Q8.8, so no
/// product of two squared lengths can leave an `i128` whatever the
/// coordinates (a delta of `2^32` raw is `2^24`, a squared length below
/// `2^50`, a product below `2^101`); the 1/256 voxel it costs is far below
/// any width the rules table can state.
fn near_segment(from: [Fx; 3], to: [Fx; 3], point: [Fx; 3], width: Fx) -> bool {
    let delta = |a: [Fx; 3], b: [Fx; 3]| -> [i128; 3] {
        let mut out = [0_i128; 3];
        for ((slot, a), b) in out.iter_mut().zip(a).zip(b) {
            *slot = (i128::from(b.raw()) - i128::from(a.raw())) >> 8;
        }
        out
    };
    let dot = |a: [i128; 3], b: [i128; 3]| -> i128 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
    let line = delta(from, to);
    let offset = delta(from, point);
    let width = i128::from(width.raw()) >> 8;
    let width2 = width * width;
    let along = dot(offset, line);
    let length2 = dot(line, line);
    if length2 == 0 {
        return dot(offset, offset) <= width2;
    }
    // Behind the muzzle, or level with it, is not on the line of fire: a
    // friend beside or behind the gun never holds its shot.
    if along <= 0 {
        return false;
    }
    if along >= length2 {
        let beyond = delta(to, point);
        return dot(beyond, beyond) <= width2;
    }
    // Squared distance to the line is |offset|² - along²/|line|²; times
    // |line|², which is positive here.
    dot(offset, offset) * length2 - along * along <= width2 * length2
}

/// Which targets a unit's rule reaches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rule {
    /// The raider: structures and beacons, then attackers.
    SitesThenAttackers,
    /// A raider guarding under Defend (decision 21; S2's `dfnd`): its
    /// beacon's quarry, else the highest threat among the enemy units in
    /// range, ties nearest then lowest id (decision 12).
    Guard(Party),
    /// A raider of an Attack beacon's force (S2's `atk`; decision 14): its
    /// hunted commander or its weak point in range, then the raider's own
    /// rule.
    Raid(Party),
}

/// The distance between two points, Q16.16: the integer square root of their
/// squared distance (`u64::isqrt`, exact and integer, AGENTS.md section 4.2).
/// `None` past an `Fx`, which no map reaches.
fn distance(a: [Fx; 3], b: [Fx; 3]) -> Option<Fx> {
    let squared = u64::try_from(Sq::between(a, b).raw()).ok()?;
    i32::try_from(squared.isqrt()).ok().map(Fx::from_raw)
}

/// The farthest a walker of `speed` (cost units a second) can be from where
/// it stands after `ticks`, Q16.16, rounded up: the walk the Keybearer blast
/// rule widens the splash by ([`World::blast_allowed`]; decisions-log item
/// 304). It is an upper bound over the router's own walk
/// ([`crate::pathing::Router::advance`]): a walker banks `speed` a tick and
/// spends a step's cost times [`TICK_HZ`] to take it, and may hold up to one
/// dearest step's price less one already banked, so it spends at most that
/// plus `speed` times `ticks`. Each step moves it one column across or
/// diagonally and at most one voxel up or down ([`crate::pathing::Surface`]'s
/// step rule), so the most distance a cost unit buys is the greatest of the
/// four steps' length over cost: level and climbing, square and diagonal.
/// The bound is that ratio times what it can spend. A walk past an `Fx`
/// saturates, which only widens the rule, so a gun holds rather than risk
/// it. A walker that cannot move walks nowhere.
fn walk_reach(costs: crate::pathing::StepCosts, speed: i32, ticks: u32) -> Fx {
    let Ok(speed) = u128::try_from(speed) else {
        return Fx::from_raw(0);
    };
    if speed == 0 {
        return Fx::from_raw(0);
    }
    // E7: rule: a step cost below zero is refused at load (the loader holds
    // every step cost to a positive cardinal and a diagonal at least as
    // dear), so a negative one is never met; read as free, it is passed over.
    let cost = |value: i32| u128::try_from(value).unwrap_or(0);
    let cardinal = cost(costs.cardinal());
    let diagonal = cost(costs.diagonal());
    let climb = cost(costs.climb());
    let hz = u128::from(TICK_HZ);
    // The banked remainder: below the dearest step's price.
    let banked = cost(costs.max_step()).saturating_mul(hz).saturating_sub(1);
    let spent = banked.saturating_add(speed.saturating_mul(u128::from(ticks)));
    // (squared length, cost) for each step; a free step is no step a
    // loaded table holds (the cardinal step's cost is never zero, and the
    // loader refuses a diagonal below it), so it is passed over.
    let steps = [
        (1_u128, cardinal),
        (2, cardinal.saturating_add(climb)),
        (2, diagonal),
        (3, diagonal.saturating_add(climb)),
    ];
    // The step that buys most length a cost unit: the greatest m / c², by
    // cross-multiplying.
    let Some((squared, dearest)) =
        steps
            .into_iter()
            .filter(|(_, step)| *step > 0)
            .reduce(|best, step| {
                if step.0.saturating_mul(best.1.saturating_mul(best.1))
                    > best.0.saturating_mul(step.1.saturating_mul(step.1))
                {
                    step
                } else {
                    best
                }
            })
    else {
        return Fx::from_raw(i32::MAX);
    };
    // walk = sqrt(squared) * spent / (dearest * TICK_HZ), in raw Q16.16 and
    // rounded up: the square root of squared * (spent << 16)², rounded up,
    // then divided rounding up.
    let scaled = spent.saturating_mul(1 << 16);
    let radicand = squared.saturating_mul(scaled.saturating_mul(scaled));
    let root = radicand.isqrt();
    let root = if root.saturating_mul(root) < radicand {
        root.saturating_add(1)
    } else {
        root
    };
    let divisor = dearest.saturating_mul(hz);
    let walk = root.div_ceil(divisor);
    // E7: rule: a walk past an `Fx` saturates to the widest radius, which
    // only widens the Keybearer rule, so the gun holds its fire.
    Fx::from_raw(i32::try_from(walk).unwrap_or(i32::MAX))
}

/// The voxel a point lies in.
fn voxel_of(point: [Fx; 3]) -> [i32; 3] {
    let [x, y, z] = point;
    [x.floor_voxels(), y.floor_voxels(), z.floor_voxels()]
}

impl World {
    /// The combat phase: fire, land, apply (E2). Firing runs only in a Push;
    /// shells land and orders apply whenever a tick runs, so a host's order
    /// filed between ticks lands at the next one.
    pub(super) fn run_combat(&mut self) {
        if self.match_state.phase() == MatchPhase::Push {
            // S4's slice 2: every challenge is put or dropped before any gun
            // fires, so a card reads only challenges of earlier beats.
            self.forget_fallen_machines();
            self.challenge_pass();
            // S4's slice 3: every mark is posted, refreshed or lapsed before
            // any gun fires, so a card reads only marks of earlier beats.
            self.mark_pass();
            self.fire_all();
        }
        self.land_shells();
        self.apply_damage();
    }

    /// Every armed asset that can, fires, in `(seat, kind, id)` order (E12).
    fn fire_all(&mut self) {
        let tick = self.tick.raw();
        let mut order = core::mem::take(&mut self.fire_order);
        let mut attackers = core::mem::take(&mut self.attackers);
        let mut rows = core::mem::take(&mut self.fire_rows);
        self.gather_firers(&mut order);
        // item 62: the key is (seat, tag, id, row), and an id is unique within
        // its tag, so the order is total.
        order.sort_unstable();
        self.gather_attackers(tick, &mut attackers);
        for firer in &order {
            self.fire_one(*firer, &attackers, &mut rows);
        }
        order.clear();
        attackers.clear();
        rows.clear();
        self.fire_order = order;
        self.attackers = attackers;
        self.fire_rows = rows;
    }

    /// Every asset that carries a weapon and is still its seat's: units and
    /// structures by their kind's row, and every seat's core.
    fn gather_firers(&self, out: &mut Vec<Firer>) {
        out.clear();
        let units = self
            .units
            .ids()
            .iter()
            .zip(self.units.seats())
            .zip(self.units.kinds())
            .zip(self.units.hit_points())
            .zip(Row::all());
        for ((((id, seat), kind), hp), row) in units {
            let armed =
                UnitKind::from_id(*kind).is_some_and(|kind| self.rules.unit(kind).weapon.is_some());
            if armed && hp.is_alive() && SeatId::new(*seat).is_some() {
                out.push(Firer {
                    seat: *seat,
                    tag: AssetId::TAG_UNIT,
                    id: *id,
                    row,
                });
            }
        }
        let structures = self
            .structures
            .ids()
            .iter()
            .zip(self.structures.seats())
            .zip(self.structures.kinds())
            .zip(self.structures.hit_points())
            .zip(self.structures.building())
            .zip(Row::all());
        for (((((id, seat), kind), hp), building), row) in structures {
            let armed = StructureKind::from_id(*kind)
                .and_then(|kind| self.rules.structure(kind))
                .is_some_and(|row| row.weapon.is_some());
            if armed && hp.is_alive() && !*building && SeatId::new(*seat).is_some() {
                out.push(Firer {
                    seat: *seat,
                    tag: AssetId::TAG_STRUCTURE,
                    id: *id,
                    row,
                });
            }
        }
        let beacons = self
            .beacons
            .ids()
            .iter()
            .zip(self.beacons.seats())
            .zip(self.beacons.hit_points())
            .zip(Row::all());
        for (((id, seat), hp), row) in beacons {
            let core = crate::power::core_of(self, SeatId::new(*seat)) == Some(BeaconId::new(*id));
            if core && hp.is_alive() && SeatId::new(*seat).is_some() {
                out.push(Firer {
                    seat: *seat,
                    tag: AssetId::TAG_BEACON,
                    id: *id,
                    row,
                });
            }
        }
    }

    /// Every `(seat, attacker)` pair an own asset of that seat remembers from
    /// inside the under-attack window, sorted and without repeats: the set
    /// `RETURN_FIRE` answers from (decision 4). Read before anybody fires, so
    /// it is the attacks of earlier ticks, never this tick's.
    fn gather_attackers(&self, tick: u32, out: &mut Vec<(u8, u32)>) {
        out.clear();
        let window = self.rules.combat().under_attack_window_ms.to_ticks_ceil();
        let fresh = |arms: &Arms| {
            arms.attacker != crate::tables::NO_ATTACKER
                && arms.attacked_at != crate::tables::NEVER_ATTACKED
                && tick.saturating_sub(arms.attacked_at) <= window
        };
        let tables = [
            (
                self.units.seats(),
                self.units.arms(),
                self.units.hit_points(),
            ),
            (
                self.structures.seats(),
                self.structures.arms(),
                self.structures.hit_points(),
            ),
            (
                self.beacons.seats(),
                self.beacons.arms(),
                self.beacons.hit_points(),
            ),
        ];
        for (seats, arms, hps) in tables {
            for ((seat, arms), hp) in seats.iter().zip(arms).zip(hps) {
                if hp.is_alive() && SeatId::new(*seat).is_some() && fresh(arms) {
                    out.push((*seat, arms.attacker));
                }
            }
        }
        // Each seat's own memory of the last attack on any of its assets, so
        // an attacker whose victim died is answered too.
        for (seat, arms) in self.seats.seats().iter().zip(self.seats.attacks()) {
            if fresh(arms) {
                out.push((*seat, arms.attacker));
            }
        }
        // item 62: the key is the whole pair, and `dedup` removes the only
        // equal elements, so the order is total.
        out.sort_unstable();
        out.dedup();
    }

    /// What one firer is, or `None` when it cannot fire this tick: its weapon
    /// is cooling down, its home is dark or gone (a unit's and a structure's;
    /// a core runs off the bore and is never shed, spec section 5), or its
    /// rules of engagement hold its fire.
    fn gun_of(&self, firer: Firer) -> Option<Gun> {
        self.gun_of_on(firer, true)
    }

    /// [`World::gun_of`], or with `ready` false the same reading of a gun
    /// between two shots: what a machine signals with on every beat
    /// ([`World::mark_pass`]).
    fn gun_of_on(&self, firer: Firer, ready: bool) -> Option<Gun> {
        let tick = self.tick.raw();
        let index = firer.row.index();
        let mut machine = None;
        let (arms, at, weapon, armament, home) = match firer.tag {
            AssetId::TAG_UNIT => {
                let kind = UnitKind::from_id(*self.units.kinds().get(index)?)?;
                (
                    *self.units.arms().get(index)?,
                    *self.units.positions().get(index)?,
                    self.rules.unit(kind).weapon?,
                    Armament::Unit(kind),
                    Some(self.units.homes().get(index).copied()?),
                )
            }
            AssetId::TAG_STRUCTURE => {
                let kind = StructureKind::from_id(*self.structures.kinds().get(index)?)?;
                let home = self.structures.homes().get(index).copied()?;
                // Cannot miss: the rules table arms only a kind that runs a
                // rote (`RulesTable::from_message` refuses a weapon on any
                // other), and only an armed structure is gathered to fire.
                let rote_machine = crate::rote::Machine::of_kind(kind)?;
                let facing = if rote_machine.has_arc() {
                    Some(crate::tables::QuarterTurns::new(u32::from(
                        *self.structures.rotations().get(index)?,
                    ))?)
                } else {
                    None
                };
                machine = Some(Mount {
                    home,
                    machine: rote_machine,
                    runs: self.structure_runs(index),
                    facing,
                });
                (
                    *self.structures.arms().get(index)?,
                    *self.structures.positions().get(index)?,
                    self.rules.structure(kind)?.weapon?,
                    Armament::Structure(kind),
                    Some(home),
                )
            }
            _ => {
                // A core's gun runs off the bore: it is never shed and reads
                // no beacon's settings, and runs the rote installed at its
                // own beacon (decisions-log item 299 (1)).
                machine = Some(Mount {
                    home: BeaconId::new(firer.id),
                    machine: crate::rote::Machine::Core,
                    runs: self.core_runs(index),
                    facing: None,
                });
                (
                    *self.beacons.arms().get(index)?,
                    *self.beacons.positions().get(index)?,
                    self.rules.core_weapon(),
                    Armament::Core,
                    None,
                )
            }
        };
        if ready && tick < arms.ready_at {
            return None;
        }
        let (roe, guarding, raiding) = match home {
            None => (Roe::Free, None, None),
            Some(home) => {
                if !crate::power::beacon_is_live(self, home) {
                    return None;
                }
                let row = self.beacons.row_of(home).ok()?;
                let mandate =
                    crate::seams::MandateKind::from_id(*self.beacons.mandates().get(row.index())?)?;
                let raider = armament == Armament::Unit(UnitKind::Raider);
                let (guarding, raiding) = self.party_of_gun(firer, raider.then_some(mandate));
                // A machine that runs a rote has no rules of engagement:
                // everything it does is on a card, and its beacon's setting
                // neither holds its fire nor frees it (`holdfast.md`,
                // section 2).
                let roe = if machine.is_some() {
                    Roe::Free
                } else {
                    let unit = (firer.tag == AssetId::TAG_UNIT).then_some(index);
                    self.unit_roe(row.index(), (unit, raiding), mandate)?
                };
                (roe, guarding, raiding)
            }
        };
        if roe == Roe::Hold {
            return None;
        }
        let asset = match firer.tag {
            AssetId::TAG_UNIT => AssetId::of_unit(UnitId::new(firer.id)).ok()?,
            AssetId::TAG_STRUCTURE => AssetId::of_structure(StructureId::new(firer.id)).ok()?,
            _ => AssetId::of_beacon(BeaconId::new(firer.id)).ok()?,
        };
        Some(Gun {
            seat: firer.seat,
            asset,
            at,
            weapon,
            armament,
            roe,
            guarding,
            raiding,
            machine,
            eyes: self.sensor_of(asset),
        })
    }

    /// Whose guard a raider is, and whose raid it is on: one or the other, or
    /// neither. `mandate` is its home's, and `None` for any other gun.
    fn party_of_gun(
        &self,
        firer: Firer,
        mandate: Option<crate::seams::MandateKind>,
    ) -> (Option<Party>, Option<Party>) {
        let Some((mandate, party)) = mandate.zip(self.party_of(firer.row.index())) else {
            return (None, None);
        };
        if self.attack.raid_of(party).is_some() {
            return (None, Some(party));
        }
        let writ = match party {
            Party::Kept(key) => self.kept.record(key).map(|kept| kept.mandate),
            Party::Stake(_) | Party::Force(_) => Some(mandate),
        };
        let guards = writ == Some(crate::seams::MandateKind::Defend);
        (guards.then_some(party), None)
    }

    /// The rules of engagement of a unit homed to the Stake in beacon row `row`,
    /// of `mandate`: the ones the Stake holds, or, for a raider of the party
    /// `raiding`, the ones that goes by (`sensing.md`, sections 3.4 and 4.1), or, for
    /// a `unit` on a record, the ones it left with (section 3.5).
    fn unit_roe(
        &self,
        row: usize,
        (unit, raiding): (Option<usize>, Option<Party>),
        mandate: crate::seams::MandateKind,
    ) -> Option<Roe> {
        if let Some(kept) = unit.and_then(|unit| self.kept_of_unit(unit)) {
            return Roe::of_setting(kept.common.roe, kept.mandate);
        }
        let held = self.beacons.commons().get(row)?.roe;
        let Some(raid) = raiding.and_then(|party| self.attack.raid_of(party)) else {
            return Roe::of_setting(held, mandate);
        };
        Roe::of_setting(raid.force_roe(held), crate::seams::MandateKind::Attack)
    }

    /// Whether `gun`'s own eyes see `target` (M7's `sense1a`).
    fn gun_sees(&self, gun: &Gun, target: Target) -> bool {
        gun.eyes.is_some_and(|eyes| self.sensor_sees(&eyes, target))
    }

    /// A machine reads its rote from the top and the first card whose reading
    /// is true acts (S4's slice 1; [`crate::rote`]). With no true card it
    /// rests: it holds its fire, and forgets what it was firing on
    /// ([`World::disengage`]), so the next shot it deals opens fire again and
    /// is announced. A machine whose Stake is dark or dormant on a ready beat
    /// forgets it the same way ([`World::fire_one`]). It is reached only on a
    /// beat its gun stands ready ([`World::gun_of`]), so a gun between two
    /// shots at one target has not rested.
    ///
    /// Each card is read through the lock ([`crate::rote::lock`]). From S4's
    /// slice 2 a card that needs a grade above the one in force at the
    /// machine's Stake is skipped, and the machine reads on down its list
    /// (`holdfast.md`, section 3, rule 3). The first skipped card that would
    /// otherwise have acted (its machine's motion sensor reads a contact) is
    /// told once when its skipping begins ([`World::tell_skip`]). A card its
    /// sensor does not read, which the Ledger refuses at the seal and only a
    /// fixture can install, or one naming a word the seat does not hold, is
    /// skipped and counted ([`CombatDrop::CardLocked`]). A card whose action
    /// is to hold fire rests the machine, as no true card does, and reads
    /// nothing below it.
    fn run_rote(&mut self, firer: Firer, gun: &Gun, machine: Mount, rows: &mut Vec<Row>) {
        // Cannot miss: `gun_of` found the machine's home live before its gun
        // was handed here, and a live beacon has a row and a record. A home
        // with none rests the machine, as a dark one does.
        let Some(in_force) = self.grade_in_force(machine.home) else {
            self.disengage(firer);
            return;
        };
        let held = self.algs_of(gun.seat);
        // The seat's own units a shot's judgement reads, gathered once a beat
        // and only when a card that may act holds a shot that reads them.
        let mut own = core::mem::take(&mut self.own_rows);
        own.clear();
        if self.rote_reads_own(machine, in_force, held) {
            self.own_units_near(gun, machine.home, &mut own);
        }
        self.run_cards(firer, gun, machine, rows, (in_force, held), &own);
        own.clear();
        self.own_rows = own;
    }

    /// [`World::run_rote`]'s read down the list, for a seat holding `held`
    /// at a Stake whose grade in force is `in_force`, with the seat's own
    /// units near the gun in `own` (empty unless a shot reads them).
    fn run_cards(
        &mut self,
        firer: Firer,
        gun: &Gun,
        machine: Mount,
        rows: &mut Vec<Row>,
        (in_force, held): (crate::holdfast::Grade, crate::rote::Algs),
        own: &[Row],
    ) {
        let mut skipped: Option<(u8, crate::holdfast::Grade, ContactKind, u8)> = None;
        let mut any_skipped = false;
        // Each card with its place in the list, from 1, as the recap says it.
        for (index, place) in (0..crate::rote::MAX_ROTE_CARDS).zip(1_u8..) {
            let Some(card) = self
                .rotes
                .card(machine.home, machine.machine, machine.runs, index)
            else {
                break;
            };
            let locked = crate::rote::lock(machine.machine, card, in_force, held);
            if matches!(
                locked,
                Err(crate::rote::Locked::Level(_) | crate::rote::Locked::Alg(_))
            ) {
                self.combat.drop(CombatDrop::CardLocked);
                continue;
            }
            let grade_locked = locked.is_err();
            // A skipped signal card decides nothing about the gun, so the
            // fire pass neither tells it nor counts it; the Ledger warns of it
            // before the Push (`W0505`).
            if grade_locked && card.act.signals() {
                continue;
            }
            // Only a card that fires is held to the blast rules and its
            // shot's judgement: a hold reads what is there, and a mark is no
            // shot.
            let aim = match card.act {
                crate::rote::Act::Fire(shot) => Some(Aim { shot, own }),
                crate::rote::Act::HoldFire | crate::rote::Act::Mark => None,
            };
            if grade_locked {
                any_skipped = true;
                if skipped.is_none()
                    && let Some((_, kind, seat)) = self.nearest_mover(gun, machine, rows, aim)
                {
                    skipped = Some((place, card.needs(), kind, seat));
                }
                continue;
            }
            // A signal settles nothing about the gun: it acts in the mark
            // pass, and the first true card of each kind acts (S4's slice 3;
            // `holdfast.md`, section 12).
            if card.act.signals() {
                continue;
            }
            let Some((mark, kind, seat)) =
                self.read_card(gun, machine, card.when, rows, in_force, aim)
            else {
                continue;
            };
            self.tell_skip(gun, (skipped, any_skipped), in_force);
            match card.act {
                crate::rote::Act::Fire(_) => {
                    let reading = card.when;
                    let card = (place, reading, machine.machine);
                    if self.fire_on_card(firer, gun, mark, card, (kind, seat))
                        && matches!(
                            reading,
                            crate::rote::Reading::UnansweredInArc
                                | crate::rote::Reading::UnansweredInReach
                                | crate::rote::Reading::StrangerInHolding
                        )
                    {
                        self.note_challenge(gun, machine.home, mark.asset);
                    }
                }
                crate::rote::Act::HoldFire => self.disengage(firer),
                // Passed over above.
                crate::rote::Act::Mark => {}
            }
            return;
        }
        self.tell_skip(gun, (skipped, any_skipped), in_force);
        self.disengage(firer);
    }

    /// What a card's reading finds for the machine on this beat: the contact
    /// it reads that the card takes, with its kind and seat, or `None` when
    /// the reading is false. `aim`, for a card whose action is to fire: a
    /// contact the blast rules or the shot's check pass over
    /// ([`World::shot_allowed`]) is no contact, and the contact taken is the
    /// one the shot's chooser ranks first ([`World::rank`]); any other card
    /// reads the nearest of what is there.
    fn read_card(
        &self,
        gun: &Gun,
        machine: Mount,
        when: crate::rote::Reading,
        rows: &mut Vec<Row>,
        in_force: crate::holdfast::Grade,
        aim: Option<Aim<'_>>,
    ) -> Option<Found> {
        match when {
            crate::rote::Reading::MotionInArc | crate::rote::Reading::MotionInReach => {
                self.nearest_mover(gun, machine, rows, aim)
            }
            crate::rote::Reading::Answered => {
                // A friend is one that answered a challenge, or, at a Stake
                // Vouched in force, one of the seat's units that carries the
                // kin tag, read at once and never challenged (M5's
                // `study1k`). The nearer of the two by every gun's ranking.
                let challenged = self.nearest_challenged(gun, machine, Challenged::Answered, aim);
                let kin = if in_force >= crate::holdfast::Grade::Vouched {
                    self.nearest_kin(gun, machine, rows, aim)
                } else {
                    None
                };
                self.nearer(gun, machine, aim, challenged, kin)
            }
            crate::rote::Reading::UnansweredInArc | crate::rote::Reading::UnansweredInReach => {
                self.nearest_challenged(gun, machine, Challenged::Unanswered, aim)
            }
            crate::rote::Reading::StrangerInHolding => {
                self.nearest_challenged(gun, machine, Challenged::Stranger, aim)
            }
            crate::rote::Reading::MarkedInRange => {
                // Commissioned is in force only at a joined Stake: the card
                // was skipped otherwise.
                if in_force < crate::holdfast::Grade::Commissioned {
                    return None;
                }
                self.nearest_marked(gun, machine, aim, Word::Counts)
            }
            crate::rote::Reading::UnconfirmedInRange => {
                if in_force < crate::holdfast::Grade::Commissioned {
                    return None;
                }
                self.nearest_marked(gun, machine, aim, Word::Unconfirmed)
            }
            crate::rote::Reading::StructureInSight => {
                if in_force < crate::holdfast::Grade::Commissioned {
                    return None;
                }
                self.nearest_structure_in_sight(gun)
            }
        }
    }

    /// Whether the mark `posted` reached a Stake of `seat`'s on the network
    /// component `network` by `tick`: a mark of that seat, posted on an
    /// earlier beat (a mark is read only from a later beat than the one it
    /// was posted on), by a poster on the same component. The one test of
    /// what reaches a Stake (`holdfast.md`, section 8); whether it counts is
    /// its poster's doubt ([`World::word_of`]).
    fn mark_reached(
        &self,
        posted: &crate::marks::MarkRow,
        seat: u8,
        network: u32,
        tick: u32,
    ) -> bool {
        posted.seat == seat
            && posted.posted < tick
            && self
                .beacons
                .row_of(posted.poster)
                .ok()
                .and_then(|row| self.network.component(row.index()))
                == Some(network)
    }

    /// What the network says of `seat`'s contact `contact` at a Stake on the
    /// network component `network`, by `tick` (M6, `study.md` section 3.7):
    /// [`Word::Counts`] where a mark that reached it was posted by a Stake not
    /// in doubt, [`Word::Unconfirmed`] where only Stakes in doubt posted one,
    /// and `None` where no mark reached it. Derived from the marks and the
    /// Stakes' doubt each time it is asked, and never stored: a doubt, or a
    /// scan that ends one, changes it at once.
    fn word_of(&self, contact: AssetId, seat: u8, network: u32, tick: u32) -> Option<Word> {
        let mut word = None;
        for posted in self.marks.rows() {
            if posted.contact != contact.raw() || !self.mark_reached(posted, seat, network, tick) {
                continue;
            }
            if !self.beacons.is_in_doubt(posted.poster) {
                return Some(Word::Counts);
            }
            word = Some(Word::Unconfirmed);
        }
        word
    }

    /// The nearest contact a mark that reached the machine's Stake names and
    /// whose `word` is the one asked for ([`World::word_of`]), inside its
    /// weapon's range in any direction, with what it is and its seat (S4's
    /// slice 3; `gp.v1.MarkedInRange`, and M6's `gp.v1.UnconfirmedInRange`).
    /// A mark reaches the Stake while the network joined both it and the Stake
    /// that posted it into one network at the last tick's end, and only from a
    /// later beat than the one it was first posted on.
    ///
    /// Which mark a machine takes, and where it fires, is the machine's
    /// ([`World::take_mark`]). Two marks of one contact at one distance are
    /// told apart by the table's order, the earlier posted first. Nor, for a
    /// card that fires, is one the blast rules or the shot's check pass over
    /// ([`World::shot_allowed`]).
    fn nearest_marked(
        &self,
        gun: &Gun,
        machine: Mount,
        aim: Option<Aim<'_>>,
        word: Word,
    ) -> Option<Found> {
        let tick = self.tick.raw();
        let home = self.beacons.row_of(machine.home).ok()?.index();
        let network = self.network.component(home)?;
        let reach = Sq::of_radius(gun.weapon.range());
        let mut best: Option<(i64, Found)> = None;
        for posted in self.marks.rows() {
            // The word is the contact's, and the place is the mark's: one
            // that counts is taken at a Stake's not in doubt, never at the
            // place a Stake in doubt gives it.
            let doubted = self.beacons.is_in_doubt(posted.poster);
            if !self.mark_reached(posted, gun.seat, network, tick)
                || doubted == (word == Word::Counts)
            {
                continue;
            }
            let Some(found) = self.take_mark(gun, machine, posted) else {
                continue;
            };
            let (mark, _, seat) = found;
            if mark.d2 > reach
                || !self.shot_allowed(gun, aim, mark.at, seat)
                || self.word_of(mark.asset, gun.seat, network, tick) != Some(word)
            {
                continue;
            }
            let rank = self.rank(gun, machine, aim, &mark);
            best = Some(first(best, (rank, found)));
        }
        best.map(|(_, found)| found)
    }

    /// The nearest standing structure or Stake of another seat inside the
    /// machine's own eyes, in any direction (M7's
    /// [`crate::rote::Reading::StructureInSight`]; `sensing.md`, section 4.1):
    /// one still going up among them, and a ruin, which is nobody's, not. Its
    /// weapon's range bounds nothing here, since the one card that reads it
    /// marks. Ties as every gun's ([`Mark::key`]): the lowest id.
    fn nearest_structure_in_sight(&self, gun: &Gun) -> Option<Found> {
        let mut best: Option<(i64, Found)> = None;
        self.for_each_enemy_site(gun.seat, |target, (kind, owner), asset, seen| {
            if self.gun_sees(gun, seen) {
                let mark = Mark {
                    target,
                    asset,
                    at: seen.at,
                    d2: Sq::between(gun.at, seen.at),
                };
                best = Some(first(best, (0, (mark, kind, owner))));
            }
        });
        best.map(|(_, found)| found)
    }

    /// What `gun` takes of the mark `posted` (`sensing.md`, section 4.1).
    ///
    /// * A **mortar** takes the mark as it is told it: the place the marking
    ///   machine last saw its contact at, and never where the contact is, nor
    ///   whether it still stands, which nobody told it.
    /// * **Any other gun** takes a contact its own eyes see now, where it sees
    ///   it. A structure or a Stake is the mortar's alone: no direct-fire card
    ///   fires on one (M7's plan, `sense1b2-marks`).
    fn take_mark(
        &self,
        gun: &Gun,
        machine: Mount,
        posted: &crate::marks::MarkRow,
    ) -> Option<Found> {
        let asset = AssetId::new(posted.contact);
        let mortar = machine.machine == crate::rote::Machine::Structure(StructureKind::Mortar);
        let at = if mortar {
            posted.at
        } else {
            if asset.tag() != AssetId::TAG_UNIT {
                return None;
            }
            self.marked_now(posted)
                .filter(|target| self.gun_sees(gun, *target))?
                .at
        };
        let mark = Mark {
            target: target_of(asset)?,
            asset,
            at,
            d2: Sq::between(gun.at, at),
        };
        Some((mark, posted.kind, posted.contact_seat))
    }

    /// Where the contact a mark names stands now and how high, or `None` once
    /// it no longer stands as its seat's: it has fallen, or its Stake's fall
    /// left it a ruin. Asked only by what then asks a pair of eyes about the
    /// answer: a mark itself never says it.
    fn marked_now(&self, posted: &crate::marks::MarkRow) -> Option<Target> {
        let contact = self.contact_of(AssetId::new(posted.contact))?;
        (contact.seat.raw() == posted.contact_seat)
            .then(|| contact.kind.target(&self.rules, contact.at))
    }

    /// The unit, structure or Stake `asset` as it stands now, whoever sees it:
    /// `None` for one that has fallen, and for one of no seat, a ruin among
    /// them.
    pub(super) fn contact_of(&self, asset: AssetId) -> Option<crate::marks::Contact> {
        let id = asset.index();
        let (index, seats, hps, places, kinds) = match asset.tag() {
            AssetId::TAG_UNIT => (
                self.units.row_of(UnitId::new(id)).ok()?.index(),
                self.units.seats(),
                self.units.hit_points(),
                self.units.positions(),
                Some(self.units.kinds()),
            ),
            AssetId::TAG_STRUCTURE => (
                self.structures.row_of(StructureId::new(id)).ok()?.index(),
                self.structures.seats(),
                self.structures.hit_points(),
                self.structures.positions(),
                Some(self.structures.kinds()),
            ),
            AssetId::TAG_BEACON => (
                self.beacons.row_of(BeaconId::new(id)).ok()?.index(),
                self.beacons.seats(),
                self.beacons.hit_points(),
                self.beacons.positions(),
                None,
            ),
            _ => return None,
        };
        let kind = match kinds {
            Some(kinds) => *kinds.get(index)?,
            // A Stake has one kind ([`ContactKind::id`]).
            None => ContactKind::Stake.id(),
        };
        let seat = SeatId::new(*seats.get(index)?);
        (seat.is_some() && hps.get(index)?.is_alive()).then_some(crate::marks::Contact {
            asset,
            seat,
            kind: ContactKind::of_tag(asset.tag(), kind)?,
            at: *places.get(index)?,
        })
    }

    /// The kind of the unit in `row`, or `None` for a row the table does not
    /// hold, or a kind this build does not name, which no run writes and no
    /// restore lets in.
    pub(super) fn unit_kind_at(&self, row: usize) -> Option<UnitKind> {
        UnitKind::from_id(*self.units.kinds().get(row)?)
    }

    /// The mark pass (S4's slice 3; [`crate::marks`]): first every mark
    /// follows its contact where the machine that marked it sees it now; then
    /// every mark that has lapsed, or whose structure that machine sees gone,
    /// is dropped; then each machine
    /// that runs a rote, standing, finished and of a seat, at a live Stake,
    /// reads its cards from the top on every beat, its gun ready or not, and
    /// the first true card whose action is a signal acts: `mark` posts the
    /// contact its reading found, told by `mark_posted` when the seat first
    /// marks it. A card above the grade in force is skipped, as in the fire
    /// pass, which alone tells the skip.
    fn mark_pass(&mut self) {
        let tick = self.tick.raw();
        let lasts = self.rules.cable().mark_ticks.get();
        let mut marks = core::mem::replace(&mut self.marks, crate::marks::MarkTable::with_room(0));
        let eyes = |row: &crate::marks::MarkRow| self.sensor_of(AssetId::new(row.marker));
        marks.follow(|row| {
            let now = self.marked_now(row)?;
            let sees = self.sensor_sees(&eyes(row)?, now);
            sees.then_some(now.at)
        });
        marks.lapse(
            tick,
            lasts,
            // A unit walks, so an empty place says nothing of one (item 351
            // (6)); a structure or a Stake stands still, and one seen gone
            // from its place is gone.
            |row| {
                row.kind.tag() != AssetId::TAG_UNIT
                    && self.marked_now(row).is_none()
                    && eyes(row).is_some_and(|eyes| {
                        self.sensor_sees(&eyes, row.kind.target(&self.rules, row.at))
                    })
            },
            |seat, poster| self.is_seats_beacon(SeatId::new(seat), poster),
        );
        self.marks = marks;
        let mut order = core::mem::take(&mut self.fire_order);
        let mut rows = core::mem::take(&mut self.fire_rows);
        self.gather_firers(&mut order);
        order.sort_unstable();
        for firer in &order {
            self.signal_one(*firer, &mut rows);
        }
        order.clear();
        rows.clear();
        self.fire_order = order;
        self.fire_rows = rows;
    }

    /// One machine's signal on this beat ([`World::mark_pass`]).
    fn signal_one(&mut self, firer: Firer, rows: &mut Vec<Row>) {
        let Some(gun) = self.gun_of_on(firer, false) else {
            return;
        };
        let Some(machine) = gun.machine else {
            return;
        };
        let Some(in_force) = self.grade_in_force(machine.home) else {
            return;
        };
        let held = self.algs_of(gun.seat);
        for index in 0..crate::rote::MAX_ROTE_CARDS {
            let Some(card) = self
                .rotes
                .card(machine.home, machine.machine, machine.runs, index)
            else {
                break;
            };
            if !card.act.signals()
                || crate::rote::lock(machine.machine, card, in_force, held).is_err()
            {
                continue;
            }
            // A mark is no shot: the blast rules, which govern where a shell
            // lands, pass no contact over for it.
            let Some((found, kind, seat)) =
                self.read_card(&gun, machine, card.when, rows, in_force, None)
            else {
                continue;
            };
            // A mark names a contact that did not answer (`holdfast.md`,
            // section 6): a card that would mark one of the machine's own
            // seat's units marks nothing, and the next signal card is read.
            if seat == gun.seat {
                continue;
            }
            let beacons = &self.beacons;
            let posted = self.marks.post(
                SeatId::new(gun.seat),
                crate::marks::Contact {
                    asset: found.asset,
                    seat: SeatId::new(seat),
                    kind,
                    at: found.at,
                },
                crate::marks::Marker {
                    machine: gun.asset,
                    stake: machine.home,
                },
                self.tick.raw(),
                |stake| beacons.is_in_doubt(stake),
            );
            if posted == crate::marks::Posted::New {
                let value = crate::events::ChallengeRead {
                    // A contact of the gun's own seat is passed over above.
                    answered: false,
                    contact: kind,
                    contact_seat: SeatId::new(seat),
                    machine: machine.machine,
                }
                .value();
                let emission = Emission::of(EventKind::MarkPosted)
                    .seat(SeatId::new(gun.seat))
                    .subject(gun.asset)
                    .at(Position::from_array(gun.at))
                    .value(value);
                self.emit(self.tick, emission);
            }
            return;
        }
    }

    /// Tell a skipped card that would otherwise have acted, once when its
    /// skipping begins (`card_skipped`; S4's slice 2): `skipped` is the first
    /// such card of this beat, as its place, the grade it needs and the
    /// contact's kind and seat, or `None` when the beat skipped none. A
    /// machine keeps what it told while it goes on skipping any card, a
    /// contact in sight or not, so a walker that pauses a beat is not told
    /// twice; it forgets it on a ready beat that skips no card, and at each
    /// Push, whose skips are the round's own ([`World::open_push`]). A
    /// skipped card that would act, other than the one told, is told.
    fn tell_skip(
        &mut self,
        gun: &Gun,
        (skipped, any_skipped): (Option<(u8, crate::holdfast::Grade, ContactKind, u8)>, bool),
        in_force: crate::holdfast::Grade,
    ) {
        let machine = gun.asset;
        let told = self.holdfast.told_skip(machine);
        let place = match skipped {
            Some((place, ..)) => Some(place),
            // Still skipping, with nothing in sight to act on: what was told
            // stands.
            None if any_skipped => return,
            None => None,
        };
        if told == place {
            return;
        }
        if !self.holdfast.set_told_skip(machine, place) {
            return;
        }
        if let (Some((place, needs, kind, seat)), Some(mount)) = (skipped, gun.machine) {
            let value = crate::events::CardSkipped {
                place,
                needs,
                in_force,
                contact_kind: kind.id(),
                contact_seat: SeatId::new(seat),
                machine: mount.machine,
            }
            .value();
            self.emit(
                self.tick,
                Emission::of(EventKind::CardSkipped)
                    .seat(SeatId::new(gun.seat))
                    .subject(gun.asset)
                    .at(Position::from_array(gun.at))
                    .value(value),
            );
        }
    }

    /// The nearest contact a machine's challenge has been read on
    /// (`holdfast.md`, section 4; S4's slice 2): among the challenges it
    /// holds that have run the rules table's `structures.sentry_challenge_ms`
    /// since they were put, one whose contact answered (`answered`: a unit of
    /// the machine's own seat) or one whose contact did not and has moved on
    /// this beat (another seat's), still inside the sensor's cover and reach
    /// and seen by the machine itself (M7's `sense1a`); ties as every gun's
    /// ([`Mark::key`]). The machine's own seat's Keybearer answers, and is no contact while
    /// `structures.sentry_fires_on_own_keybearer` is false, as for the motion
    /// sensor; nor, for a card that fires a gun whose shell has a blast
    /// (`fires`), is one the blast rules pass over. With the mark, the unit's
    /// kind id and its seat.
    fn nearest_challenged(
        &self,
        gun: &Gun,
        machine: Mount,
        read: Challenged,
        aim: Option<Aim<'_>>,
    ) -> Option<Found> {
        let machine_id = gun.asset;
        let tick = self.tick.raw();
        let wait = self.rules.sentry_challenge_ticks().get();
        let spares_keybearer = !self.rules.sentry_fires_on_own_keybearer();
        let reach = Sq::of_radius(gun.weapon.range());
        let answered = read == Challenged::Answered;
        // A stranger is read inside the holding of the machine's Stake only.
        let holding = match read {
            Challenged::Stranger => Some(self.holding_of(machine.home)?),
            Challenged::Answered | Challenged::Unanswered => None,
        };
        let mut best: Option<(i64, Found)> = None;
        for challenge in self.holdfast.challenges_of(machine_id) {
            if challenge.since.saturating_add(wait) > tick {
                continue;
            }
            let id = UnitId::new(challenge.unit);
            let Ok(row) = self.units.row_of(id) else {
                continue;
            };
            let index = row.index();
            let (Some(seat), Some(hp), Some(kind), Some(at)) = (
                self.units.seats().get(index).copied(),
                self.units.hit_points().get(index).copied(),
                self.unit_kind_at(index),
                self.units.positions().get(index).copied(),
            ) else {
                continue;
            };
            let own = seat == gun.seat;
            if !hp.is_alive() || own != answered {
                continue;
            }
            if spares_keybearer && own && kind == UnitKind::Commander {
                continue;
            }
            if !machine.covers(gun.at, at)
                || Sq::between(gun.at, at) > reach
                || !self
                    .unit_target(index)
                    .is_some_and(|target| self.gun_sees(gun, target))
                || (read == Challenged::Unanswered && !self.moved_this_beat(row))
                || holding.is_some_and(|(centre, radius)| Sq::between(centre, at) > radius)
                || !self.shot_allowed(gun, aim, at, seat)
            {
                continue;
            }
            let Ok(asset) = AssetId::of_unit(id) else {
                continue;
            };
            let mark = Mark {
                target: DamageTarget::Unit(id),
                asset,
                at,
                d2: Sq::between(gun.at, at),
            };
            let rank = self.rank(gun, machine, aim, &mark);
            best = Some(first(best, (rank, (mark, ContactKind::Unit(kind), seat))));
        }
        best.map(|(_, found)| found)
    }

    /// The nearest of the machine's own seat's units that carry the kin tag
    /// (M5's `study1k`; `study.md` section 3.1: a machine at a Vouched Stake
    /// reads a tagged unit as a friend with no challenge wait), alive, inside
    /// the gun's range and its sensor's cover and seen by the machine itself, moving or
    /// not, as an answered contact is; ties as every gun's ([`Mark::key`]).
    /// The caller reads it only where Vouched is in force. A Keybearer
    /// carries no tag, and none of the units read here holds a challenge
    /// ([`World::challenge_pass`] puts none on them). With the mark, the
    /// unit's kind id and its seat.
    fn nearest_kin(
        &self,
        gun: &Gun,
        machine: Mount,
        rows: &mut Vec<Row>,
        aim: Option<Aim<'_>>,
    ) -> Option<Found> {
        self.units_within(gun.at, gun.weapon.range(), rows);
        let reach = Sq::of_radius(gun.weapon.range());
        let mut best: Option<(i64, Found)> = None;
        for row in rows.iter() {
            let index = row.index();
            let (Some(seat), Some(hp), Some(kind), Some(at), Some(tagged)) = (
                self.units.seats().get(index).copied(),
                self.units.hit_points().get(index).copied(),
                self.unit_kind_at(index),
                self.units.positions().get(index).copied(),
                self.units.kin_tags().get(index).copied(),
            ) else {
                continue;
            };
            if !tagged || seat != gun.seat || !hp.is_alive() {
                continue;
            }
            if !machine.covers(gun.at, at)
                || Sq::between(gun.at, at) > reach
                || !self
                    .unit_target(index)
                    .is_some_and(|target| self.gun_sees(gun, target))
                || !self.shot_allowed(gun, aim, at, seat)
            {
                continue;
            }
            let Some(id) = self.units.id_of(*row) else {
                continue;
            };
            let Ok(asset) = AssetId::of_unit(id) else {
                continue;
            };
            let mark = Mark {
                target: DamageTarget::Unit(id),
                asset,
                at,
                d2: Sq::between(gun.at, at),
            };
            let rank = self.rank(gun, machine, aim, &mark);
            best = Some(first(best, (rank, (mark, ContactKind::Unit(kind), seat))));
        }
        best.map(|(_, found)| found)
    }

    /// The nearer of two contacts by every gun's ranking (the chooser's rank,
    /// then [`Mark::key`]), either of which may be absent.
    fn nearer(
        &self,
        gun: &Gun,
        machine: Mount,
        aim: Option<Aim<'_>>,
        first: Option<Found>,
        second: Option<Found>,
    ) -> Option<Found> {
        let ranked = |found: &Found| (self.rank(gun, machine, aim, &found.0), found.0.key());
        match (first, second) {
            (Some(a), Some(b)) => Some(if ranked(&b) < ranked(&a) { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// The nearest contact a motion sensor reads (decisions-log item 237 (2)):
    /// a live unit of any seat, the machine's own included, that is inside the
    /// gun's range and its sensor's cover (the quarter a Sentry faces, every
    /// direction for a gun with no arc), has moved on this beat and is seen by
    /// the machine itself; ties as every gun's ([`Mark::key`]). The machine's
    /// own seat's Keybearer is no contact while
    /// `structures.sentry_fires_on_own_keybearer` is false: every deployment
    /// carries its birthright and cannot turn on its Keybearer. Nor, for a
    /// card that fires a gun whose shell has a blast (`fires`), is a contact
    /// the blast rules pass over ([`World::blast_allowed`]): the next nearest
    /// is read. With the mark, the unit's kind id and its seat.
    fn nearest_mover(
        &self,
        gun: &Gun,
        machine: Mount,
        rows: &mut Vec<Row>,
        aim: Option<Aim<'_>>,
    ) -> Option<Found> {
        self.units_within(gun.at, gun.weapon.range(), rows);
        let spares_keybearer = !self.rules.sentry_fires_on_own_keybearer();
        let mut best: Option<(i64, Found)> = None;
        for row in rows.iter() {
            let index = row.index();
            let (Some(seat), Some(hp), Some(kind), Some(at)) = (
                self.units.seats().get(index).copied(),
                self.units.hit_points().get(index).copied(),
                self.unit_kind_at(index),
                self.units.positions().get(index).copied(),
            ) else {
                continue;
            };
            if !hp.is_alive() || !SeatId::new(seat).is_some() {
                continue;
            }
            if spares_keybearer && seat == gun.seat && kind == UnitKind::Commander {
                continue;
            }
            if !machine.covers(gun.at, at)
                || !self.moved_this_beat(*row)
                || !self
                    .unit_target(index)
                    .is_some_and(|target| self.gun_sees(gun, target))
                || !self.shot_allowed(gun, aim, at, seat)
            {
                continue;
            }
            let Some(id) = self.units.id_of(*row) else {
                continue;
            };
            let Ok(asset) = AssetId::of_unit(id) else {
                continue;
            };
            let mark = Mark {
                target: DamageTarget::Unit(id),
                asset,
                at,
                d2: Sq::between(gun.at, at),
            };
            let rank = self.rank(gun, machine, aim, &mark);
            best = Some(first(best, (rank, (mark, ContactKind::Unit(kind), seat))));
        }
        best.map(|(_, found)| found)
    }

    /// Whether the structure in `row`, a gun homed to `home`, holds a
    /// challenge that has run its time without an answer on a living contact
    /// inside `home`'s holding: the stranger its arming card reads (M5;
    /// [`crate::rote::Reading::StrangerInHolding`]), which arms a stood-down
    /// gun's draw ([`crate::power`]). The challenge stands only while the
    /// contact stays in the gun's cover and reach, as the reading asks.
    pub(crate) fn holds_a_stranger(&self, row: usize, home: BeaconId) -> bool {
        let Some(id) = self.structures.ids().get(row) else {
            return false;
        };
        let Ok(machine) = AssetId::of_structure(StructureId::new(*id)) else {
            return false;
        };
        let Some(seat) = self.structures.seats().get(row).copied() else {
            return false;
        };
        let Some((centre, radius)) = self.holding_of(home) else {
            return false;
        };
        let tick = self.tick.raw();
        let wait = self.rules.sentry_challenge_ticks().get();
        self.holdfast.challenges_of(machine).any(|challenge| {
            challenge.since.saturating_add(wait) <= tick
                && self
                    .units
                    .row_of(UnitId::new(challenge.unit))
                    .is_ok_and(|unit| {
                        let index = unit.index();
                        self.units
                            .seats()
                            .get(index)
                            .is_some_and(|own| *own != seat)
                            && self
                                .units
                                .hit_points()
                                .get(index)
                                .is_some_and(|hp| hp.is_alive())
                            && self
                                .units
                                .positions()
                                .get(index)
                                .is_some_and(|at| Sq::between(centre, *at) <= radius)
                    })
        })
    }

    /// The algs `seat` holds: the Ledger's grants, read as card words
    /// ([`crate::rote::Algs::of_licences`]).
    pub(crate) fn algs_of(&self, seat: u8) -> crate::rote::Algs {
        crate::rote::Algs::of_licences(self.licences.held_by(SeatId::new(seat)))
    }

    /// The holding of `home`, its centre and its squared radius: the sphere
    /// a stranger is read inside ([`crate::rote::Reading::StrangerInHolding`]).
    /// `None` for a beacon the table no longer holds.
    fn holding_of(&self, home: BeaconId) -> Option<([Fx; 3], Sq)> {
        let row = self.beacons.row_of(home).ok()?;
        let centre = self.beacons.positions().get(row.index()).copied()?;
        Some((centre, Sq::of_radius(self.sphere_radius_of(home))))
    }

    /// Whether some card of `machine`'s rote that is read at `in_force` for a
    /// seat holding `held`, acting or told skipped, fires a shot whose
    /// judgement or chooser reads the seat's own units
    /// ([`World::own_units_near`]).
    fn rote_reads_own(
        &self,
        machine: Mount,
        in_force: crate::holdfast::Grade,
        held: crate::rote::Algs,
    ) -> bool {
        (0..crate::rote::MAX_ROTE_CARDS)
            .map_while(|index| {
                self.rotes
                    .card(machine.home, machine.machine, machine.runs, index)
            })
            .any(|card| match card.act {
                crate::rote::Act::Fire(shot) => {
                    // A grade-locked card is still read, for the skip it
                    // tells ([`World::tell_skip`]); a level- or alg-locked one
                    // is not read at all.
                    !matches!(
                        crate::rote::lock(machine.machine, card, in_force, held),
                        Err(crate::rote::Locked::Level(_) | crate::rote::Locked::Alg(_))
                    ) && (shot.check != crate::rote::Check::None
                        || shot.choose == crate::rote::Chooser::FurthestFromOwn)
                }
                crate::rote::Act::HoldFire | crate::rote::Act::Mark => false,
            })
    }

    /// The living units of `gun`'s own seat that the gun knows of
    /// ([`World::knows_a_friend`]) within its range, grown by the clear line's
    /// width and its shell's blast, into `out`: every unit a shot's judgement
    /// or the furthest-from-own chooser reads. Asked inside the shot and
    /// stored nowhere.
    fn own_units_near(&self, gun: &Gun, home: BeaconId, out: &mut Vec<Row>) {
        let width = Fx::from_voxels(self.rules.study().clear_line_voxels());
        let blast = match gun.weapon.projectile {
            Some(shell) => shell.splash(),
            None => Fx::from_raw(0),
        };
        let radius = Fx::from_raw(
            gun.weapon
                .range()
                .raw()
                .saturating_add(width.raw())
                .saturating_add(blast.raw()),
        );
        // The network its Stake is joined into, once the seat holds the kin
        // line's second step (M7).
        let kin = self
            .licences
            .holds(
                SeatId::new(gun.seat),
                pharmakos_proto::gp::v1::Licence::KinNetwork,
            )
            .then(|| self.beacons.row_of(home).ok())
            .flatten()
            .and_then(|row| self.network.component(row.index()));
        self.units_within(gun.at, radius, out);
        out.retain(|row| {
            let index = row.index();
            self.units.seats().get(index) == Some(&gun.seat)
                && self
                    .units
                    .hit_points()
                    .get(index)
                    .is_some_and(|hp| hp.is_alive())
                && self.knows_a_friend(gun, index, kin)
        });
    }

    /// Whether `gun` knows of the unit of its own seat in `row`, and so may
    /// spare it (M7; `sensing.md`, section 4.1):
    ///
    /// * the seat's own Keybearer, always and where it truly stands, seen or
    ///   not (items 300 and 301);
    /// * a unit the gun's own eyes see now;
    /// * with `kin`, the network the gun's Stake is joined into for a seat
    ///   that holds kin on the network: a tagged unit that a sensor of any
    ///   Stake on that network sees now. A Stake in doubt passes a place on as
    ///   any other does, since its word here only ever holds a shot back.
    fn knows_a_friend(&self, gun: &Gun, row: usize, kin: Option<u32>) -> bool {
        if self.unit_kind_at(row) == Some(UnitKind::Commander) {
            return true;
        }
        let Some(target) = self.unit_target(row) else {
            return false;
        };
        self.gun_sees(gun, target)
            || (self.units.kin_tags().get(row) == Some(&true)
                && kin.is_some_and(|network| self.network_sees(network, target)))
    }

    /// Whether a sensor of a Stake joined into `network` sees `target` now:
    /// the Stake's own sphere, a unit standing at it as the last tick left it,
    /// or a finished structure homed to it. Only a Stake on the roll, Vouched
    /// in force and joined by whole cable is of a network
    /// ([`crate::cable::Network::component`]), and every Stake of one is one
    /// seat's.
    fn network_sees(&self, network: u32, target: Target) -> bool {
        let mut at: usize = 0;
        while let Some((sensor, next)) = self.sensor_at(at) {
            let position = next.saturating_sub(1);
            at = next;
            let of_network = self
                .stake_at_walk(position)
                .and_then(|stake| self.network.component(stake))
                == Some(network);
            if of_network && self.sensor_sees(&sensor, target) {
                return true;
            }
        }
        false
    }

    /// Whether a fire card's shot may take the contact at `at` of `seat`:
    /// every shot keeps the blast rules ([`World::blast_allowed`]), and a
    /// checked one its check (M5, `study.md` section 3.1): clear line, no
    /// unit of the seat's own that the gun knows of
    /// ([`World::knows_a_friend`]) within the rules table's width of the line
    /// from the gun to the contact, the contact included; clear blast, no such
    /// unit, and none of the seat's own structures or beacons, inside the
    /// blast where it is aimed. A card that does not fire (`None`) takes what
    /// is there.
    fn shot_allowed(&self, gun: &Gun, aim: Option<Aim<'_>>, at: [Fx; 3], seat: u8) -> bool {
        let Some(aim) = aim else {
            return true;
        };
        if !self.blast_allowed(gun, at) {
            return false;
        }
        match aim.shot.check {
            crate::rote::Check::None => true,
            crate::rote::Check::ClearLine => {
                let width = Fx::from_voxels(self.rules.study().clear_line_voxels());
                seat != gun.seat
                    && !aim.own.iter().any(|row| {
                        self.units
                            .positions()
                            .get(row.index())
                            .is_some_and(|place| near_segment(gun.at, at, *place, width))
                    })
            }
            crate::rote::Check::ClearBlast => {
                let Some(shell) = gun.weapon.projectile else {
                    // Clear blast on a gun whose shot does not burst is
                    // refused at the seal (`E0525`): its blast holds nothing.
                    return true;
                };
                !self.own_in_blast(gun.seat, aim.own, at, shell.splash())
            }
        }
    }

    /// Whether any of `seat`'s own, its units among `own` or its living
    /// structures and beacons, stands within `splash` of `at`: the clear
    /// blast's test. The units are those the gun knows of
    /// ([`World::knows_a_friend`]), so the blast may still hold one it does
    /// not; a seat always knows where its buildings and Stakes stand.
    fn own_in_blast(&self, seat: u8, own: &[Row], at: [Fx; 3], splash: Fx) -> bool {
        let limit = Sq::of_radius(splash);
        let near = |place: Option<&[Fx; 3]>| place.is_some_and(|p| Sq::between(*p, at) <= limit);
        if own
            .iter()
            .any(|row| near(self.units.positions().get(row.index())))
        {
            return true;
        }
        let structures = (0..crate::math::index::row(self.structures.len())).any(|index| {
            self.structures.seats().get(index) == Some(&seat)
                && self
                    .structures
                    .hit_points()
                    .get(index)
                    .is_some_and(|hp| hp.is_alive())
                && near(self.structures.positions().get(index))
        });
        structures
            || (0..crate::math::index::row(self.beacons.len())).any(|index| {
                self.beacons.seats().get(index) == Some(&seat)
                    && self
                        .beacons
                        .hit_points()
                        .get(index)
                        .is_some_and(|hp| hp.is_alive())
                    && near(self.beacons.positions().get(index))
            })
    }

    /// How a fire card's chooser ranks the contact `mark`, the lower first,
    /// before the nearest to the gun (M5, `study.md` section 3.1): the
    /// nearest, 0 for every contact; furthest from own, the distance to the
    /// nearest unit of the seat's own inside the gun's range that the gun
    /// knows of ([`World::knows_a_friend`]), counted down from the most, or 0
    /// where none stands; nearest my Stake, the distance to the machine's
    /// beacon; marked first, 0 for a contact a mark that counts names
    /// ([`World::word_of`]) and 1 otherwise. A card that does not fire ranks
    /// every contact alike.
    fn rank(&self, gun: &Gun, machine: Mount, aim: Option<Aim<'_>>, mark: &Mark) -> i64 {
        let at = mark.at;
        let Some(aim) = aim else {
            return 0;
        };
        match aim.shot.choose {
            crate::rote::Chooser::Nearest => 0,
            crate::rote::Chooser::FurthestFromOwn => {
                let reach = Sq::of_radius(gun.weapon.range());
                let nearest_own = aim
                    .own
                    .iter()
                    .filter_map(|row| self.units.positions().get(row.index()))
                    .filter(|place| Sq::between(gun.at, **place) <= reach)
                    .map(|place| Sq::between(*place, at).raw())
                    .min();
                // A squared distance is never negative, so this cannot
                // overflow: the further from its own, the lower the rank.
                match nearest_own {
                    Some(d2) => i64::MAX - d2,
                    None => 0,
                }
            }
            crate::rote::Chooser::NearestMyStake => match self.holding_of(machine.home) {
                Some((centre, _)) => Sq::between(centre, at).raw(),
                // A home the table no longer holds rests its machine before
                // any card is read ([`World::run_rote`]).
                None => 0,
            },
            crate::rote::Chooser::MarkedFirst => {
                // Only a mark that reached the machine's Stake over its
                // network, from an earlier beat, and that counts, as
                // `marked_in_range` reads one ([`World::word_of`]).
                let tick = self.tick.raw();
                let network = self
                    .beacons
                    .row_of(machine.home)
                    .ok()
                    .and_then(|row| self.network.component(row.index()));
                let marked = network.is_some_and(|network| {
                    self.word_of(mark.asset, gun.seat, network, tick) == Some(Word::Counts)
                });
                i64::from(!marked)
            }
        }
    }

    /// A card's `fire`: one shot at `mark` (a direct shot, or a shell aimed at
    /// its place, [`World::file_shell`]), the weapon's cooldown, and
    /// `fired_on_card` when the machine was not already firing on that
    /// target: its first shot at it since the machine last rested, since it
    /// fired on another, or since the Push opened ([`World::open_push`]). So
    /// the event is the gun opening fire, once a burst, never once a shot.
    /// The damage is the machine's seat's, so a hit on its own seat's unit is
    /// credited to nobody, as every own-seat hit is. `card` is the card's
    /// place from 1, its reading and the machine.
    ///
    /// Answers whether the shot went.
    fn fire_on_card(
        &mut self,
        firer: Firer,
        gun: &Gun,
        mark: Mark,
        (place, reading, machine): (u8, crate::rote::Reading, crate::rote::Machine),
        (kind, seat): (ContactKind, u8),
    ) -> bool {
        if !self.fire_at(firer, gun, mark) {
            return false;
        }
        if self.set_engaged(firer, mark.asset) {
            let value = i64::from(place)
                | kind.bits(
                    crate::events::FIRED_ON_CARD_KIND_SHIFT,
                    crate::events::FIRED_ON_CARD_CLASS_SHIFT,
                )
                | (i64::from(seat) << 16)
                | (i64::from(reading.id()) << 24)
                | crate::events::machine_bits(machine, crate::events::FIRED_ON_CARD_MACHINE_SHIFT);
            self.emit(
                self.tick,
                Emission::of(EventKind::FiredOnCard)
                    .seat(SeatId::new(gun.seat))
                    .subject(gun.asset)
                    .at(Position::from_array(gun.at))
                    .value(value),
            );
            // A direct shot hits only its target: one of the seat's own is
            // own fire, which a House at the machine's Stake logs. A shell's
            // is told where it lands ([`World::land_shells`]).
            if seat == gun.seat
                && gun.weapon.projectile.is_none()
                && let Some(mount) = gun.machine
            {
                let own = crate::events::OwnFire {
                    card: place,
                    reading: Some(reading),
                    target_kind: kind.id(),
                    own: 1,
                    machine,
                };
                self.tell_own_fire(mount.home, gun.seat, mark.at, own);
            }
        }
        true
    }

    /// Tell own fire (`own_fire`; M5, `study.md` section 3.4) by a machine
    /// of `seat` homed to `home`, when a finished House stands at that Stake
    /// (it has a bench): the House's log line, which changes nothing of the
    /// Stake's proof, its run or its clean book.
    fn tell_own_fire(
        &mut self,
        home: BeaconId,
        seat: u8,
        at: [Fx; 3],
        own: crate::events::OwnFire,
    ) {
        if !self.study.has_bench_at(seat, home.raw()) {
            return;
        }
        let Ok(subject) = AssetId::of_beacon(home) else {
            return;
        };
        self.emit(
            self.tick,
            Emission::of(EventKind::OwnFire)
                .seat(SeatId::new(seat))
                .subject(subject)
                .at(Position::from_array(at))
                .value(own.value()),
        );
    }

    /// The Stake a machine is homed to and which machine it is, for the
    /// asset that fired: a structure gun's home and kind, or a core's own
    /// beacon. `None` for a unit, or a firer the tables no longer hold.
    fn mount_of(&self, firer: AssetId) -> Option<(BeaconId, crate::rote::Machine)> {
        match firer.tag() {
            AssetId::TAG_STRUCTURE => {
                let row = self
                    .structures
                    .row_of(StructureId::new(firer.index()))
                    .ok()?;
                let home = *self.structures.homes().get(row.index())?;
                let kind = *self.structures.kinds().get(row.index())?;
                let machine = crate::rote::Machine::of_kind(StructureKind::from_id(kind)?)?;
                Some((home, machine))
            }
            AssetId::TAG_BEACON => Some((BeaconId::new(firer.index()), crate::rote::Machine::Core)),
            _ => None,
        }
    }

    /// A machine at `home` fired on `stranger`, which had not answered its
    /// challenge (M5; `study.md` section 3.3): a challenge passed, if none of
    /// its shots hit one of its seat's own. A direct shot hits only its
    /// target, so it is filed for this tick's study pass at once; a shell is
    /// held until it lands, where its blast is read
    /// ([`World::land_shells`]). Only a machine whose Stake has a bench is
    /// noted, so a match with no House writes nothing here.
    fn note_challenge(&mut self, gun: &Gun, home: BeaconId, stranger: AssetId) {
        if !self.study.has_bench_at(gun.seat, home.raw()) {
            return;
        }
        if gun.weapon.projectile.is_none() {
            self.study.file_challenge(
                home.raw(),
                crate::study::CreditRow {
                    machine: gun.asset.raw(),
                    stranger: stranger.raw(),
                },
            );
            return;
        }
        // The shell this gun filed this tick: a gun fires once a tick, so its
        // firer and fire tick name it.
        let fired_at = self.tick.raw();
        if let Some(lands_at) = self.shells.landing_of(gun.asset.raw(), fired_at) {
            self.study.file_pending(crate::study::PendingRow {
                lands_at,
                firer: gun.asset.raw(),
                fired_at,
                stranger: stranger.raw(),
                beacon: home.raw(),
            });
        }
    }

    /// Tell the tick's shot list that `gun` fired ([`Shot`]): one entry a
    /// shot, in firing order; past the list's room the shot is counted as
    /// [`CombatDrop::ShotUntold`] and not told, never pushed past the room.
    /// The room is the stated one ([`super::shot_room_of`]), never the
    /// vector's capacity, which is never state (decisions-log item 201).
    fn tell_shot(&mut self, gun: &Gun) {
        if self.shots.len() >= super::shot_room_of(self.unit_limit, self.beacon_limit) {
            self.combat.drop(CombatDrop::ShotUntold);
            return;
        }
        self.shots.push(Shot {
            asset: gun.asset,
            seat: SeatId::new(gun.seat),
            at: gun.at,
        });
    }

    /// One firer's choice and shot. A gun runs its rote ([`World::run_rote`]),
    /// a gun whose shell has a blast after its breach's order; a unit fires by
    /// its writ's rule under its beacon's rules of engagement.
    fn fire_one(&mut self, firer: Firer, attackers: &[(u8, u32)], rows: &mut Vec<Row>) {
        let Some(gun) = self.gun_of(firer) else {
            // A machine whose gun stands ready and cannot fire (its Stake is
            // dark or dormant) has stopped firing as surely as one that
            // rests: what it fires on when it can again, it opens on.
            if self.is_a_ready_machine(firer) {
                self.disengage(firer);
            }
            return;
        };
        if let Some(machine) = gun.machine {
            // A breach's wall first, for a gun whose shell has a blast (S2's
            // `atk`; decision 41): the Attack writ's order, which stands
            // beside the cards as a raider's writ does (decisions-log item
            // 299 (13)), under the two blast rules. It is no card's: it tells
            // no `fired_on_card`, and what the gun fires on next opens fire
            // again.
            if let Some(point) = self.breach_shell(&gun, machine) {
                if self.file_shell(&gun, point) {
                    self.count_shot(firer, &gun);
                    self.disengage(firer);
                }
                return;
            }
            self.run_rote(firer, &gun, machine, rows);
            return;
        }
        let rule = match (gun.guarding, gun.raiding) {
            (Some(party), _) => Rule::Guard(party),
            (None, Some(party)) => Rule::Raid(party),
            (None, None) => Rule::SitesThenAttackers,
        };
        let only = (gun.roe == Roe::Return).then_some(attackers);
        let Some(mark) = self.choose(&gun, rule, only, rows) else {
            return;
        };
        if !self.fire_at(firer, &gun, mark) {
            return;
        }
        // Return fire is announced, once per engagement: the shot that opens
        // it, after the weapon stood ready for a tick or more (spec section
        // 6's Common row).
        if gun.roe == Roe::Return && self.set_engaged(firer, mark.asset) {
            self.emit(
                self.tick,
                // Its target's place and id, as the event's vocabulary says
                // (decisions-log item 253).
                Emission::of(EventKind::ReturnedFire)
                    .seat(SeatId::new(gun.seat))
                    .subject(gun.asset)
                    .at(Position::from_array(mark.at))
                    .value(i64::from(mark.asset.raw())),
            );
        }
    }

    /// One shot at `mark`: a direct shot, or a shell aimed at its place. With
    /// the shot away it is counted and told and the weapon cools down
    /// ([`World::count_shot`]); `false` when it could not be filed, which is
    /// counted under its reason.
    fn fire_at(&mut self, firer: Firer, gun: &Gun, mark: Mark) -> bool {
        let shot_away = match gun.weapon.projectile {
            None => self.file_direct(gun, mark),
            Some(_) => self.file_shell(gun, mark.at),
        };
        if shot_away {
            self.count_shot(firer, gun);
        }
        shot_away
    }

    /// A direct shot's damage order: `false`, counted as
    /// [`CombatDrop::DamageQueueFull`], when the queue is full.
    fn file_direct(&mut self, gun: &Gun, mark: Mark) -> bool {
        let order = DamageOrder {
            target: mark.target,
            amount: gun.weapon.damage,
            by: SeatId::new(gun.seat),
            source: Some(gun.asset),
        };
        let room = self.rooms.damage.saturating_mul(2);
        if self.push_damage(order, room).is_ok() {
            true
        } else {
            self.combat.drop(CombatDrop::DamageQueueFull);
            false
        }
    }

    /// A shell aimed at `point`, landing after its flight (E13): `false`,
    /// counted as [`CombatDrop::ShellsFull`], when it could not be filed.
    fn file_shell(&mut self, gun: &Gun, point: [Fx; 3]) -> bool {
        let Some(shell) = gun.weapon.projectile else {
            return false;
        };
        let tick = self.tick.raw();
        let flight = distance(gun.at, point).and_then(|d| shell.flight_ticks(d));
        let lands = flight.and_then(|flight| tick.checked_add(flight));
        let filed = lands.is_some_and(|lands| {
            self.shells
                .push(
                    point,
                    lands,
                    (gun.at, tick),
                    SeatId::new(gun.seat),
                    gun.asset.raw(),
                    gun.armament,
                )
                .is_ok()
        });
        if filed {
            self.combat.shells_fired = self.combat.shells_fired.saturating_add(1);
        } else {
            self.combat.drop(CombatDrop::ShellsFull);
        }
        filed
    }

    /// A shot that is away: counted, told ([`World::tell_shot`]), and the
    /// weapon's cooldown set.
    fn count_shot(&mut self, firer: Firer, gun: &Gun) {
        self.combat.shots = self.combat.shots.saturating_add(1);
        self.tell_shot(gun);
        let ready_at = self.tick.raw().saturating_add(gun.weapon.cooldown_ticks());
        self.set_ready_at(firer, ready_at);
    }

    /// The two blast rules below every card (decisions-log item 301): a gun
    /// whose shell has a blast fires none whose blast at `at` would hold the
    /// gun itself, nor, while `structures.sentry_fires_on_own_keybearer` is
    /// false, its own seat's Keybearer when it lands. A gun that fires direct
    /// has no blast, and every place is allowed. The blast is the splash the
    /// shell lands with, measured from the gun's own place and the
    /// Keybearer's as the landing measures what it hits
    /// ([`World::splash_damage`]). The gun stands still, so its own place is
    /// where it will be; the Keybearer walks, so the shell is held whenever
    /// the Keybearer could reach the blast before it lands: the splash
    /// widened by the most the Keybearer can walk in the shell's flight
    /// ([`walk_reach`]; the owner's ruling of 2026-12-06, decisions-log item
    /// 304). A shell whose flight cannot be measured cannot be filed either
    /// ([`World::file_shell`]), and is not allowed.
    fn blast_allowed(&self, gun: &Gun, at: [Fx; 3]) -> bool {
        let Some(shell) = gun.weapon.projectile else {
            return true;
        };
        let limit = Sq::of_radius(shell.splash());
        if Sq::between(gun.at, at) <= limit {
            return false;
        }
        if self.rules.sentry_fires_on_own_keybearer() {
            return true;
        }
        let Some(flight) = distance(gun.at, at).and_then(|d| shell.flight_ticks(d)) else {
            return false;
        };
        let walk = walk_reach(
            crate::pathing::StepCosts::from_rules(&self.rules),
            self.rules.commander_cost_per_second(),
            flight,
        );
        let reach = Sq::of_radius(Fx::from_raw(
            shell.splash().raw().saturating_add(walk.raw()),
        ));
        let keybearer = self
            .commander_of(SeatId::new(gun.seat))
            .and_then(|commander| self.units.row_of(commander).ok())
            .filter(|row| {
                self.units
                    .hit_points()
                    .get(row.index())
                    .is_some_and(|hp| hp.is_alive())
            })
            .and_then(|row| self.units.positions().get(row.index()).copied());
        keybearer.is_none_or(|place| Sq::between(place, at) > reach)
    }

    /// Record the target a return-fire shot answered ([`Arms::engaged`]):
    /// `true` when it opens a new engagement, which is announced.
    fn set_engaged(&mut self, firer: Firer, target: AssetId) -> bool {
        let index = firer.row.index();
        let slot = match firer.tag {
            AssetId::TAG_UNIT => self.units.arms_mut().get_mut(index),
            AssetId::TAG_STRUCTURE => self.structures.arms_mut().get_mut(index),
            _ => self.beacons.arms_mut().get_mut(index),
        };
        let Some(arms) = slot else {
            return false;
        };
        let opens = arms.engaged != target.raw();
        arms.engaged = target.raw();
        opens
    }

    /// Whether `firer` is a machine that runs a rote and whose gun stands
    /// ready on this tick: one that [`World::gun_of`] turned away for some
    /// other cause than its cooldown. Every gathered structure and core is a
    /// gun ([`World::gather_firers`]); a unit is no machine.
    fn is_a_ready_machine(&self, firer: Firer) -> bool {
        let index = firer.row.index();
        let arms = match firer.tag {
            AssetId::TAG_UNIT => return false,
            AssetId::TAG_STRUCTURE => self.structures.arms().get(index),
            _ => self.beacons.arms().get(index),
        };
        arms.is_some_and(|arms| self.tick.raw() >= arms.ready_at)
    }

    /// Forget the target a firer was engaged with ([`Arms::engaged`]): what it
    /// fires on next opens a new engagement.
    fn disengage(&mut self, firer: Firer) {
        let index = firer.row.index();
        let slot = match firer.tag {
            AssetId::TAG_UNIT => self.units.arms_mut().get_mut(index),
            AssetId::TAG_STRUCTURE => self.structures.arms_mut().get_mut(index),
            _ => self.beacons.arms_mut().get_mut(index),
        };
        if let Some(arms) = slot {
            arms.engaged = crate::tables::NO_ATTACKER;
        }
    }

    /// Write a firer's next ready tick.
    fn set_ready_at(&mut self, firer: Firer, ready_at: u32) {
        let index = firer.row.index();
        let slot = match firer.tag {
            AssetId::TAG_UNIT => self.units.arms_mut().get_mut(index),
            AssetId::TAG_STRUCTURE => self.structures.arms_mut().get_mut(index),
            _ => self.beacons.arms_mut().get_mut(index),
        };
        if let Some(arms) = slot {
            arms.ready_at = ready_at;
        }
    }

    /// A unit's target under its rule, or `None`. `only`, under
    /// `RETURN_FIRE`, is the attacker set the target must be in.
    fn choose(
        &self,
        gun: &Gun,
        rule: Rule,
        only: Option<&[(u8, u32)]>,
        rows: &mut Vec<Row>,
    ) -> Option<Mark> {
        let range = gun.weapon.range();
        match rule {
            // The raider's job is its target structure or beacon (decision 21),
            // under `FREE_FIRE`, then any enemy unit it sees in reach. Under
            // `RETURN_FIRE` it is literal (the owner's answer of 2026-10-20):
            // it starts no fight and raids nothing, and its only shots answer
            // an asset that hit one of its seat's own, units first.
            Rule::SitesThenAttackers => match only {
                Some(_) => self
                    .nearest_unit(gun, range, only, rows)
                    .or_else(|| self.nearest_site(gun, range, only)),
                None => self
                    .nearest_site(gun, range, None)
                    .or_else(|| self.nearest_unit(gun, range, None, rows)),
            },
            Rule::Guard(party) => self.guard_mark(gun, party, range, only, rows),
            Rule::Raid(party) => self
                .raid_mark(gun, party, range, only)
                .or_else(|| self.choose(gun, Rule::SitesThenAttackers, only, rows)),
        }
    }

    /// An Attack raider's first choice (S2's `atk`): its force's hunted
    /// commander, else its weak point, when it is in range, seen and allowed.
    fn raid_mark(
        &self,
        gun: &Gun,
        party: Party,
        range: Fx,
        only: Option<&[(u8, u32)]>,
    ) -> Option<Mark> {
        let eyes = gun.eyes?;
        let (asset, at) = crate::attack::raid_target(self, party, &eyes, range)?;
        if !Self::may_target(gun.seat, asset, only) {
            return None;
        }
        Some(Mark {
            target: target_of(asset)?,
            asset,
            at,
            d2: Sq::between(gun.at, at),
        })
    }

    /// The breach point a gun whose shell has a blast is asked to shell
    /// (decision 41; decisions-log item 302 (3)): the breach of the Attack
    /// writ its own beacon holds ([`crate::attack::breach_aim`]), when the two
    /// blast rules allow it there ([`World::blast_allowed`]). A beacon holds
    /// one breach at most, so a breach the rules block leaves the gun to its
    /// cards; another beacon's breach is that beacon's guns' order, never
    /// this one's.
    fn breach_shell(&self, gun: &Gun, machine: Mount) -> Option<[Fx; 3]> {
        gun.weapon.projectile?;
        let aim = crate::attack::breach_aim(self, machine.home, gun.at, gun.weapon.range())?;
        self.blast_allowed(gun, aim).then_some(aim)
    }

    /// A guard's target (decision 21; S2's `dfnd`): its beacon's quarry when
    /// it is in range, seen and allowed, else the enemy unit in range with
    /// the highest threat, ties nearest then lowest id (decision 12). Under
    /// `RETURN_FIRE`, `only` holds both choices to the attacker set.
    fn guard_mark(
        &self,
        gun: &Gun,
        party: Party,
        range: Fx,
        only: Option<&[(u8, u32)]>,
        rows: &mut Vec<Row>,
    ) -> Option<Mark> {
        if let Some(eyes) = gun.eyes
            && let Some((unit, at)) = crate::defend::quarry_in_range(self, party, &eyes, range)
            && let Ok(asset) = AssetId::of_unit(unit)
            && Self::may_target(gun.seat, asset, only)
        {
            return Some(Mark {
                target: DamageTarget::Unit(unit),
                asset,
                at,
                d2: Sq::between(gun.at, at),
            });
        }
        // The fallback is held to the beacon's engagement zone (decision 21):
        // a guard escorting, idling or walking to a drone fires only at what
        // stands inside it.
        let (centre, engage) = crate::defend::engagement_zone(self, party)?;
        self.units_within(gun.at, range, rows);
        let mut best: Option<(Threat, Mark)> = None;
        for row in rows.iter() {
            let Some(mark) = self.enemy_unit_mark(gun, *row) else {
                continue;
            };
            if !Self::may_target(gun.seat, mark.asset, only)
                || !self
                    .unit_target(row.index())
                    .is_some_and(|target| self.gun_sees(gun, target))
                || Sq::between(mark.at, centre) > Sq::of_radius(engage)
            {
                continue;
            }
            let threat = self.threat_of(mark.asset);
            let better = best.is_none_or(|(held_threat, held)| {
                (core::cmp::Reverse(threat), mark.key())
                    < (core::cmp::Reverse(held_threat), held.key())
            });
            if better {
                best = Some((threat, mark));
            }
        }
        best.map(|(_, mark)| mark)
    }

    /// Fill `out` with every `(seat, attacker)` pair the seats' own assets
    /// remember from inside the under-attack window, sorted: the set
    /// `RETURN_FIRE` answers from, as the fire step reads it. For the Defend
    /// mandate, which holds an explicit `RETURN_FIRE` beacon's guards to it
    /// (item 148 (2)).
    pub(crate) fn gather_attackers_now(&self, out: &mut Vec<(u8, u32)>) {
        self.gather_attackers(self.tick.raw(), out);
    }

    /// The fire step's attacker scratch, empty between phases: lent to the
    /// Defend mandate's update so it allocates nothing.
    pub(crate) fn take_attacker_scratch(&mut self) -> Vec<(u8, u32)> {
        core::mem::take(&mut self.attackers).into_inner()
    }

    /// Give the attacker scratch back, cleared.
    pub(crate) fn put_attacker_scratch(&mut self, scratch: Vec<(u8, u32)>) {
        self.attackers = scratch.into();
    }

    /// Whether `asset`, owned by an enemy of `seat`, may be fired at under
    /// `only`: always, unless `only` is the attacker set and it is not in it.
    fn may_target(seat: u8, asset: AssetId, only: Option<&[(u8, u32)]>) -> bool {
        only.is_none_or(|set| set.binary_search(&(seat, asset.raw())).is_ok())
    }

    /// The nearest enemy unit in range, alive, the commander included.
    fn nearest_unit(
        &self,
        gun: &Gun,
        range: Fx,
        only: Option<&[(u8, u32)]>,
        rows: &mut Vec<Row>,
    ) -> Option<Mark> {
        self.units_within(gun.at, range, rows);
        let mut best: Option<Mark> = None;
        for row in rows.iter() {
            let Some(mark) = self.enemy_unit_mark(gun, *row) else {
                continue;
            };
            if Self::may_target(gun.seat, mark.asset, only)
                && self
                    .unit_target(row.index())
                    .is_some_and(|target| self.gun_sees(gun, target))
            {
                best = Some(nearer(best, mark));
            }
        }
        best
    }

    /// The unit in `row` as a mark for `gun`, when it is a live enemy's.
    fn enemy_unit_mark(&self, gun: &Gun, row: Row) -> Option<Mark> {
        let index = row.index();
        let seat = *self.units.seats().get(index)?;
        let hp = *self.units.hit_points().get(index)?;
        if !hp.is_alive() || !SeatId::new(seat).is_some() || seat == gun.seat {
            return None;
        }
        let id = self.units.id_of(row)?;
        let at = *self.units.positions().get(index)?;
        Some(Mark {
            target: DamageTarget::Unit(id),
            asset: AssetId::of_unit(id).ok()?,
            at,
            d2: Sq::between(gun.at, at),
        })
    }

    /// The nearest enemy structure or beacon in range, alive.
    fn nearest_site(&self, gun: &Gun, range: Fx, only: Option<&[(u8, u32)]>) -> Option<Mark> {
        let limit = Sq::of_radius(range);
        let mut best: Option<Mark> = None;
        self.for_each_enemy_site(gun.seat, |mark_target, _, asset, seen| {
            let at = seen.at;
            let d2 = Sq::between(gun.at, at);
            if d2 <= limit && Self::may_target(gun.seat, asset, only) && self.gun_sees(gun, seen) {
                best = Some(nearer(
                    best,
                    Mark {
                        target: mark_target,
                        asset,
                        at,
                        d2,
                    },
                ));
            }
        });
        best
    }

    /// Call `f` with every live enemy structure and beacon of `seat`'s, in
    /// table and row order, with what each is and its seat, and what a line of
    /// sight is drawn to for each.
    fn for_each_enemy_site(
        &self,
        seat: u8,
        mut f: impl FnMut(DamageTarget, (ContactKind, u8), AssetId, Target),
    ) {
        let structures = self
            .structures
            .ids()
            .iter()
            .zip(self.structures.seats())
            .zip(self.structures.hit_points())
            .zip(self.structures.positions())
            .zip(self.structures.frees())
            .zip(self.structures.kinds());
        for (((((id, owner), hp), at), free), kind) in structures {
            if *free || !hp.is_alive() || !SeatId::new(*owner).is_some() || *owner == seat {
                continue;
            }
            let Some(kind) = StructureKind::from_id(*kind) else {
                continue;
            };
            let id = StructureId::new(*id);
            if let Ok(asset) = AssetId::of_structure(id) {
                f(
                    DamageTarget::Structure(id),
                    (ContactKind::Structure(kind), *owner),
                    asset,
                    Target::structure(&self.rules, kind, *at),
                );
            }
        }
        let beacons = self
            .beacons
            .ids()
            .iter()
            .zip(self.beacons.seats())
            .zip(self.beacons.hit_points())
            .zip(self.beacons.positions())
            .zip(self.beacons.frees());
        for ((((id, owner), hp), at), free) in beacons {
            if *free || !hp.is_alive() || !SeatId::new(*owner).is_some() || *owner == seat {
                continue;
            }
            let id = BeaconId::new(*id);
            if let Ok(asset) = AssetId::of_beacon(id) {
                f(
                    DamageTarget::Beacon(id),
                    (ContactKind::Stake, *owner),
                    asset,
                    Target::beacon(&self.rules, *at),
                );
            }
        }
    }

    /// The weapon an armament fires, from the rules table.
    pub(crate) fn weapon_of(&self, armament: Armament) -> Option<WeaponRow> {
        match armament {
            Armament::Core => Some(self.rules.core_weapon()),
            Armament::Unit(kind) => self.rules.unit(kind).weapon,
            Armament::Structure(kind) => self.rules.structure(kind)?.weapon,
        }
    }

    /// Land every shell whose flight ends this tick (E13), in filing order:
    /// its splash's damage orders, then its blast, then `shell_landed`.
    fn land_shells(&mut self) {
        if self.shells.is_empty() {
            return;
        }
        let tick = self.tick.raw();
        let mut rows = core::mem::take(&mut self.splash_rows);
        let mut at: usize = 0;
        while at < self.shells.len() {
            let (Some(aim), Some(lands), Some(seat), Some(firer), Some(weapon), Some(fired_at)) = (
                self.shells.aims().get(at).copied(),
                self.shells.lands_at().get(at).copied(),
                self.shells.seats().get(at).copied(),
                self.shells.firers().get(at).copied(),
                self.shells.weapons().get(at).copied(),
                self.shells.fired_at().get(at).copied(),
            ) else {
                break;
            };
            at = at.saturating_add(1);
            if lands > tick {
                continue;
            }
            self.combat.shells_landed = self.combat.shells_landed.saturating_add(1);
            let row = Armament::from_id(weapon).and_then(|armament| self.weapon_of(armament));
            let Some((damage, shell)) =
                row.and_then(|row| row.projectile.map(|shell| (row.damage, shell)))
            else {
                self.combat.drop(CombatDrop::UnknownWeapon);
                continue;
            };
            let own = self.splash_damage(
                aim,
                shell.splash(),
                damage,
                SeatId::new(seat),
                Some(AssetId::new(firer)),
                &mut rows,
            );
            // A shell fired on a challenge passes it only if its blast held
            // none of its seat's own (M5; `study.md` section 3.3).
            if let Some(pending) = self.study.take_pending(tick, firer, fired_at)
                && own == 0
            {
                self.study.file_challenge(
                    pending.beacon,
                    crate::study::CreditRow {
                        machine: pending.firer,
                        stranger: pending.stranger,
                    },
                );
            }
            // A blast that holds its own seat's assets is told, once a shell
            // (decisions-log item 301 (4)): the recap and the friendly-fire
            // memo count it.
            if own > 0 {
                self.emit(
                    self.tick,
                    Emission::of(EventKind::BlastHitOwn)
                        .seat(SeatId::new(seat))
                        .subject(AssetId::new(firer))
                        .at(Position::from_array(aim))
                        .value(i64::from(own) | (i64::from(weapon) << 16)),
                );
                if let Some((home, machine)) = self.mount_of(AssetId::new(firer)) {
                    let told = crate::events::OwnFire {
                        card: 0,
                        reading: None,
                        target_kind: 0,
                        own,
                        machine,
                    };
                    self.tell_own_fire(home, seat, aim, told);
                }
            }
            let blast = VoxelEdit::Crater {
                centre: voxel_of(aim),
                radius: i32::from(shell.crater_radius_voxels),
                by: Some(SeatId::new(seat)),
            };
            match self.file_voxel_edit(blast) {
                Ok(()) => {}
                Err(super::FileRefused::OffTheMap) => self.combat.drop(CombatDrop::BlastOffTheMap),
                Err(_) => self.combat.drop(CombatDrop::EditQueueFull),
            }
            self.emit(
                self.tick,
                Emission::of(EventKind::ShellLanded)
                    .seat(SeatId::new(seat))
                    .at(Position::from_array(aim))
                    .value(i64::from(weapon)),
            );
        }
        rows.clear();
        self.splash_rows = rows;
        self.shells.remove_landed(tick);
    }

    /// A demolition charge's blast (decisions-log item 151 (2) (c) (3); S3's
    /// `lic`): `amount` from every live unit, structure and beacon within
    /// `radius` of `point`, the carrier's own seat included (spec section 9's
    /// friendly fire), filed as a shell's splash is ([`World::splash_damage`])
    /// for this tick's combat phase. `by` is the carrier's seat and `source`
    /// the Attack beacon that bought the charge.
    pub(crate) fn blast_damage(
        &mut self,
        point: [Fx; 3],
        radius: Fx,
        amount: Damage,
        by: SeatId,
        source: Option<AssetId>,
    ) {
        let mut rows = core::mem::take(&mut self.splash_rows);
        // A charge's blast hitting its carrier's own seat is the charge's
        // own word (`charge_blew`), not a gun's.
        let _own = self.splash_damage(point, radius, amount, by, source, &mut rows);
        rows.clear();
        self.splash_rows = rows;
    }

    /// File one order for every live asset inside a splash: units, then
    /// structures (a ruin among them), then beacons, each in row order, the
    /// firer's own seat included (spec section 9's friendly fire). Answers how
    /// many of the assets it filed an order for are `by`'s own, at most a
    /// `u16`'s worth (every table's room is below it).
    fn splash_damage(
        &mut self,
        point: [Fx; 3],
        radius: Fx,
        amount: Damage,
        by: SeatId,
        source: Option<AssetId>,
        rows: &mut Vec<Row>,
    ) -> u16 {
        let mut own: u16 = 0;
        let limit = Sq::of_radius(radius);
        let room = self.rooms.damage.saturating_mul(2);
        self.units_within(point, radius, rows);
        let mut index: usize = 0;
        while let Some(row) = rows.get(index).copied() {
            index = index.saturating_add(1);
            let alive = self
                .units
                .hit_points()
                .get(row.index())
                .is_some_and(|hp| hp.is_alive());
            let Some(id) = self.units.id_of(row) else {
                continue;
            };
            if alive {
                if self.units.seats().get(row.index()) == Some(&by.raw()) {
                    own = own.saturating_add(1);
                }
                self.splash_order(DamageTarget::Unit(id), amount, by, source, room);
            }
        }
        let mut row_index: usize = 0;
        while let Some(row) = Row::of_index(row_index) {
            row_index = row_index.saturating_add(1);
            if row.index() >= self.structures.ids().len() {
                break;
            }
            let hit = self
                .structures
                .hit_points()
                .get(row.index())
                .is_some_and(|hp| hp.is_alive())
                && self
                    .structures
                    .positions()
                    .get(row.index())
                    .is_some_and(|at| Sq::between(point, *at) <= limit);
            if let (true, Some(id)) = (hit, self.structures.id_of(row)) {
                if self.structures.seats().get(row.index()) == Some(&by.raw()) {
                    own = own.saturating_add(1);
                }
                self.splash_order(DamageTarget::Structure(id), amount, by, source, room);
            }
        }
        let mut row_index: usize = 0;
        while let Some(row) = Row::of_index(row_index) {
            row_index = row_index.saturating_add(1);
            if row.index() >= self.beacons.ids().len() {
                break;
            }
            let hit = self
                .beacons
                .hit_points()
                .get(row.index())
                .is_some_and(|hp| hp.is_alive())
                && self
                    .beacons
                    .positions()
                    .get(row.index())
                    .is_some_and(|at| Sq::between(point, *at) <= limit);
            if let (true, Some(id)) = (hit, self.beacons.id_of(row)) {
                if self.beacons.seats().get(row.index()) == Some(&by.raw()) {
                    own = own.saturating_add(1);
                }
                self.splash_order(DamageTarget::Beacon(id), amount, by, source, room);
            }
        }
        own
    }

    fn splash_order(
        &mut self,
        target: DamageTarget,
        amount: Damage,
        by: SeatId,
        source: Option<AssetId>,
        room: usize,
    ) {
        let order = DamageOrder {
            target,
            amount,
            by,
            source,
        };
        if self.push_damage(order, room).is_err() {
            self.combat.drop(CombatDrop::DamageQueueFull);
        }
    }

    /// Apply every queued order, target by target (E2, E32), and empty the
    /// queue. Walked through an index sorted in place, so nothing allocates
    /// and an order filed while it runs is never met: nothing files during it.
    pub(super) fn apply_damage(&mut self) {
        if self.damage.is_empty() {
            return;
        }
        let mut index = core::mem::take(&mut self.damage_index);
        index.clear();
        let mut filed: u32 = 0;
        for _ in &self.damage {
            index.push(filed);
            filed = filed.saturating_add(1);
        }
        let damage = &self.damage;
        // item 62: the key is (target, filing index), and the filing index is
        // unique, so the order is total.
        index.sort_unstable_by_key(|at| {
            (
                damage
                    .get(crate::math::index::row(*at))
                    .map(|order| order.target),
                *at,
            )
        });
        let mut at: usize = 0;
        while let Some(first) = index.get(at).copied() {
            let Some(target) = self
                .damage
                .get(crate::math::index::row(first))
                .map(|order| order.target)
            else {
                break;
            };
            let mut end = at.saturating_add(1);
            while index
                .get(end)
                .and_then(|next| self.damage.get(crate::math::index::row(*next)))
                .is_some_and(|order| order.target == target)
            {
                end = end.saturating_add(1);
            }
            if let Some(group) = index.get(at..end) {
                self.apply_group(target, group);
            }
            at = end;
        }
        index.clear();
        self.damage_index = index;
        self.damage.clear();
    }

    /// Apply one target's orders: the credit split, the drain, the attacker
    /// memory, and a death or a retreat.
    #[allow(
        clippy::too_many_lines,
        reason = "one order group's whole landing -- the row, the dealers, the split, the drain, the memory, the death or the retreat -- read and written once each, in the order the rule states them"
    )]
    fn apply_group(&mut self, target: DamageTarget, group: &[u32]) {
        let row = match self.target_row(target) {
            Ok(row) => row,
            Err(reason) => {
                for _ in group {
                    self.damage_drops.count(reason);
                }
                return;
            }
        };
        let index = row.index();
        let (hp, owner, asset) = match target {
            DamageTarget::Unit(unit) => (
                self.units.hit_points().get(index).copied(),
                self.units.seats().get(index).copied(),
                AssetId::of_unit(unit),
            ),
            DamageTarget::Beacon(beacon) => (
                self.beacons.hit_points().get(index).copied(),
                self.beacons.seats().get(index).copied(),
                AssetId::of_beacon(beacon),
            ),
            DamageTarget::Structure(structure) => (
                self.structures.hit_points().get(index).copied(),
                self.structures.seats().get(index).copied(),
                AssetId::of_structure(structure),
            ),
        };
        let (Some(hp), Some(owner), Ok(asset)) = (hp, owner, asset) else {
            for _ in group {
                self.damage_drops.count(DamageDrop::NoSuchRow);
            }
            return;
        };
        if !hp.is_alive() {
            for _ in group {
                self.damage_drops.count(DamageDrop::AlreadyDead);
            }
            return;
        }
        // The dealers, one bucket per seat, ascending: an enemy seat's own
        // bucket, and nobody's (`SeatId::NEUTRAL`) for the owner's own and
        // seat-less damage, which shares in the clamp and credits nobody.
        let has_owner = SeatId::new(owner).is_some();
        let mut buckets = core::mem::take(&mut self.dealers);
        buckets.clear();
        let mut total: i64 = 0;
        // The attacker remembered: the enemy order of the largest amount,
        // then the lowest seat, then the earliest filed (E12; the sim's
        // ties go to the lowest seat).
        let mut last_enemy: Option<(i64, u8, AssetId)> = None;
        for at in group {
            let Some(order) = self.damage.get(crate::math::index::row(*at)).copied() else {
                continue;
            };
            let amount = i64::from(order.amount.raw());
            total = total.saturating_add(amount);
            let enemy = has_owner && order.by.is_some() && order.by.raw() != owner;
            let bucket = if enemy {
                order.by.raw()
            } else {
                SeatId::NEUTRAL.raw()
            };
            match buckets.binary_search_by_key(&bucket, |(seat, _)| *seat) {
                Ok(found) => {
                    if let Some((_, sum)) = buckets.get_mut(found) {
                        *sum = sum.saturating_add(amount);
                    }
                }
                Err(place) => buckets.insert(place, (bucket, amount)),
            }
            if enemy && let Some(source) = order.source {
                let better = last_enemy.is_none_or(|(held, seat, _)| {
                    amount > held || (amount == held && order.by.raw() < seat)
                });
                if better {
                    last_enemy = Some((amount, order.by.raw(), source));
                }
            }
        }
        let removed = total.min(i64::from(hp.raw()));
        let mut split = core::mem::take(&mut self.dealt_split);
        let mut topped = core::mem::take(&mut self.topped);
        crate::credit::apportion_wide(removed, &buckets, &mut split, &mut topped);
        for (seat, share) in &split {
            if !SeatId::new(*seat).is_some() || *share <= 0 {
                continue;
            }
            // Item 17: an eliminated seat's credit is dropped, not
            // redistributed, and that holds for damage it dealt before it fell
            // and lands after, a shell in flight among it: its share is apportioned
            // with the rest, so nobody else's grows, and booked to nobody.
            let alive = self
                .seat_row(SeatId::new(*seat))
                .is_some_and(|index| self.seats.is_alive(index));
            if !alive {
                continue;
            }
            let booked = i32::try_from(*share)
                .is_ok_and(|share| self.credit.credit(asset.raw(), SeatId::new(*seat), share));
            if !booked {
                self.combat.drop(CombatDrop::CreditUnbooked);
            }
            self.count_dealt(*seat, owner, *share);
        }
        split.clear();
        buckets.clear();
        self.dealt_split = split;
        self.dealers = buckets;
        self.topped = topped;
        let left = match Damage::new(removed) {
            Ok(damage) => hp.damaged_by(damage),
            Err(_) => hp,
        };
        let tick = self.tick.raw();
        let hp_slot = match target {
            DamageTarget::Unit(_) => self.units.hit_points_mut().get_mut(index),
            DamageTarget::Beacon(_) => self.beacons.hit_points_mut().get_mut(index),
            DamageTarget::Structure(_) => self.structures.hit_points_mut().get_mut(index),
        };
        if let Some(slot) = hp_slot {
            *slot = left;
        }
        if let Some((_, _, source)) = last_enemy {
            // The seat remembers the attack too, so `RETURN_FIRE` answers an
            // asset that killed its victim outright (decision 4: "damaged
            // one of the seat's own assets", dead ones among them).
            if let Some(row) = self.seat_row(SeatId::new(owner))
                && let Some(memory) = self.seats.attacks_mut().get_mut(row)
            {
                memory.attacker = source.raw();
                memory.attacked_at = tick;
            }
            let arms = match target {
                DamageTarget::Unit(_) => self.units.arms_mut().get_mut(index),
                DamageTarget::Beacon(_) => self.beacons.arms_mut().get_mut(index),
                DamageTarget::Structure(_) => self.structures.arms_mut().get_mut(index),
            };
            if let Some(arms) = arms {
                arms.attacker = source.raw();
                arms.attacked_at = tick;
            }
        }
        if !left.is_alive() {
            if let Some((by, firer)) = self.killing_shot(group) {
                self.tell_killing_shot(target, (by, firer), owner, asset, index);
                self.note_a_fall(asset, SeatId::new(owner), (by, firer));
            }
            self.deaths.push(target);
        } else if let DamageTarget::Unit(unit) = target {
            self.consider_retreat(unit, row);
        }
    }

    /// The shot of `group` that killed what the group's damage was filed on: its
    /// seat, and the asset that dealt it.
    ///
    /// The shot is the order of `group` of the largest amount that a seat's
    /// asset dealt, ties to the lowest seat and then the earliest filed: the
    /// group is in filing order, so a strictly larger amount or a lower seat
    /// is what replaces the one held (E12's rule for the attacker memory).
    /// `None` for a group no seat's asset dealt into: that death had no shot. A
    /// collapse's damage carries no source (`support.rs`), so a death under a
    /// fallen region has none either. Nor has one whose filed order is gone
    /// from the queue, which is counted ([`CombatDrop::KillingShotUntold`]).
    fn killing_shot(&mut self, group: &[u32]) -> Option<(SeatId, AssetId)> {
        let mut shot: Option<(i64, u8, AssetId)> = None;
        for at in group {
            let Some(order) = self.damage.get(crate::math::index::row(*at)).copied() else {
                self.combat.drop(CombatDrop::KillingShotUntold);
                return None;
            };
            let Some(source) = order.source else {
                continue;
            };
            if !order.by.is_some() {
                continue;
            }
            let amount = i64::from(order.amount.raw());
            let better = shot.is_none_or(|(held, seat, _)| {
                amount > held || (amount == held && order.by.raw() < seat)
            });
            if better {
                shot = Some((amount, order.by.raw(), source));
            }
        }
        shot.map(|(_, seat, source)| (SeatId::new(seat), source))
    }

    /// Tell the shot that killed `victim` (`owner`'s, in row `index` of
    /// `target`'s table), `firer`'s ([`World::killing_shot`]): a `killing_shot`
    /// line for the firer's seat (S4's slice 1, the AI play harness's measures;
    /// decisions-log item 258).
    ///
    /// A line this cannot write because the world's own tables disagree (a
    /// victim row with no kind or no place, an Attack row whose beacon has no
    /// row) is counted ([`CombatDrop::KillingShotUntold`]), never written
    /// half-read.
    fn tell_killing_shot(
        &mut self,
        target: DamageTarget,
        (firer_seat, firer): (SeatId, AssetId),
        owner: u8,
        victim: AssetId,
        index: usize,
    ) {
        let read = match target {
            DamageTarget::Unit(_) => self.units.kinds().get(index).copied().and_then(|kind| {
                Some((
                    Some(NonZeroU8::new(kind)?),
                    self.units.positions().get(index).copied()?,
                    self.is_pursuing(index, kind),
                ))
            }),
            // A beacon has no kind.
            DamageTarget::Beacon(_) => self
                .beacons
                .positions()
                .get(index)
                .copied()
                .map(|at| (None, at, false)),
            DamageTarget::Structure(_) => {
                self.structures
                    .kinds()
                    .get(index)
                    .copied()
                    .and_then(|kind| {
                        Some((
                            Some(NonZeroU8::new(kind)?),
                            self.structures.positions().get(index).copied()?,
                            false,
                        ))
                    })
            }
        };
        let (Some((victim_kind, at, pursuing)), Some(attacking)) =
            (read, self.attacking(owner, firer_seat.raw()))
        else {
            self.combat.drop(CombatDrop::KillingShotUntold);
            return;
        };
        let shot = crate::events::KillingShot {
            victim,
            victim_seat: SeatId::new(owner),
            victim_kind,
            firer_kind: self.kind_of_asset(firer),
            victim_pursuing: pursuing,
            victim_attacking: attacking,
        };
        self.emit(
            self.tick,
            Emission::of(EventKind::KillingShot)
                .seat(firer_seat)
                .subject(firer)
                .at(Position::from_array(at))
                .value(shot.value()),
        );
    }

    /// Whether the unit in row `index`, of kind id `kind`, is pursuing: out
    /// with its Attack beacon's launched force, or a guard (any unit but a
    /// picket's scout) of a Defend beacon whose guards have a quarry. A unit
    /// that answers fire from where it stands is not pursuing.
    fn is_pursuing(&self, index: usize, kind: u8) -> bool {
        let Some(party) = self.party_of(index) else {
            return false;
        };
        let raiding = self
            .attack
            .raid_of(party)
            .is_some_and(|row| row.phase == crate::attack::Phase::Launched);
        let quarry = match party {
            Party::Stake(home) => self.defend.row_of(home).map(|row| row.quarry),
            Party::Kept(key) => self.kept.record(key).map(|kept| kept.quarry),
            Party::Force(_) => None,
        };
        let guarding = kind != UnitKind::Scout.id()
            && quarry.is_some_and(|quarry| quarry != crate::tables::NO_QUARRY);
        raiding || guarding
    }

    /// An asset's kind, read by its id's table: a unit's or a structure's
    /// kind id, and `None` for a beacon, a wreck and an asset whose row has
    /// gone or been reused (a mortar's shell can land after its mortar fell).
    fn kind_of_asset(&self, asset: AssetId) -> Option<NonZeroU8> {
        let kind = match asset.tag() {
            AssetId::TAG_UNIT => self
                .units
                .row_of(UnitId::new(asset.index()))
                .ok()
                .and_then(|row| self.units.kinds().get(row.index()).copied()),
            AssetId::TAG_STRUCTURE => self
                .structures
                .row_of(StructureId::new(asset.index()))
                .ok()
                .and_then(|row| self.structures.kinds().get(row.index()).copied()),
            _ => None,
        };
        kind.and_then(NonZeroU8::new)
    }

    /// Whether `seat` has a launched force, an Attack beacon's or one out by a
    /// record of its own, that is going after `of`: one of its beacons or its commander, or a voxel inside the
    /// sphere of one of its live beacons. A force still gathering, and a
    /// unit answering fire, are not attacking. `None` for an Attack row whose
    /// beacon has no row: the tables disagreeing.
    pub(crate) fn attacking(&self, seat: u8, of: u8) -> Option<bool> {
        let forces = self.attack.forces().iter();
        let stakes = self.attack.rows().iter().map(|row| (row, None));
        for (row, sent_by) in stakes.chain(forces.map(|force| (&force.row, Some(force.seat)))) {
            if row.phase != crate::attack::Phase::Launched {
                continue;
            }
            let owner = if let Some(seat) = sent_by {
                seat.raw()
            } else {
                let at = self.beacons.row_of(row.beacon).ok()?;
                self.beacons.seats().get(at.index()).copied()?
            };
            if owner != seat {
                continue;
            }
            let aimed = if row.target == crate::attack::NO_TARGET {
                self.on_ground_of(of, row.aim_at)
            } else {
                self.owner_of_target(row.target) == Some(of)
            };
            if aimed {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Whether `at` lies inside the sphere of a live beacon of `seat`'s.
    fn on_ground_of(&self, seat: u8, at: [Fx; 3]) -> bool {
        self.beacons
            .ids()
            .iter()
            .zip(self.beacons.seats())
            .filter(|(_, owner)| **owner == seat)
            .any(|(id, _)| crate::mandate::inside_sphere(self, BeaconId::new(*id), at))
    }

    /// The seat of what an Attack row goes after: a beacon's or a unit's
    /// (a hunted commander), or `None` for a target that has gone, whose
    /// seat a launched force can no longer be going after.
    fn owner_of_target(&self, target: u32) -> Option<u8> {
        let asset = AssetId::new(target);
        match asset.tag() {
            AssetId::TAG_BEACON => self
                .beacons
                .row_of(BeaconId::new(asset.index()))
                .ok()
                .and_then(|row| self.beacons.seats().get(row.index()).copied()),
            AssetId::TAG_UNIT => self
                .units
                .row_of(UnitId::new(asset.index()))
                .ok()
                .and_then(|row| self.units.seats().get(row.index()).copied()),
            _ => None,
        }
    }

    /// The row a damage order's target lives in, checked by generation (S2's
    /// plan, E1): an order against an asset whose row has since been freed or
    /// reused is [`DamageDrop::StaleGeneration`], never a hit on whatever
    /// took the row.
    fn target_row(&self, target: DamageTarget) -> Result<Row, DamageDrop> {
        let found = match target {
            DamageTarget::Unit(unit) => self.units.row_of(unit),
            DamageTarget::Beacon(beacon) => self.beacons.row_of(beacon),
            DamageTarget::Structure(structure) => self.structures.row_of(structure),
        };
        found.map_err(|error| match error {
            crate::ids::RefError::Stale => DamageDrop::StaleGeneration,
            crate::ids::RefError::Id(_) | crate::ids::RefError::NoSuchRow => DamageDrop::NoSuchRow,
        })
    }

    /// Count `share` hit points `by` dealt to `owner`'s assets: the unhashed
    /// seat-against-seat counter decision 36's kingmaking check reads (E15).
    fn count_dealt(&mut self, by: u8, owner: u8, share: i64) {
        let seats = crate::math::index::row(self.seats.len());
        let (by, owner) = (usize::from(by), usize::from(owner));
        if by >= seats || owner >= seats {
            return;
        }
        let Some(slot) = by
            .checked_mul(seats)
            .and_then(|base| base.checked_add(owner))
            .and_then(|at| self.damage_dealt.get_mut(at))
        else {
            return;
        };
        *slot = slot.saturating_add(share.unsigned_abs());
    }

    /// The hit points `by` has dealt to `owner`'s assets this match, as
    /// credited (E15; decision 36): unhashed, never snapshotted, zero for a
    /// seat this world has not got.
    #[must_use]
    pub fn damage_dealt(&self, by: SeatId, owner: SeatId) -> u64 {
        let seats = crate::math::index::row(self.seats.len());
        let (by, owner) = (usize::from(by.raw()), usize::from(owner.raw()));
        if by >= seats || owner >= seats {
            return 0;
        }
        let Some(dealt) = by
            .checked_mul(seats)
            .and_then(|base| base.checked_add(owner))
            .and_then(|at| self.damage_dealt.get(at))
        else {
            return 0;
        };
        *dealt
    }

    /// A unit that survived its damage retreats once it is below its home
    /// beacon's `retreat_hp_pct` (decision 4): to the Stake with a repair drone
    /// that it knows of ([`World::retreat_beacon`]), else to its home, and the
    /// retreat is announced. A commander never retreats this
    /// way: it has the reflex (item 21's 20 % rule).
    fn consider_retreat(&mut self, unit: UnitId, row: Row) {
        let index = row.index();
        let (Some(kind), Some(seat), Some(hp), Some(home), Some(retreat), Some(at)) = (
            self.units
                .kinds()
                .get(index)
                .copied()
                .and_then(UnitKind::from_id),
            self.units.seats().get(index).copied(),
            self.units.hit_points().get(index).copied(),
            self.units.home(row),
            self.units.retreats().get(index).copied(),
            self.units.positions().get(index).copied(),
        ) else {
            return;
        };
        if kind == UnitKind::Commander || retreat.is_some() {
            return;
        }
        if !self.below_retreat(index, (kind, hp), home) {
            return;
        }
        let Some(to) = self.retreat_beacon(SeatId::new(seat), at, (index, home)) else {
            return;
        };
        if let Some(slot) = self.units.retreats_mut().get_mut(index) {
            *slot = to;
        }
        let point = self.retreat_point(index, to);
        let mut emission = Emission::of(EventKind::RetreatAnnounced)
            .seat(SeatId::new(seat))
            .subject_of(AssetId::of_unit(unit))
            .value(i64::from(to.raw()));
        if let Some(point) = point {
            emission = emission.at(Position::from_array(point));
        }
        self.emit(self.tick, emission);
    }

    /// Whether `hp` of the `kind` in row `unit` homed to `home` is below the home's retreat
    /// threshold: `hp * 100 < pct * max`, in integers. A threshold of zero
    /// never retreats, and a home since freed has none. A raider's is the one its
    /// force goes by, as its `roe` is ([`crate::attack::AttackRow::orders`]), and that
    /// of a unit on a record the one it left with ([`crate::kept`]).
    pub(crate) fn below_retreat(
        &self,
        unit: usize,
        (kind, hp): (UnitKind, Hp),
        home: BeaconId,
    ) -> bool {
        let Ok(row) = self.beacons.row_of(home) else {
            return false;
        };
        let Some(common) = self.beacons.commons().get(row.index()) else {
            return false;
        };
        let held = self
            .kept_of_unit(unit)
            .map_or(common, |kept| &kept.common)
            .retreat_hp_pct;
        let raid = self
            .party_of(unit)
            .filter(|_| kind == UnitKind::Raider)
            .and_then(|party| self.attack.raid_of(party));
        let pct = raid.map_or(held, |raid| raid.force_retreat(held));
        if pct == 0 {
            return false;
        }
        let max = i64::from(self.unit_max_hp(kind).raw());
        i64::from(hp.raw()).saturating_mul(100) < i64::from(pct).saturating_mul(max)
    }

    /// Where the unit in row `unit`, homed to `home` and of `seat` at `from`, retreats to
    /// (decision 4), by what it knows ([`World::known_refuge`]): the Stake where a
    /// repair drone stands, else its home while that is alive. One out by a record
    /// goes to the Stake it takes for home, standing or not: it has heard of no other
    /// (`docs/design/sensing.md`, sections 3.4 and 3.5).
    pub(crate) fn retreat_beacon(
        &mut self,
        seat: SeatId,
        from: [Fx; 3],
        (unit, home): (usize, BeaconId),
    ) -> Option<BeaconId> {
        if let Some(refuge) = self.known_refuge(unit, seat, from) {
            return Some(refuge.stake);
        }
        let home = self.bound_of_unit(unit).map_or(home, |(bound, _)| bound);
        self.retreat_point(unit, home).map(|_| home)
    }

    /// Where the unit in row `unit` walks to retreat to the Stake `to`: where that
    /// stands, or, where the unit takes `to` for home by a record or knows it for its
    /// refuge, where it stood as far as the unit knows. `None` once it is gone, and
    /// for a refuge the unit has seen gone.
    pub(crate) fn retreat_point(&self, unit: usize, to: BeaconId) -> Option<[Fx; 3]> {
        if let Some((bound, place)) = self.bound_of_unit(unit)
            && bound == to
        {
            return Some(place);
        }
        let id = self.units.ids().get(unit).copied()?;
        match self.kept.refuge_of(id) {
            Some(refuge) if refuge.stake == to => {
                (!self.sees_it_gone(unit, refuge)).then_some(refuge.place)
            }
            _ => crate::defend::live_beacon_at(self, to),
        }
    }

    /// Whether a live repair drone of `seat`'s stands inside `beacon`'s
    /// sphere: where a retreating unit waits to be repaired (decision 4).
    pub(crate) fn repairs_at(&self, seat: SeatId, beacon: BeaconId) -> bool {
        self.units
            .kinds()
            .iter()
            .zip(self.units.seats())
            .zip(self.units.hit_points())
            .zip(self.units.positions())
            .any(|(((kind, unit_seat), unit_hp), unit_at)| {
                *kind == UnitKind::RepairDrone.id()
                    && *unit_seat == seat.raw()
                    && unit_hp.is_alive()
                    && crate::mandate::inside_sphere(self, beacon, *unit_at)
            })
    }

    /// The settle function (E2): kill credit, the destroyed value and the kill
    /// counters ([`crate::credit::settle`]), then every unit and structure the
    /// tick killed: its seat's loss, `unit_destroyed` or
    /// `structure_destroyed`, and its wreck. Runs in the kill-credit phase,
    /// after combat; `fall` runs it again after the voxel phase.
    pub(super) fn settle_deaths(&mut self) {
        let mut shares = core::mem::take(&mut self.credit_shares);
        let mut split = core::mem::take(&mut self.credit_split);
        crate::credit::settle(self, &mut shares, &mut split);
        shares.clear();
        split.clear();
        self.credit_shares = shares;
        self.credit_split = split;
        let mut deaths = core::mem::take(&mut self.deaths);
        for target in &deaths {
            self.settle_death(*target);
        }
        deaths.clear();
        self.deaths = deaths;
    }

    /// One death's loss, event and wreck.
    fn settle_death(&mut self, target: DamageTarget) {
        let Ok(row) = self.target_row(target) else {
            return;
        };
        let index = row.index();
        let (seat, at, cost, kind_id, asset, kind) = match target {
            DamageTarget::Unit(unit) => {
                let Some(kind) = self
                    .units
                    .kinds()
                    .get(index)
                    .copied()
                    .and_then(UnitKind::from_id)
                else {
                    return;
                };
                if kind == UnitKind::Commander {
                    return;
                }
                (
                    self.units.seats().get(index).copied(),
                    self.units.positions().get(index).copied(),
                    self.unit_cost(kind),
                    kind.id(),
                    AssetId::of_unit(unit),
                    EventKind::UnitDestroyed,
                )
            }
            DamageTarget::Structure(structure) => {
                let Some(kind) = self
                    .structures
                    .kinds()
                    .get(index)
                    .copied()
                    .and_then(StructureKind::from_id)
                else {
                    return;
                };
                (
                    self.structures.seats().get(index).copied(),
                    self.structures.positions().get(index).copied(),
                    self.structure_cost(kind),
                    kind.id(),
                    AssetId::of_structure(structure),
                    EventKind::StructureDestroyed,
                )
            }
            // A beacon's death is the Match phase's: `beacon_destroyed`, its
            // structures ruined and its loss counted at the edge.
            DamageTarget::Beacon(_) => return,
        };
        let (Some(seat), Some(at)) = (seat, at) else {
            return;
        };
        let seat = SeatId::new(seat);
        let mut emission = Emission::of(kind)
            .subject_of(asset)
            .at(Position::from_array(at))
            .value(i64::from(kind_id));
        if seat.is_some() {
            emission = emission.seat(seat);
        }
        self.emit(self.tick, emission);
        // A ruin is nobody's: its destruction is no seat's loss and leaves no
        // wreck (it was already salvage).
        if !seat.is_some() {
            return;
        }
        self.count_loss(seat);
        let holder = match target {
            DamageTarget::Unit(_) => self.holder_of_unit_row(index),
            DamageTarget::Structure(_) => self.holder_of_structure_row(index),
            DamageTarget::Beacon(_) => None,
        };
        let in_touch = crate::sight::speaks_for(holder, seat);
        // Before the fall is told: whoever hears of it then tells the Stake.
        if let (DamageTarget::Unit(_), Ok(asset)) = (target, asset) {
            self.lose_a_raider(index, asset, holder);
            self.kept.lose(asset.index());
        }
        self.note_fallen(seat, asset, kind_id, at, (holder, in_touch));
        let salvage = crate::economy::percent_of(cost, self.rules.combat().salvage_percent);
        if salvage.raw() > 0 {
            self.leave_wreck(at, salvage);
        }
    }

    /// The unit in `row`, `asset`, fell, where it wrote to `holder`. Where it was a
    /// raider on a raid that was not in touch with the group of the Stake that sent it, that Stake
    /// takes itself to have it until it hears of the fall
    /// ([`crate::attack::AttackTable::unheard`]; M8's `orders1`).
    fn lose_a_raider(
        &mut self,
        row: usize,
        asset: AssetId,
        holder: Option<crate::picture::Holder>,
    ) {
        if self.units.kinds().get(row) != Some(&UnitKind::Raider.id()) {
            return;
        }
        let (Some(party), Some(seat)) = (self.party_of(row), self.units.seats().get(row)) else {
            return;
        };
        let seat = SeatId::new(*seat);
        let sender = self.attack.sender_of(party);
        // A unit homed to a Stake of another writ is no raid's.
        let raid = self.attack.raid_of(party).map(|_| seat);
        let raids = raid.is_some();
        crate::attack::force::lose_a_member(self, asset.index());
        // What it alone was to tell of its raid on this tick, another of the raid
        // tells. One in touch had told it.
        if let Some(seat) = raid
            && !crate::sight::speaks_for(holder, seat)
        {
            let next = crate::attack::knower_of(self, party, seat);
            self.events
                .hand_on(self.tick, UnitId::new(asset.index()), next);
        }
        // One that has fallen hears of nothing.
        let stands = |home: &BeaconId| crate::defend::live_beacon_at(self, *home).is_some();
        let Some(home) = sender.filter(|_| raids).filter(stands) else {
            return;
        };
        if holder.is_some() && holder == self.picture_of_beacon(home) {
            return;
        }
        let seat = self.seat_of_beacon(home);
        let mut attack = core::mem::take(&mut self.attack);
        let lost = attack.lose(home, asset, |by| self.seat_of_beacon(by) == seat);
        self.attack = attack;
        match lost {
            Ok(()) => {}
            Err(crate::attack::LossRefused::NoRoom) => self.count_loss_unwaited(),
        }
    }

    /// Count one of `seat`'s assets lost (E15).
    pub(super) fn count_loss(&mut self, seat: SeatId) {
        if let Some(tally) = self.tally_mut(seat) {
            tally.losses = tally.losses.saturating_add(1);
        }
    }

    /// `seat`'s tally, to write into, or `None` for a seat this world has not
    /// got.
    pub(crate) fn tally_mut(&mut self, seat: SeatId) -> Option<&mut Tally> {
        let row = self.seat_row(seat)?;
        self.seats.tallies_mut().get_mut(row)
    }

    /// `seat`'s tally for the match ([`Tally`]; S2's plan, E15), or `None`
    /// for a seat this world has not got.
    #[must_use]
    pub fn tally(&self, seat: SeatId) -> Option<Tally> {
        let row = self.seat_row(seat)?;
        self.seats.tallies().get(row).copied()
    }

    /// Leave a wreck worth `salvage` at `at` (E16), burying the oldest wreck
    /// first when the table is full (decision 25), and announce it.
    fn leave_wreck(&mut self, at: [Fx; 3], salvage: Money) {
        let tick = self.tick.raw();
        let placed = match self.wrecks.place(self.wreck_limit, at, salvage, tick) {
            Ok(placed) => Ok(placed),
            Err(_) => {
                if self.bury_oldest_wreck(at) {
                    self.wrecks.place(self.wreck_limit, at, salvage, tick)
                } else {
                    Err(crate::tables::TableFull {
                        room: self.wreck_limit,
                    })
                }
            }
        };
        let Ok(placed) = placed else {
            self.combat.drop(CombatDrop::NoWreckRoom);
            return;
        };
        self.emit(
            self.tick,
            Emission::of(EventKind::WreckLeft)
                .subject_of(AssetId::of_wreck(placed.id))
                .at(Position::from_array(at))
                .value(salvage.raw()),
        );
    }

    /// Bury the oldest unsalvaged wreck -- the earliest left, ties to the
    /// lowest id -- freeing its row, and say so. `false` when no wreck stands.
    ///
    /// The event always carries a place, as every world line must (the
    /// gateway refuses a world event with none): the buried wreck's, or, for
    /// a row whose place cannot be read, `instead`, where the new wreck lies.
    fn bury_oldest_wreck(&mut self, instead: [Fx; 3]) -> bool {
        let mut oldest: Option<(u32, u32, Row)> = None;
        let rows = self
            .wrecks
            .ids()
            .iter()
            .zip(self.wrecks.left_at())
            .zip(self.wrecks.frees())
            .zip(Row::all());
        for (((id, left), free), row) in rows {
            if *free {
                continue;
            }
            if oldest.is_none_or(|(at, held, _)| (*left, *id) < (at, held)) {
                oldest = Some((*left, *id, row));
            }
        }
        let Some((_, id, row)) = oldest else {
            return false;
        };
        let at = match self.wrecks.positions().get(row.index()) {
            Some(at) => *at,
            None => instead,
        };
        if self.wrecks.release(row) {
            self.refs.retired();
        }
        self.emit(
            self.tick,
            Emission::of(EventKind::WreckBuried)
                .subject_of(AssetId::of_wreck(crate::tables::WreckId::new(id)))
                .at(Position::from_array(at)),
        );
        true
    }

    /// Whose a wall voxel is **now** (decision 42; E14): the seat its material
    /// names, while the voxel lies inside one of that seat's live spheres, and
    /// nobody's otherwise; `None` too for a voxel that is no wall. Read, never
    /// written: a beacon's death rewrites no voxel.
    ///
    /// A beacon whose sphere a finished Spire has ever grown
    /// ([`crate::tables::BeaconTable::grown`]) keeps the grown radius here,
    /// and here alone (S3's `lic`; decision 6: works outside the shrunken
    /// sphere "stand", and "outside works go neutral on the shrink" was
    /// rejected), so a wall raised in the grown ring stays its builder's when
    /// the Spire falls, while every physical-work path reads the sphere as it
    /// stands now and does no work on it. A beacon never grown keeps decision
    /// 42 unchanged, and a wall whose beacon died goes neutral either way.
    #[must_use]
    pub fn wall_owner(&self, at: [i32; 3]) -> Option<SeatId> {
        let (builder, _) = self.voxels.get(at)?.wall_of()?;
        self.wall_is_held(builder, at).then_some(builder)
    }

    /// Whether a wall `builder` raised at `at` is still its own: inside the
    /// sphere of one of its living beacons.
    pub(crate) fn wall_is_held(&self, builder: SeatId, at: [i32; 3]) -> bool {
        let Some(point) = voxel_point(at) else {
            return false;
        };
        let beacons = &self.beacons;
        beacons
            .seats()
            .iter()
            .zip(beacons.hit_points())
            .zip(beacons.positions().iter().zip(beacons.grown()))
            .enumerate()
            .filter(|(_, ((owner, hp), _))| **owner == builder.raw() && hp.is_alive())
            .any(|(row, (_, (centre, grown)))| {
                if *grown {
                    Sq::between(*centre, point)
                        <= Sq::of_radius(Fx::from_voxels(self.rules.grown_sphere_radius_voxels()))
                } else {
                    crate::spire::inside_at_row(
                        &self.rules,
                        beacons,
                        &self.structures,
                        row,
                        *centre,
                        point,
                    )
                }
            })
    }

    /// An asset's threat (decision 12): its weapon's damage per second from
    /// its row, zero for an unarmed one, a dead one or one this world cannot
    /// find. A pure function of the rules and the asset's kind; `dfnd` and
    /// `atk` read it.
    #[must_use]
    pub fn threat_of(&self, asset: AssetId) -> Threat {
        let weapon = match asset.tag() {
            AssetId::TAG_UNIT => {
                let Ok(row) = self.units.row_of(UnitId::new(asset.index())) else {
                    return Threat::NONE;
                };
                self.units
                    .kinds()
                    .get(row.index())
                    .copied()
                    .and_then(UnitKind::from_id)
                    .and_then(|kind| self.rules.unit(kind).weapon)
            }
            AssetId::TAG_STRUCTURE => {
                let Ok(row) = self.structures.row_of(StructureId::new(asset.index())) else {
                    return Threat::NONE;
                };
                self.structures
                    .kinds()
                    .get(row.index())
                    .copied()
                    .and_then(StructureKind::from_id)
                    .and_then(|kind| self.rules.structure(kind))
                    .and_then(|row| row.weapon)
            }
            AssetId::TAG_BEACON => {
                let beacon = BeaconId::new(asset.index());
                let Ok(row) = self.beacons.row_of(beacon) else {
                    return Threat::NONE;
                };
                let seat = self
                    .beacons
                    .seats()
                    .get(row.index())
                    .copied()
                    .map(SeatId::new);
                let core = seat.and_then(|seat| crate::power::core_of(self, seat)) == Some(beacon);
                core.then(|| self.rules.core_weapon())
            }
            _ => None,
        };
        Threat::of(weapon)
    }

    /// The combat phase's counters (shots, shells and every [`CombatDrop`]).
    /// Diagnostic; never hashed.
    #[must_use]
    pub const fn combat_counts(&self) -> CombatCounts {
        self.combat
    }

    /// Fire a mortar's shell at `aim`, between ticks (fixture API: `atk`'s
    /// breach is the game path that asks a mortar to shell a wall, decision
    /// 41). The shot is the mortar's own: in a Push, its home lit, in range,
    /// off cooldown, its weapon's flight, and its cooldown spent. It does
    /// **not** avoid the firer's own assets, so a test can shell one; the
    /// breach's own shot is the fire step's (`breach_shell`), which holds
    /// its splash to nothing of the seat's (spec section 9).
    ///
    /// # Errors
    ///
    /// [`FireRefused`], naming why the mortar cannot fire.
    pub fn order_shell(&mut self, structure: StructureId, aim: [Fx; 3]) -> Result<(), FireRefused> {
        if self.open_phase.is_some() {
            return Err(FireRefused::MidTick);
        }
        if self.match_state.phase() != MatchPhase::Push {
            return Err(FireRefused::NotInAPush);
        }
        let row = self
            .structures
            .row_of(structure)
            .map_err(|_| FireRefused::NoSuchAsset)?;
        let index = row.index();
        let (Some(kind), Some(seat), Some(hp), Some(building), Some(at), Some(arms)) = (
            self.structures
                .kinds()
                .get(index)
                .copied()
                .and_then(StructureKind::from_id),
            self.structures.seats().get(index).copied(),
            self.structures.hit_points().get(index).copied(),
            self.structures.building().get(index).copied(),
            self.structures.positions().get(index).copied(),
            self.structures.arms().get(index).copied(),
        ) else {
            return Err(FireRefused::NoSuchAsset);
        };
        let home = self.structures.homes().get(index).copied();
        let lit = home.is_some_and(|home| crate::power::beacon_is_live(self, home));
        if !hp.is_alive() || building || !SeatId::new(seat).is_some() || !lit {
            return Err(FireRefused::CannotFire);
        }
        let weapon = self
            .rules
            .structure(kind)
            .and_then(|row| row.weapon)
            .ok_or(FireRefused::NoShell)?;
        let shell = weapon.projectile.ok_or(FireRefused::NoShell)?;
        // Filed between ticks, the shot is the next tick's: it fires then,
        // lands a flight after it, and spends its cooldown from it, so the
        // fixture keeps the spacing the shell room is sized by (E13).
        // Its shot is counted and not listed in [`World::shots`]: it is filed
        // between ticks, and the list holds the shots a tick fired.
        let tick = self.tick.raw().saturating_add(1);
        if tick < arms.ready_at {
            return Err(FireRefused::CoolingDown);
        }
        if Sq::between(at, aim) > Sq::of_radius(weapon.range()) {
            return Err(FireRefused::OutOfRange);
        }
        let flight = distance(at, aim)
            .and_then(|d| shell.flight_ticks(d))
            .ok_or(FireRefused::OutOfRange)?;
        let lands = tick.checked_add(flight).ok_or(FireRefused::OutOfRange)?;
        let asset = AssetId::of_structure(structure).map_err(|_| FireRefused::NoSuchAsset)?;
        self.shells
            .push(
                aim,
                lands,
                (at, tick),
                SeatId::new(seat),
                asset.raw(),
                Armament::Structure(kind),
            )
            .map_err(|_| FireRefused::ShellsFull)?;
        self.combat.shells_fired = self.combat.shells_fired.saturating_add(1);
        self.combat.shots = self.combat.shots.saturating_add(1);
        if let Some(slot) = self.structures.arms_mut().get_mut(index) {
            slot.ready_at = tick.saturating_add(weapon.cooldown_ticks());
        }
        Ok(())
    }
}

/// Why [`World::order_shell`] refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FireRefused {
    /// A tick is open between two of its phases.
    MidTick,
    /// The id names no live row.
    NoSuchAsset,
    /// The match is not in a Push.
    NotInAPush,
    /// The structure is dead, still going up, a ruin, or its home is dark.
    CannotFire,
    /// Its kind fires no shell.
    NoShell,
    /// Its weapon is cooling down.
    CoolingDown,
    /// The aim point is out of its range.
    OutOfRange,
    /// The shell table is full.
    ShellsFull,
}

impl core::fmt::Display for FireRefused {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let why = match self {
            FireRefused::MidTick => "a tick is open between two of its phases",
            FireRefused::NoSuchAsset => "the id names no structure",
            FireRefused::NotInAPush => "the match is not in a Push",
            FireRefused::CannotFire => {
                "the structure is dead, going up, a ruin, or its home is dark"
            }
            FireRefused::NoShell => "the structure fires no shell",
            FireRefused::CoolingDown => "its weapon is cooling down",
            FireRefused::OutOfRange => "the aim point is out of its range",
            FireRefused::ShellsFull => "the shell table is full",
        };
        f.write_str(why)
    }
}

impl std::error::Error for FireRefused {}

/// The centre-bottom point of a voxel, as an asset standing in it would be
/// placed: whole voxels, Q16.16.
fn voxel_point(at: [i32; 3]) -> Option<[Fx; 3]> {
    let [x, y, z] = at;
    Some([
        Fx::from_voxels(i16::try_from(x).ok()?),
        Fx::from_voxels(i16::try_from(y).ok()?),
        Fx::from_voxels(i16::try_from(z).ok()?),
    ])
}

#[cfg(test)]
mod tests {
    use super::{near_segment, walk_reach};
    use crate::math::fixed::Fx;
    use crate::pathing::StepCosts;

    fn at(x: i16, y: i16) -> [Fx; 3] {
        [Fx::from_voxels(x), Fx::from_voxels(y), Fx::ZERO]
    }

    /// The clear line's test against a second derivation, on a grid of
    /// whole voxels: the distance to the segment's line through the 2D cross
    /// product (|offset × line|² ≤ w²|line|²) between the ends, and the
    /// distance to the nearer end past them.
    #[test]
    fn near_segment_agrees_with_the_cross_product_on_a_grid() {
        let ends = [
            ((0, 0), (8, 3)),
            ((2, 5), (-6, -1)),
            ((0, 0), (0, 0)),
            ((3, -4), (3, 9)),
        ];
        for ((fx, fy), (tx, ty)) in ends {
            for width in 1..=3_i16 {
                for px in -8..=12_i16 {
                    for py in -8..=12_i16 {
                        let (lx, ly) = (i64::from(tx - fx), i64::from(ty - fy));
                        let (ox, oy) = (i64::from(px - fx), i64::from(py - fy));
                        let w2 = i64::from(width) * i64::from(width);
                        let along = ox * lx + oy * ly;
                        let length2 = lx * lx + ly * ly;
                        let expected = if length2 == 0 {
                            ox * ox + oy * oy <= w2
                        } else if along <= 0 {
                            false
                        } else if along >= length2 {
                            let (bx, by) = (i64::from(px - tx), i64::from(py - ty));
                            bx * bx + by * by <= w2
                        } else {
                            let cross = ox * ly - oy * lx;
                            cross * cross <= w2 * length2
                        };
                        assert_eq!(
                            near_segment(
                                at(fx, fy),
                                at(tx, ty),
                                at(px, py),
                                Fx::from_voxels(width)
                            ),
                            expected,
                            "from ({fx}, {fy}) to ({tx}, {ty}), point ({px}, {py}), width {width}"
                        );
                    }
                }
            }
        }
    }

    /// The widest coordinates a place can hold neither overflow nor panic.
    #[test]
    fn near_segment_holds_at_the_extremes() {
        let low = [Fx::from_raw(i32::MIN); 3];
        let high = [Fx::from_raw(i32::MAX); 3];
        assert!(!near_segment(low, high, low, Fx::from_voxels(1)));
        assert!(!near_segment(low, low, high, Fx::from_raw(i32::MAX)));
        assert!(near_segment(high, low, [Fx::ZERO; 3], Fx::from_voxels(1)));
    }

    /// The shipped step costs, 10 square, 14 diagonal and 4 a climb, or a
    /// steeper climb.
    fn costs(climb: i32) -> Option<StepCosts> {
        Some(StepCosts::new(
            core::num::NonZeroI32::new(10)?,
            14,
            climb,
            2,
        ))
    }

    /// A commander at 10 cost units a second over a mortar shell's longest
    /// flight, 100 ticks: 5 voxels square at a voxel a second, the dearest
    /// step's banked price less one (359 units, about 1.8 voxels), and the
    /// diagonal's length over its cost: 6.864 voxels, rounded up in Q16.16.
    #[test]
    fn the_walk_over_a_full_flight_is_the_banked_step_and_five_seconds() {
        let shipped = costs(4);
        assert!(shipped.is_some());
        assert_eq!(
            shipped.map(|shipped| walk_reach(shipped, 10, 100)),
            Some(Fx::from_raw(449_839))
        );
        // With no flight at all, what is banked is still walked.
        assert_eq!(
            shipped.map(|shipped| walk_reach(shipped, 10, 0)),
            Some(Fx::from_raw(118_832))
        );
    }

    /// The bound covers every step a walker can take: never less than the
    /// square walk, and it grows with the flight.
    #[test]
    fn the_walk_covers_a_square_walk_and_grows_with_the_flight() {
        let Some(shipped) = costs(4) else {
            panic!("ten is no zero");
        };
        let mut last = walk_reach(shipped, 10, 0);
        for ticks in 1..=200_u32 {
            let walk = walk_reach(shipped, 10, ticks);
            assert!(walk >= last, "never shorter for a longer flight");
            // Square steps only: speed * ticks / (cost * TICK_HZ) voxels.
            let square = (i64::from(ticks) * 10 * 65_536).checked_div(10 * 20);
            assert!(
                square.is_some_and(|square| i64::from(walk.raw()) >= square),
                "at {ticks} ticks"
            );
            last = walk;
        }
    }

    /// A walker that cannot move walks nowhere; a dear climb banks more and
    /// buys less, and the level diagonal still sets the ratio.
    #[test]
    fn a_still_walker_walks_nowhere_and_the_dearest_climb_buys_least() {
        let shipped = costs(4);
        assert_eq!(
            shipped.map(|shipped| walk_reach(shipped, 0, 100)),
            Some(Fx::from_raw(0))
        );
        assert_eq!(
            shipped.map(|shipped| walk_reach(shipped, -5, 100)),
            Some(Fx::from_raw(0))
        );
        // The banked remainder grows with the dearest step (54 * 20 - 1).
        let walk = costs(40).map(|steep| walk_reach(steep, 10, 100));
        let spent: i64 = 54 * 20 - 1 + 1_000;
        let at_least = (spent * 65_536).checked_div(10 * 20);
        assert!(
            walk.zip(at_least)
                .is_some_and(|(walk, at_least)| i64::from(walk.raw()) >= at_least)
        );
    }
}
