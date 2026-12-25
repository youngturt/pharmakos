// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The layout's standing machines (S4's plan, step 2: G3′-real's alarm "with
//! Sentries standing"): a layout raises finished structures beside its
//! beacons, each facing as asked, and installs rotes at them, in the shape the
//! walled harness builds its load; an empty list places the world the layout
//! always did; a machine or a rote the world cannot take is refused with its
//! typed reason and places nothing.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules — not an integration test's helper functions. A panic is this file's failure report."
)]

use pharmakos_proto::gp::v1::Licence;
use pharmakos_sim::rote::{Act, Card, MAX_ROTE_CARDS, Reading};
use pharmakos_sim::runner::{
    Layout, LayoutBeacon, LayoutHome, LayoutLicence, LayoutLicenceRefused, LayoutMachine,
    LayoutMachines, LayoutRefused, LayoutRote, LayoutStructure,
};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::tables::{BeaconId, QuarterTurns, SeatId, StructureKind, UnitKind};
use pharmakos_sim::{MatchSettings, RulesTable, Runner, World, WorldConfig, default_rules_path};
use std::path::PathBuf;

/// The golden seed, as the gate's load plays it (S2's plan, decision 2).
const SEED: u64 = 0x0000_0000_CA5C_ADED;

/// The gate's seats.
const SEATS: u32 = 3;

/// A seat's share of the world's 120 structure rows at three seats.
const STRUCTURE_SHARE: usize = 40;

fn rules() -> RulesTable {
    let path = default_rules_path().unwrap_or_else(|| PathBuf::from("rules/rules.v1.json"));
    RulesTable::load(&path).unwrap_or_else(|error| panic!("loading the rules table: {error}"))
}

fn runner() -> Runner {
    Runner::new(
        World::new(&WorldConfig {
            match_seed: SEED,
            seats: SEATS,
            rules: rules(),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![600_000],
                round_limit: 1,
                first_round: None,
            },
        })
        .expect("the golden seed makes a world"),
    )
    .unwrap_or_else(|error| panic!("{error}"))
}

/// `seat`'s core's column.
fn core(world: &World, seat: u8) -> [i32; 2] {
    let beacons = world.beacons();
    let row = beacons
        .seats()
        .iter()
        .position(|owner| *owner == seat)
        .expect("a core");
    let at = beacons.positions()[row];
    [at[0].floor_voxels(), at[1].floor_voxels()]
}

/// One Build beacon of seat 0's, eight voxels east of its core, with its
/// drones, as the gate's layout stands one.
fn layout(world: &World) -> Layout {
    let [x, y] = core(world, 0);
    Layout {
        beacons: vec![LayoutBeacon {
            seat: SeatId::new(0),
            column: [x + 8, y],
            mandate: MandateKind::Build,
            units: vec![(UnitKind::BuildDrone, 3)],
        }],
    }
}

/// A Sentry of the layout's beacon `dx`, `dy` voxels from it.
fn sentry(layout: &Layout, dx: i32, dy: i32, facing: u32) -> LayoutStructure {
    let [x, y] = layout.beacons[0].column;
    LayoutStructure {
        home: LayoutHome::Laid(0),
        kind: StructureKind::Sentry,
        column: [x + dx, y + dy],
        facing: QuarterTurns::new(facing).expect("a facing"),
    }
}

/// Machines that raise `structures` and install and grant nothing.
fn raising(structures: Vec<LayoutStructure>) -> LayoutMachines {
    LayoutMachines {
        structures,
        ..LayoutMachines::default()
    }
}

/// A full rote of the basic card, at the layout's beacon.
fn rote(cards: usize) -> LayoutRote {
    LayoutRote {
        at: LayoutHome::Laid(0),
        machine: pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry),
        cards: vec![
            Card {
                when: Reading::MotionInArc,
                act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
            };
            cards
        ],
    }
}

/// The layout's beacon, once placed: the one beacon of seat 0's that is not
/// its core.
fn placed_beacon(world: &World) -> BeaconId {
    let beacons = world.beacons();
    let rows: Vec<usize> = beacons
        .seats()
        .iter()
        .enumerate()
        .filter(|(_, owner)| **owner == 0)
        .map(|(row, _)| row)
        .collect();
    assert_eq!(rows.len(), 2, "the core and the layout's beacon");
    BeaconId::new(beacons.ids()[rows[1]])
}

/// The world's state, for "placed nothing": its hash and its table lengths.
fn state(runner: &Runner) -> (u64, usize, u32, usize) {
    let world = runner.world();
    (
        world.state_hash(),
        world.structures().ids().len(),
        world.beacons().len(),
        world.rotes().rows().len(),
    )
}

#[test]
fn the_machines_stand_finished_facing_as_asked_with_their_rote() {
    let mut runner = runner();
    let layout = layout(runner.world());
    let machines = LayoutMachines {
        licences: vec![],
        structures: vec![sentry(&layout, 2, 0, 1), sentry(&layout, 0, 2, 2)],
        rotes: vec![rote(MAX_ROTE_CARDS)],
    };
    let before = runner.world().structures().ids().len();
    runner
        .seed_layout_with_machines(&layout, &[], &machines)
        .unwrap_or_else(|refused| panic!("{refused}"));
    let world = runner.world();
    let home = placed_beacon(world);
    let structures = world.structures();
    assert_eq!(structures.ids().len(), before + 2);
    for (index, (column, facing)) in [([2, 0], 1_u8), ([0, 2], 2)].into_iter().enumerate() {
        let row = before + index;
        let [x, y] = layout.beacons[0].column;
        let at = structures.positions()[row];
        assert_eq!(
            [at[0].floor_voxels(), at[1].floor_voxels()],
            [x + column[0], y + column[1]],
            "Sentry {index} stands on its column"
        );
        assert_eq!(structures.kinds()[row], StructureKind::Sentry.id());
        assert_eq!(structures.seats()[row], 0, "the home's seat owns it");
        assert_eq!(
            structures.homes()[row],
            home,
            "homed to the layout's beacon"
        );
        assert_eq!(structures.rotations()[row], facing, "facing as asked");
        assert!(!structures.building()[row], "raised finished");
        assert!(structures.hit_points()[row].is_alive());
    }
    assert_eq!(
        world
            .rotes()
            .installed(
                home,
                pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry)
            )
            .count(),
        MAX_ROTE_CARDS,
        "the rote is installed at the beacon"
    );
}

/// A machine homed to a seat's core, and a rote installed there, the load's
/// own shape: the core is the beacon a seat keeps lit last.
#[test]
fn a_machine_and_a_rote_go_home_to_a_seats_core() {
    let mut seeded = runner();
    let layout = layout(seeded.world());
    let [x, y] = core(seeded.world(), 1);
    let core_id = {
        let beacons = seeded.world().beacons();
        let row = beacons
            .seats()
            .iter()
            .position(|owner| *owner == 1)
            .expect("seat 1's core");
        BeaconId::new(beacons.ids()[row])
    };
    let machines = LayoutMachines {
        licences: vec![],
        structures: vec![LayoutStructure {
            home: LayoutHome::Core(SeatId::new(1)),
            kind: StructureKind::Sentry,
            column: [x + 3, y],
            facing: QuarterTurns::new(1).expect("east"),
        }],
        rotes: vec![LayoutRote {
            at: LayoutHome::Core(SeatId::new(1)),
            ..rote(3)
        }],
    };
    let before = seeded.world().structures().ids().len();
    seeded
        .seed_layout_with_machines(&layout, &[], &machines)
        .unwrap_or_else(|refused| panic!("{refused}"));
    let structures = seeded.world().structures();
    assert_eq!(structures.seats()[before], 1, "the core's seat owns it");
    assert_eq!(structures.homes()[before], core_id, "homed to the core");
    assert_eq!(
        seeded
            .world()
            .rotes()
            .installed(
                core_id,
                pharmakos_sim::rote::Machine::Structure(StructureKind::Sentry)
            )
            .count(),
        3
    );
    // A core of a seat this match has not got is no home.
    let mut other = runner();
    for (machines, refusal) in [
        (
            raising(vec![LayoutStructure {
                home: LayoutHome::Core(SeatId::new(5)),
                ..machines.structures[0]
            }]),
            LayoutRefused::Structure {
                index: 0,
                why: LayoutMachine::NoSuchHome,
            },
        ),
        (
            LayoutMachines {
                licences: vec![],
                structures: vec![],
                rotes: vec![LayoutRote {
                    at: LayoutHome::Core(SeatId::new(5)),
                    ..rote(1)
                }],
            },
            LayoutRefused::Rote {
                index: 0,
                why: LayoutMachine::NoSuchRoteBeacon,
            },
        ),
    ] {
        assert_eq!(
            other.seed_layout_with_machines(&layout, &[], &machines),
            Err(refusal)
        );
    }
}

/// A layout of machines alone, homed to a core, places no beacon and no unit,
/// and still leaves the world laid out: a second layout is refused.
#[test]
fn a_layout_of_machines_alone_is_placed_once() {
    let mut lobby = runner();
    let [x, y] = core(lobby.world(), 0);
    let machines = raising(vec![LayoutStructure {
        home: LayoutHome::Core(SeatId::new(0)),
        kind: StructureKind::Sentry,
        column: [x + 3, y],
        facing: QuarterTurns::new(0).expect("north"),
    }]);
    let empty = Layout::default();
    assert!(!lobby.world().is_laid_out());
    lobby
        .seed_layout_with_machines(&empty, &[], &machines)
        .unwrap_or_else(|refused| panic!("{refused}"));
    assert!(lobby.world().is_laid_out());
    assert_eq!(
        lobby.seed_layout_with_machines(&empty, &[], &machines),
        Err(LayoutRefused::NotInTheLobby)
    );
}

/// A layout of licences alone is a layout: placed once, and refused as not
/// in the lobby after, so no second grant can meet a licence the seat holds
/// (decisions-log item 334).
#[test]
fn a_layout_of_licences_alone_is_placed_once() {
    let mut lobby = runner();
    let machines = LayoutMachines {
        licences: vec![grant(0, Licence::Arming)],
        ..LayoutMachines::default()
    };
    let empty = Layout::default();
    assert!(!lobby.world().is_laid_out());
    lobby
        .seed_layout_with_machines(&empty, &[], &machines)
        .unwrap_or_else(|refused| panic!("{refused}"));
    assert!(lobby.world().is_laid_out());
    let again = LayoutMachines {
        licences: vec![grant(0, Licence::ClearLine), grant(0, Licence::Arming)],
        ..LayoutMachines::default()
    };
    let before = state(&lobby);
    assert_eq!(
        lobby.seed_layout_with_machines(&empty, &[], &again),
        Err(LayoutRefused::NotInTheLobby)
    );
    assert_eq!(state(&lobby), before, "nothing is granted the second time");
}

#[test]
fn an_empty_list_places_the_world_the_layout_always_did() {
    let mut plain = runner();
    let mut with = runner();
    let layout = layout(plain.world());
    plain
        .seed_layout_with_settings(&layout, &[])
        .unwrap_or_else(|refused| panic!("{refused}"));
    with.seed_layout_with_machines(&layout, &[], &LayoutMachines::default())
        .unwrap_or_else(|refused| panic!("{refused}"));
    assert_eq!(state(&plain), state(&with));
}

/// Every refusal the layout's machines can meet, each with the machines that
/// meet it: `world` is the lobby before anything is placed.
fn refusal_cases(
    world: &Runner,
    layout: &Layout,
) -> Vec<(&'static str, LayoutMachines, LayoutRefused)> {
    let [cx, cy] = core(world.world(), 0);
    let [bx, by] = layout.beacons[0].column;
    let structure = |edit: &dyn Fn(&mut LayoutStructure)| {
        let mut one = sentry(layout, 2, 0, 0);
        edit(&mut one);
        raising(vec![one])
    };
    let crowd: Vec<LayoutStructure> = (-4..=4)
        .flat_map(|dy| (-4..=4).map(move |dx| (dx, dy)))
        .filter(|(dx, dy)| (*dx, *dy) != (0, 0))
        .map(|(dx, dy)| sentry(layout, dx, dy, 0))
        .take(STRUCTURE_SHARE + 1)
        .collect();
    vec![
        (
            "a home the layout has not got",
            structure(&|one| one.home = LayoutHome::Laid(1)),
            LayoutRefused::Structure {
                index: 0,
                why: LayoutMachine::NoSuchHome,
            },
        ),
        (
            "a wall",
            structure(&|one| one.kind = StructureKind::Wall),
            LayoutRefused::Structure {
                index: 0,
                why: LayoutMachine::Wall,
            },
        ),
        (
            "a column off the map",
            structure(&|one| one.column = [-5, -5]),
            LayoutRefused::Structure {
                index: 0,
                why: LayoutMachine::OffTheMap,
            },
        ),
        (
            "the core's column",
            structure(&|one| one.column = [cx, cy]),
            LayoutRefused::Structure {
                index: 0,
                why: LayoutMachine::ColumnTaken,
            },
        ),
        (
            "the layout beacon's column",
            structure(&|one| one.column = [bx, by]),
            LayoutRefused::Structure {
                index: 0,
                why: LayoutMachine::ColumnTaken,
            },
        ),
        (
            "an earlier machine's column",
            raising(vec![sentry(layout, 2, 0, 0), sentry(layout, 2, 0, 1)]),
            LayoutRefused::Structure {
                index: 1,
                why: LayoutMachine::ColumnTaken,
            },
        ),
        (
            "a seat's share of the structures overrun",
            raising(crowd),
            LayoutRefused::Structure {
                index: STRUCTURE_SHARE - runner_structures_of_seat_0(world),
                why: LayoutMachine::NoRoom,
            },
        ),
        (
            "a second Spire at one home",
            raising(vec![
                LayoutStructure {
                    kind: StructureKind::ResonanceSpire,
                    ..sentry(layout, 2, 0, 0)
                },
                LayoutStructure {
                    kind: StructureKind::ResonanceSpire,
                    ..sentry(layout, 0, 2, 0)
                },
            ]),
            LayoutRefused::Structure {
                index: 1,
                why: LayoutMachine::SpireTwice,
            },
        ),
    ]
}

/// Every refusal a layout's rotes can meet, each with the machines that meet
/// it.
fn rote_refusal_cases() -> Vec<(&'static str, LayoutMachines, LayoutRefused)> {
    vec![
        (
            "a rote at a beacon the layout has not got",
            LayoutMachines {
                licences: vec![],
                structures: vec![],
                rotes: vec![LayoutRote {
                    at: LayoutHome::Laid(1),
                    ..rote(1)
                }],
            },
            LayoutRefused::Rote {
                index: 0,
                why: LayoutMachine::NoSuchRoteBeacon,
            },
        ),
        (
            "a rote of no card",
            LayoutMachines {
                licences: vec![],
                structures: vec![],
                rotes: vec![rote(0)],
            },
            LayoutRefused::Rote {
                index: 0,
                why: LayoutMachine::CardCount,
            },
        ),
        (
            "a rote past the most cards",
            LayoutMachines {
                licences: vec![],
                structures: vec![],
                rotes: vec![rote(MAX_ROTE_CARDS + 1)],
            },
            LayoutRefused::Rote {
                index: 0,
                why: LayoutMachine::CardCount,
            },
        ),
        (
            "two rotes for one beacon and kind",
            LayoutMachines {
                licences: vec![],
                structures: vec![],
                rotes: vec![rote(1), rote(2)],
            },
            LayoutRefused::Rote {
                index: 1,
                why: LayoutMachine::RoteTwice,
            },
        ),
        (
            "a Sentry's shot held to a clear blast, which its gun does not fit",
            LayoutMachines {
                licences: vec![],
                structures: vec![],
                rotes: vec![LayoutRote {
                    cards: vec![Card {
                        when: Reading::MotionInArc,
                        act: Act::Fire(pharmakos_sim::rote::Shot {
                            check: pharmakos_sim::rote::Check::ClearBlast,
                            choose: pharmakos_sim::rote::Chooser::Nearest,
                        }),
                    }],
                    ..rote(1)
                }],
            },
            LayoutRefused::Rote {
                index: 0,
                why: LayoutMachine::CheckOffTheGun,
            },
        ),
    ]
}

/// The rotes refused for a card that acts on what its reading found as no card
/// may (`E0531`, `E0532`).
fn card_refusal_cases() -> Vec<(&'static str, LayoutMachines, LayoutRefused)> {
    vec![
        (
            "a card that marks what the network marked",
            LayoutMachines {
                licences: vec![],
                structures: vec![],
                rotes: vec![LayoutRote {
                    cards: vec![Card {
                        when: Reading::MarkedInRange,
                        act: Act::Mark,
                    }],
                    ..rote(1)
                }],
            },
            LayoutRefused::Rote {
                index: 0,
                why: LayoutMachine::MisusesAMark,
            },
        ),
        (
            "a card that fires on a structure in sight",
            LayoutMachines {
                licences: vec![],
                structures: vec![],
                rotes: vec![LayoutRote {
                    cards: vec![Card {
                        when: Reading::StructureInSight,
                        act: Act::Fire(pharmakos_sim::rote::Shot::RAW),
                    }],
                    ..rote(1)
                }],
            },
            LayoutRefused::Rote {
                index: 0,
                why: LayoutMachine::ActsOnAStructure,
            },
        ),
    ]
}

/// A licence row of `seat`'s.
fn grant(seat: u8, licence: Licence) -> LayoutLicence {
    LayoutLicence {
        seat: SeatId::new(seat),
        licence,
    }
}

/// The licences of the layout's machines the world refuses (decisions-log
/// item 334), each before anything is placed.
fn licence_refusal_cases() -> Vec<(&'static str, LayoutMachines, LayoutRefused)> {
    let only = |licences: Vec<LayoutLicence>| LayoutMachines {
        licences,
        ..LayoutMachines::default()
    };
    vec![
        (
            "a licence of a seat the match has not got",
            only(vec![grant(0, Licence::Arming), grant(5, Licence::Arming)]),
            LayoutRefused::Licence {
                index: 1,
                why: LayoutLicenceRefused::NoSuchSeat,
            },
        ),
        (
            "the unspecified licence",
            only(vec![grant(0, Licence::Unspecified)]),
            LayoutRefused::Licence {
                index: 0,
                why: LayoutLicenceRefused::NotAwarded,
            },
        ),
        (
            "one licence granted twice",
            only(vec![
                grant(0, Licence::ClearLine),
                grant(1, Licence::ClearLine),
                grant(0, Licence::ClearLine),
            ]),
            LayoutRefused::Licence {
                index: 2,
                why: LayoutLicenceRefused::Twice,
            },
        ),
    ]
}

/// A layout's licences are held from round 1, by the seats they name and no
/// other, and the alg lock reads them as it reads a Ledger's grant: a card
/// naming an alg the seat now holds may run at a Stake whose grade allows it
/// (decisions-log item 334, the G3′ alarm "with every gun on algs").
#[test]
fn a_layouts_licences_are_held_from_the_first_round() {
    use pharmakos_sim::holdfast::Grade;
    use pharmakos_sim::rote::{Algs, Check, Chooser, Locked, Machine, Shot, lock};
    let mut runner = runner();
    let layout = layout(runner.world());
    let before = runner.world().state_hash();
    let machines = LayoutMachines {
        licences: vec![
            grant(0, Licence::Arming),
            grant(0, Licence::ClearLine),
            grant(0, Licence::TargetChoice),
        ],
        ..LayoutMachines::default()
    };
    runner
        .seed_layout_with_machines(&layout, &[], &machines)
        .unwrap_or_else(|refused| panic!("{refused}"));
    let world = runner.world();
    let rows = world.licences().rows();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(
        rows.iter().all(|row| row.seat == 0 && row.round == 1),
        "{rows:?}"
    );
    assert!(world.licences().holds(SeatId::new(0), Licence::ClearLine));
    assert!(!world.licences().holds(SeatId::new(1), Licence::ClearLine));
    assert_ne!(
        world.state_hash(),
        before,
        "the licence table is hashed state"
    );
    let card = Card {
        when: Reading::StrangerInHolding,
        act: Act::Fire(Shot {
            check: Check::ClearLine,
            choose: Chooser::FurthestFromOwn,
        }),
    };
    let held = |seat: u8| Algs::of_licences(world.licences().held_by(SeatId::new(seat)));
    let sentry = Machine::Structure(StructureKind::Sentry);
    assert_eq!(lock(sentry, card, Grade::Vouched, held(0)), Ok(()));
    assert!(
        matches!(
            lock(sentry, card, Grade::Vouched, held(1)),
            Err(Locked::Alg(_))
        ),
        "seat 1 holds no alg"
    );
}

#[test]
fn a_machine_or_rote_the_world_cannot_take_is_refused_and_places_nothing() {
    let world = runner();
    let layout = layout(world.world());
    let mut cases = refusal_cases(&world, &layout);
    cases.extend(rote_refusal_cases());
    cases.extend(card_refusal_cases());
    cases.extend(licence_refusal_cases());
    for (what, machines, refusal) in cases {
        let mut runner = runner();
        let before = state(&runner);
        assert_eq!(
            runner.seed_layout_with_machines(&layout, &[], &machines),
            Err(refusal),
            "{what}"
        );
        assert_eq!(state(&runner), before, "{what}: nothing is placed");
        // The world still takes the layout once the machines are right.
        runner
            .seed_layout_with_machines(&layout, &[], &LayoutMachines::default())
            .unwrap_or_else(|refused| panic!("{what}: {refused}"));
    }
}

/// How many structures seat 0 holds before the layout.
fn runner_structures_of_seat_0(runner: &Runner) -> usize {
    let structures = runner.world().structures();
    structures
        .seats()
        .iter()
        .zip(structures.hit_points())
        .filter(|(owner, hp)| **owner == 0 && hp.is_alive())
        .count()
}
