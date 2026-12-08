// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What `get_vocabulary` says of the guns (M3's `gun2`; decisions-log item
//! 299 (12)): each library rote's `spares`, read through the schema's one
//! typed reader (`pharmakos_proto::vocabulary::spares`), and a gun with no
//! arc's `reach_voxels`, with `blast_voxels` on the one whose shell bursts,
//! from the rules table; and what the view tells of every gun (M3's `gun4`;
//! decisions-log item 307): the same reach and blast on each autocannon,
//! mortar and core a viewer is sent.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

mod support;

use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::host::Host;
use pharmakos_gateway::probation::Preset;
use pharmakos_gateway::surface::Surface;
use pharmakos_proto::gp::api::v1::GetVocabularyResponse;
use pharmakos_proto::gp::api::v1::view_entity::Grade;
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::world::WorldConfig;

use support::{
    FIRST_LULL_MS, SEED, call, canonical_answer, library_folder, result, rules, seat_token,
};

/// Seat 0's vocabulary in a two-seat match's opening Lull, typed.
fn vocabulary() -> GetVocabularyResponse {
    let seats = [SeatId::new(0), SeatId::new(1)];
    let mut surface = Surface::new(
        "m-gun-vocabulary",
        SEED,
        rules(),
        FogPolicy::fogged(),
        &seats,
    )
    .expect("a match id")
    .with_preset(Preset::Custom, Some(SeatId::new(0)));
    let host = Host::open(
        &WorldConfig {
            match_seed: SEED,
            seats: 2,
            rules: rules(),
            match_settings: MatchSettings {
                segment_lengths_ms: vec![1_000],
                round_limit: 3,
                first_round: None,
            },
        },
        Some(library_folder()),
    )
    .expect("a match");
    surface.attach(host).expect("attached");
    surface
        .set_phase_remaining_ms(pharmakos_sim::math::quantity::Ms::new(FIRST_LULL_MS))
        .expect("a countdown");
    surface.open_lull().expect("the opening Lull");
    let token = seat_token(&mut surface, 0);
    let words = result(
        &call(&mut surface, &token, "get_vocabulary", "{}"),
        "get_vocabulary",
    );
    pharmakos_proto::json::decode_json(&canonical_answer("gp.api.v1.GetVocabularyResponse", &words))
        .expect("the vocabulary decodes as the schema's")
}

/// Each shipped rote's `spares`, as the typed reader takes it: the basic
/// rote fires on the seat's own at every grade, and the kin and mark rotes
/// spare them at every grade.
#[test]
fn each_library_rote_says_the_grades_it_spares_at() {
    let words = vocabulary();
    let every = vec![Grade::Unkeyed, Grade::Vouched, Grade::Commissioned];
    let mut read = Vec::new();
    for rote in &words.rotes {
        let spares = pharmakos_proto::vocabulary::spares(rote)
            .unwrap_or_else(|fault| panic!("{}: {fault:?}", rote.name));
        read.push((rote.name.clone(), spares));
    }
    let of = |name: &str| {
        read.iter().find(|(listed, _)| listed == name).map_or_else(
            || panic!("{name} is listed: {read:?}"),
            |(_, spares)| spares.clone(),
        )
    };
    assert_eq!(of("sentry.basic"), Vec::new());
    assert_eq!(of("sentry.kin"), every);
    assert_eq!(of("sentry.mark"), every);
}

/// The autocannon's and the mortar's blueprints carry their reach, and the
/// mortar's its shell's blast, as the rules table writes them; the Sentry's
/// carries its arc's reach alone, and a blueprint that fires nothing none.
#[test]
fn a_gun_with_no_arc_says_its_reach_and_a_mortar_its_blast() {
    let words = vocabulary();
    let message = rules().message().clone();
    let structures = message.structures.as_ref().expect("the structures block");
    let weapon = |gun: Option<&pharmakos_proto::gp::v1::rules_table::StructureKind>| {
        gun.and_then(|gun| gun.weapon).expect("a weapon")
    };
    let autocannon = weapon(structures.autocannon.as_ref());
    let mortar = weapon(structures.mortar.as_ref());
    let blast = mortar
        .projectile
        .as_ref()
        .map(|shell| shell.splash_radius_voxels)
        .expect("a shell");
    let entry = |name: &str| {
        words
            .blueprints
            .iter()
            .find(|entry| entry.name == name)
            .unwrap_or_else(|| panic!("{name} is a blueprint"))
    };
    let reach = |name: &str| {
        let found = entry(name);
        (
            found.arc_reach_voxels,
            found.reach_voxels,
            found.blast_voxels,
        )
    };
    assert_eq!(
        reach("autocannon"),
        (None, Some(autocannon.range_voxels), None)
    );
    assert_eq!(
        reach("mortar"),
        (None, Some(mortar.range_voxels), Some(blast))
    );
    let sentry = reach("sentry");
    assert!(sentry.0.is_some(), "{sentry:?}");
    assert_eq!((sentry.1, sentry.2), (None, None));
    assert_eq!(reach("generator"), (None, None, None));
}

/// The three fields stand only where they mean something: `spares` on a
/// rote's entry, the reach and the blast on a blueprint's. Every other list
/// carries none of them.
#[test]
fn no_other_entry_carries_a_rotes_spares_or_a_guns_reach() {
    let words = vocabulary();
    let others = words
        .families
        .iter()
        .flat_map(|family| family.predicates.iter())
        .chain(&words.mandates)
        .chain(&words.steps)
        .chain(&words.queue_blueprints)
        .chain(&words.groups);
    for entry in others {
        assert_eq!(
            (&entry.spares, entry.reach_voxels, entry.blast_voxels),
            (&Vec::new(), None, None),
            "{}",
            entry.name
        );
    }
    for entry in &words.blueprints {
        assert!(entry.spares.is_empty(), "{}", entry.name);
    }
    for entry in &words.rotes {
        assert_eq!(
            (entry.reach_voxels, entry.blast_voxels),
            (None, None),
            "{}",
            entry.name
        );
    }
}

/// Every value an entity of `pages` writes under `key`, as a whole number,
/// by the entity's subtype, or by `core` for a beacon; `None` where it
/// writes none.
fn gun_fields(pages: &[pharmakos_proto::json::Json], key: &str) -> Vec<(String, Option<u32>)> {
    use pharmakos_proto::json::Json;
    let mut out = Vec::new();
    for page in pages {
        let Some(Json::Array(entities)) = page.get("entities") else {
            continue;
        };
        for entity in entities {
            let text = |field: &str| match entity.get(field) {
                Some(Json::String(text)) => text.clone(),
                _ => String::new(),
            };
            let name = if text("kind") == "beacon" {
                format!("core {}", text("owner"))
            } else {
                text("subtype")
            };
            let value = match entity.get(key) {
                Some(Json::Number(number)) => Some(number.parse::<u32>().expect("a whole number")),
                None => None,
                other => panic!("{key} on {name}: {other:?}"),
            };
            out.push((name, value));
        }
    }
    out.sort();
    out
}

/// Decisions-log item 307: the view tells each autocannon, mortar and core
/// its reach, and the mortar its shell's blast, as the rules table writes
/// them, the numbers the vocabulary's blueprints carry; a Sentry is told its
/// arc and no reach, and the generator, which fires nothing, neither.
#[test]
fn every_gun_on_the_view_says_its_reach_and_a_mortar_its_blast() {
    use pharmakos_sim::tables::StructureKind;
    let opening = support::hosted(2, 120_000, 3);
    let (core, [cx, cy, _]) = support::core_beacon(&opening, 0);
    let ground = |x: i32, y: i32| standing(&opening, x, y);
    let raised = [
        (StructureKind::Sentry, ground(cx - 6, cy + 3)),
        (StructureKind::Autocannon, ground(cx + 6, cy - 4)),
        (StructureKind::Mortar, ground(cx - 5, cy - 6)),
        (StructureKind::Generator, ground(cx + 5, cy + 6)),
    ];
    let mut surface = support::edited(120_000, |world| {
        for (kind, at) in raised {
            world
                .raise_structure(SeatId::new(0), core, kind, at)
                .expect("room for a structure");
        }
    });
    let token = seat_token(&mut surface, 0);
    let pages = support::view_pages(&mut surface, &token, "");

    let message = rules().message().clone();
    let structures = message.structures.as_ref().expect("the structures block");
    let range = |gun: Option<&pharmakos_proto::gp::v1::rules_table::StructureKind>| {
        gun.and_then(|gun| gun.weapon)
            .map(|weapon| weapon.range_voxels)
            .expect("a weapon")
    };
    let core_weapon = message
        .beacon
        .as_ref()
        .and_then(|beacon| beacon.core_weapon)
        .expect("the core's gun");
    let blast = structures
        .mortar
        .as_ref()
        .and_then(|mortar| mortar.weapon)
        .and_then(|weapon| weapon.projectile)
        .map(|shell| shell.splash_radius_voxels)
        .expect("the mortar's shell");
    let core_blast = core_weapon
        .projectile
        .map(|shell| shell.splash_radius_voxels);
    let mut reach = vec![
        (
            String::from("autocannon"),
            Some(range(structures.autocannon.as_ref())),
        ),
        (String::from("core seat.0"), Some(core_weapon.range_voxels)),
        (String::from("generator"), None),
        (
            String::from("mortar"),
            Some(range(structures.mortar.as_ref())),
        ),
        (String::from("sentry"), None),
    ];
    reach.sort();
    let mut blasts = vec![
        (String::from("autocannon"), None),
        (String::from("core seat.0"), core_blast),
        (String::from("generator"), None),
        (String::from("mortar"), Some(blast)),
        (String::from("sentry"), None),
    ];
    blasts.sort();
    let units = |pairs: Vec<(String, Option<u32>)>| -> Vec<(String, Option<u32>)> {
        pairs
            .into_iter()
            .filter(|(name, _)| reach.iter().any(|(gun, _)| gun == name))
            .collect()
    };
    assert_eq!(units(gun_fields(&pages, "reach_voxels")), reach);
    assert_eq!(units(gun_fields(&pages, "blast_voxels")), blasts);
    let arcs = units(gun_fields(&pages, "arc_reach_voxels"));
    assert!(
        arcs.iter()
            .all(|(name, arc)| arc.is_some() == (name == "sentry")),
        "only the Sentry is told an arc: {arcs:?}"
    );
}

/// The point standing on the top solid voxel of the column `(x, y)` of the
/// hosted world.
fn standing(surface: &Surface, x: i32, y: i32) -> [pharmakos_sim::math::fixed::Fx; 3] {
    let world = surface.host().expect("hosted").world();
    let top = (0..=255)
        .rev()
        .find(|z| {
            world
                .voxels()
                .get([x, y, *z])
                .is_some_and(|material| !material.is_air())
        })
        .expect("the column holds ground");
    [x, y, top + 1].map(|axis| {
        pharmakos_sim::math::fixed::Fx::from_voxels(i16::try_from(axis).expect("a coordinate"))
    })
}

/// Decisions-log item 307: a ruin fires on nothing and is told no reach, even
/// one that was a mortar; and a viewer that is not the gun's owner (here a
/// spectator with no fog) is told every gun's reach, the other seat's core's
/// among them, since the numbers are the rules table's.
#[test]
fn a_ruin_is_told_no_reach_and_a_viewer_not_the_owner_every_guns() {
    use pharmakos_proto::json::Json;
    use pharmakos_sim::math::quantity::Damage;
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::StructureKind;
    use pharmakos_sim::world::{DamageOrder, DamageTarget};
    let opening = support::hosted(2, 120_000, 3);
    let (core, [cx, cy, _]) = support::core_beacon(&opening, 0);
    let outpost_at = standing(&opening, cx + 10, cy - 8);
    let ruined_at = standing(&opening, cx + 12, cy - 6);
    let cannon_at = standing(&opening, cx - 5, cy - 6);
    let mut surface = support::edited(120_000, |world| {
        let outpost = world
            .place_beacon_directly(SeatId::new(0), outpost_at, MandateKind::Build, 1)
            .expect("room for a beacon");
        world
            .raise_structure(SeatId::new(0), outpost, StructureKind::Mortar, ruined_at)
            .expect("room for a mortar");
        world
            .raise_structure(SeatId::new(0), core, StructureKind::Autocannon, cannon_at)
            .expect("room for an autocannon");
    });
    // The outpost falls in the Push's first tick, and the mortar it raised is a ruin.
    let outpost = support::beacons_of(&surface, 0)
        .into_iter()
        .find(|beacon| *beacon != core)
        .expect("the outpost");
    surface
        .host_mut()
        .expect("a hosted match")
        .file_damage(DamageOrder {
            target: DamageTarget::Beacon(outpost),
            amount: Damage::new(i64::from(i32::MAX)).expect("a positive amount"),
            by: SeatId::new(1),
            source: None,
        })
        .expect("the hit is filed");
    assert!(surface.begin_push().expect("a Push"), "the Push begins");
    assert_eq!(support::step(&mut surface, 1), 1, "the tick runs");
    let entities = |pages: &[Json]| -> Vec<Json> {
        pages
            .iter()
            .filter_map(|page| match page.get("entities") {
                Some(Json::Array(entities)) => Some(entities.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    };
    let text = |entity: &Json, field: &str| match entity.get(field) {
        Some(Json::String(text)) => text.clone(),
        _ => String::new(),
    };
    let token = seat_token(&mut surface, 0);
    let own = entities(&support::view_pages(&mut surface, &token, ""));
    let ruins: Vec<&Json> = own
        .iter()
        .filter(|entity| text(entity, "kind") == "ruin")
        .collect();
    assert!(
        ruins.iter().any(|ruin| text(ruin, "subtype") == "mortar"),
        "the outpost's mortar is a ruin: {own:?}"
    );
    for ruin in ruins {
        assert!(
            ruin.get("reach_voxels").is_none() && ruin.get("blast_voxels").is_none(),
            "a ruin is told no reach: {ruin:?}"
        );
    }
    let spectator = support::spectator_token(&mut surface, true);
    let seen = entities(&support::view_pages(&mut surface, &spectator, ""));
    let reach_of = |kind: &str, subtype: &str, owner: &str| {
        seen.iter()
            .filter(|entity| {
                text(entity, "kind") == kind
                    && text(entity, "subtype") == subtype
                    && text(entity, "owner") == owner
            })
            .map(|entity| entity.get("reach_voxels").cloned())
            .collect::<Vec<_>>()
    };
    let cores_told = reach_of("beacon", "", "seat.1");
    assert!(
        !cores_told.is_empty() && cores_told.iter().all(Option::is_some),
        "the other seat's core is told its reach: {cores_told:?}"
    );
    let cannons_told = reach_of("structure", "autocannon", "seat.0");
    assert!(
        cannons_told.len() == 1 && cannons_told.iter().all(Option::is_some),
        "a spectator is told seat 0's autocannon's reach: {cannons_told:?}"
    );
}
