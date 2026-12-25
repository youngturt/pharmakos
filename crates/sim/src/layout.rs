// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Placing a lobby layout (S2's plan, E30; S3's plan, E13), out of `World`
//! (lane `settle`): the placement reads and writes the world only through a
//! [`Placement`], a view whose world is a private field of its own module, so
//! nothing here can name the state the snapshot's door reads (the open phase
//! and the pathing graph's repairer). The door passes a world once, before
//! placement ([`crate::snapshot::Snapshot::door_for_layout`]), and the world
//! the placement hands back is the closed world it was given.

mod placement;

pub(crate) use placement::Placement;

use crate::math::fixed::Fx;
use crate::runner::{
    Layout, LayoutHome, LayoutLicenceRefused, LayoutMachine, LayoutMachines, LayoutMandateSettings,
    LayoutRefused, LayoutSetting, LayoutSettings,
};
use crate::seams::MandateKind;
use crate::tables::{BeaconId, SeatId, StructureKind, UnitKind};

/// Place a lobby layout: every beacon of it, with its mandate, its settings
/// rows (S3's plan, E13) and its starting units fabricated at it, or
/// nothing (S2's plan, E30). The runner is the caller, and checks the lobby
/// ([`crate::runner::Runner::seed_layout_with_settings`]).
///
/// Through the constructors play uses -- [`World::place_beacon`](crate::world::World::place_beacon) and
/// [`World::fabricate`](crate::world::World::fabricate) -- so a layout's beacons and units are rows like
/// any other, inside each seat's shares of the world totals. Everything is
/// checked before the first row is written, so a refused layout leaves the
/// world as it was.
///
/// # Errors
///
/// [`LayoutRefused`]'s world refusals: a seat this match has not got, a
/// column with no ground to stand on, a share that cannot hold it, a
/// settings row it cannot take ([`check_layout_settings`]), a machine or a
/// rote it cannot take ([`check_layout_machines`]), and a licence it cannot
/// grant ([`check_layout_licences`]).
pub(crate) fn place(
    mut view: Placement<'_>,
    layout: &Layout,
    settings: &[LayoutSettings],
    machines: &LayoutMachines,
) -> Result<(), LayoutRefused> {
    check_layout_settings(&view, layout, settings)?;
    let seats = view.seat_count();
    let beacon_share = view.beacon_share();
    let no_room = |what: &'static str| LayoutRefused::NoRoom { what };
    if layout.beacons.iter().any(|beacon| {
        beacon
            .units
            .iter()
            .any(|(kind, _)| *kind == UnitKind::Commander)
    }) {
        return Err(LayoutRefused::Commander);
    }
    let mut sites: Vec<[Fx; 3]> = Vec::with_capacity(layout.beacons.len());
    for (index, beacon) in layout.beacons.iter().enumerate() {
        if u32::from(beacon.seat.raw()) >= seats {
            return Err(LayoutRefused::NoSuchSeat { seat: beacon.seat });
        }
        let [x, y] = beacon.column;
        let site = view.standing(x, y).ok_or(LayoutRefused::OffTheMap {
            column: beacon.column,
        })?;
        sites.push(site);
        // This seat's beacons and units in the layout up to and including
        // this one, on top of what it holds already.
        let of_seat = || {
            layout
                .beacons
                .iter()
                .take(index.saturating_add(1))
                .filter(|other| other.seat == beacon.seat)
        };
        let placed = u32::try_from(of_seat().count())
            .ok()
            .and_then(|count| {
                view.beacons()
                    .count_of(beacon.seat)
                    .checked_sub(1)
                    .and_then(|held| held.checked_add(count))
            })
            .ok_or(no_room("beacon"))?;
        if placed > beacon_share {
            return Err(no_room("beacon"));
        }
        let mut units: u32 = view.units_held_by(beacon.seat);
        for other in of_seat() {
            for (_, count) in &other.units {
                units = units.checked_add(*count).ok_or(no_room("unit"))?;
            }
        }
        if units > view.unit_room_of(beacon.seat) {
            return Err(no_room("unit"));
        }
    }
    let beacons = u32::try_from(layout.beacons.len())
        .ok()
        .and_then(|count| view.beacons().len().checked_add(count))
        .ok_or(no_room("beacon"))?;
    if beacons > view.beacon_limit() {
        return Err(no_room("beacon"));
    }
    let cores = cores_of(&view);
    let raised = check_layout_machines(&view, layout, machines, &cores)?;
    check_layout_licences(seats, machines)?;
    let mut ids: Vec<BeaconId> = Vec::with_capacity(layout.beacons.len());
    for (index, (beacon, site)) in layout.beacons.iter().zip(sites).enumerate() {
        let id = view
            .place_beacon(beacon.seat, site, beacon.mandate)
            .map_err(|_| no_room("beacon"))?;
        ids.push(id);
        if let Some(row) = settings.iter().find(|row| row.beacon == index) {
            let LayoutMandateSettings::Attack(attack) = row.settings;
            if !view.set_attack(id, attack) {
                return Err(LayoutRefused::WrongWrit { index });
            }
        }
        for (kind, count) in &beacon.units {
            for _ in 0..*count {
                view.fabricate(beacon.seat, id, *kind)
                    .ok_or(no_room("unit"))?;
            }
        }
    }
    place_machines(&mut view, layout, &ids, &cores, raised, machines)
}

/// Raise the layout's machines, install its rotes and grant its licences,
/// every one checked against the world and the layout before the first row
/// was written ([`check_layout_machines`], [`check_layout_licences`]).
///
/// # Errors
///
/// [`LayoutRefused::Structure`], [`LayoutRefused::Rote`] and
/// [`LayoutRefused::Licence`], each a check that missed a case.
fn place_machines(
    view: &mut Placement<'_>,
    layout: &Layout,
    ids: &[BeaconId],
    cores: &[(SeatId, BeaconId)],
    raised: Vec<[Fx; 3]>,
    machines: &LayoutMachines,
) -> Result<(), LayoutRefused> {
    // The machines, every one checked above against the world and the
    // layout, so neither can refuse here: a refusal would be a check that
    // missed a case, said as the machine's own refusal.
    for (index, (structure, site)) in machines.structures.iter().zip(raised).enumerate() {
        let refused = |why| LayoutRefused::Structure { index, why };
        let (seat, home) = resolve(layout, ids, cores, structure.home)
            .ok_or(refused(LayoutMachine::NoSuchHome))?;
        view.raise_structure(seat, home, structure.kind, site, structure.facing)
            .ok_or(refused(LayoutMachine::NoRoom))?;
    }
    for (index, rote) in machines.rotes.iter().enumerate() {
        let refused = |why| LayoutRefused::Rote { index, why };
        let (_, beacon) =
            resolve(layout, ids, cores, rote.at).ok_or(refused(LayoutMachine::NoSuchRoteBeacon))?;
        view.install_rote(beacon, rote.machine, &rote.cards)
            .map_err(|refusal| {
                refused(match refusal {
                    crate::rote::RoteRefusal::CardCount => LayoutMachine::CardCount,
                    crate::rote::RoteRefusal::NoRoom => LayoutMachine::RoteRoom,
                    crate::rote::RoteRefusal::CheckOffTheGun => LayoutMachine::CheckOffTheGun,
                    crate::rote::RoteRefusal::MisusesAMark => LayoutMachine::MisusesAMark,
                    crate::rote::RoteRefusal::ActsOnAStructure => LayoutMachine::ActsOnAStructure,
                })
            })?;
    }
    grant_licences(view, machines)
}

/// Grant every licence of `machines`, each checked by
/// [`check_layout_licences`] before anything was placed: new to its seat, so
/// none can refuse here, and a refusal would be a check that missed a case,
/// said as the licence's own refusal.
///
/// # Errors
///
/// [`LayoutRefused::Licence`].
fn grant_licences(
    view: &mut Placement<'_>,
    machines: &LayoutMachines,
) -> Result<(), LayoutRefused> {
    for (index, grant) in machines.licences.iter().enumerate() {
        if !view.grant_licence(grant.seat, grant.licence) {
            return Err(LayoutRefused::Licence {
                index,
                why: LayoutLicenceRefused::Twice,
            });
        }
    }
    Ok(())
}

/// Check every licence of `machines` against a match of `seats` seats before
/// anything is placed: a seat it has, a licence this build awards
/// ([`crate::licence::AWARDED`], the rows the licence table has room for),
/// and none granted twice. A lobby world holds no licence
/// ([`crate::world::World::is_laid_out`] reads the licence table, so a world
/// that holds one is refused as not in the lobby before this runs), so a
/// licence new to the list is new to its seat.
///
/// # Errors
///
/// [`LayoutRefused::Licence`].
fn check_layout_licences(seats: u32, machines: &LayoutMachines) -> Result<(), LayoutRefused> {
    for (index, grant) in machines.licences.iter().enumerate() {
        let refused = |why| LayoutRefused::Licence { index, why };
        if u32::from(grant.seat.raw()) >= seats {
            return Err(refused(LayoutLicenceRefused::NoSuchSeat));
        }
        if !crate::licence::AWARDED.contains(&grant.licence) {
            return Err(refused(LayoutLicenceRefused::NotAwarded));
        }
        if machines
            .licences
            .iter()
            .take(index)
            .any(|other| other == grant)
        {
            return Err(refused(LayoutLicenceRefused::Twice));
        }
    }
    Ok(())
}

/// Each seat's core, by seat, as the grid names it
/// ([`crate::power::core_of`]: the seat's lowest beacon id).
fn cores_of(view: &Placement<'_>) -> Vec<(SeatId, BeaconId)> {
    let mut cores: Vec<(SeatId, BeaconId)> = Vec::new();
    for owner in view.beacons().seats() {
        let seat = SeatId::new(*owner);
        if cores.iter().any(|(held, _)| *held == seat) {
            continue;
        }
        if let Some(core) = view.core_of(seat) {
            cores.push((seat, core));
        }
    }
    cores
}

/// The seat and the beacon a [`LayoutHome`] names: a layout beacon once it is
/// placed (`ids`, in the layout's order), or a seat's core.
fn resolve(
    layout: &Layout,
    ids: &[BeaconId],
    cores: &[(SeatId, BeaconId)],
    home: LayoutHome,
) -> Option<(SeatId, BeaconId)> {
    match home {
        LayoutHome::Laid(index) => Some((layout.beacons.get(index)?.seat, *ids.get(index)?)),
        LayoutHome::Core(seat) => cores.iter().find(|(held, _)| *held == seat).copied(),
    }
}

/// The seat a [`LayoutHome`] names, before the layout is placed.
fn seat_of(layout: &Layout, cores: &[(SeatId, BeaconId)], home: LayoutHome) -> Option<SeatId> {
    match home {
        LayoutHome::Laid(index) => Some(layout.beacons.get(index)?.seat),
        LayoutHome::Core(seat) => cores
            .iter()
            .find(|(held, _)| *held == seat)
            .map(|(seat, _)| *seat),
    }
}

/// Every machine and rote of a layout checked against the layout and this
/// world, before anything is placed, answering where each structure stands.
/// A structure stands on a column no building of the world's (a live beacon
/// or structure of any seat's) and no beacon or earlier structure of the
/// layout's stands on, one building to a column (decisions-log items 246 and
/// 247), inside its home's seat's share of the world's structures, which the
/// layout's structures are counted against together. A rote is one per beacon
/// and kind, of a kind that runs one, of one to
/// [`crate::rote::MAX_ROTE_CARDS`] cards, and the rote table's room holds them
/// all.
///
/// # Errors
///
/// [`LayoutRefused::Structure`] and [`LayoutRefused::Rote`].
fn check_layout_machines(
    view: &Placement<'_>,
    layout: &Layout,
    machines: &LayoutMachines,
    cores: &[(SeatId, BeaconId)],
) -> Result<Vec<[Fx; 3]>, LayoutRefused> {
    let mut sites: Vec<[Fx; 3]> = Vec::with_capacity(machines.structures.len());
    let structure_share = view.structure_share();
    for (index, structure) in machines.structures.iter().enumerate() {
        let refused = |why| LayoutRefused::Structure { index, why };
        let seat =
            seat_of(layout, cores, structure.home).ok_or(refused(LayoutMachine::NoSuchHome))?;
        if structure.kind == StructureKind::Wall {
            return Err(refused(LayoutMachine::Wall));
        }
        // One Spire to a beacon, as play's Build refuses a second
        // (`StepFailure::SpirePresent`): one the world holds, or an earlier
        // row's.
        if structure.kind == StructureKind::ResonanceSpire {
            let held = match structure.home {
                LayoutHome::Laid(_) => false,
                LayoutHome::Core(seat) => cores
                    .iter()
                    .find(|(core_seat, _)| *core_seat == seat)
                    .is_some_and(|(_, core)| view.spire_on(*core)),
            };
            let earlier = machines.structures.iter().take(index).any(|other| {
                other.kind == StructureKind::ResonanceSpire && other.home == structure.home
            });
            if held || earlier {
                return Err(refused(LayoutMachine::SpireTwice));
            }
        }
        let [x, y] = structure.column;
        let site = view
            .standing(x, y)
            .ok_or(refused(LayoutMachine::OffTheMap))?;
        let taken = view.building_on(x, y)
            || layout
                .beacons
                .iter()
                .any(|beacon| beacon.column == structure.column)
            || machines
                .structures
                .iter()
                .take(index)
                .any(|other| other.column == structure.column);
        if taken {
            return Err(refused(LayoutMachine::ColumnTaken));
        }
        let of_seat = machines
            .structures
            .iter()
            .take(index.saturating_add(1))
            .filter(|other| seat_of(layout, cores, other.home) == Some(seat))
            .count();
        let held = u32::try_from(of_seat)
            .ok()
            .and_then(|count| view.structures_held_by(seat).checked_add(count))
            .ok_or(refused(LayoutMachine::NoRoom))?;
        if held > structure_share {
            return Err(refused(LayoutMachine::NoRoom));
        }
        sites.push(site);
    }
    check_layout_rotes(view, layout, machines, cores)?;
    Ok(sites)
}

/// Every rote of a layout's machines checked against the layout and this
/// world, before anything is placed ([`check_layout_machines`]' second half).
///
/// # Errors
///
/// [`LayoutRefused::Rote`].
fn check_layout_rotes(
    view: &Placement<'_>,
    layout: &Layout,
    machines: &LayoutMachines,
    cores: &[(SeatId, BeaconId)],
) -> Result<(), LayoutRefused> {
    // The rote table after every install: what it holds, less what each
    // install replaces (a core may hold a rote already; a layout beacon is
    // new and holds none), plus what each installs.
    let mut adding: usize = 0;
    let mut freeing: usize = 0;
    for (index, rote) in machines.rotes.iter().enumerate() {
        let refused = |why| LayoutRefused::Rote { index, why };
        if seat_of(layout, cores, rote.at).is_none() {
            return Err(refused(LayoutMachine::NoSuchRoteBeacon));
        }
        if rote.cards.is_empty() || rote.cards.len() > crate::rote::MAX_ROTE_CARDS {
            return Err(refused(LayoutMachine::CardCount));
        }
        // The check `World::install_rote` makes, made here before anything
        // is placed, so an install never refuses after the beacons are.
        let unfit = rote.cards.iter().any(|card| match card.act {
            crate::rote::Act::Fire(shot) => !shot.fits(rote.machine, view.rules()),
            crate::rote::Act::HoldFire | crate::rote::Act::Mark => false,
        });
        if unfit {
            return Err(refused(LayoutMachine::CheckOffTheGun));
        }
        if rote.cards.iter().any(|card| card.misuses_a_mark()) {
            return Err(refused(LayoutMachine::MisusesAMark));
        }
        if rote.cards.iter().any(|card| card.acts_on_a_structure()) {
            return Err(refused(LayoutMachine::ActsOnAStructure));
        }
        if machines
            .rotes
            .iter()
            .take(index)
            .any(|other| other.at == rote.at && other.machine == rote.machine)
        {
            return Err(refused(LayoutMachine::RoteTwice));
        }
        let freed = match rote.at {
            LayoutHome::Laid(_) => 0,
            LayoutHome::Core(seat) => {
                let (_, core) = cores
                    .iter()
                    .find(|(held, _)| *held == seat)
                    .ok_or(refused(LayoutMachine::NoSuchRoteBeacon))?;
                view.rote_cards_at(*core, rote.machine)
            }
        };
        adding = adding
            .checked_add(rote.cards.len())
            .ok_or(refused(LayoutMachine::RoteRoom))?;
        freeing = freeing
            .checked_add(freed)
            .ok_or(refused(LayoutMachine::RoteRoom))?;
        let after = view
            .rotes_held()
            .checked_sub(freeing)
            .and_then(|kept| kept.checked_add(adding))
            .ok_or(refused(LayoutMachine::RoteRoom))?;
        // Defensive: the room is a rote of the most cards for every beacon
        // the world may hold, and only one rote a beacon and kind is
        // installed, so no layout reaches it today.
        if after > view.rote_room() {
            return Err(refused(LayoutMachine::RoteRoom));
        }
    }
    Ok(())
}

/// Every settings row of a layout checked against the layout and this
/// world, before anything is placed. The target a row names is a beacon the
/// world already holds, a core for a lobby layout: another row's beacon has
/// no id until it is placed.
///
/// # Errors
///
/// [`LayoutRefused::NoSuchLayoutBeacon`], [`LayoutRefused::SettingsTwice`],
/// [`LayoutRefused::WrongWrit`] and [`LayoutRefused::BadSetting`].
fn check_layout_settings(
    view: &Placement<'_>,
    layout: &Layout,
    settings: &[LayoutSettings],
) -> Result<(), LayoutRefused> {
    for (at, row) in settings.iter().enumerate() {
        let index = row.beacon;
        let beacon = layout
            .beacons
            .get(index)
            .ok_or(LayoutRefused::NoSuchLayoutBeacon { index })?;
        if settings.iter().take(at).any(|other| other.beacon == index) {
            return Err(LayoutRefused::SettingsTwice { index });
        }
        let LayoutMandateSettings::Attack(attack) = row.settings;
        if beacon.mandate != MandateKind::Attack {
            return Err(LayoutRefused::WrongWrit { index });
        }
        check_layout_attack(view, beacon.seat, attack)
            .map_err(|setting| LayoutRefused::BadSetting { index, setting })?;
    }
    Ok(())
}

/// What the compile refuses of a playbook's Attack row
/// (`compile_attack_settings`), asked of a layout's, with its target read
/// against this world. A playbook's empty Attack arm is legal, and a
/// layout's is not: a row exists to make a force raid, so one with no target
/// or no launch condition is refused.
fn check_layout_attack(
    view: &Placement<'_>,
    seat: SeatId,
    attack: crate::attack::AttackSettings,
) -> Result<(), LayoutSetting> {
    use crate::attack::Aim;
    let last = view.rules().map_last_voxel();
    let on_the_map = |at: [i16; 3]| {
        at.iter()
            .zip(last)
            .all(|(axis, limit)| (0..=limit).contains(axis))
    };
    let seats = view.seat_count();
    let aimed = match attack.aim {
        Aim::Unset => false,
        Aim::Commander(None) | Aim::NearestKnownBeacon => true,
        Aim::Commander(Some(target)) => target != seat.raw() && u32::from(target) < seats,
        Aim::Voxel(at) => on_the_map(at),
        Aim::Beacon(target) => view.beacons().row_of(target).is_ok_and(|row| {
            let index = row.index();
            let enemy = view
                .beacons()
                .seats()
                .get(index)
                .is_some_and(|owner| *owner != seat.raw());
            let alive = view
                .beacons()
                .hit_points()
                .get(index)
                .is_some_and(|hp| hp.is_alive());
            enemy && alive
        }),
    };
    if !aimed {
        return Err(LayoutSetting::Aim);
    }
    if attack.force_size.is_none() && attack.launch_ms.is_none() {
        return Err(LayoutSetting::Launch);
    }
    if attack.staging.is_some_and(|at| !on_the_map(at)) {
        return Err(LayoutSetting::Staging);
    }
    if attack.launch_ms.is_some_and(|ms| ms < 0) {
        return Err(LayoutSetting::LaunchMs);
    }
    if attack
        .retreat_pct
        .is_some_and(|pct| !(1..=100).contains(&pct))
    {
        return Err(LayoutSetting::RetreatPct);
    }
    if attack.retreat_ms.is_some_and(|ms| ms < 0) {
        return Err(LayoutSetting::RetreatMs);
    }
    Ok(())
}
