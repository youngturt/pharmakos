// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The doctrine's one check (`pharmakos_proto::doctrine::check`): every
//! refusal reached from a doctrine one change away from a good one, and a
//! seeded walk over many changed doctrines in which only the typed refusal
//! ever escapes (the decoder rule: a decoder of outside input caps every
//! length and count, and only its typed error escapes it).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::unnecessary_wraps,
    reason = "a test: a panic is its failure report, its indexes are into the fixed doctrine \
              above, and its one table of changes is read as one list"
)]

use pharmakos_proto::doctrine::{
    BASIC_SENTRY_ROTE, DoctrineError, Grade, MAX_LABEL_CHARS, MAX_NOTE_CHARS, MAX_STEWARD_CARDS,
    MAX_TITLE_CHARS, Place, check, rote_at,
};
use pharmakos_proto::gp::v1::{
    Doctrine, SchemaVersion, StewardCard, StewardPlay, StewardPool, situation_reading,
    steward_card, steward_play,
};

/// A good doctrine of every shape the grammar has: a play, a pool, a lone
/// cover with a chooser, the Sentry, the vouch, the network and the guns.
const GOOD: &str = r#"{
  "schema_version": {"major": 1},
  "id": "bastion",
  "title": "Bastion",
  "note": "Guards first.\nThen the rest.",
  "cards": [
    {"label": "the Spire", "when": {"licence_held": {"licence": "RESONANCE_SPIRE"}}, "play": {"raise_spire": {}}},
    {"label": "", "when": {"threat_at_core": {}}, "play": {"guard_core": {}}},
    {"label": "the rest", "when": {"round": {"round": {"op": "GE", "value": 2}}}, "pool": {
      "order": "BEST_WORTH_FOR_TIME",
      "cards": [
        {"label": "raid", "when": {"sightings_stale": {}}, "play": {"raid": {"target": "FRESH_OR_LAST_SEEN"}}},
        {"label": "taps", "when": {"kw_headroom": {"kw": {"op": "LT", "value": 5}}}, "play": {"tap_vent": {}}}
      ]
    }},
    {"label": "the nearest seam", "when": {"treasury": {"dollars": {"op": "GT", "value": 100}}}, "play": {"cover_seam": {"choose": {"kind": "NEAREST"}}}},
    {"label": "a Sentry", "when": {"always": {}}, "play": {"raise_sentry": {
      "site": {"kind": "CORE"},
      "rotes": [{"grade": "UNKEYED", "rote": "sentry.basic"}, {"grade": "VOUCHED", "rote": "sentry.kin"}]
    }}},
    {"label": "vouch", "when": {"always": {}}, "play": {"vouch": {"site": {"kind": "CORE"}}}},
    {"label": "network", "when": {"always": {}}, "play": {"network": {}}},
    {"label": "guns", "when": {"always": {}}, "play": {"arm_guns": {
      "site": {"kind": "CORE"},
      "guns": [
        {"machine": "core", "rotes": [{"grade": "UNKEYED", "rote": "core.basic"}, {"grade": "VOUCHED", "rote": "core.kin"}]},
        {"machine": "mortar", "rotes": [{"grade": "COMMISSIONED", "rote": "mortar.mark"}]}
      ]
    }}}
  ]
}"#;

fn good() -> Doctrine {
    let json = pharmakos_proto::json::read(GOOD).expect("the good doctrine is JSON");
    pharmakos_proto::json::decode_json(&json).expect("the good doctrine decodes")
}

fn card(doctrine: &mut Doctrine, index: usize) -> &mut StewardCard {
    doctrine.cards.get_mut(index).expect("a card there")
}

fn play(card: &mut StewardCard) -> &mut steward_play::Play {
    match card.act.as_mut() {
        Some(steward_card::Act::Play(play)) => play.play.as_mut().expect("a play"),
        _ => panic!("a play card"),
    }
}

fn pool(card: &mut StewardCard) -> &mut StewardPool {
    match card.act.as_mut() {
        Some(steward_card::Act::Pool(pool)) => pool,
        _ => panic!("a pool card"),
    }
}

fn sentry(doctrine: &mut Doctrine) -> &mut steward_play::RaiseSentry {
    match play(card(doctrine, 4)) {
        steward_play::Play::RaiseSentry(sentry) => sentry,
        _ => panic!("card 5 raises the Sentry"),
    }
}

fn guns(doctrine: &mut Doctrine) -> &mut steward_play::ArmGuns {
    match play(card(doctrine, 7)) {
        steward_play::Play::ArmGuns(guns) => guns,
        _ => panic!("card 8 arms the guns"),
    }
}

fn at(card: usize, member: Option<usize>) -> Place {
    Place { card, member }
}

fn always() -> Option<pharmakos_proto::gp::v1::SituationReading> {
    Some(pharmakos_proto::gp::v1::SituationReading {
        reading: Some(situation_reading::Reading::Always(
            situation_reading::Always {},
        )),
    })
}

/// An `underwrite` card (M4's `sur3`) at `site`.
fn underwrite_card(site: Option<steward_play::Site>) -> StewardCard {
    play_card(steward_play::Play::Underwrite(steward_play::Underwrite {
        site,
    }))
}

/// A `raise_house` card (M5's `study3`) at a site of `kind` on `line`.
fn house_card(kind: steward_play::site::Kind, line: i32) -> StewardCard {
    play_card(steward_play::Play::RaiseHouse(steward_play::RaiseHouse {
        site: Some(steward_play::Site { kind: kind.into() }),
        line,
    }))
}

/// A `scan` card (M5's `study3`) at a site of `kind`.
fn scan_card(kind: steward_play::site::Kind) -> StewardCard {
    play_card(steward_play::Play::Scan(steward_play::Scan {
        site: Some(steward_play::Site { kind: kind.into() }),
    }))
}

/// A `strip_sentry` card (M6's `tamp3`).
fn strip_card() -> StewardCard {
    play_card(steward_play::Play::StripSentry(
        steward_play::StripSentry {},
    ))
}

/// A `raise_sensor_spire` card (M7's `sense3-spire`).
fn sensor_card() -> StewardCard {
    play_card(steward_play::Play::RaiseSensorSpire(
        steward_play::RaiseSensorSpire {},
    ))
}

/// The judgement line, as the wire numbers it.
fn judgement() -> i32 {
    pharmakos_proto::gp::v1::build_target::Line::Judgement.into()
}

/// The core as a play's site.
fn core_site() -> steward_play::Site {
    steward_play::Site {
        kind: steward_play::site::Kind::Core.into(),
    }
}

fn play_card(play: steward_play::Play) -> StewardCard {
    StewardCard {
        label: String::new(),
        when: always(),
        act: Some(steward_card::Act::Play(StewardPlay { play: Some(play) })),
        off: false,
    }
}

/// The variant's name, by an exhaustive match: a variant added to the
/// refusals fails to build here until the table below reaches it.
fn variant(error: &DoctrineError) -> &'static str {
    match error {
        DoctrineError::Version => "Version",
        DoctrineError::Id => "Id",
        DoctrineError::Title => "Title",
        DoctrineError::Note => "Note",
        DoctrineError::NoCard => "NoCard",
        DoctrineError::NothingPlays => "NothingPlays",
        DoctrineError::TooManyCards => "TooManyCards",
        DoctrineError::Label(_) => "Label",
        DoctrineError::Reading(_) => "Reading",
        DoctrineError::NoAct(_) => "NoAct",
        DoctrineError::NoPlay(_) => "NoPlay",
        DoctrineError::PoolInPool(_) => "PoolInPool",
        DoctrineError::Pool(_) => "Pool",
        DoctrineError::NotInAPool(_) => "NotInAPool",
        DoctrineError::Chooser(_) => "Chooser",
        DoctrineError::RaidTarget(_) => "RaidTarget",
        DoctrineError::Site(_) => "Site",
        DoctrineError::SentryRotes(_) => "SentryRotes",
        DoctrineError::Twice(_) => "Twice",
        DoctrineError::UnknownValue(..) => "UnknownValue",
        DoctrineError::VouchWithoutSentry(_) => "VouchWithoutSentry",
        DoctrineError::VouchReadsApart(_) => "VouchReadsApart",
        DoctrineError::VouchUncarried(_) => "VouchUncarried",
        DoctrineError::GunRotes(_) => "GunRotes",
        DoctrineError::SiteOff(_) => "SiteOff",
        DoctrineError::HouseLine(_) => "HouseLine",
    }
}

const VARIANTS: usize = 26;

type Change = fn(&mut Doctrine);

/// One change away from the good doctrine, for every refusal.
fn changes() -> Vec<(&'static str, Change, DoctrineError)> {
    vec![
        (
            "no version",
            |d| d.schema_version = None,
            DoctrineError::Version,
        ),
        (
            "a later minor",
            |d| {
                d.schema_version = Some(SchemaVersion { major: 1, minor: 1 });
            },
            DoctrineError::Version,
        ),
        ("a device id", |d| d.id = "con".into(), DoctrineError::Id),
        ("a leading dash", |d| d.id = "-x".into(), DoctrineError::Id),
        ("no title", |d| d.title = " ".into(), DoctrineError::Title),
        (
            "a title of two lines",
            |d| d.title = "Bas\ntion".into(),
            DoctrineError::Title,
        ),
        (
            "a long title",
            |d| d.title = "é".repeat(MAX_TITLE_CHARS + 1),
            DoctrineError::Title,
        ),
        (
            "a long note",
            |d| d.note = "a".repeat(MAX_NOTE_CHARS + 1),
            DoctrineError::Note,
        ),
        (
            "a note with a tab",
            |d| d.note = "a\tb".into(),
            DoctrineError::Note,
        ),
        ("no card", |d| d.cards.clear(), DoctrineError::NoCard),
        (
            "too many cards",
            |d| {
                let spare = play_card(steward_play::Play::GuardCore(steward_play::GuardCore {}));
                d.cards.resize(MAX_STEWARD_CARDS, spare);
            },
            DoctrineError::TooManyCards,
        ),
        (
            "a long label",
            |d| card(d, 1).label = "a".repeat(MAX_LABEL_CHARS + 1),
            DoctrineError::Label(at(2, None)),
        ),
        (
            "a label of two lines",
            |d| pool(card(d, 2)).cards[1].label = "taps\nmore".into(),
            DoctrineError::Label(at(3, Some(2))),
        ),
        (
            "a label broken by a line separator",
            |d| card(d, 1).label = "guard\u{2028}more".into(),
            DoctrineError::Label(at(2, None)),
        ),
        (
            "a title turned by a direction override",
            |d| d.title = "Bas\u{202e}tion".into(),
            DoctrineError::Title,
        ),
        (
            "a note holding a paragraph separator",
            |d| d.note = "Guards first.\u{2029}Then the rest.".into(),
            DoctrineError::Note,
        ),
        (
            "an empty pool past the bound",
            |d| {
                let spare = play_card(steward_play::Play::GuardCore(steward_play::GuardCore {}));
                // The bound's cards counted (`MAX_STEWARD_CARDS`), the
                // pool's own and its two among them; then one empty pool,
                // which counts as a card.
                d.cards.resize(MAX_STEWARD_CARDS - 2, spare);
                let mut empty = d.cards[2].clone();
                pool(&mut empty).cards.clear();
                d.cards.push(empty);
            },
            DoctrineError::TooManyCards,
        ),
        (
            "no reading",
            |d| card(d, 0).when = None,
            DoctrineError::Reading(at(1, None)),
        ),
        (
            "an unset licence",
            |d| {
                card(d, 0).when = Some(pharmakos_proto::gp::v1::SituationReading {
                    reading: Some(situation_reading::Reading::LicenceHeld(
                        situation_reading::LicenceHeld { licence: 0 },
                    )),
                });
            },
            DoctrineError::Reading(at(1, None)),
        ),
        (
            "no act",
            |d| card(d, 1).act = None,
            DoctrineError::NoAct(at(2, None)),
        ),
        (
            "no play",
            |d| {
                card(d, 1).act = Some(steward_card::Act::Play(StewardPlay { play: None }));
            },
            DoctrineError::NoPlay(at(2, None)),
        ),
        (
            "a pool in a pool",
            |d| {
                let inner = StewardCard {
                    label: String::new(),
                    when: always(),
                    act: Some(steward_card::Act::Pool(StewardPool {
                        order: 1,
                        cards: Vec::new(),
                    })),
                    off: false,
                };
                pool(card(d, 2)).cards.push(inner);
            },
            DoctrineError::PoolInPool(at(3, Some(3))),
        ),
        (
            "an empty pool",
            |d| pool(card(d, 2)).cards.clear(),
            DoctrineError::Pool(at(3, None)),
        ),
        (
            "a pool with no order",
            |d| pool(card(d, 2)).order = 0,
            DoctrineError::Pool(at(3, None)),
        ),
        (
            "the network in a pool",
            |d| {
                let network = play_card(steward_play::Play::Network(steward_play::Network {}));
                pool(card(d, 2)).cards.push(network);
            },
            DoctrineError::NotInAPool(at(3, Some(3))),
        ),
        (
            "no chooser outside a pool",
            |d| {
                if let steward_play::Play::CoverSeam(cover) = play(card(d, 3)) {
                    cover.choose = None;
                }
            },
            DoctrineError::Chooser(at(4, None)),
        ),
        (
            "a chooser inside a pool",
            |d| {
                let pooled = &mut pool(card(d, 2)).cards[1];
                if let steward_play::Play::TapVent(tap) = play(pooled) {
                    tap.choose = Some(steward_play::Chooser { kind: 1 });
                }
            },
            DoctrineError::Chooser(at(3, Some(2))),
        ),
        (
            "a raid with no target",
            |d| {
                let pooled = &mut pool(card(d, 2)).cards[0];
                if let steward_play::Play::Raid(raid) = play(pooled) {
                    raid.target = 0;
                }
            },
            DoctrineError::RaidTarget(at(3, Some(1))),
        ),
        (
            "a second underwrite",
            |d| {
                d.cards.extend([
                    underwrite_card(Some(core_site())),
                    underwrite_card(Some(core_site())),
                ]);
            },
            DoctrineError::Twice(at(10, None)),
        ),
        (
            "an underwrite in a pool",
            |d| {
                pool(card(d, 2))
                    .cards
                    .push(underwrite_card(Some(core_site())));
            },
            DoctrineError::NotInAPool(at(3, Some(3))),
        ),
        (
            "an underwrite with no site",
            |d| d.cards.push(underwrite_card(None)),
            DoctrineError::Site(at(9, None)),
        ),
        (
            "an underwrite at no site",
            |d| {
                d.cards
                    .push(underwrite_card(Some(steward_play::Site { kind: 0 })));
            },
            DoctrineError::Site(at(9, None)),
        ),
        (
            "a Sentry with no site",
            |d| sentry(d).site = None,
            DoctrineError::Site(at(5, None)),
        ),
        (
            "a vouch at no site",
            |d| {
                if let steward_play::Play::Vouch(vouch) = play(card(d, 5)) {
                    vouch.site = Some(steward_play::Site { kind: 0 });
                }
            },
            DoctrineError::Site(at(6, None)),
        ),
        (
            "a Sentry with no rote",
            |d| sentry(d).rotes.clear(),
            DoctrineError::SentryRotes(at(5, None)),
        ),
        (
            "grades falling",
            |d| sentry(d).rotes.reverse(),
            DoctrineError::SentryRotes(at(5, None)),
        ),
        (
            "a rote that is no name",
            |d| sentry(d).rotes[1].rote = "Sentry Kin".into(),
            DoctrineError::SentryRotes(at(5, None)),
        ),
        (
            "the basic rote listed above another",
            |d| {
                sentry(d).rotes[0].rote = "sentry.kin".into();
                sentry(d).rotes[1].rote = BASIC_SENTRY_ROTE.into();
            },
            DoctrineError::SentryRotes(at(5, None)),
        ),
        (
            "more rotes than the list holds",
            |d| {
                let one = sentry(d).rotes[1].clone();
                for n in 0..pharmakos_proto::doctrine::MAX_GRADE_ROTES {
                    let mut more = one.clone();
                    more.rote = format!("sentry.more{n}");
                    sentry(d).rotes.push(more);
                }
            },
            DoctrineError::SentryRotes(at(5, None)),
        ),
        (
            "a rote listed twice",
            |d| {
                let again = sentry(d).rotes[1].clone();
                sentry(d).rotes.push(again);
            },
            DoctrineError::SentryRotes(at(5, None)),
        ),
        (
            "a Sentry at the quietest vouched Stake",
            |d| {
                sentry(d).site = Some(steward_play::Site {
                    kind: steward_play::site::Kind::QuietestVouched.into(),
                });
            },
            DoctrineError::SiteOff(at(5, None)),
        ),
        (
            "a House on no line",
            |d| d.cards.push(house_card(steward_play::site::Kind::Core, 0)),
            DoctrineError::HouseLine(at(9, None)),
        ),
        (
            "a House reading on no line",
            |d| {
                card(d, 0).when = Some(pharmakos_proto::gp::v1::SituationReading {
                    reading: Some(situation_reading::Reading::HouseStands(
                        situation_reading::HouseStands { line: 0 },
                    )),
                });
            },
            DoctrineError::Reading(at(1, None)),
        ),
        (
            "an own-fire reading with no count",
            |d| {
                card(d, 0).when = Some(pharmakos_proto::gp::v1::SituationReading {
                    reading: Some(situation_reading::Reading::OwnFire(
                        situation_reading::OwnFire { count: None },
                    )),
                });
            },
            DoctrineError::Reading(at(1, None)),
        ),
        (
            "a House at the benches",
            |d| {
                d.cards
                    .push(house_card(steward_play::site::Kind::Benches, judgement()));
            },
            DoctrineError::SiteOff(at(9, None)),
        ),
        (
            "a House on a line no value names",
            |d| d.cards.push(house_card(steward_play::site::Kind::Core, 9)),
            DoctrineError::UnknownValue(at(9, None), 9),
        ),
        (
            "a second House on the same line",
            |d| {
                d.cards
                    .push(house_card(steward_play::site::Kind::Core, judgement()));
                d.cards.push(house_card(
                    steward_play::site::Kind::QuietestVouched,
                    judgement(),
                ));
            },
            DoctrineError::Twice(at(10, None)),
        ),
        (
            "a scan at the quietest vouched Stake",
            |d| {
                d.cards
                    .push(scan_card(steward_play::site::Kind::QuietestVouched));
            },
            DoctrineError::SiteOff(at(9, None)),
        ),
        (
            "a second scan",
            |d| {
                d.cards.push(scan_card(steward_play::site::Kind::Core));
                d.cards.push(scan_card(steward_play::site::Kind::Benches));
            },
            DoctrineError::Twice(at(10, None)),
        ),
        (
            "a second scan of the Stakes in doubt",
            |d| {
                d.cards.push(scan_card(steward_play::site::Kind::Doubted));
                d.cards.push(scan_card(steward_play::site::Kind::Doubted));
            },
            DoctrineError::Twice(at(10, None)),
        ),
        (
            "a second strip",
            |d| {
                d.cards.push(strip_card());
                d.cards.push(strip_card());
            },
            DoctrineError::Twice(at(10, None)),
        ),
        (
            "a House at the Stakes in doubt",
            |d| {
                d.cards
                    .push(house_card(steward_play::site::Kind::Doubted, judgement()));
            },
            DoctrineError::SiteOff(at(9, None)),
        ),
        (
            "a House in a pool",
            |d| {
                pool(card(d, 2))
                    .cards
                    .push(house_card(steward_play::site::Kind::Core, judgement()));
            },
            DoctrineError::NotInAPool(at(3, Some(3))),
        ),
        (
            "a scan of the Stakes in doubt in a pool",
            |d| {
                pool(card(d, 2))
                    .cards
                    .push(scan_card(steward_play::site::Kind::Doubted));
            },
            DoctrineError::NotInAPool(at(3, Some(3))),
        ),
        (
            "a strip in a pool",
            |d| pool(card(d, 2)).cards.push(strip_card()),
            DoctrineError::NotInAPool(at(3, Some(3))),
        ),
        (
            "a second Spire",
            |d| {
                let spire = d.cards[0].clone();
                d.cards.push(spire);
            },
            DoctrineError::Twice(at(9, None)),
        ),
        (
            "a second Sensor Spire",
            |d| {
                d.cards.push(sensor_card());
                d.cards.push(sensor_card());
            },
            DoctrineError::Twice(at(10, None)),
        ),
        (
            "a second Resonance Spire beside a Sensor Spire",
            |d| {
                d.cards.push(sensor_card());
                let spire = d.cards[0].clone();
                d.cards.push(spire);
            },
            DoctrineError::Twice(at(10, None)),
        ),
        (
            "a Sensor Spire in a pool",
            |d| pool(card(d, 2)).cards.push(sensor_card()),
            DoctrineError::NotInAPool(at(3, Some(3))),
        ),
        (
            "a number no value names",
            |d| sentry(d).rotes[0].grade = 7,
            DoctrineError::UnknownValue(at(5, None), 7),
        ),
        (
            "a vouch with no Sentry",
            |d| {
                d.cards.remove(4);
            },
            DoctrineError::VouchWithoutSentry(at(5, None)),
        ),
        (
            "a vouch apart from its Sentry",
            |d| card(d, 4).when = card(d, 1).when,
            DoctrineError::VouchReadsApart(at(6, None)),
        ),
        (
            "a vouch with only the basic rote to ride with",
            |d| {
                sentry(d).rotes.truncate(1);
            },
            DoctrineError::VouchUncarried(at(6, None)),
        ),
        (
            "a vouch beside a Sentry that skips the vouched grade",
            |d| sentry(d).rotes[1].grade = 3,
            DoctrineError::VouchUncarried(at(6, None)),
        ),
        (
            "guns with no site",
            |d| guns(d).site = None,
            DoctrineError::Site(at(8, None)),
        ),
        (
            "guns naming no gun",
            |d| guns(d).guns.clear(),
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "the Sentry armed as a gun",
            |d| guns(d).guns[1].machine = "sentry".into(),
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "a machine that is no gun",
            |d| guns(d).guns[1].machine = "generator".into(),
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "one kind twice",
            |d| guns(d).guns[1].machine = "core".into(),
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "four kinds",
            |d| {
                let one = guns(d).guns[0].clone();
                guns(d).guns.extend([one.clone(), one]);
            },
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "a gun with no rote",
            |d| guns(d).guns[0].rotes.clear(),
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "a gun's grades falling",
            |d| guns(d).guns[0].rotes.reverse(),
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "a gun's grade unset",
            |d| guns(d).guns[1].rotes[0].grade = 0,
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "a gun's rote that is no name",
            |d| guns(d).guns[0].rotes[1].rote = "Core Kin".into(),
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "a gun's basic rote listed above another",
            |d| {
                guns(d).guns[0].rotes[0].rote = "core.kin".into();
                guns(d).guns[0].rotes[1].rote = "core.basic".into();
            },
            DoctrineError::GunRotes(at(8, None)),
        ),
        (
            "a gun's grade no value names",
            |d| guns(d).guns[0].rotes[1].grade = 9,
            DoctrineError::UnknownValue(at(8, None), 9),
        ),
        (
            "a second card arming guns",
            |d| {
                let again = d.cards[7].clone();
                d.cards.push(again);
            },
            DoctrineError::Twice(at(9, None)),
        ),
        (
            "every card switched off",
            |d| {
                for card in &mut d.cards {
                    card.off = true;
                }
            },
            DoctrineError::NothingPlays,
        ),
        (
            "every card off but a pool whose every card is off",
            |d| {
                for card in &mut d.cards {
                    card.off = true;
                }
                card(d, 2).off = false;
                for member in &mut pool(card(d, 2)).cards {
                    member.off = true;
                }
            },
            DoctrineError::NothingPlays,
        ),
        (
            "the Sentry switched off beside a vouch",
            |d| card(d, 4).off = true,
            DoctrineError::VouchWithoutSentry(at(6, None)),
        ),
        (
            "a switched-off card of two lines",
            |d| {
                card(d, 1).off = true;
                card(d, 1).label = "a\nb".into();
            },
            DoctrineError::Label(at(2, None)),
        ),
        (
            "guns in a pool",
            |d| {
                let armed = d.cards.remove(7);
                pool(card(d, 2)).cards.push(armed);
            },
            DoctrineError::NotInAPool(at(3, Some(3))),
        ),
    ]
}

#[test]
fn the_good_doctrine_is_taken() {
    let checked = check(&good()).expect("taken");
    assert_eq!(checked.id(), "bastion");
    assert_eq!(checked.cards().len(), 8);
}

/// M5's algs and part: `study3` gives a `licence_held` card naming any of
/// them its meaning, the seat holding it (decisions-log items 324 and 330),
/// so every value the schema names is read, each as itself.
#[test]
fn a_card_reads_every_licence_the_schema_names() {
    use pharmakos_proto::doctrine::{Licence, Reading};
    for licence in Licence::ALL {
        let mut doctrine = good();
        card(&mut doctrine, 0).when = Some(pharmakos_proto::gp::v1::SituationReading {
            reading: Some(situation_reading::Reading::LicenceHeld(
                situation_reading::LicenceHeld {
                    licence: licence.wire().into(),
                },
            )),
        });
        let checked = check(&doctrine).expect("taken");
        let read = checked.cards().iter().find_map(|entry| match entry {
            pharmakos_proto::doctrine::Entry::Play(card) if card.place == at(1, None) => {
                Some(card.when)
            }
            _ => None,
        });
        assert_eq!(read, Some(Reading::Holds(licence)), "{licence:?}");
        assert_eq!(Licence::of_wire(licence.wire()), Some(licence));
    }
}

/// A House on each line, a scan, and a card reading each of `study3`'s two
/// readings are taken, each as itself.
#[test]
fn a_house_a_scan_and_their_readings_are_taken() {
    use pharmakos_proto::doctrine::{HouseSite, Line, Play, Reading, ScanSite};
    let mut doctrine = good();
    let kin: i32 = pharmakos_proto::gp::v1::build_target::Line::Kin.into();
    let mut house = house_card(steward_play::site::Kind::QuietestVouched, judgement());
    house.when = Some(pharmakos_proto::gp::v1::SituationReading {
        reading: Some(situation_reading::Reading::OwnFire(
            situation_reading::OwnFire {
                count: Some(pharmakos_proto::gp::v1::IntCompare {
                    op: pharmakos_proto::gp::v1::int_compare::Op::Ge.into(),
                    value: 1,
                }),
            },
        )),
    });
    doctrine.cards.push(house);
    let mut second = house_card(steward_play::site::Kind::Core, kin);
    second.when = Some(pharmakos_proto::gp::v1::SituationReading {
        reading: Some(situation_reading::Reading::HouseStands(
            situation_reading::HouseStands { line: judgement() },
        )),
    });
    doctrine.cards.push(second);
    doctrine
        .cards
        .push(scan_card(steward_play::site::Kind::Benches));
    let checked = check(&doctrine).expect("taken");
    let plays: Vec<(Reading, Play)> = checked
        .cards()
        .iter()
        .filter_map(|entry| match entry {
            pharmakos_proto::doctrine::Entry::Play(card) if card.place.card >= 9 => {
                Some((card.when, card.play.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(plays.len(), 3, "{plays:?}");
    assert!(matches!(
        plays[0],
        (
            Reading::OwnFire(_),
            Play::House {
                site: HouseSite::QuietestVouched,
                line: Line::Judgement
            }
        )
    ));
    assert_eq!(
        plays[1],
        (
            Reading::HouseStands(Line::Judgement),
            Play::House {
                site: HouseSite::Core,
                line: Line::Kin
            }
        )
    );
    assert_eq!(plays[2], (Reading::Always, Play::Scan(ScanSite::Benches)));
}

/// A countersign's scan and one at the Stakes in doubt stand in one doctrine,
/// with a strip and the reading of doubt (M6's `tamp3`).
#[test]
fn a_scan_of_each_kind_and_a_strip_are_taken() {
    use pharmakos_proto::doctrine::{Play, Reading, ScanSite};
    let mut doctrine = good();
    doctrine
        .cards
        .push(scan_card(steward_play::site::Kind::Benches));
    let mut doubted = scan_card(steward_play::site::Kind::Doubted);
    doubted.when = Some(pharmakos_proto::gp::v1::SituationReading {
        reading: Some(situation_reading::Reading::StakeInDoubt(
            situation_reading::StakeInDoubt {},
        )),
    });
    doctrine.cards.push(doubted);
    doctrine.cards.push(strip_card());
    let checked = check(&doctrine).expect("each is taken once");
    let plays: Vec<(Reading, Play)> = checked
        .cards()
        .iter()
        .skip(8)
        .map(|entry| match entry {
            pharmakos_proto::doctrine::Entry::Play(card) => (card.when, card.play.clone()),
            pharmakos_proto::doctrine::Entry::Pool { .. } => panic!("no pool stands last"),
        })
        .collect();
    assert_eq!(
        plays,
        [
            (Reading::Always, Play::Scan(ScanSite::Benches)),
            (Reading::StakeInDoubt, Play::Scan(ScanSite::Doubted)),
            (Reading::Always, Play::StripSentry),
        ]
    );
}

/// The `raise_sensor_spire` card goes to text and back whole, is read as the
/// Sensor Spire's, and stands beside the Resonance Spire's card: one of each
/// kind (M7's `sense3-spire`). A second one switched off is taken too.
#[test]
fn a_sensor_spire_card_round_trips_beside_the_resonance_spires() {
    use pharmakos_proto::doctrine::{Entry, Licence, Play, SpireKind};
    let mut doctrine = good();
    doctrine.cards.push(sensor_card());
    let mut spare = sensor_card();
    spare.off = true;
    doctrine.cards.push(spare);
    let text = pharmakos_proto::json::encode(&doctrine).expect("written");
    assert!(text.contains("\"raise_sensor_spire\""), "{text}");
    let again: Doctrine = pharmakos_proto::json::decode(&text).expect("read back");
    assert_eq!(again, doctrine);
    let spires: Vec<(Place, SpireKind)> = check(&again)
        .expect("taken")
        .cards()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Play(card) => match card.play {
                Play::Spire(kind) => Some((card.place, kind)),
                _ => None,
            },
            Entry::Pool { .. } => None,
        })
        .collect();
    assert_eq!(
        spires,
        [
            (at(1, None), SpireKind::Resonance),
            (at(9, None), SpireKind::Sensor)
        ]
    );
    assert_eq!(
        SpireKind::ALL.map(|kind| (kind.licence(), kind.blueprint())),
        [
            (Licence::ResonanceSpire, "resonance_spire"),
            (Licence::SensorSpire, "sensor_spire")
        ]
    );
}

/// A play the schema does not name is refused where the text is read, never
/// stripped to a card with no play.
#[test]
fn a_play_the_schema_does_not_name_is_refused() {
    let text = GOOD.replace("raise_spire", "raise_watch_spire");
    assert_ne!(text, GOOD);
    let refused = pharmakos_proto::json::decode::<Doctrine>(&text)
        .expect_err("no such play")
        .to_string();
    assert!(refused.contains("raise_watch_spire"), "{refused}");
}

/// A Sentry's list holds exactly [`MAX_GRADE_ROTES`] rotes and is taken;
/// one more is refused (`more rotes than the list holds`, above).
#[test]
fn a_sentry_list_of_exactly_the_most_rotes_is_taken() {
    let mut doctrine = good();
    let one = sentry(&mut doctrine).rotes[1].clone();
    let mut n = 0;
    while sentry(&mut doctrine).rotes.len() < pharmakos_proto::doctrine::MAX_GRADE_ROTES {
        let mut more = one.clone();
        more.rote = format!("sentry.more{n}");
        sentry(&mut doctrine).rotes.push(more);
        n += 1;
    }
    assert!(check(&doctrine).is_ok(), "{:?}", check(&doctrine));
    let mut more = one;
    more.rote = String::from("sentry.past");
    sentry(&mut doctrine).rotes.push(more);
    assert_eq!(
        check(&doctrine).map(|_| ()),
        Err(DoctrineError::SentryRotes(at(5, None)))
    );
}

#[test]
fn every_refusal_is_reached_one_change_away() {
    let mut reached = std::collections::BTreeSet::new();
    for (what, change, refused) in changes() {
        let mut doctrine = good();
        change(&mut doctrine);
        assert_eq!(check(&doctrine), Err(refused.clone()), "{what}");
        reached.insert(variant(&refused));
        // Each refusal says itself in a sentence that names its card.
        let said = refused.to_string();
        assert!(!said.is_empty(), "{what}");
    }
    assert_eq!(reached.len(), VARIANTS, "{reached:?}");
}

#[test]
fn a_switched_off_card_is_listed_in_its_place_and_never_played() {
    let mut doctrine = good();
    // A second card arming guns, switched off: no rule across cards reads it.
    let mut again = doctrine.cards[7].clone();
    again.off = true;
    doctrine.cards.push(again);
    // The Spire switched off, and the pool's raid.
    card(&mut doctrine, 0).off = true;
    pool(card(&mut doctrine, 2)).cards[0].off = true;
    let checked = check(&doctrine).expect("taken");
    assert_eq!(checked.listed().len(), 9);
    assert_eq!(
        checked.cards().len(),
        7,
        "the Spire and the second guns left out"
    );
    assert!(checked.is_off(at(1, None)));
    assert!(checked.is_off(at(9, None)));
    assert!(checked.is_off(at(3, Some(1))));
    assert!(!checked.is_off(at(3, None)), "the pool itself plays");
    assert!(!checked.is_off(at(3, Some(2))));
    // The places stand: the pool is still card 3, its tap still 3.2.
    let pooled = checked.cards().iter().find_map(|entry| match entry {
        pharmakos_proto::doctrine::Entry::Pool { place, cards, .. } => Some((*place, cards)),
        pharmakos_proto::doctrine::Entry::Play(_) => None,
    });
    let (place, members) = pooled.expect("the pool plays");
    assert_eq!(place, at(3, None));
    assert_eq!(
        members
            .iter()
            .map(|member| member.place)
            .collect::<Vec<_>>(),
        vec![at(3, Some(2))]
    );
    // The mind is handed the cards that play, and nothing else.
    let (_, _, _, played) = checked.clone().into_parts();
    assert_eq!(played, checked.cards());
}

#[test]
fn a_pool_whose_every_card_is_off_plays_nothing() {
    let mut doctrine = good();
    for member in &mut pool(card(&mut doctrine, 2)).cards {
        member.off = true;
    }
    let checked = check(&doctrine).expect("taken");
    assert_eq!(checked.listed().len(), 8);
    assert_eq!(checked.cards().len(), 7);
    assert!(
        checked
            .cards()
            .iter()
            .all(|entry| matches!(entry, pharmakos_proto::doctrine::Entry::Play(_)))
    );
}

#[test]
fn switching_a_card_off_and_on_again_gives_back_the_doctrine() {
    let mut doctrine = good();
    let before = check(&doctrine).expect("taken");
    card(&mut doctrine, 3).off = true;
    assert_ne!(check(&doctrine).expect("taken"), before);
    card(&mut doctrine, 3).off = false;
    assert_eq!(check(&doctrine).expect("taken"), before);
}

#[test]
fn a_vouch_rides_with_the_sentry_when_both_read_alike() {
    let mut doctrine = good();
    let threat = card(&mut doctrine, 1).when;
    card(&mut doctrine, 4).when = threat;
    card(&mut doctrine, 5).when = threat;
    assert!(check(&doctrine).is_ok());
}

#[test]
fn the_rote_at_a_grade_is_the_highest_listed_at_or_below_it() {
    let rotes = vec![
        (Grade::Unkeyed, String::from(BASIC_SENTRY_ROTE)),
        (Grade::Commissioned, String::from("sentry.mark")),
    ];
    let any = |_: &str| true;
    assert_eq!(
        rote_at(&rotes, Grade::Unkeyed, any),
        Some(BASIC_SENTRY_ROTE)
    );
    assert_eq!(
        rote_at(&rotes, Grade::Vouched, any),
        Some(BASIC_SENTRY_ROTE)
    );
    assert_eq!(
        rote_at(&rotes, Grade::Commissioned, any),
        Some("sentry.mark")
    );
    assert_eq!(rote_at(&rotes[1..], Grade::Vouched, any), None);
}

/// A grade listed again waits on an alg (M5's `study3`): the last rote at or
/// below the grade that the seat may install is the one, so an armed rote
/// listed after a stand-down one takes over once its alg is held, and the
/// stand-down one stands until then.
#[test]
fn a_grade_listed_again_takes_the_last_rote_the_seat_may_install() {
    let rotes = vec![
        (Grade::Unkeyed, String::from(BASIC_SENTRY_ROTE)),
        (Grade::Vouched, String::from("sentry.stand_down")),
        (Grade::Vouched, String::from("sentry.armed")),
    ];
    let any = |_: &str| true;
    let not_armed = |rote: &str| rote != "sentry.armed";
    let nothing_but_basic = |rote: &str| rote == BASIC_SENTRY_ROTE;
    assert_eq!(rote_at(&rotes, Grade::Vouched, any), Some("sentry.armed"));
    assert_eq!(
        rote_at(&rotes, Grade::Commissioned, any),
        Some("sentry.armed")
    );
    assert_eq!(
        rote_at(&rotes, Grade::Vouched, not_armed),
        Some("sentry.stand_down")
    );
    assert_eq!(
        rote_at(&rotes, Grade::Vouched, nothing_but_basic),
        Some(BASIC_SENTRY_ROTE)
    );
    assert_eq!(
        rote_at(&rotes, Grade::Unkeyed, any),
        Some(BASIC_SENTRY_ROTE)
    );
    assert_eq!(rote_at(&rotes, Grade::Vouched, |_| false), None);
}

/// A small seeded generator: the walk is the same on every run and every
/// system.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound.max(1)).expect("small")).expect("small")
    }

    fn number(&mut self) -> i32 {
        i32::try_from(self.below(10)).expect("small") - 2
    }
}

/// One random change, of the kinds the table makes and more.
fn change_at_random(doctrine: &mut Doctrine, rng: &mut Seeded) {
    let cards = doctrine.cards.len();
    match rng.below(16) {
        0 => {
            if cards > 0 {
                doctrine.cards.remove(rng.below(cards));
            }
        }
        1 => {
            if cards > 0 {
                // One card copied in, or, one time in four, copies up to the
                // bound or one past it, so the walk reaches the bound whatever
                // it is set at.
                let copies = if rng.below(4) == 0 {
                    (MAX_STEWARD_CARDS + rng.below(2))
                        .saturating_sub(cards)
                        .max(1)
                } else {
                    1
                };
                for _ in 0..copies {
                    let copy = doctrine.cards[rng.below(cards)].clone();
                    let place = rng.below(doctrine.cards.len() + 1);
                    doctrine.cards.insert(place, copy);
                }
            }
        }
        2 => {
            if cards > 1 {
                doctrine.cards.swap(rng.below(cards), rng.below(cards));
            }
        }
        3 => {
            if cards > 0 {
                let index = rng.below(cards);
                let moved = doctrine.cards.remove(index);
                let pooled = doctrine
                    .cards
                    .iter_mut()
                    .find_map(|card| match card.act.as_mut() {
                        Some(steward_card::Act::Pool(pool)) => Some(pool),
                        _ => None,
                    });
                if let Some(pool) = pooled {
                    pool.cards.push(moved);
                }
            }
        }
        4 => {
            if cards > 0 {
                let index = rng.below(cards);
                doctrine.cards[index].when = match rng.below(3) {
                    0 => None,
                    1 => always(),
                    _ => doctrine.cards[rng.below(cards)].when,
                };
            }
        }
        5 => {
            if cards > 0 {
                let index = rng.below(cards);
                let label = match rng.below(4) {
                    0 => String::new(),
                    1 => "a\u{7}b".into(),
                    2 => "x".repeat(MAX_LABEL_CHARS + rng.below(3)),
                    _ => "a label".into(),
                };
                doctrine.cards[index].label = label;
            }
        }
        6 => {
            let number = rng.number();
            for card in &mut doctrine.cards {
                if let Some(steward_card::Act::Pool(pool)) = card.act.as_mut() {
                    pool.order = number;
                }
            }
        }
        7 => {
            let number = rng.number();
            let index = rng.below(3);
            for card in &mut doctrine.cards {
                if let Some(steward_card::Act::Play(StewardPlay {
                    play: Some(steward_play::Play::RaiseSentry(sentry)),
                })) = card.act.as_mut()
                    && let Some(rote) = sentry.rotes.get_mut(index)
                {
                    rote.grade = number;
                }
            }
        }
        8 => {
            for card in &mut doctrine.cards {
                if let Some(steward_card::Act::Play(StewardPlay {
                    play: Some(steward_play::Play::RaiseSentry(sentry)),
                })) = card.act.as_mut()
                {
                    match rng.below(4) {
                        0 => sentry.rotes.clear(),
                        1 => sentry.rotes.truncate(1),
                        2 => sentry.rotes.reverse(),
                        _ => {
                            if let Some(rote) = sentry.rotes.last_mut() {
                                rote.rote = "-bad".into();
                            }
                        }
                    }
                }
            }
        }
        9 => {
            let plays = [
                steward_play::Play::RaiseSpire(steward_play::RaiseSpire {}),
                steward_play::Play::RaiseSensorSpire(steward_play::RaiseSensorSpire {}),
                steward_play::Play::Vouch(steward_play::Vouch {
                    site: Some(steward_play::Site { kind: 1 }),
                }),
                steward_play::Play::Network(steward_play::Network {}),
                steward_play::Play::CoverVent(steward_play::CoverVent { choose: None }),
                steward_play::Play::SteppingStone(steward_play::SteppingStone {
                    choose: Some(steward_play::Chooser { kind: rng.number() }),
                }),
                steward_play::Play::Raid(steward_play::Raid {
                    target: rng.number(),
                }),
                steward_play::Play::SurveyPost(steward_play::SurveyPost {}),
                steward_play::Play::Underwrite(steward_play::Underwrite {
                    site: Some(steward_play::Site { kind: rng.number() }),
                }),
                steward_play::Play::Underwrite(steward_play::Underwrite { site: None }),
            ];
            let play = plays[rng.below(plays.len())].clone();
            let place = rng.below(cards + 1);
            doctrine.cards.insert(place, play_card(play));
        }
        10 => {
            doctrine.schema_version = match rng.below(3) {
                0 => None,
                1 => Some(SchemaVersion {
                    major: 1,
                    minor: u32::try_from(rng.below(3)).expect("small"),
                }),
                _ => Some(SchemaVersion { major: 2, minor: 0 }),
            };
        }
        11 => {
            doctrine.id = ["easy", "", "aux", "x.", "A", "a.b-c"][rng.below(6)].into();
        }
        12 => {
            if cards > 0 {
                let index = rng.below(cards);
                doctrine.cards[index].act = match rng.below(3) {
                    0 => None,
                    1 => Some(steward_card::Act::Play(StewardPlay { play: None })),
                    _ => Some(steward_card::Act::Pool(StewardPool {
                        order: 1,
                        cards: vec![doctrine.cards[rng.below(cards)].clone()],
                    })),
                };
            }
        }
        13 => {
            for card in &mut doctrine.cards {
                if let Some(steward_card::Act::Play(StewardPlay {
                    play: Some(steward_play::Play::ArmGuns(arm)),
                })) = card.act.as_mut()
                {
                    match rng.below(5) {
                        0 => arm.guns.clear(),
                        1 => {
                            if let Some(gun) = arm.guns.first_mut() {
                                gun.machine = ["core", "mortar", "autocannon", "sentry", ""]
                                    [rng.below(5)]
                                .into();
                            }
                        }
                        2 => {
                            if let Some(gun) = arm.guns.last_mut() {
                                gun.rotes.reverse();
                            }
                        }
                        3 => {
                            let number = rng.number();
                            if let Some(rote) =
                                arm.guns.first_mut().and_then(|gun| gun.rotes.first_mut())
                            {
                                rote.grade = number;
                            }
                        }
                        _ => {
                            let copy = arm.guns.first().cloned();
                            arm.guns.extend(copy);
                        }
                    }
                }
            }
        }
        14 => {
            if cards > 0 {
                let index = rng.below(cards);
                let card = &mut doctrine.cards[index];
                card.off = !card.off;
                if let Some(steward_card::Act::Pool(pool)) = card.act.as_mut() {
                    let members = pool.cards.len();
                    if let Some(member) = pool.cards.get_mut(rng.below(members)) {
                        member.off = !member.off;
                    }
                }
            }
        }
        _ => {
            let long = "t".repeat(MAX_TITLE_CHARS + 1);
            doctrine.title = ["", "T", "a\nb", long.as_str()][rng.below(4)].into();
        }
    }
}

#[test]
fn only_the_typed_refusal_escapes() {
    let mut rng = Seeded(0x5eed_d0c7);
    let mut reached = std::collections::BTreeSet::new();
    let mut taken = 0_u32;
    for _ in 0..40_000 {
        let mut doctrine = good();
        for _ in 0..=rng.below(4) {
            change_at_random(&mut doctrine, &mut rng);
        }
        match check(&doctrine) {
            Ok(checked) => {
                taken += 1;
                // A doctrine taken is taken again, unchanged.
                assert_eq!(check(&doctrine), Ok(checked));
            }
            Err(refused) => {
                reached.insert(variant(&refused));
            }
        }
    }
    assert!(taken > 0, "the walk takes some doctrines");
    // The walk reaches the card bound whatever it is set at (arm 1 of
    // `change_at_random`).
    assert!(reached.contains("TooManyCards"), "{reached:?}");
    // The walk reaches nearly every refusal; the table above reaches all.
    assert!(reached.len() >= VARIANTS - 4, "{reached:?}");
}
