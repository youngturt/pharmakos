// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What `get_vocabulary` says of the guns (M3's `gun2`; decisions-log item
//! 299 (12)): each library rote's `spares`, read through the schema's one
//! typed reader (`pharmakos_proto::vocabulary::spares`), and a gun with no
//! arc's `reach_voxels`, with `blast_voxels` on the one whose shell bursts,
//! from the rules table.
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
