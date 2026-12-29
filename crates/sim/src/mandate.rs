// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The mandate layer: what a beacon's writ asks to be paid for (spec section
//! 6; decisions log item 22).
//!
//! # Two layers, and this is the upper one
//!
//! Spec section 6: "Each beacon has two layers. The mandate says **what** to do
//! and carries its settings; the mandate's built-in program decides **how**,
//! every tick. Units and buildings run built-in programs of their own, a
//! separate layer working under the mandate's orders, and the player edits
//! none of them." [`Mandate`] is the upper layer and [`crate::programs`] is the
//! lower one.
//!
//! What a mandate does here is narrow on purpose: it offers the Quartermaster
//! **at most one spend request per tick**. The round robin is what stops a
//! beacon hogging the treasury (spec section 7), and a beacon allowed to file
//! five requests would walk straight around it.
//!
//! # Fabrication follows the work in hand
//!
//! Item 22: "A beacon's fabricator produces a drone only while its mandate has
//! outstanding work its current drones cannot keep up with — unbuilt or damaged
//! targets, reachable ore — and stops when the work is covered. No counts, no
//! cap; headroom is the normal state." The threshold is
//! `economy.backlog_threshold_per_drone`, and the comparison is *work items per
//! available drone*, which is why a beacon with no drone and any work at all
//! asks for one and a beacon with a drone and one item does not.
//!
//! # The script arm stays shut
//!
//! [`crate::seams::BeaconMandate`] carries a `program_id`, which is the
//! `mandate {builtin|script}` seam. Only the built-in arm exists and nothing
//! reads the seam (AGENTS.md §2).

use crate::economy::{Purchase, SpendRequest, Urgency};
use crate::math::fixed::{Fx, Sq};
use crate::math::quantity::{Kw, Money};
use crate::seams::MandateKind;
use crate::tables::{BeaconId, SeatId, StructureId, StructureKind, TargetKind, UnitKind};
use crate::world::World;

/// The mandate seam: one writ, one question.
///
/// Five mandates exist in the schema; **three run at the skeleton** — Build,
/// Mine and Survey — and Defend and Attack arrived with combat at S2 (S2's
/// `dfnd` and `atk`). A mandate
/// that wants nothing this tick answers `None`, which is the normal state:
/// "headroom is the normal state" (item 22).
pub trait Mandate {
    /// Which writ this is.
    fn kind(&self) -> MandateKind;

    /// What this beacon would like paid for, this tick, or `None`.
    ///
    /// Read-only: a mandate never spends. It asks, the Quartermaster decides,
    /// and the Quartermaster phase commits — which is what keeps "all spending
    /// draws from the treasury through the Quartermaster" (spec section 7) true
    /// by construction rather than by agreement.
    fn request(&self, world: &World, beacon: BeaconId) -> Option<SpendRequest>;
}

/// The built-in Build mandate: the Generator blueprint and a target list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Build;

/// The built-in Mine mandate: a mining drone while the seam it holds has work
/// left ([`crate::mining`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mine;

/// The built-in Survey mandate: scouts up to the setting's count.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Survey;

/// The built-in Defend mandate (S2's `dfnd`; [`crate::defend`]): raiders as
/// guards on the threats seen in its sphere, scouts as pickets up to the
/// setting's count.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Defend;

/// The built-in Attack mandate (S2's `atk`; [`crate::attack`]): raiders on
/// the work in hand while its force gathers, and a demolition charge when its
/// breach wants one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Attack;

/// The built-in mandate a writ runs, or `None` for one this build does not run.
///
/// Zero-sized statics rather than values on the beacon table, because a
/// built-in mandate carries no state of its own: everything it reads is the
/// world and the beacon's own settings columns.
#[must_use]
pub fn mandate_for(kind: MandateKind) -> Option<&'static dyn Mandate> {
    match kind {
        MandateKind::Build => Some(&Build),
        MandateKind::Mine => Some(&Mine),
        MandateKind::Survey => Some(&Survey),
        MandateKind::Defend => Some(&Defend),
        MandateKind::Attack => Some(&Attack),
        MandateKind::None => None,
    }
}

impl Mandate for Build {
    fn kind(&self) -> MandateKind {
        MandateKind::Build
    }

    fn request(&self, world: &World, beacon: BeaconId) -> Option<SpendRequest> {
        let seat = seat_of(world, beacon)?;
        // S2's `site`: the work the beacon's drones stand at, paid in advance
        // ([`crate::site`]). Repair first, in its own band, which is second
        // on spec section 7's ladder (decision 43); then the voxel work a
        // build drone waits on, in the Build band. Neither asks for anything
        // while no drone stands at such work, so a beacon with none buys as
        // it did before S2.
        if let Some(repair) = repair_request(world, seat, beacon) {
            return Some(repair);
        }
        if let Some(cost) = crate::site::build_shortfall(world, beacon) {
            return Some(work_request(
                seat,
                beacon,
                Urgency::Build,
                cost,
                Purchase::BuildWork,
            ));
        }
        // The highest-order affordable target that is unbuilt (spec section 6,
        // the Build row): the lowest `order`, ties by list position, among the
        // targets the treasury covers ([`next_unpaid_target`]).
        if let Some(row) = next_unpaid_target(world, beacon) {
            let blueprint = world
                .targets()
                .blueprints()
                .get(row)
                .copied()
                .and_then(StructureKind::from_id)?;
            let (cost, draw) = structure_price(world, blueprint);
            return Some(SpendRequest {
                seat,
                beacon,
                urgency: Urgency::Build,
                cost,
                draw,
                buys: Purchase::Structure(u32::try_from(row).ok()?),
            });
        }
        // Otherwise the fabricator, and only while the work outruns the drones:
        // a repair drone for the repair work in hand (spec section 9: "fabricated
        // by Build beacons on work in hand"; decision 15), then a build drone.
        let repairs = crate::site::repair_work(world, beacon);
        let menders = drones_homed(world, beacon, UnitKind::RepairDrone);
        if backlogged(world, repairs, menders) {
            return Some(unit_request(
                world,
                seat,
                beacon,
                UnitKind::RepairDrone,
                Urgency::Units,
            ));
        }
        let work =
            building_work(world, beacon).saturating_add(crate::site::voxel_work(world, beacon));
        let drones = drones_homed(world, beacon, UnitKind::BuildDrone);
        backlogged(world, work, drones)
            .then(|| unit_request(world, seat, beacon, UnitKind::BuildDrone, Urgency::Units))
    }
}

impl Mandate for Mine {
    fn kind(&self) -> MandateKind {
        MandateKind::Mine
    }

    fn request(&self, world: &World, beacon: BeaconId) -> Option<SpendRequest> {
        let seat = seat_of(world, beacon)?;
        if let Some(repair) = repair_request(world, seat, beacon) {
            return Some(repair);
        }
        // "Reachable ore" is the work in hand (item 22): the seam the beacon
        // holds, while it has a voxel left that the beacon's settings allow
        // and a drone can safely take (`crate::mining`). One item rather than
        // a voxel count, because a seam is a single job: the beacon holds it
        // until it is spent, and counting the voxels would ask the fabricator
        // to field a drone per two voxels of scrap. A spent seam is no work,
        // so the fabricator stops.
        let work = u32::from(world.next_dig(beacon).is_some());
        let drones = drones_homed(world, beacon, UnitKind::MiningDrone);
        // Filed in the Mine band, last on spec section 7's ladder ("defend
        // under attack, then repair, units, build, mine"): the drone is what
        // this mandate spends on, so it is the mandate's own spend.
        backlogged(world, work, drones)
            .then(|| unit_request(world, seat, beacon, UnitKind::MiningDrone, Urgency::Mine))
    }
}

impl Mandate for Survey {
    fn kind(&self) -> MandateKind {
        MandateKind::Survey
    }

    fn request(&self, world: &World, beacon: BeaconId) -> Option<SpendRequest> {
        let seat = seat_of(world, beacon)?;
        if let Some(repair) = repair_request(world, seat, beacon) {
            return Some(repair);
        }
        let row = world.beacons().row_of(beacon).ok()?;
        let wanted = u32::from(world.beacons().scout_counts().get(row.index()).copied()?);
        let have = drones_homed(world, beacon, UnitKind::Scout);
        // A count rather than a backlog: spec section 6's Survey row names
        // "scout count" as a setting, so this is the one mandate the player
        // gives a number to and the fabricator fills it exactly.
        (have < wanted).then(|| unit_request(world, seat, beacon, UnitKind::Scout, Urgency::Units))
    }
}

impl Mandate for Defend {
    fn kind(&self) -> MandateKind {
        MandateKind::Defend
    }

    fn request(&self, world: &World, beacon: BeaconId) -> Option<SpendRequest> {
        let seat = seat_of(world, beacon)?;
        let row = world.beacons().row_of(beacon).ok()?;
        let centre = world.beacons().positions().get(row.index()).copied()?;
        // Guards on work in hand (decision 13): the armed threats its group
        // sees inside the sphere, against the raiders the beacon has, in the
        // band spec section 7's ladder puts first ("defend under attack"),
        // so it is asked for before the repair band below it.
        let eyes = world.picture_of_beacon(beacon)?;
        let threats =
            crate::defend::threats_in_sphere(world, eyes, centre, world.sphere_radius_of(beacon));
        let guards = drones_homed(world, beacon, UnitKind::Raider)
            .saturating_add(crate::attack::raiders_unheard(world, beacon));
        if backlogged(world, threats, guards) {
            return Some(unit_request(
                world,
                seat,
                beacon,
                UnitKind::Raider,
                Urgency::DefendUnderAttack,
            ));
        }
        if let Some(repair) = repair_request(world, seat, beacon) {
            return Some(repair);
        }
        // Pickets as Survey's scouts (decisions-log item 146 (3) (h)): the
        // setting is a count, and the fabricator fills it exactly.
        let wanted = u32::from(world.defend().row_of(beacon)?.settings.pickets);
        let have = drones_homed(world, beacon, UnitKind::Scout);
        (have < wanted).then(|| unit_request(world, seat, beacon, UnitKind::Scout, Urgency::Units))
    }
}

impl Mandate for Attack {
    fn kind(&self) -> MandateKind {
        MandateKind::Attack
    }

    fn request(&self, world: &World, beacon: BeaconId) -> Option<SpendRequest> {
        let seat = seat_of(world, beacon)?;
        // The breach's charge first (decision 9): "loaded at $ 15 when the
        // breach needs it", in the units band, since it is what the raiders
        // carry.
        if crate::attack::wants_charge(world, beacon) {
            return Some(SpendRequest {
                seat,
                beacon,
                urgency: Urgency::Units,
                cost: world.rules().attack().charge_cost,
                draw: Kw::new(0),
                buys: Purchase::Charge,
            });
        }
        if let Some(repair) = repair_request(world, seat, beacon) {
            return Some(repair);
        }
        // Raiders on the work in hand (decision 13's reading): the force the
        // launch waits on, fielded while it gathers. By what the Stake has heard
        // of it: a raider it has not heard is lost is one it takes itself to have,
        // so nobody is fielded in its place
        // (M8's `orders1`; `docs/design/sensing.md`, section 4.1).
        let row = world.attack().row_of(beacon)?;
        if row.believed != crate::attack::Phase::Gathering {
            return None;
        }
        let wanted = row.settings.wanted_force();
        let have = drones_homed(world, beacon, UnitKind::Raider)
            .saturating_add(crate::attack::raiders_unheard(world, beacon));
        (have < wanted).then(|| unit_request(world, seat, beacon, UnitKind::Raider, Urgency::Units))
    }
}

/// The seat a beacon belongs to, or `None` when it is not a live beacon of a
/// seat still in the match.
fn seat_of(world: &World, beacon: BeaconId) -> Option<SeatId> {
    let row = world.beacons().row_of(beacon).ok()?;
    let raw = world.beacons().seats().get(row.index()).copied()?;
    let seat = SeatId::new(raw);
    seat.is_some().then_some(seat)
}

/// One structure kind's price and draw.
fn structure_price(world: &World, kind: StructureKind) -> (Money, Kw) {
    let rules = crate::power::PowerRules::of(world.rules());
    let cost = world.structure_cost(kind);
    (cost, Kw::new(rules.structure_draw(kind)))
}

/// A fabrication request for one unit kind, in the urgency band it is filed
/// under.
///
/// A beacon whose kin-tag setting is on, of a seat that holds the kin tag,
/// asks for the part with the unit, at `units.kin_tag_cost_dollars` on top
/// of the unit's own price (M5's `study1k`): the row's `tagged_cost`, which
/// the rules table sums once at load and refuses there on overflow.
fn unit_request(
    world: &World,
    seat: SeatId,
    beacon: BeaconId,
    kind: UnitKind,
    urgency: Urgency,
) -> SpendRequest {
    let tagged = world.makes_tagged(seat, beacon);
    let row = world.rules().unit(kind);
    SpendRequest {
        seat,
        beacon,
        urgency,
        cost: if tagged { row.tagged_cost } else { row.cost },
        draw: Kw::new(crate::power::PowerRules::of(world.rules()).per_unit),
        buys: Purchase::Unit { kind, tagged },
    }
}

/// Item 22's threshold: work items per available drone, above which the
/// fabricator produces.
///
/// A beacon with **no** drone and any work at all is backlogged whatever the
/// threshold says, because "work its current drones cannot keep up with" is
/// trivially true of no drones.
fn backlogged(world: &World, work: u32, drones: u32) -> bool {
    if work == 0 {
        return false;
    }
    if drones == 0 {
        return true;
    }
    // Read typed at load: a table missing its economy block is refused there
    // (decisions-log item 136 (5)), so this reads the row as it is. The
    // product saturates by rule: a backlog past `u32::MAX` work items is no
    // backlog any count of work can reach.
    let threshold = world.rules().backlog_threshold_per_drone();
    work > drones.saturating_mul(threshold)
}

/// How many living units of `kind` `beacon` has: those homed to it, and the raiders
/// it sent under an earlier writ that are out ([`World::sender_of`]).
fn drones_homed(world: &World, beacon: BeaconId, kind: UnitKind) -> u32 {
    let units = world.units();
    let count = crate::math::index::row(units.len());
    let mut total: u32 = 0;
    let mut row: usize = 0;
    while row < count {
        let homed = world.sender_of(row) == Some(beacon);
        let right = units.kinds().get(row).copied() == Some(kind.id());
        let alive = units.hit_points().get(row).is_some_and(|hp| hp.is_alive());
        if homed && right && alive {
            total = total.saturating_add(1);
        }
        row = row.saturating_add(1);
    }
    total
}

/// The Build target of `beacon` the mandate pays for next: **the highest-order
/// affordable target that is unbuilt** (spec section 6, the Build row; S1's
/// plan, decision 5), as a row of the target table.
///
/// "Highest-order" is the lowest `BuildTarget.order`, ties by list position
/// (`playbook.proto`), which is the row's position among its beacon's targets:
/// a settings edit writes its list in order and an added target goes after the
/// rest. "Affordable" is a cost the seat's treasury covers now. An unaffordable
/// target **waits**: it is passed over for the highest-order one the treasury
/// covers, and asked for again once it is covered. When no unbuilt target is
/// affordable the highest-order one is still the one asked for, so the
/// Quartermaster holds it -- an order the treasury cannot cover is not a spend
/// and fails nothing (spec section 7; only the deploy fails a step for want of
/// money, decision 7) -- and the fabricator waits behind it, as before S1.
///
/// Passed over as unbuildable ([`buildable`], every reason of
/// [`TargetBlocked`]), among them:
///
/// * a target whose column a building of **any** seat already stands on -- a
///   live structure or a live beacon, one building per column, so the first
///   seat to build wins and the other's target waits, reported, which here
///   means it is never paid for while the building stands;
/// * a target bound to a feature that is **lost** -- a name idles when its
///   target is lost, and a held description that found nothing to read again
///   idles with it ([`World`]'s re-read runs first, on the same tick);
/// * a target inside one of the beacon's own **protected areas**, ground the
///   mandate will not build on ([`protected`]).
#[must_use]
pub(crate) fn next_unpaid_target(world: &World, beacon: BeaconId) -> Option<usize> {
    let treasury = seat_of(world, beacon)
        .and_then(|seat| world.seat_row(seat))
        .and_then(|index| world.seats().treasuries().get(index).copied())?;
    let targets = world.targets();
    let mut first: Option<(u32, usize)> = None;
    let mut affordable: Option<(u32, usize)> = None;
    let rows = targets
        .beacons()
        .iter()
        .zip(targets.kinds())
        .zip(targets.built().iter().zip(targets.orders()));
    for (row, ((owner, kind), (built, order))) in rows.enumerate() {
        if *owner != beacon
            || *kind != TargetKind::Build.id()
            || is_wall(world, row)
            || !needs_buying(world, beacon, row, *built)
            || !buildable(world, beacon, row)
            || awaits_levelling(world, beacon, row)
        {
            continue;
        }
        let Some(cost) = target_cost(world, row) else {
            continue;
        };
        // item 62: the row is unique, so the key is a total order.
        let key = (*order, row);
        if first.is_none_or(|held| key < held) {
            first = Some(key);
        }
        if cost.raw() <= treasury.raw() && affordable.is_none_or(|held| key < held) {
            affordable = Some(key);
        }
    }
    affordable.or(first).map(|(_, row)| row)
}

/// What the Build target at `row` costs: its blueprint's build cost. `None` for
/// a row whose blueprint this build does not name, which cannot be built.
fn target_cost(world: &World, row: usize) -> Option<Money> {
    let kind = world
        .targets()
        .blueprints()
        .get(row)
        .copied()
        .and_then(StructureKind::from_id)?;
    Some(world.structure_cost(kind))
}

/// Why a Build target is not bought: it **waits**, unpaid and unworked, until
/// the reason clears (decisions-log item 246: nothing waits on its site
/// silently). Each reason a target takes is reported once, by
/// `build_target_blocked` ([`crate::events::EventKind::BuildTargetBlocked`]),
/// when it begins, and again when it changes to another reason. A seat's
/// money and a beacon's power are not the target's site, and are told by
/// their own: the seat's treasury, and `beacon_browned_out`.
///
/// The ids are the event vocabulary's (AGENTS.md section 5): a new reason
/// takes a new id at the end, and a shipped one never changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetBlocked {
    /// A building of the target's own seat -- a live beacon or a live
    /// structure -- stands on its column (one building per column).
    OwnBuildingOnColumn,
    /// Another seat's building, or a ruin, stands on its column. Whose or
    /// what is never said, and it is told only of a column inside the
    /// beacon's sphere ([`blocked_by`] judges the sphere first).
    OtherBuildingOnColumn,
    /// It lies outside its beacon's sphere as the sphere stands now (S3's
    /// plan, decision 6).
    OutsideSphere,
    /// It lies inside one of its beacon's protected areas.
    Protected,
    /// The feature it is bound to is lost.
    FeatureLost,
    /// The seat's share of the structure table is full.
    NoStructureRoom,
    /// Written at commit on a column the seat's own beacon's list already
    /// claims with a different target, so it was not written: the first
    /// target holds the column.
    ColumnClaimed,
    /// The column's top solid voxel is a wall's, so no structure stands on
    /// it until the wall is gone (decisions-log item 247).
    Walled,
    /// The column holds no ground a structure can stand on.
    NoGround,
    /// A cable the target lays was whole and is cut, and nothing has told the
    /// Stake where (M7's `sense1b3`; `sensing.md`, section 6). It names no
    /// column: the crew walks the run and looks.
    CutUnseen,
}

impl TargetBlocked {
    /// Every reason, in ascending [`TargetBlocked::id`] order.
    pub const ALL: [TargetBlocked; 10] = [
        TargetBlocked::OwnBuildingOnColumn,
        TargetBlocked::OtherBuildingOnColumn,
        TargetBlocked::OutsideSphere,
        TargetBlocked::Protected,
        TargetBlocked::FeatureLost,
        TargetBlocked::NoStructureRoom,
        TargetBlocked::ColumnClaimed,
        TargetBlocked::Walled,
        TargetBlocked::NoGround,
        TargetBlocked::CutUnseen,
    ];

    /// The reason's id, from 1: what an event's value and the target
    /// table's wait column hold. Zero is no wait.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            TargetBlocked::OwnBuildingOnColumn => 1,
            TargetBlocked::OtherBuildingOnColumn => 2,
            TargetBlocked::OutsideSphere => 3,
            TargetBlocked::Protected => 4,
            TargetBlocked::FeatureLost => 5,
            TargetBlocked::NoStructureRoom => 6,
            TargetBlocked::ColumnClaimed => 7,
            TargetBlocked::Walled => 8,
            TargetBlocked::NoGround => 9,
            TargetBlocked::CutUnseen => 10,
        }
    }

    /// The reason an id names, or `None` for zero (no wait) and for an id
    /// no reason holds.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<TargetBlocked> {
        match id {
            1 => Some(TargetBlocked::OwnBuildingOnColumn),
            2 => Some(TargetBlocked::OtherBuildingOnColumn),
            3 => Some(TargetBlocked::OutsideSphere),
            4 => Some(TargetBlocked::Protected),
            5 => Some(TargetBlocked::FeatureLost),
            6 => Some(TargetBlocked::NoStructureRoom),
            7 => Some(TargetBlocked::ColumnClaimed),
            8 => Some(TargetBlocked::Walled),
            9 => Some(TargetBlocked::NoGround),
            10 => Some(TargetBlocked::CutUnseen),
            _ => None,
        }
    }

    /// Whether a decision tick stores the reason in the target table's wait
    /// column: every reason but [`TargetBlocked::ColumnClaimed`], which is
    /// told at commit of a target that is not written.
    #[must_use]
    pub const fn is_stored(self) -> bool {
        !matches!(self, TargetBlocked::ColumnClaimed)
    }

    /// The reason's name, as scenario files and transcripts spell it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            TargetBlocked::OwnBuildingOnColumn => "own_building_on_column",
            TargetBlocked::OtherBuildingOnColumn => "other_building_on_column",
            TargetBlocked::OutsideSphere => "outside_sphere",
            TargetBlocked::Protected => "protected",
            TargetBlocked::FeatureLost => "feature_lost",
            TargetBlocked::NoStructureRoom => "no_structure_room",
            TargetBlocked::ColumnClaimed => "column_claimed",
            TargetBlocked::Walled => "walled",
            TargetBlocked::NoGround => "no_ground",
            TargetBlocked::CutUnseen => "cut_unseen",
        }
    }
}

/// Whether the Build target at `row` of `beacon` can still be built: no
/// reason holds it waiting ([`blocked_by`]). A row or beacon the tables no
/// longer hold is counted ([`crate::ids::StaleRef::TargetBeacon`]) and is
/// never bought.
pub(crate) fn buildable(world: &World, beacon: BeaconId, row: usize) -> bool {
    match blocked_by(world, beacon, row) {
        Ok(reason) => reason.is_none(),
        Err(stale) => {
            world.stale_refs().stale(stale);
            false
        }
    }
}

/// Why the Build target at `row` of `beacon` waits, the first reason in this
/// order, or `None` when it can be bought: it lies in one of the beacon's
/// protected areas; the feature it is bound to, if any, is lost; its column
/// holds no ground; it lies outside the beacon's sphere as it stands now
/// (S3's plan, decision 6: a target a fallen Spire's sphere left outside
/// waits, unbought and unworked, until a Spire is rebuilt); a building stands
/// on its column, the seat's own or another's (one building per column,
/// across seats: a live structure, a ruin included, or a live beacon;
/// decisions-log item 246); a wall tops its column; or the seat's share of
/// the structure table is full, so no purchase could place it.
///
/// The sphere is judged where the structure would stand, not at the anchor
/// the author wrote (decisions-log item 247): at the voxel over the column's
/// ground under any wall ([`crate::site::ground_point`]), and at the level
/// the beacon's terraform would work that ground to
/// ([`crate::site::destination`]). The voxels between the two lie on one
/// column, so a target that passes both is never levelled into an
/// `outside_sphere` wait.
///
/// The sphere is judged before the column, so a seat is told of another
/// seat's building only on a column inside its own sphere, the ground its
/// Build mandate works: a target written far off reads `outside_sphere`
/// whatever stands there, and a wait is no probe of the map.
///
/// # Errors
///
/// [`crate::ids::StaleRef::TargetBeacon`] when the target table holds no
/// such row, or `beacon` names no beacon of a seat: the target is judged by
/// nothing, and the caller counts it.
pub(crate) fn blocked_by(
    world: &World,
    beacon: BeaconId,
    row: usize,
) -> Result<Option<TargetBlocked>, crate::ids::StaleRef> {
    let targets = world.targets();
    let (Some(anchor), Some(feature), Some(seat)) = (
        targets.anchors().get(row).copied(),
        targets.features().get(row).copied(),
        seat_of(world, beacon),
    ) else {
        return Err(crate::ids::StaleRef::TargetBeacon);
    };
    if protected(world, beacon, anchor) {
        return Ok(Some(TargetBlocked::Protected));
    }
    let live = feature == crate::targeting::NO_FEATURE
        || usize::try_from(feature).is_ok_and(|index| world.feature_is_live(index));
    if !live {
        return Ok(Some(TargetBlocked::FeatureLost));
    }
    let [x, y] = crate::targeting::column_of(anchor);
    let Some(ground) = crate::site::ground_point(world, x, y) else {
        return Ok(Some(TargetBlocked::NoGround));
    };
    let reach = crate::site::destination(world, beacon, row, ground);
    let inside = |at: [i32; 3]| {
        crate::site::voxel_point(at).is_some_and(|point| inside_sphere(world, beacon, point))
    };
    if !inside(ground) || !inside(reach) {
        return Ok(Some(TargetBlocked::OutsideSphere));
    }
    if crate::site::own_building_on(world, seat, x, y) {
        return Ok(Some(TargetBlocked::OwnBuildingOnColumn));
    }
    if world.land().building_on(x, y) {
        return Ok(Some(TargetBlocked::OtherBuildingOnColumn));
    }
    match crate::site::stand_voxel(world, x, y) {
        Ok(_) => {}
        Err(crate::site::NoStand::Walled) => return Ok(Some(TargetBlocked::Walled)),
        Err(crate::site::NoStand::NoGround) => return Ok(Some(TargetBlocked::NoGround)),
    }
    if world.structure_room_full(seat) {
        return Ok(Some(TargetBlocked::NoStructureRoom));
    }
    Ok(None)
}

/// Whether `at` lies inside one of `beacon`'s own **protected areas**: ground
/// its Build mandate will not build on (`playbook.proto`'s `protected_areas`;
/// spec section 6's Build row; S1's plan, decision 5).
///
/// The test is on the **column**: `at`'s column is inside when it lies in the
/// area's box, edges included, whatever its height
/// ([`crate::tables::ColumnBox::contains`]).
/// The box is the one the author drew, so a column one step outside it is
/// outside the area.
#[must_use]
pub(crate) fn protected(world: &World, beacon: BeaconId, at: [Fx; 3]) -> bool {
    protected_metered(world, beacon, at, &())
}

/// [`protected`], reporting to `meter` one unit a target row it reads, up to
/// and including the row that answers, or every row when none does
/// ([`crate::seams::Meter`]; dunit part 2): a Spire's site search inside a
/// decision passes the seat's tally.
pub(crate) fn protected_metered(
    world: &World,
    beacon: BeaconId,
    at: [Fx; 3],
    meter: &dyn crate::seams::Meter,
) -> bool {
    let [x, y] = crate::targeting::column_of(at);
    let targets = world.targets();
    let mut read: usize = 0;
    let inside = targets
        .beacons()
        .iter()
        .zip(targets.kinds())
        .zip(targets.areas())
        .inspect(|_| read += 1)
        .any(|((owner, kind), area)| {
            *owner == beacon && *kind == TargetKind::Protected.id() && area.contains(x, y)
        });
    meter.rows(read);
    inside
}

#[cfg(test)]
/// The first Build target of `beacon` that has a structure and is not finished.
///
/// What a build drone walks to: either something still going up, or something
/// of the seat's that has taken damage inside the beacon's sphere. The second
/// half is `repair_threshold_pct`'s, which is S2's with damage — at the
/// skeleton only construction can leave a structure short of full hit points.
///
/// A target inside one of the beacon's protected areas is passed over: a
/// protected area written after its structure was paid for keeps the ground
/// clear of construction, so the drones leave the structure as it stands.
///
/// **A paid structure under a later protected area stays unfinished: ruled**
/// (S3's plan, decision 8, by decisions-log item 154 (4); register S3-22).
/// That is: a structure already paid for and still going up when a later edit
/// protects its ground is left as it stands, for as long as the area holds --
/// nothing finishes, refunds or ruins it -- and it is a target going up again
/// once the area is lifted. The spec does not say which (S1's `build` lane,
/// from its review), so the ruling does.
///
/// The `built` link is a reference into the structure table, checked by
/// generation where it is read (S2's plan, E1): a link to a structure since
/// freed is stale, counted ([`crate::ids::StaleRef::TargetBuilt`]), and read as
/// a target not going up.
#[must_use]
pub(crate) fn next_unfinished_target(world: &World, beacon: BeaconId) -> Option<StructureId> {
    let targets = world.targets();
    let structures = world.structures();
    let rows = targets
        .beacons()
        .iter()
        .zip(targets.kinds())
        .zip(targets.anchors().iter().zip(targets.built()));
    for ((owner, kind), (at, built)) in rows {
        if *owner != beacon
            || *kind != TargetKind::Build.id()
            || !built.is_some()
            || protected(world, beacon, *at)
        {
            continue;
        }
        let Some(index) = built_row(world, *built) else {
            continue;
        };
        // Decision 6: a structure a fallen Spire's sphere left outside
        // stands, and no drone raises it until a Spire is rebuilt.
        if !stands_inside_sphere(world, beacon, index) {
            continue;
        }
        let unfinished = structures.building().get(index).copied() == Some(true);
        let alive = structures
            .hit_points()
            .get(index)
            .is_some_and(|hp| hp.is_alive());
        if unfinished && alive {
            return Some(*built);
        }
    }
    None
}

/// The row a Build target's `built` link names, or `None` for a structure
/// since freed, which is counted as a stale reference and read as a target not
/// going up (S2's plan, E1).
pub(crate) fn built_row(world: &World, built: StructureId) -> Option<usize> {
    match world.structures().row_of(built) {
        Ok(row) => Some(row.index()),
        Err(crate::ids::RefError::Stale) => {
            world.stale_refs().stale(crate::ids::StaleRef::TargetBuilt);
            None
        }
        Err(crate::ids::RefError::Id(_) | crate::ids::RefError::NoSuchRow) => None,
    }
}

/// How many Build targets of `beacon` are outstanding: unpaid, or paid for and
/// still going up.
fn building_work(world: &World, beacon: BeaconId) -> u32 {
    let targets = world.targets();
    let rows = targets
        .beacons()
        .iter()
        .zip(targets.kinds())
        .zip(targets.anchors().iter().zip(targets.built()));
    let mut work: u32 = 0;
    for (row, ((owner, kind), (at, built))) in rows.enumerate() {
        if *owner != beacon || *kind != TargetKind::Build.id() || is_wall(world, row) {
            continue;
        }
        let outstanding = if needs_buying(world, beacon, row, *built) {
            buildable(world, beacon, row)
        } else {
            !protected(world, beacon, *at)
                && built_row(world, *built).is_some_and(|index| {
                    world.structures().building().get(index).copied() == Some(true)
                        && stands_inside_sphere(world, beacon, index)
                })
        };
        if outstanding {
            work = work.saturating_add(1);
        }
    }
    work
}

/// Whether the structure in row `index` stands inside `beacon`'s sphere:
/// decision 6's test for a structure going up, judged where it stands, which
/// is the ground it was bought on and not the anchor its target names
/// (decisions-log item 247), as [`crate::site::build_job`] judges it.
fn stands_inside_sphere(world: &World, beacon: BeaconId, index: usize) -> bool {
    world
        .structures()
        .positions()
        .get(index)
        .is_some_and(|at| inside_sphere(world, beacon, *at))
}

/// Whether `at` lies inside `beacon`'s sphere of authority, grown by a
/// finished Resonance Spire (S3's plan, E3).
///
/// One call reads the structure table once for the radius; a caller asking
/// about many points of one beacon takes [`Sphere::of`] once and asks it.
#[must_use]
pub(crate) fn inside_sphere(world: &World, beacon: BeaconId, at: [Fx; 3]) -> bool {
    Sphere::of(world, beacon).is_some_and(|sphere| sphere.holds_point(at))
}

/// One live beacon's sphere, its centre and its squared radius, read once
/// (S3's `lic`): the radius is [`World::sphere_radius_of`], so a loop that asks
/// about many points walks the structure table once rather than once a point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Sphere {
    centre: [Fx; 3],
    limit: Sq,
}

impl Sphere {
    /// `beacon`'s sphere, or `None` for an id that names no row the beacon
    /// table still holds.
    pub(crate) fn of(world: &World, beacon: BeaconId) -> Option<Sphere> {
        Self::counted(world, beacon, &())
    }

    /// [`Sphere::of`], reporting the Spire test's rows to `meter`
    /// ([`crate::spire::metered::radius_at_row`]; dunit part 2): a decision
    /// passes its tally. Named apart from the `_metered` twins because `of`
    /// is a name the interpreter's sources use for other types.
    pub(crate) fn counted<M: crate::seams::Meter + ?Sized>(
        world: &World,
        beacon: BeaconId,
        meter: &M,
    ) -> Option<Sphere> {
        let row = world.beacons().row_of(beacon).ok()?;
        let centre = world.beacons().positions().get(row.index()).copied()?;
        let radius = crate::spire::metered::radius_at_row(
            world.rules(),
            world.beacons(),
            world.structures(),
            row.index(),
            meter,
        );
        Some(Sphere {
            centre,
            limit: Sq::of_radius(Fx::from_voxels(radius)),
        })
    }

    /// Whether `at` lies inside: squared distances in Q32.32, no square root.
    pub(crate) fn holds_point(self, at: [Fx; 3]) -> bool {
        Sq::between(at, self.centre) <= self.limit
    }
}

/// A request for work paid in advance (S2's `site`): it draws no `kW`, since
/// the drones that do the work already draw.
fn work_request(
    seat: SeatId,
    beacon: BeaconId,
    urgency: Urgency,
    cost: Money,
    buys: Purchase,
) -> SpendRequest {
    SpendRequest {
        seat,
        beacon,
        urgency,
        cost,
        draw: Kw::new(0),
        buys,
    }
}

/// Whether the Build target at `row` is a wall or a cable, whose voxels are
/// paid for one at a time rather than bought whole (S2's `site`; S4's slice
/// 3).
pub(crate) fn is_wall(world: &World, row: usize) -> bool {
    let targets = world.targets();
    targets
        .wall_tops()
        .get(row)
        .is_some_and(|top| *top != crate::tables::NO_WALL)
        || targets
            .blueprints()
            .get(row)
            .is_some_and(|blueprint| StructureKind::id_is_by_the_voxel(*blueprint))
}

/// Whether the Build target at `row` of `beacon` is to be bought: nothing has
/// been paid for it yet, or what was paid for has been destroyed and the
/// beacon's `rebuild_destroyed` is set and the target is no capability
/// structure, which is never rebuilt automatically (item 128 (d); spec
/// section 8). A destroyed target is one whose structure has no hit points
/// left, or whose row has since been freed and reused.
pub(crate) fn needs_buying(
    world: &World,
    beacon: BeaconId,
    row: usize,
    built: StructureId,
) -> bool {
    if !built.is_some() {
        return true;
    }
    let destroyed = match world.structures().row_of(built) {
        Ok(at) => !world
            .structures()
            .hit_points()
            .get(at.index())
            .is_some_and(|hp| hp.is_alive()),
        Err(crate::ids::RefError::Stale) => true,
        Err(crate::ids::RefError::Id(_) | crate::ids::RefError::NoSuchRow) => false,
    };
    if !destroyed {
        return false;
    }
    let rebuild = world
        .beacons()
        .row_of(beacon)
        .ok()
        .and_then(|at| world.beacons().sites().get(at.index()).copied())
        .is_some_and(|site| site.settings.rebuild_destroyed);
    let ordinary = world
        .targets()
        .blueprints()
        .get(row)
        .copied()
        .and_then(StructureKind::from_id)
        .is_some_and(|kind| !kind.is_capability());
    rebuild && ordinary
}

/// The Repair band's top-up for the repair drones homed to `beacon`, whatever
/// its writ (S2's `site`; decision 43). Only a Build beacon fabricates repair
/// drones, but a drone keeps its job when its beacon dies and it is re-homed
/// (spec section 5: a unit's kind is its job), so every mandate asks for the
/// repair work its drones stand at. Without drones at work it asks nothing,
/// so a beacon with none buys as it did before.
fn repair_request(world: &World, seat: SeatId, beacon: BeaconId) -> Option<SpendRequest> {
    crate::site::repair_shortfall(world, beacon)
        .map(|cost| work_request(seat, beacon, Urgency::Repair, cost, Purchase::RepairWork))
}

/// Whether the Build target at `row` of `beacon` waits for its footprint to
/// be levelled before it is bought: its construction begins on level ground,
/// since its footing ignores every edit from then on (the owner's ruling of
/// 2026-10-20; [`crate::footing`]).
fn awaits_levelling(world: &World, beacon: BeaconId, row: usize) -> bool {
    let terraform = world
        .beacons()
        .row_of(beacon)
        .ok()
        .and_then(|at| world.beacons().sites().get(at.index()).copied())
        .map(|site| site.settings.terraform);
    terraform.is_some_and(|terraform| crate::site::levelling_due(world, row, terraform).is_some())
}
