// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Study on the view feed and in the recap (M5's `study4`; `study.md`
//! section 4): a Stake's run, witnesses, book, challenges and proof, and a
//! Proving House's line, told to their own seat alone, the Push's facts in a
//! Push only; and the recap's study lines, the Ledger's entry among them. And
//! what the view says of tampering (M6's `tamp4a`; section 3), in the golden
//! the client's decoder is pinned to.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: these are panic lints, not determinism lints (AGENTS.md section 5)."
)]

mod support;

use pharmakos_gateway::fog::FogPolicy;
use pharmakos_gateway::host::Host;
use pharmakos_gateway::surface::Surface;
use pharmakos_proto::json::Json;
use pharmakos_sim::holdfast::FirstRound;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::Ms;
use pharmakos_sim::rote::{Act, Card, Machine, Reading};
use pharmakos_sim::runner::MatchSettings;
use pharmakos_sim::snapshot::Snapshot;
use pharmakos_sim::study::Line;
use pharmakos_sim::tables::{BeaconId, SeatId, StructureKind};
use pharmakos_sim::world::{World, WorldConfig};
use support::{
    FIRST_LULL_MS, MATCH, SEED, SEGMENT_MS, array_of, call, result, rules, seat_token, text_of,
};

fn config() -> WorldConfig {
    WorldConfig {
        match_seed: SEED,
        seats: 2,
        rules: rules(),
        match_settings: MatchSettings {
            segment_lengths_ms: vec![SEGMENT_MS],
            round_limit: 3,
            first_round: Some(FirstRound::WarmStart),
        },
    }
}

/// A casual match (no fog, so the other seat sees every beacon) under Warm
/// start, resumed at its first Lull from a world in which seat 0 has a
/// judgement House beside its core, the founding Stake the setting vouched.
fn housed() -> Surface {
    let mut world = World::new(&config()).expect("a world");
    let core = BeaconId::new(
        u32::try_from(
            world
                .beacons()
                .row_of_ordinal(SeatId::new(0), 0)
                .expect("seat 0's core"),
        )
        .expect("a row"),
    );
    let at = world.beacons().positions()[world.beacons().row_of(core).unwrap().index()];
    let spot = world.standing_point([at[0].floor_voxels() + 5, at[1].floor_voxels(), 0]);
    world
        .raise_house(SeatId::new(0), core, spot, Line::Judgement)
        .expect("a House");
    hosted(&world)
}

/// A casual match resumed at its first Lull from `world`.
fn hosted(world: &World) -> Surface {
    hosted_under(&config(), world)
}

/// [`hosted`], under `config`.
fn hosted_under(config: &WorldConfig, world: &World) -> Surface {
    let bytes = Snapshot::capture(world)
        .expect("a world between ticks")
        .to_bytes()
        .expect("it encodes");
    let mut host = Host::open(config, None).expect("a match");
    host.resume(&bytes).expect("the world resumes");
    let mut surface = Surface::new(
        MATCH,
        SEED,
        rules(),
        FogPolicy::casual(),
        &[SeatId::new(0), SeatId::new(1)],
    )
    .expect("a match id");
    surface.attach(host).expect("attached");
    surface
        .set_phase_remaining_ms(Ms::new(FIRST_LULL_MS))
        .expect("a custom match takes a countdown");
    surface.open_lull().expect("the Lull");
    surface
}

/// `BeaconSummary.house_lines` and `mandate` (M5's `study3`): an own
/// beacon on the Build mandate with a House target on its list tells its
/// seat the line, once however many targets study it, and the writ; the
/// other seat, which sees the beacon in a casual match, is told neither.
#[test]
fn a_build_lists_house_lines_are_told_to_its_own_seat_alone() {
    let mut world = World::new(&config()).expect("a world");
    let row = world
        .beacons()
        .row_of_ordinal(SeatId::new(0), 0)
        .expect("seat 0's core");
    let core = BeaconId::new(u32::try_from(row).expect("a row"));
    world.switch_mandate_directly(row, pharmakos_sim::seams::MandateKind::Build);
    let at = world.beacons().positions()[row];
    for dx in [5, 9] {
        let spot = world.standing_point([at[0].floor_voxels() + dx, at[1].floor_voxels(), 0]);
        world
            .add_house_target_directly(core, spot, Line::Judgement)
            .expect("room for a target");
    }
    let mut surface = hosted(&world);
    let listed = |surface: &mut Surface, viewer: u8| {
        let token = seat_token(surface, viewer);
        array_of(
            &result(&call(surface, &token, "list_beacons", "{}"), "list_beacons"),
            "beacons",
        )
    };
    let own = listed(&mut surface, 0)
        .into_iter()
        .find(|beacon| beacon.get("core") == Some(&Json::Bool(true)))
        .expect("seat 0's core is listed");
    assert_eq!(
        own.get("mandate"),
        Some(&Json::String(String::from("build"))),
        "{own:?}"
    );
    assert_eq!(
        own.get("house_lines"),
        Some(&Json::Array(vec![Json::String(String::from("judgement"))])),
        "{own:?}"
    );
    let theirs = listed(&mut surface, 1)
        .into_iter()
        .find(|beacon| text_of(beacon, "owner") == "seat.0" && beacon.get("at") == own.get("at"))
        .expect("seat 1 sees seat 0's core");
    assert_eq!(theirs.get("mandate"), None, "{theirs:?}");
    assert_eq!(theirs.get("house_lines"), None, "{theirs:?}");
}

/// Every entity the viewer is sent, over every page.
/// Each page decodes as the schema's `gp.api.v1.GetViewResponse`, so the
/// new fields' shapes are the wire's.
fn entities(surface: &mut Surface, seat: u8) -> Vec<Json> {
    let token = seat_token(surface, seat);
    let pages = support::view_pages(surface, &token, "");
    for page in &pages {
        let decoded: Result<pharmakos_proto::gp::api::v1::GetViewResponse, _> =
            pharmakos_proto::json::decode_json(&support::canonical_answer(
                "gp.api.v1.GetViewResponse",
                page,
            ));
        assert!(decoded.is_ok(), "not a GetViewResponse: {decoded:?}");
    }
    pages
        .iter()
        .flat_map(|page| array_of(page, "entities"))
        .collect()
}

/// Seat 0's core, its one beacon at the opening, as `viewer` is sent it.
fn core(surface: &mut Surface, viewer: u8) -> Json {
    entities(surface, viewer)
        .into_iter()
        .find(|entity| text_of(entity, "kind") == "beacon" && text_of(entity, "owner") == "seat.0")
        .expect("seat 0's core is listed")
}

/// Seat 0's Proving House, as `viewer` is sent it.
fn house(surface: &mut Surface, viewer: u8) -> Json {
    entities(surface, viewer)
        .into_iter()
        .find(|entity| text_of(entity, "subtype") == "proving_house")
        .expect("the House is listed")
}

#[test]
fn a_stakes_study_is_told_to_its_own_seat_and_the_push_facts_in_a_push() {
    let mut surface = housed();
    // In the opening Lull the House is finished and its bench opens at the
    // first tick: the Stake is told online, with no run, no proof yet and
    // no Push facts.
    let lull = core(&mut surface, 0);
    let study = lull.get("study").expect("the own seat is told its study");
    for key in ["countersigned", "book", "challenges_passed"] {
        assert!(study.get(key).is_none(), "{key} is a Push's alone");
    }
    assert_eq!(
        study.get("online"),
        Some(&Json::Bool(true)),
        "vouched by the setting"
    );
    assert_eq!(
        study.get("witnessed"),
        Some(&Json::Bool(false)),
        "alone on its network"
    );
    assert!(array_of(study, "proof").is_empty(), "no bench yet");
    assert!(study.get("run_ms").is_none(), "no run yet");
    assert!(
        core(&mut surface, 1).get("study").is_none(),
        "nothing to the other seat"
    );
    assert_eq!(text_of(&house(&mut surface, 0), "line"), "judgement");
    assert!(
        house(&mut surface, 1).get("line").is_none(),
        "the line is its own seat's"
    );

    // In a Push: the run, the book due, no countersign, no challenge, and
    // the bench's loose proof.
    assert!(surface.begin_push().expect("the Push begins"));
    assert_eq!(support::step(&mut surface, 5), 5);
    let pushed = core(&mut surface, 0);
    let study = pushed.get("study").expect("told in a Push");
    assert_eq!(
        study.get("run_ms"),
        Some(&Json::Number(String::from("250")))
    );
    assert_eq!(text_of(study, "book"), "due");
    assert_eq!(study.get("countersigned"), Some(&Json::Bool(false)));
    assert_eq!(
        study.get("challenges_passed"),
        Some(&Json::Number(String::from("0")))
    );
    let proof = array_of(study, "proof");
    assert_eq!(proof.len(), 1, "one bench");
    assert_eq!(text_of(&proof[0], "line"), "judgement");
    assert_eq!(text_of(&proof[0], "kept"), "0");
    assert_eq!(
        text_of(&proof[0], "loose"),
        "5",
        "a tick's loose proof a tick"
    );
    assert!(core(&mut surface, 1).get("study").is_none());
}

#[test]
fn the_recap_tells_the_seat_what_the_ledger_entered_and_nothing_to_the_other() {
    let mut surface = housed();
    assert!(surface.begin_push().expect("the Push begins"));
    while surface.step().expect("a tick").is_some() {}
    let ours = seat_token(&mut surface, 0);
    let recap = result(&call(&mut surface, &ours, "get_recap", "{}"), "get_recap");
    let prose = text_of(&recap, "prose");
    // The sentences exactly, the figures the sim's own: what it entered,
    // and the clean book every open bench of a Stake online the whole Push
    // is paid.
    let line = surface
        .host()
        .expect("hosted")
        .world()
        .study()
        .line(0, Line::Judgement)
        .copied()
        .expect("the judgement line is entered");
    let entered =
        pharmakos_gateway::strings::recap_study_entered(Line::Judgement, line.entered, line.step);
    let book = rules().study().clean_book_proof();
    assert!(prose.contains(&entered), "{entered} in {prose}");
    assert!(
        prose.contains(&format!(
            "The Ledger found a clean book at b_00 ({book} proof on each bench, kept)."
        )),
        "{prose}"
    );
    let theirs = seat_token(&mut surface, 1);
    let recap = result(&call(&mut surface, &theirs, "get_recap", "{}"), "get_recap");
    assert!(
        !text_of(&recap, "prose").contains("The Ledger entered"),
        "the other seat is told nothing"
    );
}

/// The pages of `viewer`'s keyframe that list entities, as served but with
/// their chunks left out, one a line: what a client decodes of a study.
fn served(surface: &mut Surface, viewer: u8) -> String {
    let token = seat_token(surface, viewer);
    let mut out = String::new();
    for page in support::view_pages(surface, &token, "") {
        if array_of(&page, "entities").is_empty() {
            continue;
        }
        let Json::Object(fields) = page else {
            panic!("a page is an object");
        };
        let kept = Json::Object(
            fields
                .into_iter()
                .filter(|(key, _)| key != "chunks")
                .collect(),
        );
        let line: String = pharmakos_proto::json::write(&kept)
            .lines()
            .map(str::trim_start)
            .collect();
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// M5's `study4b`: seat 0's view of its studying Stake and its House in
/// the opening Lull and five ticks into the Push, as the gateway serves it
/// (lower-case enum names, proof as decimal text, `countersigned` spelled
/// out as false), so the client's decoder is pinned to the wire's own
/// spelling through the byte copy `godot/fixtures/view_study.jsonl`.
#[test]
fn the_view_study_golden() {
    let mut surface = housed();
    let mut out = served(&mut surface, 0);
    assert!(surface.begin_push().expect("the Push begins"));
    assert_eq!(support::step(&mut surface, 5), 5);
    out.push_str(&served(&mut surface, 0));
    assert_eq!(out.lines().count(), 2, "one completing page in each phase");
    held_to_golden("view_study", &out);
}

/// M6's `tamp4b`: what the view says of tampering, as the gateway serves it,
/// so the client's decoder is pinned to the wire's own spelling through the
/// byte copy `godot/fixtures/view_tamper.jsonl`. Three pages, one a line: seat
/// 0's commander stripping an enemy Sentry by hand, with the work's clock; what
/// seat 1 sees once it is done, its own Stake in doubt and its Sentry stripped; and, in another match's Lull, a contact only a Stake in
/// doubt has marked.
#[test]
fn the_view_tamper_golden() {
    let (mut surface, gun) = beside_an_enemy_sentry();
    seal_the_strip(&mut surface, gun);
    assert!(surface.begin_push().expect("the Push begins"));
    let at_work = |surface: &mut Surface| {
        entities(surface, 0).iter().any(|entity| {
            entity.get("hand_work").and_then(|work| work.get("working")) == Some(&Json::Bool(true))
        })
    };
    assert!(
        (0..200).any(|_| {
            assert_eq!(support::step(&mut surface, 5), 5);
            at_work(&mut surface)
        }),
        "the work starts"
    );
    let mut out = served(&mut surface, 0);
    let stripped = |surface: &mut Surface| {
        entities(surface, 1)
            .iter()
            .any(|entity| entity.get("stripped") == Some(&Json::Bool(true)))
    };
    assert!(
        (0..200).any(|_| {
            assert_eq!(support::step(&mut surface, 5), 5);
            stripped(&mut surface)
        }),
        "the work ends"
    );
    out.push_str(&served(&mut surface, 1));

    let mut world = World::new(&config()).expect("a world");
    let core = core_of(&world, 0);
    let contact = world.commander_of(SeatId::new(1)).expect("a commander");
    assert!(world.doubt_directly(core), "a live Stake falls in doubt");
    assert!(world.post_mark_directly(SeatId::new(0), contact.raw(), core));
    out.push_str(&served(&mut hosted(&world), 0));
    assert_eq!(out.lines().count(), 3, "one completing page each");
    for told in [
        r#""hand_work""#,
        r#""in_doubt": true"#,
        r#""stripped": true"#,
        r#""unconfirmed": true"#,
    ] {
        assert!(out.contains(told), "{told} in {out}");
    }
    held_to_golden("view_tamper", &out);
}

/// The core of `seat` in `world`.
fn core_of(world: &World, seat: u8) -> BeaconId {
    let row = world
        .beacons()
        .row_of_ordinal(SeatId::new(seat), 0)
        .expect("the seat's core");
    BeaconId::new(u32::try_from(row).expect("a row"))
}

/// A casual match at its first Lull, long enough a Push for a strip, in which
/// seat 0's commander stands beside a Sentry of seat 1's whose guns and core
/// hold their fire; and the voxel the Sentry stands in.
fn beside_an_enemy_sentry() -> (Surface, [i32; 3]) {
    let mut settings = config();
    settings.match_settings.segment_lengths_ms = vec![180_000];
    let mut world = World::new(&settings).expect("a world");
    let core = core_of(&world, 1);
    let at = world.beacons().positions()[world.beacons().row_of(core).unwrap().index()];
    let [gun, beside] = [6, 8]
        .map(|east| world.standing_point([at[0].floor_voxels() + east, at[1].floor_voxels(), 0]));
    world
        .raise_structure(SeatId::new(1), core, StructureKind::Sentry, gun)
        .expect("a Sentry");
    for machine in [Machine::Structure(StructureKind::Sentry), Machine::Core] {
        let quiet = Card {
            when: Reading::MotionInArc,
            act: Act::HoldFire,
        };
        world
            .install_rote(core, machine, &[quiet])
            .expect("the rote installs");
    }
    let commander = world.commander_of(SeatId::new(0)).expect("a commander");
    assert!(world.place_unit_directly(commander, beside));
    (hosted_under(&settings, &world), gun.map(Fx::floor_voxels))
}

/// Seals, for seat 0, the visit `compose_tamper` answers for the Sentry at
/// `gun`, as the client writes it: its act in the playbook's own spelling.
fn seal_the_strip(surface: &mut Surface, gun: [i32; 3]) {
    let token = seat_token(surface, 0);
    let [x, y, z] = gun;
    let asked = format!(r#"{{"at":{{"x":{x},"y":{y},"z":{z}}},"act":"strip_machine"}}"#);
    let answer = support::canonical_answer(
        "gp.api.v1.ComposeTamperResponse",
        &result(
            &call(surface, &token, "compose_tamper", &asked),
            "compose_tamper",
        ),
    );
    let row = pharmakos_proto::json::write(answer.get("row").expect("a row"));
    let playbook = format!(
        concat!(
            r#"{{"schema_version":{{"major":1}},"meta":{{"title":"Strip","author_kind":"HUMAN"}},"#,
            r#""kind":"PLAYBOOK","declarative":{{"route":[{{"label":"strip","interface":"#,
            r#"{{"beacon":{{"beacon_id":"{}"}},"rows":[{{"tamper":{}}}]}}}}]}},"#,
            r#""fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
        ),
        text_of(&answer, "beacon_id"),
        row.trim_end()
    );
    let text = pharmakos_proto::json::write(&Json::String(playbook));
    let sealed = result(
        &call(
            surface,
            &token,
            "submit_plan",
            &format!(r#"{{"playbook_jsonc":{}}}"#, text.trim_end()),
        ),
        "submit_plan",
    );
    assert_eq!(
        sealed.get("accepted"),
        Some(&Json::Bool(true)),
        "{sealed:?}"
    );
}

/// Writes `out` as the fresh keyframe golden `case` and holds it to the
/// committed one, byte for byte.
fn held_to_golden(case: &str, out: &str) {
    let fresh = support::target_dir()
        .join("golden")
        .join("gateway")
        .join(case);
    std::fs::create_dir_all(&fresh).expect("the fresh output's folder");
    std::fs::write(fresh.join("actual.keyframe.jsonl"), out).expect("the fresh output");
    let committed = support::workspace_root()
        .join("tests")
        .join("golden")
        .join("gateway")
        .join(case)
        .join("expected.keyframe.jsonl");
    let Ok(expected) = std::fs::read_to_string(&committed) else {
        panic!(
            "no committed golden at {}. A new case is committed by copying the fresh output \
             beside it, byte for byte, once it is right.",
            committed.display()
        );
    };
    assert_eq!(
        expected,
        out,
        "the golden at {} moved; the pull request has to say which input moved it",
        committed.display()
    );
}
